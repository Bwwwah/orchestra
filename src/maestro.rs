//! The maestro: from the person's goal (`Project::goal`), an AI proposes a plan of steps,
//! each with how hard it looks; Orchestra then gives each step the AI and the model that
//! would do it (the cheapest able to, among the AIs plugged in here: by the calibration and
//! the real sessions' results when they tell it, `calib::Track`, else by the model's tier) and
//! what it would cost at API prices (`pricing::cost_micro` on the tokens of a typical session
//! of that difficulty). Nothing is added to the project or started without the person.

use crate::auto::Agent;
use crate::calib::{Record, Track};
use crate::catalog::{ModelInfo, Tier};
use crate::pricing::Counts;

/// The most steps a plan keeps.
pub const PLAN_MAX: usize = 12;

/// One step of a proposed plan.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanStep {
    /// « Thème : action », as the AIs write steps (`project::ai_step`).
    pub title: String,
    /// How hard the AI that planned judged it.
    pub tier: Tier,
    /// The AI that would do it (None: no AI able to work alone is plugged in here).
    pub agent: Option<Agent>,
    /// The model it would be started with (`--model`), and its name for the person; empty
    /// when the AI gives no list of models (it keeps its own default).
    pub model: String,
    pub model_label: String,
    /// Estimated cost at API prices, in micro-dollars (0: unknown, no model).
    pub cost: u64,
    /// Why this AI and model, for the person (`pick`); empty: no AI.
    pub reason: String,
}

/// The tokens of a typical autonomous session on one step of this difficulty: mostly the
/// conversation read again from the cache at each turn. A rough figure, to compare steps and
/// models before anything runs (to be replaced by the measures of real sessions).
pub fn typical(tier: Tier) -> Counts {
    match tier {
        Tier::Light => Counts {
            input: 20_000,
            output: 8_000,
            cache_write: 60_000,
            cache_read: 600_000,
        },
        Tier::Mid => Counts {
            input: 40_000,
            output: 25_000,
            cache_write: 150_000,
            cache_read: 2_500_000,
        },
        Tier::High => Counts {
            input: 80_000,
            output: 60_000,
            cache_write: 300_000,
            cache_read: 6_000_000,
        },
    }
}

/// The tier a difficulty word names, in French or English (None: none of them).
fn tier_of(word: &str) -> Option<Tier> {
    let w = word.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    match w.as_str() {
        "léger" | "leger" | "légère" | "facile" | "light" | "easy" => Some(Tier::Light),
        "intermédiaire" | "intermediaire" | "moyen" | "moyenne" | "mid" | "medium"
        | "intermediate" => Some(Tier::Mid),
        "haut de gamme" | "difficile" | "élevé" | "eleve" | "high" | "hard" | "high-end" => {
            Some(Tier::High)
        }
        _ => None,
    }
}

/// The prompt that asks for the plan: `goal`, the person's words; `have`, the open steps
/// already there, one per line.
pub fn plan_prompt(folder: &str, goal: &str, have: &str) -> String {
    let rule = crate::project::self_contained_steps();
    crate::trf!(
        "Tu es le maestro d'un projet : tu découpes l'objectif de la personne en un plan d'étapes, que des IA \
         mèneront ensuite seules, une par une, dans l'ordre. Le projet est dans le dossier « {folder} » : \
         lis-le SANS RIEN MODIFIER (README, structure, manifestes, fichiers principaux, `git log --oneline -15`) \
         pour partir de ce qui existe déjà.\n\
         L'objectif de la personne, avec ses mots :\n<<<\n{goal}\n>>>\n\
         Propose 3 à 10 étapes, dans l'ordre où les faire, qui mènent de l'état actuel à cet objectif. {rule} \
         Interdit : les étapes vagues, les tâches de routine (commit, push, fusion, publier une version) et ce qui \
         demande une décision ou un accès humain. Ne répète pas les étapes déjà là :\n{have}\n\n\
         Pour chaque étape, juge sa difficulté : « léger » (court et bien cadré : un texte, un réglage, un petit \
         correctif), « intermédiaire » (un changement borné dans quelques fichiers) ou « haut de gamme » \
         (conception, changement étendu, bug délicat, sécurité).\n\
         Réponds UNIQUEMENT par la liste, une étape par ligne au format \
         « - Thème : action à l'infinitif (fichier ou module) | difficulté ». \
         Exemple : « - Export : ajouter l'export CSV des dépenses (src/export.rs) | intermédiaire ».",
        "You are a project's maestro: you split the person's goal into a plan of steps, which AIs will then \
         carry out on their own, one by one, in order. The project is in the folder « {folder} »: read it \
         WITHOUT CHANGING ANYTHING (README, structure, manifests, main files, `git log --oneline -15`) to \
         start from what already exists.\n\
         The person's goal, in their words:\n<<<\n{goal}\n>>>\n\
         Propose 3 to 10 steps, in the order to do them, leading from the current state to this goal. {rule} \
         Not allowed: vague steps, routine chores (commit, push, merge, publish a release) and anything needing \
         a human decision or access. Don't repeat the steps already there:\n{have}\n\n\
         For each step, judge how hard it is: « light » (short and well framed: a text, a setting, a small \
         fix), « intermediate » (a bounded change in a few files) or « high-end » (design, wide change, tricky \
         bug, security).\n\
         Answer ONLY with the list, one step per line as « - Theme: action (file or module) | difficulty ». \
         Example: « - Export: add the CSV export of the spending (src/export.rs) | intermediate »."
    )
}

/// The steps of the AI's answer, in order, with their difficulty. A line without a
/// difficulty word gets the one Orchestra estimates from its words (`catalog::estimate`); a
/// line not written « Thème : action » is dropped, and so is a repeat.
pub fn parse_plan(answer: &str) -> Vec<(String, Tier)> {
    let mut out: Vec<(String, Tier)> = vec![];
    for line in crate::sync::parse_tasks(answer) {
        let (title, tier) = match line.rsplit_once('|') {
            Some((t, d)) => match tier_of(d) {
                Some(tier) => (t.trim().to_string(), Some(tier)),
                None => (line.clone(), None),
            },
            None => (line.clone(), None),
        };
        let Ok(title) = crate::project::ai_step(&title) else {
            continue;
        };
        if out.iter().any(|(t, _)| t.to_lowercase() == title.to_lowercase()) {
            continue;
        }
        let tier = tier.unwrap_or_else(|| crate::catalog::estimate(&title).tier);
        out.push((title, tier));
    }
    out.truncate(PLAN_MAX);
    out
}

/// How many results (calibration exercises and real steps together) the measures need before
/// they decide, instead of the model's tier in the catalog, whether it can do work of a
/// difficulty: a calibration gives two exercises of each.
pub const MIN_SEEN: u32 = 2;

/// The share of success from which a measured model counts as able to do work of a
/// difficulty.
pub const ABLE: f32 = 0.75;

/// The difficulty's word, in the person's language.
fn tier_word(tier: Tier) -> &'static str {
    match tier {
        Tier::Light => crate::tr!("léger", "light"),
        Tier::Mid => crate::tr!("intermédiaire", "intermediate"),
        Tier::High => crate::tr!("haut de gamme", "high-end"),
    }
}

/// One AI with one of its models (None: its own default, when it gives no list) and what is
/// known of it on the step's difficulty.
struct Candidate<'a> {
    agent: Agent,
    model: Option<&'a ModelInfo>,
    record: Record,
}

impl Candidate<'_> {
    /// Its measured success, when enough results tell it (`MIN_SEEN`).
    fn measured(&self) -> Option<f32> {
        (self.record.seen() >= MIN_SEEN)
            .then(|| self.record.success())
            .flatten()
    }

    /// Whether it can do work of `tier`: from the measures when there are enough, else from
    /// its model's tier in the catalog. An AI's default model is never assumed able.
    fn able(&self, tier: Tier) -> bool {
        match self.measured() {
            Some(s) => s >= ABLE,
            None => self.model.is_some_and(|m| m.tier >= tier),
        }
    }

    /// What it costs, to compare: an AI's default model, unknown, comes after the others.
    fn cost(&self) -> u32 {
        self.model.map_or(u32::MAX, |m| m.cost_cents)
    }

    /// « Claude Haiku (calibrage 0/2) ».
    fn name(&self) -> String {
        let model = match self.model {
            Some(m) => m.label.clone(),
            None => format!(
                "{} · {}",
                self.agent.label(),
                crate::tr!("modèle par défaut", "default model")
            ),
        };
        format!("{model} ({})", tally(&self.record))
    }
}

/// « calibrage 2/2, sessions 3/4 »: what a record rests on.
fn tally(r: &Record) -> String {
    let mut parts = vec![];
    if r.exercises > 0 {
        parts.push(crate::trf!(
            "calibrage {}/{}",
            "calibration {}/{}",
            r.passed,
            r.exercises
        ));
    }
    if r.steps > 0 {
        parts.push(crate::trf!(
            "sessions {}/{}",
            "sessions {}/{}",
            r.succeeded,
            r.steps
        ));
    }
    parts.join(", ")
}

/// The AI and model for a step of `tier`, and why: the cheapest of `lists` able to do it
/// (`Candidate::able`), the person's AI first on equal cost. A model whose measures say it
/// fails at that difficulty is left out even when its tier would do, and one whose measures
/// say it succeeds is taken even below that tier. When none is able, the catalog's choice
/// (`catalog::choose`: the most capable there is).
fn pick(
    lists: &[(Agent, Vec<ModelInfo>)],
    tier: Tier,
    track: &Track,
) -> Option<(Agent, Option<ModelInfo>, String)> {
    let mut all: Vec<Candidate> = vec![];
    for (agent, models) in lists {
        let listed: Vec<&ModelInfo> = models.iter().filter(|m| !m.needs_higher_plan).collect();
        if listed.is_empty() {
            all.push(Candidate {
                agent: *agent,
                model: None,
                record: track.record(*agent, "", tier),
            });
        }
        for m in listed {
            all.push(Candidate {
                agent: *agent,
                model: Some(m),
                record: track.record(*agent, &m.id, tier),
            });
        }
    }
    let best = all
        .iter()
        .filter(|c| c.able(tier))
        .fold(None, |best: Option<&Candidate>, c| match best {
            Some(b) if b.cost() <= c.cost() => Some(b),
            _ => Some(c),
        });
    let Some(best) = best else {
        let measured = all.iter().any(|c| c.measured().is_some());
        let (agent, model, why) = match crate::catalog::choose(lists, tier) {
            Some(c) => (c.agent, Some(c.model), c.reason),
            None => {
                let first = lists.first()?.0;
                let why = crate::tr!(
                    "aucune liste de modèles : son modèle par défaut",
                    "no list of models: its default model"
                );
                (first, None, why.to_string())
            }
        };
        let why = if measured {
            crate::trf!(
                "aucun modèle ne réussit assez en {} d'après les mesures : {}",
                "no model succeeds enough at {} work by the measures: {}",
                tier_word(tier),
                why
            )
        } else {
            why
        };
        return Some((agent, model, why));
    };
    let mut why = match best.measured() {
        Some(_) => crate::trf!(
            "le moins cher qui réussit en {} d'après les mesures ({})",
            "the cheapest that succeeds at {} work by the measures ({})",
            tier_word(tier),
            tally(&best.record)
        ),
        None => crate::trf!(
            "le moins cher des modèles {} ou plus (pas encore mesuré)",
            "the cheapest model of {} tier or above (not measured yet)",
            tier_word(tier)
        ),
    };
    // The cheaper ones the measures ruled out.
    let dropped: Vec<String> = all
        .iter()
        .filter(|c| c.cost() < best.cost() && c.measured().is_some_and(|s| s < ABLE))
        .map(|c| c.name())
        .collect();
    if !dropped.is_empty() {
        why.push_str(&crate::trf!(
            " ; écarté : {}",
            "; ruled out: {}",
            dropped.join(", ")
        ));
    }
    Some((best.agent, best.model.cloned(), why))
}

/// Give each step its AI, model and estimated cost: the cheapest model able to do work of its
/// difficulty among `lists` (the AIs plugged in here and their models, the person's first),
/// by the measures of `track` when they tell it, else by the model's tier (`pick`). An AI
/// that gives no list of models still takes the step, with its own default model, its cost
/// then unknown.
pub fn assign(
    steps: Vec<(String, Tier)>,
    lists: &[(Agent, Vec<ModelInfo>)],
    track: &Track,
) -> Vec<PlanStep> {
    steps
        .into_iter()
        .map(|(title, tier)| {
            let mut s = PlanStep {
                title,
                tier,
                agent: None,
                model: String::new(),
                model_label: String::new(),
                cost: 0,
                reason: String::new(),
            };
            if let Some((agent, model, why)) = pick(lists, tier, track) {
                s.agent = Some(agent);
                s.reason = why;
                if let Some(m) = model {
                    s.cost = crate::pricing::cost_micro(&m.id, typical(tier));
                    s.model = m.id;
                    s.model_label = m.label;
                }
            }
            s
        })
        .collect()
}

/// What the whole plan would cost (micro-dollars), and whether some step's cost is unknown.
pub fn total(plan: &[PlanStep]) -> (u64, bool) {
    (
        plan.iter().map(|s| s.cost).sum(),
        plan.iter().any(|s| s.cost == 0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calib::{Measure, Outcome, StepResult};

    fn m(id: &str) -> ModelInfo {
        let (tier, cost_cents) = crate::catalog::classify(id, "");
        ModelInfo {
            id: id.into(),
            label: id.into(),
            needs_higher_plan: false,
            tier,
            cost_cents,
        }
    }

    #[test]
    fn the_plan_keeps_its_order_and_reads_each_difficulty() {
        let answer = "Voici le plan :\n\
            - Données : créer le modèle des dépenses (src/model.rs) | intermédiaire\n\
            - Export : ajouter l'export CSV (src/export.rs) | léger\n\
            - Sécurité : chiffrer le fichier des dépenses (src/store.rs) | haut de gamme\n\
            - Interface : afficher la liste des dépenses (src/ui.rs)\n\
            - export : ajouter l'export CSV (src/export.rs) | light\n\
            - pas une étape\n";
        let plan = parse_plan(answer);
        let titles: Vec<&str> = plan.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Données : créer le modèle des dépenses (src/model.rs)",
                "Export : ajouter l'export CSV (src/export.rs)",
                "Sécurité : chiffrer le fichier des dépenses (src/store.rs)",
                "Interface : afficher la liste des dépenses (src/ui.rs)",
            ]
        );
        let tiers: Vec<Tier> = plan.iter().map(|(_, t)| *t).collect();
        // The last one has no difficulty: Orchestra's own estimate (an ordinary step).
        assert_eq!(tiers, [Tier::Mid, Tier::Light, Tier::High, Tier::Mid]);
    }

    #[test]
    fn english_difficulties_read_too() {
        let plan = parse_plan("- Export: add the CSV export (src/export.rs) | high-end");
        assert_eq!(plan, [("Export : add the CSV export (src/export.rs)".to_string(), Tier::High)]);
    }

    #[test]
    fn each_step_gets_the_cheapest_model_able_to_do_it_and_its_cost() {
        let lists = vec![
            (
                Agent::ClaudeCode,
                vec![m("claude-haiku-5-5"), m("claude-sonnet-5-5"), m("claude-opus-5-5")],
            ),
            (Agent::Codex, vec![]),
        ];
        let plan = assign(
            vec![
                ("A : un".into(), Tier::Light),
                ("B : deux".into(), Tier::Mid),
                ("C : trois".into(), Tier::High),
            ],
            &lists,
            &Track::default(),
        );
        let models: Vec<&str> = plan.iter().map(|s| s.model.as_str()).collect();
        assert_eq!(models, ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"]);
        assert!(plan.iter().all(|s| s.agent == Some(Agent::ClaudeCode)));
        // Dearer as the work gets harder, and each is what its typical session costs.
        assert!(plan[0].cost < plan[1].cost && plan[1].cost < plan[2].cost);
        assert_eq!(
            plan[1].cost,
            crate::pricing::cost_micro("claude-sonnet-5-5", typical(Tier::Mid))
        );
        assert_eq!(total(&plan), (plan.iter().map(|s| s.cost).sum(), false));
    }

    #[test]
    fn without_a_model_list_the_ai_keeps_its_default_and_the_cost_is_unknown() {
        let none = Track::default();
        let plan = assign(
            vec![("A : un".into(), Tier::Mid)],
            &[(Agent::Codex, vec![])],
            &none,
        );
        assert_eq!(plan[0].agent, Some(Agent::Codex));
        assert!(plan[0].model.is_empty());
        assert_eq!(total(&plan), (0, true));
        // No AI plugged in: nobody.
        let plan = assign(vec![("A : un".into(), Tier::Mid)], &[], &none);
        assert_eq!(plan[0].agent, None);
        assert!(plan[0].reason.is_empty());
    }

    /// One exercise of `tier` from calibration `run`.
    fn ex(run: &str, agent: Agent, model: &str, tier: Tier, passed: bool) -> Measure {
        Measure {
            at: 1,
            run: run.into(),
            agent,
            model: model.into(),
            served: String::new(),
            exercise: format!("{tier:?}"),
            version: crate::calib::exercises::VERSION,
            tier,
            outcome: if passed { Outcome::Done } else { Outcome::Blocked },
            passed,
            late: false,
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
        }
    }

    /// One step of a real session.
    fn step(agent: Agent, model: &str, tier: Tier, outcome: Outcome) -> StepResult {
        StepResult {
            at: 1,
            run: "s".into(),
            project: "p".into(),
            step: "x".into(),
            title: "A : un".into(),
            agent,
            model: model.into(),
            served: String::new(),
            tier,
            outcome,
            tests_first: None,
            retries: 0,
            review: None,
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
        }
    }

    fn claude() -> Vec<(Agent, Vec<ModelInfo>)> {
        vec![(
            Agent::ClaudeCode,
            vec![m("claude-haiku-5-5"), m("claude-sonnet-5-5"), m("claude-opus-5-5")],
        )]
    }

    #[test]
    fn a_cheaper_model_that_passed_its_exercises_takes_the_step() {
        let cal = vec![
            ex("r", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, true),
            ex("r", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, true),
        ];
        let track = Track::new(&cal, &[]);
        let plan = assign(
            vec![("A : un".into(), Tier::Mid), ("B : deux".into(), Tier::High)],
            &claude(),
            &track,
        );
        assert_eq!(plan[0].model, "claude-haiku-5-5");
        assert!(plan[0].reason.contains("2/2"), "{}", plan[0].reason);
        // Nothing measured at high-end: the catalog still decides.
        assert_eq!(plan[1].model, "claude-opus-5-5");
        assert!(plan[1].reason.contains("mesuré") || plan[1].reason.contains("measured"));
    }

    #[test]
    fn a_model_that_fails_by_the_measures_is_ruled_out_even_at_its_tier() {
        // Sonnet failed both intermediate exercises, and two real steps out of three.
        let cal = vec![
            ex("r", Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, false),
            ex("r", Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, false),
        ];
        let results = vec![
            step(Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, Outcome::Done),
            step(Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, Outcome::Blocked),
            step(Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, Outcome::Blocked),
        ];
        let track = Track::new(&cal, &results);
        let r = track.record(Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid);
        assert_eq!((r.exercises, r.passed, r.steps, r.succeeded), (2, 0, 3, 1));
        assert_eq!(r.success(), Some(0.2));
        let plan = assign(vec![("A : un".into(), Tier::Mid)], &claude(), &track);
        assert_eq!(plan[0].model, "claude-opus-5-5");
        assert!(plan[0].reason.contains("claude-sonnet-5-5"), "{}", plan[0].reason);
        assert!(plan[0].reason.contains("0/2"), "{}", plan[0].reason);
    }

    #[test]
    fn a_single_result_is_not_enough_to_overrule_the_catalog() {
        let cal = vec![ex("r", Agent::ClaudeCode, "claude-sonnet-5-5", Tier::Mid, false)];
        let plan = assign(
            vec![("A : un".into(), Tier::Mid)],
            &claude(),
            &Track::new(&cal, &[]),
        );
        assert_eq!(plan[0].model, "claude-sonnet-5-5");
    }

    #[test]
    fn only_the_latest_calibration_counts_and_interruptions_say_nothing() {
        let mut cal = vec![
            // An earlier calibration where Haiku did well: replaced by the latest one.
            ex("old", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, true),
            ex("old", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, true),
            ex("new", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, false),
        ];
        cal.push(Measure {
            outcome: Outcome::Interrupted,
            ..ex("new", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, false)
        });
        let track = Track::new(&cal, &[]);
        let r = track.record(Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid);
        assert_eq!((r.exercises, r.passed), (1, 0));
        // An earlier set of exercises doesn't count either.
        let cal = vec![Measure {
            version: crate::calib::exercises::VERSION + 1,
            ..ex("r", Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid, true)
        }];
        let r = Track::new(&cal, &[]).record(Agent::ClaudeCode, "claude-haiku-5-5", Tier::Mid);
        assert_eq!(r.seen(), 0);
        assert_eq!(r.success(), None);
    }

    #[test]
    fn an_ai_without_a_model_list_is_taken_once_its_default_model_proved_itself() {
        let lists = vec![
            (Agent::ClaudeCode, vec![m("claude-haiku-5-5"), m("claude-sonnet-5-5")]),
            (Agent::Codex, vec![]),
        ];
        let cal = vec![
            ex("r", Agent::Codex, "", Tier::High, true),
            ex("r", Agent::Codex, "", Tier::High, true),
        ];
        let plan = assign(
            vec![("A : un".into(), Tier::High), ("B : deux".into(), Tier::Mid)],
            &lists,
            &Track::new(&cal, &[]),
        );
        // No Claude model reaches high-end: Codex, which passed its high-end exercises.
        assert_eq!(plan[0].agent, Some(Agent::Codex));
        assert!(plan[0].model.is_empty());
        // At intermediate, a listed model able to do it comes first: its cost is known.
        assert_eq!(plan[1].model, "claude-sonnet-5-5");
        // Without that measure, the catalog's most capable listed model.
        let plan = assign(vec![("A : un".into(), Tier::High)], &lists, &Track::default());
        assert_eq!(plan[0].model, "claude-sonnet-5-5");
    }

    #[test]
    fn when_no_model_succeeds_enough_the_most_capable_is_kept_and_said_so() {
        let cal: Vec<Measure> = ["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"]
            .iter()
            .flat_map(|id| {
                [
                    ex("r", Agent::ClaudeCode, id, Tier::High, false),
                    ex("r", Agent::ClaudeCode, id, Tier::High, true),
                ]
            })
            .collect();
        let plan = assign(
            vec![("A : un".into(), Tier::High)],
            &claude(),
            &Track::new(&cal, &[]),
        );
        assert_eq!(plan[0].model, "claude-opus-5-5");
        assert!(
            plan[0].reason.contains("mesures") || plan[0].reason.contains("measures"),
            "{}",
            plan[0].reason
        );
    }
}
