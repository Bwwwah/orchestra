//! Where a session works: its copy of the repository (a git worktree), what becomes of its work
//! (merged, kept, thrown away), the backups of the projects without git, and the copies left over.

use super::*;
use crate::LockOrRecover;
use std::process::Stdio;

pub(super) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let p = crate::sync::shell_path();
    let o = crate::proc::command(crate::sync::which("git", &p).unwrap_or_else(|| "git".into()))
        .args(args)
        .current_dir(dir)
        .env("PATH", &p)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    } else {
        let e = String::from_utf8_lossy(&o.stderr).to_string();
        Err(e
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("hint:"))
            .take(2)
            .collect::<Vec<_>>()
            .join(" "))
    }
}

/// The commit the copy is at; empty without git.
pub fn head_of(worktree: &str) -> String {
    git(Path::new(worktree), &["rev-parse", "HEAD"])
        .map(|h| h.trim().to_string())
        .unwrap_or_default()
}

/// The files of the copy that differ from `commit`, committed or not, new ones included, as
/// paths from its root. None when that can't be told.
pub fn changed_since(worktree: &str, commit: &str) -> Option<Vec<String>> {
    if commit.is_empty() {
        return None;
    }
    let wt = Path::new(worktree);
    // Both names of a renamed file; -z: names as they are, never quoted.
    let diff = git(
        wt,
        &["diff", "--name-only", "--no-renames", "-z", commit, "--"],
    )
    .ok()?;
    let new = git(wt, &["ls-files", "--others", "--exclude-standard", "-z"]).ok()?;
    Some(
        diff.split('\0')
            .chain(new.split('\0'))
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// Where a session works. A copy of the repository on a branch of its own; or, for a
/// project without code that has no git repository, the project's folder itself (`branch`
/// and `base` empty: nothing to merge, discard or commit).
pub struct Copy {
    pub root: String,
    pub worktree: String,
    pub branch: String,
    pub base: String,
}

/// A session that works right in the project's folder (no git repository): its record has
/// no branch.
pub fn in_place(r: &crate::model::RunRecord) -> bool {
    r.branch.is_empty()
}

/// The folder is inside a git repository.
pub fn is_git_repo(folder: &str) -> bool {
    git(&crate::project::normalize_folder(folder), &["rev-parse", "--show-toplevel"]).is_ok()
}

pub(super) fn slug(s: &str) -> String {
    let mut out: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out.trim_matches('-')
        .chars()
        .take(30)
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// The branch the sessions of a project share when they don't work on main: one `dev`
/// that goes on from session to session, instead of a new branch each time.
pub const DEV: &str = "dev";

/// The copies of sessions running now (their folders), kept up to date by the
/// Orchestration page: a copy in this list is never freed under a working AI.
static BUSY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_busy(copies: Vec<String>) {
    *BUSY.lock_or_recover() = copies;
}

fn is_busy(copy: &Path) -> bool {
    BUSY.lock_or_recover().iter().any(|b| Path::new(b) == copy)
}

/// A new worktree of the project's repository. `on_dev`: on the shared branch `dev`
/// (made from HEAD the first time); otherwise, or when `dev` can't be taken (open in the
/// person's folder, or in a copy still in use), on a branch of its own, from HEAD.
///
/// `code`: a code project. One without code (school work, paperwork…) and without a git
/// repository is worked on right in its folder; a code project still needs a repository
/// (its copy is what keeps the person's folder safe).
pub fn make_copy(folder: &str, title: &str, on_dev: bool, code: bool) -> Result<Copy, String> {
    if !code && !is_git_repo(folder) {
        let dir = crate::project::normalize_folder(folder);
        if !dir.is_dir() {
            return Err(crate::tr!(
                "le dossier du projet est introuvable",
                "the project's folder can't be found"
            )
            .into());
        }
        return in_place_copy(&dir, &crate::store::data_dir().join("backups"), title);
    }
    let copies = crate::store::data_dir().join("worktrees");
    if on_dev {
        match dev_copy_in(&copies, folder, title) {
            Ok(c) => return Ok(c),
            Err(e) => {
                eprintln!("orchestra: dev branch not used ({e}), a branch of its own instead")
            }
        }
    }
    make_copy_in(&copies, folder, title, "")
}

/// A new worktree of the project's repository on a branch of its own made from `from`, the
/// branch a step is done on (`Step::branch`): the session's work starts there and goes back
/// there (`RunRecord::into`). A branch only on the remote is taken from `origin/<from>`.
pub fn make_copy_from(folder: &str, title: &str, from: &str) -> Result<Copy, String> {
    let copies = crate::store::data_dir().join("worktrees");
    make_copy_in(&copies, folder, title, from)
}

/// The repositories nested in the project as gitlinks (`vendor/rtk`…), with the commit each
/// is pinned at: `(path, commit)`. Without a `.gitmodules`, `git worktree add` leaves them as
/// empty folders in a copy.
pub(super) fn nested_repos(wt: &Path) -> Vec<(String, String)> {
    git(wt, &["ls-files", "--stage"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (meta, path) = l.split_once('\t')?;
            let mut m = meta.split_whitespace();
            let (mode, commit) = (m.next()?, m.next()?);
            (mode == "160000").then(|| (path.to_string(), commit.to_string()))
        })
        .collect()
}

/// Fill the copy's nested repositories from the project's own clones of them: each becomes
/// a worktree of that clone (detached, at the pinned commit). Local and quick, no network;
/// one the project has no clone of, or whose commit its clone lacks, stays empty.
fn fill_nested(rd: &Path, wt: &Path) {
    for (path, commit) in nested_repos(wt) {
        let (src, dst) = (rd.join(&path), wt.join(&path));
        let empty = std::fs::read_dir(&dst).map_or(true, |mut d| d.next().is_none());
        if !src.join(".git").exists() || !empty {
            continue;
        }
        let _ = std::fs::remove_dir(&dst);
        let d = dst.display().to_string();
        if let Err(e) = git(&src, &["worktree", "add", "--detach", &d, &commit]) {
            eprintln!("orchestra: {path} left empty in the copy ({e})");
            let _ = std::fs::create_dir_all(&dst);
        }
    }
}

/// Remove a copy, and first the worktrees `fill_nested` made in it (git refuses to remove a
/// worktree that holds another repository).
fn drop_copy(rd: &Path, wt: &str, force: bool) -> Result<String, String> {
    let w = Path::new(wt);
    for (path, _) in nested_repos(w) {
        if w.join(&path).join(".git").is_file() {
            let src = rd.join(&path);
            let d = w.join(&path).display().to_string();
            let _ = git(&src, &["worktree", "remove", "--force", &d]);
            let _ = git(&src, &["worktree", "prune"]);
            // Gone, the gitlink would read as deleted and a removal without force refuse.
            let _ = std::fs::create_dir_all(w.join(&path));
        }
    }
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(wt);
    let done = git(rd, &args);
    if done.is_ok() && w.starts_with(crate::store::data_dir().join("worktrees")) {
        crate::cargo_share::clean_later();
    }
    done
}

/// The folder of the worktree that has `branch` checked out, if any (the main one included).
pub fn checked_out_at(rd: &Path, branch: &str) -> Option<PathBuf> {
    let list = git(rd, &["worktree", "list", "--porcelain"]).ok()?;
    let mut path = None;
    for l in list.lines() {
        if let Some(p) = l.strip_prefix("worktree ") {
            path = Some(PathBuf::from(p));
        } else if l.strip_prefix("branch refs/heads/") == Some(branch) {
            return path;
        }
    }
    None
}

/// An Orchestra copy left by a session that is over (not in use): it may be freed so its
/// branch can be checked out elsewhere.
pub fn idle_copy(copy: &Path) -> bool {
    let dir = crate::store::data_dir().join("worktrees");
    (copy.starts_with(&dir)
        || copy
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "worktrees"))
        && !is_busy(copy)
}

/// Commit what a copy holds that isn't committed yet, on its branch. Nothing to do when
/// the copy is gone or clean.
fn commit_leftovers(
    copy: &Path,
    message: &str,
    who: impl FnOnce() -> Result<crate::git::Who, String>,
) -> Result<(), String> {
    if copy.is_dir()
        && !git(copy, &["status", "--porcelain"])
            .unwrap_or_default()
            .trim()
            .is_empty()
    {
        git(copy, &["add", "-A"])?;
        who()?.git(copy, &["commit", "-m", message])?;
    }
    Ok(())
}

/// The GitHub account of the session's project, which also signs its commits.
fn who_of(r: &crate::model::RunRecord) -> Result<crate::git::Who, String> {
    crate::git::account::of_project(&r.project, Path::new(&r.root))
}

/// The same for a session's copy, under the session's title.
fn commit_session_work(r: &crate::model::RunRecord) -> Result<(), String> {
    commit_leftovers(
        Path::new(&r.worktree),
        &crate::trf!(
            "Travail autonome Orchestra · {}",
            "Orchestra autonomous work · {}",
            r.title
        ),
        || who_of(r),
    )
}

/// Free an idle copy so its branch can be checked out elsewhere: work not committed is
/// committed first (on its branch, nothing lost), then the copy goes.
pub fn free_copy(rd: &Path, copy: &Path) -> Result<(), String> {
    commit_leftovers(
        copy,
        crate::tr!(
            "Travail autonome Orchestra (laissé non enregistré)",
            "Orchestra autonomous work (left unsaved)"
        ),
        || crate::git::account::of_folder(copy),
    )?;
    drop_copy(rd, &copy.display().to_string(), false)?;
    let _ = git(rd, &["worktree", "prune"]);
    Ok(())
}

pub(super) fn dev_copy_in(copies: &Path, folder: &str, title: &str) -> Result<Copy, String> {
    let dir = crate::project::normalize_folder(folder);
    let root = git(&dir, &["rev-parse", "--show-toplevel"])
        .map_err(|_| {
            crate::tr!(
                "le projet n'est pas un dépôt git : créez-le d'abord (onglet « Code » du projet, « Versions »)",
                "the project isn't a git repository: create it first (the project's “Code” tab, “Versions”)"
            )
            .to_string()
        })?
        .trim()
        .to_string();
    let rd = PathBuf::from(&root);
    let head = git(&rd, &["rev-parse", "HEAD"])
        .map_err(|_| {
            crate::tr!(
                "le dépôt n'a encore aucun commit : faites un premier enregistrement",
                "the repository has no commit yet: make a first commit"
            )
            .to_string()
        })?
        .trim()
        .to_string();
    let current = git(&rd, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    if let Some(at) = checked_out_at(&rd, DEV) {
        if at == rd || !idle_copy(&at) {
            return Err(format!("{DEV} is checked out in {}", at.display()));
        }
        free_copy(&rd, &at)?;
    }
    let exists = git(
        &rd,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{DEV}"),
        ],
    )
    .is_ok();
    if !exists {
        git(&rd, &["branch", DEV, "HEAD"])?;
    } else if git(&rd, &["merge-base", "--is-ancestor", DEV, "HEAD"]).is_ok()
        && (current == "main" || current == "master")
    {
        // dev was merged into main (or is behind it): it starts again from main.
        git(&rd, &["branch", "-f", DEV, "HEAD"])?;
    }
    let mut name = format!(
        "{}-{DEV}",
        if slug(title).is_empty() {
            "projet".to_string()
        } else {
            slug(title)
        }
    );
    if copies.join(&name).exists() {
        name = format!("{name}-{}", local_stamp(crate::model::now_ms()));
    }
    let wt = copies.join(&name);
    std::fs::create_dir_all(copies).map_err(|e| e.to_string())?;
    git(&rd, &["worktree", "add", &wt.display().to_string(), DEV])?;
    fill_nested(&rd, &wt);
    // main moved on since dev left it: bring it in, unless it conflicts (then dev stays as it was).
    if (current == "main" || current == "master")
        && git(&wt, &["merge-base", "--is-ancestor", &head, "HEAD"]).is_err()
        && crate::git::account::of_folder(&dir)
            .and_then(|who| who.git(&wt, &["merge", "--no-edit", &head]))
            .is_err()
    {
        let _ = git(&wt, &["merge", "--abort"]);
    }
    let base = git(&wt, &["rev-parse", "HEAD"])?.trim().to_string();
    Ok(Copy {
        root,
        worktree: wt.display().to_string(),
        branch: DEV.into(),
        base,
    })
}

/// End of a session on `dev`: its work stays on the branch (committed if it wasn't, sent
/// to the remote), and the copy goes, so `dev` can be opened in the project's folder.
pub fn park(r: &crate::model::RunRecord) -> Result<String, String> {
    if in_place(r) {
        return Ok(in_place_note().into());
    }
    commit_session_work(r)?;
    // Started from the maestro's plan: sending to GitHub is the person's.
    if !r.person_ships
        && let Err(e) = push_copy(&r.project, &r.worktree)
    {
        eprintln!("orchestra: push of {} failed: {e}", r.worktree);
    }
    let rd = PathBuf::from(&r.root);
    drop_copy(&rd, &r.worktree, false)?;
    let _ = git(&rd, &["worktree", "prune"]);
    if r.person_ships {
        return Ok(crate::trf!(
            "Travail gardé sur la branche « {} », sans envoi sur GitHub : {}",
            "Work kept on the branch « {} », not sent to GitHub: {}",
            r.branch,
            ships_left()
        ));
    }
    Ok(crate::trf!(
        "Travail gardé sur la branche « {} ».",
        "Work kept on the branch « {} ».",
        r.branch
    ))
}

/// What a session started from the maestro's plan leaves to the person (« Code » › « Versions »).
pub fn ships_left() -> &'static str {
    crate::tr!(
        "la fusion sur main, l'envoi sur GitHub et la publication d'une version vous reviennent (onglet « Code » du projet, « Versions »).",
        "merging into main, sending to GitHub and publishing a version are yours (the project's “Code” tab, “Versions”)."
    )
}

/// The rule given to a session started from the maestro's plan: those three are the person's.
pub fn ships_rule() -> String {
    crate::trf!(
        "\nRéservé à la personne : la fusion sur main, l'envoi sur GitHub (git push, demande de fusion) et la publication d'une version (étiquette, release). Ne les fais pas, ne les demande pas avec ask_human et n'en fais pas des étapes : ton travail reste sur la branche {DEV}, la personne s'en chargera.\n",
        "\nLeft to the person: merging into main, sending to GitHub (git push, pull request) and publishing a version (tag, release). Don't do them, don't ask for them with ask_human and don't make steps of them: your work stays on the branch {DEV}, the person will see to it.\n"
    )
}

/// The same, with the copies kept in `copies` (the tests' own folder). `from`: the branch
/// the copy starts from (empty: HEAD).
pub(super) fn make_copy_in(copies: &Path, folder: &str, title: &str, from: &str) -> Result<Copy, String> {
    let dir = crate::project::normalize_folder(folder);
    let root = git(&dir, &["rev-parse", "--show-toplevel"])
        .map_err(|_| {
            crate::tr!(
                "le projet n'est pas un dépôt git : créez-le d'abord (onglet « Code » du projet, « Versions »)",
                "the project isn't a git repository: create it first (the project's “Code” tab, “Versions”)"
            )
            .to_string()
        })?
        .trim()
        .to_string();
    let rd = PathBuf::from(&root);
    let start = branch_start(&rd, from)?;
    let base = git(&rd, &["rev-parse", &start])
        .map_err(|_| {
            crate::tr!(
                "le dépôt n'a encore aucun commit : faites un premier enregistrement",
                "the repository has no commit yet: make a first commit"
            )
            .to_string()
        })?
        .trim()
        .to_string();
    let stamp = local_stamp(crate::model::now_ms());
    let name = format!(
        "{}-{stamp}",
        if slug(title).is_empty() {
            "projet".to_string()
        } else {
            slug(title)
        }
    );
    let branch = format!("orchestra/auto-{name}");
    let wt = copies.join(&name);
    std::fs::create_dir_all(copies).map_err(|e| e.to_string())?;
    git(
        &rd,
        &[
            "worktree",
            "add",
            "-b",
            &branch,
            &wt.display().to_string(),
            &start,
        ],
    )?;
    fill_nested(&rd, &wt);
    Ok(Copy {
        root,
        worktree: wt.display().to_string(),
        branch,
        base,
    })
}

/// Where a copy starts in the repository `rd`: HEAD, or the branch `from` (here, else on
/// the remote). Err: no such branch, said by name.
fn branch_start(rd: &Path, from: &str) -> Result<String, String> {
    let from = from.trim();
    if from.is_empty() {
        return Ok("HEAD".into());
    }
    if !crate::git::valid_branch(from) {
        return Err(crate::trf!(
            "« {from} » n'est pas un nom de branche valable",
            "« {from} » isn't a valid branch name"
        ));
    }
    for r in [format!("refs/heads/{from}"), format!("refs/remotes/origin/{from}")] {
        if git(rd, &["rev-parse", "--verify", "--quiet", &r]).is_ok() {
            return Ok(r);
        }
    }
    Err(crate::trf!(
        "la branche « {from} » de l'étape n'existe pas dans le dépôt",
        "the step's branch « {from} » doesn't exist in the repository"
    ))
}

/// The branch a session's work goes into: its step's (`RunRecord::into`), else the one
/// checked out in the project's folder.
fn merge_target(r: &crate::model::RunRecord) -> String {
    if !r.into.is_empty() {
        return r.into.clone();
    }
    git(&PathBuf::from(&r.root), &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Send the session's branch to the remote (`origin`), so its work shows on GitHub as it
/// goes. Nothing to do without a remote or without new commits. Network: call it off the
/// interface's thread.
pub fn push_copy(project: &str, worktree: &str) -> Result<bool, String> {
    let wt = PathBuf::from(worktree);
    if !wt.is_dir() || git(&wt, &["remote", "get-url", "origin"]).is_err() {
        return Ok(false);
    }
    let branch = git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"])?
        .trim()
        .to_string();
    if branch.is_empty() || branch == "HEAD" {
        return Ok(false);
    }
    let local = git(&wt, &["rev-parse", "HEAD"])?.trim().to_string();
    let remote = git(
        &wt,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/remotes/origin/{branch}"),
        ],
    )
    .unwrap_or_default()
    .trim()
    .to_string();
    if local == remote {
        return Ok(false);
    }
    let who = crate::git::account::of_project(project, &wt)?;
    who.may_push(&wt)?;
    who.git(
        &wt,
        &["push", "-u", "origin", &format!("HEAD:refs/heads/{branch}")],
    )?;
    Ok(true)
}

/// The same, in the background.
pub fn push_copy_later(project: String, worktree: String) {
    std::thread::spawn(move || {
        if let Err(e) = push_copy(&project, &worktree) {
            eprintln!("orchestra: push of {worktree} failed: {e}");
        }
    });
}

/// The branch on the remote too, once merged or thrown away (in the background).
fn delete_remote_later(project: String, root: String, branch: String) {
    std::thread::spawn(move || {
        let rd = PathBuf::from(&root);
        if git(
            &rd,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/remotes/origin/{branch}"),
            ],
        )
        .is_ok()
        {
            let done = crate::git::account::of_project(&project, &rd).and_then(|who| {
                who.may_push(&rd)?;
                who.git(&rd, &["push", "origin", "--delete", &branch])
            });
            if let Err(e) = done {
                eprintln!("orchestra: {branch} left on the remote: {e}");
            }
        }
    });
}

/// What a review reads: the commits of the session's branch not yet in the branch checked
/// out in the project's folder (`<into>...<branch>`).
pub fn review_range(r: &crate::model::RunRecord) -> Result<String, String> {
    if in_place(r) {
        return Err(crate::tr!("pas de branche à relire", "no branch to review").into());
    }
    let into = git(&PathBuf::from(&r.root), &["rev-parse", "--abbrev-ref", "HEAD"])?
        .trim()
        .to_string();
    Ok(format!("{into}...{}", r.branch))
}

/// The files that would conflict if branch `theirs` were merged into `ours`, found without
/// touching any folder or branch (`git merge-tree --write-tree`, git 2.38+). An empty list
/// means the merge goes through. Only committed work is looked at.
pub fn conflicts_between(root: &Path, ours: &str, theirs: &str) -> Result<Vec<String>, String> {
    let p = crate::sync::shell_path();
    let o = crate::proc::command(crate::sync::which("git", &p).unwrap_or_else(|| "git".into()))
        .args(["merge-tree", "--write-tree", "--name-only", ours, theirs])
        .current_dir(root)
        .env("PATH", &p)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    match o.status.code() {
        Some(0) => Ok(Vec::new()),
        Some(1) => {
            // First line: the resulting tree; then one conflicted file per line, up to a
            // blank line (after it come the human messages).
            Ok(String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .take_while(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect())
        }
        _ => Err(crate::tr!(
            "détection des conflits impossible (git 2.38 ou plus requis)",
            "conflict detection failed (git 2.38 or newer needed)"
        )
        .into()),
    }
}

/// Why a merge doesn't start: the files changed on both sides, the first few by name.
pub(super) fn conflict_message(files: &[String], into: &str) -> String {
    let shown: Vec<&str> = files.iter().take(3).map(String::as_str).collect();
    let more = files.len().saturating_sub(shown.len());
    let list = if more > 0 {
        crate::trf!("{} et {more} autre(s)", "{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    };
    crate::trf!(
        "fusion arrêtée avant de commencer : {list} modifié(s) aussi dans « {into} » ; fusionnez à la main, rien n'a changé dans votre dossier",
        "merge stopped before it began: {list} also changed in « {into} »; merge by hand, nothing changed in your folder"
    )
}

/// Bring the session's work into the branch checked out in the project's folder: both
/// halves of a merge at once, without the checks the app runs between them.
#[cfg(test)]
pub fn merge(r: &crate::model::RunRecord) -> Result<String, String> {
    ready_to_merge(r, false)?;
    merge_ready(r, false)
}

/// The same, only when the project's folder is on its main branch (main or master): what
/// the app does by itself, where the person allowed commits on main, not elsewhere.
#[cfg(test)]
pub fn merge_into_main(r: &crate::model::RunRecord) -> Result<String, String> {
    ready_to_merge(r, true)?;
    merge_ready(r, true)
}

/// Err: the project's folder isn't on main or master.
fn folder_on_main(r: &crate::model::RunRecord) -> Result<(), String> {
    let into = merge_target(r);
    if into != "main" && into != "master" {
        return Err(crate::trf!(
            "le dossier du projet est sur « {into} », pas sur main : fusion laissée à faire à la main",
            "the project's folder is on « {into} », not main: merge left to do by hand"
        ));
    }
    Ok(())
}

/// What comes before a merge, and before the checks run on what is about to be merged: the
/// work left unsaved in the copy is committed (what those checks then write there isn't),
/// and a merge that couldn't go through is refused right away. `only_main`: see
/// `merge_into_main`. The project's folder isn't touched.
pub fn ready_to_merge(r: &crate::model::RunRecord, only_main: bool) -> Result<(), String> {
    if in_place(r) {
        return Ok(());
    }
    if only_main {
        folder_on_main(r)?;
    }
    commit_session_work(r)?;
    let rd = PathBuf::from(&r.root);
    let into = merge_target(r);
    no_conflicts(&rd, &into, &r.branch)
}

/// Files changed on both sides, found before touching the folder: said by name, and the
/// folder left as it is (a git too old to tell lets the merge try).
fn no_conflicts(rd: &Path, into: &str, branch: &str) -> Result<(), String> {
    match conflicts_between(rd, into, branch) {
        Ok(files) if !files.is_empty() => Err(conflict_message(&files, into)),
        _ => Ok(()),
    }
}

/// The merge itself, once `ready_to_merge` passed. What it checked about the project's
/// folder is looked at again: the folder may have moved on while the work was checked.
pub fn merge_ready(r: &crate::model::RunRecord, only_main: bool) -> Result<String, String> {
    if in_place(r) {
        return Ok(in_place_note().into());
    }
    if only_main {
        folder_on_main(r)?;
    }
    let rd = PathBuf::from(&r.root);
    let into = merge_target(r);
    no_conflicts(&rd, &into, &r.branch)?;
    let who = who_of(r)?;
    // Where `into` is checked out: the project's folder, another worktree, or else a
    // worktree made for the merge alone and removed after it.
    let (at, temporary) = match checked_out_at(&rd, &into) {
        _ if r.into.is_empty() => (rd.clone(), false),
        Some(p) => (p, false),
        None => {
            // Beside the session's copy, among Orchestra's copies.
            let tmp = Path::new(&r.worktree)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| crate::store::data_dir().join("worktrees"))
                .join(format!("merge-{}", crate::model::new_id()));
            let t = tmp.display().to_string();
            git(&rd, &["worktree", "add", &t, &into]).map_err(|e| {
                crate::trf!(
                    "fusion impossible : la branche « {into} » n'a pas pu être ouverte ({e})",
                    "merge failed: the branch « {into} » couldn't be opened ({e})"
                )
            })?;
            (tmp, true)
        }
    };
    let merged = who.git(
        &at,
        &[
            "merge",
            "--no-ff",
            &r.branch,
            "-m",
            &crate::trf!(
                "Intègre le travail autonome sur {}",
                "Brings in the autonomous work on {}",
                r.title
            ),
        ],
    );
    if let Err(e) = merged {
        let _ = git(&at, &["merge", "--abort"]);
        if temporary {
            let _ = drop_copy(&rd, &at.display().to_string(), true);
            let _ = git(&rd, &["worktree", "prune"]);
        }
        return Err(crate::trf!(
            "fusion impossible ({e}) ; rien n'a changé dans votre dossier",
            "merge failed ({e}); nothing changed in your folder"
        ));
    }
    if temporary {
        let _ = drop_copy(&rd, &at.display().to_string(), true);
    }
    let _ = drop_copy(&rd, &r.worktree, true);
    if r.branch != DEV {
        let _ = git(&rd, &["branch", "-D", &r.branch]);
        delete_remote_later(r.project.clone(), r.root.clone(), r.branch.clone());
    }
    Ok(crate::trf!(
        "Travail fusionné dans « {into} ».",
        "Work merged into « {into} »."
    ))
}

/// Throw the session's copy and branch away.
pub fn discard(r: &crate::model::RunRecord) -> Result<String, String> {
    if in_place(r) {
        // Never a folder of the person's to delete: there is no copy.
        return Err(crate::tr!(
            "sans dépôt git, le travail est déjà dans le dossier du projet : rien à abandonner",
            "without a git repository, the work is already in the project's folder: nothing to discard"
        )
        .into());
    }
    let rd = PathBuf::from(&r.root);
    let _ = drop_copy(&rd, &r.worktree, true);
    let _ = git(&rd, &["worktree", "prune"]);
    if r.branch == DEV {
        // Shared with the other sessions: only this copy's unsaved changes go.
        return Ok(crate::tr!(
            "Copie supprimée ; la branche dev garde ses commits.",
            "Copy deleted; the dev branch keeps its commits."
        )
        .into());
    }
    git(&rd, &["branch", "-D", &r.branch])?;
    delete_remote_later(r.project.clone(), r.root.clone(), r.branch.clone());
    Ok(crate::tr!("Copie et branche supprimées.", "Copy and branch deleted.").into())
}

/// The session worked on a branch made for it alone (`orchestra/auto-…`).
pub fn own_branch(r: &crate::model::RunRecord) -> bool {
    r.branch.starts_with("orchestra/auto-")
}

/// Throw the copy and the branch of a session away when they hold nothing the branch its
/// work goes into doesn't have: no work was done, or it was merged by hand. Err, and nothing
/// moves, as soon as anything would be lost or can't be told.
pub fn tidy(r: &crate::model::RunRecord) -> Result<String, String> {
    let kept = |why: &str| Err(why.to_string());
    if !own_branch(r) {
        return kept("not a branch of its own");
    }
    let rd = PathBuf::from(&r.root);
    let wt = PathBuf::from(&r.worktree);
    // Commits made elsewhere than on its branch would be lost with the copy.
    if git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"])?.trim() != r.branch {
        return kept("the copy is on another branch");
    }
    if !git(&wt, &["status", "--porcelain"])?.trim().is_empty() {
        return kept("changes not committed");
    }
    let into = merge_target(r);
    if into.is_empty() || into == "HEAD" || into == r.branch {
        return kept("no branch to compare with");
    }
    let into = format!("refs/heads/{into}");
    let merged = |b: &str| git(&rd, &["merge-base", "--is-ancestor", b, &into]).is_ok();
    if !merged(&format!("refs/heads/{}", r.branch)) {
        return kept("work not merged");
    }
    let remote = format!("refs/remotes/origin/{}", r.branch);
    if git(&rd, &["rev-parse", "--verify", "--quiet", &remote]).is_ok() && !merged(&remote) {
        return kept("work not merged on the remote");
    }
    drop_copy(&rd, &r.worktree, false)?;
    let _ = git(&rd, &["worktree", "prune"]);
    // -D: -d would compare with the branch on the remote, which may be behind.
    git(&rd, &["branch", "-D", &r.branch])?;
    delete_remote_later(r.project.clone(), r.root.clone(), r.branch.clone());
    Ok(crate::tr!("Copie et branche supprimées.", "Copy and branch deleted.").into())
}

/// A session right in the project's folder `dir`: no copy and no git to go back with, so a
/// backup of the folder in `backups` first, or no session.
pub(super) fn in_place_copy(dir: &Path, backups: &Path, title: &str) -> Result<Copy, String> {
    let backup = backup_folder(dir, backups, title)?;
    let d = dir.display().to_string();
    Ok(Copy {
        root: d.clone(),
        worktree: d,
        branch: String::new(),
        // For a session in place, `base` is where its backup is.
        base: backup.display().to_string(),
    })
}

/// The largest folder backed up before a session in place (bytes): past it, the session
/// isn't started rather than run without a way back.
pub const BACKUP_MAX: u64 = 2 * 1024 * 1024 * 1024;

/// Backups kept per project: the oldest go.
pub const BACKUPS_KEPT: usize = 5;

/// Copy the project's folder `src` into `backups/<project>-<time>` before a session works
/// in it (a project without git: no other way back). Links are not followed (nothing outside
/// the folder is copied). The `BACKUPS_KEPT` latest of the project are kept. Err: too big,
/// or the copy failed (the session then doesn't start).
pub fn backup_folder(src: &Path, backups: &Path, title: &str) -> Result<PathBuf, String> {
    fn size(dir: &Path, total: &mut u64) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let t = e.file_type()?;
            if t.is_dir() {
                size(&e.path(), total)?;
            } else if t.is_file() {
                *total += e.metadata()?.len();
                if *total > BACKUP_MAX {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let t = e.file_type()?;
            let dest = to.join(e.file_name());
            if t.is_dir() {
                copy(&e.path(), &dest)?;
            } else if t.is_file() {
                std::fs::copy(e.path(), &dest)?;
            }
        }
        Ok(())
    }
    let mut total = 0;
    size(src, &mut total).map_err(|e| e.to_string())?;
    if total > BACKUP_MAX {
        return Err(crate::trf!(
            "le dossier du projet dépasse {} Go : trop gros pour être sauvegardé avant la session (sans dépôt git, c'est la seule façon de revenir en arrière)",
            "the project's folder is over {} GB: too big to back up before the session (without a git repository, that's the only way back)",
            BACKUP_MAX / (1024 * 1024 * 1024)
        ));
    }
    let name = if slug(title).is_empty() {
        "projet".to_string()
    } else {
        slug(title)
    };
    let mut dest = backups.join(format!("{name}-{}", local_stamp(crate::model::now_ms())));
    // Two sessions in the same second: a suffix rather than one backup over the other.
    let mut n = 2;
    while dest.exists() {
        dest = backups.join(format!("{name}-{}-{n}", local_stamp(crate::model::now_ms())));
        n += 1;
    }
    if let Err(e) = copy(src, &dest) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(crate::trf!(
            "sauvegarde du dossier avant la session impossible ({e}) : session non lancée",
            "couldn't back up the folder before the session ({e}): session not started"
        ));
    }
    // The oldest of this project's backups go (their names sort by time).
    let prefix = format!("{name}-");
    let mut mine: Vec<PathBuf> = std::fs::read_dir(backups)
        .into_iter()
        .flatten()
        .flatten()
        // This project's only: its name, then the date (not « projet-2-… » for « projet »).
        .filter(|e| {
            let f = e.file_name().to_string_lossy().to_string();
            f.strip_prefix(&prefix).is_some_and(|rest| {
                let b = rest.as_bytes();
                b.len() >= 15 && b[..8].iter().all(u8::is_ascii_digit) && b[8] == b'-'
            })
        })
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    mine.sort();
    let excess = mine.len().saturating_sub(BACKUPS_KEPT);
    for old in mine.into_iter().take(excess) {
        let _ = std::fs::remove_dir_all(old);
    }
    Ok(dest)
}

/// What becomes of a session's work in a project without git.
pub fn in_place_note() -> &'static str {
    crate::tr!(
        "travail fait directement dans le dossier du projet (pas de dépôt git)",
        "work done right in the project's folder (no git repository)"
    )
}

// ------------------------------------------------------------------ history

/// How many autonomous sessions the workspace remembers, at least those still useful.
pub const KEEP_RUNS: usize = 200;

/// Forget the oldest sessions past `keep`, but only those nothing needs any more: finished,
/// not waiting to start again, and merged or discarded or whose copy is gone (a copy still
/// there holds work not merged). Returns how many went. Runs are kept in start order.
pub fn trim_runs(
    runs: &mut Vec<crate::model::RunRecord>,
    keep: usize,
    copy_exists: impl Fn(&str) -> bool,
) -> usize {
    let excess = runs.len().saturating_sub(keep);
    let mut dropped = 0;
    runs.retain(|r| {
        if dropped >= excess {
            return true;
        }
        let done = !r.outcome.is_empty()
            && r.resume_at == 0
            && (!r.closed.is_empty() || !copy_exists(&r.worktree));
        if done {
            dropped += 1;
        }
        !done
    });
    dropped
}

// ------------------------------------------------------------------ leftover copies

/// The copies left in `data_dir/worktrees` that no session needs any more: neither a
/// running one nor a finished one still waiting to be merged or discarded (its copy holds
/// that work). A copy is a session's when its path, or at least its folder name, is the
/// one the session recorded (the data folder may have moved since).
pub fn stale_copies(runs: &[crate::model::RunRecord]) -> Vec<PathBuf> {
    let dir = crate::store::data_dir().join("worktrees");
    let found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    stale_among(found, runs)
}

pub(super) fn stale_among(found: Vec<PathBuf>, runs: &[crate::model::RunRecord]) -> Vec<PathBuf> {
    let needed = |p: &Path| {
        runs.iter().filter(|r| r.closed.is_empty()).any(|r| {
            let w = Path::new(&r.worktree);
            w == p || (w.file_name().is_some() && w.file_name() == p.file_name())
        })
    };
    found.into_iter().filter(|p| !needed(p)).collect()
}

/// Remove one leftover copy the way git does it, never by hand: `git worktree remove`
/// without force refuses a copy with changes not committed (or files not tracked), and
/// its branch stays in the repository, commits and all. A folder that isn't a git copy is
/// left alone. Then `git worktree prune` forgets copies whose folder is already gone.
pub fn remove_copy(copy: &Path) -> Result<(), String> {
    if !copy.join(".git").is_file() {
        return Err(crate::trf!(
            "{} n'est pas une copie git : laissée",
            "{} isn't a git copy: left alone",
            copy.display()
        ));
    }
    let common = git(
        copy,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?
    .trim()
    .to_string();
    let root = Path::new(&common)
        .parent()
        .ok_or("no repository")?
        .to_path_buf();
    drop_copy(&root, &copy.display().to_string(), false)?;
    let _ = git(&root, &["worktree", "prune"]);
    Ok(())
}

/// At start: remove the leftover copies in the background (git is slow on big projects);
/// those that can't go (changes not committed, repository gone…) stay, with a line in the log.
pub fn clean_copies_later(copies: Vec<PathBuf>) {
    if copies.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for c in copies {
            if let Err(e) = remove_copy(&c) {
                eprintln!("orchestra: copy {} kept: {e}", c.display());
            }
        }
    });
}

/// Commits of the session, and the files changed but not committed.
pub fn work_done(r: &crate::model::RunRecord, base: &str) -> (Vec<String>, usize) {
    let wt = PathBuf::from(&r.worktree);
    let commits = git(&wt, &["log", "--format=%h %s", &format!("{base}..HEAD")])
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();
    let dirty = git(&wt, &["status", "--porcelain"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    (commits, dirty)
}
