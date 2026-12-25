//! Packs of skills: a few public skills to start with, by kind of project (code, design,
//! student). A pack is only a list of GitHub folders, each fetched at its repository's latest
//! commit, pinned, and scanned like any other skill once the person asks for it. A project
//! template opens its pack in the search of the screen Skills; the skills recommended for a
//! project come from the packs and from `SELECTION`, a few well-known skills made the same way.

use super::github::Added;
use crate::templates::Template;

/// A skill of a pack: its GitHub repository and its folder there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackSkill {
    /// owner/repo.
    pub repo: &'static str,
    /// The skill's folder in the repository, `/`-separated.
    pub path: &'static str,
}

impl PackSkill {
    /// Its name: the name of its folder.
    pub fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }

    /// Who publishes it.
    pub fn author(&self) -> &'static str {
        match self.repo {
            ANTHROPIC => "Anthropic",
            SUPERPOWERS => "Jesse Vincent",
            MATT_POCOCK => "Matt Pocock",
            "cloudflare/security-audit-skill" => "Cloudflare",
            "DietrichGebert/ponytail" => "Dietrich Gebert",
            "pbakaus/impeccable" => "Paul Bakaus",
            repo => repo.split('/').next().unwrap_or(repo),
        }
    }

    /// What it does, in a few plain words: its own description is written for the AIs, at
    /// length and in English. Empty for a skill nobody described here.
    pub fn summary(&self) -> &'static str {
        match self.name() {
            "test-driven-development" => crate::tr!(
                "Écrit les tests avant le code",
                "Writes the tests before the code"
            ),
            "systematic-debugging" => crate::tr!(
                "Cherche la cause d'un bug avant de le corriger",
                "Finds a bug's cause before fixing it"
            ),
            "writing-plans" => crate::tr!(
                "Écrit un plan détaillé avant de coder",
                "Writes a detailed plan before coding"
            ),
            "verification-before-completion" => crate::tr!(
                "Vérifie le résultat avant de dire « fini »",
                "Checks the result before saying « done »"
            ),
            "requesting-code-review" => crate::tr!(
                "Fait relire le code une fois le travail fini",
                "Has the code reviewed once the work is done"
            ),
            "webapp-testing" => crate::tr!(
                "Teste une app web dans un vrai navigateur",
                "Tests a web app in a real browser"
            ),
            "frontend-design" => crate::tr!(
                "Dessine des pages web soignées et originales",
                "Designs polished, distinctive web pages"
            ),
            "canvas-design" => crate::tr!(
                "Crée des affiches et des visuels",
                "Makes posters and visuals"
            ),
            "theme-factory" => crate::tr!(
                "Habille un document avec des couleurs et des polices",
                "Dresses a document in colours and fonts"
            ),
            "brand-guidelines" => crate::tr!(
                "Applique les couleurs et polices d'Anthropic",
                "Applies Anthropic's colours and fonts"
            ),
            "algorithmic-art" => crate::tr!(
                "Crée de l'art génératif avec du code",
                "Makes generative art with code"
            ),
            "doc-coauthoring" => crate::tr!(
                "Rédige un document avec vous, étape par étape",
                "Writes a document with you, step by step"
            ),
            "pdf" => crate::tr!(
                "Lit, remplit, fusionne et crée des PDF",
                "Reads, fills in, merges and makes PDFs"
            ),
            "docx" => crate::tr!(
                "Lit et crée des documents Word",
                "Reads and makes Word documents"
            ),
            "pptx" => crate::tr!(
                "Lit et crée des présentations PowerPoint",
                "Reads and makes PowerPoint slides"
            ),
            "brainstorming" => crate::tr!(
                "Explore votre idée avec vous avant de commencer",
                "Explores your idea with you before starting"
            ),
            "security-audit" => crate::tr!(
                "Cherche les failles de sécurité du code",
                "Looks for security holes in the code"
            ),
            "ask-matt" => crate::tr!(
                "Vous dit quel skill de Matt Pocock utiliser",
                "Tells you which of Matt Pocock's skills to use"
            ),
            "code-review" => crate::tr!(
                "Relit les changements : règles du projet et demande",
                "Reviews the changes: project rules and request"
            ),
            "codebase-design" => crate::tr!(
                "Aide à bien découper le code en modules",
                "Helps split the code into good modules"
            ),
            "diagnosing-bugs" => crate::tr!(
                "Enquête sur un bug difficile ou une lenteur",
                "Investigates a hard bug or a slowdown"
            ),
            "domain-modeling" => crate::tr!(
                "Fixe le vocabulaire et les décisions du projet",
                "Settles the project's vocabulary and decisions"
            ),
            "grill-with-docs" => crate::tr!(
                "Questionne votre plan et note les décisions prises",
                "Questions your plan and writes down the decisions"
            ),
            "implement" => crate::tr!(
                "Réalise un travail déjà décrit",
                "Carries out work already described"
            ),
            "implement-spec" => crate::tr!(
                "Réalise tout un cahier des charges, tâche par tâche",
                "Carries out a whole spec, task by task"
            ),
            "improve-codebase-architecture" => crate::tr!(
                "Repère ce qui gagnerait à être réorganisé",
                "Spots what would gain from being reorganised"
            ),
            "pr" => crate::tr!(
                "Rédige la présentation d'un changement à relire",
                "Writes up a change for its reviewers"
            ),
            "prototype" => crate::tr!(
                "Fait un essai jetable pour trancher une question",
                "Makes a throwaway try to settle a question"
            ),
            "research" => crate::tr!(
                "Cherche une réponse dans les sources officielles",
                "Looks for an answer in the official sources"
            ),
            "retro" => crate::tr!(
                "Tire les leçons d'une session de travail",
                "Draws the lessons of a work session"
            ),
            "setup-matt-pocock-skills" => crate::tr!(
                "Prépare un projet pour les skills de Matt Pocock",
                "Sets a project up for Matt Pocock's skills"
            ),
            "tdd" => crate::tr!(
                "Écrit les tests avant le code",
                "Writes the tests before the code"
            ),
            "to-spec" => crate::tr!(
                "Transforme la conversation en cahier des charges",
                "Turns the conversation into a spec"
            ),
            "to-tickets" => crate::tr!("Découpe un plan en tâches", "Splits a plan into tasks"),
            "triage" => crate::tr!(
                "Trie les demandes et prépare leur réalisation",
                "Sorts the requests and gets them ready"
            ),
            "wayfinder" => crate::tr!(
                "Organise un gros chantier, décision par décision",
                "Maps out a big project, decision by decision"
            ),
            "wizard" => crate::tr!(
                "Vous guide pas à pas dans des réglages manuels",
                "Walks you through manual setup, step by step"
            ),
            "grill-me" => crate::tr!(
                "Vous questionne à fond sur votre plan",
                "Questions you thoroughly about your plan"
            ),
            "grilling" => crate::tr!(
                "Met une idée à l'épreuve par des questions",
                "Puts an idea to the test with questions"
            ),
            "handoff" => crate::tr!(
                "Résume la session pour qu'une autre IA la reprenne",
                "Sums up the session for another AI to take over"
            ),
            "teach" => crate::tr!(
                "Vous apprend un sujet, en plusieurs séances",
                "Teaches you a topic, over several sessions"
            ),
            "to-questionnaire" => crate::tr!(
                "Prépare un questionnaire à faire remplir",
                "Prepares a questionnaire for someone to fill in"
            ),
            "wait-what" => crate::tr!(
                "Réexplique plus simplement le dernier message",
                "Explains the last message again, more simply"
            ),
            "writing-for-agents" => crate::tr!(
                "Aide à écrire des consignes pour les IA",
                "Helps write instructions for AIs"
            ),
            "ponytail" => crate::tr!(
                "Pousse l'IA à écrire le moins de code possible",
                "Pushes the AI to write as little code as possible"
            ),
            "impeccable" => crate::tr!(
                "Dessine, critique et soigne des interfaces",
                "Designs, critiques and polishes interfaces"
            ),
            _ => "",
        }
    }

    /// Whether an organisation answers for it, rather than one person.
    pub fn by_organisation(&self) -> bool {
        matches!(self.author(), "Anthropic" | "Cloudflare")
    }

    /// Whether it is already among Orchestra's skills, fetched from its repository.
    pub fn is_in(&self, added: &[Added]) -> bool {
        super::catalog::Found {
            repo: self.repo.into(),
            skill: self.name().into(),
            name: self.name().into(),
            installs: 0,
        }
        .is_in(added)
    }

    /// Another skill of its name already in Orchestra, which it can't go next to.
    pub fn taken_by<'a>(&self, added: &'a [Added]) -> Option<&'a Added> {
        if self.is_in(added) {
            return None;
        }
        added.iter().find(|a| {
            a.dir
                .file_name()
                .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(self.name()))
        })
    }
}

/// A pack of skills.
#[derive(Debug)]
pub struct Pack {
    pub id: &'static str,
    /// The project templates it suits (`templates.rs`); empty: no template, chosen by hand.
    pub templates: &'static [Template],
    pub skills: &'static [PackSkill],
}

const ANTHROPIC: &str = "anthropics/skills";
const SUPERPOWERS: &str = "obra/superpowers";

const fn skill(repo: &'static str, path: &'static str) -> PackSkill {
    PackSkill { repo, path }
}

pub const PACKS: [Pack; 3] = [
    Pack {
        id: "code",
        templates: &[Template::Code],
        skills: &[
            skill(SUPERPOWERS, "skills/test-driven-development"),
            skill(SUPERPOWERS, "skills/systematic-debugging"),
            skill(SUPERPOWERS, "skills/writing-plans"),
            skill(SUPERPOWERS, "skills/verification-before-completion"),
            skill(SUPERPOWERS, "skills/requesting-code-review"),
            skill(ANTHROPIC, "skills/webapp-testing"),
        ],
    },
    Pack {
        id: "design",
        templates: &[],
        skills: &[
            skill(ANTHROPIC, "skills/frontend-design"),
            skill(ANTHROPIC, "skills/canvas-design"),
            skill(ANTHROPIC, "skills/theme-factory"),
            skill(ANTHROPIC, "skills/brand-guidelines"),
            skill(ANTHROPIC, "skills/algorithmic-art"),
        ],
    },
    Pack {
        id: "student",
        templates: &[Template::Student],
        skills: &[
            skill(ANTHROPIC, "skills/doc-coauthoring"),
            skill(ANTHROPIC, "skills/pdf"),
            skill(ANTHROPIC, "skills/docx"),
            skill(ANTHROPIC, "skills/pptx"),
            skill(SUPERPOWERS, "skills/brainstorming"),
        ],
    },
];

const MATT_POCOCK: &str = "mattpocock/skills";

/// The catalog's selection: a few well-known public skills, listed in the screen Skills
/// above the skills.sh search, each fetched, shown and scanned like a pack's on a click. Only
/// the skills themselves: ponytail's band (the bar above the prompt), hooks and other
/// commands, impeccable's hooks and subagents are left in their repositories.
pub const SELECTION: [Pack; 4] = [
    Pack {
        id: "security-audit",
        templates: &[],
        skills: &[skill(
            "cloudflare/security-audit-skill",
            "skills/security-audit",
        )],
    },
    Pack {
        id: "mattpocock",
        templates: &[],
        // Its « engineering » and « productivity » skills, those it publishes; not « misc »
        // nor « in-progress ».
        skills: &[
            skill(MATT_POCOCK, "skills/engineering/ask-matt"),
            skill(MATT_POCOCK, "skills/engineering/code-review"),
            skill(MATT_POCOCK, "skills/engineering/codebase-design"),
            skill(MATT_POCOCK, "skills/engineering/diagnosing-bugs"),
            skill(MATT_POCOCK, "skills/engineering/domain-modeling"),
            skill(MATT_POCOCK, "skills/engineering/grill-with-docs"),
            skill(MATT_POCOCK, "skills/engineering/implement"),
            skill(MATT_POCOCK, "skills/engineering/implement-spec"),
            skill(
                MATT_POCOCK,
                "skills/engineering/improve-codebase-architecture",
            ),
            skill(MATT_POCOCK, "skills/engineering/pr"),
            skill(MATT_POCOCK, "skills/engineering/prototype"),
            skill(MATT_POCOCK, "skills/engineering/research"),
            skill(MATT_POCOCK, "skills/engineering/retro"),
            skill(MATT_POCOCK, "skills/engineering/setup-matt-pocock-skills"),
            skill(MATT_POCOCK, "skills/engineering/tdd"),
            skill(MATT_POCOCK, "skills/engineering/to-spec"),
            skill(MATT_POCOCK, "skills/engineering/to-tickets"),
            skill(MATT_POCOCK, "skills/engineering/triage"),
            skill(MATT_POCOCK, "skills/engineering/wayfinder"),
            skill(MATT_POCOCK, "skills/engineering/wizard"),
            skill(MATT_POCOCK, "skills/productivity/grill-me"),
            skill(MATT_POCOCK, "skills/productivity/grilling"),
            skill(MATT_POCOCK, "skills/productivity/handoff"),
            skill(MATT_POCOCK, "skills/productivity/teach"),
            skill(MATT_POCOCK, "skills/productivity/to-questionnaire"),
            skill(MATT_POCOCK, "skills/productivity/wait-what"),
            skill(MATT_POCOCK, "skills/productivity/writing-for-agents"),
        ],
    },
    Pack {
        id: "ponytail",
        templates: &[],
        skills: &[skill("DietrichGebert/ponytail", "skills/ponytail")],
    },
    Pack {
        id: "impeccable",
        templates: &[],
        // The copy it ships for the AIs that read `.agents/skills` (Codex…): Orchestra keeps
        // one copy, linked to each AI.
        skills: &[skill("pbakaus/impeccable", ".agents/skills/impeccable")],
    },
];

/// What the skill `name` fetched from `repo` does, in a few plain words, when it is one of the
/// packs or of the selection: another skill of that name isn't it.
pub fn summary(repo: &str, name: &str) -> Option<&'static str> {
    find(&name.to_lowercase())
        .filter(|s| s.repo.eq_ignore_ascii_case(repo))
        .map(|s| s.summary())
}

/// The skill named `name` among those of the packs and of the selection.
pub fn find(name: &str) -> Option<PackSkill> {
    PACKS
        .iter()
        .chain(&SELECTION)
        .flat_map(|p| p.skills)
        .find(|s| s.name() == name)
        .copied()
}

impl Pack {
    pub fn label(&self) -> &'static str {
        match self.id {
            "code" => "Code",
            "design" => "Design",
            "security-audit" => "Security audit (Cloudflare)",
            "mattpocock" => "Matt Pocock",
            "ponytail" => "Ponytail",
            "impeccable" => "Impeccable",
            _ => crate::tr!("Étudiant", "Student"),
        }
    }

    /// The pack suggested for projects made from `template`.
    pub fn for_template(template: Template) -> Option<&'static Pack> {
        PACKS.iter().find(|p| p.templates.contains(&template))
    }

    /// The (owner/repo, folder) of `skills`, as `github::preview_folders` takes them.
    pub fn wanted(skills: &[PackSkill]) -> Vec<(String, String)> {
        skills
            .iter()
            .map(|s| (s.repo.to_string(), s.path.to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::github::{Fetched, folder_name, parse};

    fn added(repo: &str, path: &str, folder: &str) -> Added {
        Added {
            fetched: Fetched {
                name: folder.into(),
                repo: repo.into(),
                path: path.into(),
                commit: "0".repeat(40),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: std::path::PathBuf::from("/store").join(folder),
        }
    }

    /// Every skill of a pack or of the selection is a GitHub folder the fetch accepts, its name
    /// a folder name of its own, and no two skills of them all share a name.
    #[test]
    fn each_pack_names_skills_that_can_be_fetched() {
        let mut names = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for pack in PACKS.iter().chain(&SELECTION) {
            assert!(ids.insert(pack.id), "{} twice", pack.id);
            assert!(!pack.skills.is_empty() && !pack.label().is_empty());
            for s in pack.skills {
                assert!(parse(s.repo).is_ok_and(|src| src.path.is_empty()), "{s:?}");
                assert!(
                    !s.path.split('/').any(|c| c.is_empty() || c == ".."),
                    "{s:?}"
                );
                assert_eq!(folder_name(s.name()), s.name());
                assert!(names.insert(s.name()), "{} in two packs", s.name());
                let said = s.summary().chars().count();
                assert!((1..=56).contains(&said), "{}: {said}", s.name());
            }
        }
    }

    #[test]
    fn only_the_known_skill_gets_its_summary() {
        assert!(summary("mattpocock/skills", "PR").is_some());
        assert_eq!(summary("someone/else", "pr"), None);
        assert_eq!(summary("mattpocock/skills", "unknown"), None);
    }

    /// The selection holds the four skills asked for, ponytail without its band and its other
    /// commands, Matt Pocock's published skills without « misc » nor « in-progress »; none
    /// comes with a template.
    #[test]
    fn the_selection_holds_its_skills_only() {
        let ids: Vec<&str> = SELECTION.iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            ["security-audit", "mattpocock", "ponytail", "impeccable"]
        );
        assert!(SELECTION.iter().all(|p| p.templates.is_empty()));
        let skills = |id: &str| SELECTION.iter().find(|p| p.id == id).unwrap().skills;
        assert_eq!(
            skills("ponytail"),
            [skill("DietrichGebert/ponytail", "skills/ponytail")]
        );
        assert_eq!(skills("security-audit")[0].name(), "security-audit");
        assert_eq!(skills("impeccable")[0].name(), "impeccable");
        let matt = skills("mattpocock");
        assert_eq!(matt.len(), 27);
        assert!(matt.iter().all(|s| {
            s.repo == MATT_POCOCK
                && (s.path.starts_with("skills/engineering/")
                    || s.path.starts_with("skills/productivity/"))
        }));
    }

    /// The Code and Student templates each suggest their pack; Design suits no template.
    #[test]
    fn templates_suggest_their_pack() {
        assert_eq!(Pack::for_template(Template::Code).unwrap().id, "code");
        assert_eq!(Pack::for_template(Template::Student).unwrap().id, "student");
        assert!(Pack::for_template(Template::Team).is_none());
        assert!(Pack::for_template(Template::Event).is_none());
        for t in Template::ALL {
            assert!(PACKS.iter().filter(|p| p.templates.contains(&t)).count() <= 1);
        }
    }

    /// A skill in Orchestra from the same repository is known; one of the same name from
    /// elsewhere takes its place.
    #[test]
    fn a_skill_already_there_is_told_from_another_of_its_name() {
        let pack = &PACKS[2];
        let have = [
            added(ANTHROPIC, "skills/pdf", "pdf"),
            added("someone/else", "docx", "docx"),
        ];
        let docx = pack.skills.iter().find(|s| s.name() == "docx").unwrap();
        assert_eq!(docx.taken_by(&have).unwrap().fetched.repo, "someone/else");
        let pdf = pack.skills.iter().find(|s| s.name() == "pdf").unwrap();
        assert!(pdf.is_in(&have) && pdf.taken_by(&have).is_none());
        assert_eq!(
            Pack::wanted(&[*pdf]),
            [(ANTHROPIC.to_string(), "skills/pdf".to_string())]
        );
    }
}
