//! « Mes tâches » in the new interface (`Settings::new_ui`): the open steps the person is
//! responsible for, in every project of the space, seen two ways. « Par urgence »: what
//! blocks an AI, what is for today (late, due today, high priority, in progress), and the
//! rest for later. « Par projet »: a card per project. Each row: a box to tick the step
//! done, its title, its project and team, why it is where it is, its due day (red when
//! late) and a button opening the screen to act on it.

use super::*;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::StepPriority;

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 24.0;
const MAX_W: f32 = 960.0;
/// Below this width, the head's switch goes under its title.
const HEAD_ONE_ROW_W: f32 = 560.0;
/// Between two cards.
const GAP: f32 = 16.0;

/// Where a task goes in « Par urgence », in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Urgency {
    /// An AI said it is blocked on it.
    Blocking,
    /// Late, due today, of high priority, or in progress.
    Today,
    Later,
}

impl Urgency {
    const ALL: [Urgency; 3] = [Urgency::Blocking, Urgency::Today, Urgency::Later];

    fn label(self) -> &'static str {
        match self {
            Urgency::Blocking => crate::tr!("Ce qui bloque une IA", "Blocking an AI"),
            Urgency::Today => crate::tr!("Aujourd'hui", "Today"),
            Urgency::Later => crate::tr!("Plus tard", "Later"),
        }
    }

    fn color(self) -> Color32 {
        match self {
            Urgency::Blocking => palette::BLOCKED,
            Urgency::Today => palette::ACCENT,
            Urgency::Later => palette::TEXT_FAINT,
        }
    }
}

/// How the screen shows the tasks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    ByUrgency,
    ByProject,
}

/// A task's due day: what is said, and whether it is past.
#[derive(Clone, Debug, PartialEq)]
struct Due {
    text: String,
    late: bool,
}

/// One of the person's open steps, sorted.
struct Task<'a> {
    project_id: &'a str,
    project: String,
    step: &'a Step,
    urgency: Urgency,
    /// Why it is where it is: what blocks it, how late it is…
    reason: String,
    due: Option<Due>,
    /// None until the steps have a team.
    team: Option<NavTeam>,
    /// The question waiting for the person in its project, while an AI is blocked on it:
    /// the button answers it.
    question: Option<&'a str>,
    /// Its project can't be changed here: its box can't be ticked.
    read_only: bool,
}

/// Days from `from` to `to` (« 2026-12-18 »); None if either isn't a day.
fn days_between(from: &str, to: &str) -> Option<i64> {
    Some(crate::dates::day_index(to)? - crate::dates::day_index(from)?)
}

/// The first line of `text`, trimmed.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("").trim()
}

/// Where step `s` goes on `today`, and why.
fn urgency(s: &Step, today: &str) -> (Urgency, String) {
    if !s.blocked.trim().is_empty() {
        return (Urgency::Blocking, first_line(&s.blocked).to_string());
    }
    let ahead = (!s.due.is_empty())
        .then(|| days_between(today, &s.due))
        .flatten();
    match ahead {
        Some(n) if n < 0 => {
            let n = -n;
            let said = if n == 1 {
                crate::tr!("En retard d'un jour", "One day late").to_string()
            } else {
                crate::trf!("En retard de {} jours", "{} days late", n)
            };
            return (Urgency::Today, said);
        }
        Some(0) => {
            return (
                Urgency::Today,
                crate::tr!("À rendre aujourd'hui", "Due today").into(),
            );
        }
        _ => {}
    }
    if s.priority == StepPriority::High {
        return (
            Urgency::Today,
            crate::tr!("Priorité haute", "High priority").into(),
        );
    }
    if s.status == StepStatus::Doing {
        return (Urgency::Today, crate::tr!("En cours", "In progress").into());
    }
    let said = match ahead {
        Some(1) => crate::tr!("À rendre demain", "Due tomorrow").to_string(),
        Some(n) => crate::trf!("À rendre dans {} jours", "Due in {} days", n),
        None if s.priority == StepPriority::Low => {
            crate::tr!("Priorité basse", "Low priority").into()
        }
        None => crate::tr!("Sans échéance", "No due day").into(),
    };
    (Urgency::Later, said)
}

/// `due` as said on a row on `today`: « Aujourd'hui », « Demain », « 24/12 », « 03/01/2027 »
/// for another year; red when past. None without a day.
fn due_of(due: &str, today: &str) -> Option<Due> {
    if due.is_empty() {
        return None;
    }
    let ahead = days_between(today, due);
    let text = match (ahead, due.get(0..4), due.get(5..7), due.get(8..10)) {
        (Some(0), ..) => crate::tr!("Aujourd'hui", "Today").to_string(),
        (Some(1), ..) => crate::tr!("Demain", "Tomorrow").to_string(),
        (_, Some(y), Some(m), Some(d)) if today.starts_with(y) => format!("{d}/{m}"),
        (_, Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"),
        _ => due.to_string(),
    };
    Some(Due {
        text,
        late: ahead.is_some_and(|n| n < 0),
    })
}

/// A step's team, None until the steps have one.
fn team_of(_: &Step) -> Option<NavTeam> {
    None
}

/// The person's tasks on `today`, most urgent first: by urgency, then the late and the soon
/// due ones, then priority; otherwise in the order of `my_tasks` (the most recently active
/// project first, the steps in progress first).
fn tasks<'a>(ws: &'a Workspace, me: &str, today: &str) -> Vec<Task<'a>> {
    let mut out: Vec<Task<'a>> = Vec::new();
    for p in my_tasks(ws, me) {
        let read_only = ws
            .page(p.id)
            .and_then(|page| page.project.as_ref())
            .is_some_and(|pr| pr.read_only);
        // The newest question still waiting for the person in this project.
        let question = ws
            .inbox
            .iter()
            .rev()
            .find(|m| m.project == p.id && m.waits_for_person())
            .map(|m| m.id.as_str());
        for s in p.steps {
            let (urgency, reason) = urgency(s, today);
            out.push(Task {
                project_id: p.id,
                project: format!("{} {}", p.icon, p.title).trim().to_string(),
                step: s,
                urgency,
                reason,
                due: due_of(&s.due, today),
                team: team_of(s),
                question: question.filter(|_| urgency == Urgency::Blocking),
                read_only,
            });
        }
    }
    out.sort_by(|a, b| {
        let due = |t: &Task| (t.step.due.is_empty(), t.step.due.clone());
        (a.urgency, due(a), a.step.priority).cmp(&(b.urgency, due(b), b.step.priority))
    });
    out
}

/// What a click on the screen asks, done once it is drawn.
#[derive(Debug, PartialEq)]
enum Asked {
    /// A task's box: (project, step) done.
    Tick(String, String),
    /// A task's title or « Ouvrir »: (project, step), its details.
    Open(String, String),
    /// « Répondre »: the question, in the inbox.
    Answer(String),
}

fn mode_key() -> egui::Id {
    egui::Id::unique("my-tasks-mode")
}

impl NotesApp {
    pub(in crate::app) fn my_tasks_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // The new interface is dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let me = crate::app::members_ui::my_id(&ctx);
        let today = crate::auto::local_day(crate::model::now_ms());
        let mut mode: Mode = ctx.data(|d| d.get_temp(mode_key())).unwrap_or_default();
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("my-tasks")
            .show(ui, |ui| {
                let list = tasks(&self.ws, &me, &today);
                screen(ui, &list, &mut mode)
            })
            .inner;
        ctx.data_mut(|d| d.insert_temp(mode_key(), mode));
        match asked {
            Some(Asked::Tick(project, step)) => {
                let teams = self.ws.teams.clone();
                if let Some(pr) = self.ws.page_mut(&project).and_then(|p| p.project.as_mut()) {
                    // A team's step goes on to the next one, and only a manager merges.
                    crate::app::projects::set_status(pr, &step, StepStatus::Done, &me, &teams);
                }
            }
            Some(Asked::Open(project, step)) => {
                crate::app::projects::show_step_details(&ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Some(Asked::Answer(id)) => {
                crate::app::orch_ui::show_message(&ctx, &id);
                actions.push(Action::ShowInbox);
            }
            None => {}
        }
    }
}

/// The whole screen, centred: its head, then the tasks as `mode` says.
fn screen(ui: &mut egui::Ui, list: &[Task], mode: &mut Mode) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            head(ui, list, mode);
            ui.add_space(12.0);
            if list.is_empty() {
                kit::card(ui, |ui| {
                    ui.label(
                        RichText::new(crate::tr!(
                            "Aucune étape ouverte ne t'est confiée.",
                            "No open step is yours."
                        ))
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT_FAINT),
                    );
                });
            }
            asked = match mode {
                Mode::ByUrgency => by_urgency(ui, list),
                Mode::ByProject => by_project(ui, list),
            };
            ui.add_space(PAD);
        });
    });
    asked
}

/// The title, how many tasks in how many projects, and the switch between the two views.
fn head(ui: &mut egui::Ui, list: &[Task], mode: &mut Mode) {
    let title = RichText::new(crate::tr!("Mes tâches", "My tasks"))
        .font(typo::title(typo::SCREEN_TITLE))
        .color(palette::TEXT);
    let choices = [
        (Mode::ByUrgency, crate::tr!("Par urgence", "By urgency")),
        (Mode::ByProject, crate::tr!("Par projet", "By project")),
    ];
    if ui.available_width() >= HEAD_ONE_ROW_W {
        ui.horizontal(|ui| {
            ui.label(title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                kit::segmented(ui, mode, &choices);
            });
        });
    } else {
        ui.label(title);
        kit::segmented(ui, mode, &choices);
    }
    let mut projects: Vec<&str> = list.iter().map(|t| t.project_id).collect();
    projects.sort_unstable();
    projects.dedup();
    let said = match (list.len(), projects.len()) {
        (0, _) => crate::tr!(
            "Les étapes dont tu es responsable, dans tous les projets de l'espace.",
            "The steps you are responsible for, in every project of the space."
        )
        .to_string(),
        (1, _) => crate::tr!(
            "Une étape ouverte, dans un projet.",
            "One open step, in one project."
        )
        .to_string(),
        (n, 1) => crate::trf!(
            "{} étapes ouvertes, dans un projet.",
            "{} open steps, in one project.",
            n
        ),
        (n, p) => crate::trf!(
            "{} étapes ouvertes, dans {} projets.",
            "{} open steps, in {} projects.",
            n,
            p
        ),
    };
    ui.label(
        RichText::new(said)
            .font(typo::text(typo::TEXT))
            .color(palette::TEXT_SECOND),
    );
}

/// A card per urgency that holds tasks, the most urgent first.
fn by_urgency(ui: &mut egui::Ui, list: &[Task]) -> Option<Asked> {
    let mut asked = None;
    for u in Urgency::ALL {
        let of: Vec<&Task> = list.iter().filter(|t| t.urgency == u).collect();
        if of.is_empty() {
            continue;
        }
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            card_head(ui, Some(u.color()), u.label(), of.len());
            for (i, t) in of.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                asked = row(ui, t, true).or(asked.take());
            }
        });
        ui.add_space(GAP);
    }
    asked
}

/// A card per project, in the order of the tasks' urgency within it.
fn by_project(ui: &mut egui::Ui, list: &[Task]) -> Option<Asked> {
    // The projects in the order `my_tasks` gives them, whatever the tasks' sorting.
    let mut order: Vec<&str> = Vec::new();
    for t in list {
        if !order.contains(&t.project_id) {
            order.push(t.project_id);
        }
    }
    let mut asked = None;
    for id in order {
        let of: Vec<&Task> = list.iter().filter(|t| t.project_id == id).collect();
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            card_head(ui, None, &of[0].project, of.len());
            for (i, t) in of.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                asked = row(ui, t, false).or(asked.take());
            }
        });
        ui.add_space(GAP);
    }
    asked
}

/// A card's head: a dot of `color` if any, its name and how many tasks it holds.
fn card_head(ui: &mut egui::Ui, color: Option<Color32>, name: &str, n: usize) {
    ui.horizontal(|ui| {
        // The name beside it says it: the dot is only paint.
        if let Some(c) = color {
            let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(kit::DOT), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), kit::DOT / 2.0, c);
        }
        ui.add(
            egui::Label::new(
                RichText::new(name)
                    .font(typo::semibold(typo::CARD_TITLE))
                    .color(palette::TEXT),
            )
            .truncate(),
        );
        ui.label(
            RichText::new(n.to_string())
                .font(typo::medium(typo::CAPTION))
                .color(palette::TEXT_FAINT),
        );
    });
}

/// One task: its box, its title and under it its project (`with_project`), its team and
/// why; on the right its due day and its button.
fn row(ui: &mut egui::Ui, t: &Task, with_project: bool) -> Option<Asked> {
    let s = t.step;
    let open = || Asked::Open(t.project_id.to_string(), s.id.clone());
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if crate::app::projects::check_box(ui, false, !t.read_only, &s.title).clicked() {
            asked = Some(Asked::Tick(t.project_id.to_string(), s.id.clone()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (label, to) = match t.question {
                Some(q) => (
                    crate::tr!("Répondre", "Answer"),
                    Asked::Answer(q.to_string()),
                ),
                None if t.urgency == Urgency::Blocking => {
                    (crate::tr!("Débloquer", "Unblock"), open())
                }
                None => (crate::tr!("Ouvrir", "Open"), open()),
            };
            let main = t.urgency == Urgency::Blocking;
            if kit::button(ui, label, main).clicked() {
                asked = Some(to);
            }
            if let Some(d) = &t.due {
                let ink = if d.late {
                    palette::SENT_BACK
                } else {
                    palette::TEXT_SECOND
                };
                let said = if d.late {
                    crate::trf!("En retard : prévue pour le {}", "Late: due {}", s.due)
                } else {
                    crate::trf!("Prévue pour le {}", "Due {}", s.due)
                };
                ui.label(
                    RichText::new(&d.text)
                        .font(typo::medium(typo::CAPTION))
                        .color(ink),
                )
                .on_hover_text(said);
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = ui
                    .add(
                        egui::Label::new(
                            RichText::new(&s.title)
                                .font(typo::text(typo::TEXT))
                                .color(palette::TEXT),
                        )
                        .truncate()
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if title.clicked() {
                    asked = Some(open());
                }
                facts(ui, t, with_project);
            });
        });
    });
    asked
}

/// Under a task's title: its project, its team, why it is where it is, on one line.
fn facts(ui: &mut egui::Ui, t: &Task, with_project: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let caption = |ui: &mut egui::Ui, text: &str, ink: Color32| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(typo::text(typo::CAPTION))
                        .color(ink),
                )
                .truncate(),
            )
        };
        let dot = |ui: &mut egui::Ui| caption(ui, "·", palette::TEXT_FAINT);
        let mut any = false;
        if with_project {
            caption(ui, &t.project, palette::TEXT_SECOND);
            any = true;
        }
        if let Some(team) = &t.team {
            if any {
                dot(ui);
            }
            kit::status_dot(ui, team.color, &team.name);
            caption(ui, &team.name, palette::TEXT_SECOND);
            any = true;
        }
        // In progress, said beside a reason that says something else.
        if t.step.status == StepStatus::Doing && t.reason != crate::tr!("En cours", "In progress") {
            if any {
                dot(ui);
            }
            caption(
                ui,
                crate::tr!("En cours", "In progress"),
                palette::ACCENT_LIGHT,
            );
            any = true;
        }
        if !t.reason.is_empty() {
            if any {
                dot(ui);
            }
            let ink = match t.urgency {
                Urgency::Blocking => palette::BLOCKED,
                _ if t.due.as_ref().is_some_and(|d| d.late) => palette::SENT_BACK,
                _ => palette::TEXT_FAINT,
            };
            let r = caption(ui, &t.reason, ink);
            // What blocks it in full: the reason has its first line only.
            if t.urgency == Urgency::Blocking {
                r.on_hover_text(t.step.blocked.trim());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const TODAY: &str = "2026-12-18";

    fn step(edit: impl FnOnce(&mut Step)) -> Step {
        let mut pr = crate::project::Project::default();
        pr.add_step("Tâche", "moi");
        let mut s = pr.steps.remove(0);
        edit(&mut s);
        s
    }

    #[test]
    fn a_step_goes_where_its_urgency_says_with_why() {
        let u = |s: Step| urgency(&s, TODAY);
        assert_eq!(
            u(step(|s| {
                s.blocked = "Il manque la clé d'API\nDétails…".into();
                s.due = "2026-12-01".into();
            })),
            (Urgency::Blocking, "Il manque la clé d'API".into())
        );
        assert_eq!(
            u(step(|s| s.due = "2026-12-15".into())),
            (Urgency::Today, "En retard de 3 jours".into())
        );
        assert_eq!(
            u(step(|s| s.due = "2026-12-17".into())),
            (Urgency::Today, "En retard d'un jour".into())
        );
        assert_eq!(
            u(step(|s| s.due = TODAY.into())),
            (Urgency::Today, "À rendre aujourd'hui".into())
        );
        assert_eq!(
            u(step(|s| s.priority = StepPriority::High)),
            (Urgency::Today, "Priorité haute".into())
        );
        assert_eq!(
            u(step(|s| s.status = StepStatus::Doing)),
            (Urgency::Today, "En cours".into())
        );
        assert_eq!(
            u(step(|s| s.due = "2026-12-19".into())),
            (Urgency::Later, "À rendre demain".into())
        );
        assert_eq!(
            u(step(|s| s.due = "2027-01-02".into())),
            (Urgency::Later, "À rendre dans 15 jours".into())
        );
        assert_eq!(
            u(step(|s| s.priority = StepPriority::Low)),
            (Urgency::Later, "Priorité basse".into())
        );
        assert_eq!(u(step(|_| {})), (Urgency::Later, "Sans échéance".into()));
    }

    #[test]
    fn a_due_day_is_said_short_and_red_when_past() {
        let d = |due: &str| due_of(due, TODAY);
        assert_eq!(d(""), None);
        let said = |due: &str| d(due).map(|d| (d.text, d.late)).unwrap();
        assert_eq!(said(TODAY), ("Aujourd'hui".into(), false));
        assert_eq!(said("2026-12-19"), ("Demain".into(), false));
        assert_eq!(said("2026-12-24"), ("24/12".into(), false));
        assert_eq!(said("2026-12-02"), ("02/12".into(), true));
        assert_eq!(said("2027-01-03"), ("03/01/2027".into(), false));
    }

    /// « Site »: a step blocked (with a question waiting in the project), one late, one for
    /// later (« Relire »), one finished, one of someone else's; « Blog »: one for later.
    fn workspace() -> Workspace {
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let blog = ws.create_project("Blog", "");
        // The tests' fonts have no emoji, the projects' own icon.
        for (id, icon) in [(&site, "S"), (&blog, "B")] {
            ws.page_mut(id).unwrap().icon = icon.into();
        }
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        for (title, who) in [
            ("Relire", "moi"),
            ("Bloquée", "moi"),
            ("En retard", "moi"),
            ("Finie", "moi"),
            ("À Ana", "ana"),
        ] {
            let id = pr.add_step(title, "moi");
            let s = pr.steps.iter_mut().find(|s| s.id == id).unwrap();
            s.assignee = who.into();
            match title {
                "Bloquée" => s.blocked = "Quelle base choisir ?".into(),
                "En retard" => s.due = "2026-12-10".into(),
                _ => {}
            }
            if title == "Finie" {
                pr.set_step_status(&id, StepStatus::Done);
            }
        }
        let pr = ws.page_mut(&blog).unwrap().project.as_mut().unwrap();
        pr.add_step("Article", "moi");
        pr.steps[0].assignee = "moi".into();
        ws.inbox.push(crate::model::InboxMsg {
            id: "q1".into(),
            kind: "question".into(),
            project: site,
            title: "Quelle base ?".into(),
            ..Default::default()
        });
        ws
    }

    #[test]
    fn the_tasks_are_mine_and_open_the_most_urgent_first() {
        let ws = workspace();
        let list = tasks(&ws, "moi", TODAY);
        let got: Vec<(&str, Urgency)> = list
            .iter()
            .map(|t| (t.step.title.as_str(), t.urgency))
            .collect();
        assert_eq!(
            got[..2],
            [
                ("Bloquée", Urgency::Blocking),
                ("En retard", Urgency::Today)
            ]
        );
        // Same urgency: in the order of `my_tasks`, whichever project is the most recent.
        let mut later: Vec<(&str, Urgency)> = got[2..].to_vec();
        later.sort();
        assert_eq!(
            later,
            [("Article", Urgency::Later), ("Relire", Urgency::Later)]
        );
        // The blocked one answers the question waiting in its project; the others don't.
        assert_eq!(list[0].question, Some("q1"));
        assert!(list[1..].iter().all(|t| t.question.is_none()));
        assert!(list[1].due.as_ref().unwrap().late);
    }

    fn harness(ws: Workspace, mode: Mode) -> Harness<'static, Option<Asked>> {
        Harness::builder().with_size([900.0, 900.0]).build_ui_state(
            move |ui, asked: &mut Option<Asked>| {
                crate::app::setup_fonts(ui.ctx());
                let list = tasks(&ws, "moi", TODAY);
                let mut m = mode;
                if let Some(a) = screen(ui, &list, &mut m) {
                    *asked = Some(a);
                }
            },
            None,
        )
    }

    #[test]
    fn by_urgency_a_card_per_urgency_and_a_button_for_each_task() {
        let ws = workspace();
        let site = ws
            .projects()
            .iter()
            .find(|p| p.title == "Site")
            .unwrap()
            .id
            .clone();
        let mut h = harness(ws, Mode::ByUrgency);
        h.run();
        h.get_by_label("Ce qui bloque une IA");
        h.get_by_label("Aujourd'hui");
        h.get_by_label("Plus tard");
        h.get_by_label("4 étapes ouvertes, dans 2 projets.");
        assert!(h.query_by_label("Finie").is_none());
        assert!(h.query_by_label("À Ana").is_none());
        h.get_by_label("En retard de 8 jours");
        h.get_by_label("10/12");
        // A blocked task with a question waiting: answer it.
        h.get_by_label("Répondre").click();
        h.run();
        assert_eq!(*h.state(), Some(Asked::Answer("q1".into())));
        // Its box ticks it done.
        h.get_by_role_and_label(egui::Role::CheckBox, "En retard")
            .click();
        h.run();
        assert!(matches!(h.state(), Some(Asked::Tick(p, _)) if *p == site));
        // Its title opens it.
        h.get_by_role_and_label(egui::Role::Label, "En retard")
            .click();
        h.run();
        assert!(matches!(h.state(), Some(Asked::Open(p, _)) if *p == site));
    }

    #[test]
    fn by_project_a_card_per_project() {
        let mut h = harness(workspace(), Mode::ByProject);
        h.run();
        h.get_by_label("S Site");
        h.get_by_label("B Blog");
        assert!(h.query_by_label("Ce qui bloque une IA").is_none());
        assert_eq!(h.query_all_by_label("Ouvrir").count(), 3);
    }

    #[test]
    fn nothing_of_mine_says_so() {
        let mut h = harness(Workspace::default(), Mode::ByUrgency);
        h.run();
        h.get_by_label("Aucune étape ouverte ne t'est confiée.");
    }
}
