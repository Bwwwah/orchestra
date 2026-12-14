//! What a skill is for: one category each, to file the list of skills and to spot two that do
//! the same work. The well-known skills (`packs`) are filed by hand; the others by the words of
//! their name and description, on this computer, without asking an AI.

use super::packs;

/// In the order the list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Before the work: ideas, questions, plans, tasks.
    Plan,
    /// Writing the code, its bugs, its reviews.
    Code,
    Tests,
    Design,
    Security,
    /// Documents and texts.
    Writing,
    /// Getting along with the AI: handing over, learning, explaining again.
    Assist,
    /// Nothing in its words says which.
    Other,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Design => "Design",
            Category::Security => crate::tr!("Sécurité", "Security"),
            Category::Tests => "Tests",
            Category::Plan => crate::tr!("Idées et plans", "Ideas and plans"),
            Category::Code => "Code",
            Category::Assist => crate::tr!("Travail avec l'IA", "Working with the AI"),
            Category::Writing => crate::tr!("Écriture", "Writing"),
            Category::Other => crate::tr!("Autres", "Other"),
        }
    }
}

/// The category of the skill `name`, described by `description`.
pub fn of(name: &str, description: &str) -> Category {
    let name = name.trim().to_lowercase();
    match name.as_str() {
        "frontend-design" | "canvas-design" | "theme-factory" | "brand-guidelines"
        | "algorithmic-art" | "impeccable" => Category::Design,
        "security-audit" => Category::Security,
        "test-driven-development" | "tdd" | "webapp-testing" => Category::Tests,
        "doc-coauthoring" | "pdf" | "docx" | "pptx" | "writing-for-agents" => Category::Writing,
        "brainstorming" | "writing-plans" | "domain-modeling" | "grill-me" | "grilling"
        | "grill-with-docs" | "prototype" | "research" | "to-questionnaire" | "to-spec"
        | "to-tickets" | "triage" | "wayfinder" => Category::Plan,
        "ask-matt" | "handoff" | "retro" | "setup-matt-pocock-skills" | "teach" | "wait-what"
        | "wizard" => Category::Assist,
        _ if packs::find(&name).is_some() => Category::Code,
        _ => guess(&name, description),
    }
}

/// The starts of the words that tell a category, in French and in English; those of three
/// letters or less are whole words. On a tie, the first category wins: the most specific.
const WORDS: [(Category, &[&str]); 6] = [
    (
        Category::Security,
        &[
            "secur",
            "sécur",
            "vulnerab",
            "vulnérab",
            "pentest",
            "owasp",
            "threat",
            "exploit",
            "faille",
        ],
    ),
    (
        Category::Tests,
        &[
            "test",
            "tdd",
            "e2e",
            "qa",
            "playwright",
            "cypress",
            "coverage",
        ],
    ),
    (
        Category::Design,
        &[
            "design",
            "ui",
            "ux",
            "css",
            "interface",
            "frontend",
            "typograph",
            "color",
            "colour",
            "couleur",
            "layout",
            "visual",
            "visuel",
            "figma",
            "brand",
            "animation",
            "poster",
            "affiche",
        ],
    ),
    (
        Category::Writing,
        &[
            "writing",
            "écri",
            "document",
            "doc",
            "docx",
            "pdf",
            "pptx",
            "slide",
            "prose",
            "article",
            "blog",
            "rédac",
            "rédig",
            "copywriting",
            "essay",
            "email",
            "newsletter",
            "translat",
            "tradui",
            "traduct",
        ],
    ),
    (
        Category::Code,
        &[
            "debug",
            "bug",
            "review",
            "relecture",
            "refactor",
            "architect",
            "commit",
        ],
    ),
    (
        Category::Plan,
        &[
            "plan",
            "workflow",
            "ticket",
            "brainstorm",
            "triage",
            "method",
            "méthod",
        ],
    ),
];

/// A word of the name is enough, one of the description alone isn't: « Use when writing… » is
/// in skills of every kind.
fn guess(name: &str, description: &str) -> Category {
    let count = |text: &str, starts: &[&str]| {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| {
                starts
                    .iter()
                    .any(|s| word == s || (s.chars().count() > 3 && word.starts_with(s)))
            })
            .count()
    };
    let mut best = (1, Category::Other);
    for (category, starts) in WORDS {
        let score = 3 * count(name, starts) + count(description, starts);
        if score > best.0 {
            best = (score, category);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every well-known skill is filed, whatever its description, and each category has one.
    #[test]
    fn the_known_skills_are_filed_by_hand() {
        let all = packs::PACKS.iter().chain(&packs::SELECTION);
        let filed: std::collections::HashSet<Category> = all
            .flat_map(|p| p.skills)
            .map(|s| of(s.name(), ""))
            .collect();
        assert_eq!(filed.len(), 7);
        assert!(!filed.contains(&Category::Other));
        assert_eq!(of("codebase-design", "design"), Category::Code);
        assert_eq!(of("TDD", ""), Category::Tests);
        assert_eq!(of("pdf", ""), Category::Writing);
    }

    #[test]
    fn another_skill_is_filed_by_its_words() {
        for (name, description, category) in [
            ("ui-polish", "", Category::Design),
            ("lecon-tests-egui", "Charger les polices.", Category::Tests),
            (
                "gatekeeper",
                "Find vulnerabilities and other security holes before a release.",
                Category::Security,
            ),
            (
                "lettres",
                "Aide à écrire un article, puis à le traduire.",
                Category::Writing,
            ),
            ("bug-hunter", "Find why the tests fail.", Category::Code),
            // One passing word of the description isn't enough, nor the start of a short one.
            ("deploy", "Use when writing a release.", Category::Other),
            ("uikit", "", Category::Other),
            ("", "", Category::Other),
        ] {
            assert_eq!(of(name, description), category, "{name}");
        }
    }
}
