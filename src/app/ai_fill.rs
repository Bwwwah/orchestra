//! The AI fills a project's cards (state of play, status, outside view) when the project is
//! added, or again on request; and it proposes steps only when asked: from the project, or
//! from a text the person pastes. Proposals wait for the person's choice.

use super::*;
use crate::model::{AiTask, TextModel};
use crate::sessions::Tool;
use crate::sync::Fill;
use crate::sync::openai::OpenAi;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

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
    /// gets that page's title and text only, and `folder` isn't used.
    Question {
        page_id: String,
        folder: String,
        question: String,
        prefer: Option<Tool>,
        /// Framing: the AI gives its opinion on an idea and asks its questions, no step yet.
        framing: bool,
    },
}

/// The last quick question of a project and its answer (or why there is none).
#[derive(Clone)]
pub struct QuickAnswer {
    pub question: String,
    pub answer: Result<String, String>,
    /// Who answered ("Claude Code", "Codex").
    pub by: String,
    /// How many steps the answer proposed (added to the Steps box's proposals).
    pub steps: usize,
    /// The AI's conversation, to carry it on (shown in the right-hand panel).
    pub resume: Option<crate::sync::Resume>,
    /// The AI that answered, to send replies to the same one.
    pub tool: Option<Tool>,
    /// The exchanges before this one in the thread (question, answer, who answered).
    pub earlier: Vec<Exchange>,
    /// Its conversation in the project's history (`chat_history`), empty until kept there.
    pub chat: String,
    /// The model the person chose for this conversation (its « IA » menu), sent with each
    /// reply; None: the AI's own default.
    pub model: Option<String>,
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

/// One earlier exchange of a quick question's thread: question, answer, who answered.
pub type Exchange = (String, Result<String, String>, String, usize);

fn req_key() -> egui::Id {
    egui::Id::unique("ai-fill-requests")
}

/// Ask for something from anywhere in the interface.
pub fn request(ctx: &egui::Context, r: AiReq) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<AiReq>>(req_key()).push(r));
}

/// A page filled by an AI, and who did it, once done.
type FillSlot = Slot<Result<(Fill, String), String>>;
/// A quick question: the answer, the AI that gave it and its conversation, once done.
type AnswerSlot = Slot<Result<crate::sync::QuestionReply, String>>;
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
    /// Plans being made by the maestro, per project: the steps and their difficulty, and the
    /// AIs plugged in when asked with their models (the person's first), to choose from.
    plannings: HashMap<String, PlanSlot>,
    /// The maestro's last plan per project, shown in the Objectif block until dismissed.
    pub plans: HashMap<String, Vec<crate::maestro::PlanStep>>,
    /// Quick questions being answered, per project (with the question).
    questions: HashMap<String, (String, AnswerSlot)>,
    /// The last answer per project, shown in the question box until closed.
    pub answers: HashMap<String, QuickAnswer>,
    /// Projects whose last answer came while their conversation wasn't on screen, until it is.
    /// Kept while Orchestra runs: the conversations read back from the disk count as read.
    unread: std::collections::HashSet<String>,
    /// The AI and model chosen for each project's next conversation; none: automatic. Kept
    /// while Orchestra runs (a conversation keeps its own, `QuickAnswer::model`).
    pub chat_ai: HashMap<String, ChatAi>,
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

/// Who does `task` in a few words, for the cards and the conversation: the agent or the model
/// chosen, else what automatic means here.
pub(super) fn task_who(s: &crate::model::Settings, task: AiTask) -> String {
    use crate::model::TaskAi;
    match s.task_ai(task) {
        TaskAi::Agent(t) => t.label().to_string(),
        TaskAi::Model => model_via(s, task).map(str::to_string).unwrap_or_else(|| {
            crate::tr!(
                "le modèle (à choisir dans Paramètres › Assistants)",
                "the model (to choose in Settings › Assistants)"
            )
            .into()
        }),
        TaskAi::Auto => model_via(s, task).map(str::to_string).unwrap_or_else(|| {
            crate::tr!("une IA de cet ordinateur", "an AI of this computer").into()
        }),
    }
}

impl AiJobs {
    /// The question being answered for this project, if any.
    pub fn asking(&self, page_id: &str) -> Option<&str> {
        self.questions.get(page_id).map(|(q, _)| q.as_str())
    }
    /// An answer of this project's conversation hasn't been on screen yet.
    pub fn has_unread(&self, page_id: &str) -> bool {
        self.unread.contains(page_id)
    }
    /// This project's conversation is on screen: nothing is unread any more.
    pub fn mark_read(&mut self, page_id: &str) {
        self.unread.remove(page_id);
    }
    /// What the AI answered (or why it didn't) becomes the project's thread. An answer is
    /// unread until the conversation is drawn; a failure isn't.
    fn receive(&mut self, page_id: String, a: QuickAnswer) {
        if a.answer.is_ok() {
            self.unread.insert(page_id.clone());
        }
        self.answers.insert(page_id, a);
    }
    /// Another space: no thread open, nothing unread.
    pub fn forget_answers(&mut self) {
        self.answers.clear();
        self.unread.clear();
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
    }
}

fn spawn<T: Send + 'static>(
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

/// Page `page_id` is there and belongs to no project, neither itself nor through a parent.
pub(super) fn outside_project(ws: &crate::model::Workspace, page_id: &str) -> bool {
    ws.page(page_id).is_some() && ws.project_of(page_id).is_none()
}

/// An answer's text and the steps it proposes; outside a project there is no Steps box to put
/// them in, the answer stays whole.
fn answer_parts(answer: &str, outside: bool) -> (String, Vec<String>) {
    if outside {
        return (answer.trim().to_string(), vec![]);
    }
    crate::sync::split_answer_steps(answer)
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
            crate::history::record(&history, p, crate::history::By::Ai);
            put_plan(p, plan, by);
            crate::history::record(&history, p, crate::history::By::Ai);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// A message of the AI turned into a task, a decision or a page of its project, by the
    /// person's click under it; a short line says what was made.
    fn apply_chat_action(&mut self, a: super::chat_actions::Action) {
        use super::chat_actions::{self, Kind};
        let author = self.my_name();
        let made = match a.kind {
            Kind::Task => self
                .ws
                .page_mut(&a.project)
                .and_then(|p| p.project.as_mut())
                .and_then(|pr| chat_actions::add_task(pr, &a.text))
                .map(|title| crate::trf!("Tâche ajoutée : « {} »", "Task added: « {} »", title)),
            Kind::Decision => self
                .ws
                .page_mut(&a.project)
                .and_then(|p| p.project.as_mut())
                .and_then(|pr| chat_actions::add_decision(pr, &a.text, &author, &a.by).then_some(()))
                .map(|_| crate::tr!("Décision notée dans le projet.", "Decision noted in the project.").to_string()),
            Kind::Page => chat_actions::add_page(&mut self.ws, &a.project, &a.text, &a.by)
                .map(|(_, title)| crate::trf!("Page créée dans le projet : « {} »", "Page created in the project: « {} »", title)),
        };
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

    /// Put steps an AI proposed in the project's Steps box, where they wait for the person's
    /// choice; how many were new.
    pub(super) fn propose_steps(&mut self, page_id: &str, steps: Vec<String>) -> usize {
        let existing: Vec<String> = self
            .ws
            .page(page_id)
            .and_then(|p| p.project.as_ref())
            .map(|pr| pr.steps.iter().map(|s| s.title.clone()).collect())
            .unwrap_or_default();
        let list = self.ai.proposals.entry(page_id.to_string()).or_default();
        let n = merge_proposals(list, &existing, steps);
        if list.is_empty() {
            self.ai.proposals.remove(page_id);
        }
        n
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
            let chats = super::chat_history::path()
                .map(|p| super::chat_history::Chats::load(&p))
                .unwrap_or_default();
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

    fn save_chats(&mut self) {
        let Some(path) = super::chat_history::path() else {
            return;
        };
        if let Err(e) = self.chats().save(&path) {
            eprintln!("orchestra: conversations not saved ({e})");
        }
    }

    /// Write project `pid`'s thread in its history, and save it; the conversation's id.
    pub(super) fn keep_chat(&mut self, pid: &str, a: &QuickAnswer) -> String {
        let id = self.chats().record(pid, a, crate::model::now_ms());
        self.save_chats();
        id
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

    /// Forget conversation `id`; the thread shown leaves with it.
    pub(super) fn forget_chat(&mut self, pid: &str, id: &str) {
        self.chats().remove(id);
        self.save_chats();
        if self.ai.answers.get(pid).is_some_and(|a| a.chat == id) {
            self.ai.answers.remove(pid);
        }
    }

    pub(super) fn ai_tick(&mut self, ctx: &egui::Context) {
        // The kept conversations, and each project's latest, from the first tick on.
        self.chats();
        self.ai.text_model.clone_from(&self.ws.settings.text_model);
        self.ai.fill_via = model_via(&self.ws.settings, AiTask::Fill);
        self.ai.steps_via = model_via(&self.ws.settings, AiTask::Steps);
        let reqs: Vec<AiReq> = ctx
            .data_mut(|d| d.remove_temp::<Vec<AiReq>>(req_key()))
            .unwrap_or_default();
        for r in reqs {
            match r {
                AiReq::Fill {
                    page_id,
                    folder,
                    prefer,
                } => self.start_fill(ctx, page_id, folder, prefer),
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
                    let (prefer, use_model) = s.task_route(AiTask::Steps, prefer);
                    let no_model =
                        !use_model || (text.is_some() && s.small_tasks_choice().is_some());
                    let split_prefer = s.small_tasks_agent(prefer);
                    let known = self.known_of(&page_id);
                    let slot = spawn(ctx, move || {
                        // Made here: reading its key may take a moment.
                        let model = if no_model { None } else { OpenAi::chosen(&choice) };
                        let model = model.as_ref();
                        match text {
                            Some(t) => crate::sync::text_to_tasks(
                                &folder,
                                &t,
                                &images,
                                split_prefer,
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
                } => {
                    if self.ai.questions.contains_key(&page_id) || question.trim().is_empty() {
                        continue;
                    }
                    let q = question.clone();
                    let code = self.code_forced(&page_id);
                    // What only the dashboard knows (state of play, steps, decisions, pages;
                    // outside a project, the page itself), sent with the first question; the
                    // replies go on the same session.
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
                    let slot = spawn(ctx, move || {
                        let ai = chosen.tool.map(|t| (t, pick.as_deref()));
                        if outside {
                            return crate::sync::page::ask(&context, &q, prefer, framing, ai);
                        }
                        crate::sync::ask_question(
                            &folder,
                            &q,
                            code,
                            prefer,
                            framing,
                            &context,
                            ai,
                        )
                    });
                    self.ai.asked_model.insert(page_id.clone(), model);
                    self.ai.answers.remove(&page_id);
                    self.ai.questions.insert(page_id, (question, slot));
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
            let (Some(resume), Some(tool)) = (prev.resume.clone(), prev.tool) else {
                self.fail(crate::tr!(
                    "Cette conversation ne peut pas être poursuivie ici.",
                    "This conversation can't be carried on here."
                ));
                continue;
            };
            let text = r.text.clone();
            let model = prev.model.clone();
            self.ai.asked_model.insert(r.project.clone(), model.clone());
            let slot = spawn(ctx, move || {
                crate::sync::ask_followup(&resume, tool, &text, model.as_deref())
            });
            self.ai.carried.insert(r.project.clone(), prev);
            // The plan's long request shows in the thread as a short line.
            let shown = if r.plan {
                self.ai.plan_asked.insert(r.project.clone());
                crate::tr!("Valider le plan", "Validate the plan").to_string()
            } else {
                r.text
            };
            self.ai.questions.insert(r.project, (shown, slot));
        }
        // Answered quick questions.
        let done: Vec<String> = self
            .ai
            .questions
            .iter()
            .filter(|(_, (_, s))| s.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let (question, slot) = self.ai.questions.remove(&id).unwrap();
            let res = slot.lock_or_recover().take().unwrap();
            let carried = self.ai.carried.remove(&id);
            let by = res
                .as_ref()
                .map(|r| r.tool.label().to_string())
                .unwrap_or_default();
            // Steps the answer proposes: to the Steps box, where they wait for the person's
            // choice like the other proposals (never added to the project by themselves).
            let tool = match &res {
                Ok(r) => Some(r.tool),
                Err(_) => carried.as_ref().and_then(|c| c.tool),
            };
            let plan_asked = self.ai.plan_asked.remove(&id);
            let (answer, steps, resume) = match res {
                Ok(r) => {
                    let (text, steps) = answer_parts(&r.answer, outside_project(&self.ws, &id));
                    // The validated plan goes into the project's notes, out of the thread.
                    let text = if plan_asked {
                        let (rest, plan) = crate::sync::split_answer_plan(&text);
                        match plan {
                            Some(p) => {
                                self.write_plan(&id, &p, &r.tool.label());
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
                    (Ok(text), steps, r.resume)
                }
                // A reply that failed keeps the conversation it was sent on.
                Err(e) => (
                    Err(e),
                    vec![],
                    carried.as_ref().and_then(|c| c.resume.clone()),
                ),
            };
            // The thread so far, then this exchange.
            let chat = carried.as_ref().map(|c| c.chat.clone()).unwrap_or_default();
            let earlier: Vec<Exchange> = carried
                .map(|mut c| {
                    let mut e = std::mem::take(&mut c.earlier);
                    e.push((c.question, c.answer, c.by, c.steps));
                    e
                })
                .unwrap_or_default();
            let n = self.propose_steps(&id, steps);
            let model = self.ai.asked_model.remove(&id).flatten();
            let mut a = QuickAnswer {
                question,
                answer,
                by,
                steps: n,
                resume,
                tool,
                earlier,
                chat,
                model,
            };
            a.chat = self.keep_chat(&id, &a);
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
                Err(e) => self.fail(crate::trf!(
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
                Err(e) => self.fail(crate::trf!(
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
                Err(e) => self.fail(crate::trf!(
                    "Pas de plan proposé : {e}",
                    "No plan proposed: {e}"
                )),
            }
        }
        if !self.ai.fills.is_empty()
            || !self.ai.plannings.is_empty()
            || !self.ai.tasks.is_empty()
            || !self.ai.pending.is_empty()
            || !self.ai.questions.is_empty()
        {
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
    fn an_answer_is_unread_until_shown_and_a_failure_is_not() {
        let answer = |failed: bool| {
            let exchange = super::super::chat_history::SavedExchange {
                question: "Et ensuite ?".into(),
                failed,
                ..Default::default()
            };
            super::super::chat_history::SavedChat {
                exchanges: vec![exchange],
                ..Default::default()
            }
            .to_answer()
            .unwrap()
        };
        let mut jobs = super::AiJobs::default();
        jobs.receive("p".into(), answer(true));
        assert!(jobs.answers.contains_key("p") && !jobs.has_unread("p"));
        jobs.receive("p".into(), answer(false));
        assert!(jobs.has_unread("p") && !jobs.has_unread("autre"));
        jobs.mark_read("p");
        assert!(jobs.answers.contains_key("p") && !jobs.has_unread("p"));
        // Another space starts with nothing unread.
        jobs.receive("p".into(), answer(false));
        jobs.forget_answers();
        assert!(jobs.answers.is_empty() && !jobs.has_unread("p"));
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
    fn a_page_outside_any_project_proposes_no_step() {
        let mut ws = crate::model::Workspace::default();
        let project = ws.create_project("Projet", "/tmp/x");
        let sub = ws.create_page("Sous-page", Some(project.clone()));
        let page = ws.create_page("Recettes", None);
        let under = ws.create_page("Tartes", Some(page.clone()));
        let outside = |id: &str| super::outside_project(&ws, id);
        assert!(outside(&page) && outside(&under));
        assert!(!outside(&project) && !outside(&sub) && !outside("nope"));

        let answer = "Voici.\n```etapes\nTests : écrire le test\n```";
        assert_eq!(super::answer_parts(answer, true), (answer.to_string(), vec![]));
        let (text, steps) = super::answer_parts(answer, false);
        assert_eq!((text.as_str(), steps.len()), ("Voici.", 1));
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
