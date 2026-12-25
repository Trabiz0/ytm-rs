//! What a phone's pages are made of: pictures with their names in strips that scroll sideways,
//! songs in columns, shortcuts two by two, and the headings over them.

use std::collections::HashSet;
use std::sync::Arc;

use egui::{Color32, Galley, Id, Pos2, Rect, Response, Sense, TextureHandle, Ui, Vec2, pos2, vec2};

use super::super::pages::Rows;
use super::super::widgets::{self, HeaderButton, RowOpts, Side, galley, icon_at, named};
use super::super::{Action, App, Page, arrive, lists, shell, vector};
use super::strip::{seen, strip};
use super::SIDE;
use crate::model::{Card, Target, Track};
use crate::theme::{self, icon};
use crate::ytm::SongRating;

/// How big a strip's pictures are, and what's between them.
pub const TILE: f32 = 152.0;
pub const GAP: f32 = 14.0;
/// How round a picture's corners are, at most.
const ROUND: f32 = 8.0;
/// A song's row, and its picture.
pub const SONG: f32 = 62.0;
const SONG_COVER: f32 = 48.0;

/// The colour of what's playing.
pub fn accent(ui: &Ui) -> Color32 {
    ui.ctx().data(|d| d.get_temp::<Color32>(Id::unique("accent"))).unwrap_or(theme::RED)
}

/// The accent, where it's text on the page.
pub fn accent_ink(ui: &Ui) -> Color32 {
    let c = accent(ui);
    if theme::light() { theme::deepen(c, theme::bg(), 4.5) } else { c }
}

pub fn round() -> f32 {
    theme::card_radius().min(ROUND)
}

// ------------------------------------------------------------------ pictures

/// White that comes in from the top left corner to the bottom right one, for two colours to
/// go into each other on anything.
fn diagonal(ui: &Ui) -> TextureHandle {
    let key = Id::unique("phone-diagonal");
    ui.ctx().data_mut(|d| d.get_temp::<TextureHandle>(key)).unwrap_or_else(|| {
        const N: usize = 32;
        let pixels = (0..N * N).map(|i| Color32::from_white_alpha((((i % N) + (i / N)) * 255 / (2 * (N - 1))) as u8)).collect();
        let image = egui::ColorImage { size: [N, N], source_size: Vec2::splat(N as f32), pixels };
        let tex = ui.ctx().load_texture("phone-diagonal", image, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(key, tex.clone()));
        tex
    })
}

/// `r` filled from one colour at its top left corner to another at its bottom right one.
pub fn two_tone(ui: &Ui, r: Rect, radius: f32, from: Color32, to: Color32) {
    ui.painter().rect_filled(r, radius, from);
    let tex = diagonal(ui);
    egui::Image::from_texture((tex.id(), r.size())).corner_radius(radius).tint(to).paint_at(ui, r);
}

/// Liked Music's own cover: a heart on the accent.
pub fn liked_cover(ui: &Ui, r: Rect, radius: f32) {
    let c = accent(ui);
    two_tone(ui, r, radius, theme::lerp_color(c, Color32::BLACK, 0.35), theme::lerp_color(c, Color32::WHITE, 0.45));
    vector::heart(ui, r.center() + vec2(0.0, r.width() * 0.01), r.width() * 0.4, true, Color32::WHITE);
}

pub fn is_liked_music(t: &Target) -> bool {
    matches!(t, Target::Playlist(id) if id == lists::LIKED_MUSIC)
}

/// A card's picture in `img`, asked for as big as it is in `whole`: a picture pressed smaller
/// is still the same one.
pub fn cover(ui: &Ui, img: Rect, whole: Rect, c: &Card, radius: f32) {
    let radius = if c.round { img.height() / 2.0 } else { radius };
    if is_liked_music(&c.target) {
        liked_cover(ui, img, radius);
        return;
    }
    let px = (whole.width().max(whole.height()) * ui.ctx().pixels_per_point()) as u32;
    if whole.width() > whole.height() * 1.2 {
        widgets::paint_cover_wide_px(ui, img, &c.thumbs, radius, px);
    } else {
        widgets::paint_cover_px(ui, img, &c.thumbs, radius, 1.0, px);
    }
    if let Target::Album(id) | Target::Playlist(id) = &c.target {
        widgets::download_veil(ui, img, radius, id);
    }
}

/// The bars over the corner of a picture whose music is there, moving while it plays.
fn playing_mark(ui: &Ui, img: Rect, playing: bool) {
    let c = img.right_bottom() - vec2(20.0, 20.0);
    ui.painter().circle_filled(c, 13.0, theme::shade(0.62));
    widgets::equalizer(ui, Rect::from_center_size(c, Vec2::splat(12.0)), ui.input(|i| i.time), playing, Color32::WHITE);
}

/// `r` as it's drawn under a finger: a little smaller.
pub fn pressed(resp: &Response, r: Rect, by: f32) -> Rect {
    let t = theme::anim_bool(&resp.ctx, resp.id.with("down"), resp.is_pointer_button_down_on(), 0.1);
    Rect::from_center_size(r.center(), r.size() * (1.0 - by * t))
}

/// The menu a card opens under a finger that stays on it.
pub fn card_menu(resp: &Response, c: &Card, liked: bool, pin: Option<Side>, acts: &mut Vec<Action>) {
    let behavior = if matches!(c.target, Target::Song(_)) { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick };
    widgets::right_click_menu(resp).close_behavior(behavior).show(|ui| widgets::card_menu_contents(ui, c, liked, pin, acts));
}

// ------------------------------------------------------------------ tiles

/// What's under a tile's picture: up to three lines, two of them the name's at most.
struct Caption {
    title: Arc<Galley>,
    sub: Arc<Galley>,
}

/// From the picture to its caption, and between the name and the line under it.
const UNDER: f32 = 9.0;
const LINE: f32 = 2.0;

impl Caption {
    fn new(ui: &Ui, c: &Card, width: f32) -> Self {
        let on = widgets::active_state(ui, &c.target).is_some();
        let title = widgets::galley_wrapped(ui, &c.title, theme::semibold(14.0), if on { accent_ink(ui) } else { theme::text() }, width, 2);
        let rows = 3 - title.rows.len().clamp(1, 2);
        let sub = widgets::galley_wrapped(ui, &c.subtitle, theme::regular(13.0), theme::text_dim(), width, rows);
        Self { title, sub }
    }

    fn height(&self, c: &Card) -> f32 {
        UNDER + self.title.size().y + if c.subtitle.is_empty() { 0.0 } else { LINE + self.sub.size().y }
    }
}

/// A picture with its name under it at `at`: a tap opens it (or plays it, a song), and a
/// finger that stays on it opens its menu.
#[allow(clippy::too_many_arguments)]
fn tile(ui: &mut Ui, i: usize, at: Pos2, size: Vec2, c: &Card, caption: &Caption, liked: bool, acts: &mut Vec<Action>) {
    let rect = Rect::from_min_size(at, size + vec2(0.0, caption.height(c)));
    let resp = named(ui.interact(rect, ui.scope_id().with(("tile", i)), Sense::click()), &c.title);
    let whole = Rect::from_min_size(at, size);
    let img = pressed(&resp, whole, 0.04);
    cover(ui, img, whole, c, round());
    if let Some(playing) = widgets::active_state(ui, &c.target) {
        playing_mark(ui, img, playing);
    }
    // A round picture is over the middle of its name.
    let line = |ui: &Ui, g: &Arc<Galley>, y: f32, color: Color32, by: f32| {
        let x = if c.round { at.x + (size.x - g.size().x) / 2.0 } else { at.x + by };
        ui.painter().galley(pos2(x, y), g.clone(), color);
    };
    let y = whole.bottom() + UNDER;
    line(ui, &caption.title, y, theme::text(), 0.0);
    if !c.subtitle.is_empty() {
        let y = y + caption.title.size().y + LINE;
        let mark = widgets::kept_downloaded(ui, &c.target);
        if mark {
            widgets::download_mark(ui, at.x, y + 8.0, 1.0);
        }
        line(ui, &caption.sub, y, theme::text_dim(), if mark { widgets::DOWNLOAD_MARK_W } else { 0.0 });
    }
    card_menu(&resp, c, liked, None, acts);
    if resp.clicked() {
        acts.push(Action::Open(c.target.clone()));
    }
}

/// How wide a card's picture is where they're `side` high.
fn width_of(c: &Card, widescreen: bool, side: f32) -> f32 {
    if widescreen && matches!(&c.target, Target::Song(t) if t.has_video()) { side * 16.0 / 9.0 } else { side }
}

/// Cards in a strip. True when the last ones are near.
pub fn cards(ui: &mut Ui, key: &str, cards: &[&Card], widescreen: bool, liked: &HashSet<String>, acts: &mut Vec<Action>) -> bool {
    if cards.is_empty() {
        return false;
    }
    let sizes: Vec<Vec2> = cards.iter().map(|c| vec2(width_of(c, widescreen, TILE), TILE)).collect();
    let captions: Vec<Caption> = cards.iter().zip(&sizes).map(|(c, s)| Caption::new(ui, c, s.x)).collect();
    let height = TILE + cards.iter().zip(&captions).map(|(c, cap)| cap.height(c)).fold(0.0, f32::max);
    let g = arrive::group(ui, key);
    let left = strip(ui, key, height, |ui, at| {
        let mut x = at.x;
        for (i, (c, size)) in cards.iter().zip(&sizes).enumerate() {
            let here = pos2(x, at.y);
            x += size.x + GAP;
            if !seen(ui, Rect::from_min_size(here, vec2(size.x, height))) {
                continue;
            }
            let is_liked = matches!(&c.target, Target::Song(t) if liked.contains(&t.id));
            arrive::item(ui, g, 1 + i, 14.0, |ui| tile(ui, i, here, *size, c, &captions[i], is_liked, acts));
        }
        x - GAP - at.x
    });
    left < 1.5 * TILE
}

/// Cards two to a line, down the page.
pub fn grid(ui: &mut Ui, key: &str, cards: &[Card], acts: &mut Vec<Action>) {
    /// What's under a picture at most, with the space to the next line.
    const CAPTION: f32 = 78.0;
    let w = (ui.available_width() - GAP) / 2.0;
    let tall = w + CAPTION;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), cards.len().div_ceil(2) as f32 * tall), Sense::hover());
    let g = arrive::group(ui, key);
    for (i, c) in cards.iter().enumerate() {
        let at = r.min + vec2((i % 2) as f32 * (w + GAP), (i / 2) as f32 * tall);
        if !ui.is_rect_visible(Rect::from_min_size(at, vec2(w, tall))) {
            continue;
        }
        let caption = Caption::new(ui, c, w);
        arrive::item(ui, g, 1 + i / 2, 14.0, |ui| tile(ui, i, at, Vec2::splat(w), c, &caption, false, acts));
    }
}

/// Songs in columns of `rows` that scroll sideways: which one was tapped, and whether the last
/// ones are near.
pub(in crate::ui) fn songs(ui: &mut Ui, key: &str, rows_ctx: &Rows, liked: &HashSet<String>, tracks: &[&Track], rows: usize, acts: &mut Vec<Action>) -> (Option<usize>, bool) {
    let rows = rows.clamp(1, tracks.len().max(1));
    let columns = tracks.len().div_ceil(rows);
    // The next column shows enough to say there is one.
    let room = ui.clip_rect().width() - 2.0 * SIDE;
    let width = if columns > 1 { room - 26.0 } else { room };
    let mut picked = None;
    let g = arrive::group(ui, key);
    let left = strip(ui, key, rows as f32 * SONG, |ui, at| {
        for (c, column) in tracks.chunks(rows).enumerate() {
            let here = Rect::from_min_size(at + vec2(c as f32 * (width + GAP), 0.0), vec2(width, rows as f32 * SONG));
            if !seen(ui, here) {
                continue;
            }
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("column", c)).max_rect(here));
            ui.spacing_mut().item_spacing.y = 0.0;
            super::super::swipe::off(&mut ui, true, |ui| {
                for (i, t) in column.iter().enumerate() {
                    let o = RowOpts { dur_w: 0.0, ..rows_ctx.opts(liked, t, None, false) };
                    let resp = arrive::item(ui, g, 1 + c + i, 10.0, |ui| widgets::track_row(ui, t, &o, acts));
                    if widgets::row_activated(ui, &resp, rows_ctx.transfer_pick) {
                        picked = Some(c * rows + i);
                    }
                }
            });
        }
        columns as f32 * (width + GAP) - GAP
    });
    (picked, left < 1.5 * width)
}

// ------------------------------------------------------------------ headings

/// A section's name, with a line over it and a picture beside it where there are such, and
/// what's at its end: the button tapped, and `hide` once the section is to go.
pub fn heading(ui: &mut Ui, title: &str, strap: Option<&str>, thumb: Option<&str>, buttons: &[HeaderButton], hide: Option<&mut bool>) -> Option<usize> {
    ui.add_space(24.0);
    let strap = strap.filter(|s| !s.is_empty());
    let tall = if thumb.is_some() { 48.0 } else if strap.is_some() { 44.0 } else { 28.0 };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
    ui.add_space(12.0 - ui.spacing().item_spacing.y.min(6.0));
    let mut right = r.right();
    let mut clicked = None;
    if let Some(hide) = hide {
        ui.push_id(("shelf-menu", title), |ui| {
            let at = Rect::from_center_size(pos2(r.right() - 6.0, r.bottom() - 14.0), vec2(36.0, 40.0));
            let more = named(ui.interact(at, ui.scope_id().with("more"), Sense::click()), &crate::tr!("home-section-options", title = title));
            icon_at(ui, at.center(), icon::ELLIPSIS_VERTICAL, 18.0, if more.is_pointer_button_down_on() { theme::text() } else { theme::text_faint() });
            widgets::menu_popup(&more).show(|ui| {
                widgets::menu_body(ui, 200.0);
                if widgets::menu_action(ui, Some(icon::X), crate::tr!("home-hide-section")) {
                    *hide = true;
                    ui.close();
                }
            });
        });
        right -= 30.0;
    }
    for (i, b) in buttons.iter().enumerate().rev() {
        let color = if b.enabled { theme::text_dim() } else { theme::text_faint() };
        let g = galley(ui, b.label, theme::semibold(13.0), color, 160.0);
        let at = Rect::from_min_max(pos2(right - g.size().x, r.bottom() - 26.0), pos2(right, r.bottom()));
        let resp = named(ui.interact(at.expand2(vec2(6.0, 9.0)), ui.scope_id().with(("heading-button", title, i)), Sense::click()), b.label);
        let color = if resp.is_pointer_button_down_on() { theme::text() } else { color };
        ui.painter().galley(pos2(at.left(), at.center().y - g.size().y / 2.0 + 1.0), g, color);
        if b.enabled && resp.clicked() {
            clicked = Some(i);
        }
        right = at.left() - 14.0;
    }
    let mut left = r.left();
    if let Some(url) = thumb {
        let at = Rect::from_min_size(r.min, Vec2::splat(48.0));
        ui.painter().circle_filled(at.center(), 24.0, theme::glass(0.1));
        widgets::paint_remote(ui, url, at, 24.0, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        left = at.right() + 10.0;
    }
    let look = &crate::preset::active().app;
    let font = theme::weighted(look.heading_weight, 21.0);
    let width = right - left - 6.0;
    if let Some(s) = strap {
        widgets::text_at_elided(ui, pos2(left, r.bottom() - 43.0), s, theme::regular(12.5), theme::text_dim(), width);
    }
    widgets::text_at_elided(ui, pos2(left, r.bottom() - 26.0), title, font, theme::text(), width);
    clicked
}

// ------------------------------------------------------------------ shortcuts

/// Things to go back to, two by two: a tap opens one.
pub fn shortcuts(ui: &mut Ui, cards: &[Card], liked: &HashSet<String>, acts: &mut Vec<Action>) {
    const TALL: f32 = 54.0;
    const BETWEEN: f32 = 8.0;
    let rows = cards.len().div_ceil(2);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (TALL + BETWEEN) - BETWEEN), Sense::hover());
    let w = (r.width() - BETWEEN) / 2.0;
    let radius = theme::corner(6.0);
    let g = arrive::group(ui, "phone-shortcuts");
    for (i, c) in cards.iter().enumerate() {
        let at = r.min + vec2((i % 2) as f32 * (w + BETWEEN), (i / 2) as f32 * (TALL + BETWEEN));
        let whole = Rect::from_min_size(at, vec2(w, TALL));
        let resp = named(ui.interact(whole, ui.scope_id().with(("shortcut", i)), Sense::click()), &c.title);
        arrive::item(ui, g, i / 2, 8.0, |ui| {
            let b = pressed(&resp, whole, 0.03);
            ui.painter().rect_filled(b, radius, theme::glass(0.11));
            let img = Rect::from_min_size(b.min, Vec2::splat(b.height()));
            cover(ui, img, Rect::from_min_size(at, Vec2::splat(TALL)), c, radius);
            let active = widgets::active_state(ui, &c.target);
            let mut right = b.right() - 8.0;
            if let Some(playing) = active {
                let bars = Rect::from_center_size(pos2(right - 8.0, b.center().y), Vec2::splat(13.0));
                widgets::equalizer(ui, bars, ui.input(|i| i.time), playing, accent_ink(ui));
                right = bars.left() - 6.0;
            }
            let color = if active.is_some() { accent_ink(ui) } else { theme::text() };
            let left = img.right() + 9.0;
            let g = widgets::galley_wrapped(ui, &c.title, theme::semibold(13.0), color, right - left, 2);
            ui.painter().galley(pos2(left, b.center().y - g.size().y / 2.0), g, color);
        });
        let liked = matches!(&c.target, Target::Song(t) if liked.contains(&t.id));
        card_menu(&resp, c, liked, None, acts);
        if resp.clicked() {
            acts.push(Action::Open(c.target.clone()));
        }
    }
}

// ------------------------------------------------------------------ rows

/// How tall the Library's rows are, and their pictures.
pub const ROW: f32 = ROW_COVER + ROW_AIR;
pub const ROW_COVER: f32 = 62.0;
const ROW_AIR: f32 = 14.0;

/// What a row says, beside its picture.
pub struct Line<'a> {
    pub card: &'a Card,
    /// How big its picture is.
    pub cover: f32,
    pub pinned: bool,
    /// There's a button at its end that opens its menu.
    pub more: bool,
}

/// A row with a picture, a name and a line under it, from one edge of the page to the other.
pub fn row(ui: &mut Ui, key: impl std::hash::Hash + std::fmt::Debug, line: &Line, liked: bool, pin: Option<Side>, acts: &mut Vec<Action>) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), line.cover + ROW_AIR), Sense::click());
    let c = line.card;
    let resp = named(resp, &c.title);
    if !ui.is_rect_visible(r) {
        return resp;
    }
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.expand2(vec2(SIDE, 0.0)), 0.0, theme::glass(0.06));
    }
    let whole = Rect::from_center_size(pos2(r.left() + line.cover / 2.0, r.center().y), Vec2::splat(line.cover));
    cover(ui, whole, whole, c, theme::thumb_radius().min(6.0));
    let active = widgets::active_state(ui, &c.target);
    let mut right = r.right();
    if line.more {
        let at = Rect::from_center_size(pos2(r.right() - 8.0, r.center().y), vec2(44.0, r.height() - 4.0));
        let more = named(ui.interact(at, ui.scope_id().with((&key, "more")), Sense::click()), crate::tr!("ui-options"));
        icon_at(ui, at.center(), icon::ELLIPSIS_VERTICAL, 19.0, theme::text_dim());
        widgets::menu_popup(&more).show(|ui| widgets::card_menu_contents(ui, c, liked, pin, acts));
        right = at.left();
    }
    if let Some(playing) = active {
        let bars = Rect::from_center_size(pos2(right - 10.0, r.center().y), Vec2::splat(15.0));
        widgets::equalizer(ui, bars, ui.input(|i| i.time), playing, accent_ink(ui));
        right = bars.left() - 8.0;
    }
    let left = whole.right() + 12.0;
    let color = if active.is_some() { accent_ink(ui) } else { theme::text() };
    let explicit = matches!(&c.target, Target::Song(t) if t.explicit);
    let (y, width) = (r.center().y, right - left - 4.0);
    let one = c.subtitle.is_empty();
    widgets::title_at(ui, pos2(left, if one { y - 10.0 } else { y - 21.0 }), &c.title, explicit, theme::semibold(15.5), color, width);
    let mut x = left;
    if line.pinned {
        widgets::icon_turned(ui, pos2(x + 6.0, y + 10.5), icon::PIN, 13.0, accent_ink(ui), 40.0);
        x += 17.0;
    }
    if widgets::kept_downloaded(ui, &c.target) {
        widgets::download_mark(ui, x, y + 10.5, 1.0);
        x += widgets::DOWNLOAD_MARK_W;
    }
    widgets::text_at_elided(ui, pos2(x, y + 2.0), &c.subtitle, theme::regular(13.0), theme::text_dim(), width - (x - left));
    card_menu(&resp, c, liked, pin, acts);
    resp
}

// ------------------------------------------------------------------ songs

/// A song's row: its picture (or its number, on an album), its name and artists, and its menu
/// at the end. A tap on it plays it or picks it, as the list has it.
pub fn song(ui: &mut Ui, t: &Track, o: &RowOpts, acts: &mut Vec<Action>) -> Response {
    let (r, base) = ui.allocate_exact_size(vec2(ui.available_width(), SONG), Sense::hover());
    if !ui.is_rect_visible(r) {
        return base;
    }
    let cy = r.center().y;
    let (rating, _, dimmed) = super::super::ratings::row(ui, t, o.liked, false);
    let faded = if o.hidden { 0.45 } else if dimmed { 0.58 } else { 1.0 };
    // While a match for a transferred song is picked, its picture plays it.
    let hit = Rect::from_min_max(pos2(if o.pick && o.number.is_none() { r.left() + SONG_COVER } else { r.left() }, r.top()), pos2(r.right() - 34.0, r.bottom()));
    let resp = named(ui.interact(hit, base.id.with("play"), Sense::click()), &widgets::song_name(&t.title, t.explicit));
    if resp.is_pointer_button_down_on() || o.selected == Some(true) {
        let fill = if o.selected == Some(true) { theme::with_alpha(o.accent, 0.16) } else { theme::glass(0.06) };
        ui.painter().rect_filled(r.expand2(vec2(SIDE, 0.0)), 0.0, fill);
    }
    let mut x = r.left();
    if let Some(on) = o.selected {
        widgets::checkbox(ui, base.id.with("pick"), pos2(x + 11.0, cy), on, false, resp.is_pointer_button_down_on());
        x += 34.0;
    }
    let play = if let Some(n) = o.number {
        let slot = Rect::from_center_size(pos2(x + 11.0, cy), Vec2::splat(22.0));
        if o.current {
            widgets::equalizer(ui, slot.shrink(3.0), o.time, o.playing, o.accent);
        } else {
            ui.painter().text(slot.center(), egui::Align2::CENTER_CENTER, n.to_string(), theme::regular(14.5), theme::with_alpha(theme::text_dim(), faded));
        }
        x += 34.0;
        slot
    } else {
        let img = Rect::from_min_size(pos2(x, cy - SONG_COVER / 2.0), Vec2::splat(SONG_COVER));
        let radius = theme::thumb_radius().min(5.0);
        widgets::paint_song_cover_px(ui, img, t, radius, (SONG_COVER * ui.ctx().pixels_per_point()) as u32);
        if dimmed {
            ui.painter().rect_filled(img, radius, theme::panel(1.0 - faded));
        }
        if o.pick && named(ui.interact(img, base.id.with("cover"), Sense::click()), crate::tr!("ui-play")).clicked() {
            acts.push(Action::Play(vec![t.clone()], 0));
        }
        if o.current {
            ui.painter().rect_filled(img, radius, theme::shade(0.5));
            widgets::equalizer(ui, img.shrink(15.0), o.time, o.playing, Color32::WHITE);
        }
        x = img.right() + 12.0;
        img
    };
    if resp.clicked_by(egui::PointerButton::Primary) {
        let on_play = o.selected.is_none() && !o.pick && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| play.contains(p));
        ui.data_mut(|d| d.insert_temp(resp.id.with("on-play"), on_play));
    }

    // Its menu, at the end and under a finger that stays on the row.
    let at = Rect::from_center_size(pos2(r.right() - 9.0, cy), vec2(44.0, SONG));
    let more = named(ui.interact(at, base.id.with("more"), Sense::click()), crate::tr!("ui-song-options"));
    icon_at(ui, at.center(), icon::ELLIPSIS_VERTICAL, 18.0, if more.is_pointer_button_down_on() { theme::text() } else { theme::text_dim() });
    let mut menu = |ui: &mut Ui| widgets::song_menu(ui, t, None, o.liked, o.remove.as_ref(), o.queue_remove, acts);
    widgets::menu_popup(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(&mut menu);
    widgets::context_popup(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(&mut menu);

    let mut right = at.left() + 6.0;
    match rating {
        Some(SongRating::Like) => {
            vector::heart(ui, pos2(right - 10.0, cy), 14.0, true, theme::with_alpha(accent_ink(ui), 0.9));
            right -= 26.0;
        }
        Some(SongRating::Dislike) => {
            vector::dislike(ui, pos2(right - 10.0, cy), 14.0, true, theme::text_faint());
            right -= 26.0;
        }
        _ => {}
    }
    let width = right - x - 4.0;
    let color = if faded < 1.0 { theme::with_alpha(theme::text_dim(), faded) } else if o.current { accent_ink(ui) } else { theme::text() };
    let artists = if o.album_artists { String::new() } else { t.artist_line() };
    let plays = t.plays.filter(|_| o.plays_col).map(|n| crate::tr!("status-plays", count = n, shown = crate::i18n::count(n)));
    let sub: Vec<String> = [o.added.clone(), Some(artists).filter(|a| !a.is_empty()), plays].into_iter().flatten().collect();
    let sub = sub.join(" • ");
    let marked = crate::downloads::is_listed(t);
    let mark = if marked { widgets::DOWNLOAD_MARK_W } else { 0.0 };
    let one = sub.is_empty();
    if marked {
        widgets::download_mark(ui, x, if one { cy } else { cy + 11.0 }, faded);
    }
    let by = if one { mark } else { 0.0 };
    widgets::title_at(ui, pos2(x + by, if one { cy - 10.0 } else { cy - 20.0 }), &t.title, t.explicit, theme::semibold(15.0), color, width - by);
    if !one {
        // The artists' names aren't links here: a finger on the row is the row's, and its menu
        // leads to them.
        widgets::text_at_elided(ui, pos2(x + mark, cy + 2.0), &sub, theme::regular(13.0), theme::with_alpha(theme::text_dim(), faded), width - mark);
    }
    resp
}

// ------------------------------------------------------------------ an album's or playlist's colour

/// What the request for a page's colour has before the page's id.
pub const PAGE_ART: &str = "phone-page:";

/// The colour the page with a cover is in, once it's known.
pub fn page_color(app: &App) -> Option<Color32> {
    let (Page::Album(id) | Page::Playlist(id)) = &app.page else { return None };
    if id == lists::LIKED_MUSIC {
        return Some(app.accent_color());
    }
    app.phone.tint.as_ref().filter(|(on, _)| on == id)?.1
}

/// Behind the top of the album's or playlist's page `id`, its cover's colour, fading out down
/// the page.
pub fn tinted_top(app: &mut App, ui: &Ui, id: &str) {
    if app.phone.tint.as_ref().is_none_or(|(on, _)| on != id)
        && let Some(o) = app.opened(id)
        && let Some(url) = o.c.thumbs.last().map(|t| t.url.clone())
    {
        app.phone.tint = Some((id.to_owned(), None));
        app.backend.request(crate::backend::Req::Art { key: format!("{PAGE_ART}{id}"), url: Some(url) });
    }
    let c = page_color(app);
    let up = theme::anim_bool(ui.ctx(), ("phone-tint", id), c.is_some(), 0.4);
    let Some(c) = c else { return };
    let c = if theme::light() { theme::lerp_color(c, Color32::WHITE, 0.35) } else { theme::lerp_color(c, Color32::BLACK, 0.38) };
    let clip = ui.clip_rect();
    let top = (ui.cursor().top() - app.page_insets[0]).min(clip.top());
    let band = Rect::from_min_max(pos2(clip.left(), top), pos2(clip.right(), ui.cursor().top() + 400.0));
    shell::smooth_vgradient(ui.painter(), band, theme::with_alpha(c, 0.8 * up), Color32::TRANSPARENT);
}
