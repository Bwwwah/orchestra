//! The start of a session (`launch_run`): what refuses it, the model it works with, its
//! copy, its terminal, then its record and its live state.

use super::*;
use crate::project::{Project, StepStatus};
use crate::skills::assign::Offer;
use std::borrow::Cow;
use std::path::Path;

// Unix: the terminal of the sessions already running runs `cat`.
#[cfg(all(test, unix))]
mod launch_tests;

/// What a session is asked to do.
pub(in crate::app::orch_ui) struct Launch<'a> {
    pub project: &'a str,
    pub mission: &'a str,
    /// Where it stops, in absolute % of the 5-hour window.
    pub ceiling: f32,
    pub commits: bool,
    pub endless: Option<crate::model::EndConditions>,
    pub agent: Agent,
    /// A security fix (CVE watch), always on a branch of its own named
    /// `orchestra/auto-fix-…`, never on `dev`.
    pub fix: bool,
    /// The model the AI works with (empty: its own default).
    pub model: &'a str,
    /// The only step the session is sent on (`auto::step_mission`; `mission` then only
    /// completes it); it is « doing », reserved for the session, once that has started.
    pub step: Option<&'a str>,
    /// Started from the maestro's plan, merging into main, sending to GitHub and publishing
    /// are the person's (`RunRecord::person_ships`): the copy is on `dev`, never merged into
    /// main nor pushed.
    pub person_ships: bool,
    /// Started again by itself after a limit: the session it goes on (`RunRecord::session`).
    pub goes_on: &'a str,
}

impl<'a> Launch<'a> {
    /// A session on the whole project, with the usual mission, that makes commits.
    pub fn new(project: &'a str, agent: Agent, ceiling: f32) -> Self {
        Launch {
            project,
            mission: "",
            ceiling,
            commits: true,
            endless: None,
            agent,
            fix: false,
            model: "",
            step: None,
            person_ships: false,
            goes_on: "",
        }
    }

    /// What the session takes first: the step it is sent on, else the project's next one.
    fn aim<'p>(&self, pr: &'p Project) -> Result<Cow<'p, Project>, String> {
        // Nothing to work on (and not endless, where the AI finds its steps): it would stop
        // at once, after starting Claude Code for nothing.
        if self.endless.is_none() && !pr.steps.iter().any(|s| s.status != StepStatus::Done) {
            return Err(crate::tr!(
                "aucune étape ouverte : ajoutez des étapes, ou activez « sans fin »",
                "no open step: add steps, or turn on « endless »"
            )
            .into());
        }
        let Some(id) = self.step else {
            return Ok(Cow::Borrowed(pr));
        };
        let step = pr.steps.iter().find(|s| s.id == id);
        if let Some(before) = step.and_then(|s| pr.waiting_titles(s)) {
            return Err(crate::trf!(
                "cette étape attend {before}, à finir avant elle",
                "this step waits for {before}, to finish before it"
            ));
        }
        let aim = pr
            .focused_on(id, &crate::store::computer_id(), crate::model::now_ms())
            .ok_or(crate::tr!(
                "cette étape est terminée, supprimée ou réservée par l'IA d'un autre ordinateur",
                "this step is finished, deleted or reserved by another computer's AI"
            ))?;
        Ok(Cow::Owned(aim))
    }

    /// The AI that works, and the name it reserves its steps with.
    fn ai(&self, aim: &Project) -> Result<(Agent, String), String> {
        // Sent on one step: that step's AI wins over the one given; none: the one given. On
        // the whole project the AI given is kept (the caller already read the first step's,
        // see `start_from_project`): it does its own steps and the free ones, never another
        // AI's, so a session per AI can go on the same project at once.
        let computer = crate::store::computer_id();
        let agent = if self.step.is_some() {
            aim.agent_for_next(self.agent, &computer, crate::model::now_ms())
        } else {
            self.agent
        };
        // What this AI's session reads as its next step (those of other AIs skipped).
        let me = holder_of(agent, &computer);
        // A security fix has its mission: it needs no step of its own.
        if self.step.is_none()
            && !self.fix
            && self.endless.is_none()
            && aim
                .next_step_as(&me, Some(&crate::identity::my_id()), crate::model::now_ms())
                .is_none()
        {
            return Err(crate::trf!(
                "aucune étape pour {} : celles qui restent sont confiées à une autre IA, données à un autre membre, ou attendent une autre équipe",
                "no step for {}: those left are entrusted to another AI, given to another member, or wait for another team",
                agent.label()
            ));
        }
        Ok((agent, me))
    }

    /// Refused when a session already running does the same work. `records`: those of the
    /// workspace.
    fn not_running(
        &self,
        pr: &Project,
        agent: Agent,
        runs: &[LiveRun],
        records: &[crate::model::RunRecord],
    ) -> Result<(), String> {
        // One session at a time per project and per AI. Two different AIs go in parallel: each
        // works in its own copy and reserves its steps under its own name (`Agent::holder`), so
        // they never take the same step. Merging stays per branch.
        if runs
            .iter()
            .any(|r| r.project == self.project && r.agent == agent)
        {
            return Err(crate::tr!(
                "une session tourne déjà sur ce projet avec cette IA",
                "a session is already running on this project with this AI"
            )
            .into());
        }
        // A step that a session running here is doing isn't given to a second one.
        let Some(id) = self.step else {
            return Ok(());
        };
        let computer = crate::store::computer_id();
        let held = pr
            .steps
            .iter()
            .find(|s| s.id == id)
            .map_or("", |s| s.held_by.as_str());
        if runs.iter().any(|r| {
            r.project == self.project
                && (held == holder_of(r.agent, &computer)
                    || records.iter().any(|x| x.id == r.id && x.step == id))
        }) {
            return Err(crate::tr!(
                "une session travaille déjà sur cette étape",
                "a session is already working on this step"
            )
            .into());
        }
        Ok(())
    }

    /// The model, estimated before anything starts from the step the AI will take first.
    fn pick_model(&self, pr: &Project, aim: &Project, agent: Agent, me: &str) -> Picked {
        let saving = pr.launch.as_ref().map(|l| l.saving).unwrap_or_default();
        let difficulty = crate::catalog::estimate_session(
            aim,
            self.mission,
            self.fix,
            me,
            crate::model::now_ms(),
        )
        .with_saving(saving, self.fix);
        // A restart keeps the model first chosen (Vibe: only while its list still has it).
        // Else the one the person imposed for the step taken first, or for the project. Else
        // the cheapest able to do the step, among the models of the AI chosen in the card,
        // whose limits were just checked. None found (Vibe without its own list): the AI's own
        // default.
        let kept = crate::catalog::still_offered(agent, self.model);
        let (model, reason, saving) = if !kept.trim().is_empty() {
            (
                kept.to_string(),
                auto::restart_model_reason().to_string(),
                saving,
            )
        } else if let Some(i) = crate::catalog::imposed(aim, agent, me, crate::model::now_ms()) {
            // A model the person imposed wins over the economy slider: it picks neither the
            // model nor a thinking level, which stays the AI's own.
            (i.model, i.reason, crate::model::Saving::Balanced)
        } else {
            match crate::catalog::choose(
                &[(agent, crate::catalog::available(agent))],
                difficulty.tier,
            ) {
                Some(c) => (c.model.id, c.reason, saving),
                None => (
                    kept.to_string(),
                    auto::default_model_reason().to_string(),
                    saving,
                ),
            }
        };
        Picked {
            model,
            reason,
            saving,
            difficulty: format!("{} · {}", difficulty.tier.label(), difficulty.reason),
        }
    }

    /// Sent on a step done on a branch of its own: the copy starts there, and its work goes
    /// back there. Empty: no such branch.
    fn step_branch(&self, pr: &Project) -> String {
        self.step
            .and_then(|id| pr.steps.iter().find(|s| s.id == id))
            .map(|s| s.branch.clone())
            .unwrap_or_default()
    }

    fn make_copy(
        &self,
        pr: &Project,
        folder: &str,
        title: &str,
        code: bool,
    ) -> Result<auto::Copy, String> {
        let from = self.step_branch(pr);
        if self.fix {
            auto::make_copy(folder, &format!("fix {title}"), false, code)
        } else if !from.is_empty() {
            auto::make_copy_from(folder, title, &from)
        } else {
            auto::make_copy(folder, title, self.person_ships || !on_main(pr), code)
        }
    }

    /// The mission kept in the record, to start again (on one step, only what completes its
    /// mission), and the one the AI is given: with why, for a step of `pr` sent back.
    fn missions(&self, pr: &Project) -> (String, String) {
        let kept = match self.step {
            None if self.mission.trim().is_empty() => default_mission().to_string(),
            _ => self.mission.trim().to_string(),
        };
        let given = match self.step {
            Some(id) => {
                let step = pr.steps.iter().find(|s| s.id == id);
                let back = step.and_then(|s| s.sent_back.as_ref());
                auto::step_mission(id, back, &kept)
            }
            None => kept.clone(),
        };
        (kept, given)
    }
}

/// The folder the project's sessions work on.
fn folder_of(pr: &Project) -> Result<String, String> {
    let folder = pr.folder.trim().to_string();
    if folder.is_empty() {
        return Err(crate::tr!(
            "indiquez d'abord le dossier du projet",
            "set the project's folder first"
        )
        .into());
    }
    Ok(folder)
}

/// The AI chosen: wired for working alone, plugged in, and allowed by the space.
pub(super) fn usable(agent: Agent, plugged: &[crate::setup::Ai]) -> Result<(), String> {
    if !agent.ready() {
        return Err(crate::trf!(
            "le travail autonome n'est pas encore possible avec {}",
            "autonomous work isn't possible yet with {}",
            agent.label()
        ));
    }
    if !plugged.contains(&agent.ai()) {
        return Err(crate::trf!(
            "{} n'est pas branché (Paramètres › IA)",
            "{} isn't plugged in (Settings › AI)",
            agent.label()
        ));
    }
    match crate::space::refusal(agent.ai().key(), agent.label()) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// What the session may use of the subscription: its ceiling (absolute, % of the 5-hour
/// window) and its share from its start. `fig`: the figures of the AI chosen, on the account
/// it works on: never another AI's (Claude Code's window full doesn't stop a Codex session,
/// nor the reverse) nor another account's.
pub(super) fn room(
    agent: Agent,
    fig: Figures,
    o: &crate::model::OrchSettings,
    ceiling: f32,
) -> Result<(f32, f32), String> {
    let global = o.five_limit(agent);
    if let Some(f) = fig.five
        && f >= global
    {
        let left = fig
            .five_reset
            .and_then(|r| crate::usage::until(r, crate::model::now_ms()));
        let when = left
            .map(|l| {
                crate::trf!(
                    " ; la fenêtre de 5 h repart à zéro dans {}",
                    "; the 5-hour window resets in {}",
                    crate::usage::left_text(l)
                )
            })
            .unwrap_or_default();
        return Err(crate::trf!(
            "la limite de {} ({:.0} %) est déjà atteinte{when}",
            "{}'s limit ({:.0} %) is already reached{when}",
            agent.label(),
            global
        ));
    }
    // Never past the global limit; a ceiling already reached would stop the session at its
    // first turn.
    let ceiling = ceiling.min(global);
    if let Some(f) = fig.five
        && f >= ceiling
    {
        return Err(crate::trf!(
            "le plafond choisi ({ceiling:.0} %) est déjà atteint : la fenêtre de 5 h est à {f:.0} %",
            "the ceiling chosen ({ceiling:.0} %) is already reached: the 5-hour window is at {f:.0} %"
        ));
    }
    if let Some(w) = fig.week
        && crate::usage::near_reserve(w, o.week_limit_of(agent), 0.0)
    {
        return Err(crate::trf!(
            "la réserve minimum de {} ({:.0} %) est atteinte ou trop proche",
            "{}'s minimum reserve ({:.0} %) is reached or too near",
            agent.label(),
            o.reserve_of(agent)
        ));
    }
    // For the record and as a second guard (the whole ceiling while the window's figure is
    // unknown).
    let ceiling = ceiling_kept(ceiling, global);
    let limit = (ceiling - fig.five.unwrap_or(0.0)).max(1.0);
    Ok((ceiling, limit))
}

/// The options of the space's own AI in the command `cmd`.
fn with_space_options(mut cmd: String, run: &crate::space::SpaceAiRun) -> String {
    if !run.args.is_empty()
        && let Some(rest) = cmd.strip_prefix("codex ")
    {
        let opts: Vec<String> = run
            .args
            .iter()
            .map(|a| crate::sessions::launch_quote(a))
            .collect();
        cmd = format!("codex {} {rest}", opts.join(" "));
    }
    // After the command's own MCP servers, which they complete.
    for a in &run.late_args {
        cmd.push(' ');
        cmd.push_str(&crate::sessions::launch_quote(a));
    }
    cmd
}

/// The model a session starts with.
struct Picked {
    /// Empty: the AI's own default.
    model: String,
    reason: String,
    /// The thinking level.
    saving: crate::model::Saving,
    difficulty: String,
}

/// A session nothing refuses, its copy made: its terminal, first prompt, record and live
/// state are drawn from it.
struct Start<'a> {
    l: Launch<'a>,
    pr: &'a Project,
    title: String,
    agent: Agent,
    /// The person's account it works on (None: the usual one, or the space's own AI).
    account: Option<crate::accounts::Account>,
    /// The space's own AI for this agent, if it provides one: its model, its gateway and key
    /// (in the environment), its options after the program's name.
    space_ai: Option<crate::space::SpaceAiRun>,
    picked: Picked,
    ceiling: f32,
    limit: f32,
    copy: auto::Copy,
    commits: bool,
    /// None unless the project's Craft module is on.
    craft: Vec<crate::catalog::CraftLaunch>,
    /// The team of the step it takes first.
    team: Option<crate::model::Team>,
}

impl Start<'_> {
    /// The model given to the command: the space's own AI has its own.
    fn model(&self) -> &str {
        if self.space_ai.is_some() {
            ""
        } else {
            &self.picked.model
        }
    }

    /// Writes the AI's files in the copy; the command to type there.
    fn command(&self, o: &crate::model::OrchSettings) -> Result<String, String> {
        let cwd = Path::new(&self.copy.worktree);
        let home = match &self.account {
            Some(a) => a.home.clone(),
            None => crate::accounts::usual_home(self.agent),
        };
        self.agent.write_config(
            cwd,
            self.commits,
            &o.extra_tools,
            &self.picked.model,
            &self.craft,
            &home,
        )?;
        self.agent.keep_project(cwd, self.l.project)?;
        self.agent.keep_task(cwd, self.l.step)?;
        let off = self.agent.other_servers_off(cwd, &self.craft, &home)?;
        let cmd = self.agent.command_mode(
            cwd,
            self.commits,
            &o.extra_tools,
            self.model(),
            self.picked.saving,
            // In a project in auto mode, Claude Code decides by itself what it runs.
            self.pr.session_mode(),
            &self.craft,
            &off,
        );
        Ok(match &self.space_ai {
            Some(run) => with_space_options(cmd, run),
            None => cmd,
        })
    }

    /// The terminal, the AI starting in it. `key`: the account's.
    fn terminal(
        &self,
        ctx: &egui::Context,
        settings: &crate::model::Settings,
        key: Option<String>,
    ) -> Result<Term, String> {
        let cmd = self.command(&settings.orch)?;
        let mut envs = match &self.space_ai {
            Some(run) => run.env.clone(),
            None => crate::sync::api_env(settings, self.agent),
        };
        // For an AI whose MCP servers can't be set per session (Antigravity): they inherit it.
        let space = store::space_id();
        if space != crate::space::LOCAL {
            envs.push(("ORCHESTRA_SPACE".into(), space));
        }
        // Never in `session_env`, whose values are on the command line.
        if let Some(key) = key {
            envs.push((auto::VIBE_KEY_VAR.into(), key));
        }
        // A Rust project's copies share one build folder (`cargo_share`).
        let cwd = Path::new(&self.copy.worktree);
        let mut session_env = self.agent.session_env_on(cwd, self.account.as_ref());
        session_env.vars.extend(crate::cargo_share::vars(
            self.agent,
            &self.copy.root,
            &self.copy.worktree,
        ));
        // The project's GitHub account, for what the session does with git and gh.
        let github = crate::git::account::of_project(self.l.project, cwd)?;
        session_env.vars.extend(crate::git::account::session_vars(&github)?);
        let title = &self.title;
        let ctx = ctx.clone();
        let mut term = Term::spawn_once_env(
            &crate::trf!("Autonome · {title}", "Autonomous · {title}"),
            &self.copy.worktree,
            &cmd,
            &envs,
            &session_env,
            move || ctx.request_repaint_after(Duration::from_millis(200)),
        )?;
        term.resize(42, 140);
        Ok(term)
    }

    /// The first prompt: the mission, then the rules of this session. `skills`: what is said of
    /// them.
    fn prompt(&self, ws: &crate::model::Workspace, mission: &str, skills: &str) -> String {
        let (project, endless) = (self.l.project, self.l.endless.as_ref());
        let mut out = auto::mission_prompt(
            &self.title,
            project,
            &self.copy.branch,
            mission,
            self.commits,
        );
        out += &auto::craft_copy_rule(self.agent, &self.craft);
        out += auto::craft_off_rule(self.pr.has_module(crate::project::Module::Craft));
        out += skills;
        // On the whole project, each step's team is said when the AI takes it (`update_step`).
        if self.l.step.is_some()
            && let Some(team) = &self.team
        {
            out += &crate::mockups::note(team, self.agent);
            let step = self.pr.steps.iter().find(|s| Some(s.id.as_str()) == self.l.step);
            if let Some(s) = step.filter(|_| team.id == crate::teams::DESIGN) {
                out += &crate::mockups::again_note(project, s);
            }
        }
        // The mockup chosen in its group, its picture put in the copy.
        if let Some(s) = self.pr.steps.iter().find(|s| Some(s.id.as_str()) == self.l.step) {
            let copy = Path::new(&self.copy.worktree);
            out += &crate::task_images::hand_over(s, Some(copy));
            out += &crate::mockups::hand_over(project, self.pr, s, Some(copy));
            out += &crate::compare::note(self.pr, s, self.agent, Some(copy));
        }
        if let Some(c) = endless {
            out += &auto::endless_rule(project, !c.when_done);
        }
        if self.l.person_ships && !self.copy.branch.is_empty() {
            out += &auto::ships_rule();
        }
        // Last: nothing of Orchestra's follows what a page says.
        out += &auto::objectives_note(
            &ws.objectives(project),
            endless.is_some_and(|c| !c.when_done),
        );
        out += &auto::lessons_note(&ws.lessons(project));
        out
    }

    fn account_id(&self) -> String {
        self.account
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_default()
    }

    /// Its line in the history. `mission`: the one kept (`Launch::missions`).
    fn record(&self, id: &str, mission: String) -> crate::model::RunRecord {
        crate::model::RunRecord {
            id: id.to_string(),
            project: self.l.project.to_string(),
            title: self.title.clone(),
            tool: self.agent.label().into(),
            account: self.account_id(),
            root: self.copy.root.clone(),
            worktree: self.copy.worktree.clone(),
            branch: self.copy.branch.clone(),
            into: self.l.step_branch(self.pr),
            started: crate::model::now_ms(),
            commits_allowed: self.commits,
            mission,
            step: self.l.step.unwrap_or_default().to_string(),
            limit: self.limit,
            ceiling: self.ceiling,
            endless: self.l.endless.clone(),
            model: auto::model_arg(self.model())
                .unwrap_or_default()
                .to_string(),
            difficulty: self.picked.difficulty.clone(),
            model_reason: self.picked.reason.clone(),
            mode: self.agent.effective_mode(self.pr.session_mode()),
            person_ships: self.l.person_ships,
            goes_on: self.l.goes_on.to_string(),
            ..Default::default()
        }
    }

    /// Its live state, the AI starting in `term`.
    fn live(
        self,
        id: String,
        term: Term,
        first_prompt: String,
        settings: &crate::model::Settings,
    ) -> LiveRun {
        let o = &settings.orch;
        let steps_at_start: Vec<(String, bool)> = self
            .pr
            .steps
            .iter()
            .map(|s| (s.id.clone(), s.status == StepStatus::Done))
            .collect();
        let done = steps_at_start.iter().filter(|(_, done)| *done);
        let use_log = crate::calib::UseLog::new(done.map(|(id, _)| id.clone()).collect());
        LiveRun {
            id,
            project: self.l.project.to_string(),
            account: self.account_id(),
            title: self.title,
            agent: self.agent,
            term,
            phase: Phase::Starting(Instant::now()),
            next: Some(first_prompt.clone()),
            first_prompt,
            steps_done: 0,
            paused_wall: 0,
            quota_reset: None,
            week_at_turn: None,
            week_turn: 0.0,
            last_line: match &self.account {
                Some(a) => crate::trf!(
                    "Démarrage de {} sur le compte « {} »…",
                    "Starting {} on the account “{}”…",
                    self.agent.label(),
                    a.name
                ),
                None => crate::trf!("Démarrage de {}…", "Starting {}…", self.agent.label()),
            },
            reader: auto::Reader::on(self.account.map(|a| a.home)),
            since: std::time::SystemTime::now() - Duration::from_secs(2),
            verified_at: self.copy.base.clone(),
            base: self.copy.base,
            root: self.copy.root,
            worktree: self.copy.worktree,
            person_ships: self.l.person_ships,
            limit: self.limit,
            ceiling: Some(self.ceiling),
            pct: 0.0,
            window_pct: 0.0,
            tokens_counted: 0,
            turns: 0,
            max_turns: o.max_turns.max(1),
            stop: None,
            summarizing: false,
            steps_at_turn: steps_at_start.iter().map(|(id, _)| id.clone()).collect(),
            steps_at_start,
            screen_hash: 0,
            screen_changed: Instant::now(),
            denials: 0,
            silent: String::new(),
            nudged: false,
            started_wall: session_start(),
            measured: false,
            endless: self.l.endless,
            done_streak: 0,
            waiting: None,
            hold: Default::default(),
            paused_screen: 0,
            budget_micro: o.budget_micro(settings.api_mode(self.agent.ai().key())),
            check: None,
            checked: vec![],
            failures: HashMap::new(),
            check_log: Default::default(),
            use_log,
            paused_ms: 0,
            redo: None,
            switch_model: None,
        }
    }
}

impl NotesApp {
    /// Start an autonomous session on a project. An error: why it didn't start.
    pub(in crate::app::orch_ui) fn launch_run(
        &mut self,
        ctx: &egui::Context,
        l: Launch,
    ) -> Result<(), String> {
        let page = self
            .ws
            .page(l.project)
            .ok_or(crate::tr!("projet introuvable", "project not found"))?;
        let pr = page.project.as_ref().ok_or(crate::tr!(
            "ce n'est pas un projet",
            "this is not a project"
        ))?;
        let title = page.display_title();
        let folder = folder_of(pr)?;
        // A team's step is entrusted to the team's AI, unless the person chose one for it.
        let here = self.agents_here();
        let aim = crate::team_ai::entrusted(l.aim(pr)?, &self.ws.teams, l.agent, &here);
        let (agent, me) = l.ai(&aim)?;
        l.not_running(pr, agent, &self.orch.runs, &self.ws.runs)?;
        usable(agent, &self.ais.plugged())?;
        // Looked at before anything is made: an account that can't be used stops here.
        // A security fix isn't a team's work.
        let team = (!l.fix)
            .then(|| first_team(&self.ws, agent, l.project, l.step).cloned())
            .flatten();
        let account = crate::team_ai::account(agent, l.project, team.as_ref())?;
        let fig = self.agent_figures(agent, account.as_ref());
        let (ceiling, limit) = room(agent, fig, &self.ws.settings.orch, l.ceiling)?;
        // The limits are checked with Claude Code's own figures: they come through the status line.
        // Not only in place: working (a status line left by an Orchestra since moved or
        // deleted measures nothing, and the session would stop as unmeasured).
        if agent == Agent::ClaudeCode && !crate::usage::tracking_works(account.as_ref()) {
            let exe = std::env::current_exe().unwrap_or_default();
            crate::usage::start_tracking(&exe, account.as_ref())?;
            // What the sidebar says is the usual account's.
            if account.is_none() {
                self.ais.tracking = true;
            }
        }
        // The session checks interfaces with take_screenshot, which macOS only allows once
        // Orchestra has the « Screen Recording » permission: ask for it now (once per launch).
        let mut granted_version = self.ws.settings.screen_granted_version.clone();
        crate::screen::ensure_permission(&mut granted_version);
        let code = crate::project::code_kind(&folder, pr.code);
        let picked = l.pick_model(pr, &aim, agent, &me);
        let space_ai = crate::space::ai_run(agent.ai().key());
        // Without its key, an account stops before a copy is made.
        let key = account.as_ref().map_or(Ok(None), |a| a.key())?;
        let copy = l.make_copy(pr, &folder, &title, code)?;
        let (project, step) = (l.project, l.step);
        let start = Start {
            // A project without code makes no commit (the switch isn't shown for it), and
            // without git (worked on in its own folder) there is none to make.
            commits: l.commits && code && !copy.branch.is_empty(),
            craft: agent.session_craft(Path::new(&copy.worktree), pr),
            l,
            pr,
            title,
            agent,
            account,
            space_ai,
            picked,
            ceiling,
            limit,
            copy,
            team,
        };
        let term = start.terminal(ctx, &self.ws.settings, key)?;
        // A problem found in the project is only a warning: the session goes on.
        let issues = crate::preflight::scan(Path::new(&start.copy.worktree));
        let open = crate::skills::autonomous::Open::of(project, pr);
        let ready = crate::team_ai::ready_skills(&open);
        // The skills of the task, unless the AI that sorted it chose them.
        let task = step.and_then(|id| pr.steps.iter().find(|s| s.id == id));
        // Those it would have had with the person's consent are asked about, once.
        let consent = match task.filter(|_| agent.reads_skills()) {
            Some(s) => {
                let signals = || crate::skills::signals::detect(&pr.folder, pr.template);
                let picker = pr.skills_picked_by();
                Some(crate::skills::consent::ask(project, s, &open, picker, &self.ws.teams, signals))
            }
            None => None,
        };
        // The team's skills that wait for it, or were refused, aren't told again.
        let theirs = match (&consent, &start.team) {
            (Some(_), Some(t)) => {
                let kept = crate::start_asks::kept(&t.id);
                let store = crate::skills::github::store_dir();
                let mut names = crate::skills::shelf::up_to_the_person(&store, &open);
                names.retain(|n| !crate::start_asks::is_kept(&kept, n));
                names
            }
            _ => Vec::new(),
        };
        let told: Vec<String> = ready.iter().cloned().chain(theirs).collect();
        let (mut asks, mut asks_kept) =
            crate::start_asks::look(project, pr, start.team.as_ref(), &told);
        match consent {
            Some(Ok(Some(c))) => asks.push(crate::start_asks::Ask::Consent(c)),
            Some(Err(e)) => asks_kept = Err(e),
            _ => {}
        }
        let (skills, said) = match task {
            Some(s) => {
                use crate::skills::assign;
                let offer = Offer::read(&open, pr.skills_picked_by(), &self.ws.teams);
                let signals = || crate::skills::signals::detect(&pr.folder, pr.template);
                let chosen = assign::choose(s, &self.ws.teams, &offer, signals);
                let of = crate::team_ai::team_of(s, &self.ws.teams).map(|t| t.id.as_str());
                let kept = chosen.as_ref().or(s.skills.as_ref());
                let list = kept.map(|k| offer.usable(k, of)).unwrap_or_default();
                (chosen, assign::note(agent, &offer, &list))
            }
            None => (None, auto::skills_rule(agent, !ready.is_empty()).to_string()),
        };
        let id = crate::model::new_id();
        let (kept, mission) = start.l.missions(pr);
        let first_prompt = start.prompt(&self.ws, &mission, &said);
        // The AI is told to draw there; without it, it makes the folder itself.
        if step.is_some() && start.team.as_ref().is_some_and(|t| t.id == crate::teams::DESIGN) {
            let _ = crate::mockups::work_folder(Path::new(&start.copy.worktree));
        }
        let rec = start.record(&id, kept);
        let session = rec.session().to_string();
        let live = start.live(id, term, first_prompt, &self.ws.settings);
        // A new session replaces any planned restart of this project.
        let replaced = cancel_resumes(&mut self.ws.runs, project);
        self.ws.runs.push(rec);
        self.ws.settings.screen_granted_version = granted_version;
        self.dirty_since.get_or_insert_with(Instant::now);
        self.orch.runs.push(live);
        self.writing_as(&session, |app| {
            app.tell_security(project, issues);
            for ask in asks {
                let gone = crate::start_asks::send(&mut app.ws, project, ask);
                app.inbox_removed.extend(gone);
            }
            if let Err(e) = asks_kept {
                app.fail(e);
            }
        });
        // The step a replaced restart was waiting on is released.
        for left in replaced {
            if Some(left.step.as_str()) != step {
                self.end_run_step(&left, &StepIssue::Interrupted);
            }
        }
        // Now that the session exists: its step shows « doing », under the name its own MCP
        // server reserves with, which its update_step then renews.
        if let Some(id) = step
            && let Some(pr) = self.ws.page_mut(project).and_then(|p| p.project.as_mut())
        {
            if skills.is_some() {
                pr.set_step_skills(id, skills);
            }
            pr.start_step(id, &holder_of(agent, &crate::store::computer_id()));
        }
        Ok(())
    }

    /// A message about what the scan of `project` found, only for what is new or is to be
    /// told again.
    fn tell_security(&mut self, project: &str, issues: Vec<crate::preflight::Issue>) {
        use crate::preflight::known;
        let (news, saved) = known::look(project, issues);
        if let Some(news) = news {
            let root = self.security_root(project);
            let gone = known::send(&mut self.ws, project, &news, root.as_deref());
            self.inbox_removed.extend(gone);
        }
        if let Err(e) = saved {
            self.fail(e);
        }
        self.security_changed(project);
    }
}
