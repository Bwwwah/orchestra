//! The screen that makes the Design team ready (`View::DesignTeam`): the drawing tools on this
//! computer, the AI that draws, its two skills, and how many mockups it prepares for a task.
//! Reached from its card in Réglages › Espace et membres, and from the navigation column while
//! no AI works in it.
//!
//! The AI, the skills and the number of mockups are the team's (`model::Team`), shared with the
//! space. A skill switched on here is fetched into Orchestra and checked, never switched on for
//! the person's own AIs; it serves the team's sessions once the person allowed it in its usual
//! request (`ask_alone`).

use super::parts::kit;
use super::settings::SettingsTab;
use super::settings::teams::{self, Offer, TeamAct, caption};
use super::style::{palette, typo};
use super::*;
use crate::craft::Found;
use crate::model::Team;
use crate::skills::autonomous;
use crate::skills::github::{self, Added};
use crate::skills::packs::{self, PackSkill};
use crate::skills::scan::Verdict;
use std::sync::{Arc, Mutex};

/// The skills are read again this often while the screen is shown.
const LOOK_EVERY: Duration = Duration::from_secs(3);
/// Two columns from this width on.
const TWO_COLUMNS: f32 = 820.0;
const MAX_W: f32 = 1100.0;
const GAP: f32 = 18.0;
/// The skills offered, by name.
const SKILLS: [&str; 2] = ["impeccable", "frontend-design"];
/// The apps offered: their id in `craft::APPS`, and whether they are advised.
const APPS: [(&str, bool); 4] = [
    ("figcraft", true),
    ("vectorcraft", true),
    ("photocraft", false),
    ("designcraft", false),
];

/// What an app is for, for this team.
fn app_use(id: &str) -> &'static str {
    match id {
        "figcraft" => crate::tr!(
            "Dessine les maquettes des écrans.",
            "Draws the mockups of the screens."
        ),
        "vectorcraft" => crate::tr!(
            "Dessine les icônes et les logos.",
            "Draws the icons and the logos."
        ),
        "photocraft" => crate::tr!(
            "Prépare et retouche les images.",
            "Prepares and edits images."
        ),
        "designcraft" => crate::tr!(
            "Met en page les affiches et les documents.",
            "Lays out posters and documents."
        ),
        _ => "",
    }
}

/// Where an app stands on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    /// Not known yet.
    Looking,
    Missing,
    /// Installed, switched off in the settings.
    Off,
    On,
}

/// Where a skill stands on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SkillNow {
    /// Not in Orchestra.
    Missing,
    Fetching,
    /// Checked, not allowed for an AI working alone.
    Waiting,
    /// Its check found a danger.
    Danger,
    Ready,
}

/// What the screen shows besides the team.
struct Page {
    offer: Offer,
    /// In `APPS`' order.
    tools: Vec<Tool>,
    /// In `SKILLS`' order.
    skills: Vec<SkillNow>,
}

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Team(TeamAct),
    /// Réglages › Apps Craft.
    Apps,
    Dashboard,
    /// The switch of a skill, by its place in `SKILLS`.
    Switch(usize),
    Fetch(usize),
    Allow(usize),
}

/// The skills fetched: their name, and why it failed.
type Fetched = Arc<Mutex<Vec<(&'static str, Result<(), String>)>>>;

#[derive(Default)]
pub(super) struct DesignUi {
    /// The skills of Orchestra as last read.
    look: Option<(Instant, Vec<Added>)>,
    fetching: Vec<&'static str>,
    fetched: Fetched,
}

fn has_skill(team: &Team, name: &str) -> bool {
    team.skills
        .iter()
        .any(|s| s.trim().eq_ignore_ascii_case(name))
}

/// Where the skill `name` stands among those `added` to Orchestra.
fn skill_now(name: &str, added: &[Added]) -> SkillNow {
    let mut same = added.iter();
    let Some(a) = same.find(|a| a.fetched.name.eq_ignore_ascii_case(name)) else {
        return SkillNow::Missing;
    };
    if autonomous::validated_as_listed(&a.fetched) {
        return SkillNow::Ready;
    }
    match a.fetched.scan.as_ref().map(|r| r.verdict()) {
        Some(Verdict::Danger) => SkillNow::Danger,
        _ => SkillNow::Waiting,
    }
}

/// Where the app `id` stands, from what was `found` and whether it is switched on.
fn tool_now(id: &str, found: Option<&[Found]>, on: bool) -> Tool {
    let Some(found) = found else {
        return Tool::Looking;
    };
    match found.iter().find(|f| f.app.id == id) {
        Some(f) if f.cli.is_some() && on => Tool::On,
        Some(f) if f.cli.is_some() => Tool::Off,
        _ => Tool::Missing,
    }
}

/// Fetches `skill` into Orchestra, checked as it is staged. One come there meanwhile is kept
/// as it is.
fn fetch(skill: PackSkill) -> Result<(), String> {
    let wanted = packs::Pack::wanted(&[skill]);
    let mut pending = github::preview_folders(&wanted, &github::store_dir())?;
    pending.skills.retain(|s| s.replaces.is_empty());
    if pending.skills.is_empty() {
        return Ok(());
    }
    pending.install().map(|_| ())
}

fn words(ui: &mut egui::Ui, said: &str, font: FontId, ink: Color32) {
    ui.add(egui::Label::new(RichText::new(said).font(font).color(ink)).wrap());
}

fn card(ui: &mut egui::Ui, title: &str, help: &str, add: impl FnOnce(&mut egui::Ui)) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        words(ui, title, typo::title(typo::CARD_TITLE), palette::TEXT);
        caption(ui, help);
        add(ui);
    });
}

/// « Ses outils de dessin ».
fn tools_card(ui: &mut egui::Ui, tools: &[Tool], asked: &mut Option<Asked>) {
    let help = crate::tr!(
        "Des apps gratuites que l'IA pilote elle-même pour dessiner.",
        "Free apps the AI drives itself to draw."
    );
    card(
        ui,
        crate::tr!("Ses outils de dessin", "Its drawing tools"),
        help,
        |ui| {
            for ((id, advised), now) in APPS.iter().zip(tools) {
                let label = crate::craft::app(id).map_or(*id, |a| a.label);
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // As high as its words, so that what the app is for stays close.
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.label(
                        RichText::new(label)
                            .font(typo::semibold(typo::TEXT))
                            .color(palette::TEXT),
                    );
                    let small = |ui: &mut egui::Ui, said: &str, ink| {
                        ui.label(
                            RichText::new(said)
                                .font(typo::medium(typo::CAPTION))
                                .color(ink),
                        );
                    };
                    if *advised {
                        small(
                            ui,
                            crate::tr!("conseillée", "advised"),
                            palette::ACCENT_LIGHT,
                        );
                    }
                    let (said, ink) = match now {
                        Tool::Looking => {
                            (crate::tr!("Recherche…", "Looking…"), palette::TEXT_FAINT)
                        }
                        Tool::Missing => (
                            crate::tr!("Pas installée", "Not installed"),
                            palette::TEXT_FAINT,
                        ),
                        Tool::Off => (
                            crate::tr!("Installée, mais coupée", "Installed, but off"),
                            palette::BLOCKED,
                        ),
                        Tool::On => (crate::tr!("Installée", "Installed"), palette::DONE),
                    };
                    small(ui, said, ink);
                });
                words(ui, app_use(id), typo::text(13.0), palette::TEXT_SECOND);
                ui.spacing_mut().item_spacing.y = 8.0;
            }
            ui.add_space(4.0);
            if kit::button(
                ui,
                crate::tr!("Voir les apps Craft", "See the Crafting Apps"),
                false,
            )
            .clicked()
            {
                *asked = Some(Asked::Apps);
            }
        },
    );
}

/// « Qui dessine ».
fn who_card(ui: &mut egui::Ui, team: &Team, offer: &Offer, asked: &mut Option<Asked>) {
    let help = crate::tr!(
        "L'IA qui prend les tâches de l'équipe, et le compte qu'elle utilise.",
        "The AI that takes the team's tasks, and the account it uses."
    );
    card(ui, crate::tr!("Qui dessine", "Who draws"), help, |ui| {
        if !team.any_ai() {
            let said = crate::tr!(
                "Aucune IA pour l'instant : choisis celle qui dessinera.",
                "No AI yet: choose the one that will draw."
            );
            words(ui, said, typo::text(13.0), palette::BLOCKED);
        }
        if let Some(act) = teams::ai_members(ui, team, offer) {
            *asked = Some(Asked::Team(act));
        }
    });
}

/// « Ses skills »: a switch each, and what is left to do for the one switched on.
fn skills_card(ui: &mut egui::Ui, team: &Team, now: &[SkillNow], asked: &mut Option<Asked>) {
    let help = crate::tr!(
        "Des consignes de design que l'IA suit. Chacun est contrôlé à son arrivée, puis tu l'autorises.",
        "Design instructions the AI follows. Each is checked as it arrives, then you allow it."
    );
    let (_, look) = super::settings::screen_look();
    card(ui, crate::tr!("Ses skills", "Its skills"), help, |ui| {
        for (i, (name, now)) in SKILLS.iter().zip(now).enumerate() {
            ui.push_id(("design-skill", i), |ui| {
                let on = has_skill(team, name);
                let says = packs::find(name).map(|s| s.summary());
                kit::setting_row(ui, name, says, |ui| {
                    let mut v = on;
                    let r = super::settings::named(ui, name, |ui| {
                        super::settings::switch(ui, &mut v, &look)
                    });
                    if r.changed() {
                        *asked = Some(Asked::Switch(i));
                    }
                });
                if on {
                    skill_state(ui, i, name, *now, asked);
                }
            });
        }
    });
}

/// Under a skill switched on: where it stands, and the button of what comes next.
fn skill_state(ui: &mut egui::Ui, i: usize, name: &str, now: SkillNow, asked: &mut Option<Asked>) {
    let (said, ink) = match now {
        SkillNow::Missing => (
            crate::tr!(
                "Pas encore dans Orchestra sur cet ordinateur : l'équipe travaille sans lui.",
                "Not in Orchestra yet on this computer: the team works without it."
            ),
            palette::BLOCKED,
        ),
        SkillNow::Fetching => (
            crate::tr!("Téléchargement et contrôle…", "Downloading and checking…"),
            palette::TEXT_SECOND,
        ),
        SkillNow::Waiting => (
            crate::tr!(
                "Contrôlé. Il servira à l'équipe quand tu l'auras autorisé.",
                "Checked. The team will use it once you allow it."
            ),
            palette::BLOCKED,
        ),
        SkillNow::Danger => (
            crate::tr!(
                "Le contrôle a trouvé un danger : l'équipe travaille sans lui.",
                "The check found a danger: the team works without it."
            ),
            palette::DANGER,
        ),
        SkillNow::Ready => (
            crate::tr!("Prêt : l'équipe s'en sert.", "Ready: the team uses it."),
            palette::DONE,
        ),
    };
    words(ui, said, typo::text(13.0), ink);
    let (label, full, then) = match now {
        SkillNow::Missing => (
            crate::tr!("Télécharger", "Download"),
            crate::trf!("Télécharger « {name} »", "Download « {name} »"),
            Asked::Fetch(i),
        ),
        SkillNow::Waiting => (
            crate::tr!("Autoriser…", "Allow…"),
            crate::trf!("Autoriser « {name} »", "Allow « {name} »"),
            Asked::Allow(i),
        ),
        _ => return,
    };
    let r = kit::accent_button(ui, label);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &full));
    if r.clicked() {
        *asked = Some(then);
    }
}

/// « Ce qu'elle te propose ».
fn mockups_card(ui: &mut egui::Ui, team: &Team, asked: &mut Option<Asked>) {
    let title = crate::tr!("Ce qu'elle te propose", "What it offers you");
    let help = crate::tr!(
        "Le nombre de maquettes préparées pour une tâche.",
        "How many mockups are prepared for a task."
    );
    card(ui, title, help, |ui| {
        let mut n = team.mockups();
        let choices = [
            (1, crate::tr!("1 maquette", "1 mockup")),
            (2, crate::tr!("2 pistes", "2 options")),
            (3, crate::tr!("3 pistes", "3 options")),
        ];
        if kit::segmented(ui, &mut n, &choices).changed() {
            *asked = Some(Asked::Team(TeamAct::Mockups(n)));
        }
        let said = if n == 1 {
            crate::tr!(
                "Une seule maquette, à valider.",
                "A single mockup, to approve."
            )
        } else {
            crate::tr!(
                "Des maquettes différentes, pour choisir celle que tu préfères.",
                "Different mockups, to choose the one you prefer."
            )
        };
        words(ui, said, typo::text(13.0), palette::TEXT_SECOND);
    });
}

/// The title, then the four cards: the tools beside the three others, or all in one column
/// when there is no room for two.
fn screen(ui: &mut egui::Ui, team: &Team, page: &Page) -> Option<Asked> {
    let mut asked = None;
    words(
        ui,
        crate::tr!("Équipe Design", "Design team"),
        typo::title(typo::SCREEN_TITLE),
        palette::TEXT,
    );
    ui.add_space(4.0);
    let said = crate::tr!(
        "Prépare l'équipe qui dessine tes écrans avant le développement.",
        "Prepare the team that draws your screens before the development."
    );
    words(ui, said, typo::text(typo::TEXT), palette::TEXT_SECOND);
    ui.add_space(8.0);
    let board = crate::tr!("Voir son tableau de bord", "See its dashboard");
    if kit::button(ui, board, false).clicked() {
        asked = Some(Asked::Dashboard);
    }
    ui.add_space(GAP);
    let w = ui.available_width();
    let others = |ui: &mut egui::Ui, asked: &mut Option<Asked>| {
        who_card(ui, team, &page.offer, asked);
        ui.add_space(GAP);
        skills_card(ui, team, &page.skills, asked);
        ui.add_space(GAP);
        mockups_card(ui, team, asked);
    };
    if w < TWO_COLUMNS {
        tools_card(ui, &page.tools, &mut asked);
        ui.add_space(GAP);
        others(ui, &mut asked);
        return asked;
    }
    let half = egui::vec2((w - GAP) / 2.0, 0.0);
    let down = egui::Layout::top_down(egui::Align::Min);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.allocate_ui_with_layout(half, down, |ui| {
            ui.set_width(half.x);
            ui.spacing_mut().item_spacing.x = 8.0;
            tools_card(ui, &page.tools, &mut asked);
        });
        ui.allocate_ui_with_layout(half, down, |ui| {
            ui.set_width(half.x);
            ui.spacing_mut().item_spacing.x = 8.0;
            others(ui, &mut asked);
        });
    });
    asked
}

impl NotesApp {
    /// Shows the screen that prepares the Design team.
    pub(super) fn show_design_team(&mut self) {
        self.leave_settings();
        self.view = View::DesignTeam;
    }

    pub(super) fn design_team_screen(&mut self, ui: &mut egui::Ui) {
        // Dark only, whatever the theme.
        style::skin(ui);
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let at = self
            .ws
            .teams
            .iter()
            .position(|t| t.id == crate::teams::DESIGN);
        let page = at.map(|_| self.design_page(&ctx));
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("design-team")
            .show(ui, |ui| {
                let pad = if full.width() < 560.0 { 16 } else { 32 };
                let frame = egui::Frame::new().inner_margin(egui::Margin::same(pad));
                let inner = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width().min(MAX_W));
                    match (at, &page) {
                        (Some(i), Some(page)) => screen(ui, &self.ws.teams[i], page),
                        _ => {
                            let said = crate::tr!(
                                "Cet espace n'a pas d'équipe Design.",
                                "This space has no Design team."
                            );
                            words(ui, said, typo::text(typo::TEXT), palette::TEXT_SECOND);
                            None
                        }
                    }
                });
                inner.inner
            })
            .inner;
        if let (Some(i), Some(asked)) = (at, asked) {
            self.design_asked(&ctx, i, asked);
        }
    }

    fn design_page(&mut self, ctx: &egui::Context) -> Page {
        self.design_fetched();
        let ui = &mut self.design_team;
        ctx.request_repaint_after(LOOK_EVERY);
        if ui
            .look
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= LOOK_EVERY)
        {
            ui.look = Some((Instant::now(), github::added(&github::store_dir())));
        }
        let added = ui.look.as_ref().map_or(&[][..], |(_, a)| a);
        let skills = SKILLS.map(|name| match ui.fetching.contains(&name) {
            true => SkillNow::Fetching,
            false => skill_now(name, added),
        });
        let on = APPS.map(|(id, _)| self.ws.settings.craft_enabled(id));
        let found = self.craft_seen(ctx);
        let tools = APPS.iter().zip(on);
        let tools = tools.map(|((id, _), on)| tool_now(id, found, on)).collect();
        Page {
            offer: self.team_offer(ctx),
            tools,
            skills: skills.to_vec(),
        }
    }

    /// Reads what the skills fetched gave.
    fn design_fetched(&mut self) {
        let got = std::mem::take(&mut *self.design_team.fetched.lock_or_recover());
        for (name, r) in got {
            self.design_team.fetching.retain(|n| *n != name);
            self.design_team.look = None;
            // The screens of the skills list them again.
            self.skills_seen = None;
            if let Err(e) = r {
                self.fail(crate::trf!(
                    "« {name} » n'est pas téléchargé : {e}",
                    "« {name} » isn't downloaded: {e}"
                ));
            }
        }
    }

    fn design_fetch(&mut self, ctx: &egui::Context, name: &'static str) {
        let ui = &mut self.design_team;
        let Some(skill) = packs::find(name).filter(|_| !ui.fetching.contains(&name)) else {
            return;
        };
        ui.fetching.push(name);
        let (fetched, c) = (ui.fetched.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = fetch(skill);
            fetched.lock_or_recover().push((name, r));
            c.request_repaint();
        });
    }

    /// Does what was `asked` for the Design team, at `i` in the space's teams.
    fn design_asked(&mut self, ctx: &egui::Context, i: usize, asked: Asked) {
        match asked {
            Asked::Team(act) => self.change_team(i, &act),
            Asked::Apps => self.open_settings(SettingsTab::Craft),
            Asked::Dashboard => self.show_team_dashboard(crate::teams::DESIGN.into()),
            Asked::Switch(k) => {
                let name = SKILLS[k];
                self.change_team(i, &TeamAct::Skill(name.into()));
                let added = self.design_team.look.as_ref().map_or(&[][..], |(_, a)| a);
                let missing = skill_now(name, added) == SkillNow::Missing;
                if missing && has_skill(&self.ws.teams[i], name) {
                    self.design_fetch(ctx, name);
                }
            }
            Asked::Fetch(k) => self.design_fetch(ctx, SKILLS[k]),
            Asked::Allow(k) => {
                self.design_team.look = None;
                self.ask_alone("", SKILLS[k]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Ai;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    struct S {
        team: Team,
        page: Page,
        asked: Option<Asked>,
    }

    fn design() -> Team {
        crate::teams::defaults().remove(0)
    }

    fn page(tool: Tool, skill: SkillNow) -> Page {
        Page {
            offer: Offer {
                people: vec![("cle-a".into(), "Alice".into())],
                ais: vec![Ai::ClaudeCode, Ai::Codex],
                ..Default::default()
            },
            tools: vec![tool; APPS.len()],
            skills: vec![skill; SKILLS.len()],
        }
    }

    fn harness(team: Team, page: Page, width: f32) -> Harness<'static, S> {
        let mut h = Harness::builder()
            .with_size([width, 1500.0])
            .build_ui_state(
                |ui, s: &mut S| {
                    if crate::app::fonts_ready(ui) {
                        style::skin(ui);
                        if let Some(a) = screen(ui, &s.team, &s.page) {
                            s.asked = Some(a);
                        }
                    }
                },
                S {
                    team,
                    page,
                    asked: None,
                },
            );
        h.run();
        h
    }

    fn click(h: &mut Harness<'static, S>, label: &str) -> Option<Asked> {
        h.get_by_label(label).click();
        for _ in 0..24 {
            h.step();
        }
        h.state_mut().asked.take()
    }

    #[test]
    fn the_four_cards_are_on_two_columns_or_one() {
        for (width, two) in [(1000.0, true), (420.0, false)] {
            let h = harness(design(), page(Tool::Missing, SkillNow::Missing), width);
            let at = |label: &str| h.get_by_label(label).rect();
            let tools = at("Ses outils de dessin");
            let who = at("Qui dessine");
            assert_eq!((who.top() - tools.top()).abs() < 1.0, two, "{width}");
            assert_eq!(who.left() > tools.right(), two, "{width}");
            assert!(at("Ses skills").top() > who.bottom());
            assert!(at("Ce qu'elle te propose").top() > at("Ses skills").bottom());
            // Nothing goes past the window.
            for label in [
                "3 pistes",
                "impeccable",
                "frontend-design",
                "Voir les apps Craft",
            ] {
                for n in h.get_all_by_label(label) {
                    assert!(n.rect().right() <= width, "{label} at {width}");
                }
            }
        }
    }

    #[test]
    fn an_ai_is_chosen_without_the_people() {
        let mut h = harness(design(), page(Tool::On, SkillNow::Missing), 1000.0);
        h.get_by_label("Aucune IA pour l'instant : choisis celle qui dessinera.");
        click(&mut h, "Ajouter une IA…");
        assert!(h.query_by_label("Alice").is_none());
        let asked = click(&mut h, "Codex (IA)");
        let act = TeamAct::AddAi(Ai::Codex.key().into());
        assert_eq!(asked, Some(Asked::Team(act.clone())));
        // A person of the team stays, and isn't listed here.
        let mut team = design();
        team.add_person("cle-a");
        assert!(teams::apply(&mut team, &act));
        let mut h = harness(team, page(Tool::On, SkillNow::Missing), 1000.0);
        assert!(h.query_by_label("Alice").is_none());
        let asked = click(&mut h, "Retirer Codex de l'équipe");
        assert_eq!(asked, Some(Asked::Team(TeamAct::Remove(1))));
    }

    #[test]
    fn three_mockups_until_another_number_is_chosen() {
        let mut h = harness(design(), page(Tool::On, SkillNow::Ready), 1000.0);
        let on = |h: &Harness<'static, S>, l: &str| {
            let node = h.get_by_label(l);
            node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
                || node.accesskit_node().is_selected() == Some(true)
        };
        assert!(on(&h, "3 pistes") && !on(&h, "1 maquette"));
        let asked = click(&mut h, "1 maquette");
        assert_eq!(asked, Some(Asked::Team(TeamAct::Mockups(1))));
        assert!(teams::apply(&mut h.state_mut().team, &TeamAct::Mockups(1)));
        h.run();
        assert!(on(&h, "1 maquette") && !on(&h, "3 pistes"));
        h.get_by_label("Une seule maquette, à valider.");
    }

    #[test]
    fn a_skill_switched_on_says_what_is_left_to_do() {
        let mut h = harness(design(), page(Tool::On, SkillNow::Missing), 1000.0);
        // Off: nothing is asked for.
        assert!(h.query_by_label("Télécharger « impeccable »").is_none());
        let switch = h.get_by_role_and_label(egui::Role::Switch, "impeccable");
        switch.click();
        h.run();
        assert_eq!(h.state_mut().asked.take(), Some(Asked::Switch(0)));

        let mut team = design();
        team.toggle_skill("Impeccable");
        for (now, button, asks) in [
            (
                SkillNow::Missing,
                "Télécharger « impeccable »",
                Some(Asked::Fetch(0)),
            ),
            (
                SkillNow::Waiting,
                "Autoriser « impeccable »",
                Some(Asked::Allow(0)),
            ),
        ] {
            let mut h = harness(team.clone(), page(Tool::On, now), 1000.0);
            assert_eq!(click(&mut h, button), asks);
        }
        for (now, said) in [
            (SkillNow::Fetching, "Téléchargement et contrôle…"),
            (SkillNow::Ready, "Prêt : l'équipe s'en sert."),
            (
                SkillNow::Danger,
                "Le contrôle a trouvé un danger : l'équipe travaille sans lui.",
            ),
        ] {
            let h = harness(team.clone(), page(Tool::On, now), 1000.0);
            h.get_by_label(said);
            assert!(h.query_by_label("Autoriser « impeccable »").is_none());
            assert!(h.query_by_label("Télécharger « impeccable »").is_none());
        }
    }

    #[test]
    fn an_app_says_whether_it_is_installed_and_on() {
        let app = crate::craft::app("figcraft").unwrap();
        let found = |cli: bool| {
            vec![Found {
                app,
                cli: cli.then(|| "/bin/figcraft-cli".into()),
                app_dir: None,
            }]
        };
        assert_eq!(tool_now("figcraft", None, true), Tool::Looking);
        assert_eq!(
            tool_now("figcraft", Some(&found(false)), true),
            Tool::Missing
        );
        assert_eq!(tool_now("figcraft", Some(&found(true)), false), Tool::Off);
        assert_eq!(tool_now("figcraft", Some(&found(true)), true), Tool::On);
        assert_eq!(
            tool_now("vectorcraft", Some(&found(true)), true),
            Tool::Missing
        );
        // Those offered exist, and so do the skills.
        assert!(APPS.iter().all(|(id, _)| crate::craft::app(id).is_some()));
        assert!(
            SKILLS
                .iter()
                .all(|n| packs::find(n).is_some_and(|s| s.name() == *n))
        );
        let mut h = harness(design(), page(Tool::Off, SkillNow::Ready), 1000.0);
        assert_eq!(h.get_all_by_label("Installée, mais coupée").count(), 4);
        assert_eq!(h.get_all_by_label("conseillée").count(), 2);
        assert_eq!(click(&mut h, "Voir les apps Craft"), Some(Asked::Apps));
        assert_eq!(
            click(&mut h, "Voir son tableau de bord"),
            Some(Asked::Dashboard)
        );
    }
}
