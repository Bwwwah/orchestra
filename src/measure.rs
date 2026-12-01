//! « Relecture du code », measured without AI: how long each source file of a project is,
//! and each of its functions, what is copied (`duplicates`) and the dependencies it
//! doesn't seem to use (`deps`). All is found from the text alone, comments and strings
//! blanked out, so it is an estimate: unusual syntax (macros, JSX holding a lone
//! quote…) may hide a function or stretch one. The warnings of the language's linter
//! (`lint`) are collected apart, since that runs programs. A large project is also cut
//! into modules (`parts`), to be reviewed one at a time.

mod deps;
mod duplicates;
/// A rough cost, in tokens, of an AI review.
pub mod estimate;
/// The linter's warnings: unlike the rest, it runs programs, on request only.
pub mod lint;
mod parts;
/// Ranking of the AI's simplifications by gain and risk.
pub mod rank;
/// The read-only AI session that starts from the measures.
pub mod session;

pub use deps::Dependencies;
pub use duplicates::{COPY_LINES, Duplicate};
pub use parts::{LARGE_PROJECT, Part};

use crate::LockOrRecover;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// A file longer than this, or a function longer than that, is counted as long.
pub const LONG_FILE: usize = 500;
pub const LONG_FUNCTION: usize = 60;

/// Past these, a file is left out (generated, most of the time) or the rest isn't read.
const MAX_BYTES: u64 = 1_000_000;
const MAX_FILES: usize = 5_000;
/// A line this long means a minified or generated file.
const MAX_LINE: usize = 2_000;

/// Folders of code that isn't the project's own.
const FOREIGN: &[&str] = &[
    "node_modules",
    "vendor",
    "target",
    "dist",
    "build",
    "third_party",
    "venv",
    "__pycache__",
    "Pods",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lang {
    Rust,
    JavaScript,
    Go,
    Swift,
    Kotlin,
    /// C, C++, Objective-C, Java, C#, Dart: a function is a name, its parameters, a body.
    CLike,
    Php,
    Python,
    Ruby,
}

fn language(path: &str) -> Option<Lang> {
    let (_, ext) = path.rsplit_once('.')?;
    Some(match ext.to_ascii_lowercase().as_str() {
        "rs" => Lang::Rust,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte" => {
            Lang::JavaScript
        }
        "go" => Lang::Go,
        "swift" => Lang::Swift,
        "kt" | "kts" => Lang::Kotlin,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "m" | "mm" | "java" | "cs" | "dart" => {
            Lang::CLike
        }
        "php" => Lang::Php,
        "py" => Lang::Python,
        "rb" => Lang::Ruby,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// Relative to the project's folder, with `/`.
    pub path: String,
    pub lines: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub path: String,
    pub name: String,
    /// Where it starts, from 1.
    pub line: usize,
    pub lines: usize,
}

/// What was measured, the longest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    pub files: Vec<File>,
    pub functions: Vec<Function>,
    /// Blocks of code found in several places, the most lines to spare first.
    pub duplicates: Vec<Duplicate>,
    pub dependencies: Dependencies,
    /// The modules to review one at a time, the biggest first; none unless the code is
    /// longer than `LARGE_PROJECT` lines.
    pub parts: Vec<Part>,
    /// Source files left out: too big, minified, or past `MAX_FILES`.
    pub left_out: usize,
}

impl Measures {
    pub fn lines(&self) -> usize {
        self.files.iter().map(|f| f.lines).sum()
    }

    pub fn long_files(&self) -> usize {
        self.files.iter().filter(|f| f.lines > LONG_FILE).count()
    }

    pub fn long_functions(&self) -> usize {
        let long = |f: &&Function| f.lines > LONG_FUNCTION;
        self.functions.iter().filter(long).count()
    }

    /// The lines that would go if every copied block were kept once.
    pub fn copied_lines(&self) -> usize {
        self.duplicates.iter().map(Duplicate::extra_lines).sum()
    }
}

/// Measure the source files of the project in `dir`: those git knows about, else those
/// found by walking the folder.
pub fn measure(dir: &Path) -> Measures {
    let mut paths = crate::git::files(dir).unwrap_or_else(|_| walk(dir));
    paths.sort();
    // A file in conflict is listed once per version.
    paths.dedup();
    let mut m = Measures {
        dependencies: deps::unused(dir, &paths),
        ..Measures::default()
    };
    let mut copies = duplicates::Finder::default();
    for path in paths {
        let Some(lang) = language(&path) else {
            continue;
        };
        if path.split('/').any(|part| FOREIGN.contains(&part)) {
            continue;
        }
        let full = dir.join(&path);
        // A link is left alone: it may lead out of the project.
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta.len() > MAX_BYTES || m.files.len() >= MAX_FILES {
            m.left_out += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        if text.lines().any(|l| l.len() > MAX_LINE) {
            m.left_out += 1;
            continue;
        }
        let code = blank(&text, lang);
        copies.add(&path, &text, &code);
        for (name, line, lines) in functions(&code, lang) {
            m.functions.push(Function {
                path: path.clone(),
                name,
                line,
                lines,
            });
        }
        let lines = text.lines().count();
        m.files.push(File { path, lines });
    }
    // Stable: equal lengths stay in the order of the paths.
    m.files.sort_by_key(|f| std::cmp::Reverse(f.lines));
    m.functions.sort_by_key(|f| std::cmp::Reverse(f.lines));
    m.duplicates = copies.found();
    m.parts = parts::cut(&m.files, LARGE_PROJECT);
    m
}

/// The files of a folder that isn't a repository, hidden and foreign folders aside.
fn walk(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    // A home folder given by mistake must not be read whole.
    let mut seen = 0;
    while let Some((folder, prefix)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 10 * MAX_FILES {
                return found;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !name.starts_with('.') && !FOREIGN.contains(&name.as_str()) {
                    todo.push((entry.path(), format!("{prefix}{name}/")));
                }
            } else if kind.is_file() {
                found.push(format!("{prefix}{name}"));
            }
        }
    }
    found
}

/// `(name, first line, number of lines)` of each function with a body.
/// `code` has its comments and strings blanked out.
fn functions(code: &[u8], lang: Lang) -> Vec<(String, usize, usize)> {
    match lang {
        Lang::Python | Lang::Ruby => indented(code, lang),
        _ => braced(code, lang),
    }
}

fn is_word(c: u8) -> bool {
    c == b'_' || c == b'$' || c.is_ascii_alphanumeric() || !c.is_ascii()
}

/// The code with its comments and the insides of its strings turned into spaces, line
/// breaks kept: what is left can be searched for braces and keywords.
fn blank(text: &str, lang: Lang) -> Vec<u8> {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let hash = matches!(lang, Lang::Python | Lang::Ruby | Lang::Php);
    let slashes = !matches!(lang, Lang::Python | Lang::Ruby);
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        // `(start, end)` of what to blank.
        let found = if slashes && rest.starts_with(b"//") {
            Some((i, line_end(src, i)))
        } else if slashes && rest.starts_with(b"/*") {
            Some((i, after(src, i + 2, b"*/")))
        } else if hash && rest[0] == b'#' && !rest.starts_with(b"#[") {
            Some((i, line_end(src, i)))
        } else if lang == Lang::Rust && rest[0] == b'r' && raw_string(src, i).is_some() {
            raw_string(src, i)
        } else if rest.starts_with(b"\"\"\"")
            && matches!(
                lang,
                Lang::Python | Lang::Swift | Lang::Kotlin | Lang::CLike
            )
        {
            Some((i + 1, after(src, i + 3, b"\"\"\"").saturating_sub(1)))
        } else if lang == Lang::Python && rest.starts_with(b"'''") {
            Some((i + 1, after(src, i + 3, b"'''").saturating_sub(1)))
        } else if rest[0] == b'"' {
            // A Rust string may hold line breaks.
            Some((i + 1, closing(src, i + 1, b'"', lang == Lang::Rust)))
        } else if rest[0] == b'`' && matches!(lang, Lang::JavaScript | Lang::Go) {
            Some((i + 1, closing(src, i + 1, b'`', true)))
        } else if rest[0] == b'\'' {
            // In Rust a quote also starts a lifetime or a label.
            let lifetime = lang == Lang::Rust && !char_literal(src, i);
            (!lifetime).then(|| (i + 1, closing(src, i + 1, b'\'', false)))
        } else if lang == Lang::JavaScript && rest[0] == b'/' && starts_regex(&out[..i]) {
            Some((i + 1, closing(src, i + 1, b'/', false)))
        } else {
            None
        };
        let Some((from, to)) = found else {
            i += 1;
            continue;
        };
        let to = to.clamp(from, src.len());
        for c in &mut out[from..to] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
        // A string's closing quote stays and must not open another one.
        let quoted = from > i && to < src.len() && src[to] != b'\n';
        i = if quoted { to + 1 } else { to.max(i + 1) };
        // The rest of a closing triple quote.
        if quoted && (src[to..].starts_with(b"\"\"\"") || src[to..].starts_with(b"'''")) {
            i = to + 3;
        }
    }
    out
}

fn line_end(src: &[u8], from: usize) -> usize {
    let found = src[from..].iter().position(|&c| c == b'\n');
    found.map_or(src.len(), |n| from + n)
}

/// Just past the next `end`, or the end of the text.
fn after(src: &[u8], from: usize, end: &[u8]) -> usize {
    let found = src
        .get(from..)
        .and_then(|s| s.windows(end.len()).position(|w| w == end));
    found.map_or(src.len(), |n| from + n + end.len())
}

/// Where the string opened before `from` closes. Unless it may hold line breaks, it stops
/// at the end of its line.
fn closing(src: &[u8], from: usize, quote: u8, multiline: bool) -> usize {
    let mut i = from;
    while i < src.len() {
        match src[i] {
            b'\\' => i += 1,
            c if c == quote => return i,
            b'\n' if !multiline => return i,
            _ => {}
        }
        i += 1;
    }
    src.len()
}

/// The inside of a Rust raw string starting at `i` (`r"…"`, `r#"…"#`).
fn raw_string(src: &[u8], i: usize) -> Option<(usize, usize)> {
    // Not the end of a name such as `bar"`; `br"` is a raw string too.
    if i > 0 && is_word(src[i - 1]) && src[i - 1] != b'b' {
        return None;
    }
    let hashes = src[i + 1..].iter().take_while(|&&c| c == b'#').count();
    let open = i + 1 + hashes;
    if src.get(open) != Some(&b'"') {
        return None;
    }
    let mut end = vec![b'"'];
    end.resize(hashes + 1, b'#');
    let to = after(src, open + 1, &end).saturating_sub(end.len());
    Some((open + 1, to.max(open + 1)))
}

/// Whether the quote at `i` opens a Rust character (`'a'`, `'\n'`, `'é'`).
fn char_literal(src: &[u8], i: usize) -> bool {
    match src.get(i + 1) {
        Some(b'\\') => true,
        Some(&c) => {
            // The width of the UTF-8 character.
            let width = match c {
                0xf0.. => 4,
                0xe0.. => 3,
                0xc0.. => 2,
                _ => 1,
            };
            src.get(i + 1 + width) == Some(&b'\'')
        }
        None => false,
    }
}

/// Whether a `/` after this code opens a JavaScript regular expression, not a division.
fn starts_regex(before: &[u8]) -> bool {
    let end = before
        .iter()
        .rposition(|&c| c != b' ' && c != b'\t')
        .map_or(0, |n| n + 1);
    let before = &before[..end];
    // `<` is left out: `</div>` in JSX.
    before.last().is_none_or(|c| b"(,=:[!&|?{};\n".contains(c)) || before.ends_with(b"return")
}

/// Words that take parentheses and a block without naming a function.
const NOT_NAMES: &[&str] = &[
    "if",
    "for",
    "foreach",
    "while",
    "switch",
    "catch",
    "return",
    "else",
    "do",
    "sizeof",
    "using",
    "lock",
    "fixed",
    "synchronized",
    "when",
    "with",
    "function",
    "new",
    "await",
    "typeof",
    "decltype",
    "alignof",
    "static_assert",
    "defined",
    "and",
    "or",
    "not",
];

/// The word starting at `i`.
fn word_at(code: &[u8], i: usize) -> &[u8] {
    let n = code[i..].iter().take_while(|&&c| is_word(c)).count();
    &code[i..i + n]
}

fn skip_space(code: &[u8], mut i: usize) -> usize {
    while code.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// Where the bracket opened at `i` closes.
fn matching(code: &[u8], i: usize) -> Option<usize> {
    let (open, close) = match code[i] {
        b'(' => (b'(', b')'),
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        b'<' => (b'<', b'>'),
        _ => return None,
    };
    let mut depth = 0usize;
    for (n, &c) in code.iter().enumerate().skip(i) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(n);
            }
        }
    }
    None
}

/// From the end of a signature's name, the `{` that opens the body. None for a
/// declaration without one.
fn body(code: &[u8], mut i: usize, lang: Lang) -> Option<usize> {
    let mut depth = 0i32;
    while i < code.len() {
        match code[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b';' if depth == 0 => return None,
            // `fun double(x: Int) = x * 2`
            b'=' if depth == 0 && lang == Lang::Kotlin => return None,
            b'}' if depth == 0 => return None,
            b'{' if depth == 0 => {
                // Go writes types with braces: `func f() interface{} {`.
                let before = code[..i].trim_ascii_end();
                if lang == Lang::Go
                    && (before.ends_with(b"interface") || before.ends_with(b"struct"))
                {
                    i = matching(code, i)?;
                } else {
                    return Some(i);
                }
            }
            _ => {}
        }
        // A declaration without body in a language without `;`.
        if depth == 0 && matches!(lang, Lang::Kotlin | Lang::Swift | Lang::Go) && code[i] == b'\n' {
            let next = skip_space(code, i);
            let word = code.get(next).map(|_| word_at(code, next));
            if matches!(word, Some(b"fun" | b"func" | b"val" | b"var" | b"let")) {
                return None;
            }
        }
        i += 1;
    }
    None
}

/// After the parameters of a C-like or JavaScript name, the `{` of its body: only a return
/// type, qualifiers or a constructor's initialisers may stand in between.
fn body_after_parameters(code: &[u8], mut i: usize, lang: Lang) -> Option<usize> {
    let mut colon = false;
    loop {
        i = skip_space(code, i);
        match *code.get(i)? {
            b'{' => return Some(i),
            b':' => colon = true,
            // Parentheses belong to `throws`, `noexcept(…)` or an initialiser.
            b'(' => i = matching(code, i)?,
            b'[' => i = matching(code, i)?,
            b'<' => i = matching(code, i)?,
            b'=' if code.get(i + 1) == Some(&b'>') && lang == Lang::CLike => i += 1,
            b',' | b'.' | b'?' => {}
            b'&' | b'*' | b'-' | b'>' if lang == Lang::CLike => {}
            // A union or intersection in a TypeScript return type.
            b'|' | b'&' if colon => {}
            c if is_word(c) => {
                let word = word_at(code, i);
                // `@Foo(x) class Bar {`, and a JavaScript call followed by a statement.
                if matches!(
                    word,
                    b"class" | b"struct" | b"interface" | b"enum" | b"record"
                ) || (lang == Lang::JavaScript && !colon)
                {
                    return None;
                }
                i += word.len() - 1;
            }
            _ => return None,
        }
        i += 1;
    }
}

/// Functions of a language whose bodies are between braces.
fn braced(code: &[u8], lang: Lang) -> Vec<(String, usize, usize)> {
    let keyword: &[u8] = match lang {
        Lang::Rust => b"fn",
        Lang::Go | Lang::Swift => b"func",
        Lang::Kotlin => b"fun",
        Lang::Php | Lang::JavaScript => b"function",
        _ => b"",
    };
    let mut found = Vec::new();
    // Bodies already counted: `const f = function g() {}` is one function.
    let mut bodies = std::collections::HashSet::new();
    let mut line = 1;
    let mut counted = 0;
    let mut i = 0;
    while i < code.len() {
        if !is_word(code[i]) {
            i += 1;
            continue;
        }
        let word = word_at(code, i);
        let end = i + word.len();
        let function = if !keyword.is_empty() && word == keyword {
            keyword_function(code, end, lang)
        } else if lang == Lang::JavaScript {
            assigned_arrow(code, i, end).or_else(|| method(code, i, end, lang))
        } else if lang == Lang::CLike {
            method(code, i, end, lang)
        } else {
            None
        };
        if let Some((name, open)) = function
            && bodies.insert(open)
            && let Some(close) = matching(code, open)
        {
            line += newlines(&code[counted..i]);
            counted = i;
            found.push((name, line, 1 + newlines(&code[i..close])));
        }
        i = end;
    }
    found
}

fn newlines(code: &[u8]) -> usize {
    code.iter().filter(|&&c| c == b'\n').count()
}

fn text_of(word: &[u8]) -> String {
    String::from_utf8_lossy(word).into_owned()
}

/// `fn name…{`, `func (r *T) name…{`: the name and where the body opens.
fn keyword_function(code: &[u8], from: usize, lang: Lang) -> Option<(String, usize)> {
    let mut i = skip_space(code, from);
    // A Go method's receiver.
    if lang == Lang::Go && code.get(i) == Some(&b'(') {
        i = skip_space(code, matching(code, i)? + 1);
    }
    // A generator, or a Kotlin type parameter.
    if matches!(code.get(i), Some(b'*' | b'&')) {
        i = skip_space(code, i + 1);
    }
    if lang == Lang::Kotlin && code.get(i) == Some(&b'<') {
        i = skip_space(code, matching(code, i)? + 1);
    }
    // No name: a function type (`fn()`) or an anonymous function.
    if !code.get(i).is_some_and(|&c| is_word(c)) {
        return None;
    }
    let mut name = word_at(code, i);
    let mut end = i + name.len();
    // A Kotlin extension: `fun String.shout()`.
    while lang == Lang::Kotlin && code.get(end) == Some(&b'.') && end + 1 < code.len() {
        name = word_at(code, end + 1);
        end += 1 + name.len();
    }
    let open = body(code, end, lang)?;
    Some((text_of(name), open))
}

/// `name(…) {`: a method or a C-like function, told apart from a call by what is around.
fn method(code: &[u8], start: usize, end: usize, lang: Lang) -> Option<(String, usize)> {
    let name = text_of(&code[start..end]);
    if NOT_NAMES.contains(&name.as_str()) || code[start].is_ascii_digit() {
        return None;
    }
    let mut i = skip_space(code, end);
    if code.get(i) == Some(&b'<') {
        i = skip_space(code, matching(code, i)? + 1);
    }
    if code.get(i) != Some(&b'(') {
        return None;
    }
    let before = code[..start].trim_ascii_end();
    // A call, an annotation or a value being built.
    if matches!(before.last(), Some(b'.' | b'@' | b'=' | b'(' | b'!'))
        || [&b"new"[..], b"return", b"function", b"record", b"await"]
            .iter()
            .any(|w| before.ends_with(w))
    {
        return None;
    }
    let open = body_after_parameters(code, matching(code, i)? + 1, lang)?;
    Some((name, open))
}

/// `const name = (…) => {`, `name: async x => {` or `name = function () {`.
fn assigned_arrow(code: &[u8], start: usize, end: usize) -> Option<(String, usize)> {
    let name = text_of(&code[start..end]);
    if NOT_NAMES.contains(&name.as_str()) {
        return None;
    }
    let mut i = skip_space(code, end);
    match code.get(i)? {
        b'=' if !matches!(code.get(i + 1), Some(b'=' | b'>')) => i += 1,
        b':' => {
            // A property, or a TypeScript type before `=`: only the first is taken here.
            i += 1;
        }
        _ => return None,
    }
    i = skip_space(code, i);
    if code.get(i).is_some_and(|&c| is_word(c)) && word_at(code, i) == b"async" {
        i = skip_space(code, i + 5);
    }
    if code.get(i).is_some_and(|&c| is_word(c)) && word_at(code, i) == b"function" {
        let params = i + code[i..].iter().position(|&c| c == b'(')?;
        let open = body_after_parameters(code, matching(code, params)? + 1, Lang::JavaScript)?;
        return Some((name, open));
    }
    if code.get(i) == Some(&b'<') {
        i = skip_space(code, matching(code, i)? + 1);
    }
    i = match code.get(i)? {
        b'(' => matching(code, i)? + 1,
        &c if is_word(c) => i + word_at(code, i).len(),
        _ => return None,
    };
    // Up to the arrow: nothing, or a return type.
    i = skip_space(code, i);
    if code.get(i) == Some(&b':') {
        let line = &code[i..line_end(code, i)];
        i += line.windows(2).position(|w| w == b"=>")?;
    }
    if !code[i..].starts_with(b"=>") {
        return None;
    }
    let open = skip_space(code, i + 2);
    (code.get(open) == Some(&b'{')).then_some((name, open))
}

/// Python and Ruby: a function ends with the last line indented more than its `def`.
fn indented(code: &[u8], lang: Lang) -> Vec<(String, usize, usize)> {
    let code = String::from_utf8_lossy(code);
    let lines: Vec<&str> = code.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut found = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let trimmed = trimmed.strip_prefix("async ").unwrap_or(trimmed);
        let Some(rest) = trimmed.strip_prefix("def ") else {
            continue;
        };
        let name: String = rest
            .trim_start()
            .chars()
            .take_while(|&c| c.is_alphanumeric() || "_.?!".contains(c))
            .collect();
        // The signature may go over several lines, until its parentheses are closed.
        let mut depth = 0i32;
        let mut last = n;
        for (m, l) in lines.iter().enumerate().skip(n) {
            let opened = l.matches(['(', '[', '{']).count() as i32;
            depth += opened - l.matches([')', ']', '}']).count() as i32;
            last = m;
            if depth <= 0 {
                break;
            }
        }
        // Ruby's one-line `def name = value` has no body.
        if lang == Lang::Ruby && rest.contains(" = ") {
            found.push((name, n + 1, last - n + 1));
            continue;
        }
        for (m, l) in lines.iter().enumerate().skip(last + 1) {
            // Blank, or the quotes closing a string, which may sit at any indentation.
            let text = l.trim_start();
            if text.is_empty() || text.starts_with(['"', '\'']) {
                continue;
            }
            if indent(l) <= indent(line) {
                if lang == Lang::Ruby && l.trim() == "end" {
                    last = m;
                }
                break;
            }
            last = m;
        }
        found.push((name, n + 1, last - n + 1));
    }
    found
}

/// What the page knows of a folder's measures.
#[derive(Default)]
struct Known {
    measures: Option<Arc<Measures>>,
    /// When the measure under way or last done was started.
    started: Option<Instant>,
    running: bool,
}

/// The measures of a project's folder, taken on a thread and kept: asked at every frame
/// while they are shown, and taken again once older than a minute. None until the first
/// one is done. `done` is called from the thread, to draw the page again.
pub fn of_folder(folder: &str, done: impl FnOnce() + Send + 'static) -> Option<Arc<Measures>> {
    static SEEN: LazyLock<Mutex<std::collections::HashMap<String, Known>>> =
        LazyLock::new(Default::default);
    let folder = folder.trim().to_string();
    let mut seen = SEEN.lock_or_recover();
    let known = seen.entry(folder.clone()).or_default();
    let fresh = known
        .started
        .is_some_and(|at| at.elapsed() < Duration::from_secs(60));
    if !known.running && !fresh {
        known.running = true;
        known.started = Some(Instant::now());
        std::thread::spawn(move || {
            // A panic on an odd file must not leave the page waiting for ever.
            let dir = crate::project::normalize_folder(&folder);
            let measures = std::panic::catch_unwind(|| measure(&dir)).unwrap_or_default();
            if let Some(known) = SEEN.lock_or_recover().get_mut(&folder) {
                known.measures = Some(Arc::new(measures));
                known.running = false;
            }
            done();
        });
    }
    known.measures.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, lang: Lang) -> Vec<(String, usize, usize)> {
        functions(&blank(text, lang), lang)
    }

    fn of(name: &str, line: usize, lines: usize) -> (String, usize, usize) {
        (name.to_string(), line, lines)
    }

    #[test]
    fn rust_functions_survive_braces_in_strings_and_comments() {
        let code = r##"
struct S;
trait T { fn declared(&self) -> [u8; 3]; }
fn a<'x>(s: &'x str) -> char {
    // }
    /* } */
    let _ = "}\" {";
    let _ = r#"
    " }
    "#;
    ('}', '\'', s);
    '{'
}
impl S {
    pub(crate) fn b(f: fn(u8) -> u8) -> u8
    where
        u8: Copy,
    {
        f(1)
    }
}
"##;
        assert_eq!(found(code, Lang::Rust), [of("a", 4, 10), of("b", 15, 6)]);
    }

    #[test]
    fn javascript_functions_methods_and_named_arrows() {
        let code = r#"
function plain(a) {
  if (a) { return a.map((x) => { return x; }); }
  return /[{]+/.test(`}${a}`);
}
const arrow = async ({ a, b }) => {
  call(a);
};
class C {
  method(x: number): string | null {
    for (const y of x) {
      run(y)
    }
    return '}';
  }
}
export const typed = (n: number): number => {
  return n;
};
const one = (x) => x + 1;
const old = function () {
};
"#;
        assert_eq!(
            found(code, Lang::JavaScript),
            [
                of("plain", 2, 4),
                of("arrow", 6, 3),
                of("method", 10, 6),
                of("typed", 17, 3),
                of("old", 21, 2),
            ]
        );
    }

    #[test]
    fn c_like_go_swift_and_kotlin_functions() {
        let java = r#"
@SuppressWarnings("x")
public class A {
    public A(int a) : base(a) {
    }
    @Override
    public <T> List<T> get(final T t) throws IOException {
        while (ready()) {
            t.run();
        }
        return new Thing(t) {
        };
    }
    abstract void later(int x);
}
"#;
        assert_eq!(found(java, Lang::CLike), [of("A", 4, 2), of("get", 7, 7)]);
        let go = "func (s *S) Get() interface{} {\n\treturn `}`\n}\nvar f = func() {}\n";
        assert_eq!(found(go, Lang::Go), [of("Get", 1, 3)]);
        let kotlin = "fun String.shout() = uppercase()\nfun <T> run(t: T) {\n}\n";
        assert_eq!(found(kotlin, Lang::Kotlin), [of("run", 2, 2)]);
        let swift = "protocol P { \n func a()\n}\nfunc b() -> Int {\n  1\n}\n";
        assert_eq!(found(swift, Lang::Swift), [of("b", 4, 3)]);
    }

    #[test]
    fn python_and_ruby_functions_end_with_their_indentation() {
        let python = r#"
class A:
    def one(
        self,
    ) -> None:
        text = """
def not_a_function():
"""
        # a comment
        return text

    async def two(self):
        pass


print("def three():")
"#;
        assert_eq!(
            found(python, Lang::Python),
            [of("one", 3, 8), of("two", 12, 2)]
        );
        let ruby = "def a?(x)\n  if x\n  end\nend\ndef b = 1\n";
        assert_eq!(found(ruby, Lang::Ruby), [of("a?", 1, 4), of("b", 5, 1)]);
    }

    #[test]
    fn a_folder_is_measured_without_foreign_or_minified_code() {
        let dir = std::env::temp_dir().join(format!("orch-measure-{}", crate::model::new_id()));
        let write = |path: &str, text: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let long = format!("fn long() {{\n{}}}\n", "    x();\n".repeat(LONG_FILE));
        write("src/big.rs", &long);
        write("src/small.py", "def small():\n    pass\n");
        write("README.md", "# Not code\n");
        write("node_modules/dep/index.js", "function dep() {\n}\n");
        write("web/app.min.js", &"a();".repeat(MAX_LINE));
        let m = measure(&dir);
        let paths: Vec<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["src/big.rs", "src/small.py"]);
        assert_eq!(m.lines(), LONG_FILE + 4);
        assert_eq!(m.functions[0].name, "long");
        assert_eq!(m.functions[0].lines, LONG_FILE + 2);
        assert_eq!((m.long_files(), m.long_functions(), m.left_out), (1, 1, 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Odd or cut-off text is measured without a panic.
    #[test]
    fn broken_code_does_not_panic() {
        let odd = [
            "\"",
            "'",
            "r#\"",
            "/*",
            "//",
            "`",
            "\"\"\"",
            "fn",
            "fn a(",
            "fn a() {",
            "func (",
            "é'é",
            "def ",
            "def a(",
            "x = (",
            "const a = <",
            "a(b) :",
            "fun a.",
            "'\\",
            "/",
        ];
        let langs = [
            Lang::Rust,
            Lang::JavaScript,
            Lang::Go,
            Lang::Swift,
            Lang::Kotlin,
            Lang::CLike,
            Lang::Php,
            Lang::Python,
            Lang::Ruby,
        ];
        for text in odd {
            for lang in langs {
                found(text, lang);
                let mut copies = duplicates::Finder::default();
                copies.add("a", text, &blank(text, lang));
                copies.found();
            }
        }
    }

    /// This repository, to read what the measure says of real code:
    /// `cargo test -- measure:: --include-ignored --nocapture`
    #[test]
    #[ignore = "prints the measures of this repository"]
    fn this_repository() {
        let m = measure(Path::new(env!("CARGO_MANIFEST_DIR")));
        println!(
            "{} files, {} lines, {} functions, {} long files, {} long functions, {} left out",
            m.files.len(),
            m.lines(),
            m.functions.len(),
            m.long_files(),
            m.long_functions(),
            m.left_out
        );
        for f in m.files.iter().take(8) {
            println!("{:6} {}", f.lines, f.path);
        }
        for f in m.functions.iter().take(25) {
            println!("{:6} {}:{} {}", f.lines, f.path, f.line, f.name);
        }
        println!(
            "{} copied blocks, {} lines to spare",
            m.duplicates.len(),
            m.copied_lines()
        );
        for d in m.duplicates.iter().take(12) {
            let places: Vec<String> = d
                .places
                .iter()
                .map(|p| format!("{}:{}-{}", p.path, p.line, p.end))
                .collect();
            println!("{:6} {}", d.lines, places.join(" "));
        }
        println!("{:?}", m.dependencies);
        for p in &m.parts {
            println!(
                "{:6} '{}' direct={} slice={:?} files={}",
                p.lines,
                p.folder,
                p.direct,
                p.slice,
                p.files.len()
            );
        }
    }
}
