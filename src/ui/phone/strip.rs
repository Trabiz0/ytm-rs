//! A row of things that scrolls sideways under a finger, from one edge of a phone's screen to
//! the other: it goes where the finger does, glides on once it's let go and gives a little at
//! its ends. Up and down stay the page's, also from there.

use std::hash::Hash;

use egui::{Id, Pos2, Rangef, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::super::swipe;
use super::sheet::Slide;
use super::{SIDE, covered, finger, glides};

/// How far a finger has gone before it's clear that it goes sideways (see `swipe::sets_out`).
pub const CLEAR: f32 = 10.0;
/// How fast a strip let go slows down, a second: as the system's own lists do.
const SLOWS: f32 = 2.0;
/// Past an end it goes this much of the finger's way.
const STRETCH: f32 = 0.4;

#[derive(Clone, Copy, Default)]
struct Scroll {
    /// How far it's scrolled, and how fast it goes, points a second.
    off: f32,
    v: f32,
    /// How wide what's on it was.
    width: f32,
    /// The press that has it, and where the finger was the frame before.
    held: Option<(f64, f32)>,
}

impl Scroll {
    /// On by `dt` seconds, let go, with `most` to scroll. True while it moves.
    fn glide(&mut self, most: f32, dt: f32) -> bool {
        let end = self.off.clamp(0.0, most);
        if self.off != end {
            // Past an end: back to it.
            let mut s = Slide { off: self.off, v: self.v };
            let there = s.step(end, dt);
            (self.off, self.v) = (s.off, s.v);
            return !there;
        }
        if self.v == 0.0 {
            return false;
        }
        let slower = self.v * (-SLOWS * dt).exp();
        self.off += (self.v - slower) / SLOWS;
        self.v = slower;
        if self.off < 0.0 || self.off > most {
            // Into an end: only a little past it.
            self.v = self.v.clamp(-900.0, 900.0);
        } else if self.v.abs() < 12.0 {
            self.v = 0.0;
        }
        self.v != 0.0
    }
}

/// A strip `height` tall. `add` draws what's on it from a place on the screen on, and gives how
/// wide that is; what's outside the strip's rect needn't be drawn. Gives how far it still
/// scrolls on to the right.
pub fn strip(ui: &mut Ui, key: impl Hash + std::fmt::Debug, height: f32, add: impl FnOnce(&mut Ui, Pos2) -> f32) -> f32 {
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    strip_at(ui, key, Rect::from_x_y_ranges(ui.clip_rect().x_range(), slot.y_range()), SIDE, add)
}

/// `strip` in a `rect` of its own, what's on it `side` in from its ends.
pub fn strip_at(ui: &mut Ui, key: impl Hash + std::fmt::Debug, rect: Rect, side: f32, add: impl FnOnce(&mut Ui, Pos2) -> f32) -> f32 {
    if !ui.is_rect_visible(rect) {
        return f32::INFINITY;
    }
    let id = Id::unique(("phone-strip", key));
    let ctx = ui.ctx().clone();
    let mut s: Scroll = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let most = (s.width + 2.0 * side - rect.width()).max(0.0);
    let (since, origin, latest) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
    let (let_go, speed, dt) = ctx.input(|i| (i.pointer.primary_released(), i.pointer.velocity().x, i.stable_dt.min(0.05)));
    let down = finger(&ctx);
    let here = |p: Pos2| rect.contains(p) && ui.clip_rect().contains(p) && ctx.layer_id_at(p) == Some(ui.layer_id()) && !covered(ui, p);
    if ctx.input(|i| i.pointer.any_pressed()) && origin.is_some_and(here) {
        // A finger on it stops it.
        s.v = 0.0;
    }
    if let (Some(since), Some(origin), Some(at)) = (since, origin, latest)
        && s.held.is_none()
        && most > 0.0
        && swipe::open(&ctx, since)
        && here(origin)
        && swipe::sets_out(at - origin) == Some(true)
        && !egui::Popup::is_any_open(&ctx)
    {
        swipe::taken(&ctx, since);
        ctx.set_dragged_id(id);
        swipe::stop_list(ui);
        s.held = Some((since, origin.x + if at.x > origin.x { CLEAR } else { -CLEAR }));
    }
    if let Some((press, from)) = s.held {
        // The system can take the finger for itself: then there's no press any more.
        let same = since == Some(press) || let_go;
        if same && (down || let_go) && let Some(at) = latest {
            let d = from - at.x;
            let past = s.off < 0.0 && d < 0.0 || s.off > most && d > 0.0;
            s.off += if past { d * STRETCH } else { d };
            s.held = Some((press, at.x));
        }
        if !same || !down || let_go {
            s.held = None;
            s.v = if let_go { (-speed).clamp(-6000.0, 6000.0) } else { 0.0 };
        }
        ctx.request_repaint();
    }
    if s.held.is_none() && s.glide(most, dt) {
        ctx.request_repaint();
    }
    glides(ui, id, rect, s.v.abs());
    // Whole points of the screen: text that's scrolled by parts of one looks soft.
    let ppp = ctx.pixels_per_point();
    let x = ((rect.left() + side - s.off) * ppp).round() / ppp;
    let mut inner = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
    let clip = ui.clip_rect();
    inner.set_clip_rect(Rect::from_x_y_ranges(rect.x_range().intersection(clip.x_range()), Rangef::new(rect.top() - 14.0, rect.bottom() + 14.0).intersection(clip.y_range())));
    s.width = add(&mut inner, pos2(x, rect.top()));
    ctx.data_mut(|d| d.insert_temp(id, s));
    s.width + 2.0 * side - rect.width() - s.off
}

/// Whether anything of `r` shows in `ui`.
pub fn seen(ui: &Ui, r: Rect) -> bool {
    r.right() > ui.clip_rect().left() && r.left() < ui.clip_rect().right()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Let go fast it glides on for a while and stops by itself, short of the end.
    #[test]
    fn it_glides_on_and_stops() {
        let mut s = Scroll { v: 1000.0, ..Scroll::default() };
        let mut frames = 0;
        while s.glide(5000.0, 1.0 / 120.0) {
            frames += 1;
            assert!(frames < 120 * 5);
        }
        assert!((450.0..=500.0).contains(&s.off), "{}", s.off);
    }

    /// Into an end it goes only a little past, and comes back to it exactly.
    #[test]
    fn it_comes_back_from_past_an_end() {
        let mut s = Scroll { off: 90.0, v: 4000.0, ..Scroll::default() };
        let mut furthest = 0.0_f32;
        for _ in 0..240 {
            s.glide(100.0, 1.0 / 120.0);
            furthest = furthest.max(s.off);
        }
        assert!(furthest < 190.0, "{furthest}");
        assert_eq!(s.off, 100.0);
        assert_eq!(s.v, 0.0);
    }

    /// Nothing more to see: it stays.
    #[test]
    fn a_short_one_stays_where_it_is() {
        let mut s = Scroll::default();
        assert!(!s.glide(0.0, 1.0 / 60.0));
        assert_eq!(s.off, 0.0);
    }
}
