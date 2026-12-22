//! Aeri: when to draw while a display link runs.
//!
//! iOS calls a display link at every refresh of the screen. A frame drawn then is on the
//! screen at the next one. winit draws whenever a frame is asked for instead, so while
//! something moves they queue up: what's under a finger trails it by two or three
//! refreshes, and the steps of a scroll come out uneven.
//!
//! Here each refresh gets one frame at most, and each frame of a drag has one refresh's
//! touches. Times are seconds of `NSProcessInfo.systemUptime`, the display link's own clock.

/// Without a call from the link for this long, it isn't running, whatever it was told.
const STALLED: f64 = 0.05;

/// The part of a refresh a frame takes, drawn by the app and then by the GPU, at the least:
/// begun later than that before the next refresh, it's on the screen at the one after.
const LATE: f64 = 0.3;

#[derive(Debug, Default)]
pub(crate) struct Pace {
    /// The link was started, and not stopped since.
    on: bool,
    /// When it was, until its first call.
    starting: Option<f64>,
    /// The refresh of its last call, and how long it is to the next.
    tick: f64,
    every: f64,
    /// The refresh the last frame drawn is on the screen at.
    shown: f64,
    /// When the last two frames drawn without the link were done.
    loose: [f64; 2],
    /// A frame was asked for, and is drawn at a refresh to come.
    wanted: bool,
    /// Touches came since the last frame.
    touched: bool,
    /// When a finger last moved, until it's lifted.
    moved: Option<f64>,
}

impl Pace {
    /// The link runs from now on, if it didn't.
    pub(crate) fn start(&mut self, now: f64) {
        if !self.on {
            self.on = true;
            self.starting = Some(now);
        }
    }

    /// The link stops: whether a frame was still waiting for it.
    pub(crate) fn stop(&mut self) -> bool {
        self.on = false;
        self.starting = None;
        std::mem::take(&mut self.wanted)
    }

    /// The link's call for the refresh at `at`, `every` before the next: whether to draw.
    pub(crate) fn tick(&mut self, now: f64, at: f64, every: f64) -> bool {
        self.starting = None;
        self.tick = at;
        self.every = every.clamp(1.0 / 240.0, 1.0 / 10.0);
        // Those just drawn, before the link's first call, have a refresh each to themselves.
        let mut taken = 0.0f64;
        for done in self.loose {
            let ready = at - ((at - done) / self.every - LATE).floor() * self.every;
            taken = ready.max(taken + self.every);
        }
        self.shown = self.shown.max(taken);
        self.wanted && self.free(now)
    }

    /// A frame's asked for: whether to draw it now, or (`false`) once the link says so.
    pub(crate) fn ask(&mut self, now: f64) -> bool {
        let draw = match self.starting {
            // One at once, for the finger that just came down, and no more before the link's
            // first call: they'd be the start of a queue.
            Some(since) if now - since < STALLED => self.loose[1] < since,
            _ => !self.runs(now) || self.free(now),
        };
        self.wanted |= !draw;
        draw
    }

    /// Touches came; `moved`: a finger is on the move.
    pub(crate) fn touch(&mut self, now: f64, moved: bool) {
        self.touched = true;
        self.moved = moved.then_some(now);
    }

    /// A frame's drawn now: when it's on the screen, if it's drawn in step with it.
    pub(crate) fn begin(&mut self, now: f64) -> Option<(f64, f64)> {
        self.wanted = false;
        self.touched = false;
        if !self.runs(now) {
            return None;
        }
        self.shown = self.next(now + LATE * self.every);
        Some((self.shown, self.every))
    }

    /// It's drawn. Past the refresh it was for, it's on the screen at the one after.
    pub(crate) fn end(&mut self, now: f64) {
        if self.runs(now) {
            self.shown = self.shown.max(self.next(now));
        } else {
            self.loose = [self.loose[1], now];
        }
    }

    fn runs(&self, now: f64) -> bool {
        self.on && self.starting.is_none() && now - self.tick < STALLED.max(2.5 * self.every)
    }

    /// The first refresh after `now`.
    fn next(&self, now: f64) -> f64 {
        // Not the one that's just been, for a call a hair before it.
        let since = ((now - self.tick) / self.every + 0.01).floor().max(0.0);
        self.tick + (since + 1.0) * self.every
    }

    /// Whether a frame drawn now would be on the screen at the next refresh, with that
    /// refresh's touches. No if one's on its way there already: drawing another would start
    /// a queue. Nor while a finger moves and its touches for this refresh aren't here yet.
    fn free(&self, now: f64) -> bool {
        let coming = !self.touched && self.moved.is_some_and(|at| now - at < 1.5 * self.every);
        !coming && self.shown < self.next(now) - 0.5 * self.every
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;

    const HZ: f64 = 120.0;
    const EVERY: f64 = 1.0 / HZ;
    /// What the GPU takes over a frame the app is done with.
    const GPU: f64 = 0.0018;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Happens {
        Tick(f64),
        Touch,
        Lift,
        /// egui asks for another frame, a little after drawing one that moves by itself.
        Again,
    }

    /// A phone: its display link, its touches, and an app that asks for a frame after touches
    /// and, while `gliding`, after every frame.
    struct Phone {
        pace: Pace,
        events: Vec<(f64, Happens)>,
        gliding: bool,
        /// How long each frame takes, from the frame it's for on.
        cost: fn(usize) -> f64,
        /// Every frame: when it's drawn, when it's to be shown (0 without the link), the
        /// touches in it.
        frames: Vec<(f64, f64, usize)>,
        /// When the screen shows each, from what's drawn alone.
        glass: Vec<f64>,
        fresh: usize,
        busy: f64,
    }

    impl Phone {
        fn new(cost: fn(usize) -> f64) -> Self {
            Self { pace: Pace::default(), events: Vec::new(), gliding: false, cost, frames: Vec::new(), glass: Vec::new(), fresh: 0, busy: 0.0 }
        }

        fn draw(&mut self, now: f64) {
            if self.frames.last().is_some_and(|f| now - f.0 < 0.025) {
                self.pace.start(now);
            }
            let (shown, every) = self.pace.begin(now).unwrap_or((0.0, EVERY));
            assert_eq!(every, EVERY);
            let end = now + (self.cost)(self.frames.len());
            self.pace.end(end);
            self.busy = end;
            // The first refresh after it's drawn that the one before it doesn't take.
            let ready = ((end + GPU) / EVERY + 1e-6).floor() * EVERY + EVERY;
            self.glass.push(self.glass.last().map_or(ready, |last| ready.max(last + EVERY)));
            self.frames.push((now, shown, std::mem::take(&mut self.fresh)));
            if self.gliding {
                self.events.push((end + 0.0002, Happens::Again));
            }
        }

        fn run(&mut self) {
            while !self.events.is_empty() {
                let i = (0..self.events.len()).min_by(|&a, &b| self.events[a].0.total_cmp(&self.events[b].0)).unwrap();
                let (at, what) = self.events.remove(i);
                // One thread: what comes during a frame waits for its end.
                let now = at.max(self.busy);
                let draw = match what {
                    Happens::Tick(refresh) => self.pace.on && self.pace.tick(now, refresh, EVERY),
                    Happens::Touch | Happens::Lift => {
                        self.pace.start(now);
                        self.fresh += 1;
                        self.pace.touch(now, what == Happens::Touch);
                        self.pace.ask(now)
                    }
                    Happens::Again => self.pace.ask(now),
                };
                if draw {
                    self.draw(now);
                }
            }
        }
    }

    fn ticks(from: usize, to: usize) -> impl Iterator<Item = (f64, Happens)> {
        (from..to).map(|k| (k as f64 * EVERY + 0.0003, Happens::Tick(k as f64 * EVERY)))
    }

    /// Steps between frames on the screen, in refreshes.
    fn steps(at: &[f64]) -> Vec<i64> {
        at.windows(2).map(|w| ((w[1] - w[0]) / EVERY).round() as i64).collect()
    }

    /// A glide: a frame at every refresh, on the screen at the next, when it was said to be.
    #[test]
    fn a_glide_gets_a_frame_every_refresh() {
        let mut phone = Phone::new(|_| 0.003);
        phone.gliding = true;
        phone.events.extend(ticks(1, 240));
        phone.events.push((EVERY + 0.0004, Happens::Again));
        phone.run();
        assert!(phone.frames.len() >= 236, "{}", phone.frames.len());
        assert!(steps(&phone.glass[2..]).iter().all(|s| *s == 1), "{:?}", steps(&phone.glass));
        for ((drawn, shown, _), glass) in phone.frames.iter().zip(&phone.glass).skip(3) {
            assert!((shown - glass).abs() < 1e-6 && glass - drawn < EVERY * 1.01);
        }
    }

    /// A drag, however a refresh's touches come: before the link's call, after it, or now one
    /// way and now the other. Every frame has one refresh's touches, one frame a refresh.
    #[test]
    fn every_frame_of_a_drag_has_one_refreshs_touches() {
        let orders: [fn(usize) -> f64; 4] = [|_| -0.0005, |_| 0.0012, |k| if k % 2 == 0 { -0.0005 } else { 0.0015 }, |k| [-0.0008, 0.0012, 0.002, -0.0003, -0.001][k * 7 % 5]];
        for (n, order) in orders.into_iter().enumerate() {
            for gliding in [false, true] {
                let mut phone = Phone::new(|_| 0.0025);
                phone.gliding = gliding;
                phone.events.extend(ticks(1, 200));
                phone.events.extend((2..190).map(|k| (k as f64 * EVERY + 0.0003 + order(k), Happens::Touch)));
                phone.run();
                let drag: Vec<_> = phone.frames.iter().filter(|f| f.0 > 6.0 * EVERY && f.0 < 188.0 * EVERY).collect();
                assert!(drag.len() >= 180, "order {n}: {} frames", drag.len());
                assert!(drag.iter().all(|f| f.2 == 1), "order {n}, gliding {gliding}: {:?}", drag.iter().map(|f| f.2).collect::<Vec<_>>());
                let glass: Vec<f64> = phone.glass.iter().zip(&phone.frames).filter(|(_, f)| f.0 > 6.0 * EVERY && f.0 < 188.0 * EVERY).map(|(g, _)| *g).collect();
                assert!(steps(&glass).iter().all(|s| *s == 1), "order {n}: {:?}", steps(&glass));
                // On the screen when it was said to be, which is what a scroll's steps go by.
                assert!(drag.iter().zip(&glass).all(|(f, g)| (f.1 - g).abs() < 1e-6), "order {n}, gliding {gliding}");
            }
        }
    }

    /// Lifting the finger hands over to the glide without a gap.
    #[test]
    fn a_lifted_finger_glides_on_at_once() {
        for late in [-0.0005, 0.0012] {
            let mut phone = Phone::new(|_| 0.0025);
            phone.gliding = true;
            phone.events.extend(ticks(1, 120));
            phone.events.extend((2..60).map(|k| (k as f64 * EVERY + 0.0003 + late, if k == 59 { Happens::Lift } else { Happens::Touch })));
            phone.run();
            let after: Vec<f64> = phone.glass.iter().copied().filter(|g| *g > 50.0 * EVERY && *g < 118.0 * EVERY).collect();
            assert!(steps(&after).iter().all(|s| *s <= 2) && steps(&after).iter().filter(|s| **s == 2).count() <= 1, "{:?}", steps(&after));
        }
    }

    /// A frame that takes too long is late by itself: the ones after it don't queue up
    /// behind it, each still on the screen a refresh after it's drawn.
    #[test]
    fn a_slow_frame_leaves_no_queue() {
        let mut phone = Phone::new(|n| if n % 40 == 20 { 0.0125 } else { 0.0025 });
        phone.gliding = true;
        phone.events.extend(ticks(1, 240));
        phone.events.push((EVERY + 0.0004, Happens::Again));
        phone.run();
        for (i, ((drawn, ..), glass)) in phone.frames.iter().zip(&phone.glass).enumerate().skip(3) {
            let most = if i % 40 == 20 { 3.0 } else { 1.01 };
            assert!(glass - drawn < EVERY * most, "frame {i}: {:.1} ms", (glass - drawn) * 1000.0);
        }
        assert!(phone.frames.len() > 218, "{}", phone.frames.len());
    }

    /// The first frames of a scroll are drawn before the link's first call, one maybe just
    /// before it. It has the next refresh; the link's own frames don't queue up behind it.
    #[test]
    fn a_frame_just_before_the_link_leaves_no_queue() {
        for (before, idle) in (0..84).flat_map(|n| [0, 28, 45, 80, 200].map(|idle| (n as f64 * 0.0001, idle as f64 * 0.0001))) {
            let mut phone = Phone::new(|_| 0.0025);
            // One drawn anyway, a little before the finger comes down.
            if idle > 0.0 {
                phone.events.push((10.0 * EVERY - before - idle, Happens::Touch));
                phone.run();
                phone.pace.stop();
            }
            let drawn = phone.frames.len();
            phone.gliding = true;
            phone.events.push((10.0 * EVERY - before, Happens::Touch));
            phone.events.extend(ticks(10, 60));
            phone.run();
            assert!(phone.frames[drawn].0 == 10.0 * EVERY - before, "at once");
            let queued = phone.frames.iter().zip(&phone.glass).skip(drawn + 1).filter(|(f, g)| *g - f.0 > EVERY * 1.01).count();
            assert_eq!(queued, 0, "{before}: {:?}", phone.frames.iter().zip(&phone.glass).map(|(f, g)| ((g - f.0) * 1e4).round() / 10.0).collect::<Vec<_>>());
        }
    }

    /// The lyrics' 60 a second on a 120 Hz screen: asked for by the clock, now just before a
    /// refresh and now just after, each is still two refreshes from the last, and said to be.
    #[test]
    fn every_other_refresh_stays_every_other() {
        let mut phone = Phone::new(|_| 0.0025);
        phone.events.extend(ticks(1, 200));
        let jitter = [0.0, 0.0006, -0.0004, 0.0009, -0.0007, 0.0003];
        phone.events.extend((4..90).map(|n| (n as f64 * 2.0 * EVERY + jitter[n % 6], Happens::Again)));
        phone.run();
        assert_eq!(phone.frames.len(), 86);
        let said: Vec<f64> = phone.frames[2..].iter().map(|f| f.1).collect();
        assert!(steps(&said).iter().all(|s| *s == 2), "{:?}", steps(&said));
        assert!(steps(&phone.glass).iter().all(|s| *s == 2), "{:?}", steps(&phone.glass));
    }

    /// Frames asked for now and then (the time of a song going by) come one at a time.
    #[test]
    fn a_frame_now_and_then_is_drawn_once() {
        let mut phone = Phone::new(|_| 0.0025);
        phone.events.extend(ticks(1, 120));
        phone.events.extend((0..10).map(|n| (0.05 + n as f64 * 0.0501, Happens::Again)));
        phone.run();
        assert_eq!(phone.frames.len(), 10);
    }

    /// No link, one that's stopped or one that's stalled: drawn as asked, and nothing waiting
    /// for it is lost.
    #[test]
    fn without_the_link_frames_are_drawn_as_asked() {
        let mut pace = Pace::default();
        assert!(pace.ask(1.0) && pace.begin(1.0).is_none());
        pace.start(1.99);
        assert!(pace.ask(1.991), "started, but not called yet");
        assert!(pace.begin(1.991).is_none());
        pace.end(1.993);
        assert!(!pace.ask(1.994), "only one before it calls");
        assert!(pace.tick(2.0, 2.0, EVERY), "the one that waited");
        assert!(pace.begin(2.001).is_some());
        pace.end(2.003);
        assert!(!pace.ask(2.004), "one a refresh");
        assert!(pace.stop(), "the frame it was to draw");
        assert!(!pace.stop());
        assert!(pace.ask(2.005) && pace.begin(2.005).is_none());
        pace.end(2.006);
        pace.start(2.9);
        assert!(!pace.tick(3.0, 3.0, EVERY));
        assert!(pace.ask(3.001));
        pace.begin(3.001);
        pace.end(3.002);
        assert!(!pace.ask(3.003));
        assert!(pace.ask(3.2) && pace.begin(3.2).is_none(), "it stopped calling");
        pace.end(3.202);
        assert!(pace.ask(3.203), "so nothing waits for it");
        pace.stop();
        pace.start(4.0);
        assert!(pace.ask(4.001) && pace.begin(4.001).is_none());
        pace.end(4.003);
        assert!(!pace.ask(4.01));
        assert!(pace.ask(4.06), "it never called");
    }
}
