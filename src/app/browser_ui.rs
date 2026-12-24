//! « Aperçu » (`View::Browser`): the app of a project, in a web view inside
//! Orchestra. Opened from the project's page or from a session followed live: the address, the
//! state of its server, the page as a computer, a tablet or a phone shows it. What it may open
//! is decided in src/browser.rs.
//!
//! The web view is the system's own (`wry`: WebKit, WebView2), a native view laid over the
//! window: egui can't draw above it, so it is hidden as soon as a menu or a window needs its
//! place. It belongs to the window's thread, while `NotesApp` is shared with the conductor's:
//! `NotesApp` only says where the page goes (`Placement`), and `Shell` holds the view
//! (`Native`), moves it there and brings back what happened in it (`Event`). Leaving the
//! screen closes the page: nothing runs unseen. On Linux there is no web view (see
//! Cargo.toml): the page opens in the system's browser.
//!
//! « Mode design »: a script laid over the page (src/browser/design.js) outlines what is under
//! the pointer, and the element clicked is described in a panel. The page is asked what was
//! clicked a few times a second, only while the mode is on: it has no way to call Orchestra.

use super::orch_ui::Writable;
use super::parts::kit;
use super::style::{palette, typo};
use super::*;
use crate::browser::design::{self, Picked};
use crate::browser::{self, Server, Size, Watch};
use crate::project::Preview;
use std::sync::{Arc, Mutex};
use url::Url;

/// Whether this system has the web view.
const BUILT_IN: bool = cfg!(any(target_os = "macos", windows));

/// Around the screen.
const PAD: f32 = 24.0;
/// Below this width, the address has a row of its own.
const ONE_ROW_W: f32 = 1020.0;
/// The panel of the element chosen: beside the page, or under it below `SIDE_ROOM_W`.
const SIDE_W: f32 = 340.0;
const SIDE_ROOM_W: f32 = 760.0;
const UNDER_H: f32 = 220.0;
const SIDE_GAP: f32 = 12.0;
/// The line around the page.
const EDGE: f32 = 1.0;

/// What is asked of the page shown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ask {
    Go(String),
    Previous,
    Next,
    Reload,
}

/// Where the page goes this frame, and which one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placement {
    /// The project's page id: another project is another web view.
    project: String,
    /// What a new web view opens.
    address: String,
    sites: Vec<String>,
    /// In the window's logical points (egui's own times its zoom).
    rect: egui::Rect,
    zoom: f32,
    /// Nothing is drawn over it.
    visible: bool,
    /// « Mode design » is on.
    design: bool,
    asks: Vec<Ask>,
}

/// What happened in the web view.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Event {
    /// The page shown now, and whether there is one before and after it.
    At {
        url: String,
        back: bool,
        forward: bool,
    },
    Loading(bool),
    /// An element was clicked in « Mode design ».
    Picked(Picked),
    /// The page wanted to go to an address the project didn't declare.
    Refused(String),
    /// The system gave no web view.
    Failed(String),
}

/// Why an address isn't open.
#[derive(Clone, Debug, PartialEq)]
enum Note {
    /// No web address.
    Unreadable(String),
    /// Not this computer, not declared.
    Outside(String),
}

/// The screen's state.
#[derive(Default)]
pub(super) struct Browser {
    /// The project's page id.
    project: String,
    /// The session followed live it was opened from.
    session: Option<String>,
    /// The page shown; empty: none yet.
    address: String,
    typed: String,
    back: bool,
    forward: bool,
    loading: bool,
    size: Size,
    note: Option<Note>,
    failed: Option<String>,
    watch: Watch,
    /// The usual ports where a server answers, looked for while there is no address.
    found: Arc<Mutex<Option<Vec<u16>>>>,
    looked: bool,
    asks: Vec<Ask>,
    /// « Mode design », and the element chosen in the page shown.
    design: bool,
    chosen: Option<Picked>,
    /// What to change in it, the session it goes to when there are several, and what came of
    /// the last sending: done, or why not.
    wish: String,
    to: Option<String>,
    told: Option<Result<String, String>>,
    /// Where this frame puts the page, in egui's points, and its zoom.
    spot: Option<(egui::Rect, f32)>,
    /// A menu or a window is over it.
    covered: bool,
}

/// What the screen shows besides its own state.
struct Data<'a> {
    project: &'a str,
    /// The folder a terminal opens in; empty: none.
    folder: &'a str,
    sites: &'a [String],
    /// The live sessions an element can be sent to.
    sessions: &'a [Writable],
    /// The project takes new steps.
    can_add: bool,
}

/// What a click asks, done once the screen is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Leave,
    Open(String),
    Page(Ask),
    /// The page in the system's browser.
    Outside(String),
    /// Declare the site of this address, then open it.
    Declare(String),
    Forget(String),
    Terminal,
    Again,
    /// The element chosen and what to change in it, to the AI of this session.
    Tell(String),
    /// The same, as a step of the project.
    Step,
}

impl Browser {
    /// Shows project `project`, whose app was last at `address`.
    fn show(&mut self, project: String, session: Option<String>, address: String) {
        *self = Browser {
            typed: address.clone(),
            project,
            session,
            address,
            size: self.size,
            ..Default::default()
        };
    }

    /// Opens `url`, checked already.
    fn go(&mut self, url: &str) {
        self.moved(url);
        self.address = url.into();
        self.typed = url.into();
        self.note = None;
        self.failed = None;
        self.asks.push(Ask::Go(url.into()));
    }

    /// The page goes to `url`: the element chosen isn't in another page. One reloaded, or moved
    /// to another part of itself, keeps it.
    fn moved(&mut self, url: &str) {
        let page = |u: &str| u.split('#').next().unwrap_or_default().to_string();
        if page(url) != page(&self.address) {
            self.chosen = None;
        }
    }

    /// The address typed is opened when `p` allows it, and kept there; true when `p` changed.
    fn open(&mut self, typed: String, p: &mut Preview) -> bool {
        let Some(url) = browser::read(&typed).map(|u| u.to_string()) else {
            self.note = (!typed.trim().is_empty()).then_some(Note::Unreadable(typed));
            return false;
        };
        if !browser::allows(&url, &p.sites) {
            self.note = Some(Note::Outside(url));
            return false;
        }
        p.address = url.clone();
        self.go(&url);
        true
    }

    /// The site of `url` is allowed for the project from now on, then `url` opens.
    fn declare(&mut self, url: String, p: &mut Preview) -> bool {
        let Some(site) = browser::site_of(&url) else {
            return false;
        };
        if !p.sites.contains(&site) {
            p.sites.push(site);
        }
        self.open(url, p)
    }

    /// `site` is no longer allowed; the page shown closes when it is one of its own.
    fn forget(&mut self, site: &str, p: &mut Preview) {
        p.sites.retain(|s| s != site);
        if !browser::allows(&p.address, &p.sites) {
            p.address.clear();
        }
        if !browser::allows(&self.address, &p.sites) {
            let (project, session) = (self.project.clone(), self.session.clone());
            self.show(project, session, p.address.clone());
        }
    }

    /// The wish was sent, or made a step: the field is free for the next one. Refused, it stays.
    fn done(&mut self, how: Result<&str, String>) {
        if how.is_ok() {
            self.wish.clear();
        }
        self.told = Some(how.map(String::from));
    }

    pub(super) fn receive(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::At { url, back, forward } => {
                    // What is being typed isn't replaced under the person's hands.
                    if self.typed == self.address {
                        self.typed = url.clone();
                    }
                    if let Ok(u) = Url::parse(&url) {
                        self.watch.went_to(&u);
                    }
                    self.moved(&url);
                    (self.address, self.back, self.forward) = (url, back, forward);
                }
                Event::Loading(on) => self.loading = on,
                // One clicked just before the mode was left doesn't come back.
                Event::Picked(p) => {
                    if self.design {
                        self.chosen = Some(p);
                        self.told = None;
                    }
                }
                Event::Refused(url) => self.note = Some(Note::Outside(url)),
                Event::Failed(why) => self.failed = Some(why),
            }
        }
    }

    /// The web view of this frame, if there is one to show. `zoom`: egui's own.
    fn placement(&mut self, sites: Vec<String>, zoom: f32) -> Option<Placement> {
        let asks = std::mem::take(&mut self.asks);
        let (rect, page_zoom) = self.spot?;
        Some(Placement {
            project: self.project.clone(),
            address: self.address.clone(),
            sites,
            rect: rect * zoom,
            zoom: page_zoom,
            visible: !self.covered,
            design: self.design,
            asks,
        })
    }
}

/// Whether a menu, a window or a message is drawn over `rect`. Not a tooltip: the page would
/// blink each time the pointer rests on a button.
fn covered(ctx: &egui::Context, rect: egui::Rect) -> bool {
    ctx.memory(|m| {
        m.areas().visible_layer_ids().iter().any(|l| {
            !matches!(l.order, egui::Order::Background | egui::Order::Tooltip)
                && m.area_rect(l.id).is_some_and(|r| r.intersects(rect))
        })
    })
}

fn say(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap())
}

/// The state of the server, in a dot and in words.
fn state(b: &Browser, server: Server) -> (Color32, &'static str) {
    match server {
        Server::Checking => (palette::TEXT_FAINT, crate::tr!("Connexion…", "Connecting…")),
        Server::Up if b.loading => (palette::ACCENT_LIGHT, crate::tr!("Chargement…", "Loading…")),
        Server::Up => (
            palette::DONE,
            crate::tr!("Le serveur répond", "The server answers"),
        ),
        Server::Down => (
            palette::SENT_BACK,
            crate::tr!("Le serveur ne répond pas", "The server doesn't answer"),
        ),
    }
}

/// The address and the buttons that move the page.
fn address_row(ui: &mut egui::Ui, b: &mut Browser, open: bool) -> Option<Act> {
    let mut act = None;
    ui.spacing_mut().item_spacing.x = 6.0;
    for (icon, on, name, ask) in [
        (
            icons::Icon::ChevronLeft,
            open && b.back,
            crate::tr!("Page précédente", "Previous page"),
            Ask::Previous,
        ),
        (
            icons::Icon::ChevronRight,
            open && b.forward,
            crate::tr!("Page suivante", "Next page"),
            Ask::Next,
        ),
    ] {
        ui.add_enabled_ui(on, |ui| {
            let ink = if on {
                palette::TEXT
            } else {
                palette::TEXT_FAINT
            };
            let r = icons::button(ui, icon, kit::BUTTON_H, ink, palette::RAISED, name);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, name));
            if on && r.clicked() {
                act = Some(Act::Page(ask));
            }
        });
    }
    let reload = ui
        .add_enabled_ui(open, |ui| {
            kit::button(ui, crate::tr!("Recharger", "Reload"), false)
        })
        .inner;
    if reload.clicked() {
        act = Some(Act::Page(Ask::Reload));
    }
    egui::Frame::new()
        .fill(palette::CARD)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 0))
        .show(ui, |ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut b.typed)
                    // As high as the buttons beside it, its edge included.
                    .min_size(egui::vec2(0.0, kit::BUTTON_H - 2.0))
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt("browser-address")
                    .hint_text(crate::tr!(
                        "Adresse de l'appli, ex. localhost:3000",
                        "The app's address, e.g. localhost:3000"
                    ))
                    .font(typo::code(12.5))
                    .text_color(palette::TEXT)
                    .frame(egui::Frame::NONE)
                    .char_limit(2000)
                    .desired_width(f32::INFINITY),
            );
            r.widget_info(|| {
                let mut i = egui::WidgetInfo::labeled(
                    egui::Role::TextInput,
                    true,
                    crate::tr!("Adresse", "Address"),
                );
                i.current_text_value = Some(b.typed.clone());
                i
            });
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                act = Some(Act::Open(b.typed.clone()));
            }
        });
    act
}

/// « Adresses »: what the preview may open for this project.
fn sites_menu(ui: &mut egui::Ui, sites: &[String]) -> Option<Act> {
    let mut act = None;
    let name = RichText::new(crate::tr!("Adresses", "Addresses"))
        .font(typo::medium(13.0))
        .color(palette::TEXT_SECOND);
    ui.menu_button(name, |ui| {
        ui.set_width(300.0);
        // Left-aligned: the menu's justified layout would stretch the words apart.
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            say(
                ui,
                crate::tr!(
                    "L'aperçu ouvre les serveurs de cet ordinateur (localhost) et les adresses autorisées ici pour ce projet.",
                    "The preview opens this computer's servers (localhost) and the addresses allowed here for this project."
                ),
                typo::text(typo::CAPTION),
                palette::TEXT_FAINT,
            );
            ui.add_space(4.0);
            if sites.is_empty() {
                say(
                    ui,
                    crate::tr!(
                        "Aucune autre adresse. Pour en autoriser une, tape-la dans la barre d'adresse.",
                        "No other address. To allow one, type it in the address bar."
                    ),
                    typo::text(13.0),
                    palette::TEXT_SECOND,
                );
            }
        });
        for s in sites {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.button(crate::tr!("Retirer", "Remove"));
                    let said = crate::trf!("Retirer {s}", "Remove {s}");
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
                    if r.clicked() {
                        act = Some(Act::Forget(s.clone()));
                        ui.close();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(s).font(typo::code(12.0)).color(palette::TEXT),
                            )
                            .truncate(),
                        );
                    });
                });
            });
        }
    });
    act
}

/// « Mode design », violet while it is on; `open`: there is a page to choose in.
fn design_button(ui: &mut egui::Ui, b: &mut Browser, open: bool) {
    let name = crate::tr!("Mode design", "Design mode");
    let r = ui
        .add_enabled_ui(open, |ui| kit::button(ui, name, b.design))
        .inner
        .on_hover_text(crate::tr!(
            "Choisis un élément de la page pour voir ce qui le compose",
            "Choose an element of the page to see what it is made of"
        ));
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, open, b.design, name));
    if r.clicked() {
        b.design = !b.design;
        b.chosen = None;
    }
}

/// The room of the page and the panel's, beside it or under it.
fn split(room: egui::Rect) -> (egui::Rect, egui::Rect) {
    if room.width() >= SIDE_ROOM_W {
        let x = room.right() - SIDE_W;
        let (page, side) = room.split_left_right_at_x(x);
        (page.with_max_x(x - SIDE_GAP), side)
    } else {
        let y = room.bottom() - UNDER_H.min(room.height() * 0.4);
        let (page, side) = room.split_top_bottom_at_y(y);
        (page.with_max_y(y - SIDE_GAP), side)
    }
}

/// The session the element goes to, among `data.sessions`: the one chosen, else the first.
fn target<'a>(b: &Browser, data: &Data<'a>) -> Option<&'a Writable> {
    let chosen = data.sessions.iter().find(|s| Some(&s.run) == b.to.as_ref());
    chosen.or(data.sessions.first())
}

/// What to change in the element chosen, for the session's AI now or for a step.
fn wish(ui: &mut egui::Ui, b: &mut Browser, data: &Data) -> Option<Act> {
    let mut act = None;
    let name = crate::tr!("Ce que tu veux changer", "What you want to change");
    say(ui, name, typo::medium(typo::CAPTION), palette::TEXT_FAINT);
    let field = ui.add(
        egui::TextEdit::multiline(&mut b.wish)
            .id_salt("browser-wish")
            .font(typo::text(13.5))
            .hint_text(faces::hint(
                ui,
                crate::tr!("Ex. : plus grand, en vert…", "E.g. bigger, in green…"),
            ))
            .char_limit(design::ASK_MAX)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    field.widget_info(|| {
        let mut i = egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, name);
        i.current_text_value = Some(b.wish.clone());
        i
    });
    if field.changed() {
        b.told = None;
    }
    let to = target(b, data);
    if data.sessions.len() > 1 {
        for s in data.sessions {
            let on = to.is_some_and(|t| t.run == s.run);
            let label = if s.step.is_empty() {
                s.agent.to_string()
            } else {
                format!("{} · {}", s.agent, s.step)
            };
            let words = RichText::new(crate::richtext::one_line(&label, 60))
                .font(typo::text(12.5))
                .color(palette::TEXT);
            if ui.radio(on, words).on_hover_text(&label).clicked() {
                b.to = Some(s.run.clone());
                b.told = None;
            }
        }
    }
    let wished = !b.wish.trim().is_empty();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        let on = wished && to.is_some_and(|s| s.write.is_ok());
        let words = match to {
            Some(s) => crate::trf!("Envoyer à {}", "Send to {}", s.agent),
            None => crate::tr!("Envoyer à l'IA", "Send to the AI").into(),
        };
        let send = ui.add_enabled_ui(on, |ui| kit::button(ui, &words, true));
        if on && send.inner.clicked() {
            act = to.map(|s| Act::Tell(s.run.clone()));
        }
        let on = wished && data.can_add;
        let step = crate::tr!("En faire une étape", "Make it a step");
        let step = ui.add_enabled_ui(on, |ui| kit::button(ui, step, false));
        if on && step.inner.clicked() {
            act = Some(Act::Step);
        }
    });
    // What came of the last click, else why nothing can be sent now.
    let (line, color) = match (&b.told, to.map(|s| &s.write)) {
        (Some(Ok(done)), _) => (done.as_str(), palette::DONE),
        (Some(Err(why)), _) => (why.as_str(), palette::SENT_BACK),
        (None, Some(Ok(()))) => return act,
        (None, Some(Err(why))) => (why.as_str(), palette::TEXT_FAINT),
        (None, None) => (
            crate::tr!(
                "Aucune session en cours à qui l'envoyer.",
                "No live session to send it to."
            ),
            palette::TEXT_FAINT,
        ),
    };
    say(ui, line, typo::text(typo::CAPTION), color);
    act
}

/// « Élément choisi »: what the page says of the element clicked, and what to do about it.
fn chosen_panel(ui: &mut egui::Ui, b: &mut Browser, data: &Data, room: egui::Rect) -> Option<Act> {
    let mut act = None;
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    ui.shrink_clip_rect(room);
    kit::card_frame().show(&mut ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.spacing_mut().item_spacing.y = 6.0;
        say(
            ui,
            crate::tr!("Élément choisi", "Chosen element"),
            typo::semibold(typo::CARD_TITLE),
            palette::TEXT,
        );
        let Some(p) = b.chosen.clone() else {
            say(
                ui,
                crate::tr!(
                    "Passe la souris sur la page, puis clique sur l'élément à regarder. Tant que le mode design est actif, un clic n'ouvre rien dans la page.",
                    "Move the pointer over the page, then click the element to look at. While the design mode is on, a click opens nothing in the page."
                ),
                typo::text(13.0),
                palette::TEXT_SECOND,
            );
            return;
        };
        say(
            ui,
            &format!("{} · {}×{}", p.name, p.width, p.height),
            typo::code(12.5),
            palette::ACCENT_LIGHT,
        );
        egui::ScrollArea::vertical()
            .id_salt("browser-chosen")
            .auto_shrink(false)
            .show(ui, |ui| {
                act = wish(ui, b, data);
                let part = |ui: &mut egui::Ui, name: &str| {
                    ui.add_space(6.0);
                    say(ui, name, typo::medium(typo::CAPTION), palette::TEXT_FAINT);
                };
                part(ui, crate::tr!("Sélecteur", "Selector"));
                say(ui, &p.selector, typo::code(12.0), palette::TEXT);
                part(ui, crate::tr!("Styles", "Styles"));
                // Lines of text, not rows as high as a button.
                ui.spacing_mut().interact_size.y = 0.0;
                for (name, value) in &p.styles {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let name = design::style_label(name);
                        say(ui, name, typo::text(12.5), palette::TEXT_SECOND);
                        say(ui, value, typo::code(12.0), palette::TEXT);
                    });
                }
                part(ui, "HTML");
                say(ui, &p.html, typo::code(12.0), palette::TEXT);
            });
    });
    act
}

/// The size, the server and what else can be done; `rtl`: from the right.
fn tools(
    ui: &mut egui::Ui,
    b: &mut Browser,
    data: &Data,
    server: Option<Server>,
    rtl: bool,
) -> Option<Act> {
    let mut act = None;
    ui.spacing_mut().item_spacing.x = 10.0;
    let mut order = [0, 1, 2, 3, 4];
    if rtl {
        order.reverse();
    }
    for i in order {
        match i {
            0 => {
                if let Some(s) = server {
                    let (color, words) = state(b, s);
                    // One piece, the dot first whatever the row's direction.
                    let g = ui.painter().layout_no_wrap(
                        words.into(),
                        typo::text(typo::CAPTION),
                        palette::TEXT_SECOND,
                    );
                    let size = egui::vec2(kit::DOT + 6.0 + g.size().x, kit::BUTTON_H);
                    let (r, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let dot = r.left_center() + egui::vec2(kit::DOT / 2.0, 0.0);
                    ui.painter().circle_filled(dot, kit::DOT / 2.0, color);
                    let at = egui::pos2(r.left() + kit::DOT + 6.0, r.center().y - g.size().y / 2.0);
                    ui.painter().galley(at, g, palette::TEXT_SECOND);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, words));
                }
            }
            1 => {
                kit::segmented(ui, &mut b.size, &Size::ALL.map(|s| (s, s.label())));
            }
            2 => {
                if BUILT_IN && server.is_some() {
                    design_button(ui, b, server == Some(Server::Up) && b.failed.is_none());
                }
            }
            3 => act = act.or(sites_menu(ui, data.sites)),
            _ => {
                if !b.address.is_empty()
                    && kit::button(ui, crate::tr!("Navigateur", "Browser"), false)
                        .on_hover_text(crate::tr!(
                            "Ouvre cette page dans ton navigateur",
                            "Opens this page in your browser"
                        ))
                        .clicked()
                {
                    act = Some(Act::Outside(b.address.clone()));
                }
            }
        }
    }
    act
}

/// Why the address asked for isn't open, and what can be done about it.
fn note_band(ui: &mut egui::Ui, note: &Note) -> (Option<Act>, bool) {
    let (mut act, mut close) = (None, false);
    let line = match note {
        Note::Unreadable(s) => crate::trf!(
            "« {} » n'est pas une adresse web.",
            "“{}” is not a web address.",
            crate::richtext::one_line(s, 80)
        ),
        Note::Outside(url) => crate::trf!(
            "{} n'est pas une adresse de ce projet : l'aperçu ne l'ouvre pas.",
            "{} is not an address of this project: the preview doesn't open it.",
            crate::richtext::one_line(url, 80)
        ),
    };
    egui::Frame::new()
        .fill(palette::BLOCKED.gamma_multiply(0.08))
        .stroke(egui::Stroke::new(1.0, palette::BLOCKED.gamma_multiply(0.4)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                say(ui, &line, typo::text(13.0), palette::TEXT);
                if let Note::Outside(url) = note {
                    if let Some(site) = browser::site_of(url) {
                        let words = crate::trf!("Autoriser {site}", "Allow {site}");
                        if kit::button(ui, &words, false)
                            .on_hover_text(crate::tr!(
                                "Pour ce projet, sur cet ordinateur seulement",
                                "For this project, on this computer only"
                            ))
                            .clicked()
                        {
                            act = Some(Act::Declare(url.clone()));
                        }
                    }
                    if url.starts_with("https://")
                        && kit::button(
                            ui,
                            crate::tr!("Ouvrir dans le navigateur", "Open in the browser"),
                            false,
                        )
                        .clicked()
                    {
                        act = Some(Act::Outside(url.clone()));
                    }
                }
                close = kit::button(ui, crate::tr!("Fermer", "Close"), false).clicked();
            });
        });
    (act, close)
}

/// In place of the page: a title, a sentence, then `more`.
fn instead<R>(
    ui: &mut egui::Ui,
    room: egui::Rect,
    title: &str,
    text: &str,
    more: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let w = 460.0f32.min(room.width());
    let at = egui::Rect::from_min_size(
        egui::pos2(
            room.center().x - w / 2.0,
            room.top() + (room.height() * 0.22).max(8.0),
        ),
        egui::vec2(w, room.height() * 0.7),
    );
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(at)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    kit::card(&mut ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        say(ui, title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
        say(ui, text, typo::text(typo::TEXT), palette::TEXT_SECOND);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            more(ui)
        })
        .inner
    })
    .inner
}

/// The page, or what is said while there is none.
fn body(
    ui: &mut egui::Ui,
    b: &mut Browser,
    data: &Data,
    server: Option<Server>,
    room: egui::Rect,
) -> Option<Act> {
    let mut act = None;
    let Some(server) = server else {
        if !b.looked {
            b.looked = true;
            let (slot, ctx) = (b.found.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let ports = browser::usual_servers();
                *slot.lock_or_recover() = Some(ports);
                ctx.request_repaint();
            });
        }
        let found = b.found.lock_or_recover().clone();
        let text = match &found {
            None => crate::tr!(
                "Recherche des serveurs de cet ordinateur…",
                "Looking for this computer's servers…"
            ),
            Some(v) if v.is_empty() => crate::tr!(
                "Lance le serveur de ton appli, puis tape son adresse ci-dessus, par exemple localhost:3000.",
                "Start your app's server, then type its address above, for example localhost:3000."
            ),
            Some(_) => crate::tr!(
                "Ces serveurs répondent sur cet ordinateur. Choisis celui du projet, ou tape son adresse ci-dessus.",
                "These servers answer on this computer. Choose the project's, or type its address above."
            ),
        };
        let title = crate::tr!("Où est l'appli du projet ?", "Where is the project's app?");
        instead(ui, room, title, text, |ui| {
            for port in found.iter().flatten() {
                if kit::button(ui, &format!("localhost:{port}"), false).clicked() {
                    act = Some(Act::Open(port.to_string()));
                }
            }
        });
        return act;
    };
    let outside = |ui: &mut egui::Ui| {
        kit::button(
            ui,
            crate::tr!("Ouvrir dans le navigateur", "Open in the browser"),
            true,
        )
        .clicked()
        .then(|| Act::Outside(b.address.clone()))
    };
    match server {
        Server::Checking => {
            let c = egui::Rect::from_center_size(room.center(), egui::Vec2::splat(22.0));
            egui::Spinner::new()
                .color(palette::ACCENT_LIGHT)
                .paint_at(ui, c);
        }
        Server::Down => {
            let host = Url::parse(&b.address)
                .map(|u| browser::shown_host(&u))
                .unwrap_or_default();
            let title = crate::trf!("{host} ne répond pas", "{host} doesn't answer");
            let text = crate::tr!(
                "Lance le serveur de l'appli : la page s'affiche dès qu'il répond.",
                "Start the app's server: the page shows as soon as it answers."
            );
            instead(ui, room, &title, text, |ui| {
                if !data.folder.is_empty()
                    && kit::button(
                        ui,
                        crate::tr!("Ouvrir un terminal", "Open a terminal"),
                        true,
                    )
                    .clicked()
                {
                    act = Some(Act::Terminal);
                }
                if kit::button(ui, crate::tr!("Réessayer", "Try again"), false).clicked() {
                    act = Some(Act::Again);
                }
            });
        }
        Server::Up if !BUILT_IN => {
            let title = crate::tr!("Pas de vue web ici", "No web view here");
            let text = crate::tr!(
                "Sous Linux, Orchestra n'embarque pas de vue web : la page s'ouvre dans ton navigateur.",
                "On Linux, Orchestra has no web view: the page opens in your browser."
            );
            act = instead(ui, room, title, text, outside);
        }
        Server::Up if b.failed.is_some() => {
            let title = crate::tr!("La vue web ne s'ouvre pas", "The web view doesn't open");
            let why = b.failed.clone().unwrap_or_default();
            act = instead(ui, room, title, &why, outside);
        }
        Server::Up => {
            let mut room = room;
            if b.design {
                let (page, side) = split(room);
                act = chosen_panel(ui, b, data, side);
                room = page;
            }
            // Its size under it, the page above, centred.
            let caption = 22.0;
            let page_room = egui::Rect::from_min_max(
                room.min + egui::Vec2::splat(EDGE),
                room.max - egui::vec2(EDGE, caption + EDGE),
            );
            // The page's own points are the window's, not egui's, which may be zoomed.
            let z = ui.ctx().zoom_factor();
            let fit = b.size.fit(page_room.width() * z, page_room.height() * z);
            let rect = egui::Rect::from_min_size(
                egui::pos2(page_room.center().x - fit.w / z / 2.0, page_room.top()),
                egui::vec2(fit.w, fit.h) / z,
            );
            ui.painter().rect(
                rect.expand(EDGE),
                0.0,
                palette::CARD,
                egui::Stroke::new(EDGE, palette::BORDER),
                egui::StrokeKind::Inside,
            );
            if b.covered {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    crate::tr!(
                        "La page revient quand le menu ou la fenêtre se ferme.",
                        "The page comes back when the menu or the window closes."
                    ),
                    typo::text(13.0),
                    palette::TEXT_FAINT,
                );
            }
            let (w, h) = fit.page;
            let mut size = format!("{w} × {h}");
            if fit.zoom < 0.995 {
                size = format!("{size} · {} %", (fit.zoom * 100.0).round());
            }
            ui.painter().text(
                egui::pos2(rect.center().x, rect.bottom() + EDGE + caption / 2.0),
                egui::Align2::CENTER_CENTER,
                size,
                typo::text(typo::CAPTION),
                palette::TEXT_FAINT,
            );
            b.spot = Some((rect, fit.zoom));
        }
    }
    act
}

/// The whole screen.
fn screen(ui: &mut egui::Ui, b: &mut Browser, data: &Data) -> Option<Act> {
    let mut act = None;
    let full = ui.available_rect_before_wrap();
    let inner = egui::Rect::from_min_max(
        full.min + egui::vec2(PAD, 16.0),
        full.max - egui::vec2(PAD, 12.0),
    );
    let ctx = ui.ctx().clone();
    let server = Url::parse(&b.address)
        .ok()
        .map(|u| b.watch.look(&u, move || ctx.request_repaint()));
    if server.is_some() {
        // The server is looked at again even when nothing moves in the window.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
    let open = BUILT_IN && server == Some(Server::Up) && b.failed.is_none();
    let mut top = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    {
        let ui = &mut top;
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let from = if b.session.is_some() {
                crate::tr!("‹ Session en direct", "‹ Live session").to_string()
            } else {
                format!("‹ {}", data.project)
            };
            let back = ui
                .add(
                    egui::Label::new(
                        RichText::new(&from)
                            .font(typo::medium(13.0))
                            .color(palette::TEXT_SECOND),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if back.clicked() {
                act = Some(Act::Leave);
            }
            say(
                ui,
                crate::tr!("· Aperçu", "· Preview"),
                typo::text(13.0),
                palette::TEXT_FAINT,
            );
        });
        if ui.available_width() >= ONE_ROW_W {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    act = act.take().or(tools(ui, b, data, server, true));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        act = act.take().or(address_row(ui, b, open));
                    });
                });
            });
        } else {
            ui.horizontal(|ui| act = act.take().or(address_row(ui, b, open)));
            ui.horizontal_wrapped(|ui| act = act.take().or(tools(ui, b, data, server, false)));
        }
        if let Some(note) = b.note.clone() {
            let (asked, close) = note_band(ui, &note);
            act = act.or(asked);
            if close {
                b.note = None;
            }
        }
    }
    let room = egui::Rect::from_min_max(
        egui::pos2(inner.left(), top.min_rect().bottom() + 12.0),
        inner.max,
    );
    b.spot = None;
    if room.height() > 60.0 {
        act = act.or(body(ui, b, data, server, room));
    }
    ui.allocate_rect(full, egui::Sense::hover());
    act
}

impl NotesApp {
    /// « Aperçu » of project `id`; `session`: the live session it is opened from.
    pub(super) fn open_browser(&mut self, id: String, session: Option<String>) {
        let Some(pr) = self.ws.page(&id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        // Kept by the person earlier, checked again: the file may have been changed since.
        let address = Some(pr.preview.address.clone())
            .filter(|a| browser::allows(a, &pr.preview.sites))
            .unwrap_or_default();
        self.browser.show(id, session, address);
        self.view = View::Browser;
    }

    /// The project « Aperçu » shows, or showed last (its page id, empty: none yet).
    pub(super) fn browser_project(&self) -> &str {
        &self.browser.project
    }

    /// Whether « Aperçu » was opened from a live session.
    pub(super) fn browser_from_session(&self) -> bool {
        self.browser.session.is_some()
    }

    fn preview(&self) -> Option<&Preview> {
        let page = self.ws.page(&self.browser.project)?;
        Some(&page.project.as_ref()?.preview)
    }

    pub(super) fn browser_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let page = self
            .ws
            .page(&self.browser.project)
            .filter(|p| !p.trashed)
            .and_then(|p| Some((p.display_title(), p.project.as_ref()?)));
        let Some((title, pr)) = page else {
            // Deleted meanwhile, or another space shown.
            self.view = View::Projects;
            return;
        };
        // From a session, its own copy: that is where its server is started.
        let folder = match &self.browser.session {
            Some(run) => self
                .orch
                .runs
                .iter()
                .find(|r| &r.id == run)
                .map(|r| r.worktree.clone()),
            None => None,
        }
        .unwrap_or_else(|| pr.folder.trim().to_string());
        let sites = pr.preview.sites.clone();
        let mut sessions = self.writable_sessions(&self.browser.project);
        if let Some(from) = &self.browser.session {
            sessions.retain(|s| &s.run == from);
        }
        let data = Data {
            project: &title,
            folder: &folder,
            sites: &sites,
            sessions: &sessions,
            can_add: !pr.read_only,
        };
        let act = screen(ui, &mut self.browser, &data);
        if let Some(act) = act {
            self.browser_act(ui.ctx(), act, &title, &folder, actions);
        }
    }

    fn browser_act(
        &mut self,
        ctx: &egui::Context,
        act: Act,
        title: &str,
        folder: &str,
        actions: &mut Vec<Action>,
    ) {
        match act {
            Act::Leave => match self.browser.session.clone() {
                Some(run) => actions.push(Action::WatchRun(run)),
                None => actions.push(Action::Open(self.browser.project.clone())),
            },
            Act::Open(_) | Act::Declare(_) | Act::Forget(_) => {
                let b = &mut self.browser;
                let page = self.ws.page_mut(&b.project);
                let Some(pr) = page.and_then(|p| p.project.as_mut()) else {
                    return;
                };
                let changed = match act {
                    Act::Open(typed) => b.open(typed, &mut pr.preview),
                    Act::Declare(url) => b.declare(url, &mut pr.preview),
                    Act::Forget(site) => {
                        b.forget(&site, &mut pr.preview);
                        true
                    }
                    _ => false,
                };
                if changed {
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            }
            Act::Page(ask) => self.browser.asks.push(ask),
            Act::Outside(url) => {
                let sites = self.preview().map(|p| p.sites.clone());
                if let Err(e) = crate::opener::open_preview(&url, &sites.unwrap_or_default()) {
                    self.fail(e);
                }
            }
            Act::Terminal => {
                let title = crate::trf!("Terminal · {title}", "Terminal · {title}");
                term_ui::request(ctx, &title, folder, None);
            }
            Act::Again => self.browser.watch.again(),
            Act::Tell(run) => {
                let b = &self.browser;
                let Some(p) = &b.chosen else {
                    return;
                };
                let text = p.message(&b.address, &b.wish);
                let sent = self.write_to_session(&run, &text);
                self.browser.done(sent.map(|()| {
                    crate::tr!(
                        "Envoyé : l'IA le lit pendant son travail.",
                        "Sent: the AI reads it while it works."
                    )
                }));
            }
            Act::Step => {
                let b = &self.browser;
                let Some(p) = &b.chosen else {
                    return;
                };
                let (title, details) = p.step(&b.address, &b.wish);
                let Some(page) = self.ws.page_mut(&b.project) else {
                    return;
                };
                let Some(pr) = page.project.as_mut().filter(|pr| !pr.read_only) else {
                    return;
                };
                let id = pr.add_step(&title, crate::project::SOURCE_PERSON);
                pr.set_step_description(&id, &details);
                page.touch();
                self.dirty_since.get_or_insert_with(Instant::now);
                self.browser.done(Ok(crate::tr!(
                    "Étape ajoutée au projet.",
                    "Step added to the project."
                )));
            }
        }
        ctx.request_repaint();
    }

    /// Once everything is drawn: where the web view goes this frame (None: no page to show).
    pub(super) fn browser_placement(&mut self, ctx: &egui::Context) -> Option<Placement> {
        if self.view != View::Browser || self.settings_shown() {
            self.browser.spot = None;
            return None;
        }
        let over = self.browser.spot.is_some_and(|(r, _)| covered(ctx, r));
        if over != self.browser.covered {
            self.browser.covered = over;
            ctx.request_repaint();
        }
        let sites = self.preview()?.sites.clone();
        self.browser.placement(sites, ctx.zoom_factor())
    }

    pub(super) fn browser_events(&mut self, events: Vec<Event>) {
        self.browser.receive(events);
    }
}

/// The web view itself, on the window's thread.
#[cfg(any(target_os = "macos", windows))]
mod native {
    use super::{Ask, Event, Placement};
    use crate::LockOrRecover;
    use crate::browser::{self, design};
    use eframe::egui;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use wry::dpi::{LogicalPosition, LogicalSize};

    /// Shared with the web view's own callbacks, all on this thread.
    #[derive(Default)]
    struct Talk {
        sites: RefCell<Vec<String>>,
        said: RefCell<Vec<Event>>,
        /// A page asked for in a new window: it opens in this one.
        go: RefCell<Option<String>>,
        /// A first page came: before it, a script is kept by `wry` and its answer lost.
        came: Cell<bool>,
    }

    /// « Mode design », while it is on.
    #[derive(Default)]
    struct Design {
        /// When the page was last asked, and whether it hasn't answered yet.
        asked: Option<Instant>,
        waiting: bool,
        answer: Arc<Mutex<Option<String>>>,
    }

    struct Open {
        view: wry::WebView,
        /// Kept as long as the view (its data folder, on Windows).
        _context: wry::WebContext,
        talk: Rc<Talk>,
        project: String,
        rect: egui::Rect,
        zoom: f32,
        visible: bool,
        at: (String, bool, bool),
        design: Option<Design>,
    }

    #[derive(Default)]
    pub struct Native {
        open: Option<Open>,
        /// The project whose view couldn't be made: not tried again at each frame.
        failed: Option<String>,
    }

    fn bounds(r: egui::Rect) -> wry::Rect {
        wry::Rect {
            position: LogicalPosition::new(f64::from(r.left()), f64::from(r.top())).into(),
            size: LogicalSize::new(f64::from(r.width()), f64::from(r.height())).into(),
        }
    }

    fn make(ctx: &egui::Context, frame: &eframe::Frame, p: &Placement) -> wry::Result<Open> {
        let talk = Rc::new(Talk::default());
        *talk.sites.borrow_mut() = p.sites.clone();
        // Next to the workspace: by default WebView2 writes next to the program, where it may
        // have no right to.
        let mut context = wry::WebContext::new(Some(crate::store::data_dir().join("apercu")));
        let (nav, win, load) = (talk.clone(), talk.clone(), talk.clone());
        let (nav_ctx, win_ctx, load_ctx) = (ctx.clone(), ctx.clone(), ctx.clone());
        let view = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_bounds(bounds(p.rect))
            .with_visible(p.visible)
            // The window keeps the keyboard until the person clicks in the page.
            .with_focused(false)
            .with_devtools(false)
            // Every address the page goes to, by a link, a script or a redirect.
            .with_navigation_handler(move |url| {
                let ok = browser::is_blank(&url) || browser::allows(&url, &nav.sites.borrow());
                if !ok {
                    nav.said.borrow_mut().push(Event::Refused(url));
                    nav_ctx.request_repaint();
                }
                ok
            })
            .with_new_window_req_handler(move |url, _| {
                if browser::allows(&url, &win.sites.borrow()) {
                    *win.go.borrow_mut() = Some(url);
                } else {
                    win.said.borrow_mut().push(Event::Refused(url));
                }
                win_ctx.request_repaint();
                wry::NewWindowResponse::Deny
            })
            // A page looked at gets no file on the disk, no camera, no microphone, no place.
            .with_download_started_handler(|_, _| false)
            .with_permission_handler(|_| wry::PermissionResponse::Deny)
            .with_on_page_load_handler(move |e, _| {
                let on = matches!(e, wry::PageLoadEvent::Started);
                load.came.set(true);
                load.said.borrow_mut().push(Event::Loading(on));
                load_ctx.request_repaint();
            })
            .with_url(&p.address)
            .build_as_child(frame)?;
        view.zoom(f64::from(p.zoom))?;
        Ok(Open {
            view,
            _context: context,
            talk,
            project: p.project.clone(),
            rect: p.rect,
            zoom: p.zoom,
            visible: p.visible,
            at: Default::default(),
            design: None,
        })
    }

    impl Open {
        fn follow(&mut self, ctx: &egui::Context, p: Placement) -> wry::Result<()> {
            *self.talk.sites.borrow_mut() = p.sites;
            if self.rect != p.rect {
                self.rect = p.rect;
                self.view.set_bounds(bounds(p.rect))?;
            }
            if self.zoom != p.zoom {
                self.zoom = p.zoom;
                self.view.zoom(f64::from(p.zoom))?;
            }
            if self.visible != p.visible {
                self.visible = p.visible;
                self.view.set_visible(p.visible)?;
                if !p.visible {
                    self.view.focus_parent()?;
                }
            }
            // A click in the window takes the keyboard back from the page.
            if ctx.input(|i| i.pointer.any_pressed()) {
                self.view.focus_parent()?;
            }
            let popup = self.talk.go.borrow_mut().take().map(Ask::Go);
            for ask in p.asks.into_iter().chain(popup) {
                match ask {
                    Ask::Go(url) => self.view.load_url(&url)?,
                    Ask::Previous => self.view.go_back()?,
                    Ask::Next => self.view.go_forward()?,
                    Ask::Reload => self.view.reload()?,
                }
            }
            self.design(ctx, p.design)
        }

        /// Asks the page what was clicked since the last time; once the mode is off, leaves it
        /// as it was.
        fn design(&mut self, ctx: &egui::Context, on: bool) -> wry::Result<()> {
            if !on {
                // Its slot goes with it: a late answer is dropped.
                return match self.design.take() {
                    Some(_) => self.view.evaluate_script(design::STOP),
                    None => Ok(()),
                };
            }
            ctx.request_repaint_after(design::EVERY);
            let d = self.design.get_or_insert_default();
            let every = if d.waiting {
                design::PATIENCE
            } else {
                design::EVERY
            };
            let soon = d.asked.is_some_and(|t| t.elapsed() < every);
            if soon || !self.visible || !self.talk.came.get() {
                return Ok(());
            }
            // Only in a page the project allows, looked at again right before.
            let url = self.view.url()?;
            if !browser::allows(&url, &self.talk.sites.borrow()) {
                return Ok(());
            }
            (d.asked, d.waiting) = (Some(Instant::now()), true);
            let (slot, ctx) = (d.answer.clone(), ctx.clone());
            self.view
                .evaluate_script_with_callback(design::SCRIPT, move |said| {
                    // « "" »: nothing clicked, the next frame is soon enough.
                    let news = said.len() > 2;
                    *slot.lock_or_recover() = Some(said);
                    if news {
                        ctx.request_repaint();
                    }
                })
        }

        /// What happened since the last frame. The address is read again each time: a page
        /// changes it without loading anything.
        fn events(&mut self) -> Vec<Event> {
            let mut out = std::mem::take(&mut *self.talk.said.borrow_mut());
            if let Ok(url) = self.view.url()
                && browser::allows(&url, &self.talk.sites.borrow())
            {
                let back = self.view.can_go_back().unwrap_or(false);
                let forward = self.view.can_go_forward().unwrap_or(false);
                let at = (url, back, forward);
                if at != self.at {
                    self.at = at.clone();
                    out.push(Event::At {
                        url: at.0,
                        back,
                        forward,
                    });
                }
            }
            // After the address: an element chosen belongs to the page shown now.
            if let Some(d) = &mut self.design
                && let Some(said) = d.answer.lock_or_recover().take()
            {
                d.waiting = false;
                out.extend(design::read(&said).map(Event::Picked));
            }
            out
        }
    }

    impl Native {
        /// Puts the web view where `place` says (None: closes it), and says what happened in it.
        pub fn sync(
            &mut self,
            ctx: &egui::Context,
            frame: &eframe::Frame,
            place: Option<Placement>,
        ) -> Vec<Event> {
            let Some(p) = place else {
                *self = Native::default();
                return vec![];
            };
            if self.failed.as_deref() == Some(p.project.as_str()) {
                return vec![];
            }
            let done = match self.open.as_mut().filter(|o| o.project == p.project) {
                Some(o) => o.follow(ctx, p),
                None => {
                    // The other project's page closes before this one opens.
                    self.open = None;
                    let project = p.project.clone();
                    match make(ctx, frame, &p) {
                        Ok(o) => {
                            self.open = Some(o);
                            Ok(())
                        }
                        Err(e) => {
                            self.failed = Some(project);
                            return vec![Event::Failed(e.to_string())];
                        }
                    }
                }
            };
            if let Err(e) = done {
                eprintln!("orchestra: preview: {e}");
            }
            self.open.as_mut().map(Open::events).unwrap_or_default()
        }
    }
}

/// No web view on this system.
#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use super::{Event, Placement};

    #[derive(Default)]
    pub struct Native;

    impl Native {
        pub fn sync(
            &mut self,
            _: &eframe::egui::Context,
            _: &eframe::Frame,
            _: Option<Placement>,
        ) -> Vec<Event> {
            vec![]
        }
    }
}

pub(super) use native::Native;

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Shown {
        ready: bool,
        b: Browser,
        sites: Vec<String>,
        sessions: Vec<Writable>,
        act: Option<Act>,
    }

    /// The screen of a project whose preview is `b`; the first frame only loads the fonts.
    fn shown(b: Browser, sites: &[&str], size: [f32; 2]) -> Harness<'static, Shown> {
        let mut h = Harness::builder().with_size(size).build_ui_state(
            |ui, s: &mut Shown| {
                if !s.ready {
                    crate::app::setup_fonts(ui.ctx());
                    s.ready = true;
                    return;
                }
                let data = Data {
                    project: "Site",
                    folder: "/tmp",
                    sites: &s.sites,
                    sessions: &s.sessions,
                    can_add: true,
                };
                if let Some(a) = screen(ui, &mut s.b, &data) {
                    s.act = Some(a);
                }
            },
            Shown {
                ready: false,
                b,
                sites: sites.iter().map(|s| s.to_string()).collect(),
                sessions: vec![],
                act: None,
            },
        );
        h.run_steps(3);
        h
    }

    fn at(address: &str) -> Browser {
        let mut b = Browser::default();
        b.show("p".into(), None, address.into());
        // No look for this computer's servers in the tests.
        b.looked = true;
        *b.found.lock_or_recover() = Some(vec![3000]);
        b
    }

    /// Waits for the server's state, asked on a thread.
    fn settle(h: &mut Harness<Shown>, label: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        while h.query_by_label(label).is_none() {
            assert!(Instant::now() < end, "« {label} » never shown");
            std::thread::sleep(Duration::from_millis(20));
            h.run_steps(1);
        }
    }

    #[test]
    fn without_an_address_it_offers_the_servers_found() {
        let mut h = shown(at(""), &[], [1100.0, 700.0]);
        h.get_by_label("Où est l'appli du projet ?");
        assert!(h.state().b.spot.is_none());
        h.get_by_label("localhost:3000").click();
        h.run_steps(2);
        assert_eq!(h.state().act, Some(Act::Open("3000".into())));
    }

    /// The page has its place while the server answers, none once it stops.
    #[test]
    fn the_page_shows_only_while_its_server_answers() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/", server.local_addr().unwrap().port());
        let mut h = shown(at(&url), &[], [1100.0, 700.0]);
        settle(&mut h, "Le serveur répond");
        if BUILT_IN {
            let (rect, zoom) = h.state().b.spot.expect("the page's place");
            assert!(rect.width() > 1000.0 && rect.height() > 450.0, "{rect:?}");
            // 1100 px of window: still a computer's page.
            assert!(zoom < 1.0, "{zoom}");
            // As a phone shows it: narrow, in its proportions.
            h.get_by_label("Téléphone").click();
            h.run_steps(3);
            let (phone, _) = h.state().b.spot.unwrap();
            assert!((phone.width() / phone.height() - 390.0 / 844.0).abs() < 0.01);
            assert!(
                rect.contains_rect(phone.shrink(1.0)),
                "{phone:?} in {rect:?}"
            );
        }
        drop(server);
        h.state_mut().b.watch.again();
        settle(&mut h, "Le serveur ne répond pas");
        assert!(h.state().b.spot.is_none());
        h.get_by_label("Ouvrir un terminal").click();
        h.run_steps(2);
        assert_eq!(h.state().act, Some(Act::Terminal));
    }

    fn picked() -> Picked {
        Picked {
            selector: "#menu > button.primary".into(),
            name: "button.primary".into(),
            html: "<button class=\"primary\">Envoyer</button>".into(),
            width: 120,
            height: 36,
            styles: vec![("color", "rgb(1, 2, 3)".into())],
        }
    }

    /// « Mode design »: the page makes room for a panel that describes the element clicked,
    /// beside it or, in a narrow window, under it.
    #[test]
    fn the_design_mode_shows_the_element_clicked() {
        if !BUILT_IN {
            return;
        }
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/", server.local_addr().unwrap().port());
        for size in [[1300.0, 700.0], [700.0, 700.0]] {
            let mut h = shown(at(&url), &[], size);
            settle(&mut h, "Le serveur répond");
            let (alone, _) = h.state().b.spot.unwrap();
            h.get_by_label("Mode design").click();
            h.run_steps(3);
            assert!(h.state_mut().b.placement(vec![], 1.0).unwrap().design);
            let (page, _) = h.state().b.spot.unwrap();
            let title = h.get_by_label("Élément choisi").rect();
            assert!(alone.contains_rect(page), "{page:?} in {alone:?}");
            assert!(!page.intersects(title), "{page:?} {title:?}");
            assert_eq!(title.top() > page.bottom(), size[0] < 1000.0);

            h.state_mut().b.receive(vec![Event::Picked(picked())]);
            h.run_steps(2);
            h.get_by_label("button.primary · 120×36");
            h.get_by_label("#menu > button.primary");
            h.get_by_label("rgb(1, 2, 3)");
            h.get_by_label("<button class=\"primary\">Envoyer</button>");

            h.get_by_label("Mode design").click();
            h.run_steps(3);
            assert!(h.query_by_label("Élément choisi").is_none());
            assert_eq!(h.state().b.spot.unwrap().0, alone);
            // Clicked just before the mode was left: too late.
            h.state_mut().b.receive(vec![Event::Picked(picked())]);
            assert_eq!(h.state().b.chosen, None);
        }
    }

    /// The element chosen goes to the session chosen, only while it can be written to and
    /// something is asked, or becomes a step.
    #[test]
    fn the_element_chosen_goes_to_the_ai_or_becomes_a_step() {
        if !BUILT_IN {
            return;
        }
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/", server.local_addr().unwrap().port());
        let mut h = shown(at(&url), &[], [1300.0, 700.0]);
        settle(&mut h, "Le serveur répond");
        h.state_mut().b.design = true;
        h.state_mut().b.receive(vec![Event::Picked(picked())]);
        let click = |h: &mut Harness<Shown>, label: &str| {
            h.run_steps(2);
            h.get_by_label(label).click();
            h.run_steps(24);
            h.state_mut().act.take()
        };
        // No session, then nothing asked: nothing goes.
        h.state_mut().b.wish = "Plus grand".into();
        assert_eq!(click(&mut h, "Envoyer à l'IA"), None);
        h.get_by_label("Aucune session en cours à qui l'envoyer.");
        assert_eq!(click(&mut h, "En faire une étape"), Some(Act::Step));
        let session = |run: &str, step: &str| Writable {
            run: run.into(),
            agent: "Claude Code",
            step: step.into(),
            write: Ok(()),
        };
        h.state_mut().sessions = vec![session("r1", "")];
        h.state_mut().b.wish = "  ".into();
        assert_eq!(click(&mut h, "Envoyer à Claude Code"), None);
        assert_eq!(click(&mut h, "En faire une étape"), None);

        h.state_mut().b.wish = "Plus grand".into();
        assert_eq!(
            click(&mut h, "Envoyer à Claude Code"),
            Some(Act::Tell("r1".into()))
        );
        // Several: the one chosen gets it.
        h.state_mut().sessions = vec![session("r1", "Accueil"), session("r2", "Menu")];
        click(&mut h, "Claude Code · Menu");
        assert_eq!(
            click(&mut h, "Envoyer à Claude Code"),
            Some(Act::Tell("r2".into()))
        );
        // It can't be written to: said, and nothing goes.
        h.state_mut().sessions[1].write = Err("En pause".into());
        assert_eq!(click(&mut h, "Envoyer à Claude Code"), None);
        h.get_by_label("En pause");

        // Refused, the wish stays; sent, the field is free.
        h.state_mut().b.done(Err("Réessaie".into()));
        assert_eq!(h.state().b.wish, "Plus grand");
        h.run_steps(2);
        h.get_by_label("Réessaie");
        h.state_mut().b.done(Ok("Envoyé"));
        assert!(h.state().b.wish.is_empty());
        h.run_steps(2);
        h.get_by_label("Envoyé");
    }

    /// The element chosen stays while its page does, reloaded or not, and goes with it.
    #[test]
    fn the_element_chosen_goes_with_its_page() {
        let mut b = at("http://localhost:3000/a");
        b.design = true;
        let to = |url: &str| Event::At {
            url: url.into(),
            back: true,
            forward: false,
        };
        b.receive(vec![Event::Picked(picked()), Event::Loading(true)]);
        b.receive(vec![to("http://localhost:3000/a#bas")]);
        assert_eq!(b.chosen, Some(picked()));
        b.receive(vec![to("http://localhost:3000/b")]);
        assert_eq!(b.chosen, None);
        b.receive(vec![Event::Picked(picked())]);
        b.go("http://localhost:3000/b");
        assert!(b.chosen.is_some());
        b.go("http://localhost:3000/c");
        assert_eq!((b.chosen.clone(), b.design), (None, true));
    }

    /// An address the page wanted, refused: said, with a way to allow its site.
    #[test]
    fn a_refused_address_is_said_and_can_be_allowed() {
        let mut h = shown(at(""), &[], [1100.0, 700.0]);
        let url = "https://demo.exemple.fr/a?b".to_string();
        h.state_mut().b.receive(vec![Event::Refused(url.clone())]);
        h.run_steps(2);
        h.get_by_label("Autoriser https://demo.exemple.fr").click();
        h.run_steps(2);
        assert_eq!(h.state().act, Some(Act::Declare(url)));
        // Out there without protection: it can't be allowed.
        let url = "http://exemple.fr/".to_string();
        h.state_mut().b.receive(vec![Event::Refused(url)]);
        h.run_steps(2);
        assert!(h.query_by_label("Autoriser http://exemple.fr").is_none());
        h.get_by_label("Fermer").click();
        h.run_steps(2);
        assert_eq!(h.state().b.note, None);
    }

    /// The address follows the page, but never replaces what the person is typing.
    #[test]
    fn the_address_follows_the_page() {
        let mut b = at("http://localhost:3000/");
        let to = |url: &str| Event::At {
            url: url.into(),
            back: true,
            forward: false,
        };
        b.receive(vec![to("http://localhost:3000/a")]);
        assert_eq!(b.typed, "http://localhost:3000/a");
        assert!(b.back && !b.forward);
        b.typed = "local".into();
        b.receive(vec![to("http://localhost:3000/b")]);
        assert_eq!(
            (b.typed.as_str(), b.address.as_str()),
            ("local", "http://localhost:3000/b")
        );
    }

    /// A page that goes from one server of this computer to another stays open meanwhile.
    #[test]
    fn a_page_that_changes_server_stays_open() {
        let one = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let two = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = |l: &std::net::TcpListener| {
            format!("http://127.0.0.1:{}/", l.local_addr().unwrap().port())
        };
        let mut h = shown(at(&url(&one)), &[], [1100.0, 700.0]);
        settle(&mut h, "Le serveur répond");
        h.state_mut().b.receive(vec![Event::At {
            url: url(&two),
            back: true,
            forward: false,
        }]);
        h.run_steps(1);
        assert_eq!(h.state().b.spot.is_some(), BUILT_IN);
        assert_eq!(h.state().b.typed, url(&two));
    }

    /// An outside address opens only once its site is allowed, and closes with it.
    #[test]
    fn a_site_is_allowed_then_removed() {
        let mut b = at("http://localhost:3000/");
        let mut p = Preview {
            address: "http://localhost:3000/".into(),
            sites: vec![],
        };
        let url = "https://demo.exemple.fr/a".to_string();
        assert!(!b.open("demo.exemple.fr/a".into(), &mut p));
        assert_eq!(b.note, Some(Note::Outside(url.clone())));
        assert_eq!(p.address, "http://localhost:3000/");
        assert!(b.asks.is_empty());

        assert!(b.declare(url.clone(), &mut p));
        assert_eq!(p.sites, ["https://demo.exemple.fr"]);
        assert_eq!((&p.address, &b.address), (&url, &url));
        assert_eq!((b.note.clone(), b.asks.clone()), (None, vec![Ask::Go(url)]));

        b.forget("https://demo.exemple.fr", &mut p);
        assert!(p.sites.is_empty() && p.address.is_empty());
        assert!(b.address.is_empty() && b.asks.is_empty());

        // No page: nothing opens, nothing is kept.
        assert!(!b.open("deux mots".into(), &mut p));
        assert_eq!(b.note, Some(Note::Unreadable("deux mots".into())));
        assert_eq!(p, Preview::default());
    }

    /// egui's zoom counts in the web view's place; without a place, there is no web view, and
    /// what was asked of the page is forgotten.
    #[test]
    fn the_placement_is_in_the_window_s_points() {
        let mut b = at("http://localhost:3000/");
        b.asks.push(Ask::Reload);
        assert_eq!(b.placement(vec![], 1.0), None);
        let r = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0));
        b.spot = Some((r, 0.5));
        b.covered = true;
        let p = b.placement(vec![], 1.25).unwrap();
        assert_eq!(p.rect.min, egui::pos2(125.0, 62.5));
        assert_eq!(p.rect.size(), egui::vec2(500.0, 375.0));
        assert!(!p.visible && p.asks.is_empty() && p.zoom == 0.5);
    }

    /// A window over the page hides it; one beside it, or a tooltip, doesn't.
    #[test]
    fn a_window_over_the_page_hides_it() {
        let page = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 200.0));
        let over = |order: egui::Order, x: f32| {
            let ctx = egui::Context::default();
            for _ in 0..2 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    egui::Area::new(egui::Id::unique("test"))
                        .order(order)
                        .fixed_pos(egui::pos2(x, 150.0))
                        .show(ui.ctx(), |ui| {
                            ui.allocate_space(egui::vec2(50.0, 50.0));
                        });
                });
                out.textures_delta.clear();
            }
            covered(&ctx, page)
        };
        assert!(over(egui::Order::Foreground, 150.0));
        assert!(over(egui::Order::Middle, 80.0));
        assert!(!over(egui::Order::Foreground, 400.0));
        assert!(!over(egui::Order::Tooltip, 150.0));
    }
}
