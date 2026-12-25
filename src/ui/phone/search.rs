//! The Search tab: a page of coloured tiles to browse by under a box that's always there; the
//! box taking the whole screen while it's typed in; and what it finds, a kind at a time where
//! a chip says so.

use egui::{Color32, Rect, Sense, Shape, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::pages::{Rows, browse_label};
use super::super::widgets::{self, icon_at, named};
use super::super::{Action, App, Page, arrive, pages, recognize, shell, vector};
use super::{SIDE, head, tabs, tile};
use crate::backend::SearchSection;
use crate::model::{Card, Target};
use crate::theme::{self, icon};
use crate::ytm::{Mood, MoodGroup, Scope};

/// How tall the box is.
pub const BOX: f32 = 46.0;
const ROUND: f32 = 10.0;

fn hint(app: &App) -> &'static str {
    if app.show_podcasts { crate::tr!("nav-search-podcasts") } else { crate::tr!("nav-search-music") }
}

/// The box's own fill and its magnifying glass, in `r`.
fn base(ui: &Ui, r: Rect, lit: f32) {
    ui.painter().rect_filled(r, theme::corner(ROUND), theme::glass(0.12 + 0.03 * lit));
    vector::path(ui, tabs::GLASS, 2.2, pos2(r.left() + 23.0, r.center().y), 21.0, theme::text_dim());
}

/// The glyph at the box's end that listens to what's playing around you and says what it is.
fn listen(app: &mut App, ui: &Ui, r: Rect) {
    let busy = app.recognize.busy();
    let name = if busy { crate::tr!("recognize-cancel") } else { crate::tr!("recognize-overline") };
    let at = Rect::from_center_size(pos2(r.right() - 23.0, r.center().y), vec2(44.0, r.height()));
    let resp = named(ui.interact(at, ui.scope_id().with("phone-listen"), Sense::click()), name);
    icon_at(ui, at.center(), icon::HEADPHONES, 19.0, if busy { app.accent_color() } else { theme::text_dim() });
    if resp.clicked() {
        recognize::toggle(app);
    }
}

fn open_box(app: &mut App) {
    app.phone.typing = true;
    app.search_refocus = true;
}

/// The box as the Search tab's first page has it: a tap opens it to type in.
pub fn closed(app: &mut App, ui: &mut Ui, line: Rect) {
    let r = line.shrink2(vec2(SIDE, 0.0));
    let resp = named(ui.interact(r, ui.scope_id().with("phone-search"), Sense::click()), hint(app));
    base(ui, r, f32::from(u8::from(resp.is_pointer_button_down_on())));
    let y = r.center().y - 9.5;
    widgets::text_at_elided(ui, pos2(r.left() + 44.0, y), hint(app), theme::regular(15.5), theme::text_dim(), r.width() - 92.0);
    listen(app, ui, r);
    if resp.clicked() {
        app.search_text.clear();
        app.suggestions = Default::default();
        open_box(app);
    }
}

/// The box over a search's results, with its words in it, and the way back beside it.
pub fn results_field(app: &mut App, ui: &mut Ui, line: Rect) {
    let back = Rect::from_min_size(pos2(line.left() + 4.0, line.top()), vec2(40.0, line.height()));
    let resp = named(ui.interact(back, ui.scope_id().with("phone-results-back"), Sense::click()), crate::tr!("nav-back"));
    icon_at(ui, back.center(), icon::CHEVRON_LEFT, if resp.is_pointer_button_down_on() { 24.0 } else { 27.0 }, theme::text());
    if resp.clicked() {
        let ctx = ui.ctx().clone();
        app.nav_back(&ctx);
        return;
    }
    let r = Rect::from_min_max(pos2(back.right() + 2.0, line.top()), pos2(line.right() - SIDE, line.bottom()));
    let Page::Search(q) = &app.page else { return };
    let q = q.clone();
    let field = named(ui.interact(r, ui.scope_id().with("phone-results-field"), Sense::click()), hint(app));
    base(ui, r, 0.0);
    widgets::text_at_elided(ui, pos2(r.left() + 44.0, r.center().y - 9.5), &q, theme::regular(15.5), theme::text(), r.width() - 92.0);
    let clear = Rect::from_center_size(pos2(r.right() - 23.0, r.center().y), vec2(44.0, r.height()));
    let x = named(ui.interact(clear, ui.scope_id().with("phone-results-clear"), Sense::click()), crate::tr!("nav-clear-search"));
    icon_at(ui, clear.center(), icon::X, 19.0, theme::text_dim());
    if x.clicked() {
        shell::search_cleared(app, ui);
        open_box(app);
    } else if field.clicked() {
        app.search_text = q;
        app.suggest_due = Some(ui.input(|i| i.time));
        open_box(app);
    }
}

/// The kinds a search's results come in, and where else it can look: one tapped shows only
/// that, and once more everything again.
pub fn scopes(app: &mut App, ui: &mut Ui, line: Rect) {
    let Page::Search(q) = &app.page else { return };
    let q = q.clone();
    let scope = app.scope_for(&q);
    let open = app.search_all_shown();
    #[derive(Clone, Copy, PartialEq)]
    enum Chip {
        Kind(SearchSection),
        In(Scope),
    }
    let mut all: Vec<(Chip, &str, bool)> = Vec::new();
    if let Some(r) = pages::shown_results(&app.search, &app.scoped, &q, scope) {
        let videos = !app.hide_search_videos && (!r.videos.is_empty() || r.videos_more.is_some());
        for (kind, label, some) in [
            (SearchSection::Songs, crate::tr!("nav-songs"), !r.tracks.is_empty() || r.tracks_more.is_some()),
            (SearchSection::Artists, crate::tr!("nav-artists"), !r.artists.is_empty()),
            (SearchSection::Albums, crate::tr!("nav-albums"), !r.albums.is_empty()),
            (SearchSection::Playlists, crate::tr!("nav-playlists"), !r.playlists.is_empty()),
            (SearchSection::Videos, crate::tr!("nav-videos"), videos),
        ] {
            if some {
                all.push((Chip::Kind(kind), label, open == Some(kind)));
            }
        }
    }
    if app.logged_in {
        for (s, label) in [(Scope::Library, crate::tr!("nav-library")), (Scope::Uploads, crate::tr!("nav-uploads"))] {
            all.push((Chip::In(s), label, scope == s));
        }
    }
    let shown: Vec<(&str, bool)> = all.iter().map(|&(_, label, on)| (label, on)).collect();
    match head::chips(ui, "search-kinds", line, SIDE, &shown).map(|i| (all[i].0, all[i].2)) {
        Some((Chip::Kind(_), true)) => app.show_search_all(None),
        Some((Chip::Kind(kind), false)) => app.show_search_all(Some(kind)),
        Some((Chip::In(s), on)) => {
            app.search_scope = (q, if on { Scope::Everywhere } else { s });
            app.search_all = None;
            app.page_loaded();
        }
        None => {}
    }
}

// ------------------------------------------------------------------ typing

/// The box while it's typed in, with the way out of it beside it.
pub fn field(app: &mut App, ui: &mut Ui, line: Rect) {
    let cancel = widgets::galley(ui, crate::tr!("ui-cancel"), theme::semibold(14.5), theme::text(), 120.0);
    let out = Rect::from_min_max(pos2(line.right() - SIDE - cancel.size().x - 6.0, line.top()), pos2(line.right(), line.bottom()));
    let r = Rect::from_min_max(pos2(line.left() + SIDE, line.top()), pos2(out.left() - 6.0, line.bottom()));
    let body = ui.interact(r, ui.scope_id().with("phone-field"), Sense::click());
    base(ui, r, 1.0);
    let some = !app.search_text.is_empty();
    let inner = Rect::from_min_max(pos2(r.left() + 44.0, r.top() + 4.0), pos2(r.right() - 46.0, r.bottom() - 4.0));
    let hint = hint(app);
    let edit = shell::search_edit(app, ui, inner, hint, 16.0);
    if some {
        let x = Rect::from_center_size(pos2(r.right() - 23.0, r.center().y), vec2(44.0, r.height()));
        let resp = named(ui.interact(x, ui.scope_id().with("phone-field-clear"), Sense::click()), crate::tr!("nav-clear-search"));
        ui.painter().circle_filled(x.center(), 10.5, theme::glass(0.2));
        icon_at(ui, x.center(), icon::X, 13.0, theme::text());
        if resp.clicked() {
            shell::search_cleared(app, ui);
            edit.request_focus();
        }
    } else {
        listen(app, ui, r);
    }
    if body.clicked() {
        edit.request_focus();
    }
    let asked = app.actions.len();
    shell::search_typed(app, ui, &edit);
    if app.actions.len() > asked {
        // What was picked is on its way: the page it opens takes the place of this.
        app.search_focused = false;
    }
    let resp = named(ui.interact(out, ui.scope_id().with("phone-field-out"), Sense::click()), crate::tr!("ui-cancel"));
    ui.painter().galley(pos2(out.left() + 6.0, out.center().y - cancel.size().y / 2.0), cancel, theme::text());
    if resp.clicked() {
        edit.surrender_focus();
        app.search_focused = false;
        app.phone.typing = false;
        app.reset_search();
    }
}

/// How much of the screen's bottom the system's keyboard can take: it doesn't say.
const KEYBOARD: f32 = 350.0;
/// How tall a line of the list is that's a search, and that's something found.
const TERM: f32 = 50.0;

/// What's under the box while it's typed in, on all of the screen: past searches, then what
/// the words so far could be, with the music they most likely mean.
pub fn typing(app: &mut App, ui: &mut Ui, room: Rect, now: f64) {
    app.page_scrolled = 0.0;
    let mut ui = ui.new_child(UiBuilder::new().scope_id(egui::Id::unique("phone-typing")).max_rect(room.shrink2(vec2(SIDE, 0.0))));
    ui.set_clip_rect(room);
    let words = app.search_text.trim().to_owned();
    let out = egui::ScrollArea::vertical().id_salt(("phone-typing", &words)).auto_shrink(false).show(&mut ui, |ui| {
        super::list(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_max_width(room.width() - 2.0 * SIDE);
        if let Some(link) = crate::link::parse(&app.search_text) {
            shell::link_row(ui, app, link);
        } else if !shell::suggesting_any(app) {
            if words.is_empty() {
                ask(ui);
            }
        } else {
            if words.is_empty() && !app.suggestions.1.is_empty() {
                tile::heading(ui, crate::tr!("nav-recent-searches"), None, None, &[], None);
            } else {
                ui.add_space(4.0);
            }
            terms(app, ui, now);
            hits(app, ui);
        }
        ui.add_space(KEYBOARD);
    });
    // Looked through with a finger, the keyboard's in the way.
    if app.search_focused && ui.input(|i| i.pointer.is_decidedly_dragging()) && out.state.velocity().y.abs() > 40.0 {
        ui.ctx().memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }
}

/// Nothing typed yet, and nothing looked for before.
fn ask(ui: &mut Ui) {
    ui.add_space(110.0);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(crate::tr!("nav-search-ask")).font(theme::bold(18.0)).color(theme::text()));
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(crate::tr!("nav-search-ask-about")).font(theme::regular(14.0)).color(theme::text_dim())).wrap());
    });
}

fn terms(app: &mut App, ui: &mut Ui, now: f64) {
    let typed = app.suggestions.0.clone();
    for (i, s) in app.suggestions.1.clone().into_iter().enumerate() {
        // The one taken out folds away, and the ones under it go up into its place.
        let gone = match &app.forgetting {
            Some((t, at)) if s.forget.as_deref() == Some(t.as_str()) => theme::ease_out(((now - at) / theme::secs(0.18)) as f32).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TERM * (1.0 - gone)), Sense::click());
        let resp = named(resp, &s.text);
        if gone > 0.0 {
            ui.ctx().request_repaint();
        }
        let mut row = ui.new_child(UiBuilder::new().id_salt(("term", i)).max_rect(r));
        row.set_clip_rect(r.expand2(vec2(SIDE, 0.0)).intersect(ui.clip_rect()));
        row.set_opacity(1.0 - gone);
        if resp.is_pointer_button_down_on() || app.suggest_sel == Some(i) {
            row.painter().rect_filled(r.expand2(vec2(SIDE, 0.0)), 0.0, theme::glass(0.07));
        }
        let y = r.top() + TERM / 2.0;
        icon_at(&row, pos2(r.left() + 11.0, y), if s.forget.is_some() { icon::HISTORY } else { icon::SEARCH }, 18.0, theme::text_dim());
        shell::suggestion_text(&row, pos2(r.left() + 38.0, y - 9.5), &s.text, &typed, r.width() - 84.0);
        let end = Rect::from_center_size(pos2(r.right() - 10.0, y), vec2(46.0, TERM));
        match s.forget {
            // A past search can be taken out of the account's history.
            Some(token) => {
                let x = named(row.interact(end, resp.id.with("forget"), Sense::click()), crate::tr!("nav-remove-recent-search"));
                icon_at(&row, end.center(), icon::X, 17.0, theme::text_faint());
                if x.clicked() && gone == 0.0 {
                    if let Some((t, _)) = app.forgetting.take() {
                        app.suggestions.1.retain(|s| s.forget.as_deref() != Some(t.as_str()));
                    }
                    app.forgetting = Some((token.clone(), now));
                    app.suggest_sel = None;
                    app.suggest_round += 1;
                    app.forgets_pending += 1;
                    app.backend.request(crate::backend::Req::ForgetSearch(token));
                }
            }
            // Its words into the box, to go on from.
            None => {
                let fill = named(row.interact(end, resp.id.with("fill"), Sense::click()), crate::tr!("nav-search-fill"));
                vector::path(&row, "M7 17V7h10M17 17L7 7", 1.9, end.center(), 18.0, theme::text_faint());
                if fill.clicked() {
                    app.search_text = format!("{} ", s.text);
                    app.search_refocus = true;
                    app.suggest_sel = None;
                    app.suggest_due = Some(now);
                }
            }
        }
        if resp.clicked() {
            app.search_focused = false;
            app.actions.push(Action::Go(Page::Search(s.text)));
        }
    }
    if let Some((t, _)) = app.forgetting.take_if(|(_, at)| now - *at >= theme::secs(0.18)) {
        app.suggestions.1.retain(|s| s.forget.as_deref() != Some(t.as_str()));
        app.suggest_sel = None;
    }
}

fn hits(app: &mut App, ui: &mut Ui) {
    let hits = app.suggestions.2.clone();
    if !hits.is_empty() && !app.suggestions.1.is_empty() {
        ui.add_space(6.0);
    }
    for (i, mut c) in hits.into_iter().enumerate() {
        c.subtitle = shell::hit_line(&c);
        let liked = matches!(&c.target, Target::Song(t) if app.liked.contains(&t.id));
        let line = tile::Line { card: &c, cover: 48.0, pinned: false, more: true };
        if tile::row(ui, ("hit", i), &line, liked, None, &mut app.actions).clicked() {
            app.search_focused = false;
            // A song plays and the list stays, for the next one; the rest opens its page.
            app.actions.push(Action::Open(c.target.clone()));
        }
    }
}

// ------------------------------------------------------------------ results

/// The top result: its picture, what it is, and a button that plays it.
pub fn top(ui: &mut Ui, c: &Card, liked: bool, pick: bool, acts: &mut Vec<Action>) {
    tile::heading(ui, crate::tr!("nav-top-result"), None, None, &[], None);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::click());
    let resp = named(resp, &c.title);
    let b = tile::pressed(&resp, r, 0.02);
    ui.painter().rect_filled(b, theme::corner(12.0), theme::glass(0.09));
    let whole = Rect::from_min_size(r.min + Vec2::splat(12.0), Vec2::splat(80.0));
    let img = Rect::from_min_size(b.min + Vec2::splat(12.0), whole.size());
    tile::cover(ui, img, whole, c, tile::round());
    let active = widgets::active_state(ui, &c.target);
    let playing = active == Some(true);
    let at = pos2(b.right() - 36.0, b.center().y);
    let name = if playing { crate::tr!("player-pause-item", title = c.title.as_str()) } else { crate::tr!("player-play-item", title = c.title.as_str()) };
    let play = named(ui.interact(Rect::from_center_size(at, Vec2::splat(56.0)), resp.id.with("play"), Sense::click()), &name);
    let down = play.is_pointer_button_down_on();
    ui.painter().circle_filled(at, if down { 20.5 } else { 22.0 }, theme::text());
    widgets::play_pause_glyph(ui, at, if down { 8.0 } else { 9.0 }, theme::on_text(), playing);
    let left = img.right() + 13.0;
    let width = at.x - 30.0 - left;
    let title = widgets::galley_wrapped(ui, &c.title, theme::bold(18.0), theme::text(), width, 2);
    let sub = widgets::galley_wrapped(ui, &c.subtitle, theme::regular(13.0), theme::text_dim(), width, 2);
    let y = b.center().y - (title.size().y + 3.0 + sub.size().y) / 2.0;
    let under = y + title.size().y + 3.0;
    ui.painter().galley(pos2(left, y), title, theme::text());
    ui.painter().galley(pos2(left, under), sub, theme::text_dim());
    tile::card_menu(&resp, c, liked, None, acts);
    if play.clicked() {
        acts.push(match &c.target {
            _ if active.is_some() => Action::TogglePlay,
            Target::Song(t) => Action::Open(Target::Song(t.clone())),
            t => Action::PlayCollection(t.clone(), false),
        });
    } else if resp.clicked() {
        acts.push(match &c.target {
            Target::Song(t) if pick => Action::TransferPick(t.clone()),
            t => Action::Open(t.clone()),
        });
    }
}

/// Every artist, album or playlist found, one under the other.
pub fn found(ui: &mut Ui, cards: &[Card], acts: &mut Vec<Action>) {
    ui.add_space(8.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    let g = arrive::group(ui, "phone-found");
    for (i, c) in cards.iter().enumerate() {
        let line = tile::Line { card: c, cover: 56.0, pinned: false, more: true };
        if arrive::item(ui, g, i, 10.0, |ui| tile::row(ui, ("found", i), &line, false, None, acts)).clicked() {
            acts.push(Action::Open(c.target.clone()));
        }
    }
}

// ------------------------------------------------------------------ browsing

/// How many of a group's tiles there are until it's opened.
const FIRST: usize = 6;
const TALL: f32 = 92.0;
const BETWEEN: f32 = 12.0;

/// The Search tab's first page: moods and kinds of music on coloured tiles, and what's new.
pub fn browse(app: &mut App, ui: &mut Ui, now: f64) {
    if app.explore.is_none() {
        pages::placeholder(app, ui, now, 2, tile::TILE);
        return;
    }
    let rows = Rows::new(app, now);
    let Some(e) = &app.explore else { return };
    let (first, rest) = e.moods.split_at(e.moods.len().min(1));
    // The page's first heading is nearer to what's over it than to another section.
    ui.add_space(-8.0);
    for g in first {
        moods(ui, g, true, &mut app.actions);
    }
    let new = if app.logged_in { crate::tr!("nav-new-releases-for-you") } else { crate::tr!("nav-new-releases") };
    // Show all where YouTube Music lists more than the row's pick of them.
    if e.new_all.len() > e.new_albums.len() {
        if pages::card_row_show_all(ui, "ex-new", new, &e.new_albums, &mut app.actions) {
            app.actions.push(Action::Go(Page::NewReleases));
        }
    } else {
        pages::card_row(ui, "ex-new", new, &e.new_albums, &mut app.actions);
    }
    pages::card_row(ui, "ex-charts", crate::tr!("nav-charts"), &e.charts, &mut app.actions);
    if !e.top.is_empty() {
        pages::song_grid(ui, &rows, &app.liked, &mut app.actions, "ex-top", crate::tr!("nav-top-songs"), None, &e.top, 4, true, false, None);
    }
    for g in rest {
        moods(ui, g, false, &mut app.actions);
    }
}

/// A group of tiles, two by two. `short`: only the first few, until its Show all is tapped.
fn moods(ui: &mut Ui, g: &MoodGroup, short: bool, acts: &mut Vec<Action>) {
    let open_id = egui::Id::unique(("phone-moods", &g.title));
    let short = short && g.moods.len() > FIRST && !ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let all = [widgets::HeaderButton::new(crate::tr!("nav-show-all"))];
    if tile::heading(ui, browse_label(&g.title), None, None, if short { &all } else { &[] }, None).is_some() {
        ui.data_mut(|d| d.insert_temp(open_id, true));
    }
    let shown = &g.moods[..if short { FIRST } else { g.moods.len() }];
    let lines = shown.len().div_ceil(2) as f32;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), lines * (TALL + BETWEEN) - BETWEEN), Sense::hover());
    let w = (r.width() - BETWEEN) / 2.0;
    let arr = arrive::group(ui, ("moods", &g.title));
    for (i, m) in shown.iter().enumerate() {
        let at = r.min + vec2((i % 2) as f32 * (w + BETWEEN), (i / 2) as f32 * (TALL + BETWEEN));
        let whole = Rect::from_min_size(at, vec2(w, TALL));
        if !ui.is_rect_visible(whole) {
            continue;
        }
        let title = browse_label(&m.title);
        let resp = named(ui.interact(whole, ui.scope_id().with(("mood", &m.params)), Sense::click()), title);
        arrive::item(ui, arr, 1 + i / 2, 10.0, |ui| mood_tile(ui, tile::pressed(&resp, whole, 0.03), m, title));
        if resp.clicked() {
            acts.push(Action::Go(Page::Mood(m.params.clone())));
        }
    }
}

/// A mood's own colour, for a whole tile of it: YouTube Music's are for a thin line, and most of
/// them pale.
fn mood_color(m: &Mood) -> Color32 {
    let [_, red, green, blue] = m.color.to_be_bytes();
    let mut c = egui::ecolor::Hsva::from_srgb([red, green, blue]);
    if c.s < 0.15 {
        // White and the greys get one, always the same.
        c.h = m.params.bytes().fold(7_u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) as f32 / u32::MAX as f32;
    }
    c.s = c.s.max(0.88);
    // White has to be read on it, whatever the colour.
    let mut deep = Color32::from(c);
    while theme::luma(deep) > 100.0 {
        deep = theme::lerp_color(deep, Color32::BLACK, 0.05);
    }
    deep
}

/// A mood on its own colour, with a tilted sleeve that stands out of its corner.
fn mood_tile(ui: &Ui, r: Rect, m: &Mood, title: &str) {
    let deep = mood_color(m);
    let radius = theme::corner(ROUND);
    tile::two_tone(ui, r, radius, deep, theme::lerp_color(deep, Color32::BLACK, 0.42));
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let (at, side, turn) = (r.right_bottom() + vec2(-20.0, -16.0), 56.0, 0.42_f32);
    let corner = |x: f32, y: f32| at + Vec2::angled(turn) * x + Vec2::angled(turn + std::f32::consts::FRAC_PI_2) * y;
    let h = side / 2.0;
    let sleeve = |by: Vec2, fill: Color32| Shape::convex_polygon(vec![corner(-h, -h) + by, corner(h, -h) + by, corner(h, h) + by, corner(-h, h) + by], fill, egui::Stroke::NONE);
    p.add(sleeve(vec2(-3.0, 3.0), Color32::from_black_alpha(50)));
    p.add(sleeve(Vec2::ZERO, theme::lerp_color(deep, Color32::WHITE, 0.26)));
    p.circle_filled(at, h * 0.62, theme::lerp_color(deep, Color32::BLACK, 0.25));
    p.circle_filled(at, h * 0.2, theme::lerp_color(deep, Color32::WHITE, 0.4));
    let g = widgets::galley_wrapped(ui, title, theme::bold(15.5), Color32::WHITE, r.width() - 46.0, 2);
    ui.painter().galley(r.min + vec2(12.0, 11.0), g, Color32::WHITE);
}
