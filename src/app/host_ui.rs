//! The team space's server run from the app (what `orchestra equipe` does without a window):
//! started and stopped in Settings › Collaboration, started again with the app while on.
//! This computer joins it like anyone else, as its administrator.

use super::settings::{Look, button, field, row, section};
use super::*;
use crate::space::{self, SpaceKind, Spaces};
use crate::team::{self, Role};

fn port_of(chosen: u16) -> u16 {
    if chosen == 0 {
        team::DEFAULT_PORT
    } else {
        chosen
    }
}

/// How this computer reaches its own server: never what an invitation holds (see
/// `invite_ui::team_invite_base`).
pub(super) fn own_url(port: u16) -> String {
    format!("ws://127.0.0.1:{port}")
}

/// The space of `list` that is the copy of the server run here on `port`: the one made for it
/// before (`known`, brought to the port if it changed), else a new one called `name`, which
/// comes in with the invitation `invite` makes.
fn own_space(
    list: &mut Spaces,
    known: &str,
    port: u16,
    name: &str,
    invite: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    if let Some(s) = list.spaces.iter_mut().find(|s| s.id == known)
        && let SpaceKind::Server { url, .. } = &mut s.kind
    {
        *url = own_url(port);
        // A team space is named by its server.
        s.name = name.to_string();
        return Ok(s.id.clone());
    }
    let kind = SpaceKind::Server {
        url: own_url(port),
        invite: invite()?,
    };
    Ok(list.add(name, kind))
}

/// The name of the shared space the server kept in `dir` already holds, once someone is a
/// member of it. This computer serves one space only: a new one can't take its place. None
/// while nobody ever came in (also a server that never ran: nothing is made in `dir`).
fn taken_in(dir: &std::path::Path) -> Option<String> {
    if !dir.join("espace.sqlite").exists() {
        return None;
    }
    taken_by(&team::Db::open(dir).ok()?)
}

fn taken_by(db: &team::Db) -> Option<String> {
    (db.members() > 0).then(|| db.info().name)
}

impl NotesApp {
    /// What `taken_in` says of this computer's server.
    pub(super) fn served_space_taken(&self) -> Option<String> {
        match &self.server {
            Some(server) => server.with_db(taken_by),
            None => taken_in(&team::server_dir()),
        }
    }

    /// Live and this computer's server are the main window's: said when this one isn't.
    pub(super) fn served_elsewhere(&mut self) -> bool {
        let elsewhere = !self.windows.main();
        if elsewhere {
            self.info(crate::tr!(
                "Le direct et le serveur d'espace se lancent depuis la première fenêtre d'Orchestra ouverte : faites-le là-bas, ou fermez-la.",
                "Live and the space server are started from the first Orchestra window opened: do it there, or close it."
            ));
        }
        elsewhere
    }

    /// A new shared space called `name`: the one this computer serves, its server started,
    /// then shown. Refused while an AI works (the space couldn't be shown), and when the
    /// server already holds a space with members.
    pub(super) fn create_shared_space(&mut self, name: &str) {
        if self.served_elsewhere() {
            return;
        }
        if let Some(why) = self.space_busy() {
            self.info(crate::trf!(
                "Espace non créé pour l'instant : {why}. Attendez la fin (ou fermez les terminaux), puis réessayez.",
                "Space not created for now: {why}. Wait for the end (or close the terminals), then try again."
            ));
            return;
        }
        if let Some(other) = self.served_space_taken() {
            self.fail(crate::trf!(
                "Espace non créé : cet ordinateur sert déjà l'espace partagé « {other} ».",
                "Space not created: this computer already serves the shared space « {other} »."
            ));
            return;
        }
        // Named before it starts: the local network is told its name.
        let set = |db: &team::Db| db.set_meta("name", name.trim());
        let named = match &self.server {
            Some(server) => server.with_db(set),
            None => team::Db::open(&team::server_dir()).and_then(|db| set(&db)),
        };
        if let Err(e) = named {
            self.fail(crate::trf!(
                "Espace non créé : {e}",
                "Space not created: {e}"
            ));
            return;
        }
        // A copy whose invitation is spent while the server has no member is the copy of
        // a server that is gone: it couldn't come into this one.
        let known = &self.ws.settings.collab.server_space;
        let of_a_gone_server = space::load()
            .get(known)
            .and_then(|s| s.server())
            .is_some_and(|(_, invite)| invite.is_empty());
        if of_a_gone_server {
            self.ws.settings.collab.server_space.clear();
        }
        if self.start_server() {
            self.open_server_space();
        }
    }

    /// The port the app serves the space shown on, when it is the one hosted here.
    pub(super) fn hosted_port(&self) -> Option<u16> {
        let port = self.server.as_ref()?.port();
        space::current()
            .server()
            .is_some_and(|(url, _)| url == own_url(port))
            .then_some(port)
    }

    /// Run the server on the port chosen. False when it couldn't (said so).
    pub(super) fn start_server(&mut self) -> bool {
        if self.server.is_some() {
            return true;
        }
        if self.served_elsewhere() {
            return false;
        }
        let port = port_of(self.ws.settings.collab.server_port);
        match team::start(&team::server_dir(), port) {
            Ok(mut server) => {
                server.announce();
                self.server = Some(server);
                if !self.ws.settings.collab.server_on {
                    self.ws.settings.collab.server_on = true;
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
                true
            }
            Err(e) => {
                self.fail(crate::trf!(
                    "Serveur d'espace non démarré (port {port}) : {e}",
                    "Space server not started (port {port}): {e}"
                ));
                false
            }
        }
    }

    pub(super) fn stop_server(&mut self) {
        self.server = None;
        self.ws.settings.collab.server_on = false;
        self.dirty_since.get_or_insert_with(Instant::now);
        self.ack(crate::tr!(
            "Serveur d'espace arrêté : chacun garde sa copie.",
            "Space server stopped: everyone keeps their copy."
        ));
    }

    /// Show the space of the server run here, adding it to this computer's list first.
    fn open_server_space(&mut self) {
        let Some(server) = &self.server else { return };
        let name = server.with_db(|db| db.info().name);
        let known = self.ws.settings.collab.server_space.clone();
        let id = space::edit(|list| {
            own_space(list, &known, server.port(), &name, || {
                // Whoever runs the server may administer it.
                server
                    .with_db(|db| db.invite(Role::Admin))
                    .map_err(|e| e.to_string())
            })
        });
        let id = match id.map_err(|e| e.to_string()).flatten() {
            Ok(id) => id,
            Err(e) => {
                self.fail(crate::trf!(
                    "Espace non ajouté : {e}",
                    "Space not added: {e}"
                ));
                return;
            }
        };
        if self.ws.settings.collab.server_space != id {
            self.ws.settings.collab.server_space = id.clone();
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        if store::space_id() == id {
            self.start_team();
        } else {
            self.switch_space(&id);
        }
    }

    /// Settings › Collaboration: the server, started or stopped.
    pub(super) fn server_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(
            ui,
            crate::tr!("Serveur d'espace d'équipe", "Team space server"),
            t,
            l,
        );
        let running = self.server.as_ref().map(|s| {
            let members = s.with_db(|db| db.members());
            (s.port(), members)
        });
        let desc = match running {
            Some((port, members)) => crate::trf!(
                "Sur cet ordinateur, port {port} · membres : {members}. Il tourne tant qu'Orchestra est ouvert.",
                "On this computer, port {port} · members: {members}. It runs while Orchestra is open."
            ),
            None => crate::tr!(
                "Un espace d'équipe (membres, rôles, écriture à plusieurs) servi par cet ordinateur. Un nouvel espace commence vide.",
                "A team space (members, roles, writing together) served by this computer. A new space starts empty."
            )
            .to_string(),
        };
        let (mut start, mut stop, mut open) = (false, false, false);
        // Said before the button that starts it, not as a footnote.
        super::spaces_ui::warning_line(
            ui,
            crate::tr!(
                "Ce serveur ne chiffre pas la connexion : gardez-le sur un réseau de confiance. Seuls les membres invités y entrent.",
                "This server doesn't encrypt the connection: keep it on a network you trust. Only invited members get in."
            ),
            t,
        );
        ui.add_space(4.0);
        row(
            ui,
            if running.is_some() {
                crate::tr!("En marche", "On")
            } else {
                crate::tr!("Arrêté", "Stopped")
            },
            &desc,
            t,
            |ui| {
                if running.is_some() {
                    stop = button(
                        ui,
                        crate::tr!("Arrêter le serveur", "Stop the server"),
                        t,
                        l,
                    )
                    .clicked();
                } else {
                    start = button(
                        ui,
                        crate::tr!("Démarrer le serveur", "Start the server"),
                        t,
                        l,
                    )
                    .clicked();
                }
            },
        );
        if running.is_some() && self.hosted_port().is_none() {
            row(
                ui,
                crate::tr!("Son espace", "Its space"),
                crate::tr!(
                    "Pour y écrire et inviter (« Inviter », en haut d'une page).",
                    "To write in it and invite (“Invite”, at the top of a page)."
                ),
                t,
                |ui| {
                    open = button(ui, crate::tr!("Ouvrir", "Open"), t, l).clicked();
                },
            );
        }
        if running.is_none() {
            let chosen = self.ws.settings.collab.server_port;
            // What is being typed, until it reads as a port.
            let key = egui::Id::unique("team-server-port");
            let mut text: String = ui
                .data(|d| d.get_temp(key))
                .unwrap_or_else(|| port_of(chosen).to_string());
            row(
                ui,
                crate::tr!("Port du serveur", "Server port"),
                crate::tr!(
                    "7879 par défaut. À ouvrir dans le pare-feu si on vous le demande.",
                    "7879 by default. Allow it in the firewall if asked."
                ),
                t,
                |ui| {
                    if ui.add(field(&mut text, "7879", 90.0, t, l)).changed() {
                        self.ws.settings.collab.server_port = text.trim().parse().unwrap_or(0);
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                },
            );
            ui.data_mut(|d| d.insert_temp(key, text));
        }
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Tant qu'il tourne, le réseau local voit le nom de l'espace et son port. À distance, passez par un réseau privé (Tailscale, ZeroTier, WireGuard).",
                    "While it runs, the local network sees the space's name and port. From afar, go through a private network (Tailscale, ZeroTier, WireGuard)."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        if stop {
            self.stop_server();
        }
        if start && self.start_server() {
            self.open_server_space();
        }
        if open {
            self.open_server_space();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_served_space_is_taken_once_someone_is_a_member() {
        let dir = std::env::temp_dir().join(format!("orchestra-taken-{}", crate::model::new_id()));
        // A server that never ran: nothing is made for the asking.
        assert_eq!(taken_in(&dir), None);
        assert!(!dir.exists());
        let db = team::Db::open(&dir).unwrap();
        db.set_meta("name", "Atelier").unwrap();
        // Started and invited, but nobody came in: a new space may take its name.
        db.invite(Role::Admin).unwrap();
        assert_eq!(taken_in(&dir), None);
        drop(db);
        let raw = rusqlite::Connection::open(dir.join("espace.sqlite")).unwrap();
        raw.execute(
            "INSERT INTO members (key, name, role, joined) VALUES ('k', 'Ana', 'admin', 0)",
            [],
        )
        .unwrap();
        drop(raw);
        assert_eq!(taken_in(&dir), Some("Atelier".to_string()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn this_computer_keeps_one_space_for_its_server() {
        let mut list = Spaces::default();
        let id = own_space(&mut list, "", 7879, "Équipe", || Ok("jeton".into())).unwrap();
        assert_eq!(
            list.get(&id).unwrap().server(),
            Some(("ws://127.0.0.1:7879", "jeton"))
        );
        // Again, on another port: the same space, no new invitation, the server's name.
        let again = own_space(&mut list, &id, 9000, "Atelier", || panic!("no invitation"));
        assert_eq!(again, Ok(id.clone()));
        assert_eq!(list.get(&id).unwrap().name, "Atelier");
        assert_eq!(
            list.get(&id).unwrap().server().map(|s| s.0),
            Some("ws://127.0.0.1:9000")
        );
        assert_eq!(list.spaces.len(), 2);
        // Taken off the list meanwhile, or naming a space of this computer: a new one.
        for known in ["parti", crate::space::LOCAL] {
            let new = own_space(&mut list, known, 7879, "Équipe", || Ok("autre".into())).unwrap();
            assert_ne!(new, id, "{known}");
        }
        assert!(list.get(crate::space::LOCAL).unwrap().server().is_none());
        // No invitation to be had: nothing added.
        let before = list.spaces.len();
        assert!(own_space(&mut list, "", 7879, "Équipe", || Err("non".into())).is_err());
        assert_eq!(list.spaces.len(), before);
    }
}
