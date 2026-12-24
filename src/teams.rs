//! The space's teams (`model::Team`): who takes the steps of each domain.
//!
//! A space that never had teams gets the four of `defaults` when it is read: Design,
//! Développement, Tests, Sécurité, nobody in them yet.
//!
//! The teams also live in a small Loro document (`Workspace::teams_crdt`, base64): one entry
//! per team, its id, holding the team as JSON. Before copies are joined, each side's teams
//! are brought into its document (`reconcile`), as edits of their own; joining the documents
//! then keeps every team added or removed on either side, and for a team changed on both
//! sides, the later change. In a team space the document goes to the server and from it to
//! the others (`LiveMsg::Teams`); the window and an AI writing the file join theirs
//! (`collab::merge_disk`).
//!
//! The four teams of a new space are recorded the same way on every computer (same names,
//! same edit), so two computers that made them apart don't get them twice.

use crate::model::{InboxMsg, Page, Team, TeamMember, Workspace};
use crate::project::{Project, Step, StepStatus};
use base64::Engine;
use loro::{ExportMode, LoroDoc};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const TEAMS: &str = "teams";

/// The four teams of a new space, in their order (same ids as our colours).
pub fn defaults() -> Vec<Team> {
    [
        ("design", crate::tr!("Design", "Design"), "#F472B6"),
        ("dev", crate::tr!("Développement", "Development"), "#60A5FA"),
        ("tests", crate::tr!("Tests", "Tests"), "#4ADE80"),
        ("security", crate::tr!("Sécurité", "Security"), "#F5A524"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, name, color))| Team {
        id: id.into(),
        name: name.into(),
        color: color.into(),
        rank: i as u32,
        ..Default::default()
    })
    .collect()
}

/// A space that never had teams gets the four of `defaults`, recorded at once in its
/// document (so that later changes come after them). One whose teams were all removed keeps
/// none.
pub fn ensure_defaults(ws: &mut Workspace) {
    if ws.teams.is_empty() && ws.teams_crdt.is_none() {
        ws.teams = defaults();
        reconcile(ws);
    }
}

pub(crate) fn decode(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

pub(crate) fn load(s: Option<&str>) -> LoroDoc {
    s.and_then(decode)
        .and_then(|bytes| {
            let d = LoroDoc::new();
            d.import(&bytes).ok().map(|_| d)
        })
        .unwrap_or_default()
}

pub(crate) fn encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub(crate) fn save(doc: &LoroDoc) -> Option<String> {
    doc.export(ExportMode::Snapshot).ok().map(|b| encode(&b))
}

/// The entries of the document's map `name`: id -> the team (or the message, discussion.rs)
/// as JSON.
pub(crate) fn entries(doc: &LoroDoc, name: &str) -> BTreeMap<String, String> {
    match doc.get_map(name).get_deep_value() {
        loro::LoroValue::Map(m) => m
            .iter()
            .filter_map(|(k, v)| match v {
                loro::LoroValue::String(s) => Some((k.to_string(), s.to_string())),
                _ => None,
            })
            .collect(),
        _ => BTreeMap::new(),
    }
}

/// The teams a document holds, in their order. One this version can't read is left out.
fn teams_of(doc: &LoroDoc) -> Vec<Team> {
    let mut out: Vec<Team> = entries(doc, TEAMS)
        .values()
        .filter_map(|j| serde_json::from_str(j).ok())
        .collect();
    out.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Bring the space's teams into its document (making one if it has none): each team added,
/// changed or removed since is an edit of this program. Returns true when the document
/// changed. Nothing to do for a space without teams nor document.
pub fn reconcile(ws: &mut Workspace) -> bool {
    let had = ws.teams_crdt.is_some();
    if ws.teams.is_empty() && !had {
        return false;
    }
    let doc = load(ws.teams_crdt.as_deref());
    let target: BTreeMap<String, String> = ws
        .teams
        .iter()
        .map(|t| (t.id.clone(), serde_json::to_string(t).unwrap_or_default()))
        .collect();
    let now = entries(&doc, TEAMS);
    if now == target && had {
        return false;
    }
    if now != target {
        let text: Vec<&str> = target.values().map(String::as_str).collect();
        let _ = doc.set_peer_id(crate::crdt::peer_for("equipes", &doc, &text.join("\u{0}")));
        let map = doc.get_map(TEAMS);
        for k in now.keys().filter(|k| !target.contains_key(*k)) {
            let _ = map.delete(k);
        }
        for (k, v) in &target {
            if now.get(k) != Some(v) {
                let _ = map.insert(k, v.as_str());
            }
        }
        doc.commit();
    }
    match save(&doc) {
        Some(s) => {
            ws.teams_crdt = Some(s);
            true
        }
        None => false,
    }
}

/// Two documents joined (the teams', or the discussion's): None when `theirs` can't be read
/// or brings nothing `ours` doesn't have. Used by the space's server too, for the teams it
/// keeps.
pub fn joined(ours: Option<&str>, theirs: &str) -> Option<String> {
    let bytes = decode(theirs)?;
    let doc = load(ours);
    let before = doc.oplog_vv();
    doc.import(&bytes).ok()?;
    (doc.oplog_vv() != before).then(|| save(&doc)).flatten()
}

/// A teams document received (from the space's server) joined into the space's teams.
/// Returns true when they changed (the workspace is then to be saved).
pub fn absorb(ws: &mut Workspace, theirs: &str) -> bool {
    // What changed here goes into our document first, so it isn't lost in the join.
    reconcile(ws);
    let Some(doc) = joined(ws.teams_crdt.as_deref(), theirs) else {
        return false;
    };
    ws.teams = teams_of(&load(Some(&doc)));
    ws.teams_crdt = Some(doc);
    true
}

/// Another copy of the workspace's teams (the file written meanwhile by an AI) joined into
/// ours. A copy that knows nothing of teams (written by an older version) changes nothing.
/// Returns true when ours changed.
pub fn merge(ws: &mut Workspace, theirs: &Workspace) -> bool {
    if theirs.teams.is_empty() && theirs.teams_crdt.is_none() {
        return false;
    }
    let mut t = Workspace {
        teams: theirs.teams.clone(),
        teams_crdt: theirs.teams_crdt.clone(),
        ..Default::default()
    };
    reconcile(&mut t);
    match t.teams_crdt {
        Some(doc) => absorb(ws, &doc),
        None => false,
    }
}

/// The colours a team can take in Réglages › Espace et membres: the four of the default
/// teams first, then others that stay readable on the dark cards.
pub const COLORS: [&str; 8] = [
    "#F472B6", "#60A5FA", "#4ADE80", "#F5A524", "#8B7CF6", "#22D3EE", "#F87171", "#A3E635",
];

/// How a team is composed, as Réglages › Espace et membres changes it. Every change leaves
/// the team as it was when there is nothing to do, and says whether it did something.
impl Team {
    /// The person of key `id` is in the team.
    pub fn has_person(&self, id: &str) -> bool {
        !id.is_empty() && self.members.iter().any(|m| m.person == id)
    }

    /// The AI `key` (`Ai::key`) is in the team, on whatever account.
    pub fn has_ai(&self, key: &str) -> bool {
        !key.is_empty() && self.members.iter().any(|m| m.ai == key)
    }

    /// Adds the person of key `id`, once.
    pub fn add_person(&mut self, id: &str) -> bool {
        if id.is_empty() || self.has_person(id) {
            return false;
        }
        self.members.push(TeamMember {
            person: id.into(),
            ..Default::default()
        });
        true
    }

    /// Adds the AI `key` on its default account, once.
    pub fn add_ai(&mut self, key: &str) -> bool {
        if key.is_empty() || self.has_ai(key) {
            return false;
        }
        self.members.push(TeamMember {
            ai: key.into(),
            ..Default::default()
        });
        true
    }

    /// Removes the member at `i` (a person or an AI).
    pub fn remove_member(&mut self, i: usize) -> bool {
        if i >= self.members.len() {
            return false;
        }
        self.members.remove(i);
        true
    }

    /// The account the AI `key` works on in the team (empty: its default one).
    pub fn set_account(&mut self, key: &str, account: &str) -> bool {
        match self.members.iter_mut().find(|m| !key.is_empty() && m.ai == key) {
            Some(m) if m.account != account => {
                m.account = account.into();
                true
            }
            _ => false,
        }
    }

    /// The skill `name` added to the team's, or taken out of them (whatever its case).
    pub fn toggle_skill(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let before = self.skills.len();
        self.skills.retain(|s| !s.eq_ignore_ascii_case(name));
        if self.skills.len() == before {
            self.skills.push(name.into());
        }
        true
    }

    /// The team's colour, « #RRGGBB »; anything else changes nothing.
    pub fn set_color(&mut self, hex: &str) -> bool {
        let ok = hex.len() == 7
            && hex.starts_with('#')
            && hex[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !ok || self.color.eq_ignore_ascii_case(hex) {
            return false;
        }
        self.color = hex.to_ascii_uppercase();
        true
    }
}

/// The stage after the last team of a project's route, kept in `Step::team_id`: the step
/// waits for the merge on main, which is the manager's (`Step::awaiting_merge`). Not a team:
/// a version that doesn't know it reads it as « no team ».
pub const MERGE: &str = "merge";

/// The teams a step of `pr` goes through, in order: the project's route (`team_route`)
/// without the teams the space no longer has; all the space's `teams` when the route is
/// empty or names none of them.
pub fn route(pr: &Project, teams: &[Team]) -> Vec<String> {
    let known = |id: &String| teams.iter().any(|t| t.id == *id);
    let mut out: Vec<String> = Vec::new();
    for id in pr.team_route.iter().filter(|id| known(id)) {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    if out.is_empty() {
        out = teams.iter().map(|t| t.id.clone()).collect();
    }
    out
}

/// The team `id` taken into the route of `pr`, or out of it (the route of a project then
/// keeps its order: the space's). The last team of a route stays in. Returns true when the
/// route changed.
pub fn toggle_in_route(pr: &mut Project, teams: &[Team], id: &str) -> bool {
    if !teams.iter().any(|t| t.id == id) {
        return false;
    }
    let mut now = route(pr, teams);
    if now.iter().any(|x| x == id) {
        if now.len() == 1 {
            return false;
        }
        now.retain(|x| x != id);
    } else {
        now.push(id.to_string());
    }
    let rank = |x: &String| teams.iter().position(|t| t.id == *x);
    now.sort_by_key(rank);
    // Every team, in the space's order: the same as no route of its own.
    let all: Vec<String> = teams.iter().map(|t| t.id.clone()).collect();
    let next = if now == all { Vec::new() } else { now };
    if next == pr.team_route {
        return false;
    }
    pr.team_route = next;
    pr.touch();
    true
}

/// What finishing a step did (`finish`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handoff {
    /// Done: a step of no team (or of a team out of the route), or merged.
    Done,
    /// Given to the next team of the route, to do.
    Next(String),
    /// Through the last team of the route: it waits for the merge (`MERGE`).
    Merge,
    /// Not merged: the Security team sent it back (`send_back`) and the team it went back to
    /// hasn't finished it since. Nothing changed.
    SentBack,
}

/// The team that has the veto before the merge (`send_back`), by its id.
pub const VETO: &str = "security";
/// The team that can refuse the work too in a group of sub-tasks, at its own.
pub const TESTS: &str = "tests";
/// The team a step is sent back to, by its id (when the project's route has it).
pub const BACK_TO: &str = "dev";
/// How many times in a row the AIs send the same group back; then the person is asked.
pub const MAX_AI_RETURNS: usize = 3;

/// Step `s` of `pr` can be sent back: it is open and at Security's stage, or waiting for the
/// merge. A sub-task: at Tests' too, its turn come, with something before it to do again.
pub fn can_send_back(pr: &Project, s: &Step) -> bool {
    let at = s.team_id.as_deref();
    if s.status == StepStatus::Done {
        false
    } else if pr.group_of(s).is_none() {
        matches!(at, Some(VETO) | Some(MERGE))
    } else {
        matches!(at, Some(VETO) | Some(MERGE) | Some(TESTS))
            && pr.waiting_on(s).is_empty()
            && pr.return_target(s).is_some()
    }
}

/// The team that sends step `s` of `pr` back: Tests at its sub-tasks, else Security.
fn checker(pr: &Project, s: &Step) -> &'static str {
    if pr.group_of(s).is_some() && s.team_id.as_deref() == Some(TESTS) {
        TESTS
    } else {
        VETO
    }
}

/// The team of the route of `pr` a vetoed step goes back to: Développement when the route
/// has it, else the route's first team.
fn back_to(pr: &Project, teams: &[Team]) -> Option<String> {
    let route = route(pr, teams);
    route
        .iter()
        .find(|t| *t == BACK_TO)
        .or_else(|| route.first())
        .cloned()
}

/// Where step `s` of `pr` would be sent back, for the window: a team's name, or for a
/// sub-task to do again that has no team, its title.
pub fn goes_back_to(pr: &Project, s: &Step, teams: &[Team]) -> Option<String> {
    let name = |id: &str| teams.iter().find(|t| t.id == id).map(|t| t.name.clone());
    if pr.group_of(s).is_none() {
        let to = back_to(pr, teams)?;
        return Some(name(&to).unwrap_or(to));
    }
    let target = pr.return_target(s)?;
    let team = target.finished_by.as_deref().or(target.team_id.as_deref());
    Some(team.and_then(name).unwrap_or_else(|| format!("« {} »", target.title)))
}

/// Whether the AI of an MCP session may send step `s` of `pr` back (`send_back`). `holder` is
/// the AI Orchestra started the session for (ORCHESTRA_HOLDER), never what the caller says
/// of itself (`source`, `clientInfo`): it must be an AI member of the team whose stage it is
/// (`checker`). Err: why not (said to the AI as it is).
pub fn may_send_back(pr: &Project, s: &Step, teams: &[Team], holder: &str) -> Result<(), String> {
    let id = checker(pr, s);
    let team = if id == TESTS { "Tests" } else { "Security" };
    let holder = holder.trim();
    if holder.is_empty() {
        return Err(format!(
            "only an AI of the {team} team, started by Orchestra for it, sends this step back: this session wasn't"
        ));
    }
    let members = teams
        .iter()
        .find(|t| t.id == id)
        .map(|t| &t.members)
        .ok_or_else(|| format!("this space has no {team} team: no AI can send this step back"))?;
    if members.iter().any(|m| m.person.is_empty() && m.ai == holder) {
        Ok(())
    } else {
        Err(format!(
            "only the {team} team sends this step back, and the AI {holder} isn't one of its members"
        ))
    }
}

/// What `send_back` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Returned {
    /// The step to do again: the same one, or for a sub-task, one before it in its group.
    pub step: String,
    /// The team it went to (empty: a sub-task of no team).
    pub team: String,
}

/// The reason on one line, once step `id` of `pr` can be sent back. Err: why it can't.
pub fn check_send_back(pr: &Project, id: &str, reason: &str) -> Result<String, String> {
    // Its lines joined: the reason is shown on one.
    let joined: Vec<&str> = reason.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let reason = crate::richtext::one_line(&joined.join(" "), crate::project::SENT_BACK_MAX);
    if reason.is_empty() {
        return Err("say why the step is sent back (`send_back` is empty)".into());
    }
    let s = pr
        .steps
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("no step {id}"))?;
    if can_send_back(pr, s) {
        Ok(reason)
    } else if pr.group_of(s).is_some() {
        Err(format!(
            "the sub-task « {} » can't be sent back: only the Tests or Security team does it, when its own sub-task's turn has come or before the merge, and if one before it can be done again",
            s.title
        ))
    } else {
        Err(format!(
            "the step « {} » isn't at the Security team's stage nor waiting for the merge: only the Security team sends a step back, before the merge",
            s.title
        ))
    }
}

/// The Security team's veto: step `id` of `pr` goes back to Développement (`back_to`), to
/// do, without the AI and model chosen for the previous team, with `reason` said by `by`.
/// It can't be merged until that team finishes it again (`finish`). Err: why it can't be
/// sent back (said to an AI as it is).
///
/// A sub-task, that Tests can refuse too, stays its team's: the Development one of its group
/// is to do again, and those that follow it after it (`Project::return_subtask`).
///
/// By a person, who decides: the AIs' returns are counted again from there
/// (`send_back_by_ai`).
pub fn send_back(
    pr: &mut Project,
    id: &str,
    teams: &[Team],
    reason: &str,
    by: &str,
) -> Result<Returned, String> {
    let done = refuse(pr, id, teams, reason, by)?;
    pr.note_ai_return(id, None);
    Ok(done)
}

/// `send_back` by an AI allowed to (`may_send_back`): for a sub-task, `MAX_AI_RETURNS` times
/// in a row at most, the person being asked past that (`returns_question`).
pub fn send_back_by_ai(
    pr: &mut Project,
    id: &str,
    teams: &[Team],
    reason: &str,
    by: &str,
) -> Result<Returned, String> {
    if asks_person_first(pr, id) {
        return Err("the AIs sent this work back too many times in a row: the person decides".into());
    }
    let done = refuse(pr, id, teams, reason, by)?;
    pr.note_ai_return(id, Some(crate::model::now_ms()));
    Ok(done)
}

/// The AIs sent the group of sub-task `id` back as many times as they may.
pub fn asks_person_first(pr: &Project, id: &str) -> bool {
    pr.ai_returns(id).len() >= MAX_AI_RETURNS
}

fn refuse(
    pr: &mut Project,
    id: &str,
    teams: &[Team],
    reason: &str,
    by: &str,
) -> Result<Returned, String> {
    let reason = check_send_back(pr, id, reason)?;
    let s = pr.steps.iter().find(|s| s.id == id).ok_or("no such step")?;
    let mut back = crate::project::SentBack {
        reason,
        by: crate::richtext::one_line(by, 80),
        at: crate::model::now_ms(),
        to: String::new(),
        from: checker(pr, s).into(),
    };
    if pr.group_of(s).is_some() {
        let step = pr.return_subtask(id, back).ok_or("nothing to do again before it")?;
        let to = pr.steps.iter().find(|s| s.id == step);
        let team = to.and_then(|s| s.team_id.clone()).unwrap_or_default();
        return Ok(Returned { step, team });
    }
    let to = back_to(pr, teams).ok_or("this space has no teams")?;
    back.to = to.clone();
    pr.set_step_status(id, StepStatus::Todo);
    pr.set_step_agent(id, None);
    pr.set_step_model(id, "");
    pr.set_step_team(id, Some(&to));
    pr.set_step_sent_back(id, Some(back));
    Ok(Returned {
        step: id.to_string(),
        team: to,
    })
}

/// The question put to the person when an AI (`by`) wants to send sub-task `id` of project
/// `title` (page `page`) back once more for `reason`. Its id names the group and its last
/// return: asked once, until the work is sent back again.
pub fn returns_question(
    page: &str,
    title: &str,
    pr: &Project,
    id: &str,
    reason: &str,
    by: &str,
) -> Option<InboxMsg> {
    let s = pr.steps.iter().find(|s| s.id == id)?;
    let group = pr.group_of(s)?;
    let n = group.ai_returns.len();
    Some(InboxMsg {
        id: format!("renvois-{}-{}", group.id, group.ai_returns.last()?),
        at: crate::model::now_ms(),
        kind: "question".into(),
        project: page.to_string(),
        title: crate::trf!("Question sur {title}", "Question about {title}"),
        text: crate::trf!(
            "Les IA ont déjà renvoyé « {} » {n} fois de suite, et {by} veut le renvoyer encore depuis « {} ». Motif : {reason}\nFaut-il renvoyer encore, ou accepter le travail tel quel ?",
            "The AIs already sent « {} » back {n} times in a row, and {by} wants to send it back again from « {} ». Reason: {reason}\nShould it be sent back again, or the work accepted as it is?",
            group.title,
            s.title
        ),
        ..Default::default()
    })
}

/// Step `id` of `pr` is finished by its team: it goes to the next team of the project's
/// route (to do again, for that team, without the AI and model chosen for this one), or,
/// after the last, waits for the merge. A step of no team, of a team out of the route, or
/// waiting for the merge (the manager merged it) is simply done. None: no such step.
///
/// A sub-task doesn't follow the route: it is done, which frees those that waited for it,
/// and the last one of its group waits for the merge (`Project::finish_subtask`).
///
/// A step the Security team sent back (`send_back`): finished by the team it went back to,
/// the veto is dealt with (lifted); until then it can't be merged (`Handoff::SentBack`).
pub fn finish(pr: &mut Project, id: &str, teams: &[Team]) -> Option<Handoff> {
    let s = pr.steps.iter().find(|s| s.id == id)?;
    if let Some(b) = &s.sent_back
        && s.status != StepStatus::Done
    {
        if s.team_id.as_deref() == Some(MERGE) {
            return Some(Handoff::SentBack);
        }
        if s.team_id.as_deref() == Some(b.to.as_str()) {
            pr.set_step_sent_back(id, None);
        }
    }
    // A sub-task has its own order, whatever the project's route.
    if let Some(merge) = pr.finish_subtask(id) {
        return Some(if merge { Handoff::Merge } else { Handoff::Done });
    }
    let s = pr.steps.iter().find(|s| s.id == id)?;
    let route = route(pr, teams);
    let at = s
        .team_id
        .as_ref()
        .filter(|_| s.status != StepStatus::Done)
        .and_then(|t| route.iter().position(|x| x == t));
    let Some(at) = at else {
        pr.set_step_status(id, StepStatus::Done);
        return Some(Handoff::Done);
    };
    let (next, handoff) = match route.get(at + 1) {
        Some(n) => (n.clone(), Handoff::Next(n.clone())),
        None => (MERGE.to_string(), Handoff::Merge),
    };
    pr.set_step_status(id, StepStatus::Todo);
    pr.set_step_agent(id, None);
    pr.set_step_model(id, "");
    pr.set_step_team(id, Some(&next));
    Some(handoff)
}

/// The kind of an inbox message about a step the Security team sent back.
pub const SENT_BACK_KIND: &str = "renvoi";

/// The inbox message telling the manager that step `s` of project `title` (page `page`) was
/// sent back. Its id names the veto: told once, even received again.
pub fn sent_back_msg(page: &str, title: &str, s: &Step, teams: &[Team]) -> Option<InboxMsg> {
    let b = s.sent_back.as_ref()?;
    let team = teams
        .iter()
        .find(|t| t.id == b.to)
        .map_or(b.to.as_str(), |t| t.name.as_str());
    let sender = b.sender_name();
    let text = if team.is_empty() {
        crate::trf!(
            "« {} » est à refaire, la fusion attend. Motif : {}",
            "« {} » is to do again, the merge waits. Reason: {}",
            s.title,
            b.reason
        )
    } else {
        crate::trf!(
            "« {} » revient à l'équipe {team}, la fusion attend. Motif : {}",
            "« {} » goes back to the {team} team, the merge waits. Reason: {}",
            s.title,
            b.reason
        )
    };
    let by = if b.by.is_empty() {
        String::new()
    } else {
        format!(" ({})", b.by)
    };
    Some(InboxMsg {
        id: format!("{SENT_BACK_KIND}-{}-{}", s.id, b.at),
        at: crate::model::now_ms(),
        kind: SENT_BACK_KIND.into(),
        project: page.to_string(),
        title: crate::trf!(
            "Étape renvoyée par {sender}{by} dans « {title} »",
            "Step sent back by {sender}{by} in « {title} »"
        ),
        text,
        ..Default::default()
    })
}

/// The vetoes on the steps of `page` (step id, when): `notify_sent_back` tells those that
/// weren't there before.
pub fn vetoes_in(page: &Page) -> BTreeSet<(String, u64)> {
    page.project
        .iter()
        .flat_map(|p| &p.steps)
        .filter_map(|s| Some((s.id.clone(), s.sent_back.as_ref()?.at)))
        .collect()
}

impl Workspace {
    /// After page `id` was received: tell in the inbox the steps sent back by the Security
    /// team that weren't in `before` (`vetoes_in` of our copy before). `removed`: the inbox
    /// messages the person deleted. Returns how many were told.
    pub fn notify_sent_back(
        &mut self,
        id: &str,
        before: &BTreeSet<(String, u64)>,
        removed: &HashSet<String>,
    ) -> usize {
        let Some(page) = self.page(id).filter(|p| !p.trashed) else {
            return 0;
        };
        let title = page.display_title();
        let found: Vec<InboxMsg> = page
            .project
            .iter()
            .flat_map(|p| &p.steps)
            .filter(|s| s.status != StepStatus::Done)
            .filter(|s| {
                s.sent_back
                    .as_ref()
                    .is_some_and(|b| !before.contains(&(s.id.clone(), b.at)))
            })
            .filter_map(|s| sent_back_msg(id, &title, s, &self.teams))
            .collect();
        let mut told = 0;
        for msg in found {
            if !removed.contains(&msg.id) && self.inbox.iter().all(|m| m.id != msg.id) {
                self.push_inbox(msg);
                told += 1;
            }
        }
        told
    }
}

/// The teams sub-task `s` waits for, as « Attend Design » says them (a sub-task of no team is
/// named by its title). None: nothing holds it back.
pub fn waits_for(pr: &Project, s: &Step, teams: &[Team]) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for p in pr.waiting_on(s) {
        let name = crate::team_ai::team_of(p, teams).map_or(p.title.as_str(), |t| t.name.as_str());
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

/// The kind of an inbox message about a team that takes over in a group of sub-tasks.
pub const RELAY_KIND: &str = "relais";

/// The sub-tasks of `page` whose turn has come (all they waited for is finished) and those
/// that wait for their group's merge, with their team: `notify_relays` tells the ones that
/// weren't there before. One started or not is the same turn. One sent back isn't there: its
/// own message says so.
pub fn relays_in(page: &Page) -> BTreeSet<(String, Option<String>)> {
    let Some(pr) = &page.project else {
        return BTreeSet::new();
    };
    pr.steps
        .iter()
        .filter(|s| s.status != StepStatus::Done && pr.group_of(s).is_some())
        .filter(|s| s.sent_back.is_none())
        .filter(|s| {
            s.awaiting_merge() || (!pr.prerequisites(s).is_empty() && pr.waiting_on(s).is_empty())
        })
        .map(|s| (s.id.clone(), s.team_id.clone()))
        .collect()
}

/// The inbox message saying that the turn of sub-task `s` of project `title` (page `page`)
/// has come, or that its group waits for the merge. Its id names what came before it: told
/// once for each time that is finished.
fn relay_msg(page: &str, title: &str, pr: &Project, s: &Step, teams: &[Team]) -> Option<InboxMsg> {
    let group = pr.group_of(s)?;
    let (id, head, text) = if s.awaiting_merge() {
        (
            format!("{RELAY_KIND}-{}-{MERGE}-{}", s.id, s.updated),
            crate::trf!("Fusion à faire dans « {title} »", "Merge to do in « {title} »"),
            crate::trf!(
                "« {} » : toutes les équipes ont fini, la fusion attend le manager.",
                "« {} »: every team has finished, the merge waits for the manager.",
                group.title
            ),
        )
    } else {
        let before = pr.prerequisites(s);
        let at = before.iter().map(|p| p.updated).max()?;
        let done: Vec<String> = before.iter().map(|p| format!("« {} »", p.title)).collect();
        let head = match crate::team_ai::team_of(s, teams) {
            Some(t) => crate::trf!(
                "{} prend le relais dans « {title} »",
                "{} takes over in « {title} »",
                t.name
            ),
            None => crate::trf!(
                "Une sous-tâche peut commencer dans « {title} »",
                "A sub-task can start in « {title} »"
            ),
        };
        (
            format!("{RELAY_KIND}-{}-{at}", s.id),
            head,
            crate::trf!(
                "« {} » peut commencer : {} est fini.",
                "« {} » can start: {} is finished.",
                s.title,
                done.join(", ")
            ),
        )
    };
    Some(InboxMsg {
        id,
        at: crate::model::now_ms(),
        kind: RELAY_KIND.into(),
        project: page.to_string(),
        title: head,
        text,
        ..Default::default()
    })
}

impl Workspace {
    /// After steps of page `id` were finished by an AI, or received: tell in the inbox the
    /// sub-tasks whose turn came since `before` (`relays_in` then). One already told and not
    /// read yet isn't told again. `removed`: the messages the person deleted. Returns how
    /// many were told.
    pub fn notify_relays(
        &mut self,
        id: &str,
        before: &BTreeSet<(String, Option<String>)>,
        removed: &HashSet<String>,
    ) -> usize {
        let Some(page) = self.page(id).filter(|p| !p.trashed) else {
            return 0;
        };
        let Some(pr) = &page.project else {
            return 0;
        };
        let title = page.display_title();
        let now = relays_in(page);
        let found: Vec<InboxMsg> = pr
            .steps
            .iter()
            .filter(|s| {
                let key = (s.id.clone(), s.team_id.clone());
                now.contains(&key) && !before.contains(&key)
            })
            .filter_map(|s| relay_msg(id, &title, pr, s, &self.teams))
            .collect();
        let mut told = 0;
        for msg in found {
            let known = self.inbox.iter().any(|m| {
                m.id == msg.id
                    || (!m.read && m.kind == RELAY_KIND && m.project == msg.project && m.text == msg.text)
            });
            if !known && !removed.contains(&msg.id) {
                self.push_inbox(msg);
                told += 1;
            }
        }
        told
    }
}

/// Where a step stands on the route of `pr`, for the window: the route's team names, then
/// « Fusion », with the index of the step's stage among them (None: a sub-task, a step of no
/// team, or of a team out of the route, has no stage).
pub fn stages(pr: &Project, teams: &[Team], step: &Step) -> (Vec<String>, Option<usize>) {
    if pr.group_of(step).is_some() {
        return (Vec::new(), None);
    }
    let route = route(pr, teams);
    let mut names: Vec<String> = route
        .iter()
        .filter_map(|id| teams.iter().find(|t| t.id == *id))
        .map(|t| t.name.clone())
        .collect();
    names.push(crate::tr!("Fusion", "Merge").to_string());
    let at = match step.team_id.as_deref() {
        Some(MERGE) => Some(route.len()),
        Some(t) => route.iter().position(|x| x == t),
        None => None,
    };
    (names, at)
}

/// The red, green and blue of a colour « #RRGGBB » (None for anything else).
pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_is_composed_person_by_person_and_ai_by_ai() {
        let mut t = defaults().remove(1);
        assert!(t.add_person("cle"));
        assert!(!t.add_person("cle"), "once");
        assert!(!t.add_person(""));
        assert!(t.add_ai("claude"));
        assert!(!t.add_ai("claude"), "once");
        assert!(t.has_person("cle") && t.has_ai("claude") && !t.has_ai("codex"));
        // The AI's account: its default one until chosen.
        assert_eq!(t.members[1].account, "");
        assert!(t.set_account("claude", "pro-2"));
        assert!(!t.set_account("claude", "pro-2"));
        assert!(!t.set_account("codex", "x"), "not in the team");
        assert_eq!(t.members[1].account, "pro-2");
        assert!(t.remove_member(0));
        assert!(!t.remove_member(5));
        assert!(!t.has_person("cle"));
        assert_eq!(t.members.len(), 1);
    }

    #[test]
    fn a_teams_skills_and_colour_change() {
        let mut t = defaults().remove(0);
        assert!(t.toggle_skill("tdd"));
        assert!(t.toggle_skill(" code-review "));
        assert_eq!(t.skills, ["tdd", "code-review"]);
        assert!(t.toggle_skill("TDD"), "whatever its case");
        assert_eq!(t.skills, ["code-review"]);
        assert!(!t.toggle_skill("  "));
        assert!(t.set_color("#22d3ee"));
        assert_eq!(t.color, "#22D3EE");
        assert!(!t.set_color("#22D3EE"), "the same");
        for bad in ["22D3EE", "#22D3E", "#GGGGGG", "#ééé"] {
            assert!(!t.set_color(bad), "{bad}");
        }
        assert_eq!(rgb("#22D3EE"), Some([0x22, 0xD3, 0xEE]));
        assert_eq!(rgb("rouge"), None);
        assert!(COLORS.iter().all(|c| rgb(c).is_some()));
        assert_eq!(&COLORS[..4], defaults().iter().map(|t| t.color.as_str()).collect::<Vec<_>>());
    }

    fn space() -> Workspace {
        let mut ws = Workspace::default();
        ensure_defaults(&mut ws);
        ws
    }

    fn names(ws: &Workspace) -> Vec<&str> {
        ws.teams.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn a_space_without_teams_gets_the_four_default_ones() {
        let ws = space();
        let ids: Vec<&str> = ws.teams.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "tests", "security"]);
        assert!(ws.teams_crdt.is_some());
        assert!(
            ws.teams
                .iter()
                .all(|t| t.members.is_empty() && t.color.starts_with('#'))
        );
        // Read back from a file: the same, and not given again.
        let json = serde_json::to_string(&ws).unwrap();
        let mut back: Workspace = serde_json::from_str(&json).unwrap();
        ensure_defaults(&mut back);
        assert_eq!(back.teams, ws.teams);
        assert_eq!(back.teams_crdt, ws.teams_crdt);
    }

    #[test]
    fn a_space_whose_teams_were_all_removed_keeps_none() {
        let mut ws = space();
        ws.teams.clear();
        reconcile(&mut ws);
        ensure_defaults(&mut ws);
        assert!(ws.teams.is_empty());
    }

    #[test]
    fn an_old_file_without_teams_still_reads_and_a_team_it_cant_read_is_left_out() {
        let ws: Workspace = serde_json::from_str(r#"{"pages":[]}"#).unwrap();
        assert!(ws.teams.is_empty() && ws.teams_crdt.is_none());
        let ws: Workspace = serde_json::from_str(
            r#"{"teams":[{"id":"a","name":"A"},{"name":42},{"id":"b","name":"B","members":[{"ai":"codex"},7]}]}"#,
        )
        .unwrap();
        assert_eq!(names(&ws), ["A", "B"]);
        assert_eq!(ws.teams[1].members.len(), 1);
    }

    #[test]
    fn two_computers_that_made_the_default_teams_apart_dont_get_them_twice() {
        let mut a = space();
        let b = space();
        assert!(!merge(&mut a, &b), "nothing new: {:?}", names(&a));
        assert_eq!(a.teams.len(), 4);
    }

    #[test]
    fn changes_made_on_both_sides_are_all_kept() {
        let mut a = space();
        let mut b = a.clone();
        // Here: someone joins Design. There: Tests is removed and a team added.
        a.teams[0].members.push(TeamMember {
            person: "cle".into(),
            ..Default::default()
        });
        b.teams.retain(|t| t.id != "tests");
        b.teams.push(Team {
            id: "data".into(),
            name: "Données".into(),
            rank: 9,
            ..Default::default()
        });
        assert!(merge(&mut a, &b));
        assert_eq!(
            names(&a),
            ["Design", "Développement", "Sécurité", "Données"]
        );
        assert_eq!(a.teams[0].members.len(), 1);
        // And the other way: the same teams.
        let a_now = a.clone();
        assert!(merge(&mut b, &a_now));
        assert_eq!(b.teams, a.teams);
        // Joined again: nothing new.
        assert!(!merge(&mut a, &b));
    }

    #[test]
    fn the_same_team_changed_on_both_sides_keeps_one_change_whole() {
        let mut a = space();
        let mut b = a.clone();
        a.teams[1].name = "Code".into();
        b.teams[1].color = "#000000".into();
        merge(&mut a, &b);
        merge(&mut b, &a.clone());
        assert_eq!(a.teams, b.teams);
        let dev = &a.teams[1];
        assert!(
            (dev.name == "Code") != (dev.color == "#000000"),
            "one change, whole: {dev:?}"
        );
    }

    #[test]
    fn a_copy_that_knows_nothing_of_teams_changes_nothing() {
        let mut a = space();
        let before = a.teams.clone();
        assert!(!merge(&mut a, &Workspace::default()));
        assert_eq!(a.teams, before);
    }

    fn team_step(pr: &mut Project, team: Option<&str>) -> String {
        let id = pr.add_step("Équipe : faire un essai", "ia");
        pr.set_step_team(&id, team);
        id
    }

    fn at(pr: &Project, id: &str) -> (Option<String>, StepStatus) {
        let s = pr.steps.iter().find(|s| s.id == id).unwrap();
        (s.team_id.clone(), s.status)
    }

    #[test]
    fn a_step_goes_from_team_to_team_then_waits_for_the_merge() {
        let teams = defaults();
        let mut pr = Project::default();
        let id = team_step(&mut pr, Some("design"));
        pr.set_step_status(&id, StepStatus::Doing);
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("dev".into())));
        assert_eq!(at(&pr, &id), (Some("dev".into()), StepStatus::Todo));
        // The AI chosen for the design isn't the developers'.
        assert_eq!(pr.steps[0].agent, None);
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("tests".into())));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("security".into())));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Merge));
        assert_eq!(at(&pr, &id), (Some(MERGE.into()), StepStatus::Todo));
        let s = pr.steps[0].clone();
        assert!(s.awaiting_merge());
        assert_eq!(stages(&pr, &teams, &s).1, Some(4));
        // No AI session takes it, nor any AI by MCP; the person does.
        assert!(pr.next_step_for("pc#claude", 0).is_none());
        assert!(pr.focused_on(&id, "pc", 0).is_none());
        assert!(pr.launch_plan("pc", "", 0).is_empty());
        let err = pr.claim_step(&id, "pc#claude").unwrap_err();
        assert!(err.contains("manager"), "{err}");
        assert_eq!(pr.next_step().map(|s| s.id.as_str()), Some(id.as_str()));
        // The manager merged it: done.
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Done));
        assert_eq!(at(&pr, &id), (Some(MERGE.into()), StepStatus::Done));
        assert!(!pr.steps[0].awaiting_merge());
        // Done already: it stays done.
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Done));
        assert_eq!(finish(&mut pr, "nope", &teams), None);
    }

    /// A group of one sub-task per team of `teams`, each after the one before it.
    fn relay(pr: &mut Project, teams: &[&str]) -> Vec<String> {
        let g = pr.add_group("Répondre aux IA", None);
        let ids: Vec<String> = teams.iter().map(|t| team_step(pr, Some(t))).collect();
        for i in 0..ids.len() {
            assert!(pr.set_step_group(&ids[i], Some(&g), &ids[i.saturating_sub(1)..i]));
        }
        ids
    }

    #[test]
    fn the_teams_of_a_group_follow_each_other_up_to_the_merge() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "dev", "tests", "security"]);
        let names = ["Design", "Développement", "Tests"];
        for (i, id) in ids.iter().enumerate() {
            // Only this one can be chosen or launched; the next ones say what they wait for.
            assert_eq!(pr.next_step_for("pc#claude", 0).map(|s| &s.id), Some(id));
            assert_eq!(pr.launch_plan("pc", "", 0), [(None, 1)]);
            assert!(pr.focused_on(id, "pc", 0).is_some());
            assert_eq!(waits_for(&pr, &pr.steps[i], &teams), None);
            for later in i + 1..4 {
                let sid = &ids[later];
                assert_eq!(waits_for(&pr, &pr.steps[later], &teams).as_deref(), Some(names[later - 1]));
                assert!(pr.focused_on(sid, "pc", 0).is_none());
                assert!(!pr.start_step(sid, "pc#claude"));
                let err = pr.claim_step(sid, "pc#claude").unwrap_err();
                assert!(err.contains("attend"), "{err}");
                assert_eq!(pr.steps[later].status, StepStatus::Todo);
            }
            pr.claim_step(id, "pc#claude").unwrap();
            let last = i == 3;
            let did = if last { Handoff::Merge } else { Handoff::Done };
            assert_eq!(finish(&mut pr, id, &teams), Some(did));
            // Finished, a sub-task stays its team's: it doesn't follow the project's route.
            let team = if last { MERGE } else { ["design", "dev", "tests"][i] };
            assert_eq!(pr.steps[i].team_id.as_deref(), Some(team));
        }
        assert!(pr.steps[3].awaiting_merge());
        assert_eq!(pr.steps[3].finished_by.as_deref(), Some("security"));
        assert!(pr.next_step_for("pc#claude", 0).is_none());
        assert!(pr.launch_plan("pc", "", 0).is_empty());
        assert!(pr.claim_step(&ids[3], "pc#claude").unwrap_err().contains("manager"));
        // The manager merged it: the whole group is done.
        assert_eq!(finish(&mut pr, &ids[3], &teams), Some(Handoff::Done));
        assert_eq!(pr.progress(), (4, 4));
    }

    #[test]
    fn two_sub_tasks_that_wait_for_the_same_one_start_together() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["dev", "tests", "security"]);
        let g = pr.groups[0].id.clone();
        assert!(pr.set_step_group(&ids[2], Some(&g), &ids[..1]));
        assert_eq!(pr.launch_plan("pc", "", 0), [(None, 1)]);
        finish(&mut pr, &ids[0], &teams);
        assert_eq!(pr.launch_plan("pc", "", 0), [(None, 2)], "both can start");
        // Whichever ends last waits for the merge, alone.
        assert_eq!(finish(&mut pr, &ids[2], &teams), Some(Handoff::Done));
        assert_eq!(finish(&mut pr, &ids[1], &teams), Some(Handoff::Merge));
        let waiting = pr.steps.iter().filter(|s| s.awaiting_merge()).count();
        assert_eq!(waiting, 1);
    }

    /// A session sent on the last sub-task, or the end of its checks, goes through the merge
    /// too.
    #[test]
    fn a_session_never_finishes_a_group_without_its_merge() {
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["dev", "tests"]);
        assert!(pr.start_step(&ids[0], "pc#claude"));
        assert!(pr.end_step(&ids[0], "pc#claude", &crate::project::StepIssue::Finished));
        assert_eq!(pr.steps[0].status, StepStatus::Done);
        assert!(pr.start_step(&ids[1], "pc#claude"));
        assert!(pr.end_step(&ids[1], "pc#claude", &crate::project::StepIssue::Finished));
        assert!(pr.steps[1].awaiting_merge());
        // An ordinary step is simply done.
        let free = team_step(&mut pr, None);
        assert!(pr.finish_step(&free));
        assert_eq!(at(&pr, &free).1, StepStatus::Done);
    }

    #[test]
    fn the_inbox_says_once_which_team_takes_over() {
        let mut ws = space();
        let page = ws.create_project("Site", "");
        let teams = ws.teams.clone();
        let pr = ws.page_mut(&page).unwrap().project.as_mut().unwrap();
        let ids = relay(pr, &["design", "dev"]);
        let none = HashSet::new();
        let end = |ws: &mut Workspace, id: &str| {
            let before = relays_in(ws.page(&page).unwrap());
            finish(ws.page_mut(&page).unwrap().project.as_mut().unwrap(), id, &teams);
            let told = ws.notify_relays(&page, &before, &none);
            assert_eq!(ws.notify_relays(&page, &before, &none), 0, "told once");
            told
        };
        assert_eq!(end(&mut ws, &ids[0]), 1);
        let m = ws.inbox.last().unwrap();
        assert_eq!(m.kind, RELAY_KIND);
        assert!(m.title.contains("Développement prend le relais") && m.title.contains("Site"));
        assert_eq!(end(&mut ws, &ids[1]), 1);
        let m = ws.inbox.last().unwrap();
        assert!(m.title.contains("Fusion") && m.text.contains("Répondre aux IA"), "{}", m.text);
    }

    #[test]
    fn security_sends_a_step_back_to_development_and_the_merge_waits() {
        let teams = defaults();
        let mut pr = Project::default();
        let id = team_step(&mut pr, Some("tests"));
        // Not at Security's stage: no veto.
        let err = send_back(&mut pr, &id, &teams, "fuite", "codex").unwrap_err();
        assert!(err.contains("Security"), "{err}");
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("security".into())));
        assert!(send_back(&mut pr, &id, &teams, "  ", "codex").is_err(), "a reason");
        pr.set_step_status(&id, StepStatus::Doing);
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        assert_eq!(
            send_back(&mut pr, &id, &teams, "Le jeton est écrit\ndans les journaux", "codex"),
            returned(&id, "dev")
        );
        let s = pr.steps[0].clone();
        assert_eq!((s.team_id.as_deref(), s.status, s.agent), (Some("dev"), StepStatus::Todo, None));
        let b = s.sent_back.clone().unwrap();
        assert_eq!((b.reason.as_str(), b.by.as_str(), b.to.as_str()), ("Le jeton est écrit dans les journaux", "codex", "dev"));
        // The developers finish it: the veto is dealt with; then Tests, Security, the merge.
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("tests".into())));
        assert_eq!(pr.steps[0].sent_back, None);
        finish(&mut pr, &id, &teams);
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Merge));
        // Waiting for the merge: Security can still send it back.
        assert_eq!(send_back(&mut pr, &id, &teams, "Encore", "Ana"), returned(&id, "dev"));
        // Put back at the merge by hand without Développement: the merge stays refused.
        pr.set_step_team(&id, Some(MERGE));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::SentBack));
        assert!(pr.steps[0].awaiting_merge() && pr.steps[0].sent_back.is_some());
        // Read back from a file, and from one without a veto.
        let json = serde_json::to_string(&pr).unwrap();
        assert!(json.contains(r#""sent_back":{"reason":"Encore""#), "{json}");
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back.steps[0].sent_back, pr.steps[0].sent_back);
        let old: Project = serde_json::from_str(r#"{"steps":[{"id":"a","title":"A","sent_back":7}]}"#).unwrap();
        assert_eq!(old.steps[0].sent_back, None);
    }

    #[test]
    fn only_an_ai_member_of_the_security_team_may_veto() {
        let mut teams = defaults();
        let member = |ai: &str| TeamMember {
            ai: ai.into(),
            ..Default::default()
        };
        let mut pr = Project::default();
        team_step(&mut pr, Some("security"));
        let may_veto = |teams: &[Team], ai: &str| may_send_back(&pr, &pr.steps[0], teams, ai);
        // Nobody in Security yet, or a session Orchestra didn't start: no veto.
        assert!(may_veto(&teams, "codex").is_err());
        assert!(may_veto(&teams, "").is_err());
        let sec = teams.iter_mut().find(|t| t.id == VETO).unwrap();
        sec.members.push(member("codex"));
        assert_eq!(may_veto(&teams, "codex"), Ok(()));
        // An AI of another team only: no veto.
        teams.iter_mut().find(|t| t.id == BACK_TO).unwrap().members.push(member("claude-code"));
        let err = may_veto(&teams, "claude-code").unwrap_err();
        assert!(err.contains("claude-code"), "{err}");
        // No Security team at all.
        teams.retain(|t| t.id != VETO);
        assert!(may_veto(&teams, "codex").is_err());
    }

    fn returned(step: &str, team: &str) -> Result<Returned, String> {
        Ok(Returned {
            step: step.into(),
            team: team.into(),
        })
    }

    /// The states of the sub-tasks, in the project's order: « d » done, « t » to do.
    fn states(pr: &Project) -> String {
        let one = |s: &Step| if s.status == StepStatus::Done { 'd' } else { 't' };
        pr.steps.iter().map(one).collect()
    }

    #[test]
    fn tests_send_the_development_sub_task_back_and_the_next_ones_are_done_again() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "dev", "tests", "security"]);
        // Not their turn yet: nothing to refuse.
        assert!(!can_send_back(&pr, &pr.steps[2]));
        assert!(send_back(&mut pr, &ids[2], &teams, "Cassé", "Ana").is_err());
        finish(&mut pr, &ids[0], &teams);
        finish(&mut pr, &ids[1], &teams);
        pr.claim_step(&ids[2], "pc#codex").unwrap();
        assert!(send_back(&mut pr, &ids[2], &teams, " \n ", "Ana").is_err(), "a reason");
        assert_eq!(goes_back_to(&pr, &pr.steps[2], &teams).as_deref(), Some("Développement"));
        assert_eq!(
            send_back(&mut pr, &ids[2], &teams, "Le bouton ne répond pas", "codex"),
            returned(&ids[1], "dev")
        );
        assert_eq!(states(&pr), "dttt", "Design doesn't move");
        let b = pr.steps[1].sent_back.clone().unwrap();
        assert_eq!((b.reason.as_str(), b.to.as_str()), ("Le bouton ne répond pas", "dev"));
        assert_eq!(b.sender(), TESTS);
        assert!(pr.steps[2].sent_back.is_none() && pr.steps[2].held_by.is_empty());
        // In order again: Développement alone can start, and Tests can't refuse before.
        assert_eq!(pr.next_step_for("pc#claude", 0).map(|s| &s.id), Some(&ids[1]));
        assert_eq!(pr.launch_plan("pc", "", 0), [(None, 1)]);
        assert!(!can_send_back(&pr, &pr.steps[2]));
        // Done again by a session, the refusal is dealt with; then up to the merge.
        assert!(pr.start_step(&ids[1], "pc#claude"));
        assert!(pr.end_step(&ids[1], "pc#claude", &crate::project::StepIssue::Finished));
        assert!(pr.steps[1].sent_back.is_none());
        assert_eq!(finish(&mut pr, &ids[2], &teams), Some(Handoff::Done));
        assert_eq!(finish(&mut pr, &ids[3], &teams), Some(Handoff::Merge));
    }

    #[test]
    fn a_group_sent_back_at_the_merge_no_longer_waits_for_it() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "dev", "tests", "security"]);
        for id in &ids {
            finish(&mut pr, id, &teams);
        }
        assert!(pr.steps[3].awaiting_merge());
        assert_eq!(send_back(&mut pr, &ids[3], &teams, "Faille", "Ana"), returned(&ids[1], "dev"));
        assert_eq!(states(&pr), "dttt");
        assert!(!pr.steps.iter().any(Step::awaiting_merge), "no merge before the fix");
        assert_eq!(at(&pr, &ids[3]).0.as_deref(), Some("security"), "back to its team");
        assert_eq!(pr.steps[3].finished_by, None);
        assert_eq!(pr.steps[1].sent_back.as_ref().unwrap().sender(), VETO);
    }

    #[test]
    fn without_development_the_sub_task_before_is_done_again() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "tests", "security"]);
        finish(&mut pr, &ids[0], &teams);
        finish(&mut pr, &ids[1], &teams);
        assert_eq!(send_back(&mut pr, &ids[2], &teams, "Non", "Ana"), returned(&ids[1], "tests"));
        assert_eq!(states(&pr), "dtt");
        // The first of a group has nothing before it.
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["tests", "security"]);
        assert!(!can_send_back(&pr, &pr.steps[0]));
        assert!(send_back(&mut pr, &ids[0], &teams, "Non", "Ana").is_err());
        // Développement alone, refused at the merge: it is the one to do again.
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "dev"]);
        finish(&mut pr, &ids[0], &teams);
        assert_eq!(finish(&mut pr, &ids[1], &teams), Some(Handoff::Merge));
        assert_eq!(send_back(&mut pr, &ids[1], &teams, "Non", "Ana"), returned(&ids[1], "dev"));
        assert_eq!(states(&pr), "dt");
        assert_eq!(finish(&mut pr, &ids[1], &teams), Some(Handoff::Merge));
        assert_eq!(finish(&mut pr, &ids[1], &teams), Some(Handoff::Done), "it can be merged");
    }

    #[test]
    fn a_development_that_ran_beside_the_tests_comes_before_them_once_sent_back() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["design", "dev", "tests"]);
        let g = pr.groups[0].id.clone();
        assert!(pr.set_step_group(&ids[2], Some(&g), &ids[..1]));
        finish(&mut pr, &ids[0], &teams);
        finish(&mut pr, &ids[1], &teams);
        assert_eq!(send_back(&mut pr, &ids[2], &teams, "Non", "Ana"), returned(&ids[1], "dev"));
        assert_eq!(pr.steps[2].after, ids[..2]);
        assert_eq!(pr.launch_plan("pc", "", 0), [(None, 1)], "Tests waits for the fix");
    }

    #[test]
    fn the_ais_send_a_group_back_three_times_in_a_row_then_the_person_is_asked() {
        let teams = defaults();
        let mut pr = Project::default();
        let ids = relay(&mut pr, &["dev", "tests"]);
        for i in 0..MAX_AI_RETURNS {
            finish(&mut pr, &ids[0], &teams);
            assert!(!asks_person_first(&pr, &ids[1]), "{i}");
            send_back_by_ai(&mut pr, &ids[1], &teams, "Non", "codex").unwrap();
        }
        finish(&mut pr, &ids[0], &teams);
        assert!(asks_person_first(&pr, &ids[1]));
        assert!(send_back_by_ai(&mut pr, &ids[1], &teams, "Non", "codex").is_err());
        assert_eq!(states(&pr), "dt", "nothing changed");
        let q = returns_question("p", "Site", &pr, &ids[1], "Non", "codex").unwrap();
        assert!(q.kind == "question" && q.text.contains("3 fois") && q.text.contains("Non"));
        // Kept in the file and shared; a person who sends it back starts the count again.
        let json = serde_json::to_string(&pr).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert!(asks_person_first(&back, &ids[1]));
        send_back(&mut pr, &ids[1], &teams, "Encore", "Ana").unwrap();
        assert!(pr.ai_returns(&ids[1]).is_empty());
    }

    #[test]
    fn an_ai_of_the_tests_refuses_at_its_own_sub_task_only() {
        let mut teams = defaults();
        for (team, ai) in [("tests", "codex"), ("security", "claude-code")] {
            teams.iter_mut().find(|t| t.id == team).unwrap().add_ai(ai);
        }
        let mut pr = Project::default();
        relay(&mut pr, &["dev", "tests", "security"]);
        let may = |i: usize, ai: &str| may_send_back(&pr, &pr.steps[i], &teams, ai).is_ok();
        assert!(may(1, "codex") && !may(1, "claude-code") && !may(1, ""));
        assert!(may(2, "claude-code") && !may(2, "codex"));
        // An ordinary step at the Tests' stage: still Security's alone.
        let mut other = Project::default();
        team_step(&mut other, Some("tests"));
        assert!(may_send_back(&other, &other.steps[0], &teams, "codex").is_err());
        assert!(!can_send_back(&other, &other.steps[0]));
    }

    #[test]
    fn a_sub_task_sent_back_is_told_as_such_and_not_as_a_relay() {
        let mut ws = space();
        let page = ws.create_project("Site", "");
        let teams = ws.teams.clone();
        let pr = ws.page_mut(&page).unwrap().project.as_mut().unwrap();
        let ids = relay(pr, &["design", "dev", "tests"]);
        finish(pr, &ids[0], &teams);
        finish(pr, &ids[1], &teams);
        let before = ws.page(&page).unwrap();
        let (vetoes, relays) = (vetoes_in(before), relays_in(before));
        let pr = ws.page_mut(&page).unwrap().project.as_mut().unwrap();
        send_back(pr, &ids[2], &teams, "Bouton mort", "codex").unwrap();
        let none = HashSet::new();
        assert_eq!(ws.notify_sent_back(&page, &vetoes, &none), 1);
        assert_eq!(ws.notify_relays(&page, &relays, &none), 0);
        let m = ws.inbox.last().unwrap();
        assert!(m.title.contains("par les Tests (codex)"), "{}", m.title);
        assert!(m.text.contains("Développement") && m.text.contains("Bouton mort"), "{}", m.text);
    }

    #[test]
    fn a_route_without_development_sends_back_to_its_first_team() {
        let teams = defaults();
        let mut pr = Project::default();
        pr.team_route = vec!["design".into(), "security".into()];
        let id = team_step(&mut pr, Some("security"));
        assert_eq!(send_back(&mut pr, &id, &teams, "Revoir", "Ana"), returned(&id, "design"));
        // Done already, or of another team: no veto.
        let other = team_step(&mut pr, Some("design"));
        assert!(send_back(&mut pr, &other, &teams, "x", "y").is_err());
        assert!(send_back(&mut pr, "nope", &teams, "x", "y").is_err());
    }

    #[test]
    fn a_step_sent_back_is_told_once_in_the_inbox() {
        let mut ws = space();
        let page = ws.create_project("Site", "");
        let pr = ws.page_mut(&page).unwrap().project.as_mut().unwrap();
        let id = pr.add_step("Connexion : vérifier le jeton", "ia");
        pr.set_step_team(&id, Some("security"));
        let before = vetoes_in(ws.page(&page).unwrap());
        let teams = ws.teams.clone();
        let pr = ws.page_mut(&page).unwrap().project.as_mut().unwrap();
        send_back(pr, &id, &teams, "Le jeton fuit", "Claude Code").unwrap();
        let removed = HashSet::new();
        assert_eq!(ws.notify_sent_back(&page, &before, &removed), 1);
        let m = ws.inbox.last().unwrap().clone();
        assert_eq!(m.kind, SENT_BACK_KIND);
        assert!(m.title.contains("Claude Code") && m.title.contains("Site"), "{}", m.title);
        assert!(m.text.contains("Le jeton fuit") && m.text.contains("Développement"), "{}", m.text);
        // Received again: not told twice; deleted by the person: not again.
        assert_eq!(ws.notify_sent_back(&page, &before, &removed), 0);
        let gone: HashSet<String> = [m.id.clone()].into();
        ws.inbox.clear();
        assert_eq!(ws.notify_sent_back(&page, &before, &gone), 0);
        // Known before: nothing to tell.
        let now = vetoes_in(ws.page(&page).unwrap());
        assert_eq!(ws.notify_sent_back(&page, &now, &removed), 0);
    }

    #[test]
    fn a_step_of_no_team_or_out_of_the_route_is_simply_done() {
        let teams = defaults();
        let mut pr = Project::default();
        let free = team_step(&mut pr, None);
        let gone = team_step(&mut pr, Some("marketing"));
        assert_eq!(finish(&mut pr, &free, &teams), Some(Handoff::Done));
        assert_eq!(finish(&mut pr, &gone, &teams), Some(Handoff::Done));
        assert_eq!(at(&pr, &free).1, StepStatus::Done);
        assert_eq!(at(&pr, &gone), (Some("marketing".into()), StepStatus::Done));
        // A space without teams: every step is simply done.
        let dev = team_step(&mut pr, Some("dev"));
        assert_eq!(finish(&mut pr, &dev, &[]), Some(Handoff::Done));
        assert_eq!(stages(&pr, &teams, &pr.steps[0]).1, None);
    }

    #[test]
    fn a_projects_route_can_skip_the_design() {
        let teams = defaults();
        let mut pr = Project::default();
        assert_eq!(route(&pr, &teams), ["design", "dev", "tests", "security"]);
        assert!(toggle_in_route(&mut pr, &teams, "design"));
        assert_eq!(pr.team_route, ["dev", "tests", "security"]);
        // Taken back in its place, the space's order: the same as no route of its own.
        assert!(toggle_in_route(&mut pr, &teams, "design"));
        assert!(pr.team_route.is_empty());
        assert!(!toggle_in_route(&mut pr, &teams, "marketing"), "not a team of the space");
        for id in ["design", "dev", "tests"] {
            assert!(toggle_in_route(&mut pr, &teams, id));
        }
        assert_eq!(route(&pr, &teams), ["security"]);
        assert!(!toggle_in_route(&mut pr, &teams, "security"), "the last stays in");
        // A team gone from the space leaves the route; a route of only gone teams is all.
        pr.team_route = vec!["gone".into(), "tests".into(), "dev".into(), "tests".into()];
        assert_eq!(route(&pr, &teams), ["tests", "dev"]);
        pr.team_route = vec!["gone".into()];
        assert_eq!(route(&pr, &teams).len(), 4);
        // Without the design nor the tests: Sécurité right after Développement, then the merge.
        pr.team_route = vec!["dev".into(), "security".into()];
        let id = team_step(&mut pr, Some("dev"));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Next("security".into())));
        assert_eq!(finish(&mut pr, &id, &teams), Some(Handoff::Merge));
        let (names, stage) = stages(&pr, &teams, pr.steps.last().unwrap());
        assert_eq!(names, ["Développement", "Sécurité", "Fusion"]);
        assert_eq!(stage, Some(2));
        // Read back from a file, and from a file without a route.
        let json = serde_json::to_string(&pr).unwrap();
        assert!(json.contains(r#""team_route":["dev","security"]"#), "{json}");
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back.team_route, pr.team_route);
        let old: Project = serde_json::from_str("{}").unwrap();
        assert!(old.team_route.is_empty());
    }

    #[test]
    fn the_servers_document_takes_only_news() {
        let a = space();
        let doc = a.teams_crdt.clone().unwrap();
        let kept = joined(None, &doc).expect("first one is news");
        assert!(joined(Some(&kept), &doc).is_none());
        assert!(joined(Some(&kept), "pas du base64 !").is_none());
        let mut b = a.clone();
        b.teams[2].skills.push("tdd".into());
        reconcile(&mut b);
        let kept = joined(Some(&kept), b.teams_crdt.as_deref().unwrap()).expect("news");
        let mut c = Workspace::default();
        assert!(absorb(&mut c, &kept));
        assert_eq!(c.teams, b.teams);
    }
}
