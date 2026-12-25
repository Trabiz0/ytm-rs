//! The tabs along the bottom of a phone's screen: Home, Search and Library, each with the pages
//! opened from it, and Create.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use super::super::widgets::{galley, named};
use super::super::{App, LibTab, Page, vector};
use crate::theme;

/// How tall the tabs are, above the home indicator.
pub const HEIGHT: f32 = 50.0;

/// One of the places a phone's app is made of.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Home,
    Search,
    Library,
}

impl Tab {
    #[cfg(test)]
    const ALL: [Self; 3] = [Self::Home, Self::Search, Self::Library];

    /// The page it starts from.
    pub fn first(self) -> Page {
        match self {
            Self::Home => Page::Home,
            Self::Search => Page::Explore,
            Self::Library => Page::Library(LibTab::Playlists),
        }
    }

    /// The tab a page is always in, wherever it's opened from. The rest open in the tab that's
    /// there.
    pub fn of(page: &Page) -> Option<Self> {
        match page {
            Page::Home => Some(Self::Home),
            Page::Explore | Page::Search(_) => Some(Self::Search),
            Page::Library(_) => Some(Self::Library),
            _ => None,
        }
    }
}

/// How a page came, for the way it slides in.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Way {
    /// Another tab: it's just there.
    #[default]
    Tab,
    Forward,
    Back,
}

/// A tab's pages while another is there.
pub struct Kept {
    page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
}

#[derive(Default)]
pub struct Tabs {
    pub at: Tab,
    kept: [Option<Kept>; 3],
    /// The tab a page of this one was opened from, for back to go to.
    from: Option<Tab>,
    pub way: Way,
    /// The page that's there goes to its top.
    pub to_top: bool,
}

impl App {
    /// In a phone's own layout, `page` opens in the tab it's in. True once it's there.
    pub(in crate::ui) fn go_in_tab(&mut self, page: &Page) -> bool {
        if !self.phone.on {
            return false;
        }
        self.phone.typing = false;
        self.phone.tabs.way = Way::Forward;
        let Some(tab) = Tab::of(page) else { return false };
        let at = self.phone.tabs.at;
        if tab != at {
            self.show_tab(tab);
            self.phone.tabs.from = Some(at);
        } else if self.page == *page {
            return false;
        }
        if self.page != *page {
            // Another search takes the last one's place.
            self.back = if matches!(page, Page::Search(_)) { vec![Page::Explore] } else { Vec::new() };
            self.forward.clear();
            self.page = page.clone();
        }
        self.page_loaded();
        true
    }

    /// To another tab, as it was left. Its page is still to be loaded.
    fn show_tab(&mut self, tab: Tab) {
        let tabs = &mut self.phone.tabs;
        let at = std::mem::replace(&mut tabs.at, tab);
        let there = tabs.kept[tab as usize].take().unwrap_or(Kept { page: tab.first(), back: Vec::new(), forward: Vec::new() });
        tabs.from = None;
        tabs.way = Way::Tab;
        let page = std::mem::replace(&mut self.page, there.page);
        let back = std::mem::replace(&mut self.back, there.back);
        let forward = std::mem::replace(&mut self.forward, there.forward);
        self.phone.tabs.kept[at as usize] = Some(Kept { page, back, forward });
        self.search_all = None;
    }

    /// A tap on a tab: there, or in the one that's there already back to its first page, then
    /// to the top of that.
    pub(in crate::ui) fn tap_tab(&mut self, tab: Tab) {
        self.np_open = false;
        self.queue_open = false;
        self.phone.drawer.open = false;
        let settings = std::mem::take(&mut self.settings_open);
        let typing = std::mem::take(&mut self.phone.typing);
        if tab != self.phone.tabs.at {
            self.show_tab(tab);
            self.page_loaded();
            return;
        }
        self.phone.tabs.from = None;
        if settings || typing {
            return;
        }
        if self.page != tab.first() || !self.back.is_empty() {
            self.back.clear();
            self.forward.clear();
            self.search_all = None;
            self.phone.tabs.way = Way::Back;
            self.page = tab.first();
            self.page_loaded();
        } else if self.page_scrolled > 1.0 {
            self.phone.tabs.to_top = true;
        } else if tab == Tab::Search {
            self.phone.typing = true;
            self.search_refocus = true;
        }
    }

    /// Whether back leads anywhere, in a phone's own layout.
    pub(in crate::ui) fn can_go_back(&self) -> bool {
        self.phone.typing || self.settings_open || !self.back.is_empty() || self.search_all_shown().is_some() || self.phone.tabs.from.is_some() || (self.phone.tabs.at == Tab::Library && self.page != Tab::Library.first())
    }

    /// Settings, or another of its pages, comes in as the pages do in a phone's own layout.
    pub(in crate::ui) fn settings_moved(&mut self, way: Way) {
        if self.phone.on {
            self.phone.tabs.way = way;
            self.page_changed = -1.0;
        }
    }

    /// Back, in Settings: from what's searched for and from a category to the list of them, and
    /// from there out of it.
    pub(in crate::ui) fn settings_back(&mut self) {
        let list = self.phone.on && (!self.settings_query.is_empty() || std::mem::take(&mut self.settings_page));
        self.settings_query.clear();
        if !list {
            self.settings_open = false;
        }
        self.settings_moved(Way::Back);
    }

    /// Back, from a tab's first page. True when that led somewhere.
    pub(in crate::ui) fn back_from_first(&mut self) -> bool {
        if !self.phone.on {
            return false;
        }
        if let Some(tab) = self.phone.tabs.from.take() {
            self.show_tab(tab);
            self.phone.tabs.way = Way::Back;
            self.page_loaded();
            return true;
        }
        let first = self.phone.tabs.at.first();
        if self.phone.tabs.at == Tab::Library && self.page != first {
            self.page = first;
            self.phone.tabs.way = Way::Back;
            self.page_loaded();
            return true;
        }
        false
    }

    /// The layout begins (at the start, or the phone was turned): the page that's there is in
    /// its tab.
    pub(in crate::ui) fn tabs_begin(&mut self) {
        let tab = Tab::of(&self.page).or_else(|| self.back.iter().find_map(Tab::of)).unwrap_or_default();
        if self.phone.tabs.at != tab {
            self.phone.tabs = Tabs { at: tab, ..Tabs::default() };
        }
        if tab != Tab::Library && self.page != tab.first() && self.back.is_empty() {
            self.back.push(tab.first());
        }
    }
}

const HOUSE: &str = "M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
const DOOR: &str = "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8";
/// The house with its doorway left out.
const HOUSE_FULL: &str = "M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM9.4 22h5.2v-7.2a.8.8 0 0 0-.8-.8h-3.6a.8.8 0 0 0-.8.8z";
pub const GLASS: &str = "M19 11a8 8 0 1 1-16 0a8 8 0 1 1 16 0M21 21l-4.3-4.3";
pub const BOOKS: &str = "M16 6l4 14M12 6v14M8 8v12M4 4v16";
pub const PLUS: &str = "M5 12h14M12 5v14";

/// A tab's icon: filled, or in thicker lines, while it's the one there.
fn icon(ui: &Ui, tab: Option<Tab>, at: Pos2, px: f32, on: bool, color: egui::Color32) {
    match tab {
        Some(Tab::Home) if on => {
            vector::path(ui, HOUSE_FULL, 0.0, at, px, color);
            vector::path(ui, HOUSE, 1.6, at, px, color);
        }
        Some(Tab::Home) => {
            vector::path(ui, HOUSE, 1.8, at, px, color);
            vector::path(ui, DOOR, 1.8, at, px, color);
        }
        Some(Tab::Search) => vector::path(ui, GLASS, if on { 3.0 } else { 1.8 }, at, px, color),
        Some(Tab::Library) => vector::path(ui, BOOKS, if on { 3.0 } else { 1.8 }, at, px, color),
        None => vector::path(ui, PLUS, 1.8, at, px, color),
    }
}

/// The tabs along `bar`'s top: true when Create was tapped, and otherwise which was.
pub fn show(app: &App, ui: &Ui, bar: Rect) -> Option<Option<Tab>> {
    let mut tapped = None;
    let slots = [Some(Tab::Home), Some(Tab::Search), Some(Tab::Library), None];
    let w = bar.width() / slots.len() as f32;
    for (i, tab) in slots.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(bar.left() + i as f32 * w, bar.top()), vec2(w, bar.height()));
        let label = match tab {
            Some(Tab::Home) => crate::tr!("settings-home"),
            Some(Tab::Search) => crate::tr!("settings-search"),
            Some(Tab::Library) => crate::tr!("nav-library"),
            None => crate::tr!("nav-create"),
        };
        let resp = named(ui.interact(r, ui.scope_id().with(("tab", i)), Sense::click()), label);
        let on = tab == Some(app.phone.tabs.at) || tab.is_none() && app.phone.create_open;
        let lit = theme::anim_bool(ui.ctx(), ("phone-tab", i), on, 0.15);
        let color = theme::lerp_color(theme::text_dim(), theme::text(), lit);
        // Pressed, it gives a little.
        let px = if resp.is_pointer_button_down_on() { 22.5 } else { 25.0 };
        icon(ui, tab, pos2(r.center().x, bar.top() + 19.0), px, on, color);
        let g = galley(ui, label, if on { theme::semibold(11.0) } else { theme::regular(11.0) }, color, w - 6.0);
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, bar.top() + 34.0), g, color);
        if resp.clicked() {
            tapped = Some(tab);
        }
    }
    tapped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each tab's first page is one of its own.
    #[test]
    fn a_tab_starts_in_itself() {
        for tab in Tab::ALL {
            assert_eq!(Tab::of(&tab.first()), Some(tab));
        }
        assert_eq!(Tab::of(&Page::Library(LibTab::History)), Some(Tab::Library));
        assert_eq!(Tab::of(&Page::Search("a".into())), Some(Tab::Search));
        assert_eq!(Tab::of(&Page::Album("a".into())), None);
    }
}
