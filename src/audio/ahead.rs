//! A song decoded a few seconds ahead of where it plays, on a thread of its own.
//!
//! Elsewhere the thread that hands the sound to the device decodes it as it goes, and the
//! decoder waits there for what hasn't been downloaded yet. On a phone that was a song
//! stuttering through its first seconds on a slow line, and worse: iOS stops the sound for a
//! call, or for another app, and whoever does the stopping waits until that thread is done.
//! That was the app's own main thread, or the audio engine's: nothing moved any more, or
//! nothing played, until the app was started again.
//!
//! Here the device's thread only takes what's ready, and never waits. When that runs low the
//! song holds, silent and where it is, until there's enough to go on (`Meter::holds`), rather
//! than come in bits.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rodio::Source;

use crate::stream::{Shared, TrackDecoder};

/// How much of a song is kept decoded, and how much of that has to be played before more is
/// decoded: in bursts, which cost the battery less than a steady trickle.
const KEEP: Duration = Duration::from_secs(4);
const REFILL: Duration = Duration::from_secs(1);
/// How often the decoder looks whether that much was, and how often while nothing plays.
const LOOK: Duration = Duration::from_millis(200);
const LOOK_IDLE: Duration = Duration::from_secs(1);
/// Frames decoded at a time.
const BATCH: usize = 1024;
/// The most a reader off the device's thread waits for the decoder.
const PATIENCE: Duration = Duration::from_secs(3);

/// Whether songs are decoded ahead here.
pub fn on() -> bool {
    crate::ui::phone::here()
}

/// What the decoder's thread and the one playing share.
pub struct Feed {
    /// Samples (f32 bits), going round.
    ring: Box<[AtomicU32]>,
    channels: rodio::ChannelCount,
    rate: rodio::SampleRate,
    /// Samples put in and taken out, over the whole song.
    put: AtomicU64,
    taken: AtomicU64,
    /// All there is of the song is in: it's over, or its download failed.
    ended: AtomicBool,
    /// Nobody plays it any more.
    left: AtomicBool,
    /// The device's thread has it: nothing waits there.
    live: AtomicBool,
    /// It holds for want of more (`Meter::holds`).
    holding: AtomicBool,
}

impl Feed {
    fn frames(&self, d: Duration) -> u64 {
        (d.as_secs_f64() * f64::from(self.rate.get())) as u64
    }

    /// Frames ready to play.
    pub fn ready(&self) -> u64 {
        let put = self.put.load(Ordering::Acquire);
        put.saturating_sub(self.taken.load(Ordering::Acquire)) / u64::from(self.channels.get())
    }

    /// `ready`, as time.
    fn in_hand(&self) -> Duration {
        Duration::from_secs_f64(self.ready() as f64 / f64::from(self.rate.get()))
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Whether a song playing had better hold: more than what's read at once at the top speed,
    /// and what it fades out over, is still there then.
    pub fn low(&self) -> bool {
        !self.ended() && self.ready() < self.frames(Duration::from_millis(250))
    }

    /// Whether there's enough for one that held to go on, for the `times`th time: more each
    /// time, as the line can't keep up.
    pub fn enough(&self, times: u32) -> bool {
        let secs = if times <= 1 { 1.5 } else { 2.8 };
        self.ended() || self.ready() >= self.frames(Duration::from_secs_f64(secs))
    }

    /// From here on it's the device's thread that reads.
    pub fn go_live(&self) {
        self.live.store(true, Ordering::Relaxed);
    }

    pub fn hold(&self, on: bool) {
        self.holding.store(on, Ordering::Relaxed);
    }

    /// Whether the song playing from here is silent, waiting for more of it.
    pub fn holding(&self) -> bool {
        self.holding.load(Ordering::Relaxed)
    }
}

thread_local! {
    /// The feed this thread decodes for.
    static FEED: RefCell<Option<Arc<Feed>>> = const { RefCell::new(None) };
}

/// Whether this thread decodes a song nobody plays any more: it needn't wait for the download.
pub fn left() -> bool {
    FEED.with_borrow(|f| f.as_ref().is_some_and(|f| f.left.load(Ordering::Relaxed)))
}

/// A song's decoder, on its thread: what's here only reads what that made.
pub struct Ahead {
    feed: Arc<Feed>,
    thread: Option<std::thread::Thread>,
    length: Option<Duration>,
    /// Samples read in all, how far it's known to be filled, and where in the ring it is.
    at: u64,
    known: u64,
    i: usize,
}

impl Ahead {
    /// `source` from where it is, decoded ahead from now on.
    pub fn new(source: impl Source + Send + 'static) -> Self {
        let (channels, rate, length) = (source.channels(), source.sample_rate(), source.total_duration());
        let frames = (KEEP.as_secs_f64() * f64::from(rate.get())) as usize;
        let ring = (0..frames * usize::from(channels.get())).map(|_| AtomicU32::new(0)).collect();
        let feed = Arc::new(Feed {
            ring,
            channels,
            rate,
            put: AtomicU64::new(0),
            taken: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            left: AtomicBool::new(false),
            live: AtomicBool::new(false),
            holding: AtomicBool::new(false),
        });
        let spawned = std::thread::Builder::new().name("decoder".into()).spawn({
            let feed = feed.clone();
            move || decode(source, feed)
        });
        let thread = match spawned {
            Ok(t) => Some(t.thread().clone()),
            Err(e) => {
                log::error!("audio: no thread to decode on: {e}");
                feed.ended.store(true, Ordering::Release);
                None
            }
        };
        Self { feed, thread, length, at: 0, known: 0, i: 0 }
    }

    pub fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }

    /// The next sample when all that was known to be there is read.
    #[cold]
    fn more(&mut self) -> Option<f32> {
        let since = Instant::now();
        loop {
            // Asked first: what's put in before it ended is there once it says so.
            let ended = self.feed.ended();
            self.known = self.feed.put.load(Ordering::Acquire);
            if self.at < self.known {
                return self.take();
            }
            if ended {
                return None;
            }
            // Not to get here is the player's to see to (`low`). It isn't the song's end.
            if self.feed.live.load(Ordering::Relaxed) {
                return Some(0.0);
            }
            if let Some(t) = &self.thread {
                t.unpark();
            }
            if since.elapsed() > PATIENCE {
                log::warn!("audio: the decoder is behind");
                self.feed.go_live();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn take(&mut self) -> Option<f32> {
        let s = f32::from_bits(self.feed.ring[self.i].load(Ordering::Relaxed));
        self.at += 1;
        self.i += 1;
        if self.i == self.feed.ring.len() {
            self.i = 0;
        }
        // Room for the decoder, told in steps.
        if self.at.is_multiple_of(256) || self.at == self.known {
            self.feed.taken.store(self.at, Ordering::Release);
        }
        Some(s)
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        self.feed.left.store(true, Ordering::Release);
        if let Some(t) = &self.thread {
            t.unpark();
        }
    }
}

impl Iterator for Ahead {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<rodio::Sample> {
        if self.at == self.known { self.more() } else { self.take() }
    }
}

impl Source for Ahead {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.feed.channels
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.feed.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.length
    }
    /// A seek is a decoder of its own (`AudioCmd::Replace`): this one is ahead of where it plays.
    fn try_seek(&mut self, _: Duration) -> Result<(), rodio::source::SeekError> {
        Err(rodio::source::SeekError::NotSupported { underlying_source: "a song decoded ahead" })
    }
}

/// Decodes `source` into `feed` until it's over or left, and keeps it till it's left: the
/// download goes on for as long as somebody reads.
fn decode(mut source: impl Source, feed: Arc<Feed>) {
    /// Also when the decoder fails badly: the song ends there, rather than hold for good.
    struct Ended(Arc<Feed>);
    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.ended.store(true, Ordering::Release);
            FEED.set(None);
        }
    }
    FEED.set(Some(feed.clone()));
    #[cfg(target_os = "ios")]
    crate::ios::soon();
    let ended = Ended(feed.clone());
    let (len, ch) = (feed.ring.len() as u64, u64::from(feed.channels.get()));
    let (batch, refill) = (BATCH as u64 * ch, feed.frames(REFILL) * ch);
    let (mut put, mut i, mut full, mut seen) = (0u64, 0usize, false, 0u64);
    let gone = || feed.left.load(Ordering::Acquire);
    'song: while !gone() {
        let taken = feed.taken.load(Ordering::Acquire);
        let room = len - (put - taken);
        if room < if full { refill } else { batch } {
            full = true;
            std::thread::park_timeout(if std::mem::replace(&mut seen, taken) == taken { LOOK_IDLE } else { LOOK });
            continue;
        }
        full = false;
        for _ in 0..batch {
            let Some(s) = source.next() else {
                feed.put.store(put, Ordering::Release);
                break 'song;
            };
            feed.ring[i].store(s.to_bits(), Ordering::Relaxed);
            put += 1;
            i += 1;
            if i == feed.ring.len() {
                i = 0;
            }
        }
        feed.put.store(put, Ordering::Release);
    }
    drop(ended);
    while !gone() {
        std::thread::park_timeout(Duration::from_secs(5));
    }
}

/// How long a song waits, once its decoder has something, for enough of it to be here to
/// start (or to go on from a seek) and not run dry right after.
#[derive(Clone, Copy)]
pub struct Need(Duration);

/// A song starting: better a moment later than cut in its first seconds.
pub const START: Need = Need(Duration::from_secs(8));
/// A seek, where what played goes on until the new spot is there.
pub const SEEK: Need = Need(Duration::from_secs(3));

/// Enough on any line: it's a while before it runs dry, if ever.
const PLENTY: Duration = Duration::from_secs(12);

/// What's decoded for a start, always.
const DECODED: Duration = Duration::from_secs(1);

/// `decoder`, placed at `at` in `shared`'s song, for the engine to play: decoded ahead where
/// that's on, once there's enough of it for a start that doesn't stutter. Waits for that (or
/// for the download to fail, or to be stopped), so never on the engine's thread.
pub fn ready(decoder: TrackDecoder, shared: &Shared, at: Duration, need: Need) -> TrackDecoder {
    if !on() || matches!(decoder, TrackDecoder::Ahead(_)) {
        return decoder;
    }
    let ahead = Ahead::new(decoder);
    wait(&ahead.feed, shared, at, need);
    TrackDecoder::Ahead(Box::new(ahead))
}

fn wait(feed: &Feed, shared: &Shared, at: Duration, need: Need) {
    let (from, mut decoded) = (Instant::now(), None);
    while !feed.ended() && !shared.cancelled() {
        let hand = feed.in_hand();
        if hand >= DECODED {
            let since = *decoded.get_or_insert_with(Instant::now);
            // (Nothing tells how much is here of a file whose length isn't known.)
            if shared.length_ms() == 0 || shared.lasts(at, hand) || hand + shared.in_memory_from(at + hand) >= PLENTY || since.elapsed() >= need.0 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    log::debug!("audio: {:?} decoded ahead after {:?}", feed.in_hand(), from.elapsed());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZero;

    const RATE: u32 = 48_000;

    /// `n` stereo frames counting up, `stall`ing for a while before frame `at`.
    struct Counting {
        i: u32,
        n: u32,
        stall: Option<(u32, Duration)>,
    }

    impl Iterator for Counting {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if let Some((_, d)) = self.stall.take_if(|(at, _)| *at * 2 == self.i) {
                std::thread::sleep(d);
            }
            (self.i < self.n * 2).then(|| {
                self.i += 1;
                (self.i - 1) as f32
            })
        }
    }

    impl Source for Counting {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> rodio::ChannelCount {
            NonZero::new(2).unwrap()
        }
        fn sample_rate(&self) -> rodio::SampleRate {
            NonZero::new(RATE).unwrap()
        }
        fn total_duration(&self) -> Option<Duration> {
            Some(Duration::from_secs_f64(f64::from(self.n) / f64::from(RATE)))
        }
    }

    fn until(what: &str, ok: impl Fn() -> bool) {
        let from = Instant::now();
        while !ok() {
            assert!(from.elapsed() < Duration::from_secs(10), "never {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Every sample, in order, many times round the ring, and then the end.
    #[test]
    fn it_reads_the_song_as_it_is() {
        let n = RATE * 11 + 7;
        let mut a = Ahead::new(Counting { i: 0, n, stall: None });
        assert_eq!(a.total_duration(), Some(Duration::from_secs_f64(f64::from(n) / f64::from(RATE))));
        for i in 0..n * 2 {
            assert_eq!(a.next(), Some(i as f32), "sample {i}");
        }
        assert_eq!(a.next(), None);
        assert_eq!(a.next(), None);
        assert!(a.feed().ended() && a.feed().ready() == 0);
    }

    /// It gets no further ahead than it's to, and on as that's played.
    #[test]
    fn it_stays_a_few_seconds_ahead() {
        let mut a = Ahead::new(Counting { i: 0, n: RATE * 60, stall: None });
        let feed = a.feed();
        let full = feed.frames(KEEP) - BATCH as u64;
        until("full", || feed.ready() >= full);
        std::thread::sleep(Duration::from_millis(30));
        assert!(feed.ready() <= feed.frames(KEEP));
        // Two seconds on, those are made up for.
        for _ in 0..RATE * 4 {
            a.next();
        }
        until("filled again", || feed.ready() >= full);
    }

    /// The device's thread is never made to wait: silence, and the song goes on from there.
    #[test]
    fn a_live_reader_never_waits() {
        let mut a = Ahead::new(Counting { i: 0, n: RATE, stall: Some((0, Duration::from_millis(200))) });
        a.feed().go_live();
        let from = Instant::now();
        assert_eq!(a.next(), Some(0.0));
        assert!(from.elapsed() < Duration::from_millis(100));
        until("decoded", || a.feed().ready() > 0);
        // (The first sample is a 0 too.)
        assert_eq!((a.next(), a.next()), (Some(0.0), Some(1.0)));
    }

    /// Off that thread it's waited for.
    #[test]
    fn a_reader_elsewhere_waits() {
        let mut a = Ahead::new(Counting { i: 0, n: RATE, stall: Some((0, Duration::from_millis(100))) });
        assert_eq!((a.next(), a.next()), (Some(0.0), Some(1.0)));
    }

    /// Left, the decoder and what it holds go, even with the song not all decoded.
    #[test]
    fn it_goes_when_left() {
        let a = Ahead::new(Counting { i: 0, n: RATE * 600, stall: None });
        let feed = Arc::downgrade(&a.feed());
        until("started", || a.feed().ready() > 0);
        drop(a);
        until("let go", || feed.upgrade().is_none());
    }

    /// A decoder that fails badly ends the song.
    #[test]
    fn a_decoder_that_panics_ends_the_song() {
        struct Broken(Counting);
        impl Iterator for Broken {
            type Item = f32;
            fn next(&mut self) -> Option<f32> {
                assert!(self.0.i < 100, "a broken file (this test's own)");
                self.0.next()
            }
        }
        impl Source for Broken {
            fn current_span_len(&self) -> Option<usize> {
                None
            }
            fn channels(&self) -> rodio::ChannelCount {
                self.0.channels()
            }
            fn sample_rate(&self) -> rodio::SampleRate {
                self.0.sample_rate()
            }
            fn total_duration(&self) -> Option<Duration> {
                None
            }
        }
        let mut a = Ahead::new(Broken(Counting { i: 0, n: RATE, stall: None }));
        until("ended", || a.feed().ended());
        assert_eq!(a.next(), None);
    }

    /// Low and enough, as the player asks: a song that's over is never short of more.
    #[test]
    fn it_says_when_its_low() {
        let mut a = Ahead::new(Counting { i: 0, n: RATE * 2, stall: None });
        let feed = a.feed();
        until("ended", || feed.ended());
        for _ in 0..RATE * 4 - 10 {
            a.next();
        }
        assert!(!feed.low() && feed.enough(1) && feed.enough(5));

        let a = Ahead::new(Counting { i: 0, n: RATE * 60, stall: Some((RATE * 2, Duration::from_secs(1))) });
        let feed = a.feed();
        until("two seconds", || feed.in_hand() >= Duration::from_millis(1950));
        assert!(!feed.low() && feed.enough(1) && !feed.enough(2));
        until("full", || feed.enough(2));
    }
}
