//! "Sign in with Google" and "Sign in to Spotify" on iOS: the service's own sign-in page
//! in a sheet over the app (a WKWebView), as `login.rs` does it in a window of its own
//! process elsewhere. The session cookies go to the app once the page lands on its site.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

use crate::ios::{self, Look};

#[derive(Clone, Copy)]
pub enum Site {
    Google,
    Spotify,
}

impl Site {
    fn start(self) -> &'static str {
        match self {
            Site::Google => "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F",
            Site::Spotify => "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
        }
    }

    fn home(self) -> &'static str {
        match self {
            Site::Google => "https://music.youtube.com/",
            Site::Spotify => "https://open.spotify.com/",
        }
    }

    fn host(self) -> &'static str {
        match self {
            Site::Google => "music.youtube.com",
            Site::Spotify => "open.spotify.com",
        }
    }
}

pub enum Outcome {
    /// Google: the `Cookie` header value for youtube.com. Spotify: the `sp_dc` cookie's value.
    Cookie(String),
    Cancelled,
    Failed(String),
}

/// Show the sign-in sheet; `done` is called exactly once.
pub fn spawn(site: Site, _profile_dir: PathBuf, done: impl FnOnce(Outcome) + Send + 'static) {
    std::thread::Builder::new().name("login".into()).spawn(move || done(run(site))).expect("spawn login thread");
}

fn run(site: Site) -> Outcome {
    let (tx, rx) = channel();
    ios::show_sheet(site.start(), tx);
    match rx.recv() {
        Ok(Ok(())) => log::info!("sign-in: the page is up"),
        Ok(Err(e)) => {
            log::warn!("sign-in: {e}");
            return Outcome::Failed(e);
        }
        Err(_) => return Outcome::Failed("the sheet didn't open".into()),
    }
    let outcome = loop {
        std::thread::sleep(Duration::from_millis(500));
        let (tx, rx) = channel();
        ios::look(site.home(), tx);
        match rx.recv() {
            Ok(Look::Waiting) => {}
            Ok(Look::Closed) | Err(_) => {
                log::info!("sign-in: closed");
                break Outcome::Cancelled;
            }
            Ok(Look::Cookies(all)) => {
                // Landing there while signed out has none of these yet.
                if let Some(c) = session(site, all) {
                    log::info!("sign-in: signed in");
                    break Outcome::Cookie(c);
                }
            }
        }
    };
    ios::close_sheet();
    outcome
}

fn session(site: Site, all: Vec<ios::Cookie>) -> Option<String> {
    let mine: Vec<_> = all.into_iter().filter(|c| domain_matches(site.host(), &c.domain)).collect();
    match site {
        Site::Spotify => mine.into_iter().find(|c| c.name == "sp_dc").map(|c| c.value),
        Site::Google => mine
            .iter()
            .any(|c| c.name == "SAPISID")
            .then(|| mine.iter().map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; ")),
    }
}

/// Whether a cookie for `domain` goes to `host`.
fn domain_matches(host: &str, domain: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

/// The sheet keeps nothing; the folder is one the app may have made.
pub fn forget(profile_dir: &std::path::Path) {
    let _ = std::fs::remove_dir_all(profile_dir);
}
