//! The skills active in a project that it would do better without, each with the reason why:
//! blocked by the security check, never used, made for something else, or doing the same work
//! as another one.
//!
//! Only a list to show, worked out on this computer: nothing is switched off from here
//! (`link::switch_off_here` does, once the person agreed).

use super::overlap::{Active, Clash, Kind};
use super::recommend;
use super::signals::{Language, Signals};
use std::path::{Path, PathBuf};

/// A skill added more recently than this isn't said to be unused: as long as the sessions are
/// read for (`sessions::MAX_AGE_DAYS`).
const NEW_SECS: u64 = crate::sessions::MAX_AGE_DAYS * 24 * 3600;

/// A skill active in the project.
#[derive(Clone, Debug)]
pub struct Candidate<'a> {
    pub skill: &'a Active,
    /// One of Orchestra's: it can be switched off. Another one only counts as doing the same
    /// work.
    pub ours: bool,
    /// When it was added, in seconds since 1970; 0: not known.
    pub added_at: u64,
    /// Its uses in the project's sessions; None: no session of the project was read.
    pub uses: Option<u32>,
    /// Its security check found a danger.
    pub danger: bool,
    /// The person chose it for a team, whose sessions don't all count in `uses`.
    pub picked: bool,
}

/// Why a skill is proposed.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Blocked,
    Unused,
    /// Made for this language, which the project doesn't have.
    Language(Language),
    /// Made for web interfaces, which the project doesn't have.
    Web,
    /// Does the same work as this one, which stays.
    Same(String),
}

impl Why {
    /// The reason, in one plain sentence.
    pub fn says(&self) -> String {
        match self {
            Why::Blocked => crate::tr!(
                "Bloqué par le contrôle de sécurité.",
                "Blocked by the security check."
            )
            .into(),
            Why::Unused => crate::trf!(
                "Jamais utilisé dans ce projet depuis {} jours.",
                "Never used in this project for {} days.",
                crate::sessions::MAX_AGE_DAYS
            ),
            Why::Language(l) => crate::trf!(
                "Fait pour {}, que ce projet n'utilise pas.",
                "Made for {}, which this project doesn't use.",
                l.label()
            ),
            Why::Web => crate::tr!(
                "Fait pour les interfaces web, et ce projet n'en a pas.",
                "Made for web interfaces, and this project has none."
            )
            .into(),
            Why::Same(other) => crate::trf!(
                "Fait le même travail que « {other} », qui reste actif.",
                "Does the same work as « {other} », which stays active."
            ),
        }
    }
}

/// A skill proposed to be switched off in the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// Its folder in Orchestra.
    pub dir: PathBuf,
    pub name: String,
    pub why: Why,
}

/// The skills to switch off among those active in a project, in their order, `now` in seconds
/// since 1970. `clashes`: the pairs an AI found, when it was asked to compare them.
pub fn propose(
    skills: &[Candidate],
    signals: &Signals,
    clashes: &[Clash],
    now: u64,
) -> Vec<Proposal> {
    let mut whys: Vec<Option<Why>> = skills.iter().map(|c| alone(c, signals, now)).collect();
    // Then the pairs, among those that stay: one of the two is enough.
    for i in 0..skills.len() {
        for j in i + 1..skills.len() {
            let (a, b) = (&skills[i], &skills[j]);
            if whys[i].is_some() || whys[j].is_some() || !same_work(a.skill, b.skill, clashes) {
                continue;
            }
            let (off, kept) = match (a.ours && !a.picked, b.ours && !b.picked) {
                (true, true) if keeps_first(a, b) => (j, i),
                (true, _) => (i, j),
                (false, true) => (j, i),
                (false, false) => continue,
            };
            whys[off] = Some(Why::Same(skills[kept].skill.name.clone()));
        }
    }
    let proposed = skills.iter().zip(whys).filter_map(|(c, why)| {
        Some(Proposal {
            dir: c.skill.paths.first()?.clone(),
            name: c.skill.name.clone(),
            why: why?,
        })
    });
    proposed.collect()
}

/// Why `c` is proposed whatever the others are.
fn alone(c: &Candidate, signals: &Signals, now: u64) -> Option<Why> {
    if !c.ours {
        return None;
    }
    if c.danger {
        return Some(Why::Blocked);
    }
    // What the person chose for a team, or what was used here, suits the project.
    if c.picked || c.uses.is_some_and(|n| n > 0) {
        return None;
    }
    let old = c.added_at > 0 && now.saturating_sub(c.added_at) >= NEW_SECS;
    if old && c.uses == Some(0) {
        return Some(Why::Unused);
    }
    names(c.skill).iter().find_map(|n| misfit(n, signals))
}

/// Of two skills that can both be switched off, whether the first is the one to keep: the more
/// used, else the one that has been there longer.
fn keeps_first(a: &Candidate, b: &Candidate) -> bool {
    let (ua, ub) = (a.uses.unwrap_or(0), b.uses.unwrap_or(0));
    ua > ub || (ua == ub && a.added_at <= b.added_at)
}

/// The names a skill goes by, in lower case: its own and those of its folders.
fn names(s: &Active) -> Vec<String> {
    let folder = |p: &PathBuf| Some(Path::file_name(p)?.to_string_lossy().to_lowercase());
    let mut out = vec![s.name.to_lowercase()];
    out.extend(s.paths.iter().filter_map(folder));
    out
}

/// Whether one of the two is enough: well-known skills that bring the same thing, or a
/// duplicate the AI found. Being of one category (`overlap::same_category`) isn't enough:
/// skills of one field often complete each other.
fn same_work(a: &Active, b: &Active, clashes: &[Clash]) -> bool {
    let said = clashes.iter().any(|c| {
        c.kind == Kind::Duplicate
            && ((c.a == a.name && c.b == b.name) || (c.a == b.name && c.b == a.name))
    });
    let known = || {
        let theirs = names(b);
        let brings = |n: &String| theirs.iter().any(|o| recommend::same_work(n, o));
        names(a).iter().any(brings)
    };
    a.meets(b) && (said || known())
}

/// What the skill `name` is made for that the project lacks. Only its name tells: a
/// description often quotes languages as examples. Nothing without code in the project: it may
/// be about to start.
pub(super) fn misfit(name: &str, s: &Signals) -> Option<Why> {
    if s.languages.is_empty() {
        return None;
    }
    let words = || name.split(|c: char| !c.is_alphanumeric());
    let mut made_for = words().filter_map(language);
    // « go » is a common word: only « go-… » is the language.
    if name.starts_with("go-") {
        return (!s.languages.contains(&Language::Go)).then_some(Why::Language(Language::Go));
    }
    if let Some(first) = made_for.next() {
        let there = s.languages.contains(&first) || made_for.any(|l| s.languages.contains(&l));
        if !there {
            return Some(Why::Language(first));
        }
    }
    let web = recommend::for_web(name) || words().any(|w| WEB.contains(&w));
    (web && !s.web).then_some(Why::Web)
}

/// The words of a name that say it is for web interfaces.
const WEB: [&str; 9] = [
    "react", "vue", "svelte", "angular", "nextjs", "tailwind", "css", "webapp", "frontend",
];

/// The language a word of a skill's name is about.
pub(super) fn language(word: &str) -> Option<Language> {
    Some(match word {
        "rust" | "cargo" => Language::Rust,
        "javascript" | "typescript" | "nodejs" => Language::JavaScript,
        "python" | "django" | "flask" | "fastapi" | "pytest" => Language::Python,
        "golang" => Language::Go,
        "swift" | "swiftui" => Language::Swift,
        "java" => Language::Java,
        "kotlin" => Language::Kotlin,
        "cpp" => Language::C,
        "csharp" | "dotnet" => Language::CSharp,
        "ruby" | "rails" => Language::Ruby,
        "php" | "laravel" | "symfony" => Language::Php,
        "dart" | "flutter" => Language::Dart,
        "elixir" => Language::Elixir,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Agent;

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 24 * 3600;

    fn skill(name: &str) -> Active {
        Active {
            name: name.into(),
            description: String::new(),
            agents: vec![Agent::ClaudeCode],
            paths: vec![PathBuf::from("/store").join(name)],
            fingerprint: String::new(),
            chosen: true,
            on_request: false,
        }
    }

    /// Orchestra's, there for a long time and used: nothing to say about it.
    fn fine(skill: &Active) -> Candidate<'_> {
        Candidate {
            skill,
            ours: true,
            added_at: NOW - 100 * DAY,
            uses: Some(3),
            danger: false,
            picked: false,
        }
    }

    fn rust() -> Signals {
        Signals {
            languages: vec![Language::Rust],
            ..Signals::default()
        }
    }

    fn whys(skills: &[Candidate], signals: &Signals, clashes: &[Clash]) -> Vec<(String, Why)> {
        let got = propose(skills, signals, clashes, NOW);
        got.into_iter().map(|p| (p.name, p.why)).collect()
    }

    #[test]
    fn a_blocked_skill_is_proposed_even_new_or_used() {
        let s = skill("pdf");
        let c = Candidate {
            danger: true,
            added_at: NOW,
            picked: true,
            ..fine(&s)
        };
        assert_eq!(
            propose(std::slice::from_ref(&c), &rust(), &[], NOW),
            [Proposal {
                dir: "/store/pdf".into(),
                name: "pdf".into(),
                why: Why::Blocked,
            }]
        );
        // An AI's own skill can't be switched off.
        assert!(whys(&[Candidate { ours: false, ..c }], &rust(), &[]).is_empty());
        assert!(whys(&[fine(&s)], &rust(), &[]).is_empty());
    }

    #[test]
    fn a_skill_unused_for_sixty_days_is_proposed_but_not_a_new_one() {
        let s = skill("pdf");
        let unused = Candidate {
            uses: Some(0),
            added_at: NOW - 60 * DAY,
            ..fine(&s)
        };
        let none = |c: Candidate| whys(&[c], &rust(), &[]).is_empty();
        assert_eq!(
            whys(std::slice::from_ref(&unused), &rust(), &[]),
            [("pdf".into(), Why::Unused)]
        );
        assert!(none(Candidate {
            added_at: NOW - 59 * DAY,
            ..unused.clone()
        }));
        // Not known: nothing is claimed.
        assert!(none(Candidate {
            added_at: 0,
            ..unused.clone()
        }));
        assert!(none(Candidate {
            uses: None,
            ..unused.clone()
        }));
        assert!(none(Candidate {
            picked: true,
            ..unused
        }));
    }

    #[test]
    fn a_skill_made_for_something_else_is_proposed() {
        let why = |name: &str, s: &Signals| {
            let skill = skill(name);
            let c = Candidate {
                uses: Some(0),
                added_at: NOW,
                ..fine(&skill)
            };
            whys(&[c], s, &[]).pop().map(|(_, why)| why)
        };
        let python = Some(Why::Language(Language::Python));
        assert_eq!(why("python-testing", &rust()), python);
        assert_eq!(why("go-style", &rust()), Some(Why::Language(Language::Go)));
        assert_eq!(why("ready-to-go", &rust()), None);
        assert_eq!(why("rust-and-python", &rust()), None);
        assert_eq!(why("webapp-testing", &rust()), Some(Why::Web));
        assert_eq!(why("react-forms", &rust()), Some(Why::Web));
        assert_eq!(why("tdd", &rust()), None);
        let web = Signals {
            web: true,
            ..rust()
        };
        assert_eq!(why("webapp-testing", &web), None);
        // A project without code yet.
        assert_eq!(why("python-testing", &Signals::default()), None);
        // Used here: it suits.
        let s = skill("python-testing");
        assert!(whys(&[fine(&s)], &rust(), &[]).is_empty());
    }

    #[test]
    fn of_two_that_do_the_same_work_the_less_used_is_proposed() {
        let (a, b) = (skill("tdd"), skill("test-driven-development"));
        let same = |other: &str| Why::Same(other.into());
        let less = Candidate {
            uses: Some(1),
            ..fine(&a)
        };
        assert_eq!(
            whys(&[less.clone(), fine(&b)], &rust(), &[]),
            [("tdd".into(), same("test-driven-development"))]
        );
        // As used: the one that was there first stays.
        let newer = Candidate {
            added_at: NOW - DAY,
            ..fine(&b)
        };
        assert_eq!(
            whys(&[fine(&a), newer], &rust(), &[]),
            [("test-driven-development".into(), same("tdd"))]
        );
        // The other is an AI's own, or a team's: it can't be the one to go.
        let theirs = Candidate {
            ours: false,
            uses: Some(0),
            ..fine(&b)
        };
        assert_eq!(whys(&[fine(&a), theirs], &rust(), &[])[0].0, "tdd");
        let team = Candidate {
            picked: true,
            ..less.clone()
        };
        assert_eq!(
            whys(&[team, fine(&b)], &rust(), &[])[0].0,
            "test-driven-development"
        );
        // The other already goes for another reason: this one stays.
        let blocked = Candidate {
            danger: true,
            ..fine(&b)
        };
        assert_eq!(
            whys(&[less.clone(), blocked], &rust(), &[]),
            [("test-driven-development".into(), Why::Blocked)]
        );
        // No AI reads both.
        let codex = Active {
            agents: vec![Agent::Codex],
            ..b.clone()
        };
        assert!(whys(&[less, fine(&codex)], &rust(), &[]).is_empty());
    }

    #[test]
    fn a_duplicate_the_ai_found_is_proposed_but_not_a_contradiction() {
        let (a, b) = (skill("notes"), skill("journal"));
        let skills = [fine(&a), fine(&b)];
        let clash = |kind| Clash {
            kind,
            a: "journal".into(),
            b: "notes".into(),
            why: String::new(),
        };
        assert!(whys(&skills, &rust(), &[]).is_empty());
        assert_eq!(
            whys(&skills, &rust(), &[clash(Kind::Duplicate)]),
            [("journal".into(), Why::Same("notes".into()))]
        );
        assert!(whys(&skills, &rust(), &[clash(Kind::Contradiction)]).is_empty());
    }
}
