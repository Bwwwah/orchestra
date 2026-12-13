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
                if let Some(r) = launch_button(ui, &launch, kind, &mut asks) {
                    marked = marked.union(r.rect);
                }
                crate::app::tutorial::mark(ui, "project:actions", marked);
                more
            })
            .inner
        })
        .inner;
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
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(260.0);
        ui.set_max_width(320.0);
        head_menu(ui, cx, filling, &mut asks, &mut review);
    });
    if offers_code_review(cx.pr) {
        let existing: Vec<String> = cx.pr.steps.iter().map(|s| s.title.clone()).collect();
        let folder = cx.pr.folder.clone();
        code_review_popup(&more, review, t, &folder, (&mut *cx.ai, page_id, &existing));
    }
    // The folder: set here when there is none yet, else changed from the menu.
    let pr = &mut *cx.pr;
    let editing = flag(ui, ("edit-folder", page_id));
    if !pr.read_only && (editing || pr.folder.trim().is_empty()) {
        let r = ui.add(
            egui::TextEdit::singleline(&mut pr.folder)
                .hint_text(crate::tr!(
                    "Dossier du projet, ex. ~/Code/mon-projet",
                    "Project folder, e.g. ~/Code/my-project"
                ))
                .font(FontId::monospace(12.5))
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && !pr.folder.trim().is_empty() && editing {
            toggle_flag(ui, ("edit-folder", page_id));
        }
    }
    asks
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
        let split = blocked
            .is_none()
            .then(|| launch_split(pr, &cx.team.me))
            .flatten();
        HeadLaunch::Launch { blocked, split }
    } else {
        HeadLaunch::None
    }
}

/// « Lancer une IA » (or « IA au travail · Suivre ») in the head's right-to-left row: the
/// project's main action, in `kind`.
fn launch_button(
    ui: &mut egui::Ui,
    launch: &HeadLaunch,
    kind: crate::app::style::Kind,
    asks: &mut HeadAsks,
) -> Option<egui::Response> {
    match launch {
        HeadLaunch::None => None,
        HeadLaunch::Follow => {
            let r = crate::app::style::secondary(
                ui,
                crate::tr!("IA au travail · Suivre", "AI at work · Follow"),
            )
            .on_hover_text(crate::tr!(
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
            let r = crate::app::style::button(ui, kind, crate::tr!("Brancher une IA", "Plug in an AI"))
                .on_hover_text(LaunchBlock::NoAi.why());
            asks.plug_ai |= r.clicked();
            Some(r)
        }
        HeadLaunch::Launch { blocked, split } => {
            let t = crate::app::tone(ui.visuals().dark_mode);
            let label = crate::tr!("Lancer une IA", "Start an AI");
            let tip = crate::tr!(
                "Une IA avance seule sur ses tâches et les tâches libres, dans une copie à part du dossier, avec les réglages de lancement de ce projet. Une tâche confiée à une autre IA attend la session de celle-ci.",
                "An AI works alone on its own tasks and the free ones, in a separate copy of the folder, with this project's launch settings. A task entrusted to another AI waits for that AI's session."
            );
            let r = ui
                .add_enabled_ui(blocked.is_none(), |ui| crate::app::style::button(ui, kind, label))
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
