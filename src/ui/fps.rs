//! Settings › Appearance › Show frame rate (iOS): the frames drawn in the last second, how
//! long the app took over each (its layout and drawing, before the GPU), and the most the
//! screen can show. Says whether a slow scroll is the app's frames or the screen's rate, as
//! does the line under the setting, for the last scroll there was.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Stats {
    began: Option<Instant>,
    /// Frames of the second so far: when each one began, and the app's time for it.
    frames: Vec<(Instant, Duration)>,
    shown: String,
    shown_at: Option<Instant>,
    run: Option<Run>,
    /// Frames a second in the last run of half a second or more, and the screen's rate then.
    last: Option<(u32, u32)>,
}

/// Frames in a row in step with the screen, as a scroll's are: when the first and the last
/// began, how many after the first, and the time the screen gave those.
struct Run {
    began: Instant,
    last: Instant,
    frames: u32,
    screen: f64,
}

static STATS: Mutex<Stats> = Mutex::new(Stats { began: None, frames: Vec::new(), shown: String::new(), shown_at: None, run: None, last: None });

impl Stats {
    /// A frame begins at `now`, in step with a screen that shows each for `every` seconds.
    fn in_step(&mut self, now: Instant, every: f64) {
        let Some(run) = self.run.as_mut().filter(|r| now - r.last < Duration::from_millis(100)) else {
            self.run = Some(Run { began: now, last: now, frames: 0, screen: 0.0 });
            return;
        };
        run.last = now;
        run.frames += 1;
        run.screen += every;
        let secs = (now - run.began).as_secs_f64();
        if secs >= 0.5 {
            self.last = Some([secs, run.screen].map(|s| (run.frames as f64 / s).round() as u32).into());
        }
    }
}

/// At the start of the frame's work.
pub fn begin() {
    let now = Instant::now();
    let mut s = STATS.lock().unwrap();
    s.began = Some(now);
    #[cfg(target_os = "ios")]
    let every = winit::platform::ios::frame_shown().map(|(_, every)| every);
    #[cfg(not(target_os = "ios"))]
    let every = None;
    if let Some(every) = every {
        s.in_step(now, every);
    }
}

/// What the last scroll ran at, and what the screen can do, in words.
pub fn last_scroll() -> String {
    let last = STATS.lock().unwrap().last;
    let most = screen_hz();
    let mut said = match last {
        Some((fps, hz)) => crate::tr!("settings-fps-last-scroll", fps = fps, hz = hz, most = most).to_string(),
        None => crate::tr!("settings-fps-screen", most = most).to_string(),
    };
    if low_power() {
        said.push(' ');
        said.push_str(crate::tr!("settings-fps-low-power"));
    }
    said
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

/// Low Power Mode, which holds the screen at 60 Hz.
fn low_power() -> bool {
    #[cfg(target_os = "ios")]
    // SAFETY: a plain getter.
    unsafe {
        let info: *mut objc2::runtime::AnyObject = objc2::msg_send![objc2::class!(NSProcessInfo), processInfo];
        if !info.is_null() {
            return objc2::msg_send![info, isLowPowerModeEnabled];
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half a second of frames in a row says what they ran at, and what the screen did
    /// meanwhile; a tap's few say nothing, and a pause starts over.
    #[test]
    fn a_scrolls_rate_and_the_screens() {
        let mut s = Stats { began: None, frames: Vec::new(), shown: String::new(), shown_at: None, run: None, last: None };
        let start = Instant::now();
        let mut at = start;
        let mut run = |s: &mut Stats, frames: u32, apart: f64, every: f64| {
            for _ in 0..frames {
                at += Duration::from_secs_f64(apart);
                s.in_step(at, every);
            }
            at += Duration::from_millis(200);
        };
        run(&mut s, 30, 1.0 / 120.0, 1.0 / 120.0);
        assert_eq!(s.last, None);
        run(&mut s, 240, 1.0 / 120.0, 1.0 / 120.0);
        assert_eq!(s.last, Some((120, 120)));
        // The app keeps up with half of what the screen shows.
        run(&mut s, 100, 1.0 / 60.0, 1.0 / 120.0);
        assert_eq!(s.last, Some((60, 120)));
        // A 60 Hz screen, then a tap.
        run(&mut s, 100, 1.0 / 60.0, 1.0 / 60.0);
        run(&mut s, 10, 1.0 / 60.0, 1.0 / 120.0);
        assert_eq!(s.last, Some((60, 60)));
    }
}
