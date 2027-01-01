//! The window: sidebar with the page tree, block editor, databases, quick search,
//! trash, and the AI (MCP) and collaboration panels.

use crate::collab;
use crate::model::*;
use crate::store;
use eframe::egui::{self, Color32, FontId, Key, RichText};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime};

const ICONS: [&str; 20] = [
    "📄", "📝", "✅", "📌", "💡", "📚", "🎯", "📅", "🏠", "⭐", "🔥", "🔑", "💼", "🎨", "🔧", "🌱",
    "🚀", "❤", "🎵", "✈",
];

#[derive(PartialEq, Clone, Copy, Debug)]
enum View {
    Page,
    Home,
    Trash,
    Projects,
    /// « Mes tâches »: the open tasks of every project (my_tasks.rs).
    Tasks,
    Orchestra,
    Inbox,
    /// « Demander à l'IA »: the conversations of every project (ask_ui.rs).
    Ask,
    /// The debates, or the one open (debate_ui.rs).
    Debates,
    /// The skills, one project at a time (skills_ui/screen.rs).
    Skills,
    /// « Aperçu »: a project's app in a web view (browser_ui.rs).
    Browser,
    /// The Design team made ready: its tools, its AI, its skills (design_team.rs).
    DesignTeam,
    /// The mockups of a step, to choose one (mockup_choice.rs).
    Mockups,
}

const INBOX_BADGE_DELAY: Duration = Duration::from_secs(3);

fn inbox_badges_visible(view: View, elapsed: Duration) -> bool {
    view != View::Inbox || !inbox_seen(elapsed)
}

/// Long enough in the inbox for its messages to count as seen.
fn inbox_seen(elapsed: Duration) -> bool {
    elapsed >= INBOX_BADGE_DELAY
}

enum Action {
    Open(String),
    NewPage(Option<String>),
    NewDatabase(Option<String>),
    ToggleExpand(String),
    Trash(String),
    /// A row of the database of `page` (of its block `block`) or steps of the project of a
    /// page, put in the trash (trash.rs).
    TrashRow {
        page: String,
        block: Option<String>,
        row: String,
    },
    TrashSteps(String, Vec<String>),
    /// The tasks selected in a project's « Tâches » tab go to the trash, said there with
    /// « Annuler » (project id, their ids, what to say).
    TrashSelected(String, Vec<String>, String),
    /// That « Annuler » (project id, what went).
    PutBackSteps(String, crate::trash::TrashedSteps),
    /// The trash screen: a page, a row or a step brought back or
    /// deleted for good, and the whole trash emptied.
    RestoreTrashed(crate::trash::Ref),
    DeleteTrashed(crate::trash::Ref),
    EmptyTrash,
    Duplicate(String),
    OpenRow {
        page: String,
        block: Option<String>,
        row: String,
    },
    /// « Débattre » on a row of a base of ideas (its page, the row).
    DebateIdea(String, String),
    InsertSubpage {
        page: String,
        at: usize,
    },
    Export(String),
    NewProject(projects::NewProject),
    RevertDoc(String),
    LocalCopy(String),
    /// « Lancer une IA » on a project's page: an autonomous session with its kept choices.
    LaunchAuto(String),
    /// « Lancer les sessions » in the plan of « Lancer une IA »: the project's session and one
    /// for each other AI open steps are entrusted to.
    LaunchAll(String),
    /// « Valider et lancer » on the maestro's plan: as `LaunchAll`, but merging into main,
    /// sending to GitHub and publishing a version stay the person's (`RunRecord::person_ships`).
    LaunchPlan(String),
    /// « Lancer » on a step entrusted to an AI, or « Lancer avec mon IA » on one of the
    /// person's (project id, step id): a session on it alone.
    LaunchStep(String, String),
    /// « Lancer les N » on the tasks selected (project id, those that can go, how many can't):
    /// they join the project's launch queue.
    QueueTasks(String, Vec<String>, usize),
    /// The same from « Mes tâches »: tasks of one or several projects (project id, step ids).
    QueueChosen(Vec<(String, Vec<String>)>),
    /// A click on a project's launch queue.
    Queue(String, crate::launch_queue::Act),
    /// « Découper avec l'IA » on a step (project id, step id): the AI proposes sub-tasks.
    SplitStep(String, String),
    /// « Lancer un débat » on what the AI proposed for a new task (project id): it waits for the
    /// debate, which is shown.
    DebateTask(String, Box<ai_sort::Proposal>),
    /// « Passer aux équipes » on a debated task (project id, its group) whose debate is
    /// accepted: the AI proposes its sub-tasks from what was decided.
    PrepareTask(String, String),
    /// « Ouvrir le débat » (its id).
    OpenDebate(String),
    /// The mockups of a step, to choose one (project id, step).
    ShowMockups(String, String),
    /// Show the Orchestration page.
    ShowOrchestra,
    /// « Projets » in the path above a project's title: the projects.
    ShowProjects,
    /// « N autres questions » over a project's overview: the inbox.
    ShowInbox,
    /// « Regarder » on a step's live line: the Orchestration page, on that session's terminal.
    WatchRun(String),
    /// « Aperçu » of a project (its page id), from the live session given, if any.
    Preview(String, Option<String>),
    /// « Gérer les skills… »: the screen Skills.
    ShowSkills,
    /// « Voir ce skill » in a task's details (project id, its name).
    ShowSkill(String, String),
    /// « Brancher une IA » on a project's page, while none can work alone: Settings › AI.
    ShowAiSettings,
    /// « Versions de la page… » in the page's « … » menu.
    PageVersions(String),
    /// « Gérer les membres… » on a team project's page: the space's administration window.
    ManageMembers,
    /// « Ouvrir la discussion » in a project's Activity block: the side panel, on the team's
    /// discussion.
    OpenDiscussion,
    /// « Parcourir… » in the head of a project whose folder isn't on this computer.
    PickFolder(String),
    /// The folder typed there (project id, folder).
    SetFolder(String, String),
}

pub struct NotesApp {
    ws: Workspace,
    current: Option<String>,
    view: View,
    expanded: HashSet<String>,
    focus: Option<(String, Option<usize>)>,
    search_open: bool,
    search_query: String,
    search_focus: bool,
    search_ask: search::Ask,
    search_sel: usize,
    /// The AI bubble (see ai_bubble.rs).
    bubble: ai_bubble::Bubble,
    /// The team discussion's panel (see team_talk.rs).
    team_talk: team_talk::TeamTalk,
    /// « Demander à l'IA » (see ask_ui.rs).
    ask: ask_ui::AskUi,
    /// The same, in the tab of each project whose tab was opened.
    ask_tabs: HashMap<String, ask_ui::AskUi>,
    /// The debates' screen (see debate_ui.rs).
    debates: debate_ui::Debates,
    /// « Aperçu », the app of a project (see browser_ui.rs).
    browser: browser_ui::Browser,
    /// Popups on screen (see notices.rs); the messages themselves go to the inbox.
    toasts: Vec<notices::Toast>,
    /// The tutorial in progress (see tutorial.rs).
    tour: Option<tutorial::Tour>,
    /// The first use's question about the AI to use, while it is on screen (first_run.rs).
    first_run: Option<Box<first_run::wizard::Wizard>>,
    /// That question is answered: the tutorial starts as soon as the terminal is done.
    tour_waits: bool,
    /// Messages raised while the workspace is borrowed, shown at the end of the frame.
    said: Vec<notices::Notice>,
    toast_seq: u64,
    snapshot: HashMap<String, String>,
    settings_snapshot: String,
    dirty_since: Option<Instant>,
    known_mtime: Option<SystemTime>,
    /// Pages edited here, waiting for their next version (history.rs).
    history: crate::history::Pending,
    /// What ⌘Z undoes on each page (undo.rs).
    undo: crate::undo::Histories,
    /// Inbox messages deleted here: a merge with the file on disk must not bring them back.
    inbox_removed: HashSet<String>,
    /// When the person entered the inbox, so its unread badges can fade after a short while.
    inbox_entered_at: Option<Instant>,
    last_poll: Instant,
    export_dir: String,
    import_path: String,
    /// The path being typed in « Changer de dossier » (settings).
    data_dir_draft: String,
    new_col: (String, ColumnKind),
    applied_theme: Option<egui::ThemePreference>,
    shot: Option<crate::shot::Shot>,
    settings_tab: Option<SettingsTab>,
    /// The screen the settings were opened over: they go when it changes.
    settings_over: Option<View>,
    settings_search: String,
    /// The screen Skills: the skills found and when, read again every few seconds
    /// while the tab is shown (see skills.rs).
    skills_seen: Option<(Instant, Vec<crate::skills::Skill>)>,
    /// The scopes of the screen Skills whose whole list is shown.
    skills_all: std::collections::HashSet<String>,
    /// The screen Skills: adding a skill from a GitHub address.
    skill_add: skills_ui::SkillAdd,
    /// Settings › Messaging: the bot token being typed and the last connection check.
    bot_check: messaging_ui::BotCheck,
    ctx: egui::Context,
    live: Option<crate::live::Live>,
    peers: std::collections::BTreeMap<String, live_ui::Peer>,
    live_sent: HashMap<String, u64>,
    live_deleted_sent: usize,
    live_presence: Option<(Option<String>, Instant)>,
    /// A team space: for each message sent to its server not yet acknowledged, the time it
    /// left (everything edited before was in it). See team.rs.
    team_marks: std::collections::VecDeque<u64>,
    /// A team space: the caret last told to the others (block, character).
    live_caret: Option<(String, usize)>,
    /// A team space's administration window: open, and the server's last answer.
    admin_open: bool,
    team_admin: Option<crate::team::AdminView>,
    /// The invitation just made, while its window is open (invite_ui.rs).
    invite_card: Option<invite_ui::InviteCard>,
    /// The search for the local network's spaces, while « Rejoindre un espace » is open
    /// (lan_ui.rs).
    lan: Option<lan_ui::LanSearch>,
    /// « Nouvel espace… » or « Rejoindre un espace… », while its window is open.
    space_dialog: Option<spaces_ui::SpaceDialog>,
    /// The team space's server, while the app runs it (host_ui.rs).
    server: Option<crate::team::Server>,
    /// The screens behind and ahead, for « Retour » and « Suivant » (places.rs).
    trail: places::Trail,
    /// The « Nouveau projet » form, when open.
    new_project: Option<projects::NewProject>,
    /// The project whose « Réglages de lancement » window is open.
    launch_settings: Option<String>,
    /// « Réglages du projet », a panel (see projects/settings_panel.rs).
    project_settings: projects::SettingsPanel,
    /// The folder being picked for a project (see projects/folder.rs).
    folder_change: projects::folder::FolderChange,
    /// The points of the security message shown in the inbox.
    security_look: Option<orch_ui::SecurityLook>,
    /// The skills of the message shown in the inbox that asks to allow some.
    asks_look: Option<orch_ui::AsksLook>,
    /// The Design team's screen: where its skills stand, and those being fetched.
    design_team: design_team::DesignUi,
    /// The step whose mockups are shown, and what the person typed there.
    mockups: mockup_choice::ChoiceUi,
    /// The page whose « Versions » window is open, with its versions (history.rs).
    page_versions: Option<page_versions::Open>,
    /// Text of the "add a step" field on a project page.
    new_step: String,
    /// Claude Code / Codex sessions read live from disk, and which project each belongs to.
    watcher: Option<crate::sessions::Watcher>,
    agents: projects::LiveIndex,
    /// "Synchroniser avec les IA": the folders offered, then the run in progress.
    sync_dialog: Option<Vec<projects::SyncCandidate>>,
    sync_run: Option<crate::sync::SyncRun>,
    /// Terminals in the bottom dock.
    terms: Vec<crate::terminal::Term>,
    term_active: usize,
    term_open: bool,
    term_focus: bool,
    /// What the start-up MCP setup did (filled by a background thread).
    mcp_report: std::sync::Arc<std::sync::Mutex<Option<crate::setup::Report>>>,
    mcp_report_shown: bool,
    /// Whether the AIs' first check at start was looked at for entries starting another
    /// Orchestra program than this app (`setup::elsewhere_summary`).
    program_checked: bool,
    /// The danger zone's action waiting for its confirmation (Settings › General).
    danger_armed: Option<String>,
    /// The name typed to confirm the armed action, for those that ask for it.
    danger_typed: String,
    /// The copies of the workspace file offered by « Restaurer… » (Settings › General),
    /// read when the list opens; None while it is closed.
    saved_copies: Option<Vec<store::SavedCopy>>,
    /// What « Avant de désinstaller » did (filled by a background thread).
    uninstall_report: std::sync::Arc<std::sync::Mutex<Option<Vec<String>>>>,
    ais: ai_ui::Ais,
    orch: orch_ui::Orch,
    upd: update_ui::Upd,
    craft: craft_ui::CraftUi,
    versions: versions::Versions,
    /// Last look at the projects' documentation files.
    docs_checked: Option<Instant>,
    /// "Regard extérieur" asked to an AI, per project page, while it runs.
    reviews: HashMap<String, projects::ReviewJob>,
    /// The summary of the day before being written for « Tableau du matin ».
    morning_digest: morning::DigestJob,
    ai: ai_fill::AiJobs,
    /// Discussion messages already sent to the others (real time).
    chat_sent: HashSet<String>,
    /// A team space: the teams and their document as last sent to its server (teams.rs);
    /// None: not sent since the connection.
    teams_sent: Option<(Vec<crate::model::Team>, Option<String>)>,
    /// A team space: the team discussion's document as its server last had it from here
    /// (discussion.rs); None: not sent since the connection.
    discussion_sent: Option<String>,
    /// A team space: the debates its server has from here (debate/share.rs).
    debates_sent: crate::debate::share::Sent,
    /// Right-hand panel open, and what it shows (`side::DISCUSSION` and the others).
    side_open: bool,
    side_tab: u8,
    /// The navigation column folded or unfolded by hand with its button:
    /// (what the screen asked for then, what the person chose). Forgotten when the screen asks
    /// for something else, so each screen starts from its own level.
    nav_fold_by_hand: Option<(bool, bool)>,
    /// The team the dashboard is filtered on, chosen in the navigation column's « Équipes ».
    dashboard_team: Option<String>,
    chat_draft: String,
    ai_draft: String,
    /// The reply being typed under a project's conversation with the AI.
    thread_draft: String,
    /// The AI's session the panel shows; None: the project's latest.
    ai_session: Option<String>,
    transcripts: HashMap<String, (u64, std::sync::Arc<Vec<crate::sessions::Turn>>)>,
    /// Space taken this frame by the side panel (right) and the terminal dock (bottom).
    side_w: f32,
    dock_h: f32,
    /// This window among the others, each on its own space (windows_ui.rs).
    windows: Windows,
}

impl NotesApp {
    fn inbox_badges_visible(&self) -> bool {
        let elapsed = self
            .inbox_entered_at
            .map_or(Duration::ZERO, |entered| entered.elapsed());
        // Left the inbox during this frame: its messages are read at the next one, so the
        // badge doesn't come back meanwhile.
        let view = if self.inbox_entered_at.is_some() {
            View::Inbox
        } else {
            self.view
        };
        inbox_badges_visible(view, elapsed)
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        open: Option<String>,
        mut windows: Windows,
    ) -> Self {
        // The system's language first (for a brand-new workspace), then the chosen one.
        crate::i18n::set("auto");
        // A workspace file that already exists belongs to someone who has used the app: the
        // tutorial must not start by itself after an update (older files lack `tutorial_seen`).
        // The settings are the person's own, whatever the space.
        store::use_space(&windows.shown);
        let had_workspace = store::workspace_path().exists();
        let mut ws = store::load();
        // A team space: every block gets its document before anyone edits it.
        crate::collab::give_documents(&mut ws, None, true);
        if windows.shown != crate::space::LOCAL {
            // The person's settings, with this space's own last screen.
            let own = std::mem::replace(&mut ws.settings, store::personal_settings());
            ws.settings.take_place(&own);
        }
        windows.seen = ws.settings.clone();
        if had_workspace {
            ws.settings.tutorial_seen = true;
        }
        crate::i18n::set(&ws.settings.language);
        let first = ws
            .pages
            .iter()
            .find(|p| !p.trashed && p.parent.is_none())
            .map(|p| p.id.clone());
        let export_dir = dirs::document_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("Orchestra - export")
            .display()
            .to_string();
        let mut app = NotesApp {
            ws,
            current: first,
            view: View::Page,
            expanded: HashSet::new(),
            focus: None,
            search_open: false,
            search_query: String::new(),
            search_focus: false,
            search_ask: Default::default(),
            bubble: Default::default(),
            team_talk: Default::default(),
            ask: Default::default(),
            ask_tabs: HashMap::new(),
            debates: Default::default(),
            browser: Default::default(),
            search_sel: 0,
            toasts: vec![],
            tour: None,
            first_run: None,
            tour_waits: false,
            said: vec![],
            toast_seq: 0,
            snapshot: HashMap::new(),
            settings_snapshot: String::new(),
            dirty_since: None,
            known_mtime: None,
            history: Default::default(),
            undo: Default::default(),
            inbox_removed: HashSet::new(),
            inbox_entered_at: None,
            last_poll: Instant::now(),
            export_dir,
            import_path: String::new(),
            data_dir_draft: String::new(),
            new_col: (String::new(), ColumnKind::Text),
            applied_theme: None,
            shot: crate::shot::Shot::from_env(),
            settings_tab: None,
            settings_over: None,
            settings_search: String::new(),
            skills_seen: None,
            skills_all: Default::default(),
            skill_add: Default::default(),
            bot_check: Default::default(),
            ctx: cc.egui_ctx.clone(),
            live: None,
            peers: Default::default(),
            live_sent: HashMap::new(),
            live_deleted_sent: 0,
            live_presence: None,
            team_marks: Default::default(),
            live_caret: None,
            admin_open: false,
            team_admin: None,
            invite_card: None,
            lan: None,
            space_dialog: None,
            server: None,
            trail: Default::default(),
            new_project: None,
            launch_settings: None,
            project_settings: Default::default(),
            folder_change: Default::default(),
            security_look: None,
            asks_look: None,
            design_team: Default::default(),
            mockups: Default::default(),
            page_versions: None,
            new_step: String::new(),
            watcher: None,
            agents: Default::default(),
            sync_dialog: None,
            sync_run: None,
            terms: vec![],
            term_active: 0,
            term_open: false,
            term_focus: false,
            mcp_report: Default::default(),
            danger_armed: None,
            danger_typed: String::new(),
            saved_copies: None,
            uninstall_report: Default::default(),
            mcp_report_shown: false,
            program_checked: false,
            ais: Default::default(),
            orch: Default::default(),
            upd: Default::default(),
            craft: Default::default(),
            versions: Default::default(),
            docs_checked: None,
            reviews: HashMap::new(),
            morning_digest: Default::default(),
            ai: ai_fill::AiJobs::default(),
            chat_sent: HashSet::new(),
            teams_sent: None,
            discussion_sent: None,
            debates_sent: Default::default(),
            side_open: false,
            side_tab: 0,
            nav_fold_by_hand: None,
            dashboard_team: None,
            chat_draft: String::new(),
            ai_draft: String::new(),
            thread_draft: String::new(),
            ai_session: None,
            transcripts: HashMap::new(),
            side_w: 0.0,
            dock_h: 0.0,
            windows,
        };
        // Reports of older versions, all projects mixed under each day: each to its project.
        if app.ws.sort_reports_by_project() > 0 {
            app.dirty_since = Some(Instant::now());
        }
        app.warn_newer_data();
        if let Some(e) = crate::data_folder::launch_failure() {
            app.fail(crate::trf!(
                "Le dossier des données n'a pas changé : {e}",
                "The data folder didn't change: {e}"
            ));
        }
        if !app.windows.beside {
            app.restore_terminals(&cc.egui_ctx);
        }
        if std::env::var_os("ORCHESTRA_NO_SESSIONS").is_none() {
            let plug = !app.ws.settings.no_auto_mcp && app.windows.main();
            app.refresh_ais(&cc.egui_ctx, plug);
            app.look_for_rust_analyzer(&cc.egui_ctx);
        }
        if std::env::var_os("ORCHESTRA_NO_SESSIONS").is_none() {
            let ctx = cc.egui_ctx.clone();
            app.watcher = Some(crate::sessions::Watcher::start(move || {
                ctx.request_repaint()
            }));
        }
        // The screen shown last time comes back.
        if let Some(p) = places::at_start(&app.ws) {
            app.show_place(p);
        }
        if let Some(id) = open.filter(|id| app.ws.page(id).is_some_and(|p| !p.trashed)) {
            // « Retour » leads from the page asked for to that screen.
            let last = app.place();
            app.trail.arrive(last);
            app.navigate(id);
        }
        // First use: Orchestra asks which AI to use, then the tutorial starts by itself, once.
        let unattended = std::env::var_os("ORCHESTRA_DEMO").is_some()
            || std::env::var_os("ORCHESTRA_NO_SESSIONS").is_some()
            || app.shot.is_some();
        if !app.ws.settings.tutorial_seen && !unattended {
            app.ws.settings.tutorial_seen = true;
            app.ws.settings.ai_choice_pending = true;
            app.dirty_since = Some(Instant::now());
        }
        if app.ws.settings.ai_choice_pending && !unattended {
            app.first_run = Some(Default::default());
        }
        // Developer aid for screenshots:
        // ORCHESTRA_DEMO=first-run | settings | ai | skills | collab | slash[:text].
        if let Ok(demo) = std::env::var("ORCHESTRA_DEMO") {
            match demo.split(':').next().unwrap_or("") {
                "first-run" => app.first_run = Some(Default::default()),
                "settings" => app.settings_tab = Some(SettingsTab::Preferences),
                "sidebar-settings" => app.settings_tab = Some(SettingsTab::Sidebar),
                "ai" => app.settings_tab = Some(SettingsTab::Ai),
                "sessions" => app.settings_tab = Some(SettingsTab::Sessions),
                "assistants" => app.settings_tab = Some(SettingsTab::Assistants),
                "about" => app.settings_tab = Some(SettingsTab::About),
                "updates" => app.settings_tab = Some(SettingsTab::Updates),
                "craft" => app.settings_tab = Some(SettingsTab::Craft),
                "general" => app.settings_tab = Some(SettingsTab::General),
                "import" => app.settings_tab = Some(SettingsTab::ImportExport),
                "shortcuts" => app.settings_tab = Some(SettingsTab::Shortcuts),
                "skills" => app.settings_tab = Some(SettingsTab::Skills),
                // The confirmation of « Calibrer mes IA », with its estimated cost.
                "calibrate" => {
                    app.settings_tab = Some(SettingsTab::Sessions);
                    app.demo_calibration();
                }
                "collab" => app.settings_tab = Some(SettingsTab::Collab),
                "messaging" => app.settings_tab = Some(SettingsTab::Messaging),
                "projects" => app.view = View::Projects,
                "orchestra" => app.view = View::Orchestra,
                // A made-up session followed on its own screen.
                "follow" => app.demo_follow(),
                "inbox" => app.view = View::Inbox,
                "my-tasks" => app.view = View::Tasks,
                "design-team" => app.view = View::DesignTeam,
                "ask" => app.view = View::Ask,
                "debates" => app.view = View::Debates,
                // « Aperçu » of the page open, else of the first project.
                "browser" => {
                    let id = app
                        .current
                        .clone()
                        .filter(|c| app.ws.page(c).is_some_and(|p| p.project.is_some()))
                        .or_else(|| app.ws.projects().first().map(|p| p.id.clone()));
                    if let Some(id) = id {
                        app.open_browser(id, None);
                    }
                }
                "trash" => app.view = View::Trash,
                "side" => app.side_open = true,
                // The team discussion's panel.
                "discussion" => app.team_talk.open = true,
                // The launch settings of the page open, else of the first project.
                "launch" => {
                    app.launch_settings = app
                        .current
                        .clone()
                        .filter(|c| app.ws.page(c).is_some_and(|p| p.project.is_some()))
                        .or_else(|| {
                            app.ws.pages.iter().find(|p| p.project.is_some()).map(|p| p.id.clone())
                        });
                }
                "fill" | "tasks" => {
                    if let Some(c) = app.current.clone() {
                        let folder = app
                            .ws
                            .page(&c)
                            .and_then(|p| p.project.as_ref())
                            .map(|p| p.folder.clone())
                            .unwrap_or_default();
                        let r = if demo.starts_with("fill") {
                            ai_fill::AiReq::Fill {
                                page_id: c,
                                folder,
                                prefer: None,
                            }
                        } else {
                            ai_fill::AiReq::Tasks {
                                page_id: c,
                                folder,
                                existing: vec![],
                                prefer: None,
                                text: None,
                                images: vec![],
                            }
                        };
                        ai_fill::request(&cc.egui_ctx, r);
                    }
                }
                "proposals" => {
                    if let Some(c) = app.current.clone() {
                        app.ai.proposals.insert(
                            c,
                            vec![
                                ("UI : refaire la page d'accueil".into(), true),
                                ("Écrire les tests de l'API".into(), true),
                                ("Publier la version 1.0".into(), false),
                            ],
                        );
                    }
                }
                // The quick question's thread in the side panel; « thread:none » without a
                // session to resume.
                "thread" => {
                    if let Some(c) = app.current.clone() {
                        let resume = (!demo.ends_with(":none")).then(|| crate::sync::Resume {
                            session: "demo".into(),
                            cwd: "/tmp".into(),
                            cmd: "true".into(),
                        });
                        app.ai.answers.insert(
                            c.clone(),
                            ai_fill::QuickAnswer {
                                question: "Faut-il un mode hors ligne ?".into(),
                                answer: Ok("Oui, pour les **déplacements**. Pour l'essayer :\n\n```sh\ncargo run --release -- --offline\n```"
                                    .into()),
                                by: "Claude Code".into(),
                                steps: 0,
                                resume,
                                tool: None,
                                pictures: vec![],
                                earlier: vec![],
                                chat: String::new(),
                                model: None,
                                no_web: false,
                                reads: vec![],
                            },
                        );
                        // Its tab shows kept conversations: this one is kept, in memory.
                        if let Some(mut a) = app.ai.answers.get(&c).cloned() {
                            a.chat = app.chats().record(&c, &a, crate::model::now_ms());
                            app.ai.answers.insert(c.clone(), a);
                        }
                        side::open_thread(&cc.egui_ctx, &c);
                    }
                }
                "search" => {
                    app.search_open = true;
                    app.search_focus = true;
                    app.search_query = demo
                        .split_once(':')
                        .map(|x| x.1.to_string())
                        .unwrap_or_default();
                }
                "terminal" => {
                    let cmd = std::env::var("ORCHESTRA_DEMO_CMD").ok();
                    term_ui::request(&cc.egui_ctx, "Claude Code · bind", "/tmp", cmd);
                }
                "sync" => {
                    let mut sc = crate::sessions::Scanner::new(crate::sessions::default_roots());
                    sc.scan();
                    app.agents
                        .refresh(&app.ws, std::sync::Arc::new(sc.sessions()));
                    app.view = View::Projects;
                    app.sync_dialog = Some(app.sync_candidates());
                }
                "slash" => {
                    let text = format!("/{}", demo.split_once(':').map(|x| x.1).unwrap_or(""));
                    if let Some(page) = app
                        .current
                        .clone()
                        .and_then(|c| app.ws.page_mut(&c).map(|p| p.id.clone()))
                    {
                        let b = Block::new(BlockKind::Paragraph, text);
                        let id = b.id.clone();
                        if let Some(p) = app.ws.page_mut(&page) {
                            p.blocks.insert(1.min(p.blocks.len()), b);
                        }
                        app.focus = Some((id, None));
                    }
                }
                _ => {}
            }
        }
        if app.windows.main() {
            app.start_servers();
        }
        // A team space: its server.
        app.start_team();
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let z = if app.ws.settings.zoom <= 0.0 {
            original::ZOOM_DEFAULT
        } else {
            original::clamp_zoom(app.ws.settings.zoom)
        };
        cc.egui_ctx.set_zoom_factor(z);
        if !store::workspace_path().exists() {
            app.save_now();
        }
        app.known_mtime = store::modified(&store::workspace_path());
        // The « Screen Recording » permission, lost with an update: said at once.
        app.screen_at_launch();
        // Before the snapshot: the pages aren't edited by this.
        if crate::skills::picker::take_over(&mut app.ws) {
            app.dirty_since.get_or_insert_with(Instant::now);
        }
        app.take_snapshot();
        // What has been in the trash 30 days goes for good (after the snapshot: it is saved).
        app.delete_with(|ws| ws.purge_trash(now_ms()));
        let (images, asked) = (crate::task_images::dir(), app.chats().pictures());
        crate::task_images::sweep(&images, &app.ws, &asked, std::time::SystemTime::now());
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        // Apply the chosen theme before the first frame (not the system's).
        let pref = app.theme_preference();
        cc.egui_ctx.set_theme(pref);
        app.applied_theme = Some(pref);
        app
    }

    /// Deletes for good with `delete`, which gives the pages gone: their versions go too, and
    /// the pictures that no task nor question to the AI has any more.
    fn delete_with(&mut self, delete: impl FnOnce(&mut Workspace) -> Vec<String>) {
        let images = &crate::task_images::in_use(&self.ws) - &self.chats().pictures();
        forget_versions(&delete(&mut self.ws));
        crate::task_images::forget(&crate::task_images::dir(), &images, &self.ws);
    }

    /// What, besides the pages, asks for a save when it changes: the settings, the pages
    /// deleted for good and the trash's rows and steps.
    fn settings_key(&self) -> String {
        serde_json::to_string(&(&self.ws.settings, &self.ws.deleted, &self.ws.trash))
            .unwrap_or_default()
    }

    fn take_snapshot(&mut self) {
        self.snapshot = self
            .ws
            .pages
            .iter()
            .map(|p| (p.id.clone(), page_key(p)))
            .collect();
        self.settings_snapshot = self.settings_key();
    }

    /// Notice edits: pages whose content changed get a new `updated` time, and a save is scheduled.
    fn detect_changes(&mut self) {
        let mut changed = false;
        let t = now_ms();
        let history_dir = crate::history::dir();
        let ids: HashSet<&String> = self.ws.pages.iter().map(|p| &p.id).collect();
        if ids.len() != self.snapshot.len() || self.snapshot.keys().any(|k| !ids.contains(k)) {
            changed = true;
        }
        for p in self.ws.pages.iter_mut() {
            let key = page_key(p);
            match self.snapshot.get(&p.id) {
                Some(old) if *old == key => {}
                Some(old) => {
                    // Stamp the blocks that changed and remember the ones removed, so merges with
                    // other people work block by block.
                    if let Ok(oldp) = serde_json::from_str::<Page>(old) {
                        let before: HashMap<&str, String> = oldp
                            .blocks
                            .iter()
                            .map(|b| (b.id.as_str(), block_key(b)))
                            .collect();
                        for b in p.blocks.iter_mut() {
                            if before.get(b.id.as_str()) != Some(&block_key(b)) {
                                b.updated = t;
                            }
                        }
                        let now: HashSet<&str> = p.blocks.iter().map(|b| b.id.as_str()).collect();
                        let gone: Vec<String> = oldp
                            .blocks
                            .iter()
                            .filter(|b| !now.contains(b.id.as_str()))
                            .map(|b| b.id.clone())
                            .collect();
                        for id in gone {
                            p.deleted_blocks.insert(id, t);
                        }
                        self.history
                            .edited(&history_dir, &oldp, p, Instant::now());
                    }
                    p.updated = t.max(p.updated);
                    changed = true;
                }
                None => changed = true,
            }
        }
        if self.settings_key() != self.settings_snapshot {
            changed = true;
        }
        if changed {
            self.take_snapshot();
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    fn save_now(&mut self) {
        // From the check of the file to the write, like the MCP servers and the live server:
        // an AI's write can't slip in between and be overwritten. Their holds are short.
        let _lock = store::lock_workspace();
        // Written meanwhile by someone else (an AI through MCP, during autonomous work):
        // merge it in first rather than overwrite it.
        let disk_m = store::modified(&store::workspace_path());
        let disk = (disk_m.is_some() && disk_m != self.known_mtime).then(store::load);
        // Unreadable (a copy was kept aside): the welcome pages put in its place aren't the
        // person's and aren't merged; the pages open here replace the file.
        if let Some(disk) = disk.filter(|d| !d.stand_in) {
            // The file is this computer's own (not another person's copy): all of it counts.
            crate::collab::merge_disk(&mut self.ws, &disk);
            // Written meanwhile by a newer Orchestra: say so, and keep saying it.
            if disk.newer_format() && !self.ws.newer_format() {
                self.ws.data_format = disk.data_format;
                self.warn_newer_data();
            }
            self.ws.merge_inbox(&disk.inbox, &self.inbox_removed);
            // The settings another window, on another space, changed meanwhile (windows_ui.rs).
            if store::space_id() == crate::space::LOCAL {
                let ours = &self.ws.settings;
                let now = store::merge_settings(&self.windows.seen, ours, &disk.settings);
                self.take_settings(now);
            }
            self.take_snapshot();
        }
        // The teams changed here go into their document before it is written (teams.rs).
        crate::teams::reconcile(&mut self.ws);
        match store::save(&self.ws) {
            Ok(()) => {
                self.known_mtime = store::modified(&store::workspace_path());
                self.dirty_since = None;
                self.keep_settings();
            }
            Err(e) => self.fail(crate::trf!(
                "Enregistrement impossible : {e}",
                "Couldn't save: {e}"
            )),
        }
    }

    /// Pick up changes written by someone else (the MCP server, a sync).
    fn poll_file(&mut self) {
        self.follow_settings(false);
        if self.last_poll.elapsed() < Duration::from_millis(1200) || self.dirty_since.is_some() {
            return;
        }
        self.last_poll = Instant::now();
        let m = store::modified(&store::workspace_path());
        if m.is_some() && m != self.known_mtime {
            let disk = store::load();
            self.known_mtime = m;
            // Unreadable since (a copy was kept aside): the pages open here stay, rather than
            // welcome pages in their place, and the next save writes them back.
            if disk.stand_in {
                self.fail(crate::trf!(
                    "{} n'a pas pu être relu : une copie a été mise de côté, les pages affichées restent",
                    "{} couldn't be read again: a copy was kept aside, the pages shown stay",
                    store::workspace_path().display()
                ));
                return;
            }
            // Newly written by a newer Orchestra: said once; the sidebar card stays.
            let newer = disk.newer_format() && !self.ws.newer_format();
            if store::space_id() == crate::space::LOCAL {
                self.windows.seen = disk.settings.clone();
                self.take_settings(disk.settings.clone());
            }
            self.ws = disk;
            if newer {
                self.warn_newer_data();
            }
            self.take_snapshot();
            if let Some(c) = &self.current
                && self.ws.page(c).is_none()
            {
                self.current = None;
            }
        }
    }

    /// "system" (default, like Notion), "light" or "dark"; older files only had `dark`.
    fn theme_preference(&self) -> egui::ThemePreference {
        match self.ws.settings.theme.as_str() {
            "light" => egui::ThemePreference::Light,
            "dark" => egui::ThemePreference::Dark,
            _ if self.ws.settings.dark => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        }
    }

    /// Shows a page in place of the screen; « Retour » leads back to it (`remember_place`).
    fn navigate(&mut self, id: String) {
        self.leave_settings();
        self.view = View::Page;
        self.current = Some(id);
    }

    fn set_zoom(&mut self, ctx: &egui::Context, z: f32) {
        let z = original::clamp_zoom(z);
        ctx.set_zoom_factor(z);
        self.ws.settings.zoom = z;
        self.ack(crate::trf!("Zoom {} %", "Zoom {} %", (z * 100.0).round()));
    }

    /// The desktop menu's shortcuts, as the original defines them (MECHANICS.md, "Shortcuts").
    fn shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        use egui::Modifiers as M;
        let cmd = M::COMMAND;
        let cmd_alt = M::COMMAND | M::ALT;
        let mut ev: Vec<&'static str> = vec![];
        ctx.input_mut(|i| {
            let mut k = |m: M, key: Key, name: &'static str| {
                if i.consume_key(m, key) {
                    ev.push(name);
                }
            };
            // Order matters: the longer combinations first.
            k(cmd_alt, Key::L, "copy_named_link");
            k(cmd, Key::L, "copy_link");
            k(cmd, Key::Backslash, "sidebar");
            k(cmd, Key::OpenBracket, "back");
            k(cmd, Key::CloseBracket, "forward");
            k(cmd, Key::Plus, "zoom_in");
            k(cmd, Key::Equals, "zoom_in");
            k(cmd, Key::Minus, "zoom_out");
            k(cmd, Key::Num0, "zoom_reset");
            k(cmd, Key::P, "search");
            k(cmd, Key::K, "search");
            k(cmd, Key::N, "new_page");
            k(cmd, Key::Comma, "settings");
        });
        for e in ev {
            match e {
                "copy_link" | "copy_named_link" => {
                    if let Some(p) = self.current.as_ref().and_then(|c| self.ws.page(c)) {
                        let link = format!("orchestra://page/{}", p.id);
                        let text = if e == "copy_named_link" {
                            format!("[{}]({link})", p.display_title())
                        } else {
                            link
                        };
                        ctx.copy_text(text);
                        self.ack(crate::tr!("Lien copié.", "Link copied."));
                    }
                }
                "sidebar" => self.ws.settings.sidebar_hidden = !self.ws.settings.sidebar_hidden,
                "back" => self.go(true),
                "forward" => self.go(false),
                "zoom_in" => self.set_zoom(ctx, ctx.zoom_factor() + original::ZOOM_STEP),
                "zoom_out" => self.set_zoom(ctx, ctx.zoom_factor() - original::ZOOM_STEP),
                "zoom_reset" => self.set_zoom(ctx, original::ZOOM_DEFAULT),
                "search" => {
                    self.search_open = true;
                    self.search_focus = true;
                }
                "new_page" => actions.push(Action::NewPage(None)),
                // ⌘, as on macOS: the settings, on their first page.
                "settings" if self.settings_tab.is_none() => {
                    self.open_settings(SettingsTab::Preferences)
                }
                _ => {}
            }
        }
    }

    /// ⌘Z, ⇧⌘Z and ⌘Y on the page shown, before its fields see them (blocks/undo.rs).
    fn undo_keys(&mut self, ctx: &egui::Context) {
        use crate::undo::Outcome;
        if self.view != View::Page || self.settings_shown() || self.search_open {
            return;
        }
        let shown = self.undo.shown().filter(|id| self.current.as_deref() == Some(*id));
        let Some(page) = shown.and_then(|id| self.ws.page(id)) else {
            return;
        };
        let id = page.id.clone();
        let Some(back) = blocks::undo::asked(ctx, page) else {
            return;
        };
        // What was just written is dated before it is undone.
        self.detect_changes();
        let Some(page) = self.ws.page_mut(&id) else {
            return;
        };
        match blocks::undo::go(ctx, page, &mut self.undo, back, &mut self.focus) {
            Outcome::Nothing => {}
            Outcome::Blocked => self.ack(crate::tr!(
                "Ce passage a changé depuis, sans toi : il reste tel quel.",
                "This passage was changed since, not by you: it stays as it is."
            )),
            Outcome::Done(_) => self.detect_changes(),
        }
    }

    /// "Rapports des IA" holds a page per day, each with a report per session: they would
    /// soon push the person's own pages out of the sidebar. So its days open one at a time:
    /// unfolding `day` (or opening a report in it) folds the other days.
    fn fold_other_report_days(&mut self, day: &str) {
        for other in other_report_days(&self.ws, day) {
            self.expanded.remove(&other);
        }
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Open(id) => {
                    let path = self.ws.path_of(&id);
                    for anc in &path {
                        self.fold_other_report_days(anc);
                    }
                    // Opening a README or a documentation page also unfolds its « Docs » item.
                    for pair in path.windows(2) {
                        if crate::docs::docs_group(&self.ws, &pair[0]).contains(&pair[1]) {
                            self.expanded.insert(crate::docs::docs_group_key(&pair[0]));
                        }
                    }
                    for anc in path {
                        self.expanded.insert(anc);
                    }
                    self.navigate(id);
                    self.view = View::Page;
                }
                Action::NewPage(parent) => {
                    let id = self.ws.create_page("", parent.clone());
                    if let Some(p) = parent {
                        self.expanded.insert(p);
                    }
                    self.navigate(id.clone());
                    self.view = View::Page;
                    self.focus = Some((format!("title-{id}"), None));
                }
                Action::NewDatabase(parent) => {
                    let id = self
                        .ws
                        .create_page(crate::tr!("Base de données", "Database"), parent);
                    if let Some(p) = self.ws.page_mut(&id) {
                        p.blocks.clear();
                        p.database = Some(Database::new_default());
                        p.icon = "📋".into();
                    }
                    self.navigate(id);
                    self.view = View::Page;
                }
                Action::ToggleExpand(id) => {
                    if !self.expanded.remove(&id) {
                        self.fold_other_report_days(&id);
                        self.expanded.insert(id);
                    }
                }
                Action::Trash(id) => {
                    let parent = self.ws.page(&id).and_then(|p| p.parent.clone());
                    let me = self.my_name();
                    self.ws.trash_page_by(&id, &me);
                    let gone = self
                        .current
                        .as_ref()
                        .map(|c| self.ws.page(c).map(|p| p.trashed).unwrap_or(true))
                        .unwrap_or(false);
                    if gone {
                        self.current = parent
                            .filter(|p| self.ws.page(p).map(|x| !x.trashed).unwrap_or(false))
                            .or_else(|| {
                                self.ws
                                    .pages
                                    .iter()
                                    .find(|p| !p.trashed)
                                    .map(|p| p.id.clone())
                            });
                    }
                    self.ack(crate::tr!(
                        "Page placée dans la corbeille.",
                        "Page moved to the trash."
                    ));
                }
                Action::TrashRow { page, block, row } => {
                    let me = self.my_name();
                    if self.ws.trash_row(&page, block.as_deref(), &row, &me) {
                        self.ack(crate::tr!(
                            "Ligne placée dans la corbeille.",
                            "Row moved to the trash."
                        ));
                    }
                }
                Action::TrashSteps(page, ids) => {
                    let me = self.my_name();
                    let n = ids
                        .iter()
                        .filter(|id| self.ws.trash_step(&page, id, &me))
                        .count();
                    if n > 0 {
                        self.ack(crate::trf!(
                            "{n} étape(s) placée(s) dans la corbeille.",
                            "{n} step(s) moved to the trash."
                        ));
                    }
                }
                Action::PutBackSteps(page, gone) => {
                    self.ws.put_back_steps(&page, &gone);
                }
                Action::RestoreTrashed(what) => match self.ws.restore(&what) {
                    Ok(()) => {
                        // It may be a skill: the screen Skills reads them again.
                        self.skills_seen = None;
                        self.ack(crate::tr!("Restauré.", "Restored."));
                    }
                    Err(e) => self.fail(e),
                },
                Action::DeleteTrashed(what) => self.delete_with(|ws| ws.delete_for_good(&what)),
                Action::EmptyTrash => self.delete_with(Workspace::empty_trash),
                Action::Duplicate(id) => {
                    if let Some(n) = self.ws.duplicate(&id) {
                        self.navigate(n);
                    }
                }
                Action::Export(id) => {
                    if let Some(p) = self.ws.page(&id) {
                        let dir = std::path::PathBuf::from(&self.export_dir);
                        let file = dir.join(format!("{}.md", store::safe_name(&p.display_title())));
                        let md = store::page_to_markdown(&self.ws, p);
                        self.notice(notices::Notice::from_result(
                            match std::fs::create_dir_all(&dir)
                                .and_then(|_| std::fs::write(&file, md))
                            {
                                Ok(()) => {
                                    Ok(crate::trf!("Exporté : {}", "Exported: {}", file.display()))
                                }
                                Err(e) => Err(crate::trf!(
                                    "Export impossible : {e}",
                                    "Export failed: {e}"
                                )),
                            },
                        ));
                    }
                }
                Action::DebateIdea(page, row) => {
                    let idea = crate::debate::start::Idea { page, row };
                    let made = crate::debate::start::from_idea(&mut self.ws, &idea);
                    self.show_started(made);
                }
                Action::DebateTask(page, p) => {
                    let made = ai_sort::debate_task(&mut self.ws, &page, &p);
                    if made.is_err() && p.group.is_none() {
                        // Nothing the person wrote is lost.
                        self.ai.splits.entry(page).or_default().push(*p);
                    }
                    self.show_started(made);
                }
                Action::OpenDebate(id) => self.show_debate(id),
                Action::ShowMockups(project, step) => self.show_mockups(&project, &step),
                Action::OpenRow { page, block, row } => {
                    let found = self
                        .ws
                        .page(&page)
                        .and_then(|p| match block.as_deref() {
                            Some(id) => p
                                .blocks
                                .iter()
                                .find(|b| b.id == id)
                                .and_then(|b| b.database.as_ref()),
                            None => p.database.as_ref(),
                        })
                        .and_then(|db| {
                            db.rows
                                .iter()
                                .find(|r| r.id == row)
                                .map(|r| (r.page.clone(), db.row_title(r)))
                        });
                    let Some((existing, title)) = found else {
                        continue;
                    };
                    let existing = existing
                        .filter(|pid| self.ws.page(pid).map(|p| !p.trashed).unwrap_or(false));
                    let target = match existing {
                        Some(pid) => pid,
                        None => {
                            let pid = self.ws.create_page(&title, Some(page.clone()));
                            if let Some(r) = self
                                .ws
                                .page_mut(&page)
                                .and_then(|p| match block.as_deref() {
                                    Some(id) => p
                                        .blocks
                                        .iter_mut()
                                        .find(|b| b.id == id)
                                        .and_then(|b| b.database.as_mut()),
                                    None => p.database.as_mut(),
                                })
                                .and_then(|d| d.rows.iter_mut().find(|r| r.id == row))
                            {
                                r.page = Some(pid.clone());
                            }
                            pid
                        }
                    };
                    self.navigate(target);
                    self.view = View::Page;
                }
                Action::LaunchAuto(_)
                | Action::LaunchAll(_)
                | Action::LaunchPlan(_)
                | Action::LaunchStep(..)
                | Action::TrashSelected(..)
                | Action::SplitStep(..)
                | Action::PrepareTask(..) => {}
                Action::QueueTasks(id, tasks, left) => self.queue_tasks(&id, &tasks, left),
                Action::QueueChosen(tasks) => self.queue_chosen(&tasks),
                Action::Queue(id, act) => self.queue_act(&id, &act),
                Action::ShowOrchestra => {
                    self.leave_settings();
                    self.view = View::Orchestra;
                }
                Action::ShowProjects => {
                    self.leave_settings();
                    self.view = View::Projects;
                }
                Action::ShowInbox => {
                    self.leave_settings();
                    self.view = View::Inbox;
                }
                Action::WatchRun(run) => {
                    self.leave_settings();
                    self.watch_run(run);
                }
                Action::Preview(id, session) => {
                    self.leave_settings();
                    self.open_browser(id, session);
                }
                Action::ShowSkills => self.show_skills(),
                Action::ShowSkill(project, name) => self.show_skill(&project, &name),
                Action::ShowAiSettings => self.open_settings(SettingsTab::Ai),
                Action::PageVersions(id) => self.page_versions = Some(page_versions::Open::of(&self.ws, &id)),
                Action::ManageMembers => {
                    self.admin_open = true;
                    self.send_admin(crate::team::AdminOp::List);
                }
                Action::OpenDiscussion => {
                    self.side_open = true;
                    self.side_tab = 0;
                }
                Action::PickFolder(id) => {
                    let ctx = self.ctx.clone();
                    self.pick_project_folder(&ctx, &id);
                }
                Action::SetFolder(id, folder) => self.set_project_folder(&id, folder),
                Action::LocalCopy(id) => {
                    if let Some(n) = self.ws.local_copy(&id) {
                        self.info(crate::tr!("Copie locale créée : elle reste privée et ne suit plus le projet partagé.", "Local copy created: it stays private and no longer follows the shared project."));
                        self.navigate(n);
                    }
                }
                Action::RevertDoc(id) => match crate::docs::revert_to_file(&mut self.ws, &id) {
                    Ok(()) => self.ack(crate::tr!(
                        "Page remise à l'identique du fichier.",
                        "Page reset to match the file."
                    )),
                    Err(e) => self.fail(crate::trf!(
                        "Impossible de relire le fichier : {e}",
                        "Couldn't read the file again: {e}"
                    )),
                },
                Action::NewProject(new) => {
                    let id = new.create_in(&mut self.ws);
                    crate::docs::sync_project(&mut self.ws, &id);
                    if new.for_question {
                        self.ask_about(&id);
                    }
                    self.navigate(id);
                    self.view = View::Page;
                }
                Action::InsertSubpage { page, at } => {
                    let p = Page::new("", Some(page.clone()));
                    let id = p.id.clone();
                    self.ws.pages.push(p);
                    if let Some(par) = self.ws.page_mut(&page)
                        && let Some(b) = par.blocks.get_mut(at)
                    {
                        b.kind = BlockKind::PageLink;
                        b.text.clear();
                        b.extra = id.clone();
                    }
                    self.expanded.insert(page);
                    self.navigate(id.clone());
                    self.focus = Some((format!("title-{id}"), None));
                }
            }
        }
    }

    // ---------------------------------------------------------------- sidebar

    // ---------------------------------------------------------------- page

    fn page_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let cur = match self.current.clone() {
            Some(c) if self.ws.page(&c).is_some() => c,
            _ => {
                self.current = None;
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.label(
                        RichText::new(crate::tr!("Aucune page ouverte", "No page open"))
                            .size(20.0)
                            .weak(),
                    );
                    if ui
                        .button(crate::tr!("Créer une page", "Create a page"))
                        .clicked()
                    {
                        actions.push(Action::NewPage(None));
                    }
                });
                return;
            }
        };
        let path = self.ws.path_of(&cur);
        let titles: HashMap<String, String> = self
            .ws
            .pages
            .iter()
            .map(|p| (p.id.clone(), title_with_icon(p)))
            .collect();
        let trashed_pages: HashSet<String> = self
            .ws
            .pages
            .iter()
            .filter(|p| p.trashed)
            .map(|p| p.id.clone())
            .collect();
        let move_choices = self.move_choices(&cur);
        let who = self.comment_author(ui.ctx(), &cur);
        // The comments are in a panel on the right, when it has room: drawn first, to take
        // the whole height.
        let panel_room = comments_ui::panel::fits(ui.available_width());
        self.page_panel(ui, &cur, &who, panel_room);
        self.page_top_bar(ui, &cur, &path, &move_choices, actions);
        self.page_members_notice(ui, &cur);
        // An old version chosen in the history takes the page's place.
        if panel_room && self.version_view(ui, &cur) {
            return;
        }

        let full = self.ws.page(&cur).map(|p| p.full_width).unwrap_or(false);
        // A project's cards are in tabs under its head, not in live blocks of its text.
        let project_page = self.ws.page(&cur).is_some_and(|p| p.project.is_some());
        let locked = self.page_locked(&cur);
        if let Some(page) = self.ws.page(&cur).filter(|_| !locked) {
            self.undo.begin(page);
        }
        // A README mirrored in the Wiki says so in its own strip.
        let readme = wiki::repo_readme(&self.ws, &cur);
        let tree = if project_page {
            projects::page_tree(&self.ws, &cur)
        } else {
            vec![]
        };
        // A documentation folder shows what's inside it.
        let dir_tree = self
            .ws
            .page(&cur)
            .and_then(|p| p.source.as_ref())
            .filter(|s| s.is_dir)
            .map(|s| (s.rel.clone(), projects::page_tree(&self.ws, &cur)));
        // The space's teams, offered for a task of the project.
        let teams = if project_page { self.ws.teams.clone() } else { vec![] };
        let own_ais = self.own_ais_here();
        // Where the debates on its tasks stand.
        let debates = projects::group_debates(&self.ws, &cur);
        // The AIs' questions about this project, and the answers given (inbox).
        let questions: Vec<crate::model::InboxMsg> = if project_page {
            let mine: Vec<crate::model::InboxMsg> = self
                .ws
                .inbox
                .iter()
                .filter(|m| m.project == cur)
                .cloned()
                .collect();
            orch_ui::orch_questions(&mine, crate::model::now_ms(), u64::MAX)
                .into_iter()
                .map(|i| mine[i].clone())
                .collect()
        } else {
            vec![]
        };
        // A Wiki page says where it comes from, over its title.
        let wiki_origin = self.wiki_shown().then(|| wiki::origin(&self.ws, &cur));
        let mut answered: Option<(String, String)> = None;
        let mut readme_act = None;
        // The « … » button of a project's head.
        let mut project_more = None;
        // The room its « Demander à l'IA » tab leaves to the conversations.
        let mut ask_room = None;
        let focus = self.focus.take();
        // That tab hides the page's text: on the way to a passage of it, another one opens.
        if project_page
            && let Some((id, _)) = &focus
            && self.ws.page(&cur).is_some_and(|p| p.blocks.iter().any(|b| b.id == *id))
        {
            projects::leave_ask(ui.ctx(), &cur);
        }
        let mut new_focus: Option<(String, Option<usize>)> = None;
        let mut focus_used = false;
        let whole = ui.available_width();
        let scrolled = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("page", &cur))
            .show(ui, |ui| {
                // A project's right margin holds the scroll bar, instead of adding to it.
                let avail = if project_page { whole } else { ui.available_width() };
                // The numbers of the commented passages stand right of the column: a narrow
                // window keeps room for them.
                let numbered = self.ws.page(&cur).is_some_and(|p| {
                    !p.threads().is_empty() || comments_ui::wants_margin(ui.ctx(), p, &who)
                });
                let avail = if numbered {
                    avail - comments_ui::NUMBER_ROOM
                } else {
                    avail
                };
                let PageColumn { margin, gutter, width } =
                    PageColumn::of(avail, full, project_page);
                let comments = if panel_room {
                    comments_ui::Shown::Panel
                } else {
                    comments_ui::Shown::Numbered
                };
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let t = tone(ui.visuals().dark_mode);
                        // The sessions on this project's steps (read before the page is
                        // borrowed to be edited).
                        let step_sessions = self
                            .ws
                            .page(&cur)
                            .and_then(|p| p.project.as_ref())
                            .map(|pr| self.orch.step_sessions(&cur, &pr.steps, &self.ws.runs))
                            .unwrap_or_default();
                        let queue = self.queue_line(&cur);
                        let planned = self.team_picks(&cur, None);
                        // Its skills, only for the details of a task.
                        let skills = projects::task_open(ui.ctx(), &cur)
                            .then(|| self.task_shelf(ui.ctx(), &cur))
                            .flatten();
                        // And all its sessions at work, for its overview.
                        let run_sessions = self
                            .ws
                            .page(&cur)
                            .and_then(|p| p.project.as_ref())
                            .map(|pr| self.orch.live_sessions(&cur, &pr.steps, &self.ws.runs))
                            .unwrap_or_default();
                        let step_runs = projects::step_runs(&self.ws.runs, &cur);
                        // The session this page is the report of, if it is one.
                        let report_of = self
                            .ws
                            .runs
                            .iter()
                            .find(|r| r.report.as_deref() == Some(cur.as_str()))
                            .map(|r| r.id.clone());
                        let small_tasks = self.ws.settings.small_tasks_choice();
                        let page = self.ws.page_mut(&cur).unwrap();
                        let header_key = egui::Id::unique(("page-header", &page.id));
                        let header_hovered = ui
                            .data(|d| d.get_temp::<egui::Rect>(header_key))
                            .map(|r| ui.rect_contains_pointer(r))
                            .unwrap_or(false);
                        let header_top = ui.cursor().top();
                        let mut head = header_sizes(page.project.is_some());
                        // In a small window, a project's name is smaller rather than cut.
                        if page.project.is_some() && width < PROJECT_TITLE_FROM {
                            head.icon = 20.0;
                            head.title = 22.0;
                        }
                        // A short gap from the page bar to the icon (the glyph already has room above it).
                        ui.add_space(if page.icon.is_empty() { head.top_bare } else { head.top_icon });
                        // Where a project's page is: « Projets › nom », « Projets » going back
                        // to the choice of the project.
                        if page.project.is_some() {
                            ui.horizontal(|ui| {
                                ui.add_space(gutter);
                                if projects::crumbs(ui, &page.display_title()) {
                                    actions.push(Action::ShowProjects);
                                }
                            });
                            ui.add_space(6.0);
                        }
                        if let Some(o) = &wiki_origin {
                            ui.horizontal(|ui| {
                                ui.add_space(gutter);
                                wiki::banner(ui, o);
                            });
                            ui.add_space(10.0);
                        }
                        // Icon, or "Ajouter une icône" shown on hover. A project's stands
                        // beside its title: the page starts with the work, not with its name.
                        let beside = page.project.is_some() && !page.icon.is_empty();
                        let add_icon = if header_hovered { t.tertiary } else { Color32::TRANSPARENT };
                        if !beside {
                            ui.horizontal(|ui| {
                                ui.add_space(gutter);
                                page_icon_button(ui, page, head.icon, add_icon, locked);
                            });
                            if !page.icon.is_empty() {
                                ui.add_space(head.below_icon);
                            }
                        }
                        // Title, in bold.
                        let title_key = blocks::undo::title_key(&page.id);
                        let title_id = blocks::undo::title_id(&page.id);
                        let tr = ui
                            .horizontal(|ui| {
                                ui.add_space(gutter);
                                if beside {
                                    page_icon_button(ui, page, head.icon, add_icon, locked);
                                }
                                ui.add(
                                    egui::TextEdit::singleline(&mut page.title)
                                        .id(title_id)
                                        .interactive(!locked)
                                        .font(faces::Faces::OURS.title(head.title))
                                        .text_color(t.text)
                                        .hint_text(
                                            RichText::new(crate::tr!("Sans titre", "Untitled"))
                                                .color(t.border),
                                        )
                                        .frame(egui::Frame::NONE)
                                        .desired_width(f32::INFINITY),
                                )
                            })
                            .inner;
                        let header = egui::Rect::from_min_max(
                            egui::pos2(ui.min_rect().left(), header_top),
                            egui::pos2(ui.min_rect().right(), tr.rect.bottom()),
                        );
                        ui.data_mut(|d| d.insert_temp(header_key, header));
                        if focus.as_ref().map(|f| f.0 == title_key).unwrap_or(false) {
                            tr.request_focus();
                            tr.scroll_to_me(None);
                            focus_used = true;
                        }
                        if tr.lost_focus()
                            && ui.input(|i| i.key_pressed(Key::Enter))
                            && let Some(b) = page.blocks.first()
                        {
                            new_focus = Some((b.id.clone(), Some(0)));
                        }
                        ui.add_space(head.below_title);
                        let page_id = page.id.clone();
                        let page_title = page.display_title();
                        // A project page keeps live blocks in its text, put there by itself
                        // (`Page::seed_live_blocks`): the tabs show their cards here, the
                        // page read as Markdown and the other versions of Orchestra use them.
                        if !locked {
                            page.seed_live_blocks();
                            // And its versions, when its folder is a Git repository (read
                            // in the background, with the Versions card's own reading).
                            if page.wants_versions_block()
                                && let Some(pr) = page.project.as_ref()
                            {
                                let folder = pr.folder.trim().to_string();
                                if self.versions.is_repo(&folder, ui.ctx()) == Some(true) {
                                    page.seed_versions_block();
                                }
                            }
                            // And its members, in a team space.
                            page.seed_members_block();
                        }
                        // The project is taken out of the page while its cards, above the
                        // text, are drawn. Put back once the text is drawn.
                        let mut project = page.project.take();
                        let mut cards_actions: Vec<Action> = vec![];
                        let mut cx = project.as_mut().map(|pr| {
                            let live = self
                                .agents
                                .by_project
                                .get(&page_id)
                                .map(Vec::as_slice)
                                .unwrap_or(&[]);
                            let reviewing = self.reviews.contains_key(&page_id);
                            let running = self.orch.runs.iter().any(|r| r.project == page_id);
                            let can_launch = self.ais.plugged().contains(&crate::setup::Ai::ClaudeCode);
                            let team = if pr.members.is_empty() {
                                Default::default()
                            } else {
                                let connected = self
                                    .live
                                    .as_ref()
                                    .is_some_and(|l| l.status().connected);
                                members_ui::team_cx(ui.ctx(), connected)
                            };
                            projects::Cx {
                                team,
                                teams: teams.clone(),
                                planned,
                                skills,
                                own_ais: own_ais.clone(),
                                page_id: &page_id,
                                pr,
                                new_step: &mut self.new_step,
                                t: &t,
                                live,
                                pages: &tree,
                                actions: &mut cards_actions,
                                msg: None,
                                reviewing,
                                running,
                                step_sessions,
                                queue,
                                run_sessions,
                                step_runs,
                                can_launch,
                                vers: &mut self.versions,
                                small_tasks,
                                title: page_title.clone(),
                                ai: &mut self.ai,
                                questions: &questions,
                                debates: &debates,
                                answered: &mut answered,
                                menu_button: None,
                                ask_room: None,
                            }
                        });
                        if let Some(cx) = cx.as_mut() {
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: gutter as i8,
                                    right: 0,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    let _p = Section::start("panneau projet");
                                    if let Some(m) = projects::project_panel(ui, cx) {
                                        self.said.push(m);
                                    }
                                });
                            ask_room = cx.ask_room;
                            if ask_room.is_none() {
                                ui.add_space(16.0);
                            }
                        }
                        // The conversations fill the page down to its bottom.
                        if ask_room.is_some() {
                            if let Some(cx) = cx {
                                actions.append(cx.actions);
                                project_more = cx.menu_button;
                            }
                            page.project = project;
                            return;
                        }
                        if let Some(src) = page.source.clone() {
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: gutter as i8,
                                    right: 0,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    let edited = crate::docs::content_hash(page) != src.page_hash;
                                    if readme {
                                        readme_act = wiki::readme_banner(ui, &src, edited);
                                    } else {
                                        projects::source_banner(ui, &page_id, &src, edited, actions)
                                    }
                                });
                            ui.add_space(10.0);
                        }
                        if let Some((rel, rows)) = &dir_tree {
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: gutter as i8,
                                    right: 0,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| projects::folder_view(ui, rel, rows, &t, actions));
                            ui.add_space(10.0);
                        }
                        let ideas = !locked && crate::debate::start::is_ideas(&page.title);
                        if let Some(db) = page.database.as_mut() {
                            // Indent to the text column with a margin frame (keeps a finite width
                            // for the horizontal scroll area inside).
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: gutter as i8,
                                    right: 0,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    database_view(ui, &page_id, None, db, &mut self.new_col, ideas, actions)
                                });
                            ui.add_space(16.0);
                        }
                        // The panel keeps the resolved threads in sight.
                        if comments != comments_ui::Shown::Panel {
                            comments_ui::resolved_link(ui, page, gutter, &t);
                        }
                        // Lecture seule: the text is shown as usual but can't be changed.
                        let (nf, used) = ui
                            .scope(|ui| {
                                if locked {
                                    // Opacity first, then disable: `disable` fades by that amount,
                                    // and the text must keep its normal look.
                                    ui.visuals_mut().disabled_alpha = 1.0;
                                    ui.disable();
                                }
                                let _p = Section::start("texte de la page");
                                blocks_view(
                                    ui,
                                    page,
                                    &titles,
                                    &trashed_pages,
                                    focus.as_ref(),
                                    &mut self.new_col,
                                    actions,
                                    // The tabs show the cards: not in the text too.
                                    if cx.is_some() { &LiveKind::ALL } else { &[] },
                                    gutter,
                                )
                            })
                            .inner;
                        if let Some(cx) = cx {
                            actions.append(cx.actions);
                            project_more = cx.menu_button;
                        }
                        page.project = project;
                        focus_used |= used;
                        if nf.is_some() {
                            new_focus = nf;
                        }
                        if let Some(run) = &report_of {
                            ui.horizontal(|ui| {
                                ui.add_space(gutter);
                                ui.vertical(|ui| {
                                    previews_ui::strip(ui, run, crate::previews::KEEP)
                                });
                            });
                        }
                        // Click below the last block to keep writing.
                        let h = ui.available_height().max(160.0);
                        let rest = ui.allocate_response(egui::vec2(width, h), egui::Sense::click());
                        if rest.clicked() && !locked {
                            let last_empty = page
                                .blocks
                                .last()
                                .map(|b| b.kind == BlockKind::Paragraph && b.text.is_empty())
                                .unwrap_or(false);
                            if !last_empty {
                                page.blocks.push(Block::new(BlockKind::Paragraph, ""));
                            }
                            new_focus = page.blocks.last().map(|b| (b.id.clone(), None));
                        }
                        // Outside « Lecture seule »: a locked page is still commented.
                        let column = ui.max_rect().x_range();
                        comments_ui::show(ui, page, &who, column, gutter, comments, &t);
                    });
                });
            });
        if let Some(room) = ask_room {
            // Under the page's bar, however far the page is scrolled in a low window.
            let seen = ui.clip_rect().intersect(scrolled.inner_rect);
            ui.scope(|ui| {
                ui.set_clip_rect(seen);
                self.ask_tab(ui, room, &cur, actions);
            });
        }
        if let Some(more) = project_more {
            self.project_menu(&more, &cur, actions);
        }
        if let Some((id, text)) = answered {
            self.save_answer_to(&id, text);
        }
        if let Some(act) = readme_act {
            self.readme_asked(&cur, act, actions);
        }
        if new_focus.is_some() {
            self.focus = new_focus;
        } else if !focus_used {
            // The target wasn't drawn yet (a new page appears next frame): keep asking.
            self.focus = focus;
        }
    }

    /// The pages that page `id` can be moved under (id, title): not itself, nor one of its own.
    fn move_choices(&self, id: &str) -> Vec<(String, String)> {
        page_menu::move_choices(&self.ws, id)
    }

    /// The recurring lessons of `project` (`Workspace::recurring_lessons`), read again only
    /// when its « Leçons » page (`page`) or its repeat counts change: comparing every lesson
    /// with every other is too much for each frame.
    fn recurring_lessons(
        &self,
        ctx: &egui::Context,
        project: &str,
        page: Option<&str>,
    ) -> Vec<crate::model::RecurringLesson> {
        let Some(page) = page.and_then(|id| self.ws.page(id)) else {
            return vec![];
        };
        let repeats: u64 = self
            .ws
            .page(project)
            .and_then(|p| p.project.as_ref())
            .map(|p| p.lesson_repeats.values().map(|&n| n as u64).sum())
            .unwrap_or(0);
        // The page's size too: an edit of a block may leave the page's date alone.
        let size: usize = page.blocks.iter().map(|b| b.text.len() + 1).sum();
        let stamp = (page.id.clone(), page.updated, size, repeats);
        let key = egui::Id::unique(("recurring_lessons", project));
        type Kept = ((String, u64, usize, u64), Vec<crate::model::RecurringLesson>);
        if let Some((s, r)) = ctx.data(|d| d.get_temp::<Kept>(key))
            && s == stamp
        {
            return r;
        }
        let r = self.ws.recurring_lessons(project);
        ctx.data_mut(|d| d.insert_temp::<Kept>(key, (stamp, r.clone())));
        r
    }

    /// Who this person is for the comments of page `id`, as for the discussion.
    fn comment_author(&self, ctx: &egui::Context, id: &str) -> comments_ui::Who {
        let name = self.my_name();
        let members = self
            .ws
            .project_of(id)
            .and_then(|p| p.project.as_ref())
            .map(|pr| pr.members.clone())
            .unwrap_or_default();
        // Only a team space knows its members by id.
        if !self.ws.whole_shared {
            return comments_ui::Who {
                name,
                id: String::new(),
                members,
                can_write: true,
            };
        }
        let my_id = members_ui::team_cx(ctx, false).me;
        let name = members
            .iter()
            .find(|m| !my_id.is_empty() && m.id == my_id)
            .map_or(name, |m| m.name.clone());
        comments_ui::Who {
            name,
            id: my_id,
            members,
            can_write: crate::team::Role::from_key(&crate::space::current().role)
                != Some(crate::team::Role::Reader),
        }
    }

}

/// Forget the versions kept of pages deleted for good.
fn forget_versions(pages: &[String]) {
    if pages.is_empty() {
        return;
    }
    let dir = crate::history::dir();
    for page in pages {
        crate::history::forget(&dir, page);
    }
}

/// The pages next to `day` in "Rapports des IA", when `day` is one of its folders (one per
/// project) or a day page in one of them (or straight in it, from older versions).
fn other_report_days(ws: &Workspace, day: &str) -> Vec<String> {
    let root = ws.settings.orch.reports_page.as_str();
    let parent = ws.page(day).and_then(|p| p.parent.clone());
    let Some(parent) = parent else { return vec![] };
    let in_reports = parent == root
        || ws.page(&parent).and_then(|p| p.parent.as_deref()) == Some(root);
    if root.is_empty() || !in_reports {
        return vec![];
    }
    ws.children(Some(&parent))
        .iter()
        .map(|p| p.id.clone())
        .filter(|id| id != day)
        .collect()
}

/// A block's content without its time.
fn block_key(b: &Block) -> String {
    let mut c = b.clone();
    c.updated = 0;
    // Its document follows the text (crdt.rs): never an edit of its own.
    c.crdt = None;
    serde_json::to_string(&c).unwrap_or_default()
}

/// A page's content without its `updated` time, to notice edits.
fn page_key(p: &Page) -> String {
    let mut c = p.clone();
    c.updated = 0;
    for b in c.blocks.iter_mut() {
        b.crdt = None;
    }
    c.order_crdt = None;
    // The space's members, attached by each computer: never an edit.
    if let Some(x) = c.project.as_mut() {
        x.members.clear();
    }
    serde_json::to_string(&c).unwrap_or_default()
}

impl eframe::App for NotesApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let _prof = Profile::frame(&ctx, _frame.info().cpu_usage);
        if self.view == View::Inbox {
            let entered = self.inbox_entered_at.get_or_insert_with(Instant::now);
            let remaining = INBOX_BADGE_DELAY.saturating_sub(entered.elapsed());
            if !remaining.is_zero() {
                ctx.request_repaint_after(remaining);
            }
        } else if let Some(entered) = self.inbox_entered_at.take() {
            // Its badges were hidden as seen: on leaving, those messages are read for good,
            // or the badge would come back elsewhere. Not while still in the inbox, where
            // the « Non lus » filter would empty under the person's eyes.
            if inbox_seen(entered.elapsed()) && self.ws.mark_inbox_seen() > 0 {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        let pref = self.theme_preference();
        if self.applied_theme != Some(pref) {
            ctx.set_theme(pref);
            self.applied_theme = Some(pref);
        }
        self.main_tick();
        self.poll_file();
        self.messaging_tick();
        if let Some(w) = &self.watcher {
            self.agents.refresh(&self.ws, w.sessions());
        }
        if let Some(shot) = self.shot.as_mut() {
            shot.tick(&ctx);
        }
        let mut actions = vec![];
        self.take_term_request(&ctx);
        self.take_conversation_request(&ctx);
        self.review_tick(&ctx);
        self.ai_tick(&ctx);
        self.debate_tick(&ctx);
        self.ais_tick();
        self.orch_tick(&ctx, true);
        self.install_tick(&ctx);
        self.suggestions_tick();
        self.skill_search_tick(&ctx);
        self.monthly_tick(&ctx);
        self.skill_auto_tick(&ctx);
        self.craft_collect(&ctx);
        self.design_ask_tick(&ctx);
        self.sign_in_tick(&ctx);
        self.account_tick(&ctx);
        self.update_tick(&ctx);
        self.versions.tick(&ctx);
        if let Some(m) = self.versions.status.take() {
            self.notice(m);
        }
        // Every 10 s, bring the projects' documentation pages in line with their files.
        if self
            .docs_checked
            .is_none_or(|t| t.elapsed().as_secs() >= 10)
        {
            self.docs_checked = Some(Instant::now());
            let ids: Vec<String> = self.ws.projects().iter().map(|p| p.id.clone()).collect();
            let mut changed = false;
            for id in ids {
                changed |=
                    crate::docs::sync_project(&mut self.ws, &id) != crate::docs::Stats::default();
            }
            if changed {
                self.detect_changes();
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(10));
        }
        if !self.mcp_report_shown {
            let done = self.mcp_report.lock_or_recover().as_ref().map(|r| {
                (
                    crate::setup::summary(r),
                    r.iter()
                        .any(|(_, o)| matches!(o, crate::setup::Outcome::Failed(_))),
                )
            });
            if let Some((msg, failed)) = done {
                self.mcp_report_shown = true;
                match msg {
                    Some(m) if failed => self.fail(m),
                    Some(m) => self.info(m),
                    None => {}
                }
            }
        }
        self.tell_rust_analyzer();
        // Once, after the first check (which follows the start-up plugging, if any): the AIs
        // whose entry still starts another Orchestra program would read and write the pages
        // with another version.
        if !self.program_checked {
            let states = self.ais.states.lock_or_recover().clone();
            if let Some(s) = states {
                self.program_checked = true;
                if let Some(m) = crate::setup::elsewhere_summary(&s) {
                    self.fail(m);
                }
            }
        }
        self.shortcuts(&ctx, &mut actions);
        self.undo_keys(&ctx);
        let unplugged = self.uninstall_report.lock_or_recover().take();
        if let Some(lines) = unplugged {
            self.info(crate::trf!(
                "{}\nVous pouvez maintenant quitter Orchestra et le supprimer.",
                "{}\nYou can now quit Orchestra and remove it.",
                lines.join("\n")
            ));
        }
        // Ctrl+` shows / hides the terminals, as in VS Code.
        if !self.terms.is_empty()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Backtick))
        {
            self.term_open = !self.term_open;
            self.term_focus = self.term_open;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let page_fill = page_fill(dark);
        // The bar of spaces before all: down the window's left edge, with the window
        // buttons at its top.
        {
            let _p = Section::start("barre des espaces");
            self.space_rail(ui);
        }
        if !self.ws.settings.sidebar_hidden {
            let _p = Section::start("colonne de navigation");
            self.nav_column(ui, &mut actions);
        }
        // A test version says so above everything on the page's side.
        if let Some(m) = crate::test_copy::current() {
            egui::Panel::top("test-copy")
                .exact_size(chrome::TEST_BANNER_HEIGHT)
                .frame(egui::Frame::new().fill(page_fill))
                .show(ui, |ui| chrome::test_banner(ui, &m));
        }
        self.settings_give_way(&ctx);
        // « Retour » and « Suivant » over the screen, on its own ground: only the pages follow
        // the theme, and in the Wiki the arrows are over its tree, always dark.
        let themed = self.view == View::Page && !self.settings_shown() && !self.wiki_shown();
        egui::Panel::top("top-strip")
            .exact_size(original::TOP_STRIP_HEIGHT)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(if themed {
                page_fill
            } else {
                style::palette::BG
            }))
            .show(ui, |ui| {
                if !themed {
                    style::skin(ui);
                }
                self.top_strip(ui)
            });
        self.side_w = 0.0;
        self.dock_h = 0.0;
        self.terminal_dock(ui, page_fill);
        self.side_panel(ui, page_fill);
        self.team_talk_panel(ui, &mut actions);
        self.project_settings_panel(ui);
        let _p = Section::start("page entière");
        // What the navigation column, the terminal and the side panel leave to the page.
        let page_room = ui.available_rect_before_wrap();
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(page_fill))
            .show(ui, |ui| match self.view {
                // The settings, in place of any other screen.
                _ if self.settings_shown() => self.settings_screen(ui, &mut actions),
                // The Wiki: its tree beside the page.
                View::Page if self.wiki_shown() => self.wiki_screen(ui, &mut actions),
                View::Page => self.page_view(ui, &mut actions),
                // The home paints its background under its own ScrollArea, as the trash and
                // « Mes tâches » do.
                View::Home => self.morning_screen(ui, &mut actions),
                View::Trash => self.trash_screen(ui, &mut actions),
                View::Projects => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.projects_view(ui, &mut actions));
                }
                View::Tasks => self.my_tasks_screen(ui, &mut actions),
                // A session followed fills the screen, its parts scroll on their own.
                View::Orchestra if self.follows_session() => {
                    self.session_follow(ui, &mut actions)
                }
                View::Orchestra => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .id_salt("orchestra")
                        .show(ui, |ui| self.orchestra_view(ui, &mut actions));
                }
                View::Ask => self.ask_screen(ui, &mut actions),
                View::Debates => self.debates_screen(ui, &mut actions),
                View::Skills => self.skills_screen(ui),
                View::DesignTeam => self.design_team_screen(ui),
                View::Mockups => self.mockups_screen(ui, &mut actions),
                View::Browser => self.browser_screen(ui, &mut actions),
                // The inbox's list and message scroll on their own.
                View::Inbox => self.inbox_screen(ui, &mut actions),
            });
        let fab = self.ai_bubble(&ctx, page_room);
        for m in std::mem::take(&mut self.said) {
            self.notice(m);
        }
        self.toasts_ui(&ctx, fab);
        self.first_run_ui(&ctx);
        self.tutorial_ui(&ctx);
        self.search_window(&ctx, &mut actions);
        self.settings_upkeep(&ctx);
        self.launch_settings_window(&ctx);
        self.page_versions_window(&ctx);
        self.team_admin_window(&ctx);
        self.space_dialog_window(&ctx);
        self.folder_change_window(&ctx);
        self.invite_card_window(&ctx);
        self.lan_tick();
        let had_actions = !actions.is_empty();
        // Starting a session needs the context (its terminal, its repaints): done here.
        // (project, step, all): `all` for « Lancer les sessions », one per AI, saying whether
        // the maestro's plan started them (the person ships their work).
        let launches: Vec<(String, Option<String>, Option<bool>)> = actions
            .iter()
            .filter_map(|a| match a {
                Action::LaunchAuto(id) => Some((id.clone(), None, None)),
                Action::LaunchAll(id) => Some((id.clone(), None, Some(false))),
                Action::LaunchPlan(id) => Some((id.clone(), None, Some(true))),
                Action::LaunchStep(id, step) => Some((id.clone(), Some(step.clone()), None)),
                _ => None,
            })
            .collect();
        let splits: Vec<(String, String)> = actions
            .iter()
            .filter_map(|a| match a {
                Action::SplitStep(id, step) => Some((id.clone(), step.clone())),
                _ => None,
            })
            .collect();
        let debated: Vec<(String, String)> = actions
            .iter()
            .filter_map(|a| match a {
                Action::PrepareTask(id, group) => Some((id.clone(), group.clone())),
                _ => None,
            })
            .collect();
        let trashed: Vec<(String, Vec<String>, String)> = actions
            .iter()
            .filter_map(|a| match a {
                Action::TrashSelected(id, steps, said) => {
                    Some((id.clone(), steps.clone(), said.clone()))
                }
                _ => None,
            })
            .collect();
        self.apply(actions);
        let drawn = self.undo.drawn().map(str::to_string);
        let drawn = drawn.and_then(|id| self.ws.page(&id));
        self.undo.end(drawn, Instant::now());
        for (id, steps, said) in trashed {
            let me = self.my_name();
            let gone = self.ws.trash_steps(&id, &steps, &me);
            projects::note_trashed(&ctx, &id, gone, said);
        }
        for (id, group) in debated {
            self.prepare_debated(&ctx, &id, &group);
        }
        for (id, step) in splits {
            self.start_split(&ctx, &id, &step);
        }
        for (id, step, all) in launches {
            if let Some(person_ships) = all {
                for n in self.launch_all_from_project(&ctx, &id, person_ships) {
                    self.notice(n);
                }
            } else if let Some(n) = self.launch_from_project(&ctx, &id, step.as_deref()) {
                self.notice(n);
            }
        }
        if !self.windows.beside {
            self.remember_terminals();
        }
        self.remember_place();

        // Only events that can edit something: scrolling or moving the mouse never does, and
        // looking for edits means comparing every page, too slow to do on each scroll frame.
        let had_input = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Cut
                        | egui::Event::PointerButton { pressed: false, .. }
                )
            })
        });
        if had_input || had_actions {
            self.detect_changes();
        }
        self.live_tick();
        self.history_tick();
        if let Some(t) = self.dirty_since
            && t.elapsed() > Duration::from_millis(400)
        {
            self.save_now();
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self) {
        // Stopped first: a merge of a copy finishing meanwhile is recorded, then saved.
        self.stop_children();
        self.save_on_exit();
    }
}

/// The window's app, shared with the conductor (see conductor.rs), which moves the
/// autonomous sessions along while macOS draws no frame.
pub struct Shell(
    std::sync::Arc<conductor::Shared<NotesApp>>,
    /// ORCHESTRA_DRIVE: clicks and keys read from a file (developer aid, see drive.rs).
    Option<crate::drive::Drive>,
    /// The web view of « Aperçu », which can't leave the window's thread.
    browser_ui::Native,
);

impl Shell {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        open: Option<String>,
        windows: Windows,
    ) -> Self {
        let shared = conductor::Shared::new(NotesApp::new(cc, open, windows));
        let ctx = cc.egui_ctx.clone();
        shared.spawn(conductor::EVERY, conductor::STALE, move |app| {
            app.conductor_tick(&ctx)
        });
        Shell(shared, crate::drive::Drive::from_env(), Default::default())
    }
}

impl eframe::App for Shell {
    /// Before each frame, and alone while the window is hidden or in the Dock. Not taken for a
    /// frame: the conductor goes on.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.0.app().front_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let place = {
            let mut app = self.0.frame();
            eframe::App::ui(&mut *app, ui, frame);
            app.browser_placement(ui.ctx())
        };
        // Without the lock: the system may call back while the web view is made or moved.
        let events = self.2.sync(ui.ctx(), frame, place);
        if !events.is_empty() {
            self.0.frame().browser_events(events);
            ui.ctx().request_repaint();
        }
        if let Some(d) = self.1.as_mut() {
            d.tick(ui.ctx());
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(d) = self.1.as_mut() {
            d.feed(ctx, raw_input);
        }
    }

    fn on_exit(&mut self) {
        self.0.stop();
        eframe::App::on_exit(&mut *self.0.app());
    }
}

impl NotesApp {
    /// What the frames do for the autonomous sessions, done by the conductor while none
    /// comes: read what the AIs wrote (steps, answers), move the sessions along (and start
    /// again those a quota stopped), save.
    fn conductor_tick(&mut self, ctx: &egui::Context) {
        // Asked to come to the front: only the window's thread can (`front_tick`).
        if crate::windows::front_asked(&store::space_id()) {
            ctx.request_repaint();
        }
        self.main_tick();
        self.poll_file();
        self.orch_tick(ctx, false);
        self.messaging_tick();
        self.history_tick();
        if let Some(t) = self.dirty_since
            && t.elapsed() > Duration::from_millis(400)
        {
            self.save_now();
        }
    }
}

impl NotesApp {
    /// Stop every program Orchestra started (terminals, autonomous sessions and what they
    /// ran), so nothing keeps running, or holds the app's files, once it quits or is
    /// replaced by an update.
    pub(crate) fn stop_children(&mut self) {
        for t in self.terms.iter_mut() {
            t.stop();
        }
        self.stop_runs();
    }

    fn save_on_exit(&mut self) {
        self.keep_unsorted();
        self.flush_chats();
        self.detect_changes();
        self.history.flush(&crate::history::dir(), &self.ws);
        if self.dirty_since.is_some() {
            self.save_now();
        }
    }

    /// Keep a version of the pages edited for ten minutes.
    fn history_tick(&mut self) {
        self.history
            .tick(&crate::history::dir(), &self.ws, Instant::now());
    }
}

// -------------------------------------------------------------------- blocks

/// Font family name of the semi-bold weight of the system font (see `setup_fonts`).
pub const SEMIBOLD: &str = "semibold";

/// Width of the "+" and drag handle left of each block (22 + 2 + 18 + 2).
pub const BLOCK_GUTTER: f32 = 44.0;

/// Width of a page's content column, right of the block gutter: a page reads as one centred
/// column of about 760 px. A project's page takes the whole window (`PROJECT_MARGIN`).
pub const PAGE_COLUMN: f32 = 760.0;

/// What a project's page leaves free on each side. The "+" and handle of its blocks, drawn
/// tighter, stand in the left one.
pub const PROJECT_MARGIN: f32 = 32.0;

/// The page's icon, `size` high, or « Ajouter une icône » in `hint`; a click picks another.
fn page_icon_button(ui: &mut egui::Ui, page: &mut Page, size: f32, hint: Color32, locked: bool) {
    let label = if page.icon.is_empty() {
        RichText::new(crate::tr!("☺  Ajouter une icône", "☺  Add an icon"))
            .size(14.0)
            .color(hint)
    } else {
        RichText::new(page.icon.clone()).size(size)
    };
    let btn = ui.add(egui::Button::new(label).frame(false));
    if locked {
        return;
    }
    egui::Popup::menu(&btn).show(|ui| {
        egui::Grid::new("icons").show(ui, |ui| {
            for (i, ic) in ICONS.iter().enumerate() {
                let choice = egui::Button::new(RichText::new(*ic).size(22.0)).frame(false);
                if ui.add(choice).clicked() {
                    page.icon = ic.to_string();
                    ui.close();
                }
                if i % 5 == 4 {
                    ui.end_row();
                }
            }
        });
        if ui
            .button(crate::tr!("Retirer l'icône", "Remove icon"))
            .clicked()
        {
            page.icon.clear();
            ui.close();
        }
    });
}

/// Where a page's column stands in the window.
struct PageColumn {
    /// Free room left of the gutter.
    margin: f32,
    /// Room for the blocks' "+" and handle, left of the content.
    gutter: f32,
    /// The column's width, gutter included.
    width: f32,
}

impl PageColumn {
    /// The column in `avail` px: `PAGE_COLUMN` at most, a little margin kept on a narrow
    /// window; a full-width page keeps 96 px on each side, a project's `PROJECT_MARGIN`.
    fn of(avail: f32, full: bool, project: bool) -> PageColumn {
        if project {
            return PageColumn {
                margin: 0.0,
                gutter: PROJECT_MARGIN,
                width: (avail - PROJECT_MARGIN).max(240.0),
            };
        }
        let gutter = BLOCK_GUTTER;
        let width = if full {
            (avail - 2.0 * 96.0 + gutter).max(240.0)
        } else {
            (PAGE_COLUMN + gutter).min(avail - 20.0).max(240.0)
        };
        PageColumn {
            margin: ((avail - width - gutter) / 2.0).max(10.0),
            gutter,
            width,
        }
    }
}

/// Font family name of the bold (700) weight, used for page titles.
pub const BOLD: &str = "bold";

pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(BOLD.into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(SEMIBOLD.into()))
}

/// Inline styles inside a block, written in Markdown: `**gras**`, `*italique*`, `` `code` ``,
/// `~~barré~~`. Returns (start, end, marker length, style) as byte ranges, markers included.
#[derive(Clone, Copy, PartialEq)]
enum Inline {
    Bold,
    Italic,
    Code,
    Strike,
}

fn inline_spans(text: &str) -> Vec<(usize, usize, usize, Inline)> {
    let mut out = vec![];
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let rest = &text[i..];
        let (marker, style) = if rest.starts_with("**") {
            ("**", Inline::Bold)
        } else if rest.starts_with("~~") {
            ("~~", Inline::Strike)
        } else if rest.starts_with('`') {
            ("`", Inline::Code)
        } else if rest.starts_with('*') || rest.starts_with('_') {
            (&rest[..1], Inline::Italic)
        } else {
            i += rest.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            continue;
        };
        let m = marker.len();
        // A closing marker on the same line, with something in between.
        let after = &text[i + m..];
        let line_end = after.find('\n').unwrap_or(after.len());
        match after[..line_end].find(marker) {
            Some(close)
                if close > 0 && !(style == Inline::Italic && after[close..].starts_with("**")) =>
            {
                let end = i + m + close + m;
                out.push((i, end, m, style));
                i = end;
            }
            _ => i += m,
        }
    }
    out
}

/// Lay out a block's text. The text is never changed, so the cursor maps one to one: styled
/// parts are drawn styled, and their markers fade (editing) or shrink to nothing (reading).
fn block_job(
    text: &str,
    kind: BlockKind,
    done: bool,
    editing: bool,
    faces: faces::Faces,
    t: &Tone,
) -> egui::text::LayoutJob {
    let font = faces.block(kind);
    let lh = faces.line(kind);
    let base_color = if done { t.tertiary } else { t.text };
    let fmt = |font: FontId, color: Color32| egui::TextFormat {
        font_id: font,
        color,
        line_height: Some(lh),
        valign: egui::Align::Center,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    if text.is_empty() {
        // An empty line is as tall as a written one.
        job.append("", 0.0, fmt(font, base_color));
        return job;
    }
    let plain = |job: &mut egui::text::LayoutJob, s: &str| {
        if s.is_empty() {
            return;
        }
        let mut f = fmt(font.clone(), base_color);
        if done {
            f.strikethrough = egui::Stroke::new(1.0, base_color);
        }
        job.append(s, 0.0, f);
    };
    if kind == BlockKind::Code {
        plain(&mut job, text);
        return job;
    }
    let marker_fmt = || {
        if editing {
            fmt(font.clone(), t.tertiary)
        } else {
            fmt(faces.text(1.0), Color32::TRANSPARENT)
        }
    };
    let mut pos = 0;
    for (start, end, m, style) in inline_spans(text) {
        plain(&mut job, &text[pos..start]);
        job.append(&text[start..start + m], 0.0, marker_fmt());
        let inner = &text[start + m..end - m];
        let mut f = fmt(font.clone(), base_color);
        match style {
            Inline::Bold => f.font_id = faces.bold_in(kind),
            Inline::Italic => f.italics = true,
            Inline::Strike => f.strikethrough = egui::Stroke::new(1.0, base_color),
            Inline::Code => {
                // Inline code: red text on a light grey wash, 85 % size (estimated).
                f.font_id = faces.code(font.size * 0.85);
                f.color = Color32::from_rgb(235, 87, 87);
                f.background = Color32::from_rgba_unmultiplied(135, 131, 120, 38);
            }
        }
        if done {
            f.strikethrough = egui::Stroke::new(1.0, base_color);
        }
        job.append(inner, 0.0, f);
        job.append(&text[end - m..end], 0.0, marker_fmt());
        pos = end;
    }
    plain(&mut job, &text[pos..]);
    job
}

fn highlight_fill(color: HighlightColor, dark: bool) -> Color32 {
    let rgb = match (color, dark) {
        (HighlightColor::Yellow, false) => [255, 244, 179],
        (HighlightColor::Green, false) => [217, 243, 220],
        (HighlightColor::Blue, false) => [214, 235, 255],
        (HighlightColor::Pink, false) => [255, 222, 230],
        (HighlightColor::Purple, false) => [239, 224, 255],
        (HighlightColor::Yellow, true) => [85, 75, 35],
        (HighlightColor::Green, true) => [35, 75, 50],
        (HighlightColor::Blue, true) => [35, 65, 90],
        (HighlightColor::Pink, true) => [85, 45, 55],
        (HighlightColor::Purple, true) => [65, 45, 85],
    };
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// Markdown typed at the start of a plain text block turns it into another kind.
fn markdown_shortcut(text: &str) -> Option<(BlockKind, usize)> {
    let rules: [(&str, BlockKind); 13] = [
        ("### ", BlockKind::Heading3),
        ("## ", BlockKind::Heading2),
        ("# ", BlockKind::Heading1),
        ("[] ", BlockKind::Todo),
        ("[ ] ", BlockKind::Todo),
        ("- ", BlockKind::Bullet),
        ("* ", BlockKind::Bullet),
        ("1. ", BlockKind::Numbered),
        ("> ", BlockKind::Toggle),
        ("\" ", BlockKind::Quote),
        ("```", BlockKind::Code),
        ("---", BlockKind::Divider),
        ("! ", BlockKind::Callout),
    ];
    rules
        .iter()
        .find(|(p, _)| text.starts_with(p))
        .map(|(p, k)| (*k, p.len()))
}

fn set_cursor(ctx: &egui::Context, id: egui::Id, at: usize) {
    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(
        egui::text::CCursor::new(at),
    )));
    st.store(ctx, id);
}

/// Colours of the current theme, from the original's design tokens.
pub struct Tone {
    pub text: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub accent_text: Color32,
    pub fill: Color32,
    pub border: Color32,
    pub hover: Color32,
    /// The open item in the sidebar (interactiveTranslucent; hover is a little lighter).
    pub selected: Color32,
    /// Cards and popups: background.elevated.
    pub card: Color32,
}

pub fn tone(dark: bool) -> Tone {
    if dark {
        use original::dark as d;
        Tone {
            text: rgb(d::TEXT),
            secondary: rgb(d::TEXT_SECONDARY),
            tertiary: rgb(d::TEXT_TERTIARY),
            accent_text: Color32::from_rgb(188, 186, 182), // text.dark.accentPrimary
            fill: rgb(d::TERTIARY),
            border: rgb(d::BORDER),
            hover: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            selected: Color32::from_rgba_unmultiplied(255, 255, 255, 14), // background.dark.interactiveTranslucent 0.056
            card: rgb(d::SIDEBAR), // background.dark.elevated (32,32,32)
        }
    } else {
        use original::light as l;
        Tone {
            text: rgb(l::TEXT),
            secondary: rgb(l::TEXT_SECONDARY),
            tertiary: rgb(l::TEXT_TERTIARY),
            accent_text: Color32::from_rgb(95, 94, 89), // text.light.accentPrimary
            fill: rgb(l::TERTIARY),
            border: rgb(l::BORDER),
            hover: Color32::from_rgba_unmultiplied(33, 27, 23, 10),
            selected: Color32::from_rgba_unmultiplied(33, 27, 23, 13), // background.light.interactiveTranslucent 0.05
            card: rgb(l::BACKGROUND), // background.light.elevated (255,255,255)
        }
    }
}

/// Where the block being drawn has the middle of its first line (`note_first_line`).
fn first_line_key() -> egui::Id {
    egui::Id::unique("block-first-line")
}

/// Says where the middle of a block's first line is (its title, its first cell…): the block's
/// "+" and handle line up with it. The first one said counts.
fn note_first_line(ui: &egui::Ui, y: f32) {
    ui.data_mut(|d| *d.get_temp_mut_or_insert_with(first_line_key(), || y));
}

/// How far the middle of a block's first line is under its top, as last drawn (an `f32`):
/// what shows on hover beside the block is centred there.
fn middle_key(block: &str) -> egui::Id {
    egui::Id::unique(("block", block)).with("middle")
}

/// The two controls left of a block, shown on hover: "+" (add a block below) and the
/// six-dot handle (drag to move, click for the block menu). `middle`: how far under the
/// block's top they are centred; the room they take in the row doesn't depend on it.
/// `gutter`: the room for both, the 2 px gap after each included.
fn block_gutter(
    ui: &mut egui::Ui,
    gutter: f32,
    visible: bool,
    t: &Tone,
    line: f32,
    middle: f32,
) -> (egui::Response, egui::Response) {
    let down = egui::vec2(0.0, middle - line / 2.0);
    let mut control = |width: f32, sense: egui::Sense| {
        let (id, rect) = ui.allocate_space(egui::vec2(width, line));
        let rect = rect.translate(down);
        (rect, ui.interact(rect, id, sense))
    };
    let handle_w = if gutter < BLOCK_GUTTER { 12.0 } else { 18.0 };
    let (r_plus, plus) = control(gutter - handle_w - 4.0, egui::Sense::click());
    let (r_handle, handle) = control(handle_w, egui::Sense::click_and_drag());
    if visible {
        let p = ui.painter();
        for (r, resp) in [(r_plus, &plus), (r_handle, &handle)] {
            if resp.hovered() || resp.dragged() {
                p.rect_filled(r.shrink2(egui::vec2(1.0, 2.0)), 4.0, t.hover);
            }
        }
        let c = r_plus.center();
        let s = egui::Stroke::new(1.6, t.tertiary);
        p.line_segment([c - egui::vec2(6.0, 0.0), c + egui::vec2(6.0, 0.0)], s);
        p.line_segment([c - egui::vec2(0.0, 6.0), c + egui::vec2(0.0, 6.0)], s);
        let c = r_handle.center();
        for dx in [-3.0, 3.0] {
            for dy in [-5.0, 0.0, 5.0] {
                p.circle_filled(c + egui::vec2(dx, dy), 1.5, t.tertiary);
            }
        }
    }
    if handle.hovered() && !handle.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let plus = plus.on_hover_text(crate::tr!(
        "Cliquer pour ajouter un bloc en dessous",
        "Click to add a block below"
    ));
    let handle = handle.on_hover_text(crate::tr!(
        "Glisser pour déplacer\nCliquer pour ouvrir le menu",
        "Drag to move\nClick to open the menu"
    ));
    (plus, handle)
}

/// The height at which a block's handle is drawn: the middle of its six dots.
#[cfg(test)]
fn handle_middle(out: &egui::FullOutput) -> Option<f32> {
    fn dots(s: &egui::Shape, ys: &mut Vec<f32>) {
        match s {
            egui::Shape::Circle(c) if c.radius == 1.5 => ys.push(c.center.y),
            egui::Shape::Vec(v) => v.iter().for_each(|s| dots(s, ys)),
            _ => {}
        }
    }
    let mut ys = vec![];
    out.shapes.iter().for_each(|c| dots(&c.shape, &mut ys));
    (ys.len() == 6).then(|| ys.iter().sum::<f32>() / 6.0)
}

/// Notion-style check box: rounded square, blue with a white tick when done.
fn todo_box(ui: &mut egui::Ui, checked: &mut bool, t: &Tone) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let r = egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
    let p = ui.painter();
    if *checked {
        p.rect_filled(r, 3.0, rgb(ACCENT));
        let s = egui::Stroke::new(2.0, Color32::WHITE);
        let a = r.left_center() + egui::vec2(3.5, 0.5);
        let b = r.center_bottom() + egui::vec2(-1.5, -4.0);
        let c = r.right_top() + egui::vec2(-3.5, 4.0);
        p.line_segment([a, b], s);
        p.line_segment([b, c], s);
    } else {
        if resp.hovered() {
            p.rect_filled(r, 3.0, t.hover);
        }
        p.rect_stroke(
            r,
            3.0,
            egui::Stroke::new(1.5, t.text),
            egui::StrokeKind::Inside,
        );
    }
    if resp.clicked() {
        *checked = !*checked;
    }
}

/// What the "/" menu does with the chosen entry.
fn apply_item(
    b: &mut Block,
    item: slash::Item,
    i: usize,
    page_id: &str,
    actions: &mut Vec<Action>,
    insert: &mut Option<(usize, Block)>,
    new_focus: &mut Option<(String, Option<usize>)>,
) {
    match item {
        slash::Item::Block(k) => apply_kind(b, k, i, page_id, actions, insert, new_focus),
        slash::Item::Database(view) => {
            b.text.clear();
            b.kind = BlockKind::Database;
            let mut db = Database::new_default();
            db.view = view;
            b.database = Some(db);
        }
        slash::Item::Today => {
            b.text = format!("{} ", ai_ui::today_label());
            *new_focus = Some((b.id.clone(), Some(b.text.chars().count())));
        }
    }
}

fn apply_kind(
    b: &mut Block,
    k: BlockKind,
    i: usize,
    page_id: &str,
    actions: &mut Vec<Action>,
    insert: &mut Option<(usize, Block)>,
    new_focus: &mut Option<(String, Option<usize>)>,
) {
    b.text.clear();
    b.kind = k;
    match k {
        BlockKind::Table => {
            b.table = vec![vec![String::new(); 2]; 2];
            b.table_widths.clear();
            *new_focus = Some((b.id.clone(), Some(0)));
        }
        BlockKind::Database => {
            b.database = Some(Database::new_default());
        }
        BlockKind::PageLink => actions.push(Action::InsertSubpage {
            page: page_id.to_string(),
            at: i,
        }),
        BlockKind::Divider => {
            let nb = Block::new(BlockKind::Paragraph, "");
            *new_focus = Some((nb.id.clone(), Some(0)));
            *insert = Some((i + 1, nb));
        }
        _ => {}
    }
}

/// A live block (`BlockKind::Live`) out of a project's page: a frame with its name, and where
/// its content is.
fn live_block(ui: &mut egui::Ui, b: &Block, t: &Tone) {
    let note = b.live().map(|_| {
        crate::tr!(
            "Son contenu s'affiche dans les onglets de la page d'un projet.",
            "Its content shows in the tabs of a project's page."
        )
    });
    let title = match b.live() {
        Some(k) => k.label().to_string(),
        None => crate::tr!(
            "Bloc vivant d'une version plus récente d'Orchestra",
            "Live block from a newer version of Orchestra"
        )
        .to_string(),
    };
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                icons::paint(ui.painter(), r, icons::Icon::Sparkle, t.secondary);
                let name = ui.label(RichText::new(title).font(semibold(14.0)).color(t.text));
                note_first_line(ui, name.rect.center().y);
            });
            if let Some(note) = note {
                ui.add(egui::Label::new(RichText::new(note).size(12.5).color(t.secondary)).wrap());
            }
        });
}

pub(crate) use crate::LockOrRecover;

// -------------------------------------------------------------------- databases

mod accounts_ui;
mod ai_bubble;
mod ai_fill;
mod ai_sort;
mod ai_ui;
mod ask_ui;
mod blocks;
mod browser_ui;
mod chat_actions;
mod chat_context;
mod chat_history;
mod chrome;
mod comments_ui;
mod conductor;
mod conversation;
mod craft_ui;
mod debate_tasks;
mod debate_ui;
mod design_team;
mod faces;
mod first_run;
mod host_ui;
mod invite_ui;
mod lan_ui;
mod live_ui;
mod members_ui;
mod messaging_ui;
mod mockup_choice;
mod morning;
mod my_tasks;
mod nav_column;
mod notices;
mod orch_ui;
mod page_menu;
mod page_versions;
mod parts;
mod palette;
mod places;
mod previews_ui;
mod projects;
mod rich;
mod search;
mod settings;
mod side;
mod side_chat;
mod skills_ui;
mod space_rail;
mod slash;
mod spaces_ui;
mod style;
mod table_look;
mod term_ui;
mod trash_screen;
mod team_talk;
mod tutorial;
pub mod unreadable;
mod update_ui;
mod versions;
mod watch;
mod wiki;
mod windows_ui;
pub use windows_ui::Windows;
use settings::SettingsTab;
mod database;
mod icons;
use blocks::blocks_view;
use database::database_view;

fn board_view(
    ui: &mut egui::Ui,
    page_id: &str,
    block_id: Option<&str>,
    db: &mut Database,
    actions: &mut Vec<Action>,
    ideas: bool,
) {
    // Grouped by « Statut ».
    let Some(group) = db.status_col().cloned() else {
        ui.label(
            RichText::new(crate::tr!(
                "Ajoutez une colonne « Sélection » pour regrouper les lignes en Kanban.",
                "Add a « Select » column to group the rows as a Kanban."
            ))
            .weak(),
        );
        return;
    };
    let title_id = db.title_col().map(|c| c.id.clone()).unwrap_or_default();
    let mut groups: Vec<String> = vec![String::new()];
    groups.extend(group.options.iter().cloned());
    let rows = db.visible_rows();
    let mut moves: Vec<(String, String)> = vec![];
    let mut add_in: Option<String> = None;
    egui::ScrollArea::horizontal()
        .id_salt(("board", page_id))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (gi, g) in groups.iter().enumerate() {
                    let in_group: Vec<usize> = rows
                        .iter()
                        .copied()
                        .filter(|&r| {
                            db.rows[r].cells.get(&group.id).cloned().unwrap_or_default() == *g
                        })
                        .collect();
                    if g.is_empty() && in_group.is_empty() {
                        continue;
                    }
                    ui.vertical(|ui| {
                        ui.set_width(220.0);
                        let name = if g.is_empty() {
                            crate::tr!("Sans statut", "No status")
                        } else {
                            g.as_str()
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(name)
                                    .font(style::typo::semibold(13.0))
                                    .color(style::palette::TEXT),
                            );
                            ui.label(
                                RichText::new(in_group.len().to_string())
                                    .font(style::typo::medium(12.0))
                                    .color(style::palette::TEXT_FAINT),
                            );
                        });
                        ui.add_space(4.0);
                        for r in in_group {
                            let rid = db.rows[r].id.clone();
                            let frame = egui::Frame::new()
                                .fill(style::palette::CARD)
                                .stroke(egui::Stroke::new(1.0, style::palette::BORDER))
                                .corner_radius(10.0)
                                .inner_margin(egui::Margin::same(10));
                            frame.show(ui, |ui| {
                                ui.set_width(205.0);
                                let t = db.rows[r].cells.entry(title_id.clone()).or_default();
                                ui.push_id(("card", &rid), |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(t)
                                            .hint_text(crate::tr!("Sans titre", "Untitled"))
                                            .frame(egui::Frame::NONE)
                                            .desired_width(200.0),
                                    );
                                });
                                database::card_meta(ui, db, &db.rows[r]);
                                ui.horizontal(|ui| {
                                    if gi > 1 && ui.small_button("◀").clicked() {
                                        moves.push((rid.clone(), groups[gi - 1].clone()));
                                    }
                                    if gi + 1 < groups.len() && ui.small_button("▶").clicked() {
                                        moves.push((rid.clone(), groups[gi + 1].clone()));
                                    }
                                    if ui
                                        .small_button("↗")
                                        .on_hover_text(crate::tr!(
                                            "Ouvrir comme page",
                                            "Open as page"
                                        ))
                                        .clicked()
                                    {
                                        actions.push(Action::OpenRow {
                                            page: page_id.to_string(),
                                            block: block_id.map(str::to_string),
                                            row: rid.clone(),
                                        });
                                    }
                                    if ideas
                                        && ui.small_button(database::debate_label()).clicked()
                                    {
                                        actions
                                            .push(Action::DebateIdea(page_id.into(), rid.clone()));
                                    }
                                });
                            });
                        }
                        if !g.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(crate::tr!("+ Nouveau", "+ New")).weak(),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                        {
                            add_in = Some(g.clone());
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        });
    for (rid, g) in moves {
        if let Some(r) = db.rows.iter_mut().find(|r| r.id == rid) {
            r.cells.insert(group.id.clone(), g);
        }
    }
    if let Some(g) = add_in {
        let rid = db.add_row("");
        if let Some(r) = db.rows.iter_mut().find(|r| r.id == rid) {
            r.cells.insert(group.id.clone(), g);
        }
    }
}

fn list_view(
    ui: &mut egui::Ui,
    page_id: &str,
    block_id: Option<&str>,
    db: &mut Database,
    ideas: bool,
    actions: &mut Vec<Action>,
) {
    for r in db.visible_rows() {
        let row = &db.rows[r];
        let title = db.row_title(row);
        let rest: Vec<String> = db
            .columns
            .iter()
            .skip(1)
            .filter_map(|c| {
                let v = row.cells.get(&c.id)?;
                match c.kind {
                    ColumnKind::Checkbox if v == "true" => Some(format!("☑ {}", c.name)),
                    ColumnKind::Checkbox => None,
                    _ if v.is_empty() => None,
                    _ => Some(v.clone()),
                }
            })
            .collect();
        ui.horizontal(|ui| {
            let label = format!(
                "📄 {}",
                if title.is_empty() {
                    crate::tr!("Sans titre", "Untitled")
                } else {
                    &title
                }
            );
            if ui
                .add(egui::Button::new(RichText::new(label).size(15.0)).frame(false))
                .clicked()
            {
                actions.push(Action::OpenRow {
                    page: page_id.to_string(),
                    block: block_id.map(str::to_string),
                    row: row.id.clone(),
                });
            }
            ui.label(RichText::new(rest.join("  ·  ")).weak());
            if ideas && ui.small_button(database::debate_label()).clicked() {
                actions.push(Action::DebateIdea(page_id.into(), row.id.clone()));
            }
        });
    }
    if ui
        .button(crate::tr!("+ Nouvelle ligne", "+ New row"))
        .clicked()
    {
        db.add_row("");
    }
}

// -------------------------------------------------------------------- helpers

fn page_icon(p: &Page) -> &str {
    if p.icon.is_empty() {
        if p.database.is_some() { "📋" } else { "📄" }
    } else {
        p.icon.as_str()
    }
}

fn title_with_icon(p: &Page) -> String {
    format!("{} {}", page_icon(p), p.display_title())
}

/// Sizes of a page's header: icon glyph, title and the gaps around them.
struct HeaderSizes {
    top_bare: f32,
    top_icon: f32,
    icon: f32,
    below_icon: f32,
    title: f32,
    below_title: f32,
}

/// Under this column width, gutter included, a project's title takes its small size.
const PROJECT_TITLE_FROM: f32 = 420.0;

/// The size of a project's title, in a window wide enough.
const PROJECT_TITLE: f32 = 28.0;

/// Notion's large header for a document; a compact one for a project page,
/// whose cards should show without scrolling.
fn header_sizes(project: bool) -> HeaderSizes {
    if project {
        HeaderSizes {
            top_bare: 20.0,
            top_icon: 16.0,
            // Beside the title.
            icon: 26.0,
            below_icon: 8.0,
            title: PROJECT_TITLE,
            below_title: 12.0,
        }
    } else {
        HeaderSizes {
            top_bare: 40.0,
            top_icon: 32.0,
            icon: 78.0,
            below_icon: 26.0,
            title: 40.0,
            below_title: 20.0,
        }
    }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Accent blue, palette blue 600 = rgba(35, 131, 226, 1); selection uses blue 400 (alpha 0.35).
const ACCENT: [u8; 3] = [35, 131, 226];

fn setup_style(ctx: &egui::Context) {
    use original::{dark as d, light as l};
    ctx.style_mut_of(egui::Theme::Light, |s| {
        s.visuals.panel_fill = rgb(l::BACKGROUND);
        s.visuals.window_fill = rgb(l::BACKGROUND);
        s.visuals.extreme_bg_color = rgb(l::BACKGROUND);
        s.visuals.faint_bg_color = rgb(l::SIDEBAR);
        s.visuals.override_text_color = Some(rgb(l::TEXT));
        s.visuals.weak_text_color = Some(rgb(l::TEXT_SECONDARY));
        s.visuals.window_stroke.color = rgb(l::BORDER);
        s.visuals.widgets.noninteractive.bg_stroke.color = rgb(l::BORDER);
        s.visuals.widgets.hovered.weak_bg_fill = rgb(l::INTERACTIVE);
        s.visuals.selection.bg_fill = rgb(ACCENT).gamma_multiply(0.35);
        s.visuals.hyperlink_color = rgb(ACCENT);
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
    });
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        // What blends into the page: the open tab, a field.
        s.visuals.panel_fill = page_fill(true);
        s.visuals.window_fill = rgb(d::SIDEBAR);
        s.visuals.extreme_bg_color = page_fill(true);
        s.visuals.faint_bg_color = rgb(d::SIDEBAR);
        s.visuals.override_text_color = Some(rgb(d::TEXT));
        s.visuals.weak_text_color = Some(rgb(d::TEXT_SECONDARY));
        s.visuals.window_stroke.color = rgb(d::BORDER);
        s.visuals.widgets.noninteractive.bg_stroke.color = rgb(d::BORDER);
        s.visuals.widgets.hovered.weak_bg_fill = rgb(d::INTERACTIVE);
        s.visuals.selection.bg_fill = rgb(ACCENT).gamma_multiply(0.35);
        s.visuals.hyperlink_color = rgb(ACCENT);
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
    });
    // Shared flat look: borderless buttons with a rounded hover tint, rounded menus with the
    // original's outline shadow, thin floating scroll bars.
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let t = tone(theme == egui::Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, t.border);
            v.widgets.hovered.weak_bg_fill = t.hover;
            v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, t.border);
            v.widgets.active.weak_bg_fill = t.hover;
            v.widgets.open.weak_bg_fill = t.hover;
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = egui::CornerRadius::same(6);
                w.fg_stroke.color = t.text;
            }
            v.widgets.inactive.fg_stroke.color = t.accent_text;
            v.window_corner_radius = egui::CornerRadius::same(10);
            // Menus and pop-ups: #252525 in dark (sampled on the reference), white in light.
            v.window_fill = if theme == egui::Theme::Dark {
                Color32::from_rgb(37, 37, 37)
            } else {
                Color32::WHITE
            };
            v.widgets.hovered.weak_bg_fill = t.selected;
            s.spacing.interact_size.y = 28.0;
            v.menu_corner_radius = egui::CornerRadius::same(10);
            // Light "outline.lg": 0 20 24 rgba(25,25,25,0.05) + 1 px rgba(42,28,0,0.07) (0x1a3fde).
            let shadow = egui::Shadow {
                offset: [0, 12],
                blur: 24,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(
                    25,
                    25,
                    25,
                    if theme == egui::Theme::Dark { 90 } else { 22 },
                ),
            };
            v.popup_shadow = shadow;
            v.window_shadow = shadow;
            v.window_stroke = egui::Stroke::new(
                1.0,
                if theme == egui::Theme::Dark {
                    t.border
                } else {
                    Color32::from_rgba_unmultiplied(42, 28, 0, 18)
                },
            );
            v.text_cursor.stroke = egui::Stroke::new(1.5, t.text);
            s.spacing.button_padding = egui::vec2(8.0, 4.0);
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.scroll = egui::style::ScrollStyle::thin();
            s.interaction.selectable_labels = false;
        });
    }
}

/// Behind a page, the tab strip and the docks: the screens' background in the dark theme.
fn page_fill(dark: bool) -> Color32 {
    if dark {
        style::palette::BG
    } else {
        rgb(original::light::BACKGROUND)
    }
}

/// Notion's font stack starts with the system font (`ui-sans-serif, -apple-system,
/// BlinkMacSystemFont, "Segoe UI Variable Display", "Segoe UI", Helvetica…`, renderer/tabs
/// @0x398af). Load it (regular, and semi-bold for titles) in front of egui's fonts, which stay as
/// fallbacks for emoji and missing characters.
pub fn setup_fonts(ctx: &egui::Context) {
    use egui::epaint::text::{FontData, FontTweak, VariationCoords};
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();
    let read = |paths: &[&str]| paths.iter().find_map(|p| std::fs::read(p).ok());
    // (regular file, semi-bold file or None when the regular one is a variable font)
    let (regular, bold_file) = if cfg!(target_os = "macos") {
        (read(&["/System/Library/Fonts/SFNS.ttf"]), None)
    } else if cfg!(windows) {
        (
            read(&["C:\\Windows\\Fonts\\segoeui.ttf"]),
            read(&["C:\\Windows\\Fonts\\seguisb.ttf"]),
        )
    } else {
        (
            read(&[
                "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
                "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
            ]),
            read(&[
                "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
                "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
            ]),
        )
    };
    let fallbacks = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut semibold_family = vec![];
    let mut bold_family: Vec<String> = vec![];
    if let Some(bytes) = regular {
        fonts.font_data.insert(
            "system".into(),
            Arc::new(FontData::from_owned(bytes.clone())),
        );
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "system".into());
        }
        let weight = |w: f32| FontTweak {
            coords: VariationCoords::new([(b"wght", w)]),
            ..Default::default()
        };
        let (semibold_data, bold_data) = match bold_file {
            Some(b) => (FontData::from_owned(b.clone()), FontData::from_owned(b)),
            None => (
                FontData::from_owned(bytes.clone()).tweak(weight(600.0)),
                FontData::from_owned(bytes).tweak(weight(700.0)),
            ),
        };
        fonts
            .font_data
            .insert("system-semibold".into(), Arc::new(semibold_data));
        fonts
            .font_data
            .insert("system-bold".into(), Arc::new(bold_data));
        semibold_family.push("system-semibold".to_string());
        bold_family.push("system-bold".to_string());
    }
    semibold_family.extend(fallbacks.clone());
    bold_family.extend(fallbacks);
    // egui's own font has no arrows (→) nor many symbols (✓, ↺), and Segoe UI or Inter lack
    // some: a symbol font comes last to draw them instead of a box. Linux: DejaVu Sans, present
    // almost everywhere; Windows: Segoe UI Symbol.
    let symbols = if cfg!(target_os = "linux") {
        read(&[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        ])
    } else if cfg!(windows) {
        read(&["C:\\Windows\\Fonts\\seguisym.ttf"])
    } else {
        None
    };
    if let Some(bytes) = symbols {
        fonts
            .font_data
            .insert("symbols".into(), Arc::new(FontData::from_owned(bytes)));
        for list in [
            fonts.families.get_mut(&egui::FontFamily::Proportional),
            Some(&mut semibold_family),
            Some(&mut bold_family),
        ]
        .into_iter()
        .flatten()
        {
            list.push("symbols".into());
        }
    }
    // The embedded typefaces, with the same fallbacks (system font, symbols).
    let fallback = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    style::typo::install(&mut fonts, &fallback);
    fonts
        .families
        .insert(egui::FontFamily::Name(SEMIBOLD.into()), semibold_family);
    fonts
        .families
        .insert(egui::FontFamily::Name(BOLD.into()), bold_family);
    ctx.set_fonts(fonts);
}

/// Whether the app's fonts are in `ui`, asked for on the first call: they take effect on the
/// next frame, and a test draws nothing until then.
#[cfg(test)]
fn fonts_ready(ui: &egui::Ui) -> bool {
    let key = egui::Id::unique("test-fonts-ready");
    let ready = ui.data(|d| d.get_temp::<bool>(key).is_some());
    if !ready {
        setup_fonts(ui.ctx());
        ui.data_mut(|d| d.insert_temp(key, true));
    }
    ready
}

/// ORCHESTRA_PROFILE=1: time every frame and print the average every 60 frames (to find
/// what makes scrolling slow).
struct Profile {
    start: Option<Instant>,
}

impl Profile {
    fn frame(ctx: &egui::Context, cpu: Option<f32>) -> Profile {
        if std::env::var_os("ORCHESTRA_PROFILE").is_none() {
            return Profile { start: None };
        }
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n.is_multiple_of(60) {
            let dt = ctx.input(|i| i.unstable_dt);
            let size = ctx.content_rect().size() * ctx.pixels_per_point();
            eprintln!(
                "image complète (interface + dessin) : {:.1} ms · {:.0} images/s · fenêtre {:.0}×{:.0} pixels",
                cpu.unwrap_or(0.0) * 1000.0,
                if dt > 0.0 { 1.0 / dt } else { 0.0 },
                size.x,
                size.y
            );
            Section::report();
        }
        ctx.request_repaint();
        Profile {
            start: Some(Instant::now()),
        }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        static TOTAL: AtomicU64 = AtomicU64::new(0);
        static MAX: AtomicU64 = AtomicU64::new(0);
        if let Some(s) = self.start {
            let us = s.elapsed().as_micros() as u64;
            TOTAL.fetch_add(us, Ordering::Relaxed);
            MAX.fetch_max(us, Ordering::Relaxed);
            if N.fetch_add(1, Ordering::Relaxed) % 60 == 59 {
                eprintln!(
                    "ui(): moyenne {} µs, max {} µs",
                    TOTAL.swap(0, Ordering::Relaxed) / 60,
                    MAX.swap(0, Ordering::Relaxed)
                );
            }
        }
    }
}

/// Time spent in parts of the window (ORCHESTRA_PROFILE=1), reported with the frames.
struct Section {
    name: &'static str,
    start: Option<Instant>,
}

static SECTIONS: std::sync::Mutex<Vec<(&'static str, u64, u64)>> =
    std::sync::Mutex::new(Vec::new());

impl Section {
    fn start(name: &'static str) -> Section {
        let on = std::env::var_os("ORCHESTRA_PROFILE").is_some();
        Section {
            name,
            start: on.then(Instant::now),
        }
    }

    fn report() {
        let mut v = SECTIONS.lock_or_recover();
        for (name, total, n) in v.iter() {
            if *n > 0 {
                eprintln!("   {name} : {} µs en moyenne", total / n);
            }
        }
        v.clear();
    }
}

impl Drop for Section {
    fn drop(&mut self) {
        if let Some(s) = self.start {
            let us = s.elapsed().as_micros() as u64;
            let mut v = SECTIONS.lock_or_recover();
            match v.iter_mut().find(|x| x.0 == self.name) {
                Some(x) => {
                    x.1 += us;
                    x.2 += 1;
                }
                None => v.push((self.name, us, 1)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    #[test]
    fn page_column_stays_about_760_px_wide() {
        let g = BLOCK_GUTTER;
        let width = |avail, full| PageColumn::of(avail, full, false).width;
        // A wide window: the column stops at 760 px of content.
        assert_eq!(width(2400.0, false), PAGE_COLUMN + g);
        assert_eq!(width(900.0, false), PAGE_COLUMN + g);
        // A narrow window: the column shrinks, keeping a little margin.
        assert_eq!(width(600.0, false), 580.0);
        assert_eq!(width(100.0, false), 240.0);
        // Full width keeps 96 px on each side.
        assert_eq!(width(2400.0, true), 2400.0 - 192.0 + g);
    }

    /// A project's page takes the whole window but 32 px on each side, whatever its old
    /// « Pleine largeur » says.
    #[test]
    fn a_project_page_takes_the_whole_width() {
        for avail in [600.0, 1024.0, 1440.0, 1920.0] {
            for full in [false, true] {
                let c = PageColumn::of(avail, full, true);
                assert_eq!(c.margin + c.gutter, PROJECT_MARGIN, "left, {avail}");
                assert_eq!(avail - c.margin - c.width, PROJECT_MARGIN, "right, {avail}");
            }
        }
        assert_eq!(PageColumn::of(100.0, false, true).width, 240.0);
    }

    /// The dark pages are on the screens' background, and what blends into them too.
    #[test]
    fn the_page_fill_is_the_screens_background() {
        let ctx = egui::Context::default();
        setup_style(&ctx);
        let fills = |theme| {
            let v = ctx.style_of(theme).visuals.clone();
            (v.panel_fill, v.extreme_bg_color)
        };
        let (dark, light) = (style::palette::BG, rgb(original::light::BACKGROUND));
        assert_eq!(fills(egui::Theme::Dark), (dark, dark));
        assert_eq!(fills(egui::Theme::Light), (light, light));
        assert_eq!((page_fill(true), page_fill(false)), (dark, light));
    }

    #[test]
    fn inbox_unread_badges_hide_after_three_seconds() {
        assert!(inbox_badges_visible(
            View::Inbox,
            Duration::from_millis(2999)
        ));
        assert!(!inbox_badges_visible(
            View::Inbox,
            Duration::from_secs(3)
        ));
        assert!(inbox_badges_visible(
            View::Home,
            Duration::from_secs(10)
        ));
        // Left before: nothing is read; after: the hidden badges stay hidden.
        assert!(!inbox_seen(Duration::from_millis(2999)));
        assert!(inbox_seen(Duration::from_secs(3)));
    }

    /// A background task that panics while holding its slot: the window still reads it.
    #[test]
    fn a_panicked_task_leaves_its_slot_readable() {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(Some(7)));
        let s = slot.clone();
        let _ = std::thread::spawn(move || {
            let _g = s.lock().unwrap();
            panic!("tâche de fond en échec (attendu par le test)");
        })
        .join();
        assert!(slot.is_poisoned());
        assert_eq!(slot.lock_or_recover().take(), Some(7));
        assert_eq!(*slot.lock_or_recover(), None);
    }

    fn page_abc() -> Page {
        let mut p = Page::new("Test", None);
        p.blocks = vec![
            Block::new(BlockKind::Paragraph, "Alpha"),
            Block::new(BlockKind::Paragraph, "Beta"),
            Block::new(BlockKind::Paragraph, "Gamma"),
        ];
        p
    }

    fn harness() -> Harness<'static, Page> {
        let mut new_col = (String::new(), ColumnKind::Text);
        Harness::builder().with_size([900.0, 600.0]).build_ui_state(
            move |ui, page: &mut Page| {
                if !fonts_ready(ui) {
                    return;
                }
                let mut actions = vec![];
                blocks_view(
                    ui,
                    page,
                    &HashMap::new(),
                    &HashSet::new(),
                    None,
                    &mut new_col,
                    &mut actions,
                    &[],
                    BLOCK_GUTTER,
                );
            },
            page_abc(),
        )
    }

    #[test]
    fn a_trashed_subpage_is_hidden_from_its_parent() {
        let mut page = Page::new("Parent", None);
        let mut link = Block::new(BlockKind::PageLink, "");
        link.extra = "child".into();
        let link_id = link.id.clone();
        page.blocks.push(link);
        let titles = HashMap::from([("child".into(), "Child".into())]);
        let trashed_pages = HashSet::from(["child".to_string()]);
        let mut new_col = (String::new(), ColumnKind::Text);
        let h = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
            move |ui, page: &mut Page| {
                let mut actions = vec![];
                blocks_view(
                    ui,
                    page,
                    &titles,
                    &trashed_pages,
                    None,
                    &mut new_col,
                    &mut actions,
                    &[],
                    BLOCK_GUTTER,
                );
            },
            page,
        );

        let row = h.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique(("block", &link_id)).with("row"))
        });
        assert!(row.is_none());
    }

    fn row_rect(h: &Harness<Page>, block_id: &str) -> egui::Rect {
        h.ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("block", block_id)).with("row")))
            .expect("row drawn")
    }

    /// Centre of the six-dot handle: after the 22 px "+" and 2 px spacing, 18 px wide.
    fn handle_of(r: egui::Rect) -> egui::Pos2 {
        egui::pos2(r.left() + 22.0 + 2.0 + 9.0, r.center().y)
    }

    fn drag(h: &mut Harness<Page>, from: egui::Pos2, to: egui::Pos2) {
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(1);
        for k in 1..=10 {
            let p = from + (to - from) * (k as f32 / 10.0);
            h.hover_at(p);
            h.run_steps(1);
        }
        h.drop_at(to);
        h.run_steps(3);
    }

    fn texts(h: &Harness<Page>) -> Vec<String> {
        h.state().blocks.iter().map(|b| b.text.clone()).collect()
    }

    fn copied(h: &mut Harness<Page>) -> Vec<String> {
        h.event(egui::Event::Copy);
        h.step();
        h.output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    }

    /// The detail of a report's risky actions, as drawn: hidden until its triangle is
    /// clicked, then one line per action, a long one wrapped inside the window.
    #[test]
    fn the_detail_of_risky_actions_opens_on_a_click() {
        let cwd = std::path::Path::new("/w/copy");
        let mut log = crate::risk::Log::default();
        let long = format!("curl -d @{}.json https://example.com", "nom-tres-long-".repeat(10));
        for (i, c) in ["git push --force", "rm -rf ~/old", long.as_str()].iter().enumerate() {
            log.add(&i.to_string(), "Bash", &serde_json::json!({"command": c}), cwd);
        }
        let mut page = Page::new("Rapport", None);
        page.blocks = crate::risk::report_blocks(&log, true);
        let at = page.blocks.iter().position(|b| b.kind == BlockKind::Toggle).unwrap();
        let id = page.blocks[at].id.clone();
        let mut h = harness();
        // The headings use a font family of the app, known from the next frame.
        setup_fonts(&h.ctx);
        h.run_steps(1);
        *h.state_mut() = page;
        h.run_steps(3);
        let shown = |h: &Harness<Page>| {
            use egui_kittest::kittest::{NodeT, Queryable};
            h.query_all_by(|n| n.value().is_some_and(|v| v.contains("git push --force")))
                .map(|n| (n.rect(), n.accesskit_node().value().unwrap_or_default()))
                .next()
        };
        assert!(shown(&h).is_none(), "closed until clicked");

        // The triangle: after the "+" and the handle, 24 px wide.
        let row = row_rect(&h, &id);
        let triangle = egui::pos2(row.left() + 22.0 + 2.0 + 18.0 + 2.0 + 12.0, row.center().y);
        h.hover_at(triangle);
        h.run_steps(2);
        h.drag_at(triangle);
        h.run_steps(1);
        h.drop_at(triangle);
        h.run_steps(3);
        assert!(h.state().blocks[at].checked, "the click opens it");
        let (rect, text) = shown(&h).expect("the list is drawn");
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(rect.right() <= 900.0, "inside the window: {rect:?}");
        // Three lines of 16 px text, plus at least one more for the long one.
        assert!(rect.height() > 4.0 * 16.0, "wrapped: {rect:?}");
    }

    /// A press at the start of a block's text, dragged past the end of another's: all that is
    /// in between is selected and copied as Markdown; ⌫ removes it.
    #[test]
    fn dragging_across_blocks_selects_them_to_copy_or_remove() {
        let mut h = harness();
        h.run_steps(3);
        let a = row_rect(&h, &h.state().blocks[0].id.clone());
        let b = row_rect(&h, &h.state().blocks[1].id.clone());
        // In the text (right of the gutter), from Alpha down to Beta.
        drag(&mut h, egui::pos2(a.left() + BLOCK_GUTTER + 1.0, a.center().y), egui::pos2(b.left() + 190.0, b.center().y));
        assert_eq!(copied(&mut h), ["Alpha\n\nBeta"]);
        h.key_press(egui::Key::Backspace);
        h.run_steps(2);
        assert_eq!(texts(&h), ["Gamma"]);
    }

    /// Within one block the text field keeps its own selection: no block is selected.
    #[test]
    fn dragging_inside_one_block_selects_only_its_text() {
        let mut h = harness();
        h.run_steps(3);
        let a = row_rect(&h, &h.state().blocks[0].id.clone());
        drag(&mut h, egui::pos2(a.left() + 60.0, a.center().y), egui::pos2(a.left() + 90.0, a.center().y));
        h.key_press(egui::Key::Backspace);
        h.run_steps(2);
        assert_eq!(h.state().blocks.len(), 3);
    }

    /// ⌘A twice in a block (its text, then the page), then Copy: every block.
    #[test]
    fn select_all_twice_takes_the_whole_page() {
        let mut h = harness();
        h.run_steps(3);
        let a = row_rect(&h, &h.state().blocks[0].id.clone());
        let p = egui::pos2(a.left() + 70.0, a.center().y);
        h.event(egui::Event::PointerMoved(p));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        assert_eq!(copied(&mut h), ["Alpha\n\nBeta\n\nGamma"]);
    }

    /// On hover, the handle is centred on the first line of its block, whatever blank space
    /// or frame the block has above it: text stays as it was, code, callouts, tables,
    /// databases and a live block without its content follow theirs.
    #[test]
    fn the_handle_lines_up_with_the_first_line_of_its_block() {
        use egui_kittest::kittest::Queryable;
        let mut h = harness();
        setup_fonts(&h.ctx);
        // The callout's emoji comes from the system's fonts, which the tests don't load.
        h.ctx
            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        h.run_steps(1);
        let mut table = Block::new_table();
        table.table[0][0] = "Premier".into();
        let mut db = Block::new(BlockKind::Database, "");
        db.database = Some(Database::new_default());
        for (block, first, line) in [
            (Block::new(BlockKind::Paragraph, "Premier"), "Premier", Some(24.0)),
            (Block::new(BlockKind::Heading1, "Premier"), "Premier", Some(32.0)),
            (Block::new(BlockKind::Bullet, "Premier"), "Premier", Some(24.0)),
            (Block::new(BlockKind::Code, "Premier\nSecond"), "Premier", Some(21.0)),
            (Block::new(BlockKind::Callout, "Premier"), "Premier", Some(24.0)),
            (table, "Premier", None),
            (db, "Tableau", None),
            (Block::new_live(LiveKind::Watch), LiveKind::Watch.label(), None),
        ] {
            let (kind, id) = (block.kind, block.id.clone());
            h.state_mut().blocks = vec![block];
            h.run_steps(3);
            let row = row_rect(&h, &id);
            h.hover_at(row.center());
            h.run_steps(3);
            let shown = h
                .query_all_by(|n| {
                    n.value().is_some_and(|v| v.starts_with(first))
                        || n.label().is_some_and(|l| l == first)
                })
                .next()
                .unwrap_or_else(|| panic!("{kind:?}: its first line"))
                .rect();
            // A text field is as tall as its lines: the middle of the first one.
            let want = line.map_or(shown.center().y, |l| shown.top() + l / 2.0);
            let got = handle_middle(h.output()).unwrap_or_else(|| panic!("{kind:?}: no handle"));
            assert!((got - want).abs() < 1.0, "{kind:?}: {got} for {want}");
            if matches!(kind, BlockKind::Paragraph | BlockKind::Heading1 | BlockKind::Bullet) {
                let line = faces::Faces::OURS.line(kind);
                assert!((got - row.top() - line / 2.0).abs() < 0.5, "{kind:?}: it moved");
            }
            h.event(egui::Event::PointerGone);
            h.run_steps(2);
        }
    }

    #[test]
    fn dragging_a_block_down_moves_it() {
        let mut h = harness();
        h.run_steps(3);
        let a = h.state().blocks[0].id.clone();
        let c = h.state().blocks[2].id.clone();
        let from = handle_of(row_rect(&h, &a));
        let to = egui::pos2(from.x + 40.0, row_rect(&h, &c).bottom() + 4.0);
        drag(&mut h, from, to);
        assert_eq!(texts(&h), ["Beta", "Gamma", "Alpha"]);
    }

    #[test]
    fn dragging_a_block_up_moves_it() {
        let mut h = harness();
        h.run_steps(3);
        let a = h.state().blocks[0].id.clone();
        let c = h.state().blocks[2].id.clone();
        let from = handle_of(row_rect(&h, &c));
        let to = egui::pos2(from.x, row_rect(&h, &a).top() + 2.0);
        drag(&mut h, from, to);
        assert_eq!(texts(&h), ["Gamma", "Alpha", "Beta"]);
    }

    #[test]
    fn inline_styles_are_found_without_changing_the_text() {
        let t = "Tapez `/` puis **gras** et *italique* et ~~barré~~";
        let spans = inline_spans(t);
        let styles: Vec<Inline> = spans.iter().map(|s| s.3).collect();
        assert!(styles == [Inline::Code, Inline::Bold, Inline::Italic, Inline::Strike]);
        let faces = faces::Faces::OURS;
        let job = block_job(t, BlockKind::Paragraph, false, false, faces, &tone(false));
        assert_eq!(job.text, t);
    }

    #[test]
    fn slash_table_is_editable_and_grows_in_both_directions() {
        use egui_kittest::kittest::Queryable;

        assert!(
            slash::matches("/table")
                .iter()
                .any(|(item, _)| *item == slash::Item::Block(BlockKind::Table))
        );
        let mut h = harness();
        h.state_mut().blocks = vec![Block::new_table()];
        h.run_steps(2);
        h.get_by_label(crate::tr!("+ Ligne", "+ Row")).click();
        h.run_steps(2);
        assert_eq!(h.state().blocks[0].table.len(), 3);
        h.get_by_label(crate::tr!("+ Colonne", "+ Column")).click();
        h.run_steps(2);
        assert!(h.state().blocks[0].table.iter().all(|row| row.len() == 3));
    }

    #[test]
    fn a_block_moves_with_its_nested_children() {
        let mut h = harness();
        {
            let page = h.state_mut();
            page.blocks
                .insert(1, Block::new(BlockKind::Paragraph, "Alpha child"));
            page.blocks[1].indent = 1;
        }
        h.run_steps(3);
        let a = h.state().blocks[0].id.clone();
        let c = h.state().blocks[3].id.clone();
        let from = handle_of(row_rect(&h, &a));
        let to = egui::pos2(from.x + 40.0, row_rect(&h, &c).bottom() + 4.0);
        drag(&mut h, from, to);
        assert_eq!(texts(&h), ["Beta", "Gamma", "Alpha", "Alpha child"]);
        assert_eq!(h.state().blocks[3].indent, 1);
    }

    #[test]
    fn slash_menu_filters_in_notion_order() {
        use slash::Item;
        let all = slash::matches("/");
        assert_eq!(all.len(), 18);
        assert_eq!(all[0].0, Item::Block(BlockKind::Paragraph));
        assert_eq!(all[13].0, Item::Block(BlockKind::Table));
        assert_eq!(all[14].0, Item::Database(DbView::Table));
        assert_eq!(all[15].0, Item::Database(DbView::Board));
        assert_eq!(all[16].0, Item::Database(DbView::List));
        assert_eq!(all[17].0, Item::Today);
        let l: Vec<Item> = slash::matches("/liste").into_iter().map(|x| x.0).collect();
        let mut want = [
            BlockKind::Bullet,
            BlockKind::Numbered,
            BlockKind::Todo,
            BlockKind::Toggle,
        ]
        .map(Item::Block)
        .to_vec();
        want.push(Item::Database(DbView::List));
        assert_eq!(l, want);
        assert!(slash::matches("/zzz").is_empty());
        for q in ["/kanban", "/kan", "/tableau", "/board"] {
            assert!(
                slash::matches(q)
                    .iter()
                    .any(|x| x.0 == Item::Database(DbView::Board)),
                "{q}"
            );
        }
        for q in ["/base", "/database", "/table"] {
            assert!(
                slash::matches(q)
                    .iter()
                    .any(|x| x.0 == Item::Database(DbView::Table)),
                "{q}"
            );
        }
        for q in ["/date", "/aujourd", "/today"] {
            assert!(slash::matches(q).iter().any(|x| x.0 == Item::Today), "{q}");
        }
    }

    #[test]
    fn slash_database_is_embedded_in_its_block_in_the_selected_view() {
        for view in [DbView::Board, DbView::Table, DbView::List] {
            let mut block = Block::new(BlockKind::Paragraph, "/base");
            let (mut actions, mut insert, mut focus) = (vec![], None, None);
            apply_item(
                &mut block,
                slash::Item::Database(view),
                0,
                "page",
                &mut actions,
                &mut insert,
                &mut focus,
            );
            assert_eq!(block.kind, BlockKind::Database);
            let db = block.database.as_ref().unwrap();
            assert_eq!(db.view, view);
            assert!(db.columns.iter().any(|c| c.kind == ColumnKind::Select));
            assert!(block.text.is_empty());
            assert!(actions.is_empty() && insert.is_none() && focus.is_none());
        }
    }

    #[test]
    fn report_days_open_one_at_a_time() {
        let mut ws = Workspace::default();
        let root = ws.create_page("Rapports des IA", None);
        ws.settings.orch.reports_page = root.clone();
        let d1 = ws.create_page("2026-11-19", Some(root.clone()));
        let d2 = ws.create_page("2026-11-20", Some(root.clone()));
        let other = ws.create_page("Notes", None);
        let sub = ws.create_page("Sous-page", Some(other.clone()));
        assert_eq!(other_report_days(&ws, &d2), std::slice::from_ref(&d1));
        assert_eq!(other_report_days(&ws, &d1), [d2]);
        // In a project's folder: its days fold each other, and the folders too.
        let f1 = ws.create_page("Orchestra", Some(root.clone()));
        let f2 = ws.create_page("École", Some(root.clone()));
        let e1 = ws.create_page("2026-11-19", Some(f1.clone()));
        let e2 = ws.create_page("2026-11-20", Some(f1.clone()));
        let report = ws.create_page("Orchestra · 14:05", Some(e2.clone()));
        assert_eq!(other_report_days(&ws, &e2), std::slice::from_ref(&e1));
        assert!(other_report_days(&ws, &f1).contains(&f2));
        assert!(other_report_days(&ws, &report).is_empty(), "a report folds nothing");
        // Pages outside the reports, and the reports page itself, fold nothing.
        assert!(
            other_report_days(&ws, &other).is_empty()
                && other_report_days(&ws, &sub).is_empty()
                && other_report_days(&ws, &root).is_empty()
        );
    }

    #[test]
    fn slash_today_writes_the_date() {
        let mut b = Block::new(BlockKind::Paragraph, "/date");
        let (mut actions, mut insert, mut focus) = (vec![], None, None);
        apply_item(
            &mut b,
            slash::Item::Today,
            0,
            "p",
            &mut actions,
            &mut insert,
            &mut focus,
        );
        assert!(
            b.text.ends_with(' ')
                && b.text.chars().any(|c| c.is_ascii_digit())
                && !b.text.starts_with('/'),
            "{}",
            b.text
        );
        assert_eq!(b.kind, BlockKind::Paragraph);
        assert!(actions.is_empty() && insert.is_none());
        assert_eq!(focus, Some((b.id.clone(), Some(b.text.chars().count()))));
    }

    #[test]
    fn notion_markdown_shortcuts() {
        assert_eq!(
            markdown_shortcut("> x").map(|x| x.0),
            Some(BlockKind::Toggle)
        );
        assert_eq!(
            markdown_shortcut("\" x").map(|x| x.0),
            Some(BlockKind::Quote)
        );
        assert_eq!(
            markdown_shortcut("## x").map(|x| x.0),
            Some(BlockKind::Heading2)
        );
    }

    /// A page being written: the caret starts in the first block, at `at`, and goes where the
    /// blocks ask, as in the window.
    fn writing(lines: &[&str], at: usize) -> Harness<'static, Page> {
        let mut page = Page::new("Test", None);
        page.blocks = lines
            .iter()
            .map(|l| Block::new(BlockKind::Paragraph, *l))
            .collect();
        let mut focus = Some((page.blocks[0].id.clone(), Some(at)));
        let mut new_col = (String::new(), ColumnKind::Text);
        let mut histories = crate::undo::Histories::default();
        let mut h = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
            move |ui, page: &mut Page| {
                if !fonts_ready(ui) {
                    return;
                }
                if let Some(back) = blocks::undo::asked(ui.ctx(), page) {
                    blocks::undo::go(ui.ctx(), page, &mut histories, back, &mut focus);
                }
                histories.begin(page);
                let (asked, used) = blocks_view(
                    ui,
                    page,
                    &HashMap::new(),
                    &HashSet::new(),
                    focus.as_ref(),
                    &mut new_col,
                    &mut vec![],
                    &[],
                    BLOCK_GUTTER,
                );
                if used {
                    focus = None;
                }
                if asked.is_some() {
                    focus = asked;
                }
                histories.end(Some(page), Instant::now());
            },
            page,
        );
        h.ctx
            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        h.run_steps(3);
        h
    }

    fn press(h: &mut Harness<Page>, key: egui::Key) {
        h.key_press(key);
        h.run_steps(3);
    }

    fn write(h: &mut Harness<Page>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(3);
    }

    fn kinds(h: &Harness<Page>) -> Vec<BlockKind> {
        h.state().blocks.iter().map(|b| b.kind).collect()
    }

    #[test]
    fn enter_tab_and_arrows_split_nest_and_change_block() {
        let mut h = writing(&["Alpha", "Beta"], 2);
        press(&mut h, Key::Enter);
        assert_eq!(texts(&h), ["Al", "pha", "Beta"]);
        // One level under the block above, no more.
        press(&mut h, Key::Tab);
        press(&mut h, Key::Tab);
        assert_eq!(h.state().blocks[1].indent, 1);
        press(&mut h, Key::ArrowUp);
        write(&mut h, "X");
        press(&mut h, Key::ArrowDown);
        write(&mut h, "Y");
        assert_eq!(texts(&h), ["AlX", "Ypha", "Beta"]);
    }

    #[test]
    fn shift_tab_takes_the_nesting_of_tab_back() {
        let untab = |h: &mut Harness<Page>| {
            h.key_press_modifiers(egui::Modifiers::SHIFT, Key::Tab);
            h.run_steps(3);
        };
        let mut h = writing(&["Alpha", "Beta"], 2);
        press(&mut h, Key::Enter);
        press(&mut h, Key::Tab);
        assert_eq!(h.state().blocks[1].indent, 1);
        untab(&mut h);
        assert_eq!(h.state().blocks[1].indent, 0);
        untab(&mut h);
        assert_eq!(h.state().blocks[1].indent, 0);
        // The block keeps the keyboard.
        write(&mut h, "X");
        assert_eq!(texts(&h), ["Al", "Xpha", "Beta"]);
    }

    #[test]
    fn a_list_goes_on_with_enter_and_ends_on_an_empty_line() {
        use BlockKind::{Bullet, Divider, Paragraph};
        let mut h = writing(&[""], 0);
        write(&mut h, "- ");
        write(&mut h, "un");
        press(&mut h, Key::Enter);
        assert_eq!((texts(&h), kinds(&h)), (vec!["un".into(), "".into()], vec![Bullet; 2]));
        press(&mut h, Key::Enter);
        assert_eq!(kinds(&h), [Bullet, Paragraph]);
        // ⌫ in an empty line removes it and goes back to the end of the one above.
        press(&mut h, Key::Backspace);
        write(&mut h, "!");
        assert_eq!(texts(&h), ["un!"]);
        press(&mut h, Key::Enter);
        press(&mut h, Key::Backspace);
        write(&mut h, "---");
        write(&mut h, "suite");
        assert_eq!(kinds(&h), [Bullet, Divider, Paragraph]);
        assert_eq!(texts(&h), ["un!", "", "suite"]);
    }

    #[test]
    fn the_slash_menu_is_driven_by_the_keyboard() {
        let mut h = writing(&[""], 0);
        write(&mut h, "/");
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::ArrowUp);
        press(&mut h, Key::Enter);
        let second = slash::matches("/")[1].0;
        assert_eq!(slash::Item::Block(h.state().blocks[0].kind), second);
        assert_eq!(texts(&h), [""]);
        // Closed with Échap: Enter doesn't pick anything any more.
        let mut h = writing(&[""], 0);
        write(&mut h, "/code");
        press(&mut h, Key::Escape);
        press(&mut h, Key::Enter);
        assert_eq!(texts(&h), ["/code"]);
        assert_eq!(kinds(&h), [BlockKind::Paragraph]);
    }

    #[test]
    fn the_handle_menu_turns_highlights_duplicates_and_deletes() {
        use egui_kittest::kittest::Queryable;
        let mut h = writing(&["Alpha", "Beta"], 0);
        let turn = format!("Transformer en : {}", BlockKind::Paragraph.label());
        for path in [
            &[turn.as_str(), BlockKind::Quote.label()][..],
            &["Surligner", HighlightColor::Green.label()],
            &["Dupliquer"],
            &["Supprimer"],
        ] {
            let handle = handle_of(row_rect(&h, &h.state().blocks[0].id.clone()));
            h.hover_at(handle);
            h.run_steps(2);
            h.drag_at(handle);
            h.run_steps(1);
            h.drop_at(handle);
            h.run_steps(3);
            for label in path {
                h.get_by_label(label).click();
                // Two quick clicks would make a double one.
                h.run_steps(24);
            }
            if path == ["Dupliquer"] {
                assert_eq!(texts(&h), ["Alpha", "Alpha", "Beta"]);
            }
        }
        assert_eq!(texts(&h), ["Alpha", "Beta"]);
        assert_eq!(kinds(&h), [BlockKind::Quote, BlockKind::Paragraph]);
        assert_eq!(h.state().blocks[0].highlight, Some(HighlightColor::Green));
    }

    /// Opens a block's menu from its handle, then clicks these rows.
    fn from_the_handle(h: &mut Harness<Page>, block: usize, path: &[&str]) {
        use egui_kittest::kittest::Queryable;
        let handle = handle_of(row_rect(h, &h.state().blocks[block].id.clone()));
        h.hover_at(handle);
        h.run_steps(2);
        h.drag_at(handle);
        h.run_steps(1);
        h.drop_at(handle);
        h.run_steps(3);
        for label in path {
            h.get_by_label(label).click();
            h.run_steps(24);
        }
    }

    /// The characters each colour covers in a block.
    fn coloured(h: &Harness<Page>, block: usize) -> Vec<(String, HighlightColor)> {
        let b = &h.state().blocks[block];
        let text = |a: usize, z: usize| b.text.chars().skip(a).take(z - a).collect();
        b.colours().iter().map(|p| (text(p.start, p.end), p.color)).collect()
    }

    /// Only the selected word is coloured; the colour follows what is typed around it, and
    /// comes back with the word when its deletion is undone.
    #[test]
    fn highlighting_a_selection_colours_these_letters_only() {
        let mut h = writing(&["un deux trois", "Beta"], 3);
        for _ in 0..4 {
            h.key_press_modifiers(egui::Modifiers::SHIFT, Key::ArrowRight);
            h.run_steps(2);
        }
        let green = HighlightColor::Green;
        from_the_handle(&mut h, 0, &["Surligner la sélection", green.label()]);
        assert_eq!(coloured(&h, 0), [("deux".to_string(), green)]);

        // Back in the text, at its start: typed before the word.
        let text = row_rect(&h, &h.state().blocks[0].id.clone());
        let start = egui::pos2(text.left() + BLOCK_GUTTER + 6.0, text.center().y);
        h.drag_at(start);
        h.run_steps(1);
        h.drop_at(start);
        h.run_steps(3);
        press(&mut h, Key::Home);
        write(&mut h, "Eh, ");
        assert_eq!(texts(&h)[0], "Eh, un deux trois");
        assert_eq!(coloured(&h, 0), [("deux".to_string(), green)]);

        // The whole text deleted, then brought back.
        h.run_steps(120);
        h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        h.run_steps(2);
        press(&mut h, Key::Delete);
        assert_eq!((texts(&h)[0].as_str(), coloured(&h, 0).len()), ("", 0));
        h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(texts(&h)[0], "Eh, un deux trois");
        assert_eq!(coloured(&h, 0), [("deux".to_string(), green)]);

        // Enter in the middle of the word: each half keeps its colour.
        press(&mut h, Key::Home);
        for _ in 0..9 {
            press(&mut h, Key::ArrowRight);
        }
        press(&mut h, Key::Enter);
        assert_eq!(texts(&h)[..2], ["Eh, un de", "ux trois"]);
        assert_eq!(coloured(&h, 0), [("de".to_string(), green)]);
        assert_eq!(coloured(&h, 1), [("ux".to_string(), green)]);
    }

    /// A selection left in a text that is no longer being written doesn't count: the menu
    /// then colours the whole text.
    #[test]
    fn an_old_selection_is_not_what_gets_highlighted() {
        let mut h = writing(&["un deux", "Beta"], 0);
        h.key_press_modifiers(egui::Modifiers::SHIFT, Key::ArrowRight);
        h.run_steps(2);
        let beta = row_rect(&h, &h.state().blocks[1].id.clone());
        let p = egui::pos2(beta.left() + BLOCK_GUTTER + 6.0, beta.center().y);
        h.drag_at(p);
        h.run_steps(1);
        h.drop_at(p);
        h.run_steps(24);
        let pink = HighlightColor::Pink;
        from_the_handle(&mut h, 0, &["Surligner", pink.label()]);
        assert_eq!(coloured(&h, 0), [("un deux".to_string(), pink)]);
        assert_eq!(h.state().blocks[0].highlight, Some(pink));
    }

    #[test]
    fn dropping_in_place_changes_nothing() {
        let mut h = harness();
        h.run_steps(3);
        let b = h.state().blocks[1].id.clone();
        let from = handle_of(row_rect(&h, &b));
        drag(&mut h, from, from + egui::vec2(30.0, 2.0));
        assert_eq!(texts(&h), ["Alpha", "Beta", "Gamma"]);
    }
}
