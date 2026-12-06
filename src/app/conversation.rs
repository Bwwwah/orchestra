//! A project's conversation with the AI, in full page: the question asked from the compact
//! field of the project page (« Question rapide »), the AI's answer and the rest of the
//! exchange, with the field to reply under it. It takes the place of the page's content (the
//! page bar stays) until « ‹ project » is clicked or another page is opened.

use super::*;

fn open_key() -> egui::Id {
    egui::Id::unique("conversation-page-request")
}

/// Show this project's conversation in full page (asked from a button of its page).
pub fn open(ctx: &egui::Context, project: &str) {
    ctx.data_mut(|d| d.insert_temp(open_key(), project.to_string()));
}

impl NotesApp {
    /// Open the conversation a button asked for, if any.
    pub(super) fn take_conversation_page_request(&mut self, ctx: &egui::Context) {
        if let Some(p) = ctx.data_mut(|d| d.remove_temp::<String>(open_key())) {
            self.chat_page = Some(p);
        }
    }

    /// The page `cur` shows as its project's conversation.
    pub(super) fn shows_conversation(&self, cur: &str) -> bool {
        self.chat_page.as_deref() == Some(cur)
            && self.ws.page(cur).is_some_and(|p| p.project.is_some())
    }

    /// The conversation of project `pid`, in the page's centred column.
    pub(super) fn conversation_page(&mut self, ui: &mut egui::Ui, pid: &str) {
        let t = tone(ui.visuals().dark_mode);
        let Some(page) = self.ws.page(pid) else {
            return;
        };
        let title = page.display_title();
        let pr = page.project.clone().unwrap_or_default();
        let avail = ui.available_width();
        let width = page_column_width(avail, false, 0.0);
        let margin = ((avail - width) / 2.0).max(10.0);
        ui.horizontal_top(|ui| {
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(12.0);
                self.conversation_head(ui, pid, &title, &pr, &t);
                ui.add_space(10.0);
                // The thread fills the page down to its reply field, and what follows it
                // (« Proposer les tâches », « Valider le plan », the effort) stays in view.
                // `thread_view` keeps 122 px under its thread for the field alone; the links and
                // the effort under it need about 110 more, plus a bottom margin.
                let room = egui::vec2(width, (ui.available_height() - 140.0).max(200.0));
                let shown = ui
                    .allocate_ui_with_layout(room, egui::Layout::top_down(egui::Align::Min), |ui| {
                        self.thread_view(ui, pid, &t, true, false)
                    })
                    .inner;
                if shown {
                    if self.ai.asking(pid).is_some() {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(500));
                    }
                    return;
                }
                self.first_question(ui, pid, &pr, &t);
            });
        });
    }

    /// The way back to the project, the title, and what can be done with the whole exchange.
    fn conversation_head(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        title: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        let busy = self.ai.asking(pid).is_some();
        let answer = self.ai.answers.get(pid).cloned();
        let past = self.past_chats(pid);
        ui.horizontal(|ui| {
            if super::projects::quiet_link(ui, &format!("‹ {title}"), t)
                .on_hover_text(crate::tr!(
                    "Revenir à la page du projet",
                    "Back to the project's page"
                ))
                .clicked()
            {
                self.chat_page = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let Some(a) = &answer else {
                    return;
                };
                if !busy && past.iter().any(|c| c.id != a.chat) {
                    self.history_menu(ui, pid, &past, &a.chat, t);
                }
                if !busy
                    && super::projects::quiet_link(
                        ui,
                        crate::tr!("Nouvelle conversation", "New conversation"),
                        t,
                    )
                    .on_hover_text(crate::tr!(
                        "Laisser cet échange et poser une autre question",
                        "Leave this exchange and ask another question"
                    ))
                    .clicked()
                {
                    self.ai.answers.remove(pid);
                    self.thread_draft.clear();
                }
                if let Some(resume) = &a.resume
                    && pr.has_module(crate::project::Module::Terminal)
                    && super::projects::quiet_link(
                        ui,
                        crate::tr!("Ouvrir dans un terminal", "Open in a terminal"),
                        t,
                    )
                    .on_hover_text(crate::tr!(
                        "Reprendre cette conversation dans le terminal intégré",
                        "Carry this conversation on in the built-in terminal"
                    ))
                    .clicked()
                {
                    super::term_ui::request(
                        ui.ctx(),
                        &super::projects::resume_title(&a.question),
                        &resume.cwd,
                        Some(resume.cmd.clone()),
                    );
                }
            });
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::tr!("Conversation", "Conversation"))
                .font(bold(26.0))
                .color(t.text),
        );
    }

    /// No answer yet: the question on its way, or the field to ask the first one.
    fn first_question(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        if let Some(q) = self.ai.asking(pid).map(String::from) {
            super::side::user_bubble(ui, &q, t);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "L'IA réfléchit… (quelques dizaines de secondes)",
                        "The AI is thinking… (a few dozen seconds)"
                    ))
                    .size(12.5)
                    .color(t.tertiary),
                );
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Posez une question à l'IA sur ce projet : son avis sur une idée, ce qu'il reste à faire, où en est une partie du travail.",
                    "Ask the AI a question about this project: its opinion on an idea, what is left to do, where a part of the work stands."
                ))
                .size(13.0)
                .color(t.tertiary),
            )
            .wrap(),
        );
        ui.add_space(10.0);
        let hint = crate::tr!(
            "Écrire à l'IA… (Entrée pour envoyer)",
            "Write to the AI… (Enter to send)"
        );
        // The field and « Envoyer » right under it (the button's row takes the height it is
        // given, and centres the button in it: two lines of field, a gap and the button).
        let room = egui::vec2(ui.available_width(), 76.0);
        let sent = ui
            .allocate_ui_with_layout(room, egui::Layout::top_down(egui::Align::Min), |ui| {
                super::side::composer(ui, &mut self.thread_draft, hint, true)
            })
            .inner;
        if let Some(text) = sent {
            let prefer = self
                .agents
                .by_project
                .get(pid)
                .and_then(|l| l.first())
                .map(|s| s.tool);
            super::ai_fill::request(
                ui.ctx(),
                super::ai_fill::AiReq::Question {
                    page_id: pid.to_string(),
                    folder: pr.folder.trim().to_string(),
                    question: text,
                    prefer,
                    framing: false,
                },
            );
        }
        let past = self.past_chats(pid);
        if !past.is_empty() {
            ui.add_space(18.0);
            self.history_list(ui, pid, &past, t);
        }
    }

    /// Project `pid`'s kept conversations, the latest first.
    fn past_chats(&mut self, pid: &str) -> Vec<PastChat> {
        self.chats()
            .of(pid)
            .into_iter()
            .map(|c| PastChat {
                id: c.id.clone(),
                title: crate::richtext::one_line(c.title(), 70),
                detail: format!(
                    "{} · {}",
                    match c.exchanges.len() {
                        1 => crate::tr!("1 échange", "1 exchange").to_string(),
                        n => crate::trf!("{} échanges", "{} exchanges", n),
                    },
                    super::chrome::relative_time(c.at)
                ),
            })
            .collect()
    }

    /// The conversations to take up again, under the field of an empty conversation: a click
    /// brings one back, « Supprimer » forgets it.
    fn history_list(&mut self, ui: &mut egui::Ui, pid: &str, past: &[PastChat], t: &Tone) {
        ui.label(
            RichText::new(crate::tr!(
                "Conversations précédentes",
                "Earlier conversations"
            ))
            .size(12.0)
            .color(t.tertiary),
        );
        ui.add_space(4.0);
        let w = ui.available_width();
        let mut forget = None;
        for c in past {
            ui.horizontal(|ui| {
                let del_w = 80.0;
                if chat_row(ui, c, false, (w - del_w).max(120.0), t)
                    .on_hover_text(crate::tr!(
                        "Reprendre cette conversation",
                        "Take this conversation up again"
                    ))
                    .clicked()
                {
                    self.resume_chat(pid, &c.id);
                }
                if super::projects::quiet_link(ui, crate::tr!("Supprimer", "Delete"), t)
                    .on_hover_text(crate::tr!(
                        "Retirer cette conversation de l'historique",
                        "Remove this conversation from the history"
                    ))
                    .clicked()
                {
                    forget = Some(c.id.clone());
                }
            });
        }
        if let Some(id) = forget {
            self.forget_chat(pid, &id);
        }
    }

    /// « Historique (n) ▾ » in the head of a conversation: a menu of the kept ones, the one
    /// shown ticked; choosing another brings it back (the one left stays in the history).
    fn history_menu(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        past: &[PastChat],
        shown: &str,
        t: &Tone,
    ) {
        let btn = super::projects::quiet_link(
            ui,
            &crate::trf!("Historique ({}) ▾", "History ({}) ▾", past.len()),
            t,
        )
        .on_hover_text(crate::tr!(
            "Reprendre une conversation précédente",
            "Take an earlier conversation up again"
        ));
        let mut chosen = None;
        egui::Popup::menu(&btn)
            .id(btn.id.with("chat-history"))
            .show(|ui| {
                const W: f32 = 340.0;
                ui.set_width(W);
                for c in past {
                    if chat_row(ui, c, c.id == shown, W, t).clicked() {
                        chosen = Some(c.id.clone());
                        ui.close();
                    }
                }
            });
        if let Some(id) = chosen.filter(|id| id != shown) {
            self.resume_chat(pid, &id);
        }
    }
}

/// A kept conversation, as the lists show it.
struct PastChat {
    id: String,
    /// Its first question, on one line.
    title: String,
    /// How many exchanges, and when the last was.
    detail: String,
}

/// One conversation of a list: its first question and, in grey, its exchanges and age; a tick
/// before the one shown.
fn chat_row(ui: &mut egui::Ui, c: &PastChat, on: bool, w: f32, t: &Tone) -> egui::Response {
    let font = FontId::proportional(13.0);
    let small = FontId::proportional(11.5);
    let p = ui.painter();
    let d = p.layout_no_wrap(c.detail.clone(), small, t.tertiary);
    let room = (w - 22.0 - 16.0 - d.size().x).max(40.0);
    let mut job = egui::text::LayoutJob::simple_singleline(c.title.clone(), font, t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let g = p.layout_job(job);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(w, g.size().y + 10.0), egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 5.0, t.hover);
    }
    let y = rect.center().y;
    if on {
        p.text(
            egui::pos2(rect.left() + 10.0, y),
            egui::Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(12.0),
            t.text,
        );
    }
    p.galley(
        egui::pos2(rect.left() + 22.0, y - g.size().y / 2.0),
        g,
        t.text,
    );
    p.galley(
        egui::pos2(rect.right() - 8.0 - d.size().x, y - d.size().y / 2.0),
        d,
        t.tertiary,
    );
    let text = format!("{} · {}", c.title, c.detail);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItemRadio, true, on, &text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
