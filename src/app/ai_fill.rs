//! The AI fills a project's cards (state of play, status, outside view) when the project is
//! added, or again on request; and it proposes steps only when asked: from the project, or
//! from a text the person pastes. Proposals wait for the person's choice.

use super::ask_ui::proposal::Proposal;
use super::chat_history::NO_PROJECT;
use super::*;
use crate::model::{AiTask, TextModel};
use crate::sessions::Tool;
use crate::sync::openai::OpenAi;
use crate::sync::proposed::Proposed;
use crate::sync::reads::Read;
use crate::sync::{Fill, Question};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(super) type Slot<T> = Arc<Mutex<Option<T>>>;

/// A request from a card, carried to the next tick (cards can't reach the app).
#[derive(Clone)]
pub enum AiReq {
    /// Fill the cards of this project.
    Fill {
        page_id: String,
        folder: String,
        prefer: Option<Tool>,
    },
    /// Fill the project that holds this folder, once it exists (just created).
    FillFolder { folder: String },
    /// Propose steps: from the project (`text` None) or from a pasted text and its joined
    /// images (file paths).
    Tasks {
        page_id: String,
        folder: String,
        existing: Vec<String>,
        prefer: Option<Tool>,
        text: Option<String>,
        images: Vec<String>,
    },
    /// The maestro's plan: the steps toward the project's goal, each with its AI, model and
    /// estimated cost (`crate::maestro`), shown in the Objectif block.
    Plan {
        page_id: String,
        folder: String,
        goal: String,
        existing: Vec<String>,
        prefer: Option<Tool>,
    },
    /// A quick question about the project, or about a page that belongs to none: the AI then
    /// gets that page's title and text only, and `folder` isn't used. A general one has
    /// `NO_PROJECT` for a page: the AI gets the question alone.
    Question {
        page_id: String,
        folder: String,
        question: String,
        prefer: Option<Tool>,
        /// Framing: the AI gives its opinion on an idea and asks its questions, no step yet.
        framing: bool,
        /// Joined pictures, by their names (`task_images`).
        pictures: Vec<String>,
    },
    /// Find who should do what the person asks for: a team, or several that follow each other
    /// (`ai_sort`).
    Sort {
        page_id: String,
        wish: super::ai_sort::Wish,
        prefer: Option<Tool>,
    },
}

/// The last quick question of a project and its answer (or why there is none).
#[derive(Clone)]
pub struct QuickAnswer {
    pub question: String,
    pub answer: Result<String, String>,
    /// Who answered ("Claude Code", "Codex").
    pub by: String,
    /// How many tasks the answer proposed (`SavedExchange::proposal` has them).
    pub steps: usize,
    /// The AI's conversation, to carry it on (shown in the right-hand panel).
    pub resume: Option<crate::sync::Resume>,
    /// The AI that answered, to send replies to the same one.
    pub tool: Option<Tool>,
    /// The pictures joined to the question, by their names (`task_images`).
    pub pictures: Vec<String>,
    /// The exchanges before this one in the thread.
    pub earlier: Vec<Exchange>,
    /// Its conversation in the project's history (`chat_history`), empty until kept there.
    pub chat: String,
    /// The model the person chose for this conversation (its « IA » menu), sent with each
    /// reply; None: the AI's own default.
    pub model: Option<String>,
    /// The person switched « Recherche web » off for this conversation.
    pub no_web: bool,
    /// What the AI opened to give this answer.
    pub reads: Vec<Read>,
}

/// The AI and model the person chose for a project's next conversation, in its « IA » menu.
/// The default, no AI, is « Automatique »: the AI that worked on the project, else the first
/// one plugged in, on its default model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatAi {
    pub tool: Option<Tool>,
    /// None: the AI's default model.
    pub model: Option<String>,
}

/// One earlier exchange of a quick question's thread: question, answer, who answered, how many
/// steps it proposed, the question's pictures, what the AI opened.
pub type Exchange = (String, Result<String, String>, String, usize, Vec<String>, Vec<Read>);

fn req_key() -> egui::Id {
    egui::Id::unique("ai-fill-requests")
}

/// Ask for something from anywhere in the interface.
pub fn request(ctx: &egui::Context, r: AiReq) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<AiReq>>(req_key()).push(r));
}

/// What was asked for since the last call.
pub(super) fn take_requests(ctx: &egui::Context) -> Vec<AiReq> {
    ctx.data_mut(|d| d.remove_temp(req_key())).unwrap_or_default()
}

/// What came back for a question or a reply.
pub(super) struct Answered {
    pub answer: String,
    /// Who answered, as shown.
    pub by: String,
    /// The AI that answered; None when it isn't known, or for a model.
    pub tool: Option<Tool>,
    /// Its session, when there is one to carry on.
    pub resume: Option<crate::sync::Resume>,
    /// What it opened to answer, when its program tells it.
    pub reads: Vec<Read>,
}

impl From<crate::sync::QuestionReply> for Answered {
    fn from(r: crate::sync::QuestionReply) -> Self {
        Answered {
            answer: r.answer,
            by: r.tool.label().to_string(),
            tool: Some(r.tool),
            resume: r.resume,
            reads: r.reads,
        }
    }
}

/// A question or a reply on its way.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Asking {
    pub project: String,
    pub question: String,
    /// The pictures joined to it, by their names.
    pub pictures: Vec<String>,
    /// The conversation it is a reply in; empty for a first question.
    pub chat: String,
}

/// A question the AI is answering.
struct Sent {
    /// As the thread shows it.
    question: String,
    pictures: Vec<String>,
    /// Set to stop the AI.
    cancel: Arc<AtomicBool>,
    slot: AnswerSlot,
}

/// The files of `pictures`, for the AI. Err: one is gone, and the AI must not answer without it.
fn files_of(pictures: &[String]) -> Result<Vec<String>, String> {
    let images = crate::project::StepImages::of(pictures.to_vec());
    let files = crate::task_images::paths(&crate::task_images::dir(), &images);
    if files.len() < pictures.len() {
        return Err(crate::tr!(
            "une image jointe n'est plus sur cet ordinateur : pose à nouveau ta question avec l'image",
            "a joined picture is no longer on this computer: ask your question again with the picture"
        )
        .into());
    }
    Ok(files.iter().map(|p| p.display().to_string()).collect())
}

/// What `ask` answers, given the files of `pictures`; that the person stopped it, if they did.
pub(super) fn asked_with(
    pictures: &[String],
    cancel: &AtomicBool,
    ask: impl FnOnce(&[String]) -> Result<Answered, String>,
) -> Result<Answered, String> {
    let got = files_of(pictures).and_then(|files| ask(&files));
    match got {
        Err(_) if cancel.load(Ordering::Relaxed) => Err(crate::tr!(
            "tu as arrêté l'IA avant la fin",
            "you stopped the AI before the end"
        )
        .into()),
        got => got,
    }
}

/// A page filled by an AI, and who did it, once done.
type FillSlot = Slot<Result<(Fill, String), String>>;
/// A quick question: the answer, the AI that gave it and its conversation, once done.
type AnswerSlot = Slot<Result<Answered, String>>;
/// A plan of the maestro, its AI, model and cost given to each step, once done.
type PlanSlot = Slot<Result<Vec<crate::maestro::PlanStep>, String>>;

#[derive(Default)]
pub struct AiJobs {
    fills: HashMap<String, FillSlot>,
    /// Folders of just-created projects, waiting for their page (with when asked).
    pending: Vec<(String, Instant)>,
    tasks: HashMap<String, Slot<Result<Vec<String>, String>>>,
    /// Proposed steps per project, each ticked or not.
    pub proposals: HashMap<String, Vec<(String, bool)>>,
    /// The kept conversations changed outside a tick: written at the next one.
    chats_changed: bool,
    /// When the person last changed a proposal kept in them (a title, details being typed):
    /// written once they pause.
    typed: Option<Instant>,
    /// What the person asked for, being sorted into teams (`ai_sort`).
    pub(super) sorting: Vec<super::ai_sort::Sorting>,
    /// The features it split, per project, waiting for the person's choice.
    pub splits: HashMap<String, Vec<super::ai_sort::Proposal>>,
    /// Why no AI can split a task here (None: one can), refreshed at each tick for the tasks'
    /// menu.
    pub no_split: Option<String>,
    /// Plans being made by the maestro, per project: the steps and their difficulty, and the
    /// AIs plugged in when asked with their models (the person's first), to choose from.
    plannings: HashMap<String, PlanSlot>,
    /// The maestro's last plan per project, shown in the Objectif block until dismissed.
    pub plans: HashMap<String, Vec<crate::maestro::PlanStep>>,
    /// Questions and replies being answered, per project.
    questions: HashMap<String, Sent>,
    /// The last answer per project, shown in the question box until closed.
    pub answers: HashMap<String, QuickAnswer>,
    /// The AI and model chosen for each project's next conversation; none: automatic. Kept
    /// while Orchestra runs (a conversation keeps its own, `QuickAnswer::model`).
    pub chat_ai: HashMap<String, ChatAi>,
    /// The projects (`NO_PROJECT`: the general questions) whose next questions go without the
    /// web. Kept while Orchestra runs, like `chat_ai`.
    pub no_web: std::collections::HashSet<String>,
    /// The conversations kept on this computer, read at the first tick of a space (none
    /// until then).
    pub chats: Option<super::chat_history::Chats>,
    /// Replies being sent on a thread: the thread so far, kept until the AI's answer comes
    /// to be added to it.
    carried: HashMap<String, QuickAnswer>,
    /// The model chosen for each question or reply on its way (None: the AI's default), kept
    /// with the thread when the answer comes.
    asked_model: HashMap<String, Option<String>>,
    /// Projects whose reply being sent asks for the validated plan.
    plan_asked: std::collections::HashSet<String>,
    /// The settings' choice of who fills in and suggests steps, copied at each tick for the
    /// cards to say it (they can't reach the settings).
    pub text_model: TextModel,
    /// The service whose model fills in, and the one that suggests steps, when a model does
    /// (Settings › AI, `Settings::task_route`): the cards say who gets the summary.
    pub fill_via: Option<&'static str>,
    pub steps_via: Option<&'static str>,
}

/// The service whose model does `task`, when the settings give it a model (and one is set).
pub(super) fn model_via(s: &crate::model::Settings, task: AiTask) -> Option<&'static str> {
    let service = crate::sync::openai::Service::from_id(&s.text_model.service)?;
    s.task_route(task, None).1.then(|| service.label())
}

impl AiJobs {
    /// The question being answered for this project, if any.
    pub fn asking(&self, page_id: &str) -> Option<&str> {
        self.questions.get(page_id).map(|s| s.question.as_str())
    }
    /// Stops the AI answering for this project: its question comes back without an answer.
    pub fn stop(&self, page_id: &str) {
        if let Some(sent) = self.questions.get(page_id) {
            sent.cancel.store(true, Ordering::Relaxed);
        }
    }
    /// The questions and replies on their way.
    pub(super) fn askings(&self) -> Vec<Asking> {
        self.questions
            .iter()
            .map(|(project, sent)| Asking {
                project: project.clone(),
                question: sent.question.clone(),
                pictures: sent.pictures.clone(),
                chat: self
                    .carried
                    .get(project)
                    .map(|a| a.chat.clone())
                    .unwrap_or_default(),
            })
            .collect()
    }
    /// The person is changing what a kept conversation proposes.
    pub(super) fn chats_typed(&mut self) {
        self.typed = Some(Instant::now());
    }
    /// What the AI answered (or why it didn't) becomes the project's thread.
    fn receive(&mut self, page_id: String, a: QuickAnswer) {
        self.answers.insert(page_id, a);
    }
    /// Another space: no thread open.
    pub fn forget_answers(&mut self) {
        self.answers.clear();
    }
    pub fn filling(&self, page_id: &str) -> bool {
        self.fills.contains_key(page_id)
    }
    pub fn tasking(&self, page_id: &str) -> bool {
        self.tasks.contains_key(page_id)
    }
    pub fn cancel_task(&mut self, page_id: &str) {
        self.tasks.remove(page_id);
    }
    /// The maestro is making a plan for this project.
    pub fn planning(&self, page_id: &str) -> bool {
        self.plannings.contains_key(page_id)
    }
    /// Stop waiting for the plan: a late answer is dropped.
    pub fn cancel_plan(&mut self, page_id: &str) {
        self.plannings.remove(page_id);
    }
    /// An AI is filling a page, proposing steps or answering a question.
    pub fn any(&self) -> bool {
        !self.fills.is_empty()
            || !self.pending.is_empty()
            || !self.tasks.is_empty()
            || !self.plannings.is_empty()
            || !self.questions.is_empty()
            || self.sorting.iter().any(|j| j.is_asked())
    }
}

pub(super) fn spawn<T: Send + 'static>(
    ctx: &egui::Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Slot<T> {
    let slot: Slot<T> = Arc::default();
    let (s, c) = (slot.clone(), ctx.clone());
    std::thread::spawn(move || {
        let r = work();
        *s.lock_or_recover() = Some(r);
        c.request_repaint();
    });
    slot
}

/// What the dashboard holds of a project, for a model that can't ask for it: its title and
/// steps. The state of play is left out: filling in writes a new one.
fn known(title: &str, steps: &[crate::project::Step]) -> String {
    let mut out = title.trim().to_string();
    // The open ones first: a long list is cut short at the end.
    let (done, open): (Vec<_>, Vec<_>) = steps
        .iter()
        .partition(|s| s.status == crate::project::StepStatus::Done);
    for s in open.iter().chain(done.iter().rev()) {
        let mark = match s.status {
            crate::project::StepStatus::Done => "x",
            _ => " ",
        };
        out.push_str(&format!("\n- [{mark}] {}", s.title));
    }
    out
}

/// A question asked on `page_id` is about no project: a general one (`NO_PROJECT`), or one on
/// a page that is there and belongs to none, neither itself nor through a parent.
pub(super) fn outside_project(ws: &crate::model::Workspace, page_id: &str) -> bool {
    page_id == NO_PROJECT || ws.page(page_id).is_some() && ws.project_of(page_id).is_none()
}

/// The project whose history the AI of a question on `page_id` may search: its own, or the one
/// that holds the page.
fn history_project(ws: &crate::model::Workspace, page_id: &str) -> Option<String> {
    ws.project_of(page_id).map(|p| p.id.clone())
}

/// The answer to a question on `page_id`: its text and the tasks it proposes. Those of a general
/// question go to the project the person chooses; a page outside any has nowhere to put them,
/// its answer stays whole.
fn answer_parts(ws: &crate::model::Workspace, page_id: &str, answer: &str) -> (String, Vec<Proposed>) {
    if page_id != NO_PROJECT && outside_project(ws, page_id) {
        return (answer.trim().to_string(), vec![]);
    }
    crate::sync::proposed::split(answer)
}

/// The names of the teams a task proposed can go to.
pub(super) fn team_names(ws: &crate::model::Workspace) -> Vec<String> {
    ws.teams.iter().map(|t| t.name.clone()).collect()
}

/// Add `steps` to a project's proposals (ticked), less those already proposed or already in
/// the project (`existing`, same title whatever the case); how many were added.
pub(super) fn merge_proposals(proposals: &mut Vec<(String, bool)>, existing: &[String], steps: Vec<String>) -> usize {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let mut n = 0;
    for s in steps {
        if existing.iter().any(|e| same(e, &s)) || proposals.iter().any(|(p, _)| same(p, &s)) {
            continue;
        }
        proposals.push((s, true));
        n += 1;
    }
    n
}

/// Write an AI's fill into a project: status, state of play, outside view. Steps untouched.
pub fn apply_fill(pr: &mut crate::project::Project, f: &Fill, by: &str) {
    if let Some(st) = f.status {
        pr.status = st;
    }
    if !f.done.is_empty() || !f.doing.is_empty() || !f.blockers.is_empty() || !f.notes.is_empty() {
        pr.set_summary(
            &crate::project::summary_from_parts(&f.done, &f.doing, &f.blockers, &f.notes),
            by,
        );
    }
    if !f.review.trim().is_empty() {
        pr.review = Some(crate::project::Review {
            text: crate::richtext::clean(&f.review, 2500),
            by: by.to_string(),
            at: crate::model::now_ms(),
        });
    }
    pr.touch();
}

/// Write a validated plan (Markdown) into a project's page, under a « Plan validé » heading;
/// an earlier plan (that heading and what follows up to the next heading 1) is replaced.
pub fn put_plan(page: &mut crate::model::Page, plan: &str, by: &str) {
    use crate::model::BlockKind;
    let title = crate::tr!("Plan validé", "Validated plan");
    // The first heading of a Markdown text is taken as the page's title: a throwaway one first.
    // The parser reads « ## » as a heading 1: the plan's headings go one level down, so that
    // they stay inside the section.
    let plan: String = plan
        .lines()
        .map(|l| match l.trim_start() {
            h if h.starts_with('#') => format!("###{}", h.trim_start_matches('#')),
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let md = format!("# _\n# {title}\n{}\n\n{plan}\n", crate::trf!("Par {by}", "By {by}"));
    let mut blocks = crate::store::page_from_markdown(&md, "_").blocks;
    blocks.retain(|b| !(b.kind == BlockKind::Paragraph && b.text.is_empty()));
    if let Some(start) = page
        .blocks
        .iter()
        .position(|b| b.kind == BlockKind::Heading1 && b.text.trim() == title)
    {
        let end = page.blocks[start + 1..]
            .iter()
            .position(|b| b.kind == BlockKind::Heading1)
            .map_or(page.blocks.len(), |i| start + 1 + i);
        let t = crate::model::now_ms();
        for b in page.blocks.drain(start..end) {
            page.deleted_blocks.insert(b.id, t);
        }
        for (i, b) in blocks.into_iter().enumerate() {
            page.blocks.insert(start + i, b);
        }
    } else {
        if page.blocks.len() == 1 && page.blocks[0].text.is_empty() && page.blocks[0].kind == BlockKind::Paragraph {
            page.blocks.clear();
        }
        page.blocks.extend(blocks);
    }
    page.touch();
}

impl NotesApp {
    fn write_plan(&mut self, page_id: &str, plan: &str, by: &str) {
        // What was typed until now is noted as the person's edit first.
        self.detect_changes();
        if let Some(p) = self.ws.page_mut(page_id) {
            // An AI writes the page: kept as it was and as it is (history.rs).
            let history = crate::history::dir();
            crate::history::record(&history, p, crate::history::By::Edit);
            put_plan(p, plan, by);
            crate::history::record_ai(&history, p, by);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// A message of the AI turned into a task, a decision or a page of its project, by the
    /// person's click under it; a short line says what was made.
    fn apply_chat_action(&mut self, a: super::chat_actions::Action) {
        use super::chat_actions::{self, Kind};
        let author = self.my_name();
        // What the conversation gave, once it is made.
        let mut gave: Option<Box<dyn FnOnce(&mut super::chat_history::SavedChat)>> = None;
        let made = match a.kind {
            Kind::Task => self
                .ws
                .page_mut(&a.project)
                .and_then(|p| p.project.as_mut())
                .and_then(|pr| {
                    let title = chat_actions::add_task(pr, &a.text)?;
                    let id = pr.steps.last().map(|s| s.id.clone());
                    gave = Some(Box::new(move |c| c.tasks.extend(id)));
                    Some(title)
                })
                .map(|title| crate::trf!("Tâche ajoutée : « {} »", "Task added: « {} »", title)),
            Kind::Decision => self
                .ws
                .page_mut(&a.project)
                .and_then(|p| p.project.as_mut())
                .and_then(|pr| chat_actions::add_decision(pr, &a.text, &author, &a.by).then_some(()))
                .map(|_| {
                    gave = Some(Box::new(|c| c.decisions += 1));
                    crate::tr!("Décision notée dans le projet.", "Decision noted in the project.").to_string()
                }),
            Kind::Page => chat_actions::add_page(&mut self.ws, &a.project, &a.text, &a.by)
                .map(|(_, title)| {
                    gave = Some(Box::new(|c| c.pages += 1));
                    crate::trf!("Page créée dans le projet : « {} »", "Page created in the project: « {} »", title)
                }),
        };
        if let Some(gave) = gave
            && let Some(c) = self.chats().get_mut(&a.chat)
        {
            gave(c);
            self.ai.chats_changed = true;
        }
        match made {
            Some(m) => {
                self.dirty_since.get_or_insert_with(Instant::now);
                self.ack(m);
            }
            None => self.fail(crate::tr!(
                "Ce message n'a rien pu donner : il est vide ou le projet n'existe plus.",
                "Nothing could be made of this message: it is empty or the project is gone."
            )),
        }
    }

    fn known_of(&self, page_id: &str) -> String {
        self.ws
            .page(page_id)
            .and_then(|p| p.project.as_ref().map(|pr| known(&p.title, &pr.steps)))
            .unwrap_or_default()
    }

    /// The conversations kept on this computer; read from the space's file the first time,
    /// when each project's latest comes back as its open thread.
    pub(super) fn chats(&mut self) -> &mut super::chat_history::Chats {
        if self.ai.chats.is_none() {
            let mut chats = super::chat_history::path()
                .map(|p| super::chat_history::Chats::load(&p))
                .unwrap_or_default();
            // The ones the panel kept apart, for the projects without code.
            let (joined, unreadable) = super::side_chat::former_dir()
                .map(|dir| super::side_chat::join_former(&dir, &mut chats))
                .unwrap_or_default();
            self.ai.chats_changed |= joined;
            for path in unreadable {
                let path = path.display();
                self.fail(crate::trf!(
                    "Une ancienne conversation est illisible, son fichier est laissé tel quel : {path}",
                    "A former conversation can't be read, its file is left as it is: {path}"
                ));
            }
            for c in chats.latest() {
                if self.ws.page(&c.project).is_some()
                    && !self.ai.answers.contains_key(&c.project)
                    && let Some(a) = c.to_answer()
                {
                    self.ai.answers.insert(c.project.clone(), a);
                }
            }
            self.ai.chats = Some(chats);
        }
        self.ai.chats.get_or_insert_default()
    }

    /// Writes what was typed in a proposal a moment ago: this space is about to be left.
    pub(super) fn flush_chats(&mut self) {
        if self.ai.typed.is_some() {
            self.save_chats();
        }
    }

    pub(super) fn save_chats(&mut self) {
        self.ai.typed = None;
        let Some(path) = super::chat_history::path() else {
            return;
        };
        if let Err(e) = self.chats().save(&path) {
            eprintln!("orchestra: conversations not saved ({e})");
        }
    }

    /// Write project `pid`'s thread in its history, with what its last answer proposes, and save
    /// it; the conversation's id.
    fn keep_chat(&mut self, pid: &str, a: &QuickAnswer, proposal: Proposal) -> String {
        let chats = self.chats();
        let id = chats.record(pid, a, crate::model::now_ms());
        if let Some(e) = chats.get_mut(&id).and_then(|c| c.exchanges.last_mut()) {
            e.proposal = proposal;
        }
        self.save_chats();
        id
    }

    /// Keeps `question`, asked about project `pid` outside its conversations, and its answer `r`
    /// as a conversation of its own; its id.
    pub(super) fn keep_quick(&mut self, pid: &str, question: &str, r: crate::sync::QuestionReply) -> String {
        let r = Answered::from(r);
        let (answer, steps) = answer_parts(&self.ws, pid, &r.answer);
        let proposal = Proposal::of(steps, &self.ws.teams);
        let a = QuickAnswer {
            question: question.into(),
            answer: Ok(answer),
            by: r.by,
            steps: proposal.tasks.len(),
            resume: r.resume,
            tool: r.tool,
            pictures: vec![],
            earlier: vec![],
            chat: String::new(),
            model: None,
            no_web: self.ai.no_web.contains(pid),
            reads: r.reads,
        };
        self.keep_chat(pid, &a, proposal)
    }

    /// `ai` answers from now on: in conversation `chat` (its model only, its AI stays), and in
    /// the next ones of project (or page) `pid`, until changed. `chat` empty: the next ones.
    pub(super) fn set_chat_ai(&mut self, pid: &str, chat: &str, ai: ChatAi) {
        if !chat.is_empty() {
            if let Some(c) = self.chats().get_mut(chat) {
                c.model = ai.model.clone().unwrap_or_default();
                self.save_chats();
            }
            if let Some(a) = self.ai.answers.get_mut(pid).filter(|a| a.chat == chat) {
                a.model.clone_from(&ai.model);
            }
        }
        if ai == ChatAi::default() {
            self.ai.chat_ai.remove(pid);
        } else {
            self.ai.chat_ai.insert(pid.to_string(), ai);
        }
    }

    /// « Recherche web » is `on` from now on: in conversation `chat` and in the next ones of
    /// project `pid`. `chat` empty: the next ones.
    pub(super) fn set_web(&mut self, pid: &str, chat: &str, on: bool) {
        if !chat.is_empty() {
            if let Some(c) = self.chats().get_mut(chat) {
                c.no_web = !on;
                self.save_chats();
            }
            if let Some(a) = self.ai.answers.get_mut(pid).filter(|a| a.chat == chat) {
                a.no_web = !on;
            }
        }
        if on {
            self.ai.no_web.remove(pid);
        } else {
            self.ai.no_web.insert(pid.to_string());
        }
    }

    /// Take conversation `id` up again as project `pid`'s thread (not while the AI answers).
    pub(super) fn resume_chat(&mut self, pid: &str, id: &str) {
        if self.ai.asking(pid).is_some() {
            return;
        }
        if let Some(a) = self.chats().get(id).and_then(|c| c.to_answer()) {
            self.ai.answers.insert(pid.to_string(), a);
            self.thread_draft.clear();
        }
    }

    /// Forget conversation `id`; the thread shown and its pictures leave with it.
    pub(super) fn forget_chat(&mut self, pid: &str, id: &str) {
        let before = self.chats().pictures();
        self.chats().remove(id);
        self.save_chats();
        let mut kept = self.chats().pictures();
        kept.extend(crate::task_images::in_use(&self.ws));
        crate::task_images::remove(&crate::task_images::dir(), before.difference(&kept));
        if self.ai.answers.get(pid).is_some_and(|a| a.chat == id) {
            self.ai.answers.remove(pid);
        }
    }

    pub(super) fn ai_tick(&mut self, ctx: &egui::Context) {
        // The kept conversations, and each project's latest, from the first tick on.
        self.chats();
        let pause = std::time::Duration::from_secs(1);
        let typed = self.ai.typed.map(|t| t.elapsed());
        if std::mem::take(&mut self.ai.chats_changed) || typed.is_some_and(|t| t >= pause) {
            self.save_chats();
        } else if typed.is_some() {
            ctx.request_repaint_after(pause);
        }
        self.ai.text_model.clone_from(&self.ws.settings.text_model);
        self.ai.fill_via = model_via(&self.ws.settings, AiTask::Fill);
        self.ai.steps_via = model_via(&self.ws.settings, AiTask::Steps);
        self.ai.no_split = self.no_split();
        for r in take_requests(ctx) {
            match r {
                AiReq::Fill {
                    page_id,
                    folder,
                    prefer,
                } => self.start_fill(ctx, page_id, folder, prefer),
                AiReq::Sort {
                    page_id,
                    wish,
                    prefer,
                } => self.start_sort(ctx, page_id, wish, prefer),
                AiReq::FillFolder { folder } => self.ai.pending.push((folder, Instant::now())),
                AiReq::Tasks {
                    page_id,
                    folder,
                    existing,
                    prefer,
                    text,
                    images,
                } => {
                    if self.ai.tasks.contains_key(&page_id) {
                        continue;
                    }
                    let choice = self.ws.settings.text_model.clone();
                    // Who suggests steps (Settings › AI). Splitting a text is also a small
                    // task: the agent chosen for those goes first, the model then isn't made.
                    let s = &self.ws.settings;
                    let (prefer, use_model) = if text.is_some() {
                        s.split_route(prefer)
                    } else {
                        s.task_route(AiTask::Steps, prefer)
                    };
                    let known = self.known_of(&page_id);
                    let slot = spawn(ctx, move || {
                        // Made here: reading its key may take a moment.
                        let model = if use_model { OpenAi::chosen(&choice) } else { None };
                        let model = model.as_ref();
                        match text {
                            Some(t) => crate::sync::text_to_tasks(
                                &folder,
                                &t,
                                &images,
                                prefer,
                                model,
                            ),
                            None => {
                                crate::sync::ask_tasks(&folder, &existing, prefer, model, &known)
                            }
                        }
                    });
                    self.ai.tasks.insert(page_id, slot);
                }
                AiReq::Plan {
                    page_id,
                    folder,
                    goal,
                    existing,
                    prefer,
                } => {
                    if self.ai.plannings.contains_key(&page_id) || goal.trim().is_empty() {
                        continue;
                    }
                    let choice = self.ws.settings.text_model.clone();
                    // Planning is the same work as proposing steps: the same AI does it.
                    let (prefer, use_model) = self.ws.settings.task_route(AiTask::Steps, prefer);
                    let known = self.known_of(&page_id);
                    let agents = self.plan_agents(&page_id);
                    // What the calibration and the real sessions measured, to choose from.
                    let track =
                        crate::calib::Track::new(&self.ws.calibration, &self.ws.step_results);
                    let slot = spawn(ctx, move || {
                        let model = if use_model { OpenAi::chosen(&choice) } else { None };
                        let steps = crate::sync::ask_plan(
                            &folder,
                            &goal,
                            &existing,
                            prefer,
                            model.as_ref(),
                            &known,
                        )?;
                        // Read here: the model lists come from files of each AI.
                        let lists: Vec<_> = agents
                            .into_iter()
                            .map(|a| (a, crate::catalog::available(a)))
                            .collect();
                        Ok(crate::maestro::assign(steps, &lists, &track))
                    });
                    self.ai.plans.remove(&page_id);
                    self.ai.plannings.insert(page_id, slot);
                }
                AiReq::Question {
                    page_id,
                    folder,
                    question,
                    prefer,
                    framing,
                    pictures,
                } => {
                    if self.ai.questions.contains_key(&page_id) || question.trim().is_empty() {
                        continue;
                    }
                    let (text, joined) = (question.clone(), pictures.clone());
                    let cancel = Arc::new(AtomicBool::new(false));
                    let stop = cancel.clone();
                    let code = self.code_forced(&page_id);
                    // What only the dashboard knows (state of play, steps, decisions, pages;
                    // outside a project, the page itself), sent with the first question; the
                    // replies go on the same session.
                    let general = page_id == NO_PROJECT;
                    let outside = outside_project(&self.ws, &page_id);
                    let context = if outside {
                        super::chat_context::page_context(&self.ws, &page_id)
                    } else {
                        super::chat_context::context(&self.ws, &page_id)
                    };
                    // The AI and model chosen in the conversation's « IA » menu, if any.
                    let chosen = self.ai.chat_ai.get(&page_id).cloned().unwrap_or_default();
                    let model = chosen.tool.and(chosen.model.clone());
                    let pick = model.clone();
                    let web = !self.ai.no_web.contains(&page_id);
                    let history = history_project(&self.ws, &page_id);
                    let teams = team_names(&self.ws);
                    let slot = spawn(ctx, move || {
                        asked_with(&joined, &stop, |images| {
                            let q = Question {
                                prefer,
                                chosen: chosen.tool.map(|t| (t, pick.as_deref())),
                                framing,
                                images,
                                web,
                                history: history.as_deref(),
                                teams: &teams,
                                ..Question::new(&text, &stop)
                            };
                            let got = if general {
                                crate::sync::page::ask_general("", &q)
                            } else if outside {
                                crate::sync::page::ask(&context, &q)
                            } else {
                                crate::sync::ask_question(&folder, code, &context, &q)
                            };
                            got.map(Answered::from)
                        })
                    });
                    self.ai.asked_model.insert(page_id.clone(), model);
                    self.ai.answers.remove(&page_id);
                    let sent = Sent {
                        question,
                        pictures,
                        cancel,
                        slot,
                    };
                    self.ai.questions.insert(page_id, sent);
                }
            }
        }
        // Answers turned into a task, a decision or a page from the thread.
        for a in super::chat_actions::take(ctx) {
            self.apply_chat_action(a);
        }
        // Replies typed under a thread: sent on the same conversation.
        let replies: Vec<super::side::ThreadReply> = ctx
            .data_mut(|d| d.remove_temp::<Vec<super::side::ThreadReply>>(super::side::reply_key()))
            .unwrap_or_default();
        for r in replies {
            if self.ai.questions.contains_key(&r.project) || r.text.trim().is_empty() {
                continue;
            }
            let Some(prev) = self.ai.answers.get(&r.project).cloned() else {
                continue;
            };
            let (text, joined) = (r.text.clone(), r.pictures.clone());
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let model = prev.model.clone();
            let asked_model = model.clone();
            // The conversation of a page outside any project never gets the web.
            let history = history_project(&self.ws, &r.project);
            let web = !prev.no_web && (r.project == NO_PROJECT || history.is_some());
            // Nor proposes any task.
            let proposes = r.project == NO_PROJECT || history.is_some();
            let teams = if proposes { team_names(&self.ws) } else { vec![] };
            let slot = match (prev.resume.clone(), prev.tool) {
                (Some(resume), Some(tool)) => Some(spawn(ctx, move || {
                    asked_with(&joined, &stop, |images| {
                        let q = Question {
                            chosen: Some((tool, model.as_deref())),
                            images,
                            web,
                            history: history.as_deref(),
                            teams: &teams,
                            ..Question::new(&text, &stop)
                        };
                        crate::sync::ask_followup(&resume, tool, &q).map(Answered::from)
                    })
                })),
                // No session to carry on: the exchange so far goes with the message.
                _ => self.answer_from_thread(ctx, &r.project, &prev, text, joined, stop),
            };
            let Some(slot) = slot else {
                self.fail(crate::tr!(
                    "Cette conversation ne peut pas être poursuivie ici.",
                    "This conversation can't be carried on here."
                ));
                continue;
            };
            self.ai.asked_model.insert(r.project.clone(), asked_model);
            self.ai.carried.insert(r.project.clone(), prev);
            // The plan's long request shows in the thread as a short line.
            let shown = if r.plan {
                self.ai.plan_asked.insert(r.project.clone());
                crate::tr!("Valider le plan", "Validate the plan").to_string()
            } else {
                r.text
            };
            let sent = Sent {
                question: shown,
                pictures: r.pictures,
                cancel,
                slot,
            };
            self.ai.questions.insert(r.project, sent);
        }
        // Answered quick questions.
        let done: Vec<String> = self
            .ai
            .questions
            .iter()
            .filter(|(_, s)| s.slot.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let Sent {
                question,
                pictures,
                slot,
                ..
            } = self.ai.questions.remove(&id).unwrap();
            let res = slot.lock_or_recover().take().unwrap();
            let carried = self.ai.carried.remove(&id);
            let by = res.as_ref().map(|r| r.by.clone()).unwrap_or_default();
            let tool = res
                .as_ref()
                .ok()
                .and_then(|r| r.tool)
                .or_else(|| carried.as_ref().and_then(|c| c.tool));
            let plan_asked = self.ai.plan_asked.remove(&id);
            let (answer, steps, resume, reads) = match res {
                Ok(r) => {
                    // The tasks it proposes wait under it for the person's choice: none is added
                    // to the project by itself.
                    let (text, steps) = answer_parts(&self.ws, &id, &r.answer);
                    // The validated plan goes into the project's notes, out of the thread.
                    let text = if plan_asked {
                        let (rest, plan) = crate::sync::split_answer_plan(&text);
                        match plan {
                            Some(p) => {
                                self.write_plan(&id, &p, &r.by);
                                let done = crate::tr!(
                                    "Plan écrit dans les notes du projet.",
                                    "Plan written into the project's notes."
                                );
                                if rest.is_empty() { done.to_string() } else { format!("{rest}\n\n{done}") }
                            }
                            None => format!(
                                "{rest}\n\n{}",
                                crate::tr!(
                                    "L'IA n'a pas écrit de plan : réessayez « Valider le plan ».",
                                    "The AI wrote no plan: try « Validate the plan » again."
                                )
                            ),
                        }
                    } else {
                        text
                    };
                    (Ok(text), steps, r.resume, r.reads)
                }
                // A reply that failed keeps the conversation it was sent on.
                Err(e) => (
                    Err(e),
                    vec![],
                    carried.as_ref().and_then(|c| c.resume.clone()),
                    vec![],
                ),
            };
            let no_web = match &carried {
                Some(c) => c.no_web,
                None => self.ai.no_web.contains(&id),
            };
            // The thread so far, then this exchange.
            let chat = carried.as_ref().map(|c| c.chat.clone()).unwrap_or_default();
            let earlier: Vec<Exchange> = carried
                .map(|mut c| {
                    let mut e = std::mem::take(&mut c.earlier);
                    e.push((c.question, c.answer, c.by, c.steps, c.pictures, c.reads));
                    e
                })
                .unwrap_or_default();
            let proposal = Proposal::of(steps, &self.ws.teams);
            let model = self.ai.asked_model.remove(&id).flatten();
            let mut a = QuickAnswer {
                question,
                answer,
                by,
                steps: proposal.tasks.len(),
                resume,
                tool,
                pictures,
                earlier,
                chat,
                model,
                no_web,
                reads,
            };
            a.chat = self.keep_chat(&id, &a, proposal);
            self.ai.receive(id, a);
        }
        // Just-created projects: their page appears a frame later.
        let pending = std::mem::take(&mut self.ai.pending);
        for (folder, at) in pending {
            let dir = crate::project::normalize_folder(&folder);
            let found = self
                .ws
                .projects()
                .into_iter()
                .find(|p| {
                    p.project
                        .as_ref()
                        .is_some_and(|pr| crate::project::normalize_folder(&pr.folder) == dir)
                })
                .map(|p| p.id.clone());
            match found {
                Some(id) => self.start_fill(ctx, id, folder, None),
                None if at.elapsed().as_secs() < 10 => self.ai.pending.push((folder, at)),
                None => {}
            }
        }
        // Finished fills.
        let done: Vec<String> = self
            .ai
            .fills
            .iter()
            .filter(|(_, s)| s.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let res = self
                .ai
                .fills
                .remove(&id)
                .unwrap()
                .lock_or_recover()
                .take()
                .unwrap();
            match res {
                Ok((f, by)) => {
                    if let Some(pr) = self.ws.page_mut(&id).and_then(|p| p.project.as_mut()) {
                        apply_fill(pr, &f, &by);
                    }
                    self.detect_changes();
                    self.info(crate::trf!(
                        "{} a rempli le projet.",
                        "{} filled in the project.",
                        by
                    ));
                }
                Err(e) => self.fail_on(&id, crate::trf!(
                    "Remplissage par l'IA impossible : {e}",
                    "The AI couldn't fill in the project: {e}"
                )),
            }
        }
        // Finished task proposals.
        let done: Vec<String> = self
            .ai
            .tasks
            .iter()
            .filter(|(_, s)| s.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let res = self
                .ai
                .tasks
                .remove(&id)
                .unwrap()
                .lock_or_recover()
                .take()
                .unwrap();
            match res {
                Ok(list) => {
                    self.ai
                        .proposals
                        .insert(id, list.into_iter().map(|t| (t, true)).collect());
                }
                Err(e) => self.fail_on(&id, crate::trf!(
                    "Pas de tâches proposées : {e}",
                    "No task proposed: {e}"
                )),
            }
        }
        // Finished plans.
        let done: Vec<String> = self
            .ai
            .plannings
            .iter()
            .filter(|(_, s)| s.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let res = self
                .ai
                .plannings
                .remove(&id)
                .unwrap()
                .lock_or_recover()
                .take()
                .unwrap();
            match res {
                Ok(plan) => {
                    self.ai.plans.insert(id, plan);
                }
                Err(e) => self.fail_on(&id, crate::trf!(
                    "Pas de plan proposé : {e}",
                    "No plan proposed: {e}"
                )),
            }
        }
        self.sort_tick(ctx);
        if self.ai.any() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn start_fill(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        folder: String,
        prefer: Option<Tool>,
    ) {
        if self.ai.fills.contains_key(&page_id)
            || folder.trim().is_empty()
            || !crate::project::normalize_folder(&folder).is_dir()
        {
            return;
        }
        let f = crate::project::normalize_folder(&folder)
            .display()
            .to_string();
        let code = self.code_forced(&page_id);
        let choice = self.ws.settings.text_model.clone();
        let (prefer, use_model) = self.ws.settings.task_route(AiTask::Fill, prefer);
        let known = self.known_of(&page_id);
        let slot = spawn(ctx, move || {
            let model = if use_model {
                OpenAi::chosen(&choice)
            } else {
                None
            };
            crate::sync::ask_fill(&f, code, prefer, model.as_ref(), &known)
        });
        self.ai.fills.insert(page_id, slot);
    }

    /// The AIs a plan's steps may go to: those plugged in here that can work alone and that
    /// the space allows, the project's own AI (« Réglages de lancement ») first.
    fn plan_agents(&self, page_id: &str) -> Vec<crate::auto::Agent> {
        use crate::auto::Agent;
        let plugged = self.ais.plugged();
        let space = crate::space::current();
        let mut agents: Vec<Agent> = Agent::ALL
            .into_iter()
            .filter(|a| plugged.contains(&a.ai()) && a.ready() && space.may_run(a.ai().key()))
            .collect();
        let own = self
            .ws
            .page(page_id)
            .and_then(|p| p.project.as_ref())
            .and_then(|pr| pr.launch.as_ref())
            .and_then(|l| l.agent);
        if let Some(i) = own.and_then(|a| agents.iter().position(|x| *x == a)) {
            let a = agents.remove(i);
            agents.insert(0, a);
        }
        agents
    }

    /// The code / non-code kind the person forced on this project, if any.
    pub(super) fn code_forced(&self, page_id: &str) -> Option<bool> {
        self.ws
            .page(page_id)
            .and_then(|p| p.project.as_ref())
            .and_then(|pr| pr.code)
    }
}

#[cfg(test)]
mod tests {
    use super::{Answered, AtomicBool, Ordering, asked_with};

    #[test]
    fn stopping_reaches_the_ai_and_is_said_unless_the_answer_came() {
        let mut jobs = super::AiJobs::default();
        let sent = super::Sent {
            question: "Un ?".into(),
            pictures: vec![],
            cancel: Default::default(),
            slot: Default::default(),
        };
        let cancel = sent.cancel.clone();
        jobs.questions.insert("p".into(), sent);
        jobs.stop("autre");
        assert!(!cancel.load(Ordering::Relaxed));
        jobs.stop("p");
        assert!(cancel.load(Ordering::Relaxed));

        let failed = |cancel: &AtomicBool| asked_with(&[], cancel, |_| Err("panne".into()));
        assert_eq!(failed(&AtomicBool::new(false)).err().unwrap(), "panne");
        let said = failed(&cancel).err().unwrap();
        assert!(said.contains("tu as arrêté l'IA"), "{said}");
        let came = asked_with(&[], &cancel, |_| {
            Ok(Answered {
                answer: "Oui.".into(),
                by: String::new(),
                tool: None,
                resume: None,
                reads: vec![],
            })
        });
        assert_eq!(came.ok().unwrap().answer, "Oui.");
    }

    #[test]
    fn a_question_never_goes_without_a_picture_that_is_gone() {
        crate::store::test_data_dir();
        let gone = [format!("{}.png", "0".repeat(32))];
        let got = asked_with(&gone, &AtomicBool::new(false), |_| panic!("asked"));
        assert!(got.err().unwrap().contains("n'est plus sur cet ordinateur"));
    }

    #[test]
    fn cancelling_task_proposals_discards_a_late_result() {
        let mut jobs = super::AiJobs::default();
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        jobs.tasks.insert("project".into(), slot.clone());
        assert!(jobs.tasking("project"));

        jobs.cancel_task("project");
        *slot.lock().unwrap() = Some(Ok(vec!["A task".into()]));
        assert!(!jobs.tasking("project"));
        assert!(!jobs.proposals.contains_key("project"));
    }

    #[test]
    fn a_validated_plan_is_written_once_and_replaced_by_the_next() {
        let mut page = crate::store::page_from_markdown("# Projet\nIntro\n\n# Autre\nFin", "P");
        super::put_plan(&mut page, "## Objectif\n- A\n## Périmètre\n- B", "Claude Code");
        let titles = |p: &crate::model::Page| p.blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>();
        let n = page.blocks.len();
        assert!(titles(&page).iter().any(|t| t == "Objectif" || t == "A"));
        super::put_plan(&mut page, "## Objectif\n- A2", "Codex");
        let t = titles(&page);
        assert!(t.iter().any(|x| x == "A2") && !t.iter().any(|x| x == "A"), "{t:?}");
        assert!(t.iter().any(|x| x == "Autre") && t.iter().any(|x| x == "Intro"));
        assert_eq!(t.iter().filter(|x| x.starts_with("Plan") || x.starts_with("Validated")).count(), 1);
        assert!(page.blocks.len() < n);
    }

    #[test]
    fn a_page_outside_any_project_proposes_no_task() {
        let mut ws = crate::model::Workspace::default();
        let project = ws.create_project("Projet", "/tmp/x");
        let sub = ws.create_page("Sous-page", Some(project.clone()));
        let page = ws.create_page("Recettes", None);
        let under = ws.create_page("Tartes", Some(page.clone()));
        let outside = |id: &str| super::outside_project(&ws, id);
        assert!(outside(&page) && outside(&under) && outside(super::NO_PROJECT));
        assert!(!outside(&project) && !outside(&sub) && !outside("nope"));

        let answer = "Voici.\n```etapes\nTests : écrire le test\n```";
        for id in [&page, &under] {
            assert_eq!(super::answer_parts(&ws, id, answer), (answer.to_string(), vec![]));
        }
        // Those of a general question go to the project the person chooses.
        for id in [project.as_str(), &sub, super::NO_PROJECT] {
            let (text, tasks) = super::answer_parts(&ws, id, answer);
            assert_eq!((text.as_str(), tasks.len()), ("Voici.", 1));
        }
    }

    #[test]
    fn steps_of_an_answer_join_the_proposals_once() {
        let mut p = vec![("Tests : écrire le test du lecteur".to_string(), false)];
        let existing = ["Interface : ajouter un bouton".to_string()];
        let n = super::merge_proposals(
            &mut p,
            &existing,
            vec![
                "interface : ajouter un bouton".into(),
                "Tests : écrire le test du lecteur".into(),
                "Docs : décrire les sessions".into(),
            ],
        );
        assert_eq!(n, 1);
        assert_eq!(p.len(), 2);
        // The person's choice on an older proposal is kept; the new one comes ticked.
        assert!(!p[0].1);
        assert_eq!(p[1], ("Docs : décrire les sessions".to_string(), true));
    }
}
