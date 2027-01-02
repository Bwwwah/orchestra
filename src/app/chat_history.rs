//! The conversations of each project with the AI, kept on this computer: every exchange is
//! written to `conversations.json` in the space's folder, never in `workspace.json` (which a
//! shared project hands to the team). « Nouvelle conversation » leaves the current one in
//! this history, and an older one can be taken up again: its thread comes back, and a reply
//! goes on the AI's same session when it gave one.

use super::ai_fill::{Exchange, QuickAnswer};
use super::ask_ui::proposal::Proposal;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many conversations a project keeps: the oldest go first.
pub const KEEP: usize = 200;

/// The `project` of a general question's conversation: it is about no project.
pub const NO_PROJECT: &str = "";

/// One exchange: the question, the answer (or why there is none), who answered, and how many
/// steps it proposed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedExchange {
    pub question: String,
    pub answer: String,
    /// The answer is the reason it failed.
    pub failed: bool,
    pub by: String,
    pub steps: usize,
    /// The pictures joined to the question, by their names (`task_images`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
    /// What the AI opened to answer.
    #[serde(deserialize_with = "crate::lenient::vec", skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<crate::sync::reads::Read>,
    /// The tasks the answer proposes, as the person left them.
    #[serde(
        deserialize_with = "crate::lenient::or_default",
        skip_serializing_if = "Proposal::is_empty"
    )]
    pub proposal: Proposal,
}

/// A project's conversation: its exchanges in order, and how to carry it on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedChat {
    pub id: String,
    /// The project's page id, or the page's own when it belongs to no project; `NO_PROJECT` for
    /// a general question.
    pub project: String,
    pub started: u64,
    /// Last exchange.
    pub at: u64,
    pub exchanges: Vec<SavedExchange>,
    pub resume: Option<crate::sync::Resume>,
    /// The AI that answered (`Tool::name`), to send replies to the same one.
    pub tool: String,
    /// The model chosen for it in its « IA » menu; empty: the AI's default.
    pub model: String,
    /// « Recherche web » is off for its next replies.
    pub no_web: bool,
    /// What came out of it: the steps added to the project (their ids), how many decisions
    /// and pages, and the debate opened (its id).
    pub tasks: Vec<String>,
    pub decisions: usize,
    pub pages: usize,
    pub debate: String,
}

impl SavedChat {
    /// The first question: how the conversation is named in the list.
    pub fn title(&self) -> &str {
        self.exchanges
            .first()
            .map(|e| e.question.as_str())
            .unwrap_or_default()
    }

    /// What came out of it, in a few words: « 3 tâches ajoutées · débat ouvert ». Empty when
    /// nothing did.
    pub fn gave(&self) -> String {
        let mut out: Vec<String> = vec![];
        let n = self.tasks.len();
        let s = crate::i18n::plural(n);
        if n > 0 {
            out.push(crate::trf!("{n} tâche{s} ajoutée{s}", "{n} task{s} added"));
        }
        let n = self.decisions;
        let s = crate::i18n::plural(n);
        if n > 0 {
            out.push(crate::trf!(
                "{n} décision{s} notée{s}",
                "{n} decision{s} noted"
            ));
        }
        let n = self.pages;
        let s = crate::i18n::plural(n);
        if n > 0 {
            out.push(crate::trf!("{n} page{s} créée{s}", "{n} page{s} created"));
        }
        if !self.debate.is_empty() {
            out.push(crate::tr!("débat ouvert", "debate opened").into());
        }
        out.join(" · ")
    }

    /// The thread to show and carry on, as the conversation holds it while open.
    pub fn to_answer(&self) -> Option<QuickAnswer> {
        let (last, earlier) = self.exchanges.split_last()?;
        let result = |e: &SavedExchange| {
            if e.failed {
                Err(e.answer.clone())
            } else {
                Ok(e.answer.clone())
            }
        };
        Some(QuickAnswer {
            question: last.question.clone(),
            answer: result(last),
            by: last.by.clone(),
            steps: last.steps,
            resume: self.resume.clone(),
            tool: crate::sessions::Tool::from_name(&self.tool),
            pictures: last.pictures.clone(),
            earlier: earlier
                .iter()
                .map(|e| {
                    let (question, by) = (e.question.clone(), e.by.clone());
                    (question, result(e), by, e.steps, e.pictures.clone(), e.reads.clone())
                })
                .collect(),
            chat: self.id.clone(),
            model: Some(self.model.clone()).filter(|m| !m.is_empty()),
            no_web: self.no_web,
            reads: last.reads.clone(),
        })
    }
}

/// Every exchange of a thread, the earlier ones first.
fn exchanges_of(a: &QuickAnswer) -> Vec<SavedExchange> {
    let saved = |(q, r, by, steps, pictures, reads): &Exchange| SavedExchange {
        question: q.clone(),
        answer: match r {
            Ok(s) | Err(s) => s.clone(),
        },
        failed: r.is_err(),
        by: by.clone(),
        steps: *steps,
        pictures: pictures.clone(),
        reads: reads.clone(),
        proposal: Proposal::default(),
    };
    a.earlier
        .iter()
        .chain(std::iter::once(&(
            a.question.clone(),
            a.answer.clone(),
            a.by.clone(),
            a.steps,
            a.pictures.clone(),
            a.reads.clone(),
        )))
        .map(saved)
        .collect()
}

/// The conversations of a space's projects.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chats {
    pub chats: Vec<SavedChat>,
    /// The projects whose former panel conversation joined these (`side_chat::join_former`).
    pub joined: Vec<String>,
}

impl Chats {
    /// The file's conversations; none when it is missing or unreadable. An unreadable one is
    /// copied beside it first: the next exchange writes over it.
    pub fn load(path: &Path) -> Chats {
        let Ok(bytes) = std::fs::read(path) else {
            return Chats::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let aside = path.with_extension(format!("illisible-{}.json", crate::model::now_ms()));
            if let Err(e) = std::fs::write(&aside, &bytes) {
                eprintln!("orchestra: unreadable conversations not set aside ({e})");
            }
            Chats::default()
        })
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, &bytes)
    }

    /// The pictures of every question, by their names.
    pub fn pictures(&self) -> std::collections::HashSet<String> {
        let exchanges = self.chats.iter().flat_map(|c| &c.exchanges);
        exchanges.flat_map(|e| e.pictures.iter().cloned()).collect()
    }

    /// A project's conversations, the latest first.
    pub fn of(&self, project: &str) -> Vec<&SavedChat> {
        let mut v: Vec<&SavedChat> = self
            .chats
            .iter()
            .filter(|c| c.project == project && !c.exchanges.is_empty())
            .collect();
        v.sort_by(|a, b| b.at.cmp(&a.at));
        v
    }

    /// Every conversation, the latest first.
    pub fn all(&self) -> Vec<&SavedChat> {
        let mut v: Vec<&SavedChat> = self
            .chats
            .iter()
            .filter(|c| !c.exchanges.is_empty())
            .collect();
        v.sort_by(|a, b| b.at.cmp(&a.at));
        v
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut SavedChat> {
        self.chats.iter_mut().find(|c| c.id == id)
    }

    pub fn get(&self, id: &str) -> Option<&SavedChat> {
        self.chats.iter().find(|c| c.id == id)
    }

    /// Whether the command `cmd` reopens one of these conversations in a terminal, with the
    /// options of the space's AI or without.
    pub fn reopened_by(&self, cmd: &str) -> bool {
        self.chats
            .iter()
            .filter_map(|c| c.resume.as_ref())
            .any(|r| cmd.split_whitespace().any(|word| word == r.session))
    }

    /// Write project `project`'s thread `a` in its conversation (`a.chat`), or in a new one
    /// when it has none yet; the conversation's id. A project keeps its `KEEP` latest.
    pub fn record(&mut self, project: &str, a: &QuickAnswer, now: u64) -> String {
        let exchanges = exchanges_of(a);
        let tool = a.tool.map(|t| t.name().to_string()).unwrap_or_default();
        let model = a.model.clone().unwrap_or_default();
        let id = match self
            .chats
            .iter_mut()
            .find(|c| !a.chat.is_empty() && c.id == a.chat)
        {
            Some(c) => {
                // The thread doesn't know what the person made of the tasks proposed.
                let kept = std::mem::replace(&mut c.exchanges, exchanges);
                for (new, old) in c.exchanges.iter_mut().zip(kept) {
                    new.proposal = old.proposal;
                }
                c.at = now;
                c.resume = a.resume.clone().or(c.resume.take());
                if !tool.is_empty() {
                    c.tool = tool;
                }
                c.model = model;
                c.no_web = a.no_web;
                c.id.clone()
            }
            None => {
                let id = if a.chat.is_empty() {
                    crate::model::new_id()
                } else {
                    a.chat.clone()
                };
                self.chats.push(SavedChat {
                    id: id.clone(),
                    project: project.to_string(),
                    started: now,
                    at: now,
                    exchanges,
                    resume: a.resume.clone(),
                    tool,
                    model,
                    no_web: a.no_web,
                    ..Default::default()
                });
                id
            }
        };
        let old: Vec<String> = self
            .of(project)
            .iter()
            .skip(KEEP)
            .map(|c| c.id.clone())
            .collect();
        self.chats.retain(|c| !old.contains(&c.id));
        id
    }

    pub fn remove(&mut self, id: &str) {
        self.chats.retain(|c| c.id != id);
    }

    /// Each project's latest conversation, to show it again at launch.
    pub fn latest(&self) -> Vec<&SavedChat> {
        let mut seen = std::collections::HashSet::new();
        self.all()
            .into_iter()
            .filter(|c| seen.insert(c.project.clone()))
            .collect()
    }
}

/// The file of the space shown; none in tests, which keep the history in memory.
pub fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::space::dir_of(&crate::store::space_id()).join("conversations.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(what: &str) -> crate::sync::reads::Read {
        crate::sync::reads::Read {
            kind: crate::sync::reads::Kind::File,
            what: what.into(),
        }
    }

    fn answer(q: &str, a: &str, earlier: Vec<Exchange>, chat: &str) -> QuickAnswer {
        QuickAnswer {
            question: q.into(),
            answer: Ok(a.into()),
            by: "Claude Code".into(),
            steps: 0,
            resume: Some(crate::sync::Resume {
                session: "s1".into(),
                cwd: "/tmp".into(),
                cmd: "claude --resume s1".into(),
            }),
            tool: Some(crate::sessions::Tool::ClaudeCode),
            pictures: vec![format!("{q}.png")],
            earlier,
            chat: chat.into(),
            model: None,
            no_web: false,
            reads: vec![read(a)],
        }
    }

    #[test]
    fn a_thread_is_kept_whole_and_comes_back_the_same() {
        let mut c = Chats::default();
        let first = answer("Faut-il un mode hors ligne ?", "Oui.", vec![], "");
        let id = c.record("p1", &first, 10);
        assert!(!id.is_empty());
        // A reply on the same thread: the same conversation, one more exchange.
        let mut next = answer(
            "Et la synchro ?",
            "Plus tard.",
            vec![(
                "Faut-il un mode hors ligne ?".into(),
                Ok("Oui.".into()),
                "Claude Code".into(),
                0,
                vec!["un.png".into()],
                vec![read("src/un.rs")],
            )],
            &id,
        );
        next.answer = Err("Délai dépassé".into());
        next.model = Some("opus".into());
        next.no_web = true;
        assert_eq!(c.record("p1", &next, 20), id);
        assert_eq!(c.chats.len(), 1);
        let saved = c.get(&id).unwrap();
        assert_eq!(saved.title(), "Faut-il un mode hors ligne ?");
        assert_eq!((saved.started, saved.at), (10, 20));
        let back = saved.to_answer().unwrap();
        assert_eq!(back.question, "Et la synchro ?");
        assert_eq!(back.answer, Err("Délai dépassé".into()));
        assert_eq!(back.earlier, next.earlier);
        assert_eq!(back.pictures, ["Et la synchro ?.png"]);
        assert_eq!((back.reads, back.no_web), (vec![read("Plus tard.")], true));
        let mut pictures: Vec<String> = c.pictures().into_iter().collect();
        pictures.sort();
        assert_eq!(pictures, ["Et la synchro ?.png", "un.png"]);
        assert_eq!(back.tool, Some(crate::sessions::Tool::ClaudeCode));
        assert_eq!(back.resume, next.resume);
        assert_eq!(back.chat, id);
        assert_eq!(
            back.model.as_deref(),
            Some("opus"),
            "the model chosen comes back with it"
        );
        let other = c.record("p1", &first, 30);
        assert_eq!(c.get(&other).unwrap().to_answer().unwrap().model, None);
    }

    #[test]
    fn conversations_are_listed_latest_first_per_project_and_capped() {
        let mut c = Chats::default();
        for i in 0..(KEEP as u64 + 3) {
            c.record("p1", &answer(&format!("q{i}"), "r", vec![], ""), i);
        }
        c.record("p2", &answer("autre", "r", vec![], ""), 1);
        let p1 = c.of("p1");
        assert_eq!(p1.len(), KEEP, "the oldest go");
        assert_eq!(p1[0].title(), format!("q{}", KEEP + 2));
        assert_eq!(c.of("p2").len(), 1);
        let latest: Vec<&str> = c.latest().iter().map(|c| c.title()).collect();
        assert_eq!(latest, vec![format!("q{}", KEEP + 2).as_str(), "autre"]);
        let id = p1[0].id.clone();
        c.remove(&id);
        assert!(c.get(&id).is_none());
    }

    #[test]
    fn only_the_commands_of_these_conversations_are_recognised() {
        let mut c = Chats::default();
        assert!(!c.reopened_by("claude --resume s1"));
        c.record("p1", &answer("q", "r", vec![], ""), 1);
        assert!(c.reopened_by("claude --resume s1"));
        assert!(c.reopened_by("claude --model opus --resume s1"));
        for other in ["claude", "claude --resume s10", "codex resume s2", ""] {
            assert!(!c.reopened_by(other), "{other:?}");
        }
    }

    #[test]
    fn the_file_is_read_back_and_a_bad_one_is_empty() {
        let dir = std::env::temp_dir().join(format!("orchestra-chats-{}", crate::model::new_id()));
        let path = dir.join("conversations.json");
        assert_eq!(Chats::load(&path), Chats::default());
        let mut c = Chats::default();
        c.record("p1", &answer("q", "r", vec![], ""), 5);
        c.save(&path).unwrap();
        assert_eq!(Chats::load(&path), c);
        std::fs::write(&path, "pas du json").unwrap();
        assert_eq!(Chats::load(&path), Chats::default());
        // Set aside whole, before anything is written over it.
        let aside = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .find(|f| f.file_name().to_string_lossy().contains("illisible"))
            .expect("a copy of the unreadable file");
        assert_eq!(
            std::fs::read_to_string(aside.path()).unwrap(),
            "pas du json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tasks_proposed_stay_as_the_person_left_them() {
        use crate::app::ask_ui::proposal::Task;
        let mut c = Chats::default();
        let first = answer("q", "r", vec![], "");
        let id = c.record("p1", &first, 1);
        let mine = Proposal {
            tasks: vec![Task {
                title: "Tests : relire".into(),
                details: "Corrigé à la main.".into(),
                keep: Some(false),
                ..Default::default()
            }],
            project: "p1".into(),
            closed: true,
            design: "s1".into(),
            drawn: 5,
            debate: "d1".into(),
        };
        c.get_mut(&id).unwrap().exchanges[0].proposal = mine.clone();
        // A reply carries the thread on, which knows nothing of them.
        let before = (
            first.question,
            first.answer,
            first.by,
            1,
            first.pictures,
            first.reads,
        );
        c.record("p1", &answer("encore", "r", vec![before], &id), 2);
        let back: Chats = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        let exchanges = &back.get(&id).unwrap().exchanges;
        assert_eq!(exchanges.len(), 2);
        assert_eq!(exchanges[0].proposal, mine);
        assert!(exchanges[1].proposal.is_empty());
    }

    #[test]
    fn what_came_out_of_it_stays_through_the_next_exchanges() {
        let mut c = Chats::default();
        let id = c.record("p1", &answer("q", "r", vec![], ""), 1);
        assert_eq!(c.get(&id).unwrap().gave(), "");
        let chat = c.get_mut(&id).unwrap();
        chat.tasks = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(chat.gave(), "3 tâches ajoutées");
        chat.tasks.truncate(1);
        chat.decisions = 1;
        chat.pages = 2;
        chat.debate = "d".into();
        c.record("p1", &answer("encore", "r", vec![], &id), 2);
        assert_eq!(
            c.get(&id).unwrap().gave(),
            "1 tâche ajoutée · 1 décision notée · 2 pages créées · débat ouvert"
        );
        // A file written before these were kept.
        let old = r#"{"chats":[{"id":"x","project":"p","exchanges":[{"question":"q"}]}]}"#;
        let old: Chats = serde_json::from_str(old).unwrap();
        assert_eq!(old.all()[0].gave(), "");
        assert!(old.joined.is_empty());
        assert!(!old.all()[0].no_web && old.all()[0].exchanges[0].reads.is_empty());
    }
}
