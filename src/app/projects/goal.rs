//! What the person wants to obtain from a project, in a line or two under its title, and the
//! maestro's plan for it, at the top of the overview while it waits for an approval.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};

/// The longest goal kept (characters): a few paragraphs.
pub(super) const GOAL_MAX: usize = 4000;
/// The most lines of the goal under the title; the whole of it shows on hover and in its field.
const GOAL_LINES: usize = 2;

/// The id of the goal's text field on a project page.
pub(super) fn goal_edit_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("goal-edit", page_id))
}

/// The goal under the project's title, in the person's words (`Project::goal`): a click opens
/// its field, « Proposer un plan » asks the maestro. The AIs read it with the project's state.
/// True when a plan was asked for: it shows in the overview (`plan_card`).
pub(super) fn goal_line(ui: &mut egui::Ui, cx: &mut Cx) -> bool {
    ui.scope(|ui| {
        crate::app::style::skin(ui);
        goal_line_in(ui, cx)
    })
    .inner
}

/// `goal_line`, in our look.
fn goal_line_in(ui: &mut egui::Ui, cx: &mut Cx) -> bool {
    let key = ("goal-editing", cx.page_id);
    let id = goal_edit_id(cx.page_id);
    let read_only = cx.pr.read_only;
    if flag(ui, key) && !read_only {
        let area = ui.vertical(|ui| {
            let r = ui.add(
                egui::TextEdit::multiline(&mut cx.pr.goal)
                    .id(id)
                    .char_limit(GOAL_MAX)
                    .hint_text(faces::hint(ui, crate::tr!(
                        "Ce que tu veux obtenir, avec tes mots. Par exemple : « Une appli de suivi de mes dépenses, simple sur téléphone. »",
                        "What you want to obtain, in your own words. For example: « An app to track my spending, simple on a phone. »"
                    )))
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .font(faces::Faces::OURS.text(TEXT)),
            );
            // Just opened: the typing starts at once.
            let opened = id.with("opened");
            if ui.data_mut(|d| d.remove_temp::<bool>(opened)).is_some() {
                r.request_focus();
            }
            ui.add_space(4.0);
            let (done, asked) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let done = kit::button(ui, crate::tr!("Terminé", "Done"), false).clicked();
                    (done, propose_button(ui, cx))
                })
                .inner;
            (r.lost_focus(), done, asked)
        });
        let (left, done, asked) = area.inner;
        // Its own buttons take the focus too: they must still be there for the click.
        let on_it = ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| area.response.rect.contains(p));
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if done || asked || (left && (!on_it || escaped)) {
            toggle_flag(ui, key);
        }
        return asked;
    }
    let goal = crate::richtext::one_line(&cx.pr.goal, usize::MAX);
    let mut open = false;
    let mut asked = false;
    if goal.trim().is_empty() {
        if !read_only {
            open = action_link(ui, crate::tr!("Écrire l'objectif", "Write the goal"))
                .on_hover_text(crate::tr!(
                    "Ce que tu veux obtenir, avec tes mots : les IA partent de là, et le maestro peut en faire un plan.",
                    "What you want to obtain, in your own words: the AIs start from there, and the maestro can turn it into a plan."
                ))
                .clicked();
        }
    } else {
        let mut job = egui::text::LayoutJob::default();
        let part = |font, color| egui::TextFormat::simple(font, color);
        job.append(
            crate::tr!("Objectif", "Goal"),
            0.0,
            part(typo::semibold(typo::CAPTION), palette::TEXT_FAINT),
        );
        job.append(goal.trim(), 8.0, part(typo::text(typo::TEXT), palette::TEXT_SECOND));
        job.wrap.max_width = ui.available_width();
        job.wrap.max_rows = GOAL_LINES;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let cut = galley.elided;
        let sense = if read_only { egui::Sense::hover() } else { egui::Sense::click() };
        let mut r = ui.add(egui::Label::new(galley).selectable(false).sense(sense));
        if cut {
            r = r.on_hover_text(cx.pr.goal.trim());
        } else if !read_only {
            r = r.on_hover_text(crate::tr!("Modifier l'objectif", "Edit the goal"));
        }
        if !read_only {
            open = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            ui.add_space(2.0);
            asked = propose_button(ui, cx);
        }
    }
    if open {
        toggle_flag(ui, key);
        ui.data_mut(|d| d.insert_temp(id.with("opened"), true));
        ui.ctx().request_repaint();
    }
    asked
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

/// The project's folder is on this computer: the maestro reads it.
fn folder_ok(cx: &Cx) -> bool {
    let folder = cx.pr.folder.trim();
    !folder.is_empty() && crate::project::normalize_folder(folder).is_dir()
}

/// Asks the maestro for a plan toward the goal.
fn ask_plan(ui: &egui::Ui, cx: &Cx) {
    crate::app::ai_fill::request(
        ui.ctx(),
        crate::app::ai_fill::AiReq::Plan {
            page_id: cx.page_id.to_string(),
            folder: cx.pr.folder.trim().to_string(),
            goal: cx.pr.goal.clone(),
            existing: cx
                .pr
                .steps
                .iter()
                .filter(|s| s.status != StepStatus::Done)
                .map(|s| s.title.clone())
                .collect(),
            prefer: cx.live.first().map(|s| s.tool),
        },
    )
}

/// « Proposer un plan », until a plan is in the making or waits in the overview; true when
/// the maestro was asked.
fn propose_button(ui: &mut egui::Ui, cx: &Cx) -> bool {
    if cx.ai.planning(cx.page_id) || cx.ai.plans.contains_key(cx.page_id) {
        return false;
    }
    let folder_ok = folder_ok(cx);
    let ready = folder_ok && !cx.pr.goal.trim().is_empty();
    let why = if !folder_ok {
        crate::tr!("Indique d'abord le dossier du projet", "Set the project's folder first")
    } else if !ready {
        crate::tr!("Écris d'abord l'objectif", "Write the goal first")
    } else {
        crate::tr!(
            "Le maestro lit le projet sans rien modifier et découpe l'objectif en étapes, chacune avec l'IA, le modèle et le coût estimé ; un clic sur « Valider et lancer » les met au travail.",
            "The maestro reads the project without changing anything and splits the goal into steps, each with its AI, model and estimated cost; one click on « Approve and start » sets them to work."
        )
    };
    let r = action_link_enabled(ui, crate::tr!("Proposer un plan", "Propose a plan"), ready)
        .on_hover_text(why);
    let asked = r.clicked() && ready;
    if asked {
        ask_plan(ui, cx);
    }
    asked
}

/// The maestro's plan, in the making then waiting for an approval, each step with its AI,
/// model and estimated cost. Its steps join the project only on the person's click. False:
/// no plan, nothing drawn.
pub(super) fn plan_card(ui: &mut egui::Ui, cx: &mut Cx) -> bool {
    let (page_id, t) = (cx.page_id, cx.t);
    if cx.ai.planning(page_id) {
        let text = crate::tr!("Le maestro prépare un plan…", "The maestro is preparing a plan…");
        if kit::card(ui, |ui| proposal_wait(ui, text, t)).inner {
            cx.ai.cancel_plan(page_id);
        }
        return true;
    }
    let folder_ok = folder_ok(cx);
    if let Some(plan) = cx.ai.plans.get(page_id) {
        let (mut add, mut go, mut again, mut drop) = (false, false, false, false);
        // What keeps « Valider et lancer » from starting the sessions; the steps can still
        // be added without starting anything.
        let start_block = plan_start_block(cx, folder_ok);
        kit::card(ui, |ui| {
                ui.label(
                    RichText::new(crate::tr!(
                        "Plan proposé par le maestro",
                        "Plan proposed by the maestro"
                    ))
                    .font(typo::title(typo::CARD_TITLE))
                    .color(palette::TEXT),
                );
                ui.add_space(4.0);
                for (i, s) in plan.iter().enumerate() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}. {}", i + 1, s.title))
                                .font(typo::text(typo::TEXT))
                                .color(palette::TEXT),
                        )
                        .wrap(),
                    );
                    let line = ui.add(
                        egui::Label::new(
                            RichText::new(plan_step_line(s)).font(typo::text(typo::CAPTION)).color(palette::TEXT_FAINT),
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
                ui.label(RichText::new(total).font(typo::medium(typo::CAPTION)).color(palette::TEXT_SECOND)).on_hover_text(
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
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if start_block.is_none() {
                        go = kit::button(
                            ui,
                            crate::tr!("Valider et lancer", "Approve and start"),
                            true,
                        )
                        .on_hover_text(crate::tr!(
                            "Ajoute ces étapes, chacune avec l'IA et le modèle proposés, et lance tout de suite une session par IA, chacune dans sa copie du dossier : vous n'avez rien d'autre à valider. Le travail reste sur la branche dev : la fusion sur main, l'envoi sur GitHub et la publication d'une version restent à vous.",
                            "Adds these steps, each with the AI and model proposed, and starts one session per AI right away, each in its own copy of the folder: nothing else to approve. The work stays on the dev branch: merging into main, sending to GitHub and publishing a version stay yours."
                        ))
                        .clicked();
                    }
                    let label = if start_block.is_none() {
                        crate::trf!("Ajouter sans lancer ({})", "Add without starting ({})", plan.len())
                    } else {
                        crate::trf!("Ajouter aux étapes ({})", "Add to the steps ({})", plan.len())
                    };
                    add = kit::button(ui, &label, false)
                        .on_hover_text(crate::tr!(
                            "Chaque étape garde l'IA et le modèle proposés ; rien ne démarre.",
                            "Each step keeps the AI and model proposed; nothing starts."
                        ))
                        .clicked();
                    again = bare_button(ui, crate::tr!("Reproposer", "Propose again"), t.secondary);
                    drop = bare_button(ui, crate::tr!("Ignorer", "Dismiss"), t.tertiary);
                });
                if let Some(why) = start_block {
                    ui.add(
                        egui::Label::new(RichText::new(why).font(typo::text(typo::CAPTION)).color(palette::TEXT_FAINT)).wrap(),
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
            ask_plan(ui, cx);
        }
        return true;
    }
    false
}
