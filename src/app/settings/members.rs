//! Settings › Équipe › Espace et membres › « Membres »: the people of
//! the space with their teams and their role (`team::Role`), and, for a manager, the role of
//! each to choose and an invitation link (sealed, good for 24 hours: invite.rs). The server
//! has the last word on who is in and with which role; taking someone off and the space's
//! AIs stay in its administration window (spaces_ui.rs).

use super::teams::{caption, named, team_color};
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::team::{AdminOp, Role};

/// A person of the space, as their row shows them.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct Person {
    pub key: String,
    pub name: String,
    pub role: Role,
    /// The person here.
    pub me: bool,
    /// The teams they are in: name and « #RRGGBB ».
    pub teams: Vec<(String, String)>,
}

/// What the section asks for.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) enum MemberAct {
    Role(String, Role),
    Invite(Role),
    /// « Gérer les membres… »: the administration window.
    Manage,
}

/// The people of the space `ws`: those its server listed, and the person here (`me`, with
/// `my_role`) even before it did. Alone in a space of this computer, they are its manager.
pub(in crate::app) fn people(ws: &Workspace, me: &str, my_name: &str, my_role: Role) -> Vec<Person> {
    let teams_of = |key: &str| -> Vec<(String, String)> {
        ws.teams
            .iter()
            .filter(|t| t.has_person(key))
            .map(|t| (t.name.clone(), t.color.clone()))
            .collect()
    };
    let person = |key: &str, name: &str, role: Role| Person {
        key: key.to_string(),
        name: if name.trim().is_empty() {
            key.chars().take(8).collect()
        } else {
            name.trim().to_string()
        },
        role,
        me: key == me,
        teams: teams_of(key),
    };
    let mut out: Vec<Person> = Vec::new();
    if ws.whole_shared {
        out.extend(ws.space_members.iter().map(|m| person(&m.id, &m.name, m.role)));
    }
    if !out.iter().any(|p| p.me) {
        let role = if ws.whole_shared { my_role } else { Role::Admin };
        out.insert(0, person(me, my_name, role));
    }
    out
}

/// What a role allows, in one line.
pub(in crate::app) fn what_it_does(role: Role) -> &'static str {
    match role {
        Role::Admin => crate::tr!(
            "Manager : gère l'espace, fusionne et publie",
            "Manager: runs the space, merges and publishes"
        ),
        Role::Member => crate::tr!("Membre : travaille sur les projets", "Member: works on the projects"),
        Role::Security => crate::tr!(
            "Veto sécurité : membre qui peut aussi renvoyer une étape avant la fusion",
            "Security veto: a member who can also send a step back before the merge"
        ),
        Role::Reader => crate::tr!("Lecteur : voit tout, ne change rien", "Reader: sees everything, changes nothing"),
    }
}

pub(in crate::app) fn role_name(role: Role) -> String {
    crate::app::nav_column::capitalized(role.label())
}

/// A menu of the roles, `now` shown, named `says` for the screen readers; the one picked.
fn role_menu(ui: &mut egui::Ui, id: &str, says: &str, now: Role) -> Option<Role> {
    let mut picked = None;
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(role_name(now))
        .show_ui(ui, |ui| {
            for role in Role::ALL {
                let r = ui.selectable_label(role == now, role_name(role));
                if r.on_hover_text(what_it_does(role)).clicked() && role != now {
                    picked = Some(role);
                }
            }
        });
    named(&r.response, &format!("{says} : {}", role_name(now)));
    picked
}

/// A person's row: their chip and name, their teams, then their role on the right, to
/// choose when `choose` (never one's own: the space would risk having no manager).
fn person_row(ui: &mut egui::Ui, p: &Person, choose: bool, act: &mut Option<MemberAct>) {
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.spacing_mut().item_spacing.x = 10.0;
        kit::member_chip(ui, &kit::Member { name: &p.name, ai: None }, 28.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if choose && !p.me {
                let says = crate::trf!("Rôle de {}", "{}'s role", p.name);
                if let Some(role) = role_menu(ui, "role", &says, p.role) {
                    *act = Some(MemberAct::Role(p.key.clone(), role));
                }
            } else {
                ui.label(
                    RichText::new(role_name(p.role))
                        .font(typo::medium(typo::CAPTION))
                        .color(palette::TEXT_SECOND),
                )
                .on_hover_text(what_it_does(p.role));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let name = if p.me {
                    crate::trf!("{} (vous)", "{} (you)", p.name)
                } else {
                    p.name.clone()
                };
                ui.label(
                    RichText::new(name)
                        .font(typo::medium(typo::TEXT))
                        .color(palette::TEXT),
                );
                if p.teams.is_empty() {
                    caption(ui, crate::tr!("Sans équipe", "No team"));
                }
                for (name, color) in &p.teams {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dot, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, team_color(color));
                    caption(ui, name);
                }
            });
        });
    });
}

/// The card of the people. `choose`: a manager, reached by the server, picks the roles.
pub(in crate::app) fn people_card(ui: &mut egui::Ui, list: &[Person], choose: bool) -> Option<MemberAct> {
    let mut act = None;
    kit::card(ui, |ui| {
        for p in list {
            ui.push_id(("member", p.key.as_str()), |ui| person_row(ui, p, choose, &mut act));
        }
    });
    act
}

/// The role of the next invitation, then the buttons; off while `ready` is false.
fn invite_row(ui: &mut egui::Ui, role: &mut Role, ready: bool) -> Option<MemberAct> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let says = crate::tr!("Inviter comme", "Invite as");
        caption(ui, says);
        if let Some(r) = role_menu(ui, "invite-role", says, *role) {
            *role = r;
        }
        ui.add_enabled_ui(ready, |ui| {
            if kit::button(ui, crate::tr!("Créer un lien d'invitation", "Create an invitation link"), true)
                .clicked()
            {
                act = Some(MemberAct::Invite(*role));
            }
            if kit::button(ui, crate::tr!("Gérer les membres…", "Manage members…"), false).clicked() {
                act = Some(MemberAct::Manage);
            }
        });
    });
    act
}

impl NotesApp {
    /// « Membres »: who is in the space, their teams and roles, and how to invite.
    pub(super) fn member_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Membres", "Members"), t, l);
        let here = crate::space::current();
        let shared = here.server().is_some();
        let my_role = Role::from_key(&here.role).unwrap_or_default();
        let manager = shared && my_role == Role::Admin;
        let connected = self.live.as_ref().is_some_and(|l| l.status().connected);
        let me = crate::app::members_ui::my_id(ui.ctx());
        let list = people(&self.ws, &me, &self.my_name(), my_role);
        let mut act = people_card(ui, &list, manager && connected);
        ui.add_space(8.0);
        if !shared {
            caption(
                ui,
                crate::tr!(
                    "Cet espace reste sur cet ordinateur : vous y avez tous les droits. Pour travailler à plusieurs, créez un espace partagé depuis le menu des espaces.",
                    "This space stays on this computer: you have every right in it. To work with others, create a shared space from the spaces menu."
                ),
            );
        } else if !manager {
            caption(
                ui,
                crate::tr!(
                    "Un manager de l'espace choisit les rôles et invite.",
                    "A manager of the space chooses the roles and invites."
                ),
            );
        } else {
            caption(
                ui,
                crate::tr!(
                    "Le lien d'invitation est chiffré : il s'ouvre avec un code à donner à part. Il ne sert qu'une fois, pendant 24 h.",
                    "The invitation link is encrypted: it opens with a code to give apart. It works once, for 24 hours."
                ),
            );
            if !connected {
                caption(
                    ui,
                    crate::tr!(
                        "Pas relié au serveur de l'espace pour l'instant.",
                        "Not connected to the space's server for now."
                    ),
                );
            }
            // Served from here: the link needs an address that leads here.
            let ready = match self.hosted_port() {
                Some(port) => self.where_choice(ui, port, false),
                None => true,
            };
            ui.add_space(4.0);
            let key = egui::Id::unique("settings-invite-role");
            let mut role = ui.data(|d| d.get_temp(key)).unwrap_or(Role::Member);
            act = act.or(invite_row(ui, &mut role, connected && ready));
            ui.data_mut(|d| d.insert_temp(key, role));
        }
        match act {
            Some(MemberAct::Role(key, role)) => self.send_admin(AdminOp::SetRole { key, role }),
            // The link is shown when the server answers (live_ui::live_tick).
            Some(MemberAct::Invite(role)) => self.send_admin(AdminOp::Invite { role }),
            Some(MemberAct::Manage) => {
                self.admin_open = true;
                self.send_admin(AdminOp::List);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectMember;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn space() -> Workspace {
        let mut ws = Workspace {
            whole_shared: true,
            teams: crate::teams::defaults(),
            ..Default::default()
        };
        ws.set_space_members(
            [("a", "Ana", Role::Admin), ("b", "Bruno", Role::Security), ("c", "", Role::Member)]
                .map(|(id, name, role)| ProjectMember {
                    id: id.into(),
                    name: name.into(),
                    role,
                    ai: String::new(),
                })
                .to_vec(),
        );
        ws.teams[1].add_person("b");
        ws.teams[3].add_person("b");
        ws
    }

    #[test]
    fn the_people_come_with_their_role_and_teams() {
        let ws = space();
        let list = people(&ws, "a", "Ana", Role::Admin);
        assert_eq!(list.len(), 3);
        assert!(list[0].me && list[0].role == Role::Admin && list[0].teams.is_empty());
        let names: Vec<&str> = list[1].teams.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, [ws.teams[1].name.as_str(), ws.teams[3].name.as_str()]);
        assert_eq!((list[1].role, list[2].name.as_str()), (Role::Security, "c"));
        // Joined, the server's list not there yet: the role it gave at the greeting.
        let list = people(&ws, "z", "Zoé", Role::Member);
        assert_eq!((list.len(), list[0].name.as_str(), list[0].role), (4, "Zoé", Role::Member));
        // Alone in a space of this computer: its manager, whatever was kept from elsewhere.
        let list = people(&Workspace::default(), "a", "Ana", Role::Member);
        assert_eq!((list.len(), list[0].role), (1, Role::Admin));
    }

    fn harness(choose: bool) -> Harness<'static, Option<MemberAct>> {
        let list = people(&space(), "a", "Ana", Role::Admin);
        let mut h = Harness::builder().with_size([640.0, 320.0]).build_ui_state(
            move |ui, act: &mut Option<MemberAct>| {
                crate::app::setup_fonts(ui.ctx());
                if let Some(a) = people_card(ui, &list, choose) {
                    *act = Some(a);
                }
            },
            None,
        );
        h.run();
        h
    }

    #[test]
    fn a_manager_chooses_the_role_of_the_others_not_their_own() {
        let mut h = harness(true);
        h.get_by_label("Ana (vous)");
        assert!(h.query_by_label("Rôle de Ana : Manager").is_none());
        h.get_by_label("Rôle de Bruno : Veto sécurité").click();
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("Lecteur").click();
        h.run();
        assert_eq!(*h.state(), Some(MemberAct::Role("b".into(), Role::Reader)));
    }

    #[test]
    fn the_others_only_read_the_roles() {
        let h = harness(false);
        h.get_by_label("Veto sécurité");
        assert!(h.query_by_label("Rôle de Bruno : Veto sécurité").is_none());
    }
}
