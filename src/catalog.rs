//! The models each AI able to work alone can be started with: the base for choosing, step by
//! step, the cheapest model able to do the work (later steps class them and pass the choice).
//!
//! Where the AI keeps a list of its own on this computer, that list wins, since it follows its
//! account and its version:
//! - Mistral Vibe: `$VIBE_HOME/model_catalog_cache.json` (the catalog of the account, fetched
//!   by Vibe itself; one entry per account, the newest is read), plus the `[[models]]` the
//!   person added to `config.toml`;
//! - Codex: `$CODEX_HOME/models_cache.json` (the models of the account, fetched by Codex);
//! - Antigravity: what `agy models` prints for the account, asked in the background and kept
//!   in memory (`agy_current`).
//!
//! Claude Code keeps none: its names are the ones its `--model` option takes, written here
//! (`builtin`). The same goes for Codex and Antigravity while their list isn't there yet; Vibe
//! then has none, and keeps the person's default model.

// Some of it is only read by the tests until the next steps (display, imposed models).
#![allow(dead_code)]

use crate::LockOrRecover;
use crate::auto::Agent;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One model an AI can be started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    /// The name the AI takes: its `--model` option (Claude Code, Codex, Gemini CLI) or
    /// `active_model` of its settings (Mistral Vibe).
    pub id: String,
    /// The name shown to the person.
    pub label: String,
    /// The account's plan doesn't include it (Vibe's catalog says so): listed, never chosen
    /// on its own.
    pub needs_higher_plan: bool,
    /// Light, intermediate or high-end: what the model can be trusted with.
    pub tier: Tier,
    /// Rough public price, in US cents per million output tokens: only meant to compare models,
    /// across AIs too, never shown as a bill.
    pub cost_cents: u32,
}

/// What a model can be trusted with, from the cheapest to the most capable.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Short, well-framed work: commit messages, versions, splitting a text into tasks.
    Light,
    /// Ordinary steps: a bounded change in a few files.
    Mid,
    /// Hard steps: design, wide changes, tricky bugs.
    High,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Light => "léger",
            Tier::Mid => "intermédiaire",
            Tier::High => "haut de gamme",
        }
    }
}

/// The tier and rough cost of a model, from the words of its name and label (`gemini-2.5-flash`,
/// `GPT-5.2 Codex`…). Prices are the public ones per million output tokens, rounded: enough to
/// tell a cheap model from a dear one. A name nobody knows yet counts as intermediate.
pub fn classify(id: &str, label: &str) -> (Tier, u32) {
    let text = format!("{id} {label}").to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |w: &str| words.contains(&w);
    // Claude (prices of the 5.5 / 5.2 generation). Fable and Mythos are above Opus, at twice
    // its price: the same tier, so the cheaper Opus is the one chosen for high-end work.
    if has("fable") || has("mythos") {
        return (Tier::High, 4000);
    }
    if has("opus") {
        return (Tier::High, 2000);
    }
    if has("sonnet") {
        return (Tier::Mid, 1000);
    }
    if has("haiku") {
        return (Tier::Light, 50);
    }
    // Gemini (word by word, so « gemini » isn't read as « mini »)
    if has("gemini") {
        return if has("lite") {
            (Tier::Light, 40)
        } else if has("flash") {
            (Tier::Mid, 250)
        } else {
            (Tier::High, 1000)
        };
    }
    // Light words shared by several families: gpt-5-mini, codex-mini, devstral-small…
    if has("nano") || has("tiny") {
        return (Tier::Light, 40);
    }
    if has("mini") {
        return (Tier::Light, 200);
    }
    if has("small") || has("ministral") {
        return (Tier::Light, 30);
    }
    // OpenAI
    if has("gpt") || has("codex") || has("o3") || has("o4") {
        return (Tier::High, 1000);
    }
    // Mistral
    if has("large") {
        return (Tier::High, 600);
    }
    if has("codestral") {
        return (Tier::Mid, 90);
    }
    if has("medium") || has("devstral") || has("magistral") || has("mistral") {
        return (Tier::Mid, 200);
    }
    (Tier::Mid, 500)
}

impl ModelInfo {
    fn new(id: &str, label: &str) -> ModelInfo {
        let (tier, cost_cents) = classify(id, label);
        ModelInfo {
            id: id.to_string(),
            label: label.to_string(),
            needs_higher_plan: false,
            tier,
            cost_cents,
        }
    }
}

/// The names written in Orchestra (`AgentSpec::models`), when the AI keeps no list on this computer. Claude Code's
/// aliases follow the latest model of each family. None for Vibe: without a list of its own,
/// a name written here would only replace the person's default model.
pub fn builtin(agent: Agent) -> Vec<ModelInfo> {
    agent
        .spec()
        .models
        .iter()
        .map(|(id, label)| ModelInfo::new(id, label))
        .collect()
}

/// The models `agent` can be started with on this computer: its own list when it keeps one,
/// else the names written in Orchestra. Empty for Vibe without a list of its own, or whose
/// every model is hidden: it is then left to the person's default.
pub fn available(agent: Agent) -> Vec<ModelInfo> {
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let found = match agent {
        Agent::Codex => codex_models(&read(codex_home().join("models_cache.json"))),
        Agent::Vibe => {
            let dir = crate::setup::vibe_config()
                .parent()
                .map(PathBuf::from)
                .unwrap_or_default();
            vibe_current(
                vibe_catalog(&read(dir.join("model_catalog_cache.json")), unix_now()),
                &vibe_hidden(&[
                    read(dir.join("experiment_eval_cache.json")),
                    read(dir.join("experiment_held_eval_cache.json")),
                ]),
                vibe_config_models(&read(crate::setup::vibe_config())),
            )
        }
        Agent::Antigravity => agy_current(),
        Agent::ClaudeCode | Agent::Copilot => Vec::new(),
        Agent::OpenCode | Agent::Kimi | Agent::Qwen | Agent::Kiro => Vec::new(),
    };
    if found.is_empty() {
        builtin(agent)
    } else {
        found
    }
}

/// How long `agy models` may take, and how long its list is kept; a run that gave none (not
/// signed in, no network) is tried again sooner.
const AGY_LIMIT: Duration = Duration::from_secs(20);
const AGY_KEPT: Duration = Duration::from_secs(60 * 60);
const AGY_RETRY: Duration = Duration::from_secs(60);

/// The list an AI's own command prints (`agy models`, `opencode models`), as last read.
struct AskedList {
    models: Vec<ModelInfo>,
    /// When it was last asked for, and whether that run gave a list.
    asked: Option<Instant>,
    good: bool,
    busy: bool,
}

impl AskedList {
    const fn new() -> AskedList {
        AskedList {
            models: Vec::new(),
            asked: None,
            good: false,
            busy: false,
        }
    }

    /// Whether it is time to ask again; then the caller does, and gives the answer to `got`.
    fn ask(&mut self, now: Instant) -> bool {
        let kept = if self.good { AGY_KEPT } else { AGY_RETRY };
        let due = self
            .asked
            .is_none_or(|t| now.saturating_duration_since(t) >= kept);
        if self.busy || !due {
            return false;
        }
        (self.busy, self.asked) = (true, Some(now));
        true
    }

    /// An empty answer keeps the list there was.
    fn got(&mut self, models: Vec<ModelInfo>) {
        (self.busy, self.good) = (false, !models.is_empty());
        if self.good {
            self.models = models;
        }
    }
}

static AGY: Mutex<AskedList> = Mutex::new(AskedList::new());

/// Antigravity's models as last read, empty before the first answer. Never waits: the command
/// runs on a thread, and its answer is there for a later call. Tests never ask this computer.
fn agy_current() -> Vec<ModelInfo> {
    if cfg!(test) {
        return Vec::new();
    }
    let mut list = AGY.lock_or_recover();
    if list.ask(Instant::now()) {
        std::thread::spawn(|| {
            let models = agy_read(&crate::sync::shell_path(), AGY_LIMIT);
            AGY.lock_or_recover().got(models);
        });
    }
    list.models.clone()
}

static OPENCODE: Mutex<AskedList> = Mutex::new(AskedList::new());

/// The models of the providers connected in OpenCode (`provider/model`), as last read, empty
/// before the first answer, which calls `wake`. Only offered to the person: they aren't in
/// `available`, from which Orchestra chooses by itself.
pub fn opencode_connected(wake: impl FnOnce() + Send + 'static) -> Vec<ModelInfo> {
    if cfg!(test) {
        return Vec::new();
    }
    let mut list = OPENCODE.lock_or_recover();
    if list.ask(Instant::now()) {
        std::thread::spawn(|| {
            let path = crate::sync::shell_path();
            let models = crate::sync::which("opencode", &path).map(|bin| {
                let mut cmd = crate::proc::command(bin);
                // Its own server for the time of the answer: none is left running.
                cmd.args(["models", "--standalone"]).env("PATH", &path);
                if let Some(home) = dirs::home_dir() {
                    cmd.current_dir(home);
                }
                opencode_models(&crate::proc::output_within(cmd, AGY_LIMIT).unwrap_or_default())
            });
            OPENCODE.lock_or_recover().got(models.unwrap_or_default());
            wake();
        });
    }
    list.models.clone()
}

/// What `opencode models` prints (2.6.7): one `provider/model` a line; the model's own name
/// may hold a « / » (`openrouter/qwen/qwen4-coder`).
fn opencode_models(text: &str) -> Vec<ModelInfo> {
    let mut out: Vec<ModelInfo> = Vec::new();
    for id in text.lines().map(str::trim).filter(|l| provider_model(l)) {
        let (_, label) = id.split_once('/').unwrap_or(("", id));
        if !out.iter().any(|m| m.id == id) {
            out.push(ModelInfo::new(id, label));
        }
    }
    out
}

/// A model named as OpenCode does, `provider/model`.
pub fn provider_model(id: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "._:-/@".contains(c);
    id.len() <= 160
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.split_once('/').is_some_and(|(p, m)| !p.is_empty() && !m.is_empty())
        && id.chars().all(fits)
}

/// The subscription or service behind a provider of OpenCode, as the person knows it.
pub fn provider_label(id: &str) -> &str {
    match id {
        "opencode" => "OpenCode Zen",
        "openai" => "ChatGPT / OpenAI",
        "github-copilot" => "GitHub Copilot",
        "gitlab" => "GitLab Duo",
        "ollama" => "Ollama",
        "anthropic" => "Anthropic (API)",
        id => id,
    }
}

/// `models` by provider, in the order they come.
pub fn by_provider(models: &[ModelInfo]) -> Vec<(&str, Vec<&ModelInfo>)> {
    let mut out: Vec<(&str, Vec<&ModelInfo>)> = Vec::new();
    for m in models {
        let provider = m.id.split('/').next().unwrap_or_default();
        match out.iter_mut().find(|(p, _)| *p == provider) {
            Some((_, list)) => list.push(m),
            None => out.push((provider, vec![m])),
        }
    }
    out
}

/// Runs the `agy models` found on `path`; empty without it, or when it gives no list in time.
fn agy_read(path: &str, limit: Duration) -> Vec<ModelInfo> {
    let Some(bin) = crate::sync::which("agy", path) else {
        return Vec::new();
    };
    let mut cmd = crate::proc::command(bin);
    cmd.arg("models").env("PATH", path);
    if let Some(home) = dirs::home_dir() {
        cmd.current_dir(home);
    }
    agy_models(&crate::proc::output_within(cmd, limit).unwrap_or_default())
}

/// What `agy models` prints (agy 1.6.2): one model a line, « id<tab>label », once per thinking
/// level (`gemini-helium-high`, « Gemini Helium (High) »). The levels are brought back to one
/// model: `--model gemini-helium` takes any `--effort`, and `--model gemini-helium-high` with
/// another one is refused, which would stop a session at once. The other lines (« Fetching
/// available models... », « Please sign in to view available models ») hold no tab.
fn agy_models(text: &str) -> Vec<ModelInfo> {
    let mut out: Vec<ModelInfo> = Vec::new();
    for line in text.lines() {
        let Some((id, label)) = line.split_once('\t') else {
            continue;
        };
        let (id, label) = without_level(id.trim(), label.trim());
        if plain(id) && !id.starts_with('-') && !out.iter().any(|m| m.id == id) {
            out.push(ModelInfo::new(id, if label.is_empty() { id } else { label }));
        }
    }
    out
}

/// `id` and `label` without the thinking level both end with; as they are when they don't.
fn without_level<'a>(id: &'a str, label: &'a str) -> (&'a str, &'a str) {
    let split = || {
        let (base, level) = id.rsplit_once('-')?;
        let (name, said) = label.strip_suffix(')')?.rsplit_once('(')?;
        let known = ["none", "low", "medium", "high", "xhigh", "max"].contains(&level);
        (known && !base.is_empty() && said.eq_ignore_ascii_case(level))
            .then(|| (base, name.trim_end()))
    };
    split().unwrap_or((id, label))
}

/// Seconds since 1970, as Vibe stamps its cache.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn codex_home() -> PathBuf {
    crate::setup::current_home(Agent::Codex)
}

/// Codex's `models_cache.json`: `{"models": [{"slug", "display_name", "visibility"…}]}`; the
/// models it hides from its own picker (`visibility: "hide"`) are left out.
fn codex_models(text: &str) -> Vec<ModelInfo> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out: Vec<ModelInfo> = Vec::new();
    for m in v["models"].as_array().into_iter().flatten() {
        let Some(id) = m["slug"].as_str().or(m["id"].as_str()).filter(|s| plain(s)) else {
            continue;
        };
        if m["visibility"].as_str() == Some("hide") || out.iter().any(|x| x.id == id) {
            continue;
        }
        let label = m["display_name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(id);
        out.push(ModelInfo::new(id, label));
    }
    out
}

/// How long Vibe keeps a catalog (`MODEL_CATALOG_CACHE_TTL_SECONDS`): an older one may list
/// retired models.
const VIBE_CATALOG_TTL_SECS: u64 = 30 * 24 * 60 * 60;

/// A model of Vibe's catalog, with the other names Vibe knows it by (`aliases`).
struct CatalogModel {
    info: ModelInfo,
    aliases: Vec<String>,
}

/// Vibe's `model_catalog_cache.json` (read as Vibe 3.1 does): one entry per account,
/// `{"stored_at_timestamp", "payload": {"models": [{"id", "label", "aliases", "capabilities",
/// "requires", "provider"…}]}}`; the newest entry still fresh at `now` (Unix seconds) is read.
/// Like Vibe, it leaves out a model without label or function calling, served by another
/// provider than Mistral, or with a requirement other than `{"kind": "higher_plan"}`; that
/// one means the model isn't in the account's plan.
fn vibe_catalog(text: &str, now: u64) -> Vec<CatalogModel> {
    let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let oldest = now.saturating_sub(VIBE_CATALOG_TTL_SECS);
    let Some((_, newest)) = entries
        .values()
        .filter(|e| e["payload"]["models"].is_array())
        .filter_map(|e| Some((e["stored_at_timestamp"].as_u64()?, e)))
        .filter(|(at, _)| *at > oldest)
        .max_by_key(|(at, _)| *at)
    else {
        return Vec::new();
    };
    let mut out: Vec<CatalogModel> = Vec::new();
    for m in newest["payload"]["models"].as_array().into_iter().flatten() {
        let Some(id) = m["id"].as_str().filter(|s| plain(s)) else {
            continue;
        };
        let Some(label) = m["label"].as_str().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let needs_higher_plan = !m["requires"].is_null();
        if (needs_higher_plan && m["requires"]["kind"].as_str() != Some("higher_plan"))
            || (!m["provider"].is_null() && m["provider"].as_str() != Some("mistral"))
            || m["capabilities"]["function_calling"].as_bool() != Some(true)
            || out.iter().any(|x| x.info.id == id)
        {
            continue;
        }
        let mut info = ModelInfo::new(id, label);
        info.needs_higher_plan = needs_higher_plan;
        let aliases = m["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect();
        out.push(CatalogModel { info, aliases });
    }
    out
}

/// The models Vibe's experiments hide from the account (`vibe_cli_model_catalog_filter`, its
/// `hide` list), from its caches `experiment_eval_cache.json` (`{"payload": {"features"}}`)
/// and `experiment_held_eval_cache.json` (`{"payload": {"response": {"features"}}}`), one
/// entry per account: the newest entry of all is read. A rule that forces a value without
/// condition wins over the default value; a conditional rule can't be judged here and is
/// passed over.
fn vibe_hidden(texts: &[String]) -> Vec<String> {
    let newest = texts
        .iter()
        .filter_map(|t| match serde_json::from_str::<Value>(t) {
            Ok(Value::Object(entries)) => Some(entries),
            _ => None,
        })
        .flat_map(|entries| entries.into_iter().map(|(_, e)| e))
        .filter_map(|e| {
            let p = &e["payload"];
            let f = if p["features"].is_object() { &p["features"] } else { &p["response"]["features"] };
            let filter = f.get("vibe_cli_model_catalog_filter")?.clone();
            Some((e["stored_at_timestamp"].as_u64().unwrap_or(0), filter))
        })
        .max_by_key(|(at, _)| *at);
    let Some((_, filter)) = newest else {
        return Vec::new();
    };
    let forced = filter["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r.get("condition").is_none() && r.get("force").is_some())
        .map(|r| &r["force"]);
    let value = forced.unwrap_or(&filter["defaultValue"]);
    // Vibe also takes the filter written as a string of JSON.
    let parsed = value.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok());
    parsed.as_ref().unwrap_or(value)["hide"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| h.as_str().map(str::to_string))
        .collect()
}

/// Vibe's current list: the models of its `catalog`, then those of its settings (`own`),
/// less the `hidden` ones wherever they come from (its settings may still name them). Vibe
/// refuses to start a turn on a hidden model (« not available ») and runs another one.
/// A hidden name that is no model of the catalog hides the one model it is an alias of.
fn vibe_current(
    catalog: Vec<CatalogModel>,
    hidden: &[String],
    own: Vec<ModelInfo>,
) -> Vec<ModelInfo> {
    let mut hidden = hidden.to_vec();
    let aliased: Vec<String> = hidden
        .iter()
        .filter(|name| !catalog.iter().any(|m| m.info.id == **name))
        .filter_map(|name| {
            let mut claim = catalog.iter().filter(|m| m.aliases.contains(name));
            let first = claim.next()?;
            claim.next().is_none().then(|| first.info.id.clone())
        })
        .collect();
    hidden.extend(aliased);
    let mut list: Vec<ModelInfo> = catalog.into_iter().map(|m| m.info).collect();
    for m in own {
        if !list.iter().any(|x| x.id == m.id) {
            list.push(m);
        }
    }
    list.retain(|m| !hidden.contains(&m.id));
    list
}

/// Whether `agent` may be given `model` (empty: its default, always fine). Vibe only takes a
/// model of `list`, its current one (`available`: empty without a list of its own). The other
/// AIs may be given a name no list knows yet.
fn offered(agent: Agent, model: &str, list: &[ModelInfo]) -> bool {
    let model = model.trim();
    agent != Agent::Vibe || model.is_empty() || list.iter().any(|m| m.id == model)
}

/// `model` when `agent` may still be given it, else empty: a session started again must not
/// pass Vibe the model first chosen once it has left Vibe's list.
pub fn still_offered(agent: Agent, model: &str) -> &str {
    if agent != Agent::Vibe || offered(agent, model, &available(agent)) {
        model
    } else {
        ""
    }
}

/// The `[[models]]` of Vibe's `config.toml`, by their `alias` (the name `active_model` takes),
/// else their `name`.
fn vibe_config_models(text: &str) -> Vec<ModelInfo> {
    let mut out: Vec<ModelInfo> = Vec::new();
    for table in crate::setup::toml_tables(text) {
        let mut lines = table.lines();
        if lines.next().map(str::trim) != Some("[[models]]") {
            continue;
        }
        let (mut name, mut alias) = (None, None);
        for line in lines {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim().trim_matches('"').to_string();
            match k.trim() {
                "name" => name = Some(v),
                "alias" => alias = Some(v),
                _ => {}
            }
        }
        if let Some(id) = alias.or(name).filter(|s| plain(s))
            && !out.iter().any(|x| x.id == id)
        {
            out.push(ModelInfo::new(&id, &id));
        }
    }
    out
}

/// How hard a step looks before its session starts: the tier of model it needs, and why
/// (shown to the person with the choice).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difficulty {
    pub tier: Tier,
    /// Short French reason: the word that decided, or « étape ordinaire ».
    pub reason: String,
}

/// Word stems of hard work: design, wide changes, tricky bugs, security, concurrency.
const HARD: &[&str] = &[
    "architectur",
    "concevoir",
    "conception",
    "refonte",
    "refactor",
    "réécri",
    "migr",
    "sécurit",
    "securit",
    "cve",
    "vulnérab",
    "chiffr",
    "crypt",
    "synchronis",
    "concurren",
    "parallél",
    "thread",
    "race",
    "intermitten",
    "plantage",
    "crash",
    "fuite",
    "leak",
    "deadlock",
    "performance",
    "optimis",
    "algorithm",
    "protocole",
    "design",
];

/// Word stems of short, well-framed work: commit messages, versions, wording, docs.
const EASY: &[&str] = &[
    "commit",
    "version",
    "changelog",
    "renomm",
    "rename",
    "typo",
    "faute",
    "orthograph",
    "tradu",
    "translat",
    "libellé",
    "wording",
    "readme",
    "documentation",
    "doc",
    "commentaire",
    "infobulle",
    "tooltip",
    "icône",
    "couleur",
];

/// Estimate how hard a session's work is, before it starts, from the text it is given: the
/// title of the step it will take (and the mission when the person wrote one). A word of hard
/// work makes it high-end, a word of short work light (unless the text is long: several
/// things to do), anything else intermediate. A hard word wins over a light one.
pub fn estimate(text: &str) -> Difficulty {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let found = |stems: &[&str]| {
        words
            .iter()
            .find(|w| stems.iter().any(|s| w.starts_with(s)))
            .map(|w| w.to_string())
    };
    if let Some(w) = found(HARD) {
        return Difficulty {
            tier: Tier::High,
            reason: format!("travail délicat (« {w} »)"),
        };
    }
    // Long text: several things, or a detailed request: never trusted to a light model.
    let long = words.len() > 30;
    if let Some(w) = found(EASY).filter(|_| !long) {
        return Difficulty {
            tier: Tier::Light,
            reason: format!("travail court (« {w} »)"),
        };
    }
    Difficulty {
        tier: Tier::Mid,
        reason: if long {
            "demande longue".into()
        } else {
            "étape ordinaire".into()
        },
    }
}

/// The difficulty of the session about to start on `pr`: a fix of the CVE watch is high-end;
/// else the mission the person wrote, if any, and the step the AI will take first (the one in
/// progress, else the first to do, skipping those another computer's AI holds). Without
/// either, intermediate.
pub fn estimate_session(
    pr: &crate::project::Project,
    mission: &str,
    fix: bool,
    me: &str,
    now: u64,
) -> Difficulty {
    if fix {
        return Difficulty {
            tier: Tier::High,
            reason: "correctif de sécurité".into(),
        };
    }
    let step = pr
        .next_step_for(me, now)
        .map(|s| s.title.as_str())
        .unwrap_or("");
    let text = format!("{} {step}", mission.trim());
    if text.trim().is_empty() {
        return Difficulty {
            tier: Tier::Mid,
            reason: "aucune étape ouverte".into(),
        };
    }
    estimate(&text)
}

impl Tier {
    /// This tier moved by `shift` levels (-1 lighter, +1 higher), kept within Light..High.
    pub fn shifted(self, shift: i8) -> Tier {
        let n = (self as i8 + shift).clamp(0, 2);
        match n {
            0 => Tier::Light,
            1 => Tier::Mid,
            _ => Tier::High,
        }
    }
}

impl Difficulty {
    /// The difficulty as the economy slider reads it: the tier moves one level lighter
    /// (Économe) or higher (Qualité), and the reason says so. A security fix is never
    /// lightened, and Équilibré changes nothing.
    pub fn with_saving(self, saving: crate::model::Saving, fix: bool) -> Difficulty {
        let shift = saving.tier_shift();
        let tier = self.tier.shifted(if fix && shift < 0 { 0 } else { shift });
        if tier == self.tier {
            return self;
        }
        Difficulty {
            tier,
            reason: format!("{} · curseur {}", self.reason, saving.label().to_lowercase()),
        }
    }
}

/// The model a session is started with, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub agent: Agent,
    pub model: ModelInfo,
    /// Short French reason, shown with the choice.
    pub reason: String,
}

/// The cheapest of `models` (first one on equal cost).
fn cheapest<'a>(
    models: impl Iterator<Item = (Agent, &'a ModelInfo)>,
) -> Option<(Agent, &'a ModelInfo)> {
    models.fold(None, |best: Option<(Agent, &ModelInfo)>, x| match best {
        Some(b) if b.1.cost_cents <= x.1.cost_cents => Some(b),
        _ => Some(x),
    })
}

/// The cheapest model able to do work of tier `need`, among the models of the AIs given (the
/// connected ones). A model outside the account's plan is never chosen. When none reaches the
/// tier, the most capable one there is (the cheapest of that tier). On equal cost, the first
/// AI given wins (the one the person chose comes first), then the first model of its list.
pub fn choose(candidates: &[(Agent, Vec<ModelInfo>)], need: Tier) -> Option<Choice> {
    let all = || {
        candidates
            .iter()
            .flat_map(|(a, ms)| ms.iter().map(move |m| (*a, m)))
            .filter(|(_, m)| !m.needs_higher_plan)
    };
    if let Some((agent, m)) = cheapest(all().filter(|(_, m)| m.tier >= need)) {
        return Some(Choice {
            agent,
            model: m.clone(),
            reason: format!("le moins cher des modèles {} ou plus", need.label()),
        });
    }
    let top = all().map(|(_, m)| m.tier).max()?;
    let (agent, m) = cheapest(all().filter(|(_, m)| m.tier == top))?;
    Some(Choice {
        agent,
        model: m.clone(),
        reason: format!(
            "aucun modèle {} disponible : le plus capable ({})",
            need.label(),
            top.label()
        ),
    })
}

/// The model for short, well-framed work (a commit message, a version and its notes, a text
/// split into tasks): the cheapest light model of `models` within the plan. None when the
/// list has no light model: the AI then keeps the person's default, never a dearer one.
pub fn light(models: &[ModelInfo]) -> Option<&ModelInfo> {
    models
        .iter()
        .filter(|m| m.tier == Tier::Light && !m.needs_higher_plan)
        .fold(None, |best: Option<&ModelInfo>, m| match best {
            Some(b) if b.cost_cents <= m.cost_cents => Some(b),
            _ => Some(m),
        })
}

/// The model for work that must be right the first time but stays short (answering an AI's
/// question from the whole project): the cheapest high-end model of `models` within the plan,
/// Opus rather than Fable at twice its price. None when the list has no high-end model: the
/// AI then keeps the person's default.
pub fn strong(models: &[ModelInfo]) -> Option<&ModelInfo> {
    models
        .iter()
        .filter(|m| m.tier == Tier::High && !m.needs_higher_plan)
        .fold(None, |best: Option<&ModelInfo>, m| match best {
            Some(b) if b.cost_cents <= m.cost_cents => Some(b),
            _ => Some(m),
        })
}

/// Whether the AI takes a thinking level when started alone: Claude Code through `--effort`,
/// Codex through `-c model_reasoning_effort=…`. Gemini CLI and Mistral Vibe have no such
/// option, so the saving slider only acts on them through the choice of model.
pub fn accepts_effort(agent: Agent) -> bool {
    // Antigravity: `--effort low|medium|high|xhigh|max`; Copilot: `--reasoning-effort`.
    matches!(
        agent,
        Agent::ClaudeCode | Agent::Codex | Agent::Antigravity | Agent::Copilot
    )
}

/// The model the person imposed, and why it is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imposed {
    pub model: String,
    /// Short French reason, shown with the choice.
    pub reason: String,
}

/// The model the person imposed for the session about to start with `agent`: that of the
/// step it takes first (`step_model`), else the project's (`project_model`). A name that
/// another AI offers and `agent` doesn't is set aside (the AI would refuse it and the session
/// stop at once); a name no list knows is kept, the person may know a newer one — except for
/// Vibe, only given a model of its current list (`offered`). `lists`: the models of each AI
/// (`available`).
pub fn imposed_from(
    step_model: &str,
    project_model: &str,
    agent: Agent,
    lists: &[(Agent, Vec<ModelInfo>)],
) -> Option<Imposed> {
    let fits = |name: &str| {
        let has = |a: Agent| {
            lists
                .iter()
                .any(|(x, ms)| *x == a && ms.iter().any(|m| m.id == name))
        };
        if agent == Agent::Vibe {
            return lists.iter().any(|(a, ms)| *a == agent && offered(agent, name, ms));
        }
        has(agent) || !Agent::ALL.iter().any(|&a| a != agent && has(a))
    };
    [
        (step_model, "imposé pour l'étape"),
        (project_model, "imposé pour le projet"),
    ]
    .into_iter()
    .map(|(m, why)| (m.trim(), why))
    .find(|(m, _)| !m.is_empty() && plain(m) && fits(m))
    .map(|(m, why)| Imposed {
        model: m.to_string(),
        reason: why.to_string(),
    })
}

/// `imposed_from` for the session about to start on `pr`: the step is the one the AI takes
/// first (see `estimate_session`), the lists those of this computer.
pub fn imposed(
    pr: &crate::project::Project,
    agent: Agent,
    me: &str,
    now: u64,
) -> Option<Imposed> {
    let step = pr.next_step_for(me, now).map(|s| s.model.as_str()).unwrap_or("");
    let project = pr.launch.as_ref().map(|l| l.model.as_str()).unwrap_or("");
    if step.trim().is_empty() && project.trim().is_empty() {
        return None;
    }
    let lists: Vec<_> = Agent::ALL.iter().map(|&a| (a, available(a))).collect();
    imposed_from(step, project, agent, &lists)
}

/// The model for the next step of a running session, when it should change from `current`,
/// and why. Each step starts a new conversation: the model is chosen again for the step taken
/// next, as at the start (imposed for the step or the project, else the cheapest able to do
/// it, moved by the economy `saving` slider). With no open step left and `planning` (an endless
/// session that finds its next steps itself), that turn is design work: a high-end model.
/// None when nothing changes, when `current` is empty (the AI's own default, or a space's AI:
/// Orchestra doesn't know it) and for an AI other than Claude Code, the only one whose model
/// changes within its conversation (`/model`).
#[allow(clippy::too_many_arguments)]
pub fn step_model(
    pr: &crate::project::Project,
    agent: Agent,
    mission: &str,
    saving: crate::model::Saving,
    planning: bool,
    current: &str,
    lists: &[(Agent, Vec<ModelInfo>)],
    me: &str,
    now: u64,
) -> Option<(String, String)> {
    if agent != Agent::ClaudeCode || current.trim().is_empty() {
        return None;
    }
    let models: Vec<ModelInfo> = lists
        .iter()
        .find(|(a, _)| *a == agent)
        .map(|(_, ms)| ms.clone())
        .unwrap_or_default();
    let (model, reason) = match pr.next_step_for(me, now) {
        Some(step) => {
            let project = pr.launch.as_ref().map(|l| l.model.as_str()).unwrap_or("");
            match imposed_from(&step.model, project, agent, lists) {
                Some(i) => (i.model, i.reason),
                None => {
                    let need = estimate(&format!("{} {}", mission.trim(), step.title))
                        .with_saving(saving, false);
                    let c = choose(&[(agent, models)], need.tier)?;
                    (c.model.id, format!("{} · {}", need.reason, c.reason))
                }
            }
        }
        None if planning => {
            let need = Difficulty {
                tier: Tier::High,
                reason: "planification des prochaines étapes".into(),
            }
            .with_saving(saving, false);
            let c = choose(&[(agent, models)], need.tier)?;
            (c.model.id, format!("{} · {}", need.reason, c.reason))
        }
        None => return None,
    };
    (model != current.trim()).then_some((model, reason))
}

// ---------------------------------------------------------------------------------------------
// The MCP servers of the Crafting Apps (`crate::craft`), described once: every place that hands
// them to an AI (Claude Code, Codex, Vibe, Antigravity; autonomous sessions and manual
// terminals) reads its command, folder options and limits from here.

/// How one Crafting App's MCP server is started, and what it can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftServer {
    pub app: crate::craft::CraftApp,
    /// The arguments after the tool (`wordcraft-cli mcp`).
    pub args: &'static [&'static str],
    /// The server takes `--automation-read-root` and `--automation-write-root`: it can be kept
    /// to one folder (the session's copy). Without them it reads and writes wherever the
    /// person's account can, so it is only offered in auto mode, with a warning.
    pub confined: bool,
}

/// The option keeping a server's reading to one folder.
pub const CRAFT_READ_ROOT: &str = "--automation-read-root";
/// The option keeping a server's writing to one folder.
pub const CRAFT_WRITE_ROOT: &str = "--automation-write-root";

/// The apps whose server takes no folder limit.
const CRAFT_UNCONFINED: &[&str] = &["gridcraft", "cadcraft", "lightcraft"];

impl CraftServer {
    /// The server's name in an AI's MCP config: the app's id. Its tools are then named
    /// `mcp__<id>__<tool>` by Claude Code.
    pub fn name(&self) -> &'static str {
        self.app.id
    }

    /// The prefix of its tools' names in Claude Code, for the list of allowed tools.
    pub fn tool_prefix(&self) -> String {
        format!("mcp__{}__", self.app.id)
    }

    /// The arguments to start it with `cli`: `mcp`, then, when it is confined and a folder is
    /// given, that folder as the only one it may read and write.
    pub fn command_args(&self, root: Option<&std::path::Path>) -> Vec<String> {
        let mut v: Vec<String> = self.args.iter().map(|a| a.to_string()).collect();
        if let (true, Some(r)) = (self.confined, root) {
            let r = r.to_string_lossy().into_owned();
            v.extend([CRAFT_READ_ROOT.into(), r.clone(), CRAFT_WRITE_ROOT.into(), r]);
        }
        v
    }

    /// What it can reach, in a few French words, shown with its switch and in warnings.
    pub fn limit(&self) -> &'static str {
        if self.confined {
            "limitée au dossier de la copie"
        } else {
            "sans limite de dossier : réservée au mode libre"
        }
    }
}

/// Every Crafting App's server, in the order of `craft::APPS`.
pub fn craft_servers() -> Vec<CraftServer> {
    crate::craft::APPS
        .iter()
        .map(|&app| CraftServer {
            app,
            args: &["mcp"],
            confined: !CRAFT_UNCONFINED.contains(&app.id),
        })
        .collect()
}

/// The server of the app of this id.
pub fn craft_server(id: &str) -> Option<CraftServer> {
    craft_servers().into_iter().find(|s| s.app.id == id)
}

/// Whether a step title asks for a file the Crafting Apps make (a presentation, a Word,
/// Excel or PDF file), found by keywords in French and English, without any AI. Words are
/// matched whole, so "keyword" or "password" do not count as "word".
pub fn asks_craft_file(title: &str) -> bool {
    const WORDS: &[&str] = &[
        "presentation", "presentations", "présentation", "présentations", "diapositive",
        "diapositives", "slide", "slides", "powerpoint", "pptx", "ppt", "word", "docx",
        "tableur", "excel", "xlsx", "spreadsheet", "pdf",
    ];
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| WORDS.contains(&w))
}

/// The proposal to show before an autonomous session: when the project has not the Crafting
/// Apps module and an open step asks for a file they make, say so and offer to switch the
/// module on (project settings → Modules). `None` otherwise. Keywords only, no AI.
pub fn craft_module_proposal(pr: &crate::project::Project) -> Option<String> {
    if pr.has_module(crate::project::Module::Craft) {
        return None;
    }
    let asking: Vec<&str> = pr
        .steps
        .iter()
        .filter(|s| s.status != crate::project::StepStatus::Done && asks_craft_file(&s.title))
        .map(|s| s.title.as_str())
        .collect();
    let first = asking.first()?;
    let more = if asking.len() > 1 {
        format!(" (et {} autre(s))", asking.len() - 1)
    } else {
        String::new()
    };
    Some(format!(
        "L'étape « {first} »{more} demande un fichier (PowerPoint, Word, Excel ou PDF) que seules les apps Craft savent faire, et le module « Apps Craft » est désactivé pour ce projet. Pour l'activer : réglages du projet → Modules → Apps Craft. Sans lui, la session posera une question au lieu de contourner."
    ))
}

/// The names of the apps switched on (`on`, `Settings::craft_on`) whose server takes no
/// folder limit, in the order of `craft::APPS`: a session in auto mode gets them and they
/// reach every folder of the account; a prudent one never does.
pub fn craft_unconfined_on(on: &[String]) -> Vec<&'static str> {
    craft_servers()
        .into_iter()
        .filter(|s| !s.confined && on.iter().any(|k| k == s.app.id))
        .map(|s| s.app.label)
        .collect()
}

/// What auto mode hands over with these apps without folder limit (`craft_unconfined_on`),
/// shown before auto mode is turned on, under the mode while it is on, and when such an app
/// is switched on. None without any.
pub fn craft_unconfined_warning(labels: &[&str]) -> Option<String> {
    let names = match labels {
        [] => return None,
        [one] => one.to_string(),
        [rest @ .., last] => format!(
            "{} {} {last}",
            rest.join(", "),
            crate::tr!("et", "and")
        ),
    };
    Some(if labels.len() == 1 {
        crate::trf!(
            "L'app Craft {names} n'a pas de limite de dossier : en mode libre, l'IA la reçoit et peut s'en servir pour lire et écrire des fichiers partout où votre compte le peut, pas seulement dans sa copie. En mode prudent, elle n'est pas donnée à l'IA.",
            "The Crafting App {names} has no folder limit: in free mode, the AI gets it and may use it to read and write files wherever your account can, not only in its copy. In careful mode, the AI doesn't get it."
        )
    } else {
        crate::trf!(
            "Les apps Craft {names} n'ont pas de limite de dossier : en mode libre, l'IA les reçoit et peut s'en servir pour lire et écrire des fichiers partout où votre compte le peut, pas seulement dans sa copie. En mode prudent, elles ne sont pas données à l'IA.",
            "The Crafting Apps {names} have no folder limit: in free mode, the AI gets them and may use them to read and write files wherever your account can, not only in its copy. In careful mode, the AI doesn't get them."
        )
    })
}

/// One Craft server handed to an AI's session: its name in the MCP config, the program
/// and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftLaunch {
    pub name: &'static str,
    pub command: PathBuf,
    pub args: Vec<String>,
}

impl CraftLaunch {
    /// Its entry in an `mcpServers` object (Claude Code's JSON config).
    pub fn json(&self) -> Value {
        serde_json::json!({
            "command": self.command.to_string_lossy(),
            "args": self.args,
        })
    }
}

/// The Craft servers of a session working in `root`: those of the apps switched on (`on`,
/// `Settings::craft_on`) whose tool is on this computer (`found`). A confined server is kept
/// to `root`; one without folder limit only goes to a session in auto mode, never a prudent
/// one. The folder limit is the copy's resolved path (`/private/var`, not the `/var` link),
/// the one the server compares its files against; a relative `root` gives no confined
/// server at all, rather than a limit read from wherever the server starts.
pub fn craft_launches(
    on: &[String],
    found: &[crate::craft::Found],
    root: &std::path::Path,
    auto: bool,
) -> Vec<CraftLaunch> {
    let resolved = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let root = resolved.as_path();
    let kept = root.is_absolute();
    craft_servers()
        .into_iter()
        .filter(|s| on.iter().any(|k| k == s.app.id) && if s.confined { kept } else { auto })
        .filter_map(|s| {
            let cli = found.iter().find(|f| f.app == s.app)?.cli.clone()?;
            Some(CraftLaunch {
                name: s.name(),
                command: cli,
                args: s.command_args(Some(root)),
            })
        })
        .collect()
}

/// `craft_launches` with this computer's settings and tools. Nothing switched on: the tools
/// aren't even looked for. Tests never follow the switches of this computer.
pub fn session_craft(root: &std::path::Path, auto: bool) -> Vec<CraftLaunch> {
    if cfg!(test) {
        return Vec::new();
    }
    let on = crate::store::personal_settings().craft_on;
    if on.is_empty() {
        return Vec::new();
    }
    craft_launches(&on, &crate::craft::installed(), root, auto)
}

/// The Craft servers inscribed in the AIs' own settings, for the terminals the person opens
/// (`setup`): those of the apps switched on (`on`) whose tool is on this computer (`found`).
/// Such a terminal has no copy to keep them to: they get no folder option, and the apps
/// without folder limit come too: the person is there, and the servers follow the
/// permissions they give the AI, like its other tools. A name that could take Orchestra's place, or isn't plain, is left
/// out (`craft_name_fits`).
pub fn craft_manual(on: &[String], found: &[crate::craft::Found]) -> Vec<CraftLaunch> {
    craft_servers()
        .into_iter()
        .filter(|s| on.iter().any(|k| k == s.app.id) && craft_name_fits(s.name()))
        .filter_map(|s| {
            let cli = found.iter().find(|f| f.app == s.app)?.cli.clone()?;
            Some(CraftLaunch {
                name: s.name(),
                command: cli,
                args: s.command_args(None),
            })
        })
        .collect()
}

/// `craft_manual` with this computer's tools. Nothing switched on: the tools aren't even
/// looked for. Tests never follow the tools of this computer.
pub fn manual_craft(on: &[String]) -> Vec<CraftLaunch> {
    if cfg!(test) || on.is_empty() {
        return Vec::new();
    }
    craft_manual(on, &crate::craft::installed())
}

/// A Craft server's name fit for an AI's MCP settings: never « orchestra » (it could never
/// take Orchestra's place), only `[A-Za-z0-9_-]` (safe in TOML and on a command line).
pub fn craft_name_fits(name: &str) -> bool {
    name != "orchestra"
        && !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

/// A name safe on a command line and in a TOML string: no space, quote or shell sign.
fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:/@".contains(c))
}

#[cfg(test)]
mod tests {

    #[test]
    fn vibe_hidden_reads_the_newest_filter() {
        let eval = r#"{"a":{"stored_at_timestamp":10,"payload":{"features":{"vibe_cli_model_catalog_filter":
            {"defaultValue":{"default":"glm-free","hide":["glm-flash"]},"rules":[]}}}},
            "b":{"stored_at_timestamp":30,"payload":{"features":{"vibe_cli_model_catalog_filter":
            {"defaultValue":{"default":"glm-free","hide":["glm-flash","mistral-medium-latest"]},"rules":[]}}}}}"#;
        let held = r#"{"c":{"stored_at_timestamp":20,"payload":{"response":{"features":{"vibe_cli_model_catalog_filter":
            {"defaultValue":{"hide":["other"]},"rules":[]}}}}}}"#;
        assert_eq!(
            vibe_hidden(&[eval.into(), held.into()]),
            ["glm-flash", "mistral-medium-latest"]
        );
        // The held cache newer: its filter; a forced rule without condition wins.
        let held = r#"{"c":{"stored_at_timestamp":40,"payload":{"response":{"features":{"vibe_cli_model_catalog_filter":
            {"defaultValue":{"hide":["other"]},"rules":[{"condition":{"x":1},"force":{"hide":["cond"]}},{"force":{"hide":["forced"]}}]}}}}}}"#;
        assert_eq!(vibe_hidden(&[eval.into(), held.into()]), ["forced"]);
        assert!(vibe_hidden(&["".into(), "{}".into()]).is_empty());
    }

    use super::*;

    #[test]
    fn each_step_gets_the_model_it_needs_and_planning_a_high_end_one() {
        use crate::model::Saving;
        let m = |id: &str, tier: Tier, cost: u32| ModelInfo {
            tier,
            cost_cents: cost,
            ..ModelInfo::new(id, id)
        };
        let lists = vec![(
            Agent::ClaudeCode,
            vec![
                m("haiku", Tier::Light, 500),
                m("sonnet", Tier::Mid, 1500),
                m("opus", Tier::High, 2500),
            ],
        )];
        let mut pr = crate::project::Project::default();
        let a = pr.add_step("Interface : afficher la date sous chaque message (src/app/side.rs)", "moi");
        let pick = |pr: &crate::project::Project, planning: bool, current: &str| {
            step_model(pr, Agent::ClaudeCode, "", Saving::Balanced, planning, current, &lists, "pc", 1)
        };
        // An ordinary step after a high-end one: back to the cheapest intermediate model.
        assert_eq!(pick(&pr, false, "opus").map(|x| x.0).as_deref(), Some("sonnet"));
        // Already the right one: nothing to change.
        assert_eq!(pick(&pr, false, "sonnet"), None);
        // A short one: light.
        pr.set_step_title(&a, "Interface : renommer le bouton Envoyer (src/app/side.rs)");
        assert_eq!(pick(&pr, false, "sonnet").map(|x| x.0).as_deref(), Some("haiku"));
        // A hard step: high-end.
        pr.set_step_title(&a, "Architecture : refonte de la synchronisation (src/sync.rs)");
        assert_eq!(pick(&pr, false, "sonnet").map(|x| x.0).as_deref(), Some("opus"));
        // No open step left: planning takes high-end, and only in an endless session that plans.
        pr.set_step_status(&a, crate::project::StepStatus::Done);
        let (model, why) = pick(&pr, true, "sonnet").unwrap();
        assert_eq!(model, "opus");
        assert!(why.contains("planification"), "{why}");
        assert_eq!(pick(&pr, false, "sonnet"), None);
        // The AI's own default, or another AI: never changed.
        assert_eq!(pick(&pr, true, ""), None);
        assert_eq!(
            step_model(&pr, Agent::Codex, "", Saving::Balanced, true, "gpt", &lists, "pc", 1),
            None
        );
    }

    #[test]
    fn only_claude_and_codex_take_a_thinking_level() {
        let yes: Vec<Agent> = Agent::ALL.into_iter().filter(|a| accepts_effort(*a)).collect();
        assert_eq!(yes, vec![Agent::ClaudeCode, Agent::Codex, Agent::Antigravity, Agent::Copilot]);
    }

    #[test]
    fn the_written_models_are_plain_names_and_vibe_has_none() {
        for a in Agent::ALL {
            let b = builtin(a);
            // Vibe: no name written, so that without its own list the person's default stays.
            // Copilot picks its model itself (« auto »): no list written here either.
            assert_eq!(
                b.is_empty(),
                !matches!(a, Agent::ClaudeCode | Agent::Codex | Agent::Antigravity),
                "{a:?}"
            );
            assert!(b.iter().all(|m| plain(&m.id) && !m.label.is_empty()));
        }
    }

    #[test]
    fn codex_reads_its_cache_and_leaves_out_hidden_models() {
        let text = r#"{"fetched_at":"2026-11-20T10:00:00Z","models":[
            {"slug":"gpt-5.2-codex","display_name":"GPT-5.2 Codex","visibility":"list"},
            {"slug":"gpt-5.2-mini","visibility":"list"},
            {"slug":"internal-x","display_name":"X","visibility":"hide"},
            {"slug":"bad name; rm","display_name":"Y"},
            {"slug":"gpt-5.2-codex","display_name":"twice"}]}"#;
        let m = codex_models(text);
        assert_eq!(
            m,
            vec![
                ModelInfo::new("gpt-5.2-codex", "GPT-5.2 Codex"),
                ModelInfo::new("gpt-5.2-mini", "gpt-5.2-mini")
            ]
        );
        assert!(codex_models("").is_empty() && codex_models("{\"models\":3}").is_empty());
    }

    /// What agy 1.6.2 prints, signed in.
    const AGY_SAID: &str = "Fetching available models...\n\
        gemini-helium-high\tGemini Helium (High)\n\
        gemini-helium-xhigh\tGemini Helium (XHigh)\n\
        gemini-helium-low\tGemini Helium (Low)\n\
        gemini-4-hydrogen-high\tGemini Hydrogen (High)\n\
        gemini-4-hydrogen-medium\tGemini Hydrogen (Medium)\n";

    #[test]
    fn agy_gives_each_model_once_whatever_its_thinking_levels() {
        let want = vec![
            ModelInfo::new("gemini-helium", "Gemini Helium"),
            ModelInfo::new("gemini-4-hydrogen", "Gemini Hydrogen"),
        ];
        assert_eq!(agy_models(AGY_SAID), want);
        assert_eq!(agy_models(&AGY_SAID.replace('\n', "\r\n")), want);
        // A level only when the name and the label both say it; nothing unsafe on a command line.
        let odd = "gemini-5-max\tGemini 5 Max\nbad; rm\tX\n--model\tX\ngemini-lone\t\n";
        assert_eq!(
            agy_models(odd),
            [
                ModelInfo::new("gemini-5-max", "Gemini 5 Max"),
                ModelInfo::new("gemini-lone", "gemini-lone")
            ]
        );
        // Not signed in, or nothing at all: no list.
        assert!(agy_models("Please sign in to view available models\n").is_empty());
        assert!(agy_models("").is_empty());
    }

    /// A list is asked for once at a time, kept an hour, and outlives a failed run.
    #[test]
    fn the_list_of_agy_is_asked_again_when_old_and_kept_when_it_fails() {
        let mut l = AskedList::new();
        let t = Instant::now();
        assert!(l.ask(t));
        assert!(!l.ask(t + AGY_KEPT), "one run at a time");
        // A failed run: tried again soon.
        l.got(Vec::new());
        assert!(!l.ask(t + AGY_RETRY / 2));
        assert!(l.ask(t + AGY_RETRY));
        l.got(agy_models(AGY_SAID));
        assert_eq!(l.models.len(), 2);
        let t = t + AGY_RETRY;
        assert!(!l.ask(t + AGY_RETRY));
        assert!(l.ask(t + AGY_KEPT));
        l.got(Vec::new());
        assert_eq!(l.models.len(), 2, "the last good list stays");
        // Before any list: the names written here.
        assert_eq!(available(Agent::Antigravity), builtin(Agent::Antigravity));
    }

    /// The real command, played by a script: its list, then one that never ends.
    #[cfg(unix)]
    #[test]
    fn agy_is_run_and_stopped_when_it_does_not_end() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orchestra-agy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = format!("{}:/usr/bin:/bin", dir.display());
        let play = |body: &str, limit: Duration| {
            let bin = dir.join("agy");
            std::fs::write(&bin, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            agy_read(&path, limit)
        };
        let said = "[ \"$*\" = models ] || exit 2\nprintf 'gemini-x-low\\tGemini X (Low)\\n'\nexit 1";
        assert_eq!(play(said, AGY_LIMIT), [ModelInfo::new("gemini-x", "Gemini X")]);
        let start = Instant::now();
        assert!(play("exec sleep 30", Duration::from_millis(300)).is_empty());
        assert!(start.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(agy_read(&dir.display().to_string(), AGY_LIMIT).is_empty(), "not installed");
    }

    #[test]
    fn vibe_reads_the_newest_catalog_and_the_plan() {
        // The shape Vibe 3.1 writes.
        let text = r#"{
            "old":{"stored_at_timestamp":100,"payload":{"models":[{"id":"devstral","label":"Devstral",
                "capabilities":{"function_calling":true}}]}},
            "new":{"stored_at_timestamp":200,"payload":{"models":[
                {"id":"mistral-large-4-0","label":"Mistral Large 4","aliases":["mistral-large-4"],
                 "capabilities":{"function_calling":true},"requires":{"kind":"higher_plan"},"provider":null},
                {"id":"mistral-medium-latest","label":"Mistral Medium 3.5","aliases":[],
                 "capabilities":{"function_calling":true},"requires":null,"provider":"mistral"},
                {"id":"locked","label":"Locked","capabilities":{"function_calling":true},
                 "requires":{"kind":"beta"}},
                {"id":"elsewhere","label":"Elsewhere","capabilities":{"function_calling":true},
                 "provider":"other"},
                {"id":"chat-only","label":"Chat","capabilities":{"function_calling":false}},
                {"id":"unknown","label":"No capabilities"},
                {"id":"unnamed","capabilities":{"function_calling":true}}]}}}"#;
        let m = vibe_catalog(text, 300);
        assert_eq!(m.len(), 2);
        assert_eq!(
            (m[0].info.id.as_str(), m[0].info.needs_higher_plan),
            ("mistral-large-4-0", true)
        );
        assert_eq!(m[0].aliases, ["mistral-large-4"]);
        assert_eq!(
            (m[1].info.label.as_str(), m[1].info.needs_higher_plan),
            ("Mistral Medium 3.5", false)
        );
        // Kept 30 days, like Vibe: then the entry is as good as absent.
        assert_eq!(vibe_catalog(text, 199 + VIBE_CATALOG_TTL_SECS).len(), 2);
        assert!(vibe_catalog(text, 200 + VIBE_CATALOG_TTL_SECS).is_empty());
        assert!(vibe_catalog("[]", 300).is_empty());
    }

    #[test]
    fn vibe_hides_a_model_by_its_name_or_its_alias() {
        let c = |id: &str, aliases: &[&str]| CatalogModel {
            info: ModelInfo::new(id, id),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
        };
        let catalog = || {
            vec![
                c("medium-latest", &["medium", "shared"]),
                c("flash", &[]),
                c("flash-free", &["flash", "shared"]),
            ]
        };
        let left = |hidden: &str| {
            vibe_current(catalog(), &[hidden.to_string()], Vec::new())
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(left("medium"), ["flash", "flash-free"]);
        // A model's own name wins over another's alias.
        assert_eq!(left("flash"), ["medium-latest", "flash-free"]);
        // An alias two models claim names neither.
        assert_eq!(left("shared"), ["medium-latest", "flash", "flash-free"]);
        // The filter written as a string of JSON.
        let eval = r#"{"a":{"stored_at_timestamp":1,"payload":{"features":{"vibe_cli_model_catalog_filter":
            {"defaultValue":"{\"hide\":[\"flash\"]}","rules":[]}}}}}"#;
        assert_eq!(vibe_hidden(&[eval.into()]), ["flash"]);
    }

    #[test]
    fn vibe_adds_the_models_of_its_settings() {
        let text = "active_model = \"local\"\n\n[[models]]\nname = \"devstral-small-2\"\nprovider = \"llamacpp\"\nalias = \"local\"\n\n[[models]]\nname = \"codestral\"\nprovider = \"mistral\"\n\n[[mcp_servers]]\nname = \"fetch\"\n";
        let ids: Vec<String> = vibe_config_models(text).into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["local", "codestral"]);
    }

    #[test]
    fn the_slider_moves_the_tier_one_level() {
        use crate::model::Saving;
        let mid = estimate("Ajouter un bouton");
        assert_eq!(mid.tier, Tier::Mid);
        assert_eq!(mid.clone().with_saving(Saving::Economical, false).tier, Tier::Light);
        assert_eq!(mid.clone().with_saving(Saving::Quality, false).tier, Tier::High);
        assert_eq!(mid.clone().with_saving(Saving::Balanced, false), mid);
        let high = estimate("Refonte de la synchronisation");
        assert_eq!(high.clone().with_saving(Saving::Quality, false).tier, Tier::High);
        assert_eq!(high.with_saving(Saving::Economical, false).tier, Tier::Mid);
        let fix = Difficulty { tier: Tier::High, reason: "correctif".into() };
        assert_eq!(fix.with_saving(Saving::Economical, true).tier, Tier::High);
    }

    #[test]
    fn models_are_classed_by_tier_and_cost() {
        let c = |id: &str| classify(id, id);
        assert_eq!(c("opus").0, Tier::High);
        assert_eq!(c("sonnet").0, Tier::Mid);
        assert_eq!(c("haiku").0, Tier::Light);
        assert_eq!(c("gemini-2.5-pro").0, Tier::High);
        assert_eq!(c("gemini-2.5-flash").0, Tier::Mid);
        assert_eq!(c("gemini-2.5-flash-lite").0, Tier::Light);
        assert_eq!(c("gpt-5-codex").0, Tier::High);
        assert_eq!(c("gpt-5.1-codex-mini").0, Tier::Light);
        assert_eq!(c("mistral-large-4-0").0, Tier::High);
        assert_eq!(c("mistral-medium-latest").0, Tier::Mid);
        assert_eq!(c("devstral-small-2").0, Tier::Light);
        assert_eq!(c("something-new"), (Tier::Mid, 500));
        // The label counts too: a Vibe alias says nothing, its label does.
        assert_eq!(classify("local", "Devstral Small").0, Tier::Light);
        // Within a family, the higher tier costs more.
        assert!(c("opus").1 > c("sonnet").1 && c("sonnet").1 > c("haiku").1);
        assert!(c("gemini-2.5-pro").1 > c("gemini-2.5-flash").1);
        // Every written model is classed.
        for a in Agent::ALL {
            for m in builtin(a) {
                assert!(m.cost_cents > 0, "{}", m.id);
            }
        }
        assert_eq!(Tier::High.label(), "haut de gamme");
        assert!(Tier::Light < Tier::Mid && Tier::Mid < Tier::High);
    }

    #[test]
    fn a_step_is_estimated_from_its_words() {
        let t = |s: &str| estimate(s).tier;
        assert_eq!(t("Sync : corriger une fuite de mémoire"), Tier::High);
        assert_eq!(t("Refonte de la synchronisation des pages"), Tier::High);
        assert_eq!(
            t("Barre latérale : le % disparaît de façon intermittente"),
            Tier::High
        );
        assert_eq!(t("Écrire le message de commit"), Tier::Light);
        assert_eq!(t("Préparer la prochaine version"), Tier::Light);
        assert_eq!(t("Ajouter une infobulle sur le bouton"), Tier::Light);
        assert_eq!(
            t("Paramètres : ajouter un bouton pour relancer le tuto"),
            Tier::Mid
        );
        // A hard word wins over a light one.
        assert_eq!(t("Corriger la faute du plantage au démarrage"), Tier::High);
        // A long request is never light.
        let long = format!(
            "Mettre à jour la documentation {}",
            "et encore ceci ".repeat(12)
        );
        assert_eq!(estimate(&long).tier, Tier::Mid);
        assert_eq!(estimate(&long).reason, "demande longue");
        // Accents and case don't matter; the reason names the word.
        let d = estimate("SÉCURITÉ : vérifier les droits");
        assert_eq!(d.tier, Tier::High);
        assert!(d.reason.contains("sécurité"), "{}", d.reason);
        // Stems only match the start of a word: « race » inside « tracer » doesn't count,
        // nor does « comment » (how) mean a code comment.
        assert_eq!(t("Tracer la courbe"), Tier::Mid);
        assert_eq!(t("Comment activer la veille ?"), Tier::Mid);
    }

    #[test]
    fn a_session_is_estimated_from_its_next_step() {
        let mut pr = crate::project::Project::new("/tmp/x");
        assert_eq!(estimate_session(&pr, "", false, "", 0).tier, Tier::Mid);
        let a = pr.add_step("Corriger la typo du titre", "moi");
        pr.add_step("Refonte du moteur de synchronisation", "moi");
        assert_eq!(estimate_session(&pr, "", false, "", 0).tier, Tier::Light);
        // The first step done: the next one decides.
        pr.set_step_status(&a, crate::project::StepStatus::Done);
        assert_eq!(estimate_session(&pr, "", false, "", 0).tier, Tier::High);
        // A fix of the CVE watch is always high-end.
        let mut easy = crate::project::Project::new("/tmp/y");
        easy.add_step("Corriger la typo", "moi");
        let d = estimate_session(&easy, "", true, "", 0);
        assert_eq!(d.tier, Tier::High);
        // The person's mission counts too.
        assert_eq!(
            estimate_session(&easy, "Migrer la base", false, "", 0).tier,
            Tier::High
        );
    }

    #[test]
    fn the_cheapest_able_model_is_chosen_across_ais() {
        let m = |id: &str| ModelInfo::new(id, id);
        let claude = (Agent::ClaudeCode, builtin(Agent::ClaudeCode));
        let gemini = (Agent::Antigravity, builtin(Agent::Antigravity));
        let only = |c: &(Agent, Vec<ModelInfo>), t| choose(std::slice::from_ref(c), t).unwrap();
        // On Claude alone: Haiku for light work, Sonnet for ordinary, Opus for hard.
        let c = only(&claude, Tier::Light);
        assert_eq!((c.agent, c.model.id.as_str()), (Agent::ClaudeCode, "haiku"));
        assert_eq!(only(&claude, Tier::Mid).model.id, "sonnet");
        assert_eq!(only(&claude, Tier::High).model.id, "opus");
        assert!(only(&claude, Tier::Mid).reason.contains("intermédiaire"));
        // Across AIs: Gemini Flash is cheaper than Sonnet for ordinary work.
        let c = choose(&[claude.clone(), gemini], Tier::Mid).unwrap();
        assert_eq!(
            (c.agent, c.model.id.as_str()),
            (Agent::Antigravity, "gemini-2.5-flash")
        );
        // A model outside the plan is never chosen; none reaching the tier: the most capable
        // there is, and the reason says so.
        let mut large = m("mistral-large-4-0");
        large.needs_higher_plan = true;
        let vibe = (
            Agent::Vibe,
            vec![m("devstral-small-2"), large, m("mistral-medium-latest")],
        );
        let c = only(&vibe, Tier::High);
        assert_eq!(c.model.id, "mistral-medium-latest");
        assert!(
            c.reason.contains("aucun modèle haut de gamme"),
            "{}",
            c.reason
        );
        // Equal cost: the first AI given wins.
        let a = (Agent::ClaudeCode, vec![m("x-one")]);
        let b = (Agent::Codex, vec![m("x-two")]);
        assert_eq!(
            choose(&[a.clone(), b.clone()], Tier::Mid).unwrap().agent,
            Agent::ClaudeCode
        );
        assert_eq!(choose(&[b, a], Tier::Mid).unwrap().agent, Agent::Codex);
        // Nothing to choose from.
        assert!(choose(&[], Tier::Light).is_none());
        assert!(choose(&[(Agent::Vibe, Vec::new())], Tier::Light).is_none());
    }

    #[test]
    fn light_work_takes_the_cheapest_light_model_or_none() {
        // Claude Code: Haiku, never Sonnet nor Opus.
        assert_eq!(
            light(&builtin(Agent::ClaudeCode)).map(|m| m.id.as_str()),
            Some("haiku")
        );
        // Codex without a light model in its list: none, it keeps the person's default.
        assert!(light(&builtin(Agent::Codex)).is_none());
        let codex = vec![
            ModelInfo::new("gpt-5.2-codex", "GPT-5.2 Codex"),
            ModelInfo::new("gpt-5.2-mini", "GPT-5.2 mini"),
            ModelInfo::new("gpt-5.2-nano", "GPT-5.2 nano"),
        ];
        assert_eq!(light(&codex).map(|m| m.id.as_str()), Some("gpt-5.2-nano"));
        // Outside the plan: left out.
        let mut nano = ModelInfo::new("gpt-5.2-nano", "nano");
        nano.needs_higher_plan = true;
        let codex = vec![nano, ModelInfo::new("gpt-5.2-mini", "mini")];
        assert_eq!(light(&codex).map(|m| m.id.as_str()), Some("gpt-5.2-mini"));
        assert!(light(&[]).is_none());
    }

    #[test]
    fn the_strong_model_is_the_cheapest_high_end_one() {
        // Claude Code: Opus, never Sonnet; Fable, twice dearer, only when there is no Opus.
        assert_eq!(
            strong(&builtin(Agent::ClaudeCode)).map(|m| m.id.as_str()),
            Some("opus")
        );
        let claude = vec![
            ModelInfo::new("claude-fable-5-2", "Claude Fable 5.2"),
            ModelInfo::new("claude-opus-5-5", "Claude Opus 5.5"),
            ModelInfo::new("claude-sonnet-5-5", "Claude Sonnet 5.5"),
        ];
        assert_eq!(strong(&claude).map(|m| m.id.as_str()), Some("claude-opus-5-5"));
        let fable_only = vec![ModelInfo::new("claude-fable-5-2", "Claude Fable 5.2")];
        assert_eq!(strong(&fable_only).map(|m| m.id.as_str()), Some("claude-fable-5-2"));
        // No high-end model: none, the AI keeps the person's default.
        assert!(strong(&[ModelInfo::new("haiku", "Claude Haiku")]).is_none());
    }

    #[test]
    fn a_model_imposed_on_the_step_wins_over_the_project_then_the_choice() {
        let lists: Vec<_> = Agent::ALL.iter().map(|&a| (a, builtin(a))).collect();
        let cc = Agent::ClaudeCode;
        let got = |s: &str, p: &str, a: Agent| imposed_from(s, p, a, &lists);
        // Nothing imposed: Orchestra chooses.
        assert_eq!(got("", "  ", cc), None);
        // The project's, then the step's over it.
        let i = got("", "opus", cc).unwrap();
        assert_eq!((i.model.as_str(), i.reason.as_str()), ("opus", "imposé pour le projet"));
        let i = got("haiku", "opus", cc).unwrap();
        assert_eq!((i.model.as_str(), i.reason.as_str()), ("haiku", "imposé pour l'étape"));
        // Another AI's model is set aside: the project's is used, else nothing.
        assert_eq!(got("gemini-2.5-pro", "opus", cc).unwrap().model, "opus");
        assert_eq!(got("gemini-2.5-pro", "", cc), None);
        assert_eq!(got("gemini-2.5-pro", "", Agent::Antigravity).unwrap().model, "gemini-2.5-pro");
        // A name no list knows is kept (a newer model); one unsafe on a command line isn't.
        assert_eq!(got("claude-opus-9", "", cc).unwrap().model, "claude-opus-9");
        assert_eq!(got("opus; rm -rf ~", "sonnet", cc).unwrap().model, "sonnet");
    }

    #[test]
    fn vibe_is_never_given_a_model_absent_from_its_current_list() {
        let m = |id: &str| ModelInfo::new(id, id);
        let ids = |l: &[ModelInfo]| l.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        // A hidden model doesn't come back through the person's settings.
        let c = |id: &str| CatalogModel { info: m(id), aliases: Vec::new() };
        let list = vibe_current(
            vec![c("mistral-medium-latest"), c("devstral")],
            &["devstral".to_string()],
            vec![m("devstral"), m("local"), m("mistral-medium-latest")],
        );
        assert_eq!(ids(&list), ["mistral-medium-latest", "local"]);
        // Imposed: only a listed name, for the step else for the project.
        let lists = [(Agent::Vibe, list.clone())];
        let got = |s: &str, p: &str| imposed_from(s, p, Agent::Vibe, &lists).map(|i| i.model);
        assert_eq!(got("local", ""), Some("local".to_string()));
        assert_eq!(got("devstral", "local"), Some("local".to_string()));
        assert_eq!(got("mistral-next", "devstral"), None);
        // Without a list of its own, no name at all: the person's default model stays.
        let empty = [(Agent::Vibe, builtin(Agent::Vibe))];
        assert_eq!(imposed_from("mistral-medium-latest", "", Agent::Vibe, &empty), None);
        assert!(choose(&empty, Tier::Mid).is_none());
        // A restart: the same rule; the other AIs keep a name no list knows.
        assert!(offered(Agent::Vibe, " local ", &list) && offered(Agent::Vibe, "", &[]));
        assert!(!offered(Agent::Vibe, "devstral", &list) && !offered(Agent::Vibe, "local", &[]));
        assert!(offered(Agent::ClaudeCode, "claude-opus-9", &[]));
        assert_eq!(still_offered(Agent::Codex, "gpt-9"), "gpt-9");
    }

    #[test]
    fn every_craft_app_has_one_server_and_only_three_are_unconfined() {
        let all = craft_servers();
        assert_eq!(all.len(), crate::craft::APPS.len());
        for (s, a) in all.iter().zip(crate::craft::APPS.iter()) {
            assert_eq!(s.app, *a);
            assert_eq!(s.args, ["mcp"]);
            assert!(plain(s.name()));
        }
        let mut open: Vec<&str> = all.iter().filter(|s| !s.confined).map(|s| s.name()).collect();
        open.sort();
        assert_eq!(open, ["cadcraft", "gridcraft", "lightcraft"]);
        assert!(craft_server("nope").is_none());
        assert_eq!(craft_server("wordcraft").unwrap().tool_prefix(), "mcp__wordcraft__");
    }

    #[test]
    fn a_confined_craft_server_is_kept_to_the_copy() {
        let root = std::path::Path::new("/tmp/copie du projet");
        let word = craft_server("wordcraft").unwrap();
        assert_eq!(
            word.command_args(Some(root)),
            [
                "mcp",
                "--automation-read-root",
                "/tmp/copie du projet",
                "--automation-write-root",
                "/tmp/copie du projet"
            ]
        );
        assert_eq!(word.command_args(None), ["mcp"]);
        assert!(word.limit().contains("copie"));
        // An app without folder options never gets them.
        let grid = craft_server("gridcraft").unwrap();
        assert_eq!(grid.command_args(Some(root)), ["mcp"]);
        assert!(grid.limit().contains("mode libre"));
    }

    #[test]
    fn a_session_gets_the_craft_servers_switched_on_and_installed() {
        use crate::craft::{app, Found};
        let tool = |id: &str, cli: Option<&str>| Found {
            app: app(id).unwrap(),
            cli: cli.map(PathBuf::from),
            app_dir: None,
        };
        let found = vec![
            tool("wordcraft", Some("/bin/wordcraft-cli")),
            tool("gridcraft", Some("/bin/gridcraft-cli")),
            tool("pdfcraft", None),
        ];
        let on: Vec<String> = ["wordcraft", "gridcraft", "pdfcraft", "deckcraft"]
            .map(String::from)
            .into();
        // A full path on this system (Windows: with its drive).
        let root = std::path::Path::new(if cfg!(windows) { "C:\\copie" } else { "/copie" });
        // Prudent: only the confined one, kept to the copy; pdfcraft's tool and deckcraft
        // aren't there.
        let l = craft_launches(&on, &found, root, false);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "wordcraft");
        assert_eq!(l[0].command, PathBuf::from("/bin/wordcraft-cli"));
        assert_eq!(l[0].args, word_args(root));
        assert_eq!(l[0].json()["args"][2], root.display().to_string());
        // Auto: GridCraft too, without folder options.
        let l = craft_launches(&on, &found, root, true);
        let names: Vec<&str> = l.iter().map(|c| c.name).collect();
        assert_eq!(names, ["wordcraft", "gridcraft"]);
        assert_eq!(l[1].args, ["mcp"]);
        // Nothing switched on: nothing.
        assert!(craft_launches(&[], &found, root, true).is_empty());
        // A relative folder: no confined server, only the unconfined one in auto mode.
        let rel = std::path::Path::new("copie");
        assert!(craft_launches(&on, &found, rel, false).is_empty());
        let l = craft_launches(&on, &found, rel, true);
        let names: Vec<&str> = l.iter().map(|c| c.name).collect();
        assert_eq!(names, ["gridcraft"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_craft_folder_limit_is_the_resolved_copy() {
        use crate::craft::{app, Found};
        let dir =
            std::env::temp_dir().join(format!("orchestra-craft-root-{}", std::process::id()));
        let real = dir.join("vraie copie");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.join("lien");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let found = vec![Found {
            app: app("wordcraft").unwrap(),
            cli: Some(PathBuf::from("/bin/wordcraft-cli")),
            app_dir: None,
        }];
        let l = craft_launches(&["wordcraft".to_string()], &found, &link, false);
        let want = std::fs::canonicalize(&real).unwrap();
        assert_eq!(l[0].args, word_args(&want));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_unconfined_apps_switched_on_are_named_in_a_warning() {
        let on = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Confined apps only: nothing to warn about.
        assert!(craft_unconfined_on(&on(&["wordcraft", "pdfcraft"])).is_empty());
        assert_eq!(craft_unconfined_warning(&[]), None);
        let grid = crate::craft::app("gridcraft").unwrap().label;
        let one = craft_unconfined_on(&on(&["wordcraft", "gridcraft"]));
        assert_eq!(one, [grid]);
        let w = craft_unconfined_warning(&one).unwrap();
        assert!(w.contains(grid) && (w.contains("mode libre") || w.contains("free mode")), "{w}");
        // Several, in the order of the apps, joined with « et ».
        let all = craft_unconfined_on(&on(&["lightcraft", "cadcraft", "gridcraft", "deckcraft"]));
        assert_eq!(all.len(), 3);
        let w = craft_unconfined_warning(&all).unwrap();
        assert!(all.iter().all(|l| w.contains(l)), "{w}");
        assert!(w.contains(&format!(" {} {}", crate::tr!("et", "and"), all[2])), "{w}");
    }

    /// A terminal the person opens gets every app switched on whose tool is here, confined
    /// or not, without any folder option: it has no copy to keep them to.
    #[test]
    fn manual_terminals_get_the_apps_switched_on_without_folder_options() {
        use crate::craft::{app, Found};
        let tool = |id: &str, cli: Option<&str>| Found {
            app: app(id).unwrap(),
            cli: cli.map(PathBuf::from),
            app_dir: None,
        };
        let found = vec![
            tool("wordcraft", Some("/bin/wordcraft-cli")),
            tool("gridcraft", Some("/bin/gridcraft-cli")),
            tool("pdfcraft", None),
            tool("deckcraft", Some("/bin/deckcraft-cli")),
        ];
        let on: Vec<String> = ["gridcraft", "wordcraft", "pdfcraft"].map(String::from).into();
        let l = craft_manual(&on, &found);
        let names: Vec<&str> = l.iter().map(|c| c.name).collect();
        // The order of the apps; pdfcraft's tool missing, deckcraft switched off.
        assert_eq!(names, ["wordcraft", "gridcraft"]);
        assert!(l.iter().all(|c| c.args == ["mcp"]));
        assert_eq!(l[0].command, PathBuf::from("/bin/wordcraft-cli"));
        assert!(craft_manual(&[], &found).is_empty());
        assert!(manual_craft(&on).is_empty(), "tests never read this computer");
        assert!(craft_name_fits("wordcraft") && !craft_name_fits("orchestra"));
        assert!(!craft_name_fits("a.b") && !craft_name_fits(""));
    }

    fn word_args(root: &std::path::Path) -> Vec<String> {
        craft_server("wordcraft").unwrap().command_args(Some(root))
    }

    #[test]
    fn the_step_taken_first_gives_the_imposed_model() {
        let mut pr = crate::project::Project::default();
        let a = pr.add_step("première", "moi");
        let b = pr.add_step("seconde", "moi");
        assert!(pr.set_step_model(&b, "haiku"));
        assert!(!pr.set_step_model("nope", "haiku"));
        // The first open step has none: nothing imposed.
        assert_eq!(imposed(&pr, Agent::ClaudeCode, "", 0), None);
        pr.set_step_status(&a, crate::project::StepStatus::Done);
        assert_eq!(imposed(&pr, Agent::ClaudeCode, "", 0).unwrap().model, "haiku");
        // Cleared: back to the project's.
        pr.set_step_model(&b, " ");
        pr.launch = Some(crate::project::LaunchPrefs {
            commits: true,
            endless: false,
            end: Default::default(),
            agent: None,
            model: "opus".into(),
            saving: Default::default(),
            auto_agent: false,
            mode: Default::default(),
        });
        assert_eq!(imposed(&pr, Agent::ClaudeCode, "", 0).unwrap().model, "opus");
        // Leaving this computer, the step's model and the launch choices stay here.
        pr.set_step_model(&b, "haiku");
        pr.strip_local();
        assert!(pr.steps.iter().all(|s| s.model.is_empty()) && pr.launch.is_none());
    }

    #[test]
    fn the_craft_module_is_proposed_only_when_off_and_a_step_asks_for_a_file() {
        use crate::project::{Module, StepStatus};
        let mut pr = crate::project::Project::default();
        pr.set_module(Module::Craft, Some(false));
        pr.add_step("Rapport : écrire le parseur", "moi");
        assert_eq!(craft_module_proposal(&pr), None);
        let b = pr.add_step("Livrable : faire une présentation PowerPoint", "moi");
        pr.add_step("Export : générer un PDF", "moi");
        let t = craft_module_proposal(&pr).unwrap();
        assert!(t.contains("présentation PowerPoint") && t.contains("et 1 autre"));
        // A finished step no longer asks.
        pr.set_step_status(&b, StepStatus::Done);
        assert!(!craft_module_proposal(&pr).unwrap().contains("et 1 autre"));
        // Module on: nothing to propose.
        pr.set_module(Module::Craft, Some(true));
        assert_eq!(craft_module_proposal(&pr), None);
    }

    #[test]
    fn asks_craft_file_spots_office_requests() {
        for t in [
            "Rapport : écrire une présentation pour le client",
            "Docs: export the roadmap as a PDF",
            "Faire des diapositives du bilan",
            "Générer report.pptx",
            "Produire un tableur des coûts",
            "Create an Excel budget",
            "Draft the spec in Word",
            "Fill summary.docx and data.xlsx",
            "Build a slide deck",
        ] {
            assert!(asks_craft_file(t), "{t}");
        }
        for t in [
            "Relecture : corriger le keyword matching",
            "Sécurité : chiffrer le password",
            "Réglages : renommer le bouton",
            "",
        ] {
            assert!(!asks_craft_file(t), "{t}");
        }
    }

    #[test]
    fn opencodes_models_are_read_by_provider() {
        let found = opencode_models(
            "opencode/big-pickle\nopenai/gpt-6\nopenrouter/qwen/qwen4-coder\nopenai/gpt-6-mini\n\nError: no server\n-x/y\nopenai/gpt-6\n",
        );
        let seen: Vec<(&str, Vec<&str>)> = by_provider(&found)
            .into_iter()
            .map(|(p, l)| (p, l.iter().map(|m| m.label.as_str()).collect()))
            .collect();
        assert_eq!(
            seen,
            [
                ("opencode", vec!["big-pickle"]),
                ("openai", vec!["gpt-6", "gpt-6-mini"]),
                ("openrouter", vec!["qwen/qwen4-coder"]),
            ]
        );
        for bad in ["", "gpt-6", "/x", "x/", "--model/x", "a/b c", "a/b\"}"] {
            assert!(!provider_model(bad), "{bad}");
        }
    }
}
