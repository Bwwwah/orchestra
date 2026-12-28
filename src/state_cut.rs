//! The state of play an autonomous session reads before each step (MCP `get_project_state`),
//! without the long texts it has no use for yet: the details of the steps that come later and
//! the end of the decisions. It weighed 10 % of a session's tokens, since an answer is sent
//! again with every later request.
//!
//! Nothing is lost: what is cut says how much is missing, `item` gives any text whole, and
//! `update_step` gives the details of a step taken « doing » if they had been cut.
//! Settings › AI turns it off (`Settings::full_state`).

use crate::LockOrRecover;
use crate::auto::Agent;
use crate::project::{Project, StepStatus};
use crate::rtk_stats::Saving;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use unicode_segmentation::UnicodeSegmentation;

/// The characters kept of a later step's details, and of a decision.
pub const STEP: usize = 200;
pub const DECISION: usize = 320;

/// A text barely longer than what is kept stays whole: the mark would weigh as much.
const SLACK: usize = 80;

/// What to cut in a state of play, and how much was. By default: nothing.
#[derive(Default)]
pub struct Cuts {
    on: bool,
    /// The steps (ids) whose details stay whole.
    whole: Vec<String>,
    /// The steps (ids) whose details were cut.
    cut: Vec<String>,
    /// The characters left out so far, the marks taken off.
    pub left_out: usize,
}

/// The steps cut in the last state of play this MCP server gave: one server per session.
static CUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Whether the session last read the step `id` with its details cut. Asked once: they are
/// given whole then.
pub fn was_cut(id: &str) -> bool {
    let mut cut = CUT.lock_or_recover();
    let before = cut.len();
    cut.retain(|c| c != id);
    cut.len() < before
}

impl Cuts {
    /// Cuts the long texts, except the details of the steps `whole`.
    pub fn new(whole: Vec<String>) -> Self {
        Cuts { on: true, whole, ..Default::default() }
    }

    pub fn step<'a>(&mut self, id: &str, details: &'a str) -> Cow<'a, str> {
        if self.whole.iter().any(|w| w == id) {
            return details.into();
        }
        let out = self.text(details, STEP);
        if let Cow::Owned(_) = out {
            self.cut.push(id.into());
        }
        out
    }

    /// This is the state of play the session now has: see `was_cut`.
    pub fn remember(self) {
        *CUT.lock_or_recover() = self.cut;
    }

    /// The beginning of `text`, `max` characters at most, then « […+N] »: N are missing.
    pub fn text<'a>(&mut self, text: &'a str, max: usize) -> Cow<'a, str> {
        let all = text.chars().count();
        if !self.on || all <= max + SLACK {
            return text.into();
        }
        let kept = beginning(text, max);
        let missing = all - kept.chars().count();
        let out = format!("{kept} […+{missing}]");
        self.left_out += all - out.chars().count();
        out.into()
    }

    /// Said once at the top of a state of play that was cut: how to read a text whole.
    pub fn note(&self) -> &'static str {
        if self.left_out == 0 {
            return "";
        }
        crate::tr!(
            "_Textes longs coupés : « […+N] » veut dire que N caractères manquent. Pour le texte entier : get_project_state avec item = le step_id d'une étape, ou l'identifiant entre crochets d'une décision._\n\n",
            "_Long texts are cut: « […+N] » means that N characters are missing. For the whole text: get_project_state with item = the step_id of a step, or the id in brackets of a decision._\n\n"
        )
    }
}

/// At most `max` characters of `text`, up to the end of a sentence or a line if there is one
/// in the second half, else of a word; never within an accented letter or an emoji.
fn beginning(text: &str, max: usize) -> &str {
    let mut end = 0;
    let mut chars = 0;
    for (i, g) in text.grapheme_indices(true) {
        chars += g.chars().count();
        if chars > max {
            break;
        }
        end = i + g.len();
    }
    let head = &text[..end];
    let sentence = [". ", "! ", "? ", ".\n", "\n"]
        .iter()
        .filter_map(|e| head.rfind(e).map(|i| i + e.trim_end().len()))
        .max()
        .filter(|i| *i > head.len() / 2);
    let at = sentence.or_else(|| head.rfind(char::is_whitespace)).unwrap_or(end);
    head[..at].trim_end()
}

/// The steps whose details a session reads whole: those under way, the next one, and the one
/// it was sent on (`sent_on`, empty: none).
pub fn whole_steps(pr: &Project, sent_on: &str) -> Vec<String> {
    let me = crate::store::holder_id();
    let now = crate::model::now_ms();
    let person = crate::project::session_person(&me, pr);
    let next = pr.next_step_as(&me, person.as_deref(), now).map(|s| s.id.clone());
    pr.steps
        .iter()
        .filter(|s| s.status == StepStatus::Doing || s.id == sent_on)
        .map(|s| s.id.clone())
        .chain(next)
        .collect()
}

/// Where the session of `agent` in `copy` notes what it was spared, next to RTK's database.
fn file(agent: Agent, copy: &Path) -> PathBuf {
    agent.config_dir(copy).join("state-cuts.jsonl")
}

/// Notes that an answer read at `at_ms` was `chars` characters shorter. Only an estimate shown
/// in the settings depends on it: a failure to write is left aside.
pub fn record(agent: Agent, copy: &Path, at_ms: u64, chars: usize) {
    use std::io::Write;
    let path = file(agent, copy);
    let _ = path.parent().map(std::fs::create_dir_all);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", serde_json::json!({"at": at_ms, "chars": chars}));
    }
}

/// What `record` noted, in tokens.
pub fn savings(agent: Agent, copy: &Path) -> Vec<Saving> {
    // The characters per token seen in the logs of each AI (`token_weight`).
    let per_token = if agent == Agent::Codex { 3.8 } else { 2.5 };
    std::fs::read_to_string(file(agent, copy))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let chars = v.get("chars")?.as_u64()?;
            Some(Saving { at_ms: v.get("at")?.as_u64()?, saved: (chars as f64 / per_token) as u64 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_at_a_sentence_and_says_what_is_missing() {
        let mut c = Cuts::new(vec!["gardee".into()]);
        let text = format!("{} Fin de l'idée. {}", "é".repeat(150), "mot ".repeat(100));
        let out = c.step("autre", &text).into_owned();
        let (kept, mark) = out.split_once(" […+").unwrap();
        assert!(kept.ends_with("Fin de l'idée."), "{out}");
        assert!(text.starts_with(kept));
        let missing: usize = mark.trim_end_matches(']').parse().unwrap();
        assert_eq!(kept.chars().count() + missing, text.chars().count());
        assert_eq!(c.left_out, text.chars().count() - out.chars().count());
        assert!(!c.note().is_empty());
        // The step to do keeps its exact text.
        assert_eq!(c.step("gardee", &text), text);
    }

    #[test]
    fn a_short_text_and_a_switched_off_cut_change_nothing() {
        let mut c = Cuts::new(vec![]);
        let almost = "a".repeat(STEP + SLACK);
        assert_eq!(c.text(&almost, STEP), almost);
        assert_eq!((c.left_out, c.note()), (0, ""));
        let long = "mot ".repeat(1000);
        let mut off = Cuts::default();
        assert_eq!(off.text(&long, STEP), long);
        assert_eq!(off.left_out, 0);
    }

    #[test]
    fn an_emoji_or_an_accent_is_never_split() {
        // A family (7 characters) and an « e » with its accent apart, without any space.
        for g in ["👨‍👩‍👧‍👦", "e\u{301}"] {
            let text = g.repeat(200);
            let kept = beginning(&text, 100);
            assert!(!kept.is_empty() && kept.len().is_multiple_of(g.len()), "{g}");
            assert!(kept.chars().count() <= 100);
        }
    }

    #[test]
    fn what_was_spared_is_read_back_in_tokens() {
        let copy = std::env::temp_dir().join(format!("orchestra-cuts-{}", std::process::id()));
        for (agent, tokens) in [(Agent::ClaudeCode, 1000), (Agent::Codex, 657)] {
            assert!(savings(agent, &copy).is_empty());
            record(agent, &copy, 5, 2500);
            record(agent, &copy, 9, 0);
            let read = savings(agent, &copy);
            assert_eq!(read[0], Saving { at_ms: 5, saved: tokens });
            assert_eq!(read[1], Saving { at_ms: 9, saved: 0 });
            let _ = std::fs::remove_dir_all(agent.config_dir(&copy));
        }
    }
}
