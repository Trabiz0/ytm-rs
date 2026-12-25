//! A menu on a phone: a sheet that comes up from the bottom edge, with what it's for at its
//! top, and is pulled down again, where a computer has a small box beside the button.

use std::sync::Arc;

use egui::emath::TSTransform;
use egui::epaint::ClippedShape;
use egui::{Context, CornerRadius, Id, InnerResponse, LayerId, Order, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Sense, SetOpenCommand, Ui, UiKind, UiStackInfo, Vec2, pos2, vec2};

use super::super::widgets::{self, icon_at};
use super::sheet::{self, Away, Mover, Slide};
use super::{SIDE, Tap, tap, tile};
use crate::model::{Card, Target, Thumb, Track};
use crate::theme::{self, icon};

/// One line of it.
pub const ROW: f32 = 50.0;
const TAG: &str = "phone-menu";
/// Over what's on it, for the bar it's pulled by.
const TOP: f32 = 20.0;

/// A menu of a button, or of a row: egui's own, or on a phone a sheet that opens and closes as
/// that does.
pub struct Menu<'a> {
    popup: Popup<'a>,
    set: Option<SetOpenCommand>,
    close: PopupCloseBehavior,
}

impl<'a> Menu<'a> {
    /// `popup`, which `set` opens or closes.
    pub fn new(popup: Popup<'a>, set: Option<SetOpenCommand>) -> Self {
        Self { popup, set, close: PopupCloseBehavior::CloseOnClick }
    }

    pub fn close_behavior(mut self, close: PopupCloseBehavior) -> Self {
        self.close = close;
        self.popup = self.popup.close_behavior(close);
        self
    }

    pub fn align(mut self, align: RectAlign) -> Self {
        self.popup = self.popup.align(align);
        self
    }

    pub fn align_alternatives(mut self, others: &'a [RectAlign]) -> Self {
        self.popup = self.popup.align_alternatives(others);
        self
    }

    pub fn at_pointer_fixed(mut self) -> Self {
        self.popup = self.popup.at_pointer_fixed();
        self
    }

    pub fn ctx(&self) -> &Context {
        self.popup.ctx()
    }

    pub fn show<R>(self, contents: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        if super::upright(self.popup.ctx()) {
            let (ctx, id) = (self.popup.ctx().clone(), self.popup.get_id());
            show(&ctx, id, self.set, self.close, contents)
        } else {
            self.popup.show(contents)
        }
    }
}

/// The menu that's up; there's only ever one.
#[derive(Clone, Copy, Default)]
struct State {
    id: Option<Id>,
    mover: Mover,
    /// How tall what's on it was, last frame.
    tall: f32,
    /// A finger came down since it opened: only then can one that goes up close it.
    pressed: bool,
    /// The row with more under it that's open.
    unfolded: Option<Id>,
    /// Such a row was tapped this frame, which doesn't close the menu.
    folded: bool,
}

/// One that was closed, on its way out: what it looked like, wherever it was opened from.
#[derive(Clone)]
struct Gone {
    shapes: Arc<Vec<ClippedShape>>,
    slide: Slide,
    span: f32,
}

fn state_id() -> Id {
    Id::unique("phone-menu")
}

fn gone_id() -> Id {
    Id::unique("phone-menu-gone")
}

/// Whether `ui` is on such a sheet.
pub fn on(ui: &Ui) -> bool {
    ui.stack().iter().any(|s| s.tags().contains(TAG))
}

fn show<R>(ctx: &Context, id: Id, set: Option<SetOpenCommand>, close: PopupCloseBehavior, contents: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    let was = Popup::is_id_open(ctx, id);
    match set {
        Some(SetOpenCommand::Bool(true)) => Popup::open_id(ctx, id),
        Some(SetOpenCommand::Bool(false)) => Popup::close_id(ctx, id),
        Some(SetOpenCommand::Toggle) => Popup::toggle_id(ctx, id),
        // Every frame, or egui takes it for abandoned.
        None if was => Popup::open_id(ctx, id),
        None => {}
    }
    if !Popup::is_id_open(ctx, id) {
        return None;
    }
    if !was {
        tap(Tap::Bump);
    }
    let mut s: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    if s.id != Some(id) || !was {
        s = State { id: Some(id), ..State::default() };
    }
    let first = s.tall == 0.0;
    let view = ctx.viewport_rect();
    let clear = (view.bottom() - ctx.content_rect().bottom()).max(8.0);
    let most = view.bottom() - ctx.content_rect().top() - 28.0;
    let span = if first { most } else { s.tall.min(most) };
    let mut open = true;
    s.mover.step(ctx, &mut open, Away::Down, span);
    let off = if first { span } else { s.mover.off() };
    let up = if first { 0.0 } else { s.mover.up(span) };

    let layer = LayerId::new(Order::Foreground, id);
    ctx.move_to_top(layer);
    // It's laid out in its place and moved as a whole.
    ctx.set_transform_layer(layer, TSTransform::from_translation(vec2(0.0, off)));
    let at = Rect::from_min_max(pos2(view.left(), view.bottom() - span), view.max);
    s.folded = false;
    ctx.data_mut(|d| d.insert_temp(state_id(), s));
    let (mut behind, mut free) = (false, true);
    let info = UiStackInfo::new(UiKind::Menu).with_tag(TAG);
    let area = egui::Area::new(id).order(Order::Foreground).fixed_pos(view.min).constrain(false).fade_in(false).info(info);
    let mut out = area.show(ctx, |ui| {
        egui::containers::menu::menu_style(ui.style_mut());
        // Everything behind it, wherever the sheet has got to.
        let all = view.translate(vec2(0.0, -off));
        ui.set_clip_rect(all.union(view));
        ui.painter().rect_filled(all, 0.0, theme::shade(0.6 * up));
        behind = ui.interact(all, id.with("behind"), Sense::click_and_drag()).clicked();
        ui.interact(at, id.with("sheet"), Sense::click_and_drag());
        ui.painter().rect_filled(at.with_max_y(view.bottom() + 60.0), CornerRadius { nw: sheet::ROUND, ne: sheet::ROUND, sw: 0, se: 0 }, sheet::fill());
        sheet::grip(ui, at);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(at.with_min_y(at.top() + TOP)));
        ui.set_clip_rect(at.with_min_y(at.top() + TOP));
        let mut list = egui::ScrollArea::vertical().id_salt("phone-menu").auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if first {
            list = list.vertical_scroll_offset(0.0);
        }
        let list = list.show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width(ui.available_width());
            let r = contents(ui);
            ui.add_space(clear + 6.0);
            r
        });
        s.tall = (list.content_size.y + TOP).min(most);
        // Down, from the top of what's on it; not what has the finger itself, such as a slider.
        let dragged = ui.ctx().dragged_id();
        free = list.state.unclamped_offset().y < 0.5 && dragged.is_none_or(|d| [list.id.with("area"), id.with("sheet"), id.with("pull")].contains(&d));
        list.inner
    });
    // What the rows changed.
    if let Some(now) = ctx.data(|d| d.get_temp::<State>(state_id())) {
        s.unfolded = now.unfolded;
        s.folded = now.folded;
    }
    if first {
        s.mover = Mover::up_from(s.tall);
        ctx.request_repaint();
    } else {
        s.mover.pulled_from(ctx, id.with("pull"), layer, Away::Down, at, free, span);
    }
    let (down, clicked, esc) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_click(), i.key_pressed(egui::Key::Escape)));
    let on_something = ctx.interaction_snapshot(|s| s.clicked).is_some_and(|c| c != id.with("sheet"));
    let picked = close == PopupCloseBehavior::CloseOnClick && s.pressed && clicked && on_something && !s.folded;
    s.pressed |= down && !first;
    if !open || behind || picked || esc || out.response.should_close() {
        out.response.set_close();
        Popup::close_id(ctx, id);
        // Its last picture goes down by itself: what it was opened from can be gone already.
        let shapes = ctx.graphics(|g| g.get(layer).map(|l| l.all_entries().skip(1).cloned().collect::<Vec<_>>())).unwrap_or_default();
        let mut slide = s.mover.slide();
        slide.off = off;
        ctx.data_mut(|d| {
            d.remove::<State>(state_id());
            d.insert_temp(gone_id(), Gone { shapes: Arc::new(shapes), slide, span });
        });
        ctx.request_repaint();
    } else {
        ctx.data_mut(|d| d.insert_temp(state_id(), s));
    }
    Some(out)
}

/// Every frame: the menu that was closed, going down.
pub fn leaving(ctx: &Context) {
    let Some(mut gone) = ctx.data(|d| d.get_temp::<Gone>(gone_id())) else { return };
    let dt = ctx.input(|i| i.stable_dt.min(0.05));
    let there = gone.slide.step(gone.span + 40.0, dt) || gone.slide.off > gone.span;
    if there || ctx.data(|d| d.get_temp::<State>(state_id())).is_some() {
        ctx.data_mut(|d| d.remove::<Gone>(gone_id()));
        return;
    }
    let layer = LayerId::new(Order::Foreground, gone_id());
    let painter = ctx.layer_painter(layer);
    let up = 1.0 - (gone.slide.off / gone.span.max(1.0)).clamp(0.0, 1.0);
    ctx.set_transform_layer(layer, TSTransform::from_translation(vec2(0.0, gone.slide.off)));
    let view = ctx.viewport_rect().translate(vec2(0.0, -gone.slide.off));
    painter.with_clip_rect(view).rect_filled(view, 0.0, theme::shade(0.6 * up));
    for s in gone.shapes.iter() {
        painter.with_clip_rect(s.clip_rect).add(s.shape.clone());
    }
    ctx.data_mut(|d| d.insert_temp(gone_id(), gone));
    ctx.request_repaint();
}

/// Whether what the row `id` opens is unfolded under it.
pub fn is_unfolded(ui: &Ui, id: Id) -> bool {
    ui.data(|d| d.get_temp::<State>(state_id())).is_some_and(|s| s.unfolded == Some(id))
}

/// What a row opens, under it instead of beside the menu; another tap on the row folds it up.
pub fn unfold(ui: &mut Ui, resp: &Response, id: Id, contents: impl FnOnce(&mut Ui)) {
    if resp.clicked() {
        ui.data_mut(|d| {
            let s = d.get_temp_mut_or_default::<State>(state_id());
            s.unfolded = if s.unfolded == Some(id) { None } else { Some(id) };
            s.folded = true;
        });
        tap(Tap::Step);
    }
    let t = theme::anim_bool(ui.ctx(), id.with("unfold"), is_unfolded(ui, id), 0.2);
    if t <= 0.0 {
        return;
    }
    let tall = ui.data(|d| d.get_temp::<f32>(id.with("tall"))).unwrap_or(0.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall * t), Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::shade(0.22));
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(r.min, vec2(r.width(), 4000.0))));
    inner.set_clip_rect(r.intersect(ui.clip_rect()));
    contents(&mut inner);
    let now = inner.min_rect().height();
    if (now - tall).abs() > 0.5 {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id.with("tall"), now));
}

/// A row's own place, `tall` on a computer, and a finger's size here: where it is, the tap on
/// it, and how far in what's on it begins.
pub fn row(ui: &mut Ui, tall: f32, sense: Sense) -> (Rect, Response, f32) {
    let on = on(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if on { tall.max(ROW) } else { tall }), sense);
    if on && resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, theme::glass(0.07));
    }
    (r, resp, if on { SIDE } else { 12.0 })
}

/// Text of a row: `size` on a computer, two points more here.
pub fn text(ui: &Ui, size: f32) -> f32 {
    if on(ui) { size + 2.0 } else { size }
}

/// What a menu is for, over its rows: a picture, and what it's called.
fn head(ui: &mut Ui, thumbs: &[Thumb], round: bool, title: &str, about: &str, song: Option<&Track>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
    let img = Rect::from_center_size(pos2(r.left() + SIDE + 27.0, r.center().y - 3.0), Vec2::splat(54.0));
    let radius = if round { 27.0 } else { tile::round() };
    match song {
        Some(t) => {
            widgets::paint_song_cover(ui, img, t, radius);
        }
        None => {
            widgets::paint_cover(ui, img, thumbs, radius, 1.0);
        }
    }
    let x = img.right() + 13.0;
    let w = r.right() - SIDE - x;
    let y = img.center().y - if about.is_empty() { 11.0 } else { 21.0 };
    widgets::text_at_elided(ui, pos2(x, y), title, theme::semibold(17.0), theme::text(), w);
    if !about.is_empty() {
        widgets::text_at_elided(ui, pos2(x, y + 23.0), about, theme::regular(14.0), theme::text_dim(), w);
    }
    line(ui);
}

/// A thin line from side to side.
pub fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, theme::glass(0.08)));
}

/// The song a menu on such a sheet is for.
pub fn song_head(ui: &mut Ui, t: &Track) {
    if on(ui) {
        head(ui, &t.thumbs, false, &t.title, &t.artist_line(), Some(t));
    }
}

/// The album, playlist or artist a menu on such a sheet is for.
pub fn card_head(ui: &mut Ui, c: &Card) {
    if on(ui) && !matches!(c.target, Target::Song(_)) {
        head(ui, &c.thumbs, c.round, &c.title, &c.subtitle, None);
    }
}

/// One of a song's first actions: a round button with its name under it. Its icon goes in the
/// middle of the circle, given back.
pub fn action(ui: &mut Ui, at: Rect, name: &str) -> (Response, egui::Pos2) {
    let resp = widgets::named(ui.interact(at, ui.scope_id().with(("phone-menu-action", name)), Sense::click()), name);
    let c = pos2(at.center().x, at.top() + 25.0);
    let down = resp.is_pointer_button_down_on();
    ui.painter().circle_filled(c, 23.0, theme::glass(if down { 0.2 } else { 0.1 }));
    let g = widgets::galley_wrapped(ui, name, theme::regular(11.5), theme::text_dim(), at.width() - 4.0, 2);
    ui.painter().galley(pos2(c.x - g.size().x / 2.0, at.top() + 54.0), g, theme::text_dim());
    (resp, c)
}

/// One of several choices, ticked at its end when it's the one on.
pub fn choice(ui: &mut Ui, label: &str, mark: Option<char>, picked: bool) -> Response {
    let (r, resp, pad) = row(ui, ROW, Sense::click());
    let resp = widgets::named(resp, label);
    let mut x = r.left() + pad;
    if let Some(m) = mark {
        icon_at(ui, pos2(x + 11.0, r.center().y), m, 21.0, theme::text_dim());
        x += 39.0;
    }
    let font = if picked { theme::semibold(16.0) } else { theme::regular(16.0) };
    widgets::text_at_elided(ui, pos2(x, r.center().y - 10.5), label, font, theme::text(), r.right() - pad - 30.0 - x);
    if picked {
        icon_at(ui, pos2(r.right() - pad - 9.0, r.center().y), icon::CHECK, 19.0, tile::accent_ink(ui));
    }
    resp
}

/// The arrow at the end of a row that has more under it: down, and up once that's there.
pub fn arrow(ui: &Ui, at: egui::Pos2, id: Id) {
    let glyph = if is_unfolded(ui, id) { icon::CHEVRON_UP } else { icon::CHEVRON_DOWN };
    icon_at(ui, at, glyph, 18.0, theme::text_dim());
}
