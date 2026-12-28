//! The skills of a project as the details of a task need them (`skills::shelf`), read off the UI
//! thread while such details are open.

use super::*;
use crate::app::ai_fill::{Slot, spawn};
use crate::model::Team;
use crate::skills::link::{self, Root};
use crate::skills::picker::Picker;
use crate::skills::shelf::Shelf;
use std::sync::Arc;

/// What a reading depends on, besides the files themselves.
#[derive(Clone, PartialEq)]
struct Of {
    project: String,
    folder: String,
    picker: Picker,
    teams: Vec<Team>,
}

/// The last reading, and the one running.
#[derive(Default)]
pub(super) struct Reading {
    kept: Option<(Of, Instant, Arc<Shelf>)>,
    running: Option<(Of, Slot<Shelf>)>,
}

impl Reading {
    /// The last reading for `of.project`, if any. `read` starts another one when it is too old,
    /// or made for other settings; a single one runs at a time.
    fn get(&mut self, of: Of, read: impl FnOnce(&Of) -> Slot<Shelf>) -> Option<Arc<Shelf>> {
        if let Some((_, slot)) = &self.running {
            let got = slot.lock_or_recover().take();
            if let Some(shelf) = got
                && let Some((of, _)) = self.running.take()
            {
                self.kept = Some((of, Instant::now(), Arc::new(shelf)));
            }
        }
        let every = Duration::from_secs(SKILLS_REFRESH_SECS);
        let fresh = |(o, at, _): &(Of, Instant, Arc<Shelf>)| *o == of && at.elapsed() < every;
        if self.running.is_none() && !self.kept.as_ref().is_some_and(fresh) {
            self.running = Some((of.clone(), read(&of)));
        }
        let kept = self.kept.as_ref().filter(|(o, _, _)| o.project == of.project);
        kept.map(|(_, _, shelf)| shelf.clone())
    }
}

impl NotesApp {
    /// Where the skills of Orchestra stand in the project `id`; None: not read yet. Asked on
    /// each frame while a task's details are open.
    pub(in crate::app) fn task_shelf(&mut self, ctx: &egui::Context, id: &str) -> Option<Arc<Shelf>> {
        let pr = self.ws.page(id)?.project.as_ref()?;
        let of = Of {
            project: id.to_string(),
            folder: pr.folder.trim().to_string(),
            picker: pr.skills_picked_by(),
            teams: self.ws.teams.clone(),
        };
        let shelf = self.skill_add.shelf.get(of, |of| {
            let open = crate::skills::autonomous::open_roots(pr);
            let mut roots: Vec<Root> = link::user_roots();
            if !of.folder.is_empty() {
                roots.extend(link::project_roots(&crate::data_folder::expand(&of.folder)));
            }
            let (picker, teams) = (of.picker, of.teams.clone());
            spawn(ctx, move || {
                let store = crate::skills::github::store_dir();
                Shelf::read(&store, &roots, &open, picker, &teams)
            })
        });
        ctx.request_repaint_after(Duration::from_secs(SKILLS_REFRESH_SECS));
        shelf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(project: &str, picker: Picker) -> Of {
        Of { project: project.into(), folder: String::new(), picker, teams: vec![] }
    }

    fn done() -> Slot<Shelf> {
        Arc::new(std::sync::Mutex::new(Some(Shelf::default())))
    }

    /// Read once, then again only when the settings change; another project's is never shown.
    #[test]
    fn a_reading_is_kept_for_its_project() {
        let mut r = Reading::default();
        assert!(r.get(of("a", Picker::Auto), |_| Slot::default()).is_none());
        // Still running: no second one.
        assert!(r.get(of("a", Picker::Auto), |_| panic!("read twice")).is_none());
        r.running = Some((of("a", Picker::Auto), done()));
        assert!(r.get(of("a", Picker::Auto), |_| panic!("still fresh")).is_some());
        // The settings changed: read again, the last one shown meanwhile.
        assert!(r.get(of("a", Picker::Manual), |_| done()).is_some());
        assert!(r.running.is_some());
        assert!(r.get(of("b", Picker::Auto), |_| Slot::default()).is_none());
    }
}
