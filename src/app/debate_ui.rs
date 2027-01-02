//! « Débats » (`View::Debates`): the space's debates, then the one opened,
//! with the navigation column folded. Two columns, one per role with its AI, and the arguments
//! round by round; under them « Tour suivant », then the arbiter's synthesis in three blocks
//! with its recommendation, and what the person makes of it.
//!
//! « Tour suivant » asks the first role's AI, then the second's, which answers it; once every
//! round is over, « Écrire la synthèse » asks an AI that holds neither role when there is one.
//! They are asked in the background and only read (`team_talk::ask_reading`). A round cut short
//! (a failure, the app closed) goes on from where it was.

use super::debate_tasks::{Linked, task_of};
use super::parts::kit;
use super::style::{palette, typo};
use super::team_talk::{
    Answer, ai_color, ask_reading, askable, readable_folder, small_button, why_not,
};
use super::*;
use crate::debate::start;
use crate::debate::{Argument, Debate, ROLE_MAX, Side, Status, Synthesis, ask};
use crate::sessions::Tool;
use crate::setup::Ai;

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 24.0;
const MAX_W: f32 = 1120.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// Below this width, the two roles are one under the other.
const TWO_COLUMNS_W: f32 = 680.0;

/// What an AI is asked for a debate.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Argue(u32, Side),
    Conclude,
}

struct Job {
    /// The debate's id.
    debate: String,
    what: What,
    ai: Ai,
    slot: Answer,
}

/// The screen's state.
#[derive(Default)]
pub struct Debates {
    /// The debate shown; None: the list.
    open: Option<String>,
    /// The AIs answering, one per debate at most.
    jobs: Vec<Job>,
    /// Why the last AI asked didn't answer, by debate.
    failed: HashMap<String, String>,
    /// « Relancer avec d'autres rôles » being filled in: the two roles.
    again: Option<[String; 2]>,
    /// « Abandonner la proposition » was clicked: it asks once more.
    dropping: bool,
}

/// What the screen shows besides the debates and its own state.
struct Data<'a> {
    ws: &'a Workspace,
    /// The AIs that can be asked here.
    ais: Vec<Ai>,
    /// The debate's project is getting its tasks from an AI.
    tasking: bool,
}

/// What a click asks, done once the screen is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Open(String),
    Back,
    /// « Idées de fonctionnalités »: the base of ideas.
    Ideas,
    SetAi(Side, Ai),
    /// « Tour suivant », « Écrire la synthèse ».
    Next,
    Accept,
    Drop,
    Tasks,
    Again(String, String),
}

/// The colour of a debate's state.
pub(super) fn status_color(s: Status) -> Color32 {
    match s {
        Status::Debating => palette::ACCENT_LIGHT,
        Status::ToDecide => palette::BLOCKED,
        Status::Accepted => palette::DONE,
        Status::Dropped => palette::TEXT_FAINT,
    }
}

/// How many debates aren't decided yet.
pub(super) fn open_count(ws: &Workspace) -> usize {
    ws.debates.iter().filter(|d| !d.status.settled()).count()
}

fn ai_of(key: &str) -> Option<Ai> {
    Ai::ALL.into_iter().find(|a| a.key() == key)
}

/// An AI's name from its key; the key itself for one this version doesn't know.
fn ai_name(key: &str) -> &str {
    match ai_of(key) {
        Some(a) => a.label(),
        None => key,
    }
}

/// The AI that holds `side`: the one chosen, else one of `ais` the other role doesn't have,
/// when there are two.
fn holder(d: &Debate, side: Side, ais: &[Ai]) -> Option<Ai> {
    if !d.role(side).ai.is_empty() {
        return ai_of(&d.role(side).ai);
    }
    let other = match side {
        Side::First => ai_of(&d.second.ai),
        Side::Second => holder(d, Side::First, ais),
    };
    let free = ais.iter().find(|a| Some(**a) != other);
    free.or(ais.first()).copied()
}

/// The AI that writes the synthesis: one that holds neither role, else one of the two (in a
/// conversation of its own, it doesn't know which arguments were its).
fn arbiter(d: &Debate, ais: &[Ai]) -> Option<Ai> {
    let holds = |a: &Ai| Side::ALL.iter().any(|s| holder(d, *s, ais) == Some(*a));
    ais.iter().find(|a| !holds(a)).or(ais.first()).copied()
}

/// What comes next in the debate, and the AI to ask; None once the synthesis is there.
fn next(d: &Debate, ais: &[Ai]) -> Option<(What, Option<Ai>)> {
    if d.status != Status::Debating {
        return None;
    }
    Some(match d.turn() {
        Some((round, side)) => (What::Argue(round, side), holder(d, side, ais)),
        None => (What::Conclude, arbiter(d, ais)),
    })
}

/// Why the next AI can't be asked here, if so.
fn cannot_ask(ai: Option<Ai>, ais: &[Ai]) -> Option<String> {
    match ai {
        Some(a) if ais.contains(&a) => None,
        Some(a) if !ais.is_empty() => Some(crate::trf!(
            "{} ne peut pas être interrogée sur cet ordinateur : choisis une autre IA.",
            "{} can't be asked on this computer: choose another AI.",
            a.label()
        )),
        _ if !ais.is_empty() => Some(
            crate::tr!(
                "Choisis une IA pour chaque rôle.",
                "Choose an AI for each role."
            )
            .into(),
        ),
        _ => Some(
            crate::tr!(
                "Aucune IA branchée ne peut débattre : branche-en une dans Réglages › IA et comptes.",
                "No AI plugged in can debate: plug one in Settings › AI and accounts."
            )
            .into(),
        ),
    }
}

/// Puts the answers that arrived in their debates. True when a debate changed, and the ids of
/// those whose other role now answers.
fn receive(ws: &mut Workspace, state: &mut Debates) -> (bool, Vec<String>) {
    let (mut changed, mut go_on) = (false, vec![]);
    let failed = &mut state.failed;
    state.jobs.retain(|j| {
        // Another space is shown: its answer waits for the debate to be back.
        let Some(d) = ws.debates.iter_mut().find(|d| d.id == j.debate) else {
            return true;
        };
        let Some(answer) = j.slot.lock_or_recover().take() else {
            return true;
        };
        // Decided, or answered by another copy meanwhile: nothing to add.
        let expected = match j.what {
            What::Argue(round, side) => d.turn() == Some((round, side)),
            What::Conclude => d.turn().is_none(),
        };
        if d.status != Status::Debating || !expected {
            return false;
        }
        let done = answer.map_err(why_not).and_then(|text| match j.what {
            What::Argue(_, side) => d.argue(side, &text, j.ai.key()),
            What::Conclude => {
                let mut s = ask::read_synthesis(&text).ok_or_else(|| {
                    crate::tr!(
                        "sa synthèse n'a pas pu être lue",
                        "its synthesis couldn't be read"
                    )
                    .to_string()
                })?;
                s.ai = j.ai.key().into();
                d.conclude(s)
            }
        });
        match done {
            Ok(()) => {
                changed = true;
                if matches!(j.what, What::Argue(_, Side::First)) {
                    go_on.push(d.id.clone());
                }
            }
            Err(why) => {
                let name = j.ai.label();
                let why = crate::trf!(
                    "{name} n'a pas répondu : {why}",
                    "{name} didn't answer: {why}"
                );
                failed.insert(d.id.clone(), why);
            }
        }
        false
    });
    (changed, go_on)
}

/// Accepts the debate, or gives its proposal up; notes it as a decision of its project, brings
/// the idea it comes from up to date, and closes the task it gives up. Err: why not.
fn settle(ws: &mut Workspace, id: &str, accept: bool, author: &str) -> Result<(), String> {
    let d = ws
        .debates
        .iter_mut()
        .find(|d| d.id == id)
        .ok_or_else(|| crate::tr!("Débat introuvable.", "Debate not found.").to_string())?;
    let mut settled = d.clone();
    settled.decide(accept)?;
    if let Some(p) = ws
        .pages
        .iter_mut()
        .find(|p| p.id == settled.project && !p.trashed)
        && let Some(pr) = p.project.as_mut()
    {
        if accept && pr.read_only {
            return Err(crate::tr!(
                "Ce projet est en lecture seule.",
                "This project is read-only."
            )
            .into());
        }
        // Giving up is always possible, noted where it can be.
        if !pr.read_only {
            let s = settled.synthesis.clone().unwrap_or_default();
            let text = if accept {
                format!("**{}**\n\n{}", settled.subject, s.recommendation)
            } else {
                crate::trf!(
                    "Proposition abandonnée après débat : **{}**",
                    "Proposal given up after a debate: **{}**",
                    settled.subject
                )
            };
            // Giving up is the person's own choice, whatever the arbiter advised.
            let by = if accept { ai_name(&s.ai) } else { "" };
            chat_actions::add_decision(pr, &text, author, by);
            p.touch();
        }
    }
    let idea = settled.idea.clone();
    *d = settled;
    if let Some(idea) = idea {
        start::follow_idea(ws, &idea);
    }
    if !accept {
        start::close_tasks(ws, id);
    }
    Ok(())
}

/// Debate `d` accepted: its recommendation becomes the draft of the answer to the question it
/// comes from. False when there is none waiting, or when an answer is already started.
fn draft_answer(ctx: &egui::Context, ws: &Workspace, d: &Debate) -> bool {
    let question = ws
        .inbox
        .iter()
        .find(|m| !d.question.is_empty() && m.id == d.question && m.waits_for_person());
    let (Some(m), Some(s)) = (question, &d.synthesis) else {
        return false;
    };
    ctx.data_mut(|data| {
        let draft = data.get_temp_mut_or_default::<String>(orch_ui::answer_draft(&m.id));
        let free = draft.trim().is_empty();
        if free {
            *draft = s.recommendation.clone();
        }
        free
    })
}

/// The text the tasks are made from: the proposal, the recommendation and the risks.
fn tasks_text(d: &Debate, s: &Synthesis) -> String {
    let mut text = format!("{}\n\n{}", d.subject, s.recommendation);
    if !s.risks.is_empty() {
        text.push_str(crate::tr!("\n\nRisques à couvrir :", "\n\nRisks to cover:"));
        for r in &s.risks {
            text.push_str(&format!("\n- {r}"));
        }
    }
    text
}

fn label(ui: &mut egui::Ui, s: &str, font: FontId, color: Color32) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(s).font(font).color(color)).wrap())
}

fn caption(ui: &mut egui::Ui, s: &str) -> egui::Response {
    label(ui, s, typo::text(typo::CAPTION), palette::TEXT_FAINT)
}

/// The project a debate is about, unless it is gone.
fn project_of<'a>(d: &Debate, ws: &'a Workspace) -> Option<&'a Page> {
    ws.page(&d.project)
        .filter(|p| !p.trashed && p.project.is_some())
}

/// « En débat · Site · Tour 2 sur 3 », after a dot of its state.
fn facts(ui: &mut egui::Ui, d: &Debate, ws: &Workspace) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // The words beside it say the state.
        let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(kit::DOT), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center(), kit::DOT / 2.0, status_color(d.status));
        let mut said = vec![d.status.label().to_string()];
        said.extend(project_of(d, ws).map(|p| p.display_title()));
        if d.status == Status::Debating {
            said.push(match d.turn() {
                Some((n, _)) => crate::trf!("Tour {n} sur {}", "Round {n} of {}", d.rounds),
                None => crate::tr!("Synthèse à écrire", "Synthesis to write").into(),
            });
        }
        said.push(chrome::relative_time(d.updated));
        ui.add(
            egui::Label::new(
                RichText::new(said.join(" · "))
                    .font(typo::text(13.0))
                    .color(palette::TEXT_SECOND),
            )
            .truncate(),
        );
    });
}

/// The list: what waits for a decision first, then the debates going on, then the others; the
/// most recent first.
fn list(ui: &mut egui::Ui, ws: &Workspace) -> Option<Act> {
    let mut act = None;
    label(
        ui,
        crate::tr!("Débats", "Debates"),
        typo::title(typo::SCREEN_TITLE),
        palette::TEXT,
    );
    label(
        ui,
        crate::tr!(
            "Deux IA aux rôles opposés discutent d'une proposition, une synthèse suit, et tu tranches.",
            "Two AIs in opposite roles discuss a proposal, a synthesis follows, and you decide."
        ),
        typo::text(typo::TEXT),
        palette::TEXT_SECOND,
    );
    caption(
        ui,
        crate::tr!(
            "Un débat se lance depuis une idée, une question de la boîte de réception, une nouvelle tâche, ou avec « /débat » dans la discussion.",
            "A debate starts from an idea, a question of the inbox, a new task, or with “/debate” in the discussion."
        ),
    );
    if small_button(ui, crate::tr!("Idées de fonctionnalités", "Feature ideas")) {
        act = Some(Act::Ideas);
    }
    ui.add_space(12.0);
    if ws.debates.is_empty() {
        kit::card(ui, |ui| {
            label(
                ui,
                crate::tr!("Aucun débat pour l'instant.", "No debate yet."),
                typo::text(typo::TEXT),
                palette::TEXT_FAINT,
            )
        });
    }
    let mut debates: Vec<&Debate> = ws.debates.iter().collect();
    debates.sort_by_key(|d| {
        let order = match d.status {
            Status::ToDecide => 0,
            Status::Debating => 1,
            Status::Accepted | Status::Dropped => 2,
        };
        (order, std::cmp::Reverse(d.updated))
    });
    for d in debates {
        ui.push_id(&d.id, |ui| {
            let name = crate::trf!("Ouvrir le débat « {} »", "Open the debate “{}”", d.subject);
            let card = kit::card_button(ui, &name, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(&d.subject)
                            .font(typo::semibold(typo::CARD_TITLE))
                            .color(palette::TEXT),
                    )
                    .wrap()
                    .selectable(false),
                );
                facts(ui, d, ws);
            });
            if card.response.clicked() {
                act = Some(Act::Open(d.id.clone()));
            }
        });
        ui.add_space(4.0);
    }
    act
}

/// One or two cells side by side, or one under the other on a narrow screen.
fn pair(ui: &mut egui::Ui, wide: bool, mut cell: impl FnMut(&mut egui::Ui, Side)) {
    if !wide {
        for side in Side::ALL {
            ui.push_id(side as u8, |ui| cell(ui, side));
        }
        return;
    }
    let w = (ui.available_width() - GAP) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for side in Side::ALL {
            ui.push_id(side as u8, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    cell(ui, side);
                })
            });
        }
    });
}

/// The head of a role's column: its AI's chip, its name, and the menu of its AI while it can
/// still be changed (`ais` empty: it can't).
fn role_head(ui: &mut egui::Ui, d: &Debate, side: Side, ais: &[Ai], fixed: bool) -> Option<Act> {
    let mut act = None;
    let role = d.role(side);
    let ai = holder(d, side, ais);
    let shown = match ai {
        Some(a) => a.label(),
        None if role.ai.is_empty() => crate::tr!("Aucune IA", "No AI"),
        None => &role.ai,
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        kit::member_chip(
            ui,
            &kit::Member {
                name: shown,
                ai: Some(ai_color(ai.map_or("", Ai::key))),
            },
            36.0,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            label(
                ui,
                &role.name,
                typo::semibold(typo::CARD_TITLE),
                palette::TEXT,
            );
            if fixed || ais.is_empty() {
                label(ui, shown, typo::text(13.0), palette::TEXT_SECOND);
                return;
            }
            let r = egui::ComboBox::from_id_salt("debate-ai")
                .selected_text(RichText::new(shown).font(typo::medium(12.5)))
                .show_ui(ui, |ui| {
                    for a in ais {
                        if ui.selectable_label(ai == Some(*a), a.label()).clicked() {
                            act = Some(Act::SetAi(side, *a));
                        }
                    }
                });
            let said = crate::trf!("IA de « {} » : {shown}", "AI of “{}”: {shown}", role.name);
            r.response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &said));
        });
    });
    act
}

/// An argument; under its role's name on a narrow screen, where the columns are gone.
fn argument(ui: &mut egui::Ui, d: &Debate, a: &Argument, wide: bool) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let by = format!("{} · {}", ai_name(&a.ai), chrome::relative_time(a.at));
        if !wide {
            label(
                ui,
                &d.role(a.side).name,
                typo::semibold(13.0),
                palette::TEXT,
            );
        }
        caption(ui, &by);
        super::rich::markdown(ui, &a.text, 13.5, &tone(true));
    });
}

/// An AI at work: a wheel and what it does.
fn working(ui: &mut egui::Ui, line: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0).color(palette::ACCENT_LIGHT));
        ui.add_space(4.0);
        label(ui, line, typo::text(13.0), palette::TEXT_SECOND);
    });
}

/// The rounds, one row each: what both roles said, and who is answering.
fn rounds(ui: &mut egui::Ui, d: &Debate, job: Option<(What, Ai)>, wide: bool) {
    let said = d.arguments.iter().map(|a| a.round).max().unwrap_or(0);
    let answering = match job {
        Some((What::Argue(round, side), ai)) => Some((round, side, ai)),
        _ => None,
    };
    for round in 1..=said.max(answering.map_or(0, |(r, ..)| r)) {
        ui.add_space(8.0);
        label(
            ui,
            &crate::trf!("Tour {round}", "Round {round}"),
            typo::semibold(13.0),
            palette::TEXT_FAINT,
        );
        ui.push_id(round, |ui| {
            pair(ui, wide, |ui, side| {
                if let Some(a) = d.argument(round, side) {
                    argument(ui, d, a, wide);
                } else if let Some((_, _, ai)) =
                    answering.filter(|(r, s, _)| (*r, *s) == (round, side))
                {
                    let line = crate::trf!(
                        "{} prépare son argument…",
                        "{} is preparing its argument…",
                        ai.label()
                    );
                    kit::card(ui, |ui| working(ui, &line));
                }
            });
        });
    }
}

/// « Tour suivant » or « Écrire la synthèse », with what it asks of the AIs, or why it can't.
fn next_step(ui: &mut egui::Ui, d: &Debate, ais: &[Ai], failed: Option<&str>) -> Option<Act> {
    let (what, ai) = next(d, ais)?;
    let mut act = None;
    ui.add_space(12.0);
    if let Some(why) = failed {
        label(ui, why, typo::text(13.0), palette::SENT_BACK);
    }
    // Both AIs of the round are needed, not only the next one.
    let sides: &[Side] = match what {
        What::Argue(_, Side::First) => &Side::ALL,
        What::Argue(_, Side::Second) => &[Side::Second],
        What::Conclude => &[],
    };
    let blocked = cannot_ask(ai, ais).or_else(|| {
        sides
            .iter()
            .find_map(|s| cannot_ask(holder(d, *s, ais), ais))
    });
    let name = match what {
        What::Argue(..) => crate::tr!("Tour suivant", "Next round"),
        What::Conclude => crate::tr!("Écrire la synthèse", "Write the synthesis"),
    };
    let hint = blocked.clone().unwrap_or_else(|| match (what, ai) {
        (What::Argue(_, Side::First), _) => crate::tr!(
            "Chaque IA parle une fois, la seconde répond à la première.",
            "Each AI speaks once, the second answers the first."
        )
        .into(),
        (What::Argue(..), Some(a)) => crate::trf!(
            "Il reste la réponse de {} dans ce tour.",
            "{}'s answer is left in this round.",
            a.label()
        ),
        (_, Some(a)) => crate::trf!(
            "Tous les tours sont faits. {} fera l'arbitre.",
            "Every round is over. {} will be the arbiter.",
            a.label()
        ),
        _ => String::new(),
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let button = ui
            .add_enabled_ui(blocked.is_none(), |ui| kit::button(ui, name, true))
            .inner;
        if button.clicked() {
            act = Some(Act::Next);
        }
        let ink = if blocked.is_some() {
            palette::BLOCKED
        } else {
            palette::TEXT_FAINT
        };
        label(ui, &hint, typo::text(13.0), ink);
    });
    act
}

/// The synthesis: what they agree on, what they don't, the risks; then the recommendation.
fn synthesis(ui: &mut egui::Ui, s: &Synthesis, wide: bool) {
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        label(
            ui,
            crate::tr!("Synthèse", "Synthesis"),
            typo::title(20.0),
            palette::TEXT,
        );
        let by = crate::trf!("par {}", "by {}", ai_name(&s.ai));
        caption(ui, &by);
    });
    let blocks = [
        (
            crate::tr!("Points d'accord", "Agreements"),
            palette::DONE,
            &s.agreements,
        ),
        (
            crate::tr!("Désaccords", "Disagreements"),
            palette::SENT_BACK,
            &s.disagreements,
        ),
        (crate::tr!("Risques", "Risks"), palette::BLOCKED, &s.risks),
    ];
    let block = |ui: &mut egui::Ui, (title, color, points): (&str, Color32, &Vec<String>)| {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            label(ui, title, typo::semibold(typo::TEXT), color);
            if points.is_empty() {
                caption(ui, crate::tr!("Rien à signaler.", "Nothing to report."));
            }
            for p in points {
                super::rich::markdown(ui, &format!("- {p}"), 13.5, &tone(true));
            }
        });
    };
    if wide {
        let w = (ui.available_width() - 2.0 * GAP) / 3.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for b in blocks {
                ui.push_id(b.0, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        block(ui, b);
                    })
                });
            }
        });
    } else {
        for b in blocks {
            ui.push_id(b.0, |ui| block(ui, b));
        }
    }
    ui.add_space(4.0);
    kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::ACCENT))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            label(
                ui,
                crate::tr!("Recommandation", "Recommendation"),
                typo::semibold(typo::TEXT),
                palette::ACCENT_LIGHT,
            );
            super::rich::markdown(ui, &s.recommendation, 14.0, &tone(true));
        });
}

/// What the person makes of the debate: a decision, tasks, another debate, or nothing.
fn decisions(ui: &mut egui::Ui, d: &Debate, state: &mut Debates, data: &Data) -> Option<Act> {
    let mut act = None;
    let mut unfolded = false;
    let project = project_of(d, data.ws);
    let writable = project
        .and_then(|p| p.project.as_ref())
        .is_some_and(|pr| !pr.read_only);
    ui.add_space(16.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        if d.status == Status::ToDecide
            && kit::button(
                ui,
                crate::tr!("En faire une décision", "Make it a decision"),
                true,
            )
            .on_hover_text(match project {
                Some(p) => crate::trf!(
                    "Accepte la proposition et note la recommandation dans les décisions de « {} ».",
                    "Accepts the proposal and notes the recommendation in the decisions of “{}”.",
                    p.display_title()
                ),
                None => crate::tr!(
                    "Accepte la proposition. Ce débat n'est lié à aucun projet où noter la décision.",
                    "Accepts the proposal. This debate has no project to note the decision in."
                )
                .into(),
            })
            .clicked()
        {
            act = Some(Act::Accept);
        }
        if d.synthesis.is_some() && d.status != Status::Dropped {
            let (name, tip) = if data.tasking {
                (
                    crate::tr!("Création des tâches…", "Creating the tasks…"),
                    crate::tr!(
                        "Une IA découpe la recommandation en tâches.",
                        "An AI is splitting the recommendation into tasks."
                    ),
                )
            } else if writable {
                (
                    crate::tr!("Créer les tâches", "Create the tasks"),
                    crate::tr!(
                        "Une IA découpe la recommandation en tâches, que tu valides dans le projet.",
                        "An AI splits the recommendation into tasks, which you validate in the project."
                    ),
                )
            } else {
                (
                    crate::tr!("Créer les tâches", "Create the tasks"),
                    crate::tr!(
                        "Ce débat n'est lié à aucun projet modifiable.",
                        "This debate has no project that can be changed."
                    ),
                )
            };
            let r = ui
                .add_enabled_ui(writable && !data.tasking, |ui| kit::button(ui, name, false))
                .inner
                .on_hover_text(tip)
                .on_disabled_hover_text(tip);
            if r.clicked() {
                act = Some(Act::Tasks);
            }
        }
        let relaunch = crate::tr!("Relancer avec d'autres rôles", "Start again with other roles");
        if kit::button(ui, relaunch, false).clicked() {
            state.again = match state.again {
                Some(_) => None,
                None => Some([d.first.name.clone(), d.second.name.clone()]),
            };
            unfolded = state.again.is_some();
        }
        if !d.status.settled() {
            let name = if state.dropping {
                crate::tr!("Confirmer l'abandon", "Confirm giving up")
            } else {
                crate::tr!("Abandonner la proposition", "Give the proposal up")
            };
            if kit::button(ui, name, false).clicked() {
                if state.dropping {
                    act = Some(Act::Drop);
                } else {
                    state.dropping = true;
                }
            }
            if state.dropping
                && kit::button(ui, crate::tr!("Garder", "Keep it"), false).clicked()
            {
                state.dropping = false;
            }
        }
    });
    if let Some(roles) = &mut state.again {
        ui.add_space(8.0);
        let top = ui.cursor().min;
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            label(
                ui,
                crate::tr!(
                    "Un nouveau débat sur la même proposition ; celui-ci reste dans la liste.",
                    "A new debate on the same proposal; this one stays in the list."
                ),
                typo::text(13.0),
                palette::TEXT_SECOND,
            );
            let titles = [
                crate::tr!("Premier rôle", "First role"),
                crate::tr!("Second rôle", "Second role"),
            ];
            for (title, name) in titles.into_iter().zip(roles.iter_mut()) {
                let l = caption(ui, title);
                ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(ROLE_MAX)
                        .font(typo::text(13.5))
                        .margin(egui::Margin::symmetric(10, 8))
                        .desired_width(360.0f32.min(ui.available_width() - 24.0)),
                )
                .labelled_by(l.id);
            }
            let [first, second] = roles.clone().map(|r| r.trim().to_string());
            let same = (first.as_str(), second.as_str())
                == (d.first.name.as_str(), d.second.name.as_str());
            let ready = !first.is_empty() && !second.is_empty() && first != second && !same;
            let start = ui
                .add_enabled_ui(ready, |ui| {
                    kit::button(
                        ui,
                        crate::tr!("Relancer le débat", "Start the debate again"),
                        true,
                    )
                })
                .inner;
            if start.clicked() {
                act = Some(Act::Again(first, second));
            }
        });
        // The buttons are often at the bottom of the window: without this, the form would
        // open below it and the click would seem to do nothing.
        if unfolded {
            ui.scroll_to_rect(egui::Rect::from_min_max(top, ui.min_rect().max), None);
        }
    }
    act
}

/// The debate opened.
fn debate(ui: &mut egui::Ui, d: &Debate, state: &mut Debates, data: &Data) -> Option<Act> {
    let mut act = None;
    let wide = ui.available_width() >= TWO_COLUMNS_W;
    let job = state
        .jobs
        .iter()
        .find(|j| j.debate == d.id)
        .map(|j| (j.what, j.ai));
    if small_button(ui, crate::tr!("Tous les débats", "All the debates")) {
        act = Some(Act::Back);
    }
    ui.add_space(4.0);
    label(ui, &d.subject, typo::title(24.0), palette::TEXT);
    facts(ui, d, data.ws);
    if !d.details.is_empty() {
        egui::CollapsingHeader::new(
            RichText::new(crate::tr!(
                "Précisions données aux IA",
                "Details given to the AIs"
            ))
            .font(typo::text(13.0))
            .color(palette::TEXT_SECOND),
        )
        .id_salt(("debate-details", &d.id))
        .show(ui, |ui| {
            super::rich::markdown(ui, &d.details, 13.5, &tone(true));
        });
    }
    ui.add_space(12.0);
    let fixed = job.is_some() || d.turn().is_none() || d.status != Status::Debating;
    pair(ui, wide, |ui, side| {
        if let Some(a) = role_head(ui, d, side, &data.ais, fixed) {
            act = Some(a);
        }
    });
    rounds(ui, d, job, wide);
    match job {
        Some((What::Conclude, ai)) => {
            ui.add_space(12.0);
            let line = crate::trf!(
                "{} écrit la synthèse…",
                "{} is writing the synthesis…",
                ai.label()
            );
            working(ui, &line);
        }
        Some(_) => {}
        None => {
            let failed = state.failed.get(&d.id).map(String::as_str);
            act = act.or(next_step(ui, d, &data.ais, failed));
        }
    }
    if let Some(s) = &d.synthesis {
        synthesis(ui, s, wide);
    }
    act.or(decisions(ui, d, state, data))
}

/// The whole screen, centred.
fn screen(ui: &mut egui::Ui, state: &mut Debates, data: &Data) -> Option<Act> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut act = None;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            let open = state.open.clone();
            let shown = data
                .ws
                .debates
                .iter()
                .find(|d| Some(&d.id) == open.as_ref());
            act = match shown {
                Some(d) => debate(ui, d, state, data),
                None => list(ui, data.ws),
            };
            // The AI bubble never hides the last buttons.
            ui.add_space(parts::BALL_ROOM);
        });
    });
    act
}

impl NotesApp {
    /// The debate on screen, when one is open.
    pub(super) fn debate_shown(&self) -> Option<&Debate> {
        let id = self.debates.open.as_deref()?;
        (self.view == View::Debates)
            .then(|| self.ws.debates.iter().find(|d| d.id == id))
            .flatten()
    }

    /// Shows debate `id` (the discussion's cards).
    pub(super) fn show_debate(&mut self, id: String) {
        self.view = View::Debates;
        self.debates.show(Some(id));
    }

    /// Shows the debate just started (`debate::start`), or says why there is none.
    pub(super) fn show_started(&mut self, made: Result<String, String>) {
        match made {
            Ok(id) => {
                self.dirty_since.get_or_insert_with(Instant::now);
                self.show_debate(id);
            }
            Err(why) => self.fail(why),
        }
    }

    /// « Débats » in the navigation column: the list.
    pub(super) fn show_debates(&mut self) {
        self.view = View::Debates;
        self.debates.show(None);
    }

    /// Takes in what the AIs answered, whatever the screen shown; the second role answers the
    /// first without being asked again.
    pub(super) fn debate_tick(&mut self, ctx: &egui::Context) {
        if self.debates.jobs.is_empty() {
            return;
        }
        let (changed, go_on) = receive(&mut self.ws, &mut self.debates);
        if changed {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        for id in go_on {
            self.debate_next(ctx, &id);
        }
        ctx.request_repaint_after(Duration::from_millis(300));
    }

    /// The AIs that can be asked here.
    pub(super) fn debate_ais(&self) -> Vec<Ai> {
        let space = crate::space::current();
        askable(&self.ais.plugged(), |k| space.may_run(k))
    }

    /// Asks the AI that comes next in debate `id`, in the background.
    fn debate_next(&mut self, ctx: &egui::Context, id: &str) {
        if self.debates.jobs.iter().any(|j| j.debate == id) {
            return;
        }
        let ais = self.debate_ais();
        let Some(d) = self.ws.debates.iter_mut().find(|d| d.id == id) else {
            return;
        };
        let Some((what, ai)) = next(d, &ais) else {
            return;
        };
        if let Some(why) = cannot_ask(ai, &ais) {
            self.debates.failed.insert(id.into(), why);
            return;
        }
        let Some((ai, tool)) = ai.and_then(|a| Some((a, Tool::from_name(a.key())?))) else {
            return;
        };
        // The AIs proposed are the ones that speak: kept, so they stay the same to the end.
        if matches!(what, What::Argue(..)) {
            for side in Side::ALL {
                if let Some(a) = holder(d, side, &ais) {
                    d.role_mut(side).ai = a.key().into();
                }
            }
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        let d = d.clone();
        let project = project_of(&d, &self.ws);
        let title = project.map(|p| p.display_title());
        let folder = readable_folder(&self.ws, project.map(|p| p.id.as_str()));
        let prompt = match what {
            What::Argue(round, side) => {
                ask::argue_prompt(&d, round, side, title.as_deref(), folder.as_deref())
            }
            What::Conclude => ask::synthesis_prompt(&d, title.as_deref(), folder.as_deref()),
        };
        self.debates.failed.remove(id);
        self.debates.jobs.push(Job {
            debate: id.into(),
            what,
            ai,
            slot: ask_reading(ctx, tool, prompt, folder),
        });
    }

    /// « Créer les tâches »: the task the debate is about gets its sub-tasks, once; without one,
    /// an AI splits the recommendation. Its proposals wait in the project's steps, where the
    /// person chooses.
    fn debate_tasks(&mut self, ctx: &egui::Context, d: &Debate, actions: &mut Vec<Action>) {
        if let Some(task) = task_of(&self.ws, &d.id) {
            let page = match task {
                Linked::Waiting(page, group) => {
                    self.prepare_debated(ctx, &page, &group);
                    page
                }
                Linked::Started(page) => {
                    self.ack(crate::tr!(
                        "Les sous-tâches de ce débat sont déjà dans le projet.",
                        "The sub-tasks of this debate are already in the project."
                    ));
                    page
                }
            };
            projects::show_steps(ctx, &page);
            projects::show_new_task(ctx, &page);
            actions.push(Action::Open(page));
            return;
        }
        let (Some(p), Some(s)) = (project_of(d, &self.ws), &d.synthesis) else {
            return;
        };
        let Some(pr) = &p.project else {
            return;
        };
        ai_fill::request(
            ctx,
            ai_fill::AiReq::Tasks {
                page_id: p.id.clone(),
                folder: pr.folder.clone(),
                existing: pr.steps.iter().map(|s| s.title.clone()).collect(),
                prefer: None,
                text: Some(tasks_text(d, s)),
                images: vec![],
            },
        );
        projects::show_steps(ctx, &p.id);
        actions.push(Action::Open(p.id.clone()));
    }

    pub(super) fn debates_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let shown = self.debate_shown().cloned();
        let mut state = std::mem::take(&mut self.debates);
        let data = Data {
            ws: &self.ws,
            ais: self.debate_ais(),
            tasking: shown.as_ref().is_some_and(|d| match task_of(&self.ws, &d.id) {
                Some(Linked::Waiting(page, group)) => self.ai.sorting_group(&page, &group),
                Some(Linked::Started(_)) => false,
                None => self.ai.tasking(&d.project),
            }),
        };
        let act = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("debates", state.open.as_deref()))
            .show(ui, |ui| screen(ui, &mut state, &data))
            .inner;
        self.debates = state;
        match (act, shown) {
            (Some(Act::Open(id)), _) => self.debates.show(Some(id)),
            (Some(Act::Back), _) => self.debates.show(None),
            (Some(Act::Ideas), _) => {
                let there = start::ideas_page(&self.ws).map(|p| p.id.clone());
                let id = there.unwrap_or_else(|| {
                    self.dirty_since.get_or_insert_with(Instant::now);
                    start::create_ideas(&mut self.ws)
                });
                actions.push(Action::Open(id));
            }
            (Some(act), Some(d)) => self.debate_act(&ctx, act, &d, actions),
            _ => {}
        }
    }

    /// What a click on debate `d` does.
    fn debate_act(&mut self, ctx: &egui::Context, act: Act, d: &Debate, actions: &mut Vec<Action>) {
        let done = match act {
            Act::Open(_) | Act::Back | Act::Ideas => return,
            Act::Next => return self.debate_next(ctx, &d.id),
            Act::Tasks => return self.debate_tasks(ctx, d, actions),
            Act::Accept => {
                let author = self.my_name();
                settle(&mut self.ws, &d.id, true, &author).map(|()| {
                    if let Some(Linked::Waiting(page, group)) = task_of(&self.ws, &d.id) {
                        self.prepare_debated(ctx, &page, &group);
                        self.ack(crate::tr!(
                            "Décision notée. Les sous-tâches à valider arrivent dans la boîte de réception.",
                            "Decision noted. The sub-tasks to accept are coming to the inbox."
                        ));
                    } else if draft_answer(ctx, &self.ws, d) {
                        self.ack(crate::tr!(
                            "Proposition acceptée. La réponse à la question est prête dans la boîte de réception : relis-la et envoie-la.",
                            "Proposal accepted. The answer to the question is ready in the inbox: read it over and send it."
                        ));
                    } else if project_of(d, &self.ws).is_some() {
                        let said = crate::tr!(
                            "Décision notée dans le projet.",
                            "Decision noted in the project."
                        );
                        self.ack(said);
                    }
                })
            }
            Act::Again(first, second) => {
                let again = d.again(&first, &second);
                self.debates.show(Some(again.id.clone()));
                if let Some(Linked::Waiting(page, group)) = task_of(&self.ws, &d.id) {
                    self.forget_debated(&page, &group);
                }
                start::follow_tasks(&mut self.ws, &d.id, &again.id);
                self.ws.debates.push(again);
                if let Some(idea) = &d.idea {
                    start::follow_idea(&mut self.ws, idea);
                }
                Ok(())
            }
            Act::SetAi(side, ai) => self.change_debate(&d.id, |d| {
                d.role_mut(side).ai = ai.key().into();
                d.updated = crate::model::now_ms();
                Ok(())
            }),
            Act::Drop => {
                self.debates.dropping = false;
                let author = self.my_name();
                let task = matches!(task_of(&self.ws, &d.id), Some(Linked::Waiting(..)));
                settle(&mut self.ws, &d.id, false, &author).map(|()| {
                    if task {
                        self.ack(crate::tr!(
                            "Proposition abandonnée. Sa tâche est fermée, tu peux la rouvrir dans le projet.",
                            "Proposal given up. Its task is closed, you can open it again in the project."
                        ));
                    }
                })
            }
        };
        match done {
            Ok(()) => {
                self.debates.failed.remove(&d.id);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Err(why) => self.fail(why),
        }
    }

    fn change_debate(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Debate) -> Result<(), String>,
    ) -> Result<(), String> {
        match self.ws.debates.iter_mut().find(|d| d.id == id) {
            Some(d) => change(d),
            None => Ok(()),
        }
    }
}

impl Debates {
    /// An AI is speaking in debate `id`.
    pub(super) fn answering(&self, id: &str) -> bool {
        self.jobs.iter().any(|j| j.debate == id)
    }

    /// Shows debate `id`, or the list: what was being typed for another one is forgotten.
    fn show(&mut self, id: Option<String>) {
        self.open = id;
        self.again = None;
        self.dropping = false;
    }
}

#[cfg(test)]
mod tests;
