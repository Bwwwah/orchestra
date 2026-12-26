//! The Tests team compares the screen made with the mockup chosen in its group: its session is
//! told to (`note`), takes pictures of the screen at the widths drawn, then hands them over with
//! the differences it found, with the MCP tool `compare_mockup`. Orchestra checks everything
//! (`check`) and keeps the pictures in the folder of the space (`keep`), never in the repository;
//! what was found goes with the sub-task (`project::Comparison`).
//!
//! A difference to fix sends the work back, by `teams::send_back_by_ai` and its limit. A screen
//! that couldn't be seen is said so: it is never taken for one that matches.

use crate::auto::Agent;
use crate::mockups::WORK_DIR;
use crate::project::{Comparison, GAP_MAX, GAPS_MAX, Gap, Project, Step, Verdict};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// What the AI gives to `compare_mockup`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Given {
    /// The pictures of the screen, on a computer and narrow.
    #[serde(default)]
    pub wide: String,
    #[serde(default)]
    pub narrow: String,
    /// Why one of them is missing.
    #[serde(default)]
    pub missing: String,
    /// Always given, even empty: no difference is something the AI says.
    pub gaps: Vec<GivenGap>,
}

/// Its two fields are needed: a difference left without a ruling isn't accepted unseen.
#[derive(Clone, Debug, Deserialize)]
pub struct GivenGap {
    pub what: String,
    pub fix: bool,
}

/// The pictures accepted: on a computer, and narrow.
pub type Pictures = [Option<Vec<u8>>; 2];

/// The picture at `path`: in the session's folder `root`, or taken by `take_screenshot`.
fn taken(root: &Path, path: &str) -> Result<Vec<u8>, String> {
    let shots = crate::screen::shots_dir();
    let given = Path::new(path.trim());
    let real = std::fs::canonicalize(&shots);
    let shot = given.starts_with(&shots) || real.is_ok_and(|real| given.starts_with(real));
    crate::mockups::picture(if shot { &shots } else { root }, path)
}

/// What the session found for the mockup of `design`, its texts cleaned, and its pictures read.
/// Err: what is wrong, said to the AI; nothing is kept then.
pub fn check(root: &Path, design: &str, given: &Given) -> Result<(Comparison, Pictures), String> {
    let one = |what: &str, path: &str| -> Result<Option<Vec<u8>>, String> {
        if path.trim().is_empty() {
            return Ok(None);
        }
        taken(root, path).map(Some).map_err(|e| format!("`{what}`: {e}"))
    };
    let pictures = [one("wide", &given.wide)?, one("narrow", &given.narrow)?];
    let [wide, narrow] = pictures.each_ref().map(Option::is_some);
    if wide && pictures[0] == pictures[1] {
        return Err("`wide` and `narrow` are the same picture: take one at each width, or say in `missing` why you can't".into());
    }
    let missing = if wide && narrow {
        String::new()
    } else {
        crate::mockups::line("`missing` (why there is no picture at one of the widths)", &given.missing, GAP_MAX)?
    };
    if given.gaps.len() > GAPS_MAX {
        return Err(format!("`gaps`: {GAPS_MAX} at most, keep those that matter"));
    }
    if !wide && !narrow && !given.gaps.is_empty() {
        return Err("`gaps` without any picture: only say what you saw on the screen".into());
    }
    let gap = |g: &GivenGap| -> Result<Gap, String> {
        Ok(Gap { what: crate::mockups::line("`what`", &g.what, GAP_MAX)?, fix: g.fix })
    };
    let found = Comparison {
        design: design.into(),
        at: crate::model::now_ms(),
        on: crate::store::computer_id(),
        wide,
        narrow,
        missing,
        gaps: given.gaps.iter().map(gap).collect::<Result<_, _>>()?,
    };
    Ok((found, pictures))
}

/// The folder of the pictures compared with the mockup of `design` at sub-task `step`, in the
/// current space's folder.
fn dir(project: &str, step: &str, design: &str) -> PathBuf {
    let safe = crate::store::safe_name;
    let space = crate::space::dir_of(&crate::store::space_id());
    space.join("compared").join(safe(project)).join(safe(step)).join(safe(design))
}

const NAMES: [&str; 2] = ["wide.png", "narrow.png"];

/// Keeps the pictures of `c`, found at sub-task `step`. Those of an earlier comparison stay
/// until `forget_older`, once the workspace says what replaces them.
pub fn keep(project: &str, step: &str, c: &Comparison, pictures: &Pictures) -> std::io::Result<()> {
    let folder = dir(project, step, &c.design).join(c.at.to_string());
    std::fs::create_dir_all(&folder)?;
    for (name, png) in NAMES.iter().zip(pictures) {
        if let Some(png) = png {
            std::fs::write(folder.join(name), png)?;
        }
    }
    Ok(())
}

/// Removes the pictures of the comparisons that `c` replaced.
pub fn forget_older(project: &str, step: &str, c: &Comparison) {
    let last = c.at.to_string();
    for e in std::fs::read_dir(dir(project, step, &c.design)).into_iter().flatten().flatten() {
        if e.file_name().to_str() != Some(&last) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The pictures of `c`, found at sub-task `step`, on a computer and narrow. None: not taken, or
/// on another computer.
pub fn pictures(project: &str, step: &str, c: &Comparison) -> [Option<PathBuf>; 2] {
    let here = c.on == crate::store::computer_id();
    let folder = dir(project, step, &c.design).join(c.at.to_string());
    let [wide, narrow] = NAMES.map(|name| folder.join(name));
    [(here && c.wide).then_some(wide), (here && c.narrow).then_some(narrow)]
}

/// Why sub-task `s` of the Tests team isn't finished yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The screen wasn't compared with a mockup of its group.
    ToCompare,
    /// This many differences are to fix.
    ToFix(usize),
}

pub fn left(pr: &Project, s: &Step) -> Option<Left> {
    pr.to_compare(s).into_iter().find_map(|design| {
        let Some(c) = s.compared.iter().find(|c| c.design == design.id) else {
            return Some(Left::ToCompare);
        };
        match c.verdict() {
            Verdict::ToFix(n) => Some(Left::ToFix(n)),
            // Not seen: said before the merge, the person decides.
            Verdict::Unseen | Verdict::Partly(_) | Verdict::Seen(_) => None,
        }
    })
}

/// Said to the AI that takes sub-task `s` of the Tests team in its copy `root`: how to compare
/// the screen with the mockup it was just given (`mockups::hand_over`). Empty without a mockup,
/// and for Antigravity, whose sessions don't get Orchestra's server (`compare_mockup`).
pub fn note(pr: &Project, s: &Step, agent: Agent, root: Option<&Path>) -> String {
    let designs = pr.to_compare(s);
    if designs.is_empty() || agent == Agent::Antigravity {
        return String::new();
    }
    let widths = designs.iter().find_map(|x| x.picked()?.sheet.as_ref()).map(|s| &s.widths);
    let widths = match widths {
        Some(w) => crate::trf!("{} px puis {} px", "{} px then {} px", w.wide, w.narrow),
        None => crate::tr!("la largeur d'un ordinateur puis en étroit", "a computer's width then narrow").to_string(),
    };
    let how = if root.is_some_and(crate::test_copy::is_orchestra) {
        // Its pictures go where Git ignores them.
        if let Some(root) = root {
            let _ = crate::mockups::work_folder(root);
        }
        crate::trf!(
            "lance l'Orchestra de ta copie avec ORCHESTRA_SHOT=<image .png dans {WORK_DIR}>, ORCHESTRA_SHOT_RESIZE=<largeur>x900, ORCHESTRA_SHOT_FRAME=90 et ORCHESTRA_NO_SESSIONS=1, et toujours ORCHESTRA_DIR sur un dossier d'essai qui contient une copie des données : jamais sur les vraies données, jamais sans cette variable",
            "start your copy's Orchestra with ORCHESTRA_SHOT=<a .png picture in {WORK_DIR}>, ORCHESTRA_SHOT_RESIZE=<width>x900, ORCHESTRA_SHOT_FRAME=90 and ORCHESTRA_NO_SESSIONS=1, and always ORCHESTRA_DIR on a test folder holding a copy of the data: never on the real data, never without that variable"
        )
    } else if root.is_some_and(|r| crate::skills::signals::detect(&r.to_string_lossy(), None).web) {
        crate::tr!(
            "la page servie par le projet, dans l'aperçu d'Orchestra (take_screenshot avec app = « Orchestra ») ou dans un navigateur (take_screenshot avec son nom)",
            "the page the project serves, in Orchestra's preview (take_screenshot with app = « Orchestra ») or in a browser (take_screenshot with its name)"
        )
        .to_string()
    } else {
        crate::tr!(
            "l'app lancée depuis ta copie, avec take_screenshot et son nom",
            "the app started from your copy, with take_screenshot and its name"
        )
        .to_string()
    };
    let mut out = crate::trf!(
        "\nComparaison à la maquette : avant de finir cette étape, compare l'écran réalisé à la maquette.\n\
         - Prends une capture de l'écran réalisé à {widths} de large : {how}. Vérifie que la capture montre bien cet écran, et lui seul.\n\
         - Compare couleurs, tailles, espacements, textes et disposition à l'image et à la fiche, le détail demandé par la personne passant avant. Fais une courte liste d'écarts, une phrase chacun, et classe chaque écart : à corriger (`fix` vrai) s'il change ce que la personne a choisi, acceptable sinon.\n\
         - Donne les captures et les écarts avec compare_mockup (outil d'Orchestra). S'il reste un écart à corriger, renvoie ensuite cette étape avec update_step et `send_back`, ces écarts pour raison, sans la passer « done ».\n\
         - Capture impossible (autorisation refusée, serveur arrêté, commande refusée) : appelle quand même compare_mockup et dis pourquoi dans `missing`. N'écris jamais qu'un écran que tu n'as pas vu est conforme.",
        "\nComparison with the mockup: before you finish this step, compare the screen made with the mockup.\n\
         - Take a picture of the screen made, {widths} wide: {how}. Check that the picture does show that screen, and it alone.\n\
         - Compare colours, sizes, spacing, texts and layout with the picture and the sheet, the detail the person asked for going first. Make a short list of differences, one sentence each, and rule on each: to fix (`fix` true) if it changes what the person chose, acceptable otherwise.\n\
         - Hand over the pictures and the differences with compare_mockup (an Orchestra tool). If a difference is to fix, then send this step back with update_step and `send_back`, those differences as the reason, without setting it « done ».\n\
         - No picture possible (permission refused, server stopped, command refused): call compare_mockup all the same and say why in `missing`. Never write that a screen you haven't seen matches."
    );
    if designs.len() > 1 {
        let ids: Vec<String> = designs.iter().map(|x| format!("{} (« {} »)", x.id, x.title)).collect();
        let ids = crate::auto::strip_markers(&ids.join(", "));
        out += &crate::trf!(
            "\n- Un appel par maquette, avec l'étape Design dans `mockup` : {ids}.",
            "\n- One call per mockup, with the Design step in `mockup`: {ids}."
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mockups::tests::{Copy, mockup, png};
    use crate::project::compared_tests::{found, project};

    fn given(wide: &str, narrow: &str, missing: &str, gaps: &[(&str, bool)]) -> Given {
        let gap = |(what, fix): &(&str, bool)| GivenGap { what: what.to_string(), fix: *fix };
        Given {
            wide: wide.into(),
            narrow: narrow.into(),
            missing: missing.into(),
            gaps: gaps.iter().map(gap).collect(),
        }
    }

    #[test]
    fn the_pictures_and_the_differences_are_accepted_and_cleaned() {
        let c = Copy::new();
        let (wide, narrow) = (c.file("w.png", &png(8, 4, 1)), c.file("n.png", &png(4, 4, 2)));
        let gaps = [("Bouton\ngris", true), ("Marge de 14 px", false)];
        let (got, pictures) = check(&c.root(), "d", &given(&wide, &narrow, "rien", &gaps)).unwrap();
        assert_eq!(pictures, [Some(png(8, 4, 1)), Some(png(4, 4, 2))]);
        assert_eq!(got.gaps[0].what, "Bouton gris");
        assert_eq!((got.verdict(), got.missing.as_str()), (Verdict::ToFix(1), ""));
    }

    #[test]
    fn a_missing_picture_is_explained_and_never_a_match() {
        let c = Copy::new();
        let wide = c.file("w.png", &png(8, 4, 1));
        let why = |g: Given| check(&c.root(), "d", &g).unwrap_err();
        assert!(why(given("", "", " ", &[])).contains("`missing`"));
        assert!(why(given(&wide, "", "", &[])).contains("`missing`"));
        assert!(why(given(&wide, &wide, "", &[])).contains("same picture"));
        assert!(why(given("", "", "Serveur arrêté", &[("Bouton gris", false)])).contains("without any picture"));
        assert!(why(given(&wide, "", "x", &[(" ", false)])).contains("`what`"));
        assert!(why(given(&wide, "", "x", &[("a", false); GAPS_MAX + 1])).contains("at most"));
        assert!(why(given("../dehors.png", "", "x", &[])).contains("outside"));
        let verdict = |g: Given| check(&c.root(), "d", &g).unwrap().0.verdict();
        assert_eq!(verdict(given("", "", "Serveur arrêté", &[])), Verdict::Unseen);
        assert_eq!(verdict(given(&wide, "", "Fenêtre trop large", &[])), Verdict::Partly(0));
    }

    #[test]
    fn a_picture_of_take_screenshot_is_taken_where_it_is() {
        let c = Copy::new();
        let shots = crate::screen::shots_dir();
        std::fs::create_dir_all(&shots).unwrap();
        let file = shots.join(format!("{}.png", crate::model::new_id()));
        std::fs::write(&file, png(8, 4, 3)).unwrap();
        let got = check(&c.root(), "d", &given(&file.display().to_string(), "", "x", &[]));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(got.unwrap().1[0], Some(png(8, 4, 3)));
    }

    #[test]
    fn the_last_pictures_replace_the_earlier_ones_in_the_data_folder() {
        let data = crate::store::test_data_dir();
        let step = crate::model::new_id();
        let mut c = Comparison { on: crate::store::computer_id(), ..found("d", &[]) };
        keep("p", &step, &c, &[Some(png(8, 4, 1)), Some(png(4, 4, 1))]).unwrap();
        let [Some(old), Some(_)] = pictures("p", &step, &c) else { panic!("both are here") };
        assert!(old.starts_with(data) && old.exists());
        c = Comparison { at: 6, narrow: false, ..c };
        keep("p", &step, &c, &[Some(png(8, 4, 2)), None]).unwrap();
        assert!(old.exists(), "until the workspace says so");
        forget_older("p", &step, &c);
        let [Some(new), None] = pictures("p", &step, &c) else { panic!("only the wide one") };
        assert!(!old.exists() && std::fs::read(&new).unwrap() == png(8, 4, 2));
        c.on = "ailleurs".into();
        assert_eq!(pictures("p", &step, &c), [None, None]);
    }

    #[test]
    fn a_tests_sub_task_is_left_until_compared_without_anything_to_fix() {
        let (mut pr, [design, dev, tests]) = project();
        let now = |pr: &Project, id: &str| left(pr, pr.steps.iter().find(|s| s.id == id).unwrap());
        assert_eq!((now(&pr, &tests), now(&pr, &dev)), (Some(Left::ToCompare), None));
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", true)]));
        assert_eq!(now(&pr, &tests), Some(Left::ToFix(1)));
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", false)]));
        assert_eq!(now(&pr, &tests), None);
        // Said that it couldn't be seen: the person decides before the merge.
        let unseen = Comparison { wide: false, narrow: false, missing: "x".into(), ..found(&design, &[]) };
        pr.keep_comparison(&tests, unseen);
        assert_eq!(now(&pr, &tests), None);
    }

    #[test]
    fn only_the_tests_team_is_told_to_compare_and_how() {
        let (mut pr, [design, dev, tests]) = project();
        let sheet = mockup("", true).sheet;
        let x = pr.steps.iter_mut().find(|s| s.id == design).unwrap();
        x.mockups.as_mut().unwrap().picked.as_mut().unwrap().sheet = Some(sheet);
        let c = Copy::new();
        let said = |id: &str, agent: Agent| {
            let s = pr.steps.iter().find(|s| s.id == id).unwrap();
            note(&pr, s, agent, Some(&c.root()))
        };
        assert!(said(&dev, Agent::ClaudeCode).is_empty() && said(&design, Agent::ClaudeCode).is_empty());
        assert!(said(&tests, Agent::Antigravity).is_empty());
        let app = said(&tests, Agent::ClaudeCode);
        for what in ["1400 px puis 700 px", "compare_mockup", "send_back", "take_screenshot", "`missing`"] {
            assert!(app.contains(what), "{what}: {app}");
        }
        assert!(!app.contains("ORCHESTRA_DIR") && !app.contains("aperçu"));
        std::fs::write(c.root().join("index.html"), "<p>").unwrap();
        std::fs::write(c.root().join("style.css"), "p{}").unwrap();
        assert!(said(&tests, Agent::ClaudeCode).contains("aperçu d'Orchestra"));
        // Orchestra itself: never on the real data.
        std::fs::write(c.root().join("Cargo.toml"), "[package]\nname = \"orchestra\"\n").unwrap();
        let own = said(&tests, Agent::ClaudeCode);
        assert!(own.contains("ORCHESTRA_SHOT=") && own.contains("toujours ORCHESTRA_DIR"), "{own}");
    }
}
