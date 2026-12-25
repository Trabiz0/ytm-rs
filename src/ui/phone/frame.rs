//! A phone's own layout, held upright: the page from edge to edge under what's pinned over it,
//! the card with what's playing, and the tabs. A finger in from the left edge pulls the page
//! away, back to the one before.

use egui::emath::TSTransform;
use egui::{Color32, Context, Id, LayerId, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use super::super::{App, pages, shell, swipe};
use super::sheet::Slide;
use super::strip::CLEAR;
use super::tabs::Way;
use super::{SIDE, card, head, search, tabs};
use crate::theme;

/// How near the left edge a finger comes down to pull the page back.
const EDGE: f32 = 26.0;
/// How far a page comes in from the side, and how long it takes, seconds.
const ENTERS: f32 = 56.0;
const ENTERS_SECS: f64 = 0.3;

/// A page pulled to the right by its left edge.
#[derive(Default)]
pub struct Pull {
    slide: Slide,
    held: Option<(f64, f32)>,
    /// Let go far enough: it's on its way out.
    leaving: bool,
}

impl Pull {
    /// How far to the right it is this frame, for a finger on `layer` that may pull it `if can`;
    /// and whether it's gone, and the one before it is to come.
    pub fn step(&mut self, ctx: &Context, id: Id, layer: LayerId, can: bool, width: f32) -> (f32, bool) {
        let (since, origin, at) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
        let (let_go, speed, dt) = ctx.input(|i| (i.pointer.primary_released(), i.pointer.velocity().x, i.stable_dt.min(0.05)));
        let edge = ctx.viewport_rect().left();
        if let (Some(since), Some(origin), Some(at)) = (since, origin, at)
            && can
            && self.held.is_none()
            && !self.leaving
            && origin.x - edge < EDGE
            && at.x > origin.x
            && swipe::open(ctx, since)
            && swipe::sets_out(at - origin) == Some(true)
            && ctx.layer_id_at(origin) == Some(layer)
            && !egui::Popup::is_any_open(ctx)
        {
            swipe::taken(ctx, since);
            ctx.set_dragged_id(id);
            self.held = Some((since, origin.x + CLEAR));
        }
        if let Some((press, from)) = self.held {
            let same = since == Some(press) || let_go;
            if same && let Some(at) = at {
                self.slide = Slide { off: (at.x - from).max(0.0), v: 0.0 };
            }
            if !same || !super::finger(ctx) || let_go {
                self.held = None;
                let v = if let_go { speed.clamp(-4000.0, 4000.0) } else { 0.0 };
                self.slide.v = v;
                self.leaving = let_go && (v > 500.0 || self.slide.off > 0.42 * width && v > -200.0);
            }
            ctx.request_repaint();
        } else if self.leaving {
            self.slide.step(width, dt);
            ctx.request_repaint();
            if self.slide.off > 0.8 * width || theme::anim_off() {
                *self = Self::default();
                return (0.0, true);
            }
        } else if self.slide.off != 0.0 && !self.slide.step(0.0, dt) {
            ctx.request_repaint();
        }
        (self.slide.off, false)
    }
}

/// A page pulled down past its top, for it to be loaded again.
#[derive(Default)]
pub struct Refresh {
    slide: Slide,
    /// The press that came down with the page at its top, and where it is pulled from.
    held: Option<(f64, Option<f32>)>,
    /// Since when what it asked for is on its way.
    going: Option<f64>,
}

/// How far down it's pulled for that, and where it waits meanwhile.
const ENOUGH: f32 = 66.0;
const WAITS: f32 = 50.0;

impl Refresh {
    /// How far down the page is.
    pub fn gap(&self) -> f32 {
        self.slide.off
    }

    /// One frame on, for a finger in `room` on `layer`. True when it's let go far enough down.
    fn step(&mut self, ctx: &Context, layer: LayerId, room: Rect, top: bool, loading: bool) -> bool {
        let now = ctx.input(|i| i.time);
        let (since, origin, at) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
        let (pressed, let_go, dt) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.primary_released(), i.stable_dt.min(0.05)));
        if pressed && let (Some(since), Some(origin)) = (since, origin) {
            self.held = (top && room.contains(origin) && ctx.layer_id_at(origin) == Some(layer) && !egui::Popup::is_any_open(ctx)).then_some((since, None));
        }
        if let Some((press, from)) = self.held
            && self.going.is_none()
        {
            let free = super::finger(ctx) && since == Some(press) && swipe::open(ctx, press);
            if !free {
                self.held = None;
                if let_go && self.slide.off > ENOUGH {
                    self.going = Some(now);
                    ctx.request_repaint();
                    return true;
                }
            } else if let (Some(origin), Some(at)) = (origin, at) {
                // Once it's clear that it goes down; up, the page scrolls as ever.
                let from = from.or_else(|| (at.y - origin.y > 8.0 && swipe::sets_out(at - origin) != Some(true)).then_some(at.y));
                self.held = Some((press, from));
                if let Some(from) = from {
                    // The further, the harder.
                    let pull = (at.y - from).max(0.0);
                    self.slide = Slide { off: 150.0 * pull / (pull + 230.0), v: 0.0 };
                    ctx.request_repaint();
                }
                return false;
            }
        }
        if self.going.is_some_and(|t| now - t > 12.0 || !loading && now - t > 0.7) {
            self.going = None;
        }
        let to = if self.going.is_some() { WAITS } else { 0.0 };
        if self.slide.off != to && !self.slide.step(to, dt) || self.going.is_some() {
            ctx.request_repaint();
        }
        false
    }

    /// What says so in the room it makes, from `y` down.
    fn show(&self, ui: &Ui, x: f32, y: f32) {
        let gap = self.slide.off;
        if gap < 6.0 {
            return;
        }
        let c = pos2(x, y + gap / 2.0);
        if self.going.is_some() {
            card::spinner(ui, c, 10.0, theme::text());
            return;
        }
        let t = (gap / ENOUGH).clamp(0.0, 1.0);
        let turn = -std::f32::consts::FRAC_PI_2;
        let points = (0..=24).map(|i| c + 10.0 * egui::Vec2::angled(turn + i as f32 / 24.0 * t * 5.6)).collect();
        ui.painter().add(egui::Shape::line(points, egui::Stroke::new(2.2, theme::with_alpha(theme::text(), 0.35 + 0.65 * t))));
    }
}

/// How far a page is through coming in, 0 to 1.
pub fn entered(app: &App, now: f64) -> f32 {
    if theme::anim_off() || app.phone.tabs.way == Way::Tab {
        return 1.0;
    }
    theme::ease_out(((now - app.page_changed) / theme::secs(ENTERS_SECS)) as f32).clamp(0.0, 1.0)
}

/// Everything but what opens over it.
pub fn show(app: &mut App, ui: &mut Ui, now: f64) {
    let ctx = ui.ctx().clone();
    let (view, screen) = (ctx.viewport_rect(), ctx.content_rect());
    app.search_rect = None;
    app.queue_float = None;
    let can = app.can_go_back();
    let (pulled, back) = app.phone.pull.step(&ctx, Id::unique("phone-pull"), ui.layer_id(), can, view.width());
    if back {
        app.nav_back(&ctx);
    }
    if !app.settings_open && std::mem::take(&mut app.phone.in_settings) {
        // It starts at its list again.
        app.settings_page = false;
    }
    app.phone.in_settings = app.settings_open;
    let top = !app.phone.typing && !app.settings_open && app.page_scrolled < 0.5;
    if app.phone.refresh.step(&ctx, ui.layer_id(), screen.with_max_y(screen.bottom() - app.phone.foot), top, app.loading) {
        super::tap(super::Tap::Bump);
        app.refresh();
    }
    let here = entered(app, now);
    if here < 1.0 {
        ctx.request_repaint();
    }
    let side = match app.phone.tabs.way {
        Way::Forward => ENTERS,
        Way::Back => -ENTERS,
        Way::Tab => 0.0,
    };
    let dx = pulled + side * (1.0 - here);
    let mut draw = |ui: &mut Ui| {
        ui.set_clip_rect(view);
        let top = head::top(app, &ctx);
        app.page_insets = [top.inset, view.bottom() - screen.bottom() + app.phone.foot + 12.0];
        let room = Rect::from_min_max(pos2(view.left(), top.page), view.max);
        if app.settings_open {
            pages::settings_page(app, ui, room);
        } else if app.phone.typing {
            search::typing(app, ui, room, now);
        } else {
            // The page is laid out in from the sides; what goes to them is drawn over them.
            let mut page = ui.new_child(UiBuilder::new().scope_id(Id::unique("main-page")).max_rect(room.with_min_x(view.left() + SIDE)));
            page.set_clip_rect(room);
            pages::page(app, &mut page, now);
            app.phone.refresh.show(ui, view.center().x, top.page + top.inset);
        }
        head::show(app, ui);
    };
    if dx.abs() > 0.1 {
        ui.with_visual_transform(TSTransform::from_translation(vec2(dx, 0.0)), |ui| draw(ui));
    } else {
        draw(ui);
    }
    foot(app, ui, view, screen);
}

/// What the page fades into under the card and the tabs.
pub fn ground(app: &App) -> Color32 {
    if theme::light() { theme::over(theme::panel(0.75), shell::base_color(app)) } else { theme::lerp_color(shell::base_color(app), Color32::BLACK, 0.55) }
}

fn foot(app: &mut App, ui: &mut Ui, view: Rect, screen: Rect) {
    let up = theme::anim_bool(ui.ctx(), "phone-card-up", app.current().is_some(), 0.25);
    let bar = Rect::from_min_max(pos2(view.left(), screen.bottom() - tabs::HEIGHT), view.max);
    app.phone.foot = tabs::HEIGHT + (card::HEIGHT + card::OVER) * up;
    let ground = ground(app);
    let begins = bar.top() - (card::HEIGHT * 0.7) * up - 34.0;
    let deep = Rect::from_min_max(pos2(view.left(), begins), pos2(view.right(), bar.top() + 8.0));
    shell::smooth_vgradient(ui.painter(), deep, Color32::TRANSPARENT, theme::with_alpha(ground, 0.96));
    ui.painter().rect_filled(bar.with_min_y(deep.bottom()), 0.0, theme::with_alpha(ground, 0.96));
    // A finger on the tabs isn't on the page under them.
    ui.interact(bar, Id::unique("phone-foot"), Sense::click_and_drag());
    super::cover(ui, bar.with_min_y(screen.bottom() - app.phone.foot));
    if up > 0.0 {
        let at = card::place(view, bar.top()).translate(vec2(0.0, (card::HEIGHT + card::OVER) * (1.0 - up)));
        ui.scope(|ui| {
            ui.set_opacity(up);
            card::show(app, ui, at, up);
        });
    }
    match tabs::show(app, ui, bar) {
        Some(Some(tab)) => app.tap_tab(tab),
        Some(None) => app.phone.create_open = !app.phone.create_open,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::{catch, pretend, tests::touch};
    use super::*;
    use egui::TouchPhase::{Cancel, End, Move, Start};

    /// Pulled along by its edge a page goes once it's let go of far enough, and comes back where
    /// the system takes the finger.
    #[test]
    fn a_page_goes_only_when_its_let_go() {
        let _phone = pretend();
        for (last, goes) in [(End, true), (Cancel, false)] {
            let ctx = Context::default();
            let (mut pull, mut time) = (Pull::default(), 1.0);
            let mut frame = |mut events| {
                catch(&ctx, &mut events);
                time += 1.0 / 60.0;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(393.0, 852.0))), time: Some(time), events, ..Default::default() };
                let mut now = (0.0, false);
                ctx.run_ui(raw, |ui| now = pull.step(&ctx, Id::unique("page"), ui.layer_id(), true, 393.0)).textures_delta.clear();
                now
            };
            frame(vec![]);
            frame(touch(Start, pos2(4.0, 400.0)));
            let mut off = 0.0;
            for i in 1..=30 {
                off = frame(touch(Move, pos2(4.0 + 8.0 * i as f32, 400.0))).0;
            }
            assert!((225.0..=235.0).contains(&off), "{off}");
            let mut gone = frame(touch(last, pos2(244.0, 400.0))).1;
            for _ in 0..90 {
                let (at, out) = frame(vec![]);
                gone |= out;
                off = at;
            }
            assert_eq!((gone, off), (goes, 0.0), "{last:?}");
        }
    }
}
