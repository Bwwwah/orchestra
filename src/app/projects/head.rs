//! The head of a project's page: its branch, its status, « Lancer une IA » and the « … » menu,
//! then the questions waiting for the person.

use super::*;

/// What the head of a project's page asks for, done once it no longer holds the project.
#[derive(Default)]
pub(super) struct HeadAsks {
    pub(super) launch: bool,
    pub(super) launch_all: bool,
    pub(super) follow: bool,
    pub(super) settings: bool,
    pub(super) add_step: bool,
    /// The « Skills » submenu is open: the skills of Orchestra are read (again if old).
    pub(super) read_skills: bool,
    /// A skill of Orchestra (its folder) ticked (true) or unticked in « Skills ».
    pub(super) switch_skill: Option<(std::path::PathBuf, bool)>,
    /// « Gérer les skills… »: Settings › AI › Skills.
    pub(super) show_skills: bool,
    /// « Brancher une IA »: Settings › AI.
    pub(super) plug_ai: bool,
    /// « Terminal » (new interface): a shell in the project's folder, in the built-in terminal.
    pub(super) terminal: bool,
    /// « Ouvrir dans l'éditeur » (new interface): the project's folder in the code editor.
    pub(super) editor: bool,
    /// « Aperçu » (new interface): the project's app, in a web view.
    pub(super) preview: bool,
}

/// « Skills ▸ » in the « … » menu of a project's page: each skill of Orchestra, ticked when it
/// is switched on for this project only; a click switches it on or off here. `skills` None:
/// not read yet (asked through `asks`).
fn skills_menu(
    ui: &mut egui::Ui,
    skills: Option<&crate::app::skills_ui::ProjectSkills>,
    t: &Tone,
    asks: &mut HeadAsks,
) {
    use crate::app::skills_ui::ProjectSkills;
    let r = ui.menu_button("Skills", |ui| {
        const W: f32 = 300.0;
        ui.set_width(W);
        asks.read_skills = true;
        // Left-aligned: the menu's justified layout would stretch the words apart.
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.tertiary)).wrap());
            });
        };
        match skills {
            None => {
                ui.add(egui::Spinner::new().size(12.0));
                ui.ctx().request_repaint();
            }
            Some(ProjectSkills::NoFolder) => note(
                ui,
                crate::tr!(
                    "Le dossier du projet n'est pas sur cet ordinateur : un skill ne peut pas y être activé.",
                    "The project's folder isn't on this computer: a skill can't be switched on in it."
                ),
            ),
            Some(ProjectSkills::List(list)) if list.is_empty() => note(
                ui,
                crate::tr!(
                    "Aucun skill dans Orchestra pour l'instant.",
                    "No skill in Orchestra yet."
                ),
            ),
            Some(ProjectSkills::List(list)) => {
                note(
                    ui,
                    crate::tr!(
                        "Coché : activé pour ce projet. Les IA le lisent à leur prochaine session.",
                        "Ticked: switched on for this project. The AIs read it from their next session."
                    ),
                );
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for s in list {
                        let detail = if s.danger && !s.on {
                            crate::tr!("bloqué", "blocked")
                        } else if s.global {
                            crate::tr!("aussi tous les projets", "also all projects")
                        } else {
                            ""
                        };
                        let mut name = format!("Skill « {} »", s.name);
                        if !detail.is_empty() {
                            name = format!("{name} · {detail}");
                        }
                        let mut row = crate::app::conversation::menu_row(ui, &s.name, detail, &name, s.on, W, t);
                        if s.danger && !s.on {
                            row = row.on_hover_text(crate::tr!(
                                "La vérification de sécurité y a trouvé un danger : vous confirmerez dans Paramètres › Skills.",
                                "The security check found a danger in it: you confirm in Settings › Skills."
                            ));
                        } else if s.global {
                            row = row.on_hover_text(crate::tr!(
                                "Déjà activé pour tous les projets : les IA le lisent aussi dans celui-ci.",
                                "Already switched on for all projects: the AIs read it in this one too."
                            ));
                        }
                        if row.clicked() {
                            asks.switch_skill = Some((s.dir.clone(), !s.on));
                            ui.close();
                        }
                    }
                });
            }
        }
        ui.separator();
        if ui.button(crate::tr!("Gérer les skills…", "Manage skills…")).clicked() {
            asks.show_skills = true;
            ui.close();
        }
    });
    r.response.on_hover_text(crate::tr!(
        "Activer un skill de Paramètres › Skills pour ce projet seulement.",
        "Switch on a skill of Settings › Skills for this project only."
    ));
}

/// The head of a project's page, under its title: the folder's Git branch (click to work
/// on another one), the status as a discreet pill beside it, and the « … » menu of the project's actions (`head_menu`).
/// The folder's field shows under it while there is none, or while it is being changed.
pub(super) fn project_head(ui: &mut egui::Ui, cx: &mut Cx) -> HeadAsks {
    let mut asks = HeadAsks::default();
    let (page_id, t) = (cx.page_id, cx.t);
    let filling = cx.ai.filling(page_id);
    let launch = head_launch(cx);
    // The page's one main button: a question is answered in its field, with an arrow.
    let kind = crate::app::style::Kind::Primary;
    let more = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // The pills' padding only shows under the pointer: their content lines up with
            // the page's text.
            ui.add_space(-6.0);
            let pr = &mut *cx.pr;
            if pr.has_module(Module::Git) {
                let folder = pr.folder.clone();
                crate::app::versions::branch_switch(ui, cx.vers, page_id, &folder, t);
            }
            let pill = ui
                .add_enabled_ui(!pr.read_only, |ui| status_pill(ui, pr.status, t))
                .inner;
            status_menu(&pill, &mut pr.status, t);
            // Asked from the menu, and long: said here while it runs.
            if filling {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(RichText::new(crate::tr!("L'IA remplit le projet… (1 à 3 min)", "The AI is filling in the project… (1 to 3 min)")).size(12.5).color(BLUE));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = crate::tr!("Actions du projet", "Project actions");
                let more = icons::button(ui, icons::Icon::More, 28.0, t.text, t.hover, name);
                more.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
                let mut marked = more.rect;
                if let Some(r) = launch_button(ui, &launch, kind, false, &mut asks) {
                    marked = marked.union(r.rect);
                }
                crate::app::tutorial::mark(ui, "project:actions", marked);
                more
            })
            .inner
        })
        .inner;
    head_tail(ui, cx, &more, launch, filling, &mut asks);
    asks
}

/// Wide enough for the new head's place and its buttons on one row, when the place fits
/// beside them (`PATH_MIN_CHARS`); narrower, the buttons go under the place.
const NEW_HEAD_ONE_ROW_W: f32 = 810.0;

/// The new interface's head of a project's page (`Settings::new_ui`), under its title: where
/// the project lives (its folder, its branch, its last version, its status), its actions
/// « Terminal », « Ouvrir dans l'éditeur », « Aperçu » (a code project) and « Nouvelle
/// session » (violet, the old « Lancer une IA »), the « … » menu; then the teams' flow.
pub(super) fn new_project_head(ui: &mut egui::Ui, cx: &mut Cx) -> HeadAsks {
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
                2 => launch_button(ui, &launch, crate::app::style::Kind::Primary, true, asks),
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
    head_tail(ui, cx, &more, launch, filling, &mut asks);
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
    ui.horizontal_wrapped(|ui| {
        crate::app::parts::kit::team_flow(ui, &stages);
        if !cx.teams.is_empty() && !cx.pr.read_only {
            ui.add_space(12.0);
            route_menu(ui, cx.pr, &cx.teams);
        }
    });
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

/// « Régler le parcours »: a box per team of the space, ticked when the project's steps go
/// through it (the last one can't be taken out), and what the route does.
fn route_menu(ui: &mut egui::Ui, pr: &mut crate::project::Project, teams: &[crate::model::Team]) {
    use crate::app::style::{palette, typo};
    let label = crate::tr!("Régler le parcours", "Set the route");
    ui.menu_button(RichText::new(label).font(typo::medium(typo::CAPTION)).color(palette::TEXT_SECOND), |ui| {
        ui.set_min_width(260.0);
        ui.set_max_width(320.0);
        ui.label(
            RichText::new(crate::tr!(
                "Quand une équipe finit une étape, l'étape passe à l'équipe suivante du parcours. Après la dernière, elle attend la fusion sur main, que seul le manager fait.",
                "When a team finishes a step, the step goes to the next team of the route. After the last one, it waits for the merge on main, which only the manager does."
            ))
            .font(typo::text(typo::CAPTION))
            .color(palette::TEXT_FAINT),
        );
        ui.add_space(4.0);
        let route = crate::teams::route(pr, teams);
        for t in teams {
            let mut on = route.contains(&t.id);
            let last = on && route.len() == 1;
            let r = ui.add_enabled(!last, egui::Checkbox::new(&mut on, &t.name));
            let r = if last {
                r.on_disabled_hover_text(crate::tr!(
                    "Le parcours garde au moins une équipe.",
                    "The route keeps at least one team."
                ))
            } else {
                r
            };
            if r.changed() {
                crate::teams::toggle_in_route(pr, teams, &t.id);
            }
        }
    });
}

/// The most characters of the folder's path in the new head; the whole of it shows on hover.
const PATH_MAX_CHARS: usize = 40;
/// Cut shorter than this to stay beside the buttons, the path would say too little: they go
/// under it.
const PATH_MIN_CHARS: usize = 16;
/// Between two things of the new head's row.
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

/// « Projets › nom » above a project's title (new interface): true when « Projets » is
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

/// What follows both heads: why the start is greyed out, the « … » menu under `more`, the
/// code review, and the folder's field while there is none or while it is being changed.
fn head_tail(
    ui: &mut egui::Ui,
    cx: &mut Cx,
    more: &egui::Response,
    launch: HeadLaunch,
    filling: bool,
    asks: &mut HeadAsks,
) {
    let (page_id, t) = (cx.page_id, cx.t);
    // Why « Lancer une IA » is greyed out: said under it, not only on hover. With no AI
    // plugged in, the button is « Brancher une IA » and says it by itself.
    if let HeadLaunch::Launch {
        blocked: Some(why), ..
    } = launch
        && why != LaunchBlock::NoAi
        && launch_block_line(ui, why, t)
    {
        asks.add_step = true;
    }
    let mut review = false;
    egui::Popup::menu(more).show(|ui| {
        ui.set_min_width(260.0);
        ui.set_max_width(320.0);
        head_menu(ui, cx, filling, asks, &mut review);
    });
    if offers_code_review(cx.pr) {
        let existing: Vec<String> = cx.pr.steps.iter().map(|s| s.title.clone()).collect();
        let folder = cx.pr.folder.clone();
        code_review_popup(more, review, t, &folder, (&mut *cx.ai, page_id, &existing));
    }
    // The folder: set here when there is none yet, else changed from the menu.
    let pr = &mut *cx.pr;
    let editing = flag(ui, ("edit-folder", page_id));
    if !pr.read_only && (editing || pr.folder.trim().is_empty()) {
        let r = ui.add(
            egui::TextEdit::singleline(&mut pr.folder)
                .hint_text(faces::hint(ui, crate::tr!(
                    "Dossier du projet, ex. ~/Code/mon-projet",
                    "Project folder, e.g. ~/Code/my-project"
                )))
                .font(faces::Faces::of(ui.ctx()).code(12.5))
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && !pr.folder.trim().is_empty() && editing {
            toggle_flag(ui, ("edit-folder", page_id));
        }
    }
}

/// How many of `questions` still wait for the person's answer.
pub(super) fn waiting_questions(questions: &[crate::model::InboxMsg]) -> usize {
    questions.iter().filter(|m| m.answer.trim().is_empty()).count()
}

/// The questions the person already answered.
pub(super) fn answered_questions(
    questions: &[crate::model::InboxMsg],
) -> impl Iterator<Item = &crate::model::InboxMsg> {
    questions.iter().filter(|m| !m.answer.trim().is_empty())
}

/// Under the head, when AIs wait for the person: « 2 questions », a line each, one of them
/// open to answer right here, before anything else of the page. Nothing otherwise.
pub(super) fn waiting_band(ui: &mut egui::Ui, cx: &mut Cx) {
    let n = waiting_questions(cx.questions);
    if n == 0 {
        return;
    }
    let t = cx.t;
    let msgs: Vec<&crate::model::InboxMsg> = cx
        .questions
        .iter()
        .filter(|m| m.answer.trim().is_empty())
        .collect();
    let mut sent = None;
    egui::Frame::new()
        .fill(ORANGE.gamma_multiply(0.05))
        .stroke(egui::Stroke::new(1.0, ORANGE.gamma_multiply(0.35)))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let p = crate::i18n::plural(n);
            let title = crate::trf!("{n} question{p}", "{n} question{p}");
            ui.label(RichText::new(title).font(semibold(crate::app::style::HEADING)).color(t.text));
            ui.add_space(6.0);
            sent = crate::app::orch_ui::waiting_list(ui, &msgs, t);
        });
    if sent.is_some() {
        *cx.answered = sent;
    }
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

/// « Lancer une IA » (or « IA au travail · Suivre ») in the head's right-to-left row: the
/// project's main action, in `kind`. In the new interface (`new_ui`), the start is named
/// « Nouvelle session » and the buttons are the redesign's (`kit::button`, violet).
fn launch_button(
    ui: &mut egui::Ui,
    launch: &HeadLaunch,
    kind: crate::app::style::Kind,
    new_ui: bool,
    asks: &mut HeadAsks,
) -> Option<egui::Response> {
    let main = |ui: &mut egui::Ui, text: &str| {
        if new_ui {
            crate::app::parts::kit::button(ui, text, true)
        } else {
            crate::app::style::button(ui, kind, text)
        }
    };
    let label = if new_ui {
        crate::tr!("Nouvelle session", "New session")
    } else {
        crate::tr!("Lancer une IA", "Start an AI")
    };
    match launch {
        HeadLaunch::None => None,
        HeadLaunch::Follow => {
            let follow = crate::tr!("IA au travail · Suivre", "AI at work · Follow");
            let r = if new_ui {
                crate::app::parts::kit::button(ui, follow, false)
            } else {
                crate::app::style::secondary(ui, follow)
            };
            let r = r.on_hover_text(crate::tr!(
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
            let r = main(ui, crate::tr!("Brancher une IA", "Plug in an AI"))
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
                .add_enabled_ui(blocked.is_none(), |ui| main(ui, label))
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

/// The « … » menu of a project's head: the launch settings, fill the project in with the
/// AI, the code review, the folder; then where the project stands, in small.
fn head_menu(
    ui: &mut egui::Ui,
    cx: &mut Cx,
    filling: bool,
    asks: &mut HeadAsks,
    review: &mut bool,
) {
    let (page_id, t, live) = (cx.page_id, cx.t, cx.live);
    let prefer = live.first().map(|s| s.tool);
    let pr = &mut *cx.pr;
    let folder = pr.folder.trim().to_string();
    let mut any = false;
    // « Lancer une IA » itself is a button of the head (`launch_button`).
    if !cx.running && !pr.read_only && pr.has_module(Module::Autonomous) {
        any = true;
        if ui
            .button(crate::tr!("Réglages de lancement…", "Launch settings…"))
            .on_hover_text(crate::tr!("L'IA, le modèle, le plafond, une consigne, le mode sans fin : gardés pour les prochaines sessions de ce projet.", "The AI, the model, the ceiling, a mission, endless mode: kept for this project's next sessions."))
            .clicked()
        {
            asks.settings = true;
            ui.close();
        }
    }
    if !pr.read_only {
        if any {
            ui.separator();
        }
        any = true;
        // Fill (again) the cards with the AI: after a warning, since it replaces them.
        let ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
        let fill = crate::tr!("Remplir avec l'IA", "Fill in with the AI");
        if filling || !ok {
            // Why it is greyed out: said under it, like « Lancer une IA » in the head.
            let why = if filling {
                crate::tr!("L'IA remplit déjà le projet.", "The AI is already filling in the project.")
            } else {
                crate::tr!("Indiquez d'abord le dossier du projet.", "Set the project's folder first.")
            };
            ui.add_enabled(false, egui::Button::new(fill));
            ui.add(egui::Label::new(RichText::new(why).size(12.0).color(t.tertiary)).wrap());
        } else {
            ui.menu_button(fill, |ui| {
                ui.set_max_width(300.0);
                ui.label(RichText::new(crate::tr!("Tout faire remplir par l'IA ?", "Have the AI fill everything in?")).font(semibold(14.0)).color(t.text));
                ui.add_space(2.0);
                let has = !pr.summary.trim().is_empty() || pr.review.is_some();
                ui.add(
                    egui::Label::new(
                        RichText::new(if has {
                            crate::tr!("L'état des lieux, le statut et le regard extérieur actuels seront remplacés. Les tâches ne sont pas touchées.", "The current state, status and outside view will be replaced. The tasks aren't touched.")
                        } else {
                            crate::tr!("L'IA lit le projet sans rien modifier et écrit l'état des lieux, le statut et un regard extérieur. Les tâches ne sont pas touchées.", "The AI reads the project without changing anything and writes the current state, the status and an outside view. The tasks aren't touched.")
                        })
                        .size(12.5)
                        .color(if has { ORANGE } else { t.secondary }),
                    )
                    .wrap(),
                );
                // A model chosen in the settings: say who gets the project's summary.
                if let Some(service) = cx.ai.fill_via {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(RichText::new(crate::trf!("Par {} : son serveur reçoit un résumé du dossier (Paramètres › Assistants).", "By {}: its server gets a summary of the folder (Settings › Assistants).", service)).size(12.5).color(t.secondary)).wrap());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(if has { crate::tr!("Remplacer", "Replace") } else { crate::tr!("Remplir", "Fill in") }).clicked() {
                        crate::app::ai_fill::request(ui.ctx(), crate::app::ai_fill::AiReq::Fill { page_id: page_id.to_string(), folder: folder.clone(), prefer });
                        ui.close();
                    }
                    if ui.button(crate::tr!("Annuler", "Cancel")).clicked() {
                        ui.close();
                    }
                });
            });
        }
        if offers_code_review(pr) && ui.button(crate::tr!("Relecture du code…", "Code review…")).clicked() {
            *review = true;
            ui.close();
        }
        skills_menu(ui, cx.skills.as_ref(), t, asks);
        // The folder's name only (the full path shows under the pointer).
        let name = if folder.is_empty() {
            crate::tr!("Pas de dossier", "No folder").to_string()
        } else {
            short_folder(&folder)
        };
        if ui
            .button(crate::trf!("Dossier : {name}…", "Folder: {name}…"))
            .on_hover_text(format!("{}\n{}", tilde(&folder), crate::tr!("Cliquer pour modifier le dossier", "Click to change the folder")))
            .clicked()
        {
            if !flag(ui, ("edit-folder", page_id)) {
                toggle_flag(ui, ("edit-folder", page_id));
            }
            ui.close();
        }
    } else if !folder.is_empty() {
        any = true;
        ui.label(RichText::new(format!("📁 {}", tilde(&folder))).size(12.5).color(t.tertiary));
    }
    // Where the project stands, in small: its steps, its last activity, its tokens.
    if any {
        ui.separator();
    }
    let (done, total) = pr.progress();
    let (last, _, tokens) = activity(pr, 0, live);
    let mut stands = crate::trf!("{done} sur {total} tâches faites · {}", "{done} of {total} tasks done · {}", relative_time(last));
    if tokens > 0 && pr.has_module(Module::Budget) {
        stands.push_str(&crate::trf!(" · {} tokens", " · {} tokens", human_tokens(tokens)));
    }
    ui.label(RichText::new(stands).size(12.0).color(t.tertiary));
    // The team, live: whose AI is working (who is here shows at the top of the page).
    let working: Vec<&str> = cx.peers.iter().filter(|(_, ai)| *ai).map(|(n, _)| n.as_str()).collect();
    if !working.is_empty() {
        ui.label(RichText::new(crate::trf!("IA au travail chez {}", "AI at work at {}", working.join(", "))).size(12.0).color(GREEN));
    }
}
