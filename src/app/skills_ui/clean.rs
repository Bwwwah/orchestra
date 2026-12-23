//! The card « Nettoyer » of the screen Skills: the skills the project shown would do better
//! without (`skills::cleanup`), ticked, each with its reason; a click switches them off for
//! this project only, « Annuler » puts everything back.

use super::screen::names_of;
use super::*;
use crate::app::parts::kit;
use crate::app::projects::check_box;
use crate::app::style::{palette, typo};
use crate::skills::cleanup;
use crate::skills::link::{self, Moved};
use crate::skills::overlap::{self, Kind};
use std::path::PathBuf;

/// The square behind the card's icon.
const ICON: f32 = 32.0;

/// What the card last switched off, until it is undone or done again.
pub(super) struct Cleaned {
    /// The project's page id.
    project: String,
    said: String,
    moved: Vec<Moved>,
}

/// A skill proposed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    dir: PathBuf,
    name: String,
    why: String,
    ticked: bool,
    /// Switched on for all projects.
    global: bool,
}

/// Where the comparison by an AI stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Compare {
    /// No AI reads two skills here.
    #[default]
    Useless,
    Ask,
    Running,
    /// Done: the contradictions found, one sentence each. The duplicates are proposed.
    Done(Vec<String>),
    Failed(String),
}

/// What the card shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Card {
    /// The project's folder is still being read.
    pub reading: bool,
    pub lines: Vec<Line>,
    /// How many other projects have their folder on this computer.
    pub others: usize,
    pub compare: Compare,
    /// What the last click switched off, to be undone.
    pub done: Option<String>,
}

/// What the person asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Asked {
    Tick(PathBuf, bool),
    Off(Vec<PathBuf>),
    Undo,
    Compare,
}

pub(super) fn text(ui: &mut egui::Ui, said: impl Into<String>, size: f32, color: Color32) {
    let said = RichText::new(said).font(typo::text(size)).color(color);
    ui.add(egui::Label::new(said).wrap());
}

/// The top of a card: its icon (`ink` on `fill`), its title and what it is for.
pub(super) fn head(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    (ink, fill): (Color32, Color32),
    title: &str,
    said: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(ICON), egui::Sense::hover());
        ui.painter().rect_filled(rect, 8.0, fill);
        icons::paint(ui.painter(), rect.shrink(6.0), icon, ink);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(title)
                .font(typo::title(typo::CARD_TITLE))
                .color(palette::TEXT);
            ui.label(title);
            text(ui, said, 13.0, palette::TEXT_SECOND);
        });
    });
}

/// « Éteindre ces 3 skills ».
fn off_label(n: usize) -> String {
    match n {
        1 => crate::tr!("Éteindre ce skill", "Switch off this skill").into(),
        n => crate::trf!("Éteindre ces {n} skills", "Switch off these {n} skills"),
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

/// What switching off here the skills `names`, on for all projects, means for the `others`.
fn global_note(names: &[String], others: usize) -> String {
    let all = joined(names, 6);
    match others {
        0 => crate::trf!(
            "Jusqu'ici pour tous les projets : {all}. Un nouveau projet démarrera sans.",
            "For all projects until now: {all}. A new project will start without."
        ),
        1 => crate::trf!(
            "Jusqu'ici pour tous les projets : {all}. Rien ne change dans ton autre projet, mais un nouveau projet démarrera sans.",
            "For all projects until now: {all}. Nothing changes in your other project, but a new project will start without."
        ),
        n => crate::trf!(
            "Jusqu'ici pour tous les projets : {all}. Rien ne change dans tes {n} autres projets, mais un nouveau projet démarrera sans.",
            "For all projects until now: {all}. Nothing changes in your {n} other projects, but a new project will start without."
        ),
    }
}

/// The card, as wide as the room.
pub(super) fn card(ui: &mut egui::Ui, c: &Card) -> Option<Asked> {
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        head(
            ui,
            icons::Icon::Broom,
            (palette::BLOCKED, palette::BLOCKED_FILL),
            crate::tr!("Nettoyer", "Tidy up"),
            crate::tr!(
                "Les skills qui ne servent pas à ce projet.",
                "The skills this project has no use for."
            ),
        );
        ui.add_space(4.0);
        if let Some(said) = &c.done
            && done(ui, said)
        {
            asked = Some(Asked::Undo);
        }
        if c.reading {
            let said = crate::tr!(
                "Lecture du dossier du projet…",
                "Reading the project's folder…"
            );
            text(ui, said, 13.0, palette::TEXT_FAINT);
            return;
        }
        if c.lines.is_empty() && c.done.is_none() {
            let said = crate::tr!(
                "Rien à nettoyer : chaque skill actif a sa place ici.",
                "Nothing to tidy up: each active skill has its place here."
            );
            text(ui, said, 13.0, palette::TEXT_SECOND);
        }
        for l in &c.lines {
            let why = |ui: &mut egui::Ui| text(ui, &l.why, 13.0, palette::TEXT_SECOND);
            if line(ui, &l.name, "", l.ticked, why) {
                asked = Some(Asked::Tick(l.dir.clone(), !l.ticked));
            }
        }
        if !c.lines.is_empty()
            && let Some(off) = actions(ui, c)
        {
            asked = Some(off);
        }
        if compare(ui, &c.compare) {
            asked = Some(Asked::Compare);
        }
    });
    asked
}

/// The green message, with « Annuler »; whether it was clicked.
pub(super) fn done(ui: &mut egui::Ui, said: &str) -> bool {
    let frame = egui::Frame::new()
        .fill(palette::DONE_FILL)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 8));
    let row = |ui: &mut egui::Ui| {
        ui.set_width(ui.available_width());
        let undo = kit::button(ui, crate::tr!("Annuler", "Undo"), false).clicked();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            text(ui, said, 13.0, palette::DONE);
        });
        undo
    };
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    frame
        .show(ui, |ui| {
            let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
            ui.allocate_ui_with_layout(size, layout, row).inner
        })
        .inner
}

/// A skill proposed: its box, its `name` (`hover` over it, if any), and `why` drawn under it;
/// whether its box or its name was clicked.
pub(super) fn line(
    ui: &mut egui::Ui,
    name: &str,
    hover: &str,
    ticked: bool,
    why: impl FnOnce(&mut egui::Ui),
) -> bool {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let mut clicked = check_box(ui, ticked, true, name).clicked();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(name)
                .font(typo::semibold(typo::TEXT))
                .color(palette::TEXT);
            let title = egui::Label::new(title)
                .truncate()
                .sense(egui::Sense::click());
            let mut resp = ui.add(title);
            if !hover.is_empty() {
                resp = resp.on_hover_text(hover);
            }
            clicked |= resp.clicked();
            why(ui);
        });
        clicked
    })
    .inner
}

/// « Éteindre ces N skills » for those ticked, and what it does.
fn actions(ui: &mut egui::Ui, c: &Card) -> Option<Asked> {
    let ticked = || c.lines.iter().filter(|l| l.ticked);
    let n = ticked().count();
    if n == 0 {
        let said = crate::tr!(
            "Coche ceux que tu veux éteindre.",
            "Tick those you want to switch off."
        );
        text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
        return None;
    }
    let global: Vec<String> = ticked()
        .filter(|l| l.global)
        .map(|l| l.name.clone())
        .collect();
    if !global.is_empty() {
        let said = global_note(&global, c.others);
        text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
    }
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if kit::button(ui, &off_label(n), true).clicked() {
            asked = Some(Asked::Off(ticked().map(|l| l.dir.clone()).collect()));
        }
        let said = crate::tr!("Rien n'est supprimé.", "Nothing is deleted.");
        text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
    });
    asked
}

/// The comparison of the skills by an AI: what it found, or its button; whether it was clicked.
fn compare(ui: &mut egui::Ui, c: &Compare) -> bool {
    match c {
        Compare::Useless => return false,
        Compare::Running => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                let said = crate::tr!("Une IA compare les skills…", "An AI compares the skills…");
                text(ui, said, 13.0, palette::TEXT_FAINT);
            });
            return false;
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
            return false;
        }
        Compare::Failed(e) => {
            let said = crate::trf!("Comparaison impossible : {e}", "Couldn't compare: {e}");
            text(ui, said, 13.0, palette::SENT_BACK);
        }
        Compare::Ask => {}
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
/// `clean_card`.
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
    /// Reads what the card needs about the project shown, off the UI thread.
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

    /// The card for the project `id`; `uses`: how many times a skill known by these names was
    /// used in its sessions, None when none of its sessions was read.
    pub(super) fn clean_card(
        &self,
        id: &str,
        uses: Option<&dyn Fn(&[String]) -> u32>,
    ) -> Option<Card> {
        let s = &self.skill_add;
        let project = s.projects.iter().find(|p| p.id == id)?;
        let done = s.cleaned.as_ref().filter(|c| c.project == id);
        let mut card = Card {
            others: s
                .projects
                .iter()
                .filter(|p| p.folder != project.folder)
                .count(),
            done: done.map(|c| c.said.clone()),
            ..Default::default()
        };
        let Some(read) = s.signals.as_ref().filter(|r| r.folder == project.folder) else {
            card.reading = true;
            return Some(card);
        };
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
        let active = active_skills(s, installed, id);
        let candidates = candidates(s, &active, uses, &self.ws.teams);
        let found = s.compared.get(id).filter(|(of, _)| *of == active);
        let clashes = found.and_then(|(_, r)| r.as_ref().ok());
        let clashes = clashes.map_or(&[][..], |c| c);
        let now = now_ms() / 1000;
        card.lines = cleanup::propose(&candidates, &read.signals, clashes, now)
            .into_iter()
            .map(|p| Line {
                ticked: !s.spared.contains(&(id.to_string(), p.dir.clone())),
                global: s.spots.get(&p.dir).is_some_and(|sp| any_on(sp)),
                why: p.why.says(),
                name: p.name,
                dir: p.dir,
            })
            .collect();
        card.lines.sort_by_key(|l| l.name.to_lowercase());
        card.compare = match found {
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
        Some(card)
    }

    /// Does what was `asked` on the card, for the project `id`.
    pub(super) fn clean_asked(&mut self, ctx: &egui::Context, id: &str, asked: Asked) {
        match asked {
            Asked::Tick(dir, on) => {
                let key = (id.to_string(), dir);
                if on {
                    self.skill_add.spared.remove(&key);
                } else {
                    self.skill_add.spared.insert(key);
                }
            }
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
        // Read now: the skills or the folders may have changed since the card was drawn.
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
        for a in s.added.iter().filter(|a| dirs.contains(&a.dir)) {
            let (name, scan) = (&a.fetched.name, a.fetched.scan.as_ref());
            match link::switch_off_here(&a.dir, scan, &user, &folder, &others) {
                Ok(m) => {
                    moved.push(m);
                    names.push(name.clone());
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
            s.cleaned = Some(Cleaned {
                project: id.to_string(),
                said: done_label(&names),
                moved,
            });
        }
        for e in failed {
            self.fail(e);
        }
    }

    /// « Annuler »: every skill the card last switched off is on again where it was.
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

    fn line(name: &str, ticked: bool, global: bool) -> Line {
        Line {
            dir: PathBuf::from("/s").join(name),
            name: name.into(),
            why: "Bloqué par le contrôle de sécurité.".into(),
            ticked,
            global,
        }
    }

    type State = (bool, Card, Option<Asked>);

    fn harness(card: Card) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([600.0, 600.0]).build_ui_state(
            |ui, (ready, shown, asked): &mut State| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(a) = super::card(ui, shown) {
                    *asked = Some(a);
                }
            },
            (false, card, None),
        );
        h.run();
        h
    }

    #[test]
    fn the_ticked_skills_are_switched_off_and_a_box_unticks() {
        let mut h = harness(Card {
            lines: vec![
                line("pdf", true, false),
                line("tdd", true, true),
                line("wizard", false, true),
            ],
            others: 2,
            ..Default::default()
        });
        h.get_by_label("Rien n'est supprimé.");
        // Only what is ticked and on everywhere is told about.
        h.get_by_label(
            "Jusqu'ici pour tous les projets : tdd. Rien ne change dans tes 2 autres projets, mais un nouveau projet démarrera sans.",
        );
        h.get_by_label("Éteindre ces 2 skills").click();
        h.run();
        let off = vec!["/s/pdf".into(), "/s/tdd".into()];
        assert_eq!(h.state().2, Some(Asked::Off(off)));
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "pdf")
            .click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Tick("/s/pdf".into(), false)));
    }

    #[test]
    fn nothing_to_tidy_up_is_said_in_one_sentence() {
        let nothing = "Rien à nettoyer : chaque skill actif a sa place ici.";
        let mut h = harness(Card::default());
        h.get_by_label(nothing);
        assert!(
            h.query_by_label("Chercher les doublons avec une IA")
                .is_none()
        );
        // Not before the project was read.
        h.state_mut().1.reading = true;
        h.run();
        assert!(h.query_by_label(nothing).is_none());
        h.get_by_label("Lecture du dossier du projet…");
    }

    #[test]
    fn what_was_done_can_be_undone() {
        let mut h = harness(Card {
            done: Some(done_label(&["pdf".into(), "tdd".into()])),
            compare: Compare::Ask,
            ..Default::default()
        });
        h.get_by_label("2 skills sont éteints dans ce projet : pdf, tdd.");
        h.get_by_label("Annuler").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Undo));
        h.get_by_label("Chercher les doublons avec une IA").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Compare));
    }

    #[test]
    fn unticked_all_there_is_no_button() {
        let h = harness(Card {
            lines: vec![line("pdf", false, false)],
            ..Default::default()
        });
        h.get_by_label("Coche ceux que tu veux éteindre.");
        assert!(h.query_by_label("Éteindre ce skill").is_none());
    }
}
