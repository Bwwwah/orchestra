//! « Inviter »: the one way to bring someone in, and to join someone. In a team space the
//! invitation comes from its server; anywhere else this computer hosts live. Either way the
//! person gets one link, which the other pastes in « Rejoindre » (see invite.rs).

use super::*;
use crate::invite::{self, Invitation};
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

/// A new live code. Nobody types it (it travels in the link), so it can be long.
pub(super) fn new_code() -> String {
    crate::identity::random_hex(16)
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
                        "La personne verra toutes les pages de cet espace. Le lien ne sert qu'une fois.",
                        "The person will see every page of this space. The link works once."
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
                ui.add_enabled_ui(connected, |ui| {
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
                    self.admin_open = true;
                    self.send_admin(AdminOp::List);
                    ui.close();
                }
            }
            Way::TeamMember => {
                ui.label(RichText::new(crate::tr!("Inviter", "Invite")).strong());
                note(
                    ui,
                    crate::tr!(
                        "Dans cet espace d'équipe, seul un administrateur peut inviter.",
                        "In this team space, only an administrator can invite."
                    ),
                    t.tertiary,
                );
            }
            way => self.live_invite_menu(ui, cur, way == Way::Guest, actions),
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
            if primary(ui, label).clicked() {
                self.invite_to_project(&pid);
                ui.close();
            }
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
            if ui.button(crate::tr!("Réglages…", "Settings…")).clicked() {
                self.open_settings(SettingsTab::Collab);
                ui.close();
            }
        });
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

    pub(super) fn copy_live_invitation(&mut self, address: &str) {
        let link = invite::live_link(address, self.ws.settings.collab.live_code.trim());
        self.ctx.copy_text(link);
        self.ack(crate::tr!(
            "Lien d'invitation copié : l'autre personne le colle dans « Rejoindre » (menu des espaces). Gardez Orchestra ouvert.",
            "Invitation link copied: the other person pastes it in “Join” (spaces menu). Keep Orchestra open."
        ));
    }

    /// Join what a pasted link invites to: a team server becomes a space of its own; a live
    /// invitation is joined from « Mon espace ».
    pub(super) fn join_invitation(&mut self, invitation: Invitation) {
        match invitation {
            Invitation::Team { url, token } => {
                let mut list = space::load();
                let id = list.add(
                    crate::tr!("Espace d'équipe", "Team space"),
                    space::SpaceKind::Server { url, invite: token },
                );
                match space::save(&list) {
                    Ok(()) => self.switch_space(&id),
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
        for role in ["member", "reader", ""] {
            assert_eq!(way(Some(role), true, true), Way::TeamMember, "{role}");
        }
    }
}
