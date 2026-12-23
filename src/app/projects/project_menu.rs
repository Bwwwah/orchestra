//! The new interface's one « … » menu of a project (`kit::menu`): the same on its page's head
//! and on its card in « Choix du projet ». What the AIs can do for it, who sees it and the
//! route of its steps, its page, its settings, the trash, then where it stands.

use super::*;
use crate::app::icons::Icon;
use crate::app::parts::kit::menu::{self, Item, Menu};
use crate::app::skills_ui::ProjectSkills;

/// What the menu shows besides the project's own page.
#[derive(Default)]
struct Around {
    teams: Vec<crate::model::Team>,
    /// The AIs with several accounts, but those the space provides.
    accounts: Vec<crate::accounts::Choice>,
    /// None: not read yet (asked with `Ask::ReadSkills`).
    skills: Option<ProjectSkills>,
    /// The pages it can be moved under (id, title).
    move_to: Vec<(String, String)>,
    live: Vec<SessionInfo>,
    peers: Vec<(String, bool)>,
    /// An AI is filling the project in.
    filling: bool,
    /// An autonomous session runs on it.
    running: bool,
    /// The service whose model fills projects in, if one is chosen in the settings.
    fill_via: Option<&'static str>,
}

/// What a row asks for, beyond what it changes in the page itself.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Review,
    Fill,
    ReadSkills,
    /// A skill of Orchestra (its folder) switched on or off for this project.
    SwitchSkill(std::path::PathBuf, bool),
    ShowSkills,
    Share(bool),
    LocalCopy,
    History,
    Export,
    Duplicate,
    /// The AIs' text was put back in shape: how many blocks.
    Reformatted(usize),
    LaunchSettings,
    Folder,
    /// The account of an AI for this project; None: the default again.
    Account(crate::auto::Agent, Option<String>),
    Trash,
}

/// The menu's rows for the project of `page`, and what one of them asks for.
fn rows(m: &mut Menu, page: &mut Page, x: &Around) -> Option<Ask> {
    let mut ask = None;
    let updated = page.updated;
    let pr = page.project.as_mut()?;
    ai_rows(m, pr, x, &mut ask);
    m.separator();
    visibility_rows(m, pr, &mut ask);
    route_rows(m, pr, &x.teams);
    m.sub(
        Item::new(crate::tr!("Page du projet", "Project page")).icon(Icon::Page),
        |m| page_rows(m, page, updated, x, &mut ask),
    );
    m.separator();
    let pr = page.project.as_mut()?;
    m.sub(
        Item::new(crate::tr!("Réglages du projet", "Project settings")).icon(Icon::Gear),
        |m| settings_rows(m, pr, x, &mut ask),
    );
    if m.confirm(
        Item::new(crate::tr!("Mettre à la corbeille", "Move to trash"))
            .icon(Icon::Trash)
            .danger(),
        crate::tr!(
            "Mettre ce projet et ses pages à la corbeille ? Tu pourras les restaurer depuis la corbeille.",
            "Move this project and its pages to the trash? You can restore them from the trash."
        ),
        crate::tr!("Mettre à la corbeille", "Move to trash"),
    ) {
        ask = Some(Ask::Trash);
    }
    m.separator();
    standing(m, pr, x);
    ask
}

/// « Relire le code », « Remplir avec l'IA » and « Skills du projet ».
fn ai_rows(m: &mut Menu, pr: &Project, x: &Around, ask: &mut Option<Ask>) {
    if pr.read_only {
        return;
    }
    let read = Item::new(crate::tr!("Relire le code", "Review the code")).icon(Icon::Search);
    if offers_code_review(pr) && m.item(read) {
        *ask = Some(Ask::Review);
    }
    let fill = Item::new(crate::tr!("Remplir avec l'IA", "Fill in with the AI")).icon(Icon::Sparkle);
    let folder = pr.folder.trim();
    let why = if x.filling {
        Some(crate::tr!("L'IA remplit déjà le projet.", "The AI is already filling in the project."))
    } else if folder.is_empty() || !crate::project::normalize_folder(folder).is_dir() {
        Some(crate::tr!("Indiquez d'abord le dossier du projet.", "Set the project's folder first."))
    } else {
        None
    };
    if let Some(why) = why {
        m.item(fill.enabled(false));
        m.note(why);
    } else {
        let has = !pr.summary.trim().is_empty() || pr.review.is_some();
        let mut question = if has {
            crate::tr!("L'état des lieux, le statut et le regard extérieur actuels seront remplacés. Les tâches ne sont pas touchées.", "The current state, status and outside view will be replaced. The tasks aren't touched.")
        } else {
            crate::tr!("L'IA lit le projet sans rien modifier et écrit l'état des lieux, le statut et un regard extérieur. Les tâches ne sont pas touchées.", "The AI reads the project without changing anything and writes the current state, the status and an outside view. The tasks aren't touched.")
        }
        .to_string();
        // A model chosen in the settings: say who gets the project's summary.
        if let Some(service) = x.fill_via {
            question.push('\n');
            question.push_str(&crate::trf!("Par {} : son serveur reçoit un résumé du dossier (Paramètres › Assistants).", "By {}: its server gets a summary of the folder (Settings › Assistants).", service));
        }
        let yes = if has {
            crate::tr!("Remplacer", "Replace")
        } else {
            crate::tr!("Remplir", "Fill in")
        };
        if m.confirm(fill, &question, yes) {
            *ask = Some(Ask::Fill);
        }
    }
    let skills = Item::new(crate::tr!("Skills du projet", "Project skills")).icon(Icon::Library);
    m.sub(skills, |m| skill_rows(m, x.skills.as_ref(), ask));
}

/// Each skill of Orchestra, ticked when it is switched on for this project only.
fn skill_rows(m: &mut Menu, skills: Option<&ProjectSkills>, ask: &mut Option<Ask>) {
    *ask = Some(Ask::ReadSkills);
    match skills {
        None => m.note(crate::tr!("Lecture des skills…", "Reading the skills…")),
        Some(ProjectSkills::NoFolder) => m.note(crate::tr!(
            "Le dossier du projet n'est pas sur cet ordinateur : un skill ne peut pas y être activé.",
            "The project's folder isn't on this computer: a skill can't be switched on in it."
        )),
        Some(ProjectSkills::List(list)) if list.is_empty() => m.note(crate::tr!(
            "Aucun skill dans Orchestra pour l'instant.",
            "No skill in Orchestra yet."
        )),
        Some(ProjectSkills::List(list)) => {
            m.note(crate::tr!(
                "Coché : activé pour ce projet. Les IA le lisent à leur prochaine session.",
                "Ticked: switched on for this project. The AIs read it from their next session."
            ));
            for s in list {
                let mut item = Item::new(&s.name);
                let mut on = s.on;
                // A dangerous one is confirmed in the settings, which open: the menu closes.
                let picked = if s.danger && !s.on {
                    item = item.icon(Icon::Lock).value(crate::tr!("bloqué", "blocked")).help(crate::tr!(
                        "La vérification de sécurité y a trouvé un danger : vous confirmerez dans Paramètres › Skills.",
                        "The security check found a danger in it: you confirm in Settings › Skills."
                    ));
                    m.item(item)
                } else {
                    if s.global {
                        item = item.value(crate::tr!("tous les projets", "all projects")).help(crate::tr!(
                            "Déjà activé pour tous les projets : les IA le lisent aussi dans celui-ci.",
                            "Already switched on for all projects: the AIs read it in this one too."
                        ));
                    }
                    m.check(item, &mut on)
                };
                if picked {
                    *ask = Some(Ask::SwitchSkill(s.dir.clone(), !s.on));
                }
            }
        }
    }
    m.separator();
    if m.item(Item::new(crate::tr!("Gérer les skills…", "Manage skills…")).icon(Icon::Gear)) {
        *ask = Some(Ask::ShowSkills);
    }
}

/// « Visibilité »: private or shared, read-only, and a copy of its own of a shared project.
fn visibility_rows(m: &mut Menu, pr: &mut Project, ask: &mut Option<Ask>) {
    let (private, shared) = (crate::tr!("Privé", "Private"), crate::tr!("Partagé", "Shared"));
    let now = if pr.shared { shared } else { private };
    let row = Item::new(crate::tr!("Visibilité", "Visibility"))
        .icon(if pr.shared { Icon::People } else { Icon::Lock })
        .value(now)
        .help(crate::tr!("Seuls les projets partagés quittent cette machine (collaboration). Les autres restent privés.", "Only shared projects leave this computer (collaboration). The others stay private."));
    m.sub(row, |m| {
        let help = crate::tr!("Le projet ne part plus chez les autres ; ils gardent leur copie.", "The project no longer goes to the others; they keep their copy.");
        if m.choice(Item::new(private).help(help), !pr.shared) && pr.shared {
            *ask = Some(Ask::Share(false));
        }
        let help = crate::tr!("Le projet, ses pages et sa discussion partent par la collaboration branchée.", "The project, its pages and its discussion go through the collaboration you set up.");
        if m.choice(Item::new(shared).help(help), pr.shared) && !pr.shared {
            *ask = Some(Ask::Share(true));
        }
        m.separator();
        let help = crate::tr!("Empêche de modifier ce projet et ses pages par erreur. Les IA peuvent toujours mettre à jour l'état des lieux et les tâches.", "Prevents editing this project and its pages by mistake. The AIs can still update the current state and the tasks.");
        let lock = Item::new(crate::tr!("Lecture seule", "Read-only")).help(help);
        m.check(lock, &mut pr.read_only);
        if pr.shared {
            m.separator();
            let help = crate::tr!("Une copie privée qui ne suit plus le projet partagé.", "A private copy that no longer follows the shared project.");
            if m.item(Item::new(crate::tr!("Garder une copie locale", "Keep a local copy")).help(help)) {
                *ask = Some(Ask::LocalCopy);
            }
        }
    });
}

/// « Parcours »: a box per team of the space, ticked when the project's steps go through it
/// (the last one can't be taken out), and what the route does.
fn route_rows(m: &mut Menu, pr: &mut Project, teams: &[crate::model::Team]) {
    if teams.is_empty() || pr.read_only {
        return;
    }
    let route = crate::teams::route(pr, teams);
    let n = route.len();
    let count = crate::trf!("{n} équipe{s}", "{n} team{s}", s = crate::i18n::plural(n));
    let row = Item::new(crate::tr!("Parcours", "Route")).icon(Icon::Board).value(&count);
    m.sub(row, |m| {
        m.note(crate::tr!(
            "Quand une équipe finit une étape, l'étape passe à l'équipe suivante du parcours. Après la dernière, elle attend la fusion sur main, que seul le manager fait.",
            "When a team finishes a step, the step goes to the next team of the route. After the last one, it waits for the merge on main, which only the manager does."
        ));
        for t in teams {
            let mut on = route.contains(&t.id);
            let mut item = Item::new(&t.name);
            if on && n == 1 {
                item = item.enabled(false).help(crate::tr!(
                    "Le parcours garde au moins une équipe.",
                    "The route keeps at least one team."
                ));
            }
            if m.check(item, &mut on) {
                crate::teams::toggle_in_route(pr, teams, &t.id);
            }
        }
    });
}

/// « Page du projet »: what any page's menu offers.
fn page_rows(m: &mut Menu, page: &mut Page, updated: u64, x: &Around, ask: &mut Option<Ask>) {
    let help = crate::tr!("Les versions gardées sur cet ordinateur, à remettre en place", "The versions kept on this computer, to put back");
    if m.item(Item::new(crate::tr!("Historique", "History")).help(help)) {
        *ask = Some(Ask::History);
    }
    if m.item(Item::new(crate::tr!("Exporter en Markdown", "Export as Markdown"))) {
        *ask = Some(Ask::Export);
    }
    if m.item(Item::new(crate::tr!("Dupliquer", "Duplicate"))) {
        *ask = Some(Ask::Duplicate);
    }
    m.sub(Item::new(crate::tr!("Déplacer vers", "Move to")), |m| {
        let top = Item::new(crate::tr!("Niveau principal", "Top level"));
        if m.choice(top, page.parent.is_none()) {
            page.parent = None;
        }
        for (id, title) in &x.move_to {
            if m.choice(Item::new(title), page.parent.as_ref() == Some(id)) {
                page.parent = Some(id.clone());
            }
        }
    });
    let help = crate::tr!("Tableaux, listes et titres écrits en Markdown brut redeviennent des blocs propres", "Tables, lists and headings written in raw Markdown become clean blocks again");
    if m.item(Item::new(crate::tr!("Remettre le texte en forme", "Reformat the text")).help(help)) {
        *ask = Some(Ask::Reformatted(crate::store::reformat_page(page)));
    }
    m.separator();
    let full = Item::new(crate::tr!("Pleine largeur", "Full width"));
    m.check(full, &mut page.full_width);
    m.separator();
    let words: usize = page.blocks.iter().map(|b| b.text.split_whitespace().count()).sum();
    m.note(&crate::trf!("{words} mots · modifiée {}", "{words} words · edited {}", relative_time(updated)));
}

/// « Réglages du projet »: how its sessions start, its folder, its type, its modules and the
/// accounts its AIs work on.
fn settings_rows(m: &mut Menu, pr: &mut Project, x: &Around, ask: &mut Option<Ask>) {
    if !x.running && !pr.read_only && pr.has_module(Module::Autonomous) {
        let help = crate::tr!("L'IA, le modèle, le plafond, une consigne, le mode sans fin : gardés pour les prochaines sessions de ce projet.", "The AI, the model, the ceiling, a mission, endless mode: kept for this project's next sessions.");
        if m.item(Item::new(crate::tr!("Réglages de lancement…", "Launch settings…")).help(help)) {
            *ask = Some(Ask::LaunchSettings);
        }
    }
    let editable = !pr.read_only;
    let folder = pr.folder.trim().to_string();
    let (name, path) = if folder.is_empty() {
        (crate::tr!("aucun", "none").to_string(), String::new())
    } else {
        (short_folder(&folder), tilde(&folder))
    };
    let row = Item::new(crate::tr!("Dossier…", "Folder…")).value(&name).help(&path);
    if m.item(row.enabled(editable)) {
        *ask = Some(Ask::Folder);
    }
    // Code or not: detected from the folder, or forced here (the detection can be wrong).
    let detected = crate::project::detected_code(&pr.folder);
    let said = |code: bool| if code { crate::tr!("Code", "Code") } else { crate::tr!("Sans code", "No code") };
    let auto = crate::trf!("{} (auto)", "{} (auto)", said(detected));
    let now = pr.code.map_or(auto.as_str(), said);
    let help = crate::tr!(
        "Projet de code ou non : décide des modules code (Versions, veille, terminal) et de ce que l'IA regarde et répond. Détecté d'après le dossier (un dépôt Git compte comme du code) ; choisissez ici si la détection se trompe.",
        "Code project or not: decides the code modules (Versions, watch, terminal) and what the AI looks at and answers. Detected from the folder (a git repository counts as code); choose here if the detection is wrong."
    );
    let row = Item::new(crate::tr!("Type", "Type")).value(now).help(help);
    m.sub(row.enabled(editable), |m| {
        let auto = crate::trf!(
            "Automatique (détecté : {})",
            "Automatic (detected: {})",
            if detected { crate::tr!("code", "code") } else { crate::tr!("sans code", "no code") }
        );
        for (choice, text) in [
            (None, auto.as_str()),
            (Some(true), crate::tr!("Projet de code", "Code project")),
            (Some(false), crate::tr!("Projet sans code", "Project without code")),
        ] {
            if m.choice(Item::new(text), pr.code == choice) {
                pr.code = choice;
            }
        }
    });
    let row = Item::new(crate::tr!("Modules", "Modules")).enabled(editable);
    m.sub(row, |m| module_rows(m, pr));
    if let Some((agent, id)) = crate::app::accounts_ui::project_rows(m, &x.accounts) {
        *ask = Some(Ask::Account(agent, id));
    }
}

/// A box per module, and the way back to the defaults once a choice was made.
fn module_rows(m: &mut Menu, pr: &mut Project) {
    // Read once per frame: for a code module without a choice, the folder is looked at.
    let git = pr.has_module(Module::Git);
    for module in Module::ALL {
        let (name, what) = settings_menu::module_texts(module);
        // The Versions tab only comes with Git (`project_tabs`): off without it.
        let needs_git = module == Module::Versions && !git;
        let mut on = !needs_git && pr.has_module(module);
        let what = if needs_git {
            crate::tr!("Demande le module Git.", "Needs the Git module.")
        } else {
            what
        };
        if m.check(Item::new(name).help(what).enabled(!needs_git), &mut on) {
            pr.set_module(module, Some(on));
        }
    }
    // Only our own modules: the choice for one of a newer version is kept.
    if Module::ALL.iter().any(|x| pr.module_choices.contains_key(x.key())) {
        m.separator();
        let help = crate::tr!(
            "Git, Terminal et Versions suivent le type du projet, Apps Craft est activé hors projet de code ; les autres sont activés.",
            "Git, Terminal and Versions follow the project's type, Crafting Apps is on outside code projects; the others are on."
        );
        if m.item(Item::new(crate::tr!("Revenir à l'automatique", "Back to automatic")).help(help)) {
            for module in Module::ALL {
                pr.set_module(module, None);
            }
        }
    }
}

/// Where the project stands, in small: its steps, its last activity, its tokens, and whose
/// AI works on it elsewhere.
fn standing(m: &mut Menu, pr: &Project, x: &Around) {
    let (done, total) = pr.progress();
    let (last, _, tokens) = activity(pr, 0, &x.live);
    let mut stands = crate::trf!("{done} sur {total} tâches faites · {}", "{done} of {total} tasks done · {}", relative_time(last));
    if tokens > 0 && pr.has_module(Module::Budget) {
        stands.push_str(&crate::trf!(" · {} tokens", " · {} tokens", human_tokens(tokens)));
    }
    m.note(&stands);
    let working: Vec<&str> = x.peers.iter().filter(|(_, ai)| *ai).map(|(n, _)| n.as_str()).collect();
    if !working.is_empty() {
        m.note(&crate::trf!("IA au travail chez {}", "AI at work at {}", working.join(", ")));
    }
}

impl NotesApp {
    /// The « … » menu of the project `id` under its button `more`, and « Relecture du code »
    /// it opens. Tied to the project rather than to the button: a card that moves while its
    /// menu is open keeps it.
    pub(in crate::app) fn project_menu(&mut self, more: &egui::Response, id: &str, actions: &mut Vec<Action>) {
        let ctx = more.ctx.clone();
        let popup = egui::Popup::menu(more).id(egui::Id::unique(("project-menu", id)));
        let ask = menu::show_in(popup, |m| {
            // Not for an AI the space provides: it runs on the space's account.
            let space = crate::space::current();
            let mut accounts = crate::accounts::choices(Some(id));
            accounts.retain(|c| space.space_ai(c.agent.ai().key()).is_none());
            let x = Around {
                teams: self.ws.teams.clone(),
                accounts,
                skills: self.project_skills_seen(id),
                move_to: self.move_choices(id),
                live: self.agents.by_project.get(id).cloned().unwrap_or_default(),
                peers: self.peers_in_project(id),
                filling: self.ai.filling(id),
                running: self.orch.runs.iter().any(|r| r.project == id),
                fill_via: self.ai.fill_via,
            };
            rows(m, self.ws.page_mut(id)?, &x)
        })
        .and_then(|r| r.inner);
        let mut review = false;
        let on_page = self.view == View::Page && self.current.as_deref() == Some(id);
        let own = || id.to_string();
        match ask {
            None => {}
            Some(Ask::Review) => review = true,
            Some(Ask::Fill) => {
                let folder = self.ws.page(id).and_then(|p| p.project.as_ref()).map(|p| p.folder.trim().to_string());
                let prefer = self.agents.by_project.get(id).and_then(|l| l.first()).map(|s| s.tool);
                let folder = folder.unwrap_or_default();
                crate::app::ai_fill::request(&ctx, crate::app::ai_fill::AiReq::Fill { page_id: own(), folder, prefer });
            }
            Some(Ask::ReadSkills) => {
                if self.project_skills_seen(id).is_none() {
                    ctx.request_repaint();
                }
                self.project_skills(id);
            }
            Some(Ask::SwitchSkill(dir, on)) => {
                self.switch_project_skill(id, &dir, on);
                // Read again now: the open menu keeps its rows.
                self.project_skills(id);
            }
            Some(Ask::ShowSkills) => actions.push(Action::ShowSkills),
            Some(Ask::Share(on)) => self.set_project_shared(id, on),
            Some(Ask::LocalCopy) => actions.push(Action::LocalCopy(own())),
            Some(Ask::History) => {
                // Shown beside the page: opened first from a card.
                if !on_page {
                    actions.push(Action::Open(own()));
                }
                actions.push(Action::PageVersions(own()));
            }
            Some(Ask::Export) => actions.push(Action::Export(own())),
            Some(Ask::Duplicate) => actions.push(Action::Duplicate(own())),
            Some(Ask::Reformatted(n)) => {
                self.ack(crate::trf!("{n} bloc{s} remis en forme.", "{n} block{s} reformatted.", s = crate::i18n::plural(n)));
            }
            Some(Ask::LaunchSettings) => actions.push(Action::LaunchSettings(own())),
            Some(Ask::Folder) => {
                // Its field shows under the page's head.
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("edit-folder", id)), true));
                if !on_page {
                    actions.push(Action::Open(own()));
                }
            }
            Some(Ask::Account(agent, account)) => self.choose_account(agent, Some(id), account.as_deref()),
            Some(Ask::Trash) => actions.push(Action::Trash(own())),
        }
        let review_id = egui::Id::unique(("project-code-review", id));
        if !review && !egui::Popup::is_id_open(&ctx, review_id) {
            return;
        }
        let Some(pr) = self.ws.page(id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        if offers_code_review(pr) {
            let existing: Vec<String> = pr.steps.iter().map(|s| s.title.clone()).collect();
            let folder = pr.folder.clone();
            let t = tone(ctx.global_style().visuals.dark_mode);
            code_review_popup(more, review_id, review, &t, &folder, (&mut self.ai, id, &existing));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::skills_ui::ProjectSkill;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        page: Page,
        x: Around,
        asked: Vec<Ask>,
        fonts: bool,
    }

    /// The menu of a project of code, with teams, open under « Plus ».
    fn opened(change: impl FnOnce(&mut Tested)) -> Harness<'static, Tested> {
        let mut page = Page::new("Orchestra", None);
        let mut pr = Project::new("");
        pr.code = Some(true);
        page.project = Some(pr);
        let mut s = Tested {
            page,
            x: Around { teams: crate::teams::defaults(), ..Default::default() },
            asked: vec![],
            fonts: false,
        };
        change(&mut s);
        let mut h = Harness::builder().with_size([600.0, 900.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                let more = ui.button("Plus");
                if let Some(ask) = menu::show(&more, |m| rows(m, &mut s.page, &s.x)).and_then(|r| r.inner) {
                    s.asked.push(ask);
                }
            },
            s,
        );
        h.run();
        click(&mut h, "Plus");
        h
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn seen(h: &Harness<'static, Tested>, label: &str) -> bool {
        h.query_by_label(label).is_some()
    }

    fn project<'a>(h: &'a Harness<'static, Tested>) -> &'a Project {
        h.state().page.project.as_ref().unwrap()
    }

    /// The rows in the mockup's order, the progress last.
    #[test]
    fn the_menu_has_the_mockups_rows() {
        let h = opened(|_| {});
        let tops: Vec<f32> = [
            "Remplir avec l'IA",
            "Skills du projet",
            "Visibilité : Privé",
            "Parcours : 4 équipes",
            "Page du projet",
            "Réglages du projet",
            "Mettre à la corbeille",
        ]
        .iter()
        .map(|l| h.get_by_label(l).rect().top())
        .chain([h.get_by_label_contains("0 sur 0 tâches faites").rect().top()])
        .collect();
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
        // No folder: nothing to read, and why it can't be filled in is said.
        assert!(!seen(&h, "Relire le code"));
        h.get_by_label("Indiquez d'abord le dossier du projet.");
    }

    /// Every action of the two old menus is still there, one page further.
    #[test]
    fn no_action_of_the_old_menus_is_lost() {
        let account = crate::accounts::Choice {
            agent: crate::auto::Agent::Codex,
            accounts: vec![],
            default: crate::accounts::USUAL.into(),
            project: None,
        };
        let mut h = opened(|s| {
            s.page.project.as_mut().unwrap().shared = true;
            s.x.accounts = vec![account];
            s.x.move_to = vec![("p2".into(), "Archives".into())];
        });
        for (sub, rows) in [
            ("Skills du projet", &["Gérer les skills…"][..]),
            ("Visibilité : Partagé", &["Privé", "Partagé", "Lecture seule", "Garder une copie locale"]),
            ("Page du projet", &["Historique", "Exporter en Markdown", "Dupliquer", "Déplacer vers", "Remettre le texte en forme", "Pleine largeur"]),
            ("Réglages du projet", &["Réglages de lancement…", "Dossier… : aucun", "Type : Code", "Modules", "Compte Codex : Par défaut (habituel)"]),
        ] {
            click(&mut h, sub);
            for row in rows {
                assert!(seen(&h, row), "{sub} › {row}");
            }
            let title = sub.split(" : ").next().unwrap();
            click(&mut h, &format!("Retour : {title}"));
        }
        click(&mut h, "Page du projet");
        click(&mut h, "Déplacer vers");
        click(&mut h, "Archives");
        assert_eq!(h.state().page.parent.as_deref(), Some("p2"));
    }

    #[test]
    fn the_visibility_shares_and_locks() {
        let mut h = opened(|_| {});
        click(&mut h, "Visibilité : Privé");
        assert!(!seen(&h, "Garder une copie locale"), "nothing to copy while private");
        click(&mut h, "Lecture seule");
        assert!(project(&h).read_only && seen(&h, "Lecture seule"), "the box leaves it open");
        click(&mut h, "Retour : Visibilité");
        // Read-only: nothing that changes the project, but its page and the trash.
        for gone in ["Remplir avec l'IA", "Skills du projet", "Parcours : 4 équipes"] {
            assert!(!seen(&h, gone), "{gone}");
        }
        click(&mut h, "Visibilité : Privé");
        click(&mut h, "Privé");
        assert!(h.state().asked.is_empty(), "already private");
        click(&mut h, "Plus");
        click(&mut h, "Visibilité : Privé");
        click(&mut h, "Partagé");
        assert_eq!(h.state().asked, [Ask::Share(true)]);
    }

    #[test]
    fn the_route_keeps_a_team() {
        let mut h = opened(|s| {
            s.x.teams.truncate(2);
        });
        let names: Vec<String> = h.state().x.teams.iter().map(|t| t.name.clone()).collect();
        click(&mut h, "Parcours : 2 équipes");
        click(&mut h, &names[0]);
        let left = crate::teams::route(project(&h), &h.state().x.teams);
        assert_eq!(left, [h.state().x.teams[1].id.clone()]);
        click(&mut h, &names[1]);
        assert_eq!(crate::teams::route(project(&h), &h.state().x.teams), left, "the last one stays");
    }

    /// Several modules in a row, then back to the defaults.
    #[test]
    fn the_settings_turn_modules_on_and_off() {
        let mut h = opened(|_| {});
        click(&mut h, "Réglages du projet");
        click(&mut h, "Modules");
        assert!(!seen(&h, "Revenir à l'automatique"));
        click(&mut h, "Terminal");
        click(&mut h, "Git");
        assert!(!project(&h).has_module(Module::Terminal) && !project(&h).has_module(Module::Git));
        click(&mut h, "Versions");
        assert!(project(&h).has_module(Module::Versions), "greyed out without Git");
        click(&mut h, "Revenir à l'automatique");
        assert!(project(&h).module_choices.is_empty());
    }

    #[test]
    fn a_skill_is_switched_on_for_this_project() {
        let skill = |name: &str, danger: bool| ProjectSkill {
            dir: format!("/store/{name}").into(),
            name: name.into(),
            on: false,
            global: false,
            danger,
        };
        let mut h = opened(|s| s.x.skills = Some(ProjectSkills::List(vec![skill("tdd", false), skill("louche", true)])));
        click(&mut h, "Skills du projet");
        assert_eq!(h.state().asked.last(), Some(&Ask::ReadSkills));
        click(&mut h, "tdd");
        assert!(h.state().asked.contains(&Ask::SwitchSkill("/store/tdd".into(), true)));
        assert!(seen(&h, "tdd"), "the menu stays open");
        click(&mut h, "louche : bloqué");
        assert!(h.state().asked.contains(&Ask::SwitchSkill("/store/louche".into(), true)));
        assert!(!seen(&h, "tdd"), "confirmed elsewhere: the menu closes");
    }

    /// Filling in and the trash are confirmed first.
    #[test]
    fn filling_in_and_the_trash_are_confirmed() {
        let dir = std::env::temp_dir().join(format!("orch-menu-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let mut h = opened(|s| {
            let pr = s.page.project.as_mut().unwrap();
            pr.folder = folder;
            pr.summary = "Fait".into();
        });
        click(&mut h, "Remplir avec l'IA");
        h.get_by_label_contains("seront remplacés");
        assert!(h.state().asked.is_empty());
        click(&mut h, "Remplacer");
        assert_eq!(h.state().asked, [Ask::Fill]);
        click(&mut h, "Plus");
        click(&mut h, "Mettre à la corbeille");
        assert_eq!(h.state().asked, [Ask::Fill]);
        click(&mut h, "Mettre à la corbeille");
        assert_eq!(h.state().asked, [Ask::Fill, Ask::Trash]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
