//! The « Vue d'ensemble » tab of a project's page, on two columns.
//! The main one: the question of an AI waiting for the person, a button per option and the
//! recommended one marked; the maestro's plan while it waits for an approval; the next steps,
//! a column per team; then the last commits and the latest decisions side by side. The one on
//! the right: the sessions at work now, and the state of play (done, in progress, blocking, a
//! sentence each). On a narrow page, one column. A card with nothing to say isn't drawn.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::git::Commit;
use crate::model::InboxMsg;
use crate::project::{Decision, Step};

/// Under this width, everything goes in one column.
const TWO_COLUMNS: f32 = 1000.0;
/// The right column: a quarter of the width, but never narrower than this.
const SIDE_W: f32 = 340.0;
/// Between two cards, and between the two columns.
const GAP: f32 = 16.0;
/// The longest an option's button says; the whole option shows on hover.
const OPTION_CHARS: usize = 70;
/// The most lines of a question before it is cut (all of it on hover).
const QUESTION_LINES: usize = 4;
/// The most live sessions listed, the others counted.
const SESSIONS_SHOWN: usize = 5;
/// The open steps shown for each team.
const STEPS_SHOWN: usize = 2;
/// The narrowest a team's column of steps gets before the next team goes under.
const TEAM_W: f32 = 180.0;
/// The last commits, and the latest decisions, listed.
const NEWS_SHOWN: usize = 4;

/// What the question's head asks for.
#[derive(Debug, PartialEq)]
enum Asked {
    /// (inbox message id, answer): an option clicked, or an answer written.
    Answer(String, String),
    /// « Voir les N autres » or « Ouvrir dans la boîte de réception ».
    Inbox,
}

/// The width of the main column and of the right one, on a page `w` wide; None: one column.
fn columns(w: f32) -> Option<(f32, f32)> {
    (w >= TWO_COLUMNS).then(|| {
        let side = ((w - GAP) / 4.0).max(SIDE_W);
        (w - GAP - side, side)
    })
}

/// The overview of the project of `cx`.
pub(super) fn overview(ui: &mut egui::Ui, cx: &mut Cx) {
    let folder = cx.pr.folder.trim().to_string();
    let commits = if cx.pr.has_module(Module::Git) {
        cx.vers.last_commits(&folder, NEWS_SHOWN, ui.ctx())
    } else {
        vec![]
    };
    let sessions = live_rows(cx);
    let digest = Digest::of(&cx.pr.summary);
    let main = !commits.is_empty()
        || !cx.pr.decisions.is_empty()
        || cx.pr.steps.iter().any(|s| s.status != StepStatus::Done)
        || cx.questions.iter().any(|m| m.answer.trim().is_empty())
        || cx.ai.planning(cx.page_id)
        || cx.ai.plans.contains_key(cx.page_id);
    let side = !sessions.is_empty() || !digest.is_empty();
    if !main && !side {
        faint(
            ui,
            crate::tr!(
                "Rien à montrer pour l'instant : ajoute une étape, ou lance une IA sur ce projet.",
                "Nothing to show yet: add a step, or start an AI on this project."
            ),
        );
        return;
    }
    // A column with nothing in it leaves the whole width to the other.
    match columns(ui.available_width()).filter(|_| main && side) {
        Some((main_w, side_w)) => {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                ui.vertical(|ui| {
                    ui.set_width(main_w);
                    main_column(ui, cx, &commits, true);
                });
                ui.vertical(|ui| {
                    ui.set_width(side_w);
                    side_column(ui, cx, &sessions, &digest);
                });
            });
        }
        None => {
            let wide = ui.available_width() >= TWO_COLUMNS;
            if main {
                main_column(ui, cx, &commits, wide);
            }
            if side {
                side_column(ui, cx, &sessions, &digest);
            }
        }
    }
}

/// The question, the maestro's plan, the next steps, then the last commits and the latest
/// decisions, side by side when `pair`. Each card leaves `GAP` under it.
fn main_column(ui: &mut egui::Ui, cx: &mut Cx, commits: &[Commit], pair: bool) {
    let waiting: Vec<&InboxMsg> = cx
        .questions
        .iter()
        .filter(|m| m.answer.trim().is_empty())
        .collect();
    if let Some(m) = waiting.first() {
        match question_head(ui, m, waiting.len() - 1, cx.t) {
            Some(Asked::Answer(id, text)) => *cx.answered = Some((id, text)),
            Some(Asked::Inbox) => cx.actions.push(Action::ShowInbox),
            None => {}
        }
        gap(ui);
    }
    if plan_card(ui, cx) {
        gap(ui);
    }
    let teams = team_steps::cards(&cx.teams);
    let next = next_steps(&cx.pr.steps, &teams);
    if !next.is_empty() {
        match steps_next_card(ui, &next) {
            Some(Next::Step(id)) => show_step_details(ui.ctx(), cx.page_id, &id),
            Some(Next::All) => {
                let key = egui::Id::unique(("project-tab", cx.page_id));
                ui.data_mut(|d| d.insert_temp(key, ProjectTab::Steps));
            }
            None => {}
        }
        gap(ui);
    }
    news_cards(ui, cx.page_id, commits, &latest_decisions(&cx.pr.decisions), pair);
}

/// Leaves `GAP` under a card, the room `ui` puts after every item included.
fn gap(ui: &mut egui::Ui) {
    ui.add_space((GAP - ui.spacing().item_spacing.y).max(0.0));
}

/// « Derniers changements » and « Décisions récentes », those that hold something, side by
/// side when `pair`.
fn news_cards(
    ui: &mut egui::Ui,
    page_id: &str,
    commits: &[Commit],
    decisions: &[&Decision],
    pair: bool,
) {
    if !pair || commits.is_empty() || decisions.is_empty() {
        if !commits.is_empty() {
            commits_card(ui, commits, 0.0);
            gap(ui);
        }
        if !decisions.is_empty() {
            decisions_card(ui, decisions, 0.0);
            gap(ui);
        }
        return;
    }
    // Side by side, the two cards end on the same line: the shorter one is stretched to the
    // taller one's height, measured on the frame before. What they hold is measured without
    // the stretch, so that they shrink back when it does.
    let key = egui::Id::unique(("overview-cards", page_id));
    let tallest: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
    let cw = (ui.available_width() - GAP) / 2.0;
    let now = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let a = ui.vertical(|ui| {
                ui.set_width(cw);
                commits_card(ui, commits, tallest)
            });
            let b = ui.vertical(|ui| {
                ui.set_width(cw);
                decisions_card(ui, decisions, tallest)
            });
            a.inner.max(b.inner)
        })
        .inner;
    if (now - tallest).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, now));
        ui.ctx().request_repaint();
    }
    gap(ui);
}

/// The live sessions, then the state of play.
fn side_column(ui: &mut egui::Ui, cx: &mut Cx, sessions: &[LiveSession], digest: &Digest) {
    if !sessions.is_empty() {
        let mut watch = None;
        sessions_card(ui, sessions, &mut watch);
        if let Some(run) = watch {
            cx.actions.push(Action::WatchRun(run));
        }
        gap(ui);
    }
    if !digest.is_empty() {
        state_card(ui, cx.page_id, &cx.pr.summary, digest, cx.t);
    }
}

/// What a click in « Prochaines étapes » asks.
#[derive(Debug, PartialEq)]
enum Next {
    /// A step: its details.
    Step(String),
    /// « Voir toutes les étapes ».
    All,
}

/// A team's open steps, for « Prochaines étapes ».
struct TeamNext<'a> {
    name: String,
    color: egui::Color32,
    /// Its first ones, those in progress before the others.
    steps: Vec<&'a Step>,
    /// How many are open.
    open: usize,
}

/// The teams with open steps, in the teams' order, then the steps of no team.
fn next_steps<'a>(steps: &'a [Step], teams: &[crate::app::nav_column::NavTeam]) -> Vec<TeamNext<'a>> {
    team_steps::groups(steps, teams, |s| s.team_id.as_deref())
        .into_iter()
        .filter_map(|g| {
            let mut open: Vec<&Step> = g
                .steps
                .into_iter()
                .filter(|s| s.status != StepStatus::Done)
                .collect();
            open.sort_by_key(|s| s.status != StepStatus::Doing);
            let n = open.len();
            open.truncate(STEPS_SHOWN);
            (n > 0).then_some(TeamNext {
                name: g.name,
                color: g.color,
                steps: open,
                open: n,
            })
        })
        .collect()
}

/// Where an open step stands: its colour and its words.
fn step_state(s: &Step) -> (egui::Color32, &'static str) {
    if s.sent_back.is_some() {
        (palette::SENT_BACK, crate::tr!("Renvoyée", "Sent back"))
    } else if s.awaiting_merge() {
        (
            palette::BLOCKED,
            crate::tr!("En attente de fusion", "Waiting for the merge"),
        )
    } else if s.awaiting_choice() {
        (palette::BLOCKED, crate::tr!("Maquette à choisir", "Mockup to choose"))
    } else if s.status == StepStatus::Doing {
        (palette::ACCENT, s.status.label())
    } else {
        (palette::TEXT_FAINT, s.status.label())
    }
}

/// « Prochaines étapes »: a column per team, as many side by side as fit, and the link to
/// all the steps.
fn steps_next_card(ui: &mut egui::Ui, teams: &[TeamNext]) -> Option<Next> {
    let mut asked = None;
    let open = teams.iter().map(|t| t.open).sum();
    let title = crate::tr!("Prochaines étapes", "Next steps");
    overview_card(ui, title, Some(open), 0.0, |ui| {
        let w = ui.available_width();
        let fit = (((w + GAP) / (TEAM_W + GAP)) as usize).max(1);
        let per_row = fit.min(teams.len());
        let cw = (w - GAP * (per_row - 1) as f32) / per_row as f32;
        for row in teams.chunks(per_row) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for t in row {
                    ui.vertical(|ui| {
                        ui.set_width(cw);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        team_head(ui, t);
                        for s in &t.steps {
                            if next_step_row(ui, s) {
                                asked = Some(Next::Step(s.id.clone()));
                            }
                        }
                    });
                }
            });
        }
        if super::link(ui, crate::tr!("Voir toutes les étapes", "See all the steps")) {
            asked = Some(Next::All);
        }
    });
    asked
}

/// A team's name over its steps, after a dot of its colour, and how many are open.
fn team_head(ui: &mut egui::Ui, t: &TeamNext) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (dot, _) = ui.allocate_exact_size(egui::Vec2::splat(kit::DOT), egui::Sense::hover());
        ui.painter()
            .circle_filled(dot.center(), kit::DOT / 2.0, t.color);
        let words = |text: String, ink| {
            let text = RichText::new(text).font(typo::semibold(typo::CAPTION));
            egui::Label::new(text.color(ink)).truncate()
        };
        ui.add(words(t.name.clone(), palette::TEXT_SECOND));
        ui.add(words(t.open.to_string(), palette::TEXT_FAINT));
    });
}

/// An open step: its title, on two lines at most, over where it stands. True when clicked.
fn next_step_row(ui: &mut egui::Ui, s: &Step) -> bool {
    let (color, state) = step_state(s);
    let r = ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("next-step", &s.id))
            .sense(egui::Sense::click()),
        |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let ink = if ui.response().contains_pointer() {
                palette::ACCENT_LIGHT
            } else {
                palette::TEXT
            };
            ui.add(egui::Label::new(cut_lines(ui, &s.title, 2, ink)).selectable(false));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                kit::status_dot(ui, color, state);
                caption(ui, state);
            });
        },
    );
    let said = format!("{} · {state}", s.title);
    let resp = r.response;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    let tip = match &s.sent_back {
        Some(b) => format!("{}\n{}", s.title, b.reason),
        None => s.title.clone(),
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

/// « Derniers changements »: the last commits of the project's folder. Its height without
/// the stretch to `min_h`.
fn commits_card(ui: &mut egui::Ui, commits: &[Commit], min_h: f32) -> f32 {
    let title = crate::tr!("Derniers changements", "Latest changes");
    overview_card(ui, title, None, min_h, |ui| {
        for c in commits {
            let who = [relative_time(c.at), c.author.clone()];
            news(ui, &c.subject, &c.subject, &who);
        }
    })
}

/// The latest decisions, newest first.
fn latest_decisions(all: &[Decision]) -> Vec<&Decision> {
    let mut v: Vec<&Decision> = all.iter().collect();
    v.sort_by_key(|d| std::cmp::Reverse(d.at));
    v.truncate(NEWS_SHOWN);
    v
}

/// « Décisions récentes »: the first sentence of each, all of it on hover. Its height
/// without the stretch to `min_h`.
fn decisions_card(ui: &mut egui::Ui, decisions: &[&Decision], min_h: f32) -> f32 {
    let title = crate::tr!("Décisions récentes", "Recent decisions");
    overview_card(ui, title, None, min_h, |ui| {
        for d in decisions {
            let text = first_sentence(&crate::richtext::one_line(&d.text, usize::MAX));
            let whole = crate::richtext::clean(&d.text, 2000);
            let who = [relative_time(d.at), d.author.clone()];
            news(ui, &text, &whole, &who);
        }
    })
}

/// A piece of news: `text` on two lines at most (`whole` on hover), over its date and author.
fn news(ui: &mut egui::Ui, text: &str, whole: &str, who: &[String]) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let galley = cut_lines(ui, text, 2, palette::TEXT);
        let cut = galley.elided || text != whole;
        let r = ui.add(egui::Label::new(galley));
        if cut {
            r.on_hover_text(whole);
        }
        let who: Vec<&str> = who.iter().map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
        caption(ui, &who.join(" · "));
    });
}

/// A line in small faint letters, cut at the end of the room.
fn caption(ui: &mut egui::Ui, text: &str) {
    let text = RichText::new(text)
        .font(typo::text(typo::CAPTION))
        .color(palette::TEXT_FAINT);
    ui.add(egui::Label::new(text).truncate().selectable(false));
}

/// The question of an AI, full width on the AI's violet: who waits and since when, the
/// question, a button per option (the recommended one, the first, in violet) and a field to
/// answer otherwise. `others`: how many more questions wait.
fn question_head(ui: &mut egui::Ui, m: &InboxMsg, others: usize, t: &Tone) -> Option<Asked> {
    let mut asked = None;
    let (question, _) = crate::model::split_analysis(&m.text);
    let question = crate::richtext::clean(question, 4000);
    let question = if question.trim().is_empty() {
        m.title.clone()
    } else {
        question.trim().replace("**", "")
    };
    let write_key = egui::Id::unique(("overview-write", &m.id));
    let writing = m.options.is_empty() || ui.data(|d| d.get_temp(write_key)).unwrap_or(false);
    egui::Frame::new()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::ACCENT.gamma_multiply(0.35)))
        .corner_radius(kit::CARD_ROUND)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                kit::status_dot(ui, palette::ACCENT, crate::tr!("En attente", "Waiting"));
                ui.label(
                    RichText::new(crate::tr!(
                        "Une IA attend ta réponse",
                        "An AI is waiting for your answer"
                    ))
                    .font(typo::semibold(typo::CAPTION))
                    .color(palette::ACCENT_LIGHT),
                );
                let long = relative_time(m.at);
                ui.label(
                    RichText::new(long.as_str())
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
                if others > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let p = crate::i18n::plural(others);
                        let more = crate::trf!(
                            "{others} autre{p} question{p}",
                            "{others} other question{p}"
                        );
                        if quiet_link(ui, &more, t).clicked() {
                            asked = Some(Asked::Inbox);
                        }
                    });
                }
            });
            let mut job = egui::text::LayoutJob::single_section(
                question.clone(),
                egui::TextFormat::simple(typo::medium(15.0), palette::TEXT),
            );
            job.wrap.max_width = ui.available_width();
            job.wrap.max_rows = QUESTION_LINES;
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let cut = galley.elided;
            let r = ui.add(egui::Label::new(galley).selectable(true));
            if cut {
                r.on_hover_text(&question);
            }
            if let Some(i) = option_buttons(ui, &m.options) {
                asked = Some(Asked::Answer(m.id.clone(), m.options[i].trim().to_string()));
            }
            if writing {
                let draft_id = egui::Id::unique(("overview-draft", &m.id));
                let mut draft: String = ui.data(|d| d.get_temp(draft_id)).unwrap_or_default();
                let ask = crate::app::parts::Ask {
                    hint: if m.options.is_empty() {
                        crate::tr!("Répondre à l'IA…", "Answer the AI…")
                    } else {
                        crate::tr!("Répondre autrement…", "Answer otherwise…")
                    },
                    send: crate::tr!("Répondre", "Answer"),
                    max: 4000,
                    ready: false,
                };
                if crate::app::parts::ask_field(ui, draft_id.with("line"), &mut draft, &ask, t) {
                    let text = crate::richtext::clean(draft.trim(), 4000);
                    asked = Some(Asked::Answer(m.id.clone(), text));
                    draft.clear();
                }
                ui.data_mut(|d| d.insert_temp(draft_id, draft));
            } else if quiet_link(ui, crate::tr!("Répondre autrement", "Answer otherwise"), t)
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(write_key, true));
            }
        });
    asked
}

/// The responder's options, a button each, side by side as long as they fit: the first,
/// recommended, in violet with « Recommandée » beside it. The one clicked.
fn option_buttons(ui: &mut egui::Ui, options: &[String]) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for (i, o) in options.iter().enumerate() {
            let label = crate::richtext::one_line(o, OPTION_CHARS);
            let recommended = i == 0;
            let r = kit::button(ui, &label, recommended);
            let r = if recommended {
                r.on_hover_text(crate::trf!("Recommandée : {}", "Recommended: {}", o.trim()))
            } else {
                r.on_hover_text(o.trim())
            };
            if r.clicked() {
                picked = Some(i);
            }
            if recommended {
                ui.label(
                    RichText::new(crate::tr!("Recommandée", "Recommended"))
                        .font(typo::medium(typo::CAPTION))
                        .color(palette::ACCENT_LIGHT),
                );
            }
        }
    });
    picked
}

/// The state of play in three sentences: done, in progress, blocking.
#[derive(Debug, Default, PartialEq)]
struct Digest {
    /// A sentence for each of done, in progress and blocking; None: nothing said.
    lines: [Option<String>; 3],
    /// The text isn't written with those sections: its first sentence.
    plain: Option<String>,
}

impl Digest {
    fn of(summary: &str) -> Self {
        if summary.trim().is_empty() {
            return Self::default();
        }
        match crate::project::summary_digest(summary) {
            Some(d) => Self {
                lines: d.lines.map(|l| l.map(|(first, _)| first_sentence(&first))),
                plain: None,
            },
            None => Self {
                lines: Default::default(),
                plain: Some(first_sentence(&crate::richtext::one_line(
                    summary,
                    usize::MAX,
                ))),
            },
        }
    }

    fn is_empty(&self) -> bool {
        self.plain.is_none() && self.lines.iter().all(Option::is_none)
    }
}

/// A text up to the end of its first sentence (« . », « ! » or « ? » followed by a space).
fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|&(i, c)| {
            let after = i + c.len_utf8();
            matches!(c, '.' | '!' | '?') && text[after..].starts_with(' ')
        })
        .map(|(i, c)| i + c.len_utf8());
    end.map_or(text, |e| &text[..e]).to_string()
}

/// A card of the overview: its title, `count` beside it if any, then `add`, at least `min_h`
/// high (to end on the same line as its neighbour). The height it needs by itself.
fn overview_card(
    ui: &mut egui::Ui,
    title: &str,
    count: Option<usize>,
    min_h: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    let around = 2.0 * kit::CARD_PAD as f32 + 2.0;
    kit::card(ui, |ui| {
        let top = ui.cursor().top();
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(title)
                    .font(typo::title(typo::CARD_TITLE))
                    .color(palette::TEXT),
            );
            if let Some(n) = count {
                ui.label(
                    RichText::new(n.to_string())
                        .font(typo::semibold(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
            }
        });
        add(ui);
        let needs = ui.min_rect().bottom() - top;
        // Not `set_min_height`, which counts from the cursor, now under the content.
        ui.expand_to_include_y(top + (min_h - around).max(0.0));
        needs + around
    })
    .inner
}

/// « État des lieux »: a line for what is done, in progress and blocking, each a sentence
/// with its coloured dot; « Tout lire » shows the whole text (`summary`).
fn state_card(
    ui: &mut egui::Ui,
    page_id: &str,
    summary: &str,
    d: &Digest,
    t: &Tone,
) {
    let key = ("overview-summary-open", page_id);
    let open = flag(ui, key);
    let mut turn = false;
    overview_card(
        ui,
        crate::tr!("État des lieux", "State of play"),
        None,
        0.0,
        |ui| {
            if open {
                ui.scope(|ui| crate::app::rich::markdown(ui, summary, typo::TEXT, t));
                turn = super::link(ui, crate::tr!("Réduire", "Show less"));
                return;
            }
            if let Some(p) = &d.plain {
                sentence(ui, p, 3);
            }
            let names = [
                (crate::tr!("Fait", "Done"), palette::DONE),
                (crate::tr!("En cours", "In progress"), palette::TEAM_DEV),
                (crate::tr!("Bloquant", "Blocking"), palette::BLOCKED),
            ];
            for ((name, color), line) in names.into_iter().zip(&d.lines) {
                let Some(line) = line else { continue };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        kit::status_dot(ui, color, name);
                        ui.label(
                            RichText::new(name)
                                .font(typo::medium(typo::CAPTION))
                                .color(palette::TEXT_SECOND),
                        );
                    });
                    // Under its name, in line with it.
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: (kit::DOT + 8.0) as i8,
                            ..Default::default()
                        })
                        .show(ui, |ui| sentence(ui, line, 2));
                });
            }
            turn = super::link(ui, crate::tr!("Tout lire", "Read all"));
        },
    );
    if turn {
        toggle_flag(ui, key);
    }
}

/// Words in the card's text colour, cut after `rows` lines (all of them on hover).
fn sentence(ui: &mut egui::Ui, text: &str, rows: usize) {
    let galley = cut_lines(ui, text, rows, palette::TEXT);
    let cut = galley.elided;
    let r = ui.add(egui::Label::new(galley));
    if cut {
        r.on_hover_text(text);
    }
}

/// `text` as wide as the room, cut after `rows` lines.
fn cut_lines(ui: &egui::Ui, text: &str, rows: usize, ink: egui::Color32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(typo::text(typo::TEXT), ink),
    );
    job.wrap.max_width = ui.available_width();
    job.wrap.max_rows = rows;
    ui.fonts_mut(|f| f.layout_job(job))
}

fn faint(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(typo::TEXT))
                .color(palette::TEXT_FAINT),
        )
        .wrap(),
    );
}

/// The sessions at work now: the autonomous ones (`Cx::run_sessions`), then those opened by
/// hand that are live, newest first.
fn live_rows(cx: &Cx) -> Vec<LiveSession> {
    let at = now();
    let mut rows = cx.run_sessions.clone();
    let mut by_hand: Vec<&SessionInfo> = cx.live.iter().filter(|s| s.is_live(at)).collect();
    by_hand.sort_by_key(|s| std::cmp::Reverse(s.started));
    rows.extend(by_hand.into_iter().map(|s| LiveSession {
        run: String::new(),
        title: s.display_title(),
        team: String::new(),
        state: String::new(),
        ai: s.tool.label().to_string(),
        since: s.started,
        waiting: false,
    }));
    rows
}

/// How long since `since` (ms) at `now`: « 4 min », « 1 h 05 », « 2 j ».
fn duration(since: u64, now: u64) -> String {
    let min = now.saturating_sub(since) / 60_000;
    match min {
        0 => crate::tr!("à l'instant", "just now").to_string(),
        1..60 => format!("{min} min"),
        60..1440 => format!("{} h {:02}", min / 60, min % 60),
        _ => crate::trf!("{} j", "{} d", min / 1440),
    }
}

/// The line under a live session's title: its team, where it stands, for how long, its AI.
fn session_meta(s: &LiveSession, now: u64) -> String {
    let mut parts: Vec<String> = vec![];
    for x in [&s.team, &s.state] {
        if !x.is_empty() {
            parts.push(x.clone());
        }
    }
    if s.since > 0 {
        parts.push(duration(s.since, now));
    }
    parts.push(s.ai.clone());
    parts.join(" · ")
}

/// « Sessions en direct »: a row each, a dot that breathes (orange when paused), the title,
/// then its team, where it stands, for how long and its AI. A click on an autonomous one
/// asks to watch it (`watch`).
fn sessions_card(
    ui: &mut egui::Ui,
    rows: &[LiveSession],
    watch: &mut Option<String>,
) {
    let n = rows.len();
    let title = crate::tr!("Sessions en direct", "Live sessions");
    overview_card(ui, title, Some(n), 0.0, |ui| {
        let at = now();
        for s in rows.iter().take(SESSIONS_SHOWN) {
            if session_row(ui, s, at) && !s.run.is_empty() {
                *watch = Some(s.run.clone());
            }
        }
        if n > SESSIONS_SHOWN {
            let more = n - SESSIONS_SHOWN;
            faint(ui, &crate::trf!("et {more} de plus", "and {more} more"));
        }
    });
}

/// One live session; true when clicked.
fn session_row(ui: &mut egui::Ui, s: &LiveSession, now: u64) -> bool {
    let sense = if s.run.is_empty() {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let r = ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("live-session", &s.run, &s.title))
            .sense(sense),
        |ui| {
            if !s.run.is_empty() && ui.response().contains_pointer() {
                let back = ui.max_rect().expand2(egui::vec2(6.0, 4.0));
                ui.painter().rect_filled(back, 8.0, palette::CARD_HOVER);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 20.0), egui::Sense::hover());
                let color = if s.waiting {
                    palette::BLOCKED
                } else {
                    palette::DONE
                };
                pulse_dot(ui, dot.center(), color);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title = egui::Label::new(
                        RichText::new(&s.title)
                            .font(typo::medium(typo::TEXT))
                            .color(palette::TEXT),
                    )
                    .truncate()
                    .selectable(false);
                    ui.add(title);
                    let meta = session_meta(s, now);
                    ui.add(
                        egui::Label::new(
                            RichText::new(meta)
                                .font(typo::text(typo::CAPTION))
                                .color(palette::TEXT_FAINT),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
            });
        },
    );
    let said = format!("{} · {}", s.title, session_meta(s, now));
    let resp = r.response;
    if s.run.is_empty() {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
        resp.on_hover_text(&s.title);
        return false;
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    let tip = crate::trf!("{}\nRegarder la session", "{}\nWatch the session", s.title);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_column_is_a_quarter_but_never_too_narrow() {
        assert_eq!(columns(999.0), None);
        assert_eq!(columns(1000.0), Some((644.0, 340.0)));
        assert_eq!(columns(1616.0), Some((1200.0, 400.0)));
    }

    #[test]
    fn each_team_shows_two_open_steps_those_in_progress_first() {
        let mut pr = Project::default();
        let ids: Vec<String> = ["Un", "Deux", "Trois", "Fini", "Seule", "À fusionner"]
            .iter()
            .map(|t| pr.add_step(t, "moi"))
            .collect();
        pr.set_step_status(&ids[2], StepStatus::Doing);
        pr.set_step_status(&ids[3], StepStatus::Done);
        for (i, team) in [(0, "dev"), (1, "dev"), (2, "dev"), (3, "tests"), (5, crate::teams::MERGE)] {
            pr.steps[i].team_id = Some(team.into());
        }
        let next = next_steps(&pr.steps, &team_steps::cards(&[]));
        let got: Vec<(&str, usize, Vec<&str>)> = next
            .iter()
            .map(|t| {
                let titles = t.steps.iter().map(|s| s.title.as_str()).collect();
                (t.name.as_str(), t.open, titles)
            })
            .collect();
        // A team whose steps are all finished has no column.
        assert_eq!(
            got,
            [
                ("Développement", 3, vec!["Trois", "Un"]),
                ("Fusion", 1, vec!["À fusionner"]),
                ("Sans équipe", 1, vec!["Seule"]),
            ]
        );
        assert_eq!(step_state(next[0].steps[0]).1, "En cours");
        assert_eq!(step_state(next[0].steps[1]).1, "À faire");
        assert_eq!(step_state(next[1].steps[0]).1, "En attente de fusion");
    }

    /// The last commits and the decisions side by side in cards of the same height, then one
    /// under the other.
    #[test]
    fn the_news_go_side_by_side_when_there_is_room() {
        use egui_kittest::kittest::Queryable;
        // (the fonts are in, side by side, the height the taller card needs, the one drawn)
        let mut h = egui_kittest::Harness::builder().with_size([900.0, 900.0]).build_ui_state(
            |ui, (draw, pair, tallest, drawn): &mut (bool, bool, f32, f32)| {
                if !*draw {
                    return;
                }
                let commit = |subject: &str| Commit { subject: subject.into(), author: "Alex".into(), ..Default::default() };
                let commits = [commit("Export : ajouter le CSV"), commit("Premier jet")];
                let d = Decision { text: "Une seule devise.".into(), ..Default::default() };
                let cards = ui.scope(|ui| news_cards(ui, "p", &commits, &[&d], *pair));
                *drawn = cards.response.rect.height();
                let key = egui::Id::unique(("overview-cards", "p"));
                *tallest = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
            },
            (false, true, 0.0, 0.0),
        );
        crate::app::setup_fonts(&h.ctx);
        h.run();
        h.state_mut().0 = true;
        h.run();
        let changes = h.get_by_label("Derniers changements").rect();
        let decisions = h.get_by_label("Décisions récentes").rect();
        assert!((changes.min.y - decisions.min.y).abs() < 1.0 && changes.max.x < decisions.min.x);
        // Settled: stretching the shorter card doesn't make the taller one grow, and neither
        // is drawn higher than what the taller one holds.
        let (tallest, drawn) = (h.state().2, h.state().3);
        assert!(tallest > 0.0);
        assert!(drawn >= tallest - 0.5 && drawn <= tallest + GAP + 0.5, "{tallest} {drawn}");
        h.run_steps(5);
        assert_eq!(h.state().2, tallest);
        h.state_mut().1 = false;
        h.run();
        let changes = h.get_by_label("Premier jet").rect();
        assert!(changes.max.y < h.get_by_label("Décisions récentes").rect().min.y);
    }

    #[test]
    fn the_latest_decisions_come_first() {
        let all: Vec<Decision> = [3, 9, 1, 7, 5]
            .iter()
            .map(|&at| Decision { at, ..Default::default() })
            .collect();
        let got: Vec<u64> = latest_decisions(&all).iter().map(|d| d.at).collect();
        assert_eq!(got, [9, 7, 5, 3]);
    }

    #[test]
    fn the_state_of_play_says_a_sentence_for_each_section() {
        let md = "### Fait\n- Le tableau est fini. Les tests passent.\n- Autre chose\n\n### En cours\n- La page projet\n\n### Bloquants\n- Il manque un jeton ! Demander à Damien.";
        let d = Digest::of(md);
        assert_eq!(
            d.lines,
            [
                Some("Le tableau est fini.".to_string()),
                Some("La page projet".to_string()),
                Some("Il manque un jeton !".to_string()),
            ]
        );
        assert!(d.plain.is_none());
        assert!(!d.is_empty());
    }

    #[test]
    fn a_state_of_play_without_sections_gives_its_first_sentence() {
        let d = Digest::of("Le projet avance bien. Reste la doc.");
        assert_eq!(d.plain.as_deref(), Some("Le projet avance bien."));
        assert!(Digest::of("  ").is_empty());
    }

    #[test]
    fn a_duration_is_short() {
        let m = 60_000;
        assert_eq!(duration(0, 30_000), "à l'instant");
        assert_eq!(duration(0, 4 * m), "4 min");
        assert_eq!(duration(0, 65 * m), "1 h 05");
        assert_eq!(duration(0, 50 * 60 * m), "2 j");
        assert_eq!(duration(10, 0), "à l'instant");
    }

    #[test]
    fn the_meta_line_skips_what_is_unknown() {
        let s = LiveSession {
            run: "r".into(),
            title: "Refaire l'onglet".into(),
            state: "tour 2".into(),
            ai: "Claude Code".into(),
            since: 0,
            ..Default::default()
        };
        assert_eq!(session_meta(&s, 0), "tour 2 · Claude Code");
        let s = LiveSession {
            team: "Développement".into(),
            since: 1,
            ..s
        };
        assert_eq!(
            session_meta(&s, 12 * 60_000 + 1),
            "Développement · tour 2 · 12 min · Claude Code"
        );
    }
}
