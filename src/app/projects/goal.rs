//! The Objectif and Lessons live blocks of a project's page: what the person wants to obtain,
//! the maestro's plan for it, and what the sessions learned along the way.

use super::*;

/// The longest goal the Objectif block keeps (characters): a few paragraphs.
const GOAL_MAX: usize = 4000;

/// The id of the Objectif block's text field on a project page.
pub(super) fn goal_edit_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("goal-edit", page_id))
}

/// The Objectif live block: what the person wants to obtain, written in their words, right
/// in the block (`Project::goal`). The AIs read it with the project's state.
pub(super) fn goal_card(ui: &mut egui::Ui, cx: &mut Cx) -> f32 {
    let t = cx.t;
    let id = goal_edit_id(cx.page_id);
    card(ui, t, 0.0, |ui| {
        card_title(ui, crate::tr!("Objectif", "Goal"), "", t);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Ce que vous voulez obtenir, avec vos mots : les IA partent de là.",
                    "What you want to obtain, in your own words: the AIs start from there."
                ))
                .size(12.0)
                .color(t.tertiary),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::multiline(&mut cx.pr.goal)
                .id(id)
                .char_limit(GOAL_MAX)
                .hint_text(crate::tr!(
                    "Par exemple : « Une appli de suivi de mes dépenses, simple sur téléphone, avec un export pour mon comptable. »",
                    "For example: « An app to track my spending, simple on a phone, with an export for my accountant. »"
                ))
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(TEXT)),
        );
        if !cx.tabs {
            ui.add_space(8.0);
            goal_plan(ui, cx);
        }
    })
}

/// The difficulty of a plan's step, in a word.
fn tier_word(tier: crate::catalog::Tier) -> &'static str {
    use crate::catalog::Tier;
    match tier {
        Tier::Light => crate::tr!("léger", "light"),
        Tier::Mid => crate::tr!("intermédiaire", "intermediate"),
        Tier::High => crate::tr!("haut de gamme", "high-end"),
    }
}

/// Who would do a plan's step and for how much, in one line: « Claude Code · Sonnet 5.5 ·
/// intermédiaire · ≈ $1,20 ».
fn plan_step_line(s: &crate::maestro::PlanStep) -> String {
    let mut parts: Vec<String> = vec![];
    match s.agent {
        Some(a) => parts.push(a.label().to_string()),
        None => parts.push(crate::tr!("aucune IA disponible ici", "no AI available here").into()),
    }
    if s.agent.is_some() {
        parts.push(if s.model_label.is_empty() {
            crate::tr!("son modèle par défaut", "its default model").to_string()
        } else {
            s.model_label.clone()
        });
    }
    parts.push(tier_word(s.tier).to_string());
    if s.cost > 0 {
        parts.push(format!("≈ {}", crate::pricing::dollars(s.cost)));
    }
    parts.join(" · ")
}

/// Why the maestro's plan can't be started from its box with « Valider et lancer » (its
/// steps can still be added); None: it can.
fn plan_start_block(cx: &Cx, folder_ok: bool) -> Option<&'static str> {
    if cx.pr.read_only || !cx.pr.has_module(Module::Autonomous) {
        Some(crate::tr!(
            "Les sessions autonomes sont désactivées pour ce projet : ajoutez les étapes, puis lancez-les vous-même.",
            "Autonomous sessions are off for this project: add the steps, then start them yourself."
        ))
    } else if cx.running {
        Some(crate::tr!(
            "Une IA travaille déjà sur ce projet : ajoutez les étapes, elle prendra les siennes et les étapes libres.",
            "An AI is already at work on this project: add the steps, it will take its own and the free ones."
        ))
    } else if !cx.can_launch {
        Some(LaunchBlock::NoAi.why())
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder.why())
    } else {
        None
    }
}

/// Under the goal: ask the maestro for a plan, and the plan once made, each step with its AI,
/// model and estimated cost. Its steps join the project only on the person's click.
fn goal_plan(ui: &mut egui::Ui, cx: &mut Cx) {
    let (page_id, t) = (cx.page_id, cx.t);
    let folder = cx.pr.folder.trim().to_string();
    let folder_ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let prefer = cx.live.first().map(|s| s.tool);
    let existing: Vec<String> = cx
        .pr
        .steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .map(|s| s.title.clone())
        .collect();
    let ask = |ui: &egui::Ui, goal: &str| {
        crate::app::ai_fill::request(
            ui.ctx(),
            crate::app::ai_fill::AiReq::Plan {
                page_id: page_id.to_string(),
                folder: folder.clone(),
                goal: goal.to_string(),
                existing: existing.clone(),
                prefer,
            },
        )
    };
    if cx.ai.planning(page_id) {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0));
            ui.label(
                RichText::new(crate::tr!(
                    "Le maestro prépare un plan…",
                    "The maestro is preparing a plan…"
                ))
                .size(13.0)
                .color(t.secondary),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(crate::tr!("Annuler", "Cancel"))
                            .size(13.0)
                            .color(t.tertiary),
                    )
                    .frame(false),
                )
                .clicked()
            {
                cx.ai.cancel_plan(page_id);
                ui.ctx().request_repaint();
            }
        });
        return;
    }
    if let Some(plan) = cx.ai.plans.get(page_id) {
        let (mut add, mut go, mut again, mut drop) = (false, false, false, false);
        // What keeps « Valider et lancer » from starting the sessions; the steps can still
        // be added without starting anything.
        let start_block = plan_start_block(cx, folder_ok);
        egui::Frame::new()
            .fill(BLUE.gamma_multiply(0.05))
            .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.25)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(crate::tr!(
                        "Plan proposé par le maestro",
                        "Plan proposed by the maestro"
                    ))
                    .size(12.5)
                    .color(BLUE),
                );
                ui.add_space(4.0);
                for (i, s) in plan.iter().enumerate() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}. {}", i + 1, s.title))
                                .size(13.5)
                                .color(t.text),
                        )
                        .wrap(),
                    );
                    let line = ui.add(
                        egui::Label::new(
                            RichText::new(plan_step_line(s)).size(12.0).color(t.tertiary),
                        )
                        .wrap(),
                    );
                    if !s.reason.is_empty() {
                        line.on_hover_text(&s.reason);
                    }
                    ui.add_space(4.0);
                }
                let (sum, unknown) = crate::maestro::total(plan);
                let total = match (sum, unknown) {
                    (0, _) => crate::tr!("Coût estimé : inconnu", "Estimated cost: unknown").to_string(),
                    (s, false) => crate::trf!("Coût estimé : ≈ {}", "Estimated cost: ≈ {}", crate::pricing::dollars(s)),
                    (s, true) => crate::trf!(
                        "Coût estimé : ≈ {} sans les étapes au modèle par défaut",
                        "Estimated cost: ≈ {} without the steps on a default model",
                        crate::pricing::dollars(s)
                    ),
                };
                ui.label(RichText::new(total).size(12.5).color(t.secondary)).on_hover_text(
                    crate::tr!(
                        "Au prix des API, pour une session typique de cette difficulté : un ordre de grandeur pour comparer, pas une facture. Avec un abonnement, cela se décompte de ses limites.",
                        "At API prices, for a typical session of that difficulty: a rough figure to compare, not a bill. With a subscription, it counts against its limits."
                    ),
                );
                // The maestro's sessions stop short of them (`RunRecord::person_ships`).
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Ensuite, à vous : la fusion sur main, l'envoi sur GitHub et la publication d'une version.",
                            "Then, yours: merging into main, sending to GitHub and publishing a version."
                        ))
                        .size(12.0)
                        .color(t.tertiary),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if start_block.is_none() {
                        go = crate::app::style::primary(
                            ui,
                            crate::tr!("Valider et lancer", "Approve and start"),
                        )
                        .on_hover_text(crate::tr!(
                            "Ajoute ces étapes, chacune avec l'IA et le modèle proposés, et lance tout de suite une session par IA, chacune dans sa copie du dossier : vous n'avez rien d'autre à valider. Le travail reste sur la branche dev : la fusion sur main, l'envoi sur GitHub et la publication d'une version restent à vous.",
                            "Adds these steps, each with the AI and model proposed, and starts one session per AI right away, each in its own copy of the folder: nothing else to approve. The work stays on the dev branch: merging into main, sending to GitHub and publishing a version stay yours."
                        ))
                        .clicked();
                    }
                    add = ui
                        .button(
                            RichText::new(if start_block.is_none() {
                                crate::trf!(
                                    "Ajouter sans lancer ({})",
                                    "Add without starting ({})",
                                    plan.len()
                                )
                            } else {
                                crate::trf!(
                                    "Ajouter aux étapes ({})",
                                    "Add to the steps ({})",
                                    plan.len()
                                )
                            })
                            .size(13.0),
                        )
                        .on_hover_text(crate::tr!(
                            "Chaque étape garde l'IA et le modèle proposés ; rien ne démarre.",
                            "Each step keeps the AI and model proposed; nothing starts."
                        ))
                        .clicked();
                    again = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!("Reproposer", "Propose again"))
                                    .size(13.0)
                                    .color(t.secondary),
                            )
                            .frame(false),
                        )
                        .clicked();
                    drop = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!("Ignorer", "Dismiss"))
                                    .size(13.0)
                                    .color(t.tertiary),
                            )
                            .frame(false),
                        )
                        .clicked();
                });
                if let Some(why) = start_block {
                    ui.add(
                        egui::Label::new(RichText::new(why).size(12.0).color(t.tertiary)).wrap(),
                    );
                }
            });
        if go {
            add = true;
            cx.actions.push(Action::LaunchPlan(page_id.to_string()));
        }
        if add {
            for s in plan {
                let id = cx.pr.add_step(&s.title, crate::project::SOURCE_ACCEPTED);
                if let Some(step) = cx.pr.steps.iter_mut().find(|x| x.id == id) {
                    step.agent = s.agent;
                    step.model = s.model.clone();
                    step.tier = Some(s.tier);
                }
            }
        }
        if add || drop {
            cx.ai.plans.remove(page_id);
        }
        if again && folder_ok {
            ask(ui, &cx.pr.goal);
        }
        return;
    }
    let ready = folder_ok && !cx.pr.goal.trim().is_empty();
    let r = ui
        .add_enabled_ui(ready, |ui| {
            action_link(ui, crate::tr!("Proposer un plan", "Propose a plan"))
        })
        .inner
        .on_hover_text(crate::tr!(
            "Le maestro lit le projet sans rien modifier et découpe l'objectif en étapes, chacune avec l'IA, le modèle et le coût estimé ; un clic sur « Valider et lancer » les met au travail.",
            "The maestro reads the project without changing anything and splits the goal into steps, each with its AI, model and estimated cost; one click on « Approve and start » sets them to work."
        ))
        .on_disabled_hover_text(if folder_ok {
            crate::tr!("Écrivez d'abord l'objectif", "Write the goal first")
        } else {
            crate::tr!("Indiquez d'abord le dossier du projet", "Set the project's folder first")
        });
    if r.clicked() && ready {
        ask(ui, &cx.pr.goal);
    }
}

/// The lessons a Lessons block shows, at most: the latest (the page adds them at its end).
const LESSONS_SHOWN: usize = 8;

/// The Lessons live block: what the project's « Leçons » page says (the lessons sessions
/// left, what the person wrote there), the latest ones, and a link to the page.
pub(super) fn lessons_card(ui: &mut egui::Ui, cx: &mut Cx) -> f32 {
    let t = cx.t;
    let (page, lessons) = cx.lessons.clone();
    let n = lessons.len();
    card(ui, t, 0.0, |ui| {
        card_title(
            ui,
            crate::tr!("Leçons", "Lessons"),
            &if n > 0 { n.to_string() } else { String::new() },
            t,
        );
        if n == 0 {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tr!(
                        "Pas encore de leçon : chaque session autonome en laisse quelques-unes à la fin, pour les suivantes.",
                        "No lesson yet: each autonomous session leaves a few when it ends, for the next ones."
                    ))
                    .color(t.tertiary)
                    .italics(),
                )
                .wrap(),
            );
        }
        // The lessons that keep coming back first: the sessions keep learning them.
        for r in &cx.recurring {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("↻").size(TEXT).color(t.secondary));
                ui.vertical(|ui| {
                    let text = RichText::new(&r.text).size(TEXT).color(t.text);
                    ui.add(egui::Label::new(text).wrap());
                    ui.label(
                        RichText::new(crate::trf!(
                            "Revient dans {} sessions",
                            "Back in {} sessions",
                            r.sessions
                        ))
                        .size(crate::app::style::SMALL)
                        .color(t.secondary),
                    );
                    lesson_skill_offer(ui, cx.pr, cx.actions, cx.page_id, r, t);
                });
            });
            ui.add_space(4.0);
        }
        if !cx.recurring.is_empty() && n > 0 {
            card_rule(ui, t);
            ui.add_space(4.0);
        }
        for lesson in lessons
            .iter()
            .skip(n.saturating_sub(LESSONS_SHOWN))
            .filter(|l| !cx.recurring.iter().any(|r| r.text == **l))
        {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").size(TEXT).color(t.tertiary));
                ui.add(egui::Label::new(RichText::new(lesson).size(TEXT).color(t.text)).wrap());
            });
            ui.add_space(2.0);
        }
        if let Some(page) = page {
            ui.add_space(4.0);
            let label = if n > LESSONS_SHOWN {
                crate::trf!(
                    "Toutes les leçons ({})",
                    "All the lessons ({})",
                    n
                )
            } else {
                crate::tr!("Ouvrir la page Leçons", "Open the Lessons page").to_string()
            };
            if link(ui, &label) {
                cx.actions.push(Action::Open(page));
            }
        }
    })
}

/// Under a recurring lesson: the offer to make it a skill of the project, to accept or refuse,
/// or the answer given, which can be taken back. Accepted, the skill is written for this
/// project (`Action::LessonSkill`); taken back, it is removed.
fn lesson_skill_offer(
    ui: &mut egui::Ui,
    pr: &mut Project,
    actions: &mut Vec<Action>,
    page_id: &str,
    r: &crate::model::RecurringLesson,
    t: &Tone,
) {
    let small = |s: &str| {
        RichText::new(s)
            .size(crate::app::style::SMALL)
            .color(t.secondary)
    };
    match pr.lesson_skill(&r.blocks) {
        None => {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(small(crate::tr!(
                    "En faire un skill du projet ? Les sessions le liront au lieu de le réapprendre.",
                    "Make it a skill of the project? Sessions will read it instead of learning it again."
                )))
                .wrap(),
            );
            ui.horizontal(|ui| {
                let yes = action_link(ui, crate::tr!("Créer le skill", "Create the skill"))
                    .on_hover_text(crate::tr!(
                        "Le skill sera écrit pour ce projet seulement, après la vérification de sécurité.",
                        "The skill will be written for this project only, after the security check."
                    ));
                if yes.clicked() {
                    pr.choose_lesson_skill(&r.blocks, Some(true));
                    actions.push(Action::LessonSkill(page_id.to_string(), r.clone(), true));
                }
                if link(ui, crate::tr!("Non merci", "No thanks")) {
                    pr.choose_lesson_skill(&r.blocks, Some(false));
                }
            });
        }
        Some(accepted) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(small(if accepted {
                    crate::tr!(
                        "Skill accepté : il sera écrit pour ce projet.",
                        "Skill accepted: it will be written for this project."
                    )
                } else {
                    crate::tr!(
                        "Pas de skill pour cette leçon.",
                        "No skill for this lesson."
                    )
                }));
                let undo = if accepted {
                    crate::tr!("Annuler", "Undo")
                } else {
                    crate::tr!("Proposer de nouveau", "Offer again")
                };
                if link(ui, undo) {
                    pr.choose_lesson_skill(&r.blocks, None);
                    if accepted {
                        actions.push(Action::LessonSkill(page_id.to_string(), r.clone(), false));
                    }
                }
            });
        }
    }
}
