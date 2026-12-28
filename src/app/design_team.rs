//! The screen that makes the Design team ready (`View::DesignTeam`): the drawing tools on this
//! computer, the AI that draws, its two skills, and how many mockups it prepares for a task.
//! Reached from its card in Réglages › Espace et membres, and from the navigation column while
//! no AI works in it.
//!
//! The AI, the skills and the number of mockups are the team's (`model::Team`), shared with the
//! space. A skill switched on here is fetched into Orchestra and checked, never switched on for
//! the person's own AIs: the team's sessions take it for the tasks it suits, in the projects
//! where the person switched it on, from its window (`show_skill`).
//!
//! The apps are this computer's: those ticked are installed on a click (`craft_prepare`), and
//! the module « Apps Craft » goes on only in the projects ticked. Outside this screen, they are
//! proposed once, in the inbox, at the first task given to the team (`design_ask_tick`).

use super::craft_ui::Install;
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
/// A first task given to the team is looked for this often, until its apps were proposed.
const ASK_EVERY: Duration = Duration::from_secs(5);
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
    /// Being installed: its rank among those chosen together, and how many they are.
    Installing(usize, usize),
    /// To be installed after another.
    Next,
    /// Installed, switched off in the settings.
    Off,
    On,
}

impl Tool {
    /// It can be ticked, to install it or switch it on.
    fn to_pick(self) -> bool {
        matches!(self, Tool::Missing | Tool::Off)
    }

    fn at_work(self) -> bool {
        matches!(self, Tool::Installing(..) | Tool::Next)
    }
}

/// An app as its line shows it.
#[derive(Clone, Debug)]
struct AppLine {
    now: Tool,
    ticked: bool,
    /// Why its last install failed.
    failed: Option<String>,
}

/// A project whose module « Apps Craft » is off.
#[derive(Clone, Debug)]
struct ProjectLine {
    id: String,
    title: String,
    ticked: bool,
}

/// Where a skill stands on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SkillNow {
    /// Not in Orchestra.
    Missing,
    Fetching,
    /// Checked: used in the projects where it is on.
    Checked,
    /// Its check found a danger.
    Danger,
    /// By a former consent, used in all the projects.
    Ready,
}

/// What the screen shows besides the team.
struct Page {
    offer: Offer,
    /// In `APPS`' order.
    tools: Vec<AppLine>,
    projects: Vec<ProjectLine>,
    /// How many projects have the module on already.
    module_on: usize,
    /// In `SKILLS`' order.
    skills: Vec<SkillNow>,
}

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Team(TeamAct),
    /// Réglages › Apps Craft.
    Apps,
    /// The box of an app, by its place in `APPS`.
    TickApp(usize, bool),
    /// The box of a project, by its id.
    TickProject(String, bool),
    /// Installs the apps ticked, and switches them on with the module of the projects ticked.
    Prepare,
    Dashboard,
    /// The switch of a skill, by its place in `SKILLS`.
    Switch(usize),
    Fetch(usize),
    /// Its window, where its projects are chosen.
    See(usize),
}

/// The skills fetched: their name, and why it failed.
type Fetched = Arc<Mutex<Vec<(&'static str, Result<(), String>)>>>;

#[derive(Default)]
pub(super) struct DesignUi {
    /// The skills of Orchestra as last read.
    look: Option<(Instant, Vec<Added>)>,
    fetching: Vec<&'static str>,
    fetched: Fetched,
    /// The boxes the person changed: the apps in `APPS`' order, the projects by their id.
    apps: [Option<bool>; APPS.len()],
    projects: HashMap<String, bool>,
    /// When a first task given to the team was last looked for; its apps were proposed.
    ask_at: Option<Instant>,
    told: bool,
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
        _ => SkillNow::Checked,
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

/// The projects whose module « Apps Craft » can be switched on, the one `open` first and ticked
/// unless the person `changed` its box; and how many have it on already.
fn project_lines(
    ws: &Workspace,
    open: Option<&str>,
    changed: &HashMap<String, bool>,
) -> (Vec<ProjectLine>, usize) {
    let mut lines = Vec::new();
    let mut on = 0;
    for p in ws.projects() {
        let Some(pr) = p.project.as_ref() else { continue };
        if pr.status == crate::project::ProjectStatus::Done {
            continue;
        }
        if pr.has_module(crate::project::Module::Craft) {
            on += 1;
        } else if !pr.read_only {
            let ticked = changed.get(&p.id).copied();
            lines.push(ProjectLine {
                id: p.id.clone(),
                title: p.display_title(),
                ticked: ticked.unwrap_or(open == Some(p.id.as_str())),
            });
        }
    }
    lines.sort_by_key(|p| open != Some(p.id.as_str()));
    (lines, on)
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

pub(super) fn words(ui: &mut egui::Ui, said: &str, font: FontId, ink: Color32) {
    ui.add(egui::Label::new(RichText::new(said).font(font).color(ink)).wrap());
}

pub(super) fn card(ui: &mut egui::Ui, title: &str, help: &str, add: impl FnOnce(&mut egui::Ui)) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        words(ui, title, typo::title(typo::CARD_TITLE), palette::TEXT);
        caption(ui, help);
        add(ui);
    });
}

/// Where an app stands, in words and in colour.
fn tool_says(now: Tool) -> (String, Color32) {
    let (said, ink) = match now {
        Tool::Looking => (crate::tr!("Recherche…", "Looking…"), palette::TEXT_FAINT),
        Tool::Missing => (crate::tr!("Pas installée", "Not installed"), palette::TEXT_FAINT),
        Tool::Installing(_, 1) => (crate::tr!("Installation…", "Installing…"), palette::ACCENT_LIGHT),
        Tool::Installing(k, n) => {
            let said = crate::trf!("Installation… ({k} sur {n})", "Installing… ({k} of {n})");
            return (said, palette::ACCENT_LIGHT);
        }
        Tool::Next => (crate::tr!("En attente", "Waiting"), palette::TEXT_SECOND),
        Tool::Off => (
            crate::tr!("Installée, mais coupée", "Installed, but off"),
            palette::BLOCKED,
        ),
        Tool::On => (crate::tr!("Installée", "Installed"), palette::DONE),
    };
    (said.to_string(), ink)
}

/// The words of the main button for what is ticked: `missing` apps to install, `off` ones to
/// switch on, `projects` for the module. None: nothing to do.
fn prepare_label(missing: usize, off: usize, projects: usize) -> Option<String> {
    Some(match (missing, missing + off, projects) {
        (0, 0, 0) => return None,
        (0, 0, 1) => crate::tr!("Activer dans le projet choisi", "Switch on in the chosen project").into(),
        (0, 0, n) => crate::trf!("Activer dans les {n} projets choisis", "Switch on in the {n} chosen projects"),
        (0, 1, _) => crate::tr!("Activer l'app choisie", "Switch the chosen app on").into(),
        (0, n, _) => crate::trf!("Activer les {n} choisies", "Switch the {n} chosen on"),
        (_, 1, _) => crate::tr!("Installer l'app choisie", "Install the chosen app").into(),
        (_, n, _) => crate::trf!("Installer les {n} choisies", "Install the {n} chosen"),
    })
}

/// Under the apps: what installing them means, the projects that will use them, and the button.
fn prepare(ui: &mut egui::Ui, page: &Page, asked: &mut Option<Asked>) {
    let tools = &page.tools;
    let count = |t: Tool| tools.iter().filter(|a| a.ticked && a.now == t).count();
    let (missing, off) = (count(Tool::Missing), count(Tool::Off));
    let on = tools.iter().any(|a| a.now == Tool::On);
    let busy = tools.iter().any(|a| a.now.at_work());
    let ticked: Vec<&ProjectLine> = page.projects.iter().filter(|p| p.ticked).collect();
    if tools.iter().any(|a| a.now == Tool::Missing) {
        let said = crate::tr!(
            "Ces apps sont gratuites et encore jeunes : elles peuvent avoir des défauts. Une fois installées, l'IA y crée et y modifie elle-même ses dessins. Chaque app vient de sa page GitHub et n'est gardée que si son empreinte est la bonne.",
            "These apps are free and still young: they may have flaws. Once installed, the AI creates and changes its drawings in them by itself. Each app comes from its GitHub page and is only kept if its checksum is right."
        );
        words(ui, said, typo::text(13.0), palette::TEXT_SECOND);
        let said = crate::tr!(
            "Dans une session autonome, elles ne lisent et n'écrivent que dans la copie de la session. Elles s'ajoutent aussi à tes IA pour les terminaux que tu ouvres : là, elles suivent les permissions que tu donnes à l'IA.",
            "In an autonomous session, they only read and write in the session's copy. They are also added to your AIs for the terminals you open: there, they follow the permissions you give the AI."
        );
        words(ui, said, typo::text(13.0), palette::TEXT_SECOND);
    }
    // The module alone gives nothing: no project to choose without an app.
    let useful = missing + off > 0 || on;
    if useful && !busy && !page.projects.is_empty() {
        let label = match ticked[..] {
            [] if page.module_on > 0 => {
                crate::tr!("Choisir d'autres projets", "Choose other projects").to_string()
            }
            [] => crate::tr!("Projets : aucun", "Projects: none").to_string(),
            [p] => {
                let title = crate::richtext::one_line(&p.title, 28);
                crate::trf!("Projet : {title}", "Project: {title}")
            }
            _ => crate::trf!("Projets : {} choisis", "Projects: {} chosen", ticked.len()),
        };
        let button = kit::button(ui, &label, false);
        kit::menu::show(&button, |m| {
            for p in &page.projects {
                let mut v = p.ticked;
                if m.check(kit::menu::Item::new(&p.title), &mut v) {
                    *asked = Some(Asked::TickProject(p.id.clone(), v));
                }
            }
        });
        let said = if ticked.is_empty() && page.module_on == 0 {
            crate::tr!(
                "Choisis au moins un projet : sans lui, les sessions autonomes ne s'en serviront pas.",
                "Choose at least one project: without it, autonomous sessions won't use them."
            )
        } else {
            crate::tr!(
                "Le module « Apps Craft » s'active seulement dans les projets choisis. Il se coupe dans « Réglages du projet ».",
                "The module « Crafting Apps » goes on only in the chosen projects. It is switched off in « Project settings »."
            )
        };
        words(ui, said, typo::text(13.0), palette::TEXT_SECOND);
        let already = match page.module_on {
            0 => None,
            1 => Some(crate::tr!("Déjà activé dans 1 projet.", "Already on in 1 project.").to_string()),
            n => Some(crate::trf!("Déjà activé dans {n} projets.", "Already on in {n} projects.")),
        };
        if let Some(said) = already {
            words(ui, &said, typo::text(13.0), palette::DONE);
        }
    }
    let projects = if useful { ticked.len() } else { 0 };
    if let Some(label) = prepare_label(missing, off, projects).filter(|_| !busy)
        && kit::button(ui, &label, true).clicked()
    {
        *asked = Some(Asked::Prepare);
    }
}

/// « Ses outils de dessin ».
fn tools_card(ui: &mut egui::Ui, page: &Page, asked: &mut Option<Asked>) {
    let tools = &page.tools;
    let busy = tools.iter().any(|a| a.now.at_work());
    let help = crate::tr!(
        "Des apps gratuites que l'IA pilote elle-même pour dessiner.",
        "Free apps the AI drives itself to draw."
    );
    card(
        ui,
        crate::tr!("Ses outils de dessin", "Its drawing tools"),
        help,
        |ui| {
            for (i, ((id, advised), app)) in APPS.iter().zip(tools).enumerate() {
                let label = crate::craft::app(id).map_or(*id, |a| a.label);
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // As high as its words, so that what the app is for stays close.
                    ui.spacing_mut().interact_size.y = 0.0;
                    if app.now.to_pick() {
                        let name = crate::trf!("Choisir {label}", "Choose {label}");
                        let wait = crate::tr!("Une installation est en cours.", "An install is under way.");
                        if super::projects::pick_box(ui, app.ticked, busy.then_some(wait), &name) {
                            *asked = Some(Asked::TickApp(i, !app.ticked));
                        }
                    }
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
                    let (said, ink) = tool_says(app.now);
                    small(ui, &said, ink);
                });
                words(ui, app_use(id), typo::text(13.0), palette::TEXT_SECOND);
                if let Some(e) = app.failed.as_ref().filter(|_| app.now == Tool::Missing) {
                    let said = crate::trf!(
                        "{label} n'est pas installée : {e}. Tu peux réessayer.",
                        "{label} isn't installed: {e}. You can try again."
                    );
                    words(ui, &said, typo::text(13.0), palette::DANGER);
                }
                ui.spacing_mut().item_spacing.y = 8.0;
            }
            ui.add_space(4.0);
            prepare(ui, page, asked);
            let others = crate::tr!("Voir les autres apps Craft", "See the other Crafting Apps");
            if kit::button(ui, others, false).clicked() {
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
        "Des consignes de design. L'IA prend ceux qui servent à la tâche. Chacun est contrôlé à son arrivée.",
        "Design instructions. The AI takes those that suit the task. Each is checked as it arrives."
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
        SkillNow::Checked => (
            crate::tr!(
                "Contrôlé : l'IA peut le prendre dans les projets où il est actif.",
                "Checked: the AI can take it in the projects where it is active."
            ),
            palette::TEXT_SECOND,
        ),
        SkillNow::Danger => (
            crate::tr!(
                "Le contrôle a trouvé un danger : l'équipe travaille sans lui.",
                "The check found a danger: the team works without it."
            ),
            palette::DANGER,
        ),
        SkillNow::Ready => (
            crate::tr!(
                "Prêt : l'IA peut le prendre dans tous tes projets.",
                "Ready: the AI can take it in all your projects."
            ),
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
        SkillNow::Checked => (
            crate::tr!("Choisir ses projets…", "Choose its projects…"),
            crate::trf!("Choisir les projets de « {name} »", "Choose the projects of « {name} »"),
            Asked::See(i),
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
        tools_card(ui, page, &mut asked);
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
            tools_card(ui, page, &mut asked);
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
            match (asked, page) {
                (Asked::Prepare, Some(page)) => self.design_prepare(&ctx, &page),
                (asked, _) => self.design_asked(&ctx, i, asked),
            }
        }
    }

    /// Installs the apps ticked on the `page` shown, for the projects ticked.
    fn design_prepare(&mut self, ctx: &egui::Context, page: &Page) {
        let apps = APPS.iter().zip(&page.tools).filter(|(_, a)| a.ticked);
        let apps: Vec<&'static str> = apps.map(|((id, _), _)| *id).collect();
        let projects = page.projects.iter().filter(|p| p.ticked);
        self.craft_prepare(ctx, &apps, projects.map(|p| p.id.clone()).collect());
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
        self.craft_seen(ctx);
        let line = |(i, (id, advised)): (usize, &(&'static str, bool))| {
            let on = self.ws.settings.craft_enabled(id);
            let now = match self.craft.install_of(id) {
                Some(Install::Now(k, n)) => Tool::Installing(k, n),
                Some(Install::Next) => Tool::Next,
                None => tool_now(id, self.craft.found(), on),
            };
            AppLine {
                now,
                ticked: now.to_pick() && self.design_team.apps[i].unwrap_or(*advised),
                failed: self.craft.failure_of(id).map(String::from),
            }
        };
        let tools = APPS.iter().enumerate().map(line).collect();
        let open = self.current.as_deref();
        let open = open.and_then(|id| Some(self.ws.project_of(id)?.id.as_str()));
        let (projects, module_on) = project_lines(&self.ws, open, &self.design_team.projects);
        Page {
            offer: self.team_offer(ctx),
            tools,
            projects,
            module_on,
            skills: skills.to_vec(),
        }
    }

    /// Whether the apps advised are installed and on, as far as is known.
    pub(super) fn design_apps_ready(&self) -> bool {
        let advised = APPS.iter().filter(|(_, advised)| *advised);
        advised.into_iter().all(|(id, _)| {
            let on = self.ws.settings.craft_enabled(id);
            tool_now(id, self.craft.found(), on) == Tool::On
        })
    }

    /// Proposes the apps in the inbox, once and for all, at the first task given to the team.
    /// Each frame, whatever the screen.
    pub(super) fn design_ask_tick(&mut self, ctx: &egui::Context) {
        let ui = &mut self.design_team;
        if ui.told || ui.ask_at.is_some_and(|at| at.elapsed() < ASK_EVERY) {
            return;
        }
        ui.ask_at = Some(Instant::now());
        if crate::start_asks::design_told() {
            ui.told = true;
            return;
        }
        let me = crate::identity::my_id();
        let Some((project, ask)) = crate::start_asks::design_ask(&self.ws, &me) else {
            return;
        };
        // Not known yet: at the next look. All there: nothing to propose.
        if self.craft_seen(ctx).is_none() || self.design_apps_ready() {
            ctx.request_repaint_after(ASK_EVERY);
            return;
        }
        // Not tried again before the next start when it can't be kept.
        self.design_team.told = true;
        if let Err(e) = crate::start_asks::tell_design() {
            self.fail(e);
            return;
        }
        let gone = crate::start_asks::send(&mut self.ws, &project, ask);
        self.inbox_removed.extend(gone);
        self.dirty_since.get_or_insert_with(Instant::now);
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
            Asked::TickApp(k, on) => self.design_team.apps[k] = Some(on),
            Asked::TickProject(id, on) => {
                self.design_team.projects.insert(id, on);
            }
            // Needs the page: `design_prepare`.
            Asked::Prepare => {}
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
            Asked::See(k) => {
                self.design_team.look = None;
                self.show_skill("", SKILLS[k]);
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
            tools: APPS
                .iter()
                .map(|(_, advised)| AppLine {
                    now: tool,
                    ticked: tool.to_pick() && *advised,
                    failed: None,
                })
                .collect(),
            projects: vec![],
            module_on: 0,
            skills: vec![skill; SKILLS.len()],
        }
    }

    fn project_line(title: &str, ticked: bool) -> ProjectLine {
        ProjectLine { id: title.to_lowercase(), title: title.into(), ticked }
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
            let mut missing = page(Tool::Missing, SkillNow::Missing);
            missing.projects = vec![project_line("Un projet au nom vraiment très long, pour voir", true)];
            let h = harness(design(), missing, width);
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
                "Installer les 2 choisies",
                "Voir les autres apps Craft",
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
                SkillNow::Checked,
                "Choisir les projets de « impeccable »",
                Some(Asked::See(0)),
            ),
        ] {
            let mut h = harness(team.clone(), page(Tool::On, now), 1000.0);
            assert_eq!(click(&mut h, button), asks);
        }
        for (now, said) in [
            (SkillNow::Fetching, "Téléchargement et contrôle…"),
            (SkillNow::Ready, "Prêt : l'IA peut le prendre dans tous tes projets."),
            (
                SkillNow::Danger,
                "Le contrôle a trouvé un danger : l'équipe travaille sans lui.",
            ),
        ] {
            let h = harness(team.clone(), page(Tool::On, now), 1000.0);
            h.get_by_label(said);
            assert!(h.query_by_label("Choisir les projets de « impeccable »").is_none());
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
        assert_eq!(click(&mut h, "Voir les autres apps Craft"), Some(Asked::Apps));
        assert_eq!(
            click(&mut h, "Voir son tableau de bord"),
            Some(Asked::Dashboard)
        );
    }

    #[test]
    fn the_apps_ticked_are_installed_on_a_click() {
        // Never one that reads and writes anywhere.
        assert!(APPS.iter().all(|(id, _)| crate::catalog::craft_server(id).unwrap().confined));
        let mut p = page(Tool::Missing, SkillNow::Ready);
        p.projects = vec![project_line("Site", true), project_line("App", false)];
        let mut h = harness(design(), p, 1000.0);
        assert_eq!(click(&mut h, "Installer les 2 choisies"), Some(Asked::Prepare));
        assert_eq!(click(&mut h, "Choisir FigCraft"), Some(Asked::TickApp(0, false)));
        assert_eq!(click(&mut h, "Choisir PhotoCraft"), Some(Asked::TickApp(2, true)));
        // The projects, in the menu of their button.
        click(&mut h, "Projet : Site");
        assert_eq!(click(&mut h, "App"), Some(Asked::TickProject("app".into(), true)));
    }

    #[test]
    fn the_button_says_what_is_left_to_do() {
        assert_eq!(prepare_label(0, 0, 0), None);
        let said = |m, o, p| prepare_label(m, o, p).unwrap();
        assert_eq!(said(2, 0, 1), "Installer les 2 choisies");
        assert_eq!(said(1, 0, 0), "Installer l'app choisie");
        assert_eq!(said(1, 1, 0), "Installer les 2 choisies");
        assert_eq!(said(0, 1, 3), "Activer l'app choisie");
        assert_eq!(said(0, 0, 2), "Activer dans les 2 projets choisis");
        // Without any app, a project ticked alone has no button.
        let mut p = page(Tool::Missing, SkillNow::Ready);
        p.tools.iter_mut().for_each(|a| a.ticked = false);
        p.projects = vec![project_line("Site", true)];
        let h = harness(design(), p, 1000.0);
        assert!(h.query_by_label("Projet : Site").is_none());
        assert!(h.query_by_label("Activer dans le projet choisi").is_none());
    }

    #[test]
    fn the_projects_with_the_module_on_already_are_counted() {
        let mut p = page(Tool::On, SkillNow::Ready);
        p.projects = vec![project_line("App", false)];
        let h = harness(design(), p, 1000.0);
        h.get_by_label("Projets : aucun");
        h.get_by_label_contains("Choisis au moins un projet");
        let mut p = page(Tool::On, SkillNow::Ready);
        p.projects = vec![project_line("App", false)];
        p.module_on = 1;
        let h = harness(design(), p, 1000.0);
        h.get_by_label("Choisir d'autres projets");
        h.get_by_label("Déjà activé dans 1 projet.");
        assert!(h.query_by_label_contains("Choisis au moins un projet").is_none());
    }

    #[test]
    fn an_install_says_how_far_it_is_then_why_it_failed() {
        let mut p = page(Tool::Missing, SkillNow::Ready);
        p.tools[0].now = Tool::Installing(1, 2);
        p.tools[1].now = Tool::Next;
        let h = harness(design(), p, 1000.0);
        h.get_by_label("Installation… (1 sur 2)");
        h.get_by_label("En attente");
        // Nothing else is asked for meanwhile.
        assert!(h.query_by_label_contains("choisie").is_none());
        assert!(h.query_by_label("Choisir FigCraft").is_none());

        let mut p = page(Tool::On, SkillNow::Ready);
        p.tools[0] = AppLine {
            now: Tool::Missing,
            ticked: true,
            failed: Some("pas de réseau".into()),
        };
        let mut h = harness(design(), p, 1000.0);
        h.get_by_label("FigCraft n'est pas installée : pas de réseau. Tu peux réessayer.");
        assert_eq!(click(&mut h, "Installer l'app choisie"), Some(Asked::Prepare));
    }

    #[test]
    fn the_open_project_comes_first_and_ticked() {
        use crate::project::{Module, Project, ProjectStatus};
        let mut ws = Workspace::default();
        let mut add = |id: &str, on: bool, change: fn(&mut Project)| {
            let mut pr = Project::default();
            pr.set_module(Module::Craft, Some(on));
            change(&mut pr);
            let mut page = crate::model::Page::new(id, None);
            page.id = id.into();
            page.project = Some(pr);
            ws.pages.push(page);
        };
        add("a", false, |_| {});
        add("b", false, |_| {});
        add("on", true, |_| {});
        add("locked", false, |pr| pr.read_only = true);
        add("over", false, |pr| pr.status = ProjectStatus::Done);
        let mut changed = HashMap::new();
        for open in ["a", "b"] {
            let (lines, on) = project_lines(&ws, Some(open), &changed);
            assert_eq!((lines.len(), on), (2, 1));
            assert_eq!(lines[0].id, open);
            assert!(lines[0].ticked && !lines[1].ticked);
        }
        assert!(project_lines(&ws, None, &changed).0.iter().all(|p| !p.ticked));
        changed.insert("a".to_string(), false);
        changed.insert("b".to_string(), true);
        let (lines, _) = project_lines(&ws, Some("a"), &changed);
        assert!(!lines[0].ticked && lines[1].ticked);
    }
}
