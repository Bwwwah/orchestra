//! The inbox, where the AIs' questions, the ends of their sessions and the reports
//! arrive; and the questions as shown elsewhere.

use super::*;

mod screen;
pub(in crate::app) use screen::show_message;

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

    // ------------------------------------------------------------------ the inbox

    pub(in crate::app) fn inbox_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = tone(ui.visuals().dark_mode);
        let avail = ui.available_width();
        let width = 860.0f32.min(avail - 40.0).max(320.0);
        let mut open: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut all_read = false;
        let mut clear_all = false;
        let mut answer: Option<(usize, String)> = None;
        let mut run_act: Option<(String, &'static str)> = None;
        let confirm = self.copy_states();
        let paused: Vec<(String, String, Wait)> = self
            .orch
            .runs
            .iter()
            .filter_map(|r| Some((r.id.clone(), r.title.clone(), r.asks()?)))
            .collect();
        let mut unblock: Option<Unblock> = None;
        ui.add_space(50.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(20.0));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Boîte de réception", "Inbox")).font(bold(super::style::TITLE)).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // "Tout supprimer": a second click confirms, nothing goes on one slip.
                        let confirm_id = egui::Id::unique("inbox-clear-confirm");
                        let confirming = ui.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
                        if !self.ws.inbox.is_empty() {
                            if confirming {
                                if super::style::quiet(ui, crate::tr!("Annuler", "Cancel")).clicked() {
                                    ui.data_mut(|d| d.insert_temp(confirm_id, false));
                                }
                                let n = self.ws.inbox.len();
                                let sure = crate::trf!("Confirmer : supprimer les {n} messages", "Confirm: delete the {n} messages");
                                if ui.add(egui::Label::new(RichText::new(sure).size(13.0).color(super::style::RED)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    clear_all = true;
                                    ui.data_mut(|d| d.insert_temp(confirm_id, false));
                                }
                            } else if super::style::quiet(ui, crate::tr!("Tout supprimer", "Delete all")).clicked() {
                                ui.data_mut(|d| d.insert_temp(confirm_id, true));
                            }
                        }
                        if !confirming && self.ws.unread() > 0 {
                            if super::style::quiet(ui, crate::tr!("Tout marquer comme lu", "Mark all as read")).clicked() {
                                all_read = true;
                            }
                        }
                    });
                });
                ui.label(RichText::new(crate::tr!("Questions des IA, mentions, tâches assignées, fins de session, rapports et messages de l'application.", "AI questions, mentions, assigned tasks, session ends, reports and the app's messages.")).color(t.secondary));
                ui.add_space(14.0);
                // Work left in copies whose end message was deleted: nowhere else to deal with it.
                if self.orphans_card(ui, &t, actions) {
                    ui.add_space(14.0);
                }
                // Too many days of reports: said here, where they arrive.
                if self.old_reports_notice(ui, &t, actions) {
                    ui.add_space(14.0);
                }
                // Filters: everything, the questions still waiting for an answer, the unread.
                let filter_id = inbox_filter_id();
                let mut filter = ui.data(|d| d.get_temp::<u8>(filter_id)).unwrap_or(0);
                let waiting = self.ws.inbox.iter().filter(|m| m.waits_for_person()).count();
                let unread = self.ws.unread();
                let filters = ui.horizontal(|ui| {
                    for (k, label, n) in [
                        (0u8, crate::tr!("Tout", "All"), self.ws.inbox.iter().filter(|m| !m.being_sorted()).count()),
                        (1, crate::tr!("À répondre", "To answer"), waiting),
                        (2, crate::tr!("Non lus", "Unread"), unread),
                    ] {
                        if filter_chip(ui, label, n, filter == k, &t).clicked() {
                            filter = k;
                        }
                    }
                });
                super::tutorial::mark(ui, "inbox:filters", filters.response.rect);
                ui.data_mut(|d| d.insert_temp(filter_id, filter));
                ui.add_space(12.0);
                let shown: Vec<usize> = (0..self.ws.inbox.len())
                    .rev()
                    .filter(|&i| {
                        let m = &self.ws.inbox[i];
                        // With the responder: not the person's yet.
                        if m.being_sorted() {
                            return false;
                        }
                        match filter {
                            1 => m.waits_for_person(),
                            2 => !m.read,
                            _ => true,
                        }
                    })
                    .collect();
                if shown.is_empty() {
                    let empty = match filter {
                        1 => crate::tr!("Aucune question en attente de réponse.", "No question waiting for an answer."),
                        2 => crate::tr!("Tout est lu.", "Everything is read."),
                        _ => crate::tr!("Rien pour l'instant.", "Nothing yet."),
                    };
                    ui.label(RichText::new(empty).color(t.tertiary).italics());
                }
                let (now, offset) = (crate::model::now_ms(), auto::local_offset_ms());
                let mut group = "";
                let mut first_card = true;
                let show_unread_badges = self.inbox_badges_visible();
                for i in shown {
                    let m = &self.ws.inbox[i];
                    let unread_badge = !m.read && show_unread_badges;
                    // A heading per day, newest first.
                    let g = day_group(m.at, now, offset);
                    if g != group {
                        if !group.is_empty() {
                            ui.add_space(10.0);
                        }
                        group = g;
                        ui.label(RichText::new(g).font(semibold(11.5)).color(t.tertiary));
                        ui.add_space(6.0);
                    }
                    let to_answer = m.waits_for_person();
                    let (accent, kind) = match m.kind.as_str() {
                        "question" => (super::style::PURPLE, crate::tr!("Question", "Question")),
                        "fin" => (super::projects::GREEN, crate::tr!("Session", "Session")),
                        "rapport" => (super::projects::BLUE, crate::tr!("Rapport", "Report")),
                        "erreur" => (super::style::RED, crate::tr!("Erreur", "Error")),
                        crate::mentions::KIND => (super::projects::ORANGE, "Mention"),
                        crate::assignments::KIND => (super::projects::BLUE, crate::tr!("Tâche", "Task")),
                        crate::teams::SENT_BACK_KIND => (super::style::RED, crate::tr!("Renvoi", "Sent back")),
                        _ => (t.tertiary, crate::tr!("Info", "Info")),
                    };
                    let project = (!m.project.is_empty()).then(|| self.ws.page(&m.project).map(|p| p.display_title())).flatten();
                    // The end of a session: its work, still in its own copy, to merge or discard.
                    let run = run_of_message(m, &self.ws.runs, |id| self.orch.runs.iter().any(|l| l.id == id) || self.orch.to_main.iter().any(|x| x == id));
                    let bg = super::projects::hover_begin(ui);
                    let card = egui::Frame::new()
                        .fill(if unread_badge { t.card } else { Color32::TRANSPARENT })
                        // A question still waiting for its answer stands out.
                        .stroke(egui::Stroke::new(1.0, if to_answer { accent.gamma_multiply(0.55) } else { t.border }))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin { left: 16, right: 10, top: 10, bottom: 10 })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            // Top of « Afficher tout », left out of the head's click zone: that zone is
                            // added after it and would take its click.
                            let mut more_top: Option<f32> = None;
                            let head = ui.horizontal_top(|ui| {
                                let text = ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - 30.0);
                                    ui.horizontal(|ui| {
                                        kind_badge(ui, kind, accent);
                                        // A question says at once whether it still waits for the person.
                                        if m.kind == "question" {
                                            if to_answer && m.triage == crate::model::TRIAGE_ACTION {
                                                kind_badge(ui, crate::tr!("À faire", "To do"), super::projects::ORANGE);
                                            } else if to_answer {
                                                kind_badge(ui, crate::tr!("À répondre", "To answer"), super::projects::ORANGE);
                                            } else if m.triage == crate::model::TRIAGE_ANSWERED {
                                                kind_badge(ui, crate::tr!("Répondue par l'IA", "Answered by the AI"), super::projects::GREEN);
                                            } else {
                                                kind_badge(ui, crate::tr!("Répondue", "Answered"), super::projects::GREEN);
                                            }
                                        }
                                        if let Some(p) = &project {
                                            // The project's own colour, as on the Orchestration page.
                                            ui.add_space(2.0);
                                            let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                                            ui.painter().circle_filled(dot.center(), 3.5, project_color(p));
                                            ui.label(RichText::new(p).size(12.0).color(t.secondary));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(RichText::new(super::chrome::relative_time(m.at)).size(12.0).color(t.tertiary));
                                            if unread_badge {
                                                let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                                ui.painter().circle_filled(dot.center(), 3.5, super::projects::BLUE);
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                    ui.add(egui::Label::new(RichText::new(&m.title).font(if unread_badge { semibold(14.5) } else { FontId::proportional(14.5) }).color(t.text)).wrap());
                                    let (question_text, _) = split_analysis(&m.text);
                                    let body = plain_text(question_text);
                                    if !body.is_empty() {
                                        ui.add_space(2.0);
                                        // Long texts (session summaries) folded to a few lines.
                                        let more_id = egui::Id::unique(("inbox-more", &m.id));
                                        let all = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
                                        let mut job = egui::text::LayoutJob::single_section(body, egui::TextFormat::simple(FontId::proportional(13.0), t.secondary));
                                        job.wrap.max_width = ui.available_width();
                                        if !all {
                                            job.wrap.max_rows = TEXT_LINES;
                                        }
                                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                                        let cut = galley.elided;
                                        ui.label(galley);
                                        if cut || all {
                                            let more = super::projects::quiet_link(ui, if all { crate::tr!("Réduire", "Show less") } else { crate::tr!("Afficher tout", "Show all") }, &t);
                                            more_top = Some(more.rect.top());
                                            if more.clicked() {
                                                ui.data_mut(|d| d.insert_temp(more_id, !all));
                                            }
                                        }
                                    }
                                });
                                let x = super::icons::delete_cross(ui, 22.0, t.tertiary, t.text, t.selected, crate::tr!("Supprimer", "Delete"));
                                if x.clicked() {
                                    remove = Some(i);
                                }
                                text.response.rect
                            });
                            // Only the text of the head opens the page: the answer box below stays free to
                            // type in, and the × keeps its click (a zone over it would take it).
                            let mut zone = head.inner;
                            if let Some(y) = more_top {
                                zone.max.y = zone.max.y.min(y - 1.0);
                            }
                            let resp = ui.interact(zone, egui::Id::unique(("inbox", &m.id)), egui::Sense::click());
                            let opens = m.page.is_some() || !m.project.is_empty() || m.kind == crate::skills::monthly::KIND;
                            let resp = if opens { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
                            if resp.clicked() && remove.is_none() {
                                open = Some(i);
                            }
                            // The responder's analysis, apart and whole: it is what helps to decide.
                            // Below the head, whose click would take the drag that selects a command.
                            if let Some(a) = split_analysis(&m.text).1.filter(|a| !a.is_empty()) {
                                ui.add_space(6.0);
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(ui.available_width() - 30.0);
                                        analysis_box(ui, &m.id, a, false, accent, &t);
                                    });
                                });
                            }
                            if m.kind == "question" {
                                ui.add_space(6.0);
                                if let Some(text) = answer_box(ui, m, accent, &t) {
                                    answer = Some((i, text));
                                }
                            }
                            if let Some(a) = inbox_unblock(m, &self.ws.inbox, &self.ws.runs, run, &paused) {
                                ui.add_space(6.0);
                                if super::style::secondary(ui, a.label()).clicked() {
                                    unblock = Some(a);
                                }
                            }
                            if let Some(r) = run {
                                let asking = confirm.iter().find(|(id, _)| *id == r.id).map(|(_, a)| *a);
                                if let Some(a) = run_actions(ui, r, asking, &t) {
                                    run_act = Some((r.id.clone(), a));
                                }
                            }
                        });
                    let rect = card.response.rect;
                    if std::mem::take(&mut first_card) {
                        super::tutorial::mark(ui, "inbox:message", rect);
                    }
                    // A coloured edge on the left: the kind at a glance.
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(rect.left_top() + egui::vec2(0.0, 8.0), egui::pos2(rect.left() + 3.0, rect.bottom() - 8.0)),
                        2.0,
                        accent.gamma_multiply(if unread_badge { 1.0 } else { 0.45 }),
                    );
                    super::projects::hover_end(ui, bg, rect.shrink2(egui::vec2(6.0, 2.0)), egui::Id::unique(("inbox-h", &m.id)), &t);
                    ui.add_space(8.0);
                }
            });
        });
        if clear_all {
            let n = self.ws.inbox.len();
            for m in self.ws.inbox.drain(..) {
                self.inbox_removed.insert(m.id);
            }
            self.dirty_since.get_or_insert_with(Instant::now);
            self.ack(crate::trf!(
                "{n} messages supprimés.",
                "{n} messages deleted."
            ));
            return;
        }
        if all_read {
            for m in self.ws.inbox.iter_mut() {
                m.read = true;
            }
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        if let Some((i, text)) = answer {
            self.save_answer(i, text);
        }
        match unblock {
            Some(Unblock::Answer) => {
                ui.data_mut(|d| d.insert_temp(inbox_filter_id(), 1u8));
            }
            Some(Unblock::Terminal(id)) => {
                self.orch.watching = Some(id);
                self.view = View::Orchestra;
            }
            Some(Unblock::Steps(project)) => {
                super::projects::focus_steps(ui.ctx(), &project);
                actions.push(Action::Open(project));
            }
            Some(Unblock::Fix { run, error }) => self.fix_merge(ui.ctx(), &run, &error),
            None => {}
        }
        if let Some((id, a)) = run_act {
            self.run_action(&ui.ctx().clone(), &id, a);
        }
        if let Some(i) = remove {
            let m = self.ws.inbox.remove(i);
            self.inbox_removed.insert(m.id);
            self.dirty_since.get_or_insert_with(Instant::now);
        } else if let Some(i) = open {
            let m = &mut self.ws.inbox[i];
            m.read = true;
            if m.kind == crate::assignments::KIND {
                super::projects::show_steps(ui.ctx(), &m.project);
            }
            if let Some(p) = m.page.clone().filter(|p| !p.is_empty()) {
                actions.push(Action::Open(p));
            } else if !m.project.is_empty() {
                actions.push(Action::Open(m.project.clone()));
            } else if m.kind == crate::skills::monthly::KIND {
                self.show_skills();
            }
            self.dirty_since.get_or_insert_with(Instant::now);
        }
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

/// The inbox's chosen filter: 0 all, 1 to answer, 2 unread.
pub(super) fn inbox_filter_id() -> egui::Id {
    egui::Id::unique("inbox-filter")
}

/// Most questions shown on the Orchestration page.
pub(super) const ORCH_QUESTIONS: usize = 5;

/// How long an answered question stayed on the Orchestration page (its questions now live
/// in the inbox; kept for the tests of `orch_questions`).
#[cfg(test)]
pub(super) const ORCH_ANSWERED_MS: u64 = 3 * 86_400_000;

/// The inbox questions to show (indexes in `inbox`): first those waiting for an answer,
/// whatever their age, then those answered less than `answered_for` ms ago; newest first in
/// each group, `ORCH_QUESTIONS` at most.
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
    open.into_iter()
        .chain(answered)
        .take(ORCH_QUESTIONS)
        .collect()
}

/// The count beside a questions card's title: how many wait, or how many are shown.
pub(in crate::app) fn questions_count(msgs: &[&crate::model::InboxMsg]) -> String {
    let waiting = msgs.iter().filter(|m| m.answer.trim().is_empty()).count();
    if waiting > 0 {
        crate::trf!("{waiting} en attente", "{waiting} waiting")
    } else {
        msgs.len().to_string()
    }
}

/// AI questions one under the other (Orchestration page, project page): answered or not,
/// project (`project_of`, None to leave it out) and date, the question on three lines at
/// most, the responder's analysis folded apart, then the answer or a box to type it.
/// Returns (message id, answer) when one is sent.
pub(in crate::app) fn question_list(
    ui: &mut egui::Ui,
    msgs: &[&crate::model::InboxMsg],
    project_of: impl Fn(&crate::model::InboxMsg) -> Option<String>,
    t: &Tone,
) -> Option<(String, String)> {
    let accent = super::style::PURPLE;
    let mut out = None;
    for (k, m) in msgs.iter().enumerate() {
        if k > 0 {
            super::projects::card_rule(ui, t);
        }
        ui.horizontal(|ui| {
            if m.answer.trim().is_empty() {
                kind_badge(
                    ui,
                    crate::tr!("À répondre", "To answer"),
                    super::projects::ORANGE,
                );
            } else {
                kind_badge(
                    ui,
                    crate::tr!("Répondue", "Answered"),
                    super::projects::GREEN,
                );
            }
            if let Some(p) = project_of(m) {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 3.5, project_color(&p));
                ui.label(RichText::new(p).size(12.0).color(t.secondary));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Delete: an AI may be waiting for this answer, so a second click, on a red
                // « Supprimer ? », confirms within a few seconds. The app removes the message
                // after the frame (`take_removed_question`).
                if delete_question_button(ui, &m.id, t) {
                    ui.data_mut(|d| d.insert_temp(removed_question_id(), m.id.clone()));
                }
                ui.label(
                    RichText::new(super::chrome::relative_time(m.at))
                        .size(12.0)
                        .color(t.tertiary),
                );
            });
        });
        // The question itself, a few lines at most: the inbox has it whole.
        let (question, analysis) = split_analysis(&m.text);
        let q = plain_text(question);
        let q = if q.is_empty() { m.title.clone() } else { q };
        let mut job = egui::text::LayoutJob::single_section(
            q,
            egui::TextFormat::simple(faces::Faces::of(ui.ctx()).text(13.5), t.text),
        );
        job.wrap.max_width = ui.available_width();
        job.wrap.max_rows = 3;
        // Selectable, to copy it (the app's other labels are not: a click acts on them).
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        ui.add(egui::Label::new(galley).selectable(true));
        if let Some(a) = analysis.filter(|a| !a.is_empty()) {
            ui.add_space(6.0);
            analysis_box(ui, &m.id, a, true, accent, t);
        }
        ui.add_space(4.0);
        if let Some(text) = answer_box(ui, m, accent, t) {
            out = Some((m.id.clone(), text));
        }
    }
    out
}

/// How long the red « Supprimer ? » waits for its confirming click (seconds).
const DELETE_ARMED_SECS: f64 = 4.0;

/// The ✕ of a question, in a right-to-left layout. A first click turns it into a red
/// « Supprimer ? » for `DELETE_ARMED_SECS`; true when that one is clicked.
fn delete_question_button(ui: &mut egui::Ui, id: &str, t: &Tone) -> bool {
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
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::tr!(
            "Cliquer encore pour supprimer la question : l'IA qui l'a posée ne recevra pas de réponse.",
            "Click again to delete the question: the AI that asked it won't get an answer."
        ));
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
        crate::tr!("Supprimer cette question", "Delete this question"),
    );
    if x.clicked() {
        ui.data_mut(|d| d.insert_temp(key, now));
    }
    false
}

fn removed_question_id() -> egui::Id {
    egui::Id::new("question-list-removed")
}

/// The id of the question whose ✕ was clicked in `question_list` this frame, if any.
pub(in crate::app) fn take_removed_question(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(removed_question_id()))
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

/// Lines of a message's text shown before « Afficher tout ».
pub(super) const TEXT_LINES: usize = 4;

/// Lines of a folded analysis: its first block, where the responder says the essential.
const LEAD_LINES: usize = 3;

/// The responder's analysis of question `id`, in its own tinted box, drawn from its Markdown
/// (lists, code to select and copy). `foldable`: only the start of its first block until
/// « Afficher toute l'analyse » is clicked.
fn analysis_box(
    ui: &mut egui::Ui,
    id: &str,
    analysis: &str,
    foldable: bool,
    accent: Color32,
    t: &Tone,
) {
    // Its own ids: several boxes, each with code blocks, stand on the same screen.
    ui.push_id(("analysis", id), |ui| {
        egui::Frame::new()
            .fill(accent.gamma_multiply(0.08))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let faces = faces::Faces::of(ui.ctx());
                faces.apply(ui);
                ui.label(
                    RichText::new(crate::tr!("Analyse du répondeur", "Responder's analysis"))
                        .font(faces.strong(12.0))
                        .color(accent),
                );
                ui.add_space(3.0);
                if !foldable {
                    super::super::rich::markdown(ui, analysis, 13.0, t);
                    return;
                }
                let more_id = egui::Id::unique(("analysis-more", id));
                let all = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
                let mut more = true;
                if all {
                    ui.scope(|ui| super::super::rich::markdown(ui, analysis, 13.0, t));
                } else {
                    let (lead, rest) = analysis_lead(analysis);
                    let mut job = super::super::rich::inline_job(&lead, 13.0, t.text, false, faces);
                    job.wrap.max_width = ui.available_width();
                    job.wrap.max_rows = LEAD_LINES;
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    more = rest || galley.elided;
                    ui.add(egui::Label::new(galley).selectable(true));
                }
                let link = if all {
                    crate::tr!("Réduire l'analyse", "Hide the analysis")
                } else {
                    crate::tr!("Afficher toute l'analyse", "Show the whole analysis")
                };
                if more && super::super::projects::quiet_link(ui, link, t).clicked() {
                    ui.data_mut(|d| d.insert_temp(more_id, !all));
                }
            });
    });
}

/// What a folded analysis shows: the text of its first block, and whether more follows.
pub(super) fn analysis_lead(analysis: &str) -> (String, bool) {
    use crate::richtext::RBlock;
    let blocks = crate::richtext::parse(&crate::richtext::clean(analysis, 20_000));
    let lead = match blocks.first() {
        Some(
            RBlock::Heading(_, text)
            | RBlock::Para(text)
            | RBlock::Bullet { text, .. }
            | RBlock::Numbered { text, .. }
            | RBlock::Todo { text, .. }
            | RBlock::Quote(text),
        ) => text.clone(),
        // Code or a table first: nothing to preview in one line, the link opens it.
        _ => String::new(),
    };
    let more = blocks.len() > 1 || lead.is_empty();
    (lead, more)
}

/// In a paused session's card: why the AI is stopped (and the question it asked), in full,
/// with the button to act; true when clicked.
pub(super) fn blocked_box(
    ui: &mut egui::Ui,
    why: &str,
    question: Option<&String>,
    button: Option<&str>,
    t: &Tone,
) -> bool {
    let orange = super::projects::ORANGE;
    let mut clicked = false;
    egui::Frame::new()
        .fill(orange.gamma_multiply(0.08))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let faces = faces::Faces::of(ui.ctx());
            faces.apply(ui);
            ui.add(egui::Label::new(RichText::new(why).size(13.0).color(t.text)).wrap());
            if let Some(q) = question {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(q).font(faces.strong(13.0)).color(t.text)).wrap());
            }
            if let Some(b) = button {
                ui.add_space(6.0);
                clicked = super::style::primary(ui, b).clicked();
            }
        });
    clicked
}

/// The kind of an inbox message, as a small tinted pill.
pub(super) fn kind_badge(ui: &mut egui::Ui, text: &str, accent: Color32) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), semibold(11.0), accent);
    let (rect, _) = ui.allocate_exact_size(g.size() + egui::vec2(14.0, 6.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 6.0, accent.gamma_multiply(0.14));
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, accent);
}

/// A filter of the inbox: its name and how many messages it holds.
pub(super) fn filter_chip(ui: &mut egui::Ui, text: &str, count: usize, on: bool, t: &Tone) -> egui::Response {
    let label = if count > 0 {
        format!("{text}  {count}")
    } else {
        text.to_string()
    };
    let color = if on { t.text } else { t.secondary };
    let g = ui.painter().layout_no_wrap(
        label,
        if on {
            semibold(12.5)
        } else {
            FontId::proportional(12.5)
        },
        color,
    );
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(20.0, 10.0), egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let fill = if on {
        t.selected
    } else {
        t.hover.gamma_multiply(a)
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if on {
        ui.painter().rect_stroke(
            rect,
            8.0,
            egui::Stroke::new(1.0, t.border),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Where the answer being written to question `msg` is kept, on every screen that shows it.
pub(in crate::app) fn answer_draft(msg: &str) -> egui::Id {
    egui::Id::unique(("inbox-draft", msg))
}

/// Under a question of the inbox: the answer given, in its own tinted box (when, and where
/// it goes), or a box to type one.
/// Returns the answer when the person sends it (button, or Cmd/Ctrl+Enter).
pub(super) fn answer_box(
    ui: &mut egui::Ui,
    m: &crate::model::InboxMsg,
    accent: Color32,
    t: &Tone,
) -> Option<String> {
    let draft_id = answer_draft(&m.id);
    let edit_id = egui::Id::unique(("inbox-edit", &m.id));
    let editing = ui.data(|d| d.get_temp::<bool>(edit_id)).unwrap_or(false);
    let mut out = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            let faces = faces::Faces::of(ui.ctx());
            faces.apply(ui);
            ui.set_width(ui.available_width() - 30.0);
            if !m.answer.trim().is_empty() && !editing {
                let frame = egui::Frame::new()
                    .fill(accent.gamma_multiply(0.07))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 10,
                        top: 8,
                        bottom: 9,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(crate::tr!("Votre réponse", "Your answer"))
                                    .font(faces.strong(11.0))
                                    .color(accent),
                            );
                            if m.answered_at > 0 {
                                ui.label(
                                    RichText::new(super::chrome::relative_time(m.answered_at))
                                        .size(11.5)
                                        .color(t.tertiary),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if super::projects::quiet_link(
                                        ui,
                                        crate::tr!("Modifier", "Edit"),
                                        t,
                                    )
                                    .clicked()
                                    {
                                        ui.data_mut(|d| {
                                            d.insert_temp(draft_id, m.answer.clone());
                                            d.insert_temp(edit_id, true);
                                        });
                                    }
                                },
                            );
                        });
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(m.answer.trim()).size(13.5).color(t.text),
                            )
                            .wrap(),
                        );
                    });
                // A bar on the left, like a quote: the person's words, not the AI's.
                let r = frame.response.rect;
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        r.left_top() + egui::vec2(0.0, 6.0),
                        egui::pos2(r.left() + 2.5, r.bottom() - 6.0),
                    ),
                    1.5,
                    accent.gamma_multiply(0.7),
                );
                ui.add_space(3.0);
                if m.answer_seen() {
                    // An AI received it: the person knows it was taken in.
                    let seen = crate::trf!(
                        "✓ Prise en compte par l'IA {}",
                        "✓ Taken in by the AI {}",
                        super::chrome::relative_time(m.seen_at)
                    );
                    ui.label(RichText::new(seen).size(11.5).color(super::projects::GREEN));
                } else {
                    ui.label(
                        RichText::new(answer_note(m.project.is_empty()))
                            .size(11.5)
                            .color(t.tertiary),
                    );
                }
                return;
            }
            let mut draft = ui
                .data(|d| d.get_temp::<String>(draft_id))
                .unwrap_or_default();
            // The responder's options: one picked with a click, sent whole, which the AI
            // understands better than « B ». The field stays, to add to it or answer otherwise.
            let pick_id = egui::Id::unique(("inbox-pick", &m.id));
            let mut pick = ui
                .data(|d| d.get_temp::<Option<usize>>(pick_id))
                .flatten()
                .filter(|i| *i < m.options.len());
            option_rows(ui, &m.options, &mut pick, t);
            let hint = match (m.options.is_empty(), pick.is_some()) {
                (true, _) => crate::tr!("Répondre à l'IA…", "Answer the AI…"),
                (false, true) => crate::tr!(
                    "Ajouter une précision (facultatif)…",
                    "Add a detail (optional)…"
                ),
                (false, false) => crate::tr!("Ou répondre autrement…", "Or answer otherwise…"),
            };
            let te = ui.add(
                egui::TextEdit::multiline(&mut draft)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(hint),
            );
            let send_key = te.has_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
            let mut send = false;
            ui.horizontal(|ui| {
                let ok = pick.is_some() || !draft.trim().is_empty();
                // The main button: an AI waits for this answer.
                send = ui
                    .add_enabled_ui(ok, |ui| {
                        super::style::primary(ui, crate::tr!("Répondre", "Answer"))
                    })
                    .inner
                    .clicked()
                    || (ok && send_key);
                if editing
                    && super::projects::quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked()
                {
                    ui.data_mut(|d| d.insert_temp(edit_id, false));
                }
                let hint = if cfg!(target_os = "macos") {
                    crate::tr!("⌘ Entrée pour envoyer", "⌘ Enter to send")
                } else {
                    crate::tr!("Ctrl+Entrée pour envoyer", "Ctrl+Enter to send")
                };
                ui.label(RichText::new(hint).size(11.5).color(t.tertiary));
            });
            if send {
                let text = picked_answer(pick.and_then(|i| m.options.get(i)), &draft);
                out = Some(crate::richtext::clean(&text, 4000));
                draft.clear();
                pick = None;
                ui.data_mut(|d| d.insert_temp(edit_id, false));
            }
            ui.data_mut(|d| {
                d.insert_temp(draft_id, draft);
                d.insert_temp(pick_id, pick);
            });
        });
    });
    out
}

/// The responder's options for a question, the first one recommended; a click on the one
/// picked gives it up.
fn option_rows(ui: &mut egui::Ui, options: &[String], pick: &mut Option<usize>, t: &Tone) {
    let faces = faces::Faces::of(ui.ctx());
    for (i, o) in options.iter().enumerate() {
        let mut label = egui::text::LayoutJob::default();
        label.append(
            o,
            0.0,
            egui::TextFormat::simple(faces.text(13.5), t.text),
        );
        if i == 0 {
            label.append(
                crate::tr!("  recommandé", "  recommended"),
                0.0,
                egui::TextFormat::simple(faces.text(11.5), super::projects::GREEN),
            );
        }
        if ui.radio(*pick == Some(i), label).clicked() {
            *pick = if *pick == Some(i) { None } else { Some(i) };
        }
    }
    if !options.is_empty() {
        ui.add_space(4.0);
    }
}

/// The questions waiting for the person, at the top of a project's page: a line each, one
/// of them open with its analysis, its options and a one-line field. The drafts are those
/// of the inbox (`answer_box`), where a long answer has more room.
/// Returns (message id, answer) when one is sent.
pub(in crate::app) fn waiting_list(
    ui: &mut egui::Ui,
    msgs: &[&crate::model::InboxMsg],
    t: &Tone,
) -> Option<(String, String)> {
    let open_key = egui::Id::unique("waiting-question");
    let asked: Option<String> = ui.data(|d| d.get_temp(open_key));
    // The one last clicked, else the first.
    let open = asked
        .filter(|id| msgs.iter().any(|m| m.id == *id))
        .or_else(|| msgs.first().map(|m| m.id.clone()))?;
    let mut out = None;
    for (k, m) in msgs.iter().enumerate() {
        if k > 0 {
            ui.add_space(8.0);
        }
        let (question, analysis) = split_analysis(&m.text);
        let q = plain_text(question);
        let q = if q.is_empty() { m.title.clone() } else { q };
        if m.id != open {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    super::parts::age(ui, m.at, t);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let job = egui::text::LayoutJob::single_section(
                            crate::richtext::one_line(&q, usize::MAX),
                            egui::TextFormat::simple(faces::Faces::of(ui.ctx()).text(14.0), t.secondary),
                        );
                        let w = ui.available_width();
                        if super::projects::step_line(ui, job, w).clicked() {
                            ui.data_mut(|d| d.insert_temp(open_key, m.id.clone()));
                        }
                    });
                });
            });
            continue;
        }
        ui.horizontal_top(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                // An AI may be waiting for this answer: a second click confirms.
                if delete_question_button(ui, &m.id, t) {
                    ui.data_mut(|d| d.insert_temp(removed_question_id(), m.id.clone()));
                }
                super::parts::age(ui, m.at, t);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    let mut job = egui::text::LayoutJob::single_section(
                        q.clone(),
                        egui::TextFormat::simple(faces::Faces::of(ui.ctx()).text(14.0), t.text),
                    );
                    job.wrap.max_width = ui.available_width();
                    job.wrap.max_rows = 4;
                    // Selectable, to copy it (the app's other labels are not).
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let cut = galley.elided;
                    let r = ui.add(egui::Label::new(galley).selectable(true));
                    if cut {
                        r.on_hover_text(&q);
                    }
                });
            });
        });
        ui.add_space(8.0);
        if let Some(a) = analysis.filter(|a| !a.is_empty()) {
            analysis_box(ui, &m.id, a, true, super::style::PURPLE, t);
            ui.add_space(8.0);
        }
        let draft_id = answer_draft(&m.id);
        let pick_id = egui::Id::unique(("inbox-pick", &m.id));
        let mut draft: String = ui.data(|d| d.get_temp(draft_id)).unwrap_or_default();
        let mut pick = ui
            .data(|d| d.get_temp::<Option<usize>>(pick_id))
            .flatten()
            .filter(|i| *i < m.options.len());
        option_rows(ui, &m.options, &mut pick, t);
        let ask = super::parts::Ask {
            hint: if pick.is_some() {
                crate::tr!("Préciser (facultatif)…", "Add a detail (optional)…")
            } else if m.options.is_empty() {
                crate::tr!("Répondre…", "Answer…")
            } else {
                crate::tr!("Ou répondre autrement…", "Or answer otherwise…")
            },
            send: crate::tr!("Répondre", "Answer"),
            max: 4000,
            ready: pick.is_some(),
        };
        if super::parts::ask_field(ui, draft_id.with("line"), &mut draft, &ask, t) {
            let text = picked_answer(pick.and_then(|i| m.options.get(i)), &draft);
            out = Some((m.id.clone(), crate::richtext::clean(&text, 4000)));
            draft.clear();
            pick = None;
        }
        ui.data_mut(|d| {
            d.insert_temp(draft_id, draft);
            d.insert_temp(pick_id, pick);
        });
    }
    out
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
