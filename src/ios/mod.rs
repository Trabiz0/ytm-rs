//! What the app needs from iOS itself: the audio session, links, the clipboard, the
//! sign-in sheet, and stand-ins for the file dialogs of the `rfd` crate, which has no iOS.
//! An iOS app can't start other programs, so nothing here (or built on it) does.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, extern_class, msg_send};
use objc2_avf_audio::{AVAudioSession, AVAudioSessionCategoryPlayback};
use objc2_foundation::{NSArray, NSDictionary, NSHTTPCookie, NSObject, NSString, NSURL, NSURLRequest};
use objc2_ui_kit::{UIApplication, UIModalPresentationStyle, UIPasteboard, UIResponder, UIView, UIViewController};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

extern_class!(
    /// WebKit's web view: objc2-web-kit only has the macOS one, which is another view's child.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    struct WebView;
);

/// Safari's on an iPhone: Google turns away browsers it takes for an app's own web view.
const SAFARI_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1";

/// Music, not a sound effect: it plays with the ring switch on silent, with the screen
/// locked and in the background (with `UIBackgroundModes` in Info.plist). Before the
/// audio engine opens its output.
pub fn init_audio() {
    // SAFETY: plain calls on the shared session; the category is a constant of the framework.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        let Some(playback) = AVAudioSessionCategoryPlayback else { return };
        if let Err(e) = session.setCategory_error(playback) {
            log::warn!("audio session: couldn't set the category: {e}");
        }
        if let Err(e) = session.setActive_error(true) {
            log::warn!("audio session: couldn't activate: {e}");
        }
    }
}

fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || f(MainThreadMarker::new().expect("the main queue is on the main thread")));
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
    static SHEET: RefCell<Option<(Retained<UIViewController>, Retained<WebView>)>> = const { RefCell::new(None) };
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
    let (sheet, web) = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        // Kept in memory only: each sign-in starts fresh, and nothing stays behind.
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        let frame = root.view().map(|v| v.bounds()).unwrap_or_default();
        let web: Retained<WebView> = msg_send![WebView::alloc(mtm), initWithFrame: frame, configuration: &*config];
        let _: () = msg_send![&web, setCustomUserAgent: &*NSString::from_str(SAFARI_UA)];
        let _: Option<Retained<NSObject>> = msg_send![&web, loadRequest: &*NSURLRequest::requestWithURL(&url)];
        let sheet = UIViewController::new(mtm);
        sheet.setView(Some(&web));
        (sheet, web)
    };
    sheet.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
    if let Some(p) = sheet.sheetPresentationController() {
        // The handle that says it can be swiped away: there's no other way to cancel.
        p.setPrefersGrabberVisible(true);
    }
    root.presentViewController_animated_completion(&sheet, true, None);
    SHEET.set(Some((sheet, web)));
    Ok(())
}

/// Where the sheet has got to.
pub fn look(home: &'static str, tx: Sender<Look>) {
    on_main(move |_| {
        SHEET.with_borrow(|s| {
            let Some((_, web)) = s.as_ref().filter(|(sheet, _)| sheet.presentingViewController().is_some()) else {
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
        if let Some((sheet, _)) = SHEET.take() {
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

