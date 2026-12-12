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
    /// The account each AI (by `Ai::key`) works with; absent: the usual one.
    #[serde(default)]
    chosen: BTreeMap<String, String>,
}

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
    read(&file()).map(|a| a.accounts).unwrap_or_default()
}

/// The account the AI works with; None: its usual one. An error rather than another account
/// when the one chosen can't be used: work never goes to an account the person didn't choose.
pub fn chosen(agent: Agent) -> Result<Option<Account>, String> {
    chosen_in(&read(&file())?, agent)
}

fn chosen_in(all: &Accounts, agent: Agent) -> Result<Option<Account>, String> {
    let Some(id) = all.chosen.get(agent.ai().key()) else {
        return Ok(None);
    };
    let Some(a) = all
        .accounts
        .iter()
        .find(|a| a.agent == agent && a.id == *id)
    else {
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
    Ok(Some(a.clone()))
}

/// Add an account for the AI, with an empty folder of its own (nothing of the usual account is
/// copied into it); the person still has to sign in to it.
// Called by Settings › AI, once it offers to add an account (the next step); until then, by the
// tests.
#[allow(dead_code)]
pub fn add(agent: Agent, name: &str) -> Result<Account, String> {
    add_in(&file(), &root(), agent, name)
}

#[allow(dead_code)]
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
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    if let Err(e) = crate::store::write_atomic(list, text.as_bytes()) {
        // Just made, and empty.
        let _ = std::fs::remove_dir(&account.home);
        return Err(e.to_string());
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

impl Account {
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
        let path = path.replace('\\', "/");
        // The rules go on one line, separated by commas: such a path would cut them.
        if path.contains([',', '(', ')']) {
            continue;
        }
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
        assert_eq!(chosen_in(&all, Agent::Codex), Ok(None));
        all.chosen.insert("codex".into(), a.id.clone());
        assert_eq!(chosen_in(&all, Agent::Codex), Ok(Some(a.clone())));
        // The choice of one AI says nothing of another's.
        assert_eq!(chosen_in(&all, Agent::ClaudeCode), Ok(None));
        std::fs::remove_dir(&a.home).unwrap();
        assert!(chosen_in(&all, Agent::Codex).is_err());
        all.accounts.clear();
        assert!(chosen_in(&all, Agent::Codex).is_err());
        let _ = std::fs::remove_dir_all(d);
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
        // A path that would cut the line of rules gives none.
        assert!(denied_under(Path::new("/a,b"), &[]).is_empty());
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
