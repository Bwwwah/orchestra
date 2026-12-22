//! The debates of a team space, shared between its members (`LiveMsg::Debates`): the window
//! sends all of them at each connection, then those that changed (`Sent`); the space's server
//! joins them into the ones it keeps and passes on what changed (`take`).
//!
//! Joining is the same on both sides (`Debate::join`), so everybody ends up with the same
//! debates. What is received is brought to a reasonable size first, whoever sent it (`tidy`).

use super::{Argument, Debate, ROLE_MAX, ROUNDS_MAX, SUBJECT_MAX, kept, sort};
use crate::model::Workspace;
use std::collections::{HashMap, HashSet};

/// Longest id received (a debate's, a project's, an AI's…), in bytes.
const ID_MAX: usize = 200;
/// Most points kept in each list of a synthesis received.
const POINTS_MAX: usize = 50;
/// Debates go together in one message up to this size (bytes): the server refuses a message
/// too big (`team::MAX_MESSAGE`).
const BATCH: usize = 4 * 1024 * 1024;

/// A text on one line, its secrets masked, of `max` characters at most.
fn line(text: &str, max: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let cut: String = kept(&words.join(" ")).chars().take(max).collect();
    cut.trim_end().to_string()
}

fn short_id(id: &mut String) {
    if id.len() > ID_MAX {
        id.clear();
    }
}

/// A debate as it is sent and received: every text cut to the size it has when written here,
/// one argument per role and round. None: it has no usable id.
fn tidy(mut d: Debate) -> Option<Debate> {
    short_id(&mut d.id);
    if d.id.is_empty() {
        return None;
    }
    d.subject = line(&d.subject, SUBJECT_MAX);
    d.details = kept(&d.details);
    short_id(&mut d.project);
    short_id(&mut d.question);
    d.idea = d
        .idea
        .filter(|i| i.page.len() <= ID_MAX && i.row.len() <= ID_MAX);
    for role in [&mut d.first, &mut d.second] {
        role.name = line(&role.name, ROLE_MAX);
        short_id(&mut role.ai);
    }
    d.rounds = d.rounds.clamp(1, ROUNDS_MAX);
    d.arguments.retain(|a| (1..=ROUNDS_MAX).contains(&a.round));
    for a in &mut d.arguments {
        a.text = kept(&a.text);
        short_id(&mut a.ai);
    }
    // The first one said stays, as when two copies are joined.
    let order = |a: &Argument, b: &Argument| {
        (a.round, a.side, a.at, &a.text, &a.ai).cmp(&(b.round, b.side, b.at, &b.text, &b.ai))
    };
    d.arguments.sort_by(order);
    d.arguments.dedup_by_key(|a| (a.round, a.side));
    if let Some(s) = &mut d.synthesis {
        for list in [&mut s.agreements, &mut s.disagreements, &mut s.risks] {
            list.truncate(POINTS_MAX);
            list.iter_mut().for_each(|p| *p = kept(p));
        }
        s.recommendation = kept(&s.recommendation);
        short_id(&mut s.ai);
    }
    Some(d)
}

/// `list` in as many messages as needed.
pub fn batches(list: Vec<Debate>) -> Vec<Vec<Debate>> {
    let mut out: Vec<Vec<Debate>> = vec![];
    let mut size = 0;
    for d in list {
        let n = serde_json::to_string(&d).map_or(0, |s| s.len());
        match out.last_mut() {
            Some(last) if size + n <= BATCH => {
                last.push(d);
                size += n;
            }
            _ => {
                out.push(vec![d]);
                size = n;
            }
        }
    }
    out
}

/// What joining the debates received gave.
#[derive(Debug, Default)]
pub struct Taken {
    /// Ours that changed: to keep and to pass on.
    pub news: Vec<Debate>,
    /// Ours that still differ from what was received: their sender lacks something.
    pub back: Vec<Debate>,
}

/// Debates received joined into ours.
pub fn take(ours: &mut Vec<Debate>, theirs: Vec<Debate>) -> Taken {
    let mut out = Taken::default();
    for d in theirs.into_iter().filter_map(tidy) {
        let (i, changed) = match ours.iter().position(|x| x.id == d.id) {
            Some(i) => (i, ours[i].join(&d)),
            None => {
                ours.push(d.clone());
                (ours.len() - 1, true)
            }
        };
        if changed {
            out.news.push(ours[i].clone());
        }
        if ours[i] != d {
            out.back.push(ours[i].clone());
        }
    }
    if !out.news.is_empty() {
        sort(ours);
    }
    out
}

/// The window's side: each debate as the server last had it from here (by its id). Empty at
/// each connection.
#[derive(Default)]
pub struct Sent(HashMap<String, Debate>);

impl Sent {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The debates the server doesn't have as they are here, in messages; taken as sent. A
    /// debate is never sent twice as it is, whatever comes back.
    pub fn news(&mut self, ours: &[Debate]) -> Vec<Vec<Debate>> {
        let new: Vec<&Debate> = ours
            .iter()
            .filter(|d| self.0.get(&d.id) != Some(d))
            .collect();
        for d in &new {
            self.0.insert(d.id.clone(), (*d).clone());
        }
        batches(new.into_iter().cloned().filter_map(tidy).collect())
    }

    /// Debates received from the server joined into the space's. True when one changed (the
    /// workspace is then to be saved). Those now the same on both sides aren't sent back.
    pub fn receive(&mut self, ws: &mut Workspace, theirs: Vec<Debate>) -> bool {
        let mut same: HashSet<String> = theirs.iter().map(|d| d.id.clone()).collect();
        let taken = take(&mut ws.debates, theirs);
        for d in &taken.back {
            same.remove(&d.id);
        }
        for d in ws.debates.iter().filter(|d| same.contains(&d.id)) {
            self.0.insert(d.id.clone(), d.clone());
        }
        !taken.news.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Side, Status, Synthesis, TEXT_MAX};
    use super::*;

    fn space(list: &[&Debate]) -> Workspace {
        Workspace {
            debates: list.iter().map(|d| (*d).clone()).collect(),
            ..Default::default()
        }
    }

    /// What a window sends, taken in by the server; what each then gets back.
    fn tell(sent: &mut Sent, ws: &Workspace, server: &mut Vec<Debate>) -> Taken {
        let mut out = Taken::default();
        for list in sent.news(&ws.debates) {
            let t = take(server, list);
            out.news.extend(t.news);
            out.back.extend(t.back);
        }
        out
    }

    #[test]
    fn a_debate_of_one_member_reaches_the_other_and_is_not_sent_back() {
        let d = Debate::new("Un thème clair ?", "site");
        let (ana, mut bob, mut server) = (space(&[&d]), space(&[]), vec![]);
        let (mut from_ana, mut from_bob) = (Sent::default(), Sent::default());
        let t = tell(&mut from_ana, &ana, &mut server);
        assert_eq!((&t.news, t.back.len()), (&vec![d.clone()], 0));
        assert!(from_bob.receive(&mut bob, t.news));
        assert_eq!(bob.debates, [d]);
        // Nobody has anything left to say.
        assert!(from_ana.news(&ana.debates).is_empty());
        assert!(from_bob.news(&bob.debates).is_empty());
        // Only what changes goes.
        bob.debates.push(Debate::new("Autre", ""));
        bob.debates[0]
            .argue(Side::First, "Oui", "claude-code")
            .unwrap();
        let out = from_bob.news(&bob.debates[..1]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0], bob.debates[..1]);
        // Again at the next connection.
        from_bob.clear();
        assert_eq!(from_bob.news(&bob.debates)[0].len(), 2);
    }

    #[test]
    fn two_copies_changed_apart_end_the_same_everywhere() {
        let mut base = Debate::new("Un thème clair ?", "site");
        base.updated = 10;
        let (mut a, mut b) = (base.clone(), base.clone());
        a.argue(Side::First, "Oui", "claude-code").unwrap();
        (a.updated, a.arguments[0].at) = (20, 20);
        b.second.name = "Sécurité".into();
        b.updated = 30;
        let (mut ana, mut bob) = (space(&[&a]), space(&[&b]));
        let (mut from_ana, mut from_bob) = (Sent::default(), Sent::default());
        let mut server = vec![base];
        // Both leave before either hears of the other.
        let first = tell(&mut from_ana, &ana, &mut server);
        let second = tell(&mut from_bob, &bob, &mut server);
        assert!(first.back.is_empty(), "the server has what Ana has");
        assert_eq!(second.back.len(), 1, "Bob lacks what Ana said");
        from_bob.receive(&mut bob, first.news);
        from_bob.receive(&mut bob, second.back);
        from_ana.receive(&mut ana, second.news);
        assert_eq!(ana.debates, server);
        assert_eq!(bob.debates, server);
        assert_eq!(server[0].arguments.len(), 1);
        assert_eq!(server[0].second.name, "Sécurité");
        // It stops there: what Bob may still send brings nothing.
        assert!(tell(&mut from_ana, &ana, &mut server).news.is_empty());
        assert!(tell(&mut from_bob, &bob, &mut server).news.is_empty());
        assert!(from_bob.news(&bob.debates).is_empty());
    }

    #[test]
    fn what_is_received_is_brought_to_a_reasonable_size() {
        // Made up, put together here so that no scan of the code takes it for a real one.
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let long = "mot ".repeat(5000);
        let arg = |round, at, text: &str| Argument {
            round,
            side: Side::First,
            text: text.into(),
            ai: "x".repeat(ID_MAX + 1),
            at,
        };
        let d = Debate {
            id: "d".into(),
            subject: format!("{key}\n{long}"),
            details: long.clone(),
            project: "p".repeat(ID_MAX + 1),
            rounds: u32::MAX,
            arguments: vec![
                arg(1, 5, "Dit après"),
                arg(1, 4, &long),
                arg(0, 1, "x"),
                arg(ROUNDS_MAX + 1, 1, "x"),
            ],
            synthesis: Some(Synthesis {
                risks: vec![long.clone(); POINTS_MAX + 1],
                recommendation: long.clone(),
                ..Default::default()
            }),
            status: Status::ToDecide,
            ..Default::default()
        };
        let nameless = Debate::default();
        let mut ours = vec![];
        assert_eq!(take(&mut ours, vec![d, nameless]).news.len(), 1);
        let got = &ours[0];
        assert!(got.subject.chars().count() <= SUBJECT_MAX && !got.subject.contains(&key));
        assert_eq!(got.details.chars().count(), TEXT_MAX + 1);
        assert_eq!((got.project.as_str(), got.rounds), ("", ROUNDS_MAX));
        assert_eq!(got.arguments.len(), 1);
        assert_eq!((got.arguments[0].at, got.arguments[0].ai.as_str()), (4, ""));
        assert_eq!(got.arguments[0].text.chars().count(), TEXT_MAX + 1);
        let s = got.synthesis.as_ref().unwrap();
        assert_eq!(s.risks.len(), POINTS_MAX);
        assert_eq!(s.recommendation.chars().count(), TEXT_MAX + 1);
        // Already so: left as it is.
        assert!(tidy(got.clone()).as_ref() == Some(got), "changed again");
    }

    #[test]
    fn many_debates_leave_in_several_messages() {
        let big = |i: usize| Debate {
            id: i.to_string(),
            details: "x".repeat(BATCH / 3),
            ..Default::default()
        };
        let list: Vec<Debate> = (0..5).map(big).collect();
        let out = batches(list.clone());
        assert_eq!(out.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!(out.concat(), list);
        assert!(batches(vec![]).is_empty());
    }
}
