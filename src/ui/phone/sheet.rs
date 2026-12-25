//! What slides in over a phone's screen and is pulled away again with a finger: now playing and
//! the sheets from the bottom edge, and the menu from the left.

use egui::{Context, CornerRadius, Id, LayerId, Order, Pos2, Rect, Sense, Ui, pos2, vec2};

use super::super::swipe;
use crate::theme;

/// How far from its place something is, points, and how fast it goes: as on a spring that
/// doesn't bounce.
#[derive(Clone, Copy, Default, Debug)]
pub struct Slide {
    pub off: f32,
    pub v: f32,
}

impl Slide {
    /// On towards `to` for `dt` seconds. True once it's there.
    pub fn step(&mut self, to: f32, dt: f32) -> bool {
        const STIFF: f32 = 17.0;
        let w = STIFF * theme::anim_speed();
        let off = self.off - to;
        let c = self.v + w * off;
        let e = (-w * dt).exp();
        self.off = to + (off + c * dt) * e;
        self.v = (self.v - w * c * dt) * e;
        let there = theme::anim_off() || (self.off - to).abs() < 0.5 && self.v.abs() < 10.0;
        if there {
            *self = Self { off: to, v: 0.0 };
        }
        there
    }
}

/// Which way something goes to be put away.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Away {
    Down,
    Left,
}

impl Away {
    /// How far along its way out a finger at `p` is.
    fn along(self, p: Pos2) -> f32 {
        match self {
            Self::Down => p.y,
            Self::Left => -p.x,
        }
    }

    /// Whether a finger that has gone `d` pulls it out.
    fn out(self, d: egui::Vec2) -> bool {
        match self {
            Self::Down => d.y > d.x.abs(),
            Self::Left => -d.x > 1.2 * d.y.abs(),
        }
    }
}

/// Something that's open, away, or between the two: on its way there, or held by a finger.
#[derive(Clone, Copy, Default)]
pub struct Mover {
    shown: bool,
    slide: Slide,
    /// A finger has it: where that would be with the thing in its place.
    pull: Option<f32>,
}

impl Mover {
    /// On its way in, from `off` out.
    pub fn up_from(off: f32) -> Self {
        Self { shown: true, slide: Slide { off, v: 0.0 }, pull: None }
    }

    /// Where it is, and how fast it goes.
    pub fn slide(&self) -> Slide {
        self.slide
    }

    /// How far from its place, points.
    pub fn off(&self) -> f32 {
        self.slide.off
    }

    /// How much of it is out, of `span`: 1 in its place.
    pub fn up(&self, span: f32) -> f32 {
        if self.shown { 1.0 - (self.slide.off / span.max(1.0)).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// The finger at `at`, down since `since`, has it from now on, wherever it is.
    pub fn grab(&mut self, ctx: &Context, id: Id, away: Away, at: Pos2, since: f64, span: f32) {
        swipe::taken(ctx, since);
        ctx.set_dragged_id(id);
        if !self.shown {
            *self = Self { shown: true, slide: Slide { off: span, v: 0.0 }, pull: None };
        }
        self.pull = Some(away.along(at) - self.slide.off);
    }

    /// One frame on: with the finger, or towards where `open` has it, `span` from there to
    /// away. False once it's away.
    pub fn step(&mut self, ctx: &Context, open: &mut bool, away: Away, span: f32) -> bool {
        if !self.shown {
            if !*open {
                return false;
            }
            *self = Self { shown: true, slide: Slide { off: span, v: 0.0 }, pull: None };
        }
        let (at, let_go, speed, dt) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.primary_released(), i.pointer.velocity(), i.stable_dt.min(0.05)));
        let held = ctx.input(|i| i.pointer.primary_down() && i.pointer.latest_pos().is_some());
        if let Some(from) = self.pull {
            if (held || let_go) && let Some(at) = at {
                self.slide = Slide { off: (away.along(at) - from).clamp(0.0, span), v: 0.0 };
            }
            if !held || let_go {
                self.pull = None;
                let v = if let_go { away.along(speed.to_pos2()).clamp(-4000.0, 4000.0) } else { 0.0 };
                self.slide.v = v;
                // On its way there fast, or far enough along from where it was.
                *open = match v {
                    _ if v > 600.0 => false,
                    _ if v < -600.0 => true,
                    _ => self.slide.off < span * if *open { 0.3 } else { 0.7 },
                };
            }
            ctx.request_repaint();
        }
        if self.pull.is_none() {
            let there = self.slide.step(if *open { 0.0 } else { span }, dt);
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

    /// A finger that came down within `at` on `layer` and sets out the way it goes away takes
    /// it, unless something there has already taken the finger. `free`: whether what's under
    /// it has nowhere to go that way itself (a list at its top).
    pub fn pulled_from(&mut self, ctx: &Context, id: Id, layer: LayerId, away: Away, at: Rect, free: bool, span: f32) {
        if self.pull.is_some() || !free {
            return;
        }
        let (since, origin, latest) = ctx.input(|i| (i.pointer.press_start_time(), i.pointer.press_origin(), i.pointer.latest_pos()));
        if let (Some(since), Some(origin), Some(latest)) = (since, origin, latest)
            && swipe::open(ctx, since)
            && at.contains(origin)
            && (latest - origin).length() > 7.0
            && away.out(latest - origin)
            && ctx.layer_id_at(origin) == Some(layer)
            // Nothing under an open menu, only the menu.
            && (layer.order == Order::Foreground || !egui::Popup::is_any_open(ctx))
        {
            self.grab(ctx, id, away, latest, since, span);
        }
    }
}

/// A sheet from the bottom edge, as tall as what's on it.
#[derive(Default)]
pub struct Sheet {
    mover: Mover,
    /// How tall what's on it was, last frame.
    tall: f32,
}

/// How round a sheet's top corners are.
pub const ROUND: u8 = 18;

impl Sheet {
    /// The sheet with `contents` on it while `open`, over everything on `Order::Middle`.
    pub fn show(&mut self, ctx: &Context, key: &str, open: &mut bool, contents: impl FnOnce(&mut Ui)) {
        let view = ctx.viewport_rect();
        let clear = view.bottom() - ctx.content_rect().bottom();
        let most = view.height() * 0.86;
        // Not known until it has been laid out once.
        let span = if self.tall > 0.0 { self.tall.min(most) } else { most };
        let first = self.tall == 0.0;
        if !self.mover.step(ctx, open, Away::Down, span) {
            self.tall = 0.0;
            return;
        }
        let id = Id::unique(("phone-sheet", key));
        let layer = LayerId::new(Order::Middle, id);
        ctx.move_to_top(layer);
        let down = if first { span } else { self.mover.off() };
        let sheet = Rect::from_min_size(pos2(view.left(), view.bottom() - span + down), vec2(view.width(), span));
        let up = self.mover.up(span);
        let area = egui::Area::new(id).order(Order::Middle).fixed_pos(view.min).constrain(false).fade_in(false).interactable(*open);
        area.show(ctx, |ui| {
            ui.set_clip_rect(view);
            let behind = ui.allocate_rect(view, Sense::click_and_drag());
            ui.painter().rect_filled(view, 0.0, theme::shade(0.6 * if first { 0.0 } else { up }));
            if behind.clicked() {
                *open = false;
            }
            ui.interact(sheet, id.with("sheet"), Sense::click_and_drag());
            ui.painter().rect_filled(sheet.with_max_y(view.bottom() + 40.0), CornerRadius { nw: ROUND, ne: ROUND, sw: 0, se: 0 }, fill());
            grip(ui, sheet);
            let inner = Rect::from_min_max(sheet.min + vec2(0.0, 22.0), pos2(sheet.right(), sheet.bottom()));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            ui.set_clip_rect(sheet.intersect(view));
            contents(&mut ui);
            self.tall = (ui.min_rect().bottom() - sheet.top() + clear.max(10.0) + 8.0).min(most);
        });
        if first {
            // Laid out out of sight, and from there up by as much as it turned out to be.
            self.mover = Mover::up_from(self.tall);
            ctx.request_repaint();
        } else {
            self.mover.pulled_from(ctx, id.with("pull"), layer, Away::Down, sheet, true, span);
        }
    }
}

/// What a sheet is filled with.
pub fn fill() -> egui::Color32 {
    theme::over(theme::surface_fill(), theme::bg())
}

/// The bar at a sheet's top that says it can be pulled.
pub fn grip(ui: &Ui, sheet: Rect) {
    let bar = Rect::from_center_size(pos2(sheet.center().x, sheet.top() + 11.0), vec2(38.0, 4.5));
    ui.painter().rect_filled(bar, 3.0, theme::glass(0.28));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From away to its place in well under a second, never past it.
    #[test]
    fn it_glides_to_its_place_without_a_bounce() {
        let mut s = Slide { off: 700.0, v: 0.0 };
        let mut frames = 0;
        while !s.step(0.0, 1.0 / 120.0) {
            assert!(s.off >= 0.0, "{s:?}");
            frames += 1;
            assert!(frames < 120, "{s:?}");
        }
        assert_eq!(s.off, 0.0);
    }

    /// Down, or left for what came from the left; sideways or up isn't putting it away.
    #[test]
    fn it_is_pulled_the_way_it_goes() {
        assert!(Away::Down.out(vec2(3.0, 12.0)) && !Away::Down.out(vec2(12.0, 3.0)) && !Away::Down.out(vec2(0.0, -12.0)));
        assert!(Away::Left.out(vec2(-12.0, 3.0)) && !Away::Left.out(vec2(12.0, 3.0)) && !Away::Left.out(vec2(-9.0, 12.0)));
    }
}
