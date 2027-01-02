//! What the person chose for each project's page: its tasks as a list rather than a kanban,
//! what its « Code » tab shows. Their own choices, kept one file each in the data folder and
//! never in `workspace.json`, which a shared project hands to the team.

use super::CodeView;
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The project pages with the choice on, by id.
type Folded = BTreeSet<String>;

/// A choice kept by project; a project that isn't in its file has the default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kept {
    TaskList,
}

impl Kept {
    fn name(self) -> &'static str {
        match self {
            Kept::TaskList => "task-lists",
        }
    }
}

fn file(what: Kept) -> Option<PathBuf> {
    // Tests that draw the page never touch the choices made on this computer.
    (!cfg!(test)).then(|| crate::store::data_dir().join(format!("{}.json", what.name())))
}

/// The choice of the « Code » tab, by project page id.
type Views = BTreeMap<String, CodeView>;

const VIEWS: &str = "code-views";

fn load_from<T: serde::de::DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Notes the choice for `page_id` in `file`, and returns all of them.
fn set_in(file: &Path, page_id: &str, folded: bool) -> Folded {
    let mut all = load_from(file);
    change(&mut all, page_id, folded);
    write(file, &all);
    all
}

/// Not written (disk full…): the choice still holds until the app is closed.
fn write(file: &Path, all: &impl serde::Serialize) {
    if let Ok(json) = serde_json::to_vec_pretty(all) {
        let _ = crate::store::write_atomic(file, &json);
    }
}

fn views_file() -> Option<PathBuf> {
    (!cfg!(test)).then(|| crate::store::data_dir().join(format!("{VIEWS}.json")))
}

/// The choices of the « Code » tab, read from the disk the first time only.
fn views(ctx: &egui::Context) -> Arc<Views> {
    let key = egui::Id::unique(VIEWS);
    if let Some(known) = ctx.data(|d| d.get_temp::<Arc<Views>>(key)) {
        return known;
    }
    let read = views_file().map(|f| load_from::<Views>(&f));
    let read = Arc::new(read.unwrap_or_default());
    ctx.data_mut(|d| d.insert_temp(key, read.clone()));
    read
}

/// What the « Code » tab of `page_id` last showed, if anything was picked.
pub(super) fn code_view(ctx: &egui::Context, page_id: &str) -> Option<CodeView> {
    views(ctx).get(page_id).copied()
}

pub(super) fn set_code_view(ctx: &egui::Context, page_id: &str, view: CodeView) {
    if code_view(ctx, page_id) == Some(view) {
        return;
    }
    let mut now = (*views(ctx)).clone();
    now.insert(page_id.to_string(), view);
    if let Some(f) = views_file() {
        // Over what the file holds now: another window's choices stay.
        let mut all: Views = load_from(&f);
        all.insert(page_id.to_string(), view);
        write(&f, &all);
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(VIEWS), Arc::new(now)));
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
    let read = file(what).map(|f| load_from::<Folded>(&f));
    let read = Arc::new(read.unwrap_or_default());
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

#[test]
fn a_choice_is_kept_by_project() {
    let dir =
        std::env::temp_dir().join(format!("orchestra-folded-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("task-lists.json");
    let load = |f: &Path| load_from::<Folded>(f);
    assert!(load(&f).is_empty(), "the default at first");
    set_in(&f, "p1", true);
    set_in(&f, "p2", true);
    set_in(&f, "p1", false);
    assert_eq!(load(&f).into_iter().collect::<Vec<_>>(), ["p2"]);
    std::fs::write(&f, "{").unwrap();
    assert!(load(&f).is_empty(), "unreadable: the default");
    let views = Views::from([("p1".to_string(), CodeView::Flaws)]);
    write(&f, &views);
    assert_eq!(load_from::<Views>(&f), views);
    let _ = std::fs::remove_dir_all(&dir);
}
