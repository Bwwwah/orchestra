//! The « Vue d'ensemble » tab of a project's page:
//! the question of an AI waiting for the person, full width, a button per option and the
//! recommended one marked; the maestro's plan while it waits for an approval; then two cards side by side: the state of play (done, in
//! progress, blocking, a sentence each) and the sessions at work now.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::InboxMsg;

/// Under this width the two cards go one under the other.
const SIDE_BY_SIDE: f32 = 560.0;
/// Between the question and the cards, and between the two cards.
const GAP: f32 = 16.0;
/// The longest an option's button says; the whole option shows on hover.
const OPTION_CHARS: usize = 70;
/// The most lines of a question before it is cut (all of it on hover).
const QUESTION_LINES: usize = 4;
/// The most live sessions listed, the others counted.
const SESSIONS_SHOWN: usize = 5;

/// What the question's head asks for.
#[derive(Debug, PartialEq)]
enum Asked {
    /// (inbox message id, answer): an option clicked, or an answer written.
    Answer(String, String),
    /// « Voir les N autres » or « Ouvrir dans la boîte de réception ».
    Inbox,
}

/// The overview of the project of `cx`.
pub(super) fn overview(ui: &mut egui::Ui, cx: &mut Cx) {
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
        ui.add_space(GAP);
    }
    if plan_card(ui, cx) {
        ui.add_space(GAP);
    }
    let sessions = live_rows(cx);
    let digest = Digest::of(&cx.pr.summary);
    let key = egui::Id::unique(("overview-cards", cx.page_id));
    let tallest: f32 = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(0.0);
    let w = ui.available_width();
    let mut watch = None;
    let (a, b) = if w >= SIDE_BY_SIDE {
        let cw = (w - GAP) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let a = ui
                .vertical(|ui| {
                    ui.set_width(cw);
                    state_card(ui, cx.page_id, &cx.pr.summary, &digest, tallest, cx.t)
                })
                .inner;
            let b = ui
                .vertical(|ui| {
                    ui.set_width(cw);
                    sessions_card(ui, &sessions, tallest, &mut watch)
                })
                .inner;
            (a, b)
        })
        .inner
    } else {
        let a = state_card(ui, cx.page_id, &cx.pr.summary, &digest, 0.0, cx.t);
        ui.add_space(GAP);
        let b = sessions_card(ui, &sessions, 0.0, &mut watch);
        (a, b)
    };
    if let Some(run) = watch {
        cx.actions.push(Action::WatchRun(run));
    }
    // Side by side, the two cards end on the same line: the shorter one is stretched to the
    // taller one's height, measured on the frame before.
    let now = if w >= SIDE_BY_SIDE { a.max(b) } else { 0.0 };
    if (now - tallest).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
        ui.ctx().request_repaint();
    }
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
/// high (to end on the same line as its neighbour). Its height.
fn overview_card(
    ui: &mut egui::Ui,
    title: &str,
    count: Option<usize>,
    min_h: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    let inner_min = (min_h - 2.0 * kit::CARD_PAD as f32 - 2.0).max(0.0);
    kit::card(ui, |ui| {
        ui.set_min_height(inner_min);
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
    })
    .response
    .rect
    .height()
}

/// « État des lieux »: a line for what is done, in progress and blocking, each a sentence
/// with its coloured dot; « Tout lire » shows the whole text (`summary`).
fn state_card(
    ui: &mut egui::Ui,
    page_id: &str,
    summary: &str,
    d: &Digest,
    min_h: f32,
    t: &Tone,
) -> f32 {
    let key = ("overview-summary-open", page_id);
    let open = flag(ui, key);
    let mut turn = false;
    let h = overview_card(
        ui,
        crate::tr!("État des lieux", "State of play"),
        None,
        min_h,
        |ui| {
            if d.is_empty() {
                faint(
                    ui,
                    crate::tr!(
                        "Pas encore d'état des lieux : l'IA l'écrit à la fin de sa session.",
                        "No state of play yet: the AI writes it at the end of its session."
                    ),
                );
                return;
            }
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
    h
}

/// Words in the card's text colour, cut after `rows` lines (all of them on hover).
fn sentence(ui: &mut egui::Ui, text: &str, rows: usize) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(typo::text(typo::TEXT), palette::TEXT),
    );
    job.wrap.max_width = ui.available_width();
    job.wrap.max_rows = rows;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let cut = galley.elided;
    let r = ui.add(egui::Label::new(galley));
    if cut {
        r.on_hover_text(text);
    }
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
    min_h: f32,
    watch: &mut Option<String>,
) -> f32 {
    let n = rows.len();
    let count = (n > 0).then_some(n);
    let title = crate::tr!("Sessions en direct", "Live sessions");
    overview_card(ui, title, count, min_h, |ui| {
        if n == 0 {
            faint(
                ui,
                crate::tr!(
                    "Aucune IA ne travaille sur ce projet en ce moment.",
                    "No AI is working on this project right now."
                ),
            );
            return;
        }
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
    })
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
