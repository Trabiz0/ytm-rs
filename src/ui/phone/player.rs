//! Now playing on a phone: all of the screen, pulled up from the card over the tabs and down
//! again. The cover is big, with the song and the player under it. Asked for, the lyrics (or
//! what's related, or the comments) take its place, and it goes into the corner over them.

use egui::{Align2, Color32, Context, CornerRadius, Id, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::widgets::{self, named};
use super::super::{Action, App, LibTab, NpTab, Page, Repeat, ab_loop, fmt_end, fmt_time, lists, nowplaying, pages, ratings, shell, vector};
use super::card;
use super::sheet::{Away, Mover};
use super::strip::strip_at;
use crate::model::{Target, Track};
use crate::theme::{self, icon};

/// In from the screen's sides.
const EDGE: f32 = 24.0;
const HEAD: f32 = 48.0;
/// The line for Song and Video, over the cover.
const SWITCH: f32 = 44.0;
/// Under the cover: the song, how far it is, its buttons, and the others.
const NAMES: f32 = 56.0;
const SEEK: f32 = 44.0;
const BUTTONS: f32 = 72.0;
pub const FOOT: f32 = 46.0;
/// The cover in the corner, over the lyrics.
const SMALL: f32 = 50.0;

#[derive(Default)]
pub struct Player {
    pub mover: Mover,
    /// The cover, pulled sideways.
    aside: card::Aside,
}

/// The finger that pulls it.
pub fn pull_id() -> Id {
    Id::unique("phone-player-pull")
}

/// How far the song is, and how long, seconds.
pub fn times(app: &App) -> (f32, f32) {
    let status = &app.audio.status;
    let total = status.duration().map(|d| d.as_secs_f32()).or(app.current().and_then(|t| t.duration).map(|d| d as f32)).unwrap_or(0.0);
    (app.seek_drag.unwrap_or(status.position_smooth().as_secs_f32()).min(total.max(0.0)), total)
}

/// Every frame: with the finger, or on its way. How much of it is up, 0 to 1.
pub fn risen(app: &mut App, ctx: &Context) -> f32 {
    let span = ctx.viewport_rect().height();
    let there = app.current().is_some();
    let mut open = app.np_open && there;
    let mover = &mut app.phone.player.mover;
    let up = if mover.step(ctx, &mut open, Away::Down, span) { mover.up(span) } else { 0.0 };
    if there {
        app.np_open = open;
    }
    up
}

/// Where everything is on a screen, down from `head`'s end.
struct Places {
    head: Rect,
    /// The line for Song and Video.
    switch: Rect,
    cover: Rect,
    small: Rect,
    names: Rect,
    seek: Rect,
    buttons: Rect,
    foot: Rect,
}

impl Places {
    /// In `room`, with a cover (or a video) `tall` for each point it's wide.
    fn new(room: Rect, switch: bool, tall: f32) -> Self {
        let line = |y: f32, h: f32| Rect::from_min_size(pos2(room.left(), y), vec2(room.width(), h));
        let over = if switch { SWITCH } else { 0.0 };
        let rest = NAMES + SEEK + BUTTONS + FOOT;
        let left = (room.height() - HEAD - over - rest).max(80.0);
        // The cover is as wide as there is, or what a low screen has room for.
        let side = room.width().min(left - 26.0).max(80.0);
        let spare = left - side;
        let head = line(room.top(), HEAD);
        let switch = line(head.bottom(), over);
        let slot = line(switch.bottom() + 0.36 * spare, side);
        let cover = Rect::from_center_size(slot.center(), vec2(if tall < 1.0 { room.width() } else { side }, side * tall));
        let names = line(slot.bottom() + 0.26 * spare, NAMES);
        let seek = line(names.bottom() + 0.06 * spare, SEEK);
        let buttons = line(seek.bottom() + 0.07 * spare, BUTTONS);
        let foot = line(buttons.bottom() + 0.13 * spare, FOOT);
        let small = Rect::from_min_size(pos2(room.left(), head.bottom() + 4.0), Vec2::splat(SMALL));
        Self { head, switch, cover, small, names, seek, buttons, foot }
    }
}

/// Now playing, `up` of it there.
pub fn overlay(app: &mut App, ctx: &Context, up: f32, now: f64) {
    let (view, screen) = (ctx.viewport_rect(), ctx.content_rect());
    let sheet = view.translate(vec2(0.0, view.height() * (1.0 - up)));
    let layer = nowplaying::layer();
    let area = egui::Area::new(layer.id).order(layer.order).fixed_pos(view.min).constrain(false).fade_in(false);
    // On its way out a finger is on what's behind it again.
    area.interactable(app.np_open).show(ctx, |ui| {
        ui.set_clip_rect(view);
        let shown = sheet.intersect(view);
        let under = ui.allocate_rect(shown, Sense::click_and_drag()).id;
        nowplaying::backdrop(app, ui, sheet, shown, now, None);
        let room = Rect::from_min_max(
            pos2(sheet.left() + EDGE, sheet.top() + screen.top() - view.top()),
            pos2(sheet.right() - EDGE, sheet.bottom() - (view.bottom() - screen.bottom())),
        );
        body(app, ui, sheet, room, now);
        // Down, unless something there has the finger: the lyrics, or how far the song is.
        let free = ctx.dragged_id().is_none_or(|d| d == under || d == pull_id());
        app.phone.player.mover.pulled_from(ctx, pull_id(), layer, Away::Down, sheet, free, view.height());
    });
}

fn body(app: &mut App, ui: &mut Ui, sheet: Rect, room: Rect, now: f64) {
    let Some(track) = app.current().cloned() else { return };
    // What's heard, for its heart and its menu: a song version can stand in for a music video.
    let heard = app.playing_track().cloned().unwrap_or_else(|| track.clone());
    let video = app.shown_video().cloned();
    if video.is_none() {
        nowplaying::leave_video(app);
    }
    // The queue is a sheet of its own.
    if app.np_tab == NpTab::UpNext || app.np_tab == NpTab::Comments && !app.show_comments {
        app.np_tab = NpTab::Art;
    }
    let no_lyrics = app.no_lyrics() || video.is_some();
    let motion = nowplaying::panel_motion(app, ui.ctx(), &track.id, no_lyrics, now);
    // 0: the cover, 1: the panel in its place.
    let p = theme::ease_in_out(motion.p);
    let switch = nowplaying::shows_switch(app, &track);
    let at = Places::new(room, switch, if video.is_some() { 9.0 / 16.0 } else { 1.0 });

    // The panel, between the song's name up there and how far it is.
    let top = if video.is_some() { at.small.top() + room.width() * 9.0 / 16.0 + 12.0 } else { at.small.bottom() + 12.0 };
    if motion.panel_vis > 0.001 {
        let r = Rect::from_min_max(pos2(sheet.left() + super::SIDE, top), pos2(sheet.right() - super::SIDE, at.seek.top() - 10.0));
        let clip = Rect::from_x_y_ranges(sheet.x_range(), r.y_range()).intersect(ui.clip_rect());
        nowplaying::panel(app, ui, r, clip, (motion.tab, motion.panel_vis), no_lyrics, true, now);
    }
    match &video {
        Some(video) => {
            let small = Rect::from_min_size(at.small.min, vec2(room.width(), room.width() * 9.0 / 16.0));
            picture(app, ui, mix(at.cover, small, p), video);
        }
        None => cover(app, ui, (at.cover, at.small), p, &track, &heard, now),
    }
    // The song's name, under the cover or beside it.
    let big = 1.0 - (p / 0.45).clamp(0.0, 1.0);
    if big > 0.0 {
        names(app, ui, at.names, (22.0, 16.0), big, &track, &heard);
    }
    let little = ((p - 0.55) / 0.45).clamp(0.0, 1.0);
    if little > 0.0 && video.is_none() {
        let r = Rect::from_min_max(pos2(at.small.right() + 13.0, at.small.top()), pos2(room.right(), at.small.bottom()));
        names(app, ui, r, (17.0, 14.0), little, &track, &heard);
    }
    seek(app, ui, at.seek);
    buttons(app, ui, at.buttons);
    foot(app, ui, at.foot, no_lyrics);
    let lyrics_menu = app.np_tab == NpTab::Lyrics && (!no_lyrics || app.lyrics.is_some());
    head(app, ui, at.head, p, &heard, lyrics_menu, no_lyrics);
    if switch && p < 0.5 {
        ui.scope(|ui| {
            ui.multiply_opacity(1.0 - 2.0 * p);
            nowplaying::song_video_switch(app, ui, at.switch);
        });
    }
}

fn mix(a: Rect, b: Rect, t: f32) -> Rect {
    if t <= 0.0 { a } else { a.lerp_towards(&b, t) }
}

/// The cover at the first of `at`, or `p` of the way to the second. A finger sideways on it
/// brings in the next song, or the one before.
fn cover(app: &mut App, ui: &mut Ui, at: (Rect, Rect), p: f32, track: &Track, heard: &Track, now: f64) {
    use crate::preset::Shape;
    let whole = at.0;
    let step = ui.clip_rect().width();
    let mut aside = std::mem::take(&mut app.phone.player.aside);
    let off = if p < 0.01 {
        let area = Rect::from_x_y_ranges(ui.clip_rect().x_range(), whole.y_range());
        aside.songs(app, ui, area, step)
    } else {
        0.0
    };
    app.phone.player.aside = aside;
    let art = mix(whole, at.1, p).translate(vec2(off, 0.0));
    let side = art.width();
    let cs = &app.look().cover;
    let round = cs.shape != Shape::Rounded;
    let radius = if round { side / 2.0 } else { cs.radius_pct.map_or(cs.radius, |f| f * whole.width()).min(egui::lerp(18.0..=6.0, p)) };
    let top_only = cs.top_only;
    let r = radius.min(255.0) as u8;
    let corners = if top_only && !round { CornerRadius { nw: r, ne: r, sw: 0, se: 0 } } else { CornerRadius::same(r) };
    let px = (whole.width() * ui.ctx().pixels_per_point()) as u32;
    if off.abs() > 0.5 {
        // Both are whole while they move.
        let there = app.current().cloned();
        let beside = card::beside(app, off < 0.0);
        let next = art.translate(vec2(if off < 0.0 { step } else { -step }, 0.0));
        for (r, t) in [(art, there), (next, beside)] {
            if let Some(t) = t.filter(|_| ui.is_rect_visible(r)) {
                if round {
                    widgets::paint_disc(ui, r.center(), side / 2.0, &t, 0.0, Color32::WHITE, px);
                } else {
                    widgets::paint_song_cover_shown(ui, r, &t, radius, px);
                }
            }
        }
        return;
    }
    // It has the size of the place it's drawn in, but for what's under it.
    nowplaying::paint_art(app, ui, (art, side), track, (round, top_only, corners, radius), now, px);
    let resp = named(ui.interact(art, ui.scope_id().with("phone-cover"), Sense::click()), &track.title);
    if resp.clicked() && p > 0.5 {
        app.np_tab = NpTab::Art;
    }
    let liked = app.heard_liked();
    widgets::right_click_menu(&resp).show(|ui| widgets::song_menu(ui, heard, None, liked, None, None, &mut app.actions));
}

/// The song's video at `r`: a tap plays or pauses it, two make it fill the screen.
fn picture(app: &mut App, ui: &mut Ui, r: Rect, track: &Track) {
    let radius = theme::corner(10.0);
    match nowplaying::video_frame(app, ui.ctx(), track) {
        Some(tex) => {
            // As much of `r` as its shape has.
            let [w, h] = tex.size().map(|s| s.max(1) as f32);
            let fit = (r.width() / w).min(r.height() / h);
            let at = Rect::from_center_size(r.center(), vec2(w, h) * fit);
            ui.painter().rect_filled(r, radius, Color32::BLACK);
            egui::Image::from_texture((tex.id(), at.size())).corner_radius(radius).paint_at(ui, at);
        }
        None => nowplaying::video_placeholder(ui, r, track, radius),
    }
    let playing = app.playing();
    let resp = named(ui.interact(r, ui.scope_id().with("phone-video"), Sense::click()), if playing { crate::tr!("ui-pause") } else { crate::tr!("ui-play") });
    let full = nowplaying::corner_button(ui, pos2(r.right() - 26.0, r.bottom() - 26.0), icon::EXPAND, crate::tr!("player-full-screen"), 1.0);
    if full.clicked() {
        app.set_video_fullscreen(ui.ctx(), true);
    } else if resp.double_clicked() {
        // The first of the two paused it, or played it: back as it was.
        app.actions.push(Action::TogglePlay);
        app.set_video_fullscreen(ui.ctx(), true);
    } else if resp.clicked() {
        app.actions.push(Action::TogglePlay);
    }
}

/// The song's name and its artists in `r`, `shown` of it, the heart at the end.
fn names(app: &mut App, ui: &mut Ui, r: Rect, (title, artist): (f32, f32), shown: f32, track: &Track, heard: &Track) {
    let look = app.look();
    let style = &look.now_playing;
    let fonts = if style.title_lyric_font {
        [theme::lyric_font(&look.lyrics.font, style.title_weight, title), theme::lyric_font(&look.lyrics.font, style.artist_weight, artist)]
    } else {
        [theme::weighted(style.title_weight, title), theme::weighted(style.artist_weight, artist)]
    };
    let [title_font, artist_font] = fonts;
    ui.scope(|ui| {
        ui.multiply_opacity(shown);
        let mut right = r.right() + 8.0;
        if app.logged_in {
            // As far in as the buttons under it.
            let w = 40.0 + title / 5.0;
            let heart = Rect::from_center_size(pos2(right - w / 2.0, r.center().y), vec2(w, 48.0));
            card::like(app, ui, heart, title.max(20.0) + 3.0, heard);
            right = heart.left();
            if app.rating_settings.player_button {
                let thumb = Rect::from_center_size(pos2(right - 18.0, r.center().y), Vec2::splat(38.0));
                ratings::player_button(app, ui, thumb, heard, title.max(20.0), true);
                right = thumb.left();
            }
        }
        let w = right - 6.0 - r.left();
        let gap = 0.18 * title;
        let y = r.center().y - (title * 1.25 + gap + artist * 1.25) / 2.0;
        let line = Rect::from_min_size(pos2(r.left(), y), vec2(w, title * 1.25));
        super::moving::title(ui, line, &track.title, track.explicit, title_font, theme::with_alpha(Color32::WHITE, style.title_alpha));
        // It leads to its album.
        if let Some(id) = track.album.as_ref().and_then(|a| a.id.clone()) {
            let name = named(ui.interact(line, ui.scope_id().with(("phone-title", &track.id)), Sense::click()), &track.title);
            if name.clicked() {
                app.actions.push(Action::Open(Target::Album(id)));
            }
        }
        widgets::linked_text(ui, pos2(r.left(), y + title * 1.25 + gap), &track.artist_line(), &track.artists, artist_font, theme::with_alpha(Color32::WHITE, 0.72), w, &mut app.actions);
    });
}

/// How far the song is, in `r`: a line to pull along, and the times under it.
fn seek(app: &mut App, ui: &mut Ui, r: Rect) {
    let (pos, total) = times(app);
    let id = ui.scope_id().with("phone-seek");
    // Room for a finger, more over it than under, where the times are.
    let hit = Rect::from_min_max(pos2(r.left() - 12.0, r.top() - 10.0), pos2(r.right() + 12.0, r.top() + 25.0));
    let resp = ui.interact(hit, id, Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(total > 0.0, pos as f64, crate::tr!("ui-seek")));
    let held = theme::anim_bool(ui.ctx(), id.with("held"), resp.dragged() || resp.is_pointer_button_down_on(), 0.15);
    let line = Rect::from_center_size(pos2(r.center().x, r.top() + 10.0), vec2(r.width(), 4.0 + 2.0 * held));
    let round = line.height() / 2.0;
    ui.painter().rect_filled(line, round, Color32::from_white_alpha(64));
    let x = line.left() + line.width() * if total > 0.0 { (pos / total).clamp(0.0, 1.0) } else { 0.0 };
    ui.painter().rect_filled(line.with_max_x(x), round, Color32::WHITE);
    ab_loop::paint_loop(app, ui, line, total, pos, round, Color32::WHITE);
    ab_loop::loop_menu(app, ui, &resp, line, total, pos);
    ui.painter().circle_filled(pos2(x, line.center().y), 5.5 + 3.0 * held, Color32::WHITE);
    let dim = theme::with_alpha(Color32::WHITE, 0.7);
    let y = r.top() + 24.0;
    widgets::time_at(ui, pos2(r.left(), y), Align2::LEFT_TOP, &fmt_time(pos as u32), theme::regular(12.0), dim);
    if total > 0.0 {
        // The other way of telling it: what's left, or all of it.
        let end = widgets::time_at(ui, pos2(r.right(), y), Align2::RIGHT_TOP, &fmt_end(pos, total, app.time_left), theme::regular(12.0), dim);
        let toggle = ui.interact(Rect::from_min_max(end.min - vec2(14.0, 0.0), end.max + vec2(14.0, 8.0)), id.with("end"), Sense::click());
        if toggle.clicked() {
            app.time_left = !app.time_left;
        }
        if let Some(at) = resp.interact_pointer_pos() {
            let t = ((at.x - line.left()) / line.width()).clamp(0.0, 1.0) * total;
            if resp.dragged_by(egui::PointerButton::Primary) {
                app.seek_drag = Some(t);
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) || resp.clicked() {
                app.seek_drag = None;
                app.actions.push(Action::Seek(t));
            }
        }
    }
}

/// A next arrow, filled; the other way round it goes back.
const NEXT: &str = "M5.2 5.1a1.1 1.1 0 0 1 1.7-.9l9.6 6.9a1.1 1.1 0 0 1 0 1.8l-9.6 6.9a1.1 1.1 0 0 1-1.7-.9zM17.4 4h2.4v16h-2.4z";
const BEFORE: &str = "M18.8 5.1a1.1 1.1 0 0 0-1.7-.9l-9.6 6.9a1.1 1.1 0 0 0 0 1.8l9.6 6.9a1.1 1.1 0 0 0 1.7-.9zM4.2 4h2.4v16h-2.4z";

/// A place for a finger at `at`.
fn spot(ui: &Ui, key: &str, at: Pos2, name: &str) -> (Response, f32) {
    let resp = named(ui.interact(Rect::from_center_size(at, Vec2::splat(56.0)), ui.scope_id().with(("phone-player", key)), Sense::click()), name);
    let press = if resp.is_pointer_button_down_on() { 0.88 } else { 1.0 };
    (resp, press)
}

/// Shuffle, the song before, play, the next one and repeat.
fn buttons(app: &mut App, ui: &mut Ui, r: Rect) {
    use crate::preset::PlayButton;
    let c = r.center();
    let out = r.width() / 2.0 - 13.0;
    let accent = app.accent_color();
    let lit = theme::lerp_color(accent, Color32::WHITE, 0.25);
    let quiet = theme::with_alpha(Color32::WHITE, 0.72);
    let toggle = |ui: &Ui, key: &str, x: f32, glyph: char, on: bool, name: &str| {
        let at = pos2(x, c.y);
        let (resp, press) = spot(ui, key, at, name);
        widgets::icon_at(ui, at, glyph, 22.0 * press, if on { lit } else { quiet });
        if on {
            ui.painter().circle_filled(at + vec2(0.0, 19.0), 2.2, lit);
        }
        resp.clicked()
    };
    if toggle(ui, "shuffle", c.x - out, icon::SHUFFLE, app.queue.shuffled(), crate::tr!("ui-shuffle")) {
        app.toggle_shuffle();
    }
    let (glyph, on) = match app.queue.repeat {
        Repeat::Off => (icon::REPEAT, false),
        Repeat::All => (icon::REPEAT, true),
        Repeat::One => (icon::REPEAT_1, true),
    };
    if toggle(ui, "repeat", c.x + out, glyph, on, crate::tr!("ui-repeat")) {
        app.queue.repeat = app.queue.repeat.next();
    }
    // Midway between those and the disc's edge.
    let between = (out + 26.0) / 2.0;
    for (key, x, path, name) in [("before", -between, BEFORE, crate::tr!("ui-previous")), ("next", between, NEXT, crate::tr!("ui-next"))] {
        let at = c + vec2(x, 0.0);
        let (resp, press) = spot(ui, key, at, name);
        vector::path(ui, path, 0.0, at, 32.0 * press, Color32::WHITE);
        if resp.clicked() {
            if key == "next" { app.next() } else { app.prev() }
        }
    }
    let playing = app.playing();
    let (resp, _) = spot(ui, "play", c, if playing { crate::tr!("ui-pause") } else { crate::tr!("ui-play") });
    let down = theme::anim_bool(ui.ctx(), resp.id.with("down"), resp.is_pointer_button_down_on(), 0.08);
    let radius = 32.0 * (1.0 - 0.06 * down);
    let kind = if app.look().app.accent_controls || app.accent_controls { PlayButton::Accent } else { app.look().chrome.play_button };
    let ink = match kind {
        PlayButton::Disc => {
            ui.painter().circle_filled(c, radius, Color32::WHITE);
            Color32::BLACK
        }
        PlayButton::Accent => {
            ui.painter().circle_filled(c, radius, accent);
            theme::on_fill(accent)
        }
        PlayButton::Bare | PlayButton::Ghost => {
            ui.painter().circle_filled(c, radius, Color32::from_white_alpha(26));
            Color32::WHITE
        }
    };
    if app.loading() || app.buffering {
        card::spinner(ui, c, 13.0, ink);
    } else {
        widgets::play_pause_glyph(ui, c, 13.0 * (1.0 - 0.06 * down), ink, playing);
    }
    if resp.clicked() {
        app.toggle();
    }
}

/// Along the bottom: where it plays, the lyrics, how fast, and the queue.
fn foot(app: &mut App, ui: &mut Ui, r: Rect, no_lyrics: bool) {
    use crate::audio::RemoteState;
    let accent = app.accent_color();
    let lit = theme::lerp_color(accent, Color32::WHITE, 0.25);
    let quiet = theme::with_alpha(Color32::WHITE, 0.72);
    let n = if app.tempo_on { 4 } else { 3 };
    let at = |i: usize| pos2(egui::lerp(r.left() + 11.0..=r.right() - 11.0, i as f32 / (n - 1) as f32), r.center().y);

    let kind = app.destination.kind();
    let there = kind.is_some() && matches!(app.audio.remote_state(), RemoteState::Connecting | RemoteState::Playing);
    let (out, press) = spot(ui, "output", at(0), crate::tr!("settings-output-device"));
    widgets::icon_at(ui, at(0), kind.map_or(icon::MONITOR_SPEAKER, crate::destination::Kind::icon), 21.0 * press, if there { lit } else { quiet });
    pages::play_on_menu(app, out.clicked(), widgets::menu_popup(&out), 320.0);

    let on = app.np_tab != NpTab::Art && !(app.np_tab == NpTab::Lyrics && no_lyrics);
    let (words, press) = spot(ui, "lyrics", at(1), crate::tr!("settings-lyrics"));
    widgets::icon_at(ui, at(1), icon::MIC_VOCAL, 21.0 * press, if on { lit } else { quiet });
    if on {
        ui.painter().circle_filled(at(1) + vec2(0.0, 18.0), 2.2, lit);
    }
    if words.clicked() {
        if on {
            app.np_tab = NpTab::Art;
        } else {
            // A song without any keeps its cover: the choice is for the next one that has them.
            app.np_tab = NpTab::Lyrics;
            if no_lyrics {
                app.toast(if app.shown_video().is_some() { crate::tr!("player-video-lyrics") } else { crate::tr!("player-no-lyrics") });
            }
        }
    }
    if app.tempo_on {
        let r = Rect::from_center_size(at(2), Vec2::splat(44.0));
        shell::tempo_button(app, ui, r, 21.0, 1.0, lit, r.bottom());
    }
    let (queue, press) = spot(ui, "queue", at(n - 1), crate::tr!("ui-queue"));
    widgets::icon_at(ui, at(n - 1), icon::LIST_MUSIC, 22.0 * press, quiet);
    if queue.clicked() {
        app.toggle_queue();
    }
}

/// The first line: the way down, what the song is played from (or, `p` of it, which panel it
/// is), and the song's menu.
fn head(app: &mut App, ui: &mut Ui, r: Rect, p: f32, heard: &Track, lyrics_menu: bool, no_lyrics: bool) {
    let y = r.center().y;
    if card::button(ui, "np-close", pos2(r.left() + 3.0, y), icon::CHEVRON_DOWN, 27.0, Color32::WHITE, crate::tr!("ui-close-now-playing")) {
        app.np_open = false;
    }
    let menu = Rect::from_center_size(pos2(r.right() - 9.0, y), Vec2::splat(34.0));
    let mut at_menu = ui.new_child(UiBuilder::new().max_rect(menu));
    nowplaying::options_menu(app, &mut at_menu, heard, lyrics_menu, false);
    let middle = Rect::from_min_max(pos2(r.left() + 30.0, r.top()), pos2(menu.left() - 8.0, r.bottom()));
    if p < 0.5 {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(middle));
        ui.multiply_opacity(1.0 - 2.0 * p);
        from(app, &ui, middle);
    } else {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(middle));
        ui.multiply_opacity(2.0 * p - 1.0);
        panels(app, &mut ui, middle, no_lyrics);
    }
}

/// What the song is played from, in two lines: a tap goes there.
fn from(app: &mut App, ui: &Ui, r: Rect) {
    let line = |text: &str, font, color, y: f32| {
        let g = widgets::galley(ui, text, font, color, r.width());
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, y - g.size().y / 2.0), g, color);
    };
    let Some((label, name, target)) = app.playing_from() else {
        return line(crate::tr!("ui-now-playing"), theme::semibold(14.0), Color32::WHITE, r.center().y);
    };
    line(label, theme::regular(11.5), theme::with_alpha(Color32::WHITE, 0.72), r.center().y - 9.0);
    line(&name, theme::semibold(13.5), Color32::WHITE, r.center().y + 8.0);
    if named(ui.interact(r, ui.scope_id().with("phone-np-from"), Sense::click()), &name).clicked() {
        // Liked Music is Library › Songs, where it was played from.
        let liked = matches!(&target, Target::Playlist(id) if id == lists::LIKED_MUSIC);
        app.actions.push(if liked { Action::Go(Page::Library(LibTab::Songs)) } else { Action::Open(target) });
    }
}

/// What can be there in the cover's place.
fn panels(app: &mut App, ui: &mut Ui, r: Rect, no_lyrics: bool) {
    let all = [(NpTab::Lyrics, crate::tr!("settings-lyrics"), !no_lyrics), (NpTab::Related, crate::tr!("player-related"), true), (NpTab::Comments, crate::tr!("player-comments"), app.show_comments)];
    let id = Id::unique("phone-np-panels-width");
    let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(r.width());
    // In the middle, as long as they fit.
    strip_at(ui, "np-panels", r, ((r.width() - wide) / 2.0).max(0.0), |ui, at| {
        let mut row = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(4000.0, r.height()))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        row.spacing_mut().item_spacing.x = 7.0;
        for (tab, label, there) in all {
            if there && widgets::default_chip(&mut row, label, app.np_tab == tab).clicked() {
                app.np_tab = tab;
            }
        }
        let w = row.min_rect().width();
        row.data_mut(|d| d.insert_temp(id, w));
        w
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On every phone it all fits, one under the other, the cover as wide as there's room for.
    #[test]
    fn it_fits_every_phone() {
        // The screen, and what's kept clear at its top and bottom.
        for [w, h, top, bottom] in [[320.0, 568.0, 20.0, 0.0], [375.0, 667.0, 20.0, 0.0], [375.0, 812.0, 50.0, 22.0], [393.0, 852.0, 59.0, 22.0], [402.0, 874.0, 62.0, 22.0], [440.0, 956.0, 62.0, 22.0]] {
            let room = Rect::from_min_max(pos2(EDGE, top), pos2(w - EDGE, h - bottom));
            for switch in [false, true] {
                for tall in [1.0, 9.0 / 16.0] {
                    let at = Places::new(room, switch, tall);
                    let down = [at.head, at.switch, at.cover, at.names, at.seek, at.buttons, at.foot];
                    for [a, b] in down.array_windows() {
                        assert!(b.top() >= a.bottom() - 0.01, "{w}x{h} switch {switch} tall {tall}: {a:?} {b:?}");
                    }
                    assert!(at.foot.bottom() <= room.bottom() + 0.01, "{w}x{h}: {:?}", at.foot);
                    assert!(at.cover.width() <= room.width() + 0.01);
                    if h > 800.0 && tall == 1.0 {
                        assert!((at.cover.width() - room.width()).abs() < 0.01, "{w}x{h}: {:?}", at.cover);
                    }
                }
            }
        }
    }
}
