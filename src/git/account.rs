//! The GitHub account each project works with, among those `gh` knows on this computer.
//!
//! `gh` has one active account for the whole computer, and git the computer's own sign-in. A
//! project with an account of its own gets a small `gh` settings folder instead
//! (`accounts/gh-<login>`), named to `gh` and git by the environment of the commands Orchestra
//! starts: nothing changes for the person's other terminals. The sign-in stays where `gh`
//! keeps it (the system keyring): no token is read, written or shown here.
//!
//! The choice is in `<data>/github-accounts.json`, by project: like the AIs' accounts
//! (`accounts`), it belongs to the computer, never to a project others may receive. In a file
//! of its own: an older Orchestra, rewriting `accounts.json`, would drop it, and the project
//! would silently go back to the computer's account.

use super::{owner, path, run_vars};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const HOST: &str = "github.com";

/// An account chosen for a project, and who signs its commits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub login: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Choices {
    /// By project (page id); absent: the computer's account.
    #[serde(default)]
    projects: BTreeMap<String, Account>,
}

fn file() -> PathBuf {
    crate::store::data_dir().join("github-accounts.json")
}

fn read(file: &Path) -> Result<Choices, String> {
    let bad = |e: String| {
        crate::trf!(
            "choix des comptes GitHub illisible : {e}",
            "unreadable choice of GitHub accounts: {e}"
        )
    };
    match std::fs::read(file) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| bad(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Choices::default()),
        Err(e) => Err(bad(e.to_string())),
    }
}

/// The account chosen for `project`; None: the computer's.
pub fn chosen(project: &str) -> Result<Option<Account>, String> {
    Ok(read(&file())?.projects.remove(project))
}

fn save(file: &Path, project: &str, account: Option<Account>) -> Result<(), String> {
    let _lock = crate::store::lock_file(file);
    let mut all = read(file)?;
    match account {
        Some(a) => all.projects.insert(project.to_string(), a),
        None => all.projects.remove(project),
    };
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    crate::store::write_atomic(file, text.as_bytes()).map_err(|e| e.to_string())
}

/// Make `project` work with the account `login`, once `gh` is seen to be signed in to it;
/// None: with the computer's again. Asks GitHub who it is: call it off the UI thread.
pub fn choose(project: &str, login: Option<&str>) -> Result<(), String> {
    choose_in(&file(), &crate::accounts::root(), &path(), project, login)
}

fn choose_in(
    file: &Path,
    root: &Path,
    path: &str,
    project: &str,
    login: Option<&str>,
) -> Result<(), String> {
    let Some(login) = login else {
        return save(file, project, None);
    };
    let bare = Account {
        login: login.to_string(),
        ..Default::default()
    };
    let who = Who::on(root, path, &bare, "")?;
    who.ready()?;
    save(file, project, Some(who.identity()?))
}

/// The accounts `gh` is signed in to on this computer, the active one first.
pub fn known() -> Result<Vec<String>, String> {
    known_on(&path())
}

fn known_on(path: &str) -> Result<Vec<String>, String> {
    let gh = crate::sync::which("gh", path).ok_or_else(no_gh)?;
    let mut c = crate::proc::command(gh);
    c.args(["auth", "status", "--hostname", HOST])
        .env("PATH", path)
        .env("GH_PROMPT_DISABLED", "1")
        // Accounts, not a token exported in the environment.
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .stdin(Stdio::null());
    // Orchestra started by a session of a project with its own account: not that one's folder.
    if ours("GH_CONFIG_DIR").is_some() {
        c.env_remove("GH_CONFIG_DIR");
    }
    let o = c.output().map_err(|e| format!("gh : {e}"))?;
    // One expired account sends the whole list to the errors.
    let said = String::from_utf8_lossy(&o.stdout) + String::from_utf8_lossy(&o.stderr);
    Ok(parse_known(&said))
}

/// `gh auth status`: "✓ Logged in to github.com account ada (keyring)", then its details,
/// such as "- Active account: true".
fn parse_known(said: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for l in said.lines() {
        if let Some((_, rest)) = l.split_once(&format!("{HOST} account ")) {
            let login = rest.split_whitespace().next().unwrap_or("");
            if owner::valid_owner(login) && !found.iter().any(|f| f == login) {
                found.push(login.to_string());
            }
        } else if l.trim() == "- Active account: true"
            && let Some(active) = found.pop()
        {
            found.insert(0, active);
        }
    }
    found
}

fn no_gh() -> String {
    crate::tr!(
        "l'outil de GitHub, « gh », n'est pas installé",
        "GitHub's tool, « gh », isn't installed"
    )
    .into()
}

/// The value of the variable `var` when it names a folder or a file made here.
fn ours(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.starts_with(crate::accounts::root()))
}

/// The person's own git settings, read before the account's.
fn usual_git_files() -> Vec<PathBuf> {
    if let Some(f) = std::env::var_os("GIT_CONFIG_GLOBAL")
        && ours("GIT_CONFIG_GLOBAL").is_none()
    {
        return vec![PathBuf::from(f)];
    }
    let home = dirs::home_dir().unwrap_or_default();
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    vec![xdg.join("git").join("config"), home.join(".gitconfig")]
}

/// Who git and `gh` work as: the computer's account, or the one a project chose.
#[derive(Clone, Debug, Default)]
pub struct Who {
    /// Empty: the computer's.
    account: Account,
    path: String,
    root: PathBuf,
    vars: Vec<(&'static str, String)>,
}

impl Who {
    /// The computer's account, its programs looked for on `path`.
    pub(super) fn computer(path: &str) -> Who {
        Who {
            path: path.to_string(),
            ..Default::default()
        }
    }

    /// `account`, its folder made again under `root`. `toward`: the owner of the repository
    /// it works on (empty: not known).
    fn on(root: &Path, path: &str, account: &Account, toward: &str) -> Result<Who, String> {
        // Both are written in git's settings, one of them in a command.
        if !owner::valid_owner(&account.login) {
            return Err(crate::tr!("compte GitHub illisible", "unreadable GitHub account").into());
        }
        let toward = if owner::valid_owner(toward) { toward } else { "" };
        let home = root.join(format!("gh-{}", account.login));
        let git = match toward {
            "" => home.join("gitconfig"),
            o => home.join(format!("gitconfig-{o}")),
        };
        let hosts = format!(
            "{HOST}:\n    git_protocol: https\n    users:\n        \"{0}\":\n    user: \"{0}\"\n",
            account.login
        );
        crate::accounts::private_dir(&home).map_err(|e| e.to_string())?;
        // Written each time and never read back: a sign-in done in this folder by mistake
        // would put another account, or a token, there.
        for (file, text) in [
            (home.join("config.yml"), "version: \"1\"\n".to_string()),
            (home.join("hosts.yml"), hosts),
            (git.clone(), git_settings(account, toward, &usual_git_files())),
        ] {
            crate::store::write_atomic(&file, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        Ok(Who {
            account: account.clone(),
            path: path.to_string(),
            root: root.to_path_buf(),
            vars: vec![
                ("GH_CONFIG_DIR", home.display().to_string()),
                ("GIT_CONFIG_GLOBAL", git.display().to_string()),
                // They would go before the account; empty counts as absent.
                ("GH_TOKEN", String::new()),
                ("GITHUB_TOKEN", String::new()),
            ],
        })
    }

    /// The same, about to work on a repository of `owner`.
    pub(super) fn toward(&self, owner: &str) -> Result<Who, String> {
        if self.login().is_empty() {
            return Ok(self.clone());
        }
        Who::on(&self.root, &self.path, &self.account, owner)
    }

    /// The account's name on GitHub; empty: the computer's, whichever it is.
    pub fn login(&self) -> &str {
        &self.account.login
    }

    pub(super) fn run(&self, dir: &Path, bin: &str, args: &[&str]) -> Result<String, String> {
        run_vars(&self.path, &self.vars, dir, bin, args)
    }

    pub fn git(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        self.run(dir, "git", args)
    }

    /// Whether `gh` still holds the account's sign-in. Looked at before anything that
    /// publishes: without it, `gh` would answer with another account's, and say nothing.
    pub fn ready(&self) -> Result<(), String> {
        let login = self.login();
        if login.is_empty() {
            return Ok(());
        }
        let gh = crate::sync::which("gh", &self.path).ok_or_else(no_gh)?;
        let held = crate::proc::command(gh)
            .args(["auth", "token", "--hostname", HOST, "--user", login])
            .envs(self.vars.iter().map(|(k, v)| (k, v)))
            .env("PATH", &self.path)
            .stdin(Stdio::null())
            // The answer is the token: only whether there is one matters.
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !held {
            return Err(crate::trf!(
                "gh n'a pas la connexion du compte GitHub « {login} » dans le trousseau de cet ordinateur. Reconnectez-le dans un terminal avec « gh auth login », ou choisissez un autre compte dans les réglages du projet",
                "gh doesn't have the sign-in of the GitHub account « {login} » in this computer's keyring. Sign in again in a terminal with « gh auth login », or choose another account in the project's settings"
            ));
        }
        // A git too old for GIT_CONFIG_GLOBAL would go on with the computer's account.
        let seen = self.git(&std::env::temp_dir(), &["config", "--get", "orchestra.account"]);
        if seen.as_deref().map(str::trim) != Ok(login) {
            return Err(crate::tr!(
                "git est trop ancien pour travailler avec un compte par projet (2.32 ou plus requis)",
                "git is too old to work with an account per project (2.32 or later needed)"
            )
            .into());
        }
        Ok(())
    }

    /// Whether `gh` can work for it.
    pub(super) fn signed_in(&self) -> bool {
        if self.login().is_empty() {
            return self.run(&std::env::temp_dir(), "gh", &["auth", "status"]).is_ok();
        }
        self.ready().is_ok()
    }

    /// The account with its name and address for the commits: the public address, else the
    /// one GitHub gives to those who hide theirs.
    fn identity(&self) -> Result<Account, String> {
        let said = self.run(&std::env::temp_dir(), "gh", &["api", "user"])?;
        let v: serde_json::Value = serde_json::from_str(&said).unwrap_or_default();
        let text = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let (Some(login), Some(id)) = (text("login"), v["id"].as_u64()) else {
            return Err(crate::tr!("compte GitHub illisible", "unreadable GitHub account").into());
        };
        if !login.eq_ignore_ascii_case(self.login()) {
            return Err(crate::trf!(
                "gh répond avec le compte « {login} » au lieu de « {} »",
                "gh answers with the account « {login} » instead of « {} »",
                self.login()
            ));
        }
        Ok(Account {
            login: self.login().to_string(),
            name: text("name").unwrap_or(login).to_string(),
            email: text("email")
                .map(str::to_string)
                .unwrap_or_else(|| format!("{id}+{login}@users.noreply.github.com")),
        })
    }

    /// Before a push from `dir`: that the account chosen may write to the repository, whose
    /// name is returned. None when it can't be told (the computer's account, a repository
    /// elsewhere than on github.com, GitHub out of reach): git's own answer then stands.
    pub fn may_push(&self, dir: &Path) -> Result<Option<String>, String> {
        if self.login().is_empty() {
            return Ok(None);
        }
        self.ready()?;
        let url = self.git(dir, &["remote", "get-url", "--push", "origin"]);
        let Some((_, repo)) = url.ok().and_then(|u| on_github(&u)) else {
            return Ok(None);
        };
        let asked = format!("repos/{repo}");
        match self.run(dir, "gh", &["api", &asked, "--jq", ".permissions.push"]) {
            Ok(yes) if yes.trim() == "true" => Ok(Some(repo)),
            Ok(no) if no.trim() == "false" => Err(crate::trf!(
                "le compte GitHub « {} » peut lire « {repo} », mais pas y envoyer : demandez ce droit à son propriétaire, ou choisissez un autre compte dans les réglages du projet",
                "the GitHub account « {} » can read « {repo} », but not push to it: ask its owner for that right, or choose another account in the project's settings",
                self.login()
            )),
            Err(e) if no_access(&e) => Err(self.refused(&repo, &e)),
            _ => Ok(None),
        }
    }

    fn refused(&self, repo: &str, err: &str) -> String {
        let owner = repo.split('/').next().unwrap_or_default();
        let told = owner::explain(owner, err.to_string());
        if told.contains("SSO") || told.contains("GitHub CLI") {
            return told;
        }
        crate::trf!(
            "le compte GitHub « {} » n'a pas accès à « {repo} », ou ce dépôt n'existe pas : choisissez un autre compte dans les réglages du projet. Réponse de GitHub : {err}",
            "the GitHub account « {} » has no access to « {repo} », or this repository doesn't exist: choose another account in the project's settings. GitHub's answer: {err}",
            self.login()
        )
    }

    /// The error `err` of a git command run from `dir`, with the account it was refused to.
    pub(super) fn explain(&self, dir: &Path, err: String) -> String {
        let url = self.git(dir, &["config", "--get", "remote.origin.url"]);
        let Some((_, repo)) = url.ok().and_then(|u| on_github(&u)).filter(|_| no_access(&err))
        else {
            return err;
        };
        if !self.login().is_empty() {
            return self.refused(&repo, &err);
        }
        crate::trf!(
            "le compte GitHub de cet ordinateur n'a pas accès à « {repo} » : choisissez-en un autre dans les réglages du projet, « Compte GitHub ». Réponse de git : {err}",
            "this computer's GitHub account has no access to « {repo} »: choose another one in the project's settings, « GitHub account ». git's answer: {err}"
        )
    }
}

/// GitHub or git refuses the account, rather than something else going wrong.
fn no_access(err: &str) -> bool {
    let low = err.to_lowercase();
    [
        "http 401",
        "http 403",
        "http 404",
        "error: 403",
        "repository not found",
        "permission to ",
        "permission denied (publickey",
        "authentication failed",
        "could not read username",
        "saml",
    ]
    .iter()
    .any(|s| low.contains(s))
}

/// What comes before "owner/repo" in the address of a repository on github.com, and that name.
fn on_github(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let at = ["github.com/", "github.com:443/", "github.com:"]
        .iter()
        .find_map(|h| url.find(h).map(|i| i + h.len()))?;
    let (base, repo) = url.split_at(at);
    let user = base
        .strip_prefix("https://")
        .or_else(|| base.strip_prefix("ssh://"))
        .unwrap_or(base);
    let user = ["github.com/", "ssh.github.com:443/", "github.com:"]
        .iter()
        .find_map(|h| user.strip_suffix(h))?;
    let named = user.is_empty() || user.strip_suffix('@').is_some_and(owner::valid_owner);
    let repo = repo.trim_end_matches('/').trim_end_matches(".git");
    let (o, name) = repo.split_once('/')?;
    (named && owner::valid_owner(o) && super::valid_repo_name(name))
        .then(|| (base.to_string(), repo.to_string()))
}

/// A path as git's settings quote it.
fn quoted(p: &Path) -> String {
    let p = p.display().to_string();
    format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Git's settings for `account`: the person's own (`usual`), then what makes github.com answer
/// to this account. The repository's own settings still come last, its `user.email` included.
fn git_settings(account: &Account, toward: &str, usual: &[PathBuf]) -> String {
    let login = &account.login;
    let mut s = String::from("# Orchestra (src/git/account.rs), written again each time.\n[include]\n");
    for f in usual {
        s += &format!("\tpath = {}\n", quoted(f));
    }
    s += &format!("[orchestra]\n\taccount = {login}\n");
    let clean = |t: &str| {
        let t: String = t.chars().filter(|c| !c.is_control()).collect();
        t.replace('\\', "\\\\").replace('"', "\\\"")
    };
    if !account.email.is_empty() {
        let (name, email) = (clean(&account.name), clean(&account.email));
        s += &format!("[user]\n\tname = \"{name}\"\n\temail = \"{email}\"\n");
    }
    // The empty helper forgets those before it: the computer's sign-in neither answers nor is
    // replaced. `--user` rather than gh's own helper: it fails when the account is signed out,
    // where the other gives the active account's token. It goes from gh to git.
    s += &format!(
        "[credential \"https://{HOST}\"]\n\thelper =\n\thelper = \"!f() {{ test \\\"$1\\\" = get || exit 0; \
         t=$(gh auth token --hostname {HOST} --user {login}) && echo username={login} && \
         echo \\\"password=$t\\\"; }}; f\"\n"
    );
    // An SSH key belongs to one account, the computer's: these repositories go through HTTPS.
    s += &format!("[url \"https://{HOST}/\"]\n");
    let ssh = [
        format!("git@{HOST}:"),
        format!("ssh://git@{HOST}/"),
        format!("ssh://git@ssh.{HOST}:443/"),
    ];
    for from in &ssh {
        s += &format!("\tinsteadOf = {from}\n\tpushInsteadOf = {from}\n");
    }
    // The person's settings may send https to SSH: git follows the longest address, and the
    // owner's is longer than theirs.
    if !toward.is_empty() {
        s += &format!("[url \"https://{HOST}/{toward}/\"]\n");
        for from in ssh.iter().chain([&format!("https://{HOST}/")]) {
            s += &format!("\tinsteadOf = {from}{toward}/\n\tpushInsteadOf = {from}{toward}/\n");
        }
    }
    s
}

/// The owner of the repository `dir` is linked to; empty when there is none on GitHub.
fn owner_of(path: &str, dir: &Path) -> String {
    run_vars(path, &[], dir, "git", &["config", "--get", "remote.origin.url"])
        .ok()
        .and_then(|u| on_github(&u))
        .and_then(|(_, repo)| repo.split('/').next().map(str::to_string))
        .unwrap_or_default()
}

/// Who `project` works as, in `dir`, a folder of its repository. An error rather than the
/// computer's account when the choice can't be read.
pub fn of_project(project: &str, dir: &Path) -> Result<Who, String> {
    of_choice(chosen(project)?, dir)
}

fn of_choice(choice: Option<Account>, dir: &Path) -> Result<Who, String> {
    let path = path();
    match choice {
        Some(a) => Who::on(&crate::accounts::root(), &path, &a, &owner_of(&path, dir)),
        None => Ok(Who::computer(&path)),
    }
}

/// `of_project` for work known only by its folder.
pub fn of_folder(dir: &Path) -> Result<Who, String> {
    let mut all = read(&file())?;
    // The workspace is read only when a choice may change the answer.
    if all.projects.is_empty() {
        return Ok(Who::computer(&path()));
    }
    let ws = crate::store::load();
    if let Some(why) = crate::store::stand_in_problem(&ws) {
        return Err(why);
    }
    let choice = crate::accounts::project_of(&ws, dir).and_then(|p| all.projects.remove(p));
    of_choice(choice, dir)
}

/// The environment of an AI's session working as `who`. Signed out, its `gh` says so instead
/// of answering with another account; git already does (`git_settings`).
pub fn session_vars(who: &Who) -> Result<Vec<(&'static str, String)>, String> {
    let mut vars = who.vars.clone();
    if who.ready().is_err() {
        let none = who.root.join("gh-signed-out");
        crate::accounts::private_dir(&none).map_err(|e| e.to_string())?;
        for (k, v) in &mut vars {
            if *k == "GH_CONFIG_DIR" {
                *v = none.display().to_string();
            }
        }
    }
    Ok(vars)
}

#[cfg(test)]
mod tests;
