//! What a session changed in its working copy, file by file and line by line, for the
//! « Changements » screen (`app/orch_ui/board/changes.rs`): git's diff against the commit the
//! copy started from, and the new files git doesn't track yet, read here without following
//! links. Everything is bounded: a session may leave a huge or a binary file behind.

use std::io::Read;
use std::path::Path;

pub mod comments;

/// The lines kept per file, and the characters kept per line.
const ROWS_MAX: usize = 5_000;
const LINE_MAX: usize = 2_000;
/// The new files read: the largest one, and all of them together. The others are listed only.
const NEW_FILE_MAX: u64 = 1 << 20;
const NEW_TOTAL_MAX: u64 = 8 << 20;
/// Like git: a NUL this early makes a file binary.
const BINARY_PROBE: usize = 8_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    New,
    Deleted,
    Changed,
}

/// Why a file's lines aren't shown, or not all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Binary,
    /// Only the first `ROWS_MAX` lines are there.
    Cut,
    TooBig,
    /// A folder with a repository of its own, a socket…
    NotAFile,
    /// A merge left it in conflict.
    Unmerged,
    Unreadable,
    /// No longer changed: listed for its comments only.
    Same,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// « @@ -1,3 +1,4 @@ »
    Hunk,
    Same,
    Added,
    Removed,
    /// The line above has no line end: it is the file's last.
    NoNewline,
}

/// One line of the unified diff, with its number before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    /// Ready to be shown (see `shown`).
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// From the copy's root.
    pub path: String,
    pub state: State,
    /// Lines added and removed; None when they can't be counted (binary, not read).
    pub counts: Option<(u32, u32)>,
    pub rows: Vec<Row>,
    pub note: Option<Note>,
    /// The longest row, in monospaced cells.
    pub widest: usize,
}

impl File {
    fn new(path: &str, state: State) -> File {
        File {
            path: path.to_string(),
            state,
            counts: None,
            rows: vec![],
            note: None,
            widest: 0,
        }
    }

    /// A file that has comments and no change any more.
    pub fn unchanged(path: &str) -> File {
        File {
            note: Some(Note::Same),
            ..File::new(path, State::Changed)
        }
    }

    fn push(&mut self, kind: Kind, old: Option<u32>, new: Option<u32>, text: &str) {
        if self.rows.len() >= ROWS_MAX {
            self.note = Some(Note::Cut);
            return;
        }
        let text = shown(text);
        self.widest = self.widest.max(cells(&text));
        self.rows.push(Row {
            kind,
            old,
            new,
            text,
        });
    }
}

/// How many monospaced cells `s` takes, the wide scripts counted double.
fn cells(s: &str) -> usize {
    s.chars().map(|c| if c < '\u{1100}' { 1 } else { 2 }).sum()
}

/// A line or a path as it can be shown, not too long: see `legible`.
pub fn shown(s: &str) -> String {
    let s = s.strip_suffix('\r').unwrap_or(s);
    match s.char_indices().nth(LINE_MAX) {
        Some((end, _)) => legible(&s[..end]) + "…",
        None => legible(s),
    }
}

/// One line with tabs as spaces, and the characters that hide or reorder what is around them
/// written out, so that the code reads as it runs.
pub fn legible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\t' => out.push_str("    "),
            '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{FEFF}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}' => out.push_str(&format!("<U+{:04X}>", c as u32)),
            c if c.is_control() => out.push_str(&format!("<U+{:04X}>", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The files the copy at `worktree` changed since `base`, committed or not, the new ones
/// included, by path.
pub fn read(worktree: &str, base: &str) -> Result<Vec<File>, String> {
    let wt = Path::new(worktree);
    let mut files = parse(&crate::git::diff_from(wt, base)?)?;
    let mut room = NEW_TOTAL_MAX;
    for path in crate::git::untracked(wt)? {
        files.push(new_file(wt, &path, &mut room));
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// « 12\t3\tsrc/a.rs », or « -\t-\tlogo.png » for a binary.
fn stat(s: &str) -> Option<File> {
    let mut f = s.splitn(3, '\t');
    let (added, removed, path) = (f.next()?, f.next()?, f.next()?);
    let mut file = File::new(path, State::Changed);
    match (added.parse(), removed.parse()) {
        (Ok(a), Ok(r)) => file.counts = Some((a, r)),
        _ => file.note = Some(Note::Binary),
    }
    Some(file)
}

/// « @@ -3,7 +3,9 @@ fn name() »: where each side starts and how many lines it has.
fn hunk(l: &str) -> Option<((u32, u32), (u32, u32))> {
    let (sides, _) = l.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = sides.split_once(" +")?;
    let side = |s: &str| {
        let (at, n) = s.split_once(',').unwrap_or((s, "1"));
        Some((at.parse().ok()?, n.parse().ok()?))
    };
    Some((side(old)?, side(new)?))
}

/// What `git::diff_from` answers.
fn parse(out: &str) -> Result<Vec<File>, String> {
    if out.is_empty() {
        return Ok(vec![]);
    }
    let odd = || {
        crate::tr!(
            "la réponse de git n'a pas pu être lue",
            "git's answer couldn't be read"
        )
        .to_string()
    };
    let (stats, patch) = out.split_once("\0\0").ok_or_else(odd)?;
    let mut stats = stats.split('\0');
    let mut files: Vec<File> = vec![];
    // The lines left in the hunk, before and after: inside one, a line is told by its first
    // character only, whatever it looks like.
    let (mut old_left, mut new_left) = (0u32, 0u32);
    let (mut old, mut new) = (0u32, 0u32);
    for l in patch.split('\n') {
        let inside = old_left > 0 || new_left > 0;
        let unmerged = l.starts_with("* Unmerged path ");
        if !inside && (unmerged || l.starts_with("diff --git ")) {
            let mut f = stats.next().and_then(stat).ok_or_else(odd)?;
            if unmerged {
                f.note = Some(Note::Unmerged);
            }
            files.push(f);
            continue;
        }
        let Some(f) = files.last_mut() else {
            continue;
        };
        if l.starts_with('\\') {
            f.push(Kind::NoNewline, None, None, "");
        } else if inside {
            match l.as_bytes().first() {
                Some(b'+') => {
                    f.push(Kind::Added, None, Some(new), &l[1..]);
                    new += 1;
                    new_left = new_left.saturating_sub(1);
                }
                Some(b'-') => {
                    f.push(Kind::Removed, Some(old), None, &l[1..]);
                    old += 1;
                    old_left = old_left.saturating_sub(1);
                }
                // A line both sides have; git may leave out the space of an empty one.
                Some(b' ') | None => {
                    f.push(Kind::Same, Some(old), Some(new), l.get(1..).unwrap_or(""));
                    old += 1;
                    new += 1;
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                }
                _ => return Err(odd()),
            }
        } else if let Some(((o, on), (n, nn))) = hunk(l) {
            (old, old_left, new, new_left) = (o, on, n, nn);
            f.push(Kind::Hunk, None, None, l);
        } else if l.starts_with("new file mode ") {
            f.state = State::New;
        } else if l.starts_with("deleted file mode ") {
            f.state = State::Deleted;
        }
    }
    // Each file counted has its patch: else the two lists wouldn't match.
    if stats.next().is_some() {
        return Err(odd());
    }
    Ok(files)
}

/// A new file git doesn't track: all its lines are added. A link shows where it points, as
/// git would, and is never followed. `room`: the bytes that may still be read.
fn new_file(wt: &Path, path: &str, room: &mut u64) -> File {
    let mut f = File::new(path, State::New);
    let at = wt.join(path);
    let bytes = match std::fs::symlink_metadata(&at) {
        Err(_) => Err(Note::Unreadable),
        Ok(m) if m.is_symlink() => std::fs::read_link(&at)
            .map(|to| to.to_string_lossy().into_owned().into_bytes())
            .map_err(|_| Note::Unreadable),
        Ok(m) if !m.is_file() => Err(Note::NotAFile),
        Ok(m) if m.len() > NEW_FILE_MAX.min(*room) => Err(Note::TooBig),
        // Bounded again: it may have grown since.
        Ok(_) => {
            let mut b = vec![];
            std::fs::File::open(&at)
                .and_then(|o| o.take(NEW_FILE_MAX).read_to_end(&mut b))
                .map(|_| b)
                .map_err(|_| Note::Unreadable)
        }
    };
    let bytes = match bytes {
        Ok(b) => b,
        Err(note) => {
            f.note = Some(note);
            return f;
        }
    };
    *room = room.saturating_sub(bytes.len() as u64);
    if bytes[..bytes.len().min(BINARY_PROBE)].contains(&0) {
        f.note = Some(Note::Binary);
        return f;
    }
    let text = String::from_utf8_lossy(&bytes);
    let n = text.split_terminator('\n').count() as u32;
    f.counts = Some((n, 0));
    if n > 0 {
        f.push(Kind::Hunk, None, None, &format!("@@ -0,0 +1,{n} @@"));
    }
    for (l, i) in text.split_terminator('\n').zip(1..) {
        f.push(Kind::Added, None, Some(i), l);
    }
    if n > 0 && !text.ends_with('\n') {
        f.push(Kind::NoNewline, None, None, "");
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> String {
        let o = crate::proc::command("git")
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    /// A throwaway repository, removed at the end of the test.
    struct Repo(std::path::PathBuf);

    impl Repo {
        fn new() -> Repo {
            let id = uuid::Uuid::new_v4().simple().to_string();
            let dir = std::env::temp_dir().join(format!("orch-changes-{id}"));
            std::fs::create_dir_all(&dir).unwrap();
            git(&dir, &["init", "-q"]);
            Repo(dir)
        }

        fn write(&self, name: &str, text: impl AsRef<[u8]>) {
            std::fs::write(self.0.join(name), text).unwrap();
        }

        fn commit(&self) -> String {
            git(&self.0, &["add", "-A"]);
            git(&self.0, &["commit", "-q", "-m", "c"]);
            git(&self.0, &["rev-parse", "HEAD"])
        }

        fn read(&self, base: &str) -> Vec<File> {
            read(&self.0.display().to_string(), base).unwrap()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn row(kind: Kind, old: Option<u32>, new: Option<u32>, text: &str) -> Row {
        Row {
            kind,
            old,
            new,
            text: text.into(),
        }
    }

    #[test]
    fn the_copy_is_compared_with_its_base_committed_or_not() {
        let r = Repo::new();
        r.write(".gitignore", "ignored\n");
        r.write("edited", "a\nb\nc\n");
        r.write("gone", "x\n");
        r.write("logo", [0u8, 1, 2]);
        let base = r.commit();
        assert_eq!(r.read(&base), vec![]);
        // One change committed, the others not.
        r.write("edited", "a\nB\nc\nd");
        r.commit();
        std::fs::remove_file(r.0.join("gone")).unwrap();
        r.write("logo", [0u8, 9]);
        r.write("été neuf.rs", "un\ndeux\n");
        r.write("ignored", "i\n");
        let files = r.read(&base);
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["edited", "gone", "logo", "été neuf.rs"]);
        let [edited, gone, logo, new] = &files[..] else {
            panic!()
        };
        assert_eq!(
            (edited.state, edited.counts),
            (State::Changed, Some((2, 1)))
        );
        assert_eq!(
            edited.rows[1..],
            [
                row(Kind::Same, Some(1), Some(1), "a"),
                row(Kind::Removed, Some(2), None, "b"),
                row(Kind::Added, None, Some(2), "B"),
                row(Kind::Same, Some(3), Some(3), "c"),
                row(Kind::Added, None, Some(4), "d"),
                row(Kind::NoNewline, None, None, ""),
            ]
        );
        assert_eq!((gone.state, gone.counts), (State::Deleted, Some((0, 1))));
        assert_eq!((logo.note, logo.counts), (Some(Note::Binary), None));
        assert!(logo.rows.is_empty());
        // Not tracked yet, and there all the same.
        assert_eq!((new.state, new.counts), (State::New, Some((2, 0))));
        assert_eq!(new.rows[2], row(Kind::Added, None, Some(2), "deux"));
    }

    #[test]
    fn a_line_that_looks_like_a_header_stays_a_line() {
        let r = Repo::new();
        r.write("a", "-- x\nkept\n");
        r.write("b", "1\n");
        let base = r.commit();
        r.write("a", "++ y\ndiff --git a/z b/z\n@@ -1 +1 @@\nkept\n");
        r.write("b", "2\n");
        let files = r.read(&base);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].counts, Some((3, 1)));
        let texts: Vec<&str> = files[0].rows[1..].iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            ["-- x", "++ y", "diff --git a/z b/z", "@@ -1 +1 @@", "kept"]
        );
        assert_eq!(files[1].rows.len(), 3);
    }

    #[test]
    fn long_files_and_lines_are_cut() {
        let r = Repo::new();
        r.write("a", "a\n");
        let base = r.commit();
        r.write("a", "x\n".repeat(ROWS_MAX + 10));
        r.write("b", "y\n".repeat(ROWS_MAX + 10));
        r.write("big", vec![b'z'; NEW_FILE_MAX as usize + 1]);
        r.write("long", "l".repeat(LINE_MAX * 2));
        let files = r.read(&base);
        for f in &files[..2] {
            assert_eq!((f.rows.len(), f.note), (ROWS_MAX, Some(Note::Cut)));
            // Counted in full all the same.
            assert_eq!(f.counts.unwrap().0 as usize, ROWS_MAX + 10);
        }
        assert_eq!((files[2].note, files[2].counts), (Some(Note::TooBig), None));
        assert_eq!(files[3].rows[1].text.chars().count(), LINE_MAX + 1);
        assert_eq!(files[3].widest, LINE_MAX + 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_new_link_is_never_followed() {
        let r = Repo::new();
        r.write("a", "a\n");
        let base = r.commit();
        let secret = std::env::temp_dir().join(format!(
            "orch-changes-secret-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&secret, "hidden words\n").unwrap();
        std::os::unix::fs::symlink(&secret, r.0.join("link")).unwrap();
        let files = r.read(&base);
        std::fs::remove_file(&secret).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rows[1].text, secret.display().to_string());
        assert!(
            files[0]
                .rows
                .iter()
                .all(|r| !r.text.contains("hidden words"))
        );
    }

    #[test]
    fn characters_that_hide_code_are_written_out() {
        assert_eq!(shown("\tif a {\r"), "    if a {");
        assert_eq!(
            shown("a\u{202E}b\u{200B}\u{1b}[0m"),
            "a<U+202E>b<U+200B><U+001B>[0m"
        );
        assert_eq!(shown("Éàœ « 12 »"), "Éàœ « 12 »");
    }

    #[test]
    fn a_base_that_is_no_commit_is_refused() {
        let r = Repo::new();
        r.write("a", "a\n");
        r.commit();
        let at = r.0.display().to_string();
        for bad in [
            "",
            "HEAD",
            "--output=x",
            "0000000000000000000000000000000000000000",
        ] {
            assert!(read(&at, bad).is_err(), "{bad}");
        }
        assert!(!r.0.join("x").exists());
    }

    #[test]
    fn an_answer_that_does_not_match_is_an_error() {
        assert!(parse("1\t0\ta\0").is_err());
        assert!(parse("1\t0\ta\x001\t0\tb\0\0diff --git a/a b/a\n@@ -0,0 +1 @@\n+x\n").is_err());
        assert_eq!(hunk("@@ -3,7 +4 @@ fn a()"), Some(((3, 7), (4, 1))));
        assert_eq!(hunk("@@ rien @@"), None);
    }
}
