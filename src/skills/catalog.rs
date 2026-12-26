//! Searching the skills.sh catalog (`https://skills.sh/api/search?q=…`), the public directory
//! of skills that the `skills` command line uses too.
//!
//! Only the words typed are sent, by curl (no account, no cookie, `-q`: no `.curlrc`). A result
//! names a GitHub repository and a skill's name in it; adding it goes through `github.rs`,
//! which fetches that one skill at the repository's latest commit and pins it, as an address
//! typed by hand would be. Results the catalog marks as copies of another skill are left out.
//!
//! The catalog doesn't say what a skill does: `about` reads it in the skill's `SKILL.md` on
//! GitHub. Written by a stranger, it is only ever shown, as plain text (`plain`).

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

/// Where a repository usually keeps the skill named `{}`, tried in turn: the catalog doesn't
/// give its folder.
const FOLDERS: [&str; 5] = [
    "skills/{}/",
    "{}/",
    ".claude/skills/{}/",
    "skills/.curated/{}/",
    "",
];
/// A `SKILL.md` longer than this isn't read.
const MAX_ABOUT: &str = "262144";
/// The characters kept of what a skill says it does.
const ABOUT_CHARS: usize = 400;

/// What the skill `f` says it does, read in its `SKILL.md` at the latest commit of its
/// repository; None: it isn't where such files usually are, or says nothing.
pub fn about(f: &Found) -> Result<Option<String>, String> {
    let p = crate::sync::shell_path();
    let curl = crate::sync::which("curl", &p)
        .ok_or_else(|| crate::tr!("« curl » introuvable", "« curl » not found").to_string())?;
    about_from(f, |path| {
        let o = crate::proc::command(&curl)
            .args(["-q", "-sS", "-f", "--proto", "=https", "--max-time", "8"])
            .args(["--max-filesize", MAX_ABOUT])
            .arg(format!(
                "https://raw.githubusercontent.com/{}/HEAD/{path}",
                f.repo
            ))
            .env("PATH", &p)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        match o.status.code() {
            Some(0) => Ok(Some(String::from_utf8_lossy(&o.stdout).into_owned())),
            // GitHub answered that there is no such file.
            Some(22) => Ok(None),
            _ => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        }
    })
}

/// `about`, each file of the repository read by `read` (None: there is no such file).
fn about_from(
    f: &Found,
    read: impl Fn(&str) -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    for folder in FOLDERS {
        let path = format!("{}SKILL.md", folder.replace("{}", &f.skill));
        let Some(text) = read(&path)? else { continue };
        let (name, description) = super::front_matter(&text);
        // At the top of the repository it may be another skill's.
        if folder.is_empty() && !name.is_some_and(|n| n.eq_ignore_ascii_case(&f.skill)) {
            continue;
        }
        return Ok(description.map(|d| plain(&d)).filter(|d| !d.is_empty()));
    }
    Ok(None)
}

/// A text of the Internet, to be shown: on one line, cut, without a character that can't be
/// seen or that turns the line around.
pub fn plain(text: &str) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let seen = |c: &char| !c.is_control() && !super::scan::is_hidden(*c);
    one.chars().filter(seen).take(ABOUT_CHARS).collect()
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
    fn what_a_skill_does_is_read_where_it_usually_is() {
        let found = Found {
            repo: "acme/skills".into(),
            skill: "pdf".into(),
            name: "pdf".into(),
            installs: 0,
        };
        let file = |name: &str| {
            format!("---\nname: {name}\ndescription: Lit\u{202E} les\u{200B} PDF\n---\n")
        };
        let at = |path: &'static str, text: String| {
            about_from(&found, move |p| Ok((p == path).then(|| text.clone())))
        };
        let said = Ok(Some("Lit les PDF".to_string()));
        assert_eq!(at("skills/pdf/SKILL.md", file("pdf")), said);
        assert_eq!(at(".claude/skills/pdf/SKILL.md", file("pdf")), said);
        // The repository's own file counts only for the skill it names.
        assert_eq!(at("SKILL.md", file("PDF")), said);
        assert_eq!(at("SKILL.md", file("docx")), Ok(None));
        assert_eq!(at("elsewhere/SKILL.md", file("pdf")), Ok(None));
        assert_eq!(at("skills/pdf/SKILL.md", "# pdf".into()), Ok(None));
        assert!(about_from(&found, |_| Err("hors ligne".into())).is_err());
    }

    #[test]
    fn a_text_of_the_internet_is_made_plain() {
        assert_eq!(plain("a\n  b\u{7}\u{2066}c"), "a bc");
        assert_eq!(plain(&"x".repeat(9_000)).len(), ABOUT_CHARS);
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
