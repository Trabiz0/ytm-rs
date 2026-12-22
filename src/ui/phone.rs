//! What a phone or a tablet has otherwise: how big everything is drawn, and the layout of a
//! screen too narrow for a desktop window's.

use egui::{Event, Id, LayerId, Rangef, Rect, Ui, Vec2, pos2, vec2};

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

/// Whether the screen is too narrow for a desktop window's layout: a phone's, held upright.
pub fn upright(ctx: &egui::Context) -> bool {
    here() && ctx.content_rect().width() < 640.0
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

/// The page's margins, from the sidebar and from the screen's right edge.
pub fn page_margins(ctx: &egui::Context) -> [f32; 2] {
    if upright(ctx) { [16.0, 16.0] } else { [28.0, 20.0] }
}

// ------------------------------------------------------------------ size

/// How wide a phone's screen is, in points, with everything at its smallest, 100%: the
/// layout is a desktop window's, and needs that much.
const FIT: f32 = 560.0;
/// The least it still works in, so how big everything can get.
const LEAST: f32 = 430.0;
/// The size on a phone until another is picked. At 100% its text is small.
const USUAL: f32 = 1.2;
/// The sizes to pick from.
const SIZES: [f32; 6] = [1.0, 1.1, 1.2, 1.3, 1.5, 1.75];

/// The zoom of 100% on a screen whose short side is `side`: a phone's is less than a
/// desktop's, a tablet's the same.
fn fit(side: f32) -> f32 {
    (side / FIT).clamp(0.7, 1.0)
}

/// How big everything is on a screen whose short side is `side`: as `picked`, or its usual.
pub fn size(side: f32, picked: Option<f32>) -> f32 {
    picked.unwrap_or(if fit(side) < 1.0 { USUAL } else { 1.0 })
}

/// The zoom for that, as far as the screen has room for it.
pub fn zoom(side: f32, picked: Option<f32>) -> f32 {
    (fit(side) * size(side, picked)).min(side / LEAST).max(fit(side))
}

/// The sizes a screen whose short side is `side` has room for.
pub fn sizes(side: f32) -> impl Iterator<Item = f32> {
    SIZES.into_iter().filter(move |s| *s == 1.0 || *s == USUAL || fit(side) * s <= side / LEAST)
}

/// The screen's short side, in points of the system's own size.
pub fn short_side(ctx: &egui::Context) -> f32 {
    ctx.viewport_rect().size().min_elem() * ctx.zoom_factor()
}

/// How much closer together the player bar's buttons are on a screen `width` wide than at
/// 100%: drawn bigger, they stay where they are.
pub fn bar_squeeze(width: f32) -> f32 {
    (width / FIT).clamp(0.75, 1.0)
}

/// The size of a heading that's `px` elsewhere. Drawn bigger, a phone's grows less than the
/// rest: big as it is, it would take three lines beside its buttons.
pub fn heading(ctx: &egui::Context, px: f32) -> f32 {
    if upright(ctx) { px * bar_squeeze(ctx.content_rect().width()).max(0.9) } else { px }
}

/// A card's side, `most` where there's room: on a phone two go side by side, `gap` apart, in
/// a page `room` wide.
pub fn card_side(ctx: &egui::Context, room: f32, gap: f32, most: f32) -> f32 {
    if upright(ctx) { ((room - gap) / 2.0).clamp(most * 0.6, most) } else { most }
}

// ------------------------------------------------------------------ top row

/// Where the row above the page has everything.
#[derive(Clone, Copy, Debug)]
pub struct TopRow {
    pub back: Rect,
    pub forward: Rect,
    pub refresh: Rect,
    pub search: Rect,
    pub account: Rect,
}

impl TopRow {
    /// A round button's side.
    const BUTTON: f32 = 36.0;
    /// Between the search box and what's beside it.
    const GAP: f32 = 8.0;

    /// In `row`, right of the sidebar. In the `middle`, the search box is the screen's (`screen`),
    /// back left of it, forward and refresh right of it; else it follows all three. While it's
    /// typed in (`typing`, 0 to 1) it takes their room as well, to show more of the words.
    pub fn new(screen: Rangef, row: Rect, middle: bool, typing: f32) -> Self {
        let button = |x: f32| Rect::from_center_size(pos2(x, row.center().y), Vec2::splat(Self::BUTTON));
        let r = Self::BUTTON / 2.0;
        let (back, account) = (button(row.left() + r), button(row.right() - r));
        let (forward, refresh, search) = if middle {
            let c = screen.center();
            let half = (c - back.right() - Self::GAP).min(account.left() - 4.0 * r - c).max(0.0);
            // The two in the middle of what's left before the account's.
            let between = (c + half + account.left()) / 2.0;
            (button(between - r), button(between + r), Rangef::new(c - half, c + half))
        } else {
            let refresh = button(back.center().x + 80.0);
            (button(back.center().x + 40.0), refresh, Rangef::new(refresh.right() + 2.0 * Self::GAP, account.left() - Self::GAP))
        };
        let open = Rangef::new(row.left(), account.left() - Self::GAP);
        let search = Rangef::new(egui::lerp(search.min..=open.min, typing), egui::lerp(search.max..=open.max, typing));
        Self { back, forward, refresh, search: Rect::from_x_y_ranges(search, row.y_range()), account }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The short sides of the iPhones and iPads there are.
    const PHONES: [f32; 8] = [320.0, 375.0, 390.0, 393.0, 402.0, 420.0, 430.0, 440.0];
    const TABLETS: [f32; 4] = [744.0, 820.0, 834.0, 1024.0];

    /// 100% is the size phones had everything before there was a choice, and what's bigger is so
    /// by as much as it says, wherever there's room for it.
    #[test]
    fn sizes_are_against_what_fits() {
        for side in PHONES {
            let before = (side / 560.0).clamp(0.7, 1.0);
            assert_eq!(zoom(side, Some(1.0)), before, "{side}");
            assert!(zoom(side, None) > before, "{side}: bigger until another is picked");
            // The smallest screens have a little less.
            for s in sizes(side).filter(|_| side > 360.0) {
                assert!((zoom(side, Some(s)) - before * s).abs() < 1e-4, "{side} {s}");
            }
        }
        for side in &PHONES[1..] {
            assert_eq!(zoom(*side, None), zoom(*side, Some(1.2)), "{side}");
            assert!(sizes(*side).any(|s| s == 1.2) && sizes(*side).all(|s| s <= 1.31), "{side}");
        }
        for side in TABLETS {
            assert_eq!(zoom(side, None), 1.0, "{side}: as on a desktop");
            assert!(sizes(side).any(|s| s == 1.5), "{side}");
        }
    }

    /// However big, there's room for the layout, and a size too big for the screen (picked on
    /// another, and brought here by a backup) is only as big as fits.
    #[test]
    fn there_is_always_room() {
        for side in PHONES.into_iter().chain(TABLETS) {
            for picked in [None, Some(1.0), Some(1.3), Some(1.75), Some(9.0)] {
                let width = side / zoom(side, picked);
                assert!(width >= LEAST - 0.01, "{side} {picked:?}: {width}");
            }
            // Smaller than it was isn't offered, nor done.
            assert_eq!(zoom(side, Some(0.5)), fit(side), "{side}");
        }
    }

    /// The search box is in the middle of the screen, however wide it is, and nothing in the
    /// row touches anything else.
    #[test]
    fn the_search_box_is_in_the_middle() {
        for width in 430..=640 {
            let (screen, row) = (Rangef::new(0.0, width as f32), Rect::from_x_y_ranges(92.0..=width as f32 - 16.0, 14.0..=56.0));
            let t = TopRow::new(screen, row, true, 0.0);
            assert!((t.search.center().x - screen.center()).abs() < 0.01, "{width}: {t:?}");
            assert!(t.search.width() >= 150.0, "{width}: {t:?}");
            let order = [t.back, t.search, t.forward, t.refresh, t.account];
            assert!(order.windows(2).all(|w| w[0].right() <= w[1].left() + 0.01), "{width}: {t:?}");
            assert!(order[0].left() >= row.left() && order[4].right() <= row.right() + 0.01, "{width}: {t:?}");
            assert!(order.iter().all(|r| (r.center().y - row.center().y).abs() < 0.01), "{width}: {t:?}");
        }
    }

    /// Off the middle, it follows the buttons, to the account's.
    #[test]
    fn beside_the_buttons_it_takes_the_rest() {
        let row = Rect::from_x_y_ranges(92.0..=544.0, 14.0..=56.0);
        let t = TopRow::new(Rangef::new(0.0, 560.0), row, false, 0.0);
        let order = [t.back, t.forward, t.refresh, t.search, t.account];
        assert!(order.windows(2).all(|w| w[0].right() < w[1].left()), "{t:?}");
        assert_eq!(t.search.right(), t.account.left() - TopRow::GAP);
    }

    /// Typed in, it has the row but for the account's button, both ways round.
    #[test]
    fn typing_opens_it() {
        let row = Rect::from_x_y_ranges(92.0..=451.0, 14.0..=56.0);
        for middle in [true, false] {
            let at = |typing| TopRow::new(Rangef::new(0.0, 467.0), row, middle, typing).search;
            assert_eq!(at(1.0).x_range(), Rangef::new(92.0, 407.0));
            assert!(at(0.0).width() < at(0.5).width() && at(0.5).width() < at(1.0).width());
        }
    }
}
