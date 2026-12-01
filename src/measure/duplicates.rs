//! Code written more than once: runs of identical lines, found without AI. Lines are
//! compared as written, indentation aside, so a copy with renamed variables isn't seen.

use std::collections::{BTreeMap, HashMap};

/// The shortest copy reported, in lines that count (blank lines, comments, lone brackets
/// and imports don't).
pub const COPY_LINES: usize = 8;

/// One of the copies of a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: String,
    /// First and last line, from 1.
    pub line: usize,
    pub end: usize,
}

/// A block of code found in several places.
#[derive(Clone, Debug, PartialEq)]
pub struct Duplicate {
    /// Its length, in lines that count.
    pub lines: usize,
    /// Two or more, in the order the files were read.
    pub places: Vec<Place>,
}

impl Duplicate {
    /// The lines that would go if a single copy were kept.
    pub fn extra_lines(&self) -> usize {
        self.lines * (self.places.len() - 1)
    }
}

/// The lines of the files read so far, each distinct one known by a number.
#[derive(Default)]
pub struct Finder {
    numbers: HashMap<String, u32>,
    next: u32,
    lines: Vec<u32>,
    /// For each of `lines`, its file and its line there.
    places: Vec<(u32, u32)>,
    paths: Vec<String>,
}

impl Finder {
    /// `code` is `text` with its comments and strings blanked out.
    pub fn add(&mut self, path: &str, text: &str, code: &[u8]) {
        let file = self.paths.len() as u32;
        self.paths.push(path.to_string());
        let code = String::from_utf8_lossy(code);
        // Brackets still open in an import written over several lines.
        let mut importing = 0i32;
        for (n, (line, bare)) in text.lines().zip(code.lines()).enumerate() {
            let bare = bare.trim();
            if importing > 0 || is_import(bare) {
                importing = (importing + depth(bare)).max(0);
                continue;
            }
            // Blank, a comment, the inside of a string, or only punctuation.
            if !bare.chars().any(char::is_alphanumeric) {
                continue;
            }
            let next = &mut self.next;
            let number = *self
                .numbers
                .entry(line.trim().to_string())
                .or_insert_with(|| {
                    *next += 1;
                    *next
                });
            self.lines.push(number);
            self.places.push((file, n as u32 + 1));
        }
        // A number of its own, so that no copy goes from a file into the next.
        self.next += 1;
        self.lines.push(self.next);
        self.places.push((file, 0));
    }

    /// The blocks found more than once, those with the most lines to spare first.
    pub fn found(self) -> Vec<Duplicate> {
        let lines = &self.lines;
        // Where each run of `COPY_LINES` lines was first seen.
        let mut seen: HashMap<&[u32], usize> = HashMap::new();
        // `(first copy, length)` to where the other copies start.
        let mut blocks: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        let mut i = 0;
        while i + COPY_LINES <= lines.len() {
            let run = &lines[i..i + COPY_LINES];
            let first = *seen.entry(run).or_insert(i);
            // A run overlapping itself (the same line over and over) isn't a copy.
            if first + COPY_LINES > i {
                i += 1;
                continue;
            }
            let mut length = COPY_LINES;
            while i + length < lines.len()
                && first + length < i
                && lines[first + length] == lines[i + length]
            {
                length += 1;
            }
            blocks.entry((first, length)).or_default().push(i);
            i += length;
        }
        let place = |start: usize, length: usize| {
            let (file, line) = self.places[start];
            Place {
                path: self.paths[file as usize].clone(),
                line: line as usize,
                end: self.places[start + length - 1].1 as usize,
            }
        };
        let mut found: Vec<Duplicate> = blocks
            .into_iter()
            .map(|((first, length), others)| Duplicate {
                lines: length,
                places: std::iter::once(first)
                    .chain(others)
                    .map(|start| place(start, length))
                    .collect(),
            })
            .collect();
        // Stable: equal ones stay in the order they were written.
        found.sort_by_key(|d| std::cmp::Reverse(d.extra_lines()));
        found
    }
}

fn is_import(line: &str) -> bool {
    [
        "use ",
        "pub use ",
        "pub(crate) use ",
        "pub(super) use ",
        "import ",
        "export * from ",
        "export {",
        "#include",
        "#import",
        "using ",
        "require ",
        "require_relative ",
    ]
    .iter()
    .any(|start| line.starts_with(start))
        || (line.starts_with("from ") && line.contains(" import "))
}

/// How many more brackets a line opens than it closes.
fn depth(line: &str) -> i32 {
    let opened = line.matches(['(', '{']).count() as i32;
    opened - line.matches([')', '}']).count() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(files: &[(&str, &str)]) -> Vec<Duplicate> {
        let mut finder = Finder::default();
        for (path, text) in files {
            finder.add(path, text, text.as_bytes());
        }
        finder.found()
    }

    fn block(lines: usize) -> String {
        (0..lines).map(|n| format!("    step_{n}();\n")).collect()
    }

    fn place(path: &str, line: usize, end: usize) -> Place {
        Place {
            path: path.to_string(),
            line,
            end,
        }
    }

    #[test]
    fn a_block_copied_between_files_is_found_once_with_every_place() {
        let a = format!("fn a() {{\n{}}}\n", block(12));
        // Other indentation and blank lines don't hide a copy.
        let b = format!(
            "fn b() {{\n\n{}}}\n",
            block(12).replace("    ", "\t").replace('\n', "\n\n")
        );
        let c = format!("fn c() {{\n{}}}\n", block(12));
        let d = found(&[("a.rs", &a), ("b.rs", &b), ("c.rs", &c)]);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].lines, 12);
        assert_eq!(d[0].extra_lines(), 24);
        assert_eq!(
            d[0].places,
            [
                place("a.rs", 2, 13),
                place("b.rs", 3, 25),
                place("c.rs", 2, 13)
            ]
        );
    }

    #[test]
    fn a_copy_inside_one_file_is_found() {
        let text = format!("fn a() {{\n{0}}}\nfn b() {{\n{0}}}\n", block(9));
        let d = found(&[("a.rs", &text)]);
        assert_eq!(d[0].places, [place("a.rs", 2, 10), place("a.rs", 13, 21)]);
    }

    #[test]
    fn short_runs_imports_and_repeated_lines_are_not_copies() {
        let short = block(COPY_LINES - 1);
        assert!(found(&[("a.rs", &short), ("b.rs", &short)]).is_empty());
        let imports: String = (0..10).map(|n| format!("use a::b{n};\n")).collect();
        let long_import = format!("use a::{{\n{}}};\n", "    name,\n".repeat(10));
        let imports = imports + &long_import;
        assert!(found(&[("a.rs", &imports), ("b.rs", &imports)]).is_empty());
        // A short table of equal lines overlaps itself.
        assert!(found(&[("a.rs", &"    0,\n".repeat(COPY_LINES + 3))]).is_empty());
        // A long one is read in a moment, without a copy overlapping its source.
        for d in found(&[("a.rs", &"x();\n".repeat(20_000))]) {
            assert!(d.places[0].end < d.places[1].line, "{d:?}");
        }
    }
}
