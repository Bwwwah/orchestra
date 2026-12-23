//! « Mes tâches »: the open steps the person is responsible for, from every project of the
//! space shown, grouped by project.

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectMember;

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
}
