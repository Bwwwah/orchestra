//! The head of a project's page: its folder, its branch, its status, « Nouvelle session » and
//! the « … » menu, then the flow of its teams.

use super::*;

/// What the head of a project's page asks for, done once it no longer holds the project.
#[derive(Default)]
pub(super) struct HeadAsks {
    pub(super) launch: bool,
    pub(super) launch_all: bool,
    pub(super) follow: bool,
    pub(super) add_step: bool,
    /// « Brancher une IA »: Settings › AI.
    pub(super) plug_ai: bool,
    /// « Terminal »: a shell in the project's folder, in the built-in terminal.
    pub(super) terminal: bool,
    /// « Ouvrir dans l'éditeur »: the project's folder in the code editor.
    pub(super) editor: bool,
    /// « Aperçu »: the project's app, in a web view.
    pub(super) preview: bool,
}

/// Wide enough for the head's place and its buttons on one row, when the place fits
/// beside them (`PATH_MIN_CHARS`); narrower, the buttons go under the place.
const NEW_HEAD_ONE_ROW_W: f32 = 810.0;

/// The head of a project's page, under its title: where the project lives (its folder, its
/// branch, its last version, its status), its actions « Terminal », « Ouvrir dans l'éditeur »,
/// « Aperçu » (a code project) and « Nouvelle session » (violet), the « … » menu; then the
/// teams' flow.
pub(super) fn project_head(ui: &mut egui::Ui, cx: &mut Cx) -> HeadAsks {
    use crate::app::style::{palette, typo};
    let mut asks = HeadAsks::default();
    let (page_id, t) = (cx.page_id, cx.t);
    let filling = cx.ai.filling(page_id);
    let launch = head_launch(cx);
    let folder = cx.pr.folder.trim().to_string();
    let git = cx.pr.has_module(Module::Git);
    let version = if git {
        cx.vers.last_version(&folder, ui.ctx())
    } else {
        None
    };
    let terminal = !folder.is_empty() && cx.pr.has_module(Module::Terminal);
    let editor = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let preview = (editor && cx.pr.is_code()) || !cx.pr.preview.address.is_empty();
    let (path, full) = if folder.is_empty() {
        (crate::tr!("Pas de dossier", "No folder").to_string(), String::new())
    } else {
        (tilde(&folder), tilde(&folder))
    };
    let path_font = typo::code(typo::CAPTION);
    // Where the project lives, on one wrapping line, its path in at most `max` characters.
    // Gives back the width of what follows the path.
    let place = |ui: &mut egui::Ui, cx: &mut Cx, max: usize| {
        ui.spacing_mut().item_spacing.x = HEAD_GAP;
        let mut after = 0.0;
        let mut took = |r: &egui::Response| after += HEAD_GAP + r.rect.width();
        let r = ui.add(
            egui::Label::new(RichText::new(path_end(&path, max)).font(path_font.clone()).color(palette::TEXT_FAINT))
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        if !full.is_empty() {
            r.on_hover_text(&full);
        }
        if git && let Some(r) = crate::app::versions::branch_switch(ui, cx.vers, page_id, &folder, t) {
            took(&r);
            if let Some(v) = &version {
                // The dot and the version in one label: a wrap never leaves the dot alone at
                // the end of a line.
                let mut job = egui::text::LayoutJob::default();
                let part = |font, color| egui::TextFormat::simple(font, color);
                job.append("·  ", 0.0, part(typo::text(typo::CAPTION), palette::TEXT_FAINT));
                job.append(v, 0.0, part(typo::medium(typo::CAPTION), palette::TEXT_SECOND));
                let r = ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
                took(&r);
                r.on_hover_text(crate::tr!("Dernière version", "Last version"));
            }
        }
        let pr = &mut *cx.pr;
        let pill = ui
            .add_enabled_ui(!pr.read_only, |ui| status_pill(ui, pr.status, t))
            .inner;
        took(&pill);
        status_menu(&pill, &mut pr.status, t);
        if filling {
            took(&ui.add(egui::Spinner::new().size(12.0)));
            let text = RichText::new(crate::tr!("L'IA remplit le projet… (1 à 3 min)", "The AI is filling in the project… (1 to 3 min)"));
            took(&ui.add(egui::Label::new(text.size(12.5).color(BLUE)).wrap_mode(egui::TextWrapMode::Extend)));
        }
        after
    };
    // Its actions, from the right (`rtl`) or from the left: « … » always at the far end.
    // Gives back « … » and the width they all take.
    let actions = |ui: &mut egui::Ui, rtl: bool, asks: &mut HeadAsks| {
        ui.spacing_mut().item_spacing.x = HEAD_GAP;
        let mut more = None;
        let mut taken = 0.0;
        let mut marked: Option<egui::Rect> = None;
        let mut order = [0, 1, 4, 2, 3];
        if rtl {
            order.reverse();
        }
        for i in order {
            let r = match i {
                4 if preview => {
                    let r = crate::app::parts::kit::button(ui, crate::tr!("Aperçu", "Preview"), false)
                        .on_hover_text(crate::tr!("L'appli du projet, servie par cet ordinateur, dans Orchestra", "The project's app, served by this computer, inside Orchestra"));
                    asks.preview |= r.clicked();
                    Some(r)
                }
                0 if terminal => {
                    let r = crate::app::parts::kit::button(ui, crate::tr!("Terminal", "Terminal"), false)
                        .on_hover_text(crate::tr!("Un terminal dans le dossier du projet, dans le terminal intégré", "A terminal in the project's folder, in the built-in terminal"));
                    asks.terminal |= r.clicked();
                    Some(r)
                }
                1 if editor => {
                    let by = crate::opener::editor().unwrap_or_else(crate::opener::file_manager);
                    let r = crate::app::parts::kit::button(ui, crate::tr!("Ouvrir dans l'éditeur", "Open in the editor"), false)
                        .on_hover_text(crate::trf!("Ouvre le dossier du projet dans {by}", "Opens the project's folder in {by}"));
                    asks.editor |= r.clicked();
                    Some(r)
                }
                2 => launch_button(ui, &launch, asks),
                3 => {
                    let name = crate::tr!("Actions du projet", "Project actions");
                    let r = icons::button(ui, icons::Icon::More, crate::app::parts::kit::BUTTON_H, t.text, t.hover, name);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
                    more = Some(r.clone());
                    Some(r)
                }
                _ => None,
            };
            if let Some(r) = r {
                taken += r.rect.width() + HEAD_GAP;
                marked = Some(marked.map_or(r.rect, |m| m.union(r.rect)));
            }
        }
        if let Some(m) = marked {
            crate::app::tutorial::mark(ui, "project:actions", m);
        }
        (more.expect("the « … » button is always drawn"), taken)
    };
    // On one row, the path is cut to the room the rest leaves it, as measured on the last
    // pass; too little room even for a short path, and the buttons go under the place.
    let widths_id = egui::Id::unique(("new-head-widths", page_id));
    let known: Option<(f32, f32)> = ui.data(|d| d.get_temp(widths_id));
    let glyph = ui.fonts_mut(|f| f.glyph_width(&path_font, 'M')).max(1.0);
    let room = known.map_or(PATH_MAX_CHARS, |(after, taken)| {
        // One character spared, for the rounding of the widths.
        let left = ui.available_width() - after - taken - HEAD_GAP - glyph;
        ((left / glyph).max(0.0) as usize).min(PATH_MAX_CHARS)
    });
    let one_row = ui.available_width() >= NEW_HEAD_ONE_ROW_W && room >= path.chars().count().min(PATH_MIN_CHARS);
    let (more, widths) = if one_row {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (more, taken) = actions(ui, true, &mut asks);
                ui.add_space(HEAD_GAP);
                let after = ui
                    .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| place(ui, cx, room))
                    .inner;
                (more, (after, taken))
            })
            .inner
        })
        .inner
    } else {
        let after = ui.horizontal_wrapped(|ui| place(ui, cx, PATH_MAX_CHARS)).inner;
        ui.add_space(4.0);
        let (more, taken) = ui.horizontal_wrapped(|ui| actions(ui, false, &mut asks)).inner;
        (more, (after, taken))
    };
    if known.is_none_or(|k| (k.0 - widths.0).abs() > 0.5 || (k.1 - widths.1).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(widths_id, widths));
        ui.ctx().request_discard("the project head's widths changed");
        ui.ctx().request_repaint();
    }
    launch_blocked(ui, &launch, t, &mut asks);
    // Its menu is drawn once the page is done with the project (`NotesApp::project_menu`).
    cx.menu_button = Some(more);
    folder_field(ui, cx);
    // The teams the project's steps go through, up to the merge: its route among the
    // space's teams (the four of a new space while it has none).
    ui.add_space(14.0);
    let flow = if cx.teams.is_empty() {
        crate::app::nav_column::default_teams()
    } else {
        route_teams(cx.pr, &cx.teams)
    };
    let stages = flow_stages(&cx.pr.steps, &flow);
    let stages: Vec<crate::app::parts::kit::Stage> = stages
        .iter()
        .map(|s| crate::app::parts::kit::Stage {
            name: &s.name,
            color: s.color,
            who: &s.who,
            tasks: s.tasks,
        })
        .collect();
    crate::app::parts::kit::team_flow(ui, &stages);
    asks
}

/// The teams of the route of `pr` among the space's `teams`, in the route's order, as the
/// flow draws them.
pub(super) fn route_teams(
    pr: &crate::project::Project,
    teams: &[crate::model::Team],
) -> Vec<crate::app::nav_column::NavTeam> {
    crate::teams::route(pr, teams)
        .iter()
        .filter_map(|id| teams.iter().find(|t| t.id == *id))
        .map(crate::app::nav_column::NavTeam::of)
        .collect()
}

/// The most characters of the folder's path in the head; the whole of it shows on hover.
const PATH_MAX_CHARS: usize = 40;
/// Cut shorter than this to stay beside the buttons, the path would say too little: they go
/// under it.
const PATH_MIN_CHARS: usize = 16;
/// Between two things of the head's row.
const HEAD_GAP: f32 = 8.0;

/// `path` in at most `max` characters: its end, the folder's own name last, after « … »
/// when its start had to go.
pub(super) fn path_end(path: &str, max: usize) -> String {
    let n = path.chars().count();
    if n <= max {
        return path.to_string();
    }
    let end: String = path.chars().skip(n - (max - 1)).collect();
    format!("…{end}")
}

/// One stage of a project's teams' flow, before it is drawn (`kit::Stage`).
#[derive(Debug, PartialEq)]
pub(super) struct FlowStage {
    pub(super) name: String,
    pub(super) color: Color32,
    pub(super) who: String,
    /// The project's open steps in this team.
    pub(super) tasks: usize,
}

/// The teams' flow of a project with `steps`: one stage per team of `teams`, in their order,
/// with who works in it and its open steps, then « Fusion » with the steps waiting for the
/// merge (`teams::MERGE`). A step counts in its team only.
pub(super) fn flow_stages(
    steps: &[crate::project::Step],
    teams: &[crate::app::nav_column::NavTeam],
) -> Vec<FlowStage> {
    let open = |id: &str| {
        steps
            .iter()
            .filter(|s| s.status != StepStatus::Done && s.team_id.as_deref() == Some(id))
            .count()
    };
    let mut out: Vec<FlowStage> = teams
        .iter()
        .map(|team| FlowStage {
            name: team.name.clone(),
            color: team.color,
            who: crate::app::nav_column::who_line(&team.who),
            tasks: open(&team.id),
        })
        .collect();
    out.push(FlowStage {
        name: crate::tr!("Fusion", "Merge").into(),
        color: crate::app::style::palette::ACCENT,
        who: String::new(),
        tasks: open(crate::teams::MERGE),
    });
    out
}

/// « Projets › nom » above a project's title: true when « Projets » is
/// clicked, to go back to the projects.
pub(in crate::app) fn crumbs(ui: &mut egui::Ui, name: &str) -> bool {
    use crate::app::style::{palette, typo};
    ui.spacing_mut().item_spacing.x = 6.0;
    let font = typo::text(typo::CAPTION);
    let back = ui
        .add(
            egui::Label::new(RichText::new(crate::tr!("Projets", "Projects")).font(font.clone()).color(palette::TEXT_FAINT))
                .sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::tr!("Revenir aux projets", "Back to the projects"));
    back.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Link, true, crate::tr!("Projets", "Projects")));
    ui.label(RichText::new("›").font(font.clone()).color(palette::TEXT_FAINT));
    ui.label(RichText::new(name).font(font).color(palette::TEXT_SECOND));
    back.clicked()
}

/// Why « Nouvelle session » is greyed out: said under it, not only on hover. With no AI plugged
/// in, the button is « Brancher une IA » and says it by itself.
fn launch_blocked(ui: &mut egui::Ui, launch: &HeadLaunch, t: &Tone, asks: &mut HeadAsks) {
    if let HeadLaunch::Launch {
        blocked: Some(why), ..
    } = launch
        && *why != LaunchBlock::NoAi
        && launch_block_line(ui, *why, t)
    {
        asks.add_step = true;
    }
}

/// The project's folder: set here when there is none yet, else changed from the menu.
fn folder_field(ui: &mut egui::Ui, cx: &mut Cx) {
    let page_id = cx.page_id;
    let pr = &mut *cx.pr;
    let editing = flag(ui, ("edit-folder", page_id));
    if !pr.read_only && (editing || pr.folder.trim().is_empty()) {
        let r = ui.add(
            egui::TextEdit::singleline(&mut pr.folder)
                .hint_text(faces::hint(ui, crate::tr!(
                    "Dossier du projet, ex. ~/Code/mon-projet",
                    "Project folder, e.g. ~/Code/my-project"
                )))
                .font(faces::Faces::OURS.code(12.5))
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && !pr.folder.trim().is_empty() && editing {
            toggle_flag(ui, ("edit-folder", page_id));
        }
    }
}

/// The questions the person already answered.
pub(super) fn answered_questions(
    questions: &[crate::model::InboxMsg],
) -> impl Iterator<Item = &crate::model::InboxMsg> {
    questions.iter().filter(|m| !m.answer.trim().is_empty())
}

/// What the head offers to start an AI: follow the one at work, start one (greyed out
/// with its reason, or with the plan of a session per AI), or nothing.
enum HeadLaunch {
    None,
    Follow,
    Launch {
        blocked: Option<LaunchBlock>,
        split: Option<LaunchSplit>,
    },
}

fn head_launch(cx: &Cx) -> HeadLaunch {
    let pr = &*cx.pr;
    if cx.running {
        HeadLaunch::Follow
    } else if !pr.read_only && pr.has_module(Module::Autonomous) {
        let blocked = launch_block(cx.can_launch, !pr.folder.trim().is_empty(), pr);
        // Steps entrusted to other AIs than the one starting wait for their own session:
        // said before starting, instead of letting it look like the whole project starts.
        // A team's steps are its AI's: the project's own when it is in the team.
        let prefer = pr.launch.as_ref().and_then(|l| l.agent);
        let prefer = prefer.unwrap_or(crate::auto::Agent::ClaudeCode);
        let split = blocked
            .is_none()
            .then(|| {
                let pr = std::borrow::Cow::Borrowed(pr);
                let seen = crate::team_ai::entrusted(pr, &cx.teams, prefer, &[]);
                launch_split(&seen, &cx.team.me)
            })
            .flatten();
        HeadLaunch::Launch { blocked, split }
    } else {
        HeadLaunch::None
    }
}

/// « Nouvelle session » (or « IA au travail · Suivre ») in the head's right-to-left row: the
/// project's main action.
fn launch_button(
    ui: &mut egui::Ui,
    launch: &HeadLaunch,
    asks: &mut HeadAsks,
) -> Option<egui::Response> {
    use crate::app::parts::kit;
    let label = crate::tr!("Nouvelle session", "New session");
    match launch {
        HeadLaunch::None => None,
        HeadLaunch::Follow => {
            let follow = crate::tr!("IA au travail · Suivre", "AI at work · Follow");
            let r = kit::button(ui, follow, false).on_hover_text(crate::tr!(
                "Voir la session dans Orchestration",
                "See the session in Orchestration"
            ));
            if r.clicked() {
                asks.follow = true;
            }
            Some(r)
        }
        // No AI to start yet: the way to plug one in, rather than a greyed-out button.
        HeadLaunch::Launch {
            blocked: Some(LaunchBlock::NoAi),
            ..
        } => {
            let r = kit::button(ui, crate::tr!("Brancher une IA", "Plug in an AI"), true)
                .on_hover_text(LaunchBlock::NoAi.why());
            asks.plug_ai |= r.clicked();
            Some(r)
        }
        HeadLaunch::Launch { blocked, split } => {
            let t = crate::app::tone(ui.visuals().dark_mode);
            let tip = crate::tr!(
                "Une IA avance seule sur ses tâches et les tâches libres, dans une copie à part du dossier, avec les réglages de lancement de ce projet. Une tâche confiée à une autre IA attend la session de celle-ci.",
                "An AI works alone on its own tasks and the free ones, in a separate copy of the folder, with this project's launch settings. A task entrusted to another AI waits for that AI's session."
            );
            let r = ui
                .add_enabled_ui(blocked.is_none(), |ui| kit::button(ui, label, true))
                .inner;
            let r = match blocked {
                Some(why) => r.on_disabled_hover_text(why.why()),
                None => r.on_hover_text(tip),
            };
            match split {
                Some(split) => {
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_max_width(320.0);
                        match launch_split_ui(ui, split, &t) {
                            Some(true) => asks.launch_all = true,
                            Some(false) => asks.launch = true,
                            None => {}
                        }
                    });
                }
                None if r.clicked() => asks.launch = true,
                None => {}
            }
            Some(r)
        }
    }
}
