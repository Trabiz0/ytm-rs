//! What the app needs from iOS itself: the audio session, links, the clipboard, the
//! sign-in sheet, and stand-ins for the file dialogs of the `rfd` crate, which has no iOS.
//! An iOS app can't start other programs, so nothing here (or built on it) does.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send};
use objc2_avf_audio::{
    AVAudioSession, AVAudioSessionCategoryPlayback, AVAudioSessionInterruptionNotification, AVAudioSessionInterruptionOptionKey,
    AVAudioSessionInterruptionOptions, AVAudioSessionInterruptionType, AVAudioSessionInterruptionTypeKey, AVAudioSessionRouteChangeNotification,
    AVAudioSessionRouteChangeReason, AVAudioSessionRouteChangeReasonKey,
};
use objc2_foundation::{NSArray, NSDictionary, NSHTTPCookie, NSNotification, NSNotificationCenter, NSNumber, NSObject, NSString, NSURL, NSURLRequest};
use objc2_ui_kit::{
    UIApplication, UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIModalPresentationStyle, UIPasteboard, UIResponder, UISelectionFeedbackGenerator, UIView,
    UIViewController,
};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

extern_class!(
    /// WebKit's web view: objc2-web-kit only has the macOS one, which is another view's child.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    struct WebView;
);

define_class!(
    /// Keeps the sign-in sheet's links in the sheet. Without it iOS hands the way back to
    /// music.youtube.com to the YouTube Music app where that's installed, and the sheet
    /// never gets there.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AeriSheetDelegate"]
    struct SheetDelegate;

    impl SheetDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _web: &NSObject, _action: &NSObject, answer: &block2::DynBlock<dyn Fn(isize)>) {
            // WKNavigationActionPolicyAllow (1), plus 2: WebKit's "allow, without trying an
            // app link", which it has no public name for.
            answer.call((1 + 2,));
        }
    }
);

/// Safari's on an iPhone: Google turns away browsers it takes for an app's own web view.
const SAFARI_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1";

/// Music, not a sound effect: it plays with the ring switch on silent, with the screen
/// locked and in the background (with `UIBackgroundModes` in Info.plist). Each time the
/// audio engine opens its output, on its thread: iOS can take its time over it, and the
/// main thread isn't to stand still meanwhile.
pub fn activate_audio() {
    // SAFETY: plain calls on the shared session; the category is a constant of the framework.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        let Some(playback) = AVAudioSessionCategoryPlayback else { return };
        if *session.category() != *playback
            && let Err(e) = session.setCategory_error(playback)
        {
            log::warn!("audio session: couldn't set the category: {e}");
        }
        if let Err(e) = session.setActive_error(true) {
            log::warn!("audio session: couldn't activate: {e}");
        }
    }
}

/// This thread's work is waited for by whoever listens: ahead of what's done in the background.
pub fn soon() {
    // SAFETY: only sets the calling thread's own priority.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INITIATED, 0) };
}

/// The number a notification has under `key`.
fn number(n: &NSNotification, key: Option<&NSString>) -> Option<usize> {
    Some(n.userInfo()?.objectForKey(key?)?.downcast::<NSNumber>().ok()?.unsignedIntegerValue())
}

/// Pauses for a call, an alarm or Siri, and plays on after it if iOS says to; pauses when
/// the headphones go, rather than carry on out loud. For as long as the app runs.
pub fn watch_audio(audio: crate::audio::AudioHandle) {
    use crate::audio::AudioCmd;
    use std::sync::atomic::{AtomicBool, Ordering};
    let center = NSNotificationCenter::defaultCenter();
    let was_playing = AtomicBool::new(false);
    let a = audio.clone();
    let interrupted = RcBlock::new(move |n: std::ptr::NonNull<NSNotification>| {
        // SAFETY: the centre passes a live notification; the keys are the framework's constants.
        let (n, kind, options) = unsafe { (n.as_ref(), AVAudioSessionInterruptionTypeKey, AVAudioSessionInterruptionOptionKey) };
        if number(n, kind) == Some(AVAudioSessionInterruptionType::Began.0) {
            was_playing.store(a.status.playing.load(Ordering::Relaxed), Ordering::Relaxed);
            log::info!("audio: interrupted");
            a.send(AudioCmd::Pause);
            // It stays stopped, and iOS doesn't always say when that's over (never after the
            // app was suspended).
            a.send(AudioCmd::OutputStopped);
            return;
        }
        let resume = AVAudioSessionInterruptionOptions(number(n, options).unwrap_or(0)).contains(AVAudioSessionInterruptionOptions::ShouldResume);
        log::info!("audio: interruption over, to resume: {resume}");
        if was_playing.swap(false, Ordering::Relaxed) && resume {
            a.send(AudioCmd::Resume);
        }
    });
    let rerouted = RcBlock::new(move |n: std::ptr::NonNull<NSNotification>| {
        // SAFETY: as above.
        let (n, key) = unsafe { (n.as_ref(), AVAudioSessionRouteChangeReasonKey) };
        if number(n, key) == Some(AVAudioSessionRouteChangeReason::OldDeviceUnavailable.0) && audio.status.playing.load(Ordering::Relaxed) {
            log::info!("audio: headphones gone, pausing");
            audio.send(AudioCmd::Pause);
        }
    });
    // SAFETY: the names are the framework's constants, and the blocks only touch what's `Send`.
    for (name, block) in unsafe { [(AVAudioSessionInterruptionNotification, &interrupted), (AVAudioSessionRouteChangeNotification, &rerouted)] } {
        let Some(name) = name else { continue };
        std::mem::forget(unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, block) });
    }
}

/// Holding a finger on the text box being typed in pastes there: the box has none of the
/// menus of iOS's own. Before the frame that's to get it.
pub fn hold_to_paste(ctx: &egui::Context, raw: &mut egui::RawInput) {
    use std::time::{Duration, Instant};
    const HOLD: Duration = Duration::from_millis(600);
    static PRESS: std::sync::Mutex<Option<(egui::Pos2, Instant)>> = std::sync::Mutex::new(None);
    let mut press = PRESS.lock().unwrap();
    for e in &raw.events {
        match e {
            egui::Event::PointerButton { pos, pressed: true, .. } => {
                *press = Some((*pos, Instant::now()));
                ctx.request_repaint_after(HOLD + Duration::from_millis(20));
            }
            egui::Event::PointerButton { pressed: false, .. } | egui::Event::PointerGone => *press = None,
            egui::Event::PointerMoved(p) if press.is_some_and(|(at, _)| at.distance(*p) > 12.0) => *press = None,
            _ => {}
        }
    }
    let Some((pos, _)) = press.filter(|(_, since)| since.elapsed() >= HOLD) else { return };
    *press = None;
    let typing_there = ctx.egui_wants_keyboard_input() && ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|r| r.rect.contains(pos));
    if typing_there && let Some(text) = unsafe { UIPasteboard::generalPasteboard().string() } {
        raw.events.push(egui::Event::Paste(text.to_string()));
    }
}

fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || f(MainThreadMarker::new().expect("the main queue is on the main thread")));
}

/// A tap felt in the hand (`phone::tap`), as strong as iOS's own for the same thing. Not with
/// System Haptics off in Settings, which iOS sees to itself.
pub fn tap(tap: crate::ui::phone::Tap) {
    use crate::ui::phone::Tap;
    let Some(mtm) = MainThreadMarker::new() else { return };
    thread_local! {
        static BUMP: RefCell<Option<Retained<UIImpactFeedbackGenerator>>> = const { RefCell::new(None) };
        static STEP: RefCell<Option<Retained<UISelectionFeedbackGenerator>>> = const { RefCell::new(None) };
    }
    // Kept, and told to be ready for the next: a new one takes a moment to wake up.
    match tap {
        Tap::Bump => BUMP.with_borrow_mut(|g| {
            // The way that isn't deprecated needs iOS 17.5.
            #[allow(deprecated)]
            let g = g.get_or_insert_with(|| UIImpactFeedbackGenerator::initWithStyle(UIImpactFeedbackGenerator::alloc(mtm), UIImpactFeedbackStyle::Medium));
            g.impactOccurred();
            g.prepare();
        }),
        Tap::Step => STEP.with_borrow_mut(|g| {
            let g = g.get_or_insert_with(|| UISelectionFeedbackGenerator::new(mtm));
            g.selectionChanged();
            g.prepare();
        }),
    }
}

/// How far in from each edge the status bar, the notch and the home indicator reach, in iOS
/// points. egui-winit has its own, but asks before the window is up, and forgets the zoom.
pub fn safe_area() -> egui::epaint::MarginF32 {
    let Some(mtm) = MainThreadMarker::new() else { return Default::default() };
    #[allow(deprecated)]
    let windows = UIApplication::sharedApplication(mtm).windows();
    let Some(window) = windows.firstObject() else { return Default::default() };
    let i = window.safeAreaInsets();
    egui::epaint::MarginF32 { left: i.left as f32, right: i.right as f32, top: i.top as f32, bottom: i.bottom as f32 }
}

/// The folder the Files app shows as the app's own.
pub fn documents() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Documents")
}

/// Opens a link in its app or the browser, or a folder of ours in Files.
pub fn open(target: &str) {
    let target = if target.starts_with('/') {
        match url::Url::from_file_path(target) {
            Ok(u) => u.as_str().replacen("file://", "shareddocuments://", 1),
            Err(()) => return,
        }
    } else {
        target.to_owned()
    };
    on_main(move |mtm| {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(&target)) else { return };
        // SAFETY: no options, so nothing in them can be of a wrong type.
        unsafe { UIApplication::sharedApplication(mtm).openURL_options_completionHandler(&url, &NSDictionary::new(), None) };
    });
}

pub fn copy(text: String) {
    // SAFETY: plain calls, with a string made here.
    on_main(move |_| unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(&text))) });
}

pub struct Cookie {
    pub domain: String,
    pub name: String,
    pub value: String,
}

pub enum Look {
    /// Not on `home` yet.
    Waiting,
    /// The listener swiped the sheet away.
    Closed,
    /// On `home`: every cookie the sheet has.
    Cookies(Vec<Cookie>),
}

thread_local! {
    /// The sign-in sheet that's up. Only the main thread's copy is ever used.
    static SHEET: RefCell<Option<(Retained<UIViewController>, Retained<WebView>, Retained<SheetDelegate>)>> = const { RefCell::new(None) };
}

/// Puts up a sheet with `url` in it; `tx` hears whether it could.
pub fn show_sheet(url: &'static str, tx: Sender<Result<(), String>>) {
    on_main(move |mtm| {
        let _ = tx.send(present(url, mtm));
    });
}

fn present(url: &str, mtm: MainThreadMarker) -> Result<(), String> {
    #[allow(deprecated)] // One window, always.
    let root = UIApplication::sharedApplication(mtm).keyWindow().and_then(|w| w.rootViewController()).ok_or("the app has no window")?;
    let url = NSURL::URLWithString(&NSString::from_str(url)).ok_or("bad address")?;
    // SAFETY: main thread, as `mtm` proves; every object is one made here.
    let (sheet, web, delegate) = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        // Kept in memory only: each sign-in starts fresh, and nothing stays behind.
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        let frame = root.view().map(|v| v.bounds()).unwrap_or_default();
        let web: Retained<WebView> = msg_send![WebView::alloc(mtm), initWithFrame: frame, configuration: &*config];
        let _: () = msg_send![&web, setCustomUserAgent: &*NSString::from_str(SAFARI_UA)];
        // The view doesn't keep it alive: `SHEET` does.
        let delegate: Retained<SheetDelegate> = msg_send![SheetDelegate::alloc(mtm), init];
        let _: () = msg_send![&web, setNavigationDelegate: &*delegate];
        let _: Option<Retained<NSObject>> = msg_send![&web, loadRequest: &*NSURLRequest::requestWithURL(&url)];
        let sheet = UIViewController::new(mtm);
        sheet.setView(Some(&web));
        (sheet, web, delegate)
    };
    sheet.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
    if let Some(p) = sheet.sheetPresentationController() {
        // The handle that says it can be swiped away: there's no other way to cancel.
        p.setPrefersGrabberVisible(true);
    }
    root.presentViewController_animated_completion(&sheet, true, None);
    SHEET.set(Some((sheet, web, delegate)));
    Ok(())
}

/// Where the sheet has got to.
pub fn look(home: &'static str, tx: Sender<Look>) {
    on_main(move |_| {
        SHEET.with_borrow(|s| {
            let Some((_, web, _)) = s.as_ref().filter(|(sheet, _, _)| sheet.presentingViewController().is_some()) else {
                let _ = tx.send(Look::Closed);
                return;
            };
            // SAFETY: main thread; the block copies what it's given and keeps nothing.
            unsafe {
                let at: Option<Retained<NSURL>> = msg_send![web, URL];
                if !at.and_then(|u| u.absoluteString()).is_some_and(|u| u.to_string().starts_with(home)) {
                    let _ = tx.send(Look::Waiting);
                    return;
                }
                let got = RcBlock::new(move |cookies: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
                    let all = cookies.as_ref().iter();
                    let all = all.map(|c| Cookie { domain: c.domain().to_string(), name: c.name().to_string(), value: c.value().to_string() });
                    let _ = tx.send(Look::Cookies(all.collect()));
                });
                let config: Retained<WKWebViewConfiguration> = msg_send![web, configuration];
                config.websiteDataStore().httpCookieStore().getAllCookies(&got);
            }
        });
    });
}

pub fn close_sheet() {
    on_main(|_| {
        if let Some((sheet, _, _)) = SHEET.take() {
            sheet.dismissViewControllerAnimated_completion(true, None);
        }
    });
}

/// `rfd`'s file dialogs, as far as they go here: saving puts the file in the app's folder
/// in Files. Picking one isn't there yet, and answers as a dialog that was closed.
#[derive(Default)]
pub struct FileDialog {
    name: String,
}

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_title(self, _: impl Into<String>) -> Self {
        self
    }

    pub fn add_filter(self, _: impl Into<String>, _: &[impl ToString]) -> Self {
        self
    }

    pub fn set_directory(self, _: impl AsRef<std::path::Path>) -> Self {
        self
    }

    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn save_file(self) -> Option<PathBuf> {
        let dir = documents();
        let _ = std::fs::create_dir_all(&dir);
        Some(dir.join(self.name))
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        log::info!("no file picker on iOS yet");
        None
    }

    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        self.pick_file().map(|f| vec![f])
    }

    pub fn pick_folder(self) -> Option<PathBuf> {
        self.pick_file()
    }
}

