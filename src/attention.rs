//! « À traiter »: which messages of the inbox wait for something the person does. The one rule
//! of the inbox's two lists, of its badges, of the dashboard's card and of the messaging bot.
//!
//! A message leaves « À traiter » when what it asks is done, wherever it is done: whether it was
//! read doesn't count. What the workspace knows (an answer, a mockup chosen, a copy merged, a
//! step done again) is read each time; the rest (an error, a skill, a security point) is kept
//! with the message (`InboxMsg::settled_at`). Everything else is « Activité ».

use crate::model::{InboxMsg, RunRecord, Workspace};
use crate::project::{Project, StepStatus};
use crate::start_asks::{Ask, MOCKUPS_KIND};
use crate::teams::{RELAY_KIND, SENT_BACK_KIND};
use std::collections::{HashMap, HashSet};

/// What a message waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Why {
    /// A question to answer.
    Question,
    /// A mockup to choose.
    Mockup,
    /// A session waits for the person's approval in its terminal.
    Approval,
    /// A security point to look at.
    Security,
    /// Something failed and isn't settled.
    Failure,
    /// A step was sent back: it is to do again before the merge.
    SentBack,
    /// Work to read and merge.
    Merge,
    /// A skill to allow.
    Skill,
    /// A debate to decide: its synthesis is there.
    Debate,
}

/// What the running app knows and the workspace doesn't.
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// The person's member id.
    pub me: String,
    /// The sessions at work, or about to be merged by themselves.
    pub busy: Vec<String>,
    /// The sessions stopped until the person approves something in their terminal: their
    /// project, and the title of the message that says so.
    pub approvals: Vec<(String, String)>,
}

/// The rule, ready for the messages of a workspace.
pub struct Rule<'a> {
    live: &'a Live,
    projects: HashMap<&'a str, &'a Project>,
    /// By its report: each session whose work waits in its copy.
    to_merge: HashMap<&'a str, &'a RunRecord>,
    /// By its report: each session whose copy was dealt with.
    closed: HashMap<&'a str, ()>,
    /// The debates to decide.
    debates: HashSet<&'a str>,
    /// The latest message on the same subject (`subject`): the former ones no longer wait.
    latest: HashMap<(&'a str, &'a str, &'a str), &'a str>,
}

/// What a message is about when a later one takes its place: its project, its kind, its step
/// or its title.
fn subject(m: &InboxMsg) -> Option<(&str, &str, &str)> {
    let about = match (&m.asks, m.kind.as_str()) {
        (Some(Ask::Mockups(k)), _) => k.step.as_str(),
        (_, RELAY_KIND) => crate::teams::merge_told(m)?,
        (_, "info") => m.title.as_str(),
        _ => return None,
    };
    Some((m.project.as_str(), m.kind.as_str(), about))
}

impl<'a> Rule<'a> {
    pub fn new(ws: &'a Workspace, live: &'a Live) -> Rule<'a> {
        let projects = ws.pages.iter().filter(|p| !p.trashed);
        let projects = projects.filter_map(|p| Some((p.id.as_str(), p.project.as_ref()?)));
        let report = |r: &'a RunRecord| r.report.as_deref().filter(|p| !p.is_empty());
        let over = |r: &&RunRecord| {
            !r.outcome.is_empty()
                && r.closed.is_empty()
                && !r.branch.is_empty()
                // It starts again by itself: nothing to merge yet.
                && r.resume_at == 0
                && !live.busy.contains(&r.id)
        };
        Rule {
            live,
            projects: projects.collect(),
            to_merge: ws.runs.iter().filter(over).filter_map(|r| Some((report(r)?, r))).collect(),
            closed: ws
                .runs
                .iter()
                .filter(|r| !r.closed.is_empty())
                .filter_map(|r| Some((report(r)?, ())))
                .collect(),
            debates: ws
                .debates
                .iter()
                .filter(|d| ws.awaits_decision(d))
                .map(|d| d.id.as_str())
                .collect(),
            latest: ws
                .inbox
                .iter()
                .filter_map(|m| Some((subject(m)?, m.id.as_str())))
                .collect(),
        }
    }

    /// What `m` waits for; None: « Activité ». A kind this version doesn't know is activity,
    /// unless its name says it is an error.
    pub fn why(&self, m: &InboxMsg) -> Option<Why> {
        let open = m.settled_at == 0;
        let last = || {
            subject(m).is_none_or(|s| self.latest.get(&s).is_none_or(|id| *id == m.id))
        };
        let project = || self.projects.get(m.project.as_str()).copied();
        match m.kind.as_str() {
            "question" => m.waits_for_person().then_some(Why::Question),
            MOCKUPS_KIND => {
                let Some(Ask::Mockups(k)) = &m.asks else { return None };
                let pr = project()?;
                let s = pr.steps.iter().find(|s| s.id == k.step)?;
                let mine = s.awaiting_choice() && pr.may_choose(s, &self.live.me);
                (mine && last()).then_some(Why::Mockup)
            }
            "fin" => (open && self.to_merge.contains_key(m.page.as_deref()?)).then_some(Why::Merge),
            SENT_BACK_KIND => {
                let (step, at) = crate::teams::sent_back_told(m)?;
                let pr = project()?;
                let s = pr.steps.iter().find(|s| s.id == step)?;
                let back = s.sent_back.as_ref().is_some_and(|b| b.at == at);
                let mine = pr.role_of(&self.live.me).may_merge() || s.assignee == self.live.me;
                (back && s.status != StepStatus::Done && mine).then_some(Why::SentBack)
            }
            RELAY_KIND => {
                let step = crate::teams::merge_told(m)?;
                let pr = project()?;
                let s = pr.steps.iter().find(|s| s.id == step)?;
                let mine = pr.role_of(&self.live.me).may_merge();
                let waits = s.awaiting_merge() && s.sent_back.is_none();
                (waits && mine && last()).then_some(Why::Merge)
            }
            crate::debate::DECIDE_KIND => {
                let debate = crate::debate::to_decide_told(m)?;
                self.debates.contains(debate).then_some(Why::Debate)
            }
            crate::skills::monthly::KIND => {
                let asks = matches!(m.asks, Some(Ask::Consent(_) | Ask::Skills(_)));
                (asks && open).then_some(Why::Skill)
            }
            _ if crate::preflight::known::tells(m) => open.then_some(Why::Security),
            "info" => {
                let waits = |(p, t): &(String, String)| *p == m.project && *t == m.title;
                (self.live.approvals.iter().any(waits) && last()).then_some(Why::Approval)
            }
            k if k.starts_with("erreur") => {
                // A merge that failed: settled once the copy is merged or discarded.
                let dealt = m.page.as_deref().is_some_and(|p| self.closed.contains_key(p));
                (open && !dealt).then_some(Why::Failure)
            }
            _ => None,
        }
    }

    /// The session whose work the message `m` says to merge.
    pub fn run(&self, m: &InboxMsg) -> Option<&'a RunRecord> {
        self.to_merge.get(m.page.as_deref()?).copied().filter(|_| m.kind == "fin")
    }

    /// The messages of `inbox` that wait, by their place in it, in its order.
    pub fn waiting(&self, inbox: &[InboxMsg]) -> Vec<(usize, Why)> {
        let all = inbox.iter().enumerate();
        all.filter_map(|(i, m)| Some((i, self.why(m)?))).collect()
    }
}

/// `InboxMsg::about`: the project's folder wasn't there; settled once it is found.
pub const ABOUT_FOLDER: &str = "dossier";
/// A file couldn't be written; settled once it is. Followed by which one, `:queue` for instance.
pub const ABOUT_SAVING: &str = "enregistrement";
/// The checks of some steps failed (`about_checks`); settled once they have all passed.
const ABOUT_CHECKS: &str = "verification:";

/// `InboxMsg::about` for the failed checks of `steps` (their ids).
pub fn about_checks(steps: &[String]) -> String {
    format!("{ABOUT_CHECKS}{}", steps.join(","))
}

impl InboxMsg {
    /// What the message asked is done, at `now`.
    pub fn settle(&mut self, now: u64) {
        self.settled_at = now.max(1);
        self.settled_alone = false;
        self.read = true;
    }

    /// To deal with again, whoever settled it.
    pub fn unsettle(&mut self) {
        self.settled_at = 0;
        self.settled_alone = false;
    }

    /// An error still to settle.
    fn fails(&self) -> bool {
        self.kind.starts_with("erreur") && self.settled_at == 0
    }

    /// Whether only the person can say it is settled: nothing else tells it.
    pub fn settled_by_hand(&self, why: Why) -> bool {
        why == Why::Failure || (why == Why::Security && self.security.is_none())
    }
}

impl Workspace {
    /// What `of` tells failed was just seen to succeed, at `now`: « Réglé tout seul ». Only on
    /// that proof, never after a delay. Returns how many errors were waiting for it.
    pub fn settle_failures(&mut self, now: u64, of: impl Fn(&InboxMsg) -> bool) -> usize {
        let mut n = 0;
        for m in self.inbox.iter_mut().filter(|m| m.fails() && of(m)) {
            m.settle(now);
            m.settled_alone = true;
            n += 1;
        }
        n
    }

    /// The checks of `steps`, of the project `id`, have passed: their errors are settled, those
    /// about other steps too once these pass in turn.
    pub fn checks_passed(&mut self, id: &str, steps: &[String], now: u64) -> usize {
        let mut settled = vec![];
        for m in self.inbox.iter_mut().filter(|m| m.fails() && m.project == id) {
            // Said of no step: nothing proves it settled.
            let list = m.about.strip_prefix(ABOUT_CHECKS).filter(|l| !l.is_empty());
            let Some(list) = list else { continue };
            let left = list.split(',').filter(|s| !steps.iter().any(|x| x == s));
            let left: Vec<String> = left.map(String::from).collect();
            if left.is_empty() {
                settled.push(m.id.clone());
            }
            m.about = about_checks(&left);
        }
        self.settle_failures(now, |m| settled.contains(&m.id))
    }

    /// The work of the run `run` got into the project: the errors of its merge are settled.
    pub fn merge_passed(&mut self, run: &str, now: u64) -> usize {
        let run = self.runs.iter().find(|r| r.id == run);
        let Some(report) = run.and_then(|r| r.report.clone()).filter(|p| !p.is_empty()) else {
            return 0;
        };
        self.settle_failures(now, |m| m.page.as_ref() == Some(&report))
    }

    /// The messages from before « À traiter »: those read then were dealt with, as the badge and
    /// the dashboard counted them. Once. True: the workspace is to save.
    pub fn sort_former_inbox(&mut self) -> bool {
        if self.inbox_sorted {
            return false;
        }
        self.inbox_sorted = true;
        for m in self.inbox.iter_mut().filter(|m| m.read && m.settled_at == 0) {
            let kept = matches!(m.asks, Some(Ask::Consent(_) | Ask::Skills(_)))
                || m.kind.starts_with("erreur")
                || crate::preflight::known::tells(m);
            if kept {
                m.settled_at = m.at.max(1);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, TRIAGE_RUNNING};
    use crate::project::SentBack;
    use crate::start_asks::{Mockups, Picker, Skills};

    fn msg(id: &str, kind: &str) -> InboxMsg {
        InboxMsg {
            id: id.into(),
            kind: kind.into(),
            project: "p".into(),
            at: 5,
            title: id.into(),
            ..Default::default()
        }
    }

    /// A workspace with the project « p », holding the steps `titles`.
    fn space(titles: &[&str]) -> (Workspace, Vec<String>) {
        let mut pr = Project::default();
        let ids = titles.iter().map(|t| pr.add_step(t, "moi")).collect();
        let mut page = Page::new("Site", None);
        page.id = "p".into();
        page.project = Some(pr);
        let ws = Workspace { pages: vec![page], ..Default::default() };
        (ws, ids)
    }

    fn project(ws: &mut Workspace) -> &mut Project {
        ws.page_mut("p").unwrap().project.as_mut().unwrap()
    }

    fn waiting_with(ws: &Workspace, live: &Live) -> Vec<(String, Why)> {
        let all = Rule::new(ws, live).waiting(&ws.inbox);
        all.into_iter().map(|(i, w)| (ws.inbox[i].id.clone(), w)).collect()
    }

    fn waiting(ws: &Workspace) -> Vec<(String, Why)> {
        waiting_with(ws, &Live::default())
    }

    fn one(id: &str, why: Why) -> Vec<(String, Why)> {
        vec![(id.into(), why)]
    }

    #[test]
    fn a_question_waits_until_it_is_answered_read_or_not() {
        let (mut ws, _) = space(&[]);
        ws.inbox.push(msg("q", "question"));
        ws.inbox[0].read = true;
        assert_eq!(waiting(&ws), one("q", Why::Question));
        ws.inbox[0].triage = TRIAGE_RUNNING.into();
        assert!(waiting(&ws).is_empty(), "still with the responder");
        ws.inbox[0].triage.clear();
        ws.inbox[0].answer = "Oui".into();
        assert!(waiting(&ws).is_empty());
    }

    #[test]
    fn what_only_tells_something_is_activity() {
        let (mut ws, _) = space(&[]);
        for kind in [
            "rapport",
            "info",
            "fin",
            crate::mentions::KIND,
            crate::assignments::KIND,
            crate::debate::TASK_KIND,
            crate::skills::monthly::KIND,
            RELAY_KIND,
            SENT_BACK_KIND,
            MOCKUPS_KIND,
            "une-nouveauté",
        ] {
            ws.inbox.push(msg(kind, kind));
        }
        let mut told = msg("picker", crate::skills::monthly::KIND);
        told.asks = Some(Ask::Picker(Picker::default()));
        ws.inbox.push(told);
        assert_eq!(waiting(&ws), []);
    }

    #[test]
    fn a_failure_waits_until_it_is_settled_even_of_an_unknown_kind() {
        let (mut ws, _) = space(&[]);
        ws.inbox = vec![msg("e", "erreur"), msg("e2", "erreur_future")];
        ws.inbox[0].read = true;
        assert_eq!(waiting(&ws).len(), 2);
        ws.inbox[0].settle(9);
        assert_eq!(waiting(&ws), one("e2", Why::Failure));
    }

    #[test]
    fn a_failed_check_is_settled_once_all_its_steps_have_passed() {
        let (mut ws, _) = space(&[]);
        let about = |id: &str, steps: &[&str]| {
            let steps: Vec<String> = steps.iter().map(|s| s.to_string()).collect();
            InboxMsg { about: about_checks(&steps), ..msg(id, "erreur") }
        };
        ws.inbox = vec![about("deux", &["a", "b"]), about("autre", &["c"]), about("aucune", &[]), msg("e", "erreur")];
        ws.inbox[1].project = "ailleurs".into();
        let ok = |s: &str| vec![s.to_string()];
        assert_eq!(ws.checks_passed("p", &ok("c"), 8), 0);
        assert_eq!(ws.checks_passed("p", &ok("a"), 8), 0);
        assert_eq!(waiting(&ws).len(), 4);
        assert_eq!(ws.checks_passed("p", &ok("b"), 9), 1);
        let m = &ws.inbox[0];
        assert_eq!((m.settled_at, m.settled_alone, m.read), (9, true, true));
        let left: Vec<String> = waiting(&ws).into_iter().map(|(id, _)| id).collect();
        assert_eq!(left, ["autre", "aucune", "e"]);
        // The person can still put it back.
        ws.inbox[0].unsettle();
        assert_eq!(waiting(&ws).len(), 4);
    }

    #[test]
    fn a_merge_that_passes_settles_its_own_errors_only() {
        let (mut ws, _) = space(&[]);
        let mut failed = msg("e", "erreur");
        failed.page = Some("rapport-1".into());
        let mut other = msg("e2", "erreur");
        other.page = Some("rapport-2".into());
        ws.inbox = vec![failed, other, msg("e3", "erreur")];
        ws.runs = vec![run("rapport-1"), RunRecord { id: "sans".into(), ..Default::default() }];
        assert_eq!(ws.merge_passed("sans", 9), 0);
        assert_eq!(ws.merge_passed("r", 9), 1);
        assert!(ws.inbox[0].settled_alone && !ws.inbox[1].settled_alone);
        // Settled by the person first: it stays said so.
        ws.inbox[1].settle(5);
        assert_eq!(ws.settle_failures(9, |m| m.id == "e2"), 0);
        assert!(!ws.inbox[1].settled_alone);
    }

    fn run(report: &str) -> RunRecord {
        RunRecord {
            id: "r".into(),
            project: "p".into(),
            branch: "orchestra/auto".into(),
            outcome: "plus d'étape ouverte".into(),
            report: Some(report.into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_session_waits_for_its_merge_until_its_copy_is_dealt_with() {
        let (mut ws, _) = space(&[]);
        let mut end = msg("f", "fin");
        end.page = Some("rapport-1".into());
        let mut failed = msg("e", "erreur");
        failed.page = end.page.clone();
        ws.inbox = vec![end, failed];
        ws.runs = vec![run("rapport-1")];
        let both = vec![("f".into(), Why::Merge), ("e".into(), Why::Failure)];
        assert_eq!(waiting(&ws), both);
        // About to be merged by itself, or to start again: nothing to merge yet.
        let busy = Live { busy: vec!["r".into()], ..Default::default() };
        assert_eq!(waiting_with(&ws, &busy), one("e", Why::Failure));
        ws.runs[0].resume_at = 99;
        assert_eq!(waiting(&ws), one("e", Why::Failure));
        // Merged, from whatever screen: the failed merge is settled with it.
        ws.runs[0].resume_at = 0;
        ws.runs[0].closed = "fusionné".into();
        assert!(waiting(&ws).is_empty());
        // No copy, no work apart.
        ws.runs[0].closed.clear();
        ws.runs[0].branch.clear();
        assert_eq!(waiting(&ws), one("e", Why::Failure));
    }

    #[test]
    fn a_mockup_waits_until_it_is_chosen_and_only_its_last_message() {
        let (mut ws, ids) = space(&["Dessiner"]);
        for id in ["m1", "m2"] {
            let mut m = msg(id, MOCKUPS_KIND);
            m.asks = Some(Ask::Mockups(Mockups { step: ids[0].clone(), ..Default::default() }));
            ws.inbox.push(m);
        }
        assert!(waiting(&ws).is_empty(), "no mockup brought");
        assert!(project(&mut ws).await_choice(&ids[0], "ici"));
        assert_eq!(waiting(&ws), one("m2", Why::Mockup));
        assert!(project(&mut ws).go_without_mockup(&ids[0]));
        assert!(waiting(&ws).is_empty());
    }

    #[test]
    fn a_step_sent_back_waits_until_it_is_done_again() {
        let (mut ws, ids) = space(&["Coder"]);
        let back = SentBack { reason: "faille".into(), at: 7, to: "dev".into(), ..Default::default() };
        project(&mut ws).set_step_sent_back(&ids[0], Some(back));
        let page = ws.page("p").unwrap();
        let step = &page.project.as_ref().unwrap().steps[0];
        let told = crate::teams::sent_back_msg("p", "Site", step, &[]).unwrap();
        let id = told.id.clone();
        ws.inbox.push(told);
        assert_eq!(waiting(&ws), one(&id, Why::SentBack));
        // Sent back once more: that one has its own message.
        let again = SentBack { reason: "encore".into(), at: 8, to: "dev".into(), ..Default::default() };
        project(&mut ws).set_step_sent_back(&ids[0], Some(again));
        assert!(waiting(&ws).is_empty());
        project(&mut ws).set_step_sent_back(&ids[0], None);
        assert!(waiting(&ws).is_empty());
    }

    #[test]
    fn a_group_all_teams_finished_waits_for_its_merge() {
        let (mut ws, ids) = space(&["Coder", "Tester"]);
        let relay = |id: &str| msg(&format!("{RELAY_KIND}-{id}"), RELAY_KIND);
        ws.inbox = vec![
            relay(&format!("{}-{}-12", ids[0], crate::teams::MERGE)),
            // A team takes over: nothing to do for the person.
            relay(&format!("{}-12", ids[1])),
        ];
        assert!(waiting(&ws).is_empty());
        project(&mut ws).set_step_team(&ids[0], Some(crate::teams::MERGE));
        let told = ws.inbox[0].id.clone();
        assert_eq!(waiting(&ws), one(&told, Why::Merge));
        project(&mut ws).set_step_status(&ids[0], StepStatus::Done);
        assert!(waiting(&ws).is_empty());
    }

    #[test]
    fn a_skill_to_allow_and_a_security_point_wait_until_settled() {
        let (mut ws, _) = space(&[]);
        let mut skill = msg("s", crate::skills::monthly::KIND);
        skill.asks = Some(Ask::Skills(Skills::default()));
        let mut consent = msg("c", crate::skills::monthly::KIND);
        consent.asks = Some(Ask::Consent(Default::default()));
        ws.inbox = vec![skill, consent, msg("x", crate::preflight::known::KIND)];
        let all: Vec<Why> = waiting(&ws).into_iter().map(|(_, w)| w).collect();
        assert_eq!(all, [Why::Skill, Why::Skill, Why::Security]);
        ws.inbox.iter_mut().for_each(|m| m.settle(9));
        assert!(waiting(&ws).is_empty());
    }

    #[test]
    fn a_session_waits_for_an_approval_only_while_it_is_stopped() {
        let (mut ws, _) = space(&[]);
        ws.inbox = vec![msg("i1", "info"), msg("i2", "info")];
        ws.inbox.iter_mut().for_each(|m| m.title = "Site attend".into());
        assert!(waiting(&ws).is_empty());
        let live = Live { approvals: vec![("p".into(), "Site attend".into())], ..Default::default() };
        assert_eq!(waiting_with(&ws, &live), one("i2", Why::Approval));
    }

    /// Told once per debate, those from before this message existed too.
    #[test]
    fn a_debate_waits_from_its_synthesis_until_it_is_decided() {
        use crate::debate::{Debate, Status};
        let (mut ws, _) = space(&[]);
        for (id, project, status) in [
            ("a", "p", Status::ToDecide),
            ("b", "", Status::ToDecide),
            ("c", "p", Status::Debating),
            ("d", "disparu", Status::ToDecide),
        ] {
            let d = Debate::new(&format!("Débat {id}"), project);
            ws.debates.push(Debate { id: id.into(), status, ..d });
        }
        assert_eq!(ws.tell_debates(), 2);
        assert_eq!(ws.tell_debates(), 0, "once each");
        let about = |ws: &Workspace| -> Vec<(String, Why)> {
            let of = |(i, w): (usize, Why)| (ws.inbox[i].title.clone(), w);
            Rule::new(ws, &Live::default()).waiting(&ws.inbox).into_iter().map(of).collect()
        };
        assert_eq!(about(&ws), [("Débat a".into(), Why::Debate), ("Débat b".into(), Why::Debate)]);
        // Reading it changes nothing; deciding, from any screen, does.
        ws.inbox.iter_mut().for_each(|m| m.read = true);
        ws.debates[0].decide(false).unwrap();
        assert_eq!(about(&ws), [("Débat b".into(), Why::Debate)]);
        assert_eq!((ws.tell_debates(), ws.inbox.len()), (0, 2));
        // In a project that is only read, nothing can be decided.
        ws.debates[2].status = Status::ToDecide;
        project(&mut ws).read_only = true;
        assert_eq!((ws.tell_debates(), about(&ws).len()), (0, 1));
    }

    /// In a shared project, a choice and a merge are the manager's.
    #[test]
    fn a_member_is_not_told_what_only_the_manager_can_do() {
        let (mut ws, ids) = space(&["Dessiner", "Coder"]);
        let pr = project(&mut ws);
        for (id, role) in [("chef", crate::team::Role::Admin), ("ana", crate::team::Role::Member)] {
            pr.members.push(crate::project::ProjectMember {
                id: id.into(),
                name: id.into(),
                role,
                ai: String::new(),
            });
        }
        assert!(pr.await_choice(&ids[0], "ici"));
        pr.set_step_team(&ids[1], Some(crate::teams::MERGE));
        let mut drawn = msg("m", MOCKUPS_KIND);
        drawn.asks = Some(Ask::Mockups(Mockups { step: ids[0].clone(), ..Default::default() }));
        let merge = msg(&format!("{RELAY_KIND}-{}-{}-1", ids[1], crate::teams::MERGE), RELAY_KIND);
        ws.inbox = vec![drawn, merge];
        let of = |me: &str| {
            let live = Live { me: me.into(), ..Default::default() };
            waiting_with(&ws, &live).len()
        };
        assert_eq!((of("chef"), of("ana")), (2, 0));
    }

    /// Before, reading a failure was enough: those read stay out of « À traiter », once.
    #[test]
    fn the_former_messages_are_sorted_once_and_none_is_lost() {
        let (mut ws, _) = space(&[]);
        ws.inbox = vec![msg("lue", "erreur"), msg("non-lue", "erreur"), msg("q", "question"), msg("f", "fin")];
        ws.inbox[0].read = true;
        ws.inbox[2].read = true;
        assert!(ws.sort_former_inbox());
        let left = vec![("non-lue".into(), Why::Failure), ("q".into(), Why::Question)];
        assert_eq!(waiting(&ws), left);
        assert_eq!(ws.inbox.len(), 4);
        // Read since: still waiting.
        ws.inbox[1].read = true;
        assert!(!ws.sort_former_inbox());
        assert_eq!(waiting(&ws), left);
    }
}
