//! The tasks an answer proposes (`sync::proposed`), in a violet card under it: each with its
//! box, its title, its team and its details, all of which the person can change. Nothing joins a
//! project without a click. Once they are added, the card gives way to the links to them. They
//! can also be drawn first, or the idea debated (onward.rs).
//!
//! What was proposed, changed and added is kept with the exchange (`SavedExchange::proposal`).

use super::*;
use crate::app::chat_history::SavedChat;
use crate::app::nav_column::NavTeam;
use crate::app::projects::{TEAM_H, TEAM_W, no_team, pick_box, team_button, team_menu};
use crate::model::Team;
use crate::project::{Project, SOURCE_ACCEPTED, Step, StepStatus};
use crate::sync::proposed::Proposed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// « Annuler » takes the tasks added away again for this long.
const UNDO_MS: u64 = 10 * 60 * 1000;
/// Under this width, a task's team and « Détails » go under its title.
const SIDE_BY_SIDE: f32 = 560.0;
/// The room of « Détails ▾ » beside the team.
const DETAILS_W: f32 = 84.0;
/// The box of a task and the room after it.
const BOX_ROOM: f32 = 30.0;

/// A task proposed, as the person left it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub title: String,
    /// The team's id; empty: none.
    pub team: String,
    pub details: String,
    /// The person's own choice; None: ticked, unless the project has this task already.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep: Option<bool>,
    /// The step it became (empty: not added), and when.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub step: String,
    pub added: u64,
}

/// What an answer proposes. Empty: nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proposal {
    #[serde(deserialize_with = "crate::lenient::vec")]
    pub tasks: Vec<Task>,
    /// The project they go to: the one chosen for those of a general question, and the one that
    /// has them once added.
    pub project: String,
    /// Added or turned down: the card is folded.
    pub closed: bool,
    /// « Dessiner d'abord »: the Design team's step, which the tasks added with it wait for
    /// (empty: none), and when.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design: String,
    #[serde(skip_serializing_if = "crate::app::ask_ui::onward::never")]
    pub drawn: u64,
    /// « Lancer un débat »: the debate opened on the idea (`Debate::id`; empty: none).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub debate: String,
}

/// What a click on the card asks, once what the person changed is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Then {
    #[default]
    Nothing,
    /// The tasks ticked join their project.
    Add,
    /// The same, after a mockup.
    Draw,
    /// The idea is debated.
    Debate,
}

impl Proposal {
    /// What the AI `found` to propose; the teams it names are among `teams`, else none.
    pub fn of(found: Vec<Proposed>, teams: &[Team]) -> Proposal {
        let team = |name: &str| {
            let name = name.trim().to_lowercase();
            let t = teams.iter().find(|t| t.name.trim().to_lowercase() == name);
            t.map(|t| t.id.clone()).unwrap_or_default()
        };
        let task = |p: Proposed| Task {
            team: team(&p.team),
            title: p.title,
            details: p.details,
            ..Default::default()
        };
        Proposal {
            tasks: found.into_iter().map(task).collect(),
            ..Default::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// The steps added last, to take away again at `now`; none once it is too late, or once one
    /// of them is gone, begun or finished. Those that wait for a mockup have no time limit.
    fn undoable(&self, pr: &Project, now: u64) -> Vec<String> {
        let last = self.tasks.iter().map(|t| t.added).max().unwrap_or_default();
        let drawing = self.drawn == last;
        if last == 0 || !drawing && now.saturating_sub(last) > UNDO_MS {
            return vec![];
        }
        let batch = self.tasks.iter().filter(|t| t.added == last);
        let mut ids: Vec<String> = batch.map(|t| t.step.clone()).collect();
        if drawing && !ids.contains(&self.design) {
            ids.push(self.design.clone());
        }
        let still = |id: &String| {
            let s = pr.steps.iter().find(|s| s.id == *id);
            // Once its mockups came, a step is to do again, but it was begun.
            let new = |s: &Step| s.held_by.is_empty() && s.mockups.is_none() && !s.awaiting_merge();
            s.is_some_and(|s| s.status == StepStatus::Todo && new(s))
        };
        if ids.iter().all(still) { ids } else { vec![] }
    }
}

/// The words of a title that say what it is about.
fn said_words(title: &str) -> BTreeSet<String> {
    const SMALL: [&str; 20] = [
        "le", "la", "les", "l", "un", "une", "des", "du", "de", "d", "et", "à", "au", "aux", "en",
        "the", "a", "an", "of", "to",
    ];
    let low = title.to_lowercase();
    let words = low.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|w| !w.is_empty() && !SMALL.contains(w))
        .map(str::to_string)
        .collect()
}

/// The step of `pr` that already says what `title` does, to nearly the same words; an open one
/// before a finished one.
fn twin<'a>(pr: &'a Project, title: &str) -> Option<&'a Step> {
    let mine = said_words(title);
    let same = |s: &&Step| {
        let other = said_words(&s.title);
        let common = mine.intersection(&other).count();
        common > 0 && 20 * common >= 9 * (mine.len() + other.len())
    };
    let found = pr.steps.iter().filter(same);
    found.min_by_key(|s| s.status == StepStatus::Done)
}

/// Whether `t` is to be added to `pr`, when it isn't yet.
pub(super) fn ticked(t: &Task, pr: Option<&Project>) -> bool {
    let free = || pr.is_none_or(|pr| twin(pr, &t.title).is_none());
    t.step.is_empty() && t.keep.unwrap_or_else(free)
}

/// The project the tasks `p` proposed in a conversation on `about` go to: its own, else the one
/// chosen. None: still to choose.
pub(super) fn target<'a>(ws: &'a Workspace, about: &str, p: &Proposal) -> Option<&'a Page> {
    let chosen = || ws.page(&p.project).filter(|x| x.project.is_some());
    ws.project_of(about).or_else(chosen).filter(|x| !x.trashed)
}

/// Why nothing can be added to `pr` (None: no project chosen yet), if so. `reader`: the person
/// only reads this space.
pub(super) fn refusal(pr: Option<&Project>, reader: bool) -> Option<&'static str> {
    if reader {
        return Some(crate::tr!(
            "Tu es lecteur dans cet espace : tu ne peux pas y ajouter de tâches.",
            "You are a reader in this space: you can't add tasks to it."
        ));
    }
    pr.is_some_and(|pr| pr.read_only).then_some(crate::tr!(
        "Ce projet est en lecture seule : rien ne peut y être ajouté.",
        "This project is read-only: nothing can be added to it."
    ))
}

/// Adds the tasks ticked in exchange `at` of conversation `c` to their project; how many. Err:
/// why none was, nothing changed.
pub(in crate::app) fn add(
    ws: &mut Workspace,
    c: &mut SavedChat,
    at: usize,
    reader: bool,
    now: u64,
) -> Result<usize, String> {
    let gone = || crate::tr!("Choisis d'abord un projet.", "Choose a project first.").to_string();
    let p = &mut c.exchanges.get_mut(at).ok_or_else(gone)?.proposal;
    let id = target(ws, &c.project, p).ok_or_else(gone)?.id.clone();
    let teams = ws.teams.clone();
    let page = ws.page_mut(&id).ok_or_else(gone)?;
    let pr = page.project.as_mut().ok_or_else(gone)?;
    if let Some(why) = refusal(Some(pr), reader) {
        return Err(why.into());
    }
    // Chosen before any is added: the first one isn't the twin of the next.
    let chosen: Vec<bool> = p
        .tasks
        .iter()
        .map(|t| ticked(t, Some(pr)) && !t.title.trim().is_empty())
        .collect();
    let mut n = 0;
    for (t, _) in p.tasks.iter_mut().zip(chosen).filter(|(_, on)| *on) {
        t.step = pr.add_step(&t.title, SOURCE_ACCEPTED);
        t.added = now;
        pr.set_step_description(&t.step, &t.details);
        let team = teams.iter().find(|x| x.id == t.team);
        pr.set_step_team(&t.step, team.map(|x| x.id.as_str()));
        c.tasks.push(t.step.clone());
        n += 1;
    }
    if n > 0 {
        p.project = id;
        p.closed = true;
        page.touch();
    }
    Ok(n)
}

/// Takes away the tasks exchange `at` of conversation `c` added last, and proposes them again;
/// how many.
pub(in crate::app) fn undo(ws: &mut Workspace, c: &mut SavedChat, at: usize, now: u64) -> usize {
    let Some(p) = c.exchanges.get_mut(at).map(|e| &mut e.proposal) else {
        return 0;
    };
    let Some(page) = ws.page_mut(&p.project) else {
        return 0;
    };
    let Some(pr) = page.project.as_mut().filter(|pr| !pr.read_only) else {
        return 0;
    };
    let ids = p.undoable(pr, now);
    let groups: BTreeSet<String> = {
        let mine = pr.steps.iter().filter(|s| ids.contains(&s.id));
        mine.filter_map(|s| s.group_id.clone()).collect()
    };
    for id in &ids {
        pr.remove_step(id);
    }
    for g in &groups {
        pr.remove_empty_group(g);
    }
    if !ids.is_empty() {
        if ids.contains(&p.design) {
            p.design.clear();
            p.drawn = 0;
        }
        page.touch();
        for t in p.tasks.iter_mut().filter(|t| ids.contains(&t.step)) {
            t.step.clear();
            t.added = 0;
            t.keep = Some(true);
        }
        p.closed = false;
        c.tasks.retain(|id| !ids.contains(id));
    }
    ids.len()
}

/// What exchange `at` of conversation `c` proposes, if anything: the card, or what became of it.
pub(super) fn show(ui: &mut egui::Ui, c: &SavedChat, at: usize, data: &Data) -> Option<Act> {
    let p = &c.exchanges.get(at)?.proposal;
    if p.is_empty() {
        return None;
    }
    let act = if p.closed {
        folded(ui, c, at, p, data)
    } else {
        card(ui, c, at, p, data)
    };
    let debated = onward::debated(ui, c, at, data);
    act.or(debated)
}

/// « Ajouter les 3 tâches ».
fn add_label(n: usize) -> String {
    match n {
        0 => crate::tr!("Ajouter", "Add").into(),
        1 => crate::tr!("Ajouter la tâche", "Add the task").into(),
        n => crate::trf!("Ajouter les {n} tâches", "Add the {n} tasks"),
    }
}

/// « Je propose 3 tâches »: those not added yet, to change and to tick.
fn card(ui: &mut egui::Ui, c: &SavedChat, at: usize, p: &Proposal, data: &Data) -> Option<Act> {
    let mut next = p.clone();
    let mut then = Then::Nothing;
    let page = target(data.ws, &c.project, p);
    let pr = page.and_then(|x| x.project.as_ref());
    let why = refusal(pr, data.reader);
    let frame = kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let n = p.tasks.iter().filter(|t| t.step.is_empty()).count();
        let s = crate::i18n::plural(n);
        let head = crate::trf!("Je propose {n} tâche{s}", "I propose {n} task{s}");
        words(ui, &head, typo::semibold(typo::CARD_TITLE), palette::TEXT);
        if data.ws.project_of(&c.project).is_none() {
            place(ui, data, page, &mut next);
        }
        for (i, t) in next.tasks.iter_mut().enumerate() {
            if t.step.is_empty() {
                let open = egui::Id::unique(("ask-proposal-details", &c.id, at, i));
                ui.push_id(i, |ui| row(ui, t, pr, &data.ws.teams, open));
            }
        }
        if let Some(why) = why {
            words(ui, why, typo::text(13.0), palette::BLOCKED);
        }
        let ways = onward::Ways::of(&next, pr, data);
        ui.horizontal_wrapped(|ui| {
            let chosen = || next.tasks.iter().filter(|t| ticked(t, pr));
            let titled = chosen().all(|t| !t.title.trim().is_empty());
            let n = chosen().count();
            let ready = n > 0 && titled && pr.is_some() && why.is_none();
            let button = |ui: &mut egui::Ui| kit::button(ui, &add_label(n), true);
            let wants = if pr.is_none() {
                crate::tr!("Choisis d'abord un projet", "Choose a project first")
            } else if let Some(why) = why {
                why
            } else if n == 0 {
                crate::tr!("Coche au moins une tâche", "Tick at least one task")
            } else {
                crate::tr!("Une tâche n'a pas de titre", "A task has no title")
            };
            let button = ui.add_enabled_ui(ready, button).inner;
            if button.on_disabled_hover_text(wants).clicked() {
                then = Then::Add;
            }
            if let Some(way) = ways.buttons(ui, (!ready).then_some(wants), why) {
                then = way;
            }
            let cancel = crate::tr!("Annuler", "Cancel");
            if kit::button(ui, cancel, false).clicked() {
                next.closed = true;
            }
        });
        ways.cost(ui);
    });
    (then != Then::Nothing || next != *p).then(|| Act::Proposal {
        chat: c.id.clone(),
        at,
        proposal: Box::new(next),
        then,
    })
}

/// « Dans quel projet les mettre ? », for the tasks of a question about no project.
fn place(ui: &mut egui::Ui, data: &Data, page: Option<&Page>, next: &mut Proposal) {
    let projects = data.projects();
    if projects.is_empty() {
        let none = crate::tr!(
            "Crée d'abord un projet pour y mettre ces tâches.",
            "Create a project first to put these tasks in."
        );
        return words(ui, none, typo::text(13.0), palette::BLOCKED);
    }
    ui.horizontal_wrapped(|ui| {
        let ask = crate::tr!(
            "Dans quel projet les mettre ?",
            "Which project do they go to?"
        );
        ui.label(
            RichText::new(ask)
                .font(typo::text(typo::TEXT))
                .color(palette::TEXT),
        );
        let name = page.map(|x| crate::richtext::one_line(&x.display_title(), 26));
        let color = name.as_ref().map(|n| crate::app::side::person_color(n));
        let shown =
            name.unwrap_or_else(|| crate::tr!("Choisir un projet", "Choose a project").into());
        let button = kit::choice_button(ui, &format!("{shown} ▾"), color);
        menu::show_wide(&button, PROJECTS_W, |m| {
            for (id, name) in &projects {
                if m.choice(Item::new(name), page.is_some_and(|x| x.id == *id)) {
                    next.project = id.clone();
                }
            }
        });
    });
}

/// A field without a frame for `text`, `w` wide, its one line centred on the buttons beside it.
fn title_field(ui: &mut egui::Ui, text: &mut String, w: f32, on: bool) {
    let font = typo::medium(typo::TEXT);
    let line = ui.fonts_mut(|f| f.row_height(&font));
    let margin = egui::Margin::symmetric(0, ((TEAM_H - line) / 2.0) as i8);
    let ink = if on {
        palette::TEXT
    } else {
        palette::TEXT_SECOND
    };
    let field = egui::TextEdit::multiline(text)
        .id_salt("title")
        .frame(egui::Frame::NONE.inner_margin(margin))
        .font(font)
        .text_color(ink)
        .desired_rows(1)
        // Enter writes nothing: a title is one line of text.
        .return_key(None)
        .desired_width(w);
    let r = ui.add(field);
    say(ui, &r, crate::tr!("Titre de la tâche", "Title of the task"));
}

/// The name of a field for the screen readers, which keep its text.
fn say(ui: &egui::Ui, field: &egui::Response, name: &str) {
    ui.ctx()
        .accesskit_node_builder(field.id, |n| n.set_label(name));
}

/// Task `t`: its box, its title, its team and « Détails », which unfolds them (kept at `open`).
/// Under it, the step of `pr` that is the same already.
fn row(ui: &mut egui::Ui, t: &mut Task, pr: Option<&Project>, teams: &[Team], open: egui::Id) {
    let on = ticked(t, pr);
    let mut unfolded = ui.data(|d| d.get_temp::<bool>(open)).unwrap_or_default();
    let frame = egui::Frame::new()
        .fill(palette::AI_ROW)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(10, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
        let beside = ui.available_width() >= SIDE_BY_SIDE;
        ui.horizontal_top(|ui| {
            let middle = egui::Layout::left_to_right(egui::Align::Center);
            let size = egui::vec2(BOX_ROOM - 10.0, TEAM_H);
            ui.allocate_ui_with_layout(size, middle, |ui| {
                ui.set_min_height(TEAM_H);
                if pick_box(ui, on, None, &t.title) {
                    t.keep = Some(!on);
                }
            });
            let team = if teams.is_empty() { 0.0 } else { TEAM_W + 10.0 };
            let after = if beside { team + DETAILS_W + 10.0 } else { 0.0 };
            let w = (ui.available_width() - after).max(80.0);
            title_field(ui, &mut t.title, w, on);
            if beside {
                choices(ui, t, teams, &mut unfolded);
            }
        });
        if !beside {
            ui.horizontal(|ui| {
                ui.add_space(BOX_ROOM - 10.0);
                choices(ui, t, teams, &mut unfolded);
            });
        }
        if let Some(s) = pr.and_then(|pr| twin(pr, &t.title)) {
            let title = crate::richtext::one_line(&s.title, 120);
            let said = if s.status == StepStatus::Done {
                crate::trf!(
                    "Existe déjà, finie : « {title} »",
                    "Already there, finished: « {title} »"
                )
            } else {
                crate::trf!(
                    "Existe déjà, ouverte : « {title} »",
                    "Already there, open: « {title} »"
                )
            };
            // Under the title, not under the box.
            let under = egui::Margin {
                left: BOX_ROOM as i8,
                ..Default::default()
            };
            egui::Frame::new().inner_margin(under).show(ui, |ui| {
                words(ui, &said, typo::text(12.5), palette::BLOCKED);
            });
        }
        if unfolded {
            let hint = crate::tr!(
                "Constat, fichiers, résultat attendu, cas à tester…",
                "What there is, files, expected result, cases to test…"
            );
            let field = egui::TextEdit::multiline(&mut t.details)
                .id_salt("details")
                .hint_text(faces::hint(ui, hint))
                .font(typo::text(13.0))
                .text_color(palette::TEXT)
                .background_color(palette::CARD)
                .desired_rows(3)
                .desired_width(f32::INFINITY);
            let r = ui.add(field);
            say(
                ui,
                &r,
                &crate::trf!("Détails de « {} »", "Details of « {} »", t.title),
            );
        }
    });
    ui.data_mut(|d| d.insert_temp(open, unfolded));
}

/// The team of `t`, to change, then « Détails ».
fn choices(ui: &mut egui::Ui, t: &mut Task, teams: &[Team], unfolded: &mut bool) {
    if !teams.is_empty() {
        let team = teams.iter().find(|x| x.id == t.team);
        let (color, name) = match team {
            Some(x) => (NavTeam::of(x).color, x.name.as_str()),
            None => (palette::TEXT_FAINT, no_team()),
        };
        let said = crate::trf!(
            "Équipe de « {} » : {name}",
            "Team of « {} »: {name}",
            t.title
        );
        let size = egui::vec2(TEAM_W, TEAM_H);
        let button = team_button(ui, size, (color, name, palette::TEXT), true, &said);
        if let Some(picked) = team_menu(&button, teams, team.map(|x| x.id.as_str())) {
            t.team = picked.unwrap_or_default();
        }
    }
    let label = crate::tr!("Détails", "Details");
    let mark = if *unfolded { "▾" } else { "▸" };
    let middle = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(DETAILS_W, TEAM_H), middle, |ui| {
        ui.set_min_height(TEAM_H);
        if crate::app::team_talk::small_button(ui, &format!("{label} {mark}")) {
            *unfolded = !*unfolded;
        }
    });
}

/// What became of the tasks proposed: links to those added, with « Annuler » for a while, and
/// the way back to the others.
fn folded(ui: &mut egui::Ui, c: &SavedChat, at: usize, p: &Proposal, data: &Data) -> Option<Act> {
    let mut act = None;
    let (added, rest): (Vec<&Task>, Vec<&Task>) = p.tasks.iter().partition(|t| !t.step.is_empty());
    let pr = data.page(&p.project).and_then(|x| x.project.as_ref());
    if added.is_empty() {
        let said = crate::tr!(
            "Tâches proposées écartées : rien n'a été ajouté.",
            "Proposed tasks turned down: nothing was added."
        );
        words(ui, said, typo::text(13.0), palette::TEXT_FAINT);
    } else {
        // The step of the Design team comes first, whether it was among those proposed or not.
        let mut links: Vec<(&str, &str)> = vec![];
        if !p.design.is_empty() {
            let drawing = added.iter().find(|t| t.step == p.design);
            let title = drawing.map_or(crate::tr!("Maquette", "Mockup"), |t| &t.title);
            links.push((&p.design, title));
        }
        let others = added.iter().filter(|t| t.step != p.design);
        links.extend(others.map(|t| (t.step.as_str(), t.title.as_str())));
        let (n, s) = (links.len(), crate::i18n::plural(links.len()));
        let name = data.name(&p.project).unwrap_or_default();
        let said = crate::trf!(
            "{n} tâche{s} ajoutée{s} au projet {name}",
            "{n} task{s} added to the project {name}"
        );
        let said = match pr.and_then(|pr| onward::drawing(p, pr)) {
            Some(first) => format!("{said}. {first}"),
            None => said,
        };
        let undoable = pr.filter(|pr| refusal(Some(pr), data.reader).is_none());
        let undoable = undoable.map(|pr| p.undoable(pr, crate::model::now_ms()));
        if undoable.is_some_and(|ids| !ids.is_empty()) {
            if kit::done_message(ui, &said) {
                let chat = c.id.clone();
                act = Some(Act::UndoTasks { chat, at });
            }
        } else {
            words(ui, &said, typo::text(13.0), palette::DONE);
        }
        for (id, title) in links {
            let step = pr.and_then(|pr| pr.steps.iter().find(|s| s.id == id));
            let Some(step) = step else {
                let gone = crate::trf!("{title} (supprimée)", "{title} (deleted)");
                words(ui, &gone, typo::text(13.0), palette::TEXT_FAINT);
                continue;
            };
            let link = RichText::new(&step.title)
                .font(typo::text(13.0))
                .color(palette::ACCENT_LIGHT);
            let link = ui.add(egui::Label::new(link).wrap().sense(egui::Sense::click()));
            link.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &step.title));
            let link = link.on_hover_cursor(egui::CursorIcon::PointingHand);
            if link
                .on_hover_text(crate::tr!("Ouvrir la tâche", "Open the task"))
                .clicked()
            {
                act = Some(Act::Step(p.project.clone(), step.id.clone()));
            }
            if step.id == p.design
                && crate::app::mockup_choice::received(ui, &p.project, step)
            {
                act = Some(Act::Mockups(p.project.clone(), step.id.clone()));
            }
        }
    }
    if !rest.is_empty() {
        let label = match rest.len() {
            1 => crate::tr!("Revoir la tâche non ajoutée", "See the task not added").to_string(),
            n => crate::trf!(
                "Revoir les {n} tâches non ajoutées",
                "See the {n} tasks not added"
            ),
        };
        if crate::app::team_talk::small_button(ui, &label) {
            act = Some(Act::Proposal {
                chat: c.id.clone(),
                at,
                proposal: Box::new(Proposal {
                    closed: false,
                    ..p.clone()
                }),
                then: Then::Nothing,
            });
        }
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::chat_history::SavedExchange;

    fn found(title: &str, team: &str, details: &str) -> Proposed {
        Proposed {
            title: title.into(),
            team: team.into(),
            details: details.into(),
        }
    }

    /// A space with the team « Tests », a project « Site » that has two tasks, and a
    /// conversation on `about` (None: on the project) whose answer proposes three.
    fn space(about: Option<&str>) -> (Workspace, SavedChat, String) {
        let mut ws = Workspace::default();
        ws.teams = vec![Team {
            id: "t1".into(),
            name: "Tests".into(),
            ..Default::default()
        }];
        let site = ws.create_project("Site", "/tmp/site");
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        pr.add_step("Export : ajouter un bouton PDF", "moi");
        let done = pr.add_step("Menu : ranger les pages", "moi");
        pr.set_step_status(&done, StepStatus::Done);
        let proposal = Proposal::of(
            vec![
                found("Export : ajouter le bouton PDF", "Design", ""),
                found("Tests : vérifier l'export", " tests ", "Un fichier vide."),
                found("Docs : décrire l'export", "", ""),
            ],
            &ws.teams,
        );
        let c = SavedChat {
            id: "c1".into(),
            project: about.unwrap_or(&site).into(),
            exchanges: vec![SavedExchange {
                proposal,
                ..Default::default()
            }],
            ..Default::default()
        };
        (ws, c, site)
    }

    fn project<'a>(ws: &'a Workspace, id: &str) -> &'a Project {
        ws.page(id).unwrap().project.as_ref().unwrap()
    }

    #[test]
    fn a_task_the_project_has_already_is_found_open_or_finished() {
        let (ws, ..) = space(None);
        let pr = &project(&ws, &ws.projects()[0].id);
        let has = |title: &str| twin(pr, title).map(|s| s.status);
        assert_eq!(
            has("export : Ajouter le bouton PDF."),
            Some(StepStatus::Todo)
        );
        assert_eq!(has("Menu : ranger les pages"), Some(StepStatus::Done));
        assert_eq!(has("Export : ajouter le bouton CSV"), None);
        assert_eq!(has(""), None);
    }

    #[test]
    fn the_tasks_ticked_join_the_project_whole_and_the_conversation_keeps_them() {
        let (mut ws, mut c, site) = space(None);
        assert_eq!(
            add(&mut ws, &mut c, 0, false, 100),
            Ok(2),
            "not the one already there"
        );
        let pr = project(&ws, &site);
        assert_eq!(pr.steps.len(), 4);
        let s = &pr.steps[2];
        assert_eq!(s.title, "Tests : vérifier l'export");
        assert_eq!(s.description, "Un fichier vide.");
        assert_eq!(s.team_id.as_deref(), Some("t1"));
        assert_eq!(s.source, SOURCE_ACCEPTED);
        assert_eq!(pr.steps[3].team_id, None);
        assert_eq!(c.tasks, [pr.steps[2].id.clone(), pr.steps[3].id.clone()]);
        assert_eq!(c.gave(), "2 tâches ajoutées");
        let p = &c.exchanges[0].proposal;
        assert!(p.closed && p.project == site && p.tasks[0].step.is_empty());
        // Never twice.
        assert_eq!(add(&mut ws, &mut c, 0, false, 200), Ok(0));
        // The one left, once the person wants it all the same.
        c.exchanges[0].proposal.tasks[0].keep = Some(true);
        assert_eq!(add(&mut ws, &mut c, 0, false, 300), Ok(1));
        assert_eq!(project(&ws, &site).steps.len(), 5);
    }

    #[test]
    fn undoing_takes_the_last_ones_away_unless_one_has_begun() {
        let (mut ws, mut c, site) = space(None);
        add(&mut ws, &mut c, 0, false, 100).unwrap();
        c.exchanges[0].proposal.tasks[0].keep = Some(true);
        add(&mut ws, &mut c, 0, false, 200).unwrap();
        assert_eq!(undo(&mut ws, &mut c, 0, 300), 1, "the last click only");
        assert_eq!(project(&ws, &site).steps.len(), 4);
        assert_eq!(c.tasks.len(), 2);
        let p = &c.exchanges[0].proposal;
        assert!(!p.closed && p.tasks[0].step.is_empty() && !p.tasks[1].step.is_empty());

        // Too late, or an AI is on it.
        assert_eq!(undo(&mut ws, &mut c, 0, 101 + UNDO_MS), 0);
        let id = c.tasks[0].clone();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        pr.set_step_status(&id, StepStatus::Doing);
        assert_eq!(undo(&mut ws, &mut c, 0, 300), 0);
        assert_eq!(project(&ws, &site).steps.len(), 4);
    }

    #[test]
    fn nothing_is_added_to_a_read_only_project_nor_by_a_reader() {
        let (mut ws, mut c, site) = space(None);
        let before = c.clone();
        assert!(
            add(&mut ws, &mut c, 0, true, 100)
                .unwrap_err()
                .contains("lecteur")
        );
        ws.page_mut(&site)
            .unwrap()
            .project
            .as_mut()
            .unwrap()
            .read_only = true;
        assert!(
            add(&mut ws, &mut c, 0, false, 100)
                .unwrap_err()
                .contains("lecture seule")
        );
        assert_eq!(project(&ws, &site).steps.len(), 2);
        assert_eq!(c, before);
    }

    #[test]
    fn the_tasks_of_a_general_question_wait_for_a_project() {
        let (mut ws, mut c, site) = space(Some(NO_PROJECT));
        assert!(
            add(&mut ws, &mut c, 0, false, 100)
                .unwrap_err()
                .contains("projet")
        );
        assert_eq!(project(&ws, &site).steps.len(), 2);
        c.exchanges[0].proposal.project = site.clone();
        assert_eq!(add(&mut ws, &mut c, 0, false, 100), Ok(2));
        // One gone since is to be chosen again.
        ws.page_mut(&site).unwrap().trashed = true;
        assert!(target(&ws, NO_PROJECT, &c.exchanges[0].proposal).is_none());
    }
}
