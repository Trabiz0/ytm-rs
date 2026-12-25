//! What Create opens: a new playlist, music to listen to together, and music to bring in.

use egui::{Context, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::super::widgets::{self, icon_at, named};
use super::super::{Action, App, Page, recognize, vector};
use super::{SIDE, tabs};
use crate::theme::{self, icon};

pub fn show(app: &mut App, ctx: &Context) {
    let mut sheet = std::mem::take(&mut app.phone.create);
    let mut open = app.phone.create_open;
    sheet.show(ctx, "create", &mut open, |ui| contents(app, ui));
    app.phone.create = sheet;
    app.phone.create_open &= open;
}

/// One thing to make: its icon in a circle, what it is and what that means.
fn row(ui: &mut Ui, glyph: Option<char>, title: &str, about: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::click());
    let resp = named(resp, title);
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, theme::glass(0.07));
    }
    let c = pos2(r.left() + SIDE + 23.0, r.center().y);
    ui.painter().circle_filled(c, 23.0, theme::glass(0.12));
    match glyph {
        Some(g) => icon_at(ui, c, g, 21.0, theme::text()),
        None => vector::path(ui, tabs::PLUS, 2.0, c, 24.0, theme::text()),
    }
    let at = Rect::from_min_max(pos2(c.x + 37.0, r.top()), pos2(r.right() - SIDE, r.bottom()));
    widgets::text_at_elided(ui, pos2(at.left(), at.center().y - 20.0), title, theme::semibold(16.0), theme::text(), at.width());
    widgets::text_at_elided(ui, pos2(at.left(), at.center().y + 2.0), about, theme::regular(13.0), theme::text_dim(), at.width());
    resp.clicked()
}

fn contents(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut done = false;
    if row(ui, None, crate::tr!("nav-playlist-one"), crate::tr!("nav-create-playlist-about")) {
        app.actions.push(Action::NewPlaylist(Vec::new()));
        done = true;
    }
    if row(ui, Some(icon::USERS), crate::tr!("nav-listen-together"), crate::tr!("nav-create-jam-about")) {
        app.actions.push(Action::Go(Page::Jam));
        done = true;
    }
    if row(ui, Some(icon::DOWNLOAD), crate::tr!("transfer-title"), crate::tr!("nav-create-import-about")) {
        app.actions.push(Action::Go(Page::Transfer));
        done = true;
    }
    if app.logged_in && row(ui, Some(icon::UPLOAD), crate::tr!("nav-upload-music"), crate::tr!("nav-create-upload-about")) {
        app.pick_uploads(ui.ctx());
        done = true;
    }
    if row(ui, Some(icon::HEADPHONES), crate::tr!("recognize-overline"), crate::tr!("nav-create-recognize-about")) {
        recognize::toggle(app);
        done = true;
    }
    if done {
        app.phone.create_open = false;
    }
    ui.add_space(6.0);
}
