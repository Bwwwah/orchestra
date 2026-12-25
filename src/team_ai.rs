//! What a team (`model::Team`) gives the autonomous session that takes one of its steps: the
//! AI that works, the account it works on and the skills it uses.
//!
//! The AI the person chose for a step (`Step::agent`) always wins over its team's. A team
//! widens nothing: only skills the person validated for autonomous sessions are named, and an
//! account of the team that isn't on this computer is never replaced silently on the
//! person's own space (`account`).

use crate::accounts::Account;
use crate::auto::Agent;
use crate::model::{Team, TeamMember};
use crate::project::{Project, Step, StepStatus};
use std::borrow::Cow;

/// The team of `teams` that step `s` is at; None for a step of no team or waiting for the
/// merge.
pub fn team_of<'t>(s: &Step, teams: &'t [Team]) -> Option<&'t Team> {
    let id = s.team_id.as_deref()?;
    teams.iter().find(|t| t.id == id)
}

/// The AIs of the team this version knows, in the team's order.
fn ais(team: &Team) -> impl Iterator<Item = (Agent, &TeamMember)> {
    team.members.iter().filter_map(|m| {
        let agent = Agent::ALL.into_iter().find(|a| a.ai().key() == m.ai)?;
        Some((agent, m))
    })
}

/// The AI of the team that works: `prefer` when it is in the team, else the first that can
/// work on this computer (`here`), else the first, which the start of the session then
/// refuses with why. None: a team without AI.
fn agent_for(team: &Team, prefer: Agent, here: &[Agent]) -> Option<Agent> {
    let all: Vec<Agent> = ais(team).map(|(a, _)| a).collect();
    all.iter()
        .find(|a| **a == prefer)
        .or_else(|| all.iter().find(|a| here.contains(a)))
        .or(all.first())
        .copied()
}

/// The AI step `s` is given to (its own, else its team's) when none of them can work alone:
/// the person then opens it themselves, with the model its team gives it.
pub fn by_hand(s: &Step, teams: &[Team]) -> Option<(Agent, String)> {
    let team = team_of(s, teams);
    let agent = match (s.agent, team) {
        (Some(a), _) => a,
        (None, Some(t)) if !ais(t).any(|(a, _)| a.ready()) => ais(t).next()?.0,
        _ => return None,
    };
    let model = team.and_then(|t| ais(t).find(|(a, _)| *a == agent));
    let model = model.map(|(_, m)| m.model.clone()).unwrap_or_default();
    (!agent.ready()).then_some((agent, model))
}

/// `pr` as sessions see it: each open step without an AI of its own is entrusted to its
/// team's (`agent_for`). Only to read from, never kept: the choice stays the team's.
pub fn entrusted<'p>(
    pr: Cow<'p, Project>,
    teams: &[Team],
    prefer: Agent,
    here: &[Agent],
) -> Cow<'p, Project> {
    let ai = |s: &Step| {
        if s.agent.is_some() || s.status == StepStatus::Done {
            return None;
        }
        agent_for(team_of(s, teams)?, prefer, here)
    };
    if !pr.steps.iter().any(|s| ai(s).is_some()) {
        return pr;
    }
    let mut pr = pr.into_owned();
    for s in &mut pr.steps {
        if let Some(a) = ai(s) {
            s.agent = Some(a);
        }
    }
    Cow::Owned(pr)
}

/// The account a session of `agent` on `project` works on, for a step of `team`: the one the
/// team gives this AI, else the person's choice for the project (or their default). None: the
/// usual one, or the AI the space provides. An error when the account chosen can't be used.
pub fn account(
    agent: Agent,
    project: &str,
    team: Option<&Team>,
) -> Result<Option<Account>, String> {
    if crate::space::current().space_ai(agent.ai().key()).is_some() {
        return Ok(None);
    }
    if let Some(id) = team.and_then(|t| named_account(t, agent)) {
        let known = crate::accounts::try_list()?
            .iter()
            .any(|a| a.agent == agent && a.id == id);
        if uses_named(known, crate::store::space_id() != crate::space::LOCAL) {
            return crate::accounts::added(agent, id).map(Some);
        }
    }
    crate::accounts::chosen(agent, Some(project))
}

/// The account the team names for this AI (None: it follows the person's own choice).
fn named_account(team: &Team, agent: Agent) -> Option<&str> {
    let (_, m) = ais(team).find(|(a, _)| *a == agent)?;
    Some(m.account.trim()).filter(|id| !id.is_empty() && *id != crate::accounts::USUAL)
}

/// Whether the account a team names is the one to use. Accounts belong to a computer: in a
/// shared space, one that isn't here is another member's, and this person's own choice
/// applies. On the person's own space it was removed: used all the same, so that the session
/// is refused rather than moved to an account nobody chose.
fn uses_named(known: bool, shared_space: bool) -> bool {
    known || !shared_space
}

/// Why the session of `agent`, started on the account `on`, leaves step `s` to another one:
/// its team works with other AIs, or on another account. None: it may take it.
pub fn refusal(
    s: &Step,
    teams: &[Team],
    agent: Agent,
    on: Option<&str>,
    account: impl Fn(&Team) -> Result<Option<Account>, String>,
) -> Option<String> {
    let team = team_of(s, teams)?;
    let first = agent_for(team, agent, &[])?;
    if first != agent {
        // The person gave this very step to this AI: theirs to choose.
        return (s.agent != Some(agent)).then(|| {
            crate::trf!(
                "l'étape « {} » est à l'équipe {}, qui travaille avec {} : ne la fais pas, prends une autre étape ouverte",
                "the step « {} » is the team {}'s, which works with {}: don't do it, take another open step",
                s.title,
                team.name,
                first.label()
            )
        });
    }
    let on = on?;
    match account(team) {
        Ok(a) if a.as_ref().map_or("", |a| a.id.as_str()) == on => None,
        Ok(_) => Some(crate::trf!(
            "l'étape « {} » est à l'équipe {}, qui travaille sur un autre compte {} que cette session : ne la fais pas, prends une autre étape ouverte",
            "the step « {} » is the team {}'s, which works on another {} account than this session: don't do it, take another open step",
            s.title,
            team.name,
            agent.label()
        )),
        Err(why) => Some(crate::trf!(
            "l'étape « {} » est à l'équipe {}, mais {why} : ne la fais pas, prends une autre étape ouverte",
            "the step « {} » is the team {}'s, but {why}: don't do it, take another open step",
            s.title,
            team.name
        )),
    }
}

/// The team's skills among those the person validated for autonomous sessions (`ready`, by
/// name), then those it lists that aren't: these are never used.
pub fn skills(team: &Team, ready: &[String]) -> (Vec<String>, Vec<String>) {
    let mut usable = Vec::new();
    let mut left = Vec::new();
    for name in &team.skills {
        match ready.iter().find(|r| r.eq_ignore_ascii_case(name.trim())) {
            Some(r) => usable.push(r.clone()),
            None => left.push(name.trim().to_string()),
        }
    }
    (usable, left)
}

/// Said to the AI that takes a step of the team: the skills to use. Empty without any, and
/// for Antigravity, whose sessions don't get Orchestra's server (`use_skill`).
pub fn skills_note(team: &Team, agent: Agent, ready: &[String]) -> String {
    let (usable, _) = skills(team, ready);
    if usable.is_empty() || agent == Agent::Antigravity {
        return String::new();
    }
    let names = usable.join(", ");
    crate::trf!(
        "\nÉquipe : cette étape est à l'équipe {}, qui travaille avec ces skills : {names}. Charge-les avec use_skill (outil d'Orchestra) avant de la faire, et suis-les.",
        "\nTeam: this step is the team {}'s, which works with these skills: {names}. Load them with use_skill (an Orchestra tool) before doing it, and follow them.",
        crate::richtext::one_line(&team.name, 60)
    )
}

/// Said to the person when a session starts on a step of the team: its skills left out,
/// because they aren't validated for autonomous sessions on this computer.
pub fn skills_left_out(team: &Team, ready: &[String]) -> Option<String> {
    let (_, left) = skills(team, ready);
    (!left.is_empty()).then(|| {
        crate::trf!(
            "L'équipe {} utilise ces skills, mais ils ne sont pas validés pour les sessions autonomes sur cet ordinateur : {}. La session travaille sans eux ; l'écran Skills permet de les valider.",
            "The team {} uses these skills, but they aren't validated for autonomous sessions on this computer: {}. The session works without them; the Skills screen lets you validate them.",
            team.name,
            left.join(", ")
        )
    })
}

/// The names of the skills validated for autonomous sessions on this computer.
pub fn ready_skills() -> Vec<String> {
    crate::skills::autonomous::ready(&crate::skills::github::store_dir())
        .into_iter()
        .map(|r| r.name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(id: &str, ais: &[(&str, &str)]) -> Team {
        Team {
            id: id.into(),
            name: id.to_uppercase(),
            members: ais
                .iter()
                .map(|(ai, account)| TeamMember {
                    ai: (*ai).into(),
                    account: (*account).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn step(team: Option<&str>) -> (Project, String) {
        let mut pr = Project::new("");
        let id = pr.add_step("A", "moi");
        pr.set_step_team(&id, team);
        (pr, id)
    }

    fn agent_seen(pr: &Project, teams: &[Team], prefer: Agent, here: &[Agent]) -> Option<Agent> {
        entrusted(Cow::Borrowed(pr), teams, prefer, here).steps[0].agent
    }

    #[test]
    fn a_step_goes_to_an_ai_of_its_team() {
        let codex = Agent::Codex.ai().key();
        let vibe = Agent::Vibe.ai().key();
        let teams = [team("dev", &[(codex, ""), (vibe, "")]), team("tests", &[])];
        let (pr, _) = step(Some("dev"));
        let claude = Agent::ClaudeCode;
        // Not in the team: its first AI that works here, else its first one.
        assert_eq!(
            agent_seen(&pr, &teams, claude, &[Agent::Vibe]),
            Some(Agent::Vibe)
        );
        assert_eq!(agent_seen(&pr, &teams, claude, &[]), Some(Agent::Codex));
        // In the team: the one asked for.
        assert_eq!(
            agent_seen(&pr, &teams, Agent::Vibe, &[Agent::Codex]),
            Some(Agent::Vibe)
        );
        // Nothing to entrust: a team without AI, no team, one the space no longer has.
        for t in [Some("tests"), None, Some("gone"), Some(crate::teams::MERGE)] {
            let (pr, _) = step(t);
            assert_eq!(agent_seen(&pr, &teams, claude, &[]), None, "{t:?}");
        }
    }

    #[test]
    fn the_ai_chosen_for_the_step_wins_over_its_team() {
        let teams = [team("dev", &[(Agent::Codex.ai().key(), "")])];
        let (mut pr, id) = step(Some("dev"));
        pr.set_step_agent(&id, Some(Agent::ClaudeCode));
        let seen = agent_seen(&pr, &teams, Agent::Codex, &[Agent::Codex]);
        assert_eq!(seen, Some(Agent::ClaudeCode));
        let none = |_: &Team| Ok(None);
        assert_eq!(
            refusal(&pr.steps[0], &teams, Agent::ClaudeCode, Some(""), none),
            None
        );
    }

    /// Another member's account isn't on this computer: this person's own choice applies. One
    /// removed from the person's own space is an error, never another account.
    #[test]
    fn an_account_missing_here_is_only_replaced_in_a_shared_space() {
        assert!(uses_named(true, true) && uses_named(true, false));
        assert!(uses_named(false, false));
        assert!(!uses_named(false, true));
        let key = Agent::ClaudeCode.ai().key();
        let t = team("dev", &[(key, "travail")]);
        assert_eq!(named_account(&t, Agent::ClaudeCode), Some("travail"));
        assert_eq!(named_account(&t, Agent::Codex), None);
        assert_eq!(
            named_account(&team("dev", &[(key, "")]), Agent::ClaudeCode),
            None
        );
    }

    #[test]
    fn a_session_leaves_the_steps_of_another_ai_or_account() {
        let teams = [team("dev", &[(Agent::ClaudeCode.ai().key(), "travail")])];
        let (pr, _) = step(Some("dev"));
        let s = &pr.steps[0];
        let work = |_: &Team| {
            Ok(Some(Account {
                id: "travail".into(),
                agent: Agent::ClaudeCode,
                name: "Travail".into(),
                home: "/nowhere".into(),
            }))
        };
        let why = refusal(s, &teams, Agent::Codex, None, work).unwrap();
        assert!(why.contains("Claude Code") && why.contains("DEV"), "{why}");
        assert_eq!(
            refusal(s, &teams, Agent::ClaudeCode, Some("travail"), work),
            None
        );
        let why = refusal(s, &teams, Agent::ClaudeCode, Some(""), work).unwrap();
        assert!(why.contains("autre compte"), "{why}");
        let gone = |_: &Team| Err("le compte n'existe plus".to_string());
        let why = refusal(s, &teams, Agent::ClaudeCode, Some(""), gone).unwrap();
        assert!(why.contains("n'existe plus"), "{why}");
        // A step of no team is anyone's.
        let (free, _) = step(None);
        assert_eq!(
            refusal(&free.steps[0], &teams, Agent::Codex, Some(""), work),
            None
        );
    }

    #[test]
    fn only_validated_skills_of_the_team_are_used() {
        let mut t = team("dev", &[]);
        t.skills = vec!["TDD".into(), "danger".into()];
        let ready = ["tdd".to_string(), "pdf".to_string()];
        assert_eq!(
            skills(&t, &ready),
            (vec!["tdd".into()], vec!["danger".into()])
        );
        let note = skills_note(&t, Agent::ClaudeCode, &ready);
        assert!(note.contains("tdd") && note.contains("use_skill"), "{note}");
        assert!(!note.contains("danger") && !note.contains("pdf"), "{note}");
        assert!(skills_note(&t, Agent::Antigravity, &ready).is_empty());
        assert!(skills_note(&t, Agent::ClaudeCode, &[]).is_empty());
        assert!(skills_left_out(&t, &ready).unwrap().contains("danger"));
        t.skills.pop();
        assert_eq!(skills_left_out(&t, &ready), None);
    }

    #[test]
    fn a_step_of_an_ai_that_cant_work_alone_is_opened_by_hand() {
        let mut dev = team("dev", &[("opencode", "")]);
        assert!(dev.set_model("opencode", "openai/gpt-6"));
        let (mut pr, _) = step(Some("dev"));
        let open = |pr: &Project, t: &Team| by_hand(&pr.steps[0], std::slice::from_ref(t));
        assert_eq!(open(&pr, &dev), Some((Agent::OpenCode, "openai/gpt-6".into())));
        // An AI of the team works alone: its session takes the step.
        dev.add_ai(Agent::ClaudeCode.ai().key());
        assert_eq!(open(&pr, &dev), None);
        // The AI chosen for the step wins.
        pr.steps[0].agent = Some(Agent::Kimi);
        assert_eq!(open(&pr, &dev), Some((Agent::Kimi, String::new())));
        pr.steps[0].agent = Some(Agent::ClaudeCode);
        assert_eq!(open(&pr, &dev), None);
    }
}
