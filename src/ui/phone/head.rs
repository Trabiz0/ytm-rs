//! What's pinned over a phone's page: each tab's own first line, a search's words and where it
//! looks, and on the pages opened from there the way back, with the page's name once that has
//! gone up out of sight.

use egui::{Align, Color32, Context, Id, Layout, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::widgets::{self, galley, icon_at, named};
use super::super::{Action, App, LibTab, Page, pages, shell};
use super::strip::strip_at;
use super::{SIDE, card, library, search, tile};
use crate::theme::{self, icon};

/// How tall a line is that has the way back and the page's name.
pub const BAR: f32 = 48.0;
/// A tab's own first line, and one of chips.
const FIRST: f32 = 52.0;
pub const CHIPS: f32 = 44.0;
const AVATAR: f32 = 17.0;

/// How a page's top is laid out.
pub struct Top {
    /// Where the page begins on the screen: what's scrolled past there is gone.
    pub page: f32,
    /// The room it leaves over its first line, for what's pinned there while it's at its top.
    pub inset: f32,
}

/// What a page has pinned over it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Home,
    /// The Search tab's first page: its name goes up with the page, its box stays.
    Browse,
    Results,
    Library,
    /// A picture goes up behind the status bar: the way back floats over it.
    Over,
    Plain,
}

fn kind(page: &Page) -> Kind {
    match page {
        Page::Home => Kind::Home,
        Page::Explore => Kind::Browse,
        Page::Search(_) => Kind::Results,
        Page::Library(_) => Kind::Library,
        Page::Album(_) | Page::Playlist(_) | Page::Artist(_) => Kind::Over,
        _ => Kind::Plain,
    }
}

pub fn top(app: &App, ctx: &Context) -> Top {
    let (view, safe) = (ctx.viewport_rect().top(), ctx.content_rect().top());
    if app.settings_open {
        return Top { page: safe + BAR, inset: 0.0 };
    }
    if app.phone.typing {
        return Top { page: safe + search::BOX + 14.0, inset: 0.0 };
    }
    match kind(&app.page) {
        Kind::Home => Top { page: safe + FIRST, inset: 2.0 },
        Kind::Browse => Top { page: safe + search::BOX + 12.0, inset: FIRST },
        Kind::Results => Top { page: safe + search::BOX + 10.0 + CHIPS, inset: 0.0 },
        Kind::Library => Top { page: safe + FIRST + CHIPS, inset: 0.0 },
        Kind::Over => Top { page: view, inset: if matches!(app.page, Page::Artist(_)) { 0.0 } else { safe - view + BAR } },
        Kind::Plain => Top { page: safe + BAR, inset: 0.0 },
    }
}

/// Where a page's own name ends on the screen, told as it's drawn: once that's gone up under
/// what's pinned, it's named there.
pub fn name_ends(ui: &Ui, y: f32) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| d.insert_temp(name_id(), (pass, y)));
}

fn name_id() -> Id {
    Id::unique("phone-page-name")
}

/// How much of the page's name is out of sight above `y`.
fn name_gone(ui: &Ui, app: &App, y: f32) -> f32 {
    match ui.data(|d| d.get_temp::<(u64, f32)>(name_id())) {
        Some((pass, at)) if pass == ui.ctx().cumulative_pass_nr() => ((y - at + 6.0) / 18.0 + 1.0).clamp(0.0, 1.0),
        _ => ((app.page_scrolled - 30.0) / 18.0).clamp(0.0, 1.0),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let (view, safe) = (ctx.viewport_rect(), ctx.content_rect().top());
    let line = |y: f32, tall: f32| Rect::from_min_size(pos2(view.left(), y), vec2(view.width(), tall));
    if app.settings_open {
        let r = line(safe, BAR);
        pages::settings_bar(app, ui, r);
        back(app, ui, pos2(view.left() + SIDE + 6.0, r.center().y), 0.0);
        return;
    }
    if app.phone.typing {
        search::field(app, ui, line(safe + 4.0, search::BOX));
        return;
    }
    match kind(&app.page) {
        Kind::Home => {
            let r = line(safe, FIRST);
            avatar(app, ui, r.center().y);
            home_chips(app, ui, r.with_min_x(view.left() + SIDE + 2.0 * AVATAR + 6.0));
        }
        Kind::Browse => {
            // Its name goes up with the page, and the box with it as far as there's room.
            let up = app.page_scrolled.clamp(0.0, FIRST);
            let r = line(safe - up, FIRST);
            ui.scope(|ui| {
                ui.set_clip_rect(view.with_min_y(safe));
                ui.set_opacity(1.0 - up / FIRST);
                avatar(app, ui, r.center().y);
                title(ui, r, crate::tr!("settings-search"));
                if up < 1.0 && app.loading {
                    busy(ui, pos2(view.right() - SIDE - 12.0, r.center().y));
                }
            });
            search::closed(app, ui, line(r.bottom() + 4.0, search::BOX));
        }
        Kind::Results => {
            search::results_field(app, ui, line(safe + 4.0, search::BOX));
            search::scopes(app, ui, line(safe + search::BOX + 10.0, CHIPS - 4.0));
        }
        Kind::Library => {
            let r = line(safe, FIRST);
            avatar(app, ui, r.center().y);
            title(ui, r, crate::tr!("nav-library"));
            library::tools(app, ui, r);
            library::chips(app, ui, line(r.bottom(), CHIPS - 6.0));
        }
        Kind::Over => over(app, ui, view, safe),
        Kind::Plain => {
            let r = line(safe, BAR);
            let gone = name_gone(ui, app, r.bottom());
            back(app, ui, pos2(view.left() + SIDE + 6.0, r.center().y), 0.0);
            named_bar(app, ui, r, gone);
        }
    }
}

/// A tab's name beside the account.
fn title(ui: &Ui, r: Rect, text: &str) {
    let g = galley(ui, text, theme::bold(23.0), theme::text(), 220.0);
    ui.painter().galley(pos2(r.left() + SIDE + 2.0 * AVATAR + 12.0, r.center().y - g.size().y / 2.0), g, theme::text());
}

fn busy(ui: &Ui, at: Pos2) {
    card::spinner(ui, at, 8.0, theme::text_dim());
}

/// The account's picture: a tap opens the menu with everything else.
fn avatar(app: &mut App, ui: &mut Ui, y: f32) {
    let c = pos2(ui.ctx().viewport_rect().left() + SIDE + AVATAR, y);
    let r = Rect::from_center_size(c, Vec2::splat(46.0));
    let resp = named(ui.interact(r, Id::unique("phone-avatar"), Sense::click()), crate::tr!("nav-menu"));
    shell::paint_avatar(app, ui, c, if resp.is_pointer_button_down_on() { AVATAR * 0.92 } else { AVATAR });
    if resp.clicked() {
        app.phone.drawer.open = true;
    }
}

/// Chips along `r` that scroll sideways: which one was tapped.
pub fn chips(ui: &mut Ui, key: &str, r: Rect, side: f32, all: &[(&str, bool)]) -> Option<usize> {
    let mut tapped = None;
    strip_at(ui, key, r, side, |ui, at| {
        let mut row = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(4000.0, r.height()))).layout(Layout::left_to_right(Align::Center)));
        row.spacing_mut().item_spacing.x = 8.0;
        for (i, (label, on)) in all.iter().enumerate() {
            if widgets::chip(&mut row, label, *on).clicked() {
                tapped = Some(i);
            }
        }
        row.min_rect().width()
    });
    tapped
}

fn home_chips(app: &mut App, ui: &mut Ui, r: Rect) {
    let Some(h) = &app.home else { return };
    let all: Vec<(&str, bool)> = h.chips.iter().map(|c| (pages::browse_label(&c.title), c.selected)).collect();
    if let Some(c) = chips(ui, "home-chips", r, 6.0, &all).map(|i| &h.chips[i]) {
        app.actions.push(Action::HomeChip(if c.selected { None } else { c.params.clone() }));
    }
}

/// The way back, at `at`: on a picture there's a dark circle behind it.
fn back(app: &mut App, ui: &Ui, at: Pos2, on_picture: f32) {
    if !app.can_go_back() {
        return;
    }
    let r = Rect::from_center_size(at, Vec2::splat(46.0));
    let resp = named(ui.interact(r, Id::unique("phone-back"), Sense::click()), crate::tr!("nav-back"));
    let color = if on_picture > 0.0 { Color32::WHITE } else { theme::text() };
    if on_picture > 0.0 {
        ui.painter().circle_filled(at + vec2(1.0, 0.0), 17.0, Color32::from_black_alpha((120.0 * on_picture) as u8));
    }
    icon_at(ui, at, icon::CHEVRON_LEFT, if resp.is_pointer_button_down_on() { 24.0 } else { 27.0 }, color);
    if resp.clicked() {
        let ctx = ui.ctx().clone();
        app.nav_back(&ctx);
    }
}

/// The name of the page that's there.
fn page_name(app: &App) -> String {
    match &app.page {
        Page::Album(id) | Page::Playlist(id) => app.opened(id).map(|o| o.c.title.clone()).unwrap_or_default(),
        Page::Artist(id) => app.artist.as_ref().filter(|a| &a.id == id).map(|a| a.name.clone()).unwrap_or_default(),
        Page::NewReleases => crate::tr!("nav-new-releases").to_owned(),
        Page::Mood(p) => app.mood.as_ref().filter(|m| &m.params == p).map(|m| pages::browse_label(&m.title).to_owned()).unwrap_or_default(),
        Page::Transfer => crate::tr!("transfer-title").to_owned(),
        Page::Jam => crate::tr!("nav-listen-together").to_owned(),
        Page::Library(tab) => LibTab::label(*tab).to_owned(),
        _ => String::new(),
    }
}

/// The page's name in the middle of `r`, `a` of it there.
fn named_bar(app: &App, ui: &Ui, r: Rect, a: f32) {
    if app.loading {
        busy(ui, pos2(r.right() - SIDE - 10.0, r.center().y));
    }
    if a <= 0.0 {
        return;
    }
    let g = galley(ui, &page_name(app), theme::semibold(16.0), theme::with_alpha(theme::text(), a), r.width() - 130.0);
    ui.painter().galley(r.center() - g.size() / 2.0, g, theme::text());
}

/// Over a page whose picture goes up behind the status bar: once its name is out of sight, a
/// bar with that, in the page's own colour.
fn over(app: &mut App, ui: &mut Ui, view: Rect, safe: f32) {
    let r = Rect::from_min_size(pos2(view.left(), safe), vec2(view.width(), BAR));
    let artist = matches!(app.page, Page::Artist(_));
    let a = name_gone(ui, app, r.bottom());
    if a > 0.0 {
        let ground = super::frame::ground(app);
        let fill = tile::page_color(app).map_or(ground, |c| theme::lerp_color(ground, c, if theme::light() { 0.3 } else { 0.42 }));
        ui.painter().rect_filled(Rect::from_min_max(view.min, r.max), 0.0, theme::with_alpha(fill, a));
    }
    // Nothing under the bar takes a finger once it's there.
    if a > 0.5 {
        ui.interact(r, Id::unique("phone-over-bar"), Sense::click());
        super::cover(ui, r.with_min_y(view.top()));
    }
    named_bar(app, ui, r, a);
    back(app, ui, pos2(view.left() + SIDE + 6.0, r.center().y), if artist { 1.0 - a } else { 0.0 });
}
