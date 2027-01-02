//! « Activité », the inbox's list of what waits for nothing (`attention` says what waits): one
//! line per session, and what is deleted of it with time. What waits for the person, and a
//! question with its answer, are never deleted here.

use crate::attention::{Live, Rule};
use crate::model::{InboxMsg, RunRecord, Workspace};
use std::collections::{HashMap, HashSet};

/// How long the activity is kept.
pub const KEEP_MS: u64 = 30 * 86_400_000;

/// Past this many messages, the oldest activity goes at once. More stay when what is left
/// waits for the person or answers an AI.
pub const INBOX_MAX: usize = 500;

/// When something last happened to `m`: a message settled lately is recent activity.
fn last_at(m: &InboxMsg) -> u64 {
    m.at.max(m.settled_at).max(m.answered_at)
}

impl Workspace {
    /// Deletes the activity of more than `KEEP_MS`, and the oldest past `INBOX_MAX`. `now`: the
    /// computer's own time (`wall_ms`), since a date seen from another computer could be far
    /// ahead. Returns how many messages went.
    pub fn trim_inbox(&mut self, live: &Live, now: u64) -> usize {
        let before = self.inbox.len();
        let since = now.saturating_sub(KEEP_MS);
        // A session goes as a whole: its line stays while one of its messages is recent.
        let mut sessions: HashMap<&str, u64> = HashMap::new();
        for m in self.inbox.iter().filter(|m| !m.session.is_empty()) {
            let at = sessions.entry(m.session.as_str()).or_default();
            *at = last_at(m).max(*at);
        }
        let recent = |m: &InboxMsg| sessions.get(m.session.as_str()).map_or(last_at(m), |at| *at);
        let old = self.may_go(live).into_iter().filter(|m| recent(m) < since);
        let old = old.map(|m| m.id.clone()).collect();
        self.forget_messages(old);
        self.limit_with(live);
        before - self.inbox.len()
    }

    /// The oldest activity past `INBOX_MAX` messages goes, never the message just written.
    pub(crate) fn limit_inbox(&mut self) {
        if self.inbox.len() > INBOX_MAX {
            self.limit_with(&Live { me: crate::identity::my_id(), ..Default::default() });
        }
    }

    fn limit_with(&mut self, live: &Live) {
        let excess = self.inbox.len().saturating_sub(INBOX_MAX);
        if excess == 0 {
            return;
        }
        let newest = self.inbox.last().map(|m| m.id.clone()).unwrap_or_default();
        let mut left = self.may_go(live);
        left.retain(|m| m.id != newest);
        left.sort_by_key(|m| last_at(m));
        let gone = left.iter().take(excess).map(|m| m.id.clone()).collect();
        self.forget_messages(gone);
    }

    /// The messages that can be deleted without the person: neither a question, answered or
    /// not, nor what waits for them, nor those of a session at work or to start again.
    fn may_go(&self, live: &Live) -> Vec<&InboxMsg> {
        // One about to be merged by itself still has its work in its copy.
        let rule_live = Live { busy: vec![], ..live.clone() };
        let rule = Rule::new(self, &rule_live);
        let at_work = |r: &&RunRecord| r.outcome.is_empty() || r.resume_at > 0;
        let working: Vec<&RunRecord> = self.runs.iter().filter(at_work).collect();
        let of = |m: &InboxMsg, r: &RunRecord| {
            m.session == r.session() || (m.page.is_some() && m.page == r.report)
        };
        let all = self.inbox.iter().filter(|m| m.kind != "question");
        all.filter(|m| rule.why(m).is_none() && !working.iter().any(|r| of(m, r))).collect()
    }

    fn forget_messages(&mut self, ids: HashSet<String>) {
        if ids.is_empty() {
            return;
        }
        self.inbox.retain(|m| !ids.contains(&m.id));
        self.inbox_gone.extend(ids);
    }
}

/// The lines of « Activité »: the messages of a session together, where its latest is, any other
/// alone. `listed`: the messages of the list (indices in `inbox`), newest first; each line is in
/// that order too.
pub fn lines(inbox: &[InboxMsg], listed: &[usize]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    let mut of: HashMap<&str, usize> = HashMap::new();
    for &i in listed {
        let session = inbox[i].session.as_str();
        match of.get(session) {
            Some(&k) => out[k].push(i),
            None => {
                if !session.is_empty() {
                    of.insert(session, out.len());
                }
                out.push(vec![i]);
            }
        }
    }
    out
}

/// A session as its line and its card show it: its run, and those it started again in.
pub struct Story<'a> {
    /// Oldest first, never empty.
    pub runs: Vec<&'a RunRecord>,
}

impl<'a> Story<'a> {
    /// None: its runs were forgotten (`auto::trim_runs`).
    pub fn of(ws: &'a Workspace, session: &str) -> Option<Story<'a>> {
        let runs: Vec<_> = ws.runs.iter().filter(|r| r.session() == session).collect();
        (!session.is_empty() && !runs.is_empty()).then_some(Story { runs })
    }

    pub fn last(&self) -> &'a RunRecord {
        self.runs[self.runs.len() - 1]
    }

    /// The steps it finished, each once.
    pub fn steps_done(&self) -> Vec<&'a str> {
        let mut out: Vec<&str> = vec![];
        for s in self.runs.iter().flat_map(|r| &r.steps_done) {
            if !out.contains(&s.as_str()) {
                out.push(s);
            }
        }
        out
    }

    /// What it worked on: the step it was sent on, else those it finished.
    pub fn title(&self, ws: &Workspace) -> String {
        let run = self.last();
        let pr = ws.page(&run.project).and_then(|p| p.project.as_ref());
        let sent_on = pr.and_then(|pr| pr.steps.iter().find(|s| s.id == run.step));
        if let Some(s) = sent_on {
            return s.title.clone();
        }
        let done = self.steps_done();
        match done.as_slice() {
            [] => crate::trf!("Session sur {}", "Session on {}", run.title),
            [one] => one.to_string(),
            [first, others @ ..] => {
                let (n, s) = (others.len(), crate::i18n::plural(others.len()));
                crate::trf!("{first}, et {n} autre{s}", "{first}, and {n} other{s}")
            }
        }
    }

    /// How long it worked, in ms, the wait between two runs left out.
    pub fn worked(&self) -> u64 {
        self.runs.iter().map(|r| r.ended.saturating_sub(r.started)).sum()
    }

    pub fn turns(&self) -> u32 {
        self.runs.iter().map(|r| r.turns).sum()
    }

    /// Its latest report.
    pub fn report(&self) -> Option<&'a str> {
        let mut reports = self.runs.iter().rev().filter_map(|r| r.report.as_deref());
        reports.find(|p| !p.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Page;
    use crate::project::{Project, ProjectMember};

    const DAY: u64 = 86_400_000;
    const NOW: u64 = 1000 * DAY;

    fn msg(id: &str, kind: &str, at: u64) -> InboxMsg {
        InboxMsg { id: id.into(), at, kind: kind.into(), title: id.into(), ..Default::default() }
    }

    fn of_session(id: &str, session: &str, at: u64) -> InboxMsg {
        InboxMsg { session: session.into(), ..msg(id, "info", at) }
    }

    fn answered(id: &str, at: u64) -> InboxMsg {
        let mut m = msg(id, "question", at);
        (m.project, m.answer, m.answered_at, m.seen_at) = ("p".into(), "Oui".into(), at, at);
        m
    }

    fn ids(ws: &Workspace) -> Vec<&str> {
        ws.inbox.iter().map(|m| m.id.as_str()).collect()
    }

    fn trim(ws: &mut Workspace) -> usize {
        ws.trim_inbox(&Live::default(), NOW)
    }

    #[test]
    fn a_full_inbox_loses_its_oldest_activity_never_what_waits_nor_an_answer() {
        let mut ws = Workspace::default();
        ws.inbox = vec![msg("question", "question", 1), msg("erreur", "erreur", 2), answered("réponse", 3)];
        ws.inbox.extend((0..INBOX_MAX).map(|i| msg(&format!("i{i}"), "info", 10 + i as u64)));
        ws.push_inbox(msg("dernier", "info", 9000));
        assert_eq!(ws.inbox.len(), INBOX_MAX);
        assert_eq!(ids(&ws)[..4], ["question", "erreur", "réponse", "i4"]);
        assert_eq!(ids(&ws).last(), Some(&"dernier"));
    }

    #[test]
    fn an_inbox_full_of_what_waits_grows_rather_than_lose_any() {
        let mut ws = Workspace::default();
        ws.inbox = (0..INBOX_MAX).map(|i| msg(&format!("e{i}"), "erreur", i as u64)).collect();
        ws.push_inbox(msg("q", "question", 9000));
        ws.push_inbox(msg("info", "info", 9001));
        assert_eq!(ws.inbox.len(), INBOX_MAX + 2);
        // The activity goes first, once something else comes.
        ws.push_inbox(msg("info 2", "info", 9002));
        assert_eq!(ws.inbox.len(), INBOX_MAX + 2);
        assert_eq!(ids(&ws)[INBOX_MAX..], ["q", "info 2"]);
    }

    /// The file still holds what was deleted here, until it is written.
    #[test]
    fn what_was_deleted_does_not_come_back_from_the_disk() {
        let mut ws = Workspace::default();
        ws.inbox = vec![msg("vieux", "info", NOW - 31 * DAY), msg("neuf", "info", NOW)];
        let disk = ws.inbox.clone();
        assert_eq!(trim(&mut ws), 1);
        ws.merge_inbox(&disk, &HashSet::new());
        assert_eq!(ids(&ws), ["neuf"]);
    }

    #[test]
    fn the_activity_is_kept_thirty_days() {
        let old = NOW - 31 * DAY;
        let mut ws = Workspace::default();
        let mut settled = msg("réglée hier", "erreur", old);
        settled.settle(NOW - DAY);
        let mut long_ago = msg("réglée", "erreur", old);
        long_ago.settle(old + 1);
        ws.inbox = vec![
            msg("info", "info", old),
            msg("question", "question", old),
            msg("erreur", "erreur", old),
            answered("réponse", old),
            settled,
            long_ago,
            msg("récent", "info", NOW - 29 * DAY),
        ];
        assert_eq!(trim(&mut ws), 2);
        assert_eq!(ids(&ws), ["question", "erreur", "réponse", "réglée hier", "récent"]);
        assert_eq!(trim(&mut ws), 0);
    }

    #[test]
    fn a_session_goes_as_a_whole_and_never_while_it_works() {
        let old = NOW - 40 * DAY;
        let mut ws = Workspace::default();
        ws.inbox = vec![
            of_session("a1", "a", old),
            of_session("b1", "b", old),
            of_session("c1", "c", old),
            of_session("b2", "b", NOW - DAY),
        ];
        // « c » still works.
        ws.runs = vec![RunRecord { id: "c".into(), ..Default::default() }];
        assert_eq!(trim(&mut ws), 1);
        assert_eq!(ids(&ws), ["b1", "c1", "b2"]);
    }

    /// The end of a session tells of work left in its copy, even about to be merged or to start
    /// again by itself.
    #[test]
    fn a_session_with_work_left_keeps_its_end() {
        let mut end = msg("fin", "fin", NOW - 40 * DAY);
        end.page = Some("rapport".into());
        let run = RunRecord {
            id: "r".into(),
            outcome: "limite".into(),
            branch: "orchestra/auto".into(),
            report: end.page.clone(),
            ..Default::default()
        };
        let mut ws = Workspace { runs: vec![run], ..Default::default() };
        ws.inbox = vec![end];
        let busy = Live { busy: vec!["r".into()], ..Default::default() };
        assert_eq!(ws.trim_inbox(&busy, NOW), 0);
        ws.runs[0].resume_at = NOW + DAY;
        assert_eq!(trim(&mut ws), 0);
        ws.runs[0].resume_at = 0;
        ws.runs[0].closed = "fusionné".into();
        assert_eq!(trim(&mut ws), 1);
    }

    #[test]
    fn a_session_is_one_line_where_its_latest_message_is() {
        let inbox = vec![
            of_session("a1", "a", 1),
            msg("ancien", "info", 2),
            of_session("b1", "b", 3),
            of_session("a2", "a", 4),
            msg("ancien 2", "info", 5),
        ];
        let named = |lines: Vec<Vec<usize>>| -> Vec<Vec<&str>> {
            let ids = |l: Vec<usize>| l.into_iter().map(|i| inbox[i].id.as_str()).collect();
            lines.into_iter().map(ids).collect()
        };
        // Those without a session, from before, stay each on its own line.
        let all = named(lines(&inbox, &[4, 3, 2, 1, 0]));
        assert_eq!(all, [vec!["ancien 2"], vec!["a2", "a1"], vec!["b1"], vec!["ancien"]]);
        // One of the session waits for the person: it isn't in this list.
        assert_eq!(named(lines(&inbox, &[2, 0])), [["b1"], ["a1"]]);
    }

    #[test]
    fn a_session_started_again_is_told_as_one() {
        let run = |id: &str, goes_on: &str, at: u64, steps: &[&str]| RunRecord {
            id: id.into(),
            goes_on: goes_on.into(),
            title: "Site".into(),
            started: at,
            ended: at + 10,
            turns: 2,
            steps_done: steps.iter().map(|s| s.to_string()).collect(),
            report: Some(format!("rapport {id}")),
            ..Default::default()
        };
        let runs = vec![
            run("a", "", 100, &["Menu", "Liste"]),
            run("x", "", 200, &[]),
            run("b", "a", 900, &["Liste", "Recherche"]),
        ];
        let ws = Workspace { runs, ..Default::default() };
        let story = Story::of(&ws, "a").unwrap();
        assert_eq!((story.worked(), story.turns()), (20, 4));
        assert_eq!(story.steps_done(), ["Menu", "Liste", "Recherche"]);
        assert_eq!(story.title(&ws), "Menu, et 2 autres");
        assert_eq!(story.report(), Some("rapport b"));
        assert_eq!(Story::of(&ws, "x").unwrap().title(&ws), "Session sur Site");
        assert!(Story::of(&ws, "b").is_none() && Story::of(&ws, "").is_none());
    }

    /// A shared project: what waits for the manager stays on the manager's computer, and another
    /// member's news are deleted like the rest.
    #[test]
    fn in_a_shared_project_the_managers_merge_is_kept() {
        let old = NOW - 40 * DAY;
        let mut pr = Project::default();
        for (id, role) in [("chef", crate::team::Role::Admin), ("ana", crate::team::Role::Member)] {
            pr.members.push(ProjectMember { id: id.into(), name: id.into(), role, ai: String::new() });
        }
        pr.shared = true;
        let step = pr.add_step("Coder", "moi");
        pr.set_step_team(&step, Some(crate::teams::MERGE));
        let mut page = Page::new("Site", None);
        page.id = "p".into();
        page.project = Some(pr);
        let about = |m: InboxMsg| InboxMsg { project: "p".into(), ..m };
        let relay = format!("{}-{step}-{}-1", crate::teams::RELAY_KIND, crate::teams::MERGE);
        let given = about(msg("donnée", crate::assignments::KIND, old));
        let ws = Workspace {
            whole_shared: true,
            inbox: vec![about(msg(&relay, crate::teams::RELAY_KIND, old)), given],
            pages: vec![page],
            ..Default::default()
        };
        for (me, left) in [("chef", 1), ("ana", 0)] {
            let mut ws = ws.clone();
            ws.trim_inbox(&Live { me: me.into(), ..Default::default() }, NOW);
            assert_eq!(ws.inbox.len(), left, "{me}");
        }
    }
}
