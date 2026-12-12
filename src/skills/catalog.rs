//! Searching the skills.sh catalog (`https://skills.sh/api/search?q=…`), the public directory
//! of skills that the `skills` command line uses too.
//!
//! Only the words typed are sent, by curl (no account, no cookie, `-q`: no `.curlrc`). A result
//! names a GitHub repository and a skill's name in it; adding it goes through `github.rs`,
//! which fetches that one skill at the repository's latest commit and pins it, as an address
//! typed by hand would be. Results the catalog marks as copies of another skill are left out.

use serde_json::Value;
use std::process::Stdio;

const SEARCH_URL: &str = "https://skills.sh/api/search";
/// How many results are asked for.
const LIMIT: usize = 20;
/// The catalog refuses shorter searches.
pub const MIN_CHARS: usize = 2;

/// A skill of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// owner/repo.
    pub repo: String,
    /// The skill's name in the repository, as the catalog gives it.
    pub skill: String,
    /// The name shown.
    pub name: String,
    /// How many times it was installed with the `skills` command line.
    pub installs: u64,
}

impl Found {
    /// Its page on skills.sh.
    pub fn page(&self) -> String {
        format!("https://skills.sh/{}/{}", self.repo, self.skill)
    }

    /// Whether this skill is already among Orchestra's, fetched from the same repository.
    pub fn is_in(&self, added: &[super::github::Added]) -> bool {
        added.iter().any(|a| {
            let f = &a.fetched;
            let folder = f.path.rsplit('/').next().unwrap_or("");
            !f.is_local()
                && f.repo.eq_ignore_ascii_case(&self.repo)
                && [
                    f.name.as_str(),
                    &super::github::folder_name(&f.name),
                    folder,
                ]
                .iter()
                .any(|n| !n.is_empty() && n.eq_ignore_ascii_case(&self.skill))
        })
    }
}

/// Searches the catalog for `query`.
pub fn search(query: &str) -> Result<Vec<Found>, String> {
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if query.chars().count() < MIN_CHARS {
        return Err(crate::trf!(
            "tapez au moins {MIN_CHARS} caractères",
            "type at least {MIN_CHARS} characters"
        ));
    }
    let p = crate::sync::shell_path();
    let curl = crate::sync::which("curl", &p)
        .ok_or_else(|| crate::tr!("« curl » introuvable", "« curl » not found").to_string())?;
    let o = crate::proc::command(curl)
        .args(["-q", "-sS", "--max-time", "15", "-G"])
        .arg("--data-urlencode")
        .arg(format!("q={query}"))
        .arg("--data")
        .arg(format!("limit={LIMIT}"))
        .arg(SEARCH_URL)
        .env("PATH", &p)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let body = String::from_utf8_lossy(&o.stdout);
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let err: String = err.trim().chars().take(200).collect();
        return Err(crate::trf!(
            "skills.sh injoignable : {err}",
            "skills.sh unreachable: {err}"
        ));
    }
    parse(&body)
}

/// Reads the catalog's answer.
pub fn parse(body: &str) -> Result<Vec<Found>, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| {
        crate::tr!(
            "réponse inattendue de skills.sh",
            "unexpected answer from skills.sh"
        )
        .to_string()
    })?;
    if let Some(e) = v["error"].as_str() {
        let e: String = e.chars().take(200).collect();
        return Err(crate::trf!("skills.sh : {e}", "skills.sh: {e}"));
    }
    let Some(list) = v["skills"].as_array() else {
        return Err(crate::tr!(
            "réponse inattendue de skills.sh",
            "unexpected answer from skills.sh"
        )
        .to_string());
    };
    let mut out: Vec<Found> = Vec::new();
    for s in list {
        if s["isDuplicate"].as_bool() == Some(true) {
            continue;
        }
        let repo = s["source"].as_str().unwrap_or("").trim();
        let skill = s["skillId"].as_str().unwrap_or("").trim();
        // Only a GitHub owner/repo and a plain name: they go to git and into a page address.
        let Ok(src) = super::github::parse(repo) else {
            continue;
        };
        if !src.path.is_empty() || src.reference.is_some() || !plain_name(skill) {
            continue;
        }
        let name = s["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
        let found = Found {
            repo: src.repo_name(),
            skill: skill.to_string(),
            name: name.unwrap_or(skill).chars().take(100).collect(),
            installs: s["installs"].as_u64().unwrap_or(0),
        };
        if !out
            .iter()
            .any(|f| f.repo == found.repo && f.skill == found.skill)
        {
            out.push(found);
        }
    }
    Ok(out)
}

/// A skill's name in the catalog: [A-Za-z0-9._:-], not starting with « - » or « . ».
fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with(['-', '.'])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':'))
}

/// « 245 k installations », « 1,2 M installations ».
pub fn installs_label(n: u64) -> String {
    let count = if n < 1_000 {
        n.to_string()
    } else if n < 1_000_000 {
        format!("{} k", n / 1_000)
    } else {
        let m = format!("{:.1}", n as f64 / 1_000_000.0);
        let m = m.trim_end_matches(".0").to_string();
        if crate::i18n::en() {
            format!("{m} M")
        } else {
            format!("{} M", m.replace('.', ","))
        }
    };
    crate::trf!(
        "{count} installation{s}",
        "{count} install{s}",
        s = crate::i18n::plural(n.min(usize::MAX as u64) as usize)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogs_answer_is_read() {
        let body = r#"{"query":"pdf","skills":[
            {"id":"anthropics/skills/pdf","source":"anthropics/skills","skillId":"pdf","name":"pdf","installs":245085},
            {"id":"x/y/pdf","source":"x/y","skillId":"pdf","name":"pdf","installs":9,"isDuplicate":true},
            {"source":"--upload-pack=x/y","skillId":"a","name":"a","installs":1},
            {"source":"acme/skills","skillId":"../etc","name":"b","installs":1},
            {"source":"acme/skills/tree/main","skillId":"c","name":"c","installs":1},
            {"source":"acme/skills","skillId":"notes","installs":1},
            {"source":"anthropics/skills","skillId":"pdf","name":"pdf","installs":245085}
        ]}"#;
        let got = parse(body).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            Found {
                repo: "anthropics/skills".into(),
                skill: "pdf".into(),
                name: "pdf".into(),
                installs: 245085,
            }
        );
        assert_eq!(got[0].page(), "https://skills.sh/anthropics/skills/pdf");
        // No name: the skill's one.
        assert_eq!(got[1].name, "notes");
    }

    #[test]
    fn the_catalogs_errors_are_shown() {
        let err = parse(r#"{"error":"Query must be at least 2 characters"}"#).unwrap_err();
        assert!(err.contains("at least 2"), "{err}");
        assert!(parse("<html>").is_err());
        assert!(parse(r#"{"skills":[]}"#).unwrap().is_empty());
        assert!(search(" a ").is_err());
    }

    #[test]
    fn a_result_already_added_is_known() {
        use super::super::github::{Added, Fetched};
        let added = |repo: &str, name: &str, path: &str, folder: &str| Added {
            fetched: Fetched {
                name: name.into(),
                repo: repo.into(),
                path: path.into(),
                commit: "0".repeat(40),
                reference: String::new(),
                added_at: 0,
                folder: folder.into(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let found = Found {
            repo: "acme/skills".into(),
            skill: "pdf-tools".into(),
            name: "pdf-tools".into(),
            installs: 0,
        };
        assert!(found.is_in(&[added("Acme/Skills", "PDF Tools", "x", "")]));
        assert!(found.is_in(&[added("acme/skills", "Outils", "skills/pdf-tools", "")]));
        assert!(!found.is_in(&[added("other/skills", "pdf-tools", "pdf-tools", "")]));
        assert!(!found.is_in(&[added("", "pdf-tools", "", "/tmp/pdf-tools")]));
    }

    #[test]
    fn installs_are_rounded() {
        assert!(installs_label(12).starts_with("12 "));
        assert!(installs_label(245_085).starts_with("245 k "));
        let m = installs_label(1_234_567);
        assert!(m.starts_with("1,2 M ") || m.starts_with("1.2 M "), "{m}");
        assert!(installs_label(2_000_000).starts_with("2 M "));
    }
}
