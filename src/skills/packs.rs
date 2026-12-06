//! Packs of skills: a few public skills to start with, by kind of project (code, design,
//! student). A pack is only a list of GitHub folders: its skills are fetched at their
//! repository's latest commit, pinned, shown with their files and scanned like any other
//! before they are added (`github::preview_folders`), then switched on one by one. Nothing
//! is fetched until the person asks for it.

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

impl Pack {
    pub fn label(&self) -> &'static str {
        match self.id {
            "code" => "Code",
            "design" => "Design",
            _ => crate::tr!("Étudiant", "Student"),
        }
    }

    /// One sentence on what it brings.
    pub fn description(&self) -> &'static str {
        match self.id {
            "code" => crate::tr!(
                "Écrire les tests d'abord, chercher la cause d'un bug, planifier, vérifier avant de dire « fini », demander une relecture, tester une app web.",
                "Write the tests first, find a bug's cause, plan, check before saying « done », ask for a review, test a web app."
            ),
            "design" => crate::tr!(
                "Des interfaces web soignées, des affiches et visuels, des thèmes de couleurs et de polices, une charte graphique, de l'art génératif.",
                "Polished web interfaces, posters and visuals, colour and font themes, brand guidelines, generative art."
            ),
            _ => crate::tr!(
                "Rédiger un document à deux avec l'IA, lire et remplir des PDF, des documents Word et des présentations, trouver des idées.",
                "Write a document together with the AI, read and fill in PDFs, Word documents and slides, find ideas."
            ),
        }
    }

    /// The pack suggested for projects made from `template`.
    pub fn for_template(template: Template) -> Option<&'static Pack> {
        PACKS.iter().find(|p| p.templates.contains(&template))
    }

    /// Its skills not yet in Orchestra, nor kept out by another skill of the same name.
    pub fn to_add(&self, added: &[Added]) -> Vec<PackSkill> {
        self.skills
            .iter()
            .filter(|s| !s.is_in(added) && s.taken_by(added).is_none())
            .copied()
            .collect()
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
            },
            description: String::new(),
            dir: std::path::PathBuf::from("/store").join(folder),
        }
    }

    /// Every skill of a pack is a GitHub folder the fetch accepts, its name a folder name of
    /// its own, and no two skills of all the packs share a name.
    #[test]
    fn each_pack_names_skills_that_can_be_fetched() {
        let mut names = std::collections::HashSet::new();
        for pack in &PACKS {
            assert!(!pack.skills.is_empty() && !pack.label().is_empty());
            assert!(!pack.description().is_empty());
            for s in pack.skills {
                assert!(parse(s.repo).is_ok_and(|src| src.path.is_empty()), "{s:?}");
                assert!(
                    !s.path.split('/').any(|c| c.is_empty() || c == ".."),
                    "{s:?}"
                );
                assert_eq!(folder_name(s.name()), s.name());
                assert!(names.insert(s.name()), "{} in two packs", s.name());
            }
        }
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

    /// What is already in Orchestra from the same repository is not fetched again; a skill of
    /// the same name from elsewhere keeps the pack's out.
    #[test]
    fn a_pack_adds_only_what_is_missing() {
        let pack = &PACKS[2];
        assert_eq!(pack.to_add(&[]).len(), pack.skills.len());
        let have = [
            added(ANTHROPIC, "skills/pdf", "pdf"),
            added("someone/else", "docx", "docx"),
        ];
        let rest: Vec<&str> = pack.to_add(&have).iter().map(|s| s.name()).collect();
        assert_eq!(rest, ["doc-coauthoring", "pptx", "brainstorming"]);
        let docx = pack.skills.iter().find(|s| s.name() == "docx").unwrap();
        assert_eq!(docx.taken_by(&have).unwrap().fetched.repo, "someone/else");
        let pdf = pack.skills.iter().find(|s| s.name() == "pdf").unwrap();
        assert!(pdf.is_in(&have) && pdf.taken_by(&have).is_none());
        assert_eq!(
            Pack::wanted(&pack.to_add(&have))[0],
            (ANTHROPIC.to_string(), "skills/doc-coauthoring".to_string())
        );
    }
}
