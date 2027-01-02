//! A debate about a feature proposal (`Workspace::debates`): two AIs, each in a role opposed to
//! the other's, answer each other for a few rounds; a neutral arbiter then sums up what they
//! agree on, what they don't, the risks, and what it recommends. The person decides.
//!
//! The order is fixed: in each round the first role speaks, then the second (`Debate::turn`);
//! once every round is over comes the synthesis (`conclude`), then the decision (`decide`).
//!
//! A debate only ever moves forward and none is removed, so two copies written apart (the
//! window's and the file an AI wrote) are joined without a history (`merge`): the arguments of
//! both, the most advanced status, and for the rest the copy changed last. The members of a
//! team space share theirs the same way, through its server (share.rs).

use crate::model::{InboxMsg, Workspace, new_id, now_ms};
use serde::{Deserialize, Serialize};

pub mod ask;
pub mod share;
pub mod start;

/// Rounds of a new debate, and the most one can have.
pub const ROUNDS: u32 = 3;
pub const ROUNDS_MAX: u32 = 10;
/// Longest subject, then longest proposal, argument and point of a synthesis kept (characters).
const SUBJECT_MAX: usize = 300;
pub const TEXT_MAX: usize = 6000;
/// Longest role's name (characters).
pub const ROLE_MAX: usize = 60;

/// The kind of an inbox message about a debated task whose sub-tasks wait for the person.
pub const TASK_KIND: &str = "debat";

/// The kind of an inbox message about a debate whose synthesis is there: the person decides.
/// Its id says which debate (`to_decide_told`).
pub const DECIDE_KIND: &str = "debat-a-trancher";

/// The debate a message of `DECIDE_KIND` is about (its id).
pub fn to_decide_told(m: &InboxMsg) -> Option<&str> {
    m.id.strip_prefix(DECIDE_KIND)?.strip_prefix('-')
}

impl Workspace {
    /// Debate `d` waits for a decision the person can take here.
    pub fn awaits_decision(&self, d: &Debate) -> bool {
        let project = || self.page(&d.project).filter(|p| !p.trashed)?.project.as_ref();
        d.status == Status::ToDecide
            && (d.project.is_empty() || project().is_some_and(|pr| !pr.read_only))
    }

    /// Tells in the inbox each debate that waits for a decision, once: whoever wrote its
    /// synthesis, and those from before this message existed. Returns how many were told.
    pub fn tell_debates(&mut self) -> usize {
        let id = |d: &Debate| format!("{DECIDE_KIND}-{}", d.id);
        let told = |d: &Debate| {
            let id = id(d);
            self.inbox.iter().any(|m| m.id == id)
        };
        let new = |d: &&Debate| self.awaits_decision(d) && !told(d);
        let msg = |d: &Debate| {
            let synthesis = d.synthesis.as_ref();
            let advice = synthesis.map_or("", |s| s.recommendation.as_str());
            let text = crate::trf!(
                "Les deux IA ont fini de débattre : à toi de trancher.\n\n{advice}",
                "The two AIs are done debating: it is yours to decide.\n\n{advice}"
            );
            InboxMsg {
                id: id(d),
                at: synthesis.map_or(0, |s| s.at).max(d.created),
                ..InboxMsg::new(DECIDE_KIND, &d.project, &d.subject, &text)
            }
        };
        let found: Vec<InboxMsg> = self.debates.iter().filter(new).map(msg).collect();
        let n = found.len();
        for m in found {
            self.push_inbox(m);
        }
        if n > 0 {
            self.inbox.sort_by_key(|m| m.at);
        }
        n
    }
}

fn rounds() -> u32 {
    ROUNDS
}

/// One of the two roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Opens each round.
    First,
    Second,
}

impl Side {
    pub const ALL: [Side; 2] = [Side::First, Side::Second];
}

/// Where a debate stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The two roles are answering each other, or the synthesis is still to come.
    #[default]
    Debating,
    /// The synthesis is there: the person decides.
    ToDecide,
    Accepted,
    /// The proposal is given up.
    Dropped,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Debating => crate::tr!("En débat", "Under debate"),
            Status::ToDecide => crate::tr!("À trancher", "To decide"),
            Status::Accepted => crate::tr!("Acceptée", "Accepted"),
            Status::Dropped => crate::tr!("Abandonnée", "Dropped"),
        }
    }

    /// The person decided.
    pub fn settled(self) -> bool {
        self.rank() == 2
    }

    /// How far it is: a debate never goes back.
    fn rank(self) -> u8 {
        match self {
            Status::Debating => 0,
            Status::ToDecide => 1,
            Status::Accepted | Status::Dropped => 2,
        }
    }
}

/// A role and the AI that holds it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Role {
    /// The point of view it defends: « Produit et design ».
    #[serde(default)]
    pub name: String,
    /// The AI (`Ai::key`); empty: not chosen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai: String,
}

/// What a role said in a round.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Argument {
    /// From 1.
    pub round: u32,
    pub side: Side,
    /// Markdown.
    #[serde(default)]
    pub text: String,
    /// The AI that wrote it (`Ai::key`): the role's may have changed since.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ai: String,
    #[serde(default)]
    pub at: u64,
}

/// What the arbiter, who holds neither role, made of the debate: short points, then its
/// recommendation (Markdown).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Synthesis {
    pub agreements: Vec<String>,
    pub disagreements: Vec<String>,
    pub risks: Vec<String>,
    pub recommendation: String,
    /// The AI that wrote it (`Ai::key`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ai: String,
    pub at: u64,
}

/// What tells a security risk in the words of a synthesis (lowercase), in either language.
const SECURITY_WORDS: [&str; 24] = [
    "sécurité",
    "securite",
    "security",
    "faille",
    "vulnérab",
    "vulnerab",
    "mot de passe",
    "mots de passe",
    "password",
    "injection",
    "secret",
    "chiffrement",
    "encrypt",
    "fuite",
    "leak",
    "pirat",
    "hack",
    "attaque",
    "attack",
    "données personnelles",
    "personal data",
    "rgpd",
    "gdpr",
    "non autorisé",
];

impl Synthesis {
    /// What the work has to follow, in one text: the recommendation, then what is still
    /// disputed and the risks.
    pub fn outcome(&self) -> String {
        let mut text = self.recommendation.trim().to_string();
        let lists = [
            (
                crate::tr!("Désaccords à trancher :", "Disagreements to settle:"),
                &self.disagreements,
            ),
            (
                crate::tr!("Risques à couvrir :", "Risks to cover:"),
                &self.risks,
            ),
        ];
        for (title, points) in lists.into_iter().filter(|(_, p)| !p.is_empty()) {
            text.push_str(&format!("\n\n{title}"));
            for p in points {
                text.push_str(&format!("\n- {p}"));
            }
        }
        text
    }

    /// One of its risks is about security: the Security team has to look at the work.
    pub fn security_risk(&self) -> bool {
        self.risks.iter().any(|r| {
            let r = r.to_lowercase();
            SECURITY_WORDS.iter().any(|w| r.contains(w))
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Debate {
    pub id: String,
    /// The proposal debated.
    #[serde(default)]
    pub subject: String,
    /// The project's page; empty: about the whole space.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// What the subject doesn't say, given to the AIs too (Markdown): the whole question, the
    /// idea's other cells.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub details: String,
    /// The idea it comes from, whose status follows the decision (start.rs).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub idea: Option<start::Idea>,
    /// The question of the inbox it comes from (`InboxMsg::id`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub first: Role,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub second: Role,
    #[serde(default = "rounds")]
    pub rounds: u32,
    /// In the order they were said. One this version can't read is left out.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub arguments: Vec<Argument>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub synthesis: Option<Synthesis>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub status: Status,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
}

/// A text as it is kept: its secrets masked, then cut.
fn kept(text: &str) -> String {
    // Masked before it is cut: half a key would no longer be recognised.
    let text = crate::messaging::without_secrets(text.trim());
    if text.chars().count() > TEXT_MAX {
        text.chars().take(TEXT_MAX).collect::<String>() + "…"
    } else {
        text
    }
}

impl Debate {
    /// A debate on `subject` between the two usual roles, whose AIs are still to choose.
    pub fn new(subject: &str, project: &str) -> Debate {
        let role = |name: &str| Role {
            name: name.into(),
            ai: String::new(),
        };
        let now = now_ms();
        Debate {
            id: new_id(),
            subject: crate::richtext::one_line(&kept(subject), SUBJECT_MAX),
            project: project.into(),
            first: role(crate::tr!("Produit et design", "Product and design")),
            second: role(crate::tr!(
                "Développement et sécurité",
                "Development and security"
            )),
            rounds: ROUNDS,
            created: now,
            updated: now,
            ..Default::default()
        }
    }

    /// A new debate on the same proposal between two other roles, held by the same AIs.
    pub fn again(&self, first: &str, second: &str) -> Debate {
        let role = |name: &str, side: Side| Role {
            name: crate::richtext::one_line(&kept(name), ROLE_MAX),
            ai: self.role(side).ai.clone(),
        };
        Debate {
            first: role(first, Side::First),
            second: role(second, Side::Second),
            rounds: self.rounds,
            details: self.details.clone(),
            idea: self.idea.clone(),
            question: self.question.clone(),
            ..Debate::new(&self.subject, &self.project)
        }
    }

    fn set_details(&mut self, text: &str) {
        self.details = kept(text);
    }

    pub fn role(&self, side: Side) -> &Role {
        match side {
            Side::First => &self.first,
            Side::Second => &self.second,
        }
    }

    pub fn role_mut(&mut self, side: Side) -> &mut Role {
        match side {
            Side::First => &mut self.first,
            Side::Second => &mut self.second,
        }
    }

    /// An AI spoke in it, or the person decided: it can no longer be taken back.
    pub fn begun(&self) -> bool {
        self.status != Status::Debating || !self.arguments.is_empty() || self.synthesis.is_some()
    }

    /// What `side` said in `round`.
    pub fn argument(&self, round: u32, side: Side) -> Option<&Argument> {
        self.arguments
            .iter()
            .find(|a| a.round == round && a.side == side)
    }

    /// Who speaks next, and in which round; None once every round is over.
    pub fn turn(&self) -> Option<(u32, Side)> {
        // A file may say anything: a debate has at least one round, and an end.
        (1..=self.rounds.clamp(1, ROUNDS_MAX))
            .flat_map(|r| Side::ALL.map(|s| (r, s)))
            .find(|(r, s)| self.argument(*r, *s).is_none())
    }

    /// `side`, held by `ai`, says `text`. Err: it isn't its turn, or there is nothing to say.
    pub fn argue(&mut self, side: Side, text: &str, ai: &str) -> Result<(), String> {
        if self.status != Status::Debating {
            return Err(crate::tr!("Ce débat est terminé.", "This debate is over.").into());
        }
        let Some((round, next)) = self.turn() else {
            return Err(crate::tr!(
                "Tous les tours sont faits : il reste la synthèse.",
                "Every round is over: the synthesis is left."
            )
            .into());
        };
        if next != side {
            return Err(crate::trf!(
                "C'est à « {} » de répondre.",
                "It is « {} »'s turn.",
                self.role(next).name
            ));
        }
        let text = kept(text);
        if text.is_empty() {
            return Err(crate::tr!("L'argument est vide.", "The argument is empty.").into());
        }
        self.updated = now_ms();
        self.arguments.push(Argument {
            round,
            side,
            text,
            ai: ai.into(),
            at: self.updated,
        });
        Ok(())
    }

    /// The arbiter's synthesis, once every round is over: the person then decides.
    pub fn conclude(&mut self, mut synthesis: Synthesis) -> Result<(), String> {
        if self.status != Status::Debating {
            return Err(crate::tr!("Ce débat est terminé.", "This debate is over.").into());
        }
        if self.turn().is_some() {
            return Err(crate::tr!(
                "Il reste des tours avant la synthèse.",
                "There are rounds left before the synthesis."
            )
            .into());
        }
        synthesis.recommendation = kept(&synthesis.recommendation);
        if synthesis.recommendation.is_empty() {
            return Err(crate::tr!(
                "La synthèse n'a pas de recommandation.",
                "The synthesis has no recommendation."
            )
            .into());
        }
        for list in [
            &mut synthesis.agreements,
            &mut synthesis.disagreements,
            &mut synthesis.risks,
        ] {
            *list = list.iter().map(|p| kept(p)).collect();
            list.retain(|p| !p.is_empty());
        }
        self.updated = now_ms();
        synthesis.at = self.updated;
        self.synthesis = Some(synthesis);
        self.status = Status::ToDecide;
        Ok(())
    }

    /// The person accepts the proposal (once the synthesis is there), or gives it up (at any
    /// time).
    pub fn decide(&mut self, accept: bool) -> Result<(), String> {
        if self.status.settled() {
            return Err(crate::tr!(
                "Ce débat est déjà tranché.",
                "This debate is already decided."
            )
            .into());
        }
        if accept && self.status != Status::ToDecide {
            return Err(crate::tr!(
                "La synthèse n'est pas encore écrite.",
                "The synthesis isn't written yet."
            )
            .into());
        }
        self.status = if accept {
            Status::Accepted
        } else {
            Status::Dropped
        };
        self.updated = now_ms();
        Ok(())
    }

    /// Another copy of the same debate joined into this one, the same way on both sides.
    fn join(&mut self, theirs: &Debate) -> bool {
        let before = self.clone();
        for a in &theirs.arguments {
            let same = |x: &&mut Argument| x.round == a.round && x.side == a.side;
            match self.arguments.iter_mut().find(same) {
                // Said on both sides: the first one said, which the next ones answer.
                Some(mine) => {
                    if (a.at, &a.text, &a.ai) < (mine.at, &mine.text, &mine.ai) {
                        *mine = a.clone();
                    }
                }
                None => self.arguments.push(a.clone()),
            }
        }
        self.arguments.sort_by_key(|a| (a.round, a.side));
        let json = |s: &Synthesis| serde_json::to_string(s).unwrap_or_default();
        self.synthesis = match (self.synthesis.take(), theirs.synthesis.clone()) {
            (Some(a), Some(b)) if (b.at, json(&b)) < (a.at, json(&a)) => Some(b),
            (a, b) => a.or(b),
        };
        // The rest from the copy changed last; at the same time, one of them, always the same.
        let rest = |d: &Debate| {
            let words = [&d.subject, &d.project, &d.first.name, &d.first.ai];
            let more = [&d.second.name, &d.second.ai, &d.details, &d.question];
            let mut words: Vec<String> = words.into_iter().chain(more).cloned().collect();
            words.extend(d.idea.iter().flat_map(|i| [i.page.clone(), i.row.clone()]));
            (d.updated, words, d.rounds, d.status == Status::Accepted)
        };
        let later = rest(theirs) > rest(&before);
        self.created = self.created.min(theirs.created);
        if later {
            self.subject = theirs.subject.clone();
            self.project = theirs.project.clone();
            self.details = theirs.details.clone();
            self.question = theirs.question.clone();
            self.idea = theirs.idea.clone();
            self.first = theirs.first.clone();
            self.second = theirs.second.clone();
            self.rounds = theirs.rounds;
            self.updated = theirs.updated;
        }
        let (mine, other) = (self.status.rank(), theirs.status.rank());
        if other > mine || other == mine && later {
            self.status = theirs.status;
        }
        *self != before
    }
}

/// Another copy of the space's debates (the file written meanwhile by an AI) joined into ours.
/// Returns true when ours changed.
pub fn merge(ws: &mut Workspace, theirs: &Workspace) -> bool {
    let mut changed = false;
    for d in &theirs.debates {
        match ws.debates.iter_mut().find(|x| x.id == d.id) {
            Some(mine) => changed |= mine.join(d),
            None => {
                ws.debates.push(d.clone());
                changed = true;
            }
        }
    }
    if changed {
        sort(&mut ws.debates);
    }
    changed
}

/// Oldest first, the same order on every computer.
fn sort(list: &mut [Debate]) {
    list.sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn debate() -> Debate {
        let mut d = Debate::new(" Un thème clair ? ", "site");
        d.first.ai = "claude-code".into();
        d.second.ai = "codex".into();
        d
    }

    /// Every round said.
    fn argued() -> Debate {
        let mut d = debate();
        while let Some((round, side)) = d.turn() {
            d.argue(side, &format!("Tour {round}"), "codex").unwrap();
        }
        d
    }

    fn synthesis() -> Synthesis {
        Synthesis {
            agreements: vec!["Utile".into(), "  ".into()],
            risks: vec!["Deux thèmes à tenir".into()],
            recommendation: "Le faire.".into(),
            ..Default::default()
        }
    }

    fn space(list: &[&Debate]) -> Workspace {
        Workspace {
            debates: list.iter().map(|d| (*d).clone()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_new_debate_opposes_the_two_usual_roles_in_three_rounds() {
        let d = debate();
        assert_eq!(
            (d.subject.as_str(), d.project.as_str()),
            ("Un thème clair ?", "site")
        );
        assert_eq!(d.role(Side::First).name, "Produit et design");
        assert_eq!(d.role(Side::Second).name, "Développement et sécurité");
        assert_eq!((d.rounds, d.status), (3, Status::Debating));
        assert_eq!(d.turn(), Some((1, Side::First)));
        assert!(!d.id.is_empty() && d.created > 0);
    }

    #[test]
    fn the_roles_answer_in_turn_then_comes_the_synthesis_then_the_decision() {
        let mut d = debate();
        assert!(
            d.argue(Side::Second, "Non", "codex").is_err(),
            "not its turn"
        );
        assert!(
            d.argue(Side::First, " \n", "codex").is_err(),
            "nothing said"
        );
        d.argue(Side::First, "Oui", "claude-code").unwrap();
        assert_eq!(d.turn(), Some((1, Side::Second)));
        d.argue(Side::Second, "Non", "codex").unwrap();
        assert_eq!(d.turn(), Some((2, Side::First)));
        assert_eq!(d.argument(1, Side::Second).unwrap().text, "Non");
        assert!(d.conclude(synthesis()).is_err(), "rounds are left");
        assert!(d.decide(true).is_err(), "no synthesis yet");

        let mut d = argued();
        assert_eq!((d.arguments.len(), d.turn()), (6, None));
        assert!(d.argue(Side::First, "Encore", "codex").is_err());
        assert!(
            d.conclude(Synthesis::default()).is_err(),
            "no recommendation"
        );
        d.conclude(synthesis()).unwrap();
        assert_eq!(d.status, Status::ToDecide);
        assert_eq!(d.synthesis.as_ref().unwrap().agreements, ["Utile"]);
        d.decide(true).unwrap();
        assert!(d.status.settled());
        assert!(d.decide(false).is_err(), "decided once");
        // Given up before the end.
        let mut d = debate();
        d.decide(false).unwrap();
        assert_eq!(d.status, Status::Dropped);
        assert!(d.argue(Side::First, "Oui", "codex").is_err());
    }

    #[test]
    fn a_debate_starts_again_with_other_roles_and_leaves_the_first_as_it_is() {
        let mut d = argued();
        d.decide(false).unwrap();
        let again = d.again(" Client ", "Exploitation");
        assert_ne!(again.id, d.id);
        assert_eq!(
            (&again.subject, &again.project, again.rounds),
            (&d.subject, &d.project, d.rounds)
        );
        assert_eq!(
            (again.first.name.as_str(), again.first.ai.as_str()),
            ("Client", "claude-code")
        );
        assert_eq!(again.second.name, "Exploitation");
        assert_eq!(
            (again.status, again.turn()),
            (Status::Debating, Some((1, Side::First)))
        );
        assert!(again.arguments.is_empty() && again.synthesis.is_none());
    }

    #[test]
    fn secrets_are_masked_and_long_texts_cut() {
        // Made up, put together here so that no scan of the code takes it for a real one.
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let mut d = Debate::new(&format!("Clé {key}"), "");
        d.argue(Side::First, &format!("Avec {key}"), "codex")
            .unwrap();
        d.argue(Side::Second, &"mot ".repeat(3000), "codex")
            .unwrap();
        d.rounds = 1;
        d.conclude(Synthesis {
            risks: vec![key.clone()],
            recommendation: format!("Changer {key}"),
            ..Default::default()
        })
        .unwrap();
        assert!(!serde_json::to_string(&d).unwrap().contains(&key));
        assert_eq!(d.arguments[1].text.chars().count(), TEXT_MAX + 1);
    }

    #[test]
    fn a_synthesis_says_what_to_follow_and_whether_security_is_at_stake() {
        let mut s = Synthesis {
            risks: vec!["Deux thèmes à tenir".into()],
            recommendation: "Le faire.".into(),
            ..Default::default()
        };
        assert_eq!(
            s.outcome(),
            "Le faire.\n\nRisques à couvrir :\n- Deux thèmes à tenir"
        );
        assert!(!s.security_risk());
        s.disagreements = vec!["Le délai".into()];
        s.risks.clear();
        assert_eq!(
            s.outcome(),
            "Le faire.\n\nDésaccords à trancher :\n- Le délai"
        );
        for risk in [
            "Une faille dans l'envoi",
            "Fuite de Données Personnelles",
            "A password in clear",
        ] {
            s.risks = vec!["Lent".into(), risk.into()];
            assert!(s.security_risk(), "{risk}");
        }
    }

    #[test]
    fn a_debate_is_kept_and_read_back_whole() {
        let mut d = argued();
        d.conclude(synthesis()).unwrap();
        let text = serde_json::to_string(&space(&[&d])).unwrap();
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back.debates, [d]);
        // Written names are final.
        for name in [
            r#""first":{"name":"Produit et design","ai":"claude-code"}"#,
            r#""round":1,"side":"first""#,
            r#""status":"to_decide""#,
            r#""disagreements":[]"#,
        ] {
            assert!(text.contains(name), "{name} in {text}");
        }
    }

    #[test]
    fn an_old_or_a_newer_file_still_reads() {
        let ws: Workspace = serde_json::from_str(r#"{"pages":[]}"#).unwrap();
        assert!(ws.debates.is_empty());
        assert!(!serde_json::to_string(&ws).unwrap().contains("debates"));
        // What this version doesn't know takes its default, or is left out alone.
        let ws: Workspace = serde_json::from_str(
            r#"{"debates":[
                {"id":"a","status":"on_hold","first":7,"synthesis":[1],
                 "arguments":[{"round":1,"side":"third"},{"round":1,"side":"first"}]},
                {"subject":"sans id"}]}"#,
        )
        .unwrap();
        assert_eq!(ws.debates.len(), 1);
        let d = &ws.debates[0];
        assert_eq!(
            (d.rounds, d.status, d.arguments.len()),
            (3, Status::Debating, 1)
        );
        assert_eq!((&d.first, &d.synthesis), (&Role::default(), &None));
        assert_eq!(d.turn(), Some((1, Side::Second)));
        // A number of rounds that makes no sense still ends.
        for (rounds, turns) in [(0, 2), (u32::MAX, 2 * ROUNDS_MAX)] {
            let mut d = Debate { rounds, ..debate() };
            let mut n = 0;
            while let Some((_, side)) = d.turn() {
                d.argue(side, "x", "codex").unwrap();
                n += 1;
            }
            assert_eq!(n, turns);
        }
    }

    #[test]
    fn two_copies_give_the_same_debate_whichever_joins_the_other() {
        let mut base = debate();
        base.updated = 10;
        // One goes on to the end; the other, changed later, only said the first argument.
        let mut done = Debate {
            arguments: argued().arguments,
            ..base.clone()
        };
        done.conclude(synthesis()).unwrap();
        done.updated = 20;
        for (i, a) in done.arguments.iter_mut().enumerate() {
            a.at = 11 + i as u64;
        }
        let mut late = base.clone();
        late.argue(Side::First, "Dit après", "codex").unwrap();
        late.arguments[0].at = 25;
        late.second.name = "Sécurité".into();
        late.updated = 30;
        let other = Debate {
            created: base.created + 1,
            ..Debate::new("Autre", "")
        };

        let (mut a, mut b) = (space(&[&done]), space(&[&other, &late]));
        let (a0, b0) = (a.clone(), b.clone());
        assert!(merge(&mut a, &b0));
        assert!(merge(&mut b, &a0));
        assert_eq!(a.debates, b.debates);
        let d = &a.debates[0];
        assert_eq!(
            (d.arguments.len(), d.arguments[0].text.as_str()),
            (6, "Tour 1")
        );
        // It doesn't go back, and what was changed last stays.
        assert_eq!(d.status, Status::ToDecide);
        assert!(d.synthesis.is_some());
        assert_eq!((d.second.name.as_str(), d.updated), ("Sécurité", 30));
        assert_eq!(a.debates[1].subject, "Autre");
        // Again: nothing new.
        assert!(!merge(&mut a, &b));
        assert!(!merge(&mut a, &Workspace::default()));
    }

    #[test]
    fn where_a_debate_comes_from_is_the_same_on_both_sides() {
        for (a_at, b_at, details) in [(20, 10, "a"), (10, 20, "b"), (10, 10, "b")] {
            let base = debate();
            let with = |text: &str, updated, created| Debate {
                details: text.into(),
                question: text.into(),
                idea: Some(start::Idea {
                    page: text.into(),
                    row: text.into(),
                }),
                updated,
                created,
                ..base.clone()
            };
            let (a, b) = (with("a", a_at, 5), with("b", b_at, 6));
            let (mut ab, mut ba) = (a.clone(), b.clone());
            ab.join(&b);
            ba.join(&a);
            assert_eq!(ab, ba);
            assert_eq!((ab.details.as_str(), ab.created), (details, 5));
        }
    }

    #[test]
    fn two_opposite_decisions_leave_the_last_one_on_both_sides() {
        let mut base = argued();
        base.conclude(synthesis()).unwrap();
        for (yes_at, no_at, kept) in [
            (50, 60, Status::Dropped),
            (60, 50, Status::Accepted),
            (50, 50, Status::Accepted),
        ] {
            let (mut yes, mut no) = (base.clone(), base.clone());
            yes.decide(true).unwrap();
            no.decide(false).unwrap();
            (yes.updated, no.updated) = (yes_at, no_at);
            let (mut a, mut b) = (yes.clone(), no.clone());
            a.join(&no);
            b.join(&yes);
            assert_eq!(a, b);
            assert_eq!(a.status, kept);
        }
    }
}
