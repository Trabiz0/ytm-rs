//! Settings › Appearance › Show frame rate (iOS): the frames drawn in the last second, how
//! long the app took over each (its layout and drawing, before the GPU), and the most the
//! screen can show. Says whether a slow scroll is the app's frames or the screen's rate.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Stats {
    began: Option<Instant>,
    /// Frames of the second so far: when each one began, and the app's time for it.
    frames: Vec<(Instant, Duration)>,
    shown: String,
    shown_at: Option<Instant>,
}

static STATS: Mutex<Stats> = Mutex::new(Stats { began: None, frames: Vec::new(), shown: String::new(), shown_at: None });

/// At the start of the frame's work.
pub fn begin() {
    STATS.lock().unwrap().began = Some(Instant::now());
}

/// Ends the frame's timing when dropped: at the end of `ui`, however it returns.
pub struct Timer;

impl Drop for Timer {
    fn drop(&mut self) {
        let mut s = STATS.lock().unwrap();
        if let Some(began) = s.began.take() {
            s.frames.push((began, began.elapsed()));
        }
    }
}

pub fn show(ctx: &egui::Context, on: bool) {
    if !on {
        return;
    }
    let mut s = STATS.lock().unwrap();
    let now = Instant::now();
    s.frames.retain(|(at, _)| now - *at < Duration::from_secs(1));
    if s.shown_at.is_none_or(|at| now - at >= Duration::from_millis(250)) {
        let n = s.frames.len();
        let worst = s.frames.iter().map(|f| f.1).max().unwrap_or_default();
        let avg = s.frames.iter().map(|f| f.1).sum::<Duration>() / n.max(1) as u32;
        s.shown = format!("{n} fps · {:.1} ms avg · {:.1} ms worst · screen {} Hz", ms(avg), ms(worst), screen_hz());
        s.shown_at = Some(now);
    }
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::unique("fps")));
    let galley = painter.layout_no_wrap(s.shown.clone(), egui::FontId::monospace(12.0), egui::Color32::WHITE);
    let at = egui::pos2(rect.right() - galley.size().x - 10.0, rect.top() + 4.0);
    painter.rect_filled(egui::Rect::from_min_size(at, galley.size()).expand(4.0), 4.0, egui::Color32::from_black_alpha(200));
    painter.galley(at, galley, egui::Color32::WHITE);
    // Kept current while nothing else draws.
    ctx.request_repaint_after(Duration::from_millis(250));
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn screen_hz() -> isize {
    #[cfg(target_os = "ios")]
    // SAFETY: a getter of the main screen, on the main thread `ui` runs on.
    unsafe {
        let screen: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(UIScreen), mainScreen];
        if !screen.is_null() {
            return objc2::msg_send![screen, maximumFramesPerSecond];
        }
    }
    0
}
