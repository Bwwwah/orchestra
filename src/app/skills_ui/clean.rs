//! Switching skills off for the project shown only, on the screen Skills: one by its switch, or
//! at once those the project would do better without (`skills::cleanup`), whose cards say why.
//! « Annuler » puts everything back. Then the comparison of the skills by an AI.

use super::screen::names_of;
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::skills::cleanup;
use crate::skills::link::{self, Moved};
use crate::skills::overlap::{self, Kind};
use std::path::PathBuf;

/// What was last switched off, until it is undone or done again.
pub(super) struct Cleaned {
    /// The project's page id.
    project: String,
    said: String,
    moved: Vec<Moved>,
    /// Not drawn yet: the screen scrolls to its message if it is out of sight.
    pub(super) fresh: bool,
}

impl Cleaned {
    /// What to say on the screen showing the project `id`, and whether it is `fresh`.
    pub(super) fn said_for(&self, id: &str) -> Option<(String, bool)> {
        (self.project == id).then(|| (self.said.clone(), self.fresh))
    }
}

/// A skill of no use in the project.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub dir: PathBuf,
    pub name: String,
    pub why: String,
}

/// Where the comparison by an AI stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Compare {
    /// No AI reads two skills here.
    #[default]
    Useless,
    Ask,
    Running,
    /// Done: the contradictions found, one sentence each. The duplicates are of no use.
    Done(Vec<String>),
    Failed(String),
}

/// What there is to tidy up in the project shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Tidy {
    /// By name; none while the project's folder is still being read.
    pub useless: Vec<Line>,
    pub compare: Compare,
}

/// What the person asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Asked {
    Off(Vec<PathBuf>),
    Undo,
    Compare,
}

pub(super) fn text(ui: &mut egui::Ui, said: impl Into<String>, size: f32, color: Color32) {
    let said = RichText::new(said).font(typo::text(size)).color(color);
    ui.add(egui::Label::new(said).wrap());
}

/// « Éteindre les 2 inutiles ».
fn off_label(n: usize) -> String {
    match n {
        1 => crate::tr!("Éteindre le skill inutile", "Switch off the useless one").into(),
        n => crate::trf!(
            "Éteindre les {n} inutiles",
            "Switch off the {n} useless ones"
        ),
    }
}

/// « 2 skills sont éteints dans ce projet : pdf, tdd. »
fn done_label(names: &[String]) -> String {
    let all = joined(names, 6);
    match names.len() {
        1 => crate::trf!(
            "« {all} » est éteint dans ce projet.",
            "« {all} » is switched off in this project."
        ),
        n => crate::trf!(
            "{n} skills sont éteints dans ce projet : {all}.",
            "{n} skills are switched off in this project: {all}."
        ),
    }
}

/// What switching off here skills that were on for all projects means for the `others`.
fn global_note(others: usize) -> String {
    match others {
        0 => crate::tr!(
            "Un nouveau projet démarrera sans.",
            "A new project will start without."
        )
        .into(),
        1 => crate::tr!(
            "Rien ne change dans ton autre projet, mais un nouveau projet démarrera sans.",
            "Nothing changes in your other project, but a new project will start without."
        )
        .into(),
        n => crate::trf!(
            "Rien ne change dans tes {n} autres projets, mais un nouveau projet démarrera sans.",
            "Nothing changes in your {n} other projects, but a new project will start without."
        ),
    }
}

/// What to say once the skills `names` are off here, `global` being those of them that were on
/// for all projects.
fn said(names: &[String], global: &[String], others: usize) -> String {
    let mut said = done_label(names);
    if global.is_empty() {
        return said;
    }
    // Named again only when the others were on here alone.
    if global.len() < names.len() {
        let some = joined(global, 6);
        said += &crate::trf!(
            " Jusqu'ici pour tous les projets : {some}.",
            " For all projects until now: {some}."
        );
    }
    format!("{said} {}", global_note(others))
}

/// « Éteindre les 2 inutiles », when there are any.
pub(super) fn button(ui: &mut egui::Ui, t: &Tidy) -> Option<Asked> {
    if t.useless.is_empty() {
        return None;
    }
    let names: Vec<String> = t.useless.iter().map(|l| l.name.clone()).collect();
    let hover = crate::trf!(
        "Éteint dans ce projet : {}. Rien n'est supprimé.",
        "Switches off in this project: {}. Nothing is deleted.",
        names.join(", ")
    );
    let clicked = kit::button(ui, &off_label(names.len()), false)
        .on_hover_text(hover)
        .clicked();
    clicked.then(|| Asked::Off(t.useless.iter().map(|l| l.dir.clone()).collect()))
}

/// What the comparison of the skills by an AI found, or where it stands.
pub(super) fn compared(ui: &mut egui::Ui, c: &Compare) {
    match c {
        Compare::Useless | Compare::Ask => {}
        Compare::Running => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                let said = crate::tr!("Une IA compare les skills…", "An AI compares the skills…");
                text(ui, said, 13.0, palette::TEXT_FAINT);
            });
        }
        Compare::Done(found) => {
            if found.is_empty() {
                let said = crate::tr!(
                    "L'IA n'a pas trouvé de skills qui se contredisent.",
                    "The AI found no skills that contradict each other."
                );
                text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
            }
            for said in found {
                text(ui, said, 13.0, palette::BLOCKED);
            }
        }
        Compare::Failed(e) => {
            let said = crate::trf!("Comparaison impossible : {e}", "Couldn't compare: {e}");
            text(ui, said, 13.0, palette::SENT_BACK);
        }
    }
}

/// The button that asks an AI to compare the skills, when it can; whether it was clicked.
pub(super) fn compare_button(ui: &mut egui::Ui, c: &Compare) -> bool {
    if !matches!(c, Compare::Ask | Compare::Failed(_)) {
        return false;
    }
    let ask = crate::tr!(
        "Chercher les doublons avec une IA",
        "Look for duplicates with an AI"
    );
    kit::button(ui, ask, false)
        .on_hover_text(crate::tr!(
            "L'IA des petites tâches lit les consignes des skills actifs ici et signale ceux qui font le même travail ou se contredisent. Elle ne change rien.",
            "The AI for small tasks reads the instructions of the skills active here and reports those that do the same work or contradict each other. It changes nothing."
        ))
        .clicked()
}

/// The skills `active` in a project, with what decides whether each is proposed; `uses`: as for
/// `tidy`.
pub(super) fn candidates<'a>(
    s: &SkillAdd,
    active: &'a [overlap::Active],
    uses: Option<&dyn Fn(&[String]) -> u32>,
    teams: &[crate::model::Team],
) -> Vec<cleanup::Candidate<'a>> {
    let of = |k: &'a overlap::Active| {
        let ours = s.added.iter().find(|a| k.paths.first() == Some(&a.dir));
        let names = names_of(&k.name, &k.paths);
        let scan = ours.and_then(|a| a.fetched.scan.as_ref());
        cleanup::Candidate {
            skill: k,
            ours: ours.is_some(),
            added_at: ours.map_or(0, |a| a.fetched.added_at),
            uses: uses.map(|of| of(&names)),
            danger: scan.is_some_and(|r| r.verdict() == crate::skills::scan::Verdict::Danger),
            picked: !screen::teams_of(teams, &names).is_empty(),
        }
    };
    active.iter().map(of).collect()
}

impl NotesApp {
    /// Reads what tells the useless skills of the project shown, off the UI thread.
    pub(super) fn read_for_clean(&mut self, ctx: &egui::Context, project: Option<&str>) {
        self.take_compared();
        let Some(p) = project.and_then(|id| self.skill_add.projects.iter().find(|p| p.id == id))
        else {
            return;
        };
        let folder = p.folder.clone();
        let page = self.ws.page(&p.id);
        let template = page.and_then(|p| p.project.as_ref()?.template);
        self.read_signals(ctx, &folder, template);
    }

    /// What there is to tidy up in the project `id`; `uses`: how many times a skill known by
    /// these names was used in its sessions, None when none of its sessions was read.
    pub(super) fn tidy(&self, id: &str, uses: Option<&dyn Fn(&[String]) -> u32>) -> Option<Tidy> {
        let s = &self.skill_add;
        let project = s.projects.iter().find(|p| p.id == id)?;
        let mut tidy = Tidy::default();
        let Some(read) = s.signals.as_ref().filter(|r| r.folder == project.folder) else {
            return Some(tidy);
        };
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
        let active = active_skills(s, installed, id);
        let candidates = candidates(s, &active, uses, &self.ws.teams);
        let found = s.compared.get(id).filter(|(of, _)| *of == active);
        let clashes = found.and_then(|(_, r)| r.as_ref().ok());
        let clashes = clashes.map_or(&[][..], |c| c);
        let now = now_ms() / 1000;
        tidy.useless = cleanup::propose(&candidates, &read.signals, clashes, now)
            .into_iter()
            .map(|p| Line {
                why: p.why.says(),
                name: p.name,
                dir: p.dir,
            })
            .collect();
        tidy.useless.sort_by_key(|l| l.name.to_lowercase());
        tidy.compare = match found {
            _ if !overlap::comparable(&active) => Compare::Useless,
            _ if s.comparing.is_some() => Compare::Running,
            None => Compare::Ask,
            Some((_, Err(e))) => Compare::Failed(e.clone()),
            Some((_, Ok(all))) => {
                let against = all.iter().filter(|c| c.kind == Kind::Contradiction);
                let said = against.map(|c| {
                    let (a, b, why) = (&c.a, &c.b, &c.why);
                    crate::trf!(
                        "« {a} » et « {b} » se contredisent : {why}",
                        "« {a} » and « {b} » contradict each other: {why}"
                    )
                });
                Compare::Done(said.collect())
            }
        };
        Some(tidy)
    }

    /// Does what was `asked`, for the project `id`.
    pub(super) fn clean_asked(&mut self, ctx: &egui::Context, id: &str, asked: Asked) {
        match asked {
            Asked::Off(dirs) => self.clean_skills(id, &dirs),
            Asked::Undo => self.undo_clean(),
            Asked::Compare => {
                let s = &self.skill_add;
                let Some(p) = s.projects.iter().find(|p| p.id == id) else {
                    return;
                };
                let folder = p.folder.clone();
                let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
                let active = active_skills(s, installed, id);
                self.compare_skills(ctx, id.to_string(), folder, active);
            }
        }
    }

    /// Switches the skills of Orchestra in `dirs` off for the project `id` only.
    fn clean_skills(&mut self, id: &str, dirs: &[PathBuf]) {
        // Read now: the skills or the folders may have changed since the screen was drawn.
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let s = &mut self.skill_add;
        s.for_project = None;
        let Some(folder) = s.projects.iter().find(|p| p.id == id) else {
            return;
        };
        let folder = folder.folder.clone();
        let others: Vec<PathBuf> = s.projects.iter().map(|p| p.folder.clone()).collect();
        let user = link::user_roots();
        let (mut moved, mut names, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let mut global = Vec::new();
        for a in s.added.iter().filter(|a| dirs.contains(&a.dir)) {
            let (name, scan) = (&a.fetched.name, a.fetched.scan.as_ref());
            let everywhere = s.spots.get(&a.dir).is_some_and(|sp| any_on(sp));
            match link::switch_off_here(&a.dir, scan, &user, &folder, &others) {
                Ok(m) => {
                    moved.push(m);
                    names.push(name.clone());
                    if everywhere {
                        global.push(name.clone());
                    }
                }
                Err(e) => failed.push(crate::trf!(
                    "« {name} » n'est pas éteint : {e}",
                    "« {name} » isn't switched off: {e}"
                )),
            }
        }
        for dir in dirs {
            s.respot(dir);
        }
        if !moved.is_empty() {
            let others = others.iter().filter(|f| **f != folder).count();
            s.cleaned = Some(Cleaned {
                project: id.to_string(),
                said: said(&names, &global, others),
                moved,
                fresh: true,
            });
        }
        for e in failed {
            self.fail(e);
        }
    }

    /// « Annuler »: every skill last switched off is on again where it was.
    fn undo_clean(&mut self) {
        let Some(mut cleaned) = self.skill_add.cleaned.take() else {
            return;
        };
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let s = &mut self.skill_add;
        s.for_project = None;
        let mut failed = Vec::new();
        cleaned.moved.retain(|m| {
            let ours = s.added.iter().find(|a| a.dir == m.dir());
            // Removed from Orchestra since: nothing to put back.
            let Some(a) = ours else { return false };
            let name = &a.fetched.name;
            let Err(e) = link::restore(m, a.fetched.scan.as_ref()) else {
                return false;
            };
            failed.push(crate::trf!(
                "« {name} » n'est pas remis : {e}",
                "« {name} » isn't put back: {e}"
            ));
            true
        });
        s.refresh_spots(&crate::skills::github::store_dir());
        if failed.is_empty() {
            self.ack(crate::tr!(
                "Les skills sont remis comme avant.",
                "The skills are back as they were."
            ));
            return;
        }
        s.cleaned = Some(cleaned);
        for e in failed {
            self.fail(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn line(name: &str) -> Line {
        Line {
            dir: PathBuf::from("/s").join(name),
            name: name.into(),
            why: "Bloqué par le contrôle de sécurité.".into(),
        }
    }

    type State = (bool, Tidy, Option<Asked>);

    fn harness(tidy: Tidy) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([600.0, 600.0]).build_ui_state(
            |ui, (ready, shown, asked): &mut State| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(a) = super::button(ui, shown) {
                    *asked = Some(a);
                }
                compared(ui, &shown.compare);
                if compare_button(ui, &shown.compare) {
                    *asked = Some(Asked::Compare);
                }
            },
            (false, tidy, None),
        );
        h.run();
        h
    }

    #[test]
    fn the_useless_skills_are_switched_off_in_one_click() {
        let mut h = harness(Tidy {
            useless: vec![line("pdf"), line("tdd")],
            ..Default::default()
        });
        h.get_by_label("Éteindre les 2 inutiles").click();
        h.run();
        let off = vec!["/s/pdf".into(), "/s/tdd".into()];
        assert_eq!(h.state().2, Some(Asked::Off(off)));
        let h = harness(Tidy {
            useless: vec![line("pdf")],
            ..Default::default()
        });
        h.get_by_label("Éteindre le skill inutile");
        // Nothing to switch off: no button.
        let h = harness(Tidy::default());
        assert!(h.query_by_label_contains("Éteindre").is_none());
    }

    #[test]
    fn what_was_switched_off_is_said_with_what_it_changes_elsewhere() {
        let (pdf, tdd) = ("pdf".to_string(), "tdd".to_string());
        assert_eq!(
            said(std::slice::from_ref(&pdf), &[], 2),
            "« pdf » est éteint dans ce projet."
        );
        assert_eq!(
            said(std::slice::from_ref(&tdd), std::slice::from_ref(&tdd), 1),
            "« tdd » est éteint dans ce projet. Rien ne change dans ton autre projet, mais un nouveau projet démarrera sans."
        );
        assert_eq!(
            said(&[pdf, tdd.clone()], &[tdd], 2),
            "2 skills sont éteints dans ce projet : pdf, tdd. Jusqu'ici pour tous les projets : tdd. Rien ne change dans tes 2 autres projets, mais un nouveau projet démarrera sans."
        );
    }

    #[test]
    fn the_skills_can_be_compared_by_an_ai() {
        const ASK: &str = "Chercher les doublons avec une IA";
        let with = |compare| Tidy {
            compare,
            ..Default::default()
        };
        let mut h = harness(with(Compare::Ask));
        h.get_by_label(ASK).click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Compare));
        assert!(harness(Tidy::default()).query_by_label(ASK).is_none());
        let h = harness(with(Compare::Done(vec!["« a » et « b »".into()])));
        h.get_by_label("« a » et « b »");
        assert!(h.query_by_label(ASK).is_none());
        // It failed: why, and the button again.
        let h = harness(with(Compare::Failed("hors ligne".into())));
        h.get_by_label("Comparaison impossible : hors ligne");
        h.get_by_label(ASK);
    }
}
