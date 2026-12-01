//! A step another member gives the person: they find it in their inbox. As for mentions
//! (mentions.rs), each computer looks at what it receives, and only a step that wasn't the
//! person's in their copy before is told. A step they give themselves here says nothing.

use std::collections::{BTreeSet, HashSet};

use crate::model::{InboxMsg, Page, Workspace, now_ms};
use crate::project::{Step, StepStatus};

/// The kind of an inbox message about a step given to the person.
pub const KIND: &str = "assignation";

/// The steps of the project on `page` that member `me` is responsible for. None when `me`
/// is unknown: an empty id would match every step nobody is responsible for.
fn steps_of<'a>(page: &'a Page, me: &'a str) -> impl Iterator<Item = &'a Step> {
    page.project
        .iter()
        .flat_map(|p| &p.steps)
        .filter(move |s| !me.is_empty() && s.assignee == me)
}

/// The ids of those steps, finished ones included: one reopened isn't given again.
pub fn in_page(page: &Page, me: &str) -> BTreeSet<String> {
    steps_of(page, me).map(|s| s.id.clone()).collect()
}

impl Workspace {
    /// After page `id` was received: tell the open steps that are now member `me`'s and
    /// weren't in `before` (`in_page` of our copy before; empty for a page new here).
    /// `removed`: the inbox messages the person deleted. Returns how many were told.
    pub fn notify_assigned_steps(
        &mut self,
        id: &str,
        before: &BTreeSet<String>,
        me: &str,
        removed: &HashSet<String>,
    ) -> usize {
        let Some(page) = self.page(id).filter(|p| !p.trashed) else {
            return 0;
        };
        let project = page.display_title();
        let found: Vec<InboxMsg> = steps_of(page, me)
            .filter(|s| s.status != StepStatus::Done && !before.contains(&s.id))
            .map(|s| InboxMsg {
                // Its date too: a step taken back then given again is told again.
                id: format!("{KIND}-{}-{}", s.id, s.updated),
                at: now_ms(),
                kind: KIND.into(),
                project: id.to_string(),
                title: crate::trf!(
                    "Une étape vous est assignée dans « {project} »",
                    "A step is assigned to you in « {project} »"
                ),
                text: s.title.clone(),
                ..Default::default()
            })
            .collect();
        let mut told = 0;
        for msg in found {
            if !removed.contains(&msg.id) && self.inbox.iter().all(|m| m.id != msg.id) {
                self.push_inbox(msg);
                told += 1;
            }
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project « Site » with the steps « Écrire », « Tester » and « Publier ».
    fn workspace() -> (Workspace, String, Vec<String>) {
        let mut ws = Workspace::default();
        let id = ws.create_project("Site", "");
        let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
        let steps = ["Écrire", "Tester", "Publier"]
            .map(|title| pr.add_step(title, "moi"))
            .into();
        (ws, id, steps)
    }

    fn step<'a>(ws: &'a mut Workspace, page: &str, id: &str) -> &'a mut Step {
        let pr = ws.page_mut(page).unwrap().project.as_mut().unwrap();
        pr.steps.iter_mut().find(|s| s.id == id).unwrap()
    }

    #[test]
    fn only_open_steps_newly_mine_are_told_once() {
        let (mut ws, page, ids) = workspace();
        step(&mut ws, &page, &ids[0]).assignee = "moi-id".into();
        let before = in_page(ws.page(&page).unwrap(), "moi-id");
        assert_eq!(before.len(), 1);

        // Received: « Tester » is now mine, « Publier » too but finished.
        step(&mut ws, &page, &ids[1]).assignee = "moi-id".into();
        let done = step(&mut ws, &page, &ids[2]);
        done.assignee = "moi-id".into();
        done.status = StepStatus::Done;
        let removed = HashSet::new();
        assert_eq!(ws.notify_assigned_steps(&page, &before, "moi-id", &removed), 1);
        let got = &ws.inbox[0];
        assert_eq!((got.kind.as_str(), got.text.as_str()), (KIND, "Tester"));
        assert_eq!((got.project.as_str(), &got.page), (page.as_str(), &None));
        assert!(got.title.contains("Site"), "{}", got.title);
        assert_eq!(ws.unread(), 1);

        // Neither while it is in the inbox, nor once deleted from it.
        assert_eq!(ws.notify_assigned_steps(&page, &before, "moi-id", &removed), 0);
        let removed: HashSet<String> = ws.inbox.drain(..).map(|m| m.id).collect();
        assert_eq!(ws.notify_assigned_steps(&page, &before, "moi-id", &removed), 0);

        // Already mine before: a later edit of it says nothing.
        let before = in_page(ws.page(&page).unwrap(), "moi-id");
        step(&mut ws, &page, &ids[1]).updated += 1;
        step(&mut ws, &page, &ids[2]).status = StepStatus::Todo;
        assert_eq!(ws.notify_assigned_steps(&page, &before, "moi-id", &removed), 0);

        // Taken back then given again: told again.
        step(&mut ws, &page, &ids[1]).assignee.clear();
        let before = in_page(ws.page(&page).unwrap(), "moi-id");
        let again = step(&mut ws, &page, &ids[1]);
        again.assignee = "moi-id".into();
        again.updated += 1;
        assert_eq!(ws.notify_assigned_steps(&page, &before, "moi-id", &removed), 1);
    }

    #[test]
    fn nothing_for_others_for_nobody_or_in_the_trash() {
        let (mut ws, page, ids) = workspace();
        step(&mut ws, &page, &ids[0]).assignee = "ana".into();
        let none = BTreeSet::new();
        let removed = HashSet::new();
        assert_eq!(ws.notify_assigned_steps(&page, &none, "moi-id", &removed), 0);
        assert_eq!(ws.notify_assigned_steps(&page, &none, "", &removed), 0);
        assert!(in_page(ws.page(&page).unwrap(), "").is_empty());
        ws.page_mut(&page).unwrap().trashed = true;
        assert_eq!(ws.notify_assigned_steps(&page, &none, "ana", &removed), 0);
        assert!(ws.inbox.is_empty());
    }
}
