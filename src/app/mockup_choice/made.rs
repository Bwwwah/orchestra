//! The screen made beside its mockup, as the Tests team compared them (`crate::compare`): what
//! the person looks at before the merge. A screen nobody saw is said so, never taken for one
//! that matches.

use super::*;
use crate::project::{Checked, Gap, Project, Step, Verdict};

/// Below this width, the pictures are one under the other.
const SIDE_BY_SIDE: f32 = 620.0;

/// What is shown of a comparison.
#[derive(Clone, Debug)]
pub(super) struct Made {
    pub verdict: Verdict,
    /// When it was compared (0: never).
    pub at: u64,
    /// The pictures of the screen, on a computer and narrow, those on this computer.
    pub pictures: [Option<PathBuf>; 2],
    /// Some were taken on another computer.
    pub elsewhere: bool,
    pub missing: String,
    pub gaps: Vec<Gap>,
}

impl Made {
    pub(super) fn of(project: &str, c: &Checked) -> Made {
        let Some((step, found)) = c.found else {
            return Made {
                verdict: Verdict::Unseen,
                at: 0,
                pictures: [None, None],
                elsewhere: false,
                missing: String::new(),
                gaps: vec![],
            };
        };
        Made {
            verdict: found.verdict(),
            at: found.at,
            pictures: crate::compare::pictures(project, &step.id, found),
            elsewhere: (found.wide || found.narrow) && found.on != crate::store::computer_id(),
            missing: found.missing.clone(),
            gaps: found.gaps.clone(),
        }
    }

    /// The comparison with the mockup of the Design step `design`, once there is one, or once
    /// its group waits for the merge.
    pub(super) fn with(project: &str, pr: &Project, design: &Step) -> Option<Made> {
        let mut group = pr.steps.iter().filter(|x| x.group_id.is_some() && x.group_id == design.group_id);
        let merges = group.clone().any(Step::awaiting_merge);
        let checked = group.find_map(|x| pr.checked_for(x).into_iter().find(|c| c.design.id == design.id))?;
        (checked.found.is_some() || merges).then(|| Made::of(project, &checked))
    }
}

/// What a comparison comes to, in a few words, and their colour.
pub(in crate::app) fn verdict(v: Verdict) -> (String, Color32) {
    match v {
        Verdict::Unseen => (
            crate::tr!("Écran non comparé à la maquette", "Screen not compared with the mockup").into(),
            palette::BLOCKED,
        ),
        Verdict::ToFix(n) => (
            crate::trf!("Écarts à corriger : {n}", "Differences to fix: {n}"),
            palette::BLOCKED,
        ),
        Verdict::Partly(n) => (
            crate::trf!("Une seule largeur comparée, écarts acceptés : {n}", "Only one width compared, differences accepted: {n}"),
            palette::BLOCKED,
        ),
        Verdict::Seen(0) => (
            crate::tr!("Aucun écart trouvé avec la maquette", "No difference found with the mockup").into(),
            palette::DONE,
        ),
        Verdict::Seen(n) => (
            crate::trf!("Écarts acceptés : {n}", "Differences accepted: {n}"),
            palette::DONE,
        ),
    }
}

/// A picture under its name; a click opens it in the system's viewer.
fn named(ui: &mut egui::Ui, name: &str, path: Option<&Path>, none: &str, w: f32) -> Option<Asked> {
    let mut asked = None;
    ui.vertical(|ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.y = 6.0;
        words(ui, name, typo::semibold(13.0), palette::TEXT);
        let Some(path) = path else {
            caption(ui, none, palette::TEXT_SECOND);
            return;
        };
        let shot = shot(ui.ctx(), path, LARGE);
        let label = crate::trf!("Ouvrir l'image : {name}", "Open the picture: {name}");
        if picture(ui, &shot, egui::vec2(w, (w * 0.68).clamp(140.0, 560.0)), &label).clicked() {
            asked = Some(Asked::View(path.to_path_buf()));
        }
    });
    asked
}

/// The mockup chosen (`mockup`: its picture, when it is here) and the screen made, side by side,
/// with the differences.
pub(super) fn made_card(ui: &mut egui::Ui, m: &Made, mockup: Option<&Path>) -> Option<Asked> {
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = crate::tr!("La maquette et l'écran réalisé", "The mockup and the screen made");
        words(ui, title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
        let (said, ink) = verdict(m.verdict);
        words(ui, &said, typo::semibold(13.0), ink);
        let none = if m.at == 0 {
            crate::tr!(
                "Personne n'a comparé l'écran à la maquette : regarde-le avant de fusionner.",
                "Nobody compared the screen with the mockup: look at it before you merge."
            )
        } else if m.elsewhere {
            crate::tr!(
                "La capture est restée sur l'ordinateur où les tests ont été faits.",
                "The picture stayed on the computer where the tests were made."
            )
        } else {
            crate::tr!("Pas de capture à cette largeur.", "No picture at this width.")
        };
        if m.at > 0 {
            let when = crate::app::chrome::relative_time(m.at);
            caption(ui, &crate::trf!("Comparé {when}", "Compared {when}"), palette::TEXT_FAINT);
        }
        if !m.missing.is_empty() {
            let said = crate::trf!("Ce que l'IA n'a pas pu voir : {}", "What the AI couldn't see: {}", m.missing);
            caption(ui, &said, palette::BLOCKED);
        }
        let names = [
            crate::tr!("Maquette choisie", "Mockup chosen"),
            crate::tr!("Écran réalisé", "Screen made"),
            crate::tr!("Écran réalisé, en étroit", "Screen made, narrow"),
        ];
        let [wide, narrow] = m.pictures.each_ref().map(Option::as_deref);
        let screens = |ui: &mut egui::Ui, w: f32| {
            let first = named(ui, names[1], wide, none, w);
            // Said once when there is nothing at all to show.
            if wide.is_none() && narrow.is_none() {
                return first;
            }
            first.or(named(ui, names[2], narrow, none, w))
        };
        let w = ui.available_width();
        if w < SIDE_BY_SIDE {
            asked = named(ui, names[0], mockup, picture_elsewhere(), w).or(asked.take());
            asked = screens(ui, w).or(asked.take());
        } else {
            let half = (w - GAP) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                asked = named(ui, names[0], mockup, picture_elsewhere(), half).or(asked.take());
                let right = ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    screens(ui, half)
                });
                asked = right.inner.or(asked.take());
            });
        }
        // Those to fix first.
        for fix in [true, false] {
            for g in m.gaps.iter().filter(|g| g.fix == fix) {
                let (said, ink) = if fix {
                    (crate::trf!("À corriger : {}", "To fix: {}", g.what), palette::BLOCKED)
                } else {
                    (crate::trf!("Accepté : {}", "Accepted: {}", g.what), palette::TEXT_SECOND)
                };
                caption(ui, &said, ink);
            }
        }
    });
    asked
}

/// What the Tests team found for sub-task `s` that waits for the merge, in one line per mockup.
/// The Design step whose comparison to show, once clicked.
pub(in crate::app) fn before_merge(ui: &mut egui::Ui, pr: &Project, s: &Step) -> Option<String> {
    let mut open = None;
    let all = pr.checked_for(s);
    for c in &all {
        let (mut said, ink) = verdict(c.verdict());
        if all.len() > 1 {
            said = format!("{} · {said}", c.picked.name);
        }
        ui.push_id(("compared", &c.design.id), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                if kit::button(ui, compare_label(), false).clicked() {
                    open = Some(c.design.id.clone());
                }
                caption(ui, &said, ink);
            });
        });
    }
    open
}

pub(in crate::app) fn compare_label() -> &'static str {
    crate::tr!("Comparer l'écran à la maquette", "Compare the screen with the mockup")
}
