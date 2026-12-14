//! What the person chose for each project's page: its « État des lieux » folded to its title,
//! its tasks as a list rather than a kanban. Their own choices, kept one file each in the data
//! folder and never in `workspace.json`, which a shared project hands to the team.

use eframe::egui;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The project pages folded, by id; one that isn't there is open.
type Folded = BTreeSet<String>;

/// A choice kept by project; a project that isn't in its file has the default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kept {
    FoldedSummary,
    TaskList,
}

impl Kept {
    fn name(self) -> &'static str {
        match self {
            Kept::FoldedSummary => "folded-summaries",
            Kept::TaskList => "task-lists",
        }
    }
}

fn file(what: Kept) -> Option<PathBuf> {
    // Tests that draw the page never touch the choices made on this computer.
    (!cfg!(test)).then(|| crate::store::data_dir().join(format!("{}.json", what.name())))
}

fn load_from(file: &Path) -> Folded {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Notes the choice for `page_id` in `file`, and returns all of them.
fn set_in(file: &Path, page_id: &str, folded: bool) -> Folded {
    let mut all = load_from(file);
    change(&mut all, page_id, folded);
    // Not written (disk full…): the choice still holds until the app is closed.
    if let Ok(json) = serde_json::to_vec_pretty(&all) {
        let _ = crate::store::write_atomic(file, &json);
    }
    all
}

fn change(all: &mut Folded, page_id: &str, folded: bool) {
    if folded {
        all.insert(page_id.to_string());
    } else {
        all.remove(page_id);
    }
}

fn key(what: Kept) -> egui::Id {
    egui::Id::unique(what.name())
}

/// The choices, read from the disk the first time only.
fn all(ctx: &egui::Context, what: Kept) -> Arc<Folded> {
    if let Some(known) = ctx.data(|d| d.get_temp::<Arc<Folded>>(key(what))) {
        return known;
    }
    let read = Arc::new(file(what).map(|f| load_from(&f)).unwrap_or_default());
    ctx.data_mut(|d| d.insert_temp(key(what), read.clone()));
    read
}

pub(super) fn is_set(ctx: &egui::Context, what: Kept, page_id: &str) -> bool {
    all(ctx, what).contains(page_id)
}

pub(super) fn set(ctx: &egui::Context, what: Kept, page_id: &str, on: bool) {
    let mut now = (*all(ctx, what)).clone();
    change(&mut now, page_id, on);
    if let Some(f) = file(what) {
        set_in(&f, page_id, on);
    }
    ctx.data_mut(|d| d.insert_temp(key(what), Arc::new(now)));
}

pub(super) fn is_folded(ctx: &egui::Context, page_id: &str) -> bool {
    is_set(ctx, Kept::FoldedSummary, page_id)
}

pub(super) fn set_folded(ctx: &egui::Context, page_id: &str, folded: bool) {
    set(ctx, Kept::FoldedSummary, page_id, folded);
}

#[test]
fn the_folded_summaries_are_kept_by_project() {
    let dir =
        std::env::temp_dir().join(format!("orchestra-folded-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("folded-summaries.json");
    assert!(load_from(&f).is_empty(), "open by default");
    set_in(&f, "p1", true);
    set_in(&f, "p2", true);
    set_in(&f, "p1", false);
    assert_eq!(load_from(&f).into_iter().collect::<Vec<_>>(), ["p2"]);
    std::fs::write(&f, "{").unwrap();
    assert!(load_from(&f).is_empty(), "unreadable: open");
    let _ = std::fs::remove_dir_all(&dir);
}
