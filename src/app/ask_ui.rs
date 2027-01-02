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
//!
//! A project's page has the same screen as its second tab (`ask_tab`), on its conversations
//! only and without a project to choose (`AskUi::scope`). Its new question is its own; the
//! replies being typed are shared with the main screen.
//!
//! Over the list, two filters: « Toutes », the questions, and « Débats » (debates.rs).

use super::ai_fill::{AiReq, Asking, ChatAi, request};
use super::chat_history::{Chats, NO_PROJECT, SavedChat, SavedExchange};
use super::icons::Icon;
use super::parts::kit;
use super::parts::kit::menu::{self, Item};
use super::projects::task_pictures;
use super::style::{palette, typo};
use super::*;
use crate::model::Saving;
use crate::project::IMAGES_MAX;
use crate::sessions::Tool;
use crate::sync::QUESTION_MAX;

mod about;
mod ai;
mod debates;
pub mod onward;
pub mod proposal;

use debates::Listed;
use proposal::Then;

/// The list's width, and the conversation's widest.
const LIST_W: f32 = 280.0;
const MAX_W: f32 = 900.0;
/// Under this width, the list and the conversation take turns.
const BESIDE_FROM: f32 = 760.0;
/// A conversation in the list: its first question, its project and date, what it gave.
const ROW_H: f32 = 70.0;
/// The field grows with its text up to this height.
const FIELD_MAX_H: f32 = 180.0;
/// The list of the projects a question can be about.
const PROJECTS_W: f32 = 270.0;
/// From this many characters on, the field says how many are written, and the most it takes.
const COUNT_FROM: usize = 2_000;
/// Where a question may name its project: its first characters.
const NAMED_IN: usize = 2_000;
/// What a thread shows of a long question until asked for the rest.
const START_LINES: usize = 14;
const START_CHARS: usize = 1_200;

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
    /// The field of a debate without a question.
    NewDebate,
}

/// The screen's state.
#[derive(Default)]
pub struct AskUi {
    /// The project whose tab this is; None: the main screen, on every project.
    scope: Option<String>,
    open: Open,
    /// What the list holds: the questions or the debates.
    showing: Listed,
    /// Only this project's conversations (`NO_PROJECT`: the general ones).
    filter: Option<String>,
    /// The project chosen by hand for the new question (`NO_PROJECT`: none), until it is sent.
    project: Option<String>,
    /// What is typed and not sent, by conversation (`new_key` for the new question).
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
    /// The AIs a new conversation can go to, and the one chosen for each project's next.
    tools: Vec<Tool>,
    chosen: &'a HashMap<String, ChatAi>,
    /// The AI « Automatique » takes first for a project: the one that worked on it last.
    prefer: &'a dyn Fn(&str) -> Option<Tool>,
    /// The projects whose next questions go without the web.
    no_web: &'a std::collections::HashSet<String>,
    /// The effort a project's next sessions will put in.
    effort: &'a dyn Fn(&str) -> Saving,
    /// How many sessions the AIs have in the folder of the project whose tab this is.
    sessions: usize,
    /// The person only reads this space.
    reader: bool,
    /// How many AIs can be asked for a debate here, and whether one is speaking in this one.
    debaters: usize,
    debating: &'a dyn Fn(&str) -> bool,
}

/// What a click asks, done once the screen is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    /// A first question about a project (`NO_PROJECT`: a general one); `opinion`: the AI's
    /// opinion before any step; `pictures`: those joined to it, by their names (`task_images`).
    Ask {
        project: String,
        text: String,
        opinion: bool,
        pictures: Vec<String>,
    },
    /// « Mes questions », from the dashboard: this screen, on its list.
    Questions,
    /// A reply in a conversation; `pictures` as in `Ask`.
    Reply {
        chat: String,
        text: String,
        pictures: Vec<String>,
    },
    /// The AI answering about this project stops.
    Stop(String),
    OpenProject(String),
    /// The « Liste détaillée » of the project's tasks.
    Tasks(String),
    /// This step of a project, opened there.
    Step(String, String),
    /// What the person made of the tasks proposed in exchange `at` of a conversation, and what
    /// to do `then`.
    Proposal {
        chat: String,
        at: usize,
        proposal: Box<proposal::Proposal>,
        then: proposal::Then,
    },
    /// The tasks just added from that exchange are taken away again.
    UndoTasks {
        chat: String,
        at: usize,
    },
    /// The debate just opened from that exchange is taken back.
    UndoDebate {
        chat: String,
        at: usize,
    },
    /// This debate, on its screen.
    Debate(String),
    /// A debate without a question, on this proposal (`NO_PROJECT`: about no project).
    StartDebate {
        project: String,
        text: String,
    },
    /// « Idées de fonctionnalités »: the base of ideas.
    Ideas,
    /// The mockups of this step of a project, side by side.
    Mockups(String, String),
    Terminal(String),
    /// The AI and model of a conversation (`chat`), or of the project's next one (« »).
    Ai {
        project: String,
        chat: String,
        ai: ChatAi,
    },
    /// « Recherche web » switched on or off, for a conversation or the next one as in `Ai`.
    Web {
        project: String,
        chat: String,
        on: bool,
    },
    /// The AI proposes the tasks of the plan agreed on in this conversation.
    ProposeTasks(String),
    /// The AI writes that plan into the project's notes.
    WritePlan(String),
    /// The effort of a project's next sessions.
    Effort(String, Saving),
    /// The session of the AI that answered this conversation, in the right-hand panel.
    Session(String),
    /// The AIs' own sessions in the project's folder, there too.
    Sessions,
    Forget(String),
    PlugAi,
    /// « Nouveau projet… », from the idea written.
    NewProject(String),
}

/// A conversation of the list.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    open: Open,
    title: String,
    /// « Orchestra · il y a 2 h », and the date alone, enough in a project's tab.
    under: String,
    when: String,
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

    /// The name of what a conversation is about: its page's, or « Aucun projet ». None when the
    /// page is gone.
    fn name(&self, id: &str) -> Option<String> {
        if id == NO_PROJECT {
            return Some(no_project().into());
        }
        self.page(id).map(|p| p.display_title())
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
            if let Some(name) = self.name(&a.project) {
                out.push(Row {
                    open: Open::Asking(a.project.clone()),
                    title: crate::richtext::one_line(&a.question, 120),
                    under: name,
                    when: chrome::relative_time(crate::model::now_ms()),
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
                .or_insert_with(|| self.name(&c.project));
            let Some(name) = name else { continue };
            let busy = self.asked(&c.project).is_some_and(|a| a.chat == c.id);
            let gave = c.gave();
            let foot = match c.exchanges.len() {
                _ if busy => answering().to_string(),
                _ if !gave.is_empty() => gave.clone(),
                1 => crate::tr!("1 échange", "1 exchange").to_string(),
                n => crate::trf!("{n} échanges", "{n} exchanges"),
            };
            let when = chrome::relative_time(c.at);
            out.push(Row {
                open: Open::Chat(c.id.clone()),
                title: crate::richtext::one_line(c.title(), 120),
                under: format!("{name} · {when}"),
                when,
                foot,
                gave: !gave.is_empty(),
                busy,
            });
        }
        out
    }

    /// The project a new question is about: the tab's, else the one chosen by hand, else the
    /// one its text names, else the filter's, else the last one asked about, else the first
    /// one. `NO_PROJECT` when it was chosen, or when there is no project.
    fn target(&self, state: &AskUi) -> String {
        self.target_of(state, "")
    }

    /// The same for the text typed under `key` in the drafts.
    fn target_of(&self, state: &AskUi, key: &str) -> String {
        if let Some(tab) = &state.scope {
            return tab.clone();
        }
        let project = |id: &str| self.page(id).is_some_and(|p| p.project.is_some());
        let there = |id: &String| id == NO_PROJECT || project(id);
        // Only how it begins: what a long pasted text names is not what the question is about.
        let text = state.drafts.get(key).map_or("", |t| t);
        let end = text
            .char_indices()
            .nth(NAMED_IN)
            .map_or(text.len(), |(i, _)| i);
        let text = &text[..end];
        state
            .project
            .clone()
            .filter(there)
            .or_else(|| about::named(text, &self.projects()))
            .or_else(|| state.filter.clone().filter(there))
            .or_else(|| {
                let last = self.chats.all().into_iter().map(|c| c.project.clone());
                last.into_iter().find(|id| project(id))
            })
            .or_else(|| {
                let mut all = self.ws.projects().into_iter().map(|p| p.id.clone());
                all.find(|id| project(id))
            })
            .unwrap_or_else(|| NO_PROJECT.into())
    }
}

impl AskUi {
    /// The tab of project `pid`.
    fn of(pid: &str) -> Self {
        Self {
            scope: Some(pid.into()),
            ..Self::default()
        }
    }

    /// Whose conversations are listed; None: every project's.
    fn listed(&self) -> Option<&str> {
        self.scope.as_deref().or(self.filter.as_deref())
    }

    /// The new question's name among the drafts: « » on the main screen, the project's id in
    /// its tab.
    fn new_key(&self) -> String {
        self.scope.clone().unwrap_or_default()
    }

    /// Shows `open`, the cursor in its field, and the list it is in.
    fn show(&mut self, open: Open) {
        // A choice made by hand stays with the text not sent yet.
        let key = match open {
            Open::New => Some(self.new_key()),
            Open::NewDebate => Some(self.debate_key()),
            Open::Asking(_) | Open::Chat(_) => None,
        };
        if key.is_some_and(|k| !self.drafts.contains_key(&k)) {
            self.project = None;
        }
        self.showing = match open {
            Open::NewDebate => Listed::Debates,
            _ => Listed::Questions,
        };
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
                .is_some_and(|c| data.name(&c.project).is_some())
        {
            self.open = Open::New;
        }
        if let Some(f) = &self.filter
            && data.name(f).is_none()
        {
            self.filter = None;
        }
    }
}

fn answering() -> &'static str {
    crate::tr!("L'IA répond…", "The AI is answering…")
}

fn no_project() -> &'static str {
    crate::tr!("Aucun projet", "No project")
}

/// The colour of a project's dot; none for « Aucun projet ».
fn dot(project: &str, name: &str) -> Option<Color32> {
    (project != NO_PROJECT).then(|| super::side::person_color(name))
}

/// What a question sent is about, for good: the dot and the name, without a button.
fn about_line(ui: &mut egui::Ui, project: &str, name: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
        kit::mark(ui, rect.center(), dot(project, name));
        let words = RichText::new(name)
            .font(typo::text(12.0))
            .color(palette::TEXT_SECOND);
        ui.add(egui::Label::new(words).truncate());
    });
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

/// The name the pictures of the new question `key` (`AskUi::new_key`) are kept under until it
/// is sent, one per space: their files are in the space's folder.
fn pictures_key(key: &str) -> String {
    format!("question-{}{key}", crate::store::space_id())
}

/// Puts what was `typed` elsewhere in the new question `key` (`AskUi::new_key`), under what
/// already waits there.
fn add_typed(drafts: &mut HashMap<String, String>, key: &str, typed: &str) {
    let draft = drafts.entry(key.to_string()).or_default();
    if draft.trim().is_empty() {
        draft.clear();
    } else {
        draft.push('\n');
    }
    draft.push_str(typed.trim());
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
            let shown = state.filter.as_ref().and_then(|f| data.name(f));
            let shown = shown.as_deref().unwrap_or(all);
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
                m.separator();
                let general = state.filter.as_deref() == Some(NO_PROJECT);
                if m.choice(Item::new(no_project()), general) {
                    state.filter = Some(NO_PROJECT.into());
                }
            });
        });
    });
}

/// A row of the list: its title, what is under it, its state in `ink`. True when clicked.
fn row(ui: &mut egui::Ui, [title, under, foot]: [&str; 3], ink: Color32, on: bool) -> bool {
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
    let lines = [
        (title, typo::medium(13.5), palette::TEXT, 10.0),
        (under, typo::text(12.0), palette::TEXT_SECOND, 30.0),
        (foot, typo::text(12.0), ink, 48.0),
    ];
    for (text, font, ink, y) in lines {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 24.0).max(1.0));
        p.galley(rect.min + egui::vec2(12.0, y), p.layout_job(job), ink);
    }
    let said = format!("{title}, {under}, {foot}");
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &said));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

impl Row {
    /// Drawn; without its project in a project's tab (`tab`). True when clicked.
    fn show(&self, ui: &mut egui::Ui, on: bool, tab: bool) -> bool {
        let under = if tab { &self.when } else { &self.under };
        let ink = if self.busy {
            palette::ACCENT_LIGHT
        } else if self.gave {
            palette::DONE
        } else {
            palette::TEXT_FAINT
        };
        row(ui, [&self.title, under, &self.foot], ink, on)
    }
}

/// « Nouvelle question », the way to the AIs' own sessions, then the conversations or the
/// debates.
fn list(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        // Aligned on the rows' words.
        ui.add_space(12.0);
        if kit::accent_button(ui, crate::tr!("+ Nouvelle question", "+ New question")).clicked() {
            state.show(Open::New);
        }
    });
    if state.scope.is_some() && data.sessions > 0 {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let n = data.sessions;
            let label = crate::trf!("Sessions de l'IA ({n})", "The AI's sessions ({n})");
            if hinted_button(
                ui,
                &label,
                crate::tr!(
                    "La dernière session Claude Code ou Codex du dossier du projet, dans le volet de droite ; tu lui écris par son terminal.",
                    "The latest Claude Code or Codex session of the project's folder, in the right-hand panel; you write to it through its terminal."
                ),
            ) {
                act = Some(Act::Sessions);
            }
        });
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        debates::filters(ui, state, data);
    });
    ui.add_space(8.0);
    if state.on_debates() {
        return act.or(debates::list(ui, state, data));
    }
    let rows = data.rows(state.listed());
    if rows.is_empty() {
        let none = crate::tr!(
            "Tes questions et leurs réponses resteront ici.",
            "Your questions and their answers will stay here."
        );
        words(ui, none, typo::text(13.0), palette::TEXT_FAINT);
        return act;
    }
    let tab = state.scope.is_some();
    ui.spacing_mut().item_spacing.y = 4.0;
    egui::ScrollArea::vertical()
        .id_salt("ask-list")
        .auto_shrink([false, false])
        .show_rows(ui, ROW_H, rows.len(), |ui, seen| {
            for r in &rows[seen] {
                if r.show(ui, state.open == r.open, tab) {
                    state.show(r.open.clone());
                }
            }
        });
    act
}

/// A discreet button that says more under the pointer. True when clicked.
fn hinted_button(ui: &mut egui::Ui, label: &str, hint: &str) -> bool {
    let r = ui.scope(|ui| super::team_talk::small_button(ui, label));
    r.response.on_hover_text(hint);
    r.inner
}

/// The beginning of a long question; None when it is short enough to show whole.
fn start_of(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().take(START_LINES + 1).collect();
    let more = lines.len() > START_LINES;
    let start = lines[..lines.len().min(START_LINES)].join("\n");
    if start.chars().count() > START_CHARS {
        let start: String = start.chars().take(START_CHARS).collect();
        return Some(format!("{}…", start.trim_end()));
    }
    more.then(|| format!("{}\n…", start.trim_end()))
}

/// What the person asked, on the right: its text, folded when it is long, and its pictures.
fn question(ui: &mut egui::Ui, text: &str, pictures: &[String]) {
    let text = text.trim();
    if let Some(start) = start_of(text) {
        let key = egui::Id::unique(("ask-question-whole", text));
        let whole = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or_default();
        bubble(ui, if whole { text } else { &start });
        let label = if whole {
            crate::tr!("Réduire", "Show less").to_string()
        } else {
            let n = text.chars().count();
            crate::trf!(
                "Tout afficher ({n} caractères)",
                "Show all ({n} characters)"
            )
        };
        ui.add_space(4.0);
        let row = egui::vec2(ui.available_width(), 24.0);
        let right = egui::Layout::right_to_left(egui::Align::Center);
        let clicked = ui
            .allocate_ui_with_layout(row, right, |ui| super::team_talk::small_button(ui, &label))
            .inner;
        if clicked {
            ui.data_mut(|d| d.insert_temp(key, !whole));
        }
    } else {
        bubble(ui, text);
    }
    if !pictures.is_empty() {
        ui.add_space(6.0);
        task_pictures::sent(ui, pictures);
    }
}

fn bubble(ui: &mut egui::Ui, text: &str) {
    let pad = egui::vec2(14.0, 10.0);
    let w = ui.available_width();
    let most = (w * 0.82 - 2.0 * pad.x).max(60.0);
    let (font, ink) = (typo::text(typo::TEXT), palette::TEXT);
    let words = ui.painter().layout(text.to_string(), font, ink, most);
    let size = words.size() + 2.0 * pad;
    let (line, _) = ui.allocate_exact_size(egui::vec2(w, size.y), egui::Sense::hover());
    let rect = egui::Rect::from_min_size(egui::pos2(line.right() - size.x, line.top()), size);
    ui.painter().rect_filled(rect, 14.0, palette::QUESTION);
    ui.put(rect.shrink2(pad), egui::Label::new(words));
}

/// The answer of exchange `at`, without a frame: its text, the tasks it proposes, what can be
/// made of it.
fn answer(ui: &mut egui::Ui, c: &SavedChat, at: usize, data: &Data, in_project: bool) -> Option<Act> {
    let e = &c.exchanges[at];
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
    let mut act = proposal::show(ui, c, at, data);
    // Of a conversation from before the proposals were kept: only how many there were.
    if e.steps > 0 && e.proposal.is_empty() && in_project {
        ui.horizontal_wrapped(|ui| {
            let s = crate::i18n::plural(e.steps);
            let said = crate::trf!("{} tâche{s} proposée{s}.", "{} task{s} proposed.", e.steps);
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
    opened(ui, c, e);
    act
}

/// « A lu 3 fichiers et 1 décision » under an answer, and the list once clicked; nothing when
/// the AI opened nothing, or when its program doesn't say it.
fn opened(ui: &mut egui::Ui, c: &SavedChat, e: &SavedExchange) {
    let said = crate::sync::reads::said(&e.reads);
    if said.is_empty() {
        return;
    }
    let key = egui::Id::unique(("ask-reads", &c.id, &e.question, &e.answer));
    let open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or_default();
    let mark = if open { "▾" } else { "▸" };
    if super::team_talk::small_button(ui, &format!("{said} {mark}")) {
        ui.data_mut(|d| d.insert_temp(key, !open));
    }
    if open {
        for r in &e.reads {
            let line = crate::trf!("{} : {}", "{}: {}", r.kind.label(), r.what);
            words(ui, &line, typo::text(typo::CAPTION), palette::TEXT_SECOND);
        }
    }
}

/// The AI is at work on a question about `project`; it can be stopped.
fn wait(ui: &mut egui::Ui, project: &str) -> Option<Act> {
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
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
        if super::team_talk::small_button(ui, super::side::stop_label()) {
            act = Some(Act::Stop(project.to_string()));
        }
    });
    ui.ctx().request_repaint_after(Duration::from_millis(500));
    act
}

/// Why the AI `tool` (None: automatic) can't be sent pictures; `begun`: its conversation has
/// begun, and keeps it.
fn blind(tool: Option<Tool>, begun: bool, tools: &[Tool]) -> Option<String> {
    use crate::sync::reads_images;
    match tool {
        Some(t) if reads_images(t) => None,
        Some(t) if begun => Some(crate::trf!(
            "{} ne lit pas les images : retire-les, ou pose une nouvelle question à une autre IA.",
            "{} doesn't read pictures: remove them, or ask another AI a new question.",
            t.label()
        )),
        Some(t) => Some(crate::trf!(
            "{} ne lit pas les images : retire-les, ou choisis une autre IA.",
            "{} doesn't read pictures: remove them, or choose another AI.",
            t.label()
        )),
        None if begun || tools.is_empty() || tools.iter().any(|t| reads_images(*t)) => None,
        None => Some(
            crate::tr!(
                "Aucune IA de cet ordinateur ne lit les images : retire-les pour envoyer ta question.",
                "No AI on this computer reads pictures: remove them to send your question."
            )
            .into(),
        ),
    }
}

/// Over a conversation: its first question, its project (not in its own `tab`), and « … ».
fn chat_head(ui: &mut egui::Ui, c: &SavedChat, data: &Data, busy: bool, tab: bool) -> Option<Act> {
    let mut act = None;
    let name = data.name(&c.project)?;
    let page = data.page(&c.project);
    let project = page.and_then(|p| p.project.as_ref());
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
                if !tab && page.is_some() && m.item(Item::new(open).icon(Icon::Page)) {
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
                // The panel it shows in is beside the project's page only.
                if tab && c.resume.is_some() {
                    let label = crate::tr!("Voir la session de l'IA", "See the AI's session");
                    if m.item(Item::new(label).icon(Icon::Sparkle)) {
                        act = Some(Act::Session(c.id.clone()));
                    }
                }
                if project.is_some() {
                    m.separator();
                    let now = (data.effort)(&c.project);
                    let label = crate::tr!(
                        "Effort des prochaines sessions",
                        "Effort of the next sessions"
                    );
                    let help = crate::tr!(
                        "Économe : modèle plus léger et peu de réflexion. Qualité : modèle plus haut et plus de réflexion. Gardé pour les prochaines sessions du projet.",
                        "Economical: lighter model and little thinking. Quality: higher model and more thinking. Kept for the project's next sessions."
                    );
                    m.sub(Item::new(label).value(now.label()).help(help), |m| {
                        for s in Saving::ALL {
                            if m.choice(Item::new(s.label()), s == now) {
                                act = Some(Act::Effort(c.project.clone(), s));
                            }
                        }
                    });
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
                let title = RichText::new(title).font(typo::semibold(15.0)).color(palette::TEXT);
                ui.add(egui::Label::new(title).truncate());
                if tab {
                    let when = RichText::new(chrome::relative_time(c.at));
                    let when = when.font(typo::text(12.0)).color(palette::TEXT_SECOND);
                    ui.label(when);
                } else {
                    about_line(ui, &c.project, &name);
                }
            });
        },
    );
    act
}

/// Before any question: what this screen, or a project's `tab`, is for.
fn welcome(ui: &mut egui::Ui, tab: bool) {
    ui.add_space((ui.available_height() * 0.22).clamp(8.0, 180.0));
    words(ui, invite(), typo::title(22.0), palette::TEXT);
    let what = if tab {
        crate::tr!(
            "L'IA lit ce projet et donne son avis. Elle ne modifie rien : tu décides de la suite.",
            "The AI reads this project and gives its opinion. It changes nothing: you decide what comes next."
        )
    } else {
        crate::tr!(
            "L'IA lit le projet choisi et donne son avis. Elle ne modifie rien : tu décides de la suite.",
            "The AI reads the project chosen and gives its opinion. It changes nothing: you decide what comes next."
        )
    };
    words(ui, what, typo::text(typo::TEXT), palette::TEXT_SECOND);
}

/// What a field sends to.
enum To<'a> {
    /// A new question, about this project (`NO_PROJECT`: none).
    New(String),
    /// The same new question, from the dashboard.
    Board(String),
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

/// The button with the project a new question is about, and the list to choose another one,
/// none, or a new one made from what is written (`draft`).
fn project_choice(
    ui: &mut egui::Ui,
    state: &mut AskUi,
    data: &Data,
    project: &str,
    name: &str,
    draft: &str,
) -> Option<Act> {
    let mut act = None;
    let shown = crate::richtext::one_line(name, 26);
    let button = kit::choice_button(ui, &format!("{shown} ▾"), dot(project, name)).on_hover_text(
        crate::tr!(
            "Le projet dont parle ta question",
            "The project it is about"
        ),
    );
    menu::show_wide(&button, PROJECTS_W, |m| {
        for (id, name) in &data.projects() {
            if m.choice(Item::new(name), id == project) {
                state.project = Some(id.clone());
            }
        }
        m.separator();
        let general = crate::tr!(
            "Une question générale : l'IA ne lit aucun dossier.",
            "A general question: the AI reads no folder."
        );
        if m.choice(Item::new(no_project()).help(general), project == NO_PROJECT) {
            state.project = Some(NO_PROJECT.into());
        }
        m.separator();
        let new = crate::tr!("Nouveau projet…", "New project…");
        let why = crate::tr!(
            "Créer un projet à partir de l'idée écrite",
            "Create a project from the idea written"
        );
        if m.item(Item::new(new).help(why)) {
            act = Some(Act::NewProject(draft.trim().to_string()));
        }
    });
    act
}

/// The field, and why it can't send for now, if so.
fn field(ui: &mut egui::Ui, state: &mut AskUi, data: &Data, to: To) -> Option<Act> {
    let mut act = None;
    let board = matches!(to, To::Board(_));
    let first = !matches!(to, To::Chat(_));
    let (key, project) = match &to {
        To::New(p) | To::Board(p) => (state.new_key(), p.clone()),
        To::Chat(c) => (c.id.clone(), c.project.clone()),
    };
    // The dashboard leads to the conversations kept, whether a question can be sent or not.
    let kept = |ui: &mut egui::Ui| {
        (board && kit::button(ui, my_questions(), false).clicked()).then_some(Act::Questions)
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
    let name = data.name(&project).unwrap_or_default();
    if first {
        let reads = about::Reads::of(data.ws, &project);
        let ink = if reads.lacks() {
            palette::BLOCKED
        } else {
            palette::TEXT_SECOND
        };
        words(ui, &reads.said(&name), typo::text(12.5), ink);
    }
    let asked = data.asked(&project);
    // Busy with this very conversation, its own wait says it.
    if asked.is_some_and(|a| a.chat != key || first) {
        let why = if project == NO_PROJECT {
            crate::tr!(
                "L'IA répond à une autre question générale : tu pourras envoyer celle-ci juste après.",
                "The AI is answering another general question: you can send this one right after."
            )
        } else {
            crate::tr!(
                "L'IA répond à une autre question sur ce projet : tu pourras envoyer celle-ci juste après.",
                "The AI is answering another question about this project: you can send this one right after."
            )
        };
        words(ui, why, typo::text(12.5), palette::BLOCKED);
    }
    let mut draft = state.drafts.remove(&key).unwrap_or_default();
    let mut send = None;
    egui::Frame::new()
        .fill(if board { palette::AI_FIELD } else { palette::CARD })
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
            let pictures_key = pictures_key(&key);
            let (mut pictures, coming) = task_pictures::joined(ui, &pictures_key, edit.id);
            task_pictures::strip(ui, &pictures_key, &mut pictures, coming);
            // What stops it is said here, before it is sent: nothing is cut nor left out.
            let over = super::side::too_long(&draft);
            let tool = match &to {
                To::Chat(c) => Tool::from_name(&c.tool),
                _ => data.chosen.get(&project).and_then(|ai| ai.tool),
            };
            let unseen = (!pictures.is_empty())
                .then(|| blind(tool, !first, &data.tools))
                .flatten();
            let stops = [&over, &unseen].into_iter().flatten();
            for why in stops {
                words(ui, why, typo::text(typo::CAPTION), palette::DANGER);
            }
            if over.is_none() && draft.len() >= COUNT_FROM {
                let n = draft.trim().chars().count();
                if n >= COUNT_FROM {
                    let said = crate::trf!(
                        "{n} caractères sur {QUESTION_MAX} au plus",
                        "{n} characters of {QUESTION_MAX} at most"
                    );
                    words(ui, &said, typo::text(typo::CAPTION), palette::TEXT_FAINT);
                }
            }
            let free = asked.is_none() && !coming && pictures.len() <= IMAGES_MAX;
            let ready = free && over.is_none() && unseen.is_none() && !draft.trim().is_empty();
            ui.horizontal_wrapped(|ui| {
                // Short of room, a button goes to the next line rather than cut its words.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if first && state.scope.is_none() {
                    act = project_choice(ui, state, data, &project, &name, &draft);
                }
                let image = kit::button(ui, crate::tr!("Image", "Picture"), false);
                task_pictures::choices(image, &pictures_key);
                // On the dashboard, the short way; not while a reply is on its way either,
                // which comes back with the model it was asked of.
                if !board && (first || asked.is_none()) {
                    let kept = match &to {
                        To::Chat(c) => Some(ai::of(c)).filter(|ai| ai.tool.is_some()),
                        _ => None,
                    };
                    let next = || data.chosen.get(&project).cloned().unwrap_or_default();
                    let (begun, now) = (kept.is_some(), kept.unwrap_or_else(next));
                    if let Some(ai) = ai::choice(ui, &now, begun, &data.tools) {
                        act = Some(Act::Ai {
                            project: project.clone(),
                            chat: if first { String::new() } else { key.clone() },
                            ai,
                        });
                    }
                }
                if (first || asked.is_none()) && ai::has_web(data, &project, tool, !first) {
                    let on = match &to {
                        To::Chat(c) => !c.no_web,
                        _ => !data.no_web.contains(&project),
                    };
                    if ai::web(ui, on) {
                        act = Some(Act::Web {
                            project: project.clone(),
                            chat: if first { String::new() } else { key.clone() },
                            on: !on,
                        });
                    }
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
            task_pictures::keep(ui, &pictures_key, pictures);
        });
    if !draft.is_empty() {
        state.drafts.insert(key.clone(), draft);
    }
    if let Some((text, opinion, pictures)) = send {
        state.focus = true;
        if first {
            // The next question chooses its project anew.
            state.project = None;
        }
        act = Some(match to {
            To::New(_) | To::Board(_) => Act::Ask {
                project,
                text,
                opinion,
                pictures,
            },
            To::Chat(_) => Act::Reply {
                chat: key,
                text,
                pictures,
            },
        });
    }
    act
}

/// The conversation opened (or the new question), and the field under it.
fn conversation(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    let open = state.open.clone();
    if open == Open::NewDebate {
        return debates::new(ui, state, data);
    }
    let tab = state.scope.is_some();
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
        act = act.or(column(ui, |ui| chat_head(ui, c, data, busy, tab)));
    }
    let salt = match &open {
        Open::New | Open::NewDebate => "",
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
                    let a = data.asked(pid)?;
                    if !tab {
                        about_line(ui, pid, &data.name(pid).unwrap_or_default());
                    }
                    question(ui, &a.question, &a.pictures);
                    ui.add_space(6.0);
                    wait(ui, pid)
                }
                _ => {
                    welcome(ui, tab);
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
                question(ui, &e.question, &e.pictures);
                ui.add_space(10.0);
            }
            act = act.take().or(answer(ui, c, i, data, in_project));
            ui.add_space(14.0);
        });
    }
    let asked = data.asked(&c.project);
    if let Some(a) = asked.filter(|a| a.chat == c.id) {
        question(ui, &a.question, &a.pictures);
        ui.add_space(6.0);
        act = act.or(wait(ui, &c.project));
    } else if let Some(e) = c.exchanges.last().filter(|e| e.failed && asked.is_none())
        && !data.no_ai
        && super::team_talk::small_button(ui, crate::tr!("Réessayer", "Try again"))
    {
        act = Some(Act::Reply {
            chat: c.id.clone(),
            text: e.question.clone(),
            pictures: e.pictures.clone(),
        });
    } else if asked.is_none()
        && in_project
        && !data.no_ai
        && c.exchanges.last().is_some_and(|e| !e.failed)
    {
        act = act.or(agreed(ui, &c.id));
    }
    act
}

/// Once the idea is agreed on, under the last answer of conversation `chat`: its tasks, to
/// tick before any is added, and its plan in the project's notes.
fn agreed(ui: &mut egui::Ui, chat: &str) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        if hinted_button(
            ui,
            crate::tr!("Proposer les tâches", "Propose the tasks"),
            crate::tr!(
                "L'IA propose les tâches de ce plan ; tu coches celles à ajouter au projet.",
                "The AI proposes this plan's tasks; you tick the ones to add to the project."
            ),
        ) {
            act = Some(Act::ProposeTasks(chat.into()));
        }
        if hinted_button(
            ui,
            crate::tr!("Valider le plan", "Validate the plan"),
            crate::tr!(
                "L'IA écrit l'objectif, le périmètre et le hors périmètre dans les notes du projet.",
                "The AI writes the goal, scope and out-of-scope into the project's notes."
            ),
        ) {
            act = Some(Act::WritePlan(chat.into()));
        }
    });
    act
}

/// The whole screen, or a project's tab: without the screen's name nor the filter.
fn screen(ui: &mut egui::Ui, state: &mut AskUi, data: &Data) -> Option<Act> {
    state.settle(data);
    let beside = ui.available_width() >= BESIDE_FROM;
    let side = margin(ui.available_width()) as i8;
    let tab = state.scope.is_some();
    let above = egui::Margin::symmetric(
        side,
        if !tab {
            14
        } else if beside {
            0
        } else {
            6
        },
    );
    egui::Panel::top("ask-head")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(above))
        .show(ui, |ui| {
            if !tab {
                head(ui, state, data);
            }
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
    let mut act = None;
    if beside {
        act = egui::Panel::left("ask-list")
            .exact_size(LIST_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                // A page has its own margin.
                left: if tab { 0 } else { 12 },
                right: 8,
                top: 0,
                bottom: 14,
            }))
            .show(ui, |ui| list(ui, state, data))
            .inner;
    } else if state.list {
        return egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(14, 0))
            .show(ui, |ui| list(ui, state, data))
            .inner;
    }
    act.or(conversation(ui, state, data))
}

/// Where the tab of project `pid` is drawn: dark only, on a page that follows the theme.
fn dark_place(ui: &mut egui::Ui, room: egui::Rect, pid: &str) -> egui::Ui {
    // A scroll area fades its text into the fill of the frame around it, not into the style's.
    let frame = egui::Frame::new().fill(palette::BG);
    let info = egui::UiStackInfo::new(egui::UiKind::Frame).with_frame(frame);
    let place = egui::UiBuilder::new()
        .id_salt(("ask-tab", pid))
        .ui_stack_info(info)
        .max_rect(room);
    let mut ui = ui.new_child(place);
    ui.set_clip_rect(ui.clip_rect().intersect(room));
    ui.painter().rect_filled(room, 12.0, palette::BG);
    super::style::skin(&mut ui);
    ui
}

impl NotesApp {
    /// Project `id` was made from the new question (« Nouveau projet… »), which is now about it.
    pub(super) fn ask_about(&mut self, id: &str) {
        self.ask.project = Some(id.to_string());
    }

    pub(super) fn ask_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        super::style::skin(ui);
        let mut state = std::mem::take(&mut self.ask);
        let act = self.ask_draw(ui, &mut state);
        self.ask = state;
        if let Some(act) = act {
            self.ask_act(ui.ctx(), act, None, actions);
        }
    }

    /// The same screen as the tab of project `pid`, over the `room` its page leaves it.
    pub(super) fn ask_tab(
        &mut self,
        ui: &mut egui::Ui,
        room: egui::Rect,
        pid: &str,
        actions: &mut Vec<Action>,
    ) {
        let mut ui = dark_place(ui, room, pid);
        let ui = &mut ui;
        let mut state = std::mem::take(self.asker(Some(pid)));
        state.drafts = std::mem::take(&mut self.ask.drafts);
        let act = self.ask_draw(ui, &mut state);
        self.ask.drafts = std::mem::take(&mut state.drafts);
        *self.asker(Some(pid)) = state;
        if let Some(act) = act {
            self.ask_act(ui.ctx(), act, Some(pid), actions);
        }
    }

    /// The state of the main screen, or of project `tab`'s tab.
    fn asker(&mut self, tab: Option<&str>) -> &mut AskUi {
        match tab {
            Some(pid) => {
                let new = || AskUi::of(pid);
                self.ask_tabs.entry(pid.to_string()).or_insert_with(new)
            }
            None => &mut self.ask,
        }
    }

    fn ask_draw(&mut self, ui: &mut egui::Ui, state: &mut AskUi) -> Option<Act> {
        // The first answer is there: the question has its conversation now.
        if let Open::Asking(pid) = &state.open
            && self.ai.asking(pid).is_none()
        {
            state.open = self.ask_latest(pid);
        }
        self.chats();
        let tab = state.scope.clone();
        self.with_ask_data(tab.as_deref(), |data| screen(ui, state, data))
    }

    /// Where project `pid`'s exchange with the AI is: the question on its way, else its thread.
    fn ask_latest(&self, pid: &str) -> Open {
        let asking = self.ai.askings().into_iter().find(|a| a.project == pid);
        let chat = match asking {
            Some(a) if a.chat.is_empty() => return Open::Asking(pid.into()),
            Some(a) => a.chat,
            None => match self.ai.answers.get(pid) {
                Some(a) => a.chat.clone(),
                None => String::new(),
            },
        };
        if chat.is_empty() {
            Open::New
        } else {
            Open::Chat(chat)
        }
    }

    /// Opens project `pid`'s page on its « Demander à l'IA » tab, on its latest exchange.
    pub(super) fn open_ask_tab(&mut self, pid: &str) {
        self.open_ask_tab_with(pid, "", "");
    }

    /// The same, on conversation `chat` (empty: none in particular), with what was `typed`
    /// elsewhere in its field; without a conversation, on a new question holding it.
    pub(super) fn open_ask_tab_with(&mut self, pid: &str, chat: &str, typed: &str) {
        let known = self.chats().get(chat).is_some_and(|c| c.project == pid);
        let open = if known {
            if !typed.trim().is_empty() {
                add_typed(&mut self.ask.drafts, chat, typed);
            }
            Open::Chat(chat.into())
        } else if typed.trim().is_empty() {
            self.ask_latest(pid)
        } else {
            add_typed(&mut self.ask.drafts, pid, typed);
            Open::New
        };
        self.asker(Some(pid)).show(open);
        projects::show_ask(&self.ctx, pid);
        self.navigate(pid.to_string());
    }

    /// `tab`: the project whose tab is drawn, if not the main screen or the dashboard.
    fn with_ask_data<R>(&self, tab: Option<&str>, show: impl FnOnce(&Data) -> R) -> R {
        let none = Chats::default();
        let sessions = tab.and_then(|pid| self.agents.by_project.get(pid));
        show(&Data {
            ws: &self.ws,
            chats: self.ai.chats.as_ref().unwrap_or(&none),
            asking: self.ai.askings(),
            no_ai: self.ais.none_plugged(),
            tools: self.chat_tools(),
            chosen: &self.ai.chat_ai,
            prefer: &|pid| self.last_ai(pid),
            no_web: &self.ai.no_web,
            effort: &|pid| self.project_saving(pid),
            sessions: sessions.map_or(0, Vec::len),
            reader: self.reads_only(),
            debaters: self.debate_ais().len(),
            debating: &|id| self.debates.answering(id),
        })
    }

    /// The person is a reader of this team space.
    fn reads_only(&self) -> bool {
        use crate::team::Role;
        self.ws.whole_shared && Role::from_key(&crate::space::current().role) == Some(Role::Reader)
    }

    /// What exchange `at` of conversation `chat` proposes is now `p`, and what was asked `then`
    /// is done.
    fn set_proposal(&mut self, chat: &str, at: usize, p: proposal::Proposal, then: Then) {
        let reader = self.reads_only();
        self.chats();
        let chats = self.ai.chats.as_mut();
        let Some(c) = chats.and_then(|all| all.get_mut(chat)) else {
            return;
        };
        let Some(e) = c.exchanges.get_mut(at) else {
            return;
        };
        e.proposal = p;
        let (ws, now) = (&mut self.ws, crate::model::now_ms());
        let done = match then {
            Then::Nothing => return self.ai.chats_typed(),
            Then::Add => proposal::add(ws, c, at, reader, now).map(|_| ()),
            Then::Draw => onward::draw(ws, c, at, reader, now).map(|_| ()),
            Then::Debate => onward::debate(ws, c, at, reader).map(|_| ()),
        };
        match done {
            Ok(()) => {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Err(why) => self.fail(why),
        }
        self.save_chats();
    }

    /// The AI of the latest session in project `pid`'s folder.
    fn last_ai(&self, pid: &str) -> Option<Tool> {
        let sessions = self.agents.by_project.get(pid)?;
        sessions.first().map(|s| s.tool)
    }

    /// The dashboard's card, on the state `ask` taken out of the app; what a click asks is
    /// for `ask_act`.
    pub(super) fn ask_card(&self, ui: &mut egui::Ui, ask: &mut AskUi) -> Option<Act> {
        super::style::skin(ui);
        self.with_ask_data(None, |data| card(ui, ask, data))
    }

    /// Sends `text` and its `pictures` in conversation `chat`; `plan`: it asks for the plan,
    /// written in the project's notes. Not while the project's AI answers.
    fn ask_reply(
        &mut self,
        ctx: &egui::Context,
        chat: &str,
        text: String,
        pictures: Vec<String>,
        plan: bool,
    ) {
        let Some(c) = self.chats().get(chat) else {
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
        super::side::reply(ctx, &project, text, pictures, plan);
        ctx.request_repaint();
    }

    /// Does what a click asked, here, in the tab of project `tab` or on the dashboard's card.
    pub(super) fn ask_act(
        &mut self,
        ctx: &egui::Context,
        act: Act,
        tab: Option<&str>,
        actions: &mut Vec<Action>,
    ) {
        match act {
            Act::Questions => {
                self.ask.list = true;
                self.ask.showing = Listed::Questions;
                self.view = View::Ask;
            }
            Act::Ask {
                project,
                text,
                opinion,
                pictures,
            } => {
                let page = self.ws.page(&project);
                let folder = page
                    .and_then(|p| p.project.as_ref())
                    .map(|pr| pr.folder.trim().to_string())
                    .unwrap_or_default();
                let prefer = self.last_ai(&project);
                request(
                    ctx,
                    AiReq::Question {
                        page_id: project.clone(),
                        folder,
                        question: text,
                        prefer,
                        framing: opinion,
                        pictures,
                    },
                );
                self.asker(tab).show(Open::Asking(project));
                if tab.is_none() {
                    self.view = View::Ask;
                }
                ctx.request_repaint();
            }
            Act::Reply {
                chat,
                text,
                pictures,
            } => self.ask_reply(ctx, &chat, text, pictures, false),
            Act::Stop(project) => self.ai.stop(&project),
            Act::ProposeTasks(chat) => {
                self.ask_reply(ctx, &chat, crate::sync::plan_steps_request(), vec![], false)
            }
            Act::WritePlan(chat) => {
                let ask = crate::sync::plan_request().to_string();
                self.ask_reply(ctx, &chat, ask, vec![], true)
            }
            Act::Ai { project, chat, ai } => self.set_chat_ai(&project, &chat, ai),
            Act::Web { project, chat, on } => self.set_web(&project, &chat, on),
            Act::Effort(project, saving) => self.set_project_saving(&project, saving),
            Act::Session(id) => {
                let c = self.chats().get(&id);
                if let Some((c, r)) = c.and_then(|c| Some((c, c.resume.clone()?))) {
                    let title = projects::resume_title(c.title());
                    super::side::open_session(ctx, &c.project, &title, r);
                }
            }
            Act::Sessions => {
                self.ai_session = None;
                self.side_open = true;
                self.side_tab = super::side::SESSIONS;
            }
            Act::OpenProject(id) => actions.push(Action::Open(id)),
            Act::Tasks(id) => {
                projects::show_plan(ctx, &id, false);
                actions.push(Action::Open(id));
            }
            Act::Step(id, step) => {
                projects::show_step_details(ctx, &id, &step);
                actions.push(Action::Open(id));
            }
            Act::Proposal {
                chat,
                at,
                proposal,
                then,
            } => self.set_proposal(&chat, at, *proposal, then),
            Act::Debate(id) => self.show_debate(id),
            Act::StartDebate { project, text } => self.start_debate(&project, &text, tab),
            Act::Ideas => self.open_ideas(actions),
            Act::Mockups(project, step) => self.show_mockups(&project, &step),
            Act::UndoDebate { chat, at } => {
                self.chats();
                let speaking = |id: &str| self.debates.answering(id);
                let chats = self.ai.chats.as_mut();
                if let Some(c) = chats.and_then(|all| all.get_mut(&chat))
                    && onward::undo_debate(&mut self.ws, c, at, speaking)
                {
                    self.dirty_since.get_or_insert_with(Instant::now);
                    self.save_chats();
                }
            }
            Act::UndoTasks { chat, at } => {
                self.chats();
                let chats = self.ai.chats.as_mut();
                if let Some(c) = chats.and_then(|all| all.get_mut(&chat))
                    && proposal::undo(&mut self.ws, c, at, crate::model::now_ms()) > 0
                {
                    self.dirty_since.get_or_insert_with(Instant::now);
                    self.save_chats();
                }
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
                self.asker(tab).show(Open::New);
            }
            Act::PlugAi => self.open_settings(SettingsTab::Ai),
            Act::NewProject(idea) => {
                let form = self.new_project.take().unwrap_or_default();
                self.new_project = Some(form.from_question(&idea));
                self.view = View::Projects;
            }
        }
    }
}

#[cfg(test)]
mod tests;
