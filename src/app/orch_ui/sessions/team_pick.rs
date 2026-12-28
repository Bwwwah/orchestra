//! The AIs of the teams that choose by themselves (`team_ai::pick` has the rules): what each can
//! do and has left now, and the one planned for each step.

use super::*;
use crate::model::Team;
use crate::project::Step;
use crate::team_ai::pick::{self, Candidate, Pick, Work};

/// What a team's AIs can do and have left is read from their files: kept this long.
const KEPT_MS: u64 = 5_000;

/// The AIs of a team as last read, on the accounts it works on in a project.
pub(in crate::app::orch_ui) struct Read {
    at: u64,
    project: String,
    team: Team,
    list: Vec<Candidate>,
}

impl NotesApp {
    /// The AI planned for each open step of the project `id` whose team chooses by itself, and
    /// that the person gave no AI. `only`: this step alone.
    pub(in crate::app) fn team_picks(&self, id: &str, only: Option<&str>) -> Vec<(String, Pick)> {
        let Some(pr) = self.ws.page(id).and_then(|p| p.project.as_ref()) else {
            return vec![];
        };
        let steps = pr.steps.iter().filter(|s| only.is_none_or(|x| x == s.id));
        let steps: Vec<(&Step, &Team)> =
            steps.filter_map(|s| Some((s, pick::chooses(s, &self.ws.teams)?))).collect();
        if steps.is_empty() {
            return vec![];
        }
        let Some(d) = self.queue_draft(id) else {
            return vec![];
        };
        let here = self.agents_here();
        let one = |(s, team): (&Step, &Team)| {
            let mut list = self.team_candidates(id, team, &here);
            list.retain(|c| here.contains(&c.agent));
            let work = Work::of(pr, s, &d.mission, d.saving);
            Some((s.id.clone(), pick::pick(work, &list)?))
        };
        steps.into_iter().filter_map(one).collect()
    }

    /// The AIs of `team` that can work here on the project `id`. One whose account can't be used
    /// is left out.
    fn team_candidates(&self, id: &str, team: &Team, here: &[Agent]) -> Vec<Candidate> {
        let now = crate::model::now_ms();
        let mut kept = self.orch.team_ais.borrow_mut();
        kept.retain(|r| now.saturating_sub(r.at) < KEPT_MS);
        if let Some(r) = kept.iter().find(|r| r.project == id && r.team == *team) {
            return r.list.clone();
        }
        let o = &self.ws.settings.orch;
        let candidate = |agent: Agent| {
            let account = crate::team_ai::account(agent, id, Some(team)).ok()?;
            let fig = self.agent_figures(agent, account.as_ref());
            let limit = o.week_limit_of(agent);
            Some(Candidate {
                agent,
                models: crate::catalog::available(agent),
                left: fig.five.map(|used| o.five_limit(agent) - used),
                reserve: fig.week.is_some_and(|w| crate::usage::near_reserve(w, limit, 0.0)),
            })
        };
        let ais = crate::team_ai::ais_here(team, here);
        let list: Vec<Candidate> = ais.into_iter().filter_map(candidate).collect();
        let (project, team) = (id.to_string(), team.clone());
        kept.push(Read { at: now, project, team, list: list.clone() });
        list
    }
}
