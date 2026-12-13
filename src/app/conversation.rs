//! A project's conversation with the AI: the question asked from the compact field of the
//! project page (« Question rapide »), the AI's answer and the rest of the exchange, with the
//! field to reply under it. One view, drawn in two places: in full page, where it takes the
//! place of the page's content (the page bar stays) until « ‹ project » is clicked or another
//! page is opened, and in the right-hand panel (`side`).
//! « Agrandir » takes it from the panel to the full page, « Dans le volet » brings it back.

use super::*;
use crate::sessions::Tool;
use std::collections::HashMap;

fn open_key() -> egui::Id {
    egui::Id::unique("conversation-page-request")
}

/// Show this project's conversation in full page (asked from a button of its page).
pub fn open(ctx: &egui::Context, project: &str) {
    ctx.data_mut(|d| d.insert_temp(open_key(), project.to_string()));
}

fn reopen_key() -> egui::Id {
    egui::Id::unique("conversation-reopen-request")
}

/// Take project `project`'s kept conversation `chat` up again, from the sessions of its page:
/// in the built-in terminal when its session can be reopened there, else in the right-hand
/// panel.
pub(super) fn reopen(ctx: &egui::Context, project: &str, chat: &str) {
    let asked = (project.to_string(), chat.to_string());
    ctx.data_mut(|d| d.insert_temp(reopen_key(), asked));
    ctx.request_repaint();
}

/// What reopens a kept conversation in a terminal; None when it left no session, its folder is
/// gone, or its AI no longer has the session (`held`; Claude Code deletes the old ones).
fn terminal_session(
    chat: &super::chat_history::SavedChat,
    held: impl Fn(Tool, &str) -> bool,
) -> Option<crate::sync::Resume> {
    let tool = Tool::from_name(&chat.tool)?;
    chat.resume.clone().filter(|r| {
        crate::sync::resumed_session(&r.cmd) == Some(r.session.as_str())
            && std::path::Path::new(&r.cwd).is_dir()
            && held(tool, &r.session)
    })
}

/// One of the AI's accounts on this computer holds its conversation `session`.
fn on_this_computer(tool: Tool, session: &str) -> bool {
    let agent = crate::sync::agent_of(tool);
    crate::accounts::homes(agent)
        .iter()
        .any(|home| crate::sessions::is_in(agent, home, session))
}

/// Where a project's conversation is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    /// In full page, in the page's centred column.
    Page,
    /// In the right-hand panel.
    Panel,
}

/// A link of a conversation's head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum HeadLink {
    /// « Ouvrir dans un terminal »: the answer's session, in the built-in terminal.
    Terminal,
    /// « Nouvelle conversation ».
    New,
    /// « Historique (n) ▾ ».
    History,
    /// « Agrandir » in the panel, « Dans le volet » in full page.
    Move,
}

/// The links of a conversation's head, from left to right: what can be done with the
/// exchange, then the way to the other place, always there. `answered`: the AI answered at
/// least once; `busy`: it is answering; `others`: other kept conversations to take up again;
/// `terminal`: the answer left a session and the project has the Terminal module.
pub(super) fn head_links(
    answered: bool,
    busy: bool,
    others: bool,
    terminal: bool,
) -> Vec<HeadLink> {
    let mut out = vec![];
    if answered && terminal {
        out.push(HeadLink::Terminal);
    }
    if answered && !busy {
        out.push(HeadLink::New);
    }
    if answered && !busy && others {
        out.push(HeadLink::History);
    }
    out.push(HeadLink::Move);
    out
}

impl NotesApp {
    /// Open the conversation a button asked for, if any.
    pub(super) fn take_conversation_page_request(&mut self, ctx: &egui::Context) {
        if let Some(p) = ctx.data_mut(|d| d.remove_temp::<String>(open_key())) {
            self.show_conversation_page(&p);
        }
        if let Some((p, chat)) = ctx.data_mut(|d| d.remove_temp::<(String, String)>(reopen_key())) {
            self.reopen_chat(ctx, &p, &chat);
        }
    }

    /// Project `pid`'s kept conversation `id`, taken up again (see `reopen`).
    fn reopen_chat(&mut self, ctx: &egui::Context, pid: &str, id: &str) {
        let Some(chat) = self.chats().get(id).cloned() else {
            return;
        };
        let busy = self.ai.asking(pid).is_some();
        let shown = self.ai.answers.get(pid).is_some_and(|a| a.chat == id);
        let terminal = self
            .ws
            .page(pid)
            .and_then(|p| p.project.as_ref())
            .is_some_and(|pr| pr.has_module(crate::project::Module::Terminal));
        let allowed = Tool::from_name(&chat.tool).is_some_and(|tool| {
            crate::space::current().may_run(crate::sync::agent_of(tool).ai().key())
        });
        // The AI is answering in it: not a second time on the same session.
        if terminal
            && allowed
            && !(busy && shown)
            && let Some(resume) = terminal_session(&chat, on_this_computer)
        {
            let open = self.terms.iter().position(|t| {
                let cmd = t.cmd.as_deref().unwrap_or_default();
                !t.exited() && cmd.split_whitespace().any(|word| word == resume.session)
            });
            match open {
                Some(i) => {
                    self.term_active = i;
                    self.term_open = true;
                    self.term_focus = true;
                }
                None => super::term_ui::request(
                    ctx,
                    &super::projects::resume_title(chat.title()),
                    &resume.cwd,
                    Some(resume.cmd),
                ),
            }
            return;
        }
        if busy && !shown {
            self.info(crate::tr!(
                "L'IA répond dans une autre conversation de ce projet : rouvrez celle-ci après sa réponse.",
                "The AI is answering in another conversation of this project: reopen this one after its answer."
            ));
        }
        self.resume_chat(pid, id);
        self.conversation_to_panel(pid);
    }

    /// Show project `pid`'s conversation in full page: the panel, if it showed it, closes
    /// (one place at a time, and one reply field).
    pub(super) fn show_conversation_page(&mut self, pid: &str) {
        if self.side_open && self.side_tab == 1 {
            self.side_open = false;
        }
        self.chat_page = Some(pid.to_string());
    }

    /// Bring project `pid`'s conversation from the full page into the right-hand panel; the
    /// page shows the project again.
    pub(super) fn conversation_to_panel(&mut self, pid: &str) {
        self.chat_page = None;
        self.side_open = true;
        self.side_tab = 1;
        // The conversation itself, not the AI's sessions the panel may have shown before.
        if self.panel_sessions.as_deref() == Some(pid) {
            self.panel_sessions = None;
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
        let pr = page.project.clone().unwrap_or_default();
        let avail = ui.available_width();
        let width = page_column_width(avail, false, 0.0);
        let margin = ((avail - width) / 2.0).max(10.0);
        ui.horizontal_top(|ui| {
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(12.0);
                self.conversation_view(ui, pid, &pr, &t, Place::Page);
            });
        });
    }

    /// Project `pid`'s conversation, the same in both places: its head, then the thread with
    /// its reply field, or, before any answer, the field for the first question and the
    /// earlier conversations.
    pub(super) fn conversation_view(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
        place: Place,
    ) {
        // On screen, in one place or the other: its last answer is read.
        self.ai.mark_read(pid);
        self.conversation_head(ui, pid, pr, t, place);
        ui.add_space(if place == Place::Page { 10.0 } else { 6.0 });
        // The thread fills the room down to its reply field, and what follows it (« Proposer
        // les tâches », « Valider le plan », the effort) stays in view. `thread_view` keeps
        // 122 px under its thread for the field alone; the links and the effort under it need
        // about 110 more, plus a bottom margin.
        let width = ui.available_width();
        let room = egui::vec2(width, (ui.available_height() - 140.0).max(200.0));
        let shown = ui
            .allocate_ui_with_layout(room, egui::Layout::top_down(egui::Align::Min), |ui| {
                self.thread_view(ui, pid, t, true)
            })
            .inner;
        if shown {
            if self.ai.asking(pid).is_some() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            }
            return;
        }
        self.first_question(ui, pid, pr, t);
    }

    /// The way back to the project (full page), the title and the AI menu, and what can be
    /// done with the whole exchange; the link to the other place last.
    fn conversation_head(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
        place: Place,
    ) {
        let busy = self.ai.asking(pid).is_some();
        match place {
            Place::Page => {
                let title = self
                    .ws
                    .page(pid)
                    .map(|p| p.display_title())
                    .unwrap_or_default();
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
                        self.head_actions(ui, pid, pr, t, place);
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(crate::tr!("Conversation", "Conversation"))
                            .font(bold(26.0))
                            .color(t.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.ai_menu(ui, pid, busy, t);
                    });
                });
            }
            Place::Panel => {
                // The panel is narrow: the AI menu on the left, the actions on a line of their
                // own under it, from the right.
                ui.horizontal(|ui| {
                    self.ai_menu(ui, pid, busy, t);
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.head_actions(ui, pid, pr, t, place);
                    });
                });
            }
        }
    }

    /// The links of a conversation's head (`head_links`), drawn in a right-to-left layout.
    fn head_actions(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
        place: Place,
    ) {
        let busy = self.ai.asking(pid).is_some();
        let answer = self.ai.answers.get(pid).cloned();
        let past = self.past_chats(pid);
        let shown = answer.as_ref().map(|a| a.chat.clone()).unwrap_or_default();
        let resume = answer
            .as_ref()
            .and_then(|a| a.resume.clone())
            .filter(|_| pr.has_module(crate::project::Module::Terminal));
        let links = head_links(
            answer.is_some(),
            busy,
            past.iter().any(|c| c.id != shown),
            resume.is_some(),
        );
        for link in links.into_iter().rev() {
            match link {
                HeadLink::Move => self.move_link(ui, pid, t, place),
                HeadLink::History => self.history_menu(ui, pid, &past, &shown, t),
                HeadLink::New => {
                    if super::projects::quiet_link(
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
                }
                HeadLink::Terminal => {
                    let (Some(a), Some(resume)) = (&answer, &resume) else {
                        continue;
                    };
                    if super::projects::quiet_link(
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
                }
            }
        }
    }

    /// « Agrandir » in the panel (to the full page), « Dans le volet » in full page (back to
    /// the panel, next to the project's page).
    fn move_link(&mut self, ui: &mut egui::Ui, pid: &str, t: &Tone, place: Place) {
        match place {
            Place::Page => {
                if super::projects::quiet_link(ui, crate::tr!("Dans le volet", "In the panel"), t)
                    .on_hover_text(crate::tr!(
                        "Continuer cette conversation dans le volet de droite, à côté de la page du projet",
                        "Carry this conversation on in the right-hand panel, next to the project's page"
                    ))
                    .clicked()
                {
                    self.conversation_to_panel(pid);
                }
            }
            Place::Panel => {
                if super::projects::quiet_link(ui, crate::tr!("Agrandir", "Enlarge"), t)
                    .on_hover_text(crate::tr!(
                        "Ouvrir cette conversation en pleine page",
                        "Open this conversation in full page"
                    ))
                    .clicked()
                {
                    if self.current.as_deref() == Some(pid) {
                        self.show_conversation_page(pid);
                    } else {
                        // From one of its pages: to the project, then its conversation
                        // (opened next frame, after `navigate` has left any other).
                        self.navigate(pid.to_string());
                        open(ui.ctx(), pid);
                    }
                }
            }
        }
    }

    /// The AIs of this computer a conversation can go to: those installed that the space
    /// allows and that answer questions (Antigravity doesn't yet). Plugged into Orchestra or
    /// not: a question runs their command line, as « Automatique » does.
    fn chat_tools(&self) -> Vec<Tool> {
        use crate::auto::Agent;
        let installed: Vec<crate::setup::Ai> = self
            .ais
            .states
            .lock_or_recover()
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|s| s.installed)
            .map(|s| s.ai)
            .collect();
        let space = crate::space::current();
        Agent::ALL
            .into_iter()
            .filter(|a| installed.contains(&a.ai()) && space.may_run(a.ai().key()))
            .filter_map(|a| match a {
                Agent::ClaudeCode => Some(Tool::ClaudeCode),
                Agent::Codex => Some(Tool::Codex),
                Agent::Vibe => Some(Tool::Vibe),
                Agent::Copilot => Some(Tool::Copilot),
                Agent::Antigravity => None,
            })
            .collect()
    }

    /// « IA : Automatique ▾ » beside the title: the AI and model of the conversation. Before
    /// the first question every AI of this computer can be chosen, with its models, and
    /// « Automatique » (the default); once the conversation has begun its AI stays (its
    /// session can't move to another one) and only its model changes, for the next replies.
    fn ai_menu(&mut self, ui: &mut egui::Ui, pid: &str, busy: bool, t: &Tone) {
        // The thread's AI, once it answered.
        let thread = self
            .ai
            .answers
            .get(pid)
            .and_then(|a| a.tool.map(|tool| (tool, a.model.clone())));
        let now = match &thread {
            Some((tool, model)) => super::ai_fill::ChatAi {
                tool: Some(*tool),
                model: model.clone(),
            },
            None => self.ai.chat_ai.get(pid).cloned().unwrap_or_default(),
        };
        let shown = match (now.tool, &now.model) {
            (None, _) => crate::tr!("Automatique", "Automatic").to_string(),
            (Some(tool), None) => tool.label().to_string(),
            (Some(tool), Some(m)) => {
                format!("{} · {}", tool.label(), model_label(ui.ctx(), tool, m))
            }
        };
        let btn = ui
            .add_enabled_ui(!busy, |ui| {
                super::projects::quiet_link(ui, &crate::trf!("IA : {} ▾", "AI: {} ▾", shown), t)
            })
            .inner
            .on_hover_text(match thread {
                Some(_) => crate::tr!(
                    "Le modèle des prochaines réponses. L'IA d'une conversation commencée ne change pas : « Nouvelle conversation » pour en choisir une autre.",
                    "The model of the next replies. The AI of a conversation under way doesn't change: « New conversation » to choose another one."
                ),
                None => crate::tr!(
                    "L'IA et le modèle de cette conversation. Automatique : l'IA qui a travaillé sur le projet, sinon la première branchée, avec son modèle par défaut.",
                    "The AI and model of this conversation. Automatic: the AI that worked on the project, else the first one plugged in, on its default model."
                ),
            });
        if btn.clicked() {
            // The lists are read again each time the menu opens (an AI may have updated its own).
            ui.ctx().data_mut(|d| d.remove_temp::<Models>(models_key()));
        }
        let tools = match &thread {
            Some((tool, _)) => vec![*tool],
            None => self.chat_tools(),
        };
        let mut chosen: Option<super::ai_fill::ChatAi> = None;
        egui::Popup::menu(&btn)
            .id(btn.id.with("chat-ai"))
            .show(|ui| {
                const W: f32 = 300.0;
                ui.set_width(W);
                if thread.is_none() {
                    let auto = super::ai_fill::ChatAi::default();
                    let name = crate::tr!("Automatique", "Automatic");
                    if menu_row(ui, name, "", name, now == auto, W, t).clicked() {
                        chosen = Some(auto);
                        ui.close();
                    }
                }
                for tool in tools {
                    ui.add_space(6.0);
                    ui.label(RichText::new(tool.label()).size(11.5).color(t.tertiary));
                    let default = super::ai_fill::ChatAi {
                        tool: Some(tool),
                        model: None,
                    };
                    let title = crate::tr!("Modèle par défaut", "Default model");
                    let name = format!("{} · {title}", tool.label());
                    if menu_row(ui, title, "", &name, now == default, W, t).clicked() {
                        chosen = Some(default);
                        ui.close();
                    }
                    for (id, label) in models_of(ui.ctx(), tool) {
                        // The id in grey when the name doesn't say it (« Opus » / opus-4-5).
                        let detail = if label.eq_ignore_ascii_case(&id) {
                            ""
                        } else {
                            id.as_str()
                        };
                        let name = format!("{} · {label}", tool.label());
                        let on =
                            now.tool == Some(tool) && now.model.as_deref() == Some(id.as_str());
                        let row = menu_row(ui, &label, detail, &name, on, W, t);
                        let pick = super::ai_fill::ChatAi {
                            tool: Some(tool),
                            model: Some(id),
                        };
                        if row.clicked() {
                            chosen = Some(pick);
                            ui.close();
                        }
                    }
                }
            });
        let Some(c) = chosen.filter(|c| *c != now) else {
            return;
        };
        if thread.is_some() {
            // The conversation goes on with this model, kept with it.
            if let Some(mut a) = self.ai.answers.get(pid).cloned() {
                a.model = c.model.clone();
                if !a.chat.is_empty() {
                    self.keep_chat(pid, &a);
                }
                self.ai.answers.insert(pid.to_string(), a);
            }
        }
        // And the next conversations, until changed.
        if c == super::ai_fill::ChatAi::default() {
            self.ai.chat_ai.remove(pid);
        } else {
            self.ai.chat_ai.insert(pid.to_string(), c);
        }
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
        if let Some((text, framing)) = first_field(ui, &mut self.thread_draft, t) {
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
                    framing,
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

/// The field of the first question. Returns the text to send, and whether the AI must give
/// its opinion first (« Avis d'abord », only there once something is typed).
fn first_field(ui: &mut egui::Ui, draft: &mut String, t: &Tone) -> Option<(String, bool)> {
    let hint = crate::tr!(
        "Écrire à l'IA… (Entrée pour envoyer)",
        "Write to the AI… (Enter to send)"
    );
    // The field and « Envoyer » right under it (the button's row takes the height it is
    // given, and centres the button in it: two lines of field, a gap and the button).
    let room = egui::vec2(ui.available_width(), 76.0);
    ui.allocate_ui_with_layout(room, egui::Layout::top_down(egui::Align::Min), |ui| {
        super::side::composer_beside(ui, draft, hint, true, false, |ui| {
            super::projects::quiet_link(ui, crate::tr!("Avis d'abord", "Opinion first"), t)
                .on_hover_text(crate::tr!(
                    "L'IA donne son avis sur l'idée et pose ses questions avant toute étape.",
                    "The AI gives its opinion on the idea and asks its questions before any step."
                ))
                .clicked()
        })
    })
    .inner
}

/// A kept conversation, as the lists show it.
struct PastChat {
    id: String,
    /// Its first question, on one line.
    title: String,
    /// How many exchanges, and when the last was.
    detail: String,
}

/// The models of each AI listed in the « IA » menu (id, name), read once per opening.
type Models = HashMap<&'static str, Vec<(String, String)>>;

fn models_key() -> egui::Id {
    egui::Id::unique("conversation-ai-models")
}

/// The models `tool` can be started with (id, name), from its own list when it has one, else
/// the catalog's; those the account's plan leaves out are not offered.
fn models_of(ctx: &egui::Context, tool: Tool) -> Vec<(String, String)> {
    if let Some(m) = ctx.data(|d| {
        d.get_temp::<Models>(models_key())
            .and_then(|m| m.get(tool.name()).cloned())
    }) {
        return m;
    }
    let list: Vec<(String, String)> = crate::catalog::available(crate::sync::agent_of(tool))
        .into_iter()
        .filter(|m| !m.needs_higher_plan)
        .map(|m| (m.id, m.label))
        .collect();
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Models>(models_key())
            .insert(tool.name(), list.clone())
    });
    list
}

/// The name of `tool`'s model `id`, as its list gives it; the id itself when it isn't listed.
fn model_label(ctx: &egui::Context, tool: Tool, id: &str) -> String {
    models_of(ctx, tool)
        .into_iter()
        .find(|(m, _)| m == id)
        .map_or_else(|| id.to_string(), |(_, label)| label)
}

/// One conversation of a list: its first question and, in grey, its exchanges and age; a tick
/// before the one shown.
fn chat_row(ui: &mut egui::Ui, c: &PastChat, on: bool, w: f32, t: &Tone) -> egui::Response {
    let name = format!("{} · {}", c.title, c.detail);
    menu_row(ui, &c.title, &c.detail, &name, on, w, t)
}

/// A row of a menu or list: its title, a detail in grey on the right, a tick before the one
/// chosen; `name` is what screen readers and tests read.
pub(super) fn menu_row(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    name: &str,
    on: bool,
    w: f32,
    t: &Tone,
) -> egui::Response {
    let font = FontId::proportional(13.0);
    let small = FontId::proportional(11.5);
    let p = ui.painter();
    let d = p.layout_no_wrap(detail.to_string(), small, t.tertiary);
    let room = (w - 22.0 - 16.0 - d.size().x).max(40.0);
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_string(), font, t.text);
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
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItemRadio, true, on, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::super::chat_history::SavedChat;
    use super::{HeadLink::*, egui, first_field, head_links, terminal_session};
    use egui_kittest::kittest::Queryable;

    /// « Avis d'abord » is there only once something is typed, and sends the question asking
    /// for an opinion; « Envoyer » and Enter send it as it is.
    #[test]
    fn the_first_question_can_ask_for_an_opinion_first() {
        type S = (String, Option<(String, bool)>);
        let t = super::tone(false);
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder()
            .with_size([300.0, 120.0])
            .build_ui_state(
                move |ui, (draft, sent): &mut S| {
                    if !fonts {
                        fonts = true;
                        super::setup_fonts(ui.ctx());
                        return;
                    }
                    if let Some(s) = first_field(ui, draft, &t) {
                        *sent = Some(s);
                    }
                },
                S::default(),
            );
        let opinion = crate::tr!("Avis d'abord", "Opinion first");
        let sent = |framing| Some(("Un mode hors ligne ?".to_string(), framing));
        h.run();
        assert!(h.query_by_label(opinion).is_none());
        h.state_mut().0 = "  ".into();
        h.run();
        assert!(h.query_by_label(opinion).is_none());

        h.state_mut().0 = "Un mode hors ligne ?".into();
        h.run();
        h.get_by_label(opinion).click();
        h.run();
        assert_eq!(h.state_mut().1.take(), sent(true));
        // Sent: the field is empty, the link gone.
        assert!(h.state().0.is_empty());
        assert!(h.query_by_label(opinion).is_none());

        h.state_mut().0 = "Un mode hors ligne ?".into();
        h.run();
        h.get_by_label(crate::tr!("Envoyer", "Send")).click();
        h.run();
        assert_eq!(h.state_mut().1.take(), sent(false));

        h.state_mut().0 = "Un mode hors ligne ?".into();
        h.run();
        h.get_by_role(egui::accesskit::Role::MultilineTextInput)
            .focus();
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state_mut().1.take(), sent(false));
    }

    /// A kept conversation goes back to a terminal only with a session its AI still has, in a
    /// folder still there; every other one is for the panel.
    #[test]
    fn a_kept_conversation_reopens_in_a_terminal_only_with_its_session() {
        const ID: &str = "abc12345-0000";
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        let chat = |tool: &str, cwd: &str, cmd: &str| SavedChat {
            tool: tool.into(),
            resume: Some(crate::sync::Resume {
                session: ID.into(),
                cwd: cwd.into(),
                cmd: cmd.into(),
            }),
            ..Default::default()
        };
        let opens = |c: &SavedChat| terminal_session(c, |_, id| id == ID).is_some();
        let claude = chat("claude-code", &here, "claude --resume abc12345-0000");
        assert!(opens(&claude));
        assert!(opens(&chat("codex", &here, "codex resume abc12345-0000")));
        // Deleted by its AI, or never kept.
        assert!(terminal_session(&claude, |_, _| false).is_none());
        let none = SavedChat {
            resume: None,
            ..claude.clone()
        };
        assert!(!opens(&none));
        // Its folder is gone, or the command reopens something else.
        let gone = chat("claude-code", "/nulle/part", "claude --resume abc12345-0000");
        assert!(!opens(&gone));
        assert!(!opens(&chat("claude-code", &here, "claude --resume def67890-0000")));
        assert!(!opens(&chat("claude-code", &here, "ls")));
    }

    #[test]
    fn the_way_to_the_other_place_is_always_in_the_head() {
        // Before any answer: only « Agrandir » / « Dans le volet », kept conversations or not.
        assert_eq!(head_links(false, false, false, false), vec![Move]);
        assert_eq!(head_links(false, false, true, true), vec![Move]);
        assert_eq!(head_links(false, true, true, true), vec![Move]);
        // An answer: a new conversation, the history when there are others, the terminal
        // when the answer left a session the project can open; the way across last.
        assert_eq!(head_links(true, false, false, false), vec![New, Move]);
        assert_eq!(
            head_links(true, false, true, true),
            vec![Terminal, New, History, Move]
        );
        // While the AI answers, the exchange stays: no new conversation, no history.
        assert_eq!(head_links(true, true, true, true), vec![Terminal, Move]);
        assert_eq!(head_links(true, true, false, false), vec![Move]);
    }
}
