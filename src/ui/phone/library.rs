//! The Library tab: everything that's kept in one list, or only a kind of it where a chip
//! says so; by name or as it came, in rows or as big pictures.

use egui::{Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::find::Sort;
use super::super::pages::{self, Rows};
use super::super::widgets::{self, Side, icon_at, named};
use super::super::{Action, App, LibTab, Page, arrive, find, vector};
use super::strip::strip_at;
use super::{SIDE, home, tabs, tile};
use crate::model::{Card, Target};
use crate::theme::{self, icon};

/// How the tab was left.
#[derive(Default)]
pub struct View {
    /// Big pictures side by side, instead of rows.
    pub grid: bool,
    /// Only playlists, where they're with everything else otherwise.
    playlists: bool,
    /// What's looked for by name, while the box for it is open.
    find: Option<String>,
    find_opens: bool,
}

impl View {
    /// As tiles, or as a list.
    pub fn new(grid: bool) -> Self {
        Self { grid, ..Default::default() }
    }
}

/// The kinds there's a chip for.
const KINDS: [LibTab; 9] = [
    LibTab::Playlists,
    LibTab::Albums,
    LibTab::Artists,
    LibTab::Saved,
    LibTab::Podcasts,
    LibTab::Downloads,
    LibTab::Songs,
    LibTab::Uploads,
    LibTab::History,
];

/// The kind picked, or `None` for all there is.
fn picked(app: &App) -> Option<LibTab> {
    match app.page {
        Page::Library(LibTab::Playlists) if !app.phone.library.playlists => None,
        Page::Library(tab) => Some(tab),
        _ => None,
    }
}

/// The page is one with cards on it, not songs.
fn has_cards(app: &App) -> bool {
    matches!(app.page, Page::Library(LibTab::Playlists | LibTab::Albums | LibTab::Artists | LibTab::Podcasts))
}

fn pick(app: &mut App, tab: Option<LibTab>) {
    app.phone.library.playlists = tab == Some(LibTab::Playlists);
    app.phone.tabs.way = super::tabs::Way::Tab;
    app.page = Page::Library(tab.unwrap_or(LibTab::Playlists));
    app.page_loaded();
}

/// What's at the end of the tab's first line: looking for something, and making a playlist.
pub fn tools(app: &mut App, ui: &mut Ui, line: Rect) {
    let mut x = line.right() - SIDE - 10.0;
    let y = line.center().y;
    let button = |ui: &Ui, key: &str, x: f32, name: &str| {
        let r = Rect::from_center_size(pos2(x, y), vec2(42.0, 46.0));
        named(ui.interact(r, ui.scope_id().with(("library-tool", key)), Sense::click()), name)
    };
    let add = button(ui, "add", x, crate::tr!("ui-new-playlist"));
    vector::path(ui, tabs::PLUS, 1.9, pos2(x, y), if add.is_pointer_button_down_on() { 24.0 } else { 27.0 }, theme::text());
    if add.clicked() {
        app.phone.create_open = true;
    }
    x -= 44.0;
    if has_cards(app) && app.logged_in {
        let look = button(ui, "find", x, crate::tr!("nav-library-find"));
        vector::path(ui, tabs::GLASS, 1.9, pos2(x, y), if look.is_pointer_button_down_on() { 21.0 } else { 24.0 }, theme::text());
        if look.clicked() {
            let v = &mut app.phone.library;
            v.find_opens = v.find.is_none();
            v.find = if v.find.is_none() { Some(String::new()) } else { None };
        }
        x -= 44.0;
    }
    if app.loading {
        super::card::spinner(ui, pos2(x, y), 8.0, theme::text_dim());
    }
}

/// The kinds along `line`: one tapped shows only that, and once more everything.
pub fn chips(app: &mut App, ui: &mut Ui, line: Rect) {
    let on = picked(app);
    let mut kinds: Vec<LibTab> = KINDS.into_iter().filter(|t| app.show_podcasts || *t != LibTab::Podcasts).collect();
    // The one picked comes first, from wherever it was along the line.
    kinds.sort_by_key(|t| on != Some(*t));
    let mut tapped = None;
    strip_at(ui, ("library-kinds", on.map(LibTab::label)), line, SIDE, |ui, at| {
        let mut row = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(4000.0, line.height()))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        row.spacing_mut().item_spacing.x = 8.0;
        // The way back to everything, before what's picked.
        let open = theme::anim_bool(row.ctx(), "library-kinds-x", on.is_some(), 0.18);
        if open > 0.0 {
            let (r, resp) = row.allocate_exact_size(vec2(34.0 * open, 34.0), Sense::click());
            let resp = named(resp, crate::tr!("nav-show-all"));
            row.painter().circle_filled(r.center(), 17.0 * open, theme::glass(0.12));
            icon_at(&row, r.center(), icon::X, 16.0 * open, theme::text());
            if resp.clicked() {
                tapped = Some(None);
            }
        }
        for t in kinds {
            if widgets::chip(&mut row, t.label(), on == Some(t)).clicked() {
                tapped = Some(if on == Some(t) { None } else { Some(t) });
            }
        }
        row.min_rect().width()
    });
    if let Some(tab) = tapped {
        pick(app, tab);
    }
}

/// The line under a card's name says what it is, where all kinds are in one list.
fn with_kind(c: &Card, kind: &str) -> Card {
    let mut c = c.clone();
    if !c.subtitle.to_lowercase().starts_with(&kind.to_lowercase()) {
        c.subtitle = if c.subtitle.is_empty() { kind.to_owned() } else { format!("{kind} • {}", c.subtitle) };
    }
    c
}

/// The page under the chips.
pub fn page(app: &mut App, ui: &mut Ui, tab: LibTab, now: f64) {
    // Downloads are on this phone; the rest is the account's.
    if !app.logged_in && tab != LibTab::Downloads {
        signed_out(app, ui);
        return;
    }
    if !has_cards(app) {
        songs(app, ui, tab, now);
        return;
    }
    if app.library.is_none() {
        pages::placeholder(app, ui, now, 1, 48.0);
        return;
    }
    tools_line(app, ui);
    let all = picked(app).is_none();
    let Some(lib) = &app.library else { return };
    let pinned = |c: &Card| matches!(&c.target, Target::Playlist(id) if app.pinned.contains(id));
    let mut cards: Vec<Card> = Vec::new();
    let kinds: &[(&[Card], &str)] = &[
        (&lib.playlists, crate::tr!("nav-playlist-one")),
        (&lib.albums, crate::tr!("ui-album")),
        (&lib.artists, crate::tr!("ui-artist")),
        (&lib.podcasts, crate::tr!("ui-podcast")),
    ];
    let shown: &[(&[Card], &str)] = match tab {
        _ if all => kinds,
        LibTab::Albums => &kinds[1..2],
        LibTab::Artists => &kinds[2..3],
        LibTab::Podcasts => &kinds[3..4],
        _ => &kinds[..1],
    };
    if tab == LibTab::Playlists {
        cards.push(home::liked());
    }
    for &(list, kind) in shown {
        cards.extend(list.iter().filter(|c| !tile::is_liked_music(&c.target)).map(|c| if all { with_kind(c, kind) } else { c.clone() }));
    }
    match app.find.sort(&app.page) {
        Sort::Title => cards.sort_by_cached_key(|c| find::fold(&c.title)),
        Sort::TitleDesc => cards.sort_by_cached_key(|c| std::cmp::Reverse(find::fold(&c.title))),
        _ => {}
    }
    // The liked songs, then what's pinned, in the order it was.
    cards.sort_by_key(|c| match &c.target {
        t if tile::is_liked_music(t) => 0,
        Target::Playlist(id) => app.pinned.iter().position(|p| p == id).map_or(usize::MAX, |i| i + 1),
        _ => usize::MAX,
    });
    let words = app.phone.library.find.as_deref().map(find::fold).unwrap_or_default();
    if !words.trim().is_empty() {
        cards.retain(|c| find::has_words(&find::fold(&format!("{} {}", c.title, c.subtitle)), &words));
    }
    if cards.is_empty() {
        // A part that didn't load is empty only for now, so it gets no message.
        let failed = tab == LibTab::Albums && lib.albums_failed || tab == LibTab::Artists && lib.artists_failed;
        if !failed || !words.is_empty() {
            nothing(ui, if words.is_empty() { crate::tr!("nav-empty") } else { crate::tr!("nav-no-library-results") });
        }
        return;
    }
    let side = |c: &Card| match &c.target {
        Target::Playlist(id) if !tile::is_liked_music(&c.target) => Some(Side { pinned: pinned(c), hidden: app.hidden.contains(id) }),
        _ => None,
    };
    if app.phone.library.grid {
        grid(ui, &cards, side, pinned, &mut app.actions);
    } else {
        rows(ui, &cards, side, pinned, &mut app.actions);
    }
}

/// Everything in rows: only those on the screen are made.
fn rows(ui: &mut Ui, cards: &[Card], side: impl Fn(&Card) -> Option<Side>, pinned: impl Fn(&Card) -> bool, acts: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    let first = (((clip.top() - top) / tile::ROW).floor().max(0.0) as usize).min(cards.len());
    let last = (((clip.bottom() - top) / tile::ROW).ceil().max(0.0) as usize).clamp(first, cards.len());
    ui.add_space(first as f32 * tile::ROW);
    let g = arrive::group(ui, "library-rows");
    for (i, c) in cards.iter().enumerate().take(last).skip(first) {
        ui.push_id((i, &c.title), |ui| {
            let line = tile::Line { card: c, cover: tile::ROW_COVER, pinned: pinned(c), more: false };
            let resp = arrive::item(ui, g, i, 10.0, |ui| tile::row(ui, "row", &line, false, side(c), acts));
            if resp.clicked() {
                acts.push(Action::Open(c.target.clone()));
            }
        });
    }
    ui.add_space((cards.len() - last) as f32 * tile::ROW);
}

/// Everything as pictures, three to a line.
fn grid(ui: &mut Ui, cards: &[Card], side: impl Fn(&Card) -> Option<Side>, pinned: impl Fn(&Card) -> bool, acts: &mut Vec<Action>) {
    const GAP: f32 = 12.0;
    const UNDER: f32 = 58.0;
    ui.add_space(6.0);
    let full = ui.available_width();
    let columns = ((full + GAP) / (150.0 + GAP)).floor().clamp(2.0, 4.0).max(if full > 330.0 { 3.0 } else { 2.0 });
    let w = (full - GAP * (columns - 1.0)) / columns;
    let lines = cards.len().div_ceil(columns as usize);
    let tall = w + UNDER;
    let (r, _) = ui.allocate_exact_size(vec2(full, lines as f32 * tall), Sense::hover());
    let g = arrive::group(ui, "library-tiles");
    for (i, c) in cards.iter().enumerate() {
        let (row, col) = (i / columns as usize, i % columns as usize);
        let at = r.min + vec2(col as f32 * (w + GAP), row as f32 * tall);
        let here = Rect::from_min_size(at, vec2(w, tall - 4.0));
        if !ui.is_rect_visible(here) {
            continue;
        }
        let resp = named(ui.interact(here, ui.scope_id().with(("library-tile", i, &c.title)), Sense::click()), &c.title);
        arrive::item(ui, g, i, 10.0, |ui| {
            let whole = Rect::from_min_size(at, Vec2::splat(w));
            tile::cover(ui, tile::pressed(&resp, whole, 0.04), whole, c, tile::round());
            let on = widgets::active_state(ui, &c.target).is_some();
            let color = if on { tile::accent_ink(ui) } else { theme::text() };
            let put = |ui: &Ui, text: &str, y: f32, font: egui::FontId, color: egui::Color32, by: f32| {
                let g = widgets::galley(ui, text, font, color, w - by);
                let x = if c.round { at.x + (w - g.size().x) / 2.0 } else { at.x + by };
                ui.painter().galley(pos2(x, y), g, color);
            };
            put(ui, &c.title, whole.bottom() + 7.0, theme::semibold(13.0), color, 0.0);
            let pin = pinned(c);
            if pin {
                widgets::icon_turned(ui, pos2(at.x + 5.0, whole.bottom() + 33.0), icon::PIN, 11.0, tile::accent_ink(ui), 40.0);
            }
            put(ui, &c.subtitle, whole.bottom() + 25.0, theme::regular(12.0), theme::text_dim(), if pin { 14.0 } else { 0.0 });
        });
        tile::card_menu(&resp, c, false, side(c), acts);
        if resp.clicked() {
            acts.push(Action::Open(c.target.clone()));
        }
    }
}

/// The order it's in and whether that's rows or pictures; or the box to look for something.
fn tools_line(app: &mut App, ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let page = app.page.clone();
    if app.phone.library.find.is_some() {
        find_box(app, ui, r);
        return;
    }
    let now = app.find.sort(&page);
    let options = [(Sort::Default, crate::tr!("ui-recent")), (Sort::Title, "A–Z"), (Sort::TitleDesc, "Z–A")];
    let name = options.iter().find(|(s, _)| *s == now).map_or(options[0].1, |(_, n)| n);
    let g = widgets::galley(ui, name, theme::semibold(13.5), theme::text(), 200.0);
    let at = Rect::from_min_size(r.min, vec2(g.size().x + 34.0, r.height()));
    let sort = named(ui.interact(at, ui.scope_id().with("library-sort"), Sense::click()), crate::tr!("ui-sort"));
    vector::path(ui, "M3 16l4 4l4-4M7 20V4M21 8l-4-4l-4 4M17 4v16", 2.0, pos2(at.left() + 8.0, at.center().y), 17.0, theme::text());
    ui.painter().galley(pos2(at.left() + 23.0, at.center().y - g.size().y / 2.0), g, theme::text());
    widgets::menu_popup(&sort).show(|ui| {
        widgets::menu_body(ui, 190.0);
        for (s, name) in options {
            if widgets::menu_choice(ui, name, s == now) {
                app.find.set_sort(&page, s);
            }
        }
    });
    let at = Rect::from_center_size(pos2(r.right() - 9.0, r.center().y), vec2(44.0, r.height()));
    let v = &mut app.phone.library;
    let swap = named(ui.interact(at, ui.scope_id().with("library-look"), Sense::click()), if v.grid { crate::tr!("nav-library-rows") } else { crate::tr!("nav-library-tiles") });
    let d = if v.grid { "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" } else { "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z" };
    vector::path(ui, d, 2.0, at.center(), 19.0, theme::text());
    if swap.clicked() {
        v.grid = !v.grid;
    }
}

fn find_box(app: &mut App, ui: &mut Ui, r: Rect) {
    let v = &mut app.phone.library;
    let b = r.with_max_y(r.top() + 38.0);
    ui.painter().rect_filled(b, theme::corner(9.0), theme::glass(0.12));
    vector::path(ui, tabs::GLASS, 2.2, pos2(b.left() + 19.0, b.center().y), 17.0, theme::text_dim());
    let inner = Rect::from_min_max(b.min + vec2(36.0, 3.0), b.max - vec2(42.0, 3.0));
    let words = v.find.get_or_insert_default();
    let edit = ui.put(
        inner,
        egui::TextEdit::singleline(words)
            .hint_text(egui::RichText::new(crate::tr!("nav-library-find")).color(theme::text_faint()))
            .font(theme::regular(15.0))
            .frame(egui::Frame::NONE)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(inner.width()),
    );
    if std::mem::take(&mut v.find_opens) {
        edit.request_focus();
    }
    let x = Rect::from_center_size(pos2(b.right() - 20.0, b.center().y), vec2(42.0, 40.0));
    let close = named(ui.interact(x, ui.scope_id().with("library-find-out"), Sense::click()), crate::tr!("ui-cancel"));
    icon_at(ui, x.center(), icon::X, 17.0, theme::text_dim());
    if close.clicked() {
        v.find = None;
        edit.surrender_focus();
    }
}

fn nothing(ui: &mut Ui, text: &str) {
    ui.add_space(70.0);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).font(theme::regular(15.0)).color(theme::text_dim())));
}

fn signed_out(app: &mut App, ui: &mut Ui) {
    ui.add_space(90.0);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        vector::path(ui, tabs::BOOKS, 1.6, r.center(), 58.0, theme::text_dim());
        ui.add_space(18.0);
        ui.label(egui::RichText::new(crate::tr!("nav-library-yours")).font(theme::bold(20.0)).color(theme::text()));
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(crate::tr!("nav-library-sign-in")).font(theme::regular(14.0)).color(theme::text_dim())).wrap());
        ui.add_space(20.0);
        if widgets::pill(ui, crate::tr!("settings-sign-in-with-google"), Some(icon::CIRCLE_USER), true).clicked() {
            app.start_sign_in(ui.ctx());
        }
    });
}

// ------------------------------------------------------------------ songs

/// A kind that's a list of songs.
fn songs(app: &mut App, ui: &mut Ui, tab: LibTab, now: f64) {
    let rows = Rows::new(app, now);
    ui.add_space(6.0);
    pages::library_songs(app, ui, tab, &rows, now);
}
