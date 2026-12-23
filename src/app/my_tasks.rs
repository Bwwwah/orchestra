//! « Mes tâches »: the open steps the person is responsible for, from every project of the
//! space shown, grouped by project.

use super::projects::{BLUE, ORANGE, card, chip, show_steps, step_icon, step_line};
use super::style::{BODY, TITLE};
use super::*;
use crate::project::{Step, StepStatus};

mod screen;

/// One project's share of the person's tasks.
struct ProjectTasks<'a> {
    id: &'a str,
    title: String,
    icon: &'a str,
    /// Those in progress first, each group in the project's own order.
    steps: Vec<&'a Step>,
}

/// The open steps `me` is responsible for, one entry per project that has some, most
/// recently active project first. Nothing when `me` is unknown: an empty id would match
/// every step nobody is responsible for.
fn my_tasks<'a>(ws: &'a Workspace, me: &str) -> Vec<ProjectTasks<'a>> {
    if me.is_empty() {
        return vec![];
    }
    ws.projects()
        .into_iter()
        .filter_map(|page| {
            let mut steps: Vec<&Step> = page
                .project
                .as_ref()?
                .steps
                .iter()
                .filter(|s| s.assignee == me && s.status != StepStatus::Done)
                .collect();
            steps.sort_by_key(|s| s.status != StepStatus::Doing);
            (!steps.is_empty()).then(|| ProjectTasks {
                id: &page.id,
                title: page.display_title(),
                icon: page_icon(page),
                steps,
            })
        })
        .collect()
}

/// What the sidebar shows for « Mes tâches »: None, no entry (nobody to give a step to, as
/// in a space of one's own, and no step of the person's); else how many are open.
pub(super) fn sidebar_count(ws: &Workspace, me: &str) -> Option<usize> {
    let n: usize = my_tasks(ws, me).iter().map(|p| p.steps.len()).sum();
    let team = || {
        ws.projects()
            .iter()
            .filter_map(|p| p.project.as_ref())
            .any(|x| x.members.iter().any(|m| m.ai.is_empty()))
    };
    (n > 0 || team()).then_some(n)
}

/// The tasks, one card per project. Returns the id of the project clicked.
/// The project to open, and the task clicked in it (None: its title was).
fn task_list(
    ui: &mut egui::Ui,
    tasks: &[ProjectTasks],
    t: &Tone,
) -> Option<(String, Option<String>)> {
    let mut open = None;
    for p in tasks {
        card(ui, t, 0.0, |ui| {
            let title = format!("{} {}", p.icon, p.title);
            let head = ui
                .add(
                    egui::Label::new(RichText::new(title).font(semibold(BODY)).color(t.text))
                        .truncate()
                        .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if head.clicked() {
                open = Some((p.id.to_string(), None));
            }
            ui.add_space(6.0);
            for s in &p.steps {
                ui.horizontal(|ui| {
                    let icon = step_icon(ui, &s.id, s.status, t);
                    if !s.blocked.is_empty() {
                        chip(
                            ui,
                            crate::tr!("Bloquée", "Blocked"),
                            ORANGE,
                            egui::Sense::hover(),
                        )
                        .on_hover_text(&s.blocked);
                    }
                    if s.status == StepStatus::Doing {
                        chip(ui, s.status.label(), BLUE, egui::Sense::hover());
                    }
                    let faces = faces::Faces::of(ui.ctx());
                    let job = super::rich::inline_job(&s.title, BODY, t.text, false, faces);
                    let room = ui.available_width();
                    if step_line(ui, job, room).clicked() || icon.clicked() {
                        open = Some((p.id.to_string(), Some(s.id.clone())));
                    }
                });
                ui.add_space(4.0);
            }
        });
        ui.add_space(12.0);
    }
    open
}

impl NotesApp {
    pub(super) fn my_tasks_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = tone(ui.visuals().dark_mode);
        let avail = ui.available_width();
        let width = 860.0f32.min(avail - 40.0).max(320.0);
        let me = super::members_ui::my_id(ui.ctx());
        let tasks = my_tasks(&self.ws, &me);
        let mut open = None;
        ui.add_space(50.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(20.0));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(
                    RichText::new(crate::tr!("Mes tâches", "My tasks"))
                        .font(bold(TITLE))
                        .color(t.text),
                );
                ui.label(
                    RichText::new(crate::tr!(
                        "Les tâches à faire dont vous êtes responsable, dans les projets de cet espace.",
                        "The open tasks you are responsible for, in this space's projects."
                    ))
                    .color(t.secondary),
                );
                ui.add_space(16.0);
                if tasks.is_empty() {
                    ui.label(
                        RichText::new(crate::tr!(
                            "Aucune tâche ne vous est assignée.",
                            "No task is assigned to you."
                        ))
                        .color(t.tertiary)
                        .italics(),
                    );
                }
                open = task_list(ui, &tasks, &t);
            });
        });
        if let Some((id, step)) = open {
            show_steps(ui.ctx(), &id);
            if let Some(step) = step {
                super::projects::select_task(ui.ctx(), &id, &step);
            }
            actions.push(Action::Open(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectMember;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Two projects: « Site » (one step of mine to do, one in progress, one done, one of
    /// someone else's, one of nobody's) and « Vide » (nothing of mine).
    fn workspace() -> Workspace {
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let empty = ws.create_project("Vide", "");
        // The tests' fonts have no emoji, the projects' own icon.
        ws.page_mut(&site).unwrap().icon = "S".into();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let ids: Vec<String> = ["Écrire", "Tester", "Publier", "Relire", "Ranger"]
            .iter()
            .map(|title| pr.add_step(title, "moi"))
            .collect();
        for (i, who) in [(0, "moi-id"), (1, "moi-id"), (2, "moi-id"), (3, "ana")] {
            pr.steps
                .iter_mut()
                .find(|s| s.id == ids[i])
                .unwrap()
                .assignee = who.into();
        }
        pr.set_step_status(&ids[1], StepStatus::Doing);
        pr.set_step_status(&ids[2], StepStatus::Done);
        let pr = ws.page_mut(&empty).unwrap().project.as_mut().unwrap();
        pr.add_step("Autre", "moi");
        ws
    }

    #[test]
    fn my_tasks_are_my_open_steps_by_project_those_in_progress_first() {
        let ws = workspace();
        let tasks = my_tasks(&ws, "moi-id");
        assert_eq!(tasks.len(), 1, "a project without any of mine isn't listed");
        assert_eq!(tasks[0].title, "Site");
        let titles: Vec<&str> = tasks[0].steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Tester", "Écrire"]);
        assert!(my_tasks(&ws, "").is_empty(), "steps of nobody aren't mine");
    }

    #[test]
    fn a_trashed_project_gives_no_task() {
        let mut ws = workspace();
        let id = my_tasks(&ws, "moi-id")[0].id.to_string();
        ws.page_mut(&id).unwrap().trashed = true;
        assert!(my_tasks(&ws, "moi-id").is_empty());
    }

    #[test]
    fn the_sidebar_entry_shows_for_a_team_or_for_tasks_of_mine() {
        let mut ws = workspace();
        assert_eq!(sidebar_count(&ws, "moi-id"), Some(2));
        // A space of one's own, nobody to give a step to: no entry.
        assert_eq!(sidebar_count(&ws, "bob"), None);
        let id = my_tasks(&ws, "moi-id")[0].id.to_string();
        ws.page_mut(&id).unwrap().project.as_mut().unwrap().members = vec![ProjectMember {
            id: "bob".into(),
            name: "Bob".into(),
            role: Default::default(),
            ai: String::new(),
        }];
        assert_eq!(sidebar_count(&ws, "bob"), Some(0));
    }

    /// The id of the task titled `title` among `tasks`.
    fn ws_task_id(tasks: &[ProjectTasks], title: &str) -> Option<String> {
        tasks
            .iter()
            .flat_map(|p| p.steps.iter())
            .find(|s| s.title == title)
            .map(|s| s.id.clone())
    }

    #[test]
    fn a_click_on_a_task_or_on_its_project_s_name_asks_for_that_project() {
        let ws = workspace();
        let site = my_tasks(&ws, "moi-id")[0].id.to_string();
        let ecrire = ws_task_id(&my_tasks(&ws, "moi-id"), "Écrire");
        // (the fonts are in place, the last click).
        let mut h = Harness::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                move |ui, s: &mut (bool, Option<(String, Option<String>)>)| {
                    if !s.0 {
                        return;
                    }
                    let t = tone(false);
                    if let Some(id) = task_list(ui, &my_tasks(&ws, "moi-id"), &t) {
                        s.1 = Some(id);
                    }
                },
                (false, None),
            );
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().0 = true;
        h.run();
        assert!(h.query_by_label("Publier").is_none(), "finished");
        assert!(h.query_by_label("Relire").is_none(), "someone else's");
        h.get_by_label("Écrire").click();
        h.run();
        // The project, and the task to show in its details.
        let (p, task) = h.state().1.clone().unwrap();
        assert_eq!(p, site);
        assert_eq!(task, ecrire);
        h.state_mut().1 = None;
        h.get_by_label_contains("Site").click();
        h.run();
        assert_eq!(h.state().1.clone(), Some((site.clone(), None)));
    }
}
