//! The skills really read in autonomous sessions: one line per skill given by `use_skill`,
//! written by Orchestra's MCP server in `skill-loads.jsonl` of the data folder. The AIs' own
//! session files don't tell them apart from a refused call, and some aren't read at all.
//!
//! For the uses said on the Skills screen, with those of `sessions::SessionInfo::skills` (the
//! AIs' own skill loaders, which never count these), and for « Session en direct ».

use crate::LockOrRecover;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Load {
    pub at_ms: u64,
    /// The session (`RunRecord::id`).
    pub run: String,
    /// The step it was on; empty: none.
    pub step: String,
    /// The folder the session works in.
    pub copy: String,
    pub skill: String,
}

fn file() -> PathBuf {
    crate::store::data_dir().join("skill-loads.jsonl")
}

/// Notes a skill just given to a session. Only counts depend on it: a failure to write is left
/// aside.
pub fn record(load: &Load) {
    record_in(&file(), load);
}

fn record_in(path: &Path, load: &Load) {
    use std::io::Write;
    let Ok(mut line) = serde_json::to_string(load) else {
        return;
    };
    line.push('\n');
    let _ = path.parent().map(std::fs::create_dir_all);
    // In one write: several sessions may add to it at once.
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// What `record` noted, a skill read again by a session for the same step counted once. Read
/// again only when the file grew: asked on each frame.
pub fn all() -> Arc<Vec<Load>> {
    type Read = (PathBuf, u64, Arc<Vec<Load>>);
    static LAST: Mutex<Option<Read>> = Mutex::new(None);
    let path = file();
    let len = std::fs::metadata(&path).map_or(0, |m| m.len());
    let mut last = LAST.lock_or_recover();
    if let Some((p, l, loads)) = last.as_ref()
        && *l == len
        && *p == path
    {
        return loads.clone();
    }
    let loads = Arc::new(read(&path));
    *last = Some((path, len, loads.clone()));
    loads
}

fn read(path: &Path) -> Vec<Load> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Load>(l).ok())
        .filter(|l| !l.skill.is_empty())
        .filter(|l| {
            let session = if l.run.is_empty() { &l.copy } else { &l.run };
            seen.insert((session.clone(), l.step.clone(), l.skill.to_lowercase()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_counts_once_per_session_and_step() {
        let path = std::env::temp_dir().join(format!("{}.jsonl", crate::model::new_id()));
        assert!(read(&path).is_empty());
        let load = |run: &str, step: &str, skill: &str| Load {
            at_ms: 5,
            run: run.into(),
            step: step.into(),
            copy: "/copies/a".into(),
            skill: skill.into(),
        };
        let kept = [load("r1", "s1", "tdd"), load("r1", "s2", "tdd"), load("r2", "s1", "tdd")];
        for l in &kept {
            record_in(&path, l);
        }
        record_in(&path, &load("r1", "s1", "TDD"));
        // A line cut short, or without a skill, is left out.
        std::fs::write(&path, format!("{}{{\"skill\":\n{{}}\n", std::fs::read_to_string(&path).unwrap())).unwrap();
        assert_eq!(read(&path), kept);
        let _ = std::fs::remove_file(path);
    }
}
