//! « Membres » and « Skills », in « Réglages du projet »: who works on the project, with their
//! teams and what they may do, then who chooses its skills. In a team space, the people and the
//! AIs are the space's, the same in all its projects: only a manager reached by the server adds
//! them, takes them off or changes their rights (the server checks again). In a space of this
//! computer: the person here and their AIs.

use super::*;
use crate::app::members_ui::{agent_label, my_id};
use crate::app::parts::kit::menu::{self, Item, Menu};
use crate::app::settings::SettingsTab;
use crate::app::settings::members::{people, role_name, what_it_does};
use crate::app::settings::teams::{TeamAct, team_color};
use crate::app::skills_ui::SkillsLine;
use crate::model::{Team, Workspace};
use crate::setup::Ai;
use crate::space::AI_MEMBER_PREFIX;
use crate::team::{AdminOp, Role};

const CHIP: f32 = 28.0;

/// The person here, in the space shown.
#[derive(Clone, Debug, Default)]
struct Here {
    id: String,
    name: String,
    role: Role,
    /// A team space: its server alone says who is in and with which rights.
    shared: bool,
    /// That server is reached now.
    connected: bool,
}

/// A person, or an AI when `ai` says which (`Ai::key`).
#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// A person's key, a space's AI's id; empty for an AI of this computer.
    id: String,
    name: String,
    ai: String,
    me: bool,
    role: Role,
    /// Their teams, by their place among the space's.
    teams: Vec<usize>,
}

/// What the section shows.
#[derive(Clone, Debug, Default)]
pub(super) struct Shown {
    rows: Vec<Row>,
    teams: Vec<(String, Color32)>,
    shared: bool,
    connected: bool,
    /// They say who is in the space and with which rights.
    manager: bool,
    /// They may change who is in which team: everyone but a reader.
    sorts: bool,
    /// The AIs of this computer are still being looked for.
    looking: bool,
}

/// What is asked in the section.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Asked {
    /// The member (`id` for a person, `ai` for an AI) joins the team at this place, or leaves it.
    Team { team: usize, id: String, ai: String, on: bool },
    Admin(AdminOp),
    /// The space's administration window.
    Manage,
    Settings(SettingsTab),
}

/// The members of `project`, in the space `ws`: its people, then the space's AIs; in a space of
/// this computer, the person `here` and the AIs installed on it (`own`).
fn shown(ws: &Workspace, project: &Project, own: &[Ai], here: &Here) -> Shown {
    let teams_with = |is_in: &dyn Fn(&Team) -> bool| -> Vec<usize> {
        let all = ws.teams.iter().enumerate();
        all.filter(|(_, t)| is_in(t)).map(|(i, _)| i).collect()
    };
    let ai_row = |id: &str, name: &str, ai: &str| Row {
        id: id.into(),
        name: name.into(),
        ai: ai.into(),
        me: false,
        role: Role::Member,
        teams: teams_with(&|t| t.has_ai(ai)),
    };
    let everyone = people(ws, &here.id, &here.name, here.role);
    let mut rows: Vec<Row> = everyone
        .into_iter()
        .map(|p| Row {
            teams: teams_with(&|t| t.has_person(&p.key)),
            id: p.key,
            name: p.name,
            ai: String::new(),
            me: p.me,
            role: p.role,
        })
        .collect();
    if here.shared {
        let ais = project.members.iter().filter(|m| !m.ai.is_empty());
        rows.extend(ais.map(|m| ai_row(&m.id, &m.name, &m.ai)));
    } else {
        rows.extend(own.iter().map(|a| ai_row("", a.label(), a.key())));
    }
    let teams = ws.teams.iter();
    Shown {
        rows,
        teams: teams.map(|t| (t.name.clone(), team_color(&t.color))).collect(),
        shared: here.shared,
        connected: here.connected,
        manager: here.shared && here.role == Role::Admin,
        sorts: !here.shared || here.role != Role::Reader,
        looking: false,
    }
}

/// The change that puts the member (`id` for a person, `ai` for an AI) in `team`, or takes them
/// out of it.
fn team_act(team: &Team, id: &str, ai: &str, on: bool) -> Option<TeamAct> {
    if on {
        return Some(if ai.is_empty() {
            TeamAct::AddPerson(id.into())
        } else {
            TeamAct::AddAi(ai.into())
        });
    }
    let is = |m: &crate::model::TeamMember| {
        if ai.is_empty() { m.person == id } else { m.ai == ai }
    };
    team.members.iter().position(is).map(TeamAct::Remove)
}

fn caption(ui: &mut egui::Ui, words: &str) {
    text(ui, words, typo::text(typo::CAPTION), palette::TEXT_FAINT);
}

/// « Membres »: a row per member, and « Ajouter » for whom may.
pub(super) fn section(ui: &mut egui::Ui, s: &Shown) -> Option<Asked> {
    let mut asked = None;
    ui.add_space(14.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), kit::BUTTON_H),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if !s.shared || s.manager {
                asked = add_button(ui, s);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let title = crate::tr!("Membres", "Members");
                text(ui, title, typo::title(typo::CARD_TITLE), palette::TEXT);
            });
        },
    );
    ui.add_space(4.0);
    for (i, r) in s.rows.iter().enumerate() {
        asked = ui.push_id(("member", i), |ui| row(ui, r, s)).inner.or(asked);
    }
    if s.looking {
        caption(ui, crate::tr!("Recherche des IA installées…", "Checking for installed AIs…"));
    }
    ui.add_space(4.0);
    if s.shared {
        caption(
            ui,
            if s.manager {
                crate::tr!(
                    "Les membres sont ceux de l'espace : les mêmes dans tous ses projets.",
                    "Members are the space's: the same in all its projects."
                )
            } else {
                crate::tr!(
                    "Les membres sont ceux de l'espace, les mêmes dans tous ses projets. Un manager de l'espace les gère.",
                    "Members are the space's, the same in all its projects. A manager of the space manages them."
                )
            },
        );
        if s.manager && !s.connected {
            ui.add_space(4.0);
            let said = crate::tr!(
                "Pas relié au serveur de l'espace pour l'instant.",
                "Not connected to the space's server for now."
            );
            text(ui, said, typo::text(typo::CAPTION), palette::BLOCKED);
        }
    } else {
        caption(
            ui,
            crate::tr!(
                "Cet espace reste sur cet ordinateur : tu y travailles avec tes IA. Leurs équipes valent pour tous ses projets.",
                "This space stays on this computer: you work in it with your AIs. Their teams are the same in all its projects."
            ),
        );
    }
    asked
}

/// « Ajouter » and its menu.
fn add_button(ui: &mut egui::Ui, s: &Shown) -> Option<Asked> {
    let ready = !s.shared || s.connected;
    let button = ui
        .add_enabled_ui(ready, |ui| {
            kit::button(ui, crate::tr!("Ajouter", "Add"), false)
        })
        .inner
        .on_disabled_hover_text(crate::tr!(
            "Pas relié au serveur de l'espace.",
            "Not connected to the space's server."
        ));
    menu::show(&button, |m| {
        if s.shared { space_add_rows(m) } else { own_add_rows(m) }
    })
    .and_then(|r| r.inner)
}

/// In a team space: an invitation with its rights, an AI for everyone.
fn space_add_rows(m: &mut Menu) -> Option<Asked> {
    let mut asked = None;
    let invite = crate::tr!("Inviter une personne", "Invite a person");
    m.sub(Item::new(invite), |m| {
        for role in Role::ALL {
            if m.item(Item::new(&role_name(role)).help(what_it_does(role))) {
                asked = Some(Asked::Admin(AdminOp::Invite { role }));
            }
        }
        m.note(crate::tr!(
            "Le lien est chiffré et ne sert qu'une fois, pendant 24 h. La personne verra tous les projets de l'espace.",
            "The link is encrypted and works once, for 24 hours. The person will see every project of the space."
        ));
    });
    let add_ai = crate::tr!("Ajouter une IA à l'espace…", "Add an AI to the space…");
    if m.item(Item::new(add_ai)) {
        asked = Some(Asked::Manage);
    }
    m.separator();
    if m.item(Item::new(crate::tr!("Gérer les membres…", "Manage members…"))) {
        asked = Some(Asked::Manage);
    }
    asked
}

/// In a space of this computer: another AI, or how to work with others.
fn own_add_rows(m: &mut Menu) -> Option<Asked> {
    let mut asked = None;
    if m.item(Item::new(crate::tr!("Ajouter une IA…", "Add an AI…"))) {
        asked = Some(Asked::Settings(SettingsTab::Ai));
    }
    let others = Item::new(crate::tr!("Travailler à plusieurs…", "Work with others…"));
    if m.item(others.help(crate::tr!(
        "Il faut un espace partagé : les réglages disent comment le créer.",
        "It takes a shared space: the settings say how to create one."
    ))) {
        asked = Some(Asked::Settings(SettingsTab::General));
    }
    asked
}

/// A member: their initials, their name over their teams, what they may do (an AI: what it
/// runs), then « ⋯ » for whom may change something.
fn row(ui: &mut egui::Ui, r: &Row, s: &Shown) -> Option<Asked> {
    let mut asked = None;
    let ai = Ai::ALL.into_iter().find(|a| a.key() == r.ai);
    let color = (!r.ai.is_empty()).then(|| ai.map_or(palette::ACCENT, palette::ai));
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 46.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            kit::member_chip(ui, &kit::Member { name: &r.name, ai: color }, CHIP);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if s.sorts && !s.teams.is_empty() {
                    let name = crate::trf!("Équipes et droits de {}", "Teams and rights of {}", r.name);
                    let (ink, hover) = (palette::TEXT_SECOND, palette::RAISED);
                    let more = icons::button(ui, Icon::More, CHIP, ink, hover, &name);
                    more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    asked = menu::show(&more, |m| member_rows(m, r, s)).and_then(|r| r.inner);
                }
                let (rights, help) = if r.ai.is_empty() {
                    (role_name(r.role), what_it_does(r.role))
                } else {
                    (agent_label(&r.ai).to_string(), "")
                };
                // An AI of this computer is named after what it runs already.
                if rights != r.name {
                    let said = RichText::new(rights)
                        .font(typo::medium(typo::CAPTION))
                        .color(palette::TEXT_SECOND);
                    let said = ui.label(said);
                    if !help.is_empty() {
                        said.on_hover_text(help);
                    }
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    // The two lines centred on the row.
                    ui.add_space(4.0);
                    let name = if r.me {
                        crate::trf!("{} (vous)", "{} (you)", r.name)
                    } else {
                        r.name.clone()
                    };
                    let name = RichText::new(name)
                        .font(typo::medium(typo::TEXT))
                        .color(palette::TEXT);
                    ui.add(egui::Label::new(name).truncate());
                    let of = r.teams.iter().filter_map(|i| Some(s.teams.get(*i)?.0.as_str()));
                    let teams = of.collect::<Vec<_>>().join(", ");
                    let teams = if teams.is_empty() {
                        crate::tr!("Sans équipe", "No team").to_string()
                    } else {
                        teams
                    };
                    let teams = RichText::new(teams)
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT);
                    ui.add(egui::Label::new(teams).truncate());
                });
            });
        },
    );
    asked
}

/// The menu « ⋯ » of a member: a box per team; for a manager, a person's rights and the way out
/// of the space, never their own (it could lose its manager).
fn member_rows(m: &mut Menu, r: &Row, s: &Shown) -> Option<Asked> {
    let mut asked = None;
    for (team, (name, color)) in s.teams.iter().enumerate() {
        let mut on = r.teams.contains(&team);
        if m.check(Item::new(name).dot(*color), &mut on) {
            let (id, ai) = (r.id.clone(), r.ai.clone());
            asked = Some(Asked::Team { team, id, ai, on });
        }
    }
    if !s.manager || !s.connected || r.me {
        return asked;
    }
    m.separator();
    let person = r.ai.is_empty();
    if person {
        let now = role_name(r.role);
        m.sub(Item::new(crate::tr!("Droits", "Rights")).value(&now), |m| {
            for role in Role::ALL {
                let name = role_name(role);
                let item = Item::new(&name).help(what_it_does(role));
                if m.choice(item, role == r.role) && role != r.role {
                    let key = r.id.clone();
                    asked = Some(Asked::Admin(AdminOp::SetRole { key, role }));
                }
            }
        });
    }
    let question = if person {
        crate::trf!(
            "Retirer {} de l'espace ? Cette personne perd l'accès à tous ses projets. « Gérer les membres… » permet de la réintégrer.",
            "Remove {} from the space? They lose access to all its projects. “Manage members…” can restore them.",
            r.name
        )
    } else {
        crate::trf!(
            "Retirer {} de l'espace ? Personne ne pourra plus l'utiliser, dans aucun projet. Pour la remettre, il faudra redonner sa clé.",
            "Remove {} from the space? Nobody will be able to use it any more, in any project. Putting it back will take its key again.",
            r.name
        )
    };
    let out = Item::new(crate::tr!("Retirer de l'espace", "Remove from the space"));
    if m.confirm(out.danger(), &question, crate::tr!("Retirer", "Remove")) {
        asked = Some(Asked::Admin(if person {
            AdminOp::Revoke { key: r.id.clone() }
        } else {
            let name = r.id.strip_prefix(AI_MEMBER_PREFIX).unwrap_or(&r.name);
            AdminOp::RemoveAi { name: name.to_string() }
        }));
    }
    asked
}

/// « Skills »: who chooses them and how many are active here. True: « Choisir » was clicked.
pub(super) fn skills_row(ui: &mut egui::Ui, s: &SkillsLine) -> bool {
    let mode = if s.auto {
        crate::tr!("Automatique", "Automatic")
    } else {
        crate::tr!("Manuel", "Manual")
    };
    let active = match s.active {
        0 => crate::tr!("aucun skill actif", "no active skill").to_string(),
        1 => crate::tr!("1 skill actif", "1 active skill").to_string(),
        n => crate::trf!("{n} skills actifs", "{n} active skills"),
    };
    let said = format!("{mode} · {active}");
    kit::setting_row(ui, crate::tr!("Skills", "Skills"), Some(&said), |ui| {
        ui.add_enabled_ui(s.here, |ui| {
            kit::button(ui, crate::tr!("Choisir", "Choose"), false)
        })
        .inner
        .on_disabled_hover_text(crate::tr!(
            "Il faut d'abord un dossier sur cet ordinateur : les skills s'allument dedans.",
            "It first needs a folder on this computer: skills are switched on in it."
        ))
        .clicked()
    })
}

impl NotesApp {
    /// Opens « Réglages du projet » on the members of the project `id`.
    pub(in crate::app) fn open_project_members(&mut self, id: String) {
        self.open_project_settings(id);
        self.project_settings.to_members = true;
    }

    /// What « Membres » shows for the project `id`.
    pub(super) fn members_shown(&self, ctx: &egui::Context, id: &str) -> Shown {
        let Some(pr) = self.ws.page(id).and_then(|p| p.project.as_ref()) else {
            return Shown::default();
        };
        let connected = self.live.as_ref().is_some_and(|l| l.status().connected);
        let space = crate::space::current();
        let shared = space.server().is_some();
        let here = Here {
            id: my_id(ctx),
            name: self.my_name(),
            role: Role::from_key(&space.role).unwrap_or_default(),
            shared,
            connected,
        };
        let states = self.ais.states.lock_or_recover();
        let own = crate::app::first_run::wizard::team_ais(states.as_deref().unwrap_or_default());
        Shown {
            looking: !shared && states.is_none(),
            ..shown(&self.ws, pr, &own, &here)
        }
    }

    pub(super) fn members_asked(&mut self, asked: Asked) {
        match asked {
            Asked::Team { team, id, ai, on } => {
                let act = self.ws.teams.get(team).and_then(|t| team_act(t, &id, &ai, on));
                if let Some(act) = act {
                    self.change_team(team, &act);
                }
            }
            // An invitation's link is shown when the server answers (live_ui::live_tick).
            Asked::Admin(op) => self.send_admin(op),
            Asked::Manage => {
                self.admin_open = true;
                self.send_admin(AdminOp::List);
            }
            Asked::Settings(tab) => self.open_settings(tab),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const EDGE: f32 = WIDTH - 2.0 * PAD as f32;

    #[derive(Default)]
    struct Tested {
        shown: Shown,
        skills: SkillsLine,
        asked: Vec<Asked>,
        skills_asked: bool,
        fonts: bool,
    }

    fn drawn(shown: Shown, skills: SkillsLine) -> Harness<'static, Tested> {
        let s = Tested { shown, skills, ..Default::default() };
        let mut h = Harness::builder().with_size([EDGE, 700.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                skin(ui);
                ui.spacing_mut().item_spacing.y = 0.0;
                s.asked.extend(section(ui, &s.shown));
                s.skills_asked |= skills_row(ui, &s.skills);
            },
            s,
        );
        h.run();
        h
    }

    /// A click, then enough frames that the next one isn't taken for a double click.
    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }

    fn seen(h: &Harness<'static, Tested>, label: &str) -> bool {
        h.query_by_label(label).is_some()
    }

    /// A team space of Ana, Bruno (Development) and the AI « Maison » (Codex, in Tests), and
    /// its project.
    fn space() -> (Workspace, Project) {
        let mut ws = Workspace {
            whole_shared: true,
            teams: crate::teams::defaults(),
            ..Default::default()
        };
        let member = |id: &str, name: &str, role, ai: &str| ProjectMember {
            id: id.into(),
            name: name.into(),
            role,
            ai: ai.into(),
        };
        let people = vec![
            member("a", "Ana", Role::Admin, ""),
            member("b", "Bruno", Role::Member, ""),
        ];
        ws.set_space_members(people.clone());
        ws.teams[1].add_person("b");
        ws.teams[2].add_ai("codex");
        let mut pr = Project::new("");
        pr.members = people;
        pr.members.push(member("ia:Maison", "Maison", Role::Member, "codex"));
        (ws, pr)
    }

    fn in_space(id: &str, role: Role, connected: bool) -> Harness<'static, Tested> {
        let (ws, pr) = space();
        let here = Here { id: id.into(), name: id.into(), role, shared: true, connected };
        drawn(shown(&ws, &pr, &[Ai::ClaudeCode], &here), SkillsLine::default())
    }

    const ABOUT_BRUNO: &str = "Équipes et droits de Bruno";
    const ABOUT_MAISON: &str = "Équipes et droits de Maison";

    #[test]
    fn a_shared_project_lists_its_people_then_its_ais_with_teams_and_rights() {
        let teams = crate::teams::defaults();
        let h = in_space("a", Role::Admin, true);
        let tops = ["Ana (vous)", "Bruno", "Maison"].map(|n| {
            let r = h.get_by_role_and_label(egui::Role::Label, n).rect();
            assert!(r.left() >= 0.0 && r.right() <= EDGE, "{n}: {r:?}");
            r.top()
        });
        assert!(tops.is_sorted(), "{tops:?}");
        for said in ["Manager", "Membre", "Codex", "Sans équipe", &teams[1].name, &teams[2].name] {
            assert!(seen(&h, said), "{said}");
        }
        // The AIs of this computer aren't the space's.
        assert!(!seen(&h, Ai::ClaudeCode.label()));
    }

    #[test]
    fn a_manager_changes_the_teams_the_rights_and_who_is_in() {
        let tests = crate::teams::defaults()[2].name.clone();
        let mut h = in_space("a", Role::Admin, true);
        click(&mut h, ABOUT_BRUNO);
        h.get_by_role_and_label(egui::Role::MenuItemCheckBox, &tests).click();
        h.run_steps(24);
        let joins = Asked::Team { team: 2, id: "b".into(), ai: String::new(), on: true };
        assert_eq!(h.state().asked, [joins]);
        click(&mut h, "Droits : Membre");
        click(&mut h, "Lecteur");
        let reader = AdminOp::SetRole { key: "b".into(), role: Role::Reader };
        assert_eq!(h.state().asked.last(), Some(&Asked::Admin(reader)));
        click(&mut h, ABOUT_BRUNO);
        click(&mut h, "Retirer de l'espace");
        assert_eq!(h.state().asked.len(), 2, "confirmed first");
        click(&mut h, "Retirer");
        let gone = AdminOp::Revoke { key: "b".into() };
        assert_eq!(h.state().asked.last(), Some(&Asked::Admin(gone)));
    }

    #[test]
    fn a_manager_changes_the_space_s_ais_too() {
        let tests = crate::teams::defaults()[2].name.clone();
        let mut h = in_space("a", Role::Admin, true);
        click(&mut h, ABOUT_MAISON);
        assert!(!seen(&h, "Droits : Membre"), "an AI has no role");
        h.get_by_role_and_label(egui::Role::MenuItemCheckBox, &tests).click();
        h.run_steps(24);
        let leaves = Asked::Team { team: 2, id: "ia:Maison".into(), ai: "codex".into(), on: false };
        assert_eq!(h.state().asked, [leaves]);
        click(&mut h, "Retirer de l'espace");
        click(&mut h, "Retirer");
        let gone = AdminOp::RemoveAi { name: "Maison".into() };
        assert_eq!(h.state().asked.last(), Some(&Asked::Admin(gone)));
    }

    #[test]
    fn a_manager_adds_a_person_or_an_ai() {
        let mut h = in_space("a", Role::Admin, true);
        click(&mut h, "Ajouter");
        click(&mut h, "Inviter une personne");
        click(&mut h, "Lecteur");
        let invited = AdminOp::Invite { role: Role::Reader };
        assert_eq!(h.state().asked, [Asked::Admin(invited)]);
        click(&mut h, "Ajouter");
        click(&mut h, "Ajouter une IA à l'espace…");
        assert_eq!(h.state().asked.last(), Some(&Asked::Manage));
    }

    /// Their own rights and place aren't theirs to change: the space could lose its manager.
    #[test]
    fn a_manager_only_changes_their_own_teams() {
        let mut h = in_space("a", Role::Admin, true);
        click(&mut h, "Équipes et droits de Ana");
        assert!(!seen(&h, "Droits : Manager") && !seen(&h, "Retirer de l'espace"));
    }

    #[test]
    fn a_reader_sees_the_list_and_changes_nothing() {
        let h = in_space("b", Role::Reader, true);
        h.get_by_role_and_label(egui::Role::Label, "Ana");
        h.get_by_role_and_label(egui::Role::Label, "Maison");
        for gone in ["Ajouter", ABOUT_BRUNO, ABOUT_MAISON, "Équipes et droits de Ana"] {
            assert!(!seen(&h, gone), "{gone}");
        }
        assert!(h.query_by_label_contains("manager de l'espace").is_some());
    }

    /// As in Réglages › Équipes, a member sorts the teams, not the people.
    #[test]
    fn a_member_changes_the_teams_only() {
        let mut h = in_space("b", Role::Member, true);
        assert!(!seen(&h, "Ajouter"));
        click(&mut h, "Équipes et droits de Ana");
        assert!(!seen(&h, "Droits : Manager") && !seen(&h, "Retirer de l'espace"));
        let design = crate::teams::defaults()[0].name.clone();
        h.get_by_role_and_label(egui::Role::MenuItemCheckBox, &design).click();
        h.run_steps(24);
        assert_eq!(h.state().asked.len(), 1);
    }

    /// Without the server, nothing it alone can do is offered.
    #[test]
    fn a_manager_cut_off_from_the_server_only_changes_the_teams() {
        let mut h = in_space("a", Role::Admin, false);
        assert!(seen(&h, "Pas relié au serveur de l'espace pour l'instant."));
        click(&mut h, "Ajouter");
        assert!(!seen(&h, "Inviter une personne"));
        click(&mut h, ABOUT_BRUNO);
        assert!(!seen(&h, "Droits : Membre") && !seen(&h, "Retirer de l'espace"));
    }

    #[test]
    fn a_private_project_shows_the_person_and_their_ais() {
        let mut ws = Workspace { teams: crate::teams::defaults(), ..Default::default() };
        ws.teams[1].add_ai("claude-code");
        let here = Here { id: "a".into(), name: "Ana".into(), ..Default::default() };
        let s = shown(&ws, &Project::new(""), &[Ai::ClaudeCode, Ai::Codex], &here);
        let mut h = drawn(s, SkillsLine::default());
        for name in ["Ana (vous)", "Claude Code", "Codex"] {
            h.get_by_role_and_label(egui::Role::Label, name);
        }
        click(&mut h, "Équipes et droits de Codex");
        assert!(!seen(&h, "Retirer de l'espace"));
        h.get_by_role_and_label(egui::Role::MenuItemCheckBox, &ws.teams[1].name).click();
        h.run_steps(24);
        let joins = Asked::Team { team: 1, id: String::new(), ai: "codex".into(), on: true };
        assert_eq!(h.state().asked, [joins]);
        click(&mut h, "Équipes et droits de Codex");
        click(&mut h, "Ajouter");
        click(&mut h, "Ajouter une IA…");
        assert_eq!(h.state().asked.last(), Some(&Asked::Settings(SettingsTab::Ai)));
    }

    #[test]
    fn a_member_joins_and_leaves_a_team() {
        let mut team = crate::teams::defaults()[1].clone();
        team.add_ai("codex");
        team.add_person("b");
        assert_eq!(team_act(&team, "b", "", false), Some(TeamAct::Remove(1)));
        assert_eq!(team_act(&team, "ia:Maison", "codex", false), Some(TeamAct::Remove(0)));
        assert_eq!(team_act(&team, "z", "", false), None);
        assert_eq!(team_act(&team, "z", "", true), Some(TeamAct::AddPerson("z".into())));
        let vibe = Some(TeamAct::AddAi("vibe".into()));
        assert_eq!(team_act(&team, "ia:V", "vibe", true), vibe);
    }

    #[test]
    fn the_skills_line_says_who_chooses_and_how_many_and_opens_them() {
        let line = |auto, active, here| SkillsLine { auto, active, here };
        let mut h = drawn(Shown::default(), line(true, 4, true));
        h.get_by_label("Automatique · 4 skills actifs");
        click(&mut h, "Choisir");
        assert!(h.state().skills_asked);
        assert!(seen(&drawn(Shown::default(), line(false, 1, true)), "Manuel · 1 skill actif"));
        // Skills are switched on in the project's folder: without one, the screen Skills would
        // open on another project.
        let mut h = drawn(Shown::default(), line(true, 0, false));
        h.get_by_label("Automatique · aucun skill actif");
        click(&mut h, "Choisir");
        assert!(!h.state().skills_asked);
    }
}
