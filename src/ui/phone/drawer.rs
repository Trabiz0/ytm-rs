//! The menu that comes in from the left when the account's picture is tapped: the account, and
//! the places that aren't in the tabs.

use egui::{Context, Id, LayerId, Order, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use super::super::pages::SettingsTab;
use super::super::widgets::{self, icon_at, named};
use super::super::{Action, App, LibTab, Page, shell, transfer};
use super::sheet::{self, Away, Mover};
use super::tile;
use crate::theme::{self, icon};

#[derive(Default)]
pub struct Drawer {
    pub open: bool,
    mover: Mover,
}

const PAD: f32 = 18.0;

pub fn show(app: &mut App, ctx: &Context) {
    let mut d = std::mem::take(&mut app.phone.drawer);
    // For what's in it to close it.
    app.phone.drawer.open = d.open;
    let view = ctx.viewport_rect();
    let span = (view.width() * 0.84).min(360.0);
    let mut open = d.open;
    if d.mover.step(ctx, &mut open, Away::Left, span) {
        let id = Id::unique("phone-drawer");
        let layer = LayerId::new(Order::Middle, id);
        ctx.move_to_top(layer);
        let r = Rect::from_min_size(pos2(view.left() - d.mover.off(), view.top()), vec2(span, view.height()));
        let up = d.mover.up(span);
        egui::Area::new(id).order(Order::Middle).fixed_pos(view.min).constrain(false).fade_in(false).interactable(open).show(ctx, |ui| {
            ui.set_clip_rect(view);
            let behind = ui.allocate_rect(view, Sense::click_and_drag());
            ui.painter().rect_filled(view, 0.0, theme::shade(0.6 * up));
            if behind.clicked() {
                open = false;
            }
            ui.interact(r, id.with("drawer"), Sense::click_and_drag());
            ui.painter().rect_filled(r, 0.0, sheet::fill());
            let safe = ctx.content_rect();
            let inner = Rect::from_min_max(pos2(r.left(), safe.top() + 6.0), pos2(r.right(), view.bottom()));
            let mut ui = ui.new_child(UiBuilder::new().max_rect(inner));
            ui.set_clip_rect(r.intersect(view));
            let asked = app.actions.len();
            egui::ScrollArea::vertical().id_salt("phone-drawer").auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut ui, |ui| {
                contents(app, ui);
                ui.add_space(view.bottom() - safe.bottom() + 16.0);
            });
            // It has done its job once something in it is picked.
            if app.actions.len() > asked {
                open = false;
            }
        });
        d.mover.pulled_from(ctx, id.with("pull"), layer, Away::Left, view, true, span);
    }
    d.open = open && app.phone.drawer.open;
    app.phone.drawer = d;
}

fn row(ui: &mut Ui, glyph: char, label: &str, note: Option<&str>) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    let resp = named(resp, label);
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, theme::glass(0.07));
    }
    icon_at(ui, pos2(r.left() + PAD + 12.0, r.center().y), glyph, 22.0, theme::text());
    let left = r.left() + PAD + 40.0;
    let mut right = r.right() - PAD;
    if let Some(note) = note {
        let g = widgets::galley(ui, note, theme::semibold(12.5), tile::accent_ink(ui), 120.0);
        right -= g.size().x;
        ui.painter().galley(pos2(right, r.center().y - g.size().y / 2.0), g, theme::text());
        right -= 10.0;
    }
    widgets::text_at_elided(ui, pos2(left, r.center().y - 10.5), label, theme::semibold(16.0), theme::text(), right - left);
    resp.clicked()
}

fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
    ui.painter().hline(r.x_range().shrink(PAD), r.center().y, egui::Stroke::new(1.0, theme::glass(0.09)));
}

fn contents(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    // The account: its picture and name, or the way to sign in.
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
    let name = match &app.account_name {
        Some(n) if app.logged_in => n.clone(),
        _ if app.logged_in => crate::tr!("settings-account").to_owned(),
        _ => crate::tr!("nav-sign-in").to_owned(),
    };
    let resp = named(resp, &name);
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, theme::glass(0.07));
    }
    let c = pos2(r.left() + PAD + 23.0, r.center().y);
    shell::paint_avatar(app, ui, c, 23.0);
    let left = c.x + 37.0;
    let width = r.right() - PAD - left;
    widgets::text_at_elided(ui, pos2(left, r.center().y - 22.0), &name, theme::bold(18.0), theme::text(), width);
    let about = if app.logged_in { crate::tr!("nav-view-account") } else { crate::tr!("settings-sign-in-with-google") };
    widgets::text_at_elided(ui, pos2(left, r.center().y + 3.0), about, theme::regular(13.0), theme::text_dim(), width);
    if resp.clicked() {
        if app.logged_in {
            app.settings_tab = SettingsTab::Account;
            app.settings_page = true;
            app.actions.push(Action::Go(Page::Settings));
        } else {
            app.start_sign_in(ui.ctx());
            app.phone.drawer.open = false;
        }
    }
    line(ui);
    // A new version that's ready, over the rest.
    let update = match app.updater.as_ref().map(|u| u.state()) {
        Some(crate::update::State::Ready { version, .. } | crate::update::State::Available { version, .. }) => Some(version),
        _ => None,
    };
    if let Some(v) = update
        && row(ui, icon::SPARKLES, crate::tr!("window-update-available"), Some(&v))
    {
        app.notes_dialog = Some(super::super::notes::NotesDialog { version: v, ready: true });
        app.phone.drawer.open = false;
    }
    let jam = app.jam.active().then(|| app.jam.member_count().to_string());
    let moving = transfer::sidebar_visible(app, ui.input(|i| i.time));
    let mut go = None;
    for (glyph, label, note, page) in [
        (icon::COMPASS, crate::tr!("nav-explore"), None, Page::Explore),
        (icon::HISTORY, crate::tr!("nav-history"), None, Page::Library(LibTab::History)),
        (icon::DOWNLOAD, crate::tr!("settings-downloads"), None, Page::Library(LibTab::Downloads)),
        (icon::USERS, crate::tr!("nav-listen-together"), jam.as_deref(), Page::Jam),
        (icon::UPLOAD, crate::tr!("transfer-title"), moving.then_some("•"), Page::Transfer),
    ] {
        if row(ui, glyph, label, note) {
            go = Some(page);
        }
    }
    if row(ui, icon::HEADPHONES, crate::tr!("recognize-overline"), None) {
        super::super::recognize::toggle(app);
        app.phone.drawer.open = false;
    }
    line(ui);
    if row(ui, icon::SETTINGS, crate::tr!("settings-title"), None) {
        go = Some(Page::Settings);
    }
    if let Some(page) = go {
        app.actions.push(Action::Go(page));
    }
}
