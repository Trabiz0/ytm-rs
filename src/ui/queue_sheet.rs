//! A phone's queue, laid out and working as Spotify's: a sheet from the bottom edge, with the
//! song playing first, then the songs added by hand and the rest of what's playing. A row's
//! bars pull it to another place, a swipe to the left takes it out, and one to the right adds
//! it once more. Edit picks songs, to move up or take out together.

use std::collections::{HashMap, HashSet};

use egui::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use egui::style::ScrollAnimation;
use egui::{Color32, Context, CornerRadius, Id, LayerId, Order, Pos2, Rangef, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

use super::phone::{self, Tap};
use super::queue::{Entry, Queue, Repeat};
use super::swipe::{self, Side, Swiped};
use super::widgets::{self, icon_at, named};
use super::{Action, App, LibTab, Page, vector};
use crate::model::Target;
use crate::theme::{self, icon};

const ROW: f32 = 62.0;
const COVER: f32 = 48.0;
/// The heading over autoplay's songs.
const NEXT_UP: f32 = 48.0;
/// Room under the last row, which fades out above the buttons.
const FOOT: f32 = 28.0;
/// In from the sheet's sides.
const PAD: f32 = 16.0;
/// The sheet's top, above the list, and how much of that is the line under the title.
const HEAD: f32 = 96.0;
const FROM: f32 = 24.0;
/// How much of a row's end is its bars'.
const BARS: f32 = 56.0;
const BUTTONS: f32 = 60.0;
/// How fast rows glide to their places: the share of the way left a second, as a rate.
const GLIDE: f32 = 18.0;
/// How long a row that joins takes to show, seconds.
const SHOW: f64 = 0.2;

/// Lucide's timer (ISC).
const TIMER: &str = "M10 2h4M12 14l3-3M12 6a8 8 0 1 0 0 16a8 8 0 1 0 0-16";

/// The sheet's place on a screen that's `safe` inside of `view`, clear of the notch and the like.
fn place(view: Rect, safe: Rect) -> Rect {
    // Held upright, enough of what's behind stays in sight to tell it's still there.
    let above = if view.height() > view.width() { (view.height() * 0.14).max(safe.top() - view.top() + 20.0) } else { safe.top() - view.top() + 10.0 };
    let half = safe.width().min(640.0) / 2.0;
    Rect::from_min_max(pos2(safe.center().x - half, view.top() + above), pos2(safe.center().x + half, view.bottom()))
}

/// How much of the screen's bottom the sheet's buttons take, for what's to stay above them.
pub fn buttons_height(ctx: &Context) -> f32 {
    ctx.viewport_rect().bottom() - buttons(place(ctx.viewport_rect(), ctx.content_rect()), ctx).top()
}

fn buttons(sheet: Rect, ctx: &Context) -> Rect {
    let clear = (ctx.viewport_rect().bottom() - ctx.content_rect().bottom()).max(14.0) + 4.0;
    Rect::from_min_max(pos2(sheet.left() + PAD, sheet.bottom() - clear - BUTTONS), pos2(sheet.right() - PAD, sheet.bottom() - clear))
}

// ------------------------------------------------------------------ the sheet

/// How far down from its place the sheet is, points, and how fast it goes: as on a spring
/// that doesn't bounce.
#[derive(Clone, Copy, Default, Debug)]
struct Slide {
    y: f32,
    v: f32,
}

impl Slide {
    /// On towards `to` for `dt` seconds. True once it's there.
    fn step(&mut self, to: f32, dt: f32) -> bool {
        const STIFF: f32 = 17.0;
        let w = STIFF * theme::anim_speed();
        let off = self.y - to;
        let c = self.v + w * off;
        let e = (-w * dt).exp();
        self.y = to + (off + c * dt) * e;
        self.v = (self.v - w * c * dt) * e;
        let there = theme::anim_off() || (self.y - to).abs() < 0.5 && self.v.abs() < 10.0;
        if there {
            *self = Self { y: to, v: 0.0 };
        }
        there
    }
}

#[derive(Default)]
pub struct QueueSheet {
    /// It's on screen, if only on its way there or back.
    shown: bool,
    slide: Slide,
    /// A finger pulls it down: where that would be with the sheet in its place.
    pull: Option<f32>,
    /// When the last press began, and whether the list was at its top then.
    press: Option<(f64, bool)>,
    /// How tall its top is.
    head: f32,
    list: List,
}

fn layer() -> LayerId {
    LayerId::new(Order::Middle, Id::unique("queue-sheet"))
}

pub fn show(app: &mut App, ctx: &Context, now: f64) {
    if !phone::here() {
        return;
    }
    let mut s = std::mem::take(&mut app.queue_sheet);
    s.show(app, ctx, now);
    app.queue_sheet = s;
}

impl QueueSheet {
    /// Whether it's over everything else.
    pub fn shown(&self) -> bool {
        self.shown
    }

    fn show(&mut self, app: &mut App, ctx: &Context, now: f64) {
        let mut open = app.queue_open;
        let shown = self.sheet(ctx, &mut open, |s, ui, sheet, fill| s.contents(app, ui, sheet, fill, now));
        app.queue_open &= open;
        if !shown {
            app.queue.sel.clear();
        }
    }

    /// The sheet with `contents` on it, which get its place and colour. False while it's away.
    fn sheet(&mut self, ctx: &Context, open: &mut bool, contents: impl FnOnce(&mut Self, &mut Ui, Rect, Color32)) -> bool {
        let view = ctx.viewport_rect();
        let place = place(view, ctx.content_rect());
        if !self.moves(ctx, open, place) {
            return false;
        }
        let up = 1.0 - (self.slide.y / place.height()).clamp(0.0, 1.0);
        let sheet = place.translate(vec2(0.0, self.slide.y));
        // Over now playing and the player bar, under menus and dialogs.
        ctx.move_to_top(layer());
        let area = egui::Area::new(layer().id).order(layer().order).fixed_pos(view.min).constrain(false).fade_in(false);
        // On its way out, the pointer's back with what's behind.
        area.interactable(*open).show(ctx, |ui| {
            ui.set_clip_rect(view);
            let behind = ui.allocate_rect(view, Sense::click_and_drag());
            ui.painter().rect_filled(view, 0.0, theme::shade(0.6 * up));
            if behind.clicked() {
                *open = false;
            }
            let fill = theme::over(theme::surface_fill(), theme::bg());
            ui.interact(sheet, layer().id.with("sheet"), Sense::click_and_drag());
            ui.painter().rect_filled(sheet, CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 }, fill);
            contents(self, ui, sheet, fill);
        });
        true
    }

    /// Where the sheet is this frame, by the finger on it or on its way to where `open` has
    /// it. False when that's off the screen.
    fn moves(&mut self, ctx: &Context, open: &mut bool, place: Rect) -> bool {
        let down = place.height();
        if !self.shown {
            if !*open {
                return false;
            }
            *self = Self { shown: true, slide: Slide { y: down, v: 0.0 }, ..Self::default() };
        }
        let (since, origin, latest) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
        let (at, let_go, speed, dt) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.primary_released(), i.pointer.velocity().y, i.stable_dt.min(0.05)));
        let held = latest.is_some() && ctx.input(|i| i.pointer.primary_down());
        if let Some(t) = since
            && self.press.is_none_or(|(p, _)| p != t)
        {
            self.press = Some((t, self.list.offset <= 0.5));
        }
        // Pulled down with the list at its top, the list has nowhere to go: the sheet does.
        let list = Rect::from_min_max(pos2(place.left(), place.top() + self.head), pos2(place.right(), buttons(place, ctx).top()));
        if *open
            && self.pull.is_none()
            && self.list.held.is_none()
            && let (Some(since), Some(origin), Some(at)) = (since, origin, latest)
            && self.press == Some((since, true))
            && swipe::open(ctx, since)
            && list.contains(origin)
            && at.y - origin.y > 7.0
            && at.y - origin.y > (at.x - origin.x).abs()
            && ctx.layer_id_at(origin) == Some(layer())
            && !egui::Popup::is_any_open(ctx)
        {
            self.pull_from(ctx, at.y, since);
            ctx.set_dragged_id(layer().id.with("pull"));
        }
        if let Some(from) = self.pull {
            if (held || let_go) && let Some(at) = at {
                self.slide = Slide { y: (at.y - from).clamp(0.0, down), v: 0.0 };
            }
            if !held || let_go {
                self.pull = None;
                let v = if let_go { speed.clamp(-4000.0, 4000.0) } else { 0.0 };
                self.slide.v = v;
                // Far enough down, or on its way there fast.
                if self.slide.y > 0.3 * down && v > -300.0 || v > 700.0 && self.slide.y > 4.0 {
                    *open = false;
                }
            }
            ctx.request_repaint();
        }
        if self.pull.is_none() {
            let there = self.slide.step(if *open { 0.0 } else { down }, dt);
            if there && !*open {
                self.shown = false;
                return false;
            }
            if !there {
                ctx.request_repaint();
            }
        }
        true
    }

    /// The finger at `y`, down since `since`, pulls the sheet from now on.
    fn pull_from(&mut self, ctx: &Context, y: f32, since: f64) {
        swipe::taken(ctx, since);
        self.pull = Some(y - self.slide.y);
    }

    fn contents(&mut self, app: &mut App, ui: &mut Ui, sheet: Rect, fill: Color32, now: f64) {
        let accent = app.accent_color();
        // Where it plays from, if that's somewhere: also while a song added by hand does, which
        // it only comes between.
        let from = app.playing_from().or_else(|| {
            let source = app.queue_source.clone().filter(|_| app.queue.current_entry().is_some_and(|e| e.added))?;
            let (label, name) = app.source_label_and_name(&source)?;
            Some((label, name, source))
        });
        let line = theme::anim_bool(ui.ctx(), "queue-from", from.is_some() || app.queue.sel.on, 0.2);
        self.head = HEAD - FROM * (1.0 - line);
        let head = sheet.with_max_y(sheet.top() + self.head);
        let pulled = ui.interact(head, layer().id.with("head"), Sense::drag());
        if pulled.drag_started()
            && let (Some(at), Some(since)) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.press_start_time()))
        {
            self.pull_from(ui.ctx(), at.y, since);
        }
        self.heading(app, ui, head, accent, from);
        let buttons = buttons(sheet, ui.ctx());
        let mut body = Rect::from_min_max(pos2(sheet.left(), head.bottom()), pos2(sheet.right(), buttons.top() - 4.0));
        if app.jam.is_host() {
            let mut row = ui.new_child(UiBuilder::new().max_rect(body.with_max_y(body.top() + 40.0)));
            super::jam::order_row(app, &mut row, PAD);
            body.min.y += 44.0;
        }
        if app.queue.entries.is_empty() {
            app.queue.sel.clear();
            ui.painter().text(body.center(), egui::Align2::CENTER_CENTER, crate::tr!("ui-empty-queue"), theme::regular(16.0), theme::text_dim());
        } else {
            self.songs(app, ui, body, fill, accent, now);
        }
        let fade = body.with_min_y(body.bottom() - FOOT);
        super::shell::vgradient(ui.painter(), fade, Color32::TRANSPARENT, fill);
        // The buttons change places with those for the picks.
        if app.queue.sel.on { pick_buttons(app, ui, buttons) } else { self.play_buttons(app, ui, buttons, accent) }
    }

    fn heading(&mut self, app: &mut App, ui: &mut Ui, head: Rect, accent: Color32, from: Option<(&'static str, String, Target)>) {
        let bar = Rect::from_center_size(pos2(head.center().x, head.top() + 10.0), vec2(38.0, 4.0));
        ui.painter().rect_filled(bar, 2.0, theme::glass(0.28));
        let (left, cy) = (head.left() + PAD, head.top() + 41.0);
        let mut right = head.right() - PAD;
        let picking = app.queue.sel.on;
        if picking {
            let r = Rect::from_center_size(pos2(right - 14.0, cy), Vec2::splat(44.0));
            let x = named(ui.interact(r, layer().id.with("done"), Sense::click()), crate::tr!("ui-done-selecting"));
            icon_at(ui, r.center(), icon::X, 24.0, if x.is_pointer_button_down_on() { theme::text_dim() } else { theme::text() });
            right = r.left() - 4.0;
            let (n, picked) = (songs_to_pick(&app.queue), app.queue.sel.rows.len());
            if n > 0 {
                let all = picked < n;
                if pill(ui, &mut right, cy, if all { crate::tr!("ui-select-all") } else { crate::tr!("ui-select-none") }) {
                    let first = app.queue.entries.len() - n;
                    app.queue.sel.rows = if all { (first..first + n).collect() } else { Default::default() };
                }
            }
            if x.clicked() {
                app.queue.sel.clear();
            }
        } else {
            if songs_to_pick(&app.queue) > 0 && pill(ui, &mut right, cy, crate::tr!("ui-edit")) {
                app.queue.sel.start();
            }
            if app.queue.has_added() && !app.jam.guest() && pill(ui, &mut right, cy, crate::tr!("settings-clear")) {
                app.actions.push(Action::QueueClear);
            }
        }
        let title = if picking { crate::tr!("queue-edit") } else { crate::tr!("ui-queue") };
        widgets::text_at_elided(ui, pos2(left, cy - 14.5), title, theme::bold(23.0), theme::text(), right - left);
        let under = pos2(left, head.top() + 65.0);
        let width = head.right() - PAD - left;
        if picking {
            let count = app.queue.sel.rows.len();
            let text = if count == 0 { crate::tr!("ui-select-songs").to_owned() } else { crate::tr!("ui-selected-count", count = count) };
            widgets::text_at_elided(ui, under, &text, theme::semibold(14.0), if count == 0 { theme::text_dim() } else { accent }, width);
        } else if let Some((label, name, target)) = from {
            let (l, _) = widgets::text_at_elided(ui, under, label, theme::regular(14.0), theme::text_dim(), width);
            let (r, _) = widgets::text_at_elided(ui, pos2(l.right() + 6.0, under.y), &name, theme::semibold(14.0), theme::text(), width - l.width() - 6.0);
            if named(ui.interact(r.expand2(vec2(4.0, 8.0)), layer().id.with("from"), Sense::click()), &name).clicked() {
                app.queue_open = false;
                // Liked Music is Library › Songs, where it was played from.
                let liked = matches!(&target, Target::Playlist(id) if id == super::lists::LIKED_MUSIC);
                app.actions.push(if liked { Action::Go(Page::Library(LibTab::Songs)) } else { Action::Open(target) });
            }
        }
    }

    fn songs(&mut self, app: &mut App, ui: &mut Ui, body: Rect, fill: Color32, accent: Color32, now: f64) {
        let (editing, deleting) = (app.editing(), app.deleting().map(str::to_owned));
        let lists = &app.lists;
        let seen = Seen {
            queue: &app.queue,
            now,
            playing: app.playing(),
            loading: app.loading(),
            accent,
            fill,
            liked: &app.liked,
            hidden: &app.hidden_tracks,
            guest: app.jam.guest(),
            // Songs played from your own playlist can come out of it, by their row.
            own_row: &|e| e.row.clone().filter(|r| editing && super::collections::own_row_in(lists, deleting.as_deref(), r).is_some()).map(widgets::PlaylistRemove::Queued),
            edit: theme::anim_bool(ui.ctx(), "queue-edit", app.queue.sel.on, 0.2),
        };
        let mut acts = Vec::new();
        let mut inner = ui.new_child(UiBuilder::new().max_rect(body));
        inner.set_clip_rect(body.intersect(ui.clip_rect()));
        let picked = self.list.show(&mut inner, &seen, self.pull.is_some(), &mut acts);
        app.actions.append(&mut acts);
        if let Some(i) = picked {
            app.queue.sel.pick(i, false);
        }
    }

    fn play_buttons(&mut self, app: &mut App, ui: &mut Ui, at: Rect, accent: Color32) {
        // Not in a jam: pausing would pause everyone in it.
        let timer = !app.jam.active();
        let n = 2 + usize::from(timer);
        let gap = 10.0;
        let w = (at.width() - gap * (n - 1) as f32) / n as f32;
        let slot = |i: usize| Rect::from_min_size(at.min + vec2(i as f32 * (w + gap), 0.0), vec2(w, at.height()));
        let on = |on: bool| if on { accent } else { theme::text() };
        let shuffled = app.queue.shuffled();
        let c = on(shuffled);
        if button(ui, slot(0), "shuffle", crate::tr!("ui-shuffle"), c, |ui, p| icon_at(ui, p, icon::SHUFFLE, 22.0, c)).clicked() {
            app.toggle_shuffle();
            self.list.afresh = true;
        }
        let (glyph, repeats) = match app.queue.repeat {
            Repeat::Off => (icon::REPEAT, false),
            Repeat::All => (icon::REPEAT, true),
            Repeat::One => (icon::REPEAT_1, true),
        };
        let c = on(repeats);
        if button(ui, slot(1), "repeat", crate::tr!("ui-repeat"), c, |ui, p| icon_at(ui, p, glyph, 22.0, c)).clicked() {
            app.queue.repeat = app.queue.repeat.next();
        }
        if timer {
            let left = if app.sleep.is_some() { super::nowplaying::sleep_left(app.sleep) } else { crate::tr!("queue-timer").to_owned() };
            let c = on(app.sleep.is_some());
            let resp = button(ui, slot(2), "timer", &left, c, |ui, p| vector::lucide(ui, TIMER, p, 23.0, c));
            let mut pick = None;
            widgets::menu_popup(&resp).align(egui::RectAlign::TOP_END).show(|ui| {
                widgets::menu_body(ui, 220.0);
                pick = super::nowplaying::sleep_choices(ui, app.sleep);
            });
            if let Some(sleep) = pick {
                app.set_sleep(sleep);
            }
        }
    }
}

/// How many songs Edit has to pick from: those after the one playing.
fn songs_to_pick(q: &Queue) -> usize {
    q.entries.len() - q.index.map_or(0, |i| i + 1).min(q.entries.len())
}

/// A small rounded button that ends at `right`, which moves on to where the next one ends.
/// Whether it was tapped.
fn pill(ui: &Ui, right: &mut f32, cy: f32, text: &str) -> bool {
    let g = widgets::galley(ui, text, theme::semibold(14.0), theme::text(), 180.0);
    let r = Rect::from_min_max(pos2(*right - g.size().x - 28.0, cy - 16.0), pos2(*right, cy + 16.0));
    *right = r.left() - 8.0;
    let resp = named(ui.interact(r.expand2(vec2(3.0, 5.0)), layer().id.with(("pill", text)), Sense::click()), text);
    ui.painter().rect_filled(r, 16.0, theme::glass(if resp.is_pointer_button_down_on() { 0.22 } else { 0.12 }));
    ui.painter().galley(r.center() - g.size() / 2.0, g, theme::text());
    resp.clicked()
}

/// One of the buttons under the list: an icon over a label.
fn button(ui: &Ui, r: Rect, key: &str, label: &str, color: Color32, icon: impl FnOnce(&Ui, Pos2)) -> Response {
    let resp = named(ui.interact(r, layer().id.with(key), Sense::click()), label);
    ui.painter().rect_filled(r, 12.0, theme::glass(if resp.is_pointer_button_down_on() { 0.18 } else { 0.1 }));
    icon(ui, pos2(r.center().x, r.top() + 22.0));
    let g = widgets::galley(ui, label, theme::semibold(12.5), color, r.width() - 12.0);
    ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 8.0 - g.size().y), g, color);
    resp
}

/// What to do with the songs picked, in the buttons' place.
fn pick_buttons(app: &mut App, ui: &mut Ui, at: Rect) {
    let rows: Vec<usize> = app.queue.sel.rows.iter().copied().collect();
    let some = !rows.is_empty();
    let cy = at.center().y;
    let ink = |down: bool, on: bool| theme::with_alpha(theme::text(), if !on { 0.35 } else if down { 0.6 } else { 1.0 });
    let round = |ui: &Ui, x: f32, key: &str, name: &str, glyph: char, on: bool| {
        let r = Rect::from_center_size(pos2(x, cy), Vec2::splat(52.0));
        let resp = named(ui.interact(r, layer().id.with(key), Sense::click()), name);
        ui.painter().circle_filled(r.center(), 26.0, theme::glass(0.12));
        icon_at(ui, r.center(), glyph, 21.0, ink(resp.is_pointer_button_down_on(), on));
        resp.clicked() && on
    };
    // None picked any more; with none picked, done picking.
    if round(ui, at.left() + 26.0, "unpick", if some { crate::tr!("ui-select-none") } else { crate::tr!("ui-done-selecting") }, icon::X, true) {
        if some { app.queue.sel.rows.clear() } else { app.queue.sel.clear() }
    }
    let mut act = None;
    if round(ui, at.left() + 26.0 + 62.0, "to-playlist", crate::tr!("ui-add-playlist"), icon::LIST_PLUS, some) {
        act = Some(Action::AddToPlaylist(rows.iter().filter_map(|&i| app.queue.entries.get(i)).map(|e| e.track.clone()).collect()));
    }
    let mut left = at.left() + 26.0 + 62.0 + 26.0 + 12.0;
    let w = (at.right() - left - 10.0) / 2.0;
    for (label, up) in [(crate::tr!("queue-move-up"), true), (crate::tr!("ui-remove"), false)] {
        let r = Rect::from_min_size(pos2(left, cy - 26.0), vec2(w, 52.0));
        left = r.right() + 10.0;
        let resp = named(ui.interact(r, layer().id.with(("picks", up)), Sense::click()), label);
        ui.painter().rect_filled(r, 26.0, theme::glass(0.12));
        let g = widgets::galley(ui, label, theme::semibold(16.0), Color32::PLACEHOLDER, w - 20.0);
        ui.painter().galley(r.center() - g.size() / 2.0, g, ink(resp.is_pointer_button_down_on(), some));
        if resp.clicked() && some {
            act = Some(if up { Action::QueueUp(rows.clone()) } else { Action::QueueRemoveMany(rows.clone()) });
        }
    }
    if let Some(act) = act {
        // Signed out, adding them to a playlist only asks to sign in: they stay picked.
        if app.logged_in || !matches!(act, Action::AddToPlaylist(_)) {
            app.queue.sel.clear();
        }
        app.actions.push(act);
    }
}

// ------------------------------------------------------------------ the list

/// Where the rows go, in points from the top of the list.
#[derive(Clone, Copy, Debug)]
struct Layout {
    rows: usize,
    /// The first is the song playing, which stays where it is.
    fixed: usize,
    /// How many of autoplay's songs end it.
    auto: usize,
    /// The row held by its bars, the place it has among the others (so many of them come
    /// before it), and whether it's one of autoplay's.
    held: Option<(usize, usize, bool)>,
}

impl Layout {
    /// The first of autoplay's among the rows that aren't held, and how many those are.
    fn split(&self) -> (usize, usize) {
        let (n, auto) = match self.held {
            Some((row, _, _)) => (self.rows - 1, self.auto - usize::from(row >= self.rows - self.auto)),
            None => (self.rows, self.auto),
        };
        (n - auto, auto)
    }

    /// The row held is under the "Next up" heading, with `to` of the others before it.
    fn under(&self, to: usize) -> bool {
        let (first, auto) = self.split();
        auto > 0 && to > first || to == first && self.held.is_some_and(|(_, _, auto)| auto)
    }

    fn y(&self, row: usize) -> f32 {
        let (first, auto) = self.split();
        let (k, past) = match self.held {
            Some((held, to, _)) if row == held => return self.place(to),
            Some((held, to, _)) => {
                let k = row - usize::from(row > held);
                (k, k >= to)
            }
            None => (row, false),
        };
        (k + usize::from(past)) as f32 * ROW + if auto > 0 && k >= first { NEXT_UP } else { 0.0 }
    }

    /// Where the row held goes, with `to` of the others before it.
    fn place(&self, to: usize) -> f32 {
        to as f32 * ROW + if self.under(to) { NEXT_UP } else { 0.0 }
    }

    /// Where the "Next up" heading goes, if there's one.
    fn next_up(&self) -> Option<f32> {
        let (first, auto) = self.split();
        let under = self.held.is_some_and(|(_, to, _)| self.under(to));
        // Nothing to set them apart from, at the very top.
        let above = first + usize::from(self.held.is_some() && !under);
        ((auto > 0 || under) && above > 0).then_some(above as f32 * ROW)
    }

    fn height(&self) -> f32 {
        self.rows as f32 * ROW + if self.next_up().is_some() { NEXT_UP } else { 0.0 }
    }

    /// The place nearest to `y` for the row held.
    fn nearest(&self, y: f32) -> usize {
        let last = self.rows - 1;
        let near = |y: f32| (y / ROW).round().max(0.0) as usize;
        let mut best = (f32::INFINITY, self.fixed);
        for at in [near(y), near(y - NEXT_UP)] {
            for to in at.saturating_sub(1)..=at + 1 {
                let to = to.clamp(self.fixed.min(last), last);
                let off = (self.place(to) - y).abs();
                if off < best.0 {
                    best = (off, to);
                }
            }
        }
        best.1
    }
}

/// What the list shows besides the songs' order.
struct Seen<'a> {
    queue: &'a Queue,
    now: f64,
    playing: bool,
    loading: bool,
    accent: Color32,
    /// The sheet's own colour.
    fill: Color32,
    liked: &'a HashSet<String>,
    hidden: &'a HashSet<String>,
    /// A guest in a jam: the order is the host's.
    guest: bool,
    own_row: &'a dyn Fn(&Entry) -> Option<widgets::PlaylistRemove>,
    /// How far the circles songs are picked by have come in: 0 to 1.
    edit: f32,
}

/// Where a row is drawn, and since when.
#[derive(Clone, Copy)]
struct Drawn {
    y: f32,
    since: f64,
}

/// The row held by its bars.
#[derive(Clone, Copy)]
struct Held {
    key: u64,
    /// The row it was last frame.
    row: usize,
    /// How far down the row the finger has it.
    grip: f32,
    y: f32,
    /// How many of the others come before it.
    to: usize,
}

/// A row swiped out, sliding off as the ones below close up.
struct Gone {
    entry: Entry,
    row: usize,
    y: f32,
    height: f32,
    dx: f32,
    /// Where its trash can was.
    icon: f32,
}

#[derive(Default)]
struct List {
    /// Where each row near the view is, by its entry's number: they glide to their places.
    rows: HashMap<u64, Drawn>,
    /// Entries numbered from here on have joined since the last frame.
    newest: u64,
    /// How far down it's scrolled.
    offset: f32,
    /// The first row in view: its entry's number, its place and which row it was. The list
    /// stays on it as songs above it go.
    anchor: Option<(u64, f32, usize)>,
    /// Where the "Next up" heading is.
    next_up: Option<f32>,
    held: Option<Held>,
    gone: Vec<Gone>,
    /// The song tapped plays now: back to the top, where it goes.
    to_top: bool,
    /// The songs are in another order altogether: they're there at once.
    afresh: bool,
}

/// Which of `rows` has the number `key`: most likely still `row`.
fn find(rows: &[Entry], key: u64, row: usize) -> Option<usize> {
    if rows.get(row).is_some_and(|e| e.key == key) { Some(row) } else { rows.iter().position(|e| e.key == key) }
}

impl List {
    /// The song playing and what comes after it. `busy`: the finger's on something else.
    /// The song picked, if one was.
    fn show(&mut self, ui: &mut Ui, seen: &Seen, busy: bool, acts: &mut Vec<Action>) -> Option<usize> {
        let q = seen.queue;
        let start = q.index.unwrap_or(0).min(q.entries.len());
        let rows = &q.entries[start..];
        let fixed = usize::from(q.index.is_some());
        let held = self.held.and_then(|h| find(rows, h.key, h.row)).filter(|&r| r >= fixed);
        if let Some((h, row)) = self.held.as_mut().zip(held) {
            (h.row, h.to) = (row, h.to.clamp(fixed, rows.len() - 1));
        } else {
            // It's gone, or it's playing.
            self.held = None;
        }
        let place = Layout { rows: rows.len(), fixed, auto: q.auto_tail(), held: self.held.map(|h| (h.row, h.to, rows[h.row].auto && !rows[h.row].queued())) };
        let mut scroll = None;
        if std::mem::take(&mut self.to_top) {
            self.shift(-self.offset);
            scroll = Some(0.0);
        } else if let Some((key, was, row)) = self.anchor
            && self.offset > ROW / 2.0
            && let Some(row) = find(rows, key, row)
        {
            let by = (place.y(row) - was).max(-self.offset);
            if by != 0.0 {
                self.shift(by);
                scroll = Some(self.offset + by);
            }
        }
        let mut area = egui::ScrollArea::vertical().id_salt("queue-rows").auto_shrink(false).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        if busy || self.held.is_some() {
            area = area.scroll_source(ScrollSource { drag: DragScroll::Never, ..Default::default() });
        }
        if let Some(y) = scroll {
            area = area.vertical_scroll_offset(y);
        }
        let view = ui.max_rect();
        let out = area.show(ui, |ui| {
            phone::list(ui);
            self.draw(ui, seen, rows, start, place, view, acts)
        });
        self.offset = out.state.unclamped_offset().y;
        out.inner
    }

    /// Everything `by` further down the list, which scrolls as far: it stays where it is.
    fn shift(&mut self, by: f32) {
        self.rows.values_mut().for_each(|d| d.y += by);
        self.gone.iter_mut().for_each(|g| g.y += by);
        self.next_up = self.next_up.map(|y| y + by);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, ui: &mut Ui, seen: &Seen, rows: &[Entry], start: usize, mut place: Layout, view: Rect, acts: &mut Vec<Action>) -> Option<usize> {
        let ctx = ui.ctx().clone();
        let content = place.height() + FOOT;
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), content), Sense::hover());
        let top = all.top();
        let offset = view.top() - top;
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let ease = if theme::anim_off() { 1.0 } else { 1.0 - (-dt * GLIDE * theme::anim_speed()).exp() };
        let let_go = self.pull(ui, &mut place, top, view, (offset, content), dt);

        // The rows in view and a few past either end, which come in as others move.
        let first = ((offset / ROW).floor() - 3.0).max(0.0) as usize;
        let last = ((((offset + view.height()) / ROW).ceil() + 3.0).max(0.0) as usize).min(rows.len());
        let first = first.min(last);
        let held = self.held.map(|h| h.row);
        let known = |r: usize| rows.get(r).is_some_and(|e| self.rows.contains_key(&e.key));
        let none = !(first..last).any(known);
        let mut drawn: HashMap<u64, Drawn> = HashMap::with_capacity(last - first + 1);
        let mut shown: Vec<(usize, f32, f32)> = Vec::with_capacity(last - first + 1);
        let mut anchor = None;
        let mut moving = false;
        // How far from its place the row above was: one from out of sight comes along with it.
        let mut along = 0.0;
        for r in (first..last).chain(held.filter(|r| !(first..last).contains(r))) {
            let (key, to) = (rows[r].key, place.y(r));
            let mut d = match self.rows.get(&key).filter(|_| !drawn.contains_key(&key) && !self.afresh) {
                Some(&d) => d,
                None if none && !self.afresh => Drawn { y: to, since: f64::NEG_INFINITY },
                // It joined, or it's back: it shows where it belongs, as the others make room.
                None if self.afresh || key >= self.newest || known(r + 1) && (r == 0 || known(r - 1)) => Drawn { y: to, since: seen.now },
                None => Drawn { y: to + along, since: f64::NEG_INFINITY },
            };
            if let Some(h) = self.held.filter(|h| h.row == r) {
                d.y = h.y;
            } else {
                along = d.y - to;
                d.y = if along.abs() < 0.3 { to } else { to + along * (1.0 - ease) };
                if anchor.is_none() && d.y + ROW > offset {
                    anchor = Some((key, to, r));
                }
            }
            let shows = if theme::anim_off() { 1.0 } else { (((seen.now - d.since) / theme::secs(SHOW)) as f32).clamp(0.0, 1.0) };
            moving |= d.y != to || shows < 1.0;
            drawn.insert(key, d);
            shown.push((r, d.y, shows));
        }
        (self.rows, self.anchor, self.newest, self.afresh) = (drawn, anchor, Entry::next_key(), false);

        let row_at = |y: f32| Rect::from_x_y_ranges(all.x_range(), Rangef::new(top + y, top + y + ROW));
        moving |= self.draw_gone(ui, seen, rows, &row_at, dt, ease);
        self.next_up = place.next_up().map(|to| match self.next_up {
            Some(y) if (y - to).abs() > 0.3 => {
                moving = true;
                y + (to - y) * ease
            }
            _ => to,
        });
        if let Some(y) = self.next_up {
            let at = pos2(all.left() + PAD, top + y);
            ui.painter().hline(Rangef::new(at.x, all.right() - PAD), at.y + 9.0, Stroke::new(1.0, theme::glass_panel(0.12)));
            widgets::text_at_elided(ui, at + vec2(0.0, 20.0), crate::tr!("queue-next-up"), theme::semibold(14.0), theme::text_dim(), all.width() - 2.0 * PAD);
        }

        let mut picked = None;
        // The row held last, over the others.
        shown.sort_by_key(|&(r, ..)| Some(r) == held);
        for (r, y, shows) in shown {
            let rect = row_at(y);
            if !view.intersects(rect) {
                continue;
            }
            self.row(ui, seen, &rows[r], (start + r, r, y), rect, shows, acts, &mut picked);
        }
        if let Some(moved) = let_go
            && let Some(h) = self.held.take()
        {
            let (from, to) = (start + h.row, start + h.to);
            if moved && from != to {
                let e = &rows[h.row];
                acts.push(Action::QueueMove { from, gap: if to > from { to + 1 } else { to }, id: e.track.id.clone(), entry: e.jam_id().map(str::to_owned) });
            }
        }
        if moving {
            ctx.request_repaint();
        }
        picked
    }

    /// The row held goes with the finger, and the list scrolls when that's near an end of
    /// it. `Some` once it's let go: whether it stays where it is, or the finger was taken away.
    fn pull(&mut self, ui: &Ui, place: &mut Layout, top: f32, view: Rect, (offset, content): (f32, f32), dt: f32) -> Option<bool> {
        let h = self.held.as_mut()?;
        let (at, down, let_go) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down() && i.pointer.latest_pos().is_some(), i.pointer.primary_released()));
        if (down || let_go) && let Some(at) = at {
            let ends = (place.place(place.fixed.min(place.rows - 1)), place.place(place.rows - 1));
            h.y = (at.y - top - h.grip).clamp(ends.0 - ROW * 0.4, ends.1 + ROW * 0.4);
            let to = place.nearest(h.y);
            if to != h.to {
                h.to = to;
                phone::tap(Tap::Step);
            }
            if let Some(held) = &mut place.held {
                held.1 = to;
            }
            let by = super::row_drag::edge_speed(at.y, view.top(), view.bottom()) * dt;
            let by = by.clamp(-(content - view.height() - offset).max(0.0), offset.max(0.0));
            if by != 0.0 && !let_go {
                ui.scroll_with_delta_animation(vec2(0.0, by), ScrollAnimation::none());
            }
        }
        ui.ctx().request_repaint();
        (!down || let_go).then_some(let_go)
    }

    /// The rows swiped out, as far as they still show. Whether any does.
    fn draw_gone(&mut self, ui: &mut Ui, seen: &Seen, rows: &[Entry], row_at: &dyn Fn(f32) -> Rect, dt: f32, ease: f32) -> bool {
        // One the queue kept after all is a row as before.
        self.gone.retain_mut(|g| {
            g.height *= 1.0 - ease;
            g.height > 1.0 && !rows.get(g.row).is_some_and(|e| e.key == g.entry.key)
        });
        for g in &mut self.gone {
            let rect = row_at(g.y);
            g.dx += (-1.1 * rect.width() - g.dx) * (1.0 - (-dt * 26.0).exp());
            let strip = rect.with_max_y(rect.top() + g.height);
            let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
            ui.set_clip_rect(strip.intersect(ui.clip_rect()));
            swipe::leaving(&ui, rect, g.icon, g.height / ROW);
            ui.painter().rect_filled(rect.translate(vec2(g.dx, 0.0)), 0.0, seen.fill);
            paint(&mut ui, &g.entry, rect.translate(vec2(g.dx, 0.0)), seen, Row { id: Id::unique(("queue-gone", g.entry.key)), current: false, bars: true, shows: 1.0 });
        }
        !self.gone.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut Ui, seen: &Seen, e: &Entry, (i, r, y): (usize, usize, f32), rect: Rect, shows: f32, acts: &mut Vec<Action>, picked: &mut Option<usize>) {
        let ctx = ui.ctx().clone();
        let id = Id::unique(("queue-row", e.key));
        let current = Some(i) == seen.queue.index;
        let picking = seen.queue.sel.on;
        let bars = !current && !seen.guest;
        let held = self.held.is_some_and(|h| h.key == e.key);
        let hit = if bars { rect.with_max_x(rect.right() - BARS) } else { rect };
        let resp = named(ui.interact(hit, id, Sense::click()), &widgets::song_name(&e.track.title, e.track.explicit));
        if bars {
            let grip = ui.interact(rect.with_min_x(hit.right()), id.with("bars"), Sense::drag());
            if grip.drag_started()
                && self.held.is_none()
                && let (Some(at), Some(since)) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.press_start_time()))
            {
                swipe::taken(&ctx, since);
                swipe::stop_list(ui);
                self.held = Some(Held { key: e.key, row: r, grip: at.y - rect.top(), y, to: r });
                phone::tap(Tap::Bump);
                ctx.request_repaint();
            }
        }
        let mut s = Swiped::default();
        if !current && !picking && !held {
            s = swipe::row(ui, id.with("swipe"), hit, !e.queued(), !seen.guest);
            match s.done {
                Some(Side::Right) => acts.push(Action::Enqueue(e.track.clone())),
                Some(Side::Left) => {
                    acts.push(Action::QueueRemove(i));
                    self.gone.push(Gone { entry: e.clone(), row: r, y, height: ROW, dx: s.dx, icon: rect.right() + s.dx / 2.0 });
                }
                None => {}
            }
            swipe::beside(ui, id.with("swipe"), rect, rect.x_range(), &s);
        }
        let at = rect.translate(vec2(s.dx, 0.0));
        if held {
            ui.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 18, spread: 0, color: theme::shade(0.5) }.as_shape(rect, 0.0));
            ui.painter().rect_filled(rect, 0.0, theme::over(theme::glass(0.1), seen.fill));
        } else {
            // Under a finger that stays put: one on its way to scroll lights nothing up.
            const REST: f64 = 0.07;
            let since = ui.input(|i| i.pointer.press_start_time().map(|t| i.time - t)).filter(|_| resp.is_pointer_button_down_on());
            if since.is_some_and(|s| s < REST) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(REST));
            }
            let lit = theme::anim_bool(&ctx, id.with("lit"), since.is_some_and(|s| s >= REST), 0.1);
            if lit > 0.0 {
                ui.painter().rect_filled(at, 0.0, theme::glass(0.07 * lit));
            }
        }
        paint(ui, e, at, seen, Row { id: id.with("paint"), current, bars, shows });
        if resp.clicked() {
            if picking {
                *picked = Some(i).filter(|_| !current).or(*picked);
            } else if current {
                acts.push(Action::TogglePlay);
            } else {
                acts.push(Action::QueueJump(i));
                // A guest's is only asked for.
                self.to_top = !seen.guest;
            }
        }
        if !picking {
            let remove = (seen.own_row)(e);
            widgets::context_popup(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                widgets::song_menu(ui, &e.track, None, seen.liked.contains(&e.track.id), remove.as_ref(), (!current).then_some(i), acts);
            });
        }
    }
}

/// How a row is drawn, besides its song.
struct Row {
    id: Id,
    current: bool,
    bars: bool,
    /// How much of it shows yet: 0 to 1.
    shows: f32,
}

fn paint(ui: &mut Ui, e: &Entry, rect: Rect, seen: &Seen, o: Row) {
    let clip = ui.clip_rect();
    let mut ui = ui.new_child(UiBuilder::new().scope_id(o.id).max_rect(rect));
    ui.set_clip_rect(clip);
    let t = &e.track;
    ui.multiply_opacity(o.shows * if seen.hidden.contains(&t.id) { 0.45 } else { 1.0 });
    let ui = &ui;
    let cy = rect.center().y;
    let mut x = rect.left() + PAD;
    if seen.edit > 0.0 {
        // The song playing stays where it is: nothing to pick it for.
        if !o.current {
            let on = seen.queue.sel.rows.iter().any(|&i| seen.queue.entries.get(i).is_some_and(|p| p.key == e.key));
            circle(ui, pos2(x + 12.0 - 30.0 * (1.0 - seen.edit), cy), on, seen.accent, seen.edit);
        }
        x += 40.0 * seen.edit;
    }
    let cover = Rect::from_min_size(pos2(x, cy - COVER / 2.0), Vec2::splat(COVER));
    widgets::paint_song_cover(ui, cover, t, theme::thumb_radius().min(6.0));
    x = cover.right() + 12.0;
    let end = rect.right() - if o.current || o.bars { BARS } else { PAD };
    let title = pos2(if o.current { x + 24.0 } else { x }, cy - 20.0);
    if o.current {
        widgets::equalizer(ui, Rect::from_min_size(pos2(x, title.y + 3.0), vec2(16.0, 13.5)), seen.now, seen.playing, seen.accent);
    }
    widgets::title_at_elided(ui, title, &t.title, t.explicit, theme::semibold(15.5), if o.current { seen.accent } else { theme::text() }, end - title.x);
    let line = cy + 2.0;
    if e.added {
        added_mark(ui, pos2(x, line + 1.0), seen.accent);
        x += 21.0;
    }
    if crate::downloads::is_listed(t) {
        widgets::download_mark(ui, x, line + 8.5, 1.0);
        x += widgets::DOWNLOAD_MARK_W;
    }
    // A jam's songs say who added them, and Smart shuffle's say so.
    let by = match e.jam.as_ref().and_then(|j| j.by.as_deref()) {
        Some(name) => Some(crate::tr!("player-added-by", name = name)),
        None => seen.queue.is_mixed(&t.id).then(|| crate::tr!("settings-smart-shuffle").to_owned()),
    };
    let artists = t.artist_line();
    let text = match by {
        Some(by) if artists.is_empty() => by,
        Some(by) => format!("{by} • {artists}"),
        None => artists,
    };
    widgets::text_at_elided(ui, pos2(x, line), &text, theme::regular(13.5), theme::text_dim(), end - x);
    if o.current {
        play_button(ui, pos2(rect.right() - PAD - 18.0, cy), seen);
    } else if o.bars {
        let c = rect.right() - PAD - 11.0;
        for dy in [-6.0, 0.0, 6.0] {
            ui.painter().hline(Rangef::new(c - 10.0, c + 10.0), cy + dy, Stroke::new(2.0, theme::text_dim()));
        }
    }
}

/// The circle a song is picked by, on its left.
fn circle(ui: &Ui, c: Pos2, on: bool, accent: Color32, shows: f32) {
    if on {
        ui.painter().circle_filled(c, 12.5, theme::with_alpha(accent, shows));
        icon_at(ui, c, icon::CHECK, 16.0, theme::with_alpha(theme::on_fill(accent), shows));
    } else {
        ui.painter().circle_stroke(c, 11.5, Stroke::new(1.8, theme::with_alpha(theme::text_dim(), shows)));
    }
}

/// The mark of a song added by hand: Spotify's queue icon, in the accent colour.
fn added_mark(ui: &Ui, at: Pos2, accent: Color32) {
    let r = Rect::from_min_size(at, Vec2::splat(15.5));
    ui.painter().rect_filled(r, 3.5, accent);
    let ink = theme::on_fill(accent);
    let x = Rangef::new(r.left() + 3.2, r.right() - 3.2);
    ui.painter().rect_stroke(Rect::from_x_y_ranges(x, Rangef::new(r.top() + 3.4, r.top() + 7.4)), 2.0, Stroke::new(1.3, ink), egui::StrokeKind::Middle);
    for y in [10.0, 12.6] {
        ui.painter().hline(x, r.top() + y, Stroke::new(1.3, ink));
    }
}

/// Pause or play, at the end of the song playing: the whole row's for that.
fn play_button(ui: &Ui, c: Pos2, seen: &Seen) {
    ui.painter().circle_filled(c, 20.0, if theme::light() { theme::text() } else { Color32::WHITE });
    let ink = theme::on_text();
    if seen.loading {
        let turn = seen.now as f32 * 6.0;
        let arc = (0..20).map(|i| c + Vec2::angled(turn + i as f32 * 0.22) * 8.0).collect();
        ui.painter().add(egui::Shape::line(arc, Stroke::new(2.4, ink)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    } else if seen.playing {
        widgets::pause_bars(ui, c, 8.5, ink);
    } else {
        widgets::play_triangle(ui, c, 8.0, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;
    use egui::{Event, Modifiers, PointerButton, RawInput, TouchPhase};

    fn song(id: &str) -> Track {
        Track { id: id.to_owned(), title: id.to_owned(), duration: Some(200), ..Default::default() }
    }

    /// `songs` from `playing`, then `added` by hand, then `auto` from autoplay.
    fn queue(songs: usize, playing: usize, added: &[&str], auto: usize) -> Queue {
        let mut q = Queue::new(Repeat::Off);
        q.added_first = true;
        assert!(q.replace((0..songs).map(|i| song(&format!("s{i}"))).collect(), playing, None));
        if auto > 0 {
            let last = q.current().unwrap().id.clone();
            q.add_radio(&last, (0..auto).map(|i| song(&format!("r{i}"))).collect());
        }
        for id in added {
            q.enqueue(song(id));
        }
        q
    }

    /// The song playing and those after it: `+` added by hand, `~` autoplay's.
    fn order(q: &Queue) -> String {
        let mark = |e: &Entry| format!("{}{}", if e.added { "+" } else if e.auto && !e.queued() { "~" } else { "" }, e.track.id);
        q.entries[q.index.unwrap_or(0)..].iter().map(mark).collect::<Vec<_>>().join(" ")
    }

    /// A phone with the sheet up over an app that does as it's told, a frame at a time.
    struct Phone {
        ctx: Context,
        q: Queue,
        sheet: QueueSheet,
        open: bool,
        guest: bool,
        time: f64,
        /// What the list asked for.
        asked: Vec<&'static str>,
        body: Rect,
        top: f32,
        _phone: Box<dyn std::any::Any>,
    }

    impl Phone {
        fn new(q: Queue) -> Self {
            let ctx = Context::default();
            theme::install_fonts(&ctx, "", &[]);
            let mut p = Self { ctx, q, sheet: QueueSheet::default(), open: true, guest: false, time: 1.0, asked: vec![], body: Rect::NOTHING, top: 0.0, _phone: Box::new(phone::pretend()) };
            p.wait(1.0);
            assert_eq!(p.sheet.slide.y, 0.0, "it's up");
            p
        }

        fn frame(&mut self, events: Vec<Event>) {
            let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(467.0, 1012.0))), time: Some(self.time), predicted_dt: 1.0 / 60.0, events, ..Default::default() };
            self.time += 1.0 / 60.0;
            let ctx = self.ctx.clone();
            phone::catch(&ctx, &mut raw.events);
            let mut acts = Vec::new();
            let mut output = ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                let (q, guest, time, body, top) = (&self.q, self.guest, self.time, &mut self.body, &mut self.top);
                acts.clear();
                self.sheet.sheet(&ctx, &mut self.open, |s, ui, at, fill| {
                    s.head = HEAD;
                    *body = Rect::from_min_max(pos2(at.left(), at.top() + HEAD), pos2(at.right(), buttons(at, ui.ctx()).top()));
                    let none = HashSet::new();
                    let seen = Seen { queue: q, now: time, playing: true, loading: false, accent: swipe::GREEN, fill, liked: &none, hidden: &none, guest, own_row: &|_| None, edit: 0.0 };
                    let mut inner = ui.new_child(UiBuilder::new().max_rect(*body));
                    inner.set_clip_rect(*body);
                    s.list.show(&mut inner, &seen, s.pull.is_some(), &mut acts);
                    *top = body.top() - s.list.offset;
                });
            });
            output.textures_delta.clear();
            for a in acts {
                self.asked.push(match a {
                    Action::Enqueue(t) => {
                        self.q.enqueue(t);
                        "add"
                    }
                    Action::QueueRemove(i) => {
                        self.q.remove(i);
                        "remove"
                    }
                    Action::QueueMove { from, gap, id, .. } => {
                        assert_eq!(self.q.entries[from].track.id, id);
                        self.q.move_track(from, gap);
                        "move"
                    }
                    Action::QueueJump(i) => {
                        self.q.go_to(i);
                        "play"
                    }
                    Action::TogglePlay => "pause",
                    _ => "?",
                });
            }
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

        /// A finger from `p` by `by`, in `frames` steps, still down at the end.
        fn drag(&mut self, p: Pos2, by: Vec2, frames: usize) -> Pos2 {
            self.touch(TouchPhase::Start, p);
            self.on(p, by, frames)
        }

        fn on(&mut self, p: Pos2, by: Vec2, frames: usize) -> Pos2 {
            for i in 1..=frames {
                self.touch(TouchPhase::Move, p + by * (i as f32 / frames as f32));
            }
            p + by
        }

        fn swipe(&mut self, p: Pos2, by: Vec2, frames: usize) {
            let at = self.drag(p, by, frames);
            self.touch(TouchPhase::End, at);
        }

        fn tap(&mut self, p: Pos2) {
            self.touch(TouchPhase::Start, p);
            self.touch(TouchPhase::End, p);
        }

        /// In the middle of row `i` (0 is the song playing), at `x`.
        fn row(&self, i: usize, x: f32) -> Pos2 {
            pos2(x, self.top + self.layout().y(i) + ROW / 2.0)
        }

        fn layout(&self) -> Layout {
            Layout { rows: self.q.entries.len() - self.q.index.unwrap_or(0), fixed: usize::from(self.q.index.is_some()), auto: self.q.auto_tail(), held: None }
        }
    }

    #[test]
    fn a_tap_plays_that_song_and_goes_back_to_the_top() {
        let mut p = Phone::new(queue(40, 2, &[], 0));
        // The first touch of all tells egui it's a touch screen.
        p.swipe(p.row(4, 200.0), vec2(0.0, -300.0), 12);
        p.wait(4.0);
        assert!(p.sheet.list.offset > 290.0, "{}", p.sheet.list.offset);
        assert!(p.asked.is_empty(), "{:?}", p.asked);
        let i = (p.sheet.list.offset / ROW) as usize + 3;
        p.tap(p.row(i, 200.0));
        assert_eq!(p.asked, ["play"]);
        assert_eq!(p.q.index, Some(2 + i));
        p.wait(1.0);
        assert_eq!(p.sheet.list.offset, 0.0);
        // The song playing pauses.
        p.tap(p.row(0, 200.0));
        assert_eq!(p.asked, ["play", "pause"]);
    }

    #[test]
    fn a_swipe_to_the_left_takes_a_song_out() {
        let mut p = Phone::new(queue(6, 0, &[], 0));
        // Not far enough: it goes back.
        p.swipe(p.row(2, 300.0), vec2(-60.0, 3.0), 30);
        assert!(p.asked.is_empty());
        p.wait(0.5);
        let at = p.drag(p.row(2, 300.0), vec2(-160.0, 8.0), 20);
        assert!(p.asked.is_empty(), "not before it's let go");
        p.touch(TouchPhase::End, at);
        assert_eq!(p.asked, ["remove"]);
        assert_eq!(order(&p.q), "s0 s1 s3 s4 s5");
        // The rows below close up over it, from where they were.
        let y = |p: &Phone, i: usize| p.sheet.list.rows[&p.q.entries[i].key].y;
        p.frame(vec![]);
        assert!(y(&p, 2) > 2.4 * ROW && y(&p, 2) < 3.0 * ROW, "{}", y(&p, 2));
        assert_eq!(p.sheet.list.gone.len(), 1);
        p.wait(1.0);
        assert_eq!(y(&p, 2), 2.0 * ROW);
        assert!(p.sheet.list.gone.is_empty());
        // The song playing can't be.
        p.swipe(p.row(0, 300.0), vec2(-200.0, 0.0), 12);
        assert_eq!(p.asked, ["remove"]);
    }

    #[test]
    fn a_swipe_to_the_right_adds_the_song_once_more() {
        let mut p = Phone::new(queue(5, 0, &["x"], 0));
        assert_eq!(order(&p.q), "s0 +x s1 s2 s3 s4");
        p.swipe(p.row(4, 100.0), vec2(150.0, -6.0), 20);
        assert_eq!(p.asked, ["add"]);
        assert_eq!(order(&p.q), "s0 +x +s3 s1 s2 s3 s4");
        p.wait(1.0);
        // One that's been added already isn't again.
        p.swipe(p.row(1, 100.0), vec2(150.0, 0.0), 20);
        assert_eq!(p.asked, ["add"]);
        // But it can go.
        p.swipe(p.row(1, 300.0), vec2(-150.0, 0.0), 20);
        assert_eq!(p.asked, ["add", "remove"]);
        assert_eq!(order(&p.q), "s0 +s3 s1 s2 s3 s4");
    }

    #[test]
    fn a_quick_flick_is_enough_and_a_finger_taken_away_does_nothing() {
        let mut p = Phone::new(queue(5, 0, &[], 0));
        p.swipe(p.row(3, 300.0), vec2(-72.0, 2.0), 3);
        assert_eq!(p.asked, ["remove"]);
        p.wait(1.0);
        let at = p.drag(p.row(2, 300.0), vec2(-200.0, 0.0), 20);
        p.touch(TouchPhase::Cancel, at);
        p.wait(1.0);
        assert_eq!(p.asked, ["remove"]);
        // The next is as good as any.
        p.swipe(p.row(2, 300.0), vec2(-200.0, 0.0), 20);
        assert_eq!(p.asked, ["remove", "remove"]);
    }

    #[test]
    fn up_and_down_scrolls_whatever_way_the_finger_goes_from_there() {
        let mut p = Phone::new(queue(40, 0, &[], 0));
        p.tap(pos2(230.0, 990.0));
        let at = p.drag(p.row(6, 300.0), vec2(4.0, -60.0), 6);
        let at = p.on(at, vec2(-200.0, 0.0), 12);
        assert!((p.sheet.list.offset - 60.0).abs() < 1.0, "{}", p.sheet.list.offset);
        p.touch(TouchPhase::End, at);
        assert!(p.asked.is_empty());
        // Sideways first, it's a swipe: the list stays where it is.
        let offset = p.sheet.list.offset;
        let at = p.drag(p.row(6, 300.0), vec2(-40.0, 0.0), 6);
        let at = p.on(at, vec2(-20.0, -200.0), 12);
        assert!((p.sheet.list.offset - offset).abs() < 1.0);
        let at = p.on(at, vec2(40.0, 0.0), 12);
        p.touch(TouchPhase::End, at);
        assert!(p.asked.is_empty(), "{:?}", p.asked);
    }

    #[test]
    fn a_finger_on_a_gliding_list_stops_it_and_can_swipe_a_row_right_away() {
        let mut p = Phone::new(queue(200, 0, &[], 0));
        p.tap(pos2(230.0, 990.0));
        p.swipe(pos2(200.0, 800.0), vec2(0.0, -400.0), 10);
        p.wait(0.2);
        let gliding = p.sheet.list.offset;
        p.wait(0.05);
        assert!(p.sheet.list.offset > gliding + 20.0);
        // It stops, and that's all.
        p.tap(pos2(200.0, 500.0));
        p.wait(0.1);
        let stopped = p.sheet.list.offset;
        p.wait(0.5);
        assert_eq!(p.sheet.list.offset, stopped);
        assert!(p.asked.is_empty(), "{:?}", p.asked);
        // Going again, a swipe takes the row under the finger, and that stops it as well.
        p.swipe(pos2(200.0, 800.0), vec2(0.0, -400.0), 10);
        p.wait(0.2);
        let at = p.drag(pos2(300.0, 500.0), vec2(-30.0, 0.0), 3);
        let i = ((at.y - p.top) / ROW) as usize;
        let id = p.q.entries[i].track.id.clone();
        let stopped = p.sheet.list.offset;
        let at = p.on(at, vec2(-150.0, 0.0), 20);
        assert_eq!(p.sheet.list.offset, stopped);
        p.touch(TouchPhase::End, at);
        assert_eq!(p.asked, ["remove"]);
        assert!(!p.q.entries.iter().any(|e| e.track.id == id));
        // Once it's still, a tap is a tap.
        p.wait(1.0);
        p.tap(pos2(200.0, 500.0));
        assert_eq!(p.asked, ["remove", "play"]);
    }

    #[test]
    fn the_bars_take_a_song_to_another_place() {
        let mut p = Phone::new(queue(6, 0, &["x"], 3));
        assert_eq!(order(&p.q), "s0 +x s1 s2 s3 s4 s5 ~r0 ~r1 ~r2");
        let bars = 440.0;
        // Held from the first touch on, wherever the finger goes to the side.
        let at = p.drag(p.row(3, bars), vec2(-30.0, 2.0 * ROW), 20);
        assert_eq!(p.sheet.list.held.map(|h| h.to), Some(5));
        assert!(p.asked.is_empty());
        p.touch(TouchPhase::End, at);
        assert_eq!(p.asked, ["move"]);
        assert_eq!(order(&p.q), "s0 +x s1 s3 s4 s2 s5 ~r0 ~r1 ~r2");
        p.wait(1.0);
        // Among the ones added, it's one of them.
        p.swipe(p.row(3, bars), vec2(0.0, -2.0 * ROW), 20);
        assert_eq!(order(&p.q), "s0 +s3 +x s1 s4 s2 s5 ~r0 ~r1 ~r2");
        p.wait(1.0);
        // Never above the song playing.
        p.swipe(p.row(4, bars), vec2(0.0, -600.0), 30);
        assert_eq!(p.q.current().map(|t| t.id.as_str()), Some("s0"));
        assert_eq!(order(&p.q), "s0 +s4 +s3 +x s1 s2 s5 ~r0 ~r1 ~r2");
        // Back where it was is nowhere.
        p.wait(1.0);
        p.asked.clear();
        let at = p.drag(p.row(5, bars), vec2(0.0, 150.0), 10);
        let at = p.on(at, vec2(0.0, -150.0), 10);
        p.touch(TouchPhase::End, at);
        assert!(p.asked.is_empty());
    }

    #[test]
    fn a_row_held_near_the_end_of_the_list_scrolls_it() {
        let mut p = Phone::new(queue(40, 0, &[], 0));
        let start = p.row(3, 440.0);
        let at = p.drag(start, pos2(440.0, p.body.bottom() - 5.0) - start, 20);
        for _ in 0..90 {
            p.touch(TouchPhase::Move, at);
        }
        assert!(p.sheet.list.offset > 500.0, "{}", p.sheet.list.offset);
        let to = p.sheet.list.held.unwrap().to;
        assert!(to > 15, "{to}");
        p.touch(TouchPhase::End, at);
        // It scrolls on in the frame that lets it go too.
        let now = p.q.entries.iter().position(|e| e.track.id == "s3").unwrap();
        assert!((to..=to + 1).contains(&now), "{now} {to}");
        // It's where it was let go, and nothing jumps.
        let y = p.sheet.list.rows[&p.q.entries[now].key].y;
        assert!((y - now as f32 * ROW).abs() < ROW, "{y}");
    }

    #[test]
    fn pulled_down_at_its_top_the_sheet_goes() {
        let mut p = Phone::new(queue(40, 0, &[], 0));
        // A little way: it comes back up.
        let at = p.drag(p.row(4, 200.0), vec2(3.0, 90.0), 20);
        assert!(p.sheet.slide.y > 70.0, "{}", p.sheet.slide.y);
        for _ in 0..12 {
            p.touch(TouchPhase::Move, at);
        }
        p.touch(TouchPhase::End, at);
        assert!(p.open);
        p.wait(1.0);
        assert_eq!(p.sheet.slide.y, 0.0);
        // Scrolled down, the list goes first.
        p.swipe(p.row(6, 200.0), vec2(0.0, -200.0), 40);
        p.wait(2.0);
        let was = p.sheet.list.offset;
        p.swipe(p.body.center(), vec2(0.0, 90.0), 60);
        assert_eq!(p.sheet.slide.y, 0.0);
        assert!(p.sheet.list.offset < was - 60.0);
        // Far enough, or fast enough, and it's gone.
        let mut p = Phone::new(queue(40, 0, &[], 0));
        p.swipe(p.row(2, 200.0), vec2(0.0, 400.0), 60);
        assert!(!p.open);
        p.wait(1.0);
        assert!(!p.sheet.shown());
        let mut p = Phone::new(queue(40, 0, &[], 0));
        p.swipe(p.row(2, 200.0), vec2(0.0, 120.0), 6);
        assert!(!p.open);
        assert!(p.asked.is_empty());
        // A tap above it does as well.
        let mut p = Phone::new(queue(4, 0, &[], 0));
        p.tap(pos2(200.0, 40.0));
        assert!(!p.open);
    }

    #[test]
    fn a_guest_adds_songs_and_leaves_the_order_to_the_host() {
        let mut p = Phone::new(queue(6, 0, &[], 0));
        p.guest = true;
        p.wait(0.1);
        p.swipe(p.row(2, 300.0), vec2(-200.0, 0.0), 20);
        p.swipe(p.row(2, 440.0), vec2(0.0, 150.0), 20);
        assert!(p.asked.is_empty(), "{:?}", p.asked);
        assert!(p.open);
        p.swipe(p.row(2, 100.0), vec2(200.0, 0.0), 20);
        assert_eq!(p.asked, ["add"]);
    }

    #[test]
    fn songs_that_go_above_leave_the_list_where_it_is() {
        let mut p = Phone::new(queue(60, 0, &[], 0));
        p.tap(pos2(230.0, 990.0));
        p.swipe(pos2(200.0, 800.0), vec2(0.0, -500.0), 30);
        p.wait(4.0);
        let at = |p: &Phone, id: &str| {
            let key = p.q.entries.iter().find(|e| e.track.id == id).unwrap().key;
            p.top + p.sheet.list.rows[&key].y
        };
        let seen = p.q.entries[(p.sheet.list.offset / ROW) as usize + 2].track.id.clone();
        let was = at(&p, &seen);
        // The next one plays, and what was playing goes.
        p.q.go_to(1);
        for _ in 0..30 {
            p.frame(vec![]);
            assert!((at(&p, &seen) - was).abs() < 0.6, "{} from {was}", at(&p, &seen));
        }
    }

    #[test]
    fn every_row_has_a_place_of_its_own() {
        for rows in 1..8 {
            for fixed in 0..=1 {
                for auto in 0..=rows - fixed.min(rows) {
                    let still = Layout { rows, fixed, auto, held: None };
                    let mut all = vec![still];
                    for held in fixed..rows {
                        all.extend((fixed..rows).flat_map(|to| [false, true].map(|a| Layout { held: Some((held, to, a && held >= rows - auto)), ..still })));
                    }
                    for l in all {
                        let mut at: Vec<(f32, f32)> = (0..rows).map(|r| (l.y(r), ROW)).chain(l.next_up().map(|y| (y, NEXT_UP))).collect();
                        at.sort_by(|a, b| a.0.total_cmp(&b.0));
                        // With nothing above it the heading isn't there, and its room is.
                        let mut y = at[0].0;
                        for (top, height) in at {
                            assert_eq!(top, y, "{l:?}");
                            y += height;
                        }
                        if let Some((_, to, _)) = l.held {
                            assert_eq!(l.nearest(l.place(to)), to, "{l:?}");
                            assert_eq!(l.nearest(l.place(to) + 0.4 * ROW).max(to), l.nearest(l.place(to) + 0.4 * ROW), "{l:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_row_let_go_is_where_the_queue_has_it() {
        for added in [&[][..], &["x"], &["x", "y"]] {
            for auto in 0..4 {
                let q = queue(4, 0, added, auto);
                let n = q.entries.len();
                for from in 1..n {
                    for to in 1..n {
                        let mut q = queue(4, 0, added, auto);
                        let keys: Vec<u64> = q.entries.iter().map(|e| e.key).collect();
                        let held = Layout { rows: n, fixed: 1, auto: q.auto_tail(), held: Some((from, to, q.entries[from].auto && !q.entries[from].queued())) };
                        q.move_track(from, if to > from { to + 1 } else { to });
                        let after = Layout { rows: n, fixed: 1, auto: q.auto_tail(), held: None };
                        for (r, key) in keys.iter().enumerate() {
                            let now = q.entries.iter().position(|e| e.key == *key).unwrap();
                            assert_eq!(held.y(r), after.y(now), "row {r}, {from} to {to} of {n} ({} added, {auto} autoplay's): {}", added.len(), order(&q));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_sheet_comes_up_without_bouncing() {
        let mut s = Slide { y: 800.0, v: 0.0 };
        let mut was = s.y;
        let mut frames = 0;
        while !s.step(0.0, 1.0 / 120.0) {
            assert!(s.y <= was && s.y >= -0.5, "{s:?}");
            was = s.y;
            frames += 1;
        }
        assert!((30..90).contains(&frames), "{frames}");
        // Flicked away, it goes on at the finger's speed.
        let mut s = Slide { y: 100.0, v: 2000.0 };
        s.step(800.0, 1.0 / 120.0);
        assert!(s.y > 112.0, "{s:?}");
    }
}
