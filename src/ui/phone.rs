//! What a phone or a tablet has otherwise: how big everything is drawn, and a phone's own
//! layout, held upright, in the modules below.

use egui::{Event, Id, LayerId, Rect, Ui, Vec2, vec2};

pub mod card;
pub mod create;
pub mod drawer;
pub mod frame;
pub mod head;
pub mod home;
pub mod library;
pub mod menu;
pub mod moving;
pub mod picks;
pub mod player;
pub mod search;
pub mod sheet;
pub mod strip;
pub mod tabs;
pub mod tile;

/// In from the screen's sides.
pub const SIDE: f32 = 16.0;
/// Room for the keyboard under a list, for its end to come out from behind it.
pub const KEYS: f32 = 350.0;

/// What a phone's own layout keeps from frame to frame.
#[derive(Default)]
pub struct State {
    /// The last frame had this layout.
    pub on: bool,
    /// This layout has never been there before.
    pub cover_first: bool,
    /// How much of the screen's bottom the tabs and the card over them take, points.
    pub foot: f32,
    pub tabs: tabs::Tabs,
    /// The Search tab's box is open: what it finds as it's typed in is there instead of the page.
    pub typing: bool,
    pub pull: frame::Pull,
    pub refresh: frame::Refresh,
    pub drawer: drawer::Drawer,
    pub create: sheet::Sheet,
    pub create_open: bool,
    /// Settings was there in the last frame.
    pub in_settings: bool,
    pub library: library::View,
    pub player: player::Player,
    /// The song's name on the card, pulled sideways.
    pub aside: card::Aside,
    /// The colour of the cover on the album's or playlist's page that's open, by its id;
    /// without one until it's known.
    pub tint: Option<(String, Option<egui::Color32>)>,
}

/// Whether this is a phone or a tablet. Dev hook: YTM_PHONE=1 has their layout elsewhere, and
/// YTM_PHONE=<percent> at that size (see `zoom`).
pub fn here() -> bool {
    #[cfg(test)]
    if PRETEND.get() {
        return true;
    }
    cfg!(target_os = "ios") || super::dev::dev_var("YTM_PHONE").is_some()
}

#[cfg(test)]
thread_local! {
    /// This thread's test is about a phone.
    static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A phone for the rest of a test, until what this gives is dropped.
#[cfg(test)]
pub fn pretend() -> impl Drop {
    struct Until;
    impl Drop for Until {
        fn drop(&mut self) {
            PRETEND.set(false);
        }
    }
    PRETEND.set(true);
    Until
}

/// Whether the screen has a phone's own layout: too narrow for a desktop window's, and higher
/// than it's wide.
pub fn upright(ctx: &egui::Context) -> bool {
    here() && narrow(window(ctx))
}

/// The window's size, in points of the system's own size.
pub fn window(ctx: &egui::Context) -> Vec2 {
    ctx.data(|d| d.get_temp(window_id())).unwrap_or_else(|| ctx.viewport_rect().size() * ctx.zoom_factor())
}

/// Keeps the size the system gives the window, before each frame. In the frame that the zoom
/// changes egui's own leaves out what's clear around the notch: the zoom that fits that would be
/// another one, and the next frame's the first again, and so on.
pub fn note_window(ctx: &egui::Context, raw: &egui::RawInput) {
    if let Some(r) = raw.screen_rect.filter(|_| here()) {
        let size = r.size() * ctx.zoom_factor();
        ctx.data_mut(|d| d.insert_temp(window_id(), size));
    }
}

fn window_id() -> Id {
    Id::unique("phone-window")
}

/// Has the window drawn as big as it's to be, at the size `picked`. Turned on its side, a phone
/// has a desktop window's layout, drawn smaller to have the room.
pub fn fit(ctx: &egui::Context, picked: Option<f32>) {
    let window = window(ctx);
    let zoom = zoom(window, picked);
    if window.min_elem() > 0.0 && (zoom - ctx.zoom_factor()).abs() > 0.005 {
        ctx.set_zoom_factor(zoom);
    }
}

fn narrow(window: Vec2) -> bool {
    window.x < 600.0 && window.x < window.y
}

/// `rect` is drawn over what's in the same layer: a finger that comes down there isn't on that.
/// Every frame.
pub fn cover(ui: &Ui, rect: Rect) {
    let (pass, layer) = (ui.ctx().cumulative_pass_nr(), ui.layer_id());
    ui.data_mut(|d| {
        let covers: &mut Vec<(u64, LayerId, Rect)> = d.get_temp_mut_or_default(covers_id());
        covers.retain(|(at, ..)| at + 1 >= pass);
        covers.push((pass, layer, rect));
    });
}

/// Whether something's drawn over `at` in the layer of `ui`.
pub fn covered(ui: &Ui, at: egui::Pos2) -> bool {
    let layer = ui.layer_id();
    ui.data(|d| d.get_temp::<Vec<(u64, LayerId, Rect)>>(covers_id())).is_some_and(|c| c.iter().any(|(_, on, r)| *on == layer && r.contains(at)))
}

fn covers_id() -> Id {
    Id::unique("phone-covers")
}

/// How far up something in the middle of a phone's screen goes to be in the middle of what's left
/// of it over the keyboard, points.
pub fn over_keys(ctx: &egui::Context) -> f32 {
    let up = here() && ctx.egui_wants_keyboard_input();
    let t = crate::theme::anim_bool(ctx, "phone-keys", up, 0.25);
    let below = ctx.viewport_rect().bottom() - ctx.content_rect().bottom();
    // On its side there's next to nothing left over it.
    let tall = KEYS.min(0.5 * ctx.viewport_rect().height());
    t * (tall - below).max(0.0) / 2.0
}

/// The strips behind the notch and the home indicator, which egui leaves bright around the modal
/// `id`, darkened as the rest is. Before it's shown.
pub fn shade_edges(ctx: &egui::Context, id: Id, shade: egui::Color32) {
    let (view, safe) = (ctx.viewport_rect(), ctx.content_rect());
    if view == safe {
        return;
    }
    let mut painter = ctx.layer_painter(LayerId::new(egui::Order::Foreground, id));
    painter.set_clip_rect(view);
    let beside = view.with_min_y(safe.top()).with_max_y(safe.bottom());
    for strip in [view.with_max_y(safe.top()), view.with_min_y(safe.bottom()), beside.with_max_x(safe.left()), beside.with_min_x(safe.right())] {
        painter.rect_filled(strip, 0.0, shade);
    }
}

/// Something felt in the hand, where the phone can.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tap {
    /// Letting go now would do something, or a song was picked up.
    Bump,
    /// A song moved past one more place.
    Step,
}

pub fn tap(tap: Tap) {
    #[cfg(target_os = "ios")]
    crate::ios::tap(tap);
    #[cfg(not(target_os = "ios"))]
    log::debug!("tap: {tap:?}");
}

// ------------------------------------------------------------------ lists

/// A list as last drawn.
#[derive(Clone, Copy)]
struct List {
    id: Id,
    layer: LayerId,
    rect: Rect,
    /// Where its first row is, scrolled away or not, and when.
    top: f32,
    at: f64,
    /// How fast it goes, points a second.
    speed: f32,
}

/// How fast a list still goes for a finger on it to only stop it, points a second.
const GLIDES: f32 = 25.0;

fn lists_id() -> Id {
    Id::unique("phone-lists")
}

/// Every frame, first thing inside a list's scroll area: see `catch`.
pub fn list(ui: &Ui) {
    if !here() {
        return;
    }
    let (id, top, at) = (ui.scope_id(), ui.max_rect().top(), ui.input(|i| i.time));
    let mut list = List { id, layer: ui.layer_id(), rect: ui.clip_rect(), top, at, speed: 0.0 };
    ui.data_mut(|d| {
        let lists: &mut Vec<List> = d.get_temp_mut_or_default(lists_id());
        if let Some(before) = lists.iter().find(|l| l.id == id) {
            // A frame can be laid out twice.
            list.speed = if at > before.at { (top - before.top).abs() / (at - before.at) as f32 } else { before.speed };
        }
        lists.retain(|l| l.id != id && at - l.at < 0.2);
        lists.push(list);
    });
}

/// As `list`, for something that scrolls itself, going `speed` points a second.
pub fn glides(ui: &Ui, id: Id, rect: Rect, speed: f32) {
    let (layer, at) = (ui.layer_id(), ui.input(|i| i.time));
    ui.data_mut(|d| {
        let lists: &mut Vec<List> = d.get_temp_mut_or_default(lists_id());
        lists.retain(|l| l.id != id && at - l.at < 0.2);
        if speed > GLIDES {
            lists.push(List { id, layer, rect, top: 0.0, at, speed });
        }
    });
}

/// A finger that comes down on a list gliding on stops it and does nothing else, as on any
/// phone: without this it's a tap, and plays whatever song happened to be there.
pub fn catch(ctx: &egui::Context, events: &mut Vec<Event>) {
    if !here() {
        return;
    }
    // egui's lists only go with a finger once it has seen one: the first swipe would do nothing.
    if !ctx.input(|i| i.has_touch_screen()) {
        events.insert(0, Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::Cancel, pos: egui::Pos2::ZERO, force: None });
    }
    lift(ctx, events);
    let down = events.iter().enumerate().find_map(|(i, e)| match e {
        Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => Some((i, *pos)),
        _ => None,
    });
    let Some((i, pos)) = down else { return };
    let glides = ctx.data(|d| d.get_temp::<Vec<List>>(lists_id())).unwrap_or_default().into_iter().any(|l| l.speed > GLIDES && l.rect.contains(pos) && ctx.layer_id_at(pos) == Some(l.layer));
    if glides {
        // There and back again, further than a tap goes: egui makes no click of it.
        events.splice(i + 1..i + 1, [Event::PointerMoved(pos + vec2(20.0, 0.0)), Event::PointerMoved(pos)]);
    }
}

/// The system takes a finger for itself (a swipe home, Control Center) without its being let go,
/// and egui goes on taking it for down: what's under it would stay pressed until the next one.
/// What went with it goes back at once (see `finger`), and a frame later it's let go of, too far
/// from where it came down for a tap.
fn lift(ctx: &egui::Context, events: &mut Vec<Event>) {
    let id = Id::unique("phone-taken");
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    if let Some(at) = ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(id)) {
        events.splice(0..0, [Event::PointerMoved(at + vec2(20.0, 0.0)), Event::PointerMoved(at), button(at, false), Event::PointerGone]);
        return;
    }
    let (mut down, mut at) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
    let mut taken = None;
    for e in events.iter() {
        match e {
            Event::PointerButton { button: egui::PointerButton::Primary, pressed, .. } => (down, taken) = (*pressed, None),
            Event::PointerMoved(to) => at = Some(*to),
            Event::PointerGone if down => taken = at,
            _ => {}
        }
    }
    if let Some(at) = taken {
        ctx.data_mut(|d| d.insert_temp(id, at));
        ctx.request_repaint();
    }
}

/// Whether there's a finger on the screen that the app has.
pub fn finger(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.primary_down() && i.pointer.latest_pos().is_some())
}

/// The page's margins, from the sidebar and from the screen's right edge.
pub fn page_margins(ctx: &egui::Context) -> [f32; 2] {
    if upright(ctx) { [16.0, 16.0] } else { [28.0, 20.0] }
}

// ------------------------------------------------------------------ size

/// How wide a phone's short side has to be, in points, for a desktop window's layout: turned on
/// its side it has that.
const FIT: f32 = 560.0;
/// How much bigger than what fits like that it's drawn: its text would be small.
const BIGGER: f32 = 1.2;
/// The least a desktop window's layout still works in, and a phone's own.
const LEAST: [f32; 2] = [430.0, 340.0];
/// The sizes to pick from.
const SIZES: [f32; 8] = [0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.5, 1.75];

/// The zoom of 100% in a `window`. A phone's own layout is made for its screen, and a tablet has
/// the room of a desktop window.
fn usual(window: Vec2) -> f32 {
    let fit = window.min_elem() / FIT;
    if narrow(window) || fit >= 1.0 { 1.0 } else { fit.max(0.7) * BIGGER }
}

/// The most there's room for.
fn most(window: Vec2) -> f32 {
    window.min_elem() / LEAST[usize::from(narrow(window))]
}

/// The zoom in a `window`, at the size `picked` or 100%, as far as there's room for it.
pub fn zoom(window: Vec2, picked: Option<f32>) -> f32 {
    (usual(window) * picked.unwrap_or(1.0).max(SIZES[0])).min(most(window).max(0.5))
}

/// The sizes a `window` has room for.
pub fn sizes(window: Vec2) -> impl Iterator<Item = f32> {
    SIZES.into_iter().filter(move |s| *s <= 1.0 || usual(window) * s <= most(window))
}

/// How much closer together the player bar's buttons are on a screen `width` wide than at
/// 100%: drawn bigger, they stay where they are.
pub fn bar_squeeze(width: f32) -> f32 {
    (width / FIT).clamp(0.75, 1.0)
}

/// The size of a heading that's `px` in a desktop window.
pub fn heading(ctx: &egui::Context, px: f32) -> f32 {
    if upright(ctx) { (px * 0.92).min(22.0) } else { px }
}

/// A card's side, `most` where there's room: on a phone two go side by side, `gap` apart, in
/// a page `room` wide.
pub fn card_side(ctx: &egui::Context, room: f32, gap: f32, most: f32) -> f32 {
    if upright(ctx) { ((room - gap) / 2.0).clamp(most * 0.6, most) } else { most }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The iPhones and iPads there are, held upright.
    const PHONES: [[f32; 2]; 8] = [[320.0, 568.0], [375.0, 667.0], [375.0, 812.0], [390.0, 844.0], [393.0, 852.0], [402.0, 874.0], [430.0, 932.0], [440.0, 956.0]];
    const TABLETS: [[f32; 2]; 4] = [[744.0, 1133.0], [820.0, 1180.0], [834.0, 1194.0], [1024.0, 1366.0]];

    /// A finger as winit tells of it: `Cancel` where the system takes it.
    pub fn touch(phase: egui::TouchPhase, pos: egui::Pos2) -> Vec<Event> {
        let touch = Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None };
        let press = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        match phase {
            egui::TouchPhase::Start => vec![touch, Event::PointerMoved(pos), press(true)],
            egui::TouchPhase::Move => vec![touch, Event::PointerMoved(pos)],
            egui::TouchPhase::End => vec![touch, press(false), Event::PointerGone],
            egui::TouchPhase::Cancel => vec![touch, Event::PointerGone],
        }
    }

    /// One the system takes for itself taps nothing and leaves nothing pressed, and the next one
    /// taps as ever.
    #[test]
    fn a_finger_the_system_takes_is_let_go() {
        use egui::TouchPhase::*;
        let _phone = pretend();
        let ctx = egui::Context::default();
        let mut time = 1.0;
        let mut frame = |mut events: Vec<Event>| {
            catch(&ctx, &mut events);
            time += 1.0 / 60.0;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(393.0, 852.0))), time: Some(time), events, ..Default::default() };
            let mut told = (false, false);
            ctx.run_ui(raw, |ui| {
                let button = ui.allocate_exact_size(vec2(300.0, 300.0), egui::Sense::click()).1;
                told = (button.is_pointer_button_down_on(), button.clicked());
            }).textures_delta.clear();
            told
        };
        let at = egui::pos2(100.0, 100.0);
        frame(vec![]);
        frame(vec![]);
        assert_eq!(frame(touch(Start, at)), (true, false));
        assert!(!frame(touch(Cancel, at)).1);
        for _ in 0..5 {
            assert_eq!(frame(vec![]), (false, false));
        }
        assert_eq!(frame(touch(Start, at)), (true, false));
        assert!(frame(touch(End, at)).1);
        // Taken and down again before the next frame: that shows it pressed a frame later.
        frame(touch(Start, at));
        frame(touch(Cancel, at));
        assert!(!frame(touch(Start, at)).1);
        assert_eq!(frame(vec![]), (true, false));
        assert!(frame(touch(End, at)).1);
    }

    /// Turned, it's drawn at one other size, and stays at that, also with the room that the notch
    /// and the home indicator take.
    #[test]
    fn a_turned_phone_settles_at_one_size() {
        let _phone = pretend();
        for [up, side] in turned(&PHONES).chain(turned(&TABLETS)) {
            let ctx = egui::Context::default();
            let mut sizes = Vec::new();
            for frame in 0..60 {
                let (window, clear) = match frame {
                    0..20 | 40.. => (up, egui::epaint::MarginF32 { top: 62.0, bottom: 22.0, ..Default::default() }),
                    _ => (side, egui::epaint::MarginF32 { left: 62.0, right: 62.0, bottom: 14.0, ..Default::default() }),
                };
                // As egui-winit and the app put it together.
                let z = ctx.zoom_factor();
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, window / z)),
                    safe_area_insets: Some(egui::SafeAreaInsets(clear / z)),
                    time: Some(1.0 + f64::from(frame) / 60.0),
                    ..Default::default()
                };
                note_window(&ctx, &raw);
                ctx.run_ui(raw, |ui| fit(ui.ctx(), None)).textures_delta.clear();
                sizes.push(ctx.zoom_factor());
            }
            for (turn, window) in [(0, up), (20, side), (40, up)] {
                let still = &sizes[turn + 3..turn + 20];
                assert!(still.iter().all(|z| (z - zoom(window, None)).abs() <= 0.005), "{window:?}: {still:?}");
            }
        }
    }

    /// Upright and on its side.
    fn turned(sizes: &[[f32; 2]]) -> impl Iterator<Item = [Vec2; 2]> {
        sizes.iter().map(|&[w, h]| [vec2(w, h), vec2(h, w)])
    }

    /// A phone held upright has its own layout, in points of the system's own size. Nothing
    /// else has, but a window as narrow beside another app on a tablet.
    #[test]
    fn a_phones_layout_is_for_a_phone_held_upright() {
        for [up, side] in turned(&PHONES) {
            assert!(narrow(up) && !narrow(side), "{up:?}");
        }
        for [up, side] in turned(&TABLETS) {
            assert!(!narrow(up) && !narrow(side), "{up:?}");
        }
        assert!(narrow(vec2(375.0, 1133.0)) && narrow(vec2(507.0, 1194.0)));
        for [up, _] in turned(&PHONES[1..]) {
            assert_eq!(zoom(up, None), 1.0, "{up:?}");
        }
    }

    /// On its side a phone is drawn as before it had a layout of its own.
    #[test]
    fn on_its_side_it_fits_a_desktop_windows() {
        for [_, side] in turned(&PHONES) {
            let z = zoom(side, None);
            assert_eq!(z, ((side.y / 560.0).max(0.7) * 1.2).min(side.y / 430.0), "{side:?}");
        }
        for [up, side] in turned(&TABLETS) {
            assert_eq!([zoom(up, None), zoom(side, None)], [1.0, 1.0], "{up:?}: as on a desktop");
        }
    }

    /// However big, there's room for the layout, and a size too big for the screen (picked on
    /// another, and brought here by a backup) is only as big as fits.
    #[test]
    fn there_is_always_room() {
        for window in turned(&PHONES).chain(turned(&TABLETS)).flatten() {
            let least = LEAST[usize::from(narrow(window))];
            for picked in [None, Some(1.0), Some(1.3), Some(1.75), Some(9.0)] {
                let short = window.min_elem() / zoom(window, picked);
                assert!(short >= least - 0.01, "{window:?} {picked:?}: {short}");
            }
            // Nor smaller than can be picked.
            assert_eq!(zoom(window, Some(0.1)), zoom(window, Some(0.8)), "{window:?}");
        }
    }

    /// What's offered is so much bigger or smaller, and there's always a bigger and a smaller.
    #[test]
    fn a_size_is_what_it_says() {
        for window in turned(&PHONES[1..]).chain(turned(&TABLETS)).flatten() {
            let sizes: Vec<f32> = sizes(window).collect();
            assert!(sizes.contains(&0.8) && sizes.contains(&1.0), "{window:?}: {sizes:?}");
            for s in sizes {
                assert!((zoom(window, Some(s)) - zoom(window, None) * s).abs() < 1e-4 || zoom(window, None) >= most(window), "{window:?} {s}");
            }
        }
        for [up, _] in turned(&PHONES[1..]) {
            assert!(sizes(up).any(|s| s == 1.1), "{up:?}");
        }
    }
}
