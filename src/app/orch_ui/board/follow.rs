//! « Session en direct »: one autonomous session on a screen of its own,
//! opened by « Regarder » on its card (`Orch::watching`), with the column folded. The head
//! says what it is on and lets the person stop it; in the middle, the conversation read from
//! the AI's session file (each tool call on one line) and a field to write to the AI while it
//! works; on the right, its plan, the files it changed, its Craft previews and its copy;
//! under them, its terminal and its checks.

use super::*;
use crate::sessions::{PlanItem, PlanState, Turn, Who};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Around the screen.
const PAD: f32 = 24.0;
/// The right column.
const SIDE_W: f32 = 340.0;
/// Below this width, the right column goes behind a switch over the conversation.
const SIDE_MIN_W: f32 = 900.0;
/// Below this width, the head's buttons go under its title.
const HEAD_ONE_ROW_W: f32 = 760.0;
/// The terminal's part of the height, and its least height.
const DOCK_SHARE: f32 = 0.6;
const DOCK_MIN_H: f32 = 180.0;
/// The conversation's least height.
const TALK_MIN_H: f32 = 172.0;
/// The end of the session file read for the conversation and the plan.
const TAIL: u64 = 2 << 20;
/// The conversation's lines kept.
const TURNS_MAX: usize = 200;
/// The changed files listed, the others counted.
const FILES_MAX: usize = 12;
/// How often the changed files are read again.
const FILES_EVERY: Duration = Duration::from_secs(5);
/// The steps shown in place of a plan the AI didn't write.
const STEPS_MAX: usize = 8;
/// The composer's height, field and button.
const COMPOSER_H: f32 = 44.0;
/// Behind the terminal.
const TERM_BG: Color32 = Color32::from_rgb(20, 20, 20);

/// The tabs under the conversation.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Dock {
    #[default]
    Terminal,
    Tests,
}

/// What the middle shows when the window is too narrow for the right column.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Narrow {
    #[default]
    Talk,
    Side,
}

/// The checks of the session, for the « Tests » tab.
#[derive(Clone, Debug, Default, PartialEq)]
struct Checks {
    /// Running now: the commands, whether they wait for another Cargo, the steps checked.
    running: Option<(String, bool, Vec<String>)>,
    /// One row per step checked so far.
    rows: Vec<CheckRow>,
}

#[derive(Clone, Debug, PartialEq)]
struct CheckRow {
    title: String,
    /// Whether its first check passed (None: never checked, only failing now).
    first: Option<bool>,
    /// How many of its checks failed.
    failed: u32,
    /// The command failing now, if it does.
    failing: Option<String>,
}

/// What the screen shows besides the session's card, read before drawing.
struct Facts {
    /// The AI's session file, and how to read it (None: an AI whose file isn't read here).
    file: Option<(crate::sessions::Tool, PathBuf)>,
    worktree: String,
    branch: String,
    /// The commit the copy started from (empty: a folder without git).
    base: String,
    /// Writing to the AI now: Ok, else why not.
    write: Result<(), String>,
    /// The project's open steps, the session's own in progress: the plan when the AI wrote
    /// none.
    steps: Vec<PlanItem>,
    /// Its project, and the step it is on (None: none yet).
    project: String,
    on: Option<String>,
    checks: Checks,
    /// The active skills it doesn't read (`RunRecord::skills_unread`).
    skills_unread: Vec<String>,
    /// Those of the step it is on.
    skills: Vec<SkillRow>,
}

/// A skill of the step a session is on.
#[derive(Clone, Debug, PartialEq)]
struct SkillRow {
    name: String,
    /// Why it was chosen; may be empty.
    why: String,
    /// The AI really loaded it for this step (`skills::loads`).
    read: bool,
}

/// The skills `chosen` for the step `step`, and those the session `run` read for it, even if
/// they were taken off since.
fn skill_rows(
    chosen: &[crate::skills::assign::Chosen],
    loads: &[crate::skills::loads::Load],
    run: &str,
    step: &str,
) -> Vec<SkillRow> {
    let read: Vec<&str> = loads
        .iter()
        .filter(|l| l.run == run && l.step == step)
        .map(|l| l.skill.as_str())
        .collect();
    let mut rows: Vec<SkillRow> = chosen
        .iter()
        .map(|c| SkillRow {
            name: c.name.clone(),
            why: c.why.clone(),
            read: read.iter().any(|r| r.eq_ignore_ascii_case(&c.name)),
        })
        .collect();
    for r in read {
        if !rows.iter().any(|x| x.name.eq_ignore_ascii_case(r)) {
            rows.push(SkillRow { name: r.into(), why: String::new(), read: true });
        }
    }
    rows
}

/// The rows of the « Skills » card: each skill, and whether the AI loaded it.
fn skills_view(ui: &mut egui::Ui, rows: &[SkillRow]) {
    for r in rows {
        let (state, color) = if r.read {
            (crate::tr!("chargé", "loaded"), palette::DONE)
        } else {
            (crate::tr!("pas encore chargé", "not loaded yet"), palette::TEXT_FAINT)
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(&r.name)
                    .font(typo::text(typo::TEXT))
                    .color(palette::TEXT),
            );
            caption(ui, state, color);
        });
        if !r.why.is_empty() {
            caption(ui, &r.why, palette::TEXT_FAINT);
        }
    }
}

/// What a click on the screen asks for.
#[derive(Clone, Debug, PartialEq)]
enum Do {
    Board(Click),
    /// « Voir les changements »: the copy's diff, on its own screen (see `changes`).
    Changes,
    Send(String),
    OpenCopy,
    CopyTerminal,
    /// « Aperçu »: the project's app in a web view.
    Preview,
    /// One of the skills it doesn't read, by its name.
    Skill(String),
    /// « Voir la maquette »: the one chosen for this step of the Design team.
    Mockup(String),
}

/// The session file's AI, when Orchestra reads its conversation.
fn tool_of(a: Agent) -> Option<crate::sessions::Tool> {
    match a {
        Agent::ClaudeCode => Some(crate::sessions::Tool::ClaudeCode),
        Agent::Codex => Some(crate::sessions::Tool::Codex),
        Agent::OpenCode => Some(crate::sessions::Tool::OpenCode),
        _ => None,
    }
}

/// A commit's hash: what git can compare the copy with.
pub(super) fn safe_rev(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The conversation and the plan of `file`, read again only when it grew.
fn read_file(
    ctx: &egui::Context,
    tool: crate::sessions::Tool,
    file: &Path,
) -> Arc<(Vec<Turn>, Vec<PlanItem>)> {
    let len = crate::sessions::written(tool, file);
    let key = egui::Id::unique(("follow-file", file));
    type Cached = (u64, Arc<(Vec<Turn>, Vec<PlanItem>)>);
    if let Some((l, read)) = ctx.data(|d| d.get_temp::<Cached>(key))
        && l == len
    {
        return read;
    }
    let read = Arc::new((
        crate::sessions::transcript(tool, file, TAIL, TURNS_MAX),
        crate::sessions::plan(tool, file, TAIL),
    ));
    ctx.data_mut(|d| d.insert_temp(key, (len, read.clone())));
    read
}

/// The files the copy changed since `base`, read on a thread every few seconds. None until
/// the first reading, or without git.
#[derive(Default)]
struct FilesSlot {
    asked: Option<Instant>,
    files: Option<Vec<String>>,
}

fn changed_files(
    ctx: &egui::Context,
    run: &str,
    worktree: &str,
    base: &str,
) -> Option<Vec<String>> {
    let key = egui::Id::unique(("follow-files", run));
    let slot: Arc<Mutex<FilesSlot>> = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<FilesSlot>>>(key)
            .clone()
    });
    let mut s = slot.lock().ok()?;
    if s.asked.is_none_or(|t| t.elapsed() >= FILES_EVERY) {
        s.asked = Some(Instant::now());
        let (slot, ctx) = (slot.clone(), ctx.clone());
        let (wt, base) = (worktree.to_string(), base.to_string());
        std::thread::spawn(move || {
            let mut files = crate::auto::changed_since(&wt, &base);
            if let Some(f) = files.as_mut() {
                f.sort();
                f.dedup();
            }
            if let Ok(mut s) = slot.lock() {
                s.files = files;
            }
            ctx.request_repaint();
        });
    }
    s.files.clone()
}

/// A small caption.
pub(super) fn caption(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    ui.label(
        RichText::new(text)
            .font(typo::text(typo::CAPTION))
            .color(color),
    )
}

/// One line of the conversation.
fn turn_line(ui: &mut egui::Ui, turn: &Turn, agent: Agent, t: &Tone) {
    match turn.who {
        Who::User => {
            egui::Frame::new()
                .fill(palette::RAISED)
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    caption(ui, crate::tr!("À l'IA", "To the AI"), palette::TEXT_FAINT);
                    cut(ui, &turn.text, typo::text(13.0), palette::TEXT_SECOND, 4);
                });
        }
        Who::Agent => {
            ui.horizontal_top(|ui| {
                kit::member_chip(
                    ui,
                    &kit::Member {
                        name: agent.label(),
                        ai: Some(ai_color(agent)),
                    },
                    18.0,
                );
                let w = ui.available_width();
                ui.vertical(|ui| {
                    ui.set_max_width(w);
                    crate::app::rich::markdown(ui, &turn.text, 13.5, t);
                });
            });
        }
        Who::Tool => {
            // The arrow in the text's font: the code font has none.
            let mut job = egui::text::LayoutJob::default();
            job.append(
                "↳ ",
                0.0,
                egui::TextFormat::simple(typo::text(12.0), palette::TEXT_FAINT),
            );
            job.append(
                &turn.text,
                0.0,
                egui::TextFormat::simple(typo::code(11.5), palette::TEXT_FAINT),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let cut = g.elided;
            let r = ui.add(egui::Label::new(g).selectable(false));
            if cut {
                r.on_hover_text(&turn.text);
            }
        }
    }
}

/// The conversation and, under it, the field to write to the AI: what was sent, if anything.
/// `empty`: what to say while there is no line.
fn conversation(
    ui: &mut egui::Ui,
    turns: &[Turn],
    agent: Agent,
    empty: &str,
    draft: &mut String,
    write: &Result<(), String>,
) -> Option<String> {
    let t = tone(true);
    let room = (ui.available_height() - COMPOSER_H - 8.0).max(40.0);
    egui::ScrollArea::vertical()
        .id_salt("follow-talk")
        .max_height(room)
        .min_scrolled_height(room)
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if turns.is_empty() {
                words(ui, empty, typo::text(13.0), palette::TEXT_FAINT);
            }
            for turn in turns {
                turn_line(ui, turn, agent, &t);
            }
        });
    ui.add_space(8.0);
    let mut sent = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let can = write.is_ok();
        let hint = match write {
            Ok(()) => crate::tr!(
                "Écrire à l'IA sans arrêter la session… (Entrée pour envoyer)",
                "Write to the AI without stopping the session… (Enter to send)"
            )
            .to_string(),
            Err(why) => why.clone(),
        };
        let field_w = (ui.available_width() - 100.0).max(80.0);
        let field = ui.add_enabled(
            can,
            egui::TextEdit::singleline(draft)
                .hint_text(faces::hint(ui, hint))
                .font(faces::field(ui))
                .desired_width(field_w)
                .align(egui::Align2::LEFT_CENTER)
                .min_size(egui::vec2(0.0, kit::BUTTON_H)),
        );
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let button = ui
            .add_enabled_ui(can, |ui| {
                kit::button(ui, crate::tr!("Envoyer", "Send"), true)
            })
            .inner;
        if can && (entered || button.clicked()) && !draft.trim().is_empty() {
            sent = Some(std::mem::take(draft).trim().to_string());
        }
    });
    sent
}

/// One item of a plan.
fn plan_row(ui: &mut egui::Ui, item: &PlanItem) {
    let (mark, color, ink) = match item.state {
        PlanState::Done => ("✓", palette::DONE, palette::TEXT_FAINT),
        PlanState::Doing => ("●", palette::ACCENT, palette::TEXT),
        PlanState::Todo => ("○", palette::TEXT_FAINT, palette::TEXT_SECOND),
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(mark).font(typo::text(13.0)).color(color));
        ui.vertical(|ui| cut(ui, &item.text, typo::text(13.0), ink, 2));
    });
}

/// A card of the right column: its title, an optional count beside it, its content.
fn side_card(
    ui: &mut egui::Ui,
    title: &str,
    count: Option<String>,
    add: impl FnOnce(&mut egui::Ui),
) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(title)
                    .font(typo::semibold(typo::TEXT))
                    .color(palette::TEXT),
            );
            if let Some(n) = count {
                caption(ui, &n, palette::TEXT_FAINT);
            }
        });
        add(ui);
    });
    ui.add_space(12.0);
}

/// « Voir les changements » under the changed files, in the skin's accent.
fn changes_link(ui: &mut egui::Ui) -> egui::Response {
    ui.scope(|ui| {
        crate::app::style::skin(ui);
        crate::app::projects::action_link(ui, crate::tr!("Voir les changements", "See the changes"))
    })
    .inner
}

/// The « Tests » tab.
fn checks_view(ui: &mut egui::Ui, c: &Checks) {
    egui::ScrollArea::vertical()
        .id_salt("follow-checks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some((labels, queued, steps)) = &c.running {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0).color(palette::ACCENT));
                    let what = if *queued {
                        crate::trf!(
                            "{labels} : attend la fin d'une autre compilation",
                            "{labels}: waits for another build to end"
                        )
                    } else {
                        crate::trf!("{labels} : en cours", "{labels}: running")
                    };
                    ui.label(RichText::new(what).font(typo::code(12.5)).color(palette::TEXT));
                });
                if !steps.is_empty() {
                    caption(
                        ui,
                        &crate::trf!("Pour : {}", "For: {}", steps.join(" · ")),
                        palette::TEXT_FAINT,
                    );
                }
            }
            if c.running.is_none() && c.rows.is_empty() {
                words(
                    ui,
                    crate::tr!(
                        "Aucune vérification pour l'instant : Orchestra lance la compilation et les tests quand l'IA dit qu'une étape est finie.",
                        "No check yet: Orchestra runs the build and the tests when the AI says a step is done."
                    ),
                    typo::text(13.0),
                    palette::TEXT_FAINT,
                );
            }
            for r in &c.rows {
                let (dot, says) = match (&r.failing, r.first) {
                    (Some(cmd), _) => (
                        palette::SENT_BACK,
                        crate::trf!("échoue : {cmd}", "failing: {cmd}"),
                    ),
                    (None, Some(true)) => (
                        palette::DONE,
                        crate::tr!("réussie du premier coup", "passed the first time").into(),
                    ),
                    (None, _) => (
                        palette::DONE,
                        crate::trf!(
                            "réussie après {} échec(s)",
                            "passed after {} failure(s)",
                            r.failed
                        ),
                    ),
                };
                ui.horizontal(|ui| {
                    kit::status_dot(ui, dot, &says);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&r.title)
                                .font(typo::medium(13.0))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                });
                caption(ui, &says, palette::TEXT_FAINT);
            }
        });
}

/// The height of the terminal's card out of the `room` under the head: most of it, once the
/// conversation has its least height.
fn dock_height(room: f32) -> f32 {
    (room * DOCK_SHARE)
        .min(room - TALK_MIN_H - GAP)
        .max(DOCK_MIN_H)
}

impl LiveRun {
    /// Writing to the AI now: Ok, else why not.
    fn can_write(&self) -> Result<(), String> {
        if self.agent.headless() {
            Err(crate::trf!(
                "{} reçoit ses consignes tour par tour : on ne peut pas lui écrire pendant un tour.",
                "{} gets its prompts turn by turn: it can't be written to during a turn.",
                self.agent.label()
            ))
        } else if self.stop.is_some() {
            Err(crate::tr!("La session s'arrête.", "The session is stopping.").into())
        } else if self.waiting == Some(Wait::Hand) {
            Err(crate::tr!(
                "En pause à la main : « Reprendre » relance l'IA.",
                "Paused by hand: « Resume » sends the AI on."
            )
            .into())
        } else if self.waiting.is_some() {
            Err(crate::tr!(
                "En pause : réponds dans le terminal en bas, ou « Reprendre ».",
                "Paused: answer in the terminal below, or « Resume »."
            )
            .into())
        } else if matches!(self.phase, Phase::Working(_)) {
            Ok(())
        } else {
            Err(crate::tr!(
                "On peut écrire à l'IA pendant qu'elle travaille à un tour.",
                "The AI can be written to while it works on a turn."
            )
            .into())
        }
    }

    /// Writes `text` to the AI from another screen, where its terminal isn't in sight: not
    /// between two turns, and never over a question it asks (Enter would answer it).
    pub(in crate::app) fn tell(&mut self, text: &str) -> Result<(), String> {
        self.can_write()?;
        if self.reader.turn_over {
            return Err(crate::tr!(
                "L'IA finit son tour : réessaie dans un instant.",
                "The AI is ending its turn: try again in a moment."
            )
            .into());
        }
        if auto::read_screen(&self.term.text()) != Screen::Other {
            return Err(crate::tr!(
                "L'IA pose une question dans son terminal : réponds-lui d'abord.",
                "The AI asks a question in its terminal: answer it first."
            )
            .into());
        }
        self.term.paste(text);
        self.term.write(b"\r");
        Ok(())
    }
}

/// A live session another screen can write to.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct Writable {
    pub run: String,
    pub agent: &'static str,
    /// The step it is on; empty: none known.
    pub step: String,
    /// Writing to it now: Ok, else why not.
    pub write: Result<(), String>,
}

impl NotesApp {
    /// The live sessions of `project`.
    pub(in crate::app) fn writable_sessions(&self, project: &str) -> Vec<Writable> {
        let me = crate::store::computer_id();
        let page = self.ws.page(project).and_then(|p| p.project.as_ref());
        let steps = page.map(|pr| pr.steps.as_slice()).unwrap_or_default();
        let runs = self.orch.runs.iter().filter(|r| r.project == project);
        runs.map(|r| Writable {
            run: r.id.clone(),
            agent: r.agent.label(),
            step: session_step(
                sent_on(&self.ws.runs, &r.id),
                steps,
                &holder_of(r.agent, &me),
            )
            .map(|s| s.title.clone())
            .unwrap_or_default(),
            write: r.can_write(),
        })
        .collect()
    }

    /// Writes `text` to the AI of the live session `run`, as its own screen does.
    pub(in crate::app) fn write_to_session(&mut self, run: &str, text: &str) -> Result<(), String> {
        let run = self.orch.runs.iter_mut().find(|r| r.id == run);
        run.ok_or_else(|| crate::tr!("La session est terminée.", "The session is over."))?
            .tell(text)
    }

    /// Whether « Sessions IA » follows one session now: one is watched, and still runs.
    pub(in crate::app) fn follows_session(&self) -> bool {
        self.view == View::Orchestra
            && self
                .orch
                .watching
                .as_ref()
                .is_some_and(|w| self.orch.runs.iter().any(|r| &r.id == w))
    }

    /// What the screen of the running session `i` shows besides its card.
    fn follow_facts(&self, i: usize) -> Facts {
        let r = &self.orch.runs[i];
        let me = crate::store::computer_id();
        let steps = self
            .ws
            .page(&r.project)
            .and_then(|p| p.project.as_ref())
            .map(|pr| pr.steps.as_slice())
            .unwrap_or_default();
        let on = session_step(
            sent_on(&self.ws.runs, &r.id),
            steps,
            &holder_of(r.agent, &me),
        )
        .map(|s| s.id.clone());
        let open = steps
            .iter()
            .filter(|s| s.status != crate::project::StepStatus::Done)
            .take(STEPS_MAX)
            .map(|s| PlanItem {
                text: s.title.clone(),
                state: if on.as_deref() == Some(s.id.as_str()) {
                    PlanState::Doing
                } else {
                    PlanState::Todo
                },
            })
            .collect();
        let title_of = |id: &str| {
            steps
                .iter()
                .find(|s| s.id == id)
                .map_or_else(|| id.to_string(), |s| s.title.clone())
        };
        let mut rows: Vec<CheckRow> = steps
            .iter()
            .filter_map(|s| {
                let (first, failed) = r.check_log.of(&s.id);
                let failing = r.failures.get(&s.id).map(|(_, cmd)| cmd.clone());
                (first.is_some() || failing.is_some()).then(|| CheckRow {
                    title: s.title.clone(),
                    first,
                    failed,
                    failing,
                })
            })
            .collect();
        // A step no longer in the project still says how its checks went.
        for (id, (_, cmd)) in &r.failures {
            if !steps.iter().any(|s| &s.id == id) {
                rows.push(CheckRow {
                    title: title_of(id),
                    first: None,
                    failed: 1,
                    failing: Some(cmd.clone()),
                });
            }
        }
        let running = r.check.as_ref().map(|c| {
            (
                c.labels.clone(),
                c.job.queued(),
                c.steps.iter().map(|(_, t)| t.clone()).collect(),
            )
        });
        let write = r.can_write();
        let rec = self.ws.runs.iter().find(|x| x.id == r.id);
        let on_step = steps.iter().find(|s| Some(&s.id) == on.as_ref());
        let skills = on_step.map(|s| {
            let chosen = s.skills.as_ref().map_or(&[][..], |k| &k.list);
            skill_rows(chosen, &crate::skills::loads::all(), &r.id, &s.id)
        });
        Facts {
            file: tool_of(r.agent).zip(r.reader.file().map(Path::to_path_buf)),
            worktree: r.worktree.clone(),
            branch: rec.map(|x| x.branch.clone()).unwrap_or_default(),
            skills_unread: rec.map(|x| x.skills_unread.clone()).unwrap_or_default(),
            skills: skills.unwrap_or_default(),
            base: r.base.clone(),
            write,
            steps: open,
            project: r.project.clone(),
            on,
            checks: Checks { running, rows },
        }
    }

    /// The screen of the session watched (see `follows_session`).
    pub(in crate::app) fn session_follow(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(id) = self.orch.watching.clone() else {
            return;
        };
        let Some(i) = self.orch.runs.iter().position(|r| r.id == id) else {
            return;
        };
        let now = crate::model::wall_ms();
        let Some(card) = self.session_cards(now).into_iter().find(|c| c.run == id) else {
            return;
        };
        let f = self.follow_facts(i);
        if safe_rev(&f.base) && changes::is_open(ui.ctx(), &id) {
            let comments: Vec<_> = self
                .ws
                .diff_comments
                .iter()
                .filter(|c| c.run == id)
                .cloned()
                .collect();
            let r = &self.orch.runs[i];
            let to = changes::To {
                ai: card.agent.label(),
                // A turn already over is about to get its next prompt: they go with it.
                now: f.write.is_ok() && !r.reader.turn_over,
                stopping: r.stop.is_some(),
            };
            match changes::screen(ui, &id, &card.title, &f.worktree, &f.base, &comments, to) {
                Some(changes::Edit::Add(c)) => self.ws.diff_comments.push(c),
                Some(changes::Edit::Remove(c)) => self.ws.remove_diff_comment(&c),
                Some(changes::Edit::Send) => {
                    self.ws.queue_diff_comments(&id);
                    let term = &mut self.orch.runs[i].term;
                    // Never over a question of the AI: Enter would answer it.
                    if to.now
                        && auto::read_screen(&term.text()) == Screen::Other
                        && let Some(text) = self.ws.take_queued_comments(&id)
                    {
                        term.paste(&text);
                        term.write(b"\r");
                    }
                }
                None => return,
            }
            self.dirty_since.get_or_insert_with(Instant::now);
            return;
        }
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let inner = egui::Rect::from_min_max(
            full.min + egui::vec2(PAD, 20.0),
            full.max - egui::vec2(PAD, PAD),
        );
        let mut todo: Option<Do> = None;
        // The head.
        let mut head = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if let Some(d) = follow_head(&mut head, &card, &f, now) {
            todo = Some(d);
        }
        let below_top = head.min_rect().bottom() + 16.0;
        let below = egui::Rect::from_min_max(egui::pos2(inner.left(), below_top), inner.max);
        let dock_h = dock_height(below.height());
        let dock = egui::Rect::from_min_max(
            egui::pos2(
                below.left(),
                (below.bottom() - dock_h).max(below.top() + TALK_MIN_H + GAP),
            ),
            below
                .max
                .max(below.min + egui::vec2(0.0, TALK_MIN_H + GAP + dock_h)),
        );
        let body = egui::Rect::from_min_max(below.min, egui::pos2(below.right(), dock.top() - GAP));
        let wide = body.width() >= SIDE_MIN_W;
        let narrow_key = egui::Id::unique("follow-narrow");
        let mut narrow: Narrow = ui.data(|d| d.get_temp(narrow_key)).unwrap_or_default();
        let (talk_rect, side_rect) = if wide {
            let split = body.right() - SIDE_W;
            (
                egui::Rect::from_min_max(body.min, egui::pos2(split - GAP, body.bottom())),
                Some(egui::Rect::from_min_max(
                    egui::pos2(split, body.top()),
                    body.max,
                )),
            )
        } else {
            (body, None)
        };
        let child = |ui: &mut egui::Ui, r: egui::Rect| {
            let mut c = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(r)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            c.set_clip_rect(r.intersect(ui.clip_rect()));
            c
        };
        // The middle: the conversation, or on a narrow window what the right column holds.
        let mut middle = child(ui, talk_rect);
        if !wide {
            if kit::segmented(
                &mut middle,
                &mut narrow,
                &[
                    (Narrow::Talk, crate::tr!("Conversation", "Conversation")),
                    (
                        Narrow::Side,
                        crate::tr!("Plan et fichiers", "Plan and files"),
                    ),
                ],
            )
            .changed()
            {
                ui.data_mut(|d| d.insert_temp(narrow_key, narrow));
            }
            middle.add_space(8.0);
        }
        if wide || narrow == Narrow::Talk {
            let rest = middle.available_rect_before_wrap();
            let mut talk = child(&mut middle, rest);
            kit::card_frame().show(&mut talk, |ui| {
                ui.set_min_size(ui.available_size());
                let (turns, empty) = match &f.file {
                    Some((tool, file)) => (
                        read_file(ui.ctx(), *tool, file).0.clone(),
                        crate::tr!(
                            "La conversation s'affiche dès que l'IA a écrit.",
                            "The conversation shows as soon as the AI has written."
                        )
                        .to_string(),
                    ),
                    None => (
                        vec![],
                        crate::trf!(
                            "La conversation de {} ne se lit pas ici : son terminal, en bas, montre ce qu'elle fait.",
                            "{}'s conversation can't be read here: its terminal, below, shows what it does.",
                            card.agent.label()
                        ),
                    ),
                };
                let key = egui::Id::unique(("follow-draft", &id));
                let mut draft: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
                if let Some(text) = conversation(ui, &turns, card.agent, &empty, &mut draft, &f.write) {
                    todo = Some(Do::Send(text));
                }
                ui.data_mut(|d| d.insert_temp(key, draft));
            });
        }
        let side_rect = side_rect
            .or_else(|| (narrow == Narrow::Side).then(|| middle.available_rect_before_wrap()));
        if let Some(r) = side_rect {
            let mut side = child(ui, r);
            if let Some(d) = self.follow_side(&mut side, &id, &f) {
                todo = Some(d);
            }
        }
        // Under them: the terminal and the checks.
        let mut bottom = child(ui, dock);
        let dock_key = egui::Id::unique("follow-dock");
        let mut tab: Dock = ui.data(|d| d.get_temp(dock_key)).unwrap_or_default();
        kit::card_frame().show(&mut bottom, |ui| {
            ui.set_min_size(ui.available_size());
            let tests = if f.checks.running.is_some() {
                Some("…".to_string())
            } else {
                (!f.checks.rows.is_empty()).then(|| f.checks.rows.len().to_string())
            };
            if kit::tabs(
                ui,
                &mut tab,
                &[
                    kit::Tab {
                        value: Dock::Terminal,
                        label: crate::tr!("Terminal", "Terminal"),
                        count: None,
                    },
                    kit::Tab {
                        value: Dock::Tests,
                        label: crate::tr!("Tests", "Tests"),
                        count: tests.as_deref(),
                    },
                ],
            )
            .changed()
            {
                ui.data_mut(|d| d.insert_temp(dock_key, tab));
            }
            ui.add_space(8.0);
            match tab {
                Dock::Terminal => {
                    egui::Frame::new()
                        .fill(TERM_BG)
                        .corner_radius(8.0)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            crate::app::term_ui::terminal_view(
                                ui,
                                &mut self.orch.runs[i].term,
                                TERM_BG,
                                true,
                                false,
                            );
                        });
                }
                Dock::Tests => checks_view(ui, &f.checks),
            }
        });
        ui.allocate_rect(full, egui::Sense::hover());
        match todo {
            Some(Do::Board(c)) => self.board_click(ui, c, actions),
            Some(Do::Send(text)) => {
                let r = &mut self.orch.runs[i];
                r.term.paste(&text);
                r.term.write(b"\r");
            }
            Some(Do::Changes) => changes::open(ui.ctx(), &id),
            Some(Do::OpenCopy) => {
                if let Err(e) = crate::opener::open_path(Path::new(&f.worktree)) {
                    self.info(e);
                }
            }
            Some(Do::CopyTerminal) => crate::app::term_ui::request(
                ui.ctx(),
                &crate::trf!("Copie · {}", "Copy · {}", card.title),
                &f.worktree,
                None,
            ),
            Some(Do::Preview) => {
                let r = &self.orch.runs[i];
                actions.push(Action::Preview(r.project.clone(), Some(r.id.clone())));
            }
            Some(Do::Skill(name)) => {
                let project = self.orch.runs[i].project.clone();
                self.show_skill(&project, &name);
            }
            Some(Do::Mockup(step)) => actions.push(Action::ShowMockups(f.project.clone(), step)),
            None => {}
        }
        // The duration and the AI's lines move: keep them fresh.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    /// The right column: plan, changed files, Craft previews, the copy.
    fn follow_side(&self, ui: &mut egui::Ui, run: &str, f: &Facts) -> Option<Do> {
        let mut todo = None;
        egui::ScrollArea::vertical()
            .id_salt("follow-side")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                // The plan: the AI's own, else the project's open steps.
                let plan = f
                    .file
                    .as_ref()
                    .map(|(tool, file)| read_file(ui.ctx(), *tool, file).1.clone())
                    .unwrap_or_default();
                let (items, from_steps) = if plan.is_empty() {
                    (&f.steps, true)
                } else {
                    (&plan, false)
                };
                let done = items.iter().filter(|i| i.state == PlanState::Done).count();
                let count = (!from_steps).then(|| format!("{done}/{}", items.len()));
                side_card(ui, crate::tr!("Plan", "Plan"), count, |ui| {
                    if from_steps {
                        caption(
                            ui,
                            crate::tr!(
                                "L'IA n'a pas écrit de plan : les étapes ouvertes du projet.",
                                "The AI wrote no plan: the project's open steps."
                            ),
                            palette::TEXT_FAINT,
                        );
                    }
                    if items.is_empty() {
                        caption(
                            ui,
                            crate::tr!("Aucune étape ouverte.", "No open step."),
                            palette::TEXT_FAINT,
                        );
                    }
                    for item in items {
                        plan_row(ui, item);
                    }
                });
                // The skills of its step.
                if !f.skills.is_empty() {
                    let read = f.skills.iter().filter(|r| r.read).count();
                    let count = format!("{read}/{}", f.skills.len());
                    let title = crate::tr!("Skills de la tâche", "The task's skills");
                    side_card(ui, title, Some(count), |ui| skills_view(ui, &f.skills));
                }
                // The mockup its step follows.
                let pr = self.ws.page(&f.project).and_then(|p| p.project.as_ref());
                let on = pr.and_then(|pr| pr.steps.iter().find(|s| Some(&s.id) == f.on.as_ref()));
                if let Some((pr, s)) = pr.zip(on)
                    && !pr.mockups_for(s).is_empty()
                {
                    let title = crate::tr!("Maquette choisie", "Mockup chosen");
                    side_card(ui, title, None, |ui| {
                        let seen = crate::app::mockup_choice::followed(ui, &f.project, pr, s);
                        if let Some(step) = seen {
                            todo = Some(Do::Mockup(step));
                        }
                    });
                }
                // The files changed in the copy.
                let files = (!f.base.is_empty())
                    .then(|| changed_files(ui.ctx(), run, &f.worktree, &f.base))
                    .flatten();
                let count = files.as_ref().map(|v| v.len().to_string());
                side_card(
                    ui,
                    crate::tr!("Fichiers modifiés", "Changed files"),
                    count,
                    |ui| match &files {
                        None if f.base.is_empty() => {
                            caption(
                                ui,
                                crate::tr!(
                                    "Un dossier sans git : ses changements ne se suivent pas ici.",
                                    "A folder without git: its changes aren't followed here."
                                ),
                                palette::TEXT_FAINT,
                            );
                        }
                        None => {
                            caption(ui, crate::tr!("Lecture…", "Reading…"), palette::TEXT_FAINT);
                        }
                        Some(v) if v.is_empty() => {
                            caption(
                                ui,
                                crate::tr!(
                                    "Rien de changé pour l'instant.",
                                    "Nothing changed yet."
                                ),
                                palette::TEXT_FAINT,
                            );
                        }
                        Some(v) => {
                            for path in v.iter().take(FILES_MAX) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(path)
                                            .font(typo::code(12.0))
                                            .color(palette::TEXT_SECOND),
                                    )
                                    .truncate(),
                                );
                            }
                            if v.len() > FILES_MAX {
                                caption(
                                    ui,
                                    &crate::trf!("+ {} autre(s)", "+ {} more", v.len() - FILES_MAX),
                                    palette::TEXT_FAINT,
                                );
                            }
                            if safe_rev(&f.base) && changes_link(ui).clicked() {
                                todo = Some(Do::Changes);
                            }
                        }
                    },
                );
                // The pictures the Craft apps sent back.
                let previews = crate::previews::dir(run)
                    .map(|d| crate::previews::list(&d).len())
                    .unwrap_or(0);
                if previews > 0 {
                    kit::card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        crate::app::previews_ui::strip(ui, run, 4);
                    });
                    ui.add_space(12.0);
                }
                // Where it works.
                side_card(
                    ui,
                    crate::tr!("Copie de travail", "Working copy"),
                    None,
                    |ui| {
                        if !f.branch.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&f.branch)
                                        .font(typo::code(12.0))
                                        .color(palette::TEXT),
                                )
                                .truncate(),
                            );
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::app::projects::tilde(&f.worktree))
                                    .font(typo::text(typo::CAPTION))
                                    .color(palette::TEXT_FAINT),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&f.worktree);
                        if !f.base.is_empty() {
                            caption(
                                ui,
                                &crate::trf!(
                                    "partie de {}",
                                    "started from {}",
                                    f.base.chars().take(8).collect::<String>()
                                ),
                                palette::TEXT_FAINT,
                            );
                        }
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                            if kit::button(
                                ui,
                                crate::tr!("Ouvrir le dossier", "Open the folder"),
                                false,
                            )
                            .clicked()
                            {
                                todo = Some(Do::OpenCopy);
                            }
                            if kit::button(ui, crate::tr!("Terminal", "Terminal"), false)
                                .on_hover_text(crate::tr!(
                                    "Un terminal dans la copie, à côté de la session",
                                    "A terminal in the copy, beside the session"
                                ))
                                .clicked()
                            {
                                todo = Some(Do::CopyTerminal);
                            }
                            if kit::button(ui, crate::tr!("Aperçu", "Preview"), false)
                                .on_hover_text(crate::tr!(
                                    "L'appli du projet dans Orchestra : lance son serveur depuis la copie pour voir ce que fait l'IA",
                                    "The project's app inside Orchestra: start its server from the copy to see what the AI does"
                                ))
                                .clicked()
                            {
                                todo = Some(Do::Preview);
                            }
                        });
                    },
                );
            });
        todo
    }
}

/// The head: the way back, the step, the AI and its team, the state and the duration, and
/// the buttons.
fn follow_head(ui: &mut egui::Ui, c: &SessionCard, f: &Facts, now: u64) -> Option<Do> {
    let mut todo = None;
    ui.spacing_mut().item_spacing.y = 6.0;
    // A crumb, as over a project's page: no arrow after it.
    if ui
        .add(
            egui::Label::new(
                RichText::new(crate::tr!("‹ Sessions IA", "‹ AI sessions"))
                    .font(typo::medium(13.0))
                    .color(palette::TEXT_SECOND),
            )
            .sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::tr!(
            "Revenir à toutes les sessions",
            "Back to every session"
        ))
        .clicked()
    {
        todo = Some(Do::Board(Click::Hide));
    }
    let buttons = |ui: &mut egui::Ui, todo: &mut Option<Do>| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // Right to left: the last drawn is the first read.
        match &c.state {
            State::Stopping => {
                if kit::button(ui, crate::tr!("Forcer l'arrêt", "Force stop"), false)
                    .on_hover_text(crate::tr!(
                        "Ferme l'IA tout de suite, sans compte rendu",
                        "Closes the AI right away, without a summary"
                    ))
                    .clicked()
                {
                    *todo = Some(Do::Board(Click::ForceStop(c.run.clone())));
                }
            }
            _ => {
                if kit::button(ui, crate::tr!("Arrêter", "Stop"), false)
                    .on_hover_text(crate::tr!(
                        "Finit le tour en cours, écrit le compte rendu, puis s'arrête",
                        "Finishes the current turn, writes the summary, then stops"
                    ))
                    .clicked()
                {
                    *todo = Some(Do::Board(Click::Stop(c.run.clone())));
                }
            }
        }
        if let State::Paused(w) = &c.state {
            if resume_button(ui, *w) {
                *todo = Some(Do::Board(Click::Resume(c.run.clone())));
            }
            if matches!(Unblock::of_wait(*w, &c.run), Unblock::Answer)
                && kit::button(ui, crate::tr!("Répondre", "Answer"), true).clicked()
            {
                *todo = Some(Do::Board(Click::Answer));
            }
        } else if let Some(k) = pause_button(ui, c) {
            *todo = Some(Do::Board(k));
        }
        if safe_rev(&f.base)
            && kit::button(
                ui,
                crate::tr!("Voir les changements", "See the changes"),
                false,
            )
            .on_hover_text(crate::tr!(
                "Ce que l'IA a changé dans sa copie, fichier par fichier",
                "What the AI changed in its copy, file by file"
            ))
            .clicked()
        {
            *todo = Some(Do::Changes);
        }
    };
    let title = |ui: &mut egui::Ui| {
        ui.add(
            egui::Label::new(
                RichText::new(&c.title)
                    .font(typo::title(24.0))
                    .color(palette::TEXT),
            )
            .truncate(),
        )
        .on_hover_text(&c.title);
    };
    if ui.available_width() >= HEAD_ONE_ROW_W {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                buttons(ui, &mut todo);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), title);
            });
        });
    } else {
        title(ui);
        ui.horizontal_wrapped(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                buttons(ui, &mut todo)
            });
        });
    }
    // The AI and its team, the state and the duration, the project.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        kit::member_chip(
            ui,
            &kit::Member {
                name: c.agent.label(),
                ai: Some(ai_color(c.agent)),
            },
            CHIP,
        );
        ui.label(
            RichText::new(c.agent.label())
                .font(typo::medium(13.0))
                .color(palette::TEXT),
        );
        match c.team {
            Some(color) => {
                kit::status_dot(ui, color, crate::tr!("Équipe", "Team"));
            }
            None => {
                caption(
                    ui,
                    crate::tr!("· sans équipe", "· no team"),
                    palette::TEXT_FAINT,
                );
            }
        }
        caption(ui, "·", palette::TEXT_FAINT);
        let label = c.state.label();
        kit::status_dot(ui, c.state.color(), &label);
        ui.label(
            RichText::new(&label)
                .font(typo::semibold(typo::CAPTION))
                .color(c.state.color()),
        );
        if c.since > 0 {
            caption(
                ui,
                &crate::trf!(
                    "depuis {}",
                    "for {}",
                    crate::usage::left_text(now.saturating_sub(c.since))
                ),
                palette::TEXT_FAINT,
            );
        }
        caption(ui, "·", palette::TEXT_FAINT);
        let link = ui
            .add(
                egui::Label::new(
                    RichText::new(&c.project_name)
                        .font(typo::medium(typo::CAPTION))
                        .color(palette::ACCENT_LIGHT),
                )
                .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::tr!("Ouvrir le projet", "Open the project"));
        if link.clicked() {
            todo = Some(Do::Board(Click::OpenProject(c.project.clone())));
        }
        if !c.detail.is_empty() {
            caption(ui, &format!("· {}", c.detail), palette::TEXT_FAINT);
        }
        if let Some((_, budget)) = &c.budget {
            caption(ui, &format!("· {budget}"), palette::TEXT_FAINT);
        }
    });
    if let Some(name) = crate::app::skills_ui::unread_line(ui, &f.skills_unread) {
        todo = Some(Do::Skill(name));
    }
    // What it waits for, when paused or stopping.
    if matches!(c.state, State::Paused(_) | State::Stopping) {
        let line = if c.more.is_empty() {
            c.doing.clone()
        } else {
            format!("{} — {}", c.doing, c.more)
        };
        cut(ui, &line, typo::text(13.0), palette::BLOCKED, 2);
    }
    todo
}

impl NotesApp {
    /// `ORCHESTRA_DEMO=follow`: a made-up session followed on the first project. Its AI is
    /// `cat`; its conversation, its account's folder and its copy (a throwaway repository)
    /// are in `demo-follow` of the data folder, so nothing real is touched.
    pub(in crate::app) fn demo_follow(&mut self) {
        let Some(page) = self.ws.pages.iter().find(|p| p.project.is_some()) else {
            return;
        };
        let (project, title) = (page.id.clone(), page.title.clone());
        let steps: Vec<(String, String)> = page
            .project
            .as_ref()
            .map(|pr| {
                pr.steps
                    .iter()
                    .filter(|s| s.status != crate::project::StepStatus::Done)
                    .map(|s| (s.id.clone(), s.title.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let dir = crate::store::data_dir().join("demo-follow");
        let copy = dir.join("copie");
        let home = dir.join("compte");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(copy.join("src"));
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args([
                    "-c",
                    "user.name=demo",
                    "-c",
                    "user.email=demo@example.invalid",
                ])
                .args(args)
                .current_dir(&copy)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let _ = std::fs::write(copy.join("src/board.rs"), "fn board() {}\n");
        let _ = git(&["init", "-q"]);
        let _ = git(&["add", "-A"]);
        let _ = git(&["commit", "-q", "-m", "départ"]);
        let base = git(&["rev-parse", "HEAD"]).unwrap_or_default();
        let _ = std::fs::write(copy.join("src/board.rs"), "fn board() { follow() }\n");
        let _ = std::fs::write(copy.join("src/follow.rs"), "fn follow() {}\n");
        // The conversation, where Claude Code writes it for this copy on this account.
        let enc: String = copy
            .display()
            .to_string()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let conv = home.join("projects").join(enc);
        let _ = std::fs::create_dir_all(&conv);
        let step = steps.first().map(|(_, t)| t.clone()).unwrap_or_default();
        let lines = [
            serde_json::json!({"type": "user", "message": {"content": format!("Tu travailles en autonomie sur « {title} ». Étape : {step}.")}}),
            serde_json::json!({"type": "assistant", "message": {"id": "m1", "content": [
                {"type": "text", "text": "Je commence par lire l'écran actuel des sessions et le moteur qui les fait avancer."},
                {"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "src/app/orch_ui/board.rs"}},
                {"type": "tool_use", "id": "t2", "name": "Grep", "input": {"pattern": "fn session_card"}}]}}),
            serde_json::json!({"type": "assistant", "message": {"id": "m2", "content": [
                {"type": "tool_use", "id": "t3", "name": "TodoWrite", "input": {"todos": [
                    {"content": "Lire l'écran actuel", "status": "completed"},
                    {"content": "Écrire l'en-tête et la conversation", "status": "in_progress"},
                    {"content": "Ajouter le plan, les fichiers et la copie", "status": "pending"},
                    {"content": "Lancer les tests du module", "status": "pending"}]}}]}}),
            serde_json::json!({"type": "assistant", "message": {"id": "m3", "content": [
                {"type": "text", "text": "L'écran tient en **trois zones** : l'en-tête, la conversation avec le plan à droite, et le terminal en bas."},
                {"type": "tool_use", "id": "t4", "name": "Edit", "input": {"file_path": "src/follow.rs"}},
                {"type": "tool_use", "id": "t5", "name": "Bash", "input": {"command": "cargo test -- orch_ui::board::"}}]}}),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let _ = std::fs::write(conv.join("demo.jsonl"), text);
        let Ok(term) = Term::spawn_once_env(
            "demo",
            &copy.display().to_string(),
            "cat",
            &[],
            &Default::default(),
            || {},
        ) else {
            return;
        };
        let mut failures = HashMap::new();
        if let Some((id, _)) = steps.get(1) {
            failures.insert(id.clone(), (1, "cargo test".to_string()));
        }
        let id = "demo-follow".to_string();
        self.orch.runs.push(LiveRun {
            id: id.clone(),
            project,
            title,
            agent: Agent::ClaudeCode,
            account: String::new(),
            term,
            phase: Phase::Working(Instant::now()),
            next: None,
            reader: auto::Reader::on(Some(home)),
            since: std::time::SystemTime::now() - Duration::from_secs(60),
            verified_at: base.clone(),
            base,
            worktree: copy.display().to_string(),
            root: copy.display().to_string(),
            person_ships: true,
            limit: 20.0,
            ceiling: Some(60.0),
            pct: 6.0,
            tokens_counted: 0,
            turns: 2,
            max_turns: 30,
            stop: None,
            summarizing: false,
            last_line: crate::tr!("Écrit l'en-tête", "Writes the head").into(),
            steps_at_start: vec![],
            screen_hash: 0,
            screen_changed: Instant::now(),
            denials: 0,
            silent: String::new(),
            nudged: false,
            started_wall: crate::model::wall_ms().saturating_sub(17 * 60 * 1000),
            measured: true,
            quota_reset: None,
            week_at_turn: None,
            week_turn: 0.0,
            endless: None,
            done_streak: 0,
            steps_at_turn: vec![],
            waiting: None,
            hold: Default::default(),
            paused_screen: 0,
            first_prompt: String::new(),
            steps_done: 0,
            paused_wall: 0,
            budget_micro: None,
            check: None,
            checked: vec![],
            failures,
            check_log: Default::default(),
            use_log: Default::default(),
            paused_ms: 0,
            redo: None,
            switch_model: None,
        });
        self.orch.watching = Some(id);
        self.view = View::Orchestra;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn turn(who: Who, text: &str) -> Turn {
        Turn {
            who,
            text: text.into(),
            at: 0,
        }
    }

    /// Draws a conversation able to send, types `text` and clicks « Envoyer »: what was sent.
    fn send(
        text: &str,
        write: Result<(), String>,
    ) -> (
        Option<String>,
        Harness<'static, (bool, String, Option<String>)>,
    ) {
        let turns = vec![
            turn(Who::User, "Mission : refaire l'écran"),
            turn(Who::Agent, "Je lis les fichiers."),
            turn(Who::Tool, "Read src/app/orch_ui/board.rs"),
        ];
        let mut h = Harness::builder().with_size([640.0, 480.0]).build_ui_state(
            move |ui, (ready, draft, out): &mut (bool, String, Option<String>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(s) = conversation(ui, &turns, Agent::ClaudeCode, "", draft, &write) {
                    *out = Some(s);
                }
            },
            (false, String::new(), None),
        );
        h.run();
        if !text.is_empty() {
            h.state_mut().1 = text.into();
            h.run();
        }
        h.get_by_label("Envoyer").click();
        h.run();
        (h.state().2.clone(), h)
    }

    #[test]
    fn the_conversation_shows_each_tool_call_on_one_line() {
        let (_, h) = send("", Ok(()));
        h.get_by_label("Je lis les fichiers.");
        h.get_by_label("↳ Read src/app/orch_ui/board.rs");
        h.get_by_label("Mission : refaire l'écran");
    }

    #[test]
    fn writing_to_the_ai_sends_the_text_only_while_it_may_be_written_to() {
        let (sent, h) = send("  Regarde aussi les tests  ", Ok(()));
        assert_eq!(sent.as_deref(), Some("Regarde aussi les tests"));
        // Sent: the field is empty again.
        assert!(h.state().1.is_empty());
        // Nothing to send: nothing goes.
        assert_eq!(send("", Ok(())).0, None);
        // Paused: the button does nothing.
        assert_eq!(send("Bonjour", Err("En pause".into())).0, None);
    }

    /// Only what this session read for this very step counts as loaded.
    #[test]
    fn the_skills_of_the_task_say_whether_they_were_loaded() {
        use crate::skills::assign::Chosen;
        use crate::skills::loads::Load;
        let chosen = |name: &str| Chosen { name: name.into(), why: format!("Pour {name}.") };
        let load = |run: &str, step: &str, skill: &str| Load {
            run: run.into(),
            step: step.into(),
            skill: skill.into(),
            ..Default::default()
        };
        let loads = [
            load("r1", "s1", "TDD"),
            load("r1", "s0", "pdf"),
            load("r2", "s1", "pdf"),
            load("r1", "s1", "retiré"),
        ];
        let rows = skill_rows(&[chosen("tdd"), chosen("pdf")], &loads, "r1", "s1");
        let got: Vec<(&str, bool)> = rows.iter().map(|r| (r.name.as_str(), r.read)).collect();
        assert_eq!(got, [("tdd", true), ("pdf", false), ("retiré", true)]);

        let mut h = Harness::builder().with_size([SIDE_W, 240.0]).build_ui_state(
            move |ui, ready: &mut bool| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                skills_view(ui, &rows);
            },
            false,
        );
        h.run();
        h.get_by_label("Pour tdd.");
        h.get_by_label("pas encore chargé");
        assert_eq!(h.get_all_by_label("chargé").count(), 2);
    }

    #[test]
    fn the_terminal_takes_most_of_the_height_and_leaves_the_conversation_its_least() {
        // It grows with the window, with no ceiling.
        for room in [700.0, 1000.0, 1400.0] {
            assert!(dock_height(room) > room / 2.0, "{room}");
        }
        // A low window: the conversation keeps its least height, then the terminal its own.
        assert_eq!(dock_height(400.0), 400.0 - TALK_MIN_H - GAP);
        assert_eq!(dock_height(200.0), DOCK_MIN_H);
    }

    #[test]
    fn the_link_to_the_changes_has_the_accent_and_not_the_old_blue() {
        let mut h = Harness::builder().with_size([340.0, 60.0]).build_ui_state(
            |ui, ready: &mut bool| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                changes_link(ui);
            },
            false,
        );
        h.run();
        h.get_by_label("Voir les changements");
        let inks: Vec<Color32> = h
            .output()
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.job.sections[0].format.color),
                _ => None,
            })
            .collect();
        assert!(!inks.is_empty());
        assert!(
            inks.iter().all(|c| *c != crate::app::style::BLUE),
            "{inks:?}"
        );
        assert!(inks.contains(&palette::ACCENT_LIGHT), "{inks:?}");
    }

    #[test]
    fn only_a_commit_hash_goes_into_the_diff_command() {
        assert!(safe_rev("689e64426f0c8400266280bff84022e319dea266"));
        assert!(!safe_rev(""));
        assert!(!safe_rev("main; rm -rf ~"));
        assert!(!safe_rev("HEAD"));
    }

    #[test]
    fn only_claude_code_and_codex_conversations_are_read() {
        assert!(tool_of(Agent::ClaudeCode).is_some());
        assert!(tool_of(Agent::Codex).is_some());
        assert!(tool_of(Agent::Vibe).is_none());
        assert!(tool_of(Agent::Copilot).is_none());
    }
}
