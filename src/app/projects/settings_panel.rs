//! « Réglages du projet », the panel on the right, opened from the project's
//! « … » menu: its folder and type, its members and skills (`people`), the modules it shows, how
//! its sessions start. Everything is kept as it changes; nothing to save.

use super::*;
use crate::app::icons::Icon;
use crate::app::orch_ui::{AccountPick, forget_auto_warning};
use crate::app::parts::kit;
use crate::app::settings::{Look, button, named, screen_look, switch};
use crate::app::style::{hues, palette, skin, typo};
use crate::preflight::known::{self, Known};
use crate::project::NewTasks;

mod github;
mod people;

const WIDTH: f32 = 420.0;
/// What a narrow window keeps for the screen, and the narrowest panel.
const SCREEN_MIN: f32 = 280.0;
const WIDTH_MIN: f32 = 300.0;
const PAD: i8 = 20;

#[derive(Default)]
pub(in crate::app) struct SettingsPanel {
    /// The project it is open on.
    open: Option<String>,
    /// The security points told or accepted in the project it is open on.
    security: known::Project,
    github: github::Github,
    /// Just opened on its members: brought into view once.
    to_members: bool,
}

fn text(ui: &mut egui::Ui, words: &str, font: FontId, color: Color32) {
    ui.add(egui::Label::new(RichText::new(words).font(font).color(color)).wrap());
}

/// The line that sets a group of rows apart from what is above.
fn line(ui: &mut egui::Ui) {
    ui.add_space(14.0);
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), (1.0, palette::BORDER));
    ui.add_space(1.0);
}

/// The title of a group of rows.
fn group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(18.0);
    text(ui, title, typo::title(typo::CARD_TITLE), palette::TEXT);
    ui.add_space(4.0);
}

/// The panel's head: what it is, whose, and its cross. True: close it.
fn head(ui: &mut egui::Ui, project: &str) -> bool {
    let tip = crate::tr!(
        "Fermer les réglages du projet",
        "Close the project's settings"
    );
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        let r = icons::button(
            ui,
            Icon::Close,
            26.0,
            palette::TEXT_SECOND,
            palette::RAISED,
            tip,
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            let title = crate::tr!("Réglages du projet", "Project settings");
            text(ui, title, typo::title(18.0), palette::TEXT);
            ui.add_space(2.0);
            let kept = crate::trf!(
                "{project} · enregistrés au fur et à mesure",
                "{project} · saved as you go"
            );
            text(ui, &kept, typo::text(typo::CAPTION), palette::TEXT_FAINT);
        });
        r.clicked()
    })
    .inner
}

/// « Projet »: its folder and its type. True: another folder is asked for.
fn project_group(ui: &mut egui::Ui, pr: &mut Project) -> bool {
    group(ui, crate::tr!("Projet", "Project"));
    let pick = folder_row(ui, pr);
    type_row(ui, pr);
    pick
}

/// « Ce que le projet affiche ».
fn modules_group(ui: &mut egui::Ui, pr: &mut Project, t: &Tone, l: &Look) {
    group(
        ui,
        crate::tr!("Ce que le projet affiche", "What the project shows"),
    );
    module_rows(ui, pr, t, l);
}

fn folder_row(ui: &mut egui::Ui, pr: &Project) -> bool {
    let folder = pr.folder.trim();
    let path = if folder.is_empty() {
        crate::tr!("Aucun dossier", "No folder").to_string()
    } else {
        tilde(folder)
    };
    let pick = kit::setting_row(ui, crate::tr!("Dossier", "Folder"), Some(&path), |ui| {
        folder::browse_button(ui, folder.is_empty())
    });
    if !folder.is_empty() && !crate::project::normalize_folder(folder).is_dir() {
        text(
            ui,
            crate::tr!(
                "Ce dossier n'existe pas sur cette machine.",
                "This folder doesn't exist on this computer."
            ),
            typo::text(typo::CAPTION),
            hues(ui).orange,
        );
    }
    pick
}

/// Code or not: detected from the folder, or forced here (the detection can be wrong).
fn type_row(ui: &mut egui::Ui, pr: &mut Project) {
    // Without a folder there is nothing to detect: it counts as code until it has one.
    let seen = crate::project::normalize_folder(&pr.folder).is_dir();
    let detected = (pr.code.is_none() && seen).then(|| {
        if crate::project::detected_code(&pr.folder) {
            crate::tr!("Détecté : code", "Detected: code")
        } else {
            crate::tr!("Détecté : sans code", "Detected: no code")
        }
    });
    let choices = [
        (None, crate::tr!("Automatique", "Automatic")),
        (Some(true), crate::tr!("Code", "Code")),
        (Some(false), crate::tr!("Sans code", "No code")),
    ];
    kit::setting_row(ui, crate::tr!("Type", "Type"), detected, |ui| {
        kit::segmented(ui, &mut pr.code, &choices).on_hover_text(crate::tr!(
            "Projet de code ou non : décide des modules code (Versions, veille, terminal) et de ce que l'IA regarde et répond. Détecté d'après le dossier (un dépôt Git compte comme du code) ; choisissez ici si la détection se trompe.",
            "Code project or not: decides the code modules (Versions, watch, terminal) and what the AI looks at and answers. Detected from the folder (a git repository counts as code); choose here if the detection is wrong."
        ))
    });
}

/// A module's name and what it shows.
fn module_texts(module: Module) -> (&'static str, &'static str) {
    match module {
        Module::Git => (
            crate::tr!("Git", "Git"),
            crate::tr!(
                "Versions et Failles dans l'onglet Code, et la veille automatique.",
                "Versions and Vulnerabilities in the Code tab, and the automatic watch."
            ),
        ),
        Module::Terminal => (
            crate::tr!("Terminal", "Terminal"),
            crate::tr!(
                "Le bouton « Terminal » en haut du projet.",
                "The « Terminal » button at the top of the project."
            ),
        ),
        Module::Autonomous => (
            crate::tr!("Sessions autonomes", "Autonomous sessions"),
            crate::tr!(
                "Lancer une IA qui travaille seule, sur le projet ou sur une tâche, et la veille automatique.",
                "Starting an AI that works on its own, on the project or on a task, and the automatic watch."
            ),
        ),
        Module::Budget => (
            crate::tr!("Budget", "Budget"),
            crate::tr!(
                "Les tokens et le coût estimé du projet et de ses sessions.",
                "The tokens and estimated cost of the project and its sessions."
            ),
        ),
        Module::Versions => (
            crate::tr!("Versions", "Versions"),
            crate::tr!("Versions, dans l'onglet Code.", "Versions, in the Code tab."),
        ),
        Module::Craft => (
            crate::tr!("Apps Craft", "Crafting Apps"),
            crate::tr!(
                "Donner aux sessions autonomes les apps Craft activées dans Réglages → IA. Leurs outils alourdissent chaque session : désactivé d'office pour un projet de code.",
                "Giving the autonomous sessions the Crafting Apps switched on in Settings → AI. Their tools weigh on every session: off by default in a code project."
            ),
        ),
    }
}

/// A switch per module, and the way back to the defaults once a choice was made.
fn module_rows(ui: &mut egui::Ui, pr: &mut Project, t: &Tone, l: &Look) {
    let git = pr.has_module(Module::Git);
    for module in Module::ALL {
        let (name, what) = module_texts(module);
        // The versions only come with Git (`code_views`): off without it.
        let needs_git = module == Module::Versions && !git;
        let mut on = !needs_git && pr.has_module(module);
        let what = if needs_git {
            crate::tr!("Demande le module Git.", "Needs the Git module.")
        } else {
            what
        };
        ui.add_enabled_ui(!needs_git, |ui| {
            let changed = kit::setting_row(ui, name, Some(what), |ui| {
                named(ui, name, |ui| switch(ui, &mut on, l)).changed()
            });
            if changed {
                pr.set_module(module, Some(on));
            }
        });
    }
    // Only our own modules: the choice for one of a newer version is kept.
    let chosen = Module::ALL
        .iter()
        .any(|x| pr.module_choices.contains_key(x.key()));
    if chosen {
        let back = quiet_link_flush(
            ui,
            crate::tr!("Revenir à l'automatique", "Back to automatic"),
            t,
        )
        .on_hover_text(crate::tr!(
            "Git, Terminal et Versions suivent le type du projet, Apps Craft est activé hors projet de code ; les autres sont activés.",
            "Git, Terminal and Versions follow the project's type, Crafting Apps is on outside code projects; the others are on."
        ));
        if back.clicked() {
            for module in Module::ALL {
                pr.set_module(module, None);
            }
        }
    }
}

/// What the AI may do with a new task, and what that means for the person.
fn new_tasks_texts(choice: NewTasks) -> (&'static str, &'static str) {
    match choice {
        NewTasks::Auto => (
            crate::tr!("L'IA range et découpe", "The AI files and splits"),
            crate::tr!(
                "Elle ajoute tout directement, tu corriges après. Pour une nouvelle fonctionnalité, elle demande seulement s'il faut en débattre.",
                "It adds everything at once, you correct afterwards. For a new feature, it only asks whether to debate it."
            ),
        ),
        NewTasks::Ask => (
            crate::tr!(
                "L'IA range, et me demande avant de découper",
                "The AI files, and asks me before splitting"
            ),
            crate::tr!(
                "Une tâche simple part dans son équipe, une grosse tâche attend ton accord.",
                "A simple task goes to its team, a big one waits for your go-ahead."
            ),
        ),
        NewTasks::Manual => (
            crate::tr!("Je fais tout moi-même", "I do it all myself"),
            crate::tr!(
                "Aucune IA n'est appelée : tu choisis l'équipe, ou aucune.",
                "No AI is called: you pick the team, or none."
            ),
        ),
    }
}

/// « Nouvelles tâches »: a card per choice, the one kept in violet.
fn new_tasks_group(ui: &mut egui::Ui, pr: &mut Project) {
    group(ui, crate::tr!("Nouvelles tâches", "New tasks"));
    for choice in NewTasks::ALL {
        let on = pr.new_tasks == choice;
        let (name, what) = new_tasks_texts(choice);
        ui.add_space(8.0);
        let r = ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(name)
                .sense(egui::Sense::click()),
            |ui| {
                let (fill, border) = if on {
                    (palette::CHOSEN_CARD, palette::ACCENT)
                } else if ui.response().contains_pointer() {
                    (palette::CARD_HOVER, palette::BORDER)
                } else {
                    (palette::CARD, palette::BORDER)
                };
                kit::card_frame()
                    .fill(fill)
                    .stroke((1.0, border))
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // The card takes the click, not its words.
                        ui.style_mut().interaction.selectable_labels = false;
                        text(ui, name, typo::medium(typo::TEXT), palette::TEXT);
                        text(ui, what, typo::text(typo::CAPTION), palette::TEXT_SECOND);
                    });
            },
        );
        let enabled = ui.is_enabled();
        r.response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, name));
        let r = r.response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() && !on {
            pr.new_tasks = choice;
            pr.touch();
        }
    }
}

/// What is asked on a security point.
#[derive(Debug, PartialEq)]
enum SecurityAsk {
    Accept(Known),
    TakeBack(Known),
}

/// « Sécurité »: the points the last session found that wait, then those accepted. Nothing
/// without any.
fn security_group(
    ui: &mut egui::Ui,
    known: &known::Project,
    t: &Tone,
    l: &Look,
) -> Option<SecurityAsk> {
    if known.told.is_empty() && known.accepted.is_empty() {
        return None;
    }
    line(ui);
    group(ui, crate::tr!("Sécurité", "Security"));
    let mut asked = None;
    let rows = |ui: &mut egui::Ui, about: &str, points: &[Known], button_text: &str, tip: &str| {
        if points.is_empty() {
            return None;
        }
        text(ui, about, typo::text(typo::CAPTION), palette::TEXT_FAINT);
        let mut clicked = None;
        for k in points {
            let mut place = k.file.clone();
            if let Some(n) = k.line {
                place.push_str(&crate::trf!(", ligne {n}", ", line {n}"));
            }
            let r = kit::setting_row(ui, k.problem.name(), Some(&place), |ui| {
                button(ui, button_text, t, l).on_hover_text(tip)
            });
            if r.clicked() {
                clicked = Some(k.clone());
            }
        }
        clicked
    };
    let told = rows(
        ui,
        crate::tr!(
            "À vérifier, d'après la dernière session. Rappelé une fois par mois au plus.",
            "To check, from the last session. Told again once a month at most."
        ),
        &known.told,
        crate::tr!("C'est normal", "It's normal"),
        crate::tr!(
            "Ne plus signaler ce point, tant que sa ligne ne change pas.",
            "No longer tell this point, as long as its line doesn't change."
        ),
    );
    if let Some(k) = told {
        asked = Some(SecurityAsk::Accept(k));
    }
    if !known.told.is_empty() && !known.accepted.is_empty() {
        ui.add_space(8.0);
    }
    let accepted = rows(
        ui,
        crate::tr!(
            "Acceptés par toi, sur cet ordinateur : ils ne sont plus signalés.",
            "Accepted by you, on this computer: they are no longer told."
        ),
        &known.accepted,
        crate::tr!("Retirer", "Remove"),
        crate::tr!(
            "Ce point sera de nouveau signalé à la prochaine session.",
            "This point will be told again at the next session."
        ),
    );
    if let Some(k) = accepted {
        asked = Some(SecurityAsk::TakeBack(k));
    }
    asked
}

impl NotesApp {
    /// Opens the panel on the project `id`. One panel on the right at a time.
    pub(in crate::app) fn open_project_settings(&mut self, id: String) {
        self.side_open = false;
        self.team_talk.open = false;
        self.project_settings.security = known::of(&id);
        // Read again: an account may have been signed in or out since.
        self.project_settings.github = Default::default();
        self.project_settings.open = Some(id);
    }

    /// The security points of the project `id` changed: read again if the panel shows them, and
    /// its messages in the inbox.
    pub(in crate::app) fn security_changed(&mut self, id: &str) {
        if self.project_settings.open.as_deref() == Some(id) {
            self.project_settings.security = known::of(id);
        }
        self.security_messages_changed(id);
    }

    fn security_asked(&mut self, id: &str, asked: SecurityAsk) {
        let saved = match asked {
            SecurityAsk::Accept(k) => known::accept(id, &k),
            SecurityAsk::TakeBack(k) => known::take_back(id, &k),
        };
        if let Err(e) = saved {
            self.fail(e);
        }
        self.security_changed(id);
    }

    pub(in crate::app) fn close_project_settings(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.project_settings.open.take() {
            forget_auto_warning(ctx, &id);
        }
    }

    /// Whether the screen shown is the project's: its page, one under it, or its card.
    fn on_screen_of(&self, project: &str) -> bool {
        match self.view {
            View::Projects => true,
            View::Page => self
                .current
                .as_deref()
                .and_then(|c| self.ws.project_of(c))
                .is_some_and(|p| p.id == project),
            _ => false,
        }
    }

    /// The panel, when open; it closes once its project is left, or another panel opens.
    pub(in crate::app) fn project_settings_panel(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.project_settings.open.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let page = self
            .ws
            .page(&id)
            .filter(|p| !p.trashed && p.project.is_some());
        let title = page.map(|p| p.display_title());
        let gone = self.side_w > 0.0 || self.settings_shown() || !self.on_screen_of(&id);
        let Some(title) = title.filter(|_| !gone) else {
            self.close_project_settings(&ctx);
            return;
        };
        let room = ui.available_width();
        let width = WIDTH.min((room - SCREEN_MIN).max(WIDTH_MIN));
        let resp = egui::Panel::right("project-settings")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(palette::SIDE).inner_margin(PAD))
            .show(ui, |ui| {
                skin(ui);
                // What scrolls fades into the panel's own ground.
                ui.visuals_mut().panel_fill = palette::SIDE;
                ui.spacing_mut().item_spacing.y = 0.0;
                let close = head(ui, &title);
                line(ui);
                egui::ScrollArea::vertical()
                    .id_salt(("project-settings", id.as_str()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.project_settings_body(ui, &id));
                close
            });
        let r = resp.response.rect;
        ui.painter()
            .vline(r.left() + 0.5, r.y_range(), (1.0, palette::BORDER));
        self.side_w = r.width();
        if resp.inner {
            self.close_project_settings(&ctx);
        }
    }

    fn project_settings_body(&mut self, ui: &mut egui::Ui, id: &str) {
        let (t, l) = screen_look();
        let members = self.members_shown(ui.ctx(), id);
        let skills = self.skills_line(id);
        let to_members = std::mem::take(&mut self.project_settings.to_members);
        let Some(pr) = self.ws.page_mut(id).and_then(|p| p.project.as_mut()) else {
            return;
        };
        let editable = !pr.read_only;
        if !editable {
            ui.add_space(12.0);
            text(
                ui,
                crate::tr!(
                    "Ce projet est en lecture seule : décochez-la dans « ⋯ » › Visibilité pour changer ses réglages.",
                    "This project is read-only: untick it in “⋯” › Visibility to change its settings."
                ),
                typo::text(typo::CAPTION),
                hues(ui).orange,
            );
        }
        let pick = ui
            .add_enabled_ui(editable, |ui| project_group(ui, pr))
            .inner;
        line(ui);
        // Even on a read-only project: the members and their teams are the space's. The choice
        // of the skills says itself what it can't change there.
        let asked = ui.scope(|ui| people::section(ui, &members));
        if to_members {
            asked.response.scroll_to_me(Some(egui::Align::Min));
        }
        let (asked, choose) = (asked.inner, people::skills_row(ui, &skills));
        ui.add_enabled_ui(editable, |ui| {
            line(ui);
            modules_group(ui, pr, &t, &l);
            line(ui);
            new_tasks_group(ui, pr);
        });
        let autonomous = pr.has_module(Module::Autonomous);
        // Even on a read-only project, as the security points below: this computer's choice.
        let folder = pr.folder.trim().to_string();
        if pr.has_module(Module::Git)
            && !folder.is_empty()
            && self.project_settings.github.group(ui, id, &folder, &t, &l)
        {
            self.versions.account_changed(&folder);
        }
        if pick {
            self.pick_project_folder(ui.ctx(), id);
        }
        let mut account: Option<AccountPick> = None;
        ui.add_enabled_ui(editable, |ui| {
            let sessions = crate::tr!("Sessions de ce projet", "This project's sessions");
            line(ui);
            group(ui, sessions);
            if autonomous {
                // Not for an AI the space provides: it runs on the space's account.
                let space = crate::space::current();
                let mut accounts = crate::accounts::choices(Some(id));
                accounts.retain(|c| space.space_ai(c.agent.ai().key()).is_none());
                account = self.launch_section(ui, id, &accounts, &t, &l);
            } else {
                text(
                    ui,
                    crate::tr!(
                        "Activez « Sessions autonomes » ci-dessus pour les régler.",
                        "Switch « Autonomous sessions » on above to set them."
                    ),
                    typo::text(typo::CAPTION),
                    t.tertiary,
                );
            }
        });
        // Even on a read-only project: these choices are this computer's.
        let security = security_group(ui, &self.project_settings.security, &t, &l);
        ui.add_space(24.0);
        if let Some(asked) = asked {
            self.members_asked(asked);
        }
        if choose {
            self.show_skills_of(id);
        }
        if let Some(asked) = security {
            self.security_asked(id, asked);
        }
        if let Some((agent, account)) = account {
            self.choose_account(agent, Some(id), account.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Default)]
    struct Tested {
        pr: Project,
        picked: bool,
        closed: bool,
        fonts: bool,
    }

    fn shown(pr: Project) -> Harness<'static, Tested> {
        let s = Tested {
            pr,
            ..Default::default()
        };
        let width = WIDTH - 2.0 * f32::from(PAD);
        let mut h = Harness::builder()
            .with_size([width, 1000.0])
            .build_ui_state(
                |ui, s: &mut Tested| {
                    if !s.fonts {
                        crate::app::setup_fonts(ui.ctx());
                        s.fonts = true;
                        return;
                    }
                    skin(ui);
                    let (t, l) = screen_look();
                    s.closed |= head(ui, "Orchestra");
                    s.picked |= project_group(ui, &mut s.pr);
                    modules_group(ui, &mut s.pr, &t, &l);
                    new_tasks_group(ui, &mut s.pr);
                },
                s,
            );
        h.run();
        h
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn code() -> Project {
        let mut pr = Project::new("");
        pr.code = Some(true);
        pr
    }

    /// Several modules in a row, then back to the defaults.
    #[test]
    fn the_modules_are_switched_on_and_off() {
        let mut h = shown(code());
        assert!(h.query_by_label("Revenir à l'automatique").is_none());
        for name in ["Terminal", "Git"] {
            h.get_by_role_and_label(egui::Role::Switch, name).click();
            h.run();
        }
        let pr = &h.state().pr;
        assert!(!pr.has_module(Module::Terminal) && !pr.has_module(Module::Git));
        h.get_by_label("Demande le module Git.");
        h.get_by_role_and_label(egui::Role::Switch, "Versions")
            .click();
        h.run();
        let choices = &h.state().pr.module_choices;
        assert!(
            !choices.contains_key(Module::Versions.key()),
            "greyed out without Git: the click chooses nothing"
        );
        click(&mut h, "Revenir à l'automatique");
        assert!(h.state().pr.module_choices.is_empty());
    }

    #[test]
    fn the_type_is_forced_or_detected() {
        let dir = std::env::temp_dir().join(format!("orch-settings-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut h = shown(Project::new(dir.to_string_lossy()));
        h.get_by_label("Détecté : sans code");
        let _ = std::fs::remove_dir(&dir);
        click(&mut h, "Code");
        assert_eq!(h.state().pr.code, Some(true));
        click(&mut h, "Sans code");
        assert_eq!(h.state().pr.code, Some(false));
        click(&mut h, "Automatique");
        assert_eq!(h.state().pr.code, None);
    }

    #[test]
    fn the_folder_is_changed_and_the_panel_closed() {
        let mut pr = code();
        pr.folder = "/nulle/part/orchestra".into();
        let mut h = shown(pr);
        h.get_by_label("Ce dossier n'existe pas sur cette machine.");
        click(&mut h, "Parcourir…");
        click(&mut h, "Fermer les réglages du projet");
        assert!(h.state().picked && h.state().closed);
        shown(code()).get_by_label("Parcourir…");
    }

    #[test]
    fn what_the_ai_does_with_new_tasks_is_chosen_by_card() {
        let mut h = shown(code());
        assert_eq!(h.state().pr.new_tasks, NewTasks::Ask);
        for choice in NewTasks::ALL {
            let name = new_tasks_texts(choice).0;
            h.get_by_role_and_label(egui::Role::RadioButton, name)
                .click();
            h.run();
            assert_eq!(h.state().pr.new_tasks, choice);
        }
        // A click on a card's words is a click on the card.
        click(&mut h, new_tasks_texts(NewTasks::Auto).1);
        assert_eq!(h.state().pr.new_tasks, NewTasks::Auto);
    }

    /// A point that waits is accepted, an accepted one taken back; nothing without any.
    #[test]
    fn the_security_points_are_accepted_and_taken_back() {
        #[derive(Default)]
        struct Points {
            known: known::Project,
            asked: Option<SecurityAsk>,
            fonts: bool,
        }
        let shown = |known: known::Project| {
            let width = WIDTH - 2.0 * f32::from(PAD);
            let s = Points { known, ..Default::default() };
            let mut h = Harness::builder().with_size([width, 600.0]).build_ui_state(
                |ui, s: &mut Points| {
                    if !s.fonts {
                        crate::app::setup_fonts(ui.ctx());
                        s.fonts = true;
                        return;
                    }
                    skin(ui);
                    let (t, l) = screen_look();
                    if let Some(a) = security_group(ui, &s.known, &t, &l) {
                        s.asked = Some(a);
                    }
                },
                s,
            );
            h.run();
            h
        };
        let point = |file: &str, line| Known {
            problem: crate::preflight::Problem::KeyInFile,
            file: file.into(),
            print: "x".into(),
            line,
        };
        assert!(shown(Default::default()).query_by_label("Sécurité").is_none());
        let long = format!("{}clé.txt", "un-dossier-au-nom-tres-long/".repeat(5));
        let mut both = known::Project::default();
        both.told.push(point(&long, Some(3)));
        both.accepted.push(point(".env", None));
        let mut h = shown(both);
        h.get_by_label(&format!("{long}, ligne 3"));
        h.get_by_label(".env");
        let edge = WIDTH - 2.0 * f32::from(PAD);
        for name in ["C'est normal", "Retirer"] {
            let r = h.get_by_label(name).rect();
            assert!(r.left() >= 0.0 && r.right() <= edge, "{name}: {r:?}");
        }
        h.get_by_label("C'est normal").click();
        h.run();
        assert_eq!(h.state().asked, Some(SecurityAsk::Accept(point(&long, Some(3)))));
        h.get_by_label("Retirer").click();
        h.run();
        assert_eq!(h.state().asked, Some(SecurityAsk::TakeBack(point(".env", None))));
    }

    /// Nothing runs past the panel's edges, long path and long words included.
    #[test]
    fn everything_fits_the_panel() {
        let mut pr = code();
        pr.folder = format!("/Volumes/{}", "un-dossier-au-nom-tres-long/".repeat(5));
        let h = shown(pr);
        let edge = WIDTH - 2.0 * f32::from(PAD);
        for label in ["Parcourir…", "Sans code", "Dossier", "Automatique"] {
            let r = h.get_by_label(label).rect();
            assert!(r.left() >= 0.0 && r.right() <= edge, "{label}: {r:?}");
        }
    }
}
