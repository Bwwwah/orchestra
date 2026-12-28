//! Who a new GitHub repository can belong to: the account signed in with `gh`, or one of
//! its organisations. Asked to `gh`, which keeps its token to itself.

use super::{path, run_with};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owners {
    /// The personal account.
    pub login: String,
    pub orgs: Vec<String>,
    /// Why an organisation may be missing from `orgs`.
    pub missing: Option<Missing>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing {
    /// GitHub left out those that ask for a single sign-on (SSO) this connection hasn't done.
    Sso,
    /// GitHub didn't give the list.
    Unread,
}

/// The owners `gh`'s account can choose from. Err when even the account can't be read.
pub fn owners() -> Result<Owners, String> {
    owners_with(&path())
}

fn owners_with(path: &str) -> Result<Owners, String> {
    let dir = std::env::temp_dir();
    let login = run_with(path, &dir, "gh", &["api", "user", "--jq", ".login"])?;
    let login = login.trim().to_string();
    if !valid_owner(&login) {
        return Err(crate::tr!("compte GitHub illisible", "unreadable GitHub account").into());
    }
    // One page: nobody picks from a menu of more than a hundred organisations.
    let answer = run_with(path, &dir, "gh", &["api", "-i", "user/orgs?per_page=100"]);
    let (orgs, missing) = match answer.ok().and_then(|a| parse_orgs(&a)) {
        Some((orgs, sso)) => (orgs, sso.then_some(Missing::Sso)),
        None => (vec![], Some(Missing::Unread)),
    };
    Ok(Owners { login, orgs, missing })
}

/// The answer of `gh api -i user/orgs`, headers first: the organisations, and whether GitHub
/// says it left some out until a single sign-on.
fn parse_orgs(answer: &str) -> Option<(Vec<String>, bool)> {
    let answer = answer.replace("\r\n", "\n");
    let (head, body) = answer.split_once("\n\n")?;
    let list: Vec<serde_json::Value> = serde_json::from_str(body.trim()).ok()?;
    let mut orgs: Vec<String> = list
        .iter()
        .filter_map(|o| o["login"].as_str())
        .filter(|o| valid_owner(o))
        .map(str::to_string)
        .collect();
    orgs.sort_by_key(|o| o.to_lowercase());
    let sso = head
        .lines()
        .any(|l| l.to_lowercase().starts_with("x-github-sso:"));
    Some((orgs, sso))
}

/// The name of a GitHub account or organisation that `gh` can't take for an option nor for
/// a path: [A-Za-z0-9_-], at most 39 characters, not starting with "-".
pub(super) fn valid_owner(owner: &str) -> bool {
    !owner.is_empty()
        && owner.len() <= 39
        && !owner.starts_with('-')
        && owner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// `gh`'s error when creating a repository for `owner`, with what to do about it when
/// GitHub refuses; any other error stays as it is.
pub(super) fn explain(owner: &str, err: String) -> String {
    if owner.is_empty() {
        return err;
    }
    let low = err.to_lowercase();
    if low.contains("saml") || low.contains("/sso") {
        return crate::trf!(
            "« {owner} » demande une connexion SSO : lancez « gh auth refresh » dans un terminal, autorisez « {owner} » sur la page GitHub qui s'ouvre, puis réessayez.",
            "« {owner} » asks for a single sign-on (SSO): run « gh auth refresh » in a terminal, authorize « {owner} » on the GitHub page that opens, then try again."
        );
    }
    if low.contains("access restrictions") {
        return crate::trf!(
            "« {owner} » n'accepte pas encore l'outil GitHub (gh) : un de ses propriétaires doit autoriser « GitHub CLI » dans les réglages de l'organisation.",
            "« {owner} » doesn't accept GitHub's tool (gh) yet: one of its owners must approve « GitHub CLI » in the organisation's settings."
        );
    }
    let refused = ["permission", "http 403", "forbidden", "must have admin", "not authorized"];
    if refused.iter().any(|r| low.contains(r)) {
        return crate::trf!(
            "« {owner} » ne vous laisse pas créer ce dépôt : demandez ce droit à un de ses propriétaires, ou choisissez un autre propriétaire. Réponse de GitHub : {err}",
            "« {owner} » doesn't let you create this repository: ask one of its owners for that right, or choose another owner. GitHub's answer: {err}"
        );
    }
    err
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_names() {
        for ok in ["acme", "Acme-Corp", "ada_acme", "a", &"x".repeat(39)] {
            assert!(valid_owner(ok), "{ok}");
        }
        for bad in ["", "-h", "--public", "a/b", "a b", "a.b", "..", "café", "$(x)", &"x".repeat(40)] {
            assert!(!valid_owner(bad), "{bad}");
        }
    }

    #[test]
    fn organisations_are_read_after_the_headers() {
        let body = r#"[{"login":"zeta"},{"login":"Acme"},{"login":"--public"},{"id":3}]"#;
        let read = parse_orgs(&format!("HTTP/2.0 200 OK\r\nEtag: x\r\n\r\n{body}"));
        assert_eq!(read, Some((vec!["Acme".into(), "zeta".into()], false)));
        let sso = "HTTP/2.0 200 OK\nX-Github-Sso: partial-results; organizations=1\n\n[]";
        assert_eq!(parse_orgs(sso), Some((vec![], true)));
        assert_eq!(parse_orgs("HTTP/2.0 200 OK\n\npanne"), None);
        assert_eq!(parse_orgs(""), None);
    }

    #[test]
    fn a_refusal_says_what_to_do() {
        let said = |e: &str| explain("acme", e.into());
        let sso = said("GraphQL: Resource protected by organization SAML enforcement. (createRepository)");
        assert!(sso.contains("SSO") && sso.contains("gh auth refresh"), "{sso}");
        let app = said("the `acme` organization has enabled OAuth App access restrictions");
        assert!(app.contains("GitHub CLI"), "{app}");
        let raw = "GraphQL: ada does not have the correct permissions to execute `CreateRepository`";
        let no = said(raw);
        assert!(no.starts_with("« acme »") && no.ends_with(raw), "{no}");
        // Nothing to do with the organisation: said as it is.
        let taken = "GraphQL: Name already exists on this account (createRepository)";
        assert_eq!(said(taken), taken);
    }

    /// A stand-in « gh » that writes its arguments in `log`, then runs `script`; the PATH
    /// that finds it first.
    #[cfg(unix)]
    fn fake_gh(script: &str) -> (std::path::PathBuf, String) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orch-gh-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("repo")).unwrap();
        let bin = dir.join("gh");
        let log = "echo \"$*\" >> \"${0%/*}/log\"";
        std::fs::write(&bin, format!("#!/bin/sh\n{log}\n{script}\n")).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", dir.display(), path());
        (dir, path)
    }

    #[cfg(unix)]
    #[test]
    fn the_owners_come_from_gh() {
        let read = |orgs: &str| {
            let (dir, path) = fake_gh(&format!("[ \"$2\" = user ] && echo ada && exit\n{orgs}"));
            let r = owners_with(&path);
            let _ = std::fs::remove_dir_all(dir);
            r.unwrap()
        };
        let o = read(r#"printf 'HTTP/2.0 200 OK\r\n\r\n[{"login":"acme"}]'"#);
        assert_eq!((o.login.as_str(), o.orgs, o.missing), ("ada", vec!["acme".to_string()], None));
        let o = read(r"printf 'HTTP/2.0 200 OK\r\nX-Github-Sso: partial-results\r\n\r\n[]'");
        assert_eq!((o.orgs.len(), o.missing), (0, Some(Missing::Sso)));
        let o = read("echo 'needs the read:org scope' >&2; exit 1");
        assert_eq!((o.login.as_str(), o.missing), ("ada", Some(Missing::Unread)));

        let (dir, path) = fake_gh("exit 1");
        assert!(owners_with(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The whole creation, with a folder that is already a repository with a commit.
    #[cfg(unix)]
    #[test]
    fn a_repository_is_created_for_its_owner() {
        let create = |script: &str, owner: &str, name: &str, private: bool| {
            let (dir, path) = fake_gh(script);
            let repo = dir.join("repo");
            super::super::git(&repo, &["init", "-q", "-b", "main"]).unwrap();
            let who = ["-c", "user.name=A", "-c", "user.email=a@example.com"];
            let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "x"];
            super::super::git(&repo, &[&who[..], &commit[..]].concat()).unwrap();
            let r = super::super::create_with(&path, repo.to_str().unwrap(), owner, name, private);
            let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
            let _ = std::fs::remove_dir_all(dir);
            (r, log)
        };
        let rest = "--source . --remote origin --push\n";
        let (r, log) = create("", "acme", "bind", true);
        assert_eq!(log, format!("repo create acme/bind --private {rest}"));
        assert!(r.unwrap().contains("acme/bind"));
        // The account couldn't be read: gh's own default.
        let (r, log) = create("", "", "bind", false);
        assert_eq!(log, format!("repo create bind --public {rest}"));
        assert!(r.is_ok());

        let (r, _) = create("echo 'HTTP 403: SAML enforcement' >&2; exit 1", "acme", "bind", true);
        assert!(r.unwrap_err().contains("SSO"));

        // The owner and the name are checked apart: gh is never run.
        for (owner, name) in [("--public", "bind"), ("a/b", "bind"), ("acme", "x/y"), ("acme", "-h")] {
            let (r, log) = create("", owner, name, true);
            assert!(r.is_err() && log.is_empty(), "{owner} {name}");
        }
    }
}
