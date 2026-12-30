//! The terminal dock at the bottom of the window: one tab per terminal, the grid drawn
//! cell by cell, keys sent to the program while the terminal has focus.

use super::*;
use crate::accounts::Account;
use crate::auto::Agent;
use crate::terminal::{SessionEnv, Term, key_bytes, palette};

/// "Open a terminal" asked from anywhere in the window (a button deep in a panel stores it,
/// the app picks it up at the end of the frame).
#[derive(Clone, Default)]
pub struct TermRequest {
    pub title: String,
    pub cwd: String,
    pub cmd: Option<String>,
    /// Typed into the program once it has started.
    pub input: Option<String>,
    /// Environment variables handed to the program (a test version's `ORCHESTRA_DIR`).
    pub env: Vec<(String, String)>,
    pub on: On,
    /// Confirmed for this once: the terminal comes back with the app as a plain shell.
    pub once: bool,
}

/// The account of the AI that a terminal's command starts.
#[derive(Clone, Default)]
pub enum On {
    /// The one chosen for the project of the folder; a conversation reopened, its own.
    #[default]
    Project,
    /// The usual one, whatever was chosen: signing in to it, installing the AI.
    Usual,
    /// The added account it signs in to (`request_login`).
    SignIn(Account),
}

fn request_key() -> egui::Id {
    egui::Id::unique("term-request")
}

pub fn request(ctx: &egui::Context, title: &str, cwd: &str, cmd: Option<String>) {
    request_with_input(ctx, title, cwd, cmd, None);
}

pub fn request_with_input(
    ctx: &egui::Context,
    title: &str,
    cwd: &str,
    cmd: Option<String>,
    input: Option<String>,
) {
    send(
        ctx,
        TermRequest {
            title: title.into(),
            cwd: cwd.into(),
            cmd,
            input,
            ..Default::default()
        },
    );
}

/// `request` with environment variables for the program.
pub fn request_with_env(
    ctx: &egui::Context,
    title: &str,
    cwd: &str,
    cmd: Option<String>,
    env: Vec<(String, String)>,
) {
    send(
        ctx,
        TermRequest {
            title: title.into(),
            cwd: cwd.into(),
            cmd,
            env,
            ..Default::default()
        },
    );
}

/// Open `agent` in `cwd`, on the account chosen for its project (`Agent::by_hand`).
pub fn request_ai(ctx: &egui::Context, agent: Agent, cwd: &str, model: &str, prompt: &str) {
    let open = agent.by_hand(model, prompt);
    send(
        ctx,
        TermRequest {
            title: agent.label().into(),
            cwd: cwd.into(),
            cmd: Some(open.cmd),
            input: open.input,
            env: open.env,
            ..Default::default()
        },
    );
}

/// Run an AI added by hand in `cwd`, for `task` if any. Only once the person confirmed it.
pub fn request_own(ctx: &egui::Context, ai: &crate::own_ai::OwnAi, cwd: &str, task: Option<&str>) {
    let run = ai.run(task);
    send(
        ctx,
        TermRequest {
            title: ai.name.clone(),
            cwd: cwd.into(),
            cmd: Some(run.cmd),
            input: run.input,
            once: true,
            ..Default::default()
        },
    );
}

/// Install an AI or sign in to its usual account, in the person's home folder.
pub fn request_usual(ctx: &egui::Context, title: &str, cmd: String, input: Option<String>) {
    let home = dirs::home_dir().unwrap_or_default();
    send(
        ctx,
        TermRequest {
            title: title.into(),
            cwd: home.display().to_string(),
            cmd: Some(cmd),
            input,
            on: On::Usual,
            ..Default::default()
        },
    );
}

/// Sign in to an added account, in its own folder. False for an AI without such a command.
pub fn request_login(ctx: &egui::Context, account: &Account) -> bool {
    let Some(cmd) = account.login() else {
        return false;
    };
    let home = dirs::home_dir().unwrap_or_default();
    send(
        ctx,
        TermRequest {
            title: crate::trf!(
                "Connexion · {} · {}",
                "Sign in · {} · {}",
                account.agent.label(),
                account.name
            ),
            cwd: home.display().to_string(),
            cmd: Some(cmd.into()),
            on: On::SignIn(account.clone()),
            ..Default::default()
        },
    );
    true
}

/// `cmd` as the shell runs it on `account` (None: the usual one), the variables handed to the
/// shell, and those set again after its profile.
type OnAccount = (Option<String>, Vec<(String, String)>, SessionEnv);

fn on_account(cmd: Option<String>, account: Option<&Account>) -> Result<OnAccount, String> {
    let (Some(a), Some(c)) = (account, &cmd) else {
        return Ok((cmd, vec![], SessionEnv::default()));
    };
    let (c, envs) = a.command(c)?;
    Ok((Some(c), envs, a.session_env()))
}

/// The terminal asked for, not taken yet.
#[cfg(test)]
pub fn asked(ctx: &egui::Context) -> Option<TermRequest> {
    ctx.data(|d| d.get_temp(request_key()))
}

fn send(ctx: &egui::Context, r: TermRequest) {
    ctx.data_mut(|d| d.insert_temp(request_key(), r));
}

const FONT: f32 = 13.0;

fn rgb((r, g, b): (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn color(c: vt100::Color, default: Color32, dark: bool) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => rgb(palette(i, dark)),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

impl NotesApp {
    /// Start the terminal a button asked for, if any.
    pub(super) fn take_term_request(&mut self, ctx: &egui::Context) {
        // Text waiting for a program to start: typed after a few seconds.
        for term in self.terms.iter_mut() {
            if let Some((at, text)) = term.pending.take() {
                if at.elapsed().as_secs_f32() >= 4.0 {
                    term.paste(&text);
                    term.write(b"\r");
                } else {
                    term.pending = Some((at, text));
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
            }
        }
        let Some(r) = ctx.data_mut(|d| d.remove_temp::<TermRequest>(request_key())) else {
            return;
        };
        // An AI the space shown doesn't allow isn't started (a plain shell always is).
        if let Some(ai) = r.cmd.as_deref().and_then(super::ai_ui::ai_of_command)
            && let Some(why) = crate::space::refusal(ai.key(), ai.label())
        {
            self.info(crate::trf!(
                "{} non lancé : {why}.",
                "{} not started: {why}.",
                ai.label()
            ));
            return;
        }
        // The space's own AI for this agent: its settings in the environment, its options
        // after the program's name. Signing in to one's own account takes none of them.
        let space_ai = r
            .cmd
            .as_deref()
            .filter(|c| {
                *c != crate::claude_account::LOGIN_COMMAND && !matches!(r.on, On::SignIn(_))
            })
            .and_then(super::ai_ui::ai_of_command)
            .and_then(|ai| crate::space::ai_run(ai.key()));
        let account = match (&r.on, r.cmd.as_deref()) {
            (On::SignIn(a), _) => Ok(Some(a.clone())),
            (On::Project, Some(c)) if space_ai.is_none() => self.account_for(c, &r.cwd),
            _ => Ok(None),
        };
        let cmd = match (&space_ai, r.cmd.as_deref()) {
            (Some(run), Some(c)) if !run.args.is_empty() || !run.late_args.is_empty() => {
                let (prog, rest) = c.split_once(' ').unwrap_or((c, ""));
                let opts: Vec<String> = run
                    .args
                    .iter()
                    .chain(&run.late_args)
                    .map(|a| crate::sessions::launch_quote(a))
                    .collect();
                Some(
                    format!("{prog} {} {rest}", opts.join(" "))
                        .trim_end()
                        .to_string(),
                )
            }
            _ => r.cmd.clone(),
        };
        // Only what runs holds the rule on the steps: the terminal remembers the plain command.
        let told = match cmd.as_deref() {
            Some(c) if self.chats().reopened_by(c) => Some(crate::sync::handover::in_terminal(c)),
            _ => cmd.clone(),
        };
        // One that can't be used stops here: never on another account in its place.
        let ready = account.and_then(|a| {
            let mut on = on_account(told, a.as_ref())?;
            if matches!(r.on, On::Project) {
                on.2.vars.extend(self.github_vars(r.cmd.as_deref(), &r.cwd)?);
            }
            Ok((on, a))
        });
        let ((run, key, session), account) = match ready {
            Ok(x) => x,
            Err(why) => {
                self.fail(crate::trf!(
                    "Terminal non ouvert : {why}.",
                    "Terminal not opened: {why}."
                ));
                return;
            }
        };
        let mut envs = space_ai.map(|r| r.env).unwrap_or_default();
        envs.extend(r.env.iter().cloned());
        envs.extend(key);
        let title = match (&r.on, &account) {
            (On::Project, Some(a)) => format!("{} · {}", r.title, a.name),
            _ => r.title.clone(),
        };
        let c2 = ctx.clone();
        match Term::spawn_env(&title, &r.cwd, run.as_deref(), &envs, &session, move || {
            c2.request_repaint()
        }) {
            Ok(mut t) => {
                t.cmd = cmd.filter(|_| !r.once);
                t.account = account.map(|a| a.id).unwrap_or_default();
                if let Some(text) = r.input.clone() {
                    t.pending = Some((std::time::Instant::now(), text));
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
                self.terms.push(t);
                self.term_active = self.terms.len() - 1;
                self.term_open = true;
                self.term_focus = true;
            }
            Err(e) => self.fail(crate::trf!(
                "Impossible d'ouvrir le terminal : {e}",
                "Couldn't open the terminal: {e}"
            )),
        }
    }

    /// What makes the AI started by `cmd` in `cwd` use its project's GitHub account. Nothing
    /// for a plain shell: it is the person's, and `gh auth login` runs in one.
    fn github_vars(
        &self,
        cmd: Option<&str>,
        cwd: &str,
    ) -> Result<Vec<(&'static str, String)>, String> {
        use crate::git::account;
        if cmd.and_then(super::ai_ui::ai_of_command).is_none() {
            return Ok(vec![]);
        }
        let folder = crate::project::normalize_folder(cwd);
        match crate::accounts::project_of(&self.ws, &folder) {
            Some(p) => account::session_vars(&account::of_project(p, &folder)?),
            None => Ok(vec![]),
        }
    }

    /// The added account the AI started by `cmd` in `cwd` works on; None: the usual one, or no
    /// AI. A conversation is reopened where it is, whatever the project's choice now.
    fn account_for(&self, cmd: &str, cwd: &str) -> Result<Option<Account>, String> {
        let ai = super::ai_ui::ai_of_command(cmd);
        let Some(agent) = Agent::ALL.into_iter().find(|a| Some(a.ai()) == ai) else {
            return Ok(None);
        };
        if let Some(id) = crate::sync::resumed_session(cmd) {
            return Ok(crate::accounts::of_session(agent, id));
        }
        let folder = crate::project::normalize_folder(cwd);
        let project = crate::accounts::project_of(&self.ws, &folder);
        crate::accounts::chosen(agent, project)
    }

    /// What the « Terminal » button of the AI bubble does on the pages of project `pid`. None
    /// for a project that isn't code, without the Terminal module or its folder on this
    /// computer, or with no AI here that opens in a terminal: there is no such button then.
    pub(super) fn terminal_click(&self, pid: &str) -> Option<TermClick> {
        let pr = self.ws.page(pid)?.project.as_ref()?;
        let folder = terminal_folder(pr)?;
        let here = |t: &Term| {
            let dir = crate::project::normalize_folder(&t.cwd);
            // Below its folder, unless that is another project's.
            dir == folder
                || dir.starts_with(&folder)
                    && self.ws.project_for_path(&dir).is_some_and(|p| p.id == pid)
        };
        let terms: Vec<Option<&str>> = self
            .terms
            .iter()
            .map(|t| t.cmd.as_deref().filter(|_| !t.exited() && here(t)))
            .collect();
        if let Some(i) = ai_terminal(&terms, self.term_active) {
            let shown = self.term_open && i == self.term_active;
            return Some(if shown { TermClick::Hide } else { TermClick::Show(i) });
        }
        let live = self.agents.by_project.get(pid).and_then(|l| l.first());
        let last = live.map(|s| s.tool.name()).or_else(|| {
            let last = pr.sessions.iter().max_by_key(|s| s.last_activity)?;
            Some(last.tool.as_str())
        });
        let agent = project_ai(&self.terminal_ais(), pr.launch.as_ref(), last)?;
        Some(TermClick::Open(agent, pr.folder.trim().to_string()))
    }

    pub(super) fn apply_terminal_click(&mut self, ctx: &egui::Context, click: TermClick) {
        match click {
            TermClick::Hide => self.term_open = false,
            TermClick::Show(i) => {
                self.term_active = i;
                self.term_open = true;
                self.term_focus = true;
            }
            TermClick::Open(agent, folder) => request_ai(ctx, agent, &folder, "", ""),
        }
    }

    /// Reopen the terminals that were open when the app was last closed.
    pub(super) fn restore_terminals(&mut self, ctx: &egui::Context) {
        for saved in self.ws.settings.open_terms.clone() {
            let c2 = ctx.clone();
            let cmd = crate::terminal::restore_cmd(saved.cmd.as_deref());
            // On the account it was opened on; one that can't be used leaves a plain shell.
            let ai = cmd.as_deref().and_then(super::ai_ui::ai_of_command);
            let agent = Agent::ALL.into_iter().find(|a| Some(a.ai()) == ai);
            let account = match agent {
                Some(a) if !saved.account.is_empty() => {
                    crate::accounts::added(a, &saved.account).map(Some)
                }
                _ => Ok(None),
            };
            let told = match cmd {
                Some(c) if self.chats().reopened_by(&c) => {
                    Some(crate::sync::handover::in_terminal_again(&c))
                }
                c => c,
            };
            let (run, envs, session) = account
                .and_then(|a| {
                    let github = self.github_vars(told.as_deref(), &saved.cwd)?;
                    let mut on = on_account(told, a.as_ref())?;
                    on.2.vars.extend(github);
                    Ok(on)
                })
                .unwrap_or_default();
            let repaint = move || c2.request_repaint();
            if let Ok(mut t) = Term::spawn_env(
                &saved.title,
                &saved.cwd,
                run.as_deref(),
                &envs,
                &session,
                repaint,
            ) {
                // Remember what it was first started with, not the resume command.
                t.cmd = saved.cmd.clone();
                t.account = saved.account.clone();
                self.terms.push(t);
            }
        }
    }

    /// Keep the list of open terminals in the settings, so they come back next time.
    pub(super) fn remember_terminals(&mut self) {
        let now: Vec<crate::model::SavedTerm> = self
            .terms
            .iter()
            .map(|t| crate::model::SavedTerm {
                title: t.title.clone(),
                cwd: t.cwd.clone(),
                cmd: t.cmd.clone(),
                account: t.account.clone(),
            })
            .collect();
        if now != self.ws.settings.open_terms {
            self.ws.settings.open_terms = now;
        }
    }

    /// The dock (bottom panel), when a terminal is open.
    pub(super) fn terminal_dock(&mut self, ui: &mut egui::Ui, page_fill: Color32) {
        if self.terms.is_empty() || !self.term_open {
            return;
        }
        let dark = ui.visuals().dark_mode;
        let t = tone(dark);
        let bg = if dark {
            Color32::from_rgb(24, 24, 24)
        } else {
            Color32::from_rgb(252, 252, 251)
        };
        let frame = egui::Frame::new()
            .fill(bg)
            .stroke(egui::Stroke::new(1.0, t.border));
        self.dock_h = dock_panel(ui, frame, |ui| {
            // Tabs.
            let mut close = None;
            egui::Frame::new()
                .fill(page_fill)
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (i, term) in self.terms.iter().enumerate() {
                            let sel = i == self.term_active;
                            let label = if term.exited() {
                                crate::trf!("{} (terminé)", "{} (ended)", term.title)
                            } else {
                                term.title.clone()
                            };
                            let r = ui.add(
                                egui::Button::new(RichText::new(label).size(12.5))
                                    .selected(sel)
                                    .frame(sel),
                            );
                            if r.clicked() {
                                self.term_active = i;
                                self.term_focus = true;
                            }
                            r.on_hover_text(&term.cwd);
                            if super::icons::delete_cross(
                                ui,
                                18.0,
                                t.tertiary,
                                t.text,
                                t.selected,
                                crate::tr!("Fermer ce terminal", "Close this terminal"),
                            )
                            .clicked()
                            {
                                close = Some(i);
                            }
                            ui.add_space(6.0);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(crate::tr!("▾ Réduire", "▾ Collapse"))
                                            .size(12.0),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                self.term_open = false;
                            }
                            let has_sel = self
                                .terms
                                .get(self.term_active)
                                .is_some_and(|t| t.selected_text().is_some());
                            let label = if has_sel {
                                crate::tr!("Copier la sélection", "Copy the selection")
                            } else {
                                crate::tr!("Copier l'écran", "Copy the screen")
                            };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(label).size(12.0)).frame(false),
                                )
                                .on_hover_text(crate::tr!(
                                    "Ou sélectionnez à la souris puis Cmd+C",
                                    "Or select with the mouse then Cmd+C"
                                ))
                                .clicked()
                                && let Some(term) = self.terms.get(self.term_active)
                            {
                                ui.ctx()
                                    .copy_text(term.selected_text().unwrap_or_else(|| term.text()));
                                self.ack(if has_sel {
                                    crate::tr!("Sélection copiée.", "Selection copied.")
                                } else {
                                    crate::tr!(
                                        "Contenu du terminal copié.",
                                        "Terminal content copied."
                                    )
                                });
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+ Shell").size(12.0))
                                        .frame(false),
                                )
                                .on_hover_text(crate::tr!("Nouveau terminal", "New terminal"))
                                .clicked()
                            {
                                let cwd = self
                                    .terms
                                    .get(self.term_active)
                                    .map(|t| t.cwd.clone())
                                    .unwrap_or_default();
                                request(ui.ctx(), "Shell", &cwd, None);
                            }
                        });
                    });
                });
            if let Some(i) = close {
                self.terms.remove(i);
                if self.term_active >= self.terms.len() {
                    self.term_active = self.terms.len().saturating_sub(1);
                }
                return;
            }
            let focus = std::mem::take(&mut self.term_focus);
            if let Some(term) = self.terms.get_mut(self.term_active) {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| terminal_view(ui, term, bg, dark, focus));
            }
        });
    }
}

/// The dock's panel, resizable with the mouse; gives its height. It opens at 420 points, or a
/// little over half the room in a small window, so the page stays in sight.
fn dock_panel(ui: &mut egui::Ui, frame: egui::Frame, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let height = (ui.available_height() * 0.55).min(420.0);
    egui::Panel::bottom("terminal-dock")
        .resizable(true)
        .default_size(height)
        .size_range(140.0..=900.0)
        .frame(frame)
        .show(ui, |ui| {
            // egui remembers the height of what is drawn: without this, the frame that closes
            // a tab (no terminal drawn) would bring the dock back to its smallest height.
            ui.set_min_height(ui.available_height());
            add(ui);
        })
        .response
        .rect
        .height()
}

/// What the « Terminal » button of the AI bubble does on a code project's page.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum TermClick {
    /// The project's terminal is on screen: collapse the dock.
    Hide,
    /// It is open out of sight (its place among the terminals): show it.
    Show(usize),
    /// None yet: open this AI in the project's folder.
    Open(Agent, String),
}

impl TermClick {
    pub(super) fn tip(&self) -> String {
        match self {
            TermClick::Hide => {
                crate::tr!("Réduire le terminal du projet", "Collapse the project's terminal").into()
            }
            TermClick::Show(_) => {
                crate::tr!("Afficher le terminal du projet", "Show the project's terminal").into()
            }
            TermClick::Open(ai, _) => crate::trf!(
                "Ouvrir {} sur ce projet, dans le terminal",
                "Open {} on this project, in the terminal",
                ai.label()
            ),
        }
    }
}

/// The folder where the floating button opens a terminal: a code project's, with the Terminal
/// module, when it is on this computer.
fn terminal_folder(pr: &crate::project::Project) -> Option<std::path::PathBuf> {
    if pr.folder.trim().is_empty()
        || !pr.is_code()
        || !pr.has_module(crate::project::Module::Terminal)
    {
        return None;
    }
    Some(crate::project::normalize_folder(&pr.folder)).filter(|d| d.is_dir())
}

/// The terminal where the project's AI runs, among those open (`terms`: the command of each one
/// of the project, None for the others): the one shown first, else the last opened.
fn ai_terminal(terms: &[Option<&str>], active: usize) -> Option<usize> {
    let ai = |i: &usize| {
        let cmd = terms.get(*i).copied().flatten();
        cmd.and_then(super::ai_ui::ai_of_command).is_some()
    };
    Some(active)
        .filter(ai)
        .or_else(|| (0..terms.len()).rev().find(ai))
}

/// The AI the floating button opens, among `ais`, those that can open here: the one set for
/// the project's sessions, else that of its last session (`last`: its key), else the first.
fn project_ai(
    ais: &[Agent],
    launch: Option<&crate::project::LaunchPrefs>,
    last: Option<&str>,
) -> Option<Agent> {
    // Claude Code, the default, isn't written in the project.
    let set = launch
        .filter(|l| !l.auto_agent)
        .map(|l| l.agent.unwrap_or(Agent::ClaudeCode));
    let find = |wanted: &dyn Fn(Agent) -> bool| ais.iter().copied().find(|a| wanted(*a));
    find(&|a| Some(a) == set)
        .or_else(|| find(&|a| Some(a.ai().key()) == last))
        .or_else(|| ais.first().copied())
}

/// Draw one terminal and feed it the keyboard while it has focus.
pub(super) fn terminal_view(
    ui: &mut egui::Ui,
    term: &mut Term,
    bg: Color32,
    dark: bool,
    focus: bool,
) {
    let font = FontId::monospace(FONT);
    let cw = ui.fonts_mut(|f| f.glyph_width(&font, 'M')).max(1.0);
    let rh = (FONT * 1.32).ceil();
    let avail = ui.available_size();
    let cols = (avail.x / cw).floor().max(10.0) as u16;
    let rows = (avail.y / rh).floor().max(2.0) as u16;
    term.resize(rows, cols);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(cols as f32 * cw, rows as f32 * rh),
        egui::Sense::click_and_drag(),
    );
    // Mouse selection: drag over the cells, Cmd+C (or "Copier") copies it.
    let cell_at = |p: egui::Pos2| -> (u16, u16) {
        let c = ((p.x - rect.left()) / cw)
            .floor()
            .clamp(0.0, cols as f32 - 1.0) as u16;
        let r = ((p.y - rect.top()) / rh)
            .floor()
            .clamp(0.0, rows as f32 - 1.0) as u16;
        (r, c)
    };
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            let c = cell_at(p);
            term.selection = Some((c, c));
        }
    } else if resp.dragged() {
        if let (Some(p), Some((start, _))) = (resp.interact_pointer_pos(), term.selection) {
            term.selection = Some((start, cell_at(p)));
        }
    } else if resp.clicked() {
        term.selection = None;
    }
    if resp.double_clicked() {
        // Double click: the word under the pointer.
        if let Some(p) = resp.interact_pointer_pos() {
            let (r, c) = cell_at(p);
            let word = |col: u16| {
                term.with_screen(|s| {
                    s.cell(r, col)
                        .map(|x| x.contents().chars().any(|ch| !ch.is_whitespace()))
                        .unwrap_or(false)
                })
            };
            if word(c) {
                let (mut a, mut b) = (c, c);
                while a > 0 && word(a - 1) {
                    a -= 1;
                }
                while b + 1 < cols && word(b + 1) {
                    b += 1;
                }
                term.selection = Some(((r, a), (r, b)));
            }
        }
    }
    let id = resp.id;
    if resp.clicked() || focus {
        resp.request_focus();
    }
    let has_focus = resp.has_focus();
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        )
    });

    // Keyboard.
    if has_focus {
        let app_cursor = term.with_screen(|s| s.application_cursor());
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Copy => {
                    if let Some(txt) = term.selected_text() {
                        ui.ctx().copy_text(txt);
                    }
                }
                egui::Event::Text(s) => term.write(s.as_bytes()),
                egui::Event::Paste(s) => term.paste(&s),
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if modifiers.mac_cmd || modifiers.command && !modifiers.ctrl {
                        continue; // Cmd+… stays the app's (copy, paste, tabs…).
                    }
                    if let Some(b) = key_bytes(
                        key,
                        modifiers.ctrl,
                        modifiers.alt,
                        modifiers.shift,
                        app_cursor,
                    ) {
                        term.write(&b);
                    }
                }
                _ => {}
            }
        }
    }
    // Wheel: to the program when it handles the mouse (Claude Code), else our history.
    // Taken from the input so that a page around doesn't scroll as well.
    if ui.rect_contains_pointer(rect) {
        let dy = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
        if dy.abs() > 0.5 {
            let acc = ui.ctx().data(|d| d.get_temp::<f32>(id).unwrap_or(0.0)) + dy;
            let lines = (acc / rh).trunc();
            ui.ctx().data_mut(|d| d.insert_temp(id, acc - lines * rh));
            if lines != 0.0 {
                let (r, c) = ui
                    .input(|i| i.pointer.hover_pos())
                    .map(cell_at)
                    .unwrap_or((0, 0));
                term.wheel(lines as i32, r, c);
            }
        }
    }

    // Grid.
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, bg);
    let fg_default = if dark {
        Color32::from_rgb(222, 222, 220)
    } else {
        Color32::from_rgb(40, 40, 38)
    };
    let sel = term
        .selection
        .map(crate::terminal::ordered)
        .filter(|(a, b)| a != b);
    let in_sel = |r: u16, c: u16| sel.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b);
    let sel_color = Color32::from_rgba_unmultiplied(35, 131, 226, 90);
    term.with_screen(|s| {
        let (srows, scols) = s.size();
        let (srows, scols) = (srows.get(), scols.get());
        // Cells are grouped into runs of plain ASCII text with the same style: one text
        // shape per run instead of one per cell keeps the dock cheap to draw.
        let mut run = String::new();
        let mut run_start = 0u16;
        let mut run_style: Option<(Color32, bool, bool, bool)> = None;
        let flush =
            |run: &mut String, start: u16, style: Option<(Color32, bool, bool, bool)>, y: f32| {
                if run.trim().is_empty() {
                    run.clear();
                    return;
                }
                let Some((fg, bold, italic, underline)) = style else {
                    return;
                };
                let mut fmt = egui::TextFormat::simple(font.clone(), fg);
                fmt.italics = italic;
                if underline {
                    fmt.underline = egui::Stroke::new(1.0, fg);
                }
                let mut job = egui::text::LayoutJob::single_section(std::mem::take(run), fmt);
                job.wrap.max_width = f32::INFINITY;
                let g = ui.fonts_mut(|f| f.layout_job(job));
                let pos = egui::pos2(rect.left() + start as f32 * cw, y + (rh - g.size().y) / 2.0);
                painter.galley(pos, g.clone(), fg);
                if bold {
                    painter.galley(pos + egui::vec2(0.6, 0.0), g, fg);
                }
            };
        for r in 0..srows.min(rows) {
            let y = rect.top() + r as f32 * rh;
            let mut c = 0u16;
            while c < scols.min(cols) {
                let Some(cell) = s.cell(r, c) else { break };
                let mut fg = color(cell.fgcolor(), fg_default, dark);
                let mut bgc = color(cell.bgcolor(), Color32::TRANSPARENT, dark);
                if cell.inverse() {
                    let f = fg;
                    fg = if bgc == Color32::TRANSPARENT { bg } else { bgc };
                    bgc = f;
                }
                if cell.dim() {
                    fg = fg.gamma_multiply(0.6);
                }
                let w = if cell.is_wide() { 2.0 } else { 1.0 };
                let x = rect.left() + c as f32 * cw;
                let cell_rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(cw * w, rh));
                if bgc != Color32::TRANSPARENT {
                    painter.rect_filled(cell_rect, 0.0, bgc);
                }
                if in_sel(r, c) {
                    painter.rect_filled(cell_rect, 0.0, sel_color);
                }
                let txt = cell.contents();
                let style = (fg, cell.bold(), cell.italic(), cell.underline());
                let ascii = !cell.is_wide()
                    && (txt.is_empty()
                        || (txt.len() == 1 && txt.as_bytes()[0].is_ascii_graphic())
                        || txt == " ");
                if ascii {
                    if run_style != Some(style) {
                        flush(&mut run, run_start, run_style, y);
                        run_start = c;
                        run_style = Some(style);
                    }
                    run.push_str(if txt.is_empty() { " " } else { txt });
                } else {
                    flush(&mut run, run_start, run_style, y);
                    run_style = None;
                    run_start = c + 1;
                    let one = txt.chars().count() == 1;
                    if one && draw_block_char(&painter, cell_rect, txt.chars().next().unwrap(), fg)
                    {
                        // Box-drawing and block characters are drawn as shapes: the font may
                        // lack them, and drawn they join up exactly from one cell to the next.
                    } else if !txt.is_empty() && !cell.is_wide_continuation() {
                        let mut tmp = txt.to_string();
                        flush(&mut tmp, c, Some(style), y);
                    }
                }
                c += if cell.is_wide() { 2 } else { 1 };
            }
            flush(&mut run, run_start, run_style, y);
            run_style = None;
        }
        // Cursor (only on the live screen).
        if s.scrollback() == 0 && !s.hide_cursor() {
            let (cr, cc) = s.cursor_position();
            if cr < rows && cc < cols {
                let r = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + cc as f32 * cw, rect.top() + cr as f32 * rh),
                    egui::vec2(cw, rh),
                );
                if has_focus {
                    painter.rect_filled(r, 1.0, fg_default.gamma_multiply(0.75));
                } else {
                    painter.rect_stroke(
                        r,
                        1.0,
                        egui::Stroke::new(1.0, fg_default.gamma_multiply(0.6)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        if s.scrollback() > 0 {
            let label = crate::trf!(
                "historique : {} ligne{p} plus haut",
                "history: {} line{p} up",
                s.scrollback(),
                p = crate::i18n::plural(s.scrollback())
            );
            painter.text(
                rect.right_top() + egui::vec2(-8.0, 4.0),
                egui::Align2::RIGHT_TOP,
                label,
                FontId::proportional(11.5),
                super::style::BLUE,
            );
        }
    });
    if !has_focus {
        resp.on_hover_text(crate::tr!(
            "Cliquer pour écrire dans le terminal",
            "Click to type in the terminal"
        ));
    }
}

/// Draw box-drawing (─ │ ╭ ┼ …) and block (█ ▀ ▄ ░ …) characters as shapes.
/// Returns false for any other character.
fn draw_block_char(p: &egui::Painter, r: egui::Rect, ch: char, color: Color32) -> bool {
    // (left, right, up, down): which arms of the cell are drawn; 2 = heavy / double.
    let arms: Option<(u8, u8, u8, u8)> = match ch {
        '─' | '╌' | '┄' | '┈' | '╴' | '╶' => Some((1, 1, 0, 0)),
        '━' | '╍' | '┅' | '┉' => Some((2, 2, 0, 0)),
        '═' => Some((2, 2, 0, 0)),
        '│' | '╎' | '┆' | '┊' => Some((0, 0, 1, 1)),
        '┃' | '║' | '╏' | '┇' | '┋' => Some((0, 0, 2, 2)),
        '┌' | '╭' => Some((0, 1, 0, 1)),
        '┐' | '╮' => Some((1, 0, 0, 1)),
        '└' | '╰' => Some((0, 1, 1, 0)),
        '┘' | '╯' => Some((1, 0, 1, 0)),
        '┏' | '╔' => Some((0, 2, 0, 2)),
        '┓' | '╗' => Some((2, 0, 0, 2)),
        '┗' | '╚' => Some((0, 2, 2, 0)),
        '┛' | '╝' => Some((2, 0, 2, 0)),
        '├' => Some((0, 1, 1, 1)),
        '┤' => Some((1, 0, 1, 1)),
        '┬' => Some((1, 1, 0, 1)),
        '┴' => Some((1, 1, 1, 0)),
        '┼' => Some((1, 1, 1, 1)),
        '╠' | '┣' => Some((0, 2, 2, 2)),
        '╣' | '┫' => Some((2, 0, 2, 2)),
        '╦' | '┳' => Some((2, 2, 0, 2)),
        '╩' | '┻' => Some((2, 2, 2, 0)),
        '╬' | '╋' => Some((2, 2, 2, 2)),
        _ => None,
    };
    if let Some((l, rr, u, d)) = arms {
        let c = egui::pos2(r.center().x.round() + 0.5, r.center().y.round() + 0.5);
        let w = |k: u8| if k == 2 { 2.0 } else { 1.0 };
        if l > 0 {
            p.line_segment(
                [egui::pos2(r.left(), c.y), c],
                egui::Stroke::new(w(l), color),
            );
        }
        if rr > 0 {
            p.line_segment(
                [c, egui::pos2(r.right(), c.y)],
                egui::Stroke::new(w(rr), color),
            );
        }
        if u > 0 {
            p.line_segment(
                [egui::pos2(c.x, r.top()), c],
                egui::Stroke::new(w(u), color),
            );
        }
        if d > 0 {
            p.line_segment(
                [c, egui::pos2(c.x, r.bottom())],
                egui::Stroke::new(w(d), color),
            );
        }
        return true;
    }
    let (x0, x1, y0, y1) = (r.left(), r.right(), r.top(), r.bottom());
    let (xm, ym) = (r.center().x, r.center().y);
    let rect = |a: f32, b: f32, c2: f32, d2: f32, col: Color32| {
        p.rect_filled(
            egui::Rect::from_min_max(egui::pos2(a, c2), egui::pos2(b, d2)),
            0.0,
            col,
        );
    };
    match ch {
        '█' => rect(x0, x1, y0, y1, color),
        '▀' => rect(x0, x1, y0, ym, color),
        '▄' => rect(x0, x1, ym, y1, color),
        '▌' => rect(x0, xm, y0, y1, color),
        '▐' => rect(xm, x1, y0, y1, color),
        '░' => rect(x0, x1, y0, y1, color.gamma_multiply(0.25)),
        '▒' => rect(x0, x1, y0, y1, color.gamma_multiply(0.5)),
        '▓' => rect(x0, x1, y0, y1, color.gamma_multiply(0.75)),
        '▘' => rect(x0, xm, y0, ym, color),
        '▝' => rect(xm, x1, y0, ym, color),
        '▖' => rect(x0, xm, ym, y1, color),
        '▗' => rect(xm, x1, ym, y1, color),
        _ => return false,
    };
    true
}

#[cfg(test)]
mod dock_tests {
    use super::{dock_panel, egui};
    use egui_kittest::Harness;

    /// What the dock shows: nothing (closed), only its tabs (the frame that closes one), or a
    /// terminal, which fills it with whole lines.
    #[derive(Clone, Copy, PartialEq)]
    enum Shown {
        Closed,
        Tabs,
        Terminal,
    }

    struct State {
        shown: Shown,
        height: f32,
    }

    fn harness(window: f32) -> Harness<'static, State> {
        Harness::builder()
            .with_size([900.0, window])
            .build_ui_state(
                |ui, s: &mut State| {
                    if s.shown == Shown::Closed {
                        return;
                    }
                    let terminal = s.shown == Shown::Terminal;
                    s.height = dock_panel(ui, egui::Frame::new(), |ui| {
                        ui.allocate_space(egui::vec2(100.0, 28.0));
                        if terminal {
                            let lines = (ui.available_height() / 17.0).floor();
                            ui.allocate_space(egui::vec2(100.0, lines * 17.0));
                        }
                    });
                },
                State {
                    shown: Shown::Terminal,
                    height: 0.0,
                },
            )
    }

    fn show(h: &mut Harness<'static, State>, shown: Shown) -> f32 {
        h.state_mut().shown = shown;
        h.run_steps(3);
        h.state().height
    }

    #[test]
    fn the_dock_opens_taller_but_leaves_the_page_in_sight() {
        assert_eq!(show(&mut harness(860.0), Shown::Terminal), 420.0);
        let small = show(&mut harness(400.0), Shown::Terminal);
        assert!((200.0..=240.0).contains(&small), "{small}");
    }

    /// A height chosen with the mouse outlives closing a tab, then the dock.
    #[test]
    fn the_dock_keeps_the_height_chosen() {
        let mut h = harness(860.0);
        let before = show(&mut h, Shown::Terminal);
        let edge = h.ctx.content_rect().bottom() - before;
        h.drag_at(egui::pos2(450.0, edge));
        h.run_steps(2);
        h.hover_at(egui::pos2(450.0, edge - 150.0));
        h.run_steps(2);
        h.drop_at(egui::pos2(450.0, edge - 150.0));
        let chosen = show(&mut h, Shown::Terminal);
        assert!(chosen > before + 100.0, "{before} -> {chosen}");
        assert_eq!(show(&mut h, Shown::Tabs), chosen);
        show(&mut h, Shown::Closed);
        assert_eq!(show(&mut h, Shown::Terminal), chosen);
    }
}

#[cfg(test)]
mod button_tests {
    use super::*;
    use crate::project::{LaunchPrefs, Module, Project};

    #[test]
    fn the_button_leads_to_the_terminal_of_code_projects_only() {
        let dir = std::env::temp_dir();
        let mut pr = Project::new(&dir.display().to_string());
        pr.code = Some(true);
        assert!(terminal_folder(&pr).is_some());
        pr.set_module(Module::Terminal, Some(false));
        assert_eq!(terminal_folder(&pr), None);
        // The module alone doesn't make it code.
        pr.set_module(Module::Terminal, Some(true));
        pr.code = Some(false);
        assert_eq!(terminal_folder(&pr), None);
        pr.code = Some(true);
        pr.folder = dir.join("orchestra-no-such-folder").display().to_string();
        assert_eq!(terminal_folder(&pr), None);
        pr.folder.clear();
        assert_eq!(terminal_folder(&pr), None);
    }

    /// Never a plain shell nor a server: the button opens the AI beside them.
    #[test]
    fn the_button_shows_the_ai_already_open() {
        let claude = Some("claude --resume abc");
        let (server, other) = (Some("npm run dev"), None);
        assert_eq!(ai_terminal(&[], 0), None);
        assert_eq!(ai_terminal(&[other, server], 1), None);
        assert_eq!(ai_terminal(&[claude, server, other], 1), Some(0));
        // Two of them: the one on screen, else the last opened.
        assert_eq!(ai_terminal(&[claude, claude, other], 0), Some(0));
        assert_eq!(ai_terminal(&[claude, claude, other], 2), Some(1));
    }

    #[test]
    fn the_button_opens_the_ai_set_for_the_project() {
        let all = [Agent::ClaudeCode, Agent::Codex, Agent::Antigravity];
        let set = |v: serde_json::Value| serde_json::from_value::<LaunchPrefs>(v).unwrap();
        let codex = set(serde_json::json!({ "agent": Agent::Codex }));
        let usual = set(serde_json::json!({}));
        let auto = set(serde_json::json!({ "auto_agent": true }));
        let antigravity = Some(Agent::Antigravity.ai().key());
        assert_eq!(project_ai(&all, Some(&codex), antigravity), Some(Agent::Codex));
        assert_eq!(project_ai(&all, Some(&usual), antigravity), Some(Agent::ClaudeCode));
        // Nothing set, or left to Orchestra: the last session's.
        assert_eq!(project_ai(&all, None, antigravity), Some(Agent::Antigravity));
        assert_eq!(project_ai(&all, Some(&auto), antigravity), Some(Agent::Antigravity));
        assert_eq!(project_ai(&all, None, None), Some(Agent::ClaudeCode));
        // The one set isn't here (or not allowed): another that is.
        assert_eq!(project_ai(&[Agent::Antigravity], Some(&codex), None), Some(Agent::Antigravity));
        assert_eq!(project_ai(&[], Some(&codex), None), None);
    }
}
