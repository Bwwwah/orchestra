//! « Suggestions pour ce projet » on the screen Skills: at most three skills that suit the
//! project shown (`skills::suggest`), each with its reason, its author and its repository.
//! Only skills whose files were read and whose check found nothing show. They are looked for
//! once a week when the project is shown, never with the setting « Je choisis ».
//!
//! « Ajouter » fetches the skill again, checks it and switches it on for this project only;
//! « Annuler » takes it back. « Pas utile » is kept for the project.

use super::clean::text;
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::model::SkillSuggest;
use crate::skills::github::{self, Fetched, Pending};
use crate::skills::link;
use crate::skills::recommend;
use crate::skills::signals::Signals;
use crate::skills::suggest::{self, Kept, Suggestion};
use crate::skills::trust;
use std::collections::HashSet;
use std::path::PathBuf;

/// The cards are side by side from this width on.
const ROW_MIN_W: f32 = 720.0;
const GAP: f32 = 12.0;

/// An addition running: for which project, and the records of the skills as the person saw
/// them.
pub(super) struct Bringing {
    project: String,
    shown: Vec<Fetched>,
    asker: Asker,
}

/// Who asked for an addition, and is told what it gave.
pub(super) enum Asker {
    /// The person, on the screen Skills.
    Screen,
    /// The person, on the message of the inbox of this id.
    Message(String),
    /// « Activer seul » (`auto`).
    Alone(super::auto::Alone),
}

/// A skill just switched on in a project.
pub(super) struct Brought {
    pub(super) fetched: Fetched,
    /// Its folder in Orchestra, and whether its copy was made for this.
    pub(super) dir: PathBuf,
    pub(super) fresh: bool,
}

/// What was last added, until it is undone or done again.
pub(super) struct Gained {
    /// The project's page id; empty: added for all projects, without one shown.
    project: String,
    said: String,
    /// By folder in Orchestra, with whether its copy was made for this.
    skills: Vec<(PathBuf, bool)>,
    /// Their boxes for the autonomous sessions.
    alone: Vec<alone::Offer>,
}

impl Gained {
    /// What to say on the screen showing the project `id`, and the boxes of these skills as
    /// `added` has them now.
    pub(super) fn said_for(
        &self,
        id: &str,
        added: &[github::Added],
    ) -> Option<(String, Vec<alone::Offer>)> {
        (self.project == id).then(|| (self.said.clone(), alone::now(&self.alone, added)))
    }
}

/// Where the search for a project's suggestions stands.
#[derive(Default)]
pub(super) struct Looking {
    /// The project looked at off the UI thread, by its page id.
    pub(super) running: Option<String>,
    done: std::sync::Arc<std::sync::Mutex<Option<Looked>>>,
    /// The project whose search failed, and why: not tried again before a click.
    failed: Option<(String, String)>,
}

impl Looking {
    /// Takes what the search gave, kept for its project; false: none just ended.
    fn take(&mut self) -> bool {
        let got = self.done.lock_or_recover().take();
        let Some((id, got)) = got else { return false };
        self.running = None;
        self.failed = match got.and_then(|found| suggest::keep(&id, found)) {
            Ok(()) => None,
            Err(e) => Some((id, e)),
        };
        true
    }
}

/// What a search gave, for a project.
type Looked = (String, Result<Vec<Kept>, String>);

/// A skill suggested.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    name: String,
    /// Its author and its repository.
    from: String,
    /// Its author, its licence and its date.
    trust: String,
    /// Its files on GitHub, as they were checked.
    url: String,
    reason: String,
    /// What it says it does; empty: nothing more than `reason`.
    says: String,
}

/// What the block shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Card {
    pub lines: Vec<Line>,
    pub searching: bool,
    /// Skills suggested here are being added.
    pub adding: bool,
    /// Another addition runs: nothing can be added meanwhile.
    pub busy: bool,
    /// Why the search failed.
    pub error: Option<String>,
}

/// What the person asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Asked {
    Add(Vec<String>),
    /// « Pas utile ».
    Refuse(String),
    /// A skill's page on GitHub.
    Page(String),
    Again,
    Undo,
}

/// « 2 skills sont ajoutés et actifs dans ce projet : pdf, tdd. »
pub(super) fn done_label(names: &[String]) -> String {
    let all = joined(names, 6);
    match names.len() {
        1 => crate::trf!(
            "« {all} » est ajouté et actif dans ce projet.",
            "« {all} » is added and active in this project."
        ),
        n => crate::trf!(
            "{n} skills sont ajoutés et actifs dans ce projet : {all}.",
            "{n} skills are added and active in this project: {all}."
        ),
    }
}

/// `done_label` for the skills `brought`.
pub(super) fn said_added(brought: &[Brought]) -> String {
    let names = brought.iter().map(|k| k.fetched.name.clone());
    done_label(&names.collect::<Vec<_>>())
}

fn line_of(s: &Suggestion) -> Line {
    Line {
        name: s.name.clone(),
        from: format!("{} · {}", s.author, s.record.repo),
        trust: trust_line(&s.author, &s.record),
        url: s.record.url(),
        reason: s.reason.clone(),
        says: s.says.clone(),
    }
}

/// The names that leave a skill out of the suggestions for the project `id`
/// (`suggest::taken`), `installed` being the skills of the AIs' own folders.
pub(super) fn taken(s: &SkillAdd, installed: &[crate::skills::Skill], id: &str) -> HashSet<String> {
    let active = active_names(&active_skills(s, installed, id));
    suggest::taken(active, &s.added, &s.suggested.of(id).refused)
}

/// The block, as wide as the room.
pub(super) fn card(ui: &mut egui::Ui, c: &Card) -> Option<Asked> {
    let mut asked = None;
    let frame = kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        let free = !c.busy && !c.adding;
        let title = RichText::new(crate::tr!(
            "Suggestions pour ce projet",
            "Suggestions for this project"
        ))
        .font(typo::title(typo::CARD_TITLE))
        .color(palette::TEXT);
        // As high with or without its button.
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let n = c.lines.len();
            if n > 1 {
                let all = crate::trf!("Ajouter les {n}", "Add all {n}");
                let b = ui.add_enabled_ui(free, |ui| kit::button(ui, &all, true));
                if b.inner.clicked() {
                    let names = c.lines.iter().map(|l| l.name.clone());
                    asked = Some(Asked::Add(names.collect()));
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(title).truncate());
            });
        });
        asked = lines(ui, &c.lines, free).or(asked.take());
        if c.adding {
            waiting(ui, crate::tr!("Ajout en cours…", "Adding…"));
        }
        if c.searching {
            waiting(
                ui,
                crate::tr!(
                    "Recherche et contrôle de skills pour ce projet…",
                    "Looking for skills for this project and checking them…"
                ),
            );
        } else if let Some(e) = &c.error {
            let said = crate::tr!(
                "La recherche de suggestions n'a pas abouti. Tes skills marchent toujours.",
                "The search for suggestions didn't succeed. Your skills still work."
            );
            text(ui, said, 13.0, palette::TEXT);
            text(ui, e, typo::CAPTION, palette::TEXT_FAINT);
            if kit::button(ui, crate::tr!("Réessayer", "Try again"), false).clicked() {
                asked = Some(Asked::Again);
            }
        } else if c.lines.is_empty() && !c.adding {
            let said = crate::tr!(
                "Rien de plus à proposer pour ce projet cette semaine.",
                "Nothing more to suggest for this project this week."
            );
            text(ui, said, 13.0, palette::TEXT_SECOND);
        }
        let said = crate::tr!(
            "Orchestra envoie au catalogue skills.sh des mots généraux, comme le langage : ni le nom du projet, ni ton code, ni tes tâches. Le contrôle repère des signes connus : il ne prouve pas qu'un skill est sûr.",
            "Orchestra sends general words, such as the language, to the skills.sh catalog: never the project's name, your code or your tasks. The check finds known signs: it doesn't prove a skill is safe."
        );
        text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
    });
    asked
}

fn waiting(ui: &mut egui::Ui, said: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(16.0).color(palette::ACCENT_LIGHT));
        text(ui, said, 13.0, palette::TEXT_SECOND);
    });
}

/// The skills suggested, side by side when there is room.
fn lines(ui: &mut egui::Ui, all: &[Line], free: bool) -> Option<Asked> {
    let mut asked = None;
    if ui.available_width() < ROW_MIN_W {
        for l in all {
            ui.push_id(&l.name, |ui| {
                asked = line_ui(ui, l, free, false).or(asked.take());
            });
        }
        return asked;
    }
    // A lone one doesn't stretch over the whole row.
    let n = recommend::MAX as f32;
    let w = (ui.available_width() - (n - 1.0) * GAP) / n;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for l in all {
            ui.push_id(&l.name, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    asked = line_ui(ui, l, free, true).or(asked.take());
                });
            });
        }
    });
    asked
}

/// A skill suggested: its name, where it comes from, why, « Ajouter » and « Pas utile ».
/// `row`: beside others, as high as them.
fn line_ui(ui: &mut egui::Ui, l: &Line, free: bool, row: bool) -> Option<Asked> {
    let mut asked = None;
    let frame = egui::Frame::new()
        .fill(palette::AI_ROW)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        let name = RichText::new(&l.name)
            .font(typo::semibold(15.0))
            .color(palette::TEXT);
        let name = ui.add(egui::Label::new(name).truncate());
        if !l.says.is_empty() {
            let says = &l.says;
            name.on_hover_text(crate::trf!(
                "Son auteur en dit : {says}",
                "Its author says: {says}"
            ));
        }
        let from = RichText::new(&l.from)
            .font(typo::text(typo::CAPTION))
            .color(palette::TEXT_FAINT);
        let from = egui::Label::new(from)
            .truncate()
            .sense(egui::Sense::click());
        let trust = &l.trust;
        let from = ui.add(from).on_hover_text(crate::trf!(
            "{trust}\nVoir ses fichiers sur GitHub",
            "{trust}\nSee its files on GitHub"
        ));
        if from
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            asked = Some(Asked::Page(l.url.clone()));
        }
        let font = typo::text(13.0);
        let ink = palette::TEXT_SECOND;
        let w = ui.available_width();
        let mut job = egui::text::LayoutJob::simple(l.reason.clone(), font.clone(), ink, w);
        job.wrap.max_rows = 3;
        let top = ui.cursor().top();
        ui.add(egui::Label::new(job));
        if row {
            // The buttons of a row line up, whatever the reasons say.
            let three = ui.fonts_mut(|f| f.row_height(&font)) * 3.0;
            let used = ui.cursor().top() - top - ui.spacing().item_spacing.y;
            ui.add_space((three - used).max(0.0));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut button = |text: &str, named: String, on: bool, then: Asked| {
                let b = ui.add_enabled_ui(on, |ui| kit::button(ui, text, false));
                let info = || egui::WidgetInfo::labeled(egui::Role::Button, on, &named);
                b.inner.widget_info(info);
                if b.inner.clicked() {
                    asked = Some(then);
                }
            };
            let name = &l.name;
            button(
                crate::tr!("Ajouter", "Add"),
                crate::trf!("Ajouter « {name} »", "Add « {name} »"),
                free,
                Asked::Add(vec![name.clone()]),
            );
            button(
                crate::tr!("Pas utile", "Not useful"),
                crate::trf!("« {name} » : pas utile", "« {name} »: not useful"),
                true,
                Asked::Refuse(name.clone()),
            );
        });
    });
    asked
}

impl NotesApp {
    /// What the project `id` is made of, once its folder was read (`read_signals`).
    fn signals_of(&self, id: &str) -> Option<&Signals> {
        let s = &self.skill_add;
        let project = s.projects.iter().find(|p| p.id == id)?;
        let template = self.ws.page(id).and_then(|p| p.project.as_ref()?.template);
        let read = s.signals.as_ref()?;
        let here = read.folder == project.folder && read.template == template;
        here.then_some(&read.signals)
    }

    fn suggested_for(&self, id: &str) -> Option<Vec<Suggestion>> {
        let s = &self.skill_add;
        let signals = self.signals_of(id)?;
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
        let taken = taken(s, installed, id);
        let kept = s.suggested.of(id).found;
        Some(suggest::pick(
            signals,
            &self.ws.teams,
            &taken,
            &s.known,
            &kept,
        ))
    }

    /// The block for the project `id`; None: the person chooses alone, or no project is shown.
    pub(super) fn suggestions_card(&self, id: &str) -> Option<Card> {
        let s = &self.skill_add;
        if self.ws.settings.skill_suggest == SkillSuggest::Choose
            || !s.projects.iter().any(|p| p.id == id)
        {
            return None;
        }
        let found = self.suggested_for(id);
        let failed = s.looking.failed.as_ref().filter(|(p, _)| p == id);
        Some(Card {
            // Due: under way, or about to be.
            searching: found.is_none() || (failed.is_none() && s.suggested.due(id)),
            lines: found.iter().flatten().map(line_of).collect(),
            adding: s.bringing.as_ref().is_some_and(|b| b.project == id),
            busy: s.busy || s.bringing.is_some(),
            error: failed.map(|(_, e)| e.clone()),
        })
    }

    /// Starts a search for the project shown when the last is over a week old.
    pub(super) fn look_for_suggestions(&mut self, ctx: &egui::Context, shown: Option<&str>) {
        let Some(id) = shown else { return };
        let s = &self.skill_add;
        let failed = s.looking.failed.as_ref().is_some_and(|(p, _)| p == id);
        // The skills active there decide what is looked for: they must have been read.
        let Some((_, installed)) = &self.skills_seen else {
            return;
        };
        if self.ws.settings.skill_suggest == SkillSuggest::Choose
            || failed
            || s.looking.running.is_some()
            || s.auto.busy()
            || !s.suggested.due(id)
        {
            return;
        }
        let Some(signals) = self.signals_of(id).cloned() else {
            return;
        };
        let taken = taken(s, installed, id);
        let teams = self.ws.teams.clone();
        let (done, c, id) = (s.looking.done.clone(), ctx.clone(), id.to_string());
        self.skill_add.looking.running = Some(id.clone());
        std::thread::spawn(move || {
            let got = suggest::look(&signals, &teams, &taken);
            *done.lock_or_recover() = Some((id, got));
            c.request_repaint();
        });
    }

    /// Does what was `asked` on the block, for the project `id`.
    pub(super) fn suggestion_asked(&mut self, ctx: &egui::Context, id: &str, asked: Asked) {
        match asked {
            Asked::Add(names) => self.add_suggested(ctx, id, &names),
            Asked::Refuse(name) => {
                if let Err(e) = suggest::refuse(id, &name) {
                    self.fail(e);
                }
                self.skill_add.suggested = suggest::load();
            }
            Asked::Page(url) => {
                if let Err(e) = crate::opener::open_url(&url) {
                    self.fail(e);
                }
            }
            Asked::Again => self.skill_add.looking.failed = None,
            Asked::Undo => self.undo_gained(),
        }
    }

    /// Adds the skills suggested `names` for the project `id` only, fetched off the UI thread
    /// first.
    fn add_suggested(&mut self, ctx: &egui::Context, id: &str, names: &[String]) {
        if self.skill_add.busy || self.skill_add.bringing.is_some() {
            return;
        }
        let picked = self.suggested_for(id).unwrap_or_default().into_iter();
        let shown: Vec<Fetched> = picked
            .filter(|p| names.contains(&p.name))
            .map(|p| p.record)
            .collect();
        if shown.is_empty() {
            return;
        }
        let wanted = shown.iter().map(|r| (r.repo.clone(), r.path.clone()));
        let wanted = wanted.collect();
        self.fetch_to_add(ctx, id, wanted, shown, Asker::Screen);
    }

    /// Fetches the skills `wanted` (repository, folder) off the UI thread, to add them for the
    /// project `id` only: those whose check finds nothing, or only what is in `shown`.
    pub(super) fn fetch_to_add(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        wanted: Vec<(String, String)>,
        shown: Vec<Fetched>,
        asker: Asker,
    ) {
        let s = &mut self.skill_add;
        s.bringing = Some(Bringing {
            project: id.to_string(),
            shown,
            asker,
        });
        let (done, c) = (s.brought.clone(), ctx.clone());
        std::thread::spawn(move || {
            let got = github::preview_folders(&wanted, &github::store_dir());
            *done.lock_or_recover() = Some(got);
            c.request_repaint();
        });
    }

    /// Ends the search and the addition running, once they are done. Each frame, whatever the
    /// screen: the person may have left it meanwhile, and a search never ended would hold back
    /// those of `auto`.
    pub(in crate::app) fn suggestions_tick(&mut self) {
        if self.skill_add.looking.take() {
            self.skill_add.known = trust::load();
            self.skill_add.suggested = suggest::load();
        }
        let got = self.skill_add.brought.lock_or_recover().take();
        let Some(got) = got else { return };
        let Some(bringing) = self.skill_add.bringing.take() else {
            return;
        };
        match got {
            Ok(pending) => self.bring(bringing, pending),
            // Nobody waits for it: tried again later.
            Err(_) if matches!(bringing.asker, Asker::Alone(_)) => {}
            Err(e) => self.fail(crate::trf!(
                "Les skills ne sont pas ajoutés : {e}",
                "The skills aren't added: {e}"
            )),
        }
    }

    /// Installs what was fetched (`pending`), and switches it on for the project: only what is
    /// still as the person saw it.
    fn bring(&mut self, b: Bringing, mut pending: Pending) {
        let alone = matches!(b.asker, Asker::Alone(_));
        if alone {
            // Chosen otherwise since.
            if self.ws.settings.skill_suggest != SkillSuggest::Auto {
                return;
            }
            // Come into Orchestra since: the person's own copy, to be left alone.
            let free = |k: &github::Staged| {
                k.replaces.is_empty() && crate::skills::auto::may_switch_on(&k.fetched)
            };
            pending.skills.retain(free);
        }
        // Read now: the skills or the folders may have changed since the click.
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let s = &mut self.skill_add;
        s.for_project = None;
        let Some(folder) = s.projects.iter().find(|p| p.id == b.project) else {
            if !alone {
                self.fail(crate::tr!(
                    "Le dossier de ce projet n'est plus sur cet ordinateur : aucun skill n'est ajouté.",
                    "This project's folder is no longer on this computer: no skill is added."
                ));
            }
            return;
        };
        let folder = folder.folder.clone();
        let store = github::store_dir();
        let mut failed = Vec::new();
        let mut here: Vec<(PathBuf, bool)> = Vec::new();
        if !pending.missing.is_empty() {
            let names = pending.missing.join(", ");
            failed.push(crate::trf!(
                "Introuvable dans son dépôt : {names}",
                "Not found in its repository: {names}"
            ));
        }
        let new = recommend::take_changed(&mut pending, &b.shown);
        let mut changed: Vec<String> = new.iter().map(|f| f.name.clone()).collect();
        if !new.is_empty() {
            // No longer suggested.
            let forgotten = suggest::forget(&b.project, &new);
            failed.extend(forgotten.and_then(|()| trust::keep(new)).err());
        }
        // Come into Orchestra since the click: that copy is kept as it is.
        pending.skills.retain(|k| match k.replaces.first() {
            Some((dir, _)) => {
                here.push((store.join(dir), false));
                false
            }
            None => true,
        });
        if !pending.skills.is_empty() {
            match pending.install() {
                Ok(added) => here.extend(added.into_iter().map(|a| (a.dir, true))),
                Err(e) => failed.push(e),
            }
        }
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let s = &mut self.skill_add;
        let mut brought: Vec<Brought> = Vec::new();
        for (dir, fresh) in here {
            let Some(a) = s.added.iter().find(|a| a.dir == dir) else {
                continue;
            };
            let name = &a.fetched.name;
            if !recommend::as_shown(&a.fetched, &b.shown) {
                changed.push(name.clone());
                continue;
            }
            let scan = a.fetched.scan.as_ref();
            match link::switch_on_in_project(&dir, scan, false, &folder) {
                Ok(_) => brought.push(Brought {
                    fetched: a.fetched.clone(),
                    dir,
                    fresh,
                }),
                Err(why) => {
                    failed.push(refused_note(name, &why));
                    // Nothing is left of an addition that didn't work.
                    if fresh && let Err(e) = link::uninstall(&store, &dir, &[]) {
                        failed.push(e);
                    }
                }
            }
        }
        if !changed.is_empty() {
            let names = joined(&changed, 6);
            failed.push(crate::trf!(
                "Changé depuis son contrôle de sécurité, donc pas ajouté : {names}.",
                "Changed since its security check, so not added: {names}."
            ));
        }
        s.known = trust::load();
        s.suggested = suggest::load();
        if !brought.is_empty() {
            match b.asker {
                Asker::Screen => {
                    let said = said_added(&brought);
                    let skills = brought.into_iter().map(|k| (k.dir, k.fresh)).collect();
                    self.gained(Some(b.project), said, skills);
                }
                Asker::Message(id) => self.added_from_message(&id, &brought),
                Asker::Alone(a) => self.switched_on_alone(&b.project, a, brought),
            }
        }
        self.relist_skills();
        if alone {
            return;
        }
        for e in failed {
            self.fail(e);
        }
    }

    /// Keeps on the screen what was just added for `project` (None: for all of them), as
    /// `said`, to be undone, each skill with its box for the autonomous sessions.
    pub(super) fn gained(
        &mut self,
        project: Option<String>,
        said: String,
        skills: Vec<(PathBuf, bool)>,
    ) {
        if !matches!(self.view, View::Skills) {
            self.ack(said.clone());
        }
        let s = &mut self.skill_add;
        let offer = |(dir, fresh): &(PathBuf, bool)| {
            let a = s.added.iter().find(|a| a.dir == *dir)?;
            alone::Offer::new(a, *fresh)
        };
        let alone = skills.iter().filter_map(offer).collect();
        s.gained = Some(Gained {
            project: project.unwrap_or_default(),
            said,
            skills,
            alone,
        });
    }

    /// What was `asked` on the boxes of the skills last added.
    pub(super) fn gained_alone(&mut self, asked: alone::Asked) {
        let Some(gained) = &mut self.skill_add.gained else {
            return;
        };
        match asked {
            alone::Asked::Tick(dir, on) => {
                if let Some(o) = gained.alone.iter_mut().find(|o| o.dir == dir) {
                    o.on = on;
                }
            }
            alone::Asked::Confirm => {
                let offers = gained.alone.clone();
                self.confirm_alone(&offers);
            }
        }
    }

    /// Confirms the box of the only skill last added as the person answered it, `shown`; nothing
    /// when that skill wasn't switched on.
    pub(super) fn confirm_gained(&mut self, shown: alone::Offer) {
        let gained = self.skill_add.gained.as_mut();
        let kept = gained.and_then(|g| g.alone.iter_mut().find(|o| o.dir == shown.dir));
        if let Some(kept) = kept {
            *kept = shown;
            self.gained_alone(alone::Asked::Confirm);
        }
    }

    /// « Annuler »: the skills last added are taken back from the project.
    pub(super) fn undo_gained(&mut self) {
        let Some(mut gained) = self.skill_add.gained.take() else {
            return;
        };
        if self.take_back_skills(&gained.project, &mut gained.skills) {
            self.take_back_alone(&gained.alone);
        } else {
            self.skill_add.gained = Some(gained);
        }
    }

    /// Takes `skills` (their folders in Orchestra, with whether their copy was made for the
    /// project `id`; empty: for all projects) back from it, says what it gave, and leaves there
    /// those that couldn't be; whether none is left.
    pub(super) fn take_back_skills(&mut self, id: &str, skills: &mut Vec<(PathBuf, bool)>) -> bool {
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let s = &mut self.skill_add;
        s.for_project = None;
        let everywhere = id.is_empty();
        let mut here = everywhere.then(link::user_roots);
        let mut elsewhere = if everywhere {
            Vec::new()
        } else {
            link::user_roots()
        };
        for p in &s.projects {
            if p.id == id {
                here = Some(link::project_roots(&p.folder));
            } else {
                elsewhere.extend(link::project_roots(&p.folder));
            }
        }
        let Some(here) = here else {
            self.fail(crate::tr!(
                "Le dossier de ce projet n'est plus sur cet ordinateur : rien n'est changé.",
                "This project's folder is no longer on this computer: nothing is changed."
            ));
            return false;
        };
        let store = github::store_dir();
        let mut failed = Vec::new();
        skills.retain(|(dir, fresh)| {
            // Removed from Orchestra since: nothing to take back.
            let Some(a) = s.added.iter().find(|a| a.dir == *dir) else {
                return false;
            };
            let name = &a.fetched.name;
            let Err(e) = link::take_back(&store, dir, *fresh, &here, &elsewhere) else {
                s.updates.remove(dir);
                return false;
            };
            failed.push(crate::trf!(
                "« {name} » n'est pas retiré : {e}",
                "« {name} » isn't removed: {e}"
            ));
            true
        });
        let all = failed.is_empty();
        if all {
            self.ack(if everywhere {
                crate::tr!(
                    "Le skill ajouté est retiré.",
                    "The skill added is taken back."
                )
            } else {
                crate::tr!(
                    "Les skills ajoutés sont retirés de ce projet.",
                    "The skills added are taken back from this project."
                )
            });
        }
        self.relist_skills();
        for e in failed {
            self.fail(e);
        }
        all
    }

    /// Lists the skills again at once, after some came or went.
    pub(super) fn relist_skills(&mut self) {
        let projects = self.project_folders();
        self.read_added_skills(projects);
        self.skills_seen = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn line(name: &str) -> Line {
        Line {
            name: name.into(),
            from: "Anthropic · anthropics/skills".into(),
            trust: "Anthropic · licence MIT".into(),
            url: format!("https://github.com/anthropics/skills/tree/0/skills/{name}"),
            reason: "Pour la sécurité du code. Le projet est écrit en Rust.".into(),
            says: String::new(),
        }
    }

    fn three() -> Card {
        Card {
            lines: vec![line("pdf"), line("tdd"), line("wizard")],
            ..Default::default()
        }
    }

    type State = (bool, Card, Option<Asked>);

    fn harness(card: Card, w: f32) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([w, 700.0]).build_ui_state(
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
        h.run_steps(4);
        h
    }

    fn click(h: &mut Harness<'static, State>, label: &str) -> Option<Asked> {
        h.get_by_label(label).click();
        h.run_steps(4);
        h.state_mut().2.take()
    }

    #[test]
    fn a_skill_is_added_or_refused_and_all_can_be_added() {
        let mut h = harness(three(), 1100.0);
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            click(&mut h, "Ajouter « tdd »"),
            Some(Asked::Add(names(&["tdd"])))
        );
        h.run_steps(24);
        assert_eq!(
            click(&mut h, "« wizard » : pas utile"),
            Some(Asked::Refuse("wizard".into()))
        );
        h.run_steps(24);
        assert_eq!(
            click(&mut h, "Ajouter les 3"),
            Some(Asked::Add(names(&["pdf", "tdd", "wizard"])))
        );
        // Of a single one, its own button is enough.
        let one = Card {
            lines: vec![line("pdf")],
            ..Default::default()
        };
        let h = harness(one, 1100.0);
        h.get_by_label("Ajouter « pdf »");
        assert!(h.query_by_label("Ajouter les 1").is_none());
    }

    /// Side by side with their buttons in line when there is room, one under the other if not.
    #[test]
    fn the_cards_follow_the_room() {
        let mut card = three();
        card.lines[1].reason = "Court.".into();
        let rects = |w: f32| {
            let h = harness(card.clone(), w);
            ["pdf", "tdd", "wizard"].map(|n| h.get_by_label(&format!("Ajouter « {n} »")).rect())
        };
        let [a, b, c] = rects(1100.0);
        assert!(a.right() < b.left() && b.right() < c.left());
        assert!((a.top() - b.top()).abs() < 1.0 && (b.top() - c.top()).abs() < 1.0);
        let [a, b, c] = rects(500.0);
        assert!(a.bottom() < b.top() && b.bottom() < c.top());
        assert_eq!(a.left(), b.left());
    }

    /// Where a skill comes from is always written, and opens its files.
    #[test]
    fn the_author_and_the_repository_show() {
        let mut h = harness(
            Card {
                lines: vec![line("pdf")],
                ..Default::default()
            },
            1100.0,
        );
        let page = click(&mut h, "Anthropic · anthropics/skills");
        assert_eq!(page, Some(Asked::Page(line("pdf").url)));
    }

    #[test]
    fn nothing_is_added_while_another_addition_runs() {
        let mut h = harness(
            Card {
                adding: true,
                busy: true,
                ..three()
            },
            1100.0,
        );
        h.get_by_label("Ajout en cours…");
        assert_eq!(click(&mut h, "Ajouter les 3"), None);
        h.run_steps(24);
        assert_eq!(click(&mut h, "Ajouter « pdf »"), None);
    }

    #[test]
    fn the_block_says_where_the_search_stands() {
        let nothing = "Rien de plus à proposer pour ce projet cette semaine.";
        let mut h = harness(Card::default(), 1100.0);
        h.get_by_label(nothing);
        h.state_mut().1.searching = true;
        h.run_steps(4);
        assert!(h.query_by_label(nothing).is_none());
        h.get_by_label("Recherche et contrôle de skills pour ce projet…");
        h.state_mut().1 = Card {
            error: Some("hors ligne".into()),
            ..Default::default()
        };
        h.run_steps(4);
        assert!(h.query_by_label(nothing).is_none());
        h.get_by_label("La recherche de suggestions n'a pas abouti. Tes skills marchent toujours.");
        h.get_by_label("hors ligne");
        assert_eq!(click(&mut h, "Réessayer"), Some(Asked::Again));
    }

    #[test]
    fn a_search_that_ended_no_longer_runs() {
        let mut l = Looking {
            running: Some("p".into()),
            ..Default::default()
        };
        assert!(!l.take());
        assert_eq!(l.running.as_deref(), Some("p"), "still going");
        *l.done.lock_or_recover() = Some(("p".into(), Err("hors ligne".into())));
        assert!(l.take());
        assert_eq!(l.running, None);
        assert_eq!(l.failed, Some(("p".into(), "hors ligne".into())));
    }

    #[test]
    fn what_was_added_is_said() {
        assert_eq!(
            done_label(&["pdf".into(), "tdd".into()]),
            "2 skills sont ajoutés et actifs dans ce projet : pdf, tdd."
        );
    }
}
