//! « Tableau du matin », the new interface's home (`Settings::new_ui`, `View::Home`): a
//! greeting with the day's date and the space it covers, « Nouvel objectif »; the card « À
//! traiter » (the questions waiting for the person, the plans to validate, the failures, each
//! with its button) beside « Hier en résumé »; the band « Flux des tâches » (the open steps
//! of every project, team after team, up to the merge); one column per team (who works in
//! it, its steps in progress, blocked and finished, its tasks, its skills); and the AIs'
//! use of their subscriptions. Chosen from the column's team, the dashboard keeps that
//! team's column alone.

use super::*;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::{Project, Step, StepStatus};

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 32.0;
const MAX_W: f32 = 1160.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// Below this width, « À traiter » and « Hier en résumé » go one under the other, and the
/// head's button under the greeting.
const TWO_CARDS_W: f32 = 760.0;
/// The narrowest a team's column gets before there is one column less per row.
const COLUMN_MIN_W: f32 = 200.0;
/// The most rows « À traiter » shows, the rest counted under them.
const MAX_PENDING: usize = 5;
/// The most tasks a team's column shows, the rest counted under them.
const MAX_TASKS: usize = 4;
/// The most skills a team's column names, the rest counted.
const MAX_SKILLS: usize = 4;
/// The most steps finished yesterday named in « Hier en résumé ».
const MAX_DONE_NAMED: usize = 3;
/// The chips of the people and the AIs of a team.
const CHIP: f32 = 22.0;

/// « Bonjour », « Bon après-midi », « Bonsoir » at local hour `hour`.
fn greeting(hour: u8) -> &'static str {
    match hour {
        5..=11 => crate::tr!("Bonjour", "Good morning"),
        12..=17 => crate::tr!("Bon après-midi", "Good afternoon"),
        _ => crate::tr!("Bonsoir", "Good evening"),
    }
}

/// « Bonjour Camille », or the greeting alone without a name.
fn hello(hour: u8, name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("");
    if first.is_empty() {
        greeting(hour).to_string()
    } else {
        format!("{} {first}", greeting(hour))
    }
}

/// The day of the week of day `days` since 1970-01-01 (a Thursday).
fn weekday(days: i64) -> &'static str {
    const FR: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    const EN: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    // 1970-01-01 was a Thursday, the fourth day from Monday.
    let i = (days + 3).rem_euclid(7) as usize;
    if crate::i18n::en() { EN[i] } else { FR[i] }
}

/// « lundi 21 décembre 2026 », « Monday, December 21, 2026 », for local day `days`.
fn date_line(days: i64) -> String {
    let date = crate::app::ai_ui::date_label(days);
    crate::trf!("{} {date}", "{}, {date}", weekday(days))
}

/// The local day (days since 1970-01-01) of `ms`.
fn local_days(ms: u64) -> i64 {
    (ms as i64 + crate::dates::local_offset_ms()).div_euclid(86_400_000)
}

/// What a click on the screen asks, done once it is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// « Nouvel objectif »: a new project, from what the person wants to obtain.
    NewGoal,
    /// A message of the inbox (a question to answer, a failure).
    Message(String),
    /// « Tout voir »: the inbox.
    Inbox,
    /// A project's page (a plan to validate).
    Project(String),
    /// A task's card: (project, step), its details.
    Step(String, String),
    /// The teams' settings, when the space has none.
    Teams,
}

/// What waits for the person in « À traiter », in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PendingKind {
    /// An AI asked something and waits for the answer.
    Question,
    /// The maestro's plan, or steps proposed by an AI, to validate.
    Plan,
    /// A session that failed, a step sent back.
    Failure,
}

impl PendingKind {
    fn label(self) -> &'static str {
        match self {
            PendingKind::Question => crate::tr!("Question", "Question"),
            PendingKind::Plan => crate::tr!("Plan à valider", "Plan to validate"),
            PendingKind::Failure => crate::tr!("Échec", "Failure"),
        }
    }

    fn color(self) -> Color32 {
        match self {
            PendingKind::Question => palette::ACCENT_LIGHT,
            PendingKind::Plan => palette::TEAM_DEV,
            PendingKind::Failure => palette::SENT_BACK,
        }
    }

    /// The row's button.
    fn button(self) -> &'static str {
        match self {
            PendingKind::Question => crate::tr!("Répondre", "Answer"),
            PendingKind::Plan => crate::tr!("Voir le plan", "See the plan"),
            PendingKind::Failure => crate::tr!("Voir", "See"),
        }
    }
}

/// One row of « À traiter ».
#[derive(Clone, Debug, PartialEq)]
struct Pending {
    kind: PendingKind,
    title: String,
    /// Its project's name, empty for none.
    project: String,
    at: u64,
    ask: Asked,
}

/// A project waiting for its plan to be validated: its page, its name, its steps proposed.
struct PlanWaiting {
    id: String,
    name: String,
    steps: usize,
    at: u64,
}

/// What waits for the person: the questions to answer, the plans to validate, then the
/// failures not read yet (a session's error, a step sent back), each kind newest first.
fn pending(
    inbox: &[InboxMsg],
    plans: Vec<PlanWaiting>,
    project_name: &dyn Fn(&str) -> String,
) -> Vec<Pending> {
    let mut out: Vec<Pending> = Vec::new();
    for m in inbox {
        let kind = if m.waits_for_person() {
            PendingKind::Question
        } else if !m.read && (m.kind == "erreur" || m.kind == crate::teams::SENT_BACK_KIND) {
            PendingKind::Failure
        } else {
            continue;
        };
        let (text, _) = crate::model::split_analysis(&m.text);
        let title = if kind == PendingKind::Question && !text.trim().is_empty() {
            crate::richtext::one_line(text, 200)
        } else {
            m.title.clone()
        };
        out.push(Pending {
            kind,
            title,
            project: project_name(&m.project),
            at: m.at,
            ask: Asked::Message(m.id.clone()),
        });
    }
    for p in plans {
        let n = p.steps;
        out.push(Pending {
            kind: PendingKind::Plan,
            title: crate::trf!(
                "{n} étape{s} proposée{s} à valider",
                "{n} proposed step{s} to validate",
                s = crate::i18n::plural(n)
            ),
            project: p.name,
            at: p.at,
            ask: Asked::Project(p.id),
        });
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.at.cmp(&a.at)));
    out
}

/// « Hier en résumé »: what moved on the local day before `now`'s.
#[derive(Debug, Default, PartialEq)]
struct Yesterday {
    /// Steps finished yesterday.
    done: usize,
    /// Autonomous sessions that ended yesterday.
    sessions: usize,
    /// Steps the Security team sent back yesterday.
    sent_back: usize,
    /// The first steps finished yesterday: (project, step).
    named: Vec<(String, String)>,
}

/// What moved yesterday in `projects` (name, project) and the sessions `runs`.
fn yesterday<'a>(
    projects: impl IntoIterator<Item = (&'a str, &'a Project)>,
    runs: &[RunRecord],
    now: u64,
) -> Yesterday {
    let day = local_days(now) - 1;
    let on_day = |ms: u64| ms > 0 && local_days(ms) == day;
    let mut y = Yesterday::default();
    let mut done: Vec<(u64, String, String)> = Vec::new();
    for (name, pr) in projects {
        for s in &pr.steps {
            if s.status == StepStatus::Done && on_day(s.updated) {
                y.done += 1;
                done.push((s.updated, name.to_string(), s.title.clone()));
            }
            if s.sent_back.as_ref().is_some_and(|b| on_day(b.at)) {
                y.sent_back += 1;
            }
        }
    }
    y.sessions = runs.iter().filter(|r| on_day(r.ended)).count();
    done.sort_by_key(|d| std::cmp::Reverse(d.0));
    y.named = done
        .into_iter()
        .take(MAX_DONE_NAMED)
        .map(|(_, p, s)| (p, s))
        .collect();
    y
}

/// Where a task stands on its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TaskState {
    Blocked,
    SentBack,
    Doing,
    Todo,
}

impl TaskState {
    fn of(s: &Step) -> TaskState {
        if !s.blocked.trim().is_empty() {
            TaskState::Blocked
        } else if s.sent_back.is_some() {
            TaskState::SentBack
        } else if s.status == StepStatus::Doing {
            TaskState::Doing
        } else {
            TaskState::Todo
        }
    }

    fn label(self) -> &'static str {
        match self {
            TaskState::Blocked => crate::tr!("Bloquée", "Blocked"),
            TaskState::SentBack => crate::tr!("Renvoyée", "Sent back"),
            TaskState::Doing => crate::tr!("En cours", "In progress"),
            TaskState::Todo => crate::tr!("À faire", "To do"),
        }
    }

    fn color(self) -> Color32 {
        match self {
            TaskState::Blocked => palette::BLOCKED,
            TaskState::SentBack => palette::SENT_BACK,
            TaskState::Doing => palette::ACCENT,
            TaskState::Todo => palette::TEXT_FAINT,
        }
    }
}

/// A task's card in a team's column.
#[derive(Clone, Debug, PartialEq)]
struct TaskCard {
    project_id: String,
    step_id: String,
    title: String,
    project: String,
    state: TaskState,
    /// The AI chosen for it, if one is.
    ai: Option<crate::auto::Agent>,
}

/// A team's column.
#[derive(Clone, Debug, PartialEq)]
struct Column {
    team: NavTeam,
    /// Who works in it: people round, AIs in their colour.
    members: Vec<(String, Option<Color32>)>,
    doing: usize,
    blocked: usize,
    /// Steps it passed on: at a later team of their project's route, waiting for the merge,
    /// or finished at or after it.
    finished: usize,
    /// Its open steps, blocked first, then sent back, in progress, to do.
    tasks: Vec<TaskCard>,
    skills: Vec<String>,
}

/// One project as the columns read it: its page, its name, its steps and route.
struct ProjectIn<'a> {
    id: &'a str,
    name: String,
    pr: &'a Project,
}

/// Where step `s` stands on `route`: its team's place, the route's length when it waits for
/// the merge, None when it has no team of the route.
fn place(s: &Step, route: &[String]) -> Option<usize> {
    match s.team_id.as_deref() {
        Some(crate::teams::MERGE) => Some(route.len()),
        Some(id) => route.iter().position(|t| t == id),
        None => None,
    }
}

/// The team `team`'s figures and open tasks over `projects`, with the space's `teams`.
fn column_figures(
    team: &crate::model::Team,
    projects: &[ProjectIn],
    teams: &[crate::model::Team],
) -> (usize, usize, usize, Vec<TaskCard>) {
    let (mut doing, mut blocked, mut finished) = (0, 0, 0);
    let mut tasks = Vec::new();
    for p in projects {
        let route = crate::teams::route(p.pr, teams);
        let at = route.iter().position(|t| *t == team.id);
        for s in &p.pr.steps {
            let open = s.status != StepStatus::Done;
            if open && s.team_id.as_deref() == Some(team.id.as_str()) {
                let state = TaskState::of(s);
                match state {
                    TaskState::Blocked => blocked += 1,
                    TaskState::Doing => doing += 1,
                    _ => {}
                }
                tasks.push(TaskCard {
                    project_id: p.id.to_string(),
                    step_id: s.id.clone(),
                    title: s.title.clone(),
                    project: p.name.clone(),
                    state,
                    ai: s.agent,
                });
            }
            if let (Some(k), Some(pos)) = (at, place(s, &route))
                && (pos > k || (!open && pos == k))
            {
                finished += 1;
            }
        }
    }
    tasks.sort_by_key(|t| t.state);
    (doing, blocked, finished, tasks)
}

/// The columns of the space's `teams` (only `only`'s when the dashboard is filtered on it),
/// with the names of the people of the space by key.
fn columns(
    teams: &[crate::model::Team],
    projects: &[ProjectIn],
    people: &[(String, String)],
    only: Option<&str>,
) -> Vec<Column> {
    teams
        .iter()
        .filter(|t| only.is_none_or(|id| t.id == id))
        .map(|t| {
            let members = t
                .members
                .iter()
                .filter_map(|m| {
                    if !m.ai.is_empty() {
                        let ai = crate::setup::Ai::ALL
                            .into_iter()
                            .find(|a| a.key() == m.ai)?;
                        let (r, g, b) = ai.accent();
                        Some((ai.label().to_string(), Some(Color32::from_rgb(r, g, b))))
                    } else {
                        let name = people
                            .iter()
                            .find(|(k, _)| *k == m.person)
                            .map_or_else(|| m.person.chars().take(8).collect(), |(_, n)| n.clone());
                        Some((name, None))
                    }
                })
                .collect();
            let (doing, blocked, finished, tasks) = column_figures(t, projects, teams);
            Column {
                team: NavTeam::of(t),
                members,
                doing,
                blocked,
                finished,
                tasks,
                skills: t.skills.clone(),
            }
        })
        .collect()
}

/// « Flux des tâches »: one stage per team of the space with who works in it and the open
/// steps it holds in every project, then « Fusion » with those waiting for the merge.
fn flow(columns: &[Column], projects: &[ProjectIn]) -> Vec<(String, Color32, String, usize)> {
    let mut out: Vec<(String, Color32, String, usize)> = columns
        .iter()
        .map(|c| {
            let who: Vec<String> = c.members.iter().map(|(n, _)| n.clone()).collect();
            (
                c.team.name.clone(),
                c.team.color,
                crate::app::nav_column::who_line(&who),
                c.tasks.len(),
            )
        })
        .collect();
    let merge = projects
        .iter()
        .flat_map(|p| &p.pr.steps)
        .filter(|s| s.awaiting_merge())
        .count();
    out.push((
        crate::tr!("Fusion", "Merge").into(),
        palette::ACCENT,
        String::new(),
        merge,
    ));
    out
}

/// Everything the screen shows but the AIs' use, drawn by the Sessions screen's rows.
struct Morning {
    hello: String,
    date: String,
    /// « Atelier · Privé · 1 membre · 4 projets ».
    scope: String,
    pending: Vec<Pending>,
    yesterday: Yesterday,
    flow: Vec<(String, Color32, String, usize)>,
    columns: Vec<Column>,
    /// The space has no team at all.
    no_teams: bool,
    /// The team the dashboard is filtered on.
    team_only: Option<String>,
}

/// A short pill: `text` in `color` on a faint fill of it.
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), typo::semibold(11.0), color);
    let size = egui::vec2(g.size().x + 14.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, color.gamma_multiply(0.16));
    p.galley(rect.center() - g.size() / 2.0, g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// A card's title, with `extra` faint on the right.
fn card_head(ui: &mut egui::Ui, title: &str, extra: &str) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !extra.is_empty() {
                ui.label(
                    RichText::new(extra)
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
                ui.add_space(8.0);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(typo::semibold(typo::CARD_TITLE))
                            .color(palette::TEXT),
                    )
                    .truncate(),
                );
            });
        });
    });
}

/// Faint words, wrapped.
fn faint(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(13.0))
                .color(palette::TEXT_FAINT),
        )
        .wrap(),
    );
}

/// Words on `lines` lines at most, cut with « … », the whole on hover.
fn cut(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, lines: usize) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: lines,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let elided = g.elided;
    let r = ui.add(egui::Label::new(g).selectable(false));
    if elided {
        r.on_hover_text(text);
    }
}

/// The head: the greeting, the date and the space, « Nouvel objectif ».
fn head(ui: &mut egui::Ui, m: &Morning, width: f32) -> bool {
    let words = |ui: &mut egui::Ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(
                egui::Label::new(
                    RichText::new(&m.hello)
                        .font(typo::title(typo::SCREEN_TITLE))
                        .color(palette::TEXT),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{} · {}", m.date, m.scope))
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT_SECOND),
                )
                .wrap(),
            );
        });
    };
    let button = |ui: &mut egui::Ui| {
        let r = kit::button(ui, crate::tr!("+ Nouvel objectif", "+ New goal"), true).on_hover_text(
            crate::tr!(
                "Créer un projet à partir de ce que tu veux obtenir",
                "Create a project from what you want to obtain"
            ),
        );
        crate::app::tutorial::mark(ui, "morning:goal", r.rect);
        r.clicked()
    };
    if width >= TWO_CARDS_W {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let clicked = button(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), words);
                clicked
            })
            .inner
        })
        .inner
    } else {
        words(ui);
        ui.add_space(8.0);
        button(ui)
    }
}

/// One row of « À traiter »; true: its button clicked.
fn pending_row(ui: &mut egui::Ui, p: &Pending) -> bool {
    let mut go = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = kit::button(ui, p.kind.button(), false).clicked();
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                pill(ui, p.kind.label(), p.kind.color());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&p.title)
                                .font(typo::medium(13.5))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                    let mut under = super::chrome::relative_time(p.at);
                    if !p.project.is_empty() {
                        under = format!("{} · {under}", p.project);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(under)
                                .font(typo::text(typo::CAPTION))
                                .color(palette::TEXT_FAINT),
                        )
                        .truncate(),
                    );
                });
            });
        });
    });
    go
}

/// The card « À traiter ».
fn pending_card(ui: &mut egui::Ui, list: &[Pending], asked: &mut Option<Asked>) {
    let r = kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let extra = match list.len() {
            0 => String::new(),
            n => crate::trf!("{n} en attente", "{n} waiting"),
        };
        card_head(ui, crate::tr!("À traiter", "To deal with"), &extra);
        if list.is_empty() {
            faint(
                ui,
                crate::tr!(
                    "Rien ne t'attend : aucune question, aucun plan à valider, aucun échec.",
                    "Nothing waits for you: no question, no plan to validate, no failure."
                ),
            );
            return;
        }
        for p in list.iter().take(MAX_PENDING) {
            if pending_row(ui, p) {
                *asked = Some(p.ask.clone());
            }
        }
        if list.len() > MAX_PENDING {
            let more = list.len() - MAX_PENDING;
            let text = crate::trf!(
                "Tout voir dans la boîte de réception ({more} de plus)",
                "See all in the inbox ({more} more)"
            );
            if ui
                .add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(typo::medium(typo::CAPTION))
                            .color(palette::ACCENT_LIGHT),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *asked = Some(Asked::Inbox);
            }
        }
    });
    crate::app::tutorial::mark(ui, "morning:todo", r.response.rect);
}

/// One figure of « Hier en résumé »: the number big, what it counts under it.
fn figure(ui: &mut egui::Ui, n: usize, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, color);
            ui.label(
                RichText::new(n.to_string())
                    .font(typo::title(24.0))
                    .color(palette::TEXT),
            );
        });
        ui.label(
            RichText::new(label)
                .font(typo::text(typo::CAPTION))
                .color(palette::TEXT_SECOND),
        );
    });
}

/// The card « Hier en résumé ».
fn yesterday_card(ui: &mut egui::Ui, y: &Yesterday) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        card_head(ui, crate::tr!("Hier en résumé", "Yesterday in short"), "");
        if *y == Yesterday::default() {
            faint(
                ui,
                crate::tr!(
                    "Rien n'a avancé hier dans cet espace.",
                    "Nothing moved yesterday in this space."
                ),
            );
            return;
        }
        ui.columns(3, |cols| {
            figure(
                &mut cols[0],
                y.done,
                crate::tr!("Tâches finies", "Tasks finished"),
                palette::DONE,
            );
            figure(
                &mut cols[1],
                y.sessions,
                crate::tr!("Sessions d'IA", "AI sessions"),
                palette::ACCENT,
            );
            figure(
                &mut cols[2],
                y.sent_back,
                crate::tr!("Renvois", "Sent back"),
                palette::SENT_BACK,
            );
        });
        for (project, step) in &y.named {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("✓")
                        .font(typo::semibold(12.0))
                        .color(palette::DONE),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{step} · {project}"))
                            .font(typo::text(13.0))
                            .color(palette::TEXT_SECOND),
                    )
                    .truncate(),
                );
            });
        }
    });
}

/// The band « Flux des tâches ».
fn flow_card(ui: &mut egui::Ui, flow: &[(String, Color32, String, usize)]) {
    let r = kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let open: usize = flow.iter().map(|f| f.3).sum();
        let extra = match open {
            0 => crate::tr!("aucune tâche ouverte", "no open task").to_string(),
            1 => crate::tr!("1 tâche ouverte", "1 open task").to_string(),
            n => crate::trf!("{n} tâches ouvertes", "{n} open tasks"),
        };
        card_head(ui, crate::tr!("Flux des tâches", "Task flow"), &extra);
        let stages: Vec<kit::Stage> = flow
            .iter()
            .map(|(name, color, who, tasks)| kit::Stage {
                name,
                color: *color,
                who,
                tasks: *tasks,
            })
            .collect();
        kit::team_flow(ui, &stages);
    });
    crate::app::tutorial::mark(ui, "morning:flow", r.response.rect);
}

/// One counter of a team's column: the number, what it counts.
fn counter(ui: &mut egui::Ui, n: usize, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(n.to_string())
                .font(typo::semibold(18.0))
                .color(if n > 0 { color } else { palette::TEXT_FAINT }),
        );
        ui.label(
            RichText::new(label)
                .font(typo::text(11.5))
                .color(palette::TEXT_FAINT),
        );
    });
}

/// A task's card in a column; clicked: its details.
fn task_card(ui: &mut egui::Ui, t: &TaskCard) -> egui::Response {
    let name = format!("{} · {}", t.title, t.project);
    kit::card_button(ui, &name, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        cut(ui, &t.title, typo::medium(13.0), palette::TEXT, 2);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            kit::status_dot(ui, t.state.color(), t.state.label());
            ui.label(
                RichText::new(t.state.label())
                    .font(typo::medium(11.5))
                    .color(t.state.color()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(a) = t.ai {
                    let (r, g, b) = a.ai().accent();
                    kit::member_chip(
                        ui,
                        &kit::Member {
                            name: a.label(),
                            ai: Some(Color32::from_rgb(r, g, b)),
                        },
                        18.0,
                    );
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(&t.project)
                            .font(typo::text(11.5))
                            .color(palette::TEXT_FAINT),
                    )
                    .truncate(),
                );
            });
        });
    })
    .response
}

/// A team's column.
fn column_ui(ui: &mut egui::Ui, c: &Column, asked: &mut Option<Asked>) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        // Its colour, its name, who works in it.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, c.team.color);
            ui.add(
                egui::Label::new(
                    RichText::new(&c.team.name)
                        .font(typo::semibold(typo::CARD_TITLE))
                        .color(palette::TEXT),
                )
                .truncate(),
            );
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if c.members.is_empty() {
                ui.label(
                    RichText::new(crate::tr!("Personne pour l'instant", "Nobody yet"))
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
            }
            for (name, ai) in &c.members {
                kit::member_chip(ui, &kit::Member { name, ai: *ai }, CHIP);
            }
        });
        ui.columns(3, |cols| {
            counter(
                &mut cols[0],
                c.doing,
                crate::tr!("en cours", "in progress"),
                palette::ACCENT_LIGHT,
            );
            counter(
                &mut cols[1],
                c.blocked,
                crate::tr!("bloquées", "blocked"),
                palette::BLOCKED,
            );
            counter(
                &mut cols[2],
                c.finished,
                crate::tr!("finies", "finished"),
                palette::DONE,
            )
        });
        if c.tasks.is_empty() {
            faint(ui, crate::tr!("Aucune tâche ouverte.", "No open task."));
        }
        for t in c.tasks.iter().take(MAX_TASKS) {
            if task_card(ui, t).clicked() {
                *asked = Some(Asked::Step(t.project_id.clone(), t.step_id.clone()));
            }
        }
        if c.tasks.len() > MAX_TASKS {
            let more = c.tasks.len() - MAX_TASKS;
            ui.label(
                RichText::new(crate::trf!("+{more} autres", "+{more} more"))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
        }
        if !c.skills.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for s in c.skills.iter().take(MAX_SKILLS) {
                    pill(ui, s, palette::TEXT_SECOND);
                }
                if c.skills.len() > MAX_SKILLS {
                    let rest = &c.skills[MAX_SKILLS..];
                    pill(ui, &format!("+{}", rest.len()), palette::TEXT_FAINT)
                        .on_hover_text(rest.join("\n"));
                }
            });
        }
    });
}

/// How many columns side by side in `width`, and how wide each is.
fn grid(width: f32, n: usize) -> (usize, f32) {
    let fit = ((width + GAP) / (COLUMN_MIN_W + GAP)).floor().max(1.0) as usize;
    let cols = fit.min(n.max(1));
    (cols, (width - GAP * (cols as f32 - 1.0)) / cols as f32)
}

/// The whole screen, centred; `usage` draws the AIs' use of their subscriptions in its card.
fn screen(ui: &mut egui::Ui, m: &Morning, usage: impl FnOnce(&mut egui::Ui)) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(28.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = GAP;
            if head(ui, m, width) {
                asked = Some(Asked::NewGoal);
            }
            ui.add_space(4.0);
            if width >= TWO_CARDS_W {
                let left = ((width - GAP) * 0.58).floor();
                let right = width - GAP - left;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        pending_card(ui, &m.pending, &mut asked);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(right);
                        yesterday_card(ui, &m.yesterday);
                    });
                });
            } else {
                pending_card(ui, &m.pending, &mut asked);
                yesterday_card(ui, &m.yesterday);
            }
            if m.team_only.is_none() {
                flow_card(ui, &m.flow);
            }
            if m.no_teams {
                kit::card(ui, |ui| {
                    card_head(ui, crate::tr!("Équipes", "Teams"), "");
                    faint(
                        ui,
                        crate::tr!(
                            "Cet espace n'a pas d'équipe. Compose-les dans Réglages › Espace et membres.",
                            "This space has no team. Make them up in Settings › Space and members."
                        ),
                    );
                    if kit::button(ui, crate::tr!("Composer les équipes", "Make up the teams"), false)
                        .clicked()
                    {
                        asked = Some(Asked::Teams);
                    }
                });
            } else {
                let (cols, col_w) = grid(width, m.columns.len());
                let top = ui.cursor().top();
                for row in m.columns.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for c in row {
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                column_ui(ui, c, &mut asked);
                            });
                        }
                    });
                }
                let teams = egui::Rect::from_min_max(
                    egui::pos2(ui.min_rect().left(), top),
                    egui::pos2(ui.min_rect().left() + width, ui.cursor().top()),
                );
                crate::app::tutorial::mark(ui, "morning:teams", teams);
            }
            let r = kit::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                card_head(
                    ui,
                    crate::tr!("Consommation des IA", "The AIs' use"),
                    crate::tr!("cette semaine", "this week"),
                );
                usage(ui);
            });
            crate::app::tutorial::mark(ui, "morning:usage", r.response.rect);
        });
    });
    ui.add_space(40.0);
    asked
}

impl NotesApp {
    /// What the screen shows, at `now`.
    fn morning(&self, ctx: &egui::Context, now: u64) -> Morning {
        let me = crate::app::members_ui::my_id(ctx);
        let my_name = self.my_name();
        let people = crate::app::settings::teams::space_people(&self.ws, &me, &my_name);
        let space = crate::space::current();
        let shared = space.server().is_some();
        let pages = self.ws.projects();
        let projects: Vec<ProjectIn> = pages
            .iter()
            .filter_map(|p| {
                Some(ProjectIn {
                    id: &p.id,
                    name: p.display_title(),
                    pr: p.project.as_ref()?,
                })
            })
            .collect();
        let n = projects.len();
        let count = match n {
            0 => crate::tr!("aucun projet", "no project").to_string(),
            1 => crate::tr!("1 projet", "1 project").to_string(),
            n => crate::trf!("{n} projets", "{n} projects"),
        };
        let scope = format!(
            "{} · {} · {count}",
            self.listed_name(&space),
            crate::app::nav_column::space_line(shared, people.len())
        );
        let name_of = |id: &str| {
            projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_default()
        };
        let plans: Vec<PlanWaiting> = projects
            .iter()
            .filter_map(|p| {
                let plan = self.ai.plans.get(p.id).map_or(0, Vec::len);
                let proposed = self.ai.proposals.get(p.id).map_or(0, Vec::len);
                let steps = plan.max(proposed);
                (steps > 0).then(|| PlanWaiting {
                    id: p.id.to_string(),
                    name: p.name.clone(),
                    steps,
                    at: p.pr.last_activity,
                })
            })
            .collect();
        let only = self
            .dashboard_team
            .as_deref()
            .filter(|id| self.ws.teams.iter().any(|t| t.id == *id));
        let columns = columns(&self.ws.teams, &projects, &people, only);
        let flow = flow(&columns, &projects);
        Morning {
            hello: hello(crate::dates::local_hour(now), &my_name),
            date: date_line(local_days(now)),
            scope,
            pending: pending(&self.ws.inbox, plans, &name_of),
            yesterday: yesterday(
                projects.iter().map(|p| (p.name.as_str(), p.pr)),
                &self.ws.runs,
                now,
            ),
            flow,
            columns,
            no_teams: self.ws.teams.is_empty(),
            team_only: only.map(str::to_string),
        }
    }

    /// « Tableau du matin », the new interface's home.
    pub(super) fn morning_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // The new interface is dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let now = crate::model::wall_ms();
        let m = self.morning(&ctx, now);
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("morning")
            .show(ui, |ui| {
                screen(ui, &m, |ui| {
                    if self.subscription_rows(ui, now) == 0 {
                        faint(
                            ui,
                            crate::tr!(
                                "Aucune IA branchée : branche-en une dans Réglages › IA et comptes.",
                                "No AI plugged in: plug one in Settings › AI and accounts."
                            ),
                        );
                    }
                })
            })
            .inner;
        match asked {
            Some(Asked::NewGoal) => {
                self.new_project = Some(projects::NewProject::default());
                self.view = View::Projects;
            }
            Some(Asked::Message(id)) => {
                crate::app::orch_ui::show_message(&ctx, &id);
                actions.push(Action::ShowInbox);
            }
            Some(Asked::Inbox) => actions.push(Action::ShowInbox),
            Some(Asked::Project(id)) => actions.push(Action::Open(id)),
            Some(Asked::Step(project, step)) => {
                crate::app::projects::show_step_details(&ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Some(Asked::Teams) => self.open_settings(SettingsTab::General),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn step(id: &str, status: StepStatus, team: Option<&str>) -> Step {
        let mut s: Step =
            serde_json::from_value(serde_json::json!({ "id": id, "title": id })).unwrap();
        s.status = status;
        s.team_id = team.map(str::to_string);
        s
    }

    fn msg(id: &str, kind: &str, at: u64) -> InboxMsg {
        InboxMsg {
            id: id.into(),
            kind: kind.into(),
            at,
            title: format!("Titre {id}"),
            project: "p1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_greeting_follows_the_hour_and_takes_the_first_name() {
        assert_eq!(hello(8, "Camille Martin"), "Bonjour Camille");
        assert_eq!(hello(14, "Camille"), "Bon après-midi Camille");
        assert_eq!(hello(21, ""), "Bonsoir");
        assert_eq!(hello(2, "  "), "Bonsoir");
    }

    #[test]
    fn the_date_says_the_day_of_the_week() {
        // 2026-12-21 is a Monday.
        let days = crate::dates::days_from_civil(2026, 12, 21);
        assert_eq!(date_line(days), "lundi 21 décembre 2026");
        assert_eq!(weekday(0), "jeudi");
        assert_eq!(weekday(days + 6), "dimanche");
    }

    #[test]
    fn questions_come_first_then_plans_then_unread_failures() {
        let mut answered = msg("q2", "question", 9);
        answered.answer = "oui".into();
        let mut sorting = msg("q3", "question", 9);
        sorting.triage = crate::model::TRIAGE_RUNNING.into();
        let mut read = msg("e2", "erreur", 9);
        read.read = true;
        let mut asked = msg("q1", "question", 5);
        asked.text = format!(
            "Garder l'API ?\n{} recommandation",
            crate::model::ANALYSIS_MARK
        );
        let inbox = vec![
            msg("e1", "erreur", 8),
            asked,
            answered,
            sorting,
            read,
            msg("r1", crate::teams::SENT_BACK_KIND, 7),
            msg("f1", "fin", 9),
        ];
        let plans = vec![PlanWaiting {
            id: "p2".into(),
            name: "Atelier".into(),
            steps: 3,
            at: 1,
        }];
        let list = pending(&inbox, plans, &|id| format!("Projet {id}"));
        let kinds: Vec<(PendingKind, &Asked)> = list.iter().map(|p| (p.kind, &p.ask)).collect();
        assert_eq!(
            kinds,
            vec![
                (PendingKind::Question, &Asked::Message("q1".into())),
                (PendingKind::Plan, &Asked::Project("p2".into())),
                (PendingKind::Failure, &Asked::Message("e1".into())),
                (PendingKind::Failure, &Asked::Message("r1".into())),
            ]
        );
        // A question shows what the AI asked, without the responder's analysis.
        assert_eq!(list[0].title, "Garder l'API ?");
        assert_eq!(list[0].project, "Projet p1");
        assert_eq!(list[1].title, "3 étapes proposées à valider");
    }

    #[test]
    fn yesterday_counts_the_steps_finished_the_sessions_and_the_sent_back() {
        let now = crate::model::now_ms();
        let day = 86_400_000;
        let mut pr = Project::default();
        let mut done = step("Écrire la doc", StepStatus::Done, None);
        done.updated = now - day;
        let mut today = step("Aujourd'hui", StepStatus::Done, None);
        today.updated = now;
        let mut back = step("Renvoyée", StepStatus::Todo, Some("dev"));
        back.sent_back = Some(crate::project::SentBack {
            reason: "faille".into(),
            by: "Claude".into(),
            at: now - day,
            to: "dev".into(),
        });
        pr.steps = vec![done, today, back];
        let runs = vec![
            RunRecord {
                ended: now - day,
                ..Default::default()
            },
            RunRecord {
                ended: now,
                ..Default::default()
            },
        ];
        let y = yesterday([("Atelier", &pr)], &runs, now);
        assert_eq!(
            y,
            Yesterday {
                done: 1,
                sessions: 1,
                sent_back: 1,
                named: vec![("Atelier".into(), "Écrire la doc".into())],
            }
        );
        assert_eq!(
            yesterday([("Atelier", &pr)], &[], now + 3 * day),
            Yesterday::default()
        );
    }

    #[test]
    fn a_column_counts_its_steps_and_what_it_passed_on() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let mut blocked = step("b", StepStatus::Doing, Some("dev"));
        blocked.blocked = "attend une clé".into();
        pr.steps = vec![
            step("d1", StepStatus::Doing, Some("dev")),
            blocked,
            step("t1", StepStatus::Todo, Some("dev")),
            // Passed on by Design and Développement.
            step("t2", StepStatus::Todo, Some("tests")),
            // Through every team.
            step("m", StepStatus::Todo, Some(crate::teams::MERGE)),
            step("x", StepStatus::Done, Some(crate::teams::MERGE)),
            // Finished at Développement.
            step("f", StepStatus::Done, Some("dev")),
            step("none", StepStatus::Doing, None),
        ];
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let mut teams = teams;
        let dev = teams.iter_mut().find(|t| t.id == "dev").unwrap();
        dev.members = vec![
            crate::model::TeamMember {
                person: "k1".into(),
                ..Default::default()
            },
            crate::model::TeamMember {
                ai: crate::setup::Ai::ClaudeCode.key().into(),
                ..Default::default()
            },
        ];
        let people = vec![("k1".to_string(), "Camille".to_string())];
        let cols = columns(&teams, &projects, &people, None);
        assert_eq!(cols.len(), 4);
        let dev = cols.iter().find(|c| c.team.id == "dev").unwrap();
        assert_eq!((dev.doing, dev.blocked, dev.finished), (1, 1, 4));
        let order: Vec<&str> = dev.tasks.iter().map(|t| t.step_id.as_str()).collect();
        assert_eq!(order, ["b", "d1", "t1"]);
        assert_eq!(dev.members[0], ("Camille".to_string(), None));
        assert_eq!(dev.members[1].0, crate::setup::Ai::ClaudeCode.label());
        assert!(dev.members[1].1.is_some());
        let security = cols.iter().find(|c| c.team.id == "security").unwrap();
        assert_eq!((security.tasks.len(), security.finished), (0, 2));
        // The flow: each team's open steps, then the merge.
        let f = flow(&cols, &projects);
        let counts: Vec<usize> = f.iter().map(|s| s.3).collect();
        assert_eq!(counts, [0, 3, 1, 0, 1]);
        assert_eq!(f[1].2, "Camille +1");
        // Filtered on a team: its column alone.
        let only = columns(&teams, &projects, &people, Some("tests"));
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].team.id, "tests");
    }

    #[test]
    fn the_columns_wrap_on_a_narrow_screen() {
        assert_eq!(grid(1160.0, 4).0, 4);
        // The page beside the 300 px left side of a 1320 px window.
        assert_eq!(grid(956.0, 4).0, 4);
        assert_eq!(grid(600.0, 4).0, 2);
        assert_eq!(grid(240.0, 4).0, 1);
        assert_eq!(grid(1160.0, 1), (1, 1160.0));
    }

    fn morning() -> Morning {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        pr.steps = vec![step("Brancher l'export", StepStatus::Doing, Some("dev"))];
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let columns = columns(&teams, &projects, &[], None);
        let flow = flow(&columns, &projects);
        let mut q = msg("q1", "question", crate::model::now_ms());
        q.text = "Garder l'API ?".into();
        Morning {
            hello: "Bonjour Camille".into(),
            date: "lundi 21 décembre 2026".into(),
            scope: "Atelier · Privé · 1 membre · 1 projet".into(),
            pending: pending(&[q], Vec::new(), &|_| "Atelier".into()),
            yesterday: Yesterday::default(),
            flow,
            columns,
            no_teams: false,
            team_only: None,
        }
    }

    fn harness(m: Morning, w: f32) -> Harness<'static, (bool, Morning, Option<Asked>)> {
        let mut h = Harness::builder().with_size([w, 1200.0]).build_ui_state(
            |ui, (ready, m, asked): &mut (bool, Morning, Option<Asked>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(a) = screen(ui, m, |ui| {
                        ui.label("Claude Code 42 %");
                    }) {
                        *asked = Some(a);
                    }
                });
            },
            (false, m, None),
        );
        h.run();
        h
    }

    #[test]
    fn the_screen_shows_every_part_and_its_buttons_answer() {
        let mut h = harness(morning(), 1280.0);
        h.get_by_label("Bonjour Camille");
        h.get_by_label("lundi 21 décembre 2026 · Atelier · Privé · 1 membre · 1 projet");
        h.get_by_label("À traiter");
        h.get_by_label("Hier en résumé");
        h.get_by_label("Rien n'a avancé hier dans cet espace.");
        h.get_by_label("Flux des tâches");
        h.get_by_label("Développement");
        h.get_by_label("Sécurité");
        h.get_by_label("Consommation des IA");
        h.get_by_label("Claude Code 42 %");
        h.get_by_label("Garder l'API ?");
        h.get_by_label("Répondre").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Message("q1".into())));
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("Brancher l'export · Atelier").click();
        h.run();
        assert_eq!(
            h.state().2,
            Some(Asked::Step("p1".into(), "Brancher l'export".into()))
        );
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("+ Nouvel objectif").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::NewGoal));
    }

    #[test]
    fn a_narrow_screen_and_a_space_without_teams_still_read() {
        let mut m = morning();
        m.columns.clear();
        m.no_teams = true;
        m.pending.clear();
        let mut h = harness(m, 420.0);
        h.get_by_label("Bonjour Camille");
        h.get_by_label("Rien ne t'attend : aucune question, aucun plan à valider, aucun échec.");
        h.get_by_label("Composer les équipes").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Teams));
    }
}
