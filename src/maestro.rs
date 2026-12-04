//! The maestro: from the person's goal (`Project::goal`), an AI proposes a plan of steps,
//! each with how hard it looks; Orchestra then gives each step the AI and the model that
//! would do it (the cheapest able to, among the AIs plugged in here, `catalog::choose`) and
//! what it would cost at API prices (`pricing::cost_micro` on the tokens of a typical session
//! of that difficulty). Nothing is added to the project or started without the person.

use crate::auto::Agent;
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

/// Give each step its AI, model and estimated cost: the cheapest model able to do work of its
/// difficulty among `lists` (the AIs plugged in here and their models, the person's first).
/// An AI that gives no list of models still takes the step, with its own default model, its
/// cost then unknown.
pub fn assign(steps: Vec<(String, Tier)>, lists: &[(Agent, Vec<ModelInfo>)]) -> Vec<PlanStep> {
    steps
        .into_iter()
        .map(|(title, tier)| {
            let mut s = PlanStep {
                title,
                tier,
                agent: lists.first().map(|(a, _)| *a),
                model: String::new(),
                model_label: String::new(),
                cost: 0,
            };
            if let Some(c) = crate::catalog::choose(lists, tier) {
                s.cost = crate::pricing::cost_micro(&c.model.id, typical(tier));
                s.agent = Some(c.agent);
                s.model = c.model.id;
                s.model_label = c.model.label;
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
        let plan = assign(vec![("A : un".into(), Tier::Mid)], &[(Agent::Codex, vec![])]);
        assert_eq!(plan[0].agent, Some(Agent::Codex));
        assert!(plan[0].model.is_empty());
        assert_eq!(total(&plan), (0, true));
        // No AI plugged in: nobody.
        let plan = assign(vec![("A : un".into(), Tier::Mid)], &[]);
        assert_eq!(plan[0].agent, None);
    }
}
