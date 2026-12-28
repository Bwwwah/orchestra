//! Settings › Équipe › Espace et membres › « Équipes »: one card per
//! team of the space (`Workspace::teams`), to add or remove a person or an AI (with the
//! account it works on), choose its skills and change its colour. The changes go to the
//! teams' document by themselves (`teams::reconcile` runs before each save).

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::Team;
use crate::setup::Ai;

/// What the person changed on a team's card.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) enum TeamAct {
    Color(String),
    AddPerson(String),
    AddAi(String),
    /// The member at this place leaves the team.
    Remove(usize),
    /// The AI (`Ai::key`) works on this account (empty: its default one).
    Account {
        ai: String,
        account: String,
    },
    /// The AI (`Ai::key`) works with this model (empty: its own default).
    Model {
        ai: String,
        model: String,
    },
    /// The team chooses which of its AIs takes a task, or no longer does.
    AutoAi(bool),
    /// The skill is added to the team's, or taken out of them.
    Skill(String),
    /// The Design team prepares this many mockups for a task.
    Mockups(u8),
    /// The Design team's own screen: nothing of the team changes.
    Prepare,
}

/// The change asked made to `team`; true when it changed.
pub(in crate::app) fn apply(team: &mut Team, act: &TeamAct) -> bool {
    match act {
        TeamAct::Color(c) => team.set_color(c),
        TeamAct::AddPerson(id) => team.add_person(id),
        TeamAct::AddAi(key) => team.add_ai(key),
        TeamAct::Remove(i) => team.remove_member(*i),
        TeamAct::Account { ai, account } => team.set_account(ai, account),
        TeamAct::Model { ai, model } => team.set_model(ai, model),
        TeamAct::AutoAi(on) => team.set_auto_ai(*on),
        TeamAct::Skill(name) => team.toggle_skill(name),
        TeamAct::Mockups(n) => team.set_mockups(*n),
        TeamAct::Prepare => false,
    }
}

/// What the cards can offer: the people, AIs, accounts and skills there are.
#[derive(Clone, Debug, Default)]
pub(in crate::app) struct Offer {
    /// The people of the space: their key and their name.
    pub people: Vec<(String, String)>,
    /// The AIs that can work in a team (installed, and run sessions).
    pub ais: Vec<Ai>,
    /// The AIs are still being looked for.
    pub looking: bool,
    /// For an AI (`Ai::key`), its accounts besides its default one: id and name.
    pub accounts: Vec<(String, Vec<(String, String)>)>,
    /// The models of the providers connected in OpenCode.
    pub models: Vec<crate::catalog::ModelInfo>,
    /// The skills installed on this computer, by name.
    pub skills: Vec<String>,
}

/// The people of the space's projects (a person once, by key), and the person here, by
/// name.
pub(in crate::app) fn space_people(
    ws: &Workspace,
    me: &str,
    my_name: &str,
) -> Vec<(String, String)> {
    let mut seen = std::collections::BTreeMap::new();
    for p in ws.pages.iter().filter(|p| !p.trashed) {
        for m in p.project.iter().flat_map(|pr| &pr.members) {
            if m.ai.is_empty() && !m.id.is_empty() {
                seen.entry(m.id.clone()).or_insert_with(|| m.name.clone());
            }
        }
    }
    if !me.is_empty() {
        seen.entry(me.to_string())
            .or_insert_with(|| my_name.to_string());
    }
    let mut out: Vec<(String, String)> = seen
        .into_iter()
        .map(|(id, name)| {
            let name = if name.trim().is_empty() {
                id.chars().take(8).collect()
            } else {
                name.trim().to_string()
            };
            (id, name)
        })
        .collect();
    out.sort_by_key(|(_, n)| n.to_lowercase());
    out
}

/// A team's colour, grey when it can't be read.
pub(in crate::app) fn team_color(hex: &str) -> Color32 {
    crate::teams::rgb(hex).map_or(palette::TEXT_FAINT, |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// The AI of a member's key (None when this version doesn't know it).
fn ai_of(key: &str) -> Option<Ai> {
    Ai::ALL.into_iter().find(|a| a.key() == key)
}

pub(in crate::app) fn caption(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(typo::CAPTION))
                .color(palette::TEXT_FAINT),
        )
        .wrap(),
    );
}

fn subtitle(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(typo::semibold(typo::CAPTION))
            .color(palette::TEXT_FAINT),
    );
}

/// The swatches of `teams::COLORS`, the team's own ringed.
fn swatches(ui: &mut egui::Ui, current: &str, act: &mut Option<TeamAct>) {
    const D: f32 = 16.0;
    for hex in crate::teams::COLORS.iter().rev() {
        let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(D), egui::Sense::click());
        let on = current.eq_ignore_ascii_case(hex);
        let p = ui.painter();
        p.circle_filled(rect.center(), D / 2.0 - 2.0, team_color(hex));
        if on || r.hovered() {
            let ink = if on {
                palette::TEXT
            } else {
                palette::TEXT_SECOND
            };
            p.circle_stroke(rect.center(), D / 2.0, (1.5, ink));
        }
        let said = crate::trf!("Couleur {hex}", "Colour {hex}");
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &said));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            *act = Some(TeamAct::Color((*hex).into()));
        }
    }
}

/// A menu's name for the screen readers (a `ComboBox` only has the text it shows).
pub(super) fn named(r: &egui::Response, name: &str) {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
}

/// A small button that removes something, named `says` for the screen readers.
fn remove_button(ui: &mut egui::Ui, says: &str) -> bool {
    let r = ui.add(
        egui::Button::new(
            RichText::new("×")
                .font(typo::semibold(typo::TEXT))
                .color(palette::TEXT_SECOND),
        )
        .frame(false),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, says));
    r.on_hover_text(says)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// One team's card: its colour and name with the colours to pick, its members (an AI with
/// its account), « Ajouter un membre », then its skills and « Ajouter un skill ».
pub(in crate::app) fn team_card(ui: &mut egui::Ui, team: &Team, offer: &Offer) -> Option<TeamAct> {
    let mut act = None;
    ui.push_id(("team-card", team.id.as_str()), |ui| {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                kit::status_dot(ui, team_color(&team.color), &team.name);
                ui.label(
                    RichText::new(&team.name)
                        .font(typo::semibold(typo::CARD_TITLE))
                        .color(palette::TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    swatches(ui, &team.color, &mut act);
                });
            });
            subtitle(ui, crate::tr!("Membres", "Members"));
            if team.members.is_empty() {
                caption(
                    ui,
                    crate::tr!(
                        "Personne dans cette équipe pour l'instant.",
                        "Nobody in this team yet."
                    ),
                );
            }
            for (i, m) in team.members.iter().enumerate() {
                ui.push_id(("member", i), |ui| member_row(ui, i, m, offer, &mut act));
            }
            add_member(ui, team, offer, true, &mut act);
            auto_ai_row(ui, team, &mut act);
            subtitle(ui, crate::tr!("Skills", "Skills"));
            team_skills(ui, team, offer, &mut act);
            if team.id == crate::teams::DESIGN {
                let open = crate::tr!(
                    "Préparer ses outils et ses maquettes",
                    "Prepare its tools and mockups"
                );
                if kit::accent_button(ui, open).clicked() {
                    act = Some(TeamAct::Prepare);
                }
            }
        });
    });
    act
}

/// The AIs of the team, each with its account, then « Ajouter une IA »: the people are left
/// out.
pub(in crate::app) fn ai_members(
    ui: &mut egui::Ui,
    team: &Team,
    offer: &Offer,
) -> Option<TeamAct> {
    let mut act = None;
    for (i, m) in team.members.iter().enumerate() {
        if !m.ai.is_empty() {
            ui.push_id(("member", i), |ui| member_row(ui, i, m, offer, &mut act));
        }
    }
    add_member(ui, team, offer, false, &mut act);
    auto_ai_row(ui, team, &mut act);
    act
}

/// « Automatique »: the team chooses which of its AIs takes a task. Nothing while there is
/// only one to choose from.
fn auto_ai_row(ui: &mut egui::Ui, team: &Team, act: &mut Option<TeamAct>) {
    let ais = team.members.iter().filter(|m| !m.ai.is_empty()).count();
    if ais < 2 && !team.auto_ai {
        return;
    }
    let name = crate::tr!("Choix de l'IA : automatique", "Choice of the AI: automatic");
    let help = if team.auto_ai {
        crate::tr!(
            "Pour chaque tâche, une IA de cette équipe, selon la difficulté, les images à regarder et ce qui reste de son abonnement. L'IA que tu choisis pour une tâche passe toujours avant.",
            "For each task, an AI of this team, from how hard it is, the pictures to look at and what is left of its subscription. The AI you choose for a task always comes first."
        )
    } else {
        crate::tr!(
            "Désactivé : l'IA du projet si elle est dans l'équipe, sinon la première de la liste qui peut travailler ici.",
            "Off: the project's AI if it is in the team, else the first of the list that can work here."
        )
    };
    let (_, look) = super::screen_look();
    let mut on = team.auto_ai;
    let r = kit::setting_row(ui, name, Some(help), |ui| {
        super::named(ui, name, |ui| super::switch(ui, &mut on, &look))
    });
    if r.changed() {
        *act = Some(TeamAct::AutoAi(on));
    }
}

/// A member's row: their chip and name; for an AI, the account it works on; then « × ».
fn member_row(
    ui: &mut egui::Ui,
    i: usize,
    m: &crate::model::TeamMember,
    offer: &Offer,
    act: &mut Option<TeamAct>,
) {
    let ai = ai_of(&m.ai);
    let name = if !m.ai.is_empty() {
        ai.map_or(m.ai.clone(), |a| a.label().to_string())
    } else {
        offer
            .people
            .iter()
            .find(|(id, _)| *id == m.person)
            .map_or_else(|| m.person.chars().take(8).collect(), |(_, n)| n.clone())
    };
    let color = (!m.ai.is_empty()).then(|| ai.map_or(palette::ACCENT, palette::ai));
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.spacing_mut().item_spacing.x = 10.0;
        kit::member_chip(
            ui,
            &kit::Member {
                name: &name,
                ai: color,
            },
            24.0,
        );
        ui.label(
            RichText::new(&name)
                .font(typo::medium(typo::TEXT))
                .color(palette::TEXT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let says = crate::trf!("Retirer {name} de l'équipe", "Remove {name} from the team");
            if remove_button(ui, &says) {
                *act = Some(TeamAct::Remove(i));
            }
            if m.ai.is_empty() {
                return;
            }
            let usual = crate::tr!("Compte habituel", "Usual account");
            let accounts = offer
                .accounts
                .iter()
                .find(|(k, _)| *k == m.ai)
                .map(|(_, l)| l.as_slice())
                .unwrap_or_default();
            if ai == Some(Ai::OpenCode) {
                model_choice(ui, m, &offer.models, act);
                return;
            }
            if accounts.is_empty() {
                caption(ui, usual);
                return;
            }
            let shown = accounts
                .iter()
                .find(|(id, _)| *id == m.account)
                .map_or(usual, |(_, n)| n.as_str());
            let r = egui::ComboBox::from_id_salt("account")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    let choices = std::iter::once(("", usual))
                        .chain(accounts.iter().map(|(id, n)| (id.as_str(), n.as_str())));
                    for (id, n) in choices {
                        if ui.selectable_label(m.account == id, n).clicked() && m.account != id {
                            *act = Some(TeamAct::Account {
                                ai: m.ai.clone(),
                                account: id.into(),
                            });
                        }
                    }
                });
            named(
                &r.response,
                &crate::trf!("Compte de {name} : {shown}", "{name}'s account: {shown}"),
            );
        });
    });
}

/// The model OpenCode works with in the team, among those of the providers connected in it.
fn model_choice(
    ui: &mut egui::Ui,
    m: &crate::model::TeamMember,
    models: &[crate::catalog::ModelInfo],
    act: &mut Option<TeamAct>,
) {
    use crate::catalog::{by_provider, provider_label};
    let usual = crate::tr!("Modèle réglé dans OpenCode", "Model set in OpenCode");
    if models.is_empty() && m.model.is_empty() {
        caption(ui, usual);
        return;
    }
    let shown = if m.model.is_empty() { usual } else { &m.model };
    let mut pick = |ui: &mut egui::Ui, id: &str, label: &str| {
        if ui.selectable_label(m.model == id, label).clicked() && m.model != id {
            *act = Some(TeamAct::Model {
                ai: m.ai.clone(),
                model: id.into(),
            });
        }
    };
    let r = egui::ComboBox::from_id_salt("model")
        .selected_text(shown)
        .height(320.0)
        .show_ui(ui, |ui| {
            pick(ui, "", usual);
            for (provider, list) in by_provider(models) {
                subtitle(ui, provider_label(provider));
                for x in list {
                    pick(ui, &x.id, &x.label);
                }
            }
        });
    named(
        &r.response,
        &crate::trf!("Modèle d'OpenCode : {shown}", "OpenCode's model: {shown}"),
    );
}

/// « Ajouter un membre »: the people (`with_people`), then the AIs, not in the team yet.
fn add_member(
    ui: &mut egui::Ui,
    team: &Team,
    offer: &Offer,
    with_people: bool,
    act: &mut Option<TeamAct>,
) {
    let people: Vec<&(String, String)> = offer
        .people
        .iter()
        .filter(|(id, _)| with_people && !team.has_person(id))
        .collect();
    let ais: Vec<Ai> = offer
        .ais
        .iter()
        .copied()
        .filter(|a| !team.has_ai(a.key()))
        .collect();
    // Without an AI installed, the caption at the end says it better.
    let none_here = !with_people && !offer.looking && offer.ais.is_empty();
    ui.horizontal(|ui| {
        if people.is_empty() && ais.is_empty() && !none_here {
            caption(
                ui,
                if offer.looking {
                    crate::tr!(
                        "Recherche des IA installées…",
                        "Checking for installed AIs…"
                    )
                } else if !with_people {
                    crate::tr!(
                        "Toutes tes IA sont déjà dans l'équipe.",
                        "All your AIs are in the team already."
                    )
                } else {
                    crate::tr!(
                        "Tout le monde est déjà dans l'équipe.",
                        "Everyone is in the team already."
                    )
                },
            );
            return;
        }
        if !people.is_empty() || !ais.is_empty() {
            let add = if with_people {
                crate::tr!("Ajouter un membre…", "Add a member…")
            } else {
                crate::tr!("Ajouter une IA…", "Add an AI…")
            };
            let r = egui::ComboBox::from_id_salt("add-member")
                .selected_text(add)
                .show_ui(ui, |ui| {
                    for (id, name) in &people {
                        if ui.selectable_label(false, name.as_str()).clicked() {
                            *act = Some(TeamAct::AddPerson(id.clone()));
                        }
                    }
                    for a in &ais {
                        let label = crate::trf!("{} (IA)", "{} (AI)", a.label());
                        if ui.selectable_label(false, label).clicked() {
                            *act = Some(TeamAct::AddAi(a.key().into()));
                        }
                    }
                });
            named(&r.response, add);
        }
        if offer.ais.is_empty() && !offer.looking {
            caption(
                ui,
                crate::tr!(
                    "Aucune IA installée ne lance de session : Réglages › IA et comptes.",
                    "No installed AI runs sessions: Settings › AIs and accounts."
                ),
            );
        }
    });
}

/// The team's skills, each with « × », then « Ajouter un skill » with the skills installed
/// it doesn't have.
fn team_skills(ui: &mut egui::Ui, team: &Team, offer: &Offer, act: &mut Option<TeamAct>) {
    let has = |n: &str| team.skills.iter().any(|s| s.eq_ignore_ascii_case(n));
    let more: Vec<&String> = offer.skills.iter().filter(|s| !has(s)).collect();
    ui.horizontal_wrapped(|ui| {
        for s in &team.skills {
            egui::Frame::new()
                .fill(palette::RAISED)
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(s)
                            .font(typo::text(typo::CAPTION))
                            .color(palette::TEXT),
                    );
                    let says = crate::trf!("Retirer le skill {s}", "Remove the skill {s}");
                    if remove_button(ui, &says) {
                        *act = Some(TeamAct::Skill(s.clone()));
                    }
                });
        }
        if !more.is_empty() {
            let add = crate::tr!("Ajouter un skill…", "Add a skill…");
            let r = egui::ComboBox::from_id_salt("add-skill")
                .selected_text(add)
                .height(320.0)
                .show_ui(ui, |ui| {
                    for s in &more {
                        if ui.selectable_label(false, s.as_str()).clicked() {
                            *act = Some(TeamAct::Skill((*s).clone()));
                        }
                    }
                });
            named(&r.response, add);
        } else if team.skills.is_empty() {
            caption(
                ui,
                crate::tr!(
                    "Aucun skill sur cet ordinateur : l'écran Skills en propose.",
                    "No skill on this computer: the Skills screen offers some."
                ),
            );
        }
    });
}

impl NotesApp {
    /// « Équipes »: a card per team of the space, its changes kept at once.
    pub(super) fn team_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Équipes", "Teams"), t, l);
        caption(
            ui,
            crate::tr!(
                "Qui travaille dans chaque équipe, avec quelle IA et quels skills. Les autres membres de l'espace voient les mêmes équipes.",
                "Who works in each team, with which AI and which skills. The space's other members see the same teams."
            ),
        );
        ui.add_space(8.0);
        if self.ws.teams.is_empty() {
            caption(
                ui,
                crate::tr!("Cet espace n'a pas d'équipe.", "This space has no team."),
            );
            return;
        }
        let offer = self.team_offer(ui.ctx());
        let mut changed = None;
        for (i, team) in self.ws.teams.iter().enumerate() {
            if let Some(a) = team_card(ui, team, &offer) {
                changed = Some((i, a));
            }
            ui.add_space(12.0);
        }
        match changed {
            Some((_, TeamAct::Prepare)) => self.show_design_team(),
            Some((i, a)) => self.change_team(i, &a),
            None => {}
        }
    }

    /// The change asked made to the team at `i` of the space, kept at once.
    pub(in crate::app) fn change_team(&mut self, i: usize, act: &TeamAct) {
        if self.ws.teams.get_mut(i).is_some_and(|t| apply(t, act)) {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// What the team cards offer, from the space, the AIs found and this computer's skills.
    pub(in crate::app) fn team_offer(&mut self, ctx: &egui::Context) -> Offer {
        use crate::auto::Agent;
        let me = crate::app::members_ui::my_id(ctx);
        let people = space_people(&self.ws, &me, &self.my_name());
        let states = self.ais.states.lock_or_recover().clone();
        let ais = states
            .as_deref()
            .map(crate::app::first_run::wizard::team_ais)
            .unwrap_or_default();
        let accounts = Ai::ALL
            .into_iter()
            .filter_map(|ai| {
                let agent = Agent::ALL
                    .into_iter()
                    .find(|a| a.ai() == ai && crate::accounts::home_var(*a).is_some())?;
                let list: Vec<(String, String)> = self
                    .ais
                    .added
                    .accounts_of(agent)
                    .into_iter()
                    .map(|a| (a.id, a.name))
                    .collect();
                Some((ai.key().to_string(), list))
            })
            .collect();
        if self.skills_seen.is_none() {
            let projects = self.project_folders();
            self.skills_seen = Some((Instant::now(), crate::skills::installed(&projects)));
        }
        let mut skills: Vec<String> = self
            .skills_seen
            .iter()
            .flat_map(|(_, s)| s)
            .map(|s| s.name.clone())
            .collect();
        skills.sort_by_key(|s| s.to_lowercase());
        skills.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let models = if ais.contains(&Ai::OpenCode) {
            let ctx = ctx.clone();
            crate::catalog::opencode_connected(move || ctx.request_repaint())
        } else {
            Vec::new()
        };
        Offer {
            models,
            people,
            ais,
            looking: states.is_none(),
            accounts,
            skills,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        team: Team,
        offer: Offer,
        act: Option<TeamAct>,
    }

    fn harness(team: Team, offer: Offer) -> Harness<'static, S> {
        let mut h = Harness::builder().with_size([640.0, 420.0]).build_ui_state(
            |ui, s: &mut S| {
                crate::app::setup_fonts(ui.ctx());
                if let Some(a) = team_card(ui, &s.team, &s.offer) {
                    s.act = Some(a);
                }
            },
            S {
                team,
                offer,
                act: None,
            },
        );
        h.run();
        h
    }

    /// A click, then enough frames that the next one isn't taken for a double click.
    fn click(h: &mut Harness<'static, S>, label: &str) {
        h.get_by_label(label).click();
        for _ in 0..24 {
            h.step();
        }
    }

    fn offer() -> Offer {
        Offer {
            people: vec![
                ("cle-a".into(), "Alice".into()),
                ("cle-b".into(), "Bruno".into()),
            ],
            ais: vec![Ai::ClaudeCode, Ai::Codex],
            looking: false,
            accounts: vec![(
                Ai::ClaudeCode.key().into(),
                vec![("pro-2".into(), "Travail".into())],
            )],
            skills: vec!["code-review".into(), "tdd".into()],
            ..Default::default()
        }
    }

    fn dev() -> Team {
        let mut t = crate::teams::defaults().remove(1);
        t.add_person("cle-a");
        t.add_ai(Ai::ClaudeCode.key());
        t.toggle_skill("tdd");
        t
    }

    #[test]
    fn the_card_shows_the_members_with_the_ais_account_and_the_skills() {
        let h = harness(dev(), offer());
        // A person's chip and name both say it.
        h.get_by_role_and_label(egui::Role::Label, "Alice");
        h.get_by_label("Claude Code (IA)");
        h.get_by_label("Compte de Claude Code : Compte habituel");
        h.get_by_label("tdd");
        h.get_by_label("Ajouter un membre…");
        h.get_by_label("Ajouter un skill…");
    }

    #[test]
    fn a_member_a_skill_and_a_colour_change_from_the_card() {
        let mut h = harness(dev(), offer());
        click(&mut h, "Retirer Alice de l'équipe");
        assert_eq!(h.state().act, Some(TeamAct::Remove(0)));
        click(&mut h, "Retirer le skill tdd");
        assert_eq!(h.state().act, Some(TeamAct::Skill("tdd".into())));
        click(&mut h, "Couleur #22D3EE");
        assert_eq!(h.state().act, Some(TeamAct::Color("#22D3EE".into())));
        // Each act changes the team.
        let mut t = dev();
        for a in [
            TeamAct::Remove(0),
            TeamAct::Skill("tdd".into()),
            TeamAct::Color("#22D3EE".into()),
            TeamAct::AddAi(Ai::Codex.key().into()),
            TeamAct::AddPerson("cle-b".into()),
            TeamAct::Account {
                ai: Ai::ClaudeCode.key().into(),
                account: "pro-2".into(),
            },
        ] {
            assert!(apply(&mut t, &a), "{a:?}");
        }
        assert!(t.skills.is_empty());
        assert_eq!(t.color, "#22D3EE");
        assert_eq!(t.members.len(), 3);
        assert_eq!(t.members[0].account, "pro-2");
    }

    /// Offered once there are several AIs to choose from, off until then.
    #[test]
    fn a_team_of_several_ais_can_choose_by_itself() {
        const AUTO: &str = "Choix de l'IA : automatique";
        let switch = |h: &Harness<'static, S>| {
            h.query_by_role_and_label(egui::Role::Switch, AUTO).is_some()
        };
        let mut t = dev();
        assert!(!t.auto_ai && !switch(&harness(t.clone(), offer())));
        t.add_ai(Ai::Codex.key());
        let mut h = harness(t.clone(), offer());
        h.get_by_role_and_label(egui::Role::Switch, AUTO).click();
        h.run();
        assert_eq!(h.state().act, Some(TeamAct::AutoAi(true)));
        assert!(apply(&mut t, &TeamAct::AutoAi(true)) && !apply(&mut t, &TeamAct::AutoAi(true)));
        assert!(t.auto_ai);
        // Still there to be switched off once a single AI is left.
        t.remove_member(1);
        assert!(switch(&harness(t, offer())));
    }

    #[test]
    fn opencodes_model_is_chosen_among_those_connected() {
        let mut t = crate::teams::defaults().remove(1);
        t.add_ai(Ai::OpenCode.key());
        // Nothing read yet: nothing to choose.
        let h = harness(t.clone(), offer());
        h.get_by_label("Modèle réglé dans OpenCode");
        let mut o = offer();
        o.models = vec![crate::catalog::ModelInfo {
            id: "github-copilot/gpt-6".into(),
            label: "gpt-6".into(),
            needs_higher_plan: false,
            tier: crate::catalog::Tier::High,
            cost_cents: 0,
        }];
        let mut h = harness(t.clone(), o);
        click(&mut h, "Modèle d'OpenCode : Modèle réglé dans OpenCode");
        h.get_by_label("GitHub Copilot");
        click(&mut h, "gpt-6");
        let act = h.state().act.clone().unwrap();
        assert!(apply(&mut t, &act) && !apply(&mut t, &act));
        assert_eq!(t.members.last().unwrap().model, "github-copilot/gpt-6");
    }

    #[test]
    fn only_the_design_team_has_a_screen_to_prepare_it() {
        const OPEN: &str = "Préparer ses outils et ses maquettes";
        assert!(harness(dev(), offer()).query_by_label(OPEN).is_none());
        let mut design = crate::teams::defaults().remove(0);
        let mut h = harness(design.clone(), offer());
        click(&mut h, OPEN);
        assert_eq!(h.state().act, Some(TeamAct::Prepare));
        assert!(!apply(&mut design, &TeamAct::Prepare));
        assert!(apply(&mut design, &TeamAct::Mockups(1)) && design.mockups() == 1);
    }

    #[test]
    fn a_member_is_added_from_the_list() {
        let mut h = harness(crate::teams::defaults().remove(0), offer());
        h.get_by_label("Personne dans cette équipe pour l'instant.");
        click(&mut h, "Ajouter un membre…");
        click(&mut h, "Bruno");
        assert_eq!(h.state().act, Some(TeamAct::AddPerson("cle-b".into())));
    }

    #[test]
    fn the_people_are_the_projects_and_the_person_here() {
        let mut ws = Workspace::default();
        let id = ws.create_project("P", "");
        let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
        for (id, name, ai) in [
            ("k1", "Zoé", ""),
            ("k2", "", ""),
            ("k3", "Claude", "claude"),
        ] {
            pr.members.push(crate::project::ProjectMember {
                id: id.into(),
                name: name.into(),
                ai: ai.into(),
                role: Default::default(),
            });
        }
        let people = space_people(&ws, "moi", "Damien");
        let names: Vec<&str> = people.iter().map(|(_, n)| n.as_str()).collect();
        // By name, an AI left out, a person without a name by the start of their key.
        assert_eq!(names, ["Damien", "k2", "Zoé"]);
    }
}
