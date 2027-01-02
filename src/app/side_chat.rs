//! The conversation the right-hand panel used to have on a project without code, one file per
//! project (`conversations/<project>.json`, on this computer only): each one joins the other
//! conversations (`chat_history`) once, and its file is left as it is. Here too: a message
//! answered from the exchange alone, for a conversation no AI has kept a session of.

use super::ai_fill::{Answered, QuickAnswer, Slot, asked_with, spawn};
use super::chat_history::{Chats, NO_PROJECT, SavedChat, SavedExchange};
use super::*;
use crate::project::{Project, StepStatus};
use crate::sessions::Tool;
use crate::sync::Question;
use crate::sync::openai::OpenAi;
use crate::sync::talk::{About, Said};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// One message of a former conversation, as its file holds it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Message {
    /// Written by the person (else by an AI).
    mine: bool,
    text: String,
    /// The AI that answered ("" for the person).
    by: String,
    at: u64,
    /// How many steps the answer proposed.
    steps: usize,
}

/// The messages as exchanges: a question, then its answer. A question left without one says
/// so; an answer without its question (the oldest messages were cut) keeps an empty one.
fn exchanges(messages: &[Message]) -> Vec<SavedExchange> {
    let unanswered = || {
        crate::tr!(
            "Ce message est resté sans réponse.",
            "This message got no answer."
        )
        .to_string()
    };
    let mut out: Vec<SavedExchange> = vec![];
    let mut waits = false;
    for m in messages {
        if m.mine {
            out.push(SavedExchange {
                question: m.text.clone(),
                answer: unanswered(),
                failed: true,
                ..Default::default()
            });
            waits = true;
            continue;
        }
        if !waits {
            out.push(SavedExchange::default());
        }
        if let Some(e) = out.last_mut() {
            e.answer = m.text.clone();
            e.failed = false;
            e.by = m.by.clone();
            e.steps = m.steps;
        }
        waits = false;
    }
    out
}

/// Joins the former conversations of `dir` to `chats`, each one once: whether some were, and
/// the files that can't be read.
pub(super) fn join_former(dir: &Path, chats: &mut Chats) -> (bool, Vec<PathBuf>) {
    let (mut changed, mut unreadable) = (false, vec![]);
    let Ok(files) = std::fs::read_dir(dir) else {
        return (false, unreadable);
    };
    let mut files: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    files.sort();
    for path in files {
        let project = match (path.file_stem(), path.extension()) {
            (Some(stem), Some(ext)) if ext == "json" => stem.to_string_lossy().to_string(),
            _ => continue,
        };
        if chats.joined.contains(&project) {
            continue;
        }
        // Not read this time (a disk away…): tried again at the next launch.
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match serde_json::from_slice::<Vec<Message>>(&bytes) {
            Ok(messages) => {
                if let (Some(first), Some(last)) = (messages.first(), messages.last()) {
                    chats.chats.push(SavedChat {
                        id: crate::model::new_id(),
                        project: project.clone(),
                        started: first.at,
                        at: last.at,
                        exchanges: exchanges(&messages),
                        ..Default::default()
                    });
                }
            }
            Err(_) => unreadable.push(path),
        }
        chats.joined.push(project);
        changed = true;
    }
    (changed, unreadable)
}

/// Where the former conversations of the space shown are; nowhere in tests.
pub(super) fn former_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(
        crate::store::workspace_path()
            .parent()?
            .join("conversations"),
    )
}

/// What the dashboard holds of a project, as the AI is told.
fn card(title: &str, pr: &Project) -> String {
    let mut out = format!(
        "{} : {title}\n{} : {}",
        crate::tr!("Titre", "Title"),
        crate::tr!("Statut", "Status"),
        pr.status.label()
    );
    if !pr.summary.trim().is_empty() {
        out.push_str(&format!(
            "\n\n## {}\n{}",
            crate::tr!("État des lieux", "State of play"),
            pr.summary.trim()
        ));
    }
    if !pr.steps.is_empty() {
        out.push_str(&format!("\n\n## {}", crate::tr!("Étapes", "Steps")));
        // The open ones first: a long list is cut short at the end.
        let (done, open): (Vec<_>, Vec<_>) =
            pr.steps.iter().partition(|s| s.status == StepStatus::Done);
        for s in open.iter().chain(done.iter().rev()) {
            let mark = if s.status == StepStatus::Done {
                "x"
            } else {
                " "
            };
            out.push_str(&format!("\n- [{mark}] {}", s.title));
        }
    }
    out
}

/// The agent of a project's most recent session.
fn project_agent(pr: &Project) -> Option<Tool> {
    pr.sessions
        .iter()
        .filter_map(|s| Tool::from_name(&s.tool).map(|t| (s.last_activity, t)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, t)| t)
}

/// Every message of a thread, the oldest first: whether the person wrote it, and its text. A
/// question that got no answer stays alone.
fn said(a: &QuickAnswer) -> Vec<(bool, String)> {
    let last = (&a.question, &a.answer);
    a.earlier
        .iter()
        .map(|(q, r, ..)| (q, r))
        .chain(std::iter::once(last))
        .flat_map(|(q, r)| [Some((true, q.clone())), r.clone().ok().map(|r| (false, r))])
        .flatten()
        .filter(|(_, text)| !text.trim().is_empty())
        .collect()
}

/// The most of an exchange told again about a page, its end kept (characters).
const TOLD_MAX: usize = 8_000;

/// A page's context, followed by the exchange so far.
fn page_and_exchange(page: &str, before: &[(bool, String)]) -> String {
    let told: Vec<String> = before
        .iter()
        .map(|(mine, text)| {
            let who = if *mine {
                crate::tr!("Personne", "Person")
            } else {
                crate::tr!("Toi", "You")
            };
            format!("[{who}]\n{}", text.trim())
        })
        .collect();
    let told = told.join("\n\n");
    let skip = told.chars().count().saturating_sub(TOLD_MAX);
    let told: String = told.chars().skip(skip).collect();
    let title = crate::tr!("Votre échange jusqu'ici", "Your exchange so far");
    format!("{}\n\n## {title}\n\n{told}", page.trim())
}

impl NotesApp {
    /// Sends `message` and its `pictures` on the thread `a` of project (or page, or `NO_PROJECT`)
    /// `pid`, which has no session to carry on: the exchange so far goes with it. `stop`: set
    /// when the person stops the AI. None when the page is gone.
    pub(super) fn answer_from_thread(
        &self,
        ctx: &egui::Context,
        pid: &str,
        a: &QuickAnswer,
        message: String,
        pictures: Vec<String>,
        stop: Arc<AtomicBool>,
    ) -> Option<Slot<Result<Answered, String>>> {
        let mut before = said(a);
        // Sent again after a failure: once is enough.
        if a.answer.is_err() && a.question.trim() == message.trim() {
            before.pop();
        }
        let page = self.ws.page(pid);
        let general = pid == NO_PROJECT;
        if general || super::ai_fill::outside_project(&self.ws, pid) {
            let context = if general {
                String::new()
            } else {
                super::chat_context::page_context(&self.ws, pid)
            };
            let context = if before.is_empty() {
                context
            } else {
                page_and_exchange(&context, &before)
            };
            let (tool, model, web) = (a.tool, a.model.clone(), !a.no_web);
            let teams = super::ai_fill::team_names(&self.ws);
            return Some(spawn(ctx, move || {
                asked_with(&pictures, &stop, |images| {
                    let q = Question {
                        chosen: tool.map(|t| (t, model.as_deref())),
                        images,
                        web,
                        teams: &teams,
                        ..Question::new(&message, &stop)
                    };
                    let got = if general {
                        crate::sync::page::ask_general(&context, &q)
                    } else {
                        crate::sync::page::ask(&context, &q)
                    };
                    got.map(Answered::from)
                })
            }));
        }
        let page = page?;
        let pr = page.project.as_ref()?;
        let folder = pr.folder.clone();
        let about = About {
            card: card(&page.display_title(), pr),
            notes: crate::store::page_to_markdown(&self.ws, page),
        };
        let choice = self.ws.settings.text_model.clone();
        let chosen = self.ai.chat_ai.get(pid).and_then(|c| c.tool);
        let prefer = a.tool.or(chosen).or_else(|| project_agent(pr));
        let (prefer, use_model) = self
            .ws
            .settings
            .task_route(crate::model::AiTask::Chat, prefer);
        let (web, project) = (!a.no_web, page.id.clone());
        let teams = super::ai_fill::team_names(&self.ws);
        Some(spawn(ctx, move || {
            let history: Vec<Said> = before
                .iter()
                .map(|(mine, text)| Said { mine: *mine, text })
                .collect();
            // Made here: reading its key may take a moment.
            let model = if use_model {
                OpenAi::chosen(&choice)
            } else {
                None
            };
            asked_with(&pictures, &stop, |images| {
                let q = Question {
                    prefer,
                    images,
                    web,
                    history: Some(&project),
                    teams: &teams,
                    ..Question::new(&message, &stop)
                };
                crate::sync::talk::reply(&folder, &about, &history, &q, model.as_ref()).map(
                    |(reply, by)| Answered {
                        answer: reply.text,
                        by,
                        tool: None,
                        resume: None,
                        reads: reply.reads,
                    },
                )
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORMER: &str = r#"[{"mine":true,"text":"Par quoi commencer ?","at":10},
        {"mine":false,"text":"Par le plan.","by":"Codex","at":20,"steps":1},
        {"mine":true,"text":"Et après ?","at":30}]"#;

    #[test]
    fn a_former_conversation_joins_the_others_once_and_keeps_its_file() {
        let dir = std::env::temp_dir().join(format!("orchestra-former-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p1.json"), FORMER).unwrap();
        std::fs::write(dir.join("p2.json"), "pas du JSON").unwrap();
        std::fs::write(dir.join("notes.txt"), "autre chose").unwrap();
        let mut chats = Chats::default();
        let (changed, unreadable) = join_former(&dir, &mut chats);
        assert!(changed);
        assert_eq!(unreadable, [dir.join("p2.json")]);
        let c = chats.of("p1")[0].clone();
        assert_eq!(c.title(), "Par quoi commencer ?");
        assert_eq!((c.started, c.at, c.exchanges.len()), (10, 30, 2));
        let first = &c.exchanges[0];
        assert_eq!(
            (first.answer.as_str(), first.failed),
            ("Par le plan.", false)
        );
        assert_eq!((first.by.as_str(), first.steps), ("Codex", 1));
        // The message nobody answered is kept, and can be sent again.
        assert_eq!(c.exchanges[1].question, "Et après ?");
        assert!(c.exchanges[1].failed);

        // The next launch: nothing more, even once it is deleted from the history.
        chats.remove(&c.id);
        assert_eq!(join_former(&dir, &mut chats), (false, vec![]));
        assert!(chats.chats.is_empty());
        assert_eq!(
            std::fs::read_to_string(dir.join("p1.json")).unwrap(),
            FORMER
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("p2.json")).unwrap(),
            "pas du JSON"
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(join_former(&dir, &mut chats), (false, vec![]));
    }

    #[test]
    fn a_thread_without_a_session_is_told_again_without_its_failures() {
        let a = QuickAnswer {
            question: "Et après ?".into(),
            answer: Err("panne".into()),
            by: String::new(),
            steps: 0,
            resume: None,
            tool: None,
            pictures: vec![],
            earlier: vec![("Un ?".into(), Ok("Oui.".into()), "Codex".into(), 0, vec![], vec![])],
            chat: "c".into(),
            model: None,
            no_web: false,
            reads: vec![],
        };
        let told = said(&a);
        let told: Vec<(bool, &str)> = told.iter().map(|(m, t)| (*m, t.as_str())).collect();
        assert_eq!(
            told,
            [(true, "Un ?"), (false, "Oui."), (true, "Et après ?")]
        );
    }

    #[test]
    fn a_page_s_long_exchange_keeps_its_end() {
        let before = [(true, "é".repeat(TOLD_MAX)), (false, "La fin.".into())];
        let told = page_and_exchange("# Recettes\n", &before);
        assert!(told.starts_with("# Recettes\n\n## Votre échange jusqu'ici\n\n"));
        assert!(told.ends_with("[Toi]\nLa fin."));
        assert!(told.chars().count() < TOLD_MAX + 100);
    }

    #[test]
    fn the_card_gives_the_project_state_and_open_steps_first() {
        let mut pr = Project::default();
        pr.summary = "En bonne voie".into();
        let done = pr.add_step("Fait", "ia");
        pr.set_step_status(&done, StepStatus::Done);
        pr.add_step("À faire", "ia");
        let card = card("Orchestra", &pr);
        assert!(card.contains("Orchestra") && card.contains("En bonne voie"));
        assert!(card.find("[ ] À faire") < card.find("[x] Fait"));
    }
}
