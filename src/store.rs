//! Saving and loading the workspace as one JSON file on this computer,
//! plus Markdown export and import.

use crate::model::{Block, BlockKind, ColumnKind, Page, Workspace};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Folder holding the workspace: `ORCHESTRA_DIR`, else the one chosen in the settings (see
/// data_folder.rs), else the usual one.
pub fn data_dir() -> PathBuf {
    if let Some(d) = forced_data_dir() {
        return d;
    }
    // Tests never follow the choice made on this computer.
    if cfg!(test) {
        return usual_data_dir();
    }
    // Read once: a program keeps the same folder from start to end.
    static CHOSEN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    CHOSEN
        .get_or_init(|| {
            crate::data_folder::folder_in(&crate::data_folder::base_dir(), &usual_data_dir())
        })
        .clone()
}

/// The folder `ORCHESTRA_DIR` imposes, if any.
pub fn forced_data_dir() -> Option<PathBuf> {
    std::env::var("ORCHESTRA_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
}

/// Tests only: the temporary data folder every test that reads or writes `ORCHESTRA_DIR`
/// shares. It is made and set once, before the first such test reads it, and never changes
/// afterwards, so tests of different modules running at once all see the same value.
#[cfg(test)]
pub fn test_data_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir()
            .join(format!("orchestra-test-{}", uuid::Uuid::new_v4().simple()));
        // SAFETY: set once, before any test relying on it reads the variable.
        unsafe { std::env::set_var("ORCHESTRA_DIR", &d) };
        d
    })
}

/// The data folder when nothing else was chosen.
pub fn usual_data_dir() -> PathBuf {
    let base = crate::data_folder::base_dir();
    let dir = base.join("orchestra");
    // The app was called "Tableau IA" before: take its data along the first time.
    let old = base.join("tableau-ia");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

/// Who reserves steps in this process: the computer's id, followed by `#` and the AI's name
/// when the MCP server was started for an autonomous session (ORCHESTRA_HOLDER). Two AIs
/// working at once on one computer thus never take the same step.
pub fn holder_id() -> String {
    match std::env::var("ORCHESTRA_HOLDER") {
        Ok(h) if !h.trim().is_empty() => format!("{}#{}", computer_id(), h.trim()),
        _ => computer_id(),
    }
}

/// This computer's id, made once and kept in the data folder (never in workspace.json,
/// which copies of a shared project exchange): it tells whose AI reserved a step.
pub fn computer_id() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        if cfg!(test) {
            return crate::model::new_id();
        }
        let path = data_dir().join(".computer-id");
        let known = fs::read_to_string(&path)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if known.len() >= 8 && known.chars().all(|c| c.is_ascii_alphanumeric()) {
            return known;
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let _ = fs::create_dir_all(data_dir());
        let _ = write_atomic(&path, id.as_bytes());
        // Two processes making it at once: read back what is on disk, so they agree.
        fs::read_to_string(&path)
            .map(|s| s.trim().to_string())
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
    })
    .clone()
}

/// The space this process works in (see space.rs). Only the window changes it; any other
/// program stays in "Mon espace".
static SPACE: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// Work in space `id` from now on (the window, when the person picks a space).
pub fn use_space(id: &str) {
    if let Ok(mut s) = SPACE.write() {
        *s = (id != crate::space::LOCAL).then(|| id.to_string());
    }
}

/// The id of the space this process works in.
pub fn space_id() -> String {
    SPACE
        .read()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_else(|| crate::space::LOCAL.to_string())
}

pub fn workspace_path() -> PathBuf {
    workspace_path_in(&space_id())
}

/// The workspace file of space `id`.
pub fn workspace_path_in(id: &str) -> PathBuf {
    crate::space::dir_of(id).join("workspace.json")
}

/// Holds the workspace for one read-then-write: several MCP servers (one per Claude Code
/// session) each load the file, change it and save it whole; without a lock, two at once
/// each keep their own change and the second save drops the first. Released on drop.
pub struct WorkspaceLock(Option<fs::File>);

impl Drop for WorkspaceLock {
    /// Closing the file isn't enough: a program being started at that moment has it open too,
    /// and would keep the lock until it runs for good.
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = f.unlock();
        }
    }
}

/// Waits for the other processes' read-then-write to end, then holds the workspace until
/// the lock is dropped. A lock that can't be taken (an odd file system) doesn't stop the
/// work: it goes on unlocked, as before.
pub fn lock_workspace() -> WorkspaceLock {
    lock_workspace_in(&space_id())
}

/// The same, for space `id`.
pub fn lock_workspace_in(id: &str) -> WorkspaceLock {
    lock_file(&workspace_path_in(id))
}

/// Holds `file` for one read-then-write, through `<file>.lock` beside it: several windows
/// (windows.rs) and MCP servers change the same small files.
pub fn lock_file(file: &Path) -> WorkspaceLock {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let path = file.with_file_name(format!("{name}.lock"));
    match open_lock(&path).and_then(|f| f.lock().map(|()| f)) {
        Ok(f) => WorkspaceLock(Some(f)),
        Err(e) => {
            eprintln!("orchestra: {name} not locked ({e})");
            WorkspaceLock(None)
        }
    }
}

/// The file `path`, made to be locked and never written.
pub fn open_lock(path: &Path) -> std::io::Result<fs::File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut o = fs::OpenOptions::new();
    o.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}

pub fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn load() -> Workspace {
    let path = workspace_path();
    // The welcome pages are for « Mon espace » only: another space starts empty (a team
    // space would otherwise hand them to the whole team).
    let mut ws = if space_id() != crate::space::LOCAL && !path.exists() {
        Workspace::default()
    } else {
        load_from(&path)
    };
    // A team space: all its pages are the team's (see team.rs).
    ws.whole_shared =
        space_id() != crate::space::LOCAL && crate::space::current().server().is_some();
    // A space that never had teams gets the four default ones (teams.rs).
    crate::teams::ensure_defaults(&mut ws);
    ws
}

/// The personal settings: they live in "Mon espace" and follow the person into every space
/// (AI subscriptions and limits, language, look…).
pub fn personal_settings() -> crate::model::Settings {
    load_from(&workspace_path_in(crate::space::LOCAL)).settings
}

/// The same, as they are on the disk now; None when they can't be read.
pub fn read_personal() -> Option<crate::model::Settings> {
    let ws = read_workspace(&workspace_path_in(crate::space::LOCAL)).ok()??;
    Some(ws.settings)
}

/// `ours` with what another window changed meanwhile: `base` is what both started from,
/// `theirs` what is on the disk. Setting by setting: ours when it was changed here, else
/// theirs. What belongs to the space shown, and the live code (kept out of the file), stay ours.
pub fn merge_settings(
    base: &crate::model::Settings,
    ours: &crate::model::Settings,
    theirs: &crate::model::Settings,
) -> crate::model::Settings {
    use serde_json::Value;
    /// None: the setting is at its default, which the file leaves out.
    fn merge(base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
        if ours == base {
            return theirs.cloned();
        }
        let (Some(Value::Object(o)), Some(Value::Object(t))) = (ours, theirs) else {
            return ours.cloned();
        };
        let b = base.and_then(Value::as_object);
        let keys: std::collections::BTreeSet<&String> = o.keys().chain(t.keys()).collect();
        let merged = keys.into_iter().filter_map(|k| {
            let v = merge(b.and_then(|b| b.get(k)), o.get(k), t.get(k))?;
            Some((k.clone(), v))
        });
        Some(Value::Object(merged.collect()))
    }
    let value = |s| serde_json::to_value(s).ok();
    let merged = merge(
        value(base).as_ref(),
        value(ours).as_ref(),
        value(theirs).as_ref(),
    );
    let read = merged.and_then(|v| serde_json::from_value::<crate::model::Settings>(v).ok());
    let Some(mut merged) = read else {
        return ours.clone();
    };
    merged.take_place(ours);
    merged.collab.live_code = ours.collab.live_code.clone();
    merged
}

/// Settings changed while working in another space go back to "Mon espace", where they live,
/// with what another window changed there since `base`. Gives what they are now for both.
pub fn keep_personal(
    base: &crate::model::Settings,
    ours: &crate::model::Settings,
) -> std::io::Result<crate::model::Settings> {
    keep_personal_in(&workspace_path_in(crate::space::LOCAL), base, ours)
}

fn keep_personal_in(
    path: &Path,
    base: &crate::model::Settings,
    ours: &crate::model::Settings,
) -> std::io::Result<crate::model::Settings> {
    let _lock = lock_file(path);
    let mut local = load_from(path);
    refuse_stand_in(&local, path)?;
    let merged = merge_settings(base, ours, &local.settings);
    // The last screen, its page and the reports are the shown space's: "Mon espace" keeps
    // its own.
    let mut personal = merged.clone();
    personal.take_place(&local.settings);
    let text = |s: &crate::model::Settings| serde_json::to_string(s).unwrap_or_default();
    if text(&personal) != text(&local.settings) {
        local.settings = personal;
        write_atomic(
            path,
            serde_json::to_string_pretty(&local)
                .unwrap_or_default()
                .as_bytes(),
        )?;
    }
    Ok(merged)
}

/// The workspace in file `path` (another space's, for instance).
pub fn load_path(path: &Path) -> Workspace {
    let mut ws = load_from(path);
    crate::teams::ensure_defaults(&mut ws);
    ws
}

/// The workspace in file `path`: `Ok(None)` when there is no file yet (a first launch),
/// `Err(cause)` when one is there but can't be read (no access, not text, not a workspace).
fn read_workspace(path: &Path) -> Result<Option<Workspace>, String> {
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str::<Workspace>(&s)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// The folders of the projects in the workspace file `path`, as written (`~/…` expanded);
/// empty when it can't be read. Nothing is written: no backup, unlike `load_path`.
pub fn project_folders_in(path: &Path) -> Vec<PathBuf> {
    let Ok(Some(ws)) = read_workspace(path) else {
        return Vec::new();
    };
    ws.projects()
        .into_iter()
        .filter_map(|p| {
            let folder = p.project.as_ref()?.folder.trim();
            (!folder.is_empty()).then(|| crate::data_folder::expand(folder))
        })
        .collect()
}

/// The autonomous sessions in the workspace file `path`, none when there is no file yet.
/// Nothing is written.
pub fn runs_in(path: &Path) -> Result<Vec<crate::model::RunRecord>, String> {
    Ok(read_workspace(path)?.map(|ws| ws.runs).unwrap_or_default())
}

/// Why the workspace file at `path` can't be read; None when it reads, or when there is
/// none yet. Nothing is written.
pub fn unreadable(path: &Path) -> Option<String> {
    read_workspace(path).err()
}

/// At the window's launch: the first workspace file the app is about to read (« Mon
/// espace », whose settings follow the person everywhere, then the space `shown`)
/// that is there but can't be read, with the cause. The window then refuses to start
/// rather than open an empty space that would later be saved over the person's pages.
pub fn launch_problem(shown: &str) -> Option<(PathBuf, String)> {
    let mut paths = vec![workspace_path_in(crate::space::LOCAL)];
    if shown != crate::space::LOCAL {
        paths.push(workspace_path_in(shown));
    }
    paths
        .into_iter()
        .find_map(|p| unreadable(&p).map(|cause| (p, cause)))
}

fn load_from(path: &Path) -> Workspace {
    match read_workspace(path) {
        Ok(Some(mut ws)) => {
            prune_copies(path, crate::model::now_ms());
            daily_backup(path, crate::model::now_ms());
            fix_icons(&mut ws);
            live_code_in(&mut ws);
            ws
        }
        Ok(None) => Workspace::starter(),
        Err(e) => {
            // Keep the unreadable file aside rather than overwrite it.
            let bak = keep_aside(path);
            eprintln!(
                "orchestra: workspace file unreadable ({e}); a copy was kept at {}",
                bak.display()
            );
            Workspace {
                stand_in: true,
                ..Workspace::starter()
            }
        }
    }
}

/// The folder that holds the copies of an unreadable workspace file: `recuperation/`
/// beside the file, in the same data folder.
const RECOVERY_DIR: &str = "recuperation";

/// A copy of the unreadable file at `path`, kept as `recuperation/<name>.illisible-<ms>`
/// in the file's folder. One copy per content: when an earlier copy already holds the
/// same bytes, that copy is given back and nothing is written, so reading the same broken
/// file again and again (each launch, each poll) doesn't pile up identical copies.
fn keep_aside(path: &Path) -> PathBuf {
    let name = path.file_name().map_or_else(
        || "workspace.json".into(),
        |n| n.to_string_lossy().into_owned(),
    );
    let dir = path.with_file_name(RECOVERY_DIR);
    let _ = fs::create_dir_all(&dir);
    tidy_old_copies(path, &dir);
    // Before looking for a copy of the same content, so that one pruned here is written
    // again, fresh, rather than given back gone.
    let now = crate::model::now_ms();
    prune_copies(path, now);
    let new = dir.join(format!("{name}.illisible-{now}"));
    let Ok(bytes) = fs::read(path) else {
        // Not even readable as bytes: try the copy anyway, as before.
        let _ = fs::copy(path, &new);
        return new;
    };
    if let Some(same) = aside_copies(path).into_iter().find(|p| {
        fs::metadata(p).is_ok_and(|m| m.len() == bytes.len() as u64)
            && fs::read(p).is_ok_and(|b| b == bytes)
    }) {
        return same;
    }
    let _ = fs::copy(path, &new);
    new
}

/// Moves the copies an earlier version kept right beside the file at `path` into the
/// recovery folder `dir`, keeping their names; one whose name is already taken there
/// stays where it is.
fn tidy_old_copies(path: &Path, dir: &Path) {
    let Some(parent) = path.parent() else { return };
    for old in copies_in(parent, path) {
        if let Some(name) = old.file_name() {
            let to = dir.join(name);
            if fs::symlink_metadata(&to).is_err() {
                let _ = fs::rename(&old, &to);
            }
        }
    }
}

/// How long a copy of an unreadable workspace file is kept: 30 days.
const KEEP_COPIES_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The mark of a copy set aside because the file couldn't be read (`<name>.illisible-<ms>`).
const UNREADABLE: &str = ".illisible-";

/// The mark of the copy of the file kept just before a restoration replaced it
/// (`<name>.avant-restauration-<ms>`, in the recovery folder too).
const BEFORE_RESTORE: &str = ".avant-restauration-";

/// Deletes the copies of the file at `path` (in its recovery folder, or still beside it)
/// set aside more than 30 days before `now`, by the time in their name. The most recent
/// copy always stays, however old; a copy whose name gives no time is left alone. Run at
/// each read of the file, readable or not, so the copies go without anyone asking. The
/// copies kept before a restoration go the same way, the most recent of them staying too.
fn prune_copies(path: &Path, now: u64) {
    for mark in [UNREADABLE, BEFORE_RESTORE] {
        let beside = path
            .parent()
            .map(|p| marked_copies_in(p, path, mark))
            .unwrap_or_default();
        let mut copies: Vec<(u64, PathBuf)> =
            marked_copies_in(&path.with_file_name(RECOVERY_DIR), path, mark)
                .into_iter()
                .chain(beside)
                .filter_map(|p| Some((marked_time(&p, mark)?, p)))
                .collect();
        copies.sort();
        copies.pop();
        for (time, p) in copies {
            if now.saturating_sub(time) > KEEP_COPIES_MS
                && fs::symlink_metadata(&p).is_ok_and(|m| m.is_file())
            {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

/// The time in ms in the name of the copy at `p` (`<name><mark><ms>`).
fn marked_time(p: &Path, mark: &str) -> Option<u64> {
    p.file_name()?.to_str()?.rsplit_once(mark)?.1.parse().ok()
}

/// The copies set aside from the unreadable file at `path`, in its recovery folder
/// (`recuperation/<name>.illisible-…`).
fn aside_copies(path: &Path) -> Vec<PathBuf> {
    copies_in(&path.with_file_name(RECOVERY_DIR), path)
}

/// The copies of the file at `path` (`<name>.illisible-…`) found in folder `dir`, sorted.
fn copies_in(dir: &Path, path: &Path) -> Vec<PathBuf> {
    marked_copies_in(dir, path, UNREADABLE)
}

/// The copies of the file at `path` named `<name><mark>…` found in folder `dir`, sorted.
fn marked_copies_in(dir: &Path, path: &Path, mark: &str) -> Vec<PathBuf> {
    let Some(name) = path.file_name() else {
        return Vec::new();
    };
    let prefix = format!("{}{mark}", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// The folder that holds the daily backups of a workspace file: `backups/` beside it, in
/// the same data folder (so each space keeps its own).
const BACKUP_DIR: &str = "backups";

/// Daily backups kept: the seven most recent days.
const KEEP_BACKUPS: usize = 7;

/// The day of the backup at `p` (`<stem>-YYYY-MM-DD.<ext>`), when it is one of the file
/// at `path`.
fn backup_day(p: &Path, path: &Path) -> Option<String> {
    let name = p.file_name()?.to_str()?;
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let day = name.strip_prefix(stem)?.strip_prefix('-')?;
    let day = if ext.is_empty() {
        day
    } else {
        day.strip_suffix(ext)?.strip_suffix('.')?
    };
    let b = day.as_bytes();
    let shaped = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    shaped.then(|| day.to_string())
}

/// Where the backup of day `day` of the file at `path` goes.
fn backup_path(path: &Path, day: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(|| "workspace".into(), |s| s.to_string_lossy().into_owned());
    let name = match path.extension() {
        Some(ext) => format!("{stem}-{day}.{}", ext.to_string_lossy()),
        None => format!("{stem}-{day}"),
    };
    path.with_file_name(BACKUP_DIR).join(name)
}

/// The daily backups of the file at `path`, oldest first, with their day.
pub fn backups(path: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(path.with_file_name(BACKUP_DIR)) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| Some((backup_day(&p, path)?, p)))
        .collect();
    found.sort();
    found
}

/// Keeps one copy a day of the workspace file at `path`, as it is on disk, in `backups/`
/// beside it (`workspace-YYYY-MM-DD.json`, by the local day of `now`), and only the seven
/// most recent days. Run at each read of a readable file and before each save: the first
/// of the day copies the file as the day before left it. A file that is missing or can't
/// be read is never copied, and a day already backed up isn't written again. A failure is
/// only told: it must never stop the read or the save it goes with.
fn daily_backup(path: &Path, now: u64) {
    let day = crate::auto::local_day(now);
    let to = backup_path(path, &day);
    if fs::symlink_metadata(&to).is_ok() {
        return;
    }
    let Ok(bytes) = fs::read(path) else { return };
    if serde_json::from_slice::<Workspace>(&bytes).is_err() {
        return;
    }
    let written = (|| {
        let mut b = fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(path.with_file_name(BACKUP_DIR))?;
        write_atomic(&to, &bytes)
    })();
    if let Err(e) = written {
        eprintln!("orchestra: no daily backup at {} ({e})", to.display());
        return;
    }
    let all = backups(path);
    for (_, old) in all.iter().take(all.len().saturating_sub(KEEP_BACKUPS)) {
        if fs::symlink_metadata(old).is_ok_and(|m| m.is_file()) {
            let _ = fs::remove_file(old);
        }
    }
}

/// What a saved copy of a workspace file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedKind {
    /// A daily backup (`backups/`), with its day.
    Daily(String),
    /// A copy set aside because the file couldn't be read, with its time in ms.
    Unreadable(u64),
    /// The file as it was just before a restoration replaced it, with its time in ms.
    BeforeRestore(u64),
}

/// A copy of a workspace file that can be put back in its place.
#[derive(Clone, Debug)]
pub struct SavedCopy {
    pub path: PathBuf,
    pub kind: SavedKind,
    /// When it was written, in ms: the time in its name; for a backup, the file's time when
    /// it falls on the day of its name, otherwise the start of that day.
    pub at: u64,
    /// Its pages outside the trash when it reads as a workspace, or why it doesn't.
    pub pages: Result<usize, String>,
}

/// Every copy of the workspace file at `path` that can be restored, newest first: its
/// daily backups, the copies set aside when it couldn't be read and those kept before a
/// restoration. Each one is read, to tell its pages or why it can't be restored.
pub fn saved_copies(path: &Path) -> Vec<SavedCopy> {
    let modified_ms = |p: &Path| {
        modified(p)
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64)
    };
    let rec = path.with_file_name(RECOVERY_DIR);
    let mut found: Vec<(PathBuf, SavedKind, u64)> = backups(path)
        .into_iter()
        .map(|(day, p)| {
            // The day of its name decides; the file's time only places it within that day
            // (a backup copied by hand has the time of the copy).
            let file = modified_ms(&p);
            let at = if crate::auto::local_day(file) == day {
                file
            } else {
                crate::auto::day_index(&day).map_or(0, |d| {
                    (d * 86_400_000 - crate::auto::local_offset_ms()).max(0) as u64
                })
            };
            (p, SavedKind::Daily(day), at)
        })
        .collect();
    for (mark, kind) in [
        (UNREADABLE, SavedKind::Unreadable as fn(u64) -> SavedKind),
        (BEFORE_RESTORE, SavedKind::BeforeRestore),
    ] {
        for p in marked_copies_in(&rec, path, mark) {
            if let Some(at) = marked_time(&p, mark) {
                found.push((p, kind(at), at));
            }
        }
    }
    found.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(&a.0)));
    found
        .into_iter()
        .map(|(path, kind, at)| {
            let pages = match read_workspace(&path) {
                Ok(Some(ws)) => Ok(ws.pages.iter().filter(|p| !p.trashed).count()),
                Ok(None) => Err(crate::tr!("introuvable", "not found").to_string()),
                Err(e) => Err(e),
            };
            SavedCopy {
                path,
                kind,
                at,
                pages,
            }
        })
        .collect()
}

/// Puts the copy at `from` in place of the workspace file at `path`. The file as it is
/// goes first to `recuperation/<name>.avant-restauration-<ms>`, so that the restoration
/// can itself be undone from the same list; that copy is given back (None when there was
/// no file). A copy that doesn't read as a workspace is refused, and nothing is touched.
/// The caller holds the workspace's lock.
pub fn restore(path: &Path, from: &Path) -> std::io::Result<Option<PathBuf>> {
    let bytes = fs::read(from)?;
    serde_json::from_slice::<Workspace>(&bytes).map_err(|e| {
        std::io::Error::other(crate::trf!(
            "{} n'est pas un espace lisible ({e})",
            "{} isn't a readable workspace ({e})",
            from.display()
        ))
    })?;
    let kept = match fs::read(path) {
        Ok(current) => {
            let name = path.file_name().map_or_else(
                || "workspace.json".into(),
                |n| n.to_string_lossy().into_owned(),
            );
            let dir = path.with_file_name(RECOVERY_DIR);
            fs::create_dir_all(&dir)?;
            let to = dir.join(format!("{name}{BEFORE_RESTORE}{}", crate::model::now_ms()));
            write_atomic(&to, &current)?;
            Some(to)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write_atomic(path, &bytes)?;
    Ok(kept)
}

/// The refusal to save a stand-in (a starter read in place of an unreadable file) over
/// the file at `path`, while that file is still there.
fn refuse_stand_in(ws: &Workspace, path: &Path) -> std::io::Result<()> {
    if ws.stand_in && fs::symlink_metadata(path).is_ok() {
        return Err(std::io::Error::other(crate::trf!(
            "{} n'a pas pu être lu : il n'est pas remplacé par un espace vide",
            "{} couldn't be read: it isn't replaced by an empty space",
            path.display()
        )));
    }
    Ok(())
}

/// Why `ws`, read by `load`, isn't the person's workspace (the file of the space in use is
/// there but couldn't be read: `ws` is a stand-in); None when it is. For a caller that
/// must refuse to work on it at all, before `save` would refuse to write it.
pub fn stand_in_problem(ws: &Workspace) -> Option<String> {
    refuse_stand_in(ws, &workspace_path())
        .err()
        .map(|e| e.to_string())
}

/// Icons from older versions that the fonts can't draw (they showed as a box of bars).
pub(crate) fn fix_icons(ws: &mut Workspace) {
    for p in &mut ws.pages {
        let new = match p.icon.trim_end_matches('\u{fe0f}') {
            "🤖" => "💬",
            "🏛" => "📐",
            "🤝" => "👥",
            "🗂" | "🗃" => "📋",
            "🧠" | "🧩" | "🏗" | "🗒" => "📄",
            _ => continue,
        };
        p.icon = new.to_string();
    }
}

/// Write atomically: a temporary file then a rename, so a crash never leaves half a file.
/// The live access code isn't in the file (see secret.rs): put the kept one in, or move
/// there the one an older version wrote in clear (the next save leaves it out).
fn live_code_in(ws: &mut Workspace) {
    let c = &mut ws.settings.collab;
    if c.live_code.trim().is_empty() {
        c.live_code = crate::secret::live_code();
    } else if let Err(e) = crate::secret::set_live_code(&c.live_code) {
        eprintln!("orchestra: live code not moved out of the workspace file: {e}");
    }
}

pub fn save(ws: &Workspace) -> std::io::Result<()> {
    // A stand-in holds none of the person's pages: written, it would erase them for good.
    refuse_stand_in(ws, &workspace_path())?;
    // The access code goes to the Keychain, never to the file. An empty one (a workspace
    // read without it) leaves the kept code alone; a failure doesn't stop the pages' save.
    let code = ws.settings.collab.live_code.trim();
    if !code.is_empty()
        && let Err(e) = crate::secret::set_live_code(code)
    {
        eprintln!("orchestra: live code not kept: {e}");
    }
    let path = workspace_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    daily_backup(&path, crate::model::now_ms());
    write_atomic(
        &path,
        serde_json::to_string_pretty(ws)
            .unwrap_or_default()
            .as_bytes(),
    )
}

/// A new file that only this user may read (0600 on Unix), from its creation: the
/// workspace holds the pages, the projects' folders and the AIs' sessions, and must not be
/// readable by other accounts, not even while it is being written. The rename keeps the
/// mode, so `workspace.json` ends up 0600 too (an older 0644 file is replaced on the next
/// save).
fn private_file() -> fs::OpenOptions {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}

/// Write `bytes` to `path` through a temporary file with a unique name, then a rename.
/// The app and the MCP server save the same file (and several Claude Code sessions the same
/// usage files): a shared temporary name would let one truncate or rename the other's
/// half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace.json");
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let written = (|| {
        let mut f = private_file().open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

pub fn page_to_markdown(ws: &Workspace, page: &Page) -> String {
    let mut out = String::new();
    let icon = if page.icon.is_empty() {
        String::new()
    } else {
        format!("{} ", page.icon)
    };
    out.push_str(&format!("# {}{}\n\n", icon, page.display_title()));
    let title_of = |id: &str| {
        let target = ws.page(id)?;
        let title = target.display_title();
        Some((title.clone(), format!("{}.md", safe_name(&title))))
    };
    out.push_str(&blocks_with_links(
        &page.blocks,
        &title_of,
        false,
    ));
    if let Some(db) = &page.database {
        database_to_markdown(db, &db.visible_rows(), &mut out);
    }
    out
}

/// Blocks as Markdown, a blank line after each (`title_of`: a linked page's title, None
/// when it is gone). The whole page's export, and the blocks selected with the mouse.
pub fn blocks_to_markdown(blocks: &[Block], title_of: &dyn Fn(&str) -> Option<String>) -> String {
    blocks_with_links(
        blocks,
        &|id| {
            let t = title_of(id)?;
            let href = format!("{}.md", safe_name(&t));
            Some((t, href))
        },
        false,
    )
}

/// `blocks_to_markdown`, where `link_of` gives a linked page's title and address.
fn blocks_with_links(
    blocks: &[Block],
    link_of: &dyn Fn(&str) -> Option<(String, String)>,
    include_hidden_database_rows: bool,
) -> String {
    let mut out = String::new();
    let mut number = 0;
    for b in blocks {
        if b.kind == BlockKind::Numbered {
            number += 1
        } else {
            number = 0
        }
        let text = b.marked_text();
        let line = match b.kind {
            BlockKind::Paragraph => text,
            BlockKind::Heading1 => format!("## {}", text),
            BlockKind::Heading2 => format!("### {}", text),
            BlockKind::Heading3 => format!("#### {}", text),
            BlockKind::Todo => format!("- [{}] {}", if b.checked { "x" } else { " " }, text),
            BlockKind::Bullet => format!("- {}", text),
            BlockKind::Numbered => format!("{}. {}", number, text),
            BlockKind::Toggle => format!(
                "<details><summary>{}</summary>\n\n{}\n\n</details>",
                text, b.extra
            ),
            BlockKind::Quote => text
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\n"),
            BlockKind::Callout => format!("> 💡 {}", text),
            BlockKind::Code => format!("```\n{}\n```", text),
            BlockKind::Table => table_to_markdown(&b.table),
            BlockKind::Database => String::new(),
            BlockKind::Divider => "---".to_string(),
            BlockKind::PageLink => match link_of(&b.extra) {
                Some((title, href)) => format!("[{title}]({href})"),
                None => crate::tr!("Page supprimée", "Deleted page").to_string(),
            },
            BlockKind::Live => live_label(b),
        };
        let pad = "  ".repeat(b.indent as usize);
        let line = line
            .lines()
            .map(|l| format!("{pad}{l}"))
            .collect::<Vec<_>>()
            .join("\n");
        out.push_str(&line);
        out.push_str("\n\n");
        if let Some(db) = &b.database {
            let mut rows = db.visible_rows();
            if include_hidden_database_rows {
                let shown: HashSet<usize> = rows.iter().copied().collect();
                rows.extend((0..db.rows.len()).filter(|i| !shown.contains(i)));
            }
            database_to_markdown(db, &rows, &mut out);
        }
    }
    out
}

/// These rows of a database (indexes in `db.rows`) as a Markdown table.
fn database_to_markdown(db: &crate::model::Database, rows: &[usize], out: &mut String) {
    // A cell stays on its line and in its column.
    let cell = |v: &str| v.lines().collect::<Vec<_>>().join(" ").replace('|', "\\|");
    out.push_str(&format!(
        "| {} |\n",
        db.columns
            .iter()
            .map(|c| cell(&c.name))
            .collect::<Vec<_>>()
            .join(" | ")
    ));
    out.push_str(&format!(
        "|{}\n",
        db.columns.iter().map(|_| " --- |").collect::<String>()
    ));
    for &i in rows {
        let r = &db.rows[i];
        let cells: Vec<String> = db
            .columns
            .iter()
            .map(|c| {
                let v = r.cells.get(&c.id).cloned().unwrap_or_default();
                if c.kind == ColumnKind::Checkbox {
                    if v == "true" {
                        "☑".into()
                    } else {
                        "☐".into()
                    }
                } else {
                    cell(&v)
                }
            })
            .collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
    }
    out.push('\n');
}

pub fn safe_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        crate::tr!("Sans titre", "Untitled").into()
    } else {
        n
    }
}

/// What `export_all` wrote, and where.
#[derive(Debug)]
pub struct Exported {
    pub pages: usize,
    pub dir: PathBuf,
}

/// Longest name of an exported file or folder, in bytes: file systems refuse past 255.
const EXPORT_NAME_MAX: usize = 120;

/// Write every page of the space (not in the trash) as a Markdown file, the sub-pages of
/// « Page.md » in the folder « Page ». Nothing is ever overwritten: when `dir` already holds
/// something, the export goes into a new folder inside it.
pub fn export_all(ws: &Workspace, dir: &Path) -> std::io::Result<Exported> {
    let paths = export_paths(ws);
    let dir = export_folder(dir)?;
    for (page, path) in &paths {
        let mut file = dir.clone();
        file.extend(path);
        file.as_mut_os_string().push(".md");
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        let md = exported_markdown(page, path, &paths);
        fs::File::create_new(&file)?.write_all(md.as_bytes())?;
    }
    Ok(Exported {
        pages: paths.len(),
        dir,
    })
}

/// `dir` when it is new or empty, else a folder made inside it for this export.
fn export_folder(dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let mut empty = true;
    for entry in fs::read_dir(dir)? {
        // The Finder's own file: a folder that only holds it looks empty to the person.
        empty &= entry?.file_name() == ".DS_Store";
    }
    if empty {
        return Ok(dir.to_path_buf());
    }
    let mut n = 1;
    loop {
        let name = if n == 1 {
            "Orchestra".to_string()
        } else {
            format!("Orchestra {n}")
        };
        let new = dir.join(name);
        match fs::create_dir(&new) {
            Ok(()) => return Ok(new),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Every page to export, with its place: the names of the folders down to it, then its own
/// (without « .md »). Parents come before their sub-pages.
fn export_paths(ws: &Workspace) -> Vec<(&Page, Vec<String>)> {
    let live: Vec<&Page> = ws.pages.iter().filter(|p| !p.trashed).collect();
    let ids: HashSet<&str> = live.iter().map(|p| p.id.as_str()).collect();
    let mut children: HashMap<&str, Vec<&Page>> = HashMap::new();
    let mut roots = vec![];
    for &p in &live {
        match p.parent.as_deref().filter(|id| ids.contains(id)) {
            Some(parent) => children.entry(parent).or_default().push(p),
            None => roots.push(p),
        }
    }
    let mut out: Vec<(&Page, Vec<String>)> = vec![];
    let mut seen = HashSet::new();
    // Names taken, per folder, without case: macOS and Windows see « Notes » and « notes »
    // as one file.
    let mut taken = HashSet::new();
    let mut place = |p: &Page, folder: &[String]| {
        let base = export_name(&p.display_title());
        let mut name = base.clone();
        let mut n = 2;
        while !taken.insert((folder.join("/").to_lowercase(), name.to_lowercase())) {
            name = format!("{base} {n}");
            n += 1;
        }
        let mut path = folder.to_vec();
        path.push(name);
        path
    };
    let mut queue: VecDeque<(&Page, Vec<String>)> =
        roots.into_iter().map(|p| (p, vec![])).collect();
    // Pages that are each other's parent (two merged moves) hang from no root: the second
    // pass takes them from the top, so that none is left out.
    for stray in std::iter::once(None).chain(live.iter().copied().map(Some)) {
        if let Some(p) = stray {
            queue.push_back((p, vec![]));
        }
        while let Some((p, folder)) = queue.pop_front() {
            if !seen.insert(p.id.as_str()) {
                continue;
            }
            let path = place(p, &folder);
            for &c in children.get(p.id.as_str()).into_iter().flatten() {
                queue.push_back((c, path.clone()));
            }
            out.push((p, path));
        }
    }
    out
}

/// `safe_name`, short enough for any file system and never a name Windows keeps for itself.
fn export_name(title: &str) -> String {
    let mut name = safe_name(title);
    let mut end = name.len().min(EXPORT_NAME_MAX);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name.truncate(end);
    name.truncate(name.trim_end().len());
    let upper = name.to_ascii_uppercase();
    let numbered = upper.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && upper.ends_with(|c: char| c.is_ascii_digit());
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str()) {
        name.push('_');
    }
    name
}

/// The address of the exported file `to`, as written in the file `from`.
fn relative_link(from: &[String], to: &[String]) -> String {
    let folder = &from[..from.len() - 1];
    let common = folder
        .iter()
        .zip(&to[..to.len() - 1])
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts = vec![".."; folder.len() - common];
    parts.extend(to[common..].iter().map(String::as_str));
    // Names only hold letters, digits, spaces, « - » and « _ » (and « .. » to go up).
    format!("{}.md", parts.join("/").replace(' ', "%20"))
}

/// One page's file in the export of the whole space: unlike `page_to_markdown`, its links
/// lead to the exported files, a database keeps the rows its filter hides, and a project
/// keeps its status, state of play and steps.
fn exported_markdown(page: &Page, path: &[String], paths: &[(&Page, Vec<String>)]) -> String {
    let icon = if page.icon.is_empty() {
        String::new()
    } else {
        format!("{} ", page.icon)
    };
    let mut out = format!("# {icon}{}\n\n", page.display_title());
    if let Some(pr) = &page.project {
        project_export(pr, &mut out);
    }
    out.push_str(&blocks_with_links(
        &page.blocks,
        &|id| {
            let (target, to) = paths.iter().find(|(p, _)| p.id == id)?;
            Some((target.display_title(), relative_link(path, to)))
        },
        true,
    ));
    if let Some(db) = &page.database {
        // The view's order first, then what its filter hides.
        let mut rows = db.visible_rows();
        let shown: HashSet<usize> = rows.iter().copied().collect();
        rows.extend((0..db.rows.len()).filter(|i| !shown.contains(i)));
        database_to_markdown(db, &rows, &mut out);
    }
    out
}

/// A project's own content, for the person: no ids, nothing meant for the AIs.
fn project_export(pr: &crate::project::Project, out: &mut String) {
    use crate::project::StepStatus;
    out.push_str(&crate::trf!(
        "Statut du projet : {}\n\n",
        "Project status: {}\n\n",
        pr.status.label()
    ));
    if !pr.summary.trim().is_empty() {
        out.push_str(crate::tr!("## État des lieux\n\n", "## Current state\n\n"));
        out.push_str(pr.summary.trim());
        out.push_str("\n\n");
    }
    if !pr.steps.is_empty() {
        out.push_str(crate::tr!("## Étapes\n\n", "## Steps\n\n"));
        for s in &pr.steps {
            let (mark, note) = match s.status {
                StepStatus::Done => ("x", String::new()),
                StepStatus::Doing => (" ", format!(" ({})", s.status.label())),
                StepStatus::Todo => (" ", String::new()),
            };
            out.push_str(&format!("- [{mark}] {}{note}\n", s.title));
        }
        out.push('\n');
    }
    out.push_str("## Notes\n\n");
}

/// A live block in Markdown: its name in italics, its content being Orchestra's and not the
/// page's.
fn live_label(b: &Block) -> String {
    match b.live() {
        Some(k) => format!("_{} : {}_", crate::tr!("Bloc vivant", "Live block"), k.label()),
        None => format!("_{}_", crate::tr!("Bloc vivant", "Live block")),
    }
}

fn table_to_markdown(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return String::new();
    }
    let row = |cells: &[String]| {
        let mut line = String::from("|");
        for i in 0..columns {
            let cell = cells.get(i).map(String::as_str).unwrap_or("");
            line.push_str(&format!(" {cell} |"));
        }
        line
    };
    let mut out = row(&rows[0]);
    out.push('\n');
    out.push('|');
    for _ in 0..columns {
        out.push_str(" --- |");
    }
    for cells in &rows[1..] {
        out.push('\n');
        out.push_str(&row(cells));
    }
    out
}

/// Turn Markdown text into a page (headings, lists, tasks, quotes, code, tables, dividers).
/// Any AI's Markdown goes through `richtext` first, so odd habits (tables, nested lists,
/// HTML tags, `+` bullets, `1)` numbering…) still give clean blocks.
pub fn page_from_markdown(md: &str, fallback_title: &str) -> Page {
    use crate::richtext::{RBlock, clean, parse};
    let mut page = Page::new(fallback_title, None);
    page.blocks.clear();
    let mut title_taken = false;
    for rb in parse(&clean(&crate::highlight::hide_tags(md), 200_000)) {
        let mut block = match rb {
            RBlock::Heading(1, mut t) if !title_taken => {
                crate::highlight::drop_tags(&mut t);
                page.title = t;
                title_taken = true;
                continue;
            }
            RBlock::Heading(1 | 2, t) => Block::new(BlockKind::Heading1, t),
            RBlock::Heading(3, t) => Block::new(BlockKind::Heading2, t),
            RBlock::Heading(_, t) => Block::new(BlockKind::Heading3, t),
            RBlock::Para(t) => Block::new(BlockKind::Paragraph, t),
            RBlock::Bullet { indent, text } => {
                indented(Block::new(BlockKind::Bullet, text), indent)
            }
            RBlock::Numbered { indent, text, .. } => {
                indented(Block::new(BlockKind::Numbered, text), indent)
            }
            RBlock::Todo { indent, done, text } => {
                let mut b = indented(Block::new(BlockKind::Todo, text), indent);
                b.checked = done;
                b
            }
            RBlock::Quote(t) => Block::new(BlockKind::Quote, t),
            RBlock::Code { code, .. } => Block::new(BlockKind::Code, code),
            RBlock::Table(rows) => {
                let mut block = Block::new_table();
                block.table = rows;
                block
            }
            RBlock::Rule => Block::new(BlockKind::Divider, ""),
        };
        block.take_tags();
        block.table.iter_mut().flatten().for_each(crate::highlight::drop_tags);
        page.blocks.push(block);
    }
    if page.blocks.is_empty() {
        page.blocks.push(Block::new(BlockKind::Paragraph, ""));
    }
    page
}

fn indented(mut b: Block, indent: u8) -> Block {
    b.indent = indent.min(3);
    b
}

/// Turn raw Markdown left in a page's blocks (tables written line by line, `**` headings,
/// pasted lists…) back into proper blocks. Sub-page links and live blocks are kept as they are.
/// Returns how many blocks the page has afterwards.
pub fn reformat_page(page: &mut Page) -> usize {
    let t = crate::model::now_ms();
    let old = std::mem::take(&mut page.blocks);
    let mut out: Vec<Block> = vec![];
    let mut run: Vec<Block> = vec![];
    let flush = |run: &mut Vec<Block>, out: &mut Vec<Block>| {
        if run.is_empty() {
            return;
        }
        // Rebuild the Markdown of the run; table lines stay on adjacent lines.
        let tmp = Page {
            blocks: std::mem::take(run),
            ..Page::new("_", None)
        };
        let md = page_to_markdown(&Workspace::default(), &tmp);
        let mut joined = String::new();
        let lines: Vec<&str> = md.lines().collect();
        for (k, l) in lines.iter().enumerate() {
            joined.push_str(l);
            joined.push('\n');
            let table = |x: &str| x.trim_start().starts_with('|');
            if l.trim().is_empty()
                && k > 0
                && k + 1 < lines.len()
                && table(lines[k - 1])
                && table(lines[k + 1])
            {
                joined.pop();
                joined.pop();
                joined.push('\n');
            }
        }
        let p = page_from_markdown(&joined, "_");
        out.extend(
            p.blocks
                .into_iter()
                .filter(|b| !(b.kind == BlockKind::Paragraph && b.text.is_empty())),
        );
    };
    for b in old.iter().cloned() {
        if matches!(b.kind, BlockKind::PageLink | BlockKind::Live) {
            flush(&mut run, &mut out);
            out.push(b);
        } else {
            run.push(b);
        }
    }
    flush(&mut run, &mut out);
    for b in &old {
        if !out.iter().any(|n| n.id == b.id) {
            page.deleted_blocks.insert(b.id.clone(), t);
        }
    }
    if out.is_empty() {
        out.push(Block::new(BlockKind::Paragraph, ""));
    }
    page.blocks = out;
    page.touch();
    page.blocks.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program started while the lock is held has the lock's file open too until it runs
    /// for good (fork, then exec): the lock is free as soon as it is dropped all the same.
    #[test]
    fn the_workspace_lock_is_given_back_even_when_its_file_is_open_elsewhere() {
        test_data_dir();
        let space = "verrou-ouvert-ailleurs";
        let held = lock_workspace_in(space);
        // What the started program has: the same open file, as `try_clone` gives.
        let elsewhere = held.0.as_ref().unwrap().try_clone().unwrap();
        let path = crate::space::dir_of(space).join("workspace.json.lock");
        let other = fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(other.try_lock().is_err(), "held");
        drop(held);
        assert!(other.try_lock().is_ok(), "given back");
        drop(elsewhere);
    }

    /// Two windows started from the same settings: each keeps its own change, and takes the
    /// other's, down to the fields of a group.
    #[test]
    fn settings_changed_in_two_windows_are_merged() {
        let mut base = crate::model::Settings::default();
        base.collab.author = "Alice".into();
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        ours.theme = "dark".into();
        ours.collab.server_on = true;
        ours.last_page = "p-ours".into();
        theirs.language = "en".into();
        theirs.collab.author = String::new();
        theirs.last_page = "p-theirs".into();
        let merged = merge_settings(&base, &ours, &theirs);
        assert_eq!((merged.theme.as_str(), merged.language.as_str()), ("dark", "en"));
        assert!(merged.collab.server_on);
        assert_eq!(merged.collab.author, "", "emptied there");
        assert_eq!(merged.last_page, "p-ours", "the space shown's own");
        // Changed on both sides: this window's, the last to write.
        theirs.theme = "light".into();
        assert_eq!(merge_settings(&base, &ours, &theirs).theme, "dark");
    }

    /// Windows of other spaces keeping settings while « Mon espace » is being written: no
    /// setting and no page is lost.
    #[test]
    fn settings_and_pages_written_at_once_are_all_kept() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        fs::write(&path, serde_json::to_string(&Workspace::default()).unwrap()).unwrap();
        let base = load_from(&path).settings;
        std::thread::scope(|s| {
            s.spawn(|| {
                for n in 0..20 {
                    let _lock = lock_file(&path);
                    let mut ws = load_from(&path);
                    ws.create_page(&format!("Page {n}"), None);
                    write_atomic(&path, serde_json::to_string(&ws).unwrap().as_bytes()).unwrap();
                }
            });
            let keep = |change: fn(&mut crate::model::Settings, usize)| {
                let (mut base, path) = (base.clone(), &path);
                s.spawn(move || {
                    for n in 0..20 {
                        let mut ours = base.clone();
                        change(&mut ours, n);
                        base = keep_personal_in(path, &base, &ours).unwrap();
                    }
                });
            };
            keep(|s, n| s.workspace_name = format!("Nom {n}"));
            keep(|s, n| s.collab.author = format!("Auteur {n}"));
        });
        let ws = load_from(&path);
        assert_eq!(ws.pages.len(), 20);
        assert_eq!(ws.settings.workspace_name, "Nom 19");
        assert_eq!(ws.settings.collab.author, "Auteur 19");
        fs::remove_dir_all(&dir).unwrap();
    }

    fn export_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "orchestra-export-{}",
            uuid::Uuid::new_v4().simple()
        ))
    }

    /// A missing file is a first launch; one that isn't a workspace, or isn't text, is
    /// unreadable with its cause, and asking leaves it as it was, with no copy beside it.
    #[test]
    fn an_unreadable_workspace_file_gives_its_cause_and_stays_untouched() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        assert_eq!(unreadable(&path), None);
        fs::write(&path, serde_json::to_string(&Workspace::default()).unwrap()).unwrap();
        assert_eq!(unreadable(&path), None);
        fs::write(&path, "{\"pages\": [").unwrap();
        let cause = unreadable(&path).expect("unreadable");
        assert!(cause.contains("line 1"), "{cause}");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(unreadable(&path).is_some());
        assert_eq!(fs::read(&path).unwrap(), [0xff, 0xfe, 0x00]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The project folders of a workspace file are read without writing anything beside it.
    #[test]
    fn project_folders_are_read_without_a_backup() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        assert!(project_folders_in(&path).is_empty());
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-v0.8.6.json"),
            &path,
        )
        .unwrap();
        assert_eq!(
            project_folders_in(&path),
            [PathBuf::from("/Users/exemple/Code/projet-exemple")]
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The starter read in place of an unreadable file is never saved over it: refused
    /// while the file is there, the file left as it was; allowed once it is gone. A starter
    /// of a first launch (no file) is saved as usual.
    #[test]
    fn a_stand_in_is_never_saved_over_the_unreadable_file() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let first = load_from(&path);
        assert!(!first.stand_in);
        assert!(refuse_stand_in(&first, &path).is_ok());
        fs::write(&path, "{\"pages\": [").unwrap();
        let ws = load_from(&path);
        assert!(ws.stand_in);
        assert!(
            !ws.pages.is_empty(),
            "the welcome pages are there to be shown"
        );
        let err = refuse_stand_in(&ws, &path).expect_err("refused");
        assert!(err.to_string().contains("workspace.json"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"pages\": [");
        // Never written, so never read back as one.
        let text = serde_json::to_string(&ws).unwrap();
        assert!(!serde_json::from_str::<Workspace>(&text).unwrap().stand_in);
        fs::remove_file(&path).unwrap();
        assert!(refuse_stand_in(&ws, &path).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Reading the same unreadable file again keeps one copy of it, not one per read; a
    /// different content gets a copy of its own, and a copy already there for an earlier
    /// content is still found when that content comes back.
    #[test]
    fn an_unreadable_file_is_set_aside_once_per_content() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let copies = || {
            let mut v: Vec<Vec<u8>> = aside_copies(&path)
                .iter()
                .map(|p| fs::read(p).unwrap())
                .collect();
            v.sort();
            v
        };
        fs::write(&path, "{\"pages\": [").unwrap();
        let first = keep_aside(&path);
        for _ in 0..3 {
            assert!(load_from(&path).stand_in);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(keep_aside(&path), first);
        assert_eq!(copies(), vec![b"{\"pages\": [".to_vec()]);
        // Same length, other bytes: a copy of its own.
        fs::write(&path, "{\"pages\": {").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = keep_aside(&path);
        assert_ne!(second, first);
        assert!(load_from(&path).stand_in);
        assert_eq!(copies().len(), 2);
        // The first content back: its copy is found again.
        fs::write(&path, "{\"pages\": [").unwrap();
        assert_eq!(keep_aside(&path), first);
        assert_eq!(copies().len(), 2);
        // The copies are in recuperation/, and only the file and that folder are beside.
        assert!(
            first.starts_with(dir.join("recuperation")),
            "{}",
            first.display()
        );
        assert_eq!(fs::read_dir(dir.join("recuperation")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The copies an earlier version kept right beside the file move into recuperation/
    /// at the next unreadable read, with their names, and still count as copies there.
    #[test]
    fn older_copies_beside_the_file_move_into_recuperation() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let old = dir.join("workspace.json.illisible-1000");
        fs::write(&old, "{\"pages\": [").unwrap();
        fs::write(&path, "{\"pages\": [").unwrap();
        let kept = keep_aside(&path);
        assert_eq!(kept, dir.join("recuperation/workspace.json.illisible-1000"));
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(&kept).unwrap(), "{\"pages\": [");
        assert_eq!(aside_copies(&path), vec![kept]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Copies older than 30 days go, in recuperation/ or still beside the file, except the
    /// most recent, which stays however old; a recent copy, a name without a time and
    /// another file's copy stay. Reading a readable file prunes too.
    #[test]
    fn copies_older_than_thirty_days_go_but_the_latest_stays() {
        let dir = export_dir();
        let rec = dir.join("recuperation");
        fs::create_dir_all(&rec).unwrap();
        let path = dir.join("workspace.json");
        let day = 24 * 60 * 60 * 1000;
        let now = 100 * day;
        let copy = |ms: u64| rec.join(format!("workspace.json.illisible-{ms}"));
        let old_beside = dir.join(format!("workspace.json.illisible-{}", 10 * day));
        let other = rec.join(format!("autre.json.illisible-{}", 10 * day));
        let untimed = rec.join("workspace.json.illisible-sans-date");
        for p in [
            copy(20 * day),
            copy(now - 31 * day),
            copy(now - 29 * day),
            old_beside.clone(),
            other.clone(),
            untimed.clone(),
        ] {
            fs::write(&p, "{").unwrap();
        }
        prune_copies(&path, now);
        assert!(!copy(20 * day).exists());
        assert!(!copy(now - 31 * day).exists());
        assert!(!old_beside.exists());
        assert!(copy(now - 29 * day).exists());
        assert!(other.exists() && untimed.exists());
        // All too old: the latest still stays.
        prune_copies(&path, now + 365 * day);
        assert!(copy(now - 29 * day).exists());
        // A second, newer copy: the older one goes at the next read of a readable file.
        fs::write(copy(now - 25 * day), "{").unwrap();
        write_atomic(&path, b"{\"pages\": []}").unwrap();
        assert!(!load_from(&path).stand_in);
        assert!(!copy(now - 29 * day).exists());
        assert!(copy(now - 25 * day).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// One backup a day, in backups/, of the file as it was at the day's first read or
    /// save; never of a missing or unreadable file, never twice the same day, and only the
    /// seven most recent days stay, other files of the folder left alone.
    #[test]
    fn a_daily_backup_keeps_the_last_seven_days() {
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let backup_dir = dir.join("backups");
        let now: u64 = 1_800_000_000_000;
        let today = crate::auto::local_day(now);
        daily_backup(&path, now);
        assert!(!backup_dir.exists(), "no file, no backup");
        fs::write(&path, "{\"pages\": [").unwrap();
        daily_backup(&path, now);
        assert!(!backup_dir.exists(), "an unreadable file isn't backed up");
        fs::write(&path, "{\"pages\": []}").unwrap();
        daily_backup(&path, now);
        let first = backup_dir.join(format!("workspace-{today}.json"));
        assert_eq!(fs::read_to_string(&first).unwrap(), "{\"pages\": []}");
        assert_eq!(backups(&path), vec![(today.clone(), first.clone())]);
        // The same day again: the morning's copy stays as it was.
        fs::write(&path, "{\"pages\": [], \"x\": 1}").unwrap();
        daily_backup(&path, now + 60_000);
        assert_eq!(fs::read_to_string(&first).unwrap(), "{\"pages\": []}");
        // Eight older days and files that aren't backups: the next day keeps seven days.
        for d in 1..=8 {
            fs::write(
                backup_dir.join(format!("workspace-2026-11-0{d}.json")),
                "{}",
            )
            .unwrap();
        }
        let others = [
            backup_dir.join("workspace-sans-date.json"),
            backup_dir.join("autre-2026-11-01.json"),
            backup_dir.join("notes.txt"),
        ];
        for p in &others {
            fs::write(p, "x").unwrap();
        }
        let tomorrow = now + 24 * 60 * 60 * 1000;
        daily_backup(&path, tomorrow);
        let days: Vec<String> = backups(&path).into_iter().map(|(d, _)| d).collect();
        let next = crate::auto::local_day(tomorrow);
        assert_eq!(
            days,
            [
                "2026-11-04",
                "2026-11-05",
                "2026-11-06",
                "2026-11-07",
                "2026-11-08",
                today.as_str(),
                next.as_str()
            ]
        );
        assert!(others.iter().all(|p| p.exists()));
        assert_eq!(
            fs::read_to_string(backup_dir.join(format!("workspace-{next}.json"))).unwrap(),
            "{\"pages\": [], \"x\": 1}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&first).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        fs::remove_dir_all(&dir).unwrap();
        // Reading a readable file backs it up too.
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        write_atomic(&path, b"{\"pages\": []}").unwrap();
        assert!(!load_from(&path).stand_in);
        assert_eq!(backups(&path).len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The copies offered for a restoration are the daily backups and the copies in
    /// recuperation/, newest first, each with its pages or why it can't be read. Restoring
    /// keeps the file as it was first, as a copy offered in turn; an unreadable copy is
    /// refused and touches nothing.
    #[test]
    fn a_saved_copy_is_restored_after_keeping_the_file_aside() {
        let dir = export_dir();
        let rec = dir.join("recuperation");
        let backup_dir = dir.join("backups");
        fs::create_dir_all(&rec).unwrap();
        fs::create_dir_all(&backup_dir).unwrap();
        let path = dir.join("workspace.json");
        let with_pages = |titles: &[&str]| {
            let mut ws = Workspace::default();
            for t in titles {
                ws.pages.push(Page::new(*t, None));
            }
            serde_json::to_string(&ws).unwrap()
        };
        let now = crate::model::now_ms();
        let (today, older) = (
            with_pages(&["Aujourd'hui"]),
            with_pages(&["Hier", "Avant-hier"]),
        );
        fs::write(&path, &today).unwrap();
        let daily = backup_dir.join("workspace-2026-11-30.json");
        fs::write(&daily, &older).unwrap();
        let broken = rec.join(format!("workspace.json.illisible-{}", now + 1000));
        fs::write(&broken, "{\"pages\": [").unwrap();
        // Unrelated files of the folders aren't offered.
        fs::write(rec.join("autre.json.illisible-5"), "{}").unwrap();
        fs::write(backup_dir.join("notes.txt"), "x").unwrap();

        let copies = saved_copies(&path);
        assert_eq!(copies.len(), 2, "{copies:?}");
        assert_eq!(copies[0].kind, SavedKind::Unreadable(now + 1000));
        assert!(copies[0].pages.is_err());
        assert_eq!(copies[1].kind, SavedKind::Daily("2026-11-30".into()));
        assert_eq!(copies[1].pages, Ok(2));
        // Written today, it still counts as the day of its name.
        assert!(copies[1].at < now - 24 * 60 * 60 * 1000, "{}", copies[1].at);
        assert_eq!(crate::auto::local_day(copies[1].at), "2026-11-30");

        // An unreadable copy: refused, the file as it was, nothing kept aside.
        assert!(restore(&path, &broken).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), today);
        assert_eq!(saved_copies(&path).len(), 2);

        // The backup: in place of the file, which is kept and offered in turn.
        let kept = restore(&path, &daily).unwrap().expect("the file was there");
        assert_eq!(fs::read_to_string(&path).unwrap(), older);
        assert_eq!(fs::read_to_string(&kept).unwrap(), today);
        assert!(kept.starts_with(&rec), "{}", kept.display());
        assert!(daily.exists(), "the backup stays");
        let copies = saved_copies(&path);
        let before = copies
            .iter()
            .find(|c| matches!(c.kind, SavedKind::BeforeRestore(_)))
            .expect("offered");
        assert_eq!(before.path, kept);
        assert_eq!(before.pages, Ok(1));
        // Undone from the same list.
        restore(&path, &kept).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), today);

        // No file yet: nothing to keep.
        let dir2 = export_dir();
        fs::create_dir_all(&dir2).unwrap();
        let path2 = dir2.join("workspace.json");
        assert_eq!(restore(&path2, &daily).unwrap(), None);
        assert_eq!(fs::read_to_string(&path2).unwrap(), older);
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&dir2).unwrap();
    }

    /// The copies kept before a restoration are pruned after 30 days like the unreadable
    /// ones, the most recent of each kind staying.
    #[test]
    fn copies_kept_before_a_restoration_are_pruned_too() {
        let dir = export_dir();
        let rec = dir.join("recuperation");
        fs::create_dir_all(&rec).unwrap();
        let path = dir.join("workspace.json");
        let day = 24 * 60 * 60 * 1000;
        let now = 100 * day;
        let before = |ms: u64| rec.join(format!("workspace.json.avant-restauration-{ms}"));
        let unreadable = rec.join(format!("workspace.json.illisible-{}", 10 * day));
        for p in [before(10 * day), before(20 * day), unreadable.clone()] {
            fs::write(&p, "{").unwrap();
        }
        prune_copies(&path, now);
        assert!(!before(10 * day).exists());
        assert!(before(20 * day).exists(), "the latest of its kind stays");
        assert!(unreadable.exists(), "the latest of its kind stays");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A file written records the current data format, whatever the workspace was read
    /// with; reading keeps the file's own number (0 for a file from before it existed).
    #[test]
    fn the_workspace_file_records_its_data_format() {
        use crate::model::DATA_FORMAT;
        let old: Workspace = serde_json::from_str("{\"pages\": []}").unwrap();
        assert_eq!(old.data_format, 0);
        let text = serde_json::to_string_pretty(&old).unwrap();
        assert!(
            text.contains(&format!("\"data_format\": {DATA_FORMAT}")),
            "{text}"
        );
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back.data_format, DATA_FORMAT);
        let newer: Workspace =
            serde_json::from_str(&format!("{{\"data_format\": {}}}", DATA_FORMAT + 1)).unwrap();
        assert_eq!(newer.data_format, DATA_FORMAT + 1);
        // Through `load_from`, as the app and the MCP server read it.
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        write_atomic(&path, text.as_bytes()).unwrap();
        assert_eq!(load_from(&path).data_format, DATA_FORMAT);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Where `old` holds a value that `new` lost or changed, with its place in the file. A
    /// field absent from `new` counts as kept when `old` had it empty (null, false, 0, "",
    /// [], {}): this version leaves it out when it writes, and reads it back the same.
    fn lost(old: &serde_json::Value, new: &serde_json::Value, at: &str, out: &mut Vec<String>) {
        use serde_json::Value;
        let empty = |v: &Value| match v {
            Value::Null => true,
            Value::Bool(b) => !b,
            Value::Number(n) => n.as_f64() == Some(0.0),
            Value::String(s) => s.is_empty(),
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
        };
        match (old, new) {
            (Value::Object(o), Value::Object(n)) => {
                for (k, v) in o {
                    match n.get(k) {
                        Some(w) => lost(v, w, &format!("{at}.{k}"), out),
                        None if empty(v) => {}
                        None => out.push(format!("{at}.{k} : {v} a disparu")),
                    }
                }
            }
            (Value::Array(o), Value::Array(n)) if o.len() == n.len() => {
                for (i, (v, w)) in o.iter().zip(n).enumerate() {
                    lost(v, w, &format!("{at}[{i}]"), out);
                }
            }
            (Value::Number(o), Value::Number(n)) if o.as_f64() == n.as_f64() => {}
            _ if old == new => {}
            _ => out.push(format!("{at} : {old} est devenu {new}")),
        }
    }

    /// The workspace files written by published versions (`tests/fixtures/workspace-v*.json`,
    /// each made by that version's own code, see the README beside them) read with this one,
    /// and nothing they hold is lost: every value is still there, unchanged, in what this
    /// version writes back. A page, a block or a step this version couldn't read would
    /// otherwise vanish without a word (`lenient`) at the next save.
    #[test]
    fn a_workspace_written_by_a_published_version_reads_whole() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut files: Vec<PathBuf> = fs::read_dir(&fixtures)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("workspace-v") && n.ends_with(".json"))
            })
            .collect();
        files.sort();
        assert!(
            files.iter().any(|p| p.ends_with("workspace-v0.8.6.json")),
            "{files:?}"
        );
        for file in &files {
            let text = fs::read_to_string(file).unwrap();
            // Through `load_from`, as the app and the MCP server read it.
            let dir = export_dir();
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("workspace.json");
            write_atomic(&path, text.as_bytes()).unwrap();
            assert_eq!(unreadable(&path), None, "{}", file.display());
            let ws = load_from(&path);
            assert!(!ws.stand_in, "{}", file.display());
            let old: serde_json::Value = serde_json::from_str(&text).unwrap();
            // As text, like `save` writes it (a `to_value` would widen an f32 such as 1.1).
            let new: serde_json::Value =
                serde_json::from_str(&serde_json::to_string_pretty(&ws).unwrap()).unwrap();
            let mut gone = vec![];
            lost(&old, &new, "", &mut gone);
            assert!(gone.is_empty(), "{} : {gone:#?}", file.display());
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// The file of v0.8.6 as this version sees it: what the window and the AIs rely on.
    #[test]
    fn the_v0_8_6_workspace_keeps_its_projects_pages_and_history() {
        use crate::project::{ProjectStatus, StepStatus};
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-v0.8.6.json");
        fs::copy(&fixture, &path).unwrap();
        let ws = load_from(&path);
        assert_eq!(ws.data_format, 0, "written before the format was recorded");
        assert_eq!(ws.pages.len(), 7);

        let pr = ws.page("e2c6612da49e").unwrap().project.as_ref().unwrap();
        assert_eq!(pr.status, ProjectStatus::Paused);
        assert_eq!(pr.folder, "/Users/exemple/Code/projet-exemple");
        let status: Vec<_> = pr.steps.iter().map(|s| s.status).collect();
        assert_eq!(
            status,
            [
                StepStatus::Done,
                StepStatus::Doing,
                StepStatus::Todo,
                StepStatus::Todo
            ]
        );
        assert_eq!(pr.steps[1].due, "2026-12-31");
        assert_eq!(pr.steps[1].description, "Liste triée par date.");
        assert_eq!(pr.decisions.len(), 1);
        assert_eq!(pr.sessions.len(), 1);
        assert!(pr.summary.contains("Accès au serveur de test"));

        let notes = ws.page("d518efc78004").unwrap();
        assert_eq!(notes.parent.as_deref(), Some("e2c6612da49e"));
        assert!(notes.favorite);
        assert_eq!(notes.blocks.len(), 13);
        assert_eq!(notes.comments.len(), 1);
        let db = ws.page("004e7eb8ac88").unwrap().database.as_ref().unwrap();
        assert_eq!(db.columns.len(), 5);
        assert_eq!(db.rows.len(), 2);
        assert!(ws.page("b8269526c483").unwrap().trashed);

        assert!(ws.settings.dark);
        assert_eq!(ws.settings.language, "fr");
        assert_eq!(ws.settings.ai_off, ["vibe"]);
        assert_eq!(ws.settings.active_tab, 1);
        assert_eq!(ws.inbox.len(), 1);
        assert_eq!(ws.inbox[0].kind, "question");
        assert_eq!(ws.runs.len(), 1);
        assert_eq!(ws.step_results.len(), 1);
        assert_eq!(ws.step_results[0].served, "claude-sonnet-5-5");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The file of v0.10.0, from before « À traiter », « Terminées » and the debates in « Demander
    /// à l'IA »: what these screens now read, its messages sorted once and none lost.
    #[test]
    fn the_v0_10_0_workspace_keeps_its_messages_debates_tasks_and_members() {
        use crate::attention::{Live, Rule, Why};
        use crate::project::StepStatus;
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-v0.10.0.json");
        fs::copy(&fixture, &path).unwrap();
        let mut ws = load_from(&path);
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!((ws.inbox.len(), ws.debates.len(), ws.chat.len()), (14, 4, 2));
        // As the app does at its start: an error already read was dealt with.
        assert!(ws.sort_former_inbox() && !ws.sort_former_inbox());
        assert_eq!(ws.tell_debates(), 1);
        assert_eq!(ws.inbox.len(), 15);
        let live = Live::default();
        let waiting = Rule::new(&ws, &live).waiting(&ws.inbox);
        let count = |why: Why| waiting.iter().filter(|(_, w)| *w == why).count();
        assert_eq!(count(Why::Question), 3);
        let others = (count(Why::Failure), count(Why::Merge), count(Why::Debate));
        assert_eq!((others, waiting.len()), ((1, 1, 1), 6));

        let pr = ws.find_project("Boutique").unwrap().project.as_ref().unwrap();
        let names: Vec<_> = pr.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Alex", "Sam", "Claude"]);
        assert_eq!(pr.steps.len(), 6);
        // Finished before its day was kept: dated by its last change.
        let done: Vec<_> = pr.steps.iter().filter(|s| s.status == StepStatus::Done).collect();
        assert_eq!(done.len(), 3);
        assert!(done.iter().all(|s| s.finished_at() == Some(s.updated)));
        // The list of the debates was the last screen: it reopens.
        assert_eq!(ws.settings.last_screen, "debates");
    }

    /// An anonymized copy of a real data folder (`tests/fixtures/workspace-reel.json` and
    /// `espaces-reel.json`: texts, names and paths replaced, every kind of page, block,
    /// project, step, run and setting the real files hold kept): every project, step, page,
    /// database and space reads, and nothing is lost when this version writes it back. A
    /// renamed or retyped field would otherwise drop a page or a step without a word
    /// (`lenient`) at the next save.
    #[test]
    fn a_real_workspace_reads_whole() {
        use crate::project::{ProjectStatus, StepStatus};
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let text = fs::read_to_string(fixtures.join("workspace-reel.json")).unwrap();
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        write_atomic(&path, text.as_bytes()).unwrap();
        assert_eq!(unreadable(&path), None);
        let ws = load_from(&path);
        assert!(!ws.stand_in);

        // Pages: every one read, in their tree, with their blocks.
        assert_eq!(ws.pages.len(), 13);
        assert_eq!(ws.pages.iter().filter(|p| p.trashed).count(), 1);
        assert_eq!(ws.pages.iter().map(|p| p.blocks.len()).sum::<usize>(), 29);
        let kinds: HashSet<_> = ws
            .pages
            .iter()
            .flat_map(|p| &p.blocks)
            .map(|b| format!("{:?}", b.kind))
            .collect();
        assert_eq!(kinds.len(), 14, "{kinds:?}");
        assert_eq!(ws.pages.iter().filter(|p| p.source.is_some()).count(), 3);
        let doc = ws.page("202e948fb670").unwrap();
        assert_eq!(doc.parent.as_deref(), Some("0f853032fcf3"));
        assert!(doc.source.as_ref().unwrap().conflict);

        // Projects and their steps, decisions and sessions.
        let projects: Vec<_> = ws.pages.iter().filter_map(|p| p.project.as_ref()).collect();
        assert_eq!(projects.len(), 3);
        assert_eq!(projects.iter().map(|p| p.steps.len()).sum::<usize>(), 9);
        let pr = ws.page("a6938e6c6766").unwrap().project.as_ref().unwrap();
        assert_eq!(pr.status, ProjectStatus::Active);
        assert_eq!(pr.lessons_page, "1a2566b49025");
        assert_eq!(pr.decisions.len(), 2);
        assert_eq!(pr.sessions.len(), 1);
        assert_eq!(pr.deleted_steps.len(), 4);
        assert_eq!(pr.steps[1].status, StepStatus::Doing);
        assert!(pr.steps[1].held_by.ends_with("#claude-code"));
        let paused = ws.page("5f0c2e8a9d13").unwrap().project.as_ref().unwrap();
        assert_eq!(paused.status, ProjectStatus::Paused);
        assert!(
            ws.page("37d784c71f27")
                .unwrap()
                .project
                .as_ref()
                .unwrap()
                .shared
        );

        // Databases.
        let dbs: Vec<_> = ws
            .pages
            .iter()
            .filter_map(|p| p.database.as_ref())
            .collect();
        assert_eq!(dbs.len(), 2);
        assert_eq!(dbs.iter().map(|d| d.columns.len()).sum::<usize>(), 6);
        assert_eq!(dbs.iter().map(|d| d.rows.len()).sum::<usize>(), 3);

        // What isn't a page.
        assert_eq!(ws.deleted.len(), 3);
        assert_eq!(ws.inbox.len(), 4);
        assert_eq!(ws.runs.len(), 8);
        assert_eq!(ws.step_results.len(), 4);
        assert_eq!(ws.settings.orch.reports_page, "193ec3d69f1b");

        // Nothing lost when written back, as `save` writes it.
        let old: serde_json::Value = serde_json::from_str(&text).unwrap();
        let new: serde_json::Value =
            serde_json::from_str(&serde_json::to_string_pretty(&ws).unwrap()).unwrap();
        let mut gone = vec![];
        lost(&old, &new, "", &mut gone);
        assert!(gone.is_empty(), "{gone:#?}");
        fs::remove_dir_all(&dir).unwrap();

        // Spaces: their list is a file of its own, beside workspace.json.
        let text = fs::read_to_string(fixtures.join("espaces-reel.json")).unwrap();
        let spaces: crate::space::Spaces = serde_json::from_str(&text).unwrap();
        assert_eq!(spaces.active, crate::space::LOCAL);
        let ids: Vec<_> = spaces.spaces.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, [crate::space::LOCAL, "3dd9928026d1"]);
        let old: serde_json::Value = serde_json::from_str(&text).unwrap();
        let new = serde_json::to_value(&spaces).unwrap();
        let mut gone = vec![];
        lost(&old, &new, "", &mut gone);
        assert!(gone.is_empty(), "{gone:#?}");
    }

    #[test]
    fn export_keeps_every_page_under_its_parent_with_working_links() {
        let mut ws = Workspace::default();
        let a = ws.create_page("Mes cours", None);
        let b = ws.create_page("Chapitre un", Some(a.clone()));
        let c = ws.create_page("Mes cours", None);
        // Same name as « Mes cours » on macOS and Windows.
        ws.create_page("mes COURS", None);
        // A link going up, and one to a page of another folder with a doubled name.
        for target in [&a, &c] {
            let mut link = Block::new(BlockKind::PageLink, "");
            link.extra = target.clone();
            ws.page_mut(&b).unwrap().blocks.push(link);
        }
        let gone = ws.create_page("Jetée", None);
        ws.set_trashed(&gone, true);

        let dir = export_dir();
        let done = export_all(&ws, &dir).unwrap();
        assert_eq!((done.pages, &done.dir), (4, &dir));
        let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap();
        assert!(read("Mes cours.md").contains("[Chapitre un](Mes%20cours/Chapitre%20un.md)"));
        let child = read("Mes cours/Chapitre un.md");
        assert!(child.contains("[Mes cours](../Mes%20cours.md)"), "{child}");
        assert!(
            child.contains("[Mes cours](../Mes%20cours%202.md)"),
            "{child}"
        );
        assert!(read("Mes cours 2.md").starts_with("# Mes cours\n"));
        assert!(read("mes COURS 3.md").starts_with("# mes COURS\n"));
        assert!(!dir.join("Jetée.md").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_never_overwrites_and_goes_into_a_new_folder() {
        let mut ws = Workspace::default();
        ws.create_page("README", None);
        let dir = export_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".DS_Store"), "").unwrap();
        assert_eq!(export_all(&ws, &dir).unwrap().dir, dir);
        fs::write(dir.join("README.md"), "à la personne").unwrap();
        assert_eq!(export_all(&ws, &dir).unwrap().dir, dir.join("Orchestra"));
        assert_eq!(export_all(&ws, &dir).unwrap().dir, dir.join("Orchestra 2"));
        assert_eq!(
            fs::read_to_string(dir.join("README.md")).unwrap(),
            "à la personne"
        );
        assert!(dir.join("Orchestra 2/README.md").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_survives_long_titles_reserved_names_and_parent_loops() {
        let mut ws = Workspace::default();
        let long = "é".repeat(400);
        let a = ws.create_page(&long, None);
        let b = ws.create_page(&long, Some(a.clone()));
        ws.create_page("con", None);
        ws.create_page("COM1", None);
        // Each the parent of the other, as two merged moves can leave them.
        ws.page_mut(&a).unwrap().parent = Some(b);
        let dir = export_dir();
        assert_eq!(export_all(&ws, &dir).unwrap().pages, 4);
        assert!(dir.join("con_.md").exists() && dir.join("COM1_.md").exists());
        let short = "é".repeat(EXPORT_NAME_MAX / 2);
        assert!(dir.join(format!("{short}.md")).exists());
        assert!(dir.join(&short).join(format!("{short}.md")).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_keeps_a_projects_steps_and_the_rows_a_filter_hides() {
        use crate::project::{Project, StepStatus};
        let mut ws = Workspace::default();
        let id = ws.create_page("Projet", None);
        let mut pr = Project {
            summary: "- Presque fini".into(),
            ..Default::default()
        };
        pr.add_step("Doc : écrire", "moi");
        pr.add_step("Tests : lancer", "moi");
        pr.steps[0].status = StepStatus::Done;
        let mut db = crate::model::Database::new_default();
        db.filter = "introuvable".into();
        let col = db.columns[0].id.clone();
        db.rows[0]
            .cells
            .insert(col, "deux\nlignes | une barre".into());
        let page = ws.page_mut(&id).unwrap();
        page.project = Some(pr);
        page.database = Some(db);

        let dir = export_dir();
        export_all(&ws, &dir).unwrap();
        let md = fs::read_to_string(dir.join("Projet.md")).unwrap();
        assert!(md.contains("- Presque fini"), "{md}");
        assert!(
            md.contains("- [x] Doc : écrire\n- [ ] Tests : lancer\n"),
            "{md}"
        );
        assert!(md.contains("| deux lignes \\| une barre |"), "{md}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn concurrent_atomic_writes_never_mix_or_leave_temp_files() {
        let dir =
            std::env::temp_dir().join(format!("orchestra-store-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        let a = "a".repeat(200_000);
        let b = "b".repeat(300_000);
        std::thread::scope(|s| {
            for i in 0..8 {
                let (path, body) = (&path, if i % 2 == 0 { &a } else { &b });
                s.spawn(move || {
                    for _ in 0..10 {
                        write_atomic(path, body.as_bytes()).unwrap();
                    }
                });
            }
        });
        let got = fs::read_to_string(&path).unwrap();
        assert!(got == a || got == b, "file mixes two writes");
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("workspace.json")]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The workspace file, rewritten over an older one readable by all, ends up readable by
    /// its owner only; no temporary file is left.
    #[cfg(unix)]
    #[test]
    fn written_files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("orchestra-mode-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.json");
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write_atomic(&path, b"{\"pages\":[]}").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"pages\":[]}");
        // A brand-new file too.
        let other = dir.join("claude-usage.json");
        write_atomic(&other, b"[]").unwrap();
        assert_eq!(
            fs::metadata(&other).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            2,
            "no temporary file left"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn raw_table_lines_become_one_block() {
        let mut p = Page::new("x", None);
        p.blocks = vec![
            Block::new(BlockKind::Paragraph, "| A | B |"),
            Block::new(BlockKind::Paragraph, "|---|---|"),
            Block::new(BlockKind::Paragraph, "| 1 | 2 |"),
            Block::new(BlockKind::Paragraph, "**Fait** : tout"),
        ];
        reformat_page(&mut p);
        assert_eq!(p.blocks.len(), 2);
        assert_eq!(p.blocks[0].kind, BlockKind::Table);
        assert_eq!(p.blocks[0].table, [["A", "B"], ["1", "2"]]);
        assert_eq!(p.deleted_blocks.len(), 4);
    }

    #[test]
    fn live_block_keeps_its_kind_through_saving() {
        use crate::model::LiveKind;
        let b = Block::new_live(LiveKind::Steps);
        let json = serde_json::to_string(&b).unwrap();
        assert!(json.contains("\"kind\":\"live\""));
        let back: Block = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, BlockKind::Live);
        assert_eq!(back.live(), Some(LiveKind::Steps));
        // A kind from a newer Orchestra: kept by name, shown as unknown.
        let newer = json.replace("\"steps\"", "\"later\"");
        let back: Block = serde_json::from_str(&newer).unwrap();
        assert_eq!(back.live(), None);
        assert_eq!(back.extra, "later");
        assert!(serde_json::to_string(&back).unwrap().contains("\"later\""));
        // Only a live block has a live kind.
        let mut text = Block::new(BlockKind::Paragraph, "");
        text.extra = "steps".into();
        assert_eq!(text.live(), None);
    }

    #[test]
    fn a_project_page_gets_its_live_blocks_once() {
        use crate::model::LiveKind;
        let mut ws = Workspace::default();
        let id = ws.create_project("P", "");
        let p = ws.page_mut(&id).unwrap();
        assert!(p.seed_live_blocks());
        // The state of play, then the steps, then the activity, at the top of the text.
        assert_eq!(p.blocks[0].live(), Some(LiveKind::Summary));
        assert_eq!(p.blocks[0].id, p.live_block_id(LiveKind::Summary));
        assert_eq!(p.blocks[1].live(), Some(LiveKind::Steps));
        assert_eq!(p.blocks[1].id, format!("steps-{id}"));
        assert_eq!(p.blocks[2].live(), Some(LiveKind::Activity));
        assert_eq!(p.blocks[2].id, format!("activity-{id}"));
        // Already there: not added again.
        assert!(!p.seed_live_blocks());
        assert_eq!(p.blocks.len(), 4);
        // Deleted by the person: not put back.
        let b = p.blocks.remove(1);
        p.deleted_blocks.insert(b.id, 1);
        assert!(!p.seed_live_blocks());
        assert!(!p.has_live(LiveKind::Steps));
        assert!(p.has_live(LiveKind::Summary));
        // Not on a page that isn't a project.
        let mut page = Page::new("x", None);
        assert!(!page.seed_live_blocks());
        assert!(page.blocks.iter().all(|b| b.kind != BlockKind::Live));
    }

    /// A page that already shows its steps (put there before the state of play was a live
    /// block) gets the state of play above them, and a block moved by the person stays put.
    #[test]
    fn the_state_of_play_comes_above_the_steps_already_there() {
        use crate::model::LiveKind;
        let mut ws = Workspace::default();
        let id = ws.create_project("P", "");
        let p = ws.page_mut(&id).unwrap();
        let mut steps = Block::new_live(LiveKind::Steps);
        steps.id = p.live_block_id(LiveKind::Steps);
        p.blocks.push(steps);
        // The steps under the text: the state of play goes at the top, the steps stay, and
        // the activity comes right under them.
        assert!(p.seed_live_blocks());
        assert_eq!(p.blocks[0].live(), Some(LiveKind::Summary));
        let n = p.blocks.len();
        assert_eq!(p.blocks[n - 2].live(), Some(LiveKind::Steps));
        assert_eq!(p.blocks[n - 1].live(), Some(LiveKind::Activity));
        assert_eq!(p.blocks.iter().filter(|b| b.kind == BlockKind::Live).count(), 3);
    }

    /// The versions block goes right under the blocks put there by themselves, once, and is
    /// not put back once the person deleted it.
    #[test]
    fn the_versions_block_comes_under_the_seeded_ones() {
        use crate::model::LiveKind;
        let mut ws = Workspace::default();
        let id = ws.create_project("P", "");
        let p = ws.page_mut(&id).unwrap();
        // No other live block: at the top of the text.
        assert!(p.wants_versions_block());
        assert!(p.seed_versions_block());
        assert_eq!(p.blocks[0].live(), Some(LiveKind::Versions));
        assert_eq!(p.blocks[0].id, format!("versions-{id}"));
        assert!(!p.wants_versions_block());
        assert!(!p.seed_versions_block());
        // Deleted, then the others seeded: they go above, it doesn't come back.
        let b = p.blocks.remove(0);
        p.deleted_blocks.insert(b.id, 1);
        assert!(p.seed_live_blocks());
        assert!(!p.seed_versions_block());
        assert!(!p.has_live(LiveKind::Versions));
        // On a fresh project page: under the state of play, the steps and the activity.
        let id2 = ws.create_project("Q", "");
        let q = ws.page_mut(&id2).unwrap();
        q.seed_live_blocks();
        assert!(q.seed_versions_block());
        assert_eq!(q.blocks[3].live(), Some(LiveKind::Versions));
        assert_eq!(q.blocks.iter().filter(|b| b.kind == BlockKind::Live).count(), 4);
        // Not on a page that isn't a project.
        let mut page = Page::new("x", None);
        assert!(!page.wants_versions_block());
        assert!(!page.seed_versions_block());
    }

    /// The members block is put on a project page by itself only when the project has
    /// members: under the seeded blocks and the versions', once, and not put back once the
    /// person deleted it.
    #[test]
    fn the_members_block_comes_with_the_team() {
        use crate::model::LiveKind;
        let mut ws = Workspace::default();
        let id = ws.create_project("P", "");
        let p = ws.page_mut(&id).unwrap();
        p.seed_live_blocks();
        p.seed_versions_block();
        // No members: no block.
        assert!(!p.seed_members_block());
        assert!(!p.has_live(LiveKind::Members));
        p.project.as_mut().unwrap().members.push(crate::project::ProjectMember {
            id: "k1".into(),
            name: "Alice".into(),
            role: Default::default(),
            ai: String::new(),
        });
        // The page's text after the seeded blocks: the members' block goes above it.
        p.blocks.push(Block::new(BlockKind::Paragraph, "Notes"));
        assert!(p.seed_members_block());
        assert_eq!(p.blocks[4].live(), Some(LiveKind::Members));
        assert_eq!(p.blocks[4].id, format!("members-{id}"));
        assert!(p.blocks[5..].iter().all(|b| b.live().is_none()));
        assert_eq!(p.blocks.last().unwrap().text, "Notes");
        assert!(!p.seed_members_block());
        // Deleted: not put back.
        let b = p.blocks.remove(4);
        p.deleted_blocks.insert(b.id, 1);
        assert!(!p.seed_members_block());
        assert!(!p.has_live(LiveKind::Members));
        assert_eq!(LiveKind::from_name("members"), Some(LiveKind::Members));
        assert_eq!(LiveKind::from_name("pages"), Some(LiveKind::Pages));
        assert!(!LiveKind::SEEDED.contains(&LiveKind::Members));
        assert!(!LiveKind::SEEDED.contains(&LiveKind::Pages));
    }

    #[test]
    fn live_block_exports_its_name_and_survives_reformat() {
        use crate::model::LiveKind;
        let live = Block::new_live(LiveKind::Steps);
        let md = blocks_to_markdown(std::slice::from_ref(&live), &|_| None);
        assert!(md.contains(LiveKind::Steps.label()), "{md}");
        let mut p = Page::new("x", None);
        p.blocks = vec![
            Block::new(BlockKind::Paragraph, "- un"),
            live.clone(),
            Block::new(BlockKind::Paragraph, "- deux"),
        ];
        reformat_page(&mut p);
        assert_eq!(p.blocks.len(), 3);
        assert_eq!(p.blocks[1].id, live.id);
        assert_eq!(p.blocks[1].live(), Some(LiveKind::Steps));
        assert!(!p.deleted_blocks.contains_key(&live.id));
    }

    #[test]
    fn classic_table_exports_as_markdown() {
        let mut p = Page::new("x", None);
        let mut table = Block::new_table();
        table.table = vec![
            vec!["Name".into(), "Status".into()],
            vec!["Alpha".into(), "Done".into()],
        ];
        p.blocks = vec![table];
        let markdown = blocks_to_markdown(&p.blocks, &|_| None);
        assert_eq!(
            markdown,
            "| Name | Status |\n| --- | --- |\n| Alpha | Done |\n\n"
        );
        let parsed = page_from_markdown(&markdown, "x");
        assert_eq!(parsed.blocks[0].kind, BlockKind::Table);
        assert_eq!(parsed.blocks[0].table, p.blocks[0].table);
    }

    #[test]
    fn embedded_database_exports_between_its_neighboring_blocks() {
        let mut before = Block::new(BlockKind::Paragraph, "Before");
        before.id = "before".into();
        let mut embedded = Block::new(BlockKind::Database, "");
        embedded.id = "database".into();
        let mut db = crate::model::Database::new_default();
        let header = format!(
            "| {} |",
            db.columns
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let title = db.columns[0].id.clone();
        db.rows[0].cells.insert(title, "Inline item".into());
        embedded.database = Some(db);
        let after = Block::new(BlockKind::Paragraph, "After");

        let blocks = vec![before, embedded.clone(), after];
        let markdown = blocks_to_markdown(&blocks, &|_| None);
        let before_at = markdown.find("Before").unwrap();
        let table_at = markdown.find(&header).unwrap();
        let row_at = markdown.find("| Inline item |").unwrap();
        let after_at = markdown.find("After").unwrap();
        assert!(before_at < table_at && table_at < row_at && row_at < after_at);

        let stored = serde_json::to_string(&embedded).unwrap();
        let restored: Block = serde_json::from_str(&stored).unwrap();
        assert_eq!(
            restored.database.as_ref().unwrap().row_title(
                &restored.database.as_ref().unwrap().rows[0]
            ),
            "Inline item"
        );
    }
}
