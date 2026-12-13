//! The AIs on this machine as the window sees them: which are installed and plugged into the
//! dashboard (checked in the background), the buttons that plug or unplug them, and the use
//! of the Claude subscription.

use super::*;
use crate::claude_account::Account;
use crate::setup::{Ai, AiState};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Ais {
    /// None while the first check runs.
    pub states: Arc<Mutex<Option<Vec<AiState>>>>,
    /// An AI being plugged or unplugged (key), and the message to show when it's done.
    pub busy: Arc<Mutex<Option<String>>>,
    pub done_msg: Arc<Mutex<Option<Result<String, String>>>>,
    pub usage: Option<crate::usage::Usage>,
    pub usage_read: Option<Instant>,
    /// The other plugged AIs (not Claude Code) and their figures when Orchestra can read
    /// them (Codex, Vibe's monthly budget); None for those that tell none (Gemini) or before
    /// a first reading. Read with `usage`.
    pub others: Vec<(crate::auto::Agent, Option<crate::usage::Usage>)>,
    /// The accounts added to the plugged AIs, each with its own figures, read with `usage`:
    /// the figures above are the usual accounts'.
    pub on_accounts: Vec<(crate::accounts::Account, Option<crate::usage::Usage>)>,
    /// Mistral Vibe's plan and tokens, when it is among `others`.
    pub vibe: Option<crate::usage::VibeUse>,
    pub tracking: bool,
    /// What RTK saved over 7 days for each AI, computed in the background (see `rtk_tick`).
    pub rtk_week: Arc<Mutex<Vec<(crate::auto::Agent, crate::rtk_stats::WeekSaving)>>>,
    pub rtk_read: Option<Instant>,
    /// An install started from the settings (built-in terminal): the AI, when it started,
    /// and the last check of whether it is there yet. Plugged in as soon as it is.
    pub installing: Option<(Ai, Instant, Instant)>,
    /// A sign-in to Claude Code under way (built-in terminal, then the browser).
    pub signing_in: Option<SignIn>,
    /// The accounts added to the AIs.
    pub added: super::accounts_ui::Added,
}

/// A sign-in being waited for: the account before it, when it started, and the last check.
pub struct SignIn {
    before: Option<Account>,
    started: Instant,
    last: Instant,
}

/// The account a sign-in just brought: one signed in that wasn't there before it.
fn newly_signed_in<'a>(before: Option<&Account>, now: Option<&'a Account>) -> Option<&'a Account> {
    now.filter(|a| a.signed_in() && Some(*a) != before)
}

#[cfg(test)]
mod sign_in_tests {
    use super::{Account, newly_signed_in};

    #[test]
    fn a_sign_in_ends_when_a_new_account_shows() {
        let who = |email: &str| Account::SignedIn {
            method: None,
            email: Some(email.into()),
            plan: None,
        };
        let (ada, bob, out) = (who("ada"), who("bob"), Account::SignedOut);
        assert_eq!(newly_signed_in(Some(&out), Some(&ada)), Some(&ada));
        assert_eq!(newly_signed_in(Some(&ada), Some(&bob)), Some(&bob));
        // Still waiting: nobody yet, the same account as before, or no answer.
        assert_eq!(newly_signed_in(Some(&out), Some(&out)), None);
        assert_eq!(newly_signed_in(Some(&ada), Some(&ada)), None);
        assert_eq!(newly_signed_in(Some(&ada), Some(&out)), None);
        assert_eq!(newly_signed_in(Some(&out), None), None);
    }
}

impl Ais {
    /// True once the check is done and no AI is plugged in: the floating ball (`ai_button`)
    /// is then on every screen and leads to plugging one in.
    pub fn none_plugged(&self) -> bool {
        self.states
            .lock_or_recover()
            .as_ref()
            .is_some_and(|s| !s.iter().any(|x| x.plugged))
    }

    /// Claude Code's account at the last check, when it told it.
    fn claude_account(&self) -> Option<Account> {
        self.states
            .lock_or_recover()
            .as_ref()
            .and_then(|s| s.iter().find(|x| x.ai == Ai::ClaudeCode)?.account.clone())
    }

    pub fn plugged(&self) -> Vec<Ai> {
        self.states
            .lock_or_recover()
            .as_ref()
            .map(|s| s.iter().filter(|x| x.plugged).map(|x| x.ai).collect())
            .unwrap_or_default()
    }

    /// The AIs of « Nouvelle session » (« Sessions IA » card): see `launchers_from`.
    /// Only the AIs the space shown allows (the shell stays).
    pub fn launchers(&self) -> Vec<(&'static str, Option<&'static str>, Color32)> {
        let space = crate::space::current();
        launchers_from(self.states.lock_or_recover().as_deref().unwrap_or(&[]))
            .into_iter()
            .filter(|(_, cmd, _)| {
                cmd.and_then(ai_of_command)
                    .is_none_or(|a| space.may_run(a.key()))
            })
            .collect()
    }
}

/// The AI a terminal command starts (`Ai::launch`), if it starts one.
pub fn ai_of_command(cmd: &str) -> Option<Ai> {
    let first = cmd.split_whitespace().next()?;
    Ai::ALL
        .into_iter()
        .find(|a| a.launch().and_then(|l| l.split_whitespace().next()) == Some(first))
}

/// The plugged AIs whose quota is shown besides Claude's subscription: the agents other than
/// Claude Code, in the setup list's order (never an app such as Cursor or Claude Desktop).
pub fn other_quota_agents(plugged: &[Ai]) -> Vec<crate::auto::Agent> {
    use crate::auto::Agent;
    Agent::ALL
        .into_iter()
        .filter(|a| *a != Agent::ClaudeCode && plugged.contains(&a.ai()))
        .collect()
}

#[cfg(test)]
mod other_quota_tests {
    use super::{Ai, other_quota_agents};
    use crate::auto::Agent;

    #[test]
    fn only_the_other_plugged_agents_get_a_quota_tile() {
        let plugged = [Ai::Vibe, Ai::ClaudeCode, Ai::Cursor, Ai::Codex];
        assert_eq!(other_quota_agents(&plugged), [Agent::Codex, Agent::Vibe]);
        assert!(other_quota_agents(&[Ai::ClaudeCode, Ai::ClaudeDesktop]).is_empty());
        assert!(other_quota_agents(&[]).is_empty());
    }
}

/// The AIs of the setup list installed on this machine that open in a terminal, in the order
/// of that list (plugged into the dashboard or not: one can work without Orchestra's MCP),
/// then the shell. While the first check runs (`states` empty), only the shell.
pub fn launchers_from(states: &[AiState]) -> Vec<(&'static str, Option<&'static str>, Color32)> {
    let mut out: Vec<(&'static str, Option<&'static str>, Color32)> = Ai::ALL
        .into_iter()
        .filter(|a| states.iter().any(|s| s.ai == *a && s.installed))
        .filter_map(|a| {
            let (r, g, b) = a.accent();
            a.launch()
                .map(|c| (a.label(), Some(c), Color32::from_rgb(r, g, b)))
        })
        .collect();
    // « Terminal »: a word anyone knows, where « Shell » is a developer's.
    out.push(("Terminal", None, Color32::GRAY));
    out
}

#[cfg(test)]
mod launcher_tests {
    use super::{Ai, AiState, launchers_from};

    #[test]
    fn only_the_installed_ais_that_open_in_a_terminal_are_offered() {
        let st = |ai, installed, plugged| AiState { ai, installed, plugged, elsewhere: None, install: None, account: None };
        let states = [
            st(Ai::Vibe, true, false),
            st(Ai::Antigravity, false, false),
            st(Ai::ClaudeCode, true, true),
            st(Ai::Cursor, true, true),
            st(Ai::Codex, true, false),
        ];
        let labels: Vec<&str> = launchers_from(&states).iter().map(|l| l.0).collect();
        // The setup list's order; installed even if not plugged; never an app (Cursor) nor
        // an AI that isn't there (Antigravity); the shell last.
        assert_eq!(labels, ["Claude Code", "Codex", "Mistral Vibe", "Terminal"]);
        let l = launchers_from(&states);
        assert_eq!(l[0].1, Some("claude"));
        assert_eq!(l.last().unwrap().1, None);
        // Before the first check: the shell only.
        assert_eq!(launchers_from(&[]).len(), 1);
    }
}

impl NotesApp {
    /// Check every AI again, in the background (and plug them first when `plug`).
    pub(super) fn refresh_ais(&mut self, ctx: &egui::Context, plug: bool) {
        let states = self.ais.states.clone();
        let report = self.mcp_report.clone();
        let off = self.ws.settings.ai_off.clone();
        let craft_on = self.ws.settings.craft_on.clone();
        self.ais.added.refresh(ctx);
        let ctx = ctx.clone();
        self.mcp_report_shown = !plug;
        if plug {
            *report.lock_or_recover() = None;
        }
        std::thread::spawn(move || {
            if plug {
                let exe = std::env::current_exe().unwrap_or_default();
                let r = crate::setup::plug_all(&exe, &off, &craft_on);
                *report.lock_or_recover() = Some(r);
            }
            *states.lock_or_recover() = Some(crate::setup::states());
            ctx.request_repaint();
        });
    }

    /// Start installing `ai` (its command runs in the built-in terminal): from now on the
    /// AIs are checked again every few seconds, and `ai` is plugged in once it is there.
    pub(super) fn watch_install(&mut self, ai: Ai) {
        let now = Instant::now();
        self.ais.installing = Some((ai, now, now));
    }

    /// While an install runs: check every few seconds whether the AI is there; plug it in
    /// as soon as it is. Gives up after a while (install cancelled or failed).
    pub(super) fn install_tick(&mut self, ctx: &egui::Context) {
        use std::time::Duration;
        const EVERY: Duration = Duration::from_secs(5);
        const GIVE_UP: Duration = Duration::from_secs(20 * 60);
        let Some((ai, started, last)) = self.ais.installing else {
            return;
        };
        let there = self
            .ais
            .states
            .lock_or_recover()
            .as_ref()
            .and_then(|s| s.iter().find(|x| x.ai == ai).map(|x| x.installed));
        if there == Some(true) {
            self.ais.installing = None;
            self.set_ai(ctx, ai, true);
            self.info(crate::trf!(
                "{} est installée et branchée à Orchestra.",
                "{} is installed and plugged into Orchestra.",
                ai.label()
            ));
            // A new Claude Code has no account yet: sign in right away.
            if ai == Ai::ClaudeCode && self.ais.claude_account() == Some(Account::SignedOut) {
                super::term_ui::request_usual(
                    ctx,
                    crate::tr!("Connexion · Claude Code", "Sign in · Claude Code"),
                    crate::claude_account::LOGIN_COMMAND.into(),
                    None,
                );
                self.watch_sign_in();
                self.info(crate::tr!(
                    "Claude Code est installée. Connectez maintenant votre compte dans la page ouverte par votre navigateur.",
                    "Claude Code is installed. Now sign in to your account on the page your browser opens."
                ));
                ctx.request_repaint();
            }
            return;
        }
        if started.elapsed() > GIVE_UP {
            self.ais.installing = None;
            return;
        }
        // Once the first check is in (`there` known), one every few seconds.
        if last.elapsed() >= EVERY && there.is_some() {
            self.ais.installing = Some((ai, started, Instant::now()));
            self.refresh_ais(ctx, false);
        }
        ctx.request_repaint_after(EVERY);
    }

    /// A sign-in to Claude Code was started: from now on its account is read every few
    /// seconds, to say who is signed in as soon as it is done.
    pub(super) fn watch_sign_in(&mut self) {
        let now = Instant::now();
        self.ais.signing_in = Some(SignIn {
            before: self.ais.claude_account(),
            started: now,
            last: now,
        });
    }

    /// While a sign-in runs. Gives up after a while (browser closed, sign-in abandoned).
    pub(super) fn sign_in_tick(&mut self, ctx: &egui::Context) {
        use std::time::Duration;
        const EVERY: Duration = Duration::from_secs(5);
        const GIVE_UP: Duration = Duration::from_secs(10 * 60);
        let account = self.ais.claude_account();
        let Some(s) = &mut self.ais.signing_in else {
            return;
        };
        if let Some(a) = newly_signed_in(s.before.as_ref(), account.as_ref()) {
            let who = a.describe();
            self.ais.signing_in = None;
            self.info(crate::trf!("Claude Code est {who}.", "Claude Code is {who}."));
            return;
        }
        if s.started.elapsed() > GIVE_UP {
            self.ais.signing_in = None;
            return;
        }
        if s.last.elapsed() >= EVERY {
            s.last = Instant::now();
            let states = self.ais.states.clone();
            let ctx = ctx.clone();
            // Only the account: checking every AI again would start all their programs.
            std::thread::spawn(move || {
                let Some(account) = crate::setup::claude_account_now() else {
                    return;
                };
                if let Some(s) = states.lock_or_recover().as_mut()
                    && let Some(claude) = s.iter_mut().find(|x| x.ai == Ai::ClaudeCode)
                {
                    claude.account = Some(account);
                }
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Plug (or unplug) one AI, then check them all again.
    pub(super) fn set_ai(&mut self, ctx: &egui::Context, ai: Ai, on: bool) {
        if on {
            self.ws.settings.ai_off.retain(|k| k != ai.key());
        } else if !self.ws.settings.ai_off.iter().any(|k| k == ai.key()) {
            self.ws.settings.ai_off.push(ai.key().to_string());
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        let (states, busy, msg) = (
            self.ais.states.clone(),
            self.ais.busy.clone(),
            self.ais.done_msg.clone(),
        );
        *busy.lock_or_recover() = Some(ai.key().to_string());
        let craft_on = self.ws.settings.craft_on.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let text = if on {
                let exe = std::env::current_exe().unwrap_or_default();
                match crate::setup::plug(ai, &exe, &craft_on) {
                    crate::setup::Outcome::Failed(e) => Err(crate::trf!(
                        "{} : branchement impossible ({e}).",
                        "{}: couldn't plug it in ({e}).",
                        ai.label()
                    )),
                    _ if ai == Ai::ClaudeDesktop => Ok(crate::trf!(
                        "{} est branchée : redémarrez l'app Claude pour qu'elle le voie.",
                        "{} is plugged in: restart the Claude app so it sees it.",
                        ai.label()
                    )),
                    _ => Ok(crate::trf!(
                        "{} est branché au tableau de bord.",
                        "{} is plugged into the dashboard.",
                        ai.label()
                    )),
                }
            } else {
                match crate::setup::unplug(ai) {
                    Ok(()) => Ok(crate::trf!(
                        "{} est débranché.",
                        "{} is unplugged.",
                        ai.label()
                    )),
                    Err(e) => Err(crate::trf!(
                        "{} : impossible de débrancher ({e}).",
                        "{}: couldn't unplug it ({e}).",
                        ai.label()
                    )),
                }
            };
            *states.lock_or_recover() = Some(crate::setup::states());
            *busy.lock_or_recover() = None;
            *msg.lock_or_recover() = Some(text);
            ctx.request_repaint();
        });
    }

    /// Once per frame: messages of finished actions; usage read again every 20 s.
    pub(super) fn ais_tick(&mut self) {
        let done = self.ais.done_msg.lock_or_recover().take();
        if let Some(m) = done {
            self.notice(super::notices::Notice::from_result(m));
        }
        if self
            .ais
            .usage_read
            .is_none_or(|t| t.elapsed().as_secs() >= 20)
        {
            self.ais.usage_read = Some(Instant::now());
            self.ais.usage = crate::usage::read(None);
            let plugged = self.ais.plugged();
            self.ais.others = other_quota_agents(&plugged)
                .into_iter()
                .map(|a| (a, crate::usage::read_for(a, None)))
                .collect();
            self.ais.on_accounts = crate::accounts::list()
                .into_iter()
                .filter(|a| plugged.contains(&a.agent.ai()))
                .map(|a| {
                    let usage = crate::usage::read_for(a.agent, Some(&a));
                    (a, usage)
                })
                .collect();
            self.ais.vibe = self
                .ais
                .others
                .iter()
                .any(|(a, _)| *a == crate::auto::Agent::Vibe)
                .then(|| crate::usage::read_vibe(None))
                .flatten();
            self.ais.tracking = crate::usage::tracking_on(None);
            // Our status line left pointing to an Orchestra that is gone (moved, updated, or
            // built in a deleted copy) measures nothing, so the sessions would stop as
            // unmeasured; an account just added has none.
            if self.ais.tracking
                && let Err(e) =
                    crate::usage::keep_tracking(&std::env::current_exe().unwrap_or_default())
            {
                eprintln!("orchestra: status line not repaired: {e}");
            }
        }
    }

    pub(super) fn set_tracking(&mut self, on: bool) {
        let r = if on {
            crate::usage::start_tracking_all(&std::env::current_exe().unwrap_or_default())
        } else {
            crate::usage::stop_tracking_all()
        };
        let n = match r {
            Ok(()) if on => super::notices::Notice::Info(crate::tr!("Suivi activé : les chiffres arrivent dès que Claude Code répond (dans le terminal intégré ou ailleurs).", "Tracking on: the figures arrive as soon as Claude Code answers (in the built-in terminal or elsewhere).").into()),
            Ok(()) => super::notices::Notice::Info(crate::tr!("Suivi désactivé, votre ligne d'état d'origine est revenue.", "Tracking off, your original status line is back.").into()),
            Err(e) => super::notices::Notice::Error(crate::trf!("Impossible de changer la ligne d'état de Claude Code : {e}", "Couldn't change Claude Code's status line: {e}")),
        };
        self.notice(n);
        self.ais.usage_read = None;
    }
}

fn level_color(pct: f32) -> Color32 {
    if pct >= 90.0 {
        super::style::RED
    } else if pct >= 70.0 {
        super::style::ORANGE
    } else {
        super::style::GREEN
    }
}

const CLAUDE: Color32 = super::style::CORAL;

/// Height of one AI's line in the sidebar's usage block.
const USAGE_ROW: f32 = 26.0;

/// Width of an AI's usage details, the same for every AI.
const DETAIL_W: f32 = 260.0;

/// A window's name in the details: « Sur 5 heures », « Sur 7 jours », « Sur le mois »
/// (never « Session », a word Orchestra keeps for its AI sessions).
fn window_name(label: &str) -> String {
    if label.starts_with("Session") {
        crate::tr!("Sur 5 heures", "Over 5 hours").into()
    } else if label == crate::usage::MONTH {
        crate::tr!("Sur le mois", "Over the month").into()
    } else if let Some(rest) = label.strip_prefix("Semaine") {
        format!("{}{rest}", crate::tr!("Sur 7 jours", "Over 7 days"))
    } else {
        crate::usage::shown(label)
    }
}

/// The same window, short, in the sidebar line: « 5 h », « 7 j », « mois ».
fn window_short(label: &str) -> String {
    if label.starts_with("Session") {
        "5 h".into()
    } else if label == crate::usage::MONTH {
        crate::tr!("mois", "month").into()
    } else if label.starts_with("Semaine") {
        crate::tr!("7 j", "7 d").into()
    } else {
        crate::usage::shown(label)
    }
}

/// An account's figures in a few words: « 5 h 34 % · 7 j 12 % ».
pub(super) fn figures_text(u: &crate::usage::Usage) -> String {
    let windows = [u.measured(), u.week()];
    let shown: Vec<String> = windows
        .into_iter()
        .flatten()
        .map(|w| format!("{} {:.0} %", window_short(&w.label), w.pct))
        .collect();
    shown.join(" · ")
}

/// When a window starts again, in one line: « repart à zéro dans 1 h 57, à 22:34 » within a
/// day, else « repart à zéro le 22/12 à 13:39 ». None once that time has passed.
fn reset_text(resets_at: u64, now: u64) -> Option<String> {
    let left = crate::usage::until(resets_at, now)?;
    Some(if left < 86_400_000 {
        crate::trf!(
            "repart à zéro dans {}, {}",
            "resets in {}, {}",
            crate::usage::left_text(left),
            when(resets_at)
        )
    } else {
        crate::trf!("repart à zéro {}", "resets {}", when(resets_at))
    })
}

/// Where Orchestra's autonomous sessions stop on a window of `agent`: its 5-hour limit on the
/// window they are measured on, the week's reserve on the week. None for a window they don't
/// look at, a reserve of nothing, or an AI that can't work alone.
fn window_limit(
    agent: crate::auto::Agent,
    u: &crate::usage::Usage,
    win: &crate::usage::Window,
    orch: &crate::model::OrchSettings,
) -> Option<f32> {
    if !agent.ready() {
        return None;
    }
    if u.measured().is_some_and(|m| m.label == win.label) {
        Some(orch.five_limit(agent))
    } else if u.week().is_some_and(|w| w.label == win.label) {
        Some(orch.week_limit_of(agent)).filter(|l| *l < 100.0)
    } else {
        None
    }
}

/// What Orchestra's autonomous sessions do with `agent`'s figures, in one sentence, and
/// whether they are paused by them now: the same checks as before a session starts (5-hour
/// limit, then the week's reserve). None for an AI that can't work alone.
fn autonomy(
    agent: crate::auto::Agent,
    u: &crate::usage::Usage,
    orch: &crate::model::OrchSettings,
    now: u64,
) -> Option<(bool, String)> {
    if !agent.ready() {
        return None;
    }
    let five = orch.five_limit(agent);
    let measured = u.measured();
    if let Some(m) = measured
        && m.pct >= five
    {
        return Some((
            true,
            match m.resets_at.filter(|r| *r > now) {
                Some(r) => crate::trf!(
                    "Sessions autonomes en pause {} (limite de {five:.0} %)",
                    "Autonomous sessions paused {} ({five:.0} % limit)",
                    until_text(r)
                ),
                None => crate::trf!(
                    "Sessions autonomes en pause : limite de {five:.0} % atteinte",
                    "Autonomous sessions paused: {five:.0} % limit reached"
                ),
            },
        ));
    }
    let reserve = orch.reserve_of(agent);
    if let Some(w) = u.week()
        && crate::usage::near_reserve(w.pct, orch.week_limit_of(agent), 0.0)
    {
        return Some((
            true,
            match w.resets_at.filter(|r| *r > now) {
                Some(r) => crate::trf!(
                    "Sessions autonomes en pause {} (réserve de {reserve:.0} % des 7 jours)",
                    "Autonomous sessions paused {} ({reserve:.0} % reserve of the 7 days)",
                    until_text(r)
                ),
                None => crate::trf!(
                    "Sessions autonomes en pause : réserve de {reserve:.0} % des 7 jours atteinte",
                    "Autonomous sessions paused: {reserve:.0} % reserve of the 7 days reached"
                ),
            },
        ));
    }
    let on = window_name(&measured?.label).to_lowercase();
    Some((
        false,
        if u.week().is_some() && reserve > 0.0 {
            crate::trf!(
                "Les sessions autonomes s'arrêtent à {five:.0} % {on} et vous laissent {reserve:.0} % des 7 jours.",
                "Autonomous sessions stop at {five:.0} % {on} and leave you {reserve:.0} % of the 7 days."
            )
        } else {
            crate::trf!(
                "Les sessions autonomes s'arrêtent à {five:.0} % {on}.",
                "Autonomous sessions stop at {five:.0} % {on}."
            )
        },
    ))
}

#[cfg(test)]
mod autonomy_tests {
    use crate::auto::Agent;
    use crate::model::OrchSettings;
    use crate::usage::{Usage, Window};

    fn usage(five: f32, week: f32, now: u64) -> Usage {
        let win = |label: &str, pct, resets_at| Window { label: label.into(), pct, resets_at: Some(resets_at) };
        Usage {
            windows: vec![win("Session (5 h)", five, now + 2 * 3_600_000), win("Semaine", week, now + 3 * 86_400_000)],
            at: now,
        }
    }

    /// Past the 5-hour limit (60 % by default), the details say the sessions are paused and
    /// till when; under it, where they stop; the week's reserve pauses them too.
    #[test]
    fn the_details_say_when_autonomous_sessions_are_paused() {
        let now = 1_000_000_000u64;
        let o = OrchSettings::default();
        let (paused, text) = super::autonomy(Agent::ClaudeCode, &usage(78.0, 41.0, now), &o, now).unwrap();
        assert!(paused);
        assert!(text.contains("60 %"), "{text}");
        let (paused, text) = super::autonomy(Agent::ClaudeCode, &usage(30.0, 41.0, now), &o, now).unwrap();
        assert!(!paused);
        assert!(text.contains("60 %") && text.contains("5 %"), "{text}");
        let (paused, _) = super::autonomy(Agent::ClaudeCode, &usage(30.0, 96.0, now), &o, now).unwrap();
        assert!(paused);
        // Each AI by its own limit; nothing for one that can't work alone.
        let mut o = o;
        o.set_five_limit(Agent::Codex, 90.0);
        assert!(!super::autonomy(Agent::Codex, &usage(78.0, 41.0, now), &o, now).unwrap().0);
        assert!(super::autonomy(Agent::Antigravity, &usage(78.0, 41.0, now), &o, now).is_none());
        // The tick on the bars: the 5-hour limit, the week's.
        let u = usage(30.0, 41.0, now);
        assert_eq!(super::window_limit(Agent::ClaudeCode, &u, &u.windows[0], &o), Some(60.0));
        assert_eq!(super::window_limit(Agent::ClaudeCode, &u, &u.windows[1], &o), Some(95.0));
    }

    /// Never « Session » for a subscription's window: Orchestra's sessions are its AIs'.
    #[test]
    fn windows_are_named_by_their_length() {
        for (label, long, short) in [
            ("Session (5 h)", ["Sur 5 heures", "Over 5 hours"], ["5 h", "5 h"]),
            ("Semaine", ["Sur 7 jours", "Over 7 days"], ["7 j", "7 d"]),
            (crate::usage::MONTH, ["Sur le mois", "Over the month"], ["mois", "month"]),
        ] {
            assert!(long.contains(&super::window_name(label).as_str()), "{label}");
            assert!(short.contains(&super::window_short(label).as_str()), "{label}");
        }
        assert!(super::window_name("Semaine (Opus)").ends_with("(Opus)"));
    }

    /// One line per window: the time left within a day, the date beyond.
    #[test]
    fn a_window_says_once_when_it_resets() {
        let now = 1_000_000_000u64;
        let s = super::reset_text(now + (60 + 57) * 60_000, now).unwrap();
        assert!(s.contains("1 h 57"), "{s}");
        let s = super::reset_text(now + 3 * 86_400_000, now).unwrap();
        assert!(!s.contains(" j ") && !s.contains(" d "), "{s}");
        assert!(super::reset_text(now - 1, now).is_none());
    }
}

#[cfg(test)]
mod reset_tests {

    /// The Mistral tile says on itself why it has no percentage, in one line that fits the
    /// narrowest sidebar (220 px, less its margins and the text's indent).
    #[test]
    fn the_mistral_tile_says_why_it_has_no_percentage_in_one_line() {
        let ctx = eframe::egui::Context::default();
        super::super::setup_fonts(&ctx);
        let waiting = crate::usage::VibeUse::default();
        let failed = crate::usage::VibeUse {
            budget_problem: Some("Mistral a répondu 500.".into()),
            ..Default::default()
        };
        assert_ne!(super::vibe_no_pct_note(&waiting), super::vibe_no_pct_note(&failed));
        for v in [&waiting, &failed] {
            let mut width = 0.0;
            for _ in 0..2 {
                ctx.begin_pass(Default::default());
                width = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(
                        super::vibe_no_pct_note(v).to_string(),
                        eframe::egui::FontId::proportional(10.5),
                        eframe::egui::Color32::WHITE,
                    )
                    .size()
                    .x
                });
                ctx.end_pass().textures_delta.clear();
            }
            assert!(width > 0.0 && width <= 220.0 - 20.0 - 24.0, "{width}");
        }
        // Its monthly budget is read like Claude's and Codex's windows, never "not readable".
        assert!(crate::usage::unreadable_reason(crate::auto::Agent::Vibe).is_none());
    }
}

impl NotesApp {
    /// Bottom of the sidebar: the Claude subscription, then the quota of every other plugged
    /// AI (Codex, Gemini, Mistral Vibe…), each in its own tile; details on hover.
    /// All in one frame, one line per AI (its mark, its name, its 5-hour figure), so the
    /// block keeps the same small height whatever is read; the details show on hover.
    pub(super) fn usage_widget(&mut self, ui: &mut egui::Ui, t: &Tone) {
        self.rtk_tick(ui.ctx());
        let claude = {
            let plugged = self.ais.plugged().contains(&Ai::ClaudeCode);
            self.ais.usage.is_some() || plugged || self.ais.tracking
        };
        if !claude && self.ais.others.is_empty() {
            return;
        }
        // The sidebar's bottom is laid out bottom-up: the block gets its exact height (one
        // row per AI), so its rows read top-down without the block growing up the sidebar.
        ui.add_space(6.0);
        // An added account of Claude Code shows nothing while its figures aren't followed.
        let tracking = self.ais.tracking;
        let mut accounts = self.ais.on_accounts.clone();
        accounts.retain(|(a, u)| {
            tracking || u.is_some() || a.agent != crate::auto::Agent::ClaudeCode
        });
        let rows = usize::from(claude) + self.ais.others.len() + accounts.len();
        let h = USAGE_ROW * rows as f32 + 10.0;
        let w = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            let r = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(w, h));
            super::tutorial::mark(ui, "side:usage", r);
            ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(w - 8.0);
                    // Each AI's added accounts come right under its usual one.
                    let mut clicked = false;
                    let orch = self.ws.settings.orch.clone();
                    let mut added = |ui: &mut egui::Ui, agent: crate::auto::Agent| {
                        for (a, usage) in accounts.iter().filter(|(a, _)| a.agent == agent) {
                            clicked |= other_usage_tile(ui, agent, Some(a), usage.as_ref(), None, None, &orch, t)
                                .clicked();
                        }
                    };
                    self.claude_usage_tile(ui, t);
                    added(ui, crate::auto::Agent::ClaudeCode);
                    for (agent, usage) in self.ais.others.clone() {
                        let vibe = self.ais.vibe.as_ref().filter(|_| agent == crate::auto::Agent::Vibe);
                        let rtk = self.rtk_line_of(agent);
                        let resp = other_usage_tile(ui, agent, None, usage.as_ref(), vibe, rtk, &orch, t);
                        added(ui, agent);
                        if resp.clicked() {
                            self.open_settings(SettingsTab::Sessions);
                        }
                    }
                    if clicked {
                        self.open_settings(SettingsTab::Sessions);
                    }
                });
            });
        });
    }

    /// Every minute, in the background: what RTK saved this week for each AI.
    fn rtk_tick(&mut self, ctx: &egui::Context) {
        if self.ais.rtk_read.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        self.ais.rtk_read = Some(Instant::now());
        let sessions = self.agents.all();
        let out = self.ais.rtk_week.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = crate::rtk_stats::week_savings_all(&sessions, crate::model::now_ms());
            *out.lock_or_recover() = r;
            ctx.request_repaint();
        });
    }

    /// The tile line « ≈ X % déjà économisé avec RTK… » of an AI, if it has one.
    pub(super) fn rtk_line_of(&self, agent: crate::auto::Agent) -> Option<String> {
        let all = self.ais.rtk_week.lock_or_recover();
        let (_, w) = all.iter().find(|(a, _)| *a == agent)?;
        crate::rtk_stats::saving_line(w)
    }

    /// The Claude subscription at a glance.
    fn claude_usage_tile(&mut self, ui: &mut egui::Ui, t: &Tone) {
        let plugged = self.ais.plugged().contains(&Ai::ClaudeCode);
        let usage = self.ais.usage.clone();
        if usage.is_none() && !plugged && !self.ais.tracking {
            return;
        }
        let agent = crate::auto::Agent::ClaudeCode;
        let rtk = self.rtk_line_of(agent);
        let orch = &self.ws.settings.orch;
        let now = crate::model::now_ms();
        let usage = usage.filter(|u| !u.windows.is_empty());
        let auto = usage.as_ref().and_then(|u| autonomy(agent, u, orch, now));
        let paused = auto.as_ref().is_some_and(|a| a.0);
        let (rect, resp) = usage_row(ui, CLAUDE, agent.short_name(), t);
        let waiting = match &usage {
            Some(u) => {
                row_figure(ui, rect, resp.id, u, paused, t);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(30));
                None
            }
            None => {
                let (text, color) = if self.ais.tracking {
                    (crate::tr!("en attente…", "waiting…"), t.tertiary)
                } else {
                    (crate::tr!("Afficher", "Show"), super::projects::BLUE)
                };
                ui.painter().text(
                    egui::pos2(rect.right() - 10.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    text,
                    FontId::proportional(12.0),
                    color,
                );
                Some(text)
            }
        };
        name_row(&resp, agent.short_name(), usage.as_ref(), paused, waiting);
        let plan = match self.ais.claude_account() {
            Some(Account::SignedIn { plan: Some(p), .. }) => Some(p),
            _ => None,
        };
        let tracking = self.ais.tracking;
        usage_tooltip(&resp, |ui| {
            detail_title(ui, agent, None, plan.as_deref());
            match &usage {
                None if tracking => {
                    ui.label(RichText::new(crate::tr!("Les chiffres arrivent à la prochaine réponse de Claude Code.", "The figures arrive with Claude Code's next answer.")).size(12.5).color(t.secondary));
                }
                None => {
                    ui.label(RichText::new(crate::tr!("Cliquer pour afficher ici l'utilisation de votre abonnement Claude.", "Click to show the use of your Claude subscription here.")).size(12.5));
                    ui.label(RichText::new(crate::tr!("Orchestra lit les chiffres que Claude Code affiche en bas de son écran. Votre affichage ne change pas ; vous pouvez l'arrêter dans Paramètres › IA.", "Orchestra reads the figures Claude Code shows at the bottom of its screen. Your display doesn't change; you can stop it in Settings › AI.")).size(12.0).color(t.tertiary));
                }
                Some(u) => {
                    detail_windows(ui, agent, u, orch, now, t);
                    autonomy_line(ui, auto.as_ref(), t);
                    source_line(ui, "Claude Code", u.at, t);
                }
            }
            rtk_lines(ui, rtk.as_deref(), t);
            if usage.is_some() || tracking {
                click_hint(ui, t);
            }
        });
        if resp.clicked() {
            if usage.is_none() && !self.ais.tracking {
                self.set_tracking(true);
            } else {
                self.open_settings(SettingsTab::Sessions);
            }
        }
    }
}

/// "Abonnement Codex", "Quota Gemini": the title of an agent's tile.
pub(super) fn quota_title(agent: crate::auto::Agent) -> String {
    if crate::usage::reports_usage(agent) {
        crate::trf!("Abonnement {}", "{} subscription", agent.label())
    } else {
        crate::trf!("Quota {}", "{} quota", agent.label())
    }
}

/// Mistral Vibe's plan and tokens, in the settings.
pub(super) fn vibe_details(ui: &mut egui::Ui, v: &crate::usage::VibeUse, t: &Tone) {
    if let Some(plan) = &v.plan {
        ui.label(RichText::new(crate::trf!("Forfait : {}", "Plan: {}", plan)).size(13.0));
    }
    vibe_tokens(ui, v, t);
}

/// Mistral Vibe's tokens and last session (its plan is in the details' title).
fn vibe_tokens(ui: &mut egui::Ui, v: &crate::usage::VibeUse, t: &Tone) {
    ui.label(
        RichText::new(crate::trf!(
            "Jetons utilisés : {} sur 24 h, {} sur 7 jours",
            "Tokens used: {} over 24 h, {} over 7 days",
            crate::usage::tokens_short(v.tokens_day),
            crate::usage::tokens_short(v.tokens_week)
        ))
        .size(13.0),
    );
    if v.at > 0 {
        ui.label(
            RichText::new(crate::trf!(
                "Dernière session {}",
                "Last session {}",
                super::chrome::relative_time(v.at)
            ))
            .size(11.5)
            .color(t.tertiary),
        );
    }
    ui.add_space(2.0);
}

/// The Mistral tile's last line while its monthly budget isn't shown: why (the hover says more).
fn vibe_no_pct_note(v: &crate::usage::VibeUse) -> &'static str {
    if v.budget_problem.is_some() {
        crate::tr!("pas de % : budget non lu (survol)", "no %: budget not read (hover)")
    } else {
        crate::tr!("% du budget : demandé à Mistral…", "budget %: asking Mistral…")
    }
}

/// Where a reading of the monthly budget comes from and how old it is, or why it failed.
pub(super) fn vibe_budget_note(ui: &mut egui::Ui, v: &crate::usage::VibeUse, t: &Tone) {
    let text = match &v.budget_problem {
        Some(why) => crate::trf!(
            "Budget mensuel de Vibe non lu : {}",
            "Vibe's monthly budget not read: {}",
            why
        ),
        None => crate::tr!(
            "Le budget mensuel de Vibe est demandé à Mistral avec la connexion de Vibe, comme Vibe le fait pour le % en bas de son écran.",
            "Vibe's monthly budget is asked to Mistral with Vibe's sign-in, as Vibe does for the % at the bottom of its screen."
        )
        .to_string(),
    };
    ui.label(RichText::new(text).size(12.0).color(t.secondary));
}

/// A plugged AI other than Claude Code, in the sidebar: its windows (5 h, week) when Orchestra
/// reads them, "en attente…" until a first reading, or "non lisible" with the reason on hover.
/// Also an `account` added to any AI, under the name the person gave it.
#[allow(clippy::too_many_arguments)]
fn other_usage_tile(
    ui: &mut egui::Ui,
    agent: crate::auto::Agent,
    account: Option<&crate::accounts::Account>,
    usage: Option<&crate::usage::Usage>,
    vibe: Option<&crate::usage::VibeUse>,
    rtk: Option<String>,
    orch: &crate::model::OrchSettings,
    t: &Tone,
) -> egui::Response {
    let (r, g, b) = agent.ai().accent();
    let accent = Color32::from_rgb(r, g, b);
    let now = crate::model::now_ms();
    let shown = usage.filter(|u| !u.windows.is_empty());
    let auto = shown.and_then(|u| autonomy(agent, u, orch, now));
    let paused = auto.as_ref().is_some_and(|a| a.0);
    let account = account.map(|a| (a, a.name.as_str()));
    let (rect, resp) = usage_row(ui, accent, account.map_or(agent.short_name(), |(_, n)| n), t);
    let waiting = match (shown, vibe) {
        (Some(u), _) => {
            row_figure(ui, rect, resp.id, u, paused, t);
            None
        }
        (None, v) => {
            let text = match v {
                Some(v) => crate::trf!(
                    "{} jetons / 24 h",
                    "{} tokens / 24 h",
                    crate::usage::tokens_short(v.tokens_day)
                ),
                // Copilot's quota is asked to GitHub: said when that failed.
                None if agent == crate::auto::Agent::Copilot
                    && crate::usage::copilot_quota_problem().is_some() =>
                {
                    crate::tr!("non lu", "not read").into()
                }
                None if crate::usage::reports_usage(agent) => {
                    crate::tr!("en attente…", "waiting…").into()
                }
                None => crate::tr!("non lisible", "not readable").into(),
            };
            ui.painter().text(
                egui::pos2(rect.right() - 10.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                &text,
                FontId::proportional(11.5),
                t.tertiary,
            );
            Some(text)
        }
    };
    let name = match account {
        Some((_, n)) => format!("{} · {n}", agent.short_name()),
        None => agent.short_name().to_string(),
    };
    name_row(&resp, &name, shown, paused, waiting.as_deref());
    let plan = vibe.and_then(|v| v.plan.clone());
    usage_tooltip(&resp, |ui| {
        detail_title(ui, agent, account.map(|(_, n)| n), plan.as_deref());
        match (usage, crate::usage::unreadable_reason(agent)) {
            (_, Some(why)) => {
                if let Some(v) = vibe {
                    vibe_tokens(ui, v, t);
                }
                ui.label(RichText::new(why).size(12.5).color(t.secondary));
            }
            (None, None) if vibe.is_some() => {
                if let Some(v) = vibe {
                    vibe_tokens(ui, v, t);
                    ui.label(RichText::new(vibe_no_pct_note(v)).size(12.0).color(t.tertiary));
                    vibe_budget_note(ui, v, t);
                }
            }
            (None, None) if agent == crate::auto::Agent::Copilot => {
                let why = crate::usage::copilot_quota_problem().unwrap_or_else(|| {
                    crate::tr!(
                        "Le quota mensuel de requêtes premium est demandé à GitHub toutes les 2 minutes.",
                        "The monthly quota of premium requests is asked to GitHub every 2 minutes."
                    )
                    .into()
                });
                ui.label(RichText::new(why).size(12.5).color(t.secondary));
            }
            // An added account's monthly budget: why it isn't there.
            (None, None) if agent == crate::auto::Agent::Vibe => {
                let budget_problem = crate::usage::vibe_budget_problem(account.map(|(a, _)| a));
                let v = crate::usage::VibeUse { budget_problem, ..Default::default() };
                vibe_budget_note(ui, &v, t);
            }
            (None, None) if agent == crate::auto::Agent::ClaudeCode => {
                ui.label(RichText::new(crate::tr!("Les chiffres arrivent à la prochaine réponse de Claude Code.", "The figures arrive with Claude Code's next answer.")).size(12.5).color(t.secondary));
            }
            (None, None) => {
                ui.label(RichText::new(crate::trf!(
                    "Les chiffres arrivent à la prochaine réponse de {} (ils sont lus dans ses fichiers de session).",
                    "The figures arrive with {}'s next answer (read from its session files).",
                    agent.label()
                )).size(12.5).color(t.secondary));
            }
            (Some(u), None) => {
                detail_windows(ui, agent, u, orch, now, t);
                autonomy_line(ui, auto.as_ref(), t);
                let from = match agent {
                    crate::auto::Agent::Vibe => "Mistral",
                    crate::auto::Agent::Copilot => "GitHub",
                    _ => agent.label(),
                };
                source_line(ui, from, u.at, t);
                if let Some(v) = vibe {
                    ui.add_space(4.0);
                    vibe_tokens(ui, v, t);
                }
            }
        }
        rtk_lines(ui, rtk.as_deref(), t);
        click_hint(ui, t);
    });
    resp
}

/// An AI's usage details, opened on hover or keyboard focus of its line: to the right of the
/// sidebar (never over the other lines), the same width for every AI.
fn usage_tooltip(resp: &egui::Response, add: impl FnOnce(&mut egui::Ui)) {
    const ALIGNS: [egui::RectAlign; 3] = [
        egui::RectAlign::RIGHT_END,
        egui::RectAlign::RIGHT_START,
        egui::RectAlign::TOP_START,
    ];
    let open =
        resp.enabled() && (egui::Tooltip::should_show_tooltip(resp, true) || resp.has_focus());
    // The line sits about 15 points inside the sidebar's edge: 24 lands the details 10
    // points past it, instead of over the edge.
    let mut tip = egui::Tooltip::for_widget(resp).width(DETAIL_W).gap(24.0);
    tip.popup = tip
        .popup
        .open(open)
        .align(egui::RectAlign::RIGHT_END)
        .align_alternatives(&ALIGNS);
    tip.show(|ui| {
        ui.set_width(DETAIL_W);
        add(ui);
    });
}

/// The details' title: the AI's name, then the added account's as the person wrote it, or the
/// plan when known (« Mistral Vibe · Le Chat Free »).
fn detail_title(
    ui: &mut egui::Ui,
    agent: crate::auto::Agent,
    account: Option<&str>,
    plan: Option<&str>,
) {
    let title = match plan.map(str::trim).filter(|p| !p.is_empty()) {
        _ if account.is_some() => format!("{} · {}", agent.label(), account.unwrap_or_default()),
        Some(p) => {
            let mut c = p.chars();
            let p: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
            format!("{} · {p}", agent.label())
        }
        None => agent.label().to_string(),
    };
    ui.label(RichText::new(title).font(semibold(14.0)));
    ui.add_space(4.0);
}

/// One line per window: its name and figure, a bar with a tick where the autonomous sessions
/// stop, and when it starts again.
fn detail_windows(
    ui: &mut egui::Ui,
    agent: crate::auto::Agent,
    u: &crate::usage::Usage,
    orch: &crate::model::OrchSettings,
    now: u64,
    t: &Tone,
) {
    for win in &u.windows {
        let color = level_color(win.pct);
        ui.horizontal(|ui| {
            ui.label(RichText::new(window_name(&win.label)).size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.0} %", win.pct)).font(semibold(13.0)).color(color));
            });
        });
        let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(bar, 3.0, t.fill);
        let frac = (win.pct / 100.0).clamp(0.0, 1.0);
        p.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 6.0)), 3.0, color);
        if let Some(limit) = window_limit(agent, u, win, orch) {
            let x = bar.left() + bar.width() * (limit / 100.0).clamp(0.0, 1.0);
            p.line_segment(
                [egui::pos2(x, bar.top() - 3.0), egui::pos2(x, bar.bottom() + 3.0)],
                egui::Stroke::new(1.5, t.text),
            );
        }
        if let Some(r) = win.resets_at.and_then(|r| reset_text(r, now)) {
            ui.label(RichText::new(r).size(12.0).color(t.tertiary));
        }
        ui.add_space(6.0);
    }
}

/// What the autonomous sessions do with these figures; set apart when they are paused.
fn autonomy_line(ui: &mut egui::Ui, auto: Option<&(bool, String)>, t: &Tone) {
    let Some((paused, text)) = auto else {
        return;
    };
    let text = RichText::new(text).size(12.5);
    ui.label(if *paused {
        text.font(semibold(12.5)).color(super::style::ORANGE)
    } else {
        text.color(t.secondary)
    });
    ui.add_space(4.0);
}

/// « Relevé par Claude Code il y a 2 min ».
fn source_line(ui: &mut egui::Ui, from: &str, at: u64, t: &Tone) {
    ui.label(
        RichText::new(crate::trf!(
            "Relevé par {} {}",
            "Read from {} {}",
            from,
            super::chrome::relative_time(at)
        ))
        .size(11.5)
        .color(t.tertiary),
    );
}

/// The RTK line of an AI, and what it is in one sentence (the calculation is in the settings).
fn rtk_lines(ui: &mut egui::Ui, rtk: Option<&str>, t: &Tone) {
    let Some(line) = rtk else {
        return;
    };
    ui.add_space(4.0);
    ui.label(RichText::new(line).size(12.0).color(t.secondary));
    ui.label(
        RichText::new(crate::tr!(
            "Jetons évités par RTK dans les sessions autonomes ; le calcul est expliqué dans Paramètres › IA.",
            "Tokens RTK spared in autonomous sessions; the calculation is explained in Settings › AI."
        ))
        .size(11.5)
        .color(t.tertiary),
    );
}

/// The details' last line: what a click on the line does.
fn click_hint(ui: &mut egui::Ui, t: &Tone) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(crate::tr!("Cliquer pour régler ses limites", "Click to set its limits"))
            .size(11.5)
            .color(t.tertiary),
    );
}

/// What a screen reader says of a line: « Claude, 78 % sur 5 heures, 41 % sur 7 jours,
/// sessions autonomes en pause », or the line's word when there is no figure.
fn row_label(
    name: &str,
    usage: Option<&crate::usage::Usage>,
    paused: bool,
    waiting: Option<&str>,
) -> String {
    let mut s = name.to_string();
    for win in usage.map(|u| u.windows.as_slice()).unwrap_or_default() {
        s += &format!(", {:.0} % {}", win.pct, window_name(&win.label).to_lowercase());
    }
    if let Some(w) = waiting {
        s += &format!(", {w}");
    }
    if paused {
        s += crate::tr!(", sessions autonomes en pause", ", autonomous sessions paused");
    }
    s
}

/// Names a line for screen readers (see `row_label`).
fn name_row(
    resp: &egui::Response,
    name: &str,
    usage: Option<&crate::usage::Usage>,
    paused: bool,
    waiting: Option<&str>,
) {
    let label = row_label(name, usage, paused, waiting);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
}

#[cfg(test)]
mod row_label_tests {
    use crate::auto::Agent;
    use crate::usage::{Usage, Window};

    /// An added account has its own line, under its own name and with its own figures.
    #[test]
    fn an_added_account_has_a_line_of_its_own() {
        use egui_kittest::{Harness, kittest::Queryable};
        let account = crate::accounts::Account {
            id: "a".into(),
            agent: Agent::ClaudeCode,
            name: "un nom de compte vraiment très long".into(),
            home: "/x".into(),
        };
        let win = Window { label: "Session (5 h)".into(), pct: 34.0, resets_at: None };
        let u = Usage { windows: vec![win], at: 0 };
        let mut ready = false;
        let mut h = Harness::builder().with_size([200.0, 60.0]).build_ui(move |ui| {
            if !std::mem::replace(&mut ready, true) {
                super::super::setup_fonts(ui.ctx());
                return;
            }
            let t = super::tone(false);
            let orch = crate::model::OrchSettings::default();
            super::other_usage_tile(ui, account.agent, Some(&account), Some(&u), None, None, &orch, &t);
        });
        h.run();
        h.get_by_label_contains("Claude · un nom de compte vraiment très long, 34 %");
        assert_eq!(super::figures_text(&Usage {
            windows: vec![
                Window { label: "Session (5 h)".into(), pct: 34.0, resets_at: None },
                Window { label: "Semaine (Opus)".into(), pct: 90.0, resets_at: None },
            ],
            at: 0,
        }), "5 h 34 %");
    }

    #[test]
    fn a_line_is_named_with_its_figures() {
        let win = |label: &str, pct| Window { label: label.into(), pct, resets_at: None };
        let u = Usage { windows: vec![win("Session (5 h)", 78.0), win("Semaine", 41.0)], at: 0 };
        let s = super::row_label(Agent::ClaudeCode.short_name(), Some(&u), true, None);
        assert!(s.starts_with("Claude, 78 % "), "{s}");
        assert!(s.contains("41 %"), "{s}");
        assert_eq!(s.matches(", ").count(), 3, "{s}");
        assert_eq!(super::row_label("Codex", None, false, Some("non lu")), "Codex, non lu");
    }
}

/// One AI's line in the sidebar's usage block: its mark and its name; the figure is drawn
/// on the right by the caller. Returns the row and its response (hover tint included).
fn usage_row(ui: &mut egui::Ui, accent: Color32, name: &str, t: &Tone) -> (egui::Rect, egui::Response) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, USAGE_ROW), egui::Sense::click());
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.15);
    let p = ui.painter();
    if hov > 0.0 {
        p.rect_filled(rect, 7.0, t.hover.gamma_multiply(hov));
    }
    let cy = rect.center().y;
    p.circle_filled(egui::pos2(rect.left() + 12.0, cy), 3.5, accent);
    // Cut before the figure on the right: an account's name may be long.
    const FIGURE_W: f32 = 112.0;
    let mut job = egui::text::LayoutJob::single_section(
        name.to_string(),
        egui::TextFormat::simple(FontId::proportional(12.5), t.text),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((w - 22.0 - FIGURE_W).max(40.0));
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = egui::pos2(rect.left() + 22.0, cy - galley.size().y / 2.0);
    ui.painter().galley(at, galley, t.text);
    (rect, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}

/// The right of a usage line, the same for every AI: the window the autonomous sessions are
/// measured on (« 5 h », else « mois »), a short bar and its figure; the other windows are in
/// the details. A pause mark before it when those sessions are paused by the limits.
fn row_figure(ui: &egui::Ui, rect: egui::Rect, id: egui::Id, u: &crate::usage::Usage, paused: bool, t: &Tone) {
    let Some(win) = u.measured().or_else(|| u.windows.first()) else {
        return;
    };
    let p = ui.painter();
    let cy = rect.center().y;
    let color = level_color(win.pct);
    let right = rect.right() - 10.0;
    p.text(
        egui::pos2(right, cy),
        egui::Align2::RIGHT_CENTER,
        format!("{:.0} %", win.pct),
        semibold(11.5),
        color,
    );
    let bar = egui::Rect::from_min_max(egui::pos2(right - 72.0, cy - 2.0), egui::pos2(right - 36.0, cy + 2.0));
    let frac = ui
        .ctx()
        .animate_value_with_time(id.with("bar"), (win.pct / 100.0).clamp(0.0, 1.0), 0.8);
    p.rect_filled(bar, 2.0, t.fill);
    p.rect_filled(
        egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, bar.height())),
        2.0,
        color,
    );
    let short = p.text(
        egui::pos2(bar.left() - 6.0, cy),
        egui::Align2::RIGHT_CENTER,
        window_short(&win.label),
        FontId::proportional(11.0),
        t.tertiary,
    );
    if paused {
        // Two small bars: a pause mark, in the figure's colour.
        let x = short.left() - 11.0;
        for dx in [0.0, 4.0] {
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x + dx, cy - 4.0), egui::vec2(2.0, 8.0)),
                0.5,
                color,
            );
        }
    }
}

/// How the RTK estimate of the usage details is calculated (Settings › AI).
pub(super) fn rtk_explanation(ui: &mut egui::Ui, t: &Tone) {
    ui.label(
        RichText::new(crate::tr!(
            "Estimation RTK sur 7 jours glissants : RTK raccourcit les sorties des commandes que l'IA lance dans les sessions autonomes d'Orchestra. Chaque sortie raccourcie est comptée autant de fois qu'elle aurait été renvoyée au modèle. Le pourcentage est « jetons économisés ÷ (jetons consommés, cache compris + jetons économisés) », calculé séparément pour chaque IA. Ce sont des jetons, pas un pourcentage de votre abonnement : une lecture en cache pèse moins que les jetons neufs, et RTK estime lui-même ses économies. Il se masque sous 1 % ou sans session RTK dans la semaine.",
            "RTK estimate over a rolling 7 days: RTK shortens the outputs of the commands the AI runs in Orchestra's autonomous sessions. Each shortened output is counted as many times as it would have been sent back to the model. The share is \"tokens saved ÷ (tokens consumed, cache included + tokens saved)\", worked out for each AI separately. These are tokens, not a share of your subscription: a cache read weighs less than new tokens, and RTK itself estimates its savings. It is hidden under 1 % or without an RTK session in the week."
        ))
        .size(12.0)
        .color(t.tertiary),
    );
}

/// "Abonnement Claude  Session (5 h) ▓▓░ 23 % · 15:40   Semaine ▓░░ 41 % · lun." in one line.
/// `title`: whose subscription it is ("Abonnement Claude", "Abonnement Codex").
pub(super) fn usage_strip(ui: &mut egui::Ui, title: &str, u: &crate::usage::Usage, t: &Tone) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(title).size(12.5).color(t.tertiary));
        for w in &u.windows {
            let color = if w.pct >= 90.0 {
                super::style::RED
            } else if w.pct >= 70.0 {
                super::style::ORANGE
            } else {
                super::style::GREEN
            };
            let resp = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(crate::usage::shown(&w.label))
                        .size(12.5)
                        .color(t.secondary),
                );
                let (bar, _) = ui.allocate_exact_size(egui::vec2(56.0, 6.0), egui::Sense::hover());
                ui.painter().rect_filled(bar, 3.0, t.fill);
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        bar.min,
                        egui::vec2(bar.width() * w.pct / 100.0, 6.0),
                    ),
                    3.0,
                    color,
                );
                ui.label(
                    RichText::new(format!("{:.0} %", w.pct))
                        .size(12.5)
                        .color(color),
                );
            });
            let reset = w
                .resets_at
                .map(|r| crate::trf!("Repart à zéro {}", "Resets {}", when(r)))
                .unwrap_or_default();
            resp.response.on_hover_text(crate::trf!(
                "{reset}\n{title} : chiffres relevés {}",
                "{reset}\n{title}: figures read {}",
                super::chrome::relative_time(u.at)
            ));
        }
    });
}

/// "jusqu'à 15:40", "jusqu'à demain 09:00", "jusqu'au 24/11 à 18:00" (local time).
fn until_text(ms: u64) -> String {
    let (days, hm, m, d) = local_parts(ms);
    match days {
        0 => crate::trf!("jusqu'à {hm}", "until {hm}"),
        1 => crate::trf!("jusqu'à demain {hm}", "until tomorrow {hm}"),
        _ => crate::trf!("jusqu'au {d:02}/{m:02} à {hm}", "until {m:02}/{d:02} at {hm}"),
    }
}

/// A moment, local time: days from today, "HH:MM", month and day.
fn local_parts(ms: u64) -> (i64, String, u32, u32) {
    let now = crate::model::now_ms();
    let off = local_offset_ms();
    let day = |x: u64| (x as i64 + off).div_euclid(86_400_000);
    let mins = ((ms as i64 + off).rem_euclid(86_400_000)) / 60_000;
    let hm = format!("{:02}:{:02}", mins / 60, mins % 60);
    let (_, m, d) = civil(day(ms));
    (day(ms) - day(now), hm, m, d)
}

/// "à 15:40", "demain à 09:00", "le 24/11 à 18:00" (local time).
fn when(ms: u64) -> String {
    let now = crate::model::now_ms();
    let off = local_offset_ms();
    let day = |x: u64| (x as i64 + off).div_euclid(86_400_000);
    let mins = ((ms as i64 + off).rem_euclid(86_400_000)) / 60_000;
    let hm = format!("{:02}:{:02}", mins / 60, mins % 60);
    match day(ms) - day(now) {
        0 => crate::trf!("à {hm}", "at {hm}"),
        1 => crate::trf!("demain à {hm}", "tomorrow at {hm}"),
        _ => {
            let (_, m, d) = civil((ms as i64 + off).div_euclid(86_400_000));
            crate::trf!("le {d:02}/{m:02} à {hm}", "on {m:02}/{d:02} at {hm}")
        }
    }
}

/// Today's local date, "20 novembre 2026" / "November 20, 2026" (the "/" menu's "Date du jour").
pub(super) fn today_label() -> String {
    date_label((crate::model::now_ms() as i64 + local_offset_ms()).div_euclid(86_400_000))
}

pub(in crate::app) fn date_label(days: i64) -> String {
    let (y, m, d) = civil(days);
    let i = (m as usize).clamp(1, 12) - 1;
    const FR: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (fr, en) = (FR[i], EN[i]);
    crate::trf!("{d} {fr} {y}", "{en} {d}, {y}")
}

#[test]
fn date_label_writes_the_day() {
    assert_eq!(civil(20_412), (2025, 11, 20));
    let s = date_label(20_412);
    assert!(s == "20 novembre 2025" || s == "November 20, 2025", "{s}");
}

/// Days since 1970 → (year, month, day).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The local time zone's offset, from `date +%z` (cached).
fn local_offset_ms() -> i64 {
    static OFF: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| {
        let out = std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let b = out.as_bytes();
        if b.len() == 5 && (b[0] == b'+' || b[0] == b'-') {
            let h: i64 = out[1..3].parse().unwrap_or(0);
            let m: i64 = out[3..5].parse().unwrap_or(0);
            let v = (h * 60 + m) * 60_000;
            if b[0] == b'-' { -v } else { v }
        } else {
            0
        }
    })
}
