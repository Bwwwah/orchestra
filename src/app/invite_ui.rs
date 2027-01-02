//! « Inviter »: the one way to bring someone in, and to join someone. In a team space the
//! invitation comes from its server; anywhere else this computer hosts live. Either way the
//! person gets one link, which the other pastes in « Rejoindre » (see invite.rs).

use super::*;
use crate::invite::{self, Invitation};
use crate::model::CollabSettings;
use crate::space::{self, LOCAL};
use crate::team::{AdminOp, Role};

/// What « Inviter » can do from here.
#[derive(Debug, PartialEq)]
enum Way {
    /// A team space whose server takes this person's invitations (they administer it).
    TeamAdmin { connected: bool },
    /// A team space where someone else invites.
    TeamMember,
    /// This computer joined someone's live sharing: only they can invite.
    Guest,
    /// This computer hosts, or will as soon as the person invites.
    Host,
}

/// `team_role`: the person's role in a team space, None outside one. `joined`: the live
/// connection running is one made to another computer.
fn way(team_role: Option<&str>, connected: bool, joined: bool) -> Way {
    match team_role {
        Some(r) if Role::from_key(r) == Some(Role::Admin) => Way::TeamAdmin { connected },
        Some(_) => Way::TeamMember,
        None if joined => Way::Guest,
        None => Way::Host,
    }
}

/// The popup holding the « Inviter » menu: it stays open while the person chooses and types
/// in it; its buttons close it themselves.
pub(super) fn popup(resp: &egui::Response) -> egui::Popup<'_> {
    egui::Popup::menu(resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// The port this computer hosts on.
pub(super) fn host_port(c: &CollabSettings) -> u16 {
    if c.live_port == 0 {
        crate::live::DEFAULT_PORT
    } else {
        c.live_port
    }
}

/// The address the invitation link holds: `local`, the one on the local network, or the one
/// that leads here from afar, with the same port unless the person typed another. None while
/// the person invited is away and that address is missing or unusable.
fn invite_address(c: &CollabSettings, local: &str) -> Option<String> {
    if !c.live_remote {
        return Some(local.to_string());
    }
    let port = local
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse().ok())
        .unwrap_or_else(|| host_port(c));
    invite::remote_address(&c.live_remote_address, port)
}

/// The address a team invitation holds. `url`: where this computer reaches the space's
/// server; `hosted`: the port it serves that space on itself, when it does. Then `url` only
/// works here: the link gets this computer's address on the local network (`ip`), or the one
/// typed for afar. None while that one is missing or unusable.
fn team_invite_base(
    c: &CollabSettings,
    url: &str,
    hosted: Option<u16>,
    ip: &str,
) -> Option<String> {
    match hosted {
        Some(port) => invite_address(c, &format!("{ip}:{port}")).map(|a| format!("ws://{a}")),
        None => Some(url.to_string()),
    }
}

/// A new live code. Nobody types it (it travels in the link), so it can be long.
pub(super) fn new_code() -> String {
    crate::identity::random_hex(16)
}

/// The invitation just made, shown until the person closes its window.
pub(super) struct InviteCard {
    /// What the other pastes in « Rejoindre ».
    link: String,
    /// Where the link leads, as it holds it.
    address: String,
    /// The code that opens a team space's link, to give apart (empty: the link needs none).
    code: String,
    kind: CardKind,
    /// The link was put on the clipboard again from the window.
    copied_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CardKind {
    /// This computer hosts live; `remote`: the person invited is away.
    Live { remote: bool },
    /// A team space: the link works once.
    Team,
}

impl InviteCard {
    fn new(link: String, address: impl Into<String>, kind: CardKind) -> Self {
        InviteCard {
            link,
            address: address.into(),
            code: String::new(),
            kind,
            copied_again: false,
        }
    }
}

/// The black squares of `qr` as horizontal runs (column, row, length): fewer shapes to paint,
/// and no seam between two neighbours of a line.
fn dark_runs(qr: &qrcodegen::QrCode) -> Vec<(i32, i32, i32)> {
    let mut runs = vec![];
    for y in 0..qr.size() {
        let mut x = 0;
        while x < qr.size() {
            if !qr.get_module(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            // Past the edge, `get_module` says light: the run ends there.
            while qr.get_module(x, y) {
                x += 1;
            }
            runs.push((start, y, x - start));
        }
    }
    runs
}

/// Paint `link` as a QR code about `side` points wide: black on white whatever the theme,
/// with the white margin readers expect. False (nothing painted) when it doesn't fit in one.
fn qr_code(ui: &mut egui::Ui, link: &str, side: f32) -> bool {
    let Ok(qr) = qrcodegen::QrCode::encode_text(link, qrcodegen::QrCodeEcc::Medium) else {
        return false;
    };
    const MARGIN: i32 = 4;
    let count = (qr.size() + 2 * MARGIN) as f32;
    // A whole number of screen pixels per square keeps the edges sharp.
    let ppp = ui.ctx().pixels_per_point();
    let module = (side * ppp / count).floor().max(1.0) / ppp;
    let (rect, resp) =
        ui.allocate_exact_size(egui::Vec2::splat(module * count), egui::Sense::hover());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Image,
            true,
            crate::tr!("QR code de l'invitation", "Invitation QR code"),
        )
    });
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::WHITE);
    let snap = |v: f32| (v * ppp).round() / ppp;
    let origin = egui::pos2(snap(rect.min.x), snap(rect.min.y));
    for (x, y, len) in dark_runs(&qr) {
        let min = origin + egui::vec2((x + MARGIN) as f32, (y + MARGIN) as f32) * module;
        painter.rect_filled(
            egui::Rect::from_min_size(min, egui::vec2(len as f32 * module, module)),
            0.0,
            Color32::BLACK,
        );
    }
    true
}

/// The inside of the invitation window. True once the person asks to close it.
fn invite_card_ui(ui: &mut egui::Ui, card: &mut InviteCard) -> bool {
    let t = tone(ui.visuals().dark_mode);
    ui.heading(crate::tr!("Invitation", "Invitation"));
    let how = match card.kind {
        CardKind::Live { remote: false } => crate::tr!(
            "Sur le même réseau. L'autre personne colle ce lien dans « Rejoindre » (menu des espaces). Gardez Orchestra ouvert.",
            "On the same network. The other person pastes this link in “Join” (spaces menu). Keep Orchestra open."
        ),
        CardKind::Live { remote: true } => crate::tr!(
            "À distance. L'autre personne colle ce lien dans « Rejoindre » (menu des espaces). Gardez Orchestra ouvert.",
            "Away. The other person pastes this link in “Join” (spaces menu). Keep Orchestra open."
        ),
        CardKind::Team => crate::tr!(
            "L'autre personne colle ce lien dans « Rejoindre » (menu des espaces), puis tape le code. Il ne sert qu'une fois, pendant 24 h.",
            "The other person pastes this link in “Join” (spaces menu), then types the code. It works once, for 24 hours."
        ),
    };
    note(ui, how, t.secondary);
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        if qr_code(ui, &card.link, 240.0) {
            note(
                ui,
                crate::tr!(
                    "Le QR code contient le même lien : ne le montrez qu'à la personne invitée.",
                    "The QR code holds the same link: show it only to the person you invite."
                ),
                t.tertiary,
            );
        }
    });
    ui.add_space(6.0);
    let address = &card.address;
    note(
        ui,
        crate::trf!("Adresse : {address}", "Address: {address}"),
        t.secondary,
    );
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(&card.link).monospace().size(12.0)).wrap());
        });
    if !card.code.is_empty() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(crate::tr!("Code :", "Code:"));
            ui.add(egui::Label::new(RichText::new(&card.code).monospace().strong()));
            if ui.button(crate::tr!("Copier le code", "Copy the code")).clicked() {
                ui.ctx().copy_text(card.code.clone());
            }
        });
        note(
            ui,
            crate::tr!(
                "Le lien est chiffré : il ne s'ouvre qu'avec ce code. Donnez-le autrement que le lien, par exemple de vive voix.",
                "The link is encrypted: it only opens with this code. Give it another way than the link, for example by voice."
            ),
            t.tertiary,
        );
    }
    ui.add_space(6.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if primary(ui, crate::tr!("Copier", "Copy")).clicked() {
            ui.ctx().copy_text(card.link.clone());
            card.copied_again = true;
        }
        close = ui.button(crate::tr!("Fermer", "Close")).clicked();
        let state = if card.copied_again {
            crate::tr!("Copié.", "Copied.")
        } else {
            crate::tr!("Lien déjà copié.", "Link already copied.")
        };
        note(ui, state, t.tertiary);
    });
    close
}

fn note(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.label(RichText::new(text.into()).size(12.5).color(color));
}

fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(super::style::BLUE))
}

impl NotesApp {
    /// The « Inviter » menu of page `cur`.
    pub(super) fn invite_menu(&mut self, ui: &mut egui::Ui, cur: &str, actions: &mut Vec<Action>) {
        let t = tone(ui.visuals().dark_mode);
        ui.set_min_width(300.0);
        ui.set_max_width(320.0);
        let here = space::current();
        let team_role = here.server().map(|_| here.role.as_str());
        let status = self.live.as_ref().map(|l| l.status());
        let joined = status.as_ref().is_some_and(|s| !s.hosting);
        let connected = status.as_ref().is_some_and(|s| s.connected);
        match way(team_role, connected, joined) {
            Way::TeamAdmin { connected } => {
                let name = self.space_name();
                ui.label(
                    RichText::new(crate::trf!(
                        "Inviter dans « {name} »",
                        "Invite to « {name} »"
                    ))
                    .strong(),
                );
                note(
                    ui,
                    crate::tr!(
                        "La personne verra toutes les pages de cet espace. Le lien est chiffré et ne sert qu'une fois, pendant 24 h.",
                        "The person will see every page of this space. The link is encrypted and works once, for 24 hours."
                    ),
                    t.tertiary,
                );
                if !connected {
                    note(
                        ui,
                        crate::tr!(
                            "Pas relié au serveur de l'espace pour l'instant.",
                            "Not connected to the space's server for now."
                        ),
                        super::style::ORANGE,
                    );
                }
                // Served from here: the link needs an address that leads here.
                let ready = match self.hosted_port() {
                    Some(port) => self.where_choice(ui, port, false),
                    None => true,
                };
                ui.add_enabled_ui(connected && ready, |ui| {
                    if primary(
                        ui,
                        crate::tr!("Copier une invitation", "Copy an invitation"),
                    )
                    .clicked()
                    {
                        // Copied when the server answers (live_ui::live_tick).
                        self.send_admin(AdminOp::Invite { role: Role::Member });
                        ui.close();
                    }
                });
                ui.separator();
                if ui
                    .button(crate::tr!("Gérer les membres…", "Manage members…"))
                    .clicked()
                {
                    self.see_members(cur);
                    ui.close();
                }
            }
            Way::TeamMember => {
                ui.label(RichText::new(crate::tr!("Inviter", "Invite")).strong());
                note(
                    ui,
                    crate::tr!(
                        "Dans cet espace d'équipe, seul un manager peut inviter.",
                        "In this team space, only a manager can invite."
                    ),
                    t.tertiary,
                );
                let see = crate::tr!("Voir les membres", "See the members");
                if self.ws.project_of(cur).is_some() && ui.button(see).clicked() {
                    self.see_members(cur);
                    ui.close();
                }
            }
            way => self.live_invite_menu(ui, cur, way == Way::Guest, actions),
        }
    }

    /// The members of the space: in the settings of the project of page `cur`, else in the
    /// space's administration window.
    fn see_members(&mut self, cur: &str) {
        if let Some(id) = self.ws.project_of(cur).map(|p| p.id.clone()) {
            self.open_project_members(id);
        } else {
            self.admin_open = true;
            self.send_admin(AdminOp::List);
        }
    }

    /// Outside a team space: the page's project goes to whoever has this computer's link.
    fn live_invite_menu(
        &mut self,
        ui: &mut egui::Ui,
        cur: &str,
        guest: bool,
        actions: &mut Vec<Action>,
    ) {
        let t = tone(ui.visuals().dark_mode);
        let project = self.ws.project_of(cur).map(|p| {
            (
                p.id.clone(),
                p.display_title(),
                p.project.as_ref().is_some_and(|x| x.shared),
            )
        });
        let Some((pid, title, shared)) = project else {
            ui.label(
                RichText::new(crate::tr!("Cette page est privée", "This page is private")).strong(),
            );
            note(
                ui,
                crate::tr!(
                    "Seuls les projets partagés quittent cette machine. Rangez la page dans un projet, puis invitez depuis ce projet.",
                    "Only shared projects leave this computer. Put the page in a project, then invite from that project."
                ),
                t.tertiary,
            );
            return;
        };
        ui.label(
            RichText::new(crate::trf!(
                "Inviter dans « {title} »",
                "Invite to « {title} »"
            ))
            .strong(),
        );
        ui.add_space(2.0);
        if shared {
            note(
                ui,
                crate::tr!(
                    "Partagé : le projet, ses pages et sa discussion partent chez les personnes reliées.",
                    "Shared: the project, its pages and its discussion go to the people connected."
                ),
                super::style::GREEN,
            );
        } else {
            note(
                ui,
                crate::tr!(
                    "Privé pour l'instant : rien ne quitte cette machine.",
                    "Private for now: nothing leaves this computer."
                ),
                t.tertiary,
            );
        }
        // The link opens every shared project, not only this one.
        let others = self
            .ws
            .projects()
            .iter()
            .filter(|p| p.id != pid && p.project.as_ref().is_some_and(|x| x.shared))
            .count();
        if others > 0 {
            note(
                ui,
                crate::trf!(
                    "Ces personnes voient aussi vos autres projets partagés ({others}).",
                    "These people also see your other shared projects ({others})."
                ),
                super::style::ORANGE,
            );
        }
        let line = self.live_line();
        if guest {
            note(
                ui,
                crate::tr!(
                    "Seule la personne que vous avez rejointe peut inviter.",
                    "Only the person you joined can invite."
                ),
                t.tertiary,
            );
            if !shared
                && primary(
                    ui,
                    crate::tr!("Partager avec l'équipe", "Share with the team"),
                )
                .clicked()
            {
                self.set_project_shared(&pid, true);
                ui.close();
            }
        } else {
            let label = if shared {
                crate::tr!("Copier le lien d'invitation", "Copy the invitation link")
            } else {
                crate::tr!(
                    "Partager et copier le lien d'invitation",
                    "Share and copy the invitation link"
                )
            };
            let port = host_port(&self.ws.settings.collab);
            let ready = self.where_choice(ui, port, true);
            ui.add_enabled_ui(ready, |ui| {
                if primary(ui, label).clicked() {
                    self.invite_to_project(&pid);
                    ui.close();
                }
            });
        }
        if shared {
            ui.horizontal(|ui| {
                if ui
                    .button(crate::tr!("Rendre privé", "Make private"))
                    .on_hover_text(crate::tr!(
                        "Le projet ne part plus chez les autres ; ils gardent leur copie.",
                        "The project no longer goes to the others; they keep their copy."
                    ))
                    .clicked()
                {
                    self.set_project_shared(&pid, false);
                    ui.close();
                }
                if ui
                    .button(crate::tr!("Garder une copie locale", "Keep a local copy"))
                    .clicked()
                {
                    actions.push(Action::LocalCopy(pid.clone()));
                    ui.close();
                }
            });
        }
        ui.separator();
        note(ui, line, t.secondary);
        ui.horizontal(|ui| {
            if self.live.is_some() {
                if ui
                    .button(crate::tr!("Arrêter", "Stop"))
                    .on_hover_text(crate::tr!(
                        "Plus rien n'est envoyé ni reçu ; chacun garde sa copie.",
                        "Nothing more is sent or received; everyone keeps their copy."
                    ))
                    .clicked()
                {
                    self.stop_live();
                    ui.close();
                }
            } else if self.can_resume_live()
                && ui.button(crate::tr!("Reprendre", "Resume")).clicked()
            {
                self.start_live();
                ui.close();
            }
            if ui.button(crate::tr!("Paramètres…", "Settings…")).clicked() {
                self.open_settings(SettingsTab::Collab);
                ui.close();
            }
        });
    }

    /// Same network or away: which address the link will hold, to reach `port` here. True
    /// once a link can be made. `encrypted`: the live sharing is; the team server run here
    /// isn't, so away it is only advised over a private network.
    pub(super) fn where_choice(&mut self, ui: &mut egui::Ui, port: u16, encrypted: bool) -> bool {
        let t = tone(ui.visuals().dark_mode);
        let c = &mut self.ws.settings.collab;
        let mut changed = false;
        ui.add_space(4.0);
        note(
            ui,
            crate::tr!("La personne invitée est :", "The person you invite is:"),
            t.secondary,
        );
        ui.horizontal(|ui| {
            for (remote, label) in [
                (
                    false,
                    crate::tr!("Sur le même réseau", "On the same network"),
                ),
                (true, crate::tr!("À distance", "Away")),
            ] {
                changed |= ui
                    .selectable_value(&mut c.live_remote, remote, label)
                    .changed();
            }
        });
        if c.live_remote {
            let how = if encrypted {
                crate::trf!(
                    "Il faut une adresse qui mène à cet ordinateur : son adresse Tailscale, ZeroTier ou WireGuard (la personne rejoint ce réseau privé), ou celle de votre box avec le port {port} redirigé ici, ou celle d'un tunnel TCP.",
                    "You need an address that leads to this computer: its Tailscale, ZeroTier or WireGuard address (the person joins that private network), or your router's with port {port} forwarded here, or a TCP tunnel's."
                )
            } else {
                crate::trf!(
                    "Il faut l'adresse Tailscale, ZeroTier ou WireGuard de cet ordinateur (port {port}), et que la personne rejoigne ce réseau privé : ce serveur ne chiffre pas la connexion.",
                    "You need this computer's Tailscale, ZeroTier or WireGuard address (port {port}), and the person must join that private network: this server doesn't encrypt the connection."
                )
            };
            note(ui, how, t.tertiary);
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut c.live_remote_address)
                        .hint_text(crate::tr!("ex. 100.101.102.103", "e.g. 100.101.102.103"))
                        .desired_width(f32::INFINITY),
                )
                .changed();
        } else {
            note(
                ui,
                crate::tr!(
                    "Même maison, même bureau : rien à régler.",
                    "Same home, same office: nothing to set up."
                ),
                t.tertiary,
            );
        }
        let usable =
            !c.live_remote || invite::remote_address(&c.live_remote_address, port).is_some();
        if !usable && !c.live_remote_address.trim().is_empty() {
            note(
                ui,
                crate::tr!(
                    "Adresse non reconnue. Un nom ou une adresse IP, avec ou sans « :port », sans « https:// ».",
                    "Address not recognized. A name or an IP address, with or without “:port”, without “https://”."
                ),
                super::style::ORANGE,
            );
        }
        if changed {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        ui.add_space(2.0);
        usable
    }

    /// Where the live sharing stands, in one line.
    pub(super) fn live_line(&self) -> String {
        let Some(l) = &self.live else {
            return crate::tr!("Partage arrêté.", "Sharing stopped.").to_string();
        };
        let s = l.status();
        let n = self.peers.len();
        let who = if n == 0 {
            crate::tr!("personne de connecté", "nobody connected").to_string()
        } else if crate::i18n::en() {
            format!("{n} connected")
        } else {
            format!("{n} connecté{}", crate::i18n::plural(n))
        };
        let address = s.address;
        if s.hosting {
            crate::trf!(
                "Hébergé sur cet ordinateur ({address}) · {who}",
                "Hosted on this computer ({address}) · {who}"
            )
        } else if s.connected {
            crate::trf!(
                "Relié à {address} · {who}",
                "Connected to {address} · {who}"
            )
        } else {
            match s.error {
                Some(e) => crate::trf!(
                    "En attente de {address} : {e}",
                    "Waiting for {address}: {e}"
                ),
                None => crate::trf!("Connexion à {address}…", "Connecting to {address}…"),
            }
        }
    }

    /// The live sharing was set up once (hosting or joined) and can start again as it was.
    pub(super) fn can_resume_live(&self) -> bool {
        let c = &self.ws.settings.collab;
        c.connector == ConnectorKind::Live && (c.live_host || !c.live_address.trim().is_empty())
    }

    /// Start hosting if not already, share project `pid`, and copy the link to send.
    fn invite_to_project(&mut self, pid: &str) {
        if !self.live.as_ref().is_some_and(|l| l.status().hosting) {
            let c = &mut self.ws.settings.collab;
            // After joining someone, the code kept is theirs: whoever holds their link
            // must not get in here.
            if !c.live_host {
                c.live_code = new_code();
            }
            c.connector = ConnectorKind::Live;
            c.live_host = true;
            self.start_live();
        }
        // Not hosting: `start_live` said why, and the project stays as it was.
        let Some(status) = self.live.as_ref().map(|l| l.status()) else {
            return;
        };
        if !self
            .ws
            .page(pid)
            .and_then(|p| p.project.as_ref())
            .is_some_and(|x| x.shared)
        {
            self.set_project_shared(pid, true);
        }
        self.copy_live_invitation(&status.address);
    }

    /// Copy the link to send; `local` is where this computer hosts on the local network.
    pub(super) fn copy_live_invitation(&mut self, local: &str) {
        let c = &self.ws.settings.collab;
        let Some(address) = invite_address(c, local) else {
            self.fail(crate::tr!(
                "Lien non copié : dans « Inviter », indiquez l'adresse qui mène à cet ordinateur à distance, ou choisissez « Sur le même réseau ».",
                "Link not copied: in “Invite”, enter the address that leads to this computer from afar, or choose “On the same network”."
            ));
            return;
        };
        let link = invite::live_link(&address, c.live_code.trim());
        let remote = c.live_remote;
        self.show_invitation(InviteCard::new(link, address, CardKind::Live { remote }));
    }

    /// Copy the new invitation and show it, with its QR code.
    fn show_invitation(&mut self, card: InviteCard) {
        self.ctx.copy_text(card.link.clone());
        self.invite_card = Some(card);
    }

    /// The window of the invitation just made, above the one it was made from.
    pub(super) fn invite_card_window(&mut self, ctx: &egui::Context) {
        let Some(card) = &mut self.invite_card else {
            return;
        };
        let resp = egui::Modal::new(egui::Id::unique("invitation-card")).show(ctx, |ui| {
            ui.set_width(380.0);
            invite_card_ui(ui, card)
        });
        if resp.inner || resp.should_close() {
            self.invite_card = None;
        }
    }

    /// Copy a team space's new invitation (`token`), its server reached from here at `url`.
    pub(super) fn copy_team_invitation(&mut self, url: &str, token: &str) {
        let c = &self.ws.settings.collab;
        let Some(base) = team_invite_base(c, url, self.hosted_port(), &crate::live::local_ip())
        else {
            self.fail(crate::tr!(
                "Lien non copié : dans « Inviter », indiquez l'adresse qui mène à cet ordinateur à distance, ou choisissez « Sur le même réseau ».",
                "Link not copied: in “Invite”, enter the address that leads to this computer from afar, or choose “On the same network”."
            ));
            return;
        };
        let code = invite::new_code();
        let Some(link) = invite::seal(&format!("{base}/?invitation={token}"), &code) else {
            self.fail(crate::tr!(
                "Invitation non créée : le lien n'a pas pu être chiffré.",
                "Invitation not created: the link couldn't be encrypted."
            ));
            return;
        };
        let address = base
            .split_once("://")
            .map_or(base.as_str(), |(_, a)| a)
            .to_string();
        let mut card = InviteCard::new(link, address, CardKind::Team);
        card.code = code;
        self.show_invitation(card);
    }

    /// Join what a pasted link invites to: a team server becomes a space of its own; a live
    /// invitation is joined from « Mon espace ».
    pub(super) fn join_invitation(&mut self, invitation: Invitation) {
        match invitation {
            // Opened with its code before it comes here (`join_form`).
            Invitation::Sealed(_) => {}
            Invitation::Team { url, token } => {
                let name = crate::tr!("Espace d'équipe", "Team space");
                let kind = space::SpaceKind::Server { url, invite: token };
                match space::edit(|l| l.add(name, kind)) {
                    Ok(id) => self.switch_space(&id),
                    Err(e) => self.fail(crate::trf!(
                        "Espace non ajouté : {e}",
                        "Space not added: {e}"
                    )),
                }
            }
            Invitation::Live { address, code } => {
                self.switch_space(LOCAL);
                if crate::store::space_id() != LOCAL {
                    return; // refused (an AI at work): said by `switch_space`
                }
                let c = &mut self.ws.settings.collab;
                c.connector = ConnectorKind::Live;
                c.live_host = false;
                c.live_address = address.clone();
                c.live_code = code;
                self.dirty_since.get_or_insert_with(Instant::now);
                self.start_live();
                self.info(crate::trf!(
                    "Connexion à {address}… Les projets partagés arrivent dans « Mon espace ».",
                    "Connecting to {address}… The shared projects arrive in “My workspace”."
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_holds_the_address_of_the_choice_made() {
        let local = "192.168.1.20:7900";
        let mut c = CollabSettings {
            live_remote_address: "100.101.102.103".into(),
            ..Default::default()
        };
        // Same network: the address typed for afar is kept, not used.
        assert_eq!(invite_address(&c, local).as_deref(), Some(local));
        c.live_remote = true;
        assert_eq!(
            invite_address(&c, local).as_deref(),
            Some("100.101.102.103:7900")
        );
        c.live_remote_address = "0.tcp.ngrok.io:15432".into();
        assert_eq!(
            invite_address(&c, local).as_deref(),
            Some("0.tcp.ngrok.io:15432")
        );
        // Away with nothing usable: no link rather than one that only works here.
        for typed in ["", "https://exemple.net"] {
            c.live_remote_address = typed.into();
            assert_eq!(invite_address(&c, local), None, "{typed}");
        }
    }

    #[test]
    fn a_team_link_never_holds_the_address_only_the_host_reaches() {
        let mut c = CollabSettings::default();
        let own = "ws://127.0.0.1:7879";
        let base =
            |c: &CollabSettings, url, hosted| team_invite_base(c, url, hosted, "192.168.1.20");
        assert_eq!(
            base(&c, own, Some(7879)).as_deref(),
            Some("ws://192.168.1.20:7879")
        );
        // Someone else's server: its address as it is.
        assert_eq!(
            base(&c, "wss://equipe.example", None).as_deref(),
            Some("wss://equipe.example")
        );
        c.live_remote = true;
        assert_eq!(base(&c, own, Some(7879)), None);
        c.live_remote_address = "100.101.102.103".into();
        let link = base(&c, own, Some(7879)).unwrap();
        assert_eq!(link, "ws://100.101.102.103:7879");
        // What the other pastes reads as a team invitation.
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            crate::team::parse_invitation(&format!("{link}/?invitation={token}")),
            Some((link, token.into()))
        );
    }

    #[test]
    fn the_runs_painted_are_exactly_the_black_squares() {
        let link = invite::live_link("192.168.1.20:7878", &new_code());
        let qr = qrcodegen::QrCode::encode_text(&link, qrcodegen::QrCodeEcc::Medium).unwrap();
        let mut painted = std::collections::HashSet::new();
        for (x, y, len) in dark_runs(&qr) {
            for i in x..x + len {
                assert!(painted.insert((i, y)), "painted twice");
            }
            // A run stops only at a light square or at the edge.
            assert!(!qr.get_module(x - 1, y) && !qr.get_module(x + len, y));
        }
        for y in 0..qr.size() {
            for x in 0..qr.size() {
                assert_eq!(painted.contains(&(x, y)), qr.get_module(x, y), "{x} {y}");
            }
        }
    }

    #[test]
    fn the_invitation_window_shows_the_link_its_qr_code_and_copies_it() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let link = "orchestra://invitation/192.168.1.20:7878?code=abc";
        let card = InviteCard::new(
            link.into(),
            "192.168.1.20:7878",
            CardKind::Live { remote: false },
        );
        let mut h = Harness::builder().with_size([420.0, 640.0]).build_ui_state(
            |ui, s: &mut (InviteCard, bool)| s.1 |= invite_card_ui(ui, &mut s.0),
            (card, false),
        );
        h.run();
        h.get_by_label(link);
        h.get_by_label(crate::tr!("QR code de l'invitation", "Invitation QR code"));
        h.get_by_label(crate::tr!("Copier", "Copy")).click();
        h.step();
        assert!(
            h.output()
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == link))
        );
        h.run();
        assert!(h.state().0.copied_again && !h.state().1);
        h.get_by_label(crate::tr!("Fermer", "Close")).click();
        h.run();
        assert!(h.state().1);
    }

    #[test]
    fn a_team_invitation_shows_its_code_apart_from_the_link() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut card = InviteCard::new("orchestra://equipe/abc".into(), "a:1", CardKind::Team);
        card.code = "3f9a-1c07-b2e4-88d1".into();
        let mut h = Harness::builder().with_size([420.0, 720.0]).build_ui_state(
            |ui, s: &mut (InviteCard, bool)| s.1 |= invite_card_ui(ui, &mut s.0),
            (card, false),
        );
        h.run();
        h.get_by_label("3f9a-1c07-b2e4-88d1");
        h.get_by_label(crate::tr!("Copier le code", "Copy the code")).click();
        h.step();
        let copied = |h: &Harness<(InviteCard, bool)>, text: &str| {
            let sent = &h.output().platform_output.commands;
            sent.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == text))
        };
        assert!(copied(&h, "3f9a-1c07-b2e4-88d1"));
    }

    #[test]
    fn invite_does_what_the_place_allows() {
        assert_eq!(way(None, false, false), Way::Host);
        assert_eq!(way(None, true, false), Way::Host);
        assert_eq!(way(None, true, true), Way::Guest);
        assert_eq!(
            way(Some("admin"), true, true),
            Way::TeamAdmin { connected: true }
        );
        assert_eq!(
            way(Some("admin"), false, false),
            Way::TeamAdmin { connected: false }
        );
        // A member, a reader, and a role not yet told by the server.
        for role in ["member", "security", "reader", ""] {
            assert_eq!(way(Some(role), true, true), Way::TeamMember, "{role}");
        }
    }
}
