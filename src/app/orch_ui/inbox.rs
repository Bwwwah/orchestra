//! What the inbox works on, where the AIs' questions, the ends of their sessions and the
//! reports arrive. Its screen is in `screen`.

use super::*;

mod asks;
mod screen;
mod security;
mod settle;
mod story;
pub(in crate::app) use asks::AsksLook;
pub(in crate::app) use screen::show_message;
pub(in crate::app) use security::SecurityLook;
pub(in crate::app) use settle::Settling;

impl NotesApp {
    /// `save_answer` for the inbox message `id` (nothing if it is gone meanwhile).
    pub(in crate::app) fn save_answer_to(&mut self, id: &str, text: String) {
        if let Some(i) = self.ws.inbox.iter().position(|m| m.id == id) {
            self.save_answer(i, text);
        }
    }

    /// The person answers question `i` of the inbox (from the inbox or the project's page): kept with the question, read by the AI at the
    /// project's next state of play.
    pub(super) fn save_answer(&mut self, i: usize, text: String) {
        let Some(m) = self.ws.inbox.get_mut(i) else {
            return;
        };
        m.answer = text;
        m.answered_at = crate::model::now_ms();
        m.read = true;
        self.dirty_since.get_or_insert_with(Instant::now);
        self.ack(crate::tr!(
            "Réponse enregistrée : l'IA la verra au prochain état des lieux du projet.",
            "Answer saved: the AI will see it in the project's next state of play."
        ));
    }

    /// The finished sessions whose work is still in their copy while their end message is
    /// gone from the inbox (its links went with it): listed here, with the same links.
    /// Shown only when there is one; returns whether it was.
    pub(super) fn orphans_card(&mut self, ui: &mut egui::Ui, t: &Tone, actions: &mut Vec<Action>) -> bool {
        let busy = |id: &str| {
            self.orch.runs.iter().any(|l| l.id == id) || self.orch.to_main.iter().any(|x| x == id)
        };
        let list = orphan_copies(&self.ws.runs, &self.ws.inbox, busy, |w| {
            std::path::Path::new(w).is_dir()
        });
        if list.is_empty() {
            return false;
        }
        let confirm = self.copy_states();
        let mut act: Option<(String, &'static str)> = None;
        super::projects::card(ui, t, 0.0, |ui| {
            super::projects::card_title(
                ui,
                crate::tr!("Copies à traiter", "Copies to deal with"),
                &list.len().to_string(),
                t,
            );
            for &i in &list {
                let r = &self.ws.runs[i];
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(&r.title).font(semibold(14.0)).color(t.text));
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            auto::local_day(r.started),
                            auto::hm(r.started)
                        ))
                        .size(12.5)
                        .color(t.tertiary),
                    );
                    if let Some(p) = &r.report
                        // Grey: « Fusionner », under it, is the session's one blue action.
                        && super::projects::quiet_link(ui, crate::tr!("Rapport", "Report"), t)
                            .clicked()
                    {
                        act = Some((p.clone(), "report"));
                    }
                });
                let asking = confirm.iter().find(|(id, _)| *id == r.id).map(|(_, a)| *a);
                if let Some(a) = run_actions(ui, r, asking, t) {
                    act = Some((r.id.clone(), a));
                }
                ui.add_space(6.0);
            }
        });
        match act {
            Some((page, "report")) => actions.push(Action::Open(page)),
            Some((id, a)) => self.run_action(&ui.ctx().clone(), &id, a),
            None => {}
        }
        true
    }
}

/// The session an end-of-session message speaks of (by its report page), once it is over
/// and not `busy` (running again, or about to be merged into main by itself).
pub(super) fn run_of_message<'a>(
    m: &crate::model::InboxMsg,
    runs: &'a [crate::model::RunRecord],
    busy: impl Fn(&str) -> bool,
) -> Option<&'a crate::model::RunRecord> {
    if m.kind != "fin" {
        return None;
    }
    let page = m.page.as_ref().filter(|p| !p.is_empty())?;
    runs.iter()
        .find(|r| r.report.as_ref() == Some(page))
        .filter(|r| !r.outcome.is_empty() && !busy(&r.id))
}

/// The finished sessions (indices in `runs`) whose work waits in a copy still on disk,
/// not merged nor discarded, not `busy`, and whose end message is no longer in the inbox.
pub(super) fn orphan_copies(
    runs: &[crate::model::RunRecord],
    inbox: &[crate::model::InboxMsg],
    busy: impl Fn(&str) -> bool,
    copy_exists: impl Fn(&str) -> bool,
) -> Vec<usize> {
    runs.iter()
        .enumerate()
        .filter(|(_, r)| !r.outcome.is_empty() && r.closed.is_empty() && !busy(&r.id))
        .filter(|(_, r)| {
            !inbox
                .iter()
                .any(|m| run_of_message(m, std::slice::from_ref(*r), |_| false).is_some())
        })
        .filter(|(_, r)| copy_exists(&r.worktree))
        .map(|(i, _)| i)
        .collect()
}

/// Under the end of a session: what became of its copy, or the links to deal with it
/// (merge into the project's folder, discard, open), each risky one asked twice.
pub(super) fn run_actions(
    ui: &mut egui::Ui,
    r: &crate::model::RunRecord,
    asking: Option<&'static str>,
    t: &Tone,
) -> Option<&'static str> {
    if auto::in_place(r) {
        ui.add_space(4.0);
        ui.label(
            RichText::new(crate::trf!(
                "Pas de copie : {}.",
                "No copy: {}.",
                if r.closed.is_empty() { auto::in_place_note() } else { r.closed.as_str() }
            ))
            .size(12.5)
            .color(t.tertiary),
        );
        return None;
    }
    if !r.closed.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(crate::trf!("Copie : {}", "Copy: {}", r.closed))
                .size(12.5)
                .color(t.tertiary),
        );
        return None;
    }
    // Being dealt with in the background (the copy may already be half gone).
    if let Some(a @ ("merging" | "discarding")) = asking {
        let what = if a == "merging" {
            crate::tr!("Fusion en cours…", "Merging…")
        } else {
            crate::tr!("Suppression de la copie en cours…", "Deleting the copy…")
        };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0));
            ui.label(RichText::new(what).size(12.5).color(t.tertiary));
        });
        return None;
    }
    if !std::path::Path::new(&r.worktree).is_dir() {
        return None;
    }
    let mut act = None;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        match asking {
            Some(a) => {
                let what = if a == "merge" {
                    crate::tr!(
                        "Fusionner ce travail dans votre branche actuelle ?",
                        "Merge this work into your current branch?"
                    )
                } else {
                    crate::tr!(
                        "Supprimer la copie et sa branche, définitivement ?",
                        "Delete the copy and its branch, for good?"
                    )
                };
                ui.label(
                    RichText::new(what)
                        .size(12.5)
                        .color(super::projects::ORANGE),
                );
                if super::projects::action_link(ui, crate::tr!("Oui", "Yes")).clicked() {
                    act = Some(a);
                }
                if super::projects::quiet_link(ui, crate::tr!("Non", "No"), t).clicked() {
                    act = Some("cancel");
                }
            }
            None => {
                ui.label(
                    RichText::new(crate::tr!(
                        "Le travail est resté dans sa copie :",
                        "The work stayed in its copy:"
                    ))
                    .size(12.5)
                    .color(t.tertiary),
                );
                if super::projects::action_link(ui, crate::tr!("Fusionner", "Merge"))
                    .on_hover_text(crate::tr!(
                        "Intègre ce travail dans la branche ouverte dans le dossier du projet",
                        "Brings this work into the branch open in the project's folder"
                    ))
                    .clicked()
                {
                    act = Some("ask-merge");
                }
                // Grey: « Fusionner » is the one blue action of the copy.
                if super::projects::quiet_link(ui, crate::tr!("Abandonner", "Discard"), t)
                    .on_hover_text(crate::tr!(
                        "Supprime la copie et sa branche, sans rien changer à votre dossier",
                        "Deletes the copy and its branch, nothing changes in your folder"
                    ))
                    .clicked()
                {
                    act = Some("ask-discard");
                }
                if super::projects::quiet_link(ui, crate::tr!("Ouvrir la copie", "Open the copy"), t)
                    .clicked()
                {
                    act = Some("open");
                }
            }
        }
    });
    act
}

/// What the person can do for a blocked AI: the button shown with the reason.
#[derive(Debug, PartialEq)]
pub(super) enum Unblock {
    /// It asked a question: answer it in the inbox.
    Answer,
    /// Claude Code asks something on its screen: answer in the session's terminal (its id).
    Terminal(String),
    /// It stopped, nothing asked: the project's steps (its id), to change them or start again.
    Steps(String),
    /// Its work couldn't be merged: the project's AI in a terminal, in the project's folder,
    /// told what failed (`merge_fix_prompt`), to sort it out with the person.
    Fix { run: String, error: String },
}

impl Unblock {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Unblock::Answer => crate::tr!("Répondre à sa question", "Answer its question"),
            Unblock::Terminal(_) => crate::tr!("Ouvrir le terminal", "Open the terminal"),
            Unblock::Steps(_) => crate::tr!("Voir les étapes du projet", "See the project's steps"),
            Unblock::Fix { .. } => crate::tr!("Résoudre avec l'IA", "Sort it out with the AI"),
        }
    }

    /// For a paused session `id`.
    pub(super) fn of_wait(why: Wait, id: &str) -> Self {
        match why {
            Wait::Question => Unblock::Answer,
            // By hand, nothing is asked: its terminal can still be looked at.
            Wait::Trust | Wait::Permission | Wait::Silent | Wait::Hand => {
                Unblock::Terminal(id.to_string())
            }
        }
    }
}

/// The button of an inbox message about a blocked AI, only while it is of use: a pause still
/// going on (`paused`: id, title and reason of each paused session; the newest message of
/// each), or the end of a blocked session (`run`) with no session on its project since.
pub(super) fn inbox_unblock(
    m: &crate::model::InboxMsg,
    inbox: &[crate::model::InboxMsg],
    runs: &[crate::model::RunRecord],
    run: Option<&crate::model::RunRecord>,
    paused: &[(String, String, Wait)],
) -> Option<Unblock> {
    if m.kind == "erreur" {
        return merge_failure_run(m, runs).map(|r| Unblock::Fix {
            run: r.id.clone(),
            error: if m.text.trim().is_empty() {
                m.title.clone()
            } else {
                m.text.clone()
            },
        });
    }
    if m.kind == "info" {
        let (id, title, why) = paused.iter().find(|(id, title, _)| {
            runs.iter().any(|r| &r.id == id && r.project == m.project)
                && m.title == waiting_title(title)
        })?;
        let newer = inbox
            .iter()
            .any(|x| x.at > m.at && x.project == m.project && x.title == waiting_title(title));
        return (!newer).then(|| Unblock::of_wait(*why, id));
    }
    let run = run.filter(|r| r.outcome.starts_with(blocked_text()))?;
    if runs
        .iter()
        .any(|r| r.project == run.project && r.started > run.started)
    {
        return None;
    }
    Some(
        if inbox
            .iter()
            .any(|x| x.project == run.project && x.waits_for_person())
        {
            Unblock::Answer
        } else {
            Unblock::Steps(run.project.clone())
        },
    )
}

/// The session whose merge failed, for an error message about it: the one whose report the
/// message opens, while its work still waits in its copy (neither merged nor discarded).
pub(super) fn merge_failure_run<'a>(
    m: &crate::model::InboxMsg,
    runs: &'a [crate::model::RunRecord],
) -> Option<&'a crate::model::RunRecord> {
    let page = m.page.as_ref().filter(|p| !p.is_empty())?;
    runs.iter()
        .find(|r| r.report.as_ref() == Some(page))
        .filter(|r| r.closed.is_empty() && !r.branch.is_empty())
}

/// What the project's AI is told when the person asks it to sort out a failed merge: the
/// session's branch and copy, the project's folder, the error, and how to go about it without
/// losing anything. One paragraph: it is typed into the AI's prompt.
pub(super) fn merge_fix_prompt(r: &crate::model::RunRecord, error: &str) -> String {
    let error = crate::richtext::one_line(error.trim(), 1500);
    crate::trf!(
        "Orchestra n'a pas pu fusionner le travail d'une session autonome du projet « {} ». Son travail est sur la branche « {} », dans la copie {} ; le dossier du projet est {} (tu y es). Erreur de la fusion : {}. Aide-moi à régler le problème : regarde d'abord l'état (git status, git log des deux branches, les fichiers en cause) et explique-moi la cause en quelques lignes. Puis fusionne la branche « {} » dans la branche actuelle de ce dossier en résolvant les conflits de façon à garder le travail des deux côtés, et vérifie que le projet compile et que ses tests passent. Ne pousse rien, ne supprime ni la copie ni la branche, et demande-moi avant toute action qu'on ne peut pas annuler.",
        "Orchestra couldn't merge the work of an autonomous session of the project « {} ». Its work is on the branch « {} », in the copy {}; the project's folder is {} (you are in it). Merge error: {}. Help me sort it out: first look at the state (git status, the git log of both branches, the files involved) and explain the cause to me in a few lines. Then merge the branch « {} » into this folder's current branch, resolving the conflicts so that the work of both sides is kept, and check that the project builds and its tests pass. Don't push anything, don't delete the copy or the branch, and ask me before anything that can't be undone.",
        r.title,
        r.branch,
        r.worktree,
        r.root,
        error,
        r.branch
    )
}

/// Set to 1 by a screen that sends the person to the questions still to answer.
pub(super) fn inbox_filter_id() -> egui::Id {
    egui::Id::unique("inbox-filter")
}

/// Answered questions complete the list of `orch_questions` up to this many.
pub(super) const ORCH_QUESTIONS: usize = 5;

/// How long an answered question counts as recent in the tests of `orch_questions`.
#[cfg(test)]
pub(super) const ORCH_ANSWERED_MS: u64 = 3 * 86_400_000;

/// The inbox questions to show (indexes in `inbox`): first all those waiting for an answer,
/// whatever their age (the project's page counts them), then those answered less than
/// `answered_for` ms ago, while there are less than `ORCH_QUESTIONS`; newest first in each
/// group.
pub(in crate::app) fn orch_questions(
    inbox: &[crate::model::InboxMsg],
    now: u64,
    answered_for: u64,
) -> Vec<usize> {
    let newest = |a: &usize, b: &usize| inbox[*b].at.cmp(&inbox[*a].at);
    let q = |i: &usize| inbox[*i].kind == "question";
    let mut open: Vec<usize> = (0..inbox.len())
        .filter(|&i| inbox[i].waits_for_person())
        .collect();
    let mut answered: Vec<usize> = (0..inbox.len())
        .filter(q)
        .filter(|&i| {
            !inbox[i].answer.trim().is_empty()
                && inbox[i]
                    .answered_at
                    .max(inbox[i].at)
                    .saturating_add(answered_for)
                    > now
        })
        .collect();
    open.sort_by(newest);
    answered.sort_by(|a, b| inbox[*b].answered_at.cmp(&inbox[*a].answered_at));
    answered.truncate(ORCH_QUESTIONS.saturating_sub(open.len()));
    open.append(&mut answered);
    open
}

/// How long the red « Supprimer ? » waits for its confirming click (seconds).
const DELETE_ARMED_SECS: f64 = 4.0;

/// The ✕ of a question, in a right-to-left layout. A first click turns it into a red
/// « Supprimer ? » for `DELETE_ARMED_SECS`; true when that one is clicked.
pub(super) fn delete_question_button(ui: &mut egui::Ui, id: &str, t: &Tone) -> bool {
    let hint = crate::tr!("Supprimer cette question", "Delete this question");
    let again = crate::tr!(
        "Cliquer encore pour supprimer la question : l'IA qui l'a posée ne recevra pas de réponse.",
        "Click again to delete the question: the AI that asked it won't get an answer."
    );
    delete_asked_twice(ui, id, t, hint, again)
}

/// A ✕ that asks for a second click, for what `id` names: `hint` says what it deletes, `again`
/// what the second click does.
pub(super) fn delete_asked_twice(
    ui: &mut egui::Ui,
    id: &str,
    t: &Tone,
    hint: &str,
    again: &str,
) -> bool {
    let key = egui::Id::unique(("question-delete-armed", id));
    let now = ui.input(|i| i.time);
    let armed = ui
        .data(|d| d.get_temp::<f64>(key))
        .filter(|at| now - at < DELETE_ARMED_SECS);
    if armed.is_some() {
        // In red: it can't be undone.
        let sure = crate::tr!("Supprimer ?", "Delete?");
        let r = super::projects::chip(ui, sure, super::style::RED, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, sure));
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(again);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(DELETE_ARMED_SECS));
        if r.clicked() {
            ui.data_mut(|d| d.remove_temp::<f64>(key));
            return true;
        }
        return false;
    }
    let x = super::icons::delete_cross(
        ui,
        22.0,
        t.tertiary,
        t.text,
        t.selected,
        hint,
    );
    if x.clicked() {
        ui.data_mut(|d| d.insert_temp(key, now));
    }
    false
}

/// The group of an inbox message, by its local day: today, yesterday, this week, older.
/// `offset`: the local time's offset from UTC (ms).
pub(super) fn day_group(at: u64, now: u64, offset: i64) -> &'static str {
    let day = |ms: u64| (ms as i64 + offset).div_euclid(86_400_000);
    match day(now) - day(at) {
        i64::MIN..=0 => crate::tr!("Aujourd'hui", "Today"),
        1 => crate::tr!("Hier", "Yesterday"),
        2..=6 => crate::tr!("Cette semaine", "This week"),
        _ => crate::tr!("Plus ancien", "Older"),
    }
}

/// An inbox message's text for reading: Markdown headings and bold marks dropped (session
/// summaries are written in Markdown), blank lines squeezed.
pub(super) fn plain_text(text: &str) -> String {
    let mut out: Vec<String> = vec![];
    for line in text.lines() {
        let l = line
            .trim_end()
            .trim_start_matches('#')
            .trim_start()
            .replace("**", "");
        if l.is_empty() && out.last().is_none_or(|p| p.is_empty()) {
            continue;
        }
        out.push(l);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

pub(super) use crate::model::split_analysis;

/// Where the answer being written to question `msg` is kept, on every screen that shows it.
pub(in crate::app) fn answer_draft(msg: &str) -> egui::Id {
    egui::Id::unique(("inbox-draft", msg))
}

/// The answer sent: the option picked, whole, then what the person added; or only what
/// they wrote.
pub(super) fn picked_answer(option: Option<&String>, written: &str) -> String {
    match (option, written.trim()) {
        (Some(o), "") => o.trim().to_string(),
        (Some(o), w) => format!("{}\n\n{w}", o.trim()),
        (None, w) => w.to_string(),
    }
}

/// Under an answer: where it goes. An answer reaches an AI through its project's state of
/// play (get_project_state); a question asked outside any project has none to go through.
pub(super) fn answer_note(no_project: bool) -> &'static str {
    if no_project {
        crate::tr!(
            "Question posée hors d'un projet : la réponse est gardée ici, aucune IA ne la reçoit.",
            "Question asked outside a project: the answer is kept here, no AI receives it."
        )
    } else {
        crate::tr!(
            "Transmise à l'IA : elle la lit au prochain état des lieux du projet, au début de sa prochaine étape ou session.",
            "Passed on to the AI: it reads it in the project's next state of play, at the start of its next step or session."
        )
    }
}
