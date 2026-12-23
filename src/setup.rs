//! At start, plug every AI found on this machine into the dashboard's MCP server, so they
//! can all read and write the projects without any manual setup:
//!
//! - Claude Code and Codex, through their own `mcp add` command;
//! - the Claude desktop app, Cursor and GitHub Copilot CLI, by adding one entry to their
//!   JSON settings (a `.bak` copy of the file is kept the first time).
//!
//! An entry that already points to this program is left alone; one that points to an older
//! copy (moved or rebuilt elsewhere) is updated. Nothing else in those files is touched.
//!
//! The Crafting Apps switched on join Orchestra's entry in Claude Code, Codex, Mistral Vibe and
//! GitHub Copilot CLI, for the terminals the person opens (see « Crafting Apps » below).
//!
//! The accounts added to an AI (`accounts`) have settings of their own: Orchestra's entry is put
//! in each, and taken out with the AI's (see « Added accounts » below).

use crate::LockOrRecover;
use crate::accounts::Account as Added;
use crate::claude_account::Account;
use crate::sessions::Tool;
use crate::sync::{Agent, detect, shell_path};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub const NAME: &str = "orchestra";
/// Names the server had before (the app was "Tableau IA"): removed when found.
const OLD_NAMES: [&str; 1] = ["tableau-ia"];

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    AlreadyThere,
    Added,
    Updated,
    Failed(String),
}

impl Outcome {
    pub fn changed(&self) -> bool {
        matches!(self, Outcome::Added | Outcome::Updated)
    }
}

/// (AI name, what happened), for every AI found.
pub type Report = Vec<(String, Outcome)>;

fn cli(bin: &Path, args: &[&str], path: &str) -> Result<String, String> {
    cli_on(bin, args, path, None)
}

/// `cli` on an added account: its folder is named exactly as kept (`accounts::Account::home`).
/// None: the usual account, for which no folder is ever named.
fn cli_on(
    bin: &Path,
    args: &[&str],
    path: &str,
    account: Option<&Added>,
) -> Result<String, String> {
    let mut c = crate::proc::command(bin);
    c.args(args).env("PATH", path).stdin(Stdio::null());
    if let Some(a) = account
        && let Some(var) = crate::accounts::home_var(a.agent)
    {
        c.env(var, &a.home);
    }
    for k in crate::sync::API_KEY_VARS {
        c.env_remove(k);
    }
    let o = c.output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    if o.status.success() {
        Ok(out)
    } else {
        Err(out
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("échec")
            .trim()
            .to_string())
    }
}

/// Claude Code or Codex: register `exe mcp` under NAME, or fix the path if it moved.
pub fn plug_cli(agent: &Agent, exe: &Path, path: &str) -> Outcome {
    // Mistral Vibe is never plugged through its command line (`sync::detect` doesn't give it):
    // its servers are in its TOML settings.
    if agent.tool == Tool::Vibe {
        return Outcome::Failed(
            crate::tr!(
                "Mistral Vibe se branche par son fichier config.toml",
                "Mistral Vibe is plugged through its config.toml file"
            )
            .into(),
        );
    }
    // Nor GitHub Copilot CLI: its servers are in its JSON settings (`copilot_mcp_config`).
    if agent.tool == Tool::Copilot {
        return Outcome::Failed(
            crate::tr!(
                "GitHub Copilot CLI se branche par son fichier mcp-config.json",
                "GitHub Copilot CLI is plugged through its mcp-config.json file"
            )
            .into(),
        );
    }
    let exe_s = exe.display().to_string();
    for old in OLD_NAMES {
        let rm: Vec<&str> = match agent.tool {
            Tool::ClaudeCode => vec!["mcp", "remove", old, "-s", "user"],
            Tool::Codex => vec!["mcp", "remove", old],
            Tool::Vibe | Tool::Copilot => {
                unreachable!("plug_cli returns before for Mistral Vibe and Copilot")
            }
        };
        let _ = cli(&agent.bin, &rm, path);
    }
    let existing = match agent.tool {
        Tool::ClaudeCode => cli(&agent.bin, &["mcp", "get", NAME], path).ok(),
        Tool::Codex => cli(&agent.bin, &["mcp", "list"], path)
            .ok()
            .filter(|o| o.contains(NAME)),
        Tool::Vibe | Tool::Copilot => {
            unreachable!("plug_cli returns before for Mistral Vibe and Copilot")
        }
    };
    if let Some(out) = &existing {
        // Its settings file tells the program exactly; the CLI's output only holds it
        // somewhere (`/x/orchestra` is in `/x/orchestra-test`).
        let ai = match agent.tool {
            Tool::ClaudeCode => Ai::ClaudeCode,
            _ => Ai::Codex,
        };
        let here =
            registered_command(ai).map_or_else(|| out.contains(&exe_s), |c| same_program(&c, exe));
        if here {
            return Outcome::AlreadyThere;
        }
        let rm: Vec<&str> = match agent.tool {
            Tool::ClaudeCode => vec!["mcp", "remove", NAME, "-s", "user"],
            Tool::Codex => vec!["mcp", "remove", NAME],
            Tool::Vibe | Tool::Copilot => {
                unreachable!("plug_cli returns before for Mistral Vibe and Copilot")
            }
        };
        let _ = cli(&agent.bin, &rm, path);
    }
    let add: Vec<&str> = match agent.tool {
        Tool::ClaudeCode => vec!["mcp", "add", "--scope", "user", NAME, "--", &exe_s, "mcp"],
        Tool::Codex => vec!["mcp", "add", NAME, "--", &exe_s, "mcp"],
        Tool::Vibe | Tool::Copilot => {
            unreachable!("plug_cli returns before for Mistral Vibe and Copilot")
        }
    };
    match cli(&agent.bin, &add, path) {
        Ok(_) if existing.is_some() => Outcome::Updated,
        Ok(_) => Outcome::Added,
        Err(e) => Outcome::Failed(e),
    }
}

/// Apps configured by a JSON file with an `mcpServers` object (Claude desktop, Cursor).
pub fn plug_json(file: &Path, exe: &Path) -> Outcome {
    plug_json_entry(
        file,
        json!({ "command": exe.display().to_string(), "args": ["mcp"] }),
    )
}

/// GitHub Copilot CLI's servers: an `mcpServers` object too, each local server with its
/// type and the tools it exposes (all of them).
fn copilot_entry(command: &str, args: &[String]) -> Value {
    json!({ "type": "local", "command": command, "args": args, "tools": ["*"] })
}

/// `plug_json` with the entry written for Orchestra (`entry`).
fn plug_json_entry(file: &Path, entry: Value) -> Outcome {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut v: Value = if text.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                return Outcome::Failed(crate::trf!(
                    "{} illisible ({e}), laissé tel quel",
                    "{} unreadable ({e}), left as is",
                    file.display()
                ));
            }
        }
    };
    let Some(obj) = v.as_object_mut() else {
        return Outcome::Failed(
            crate::tr!(
                "format inattendu, laissé tel quel",
                "unexpected format, left as is"
            )
            .into(),
        );
    };
    let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
    let Some(servers) = servers.as_object_mut() else {
        return Outcome::Failed(
            crate::tr!(
                "« mcpServers » inattendu, laissé tel quel",
                "unexpected « mcpServers », left as is"
            )
            .into(),
        );
    };
    let mut renamed = false;
    for old in OLD_NAMES {
        renamed |= servers.remove(old).is_some();
    }
    let before = servers.get(NAME).cloned();
    if !renamed && before.as_ref().and_then(|b| b.get("command")) == entry.get("command") {
        return Outcome::AlreadyThere;
    }
    servers.insert(NAME.into(), entry);
    if !text.is_empty() {
        let bak = file.with_extension("json.bak");
        if !bak.exists() {
            let _ = std::fs::write(&bak, &text);
        }
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match std::fs::write(
        file,
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
    ) {
        Ok(()) if before.is_some() => Outcome::Updated,
        Ok(()) => Outcome::Added,
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

// ------------------------------------------------------------------ Mistral Vibe (TOML)

/// Mistral Vibe's settings: `$VIBE_HOME/config.toml`, by default `~/.vibe/config.toml`. Its
/// MCP servers are `[[mcp_servers]]` tables (name, transport, command, args).
pub(crate) fn vibe_config() -> PathBuf {
    let home = std::env::var_os("VIBE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".vibe"));
    home.join("config.toml")
}

/// The file cut into its tables: each piece starts at a `[…]` header (the first one may
/// have none: the top-level keys).
pub(crate) fn toml_tables(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with('[') && !out.last().is_some_and(|t| t.is_empty()) {
            out.push(String::new());
        }
        out.last_mut().unwrap().push_str(line);
    }
    out
}

/// One of our `[[mcp_servers]]` tables (under our name or an old one).
fn toml_is_ours(table: &str) -> bool {
    let mut lines = table.lines();
    if lines
        .next()
        .map(|h| h.split('#').next().unwrap_or("").trim().replace(' ', ""))
        != Some("[[mcp_servers]]".into())
    {
        return false;
    }
    lines.any(|l| {
        let l = l.split('#').next().unwrap_or("").replace(' ', "");
        std::iter::once(NAME)
            .chain(OLD_NAMES)
            .any(|n| l == format!("name=\"{n}\"") || l == format!("name='{n}'"))
    })
}

fn toml_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The `command` of a Mistral Vibe MCP server: a TOML string, or a list holding it when the
/// path has a space (`Application Support`). Vibe 3 splits a string command at its spaces,
/// so the server never starts (`mcp_transport_failed`); a list is taken as it is.
pub(crate) fn vibe_command(path: &str) -> String {
    if path.contains(char::is_whitespace) {
        format!("[{}]", toml_string(path))
    } else {
        toml_string(path)
    }
}

fn toml_entry(exe: &Path) -> String {
    format!(
        "[[mcp_servers]]\nname = \"{NAME}\"\ntransport = \"stdio\"\ncommand = {}\nargs = [\"mcp\"]\n",
        vibe_command(&exe.display().to_string())
    )
}

/// Mistral Vibe: put our `[[mcp_servers]]` table in its TOML settings, or fix the path if
/// it moved. Everything else in the file stays as written (comments included); a `.bak`
/// copy is kept the first time.
pub fn plug_toml(file: &Path, exe: &Path) -> Outcome {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let tables = toml_tables(&text);
    let ours: Vec<&String> = tables.iter().filter(|t| toml_is_ours(t)).collect();
    let entry = toml_entry(exe);
    if ours.len() == 1 && ours[0].trim_end() == entry.trim_end() {
        return Outcome::AlreadyThere;
    }
    let mut kept: String = tables
        .iter()
        .filter(|t| !toml_is_ours(t))
        .map(String::as_str)
        .collect();
    if !kept.is_empty() && !kept.ends_with("\n\n") {
        kept.push_str(if kept.ends_with('\n') { "\n" } else { "\n\n" });
    }
    kept.push_str(&entry);
    if !text.is_empty() {
        let bak = file.with_extension("toml.bak");
        if !bak.exists() {
            let _ = std::fs::write(&bak, &text);
        }
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match std::fs::write(file, kept) {
        Ok(()) if !ours.is_empty() => Outcome::Updated,
        Ok(()) => Outcome::Added,
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

fn toml_has(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| toml_tables(&t).iter().any(|x| toml_is_ours(x)))
}

fn unplug_toml(file: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    let tables = toml_tables(&text);
    if !tables.iter().any(|t| toml_is_ours(t)) {
        return Ok(());
    }
    let kept: String = tables
        .iter()
        .filter(|t| !toml_is_ours(t))
        .map(String::as_str)
        .collect();
    std::fs::write(file, kept.trim_end().to_string() + "\n").map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ Crafting Apps
//
// The Craft servers switched on (`catalog::manual_craft`) are inscribed beside Orchestra's in
// Claude Code, Codex and Mistral Vibe, for the terminals the person opens. Autonomous
// sessions never see these entries: Claude Code starts with `--strict-mcp-config`, Codex gets
// a whole `mcp_servers` table, Vibe its own VIBE_HOME (see `auto`). Antigravity CLI is left
// out: it only has a global MCP config, the person chose not to have Orchestra write in it,
// and Orchestra itself isn't inscribed there either.

/// The servers already in an AI's settings: (name, command).
type Present = Vec<(String, String)>;

/// One change to an AI's settings for the Craft servers.
#[derive(Clone, Debug, PartialEq)]
enum CraftChange {
    Add(crate::catalog::CraftLaunch),
    /// Ours, but another program (the tool moved).
    Replace(crate::catalog::CraftLaunch),
    /// Ours, and its app switched off or its tool gone.
    Remove(&'static str),
    /// A server of the person's own under the app's name: left alone.
    Foreign(&'static str),
}

/// Whether the server `id` running `command` is one Orchestra wrote: it is in `ours`, the
/// entries Orchestra inscribed in this AI's settings (`craft_record`), under that very name and
/// program. The program's name alone proves nothing: a server added by hand following an app's
/// own documentation (`claude mcp add wordcraft -- wordcraft-cli mcp`) looks the same.
fn craft_ours(id: &str, command: &str, ours: &Present) -> bool {
    ours.iter().any(|(n, c)| n == id && c == command)
}

/// Note in `ours` that Orchestra's entry `id` now runs `command` (None: it is gone).
fn remember(ours: &mut Present, id: &str, command: Option<&str>) {
    ours.retain(|(n, _)| n != id);
    if let Some(c) = command {
        ours.push((id.to_string(), c.to_string()));
    }
}

/// Where Orchestra keeps, per AI, the Craft entries it inscribed in that AI's settings.
fn craft_record_file() -> PathBuf {
    crate::store::data_dir().join("craft").join("inscribed.json")
}

/// The Craft entries Orchestra inscribed, by AI (key: `Ai`'s Debug name).
fn craft_record() -> std::collections::BTreeMap<String, Present> {
    std::fs::read_to_string(craft_record_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_craft_record(r: &std::collections::BTreeMap<String, Present>) {
    let f = craft_record_file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(t) = serde_json::to_string_pretty(r) {
        let _ = std::fs::write(f, t);
    }
}

/// What to change so the AI's settings hold exactly the Craft servers `want`, among those
/// Orchestra wrote (`ours`); the person's own servers are never touched.
fn craft_plan(
    want: &[crate::catalog::CraftLaunch],
    present: &Present,
    ours: &Present,
) -> Vec<CraftChange> {
    let mut out = vec![];
    for s in crate::catalog::craft_servers() {
        let id = s.name();
        let here = present
            .iter()
            .find(|(n, _)| n == id)
            .map(|(_, c)| c.as_str());
        match (want.iter().find(|w| w.name == id), here) {
            (Some(w), None) => out.push(CraftChange::Add(w.clone())),
            (Some(w), Some(c)) if c == w.command.to_string_lossy() => {}
            (Some(w), Some(c)) if craft_ours(id, c, ours) => {
                out.push(CraftChange::Replace(w.clone()))
            }
            (Some(_), Some(_)) => out.push(CraftChange::Foreign(id)),
            (None, Some(c)) if craft_ours(id, c, ours) => out.push(CraftChange::Remove(id)),
            (None, _) => {}
        }
    }
    out
}

/// Claude Code's user servers: the `mcpServers` of `~/.claude.json`.
fn claude_present(text: &str) -> Present {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    v["mcpServers"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, s)| (k.clone(), s["command"].as_str().unwrap_or("").to_string()))
        .collect()
}

/// A TOML string value of `key` in a table (`key = "…"` or `key = '…'`).
/// A string value of `table`, or the first string of a list (`command = ["/a b/x"]`, which
/// Vibe may spread over several lines when it rewrites its settings).
fn toml_value(table: &str, key: &str) -> Option<String> {
    let lines: Vec<&str> = table.lines().collect();
    lines.iter().enumerate().skip(1).find_map(|(i, l)| {
        let (k, v) = l.split_once('=')?;
        if k.trim() != key {
            return None;
        }
        let mut v = v.trim();
        if let Some(rest) = v.strip_prefix('[') {
            v = rest.trim_start();
            if v.is_empty() {
                v = lines.get(i + 1)?.trim();
            }
        }
        if let Some(rest) = v.strip_prefix('\'') {
            return rest.split_once('\'').map(|(s, _)| s.to_string());
        }
        let mut out = String::new();
        let mut chars = v.strip_prefix('"')?.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => out.push(chars.next()?),
                c => out.push(c),
            }
        }
        None
    })
}

/// Codex's servers: the `[mcp_servers.<name>]` tables of its `config.toml`.
fn codex_present(text: &str) -> Present {
    toml_tables(text)
        .iter()
        .filter_map(|t| {
            let head = t.lines().next()?.split('#').next()?.trim();
            let name = head
                .strip_prefix("[mcp_servers.")?
                .strip_suffix(']')?
                .trim()
                .trim_matches('"');
            // `[mcp_servers.x.env]` and the like belong to x.
            (!name.contains('.')).then(|| {
                (name.to_string(), toml_value(t, "command").unwrap_or_default())
            })
        })
        .collect()
}

/// Mistral Vibe's servers: the `[[mcp_servers]]` tables of its `config.toml`.
fn vibe_present(text: &str) -> Present {
    toml_tables(text)
        .iter()
        .filter(|t| {
            t.lines()
                .next()
                .is_some_and(|h| h.split('#').next().unwrap_or("").trim() == "[[mcp_servers]]")
        })
        .filter_map(|t| Some((toml_value(t, "name")?, toml_value(t, "command").unwrap_or_default())))
        .collect()
}

/// GitHub Copilot CLI's folder: `$COPILOT_HOME`, by default `~/.copilot`.
pub(crate) fn copilot_home() -> PathBuf {
    std::env::var_os("COPILOT_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".copilot"))
}

/// GitHub Copilot CLI's user servers: `mcp-config.json` of its folder.
pub(crate) fn copilot_mcp_config() -> PathBuf {
    copilot_home().join("mcp-config.json")
}

fn codex_config() -> PathBuf {
    crate::catalog::codex_home().join("config.toml")
}

/// What happened to each Craft server changed, by its id.
type CraftReport = Vec<(&'static str, Outcome)>;

fn foreign(id: &str) -> Outcome {
    Outcome::Failed(crate::trf!(
        "un serveur « {id} » à vous existe déjà, laissé tel quel",
        "a server « {id} » of your own is already there, left as is"
    ))
}

/// Claude Code or Codex: inscribe the Craft servers `want` through its `mcp add` (Claude
/// Code at user scope, like Orchestra), and remove the ones Orchestra wrote that are no
/// longer wanted. `present`: its servers now (read from its settings file: `mcp get` would
/// start every server); `ours`: the entries Orchestra wrote there, kept up to date.
fn craft_sync_cli(
    agent: &Agent,
    want: &[crate::catalog::CraftLaunch],
    present: &Present,
    ours: &mut Present,
    path: &str,
) -> CraftReport {
    let rm = |id: &str| -> Result<String, String> {
        match agent.tool {
            Tool::ClaudeCode => cli(&agent.bin, &["mcp", "remove", id, "-s", "user"], path),
            Tool::Codex => cli(&agent.bin, &["mcp", "remove", id], path),
            Tool::Vibe | Tool::Copilot => {
                unreachable!("Ai::agent never gives Mistral Vibe nor Copilot")
            }
        }
    };
    let add = |c: &crate::catalog::CraftLaunch| -> Result<String, String> {
        let cmd = c.command.to_string_lossy().into_owned();
        let mut args: Vec<&str> = vec!["mcp", "add"];
        if agent.tool == Tool::ClaudeCode {
            args.extend(["--scope", "user"]);
        }
        args.extend([c.name, "--", cmd.as_str()]);
        args.extend(c.args.iter().map(String::as_str));
        cli(&agent.bin, &args, path)
    };
    let mut out = vec![];
    for ch in craft_plan(want, present, ours) {
        let (id, o) = match ch {
            CraftChange::Add(c) => {
                let o = add(&c).map(|_| Outcome::Added);
                if o.is_ok() {
                    remember(ours, c.name, Some(&c.command.to_string_lossy()));
                }
                (c.name, o)
            }
            CraftChange::Replace(c) => {
                if rm(c.name).is_ok() {
                    remember(ours, c.name, None);
                }
                let o = add(&c).map(|_| Outcome::Updated);
                if o.is_ok() {
                    remember(ours, c.name, Some(&c.command.to_string_lossy()));
                }
                (c.name, o)
            }
            CraftChange::Remove(id) => match rm(id) {
                Ok(_) => {
                    remember(ours, id, None);
                    continue;
                }
                Err(e) => (id, Err(e)),
            },
            CraftChange::Foreign(id) => (id, Ok(foreign(id))),
        };
        out.push((id, o.unwrap_or_else(Outcome::Failed)));
    }
    out
}

/// GitHub Copilot CLI: the Craft servers `want` as entries of the `mcpServers` of its
/// settings (`file`), the ones Orchestra wrote (`ours`, kept up to date) and no longer wanted
/// removed. Everything else stays; a file it can't read as JSON (Copilot accepts comments)
/// is left as is.
fn craft_sync_json(
    file: &Path,
    want: &[crate::catalog::CraftLaunch],
    ours: &mut Present,
) -> CraftReport {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let plan = craft_plan(want, &claude_present(&text), ours);
    if plan.is_empty() || plan.iter().all(|c| matches!(c, CraftChange::Foreign(_))) {
        return plan
            .iter()
            .filter_map(|c| match c {
                CraftChange::Foreign(id) => Some((*id, foreign(id))),
                _ => None,
            })
            .collect();
    }
    let ids = || {
        plan.iter().map(|c| match c {
            CraftChange::Add(c) | CraftChange::Replace(c) => c.name,
            CraftChange::Remove(id) | CraftChange::Foreign(id) => *id,
        })
    };
    let mut v: Value = if text.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                let e = crate::trf!(
                    "{} illisible ({e}), laissé tel quel",
                    "{} unreadable ({e}), left as is",
                    file.display()
                );
                return ids().map(|id| (id, Outcome::Failed(e.clone()))).collect();
            }
        }
    };
    let Some(servers) = v
        .as_object_mut()
        .map(|o| o.entry("mcpServers").or_insert_with(|| json!({})))
        .and_then(Value::as_object_mut)
    else {
        let e = crate::tr!(
            "format inattendu, laissé tel quel",
            "unexpected format, left as is"
        );
        return ids().map(|id| (id, Outcome::Failed(e.into()))).collect();
    };
    let mut out = vec![];
    for ch in &plan {
        match ch {
            CraftChange::Add(c) | CraftChange::Replace(c) => {
                servers.insert(
                    c.name.to_string(),
                    copilot_entry(&c.command.to_string_lossy(), &c.args),
                );
                let o = if matches!(ch, CraftChange::Add(_)) {
                    Outcome::Added
                } else {
                    Outcome::Updated
                };
                out.push((c.name, o));
            }
            CraftChange::Remove(id) => {
                servers.remove(*id);
            }
            CraftChange::Foreign(id) => out.push((*id, foreign(id))),
        }
    }
    if !text.is_empty() {
        let bak = file.with_extension("json.bak");
        if !bak.exists() {
            let _ = std::fs::write(&bak, &text);
        }
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(
        file,
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
    ) {
        let e = e.to_string();
        return ids().map(|id| (id, Outcome::Failed(e.clone()))).collect();
    }
    for ch in &plan {
        match ch {
            CraftChange::Add(c) | CraftChange::Replace(c) => {
                remember(ours, c.name, Some(&c.command.to_string_lossy()))
            }
            CraftChange::Remove(id) => remember(ours, id, None),
            CraftChange::Foreign(_) => {}
        }
    }
    out
}

fn vibe_craft_table(c: &crate::catalog::CraftLaunch) -> String {
    let args: Vec<String> = c.args.iter().map(|a| toml_string(a)).collect();
    format!(
        "[[mcp_servers]]\nname = {}\ntransport = \"stdio\"\ncommand = {}\nargs = [{}]\n",
        toml_string(c.name),
        vibe_command(&c.command.to_string_lossy()),
        args.join(", ")
    )
}

/// Mistral Vibe: the Craft servers `want` as `[[mcp_servers]]` tables of its settings, the
/// ones Orchestra wrote (`ours`, kept up to date) and no longer wanted removed. Everything
/// else stays as written; a `.bak` copy is kept the first time.
fn craft_sync_toml(
    file: &Path,
    want: &[crate::catalog::CraftLaunch],
    ours: &mut Present,
) -> CraftReport {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let plan = craft_plan(want, &vibe_present(&text), ours);
    if plan.is_empty() {
        return vec![];
    }
    // The tables to take out: ours, replaced or removed.
    let gone: Vec<&str> = plan
        .iter()
        .filter_map(|c| match c {
            CraftChange::Replace(c) => Some(c.name),
            CraftChange::Remove(id) => Some(*id),
            _ => None,
        })
        .collect();
    let drop = |t: &str| {
        vibe_present(t)
            .first()
            .is_some_and(|(n, c)| gone.contains(&n.as_str()) && craft_ours(n, c, ours))
    };
    let mut kept: String = toml_tables(&text)
        .iter()
        .filter(|t| !drop(t))
        .map(String::as_str)
        .collect();
    let mut out = vec![];
    for ch in &plan {
        let (c, o) = match ch {
            CraftChange::Add(c) => (c, Outcome::Added),
            CraftChange::Replace(c) => (c, Outcome::Updated),
            CraftChange::Foreign(id) => {
                out.push((*id, foreign(id)));
                continue;
            }
            CraftChange::Remove(_) => continue,
        };
        if !kept.is_empty() && !kept.ends_with("\n\n") {
            kept.push_str(if kept.ends_with('\n') { "\n" } else { "\n\n" });
        }
        kept.push_str(&vibe_craft_table(c));
        out.push((c.name, o));
    }
    // Only servers of the person's own under an app's name: the file stays as it is.
    if plan.iter().all(|c| matches!(c, CraftChange::Foreign(_))) {
        return out;
    }
    if !text.is_empty() {
        let bak = file.with_extension("toml.bak");
        if !bak.exists() {
            let _ = std::fs::write(&bak, &text);
        }
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(file, kept.trim_end().to_string() + "\n") {
        let e = e.to_string();
        return plan
            .iter()
            .map(|c| match c {
                CraftChange::Add(c) | CraftChange::Replace(c) => c.name,
                CraftChange::Remove(id) | CraftChange::Foreign(id) => *id,
            })
            .map(|id| (id, Outcome::Failed(e.clone())))
            .collect();
    }
    for ch in &plan {
        match ch {
            CraftChange::Add(c) | CraftChange::Replace(c) => {
                remember(ours, c.name, Some(&c.command.to_string_lossy()))
            }
            CraftChange::Remove(id) => remember(ours, id, None),
            CraftChange::Foreign(_) => {}
        }
    }
    out
}

/// Put the Craft servers `want` in `ai`'s settings (none: take out those Orchestra wrote).
/// Nothing for the AIs other than Claude Code, Codex, Mistral Vibe and GitHub Copilot CLI.
fn craft_sync(ai: Ai, want: &[crate::catalog::CraftLaunch], path: &str) -> CraftReport {
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let mut record = craft_record();
    let key = format!("{ai:?}");
    let mut ours = record.get(&key).cloned().unwrap_or_default();
    let before = ours.clone();
    let report = if let Some(a) = ai.agent(path) {
        let present = match a.tool {
            Tool::ClaudeCode => claude_present(&read(crate::usage::claude_json(None))),
            Tool::Codex => codex_present(&read(codex_config())),
            Tool::Vibe | Tool::Copilot => {
                unreachable!("Ai::agent never gives Mistral Vibe nor Copilot")
            }
        };
        craft_sync_cli(&a, want, &present, &mut ours, path)
    } else {
        match ai.toml_file() {
            Some(f) if installed(ai, path) => craft_sync_toml(&f, want, &mut ours),
            _ if ai == Ai::Copilot && installed(ai, path) => {
                craft_sync_json(&copilot_mcp_config(), want, &mut ours)
            }
            _ => vec![],
        }
    };
    if ours != before {
        if ours.is_empty() {
            record.remove(&key);
        } else {
            record.insert(key, ours);
        }
        save_craft_record(&record);
    }
    report
}

/// The report's lines for the Craft servers of `ai`: « WordCraft (Claude Code) ».
fn craft_lines(ai: Ai, r: CraftReport) -> Report {
    r.into_iter()
        .map(|(id, o)| {
            let app = crate::craft::app(id).map(|a| a.label).unwrap_or(id);
            (format!("{app} ({})", ai.label()), o)
        })
        .collect()
}

/// After a Craft switch moved: the Craft servers of every AI installed and not unplugged by
/// the person (`off`) follow `craft_on`. Runs the CLIs: call it off the UI thread.
pub fn sync_craft_all(off: &[String], craft_on: &[String]) -> Report {
    let path = shell_path();
    let want = crate::catalog::manual_craft(craft_on);
    let mut out = vec![];
    for ai in Ai::ALL {
        if off.iter().any(|k| k == ai.key()) || !installed(ai, &path) {
            continue;
        }
        out.extend(craft_lines(ai, craft_sync(ai, &want, &path)));
    }
    out
}

// ------------------------------------------------------------------ Added accounts
//
// An entry named « orchestra » that Orchestra didn't write there is the person's: it is neither
// replaced nor removed. Orchestra's are known by its record alone: the person's can start this
// very program too. The Craft servers stay with the usual accounts.

/// The program of the entries Orchestra wrote in the added accounts' settings, by account id.
type AccountRecord = std::collections::BTreeMap<String, String>;

fn account_record_file() -> PathBuf {
    crate::store::data_dir().join("accounts-mcp.json")
}

/// Run `f` with the program Orchestra wrote in this account's settings (None: nothing), and
/// keep what it makes of it. One account at a time: the start and an account just added both
/// come here, from their own threads.
fn with_account_record<T>(id: &str, f: impl FnOnce(&mut Option<String>) -> T) -> T {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock_or_recover();
    let file = account_record_file();
    let mut all: AccountRecord = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let before = all.get(id).cloned();
    let mut ours = before.clone();
    let out = f(&mut ours);
    if ours != before {
        match ours {
            Some(c) => all.insert(id.to_string(), c),
            None => all.remove(id),
        };
        let _ = std::fs::create_dir_all(crate::store::data_dir());
        if let Ok(t) = serde_json::to_string_pretty(&all)
            && let Err(e) = crate::store::write_atomic(&file, t.as_bytes())
        {
            eprintln!("orchestra: {} not written: {e}", file.display());
        }
    }
    out
}

fn account_settings(a: &Added) -> PathBuf {
    match a.agent {
        crate::auto::Agent::ClaudeCode => crate::usage::claude_json(Some(a)),
        _ => a.home.join("config.toml"),
    }
}

/// The program started by the account's « orchestra » entry (empty when it starts none: a
/// server reached by its address); None: no such entry. An error when its settings can't be
/// read: the AI's own command could start them afresh.
fn account_entry(a: &Added) -> Result<Option<String>, String> {
    let file = account_settings(a);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let present = match a.agent {
        crate::auto::Agent::ClaudeCode => {
            if !text.trim().is_empty()
                && let Err(e) = serde_json::from_str::<Value>(&text)
            {
                return Err(crate::trf!(
                    "{} illisible ({e}), laissé tel quel",
                    "{} unreadable ({e}), left as is",
                    file.display()
                ));
            }
            claude_present(&text)
        }
        crate::auto::Agent::Codex => codex_present(&text),
        _ => vibe_present(&text),
    };
    Ok(present.into_iter().find(|(n, _)| n == NAME).map(|(_, c)| c))
}

/// Run the AI's program (`bin`) on the account.
fn account_cli(a: &Added, bin: Option<&Path>, args: &[&str], path: &str) -> Result<(), String> {
    let bin = bin.ok_or_else(|| not_installed(a.agent.ai()))?;
    cli_on(bin, args, path, Some(a)).map(|_| ())
}

fn remove_from_account(a: &Added, bin: Option<&Path>, path: &str) -> Result<(), String> {
    match a.agent {
        crate::auto::Agent::ClaudeCode => {
            account_cli(a, bin, &["mcp", "remove", NAME, "-s", "user"], path)
        }
        crate::auto::Agent::Codex => account_cli(a, bin, &["mcp", "remove", NAME], path),
        _ => unplug_toml(&account_settings(a)),
    }
}

/// Put Orchestra's entry in an added account's settings, or put right the one it wrote (`ours`,
/// kept up to date). An entry of the person's own stays, and counts as already there.
fn plug_account_with(
    a: &Added,
    exe: &Path,
    bin: Option<&Path>,
    path: &str,
    ours: &mut Option<String>,
) -> Outcome {
    if !a.home.is_dir() {
        // Never made again: its sign-in went with it.
        return Outcome::Failed(crate::trf!(
            "dossier introuvable : {}",
            "folder not found: {}",
            a.home.display()
        ));
    }
    let there = match account_entry(a) {
        Ok(c) => c,
        Err(e) => return Outcome::Failed(e),
    };
    if let Some(c) = &there
        && (same_program(c, exe) || ours.as_ref() != Some(c))
    {
        return Outcome::AlreadyThere;
    }
    let program = exe.display().to_string();
    let done = match a.agent {
        crate::auto::Agent::Vibe => match plug_toml(&account_settings(a), exe) {
            Outcome::Failed(e) => Err(e),
            _ => Ok(()),
        },
        agent => {
            let mut args = vec!["mcp", "add"];
            if agent == crate::auto::Agent::ClaudeCode {
                args.extend(["--scope", "user"]);
            }
            args.extend([NAME, "--", &program, "mcp"]);
            let gone = match there {
                Some(_) => remove_from_account(a, bin, path),
                None => Ok(()),
            };
            gone.and_then(|()| account_cli(a, bin, &args, path))
        }
    };
    match done {
        Ok(()) => {
            *ours = Some(program);
            if there.is_some() {
                Outcome::Updated
            } else {
                Outcome::Added
            }
        }
        Err(e) => Outcome::Failed(e),
    }
}

/// Take Orchestra's entry out of an added account's settings; the person's own stays.
fn unplug_account_with(
    a: &Added,
    bin: Option<&Path>,
    path: &str,
    ours: &mut Option<String>,
) -> Result<(), String> {
    if let Some(c) = account_entry(a)?
        && ours.as_ref() == Some(&c)
    {
        remove_from_account(a, bin, path)?;
    }
    *ours = None;
    Ok(())
}

/// Plug an added account into the dashboard (runs its AI's program: call it off the UI thread).
pub fn plug_account(a: &Added, exe: &Path) -> Outcome {
    let path = shell_path();
    let cli = a.agent.ai().agent(&path);
    let bin = cli.as_ref().map(|c| c.bin.as_path());
    with_account_record(&a.id, |ours| plug_account_with(a, exe, bin, &path, ours))
}

fn unplug_account(a: &Added) -> Result<(), String> {
    let path = shell_path();
    let cli = a.agent.ai().agent(&path);
    let bin = cli.as_ref().map(|c| c.bin.as_path());
    with_account_record(&a.id, |ours| unplug_account_with(a, bin, &path, ours))
}

/// What an added account is called in the messages: « Claude Code · travail ».
pub fn account_label(a: &Added) -> String {
    format!("{} · {}", a.agent.label(), a.name)
}

/// Do `f` on every account added to `ai`: the problems met, each with its account's name.
fn on_accounts(ai: Ai, f: impl Fn(&Added) -> Result<(), String>) -> Vec<String> {
    match crate::accounts::try_list() {
        Ok(all) => account_problems(all.iter().filter(|a| a.agent.ai() == ai), f),
        Err(e) => vec![e],
    }
}

/// `on_accounts` for these ones; a failure on one leaves the others.
fn account_problems<'a>(
    accounts: impl Iterator<Item = &'a Added>,
    f: impl Fn(&Added) -> Result<(), String>,
) -> Vec<String> {
    accounts
        .filter_map(|a| {
            let e = f(a).err()?;
            Some(crate::trf!(
                "compte « {} » : {e}",
                "account “{}”: {e}",
                a.name
            ))
        })
        .collect()
}

fn not_installed(ai: Ai) -> String {
    crate::trf!("{} n'est pas installé", "{} isn't installed", ai.label())
}

fn cursor_settings() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_default()
        .join(".cursor")
        .join("mcp.json")
}

fn claude_desktop_config() -> Option<PathBuf> {
    // macOS: ~/Library/Application Support/Claude ; Windows: %APPDATA%\Claude ; Linux: ~/.config/Claude
    let dir = dirs::config_dir()?.join("Claude");
    dir.is_dir().then(|| dir.join("claude_desktop_config.json"))
}

/// The AIs the dashboard knows how to plug in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ai {
    ClaudeCode,
    Codex,
    /// Antigravity CLI (`agy`), Google's coding agent that replaces Gemini CLI (no longer
    /// maintained, no longer offered).
    Antigravity,
    ClaudeDesktop,
    Cursor,
    /// Mistral Vibe, Mistral's coding agent in the terminal (`vibe`).
    Vibe,
    /// GitHub Copilot CLI, GitHub's coding agent in the terminal (`copilot`).
    Copilot,
}

impl Ai {
    pub const ALL: [Ai; 7] = [
        Ai::ClaudeCode,
        Ai::Codex,
        Ai::Antigravity,
        Ai::Vibe,
        Ai::Copilot,
        Ai::ClaudeDesktop,
        Ai::Cursor,
    ];

    /// Stable name, kept in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Ai::ClaudeCode => "claude-code",
            Ai::Codex => "codex",
            Ai::Antigravity => "antigravity",
            Ai::ClaudeDesktop => "claude-desktop",
            Ai::Cursor => "cursor",
            Ai::Vibe => "vibe",
            Ai::Copilot => "copilot",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Ai::ClaudeCode => "Claude Code",
            Ai::Codex => "Codex",
            Ai::Antigravity => "Antigravity CLI",
            Ai::ClaudeDesktop => crate::tr!("Claude (app de bureau)", "Claude (desktop app)"),
            Ai::Cursor => "Cursor",
            Ai::Vibe => "Mistral Vibe",
            Ai::Copilot => "GitHub Copilot CLI",
        }
    }
    pub fn what(self) -> &'static str {
        match self {
            Ai::ClaudeCode => crate::tr!(
                "Agent de code d'Anthropic, sur votre abonnement Claude",
                "Anthropic's coding agent, on your Claude subscription"
            ),
            Ai::Codex => crate::tr!(
                "Agent de code d'OpenAI, sur votre abonnement ChatGPT",
                "OpenAI's coding agent, on your ChatGPT subscription"
            ),
            Ai::Antigravity => crate::tr!(
                "Agent de code de Google (remplace Gemini CLI), sur votre compte Google",
                "Google's coding agent (replaces Gemini CLI), on your Google account"
            ),
            Ai::ClaudeDesktop => crate::tr!(
                "L'app Claude : ses conversations lisent et écrivent vos projets",
                "The Claude app: its conversations read and write your projects"
            ),
            Ai::Cursor => crate::tr!(
                "L'éditeur Cursor : son agent lit et écrit vos projets",
                "The Cursor editor: its agent reads and writes your projects"
            ),
            Ai::Vibe => crate::tr!(
                "Agent de code de Mistral, sur votre compte Mistral",
                "Mistral's coding agent, on your Mistral account"
            ),
            Ai::Copilot => crate::tr!(
                "Agent de code de GitHub, sur votre abonnement Copilot",
                "GitHub's coding agent, on your Copilot subscription"
            ),
        }
    }
    /// Command to start it in a terminal, for the agents that run in one.
    pub fn launch(self) -> Option<&'static str> {
        match self {
            Ai::ClaudeCode => Some("claude"),
            Ai::Codex => Some("codex"),
            Ai::Antigravity => Some("agy"),
            Ai::Vibe => Some("vibe"),
            Ai::Copilot => Some("copilot"),
            _ => None,
        }
    }
    /// The models offered in the « Sessions IA » card besides « par défaut » (what the AI
    /// itself picks): names its own `--model` option takes. Empty: only « par défaut ».
    pub fn models(self) -> &'static [&'static str] {
        match self {
            // Claude Code's aliases follow the latest model of each family.
            Ai::ClaudeCode => &["fable", "opus", "sonnet", "haiku"],
            Ai::Codex => &["gpt-5-codex", "gpt-5"],
            // Only until `agy models` has answered (`catalog::available`): agy 1.6.2 refuses
            // these older names.
            Ai::Antigravity => &["gemini-2.5-pro", "gemini-2.5-flash"],
            // Mistral Vibe picks its model in its own settings (active_model).
            _ => &[],
        }
    }

    /// The AI of the setup list shown under this label, if any.
    pub fn from_label(label: &str) -> Option<Ai> {
        Ai::ALL.into_iter().find(|a| a.label() == label)
    }

    /// What to type in a terminal to sign in with one's account.
    pub fn login(self) -> Option<(&'static str, &'static str)> {
        match self {
            Ai::ClaudeCode => Some(("claude", "/login")),
            Ai::Codex => Some(("codex login", "")),
            Ai::Antigravity => Some(("agy", "")),
            // Its first start asks for the Mistral key.
            Ai::Vibe => Some(("vibe", "")),
            // Opens GitHub in the browser; Copilot also uses the account of `gh` when signed in.
            Ai::Copilot => Some(("copilot login", "")),
            _ => None,
        }
    }
    pub fn download_page(self) -> Option<&'static str> {
        match self {
            Ai::ClaudeDesktop => Some("https://claude.ai/download"),
            Ai::Cursor => Some("https://cursor.com/download"),
            _ => None,
        }
    }
    pub fn accent(self) -> (u8, u8, u8) {
        match self {
            Ai::ClaudeCode | Ai::ClaudeDesktop => (204, 120, 92),
            Ai::Codex => (110, 150, 230),
            Ai::Antigravity => (52, 168, 83),
            Ai::Cursor => (150, 150, 150),
            Ai::Vibe => (250, 82, 15),
            Ai::Copilot => (137, 87, 229),
        }
    }
    /// For the AIs set up in a TOML file (Mistral Vibe).
    fn toml_file(self) -> Option<PathBuf> {
        match self {
            Ai::Vibe => Some(vibe_config()),
            _ => None,
        }
    }
    fn agent(self, path: &str) -> Option<Agent> {
        let tool = match self {
            Ai::ClaudeCode => Tool::ClaudeCode,
            Ai::Codex => Tool::Codex,
            _ => return None,
        };
        detect(path).into_iter().find(|a| a.tool == tool)
    }
    fn json_file(self) -> Option<PathBuf> {
        match self {
            Ai::ClaudeDesktop => claude_desktop_config(),
            Ai::Cursor => Some(cursor_settings()),
            Ai::Copilot => Some(copilot_mcp_config()),
            _ => None,
        }
    }
}

/// Where an AI stands on this machine.
#[derive(Clone, Debug, PartialEq)]
pub struct AiState {
    pub ai: Ai,
    pub installed: bool,
    /// Knows the dashboard's MCP server.
    pub plugged: bool,
    /// Plugged, but its entry starts another Orchestra program than this app (an older
    /// copy, a test build): that program, as written in its settings.
    pub elsewhere: Option<String>,
    /// How to install it here, when it isn't (None: installed, or nothing to offer).
    pub install: Option<Install>,
    /// The account Claude Code is signed in with. None for the other AIs, and when Claude
    /// Code can't tell.
    pub account: Option<Account>,
}

impl AiState {
    /// What to type in a terminal to sign in (see `Ai::login`). A Claude Code that tells its
    /// account has its own sign-in command, which goes straight to the browser; an older one
    /// is started and asked with `/login`.
    pub fn login(&self) -> Option<(&'static str, &'static str)> {
        if self.account.is_some() {
            Some((crate::claude_account::LOGIN_COMMAND, ""))
        } else {
            self.ai.login()
        }
    }
}

/// How to install an AI on this machine.
#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    /// A command for the built-in terminal (in view), and what it needs or brings along.
    Run(String, &'static str),
    /// A page to download it from (an app, or what its command needs).
    Download(&'static str, &'static str),
}

/// Node.js's download page, for the npm packages when neither npm nor Homebrew is there.
const NODE_PAGE: &str = "https://nodejs.org/en/download";

/// Installs npm packages in the user's own folder: the default prefix (`/usr/local`, from
/// the official Node.js installer) belongs to root and fails with EACCES. Its `bin` is
/// already on the PATH Orchestra uses (see `sync::read_shell_path`).
const NPM_USER_PREFIX: &str = "--prefix \"$HOME/.npm-global\"";

/// How to install `ai`, given which commands this machine has (`has("npm")`…): the
/// official command when its tool is there, else that tool first (Homebrew, or its
/// maker's installer), else the page to download it from.
pub fn install_plan(ai: Ai, has: impl Fn(&str) -> bool) -> Option<Install> {
    let npm = |pkg: &str| {
        if has("npm") {
            Some(Install::Run(
                format!("npm install -g {NPM_USER_PREFIX} {pkg}"),
                crate::tr!("avec npm (Node.js)", "with npm (Node.js)"),
            ))
        } else if has("brew") {
            Some(Install::Run(
                format!("brew install node && npm install -g {NPM_USER_PREFIX} {pkg}"),
                crate::tr!(
                    "installe d'abord Node.js avec Homebrew",
                    "installs Node.js first, with Homebrew"
                ),
            ))
        } else {
            Some(Install::Download(
                NODE_PAGE,
                crate::tr!(
                    "Node.js requis : installez-le, puis revenez ici",
                    "Node.js needed: install it, then come back here"
                ),
            ))
        }
    };
    match ai {
        // Anthropic's own installer needs nothing else; npm when it is there.
        Ai::ClaudeCode if has("npm") => npm("@anthropic-ai/claude-code"),
        Ai::ClaudeCode => Some(Install::Run("curl -fsSL https://claude.ai/install.sh | bash".into(), crate::tr!("installateur officiel d'Anthropic", "Anthropic's official installer"))),
        Ai::Codex => npm("@openai/codex"),
        // Google's own installer (needs nothing else); it puts `agy` on the PATH.
        Ai::Antigravity => Some(Install::Run("curl -fsSL https://antigravity.google/cli/install.sh | bash".into(), crate::tr!("installateur officiel de Google", "Google's official installer"))),
        // Mistral's Python package, through uv (Astral's tool), installed first if needed.
        Ai::Vibe if has("uv") => Some(Install::Run("uv tool install mistral-vibe".into(), crate::tr!("avec uv", "with uv"))),
        Ai::Vibe if has("brew") => Some(Install::Run("brew install uv && uv tool install mistral-vibe".into(), crate::tr!("installe d'abord uv avec Homebrew", "installs uv first, with Homebrew"))),
        Ai::Vibe => Some(Install::Run(
            "curl -LsSf https://astral.sh/uv/install.sh | sh && ~/.local/bin/uv tool install mistral-vibe".into(),
            crate::tr!("installe d'abord uv avec l'installateur d'Astral", "installs uv first, with Astral's installer"),
        )),
        // GitHub's npm package; it updates itself afterwards.
        Ai::Copilot => npm("@github/copilot"),
        Ai::ClaudeDesktop | Ai::Cursor => ai.download_page().map(|u| Install::Download(u, crate::tr!("page de téléchargement officielle", "official download page"))),
    }
}

fn installed(ai: Ai, path: &str) -> bool {
    match ai {
        Ai::ClaudeCode | Ai::Codex => ai.agent(path).is_some(),
        Ai::Antigravity => crate::sync::which("agy", path).is_some(),
        Ai::ClaudeDesktop => claude_desktop_config().is_some() && app_present("Claude"),
        Ai::Cursor => cursor_settings().parent().is_some_and(Path::is_dir) && app_present("Cursor"),
        Ai::Vibe => crate::sync::which("vibe", path).is_some(),
        Ai::Copilot => crate::sync::which("copilot", path).is_some(),
    }
}

/// The folders where macOS apps sit: /Applications and ~/Applications.
fn app_dirs() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("/Applications")];
    if let Some(h) = dirs::home_dir() {
        out.push(h.join("Applications"));
    }
    out
}

/// `name.app` in one of `dirs`.
fn app_in(dirs: &[PathBuf], name: &str) -> bool {
    dirs.iter().any(|d| d.join(format!("{name}.app")).is_dir())
}

/// Whether a desktop app is really there. Its settings folder stays behind once the app is
/// deleted, so on macOS the app itself is looked for: without it, an old config holding
/// Orchestra's entry would count it as an AI plugged in (the home page said 4, fewer were
/// there). Elsewhere the settings folder is all there is to go by.
fn app_present(name: &str) -> bool {
    if cfg!(target_os = "macos") {
        app_in(&app_dirs(), name)
    } else {
        true
    }
}

fn json_has(file: &Path) -> bool {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["mcpServers"].get(NAME).is_some())
}

fn plugged(ai: Ai, path: &str) -> bool {
    if let Some(a) = ai.agent(path) {
        return match a.tool {
            Tool::ClaudeCode => cli(&a.bin, &["mcp", "get", NAME], path).is_ok(),
            Tool::Codex => cli(&a.bin, &["mcp", "list"], path).is_ok_and(|o| o.contains(NAME)),
            Tool::Vibe | Tool::Copilot => {
                unreachable!("Ai::agent never gives Mistral Vibe nor Copilot")
            }
        };
    }
    if let Some(f) = ai.toml_file() {
        return toml_has(&f);
    }
    ai.json_file().is_some_and(|f| json_has(&f))
}

/// The program Orchestra's entry starts, in the text of `ai`'s settings file (`~/.claude.json`
/// for Claude Code, `config.toml` for Codex and Mistral Vibe, the JSON file of the others).
/// None when there is no such entry, or no program in it.
fn entry_command(ai: Ai, text: &str) -> Option<String> {
    let present = match ai {
        Ai::ClaudeCode => claude_present(text),
        Ai::Codex => codex_present(text),
        Ai::Vibe => vibe_present(text),
        _ => {
            let v: Value = serde_json::from_str(text).ok()?;
            let c = v["mcpServers"][NAME]["command"].as_str()?;
            return (!c.is_empty()).then(|| c.to_string());
        }
    };
    present
        .into_iter()
        .find(|(n, c)| n == NAME && !c.is_empty())
        .map(|(_, c)| c)
}

/// The program Orchestra's entry starts in `ai`'s settings, read from its file (no CLI is
/// started). None when it can't be read there.
pub fn registered_command(ai: Ai) -> Option<String> {
    let file = match ai {
        Ai::ClaudeCode => crate::usage::claude_json(None),
        Ai::Codex => codex_config(),
        _ => ai.toml_file().or_else(|| ai.json_file())?,
    };
    entry_command(ai, &std::fs::read_to_string(file).ok()?)
}

/// Whether `command`, the program an AI's entry starts, is this very program `exe`: the same
/// path, or two paths to the same file (a link, `..`).
pub fn same_program(command: &str, exe: &Path) -> bool {
    let c = Path::new(command);
    c == exe
        || matches!(
            (c.canonicalize(), exe.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        )
}

/// For a plugged AI: the program its entry starts when it isn't `exe` (None: it is, or it
/// can't be told).
fn plugged_elsewhere(ai: Ai, exe: &Path) -> Option<String> {
    registered_command(ai).filter(|c| !same_program(c, exe))
}

/// The state of every known AI (runs the CLIs: call it off the UI thread).
pub fn states() -> Vec<AiState> {
    let path = shell_path();
    let exe = std::env::current_exe().unwrap_or_default();
    Ai::ALL
        .into_iter()
        .map(|ai| {
            let installed = installed(ai, &path);
            let install = if installed {
                None
            } else {
                install_plan(ai, |c| crate::sync::which(c, &path).is_some())
            };
            let plugged = installed && plugged(ai, &path);
            AiState {
                ai,
                installed,
                plugged,
                elsewhere: if plugged {
                    plugged_elsewhere(ai, &exe)
                } else {
                    None
                },
                install,
                account: if installed {
                    account(ai, &path)
                } else {
                    None
                },
            }
        })
        .collect()
}

/// The account `ai` is signed in with, for the one that tells it (Claude Code).
fn account(ai: Ai, path: &str) -> Option<Account> {
    match ai {
        Ai::ClaudeCode => crate::claude_account::read(&ai.agent(path)?.bin, path, None),
        _ => None,
    }
}

/// Claude Code's account now (starts it: call it off the UI thread).
pub fn claude_account_now() -> Option<Account> {
    account(Ai::ClaudeCode, &shell_path())
}

/// The same for an added account, whose configuration folder is `home` (`accounts`).
pub fn claude_account_in(home: &Path) -> Option<Account> {
    let path = shell_path();
    crate::claude_account::read(&Ai::ClaudeCode.agent(&path)?.bin, &path, Some(home))
}

/// Plug one AI into the dashboard, on all its accounts, with the Craft servers switched on
/// (`craft_on`) when it takes them. Their failures are left to the next start's report:
/// Orchestra's own entries are what this outcome tells.
pub fn plug(ai: Ai, exe: &Path, craft_on: &[String]) -> Outcome {
    let path = shell_path();
    if !installed(ai, &path) {
        return Outcome::Failed(not_installed(ai));
    }
    let o = plug_orchestra(ai, exe);
    if !matches!(o, Outcome::Failed(_)) {
        craft_sync(ai, &crate::catalog::manual_craft(craft_on), &path);
    }
    let mut problems = on_accounts(ai, |a| match plug_account(a, exe) {
        Outcome::Failed(e) => Err(e),
        _ => Ok(()),
    });
    if problems.is_empty() {
        return o;
    }
    if let Outcome::Failed(e) = o {
        problems.insert(0, e);
    }
    Outcome::Failed(problems.join(" ; "))
}

fn plug_orchestra(ai: Ai, exe: &Path) -> Outcome {
    let path = shell_path();
    if let Some(a) = ai.agent(&path) {
        return plug_cli(&a, exe, &path);
    }
    if let Some(f) = ai.toml_file() {
        return if installed(ai, &path) {
            plug_toml(&f, exe)
        } else {
            Outcome::Failed(crate::trf!(
                "{} n'est pas installé",
                "{} isn't installed",
                ai.label()
            ))
        };
    }
    match ai.json_file() {
        Some(f) if installed(ai, &path) => plug_json_for(ai, &f, exe),
        _ => Outcome::Failed(crate::trf!(
            "{} n'est pas installé",
            "{} isn't installed",
            ai.label()
        )),
    }
}

/// `plug_json`, with the entry in the AI's own form (GitHub Copilot CLI's has a type and its
/// tools).
fn plug_json_for(ai: Ai, file: &Path, exe: &Path) -> Outcome {
    if ai == Ai::Copilot {
        plug_json_entry(
            file,
            copilot_entry(&exe.display().to_string(), &["mcp".to_string()]),
        )
    } else {
        plug_json(file, exe)
    }
}

/// Unplug one AI: remove the dashboard's entry, on all its accounts, and the Craft servers
/// Orchestra wrote, nothing else.
pub fn unplug(ai: Ai) -> Result<(), String> {
    let path = shell_path();
    // A Craft entry that won't go doesn't keep Orchestra's in place: its error is told after.
    let craft = craft_sync(ai, &[], &path)
        .into_iter()
        .find_map(|(_, o)| match o {
            Outcome::Failed(e) => Some(e),
            _ => None,
        });
    let usual = unplug_orchestra(ai, &path).err();
    let added = on_accounts(ai, unplug_account);
    let problems: Vec<String> = usual.or(craft).into_iter().chain(added).collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join(" ; "))
    }
}

fn unplug_orchestra(ai: Ai, path: &str) -> Result<(), String> {
    let path = path.to_string();
    if let Some(a) = ai.agent(&path) {
        let rm: Vec<&str> = match a.tool {
            Tool::ClaudeCode => vec!["mcp", "remove", NAME, "-s", "user"],
            Tool::Codex => vec!["mcp", "remove", NAME],
            Tool::Vibe | Tool::Copilot => {
                unreachable!("Ai::agent never gives Mistral Vibe nor Copilot")
            }
        };
        return cli(&a.bin, &rm, &path).map(|_| ());
    }
    if let Some(f) = ai.toml_file() {
        return unplug_toml(&f);
    }
    let Some(f) = ai.json_file() else {
        return Ok(());
    };
    let Ok(text) = std::fs::read_to_string(&f) else {
        return Ok(());
    };
    let mut v: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} illisible ({e})", f.display()))?;
    if v["mcpServers"]
        .as_object_mut()
        .and_then(|o| o.remove(NAME))
        .is_some()
    {
        std::fs::write(
            &f,
            serde_json::to_string_pretty(&v).unwrap_or_default() + "\n",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Unplug Orchestra from every AI installed (before uninstalling it): otherwise each AI
/// keeps trying to start `orchestra mcp`, which is gone.
pub fn unplug_all() -> Vec<(String, Result<(), String>)> {
    let path = shell_path();
    Ai::ALL
        .into_iter()
        .filter(|&ai| installed(ai, &path))
        .map(|ai| (ai.label().to_string(), unplug(ai)))
        .collect()
}

/// Everything Orchestra set up outside its own folder, undone: Claude Code's status line
/// (the person's own comes back) and the AIs' MCP entries. For `orchestra nettoyer`, run by
/// the Windows uninstaller, and the « Avant de désinstaller » button. Returns what was done.
pub fn clean_up_for_uninstall() -> Vec<String> {
    let mut out = vec![];
    match crate::usage::stop_tracking_all() {
        Ok(()) => out.push(
            crate::tr!(
                "Ligne d'état de Claude Code : remise comme avant.",
                "Claude Code's status line: put back as before."
            )
            .to_string(),
        ),
        Err(e) => out.push(crate::trf!(
            "Ligne d'état de Claude Code : {e}",
            "Claude Code's status line: {e}"
        )),
    }
    for (name, r) in unplug_all() {
        out.push(match r {
            Ok(()) => crate::trf!("{name} : débranché.", "{name}: unplugged."),
            Err(e) => crate::trf!("{name} : {e}", "{name}: {e}"),
        });
    }
    out.extend(unlink_skills());
    out
}

/// Orchestra's links to its skills, removed from the AIs' folders for all projects and from
/// those of every project of every space: once Orchestra is gone, no AI reads them. Its copies
/// stay in the data folder. One line, none when there was nothing.
fn unlink_skills() -> Option<String> {
    use crate::skills::link;
    let mut roots = link::user_roots();
    let mut seen = std::collections::HashSet::new();
    for s in crate::space::load().spaces {
        for folder in crate::store::project_folders_in(&crate::store::workspace_path_in(&s.id)) {
            if folder.is_dir() && seen.insert(folder.clone()) {
                roots.extend(link::project_roots(&folder));
            }
        }
    }
    let (n, errors) = link::unlink_all(&crate::skills::github::store_dir(), &roots);
    if n == 0 && errors.is_empty() {
        return None;
    }
    Some(if errors.is_empty() {
        crate::trf!(
            "Skills : retirés des IA ({n} lien(s) d'Orchestra).",
            "Skills: removed from the AIs ({n} link(s) of Orchestra's)."
        )
    } else {
        let e = errors.join(" ; ");
        crate::trf!(
            "Skills : {n} lien(s) retiré(s), mais pas : {e}",
            "Skills: {n} link(s) removed, but not: {e}"
        )
    })
}

/// Plug every AI found, except those the person unplugged (`off`, by key), with the Craft
/// servers switched on (`craft_on`) for those that take them, and the accounts added to them.
/// Slow-ish (runs the CLIs): call it off the UI thread.
pub fn plug_all(exe: &Path, off: &[String], craft_on: &[String]) -> Report {
    let path = shell_path();
    let want = crate::catalog::manual_craft(craft_on);
    let mut out: Report = vec![];
    let added = crate::accounts::try_list().unwrap_or_else(|e| {
        let what = crate::tr!("comptes ajoutés", "added accounts");
        out.push((what.into(), Outcome::Failed(e)));
        vec![]
    });
    for ai in Ai::ALL {
        if off.iter().any(|k| k == ai.key()) || !installed(ai, &path) {
            continue;
        }
        let o = match (ai.agent(&path), ai.toml_file()) {
            (Some(a), _) => plug_cli(&a, exe, &path),
            (None, Some(f)) => plug_toml(&f, exe),
            (None, None) => match ai.json_file() {
                Some(f) => plug_json_for(ai, &f, exe),
                None => continue,
            },
        };
        let plugged = !matches!(o, Outcome::Failed(_));
        out.push((ai.label().to_string(), o));
        if plugged {
            out.extend(craft_lines(ai, craft_sync(ai, &want, &path)));
        }
        for a in added.iter().filter(|a| a.agent.ai() == ai) {
            out.push((account_label(a), plug_account(a, exe)));
        }
    }
    out
}

/// One line for the status bar, only when something changed or failed.
pub fn summary(r: &Report) -> Option<String> {
    let changed: Vec<&str> = r
        .iter()
        .filter(|(_, o)| o.changed())
        .map(|(n, _)| n.as_str())
        .collect();
    let failed: Vec<String> = r
        .iter()
        .filter_map(|(n, o)| {
            if let Outcome::Failed(e) = o {
                Some(format!("{n} ({e})"))
            } else {
                None
            }
        })
        .collect();
    let mut parts = vec![];
    if !changed.is_empty() {
        let mut s = crate::trf!(
            "Branché au tableau de bord : {}",
            "Plugged into the dashboard: {}",
            changed.join(", ")
        );
        if changed.iter().any(|n| n.starts_with("Claude (app")) {
            s.push_str(crate::tr!(
                " — redémarrez l'app Claude pour qu'elle le voie",
                " — restart the Claude app so it sees it"
            ));
        }
        parts.push(s);
    }
    if !failed.is_empty() {
        parts.push(crate::trf!(
            "Échec du branchement : {}",
            "Plugging in failed: {}",
            failed.join(", ")
        ));
    }
    (!parts.is_empty()).then(|| parts.join(". ") + ".")
}

/// The warning for the AIs whose entry starts another Orchestra program than this app
/// (`AiState::elsewhere`): their changes would come from another version. None: there are none.
pub fn elsewhere_summary(states: &[AiState]) -> Option<String> {
    let lines: Vec<String> = states
        .iter()
        .filter_map(|s| {
            let c = s.elsewhere.as_ref()?;
            Some(crate::trf!("{} : {c}", "{}: {c}", s.ai.label()))
        })
        .collect();
    (!lines.is_empty()).then(|| {
        crate::trf!(
            "Ces IA lancent le serveur MCP d'un autre programme Orchestra que cette app :\n{}\nRebranchez-les dans Paramètres › IA pour qu'elles utilisent cette version.",
            "These AIs start the MCP server of another Orchestra program than this app:\n{}\nPlug them in again in Settings › AI so they use this version.",
            lines.join("\n")
        )
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn vibe_command_with_a_space_is_a_list() {
        assert_eq!(vibe_command("/a/orchestra"), "\"/a/orchestra\"");
        let c = vibe_command("/Users/x/Library/Application Support/w-cli");
        assert_eq!(c, "[\"/Users/x/Library/Application Support/w-cli\"]");
        // Read back as written, and as Vibe rewrites it (one item per line).
        let want = Some("/Users/x/Library/Application Support/w-cli".to_string());
        let t = format!("[[mcp_servers]]\nname = \"w\"\ncommand = {c}\n");
        assert_eq!(toml_value(&t, "command"), want);
        let t = "[[mcp_servers]]\nname = \"w\"\ncommand = [\n    \"/Users/x/Library/Application Support/w-cli\",\n]\n";
        assert_eq!(toml_value(t, "command"), want);
    }

    use super::*;

    /// A desktop app counts only when its bundle is there, not from its settings folder.
    #[test]
    fn a_desktop_app_counts_only_when_it_is_there() {
        let base = std::env::temp_dir().join(format!("orch-apps-{}", uuid::Uuid::new_v4().simple()));
        let (sys, user) = (base.join("sys"), base.join("user"));
        std::fs::create_dir_all(sys.join("Cursor.app")).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        // A file named like an app isn't one.
        std::fs::write(user.join("Claude.app"), "").unwrap();
        let dirs = [sys, user.clone()];
        assert!(app_in(&dirs, "Cursor"));
        assert!(!app_in(&dirs, "Claude"));
        std::fs::remove_file(user.join("Claude.app")).unwrap();
        std::fs::create_dir_all(user.join("Claude.app")).unwrap();
        assert!(app_in(&dirs, "Claude"));
        assert!(!app_in(&[], "Claude"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The install offered depends on what the machine has: the tool's command when it is
    /// there, that tool first otherwise, a download page as a last resort.
    #[test]
    fn install_plan_follows_what_the_machine_has() {
        let run = |ai: Ai, tools: &[&str]| match install_plan(ai, |c| tools.contains(&c)) {
            Some(Install::Run(cmd, _)) => cmd,
            Some(Install::Download(url, _)) => format!("page {url}"),
            None => "rien".into(),
        };
        assert_eq!(
            run(Ai::Codex, &["npm"]),
            "npm install -g --prefix \"$HOME/.npm-global\" @openai/codex"
        );
        assert_eq!(
            run(Ai::Codex, &["brew"]),
            "brew install node && npm install -g --prefix \"$HOME/.npm-global\" @openai/codex"
        );
        assert!(run(Ai::Antigravity, &[]).starts_with("curl -fsSL https://antigravity.google/cli/install.sh"));
        // Claude Code needs no Node.js: Anthropic's installer when npm is missing.
        assert_eq!(
            run(Ai::ClaudeCode, &["npm"]),
            "npm install -g --prefix \"$HOME/.npm-global\" @anthropic-ai/claude-code"
        );
        assert!(run(Ai::ClaudeCode, &[]).contains("https://claude.ai/install.sh"));
        assert_eq!(
            run(Ai::Vibe, &["uv", "brew"]),
            "uv tool install mistral-vibe"
        );
        assert_eq!(
            run(Ai::Vibe, &["brew"]),
            "brew install uv && uv tool install mistral-vibe"
        );
        assert!(run(Ai::Vibe, &[]).starts_with("curl -LsSf https://astral.sh/uv/install.sh"));
        assert_eq!(
            run(Ai::Cursor, &["npm"]),
            "page https://cursor.com/download"
        );
        assert_eq!(
            run(Ai::Copilot, &["npm"]),
            "npm install -g --prefix \"$HOME/.npm-global\" @github/copilot"
        );
        // Every AI gets something to click.
        assert!(
            Ai::ALL
                .iter()
                .all(|a| install_plan(*a, |_| false).is_some())
        );
    }

    #[test]
    fn sign_in_uses_claude_codes_command_when_it_tells_its_account() {
        let state = |ai, account| AiState {
            ai,
            installed: true,
            plugged: true,
            elsewhere: None,
            install: None,
            account,
        };
        assert_eq!(
            state(Ai::ClaudeCode, Some(Account::SignedOut)).login(),
            Some(("claude auth login", ""))
        );
        // One too old to tell: started, then asked inside.
        assert_eq!(
            state(Ai::ClaudeCode, None).login(),
            Some(("claude", "/login"))
        );
        assert_eq!(state(Ai::Codex, None).login(), Some(("codex login", "")));
        assert_eq!(state(Ai::Cursor, None).login(), None);
    }

    #[test]
    fn copilot_gets_orchestra_and_the_craft_servers_in_its_json() {
        let dir =
            std::env::temp_dir().join(format!("tia-copilot-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("mcp-config.json");
        std::fs::write(
            &f,
            r#"{"mcpServers":{"mine":{"type":"local","command":"x"}}}"#,
        )
        .unwrap();
        let exe = Path::new("/apps/orchestra");
        assert_eq!(plug_json_for(Ai::Copilot, &f, exe), Outcome::Added);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["mcpServers"][NAME]["type"], "local");
        assert_eq!(v["mcpServers"][NAME]["args"], json!(["mcp"]));
        assert_eq!(v["mcpServers"][NAME]["tools"], json!(["*"]));
        assert_eq!(v["mcpServers"]["mine"]["command"], "x");
        assert_eq!(plug_json_for(Ai::Copilot, &f, exe), Outcome::AlreadyThere);
        // A Craft server in, then out; the person's own under an app's name is left alone.
        let w = launch("wordcraft", "/bin/wordcraft");
        let mut ours = Present::new();
        let r = craft_sync_json(&f, std::slice::from_ref(&w), &mut ours);
        assert_eq!(r, vec![("wordcraft", Outcome::Added)]);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["wordcraft"]["command"], "/bin/wordcraft");
        assert_eq!(v["mcpServers"]["wordcraft"]["type"], "local");
        assert!(craft_sync_json(&f, std::slice::from_ref(&w), &mut ours).is_empty());
        assert!(craft_sync_json(&f, &[], &mut ours).is_empty());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert!(v["mcpServers"].get("wordcraft").is_none());
        assert!(v["mcpServers"].get(NAME).is_some() && v["mcpServers"].get("mine").is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn json_settings_keep_everything_else() {
        let dir = std::env::temp_dir().join(format!("tia-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        std::fs::write(
            &f,
            r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#,
        )
        .unwrap();
        let exe = Path::new("/apps/orchestra");
        assert_eq!(plug_json(&f, exe), Outcome::Added);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"][NAME]["command"], "/apps/orchestra");
        assert!(dir.join("settings.json.bak").exists());
        assert_eq!(plug_json(&f, exe), Outcome::AlreadyThere);
        assert_eq!(
            plug_json(&f, Path::new("/moved/orchestra")),
            Outcome::Updated
        );
        std::fs::write(&f, "{ broken").unwrap();
        assert!(matches!(plug_json(&f, exe), Outcome::Failed(_)));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ broken");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Mistral Vibe's TOML: our table added, put right when the program moved, removed on
    /// unplugging; the person's own settings, comments and other servers never touched.
    #[test]
    fn vibe_toml_keeps_everything_else() {
        let dir = std::env::temp_dir().join(format!("orch-vibe-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("config.toml");
        let mine = "# mes réglages\nactive_model = \"devstral\"\n\n[[mcp_servers]]\nname = \"fetch\"\ntransport = \"stdio\"\ncommand = \"uvx\"\nargs = [\"mcp-server-fetch\"]\n\n[tools.bash]\npermission = \"ask\"\n";
        std::fs::write(&f, mine).unwrap();
        let exe = Path::new("/Applications/Orchestra.app/Contents/MacOS/orchestra");
        assert_eq!(plug_toml(&f, exe), Outcome::Added);
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(
            text.starts_with(mine),
            "the file as it was, then our table:\n{text}"
        );
        assert!(
            text.contains("name = \"orchestra\"")
                && text
                    .contains("command = \"/Applications/Orchestra.app/Contents/MacOS/orchestra\"")
                && text.contains("args = [\"mcp\"]")
        );
        assert!(toml_has(&f));
        assert!(dir.join("config.toml.bak").exists());
        assert_eq!(plug_toml(&f, exe), Outcome::AlreadyThere);
        // Moved: one table, the new path.
        assert_eq!(
            plug_toml(&f, Path::new("/moved/orchestra")),
            Outcome::Updated
        );
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text.matches("name = \"orchestra\"").count(), 1);
        assert!(text.contains("/moved/orchestra") && !text.contains("/Applications/Orchestra.app"));
        assert!(
            text.contains("name = \"fetch\"")
                && text.contains("[tools.bash]")
                && text.contains("# mes réglages")
        );
        // Unplugged: back to the person's settings only.
        unplug_toml(&f).unwrap();
        assert!(!toml_has(&f));
        assert_eq!(
            std::fs::read_to_string(&f).unwrap().trim_end(),
            mine.trim_end()
        );
        // No file yet: one is made. A path with quotes stays valid TOML.
        let new = dir.join("neuf").join("config.toml");
        assert_eq!(
            plug_toml(&new, Path::new("/a \"b\"/orchestra")),
            Outcome::Added
        );
        assert!(
            std::fs::read_to_string(&new)
                .unwrap()
                .contains(r#"command = ["/a \"b\"/orchestra"]"#)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    // The stand-in is a shell script: Unix only.
    #[cfg(unix)]
    #[test]
    fn fake_claude_cli() {
        // A stand-in "claude" that knows the server under an old path.
        let base = std::env::temp_dir().join(format!("tia-setup-cli-{}", std::process::id()));
        std::fs::create_dir_all(base.join("bin")).unwrap();
        let log = base.join("log");
        let bin = base.join("bin/claude");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$@\" >> {}\nif [ \"$2\" = get ]; then echo 'Command: /old/orchestra'; fi\nexit 0\n", log.display()),
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let agent = Agent {
            tool: Tool::ClaudeCode,
            bin,
        };
        assert_eq!(
            plug_cli(&agent, Path::new("/new/orchestra"), "/usr/bin:/bin"),
            Outcome::Updated
        );
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("mcp remove orchestra -s user"));
        assert!(calls.contains("mcp add --scope user orchestra -- /new/orchestra mcp"));
        let _ = std::fs::remove_dir_all(base);
    }

    fn launch(id: &'static str, cmd: &str) -> crate::catalog::CraftLaunch {
        crate::catalog::CraftLaunch {
            name: id,
            command: PathBuf::from(cmd),
            args: vec!["mcp".into()],
        }
    }

    /// Only the entries Orchestra wrote (those in its record) are replaced or removed; a server
    /// of the person's own under an app's name is left alone, even one running the app's tool.
    #[test]
    fn craft_plan_only_touches_its_own_entries() {
        let want = vec![
            launch("wordcraft", "/bin/wordcraft-cli"),
            launch("deckcraft", "/new/deckcraft-cli"),
            launch("pdfcraft", "/bin/pdfcraft-cli"),
            launch("gridcraft", "/bin/gridcraft-cli"),
        ];
        let present: Present = [
            ("wordcraft", "/bin/wordcraft-cli"),
            ("deckcraft", "/old/deckcraft-cli"),
            ("pdfcraft", "/usr/bin/my-pdf-server"),
            ("cadcraft", "C:\\tools\\cadcraft-cli.exe"),
            ("lightcraft", "npx"),
            ("slidecraft", "/home/me/bin/slidecraft-cli"),
            ("orchestra", "/apps/orchestra"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
        // What Orchestra wrote; slidecraft was added by hand following the app's own docs.
        let ours: Present = [
            ("wordcraft", "/bin/wordcraft-cli"),
            ("deckcraft", "/old/deckcraft-cli"),
            ("cadcraft", "C:\\tools\\cadcraft-cli.exe"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
        // In the order of the apps; wordcraft already right; lightcraft (npx) is the person's.
        assert_eq!(
            craft_plan(&want, &present, &ours),
            [
                CraftChange::Replace(launch("deckcraft", "/new/deckcraft-cli")),
                CraftChange::Add(launch("gridcraft", "/bin/gridcraft-cli")),
                CraftChange::Foreign("pdfcraft"),
                CraftChange::Remove("cadcraft"),
            ]
        );
        // Nothing wanted: ours go, the person's stay (slidecraft too, though it runs the tool).
        assert_eq!(
            craft_plan(&[], &present, &ours),
            [
                CraftChange::Remove("wordcraft"),
                CraftChange::Remove("deckcraft"),
                CraftChange::Remove("cadcraft"),
            ]
        );
        // Nothing recorded (first start after an update, every app off): nothing removed.
        assert!(craft_plan(&[], &present, &vec![]).is_empty());
        // A recorded name whose program the person changed since is theirs now.
        assert!(craft_ours("wordcraft", "/bin/wordcraft-cli", &ours));
        assert!(!craft_ours("wordcraft", "/home/me/wordcraft-cli", &ours));
    }

    #[test]
    fn the_servers_present_are_read_from_each_ai_settings() {
        let claude = r#"{"numStartups":3,"mcpServers":{"orchestra":{"command":"/a/orchestra","args":["mcp"]},"wordcraft":{"command":"/b/wordcraft-cli"}}}"#;
        assert_eq!(
            claude_present(claude),
            [
                ("orchestra".to_string(), "/a/orchestra".to_string()),
                ("wordcraft".to_string(), "/b/wordcraft-cli".to_string())
            ]
        );
        assert!(claude_present("not json").is_empty());
        let codex = "model = \"gpt-5\"\n\n[mcp_servers.orchestra]\ncommand = \"/a/orchestra\"\nargs = [\"mcp\"]\n\n[mcp_servers.wordcraft]\ncommand = '/b c/wordcraft-cli'\n\n[mcp_servers.wordcraft.env]\nX = \"1\"\n\n[mcp_servers.\"deckcraft\"] # mine\ncommand = \"/q\\\"x/deckcraft-cli\"\n";
        assert_eq!(
            codex_present(codex),
            [
                ("orchestra".to_string(), "/a/orchestra".to_string()),
                ("wordcraft".to_string(), "/b c/wordcraft-cli".to_string()),
                ("deckcraft".to_string(), "/q\"x/deckcraft-cli".to_string())
            ]
        );
        let vibe = "active_model = \"x\"\n\n[[mcp_servers]]\nname = \"fetch\"\ncommand = \"uvx\"\n\n[tools.bash]\npermission = \"ask\"\n";
        assert_eq!(vibe_present(vibe), [("fetch".to_string(), "uvx".to_string())]);
    }

    /// Mistral Vibe: the Craft tables added beside the person's settings and Orchestra's,
    /// replaced when the tool moved, removed when switched off; a server of the person's own
    /// under an app's name never touched.
    #[test]
    fn vibe_gets_the_craft_tables_and_loses_them() {
        let dir = std::env::temp_dir().join(format!("orch-vibe-craft-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("config.toml");
        let mine = "# mes réglages\nactive_model = \"devstral\"\n\n[[mcp_servers]]\nname = \"pdfcraft\"\ntransport = \"stdio\"\ncommand = \"/mine/pdf-server\"\n";
        std::fs::write(&f, mine).unwrap();
        assert_eq!(plug_toml(&f, Path::new("/apps/orchestra")), Outcome::Added);
        let want = vec![
            launch("wordcraft", "/bin/wordcraft-cli"),
            launch("pdfcraft", "/bin/pdfcraft-cli"),
        ];
        let mut ours = vec![];
        let r = craft_sync_toml(&f, &want, &mut ours);
        assert_eq!(r[0], ("wordcraft", Outcome::Added));
        assert_eq!(ours, [("wordcraft".to_string(), "/bin/wordcraft-cli".to_string())]);
        assert!(matches!(r[1], ("pdfcraft", Outcome::Failed(_))));
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.starts_with(mine), "{text}");
        assert!(toml_has(&f), "Orchestra's table stays");
        assert!(text.contains("name = \"wordcraft\"\ntransport = \"stdio\"\ncommand = \"/bin/wordcraft-cli\"\nargs = [\"mcp\"]"));
        assert!(!text.contains("/bin/pdfcraft-cli"));
        // Again: nothing to do.
        assert!(craft_sync_toml(&f, &want, &mut ours).iter().all(|(_, o)| matches!(o, Outcome::Failed(_))));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), text);
        // The tool moved: one table, the new path.
        let r = craft_sync_toml(&f, &[launch("wordcraft", "/new/wordcraft-cli")], &mut ours);
        assert_eq!(r, [("wordcraft", Outcome::Updated)]);
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text.matches("name = \"wordcraft\"").count(), 1);
        assert!(text.contains("/new/wordcraft-cli") && !text.contains("/bin/wordcraft-cli"));
        // Orchestra's own plugging keeps the Craft tables.
        assert_eq!(plug_toml(&f, Path::new("/moved/orchestra")), Outcome::Updated);
        assert!(std::fs::read_to_string(&f).unwrap().contains("/new/wordcraft-cli"));
        // Switched off: back to the person's settings and Orchestra's.
        assert!(craft_sync_toml(&f, &[], &mut ours).is_empty());
        assert!(ours.is_empty());
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(!text.contains("wordcraft") && text.contains("/mine/pdf-server") && toml_has(&f));
        unplug_toml(&f).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap().trim_end(), mine.trim_end());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Claude Code and Codex: added through their `mcp add` (Claude Code at user scope),
    /// replaced when the tool moved, removed when no longer wanted.
    // The stand-in is a shell script: Unix only.
    #[cfg(unix)]
    #[test]
    fn claude_and_codex_get_the_craft_servers_through_their_cli() {
        let base = std::env::temp_dir().join(format!("orch-craft-cli-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(base.join("bin")).unwrap();
        let log = base.join("log");
        let bin = base.join("bin/ai");
        std::fs::write(&bin, format!("#!/bin/sh\necho \"$@\" >> {}\nexit 0\n", log.display())).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let present: Present = [
            ("deckcraft", "/old/deckcraft-cli"),
            ("pdfcraft", "/bin/pdfcraft-cli"),
            ("gridcraft", "/bin/gridcraft-cli"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
        // gridcraft was added by the person: never removed.
        let ours: Present = [
            ("deckcraft", "/old/deckcraft-cli"),
            ("pdfcraft", "/bin/pdfcraft-cli"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
        let want = vec![
            launch("wordcraft", "/bin/wordcraft-cli"),
            launch("deckcraft", "/new/deckcraft-cli"),
        ];
        let claude = Agent { tool: Tool::ClaudeCode, bin: bin.clone() };
        let mut mine = ours.clone();
        let r = craft_sync_cli(&claude, &want, &present, &mut mine, "/usr/bin:/bin");
        assert_eq!(r, [("wordcraft", Outcome::Added), ("deckcraft", Outcome::Updated)]);
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("mcp add --scope user wordcraft -- /bin/wordcraft-cli mcp\n"), "{calls}");
        assert!(calls.contains("mcp remove deckcraft -s user\nmcp add --scope user deckcraft -- /new/deckcraft-cli mcp\n"), "{calls}");
        assert!(calls.contains("mcp remove pdfcraft -s user\n"), "{calls}");
        assert!(!calls.contains("gridcraft"), "{calls}");
        mine.sort();
        assert_eq!(
            mine,
            [
                ("deckcraft".to_string(), "/new/deckcraft-cli".to_string()),
                ("wordcraft".to_string(), "/bin/wordcraft-cli".to_string()),
            ]
        );
        std::fs::remove_file(&log).unwrap();
        let codex = Agent { tool: Tool::Codex, bin };
        craft_sync_cli(&codex, &want[..1], &present, &mut ours.clone(), "/usr/bin:/bin");
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            calls,
            "mcp add wordcraft -- /bin/wordcraft-cli mcp\nmcp remove deckcraft\nmcp remove pdfcraft\n"
        );
        let _ = std::fs::remove_dir_all(base);
    }

    fn added(agent: crate::auto::Agent, home: PathBuf) -> Added {
        std::fs::create_dir_all(&home).unwrap();
        Added {
            id: crate::model::new_id(),
            agent,
            name: "travail".into(),
            home,
        }
    }

    /// A stand-in for `claude` and `codex`: it writes in the folder its account's variable
    /// names, as they do, and notes that folder and what it was asked.
    #[cfg(unix)]
    fn fake_ai(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("ai");
        let script = r#"#!/bin/sh
echo "${CLAUDE_CONFIG_DIR-none}|${CODEX_HOME-none}|$*" >> "$(dirname "$0")/log"
for last; do prev=$exe; exe=$last; done
case "$*" in
  "mcp add --scope user orchestra -- "*)
    printf '{"theme":"dark","mcpServers":{"orchestra":{"command":"%s"}}}' "$prev" > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  "mcp add orchestra -- "*)
    printf 'model = "x"\n\n[mcp_servers.orchestra]\ncommand = "%s"\n' "$prev" > "$CODEX_HOME/config.toml" ;;
  "mcp remove orchestra -s user") echo '{"theme":"dark"}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  "mcp remove orchestra") echo 'model = "x"' > "$CODEX_HOME/config.toml" ;;
  *) exit 1 ;;
esac
"#;
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    /// Each AI's added account gets the entry in its own folder, has it put right when the
    /// program moved, and loses it once unplugged.
    #[cfg(unix)]
    #[test]
    fn an_added_account_is_plugged_then_unplugged_in_its_own_folder() {
        use crate::auto::Agent as Auto;
        let d = std::env::temp_dir().join(format!("orch-added-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        let bin = fake_ai(&d);
        let path = "/usr/bin:/bin";
        let (old, new) = (Path::new("/old/orchestra"), Path::new("/new/orchestra"));
        for agent in [Auto::ClaudeCode, Auto::Codex, Auto::Vibe] {
            // A space, as in « Application Support ».
            let a = added(agent, d.join(format!("un compte {}", agent.bin())));
            let mut ours = None;
            let mut plug = |exe| plug_account_with(&a, exe, Some(&bin), path, &mut ours);
            assert_eq!(plug(old), Outcome::Added, "{agent:?}");
            assert_eq!(plug(old), Outcome::AlreadyThere, "{agent:?}");
            assert_eq!(plug(new), Outcome::Updated, "{agent:?}");
            assert_eq!(account_entry(&a), Ok(Some("/new/orchestra".into())));
            assert_eq!(ours.as_deref(), Some("/new/orchestra"));
            unplug_account_with(&a, Some(&bin), path, &mut ours).unwrap();
            assert_eq!((account_entry(&a), ours), (Ok(None), None), "{agent:?}");
        }
        // Each was named by its own variable, with its folder as kept.
        let calls = std::fs::read_to_string(d.join("log")).unwrap();
        assert_eq!(calls.lines().count(), 8, "{calls}");
        for l in calls.lines() {
            let claude = format!("{}|none|", d.join("un compte claude").display());
            let codex = format!("none|{}|", d.join("un compte codex").display());
            assert!(l.starts_with(&claude) || l.starts_with(&codex), "{l}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// The same with the AIs installed here, in temporary folders: to run by hand after one of
    /// their updates. The usual accounts are never touched.
    #[test]
    #[ignore = "runs the AIs installed on this computer"]
    fn the_installed_ais_take_the_entry_on_an_added_account() {
        use crate::auto::Agent as Auto;
        crate::store::test_data_dir();
        let d = std::env::temp_dir().join(format!("orch-real-{}", uuid::Uuid::new_v4().simple()));
        let path = shell_path();
        for agent in [Auto::ClaudeCode, Auto::Codex, Auto::Vibe] {
            if !installed(agent.ai(), &path) {
                eprintln!("{} isn't installed", agent.label());
                continue;
            }
            let a = added(agent, d.join(format!("un compte {}", agent.bin())));
            let (old, new) = (Path::new("/old x/orchestra"), Path::new("/new x/orchestra"));
            assert_eq!(plug_account(&a, old), Outcome::Added, "{agent:?}");
            assert_eq!(plug_account(&a, old), Outcome::AlreadyThere, "{agent:?}");
            assert_eq!(plug_account(&a, new), Outcome::Updated, "{agent:?}");
            assert_eq!(account_entry(&a), Ok(Some("/new x/orchestra".into())));
            unplug_account(&a).unwrap();
            assert_eq!(account_entry(&a), Ok(None), "{agent:?}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// An entry the person made in an added account is neither replaced nor removed, even one
    /// that starts no program; settings that can't be read are left alone.
    #[test]
    fn an_added_account_keeps_the_persons_own_entry() {
        use crate::auto::Agent as Auto;
        let d = std::env::temp_dir().join(format!("orch-own-{}", uuid::Uuid::new_v4().simple()));
        let exe = Path::new("/apps/orchestra");
        for (agent, mine) in [
            (Auto::ClaudeCode, r#"{"mcpServers":{"orchestra":{"command":"/mine/orchestra"}}}"#),
            (Auto::ClaudeCode, r#"{"mcpServers":{"orchestra":{"type":"http","url":"http://x"}}}"#),
            (Auto::Codex, "[mcp_servers.orchestra]\ncommand = \"/mine/orchestra\"\n"),
            (Auto::Vibe, "[[mcp_servers]]\nname = \"orchestra\"\ncommand = \"/mine/orchestra\"\n"),
            // Made by hand with this very program: still the person's.
            (Auto::ClaudeCode, r#"{"mcpServers":{"orchestra":{"command":"/apps/orchestra"}}}"#),
            (Auto::Codex, "[mcp_servers.orchestra]\ncommand = \"/apps/orchestra\"\n"),
            (Auto::Vibe, "[[mcp_servers]]\nname = \"orchestra\"\ncommand = \"/apps/orchestra\"\n"),
        ] {
            let a = added(agent, d.join(crate::model::new_id()));
            let file = account_settings(&a);
            std::fs::write(&file, mine).unwrap();
            // No program to run: anything but leaving it would fail.
            let mut ours = None;
            let o = plug_account_with(&a, exe, None, "", &mut ours);
            assert_eq!((o, &ours), (Outcome::AlreadyThere, &None), "{agent:?}");
            assert_eq!(unplug_account_with(&a, None, "", &mut ours), Ok(()));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        }
        let a = added(Auto::ClaudeCode, d.join("cassé"));
        std::fs::write(account_settings(&a), "{ broken").unwrap();
        let o = plug_account_with(&a, exe, None, "", &mut None);
        assert!(matches!(o, Outcome::Failed(_)));
        assert!(unplug_account_with(&a, None, "", &mut None).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// An account whose folder is gone is told by its name, its folder isn't made again, and
    /// the next one is plugged all the same.
    #[test]
    fn a_failure_on_one_account_is_named_and_leaves_the_others() {
        use crate::auto::Agent as Auto;
        let d = std::env::temp_dir().join(format!("orch-gone-{}", uuid::Uuid::new_v4().simple()));
        let gone = added(Auto::Vibe, d.join("parti"));
        std::fs::remove_dir(&gone.home).unwrap();
        let mut there = added(Auto::Vibe, d.join("là"));
        there.name = "client".into();
        let exe = Path::new("/apps/orchestra");
        let problems = account_problems([&gone, &there].into_iter(), |a| {
            match plug_account_with(a, exe, None, "", &mut None) {
                Outcome::Failed(e) => Err(e),
                _ => Ok(()),
            }
        });
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("travail"), "{problems:?}");
        assert!(!gone.home.exists());
        assert_eq!(account_entry(&there), Ok(Some("/apps/orchestra".into())));
        // Nothing to take out of a folder that is gone.
        assert_eq!(unplug_account_with(&gone, None, "", &mut None), Ok(()));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn what_was_written_in_an_account_is_remembered() {
        crate::store::test_data_dir();
        let (a, b) = (crate::model::new_id(), crate::model::new_id());
        with_account_record(&a, |ours| *ours = Some("/x/orchestra".into()));
        with_account_record(&b, |ours| assert_eq!(*ours, None));
        with_account_record(&a, |ours| assert_eq!(ours.take().as_deref(), Some("/x/orchestra")));
        with_account_record(&a, |ours| assert_eq!(*ours, None));
    }

    #[test]
    fn summary_only_when_useful() {
        assert_eq!(
            summary(&vec![("Claude Code".into(), Outcome::AlreadyThere)]),
            None
        );
        let s = summary(&vec![
            ("Codex".into(), Outcome::Added),
            ("Gemini CLI".into(), Outcome::Failed("x".into())),
        ])
        .unwrap();
        assert!(s.contains("Codex") && s.contains("Gemini CLI (x)"));
    }

    /// The program of Orchestra's entry is read in each AI's own settings format, and only
    /// under Orchestra's name.
    #[test]
    fn the_registered_program_is_read_in_each_settings_format() {
        let claude = r#"{"mcpServers":{"wordcraft":{"command":"/w"},"orchestra":{"type":"stdio","command":"/A/orchestra","args":["mcp"]}}}"#;
        assert_eq!(
            entry_command(Ai::ClaudeCode, claude),
            Some("/A/orchestra".into())
        );
        let codex = "model = \"x\"\n\n[mcp_servers.orchestra]\ncommand = \"/B/orchestra\"\nargs = [\"mcp\"]\n\n[mcp_servers.orchestra.env]\nK = \"v\"\n";
        assert_eq!(entry_command(Ai::Codex, codex), Some("/B/orchestra".into()));
        let vibe = toml_entry(Path::new("/C d/orchestra"));
        assert_eq!(entry_command(Ai::Vibe, &vibe), Some("/C d/orchestra".into()));
        let copilot = copilot_entry("/D/orchestra", &["mcp".to_string()]);
        let json = json!({ "mcpServers": { NAME: copilot } }).to_string();
        assert_eq!(entry_command(Ai::Copilot, &json), Some("/D/orchestra".into()));
        assert_eq!(entry_command(Ai::Cursor, &json), Some("/D/orchestra".into()));
        // No entry of ours, an empty program, or a file that doesn't parse: nothing to tell.
        assert_eq!(entry_command(Ai::ClaudeCode, r#"{"mcpServers":{"other":{"command":"/x"}}}"#), None);
        assert_eq!(entry_command(Ai::Codex, "[mcp_servers.orchestra]\nargs = []\n"), None);
        assert_eq!(entry_command(Ai::Cursor, "{ not json"), None);
        assert_eq!(entry_command(Ai::Cursor, r#"{"mcpServers":{"orchestra":{"command":""}}}"#), None);
    }

    /// The same program by its path or through a link; another one even when its path holds
    /// this one's (`orchestra` in `orchestra-test`).
    #[test]
    fn the_same_program_is_told_through_links_not_by_a_shared_prefix() {
        let dir =
            std::env::temp_dir().join(format!("orch-program-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("orchestra");
        std::fs::write(&exe, "x").unwrap();
        let other = dir.join("orchestra-test");
        std::fs::write(&other, "y").unwrap();
        assert!(same_program(&exe.display().to_string(), &exe));
        assert!(!same_program(&other.display().to_string(), &exe));
        let via = dir.join("sub").join("..").join("orchestra");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        assert!(same_program(&via.display().to_string(), &exe));
        #[cfg(unix)]
        {
            let link = dir.join("lien");
            std::os::unix::fs::symlink(&exe, &link).unwrap();
            assert!(same_program(&link.display().to_string(), &exe));
        }
        // A program gone (an old copy deleted) is another one.
        assert!(!same_program(&dir.join("gone").display().to_string(), &exe));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only the AIs whose entry starts another program are told, each with that program.
    #[test]
    fn the_warning_lists_the_ais_plugged_elsewhere() {
        let st = |ai, elsewhere: Option<&str>| AiState {
            ai,
            installed: true,
            plugged: true,
            elsewhere: elsewhere.map(String::from),
            install: None,
            account: None,
        };
        assert_eq!(elsewhere_summary(&[st(Ai::ClaudeCode, None)]), None);
        let s = elsewhere_summary(&[
            st(Ai::ClaudeCode, None),
            st(Ai::Codex, Some("/old/orchestra")),
        ])
        .unwrap();
        assert!(s.contains("/old/orchestra") && s.contains("Codex"));
        assert!(!s.contains("Claude Code"));
    }
}
