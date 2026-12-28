//! The engine of the sessions: launch, the per-frame loop that moves each one along,
//! limits and measures, the end of a session and the work left in its copy.

use super::*;

mod launch;
mod queue;
pub(super) mod team_pick;
pub(super) use launch::Launch;

// Unix: their terminal runs `cat`.
#[cfg(all(test, unix))]
mod tick_tests;

impl NotesApp {
    /// The Orchestration page, with the terminal of the running session `run` open.
    pub(in crate::app) fn watch_run(&mut self, run: String) {
        self.orch.watching = Some(run);
        self.view = View::Orchestra;
    }

    /// The project's effort level (economy slider) as the launch settings show it: the draft
    /// of the card and the choices kept in the project change together.
    pub(in crate::app) fn project_saving(&self, pid: &str) -> crate::model::Saving {
        self.orch
            .drafts
            .get(pid)
            .map(|d| d.saving)
            .or_else(|| {
                let p = self.ws.page(pid)?.project.as_ref()?;
                Some(p.launch.as_ref().map(|l| l.saving).unwrap_or_default())
            })
            .unwrap_or_default()
    }

    /// Sets the project's effort level for its next sessions (the end of the framing).
    pub(in crate::app) fn set_project_saving(&mut self, pid: &str, s: crate::model::Saving) {
        if let Some(d) = self.orch.drafts.get_mut(pid) {
            d.saving = s;
        }
        let commits = self.ws.settings.orch.allow_commits;
        if let Some(p) = self.ws.page_mut(pid).and_then(|p| p.project.as_mut()) {
            let mut prefs = p.launch.clone().unwrap_or_else(|| default_prefs(commits));
            if prefs.saving == s {
                return;
            }
            prefs.saving = s;
            p.launch = Some(prefs);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// « Veille automatique » (Veille · CVE card): every watched code project is checked
    /// once a day; a check that finds an important vulnerability no step names yet asks for
    /// a fix session (`cve_fix_tick`), unless a session already runs on the project (the
    /// result then waits for it to end). Looked at every 30 seconds.
    pub(super) fn cve_watch_tick(&mut self, ctx: &egui::Context) {
        let key = egui::Id::unique("cve-watch-tick");
        let t = ctx.input(|i| i.time);
        if ctx
            .data(|d| d.get_temp::<f64>(key))
            .is_some_and(|at| t - at < 30.0)
        {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(key, t));
        // One fix request at a time (the button's, or one already asked for).
        if super::watch::fix_pending(ctx) {
            return;
        }
        let now = crate::model::now_ms();
        let busy: Vec<String> = self.orch.runs.iter().map(|r| r.project.clone()).collect();
        let mut fix: Option<super::watch::FixRequest> = None;
        for page in self.ws.pages.iter_mut().filter(|p| !p.trashed) {
            let Some(pr) = page.project.as_mut() else {
                continue;
            };
            let folder = pr.folder.trim().to_string();
            // The watch and its fix sessions stop with their modules, as their switch is
            // hidden with them.
            if !pr.cve_watch
                || !pr.has_module(crate::project::Module::Git)
                || !pr.has_module(crate::project::Module::Autonomous)
                || folder.is_empty()
                || super::watch::checking(&folder)
            {
                continue;
            }
            let last = super::watch::last_result(&folder);
            if let Some((at, urgent)) = &last
                && *at > pr.cve_seen
            {
                if busy.contains(&page.id) {
                    continue;
                }
                pr.cve_seen = *at;
                self.dirty_since.get_or_insert_with(Instant::now);
                let titles: Vec<String> = pr.steps.iter().map(|s| s.title.clone()).collect();
                let new = super::watch::untreated(urgent, &titles);
                if !new.is_empty() && fix.is_none() {
                    fix = Some(super::watch::FixRequest {
                        project: page.id.clone(),
                        findings: new,
                    });
                }
                continue;
            }
            if super::watch::check_due(pr.cve_seen, last.map(|(at, _)| at), now)
                && crate::project::code_kind(&folder, pr.code)
                && !crate::audit::ecosystems(std::path::Path::new(&folder)).is_empty()
            {
                super::watch::start_check(&folder, ctx);
            }
        }
        if let Some(req) = fix {
            super::watch::request_fix(ctx, req);
        }
    }

    /// « Corriger dans une branche fix » (Veille · CVE card): one « Veille CVE » step per
    /// important vulnerability not already listed, then a session on a fix branch, with the
    /// project's own ceiling and AI.
    pub(super) fn cve_fix_tick(&mut self, ctx: &egui::Context) {
        let Some(req) = super::watch::take_fix_request(ctx) else {
            return;
        };
        let Some(pr) = self
            .ws
            .page_mut(&req.project)
            .and_then(|p| p.project.as_mut())
        else {
            return;
        };
        for s in super::watch::fix_steps(&req.findings) {
            let open = pr
                .steps
                .iter()
                .any(|x| x.title == s && x.status != crate::project::StepStatus::Done);
            if !open {
                pr.add_step(&s, "veille");
            }
        }
        let d = Draft::new(Some(pr), true);
        let ceiling_kept = pr.session_ceiling;
        self.dirty_since.get_or_insert_with(Instant::now);
        let o = &self.ws.settings.orch;
        let five = self.project_figures(d.agent, &req.project).five;
        let ceiling = ceiling_choice(ceiling_kept, five, o.default_limit, o.five_limit(d.agent));
        let mission = super::watch::fix_mission(&req.findings);
        let l = Launch {
            mission: &mission,
            fix: true,
            ..Launch::new(&req.project, d.agent, ceiling)
        };
        let n = match self.launch_run(ctx, l) {
            Ok(()) => super::notices::Notice::Info(crate::tr!(
                "Session de correction lancée sur une branche fix : fusionnez-la une fois vérifiée.",
                "Fix session started on a fix branch: merge it once checked."
            ).into()),
            Err(e) => super::notices::Notice::Error(crate::trf!(
                "Tâches « Veille CVE » ajoutées, mais la session n'a pas pu partir : {e}",
                "« CVE watch » tasks added, but the session couldn't start: {e}"
            )),
        };
        self.notice(n);
    }

    /// Closing the window while autonomous sessions run only puts it in the Dock: Orchestra
    /// goes on driving them. Closing it again within a minute quits for real.
    pub(super) fn keep_running_on_close(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        // A copy being merged or discarded: quitting would cut git short and could leave the
        // project's folder half merged. Orchestra closes once it is done; asking again quits.
        if asked && !self.orch.copy_jobs.is_empty() && !self.orch.quit_after_jobs {
            self.orch.quit_after_jobs = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.info(crate::tr!(
                "Une copie est en cours de fusion : Orchestra se fermera dès qu'elle sera finie. Fermez à nouveau pour quitter tout de suite.",
                "A copy is being merged: Orchestra will close as soon as it is done. Close again to quit right away."
            ));
            return;
        }
        if self.orch.quit_after_jobs && self.orch.copy_jobs.is_empty() {
            self.orch.quit_after_jobs = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !asked || self.orch.runs.is_empty() {
            return;
        }
        if self
            .orch
            .close_held
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        self.orch.close_held = Some(Instant::now());
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        let n = self.orch.runs.len();
        let s = crate::i18n::plural(n);
        self.info(crate::trf!(
            "{n} session{s} autonome{s} en cours : Orchestra continue dans le Dock et garde le Mac éveillé. Fermez à nouveau pour quitter et les arrêter.",
            "{n} autonomous session{s} running: Orchestra keeps going in the Dock and keeps the Mac awake. Close again to quit and stop them."
        ));
    }

    /// Once per frame: move every session along, follow the use of the subscription,
    /// write the day's report when it is time.
    /// `window`: called from a frame of the window; else from the conductor, while the
    /// window isn't drawn (its input is then from the last frame: closing isn't read).
    pub(in crate::app) fn orch_tick(&mut self, ctx: &egui::Context, window: bool) {
        if !self.orch.started {
            self.orch.started = true;
            self.first_tick();
        }
        self.usage_tick();
        self.copy_jobs_tick();
        self.resume_tick(ctx);
        self.orch.awake.set(!self.orch.runs.is_empty());
        if window {
            self.keep_running_on_close(ctx);
        }
        self.auto_run(ctx);
        self.cve_watch_tick(ctx);
        self.cve_fix_tick(ctx);
        self.calib_tick(ctx);
        let (paused, finished) = self.move_runs(ctx);
        self.notify_paused(paused);
        // Finished sessions: report, inbox, then close the terminal.
        for (i, why, summary) in finished.into_iter().rev() {
            if matches!(self.orch.runs[i].phase, Phase::Closing(_)) {
                self.orch.runs.remove(i);
                continue;
            }
            self.finish_run(i, &why, &summary);
        }
        self.merge_to_main(ctx);
        self.queue_tick(ctx);
        self.mark_busy_copies();
        if !self.orch.runs.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.daily_tick();
    }

    /// Once per launch of Orchestra: what the last one left (sessions cut short, history
    /// too long, copies of no use).
    fn first_tick(&mut self) {
        // Sessions that were running when Orchestra closed.
        let mut cut = vec![];
        for r in self.ws.runs.iter_mut().filter(|r| r.outcome.is_empty()) {
            r.outcome = crate::tr!(
                "interrompue (Orchestra fermé)",
                "interrupted (Orchestra closed)"
            )
            .into();
            r.ended = r.ended.max(r.started);
            cut.push(r.clone());
        }
        for r in cut {
            self.end_run_step(&r, &StepIssue::Interrupted);
        }
        // The history only grows: the oldest sessions nothing needs any more go, and
        // their Craft previews with them.
        let before: Vec<String> = self.ws.runs.iter().map(|r| r.id.clone()).collect();
        if auto::trim_runs(&mut self.ws.runs, auto::KEEP_RUNS, |w| {
            std::path::Path::new(w).exists()
        }) > 0
        {
            self.dirty_since.get_or_insert_with(Instant::now);
            for id in before
                .iter()
                .filter(|id| !self.ws.runs.iter().any(|r| r.id == **id))
            {
                if let Some(dir) = crate::previews::dir(id) {
                    let _ = std::fs::remove_dir_all(dir);
                }
            }
        }
        // Copies no session needs any more (merged, discarded, or forgotten): removed
        // if they hold nothing uncommitted, their branches kept. The copies of every space
        // are together: the main window alone does it, knowing the sessions of them all.
        let main = self.windows.main();
        if main && let Some(others) = crate::space::other_runs() {
            let runs: Vec<_> = self.ws.runs.iter().cloned().chain(others).collect();
            auto::clean_copies_later(auto::stale_copies(&runs));
        }
        // The finished sessions still waiting on a copy: it goes, with its branch, if its
        // work got into the project another way (merged by hand) or if there was none.
        for r in self.ws.runs.iter().filter(|r| {
            r.closed.is_empty()
                && r.resume_at == 0
                && auto::own_branch(r)
                && std::path::Path::new(&r.worktree).is_dir()
        }) {
            self.orch.to_main.push(r.id.clone());
            self.orch.tidy.insert(r.id.clone());
        }
        // And what the copies already gone built, a removal cut short included.
        if main {
            crate::cargo_share::clean_later();
        }
    }

    /// Developer aid: ORCHESTRA_AUTO_RUN=<project id> starts a session once Claude Code is
    /// seen, once per launch of Orchestra.
    fn auto_run(&mut self, ctx: &egui::Context) {
        static AUTO_RUN_DONE: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if let Ok(pid) = std::env::var("ORCHESTRA_AUTO_RUN")
            && !pid.is_empty()
            && self.orch.runs.is_empty()
            && self.ais.plugged().contains(&crate::setup::Ai::ClaudeCode)
            && !AUTO_RUN_DONE.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            let o = &self.ws.settings.orch;
            let five = self.project_figures(Agent::ClaudeCode, &pid).five;
            let l = ceiling_choice(None, five, o.default_limit, o.five_limit(Agent::ClaudeCode));
            if let Err(e) = self.launch_run(ctx, Launch::new(&pid, Agent::ClaudeCode, l)) {
                eprintln!("auto-run : {e}");
            }
        }
    }

    /// Move every running session along (`Tick::advance`): those that paused and those that
    /// ended during this frame.
    fn move_runs(&mut self, ctx: &egui::Context) -> (Vec<Paused>, Vec<Finished>) {
        let now = Instant::now();
        let limits = self.ws.settings.orch.clone();
        let figures = self.figures_by_meter();
        let mut tick = Tick {
            ws: &mut self.ws,
            dirty_since: &mut self.dirty_since,
            ctx,
            now,
            pause: limits.pause_for_answer,
            paused: vec![],
            finished: vec![],
        };
        for (i, r) in self.orch.runs.iter_mut().enumerate() {
            let screen = r.term.text();
            let h = hash(&screen);
            if h != r.screen_hash {
                r.screen_hash = h;
                r.screen_changed = now;
            }
            let seen = Seen {
                i,
                screen,
                idle: r.screen_changed.elapsed(),
                fig: figures.get(&r.meter()).copied().unwrap_or_default(),
                global: limits.five_limit(r.agent),
                week_limit: limits.week_limit_of(r.agent),
            };
            tick.advance(r, &seen);
        }
        (tick.paused, tick.finished)
    }

    /// Tell the person, in the inbox, which sessions wait for them.
    fn notify_paused(&mut self, paused: Vec<Paused>) {
        for (project, title, why) in paused {
            // With the responder: the question comes to the inbox by itself if it can't answer.
            let asked = |m: &crate::model::InboxMsg| m.project == project && m.waits_for_person();
            if why == Wait::Question && !self.ws.inbox.iter().any(asked) {
                continue;
            }
            let silent = self
                .orch
                .runs
                .iter()
                .find(|r| why == Wait::Silent && r.project == project && r.title == title)
                .map(|r| format!("\n\n{}", r.silent))
                .unwrap_or_default();
            self.ws.notify(
                "info",
                &project,
                &waiting_title(&title),
                &format!("{}{silent}", why.label()),
                None,
            );
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }
}

/// A session that just paused: its project, its title, what it waits for.
type Paused = (String, String, Wait);

/// A session that just ended: its place in `Orch::runs`, why, and its summary.
type Finished = (usize, String, String);

/// A turn longer than this is watched while it runs (`Tick::cut_turn`).
const LONG_TURN: Duration = Duration::from_secs(25 * 60);

/// One frame of the sessions: what moving each of them along needs of the app, and what
/// comes of it.
struct Tick<'a> {
    ws: &'a mut crate::model::Workspace,
    dirty_since: &'a mut Option<Instant>,
    ctx: &'a egui::Context,
    now: Instant,
    /// A question pauses the session until the person answers (a setting).
    pause: bool,
    paused: Vec<Paused>,
    finished: Vec<Finished>,
}

/// What a frame sees of one session.
struct Seen {
    /// Its place in `Orch::runs`.
    i: usize,
    screen: String,
    /// How long nothing has been drawn on the screen.
    idle: Duration,
    /// The subscription it works on; none read (an agent that tells nothing): no figures,
    /// and the session stops as unmeasured.
    fig: Figures,
    /// The limits of its own AI, on its own subscription: 5 hours, and the week.
    global: f32,
    week_limit: f32,
}

impl Tick<'_> {
    fn finish(&mut self, s: &Seen, why: String, summary: String) {
        self.finished.push((s.i, why, summary));
    }

    fn pause(&mut self, r: &mut LiveRun, why: Wait) {
        r.pause(why);
        self.paused.push((r.project.clone(), r.title.clone(), why));
    }

    /// The steps of the session's project, as they stand now.
    fn steps(&self, r: &LiveRun) -> Vec<crate::project::Step> {
        self.ws
            .page(&r.project)
            .and_then(|p| p.project.as_ref())
            .map(|pr| pr.steps.clone())
            .unwrap_or_default()
    }

    /// Move one session along, by the phase it is in.
    fn advance(&mut self, r: &mut LiveRun, s: &Seen) {
        if r.term.exited() && !matches!(r.phase, Phase::Closing(_)) {
            let why = r
                .stop
                .clone()
                .unwrap_or_else(|| crate::trf!("{} s'est arrêté", "{} stopped", r.agent.label()));
            self.finish(s, why, String::new());
            return;
        }
        r.reader
            .poll(r.agent, std::path::Path::new(&r.worktree), r.since);
        if r.agent.headless() && note_model_swap(&mut self.ws.runs, &r.id, &r.reader.model_swap) {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        if !r.reader.previews.is_empty()
            && let Some(dir) = crate::previews::dir(&r.id)
        {
            for image in std::mem::take(&mut r.reader.previews) {
                // A preview that can't be written is only missing from the card.
                let _ = crate::previews::save(&dir, &image);
            }
        }
        match r.phase {
            Phase::Starting(t) => self.starting(r, s, t),
            Phase::Typed(t) => self.typed(r, s, t),
            Phase::Denied(t) => self.denied(r, t),
            Phase::Working(t) | Phase::Summary(t) => self.running(r, s, t),
            // Paused by hand: until « Reprendre », or « Arrêter » (the summary follows).
            Phase::Waiting if r.waiting == Some(Wait::Hand) => {
                if !r.hold.asked || r.stop.is_some() {
                    self.end_hold(r);
                }
            }
            // Paused: nothing moves until the person answers, then the AI goes on.
            Phase::Waiting => {
                let left =
                    crate::model::question_pending(&self.ws.inbox, &r.project, r.started_wall);
                if r.answered(&s.screen, s.idle, left) {
                    r.resume(self.ws);
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            }
            Phase::Verifying => self.verifying(r),
            Phase::Closing(t) => {
                if t.elapsed() > Duration::from_secs(3) || r.term.exited() {
                    self.finish(s, String::new(), String::new());
                }
            }
        }
    }

    /// The agent is starting: once its screen is still, its prompt is typed.
    fn starting(&mut self, r: &mut LiveRun, s: &Seen, t: Instant) {
        if t.elapsed() > Duration::from_secs(90) {
            let why = crate::tr!("Claude Code n'a pas démarré", "Claude Code didn't start");
            self.finish(s, why.into(), String::new());
        } else if t.elapsed() > Duration::from_secs(3) && s.idle > Duration::from_millis(2500) {
            // A headless agent's loop asks nothing: its screen is never a question.
            let seen = if r.agent.headless() {
                Screen::Other
            } else {
                auto::read_screen(&s.screen)
            };
            match seen {
                Screen::Trust if auto::folder_trusted(&r.root) => {
                    // The person already trusts this repository in Claude Code;
                    // the copy is the same repository, in a new folder.
                    r.term.write(b"\r");
                    r.screen_changed = self.now;
                }
                // The person decides, in the terminal.
                Screen::Trust if self.pause => self.pause(r, Wait::Trust),
                Screen::Trust => {
                    // Never accept for them: it would turn on the repository's
                    // hooks, MCP servers and settings.
                    r.term.write(b"\x1b");
                    let why = crate::trf!(
                        "Claude Code demande si le dossier est sûr ; ouvrez-le une fois dans « {} » et acceptez, puis relancez",
                        "Claude Code asks whether the folder is safe; open it once in « {} » and accept, then start again",
                        r.root
                    );
                    self.finish(s, why, String::new());
                }
                // The model of this step first, then its prompt once the agent
                // is ready again.
                _ if r.switch_model.is_some() => {
                    let m = r.switch_model.take().unwrap_or_default();
                    r.term.paste(&format!("/model {m}"));
                    r.term.write(b"\r");
                    r.phase = Phase::Starting(self.now);
                    r.screen_changed = self.now;
                }
                _ => {
                    if let Some(text) = r.next.take() {
                        let comments = self.comments_note(r);
                        r.send(&format!("{comments}{text}"));
                        r.phase = Phase::Typed(self.now);
                    }
                }
            }
        }
    }

    /// A prompt was just typed: Enter, and the turn begins.
    fn typed(&mut self, r: &mut LiveRun, s: &Seen, t: Instant) {
        if t.elapsed() > Duration::from_millis(500) {
            if !r.agent.headless() {
                r.term.write(b"\r");
            }
            r.reader.turn_over = false;
            r.nudged = false;
            r.week_at_turn = s.fig.week;
            r.phase = if r.summarizing {
                Phase::Summary(self.now)
            } else {
                Phase::Working(self.now)
            };
            // After a silence, the card goes on saying it until the turn ends.
            if std::mem::take(&mut r.silent).is_empty() {
                r.last_line = if r.summarizing {
                    crate::tr!("Rédige son compte rendu…", "Writing its summary…").into()
                } else {
                    turn_running(r.turns)
                };
            }
        }
    }

    /// Esc was sent to a question: the note to the AI follows.
    fn denied(&mut self, r: &mut LiveRun, t: Instant) {
        if t.elapsed() > Duration::from_millis(1500) {
            r.send(if r.silent.is_empty() {
                auto::denied_prompt()
            } else {
                auto::silent_prompt()
            });
            r.phase = Phase::Typed(self.now);
        }
    }

    /// A turn runs since `t` (the summary is one too): see what holds it up, or that it is over.
    fn running(&mut self, r: &mut LiveRun, s: &Seen, t: Instant) {
        if self.limit_reached(r, s) || self.held_up(r, s) {
            return;
        }
        // The prompt didn't go: press Enter once more.
        if !r.nudged
            && !r.agent.headless()
            && t.elapsed() > Duration::from_secs(60)
            && r.reader
                .last_growth
                .is_none_or(|g| g.elapsed() > t.elapsed())
        {
            r.term.write(b"\r");
            r.nudged = true;
        }
        let quiet = r
            .reader
            .last_growth
            .is_some_and(|g| g.elapsed() > Duration::from_secs(2));
        let over = r.reader.turn_over && quiet && s.idle > Duration::from_millis(1500);
        let headless = r.agent.headless();
        let summary = matches!(r.phase, Phase::Summary(_));
        let cut = if over || summary {
            None
        } else {
            self.cut_turn(r, s, t)
        };
        let summary_late = summary && !over && t.elapsed() > Duration::from_secs(300);
        if !over && cut.is_none() && !summary_late {
            return;
        }
        if !over {
            // Ctrl-C or Esc.
            r.term.write(if headless { b"\x03" } else { b"\x1b" });
        }
        // The headless run failed without an answer (not signed in, Vibe
        // missing or broken…): the next prompts would fail the same way.
        if over
            && headless
            && r.reader.last_text.trim().is_empty()
            && let Some(code) = r.reader.exit_code.filter(|c| *c != 0 && *c != 3)
        {
            let why = crate::trf!(
                "{} s'est arrêté sans réponse (code {code}) ; voir son terminal",
                "{} stopped without an answer (code {code}); see its terminal",
                r.agent.label()
            );
            r.stop = Some(why.clone());
            self.finish(s, why, String::new());
            return;
        }
        if summary {
            let text = if over {
                r.reader.last_text.clone()
            } else {
                String::new()
            };
            let why = r
                .stop
                .clone()
                .unwrap_or_else(|| crate::tr!("terminée", "finished").into());
            self.finish(s, why, text);
            return;
        }
        // A step finished: its checks first; the turn's end is dealt with
        // once they are over.
        if over && let Some(check) = start_check(self.ws, r, self.ctx) {
            r.check = Some(check);
            r.phase = Phase::Verifying;
            self.dirty_since.get_or_insert_with(Instant::now);
            return;
        }
        self.end_turn(r, s, cut);
    }

    /// Why a turn running since `t` is cut before its end. However long, it goes on while
    /// the AI writes to its session; but past `LONG_TURN` the limits, otherwise checked
    /// between two turns, are checked during it.
    fn cut_turn(&self, r: &LiveRun, s: &Seen, t: Instant) -> Option<Stop> {
        // Vibe cuts itself at 25 min (`--time-limit`): leave it the time to.
        let long = if r.agent.headless() {
            LONG_TURN + Duration::from_secs(5 * 60)
        } else {
            LONG_TURN
        };
        if t.elapsed() <= long {
            return None;
        }
        stop_reason(&TurnEnd {
            too_long: r.reader.last_growth.is_none_or(|g| g.elapsed() > long),
            // No figure to check the limits with: such a turn can't go on unwatched.
            turns: r.turns.max(2),
            max_turns: u32::MAX,
            // What is left of this turn, not a whole one more.
            week_turn: 0.0,
            ..self.turn_end(r, s, Signal::Continue)
        })
    }

    /// Where the session stands against its limits, for `stop_reason`.
    fn turn_end(&self, r: &LiveRun, s: &Seen, signal: Signal) -> TurnEnd {
        TurnEnd {
            asked: r.stop.clone(),
            too_long: false,
            endless_end: None,
            signal,
            blocked_why: String::new(),
            endless: r.endless.is_some(),
            pct: r.window_pct,
            limit: r.limit,
            ceiling: r.ceiling,
            five: s.fig.five,
            global: s.global,
            week: s.fig.week,
            week_limit: s.week_limit,
            week_turn: r.week_turn,
            // Its dollars are a measure of their own in API mode.
            measured: r.measured || r.budget_micro.is_some(),
            turns: r.turns,
            max_turns: r.max_turns,
            spent_micro: r.reader.cost_micro,
            budget_micro: r.budget_micro,
        }
    }

    /// Claude Code's own limit is reached: no turn goes through until it resets, and the
    /// session ends (true).
    fn limit_reached(&mut self, r: &mut LiveRun, s: &Seen) -> bool {
        // Said in the session file, or only on the screen (still for a while, so
        // the AI isn't at work, and the message in its last lines).
        let on_screen = (s.idle > Duration::from_secs(30) && !r.reader.turn_over)
            .then(|| last_lines(&s.screen, 12))
            .filter(|tail| auto::is_limit_message(tail));
        let Some(msg) = r.reader.limit_hit.clone().or(on_screen) else {
            return false;
        };
        let now_ms = crate::model::wall_ms();
        let reset = auto::limit_reset(&msg, now_ms)
            .or(if s.fig.week.is_some_and(|w| w >= 99.0) {
                s.fig.week_reset
            } else {
                s.fig.five_reset
            })
            .filter(|&t| t > now_ms)
            // Unknown: try again in an hour; still limited, it stops again.
            .unwrap_or(now_ms + 3_600_000);
        r.quota_reset = Some(reset);
        let why = Stop::SubscriptionLimit.text();
        r.stop = Some(why.clone());
        // No summary: Claude Code would refuse it too.
        self.finish(s, why, String::new());
        true
    }

    /// The agent asks for a permission, or went silent: the session pauses, or the question
    /// is refused (true).
    fn held_up(&mut self, r: &mut LiveRun, s: &Seen) -> bool {
        // While Claude Code works, its spinner redraws the screen every second: a
        // screen still for minutes, with nothing written to the session either, is
        // a question we didn't recognise. Answer it like a permission.
        let frozen = s.idle > Duration::from_secs(180)
            && !r.reader.turn_over
            && r.reader
                .last_growth
                .is_none_or(|g| g.elapsed() > Duration::from_secs(180));
        // A headless agent refuses by itself what needs an approval, and its screen
        // stays still while it works (its answer is shown at the end of the run).
        let asks = auto::read_screen(&s.screen) == Screen::Permission;
        if r.agent.headless() || !((asks && s.idle > Duration::from_millis(800)) || frozen) {
            return false;
        }
        // A still screen with no question we know: say the silence, not a
        // refusal.
        if !asks {
            r.silent = silent_note(&s.screen, &r.reader.last_text);
        }
        if self.pause {
            self.pause(r, if asks { Wait::Permission } else { Wait::Silent });
            return true;
        }
        r.term.write(b"\x1b");
        if asks {
            r.denials += 1;
            r.last_line = refused_line();
        } else {
            r.last_line = r.silent.clone();
        }
        r.phase = Phase::Denied(self.now);
        true
    }

    /// A turn is over, or was cut (`cut`: why): count it, then stop the session, pause it or
    /// send the AI on.
    fn end_turn(&mut self, r: &mut LiveRun, s: &Seen, cut: Option<Stop>) {
        r.turns += 1;
        // What this turn took from the week (a reset in between counts for nothing).
        if let (Some(a), Some(b)) = (r.week_at_turn, s.fig.week)
            && b >= a
        {
            r.week_turn = r.week_turn.max(b - a);
        }
        if !r.person_ships {
            auto::push_copy_later(r.project.clone(), r.worktree.clone());
        }
        let mut sig = auto::signal(&r.reader.last_text);
        r.last_line = crate::richtext::one_line(&auto::strip_markers(&r.reader.last_text), 140);
        // Steps the person added during the turn: the AI hasn't seen them, so
        // its « nothing left » doesn't stop the session; it is sent on to them.
        let steps_now = self.steps(r);
        let fresh = fresh_steps(&r.steps_at_turn, &steps_now);
        if sig == Signal::Done && !fresh.is_empty() {
            sig = Signal::Continue;
        }
        // Nor has it seen the comments on its diff that wait for the next turn: they are
        // work, even for an AI that had nothing left or was blocked.
        if self.ws.has_queued_comments(&r.id) {
            sig = Signal::Continue;
        }
        // A failed check: what the AI said before it (done, blocked) no
        // longer holds; it gets the error first.
        if r.redo.is_some() {
            sig = Signal::Continue;
        }
        r.steps_at_turn = steps_now.iter().map(|s| s.id.clone()).collect();
        // What this turn used goes to the steps it worked on (calibration).
        r.note_use(&steps_now);
        // A step finished during this turn: the next starts a new conversation.
        let done_now = steps_since(&r.steps_at_start, &steps_now).done.len() as u32;
        let step_finished = done_now > r.steps_done;
        r.steps_done = done_now;
        // Started before the window's figure was known: its ceiling now.
        if r.ceiling.is_none() {
            r.ceiling = ceiling_from(s.fig.five, r.window_pct, r.limit, s.global);
        }
        r.done_streak = if sig == Signal::Done {
            r.done_streak + 1
        } else {
            0
        };
        let stop = cut.or_else(|| {
            stop_reason(&TurnEnd {
                endless_end: self.endless_end(r),
                blocked_why: if sig == Signal::Blocked {
                    auto::block_reason(&r.reader.last_text)
                } else {
                    String::new()
                },
                ..self.turn_end(r, s, sig)
            })
        });
        // Stopped by a quota: when it resets, to start again then.
        match stop.as_ref().map(Stop::quota) {
            Some(Quota::FiveHours) => r.quota_reset = s.fig.five_reset,
            Some(Quota::Week) => r.quota_reset = s.fig.week_reset,
            _ => {}
        }
        let reason = stop.map(|s| s.text());
        // The person asked for a pause: a limit or the end of the mission still stops the
        // session. Not told in the inbox: they know.
        if r.hold.asked && reason.is_none() {
            r.hold.step_finished = step_finished;
            r.hold.note = new_steps_note(&fresh);
            r.pause(Wait::Hand);
            return;
        }
        // A question to the person still unanswered: wait for it rather
        // than send the AI on.
        if reason.is_none() && self.question_left(r) {
            self.pause(r, Wait::Question);
            return;
        }
        self.next_prompt(r, reason, step_finished, &new_steps_note(&fresh));
    }

    /// A question to the person holds the session: still unanswered, and the setting says to
    /// wait for it.
    fn question_left(&self, r: &LiveRun) -> bool {
        self.pause && crate::model::question_pending(&self.ws.inbox, &r.project, r.started_wall)
    }

    /// The pause by hand is over (« Reprendre » or « Arrêter »): what the end of the turn
    /// would have done without it.
    fn end_hold(&mut self, r: &mut LiveRun) {
        let away = crate::model::wall_ms().saturating_sub(r.paused_wall);
        r.paused_ms += away;
        r.waiting = None;
        let hold = std::mem::take(&mut r.hold);
        if r.stop.is_none() {
            if self.question_left(r) {
                self.pause(r, Wait::Question);
                return;
            }
            // Past the cache's life, a new conversation costs less, as after a question
            // (a finished step opens one anyway).
            if fresh_after_pause(away) && (r.redo.is_some() || !hold.step_finished) {
                r.conversation_after_pause(&hold.note, self.now);
                return;
            }
        }
        self.next_prompt(r, r.stop.clone(), hold.step_finished, &hold.note);
    }

    /// Endless mode: its own end conditions replace [[FINI]] and the turn limit.
    fn endless_end(&self, r: &LiveRun) -> Option<String> {
        let c = r.endless.as_ref()?;
        let p = steps_since(&r.steps_at_start, &self.steps(r));
        // Steps the AI added itself and hasn't done yet.
        let added_open = p.added_open;
        if auto::too_many_self_steps(added_open) {
            return Some(crate::trf!(
                "l'IA a ajouté {added_open} étapes sans les faire",
                "the AI added {added_open} steps without doing them"
            ));
        }
        c.reached(
            crate::model::wall_ms().saturating_sub(r.started_wall),
            p.done.len() as u32,
            r.turns,
            r.done_streak,
        )
    }

    /// What the AI is told after a turn: to write its summary (`reason`: the session stops),
    /// to repair what failed its checks, to take the next step in a new conversation
    /// (`step_finished`), or to go on. `note`: the steps the person just added.
    fn next_prompt(
        &mut self,
        r: &mut LiveRun,
        reason: Option<String>,
        step_finished: bool,
        note: &str,
    ) {
        match reason {
            Some(why) => {
                r.stop = Some(why.clone());
                r.summarizing = true;
                r.redo = None;
                r.send(&auto::summary_prompt(&r.project, &why));
            }
            // In the same conversation, which knows the work to repair.
            None if r.redo.is_some() => {
                let redo = r.redo.take().unwrap_or_default();
                let comments = self.comments_note(r);
                r.send(&format!("{comments}{note}{redo}"));
            }
            None if step_finished => {
                self.choose_model(r);
                r.new_conversation(auto::fresh_conversation_note(false), note, self.now);
                return;
            }
            None => {
                let next = if r.endless.is_some() {
                    auto::endless_prompt(r.endless.as_ref().is_some_and(|c| !c.when_done))
                } else {
                    auto::continue_prompt()
                };
                let comments = self.comments_note(r);
                r.send(&format!("{comments}{note}{next}"));
            }
        }
        r.phase = Phase::Typed(self.now);
    }

    /// The person's comments on the diff that waited for this turn, put before its prompt
    /// and sent from now on.
    fn comments_note(&mut self, r: &LiveRun) -> String {
        let note = comments_note(self.ws, &r.id);
        if !note.is_empty() {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        note
    }

    /// The next step's model, chosen again for it.
    fn choose_model(&mut self, r: &mut LiveRun) {
        let planning = r.endless.as_ref().is_some_and(|c| !c.when_done);
        let switch = match (
            self.ws.page(&r.project).and_then(|p| p.project.as_ref()),
            self.ws.runs.iter().find(|x| x.id == r.id),
        ) {
            (Some(pr), Some(rec)) => crate::catalog::step_model(
                pr,
                r.agent,
                &rec.mission,
                pr.launch.as_ref().map(|l| l.saving).unwrap_or_default(),
                planning,
                &rec.model,
                &[(r.agent, crate::catalog::available(r.agent))],
                &crate::store::computer_id(),
                crate::model::now_ms(),
            ),
            _ => None,
        };
        if let Some((model, why)) = switch
            && let Some(rec) = self.ws.runs.iter_mut().find(|x| x.id == r.id)
        {
            rec.model = model.clone();
            rec.model_reason = why;
            r.switch_model = Some(model);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// The checks of a finished step run: once over, back to the end of the turn.
    fn verifying(&mut self, r: &mut LiveRun) {
        let Some(outcome) = r.check.as_ref().and_then(|c| c.job.poll()) else {
            if let Some(c) = r.check.as_mut()
                && c.job.queued() != c.queued
            {
                c.queued = !c.queued;
                r.last_line = checking_text(&c.labels, c.queued);
            }
            return;
        };
        if let Some(CheckEnd { line, failed }) = end_check(self.ws, r, Some(outcome)) {
            if let Some(failed) = &failed {
                // The error goes back to the AI, unless it has had its tries:
                // the session then stops at this turn's end.
                if failed.tries >= crate::verify::TRIES {
                    let why = checks_failed_text(&failed.failure.command);
                    r.stop.get_or_insert(why);
                } else if !failed.steps.is_empty() {
                    let ids: Vec<&str> = failed.steps.iter().map(String::as_str).collect();
                    r.redo = Some(auto::check_failed_prompt(&ids, &failed.failure));
                }
                self.ws.notify(
                    "erreur",
                    &r.project,
                    &crate::trf!(
                        "Vérification en échec sur {}",
                        "Check failed on {}",
                        r.title
                    ),
                    &line,
                    None,
                );
            }
            r.last_line = line;
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        // Back to the end of the turn, with a fresh clock; nothing to type.
        r.phase = Phase::Working(self.now);
        r.nudged = true;
    }
}

impl NotesApp {
    /// Sessions stopped by a quota start again by themselves once it has reset.
    pub(super) fn resume_tick(&mut self, ctx: &egui::Context) {
        if self
            .orch
            .resume_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(20))
        {
            return;
        }
        self.orch.resume_checked = Some(Instant::now());
        let now = crate::model::wall_ms();
        if !self.ws.settings.orch.auto_resume {
            return;
        }
        let running: Vec<&str> = self.orch.runs.iter().map(|r| r.project.as_str()).collect();
        let due = crate::model::due_resumes(&self.ws.runs, now, &running);
        for i in due {
            let rec = self.ws.runs[i].clone();
            // Once only: a failure doesn't try again every 20 seconds.
            for x in self.ws.runs.iter_mut().filter(|x| x.project == rec.project) {
                x.resume_at = 0;
            }
            self.dirty_since.get_or_insert_with(Instant::now);
            // Its mockups came before the limit: the person's turn, nothing to start again.
            let pr = self.ws.page(&rec.project).and_then(|p| p.project.as_ref());
            if pr.is_some_and(|pr| pr.steps.iter().any(|s| s.id == rec.step && s.awaiting_choice())) {
                continue;
            }
            // The same ceiling as before (the window has reset since); older records without
            // one: the same share, from the window's figure now.
            // The same AI as before (named by its label in the record).
            let agent = agent_of(&rec);
            let five = self.project_figures(agent, &rec.project).five;
            let o = &self.ws.settings.orch;
            let ceiling = if rec.ceiling > 0.0 {
                rec.ceiling
            } else {
                let share = if rec.limit > 0.0 {
                    rec.limit
                } else {
                    o.default_limit
                };
                ceiling_choice(None, five, share, o.five_limit(agent))
            };
            let step = Some(rec.step.as_str()).filter(|s| !s.is_empty());
            let started = resumes_on_its_account(&self.ws, &rec).and_then(|()| {
                self.launch_run(
                    ctx,
                    Launch {
                        project: &rec.project,
                        mission: &rec.mission,
                        ceiling,
                        commits: rec.commits_allowed,
                        endless: rec.endless.clone(),
                        agent,
                        fix: rec.branch.contains("/auto-fix-"),
                        model: &rec.model,
                        step,
                        person_ships: rec.person_ships,
                    },
                )
            });
            match started {
                Ok(()) => self.ws.notify(
                    "info",
                    &rec.project,
                    &crate::trf!("Reprise automatique sur {}", "Automatic restart on {}", rec.title),
                    crate::tr!("Le quota est revenu : la session autonome repart avec la même mission.", "The quota is back: the autonomous session starts again with the same mission."),
                    None,
                ),
                Err(e) => {
                    self.end_run_step(&rec, &StepIssue::Interrupted);
                    self.ws.notify(
                        "erreur",
                        &rec.project,
                        &crate::trf!("Reprise automatique impossible sur {}", "Couldn't restart {} automatically", rec.title),
                        &e,
                        None,
                    );
                }
            }
        }
    }

    /// Follow the figures of Claude Code's usual account; share each rise of the 5-hour window
    /// between its running sessions by the tokens each used since the last reading.
    pub(super) fn usage_tick(&mut self) {
        if self
            .orch
            .usage_polled
            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return;
        }
        self.orch.usage_polled = Some(Instant::now());
        self.other_meters_tick();
        // A window that has reset is dropped by read(): its old figure is forgotten too, so a
        // limit reached before the reset doesn't block what follows. A reading that fails
        // keeps the last figures until their reset (never taken for 0 %); tried again in 3 s.
        let u = crate::usage::read(None);
        let now = crate::model::now_ms();
        let last = Figures {
            five: self.orch.five,
            week: self.orch.week,
            five_reset: self.orch.five_reset,
            week_reset: self.orch.week_reset,
        };
        let f = last.merged(u.as_ref().map(Figures::of), now);
        (
            self.orch.five,
            self.orch.week,
            self.orch.five_reset,
            self.orch.week_reset,
        ) = (f.five, f.week, f.five_reset, f.week_reset);
        if u.as_ref().is_some_and(|u| u.five().is_some()) {
            self.orch.unmeasured_since = None;
        } else {
            self.orch.unmeasured_since.get_or_insert(now);
        }
        let Some(u) = u else { return };
        if self.orch.history_at != u.at {
            self.orch.history_at = u.at;
            let h = crate::usage::record(&u);
            self.orch.day_total = crate::usage::day_total(&h, now);
            self.orch.day_week = crate::usage::day_week_used(&h, now);
        }
        // Only a fresh figure is shared between the sessions.
        let Some(five) = u.five().cloned() else {
            return;
        };
        apply_reading(
            &mut self.orch.runs,
            &usual_claude(),
            &mut self.orch.last_reading,
            u.at,
            &five,
        );
    }

    /// The same for the other subscriptions that have sessions running and tell their figures
    /// (Codex, Vibe's monthly budget, an added account of Claude Code); those that tell none
    /// (Gemini) stay unmeasured, so their sessions stop (`Stop::Unmeasured`) rather than run
    /// with no ceiling.
    pub(super) fn other_meters_tick(&mut self) {
        let mut meters: Vec<Meter> = vec![];
        for m in self.orch.runs.iter().map(LiveRun::meter) {
            if m != usual_claude() && crate::usage::reports_usage(m.0) && !meters.contains(&m) {
                meters.push(m);
            }
        }
        self.orch.others.retain(|m, _| meters.contains(m));
        let now = crate::model::now_ms();
        for m in meters {
            // As for Claude Code: a failed reading keeps the last figures until their reset. An
            // account that can't be found is one, never the usual account's figures.
            let u = match m.1.as_str() {
                "" => crate::usage::read_for(m.0, None),
                id => crate::accounts::added(m.0, id)
                    .ok()
                    .and_then(|a| crate::usage::read_for(m.0, Some(&a))),
            };
            let last = self.orch.others.get(&m).copied().unwrap_or_default();
            let f = last.merged(u.as_ref().map(Figures::of), now);
            if f == Figures::default() {
                self.orch.others.remove(&m);
            } else {
                self.orch.others.insert(m.clone(), f);
            }
            let Some(u) = u else { continue };
            // Its 5-hour window, or the month of its budget (Mistral Vibe).
            if let Some(five) = u.measured() {
                let mut last = self.orch.others_reading.get(&m).copied();
                apply_reading(&mut self.orch.runs, &m, &mut last, u.at, five);
                if let Some(l) = last {
                    self.orch.others_reading.insert(m, l);
                }
            }
        }
    }

    /// The figures of an agent's subscription on this account (None: its usual one): as
    /// followed for its running sessions, else read now; none for an agent that tells none.
    pub(super) fn agent_figures(
        &self,
        agent: Agent,
        account: Option<&crate::accounts::Account>,
    ) -> Figures {
        if let Some(f) = self.figures_by_meter().get(&meter_of(agent, account)) {
            return *f;
        }
        crate::usage::read_for(agent, account)
            .map(|u| Figures::of(&u))
            .unwrap_or_default()
    }

    /// `agent_figures` on the account `project`'s next session with this AI works on; none
    /// when that account can't be used, which the start then says.
    pub(super) fn project_figures(&self, agent: Agent, project: &str) -> Figures {
        session_account(agent, project)
            .map(|a| self.agent_figures(agent, a.as_ref()))
            .unwrap_or_default()
    }

    /// The same without reading the AI's files (asked for at every frame): as followed for its
    /// running sessions, else an added account's as last read for the sidebar.
    pub(super) fn known_figures(&self, agent: Agent, project: &str) -> Figures {
        session_account(agent, project)
            .map(|a| self.known_figures_on(agent, a.as_ref()))
            .unwrap_or_default()
    }

    /// `known_figures` on this account (None: the AI's usual one).
    pub(super) fn known_figures_on(
        &self,
        agent: Agent,
        account: Option<&crate::accounts::Account>,
    ) -> Figures {
        let meter = meter_of(agent, account);
        if let Some(f) = self.figures_by_meter().get(&meter) {
            return *f;
        }
        self.ais
            .on_accounts
            .iter()
            .find(|(a, _)| a.agent == agent && a.id == meter.1)
            .and_then(|(_, u)| u.as_ref().map(Figures::of))
            .unwrap_or_default()
    }

    /// The figures each session is measured and stopped on: those of its own subscription.
    pub(super) fn figures_by_meter(&self) -> HashMap<Meter, Figures> {
        let mut m = self.orch.others.clone();
        m.insert(
            usual_claude(),
            Figures {
                five: self.orch.five,
                week: self.orch.week,
                five_reset: self.orch.five_reset,
                week_reset: self.orch.week_reset,
            },
        );
        m
    }

    /// Merge into main the finished sessions of projects that allow it, once closed, in
    /// the background; one waits while another copy of its project is being dealt with.
    pub(super) fn merge_to_main(&mut self, ctx: &egui::Context) {
        let ready: Vec<String> = self
            .orch
            .to_main
            .iter()
            .filter(|id| !self.orch.runs.iter().any(|r| &r.id == *id))
            .cloned()
            .collect();
        for id in ready {
            let Some(rec) = self.ws.runs.iter().find(|x| x.id == id).cloned() else {
                self.orch.to_main.retain(|x| *x != id);
                self.orch.tidy.remove(&id);
                continue;
            };
            let op = if rec.branch == auto::DEV {
                CopyOp::Park
            } else if self.orch.tidy.contains(&id) {
                CopyOp::Tidy
            } else {
                CopyOp::ToMain
            };
            if self.start_copy_job(ctx, rec, op) {
                self.orch.to_main.retain(|x| *x != id);
                self.orch.tidy.remove(&id);
            }
        }
    }

    /// The copies a new session must not free: those of the running sessions, and those
    /// being merged or discarded.
    fn mark_busy_copies(&self) {
        let running = self.orch.runs.iter().map(|r| r.worktree.clone());
        let dealt_with = self.orch.copy_jobs.iter().map(|j| j.worktree.clone());
        auto::set_busy(running.chain(dealt_with).collect());
    }

    /// Start merging or discarding a session's copy on its own thread; false when another
    /// copy of the same repository is being dealt with (git would find it locked).
    pub(super) fn start_copy_job(
        &mut self,
        ctx: &egui::Context,
        rec: crate::model::RunRecord,
        op: CopyOp,
    ) -> bool {
        if self
            .orch
            .copy_jobs
            .iter()
            .any(|j| j.id == rec.id || j.root == rec.root)
        {
            return false;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let review_slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let tests_slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let plan = match op {
            CopyOp::Merge | CopyOp::ToMain => merge_plan(&self.ws, &rec),
            CopyOp::Park | CopyOp::Discard | CopyOp::Tidy => None,
        };
        if let Some(p) = plan.as_ref().filter(|p| !p.checks.is_empty()) {
            self.info(crate::trf!(
                "{} : suite complète avant la fusion ({})…",
                "{}: full suite before the merge ({})…",
                rec.title,
                crate::verify::labels(&p.checks)
            ));
        }
        self.orch.copy_jobs.push(CopyJob {
            id: rec.id.clone(),
            merge: !matches!(op, CopyOp::Discard | CopyOp::Tidy),
            park: op == CopyOp::Park,
            tidy: op == CopyOp::Tidy,
            title: rec.title.clone(),
            root: rec.root.clone(),
            done: rx,
            review: review_slot.clone(),
            worktree: rec.worktree.clone(),
            tests: tests_slot.clone(),
            cancel: cancel.clone(),
        });
        self.mark_busy_copies();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Before a merge: everything committed, then the project's whole suite on it.
            let tested = |only_main: bool| -> Result<(), String> {
                auto::ready_to_merge(&rec, only_main)?;
                let Some(plan) = &plan else {
                    return Ok(());
                };
                let (outcome, gate) = crate::verify::before_merge(
                    std::path::Path::new(&rec.worktree),
                    plan,
                    &crate::sync::terminal_path(),
                    &cancel,
                );
                if let Ok(mut slot) = tests_slot.lock() {
                    *slot = Some(outcome);
                }
                gate
            };
            let res = match op {
                CopyOp::Merge => tested(false).and_then(|()| auto::merge_ready(&rec, false)),
                // The tests first: no reviewer is paid for work that fails them.
                CopyOp::ToMain => tested(true).and_then(|()| match crate::review::review_run(&rec) {
                    // Another AI found a defect: no automatic merge, the person decides.
                    Ok(rv) if rv.verdict == crate::review::Verdict::Blocking => {
                        let msg = crate::trf!(
                            "relecture par {} : défaut bloquant, fusion laissée à faire à la main. {}",
                            "review by {}: blocking defect, merge left to do by hand. {}",
                            rv.reviewer,
                            rv.text
                        );
                        *review_slot.lock().unwrap() = Some(rv);
                        Err(msg)
                    }
                    // Approved, remarks: the merge goes on.
                    Ok(rv) => {
                        *review_slot.lock().unwrap() = Some(rv);
                        auto::merge_ready(&rec, true)
                    }
                    // No reviewer available: the merge goes on.
                    Err(_) => auto::merge_ready(&rec, true),
                }),
                CopyOp::Park => auto::park(&rec),
                CopyOp::Discard => auto::discard(&rec),
                CopyOp::Tidy => auto::tidy(&rec),
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        true
    }

    pub(super) fn finish_run(&mut self, i: usize, why: &str, summary: &str) {
        let r = &mut self.orch.runs[i];
        // Checks still running stop with the session.
        end_check(&mut self.ws, r, None);
        // The steps it held « doing » as it ends, before they are blocked or released: the
        // ones it was working on (calibration).
        let holder = holder_of(r.agent, &crate::store::computer_id());
        let attempted: Vec<String> = self
            .ws
            .page(&r.project)
            .and_then(|p| p.project.as_ref())
            .map(|pr| {
                pr.steps
                    .iter()
                    .filter(|s| held_by_session(pr, &s.id, &holder))
                    .map(|s| s.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        // The last reading of what it used, while its steps are still held.
        if let Some(pr) = self.ws.page(&r.project).and_then(|p| p.project.as_ref()) {
            r.note_use(&pr.steps);
        }
        // A step whose check failed and was never repaired goes back to « to do », saying why.
        if let Some(page) = self.ws.page_mut(&r.project)
            && let Some(pr) = page.project.as_mut()
            && block_failed(
                pr,
                &r.failures,
                &holder_of(r.agent, &crate::store::computer_id()),
            )
        {
            page.touch();
        }
        // Finished steps no check ran after (in the summary's turn, or an AI in a sandbox):
        // the report says so.
        if let Some(pr) = self.ws.page(&r.project).and_then(|p| p.project.as_ref())
            && crate::project::code_kind(&pr.folder, pr.code)
        {
            let left = steps_to_check(&r.steps_at_start, &r.checked, &pr.steps);
            if !left.is_empty() {
                let why_not = if crate::verify::runs_for(r.agent) {
                    crate::tr!("non vérifiée par Orchestra", "not checked by Orchestra").to_string()
                } else {
                    crate::trf!(
                        "compilation et tests non lancés par Orchestra : {} travaille en bac à sable",
                        "build and tests not run by Orchestra: {} works in a sandbox",
                        r.agent.label()
                    )
                };
                note_check(&mut self.ws.runs, &r.id, check_line(&left, &why_not));
            }
        }
        let why = if why.is_empty() {
            r.stop
                .clone()
                .unwrap_or_else(|| crate::tr!("terminée", "finished").into())
        } else {
            why.to_string()
        };
        if r.agent.headless() {
            // Its loop reads no keyboard: Ctrl-C ends it (and a run still going).
            r.term.write(b"\x03");
        } else {
            r.term.paste("/exit");
            r.term.write(b"\r");
        }
        r.phase = Phase::Closing(Instant::now());
        let (id, project, base, pct, tokens, turns) = (
            r.id.clone(),
            r.project.clone(),
            r.base.clone(),
            r.pct,
            r.reader.tokens,
            r.turns,
        );
        let window_pct = r.window_pct;
        // Stopped by a quota: start again by itself once it resets (if that is allowed).
        let now = crate::model::wall_ms();
        let resume_at = r
            .quota_reset
            .filter(|&reset| self.ws.settings.orch.auto_resume && reset > now)
            .map(crate::model::resume_time)
            .unwrap_or(0);
        let before = r.steps_at_start.clone();
        let asked = crate::model::question_pending(&self.ws.inbox, &project, r.started_wall);
        let issue = step_issue(&why, resume_at > 0, asked);
        // What the launch queue makes of it, when it started this session.
        let how = {
            let o = &self.ws.settings.orch;
            let (global, week) = (o.five_limit(r.agent), o.week_limit_of(r.agent));
            let limited = queue::stopped_by_limit(&why, (r.ceiling, r.limit), global, week);
            let (reset, meter) = (r.quota_reset, r.meter());
            let reset = reset.or_else(|| self.figures_by_meter().get(&meter)?.five_reset);
            // Unknown: looked at again in an hour.
            let reset = reset.filter(|&t| t > now).unwrap_or(now + 3_600_000);
            let said = if asked {
                crate::tr!("sa session attend ta réponse à une question", "its session waits for your answer to a question")
            } else {
                why.as_str()
            };
            queue::how_ended(issue.as_ref(), limited, crate::model::resume_time(reset), said)
        };
        // A session on one step: the step follows how it ended, before the report lists
        // what was finished.
        let mut own_issue = None;
        if let Some(rec) = self.ws.runs.iter().find(|x| x.id == id).cloned()
            && let Some(issue) = issue
        {
            self.end_run_step(&rec, &issue);
            if !rec.step.is_empty() {
                own_issue = Some((rec.step.clone(), issue));
            }
        }
        // What became of each step it worked on, with its AI, model and difficulty. A session
        // of « Calibrer mes IA » goes to its exercises' checks instead.
        let mut calibrated = None;
        if let Some(rec) = self.ws.runs.iter().find(|x| x.id == id)
            && let Some(pr) = self.ws.page(&project).and_then(|p| p.project.as_ref())
        {
            let outcomes = crate::calib::session_outcomes(
                &pr.steps,
                &before,
                &attempted,
                own_issue.as_ref().map(|(s, i)| (s.as_str(), i)),
                resume_at > 0,
            );
            let at = crate::model::wall_ms();
            let live = &self.orch.runs[i];
            let checks = &live.check_log;
            let served = live.reader.served();
            let results: Vec<crate::calib::StepResult> = outcomes
                .into_iter()
                .filter_map(|(step, outcome)| {
                    let s = pr.steps.iter().find(|s| s.id == step)?;
                    let (tests_first, retries) = checks.of(&step);
                    let used = live.use_log.of(&step);
                    Some(crate::calib::StepResult {
                        tests_first,
                        retries,
                        review: None,
                        ms: used.ms,
                        tokens: used.tokens,
                        // Its window was never read (an API key, an AI Orchestra can't measure).
                        pct: live.measured.then_some(used.pct),
                        cost_micro: used.cost_micro,
                        at,
                        run: rec.id.clone(),
                        project: project.clone(),
                        step,
                        title: s.title.clone(),
                        agent: self.orch.runs[i].agent,
                        model: rec.model.clone(),
                        served: served.clone(),
                        tier: crate::calib::step_tier(s),
                        outcome,
                    })
                })
                .collect();
            if crate::calib::is_calibration(&pr.folder) {
                let done: Vec<_> = results
                    .into_iter()
                    .filter_map(|r| {
                        let s = pr.steps.iter().find(|s| s.id == r.step)?;
                        Some((r, crate::calib::exercises::of_step(&s.description)?))
                    })
                    .collect();
                calibrated = Some((rec.worktree.clone(), done));
            } else {
                crate::calib::record(&mut self.ws.step_results, results);
            }
        }
        if let Some((worktree, done)) = calibrated {
            self.calib_session_ended(&worktree, done);
        }
        let newly: Vec<String> = self
            .ws
            .page(&project)
            .and_then(|p| p.project.as_ref())
            .map(|pr| steps_since(&before, &pr.steps).done)
            .unwrap_or_default();
        let Some(rec) = self.ws.runs.iter_mut().find(|x| x.id == id) else {
            return;
        };
        rec.ended = crate::model::now_ms();
        rec.outcome = why.clone();
        rec.pct = pct;
        rec.tokens = tokens;
        rec.turns = turns;
        rec.steps_done = newly;
        rec.resume_at = resume_at;
        // No copy (a project without git): nothing to merge nor discard, the work is there.
        if auto::in_place(rec) {
            // Where the folder was backed up before the session (`base` for a session in place).
            rec.closed = if base.is_empty() {
                auto::in_place_note().into()
            } else {
                crate::trf!(
                    "{} ; sauvegarde d'avant la session : {}",
                    "{}; backup from before the session: {}",
                    auto::in_place_note(),
                    super::projects::tilde(&base)
                )
            };
        }
        let rec = rec.clone();
        let (commits, dirty) = auto::work_done(&rec, &base);
        let work = !commits.is_empty() || dirty > 0;
        self.queue_ended(&rec, how, work);
        // Started from the maestro's plan: sending to GitHub is the person's. Without work,
        // the branch is about to go: nothing to send.
        if !rec.person_ships && work {
            auto::push_copy_later(rec.project.clone(), rec.worktree.clone());
        }
        let mut md = auto::session_report(&rec, &commits, dirty, summary);
        if let Some(dir) = crate::previews::dir(&rec.id) {
            md.push_str(&crate::previews::report_note(&crate::previews::list(&dir)));
        }
        let day = auto::local_day(rec.ended);
        let page = self.report_page(
            Some(&rec.project),
            &day,
            &format!("{} · {}", rec.title, auto::hm(rec.started)),
            &md,
        );
        // The risky actions: their list is a toggle, which Markdown can't make.
        let agent = self.orch.runs[i].agent;
        let risks = crate::risk::report_blocks(
            &self.orch.runs[i].reader.risks,
            agent == auto::Agent::ClaudeCode,
        );
        if let Some(p) = self.ws.page_mut(&page) {
            crate::risk::add_to_report(&mut p.blocks, risks);
        }
        if let Some(x) = self.ws.runs.iter_mut().find(|x| x.id == id) {
            x.report = Some(page.clone());
        }
        // What the next sessions should know goes to the project's « Leçons » page.
        self.ws
            .keep_lessons(&rec.project, &auto::lessons_of(summary));
        let (end_title, mut text) = end_message(&SessionEnd {
            project: &rec.title,
            why: &why,
            steps: rec.steps_done.len(),
            saved: commits.len(),
            unsaved: dirty,
            pct: window_pct,
            resume_in: (resume_at > 0)
                .then(|| crate::usage::left_text(resume_at.saturating_sub(now))),
        });
        if let Some(left) = ships_note(&rec, commits.len() + dirty) {
            text.push(' ');
            text.push_str(&left);
        }
        // Commits on main allowed for this project: merge once Claude Code has closed. Never
        // for a session started from the maestro's plan, whose merge is the person's.
        let to_main = !rec.person_ships
            && self
                .ws
                .page(&project)
                .and_then(|p| p.project.as_ref())
                .is_some_and(on_main);
        // On the shared dev branch: the work stays there and the copy goes, so dev can be
        // opened from the Versions card (unless the session starts again by itself).
        let on_dev = rec.branch == auto::DEV && resume_at == 0;
        // Nothing done on a branch of its own (Claude Code didn't start…): both go.
        let tidy = !work && resume_at == 0 && auto::own_branch(&rec);
        if on_dev || (to_main && work) || tidy {
            self.orch.to_main.push(id.clone());
            if tidy {
                self.orch.tidy.insert(id.clone());
            } else if !work {
                self.orch.unchanged.insert(id.clone());
            }
        }
        self.ws
            .notify("fin", &project, &end_title, &text, Some(page));
        self.detect_changes();
        self.ack(crate::trf!(
            "Session autonome terminée sur {} : {why}.",
            "Autonomous session finished on {}: {why}.",
            rec.title
        ));
    }

    /// The step the session `rec` was sent on, if any, once `rec` is over.
    pub(super) fn end_run_step(&mut self, rec: &crate::model::RunRecord, issue: &StepIssue) {
        if rec.step.is_empty() {
            return;
        }
        let brought = crate::mockups::brought(&crate::mockups::dir(&rec.project, &rec.step), &rec.id);
        let (issue, gone) = design_issue(&mut self.ws, rec, issue, brought);
        if brought.is_some() {
            self.inbox_removed.extend(gone);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        let issue = match tests_issue(&self.ws, rec) {
            // What the session wrote is on the disk, maybe not read here yet.
            Some(here) if issue == StepIssue::Finished => {
                let disk = crate::store::load();
                let read = disk.page(&rec.project).is_some();
                if read { tests_issue(&disk, rec).unwrap_or(issue) } else { here }
            }
            _ => issue,
        };
        let issue = &issue;
        let holder = holder_of(agent_of(rec), &crate::store::computer_id());
        let relays = self.ws.page(&rec.project).map(crate::teams::relays_in);
        if let Some(pr) = self
            .ws
            .page_mut(&rec.project)
            .and_then(|p| p.project.as_mut())
            && pr.end_step(&rec.step, &holder, issue)
        {
            self.dirty_since.get_or_insert_with(Instant::now);
            self.ws
                .notify_relays(&rec.project, &relays.unwrap_or_default(), &self.inbox_removed);
        }
    }

    /// A page under "Rapports des IA › <project> › <day>" (`project` None: the daily
    /// summaries' folder): each project's reports on their own.
    pub(super) fn report_page(
        &mut self,
        project: Option<&str>,
        day: &str,
        title: &str,
        md: &str,
    ) -> String {
        let day_page = self.ws.report_day(project, day);
        let mut page = crate::store::page_from_markdown(md, title);
        page.title = title.to_string();
        page.icon = "📋".into();
        page.parent = Some(day_page);
        let id = page.id.clone();
        self.ws.pages.push(page);
        id
    }

    /// The day's overall report, at the chosen hour, as soon as a session ended that day
    /// (and for yesterday, if Orchestra was closed at that hour). Sessions still running
    /// don't hold it back: with sessions that never stop, it never came.
    pub(super) fn daily_tick(&mut self) {
        if self
            .orch
            .daily_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        self.orch.daily_checked = Some(Instant::now());
        let o = &self.ws.settings.orch;
        let due = auto::daily_due(
            crate::model::now_ms(),
            o.report_hour,
            &o.last_daily,
            &self.ws.runs,
        );
        for (day, runs) in due {
            let mut projects: Vec<&str> = runs.iter().map(|r| r.project.as_str()).collect();
            projects.sort();
            projects.dedup();
            let refs: Vec<&crate::model::RunRecord> = runs.iter().collect();
            let md = auto::daily_report(&day, &refs);
            let page = self.report_page(
                None,
                &day,
                crate::tr!("Bilan de la journée", "Daily summary"),
                &md,
            );
            let (p, n) = (projects.len(), runs.len());
            let text = crate::trf!(
                "{p} projet{}, {n} session{}",
                "{p} project{}, {n} session{}",
                crate::i18n::plural(p),
                crate::i18n::plural(n)
            );
            self.ws.notify(
                "rapport",
                "",
                &crate::trf!("Bilan de la journée · {day}", "Daily summary · {day}"),
                &text,
                Some(page),
            );
            self.ws.settings.orch.last_daily = day;
            self.detect_changes();
        }
    }

    // ------------------------------------------------------------------ the page

    /// Stop the autonomous sessions' programs (and everything they started), before quitting
    /// or replacing the app.
    /// Autonomous sessions still working, and copies being merged or discarded.
    pub(in crate::app) fn runs_working(&self) -> usize {
        self.orch.runs.iter().filter(|r| !r.term.exited()).count() + self.orch.copy_jobs.len()
    }

    pub(in crate::app) fn stop_runs(&mut self) {
        for r in self.orch.runs.iter_mut() {
            r.term.stop();
        }
        // A copy being merged or discarded: let git finish (cut short, it could leave the
        // project's folder half merged), within a minute, and record how it went. Tests
        // run before a merge are stopped: that merge isn't made.
        for j in &self.orch.copy_jobs {
            j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let until = Instant::now() + Duration::from_secs(60);
        while !self.orch.copy_jobs.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            self.copy_jobs_tick();
        }
    }

    /// What the links under a session's copy show: being dealt with, or the second click
    /// awaited.
    pub(super) fn copy_states(&self) -> Vec<(String, &'static str)> {
        let mut v: Vec<(String, &'static str)> = self
            .orch
            .copy_jobs
            .iter()
            .map(|j| (j.id.clone(), if j.merge { "merging" } else { "discarding" }))
            .collect();
        v.extend(self.orch.confirm.clone());
        v
    }

    /// The merges and discards finished in the background: their outcome recorded.
    pub(super) fn copy_jobs_tick(&mut self) {
        let mut finished = vec![];
        // What goes at the end of the sessions' reports: (run id, Markdown).
        let mut sections = vec![];
        // The merges held back by their tests, told in the inbox too: they can end long
        // after anyone was looking.
        let mut held = vec![];
        // The merges that failed for another reason (a conflict, a review…), told the same way.
        let mut failed = vec![];
        // The reviewers' verdicts, for the calibration: (run id, verdict, by the author).
        let mut reviews = vec![];
        self.orch.copy_jobs.retain(|j| match j.done.try_recv() {
            Ok(res) => {
                if let Some(o) = j.tests.lock().ok().and_then(|mut g| g.take()) {
                    sections.push((j.id.clone(), crate::verify::merge_section(&o)));
                    if let (Some(_), Err(e)) = (&o.failed, &res) {
                        held.push((j.id.clone(), j.title.clone(), e.clone()));
                    }
                }
                if let Some(rv) = j.review.lock().ok().and_then(|mut g| g.take()) {
                    sections.push((j.id.clone(), crate::review::report_section(&rv)));
                    reviews.push((j.id.clone(), rv.verdict, rv.own_work));
                }
                finished.push((
                    j.id.clone(),
                    j.kind(),
                    j.title.clone(),
                    res,
                ));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                finished.push((
                    j.id.clone(),
                    j.kind(),
                    j.title.clone(),
                    Err(crate::tr!("interrompu", "interrupted").into()),
                ));
                false
            }
        });
        let told: Vec<String> = held.iter().map(|(id, _, _)| id.clone()).collect();
        for (id, title, why) in held {
            let Some(rec) = self.ws.runs.iter().find(|x| x.id == id) else {
                continue;
            };
            let (project, report) = (rec.project.clone(), rec.report.clone());
            self.fail_merge(
                &project,
                &crate::trf!("Fusion arrêtée sur {}", "Merge stopped on {}", title),
                &why,
                report,
            );
        }
        for (id, verdict, own_work) in reviews {
            if crate::calib::note_review(&mut self.ws.step_results, &id, verdict, own_work) {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        // The tests run before a merge and the reviewer's opinion.
        for (id, section) in sections {
            let page = self
                .ws
                .runs
                .iter()
                .find(|x| x.id == id)
                .and_then(|x| x.report.clone());
            if let Some(page) = page {
                let extra = crate::store::page_from_markdown(&section, "");
                if let Some(p) = self.ws.pages.iter_mut().find(|p| p.id == page) {
                    p.blocks.extend(extra.blocks);
                }
            }
        }
        for (id, merge, title, res) in finished {
            if let (1 | 2, Err(e)) = (merge, &res) {
                let why = crate::trf!("son travail n'a pas pu être fusionné : {e}", "its work couldn't be merged: {e}");
                self.queue_failed(&id, &why);
            }
            match res {
                Ok(m) => {
                    let unchanged = self.orch.unchanged.remove(&id);
                    if let Some(x) = self.ws.runs.iter_mut().find(|x| x.id == id) {
                        x.closed = match merge {
                            2 if unchanged => crate::tr!("aucun fichier changé", "no file changed").into(),
                            2 => crate::tr!("gardé sur dev", "kept on dev").into(),
                            3 => crate::tr!("rien à fusionner", "nothing to merge").into(),
                            1 => crate::tr!("fusionné", "merged").into(),
                            _ => crate::tr!("abandonné", "discarded").into(),
                        };
                    }
                    self.dirty_since.get_or_insert_with(Instant::now);
                    self.detect_changes();
                    if !(merge == 2 && unchanged || merge == 3) {
                        self.info(format!("{title} : {m}"));
                    }
                }
                // Something to merge after all, or not sure: the copy stays, as before.
                Err(e) if merge == 3 => eprintln!("orchestra: copy of {title} kept: {e}"),
                // A merge: about its project and its report, so the inbox offers to sort it
                // out with the AI. Held by its tests: already told above.
                Err(e) if merge == 1 => {
                    if !told.contains(&id) {
                        failed.push((id, title, e));
                    }
                }
                Err(e) => self.fail(format!("{title} : {e}")),
            }
        }
        for (id, title, e) in failed {
            match self.ws.runs.iter().find(|x| x.id == id) {
                Some(rec) => {
                    let (project, report) = (rec.project.clone(), rec.report.clone());
                    self.fail_merge(
                        &project,
                        &crate::trf!("Fusion impossible : {}", "Merge failed: {}", title),
                        &e,
                        report,
                    );
                }
                None => self.fail(format!("{title} : {e}")),
            }
        }
    }

    /// Open the project's AI (the one its sessions start with) in the built-in terminal, in
    /// the project's folder, told what failed in the merge of session `id` (`merge_fix_prompt`).
    pub(super) fn fix_merge(&mut self, ctx: &egui::Context, id: &str, error: &str) {
        let Some(rec) = self.ws.runs.iter().find(|r| r.id == id).cloned() else {
            return;
        };
        let prompt = super::inbox::merge_fix_prompt(&rec, error);
        let title = crate::trf!("Fusion · {}", "Merge · {}", rec.title);
        self.open_project_ai(ctx, &rec.project, &title, &rec.root, prompt);
    }

    /// Open the AI of `project` (the one its sessions start with) in the built-in terminal, in
    /// `folder`, with `prompt` as its first message: the person sees it work and answers it.
    /// `title`: the terminal's, before the AI's name.
    pub(super) fn open_project_ai(
        &self,
        ctx: &egui::Context,
        project: &str,
        title: &str,
        folder: &str,
        prompt: String,
    ) {
        let agent = self
            .ws
            .page(project)
            .and_then(|p| p.project.as_ref())
            .and_then(|pr| pr.launch.as_ref())
            .and_then(|l| l.agent)
            .unwrap_or(crate::auto::Agent::ClaudeCode);
        let title = format!("{title} · {}", agent.label());
        // Given as its first message rather than typed in: a question it asks first (is the
        // folder trusted?) would take the keys.
        match agent.with_first_prompt(&prompt) {
            Some(cmd) => super::super::term_ui::request(ctx, &title, folder, Some(cmd)),
            None => super::super::term_ui::request_with_input(
                ctx,
                &title,
                folder,
                agent.ai().launch().map(str::to_string),
                Some(prompt),
            ),
        }
    }

    /// A click on a finished session's copy: ask first, then merge or discard it on its
    /// own thread, the interface going on meanwhile.
    pub(super) fn run_action(&mut self, ctx: &egui::Context, id: &str, a: &'static str) {
        match a {
            "ask-merge" => self.orch.confirm = Some((id.to_string(), "merge")),
            "ask-discard" => self.orch.confirm = Some((id.to_string(), "discard")),
            "cancel" => self.orch.confirm = None,
            "open" => {
                if let Some(r) = self.ws.runs.iter().find(|r| r.id == id) {
                    let _ = crate::opener::open_path(std::path::Path::new(&r.worktree));
                }
            }
            "merge" | "discard" => {
                self.orch.confirm = None;
                let Some(rec) = self.ws.runs.iter().find(|r| r.id == id).cloned() else {
                    return;
                };
                let title = rec.title.clone();
                let op = if a == "merge" {
                    CopyOp::Merge
                } else {
                    CopyOp::Discard
                };
                // One git operation at a time per repository: a second would find it locked.
                if !self.start_copy_job(ctx, rec, op) {
                    self.fail(crate::trf!("{} : une autre copie de ce projet est en cours de traitement, réessayez dans un instant.", "{}: another copy of this project is being dealt with, try again in a moment.", title));
                }
            }
            _ => {}
        }
    }
}

/// How long the agent's prompt cache keeps a conversation (Claude Code on a subscription: one
/// hour). A pause longer than this would make the next turn write the whole history to the
/// cache again: a new conversation, starting from the mission, costs less.
pub(super) const CACHE_LIFE_MS: u64 = 60 * 60 * 1000;

/// Resuming after a pause of `paused_ms` goes on in a new conversation.
pub(super) fn fresh_after_pause(paused_ms: u64) -> bool {
    paused_ms > CACHE_LIFE_MS
}

/// The card's line once a command was refused.
fn refused_line() -> String {
    crate::tr!(
        "Commande refusée (non autorisée en autonome)",
        "Command refused (not allowed when autonomous)"
    )
    .into()
}

/// The subscription of an agent on this account (None: its usual one).
pub(super) fn meter_of(agent: Agent, account: Option<&crate::accounts::Account>) -> Meter {
    (agent, account.map(|a| a.id.clone()).unwrap_or_default())
}

/// Claude Code's usual account: the one the cards show and `Orch` follows apart.
pub(super) fn usual_claude() -> Meter {
    meter_of(Agent::ClaudeCode, None)
}

/// The added account a session of this AI on `project` works on; None: the usual one, or the
/// AI the space provides. An error when the account chosen can't be used.
pub(super) fn session_account(
    agent: Agent,
    project: &str,
) -> Result<Option<crate::accounts::Account>, String> {
    crate::team_ai::account(agent, project, None)
}

/// The team whose step a session of `agent` on `project` takes first: that of `step`, the
/// only one it is sent on, else that of the project's next step for this AI. None: a step of
/// no team.
pub(super) fn first_team<'w>(
    ws: &'w crate::model::Workspace,
    agent: Agent,
    project: &str,
    step: Option<&str>,
) -> Option<&'w crate::model::Team> {
    let pr = ws.page(project)?.project.as_ref()?;
    if let Some(id) = step {
        let s = pr.steps.iter().find(|s| s.id == id)?;
        return crate::team_ai::team_of(s, &ws.teams);
    }
    let seen = crate::team_ai::entrusted(std::borrow::Cow::Borrowed(pr), &ws.teams, agent, &[]);
    let me = holder_of(agent, &crate::store::computer_id());
    let person = crate::identity::my_id();
    let s = seen.next_step_as(&me, Some(&person), crate::model::now_ms())?;
    crate::team_ai::team_of(s, &ws.teams)
}

/// Whether the session `rec`, stopped by a quota, may start again by itself: only on the
/// account it was on. One whose project (or the team of its next step) has since been given
/// another account waits for the person: a limit reached never moves work to another account.
pub(super) fn resumes_on_its_account(
    ws: &crate::model::Workspace,
    rec: &crate::model::RunRecord,
) -> Result<(), String> {
    let agent = agent_of(rec);
    let step = Some(rec.step.as_str()).filter(|s| !s.is_empty());
    // A security fix isn't a team's work (see `launch_run`).
    let team = (!rec.branch.contains("/auto-fix-"))
        .then(|| first_team(ws, agent, &rec.project, step))
        .flatten();
    let next = crate::team_ai::account(agent, &rec.project, team)?;
    same_account(rec, &meter_of(agent, next.as_ref()))
}

/// `resumes_on_its_account`, the project's next session being on `next`.
pub(super) fn same_account(rec: &crate::model::RunRecord, next: &Meter) -> Result<(), String> {
    if rec.account == next.1 {
        return Ok(());
    }
    Err(crate::trf!(
        "le projet est passé sur un autre compte {} ; relancez la session pour continuer dessus",
        "the project was moved to another {} account; start the session again to go on with it",
        next.0.label()
    ))
}

impl LiveRun {
    /// The subscription it works on, and is measured on.
    pub(super) fn meter(&self) -> Meter {
        (self.agent, self.account.clone())
    }

    /// Where the session stands, in a word or two.
    pub(super) fn state_text(&self) -> String {
        match self.phase {
            Phase::Starting(_) => crate::tr!("démarre", "starting").to_string(),
            Phase::Summary(_) => crate::tr!("compte rendu", "summary").to_string(),
            Phase::Closing(_) => crate::tr!("se ferme", "closing").to_string(),
            Phase::Waiting => crate::tr!("en pause", "paused").to_string(),
            Phase::Verifying => crate::tr!("vérification", "checking").to_string(),
            _ => crate::trf!("tour {}", "turn {}", self.turns + 1),
        }
    }

    /// Give the AI its next prompt: typed into its terminal, or for an agent driven turn by
    /// turn in headless mode (Mistral Vibe), handed to the loop running its turns
    /// (`Agent::send_turn`), which starts the run at once (no Enter to press).
    pub(super) fn send(&mut self, text: &str) {
        if self.agent.headless() {
            if let Err(e) = self
                .agent
                .send_turn(std::path::Path::new(&self.worktree), text)
            {
                self.stop = Some(crate::trf!(
                    "consigne non transmise à {} : {e}",
                    "prompt not handed to {}: {e}",
                    self.agent.label()
                ));
            }
        } else {
            self.term.paste(text);
        }
    }

    /// Short sessions: once a step is done, the work goes on in a new conversation of the
    /// agent, started again from the mission (and get_project_state) rather than from a
    /// history that grows with each step. Claude Code clears its own (`/clear`); a headless
    /// agent's next run doesn't continue the last one. It is told it has no history and to
    /// start from get_project_state (`fresh_conversation_note`); `note` follows, then the
    /// mission.
    pub(super) fn new_conversation(&mut self, lead: &str, note: &str, now: Instant) {
        if self.agent.headless() {
            if let Err(e) = self
                .agent
                .new_conversation(std::path::Path::new(&self.worktree))
            {
                self.stop = Some(crate::trf!(
                    "nouvelle conversation impossible avec {} : {e}",
                    "no new conversation with {}: {e}",
                    self.agent.label()
                ));
            }
        } else {
            self.term.paste("/clear");
            self.term.write(b"\r");
        }
        self.reader.new_conversation();
        self.silent.clear();
        self.next = Some(format!("{lead}{note}{}", self.first_prompt));
        // As at the start: the prompt is typed once the agent is ready again.
        self.phase = Phase::Starting(now);
        self.screen_changed = now;
        self.last_line = crate::tr!(
            "Étape terminée : nouvelle conversation…",
            "Step done: new conversation…"
        )
        .into();
    }

    /// Put the session on hold until the person answers.
    /// What the session has used so far: time at work (pauses waiting for the person left
    /// out), tokens, share of the 5-hour window, dollars.
    fn spent(&self) -> crate::calib::Spent {
        let now = crate::model::wall_ms();
        let pausing = if self.waiting.is_some() {
            now.saturating_sub(self.paused_wall)
        } else {
            0
        };
        crate::calib::Spent {
            ms: now
                .saturating_sub(self.started_wall)
                .saturating_sub(self.paused_ms + pausing),
            tokens: self.reader.tokens,
            pct: self.pct,
            cost_micro: self.reader.cost_micro,
        }
    }

    /// A reading of what the session used, for its steps' share (`calib::UseLog`).
    fn note_use(&mut self, steps: &[crate::project::Step]) {
        let holder = holder_of(self.agent, &crate::store::computer_id());
        let (mut held, mut done) = (vec![], vec![]);
        for s in steps {
            if s.status == crate::project::StepStatus::Done {
                done.push(s.id.clone());
            } else if s.status == crate::project::StepStatus::Doing && s.held_by == holder {
                held.push(s.id.clone());
            }
        }
        let now = self.spent();
        self.use_log.note(now, &held, &done);
    }

    pub(super) fn pause(&mut self, why: Wait) {
        self.waiting = Some(why);
        self.paused_wall = crate::model::wall_ms();
        self.phase = Phase::Waiting;
        self.paused_screen = self.screen_hash;
        self.last_line = if why == Wait::Silent {
            self.silent.clone()
        } else {
            why.label().into()
        };
    }

    /// The person answered what the session waits for: in the terminal (the question is
    /// gone from a screen that moved since the pause), or in the inbox (`question_left`:
    /// one of its questions still has no answer).
    pub(super) fn answered(&self, screen: &str, idle: Duration, question_left: bool) -> bool {
        let moved = self.screen_hash != self.paused_screen && idle > Duration::from_millis(1500);
        match self.waiting {
            Some(Wait::Trust) => moved && auto::read_screen(screen) != Screen::Trust,
            Some(Wait::Permission | Wait::Silent) => {
                moved && auto::read_screen(screen) != Screen::Permission
            }
            Some(Wait::Question) => !question_left,
            // Only « Reprendre » ends it.
            Some(Wait::Hand) | None => false,
        }
    }

    /// « Mettre en pause »: the turn under way ends, then the session waits for « Reprendre ».
    pub(super) fn hold(&mut self) {
        self.hold.asked = true;
    }

    /// After a pause longer than the cache's life: a new conversation, from get_project_state.
    /// The error of a failed check isn't lost with the old one.
    fn conversation_after_pause(&mut self, note: &str, now: Instant) {
        let redo = self.redo.take();
        let redo = redo.map(|r| format!("{r}\n\n")).unwrap_or_default();
        let note = format!("{note}{redo}");
        self.new_conversation(auto::fresh_conversation_note(true), &note, now);
        self.last_line = crate::tr!(
            "Longue pause : nouvelle conversation…",
            "Long pause: new conversation…"
        )
        .into();
    }

    /// Leave the pause (« Reprendre »). A question still on the screen is refused, as
    /// without the pause. One by hand, reached or only asked, is lifted: the loop then goes
    /// on (`Tick::end_hold`). The comments waiting in `ws` go with the turn it begins.
    pub fn resume(&mut self, ws: &mut crate::model::Workspace) {
        let Some(why) = self.asks() else {
            self.hold.asked = false;
            return;
        };
        self.waiting = None;
        self.paused_ms += crate::model::wall_ms().saturating_sub(self.paused_wall);
        let now = Instant::now();
        let still = auto::read_screen(&self.term.text());
        match why {
            Wait::Trust if still == Screen::Trust => {
                // Never accept for them; Claude Code closes and the session ends.
                self.term.write(b"\x1b");
                self.stop = Some(
                    crate::tr!(
                        "le dossier n'a pas été accepté dans Claude Code",
                        "the folder wasn't accepted in Claude Code"
                    )
                    .into(),
                );
                self.phase = Phase::Starting(now);
            }
            Wait::Trust => {
                self.phase = Phase::Starting(now);
                self.last_line =
                    crate::tr!("Démarrage de Claude Code…", "Starting Claude Code…").into();
            }
            Wait::Permission | Wait::Silent if still == Screen::Permission => {
                self.term.write(b"\x1b");
                self.denials += 1;
                self.silent.clear();
                self.last_line = refused_line();
                self.phase = Phase::Denied(now);
            }
            Wait::Permission | Wait::Silent => {
                self.silent.clear();
                self.phase = Phase::Working(now);
                self.last_line = turn_running(self.turns);
            }
            // Past the cache's life, the history would be paid again in full: a new
            // conversation, from get_project_state (where the answer now is).
            Wait::Question
                if fresh_after_pause(crate::model::wall_ms().saturating_sub(self.paused_wall)) =>
            {
                self.conversation_after_pause("", now);
                return;
            }
            // Never here: `asks` leaves it out.
            Wait::Hand => {}
            Wait::Question => {
                let next = match (self.redo.take(), &self.endless) {
                    (Some(redo), _) => redo,
                    (None, Some(c)) => auto::endless_prompt(!c.when_done).to_string(),
                    (None, None) => auto::continue_prompt().to_string(),
                };
                let comments = comments_note(ws, &self.id);
                self.send(&format!("{comments}{next}"));
                self.phase = Phase::Typed(now);
            }
        }
        self.screen_changed = now;
    }
}

/// Whether a session can start under the global limit: at least 1 % of the window is left.
pub(super) fn room_left(five: Option<f32>, global: f32) -> bool {
    five.is_none_or(|f| global - f >= 1.0)
}

/// A session's ceiling in absolute % of the 5-hour window: what the window held without it
/// (its figure `five` less the session's own use `pct`, 0 at its start) plus its budget,
/// never past the global limit. None while the window's figure is unknown.
pub(super) fn ceiling_from(five: Option<f32>, pct: f32, budget: f32, global: f32) -> Option<f32> {
    five.map(|f| ((f - pct).max(0.0) + budget).min(global).clamp(0.0, 100.0))
}

impl Figures {
    /// A new reading (`new`, None when it failed) laid over the last known figures: a window
    /// the reading misses keeps its last figure as long as its reset time is still ahead,
    /// so a failed or partial reading never passes for 0 % (nor lifts the ceilings). A window
    /// that has reset, or whose reset time is unknown, is forgotten. Readings are taken again
    /// every few seconds: the next one that succeeds replaces what was kept.
    pub(super) fn merged(self, new: Option<Figures>, now: u64) -> Figures {
        let new = new.unwrap_or_default();
        let keep = |pct: Option<f32>, reset: Option<u64>| match (pct, reset) {
            (Some(p), Some(r)) if r > now => (Some(p), Some(r)),
            _ => (None, None),
        };
        let (five, five_reset) = if new.five.is_some() {
            (new.five, new.five_reset)
        } else {
            keep(self.five, self.five_reset)
        };
        let (week, week_reset) = if new.week.is_some() {
            (new.week, new.week_reset)
        } else {
            keep(self.week, self.week_reset)
        };
        Figures {
            five,
            week,
            five_reset,
            week_reset,
        }
    }
}

/// The only step the session `run` was sent on (« Lancer » on its line); empty: none.
pub(super) fn sent_on<'a>(records: &'a [crate::model::RunRecord], run: &str) -> &'a str {
    records
        .iter()
        .find(|x| x.id == run)
        .map_or("", |x| x.step.as_str())
}

/// The step a session is on: the one it was sent on, else the one it is doing (`holder`:
/// see `current_step`).
pub(super) fn session_step<'a>(
    sent_on: &str,
    steps: &'a [crate::project::Step],
    holder: &str,
) -> Option<&'a crate::project::Step> {
    if sent_on.is_empty() {
        current_step(steps, holder)
    } else {
        steps.iter().find(|s| s.id == sent_on)
    }
}

pub(super) fn turn_running(turns: u32) -> String {
    crate::trf!("Tour {} en cours…", "Turn {} running…", turns + 1)
}

/// The name under which a session of `agent` on computer `computer` reserves steps: what
/// `store::holder_id` gives its MCP server.
pub(super) fn holder_of(agent: Agent, computer: &str) -> String {
    match agent.holder() {
        "" => computer.to_string(),
        h => format!("{computer}#{h}"),
    }
}

/// The steps finished since the session started that no check has run after yet: (id,
/// title). `before`: (step id, done) at the start.
pub(super) fn steps_to_check(
    before: &[(String, bool)],
    checked: &[String],
    steps: &[crate::project::Step],
) -> Vec<(String, String)> {
    steps
        .iter()
        .filter(|s| {
            s.status == crate::project::StepStatus::Done
                && !checked.contains(&s.id)
                && !before.iter().any(|(id, done)| *id == s.id && *done)
        })
        .map(|s| (s.id.clone(), s.title.clone()))
        .collect()
}

/// While their checks run, finished steps aren't marked done yet: « doing », reserved for
/// the session (`holder`).
pub(super) fn hold_for_check(
    pr: &mut crate::project::Project,
    steps: &[(String, String)],
    holder: &str,
) {
    for (id, _) in steps {
        // Refused only for another computer's reservation, which a finished step doesn't have.
        let _ = pr.claim_step(id, holder);
    }
}

/// The checks are over: the steps still held are marked done (the last sub-task of a group
/// waits for the merge). One the person or an AI moved in the meantime is left alone.
pub(super) fn release_checked(
    pr: &mut crate::project::Project,
    steps: &[(String, String)],
    holder: &str,
) {
    for (id, _) in steps {
        if held_by_session(pr, id, holder) {
            pr.finish_step(id);
        }
    }
}

/// Step `id` is still « doing », reserved for `holder`.
fn held_by_session(pr: &crate::project::Project, id: &str, holder: &str) -> bool {
    pr.steps
        .iter()
        .any(|s| s.id == id && s.status == crate::project::StepStatus::Doing && s.held_by == holder)
}

/// « a », « b » : how their checks went.
fn check_line(steps: &[(String, String)], result: &str) -> String {
    let names: Vec<String> = steps
        .iter()
        .map(|(_, t)| format!("« {} »", crate::richtext::one_line(t, 100)))
        .collect();
    crate::trf!("{} : {result}", "{}: {result}", names.join(", "))
}

/// Keep in the record of session `id` the model its AI said it runs in place of the one set,
/// for its card and its report. True: the record changed.
fn note_model_swap(
    runs: &mut [crate::model::RunRecord],
    id: &str,
    swap: &Option<crate::model::ModelSwap>,
) -> bool {
    match runs.iter_mut().find(|x| x.id == id) {
        Some(x) if x.model_swap != *swap => {
            x.model_swap.clone_from(swap);
            true
        }
        _ => false,
    }
}

/// Add a line about the checks to the record of session `id`, for its report.
fn note_check(runs: &mut [crate::model::RunRecord], id: &str, line: String) {
    if let Some(x) = runs.iter_mut().find(|x| x.id == id) {
        x.checks.push(line);
    }
}

/// What is run on the work of the session `rec` before it is merged: the project's whole
/// suite, where the checks of its steps only ran the tests of what they touched. None: not a
/// code project, no copy, or an AI kept in a sandbox (`verify::runs_for`).
pub(super) fn merge_plan(
    ws: &crate::model::Workspace,
    rec: &crate::model::RunRecord,
) -> Option<crate::verify::Plan> {
    let agent = agent_of(rec);
    if auto::in_place(rec) || !crate::verify::runs_for(agent) {
        return None;
    }
    let pr = ws.page(&rec.project)?.project.as_ref()?;
    if !crate::project::code_kind(&pr.folder, pr.code) {
        return None;
    }
    let mut plan = crate::verify::plan(std::path::Path::new(&rec.worktree));
    plan.env = crate::cargo_share::vars(agent, &rec.root, &rec.worktree);
    (plan != crate::verify::Plan::default()).then_some(plan)
}

/// A turn of `r` ended with steps newly finished: start the project's build and tests in
/// its copy, the steps held « doing » until they end. None: nothing to run (no new step,
/// not a code project, no command found, or an AI kept in a sandbox).
fn start_check(
    ws: &mut crate::model::Workspace,
    r: &mut LiveRun,
    ctx: &egui::Context,
) -> Option<Verification> {
    if !crate::verify::runs_for(r.agent) {
        return None;
    }
    let page = ws.page_mut(&r.project)?;
    let pr = page.project.as_mut()?;
    if !crate::project::code_kind(&pr.folder, pr.code) {
        return None;
    }
    // A step reopened since its check is checked again once finished.
    r.checked.retain(|id| {
        pr.steps
            .iter()
            .any(|s| s.id == *id && s.status == crate::project::StepStatus::Done)
    });
    let steps = steps_to_check(&r.steps_at_start, &r.checked, &pr.steps);
    if steps.is_empty() {
        return None;
    }
    let dir = std::path::PathBuf::from(&r.worktree);
    let mut plan = crate::verify::plan(&dir);
    // The build folder the session itself builds in: nothing compiled twice.
    plan.env = crate::cargo_share::vars(r.agent, &r.root, &r.worktree);
    let head = crate::auto::head_of(&r.worktree);
    let changed = crate::auto::changed_since(&r.worktree, &r.verified_at);
    crate::verify::narrow(&dir, &mut plan, changed.as_deref());
    if plan.checks.is_empty() {
        r.checked.extend(steps.iter().map(|(id, _)| id.clone()));
        if !plan.skipped.is_empty() {
            let nothing = crate::verify::Outcome {
                skipped: plan.skipped,
                ..Default::default()
            };
            note_check(&mut ws.runs, &r.id, check_line(&steps, &nothing.line()));
        }
        return None;
    }
    hold_for_check(
        pr,
        &steps,
        &holder_of(r.agent, &crate::store::computer_id()),
    );
    page.touch();
    r.last_line = checking_text(&crate::verify::labels(&plan.checks), false);
    let labels = crate::verify::labels(&plan.checks);
    let ctx = ctx.clone();
    Some(Verification {
        job: crate::verify::Job::start(dir, plan, move || ctx.request_repaint()),
        steps,
        labels,
        queued: false,
        head,
    })
}

/// The card's line while the checks run, or wait for another Cargo to be done.
fn checking_text(labels: &str, queued: bool) -> String {
    if queued {
        crate::trf!(
            "Vérification en attente : une autre compilation occupe le dossier de Cargo ({labels})…",
            "Check waiting: another build is using Cargo's folder ({labels})…"
        )
    } else {
        crate::trf!(
            "Vérification avant de terminer l'étape : {labels}…",
            "Checking before the step is done: {labels}…"
        )
    }
}

/// What came of a check (`end_check`).
struct CheckEnd {
    /// The line written in the session's record.
    line: String,
    failed: Option<FailedCheck>,
}

struct FailedCheck {
    failure: crate::verify::Failure,
    /// The steps still held « doing » because of it.
    steps: Vec<String>,
    /// The most times one of them has now failed in this session.
    tries: u32,
}

/// Why a session stops once a step's checks have failed too often.
pub(super) fn checks_failed_text(command: &str) -> String {
    crate::trf!(
        "la vérification d'une étape a échoué {} fois (« {command} »)",
        "a step's checks failed {} times (\"{command}\")",
        crate::verify::TRIES
    )
}

/// What the steps held become once their check is over (`outcome`; None: cut short by the
/// end of the session). Failed: they stay « doing », counted in `failures`. Passed: marked
/// done. Cut short: marked done too, but for those whose last check failed. Returns the
/// ids of those left « doing » by this failure, and the most times one of them has failed.
pub(super) fn settle_check(
    pr: &mut crate::project::Project,
    steps: &[(String, String)],
    holder: &str,
    outcome: Option<&crate::verify::Outcome>,
    checked: &mut Vec<String>,
    failures: &mut HashMap<String, (u32, String)>,
) -> (Vec<String>, u32) {
    if let Some(f) = outcome.and_then(|o| o.failed.as_ref()) {
        let (mut kept, mut tries) = (vec![], 0);
        for (id, _) in steps {
            if held_by_session(pr, id, holder) {
                let n = failures.entry(id.clone()).or_default();
                *n = (n.0 + 1, f.command.clone());
                tries = tries.max(n.0);
                kept.push(id.clone());
            } else {
                // Moved by the person in the meantime: theirs to decide.
                failures.remove(id);
                checked.push(id.clone());
            }
        }
        return (kept, tries);
    }
    let release: Vec<(String, String)> = steps
        .iter()
        .filter(|(id, _)| outcome.is_some() || !failures.contains_key(id))
        .cloned()
        .collect();
    release_checked(pr, &release, holder);
    for (id, _) in release {
        failures.remove(&id);
        checked.push(id);
    }
    (vec![], 0)
}

/// The session is over: each step still held after a failed check goes back to « to do »,
/// saying why. Returns whether one did.
pub(super) fn block_failed(
    pr: &mut crate::project::Project,
    failures: &HashMap<String, (u32, String)>,
    holder: &str,
) -> bool {
    let mut changed = false;
    for (id, (_, command)) in failures {
        if held_by_session(pr, id, holder) {
            let why = crate::trf!(
                "vérification en échec : « {command} » (sortie dans le rapport de la session)",
                "checks failed: \"{command}\" (output in the session's report)"
            );
            changed |= pr.end_step(id, holder, &StepIssue::Blocked(why));
        }
    }
    changed
}

/// The checks of `r` are over (`outcome`), or cut short by the end of the session (None):
/// see `settle_check`; the result goes to the session's record.
fn end_check(
    ws: &mut crate::model::Workspace,
    r: &mut LiveRun,
    outcome: Option<crate::verify::Outcome>,
) -> Option<CheckEnd> {
    let check = r.check.take()?;
    if let Some(o) = &outcome {
        r.check_log
            .note(check.steps.iter().map(|(id, _)| id.as_str()), o);
    }
    let (mut kept, mut tries) = (vec![], 0);
    let relays = ws.page(&r.project).map(crate::teams::relays_in);
    if let Some(page) = ws.page_mut(&r.project)
        && let Some(pr) = page.project.as_mut()
    {
        (kept, tries) = settle_check(
            pr,
            &check.steps,
            &holder_of(r.agent, &crate::store::computer_id()),
            outcome.as_ref(),
            &mut r.checked,
            &mut r.failures,
        );
        page.touch();
    }
    ws.notify_relays(&r.project, &relays.unwrap_or_default(), &Default::default());
    let result = match &outcome {
        Some(o) => o.line(),
        None => crate::tr!(
            "vérification interrompue par la fin de la session",
            "check cut short by the end of the session"
        )
        .to_string(),
    };
    // Passed: the next checks only look at what changes from here. After a failure, or
    // when nothing ran, what changed is still to be tested.
    if outcome
        .as_ref()
        .is_some_and(|o| o.failed.is_none() && !o.passed.is_empty())
    {
        r.verified_at = check.head;
    }
    let line = check_line(&check.steps, &result);
    let failed = outcome.and_then(|o| o.failed);
    let record = match &failed {
        Some(f) if !f.output.is_empty() => format!("{line}\n{}", f.output),
        _ => line.clone(),
    };
    note_check(&mut ws.runs, &r.id, record);
    let failed = failed.map(|failure| FailedCheck {
        failure,
        steps: kept,
        tries,
    });
    Some(CheckEnd { line, failed })
}

/// Forget the planned restarts of a project's sessions; returns those that had one.
pub(super) fn cancel_resumes(
    runs: &mut [crate::model::RunRecord],
    project: &str,
) -> Vec<crate::model::RunRecord> {
    let mut left = vec![];
    for x in runs.iter_mut().filter(|x| x.project == project) {
        if x.resume_at > 0 {
            left.push(x.clone());
            x.resume_at = 0;
        }
    }
    left
}

/// Said at the end of a session started from the maestro's plan that left work (`work`:
/// commits and unsaved files) in its copy: what is now the person's. None otherwise (another
/// session, nothing done, or no git, where there is nothing to merge nor send).
pub(super) fn ships_note(rec: &crate::model::RunRecord, work: usize) -> Option<String> {
    (rec.person_ships && work > 0 && !auto::in_place(rec)).then(|| {
        crate::trf!(
            "Son travail est sur la branche « {} » : {}",
            "Its work is on the branch « {} »: {}",
            rec.branch,
            auto::ships_left()
        )
    })
}

/// The AI of a recorded session, named by its label.
pub(super) fn agent_of(rec: &crate::model::RunRecord) -> Agent {
    Agent::ALL
        .into_iter()
        .find(|a| a.label() == rec.tool)
        .unwrap_or(Agent::ClaudeCode)
}

/// What the end of `rec` makes of its step when it is the Design team's, `issue` for another
/// one, and the messages replaced. `brought`: when it brought mockups. They may not have been
/// read from the disk yet: the step waits for the choice all the same. Without any, it isn't
/// finished, whatever the AI says.
fn design_issue(
    ws: &mut crate::model::Workspace,
    rec: &crate::model::RunRecord,
    issue: &StepIssue,
    brought: Option<u64>,
) -> (StepIssue, Vec<String>) {
    let same = (issue.clone(), vec![]);
    let pr = ws.page(&rec.project).and_then(|p| p.project.as_ref());
    let step = pr.and_then(|pr| pr.steps.iter().find(|s| s.id == rec.step));
    let Some(s) = step.filter(|s| {
        s.team_id.as_deref() == Some(crate::teams::DESIGN)
            && s.status != crate::project::StepStatus::Done
            && !s.awaiting_choice()
    }) else {
        return same;
    };
    let known = s.mockups.as_ref().map_or(0, |m| m.at);
    if brought.is_some_and(|at| at > known) {
        return (issue.clone(), ws.mockups_brought(&rec.project, &rec.step));
    }
    // Antigravity's sessions can't bring any (`mockups::note`).
    if *issue != StepIssue::Finished || agent_of(rec) == Agent::Antigravity {
        return same;
    }
    let why = crate::tr!(
        "la session s'est terminée sans livrer de maquette",
        "the session ended without bringing a mockup"
    );
    (StepIssue::Blocked(why.into()), vec![])
}

/// What the end of `rec`, which says it finished, makes of its step when it is one of the Tests
/// team with a mockup to compare the screen with: blocked while that isn't done, or while a
/// difference is still to fix. None: nothing holds it.
fn tests_issue(ws: &crate::model::Workspace, rec: &crate::model::RunRecord) -> Option<StepIssue> {
    // Antigravity's sessions can't compare (`compare::note`): that is said before the merge.
    if agent_of(rec) == Agent::Antigravity {
        return None;
    }
    let pr = ws.page(&rec.project)?.project.as_ref()?;
    let doing = |s: &&crate::project::Step| {
        s.id == rec.step && s.status == crate::project::StepStatus::Doing
    };
    let why = match crate::compare::left(pr, pr.steps.iter().find(doing)?)? {
        crate::compare::Left::ToCompare => crate::tr!(
            "la session s'est terminée sans comparer l'écran à la maquette",
            "the session ended without comparing the screen with the mockup"
        )
        .to_string(),
        crate::compare::Left::ToFix(n) => crate::trf!(
            "la session s'est terminée en laissant {n} écart(s) à corriger avec la maquette",
            "the session ended leaving {n} difference(s) with the mockup to fix"
        ),
    };
    Some(StepIssue::Blocked(why))
}

/// What the end of a session on one step makes of that step, from why it stopped (`why`),
/// whether it starts again by itself (`resumes`) and whether a question it asked still
/// waits (`asked`: « done » is then not taken from its word). None: the step stays « doing ».
pub(super) fn step_issue(why: &str, resumes: bool, asked: bool) -> Option<StepIssue> {
    if let Some(rest) = why.strip_prefix(blocked_text()) {
        let said = rest.trim_start_matches(|c: char| c == ':' || c.is_whitespace());
        return Some(StepIssue::Blocked(match said {
            "" => crate::tr!("l'IA n'a pas dit pourquoi", "the AI didn't say why").into(),
            said => said.to_string(),
        }));
    }
    if why == Stop::MissionDone.text() && !asked {
        Some(StepIssue::Finished)
    } else if resumes {
        None
    } else {
        Some(StepIssue::Interrupted)
    }
}

pub(super) fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// A session's work on the steps since it started.
#[derive(Debug, PartialEq)]
pub(super) struct StepsSince {
    /// Titles of the steps done since the start (as they read now).
    pub(super) done: Vec<String>,
    /// Steps an AI added since the start and not done yet. Those the person added in the
    /// meantime don't count: adding steps while a session runs never stops it.
    pub(super) added_open: usize,
}

/// Compared by step id, not by title: a step renamed during the session stays the same
/// step (it used to count as new, and as done twice), and two steps with one title stay
/// two. `before`: (step id, done) at the start.
pub(super) fn steps_since(before: &[(String, bool)], steps: &[crate::project::Step]) -> StepsSince {
    let done = |s: &crate::project::Step| s.status == crate::project::StepStatus::Done;
    let at_start =
        |s: &crate::project::Step| before.iter().find(|(id, _)| *id == s.id).map(|(_, d)| *d);
    StepsSince {
        done: steps
            .iter()
            .filter(|s| done(s) && at_start(s) != Some(true))
            .map(|s| s.title.clone())
            .collect(),
        added_open: steps
            .iter()
            .filter(|s| !done(s) && at_start(s).is_none() && !s.by_person())
            .count(),
    }
}

/// The step a session is doing: « doing » and reserved by this computer (`me`), or not
/// reserved at all; the most recently changed when there are several.
pub(super) fn current_step<'a>(
    steps: &'a [crate::project::Step],
    me: &str,
) -> Option<&'a crate::project::Step> {
    steps
        .iter()
        .filter(|s| {
            s.status == crate::project::StepStatus::Doing
                && (s.held_by.is_empty() || s.held_by == me)
        })
        .max_by_key(|s| s.updated)
}

/// Open steps the person added (typed, accepted, received) since the turn began: `at_turn`
/// holds the step ids then. Their titles, in the project's order.
pub(super) fn fresh_steps(at_turn: &[String], steps: &[crate::project::Step]) -> Vec<String> {
    steps
        .iter()
        .filter(|s| {
            s.status != crate::project::StepStatus::Done
                && s.by_person()
                && !at_turn.contains(&s.id)
        })
        .map(|s| s.title.clone())
        .collect()
}

/// Put before the next turn's prompt when the person added steps during the turn, so the
/// AI takes them without leaving its endless mode. Empty when there are none.
pub(super) fn new_steps_note(fresh: &[String]) -> String {
    if fresh.is_empty() {
        return String::new();
    }
    let list: Vec<String> = fresh
        .iter()
        .take(5)
        .map(|t| format!("« {} »", crate::richtext::one_line(t, 100)))
        .collect();
    crate::trf!(
        "La personne vient d'ajouter {} étape(s) : {}. Prends-les en compte. ",
        "The person just added {} step(s): {}. Take them into account. ",
        fresh.len(),
        list.join(", ")
    )
}

/// The comments on the diff waiting for the next turn of the session `run`, to put before
/// its prompt: they are sent from now on. Empty when there are none.
fn comments_note(ws: &mut crate::model::Workspace, run: &str) -> String {
    let text = ws.take_queued_comments(run);
    text.map(|t| format!("{t}\n\n")).unwrap_or_default()
}

/// How long a failed reading of the subscription goes unsaid (readings are taken every 3 s,
/// and one can miss while Claude Code rewrites its files).
pub(super) const MEASURE_GRACE_MS: u64 = 20_000;

/// The alert (title, text) shown while Claude Code's 5-hour window can't be read: since when
/// (`since`), the figure kept from the last reading (`kept`), whether sessions are running.
/// None while it is read, during a short grace, or when nothing rests on it (no session
/// running and no figure kept: the tile already says « unknown for now »).
pub(super) fn measure_alert(
    since: Option<u64>,
    kept: Option<f32>,
    running: bool,
    now: u64,
) -> Option<(String, String)> {
    let since = since?;
    let gone = now.saturating_sub(since);
    if gone < MEASURE_GRACE_MS || (!running && kept.is_none()) {
        return None;
    }
    let title = crate::trf!(
        "Mesure de l'abonnement Claude Code indisponible depuis {}",
        "Claude Code subscription use unavailable for {}",
        crate::usage::left_text(gone)
    );
    let text = match kept {
        Some(k) => crate::trf!(
            "La dernière valeur connue ({k:.0} %) est gardée jusqu'à la réinitialisation de la fenêtre : elle n'est jamais prise pour 0 % et les plafonds continuent d'arrêter les IA, mais elle ne voit pas ce qui a été utilisé depuis. Une session jamais mesurée s'arrêtera à son deuxième tour. Orchestra réessaie toutes les 3 s ; vérifiez que la ligne d'état de Claude Code mène bien à Orchestra.",
            "The last known figure ({k:.0} %) is kept until the window resets: it is never taken for 0 % and the limits still stop the AIs, but it doesn't see what has been used since. A session never measured stops at its second turn. Orchestra tries again every 3 s; check that Claude Code's status line leads to Orchestra."
        ),
        None => crate::tr!(
            "Aucune valeur connue : aucun plafond ne peut être vérifié, donc les sessions qui n'ont pas été mesurées s'arrêteront à leur deuxième tour plutôt que de tourner sans limite. Orchestra réessaie toutes les 3 s ; vérifiez que Claude Code est à jour et que sa ligne d'état mène bien à Orchestra.",
            "No known figure: no limit can be checked, so sessions that weren't measured stop at their second turn rather than run without a limit. Orchestra tries again every 3 s; check that Claude Code is up to date and that its status line leads to Orchestra."
        )
        .into(),
    };
    Some((title, text))
}

/// What a session's turn ended on, to choose whether it stops.
pub(super) struct TurnEnd {
    /// A stop already asked (by the person, or a limit seen during the turn).
    pub(super) asked: Option<String>,
    /// The turn is long and the AI has written nothing for as long.
    pub(super) too_long: bool,
    /// Endless mode: the end condition reached, if any.
    pub(super) endless_end: Option<String>,
    pub(super) signal: Signal,
    /// What the AI says blocks it, with `Signal::Blocked` (`auto::block_reason`).
    pub(super) blocked_why: String,
    pub(super) endless: bool,
    /// The session's use of the 5-hour window, and its budget.
    pub(super) pct: f32,
    pub(super) limit: f32,
    /// Where it stops, in absolute % of the 5-hour window (`LiveRun::ceiling`).
    pub(super) ceiling: Option<f32>,
    /// The 5-hour window, and the global limit.
    pub(super) five: Option<f32>,
    pub(super) global: f32,
    /// The week, the share of it the AIs may use, and the most one turn took from it.
    pub(super) week: Option<f32>,
    pub(super) week_limit: f32,
    pub(super) week_turn: f32,
    pub(super) measured: bool,
    pub(super) turns: u32,
    pub(super) max_turns: u32,
    /// An API-mode session's estimated spend and its budget, in micro-dollars.
    pub(super) spent_micro: u64,
    pub(super) budget_micro: Option<u64>,
}

/// Why a session stops after a turn.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Stop {
    Asked(String),
    TooLong,
    EndlessEnd(String),
    MissionDone,
    /// With what the AI says blocks it (empty: it didn't say).
    Blocked(String),
    Budget(f32),
    /// An API-mode session spent its budget in dollars (micro-dollars).
    Dollars(u64),
    /// The session's own ceiling on the 5-hour window (absolute %), under the global limit.
    Ceiling(f32),
    GlobalLimit(f32),
    /// The week's reserve (in %) is near.
    WeekReserve(f32),
    /// Claude Code said the subscription's own limit is reached.
    SubscriptionLimit,
    Unmeasured,
    Turns(u32),
}

/// The quota a stop waits for, to start again once it resets.
#[derive(Debug, PartialEq)]
pub(super) enum Quota {
    None,
    FiveHours,
    Week,
}

impl Stop {
    pub(super) fn quota(&self) -> Quota {
        match self {
            Stop::GlobalLimit(_) => Quota::FiveHours,
            Stop::WeekReserve(_) => Quota::Week,
            _ => Quota::None,
        }
    }

    pub(super) fn text(&self) -> String {
        match self {
            Stop::Asked(s) | Stop::EndlessEnd(s) => s.clone(),
            Stop::TooLong => crate::tr!(
                "l'IA ne donnait plus signe d'activité",
                "the AI showed no more sign of activity"
            )
            .into(),
            Stop::MissionDone => crate::tr!("mission terminée", "mission complete").into(),
            Stop::Blocked(why) if why.is_empty() => blocked_text().into(),
            Stop::Blocked(why) => {
                crate::trf!("{} : {why}", "{}: {why}", blocked_text())
            }
            Stop::Budget(l) => crate::trf!(
                "ce projet a utilisé toute la part d'abonnement prévue pour lui ({l:.0} %)",
                "this project used all the share of the subscription set for it ({l:.0} %)"
            ),
            Stop::Dollars(b) => crate::trf!(
                "budget en dollars atteint ({})",
                "dollar budget reached ({})",
                crate::pricing::dollars(*b)
            ),
            Stop::Ceiling(c) => crate::trf!(
                "la session a atteint son maximum ({c:.0} % de la limite de 5 heures de l'abonnement)",
                "the session reached its maximum ({c:.0} % of the subscription's 5-hour limit)"
            ),
            Stop::GlobalLimit(g) => crate::trf!(
                "la limite d'utilisation réglée dans Orchestra est atteinte ({g:.0} % de l'abonnement)",
                "the usage limit set in Orchestra is reached ({g:.0} % of the subscription)"
            ),
            Stop::WeekReserve(r) => crate::trf!(
                "pause pour vous laisser au moins {r:.0} % de l'abonnement de la semaine",
                "paused to leave you at least {r:.0} % of the week's subscription"
            ),
            // Any agent's (Claude, Codex…): the session knows which by its card.
            Stop::SubscriptionLimit => crate::tr!(
                "limite de l'abonnement de l'IA atteinte",
                "the AI's subscription limit reached"
            )
            .into(),
            Stop::Unmeasured => crate::tr!(
                "impossible de savoir ce qu'elle consomme de l'abonnement, arrêt par prudence",
                "what it uses of the subscription can't be measured, stopped to be safe"
            )
            .into(),
            Stop::Turns(n) => crate::trf!(
                "nombre maximum d'échanges atteint ({n})",
                "maximum number of exchanges reached ({n})"
            ),
        }
    }
}

/// How every reason of a blocked session starts (`Stop::Blocked`).
pub(super) fn blocked_text() -> &'static str {
    crate::tr!("l'IA est bloquée", "the AI is blocked")
}

/// The title of the inbox message saying that the session `title` is paused.
pub(super) fn waiting_title(title: &str) -> String {
    crate::trf!(
        "{title} attend votre réponse",
        "{title} waits for your answer"
    )
}

/// Whether a session stops after a turn, and why: the first reason in this order. None:
/// it goes on.
pub(super) fn stop_reason(t: &TurnEnd) -> Option<Stop> {
    Some(if let Some(s) = &t.asked {
        Stop::Asked(s.clone())
    } else if t.too_long {
        Stop::TooLong
    } else if let Some(why) = &t.endless_end {
        Stop::EndlessEnd(why.clone())
    } else if t.signal == Signal::Done && !t.endless {
        // Endless mode has its own end conditions instead of [[FINI]].
        Stop::MissionDone
    } else if t.signal == Signal::Blocked {
        Stop::Blocked(t.blocked_why.clone())
    } else if let Some(b) = t.budget_micro
        && t.spent_micro >= b
    {
        Stop::Dollars(b)
    } else if let Some(c) = t.ceiling
        && c < t.global
        && t.five.is_some_and(|f| f >= c)
    {
        // At the global limit itself, the global limit's stop says it (and starts the
        // session again once the window resets).
        Stop::Ceiling(c)
    } else if (t.ceiling.is_none() || t.five.is_none()) && t.pct >= t.limit.min(t.global) {
        // Only without the ceiling or the window's figure: they say it exactly, while a
        // session's own share is an estimate.
        Stop::Budget(t.limit.min(t.global))
    } else if t.five.is_some_and(|f| f >= t.global) {
        Stop::GlobalLimit(t.global)
    } else if t
        .week
        .is_some_and(|w| crate::usage::near_reserve(w, t.week_limit, t.week_turn))
    {
        // Paused before the next turn bites into the reserve; starts again once the week resets.
        Stop::WeekReserve(100.0 - t.week_limit)
    } else if !t.measured && t.turns >= 2 {
        Stop::Unmeasured
    } else if !t.endless && t.turns >= t.max_turns {
        Stop::Turns(t.max_turns)
    } else {
        return None;
    })
}

impl Figures {
    pub(super) fn of(u: &crate::usage::Usage) -> Self {
        Figures {
            five: u.measured().map(|w| w.pct),
            week: u.week().map(|w| w.pct),
            five_reset: u.measured().and_then(|w| w.resets_at),
            week_reset: u.week().and_then(|w| w.resets_at),
        }
    }
}

/// When a session starts, on the computer's real clock: the readings it is measured by are
/// stamped by the status line, another process, on that clock too. Orchestra's own clock
/// (`model::now_ms`) can run ahead of it (it did by up to 38 minutes before its lead was
/// capped, and still does after a time seen from a computer whose clock is ahead): a start
/// stamped on it came after every reading of a short session, which was then never measured
/// and stopped at its second turn « impossible à mesurer ».
pub(super) fn session_start() -> u64 {
    crate::model::wall_ms()
}

/// A new reading of the 5-hour window of `meter` (taken at `at`): its rise since `last` is
/// shared between the sessions running on that subscription only, by the tokens each used
/// since then; those of other agents or accounts get nothing of it.
pub(super) fn apply_reading(
    runs: &mut [LiveRun],
    meter: &Meter,
    last: &mut Option<(u64, f32, Option<u64>)>,
    at: u64,
    five: &crate::usage::Window,
) {
    let new_window = last.is_some_and(|(_, _, reset)| !same_window(reset, five.resets_at));
    let Some(rise) = next_rise(last, at, five) else {
        return;
    };
    let sessions: Vec<(Meter, u64)> = runs
        .iter()
        .map(|r| (r.meter(), r.reader.tokens.saturating_sub(r.tokens_counted)))
        .collect();
    for (r, s) in runs.iter_mut().zip(meter_shares(&sessions, meter, rise)) {
        let Some(s) = s else { continue };
        if at >= r.started_wall {
            r.measured = true;
        }
        if new_window {
            // Its limits hold for one window: in the new one, empty at first, its budget goes
            // up to its ceiling.
            r.window_pct = 0.0;
            r.limit = r.ceiling.unwrap_or(r.limit);
        }
        r.pct += s;
        r.window_pct += s;
        r.tokens_counted = r.reader.tokens;
    }
}

/// Each session's share of a rise of the window of `meter` (`sessions`: each one's
/// subscription and the tokens it used since the last reading): None for the sessions on
/// other subscriptions.
pub(super) fn meter_shares(
    sessions: &[(Meter, u64)],
    meter: &Meter,
    rise: f32,
) -> Vec<Option<f32>> {
    let deltas: Vec<u64> = sessions
        .iter()
        .filter(|(m, _)| m == meter)
        .map(|(_, d)| *d)
        .collect();
    let mut shares = split_rise(rise, &deltas).into_iter();
    sessions
        .iter()
        .map(|(m, _)| if m == meter { shares.next() } else { None })
        .collect()
}

/// The last `n` lines of a terminal screen that hold something.
pub(super) fn last_lines(screen: &str, n: usize) -> String {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The longest last output quoted in the note on a silent AI.
const SILENT_OUTPUT_MAX: usize = 200;

/// What the card of an AI silent for 3 minutes says: that, and the last thing it put out,
/// the last lines of its screen without the interface around them (frames, empty input line,
/// key hints), else the last line of its last answer (`last_text`).
pub(super) fn silent_note(screen: &str, last_text: &str) -> String {
    let frame = |c: char| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c);
    let shown: Vec<&str> = screen
        .lines()
        .map(|l| l.trim_matches(frame))
        .filter(|l| l.chars().any(char::is_alphanumeric))
        .filter(|l| {
            !["? for shortcuts", "shift+tab to cycle"]
                .iter()
                .any(|hint| l.contains(hint))
        })
        .collect();
    let mut output = shown[shown.len().saturating_sub(2)..].join(" · ");
    if output.is_empty() {
        output = auto::strip_markers(last_text)
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| l.chars().any(char::is_alphanumeric))
            .unwrap_or_default()
            .to_string();
    }
    let output = crate::richtext::one_line(&output, SILENT_OUTPUT_MAX);
    if output.is_empty() {
        crate::tr!(
            "L'IA ne répond pas depuis 3 min (aucune sortie)",
            "The AI hasn't answered for 3 min (no output)"
        )
        .into()
    } else {
        crate::trf!(
            "L'IA ne répond pas depuis 3 min · dernière sortie : {output}",
            "The AI hasn't answered for 3 min · last output: {output}"
        )
    }
}

/// The rise of the 5-hour window that a new reading (taken at `at`) brings since `last`,
/// which it then becomes; None for the reading already counted. A failed reading never gets
/// here and leaves `last` as it was: what was used meanwhile is counted whole by the next
/// reading that succeeds, so a measure that fails for a while loses nothing of a budget.
pub(super) fn next_rise(
    last: &mut Option<(u64, f32, Option<u64>)>,
    at: u64,
    five: &crate::usage::Window,
) -> Option<f32> {
    let prev = *last;
    if prev.is_some_and(|(a, _, _)| a == at) {
        return None;
    }
    *last = Some((at, five.pct, five.resets_at));
    Some(window_rise(
        prev.map(|(_, p, r)| (p, r)),
        five.pct,
        five.resets_at,
    ))
}

/// How much the 5-hour window rose since the last reading (`prev`: its figure and reset
/// time then). A new window (another reset time) counts from zero; the first reading
/// counts for nothing: what was used before it isn't anyone's.
pub(super) fn window_rise(
    prev: Option<(f32, Option<u64>)>,
    pct: f32,
    resets_at: Option<u64>,
) -> f32 {
    match prev {
        Some((p, reset)) if same_window(reset, resets_at) => (pct - p).max(0.0),
        Some(_) => pct,
        None => 0.0,
    }
}

/// Whether two readings are of the same window, by their reset times.
fn same_window(before: Option<u64>, now: Option<u64>) -> bool {
    match (before, now) {
        (Some(b), Some(n)) => b.abs_diff(n) < 120_000,
        (None, None) => true,
        _ => false,
    }
}

/// A rise of the 5-hour window shared between the running sessions, by the tokens each
/// used since the last reading (evenly when none is known). What each session shows
/// (`LiveRun::pct`) is the sum of its shares since it started: the window's own figure
/// at its start is never in it.
pub(super) fn split_rise(rise: f32, tokens: &[u64]) -> Vec<f32> {
    let total: u64 = tokens.iter().sum();
    let n = tokens.len().max(1) as f32;
    tokens
        .iter()
        .map(|&d| {
            if total > 0 {
                rise * d as f32 / total as f32
            } else {
                rise / n
            }
        })
        .collect()
}

/// What the end message of an autonomous session tells.
pub(super) struct SessionEnd<'a> {
    pub(super) project: &'a str,
    /// Why it stopped (`Stop::text` and the like): a few words, no final full stop.
    pub(super) why: &'a str,
    pub(super) steps: usize,
    /// Commits made, and changed files left without one.
    pub(super) saved: usize,
    pub(super) unsaved: usize,
    /// Share of the current 5-hour window used, in %; 0 when it isn't known.
    pub(super) pct: f32,
    /// In how long it starts again by itself, if it does.
    pub(super) resume_in: Option<String>,
}

/// The inbox message at the end of a session: its title and its text, in everyday words
/// (one sentence per line, the reason first; the report it opens has the technical detail).
pub(super) fn end_message(e: &SessionEnd) -> (String, String) {
    let done = e.why == Stop::MissionDone.text();
    let title = if done {
        crate::trf!(
            "L'IA a terminé son travail sur {}",
            "The AI finished its work on {}",
            e.project
        )
    } else {
        crate::trf!(
            "L'IA s'est arrêtée sur {}",
            "The AI stopped on {}",
            e.project
        )
    };
    let mut lines = vec![];
    if !done {
        let why = e.why.trim().trim_end_matches('.');
        lines.push(crate::trf!("Raison : {why}.", "Reason: {why}."));
    }
    let steps = match e.steps {
        0 => crate::tr!("Aucune étape terminée", "No step finished").to_string(),
        n => {
            let s = crate::i18n::plural(n);
            crate::trf!("{n} étape{s} terminée{s}", "{n} step{s} finished")
        }
    };
    let saved = match e.saved {
        0 => String::new(),
        n => {
            let s = crate::i18n::plural(n);
            crate::trf!(
                ", {n} modification{s} enregistrée{s}",
                ", {n} change{s} saved"
            )
        }
    };
    lines.push(format!("{steps}{saved}."));
    if e.unsaved > 0 {
        let n = e.unsaved;
        let s = crate::i18n::plural(n);
        lines.push(crate::trf!(
            "{n} fichier{s} modifié{s} mais pas encore enregistré{s}.",
            "{n} file{s} changed but not saved yet."
        ));
    }
    if e.pct >= 0.5 {
        lines.push(crate::trf!(
            "Part de votre abonnement utilisée : environ {:.0} %.",
            "Share of your subscription used: about {:.0} %.",
            e.pct
        ));
    }
    // Right after the reason: the card only shows the first lines (`TEXT_LINES`).
    if let Some(left) = &e.resume_in {
        let at = usize::from(!done);
        lines.insert(at, crate::trf!(
            "Elle reprendra toute seule dans {left}, quand votre abonnement le permettra à nouveau.",
            "It will start again by itself in {left}, once your subscription allows it again."
        ));
    }
    (title, lines.join("\n"))
}
