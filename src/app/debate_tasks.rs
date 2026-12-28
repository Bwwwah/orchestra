//! What a decided debate makes of the task it is about (`TaskGroup::debate`). Accepted: the AI
//! splits the request again with what the debate concluded, and its proposal waits in the
//! project's « Tâches » tab, told in the inbox. Given up: the task is closed
//! (`debate::start::close_tasks`).
//!
//! Without an answer from the AI, or with « Je fais tout moi-même », the sub-tasks proposed
//! before the debate are proposed again: the person is never left without a way on.

use super::ai_sort::{Proposal, Target, Wish};
use super::*;
use crate::debate::{Status, TASK_KIND};
use crate::model::Team;
use crate::project::{GroupPlan, NewTasks, Project};
use crate::sync::split::{Split, Subtask};

/// The task debate `id` is about.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Linked {
    /// Its sub-tasks are still to add: its project's page, and its group.
    Waiting(String, String),
    /// Its sub-tasks are there, in the project of this page.
    Started(String),
}

/// The task debate `id` is about; None: none, or it is only read here.
pub(super) fn task_of(ws: &Workspace, id: &str) -> Option<Linked> {
    let projects = ws.pages.iter().filter(|p| !p.trashed);
    let mut projects = projects.filter_map(|p| Some((p, p.project.as_ref()?)));
    projects.find_map(|(p, pr)| {
        let mut waiting = pr.debated().filter(|_| !pr.read_only);
        if let Some(g) = waiting.find(|g| g.debate.as_deref() == Some(id)) {
            return Some(Linked::Waiting(p.id.clone(), g.id.clone()));
        }
        let mut groups = pr.steps.iter().filter_map(|s| pr.group_of(s));
        let started = groups.any(|g| g.debate.as_deref() == Some(id));
        started.then(|| Linked::Started(p.id.clone()))
    })
}

/// What the debate on `group` concluded, and whether it found a security risk. None: that group
/// is no longer debated, or its debate has no synthesis, or was given up.
fn decided(ws: &Workspace, page_id: &str, group: &str) -> Option<(String, bool)> {
    let pr = ws.page(page_id)?.project.as_ref()?;
    let id = pr.debated().find(|g| g.id == group)?.debate.as_ref()?;
    let d = ws.debates.iter().find(|d| d.id == *id)?;
    if !matches!(d.status, Status::ToDecide | Status::Accepted) {
        return None;
    }
    let s = d.synthesis.as_ref()?;
    Some((s.outcome(), s.security_risk()))
}

/// The sub-tasks of the debated `group` once its debate concluded `outcome`: those of the AI's
/// `answer`, kept with the group, else those it already had. A `security` risk keeps the
/// Security team. None: no longer debated.
fn settle_debated(
    pr: &mut Project,
    group: &str,
    (outcome, security): (String, bool),
    answer: Option<&Result<Split, String>>,
    teams: &[Team],
) -> Option<Proposal> {
    let g = pr.debated().find(|g| g.id == group)?;
    let received = g.plan.as_ref().is_some_and(|p| p.received);
    let mut p = Proposal::of_group(g)?;
    p.decided = outcome;
    let split = answer.and_then(|a| a.as_ref().ok());
    match split.cloned() {
        Some(Split::Feature {
            subtasks, skipped, ..
        }) => {
            p.subtasks = subtasks;
            p.skipped = skipped;
        }
        Some(Split::Simple { team, skills }) => {
            let title = p.title.clone();
            p.skipped.clear();
            p.subtasks = vec![Subtask {
                title,
                team,
                after: vec![],
                skills,
            }];
        }
        // Several requests aren't asked for here (`About::several`).
        Some(Split::Several(_)) | None => {}
    }
    let veto = teams.iter().find(|t| t.id == crate::teams::VETO);
    if let Some(team) = veto.filter(|_| security)
        && !p.subtasks.iter().any(|s| s.team.as_ref() == Some(&team.id))
    {
        p.put_back(team, teams);
    }
    // Without an answer, the AI can still be asked again later.
    if split.is_some() {
        let plan = GroupPlan {
            text: p.text.clone(),
            subtasks: p.subtasks.clone(),
            skipped: p.skipped.clone(),
            decided: p.decided.clone(),
            images: p.images.clone(),
            received,
        };
        pr.set_group_plan(group, Some(plan));
    }
    Some(p)
}

/// The inbox message about proposal `p`: its title and its text. `failed`: why the AI didn't
/// split the request again.
fn ready_msg(p: &Proposal, failed: Option<&str>) -> (String, String) {
    let (title, n) = (&p.title, p.subtasks.len());
    let head = crate::trf!(
        "« {title} » : sous-tâches à valider",
        "« {title} »: sub-tasks to accept"
    );
    let count = if n > 1 {
        crate::trf!("{n} sous-tâches", "{n} sub-tasks")
    } else {
        crate::tr!("une seule tâche", "a single task").into()
    };
    let text = match failed {
        None => crate::trf!(
            "D'après le débat, {count} à valider dans les tâches du projet.",
            "From the debate, {count} to accept in the project's tasks."
        ),
        Some(why) => crate::trf!(
            "L'IA n'a pas refait le découpage après le débat ({why}). Celui d'avant est à valider dans les tâches \
             du projet : {count}.",
            "The AI didn't split the request again after the debate ({why}). The split from before is to accept in \
             the project's tasks: {count}."
        ),
    };
    (head, text)
}

impl NotesApp {
    /// The sub-tasks of the debated `group`, from what its debate concluded: asked of the AI,
    /// unless it has already proposed them, or the person does everything in this project.
    pub(super) fn prepare_debated(&mut self, ctx: &egui::Context, page_id: &str, group: &str) {
        let Some((outcome, _)) = decided(&self.ws, page_id, group) else {
            return;
        };
        let Some(pr) = self.ws.page(page_id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        if pr.read_only || self.ai.preparing(page_id).iter().any(|g| g == group) {
            return;
        }
        let plan = pr.debated().find(|g| g.id == group);
        let Some(plan) = plan.and_then(|g| g.plan.as_ref()) else {
            return;
        };
        if plan.decided == outcome || pr.new_tasks == NewTasks::Manual {
            return self.debated_sorted(ctx, page_id, group, None);
        }
        let wish = Wish { text: plan.text.clone(), images: plan.images.clone() };
        let of = Target::Group(group.to_string());
        let prefer = self.working_on(page_id);
        self.ask_split(ctx, page_id.to_string(), wish, of, outcome, prefer);
    }

    /// The sub-tasks proposed for the debated `group` no longer hold: it is debated again.
    pub(super) fn forget_debated(&mut self, page_id: &str, group: &str) {
        if let Some(list) = self.ai.splits.get_mut(page_id) {
            list.retain(|p| p.group.as_deref() != Some(group));
        }
    }

    /// The sub-tasks of the debated `group` are proposed, and told in the inbox unless the
    /// project's tasks are on screen. `answer`: the AI's (None: it wasn't asked).
    pub(super) fn debated_sorted(
        &mut self,
        ctx: &egui::Context,
        page_id: &str,
        group: &str,
        answer: Option<Result<Split, String>>,
    ) {
        // Given up, or debated again, while the AI was answering: nothing to propose.
        let Some(now) = decided(&self.ws, page_id, group) else {
            return;
        };
        let teams = self.ws.teams.clone();
        let Some(page) = self.ws.page_mut(page_id) else {
            return;
        };
        let Some(pr) = page.project.as_mut() else {
            return;
        };
        let Some(p) = settle_debated(pr, group, now, answer.as_ref(), &teams) else {
            return;
        };
        if matches!(answer, Some(Ok(_))) {
            page.touch();
        }
        let failed = answer.and_then(Result::err);
        if !super::projects::tasks_shown(ctx, page_id) {
            let (title, text) = ready_msg(&p, failed.as_deref());
            // Already told, and not read yet: once is enough.
            let known = |m: &crate::model::InboxMsg| {
                !m.read && m.kind == TASK_KIND && m.project == page_id && m.title == title
            };
            if !self.ws.inbox.iter().any(known) {
                self.ws.notify(TASK_KIND, page_id, &title, &text, None);
            }
        } else if let Some(why) = failed {
            self.ack(crate::trf!(
                "L'IA n'a pas refait le découpage : {why}",
                "The AI didn't split the request again: {why}"
            ));
        }
        self.forget_debated(page_id, group);
        self.ai.splits.entry(page_id.to_string()).or_default().push(p);
        self.dirty_since.get_or_insert_with(Instant::now);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debate::{Debate, Synthesis};
    use crate::sync::split::Skipped;

    fn subtask(title: &str, team: &str, after: &[usize]) -> Subtask {
        Subtask {
            title: title.into(),
            team: Some(team.into()),
            after: after.to_vec(),
            skills: None,
        }
    }

    /// « Export », debated in a project « Site »: Développement was proposed alone with Design.
    /// Its debate has its synthesis, with `risk`. Returns the page, the group and the debate.
    fn space(risk: &str) -> (Workspace, String, String, String) {
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let mut d = Debate::new("Un export PDF", &site);
        while let Some((_, side)) = d.turn() {
            d.argue(side, "Oui", "codex").unwrap();
        }
        d.conclude(Synthesis {
            risks: vec![risk.into()],
            recommendation: "Sans les images.".into(),
            ..Default::default()
        })
        .unwrap();
        let debate = d.id.clone();
        ws.debates.push(d);
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let group = pr.add_group("Export", Some(&debate));
        let plan = GroupPlan {
            text: "Un export PDF".into(),
            subtasks: vec![
                subtask("Export : dessiner le bouton", "design", &[]),
                subtask("Export : écrire le PDF", "dev", &[0]),
            ],
            ..Default::default()
        };
        pr.set_group_plan(&group, Some(plan));
        (ws, site, group, debate)
    }

    fn project<'a>(ws: &'a mut Workspace, page: &str) -> &'a mut Project {
        ws.page_mut(page).unwrap().project.as_mut().unwrap()
    }

    fn teams_of(p: &Proposal) -> Vec<&str> {
        let teams = p.subtasks.iter().filter_map(|s| s.team.as_deref());
        teams.collect()
    }

    fn feature() -> Result<Split, String> {
        Ok(Split::Feature {
            title: "Autre nom".into(),
            subtasks: vec![
                subtask("Export : écrire le PDF sans image", "dev", &[]),
                subtask("Export : essayer un document vide", "tests", &[0]),
            ],
            skipped: vec![Skipped {
                team: "security".into(),
                reason: "rien de sensible".into(),
            }],
        })
    }

    #[test]
    fn an_accepted_debate_gives_new_sub_tasks_that_follow_it() {
        let teams = crate::teams::defaults();
        let (mut ws, site, group, _) = space("C'est lent");
        let now = decided(&ws, &site, &group).unwrap();
        assert_eq!(
            now,
            (
                "Sans les images.\n\nRisques à couvrir :\n- C'est lent".to_string(),
                false
            )
        );
        let pr = project(&mut ws, &site);
        let p = settle_debated(pr, &group, now.clone(), Some(&feature()), &teams).unwrap();
        // The task keeps its name; nothing is added before the person accepts.
        assert_eq!(p.title, "Export");
        assert_eq!(teams_of(&p), ["dev", "tests"]);
        assert!(pr.steps.is_empty());
        // Kept with the task: found again once the app is closed.
        let kept = Proposal::of_group(pr.debated().next().unwrap()).unwrap();
        assert_eq!(kept, p);
        p.add_to_group(pr, &teams).unwrap();
        assert_eq!(pr.subtasks(&group).len(), 2);
        assert_eq!(
            pr.steps[0].description,
            "Un export PDF\n\nDécidé après débat : Sans les images.\n\nRisques à couvrir :\n- C'est lent"
        );
        assert!(settle_debated(pr, &group, now, None, &teams).is_none());
    }

    #[test]
    fn a_security_risk_keeps_the_security_team() {
        let teams = crate::teams::defaults();
        let answers = [
            (Some(feature()), vec!["dev", "tests", "security"]),
            // One team is enough, says the AI; or it says nothing.
            (
                Some(Ok(Split::Simple {
                    team: Some("dev".into()),
                    skills: None,
                })),
                vec!["dev", "security"],
            ),
            (None, vec!["design", "dev", "security"]),
        ];
        for (answer, expected) in answers {
            let (mut ws, site, group, _) = space("Une faille dans l'envoi");
            let now = decided(&ws, &site, &group).unwrap();
            assert!(now.1);
            let pr = project(&mut ws, &site);
            let p = settle_debated(pr, &group, now, answer.as_ref(), &teams).unwrap();
            assert_eq!(teams_of(&p), expected);
            // It comes last, after the others.
            let last = p.subtasks.len() - 1;
            assert_eq!(p.subtasks[last].after, [last - 1]);
        }
        // A space without that team has none to keep.
        let (mut ws, site, group, _) = space("Une faille dans l'envoi");
        let now = decided(&ws, &site, &group).unwrap();
        let p = settle_debated(project(&mut ws, &site), &group, now, None, &teams[..2]).unwrap();
        assert_eq!(teams_of(&p), ["design", "dev"]);
    }

    #[test]
    fn without_the_ai_the_first_proposal_is_left_and_it_can_be_asked_again() {
        let teams = crate::teams::defaults();
        let (mut ws, site, group, _) = space("C'est lent");
        let now = decided(&ws, &site, &group).unwrap();
        let pr = project(&mut ws, &site);
        let failed = Err("aucune IA".to_string());
        let p = settle_debated(pr, &group, now, Some(&failed), &teams).unwrap();
        assert_eq!(teams_of(&p), ["design", "dev"]);
        assert!(p.details().contains("Sans les images."));
        let kept = pr.debated().next().unwrap().plan.as_ref().unwrap();
        assert!(kept.decided.is_empty());
        let (title, text) = ready_msg(&p, Some("aucune IA"));
        assert_eq!(title, "« Export » : sous-tâches à valider");
        assert!(text.contains("(aucune IA)") && text.ends_with("2 sous-tâches."));
        let text = ready_msg(&p, None).1;
        assert!(text.starts_with("D'après le débat, 2 sous-tâches à valider"), "{text}");
    }

    #[test]
    fn a_task_is_prepared_only_while_its_debate_holds() {
        let (mut ws, site, group, debate) = space("C'est lent");
        let waiting = Linked::Waiting(site.clone(), group.clone());
        assert_eq!(task_of(&ws, &debate), Some(waiting));
        assert_eq!(task_of(&ws, "autre"), None);
        // Given up.
        ws.debates[0].decide(false).unwrap();
        assert_eq!(decided(&ws, &site, &group), None);
        // Still going on.
        ws.debates[0] = Debate {
            id: debate.clone(),
            ..Debate::new("Un export PDF", &site)
        };
        assert_eq!(decided(&ws, &site, &group), None);
        // Its sub-tasks are there: no second task for it.
        let pr = project(&mut ws, &site);
        let id = pr.add_step("Export : écrire", "moi");
        pr.set_step_group(&id, Some(&group), &[]);
        assert_eq!(task_of(&ws, &debate), Some(Linked::Started(site.clone())));
        // Closed, or in the bin: no longer a task to prepare.
        let pr = project(&mut ws, &site);
        pr.remove_step(&id);
        pr.set_group_closed(&group, true);
        assert_eq!(task_of(&ws, &debate), None);
    }
}
