//! Settings › Équipe › Collaboration: the person's name, inviting and joining, the live
//! sharing and the team space server.

use super::*;

impl NotesApp {
    pub(super) fn tab_collab(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Collaboration", "Collaboration"),
            crate::tr!(
                "Votre propre branchement, sans serveur imposé",
                "Your own connection, no server imposed"
            ),
            t,
        );
        section(ui, crate::tr!("Vous", "You"), t, l);
        row(
            ui,
            crate::tr!("Votre nom", "Your name"),
            crate::tr!(
                "Vu par les autres à côté des pages que vous regardez.",
                "Seen by the others next to the pages you are looking at."
            ),
            t,
            |ui| {
                ui.add(field(
                    &mut self.ws.settings.collab.author,
                    crate::tr!("ex. Camille", "e.g. Camille"),
                    220.0,
                    t,
                    l,
                ));
            },
        );
        section(ui, crate::tr!("Partage", "Sharing"), t, l);
        let here = crate::space::current();
        let team_admin = here.server().is_some()
            && crate::team::Role::from_key(&here.role) == Some(crate::team::Role::Admin);
        let (mut invite, mut join) = (false, false);
        if here.server().is_none() || team_admin {
            let (desc, label) = if team_admin {
                (
                    crate::tr!(
                        "Dans cet espace d'équipe, une invitation se fait depuis la liste des membres : un lien qui ne sert qu'une fois.",
                        "In this team space, an invitation is made from the list of members: a link that works once."
                    ),
                    crate::tr!("Gérer les membres…", "Manage members…"),
                )
            } else {
                (
                    crate::tr!(
                        "Une invitation donne accès à un projet : ouvrez sa page, puis « Inviter » en haut à droite.",
                        "An invitation gives access to a project: open its page, then « Invite » at the top right."
                    ),
                    crate::tr!("Choisir un projet…", "Choose a project…"),
                )
            };
            row(ui, crate::tr!("Inviter quelqu'un", "Invite someone"), desc, t, |ui| {
                invite = button(ui, label, t, l).clicked();
            });
        }
        row(
            ui,
            crate::tr!("Rejoindre un espace", "Join a space"),
            crate::tr!(
                "Avec le lien d'invitation qu'on vous a envoyé.",
                "With the invitation link you were sent."
            ),
            t,
            |ui| {
                join = button(ui, crate::tr!("Rejoindre un espace…", "Join a space…"), t, l)
                    .clicked();
            },
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(if here.server().is_some() && !team_admin {
                    crate::tr!(
                        "Dans cet espace d'équipe, seul un administrateur peut inviter. Chaque bloc garde sa modification la plus récente ; ce qui est supprimé le reste chez tous.",
                        "In this team space, only an administrator can invite. Each block keeps its latest change; what is deleted stays deleted for everyone."
                    )
                } else {
                    crate::tr!(
                        "Chaque bloc garde sa modification la plus récente ; ce qui est supprimé le reste chez tous.",
                        "Each block keeps its latest change; what is deleted stays deleted for everyone."
                    )
                })
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        if invite {
            self.settings_tab = None;
            if team_admin {
                self.admin_open = true;
                self.send_admin(crate::team::AdminOp::List);
            } else {
                self.view = View::Projects;
            }
        }
        if join {
            self.settings_tab = None;
            self.space_dialog = Some(crate::app::spaces_ui::SpaceDialog::Join(String::new()));
        }
        if crate::space::current().server().is_none()
            && self.ws.settings.collab.connector == ConnectorKind::Live
        {
            self.live_settings(ui, t, l);
        }
        self.server_settings(ui, t, l);
    }

    /// The live sharing once set up: where it stands, stop or resume, the invitation link,
    /// and who is connected.
    fn live_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        ui.add_space(8.0);
        let running = self.live.is_some();
        let status = self.live.as_ref().map(|x| x.status());
        let line = self.live_line();
        let resumable = self.can_resume_live();
        let mut toggle = false;
        row(
            ui,
            if running {
                crate::tr!("En marche", "On")
            } else {
                crate::tr!("Arrêté", "Stopped")
            },
            &line,
            t,
            |ui| {
                let label = if running {
                    crate::tr!("Arrêter", "Stop")
                } else {
                    crate::tr!("Reprendre", "Resume")
                };
                if (running || resumable) && button(ui, label, t, l).clicked() {
                    toggle = true;
                }
            },
        );
        if toggle {
            if running {
                self.stop_live();
            } else {
                self.start_live();
            }
        }
        if let Some(s) = &status
            && s.hosting
        {
            let address = s.address.clone();
            row(
                ui,
                crate::tr!("Lien d'invitation", "Invitation link"),
                crate::tr!(
                    "Il donne accès à tous vos projets partagés, tant que cet ordinateur héberge.",
                    "It gives access to all your shared projects, while this computer hosts."
                ),
                t,
                |ui| {
                    if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                        self.copy_live_invitation(&address);
                    }
                },
            );
        }
        if self.ws.settings.collab.live_host {
            let mut port = crate::app::invite_ui::host_port(&self.ws.settings.collab).to_string();
            row(
                ui,
                crate::tr!("Port", "Port"),
                crate::tr!(
                    "7878 par défaut. À ouvrir dans le pare-feu si on vous le demande. Tant que vous hébergez, le réseau local voit votre nom et ce port.",
                    "7878 by default. Allow it in the firewall if asked. While you host, the local network sees your name and this port."
                ),
                t,
                |ui| {
                    if ui
                        .add_enabled(!running, field(&mut port, "7878", 90.0, t, l))
                        .changed()
                    {
                        self.ws.settings.collab.live_port = port.trim().parse().unwrap_or(0);
                    }
                },
            );
            let mut renew = false;
            row(
                ui,
                crate::tr!("Annuler les anciens liens", "Cancel the old links"),
                crate::tr!(
                    "Change le code : les liens déjà envoyés ne marchent plus. À faire le partage arrêté.",
                    "Changes the code: the links already sent stop working. To do while sharing is stopped."
                ),
                t,
                |ui| {
                    ui.add_enabled_ui(!running, |ui| {
                        renew = button(ui, crate::tr!("Nouveau code", "New code"), t, l).clicked();
                    });
                },
            );
            if renew {
                self.ws.settings.collab.live_code = crate::app::invite_ui::new_code();
                self.dirty_since.get_or_insert_with(Instant::now);
                self.ack(crate::tr!(
                    "Nouveau code : les anciens liens ne marchent plus.",
                    "New code: the old links no longer work."
                ));
            }
        }
        if !self.peers.is_empty() {
            section(ui, crate::tr!("Connectés", "Connected"), t, l);
            let titles: Vec<(String, String)> = self
                .peers
                .iter()
                .map(|(n, p)| {
                    (
                        n.clone(),
                        p.page
                            .as_ref()
                            .and_then(|id| self.ws.page(id))
                            .map(|pg| crate::trf!("sur « {} »", "on « {} »", pg.display_title()))
                            .unwrap_or_default(),
                    )
                })
                .collect();
            for (name, where_) in titles {
                row(ui, &name, &where_, t, |_| {});
            }
        }
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "La connexion est chiffrée avec le code que contient le lien : n'envoyez le lien qu'aux personnes invitées.",
                    "The connection is encrypted with the code the link holds: send the link only to the people you invite."
                ))
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        more(
            ui,
            "live-sharing",
            crate::tr!(
                "Sans le code du lien, rien n'est lisible. Dans « Inviter », choisissez « Sur le même réseau » (maison, bureau : cela marche tel quel) ou « À distance » (il faut alors une adresse qui mène à cet ordinateur : réseau privé comme Tailscale, ZeroTier ou WireGuard, port redirigé ou tunnel TCP). Vous pouvez aussi lancer « orchestra serveur » sur une machine à vous.",
                "Without the link's code, nothing can be read. In “Invite”, choose “On the same network” (home, office: it works as is) or “Away” (then you need an address that leads to this computer: a private network such as Tailscale, ZeroTier or WireGuard, a forwarded port or a TCP tunnel). You can also run « orchestra serveur » on a machine of yours."
            ),
            t,
        );
    }
}
