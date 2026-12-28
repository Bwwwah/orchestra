//! The AIs on this machine as the window sees them: which are installed and plugged into the
//! dashboard (checked in the background), the buttons that plug or unplug them, and the use
//! of their subscriptions.

use super::*;
use crate::claude_account::Account;
use crate::dates::{civil, local_offset_ms};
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
    /// The providers OpenCode uses on a subscription, read with `usage`.
    pub through_opencode: Vec<String>,
    pub tracking: bool,
    /// What RTK and the shortened state of play saved over 7 days for each AI, computed in the
    /// background (see `rtk_tick`).
    pub rtk_week: Arc<Mutex<Vec<(crate::auto::Agent, crate::rtk_stats::Week)>>>,
    pub rtk_read: Option<Instant>,
    /// An install started from the settings (built-in terminal): the AI, when it started,
    /// and the last check of whether it is there yet. Plugged in as soon as it is.
    pub installing: Option<(Ai, Instant, Instant)>,
    /// A sign-in to Claude Code under way (built-in terminal, then the browser).
    pub signing_in: Option<SignIn>,
    /// The accounts added to the AIs.
    pub added: super::accounts_ui::Added,
    /// The program of Claude Code's Rust plugin, looked for at start: set when it is missing.
    pub rust_analyzer: Arc<Mutex<Option<crate::rust_analyzer::Missing>>>,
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
    /// True once the check is done and no AI is plugged in: the AI bubble then leads to
    /// plugging one in.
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
            let found = crate::setup::states();
            // Its models are asked for now, to be there when a list of them opens.
            if found.iter().any(|s| s.ai == Ai::Antigravity && s.installed) {
                crate::catalog::available(crate::auto::Agent::Antigravity);
            }
            *states.lock_or_recover() = Some(found);
            ctx.request_repaint();
        });
    }

    /// At start, in the background, in the first window only: whether the program of Claude
    /// Code's Rust plugin is missing. Not looked for again once told.
    pub(super) fn look_for_rust_analyzer(&self, ctx: &egui::Context) {
        if self.ws.settings.rust_analyzer_told || !self.windows.main() {
            return;
        }
        let (found, ctx) = (self.ais.rust_analyzer.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(m) = crate::rust_analyzer::missing() {
                *found.lock_or_recover() = Some(m);
                ctx.request_repaint();
            }
        });
    }

    /// Says it in the inbox, once and for all.
    pub(super) fn tell_rust_analyzer(&mut self) {
        let Some(m) = self.ais.rust_analyzer.lock_or_recover().take() else {
            return;
        };
        if !std::mem::replace(&mut self.ws.settings.rust_analyzer_told, true) {
            self.ws.notify("info", "", m.title(), &m.text(), None);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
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
            self.ais.through_opencode = if plugged.contains(&Ai::OpenCode) {
                crate::sessions::opencode_subscriptions()
            } else {
                Vec::new()
            };
            self.ais.on_accounts = crate::accounts::list()
                .into_iter()
                .filter(|a| plugged.contains(&a.agent.ai()))
                .map(|a| {
                    let usage = crate::usage::read_for(a.agent, Some(&a));
                    (a, usage)
                })
                .collect();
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

    /// Every minute while the settings show it, in the background: what RTK and the shortened
    /// state of play saved this week for each AI.
    pub(super) fn rtk_tick(&mut self, ctx: &egui::Context) {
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

    /// The lines « ≈ X % déjà économisés avec RTK… » and « … sur l'état du projet… » of each AI
    /// that has them, after its name.
    pub(super) fn rtk_lines(&self) -> Vec<String> {
        use crate::rtk_stats::{saving_line, state_line};
        let all = self.ais.rtk_week.lock_or_recover();
        all.iter()
            .flat_map(|(a, w)| {
                let lines = [saving_line(&w.rtk), state_line(&w.state)];
                lines.into_iter().flatten().map(|line| format!("{} : {line}", a.label()))
            })
            .collect()
    }
}

/// A subscription's window, in short: « 5 h », « 7 j », « mois ».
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

#[cfg(test)]
mod figures_tests {
    use crate::usage::{Usage, Window};

    /// Never « Session » for a subscription's window: Orchestra's sessions are its AIs'.
    #[test]
    fn windows_are_named_by_their_length() {
        for (label, short) in [
            ("Session (5 h)", ["5 h", "5 h"]),
            ("Semaine", ["7 j", "7 d"]),
            (crate::usage::MONTH, ["mois", "month"]),
        ] {
            assert!(short.contains(&super::window_short(label).as_str()), "{label}");
        }
    }

    #[test]
    fn an_accounts_figures_are_said_in_a_few_words() {
        let win = |label: &str, pct| Window { label: label.into(), pct, resets_at: None };
        let windows = vec![win("Session (5 h)", 34.0), win("Semaine (Opus)", 90.0)];
        assert_eq!(super::figures_text(&Usage { windows, at: 0 }), "5 h 34 %");
    }
}

/// How the estimates of the tokens saved are calculated (Settings › AI).
pub(super) fn rtk_explanation(ui: &mut egui::Ui, t: &Tone) {
    ui.label(
        RichText::new(crate::tr!(
            "Estimations sur 7 jours glissants, dans les sessions autonomes d'Orchestra : RTK raccourcit les sorties des commandes que l'IA lance, et Orchestra l'état du projet qu'elle lit. Chaque texte raccourci est compté autant de fois qu'il aurait été renvoyé au modèle dans la même conversation. Le pourcentage est « jetons économisés ÷ (jetons consommés, cache compris + jetons économisés) », calculé séparément pour chaque IA. Ce sont des jetons, pas un pourcentage de votre abonnement : une lecture en cache pèse moins que les jetons neufs. RTK estime lui-même ses économies ; pour l'état du projet, les jetons sont estimés d'après les caractères retirés, sans déduire les textes que l'IA redemande. Une ligne se masque sous 1 %.",
            "Estimates over a rolling 7 days, in Orchestra's autonomous sessions: RTK shortens the outputs of the commands the AI runs, and Orchestra the project state it reads. Each shortened text is counted as many times as it would have been sent back to the model in the same conversation. The share is \"tokens saved ÷ (tokens consumed, cache included + tokens saved)\", worked out for each AI separately. These are tokens, not a share of your subscription: a cache read weighs less than new tokens. RTK itself estimates its savings; for the project state, the tokens are estimated from the characters left out, without taking off the texts the AI asks for again. A line is hidden under 1 %."
        ))
        .size(12.0)
        .color(t.tertiary),
    );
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
