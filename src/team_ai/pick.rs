//! Which AI of a team takes a step when the team chooses by itself (`Team::auto_ai`): plain
//! rules on the step, what each AI can do and what is left of its subscription. No AI is asked.
//!
//! Each rule keeps some of the team's AIs, in this order; one that would keep none changes
//! nothing:
//! 1. the step comes with pictures: those that see them;
//! 2. those under their limits, the reserve to keep included;
//! 3. those with a model able to do work this hard;
//! 4. those with more than a little left under their limits;
//! 5. the cheapest model able to do it; on equal cost, the most left.
//!
//! Only the team's AIs that can work here are ever given (`Candidate`): none other is chosen.
//! When all those that fit are at their limit, one is still named, and the start of its session
//! refuses it with why: another one that doesn't fit is never taken instead.
//!
//! Every AI that works alone gets Orchestra's tools and the Craft apps in its session: seeing
//! pictures is the only thing that sets them apart here.

use crate::auto::Agent;
use crate::catalog::{ModelInfo, Tier};
use crate::model::Team;
use crate::project::{Project, Step, StepStatus};
use std::borrow::Cow;

/// Under this many points left before its limit, an AI is only taken when the others are no
/// better: a step would often stop on the way.
const LITTLE: f32 = 10.0;

/// An AI of the team that can work here.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub agent: Agent,
    /// The models it offers here; empty: it gives no list.
    pub models: Vec<ModelInfo>,
    /// Points left under its 5-hour limit (or its month's); None: it doesn't tell.
    pub left: Option<f32>,
    /// Its week has reached the reserve to keep, or nearly.
    pub reserve: bool,
}

/// What a step asks of the AI that takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub tier: Tier,
    /// Pictures to look at: joined by the person, or a mockup to draw, follow or compare.
    pub pictures: bool,
}

/// The AI chosen, and why in a few words, to say after its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub agent: Agent,
    pub why: String,
}

impl Pick {
    /// « Codex (tâche ordinaire : …) »
    pub fn said(&self) -> String {
        format!("{} ({})", self.agent.label(), self.why)
    }
}

/// Whether this AI sees the pictures it is given. Mistral Vibe doesn't.
fn sees_pictures(agent: Agent) -> bool {
    matches!(agent, Agent::ClaudeCode | Agent::Codex | Agent::Copilot)
}

impl Work {
    /// What step `s` of `pr` asks. `pr` is the whole project: the mockup of a sub-task is on
    /// another one. The difficulty is the one its session chooses its model with
    /// (`catalog::estimate_session`): from its title and `mission`, moved by `saving`.
    pub fn of(pr: &Project, s: &Step, mission: &str, saving: crate::model::Saving) -> Work {
        let text = format!("{} {}", mission.trim(), s.title);
        let draws = s.team_id.as_deref() == Some(crate::teams::DESIGN);
        Work {
            tier: crate::catalog::estimate(&text).with_saving(saving, false).tier,
            pictures: draws || !s.images.files.is_empty() || !pr.mockups_for(s).is_empty(),
        }
    }
}

impl Candidate {
    fn at_limit(&self) -> bool {
        self.reserve || self.left.is_some_and(|l| l < 1.0)
    }

    fn little_left(&self) -> bool {
        self.left.is_some_and(|l| l < LITTLE)
    }

    /// The most capable of its models within the plan; None: it gives no list.
    fn best(&self) -> Option<Tier> {
        self.models.iter().filter(|m| !m.needs_higher_plan).map(|m| m.tier).max()
    }
}

/// Keeps of `list` those `fits`, unless none does. True when that left only one.
fn keep(list: &mut Vec<&Candidate>, fits: impl Fn(&Candidate) -> bool) -> bool {
    let before = list.len();
    if list.iter().any(|c| fits(c)) {
        list.retain(|c| fits(c));
    }
    before > 1 && list.len() == 1
}

/// The kind of task, to begin the reason with.
fn kind(tier: Tier) -> &'static str {
    match tier {
        Tier::Light => crate::tr!("tâche courte", "short task"),
        Tier::Mid => crate::tr!("tâche ordinaire", "ordinary task"),
        Tier::High => crate::tr!("tâche délicate", "hard task"),
    }
}

/// The AI among `team`, the team's that can work here in its order, that takes `work`. None:
/// there is none.
pub fn pick(work: Work, team: &[Candidate]) -> Option<Pick> {
    let mut list: Vec<&Candidate> = team.iter().collect();
    let chosen = |c: &Candidate, why: String| {
        // Said whatever the rule that decided: the person may want another AI, or to wait.
        let blind = work.pictures && !sees_pictures(c.agent);
        let blind = if blind {
            crate::tr!(
                " ; aucune IA de l'équipe ne voit les images de cette tâche",
                "; no AI of the team sees this task's pictures"
            )
        } else {
            ""
        };
        let full = if c.at_limit() {
            crate::tr!(
                " ; elle est à sa limite d'abonnement",
                "; it is at its subscription's limit"
            )
        } else {
            ""
        };
        Some(Pick { agent: c.agent, why: format!("{why}{blind}{full}") })
    };
    if let [only] = list[..] {
        let why = crate::tr!(
            "la seule IA de l'équipe qui peut travailler ici",
            "the only AI of the team that can work here"
        );
        return chosen(only, why.into());
    }
    if work.pictures && keep(&mut list, |c| sees_pictures(c.agent)) {
        let why = crate::tr!(
            "la seule de l'équipe qui voit les images de cette tâche",
            "the only one of the team that sees this task's pictures"
        );
        return chosen(list[0], why.into());
    }
    if keep(&mut list, |c| !c.at_limit()) {
        let why = crate::tr!(
            "les autres IA qui conviennent sont à leur limite d'abonnement",
            "the other AIs that fit are at their subscription's limit"
        );
        return chosen(list[0], why.into());
    }
    let kind = kind(work.tier);
    // None able: the most capable there are. An AI without a list isn't known to be able.
    let able = list.iter().filter_map(|c| c.best()).max().map(|top| top.min(work.tier));
    if keep(&mut list, |c| able.is_none() || c.best() >= able) {
        let why = if able == Some(work.tier) {
            crate::trf!(
                "{kind} : la seule disponible avec un modèle assez capable",
                "{kind}: the only one available with a model capable enough"
            )
        } else {
            crate::trf!(
                "{kind} : le modèle le plus capable parmi les IA disponibles",
                "{kind}: the most capable model among the AIs available"
            )
        };
        return chosen(list[0], why);
    }
    if keep(&mut list, |c| !c.little_left()) {
        let why = crate::trf!(
            "{kind} : les autres sont presque à leur limite d'abonnement",
            "{kind}: the others are almost at their subscription's limit"
        );
        return chosen(list[0], why);
    }
    // The most left first: the first one wins on equal cost.
    list.sort_by(|a, b| b.left.unwrap_or(0.0).total_cmp(&a.left.unwrap_or(0.0)));
    let cost = |c: &Candidate| {
        let one = [(c.agent, c.models.clone())];
        crate::catalog::choose(&one, work.tier).map(|x| x.model.cost_cents)
    };
    let costs: Vec<Option<u32>> = list.iter().map(|c| cost(c)).collect();
    let least = costs.iter().flatten().min().copied();
    let i = costs.iter().position(|c| *c == least)?;
    if costs.iter().filter(|c| **c == least).count() == 1 {
        let why = crate::trf!(
            "{kind} : le modèle le moins cher qui convient",
            "{kind}: the cheapest model that fits"
        );
        return chosen(list[i], why);
    }
    let why = match list[i].left {
        Some(left) => crate::trf!(
            "{kind} : à prix égal, le plus de marge, {left:.0} % avant sa limite",
            "{kind}: at the same cost, the most left, {left:.0} % before its limit"
        ),
        None => crate::trf!(
            "{kind} : à prix égal, la première de l'équipe",
            "{kind}: at the same cost, the team's first"
        ),
    };
    chosen(list[i], why)
}

/// The team that chooses the AI of step `s` by itself: the person gave it none.
pub fn chooses<'t>(s: &Step, teams: &'t [Team]) -> Option<&'t Team> {
    if s.agent.is_some() || s.status == StepStatus::Done {
        return None;
    }
    super::team_of(s, teams).filter(|t| t.auto_ai)
}

/// `pr` with the steps of the teams that choose by themselves entrusted to `picks` (by step).
/// A session on the whole project keeps the steps of its AI's team, so a team's steps all go to
/// one AI: the one of `first`, the step taken first, else of the team's first step.
pub fn spread<'p>(
    pr: Cow<'p, Project>,
    teams: &[Team],
    picks: &[(String, Pick)],
    first: Option<&str>,
) -> Cow<'p, Project> {
    let of = |id: &str| picks.iter().find(|(x, _)| x == id).map(|(_, p)| p.agent);
    let team = |s: &Step| chooses(s, teams).map(|t| t.id.clone());
    let mut agents: Vec<(String, Agent)> = Vec::new();
    let lead = pr.steps.iter().filter(|s| Some(s.id.as_str()) == first);
    for s in lead.chain(&pr.steps) {
        if let (Some(t), Some(a)) = (team(s), of(&s.id))
            && !agents.iter().any(|(x, _)| *x == t)
        {
            agents.push((t, a));
        }
    }
    if agents.is_empty() {
        return pr;
    }
    let mut pr = pr.into_owned();
    for s in &mut pr.steps {
        if let Some(t) = team(s) {
            s.agent = agents.iter().find(|(x, _)| *x == t).map(|(_, a)| *a);
        }
    }
    Cow::Owned(pr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Agent::{ClaudeCode, Codex, Vibe};

    fn model(tier: Tier, cost_cents: u32) -> ModelInfo {
        ModelInfo {
            id: format!("m{cost_cents}"),
            label: "M".into(),
            needs_higher_plan: false,
            tier,
            cost_cents,
        }
    }

    /// An AI with one model of this tier and cost, and this much left.
    fn ai(agent: Agent, tier: Tier, cost: u32, left: f32) -> Candidate {
        Candidate { agent, models: vec![model(tier, cost)], left: Some(left), reserve: false }
    }

    fn work(tier: Tier) -> Work {
        Work { tier, pictures: false }
    }

    fn picked(w: Work, team: &[Candidate]) -> (Agent, String) {
        let p = pick(w, team).unwrap();
        (p.agent, p.why)
    }

    #[test]
    fn a_team_without_an_ai_here_chooses_none_and_one_alone_is_taken() {
        assert_eq!(pick(work(Tier::Mid), &[]), None);
        let (a, why) = picked(work(Tier::High), &[ai(Vibe, Tier::Light, 30, 50.0)]);
        assert_eq!(a, Vibe);
        assert!(why.starts_with("la seule IA de l'équipe"), "{why}");
    }

    #[test]
    fn a_step_with_pictures_goes_to_an_ai_that_sees_them() {
        let team = [ai(Vibe, Tier::High, 10, 90.0), ai(Codex, Tier::High, 1000, 20.0)];
        let seen = Work { pictures: true, ..work(Tier::Mid) };
        let (a, why) = picked(seen, &team);
        assert_eq!(a, Codex);
        assert!(why.contains("voit les images"), "{why}");
        assert_eq!(picked(work(Tier::Mid), &team).0, Vibe);
        // At its limit, it is still the one named: a blind one never takes its place.
        let full = [ai(Vibe, Tier::High, 10, 90.0), ai(Codex, Tier::High, 1000, 0.0)];
        let (a, why) = picked(seen, &full);
        assert_eq!(a, Codex);
        assert!(why.contains("à sa limite"), "{why}");
        // None sees them: said.
        let (a, why) = picked(seen, &team[..1]);
        assert_eq!(a, Vibe);
        assert!(why.contains("aucune IA de l'équipe ne voit"), "{why}");
    }

    #[test]
    fn an_ai_at_its_limit_or_at_its_reserve_is_left_out() {
        let good = ai(ClaudeCode, Tier::High, 2000, 40.0);
        let (a, why) = picked(work(Tier::Mid), &[ai(Codex, Tier::High, 10, 0.5), good.clone()]);
        assert_eq!(a, ClaudeCode);
        assert!(why.contains("à leur limite"), "{why}");
        let mut kept = ai(Codex, Tier::High, 10, 80.0);
        kept.reserve = true;
        assert_eq!(picked(work(Tier::Mid), &[kept.clone(), good.clone()]).0, ClaudeCode);
        // All of them: one is named, with why it can't start.
        let mut full = good;
        full.left = Some(0.0);
        let (_, why) = picked(work(Tier::Mid), &[kept, full]);
        assert!(why.contains("elle est à sa limite"), "{why}");
    }

    #[test]
    fn a_hard_step_goes_to_a_capable_ai_a_short_one_to_the_cheapest() {
        let team = [ai(Vibe, Tier::Mid, 200, 90.0), ai(ClaudeCode, Tier::High, 2000, 5.0)];
        let (a, why) = picked(work(Tier::High), &team);
        assert_eq!(a, ClaudeCode, "able, even with little left");
        assert!(why.starts_with("tâche délicate") && why.contains("assez capable"), "{why}");
        assert_eq!(picked(work(Tier::Light), &team).0, Vibe);
        // None is able: the most capable.
        let team = [ai(Vibe, Tier::Light, 30, 90.0), ai(Codex, Tier::Mid, 500, 90.0)];
        assert_eq!(picked(work(Tier::High), &team).0, Codex);
        // A model outside the plan doesn't count.
        let mut out = ai(Vibe, Tier::High, 10, 90.0);
        out.models[0].needs_higher_plan = true;
        assert_eq!(picked(work(Tier::High), &[out, team[1].clone()]).0, Codex);
    }

    #[test]
    fn an_ai_almost_at_its_limit_leaves_its_place() {
        let team = [ai(Vibe, Tier::Mid, 200, 4.0), ai(Codex, Tier::High, 1000, 60.0)];
        let (a, why) = picked(work(Tier::Mid), &team);
        assert_eq!(a, Codex);
        assert!(why.contains("presque à leur limite"), "{why}");
    }

    #[test]
    fn then_the_cheapest_and_on_equal_cost_the_most_left() {
        let team = [ai(ClaudeCode, Tier::Mid, 1000, 90.0), ai(Vibe, Tier::Mid, 200, 30.0)];
        let (a, why) = picked(work(Tier::Mid), &team);
        assert_eq!(a, Vibe);
        assert!(why.contains("le moins cher"), "{why}");
        let team = [ai(ClaudeCode, Tier::Mid, 1000, 30.0), ai(Codex, Tier::High, 1000, 62.0)];
        let (a, why) = picked(work(Tier::Mid), &team);
        assert_eq!(a, Codex);
        assert!(why.contains("62 %"), "{why}");
        // Neither tells its models nor its use: the team's order.
        let silent = |agent| Candidate { agent, models: vec![], left: None, reserve: false };
        assert_eq!(picked(work(Tier::Mid), &[silent(Codex), silent(ClaudeCode)]).0, Codex);
    }

    #[test]
    fn a_step_says_how_hard_it_is_and_whether_it_has_pictures() {
        use crate::model::Saving;
        let mut pr = Project::new("");
        for title in ["Corriger une faute", "Ajouter un bouton", "Refonte du menu"] {
            pr.add_step(title, "moi");
        }
        let of = |pr: &Project, i: usize, saving| Work::of(pr, &pr.steps[i], "", saving);
        let tiers: Vec<Tier> = (0..3).map(|i| of(&pr, i, Saving::Balanced).tier).collect();
        assert_eq!(tiers, [Tier::Light, Tier::Mid, Tier::High]);
        assert_eq!(of(&pr, 2, Saving::Economical).tier, Tier::Mid);
        assert!(!of(&pr, 1, Saving::Balanced).pictures);
        pr.steps[1].images.files.push("a.png".into());
        pr.steps[2].team_id = Some(crate::teams::DESIGN.into());
        assert!(of(&pr, 1, Saving::Balanced).pictures && of(&pr, 2, Saving::Balanced).pictures);
        // A sub-task that follows a mockup.
        let (pr, [_, dev, _]) = crate::project::compared_tests::project();
        let s = pr.steps.iter().find(|s| s.id == dev).unwrap();
        assert!(Work::of(&pr, s, "", Saving::Balanced).pictures);
    }

    /// A team written before keeps choosing as it did, and one that doesn't choose by itself
    /// stays the same text on every computer.
    #[test]
    fn a_team_only_chooses_by_itself_once_asked() {
        let read = |j: &str| serde_json::from_str::<Team>(j).unwrap();
        let old = read(r#"{"id":"dev","name":"Dev"}"#);
        assert!(!old.auto_ai);
        assert!(!serde_json::to_string(&old).unwrap().contains("auto_ai"));
        assert!(!read(r#"{"id":"dev","name":"Dev","auto_ai":"peut-être"}"#).auto_ai);
        let mut on = old;
        assert!(on.set_auto_ai(true) && !on.set_auto_ai(true));
        assert!(read(&serde_json::to_string(&on).unwrap()).auto_ai);
        // The person's own choice for a step always wins.
        let mut pr = Project::new("");
        let id = pr.add_step("A", "moi");
        pr.set_step_team(&id, Some("dev"));
        let teams = [on];
        assert!(chooses(&pr.steps[0], &teams).is_some());
        pr.set_step_agent(&id, Some(Vibe));
        assert!(chooses(&pr.steps[0], &teams).is_none());
    }

    #[test]
    fn a_teams_steps_all_go_to_the_ai_of_the_one_taken_first() {
        let team = |id: &str, auto_ai| Team { id: id.into(), auto_ai, ..Default::default() };
        let teams = [team("dev", true), team("tests", false)];
        let mut pr = Project::new("");
        let ids = ["A", "B", "C", "D"].map(|t| pr.add_step(t, "moi"));
        for (id, team) in ids.iter().zip(["dev", "dev", "dev", "tests"]) {
            pr.set_step_team(id, Some(team));
        }
        pr.set_step_agent(&ids[2], Some(ClaudeCode));
        let gives = |agent| Pick { agent, why: String::new() };
        let picks = [(ids[0].clone(), gives(Codex)), (ids[1].clone(), gives(Vibe))];
        let seen = |first| {
            let pr = spread(Cow::Borrowed(&pr), &teams, &picks, first);
            pr.steps.iter().map(|s| s.agent).collect::<Vec<_>>()
        };
        // The AI the person chose stays, and the other team isn't touched.
        assert_eq!(seen(None), [Some(Codex), Some(Codex), Some(ClaudeCode), None]);
        assert_eq!(seen(Some(&ids[1])), [Some(Vibe), Some(Vibe), Some(ClaudeCode), None]);
    }
}
