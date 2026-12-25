//! What to do with the songs picked on a page, over a phone's tabs, in the card's place.

use egui::{Align2, Context, Id, Order, Rect, Sense, Vec2, pos2, vec2};

use super::super::widgets::{self, icon_at, named};
use super::{card, menu, tabs};
use crate::theme::{self, icon};

const LINE: f32 = 46.0;
const BUTTONS: f32 = 82.0;

pub struct Picks {
    pub count: usize,
    /// All there are, and all of them liked.
    pub all: bool,
    pub liked: bool,
    /// They're in a playlist that's one's own.
    pub own: bool,
    /// They're the ones downloaded.
    pub downloads: bool,
}

/// What was tapped.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Did {
    All,
    Done,
    Playlist,
    Remove,
    Like,
    Queue,
    Download,
}

impl Picks {
    /// The buttons there are for these songs.
    fn buttons(&self) -> Vec<(Did, &'static str, char)> {
        let mut all = vec![
            (Did::Playlist, crate::tr!("ui-add-playlist"), icon::LIST_PLUS),
            (Did::Queue, crate::tr!("ui-add-queue"), icon::LIST_MUSIC),
            (Did::Like, if self.liked { crate::tr!("ui-unlike") } else { crate::tr!("ui-like") }, icon::HEART),
        ];
        if !self.downloads {
            all.push((Did::Download, crate::tr!("settings-download"), icon::DOWNLOAD));
        }
        if self.own {
            all.push((Did::Remove, crate::tr!("ui-remove"), icon::LIST_MINUS));
        }
        all
    }

    /// Over the tabs: how many there are, and once there are some, what to do with them. `foot`
    /// is how much of the screen the tabs and the card take, which it covers.
    pub fn show(&self, ctx: &Context, foot: f32) -> Option<Did> {
        let (view, screen) = (ctx.viewport_rect(), ctx.content_rect());
        let open = theme::anim_bool(ctx, "phone-picks", self.count > 0, 0.2);
        let tall = (LINE + BUTTONS * open).max(foot - tabs::HEIGHT);
        let bottom = screen.bottom() - tabs::HEIGHT - card::OVER;
        let r = Rect::from_min_max(pos2(view.left() + card::APART, bottom - tall), pos2(view.right() - card::APART, bottom));
        let mut did = None;
        egui::Area::new(Id::unique("selection-bar")).order(Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            ui.allocate_rect(r, Sense::click_and_drag());
            let shadow = egui::epaint::Shadow { offset: [0, 6], blur: 22, spread: 0, color: theme::shade(0.45) };
            ui.painter().add(shadow.as_shape(r, 12.0));
            ui.painter().rect_filled(r, 12.0, theme::menu_fill_solid());
            let y = r.top() + LINE / 2.0;
            let text = if self.count == 0 { crate::tr!("ui-select-songs").to_owned() } else { crate::tr!("ui-selected-count", count = self.count) };
            let x = Rect::from_center_size(pos2(r.right() - 24.0, y), Vec2::splat(44.0));
            let done = named(ui.interact(x, ui.scope_id().with("done"), Sense::click()), crate::tr!("ui-done-selecting"));
            icon_at(ui, x.center(), icon::X, 20.0, if done.is_pointer_button_down_on() { theme::text() } else { theme::text_dim() });
            let label = if self.all { crate::tr!("ui-select-none") } else { crate::tr!("ui-select-all") };
            let g = widgets::galley(ui, label, theme::semibold(14.0), theme::text(), 160.0);
            let at = Align2::RIGHT_CENTER.anchor_size(pos2(x.left() - 2.0, y), g.size());
            let every = named(ui.interact(at.expand2(vec2(8.0, 12.0)), ui.scope_id().with("all"), Sense::click()), label);
            let ink = if every.is_pointer_button_down_on() { theme::text_dim() } else { theme::text() };
            widgets::text_at_elided(ui, pos2(r.left() + 16.0, y - 10.0), &text, theme::semibold(15.0), theme::text(), at.left() - r.left() - 30.0);
            ui.painter().galley_with_override_text_color(at.min, g, ink);
            if done.clicked() {
                did = Some(Did::Done);
            } else if every.clicked() {
                did = Some(Did::All);
            }
            if open < 0.05 {
                return;
            }
            ui.multiply_opacity(open);
            let all = self.buttons();
            let w = (r.width() - 12.0) / all.len() as f32;
            for (i, (what, name, glyph)) in all.into_iter().enumerate() {
                let slot = Rect::from_min_size(pos2(r.left() + 6.0 + i as f32 * w, r.top() + LINE - 2.0), vec2(w, BUTTONS));
                let (resp, c) = menu::action(ui, slot, name);
                if what == Did::Like && self.liked {
                    widgets::heart(ui, c, 21.0, 1.0, theme::text(), theme::text());
                } else {
                    icon_at(ui, c, glyph, 21.0, theme::text());
                }
                if resp.clicked() && self.count > 0 {
                    did = Some(what);
                }
            }
        });
        did
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only one's own playlist has songs to take out of it, and what's downloaded isn't again.
    #[test]
    fn it_offers_what_can_be_done() {
        let what = |own, downloads| Picks { count: 1, all: false, liked: false, own, downloads }.buttons().into_iter().map(|(d, ..)| d).collect::<Vec<_>>();
        assert_eq!(what(false, false), [Did::Playlist, Did::Queue, Did::Like, Did::Download]);
        assert_eq!(what(true, false).last(), Some(&Did::Remove));
        assert!(!what(false, true).contains(&Did::Download));
    }
}
