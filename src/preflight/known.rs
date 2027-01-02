//! What the person already knows of the scan's points, by project: those a message told, and
//! those they said are normal. A session's start only writes a message for a point that is
//! new, or once a month for those still there.
//!
//! Kept in `<data>/security-known.json`, on this computer only: never in the workspace, whose
//! projects are shared. A point is known by its file, its problem and the SHA-256 of what is
//! at fault (`Issue::print`), never by the line itself.

use super::points::Points;
use super::{Issue, Problem, shown};
use crate::model::{InboxMsg, Workspace, new_id, now_ms};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The kind of the inbox messages about the scan.
pub const KIND: &str = "securite";
/// The title of these messages when they were of the kind « info ».
const FORMER_TITLE: &str = "Sécurité : à vérifier avant la session";
/// A point neither fixed nor accepted is told again after this long.
const REMIND_MS: u64 = 30 * 24 * 3600 * 1000;

/// A point the person was told about, or accepted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub problem: Problem,
    /// Its file, as it is shown: hidden when its name is itself a key.
    pub file: String,
    /// `Issue::print`.
    pub print: String,
    /// Where it was at the last scan.
    #[serde(default)]
    pub line: Option<usize>,
}

impl Known {
    pub(super) fn of(i: &Issue) -> Self {
        Known {
            problem: i.problem,
            file: shown(&i.file),
            print: i.print.clone(),
            line: i.line,
        }
    }

    /// The same point, even if other lines moved it.
    pub(super) fn is(&self, other: &Known) -> bool {
        self.problem == other.problem && self.file == other.file && self.print == other.print
    }
}

/// Takes `k` out of `list`, once: the same line written twice in a file is two points.
pub(super) fn take(list: &mut Vec<Known>, k: &Known) -> bool {
    let at = list.iter().position(|x| x.is(k));
    at.map(|i| list.remove(i)).is_some()
}

/// What is kept of a project, by its page id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// The points told that were still there at the last scan.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub told: Vec<Known>,
    /// The points the person said are normal.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub accepted: Vec<Known>,
    /// When the last message was written; 0: never.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    told_at: u64,
}

/// What a message has to say.
#[derive(Debug, Default, PartialEq)]
pub struct News {
    pub new: Vec<Issue>,
    /// Those already told, neither fixed nor accepted.
    pub pending: Vec<Issue>,
}

impl Project {
    /// Compares a scan with what is known, and keeps what it found: a fixed point leaves
    /// `told`. `None`: nothing to say now.
    fn look(&mut self, issues: Vec<Issue>, now: u64) -> Option<News> {
        let mut told = std::mem::take(&mut self.told);
        let mut accepted = std::mem::take(&mut self.accepted);
        let mut news = News::default();
        for i in issues {
            let k = Known::of(&i);
            if take(&mut accepted, &k) {
                self.accepted.push(k);
                continue;
            }
            if take(&mut told, &k) {
                news.pending.push(i);
            } else {
                news.new.push(i);
            }
            self.told.push(k);
        }
        // An accepted point that isn't there stays accepted: the sessions of a project don't
        // all work on the same branch.
        self.accepted.append(&mut accepted);
        // Later than now: the clock was wrong.
        let lately = now.checked_sub(self.told_at).is_some_and(|ago| ago < REMIND_MS);
        if news.new.is_empty() && (news.pending.is_empty() || lately) {
            return None;
        }
        self.told_at = now;
        Some(news)
    }
}

/// What is kept of every project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Projects {
    #[serde(default, deserialize_with = "crate::lenient::map")]
    projects: BTreeMap<String, Project>,
}

fn file() -> PathBuf {
    crate::store::data_dir().join("security-known.json")
}

fn load_from(file: &Path) -> Projects {
    let read = std::fs::read(file).ok();
    read.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Changes what is kept of the project `id`: what `change` gives, and whether it was saved.
fn change<R>(file: &Path, id: &str, change: impl FnOnce(&mut Project) -> R) -> (R, Result<(), String>) {
    let _lock = crate::store::lock_file(file);
    let mut all = load_from(file);
    let before = all.projects.get(id).cloned().unwrap_or_default();
    let mut project = before.clone();
    let out = change(&mut project);
    if project == before {
        return (out, Ok(()));
    }
    all.projects.insert(id.to_string(), project);
    let saved = serde_json::to_string_pretty(&all)
        .map_err(|e| e.to_string())
        .and_then(|json| crate::store::write_atomic(file, json.as_bytes()).map_err(|e| e.to_string()));
    (out, saved)
}

/// What is known of the project `id`.
pub fn of(id: &str) -> Project {
    load_from(&file()).projects.remove(id).unwrap_or_default()
}

/// Keeps what the scan of the project `id` just found. What is to be told, if anything, even
/// when that can't be saved.
pub fn look(id: &str, issues: Vec<Issue>) -> (Option<News>, Result<(), String>) {
    change(&file(), id, |p| p.look(issues, now_ms()))
}

/// « C'est normal »: the point is no longer told, until its line changes.
pub fn accept(id: &str, k: &Known) -> Result<(), String> {
    change(&file(), id, |p| accept_in(p, k)).1
}

fn accept_in(p: &mut Project, k: &Known) {
    // Not told any more when a session went by on a branch without it: a message still
    // shows it.
    take(&mut p.told, k);
    p.accepted.push(k.clone());
}

/// « Annuler » after « C'est normal »: the point waits again, as if it had not been accepted.
pub fn undo_accept(id: &str, k: &Known) -> Result<(), String> {
    change(&file(), id, |p| undo_in(p, k)).1
}

fn undo_in(p: &mut Project, k: &Known) {
    if take(&mut p.accepted, k) {
        p.told.push(k.clone());
    }
}

/// An accepted point is taken back: the next session tells it as a new one.
pub fn take_back(id: &str, k: &Known) -> Result<(), String> {
    change(&file(), id, |p| take(&mut p.accepted, k)).1
}

/// Whether the message `m` tells security points, those from before they had a kind included.
pub fn tells(m: &InboxMsg) -> bool {
    m.kind == KIND || (m.kind == "info" && m.title == FORMER_TITLE)
}

/// Writes the message of `news` about the project `id`, in the place of those not dealt with, whose
/// points still there are all in it. `root`: where the project's files are
/// (`points::root_of`). The ids of the messages removed.
pub fn send(ws: &mut Workspace, id: &str, news: &News, root: Option<&Path>) -> Vec<String> {
    let Some((title, text)) = super::message(&news.new, &news.pending) else {
        return Vec::new();
    };
    // One read but not dealt with still waits: this one says it again.
    let former = |m: &InboxMsg| m.project == id && (!m.read || m.settled_at == 0) && tells(m);
    let gone = ws.inbox.iter().filter(|m| former(m)).map(|m| m.id.clone()).collect();
    ws.inbox.retain(|m| !former(m));
    ws.push_inbox(InboxMsg {
        id: new_id(),
        at: now_ms(),
        kind: KIND.into(),
        project: id.into(),
        title,
        text,
        security: Some(Points::of(news, root)),
        ..Default::default()
    });
    gone
}

#[cfg(test)]
mod tests {
    use super::super::check_secrets_in;
    use super::*;

    const DAY: u64 = 24 * 3600 * 1000;
    const NOW: u64 = 1000 * DAY;

    /// A made-up key ending with `end`.
    fn key(end: &str) -> String {
        format!("{}{end}", concat!("ghp_", "abcdefghijklmnopqrstuvwxyz01234567"))
    }

    fn scan(text: &str) -> Vec<Issue> {
        let mut out = Vec::new();
        check_secrets_in("k.txt", text, &mut out);
        out
    }

    fn counts(n: Option<News>) -> Option<(usize, usize)> {
        n.map(|n| (n.new.len(), n.pending.len()))
    }

    #[test]
    fn a_second_session_says_nothing() {
        let mut p = Project::default();
        let text = key("89");
        assert_eq!(counts(p.look(scan(&text), NOW)), Some((1, 0)));
        assert_eq!(p.look(scan(&text), NOW + DAY), None);
        // Moved by other lines, or indented: the same point, at its new line.
        assert_eq!(p.look(scan(&format!("un\n\n  {text}\n")), NOW + DAY), None);
        assert_eq!(p.told[0].line, Some(3));
        assert_eq!(Project::default().look(vec![], NOW), None);
    }

    #[test]
    fn a_changed_line_is_new_again_even_accepted() {
        let mut p = Project::default();
        p.look(scan(&key("89")), NOW);
        assert_eq!(counts(p.look(scan(&key("88")), NOW + 1)), Some((1, 0)));
        assert_eq!(p.told.len(), 1, "the former line is gone");
        let k = p.told[0].clone();
        accept_in(&mut p, &k);
        assert_eq!(counts(p.look(scan(&key("87")), NOW + 2)), Some((1, 0)));
    }

    #[test]
    fn an_accepted_point_stays_silent_until_taken_back() {
        let mut p = Project::default();
        let text = key("89");
        p.look(scan(&text), NOW);
        let k = p.told[0].clone();
        accept_in(&mut p, &k);
        assert!(p.told.is_empty());
        assert_eq!(p.look(scan(&text), NOW + 400 * DAY), None);
        // « Annuler »: it waits as before, without a new message.
        undo_in(&mut p, &k);
        assert!(p.accepted.is_empty() && p.told == [k.clone()]);
        assert_eq!(p.look(scan(&text), NOW + DAY), None);
        accept_in(&mut p, &k);
        // On another branch without it, then back.
        assert_eq!(p.look(vec![], NOW + 401 * DAY), None);
        assert_eq!(p.look(scan(&text), NOW + 402 * DAY), None);
        // The same line a second time in the file is one more point.
        let twice = format!("{text}\n{text}\n");
        assert_eq!(counts(p.look(scan(&twice), NOW + 403 * DAY)), Some((1, 0)));
        p.accepted.clear();
        assert_eq!(counts(p.look(scan(&twice), NOW + 404 * DAY)), Some((1, 1)));
    }

    #[test]
    fn a_point_left_there_is_told_again_after_a_month() {
        let mut p = Project::default();
        let text = key("89");
        p.look(scan(&text), NOW);
        assert_eq!(p.look(scan(&text), NOW + 29 * DAY), None);
        assert_eq!(counts(p.look(scan(&text), NOW + 30 * DAY)), Some((0, 1)));
        assert_eq!(p.look(scan(&text), NOW + 31 * DAY), None);
        // Fixed, it leaves the list; back, it is new.
        assert_eq!(p.look(vec![], NOW + 90 * DAY), None);
        assert!(p.told.is_empty());
        assert_eq!(counts(p.look(scan(&text), NOW + 91 * DAY)), Some((1, 0)));
        // The clock went back.
        assert_eq!(counts(p.look(scan(&text), NOW)), Some((0, 1)));
    }

    #[test]
    fn a_message_takes_the_place_of_the_unread_one() {
        let mut ws = Workspace::default();
        ws.notify("info", "p", FORMER_TITLE, "", None);
        ws.notify("info", "p", "Autre chose", "", None);
        ws.notify(KIND, "q", "Autre projet", "", None);
        ws.notify(KIND, "p", "Déjà réglé", "", None);
        ws.inbox[3].settle(1);
        let former = ws.inbox[0].id.clone();
        let news = News { new: scan(&key("89")), pending: vec![] };
        assert_eq!(send(&mut ws, "p", &news, None), [former]);
        let first = ws.inbox.last().unwrap().id.clone();
        let news = News { new: scan(&key("88")), pending: scan(&key("89")) };
        assert_eq!(send(&mut ws, "p", &news, None), [first]);
        let titles: Vec<&str> = ws.inbox.iter().map(|m| m.title.as_str()).collect();
        let last = "Sécurité : 1 nouveau point à vérifier, la session n'est pas bloquée";
        assert_eq!(titles, ["Autre chose", "Autre projet", "Déjà réglé", last]);
        assert!(ws.inbox[3].text.contains("Déjà signalé"), "{}", ws.inbox[3].text);
        let points = ws.inbox[3].security.as_ref().unwrap();
        assert_eq!(points.list.iter().map(|p| p.old).collect::<Vec<_>>(), [false, true]);
        assert!(send(&mut ws, "p", &News::default(), None).is_empty());
        assert_eq!(ws.inbox.len(), 4);
    }

    /// Kept in its own file: without the line, and read whatever it holds.
    #[test]
    fn the_file_holds_no_line_and_is_read_leniently() {
        let dir = std::env::temp_dir().join(format!("orchestra-known-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("security-known.json");
        let text = key("89");
        change(&file, "p", |p| p.look(scan(&text), NOW)).1.unwrap();
        let k = load_from(&file).projects["p"].told[0].clone();
        change(&file, "p", |p| accept_in(p, &k)).1.unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(!written.contains("ghp_") && written.contains("k.txt"), "{written}");
        assert_eq!(load_from(&file).projects["p"].accepted, [k]);

        // An older file without the newer fields, and one with what isn't known here.
        std::fs::write(&file, r#"{"projects": {"p": {"told": [
            {"problem": "KeyInFile", "file": "a", "print": "x"},
            {"problem": "FromTheFuture", "file": "b", "print": "y"}], "later": 1}, "q": 3}}"#)
        .unwrap();
        let all = load_from(&file);
        assert_eq!(all.projects.len(), 1);
        assert_eq!(all.projects["p"].told.len(), 1);
        assert!(all.projects["p"].accepted.is_empty());
        for broken in ["", "{}", "[1]", "{\"projects\": null}"] {
            std::fs::write(&file, broken).unwrap();
            assert_eq!(load_from(&file), Projects::default(), "{broken}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_from(&file), Projects::default());
    }
}
