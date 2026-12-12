//! How much of the Claude subscription is used: the 5-hour session window and the weekly
//! windows, as Claude Code itself reports them. No token is read and no request is made:
//!
//! - Claude Code hands every status line command a JSON with `rate_limits` (five_hour,
//!   seven_day, each with `used_percentage` and `resets_at`). `orchestra statusline` is such a
//!   command: it keeps the figures in the data folder, then shows the person's own status line
//!   (kept aside when ours was installed) or a short one of its own.
//! - Claude Code also caches the figures in `~/.claude.json` (`cachedUsageUtilization`),
//!   read as a fallback, whatever its exact shape.

use crate::accounts::Account;
use crate::auto::Agent;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub label: String,
    /// 0 to 100.
    pub pct: f32,
    /// When the window starts again (ms since epoch).
    pub resets_at: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub windows: Vec<Window>,
    /// When Claude Code last reported it (ms).
    pub at: u64,
}

// Every figure is an account's: the functions below take the added account they are about
// (`accounts`), None for the AI's usual one. What is kept in the data folder has one file per
// account, so that one's figures never pass for another's.

/// The AI's configuration folder for this account.
fn home(agent: Agent, account: Option<&Account>) -> PathBuf {
    match account {
        Some(a) => a.home.clone(),
        None => crate::accounts::usual_home(agent),
    }
}

/// The file of the data folder keeping `stem` for this account; the usual one's has the plain
/// name.
fn kept_file(stem: &str, ext: &str, account: Option<&Account>) -> PathBuf {
    let name = match account {
        Some(a) => format!("{stem}-{}.{ext}", a.id),
        None => format!("{stem}.{ext}"),
    };
    crate::store::data_dir().join(name)
}

pub(crate) fn claude_json(account: Option<&Account>) -> PathBuf {
    let dir = home(Agent::ClaudeCode, account);
    let user = dirs::home_dir().unwrap_or_default();
    // Without the variable, Claude Code keeps this file next to its folder, not inside.
    let own = account.is_some()
        || std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|d| Path::new(&d) == dir);
    if own { dir } else { user }.join(".claude.json")
}

fn captured_file(account: Option<&Account>) -> PathBuf {
    kept_file("claude-usage", "json", account)
}

fn previous_file(account: Option<&Account>) -> PathBuf {
    kept_file("statusline-precedente", "txt", account)
}

/// A window's label in the interface's language (labels are kept in French inside).
pub fn shown(label: &str) -> String {
    if !crate::i18n::en() {
        return label.to_string();
    }
    label
        .replace("Semaine", "Week")
        .replace("Dépenses", "Spending")
        .replace(MONTH, "Month")
}

fn label_for(key: &str) -> String {
    match key {
        "five_hour" => "Session (5 h)".into(),
        "seven_day" => "Semaine".into(),
        "seven_day_opus" => "Semaine (Opus)".into(),
        "seven_day_sonnet" => "Semaine (Sonnet)".into(),
        "spend_limit" => "Dépenses".into(),
        k => k.replace('_', " "),
    }
}

/// Seconds or milliseconds since epoch, or an ISO date, into ms.
fn time_ms(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_f64() {
        return Some(if n > 1e12 {
            n as u64
        } else {
            (n * 1000.0) as u64
        });
    }
    v.as_str().and_then(crate::sessions::parse_iso_ms)
}

/// The status line's `rate_limits` object.
fn from_rate_limits(v: &Value) -> Vec<Window> {
    let Some(o) = v.as_object() else {
        return vec![];
    };
    let mut out: Vec<Window> = o
        .iter()
        .filter_map(|(k, w)| {
            let pct = w.get("used_percentage")?.as_f64()? as f32;
            Some(Window {
                label: label_for(k),
                pct: pct.clamp(0.0, 100.0),
                resets_at: w.get("resets_at").and_then(time_ms),
            })
        })
        .collect();
    out.sort_by_key(|w| order(&w.label));
    out
}

fn order(label: &str) -> u8 {
    if label.starts_with("Session") {
        0
    } else if label == "Semaine" {
        1
    } else {
        2
    }
}

/// Anything under `cachedUsageUtilization` that has a `utilization`: named by its key, or by
/// its `display_name` / `name` when it sits in a list.
fn from_cache(v: &Value) -> Vec<Window> {
    fn walk(v: &Value, key: &str, out: &mut Vec<(String, f64, Option<u64>)>) {
        match v {
            Value::Object(o) => {
                if let Some(u) = o.get("utilization").and_then(Value::as_f64) {
                    let name = o
                        .get("display_name")
                        .or_else(|| o.get("name"))
                        .and_then(Value::as_str)
                        .map(|n| format!("Semaine ({n})"))
                        .unwrap_or_else(|| label_for(key));
                    out.push((name, u, o.get("resets_at").and_then(time_ms)));
                    return;
                }
                for (k, x) in o {
                    walk(x, k, out);
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk(x, key, out);
                }
            }
            _ => {}
        }
    }
    let mut found = vec![];
    walk(v, "", &mut found);
    // Fractions (0..1) or percentages, all the same way.
    let fraction = found.iter().all(|(_, u, _)| *u <= 1.0);
    let mut out: Vec<Window> = vec![];
    for (label, u, r) in found {
        if label.is_empty() || out.iter().any(|w| w.label == label) {
            continue;
        }
        let pct = if fraction { u * 100.0 } else { u } as f32;
        out.push(Window {
            label,
            pct: pct.clamp(0.0, 100.0),
            resets_at: r,
        });
    }
    out.sort_by_key(|w| order(&w.label));
    out
}

fn mtime_ms(p: &std::path::Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The latest figures, from whichever source is freshest. Windows that already started
/// again are dropped (their figure is stale).
pub fn read(account: Option<&Account>) -> Option<Usage> {
    let now = crate::model::now_ms();
    let mut best: Option<Usage> = None;
    if let Some(v) = std::fs::read_to_string(captured_file(account))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        let w = from_rate_limits(&v["rate_limits"]);
        if !w.is_empty() {
            best = Some(Usage {
                windows: w,
                at: v["at"].as_u64().unwrap_or(0),
            });
        }
    }
    let cj = claude_json(account);
    if let Some(v) = std::fs::read_to_string(&cj)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        let c = &v["cachedUsageUtilization"];
        let w = from_cache(c);
        if !w.is_empty() {
            let stamped = ["fetchedAt", "timestamp", "updatedAt", "lastUpdated"]
                .iter()
                .find_map(|k| c.get(*k).and_then(time_ms));
            // Without its own time, the cache only stands in when nothing else is there:
            // ~/.claude.json is rewritten all the time for other things, so its date would
            // pass old figures for newer than the status line's, and switching between the
            // two would count rises that never happened (and use up a session's budget).
            let newer = match stamped {
                Some(at) => best.as_ref().is_none_or(|b| at > b.at),
                None => best.is_none(),
            };
            if newer {
                let at = stamped.unwrap_or_else(|| mtime_ms(&cj));
                best = Some(Usage { windows: w, at });
            }
        }
    }
    let mut u = best?;
    u.windows.retain(|w| w.resets_at.is_none_or(|r| r > now));
    (!u.windows.is_empty()).then_some(u)
}

// ------------------------------------------------------------------ the other agents
//
// What each agent tells about its limits, on this machine, without a request:
//
// - Codex (ChatGPT subscription): every `token_count` event of its session files carries
//   `rate_limits`, a `primary` window (5 h) and a `secondary` one (week), each with
//   `used_percent`, `window_minutes` and `resets_at` (seconds since epoch; older versions
//   wrote `resets_in_seconds`). Read here, the same windows as Claude Code's.
// - Gemini CLI: its free or paid quota is a number of requests per day, counted by Google
//   and never written locally (`/stats` only shows the tokens of the session). Nothing to read.
// - Mistral Vibe: used with a Le Chat plan (Free, Pro…) or an API key. The share of the plan
//   left is never written locally: it is asked to Mistral (`/v1/billing/budget`, a monthly
//   window, see « Mistral Vibe's budget » below). Its caches also name the plan (`planType`,
//   `planName`) and every session's state holds its tokens (`tokenUsage`): read by `read_vibe`.

/// The agents whose use of the subscription Orchestra can read (the ceiling of a session
/// rests on it).
pub fn reports_usage(agent: crate::auto::Agent) -> bool {
    use crate::auto::Agent;
    matches!(
        agent,
        Agent::ClaudeCode | Agent::Codex | Agent::Vibe | Agent::Copilot
    )
}

/// Why an agent's quota can't be shown, in a few words (None when Orchestra reads it).
pub fn unreadable_reason(agent: crate::auto::Agent) -> Option<&'static str> {
    use crate::auto::Agent;
    match agent {
        Agent::ClaudeCode | Agent::Codex | Agent::Vibe | Agent::Copilot => None,
        Agent::Antigravity => Some(crate::tr!(
            "Quota compté par Google, jamais écrit sur cet ordinateur.",
            "Quota counted by Google, never written on this computer."
        )),
    }
}

/// The latest figures of an agent on this account; None for those that tell none (see above).
pub fn read_for(agent: Agent, account: Option<&Account>) -> Option<Usage> {
    match agent {
        Agent::ClaudeCode => read(account),
        Agent::Codex => read_codex(account),
        Agent::Vibe => vibe_budget_state(account).0,
        Agent::Copilot => copilot_quota_state().0,
        Agent::Antigravity => None,
    }
}

/// How much Mistral Vibe was used on this computer: no share of a limit (Mistral doesn't write
/// it), the plan and the tokens of its sessions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VibeUse {
    /// "Le Chat Free", "Le Chat Pro"… as Vibe's caches name it; None when they don't.
    pub plan: Option<String>,
    /// Tokens of the sessions active in the last 24 hours, and in the last 7 days (a session
    /// counts whole in the window of its last activity).
    pub tokens_day: u64,
    pub tokens_week: u64,
    /// Last activity of a session (ms), 0 when none this week.
    pub at: u64,
    /// Why its monthly budget isn't shown, when Mistral couldn't be asked (`vibe_budget_problem`).
    pub budget_problem: Option<String>,
}

/// The plan named in one of Vibe's caches: `{"planType": "chat", "planName": "FREE"}` gives
/// "Le Chat Free".
fn vibe_plan_in(v: &Value) -> Option<String> {
    match v {
        Value::Object(m) => {
            if let Some(name) = m.get("planName").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                let mut c = name.to_lowercase();
                if let Some(f) = c.get_mut(0..1) {
                    f.make_ascii_uppercase();
                }
                return Some(match m.get("planType").and_then(Value::as_str) {
                    Some("chat") => format!("Le Chat {c}"),
                    _ => c,
                });
            }
            m.values().find_map(vibe_plan_in)
        }
        Value::Array(a) => a.iter().find_map(vibe_plan_in),
        _ => None,
    }
}

/// A session's last activity (ms) and total tokens, from its `projection-state.json`: the
/// object that holds both `tokenUsage` and `updatedAt`.
fn vibe_session_tokens(v: &Value) -> Option<(u64, u64)> {
    match v {
        Value::Object(m) => {
            if let (Some(at), Some(tu)) = (m.get("updatedAt").and_then(Value::as_u64), m.get("tokenUsage")) {
                let total = tu["totalTokens"].as_u64().unwrap_or_else(|| {
                    tu["inputTokens"].as_u64().unwrap_or(0) + tu["outputTokens"].as_u64().unwrap_or(0)
                });
                return Some((at, total));
            }
            m.values().find_map(vibe_session_tokens)
        }
        Value::Array(a) => a.iter().find_map(vibe_session_tokens),
        _ => None,
    }
}

/// Adds up the sessions (last activity, tokens) into the 24-hour and 7-day totals.
fn vibe_totals(plan: Option<String>, sessions: &[(u64, u64)], now: u64) -> VibeUse {
    const DAY: u64 = 24 * 3600 * 1000;
    let mut u = VibeUse { plan, ..Default::default() };
    for &(at, tokens) in sessions {
        if at + 7 * DAY < now {
            continue;
        }
        u.tokens_week += tokens;
        if at + DAY >= now {
            u.tokens_day += tokens;
        }
        u.at = u.at.max(at);
    }
    u
}

/// Mistral Vibe's use, read from the account's folder (`~/.vibe`); None when Vibe has never
/// run there.
pub fn read_vibe(account: Option<&Account>) -> Option<VibeUse> {
    let dir = home(Agent::Vibe, account);
    if !dir.is_dir() {
        return None;
    }
    let plan = ["experiment_held_eval_cache.json", "experiment_eval_cache.json"]
        .iter()
        .filter_map(|f| std::fs::read_to_string(dir.join(f)).ok())
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .find_map(|v| vibe_plan_in(&v));
    let since = std::time::SystemTime::now() - std::time::Duration::from_secs(7 * 24 * 3600);
    // unified/<session>/generations/<n>/projection-state.json: the newest per session.
    let mut seen = std::collections::HashSet::new();
    let mut sessions = Vec::new();
    for f in crate::auto::session_files(&dir.join("logs/session/unified"), 4, "json", since) {
        if f.file_name().is_none_or(|n| n != "projection-state.json") {
            continue;
        }
        let Some(session) = f.ancestors().nth(3).map(Path::to_path_buf) else { continue };
        if !seen.insert(session) {
            continue;
        }
        if let Some(s) = std::fs::read_to_string(&f)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| vibe_session_tokens(&v))
        {
            sessions.push(s);
        }
    }
    let mut u = vibe_totals(plan, &sessions, crate::model::now_ms());
    u.budget_problem = vibe_budget_problem(account);
    Some(u)
}

// ------------------------------------------------------------------ Mistral Vibe's budget
//
// The limit of a Vibe plan (Le Chat Free, Pro…) is a monthly budget, not a number of tokens:
// Mistral answers `GET https://api.mistral.ai/v1/billing/budget` with
// `{"vibe_budget": {"usage_percentage": 12.5, "initial_budget": 5.0, "reset_at": "…"}}`, the
// share of it used and when it starts again. Vibe itself reads it there for the % at the
// bottom of its screen (`vibe/app_server/_billing.py`) and writes it nowhere, so Orchestra
// asks the same question with Vibe's own sign-in (the person agreed to it). The key is read
// where Vibe keeps it and only sent to api.mistral.ai, on curl's standard input (never on a
// command line); the answer, never the key, is kept in the data folder.

/// The label of the monthly window (kept in French inside, like the others).
pub const MONTH: &str = "Mois";

const VIBE_BUDGET_URL: &str = "https://api.mistral.ai/v1/billing/budget";
/// How often the budget is asked again (it moves slowly: a share of a month).
const VIBE_BUDGET_EVERY_MS: u64 = 2 * 60 * 1000;
/// An answer older than this no longer measures a session.
const VIBE_BUDGET_STALE_MS: u64 = 30 * 60 * 1000;

fn vibe_budget_file(account: Option<&Account>) -> PathBuf {
    kept_file("vibe-budget", "json", account)
}

/// Mistral's answer, as a monthly window; None when the account has no Vibe budget (Vibe
/// shows none either then: no `vibe_budget`, or an `initial_budget` of 0).
fn vibe_budget_usage(v: &Value, at: u64) -> Option<Usage> {
    let b = &v["vibe_budget"];
    b["initial_budget"].as_f64().filter(|x| *x > 0.0)?;
    let pct = b["usage_percentage"].as_f64()? as f32;
    Some(Usage {
        windows: vec![Window {
            label: MONTH.into(),
            pct: pct.clamp(0.0, 100.0),
            resets_at: b.get("reset_at").and_then(time_ms),
        }],
        at,
    })
}

/// Why the budget couldn't be read, from Mistral's HTTP status.
fn vibe_budget_status_problem(status: u16) -> String {
    match status {
        401 => crate::tr!(
            "Mistral a refusé la connexion de Vibe : reconnectez-vous dans vibe.",
            "Mistral refused Vibe's sign-in: sign in again in vibe."
        )
        .into(),
        403 => crate::tr!(
            "Ce compte Mistral n'a pas le droit de voir l'usage de son organisation (permission see_org_inference_usage).",
            "This Mistral account may not see its organization's usage (see_org_inference_usage permission)."
        )
        .into(),
        404 => crate::tr!(
            "Mistral ne donne pas de budget Vibe pour ce compte.",
            "Mistral gives no Vibe budget for this account."
        )
        .into(),
        s => crate::trf!("Mistral a répondu {}.", "Mistral answered {}.", s),
    }
}

/// `MISTRAL_API_KEY=…` in Vibe's `.env` (quotes and `export` allowed).
fn dotenv_key(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim();
        let l = l.strip_prefix("export ").unwrap_or(l);
        let v = l.strip_prefix("MISTRAL_API_KEY")?.trim_start().strip_prefix('=')?.trim();
        let v = v.trim_matches(|c| c == '"' || c == '\'');
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// Vibe's sign-in: for an added account, the key Orchestra keeps; for the usual one, where
/// Vibe looks for it, in its order (`vibe/utils/api_keys.py`): the environment, then the
/// system keyring (service `ai.mistral.vibe`, formerly `vibe`), then its `.env`. Err with the
/// reason when there is none.
fn vibe_api_key(account: Option<&Account>) -> Result<String, String> {
    if let Some(key) = account.map(Account::key).transpose()?.flatten() {
        return Ok(key);
    }
    if std::env::var("VIBE_CLI_OIDC_ENABLED").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
        return Err(crate::tr!(
            "Vibe est connecté par OIDC : Orchestra ne sait pas encore lire son budget ainsi.",
            "Vibe is signed in through OIDC: Orchestra can't read its budget that way yet."
        )
        .into());
    }
    // Started by a session of an added account, Orchestra inherits that account's key.
    if let Ok(k) = std::env::var("MISTRAL_API_KEY")
        && !k.trim().is_empty()
        && matches!(crate::accounts::inherited(Agent::Vibe), Ok(None))
    {
        return Ok(k.trim().to_string());
    }
    for service in ["ai.mistral.vibe", "vibe"] {
        let out = if cfg!(target_os = "macos") {
            // Vibe stores it with `-A` (any app may read it): no dialog.
            crate::proc::command("/usr/bin/security")
                .args(["find-generic-password", "-s", service, "-a", "MISTRAL_API_KEY", "-w"])
                .stdin(std::process::Stdio::null())
                .output()
                .ok()
        } else if cfg!(target_os = "linux") {
            crate::proc::command("secret-tool")
                .args(["lookup", "service", service, "username", "MISTRAL_API_KEY"])
                .stdin(std::process::Stdio::null())
                .output()
                .ok()
        } else {
            None
        };
        if let Some(o) = out.filter(|o| o.status.success()) {
            let k = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !k.is_empty() {
                return Ok(k);
            }
        }
    }
    std::fs::read_to_string(home(Agent::Vibe, None).join(".env"))
        .ok()
        .and_then(|t| dotenv_key(&t))
        .ok_or_else(|| {
            crate::tr!(
                "Connexion de Vibe introuvable (trousseau, MISTRAL_API_KEY, ~/.vibe/.env) : lancez vibe et connectez-vous.",
                "Vibe's sign-in not found (keyring, MISTRAL_API_KEY, ~/.vibe/.env): start vibe and sign in."
            )
            .into()
        })
}

/// Asks Mistral for the budget (a few seconds at most), as JSON to keep:
/// `{"at", "budget"}` or `{"at", "error"}`.
fn fetch_vibe_budget(account: Option<&Account>, now: u64) -> Value {
    // `lasting`: a failure that won't pass by itself (see `vibe_budget_merge`).
    let fail = |e: String| json!({ "at": now, "error": e });
    let lasting = |e: String| json!({ "at": now, "error": e, "lasting": true });
    let key = match vibe_api_key(account) {
        Ok(k) => k,
        Err(e) => return lasting(e),
    };
    let p = crate::sync::shell_path();
    let Some(curl) = crate::sync::which("curl", &p) else {
        return lasting(crate::tr!("« curl » introuvable.", "« curl » not found.").into());
    };
    let child = crate::proc::command(curl)
        .args(["-sS", "--max-time", "8", "-H", "@-", "-w", "\n%{http_code}", VIBE_BUDGET_URL])
        .env("PATH", &p)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return fail(e.to_string()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "Authorization: Bearer {key}");
    }
    let o = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => return fail(e.to_string()),
    };
    let text = String::from_utf8_lossy(&o.stdout);
    let (body, status) = text.rsplit_once('\n').unwrap_or(("", &text));
    match status.trim().parse::<u16>() {
        Ok(200) => match serde_json::from_str::<Value>(body) {
            Ok(v) => json!({ "at": now, "budget": v }),
            Err(_) => fail(crate::tr!("Réponse de Mistral illisible.", "Mistral's answer unreadable.").into()),
        },
        Ok(s @ (401 | 403 | 404)) => lasting(vibe_budget_status_problem(s)),
        Ok(s) if s > 0 => fail(vibe_budget_status_problem(s)),
        _ => {
            let err = String::from_utf8_lossy(&o.stderr);
            let err = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            fail(crate::trf!("Mistral injoignable ({}).", "Mistral unreachable ({}).", err))
        }
    }
}

/// The budget kept from the last answer, and why there is none if it failed: (figures, problem).
fn vibe_budget_kept(kept: &Value, now: u64) -> (Option<Usage>, Option<String>) {
    let at = kept["at"].as_u64().unwrap_or(0);
    if let Some(e) = kept["error"].as_str() {
        return (None, Some(e.to_string()));
    }
    if at + VIBE_BUDGET_STALE_MS < now {
        return (None, None);
    }
    match vibe_budget_usage(&kept["budget"], at) {
        Some(mut u) => {
            u.windows.retain(|w| w.resets_at.is_none_or(|r| r > now));
            if u.windows.is_empty() { (None, None) } else { (Some(u), None) }
        }
        None => (
            None,
            Some(
                crate::tr!(
                    "Pas de budget Vibe sur ce compte Mistral.",
                    "No Vibe budget on this Mistral account."
                )
                .into(),
            ),
        ),
    }
}

/// The budget files being asked for: one request at a time for each account.
static VIBE_FETCHING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// True when `file` wasn't being asked for yet; it is from now on.
fn vibe_fetch_starts(file: &Path) -> bool {
    let mut fetching = VIBE_FETCHING.lock().unwrap_or_else(|e| e.into_inner());
    let new = !fetching.iter().any(|f| f == file);
    if new {
        fetching.push(file.to_path_buf());
    }
    new
}

/// The last answer kept; asks Mistral again in the background when it is old (never in tests).
fn vibe_budget_state(account: Option<&Account>) -> (Option<Usage>, Option<String>) {
    let now = crate::model::now_ms();
    let file = vibe_budget_file(account);
    let kept: Value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    // Last time Mistral was asked: the answer's, or a failed try that kept older figures.
    let at = kept["at"].as_u64().unwrap_or(0).max(kept["tried"].as_u64().unwrap_or(0));
    if !cfg!(test)
        && (at + VIBE_BUDGET_EVERY_MS < now || at > now)
        && home(Agent::Vibe, account).is_dir()
        && vibe_fetch_starts(&file)
    {
        let account = account.cloned();
        std::thread::spawn(move || {
            let old: Value = std::fs::read_to_string(&file)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(Value::Null);
            let v = vibe_budget_merge(&old, fetch_vibe_budget(account.as_ref(), now), now);
            // In one piece: the app reads it every 20 s (and the MCP server too), a half-written
            // file would read as « not asked yet » and hide the figure for a moment.
            let _ = crate::store::write_atomic(&file, v.to_string().as_bytes());
            VIBE_FETCHING
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|f| *f != file);
        });
    }
    vibe_budget_state_of(&kept, now)
}

/// What to keep after asking Mistral: its answer; but a passing failure (network, server,
/// timeout) doesn't wipe figures still fresh — they stay, with the time of the try, so the
/// tile doesn't flicker between the % and « not read ». A refusal (sign-in, rights, no
/// budget) is said at once.
fn vibe_budget_merge(old: &Value, new: Value, now: u64) -> Value {
    let passing = new["error"].is_string() && !new["lasting"].as_bool().unwrap_or(false);
    let old_fresh = old["budget"].is_object()
        && old["at"].as_u64().is_some_and(|at| at + VIBE_BUDGET_STALE_MS >= now);
    if passing && old_fresh {
        let mut kept = old.clone();
        kept["tried"] = json!(now);
        return kept;
    }
    let mut new = new;
    if let Some(o) = new.as_object_mut() {
        o.remove("lasting");
    }
    new
}

fn vibe_budget_state_of(kept: &Value, now: u64) -> (Option<Usage>, Option<String>) {
    if kept.is_null() {
        return (None, None);
    }
    vibe_budget_kept(kept, now)
}

/// Why Mistral Vibe's budget isn't shown, when its last reading failed (None: read, or not
/// asked yet).
pub fn vibe_budget_problem(account: Option<&Account>) -> Option<String> {
    vibe_budget_state(account).1
}

// ------------------------------------------------------------------ GitHub Copilot's quota
//
// A Copilot plan gives a monthly allowance of premium requests (or AI credits) that GitHub
// never writes on the computer: Copilot CLI asks for it at each `/usage`. Orchestra asks the
// same question (the person agreed to it): `GET https://api.github.com/copilot_internal/user`,
// with the GitHub sign-in, answers `quota_snapshots.premium_interactions` (`percent_remaining`,
// `unlimited`) and `quota_reset_date_utc`. Not a documented API: a missing field reads as « not
// shown », never as a figure. The token is read where Copilot CLI looks for it (its variables,
// then `gh`), only sent to api.github.com on curl's standard input (never on a command line);
// the answer, never the token, is kept in the data folder.

const COPILOT_QUOTA_URL: &str = "https://api.github.com/copilot_internal/user";

fn copilot_quota_file() -> PathBuf {
    crate::store::data_dir().join("copilot-quota.json")
}

/// GitHub's answer, as a monthly window; None when the plan has no limit on premium requests
/// (`unlimited`) or the answer doesn't give it.
fn copilot_quota_usage(v: &Value, at: u64) -> Option<Usage> {
    let p = &v["quota_snapshots"]["premium_interactions"];
    if p["unlimited"].as_bool() != Some(false) {
        return None;
    }
    let left = p["percent_remaining"].as_f64()? as f32;
    Some(Usage {
        windows: vec![Window {
            label: MONTH.into(),
            pct: (100.0 - left).clamp(0.0, 100.0),
            resets_at: v
                .get("quota_reset_date_utc")
                .and_then(time_ms)
                .or_else(|| v.get("quota_reset_date").and_then(time_ms)),
        }],
        at,
    })
}

/// Why the quota couldn't be read, from GitHub's HTTP status.
fn copilot_quota_status_problem(status: u16) -> String {
    match status {
        401 => crate::tr!(
            "GitHub a refusé la connexion : reconnectez-vous (gh auth login, ou copilot login).",
            "GitHub refused the sign-in: sign in again (gh auth login, or copilot login)."
        )
        .into(),
        403 | 404 => crate::tr!(
            "Pas d'abonnement Copilot sur ce compte GitHub.",
            "No Copilot subscription on this GitHub account."
        )
        .into(),
        s => crate::trf!("GitHub a répondu {}.", "GitHub answered {}.", s),
    }
}

/// The GitHub sign-in, in Copilot CLI's order: its variables (`COPILOT_GITHUB_TOKEN`,
/// `GH_TOKEN`, `GITHUB_TOKEN`), then the account of GitHub's own CLI (`gh auth token`), which
/// Copilot CLI uses too. Err with the reason when there is none.
fn copilot_token() -> Result<String, String> {
    for k in ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
        if let Ok(t) = std::env::var(k)
            && !t.trim().is_empty()
        {
            return Ok(t.trim().to_string());
        }
    }
    let p = crate::sync::shell_path();
    let token = crate::sync::which("gh", &p).and_then(|gh| {
        crate::proc::command(gh)
            .args(["auth", "token"])
            .env("PATH", &p)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|t| !t.is_empty())
    });
    token.ok_or_else(|| {
        crate::tr!(
            "Connexion GitHub introuvable : installez GitHub CLI (gh) et lancez « gh auth login ».",
            "GitHub sign-in not found: install GitHub CLI (gh) and run « gh auth login »."
        )
        .into()
    })
}

/// Asks GitHub for the quota (a few seconds at most), as JSON to keep:
/// `{"at", "quota"}` or `{"at", "error"}`. Only what the window needs is kept.
fn fetch_copilot_quota(now: u64) -> Value {
    let fail = |e: String| json!({ "at": now, "error": e });
    let lasting = |e: String| json!({ "at": now, "error": e, "lasting": true });
    let token = match copilot_token() {
        Ok(t) => t,
        Err(e) => return lasting(e),
    };
    let p = crate::sync::shell_path();
    let Some(curl) = crate::sync::which("curl", &p) else {
        return lasting(crate::tr!("« curl » introuvable.", "« curl » not found.").into());
    };
    let child = crate::proc::command(curl)
        .args([
            "-sS",
            "--max-time",
            "8",
            "-H",
            "@-",
            "-H",
            "Accept: application/json",
            "-w",
            "\n%{http_code}",
            COPILOT_QUOTA_URL,
        ])
        .env("PATH", &p)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return fail(e.to_string()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "Authorization: Bearer {token}");
    }
    let o = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => return fail(e.to_string()),
    };
    let text = String::from_utf8_lossy(&o.stdout);
    let (body, status) = text.rsplit_once('\n').unwrap_or(("", &text));
    match status.trim().parse::<u16>() {
        Ok(200) => match serde_json::from_str::<Value>(body) {
            Ok(v) => json!({ "at": now, "quota": {
                "quota_snapshots": { "premium_interactions": v["quota_snapshots"]["premium_interactions"].clone() },
                "quota_reset_date_utc": v["quota_reset_date_utc"].clone(),
                "quota_reset_date": v["quota_reset_date"].clone(),
                "copilot_plan": v["copilot_plan"].clone(),
            }}),
            Err(_) => fail(
                crate::tr!(
                    "Réponse de GitHub illisible.",
                    "GitHub's answer unreadable."
                )
                .into(),
            ),
        },
        Ok(s @ (401 | 403 | 404)) => lasting(copilot_quota_status_problem(s)),
        Ok(s) if s > 0 => fail(copilot_quota_status_problem(s)),
        _ => {
            let err = String::from_utf8_lossy(&o.stderr);
            let err = err
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            fail(crate::trf!(
                "GitHub injoignable ({}).",
                "GitHub unreachable ({}).",
                err
            ))
        }
    }
}

/// The quota kept from the last answer, and why there is none: (figures, problem).
fn copilot_quota_state_of(kept: &Value, now: u64) -> (Option<Usage>, Option<String>) {
    if kept.is_null() {
        return (None, None);
    }
    if let Some(e) = kept["error"].as_str() {
        return (None, Some(e.to_string()));
    }
    let at = kept["at"].as_u64().unwrap_or(0);
    if at + VIBE_BUDGET_STALE_MS < now {
        return (None, None);
    }
    match copilot_quota_usage(&kept["quota"], at) {
        Some(mut u) => {
            u.windows.retain(|w| w.resets_at.is_none_or(|r| r > now));
            if u.windows.is_empty() { (None, None) } else { (Some(u), None) }
        }
        None if kept["quota"]["quota_snapshots"]["premium_interactions"]["unlimited"].as_bool() == Some(true) => (
            None,
            Some(
                crate::tr!(
                    "Requêtes premium illimitées sur cet abonnement Copilot : pas de % à suivre.",
                    "Unlimited premium requests on this Copilot plan: no % to follow."
                )
                .into(),
            ),
        ),
        None => (
            None,
            Some(
                crate::tr!(
                    "GitHub ne donne pas de quota Copilot pour ce compte.",
                    "GitHub gives no Copilot quota for this account."
                )
                .into(),
            ),
        ),
    }
}

static COPILOT_FETCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The last answer kept; asks GitHub again in the background when it is old (never in tests),
/// and only once Copilot CLI is on this computer (its folder exists).
fn copilot_quota_state() -> (Option<Usage>, Option<String>) {
    use std::sync::atomic::Ordering;
    let now = crate::model::now_ms();
    let kept: Value = std::fs::read_to_string(copilot_quota_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let at = kept["at"]
        .as_u64()
        .unwrap_or(0)
        .max(kept["tried"].as_u64().unwrap_or(0));
    if !cfg!(test)
        && (at + VIBE_BUDGET_EVERY_MS < now || at > now)
        && crate::setup::copilot_home().is_dir()
        && !COPILOT_FETCHING.swap(true, Ordering::SeqCst)
    {
        std::thread::spawn(move || {
            let file = copilot_quota_file();
            let old: Value = std::fs::read_to_string(&file)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(Value::Null);
            let v = copilot_quota_merge(&old, fetch_copilot_quota(now), now);
            let _ = crate::store::write_atomic(&file, v.to_string().as_bytes());
            COPILOT_FETCHING.store(false, Ordering::SeqCst);
        });
    }
    copilot_quota_state_of(&kept, now)
}

/// As `vibe_budget_merge`: a passing failure keeps figures still fresh.
fn copilot_quota_merge(old: &Value, new: Value, now: u64) -> Value {
    let passing = new["error"].is_string() && !new["lasting"].as_bool().unwrap_or(false);
    let old_fresh = old["quota"].is_object()
        && old["at"]
            .as_u64()
            .is_some_and(|at| at + VIBE_BUDGET_STALE_MS >= now);
    if passing && old_fresh {
        let mut kept = old.clone();
        kept["tried"] = json!(now);
        return kept;
    }
    let mut new = new;
    if let Some(o) = new.as_object_mut() {
        o.remove("lasting");
    }
    new
}

/// Why Copilot's quota isn't shown, when its last reading failed or has nothing to show (None:
/// read, or not asked yet).
pub fn copilot_quota_problem() -> Option<String> {
    copilot_quota_state().1
}

/// "8 k", "1,2 M": a number of tokens in a few characters.
pub fn tokens_short(n: u64) -> String {
    let s = if n >= 1_000_000 {
        format!("{:.1} M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.0} k", n as f64 / 1e3)
    } else {
        n.to_string()
    };
    if crate::i18n::en() { s } else { s.replace('.', ",") }
}

/// Codex's figures, from its most recent session files (whatever their folder: the limits are
/// those of the account).
fn read_codex(account: Option<&Account>) -> Option<Usage> {
    let now = crate::model::now_ms();
    // A week back: the weekly window is still meaningful, older files are not.
    let since = std::time::SystemTime::now() - std::time::Duration::from_secs(7 * 24 * 3600);
    let dir = home(Agent::Codex, account).join("sessions");
    for f in crate::auto::session_files(&dir, 4, "jsonl", since).into_iter().take(5) {
        let Ok(mut file) = std::fs::File::open(&f) else { continue };
        // The last events are enough: the end of the file only (records may be long).
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let start = len.saturating_sub(512 * 1024);
        let mut buf = Vec::new();
        use std::io::Seek;
        if file.seek(std::io::SeekFrom::Start(start)).is_err()
            || file.take(len - start).read_to_end(&mut buf).is_err()
        {
            continue;
        }
        let text = String::from_utf8_lossy(&buf);
        if let Some(mut u) = codex_usage(&text, mtime_ms(&f)) {
            u.windows.retain(|w| w.resets_at.is_none_or(|r| r > now));
            if !u.windows.is_empty() {
                return Some(u);
            }
        }
    }
    None
}

/// The last `rate_limits` of a Codex session file's text. `file_ms`: when the file last
/// changed, for records without their own time.
fn codex_usage(text: &str, file_ms: u64) -> Option<Usage> {
    for line in text.lines().rev() {
        if !line.contains("rate_limits") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let rl = &v["payload"]["rate_limits"];
        if !rl.is_object() {
            continue;
        }
        let at = v.get("timestamp").and_then(time_ms).unwrap_or(file_ms);
        let mut windows: Vec<Window> = ["primary", "secondary"]
            .iter()
            .filter_map(|k| {
                let w = &rl[*k];
                let pct = w["used_percent"].as_f64()? as f32;
                let minutes = w["window_minutes"].as_u64();
                let label = match (minutes, *k) {
                    (Some(300), _) | (None, "primary") => label_for("five_hour"),
                    (Some(10080), _) | (None, _) => label_for("seven_day"),
                    // A monthly window (the free plan's): measured like Mistral's budget.
                    (Some(m), _) if (28 * 1440..=31 * 1440).contains(&m) => MONTH.into(),
                    (Some(m), _) if m % 1440 == 0 => format!("{} j", m / 1440),
                    (Some(m), _) if m % 60 == 0 => format!("{} h", m / 60),
                    (Some(m), _) => format!("{m} min"),
                };
                let resets_at = w.get("resets_at").and_then(time_ms).or_else(|| {
                    w["resets_in_seconds"].as_u64().map(|s| at + s * 1000)
                });
                Some(Window { label, pct: pct.clamp(0.0, 100.0), resets_at })
            })
            .collect();
        if windows.is_empty() {
            continue;
        }
        windows.sort_by_key(|w| order(&w.label));
        return Some(Usage { windows, at });
    }
    None
}

impl Usage {
    /// The 5-hour window.
    pub fn five(&self) -> Option<&Window> {
        self.windows.iter().find(|w| w.label.starts_with("Session"))
    }

    /// The window a session is measured and stopped on: the 5-hour one, else the month of a
    /// budget (Mistral Vibe's).
    pub fn measured(&self) -> Option<&Window> {
        self.five().or_else(|| self.windows.iter().find(|w| w.label == MONTH))
    }

    /// The weekly window (all models).
    pub fn week(&self) -> Option<&Window> {
        self.windows.iter().find(|w| w.label == "Semaine")
    }
}

/// Time left before `resets_at` (ms); None once it has passed.
pub fn until(resets_at: u64, now: u64) -> Option<u64> {
    (resets_at > now).then(|| resets_at - now)
}

/// "2 h 14", "3 j 5 h", "12 min", "< 1 min": a time left, short.
pub fn left_text(ms: u64) -> String {
    let min = ms / 60_000;
    let (d, h, m) = (min / (24 * 60), min / 60 % 24, min % 60);
    if d > 0 {
        if crate::i18n::en() {
            format!("{d} d {h} h")
        } else {
            format!("{d} j {h} h")
        }
    } else if h > 0 {
        format!("{h} h {m:02}")
    } else if m > 0 {
        format!("{m} min")
    } else {
        "< 1 min".into()
    }
}

// ---------------------------------------------------------------- last 24 hours
//
// Claude Code only gives the current 5-hour window and the week. Orchestra keeps the
// readings of the last day, to add up the 5-hour windows of the last 24 hours.

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
/// Two `resets_at` this close are the same window (Claude Code rounds them its own way).
const SAME_RESET: u64 = 120_000;

/// One reading of the 5-hour and weekly windows.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sample {
    pub at: u64,
    pub five: Option<f32>,
    pub five_reset: Option<u64>,
    pub week: Option<f32>,
    pub week_reset: Option<u64>,
}

/// Claude Code's usual account only: the 24-hour figures are shown for that one.
fn history_file() -> PathBuf {
    kept_file("claude-usage-history", "json", None)
}

impl Usage {
    pub fn sample(&self) -> Sample {
        Sample {
            at: self.at,
            five: self.five().map(|w| w.pct),
            five_reset: self.five().and_then(|w| w.resets_at),
            week: self.week().map(|w| w.pct),
            week_reset: self.week().and_then(|w| w.resets_at),
        }
    }
}

fn near(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(b) < SAME_RESET,
        (None, None) => true,
        _ => false,
    }
}

/// Add a reading when it says something new, and forget what is too old to matter (more
/// than 30 hours, keeping one earlier reading as a starting point). True when `h` changed.
pub fn push_sample(h: &mut Vec<Sample>, s: Sample) -> bool {
    if s.five.is_none() && s.week.is_none() {
        return false;
    }
    if let Some(l) = h.last()
        && (s.at <= l.at
            || (l.five == s.five
                && l.week == s.week
                && near(l.five_reset, s.five_reset)
                && near(l.week_reset, s.week_reset)))
    {
        return false;
    }
    let cut = s.at.saturating_sub(30 * HOUR);
    h.push(s);
    let first_kept = h.iter().position(|x| x.at >= cut).unwrap_or(h.len());
    if first_kept > 1 {
        h.drain(..first_kept - 1);
    }
    true
}

/// The readings kept so far, oldest first.
pub fn history() -> Vec<Sample> {
    std::fs::read_to_string(history_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Keep this reading of the usual account in the history; returns the history with it.
pub fn record(u: &Usage) -> Vec<Sample> {
    let mut h = history();
    if push_sample(&mut h, u.sample()) {
        let _ = std::fs::create_dir_all(crate::store::data_dir());
        // Several Claude Code sessions run this at once: each through a temporary file of its own.
        let _ = crate::store::write_atomic(
            &history_file(),
            serde_json::to_string(&h).unwrap_or_default().as_bytes(),
        );
    }
    h
}

/// The 5-hour windows of the last 24 hours, added up (each one counted at its highest
/// reading). A window is counted when it was still running at some point of the last 24
/// hours. None without any reading of the 5-hour window.
pub fn day_total(h: &[Sample], now: u64) -> Option<f32> {
    let from = now.saturating_sub(DAY);
    // The window being read: highest figure, last figure, its reset, last reading.
    struct Win {
        max: f32,
        last: f32,
        reset: Option<u64>,
        at: u64,
    }
    let counts = |w: &Win| w.at >= from || w.reset.is_some_and(|r| r > from);
    let mut total = 0.0;
    let mut cur: Option<Win> = None;
    for s in h.iter().filter(|s| s.at <= now) {
        let Some(p) = s.five else { continue };
        let same = cur.as_ref().is_some_and(|w| match (w.reset, s.five_reset) {
            (Some(a), Some(b)) => a.abs_diff(b) < SAME_RESET,
            // Without a reset time: same window while the figure doesn't drop and less than 5 h went by.
            _ => p + 0.5 >= w.last && s.at - w.at < 5 * HOUR,
        });
        match cur.as_mut() {
            Some(w) if same => {
                w.max = w.max.max(p);
                w.last = p;
                w.at = s.at;
                w.reset = w.reset.or(s.five_reset);
            }
            _ => {
                if let Some(w) = cur.take().filter(counts) {
                    total += w.max;
                }
                cur = Some(Win {
                    max: p,
                    last: p,
                    reset: s.five_reset,
                    at: s.at,
                });
            }
        }
    }
    let w = cur?;
    if counts(&w) {
        total += w.max;
    }
    Some(total)
}

/// Without reset times, a drop of the weekly figure bigger than this (points) is a new week.
const WEEK_DROP: f32 = 5.0;

/// How much of the week went in the last 24 hours (percentage points of the week), and
/// over how long the readings go back (24 h at most). None without any weekly reading.
pub fn day_week_used(h: &[Sample], now: u64) -> Option<(f32, u64)> {
    let from = now.saturating_sub(DAY);
    let readings: Vec<&Sample> = h
        .iter()
        .filter(|s| s.week.is_some() && s.at <= now)
        .collect();
    // Starting point: the last reading before the 24 hours, or else the first one.
    let start = readings.iter().rposition(|s| s.at <= from).unwrap_or(0);
    let first = readings.get(start)?;
    // `high`: the highest figure of the week being read. Only what goes past it counts: the
    // two sources (status line, ~/.claude.json) take turns and one may be a little late,
    // so the figure dips and climbs back; counting each climb counted the same use twice.
    let (mut high, mut reset) = (first.week?, first.week_reset);
    let mut used = 0.0;
    for s in &readings[start + 1..] {
        let p = s.week?;
        let same = match (reset, s.week_reset) {
            (Some(a), Some(b)) => a.abs_diff(b) < SAME_RESET,
            // A reset time missing on one side: a new week drops the figure to a few
            // points; a dip of a point or two is a late reading of the same week.
            _ => p + WEEK_DROP >= high,
        };
        if same {
            used += (p - high).max(0.0);
            high = high.max(p);
        } else {
            // A new week: its figure so far is all new use.
            used += p;
            high = p;
        }
        reset = s.week_reset.or(if same { reset } else { None });
    }
    Some((used, now - first.at.max(from)))
}

/// The day's share of the subscription: what went from the week in the last 24 hours,
/// against a seventh of the week (100 % = on pace to use exactly the whole week).
pub fn daily_pct(week_used: f32) -> f32 {
    week_used * 7.0
}

/// One day's share of the week (in points of the week): a seventh.
pub const DAY_SHARE: f32 = 100.0 / 7.0;

/// The line under the week's bar: the points of the week used over the last 24 hours (or
/// since the first reading, `span`), next to a day's share. Before, it read « 105 % de la
/// part du jour », a percentage of a percentage hard to read; the figures themselves are
/// shown now. The flag: faster than a day's share, at which pace the week runs out early
/// (over a shorter span, compared with that span's share of a day).
pub fn day_pace_line(used: f32, span: u64) -> (String, bool) {
    let full = span >= 23 * HOUR;
    let share = if full {
        DAY_SHARE
    } else {
        DAY_SHARE * span as f32 / DAY as f32
    };
    let fast = used > share + 0.05;
    let when = if full {
        crate::tr!("Ces 24 h", "These 24 h").to_string()
    } else {
        crate::trf!("Depuis {}", "Last {}", left_text(span))
    };
    let pace = if fast {
        crate::tr!(
            " · plus vite que la part d'un jour",
            " · faster than a day's share"
        )
    } else {
        ""
    };
    let (used, day) = (crate::i18n::dec1(used), crate::i18n::dec1(DAY_SHARE));
    (
        crate::trf!(
            "{when} : {used} % de la semaine utilisés (part d'un jour : {day} %){pace}",
            "{when}: {used} % of the week used (a day's share: {day} %){pace}"
        ),
        fast,
    )
}

/// The reserve is near: one more turn, as big as the biggest so far (at least half a
/// point of the week), would reach `limit` (100 − reserve).
pub fn near_reserve(week: f32, limit: f32, turn: f32) -> bool {
    week + turn.max(0.5) >= limit
}

// ---------------------------------------------------------------- status line

fn settings_file(account: Option<&Account>) -> PathBuf {
    home(Agent::ClaudeCode, account).join("settings.json")
}

/// The data folder given to this Orchestra, when it isn't the default one.
fn given_data_dir() -> Option<String> {
    std::env::var("ORCHESTRA_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
}

/// The status line command: this program with `statusline`, and the data folder when it isn't
/// the default one (else the figures would be kept where this Orchestra never reads them).
fn our_command(exe: &std::path::Path) -> String {
    command_for(
        &exe.display().to_string(),
        given_data_dir().as_deref(),
        cfg!(windows),
    )
}

/// Windows: Claude Code runs the status line through Git Bash when it is installed, else
/// through PowerShell, so the command has to mean the same to both. These surround the
/// PowerShell script of a command that needs one.
const WIN_START: &str =
    "powershell -NoProfile -Command \"[Console]::OutputEncoding=[Text.Encoding]::UTF8; ";
/// The pipe makes PowerShell wait for `orchestra.exe` (a program without a console) and
/// pass on what it writes.
const WIN_END: &str = " statusline | Write-Output\"";
/// How that script gives the data folder (`$env:…` would be read by Git Bash first).
const WIN_DATA_DIR: &str = "Set-Item -LiteralPath Env:ORCHESTRA_DIR -Value ";

fn command_for(exe: &str, data_dir: Option<&str>, windows: bool) -> String {
    use crate::sessions::shell_quote;
    if !windows {
        let env = data_dir
            .map(|d| format!("ORCHESTRA_DIR={} ", shell_quote(d)))
            .unwrap_or_default();
        return format!("{env}{} statusline", shell_quote(exe));
    }
    // Forward slashes: Git Bash takes an unquoted backslash as an escape.
    let exe = exe.replace('\\', "/");
    let plain = exe
        .chars()
        .all(|c| c.is_alphanumeric() || "/:._-~".contains(c));
    if plain && data_dir.is_none() {
        // Read the same way by both shells, without starting another one.
        return format!("{exe} statusline");
    }
    let env = data_dir
        .map(|d| format!("{WIN_DATA_DIR}{}; ", win_word(&d.replace('\\', "/"))))
        .unwrap_or_default();
    format!("{WIN_START}{env}& {}{WIN_END}", win_word(&exe))
}

/// Characters that Git Bash or PowerShell would read inside the `"…"` around the script.
const WIN_SPECIAL: [char; 5] = ['$', '`', '\u{201c}', '\u{201d}', '\u{201e}'];

/// A PowerShell string inside the `"…"` of `WIN_START`: a single-quoted literal, the
/// characters of `WIN_SPECIAL` written by their number.
fn win_word(s: &str) -> String {
    let literal = crate::sessions::powershell_literal(s);
    if !s.contains(WIN_SPECIAL) {
        return literal;
    }
    let mut out = String::new();
    for c in literal.chars() {
        if WIN_SPECIAL.contains(&c) {
            out.push_str(&format!("'+[char]{}+'", c as u32));
        } else {
            out.push(c);
        }
    }
    format!("({out})")
}

/// Reads back a string written by `win_word` at the start of `s`: (the string, what follows).
fn read_win_word(s: &str) -> Option<(String, &str)> {
    let Some(inside) = s.strip_prefix('(') else {
        return read_powershell_literal(s);
    };
    let (mut out, mut rest) = read_powershell_literal(inside)?;
    while let Some(number) = rest.strip_prefix("+[char]") {
        let (n, after) = number.split_once('+')?;
        out.push(char::from_u32(n.parse().ok()?)?);
        let (more, after) = read_powershell_literal(after)?;
        out.push_str(&more);
        rest = after;
    }
    Some((out, rest.strip_prefix(')')?))
}

/// The reverse of `sessions::powershell_literal`, at the start of `s`.
fn read_powershell_literal(s: &str) -> Option<(String, &str)> {
    let is_quote = |c| matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}');
    let body = s.strip_prefix('\'')?;
    let mut chars = body.char_indices().peekable();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        if !is_quote(c) {
            out.push(c);
        } else if let Some(&(_, next)) = chars.peek()
            && is_quote(next)
        {
            // Doubled: one quote.
            out.push(next);
            chars.next();
        } else {
            return Some((out, &body[i + c.len_utf8()..]));
        }
    }
    None
}

/// A status line command running an Orchestra's `statusline`, in any of its forms.
fn is_ours(cmd: &str) -> bool {
    cmd.ends_with(" statusline") || (cmd.starts_with(WIN_START) && cmd.ends_with(WIN_END))
}

/// The words of a command as `shell_quote` writes them: plain words, or quoted with `'…'`
/// (a quote inside written `'\''`).
fn command_words(cmd: &str) -> Vec<String> {
    let mut words = vec![];
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if !quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// What a status line command of ours runs: its program and its data folder (None: the
/// default one). None when it isn't ours.
fn command_target(cmd: &str) -> Option<(PathBuf, Option<String>)> {
    if let Some(script) = cmd
        .strip_prefix(WIN_START)
        .and_then(|s| s.strip_suffix(WIN_END))
    {
        let (dir, script) = match script.strip_prefix(WIN_DATA_DIR) {
            Some(rest) => {
                let (dir, rest) = read_win_word(rest)?;
                (Some(dir), rest.strip_prefix("; ")?)
            }
            None => (None, script),
        };
        let (exe, rest) = read_win_word(script.strip_prefix("& ")?)?;
        return rest.is_empty().then(|| (PathBuf::from(exe), dir));
    }
    let mut w = command_words(cmd);
    if w.last().map(String::as_str) != Some("statusline") {
        return None;
    }
    w.pop();
    let dir = match w.first().and_then(|x| x.strip_prefix("ORCHESTRA_DIR=")) {
        Some(d) => {
            let d = d.to_string();
            w.remove(0);
            Some(d)
        }
        None => None,
    };
    (w.len() == 1).then(|| (PathBuf::from(&w[0]), dir))
}

/// Our status line is in place AND works: its program is still there (an Orchestra moved,
/// updated or built in a copy since deleted leaves a command that fails, and then no figure
/// ever comes: the sessions stop as unmeasured), and it keeps the figures in this Orchestra's
/// data folder.
pub fn tracking_works(account: Option<&Account>) -> bool {
    // On Windows, the data folder is written with forward slashes.
    let here = given_data_dir().map(|d| if cfg!(windows) { d.replace('\\', "/") } else { d });
    let command = status_command(account);
    !outdated_on_windows(&command, cfg!(windows))
        && command_target(&command).is_some_and(|(exe, dir)| exe.is_file() && dir == here)
}

/// Our status line is in place but its program is gone, or it is written the way Windows
/// can't always run it: nothing is measured any more. Put right by itself (not when it is
/// another Orchestra's that works: they would take turns).
pub fn tracking_broken(account: Option<&Account>) -> bool {
    let command = status_command(account);
    command_target(&command)
        .is_some_and(|(exe, _)| !exe.is_file() || outdated_on_windows(&command, cfg!(windows)))
}

/// The POSIX form Orchestra used to write on Windows too: PowerShell refuses it.
fn outdated_on_windows(cmd: &str, windows: bool) -> bool {
    windows && (cmd.starts_with('\'') || cmd.starts_with("ORCHESTRA_DIR="))
}

/// Claude Code's status line command, as its settings hold it.
fn status_command(account: Option<&Account>) -> String {
    std::fs::read_to_string(settings_file(account))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["statusLine"]["command"].as_str().map(String::from))
        .unwrap_or_default()
}

/// Our status line is the one Claude Code runs.
pub fn tracking_on(account: Option<&Account>) -> bool {
    is_ours(&status_command(account))
}

/// Make `orchestra statusline` Claude Code's status line on this account. The previous one
/// keeps running (ours calls it), and comes back with `stop_tracking`.
pub fn start_tracking(exe: &std::path::Path, account: Option<&Account>) -> Result<(), String> {
    let f = settings_file(account);
    let text = std::fs::read_to_string(&f).unwrap_or_default();
    let mut v: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text)
            .map_err(|e| format!("{} illisible ({e}), laissé tel quel", f.display()))?
    };
    let obj = v.as_object_mut().ok_or("format inattendu")?;
    let mine = our_command(exe);
    if let Some(prev) = obj.get("statusLine").and_then(|s| s["command"].as_str())
        && !is_ours(prev)
    {
        std::fs::create_dir_all(crate::store::data_dir()).map_err(|e| e.to_string())?;
        std::fs::write(previous_file(account), prev).map_err(|e| e.to_string())?;
    }
    obj.insert(
        "statusLine".into(),
        json!({ "type": "command", "command": mine, "padding": 0 }),
    );
    if !text.is_empty() {
        let bak = f.with_extension("json.bak");
        if !bak.exists() {
            let _ = std::fs::write(&bak, &text);
        }
    }
    // An added account whose folder is gone stays gone: an empty one would pass for it.
    if account.is_none() {
        std::fs::create_dir_all(home(Agent::ClaudeCode, None)).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        &f,
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
    )
    .map_err(|e| e.to_string())
}

/// Put the person's own status line back (or none). Only while Claude Code's status line is
/// still ours: one the person set since then stays.
pub fn stop_tracking(account: Option<&Account>) -> Result<(), String> {
    let f = settings_file(account);
    let Ok(text) = std::fs::read_to_string(&f) else {
        return Ok(());
    };
    let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let prev = std::fs::read_to_string(previous_file(account)).ok();
    if !restore_status_line(&mut v, prev.as_deref())? {
        return Ok(());
    }
    let _ = std::fs::remove_file(previous_file(account));
    std::fs::write(
        &f,
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
    )
    .map_err(|e| e.to_string())
}

/// The accounts added to Claude Code whose folder is there.
fn claude_accounts() -> Vec<Account> {
    crate::accounts::list()
        .into_iter()
        .filter(|a| a.agent == Agent::ClaudeCode && a.home.is_dir())
        .collect()
}

/// `start_tracking` on every account of Claude Code; the first problem met, once all were
/// tried.
pub fn start_tracking_all(exe: &Path) -> Result<(), String> {
    let mut done = start_tracking(exe, None);
    for a in claude_accounts() {
        done = done.and(start_tracking(exe, Some(&a)));
    }
    done
}

/// `stop_tracking` on every account of Claude Code, the same way.
pub fn stop_tracking_all() -> Result<(), String> {
    let mut done = stop_tracking(None);
    for a in claude_accounts() {
        done = done.and(stop_tracking(Some(&a)));
    }
    done
}

/// While the tracking is on: our status line put right where it is broken (an Orchestra that
/// is gone: moved, updated, or built in a deleted copy), and put on the added accounts that
/// have none yet. One the person chose for an added account stays.
pub fn keep_tracking(exe: &Path) -> Result<(), String> {
    let mut done = if tracking_broken(None) {
        start_tracking(exe, None)
    } else {
        Ok(())
    };
    for a in claude_accounts() {
        if status_command(Some(&a)).is_empty() || tracking_broken(Some(&a)) {
            done = done.and(start_tracking(exe, Some(&a)));
        }
    }
    done
}

/// In Claude Code's settings `v`: ours replaced by the person's previous status line, or
/// removed when there was none. False (and `v` untouched) when the status line isn't ours.
fn restore_status_line(v: &mut Value, prev: Option<&str>) -> Result<bool, String> {
    if !v["statusLine"]["command"].as_str().is_some_and(is_ours) {
        return Ok(false);
    }
    let obj = v.as_object_mut().ok_or("format inattendu")?;
    match prev.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            obj.insert(
                "statusLine".into(),
                json!({ "type": "command", "command": p }),
            );
        }
        None => {
            obj.remove("statusLine");
        }
    }
    Ok(true)
}

#[test]
fn a_status_line_of_ours_is_read_back() {
    // As written by our_command: quoted program, optional data folder.
    assert_eq!(
        command_target("'/Applications/Orchestra.app/Contents/MacOS/orchestra' statusline"),
        Some((PathBuf::from("/Applications/Orchestra.app/Contents/MacOS/orchestra"), None))
    );
    assert_eq!(
        command_target("ORCHESTRA_DIR='/tmp/my data' /usr/local/bin/orchestra statusline"),
        Some((PathBuf::from("/usr/local/bin/orchestra"), Some("/tmp/my data".into())))
    );
    // A quote inside a quoted path.
    let exe = PathBuf::from("/Users/a/l'app/orchestra");
    let cmd = format!("{} statusline", crate::sessions::shell_quote(&exe.display().to_string()));
    assert_eq!(command_target(&cmd), Some((exe, None)));
    // Not ours.
    assert_eq!(command_target("~/bin/ma-ligne.sh"), None);
    assert_eq!(command_target("statusline"), None);
    assert_eq!(command_target("a b statusline"), None);
    assert_eq!(command_target(""), None);
    // What our_command writes reads back to the same program.
    let me = std::env::current_exe().unwrap();
    assert_eq!(command_target(&our_command(&me)).map(|(p, _)| p), Some(me));
}

/// Windows: one command for Git Bash and PowerShell alike, with forward slashes, and read
/// back whatever the path holds.
#[test]
fn the_status_line_on_windows() {
    let plain = command_for(r"C:\Users\ana\AppData\Local\Orchestra\orchestra.exe", None, true);
    assert_eq!(plain, "C:/Users/ana/AppData/Local/Orchestra/orchestra.exe statusline");
    assert!(is_ours(&plain));
    let spaced = command_for(r"C:\Program Files\Orchestra\orchestra.exe", None, true);
    assert_eq!(
        spaced,
        "powershell -NoProfile -Command \"[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
         & 'C:/Program Files/Orchestra/orchestra.exe' statusline | Write-Output\""
    );
    for (exe, dir) in [
        (r"C:\Users\ana\orchestra.exe", None),
        (r"C:\Program Files (x86)\Orchestra\orchestra.exe", None),
        (r"C:\Users\Jean d'Arc\a$b `c “d” ’e\orchestra.exe", None),
        (r"C:\Users\ana\orchestra.exe", Some(r"D:\mes données")),
        (r"C:\Program Files\orchestra.exe", Some(r"\\serveur\partage\$perso; 'x'")),
    ] {
        let cmd = command_for(exe, dir, true);
        assert!(is_ours(&cmd), "{cmd}");
        assert_eq!(
            command_target(&cmd),
            Some((
                PathBuf::from(exe.replace('\\', "/")),
                dir.map(|d| d.replace('\\', "/"))
            )),
            "{cmd}"
        );
        // Nothing for either shell to expand or end early inside the outer quotes.
        if let Some(script) = cmd.strip_prefix("powershell -NoProfile -Command \"") {
            let script = script.strip_suffix('"').unwrap();
            assert!(!script.contains(['"', '\\']) && !script.contains(WIN_SPECIAL), "{cmd}");
        } else {
            assert!(!cmd.contains(['\\', '\'', '"']), "{cmd}");
        }
        assert!(!outdated_on_windows(&cmd, true), "{cmd}");
    }
    // The form written before is rewritten, on Windows only; it is still seen as ours.
    let old = r"'C:\Program Files\Orchestra\orchestra.exe' statusline";
    assert!(is_ours(old) && outdated_on_windows(old, true));
    assert!(!outdated_on_windows(old, false));
    assert!(!is_ours("powershell -NoProfile -File C:/Users/ana/ligne.ps1"));
    // Elsewhere: a POSIX command, as before.
    assert_eq!(
        command_for("/Applications/Mon Orchestra/orchestra", Some("/tmp/a b"), false),
        "ORCHESTRA_DIR='/tmp/a b' '/Applications/Mon Orchestra/orchestra' statusline"
    );
}

#[test]
fn only_our_status_line_is_given_back() {
    let ours = || json!({ "model": "x", "statusLine": { "type": "command", "command": "'/Applications/Orchestra.app/Contents/MacOS/orchestra' statusline" } });
    // Ours, with the person's previous one: it comes back.
    let mut v = ours();
    assert!(restore_status_line(&mut v, Some("~/bin/ma-ligne.sh\n")).unwrap());
    assert_eq!(v["statusLine"]["command"], "~/bin/ma-ligne.sh");
    assert_eq!(v["model"], "x");
    // Ours, none before: removed.
    let mut v = ours();
    assert!(restore_status_line(&mut v, None).unwrap());
    assert!(v.get("statusLine").is_none());
    // One the person set since: left as it is.
    let mut v = json!({ "statusLine": { "type": "command", "command": "~/bin/autre.sh" } });
    assert!(!restore_status_line(&mut v, Some("~/bin/ma-ligne.sh")).unwrap());
    assert_eq!(v["statusLine"]["command"], "~/bin/autre.sh");
}

// The person's own status line runs the way Claude Code would run it without us (as read in
// Claude Code 2.1.333): `sh -c`; on Windows Git Bash when it finds it, else PowerShell.

/// Where Claude Code looks for Git Bash on Windows, in its order: `CLAUDE_CODE_GIT_BASH_PATH`
/// (`wanted`) when it is a bash or sh that exists, the usual installs, then the one next to
/// the `git` of the PATH (`<Git>/cmd/git.exe` gives `<Git>/bin/bash.exe`). Never a `bash` of
/// the PATH: on Windows it may be WSL's.
fn git_bash(wanted: Option<PathBuf>, git: Option<PathBuf>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let wanted = wanted.filter(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        matches!(name.as_deref(), Some("bash.exe" | "sh.exe" | "bash" | "sh")) && p.is_absolute() && exists(p)
    });
    wanted.or_else(|| {
        [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files (x86)\Git\bin\bash.exe"]
            .into_iter()
            .map(PathBuf::from)
            .chain(git.and_then(|g| Some(g.parent()?.parent()?.join("bin").join("bash.exe"))))
            .find(|p| exists(p))
    })
}

/// With Git Bash, Claude Code puts `bash` before a command whose program is a `.sh` script.
fn for_git_bash(cmd: &str) -> String {
    let mut program = String::new();
    let mut chars = cmd.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' => program.extend(chars.by_ref().take_while(|x| *x != c)),
            '\\' => program.push(chars.next().unwrap_or(c)),
            c if c.is_whitespace() => break,
            c => program.push(c),
        }
    }
    if program.ends_with(".sh") {
        format!("bash {cmd}")
    } else {
        cmd.to_string()
    }
}

/// The program and arguments that run the person's status line `cmd` on this computer.
fn previous_shell(cmd: &str) -> (PathBuf, Vec<String>) {
    if !cfg!(windows) {
        return ("sh".into(), vec!["-c".into(), cmd.into()]);
    }
    let path = std::env::var("PATH").unwrap_or_default();
    let bash = git_bash(
        std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from),
        crate::sync::which("git", &path),
        |p| p.is_file(),
    );
    if let Some(bash) = bash {
        return (bash, vec!["-c".into(), for_git_bash(cmd)]);
    }
    let powershell = crate::sync::which("pwsh", &path).unwrap_or_else(|| "powershell".into());
    let args = ["-NoProfile", "-NonInteractive", "-Command", cmd];
    (powershell, args.map(String::from).to_vec())
}

#[test]
fn git_bash_is_found_as_claude_code_finds_it() {
    // Absolute on this computer: on Windows a path needs a drive letter to be absolute.
    let abs = |rest: &str| PathBuf::from(if cfg!(windows) { format!("D:{rest}") } else { rest.to_string() });
    let usual = PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
    let wanted = abs("/outils/Git/bin/Bash.exe");
    let git = abs("/d/Git/cmd/git.exe");
    let beside = abs("/d/Git/bin/bash.exe");
    let all = [usual.clone(), wanted.clone(), beside.clone()];
    let there = |p: &Path| all.iter().any(|x| x == p);
    // The one asked for, then the usual install, then the one next to git.
    assert_eq!(git_bash(Some(wanted.clone()), Some(git.clone()), there), Some(wanted));
    assert_eq!(git_bash(None, Some(git.clone()), there), Some(usual));
    assert_eq!(git_bash(None, Some(git.clone()), |p| p == beside), Some(beside.clone()));
    // Asked for but missing, relative or not a shell: looked for as if nothing was asked.
    for wrong in [abs("/nulle/part/bash.exe"), "bash.exe".into(), abs("/outils/Git/git-bash.exe")] {
        let found = git_bash(Some(wrong.clone()), Some(git.clone()), |p| p == beside || !p.is_absolute());
        assert_ne!(found, Some(wrong.clone()), "{}", wrong.display());
    }
    assert_eq!(git_bash(None, Some(git), |_| false), None);
    assert_eq!(git_bash(None, None, |_| false), None);
}

#[test]
fn a_status_line_script_is_given_to_bash() {
    for script in ["~/.claude/ligne.sh", "\"C:/Mes outils/ligne.sh\" --court", r"/c/Mes\ outils/ligne.sh"] {
        assert_eq!(for_git_bash(script), format!("bash {script}"));
    }
    for other in ["bash ~/ligne.sh", "node ligne.js", "jq -r .model.id", "cat notes.sh", ""] {
        assert_eq!(for_git_bash(other), other);
    }
}

/// The shell picked on this computer runs a command (on the Windows CI, Git Bash).
#[test]
fn the_previous_status_line_runs() {
    let (program, args) = previous_shell("echo ancienne ligne");
    let out = crate::proc::command(program).args(args).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("ancienne"));
}

/// Windows without Git Bash: the real `orchestra.exe` started by PowerShell alone, in both
/// forms of the command, gets the JSON on its input, keeps the figures and shows its line.
/// Ignored by default: it needs the program (`cargo build` first); the Windows CI runs it.
#[test]
#[ignore = "Windows only, after `cargo build`"]
fn the_status_line_runs_with_powershell_alone() {
    if !cfg!(windows) {
        return;
    }
    // This test runs from somewhere under target/<profile>/ (deps/, or with Cargo's newer
    // layout build/orchestra/<hash>/out/): the program is in the nearest folder up holding it.
    let here = std::env::current_exe().unwrap();
    let built = here
        .ancestors()
        .skip(1)
        .map(|d| d.join("orchestra.exe"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no orchestra.exe above {}: run `cargo build` first", here.display()));
    let root = std::env::temp_dir().join(format!("orchestra-statusline-{}", std::process::id()));
    let input = json!({
        "model": { "display_name": "Modèle d'essai" },
        "rate_limits": { "five_hour": { "used_percentage": 23.4 } }
    })
    .to_string();
    // A plain path (run as it is), then one that needs the PowerShell script and gives the
    // data folder.
    for (folder, scripted) in [("simple", false), ("avec espace l'é", true)] {
        let dir = root.join(folder);
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let exe = dir.join("orchestra.exe");
        std::fs::copy(&built, &exe).unwrap();
        let data_text = data.display().to_string();
        let cmd = command_for(
            &exe.display().to_string(),
            scripted.then_some(data_text.as_str()),
            true,
        );
        assert_eq!(cmd.starts_with(WIN_START), scripted, "{cmd}");
        let mut powershell = crate::proc::command("powershell");
        powershell
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        // The plain command inherits the data folder; the script must set it by itself.
        if scripted {
            powershell.env_remove("ORCHESTRA_DIR");
        } else {
            powershell.env("ORCHESTRA_DIR", &data);
        }
        let mut child = powershell.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let shown = String::from_utf8_lossy(&out.stdout);
        let errors = String::from_utf8_lossy(&out.stderr);
        println!("{cmd}\n  output: {shown:?}\n  errors: {errors:?}");
        assert!(out.status.success(), "{cmd}: {errors}");
        assert!(shown.contains("Modèle d'essai · 5 h 23 %"), "{cmd}: {shown:?} {errors}");
        let kept = std::fs::read_to_string(data.join("claude-usage.json"))
            .unwrap_or_else(|e| panic!("{cmd}: nothing kept ({e}) {errors}"));
        let kept: Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["rate_limits"]["five_hour"]["used_percentage"], 23.4);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// `orchestra statusline`: called by Claude Code with its JSON on stdin.
pub fn statusline_main() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let v: Value = serde_json::from_str(&input).unwrap_or(Value::Null);
    // Claude Code hands down the folder it works in: its account's. When the list of accounts
    // can't be read, nothing is kept rather than figures under the wrong account.
    let account = crate::accounts::inherited(Agent::ClaudeCode);
    if let Ok(account) = &account
        && v.get("rate_limits").is_some_and(|r| r.is_object())
    {
        let account = account.as_ref();
        // The real time: a session's start is stamped on it too (`orch_ui::session_start`).
        let at = crate::model::wall_ms();
        let out = json!({ "rate_limits": v["rate_limits"], "at": at });
        let _ = std::fs::create_dir_all(crate::store::data_dir());
        let _ = crate::store::write_atomic(&captured_file(account), out.to_string().as_bytes());
        // The 24-hour figures need every reading, Orchestra open or not.
        let windows = from_rate_limits(&v["rate_limits"]);
        if !windows.is_empty() && account.is_none() {
            record(&Usage { windows, at });
        }
    }
    // The person's own status line, unchanged.
    if let Ok(account) = &account
        && let Ok(prev) = std::fs::read_to_string(previous_file(account.as_ref()))
        && !prev.trim().is_empty()
    {
        let (shell, args) = previous_shell(prev.trim());
        if let Ok(mut child) = crate::proc::command(shell)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::inherit())
            .spawn()
        {
            if let Some(mut i) = child.stdin.take() {
                let _ = i.write_all(input.as_bytes());
            }
            let _ = child.wait();
            return;
        }
    }
    // Ours: model, then the windows.
    let mut parts = vec![];
    if let Some(m) = v["model"]["display_name"].as_str() {
        parts.push(m.to_string());
    }
    for w in from_rate_limits(&v["rate_limits"]) {
        let short = if w.label.starts_with("Session") {
            "5 h".to_string()
        } else {
            w.label.to_lowercase()
        };
        parts.push(format!("{short} {:.0} %", w.pct));
    }
    println!("{}", parts.join(" · "));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limits_and_cache() {
        let w = from_rate_limits(
            &json!({"seven_day": {"used_percentage": 41.2, "resets_at": 1738857600}, "five_hour": {"used_percentage": 23.5, "resets_at": 1738425600}}),
        );
        assert_eq!(w[0].label, "Session (5 h)");
        assert_eq!(w[0].resets_at, Some(1738425600000));
        assert_eq!(w[1].pct, 41.2);
        let c = from_cache(
            &json!({"utilization": {"five_hour": {"utilization": 0.3, "resets_at": "2026-11-18T15:00:00Z"}, "limits": [{"display_name": "Fable", "utilization": 0.57}]}}),
        );
        assert_eq!(c.len(), 2);
        assert!((c[0].pct - 30.0).abs() < 0.01);
        assert_eq!(c[1].label, "Semaine (Fable)");
        let p = from_cache(&json!({"five_hour": {"utilization": 23.0}}));
        assert_eq!(p[0].pct, 23.0);
    }

    /// The sessions' figures (their share, the global limit, the 5-hour tile) all come from
    /// `five()`: Claude Code's `five_hour` window, from either source, never the week nor a
    /// per-model limit, whatever the order they arrive in.
    #[test]
    fn the_sessions_count_on_the_five_hour_window() {
        let rl = from_rate_limits(&json!({
            "seven_day_opus": {"used_percentage": 12.0},
            "seven_day": {"used_percentage": 41.0},
            "five_hour": {"used_percentage": 75.0, "resets_at": 1738425600}
        }));
        let cache = from_cache(&json!({"utilization": {
            "seven_day": {"utilization": 0.41},
            "five_hour": {"utilization": 0.75, "resets_at": "2026-11-18T15:00:00Z"},
            "limits": [{"display_name": "Opus", "utilization": 0.12}]
        }}));
        for windows in [rl, cache] {
            let u = Usage { windows, at: 0 };
            assert!((u.five().unwrap().pct - 75.0).abs() < 0.01);
            assert!(u.five().unwrap().resets_at.is_some());
            assert!((u.week().unwrap().pct - 41.0).abs() < 0.01);
            // The 5-hour window comes first: the sidebar tile shows it on its first line.
            assert_eq!(u.windows[0].label, "Session (5 h)");
        }
    }

    #[test]
    fn time_left_before_reset() {
        assert_eq!(until(1_000, 2_000), None);
        assert_eq!(until(5_000, 2_000), Some(3_000));
        assert_eq!(left_text(30_000), "< 1 min");
        assert_eq!(left_text(12 * 60_000), "12 min");
        assert_eq!(left_text((2 * 60 + 4) * 60_000), "2 h 04");
        assert!(left_text((3 * 24 * 60 + 5 * 60) * 60_000).starts_with('3'));
        let u = Usage {
            windows: from_rate_limits(
                &json!({"seven_day": {"used_percentage": 41.0}, "five_hour": {"used_percentage": 23.0}}),
            ),
            at: 0,
        };
        assert_eq!(u.five().unwrap().pct, 23.0);
        assert_eq!(u.week().unwrap().pct, 41.0);
    }

    fn s(at_h: u64, five: f32, reset_h: Option<u64>) -> Sample {
        Sample {
            at: at_h * HOUR,
            five: Some(five),
            five_reset: reset_h.map(|r| r * HOUR),
            week: None,
            week_reset: None,
        }
    }

    #[test]
    fn history_kept_short_and_without_repeats() {
        let mut h = vec![];
        assert!(push_sample(&mut h, s(1, 10.0, Some(5))));
        assert!(!push_sample(&mut h, s(2, 10.0, Some(5))), "same figures");
        assert!(
            !push_sample(
                &mut h,
                Sample {
                    at: 3 * HOUR,
                    ..Default::default()
                }
            ),
            "nothing in it"
        );
        assert!(push_sample(&mut h, s(3, 20.0, Some(5))));
        for i in 4..40 {
            push_sample(&mut h, s(i, i as f32, Some(i + 4)));
        }
        // 30 hours kept, plus one reading before as a starting point.
        assert!(h[0].at < 9 * HOUR && h[1].at >= 9 * HOUR);
    }

    #[test]
    fn five_hour_windows_added_over_a_day() {
        let now = 40 * HOUR;
        // Window ended 30 h ago (too old), one that ended 18 h after its start before now - 24 h
        // but was still running then, two inside the day.
        let h = vec![
            s(8, 50.0, Some(10)),
            s(14, 30.0, Some(17)),
            s(16, 40.0, Some(17)),
            s(25, 20.0, Some(29)),
            s(28, 35.0, Some(29)),
            s(36, 10.0, Some(40)),
        ];
        assert_eq!(day_total(&h, now), Some(40.0 + 35.0 + 10.0));
        // Without reset times: a drop starts a new window.
        let h = vec![
            s(30, 10.0, None),
            s(31, 25.0, None),
            s(33, 5.0, None),
            s(34, 15.0, None),
        ];
        assert_eq!(day_total(&h, now), Some(25.0 + 15.0));
        assert_eq!(day_total(&[], now), None);
    }

    #[test]
    fn codex_limits_are_read_from_its_session() {
        use crate::auto::Agent;
        let text = concat!(
            r#"{"timestamp":"2026-11-21T10:00:00.000Z","type":"session_meta","payload":{"cwd":"/x"}}"#, "\n",
            r#"{"timestamp":"2026-11-21T10:01:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10.0,"window_minutes":300,"resets_at":1795000000},"secondary":{"used_percent":3.0,"window_minutes":10080,"resets_at":1795500000}}}}"#, "\n",
            r#"{"timestamp":"2026-11-21T10:02:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"secondary":{"used_percent":4.5,"window_minutes":10080,"resets_in_seconds":3600},"primary":{"used_percent":12.5,"window_minutes":300,"resets_in_seconds":60}}}}"#, "\n",
            r#"{"timestamp":"2026-11-21T10:03:00.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"rate_limits ?"}]}}"#, "\n",
        );
        let u = codex_usage(text, 0).unwrap();
        // The last figures, in the same windows and order as Claude Code's.
        let at = crate::sessions::parse_iso_ms("2026-11-21T10:02:00.000Z").unwrap();
        assert_eq!(u.at, at);
        assert_eq!(u.five().unwrap().pct, 12.5);
        assert_eq!(u.five().unwrap().resets_at, Some(at + 60_000));
        assert_eq!(u.week().unwrap().pct, 4.5);
        assert_eq!(u.windows[0].label, "Session (5 h)");
        // An older record with times in seconds since epoch.
        let first = text.lines().nth(1).unwrap();
        let u = codex_usage(first, 0).unwrap();
        assert_eq!(u.five().unwrap().resets_at, Some(1_795_000_000_000));
        // The free plan (real record): one monthly window, which measures the session.
        let free = r#"{"payload":{"rate_limits":{"limit_id":"codex","primary":{"used_percent":2.0,"window_minutes":43200,"resets_at":1797943155},"secondary":null}}}"#;
        let u = codex_usage(free, 0).unwrap();
        assert_eq!(u.measured().unwrap().label, MONTH);
        assert_eq!(u.measured().unwrap().pct, 2.0);
        // Nothing to read: no figures, never a made-up 0 %.
        assert!(codex_usage("", 0).is_none());
        assert!(codex_usage(r#"{"payload":{"rate_limits":null}}"#, 0).is_none());
        assert!(codex_usage(r#"{"payload":{"rate_limits":{"primary":{}}}}"#, 0).is_none());
        assert!(reports_usage(Agent::ClaudeCode) && reports_usage(Agent::Codex));
        assert!(reports_usage(Agent::Vibe) && !reports_usage(Agent::Antigravity));
        assert!(read_for(Agent::Antigravity, None).is_none());
        // Every agent either has its figures read or says why not, never both.
        for a in Agent::ALL {
            assert_eq!(unreadable_reason(a).is_none(), reports_usage(a), "{a:?}");
        }
    }

    /// Each account's figures come from its own files: one with none has no figure, never the
    /// usual account's nor another's.
    #[test]
    fn each_account_has_its_own_figures() {
        crate::store::test_data_dir();
        let account = |agent| {
            let id = crate::model::new_id();
            let home = std::env::temp_dir().join(format!("orch-usage-{id}"));
            std::fs::create_dir_all(&home).unwrap();
            Account { id, agent, name: "travail".into(), home }
        };
        let five = |u: Option<Usage>| u.and_then(|u| u.measured().map(|w| w.pct));
        let (a, b) = (account(Agent::ClaudeCode), account(Agent::ClaudeCode));
        assert_ne!(captured_file(Some(&a)), captured_file(Some(&b)));
        assert_ne!(captured_file(Some(&a)), captured_file(None));
        let limits = json!({"at": 1, "rate_limits": {"five_hour": {"used_percentage": 12.0}}});
        crate::store::write_atomic(&captured_file(Some(&a)), limits.to_string().as_bytes()).unwrap();
        assert_eq!(five(read_for(Agent::ClaudeCode, Some(&a))), Some(12.0));
        assert_eq!(read_for(Agent::ClaudeCode, Some(&b)), None);
        // What Claude Code caches is in the account's folder too.
        let cache = json!({"cachedUsageUtilization": {"five_hour": {"utilization": 34.0}}});
        std::fs::write(b.home.join(".claude.json"), cache.to_string()).unwrap();
        assert_eq!(five(read_for(Agent::ClaudeCode, Some(&b))), Some(34.0));

        let (c, d) = (account(Agent::Codex), account(Agent::Codex));
        let day = c.home.join("sessions/2026/12/12");
        std::fs::create_dir_all(&day).unwrap();
        let line = json!({"payload": {"rate_limits": {"primary": {"used_percent": 56.0, "window_minutes": 300}}}});
        std::fs::write(day.join("rollout-x.jsonl"), line.to_string()).unwrap();
        assert_eq!(five(read_for(Agent::Codex, Some(&c))), Some(56.0));
        assert_eq!(read_for(Agent::Codex, Some(&d)), None);

        let (e, f) = (account(Agent::Vibe), account(Agent::Vibe));
        let budget = json!({"at": crate::model::now_ms(), "budget": {"vibe_budget": {
            "usage_percentage": 78.0, "initial_budget": 5.0}}});
        crate::store::write_atomic(&vibe_budget_file(Some(&e)), budget.to_string().as_bytes()).unwrap();
        assert_eq!(five(read_for(Agent::Vibe, Some(&e))), Some(78.0));
        assert_eq!(read_for(Agent::Vibe, Some(&f)), None);
        // Without a key of its own, an account's budget is never asked with the usual one's.
        assert!(vibe_api_key(Some(&f)).is_err());

        let kept = [captured_file(Some(&a)), vibe_budget_file(Some(&e))];
        for file in kept {
            let _ = std::fs::remove_file(file);
        }
        for x in [a, b, c, d, e, f] {
            let _ = std::fs::remove_dir_all(x.home);
        }
    }

    /// The status line goes in the account's own settings, and gives them back as they were.
    #[test]
    fn an_account_is_followed_in_its_own_settings() {
        crate::store::test_data_dir();
        let id = crate::model::new_id();
        let home = std::env::temp_dir().join(format!("orch-tracking-{id}"));
        let a = Account { id, agent: Agent::ClaudeCode, name: "travail".into(), home };
        let exe = std::env::current_exe().unwrap();
        // Its folder is gone: it isn't made again, it would pass for the account.
        assert!(start_tracking(&exe, Some(&a)).is_err() && !a.home.exists());
        std::fs::create_dir_all(&a.home).unwrap();
        let settings = a.home.join("settings.json");
        std::fs::write(&settings, r#"{"statusLine": {"command": "~/ma-ligne.sh"}}"#).unwrap();
        start_tracking(&exe, Some(&a)).unwrap();
        assert!(tracking_on(Some(&a)) && !tracking_broken(Some(&a)));
        stop_tracking(Some(&a)).unwrap();
        assert_eq!(status_command(Some(&a)), "~/ma-ligne.sh");
        let _ = std::fs::remove_dir_all(&a.home);
    }

    #[test]
    fn vibe_plan_and_tokens() {
        // The plan, deep in an experiment cache (as Vibe writes it): a Le Chat plan, not an API key.
        let cache = json!({"k": {"payload": {"attributes": {
            "organizationKind": "S", "planType": "chat", "planName": "FREE"}, "user_plan": "Free"}}});
        assert_eq!(vibe_plan_in(&cache).as_deref(), Some("Le Chat Free"));
        let pro = json!([{"planType": "chat", "planName": "PRO"}]);
        assert_eq!(vibe_plan_in(&pro).as_deref(), Some("Le Chat Pro"));
        assert_eq!(vibe_plan_in(&json!({"user_plan": "Free"})), None);
        // A session's state: its last activity and its tokens.
        let state = json!({"format": "harness.public-session-state/v1", "session": {
            "contextUsage": {"totalTokens": 8083},
            "createdAt": 1_795_247_598_002u64, "id": "93786cc5",
            "tokenUsage": {"cachedInputTokens": 1408, "inputTokens": 7987, "outputTokens": 96, "totalTokens": 8083},
            "updatedAt": 1_795_247_602_916u64}});
        assert_eq!(vibe_session_tokens(&state), Some((1_795_247_602_916, 8083)));
        let no_total = json!({"tokenUsage": {"inputTokens": 10, "outputTokens": 5}, "updatedAt": 7});
        assert_eq!(vibe_session_tokens(&no_total), Some((7, 15)));
        // A session that hasn't answered yet: 0 tokens, still a session.
        assert_eq!(vibe_session_tokens(&json!({"tokenUsage": null, "updatedAt": 3})), Some((3, 0)));
        // Totals: today, this week, and too old to count.
        let now = 30 * 24 * HOUR;
        let u = vibe_totals(
            Some("Le Chat Free".into()),
            &[(now - HOUR, 1000), (now - 3 * 24 * HOUR, 500), (now - 8 * 24 * HOUR, 9999)],
            now,
        );
        assert_eq!((u.tokens_day, u.tokens_week, u.at), (1000, 1500, now - HOUR));
        assert_eq!(vibe_totals(None, &[], now), VibeUse::default());
    }

    #[test]
    fn copilot_quota_is_a_monthly_window_that_measures_sessions() {
        // September 2026, before the reset of the answer below.
        let now = 1_790_000_000_000;
        let answer = json!({"quota_snapshots": {"premium_interactions": {"percent_remaining": 99.7,
            "unlimited": false, "entitlement": 200}}, "quota_reset_date_utc": "2027-01-01T00:00:00.000Z"});
        let u = copilot_quota_usage(&answer, now).unwrap();
        assert_eq!(u.windows.len(), 1);
        assert_eq!(u.windows[0].label, MONTH);
        assert!((u.windows[0].pct - 0.3).abs() < 0.01);
        assert!(u.windows[0].resets_at.is_some());
        assert_eq!(u.measured().unwrap().label, MONTH);
        // Unlimited, or nothing readable: no figure.
        let unlimited = json!({"quota_snapshots": {"premium_interactions": {"percent_remaining": 100.0, "unlimited": true}}});
        assert!(copilot_quota_usage(&unlimited, now).is_none());
        assert!(copilot_quota_usage(&json!({}), now).is_none());
        let kept = json!({"at": now, "quota": unlimited});
        assert!(
            copilot_quota_state_of(&kept, now)
                .1
                .unwrap()
                .contains("illimit")
                || crate::i18n::en()
        );
        let kept = json!({"at": now, "quota": answer});
        // The reset of 2027 is after `now`: the window stays.
        assert!(copilot_quota_state_of(&kept, now).0.is_some());
        let refused = json!({"at": now, "error": copilot_quota_status_problem(401)});
        assert!(copilot_quota_state_of(&refused, now).1.is_some());
        // A passing failure keeps fresh figures; a refusal replaces them.
        let blip = json!({"at": now + 1, "error": "x"});
        assert!(copilot_quota_merge(&kept, blip, now + 1)["quota"].is_object());
        let gone = json!({"at": now + 1, "error": "x", "lasting": true});
        assert!(copilot_quota_merge(&kept, gone, now + 1)["error"].is_string());
    }

    #[test]
    fn vibe_budget_is_a_monthly_window_that_measures_sessions() {
        let now = 1_795_000_000_000u64;
        // Mistral's answer, as `vibe/app_server/_billing.py` reads it.
        let answer = json!({"vibe_budget": {"usage_percentage": 37.5, "initial_budget": 5.0,
            "reset_at": "2026-12-01T00:00:00Z", "payg_enabled": false}, "other": 1});
        let u = vibe_budget_usage(&answer, now).unwrap();
        assert_eq!(u.windows.len(), 1);
        let w = u.measured().unwrap();
        assert_eq!((w.label.as_str(), w.pct), (MONTH, 37.5));
        assert_eq!(w.resets_at, crate::sessions::parse_iso_ms("2026-12-01T00:00:00Z"));
        assert!(u.five().is_none() && u.week().is_none());
        // A 5-hour window, when there is one, stays the one sessions are measured on.
        let both = Usage {
            windows: vec![
                Window { label: MONTH.into(), pct: 1.0, resets_at: None },
                Window { label: "Session (5 h)".into(), pct: 2.0, resets_at: None },
            ],
            at: now,
        };
        assert_eq!(both.measured().unwrap().pct, 2.0);
        // No budget on the account (Vibe shows none either): no figures, never a made-up 0 %.
        assert!(vibe_budget_usage(&json!({"vibe_budget": null}), now).is_none());
        assert!(vibe_budget_usage(&json!({"vibe_budget": {"usage_percentage": 0.0, "initial_budget": 0.0}}), now).is_none());
        assert!(vibe_budget_usage(&json!({}), now).is_none());
        // Over 100 or below 0 is clamped.
        let over = json!({"vibe_budget": {"usage_percentage": 130.0, "initial_budget": 1.0}});
        assert_eq!(vibe_budget_usage(&over, now).unwrap().windows[0].pct, 100.0);

        // What was kept: fresh figures, too old ones (dropped), a failure (its reason).
        let kept = json!({"at": now - 60_000, "budget": answer});
        let (u, why) = vibe_budget_state_of(&kept, now);
        assert_eq!(u.unwrap().windows[0].pct, 37.5);
        assert!(why.is_none());
        let old = json!({"at": now - VIBE_BUDGET_STALE_MS - 1, "budget": kept["budget"].clone()});
        assert_eq!(vibe_budget_state_of(&old, now), (None, None));
        let failed = json!({"at": now, "error": vibe_budget_status_problem(403)});
        let (u, why) = vibe_budget_state_of(&failed, now);
        assert!(u.is_none() && why.unwrap().contains("see_org_inference_usage"));
        let none = json!({"at": now, "budget": {"vibe_budget": null}});
        assert!(vibe_budget_state_of(&none, now).1.is_some());
        // Past its reset: the month started again, the figure is stale.
        let reset = json!({"at": now, "budget": {"vibe_budget": {"usage_percentage": 90.0,
            "initial_budget": 5.0, "reset_at": "2020-01-01T00:00:00Z"}}});
        assert_eq!(vibe_budget_state_of(&reset, now), (None, None));
        assert_eq!(vibe_budget_state_of(&Value::Null, now), (None, None));
        assert!(vibe_budget_status_problem(401).contains("vibe"));

        // A passing failure keeps fresh figures (no flicker to « not read »), with the try's time.
        let blip = json!({"at": now, "error": "Mistral a répondu 502."});
        let merged = vibe_budget_merge(&kept, blip.clone(), now);
        assert_eq!(vibe_budget_state_of(&merged, now).0.unwrap().windows[0].pct, 37.5);
        assert_eq!(merged["tried"].as_u64(), Some(now));
        // … but not figures too old to measure anything, nor before any figure.
        assert!(vibe_budget_merge(&old, blip.clone(), now)["error"].is_string());
        assert!(vibe_budget_merge(&Value::Null, blip, now)["error"].is_string());
        // A refusal is said at once, and the mark doesn't stay in the file.
        let refused = json!({"at": now, "error": vibe_budget_status_problem(401), "lasting": true});
        let merged = vibe_budget_merge(&kept, refused, now);
        assert!(merged["error"].is_string() && merged.get("lasting").is_none());
        // A new answer replaces the old one.
        let fresh = json!({"at": now, "budget": kept["budget"].clone()});
        assert_eq!(vibe_budget_merge(&kept, fresh.clone(), now), fresh);
    }

    #[test]
    fn vibe_key_in_its_dotenv() {
        assert_eq!(dotenv_key("A=1\nMISTRAL_API_KEY=abc\n").as_deref(), Some("abc"));
        assert_eq!(dotenv_key("export MISTRAL_API_KEY = \"x y\"").as_deref(), Some("x y"));
        assert_eq!(dotenv_key("MISTRAL_API_KEY='k'").as_deref(), Some("k"));
        assert_eq!(dotenv_key("MISTRAL_API_KEY=\nOTHER=1"), None);
        assert_eq!(dotenv_key("MISTRAL_API_KEY_OLD=1"), None);
    }

    #[test]
    fn week_used_over_a_day() {
        let w = |at_h: u64, pct: f32, reset_h: u64| Sample {
            at: at_h * HOUR,
            week: Some(pct),
            week_reset: Some(reset_h * HOUR),
            ..Default::default()
        };
        let now = 40 * HOUR;
        // 30 % before the day, 34 % then 36 %: 6 points over a full day.
        let (used, span) = day_week_used(
            &[
                w(10, 28.0, 100),
                w(15, 30.0, 100),
                w(20, 34.0, 100),
                w(39, 36.0, 100),
            ],
            now,
        )
        .unwrap();
        assert!((used - 6.0).abs() < 0.01);
        assert_eq!(span, 24 * HOUR);
        assert!((daily_pct(used) - 42.0).abs() < 0.01);
        // The week starts again: what came before the reset, then the new figure.
        let (used, span) =
            day_week_used(&[w(30, 90.0, 32), w(31, 95.0, 32), w(35, 3.0, 200)], now).unwrap();
        assert!((used - 8.0).abs() < 0.01);
        assert_eq!(span, 10 * HOUR);
        assert_eq!(day_week_used(&[], now), None);
        // Two sources taking turns (the status line, live, and ~/.claude.json, a little
        // late): the figure goes 40, 39.5, 40.2, 39.8, 41. Only the week's real rise, 1
        // point, counts; the dips and the climbs back over them don't.
        let noisy = [
            w(20, 40.0, 100),
            w(21, 39.5, 100),
            w(22, 40.2, 100),
            w(23, 39.8, 100),
            w(24, 41.0, 100),
        ];
        let (used, _) = day_week_used(&noisy, now).unwrap();
        assert!((used - 1.0).abs() < 0.01, "{used}");
        // The late source without a reset time: a dip of a point or two is still the same
        // week, not a new one whose whole figure would count.
        let bare = |at_h: u64, pct: f32| Sample {
            at: at_h * HOUR,
            week: Some(pct),
            ..Default::default()
        };
        let (used, _) =
            day_week_used(&[w(20, 40.0, 100), bare(21, 38.5), w(22, 41.0, 100)], now).unwrap();
        assert!((used - 1.0).abs() < 0.01, "{used}");
        // Without any reset time, a real new week (a big drop) still counts from zero.
        let (used, _) =
            day_week_used(&[bare(30, 90.0), bare(31, 95.0), bare(35, 3.0)], now).unwrap();
        assert!((used - 8.0).abs() < 0.01, "{used}");
    }

    /// The figures themselves, not « 105 % de la part du jour »: 15 points of the week in
    /// 24 h is a little faster than a day's share (14.3); over 3 h, 2 points is fast too.
    #[test]
    fn day_pace_reads_in_points_of_the_week() {
        let (line, fast) = day_pace_line(15.0, 24 * HOUR);
        // French by default in tests: decimal commas.
        assert!(
            line.contains("15,0 %") && line.contains("14,3 %") && !line.contains("105"),
            "{line}"
        );
        assert!(fast);
        assert!(!day_pace_line(10.0, 24 * HOUR).1);
        assert!(
            !day_pace_line(14.28, 24 * HOUR).1,
            "a day's share exactly is not too fast"
        );
        // Over 3 hours, a day's share is about 1.8 points.
        assert!(day_pace_line(2.0, 3 * HOUR).1);
        assert!(!day_pace_line(1.0, 3 * HOUR).1);
    }

    #[test]
    fn pause_before_the_reserve() {
        assert!(!near_reserve(80.0, 95.0, 3.0));
        assert!(
            near_reserve(92.5, 95.0, 3.0),
            "the next turn would bite into it"
        );
        assert!(
            near_reserve(94.6, 95.0, 0.0),
            "half a point of margin at least"
        );
        assert!(near_reserve(96.0, 95.0, 0.0));
    }
}
