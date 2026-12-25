//! What a phone's Home opens with: the way back to what's played most, two by two.

use super::super::pages::{Rows, same_home_section};
use super::super::{App, lists};
use crate::model::{Card, ShelfKind, Target};

/// How many there are at most.
const MOST: usize = 8;
/// How many of them are pinned playlists.
const PINNED: usize = 3;

/// What's there: the liked songs, the playlists pinned, what's listened to again, and as long as
/// there's room the rest of the library.
pub(in crate::ui) fn shortcuts(app: &App, rows: &Rows) -> Vec<Card> {
    let mut cards: Vec<Card> = Vec::new();
    if app.logged_in {
        cards.push(liked());
    }
    let playlists = app.library.as_ref().map(|l| &l.playlists).or(app.sidebar_cache.as_ref());
    if let Some(playlists) = playlists {
        let pinned = app.pinned.iter().filter_map(|id| playlists.iter().find(|c| matches!(&c.target, Target::Playlist(p) if p == id)));
        cards.extend(pinned.filter(|c| c.target != liked().target).take(PINNED).cloned());
    }
    let again = app.home.iter().flat_map(|h| &h.shelves).filter(|s| s.speed_dial || same_home_section(&s.title, "Listen again"));
    for s in again {
        let ShelfKind::Cards(more) = &s.kind else { continue };
        for c in more {
            let hidden = matches!(&c.target, Target::Song(t) if !rows.shows(t));
            if !hidden && !cards.iter().any(|have| have.target == c.target) {
                cards.push(c.clone());
            }
        }
    }
    if let Some(playlists) = playlists {
        let albums = app.library.iter().flat_map(|l| &l.albums);
        for c in playlists.iter().chain(albums) {
            if cards.len() < MOST && !cards.iter().any(|have| have.target == c.target) {
                cards.push(c.clone());
            }
        }
    }
    cards.truncate(MOST);
    // Two by two, or not at all.
    cards.truncate(cards.len() / 2 * 2);
    if cards.len() < 4 { Vec::new() } else { cards }
}

/// Liked Music, as a card.
pub fn liked() -> Card {
    Card {
        title: crate::tr!("nav-liked-songs").to_owned(),
        subtitle: crate::tr!("nav-playlist-one").to_owned(),
        thumbs: Vec::new(),
        target: Target::Playlist(lists::LIKED_MUSIC.to_owned()),
        round: false,
        links: Vec::new(),
        album: None,
    }
}
