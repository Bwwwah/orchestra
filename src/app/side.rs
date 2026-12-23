//! The right-hand panel of a page. In a project: the team discussion (opened by the page bar's
//! « people » icon) or the AI conversation (opened by the floating ball, a kept conversation or
//! a session carried on), one at a time under its title. The AI conversation is the project's
//! (`conversation`); one click away, the AI's own sessions read live from Claude Code / Codex
//! and, for a project without code, the panel's former conversation (`side_chat`). On a page
//! that belongs to no project: the AI conversation about that page, and nothing else.

use super::chrome::relative_time;
use super::*;
use crate::model::ChatMsg;
use crate::sessions::{SessionInfo, Turn, Who};
use std::sync::Arc;

const BLUE: Color32 = super::style::BLUE;

/// « Reprendre la session avec l'IA » of a quick question: its AI conversation, to show in
/// this panel (« Conversation IA »), asked from a card deep in the project page.
#[derive(Clone, Default)]
pub struct ConversationRequest {
    pub project: String,
    /// The terminal tab's title, if the conversation must open in a terminal instead.
    pub title: String,
    pub resume: crate::sync::Resume,
    /// When it was asked (`egui` time): the session list catches up within seconds.
    pub at: f64,
}

/// How long to wait for the conversation to appear among the project's sessions before
/// opening it in a terminal instead.
const CONVERSATION_WAIT_S: f64 = 15.0;

fn conversation_key() -> egui::Id {
    egui::Id::unique("side-conversation-request")
}

fn pending_key() -> egui::Id {
    egui::Id::unique("side-conversation-pending")
}

/// A reply typed under a quick question's thread, waiting to be sent to the AI.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadReply {
    pub project: String,
    pub text: String,
    /// The reply asks for the validated plan, which is written into the project's notes.
    pub plan: bool,
}

pub fn reply_key() -> egui::Id {
    egui::Id::unique("side-quick-thread-reply")
}

fn thread_key() -> egui::Id {
    egui::Id::unique("side-quick-thread-request")
}

fn thread_focus_key() -> egui::Id {
    egui::Id::unique("side-quick-thread-focus")
}

pub(super) fn user_bubble(ui: &mut egui::Ui, text: &str, t: &Tone) {
    egui::Frame::new()
        .fill(t.card)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let font = faces::Faces::of(ui.ctx()).text(13.5);
            ui.add(egui::Label::new(RichText::new(text).font(font).color(t.text)).wrap());
        });
}

/// Open this panel on the question/answer thread of a project's quick question, the cursor
/// in its reply field.
pub fn open_thread(ctx: &egui::Context, project: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(thread_key(), project.to_string());
        d.insert_temp(thread_focus_key(), true);
    });
}

/// A quick question and its answer as a thread of messages: the question in a bubble, the
/// answer (Markdown) below it, or the error that came instead. `in_project`: the answer can be
/// turned into a task, a decision or a page of the project.
fn thread(
    ui: &mut egui::Ui,
    pid: &str,
    (q, a, by, steps): (&str, &Result<String, String>, &str, usize),
    in_project: bool,
    t: &Tone,
) {
    user_bubble(ui, q, t);
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        ui.label(
            RichText::new("●")
                .size(10.0)
                .color(super::style::CORAL),
        );
        let w = ui.available_width();
        ui.vertical(|ui| {
            ui.set_max_width(w);
            match a {
                Ok(md) => {
                    super::rich::markdown(ui, md, 13.5, t);
                    // Each answer of the thread proposes its steps in the Steps box.
                    if steps > 0 {
                        let s = crate::i18n::plural(steps);
                        ui.label(
                            RichText::new(crate::trf!(
                                "{} tâche{s} proposée{s} dans l'onglet Tâches : cochez celles à garder.",
                                "{} task{s} proposed in the Tasks tab: tick the ones to keep.",
                                steps
                            ))
                            .size(12.5)
                            .color(super::style::GREEN),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        if !by.is_empty() {
                            ui.label(
                                RichText::new(crate::trf!("réponse de {}", "answer by {}", by))
                                    .size(11.5)
                                    .color(t.tertiary),
                            );
                            ui.add_space(6.0);
                        }
                        if in_project {
                            message_actions(ui, pid, md, by, t);
                        }
                    });
                }
                Err(e) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::trf!("Pas de réponse : {e}", "No answer: {e}"))
                                .size(12.5)
                                .color(super::style::ORANGE),
                        )
                        .wrap(),
                    );
                }
            }
        });
    });
}

/// Under an answer of the AI: « + Tâche », « + Décision », « + Page » turn it, in one click,
/// into a task, a decision or a page of the project. Once done, « ✓ » replaces the « + ».
fn message_actions(ui: &mut egui::Ui, pid: &str, md: &str, by: &str, t: &Tone) {
    use super::chat_actions::{self, Kind};
    let items = [
        (
            Kind::Task,
            crate::tr!("+ Tâche", "+ Task"),
            crate::tr!("Tâche ajoutée au projet.", "Task added to the project."),
            crate::tr!(
                "Ajouter une tâche au projet : la première ligne de ce message en titre, le message entier en détail.",
                "Add a task to the project: this message's first line as its title, the whole message as its details."
            ),
        ),
        (
            Kind::Decision,
            crate::tr!("+ Décision", "+ Decision"),
            crate::tr!("Décision notée dans le projet.", "Decision noted in the project."),
            crate::tr!(
                "Noter ce message parmi les décisions du projet, signé de votre nom et de l'IA qui l'a écrit.",
                "Note this message among the project's decisions, signed with your name and the AI that wrote it."
            ),
        ),
        (
            Kind::Page,
            crate::tr!("+ Page", "+ Page"),
            crate::tr!("Page créée dans le projet.", "Page created in the project."),
            crate::tr!(
                "Créer une page du projet avec ce message : sa première ligne en titre, le reste en blocs (listes, code…).",
                "Create a project page with this message: its first line as the title, the rest as blocks (lists, code…)."
            ),
        ),
    ];
    for (kind, label, done, tip) in items {
        if chat_actions::done(ui.ctx(), pid, md, kind) {
            // « ✓ Tâche » in the place of « + Tâche », as wide: a second quick click lands on
            // the link it aimed at, not on its neighbour pushed under the pointer.
            let shown = label.replacen('+', "✓", 1);
            super::projects::quiet_link(ui, &shown, t).on_hover_text(done);
            continue;
        }
        if super::projects::quiet_link(ui, label, t)
            .on_hover_text(tip)
            .clicked()
        {
            chat_actions::queue(
                ui.ctx(),
                chat_actions::Action {
                    project: pid.to_string(),
                    kind,
                    text: md.to_string(),
                    by: by.to_string(),
                },
            );
        }
    }
}

pub fn open_conversation(
    ctx: &egui::Context,
    project: &str,
    title: &str,
    resume: crate::sync::Resume,
) {
    let at = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        d.insert_temp(
            conversation_key(),
            ConversationRequest {
                project: project.into(),
                title: title.into(),
                resume,
                at,
            },
        )
    });
}

/// What the panel's AI conversation does about a conversation asked for and not yet listed
/// among the project's sessions (`listed`): show it, wait for it, or give up on the panel.
#[derive(Debug, PartialEq)]
enum Waiting {
    Listed,
    Wait,
    /// Not listed in time: open it in a terminal.
    GiveUp,
    /// Asked long ago (the panel was closed meanwhile): forget it, no terminal by surprise.
    Expired,
}

fn waiting(listed: bool, asked_at: f64, now: f64) -> Waiting {
    let age = now - asked_at;
    if listed {
        Waiting::Listed
    } else if age < CONVERSATION_WAIT_S {
        Waiting::Wait
    } else if age < CONVERSATION_WAIT_S + 10.0 {
        Waiting::GiveUp
    } else {
        Waiting::Expired
    }
}

/// A steady colour per person, for the round faces.
pub(super) fn person_color(name: &str) -> Color32 {
    const COLORS: [Color32; 8] = [
        Color32::from_rgb(214, 90, 75),
        Color32::from_rgb(70, 140, 210),
        Color32::from_rgb(90, 160, 90),
        Color32::from_rgb(200, 140, 40),
        Color32::from_rgb(150, 100, 200),
        Color32::from_rgb(40, 160, 160),
        Color32::from_rgb(200, 90, 150),
        Color32::from_rgb(120, 120, 120),
    ];
    let h = name
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    COLORS[(h % 8) as usize]
}

pub(super) fn face(ui: &mut egui::Ui, name: &str) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(r.center(), 13.0, person_color(name));
    let initial: String = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        semibold(12.5),
        Color32::WHITE,
    );
}

/// The panel's top line: the title of what it shows (`tab`: 0 the team discussion, 1 the AI
/// conversation) and the cross. True when the cross is clicked.
fn panel_head(ui: &mut egui::Ui, tab: u8, t: &Tone) -> bool {
    let title = if tab == 0 {
        crate::tr!("Discussion du projet", "Project discussion")
    } else {
        crate::tr!("Conversation IA", "AI conversation")
    };
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        ui.label(RichText::new(title).font(semibold(15.0)).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            icons::button(
                ui,
                icons::Icon::Close,
                24.0,
                t.secondary,
                t.hover,
                crate::tr!("Fermer le volet", "Close the panel"),
            )
            .clicked()
        })
        .inner
    })
    .inner
}

/// A text box that sends on Enter (Maj+Entrée: new line). Returns the text to send.
pub(super) fn composer(
    ui: &mut egui::Ui,
    draft: &mut String,
    hint: &str,
    enabled: bool,
) -> Option<String> {
    composer_focused(ui, draft, hint, enabled, false)
}

/// `composer`, with the cursor put in its field when `focus` is set (the panel just opened to reply).
fn composer_focused(
    ui: &mut egui::Ui,
    draft: &mut String,
    hint: &str,
    enabled: bool,
    focus: bool,
) -> Option<String> {
    composer_beside(ui, draft, hint, enabled, focus, |_| false).map(|(text, _)| text)
}

/// `composer_focused` with another way to send, drawn by `beside` left of « Envoyer » once
/// something is typed (true: clicked). Returns the text, and whether it was sent that way.
pub(super) fn composer_beside(
    ui: &mut egui::Ui,
    draft: &mut String,
    hint: &str,
    enabled: bool,
    focus: bool,
    beside: impl FnOnce(&mut egui::Ui) -> bool,
) -> Option<(String, bool)> {
    let mut send = None;
    ui.add_enabled_ui(enabled, |ui| {
        let r = ui.add(
            egui::TextEdit::multiline(draft)
                .hint_text(faces::hint(ui, hint))
                .font(faces::field(ui))
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if focus && enabled {
            r.request_focus();
        }
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let clickable = !draft.trim().is_empty();
            let clicked = ui
                .add_enabled_ui(clickable, |ui| {
                    super::style::primary(ui, crate::tr!("Envoyer", "Send"))
                })
                .inner
                .clicked();
            let other = clickable && beside(ui);
            if enter || clicked || other {
                let text = draft.trim().to_string();
                draft.clear();
                if !text.is_empty() {
                    send = Some((text, other));
                }
                if enter {
                    r.request_focus();
                }
            }
        });
    });
    send
}

impl NotesApp {
    /// Open this panel on the conversation a button asked for, if any.
    pub(super) fn take_conversation_request(&mut self, ctx: &egui::Context) {
        if let Some(p) = ctx.data_mut(|d| d.remove_temp::<String>(thread_key())) {
            self.show_conversation(&p);
            self.panel_sessions = None;
            self.ai_session = None;
        }
        let Some(r) = ctx.data_mut(|d| d.remove_temp::<ConversationRequest>(conversation_key()))
        else {
            return;
        };
        self.side_open = true;
        self.side_tab = 1;
        self.panel_sessions = Some(r.project.clone());
        // A project without code shows its own conversation unless a session is asked for.
        self.talks.sessions_of = Some(r.project.clone());
        self.ai_session = Some(r.resume.session.clone());
        ctx.data_mut(|d| d.insert_temp(pending_key(), r));
    }

    /// The right-hand panel, when open. A page that belongs to no project has no discussion:
    /// open on it, the panel is out of sight there and back in the next project.
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui, page_fill: Color32) {
        if !self.side_open || self.view != View::Page || self.settings_shown() {
            return;
        }
        let Some(cur) = self.current.clone() else {
            return;
        };
        let Some(pid) = super::conversation::talk_page(&self.ws, &cur) else {
            return;
        };
        let project = self
            .ws
            .project_of(&cur)
            .map(|p| (p.display_title(), p.project.clone().unwrap_or_default()));
        if project.is_none() && self.side_tab == 0 {
            return;
        }
        let t = tone(ui.visuals().dark_mode);
        let resp = egui::Panel::right("volet")
            .resizable(true)
            .default_size(360.0)
            .size_range(280.0..=640.0)
            .frame(
                egui::Frame::new()
                    .fill(page_fill)
                    .stroke(egui::Stroke::new(1.0, t.border))
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                if panel_head(ui, self.side_tab, &t) {
                    self.side_open = false;
                }
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter()
                    .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, t.border));
                ui.add_space(6.0);
                match &project {
                    Some((title, pr)) if self.side_tab == 0 => {
                        self.discussion(ui, &pid, title, pr, &t)
                    }
                    Some((_, pr)) => self.ai_conversation(ui, &pid, pr, &t),
                    None => self.conversation_view(ui, &pid, None, &t),
                }
            });
        self.side_w = resp.response.rect.width();
    }

    fn discussion(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        title: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        ui.label(RichText::new(title).font(semibold(14.0)).color(t.text));
        let (status, color) = if !pr.shared {
            (
                crate::tr!(
                    "Projet privé : la discussion ne quitte pas cette machine. Partagez le projet pour en parler avec l'équipe.",
                    "Private project: the discussion doesn't leave this computer. Share the project to talk about it with the team."
                ),
                t.tertiary,
            )
        } else if self.live.is_some() {
            (
                crate::tr!("En direct avec l'équipe.", "Live with the team."),
                super::style::GREEN,
            )
        } else if self.ws.settings.collab.connector != ConnectorKind::None {
            (
                crate::tr!(
                    "Partagé : les messages partent à la prochaine synchronisation.",
                    "Shared: messages go out at the next sync."
                ),
                t.tertiary,
            )
        } else {
            (
                crate::tr!(
                    "Partagé, mais personne n'est encore relié : « Inviter », en haut de la page.",
                    "Shared, but nobody is linked yet: “Invite”, at the top of the page."
                ),
                super::style::ORANGE,
            )
        };
        ui.add(egui::Label::new(RichText::new(status).size(12.0).color(color)).wrap());
        ui.add_space(6.0);
        let me = self.my_name();
        // Only a team space knows its members by id.
        let my_id = if self.ws.whole_shared {
            super::members_ui::team_cx(ui.ctx(), false).me
        } else {
            String::new()
        };
        let mut msgs: Vec<&ChatMsg> = self.ws.chat.values().filter(|m| m.project == pid).collect();
        msgs.sort_by_key(|m| m.at);
        let composer_h = 86.0;
        egui::ScrollArea::vertical()
            .id_salt(("chat", pid))
            .max_height((ui.available_height() - composer_h).max(80.0))
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if msgs.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(crate::tr!("Pas encore de message.", "No message yet."))
                                .color(t.tertiary),
                        );
                    });
                }
                let mut last: Option<&ChatMsg> = None;
                for m in msgs {
                    // Messages from the same person within 5 minutes are grouped.
                    let grouped = last.is_some_and(|l| {
                        m.same_author(l) && m.at.saturating_sub(l.at) < 5 * 60_000
                    });
                    let name = m.author_name(&pr.members);
                    ui.horizontal_top(|ui| {
                        if grouped {
                            ui.add_space(34.0);
                        } else {
                            face(ui, name);
                            ui.add_space(4.0);
                        }
                        let w = ui.available_width();
                        ui.vertical(|ui| {
                            ui.set_max_width(w);
                            if !grouped {
                                ui.horizontal(|ui| {
                                    let who = if m.is_by(&my_id, &me) {
                                        crate::trf!("{} (vous)", "{} (you)", name)
                                    } else {
                                        name.to_string()
                                    };
                                    ui.label(RichText::new(who).font(semibold(13.0)).color(t.text));
                                    ui.label(
                                        RichText::new(relative_time(m.at))
                                            .size(11.5)
                                            .color(t.tertiary),
                                    );
                                });
                            }
                            super::rich::markdown(ui, &m.text, 13.5, t);
                        });
                    });
                    ui.add_space(if grouped { 2.0 } else { 8.0 });
                    last = Some(m);
                }
            });
        ui.add_space(6.0);
        if let Some(text) = composer(
            ui,
            &mut self.chat_draft,
            crate::tr!(
                "Écrire à l'équipe… (Entrée pour envoyer)",
                "Write to the team… (Enter to send)"
            ),
            true,
        ) {
            self.post_chat(ui.ctx(), pid, text);
        }
    }

    /// Writes `text` in project `pid`'s team discussion, signed by this person.
    pub(super) fn post_chat(&mut self, ctx: &egui::Context, pid: &str, text: String) {
        let me = self.my_name();
        // Only a team space knows its members by id.
        let my_id = if self.ws.whole_shared {
            super::members_ui::team_cx(ctx, false).me
        } else {
            String::new()
        };
        // Under the member's name when the space knows this person, so that copies made
        // before ids show the same one.
        let author = self
            .ws
            .page(pid)
            .and_then(|p| p.project.as_ref())
            .and_then(|pr| {
                pr.members
                    .iter()
                    .find(|m| !my_id.is_empty() && m.id == my_id)
            })
            .map_or(me, |m| m.name.clone());
        let m = ChatMsg {
            id: crate::model::new_id(),
            project: pid.to_string(),
            author,
            author_id: my_id,
            text,
            at: crate::model::now_ms(),
        };
        self.ws.chat.insert(m.id.clone(), m);
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    /// The thread of the project's conversation with a field under it to answer the AI.
    /// False when the project has no answer yet. A reply sent is queued as a `ThreadReply`,
    /// for whoever carries the conversation on.
    /// `in_project`: false on a page that belongs to no project, where the thread and its reply
    /// field stand alone: no session to resume, no task, no plan, no effort to choose.
    pub(super) fn thread_view(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        t: &Tone,
        in_project: bool,
    ) -> bool {
        let Some(a) = self.ai.answers.get(pid) else {
            return false;
        };
        let busy = self.ai.asking(pid).is_some();
        let resume = a.resume.clone().filter(|_| in_project);
        let question = a.question.clone();
        if let Some(resume) = resume {
            if super::projects::quiet_link(
                ui,
                crate::tr!("Reprendre la session avec l'IA", "Resume the session with the AI"),
                t,
            )
            .on_hover_text(crate::tr!(
                "Quitter ce fil pour la session Claude Code ou Codex de l'IA qui a répondu, avec tout son contexte ; vous lui écrivez ensuite par son terminal.",
                "Leave this thread for the Claude Code or Codex session of the AI that answered, with all its context; you then write to it through its terminal."
            ))
            .clicked()
            {
                open_conversation(
                    ui.ctx(),
                    pid,
                    &super::projects::resume_title(&question),
                    resume,
                );
            }
        } else if a.resume.is_none() {
            ui.label(
                RichText::new(crate::tr!(
                    "Pas de session IA à reprendre pour cette réponse.",
                    "No AI session to resume for this answer."
                ))
                .size(11.5)
                .color(t.tertiary),
            );
        }
        ui.add_space(6.0);
        let Some(a) = self.ai.answers.get(pid) else {
            return false;
        };
        let composer_h = 122.0;
        egui::ScrollArea::vertical()
            .id_salt(("quick-thread", pid))
            .max_height((ui.available_height() - composer_h).max(80.0))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for (q, ans, by, n) in &a.earlier {
                    thread(ui, pid, (q, ans, by, *n), in_project, t);
                    ui.add_space(10.0);
                }
                let last = (a.question.as_str(), &a.answer, a.by.as_str(), a.steps);
                thread(ui, pid, last, in_project, t);
                // A reply being sent: its bubble shows at once, the answer follows.
                if let Some(q) = self.ai.asking(pid).filter(|q| *q != a.question) {
                    ui.add_space(10.0);
                    user_bubble(ui, q, t);
                }
                // The AI is working on it: a spinner and a line, until its answer comes.
                if busy {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(
                            RichText::new(crate::tr!("L'IA répond…", "The AI is answering…"))
                                .size(12.5)
                                .color(t.tertiary),
                        );
                    });
                }
            });
        ui.add_space(6.0);
        let hint = crate::tr!(
            "Répondre à l'IA… (Entrée pour envoyer)",
            "Reply to the AI… (Enter to send)"
        );
        // Opened by « Répondre dans le volet »: the cursor waits in the reply field.
        let focus = ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(thread_focus_key()))
            .unwrap_or(false);
        if let Some(text) = composer_focused(ui, &mut self.thread_draft, hint, !busy, focus) {
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Vec<ThreadReply>>(reply_key())
                    .push(ThreadReply {
                        project: pid.to_string(),
                        text,
                        plan: false,
                    })
            });
        }
        if !in_project {
            return true;
        }
        // The validated plan turned into proposed steps, ticked by the person before any is added.
        if ui
            .add_enabled_ui(!busy, |ui| {
                // Grey: « Valider le plan », next to it, is the framing's one blue action.
                super::projects::quiet_link(ui, crate::tr!("Proposer les tâches", "Propose the tasks"), t)
                    .on_hover_text(crate::tr!(
                        "L'IA propose les tâches du plan validé dans l'onglet Tâches ; vous cochez celles à ajouter.",
                        "The AI proposes the validated plan's tasks in the Tasks tab; you tick the ones to add."
                    ))
            })
            .inner
            .clicked()
        {
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Vec<ThreadReply>>(reply_key())
                    .push(ThreadReply {
                        project: pid.to_string(),
                        text: crate::sync::plan_steps_request(),
                        plan: false,
                    })
            });
        }
        // Once the questions are answered: the AI writes the plan into the project's notes.
        if ui
            .add_enabled_ui(!busy, |ui| {
                super::projects::action_link(ui, crate::tr!("Valider le plan", "Validate the plan"))
                    .on_hover_text(crate::tr!(
                        "L'IA écrit l'objectif, le périmètre et le hors périmètre dans les notes du projet.",
                        "The AI writes the goal, scope and out-of-scope into the project's notes."
                    ))
            })
            .inner
            .clicked()
        {
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Vec<ThreadReply>>(reply_key())
                    .push(ThreadReply {
                        project: pid.to_string(),
                        text: crate::sync::plan_request().to_string(),
                        plan: true,
                    })
            });
        }
        // The end of the framing: how much effort the project's sessions will put in.
        let mut saving = self.project_saving(pid);
        let before = saving;
        ui.horizontal(|ui| {
            ui.label(RichText::new(crate::tr!("Effort", "Effort")).size(12.5).color(t.secondary));
            egui::ComboBox::from_id_salt(("frame-saving", pid))
                .selected_text(RichText::new(saving.label()).size(12.5))
                .width(100.0)
                .show_ui(ui, |ui| {
                    for s in crate::model::Saving::ALL {
                        ui.selectable_value(&mut saving, s, s.label());
                    }
                })
                .response
                .on_hover_text(crate::tr!(
                    "Économe = modèle plus léger et peu de réflexion, Qualité = modèle plus haut et plus de réflexion. Gardé pour les prochaines sessions du projet (modifiable dans le lancement autonome).",
                    "Economical = lighter model and little thinking, Quality = higher model and more thinking. Kept for the project's next sessions (also editable in the project's launch settings)."
                ));
        });
        if saving != before {
            self.set_project_saving(pid, saving);
        }
        true
    }

    /// The panel's AI conversation: the project's conversation or, when asked, the AI's own
    /// sessions.
    fn ai_conversation(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        if self.panel_sessions.as_deref() == Some(pid) {
            if super::projects::quiet_link(ui, crate::tr!("‹ Conversation", "‹ Conversation"), t)
                .on_hover_text(crate::tr!(
                    "Revenir à la conversation du projet avec l'IA",
                    "Back to the project's conversation with the AI"
                ))
                .clicked()
            {
                self.panel_sessions = None;
                self.talks.sessions_of = None;
                ui.ctx().request_repaint();
                return;
            }
            ui.add_space(4.0);
            self.ai_sessions(ui, pid, pr, t);
            return;
        }
        self.other_conversations(ui, pid, pr, t);
        self.conversation_view(ui, pid, Some(pr), t);
    }

    /// Above the panel's conversation, the ways to the AI's own sessions and, for a project
    /// without code, to the panel's former conversation, when there are any.
    fn other_conversations(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        let live = self.agents.by_project.get(pid).map_or(0, |l| l.len());
        let former = !pr.is_code() && self.has_former_talk(pid);
        if live == 0 && !former {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if live > 0
                && super::projects::quiet_link(
                    ui,
                    &crate::trf!("Sessions de l'IA ({})", "The AI's sessions ({})", live),
                    t,
                )
                .on_hover_text(crate::tr!(
                    "Les sessions Claude Code ou Codex du dossier du projet, avec tout leur contexte ; vous leur écrivez par leur terminal.",
                    "The Claude Code or Codex sessions of the project's folder, with all their context; you write to them through their terminal."
                ))
                .clicked()
            {
                self.panel_sessions = Some(pid.to_string());
                self.talks.sessions_of = Some(pid.to_string());
                self.ai_session = None;
            }
            if former
                && super::projects::quiet_link(
                    ui,
                    crate::tr!("Conversation précédente du volet", "The panel's former conversation"),
                    t,
                )
                .on_hover_text(crate::tr!(
                    "La conversation que ce volet avait avant l'actuelle, gardée sur cet ordinateur.",
                    "The conversation this panel had before the current one, kept on this computer."
                ))
                .clicked()
            {
                self.panel_sessions = Some(pid.to_string());
                self.talks.sessions_of = None;
            }
        });
        ui.add_space(2.0);
    }

    /// The AI's own sessions in the project's folder (a project without code: the panel's
    /// former conversation, its sessions when asked).
    fn ai_sessions(
        &mut self,
        ui: &mut egui::Ui,
        pid: &str,
        pr: &crate::project::Project,
        t: &Tone,
    ) {
        let live: Vec<SessionInfo> = self.agents.by_project.get(pid).cloned().unwrap_or_default();
        // A project without code has its former conversation here, without a terminal.
        let talks = !pr.is_code();
        // A conversation carried on: its session shows up in the list within seconds.
        let pending = ui
            .ctx()
            .data(|d| d.get_temp::<ConversationRequest>(pending_key()))
            .filter(|r| r.project == pid);
        if let Some(r) = pending {
            let listed = live.iter().any(|s| s.id == r.resume.session);
            match waiting(listed, r.at, ui.input(|i| i.time)) {
                Waiting::Listed | Waiting::Expired => {
                    ui.ctx()
                        .data_mut(|d| d.remove::<ConversationRequest>(pending_key()));
                }
                Waiting::Wait => {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(
                            RichText::new(crate::tr!(
                                "La session de l'IA arrive…",
                                "The AI's session is on its way…"
                            ))
                            .size(12.5)
                            .color(t.tertiary),
                        );
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    return;
                }
                Waiting::GiveUp => {
                    // Not found in the project's sessions: carried on in a terminal.
                    ui.ctx()
                        .data_mut(|d| d.remove::<ConversationRequest>(pending_key()));
                    self.ai_session = None;
                    super::term_ui::request(
                        ui.ctx(),
                        &r.title,
                        &r.resume.cwd,
                        Some(r.resume.cmd.clone()),
                    );
                }
            }
        }
        if talks && (self.talks.sessions_of.as_deref() != Some(pid) || live.is_empty()) {
            self.project_talk(ui, pid, t);
            return;
        }
        if live.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Aucune session Claude Code ou Codex pour l'instant.",
                            "No Claude Code or Codex session yet."
                        ))
                        .font(semibold(13.5))
                        .color(t.secondary),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Lancez-en une depuis la carte « Sessions IA » du dossier de ce projet.",
                            "Start one from this project's « AI sessions » card."
                        ))
                        .size(12.5)
                        .color(t.tertiary),
                    )
                    .wrap(),
                );
            });
            return;
        }
        // Which session: the chosen one if still there, else the most recent.
        let sel = self
            .ai_session
            .clone()
            .filter(|id| live.iter().any(|s| &s.id == id))
            .unwrap_or_else(|| live[0].id.clone());
        let s = live
            .iter()
            .find(|s| s.id == sel)
            .unwrap_or(&live[0])
            .clone();
        ui.label(
            RichText::new(crate::trf!(
                "Session {} reprenable",
                "Resumable {} session",
                s.tool.label()
            ))
            .font(semibold(13.5))
            .color(t.text),
        )
        .on_hover_text(crate::tr!(
            "La session de l'IA dans le dossier du projet, avec tout son contexte. Ce que vous écrivez ici part dans son terminal, qui s'ouvre au besoin.",
            "The AI's session in the project's folder, with all its context. What you write here goes to its terminal, opened if needed."
        ));
        ui.add(
            egui::Label::new(
                RichText::new(crate::richtext::one_line(&s.display_title(), 60))
                    .size(11.5)
                    .color(t.tertiary),
            )
            .truncate(),
        );
        ui.add_space(4.0);
        // The conversation, re-read only when the file grew.
        let len = std::fs::metadata(&s.path).map(|m| m.len()).unwrap_or(0);
        let key = s.path.display().to_string();
        let turns: Arc<Vec<Turn>> = match self.transcripts.get(&key) {
            Some((l, t)) if *l == len => t.clone(),
            _ => {
                let tr = Arc::new(crate::sessions::transcript(s.tool, &s.path, 3 << 20, 80));
                self.transcripts.insert(key, (len, tr.clone()));
                tr
            }
        };
        let composer_h = 152.0;
        egui::ScrollArea::vertical()
            .id_salt(("ai", &s.id))
            .max_height((ui.available_height() - composer_h).max(80.0))
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for turn in turns.iter() {
                    match turn.who {
                        Who::User => {
                            user_bubble(ui, &turn.text, t);
                        }
                        Who::Agent => {
                            ui.horizontal_top(|ui| {
                                ui.label(
                                    RichText::new("●")
                                        .size(10.0)
                                        .color(super::style::CORAL),
                                );
                                let w = ui.available_width();
                                ui.vertical(|ui| {
                                    ui.set_max_width(w);
                                    super::rich::markdown(ui, &turn.text, 13.5, t);
                                });
                            });
                        }
                        Who::Tool => {
                            let mut job = egui::text::LayoutJob::single_section(
                                format!("  ↳ {}", turn.text),
                                egui::TextFormat::simple(FontId::monospace(11.5), t.tertiary),
                            );
                            job.wrap =
                                egui::text::TextWrapping::truncate_at_width(ui.available_width());
                            super::projects::cut_label(ui, job);
                        }
                    }
                    ui.add_space(6.0);
                }
                if s.is_live(crate::model::now_ms()) {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(
                            RichText::new(crate::tr!("l'IA travaille…", "the AI is working…"))
                                .size(12.5)
                                .color(t.tertiary),
                        );
                    });
                }
            });
        ui.add_space(6.0);
        // Writing to the AI goes through its terminal (opened here if needed).
        // An id unfit for a shell command opens a plain terminal in the folder instead.
        let resume = s.resume_args();
        let term = if s.has_safe_id() {
            self.terms
                .iter()
                .position(|x| x.cmd.as_deref().is_some_and(|c| c.contains(&s.id)))
        } else {
            None
        };
        let hint = if term.is_some() {
            crate::tr!(
                "Écrire à l'IA… (Entrée pour envoyer dans son terminal)",
                "Write to the AI… (Enter to send it to its terminal)"
            )
        } else {
            crate::tr!(
                "Écrire à l'IA… (la session s'ouvrira dans le terminal)",
                "Write to the AI… (the session will open in the terminal)"
            )
        };
        if let Some(text) = composer(ui, &mut self.ai_draft, hint, true) {
            match term {
                Some(i) => {
                    let term = &mut self.terms[i];
                    term.paste(&text);
                    term.write(b"\r");
                }
                None => {
                    let title = format!(
                        "{} · {}",
                        s.tool.label(),
                        crate::richtext::one_line(&s.display_title(), 24)
                    );
                    super::term_ui::request_with_input(
                        ui.ctx(),
                        &title,
                        &s.cwd,
                        resume.clone(),
                        Some(text),
                    );
                }
            }
            self.term_open = true;
        }
        ui.horizontal(|ui| {
            if ui
                .small_button(crate::tr!(
                    "Ouvrir dans le terminal",
                    "Open in the terminal"
                ))
                .clicked()
            {
                match term {
                    Some(i) => {
                        self.term_active = i;
                        self.term_open = true;
                        self.term_focus = true;
                    }
                    None => {
                        let title = format!(
                            "{} · {}",
                            s.tool.label(),
                            crate::richtext::one_line(&s.display_title(), 24)
                        );
                        super::term_ui::request(ui.ctx(), &title, &s.cwd, resume);
                    }
                }
            }
            let _ = pr;
            ui.label(
                RichText::new(crate::trf!(
                    "{} message{p}",
                    "{} message{p}",
                    s.user_messages + s.agent_messages,
                    p = crate::i18n::plural((s.user_messages + s.agent_messages) as usize)
                ))
                .size(11.5)
                .color(t.tertiary),
            );
        });
        let _ = BLUE;
    }
}

#[cfg(test)]
mod tests {
    use super::{CONVERSATION_WAIT_S as W, ChatMsg, Waiting, panel_head, waiting};
    use crate::project::ProjectMember;
    use egui_kittest::kittest::Queryable;

    /// One title, the name of what is shown: the other view is neither named nor one click away.
    #[test]
    fn the_panel_names_only_what_it_shows() {
        let names = [
            crate::tr!("Discussion du projet", "Project discussion"),
            crate::tr!("Conversation IA", "AI conversation"),
        ];
        for tab in [0u8, 1] {
            let t = super::tone(false);
            let mut fonts = false;
            let mut h = egui_kittest::Harness::builder()
                .with_size([280.0, 60.0])
                .build_ui_state(
                    move |ui, closed: &mut bool| {
                        if !fonts {
                            fonts = true;
                            super::setup_fonts(ui.ctx());
                            return;
                        }
                        *closed |= panel_head(ui, tab, &t);
                    },
                    false,
                );
            h.run();
            let shown = tab as usize;
            assert!(h.query_by_label(names[1 - shown]).is_none());
            h.get_by_label(names[shown]).click();
            h.run();
            assert!(!*h.state());
        }
    }

    #[test]
    fn a_message_follows_its_member_and_falls_back_on_its_name() {
        let msg = |author_id: &str, author: &str| ChatMsg {
            id: "m".into(),
            project: "p".into(),
            author: author.into(),
            author_id: author_id.into(),
            text: "salut".into(),
            at: 1,
        };
        let members = [ProjectMember {
            id: "k1".into(),
            name: "Ana Martin".into(),
            role: Default::default(),
            ai: String::new(),
        }];
        // The member's current name, whatever the message was signed with.
        assert_eq!(msg("k1", "ana").author_name(&members), "Ana Martin");
        // Written before ids, or by someone gone: the name written then.
        assert_eq!(msg("", "ana").author_name(&members), "ana");
        assert_eq!(msg("k2", "Bob").author_name(&members), "Bob");
        // Mine by id even after a rename; a namesake with another id isn't me.
        assert!(msg("k1", "ana").is_by("k1", "Ana"));
        assert!(!msg("k2", "Ana").is_by("k1", "Ana"));
        assert!(msg("", "Ana").is_by("k1", "Ana"));
        assert!(msg("k1", "Ana").is_by("", "Ana"));
        assert!(msg("k1", "ana").same_author(&msg("k1", "Ana")));
        assert!(!msg("k1", "Ana").same_author(&msg("k2", "Ana")));
        assert!(!msg("k1", "Ana").same_author(&msg("", "Ana")));
        assert!(msg("", "Ana").same_author(&msg("", "Ana")));
        assert!(!msg("", "Ana").same_author(&msg("", "Bob")));
        // A message kept before ids still reads, and writes nothing new.
        let old = r#"{"id":"m","project":"p","author":"Ana","text":"salut","at":1}"#;
        let read: ChatMsg = serde_json::from_str(old).unwrap();
        assert_eq!(read, msg("", "Ana"));
        assert!(!serde_json::to_string(&read).unwrap().contains("author_id"));
    }

    #[test]
    fn a_carried_on_conversation_waits_for_its_session_then_falls_back() {
        assert_eq!(waiting(true, 0.0, 1.0), Waiting::Listed);
        assert_eq!(waiting(true, 0.0, 999.0), Waiting::Listed);
        assert_eq!(waiting(false, 10.0, 11.0), Waiting::Wait);
        assert_eq!(waiting(false, 10.0, 10.0 + W + 1.0), Waiting::GiveUp);
        assert_eq!(waiting(false, 10.0, 10.0 + W + 60.0), Waiting::Expired);
    }
}
