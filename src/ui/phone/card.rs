//! The card over a phone's tabs, with what's playing: a tap opens now playing and a finger
//! pulls it up from there; sideways it goes to the next song, or back to the one before.

use egui::{Color32, Id, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::super::widgets::{self, icon_at, named};
use super::super::{Action, App, cover_fade, ratings, swipe};
use super::sheet::{Away, Slide};
use super::strip::CLEAR;
use super::{Tap, tap, tile};
use crate::model::Track;
use crate::theme;

pub const HEIGHT: f32 = 56.0;
/// In from the screen's sides, and over the tabs.
pub const APART: f32 = 8.0;
pub const OVER: f32 = 5.0;

/// The song's name on the card, pulled sideways.
#[derive(Default)]
pub struct Aside {
    slide: Slide,
    /// The press that pulls it, and where the finger was the frame before.
    held: Option<(f64, f32)>,
}

/// How far the name goes for letting go to change the song, of its width.
const ENOUGH: f32 = 0.3;

impl Aside {
    /// As `step`, and let go far enough the song beside is played. Gives how far to the side
    /// what's of the song that's playing is now; the ones beside are `width` further.
    pub(super) fn songs(&mut self, app: &mut App, ui: &Ui, area: Rect, width: f32) -> f32 {
        if let Some(on) = self.step(ui, area, width)
            && beside(app, on).is_some()
        {
            let was = app.queue.index;
            if on { app.next() } else { app.prev_song() }
            tap(Tap::Bump);
            if app.queue.index != was {
                // The one that came in is the one there now, wherever it had got to.
                self.slide.off += if on { width } else { -width };
            }
        }
        self.slide.off
    }

    /// This frame's place of the name, `width` wide, for a finger on `card`: how far to the
    /// side it is, and which way it was let go far enough: on (true) or back.
    fn step(&mut self, ui: &Ui, card: Rect, width: f32) -> Option<bool> {
        let ctx = ui.ctx();
        let (since, origin, at) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
        let (down, let_go, speed, dt) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.velocity().x, i.stable_dt.min(0.05)));
        if let (Some(since), Some(origin), Some(at)) = (since, origin, at)
            && self.held.is_none()
            && card.contains(origin)
            && swipe::open(ctx, since)
            && swipe::sets_out(at - origin) == Some(true)
            && ctx.layer_id_at(origin) == Some(ui.layer_id())
        {
            swipe::taken(ctx, since);
            ctx.set_dragged_id(Id::unique("phone-card-aside"));
            self.held = Some((since, origin.x + if at.x > origin.x { CLEAR } else { -CLEAR }));
        }
        let mut done = None;
        if let Some((press, from)) = self.held {
            let same = since == Some(press) || let_go;
            if same && let Some(at) = at {
                self.slide = Slide { off: (self.slide.off + at.x - from).clamp(-width, width), v: 0.0 };
                self.held = Some((press, at.x));
            }
            if !same || !down || let_go {
                self.held = None;
                self.slide.v = if let_go { speed.clamp(-3000.0, 3000.0) } else { 0.0 };
                let (off, v) = (self.slide.off, self.slide.v);
                if let_go && (off.abs() > ENOUGH * width || v.abs() > 600.0 && off.abs() > 16.0) && off * v >= -1.0 {
                    done = Some(off < 0.0);
                }
            }
            ctx.request_repaint();
        } else if self.slide.off != 0.0 && !self.slide.step(0.0, dt) {
            ctx.request_repaint();
        }
        done
    }
}

/// The song after the one that's playing, or the one before it.
pub(super) fn beside(app: &App, on: bool) -> Option<Track> {
    let i = app.queue.index?;
    app.queue.entries.get(if on { i + 1 } else { i.checked_sub(1)? }).map(|e| e.track.clone())
}

/// What the card is filled with: the cover's colour, dark enough for what's on it.
pub fn fill(app: &App) -> Color32 {
    let c = app.cover_colours().map_or_else(|| app.accent_color(), |a| a.accent);
    if theme::light() { theme::lerp_color(c, Color32::WHITE, 0.72) } else { theme::lerp_color(c, Color32::BLACK, 0.66) }
}

/// Where the card is over tabs that begin at `y`.
pub fn place(view: Rect, y: f32) -> Rect {
    Rect::from_min_max(pos2(view.left() + APART, y - OVER - HEIGHT), pos2(view.right() - APART, y - OVER))
}

/// The card at `card`, `up` of it there.
pub fn show(app: &mut App, ui: &mut Ui, card: Rect, up: f32) {
    let Some(t) = app.current().cloned() else { return };
    let ctx = ui.ctx().clone();
    let radius = theme::corner(10.0).min(14.0);
    let resp = named(ui.interact(card, Id::unique("phone-card"), Sense::click()), &t.title);
    // Up, it's now playing that comes with the finger.
    let (since, origin, latest) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
    if let (Some(since), Some(origin), Some(at)) = (since, origin, latest)
        && !app.np_open
        && card.contains(origin)
        && swipe::open(&ctx, since)
        && swipe::sets_out(at - origin) == Some(false)
        && at.y < origin.y
        && ctx.layer_id_at(origin) == Some(ui.layer_id())
    {
        let span = ctx.viewport_rect().height();
        app.phone.player.mover.grab(&ctx, super::player::pull_id(), Away::Down, at, since, span);
    }
    let fill = fill(app);
    widgets::soft_shadow(ui, card.translate(vec2(0.0, 3.0)), radius, 14.0, 0.35 * up);
    ui.painter().rect_filled(card, radius, fill);
    let img = Rect::from_min_size(card.min + Vec2::splat(8.0), Vec2::splat(HEIGHT - 16.0));
    let px = (img.width() * ctx.pixels_per_point()) as u32;
    cover_fade::show(ui, "phone-card", &t, |ui, t| widgets::paint_song_cover_shown(ui, img, t, theme::corner(5.0), px));

    // Play and the heart, from the right.
    let y = card.center().y;
    let play = Rect::from_center_size(pos2(card.right() - 25.0, y), vec2(46.0, HEIGHT));
    let playing = app.playing();
    let name = if playing { crate::tr!("ui-pause") } else { crate::tr!("ui-play") };
    let p = named(ui.interact(play, Id::unique("phone-card-play"), Sense::click()), name);
    if app.loading() || app.buffering {
        spinner(ui, play.center(), 10.0, theme::text());
    } else {
        widgets::play_pause_glyph(ui, play.center(), if p.is_pointer_button_down_on() { 8.5 } else { 9.5 }, theme::text(), playing);
    }
    if p.clicked() {
        app.toggle();
    }
    let mut right = play.left();
    if app.logged_in {
        let heart = Rect::from_center_size(pos2(right - 16.0, y), vec2(40.0, HEIGHT));
        like(app, ui, heart, 20.0, &t);
        right = heart.left();
    }

    // The name, with the next song's or the last one's beside it as it's pulled.
    let text = Rect::from_min_max(pos2(img.right() + 11.0, card.top()), pos2(right - 2.0, card.bottom()));
    let step = text.width() + 24.0;
    let mut aside = std::mem::take(&mut app.phone.aside);
    let off = aside.songs(app, ui, card.with_max_x(right), step);
    app.phone.aside = aside;
    let mut names = ui.new_child(egui::UiBuilder::new().max_rect(text));
    names.set_clip_rect(text.expand2(vec2(3.0, 0.0)).intersect(ui.clip_rect()));
    if let Some(t) = app.current().cloned() {
        song_name(&names, text.translate(vec2(off, 0.0)), &t);
    }
    if off.abs() > 0.5
        && let Some(t) = beside(app, off < 0.0)
    {
        song_name(&names, text.translate(vec2(off + if off < 0.0 { step } else { -step }, 0.0)), &t);
    }

    // How far the song is, along the bottom.
    let (pos, total) = super::player::times(app);
    let line = Rect::from_min_max(pos2(card.left() + 8.0, card.bottom() - 2.0), pos2(card.right() - 8.0, card.bottom()));
    ui.painter().rect_filled(line, 1.0, theme::glass(0.22));
    if total > 0.0 {
        ui.painter().rect_filled(line.with_max_x(line.left() + line.width() * (pos / total).clamp(0.0, 1.0)), 1.0, theme::text());
    }
    if resp.clicked() {
        app.actions.push(Action::OpenNowPlaying(true));
    }
}

fn song_name(ui: &Ui, r: Rect, t: &Track) {
    let y = r.center().y;
    let artists = t.artist_line();
    // By itself in the middle while who it's by isn't known.
    let up = if artists.is_empty() { 9.0 } else { 18.0 };
    widgets::title_at(ui, pos2(r.left(), y - up), &t.title, t.explicit, theme::semibold(14.0), theme::text(), r.width());
    if !artists.is_empty() {
        widgets::text_at_elided(ui, pos2(r.left(), y + 1.0), &artists, theme::regular(13.0), theme::with_alpha(theme::text(), 0.72), r.width());
    }
}

/// The song's heart in `at`: a tap likes it, or takes that back as Settings has it.
pub fn like(app: &mut App, ui: &Ui, at: Rect, size: f32, t: &Track) {
    let liked = app.heard_liked();
    let name = if liked { crate::tr!("ui-unlike") } else { crate::tr!("ui-like") };
    let resp = named(ui.interact(at, ui.scope_id().with(("phone-like", at.width() as i32, &t.id, app.generation)), Sense::click()), name);
    let gesture = ratings::like_gesture(ui, &resp, (), liked, None);
    let pop = theme::anim_bool(ui.ctx(), ("liked", &t.id), liked, 0.3);
    let size = size * (1.0 + 0.25 * (pop * std::f32::consts::PI).sin());
    let c = tile::accent_ink(ui);
    ratings::unlike_heart(ui, at.center(), size, pop, theme::lerp_color(theme::text(), c, pop), c, gesture.progress);
    if gesture.hint {
        ratings::unlike_hint(ui, &resp);
    }
    if gesture.activate && let Some(action) = app.heard_like_action(!liked) {
        if !liked {
            tap(Tap::Bump);
        }
        app.actions.push(action);
    }
}

/// Something's on its way: an arc going round.
pub fn spinner(ui: &Ui, center: egui::Pos2, r: f32, color: Color32) {
    let t = ui.input(|i| i.time) as f32 * 4.5;
    let points = (0..=20).map(|i| center + r * Vec2::angled(t + i as f32 / 20.0 * 4.2)).collect();
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.2, color)));
    ui.ctx().request_repaint();
}

/// The bars' and arrows' own buttons on a phone: a glyph with room for a finger round it.
pub fn button(ui: &Ui, key: &str, at: egui::Pos2, glyph: char, size: f32, color: Color32, name: &str) -> bool {
    let r = Rect::from_center_size(at, Vec2::splat(44.0));
    let resp = named(ui.interact(r, ui.scope_id().with(("phone-button", key)), Sense::click()), name);
    icon_at(ui, at, glyph, if resp.is_pointer_button_down_on() { size * 0.88 } else { size }, color);
    resp.clicked()
}
