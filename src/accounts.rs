//! Several accounts for one AI on this computer (personal, work, a client's): besides the usual
//! one, the folder the AI uses by itself (`usual_home`), each account has a configuration
//! folder of its own, named to the AI by the variable it reads (`home_var`): its sign-in, its
//! settings and its sessions are there.
//!
//! The list is in `<data>/accounts.json`, for every space: an account belongs to the computer,
//! never to a workspace file that others may receive. No password or token is written in it.
//!
//! Only the AIs that take their whole configuration folder from a variable can have several
//! accounts: GitHub Copilot CLI signs in with GitHub's account of the computer, and
//! Antigravity CLI has no such variable.
//!
//! Mistral Vibe keeps its key in the system keyring under one fixed name, whatever its folder
//! (`vibe/utils/keyring.py`): two folders would share the first account's. The key of an
//! added account is kept by Orchestra instead (`secret`) and handed over in the environment,
//! which Vibe reads first.

use crate::auto::Agent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub agent: Agent,
    /// What the person calls it: « perso », « travail »…
    pub name: String,
    /// Its configuration folder. Written whole, as made: Claude Code names the sign-in kept in
    /// the keychain after the very text of this path (one more `/` at the end is another
    /// account), so it stays where it is when the data folder moves.
    pub home: PathBuf,
}

/// The accounts added on this computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Accounts {
    #[serde(default)]
    accounts: Vec<Account>,
    /// The account each AI (by `Ai::key`) works with by default; absent: the usual one.
    #[serde(default)]
    chosen: BTreeMap<String, String>,
    /// The projects (by page id) with a choice of their own: for each AI, an account's id or
    /// `USUAL`. Here rather than in the project, which others may receive.
    #[serde(default)]
    projects: BTreeMap<String, BTreeMap<String, String>>,
}

/// The id standing for an AI's usual account, for a project that keeps it whatever the default.
pub const USUAL: &str = "usual";

/// The variable naming the AI's configuration folder; None: it can't have several accounts.
pub fn home_var(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::ClaudeCode => Some("CLAUDE_CONFIG_DIR"),
        Agent::Codex => Some("CODEX_HOME"),
        Agent::Vibe => Some("VIBE_HOME"),
        Agent::Antigravity | Agent::Copilot => None,
    }
}

/// The folder of the AI's usual account, the one it uses without Orchestra: the person's own
/// variable, else its default. Orchestra started by a session of an added account (its MCP
/// server) inherits that account's folder: not the usual one.
pub fn usual_home(agent: Agent) -> PathBuf {
    let set = home_var(agent)
        .and_then(std::env::var_os)
        .map(PathBuf::from);
    usual_home_from(agent, set, &list())
}

fn usual_home_from(agent: Agent, set: Option<PathBuf>, added: &[Account]) -> PathBuf {
    set.filter(|d| !added.iter().any(|a| a.home == *d))
        .unwrap_or_else(|| {
            dirs::home_dir().unwrap_or_default().join(match agent {
                Agent::ClaudeCode => ".claude",
                Agent::Codex => ".codex",
                Agent::Vibe => ".vibe",
                Agent::Antigravity => ".gemini",
                Agent::Copilot => ".copilot",
            })
        })
}

/// The added account this process was started on (by one of its sessions: the MCP server, the
/// status line); None: the usual one. An error when the list can't tell.
pub fn inherited(agent: Agent) -> Result<Option<Account>, String> {
    let set = home_var(agent)
        .and_then(std::env::var_os)
        .map(PathBuf::from);
    match set {
        Some(dir) => Ok(named_by(agent, &dir, try_list()?)),
        None => Ok(None),
    }
}

fn named_by(agent: Agent, dir: &Path, added: Vec<Account>) -> Option<Account> {
    added
        .into_iter()
        .find(|a| a.agent == agent && a.home == dir)
}

/// Every configuration folder of the AI: its usual account's, then the added ones'.
pub fn homes(agent: Agent) -> Vec<PathBuf> {
    let mut all = vec![usual_home(agent)];
    all.extend(
        list()
            .into_iter()
            .filter(|a| a.agent == agent)
            .map(|a| a.home),
    );
    all
}

/// The folder holding those of the accounts made here.
pub fn root() -> PathBuf {
    crate::store::data_dir().join("accounts")
}

fn file() -> PathBuf {
    crate::store::data_dir().join("accounts.json")
}

/// The list at `path`: empty when there is none yet, an error when it can't be read (taken for
/// empty, the next account added would erase the others, and sessions would silently go back
/// to the usual account).
fn read(path: &Path) -> Result<Accounts, String> {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| {
            crate::trf!(
                "liste des comptes illisible : {e}",
                "unreadable list of accounts: {e}"
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Accounts::default()),
        Err(e) => Err(crate::trf!(
            "liste des comptes illisible : {e}",
            "unreadable list of accounts: {e}"
        )),
    }
}

/// The accounts added on this computer, the usual ones left out.
pub fn list() -> Vec<Account> {
    try_list().unwrap_or_default()
}

/// `list`, or why it can't be read.
pub fn try_list() -> Result<Vec<Account>, String> {
    read(&file()).map(|a| a.accounts)
}

/// The account the AI works with in `project` (a page's id): the project's own choice, else
/// the AI's default; None: its usual one. An error rather than another account when the one
/// chosen can't be used: work never goes to an account the person didn't choose.
pub fn chosen(agent: Agent, project: Option<&str>) -> Result<Option<Account>, String> {
    chosen_in(&read(&file())?, agent, project)
}

/// `chosen` for work known only by its folder: the project's, or a session's copy of it.
pub fn chosen_for_folder(agent: Agent, folder: &Path) -> Result<Option<Account>, String> {
    let all = read(&file())?;
    let key = agent.ai().key();
    // The workspace is read only when a project's choice may change the answer.
    if !all.projects.values().any(|p| p.contains_key(key)) {
        return chosen_in(&all, agent, None);
    }
    let ws = crate::store::load();
    if let Some(why) = crate::store::stand_in_problem(&ws) {
        return Err(why);
    }
    chosen_in(&all, agent, project_of(&ws, folder))
}

/// The project `folder` is worked on for: the one a session's copy was made from, else the
/// one whose folder holds it.
pub fn project_of<'a>(ws: &'a crate::model::Workspace, folder: &Path) -> Option<&'a str> {
    ws.runs
        .iter()
        .rev()
        .find(|r| {
            !r.worktree.is_empty() && r.worktree != r.root && folder.starts_with(&r.worktree)
        })
        .map(|r| r.project.as_str())
        .or_else(|| ws.project_for_path(folder).map(|p| p.id.as_str()))
}

fn chosen_in(
    all: &Accounts,
    agent: Agent,
    project: Option<&str>,
) -> Result<Option<Account>, String> {
    let key = agent.ai().key();
    let own = project
        .and_then(|p| all.projects.get(p))
        .and_then(|p| p.get(key));
    match own.or_else(|| all.chosen.get(key)) {
        Some(id) if id != USUAL => usable(&all.accounts, agent, id).map(Some),
        _ => Ok(None),
    }
}

/// The added account `id` of the AI, to work on it again (a terminal reopened at the next
/// start).
pub fn added(agent: Agent, id: &str) -> Result<Account, String> {
    usable(&read(&file())?.accounts, agent, id)
}

fn usable(accounts: &[Account], agent: Agent, id: &str) -> Result<Account, String> {
    let Some(a) = accounts.iter().find(|a| a.agent == agent && a.id == id) else {
        return Err(crate::trf!(
            "le compte choisi pour {} n'existe plus",
            "the account chosen for {} no longer exists",
            agent.label()
        ));
    };
    if !a.home.is_dir() {
        return Err(crate::trf!(
            "le dossier du compte « {} » ({}) est introuvable",
            "the folder of the account “{}” ({}) can't be found",
            a.name,
            agent.label()
        ));
    }
    Ok(a.clone())
}

/// The choice made for an AI that has several accounts, for the menus.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub agent: Agent,
    /// The added ones.
    pub accounts: Vec<Account>,
    /// An account's id, or `USUAL`.
    pub default: String,
    /// The same for the project asked about; None: it follows the default.
    pub project: Option<String>,
}

impl Choice {
    /// What the account `id` is called.
    pub fn name(&self, id: &str) -> &str {
        match self.accounts.iter().find(|a| a.id == id) {
            Some(a) => &a.name,
            None if id == USUAL => crate::tr!("habituel", "usual"),
            None => crate::tr!("introuvable", "not found"),
        }
    }
}

/// The choice made for each AI with added accounts, by default and in `project`.
pub fn choices(project: Option<&str>) -> Vec<Choice> {
    choices_in(&read(&file()).unwrap_or_default(), project)
}

fn choices_in(all: &Accounts, project: Option<&str>) -> Vec<Choice> {
    let own = project.and_then(|p| all.projects.get(p));
    let of = |agent: Agent| {
        let key = agent.ai().key();
        let accounts: Vec<Account> = all
            .accounts
            .iter()
            .filter(|a| a.agent == agent)
            .cloned()
            .collect();
        let default = all.chosen.get(key).cloned();
        (!accounts.is_empty()).then(|| Choice {
            agent,
            accounts,
            default: default.unwrap_or_else(|| USUAL.into()),
            project: own.and_then(|p| p.get(key)).cloned(),
        })
    };
    Agent::ALL.into_iter().filter_map(of).collect()
}

/// Make the AI work on account `id` (or `USUAL`) by default, or in `project` only; there,
/// None goes back to the default.
pub fn choose(agent: Agent, project: Option<&str>, id: Option<&str>) -> Result<(), String> {
    choose_in(&file(), agent, project, id)
}

fn choose_in(
    list: &Path,
    agent: Agent,
    project: Option<&str>,
    id: Option<&str>,
) -> Result<(), String> {
    let mut all = read(list)?;
    if let Some(id) = id.filter(|id| *id != USUAL) {
        usable(&all.accounts, agent, id)?;
    }
    let choices = match project {
        Some(p) => all.projects.entry(p.to_string()).or_default(),
        None => &mut all.chosen,
    };
    let key = agent.ai().key().to_string();
    match id {
        Some(id) => choices.insert(key, id.to_string()),
        None => choices.remove(&key),
    };
    all.projects.retain(|_, p| !p.is_empty());
    write(list, &all)
}

fn write(list: &Path, all: &Accounts) -> Result<(), String> {
    let text = serde_json::to_string_pretty(all).map_err(|e| e.to_string())?;
    crate::store::write_atomic(list, text.as_bytes()).map_err(|e| e.to_string())
}

/// The added account a file belongs to (a session's); None: the usual one.
pub fn of_file(path: &Path) -> Option<Account> {
    list().into_iter().find(|a| path.starts_with(&a.home))
}

/// The added account holding the AI's conversation `session`, which only that account can
/// carry on; None: the usual one.
pub fn of_session(agent: Agent, session: &str) -> Option<Account> {
    list()
        .into_iter()
        .filter(|a| a.agent == agent)
        .find(|a| crate::sessions::is_in(agent, &a.home, session))
}

/// Add an account for the AI, with an empty folder of its own (nothing of the usual account is
/// copied into it); the person still has to sign in to it (`Account::login`).
pub fn add(agent: Agent, name: &str) -> Result<Account, String> {
    add_in(&file(), &root(), agent, name)
}

fn add_in(list: &Path, root: &Path, agent: Agent, name: &str) -> Result<Account, String> {
    if home_var(agent).is_none() {
        return Err(crate::trf!(
            "{} ne permet qu'un compte",
            "{} only allows one account",
            agent.label()
        ));
    }
    let name = crate::richtext::one_line(name.trim(), 40);
    if name.is_empty() {
        return Err(crate::tr!("donnez un nom au compte", "give the account a name").into());
    }
    let mut all = read(list)?;
    if all
        .accounts
        .iter()
        .any(|a| a.agent == agent && a.name.to_lowercase() == name.to_lowercase())
    {
        return Err(crate::trf!(
            "un compte {} s'appelle déjà « {name} »",
            "a {} account is already called “{name}”",
            agent.label()
        ));
    }
    let id = crate::model::new_id();
    let home = root.join(format!("{}-{id}", agent.bin()));
    private_dir(&home).map_err(|e| e.to_string())?;
    let account = Account {
        id,
        agent,
        name,
        home,
    };
    all.accounts.push(account.clone());
    if let Err(e) = write(list, &all) {
        // Just made, and empty.
        let _ = std::fs::remove_dir(&account.home);
        return Err(e);
    }
    Ok(account)
}

/// A folder only this user may open: the AI keeps its sign-in there.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Where an added account's sign-in stands, for the person.
#[derive(Clone, Debug, PartialEq)]
pub struct SignIn {
    pub done: bool,
    /// Who it is when the AI tells it, else whether it is signed in.
    pub text: String,
    /// When it was last written, for the AI that keeps it in a file (Codex): signing in again
    /// shows by it, the text being the same.
    pub written: Option<std::time::SystemTime>,
}

impl SignIn {
    fn new(done: bool) -> Self {
        let text = if done {
            crate::tr!("connecté", "signed in")
        } else {
            crate::tr!("pas connecté", "not signed in")
        };
        SignIn {
            done,
            text: text.into(),
            written: None,
        }
    }
}

impl Account {
    /// The command that signs in to it, run with `session_env`. None for Mistral Vibe, which
    /// would put its key in the usual account's place: Orchestra keeps that key (`key_name`).
    pub fn login(&self) -> Option<&'static str> {
        match self.agent {
            Agent::ClaudeCode => Some(crate::claude_account::LOGIN_COMMAND),
            Agent::Codex => Some("codex login"),
            _ => None,
        }
    }

    /// The variable that makes a command work on this account. Set again after the shell's
    /// profile: were another folder named there, the sign-in would replace another account's.
    pub fn session_env(&self) -> crate::terminal::SessionEnv {
        crate::terminal::SessionEnv {
            vars: home_var(self.agent)
                .map(|var| (var, self.home.display().to_string()))
                .into_iter()
                .collect(),
            path_first: None,
        }
    }

    /// `cmd` as a terminal runs it on this account, with the variables it needs besides
    /// `session_env`. Vibe's key is given its real name on the command line, by reference: the
    /// shell's profile, run before, may export the usual account's.
    pub fn command(&self, cmd: &str) -> Result<(String, Vec<(String, String)>), String> {
        let Some(key) = self.key()? else {
            return Ok((cmd.to_string(), vec![]));
        };
        let var = crate::auto::VIBE_KEY_VAR;
        let cmd = if cfg!(windows) {
            format!("$env:MISTRAL_API_KEY = $env:{var}; {cmd}")
        } else {
            format!("export MISTRAL_API_KEY=\"${var}\"; {cmd}")
        };
        Ok((cmd, vec![(var.to_string(), key)]))
    }

    /// Where its sign-in stands (starts Claude Code: call it off the UI thread). None when
    /// the AI can't tell.
    pub fn sign_in(&self) -> Option<SignIn> {
        if !self.home.is_dir() {
            return Some(SignIn {
                text: crate::tr!("dossier introuvable", "folder not found").into(),
                ..SignIn::new(false)
            });
        }
        match self.agent {
            Agent::ClaudeCode => {
                let a = crate::setup::claude_account_in(&self.home)?;
                Some(SignIn {
                    text: crate::claude_account::who(&a),
                    ..SignIn::new(a.signed_in())
                })
            }
            // Only whether the file is there: what it holds is never read.
            Agent::Codex => {
                let file = std::fs::metadata(self.home.join("auth.json")).ok();
                Some(SignIn {
                    written: file.as_ref().and_then(|m| m.modified().ok()),
                    ..SignIn::new(file.is_some())
                })
            }
            _ => Some(SignIn::new(self.key().is_ok())),
        }
    }

    /// The name its key is kept under (`secret::api_key`), for the AI whose sign-in isn't in
    /// its folder (Mistral Vibe).
    pub fn key_name(&self) -> String {
        format!("MISTRAL_API_KEY-{}", self.id)
    }

    /// The account's own key, for Mistral Vibe; None for the others, signed in through their
    /// folder. An error when Vibe has none yet: it would use the usual account's.
    pub fn key(&self) -> Result<Option<String>, String> {
        if self.agent != Agent::Vibe {
            return Ok(None);
        }
        let key = crate::secret::api_key(&self.key_name());
        if key.is_empty() {
            return Err(crate::trf!(
                "le compte « {} » ({}) n'est pas connecté",
                "the account “{}” ({}) isn't signed in",
                self.name,
                self.agent.label()
            ));
        }
        Ok(Some(key))
    }
}

/// What autonomous sessions are refused in the accounts' folders, in Claude Code's words, as
/// for `~/.claude`: their sign-ins to reading, and everything to editing (an AI's settings can
/// run commands).
pub fn denied_rules() -> Vec<String> {
    denied_under(&root(), &list())
}

fn denied_under(root: &Path, added: &[Account]) -> Vec<String> {
    // Accounts made before the data folder moved are still under the old one.
    let mut roots = vec![root];
    for r in added.iter().filter_map(|a| a.home.parent()) {
        if !roots.contains(&r) {
            roots.push(r);
        }
    }
    let user = dirs::home_dir().unwrap_or_default();
    let mut rules = Vec::new();
    for root in roots {
        let path = match root.strip_prefix(&user) {
            Ok(p) if user.is_absolute() => format!("~/{}", p.display()),
            // `//`: from the root of the disk.
            _ => format!("/{}", root.display()),
        };
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path
        };
        // The rules go on one line, separated by commas, and are patterns: a character that
        // would cut the line or mean something else is written `?`, any character but `/`. A
        // rule a little too wide, never a folder left without one.
        let path = path.replace([',', '(', ')', '[', ']', '{', '}', '*', '!', '\\'], "?");
        for f in [".credentials.json", "auth.json", ".env"] {
            rules.push(format!("Read({path}/**/{f})"));
        }
        rules.push(format!("Edit({path}/**)"));
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        let d = std::env::temp_dir().join(format!("orch-accounts-{}", crate::model::new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn each_account_has_a_private_folder_of_its_own() {
        let d = scratch();
        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        let a = add_in(&list, &root, Agent::ClaudeCode, " travail ").unwrap();
        let b = add_in(&list, &root, Agent::ClaudeCode, "client").unwrap();
        let c = add_in(&list, &root, Agent::Codex, "travail").unwrap();
        assert_eq!(a.name, "travail");
        assert_ne!(a.home, b.home);
        assert_ne!(a.home, c.home);
        for x in [&a, &b, &c] {
            assert!(x.home.is_dir() && x.home.starts_with(&root), "{x:?}");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&x.home).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o700);
            }
        }
        assert_eq!(read(&list).unwrap().accounts, [a, b, c]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_account_is_refused_without_a_name_twice_or_for_an_ai_with_only_one() {
        let d = scratch();
        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        add_in(&list, &root, Agent::Vibe, "Perso").unwrap();
        assert!(add_in(&list, &root, Agent::Vibe, "perso").is_err());
        assert!(add_in(&list, &root, Agent::Vibe, "  ").is_err());
        for a in [Agent::Copilot, Agent::Antigravity] {
            assert!(add_in(&list, &root, a, "perso").is_err(), "{a:?}");
        }
        assert_eq!(read(&list).unwrap().accounts.len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    /// An unreadable list is never taken for an empty one, which the next save would keep.
    #[test]
    fn an_unreadable_list_is_left_alone() {
        let d = scratch();
        let list = d.join("accounts.json");
        std::fs::write(&list, "{\"accounts\": [").unwrap();
        assert!(read(&list).is_err());
        assert!(add_in(&list, &d.join("accounts"), Agent::Codex, "perso").is_err());
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "{\"accounts\": [");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_account_that_cant_be_used_is_an_error_never_the_usual_one() {
        let d = scratch();
        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        let a = add_in(&list, &root, Agent::Codex, "travail").unwrap();
        let mut all = read(&list).unwrap();
        assert_eq!(chosen_in(&all, Agent::Codex, None), Ok(None));
        all.chosen.insert("codex".into(), a.id.clone());
        assert_eq!(chosen_in(&all, Agent::Codex, None), Ok(Some(a.clone())));
        // The choice of one AI says nothing of another's.
        assert_eq!(chosen_in(&all, Agent::ClaudeCode, None), Ok(None));
        std::fs::remove_dir(&a.home).unwrap();
        assert!(chosen_in(&all, Agent::Codex, None).is_err());
        all.accounts.clear();
        assert!(chosen_in(&all, Agent::Codex, None).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// A project's own choice goes before the AI's default, the usual account included.
    #[test]
    fn a_project_works_on_its_own_account_else_on_the_default() {
        let d = scratch();
        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        let work = add_in(&list, &root, Agent::Codex, "travail").unwrap();
        let client = add_in(&list, &root, Agent::Codex, "client").unwrap();
        let on = |project| chosen_in(&read(&list).unwrap(), Agent::Codex, project);
        let choose = |project, id| choose_in(&list, Agent::Codex, project, id);
        choose(Some("a"), Some(&client.id)).unwrap();
        assert_eq!(on(None), Ok(None));
        assert_eq!(on(Some("a")), Ok(Some(client.clone())));
        choose(None, Some(&work.id)).unwrap();
        choose(Some("b"), Some(USUAL)).unwrap();
        assert_eq!(on(None), Ok(Some(work.clone())));
        assert_eq!(on(Some("a")), Ok(Some(client.clone())));
        assert_eq!(on(Some("b")), Ok(None));
        assert_eq!(on(Some("c")), Ok(Some(work.clone())));
        // The menus show the same.
        let shown = choices_in(&read(&list).unwrap(), Some("a"));
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name(&shown[0].default), "travail");
        assert_eq!(shown[0].project.as_ref(), Some(&client.id));
        // Back to the default: nothing is left of the project.
        choose(Some("a"), None).unwrap();
        assert_eq!(on(Some("a")), Ok(Some(work.clone())));
        assert!(!read(&list).unwrap().projects.contains_key("a"));
        // Another AI's account, or one that is gone, is refused.
        assert!(choose_in(&list, Agent::ClaudeCode, None, Some(&client.id)).is_err());
        assert!(choose(None, Some("x")).is_err());
        // A project whose account can't be used isn't moved to the default.
        choose(Some("a"), Some(&client.id)).unwrap();
        std::fs::remove_dir(&client.home).unwrap();
        assert!(on(Some("a")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// A session's copy is outside its project's folder, and belongs to it all the same.
    #[test]
    fn a_folder_or_a_sessions_copy_gives_its_project() {
        let mut ws = crate::model::Workspace::default();
        let mut add = |folder: &str| {
            let mut p = crate::model::Page::new(folder, None);
            p.project = Some(crate::project::Project::new(folder));
            let id = p.id.clone();
            ws.pages.push(p);
            id
        };
        let (a, b) = (add("/code/a"), add("/code/a/b"));
        let run = |worktree: &str| crate::model::RunRecord {
            project: a.clone(),
            root: "/code/a".into(),
            worktree: worktree.into(),
            ..Default::default()
        };
        // The second was worked on in place: it says nothing of the folders inside.
        ws.runs = vec![run("/copies/1"), run("/code/a")];
        let of = |f: &str| project_of(&ws, Path::new(f));
        assert_eq!(of("/copies/1/src"), Some(a.as_str()));
        assert_eq!(of("/code/a/src"), Some(a.as_str()));
        assert_eq!(of("/code/a/b"), Some(b.as_str()));
        assert_eq!(of("/ailleurs"), None);
    }

    #[test]
    fn the_folder_of_an_added_account_is_not_the_usual_one() {
        let added = Account {
            id: "a".into(),
            agent: Agent::ClaudeCode,
            name: "travail".into(),
            home: "/data/accounts/claude-a".into(),
        };
        let default = dirs::home_dir().unwrap_or_default().join(".claude");
        let usual = |set: Option<&str>| {
            usual_home_from(
                Agent::ClaudeCode,
                set.map(PathBuf::from),
                std::slice::from_ref(&added),
            )
        };
        assert_eq!(usual(None), default);
        assert_eq!(usual(Some("/la/mienne")), Path::new("/la/mienne"));
        assert_eq!(usual(Some("/data/accounts/claude-a")), default);
        // A process started on it knows whose figures it is given.
        let named = |agent, dir: &str| named_by(agent, Path::new(dir), vec![added.clone()]);
        assert_eq!(
            named(Agent::ClaudeCode, "/data/accounts/claude-a"),
            Some(added.clone())
        );
        assert_eq!(named(Agent::ClaudeCode, "/la/mienne"), None);
        assert_eq!(named(Agent::Codex, "/data/accounts/claude-a"), None);
    }

    #[test]
    fn accounts_left_under_an_older_data_folder_are_refused_too() {
        let old = Account {
            id: "a".into(),
            agent: Agent::Codex,
            name: "travail".into(),
            home: "/ancien/accounts/codex-a".into(),
        };
        let home = dirs::home_dir().unwrap_or_default();
        let rules = denied_under(&home.join("données/accounts"), &[old.clone(), old]);
        assert_eq!(rules.len(), 8, "{rules:?}");
        assert!(rules.contains(&"Read(~/données/accounts/**/auth.json)".to_string()));
        assert!(rules.contains(&"Edit(//ancien/accounts/**)".to_string()));
    }

    /// A folder whose name holds a character of the rules' own writing is refused all the same.
    #[test]
    fn a_folder_with_commas_or_brackets_is_refused_too() {
        let rules = denied_under(Path::new("/a,b (c) [d]/accounts"), &[]);
        assert_eq!(
            rules,
            [
                "Read(//a?b ?c? ?d?/accounts/**/.credentials.json)",
                "Read(//a?b ?c? ?d?/accounts/**/auth.json)",
                "Read(//a?b ?c? ?d?/accounts/**/.env)",
                "Edit(//a?b ?c? ?d?/accounts/**)",
            ]
        );
    }

    /// Codex's sign-in is told by its file, and signing in again by the file's date; a folder
    /// that is gone is said, not taken for an account signed out.
    #[test]
    fn a_codex_account_is_signed_in_once_its_file_is_there() {
        let d = scratch();
        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        let a = add_in(&list, &root, Agent::Codex, "travail").unwrap();
        let out = a.sign_in().unwrap();
        assert!(!out.done);
        std::fs::write(a.home.join("auth.json"), "{}").unwrap();
        let on = a.sign_in().unwrap();
        assert!(on.done && on.written.is_some());
        std::fs::remove_dir_all(&a.home).unwrap();
        let gone = a.sign_in().unwrap();
        assert!(!gone.done && gone.text != out.text);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn signing_in_targets_the_accounts_own_folder() {
        let of = |agent| Account {
            id: "a".into(),
            agent,
            name: "travail".into(),
            home: "/data/mes comptes/a".into(),
        };
        for (agent, var) in [
            (Agent::ClaudeCode, "CLAUDE_CONFIG_DIR"),
            (Agent::Codex, "CODEX_HOME"),
        ] {
            let a = of(agent);
            assert_eq!(
                a.session_env().vars,
                [(var, "/data/mes comptes/a".to_string())]
            );
            // Not run again at the next start: it would be without the account's folder.
            assert_eq!(crate::terminal::restore_cmd(a.login()), None);
        }
        // Vibe's own sign-in would replace the usual account's key.
        assert_eq!(of(Agent::Vibe).login(), None);
    }

    /// Vibe would fall back on the usual account's key, in the system keyring.
    #[test]
    fn a_vibe_account_without_its_key_is_not_signed_in() {
        crate::store::test_data_dir();
        let mut a = Account {
            id: crate::model::new_id(),
            agent: Agent::Vibe,
            name: "travail".into(),
            home: "/x".into(),
        };
        assert!(a.key().is_err());
        crate::secret::set_api_key(&a.key_name(), "cle").unwrap();
        assert_eq!(a.key(), Ok(Some("cle".into())));
        // In a terminal, the key is never on the command line, which others can read.
        let (cmd, env) = a.command("vibe").unwrap();
        assert!(cmd.ends_with("; vibe") && !cmd.contains("cle"), "{cmd}");
        assert_eq!(env, [(crate::auto::VIBE_KEY_VAR.to_string(), "cle".to_string())]);
        a.agent = Agent::Codex;
        assert_eq!(a.key(), Ok(None));
    }

    /// On a Mac, the Claude Code installed here keeps one sign-in per configuration folder. To
    /// run by hand after one of its updates. The keychain is never touched: a stand-in for the
    /// `security` command, first on the PATH, keeps the (made-up) sign-ins in files.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "runs the Claude Code installed on this Mac"]
    fn claude_code_keeps_one_sign_in_per_folder() {
        use std::os::unix::fs::PermissionsExt;
        // A space, as in « Application Support ».
        let d = scratch().join("avec espace");
        let (bin, items, user) = (d.join("bin"), d.join("items"), d.join("home"));
        for dir in [&bin, &items, &user] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let security = r#"#!/bin/zsh
cmd=$1; item=""
while (( $# )); do [[ $1 == -s ]] && item="$ITEMS/$2"; shift; done
case $cmd in
  find-generic-password) [[ -f $item ]] && cat "$item" || exit 44 ;;
  delete-generic-password) rm -f "$item" ;;
esac
"#;
        let tool = bin.join("security");
        std::fs::write(&tool, security).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let claude = dirs::home_dir().unwrap().join(".local/bin/claude");
        let run = |home: Option<&Path>, what: &str| {
            let mut c = std::process::Command::new(&claude);
            c.env_clear()
                .env("HOME", &user)
                .env("USER", "test")
                .env("ITEMS", &items)
                .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
                .args(["auth", what]);
            if let Some(h) = home {
                c.env("CLAUDE_CONFIG_DIR", h);
            }
            String::from_utf8(c.output().unwrap().stdout).unwrap()
        };
        // The plan of the account signed in to; None: signed out.
        let plan = |home: Option<&Path>| {
            let v: serde_json::Value = serde_json::from_str(&run(home, "status")).unwrap();
            let signed_in = v["loggedIn"].as_bool().unwrap();
            signed_in.then(|| v["subscriptionType"].as_str().unwrap_or("").to_string())
        };
        let sign_in = |item: &str, plan: &str| {
            let text = serde_json::json!({"claudeAiOauth": {
                "accessToken": "x",
                "refreshToken": "x",
                "expiresAt": 4102444800000u64,
                "scopes": ["user:inference", "user:profile"],
                "subscriptionType": plan,
            }});
            std::fs::write(items.join(item), text.to_string()).unwrap();
        };
        let named = |home: &Path| {
            use sha2::{Digest, Sha256};
            let sum = Sha256::digest(home.display().to_string().as_bytes());
            let hex: String = sum.iter().take(4).map(|b| format!("{b:02x}")).collect();
            format!("Claude Code-credentials-{hex}")
        };

        let (list, root) = (d.join("accounts.json"), d.join("accounts"));
        let a = add_in(&list, &root, Agent::ClaudeCode, "perso").unwrap();
        let b = add_in(&list, &root, Agent::ClaudeCode, "travail").unwrap();
        // The usual account's sign-in is not lent to an added one.
        sign_in("Claude Code-credentials", "team");
        assert_eq!(plan(None).as_deref(), Some("team"));
        assert_eq!((plan(Some(&a.home)), plan(Some(&b.home))), (None, None));
        sign_in(&named(&a.home), "pro");
        sign_in(&named(&b.home), "max");
        assert_eq!(plan(Some(&a.home)).as_deref(), Some("pro"));
        assert_eq!(plan(Some(&b.home)).as_deref(), Some("max"));
        // Signing out of one leaves the others.
        run(Some(&a.home), "logout");
        assert_eq!(plan(Some(&a.home)), None);
        assert_eq!(plan(Some(&b.home)).as_deref(), Some("max"));
        assert_eq!(plan(None).as_deref(), Some("team"));
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
    }
}
