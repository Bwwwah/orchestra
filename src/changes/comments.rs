//! The person's comments on the lines of a session's diff (`Workspace::diff_comments`): they
//! wait in a batch, go to the session's AI together, then are marked treated. The AI goes on
//! changing the file meanwhile, so a comment keeps the text of its line and finds it again
//! by it (`DiffComment::place`).

use super::Row;
use crate::model::{Workspace, new_id, now_ms};
use serde::{Deserialize, Serialize};

/// Longest comment kept (characters).
const TEXT_MAX: usize = 4_000;

/// Where a comment stands; it never goes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// In the batch, not sent yet.
    #[default]
    Batch,
    Sent,
    /// The AI treated it.
    Done,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Batch => crate::tr!("Dans le lot", "In the batch"),
            Stage::Sent => crate::tr!("Envoyé", "Sent"),
            Stage::Done => crate::tr!("Traité", "Treated"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DiffComment {
    pub id: String,
    /// The session (`RunRecord::id`).
    pub run: String,
    /// The file, from the copy's root.
    pub file: String,
    /// The commit the diff was made against.
    #[serde(default)]
    pub base: String,
    /// `line` is counted in the file before the changes: a line removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
    /// Its number when the comment was written.
    #[serde(default)]
    pub line: u32,
    /// The line itself then, as the screen shows it, its secrets masked.
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub stage: Stage,
    /// When it was written (ms).
    #[serde(default)]
    pub at: u64,
}

/// Where a comment shows in a file's diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Under this row; None: its line is no longer in the diff.
    pub row: Option<usize>,
    /// The line isn't the one commented any more.
    pub changed: bool,
}

impl DiffComment {
    /// A comment still to be written on `row`; None: not a line of the file.
    pub fn on(run: &str, base: &str, file: &str, row: &Row) -> Option<DiffComment> {
        let old = row.new.is_none();
        Some(DiffComment {
            id: new_id(),
            run: run.into(),
            file: file.into(),
            base: base.into(),
            old,
            line: row.new.or(row.old)?,
            quote: crate::messaging::without_secrets(&row.text),
            ..Default::default()
        })
    }

    /// Ready to go in the batch, its secrets masked; None when nothing is written.
    pub fn written(mut self) -> Option<DiffComment> {
        // Masked before it is cut: half a key would no longer be recognised.
        let text = crate::messaging::without_secrets(self.text.trim());
        if text.is_empty() {
            return None;
        }
        self.text = text.chars().take(TEXT_MAX).collect();
        if self.text.len() < text.len() {
            self.text.push('…');
        }
        self.at = now_ms();
        Some(self)
    }

    /// Its line in `rows`: the same number and text, else the nearest line of the same text
    /// (lines were added or removed above it), else what is now at that number.
    pub fn place(&self, rows: &[Row]) -> Place {
        let number = |r: &Row| if self.old { r.old } else { r.new };
        let there = rows.iter().position(|r| number(r) == Some(self.line));
        // A line with a secret is only known again at its number.
        let same = |r: &Row| {
            r.text == self.quote || crate::messaging::without_secrets(&r.text) == self.quote
        };
        if there.is_some_and(|i| same(&rows[i])) {
            return Place {
                row: there,
                changed: false,
            };
        }
        let moved = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !self.quote.trim().is_empty() && r.text == self.quote)
            .filter_map(|(i, r)| Some((number(r)?.abs_diff(self.line), i)))
            .min()
            .map(|(_, i)| i);
        Place {
            row: moved.or(there),
            changed: moved.is_none(),
        }
    }
}

impl Workspace {
    /// Takes a comment out of its batch: one already sent stays.
    pub fn remove_diff_comment(&mut self, id: &str) {
        let before = self.diff_comments.len();
        self.diff_comments
            .retain(|c| c.id != id || c.stage != Stage::Batch);
        if self.diff_comments.len() < before {
            self.diff_comments_gone.insert(id.into());
        }
    }
}

/// The comments of the file written meanwhile by an AI joined into ours: those of both, each
/// at its most advanced stage, without the ones removed here. True when ours changed.
pub fn merge(ws: &mut Workspace, disk: &Workspace) -> bool {
    let mut changed = false;
    for c in &disk.diff_comments {
        match ws.diff_comments.iter_mut().find(|x| x.id == c.id) {
            Some(mine) if c.stage > mine.stage => *mine = c.clone(),
            Some(_) => continue,
            None if ws.diff_comments_gone.contains(&c.id) => continue,
            None => ws.diff_comments.push(c.clone()),
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::Kind;

    fn added(n: u32, text: &str) -> Row {
        Row {
            kind: Kind::Added,
            old: None,
            new: Some(n),
            text: text.into(),
        }
    }

    fn removed(n: u32, text: &str) -> Row {
        Row {
            kind: Kind::Removed,
            old: Some(n),
            new: None,
            text: text.into(),
        }
    }

    fn on(row: &Row, text: &str) -> DiffComment {
        let mut c = DiffComment::on("r1", "abc", "src/a.rs", row).unwrap();
        c.text = text.into();
        c.written().unwrap()
    }

    #[test]
    fn a_comment_follows_its_line() {
        let rows = [removed(2, "old"), added(2, "new"), added(3, "}")];
        let at = |row, changed| Place { row, changed };
        let (gone, new) = (on(&rows[0], "why?"), on(&rows[1], "rename"));
        assert!(gone.old && !new.old);
        assert_eq!(gone.place(&rows), at(Some(0), false));
        assert_eq!(new.place(&rows), at(Some(1), false));
        // Two lines added above it, one of the same text far below.
        let mut later = vec![removed(2, "old"), added(2, "x"), added(3, "y")];
        later.extend([added(4, "new"), added(90, "new")]);
        assert_eq!(new.place(&later), at(Some(3), false));
        // Rewritten: under what is now there, and said so.
        assert_eq!(new.place(&[added(2, "other")]), at(Some(0), true));
        // No longer in the diff at all.
        assert_eq!(new.place(&[]), at(None, true));
    }

    #[test]
    fn only_a_line_of_the_file_takes_a_comment() {
        let hunk = Row {
            kind: Kind::Hunk,
            old: None,
            new: None,
            text: "@@ -1 +1 @@".into(),
        };
        assert!(DiffComment::on("r1", "abc", "a", &hunk).is_none());
        let blank = DiffComment::on("r1", "abc", "a", &added(1, "x")).unwrap();
        assert!(blank.written().is_none());
    }

    #[test]
    fn secrets_are_masked_and_the_line_is_still_found() {
        let key = format!("sk-ant-{}", "a1B2c3D4".repeat(5));
        let row = added(7, &format!("let key = \"{key}\";"));
        let c = on(&row, &format!("retire {key}"));
        assert!(!c.quote.contains(&key) && !c.text.contains(&key));
        assert!(!c.place(&[row]).changed);
    }

    #[test]
    fn a_long_comment_is_cut() {
        let c = on(&added(1, "x"), &"é".repeat(TEXT_MAX + 5));
        assert_eq!(c.text.chars().count(), TEXT_MAX + 1);
    }

    #[test]
    fn two_copies_keep_every_comment_but_the_removed_ones() {
        let mut ws = Workspace::default();
        let (a, b) = (on(&added(1, "x"), "a"), on(&added(2, "y"), "b"));
        ws.diff_comments = vec![a.clone(), b.clone()];
        // The file on the disk: one treated by the AI, the other as it was, a third one.
        let mut disk = Workspace::default();
        let treated = DiffComment {
            stage: Stage::Done,
            ..a.clone()
        };
        let other = on(&added(3, "z"), "c");
        disk.diff_comments = vec![treated.clone(), b.clone(), other.clone()];
        ws.remove_diff_comment(&b.id);
        assert!(merge(&mut ws, &disk));
        assert_eq!(ws.diff_comments, [treated, other]);
        assert!(!merge(&mut ws, &disk));
        // Sent: it no longer leaves.
        ws.remove_diff_comment(&a.id);
        assert_eq!(ws.diff_comments.len(), 2);
    }

    #[test]
    fn the_comments_are_kept_in_the_file() {
        let old: Workspace = serde_json::from_str("{}").unwrap();
        assert!(old.diff_comments.is_empty());
        assert!(!serde_json::to_string(&old).unwrap().contains("diff_comm"));
        let ws = Workspace {
            diff_comments: vec![on(&removed(4, "x"), "pourquoi ?")],
            ..Default::default()
        };
        let json = serde_json::to_string(&ws).unwrap();
        let back: Workspace = serde_json::from_str(&json).unwrap();
        assert_eq!(back.diff_comments, ws.diff_comments);
    }
}
