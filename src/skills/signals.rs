//! What a project is made of, to recommend skills that suit it: its languages, whether it is
//! in Git, has tests and a web interface, and the template it was made from.
//!
//! Only looks at the names and sizes of the files of the project's folder, and at the dependencies of
//! its `package.json`: nothing is run, nothing leaves the computer. The walk is bounded, but
//! still too long for a frame: call `detect` from a thread.

use crate::templates::Template;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Language {
    Rust,
    /// TypeScript too: the same skills suit both.
    JavaScript,
    Python,
    Go,
    Swift,
    Java,
    Kotlin,
    /// C++ too.
    C,
    CSharp,
    Ruby,
    Php,
    Dart,
    Elixir,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signals {
    /// The most used first.
    pub languages: Vec<Language>,
    /// In a Git repository.
    pub git: bool,
    /// Has tests: a test command Orchestra knows (`verify::detected_tests`; any Cargo project
    /// has one), or files named as tests are.
    pub tests: bool,
    /// Has an interface shown in a browser (or a web view).
    pub web: bool,
    /// The template the project was made from (`Project::template`).
    pub template: Option<Template>,
}

/// How many levels of folders are looked at, the project's own being the first.
const DEPTH: usize = 5;
/// At most this many files and folders; those closest to the project's folder come first.
const MAX_ENTRIES: usize = 5_000;
/// A language counts from this many files…
const MIN_FILES: usize = 3;
/// …and this share of the code's size (%), so that small helper scripts don't, however many.
const MIN_SHARE: u64 = 10;

/// Folders of dependencies, of built files and of test data: not the project's own code.
const SKIPPED: &[&str] = &[
    "node_modules",
    "bower_components",
    "target",
    "vendor",
    "third_party",
    "venv",
    "__pycache__",
    "site-packages",
    "Pods",
    "DerivedData",
    "dist",
    "build",
    "out",
    "coverage",
    "fixtures",
    "testdata",
];

/// The npm packages that make a web interface.
const WEB_PACKAGES: &[&str] = &[
    "react-dom",
    "preact",
    "vue",
    "svelte",
    "solid-js",
    "lit",
    "@angular/core",
    "next",
    "nuxt",
    "astro",
];

/// The signals of the project in `folder` (`~` allowed), made from `template`.
pub fn detect(folder: &str, template: Option<Template>) -> Signals {
    let mut s = Signals {
        template,
        ..Signals::default()
    };
    if folder.trim().is_empty() {
        return s;
    }
    let dir = crate::project::normalize_folder(folder);
    let home = dirs::home_dir();
    // The home folder or one above it holds everything but a project, and so does the root of
    // any drive (on Windows the home folder may be on another one).
    if !dir.is_dir() || dir.parent().is_none() || home.as_ref().is_some_and(|h| h.starts_with(&dir))
    {
        return s;
    }
    s.git = crate::project::in_git_repo(&dir, home.as_deref());
    let found = walk(&dir);
    s.languages = found.languages();
    s.tests = found.tests || crate::verify::detected_tests(folder);
    s.web = found.web || (found.html && found.css);
    s
}

/// What the files of a folder say.
#[derive(Default)]
struct Found {
    /// Source files by language: how many, and their size together (bytes).
    files: BTreeMap<Language, (usize, u64)>,
    /// The languages whose build file is in the folder or one level down.
    manifests: BTreeSet<Language>,
    tests: bool,
    /// A component of a web framework, or a dependency on one.
    web: bool,
    html: bool,
    css: bool,
}

impl Found {
    fn languages(&self) -> Vec<Language> {
        let total: u64 = self.files.values().map(|(_, size)| size).sum();
        let mut v: Vec<Language> = self.manifests.iter().copied().collect();
        for (l, (n, size)) in &self.files {
            if *n >= MIN_FILES && size * 100 >= total * MIN_SHARE && !v.contains(l) {
                v.push(*l);
            }
        }
        v.sort_by_key(|l| std::cmp::Reverse(self.files.get(l).map_or(0, |(_, size)| *size)));
        v
    }
}

/// Reads the names under `dir`, level by level. Links aren't followed.
fn walk(dir: &Path) -> Found {
    let mut found = Found::default();
    let mut seen = 0;
    let mut dirs = VecDeque::from([(dir.to_path_buf(), 0)]);
    while let Some((dir, level)) = dirs.pop_front() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return found;
            }
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if level + 1 < DEPTH && !name.starts_with('.') && !SKIPPED.contains(&name.as_str())
                {
                    dirs.push_back((e.path(), level + 1));
                }
            } else if kind.is_file() {
                if level <= 1
                    && let Some(l) = manifest(&name)
                {
                    found.manifests.insert(l);
                }
                if name == "package.json" {
                    found.web |= needs_web_package(&e.path());
                }
                file(&name, e.metadata().map_or(0, |m| m.len()), &mut found);
            }
        }
    }
    found
}

/// Takes one file into account, by its name and its size.
fn file(name: &str, size: u64, found: &mut Found) {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return;
    };
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => found.html = true,
        "css" | "scss" | "sass" | "less" => found.css = true,
        "jsx" | "tsx" | "vue" | "svelte" | "astro" => found.web = true,
        _ => {}
    }
    if let Some(l) = language(&ext) {
        let of = found.files.entry(l).or_default();
        of.0 += 1;
        of.1 += size;
        found.tests |= is_test(stem);
    }
}

fn language(ext: &str) -> Option<Language> {
    Some(match ext {
        "rs" => Language::Rust,
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" | "vue" | "svelte"
        | "astro" => Language::JavaScript,
        "py" => Language::Python,
        "go" => Language::Go,
        "swift" => Language::Swift,
        "java" => Language::Java,
        "kt" | "kts" => Language::Kotlin,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" => Language::C,
        "cs" => Language::CSharp,
        "rb" => Language::Ruby,
        "php" => Language::Php,
        "dart" => Language::Dart,
        "ex" | "exs" => Language::Elixir,
        _ => return None,
    })
}

/// The language a build file is for. Not `build.gradle` (Java or Kotlin) nor `Makefile`: the
/// source files tell.
fn manifest(name: &str) -> Option<Language> {
    Some(match name {
        "Cargo.toml" => Language::Rust,
        "package.json" | "tsconfig.json" | "deno.json" => Language::JavaScript,
        "pyproject.toml" | "requirements.txt" | "setup.py" => Language::Python,
        "go.mod" => Language::Go,
        "Package.swift" => Language::Swift,
        "pom.xml" => Language::Java,
        "CMakeLists.txt" => Language::C,
        "Gemfile" => Language::Ruby,
        "composer.json" => Language::Php,
        "pubspec.yaml" => Language::Dart,
        "mix.exs" => Language::Elixir,
        _ => return None,
    })
}

/// Whether a source file's name, without its extension, is one the test tools look for:
/// `test_x.py`, `x_test.go`, `x.spec.ts`, `XTests.swift`…
fn is_test(stem: &str) -> bool {
    stem.starts_with("test_")
        || ["_test", "_spec", ".test", ".spec", "Test", "Tests", "Spec"]
            .iter()
            .any(|end| stem.len() > end.len() && stem.ends_with(end))
}

fn needs_web_package(path: &Path) -> bool {
    let Some(json) = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return false;
    };
    ["dependencies", "devDependencies"].iter().any(|k| {
        json[*k]
            .as_object()
            .is_some_and(|o| WEB_PACKAGES.iter().any(|p| o.contains_key(*p)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The signals of a folder holding these files (path, content).
    fn of(files: &[(&str, &str)]) -> Signals {
        let dir = std::env::temp_dir().join(format!(
            "orchestra-signals-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for (path, text) in files {
            let f = dir.join(path);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        let s = detect(&dir.display().to_string(), None);
        let _ = std::fs::remove_dir_all(&dir);
        s
    }

    #[test]
    fn languages_come_from_build_files_and_sources_most_used_first() {
        let s = of(&[
            ("api/go.mod", ""),
            ("api/main.go", "package main"),
            ("web/a.ts", "export const a = 1;"),
            ("web/b.ts", "export const b = 2;"),
            ("web/c.js", "export const c = 3;"),
            // Two files and no build file: a helper, not a language of the project.
            ("tools/x.py", ""),
            ("tools/y.py", ""),
            // Not the project's own code.
            ("node_modules/m/Gemfile", ""),
            ("vendor/a.rb", ""),
            ("vendor/b.rb", ""),
            ("vendor/c.rb", ""),
        ]);
        assert_eq!(s.languages, [Language::JavaScript, Language::Go]);
        assert!(!s.git && !s.web);
    }

    #[test]
    fn small_scripts_in_a_large_project_are_not_a_language() {
        let code = "fn main() {}\n".repeat(100);
        let mut files = vec![("a.rs", code.as_str()), ("b.rs", &code), ("c.rs", &code)];
        files.extend(["1.py", "2.py", "3.py", "4.py"].map(|p| (p, "print(1)\n")));
        assert_eq!(of(&files).languages, [Language::Rust]);
    }

    /// On a real project: this one.
    #[test]
    fn orchestra_is_a_rust_project_without_a_web_interface() {
        let s = detect(env!("CARGO_MANIFEST_DIR"), None);
        assert_eq!(s.languages, [Language::Rust]);
        assert!(s.tests && !s.web);
    }

    #[test]
    fn git_is_seen_from_the_repository() {
        assert!(of(&[(".git/HEAD", "ref: refs/heads/main")]).git);
        assert!(!of(&[("notes.md", "")]).git);
    }

    #[test]
    fn tests_are_seen_from_the_command_or_the_names() {
        assert!(of(&[("Cargo.toml", "")]).tests, "cargo test");
        assert!(of(&[("Sources/App/App.swift", ""), ("Tests/AppTests.swift", "")]).tests);
        assert!(of(&[("src/a.spec.ts", "")]).tests);
        assert!(!of(&[("src/latest.ts", ""), ("src/contest.py", "")]).tests);
        // A document about tests isn't one.
        assert!(!of(&[("plan_test.md", "")]).tests);
    }

    #[test]
    fn a_web_interface_is_seen_from_its_pages_or_its_framework() {
        assert!(of(&[("index.html", ""), ("style.css", "")]).web);
        assert!(of(&[("src/App.tsx", "")]).web);
        assert!(of(&[("app/package.json", r#"{"dependencies":{"vue":"3"}}"#)]).web);
        // A page alone may be a report; a package.json may only bring tools.
        assert!(!of(&[("report.html", "")]).web);
        assert!(!of(&[("package.json", r#"{"devDependencies":{"jest":"1"}}"#)]).web);
        assert!(!of(&[("package.json", "not json")]).web);
    }

    #[test]
    fn without_a_usable_folder_only_the_template_is_known() {
        let only = Signals {
            template: Some(Template::Student),
            ..Signals::default()
        };
        let home = dirs::home_dir().unwrap().display().to_string();
        for folder in ["", "  ", "/nowhere/at/all", "~", home.as_str(), "/"] {
            assert_eq!(detect(folder, Some(Template::Student)), only, "{folder:?}");
        }
    }
}
