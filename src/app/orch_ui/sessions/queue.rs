//! The launch queue in the app (`launch_queue.rs` has its rules): what the person adds to it,
//! the sessions it starts and what it tells them.

use super::launch::room;
use super::*;
use crate::app::my_tasks::going::{Plan, StopAt, Using};
use crate::launch_queue::{Act, Ended, Hold, How, Line, Next, Queued, Refusal, Seen};

/// The most a session may use before it stops, for its AI: a stop on one of these is the
/// subscription's, not a failure of the session.
pub(super) fn stopped_by_limit(why: &str, r: (Option<f32>, f32), global: f32, week_limit: f32) -> bool {
    let (ceiling, limit) = r;
    let mut stops = vec![
        Stop::SubscriptionLimit,
        Stop::GlobalLimit(global),
        Stop::Budget(limit.min(global)),
        Stop::WeekReserve(100.0 - week_limit),
    ];
    stops.extend(ceiling.map(Stop::Ceiling));
    stops.iter().any(|s| s.text() == why)
}

/// Where a session of the queue stops: the ceiling chosen as it is (`want`), while a usual start
/// moves it over what is already used (`five`).
fn queue_ceiling(want: Option<f32>, five: Option<f32>, share: f32, global: f32) -> f32 {
    want.unwrap_or_else(|| ceiling_choice(None, five, share, global))
}

/// How the queue takes the end of a session: `issue`, what it made of its step (None: it
/// starts again by itself once its limit is over), `until`, when that limit ends.
pub(super) fn how_ended(issue: Option<&StepIssue>, limited: bool, until: u64, why: &str) -> How {
    match issue {
        Some(StepIssue::Finished) => How::Finished,
        _ if limited || issue.is_none() => How::Limit { until },
        _ => How::Failed { why: why.to_string() },
    }
}

impl NotesApp {
    /// The line of the project `id`, for its page.
    pub(in crate::app) fn queue_line(&self, id: &str) -> Option<Line> {
        self.orch.queue.line(id).filter(|l| !l.is_empty()).cloned()
    }

    /// The AI that would do `task` now: its own, its team's (`planned` when it is one of
    /// them), `planned` while it is here, else the one the project's settings give.
    fn queue_agent(&self, id: &str, task: &str, planned: Option<Agent>) -> Option<Agent> {
        Some(self.queue_pick(id, task, planned)?.0)
    }

    /// `queue_agent`, with why when the team of `task` chose it by itself. An AI already
    /// `planned` stays, whatever is left of its subscription since: the queue waits for it.
    fn queue_pick(
        &self,
        id: &str,
        task: &str,
        planned: Option<Agent>,
    ) -> Option<(Agent, Option<String>)> {
        let mut aim = self.ws.page(id)?.project.as_ref()?.clone();
        aim.steps.retain(|s| s.id == task);
        aim.steps.iter_mut().for_each(|s| s.held_by.clear());
        let own = aim.steps.first()?.agent;
        if let Some(own) = own {
            return Some((own, None));
        }
        let here = self.agents_here();
        let d = self.queue_draft(id)?;
        let planned = planned.filter(|a| here.contains(a));
        let team = crate::team_ai::team_of(aim.steps.first()?, &self.ws.teams);
        let stays = planned.is_some_and(|a| team.is_some_and(|t| t.has_ai(a.ai().key())));
        if !stays && let Some((_, pick)) = self.team_picks(id, Some(task)).pop() {
            return Some((pick.agent, Some(pick.why)));
        }
        let prefer = planned.unwrap_or(d.agent);
        let team = crate::team_ai::entrusted(
            std::borrow::Cow::Borrowed(&aim),
            &self.ws.teams,
            prefer,
            &here,
        );
        let team = team.steps.first().and_then(|s| s.agent);
        let agent = team.or(planned);
        Some((agent.unwrap_or_else(|| self.pick_agent(id, &d, Some(&aim)).0), None))
    }

    /// The project's launch settings, as its page would start a session with.
    pub(super) fn queue_draft(&self, id: &str) -> Option<Draft> {
        let pr = self.ws.page(id)?.project.as_ref()?;
        let commits = self.ws.settings.orch.allow_commits;
        let kept = self.orch.drafts.get(id).cloned();
        Some(kept.unwrap_or_else(|| Draft::new(Some(pr), commits)))
    }

    /// « Lancer les N »: these tasks join the line of the project `id`. `left`: how many of
    /// those selected can't.
    pub(in crate::app) fn queue_tasks(&mut self, id: &str, tasks: &[String], left: usize) {
        self.group_started(tasks.len());
        let n = self.enqueue(id, tasks);
        let mut said = match n {
            0 => crate::tr!("Ces tâches sont déjà dans la file.", "These tasks are already in the queue.").to_string(),
            1 => crate::tr!("1 tâche ajoutée à la file de lancement.", "1 task added to the launch queue.").into(),
            _ => crate::trf!(
                "{n} tâches ajoutées à la file de lancement : elles partent l'une après l'autre.",
                "{n} tasks added to the launch queue: they start one after the other."
            ),
        };
        match left {
            0 => {}
            1 => said.push_str(crate::tr!(
                " 1 autre ne peut pas y aller.",
                " 1 other can't join it."
            )),
            _ => said.push_str(&crate::trf!(
                " {left} autres ne peuvent pas y aller.",
                " {left} others can't join it."
            )),
        }
        if self.orch.queue.line(id).is_some_and(|l| l.hold.is_some()) {
            said.push_str(crate::tr!(
                " La file est arrêtée : clique sur « Reprendre » pour qu'elle reparte.",
                " The queue is stopped: click « Resume » to send it on."
            ));
        }
        self.ack(said);
        self.save_queue();
    }

    /// `queue_tasks` for the tasks of several projects (each with its own), said once.
    pub(in crate::app) fn queue_chosen(&mut self, tasks: &[(String, Vec<String>)]) {
        if let [(id, tasks)] = tasks {
            return self.queue_tasks(id, tasks, 0);
        }
        self.group_started(tasks.iter().map(|(_, t)| t.len()).sum());
        let n: usize = tasks.iter().map(|(id, tasks)| self.enqueue(id, tasks)).sum();
        let mut said = crate::trf!(
            "{n} tâches ajoutées à la file de lancement : une à la fois dans chaque projet.",
            "{n} tasks added to the launch queue: one at a time in each project."
        );
        let held = |id: &String| self.orch.queue.line(id).is_some_and(|l| l.hold.is_some());
        let held = tasks.iter().filter(|(id, _)| held(id));
        let held: Vec<String> =
            held.filter_map(|(id, _)| Some(self.ws.page(id)?.display_title())).collect();
        if !held.is_empty() {
            let names = held.join(", ");
            said.push_str(&crate::trf!(
                " File arrêtée dans {names} : clique sur « Reprendre » pour qu'elle reparte.",
                " Queue stopped in {names}: click « Resume » to send it on."
            ));
        }
        self.ack(said);
        self.save_queue();
    }

    /// Adds these tasks to the line of the project `id`: how many joined it.
    fn enqueue(&mut self, id: &str, tasks: &[String]) -> usize {
        let at = crate::model::now_ms();
        let queued = |task: &String| Queued {
            task: task.clone(),
            agent: self.queue_agent(id, task, None),
            at,
        };
        let queued: Vec<Queued> = tasks.iter().map(queued).collect();
        self.orch.queue.add(id, queued)
    }

    /// Several tasks started at once: « Mes tâches » said before that the AIs work alone.
    fn group_started(&mut self, n: usize) {
        if n > 1 && !self.ws.settings.orch.group_started {
            self.ws.settings.orch.group_started = true;
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// What `s`, a task of the project `id`, would start with, for « Mes tâches ». `figures`:
    /// those already read, by subscription; None: `s` isn't chosen, its use isn't shown.
    pub(in crate::app) fn task_plan(
        &self,
        id: &str,
        s: &crate::project::Step,
        figures: Option<&mut HashMap<Meter, Figures>>,
    ) -> Option<Plan> {
        let pr = self.ws.page(id)?.project.as_ref()?;
        let (agent, why) = self.queue_pick(id, &s.id, None)?;
        let plugged = self.ais.plugged();
        let can_launch = plugged.contains(&crate::setup::Ai::ClaudeCode);
        let mut block = crate::app::projects::task_block(pr, s, &self.ws.teams, can_launch);
        if s.ai_reserved_from(&crate::identity::my_id()) {
            let why = crate::tr!(
                "Cette tâche est confiée à un autre membre.",
                "This task is given to another member."
            );
            block = Some(why.into());
        }
        let block = block.or_else(|| super::launch::usable(agent, &plugged).err());
        let team = first_team(&self.ws, agent, id, Some(&s.id));
        let account = match crate::team_ai::account(agent, id, team) {
            Ok(account) => account,
            Err(no) => return Some(Plan { agent, why, block: block.or(Some(no)), using: None }),
        };
        let using = figures.and_then(|seen| {
            let fig = *seen
                .entry(meter_of(agent, account.as_ref()))
                .or_insert_with(|| self.agent_figures(agent, account.as_ref()));
            let o = &self.ws.settings.orch;
            let global = o.five_limit(agent);
            let d = self.queue_draft(id)?;
            let want = draft_ceiling(&d, self.running_ceiling_on(agent, account.as_ref()));
            let stop = |ceiling: f32| StopAt {
                at: ceiling.min(global),
                full: room(agent, fig, o, ceiling).err(),
            };
            Some(Using {
                name: match &account {
                    Some(a) => format!("{} ({})", agent.label(), a.name),
                    None => agent.label().to_string(),
                },
                used: self.measure(&meter_of(agent, account.as_ref()), fig.five),
                queued: stop(queue_ceiling(want, fig.five, o.default_limit, global)),
                alone: stop(ceiling_choice(want, fig.five, o.default_limit, global)),
            })
        });
        Some(Plan { agent, why, block, using })
    }

    /// A click on the line of the project `id`.
    pub(in crate::app) fn queue_act(&mut self, id: &str, act: &Act) {
        let Some(line) = self.orch.queue.line_mut(id) else {
            return;
        };
        line.act(act);
        if *act == Act::Resume {
            // An AI no longer here, or no longer the team's: the click takes the one shown now.
            let tasks = line.tasks.clone();
            for q in tasks {
                let agent = self.queue_agent(id, &q.task, q.agent);
                let line = self.orch.queue.line_mut(id);
                let q = line.and_then(|l| l.tasks.iter_mut().find(|x| x.task == q.task));
                if let Some(q) = q {
                    q.agent = agent;
                }
            }
        }
        self.save_queue();
    }

    fn save_queue(&mut self) {
        match self.orch.queue.save() {
            Ok(true) => self.saved_again("file"),
            // Nothing written: it proves nothing of a former failure.
            Ok(false) => {}
            Err(e) => self.fail_saving("file", crate::trf!(
                "File de lancement non enregistrée : {e}",
                "Launch queue not saved: {e}"
            )),
        }
    }

    /// The sessions being merged, or about to be (their ids).
    fn merging(&self) -> Vec<String> {
        let jobs = self.orch.copy_jobs.iter().map(|j| j.id.clone());
        self.orch.to_main.iter().cloned().chain(jobs).collect()
    }

    /// The sessions and the queue, as « Mes tâches » shows them.
    pub(in crate::app) fn my_tasks_now(&self) -> crate::app::my_tasks::Now<'_> {
        let me = crate::store::computer_id();
        let session = |r: &LiveRun| {
            let pr = self.ws.page(&r.project).and_then(|p| p.project.as_ref());
            let steps = pr.map_or(&[][..], |pr| &pr.steps);
            let step = session_step(sent_on(&self.ws.runs, &r.id), steps, &holder_of(r.agent, &me));
            crate::app::my_tasks::Session {
                run: r.id.clone(),
                project: r.project.clone(),
                step: step.map(|s| s.id.clone()).unwrap_or_default(),
                ai: r.agent.label().to_string(),
                state: r.state_text(),
            }
        };
        crate::app::my_tasks::Now {
            sessions: self.orch.runs.iter().map(session).collect(),
            queue: &self.orch.queue,
            merging: self.merging(),
            at: crate::model::now_ms(),
        }
    }

    /// Moves each line on.
    pub(super) fn queue_tick(&mut self, ctx: &egui::Context) {
        let left = self.orch.queue.open(&crate::store::space_id());
        if left > 0 {
            self.info(crate::trf!(
                "File de lancement en pause ({left}) : elle repart quand tu cliques sur « Reprendre », dans l'onglet Tâches du projet.",
                "Launch queue paused ({left}): it goes on when you click « Resume », in the project's Tasks tab."
            ));
        }
        let projects = self.orch.queue.projects();
        if projects.is_empty() {
            return;
        }
        let me = crate::identity::my_id();
        let computer = crate::store::computer_id();
        let merging = self.merging();
        for id in projects {
            let page = self.ws.page(&id).filter(|p| !p.trashed);
            let Some(pr) = page.and_then(|p| p.project.as_ref()) else {
                continue;
            };
            let Some(line) = self.orch.queue.line_mut(&id) else {
                continue;
            };
            let live = self.orch.runs.iter().filter(|r| r.project == id);
            let asks = live.clone().any(|r| {
                let terminal = r.asks().is_some_and(|w| w != Wait::Question);
                terminal && line.on(sent_on(&self.ws.runs, &r.id))
            });
            let next = line.advance(&Seen {
                project: &id,
                pr,
                runs: &self.ws.runs,
                inbox: &self.ws.inbox,
                busy: live.count() > 0,
                asks,
                merging: &merging,
                me: &me,
                computer: &computer,
                wall: crate::model::wall_ms(),
            });
            match next {
                None => {}
                Some(Next::Start(q)) => {
                    let started = self.start_queued(ctx, &id, &q);
                    let Some(line) = self.orch.queue.line_mut(&id) else {
                        continue;
                    };
                    let told = match started {
                        Ok(()) => {
                            line.started();
                            None
                        }
                        Err(why) => line.refused(why, crate::model::wall_ms()),
                    };
                    self.tell_queue(&id, told);
                }
                stop => self.tell_queue(&id, stop),
            }
        }
        self.save_queue();
        if self.orch.queue.moves() {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }

    /// Starts the session of `q` as « Lancer une session » does, with the AI meant for it.
    fn start_queued(&mut self, ctx: &egui::Context, id: &str, q: &Queued) -> Result<(), Refusal> {
        let other = Refusal::Other;
        let gone = || other(crate::tr!("la tâche est introuvable", "the task can't be found").into());
        let d = self.queue_draft(id).ok_or_else(gone)?;
        let agent = self.queue_agent(id, &q.task, q.agent).ok_or_else(gone)?;
        let page = self.ws.page(id).and_then(|p| p.project.as_ref());
        let step = page.and_then(|pr| pr.steps.iter().find(|s| s.id == q.task));
        let chosen = step.ok_or_else(gone)?.agent.is_some();
        // Never another AI than the one meant, unless the person gave the task one since.
        if let Some(meant) = q.agent.filter(|a| *a != agent && !chosen) {
            return Err(other(crate::trf!(
                "{} ne peut plus faire cette tâche ; « Reprendre » la confie à {}",
                "{} can no longer do this task; « Resume » gives it to {}",
                meant.label(),
                agent.label()
            )));
        }
        let team = first_team(&self.ws, agent, id, Some(&q.task));
        let account = crate::team_ai::account(agent, id, team).map_err(other)?;
        let five = self.agent_figures(agent, account.as_ref());
        let o = &self.ws.settings.orch;
        let global = o.five_limit(agent);
        let beside = self.running_ceiling_on(agent, account.as_ref());
        let want = draft_ceiling(&d, beside);
        let ceiling = queue_ceiling(want, five.five, o.default_limit, global);
        room(agent, five, o, ceiling).map_err(Refusal::Limit)?;
        let l = Launch {
            mission: &d.mission,
            commits: d.commits,
            step: Some(&q.task),
            ..Launch::new(id, agent, ceiling)
        };
        self.launch_run(ctx, l).map_err(other)
    }

    /// Says in the inbox why a line stopped, or what it waits for.
    fn tell_queue(&mut self, id: &str, next: Option<Next>) {
        let Some(Next::Stop { task, why }) = next else {
            return;
        };
        let Some(line) = self.orch.queue.line(id) else {
            return;
        };
        let stopped = matches!(line.hold, Some(Hold::Stopped(_)));
        let left = line.tasks.iter().filter(|q| q.task != task).count();
        let page = self.ws.page(id);
        let project = page.map(|p| p.display_title()).unwrap_or_default();
        let step = page
            .and_then(|p| p.project.as_ref())
            .and_then(|pr| pr.steps.iter().find(|s| s.id == task))
            .map(|s| crate::richtext::one_line(&s.title, 120));
        let (title, text) = queue_message(&project, step.as_deref(), &why, left, stopped);
        self.ws.notify("info", id, &title, &text, None);
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    /// The session `rec` is over, before its copy is dealt with.
    pub(super) fn queue_ended(&mut self, rec: &crate::model::RunRecord, how: How, work: bool) {
        self.orch.queue.ended(rec, Ended { how, work });
    }

    /// The work of the session `run` wasn't integrated, or its restart was cancelled.
    pub(in crate::app::orch_ui) fn queue_failed(&mut self, run: &str, why: &str) {
        let Some(rec) = self.ws.runs.iter().find(|r| r.id == run).cloned() else {
            return;
        };
        let stop = self.orch.queue.failed(&rec, why.to_string());
        self.writing_as(rec.session(), |app| app.tell_queue(&rec.project, stop));
    }
}

/// The message of a line that stopped (`stopped`), or that waits for a limit: on the task
/// `step`, `left` others behind it.
pub(super) fn queue_message(
    project: &str,
    step: Option<&str>,
    why: &str,
    left: usize,
    stopped: bool,
) -> (String, String) {
    let on = step.map(|s| format!("« {s} » : ")).unwrap_or_default();
    let mut text = format!("{on}{}.", why.trim_end_matches('.'));
    match left {
        0 => {}
        1 => text.push_str(crate::tr!(
            " 1 autre tâche reste dans la file.",
            " 1 other task stays in the queue."
        )),
        _ => text.push_str(&crate::trf!(
            " {left} autres tâches restent dans la file.",
            " {left} other tasks stay in the queue."
        )),
    }
    if stopped {
        text.push_str(crate::tr!(
            " Rien d'autre ne part dans ce projet avant que tu cliques sur « Reprendre », dans son onglet Tâches.",
            " Nothing else starts in this project until you click « Resume », in its Tasks tab."
        ));
        let title = crate::trf!("File de lancement arrêtée : {project}", "Launch queue stopped: {project}");
        return (title, text);
    }
    text.push_str(crate::tr!(
        " La file repart toute seule dès que la limite le permet, avec la même IA et le même compte.",
        " The queue goes on by itself as soon as the limit allows it, with the same AI and account."
    ));
    let title = crate::trf!("File de lancement en attente : {project}", "Launch queue waiting: {project}");
    (title, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_told_from_a_failure() {
        let limited = |s: Stop| stopped_by_limit(&s.text(), (Some(40.0), 20.0), 80.0, 90.0);
        for s in [
            Stop::SubscriptionLimit,
            Stop::Ceiling(40.0),
            Stop::GlobalLimit(80.0),
            Stop::Budget(20.0),
            Stop::WeekReserve(10.0),
        ] {
            assert!(limited(s.clone()), "{s:?}");
        }
        for s in [
            Stop::Asked("arrêtée à la main".into()),
            Stop::Blocked(String::new()),
            Stop::MissionDone,
            Stop::Turns(30),
            Stop::Unmeasured,
            Stop::Dollars(1_000_000),
            Stop::TooLong,
        ] {
            assert!(!limited(s.clone()), "{s:?}");
        }
    }

    #[test]
    fn the_end_of_a_session_is_read_from_what_it_made_of_its_step() {
        let failed = How::Failed { why: "x".into() };
        assert_eq!(how_ended(Some(&StepIssue::Finished), false, 9, "x"), How::Finished);
        assert_eq!(how_ended(None, true, 9, "x"), How::Limit { until: 9 });
        assert_eq!(how_ended(Some(&StepIssue::Interrupted), true, 9, "x"), How::Limit { until: 9 });
        assert_eq!(how_ended(Some(&StepIssue::Interrupted), false, 9, "x"), failed);
        let blocked = StepIssue::Blocked("clé".into());
        assert_eq!(how_ended(Some(&blocked), false, 9, "x"), failed);
    }

    #[test]
    fn the_message_says_the_task_why_and_what_to_do() {
        let (title, text) = queue_message("Site", Some("Menu"), "arrêtée à la main", 2, true);
        assert_eq!(title, "File de lancement arrêtée : Site");
        assert!(text.starts_with("« Menu » : arrêtée à la main. 2 autres tâches restent"), "{text}");
        assert!(text.contains("« Reprendre »"), "{text}");
        let (title, text) = queue_message("Site", None, "limite", 0, false);
        assert_eq!(title, "File de lancement en attente : Site");
        assert!(text.starts_with("limite. La file repart toute seule"), "{text}");
    }
}
