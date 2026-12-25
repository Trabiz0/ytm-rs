//! A song's name too long for its place goes along it, all of it, and round again.

use egui::{Color32, FontId, Id, Rect, Ui, UiBuilder, pos2};

use super::super::widgets;
use crate::theme;

/// How long it stays before it goes, seconds, and how fast it goes, points a second.
const STAYS: f64 = 2.5;
const SPEED: f32 = 32.0;
/// Between its end and its start coming round again.
const GAP: f32 = 56.0;
/// How far in from its place's ends it's faded, in so many steps.
const FADE: f32 = 20.0;
const STEPS: usize = 8;

/// How far along a name `way` long, with the gap after it, is `t` seconds after it came.
fn along(t: f64, way: f32) -> f32 {
    let round = STAYS + (way / SPEED) as f64;
    ((t.rem_euclid(round) - STAYS).max(0.0) as f32 * SPEED).min(way)
}

/// `name` in `r`, from its top left: as it is where it fits.
pub fn title(ui: &mut Ui, r: Rect, name: &str, explicit: bool, font: FontId, color: Color32) {
    let badge = if explicit { 1.3 * font.size } else { 0.0 };
    let long = widgets::galley(ui, name, font.clone(), color, f32::INFINITY).size().x + badge;
    if long <= r.width() || theme::anim_off() {
        widgets::title_at(ui, r.min, name, explicit, font, color, r.width());
        return;
    }
    let ctx = ui.ctx().clone();
    let (id, now) = (Id::unique(("phone-moving", name)), ctx.input(|i| i.time));
    // Away for a while it starts over.
    let since = ctx.data(|d| d.get_temp::<(f64, f64)>(id)).filter(|(_, last)| now - last < STAYS + 1.0).map_or(now, |(since, _)| since);
    ctx.data_mut(|d| d.insert_temp(id, (since, now)));
    let way = long + GAP;
    let off = along(now - since, way);
    if off > 0.0 {
        // At most 60 a second: it goes on for as long as the player's open.
        ctx.request_repaint_after(std::time::Duration::from_millis(12));
    } else {
        let left = STAYS - (now - since).rem_euclid(STAYS + (way / SPEED) as f64);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
    }
    let step = FADE / STEPS as f32;
    // Its start is whole while it's there.
    let starts = 1.0 - (off / FADE).clamp(0.0, 1.0);
    let mut bands = vec![(r.left() + FADE, r.right() - FADE, 1.0)];
    for i in 0..STEPS {
        let a = (i as f32 + 0.5) / STEPS as f32;
        let x = i as f32 * step;
        bands.push((r.left() + x, r.left() + x + step, a.max(starts)));
        bands.push((r.right() - x - step, r.right() - x, a));
    }
    let clip = ui.clip_rect();
    for (from, to, a) in bands {
        let band = Rect::from_min_max(pos2(from, r.top() - 4.0), pos2(to, r.bottom() + 4.0)).intersect(clip);
        for x in [r.left() - off, r.left() - off + way] {
            if x > to || x + long < from || !band.is_positive() {
                continue;
            }
            let mut ui = ui.new_child(UiBuilder::new());
            ui.set_clip_rect(band);
            widgets::title_at_elided(&ui, pos2(x, r.top()), name, explicit, font.clone(), color.gamma_multiply(a), f32::INFINITY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It stays at first, goes all the way at one speed, and is back where it was without a jump.
    #[test]
    fn it_goes_round() {
        let way = 320.0;
        let round = STAYS + (way / SPEED) as f64;
        assert_eq!(along(0.0, way), 0.0);
        assert_eq!(along(STAYS - 0.01, way), 0.0);
        assert!((along(STAYS + 1.0, way) - SPEED).abs() < 0.1);
        assert!((along(round - 0.001, way) - way).abs() < 0.1);
        assert_eq!(along(round + 0.01, way), 0.0);
    }
}
