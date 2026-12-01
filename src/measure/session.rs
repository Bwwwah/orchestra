//! The review itself: an AI session, read-only, that starts from what was measured and
//! gives a list of simplifications. It changes nothing: it may only read files and ask
//! git for the history. Started by a click, on a thread; the answer is kept as text.

use super::{LONG_FILE, LONG_FUNCTION, Measures};
use crate::LockOrRecover;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// What the reviewer may use: reading and git's own history. No shell, no writing, no MCP.
const TOOLS: &str = "Read,Glob,Grep,Bash(git log:*),Bash(git show:*),Bash(git diff:*),\
                     Bash(git status:*),Bash(ls:*)";

const MAX_TURNS: u32 = 60;

/// Rows of each measure given to the AI: it has the tools to look further itself.
const ROWS: usize = 15;

/// The prompt: the rules of the review, then the measures the AI starts from.
pub fn prompt(m: &Measures, linter: Option<&super::lint::Report>) -> String {
    let mut p = String::from(
        "Tu fais une relecture de code pour Orchestra : chercher comment SIMPLIFIER le code de ce \
         dossier SANS CHANGER CE QU'IL FAIT. Ne modifie RIEN : aucun fichier, aucun commit, \
         aucune commande qui écrit. Tu peux lire les fichiers et l'historique git.\n\
         Pars des mesures ci-dessous (faites sans IA, donc approximatives : vérifie dans le code \
         avant de conclure), puis lis les fichiers concernés. Cherche surtout : fichiers et \
         fonctions trop longs à découper, code répété à factoriser, dépendances ou code mort à \
         retirer, abstractions inutiles. Ignore les goûts de style.\n\
         Pour chaque simplification, donne : le fichier et la fonction, ce qu'il faut changer, le \
         gain attendu (lignes ou complexité en moins) et le risque de changer le comportement. \
         Réponds en français.\n",
    );
    p.push_str(super::rank::FORMAT);
    p.push_str("\n\n");
    p.push_str(&format!(
        "## Mesures\n\nCode : {} fichiers, {} lignes.\n",
        m.files.len(),
        m.lines()
    ));
    section(
        &mut p,
        &format!("Fichiers de plus de {LONG_FILE} lignes"),
        m.files
            .iter()
            .filter(|f| f.lines > LONG_FILE)
            .map(|f| format!("{} : {} lignes", f.path, f.lines)),
    );
    section(
        &mut p,
        &format!("Fonctions de plus de {LONG_FUNCTION} lignes"),
        m.functions
            .iter()
            .filter(|f| f.lines > LONG_FUNCTION)
            .map(|f| {
                format!(
                    "{} : {} ({} lignes, ligne {})",
                    f.path, f.name, f.lines, f.line
                )
            }),
    );
    section(
        &mut p,
        "Code répété",
        m.duplicates.iter().map(|d| {
            let places: Vec<String> = d
                .places
                .iter()
                .map(|x| format!("{}:{}-{}", x.path, x.line, x.end))
                .collect();
            format!("{} lignes, en {}", d.lines, places.join(" ; "))
        }),
    );
    section(
        &mut p,
        "Dépendances qui semblent sans usage",
        m.dependencies
            .unused
            .iter()
            .map(|u| format!("{} (dans {})", u.name, u.manifest)),
    );
    if let Some(r) = linter {
        section(
            &mut p,
            "Avertissements du linter",
            r.runs.iter().flat_map(|run| {
                run.warnings.iter().map(move |w| {
                    let what = if w.rule.is_empty() {
                        &w.message
                    } else {
                        &w.rule
                    };
                    format!("{}:{} {what}", w.path, w.line)
                })
            }),
        );
    }
    p
}

/// A titled list of at most `ROWS` rows, with how many were left out; nothing when empty.
fn section(p: &mut String, title: &str, rows: impl Iterator<Item = String>) {
    let rows: Vec<String> = rows.collect();
    if rows.is_empty() {
        return;
    }
    p.push_str(&format!("\n### {title} ({})\n", rows.len()));
    for r in rows.iter().take(ROWS) {
        p.push_str(&format!("- {r}\n"));
    }
    if rows.len() > ROWS {
        p.push_str(&format!("- … et {} autres\n", rows.len() - ROWS));
    }
}

/// What a finished review gave.
#[derive(Debug)]
pub struct Review {
    pub ai: String,
    /// The answer as written, shown when it could not be read as a list.
    pub text: String,
    pub ranked: Vec<super::rank::Simplification>,
}

/// Where the review of a folder stands.
#[derive(Clone, Debug)]
pub enum State {
    NotRun,
    Running,
    /// The AI's name, its answer and the simplifications read from it (ranked, possibly
    /// none when the AI ignored the format), or why it failed.
    Done(Arc<Result<Review, String>>),
}

static SEEN: LazyLock<Mutex<HashMap<String, State>>> = LazyLock::new(Default::default);

pub fn state(folder: &str) -> State {
    let seen = SEEN.lock_or_recover();
    seen.get(folder.trim()).cloned().unwrap_or(State::NotRun)
}

/// Run the review on a thread, unless it is running already. `done` is called from the thread.
pub fn start(
    folder: &str,
    m: Arc<Measures>,
    linter: Option<Arc<super::lint::Report>>,
    done: impl FnOnce() + Send + 'static,
) {
    let folder = folder.trim().to_string();
    {
        let mut seen = SEEN.lock_or_recover();
        if matches!(seen.get(&folder), Some(State::Running)) {
            return;
        }
        seen.insert(folder.clone(), State::Running);
    }
    std::thread::spawn(move || {
        let dir = crate::project::normalize_folder(&folder);
        let text = prompt(&m, linter.as_deref());
        let result = std::panic::catch_unwind(|| {
            crate::sync::ask(&dir.to_string_lossy(), text, TOOLS, MAX_TURNS, None).map(
                |(answer, tool)| {
                    let text = crate::richtext::clean(&answer, 20_000);
                    Review {
                        ai: tool.name().to_string(),
                        ranked: super::rank::parse(&text),
                        text,
                    }
                },
            )
        })
        .unwrap_or_else(|_| Err("la relecture a planté".to_string()));
        SEEN.lock_or_recover()
            .insert(folder, State::Done(Arc::new(result)));
        done();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{File, Function};

    #[test]
    fn the_prompt_forbids_writing_and_lists_the_measures() {
        let m = Measures {
            files: vec![File {
                path: "src/a.rs".into(),
                lines: 900,
            }],
            functions: vec![Function {
                path: "src/a.rs".into(),
                name: "run".into(),
                line: 10,
                lines: 120,
            }],
            ..Default::default()
        };
        let p = prompt(&m, None);
        assert!(p.contains("Ne modifie RIEN"));
        assert!(p.contains("src/a.rs : 900 lignes"));
        assert!(p.contains("run (120 lignes, ligne 10)"));
        // Nothing measured under a heading: no heading.
        assert!(!p.contains("Code répété"));
        assert!(!p.contains("linter"));
    }

    #[test]
    fn a_long_list_is_cut() {
        let mut p = String::new();
        section(&mut p, "T", (0..40).map(|i| i.to_string()));
        assert!(p.contains("(40)"));
        assert!(p.contains("et 25 autres"));
    }

    #[test]
    fn the_reviewer_cannot_write() {
        assert!(!TOOLS.contains("Edit") && !TOOLS.contains("Write"));
        assert!(!TOOLS.contains("commit"));
    }
}
