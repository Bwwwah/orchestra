//! Versions of a project, with the person's own `git` and GitHub's official `gh` tool
//! (signed in once with `gh auth login`): the dashboard never handles a token.
//!
//! Three steps, each started by a click:
//! - **Enregistrer**: `git add -A` then `git commit` (the AI may propose the message);
//! - **Envoyer**: `git push` (sets the upstream the first time);
//! - **Publier une version**: an annotated tag `vX.Y.Z`, pushed, then a GitHub release with
//!   the notes when `gh` is there. The repository's workflow builds the apps from the tag.

use crate::sessions::Tool;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub mod account;
mod owner;
pub use account::Who;
pub use owner::{Missing, Owners, owners};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    /// ms since epoch.
    pub at: u64,
    pub author: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GitState {
    pub root: String,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// `git status --porcelain` lines (two status letters, a space, the path).
    pub changes: Vec<String>,
    pub commits: Vec<Commit>,
    pub last_tag: Option<String>,
    /// Commits since the last tag (all of them when there is none).
    pub since_tag: u32,
    pub remote: Option<String>,
    /// GitHub page of the repository, when the remote is on GitHub.
    pub github: Option<String>,
    /// `gh` is installed and signed in, to the account chosen for the project if any.
    pub gh: bool,
    /// The GitHub account chosen for the project; empty: the computer's.
    pub account: String,
    /// Local branches, then those only on the remote (without "origin/").
    pub branches: Vec<String>,
    pub remote_branches: Vec<String>,
    /// Full hash of HEAD (to find its GitHub Actions runs).
    pub head: String,
}

fn path() -> String {
    crate::sync::shell_path()
}

fn run_in(dir: &Path, bin: &str, args: &[&str]) -> Result<String, String> {
    run_vars(&path(), &[], dir, bin, args)
}

/// Run `bin`, looked for on `path`, in `dir`, with these variables too (`account::Who`).
fn run_vars(
    path: &str,
    vars: &[(&'static str, String)],
    dir: &Path,
    bin: &str,
    args: &[&str],
) -> Result<String, String> {
    let exe = crate::sync::which(bin, path).unwrap_or_else(|| PathBuf::from(bin));
    let o = crate::proc::command(exe)
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .envs(vars.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{bin} : {e}"))?;
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    if o.status.success() {
        Ok(out)
    } else {
        let err = String::from_utf8_lossy(&o.stderr).to_string() + &out;
        Err(err
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("hint:"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(300)
            .collect())
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    run_in(dir, "git", args)
}

/// The files under `dir`, relative to it: those git tracks and the new ones it doesn't
/// ignore. Err when `dir` isn't in a repository.
pub fn files(dir: &Path) -> Result<Vec<String>, String> {
    let args = ["ls-files", "-z", "--cached", "--others", "--exclude-standard"];
    Ok(git(dir, &args)?
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect())
}

/// What the working copy at the root `dir` changed since the commit `base`, committed or not:
/// each file's counters (`--numstat -z`), one more NUL, then their patches in the same order.
/// Read by `changes::read`. The person's git settings (external tools, colours, renames,
/// submodules) don't change its form, and it never takes the lock an AI's commit needs.
pub fn diff_from(dir: &Path, base: &str) -> Result<String, String> {
    if base.is_empty() || !base.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(crate::tr!("commit de départ inconnu", "unknown starting commit").into());
    }
    git(
        dir,
        &[
            "--no-optional-locks",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-relative",
            "--submodule=short",
            "--unified=3",
            "--numstat",
            "--patch",
            "-z",
            base,
            "--",
        ],
    )
}

/// The new files under `dir` git doesn't track nor ignore, relative to it.
pub fn untracked(dir: &Path) -> Result<Vec<String>, String> {
    let args = ["ls-files", "-z", "--others", "--exclude-standard"];
    Ok(git(dir, &args)?
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect())
}

/// `https://github.com/owner/repo` from an ssh or https remote.
pub fn github_page(remote: &str) -> Option<String> {
    let r = remote.trim().trim_end_matches(".git");
    let rest = r
        .strip_prefix("git@github.com:")
        .or_else(|| r.strip_prefix("https://github.com/"))
        .or_else(|| r.strip_prefix("ssh://git@github.com/"))?;
    (rest.split('/').count() == 2).then(|| format!("https://github.com/{rest}"))
}

/// The state of the repository holding `folder`. Err when it isn't one.
pub fn state(folder: &str) -> Result<GitState, String> {
    let dir = crate::project::normalize_folder(folder);
    if !dir.is_dir() {
        return Err(crate::tr!("dossier introuvable", "folder not found").into());
    }
    let root = git(&dir, &["rev-parse", "--show-toplevel"])
        .map_err(|_| crate::tr!("pas encore un dépôt git", "not a git repository yet").to_string())?
        .trim()
        .to_string();
    let rd = PathBuf::from(&root);
    let mut st = GitState {
        root: root.clone(),
        ..Default::default()
    };
    let status = git(&rd, &["status", "--porcelain=v1", "-b"])?;
    for (i, l) in status.lines().enumerate() {
        if i == 0 && l.starts_with("## ") {
            parse_branch_line(&l[3..], &mut st);
        } else if !l.trim().is_empty() {
            st.changes.push(l.to_string());
        }
    }
    if let Ok(log) = git(&rd, &["log", "-8", "--format=%h%x1f%s%x1f%ct%x1f%an"]) {
        for l in log.lines() {
            let f: Vec<&str> = l.split('\u{1f}').collect();
            if f.len() == 4 {
                st.commits.push(Commit {
                    hash: f[0].into(),
                    subject: f[1].into(),
                    at: f[2].parse::<u64>().unwrap_or(0) * 1000,
                    author: f[3].into(),
                });
            }
        }
    }
    st.last_tag = git(&rd, &["describe", "--tags", "--abbrev=0"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let range = st
        .last_tag
        .as_ref()
        .map(|t| format!("{t}..HEAD"))
        .unwrap_or_else(|| "HEAD".into());
    st.since_tag = git(&rd, &["rev-list", "--count", &range])
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    st.head = git(&rd, &["rev-parse", "HEAD"])
        .map(|h| h.trim().to_string())
        .unwrap_or_default();
    st.remote = git(&rd, &["remote", "get-url", "origin"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    st.github = st.remote.as_deref().and_then(github_page);
    // A choice that can't be read isn't the computer's account: nothing goes to GitHub.
    st.gh = match account::of_folder(&dir) {
        Ok(who) => {
            st.account = who.login().to_string();
            who.signed_in()
        }
        Err(_) => false,
    };
    if let Ok(out) = git(&rd, &["branch", "--format=%(refname:short)"]) {
        st.branches = out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('('))
            .map(String::from)
            .collect();
    }
    if let Ok(out) = git(&rd, &["branch", "-r", "--format=%(refname:short)"]) {
        for l in out.lines().map(str::trim) {
            let Some((_, name)) = l.split_once('/') else {
                continue;
            };
            if name != "HEAD"
                && !name.is_empty()
                && !st.branches.iter().any(|b| b == name)
                && !st.remote_branches.iter().any(|b| b == name)
            {
                st.remote_branches.push(name.to_string());
            }
        }
    }
    Ok(st)
}

/// "main...origin/main [ahead 2, behind 1]", "main", "No commits yet on main".
fn parse_branch_line(s: &str, st: &mut GitState) {
    let s = s.trim();
    if let Some(b) = s
        .strip_prefix("No commits yet on ")
        .or_else(|| s.strip_prefix("Initial commit on "))
    {
        st.branch = b.to_string();
        return;
    }
    let (head, info) = match s.find(" [") {
        Some(i) => (&s[..i], Some(s[i + 2..].trim_end_matches(']'))),
        None => (s, None),
    };
    match head.split_once("...") {
        Some((b, up)) => {
            st.branch = b.into();
            st.upstream = Some(up.into());
        }
        None => st.branch = head.into(),
    }
    if let Some(info) = info {
        for part in info.split(", ") {
            if let Some(n) = part.strip_prefix("ahead ") {
                st.ahead = n.parse().unwrap_or(0);
            } else if let Some(n) = part.strip_prefix("behind ") {
                st.behind = n.parse().unwrap_or(0);
            }
        }
    }
}

/// Turn the folder into a repository (first commit of everything).
pub fn init(who: &Who, folder: &str) -> Result<String, String> {
    let dir = crate::project::normalize_folder(folder);
    git(&dir, &["init", "-b", "main"])?;
    git(&dir, &["add", "-A"])?;
    who.git(
        &dir,
        &[
            "commit",
            "-m",
            crate::tr!("Premier enregistrement", "First commit"),
        ],
    )?;
    Ok(crate::tr!(
        "Dépôt git créé, premier enregistrement fait.",
        "Git repository created, first commit done."
    )
    .into())
}

/// `gh` (GitHub's official tool): (installed, signed in to `who`'s account).
pub fn gh_info(who: &Who) -> (bool, bool) {
    if crate::sync::which("gh", &path()).is_none() {
        return (false, false);
    }
    (true, who.signed_in())
}

/// A GitHub repository for the project, then push (needs `gh`, signed in). When the folder
/// isn't a git repository yet, it becomes one first (everything in a first commit).
/// `owner`: the account or organisation it will belong to; empty: the account `gh` uses.
pub fn create_github(
    who: &Who,
    folder: &str,
    owner: &str,
    name: &str,
    private: bool,
) -> Result<String, String> {
    // Checked before anything is done to the folder. The owner and the name go to `gh` as
    // an argument: one starting with "-" would be read as an option.
    let name = name.trim();
    if !valid_repo_name(name) {
        return Err(crate::tr!(
            "nom de dépôt invalide : lettres, chiffres, « . », « _ » et « - » seulement, sans « - » au début",
            "invalid repository name: letters, digits, « . », « _ » and « - » only, not starting with « - »"
        )
        .into());
    }
    if !owner.is_empty() && !owner::valid_owner(owner) {
        return Err(crate::tr!(
            "propriétaire du dépôt invalide",
            "invalid repository owner"
        )
        .into());
    }
    let full = if owner.is_empty() {
        name.to_string()
    } else {
        format!("{owner}/{name}")
    };
    who.ready()?;
    let who = &who.toward(owner)?;
    let dir = crate::project::normalize_folder(folder);
    let root = match git(&dir, &["rev-parse", "--show-toplevel"]) {
        Ok(r) => PathBuf::from(r.trim()),
        Err(_) => {
            init(who, folder)?;
            dir.clone()
        }
    };
    if git(&root, &["rev-parse", "HEAD"]).is_err() {
        git(&root, &["add", "-A"])?;
        who.git(
            &root,
            &[
                "commit",
                "-m",
                crate::tr!("Premier enregistrement", "First commit"),
            ],
        )?;
    }
    let vis = if private { "--private" } else { "--public" };
    who.run(
        &root,
        "gh",
        &[
            "repo", "create", &full, vis, "--source", ".", "--remote", "origin", "--push",
        ],
    )
    .map_err(|e| owner::explain(owner, e))?;
    Ok(crate::trf!(
        "Dépôt GitHub {} « {full} » créé et envoyé.",
        "{} GitHub repository « {full} » created and pushed.",
        if private {
            crate::tr!("privé", "Private")
        } else {
            "public"
        }
    ))
}

/// A name GitHub accepts for a new repository and `gh` can't take for an option:
/// [A-Za-z0-9._-], at most 100 characters, not starting with "-", not "." or "..".
pub fn valid_repo_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('-')
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A repository name from a folder or title: "Bind — app mobile" → "bind-app-mobile".
pub fn repo_name(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() || c == '.' || c == '_' => c,
            _ => '-',
        };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out.trim_matches('-').to_string()
}

pub fn commit(who: &Who, root: &str, message: &str) -> Result<String, String> {
    let rd = PathBuf::from(root);
    let msg = message.trim();
    if msg.is_empty() {
        return Err(crate::tr!("message vide", "empty message").into());
    }
    git(&rd, &["add", "-A"])?;
    who.git(&rd, &["commit", "-m", msg])?;
    let h = git(&rd, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    Ok(crate::trf!("Enregistré ({}).", "Saved ({}).", h.trim()))
}

pub fn push(who: &Who, root: &str, has_upstream: bool) -> Result<String, String> {
    let rd = PathBuf::from(root);
    who.may_push(&rd)?;
    let args: &[&str] = if has_upstream {
        &["push"]
    } else {
        &["push", "-u", "origin", "HEAD"]
    };
    who.git(&rd, args).map_err(|e| who.explain(&rd, e))?;
    Ok(crate::tr!(
        "Envoyé sur le dépôt distant.",
        "Pushed to the remote repository."
    )
    .into())
}

/// The main branch of the repository: "main", else "master" when only that one exists.
pub fn main_branch(st: &GitState) -> &'static str {
    let has = |b: &str| st.branches.iter().chain(&st.remote_branches).any(|x| x == b);
    if !has("main") && has("master") {
        "master"
    } else {
        "main"
    }
}

/// GitHub's page to propose merging `branch` into `base` (used without gh).
pub fn compare_url(github: &str, base: &str, branch: &str) -> String {
    format!("{}/compare/{base}...{branch}?expand=1", github.trim_end_matches('/'))
}

/// Ask for the current branch to be merged into `base`: push it, then open a pull request
/// with gh (or find the one already open). Returns the message and the page to open: the
/// pull request, or GitHub's comparison page when gh isn't signed in.
pub fn request_merge(
    who: &Who,
    root: &str,
    branch: &str,
    base: &str,
    has_upstream: bool,
    gh: bool,
    github: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let rd = PathBuf::from(root);
    if branch == base {
        return Err(crate::trf!(
            "vous êtes déjà sur « {base} »",
            "you're already on « {base} »"
        ));
    }
    if !valid_branch(branch) || !valid_branch(base) {
        return Err(crate::tr!("nom de branche invalide", "invalid branch name").into());
    }
    push(who, root, has_upstream)?;
    if !gh {
        let url = github.map(|g| compare_url(g, base, branch));
        return Ok((
            crate::tr!(
                "Branche envoyée ; finissez la demande de fusion sur GitHub.",
                "Branch pushed; finish the merge request on GitHub."
            )
            .into(),
            url,
        ));
    }
    // Already open: just show it.
    if let Ok(out) = who.run(
        &rd,
        "gh",
        &["pr", "view", branch, "--json", "url,state", "-q", "select(.state==\"OPEN\") | .url"],
    ) && out.trim().starts_with("https://")
    {
        return Ok((
            crate::tr!(
                "Une demande de fusion est déjà ouverte ; la branche y est à jour.",
                "A merge request is already open; the branch is up to date in it."
            )
            .into(),
            Some(out.trim().to_string()),
        ));
    }
    let out = who.run(
        &rd,
        "gh",
        &["pr", "create", "--base", base, "--head", branch, "--fill"],
    )?;
    let url = out
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("https://"))
        .map(str::to_string);
    Ok((
        crate::trf!(
            "Demande de fusion de « {branch} » dans « {base} » ouverte sur GitHub.",
            "Merge request of « {branch} » into « {base} » opened on GitHub."
        ),
        url,
    ))
}

/// Work on another branch (`git switch`; a branch only on the remote is fetched and
/// followed). Uncommitted changes come along when git can carry them, otherwise it refuses.
pub fn switch(root: &str, branch: &str, create: bool) -> Result<String, String> {
    let rd = PathBuf::from(root);
    let b = branch.trim();
    if !valid_branch(b) {
        return Err(crate::trf!(
            "« {b} » n'est pas un nom de branche possible",
            "« {b} » isn't a valid branch name"
        ));
    }
    if create {
        git(&rd, &["switch", "-c", b])?;
        Ok(crate::trf!(
            "Nouvelle branche « {b} », vous y êtes.",
            "New branch « {b} », you're on it."
        ))
    } else {
        // Held by the copy of a session that is over: free it (its work stays on the branch).
        if let Some(at) = worktree_of(&rd, b)
            && crate::auto::idle_copy(Path::new(&at))
        {
            crate::auto::free_copy(&rd, Path::new(&at))?;
        }
        if let Some(at) = worktree_of(&rd, b) {
            return Err(crate::trf!(
                "« {b} » est utilisée en ce moment par une session autonome (dans {at}). Réessayez quand elle sera terminée, ou consultez la branche sur GitHub",
                "« {b} » is in use right now by an autonomous session (in {at}). Try again once it's over, or look at the branch on GitHub"
            ));
        }
        git(&rd, &["switch", b])?;
        Ok(crate::trf!(
            "Vous travaillez maintenant sur « {b} ».",
            "You're now working on « {b} »."
        ))
    }
}

/// The folder of another worktree that has `branch` checked out (git refuses to switch to it).
fn worktree_of(rd: &Path, branch: &str) -> Option<String> {
    let list = git(rd, &["worktree", "list", "--porcelain"]).ok()?;
    let mut path = None;
    for l in list.lines() {
        if let Some(p) = l.strip_prefix("worktree ") {
            path = Some(p.to_string());
        } else if l.strip_prefix("branch refs/heads/") == Some(branch) {
            return path.filter(|p| Path::new(p) != rd);
        }
    }
    None
}

pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b != "@"
        && !b.starts_with('-')
        && !b.starts_with('/')
        && !b.ends_with('/')
        && !b.ends_with('.')
        && !b.contains("..")
        && !b.contains("@{")
        && !b.contains("//")
        // As in git check-ref-format: no part may start with a dot (".x", "a/.x")
        // nor end with ".lock".
        && b.split('/')
            .all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
        && !b
            .chars()
            .any(|c| c.is_whitespace() || "~^:?*[\\".contains(c) || c.is_control())
}

/// Bring the remote's new commits. Behind only: fast-forward. Diverged (commits on both
/// sides): replay ours on top of theirs; on a conflict, undo and say so. Unsaved changes
/// are set aside and put back (autostash).
pub fn pull(who: &Who, root: &str, diverged: bool) -> Result<String, String> {
    let rd = PathBuf::from(root);
    who.ready()?;
    if diverged {
        // Apart from the replay: being refused the repository isn't a conflict.
        who.git(&rd, &["fetch"]).map_err(|e| who.explain(&rd, e))?;
        if let Err(e) = who.git(&rd, &["pull", "--rebase", "--autostash"]) {
            let _ = git(&rd, &["rebase", "--abort"]);
            return Err(crate::trf!(
                "conflit entre vos commits et ceux de GitHub, rien n'a changé ({e}). Réglez-le dans le terminal (git pull --rebase).",
                "conflict between your commits and GitHub's, nothing changed ({e}). Sort it out in the terminal (git pull --rebase)."
            ));
        }
        return Ok(crate::tr!("Récupéré : vos commits sont replacés après ceux de GitHub. Envoyez-les quand vous voulez.", "Pulled: your commits now come after GitHub's. Push them when you want.").into());
    }
    who.git(&rd, &["pull", "--ff-only", "--autostash"])
        .map_err(|e| who.explain(&rd, e))?;
    Ok(crate::tr!(
        "À jour avec le dépôt distant.",
        "Up to date with the remote repository."
    )
    .into())
}

/// Ask the remote what changed (`git fetch`), then say where the folder stands.
pub fn check(who: &Who, root: &str) -> Result<String, String> {
    let rd = PathBuf::from(root);
    who.ready()?;
    who.git(&rd, &["fetch", "--prune", "--tags", "origin"])
        .map_err(|e| who.explain(&rd, e))?;
    let st = state(root)?;
    Ok(describe(&st))
}

/// One sentence: saved or not, and ahead / behind / diverged against the remote.
pub fn describe(st: &GitState) -> String {
    let local = if st.changes.is_empty() {
        String::new()
    } else {
        crate::trf!(
            " ({} fichier(s) modifié(s) en local)",
            " ({} file(s) changed locally)",
            st.changes.len()
        )
    };
    let remote = match (st.upstream.is_some(), st.ahead, st.behind) {
        (false, _, _) => crate::tr!(
            "Branche pas encore envoyée sur le dépôt distant",
            "Branch not pushed to the remote yet"
        )
        .to_string(),
        (true, 0, 0) => {
            crate::tr!("À jour avec le dépôt distant", "Up to date with the remote").to_string()
        }
        (true, a, 0) => crate::trf!("{a} commit(s) à envoyer", "{a} commit(s) to push"),
        (true, 0, b) => crate::trf!(
            "{b} nouveauté(s) sur le dépôt distant à récupérer",
            "{b} new commit(s) on the remote to pull"
        ),
        (true, a, b) => crate::trf!(
            "Divergé : {a} commit(s) ici et {b} sur le dépôt distant",
            "Diverged: {a} commit(s) here and {b} on the remote"
        ),
    };
    format!("{remote}{local}.")
}

/// A GitHub Actions run (from `gh run list`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub workflow: String,
    pub title: String,
    /// The branch, or the tag for a release build.
    pub branch: String,
    pub sha: String,
    /// queued, in_progress, completed…
    pub status: String,
    /// success, failure, cancelled… (when completed)
    pub conclusion: String,
    pub url: String,
    /// ms since epoch.
    pub at: u64,
}

impl Run {
    pub fn running(&self) -> bool {
        self.status != "completed"
    }
}

/// The repository's latest workflow runs (needs `gh`, signed in).
pub fn runs(who: &Who, root: &str) -> Result<Vec<Run>, String> {
    who.ready()?;
    let out = who.run(
        &PathBuf::from(root),
        "gh",
        &[
            "run",
            "list",
            "--limit",
            "15",
            "--json",
            "workflowName,displayTitle,headBranch,headSha,status,conclusion,url,createdAt",
        ],
    )?;
    Ok(parse_runs(&out))
}

fn parse_runs(json: &str) -> Vec<Run> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let s = |r: &serde_json::Value, k: &str| {
        r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|r| Run {
                    workflow: s(r, "workflowName"),
                    title: s(r, "displayTitle"),
                    branch: s(r, "headBranch"),
                    sha: s(r, "headSha"),
                    status: s(r, "status"),
                    conclusion: s(r, "conclusion"),
                    url: s(r, "url"),
                    at: iso_ms(&s(r, "createdAt")),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The runs worth showing: for the current commit, the latest one per branch or tag (a
/// push to main and the release tag on the same commit give two), else the latest run of
/// the branch. Two at most.
pub fn runs_to_show(all: &[Run], st: &GitState) -> Vec<Run> {
    let mut out: Vec<Run> = vec![];
    for r in all
        .iter()
        .filter(|r| !st.head.is_empty() && r.sha == st.head)
    {
        if !out.iter().any(|o| o.branch == r.branch) {
            out.push(r.clone());
        }
    }
    if out.is_empty()
        && let Some(r) = all.iter().find(|r| r.branch == st.branch)
    {
        out.push(r.clone());
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.at));
    out.truncate(2);
    out
}

/// "2026-11-19T08:30:05Z" → ms since epoch (0 when unreadable).
pub fn iso_ms(s: &str) -> u64 {
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(se)) =
        (n(0, 4), n(5, 7), n(8, 10), n(11, 13), n(14, 16), n(17, 19))
    else {
        return 0;
    };
    let days = crate::dates::days_from_civil(y, mo, d);
    ((days * 86400 + h * 3600 + mi * 60 + se).max(0) as u64) * 1000
}

/// Tag, push the tag, then the GitHub release with its notes (when `gh` is there).
pub fn release(
    who: &Who,
    root: &str,
    version: &str,
    notes: &str,
    gh: bool,
) -> Result<String, String> {
    let rd = PathBuf::from(root);
    let v = version.trim();
    if !valid_version(v) {
        return Err(crate::trf!(
            "« {v} » n'est pas un numéro de version (ex. v1.2.0)",
            "« {v} » isn't a version number (e.g. v1.2.0)"
        ));
    }
    // Before the tag: refused after it, the version would be here and nowhere else.
    who.may_push(&rd)?;
    who.git(
        &rd,
        &["tag", "-a", v, "-m", &format!("{v}\n\n{}", notes.trim())],
    )?;
    who.git(&rd, &["push", "origin", v])
        .map_err(|e| who.explain(&rd, e))?;
    if gh {
        // If the build workflow made the release first, only update its notes.
        if who.run(&rd, "gh", &["release", "view", v]).is_ok() {
            who.run(&rd, "gh", &["release", "edit", v, "--notes", notes.trim()])?;
        } else {
            who.run(
                &rd,
                "gh",
                &[
                    "release",
                    "create",
                    v,
                    "--title",
                    v,
                    "--notes",
                    notes.trim(),
                    "--verify-tag",
                ],
            )?;
        }
        return Ok(crate::trf!(
            "Version {v} publiée sur GitHub.",
            "Version {v} published on GitHub."
        ));
    }
    Ok(crate::trf!(
        "Version {v} étiquetée et envoyée (installez « gh » pour créer la page de version).",
        "Version {v} tagged and pushed (install « gh » to also create the release page)."
    ))
}

pub fn valid_version(v: &str) -> bool {
    let n = v.strip_prefix('v').unwrap_or(v);
    let parts: Vec<&str> = n.split('-').next().unwrap_or("").split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// (patch, minor, major) after `last` ("v0.3.1" → v0.3.2, v0.4.0, v1.0.0).
pub fn next_versions(last: Option<&str>) -> [String; 3] {
    let n: Vec<u64> = last
        .map(|l| {
            l.trim_start_matches('v')
                .split('-')
                .next()
                .unwrap_or("")
                .split('.')
                .map(|x| x.parse().unwrap_or(0))
                .collect()
        })
        .unwrap_or_default();
    if n.len() < 3 {
        return ["v0.1.0".into(), "v0.1.0".into(), "v1.0.0".into()];
    }
    [
        format!("v{}.{}.{}", n[0], n[1], n[2] + 1),
        format!("v{}.{}.0", n[0], n[1] + 1),
        format!("v{}.0.0", n[0] + 1),
    ]
}

// ------------------------------------------------------------------- the AI's help

fn diff_for_prompt(rd: &Path) -> String {
    let stat = git(rd, &["diff", "HEAD", "--stat"])
        .or_else(|_| git(rd, &["diff", "--cached", "--stat"]))
        .unwrap_or_default();
    let untracked = git(rd, &["ls-files", "--others", "--exclude-standard"]).unwrap_or_default();
    let mut diff = git(rd, &["diff", "HEAD"]).unwrap_or_default();
    if diff.len() > 14_000 {
        let mut cut = 14_000;
        while !diff.is_char_boundary(cut) {
            cut -= 1;
        }
        diff.truncate(cut);
        diff.push_str(crate::tr!("\n[… diff coupé]", "\n[… diff cut]"));
    }
    let untracked: Vec<&str> = untracked.lines().take(40).collect();
    crate::trf!(
        "Résumé :\n{stat}\nNouveaux fichiers :\n{}\n\nDiff :\n{diff}",
        "Summary:\n{stat}\nNew files:\n{}\n\nDiff:\n{diff}",
        untracked.join("\n")
    )
}

/// A commit message for the current changes, in the style of the recent ones, and the AI
/// that wrote it.
pub fn suggest_commit(st: &GitState, prefer: Option<Tool>) -> Result<(String, Tool), String> {
    let rd = PathBuf::from(&st.root);
    let recent: Vec<String> = st
        .commits
        .iter()
        .take(6)
        .map(|c| format!("- {}", c.subject))
        .collect();
    let prompt = crate::trf!(
        "Écris le message de commit de ces changements.\n\
         Format : une première ligne courte (72 caractères au plus), à l'impératif, qui dit ce qui change ; \
         puis, si utile, une ligne vide et 1 à 3 puces « - » courtes, une ligne chacune, rien de plus. \
         Écris dans la langue des commits récents \
         (français s'il n'y en a pas). Réponds UNIQUEMENT avec le message, sans guillemets ni bloc de code.\n\n\
         Commits récents :\n{}\n\n{}",
        "Write the commit message for these changes.\n\
         Format: a short first line (72 characters at most), in the imperative, saying what changes; \
         then, if useful, a blank line and 1 to 3 short « - » bullets, one line each, nothing more. \
         Write in the language of the recent commits \
         (English if there are none). Answer ONLY with the message, no quotes, no code block.\n\n\
         Recent commits:\n{}\n\n{}",
        if recent.is_empty() {
            crate::tr!("(aucun)", "(none)").into()
        } else {
            recent.join("\n")
        },
        diff_for_prompt(&rd)
    );
    // Putting a diff into words: a lighter model is enough.
    let (answer, by) = crate::sync::ask_light(
        &st.root,
        prompt,
        "Bash(git diff:*),Bash(git status:*),Read",
        4,
        prefer,
    )?;
    Ok((limit_commit(&clean_answer(&answer)), by))
}

/// Body lines a suggested commit message may keep under its title.
const COMMIT_BODY_LINES: usize = 3;

/// Cuts a suggested message down to a title, a blank line and `COMMIT_BODY_LINES` lines, in
/// case the AI says more than asked. Blank lines in the body are dropped. A message the
/// person types is never cut.
fn limit_commit(msg: &str) -> String {
    let mut lines = msg.lines().map(str::trim_end).filter(|l| !l.is_empty());
    let title = lines.next().unwrap_or("").trim_start().to_string();
    let body: Vec<&str> = lines.take(COMMIT_BODY_LINES).collect();
    if body.is_empty() {
        title
    } else {
        format!("{title}\n\n{}", body.join("\n"))
    }
}

/// (version, notes, the AI that wrote them) for the next release, from the commits since
/// the last tag.
pub fn suggest_release(
    st: &GitState,
    prefer: Option<Tool>,
) -> Result<(String, String, Tool), String> {
    let rd = PathBuf::from(&st.root);
    let range = st
        .last_tag
        .as_ref()
        .map(|t| format!("{t}..HEAD"))
        .unwrap_or_else(|| "HEAD".into());
    let log = git(&rd, &["log", &range, "--format=- %s", "-60"]).unwrap_or_default();
    let [patch, minor, major] = next_versions(st.last_tag.as_deref());
    let prompt = crate::trf!(
        "Prépare la prochaine version du projet. Dernière version : {}.\n\
         Choisis le numéro : {patch} pour des corrections seulement, {minor} pour de nouvelles fonctionnalités, \
         {major} pour des changements qui cassent l'existant.\n\
         Réponds UNIQUEMENT ainsi : la première ligne « VERSION: vX.Y.Z », puis les notes de version en Markdown \
         français, courtes : 3 à 8 puces regroupées sous « ### Nouveautés », « ### Corrections » (seulement les \
         sections utiles), en langage clair pour un utilisateur.\n\nCommits depuis la dernière version :\n{log}",
        "Prepare the project's next version. Last version: {}.\n\
         Choose the number: {patch} for fixes only, {minor} for new features, \
         {major} for changes that break what exists.\n\
         Answer ONLY like this: the first line « VERSION: vX.Y.Z », then the release notes in English \
         Markdown, short: 3 to 8 bullets grouped under « ### New », « ### Fixes » (only the useful \
         sections), in plain language for a user.\n\nCommits since the last version:\n{log}",
        st.last_tag.as_deref().unwrap_or("aucune")
    );
    let (answer, by) = crate::sync::ask_light(
        &st.root,
        prompt,
        "Bash(git log:*),Bash(git diff:*),Read",
        4,
        prefer,
    )?;
    let answer = clean_answer(&answer);
    let mut version = minor.clone();
    let mut notes = vec![];
    for l in answer.lines() {
        if let Some(v) = l.trim().strip_prefix("VERSION:") {
            let v = v.trim().trim_matches('`');
            let v = if v.starts_with('v') {
                v.to_string()
            } else {
                format!("v{v}")
            };
            if valid_version(&v) {
                version = v;
            }
        } else {
            notes.push(l);
        }
    }
    Ok((version, notes.join("\n").trim().to_string(), by))
}

fn clean_answer(a: &str) -> String {
    let t = a.trim();
    let t = t
        .strip_prefix("```")
        .map(|r| r.split_once('\n').map(|x| x.1).unwrap_or(r))
        .unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t);
    t.trim().trim_matches('"').trim().to_string()
}

/// A few lines about the repository for the AIs (MCP `get_project_state`).
pub fn for_ai(folder: &str) -> Option<String> {
    let st = state(folder).ok()?;
    let mut s = crate::trf!("Branche {}", "Branch {}", st.branch);
    if let Some(u) = &st.upstream {
        s.push_str(&crate::trf!(
            " (suit {u}, {} en avance, {} en retard)",
            " (tracks {u}, {} ahead, {} behind)",
            st.ahead,
            st.behind
        ));
    }
    s.push_str(&crate::trf!(
        " · {} fichier(s) modifié(s) non enregistré(s)",
        " · {} unsaved changed file(s)",
        st.changes.len()
    ));
    if let Some(t) = &st.last_tag {
        s.push_str(&crate::trf!(
            " · dernière version {t}, {} commit(s) depuis",
            " · last version {t}, {} commit(s) since",
            st.since_tag
        ));
    }
    if let Some(g) = &st.github {
        s.push_str(&format!(" · {g}"));
    }
    for c in st.commits.iter().take(5) {
        s.push_str(&format!("\n- {} {}", c.hash, c.subject));
    }
    Some(s)
}

/// A branch of the repository as the Versions card lists it, compared with the main one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Branch {
    pub name: String,
    /// It exists here, and on the remote (origin).
    pub local: bool,
    pub remote: bool,
    /// The branch checked out in the project's folder.
    pub current: bool,
    /// The main branch itself (see `main_branch`).
    pub main: bool,
    /// Its commits whose change isn't in main (`git cherry`: a commit copied to main with the
    /// same change counts as there), the most of its local and remote copies.
    pub missing: u32,
    /// Commits of main it doesn't have.
    pub behind: u32,
    /// The local branch and its copy on the remote point to different commits.
    pub out_of_sync: bool,
    /// Its newest commit: when (ms) and its title.
    pub last_at: u64,
    pub last_subject: String,
    /// Another folder (a git worktree, such as a session's copy) where it is checked out.
    pub worktree: Option<String>,
}

impl Branch {
    /// The ref to read it from: the local branch, else its copy on the remote.
    pub fn rev(&self) -> String {
        if self.local {
            self.name.clone()
        } else {
            format!("origin/{}", self.name)
        }
    }
}

/// Lines of `git for-each-ref --format=%(refname)%1f%(committerdate:unix)%1f%(subject)` over
/// refs/heads and refs/remotes/origin, as branches with where they are and their newest
/// commit (the newer of the two copies). Sorted by name.
fn parse_refs(out: &str) -> Vec<Branch> {
    let mut list: Vec<Branch> = vec![];
    for l in out.lines() {
        let f: Vec<&str> = l.split('\u{1f}').collect();
        if f.len() < 3 {
            continue;
        }
        let (name, local) = match (
            f[0].strip_prefix("refs/heads/"),
            f[0].strip_prefix("refs/remotes/origin/"),
        ) {
            (Some(n), _) => (n, true),
            (_, Some(n)) if n != "HEAD" => (n, false),
            _ => continue,
        };
        let at = f[1].trim().parse::<u64>().unwrap_or(0) * 1000;
        let i = match list.iter().position(|b| b.name == name) {
            Some(i) => i,
            None => {
                list.push(Branch {
                    name: name.to_string(),
                    ..Default::default()
                });
                list.len() - 1
            }
        };
        let b = &mut list[i];
        if local {
            b.local = true;
        } else {
            b.remote = true;
        }
        if at >= b.last_at {
            b.last_at = at;
            b.last_subject = f[2..].join("\u{1f}");
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// `git worktree list --porcelain`: (folder, branch) of each worktree but the first (the
/// repository's own folder), those on a branch.
fn parse_worktrees(out: &str) -> Vec<(String, String)> {
    let mut found = vec![];
    for (i, block) in out.split("\n\n").enumerate() {
        let mut path = None;
        let mut branch = None;
        for l in block.lines() {
            if let Some(p) = l.strip_prefix("worktree ") {
                path = Some(p.to_string());
            } else if let Some(b) = l.strip_prefix("branch refs/heads/") {
                branch = Some(b.to_string());
            }
        }
        if i > 0
            && let (Some(p), Some(b)) = (path, branch)
        {
            found.push((p, b));
        }
    }
    found
}

/// The commits of `rev` whose change isn't in `base` (`git cherry`, « + » lines).
fn not_in(rd: &Path, base: &str, rev: &str) -> u32 {
    git(rd, &["cherry", base, rev])
        .map(|o| o.lines().filter(|l| l.starts_with('+')).count() as u32)
        .unwrap_or(0)
}

/// Every branch of the repository at `root`, here or on the remote, compared with the main
/// one: the current branch first, then main, then the most recently touched.
pub fn branches(root: &str) -> Result<Vec<Branch>, String> {
    let rd = PathBuf::from(root);
    let out = git(
        &rd,
        &[
            "for-each-ref",
            "--format=%(refname)%1f%(committerdate:unix)%1f%(subject)",
            "refs/heads",
            "refs/remotes/origin",
        ],
    )?;
    let mut list = parse_refs(&out);
    let current = git(&rd, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let has = |n: &str| list.iter().any(|b| b.name == n);
    let main = if !has("main") && has("master") { "master" } else { "main" };
    let base = match list.iter().find(|b| b.name == main) {
        Some(b) => b.rev(),
        None => return Ok(list),
    };
    let trees = git(&rd, &["worktree", "list", "--porcelain"])
        .map(|o| parse_worktrees(&o))
        .unwrap_or_default();
    let tip = |r: &str| git(&rd, &["rev-parse", r]).map(|h| h.trim().to_string()).ok();
    for b in &mut list {
        b.current = b.name == current;
        b.main = b.name == main;
        b.worktree = trees.iter().find(|(_, n)| *n == b.name).map(|(p, _)| p.clone());
        if b.main {
            continue;
        }
        let remote = format!("origin/{}", b.name);
        let local_missing = if b.local { not_in(&rd, &base, &b.name) } else { 0 };
        let remote_missing = if b.remote { not_in(&rd, &base, &remote) } else { 0 };
        b.missing = local_missing.max(remote_missing);
        b.behind = git(&rd, &["rev-list", "--count", &format!("{}..{base}", b.rev())])
            .ok()
            .and_then(|c| c.trim().parse().ok())
            .unwrap_or(0);
        b.out_of_sync = b.local && b.remote && tip(&b.name) != tip(&remote);
    }
    list.sort_by_key(|b| (!b.current, !b.main, std::cmp::Reverse(b.last_at)));
    Ok(list)
}

/// Delete `b` here (`here`: its local branch, and the folder of the worktree holding it when
/// nothing is left unsaved there) and/or on the remote (`there`). Never the main branch, nor
/// here the one checked out in the project's folder.
pub fn delete_branch(
    who: &Who,
    root: &str,
    b: &Branch,
    here: bool,
    there: bool,
) -> Result<String, String> {
    let rd = PathBuf::from(root);
    if b.main {
        return Err(crate::tr!(
            "la branche principale ne se supprime pas d'ici",
            "the main branch isn't deleted from here"
        )
        .into());
    }
    if there && b.remote {
        who.may_push(&rd)?;
    }
    let mut done = vec![];
    if here && b.local {
        if b.current {
            return Err(crate::tr!(
                "c'est la branche du dossier du projet : passez d'abord sur une autre",
                "it's the branch of the project's folder: switch to another one first"
            )
            .into());
        }
        if let Some(wt) = &b.worktree {
            let dirty = git(Path::new(wt), &["status", "--porcelain"])
                .map(|o| !o.trim().is_empty())
                .unwrap_or(false);
            if dirty {
                return Err(crate::trf!(
                    "des modifications non enregistrées restent dans {wt} : rien n'a été supprimé",
                    "unsaved changes are left in {wt}: nothing was deleted"
                ));
            }
            // --force: such a copy may hold folders git won't remove otherwise (vendored
            // submodules); nothing unsaved is in it, checked just above.
            git(&rd, &["worktree", "remove", "--force", wt])?;
        }
        git(&rd, &["branch", "-D", &b.name])?;
        done.push(crate::tr!("ici", "here"));
    }
    if there && b.remote {
        if let Err(e) = who.git(&rd, &["push", "origin", "--delete", &b.name]) {
            // Already gone from GitHub (deleted there by hand, not fetched since): only this
            // folder's copy of its ref is left, dropped below. Any other failure stands.
            let head = format!("refs/heads/{}", b.name);
            let gone = who
                .git(&rd, &["ls-remote", "--heads", "origin", &head])
                .is_ok_and(|o| o.trim().is_empty());
            if !gone {
                return Err(who.explain(&rd, e));
            }
        }
        let _ = git(&rd, &["update-ref", "-d", &format!("refs/remotes/origin/{}", b.name)]);
        done.push(crate::tr!("sur GitHub", "on GitHub"));
    }
    if done.is_empty() {
        return Err(crate::tr!("rien à supprimer", "nothing to delete").into());
    }
    Ok(crate::trf!(
        "Branche {} supprimée {}.",
        "Branch {} deleted {}.",
        b.name,
        done.join(crate::tr!(" et ", " and "))
    ))
}

/// What an AI says of a branch's work: all in main already, or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    InMain,
    Missing,
    Unsure,
}

/// The AI's answer: its first line « VERDICT: OUI | NON | INCERTAIN » (or YES, NO, UNSURE),
/// then a few short lines. No verdict line: unsure, the whole answer kept.
pub fn parse_verdict(answer: &str) -> (Verdict, String) {
    let a = clean_answer(answer);
    let mut lines = a.lines();
    let first = lines.next().unwrap_or("").trim();
    let word = first
        .split_once(':')
        .filter(|(k, _)| k.trim().eq_ignore_ascii_case("verdict"))
        .map(|(_, w)| w.trim().trim_matches('*').trim().to_uppercase());
    let verdict = match word.as_deref() {
        Some("OUI" | "YES") => Verdict::InMain,
        Some("NON" | "NO") => Verdict::Missing,
        _ => Verdict::Unsure,
    };
    let rest = if word.is_some() {
        lines.collect::<Vec<_>>().join("\n")
    } else {
        a.clone()
    };
    (verdict, rest.trim().to_string())
}

/// Ask an AI, read-only, whether all the work of branch `b` is already in `base`: git only
/// sees commits copied as they were, not a squash or a rewritten history.
pub fn ask_in_main(
    root: &str,
    b: &Branch,
    base: &str,
    prefer: Option<Tool>,
) -> Result<(Verdict, String), String> {
    let rd = PathBuf::from(root);
    let rev = b.rev();
    let cherry = git(&rd, &["cherry", "-v", base, &rev]).unwrap_or_default();
    let stat = git(&rd, &["diff", "--stat", &format!("{base}...{rev}")]).unwrap_or_default();
    let cut = |s: &str| s.chars().take(4000).collect::<String>();
    let prompt = crate::trf!(
        "La branche « {rev} » a des commits que git ne retrouve pas tels quels dans « {base} ». \
         Vérifie SANS RIEN MODIFIER si tout son travail est quand même dans {base} (fusion écrasée, \
         commits réécrits, changements refaits autrement) : compare ses changements avec le code de {base} \
         (git diff, git show, git log). \
         Réponds en français, en 4 lignes au plus : la première exactement « VERDICT: OUI », « VERDICT: NON » \
         ou « VERDICT: INCERTAIN », puis ce qui manque dans {base} (commit et fichier) ou pourquoi tout y est.\n\n\
         Commits de la branche (« + » : absent de {base} tel quel, « - » : déjà dedans) :\n{}\n\nFichiers touchés :\n{}",
        "The branch « {rev} » has commits git doesn't find as they are in « {base} ». \
         Check WITHOUT CHANGING ANYTHING whether all its work is in {base} anyway (squash merge, rewritten \
         commits, changes redone another way): compare its changes with the code of {base} \
         (git diff, git show, git log). \
         Answer in English, in 4 lines at most: the first exactly « VERDICT: YES », « VERDICT: NO » \
         or « VERDICT: UNSURE », then what is missing from {base} (commit and file) or why it is all there.\n\n\
         Commits of the branch (« + »: not in {base} as is, « - »: already there):\n{}\n\nFiles touched:\n{}",
        cut(&cherry),
        cut(&stat)
    );
    let (answer, _) = crate::sync::ask_light(
        root,
        prompt,
        "Bash(git diff:*),Bash(git show:*),Bash(git log:*),Bash(git cherry:*),Read,Grep",
        10,
        prefer,
    )?;
    Ok(parse_verdict(&answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names_follow_check_ref_format() {
        for ok in [
            "main",
            "dev",
            "orchestra/auto-orchestra-20261130-085040",
            "feature/a.b",
            "v1.2",
            "a@b",
            "x/@/y",
        ] {
            assert!(valid_branch(ok), "{ok} should be accepted");
        }
        for bad in [
            "",
            "@",
            "a@{1}",
            "@{u}",
            "a//b",
            "a/.b",
            ".hidden",
            "a/b.lock",
            "a.lock/b",
            "a.",
            "a..b",
            "-x",
            "/a",
            "a/",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[b",
            "a\\b",
        ] {
            assert!(!valid_branch(bad), "{bad:?} should be refused");
        }
    }

    #[test]
    fn branch_line() {
        let mut st = GitState::default();
        parse_branch_line("main...origin/main [ahead 2, behind 1]", &mut st);
        assert_eq!(
            (
                st.branch.as_str(),
                st.upstream.as_deref(),
                st.ahead,
                st.behind
            ),
            ("main", Some("origin/main"), 2, 1)
        );
        let mut st = GitState::default();
        parse_branch_line("No commits yet on main", &mut st);
        assert_eq!(st.branch, "main");
    }

    #[test]
    fn repository_names() {
        for ok in [
            "orchestra",
            "Bind-app_mobile.v2",
            "a",
            ".github",
            &"x".repeat(100),
        ] {
            assert!(valid_repo_name(ok), "{ok}");
        }
        for bad in [
            "",
            "-h",
            "--public",
            "a b",
            "owner/name",
            ".",
            "..",
            "café",
            "a;rm",
            "$(x)",
            &"x".repeat(101),
        ] {
            assert!(!valid_repo_name(bad), "{bad}");
        }
        // The names the app proposes pass.
        assert!(valid_repo_name(&repo_name("Bind — app mobile")));
        // Refused before the folder is touched (no git init, no commit).
        let dir = std::env::temp_dir().join(format!("orch-ghname-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(create_github(&Who::computer(&path()), dir.to_str().unwrap(), "", "--help", true).is_err());
        assert!(!dir.join(".git").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_suggested_commit_keeps_a_title_and_three_lines() {
        assert_eq!(limit_commit("Corrige le menu"), "Corrige le menu");
        assert_eq!(limit_commit(""), "");
        assert_eq!(
            limit_commit("Titre\r\n\r\n- a\r\n- b\r\n"),
            "Titre\n\n- a\n- b"
        );
        assert_eq!(
            limit_commit("Titre\n- a\n\n- b\n- c\n- d\n\nEncore un paragraphe."),
            "Titre\n\n- a\n- b\n- c"
        );
    }

    #[test]
    fn versions() {
        assert_eq!(
            next_versions(Some("v0.3.1")),
            ["v0.3.2", "v0.4.0", "v1.0.0"]
        );
        assert_eq!(next_versions(None)[0], "v0.1.0");
        assert!(valid_version("v1.2.3") && valid_version("1.0.0-beta") && !valid_version("v1.2"));
        assert_eq!(
            github_page("git@github.com:bwwwah/orchestra.git").as_deref(),
            Some("https://github.com/bwwwah/orchestra")
        );
        assert_eq!(repo_name("Bind — app mobile"), "bind-app-mobile");
    }

    #[test]
    fn merge_request() {
        let mut st = GitState {
            branches: vec!["master".into(), "dev".into()],
            ..Default::default()
        };
        assert_eq!(main_branch(&st), "master");
        st.remote_branches = vec!["main".into()];
        assert_eq!(main_branch(&st), "main");
        assert_eq!(
            compare_url("https://github.com/o/r", "main", "dev"),
            "https://github.com/o/r/compare/main...dev?expand=1"
        );
        // Refused before anything is pushed.
        let who = Who::computer(&path());
        assert!(request_merge(&who, "/nonexistent", "main", "main", true, false, None).is_err());
        assert!(request_merge(&who, "/nonexistent", "-x", "main", true, false, None).is_err());
    }

    #[test]
    fn runs_and_dates() {
        assert_eq!(iso_ms("1970-01-02T00:00:01Z"), 86_401_000);
        assert_eq!(iso_ms("2026-11-19T00:00:00Z"), 1_795_046_400_000);
        let json = r#"[{"workflowName":"Release","displayTitle":"v0.3.0","headBranch":"v0.3.0","headSha":"abc","status":"in_progress","conclusion":"","url":"u1","createdAt":"2026-11-19T09:00:00Z"},
            {"workflowName":"Release","displayTitle":"Ajoute x","headBranch":"main","headSha":"abc","status":"completed","conclusion":"success","url":"u2","createdAt":"2026-11-19T08:59:00Z"},
            {"workflowName":"Release","displayTitle":"Ancien","headBranch":"main","headSha":"old","status":"completed","conclusion":"failure","url":"u3","createdAt":"2026-11-18T08:00:00Z"}]"#;
        let all = parse_runs(json);
        assert_eq!(all.len(), 3);
        let st = GitState {
            head: "abc".into(),
            branch: "main".into(),
            ..Default::default()
        };
        let shown = runs_to_show(&all, &st);
        assert_eq!(
            shown.iter().map(|r| r.url.as_str()).collect::<Vec<_>>(),
            ["u1", "u2"]
        );
        assert!(shown[0].running());
        let st = GitState {
            head: "new".into(),
            branch: "main".into(),
            ..Default::default()
        };
        assert_eq!(runs_to_show(&all, &st)[0].url, "u2");
        let st = GitState {
            upstream: Some("origin/main".into()),
            ahead: 1,
            behind: 2,
            ..Default::default()
        };
        assert!(describe(&st).contains('1'));
    }

    #[test]
    fn refs_worktrees_and_verdicts_are_read() {
        let refs = "refs/heads/main\u{1f}100\u{1f}Init\n\
                    refs/heads/essai\u{1f}300\u{1f}Essai : a\u{1f}b\n\
                    refs/remotes/origin/HEAD\u{1f}100\u{1f}Init\n\
                    refs/remotes/origin/essai\u{1f}200\u{1f}Ancien\n\
                    refs/remotes/origin/loin\u{1f}50\u{1f}Loin\n\
                    refs/tags/v1\u{1f}1\u{1f}x\n";
        let list = parse_refs(refs);
        let names: Vec<&str> = list.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["essai", "loin", "main"]);
        assert!(list[0].local && list[0].remote);
        assert_eq!((list[0].last_at, list[0].last_subject.as_str()), (300_000, "Essai : a\u{1f}b"));
        assert!(!list[1].local && list[1].remote && list[1].rev() == "origin/loin");
        let wt = "worktree /r\nHEAD 1\nbranch refs/heads/main\n\n\
                  worktree /w/a\nHEAD 2\nbranch refs/heads/essai\n\n\
                  worktree /w/b\nHEAD 3\ndetached\n";
        assert_eq!(parse_worktrees(wt), vec![("/w/a".to_string(), "essai".to_string())]);
        assert_eq!(parse_verdict("VERDICT: OUI\nfusion écrasée 391beb3").0, Verdict::InMain);
        assert_eq!(parse_verdict("```\nverdict : **no**\nmanque a.rs\n```"), (Verdict::Missing, "manque a.rs".into()));
        assert_eq!(parse_verdict("Je ne sais pas"), (Verdict::Unsure, "Je ne sais pas".into()));
    }

    #[test]
    fn real_repo() {
        let dir = std::env::temp_dir().join(format!("orch-git-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let d = dir.display().to_string();
        assert!(state(&d).is_err());
        let _ = crate::proc::command("git")
            .args(["config", "--global", "user.email"])
            .output();
        let who = Who::computer(&path());
        if init(&who, &d).is_err() {
            // No git identity on this machine: nothing more to check.
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        std::fs::write(dir.join("b.txt"), "y").unwrap();
        let st = state(&d).unwrap();
        assert_eq!(st.branch, "main");
        assert_eq!(st.changes.len(), 1);
        assert_eq!(st.commits.len(), 1);
        assert_eq!(st.branches, vec!["main".to_string()]);
        commit(&who, &st.root, "Ajoute b").unwrap();
        switch(&st.root, "essai", true).unwrap();
        assert_eq!(state(&d).unwrap().branch, "essai");
        switch(&st.root, "main", false).unwrap();
        assert!(switch(&st.root, "a b", true).is_err());
        let st = state(&d).unwrap();
        assert!(st.changes.is_empty());
        assert_eq!(st.since_tag, 2);
        // « essai » has nothing main hasn't: deleted here; main and the current one never.
        let list = branches(&st.root).unwrap();
        assert_eq!(list[0].name, "main");
        assert!(list[0].current && list[0].main);
        let essai = list.iter().find(|b| b.name == "essai").unwrap().clone();
        assert_eq!((essai.missing, essai.local, essai.remote), (0, true, false));
        assert!(delete_branch(&who, &st.root, &list[0], true, true).is_err());
        delete_branch(&who, &st.root, &essai, true, false).unwrap();
        // A branch with its own commit: counted as missing from main.
        switch(&st.root, "travail", true).unwrap();
        std::fs::write(dir.join("c.txt"), "z").unwrap();
        commit(&who, &st.root, "Ajoute c").unwrap();
        switch(&st.root, "main", false).unwrap();
        let list = branches(&st.root).unwrap();
        assert_eq!(list.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["main", "travail"]);
        assert_eq!(list[1].missing, 1);
        assert_eq!(list[1].last_subject, "Ajoute c");
        // On a remote too: deleted there only, then here only.
        let bare = std::env::temp_dir().join(format!("orch-git-remote-{}", std::process::id()));
        let rd = Path::new(&st.root);
        git(rd, &["init", "--bare", "-q", &bare.display().to_string()]).unwrap();
        git(rd, &["remote", "add", "origin", &bare.display().to_string()]).unwrap();
        git(rd, &["push", "-q", "origin", "main", "travail"]).unwrap();
        let travail = branches(&st.root).unwrap().into_iter().find(|b| b.name == "travail").unwrap();
        assert!(travail.local && travail.remote && !travail.out_of_sync);
        delete_branch(&who, &st.root, &travail, false, true).unwrap();
        git(rd, &["fetch", "-q", "--prune", "origin"]).unwrap();
        let travail = branches(&st.root).unwrap().into_iter().find(|b| b.name == "travail").unwrap();
        assert!(travail.local && !travail.remote);
        delete_branch(&who, &st.root, &travail, true, false).unwrap();
        assert!(branches(&st.root).unwrap().iter().all(|b| b.name != "travail"));
        // Deleted on the remote by hand, its ref still here: deleting it there just drops it.
        switch(&st.root, "vieille", true).unwrap();
        switch(&st.root, "main", false).unwrap();
        git(rd, &["push", "-q", "origin", "vieille"]).unwrap();
        git(&bare, &["branch", "-D", "vieille"]).unwrap();
        let vieille = branches(&st.root).unwrap().into_iter().find(|b| b.name == "vieille").unwrap();
        assert!(vieille.remote);
        delete_branch(&who, &st.root, &vieille, false, true).unwrap();
        let vieille = branches(&st.root).unwrap().into_iter().find(|b| b.name == "vieille").unwrap();
        assert!(vieille.local && !vieille.remote);
        let _ = std::fs::remove_dir_all(&bare);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
