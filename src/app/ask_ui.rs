//! « Demander à l'IA » (`View::Ask`): on the left « Nouvelle question » and the conversations
//! of every project, with what each one gave; in the middle the conversation opened, its field
//! at the bottom; at the top a filter by project. In a narrow window, the list and the
//! conversation take turns.
//!
//! The conversations are those of the projects' panel (`chat_history`, on this computer only):
//! what is asked here goes on there, and the other way round. Answers are waited for in
//! `ai_tick`, whatever the screen shown. A project's AI answers one question at a time.
//!
//! The dashboard has the field of the new question too (`card`): the same text, pictures and
//! project, whichever of the two screens they were given on.

use super::ai_fill::{AiReq, Asking, request};
use super::chat_history::{Chats, SavedChat, SavedExchange};
use super::icons::Icon;
use super::parts::kit;
use super::parts::kit::menu::{self, Item};
use super::projects::task_pictures;
use super::style::{palette, typo};
use super::*;
use crate::sync::QUESTION_MAX;

/// The list's width, and the conversation's widest.
const LIST_W: f32 = 280.0;
const MAX_W: f32 = 900.0;
/// Under this width, the list and the conversation take turns.
const BESIDE_FROM: f32 = 760.0;
/// A conversation in the list: its first question, its project and date, what it gave.
const ROW_H: f32 = 70.0;
/// The field grows with its text up to this height.
const FIELD_MAX_H: f32 = 180.0;

/// What the middle of the screen shows.
#[derive(Clone, Debug, Default, PartialEq)]
enum Open {
    /// The field of a new question.
    #[default]
    New,
    /// A first question on its way, asked about this project: no conversation holds it yet.
    Asking(String),
    /// A kept conversation, by its id.
    Chat(String),
}

/// The screen's state.
#[derive(Default)]
pub struct AskUi {
    open: Open,
    /// Only this project's conversations.
    filter: Option<String>,
    /// The project chosen by hand for the new question.
    project: Option<String>,
    /// What is typed and not sent, by conversation (« » for the new question).
    drafts: HashMap<String, String>,
    /// In a narrow window: the list, in place of the conversation.
    list: bool,
    /// Put the cursor in the field at the next frame.
    focus: bool,
}

/// What the screen shows besides its own state.
struct Data<'a> {
    ws: &'a Workspace,
    chats: &'a Chats,
    /// The questions the AIs are answering.
    asking: Vec<Asking>,
    /// No AI of this computer can answer.
    no_ai: bool,
}

/// What a click asks, done once the screen is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    /// A first question about a project; `opinion`: the AI's opinion before any step;
    /// `pictures`: those joined to it, by their names (`task_images`).
    Ask {
        project: String,
        text: String,
        opinion: bool,
        pictures: Vec<String>,
    },
    /// « Mes questions », from the dashboard: this screen, on its list.
    Questions,
    /// A reply in a conversation.
    Reply {
        chat: String,
        text: String,
    },
    OpenProject(String),
    /// The « Liste détaillée » of the project's tasks, where the steps proposed wait.
    Tasks(String),
    Terminal(String),
    Forget(String),
    PlugAi,
    Projects,
}

/// A conversation of the list.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    open: Open,
    title: String,
    /// « Orchestra · il y a 2 h ».
    under: String,
    /// What it gave, else how many exchanges it has.
    foot: String,
    gave: bool,
    busy: bool,
}

impl Data<'_> {
    /// The page a conversation is about, unless it is gone or in the trash.
    fn page(&self, id: &str) -> Option<&Page> {
        self.ws.page(id).filter(|p| !p.trashed)
    }

    /// The question project `pid`'s AI is answering.
    fn asked(&self, pid: &str) -> Option<&Asking> {
        self.asking.iter().find(|a| a.project == pid)
    }

    /// The projects a question can be about: (id, name).
    fn projects(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .ws
            .projects()
            .iter()
            .filter(|p| !p.trashed)
            .map(|p| (p.id.clone(), p.display_title()))
            .collect();
        out.sort_by_key(|(_, name)| name.to_lowercase());
        out
    }

    /// The conversations to list, the latest first: those of project `filter`, else all. One
    /// whose page is gone stays in the file, out of the list.
    fn rows(&self, filter: Option<&str>) -> Vec<Row> {
        let mut names: HashMap<&str, Option<String>> = HashMap::new();
        let mut out = vec![];
        let first = self.asking.iter().filter(|a| a.chat.is_empty());
        for a in first.filter(|a| filter.is_none_or(|f| f == a.project)) {
            if let Some(p) = self.page(&a.project) {
                out.push(Row {
                    open: Open::Asking(a.project.clone()),
                    title: crate::richtext::one_line(&a.question, 120),
                    under: p.display_title(),
                    foot: answering().into(),
                    gave: false,
                    busy: true,
                });
            }
        }
        for c in self.chats.all() {
            if filter.is_some_and(|f| f != c.project) {
                continue;
            }
            let name = names
                .entry(&c.project)
                .or_insert_with(|| self.page(&c.project).map(|p| p.display_title()));
            let Some(name) = name else { continue };
            let busy = self.asked(&c.project).is_some_and(|a| a.chat == c.id);
            let gave = c.gave();
            let foot = match c.exchanges.len() {
                _ if busy => answering().to_string(),
                _ if !gave.is_empty() => gave.clone(),
                1 => crate::tr!("1 échange", "1 exchange").to_string(),
                n => crate::trf!("{n} échanges", "{n} exchanges"),
            };
            out.push(Row {
                open: Open::Chat(c.id.clone()),
                title: crate::richtext::one_line(c.title(), 120),
                under: format!("{name} · {}", chrome::relative_time(c.at)),
                foot,
                gave: !gave.is_empty(),
                busy,
            });
        }
        out
    }

    /// The project a new question is about: the one chosen by hand, else the filter's, else
    /// the last one asked about, else the first one.
    fn target(&self, state: &AskUi) -> Option<String> {
        let there = |id: &String| self.page(id).is_some_and(|p| p.project.is_some());
        state
            .project
            .clone()
            .filter(there)
            .or_else(|| state.filter.clone().filter(there))
            .or_else(|| {
                let last = self.chats.all().into_iter().map(|c| c.project.clone());
                last.into_iter().find(|id| there(id))
            })
            .or_else(|| self.ws.projects().iter().map(|p| p.id.clone()).find(there))
    }
}

impl AskUi {
    /// Shows `open`, the cursor in its field.
    fn show(&mut self, open: Open) {
        if open == Open::New {
            self.project = None;
        }
        self.open = open;
        self.list = false;
        self.focus = true;
    }

    /// Follows what happened since the last frame: the conversation or the project it was on
    /// may be gone.
    fn settle(&mut self, data: &Data) {
        if let Open::Chat(id) = &self.open
            && !data
                .chats
                .get(id)
                .is_some_and(|c| data.page(&c.project).is_some())
        {
            self.open = Open::New;
        }
        if let Some(f) = &self.filter
            && data.page(f).is_none()
        {
            self.filter = None;
        }
    }
}

fn answering() -> &'static str {
    crate::tr!("L'IA répond…", "The AI is answering…")
}

fn name() -> &'static str {
    crate::tr!("Demander à l'IA", "Ask the AI")
}

fn invite() -> &'static str {
    crate::tr!(
        "Une idée, une question, un problème ?",
        "An idea, a question, a problem?"
    )
}

fn my_questions() -> &'static str {
    crate::tr!("Mes questions", "My questions")
}

/// The name the pictures of the new question are kept under until it is sent, one per space:
/// their files are in the space's folder.
fn pictures_key() -> String {
    format!("question-{}", crate::store::space_id())
}

/// Words on as many lines as needed.
fn words(ui: &mut egui::Ui, text: &str, font: FontId, ink: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(ink)).wrap());
}

/// The room on each side of what is `avail` wide.
fn margin(avail: f32) -> f32 {
    if avail < 500.0 { 14.0 } else { 24.0 }
}

/// `add` drawn in the conversation's column, centred.
fn column<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let avail = ui.available_width();
    let w = (avail - 2.0 * margin(avail)).clamp(160.0, MAX_W);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(((avail - w) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            ui.set_width(w);
            add(ui)
        })
        .inner
    })
    .inner
}

/// The screen's name and the filter by project.
fn head(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) {
    ui.horizontal(|ui| {
        let small = ui.available_width() < 520.0;
        let size = if small { 22.0 } else { typo::SCREEN_TITLE };
        ui.label(
            RichText::new(name())
                .font(typo::title(size))
                .color(palette::TEXT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let projects = data.projects();
            let all = crate::tr!("Tous les projets", "All projects");
            let shown = state
                .filter
                .as_ref()
                .and_then(|f| projects.iter().find(|(id, _)| id == f))
                .map_or(all, |(_, name)| name);
            let shown = crate::richtext::one_line(shown, if small { 14 } else { 30 });
            let button = kit::button(ui, &format!("{shown} ▾"), false).on_hover_text(crate::tr!(
                "Les conversations de quel projet",
                "Which project's conversations"
            ));
            menu::show(&button, |m| {
                if m.choice(Item::new(all), state.filter.is_none()) {
                    state.filter = None;
                }
                m.separator();
                for (id, name) in &projects {
                    if m.choice(Item::new(name), state.filter.as_ref() == Some(id)) {
                        state.filter = Some(id.clone());
                    }
                }
            });
        });
    });
}

/// A row of the list. True when clicked.
fn row(ui: &mut egui::Ui, r: &Row, on: bool) -> bool {
    let size = egui::vec2(ui.available_width(), ROW_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if on {
        p.rect_filled(rect, 10.0, palette::AI_ROW);
    } else if resp.hovered() {
        p.rect_filled(rect, 10.0, palette::CARD_HOVER);
    }
    if resp.has_focus() {
        let ring = egui::Stroke::new(1.5, palette::ACCENT);
        p.rect_stroke(rect, 10.0, ring, egui::StrokeKind::Inside);
    }
    let foot = if r.busy {
        palette::ACCENT_LIGHT
    } else if r.gave {
        palette::DONE
    } else {
        palette::TEXT_FAINT
    };
    let lines = [
        (&r.title, typo::medium(13.5), palette::TEXT, 10.0),
        (&r.under, typo::text(12.0), palette::TEXT_SECOND, 30.0),
        (&r.foot, typo::text(12.0), foot, 48.0),
    ];
    for (text, font, ink, y) in lines {
        let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 24.0).max(1.0));
        p.galley(rect.min + egui::vec2(12.0, y), p.layout_job(job), ink);
    }
    let said = format!("{}, {}, {}", r.title, r.under, r.foot);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &said));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// « Nouvelle question », then the conversations.
fn list(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) {
    ui.horizontal(|ui| {
        // Aligned on the rows' words.
        ui.add_space(12.0);
        if kit::accent_button(ui, crate::tr!("+ Nouvelle question", "+ New question")).clicked() {
            state.show(Open::New);
        }
    });
    ui.add_space(8.0);
    let rows = data.rows(state.filter.as_deref());
    if rows.is_empty() {
        let none = crate::tr!(
            "Tes questions et leurs réponses resteront ici.",
            "Your questions and their answers will stay here."
        );
        words(ui, none, typo::text(13.0), palette::TEXT_FAINT);
        return;
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    egui::ScrollArea::vertical()
        .id_salt("ask-list")
        .auto_shrink([false, false])
        .show_rows(ui, ROW_H, rows.len(), |ui, seen| {
            for r in &rows[seen] {
                if row(ui, r, state.open == r.open) {
                    state.show(r.open.clone());
                }
            }
        });
}

/// What the person asked, in a bubble on the right.
fn question(ui: &mut egui::Ui, text: &str) {
    let pad = egui::vec2(14.0, 10.0);
    let w = ui.available_width();
    let most = (w * 0.82 - 2.0 * pad.x).max(60.0);
    let (font, ink) = (typo::text(typo::TEXT), palette::TEXT);
    let words = ui
        .painter()
        .layout(text.trim().to_string(), font, ink, most);
    let size = words.size() + 2.0 * pad;
    let (line, _) = ui.allocate_exact_size(egui::vec2(w, size.y), egui::Sense::hover());
    let rect = egui::Rect::from_min_size(egui::pos2(line.right() - size.x, line.top()), size);
    ui.painter().rect_filled(rect, 14.0, palette::QUESTION);
    ui.put(rect.shrink2(pad), egui::Label::new(words));
}

/// An answer, without a frame: its text, the steps it proposed, what can be made of it.
fn answer(ui: &mut egui::Ui, c: &SavedChat, e: &SavedExchange, in_project: bool) -> Option<Act> {
    let mut act = None;
    if e.failed {
        let why = if e.answer == crate::sync::AUTH_ERROR {
            crate::sync::auth_error_text().to_string()
        } else {
            crate::trf!("Pas de réponse : {}", "No answer: {}", e.answer)
        };
        words(ui, &why, typo::text(13.0), palette::BLOCKED);
        return None;
    }
    let t = tone(true);
    ui.scope(|ui| super::rich::markdown(ui, &e.answer, typo::TEXT, &t));
    if e.steps > 0 && in_project {
        ui.horizontal_wrapped(|ui| {
            let s = crate::i18n::plural(e.steps);
            let said = crate::trf!(
                "{} tâche{s} proposée{s} : coche celles à garder dans la liste détaillée du projet.",
                "{} task{s} proposed: tick the ones to keep in the project's detailed list.",
                e.steps
            );
            words(ui, &said, typo::text(13.0), palette::DONE);
            if super::team_talk::small_button(ui, crate::tr!("Voir les tâches", "See the tasks")) {
                act = Some(Act::Tasks(c.project.clone()));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if !e.by.is_empty() {
            ui.label(
                RichText::new(crate::trf!("réponse de {}", "answer by {}", e.by))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
        }
        if in_project {
            super::side::message_actions(ui, &c.project, &c.id, &e.answer, &e.by, &t);
        }
    });
    act
}

/// The AI is at work.
fn wait(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0).color(palette::ACCENT_LIGHT));
        words(
            ui,
            crate::tr!(
                "L'IA répond… Tu peux quitter cet écran, sa réponse t'attendra ici.",
                "The AI is answering… You can leave this screen, its answer will wait here."
            ),
            typo::text(13.0),
            palette::TEXT_SECOND,
        );
    });
    ui.ctx().request_repaint_after(Duration::from_millis(500));
}

/// Over a conversation: its first question, its project, and « … ».
fn chat_head(ui: &mut egui::Ui, c: &SavedChat, data: &Data, busy: bool) -> Option<Act> {
    let mut act = None;
    let page = data.page(&c.project)?;
    let project = page.project.as_ref();
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 40.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let more = icons::button(
                ui,
                Icon::More,
                28.0,
                palette::TEXT_SECOND,
                palette::RAISED,
                crate::tr!("Autres actions", "More actions"),
            );
            menu::show(&more, |m| {
                let open = match project {
                    Some(_) => crate::tr!("Ouvrir le projet", "Open the project"),
                    None => crate::tr!("Ouvrir la page", "Open the page"),
                };
                if m.item(Item::new(open).icon(Icon::Page)) {
                    act = Some(Act::OpenProject(c.project.clone()));
                }
                // Not outside a project: in a terminal, the AI would lose its limits.
                let terminal =
                    project.is_some_and(|p| p.has_module(crate::project::Module::Terminal));
                if terminal && c.resume.is_some() {
                    let label = crate::tr!("Continuer dans un terminal", "Go on in a terminal");
                    if m.item(Item::new(label).icon(Icon::Code)) {
                        act = Some(Act::Terminal(c.id.clone()));
                    }
                }
                m.separator();
                let forget = crate::tr!("Supprimer la conversation", "Delete the conversation");
                let item = Item::new(forget).icon(Icon::Trash).danger().enabled(!busy);
                if m.confirm(
                    item,
                    crate::tr!(
                        "Cette conversation sera effacée de cet ordinateur. Les tâches ajoutées restent.",
                        "This conversation will be erased from this computer. The tasks added stay."
                    ),
                    crate::tr!("Supprimer", "Delete"),
                ) {
                    act = Some(Act::Forget(c.id.clone()));
                }
            });
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = crate::richtext::one_line(c.title(), 200);
                for (text, font, ink) in [
                    (title, typo::semibold(15.0), palette::TEXT),
                    (page.display_title(), typo::text(12.0), palette::TEXT_FAINT),
                ] {
                    ui.add(egui::Label::new(RichText::new(text).font(font).color(ink)).truncate());
                }
            });
        },
    );
    act
}

/// Before any question: what this screen is for.
fn welcome(ui: &mut egui::Ui) {
    ui.add_space((ui.available_height() * 0.22).clamp(8.0, 180.0));
    words(ui, invite(), typo::title(22.0), palette::TEXT);
    words(
        ui,
        crate::tr!(
            "L'IA lit le projet choisi et donne son avis. Elle ne modifie rien : tu décides de la suite.",
            "The AI reads the project chosen and gives its opinion. It changes nothing: you decide what comes next."
        ),
        typo::text(typo::TEXT),
        palette::TEXT_SECOND,
    );
}

/// What a field sends to.
enum To<'a> {
    New(Option<String>),
    /// The same new question, from the dashboard.
    Board(Option<String>),
    Chat(&'a SavedChat),
}

/// The dashboard's card: the field of the new question, under what it is for.
fn card(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            let font = typo::semibold(typo::CARD_TITLE);
            words(ui, invite(), font, palette::TEXT);
            let to = To::Board(data.target(state));
            field(ui, state, data, to)
        })
        .inner
}

/// The field, and why it can't send for now, if so.
fn field(ui: &mut egui::Ui, state: &mut AskUi, data: &Data, to: To) -> Option<Act> {
    let mut act = None;
    let board = matches!(to, To::Board(_));
    let (key, project) = match &to {
        To::New(p) | To::Board(p) => (String::new(), p.clone()),
        To::Chat(c) => (c.id.clone(), Some(c.project.clone())),
    };
    let first = key.is_empty();
    // The dashboard leads to the conversations kept, whether a question can be sent or not.
    let kept = |ui: &mut egui::Ui| {
        (board && kit::button(ui, my_questions(), false).clicked()).then_some(Act::Questions)
    };
    let Some(project) = project else {
        words(
            ui,
            crate::tr!(
                "Une question porte sur un projet : ajoutes-en un pour commencer.",
                "A question is about a project: add one to begin."
            ),
            typo::text(13.0),
            palette::TEXT_SECOND,
        );
        ui.horizontal_wrapped(|ui| {
            if kit::button(ui, crate::tr!("Voir les projets", "See the projects"), true).clicked() {
                act = Some(Act::Projects);
            }
            act = act.take().or(kept(ui));
        });
        return act;
    };
    if data.no_ai {
        words(
            ui,
            crate::tr!(
                "Aucune IA n'est branchée sur cet ordinateur. Dans Réglages › IA et comptes, installe par exemple Claude Code ou Codex et connecte ton compte : tu pourras ensuite poser ta question ici.",
                "No AI is plugged in on this computer. In Settings › AI and accounts, install Claude Code or Codex for example and sign in: you can then ask your question here."
            ),
            typo::text(13.0),
            palette::TEXT_SECOND,
        );
        ui.horizontal_wrapped(|ui| {
            if kit::button(ui, crate::tr!("Brancher une IA", "Plug in an AI"), true).clicked() {
                act = Some(Act::PlugAi);
            }
            act = act.take().or(kept(ui));
        });
        return act;
    }
    let asked = data.asked(&project);
    // Busy with this very conversation, its own wait says it.
    if asked.is_some_and(|a| a.chat != key || first) {
        words(
            ui,
            crate::tr!(
                "L'IA répond à une autre question sur ce projet : tu pourras envoyer celle-ci juste après.",
                "The AI is answering another question about this project: you can send this one right after."
            ),
            typo::text(12.5),
            palette::BLOCKED,
        );
    }
    let mut draft = state.drafts.remove(&key).unwrap_or_default();
    let mut send = None;
    egui::Frame::new()
        .fill(palette::CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER))
        .corner_radius(kit::CARD_ROUND)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let hint = match to {
                To::New(_) | To::Board(_) => crate::tr!(
                    "Écris ta question… (Entrée pour envoyer)",
                    "Write your question… (Enter to send)"
                ),
                To::Chat(_) => crate::tr!(
                    "Réponds à l'IA… (Entrée pour envoyer)",
                    "Reply to the AI… (Enter to send)"
                ),
            };
            let newline = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter);
            let edit = egui::ScrollArea::vertical()
                .id_salt(("ask-field", &key))
                .max_height(FIELD_MAX_H)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut draft)
                            .id_salt(("ask-draft", &key))
                            .hint_text(faces::hint(ui, hint))
                            .font(typo::text(typo::TEXT))
                            .text_color(palette::TEXT)
                            .frame(egui::Frame::NONE)
                            .char_limit(QUESTION_MAX)
                            .return_key(newline)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner;
            // The dashboard never takes the cursor by itself.
            if !board && std::mem::take(&mut state.focus) {
                edit.request_focus();
            }
            let enter = edit.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
            // Pictures go with the first question only.
            let pictures_key = pictures_key();
            let (mut pictures, coming) = if first {
                task_pictures::joined(ui, &pictures_key, edit.id)
            } else {
                Default::default()
            };
            if first {
                task_pictures::strip(ui, &pictures_key, &mut pictures, coming);
            }
            let ready = asked.is_none() && !coming && !draft.trim().is_empty();
            if draft.chars().count() >= QUESTION_MAX {
                words(
                    ui,
                    &crate::trf!(
                        "{QUESTION_MAX} caractères au plus : la suite n'est pas gardée.",
                        "{QUESTION_MAX} characters at most: the rest isn't kept."
                    ),
                    typo::text(typo::CAPTION),
                    palette::BLOCKED,
                );
            }
            ui.horizontal_wrapped(|ui| {
                // Short of room, a button goes to the next line rather than cut its words.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if first {
                    let projects = data.projects();
                    let name = projects.iter().find(|(id, _)| *id == project);
                    let name = name.map_or("", |(_, name)| name);
                    let shown = crate::richtext::one_line(name, 26);
                    let button = kit::accent_button(ui, &format!("{shown} ▾")).on_hover_text(
                        crate::tr!("Le projet dont parle ta question", "The project it is about"),
                    );
                    menu::show(&button, |m| {
                        for (id, name) in &projects {
                            if m.choice(Item::new(name), *id == project) {
                                state.project = Some(id.clone());
                            }
                        }
                    });
                    let image = kit::button(ui, crate::tr!("Image", "Picture"), false);
                    task_pictures::choices(image, &pictures_key);
                }
                act = act.take().or(kept(ui));
                // The rest of the row, at once: in a `Ui` of its own, a button wouldn't go to
                // the next line.
                if !ready {
                    ui.disable();
                }
                let ask = kit::button(ui, crate::tr!("Demander", "Ask"), true);
                let mut opinion = false;
                if let To::New(_) = to {
                    let label = crate::tr!("Avis d'abord", "Opinion first");
                    opinion = kit::button(ui, label, false)
                        .on_hover_text(crate::tr!(
                            "L'IA donne son avis sur l'idée et pose ses questions avant toute étape.",
                            "The AI gives its opinion on the idea and asks its questions before any step."
                        ))
                        .clicked();
                }
                if ready && (enter || ask.clicked() || opinion) {
                    let text = std::mem::take(&mut draft).trim().to_string();
                    send = Some((text, opinion, std::mem::take(&mut pictures)));
                }
            });
            if first {
                task_pictures::keep(ui, &pictures_key, pictures);
            }
        });
    if !draft.is_empty() {
        state.drafts.insert(key.clone(), draft);
    }
    if let Some((text, opinion, pictures)) = send {
        state.focus = true;
        act = Some(match to {
            To::New(_) | To::Board(_) => Act::Ask {
                project,
                text,
                opinion,
                pictures,
            },
            To::Chat(_) => Act::Reply { chat: key, text },
        });
    }
    act
}

/// The conversation opened (or the new question), and the field under it.
fn conversation(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let open = state.open.clone();
    let chat = match &open {
        Open::Chat(id) => data.chats.get(id),
        _ => None,
    };
    let mut act = None;
    // The field first: what is over it leaves it its room, whatever its height.
    let foot = egui::Panel::bottom("ask-field")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 14)))
        .show(ui, |ui| {
            let to = match (&open, chat) {
                // Nothing to add until the first answer is there.
                (Open::Asking(_), _) => return None,
                (_, Some(c)) => To::Chat(c),
                _ => To::New(data.target(state)),
            };
            column(ui, |ui| field(ui, state, data, to))
        });
    act = act.or(foot.inner);
    if let Some(c) = chat {
        let busy = data.asked(&c.project).is_some_and(|a| a.chat == c.id);
        act = act.or(column(ui, |ui| chat_head(ui, c, data, busy)));
    }
    let salt = match &open {
        Open::New => "",
        Open::Asking(id) | Open::Chat(id) => id,
    };
    let seen = egui::ScrollArea::vertical()
        .id_salt(("ask-thread", salt))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            column(ui, |ui| match (&open, chat) {
                (_, Some(c)) => thread(ui, c, data),
                (Open::Asking(pid), _) => {
                    if let Some(a) = data.asked(pid) {
                        question(ui, &a.question);
                        ui.add_space(6.0);
                        wait(ui);
                    }
                    None
                }
                _ => {
                    welcome(ui);
                    None
                }
            })
        });
    act.or(seen.inner)
}

/// Every exchange of a conversation, and the reply on its way.
fn thread(ui: &mut egui::Ui, c: &SavedChat, data: &Data) -> Option<Act> {
    let mut act = None;
    let in_project = data
        .page(&c.project)
        .is_some_and(|p| data.ws.project_of(&p.id).is_some());
    for (i, e) in c.exchanges.iter().enumerate() {
        ui.push_id(i, |ui| {
            if !e.question.is_empty() {
                question(ui, &e.question);
                ui.add_space(10.0);
            }
            act = act.take().or(answer(ui, c, e, in_project));
            ui.add_space(14.0);
        });
    }
    let asked = data.asked(&c.project);
    if let Some(a) = asked.filter(|a| a.chat == c.id) {
        question(ui, &a.question);
        ui.add_space(6.0);
        wait(ui);
    } else if let Some(e) = c.exchanges.last().filter(|e| e.failed && asked.is_none())
        && !data.no_ai
        && super::team_talk::small_button(ui, crate::tr!("Réessayer", "Try again"))
    {
        act = Some(Act::Reply {
            chat: c.id.clone(),
            text: e.question.clone(),
        });
    }
    act
}

/// The whole screen.
fn screen(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    state.settle(data);
    let beside = ui.available_width() >= BESIDE_FROM;
    let side = margin(ui.available_width()) as i8;
    egui::Panel::top("ask-head")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(side, 14)))
        .show(ui, |ui| {
            head(ui, state, data);
            if !beside {
                ui.add_space(4.0);
                let label = if state.list {
                    crate::tr!("‹ Retour à la conversation", "‹ Back to the conversation")
                } else {
                    my_questions()
                };
                if super::team_talk::small_button(ui, label) {
                    state.list = !state.list;
                }
            }
        });
    if beside {
        egui::Panel::left("ask-list")
            .exact_size(LIST_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 12,
                right: 8,
                top: 0,
                bottom: 14,
            }))
            .show(ui, |ui| list(ui, state, data));
    } else if state.list {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(14, 0))
            .show(ui, |ui| list(ui, state, data));
        return None;
    }
    conversation(ui, state, data)
}

impl NotesApp {
    pub(super) fn ask_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        super::style::skin(ui);
        let mut state = std::mem::take(&mut self.ask);
        // The first answer is there: the question has its conversation now.
        if let Open::Asking(pid) = &state.open
            && self.ai.asking(pid).is_none()
        {
            state.open = match self.ai.answers.get(pid) {
                Some(a) if !a.chat.is_empty() => Open::Chat(a.chat.clone()),
                _ => Open::New,
            };
        }
        self.chats();
        let act = self.with_ask_data(|data| screen(ui, &mut state, data));
        self.ask = state;
        if let Some(act) = act {
            self.ask_act(ui.ctx(), act, actions);
        }
    }

    fn with_ask_data<R>(&self, show: impl FnOnce(&Data) -> R) -> R {
        let none = Chats::default();
        show(&Data {
            ws: &self.ws,
            chats: self.ai.chats.as_ref().unwrap_or(&none),
            asking: self.ai.askings(),
            no_ai: self.ais.none_plugged(),
        })
    }

    /// The dashboard's card, on the state `ask` taken out of the app; what a click asks is
    /// for `ask_act`.
    pub(super) fn ask_card(&self, ui: &mut egui::Ui, ask: &mut AskUi) -> Option<Act> {
        super::style::skin(ui);
        self.with_ask_data(|data| card(ui, ask, data))
    }

    /// Does what a click asked, here or on the dashboard's card.
    pub(super) fn ask_act(&mut self, ctx: &egui::Context, act: Act, actions: &mut Vec<Action>) {
        match act {
            Act::Questions => {
                self.ask.list = true;
                self.view = View::Ask;
            }
            Act::Ask {
                project,
                text,
                opinion,
                pictures,
            } => {
                let images = crate::project::StepImages::of(pictures);
                let images = crate::task_images::paths(&crate::task_images::dir(), &images);
                let images = images.iter().map(|p| p.display().to_string()).collect();
                let page = self.ws.page(&project);
                let folder = page
                    .and_then(|p| p.project.as_ref())
                    .map(|pr| pr.folder.trim().to_string())
                    .unwrap_or_default();
                let sessions = self.agents.by_project.get(&project);
                let prefer = sessions.and_then(|l| l.first()).map(|s| s.tool);
                request(
                    ctx,
                    AiReq::Question {
                        page_id: project.clone(),
                        folder,
                        question: text,
                        prefer,
                        framing: opinion,
                        images,
                    },
                );
                self.ask.show(Open::Asking(project));
                self.view = View::Ask;
                ctx.request_repaint();
            }
            Act::Reply { chat, text } => {
                let Some(c) = self.chats().get(&chat) else {
                    return;
                };
                let (project, thread) = (c.project.clone(), c.to_answer());
                if self.ai.asking(&project).is_some() {
                    return;
                }
                // The project's thread becomes this conversation, everywhere.
                if self.ai.answers.get(&project).is_none_or(|a| a.chat != chat)
                    && let Some(a) = thread
                {
                    self.ai.answers.insert(project.clone(), a);
                }
                super::side::reply(ctx, &project, text);
                ctx.request_repaint();
            }
            Act::OpenProject(id) => actions.push(Action::Open(id)),
            Act::Tasks(id) => {
                projects::show_plan(ctx, &id, false);
                actions.push(Action::Open(id));
            }
            Act::Terminal(id) => {
                let c = self.chats().get(&id);
                if let Some((title, r)) = c.and_then(|c| Some((c.title(), c.resume.as_ref()?))) {
                    let title = projects::resume_title(title);
                    super::term_ui::request(ctx, &title, &r.cwd, Some(r.cmd.clone()));
                }
            }
            Act::Forget(id) => {
                if let Some(pid) = self.chats().get(&id).map(|c| c.project.clone()) {
                    self.forget_chat(&pid, &id);
                }
                self.ask.drafts.remove(&id);
                self.ask.show(Open::New);
            }
            Act::PlugAi => self.open_settings(SettingsTab::Ai),
            Act::Projects => self.view = View::Projects,
        }
    }
}

#[cfg(test)]
mod tests;
