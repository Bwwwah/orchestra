//! The one « … » menu of a project (`kit::menu`): the same on its page's head
//! and on its card in « Choix du projet ». What the AIs can do for it, who sees it,
//! its page, its settings, the trash, then where it stands.

use super::*;
use crate::app::icons::Icon;
use crate::app::parts::kit::menu::{self, Item, Menu};
use crate::app::skills_ui::ProjectSkills;

/// What the menu shows besides the project's own page.
#[derive(Default)]
struct Around {
    /// None: not read yet (asked with `Ask::ReadSkills`).
    skills: Option<ProjectSkills>,
    /// The pages it can be moved under (id, title).
    move_to: Vec<(String, String)>,
    live: Vec<SessionInfo>,
    peers: Vec<(String, bool)>,
    /// An AI is filling the project in.
    filling: bool,
    /// The service whose model fills projects in, if one is chosen in the settings.
    fill_via: Option<&'static str>,
    /// The AIs of this computer that open in a terminal, allowed by the space.
    ais: Vec<crate::auto::Agent>,
    /// The models of the providers connected in OpenCode.
    models: Vec<crate::catalog::ModelInfo>,
    /// The AIs added by hand, allowed by the space.
    own_ais: Vec<crate::own_ai::OwnAi>,
}

/// What a row asks for, beyond what it changes in the page itself.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Review,
    Fill,
    /// The outside view of a project without a « Code » tab.
    OutsideView,
    ReadSkills,
    /// An AI opened in the project's folder, with this model (empty: its own default).
    OpenAi(crate::auto::Agent, String),
    /// An AI added by hand (its id), its command confirmed.
    OpenOwn(String),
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
    /// « Réglages du projet », in their panel (`settings_panel`).
    Settings,
    Trash,
}

/// The menu's rows for the project of `page`, and what one of them asks for.
fn rows(m: &mut Menu, page: &mut Page, x: &Around) -> Option<Ask> {
    let mut ask = None;
    let updated = page.updated;
    let pr = page.project.as_mut()?;
    ai_rows(m, pr, x, &mut ask);
    // With code, the outside view is in the « Code » tab. Read-only: only one to read.
    if code_views(pr.is_code(), &pr.modules()).is_empty()
        && (!pr.read_only || pr.review.is_some())
        && m.item(Item::new(crate::tr!("Regard extérieur", "Outside view")).icon(Icon::Search))
    {
        ask = Some(Ask::OutsideView);
    }
    m.separator();
    visibility_rows(m, pr, &mut ask);
    m.sub(
        Item::new(crate::tr!("Page du projet", "Project page")).icon(Icon::Page),
        |m| page_rows(m, page, updated, x, &mut ask),
    );
    m.separator();
    let settings = Item::new(crate::tr!("Réglages du projet", "Project settings")).icon(Icon::Gear);
    if m.item(settings) {
        ask = Some(Ask::Settings);
    }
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
    standing(m, page.project.as_ref()?, x);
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
    if !(x.ais.is_empty() && x.own_ais.is_empty()) && !folder.is_empty() {
        let open = Item::new(crate::tr!("Ouvrir une IA dans le terminal", "Open an AI in the terminal"));
        m.sub(open.icon(Icon::Code), |m| open_rows(m, x, ask));
    }
    let skills = Item::new(crate::tr!("Skills du projet", "Project skills")).icon(Icon::Library);
    m.sub(skills, |m| skill_rows(m, x.skills.as_ref(), ask));
}

/// The AIs that open in the project's folder; OpenCode's models are those of the providers the
/// person connected in it.
fn open_rows(m: &mut Menu, x: &Around, ask: &mut Option<Ask>) {
    use crate::auto::Agent;
    use crate::catalog::{by_provider, provider_label};
    for a in &x.ais {
        if *a != Agent::OpenCode || x.models.is_empty() {
            if m.item(Item::new(a.label())) {
                *ask = Some(Ask::OpenAi(*a, String::new()));
            }
            continue;
        }
        m.sub(Item::new(a.label()), |m| {
            let usual = crate::tr!("Modèle réglé dans OpenCode", "Model set in OpenCode");
            if m.item(Item::new(usual)) {
                *ask = Some(Ask::OpenAi(*a, String::new()));
            }
            m.separator();
            for (provider, list) in by_provider(&x.models) {
                m.sub(Item::new(provider_label(provider)), |m| {
                    for model in list {
                        if m.item(Item::new(&model.label)) {
                            *ask = Some(Ask::OpenAi(*a, model.id.clone()));
                        }
                    }
                });
            }
        });
    }
    m.separator();
    for ai in &x.own_ais {
        let go = crate::tr!("Lancer", "Run");
        if m.confirm(Item::new(&ai.name), &ai.question(false), go) {
            *ask = Some(Ask::OpenOwn(ai.id.clone()));
        }
    }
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
                // What its check found is explained on the screen Skills, which opens: the menu
                // closes.
                let picked = if s.danger && !s.on {
                    item = item.icon(Icon::Lock).value(crate::tr!("à confirmer", "to confirm")).help(crate::tr!(
                        "La vérification de sécurité y a trouvé un danger : vous confirmerez dans Réglages › Skills.",
                        "The security check found a danger in it: you confirm in Settings › Skills."
                    ));
                    m.item(item)
                } else if s.to_check && !s.on {
                    item = item.value(crate::tr!("à vérifier", "to check")).help(crate::tr!(
                        "La vérification de sécurité y a relevé un point : il est expliqué dans Réglages › Skills avant de l'activer.",
                        "The security check found something in it: it is explained in Settings › Skills before switching it on."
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
    let words: usize = page.blocks.iter().map(|b| b.text.split_whitespace().count()).sum();
    m.note(&crate::trf!("{words} mots · modifiée {}", "{words} words · edited {}", relative_time(updated)));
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
    /// The AIs added by hand that the space allows.
    pub(in crate::app) fn own_ais_here(&self) -> Vec<crate::own_ai::OwnAi> {
        let space = crate::space::current();
        let all = self.ws.settings.own_ais.iter();
        all.filter(|a| space.may_run(&a.key())).cloned().collect()
    }

    /// The AIs installed here that open in a terminal and that the space allows.
    pub(in crate::app) fn terminal_ais(&self) -> Vec<crate::auto::Agent> {
        let states = self.ais.states.lock_or_recover();
        let here = crate::app::first_run::wizard::team_ais(states.as_deref().unwrap_or_default());
        let space = crate::space::current();
        let all = crate::auto::Agent::ALL.into_iter();
        all.filter(|a| here.contains(&a.ai()) && space.may_run(a.ai().key())).collect()
    }

    /// The « … » menu of the project `id` under its button `more`, and « Relecture du code »
    /// it opens. Tied to the project rather than to the button: a card that moves while its
    /// menu is open keeps it.
    pub(in crate::app) fn project_menu(&mut self, more: &egui::Response, id: &str, actions: &mut Vec<Action>) {
        let ctx = more.ctx.clone();
        let popup = egui::Popup::menu(more).id(egui::Id::unique(("project-menu", id)));
        let ask = menu::show_in(popup, |m| {
            let ais = self.terminal_ais();
            let x = Around {
                skills: self.project_skills_seen(id),
                move_to: self.move_choices(id),
                live: self.agents.by_project.get(id).cloned().unwrap_or_default(),
                peers: self.peers_in_project(id),
                filling: self.ai.filling(id),
                fill_via: self.ai.fill_via,
                models: if ais.contains(&crate::auto::Agent::OpenCode) {
                    let ctx = ctx.clone();
                    crate::catalog::opencode_connected(move || ctx.request_repaint())
                } else {
                    Vec::new()
                },
                ais,
                own_ais: self.own_ais_here(),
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
            Some(Ask::OutsideView) => {
                super::show_review(&ctx, id);
                if !on_page {
                    actions.push(Action::Open(own()));
                }
            }
            Some(Ask::Fill) => {
                let folder = self.ws.page(id).and_then(|p| p.project.as_ref()).map(|p| p.folder.trim().to_string());
                let prefer = self.agents.by_project.get(id).and_then(|l| l.first()).map(|s| s.tool);
                let folder = folder.unwrap_or_default();
                crate::app::ai_fill::request(&ctx, crate::app::ai_fill::AiReq::Fill { page_id: own(), folder, prefer });
            }
            Some(Ask::OpenAi(agent, model)) => {
                if let Some(pr) = self.ws.page(id).and_then(|p| p.project.as_ref()) {
                    crate::app::term_ui::request_ai(&ctx, agent, pr.folder.trim(), &model, "");
                }
            }
            Some(Ask::OpenOwn(own)) => {
                let ai = self.ws.settings.own_ais.iter().find(|a| a.id == own);
                let pr = self.ws.page(id).and_then(|p| p.project.as_ref());
                if let (Some(ai), Some(pr)) = (ai, pr) {
                    crate::app::term_ui::request_own(&ctx, ai, pr.folder.trim(), None);
                }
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
            Some(Ask::ShowSkills) => actions.push(Action::ShowSkills(own())),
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
            Some(Ask::Settings) => self.open_project_settings(own()),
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

    /// The menu of a project of code, open under « Plus ».
    fn opened(change: impl FnOnce(&mut Tested)) -> Harness<'static, Tested> {
        let mut page = Page::new("Orchestra", None);
        let mut pr = Project::new("");
        pr.code = Some(true);
        page.project = Some(pr);
        let mut s = Tested {
            page,
            x: Around::default(),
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
        let mut h = opened(|s| {
            s.page.project.as_mut().unwrap().shared = true;
            s.x.move_to = vec![("p2".into(), "Archives".into())];
        });
        for (sub, rows) in [
            ("Skills du projet", &["Gérer les skills…"][..]),
            ("Visibilité : Partagé", &["Privé", "Partagé", "Lecture seule", "Garder une copie locale"]),
            ("Page du projet", &["Historique", "Exporter en Markdown", "Dupliquer", "Déplacer vers", "Remettre le texte en forme"]),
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
        for gone in ["Remplir avec l'IA", "Skills du projet"] {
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

    /// A project without code has no « Code » tab: its outside view opens from here.
    #[test]
    fn the_outside_view_of_a_project_without_code_opens_from_the_menu() {
        assert!(!seen(&opened(|_| {}), "Regard extérieur"), "in the « Code » tab");
        let without = |s: &mut Tested| s.page.project.as_mut().unwrap().code = Some(false);
        let mut h = opened(without);
        click(&mut h, "Regard extérieur");
        assert_eq!(h.state().asked, [Ask::OutsideView]);
        // Read-only: still readable when there is one, nothing to ask for otherwise.
        let h = opened(|s| {
            without(s);
            s.page.project.as_mut().unwrap().read_only = true;
        });
        assert!(!seen(&h, "Regard extérieur"));
    }

    /// They have their own panel (`settings_panel`): the menu closes.
    #[test]
    fn the_settings_open_their_panel() {
        let mut h = opened(|_| {});
        click(&mut h, "Réglages du projet");
        assert_eq!(h.state().asked, [Ask::Settings]);
        assert!(!seen(&h, "Réglages du projet"));
    }

    #[test]
    fn a_skill_is_switched_on_for_this_project() {
        let skill = |name: &str, danger: bool| ProjectSkill {
            dir: format!("/store/{name}").into(),
            name: name.into(),
            on: false,
            global: false,
            danger,
            to_check: false,
        };
        let web = ProjectSkill { to_check: true, ..skill("web", false) };
        let mut h = opened(|s| s.x.skills = Some(ProjectSkills::List(vec![skill("tdd", false), skill("louche", true), web])));
        click(&mut h, "Skills du projet");
        assert_eq!(h.state().asked.last(), Some(&Ask::ReadSkills));
        click(&mut h, "tdd");
        assert!(h.state().asked.contains(&Ask::SwitchSkill("/store/tdd".into(), true)));
        assert!(seen(&h, "tdd"), "the menu stays open");
        assert!(seen(&h, "web : à vérifier"));
        click(&mut h, "louche : à confirmer");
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
