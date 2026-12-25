//! A finger swiping a song sideways, as in Spotify: to the right it joins the queue, and in
//! the queue to the left it leaves it. The row follows the finger, with a colour showing where
//! it was; let go far enough along it's done, and any less it only goes back.
//!
//! What's under a finger scrolls up and down too, from the press on. So each press is one or
//! the other, by the way it sets out: sideways, the row takes the finger from the list, and
//! any other way it's a scroll, however it goes on from there.

use egui::style::ScrollAnimation;
use egui::{Color32, Context, Id, Pos2, Rangef, Rect, Response, Ui, emath::TSTransform, vec2};

use super::phone::{self, Tap};
use super::vector;
use crate::theme;

/// How far a finger goes before it's clear which way.
const CLEAR: f32 = 10.0;
/// How much further sideways than up or down it has gone by then, for a swipe.
const FLAT: f32 = 1.2;
/// How much of its width a row goes for letting go to do it.
const ENOUGH: f32 = 0.2;
/// Or how fast it's going, points a second, and how far it has come by then.
const FLICK: (f32, f32) = (900.0, 24.0);
/// A row going right keeps up with the finger for this much of its width, and lags from there.
const FREE: f32 = 0.3;
const LAG: f32 = 0.35;
/// How long a row let go takes to go back, seconds.
const BACK: f64 = 0.28;

/// Spotify's green, for what's added by hand; and its red.
pub const GREEN: Color32 = Color32::from_rgb(30, 215, 96);
const RED: Color32 = Color32::from_rgb(238, 44, 68);
/// To the right, before it's far enough.
const GREY: Color32 = Color32::from_rgb(83, 83, 83);

/// "Add to queue": a plus, over the end of a list.
const ADD: &str = "M6 3v8M2 7h8M14 5h3.5a4 4 0 0 1 0 8H8l-4 3M4 20.5h17";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Right,
    Left,
}

/// What the last press turned out to be.
#[derive(Clone, Copy)]
struct Press {
    /// When it began: which press it was.
    since: f64,
    /// The row it swipes. `None`: it scrolls, or something else took it.
    row: Option<Id>,
    /// Where the finger was as the row set out.
    from: f32,
    dx: f32,
    enough: bool,
}

/// A row let go, on its way back.
#[derive(Clone, Copy)]
struct Back {
    dx: f32,
    at: f64,
    done: bool,
}

/// A row and the finger on it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Swiped {
    /// How far to the side it's drawn, points: to the right is positive.
    pub dx: f32,
    /// Far enough for letting go to do it (or let go there).
    pub enough: bool,
    /// Just let go, far enough.
    pub done: Option<Side>,
}

fn press_id() -> Id {
    Id::unique("swipe-press")
}

fn off_id() -> Id {
    Id::unique("swipe-off")
}

/// Whether the press that began at `since` can still become something.
pub fn open(ctx: &Context, since: f64) -> bool {
    ctx.data(|d| d.get_temp::<Press>(press_id())).is_none_or(|p| p.since != since)
}

/// The press that began at `since` is something else's: no row takes it.
pub fn taken(ctx: &Context, since: f64) {
    ctx.data_mut(|d| d.insert_temp(press_id(), Press { since, row: None, from: 0.0, dx: 0.0, enough: false }));
}

/// `id`, a row at `rect`, under a finger that swipes it `right`, `left` or either way. Every
/// frame, before drawing the row `dx` to the side.
pub fn row(ui: &Ui, id: Id, rect: Rect, right: bool, left: bool) -> Swiped {
    let ctx = ui.ctx();
    let (since, origin, at) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
    if let (Some(since), Some(origin), Some(at)) = (since, origin, at)
        && open(ctx, since)
        && let Some(sideways) = sets_out(at - origin)
        // A list under the finger has moved with it up or down, though not sideways.
        && rect.contains(Pos2::new(origin.x, at.y))
        && ui.clip_rect().contains(origin)
        && ctx.layer_id_at(origin) == Some(ui.layer_id())
    {
        let to_right = at.x > origin.x;
        let swiped = sideways && (if to_right { right } else { left }) && !egui::Popup::is_any_open(ctx);
        let from = origin.x + if to_right { CLEAR } else { -CLEAR };
        ctx.data_mut(|d| d.insert_temp(press_id(), Press { since, row: swiped.then_some(id), from, dx: 0.0, enough: false }));
        if swiped {
            ctx.set_dragged_id(id);
            stop_list(ui);
        }
    }
    let Some(mut p) = ctx.data(|d| d.get_temp::<Press>(press_id())).filter(|p| p.row == Some(id)) else { return going_back(ctx, id) };
    let (at, down, let_go, speed, now) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down() && i.pointer.latest_pos().is_some(), i.pointer.primary_released(), i.pointer.velocity().x, i.time));
    if (down || let_go) && let Some(at) = at {
        p.dx = follows(at.x - p.from, rect.width(), right, left);
        let enough = p.dx.abs() >= ENOUGH * rect.width();
        if enough && !p.enough {
            phone::tap(Tap::Bump);
        }
        p.enough = enough;
    }
    if down && !let_go {
        ctx.data_mut(|d| d.insert_temp(press_id(), p));
        ctx.request_repaint();
        return Swiped { dx: p.dx, enough: p.enough, done: None };
    }
    // Let go, or the system took the finger for itself: then nothing's done.
    let flicked = speed * p.dx.signum() > FLICK.0 && p.dx.abs() > FLICK.1;
    let done = let_go && (p.enough || flicked);
    if done && !p.enough {
        phone::tap(Tap::Bump);
    }
    if !let_go {
        ctx.stop_dragging();
    }
    p.row = None;
    ctx.data_mut(|d| {
        d.insert_temp(press_id(), p);
        d.insert_temp(id, Back { dx: p.dx, at: now, done });
    });
    ctx.request_repaint();
    Swiped { dx: p.dx, enough: done, done: done.then_some(if p.dx > 0.0 { Side::Right } else { Side::Left }) }
}

/// Stops the list around `ui` from gliding on: one that did as the finger came down would go
/// on with that once the finger's something else's.
pub fn stop_list(ui: &Ui) {
    // egui stops it for a scroll to anywhere, however near.
    ui.scroll_with_delta_animation(vec2(0.0, 0.01), ScrollAnimation::none());
}

/// Which way a finger set out once it has gone `d`: `Some(true)` for sideways, and `None`
/// while it isn't clear.
pub fn sets_out(d: egui::Vec2) -> Option<bool> {
    (d.length() >= CLEAR).then_some(d.x.abs() > FLAT * d.y.abs())
}

/// How far a row `width` wide goes with a finger `d` from where it set out.
fn follows(d: f32, width: f32, right: bool, left: bool) -> f32 {
    let free = FREE * width;
    match d {
        _ if d > free && right => free + (d - free) * LAG,
        _ if d > 0.0 && right => d,
        _ if d < 0.0 && left => d.max(-width),
        _ => 0.0,
    }
}

fn going_back(ctx: &Context, id: Id) -> Swiped {
    let Some(b) = ctx.data(|d| d.get_temp::<Back>(id)) else { return Swiped::default() };
    let t = ((ctx.input(|i| i.time) - b.at) / theme::secs(BACK)) as f32;
    if t >= 1.0 || theme::anim_off() {
        ctx.data_mut(|d| d.remove::<Back>(id));
        return Swiped::default();
    }
    ctx.request_repaint();
    Swiped { dx: b.dx * (1.0 - theme::ease_out(t)), enough: b.done, done: None }
}

/// What shows beside a row at `rect` swiped by `s`, out to `sides`: green for one that joins
/// the queue, red for one that leaves it.
pub fn beside(ui: &Ui, id: Id, rect: Rect, sides: Rangef, s: &Swiped) {
    if s.dx.abs() < 0.5 {
        return;
    }
    let on = theme::anim_bool(ui.ctx(), id.with("on"), s.enough, 0.12);
    let (x, fill) = if s.dx > 0.0 { (Rangef::new(sides.min, sides.min + s.dx), theme::lerp_color(GREY, GREEN, on)) } else { (Rangef::new(sides.max + s.dx, sides.max), RED) };
    let block = Rect::from_x_y_ranges(x, rect.y_range());
    ui.painter().rect_filled(block, 0.0, fill);
    // It's there once it has room, and grows a little as letting go would do it.
    let ink = theme::with_alpha(Color32::BLACK, (s.dx.abs() - 26.0) / 14.0);
    if ink.a() > 0 {
        let size = 24.0 + 4.0 * on;
        if s.dx > 0.0 {
            vector::lucide(ui, ADD, block.center(), size, ink);
        } else {
            super::widgets::icon_at(ui, block.center(), theme::icon::TRASH_2, size - 2.0, ink);
        }
    }
}

/// Under a row swiped out, which slides off it: red, the trash can at `x` going as it closes
/// up (`left` of its height, 1 to 0).
pub fn leaving(ui: &Ui, rect: Rect, x: f32, left: f32) {
    ui.painter().rect_filled(rect, 0.0, RED);
    super::widgets::icon_at(ui, Pos2::new(x, rect.center().y), theme::icon::TRASH_2, 26.0, theme::with_alpha(Color32::BLACK, left * 2.0 - 1.0));
}

/// The row of the song `key` in `ui`: the same from frame to frame, wherever the list is
/// scrolled to. (egui's own ids count the rows before it, and those come and go.)
fn row_id(ui: &Ui, key: &str) -> Id {
    let id = ui.scope_id().with(("swipe", key));
    // A song can be there more than once.
    let pass = ui.ctx().cumulative_pass_nr();
    let nth = ui.data_mut(|d| {
        let (last, n) = d.get_temp_mut_or_default::<(u64, u32)>(id.with("nth"));
        *n = if *last == pass { *n + 1 } else { 0 };
        *last = pass;
        *n
    });
    if nth == 0 { id } else { id.with(nth) }
}

/// The song `key`'s row in a list, `height` tall, that a swipe to the right adds to the
/// queue: true when one just has.
pub fn adding(ui: &mut Ui, key: &str, height: f32, draw: impl FnOnce(&mut Ui) -> Response) -> (Response, bool) {
    if ui.data(|d| d.get_temp::<bool>(off_id())).unwrap_or(false) || !ui.is_enabled() {
        return (draw(ui), false);
    }
    let id = row_id(ui, key);
    let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    let s = row(ui, id, rect, true, false);
    if s.dx == 0.0 {
        return (draw(ui), s.done.is_some());
    }
    // Out to the screen's edge, over the page's margin.
    let screen = ui.ctx().viewport_rect().x_range();
    let out = |edge: f32, screen: f32| if (edge - screen).abs() <= 40.0 { screen } else { edge };
    let sides = Rangef::new(out(rect.left(), screen.min), out(rect.right(), screen.max));
    let clip = ui.clip_rect();
    ui.set_clip_rect(Rect::from_x_y_ranges(sides, clip.y_range()));
    beside(ui, id, rect, sides, &s);
    ui.set_clip_rect(clip);
    (ui.with_visual_transform(TSTransform::from_translation(vec2(s.dx, 0.0)), draw).inner, s.done.is_some())
}

/// Draws `add`, whose rows aren't for swiping when `off`: a shelf that scrolls sideways itself.
pub fn off<R>(ui: &mut Ui, off: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.data_mut(|d| d.insert_temp(off_id(), off));
    let out = add(ui);
    ui.data_mut(|d| d.insert_temp(off_id(), false));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, Sense, TouchPhase, pos2};

    const ROW: f32 = 60.0;

    /// A phone's list of songs, a frame at a time.
    struct List {
        ctx: Context,
        songs: Vec<String>,
        time: f64,
        offset: f32,
        added: Vec<usize>,
        clicked: Vec<usize>,
        _phone: Box<dyn std::any::Any>,
    }

    impl List {
        fn new(songs: impl IntoIterator<Item = String>) -> Self {
            let songs: Vec<String> = songs.into_iter().collect();
            let mut l = Self { ctx: Context::default(), songs, time: 1.0, offset: 0.0, added: vec![], clicked: vec![], _phone: Box::new(phone::pretend()) };
            l.wait(0.1);
            l
        }

        fn frame(&mut self, events: Vec<Event>) {
            let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(467.0, 900.0))), time: Some(self.time), predicted_dt: 1.0 / 60.0, events, ..Default::default() };
            self.time += 1.0 / 60.0;
            let ctx = self.ctx.clone();
            phone::catch(&ctx, &mut raw.events);
            let (mut added, mut clicked) = (vec![], vec![]);
            let mut out = ctx.run_ui(raw, |ui| {
                (added, clicked) = (vec![], vec![]);
                let area = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    phone::list(ui);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, song) in self.songs.iter().enumerate() {
                        let (resp, add) = adding(ui, song, ROW, |ui| ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click()).1);
                        if add {
                            added.push(i);
                        }
                        if resp.clicked() {
                            clicked.push(i);
                        }
                    }
                });
                self.offset = area.state.clamped_offset().y;
            });
            out.textures_delta.clear();
            self.added.extend(added);
            self.clicked.extend(clicked);
        }

        fn wait(&mut self, secs: f64) {
            for _ in 0..(secs * 60.0) as usize {
                self.frame(vec![]);
            }
        }

        fn touch(&mut self, phase: TouchPhase, p: Pos2) {
            let touch = Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos: p, force: None };
            let press = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(match phase {
                TouchPhase::Start => vec![touch, Event::PointerMoved(p), press(true)],
                TouchPhase::Move => vec![touch, Event::PointerMoved(p)],
                TouchPhase::End => vec![touch, press(false), Event::PointerGone],
                TouchPhase::Cancel => vec![touch, Event::PointerGone],
            });
        }

        fn swipe(&mut self, i: usize, x: f32, by: egui::Vec2, frames: usize) {
            let p = pos2(x, i as f32 * ROW + 38.0 - self.offset);
            self.touch(TouchPhase::Start, p);
            for f in 1..=frames {
                self.touch(TouchPhase::Move, p + by * (f as f32 / frames as f32));
            }
            self.touch(TouchPhase::End, p + by);
        }
    }

    fn many() -> List {
        List::new((0..60).map(|i| format!("song{i}")))
    }

    #[test]
    fn far_enough_to_the_right_adds_the_song_once() {
        let mut l = many();
        l.swipe(4, 120.0, vec2(140.0, 9.0), 20);
        assert_eq!(l.added, [4]);
        l.wait(1.0);
        assert_eq!((&l.added[..], &l.clicked[..], l.offset), (&[4][..], &[][..], 0.0));
        // Quick is far enough too, and slow isn't.
        l.swipe(6, 120.0, vec2(66.0, 0.0), 3);
        assert_eq!(l.added, [4, 6]);
        l.swipe(7, 120.0, vec2(60.0, 0.0), 30);
        l.swipe(7, 320.0, vec2(-200.0, 0.0), 20);
        assert_eq!(l.added, [4, 6]);
        assert!(l.clicked.is_empty());
        // The very same row again.
        l.swipe(4, 120.0, vec2(140.0, 0.0), 20);
        assert_eq!(l.added, [4, 6, 4]);
    }

    #[test]
    fn a_scroll_is_never_a_swipe_and_a_tap_is_a_tap() {
        let mut l = many();
        l.swipe(8, 200.0, vec2(30.0, -200.0), 12);
        assert!(l.offset > 150.0, "{}", l.offset);
        l.wait(4.0);
        assert!(l.added.is_empty() && l.clicked.is_empty());
        let i = (l.offset / ROW) as usize + 2;
        l.swipe(i, 200.0, vec2(2.0, 1.0), 2);
        assert_eq!(l.clicked, [i]);
        assert!(l.added.is_empty());
    }

    #[test]
    fn the_same_song_twice_is_two_rows() {
        let mut l = List::new(["a", "b", "a", "a"].map(String::from));
        l.swipe(2, 120.0, vec2(140.0, 0.0), 20);
        l.wait(0.5);
        l.swipe(0, 120.0, vec2(140.0, 0.0), 20);
        l.wait(0.5);
        l.swipe(3, 120.0, vec2(140.0, 0.0), 20);
        assert_eq!(l.added, [2, 0, 3]);
    }

    #[test]
    fn a_list_gliding_on_stops_under_a_swipe() {
        let mut l = many();
        l.swipe(8, 200.0, vec2(0.0, -300.0), 8);
        l.wait(0.15);
        let was = l.offset;
        l.wait(0.05);
        assert!(l.offset > was + 10.0);
        let i = (l.offset / ROW) as usize + 4;
        l.swipe(i, 120.0, vec2(140.0, 0.0), 20);
        let stopped = l.offset;
        assert_eq!(l.added.len(), 1);
        assert!(l.added[0].abs_diff(i) <= 1);
        l.wait(0.5);
        assert_eq!(l.offset, stopped);
    }

    #[test]
    fn a_row_follows_the_finger_and_not_past_its_side() {
        assert_eq!(follows(50.0, 400.0, true, false), 50.0);
        assert_eq!(follows(-50.0, 400.0, true, false), 0.0);
        assert_eq!(follows(-500.0, 400.0, true, true), -400.0);
        assert_eq!(follows(220.0, 400.0, true, true), 120.0 + 100.0 * LAG);
        assert_eq!(follows(50.0, 400.0, false, true), 0.0);
        // Sideways, or up and down, by the way it sets out.
        assert_eq!(sets_out(vec2(6.0, 6.0)), None);
        assert_eq!(sets_out(vec2(12.0, 4.0)), Some(true));
        assert_eq!(sets_out(vec2(-12.0, 9.0)), Some(true));
        assert_eq!(sets_out(vec2(9.0, 9.0)), Some(false));
        assert_eq!(sets_out(vec2(1.0, -11.0)), Some(false));
    }
}
