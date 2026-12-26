//! The trash: pages (projects included, they are pages), database rows, project steps and
//! skills deleted, kept `KEEP_DAYS` days and then deleted for good.
//!
//! A page stays in `Workspace::pages`, marked `trashed` with when and by whom
//! (`Page::trashed_at`, `Page::trashed_by`). A row or a step leaves its database or its
//! project at once (a step is remembered there as deleted, so that a shared copy doesn't
//! bring it back) and waits here, in `Workspace::trash`, with where it came from. The trash
//! of rows and steps stays on this computer. So does that of skills, whose files wait in a
//! folder of their own (`skills::bin`).
//!
//! An AI (MCP) can put a page or a row in the trash, never empty it nor delete for good.

use crate::model::{Page, Row, Workspace, now_ms};
use crate::project::Step;
use crate::skills::bin;
use serde::{Deserialize, Serialize};

/// How long something stays in the trash before it is deleted for good.
pub const KEEP_DAYS: u64 = 30;
pub const DAY_MS: u64 = 24 * 3600 * 1000;
/// Below this many days left, the screen says it in orange.
pub const SOON_DAYS: u64 = 5;

/// A row, a step or a skill waiting in the trash.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrashedItem {
    /// Its own id in the trash.
    pub id: String,
    /// When it was deleted, and by whom (a person's name, or an AI's).
    pub at: u64,
    #[serde(default)]
    pub by: String,
    /// Its name when it was deleted (a row's title, a step's title).
    #[serde(default)]
    pub name: String,
    pub what: Trashed,
}

/// What waits in the trash, and where it goes back.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trashed {
    /// A row of the database of `page` (of its block `block`, for a database in a page),
    /// at `index` among its rows.
    Row {
        page: String,
        #[serde(default)]
        block: Option<String>,
        #[serde(default)]
        index: usize,
        row: Row,
    },
    /// A step of the project of page `project`, at `index` among its steps.
    Step {
        project: String,
        #[serde(default)]
        index: usize,
        step: Step,
        /// The sub-tasks that waited for it (`Step::after`), to wait for it again.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        waited_by: Vec<String>,
    },
    /// A skill: its files wait in `skills::bin::dir()`, under the item's id.
    Skill {
        /// Orchestra's own, with where it was switched on; else one of an AI's folder.
        #[serde(default)]
        ours: bool,
        #[serde(default)]
        places: Vec<bin::Place>,
    },
}

/// Steps put in the trash together (`Workspace::trash_steps`), to be put back as they were.
/// Never saved: it only serves the « Annuler » shown right after.
#[derive(Clone, Debug, Default)]
pub struct TrashedSteps {
    /// Their items in the trash, in the order they went.
    items: Vec<String>,
    /// Their ids in the project.
    pub steps: Vec<String>,
    waits: Vec<Waited>,
}

/// What a step waited for (`Step::after`) before others went to the trash, and once they had
/// (None: it went too).
#[derive(Clone, Debug)]
struct Waited {
    step: String,
    was: Vec<String>,
    left: Option<Vec<String>>,
}

/// The kinds the trash screen filters by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Page,
    Row,
    Step,
    Project,
    Skill,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Page,
        Kind::Row,
        Kind::Step,
        Kind::Project,
        Kind::Skill,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Page => crate::tr!("Page", "Page"),
            Kind::Row => crate::tr!("Ligne de base", "Database row"),
            Kind::Step => crate::tr!("Étape", "Step"),
            Kind::Project => crate::tr!("Projet", "Project"),
            Kind::Skill => "Skill",
        }
    }

    /// The filter's name, plural.
    pub fn plural(self) -> &'static str {
        match self {
            Kind::Page => crate::tr!("Pages", "Pages"),
            Kind::Row => crate::tr!("Lignes de base", "Database rows"),
            Kind::Step => crate::tr!("Étapes", "Steps"),
            Kind::Project => crate::tr!("Projets", "Projects"),
            Kind::Skill => "Skills",
        }
    }
}

/// Which thing of the trash: a page (by its id), or a row, a step or a skill (by its trash
/// id).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ref {
    Page(String),
    Item(String),
}

/// One line of the trash screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub what: Ref,
    pub kind: Kind,
    pub name: String,
    /// Where it was: the parent page, the database, the project (empty: the top level), or the
    /// folder an AI read a skill from.
    pub place: String,
    pub by: String,
    pub at: u64,
}

/// Whole days left before `at` is deleted for good, rounded up: 30 just after, 1 on the
/// last day, 0 once due.
pub fn days_left(at: u64, now: u64) -> u64 {
    let end = at + KEEP_DAYS * DAY_MS;
    end.saturating_sub(now).div_ceil(DAY_MS)
}

/// A page's kind in the trash.
fn page_kind(p: &Page) -> Kind {
    if p.project.is_some() {
        Kind::Project
    } else {
        Kind::Page
    }
}

impl Workspace {
    /// Put page `id` and its sub-pages in the trash, saying who did it.
    pub fn trash_page_by(&mut self, id: &str, by: &str) {
        self.set_trashed(id, true);
        if let Some(p) = self.page_mut(id) {
            p.trashed_by = by.to_string();
        }
    }

    /// The pages of the trash that aren't under another page of the trash.
    fn trashed_roots(&self) -> impl Iterator<Item = &Page> {
        self.pages.iter().filter(|p| {
            p.trashed
                && p.parent
                    .as_deref()
                    .and_then(|pp| self.page(pp))
                    .is_none_or(|pp| !pp.trashed)
        })
    }

    /// Everything in the trash, the last deleted first.
    pub fn trash_entries(&self) -> Vec<Entry> {
        let title = |id: &str| self.page(id).map(|p| p.display_title()).unwrap_or_default();
        let mut out: Vec<Entry> = self
            .trashed_roots()
            .map(|p| Entry {
                what: Ref::Page(p.id.clone()),
                kind: page_kind(p),
                name: p.display_title(),
                place: p.parent.as_deref().map(title).unwrap_or_default(),
                by: p.trashed_by.clone(),
                // Put in the trash by an older version: its last edit.
                at: if p.trashed_at > 0 {
                    p.trashed_at
                } else {
                    p.updated
                },
            })
            .collect();
        out.extend(self.trash.iter().map(|it| {
            let (kind, place) = match &it.what {
                Trashed::Row { page, .. } => (Kind::Row, title(page)),
                Trashed::Step { project, .. } => (Kind::Step, title(project)),
                Trashed::Skill { ours: true, .. } => (Kind::Skill, "Orchestra".into()),
                Trashed::Skill { places, .. } => {
                    // Its folder rather than a link to it.
                    let real = places.iter().find(|p| p.link.is_none());
                    let path = real.or(places.first()).map(|p| std::path::Path::new(&p.path));
                    let folder = path.and_then(|p| p.parent());
                    let folder = folder.map(|f| f.display().to_string());
                    (Kind::Skill, folder.unwrap_or_default())
                }
            };
            Entry {
                what: Ref::Item(it.id.clone()),
                kind,
                name: it.name.clone(),
                place,
                by: it.by.clone(),
                at: it.at,
            }
        }));
        out.sort_by_key(|e| std::cmp::Reverse(e.at));
        out
    }

    /// Put row `row` of the database of `page` (of its block `block`) in the trash.
    pub fn trash_row(&mut self, page: &str, block: Option<&str>, row: &str, by: &str) -> bool {
        let Some(p) = self.page_mut(page) else {
            return false;
        };
        let db = match block {
            Some(b) => p
                .blocks
                .iter_mut()
                .find(|x| x.id == b)
                .and_then(|x| x.database.as_mut()),
            None => p.database.as_mut(),
        };
        let Some(db) = db else { return false };
        let Some(index) = db.rows.iter().position(|r| r.id == row) else {
            return false;
        };
        let name = db.row_title(&db.rows[index]);
        let row = db.rows.remove(index);
        p.updated = now_ms();
        self.trash.push(TrashedItem {
            id: crate::model::new_id(),
            at: now_ms(),
            by: by.to_string(),
            name,
            what: Trashed::Row {
                page: page.to_string(),
                block: block.map(str::to_string),
                index,
                row,
            },
        });
        true
    }

    /// Put step `step` of the project of page `project` in the trash.
    pub fn trash_step(&mut self, project: &str, step: &str, by: &str) -> bool {
        let Some(pr) = self.page_mut(project).and_then(|p| p.project.as_mut()) else {
            return false;
        };
        let Some(index) = pr.steps.iter().position(|s| s.id == step) else {
            return false;
        };
        let kept = pr.steps[index].clone();
        let waited_by = pr
            .steps
            .iter()
            .filter(|s| s.after.contains(&kept.id))
            .map(|s| s.id.clone())
            .collect();
        if !pr.remove_step(step) {
            return false;
        }
        self.trash.push(TrashedItem {
            id: crate::model::new_id(),
            at: now_ms(),
            by: by.to_string(),
            name: kept.title.clone(),
            what: Trashed::Step {
                project: project.to_string(),
                index,
                step: kept,
                waited_by,
            },
        });
        true
    }

    /// Put the steps `ids` of project `project` in the trash together, for `put_back_steps`.
    pub fn trash_steps(&mut self, project: &str, ids: &[String], by: &str) -> TrashedSteps {
        let waits = |ws: &Workspace| -> Vec<(String, Vec<String>)> {
            let pr = ws.page(project).and_then(|p| p.project.as_ref());
            let steps = pr.into_iter().flat_map(|pr| &pr.steps);
            steps.map(|s| (s.id.clone(), s.after.clone())).collect()
        };
        let before = waits(self);
        let mut out = TrashedSteps::default();
        for id in ids {
            if self.trash_step(project, id, by) {
                out.items.extend(self.trash.last().map(|it| it.id.clone()));
                out.steps.push(id.clone());
            }
        }
        let after = waits(self);
        for (step, was) in before {
            let left = after.iter().find(|(id, _)| *id == step).map(|(_, a)| a.clone());
            if left.as_ref() != Some(&was) {
                out.waits.push(Waited { step, was, left });
            }
        }
        out
    }

    /// Undo `trash_steps`: the steps still in the trash come back where they were, and the
    /// sub-tasks wait for each other as before, but for those changed since. How many came back.
    pub fn put_back_steps(&mut self, project: &str, gone: &TrashedSteps) -> usize {
        // The id each had, and the one it has now (a shared project gives a new one).
        let mut back: Vec<(String, String)> = Vec::new();
        // The last one gone comes back first: each index is then the one it had.
        for item in gone.items.iter().rev() {
            let Some(at) = self.trash.iter().position(|it| it.id == *item) else {
                continue;
            };
            let Trashed::Step { index, step, .. } = self.trash[at].what.clone() else {
                continue;
            };
            let Some(pr) = self.page_mut(project).and_then(|p| p.project.as_mut()) else {
                return 0;
            };
            let old = step.id.clone();
            back.push((old, pr.put_back_step(step, index)));
            self.trash.remove(at);
            self.trash_gone.insert(item.clone());
        }
        let Some(pr) = self.page_mut(project).and_then(|p| p.project.as_mut()) else {
            return 0;
        };
        let now_named = |id: &String| {
            let new = back.iter().find(|(old, _)| old == id);
            new.map_or(id, |(_, new)| new).clone()
        };
        let there: Vec<String> = pr.steps.iter().map(|s| s.id.clone()).collect();
        for w in &gone.waits {
            let id = now_named(&w.step);
            let Some(s) = pr.steps.iter_mut().find(|s| s.id == id) else {
                continue;
            };
            if w.left.as_ref().is_none_or(|left| *left == s.after) {
                s.after = w.was.iter().map(now_named).filter(|id| there.contains(id)).collect();
                s.updated = now_ms();
            }
        }
        back.len()
    }

    /// Put the skill `name` in the trash, all its `items` with it: Orchestra's own (`ours`) or
    /// an AI's. Gives where it waits; when one of them can't be taken, nothing changed.
    pub fn trash_skill(
        &mut self,
        name: &str,
        ours: bool,
        items: &[bin::Item],
        by: &str,
    ) -> Result<Ref, String> {
        let id = crate::model::new_id();
        let places = bin::take(&bin::dir(), &id, items)?;
        self.trash.push(TrashedItem {
            id: id.clone(),
            at: now_ms(),
            by: by.to_string(),
            name: name.to_string(),
            what: Trashed::Skill { ours, places },
        });
        Ok(Ref::Item(id))
    }

    /// Bring `what` back where it was. A row or a step whose database or project is gone, or a
    /// skill whose place is taken, stays in the trash, with the reason.
    pub fn restore(&mut self, what: &Ref) -> Result<(), String> {
        let id = match what {
            Ref::Page(id) => {
                if !self.page(id).is_some_and(|p| p.trashed) {
                    return Err(crate::tr!(
                        "Cette page n'est plus dans la corbeille.",
                        "This page is no longer in the trash."
                    )
                    .into());
                }
                self.set_trashed(id, false);
                return Ok(());
            }
            Ref::Item(id) => id,
        };
        let Some(at) = self.trash.iter().position(|it| &it.id == id) else {
            return Err(crate::tr!("Plus dans la corbeille.", "No longer in the trash.").into());
        };
        match self.trash[at].what.clone() {
            Trashed::Row {
                page,
                block,
                index,
                row,
            } => {
                let p = self.page_mut(&page);
                let db = p.and_then(|p| {
                    p.updated = now_ms();
                    match &block {
                        Some(b) => p
                            .blocks
                            .iter_mut()
                            .find(|x| &x.id == b)
                            .and_then(|x| x.database.as_mut()),
                        None => p.database.as_mut(),
                    }
                });
                let Some(db) = db else {
                    return Err(crate::tr!(
                        "Sa base n'existe plus : la ligne ne peut pas revenir.",
                        "Its database is gone: the row can't come back."
                    )
                    .into());
                };
                if !db.rows.iter().any(|r| r.id == row.id) {
                    db.rows.insert(index.min(db.rows.len()), row);
                }
            }
            Trashed::Step {
                project,
                index,
                step,
                waited_by,
            } => {
                let Some(pr) = self.page_mut(&project).and_then(|p| p.project.as_mut()) else {
                    return Err(crate::tr!(
                        "Son projet n'existe plus : l'étape ne peut pas revenir.",
                        "Its project is gone: the step can't come back."
                    )
                    .into());
                };
                let back = pr.put_back_step(step, index);
                for s in pr.steps.iter_mut().filter(|s| waited_by.contains(&s.id)) {
                    if !s.after.contains(&back) {
                        s.after.push(back.clone());
                        s.updated = now_ms();
                    }
                }
            }
            Trashed::Skill { places, .. } => bin::put_back(&bin::dir(), id, &places)?,
        }
        self.trash.remove(at);
        self.trash_gone.insert(id.clone());
        Ok(())
    }

    /// Take the rows and steps put in the trash in `disk` (by an AI, through MCP) that
    /// aren't here and didn't leave the trash here. Returns how many came in.
    pub fn merge_trash(&mut self, disk: &Workspace) -> usize {
        let new: Vec<TrashedItem> = disk
            .trash
            .iter()
            .filter(|it| !self.trash_gone.contains(&it.id))
            .filter(|it| !self.trash.iter().any(|x| x.id == it.id))
            .cloned()
            .collect();
        let n = new.len();
        self.trash.extend(new);
        n
    }

    /// Delete `what` for good. Gives the pages deleted (sub-pages included), whose
    /// versions are then to forget. A skill whose files can't be deleted stays in the trash.
    pub fn delete_for_good(&mut self, what: &Ref) -> Vec<String> {
        match what {
            Ref::Page(id) => {
                if !self.page(id).is_some_and(|p| p.trashed) {
                    return vec![];
                }
                let mut gone = self.descendants(id);
                gone.push(id.clone());
                self.delete_forever(id);
                gone
            }
            Ref::Item(id) => {
                let skill =
                    |it: &TrashedItem| it.id == *id && matches!(it.what, Trashed::Skill { .. });
                if self.trash.iter().any(skill) && bin::erase(&bin::dir(), id).is_err() {
                    return vec![];
                }
                self.trash.retain(|it| &it.id != id);
                self.trash_gone.insert(id.clone());
                vec![]
            }
        }
    }

    /// Empty the trash. Gives the pages deleted.
    pub fn empty_trash(&mut self) -> Vec<String> {
        let all: Vec<Ref> = self.trash_entries().into_iter().map(|e| e.what).collect();
        all.iter().flat_map(|w| self.delete_for_good(w)).collect()
    }

    /// Delete for good what has been in the trash `KEEP_DAYS` days. A page put there by an
    /// older version, without its time, starts its days now. Gives the pages deleted.
    pub fn purge_trash(&mut self, now: u64) -> Vec<String> {
        for p in self
            .pages
            .iter_mut()
            .filter(|p| p.trashed && p.trashed_at == 0)
        {
            p.trashed_at = now;
        }
        let due: Vec<Ref> = self
            .trash_entries()
            .into_iter()
            .filter(|e| days_left(e.at, now) == 0)
            .map(|e| e.what)
            .collect();
        due.iter().flat_map(|w| self.delete_for_good(w)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Database;
    use crate::project::Project;

    fn space() -> (Workspace, String, String) {
        let mut ws = Workspace::default();
        let mut base = Page::new("Idées", None);
        let mut db = Database::new_default();
        db.add_row("Deuxième");
        base.database = Some(db);
        let base_id = base.id.clone();
        ws.pages.push(base);
        let mut proj = Page::new("Orchestra", None);
        let mut pr = Project::new("/tmp/x");
        pr.add_step("Écrire la corbeille", "moi");
        pr.add_step("La vérifier", "moi");
        proj.project = Some(pr);
        let proj_id = proj.id.clone();
        ws.pages.push(proj);
        (ws, base_id, proj_id)
    }

    fn rows(ws: &Workspace, page: &str) -> Vec<String> {
        let db = ws.page(page).unwrap().database.as_ref().unwrap();
        db.rows.iter().map(|r| db.row_title(r)).collect()
    }

    fn steps(ws: &Workspace, page: &str) -> Vec<String> {
        let pr = ws.page(page).unwrap().project.as_ref().unwrap();
        pr.steps.iter().map(|s| s.title.clone()).collect()
    }

    #[test]
    fn days_left_counts_down_from_thirty() {
        assert_eq!(days_left(0, 0), 30);
        assert_eq!(days_left(0, 1), 30);
        assert_eq!(days_left(0, 25 * DAY_MS + 1), 5);
        assert_eq!(days_left(0, 29 * DAY_MS + 1), 1);
        assert_eq!(days_left(0, 30 * DAY_MS), 0);
        assert_eq!(days_left(0, 40 * DAY_MS), 0);
    }

    #[test]
    fn a_row_goes_to_the_trash_and_back_in_its_place() {
        let (mut ws, base, _) = space();
        let first = ws.page(&base).unwrap().database.as_ref().unwrap().rows[0]
            .id
            .clone();
        assert!(ws.trash_row(&base, None, &first, "Damien"));
        assert_eq!(rows(&ws, &base), ["Deuxième"]);
        let e = &ws.trash_entries()[0];
        assert_eq!(
            (e.kind, e.name.as_str(), e.place.as_str(), e.by.as_str()),
            (Kind::Row, "Première ligne", "Idées", "Damien")
        );
        ws.restore(&e.what.clone()).unwrap();
        assert_eq!(rows(&ws, &base), ["Première ligne", "Deuxième"]);
        assert!(ws.trash.is_empty());
    }

    #[test]
    fn a_step_comes_back_and_is_no_longer_remembered_deleted() {
        let (mut ws, _, proj) = space();
        let id = ws.page(&proj).unwrap().project.as_ref().unwrap().steps[0]
            .id
            .clone();
        assert!(ws.trash_step(&proj, &id, "Damien"));
        assert_eq!(steps(&ws, &proj), ["La vérifier"]);
        let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
        assert!(pr.deleted_steps.contains_key(&id));
        let e = ws.trash_entries()[0].clone();
        assert_eq!((e.kind, e.place.as_str()), (Kind::Step, "Orchestra"));
        ws.restore(&e.what).unwrap();
        assert_eq!(steps(&ws, &proj), ["Écrire la corbeille", "La vérifier"]);
        let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
        assert_eq!(pr.steps[0].id, id);
        assert!(!pr.deleted_steps.contains_key(&id));
    }

    #[test]
    fn a_subtask_that_comes_back_is_waited_for_again() {
        for shared in [false, true] {
            let (mut ws, _, proj) = space();
            let pr = ws.page_mut(&proj).unwrap().project.as_mut().unwrap();
            pr.shared = shared;
            let (first, second) = (pr.steps[0].id.clone(), pr.steps[1].id.clone());
            let g = pr.add_group("La corbeille", None);
            assert!(pr.set_step_group(&first, Some(&g), &[]));
            assert!(pr.set_step_group(&second, Some(&g), std::slice::from_ref(&first)));
            ws.trash_step(&proj, &first, "");
            let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
            assert!(pr.waiting_on(&pr.steps[0]).is_empty());
            let e = ws.trash_entries()[0].clone();
            ws.restore(&e.what).unwrap();
            let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
            let held: Vec<&str> =
                pr.waiting_on(&pr.steps[1]).iter().map(|s| s.title.as_str()).collect();
            assert_eq!(held, ["Écrire la corbeille"]);
        }
    }

    /// A chain of sub-tasks that loses its middle: the order and the waits come back exactly.
    #[test]
    fn steps_gone_together_come_back_as_they_were() {
        for shared in [false, true] {
            let (mut ws, _, proj) = space();
            let pr = ws.page_mut(&proj).unwrap().project.as_mut().unwrap();
            pr.shared = shared;
            pr.steps.clear();
            let ids = ["A", "B", "C", "D", "E"].map(|t| pr.add_step(t, ""));
            let g = pr.add_group("Demande", None);
            for i in 0..4 {
                let after = if i == 0 { &[][..] } else { &ids[i - 1..i] };
                assert!(pr.set_step_group(&ids[i], Some(&g), after));
            }
            // By title: in a shared project, what comes back has a new id.
            let shape = |ws: &Workspace| -> Vec<(String, Vec<String>)> {
                let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
                let title = |id: &String| {
                    let s = pr.steps.iter().find(|s| s.id == *id);
                    s.map_or("?".to_string(), |s| s.title.clone())
                };
                let of = |s: &Step| (s.title.clone(), s.after.iter().map(title).collect());
                pr.steps.iter().map(of).collect()
            };
            let before = shape(&ws);
            let picked = [&ids[2], &ids[1], &ids[4]].map(String::clone);
            let asked = [&picked[..], &["unknown".to_string()]].concat();
            let gone = ws.trash_steps(&proj, &asked, "Damien");
            assert_eq!(gone.steps, picked);
            assert_eq!(steps(&ws, &proj), ["A", "D"]);
            assert_eq!(shape(&ws)[1].1, ["A"], "D waits for what is left");
            assert_eq!(ws.trash.len(), 3);
            assert_eq!(ws.put_back_steps(&proj, &gone), 3);
            assert_eq!(shape(&ws), before, "shared: {shared}");
            assert!(ws.trash.is_empty());
            // Once only.
            assert_eq!(ws.put_back_steps(&proj, &gone), 0);
            assert_eq!(shape(&ws), before);
        }
    }

    #[test]
    fn a_shared_projects_step_comes_back_as_a_new_one() {
        let (mut ws, _, proj) = space();
        ws.page_mut(&proj).unwrap().project.as_mut().unwrap().shared = true;
        let id = ws.page(&proj).unwrap().project.as_ref().unwrap().steps[0]
            .id
            .clone();
        ws.trash_step(&proj, &id, "");
        let e = ws.trash_entries()[0].clone();
        ws.restore(&e.what).unwrap();
        let pr = ws.page(&proj).unwrap().project.as_ref().unwrap();
        assert_eq!(pr.steps[0].title, "Écrire la corbeille");
        assert_ne!(pr.steps[0].id, id);
        assert!(
            pr.deleted_steps.contains_key(&id),
            "the other copies keep it deleted"
        );
    }

    #[test]
    fn a_row_whose_database_is_gone_stays_in_the_trash() {
        let (mut ws, base, _) = space();
        let first = ws.page(&base).unwrap().database.as_ref().unwrap().rows[0]
            .id
            .clone();
        ws.trash_row(&base, None, &first, "");
        ws.trash_page_by(&base, "");
        ws.delete_for_good(&Ref::Page(base.clone()));
        let e = ws.trash_entries()[0].clone();
        assert!(ws.restore(&e.what).is_err());
        assert_eq!(ws.trash.len(), 1);
    }

    #[test]
    fn pages_and_projects_are_listed_with_who_and_when() {
        let (mut ws, base, proj) = space();
        let mut sub = Page::new("Sous-page", Some(base.clone()));
        sub.id = "sub".into();
        ws.pages.push(sub);
        ws.trash_page_by(&base, "Damien");
        ws.trash_page_by(&proj, "claude-code");
        let e = ws.trash_entries();
        // The sub-page goes with its parent, under it.
        assert_eq!(e.len(), 2);
        let kinds: Vec<_> = e.iter().map(|e| (e.kind, e.by.as_str())).collect();
        assert!(kinds.contains(&(Kind::Page, "Damien")));
        assert!(kinds.contains(&(Kind::Project, "claude-code")));
        assert!(e.iter().all(|e| e.at > 0));
        // Restored, it no longer says who put it there.
        ws.restore(&Ref::Page(base.clone())).unwrap();
        assert!(!ws.page("sub").unwrap().trashed);
        assert_eq!(ws.page(&base).unwrap().trashed_at, 0);
        assert_eq!(ws.page(&base).unwrap().trashed_by, "");
    }

    #[test]
    fn the_trash_empties_itself_after_thirty_days() {
        let (mut ws, base, proj) = space();
        let id = ws.page(&proj).unwrap().project.as_ref().unwrap().steps[0]
            .id
            .clone();
        ws.trash_step(&proj, &id, "");
        ws.trash_page_by(&base, "");
        let now = now_ms();
        // An older version's page in the trash, without its time: its 30 days start now.
        let mut old = Page::new("Ancienne", None);
        old.trashed = true;
        old.updated = 1;
        let old_id = old.id.clone();
        ws.pages.push(old);
        assert!(ws.purge_trash(now + DAY_MS).is_empty());
        assert_eq!(ws.trash_entries().len(), 3);
        let gone = ws.purge_trash(now + 30 * DAY_MS + 10);
        assert_eq!(gone, [base.clone()]);
        assert!(ws.trash.is_empty());
        assert!(ws.page(&base).is_none());
        assert!(ws.page(&old_id).is_some(), "its days started later");
        assert_eq!(ws.purge_trash(now + 31 * DAY_MS + 10), [old_id]);
    }

    #[test]
    fn emptying_the_trash_deletes_everything_in_it() {
        let (mut ws, base, proj) = space();
        let id = ws.page(&proj).unwrap().project.as_ref().unwrap().steps[0]
            .id
            .clone();
        ws.trash_step(&proj, &id, "");
        ws.trash_page_by(&base, "");
        assert_eq!(ws.empty_trash(), [base]);
        assert!(ws.trash_entries().is_empty());
        assert_eq!(steps(&ws, &proj), ["La vérifier"]);
    }

    #[test]
    fn a_skill_waits_thirty_days_with_its_files() {
        let name = format!("orchestra-trash-{}", crate::model::new_id());
        let home = std::env::temp_dir().join(name);
        let dir = home.join(".claude/skills/pdf");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "x").unwrap();
        let items = [bin::Item {
            path: dir.clone(),
            project: None,
        }];
        let mut ws = Workspace::default();
        let at = ws.trash_skill("pdf", false, &items, "Damien").unwrap();
        assert!(!dir.exists());
        let e = ws.trash_entries()[0].clone();
        assert_eq!((e.kind, e.name.as_str()), (Kind::Skill, "pdf"));
        let folder = home.join(".claude/skills").display().to_string();
        assert_eq!((e.place, e.by.as_str()), (folder, "Damien"));
        // Written and read again, it still comes back.
        let json = serde_json::to_string(&ws).unwrap();
        let mut ws: Workspace = serde_json::from_str(&json).unwrap();
        ws.restore(&at).unwrap();
        assert!(dir.join("SKILL.md").is_file() && ws.trash.is_empty());

        // Its place taken: it stays in the trash. After thirty days, its files go too.
        let at = ws.trash_skill("pdf", false, &items, "").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        assert!(ws.restore(&at).is_err());
        let Ref::Item(id) = &at else { unreachable!() };
        assert!(bin::dir().join(id).is_dir());
        ws.purge_trash(now_ms() + 29 * DAY_MS);
        assert_eq!(ws.trash.len(), 1);
        ws.purge_trash(now_ms() + 31 * DAY_MS);
        assert!(ws.trash.is_empty() && !bin::dir().join(id).exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn old_files_without_a_trash_still_read() {
        let ws: Workspace = serde_json::from_str(r#"{"pages":[]}"#).unwrap();
        assert!(ws.trash.is_empty());
        let json = serde_json::to_string(&ws).unwrap();
        assert!(!json.contains("\"trash\""));
    }
}
