//! What starting the tasks chosen in « Mes tâches » does, without any drawing: which start at
//! once, which join their project's launch queue, and what each AI may still use.

use super::*;
use crate::app::orch_ui::Measure;
use crate::auto::Agent;
use std::collections::{BTreeSet, HashMap};

/// A task: its project, its step.
pub(in crate::app) type Key = (String, String);
pub(in crate::app) type Chosen = BTreeSet<Key>;
pub(in crate::app) type Plans = HashMap<Key, Plan>;

/// What a task whose turn has come would start with.
#[derive(Clone, Debug)]
pub(in crate::app) struct Plan {
    pub agent: Agent,
    /// Why its team chose this AI by itself; None: it didn't.
    pub why: Option<String>,
    /// Why it can't be started.
    pub block: Option<String>,
    /// Read for the tasks chosen only.
    pub using: Option<Using>,
}

/// Where the subscription a session would use stands.
#[derive(Clone, Debug)]
pub(in crate::app) struct Using {
    /// The AI, with the account when it isn't its usual one.
    pub name: String,
    /// What is known of what is already used.
    pub used: Measure,
    /// Started by the queue, which keeps the ceiling chosen for the project.
    pub queued: StopAt,
    /// Started on its own, which moves that ceiling over what is already used.
    pub alone: StopAt,
}

#[derive(Clone, Debug, Default)]
pub(in crate::app) struct StopAt {
    /// Where the session stops, in % of the subscription's window.
    pub at: f32,
    /// The limit that keeps it from starting now.
    pub full: Option<String>,
}

/// What a click on « Lancer les N » does.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Going {
    /// The tasks by project, in the order shown.
    pub tasks: Vec<(String, Vec<String>)>,
    /// A task alone starts on its own, without the queue.
    pub direct: bool,
    /// How many start at once, and how many wait in the queue.
    pub now: usize,
    pub queued: usize,
    /// The projects whose queue is stopped: nothing starts there before « Reprendre ».
    pub held: Vec<String>,
    /// Each AI's use, and whether it is at its limit.
    pub uses: Vec<(String, bool)>,
}

/// Whether the queue would start a task of the project at once: nothing in it, no session.
fn free(ws: &Workspace, now: &Now, project: &str) -> bool {
    let run = |r: &crate::model::RunRecord| {
        r.project == project && (r.resume_at > 0 || now.merging.contains(&r.id))
    };
    now.queue.line(project).is_none_or(|l| l.is_empty())
        && !now.sessions.iter().any(|x| x.project == project)
        && !ws.runs.iter().any(run)
}

/// What an AI has used, and where its session stops.
fn use_line(u: &Using, stop: &StopAt) -> (String, bool) {
    let (name, at) = (&u.name, stop.at);
    let said = match (&stop.full, u.used, u.used.value()) {
        (Some(why), ..) => crate::trf!("{name} : {why}", "{name}: {why}"),
        (None, _, Some(used)) => {
            let age = u.used.age().map(|a| format!(" ({a})")).unwrap_or_default();
            crate::trf!(
                "{name} : {used:.0} % utilisés{age}, arrêt à {at:.0} %",
                "{name}: {used:.0} % used{age}, stops at {at:.0} %"
            )
        }
        (None, Measure::NotYet, _) => crate::trf!(
            "{name} : pas encore utilisé, arrêt à {at:.0} %",
            "{name}: not used yet, stops at {at:.0} %"
        ),
        (None, Measure::Waiting, _) => crate::trf!(
            "{name} : mesure en cours, arrêt à {at:.0} %",
            "{name}: measuring, stops at {at:.0} %"
        ),
        (None, ..) => crate::trf!(
            "{name} : consommation inconnue, arrêt à {at:.0} %",
            "{name}: use unknown, stops at {at:.0} %"
        ),
    };
    (said, stop.full.is_some())
}

/// What starting `chosen` does now. `list`: « Prêtes à lancer ».
pub(super) fn going(
    ws: &Workspace,
    now: &Now,
    list: &[Ready],
    plans: &Plans,
    chosen: &Chosen,
) -> Going {
    let mut g = Going::default();
    let plan = |p: &str, s: &str| plans.get(&(p.to_string(), s.to_string()));
    for p in list {
        let ours = |t: &&Next| chosen.contains(&(p.id.to_string(), t.step.id.clone()));
        let ids: Vec<String> = p.tasks.iter().filter(ours).map(|t| t.step.id.clone()).collect();
        let Some(first) = ids.first() else { continue };
        let using = |s: &str| plan(p.id, s).and_then(|x| x.using.as_ref());
        if chosen.len() == 1 {
            // Another AI's session on the project may go on beside it.
            let ai = plan(p.id, first).map(|x| x.agent.label());
            let same = now.sessions.iter().any(|x| x.project == p.id && Some(x.ai.as_str()) == ai);
            g.direct = !same && using(first).is_none_or(|u| u.alone.full.is_none());
        }
        let line = now.queue.line(p.id).filter(|l| !l.is_empty());
        let full = using(first).is_some_and(|u| u.queued.full.is_some());
        if g.direct || (free(ws, now, p.id) && !full) {
            g.now += 1;
            g.queued += ids.len() - 1;
        } else {
            g.queued += ids.len();
        }
        if !g.direct && line.is_some_and(|l| l.hold.is_some()) {
            g.held.push(p.name.clone());
        }
        for u in ids.iter().filter_map(|s| using(s)) {
            let line = use_line(u, if g.direct { &u.alone } else { &u.queued });
            if !g.uses.contains(&line) {
                g.uses.push(line);
            }
        }
        g.tasks.push((p.id.to_string(), ids));
    }
    g
}

impl Going {
    /// What starts at once and what waits, in a line.
    pub fn said(&self) -> String {
        let now = match self.now {
            0 => String::new(),
            1 => crate::tr!("1 part tout de suite", "1 starts at once").to_string(),
            n => crate::trf!("{n} partent tout de suite", "{n} start at once"),
        };
        let queued = match self.queued {
            0 => String::new(),
            1 => crate::tr!("1 attend dans la file", "1 waits in the queue").to_string(),
            n => crate::trf!("{n} attendent dans la file", "{n} wait in the queue"),
        };
        let both = [now, queued].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
        both.join(", ")
    }

    /// The queues to send on by hand; None: none is stopped.
    pub fn held_line(&self) -> Option<String> {
        let names = self.held.join(", ");
        (!names.is_empty()).then(|| {
            crate::trf!(
                "File arrêtée dans {names} : rien n'y part avant « Reprendre ».",
                "Queue stopped in {names}: nothing starts there before « Resume »."
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{World, step_id};
    use super::*;
    use crate::launch_queue::Act;

    fn using(used: f32, full: Option<&str>) -> Using {
        let stop = |at| StopAt { at, full: full.map(str::to_string) };
        Using { name: "Codex".into(), used: Measure::Read(used), queued: stop(40.0), alone: stop(60.0) }
    }

    /// What starting these tasks does, all of them with Codex.
    fn go(w: &World, tasks: &[(&str, &str)], u: &Using) -> Going {
        let key = |(p, t): &(&str, &str)| (p.to_string(), step_id(&w.ws, p, t));
        let chosen: Chosen = tasks.iter().map(key).collect();
        let plan = Plan { agent: Agent::Codex, why: None, block: None, using: Some(u.clone()) };
        let plans = chosen.iter().map(|k| (k.clone(), plan.clone())).collect();
        let now = w.now();
        going(&w.ws, &now, &ready(&w.ws, "moi", &now), &plans, &chosen)
    }

    #[test]
    fn one_task_per_project_starts_at_once_the_others_wait() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "Pied"]);
        let blog = w.project("Blog", &["Article"]);
        let g = go(&w, &[(&site, "Menu"), (&site, "Pied"), (&blog, "Article")], &using(10.0, None));
        assert_eq!((g.now, g.queued, g.direct), (2, 1, false));
        assert_eq!(g.said(), "2 partent tout de suite, 1 attend dans la file");
        let of_site = g.tasks.iter().find(|(p, _)| *p == site).unwrap();
        assert_eq!(of_site.1, [step_id(&w.ws, &site, "Menu"), step_id(&w.ws, &site, "Pied")]);
        // The same subscription is said once.
        assert_eq!(g.uses, [("Codex : 10 % utilisés, arrêt à 40 %".to_string(), false)]);
    }

    #[test]
    fn a_project_at_work_or_an_ai_at_its_limit_starts_nothing_more() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "Pied", "En cours"]);
        let two = [(site.as_str(), "Menu"), (site.as_str(), "Pied")];
        let g = go(&w, &two, &using(50.0, Some("limite atteinte")));
        assert_eq!((g.now, g.queued), (0, 2));
        assert_eq!(g.uses, [("Codex : limite atteinte".to_string(), true)]);
        w.session(&site, "En cours");
        let g = go(&w, &two, &using(10.0, None));
        assert_eq!(g.said(), "2 attendent dans la file");
    }

    #[test]
    fn a_task_alone_starts_on_its_own_unless_its_ai_is_busy_or_full() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "En cours"]);
        let one = [(site.as_str(), "Menu")];
        let g = go(&w, &one, &using(10.0, None));
        assert_eq!((g.direct, g.now, g.queued), (true, 1, 0));
        assert_eq!(g.uses[0].0, "Codex : 10 % utilisés, arrêt à 60 %");
        assert!(!go(&w, &one, &using(70.0, Some("plein"))).direct);
        // Codex is at work on this project.
        w.session(&site, "En cours");
        let g = go(&w, &one, &using(10.0, None));
        assert_eq!((g.direct, g.now, g.queued), (false, 0, 1));
    }

    #[test]
    fn a_use_not_measured_is_never_said_as_zero() {
        let said = |used| use_line(&Using { used, ..using(0.0, None) }, &using(0.0, None).queued).0;
        assert_eq!(said(Measure::NotYet), "Codex : pas encore utilisé, arrêt à 40 %");
        assert_eq!(said(Measure::Waiting), "Codex : mesure en cours, arrêt à 40 %");
        assert_eq!(said(Measure::Off), "Codex : consommation inconnue, arrêt à 40 %");
        let lost = |last| Measure::Lost { last, age: 12 * 60_000 };
        assert_eq!(said(lost(None)), "Codex : consommation inconnue, arrêt à 40 %");
        assert_eq!(
            said(lost(Some(30.0))),
            "Codex : 30 % utilisés (lu il y a 12 min), arrêt à 40 %"
        );
    }

    #[test]
    fn a_stopped_queue_is_said() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "Pied", "Reste"]);
        w.queue(&site, &["Reste"]);
        w.act(&site, &Act::Pause);
        let g = go(&w, &[(&site, "Menu"), (&site, "Pied")], &using(10.0, None));
        assert_eq!((g.now, g.queued), (0, 2));
        let said = g.held_line().unwrap();
        assert!(said.contains("P Site"), "{said}");
    }
}
