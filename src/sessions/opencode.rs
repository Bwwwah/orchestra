//! The conversations of OpenCode 2: rows of one SQLite database for every project
//! (`~/.local/share/opencode/opencode.db`), only ever read here. Checked with OpenCode 2.6.7.
//!
//! A session has no file of its own: its `SessionInfo::path` is the database's followed by its
//! id. OpenCode 2 gives its models no to-do tool: there is no plan to read.

use super::{Tokens, Tool, Turn, Who, mark_internal, short};
use crate::sessions::SessionInfo;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// The database: `$XDG_DATA_HOME/opencode/opencode.db`, by default in `~/.local/share`;
/// `OPENCODE_DB` names another one, from the same folder.
pub(super) fn database() -> PathBuf {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let usual = match var("XDG_DATA_HOME") {
        Some(data) => PathBuf::from(data).join("opencode").join("opencode.db"),
        None => crate::auto::Agent::OpenCode.session_dir_in(Path::new(""), Path::new("")),
    };
    match var("OPENCODE_DB") {
        Some(own) => usual.with_file_name(own),
        None => usual,
    }
}

/// Changes each time OpenCode writes in its database, whose last writes wait in a file beside.
pub(super) fn stamp(db: &Path) -> u64 {
    let written = |p: &Path| {
        let at = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
        Some(at.duration_since(UNIX_EPOCH).ok()?.as_micros() as u64)
    };
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    written(db).max(written(Path::new(&wal))).unwrap_or(0)
}

fn open(db: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::from_millis(500))?;
    Ok(c)
}

fn text_of(data: &str) -> String {
    let v: Value = serde_json::from_str(data).unwrap_or_default();
    v["text"].as_str().unwrap_or_default().trim().to_string()
}

/// `{"id": "gpt-6", "providerID": "openai"}` as OpenCode names it: « openai/gpt-6 ».
fn model_name(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some(format!(
        "{}/{}",
        v["providerID"].as_str()?,
        v["id"].as_str()?
    ))
}

/// The sessions as last read, kept while they don't change.
#[derive(Default)]
pub(super) struct Sessions {
    stamp: u64,
    known: HashMap<String, (i64, SessionInfo)>,
}

impl Sessions {
    pub(super) fn all(&self) -> impl Iterator<Item = &SessionInfo> {
        self.known.values().map(|(_, s)| s)
    }

    /// Read what changed in `db` since the last call, leaving out the sessions untouched since
    /// `oldest` (ms). Returns true when something did.
    pub(super) fn scan(&mut self, db: &Path, oldest: u64) -> bool {
        let stamp = stamp(db);
        if stamp == self.stamp {
            return false;
        }
        // Busy, or the database of a version that keeps them otherwise: as it was, until the
        // next write.
        let Ok(known) = self.read(db, oldest) else {
            return false;
        };
        (self.stamp, self.known) = (stamp, known);
        true
    }

    fn read(
        &self,
        db: &Path,
        oldest: u64,
    ) -> rusqlite::Result<HashMap<String, (i64, SessionInfo)>> {
        let c = open(db)?;
        // Not the sub-agents' (`parent_id`).
        let mut rows = c.prepare(
            "SELECT id, time_updated, directory, coalesce(title, ''), coalesce(model, ''),
                    time_created, cost, tokens_input, tokens_output, tokens_reasoning,
                    tokens_cache_read, tokens_cache_write
             FROM session_v2 WHERE parent_id IS NULL AND time_updated >= ?1",
        )?;
        let mut count = c.prepare(
            "SELECT count(*) FILTER (WHERE type = 'user'),
                    count(*) FILTER (WHERE type = 'assistant')
             FROM session_message WHERE session_id = ?1",
        )?;
        let mut answered = c.prepare(
            "SELECT coalesce(json_extract(data, '$.model'), '') FROM session_message
             WHERE session_id = ?1 AND type = 'assistant' ORDER BY seq DESC LIMIT 1",
        )?;
        let mut asked = c.prepare(
            "SELECT data FROM session_message
             WHERE session_id = ?1 AND type = 'user' ORDER BY seq LIMIT 1",
        )?;
        let mut said = c.prepare(
            "SELECT p.data FROM session_part p JOIN session_message m ON m.id = p.message_id
             WHERE p.session_id = ?1 AND p.type = 'text'
             ORDER BY m.seq DESC, p.ordinal DESC LIMIT 1",
        )?;
        let mut known = HashMap::new();
        let mut found = rows.query([oldest as i64])?;
        while let Some(r) = found.next()? {
            let (id, updated): (String, i64) = (r.get(0)?, r.get(1)?);
            if let Some(same) = self.known.get(&id).filter(|(at, _)| *at == updated) {
                known.insert(id, same.clone());
                continue;
            }
            let mut s = SessionInfo::new(Tool::OpenCode, &db.join(&id));
            s.cwd = r.get(2)?;
            s.title = short(&r.get::<_, String>(3)?, 120);
            // The one chosen for the session, else the one that answered last.
            s.model = model_name(&r.get::<_, String>(4)?).unwrap_or_else(|| {
                let last = answered.query_row([&id], |r| r.get::<_, String>(0));
                last.ok().and_then(|m| model_name(&m)).unwrap_or_default()
            });
            s.started = r.get::<_, i64>(5)?.max(0) as u64;
            s.last_activity = updated.max(0) as u64;
            let n = |i| r.get::<_, i64>(i).map(|n| n.max(0) as u64);
            s.tokens = Tokens {
                billed: n(7)? + n(8)? + n(9)? + n(11)?,
                cached: n(10)?,
                // In dollars, as OpenCode counts it.
                cost_micro: (r.get::<_, f64>(6)? * 1e6) as u64,
            };
            let first = asked.query_row([&id], |r| r.get::<_, String>(0));
            let first = first.map(|d| text_of(&d)).unwrap_or_default();
            mark_internal(&mut s, &first);
            if s.title.is_empty() {
                s.title = short(&first, 120);
            }
            (s.user_messages, s.agent_messages) =
                count.query_row([&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let last = said.query_row([&id], |r| r.get::<_, String>(0));
            s.last_reply = short(&last.map(|d| text_of(&d)).unwrap_or_default(), 200);
            known.insert(id, (updated, s));
        }
        Ok(known)
    }
}

/// The providers used on a subscription, signed in to rather than given an API key
/// (« openai » for ChatGPT, « github-copilot »). Only the kind of each credential is read.
pub(super) fn signed_in(db: &Path) -> Vec<String> {
    let read = || -> rusqlite::Result<Vec<String>> {
        let c = open(db)?;
        let mut q = c.prepare(
            "SELECT DISTINCT integration_id FROM credential
             WHERE active = 1 AND integration_id IS NOT NULL
               AND json_extract(value, '$.type') = 'oauth' ORDER BY 1",
        )?;
        q.query_map([], |r| r.get(0))?.collect()
    };
    read().unwrap_or_default()
}

/// The last `max` turns of the session at `path` (the database's path, then its id).
pub(super) fn transcript(path: &Path, max: usize) -> Vec<Turn> {
    let (Some(db), Some(id)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return vec![];
    };
    turns(db, id, max).unwrap_or_default()
}

fn turns(db: &Path, id: &str, max: usize) -> rusqlite::Result<Vec<Turn>> {
    let c = open(db)?;
    // A person's message holds its text; the AI's is in parts.
    let mut rows = c.prepare(
        "SELECT m.type, m.time_created, coalesce(p.type, ''), coalesce(p.data, m.data)
         FROM session_message m LEFT JOIN session_part p ON p.message_id = m.id
         WHERE m.session_id = ?1 AND m.type IN ('user', 'assistant')
           AND (m.type = 'user' OR p.type IN ('text', 'tool'))
         ORDER BY m.seq DESC, p.ordinal DESC LIMIT ?2",
    )?;
    let mut out = vec![];
    let mut found = rows.query(params![id, max as i64])?;
    while let Some(r) = found.next()? {
        let (from, part): (String, String) = (r.get(0)?, r.get(2)?);
        let data: String = r.get(3)?;
        let (who, text) = match (from.as_str(), part.as_str()) {
            ("user", _) => (Who::User, text_of(&data)),
            (_, "tool") => (Who::Tool, tool_line(&data)),
            _ => (Who::Agent, text_of(&data)),
        };
        if !text.is_empty() {
            let at = r.get::<_, i64>(1)?.max(0) as u64;
            out.push(Turn { who, text, at });
        }
    }
    out.reverse();
    Ok(out)
}

/// « read src/a.rs »: the tool, and what it was used on.
fn tool_line(data: &str) -> String {
    let v: Value = serde_json::from_str(data).unwrap_or_default();
    let name = v["name"].as_str().unwrap_or_default();
    let input = &v["state"]["input"];
    let on = [
        "path",
        "filePath",
        "command",
        "pattern",
        "url",
        "query",
        "description",
    ]
    .iter()
    .find_map(|k| input[*k].as_str())
    .unwrap_or_default();
    short(format!("{name} {on}").trim(), 160)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables and the rows OpenCode 2.6.7 wrote, less the columns not read here.
    const WRITTEN: &str = r#"
        CREATE TABLE session_v2 (id text PRIMARY KEY, parent_id text, directory text NOT NULL,
            title text, model text, cost real NOT NULL, tokens_input integer NOT NULL,
            tokens_output integer NOT NULL, tokens_reasoning integer NOT NULL,
            tokens_cache_read integer NOT NULL, tokens_cache_write integer NOT NULL,
            time_created integer NOT NULL, time_updated integer NOT NULL);
        CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL,
            type text NOT NULL, seq integer NOT NULL, time_created integer NOT NULL,
            data text NOT NULL);
        CREATE TABLE session_part (message_id text NOT NULL, session_id text NOT NULL,
            ordinal integer NOT NULL, type text NOT NULL, data text NOT NULL);
        INSERT INTO session_v2 VALUES
            ('ses_1', NULL, '/x/projet', NULL, NULL, 0.0125,
             11, 7, 2, 50, 3, 1000, 5000),
            ('ses_enfant', 'ses_1', '/x/projet', 'Sous-agent', NULL, 0, 0, 0, 0, 0, 0, 1000, 5000),
            ('ses_vieille', NULL, '/x/projet', 'Vieille', NULL, 0, 0, 0, 0, 0, 0, 1, 2);
        INSERT INTO session_message VALUES
            ('m1', 'ses_1', 'user', 4, 1000, '{"text":"utilise des outils","files":[]}'),
            ('m2', 'ses_1', 'assistant', 7, 2000, '{"content":[]}'),
            ('m3', 'ses_1', 'assistant', 17, 3000, '{"content":[],"model":{"id":"gpt-6","providerID":"openai"}}'),
            ('m4', 'ses_1', 'idle', 43, 4000, '{"outcome":"succeeded"}');
        INSERT INTO session_part VALUES
            ('m2', 'ses_1', 0, 'text', '{"type":"text","text":"Je regarde."}'),
            ('m2', 'ses_1', 1, 'tool', '{"type":"tool","name":"shell","state":{"status":"completed","input":{"command":"echo salut","description":"dit salut"}}}'),
            ('m3', 'ses_1', 0, 'reasoning', '{"type":"reasoning","text":"hum"}'),
            ('m3', 'ses_1', 1, 'text', '{"type":"text","text":"Fini."}');
    "#;

    fn written() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("orch-ocdb-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("opencode.db");
        Connection::open(&db)
            .unwrap()
            .execute_batch(WRITTEN)
            .unwrap();
        (dir, db)
    }

    #[test]
    fn reads_the_sessions_of_the_database() {
        let (dir, db) = written();
        let mut all = Sessions::default();
        assert!(all.scan(&db, 100));
        assert!(!all.scan(&db, 100), "nothing written since");
        let found: Vec<_> = all.all().collect();
        assert_eq!(found.len(), 1, "neither the sub-agent's nor the old one");
        let s = found[0];
        assert_eq!((s.id.as_str(), s.cwd.as_str()), ("ses_1", "/x/projet"));
        assert_eq!(s.title, "utilise des outils");
        assert_eq!(
            (s.model.as_str(), s.last_reply.as_str()),
            ("openai/gpt-6", "Fini.")
        );
        assert_eq!((s.user_messages, s.agent_messages), (1, 2));
        assert_eq!((s.started, s.last_activity), (1000, 5000));
        let tokens = Tokens {
            billed: 23,
            cached: 50,
            cost_micro: 12_500,
        };
        assert_eq!(s.tokens, tokens);
        assert_eq!(s.resume_args().as_deref(), Some("opencode --session ses_1"));

        let shown = |max| -> Vec<(Who, String)> {
            transcript(&s.path, max)
                .into_iter()
                .map(|t| (t.who, t.text))
                .collect()
        };
        assert_eq!(
            shown(50),
            [
                (Who::User, "utilise des outils".to_string()),
                (Who::Agent, "Je regarde.".into()),
                (Who::Tool, "shell echo salut".into()),
                (Who::Agent, "Fini.".into()),
            ]
        );
        assert_eq!(shown(1), [(Who::Agent, "Fini.".to_string())]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// No database, or the one of a version that keeps its sessions otherwise: none, no error.
    #[test]
    fn an_unknown_database_gives_no_session() {
        let dir = std::env::temp_dir().join(format!("orch-ocdb-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("opencode.db");
        let mut all = Sessions::default();
        assert!(!all.scan(&db, 0));
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE session (id text)")
            .unwrap();
        assert!(!all.scan(&db, 0));
        assert!(transcript(&db.join("ses_1"), 10).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_subscription_is_told_from_an_api_key() {
        let (dir, db) = written();
        assert!(signed_in(&db).is_empty(), "no such table");
        Connection::open(&db)
            .unwrap()
            .execute_batch(
                r#"CREATE TABLE credential (integration_id text, value text NOT NULL, active integer);
                INSERT INTO credential VALUES
                    ('openai', '{"type":"oauth","access":"a"}', 1),
                    ('github-copilot', '{"type":"oauth","access":"a"}', NULL),
                    ('mistral', '{"type":"key","key":"k"}', 1);"#,
            )
            .unwrap();
        assert_eq!(signed_in(&db), ["openai"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
