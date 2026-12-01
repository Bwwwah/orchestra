//! Dependencies a project declares and never seems to use, found without AI for Cargo and
//! npm: no file of the package names them. A build tool or a plugin loaded by its name
//! alone may be listed by mistake, so each one is still to be checked.

use super::{FOREIGN, MAX_BYTES, MAX_FILES};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Unused {
    /// The manifest declaring it, relative to the project's folder.
    pub manifest: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dependencies {
    /// The manifests that were checked. None of a kind that is known: nothing can be said.
    pub checked: Vec<String>,
    pub unused: Vec<Unused>,
}

#[derive(Clone, Copy)]
enum Kind {
    Cargo,
    Npm,
}

impl Kind {
    fn manifest(self) -> &'static str {
        match self {
            Kind::Cargo => "Cargo.toml",
            Kind::Npm => "package.json",
        }
    }

    /// Whether a file of the package may name a dependency.
    fn reads(self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match self {
            Kind::Cargo => ext == "rs",
            // Sources, styles, pages and configuration files; not what only repeats the
            // manifest.
            Kind::Npm => {
                !matches!(
                    name,
                    "package.json" | "package-lock.json" | "npm-shrinkwrap.json" | "pnpm-lock.yaml"
                ) && (matches!(
                    ext.as_str(),
                    "js" | "jsx"
                        | "mjs"
                        | "cjs"
                        | "ts"
                        | "tsx"
                        | "mts"
                        | "cts"
                        | "vue"
                        | "svelte"
                        | "astro"
                        | "mdx"
                        | "html"
                        | "css"
                        | "scss"
                        | "sass"
                        | "less"
                        | "json"
                        | "yml"
                        | "yaml"
                ) || name.starts_with('.') && name.ends_with("rc"))
            }
        }
    }
}

/// `paths` are the files of the project in `dir`, relative to it, with `/`.
pub fn unused(dir: &Path, paths: &[String]) -> Dependencies {
    let mut found = Dependencies::default();
    let own: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .filter(|p| !p.split('/').any(|part| FOREIGN.contains(&part)))
        .collect();
    for kind in [Kind::Cargo, Kind::Npm] {
        // The folders holding a manifest of this kind, `""` or ending with `/`.
        let packages: Vec<&str> = own
            .iter()
            .filter_map(|p| p.strip_suffix(kind.manifest()))
            .filter(|folder| folder.is_empty() || folder.ends_with('/'))
            .collect();
        for &folder in &packages {
            let manifest = format!("{folder}{}", kind.manifest());
            let Some(text) = read(&dir.join(&manifest)) else {
                continue;
            };
            let (mut names, scripts, settings) = match kind {
                Kind::Cargo => (cargo_dependencies(&text), Vec::new(), String::new()),
                Kind::Npm => match npm_manifest(&text) {
                    Some(read) => read,
                    None => continue,
                },
            };
            // The package's files: those of a package inside it are that one's.
            let files: Vec<&str> = own
                .iter()
                .copied()
                .filter(|p| p.starts_with(folder) && kind.reads(p))
                .filter(|p| {
                    !packages
                        .iter()
                        .any(|inner| inner.len() > folder.len() && p.starts_with(inner))
                })
                .collect();
            // Read in part, every dependency left to find would look unused.
            if files.len() > MAX_FILES {
                continue;
            }
            names.retain(|name| match kind {
                Kind::Cargo => true,
                Kind::Npm => !scripts.contains(name) && !npm_names(&settings, name),
            });
            for file in files {
                if names.is_empty() {
                    break;
                }
                let Some(text) = read(&dir.join(file)) else {
                    continue;
                };
                match kind {
                    Kind::Cargo => {
                        let code = super::blank(&text, super::Lang::Rust);
                        let code = String::from_utf8_lossy(&code);
                        names.retain(|name| !rust_names(&text, &code, name));
                    }
                    Kind::Npm => names.retain(|name| !npm_names(&text, name)),
                }
            }
            found.unused.extend(names.into_iter().map(|name| Unused {
                manifest: manifest.clone(),
                name,
            }));
            found.checked.push(manifest);
        }
    }
    found
}

/// A file of the project; a link is left alone, as it may lead out of it.
fn read(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The names under which a `Cargo.toml` brings crates into the code. Those only listed
/// for the whole workspace are left to the packages that take them.
fn cargo_dependencies(text: &str) -> Vec<String> {
    let is_list = |part: &str| {
        matches!(
            part,
            "dependencies" | "dev-dependencies" | "build-dependencies"
        )
    };
    let mut names: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let name = name.trim().trim_matches(['"', '\'']).to_string();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    };
    let mut listing = false;
    // Brackets still open in a value written over several lines.
    let mut open = 0i32;
    for line in text.lines() {
        let code = super::blank(line, super::Lang::Python);
        let code = String::from_utf8_lossy(&code);
        let opened = code.matches(['[', '{']).count() as i32;
        let balance = opened - code.matches([']', '}']).count() as i32;
        let line = line.trim();
        if open > 0 {
            open += balance;
            continue;
        }
        if line.starts_with('[') {
            let header = line.split('#').next().unwrap_or(line);
            let header = header.trim().trim_matches(['[', ']']);
            let mut parts = header.rsplit('.');
            let last = parts.next().unwrap_or_default().trim();
            let before = parts.next().map(str::trim);
            let workspace = header.starts_with("workspace.");
            listing = !workspace && is_list(last);
            // `[dependencies.serde]`
            if !workspace && before.is_some_and(is_list) {
                add(last);
            }
            continue;
        }
        open = balance.max(0);
        if listing
            && !line.starts_with('#')
            && let Some((key, _)) = line.split_once('=')
        {
            // `serde.workspace = true`
            add(key.split('.').next().unwrap_or(key));
        }
    }
    names
}

/// Crates whose name in the code isn't the one of their package.
const RENAMED: &[(&str, &str)] = &[
    ("md-5", "md5"),
    ("rust-ini", "ini"),
    ("xml-rs", "xml"),
    ("new_debug_unreachable", "debug_unreachable"),
];

/// Whether Rust code names a crate: `name::…`, `use name`, `extern crate name`, or
/// `with = "name"` in an attribute. `code` is `text` without comments or strings.
fn rust_names(text: &str, code: &str, name: &str) -> bool {
    let name = RENAMED
        .iter()
        .find(|(package, _)| *package == name)
        .map_or_else(|| name.replace('-', "_"), |(_, used)| used.to_string());
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let used = code.match_indices(&name).any(|(at, _)| {
        let before = &code[..at];
        let after = &code[at + name.len()..];
        if before.ends_with(word) || after.starts_with(word) {
            return false;
        }
        let before = before.trim_end().trim_end_matches("::").trim_end();
        let keyword = |k: &str| {
            before
                .strip_suffix(k)
                .is_some_and(|rest| !rest.ends_with(word))
        };
        after.trim_start().starts_with("::") || keyword("use") || keyword("crate")
    });
    used || text.contains(&format!("with = \"{name}\""))
}

/// The dependencies of a `package.json`, the words of its scripts and the rest of it, where
/// a tool may be set up. None when it can't be read.
///
/// Development dependencies are left out: most are tools run or loaded without being
/// named. So are type declarations, which no code imports.
fn npm_manifest(text: &str) -> Option<(Vec<String>, Vec<String>, String)> {
    let mut json: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = json.as_object_mut()?;
    let names = object
        .get("dependencies")
        .and_then(|d| d.as_object())
        .map(|d| {
            d.keys()
                .filter(|name| !name.starts_with("@types/"))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let separator = |c: char| c.is_whitespace() || ";&|\"'=()".contains(c);
    let scripts = object
        .remove("scripts")
        .and_then(|s| s.as_object().cloned())
        .into_iter()
        .flatten()
        .filter_map(|(_, command)| command.as_str().map(str::to_string))
        .flat_map(|command| {
            command
                .split(separator)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    for list in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "peerDependenciesMeta",
        "optionalDependencies",
    ] {
        object.remove(list);
    }
    Some((names, scripts, json.to_string()))
}

/// Whether a text names a package: `"name"`, `'name/part'`, or `~name` in a style sheet.
fn npm_names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        match before {
            Some(quote @ ('"' | '\'' | '`')) => after == Some(quote) || after == Some('/'),
            Some('~') => true,
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(files: &[(&str, &str)]) -> Dependencies {
        let dir = std::env::temp_dir().join(format!("orch-deps-{}", crate::model::new_id()));
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let paths: Vec<String> = files.iter().map(|(p, _)| p.to_string()).collect();
        let found = unused(&dir, &paths);
        let _ = std::fs::remove_dir_all(dir);
        found
    }

    fn missing(manifest: &str, name: &str) -> Unused {
        Unused {
            manifest: manifest.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn cargo_lists_are_read_in_all_their_forms() {
        let manifest = r#"
[package]
name = "a"

[dependencies] # the main ones
serde = { version = "1", features = [
    "derive",
] }
"quoted" = "1"
taken.workspace = true

[dependencies.table]
version = "1"

[target.'cfg(windows)'.dependencies]
winreg = "0.10"

[dev-dependencies]
tempfile = "3"

[workspace.dependencies]
shared = "1"

[features]
default = []
"#;
        assert_eq!(
            cargo_dependencies(manifest),
            ["serde", "quoted", "taken", "table", "winreg", "tempfile"]
        );
    }

    #[test]
    fn a_crate_never_named_in_the_code_is_unused() {
        let manifest = "[dependencies]\nserde = \"1\"\nif-addrs = \"1\"\nmd-5 = \"1\"\n\
                        bytes = \"1\"\nurl = \"1\"\nghost = \"1\"\n";
        let code = "use serde;\nfn f(url: &str) { if_addrs::get(); md5::compute(url); }\n\
                    #[serde(with = \"bytes\")]\nstruct S;\n// ghost::gone()\n\
                    const T: &str = \"ghost::text\";\n";
        let d = of(&[("Cargo.toml", manifest), ("src/main.rs", code)]);
        assert_eq!(d.checked, ["Cargo.toml"]);
        assert_eq!(
            d.unused,
            [missing("Cargo.toml", "url"), missing("Cargo.toml", "ghost")]
        );
    }

    #[test]
    fn each_package_is_checked_against_its_own_files() {
        let inner = "[dependencies]\nlog = \"1\"\n";
        let d = of(&[
            ("Cargo.toml", "[dependencies]\nlog = \"1\"\n"),
            ("src/lib.rs", ""),
            ("inner/Cargo.toml", inner),
            ("inner/src/lib.rs", "fn f() { log::info!(\"\"); }\n"),
            ("vendor/x/Cargo.toml", inner),
        ]);
        assert_eq!(d.checked, ["Cargo.toml", "inner/Cargo.toml"]);
        assert_eq!(d.unused, [missing("Cargo.toml", "log")]);
    }

    #[test]
    fn npm_packages_are_found_in_code_styles_scripts_and_settings() {
        let manifest = r#"{
  "name": "web",
  "scripts": { "start": "serve dist && echo done" },
  "babel": { "presets": ["preset-x"] },
  "dependencies": {
    "react": "1", "@scope/kit": "1", "normalize.css": "1", "serve": "1",
    "preset-x": "1", "react-dom": "1", "left-pad": "1", "@types/node": "1"
  },
  "devDependencies": { "typescript": "5" }
}"#;
        let d = of(&[
            ("package.json", manifest),
            ("package-lock.json", "{\"left-pad\": {}}"),
            (
                "src/app.tsx",
                "import React from 'react';\nconst k = require(\"@scope/kit/sub\");\n\
                 // left-pad, one day\nimport dom from `react-dom/client`;\n",
            ),
            ("src/app.css", "@import '~normalize.css';\n"),
        ]);
        assert_eq!(d.checked, ["package.json"]);
        assert_eq!(d.unused, [missing("package.json", "left-pad")]);
    }

    #[test]
    fn a_project_without_a_known_manifest_checks_nothing() {
        let d = of(&[("go.mod", "module a\n"), ("broken/package.json", "{")]);
        assert_eq!(d, Dependencies::default());
    }
}
