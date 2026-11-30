//! The Crafting Apps (WordCraft, DeckCraft, GridCraft, PdfCraft…): free creative apps, each
//! with a command-line tool `<app>-cli` whose `mcp` command is an MCP server an AI can use to
//! write documents, slides, spreadsheets or PDFs.
//!
//! This part only finds which of those tools are on this computer. The tool is looked for:
//! - on the PATH of the person's shell (`sync::shell_path`), where its installer puts it;
//! - in the folders tools are usually unpacked to, even when they aren't on that PATH
//!   (`~/.local/bin`, `~/.cargo/bin`, Homebrew's, and Orchestra's own `craft/bin`);
//! - inside the app itself (`/Applications/WordCraft.app/Contents/MacOS/wordcraft-cli`), as
//!   Craft Anything ships its own.
//!
//! The app installed without its tool is noted too: the tool can then be offered.

// Read by the tests until the next steps (installing, settings, MCP config of the sessions).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// One Crafting App.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftApp {
    /// Its short name: the start of its tool's name and of its GitHub repository
    /// (`github.com/storytold/<id>`).
    pub id: &'static str,
    /// The name shown to the person, and of its `.app` on macOS.
    pub label: &'static str,
}

impl CraftApp {
    /// The name of its command-line tool, without `.exe`.
    pub fn cli_name(&self) -> String {
        format!("{}-cli", self.id)
    }
}

/// Every Crafting App whose tool has an MCP server, as listed by the apps themselves.
pub const APPS: [CraftApp; 14] = [
    CraftApp {
        id: "wordcraft",
        label: "WordCraft",
    },
    CraftApp {
        id: "deckcraft",
        label: "DeckCraft",
    },
    CraftApp {
        id: "gridcraft",
        label: "GridCraft",
    },
    CraftApp {
        id: "pdfcraft",
        label: "PdfCraft",
    },
    CraftApp {
        id: "designcraft",
        label: "DesignCraft",
    },
    CraftApp {
        id: "figcraft",
        label: "FigCraft",
    },
    CraftApp {
        id: "photocraft",
        label: "PhotoCraft",
    },
    CraftApp {
        id: "vectorcraft",
        label: "VectorCraft",
    },
    CraftApp {
        id: "filmcraft",
        label: "FilmCraft",
    },
    CraftApp {
        id: "lightcraft",
        label: "LightCraft",
    },
    CraftApp {
        id: "effectcraft",
        label: "EffectCraft",
    },
    CraftApp {
        id: "soundcraft",
        label: "SoundCraft",
    },
    CraftApp {
        id: "cadcraft",
        label: "CADCraft",
    },
    CraftApp {
        id: "texturecraft",
        label: "TextureCraft",
    },
];

/// The app of this short name.
pub fn app(id: &str) -> Option<CraftApp> {
    APPS.iter().copied().find(|a| a.id == id)
}

/// What is on this computer for one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub app: CraftApp,
    /// Its command-line tool, when found: the one Orchestra will start.
    pub cli: Option<PathBuf>,
    /// The app itself (its `.app` or its folder), when found.
    pub app_dir: Option<PathBuf>,
}

impl Found {
    /// The app is there but not its tool: worth offering to install it.
    pub fn cli_missing(&self) -> bool {
        self.cli.is_none() && self.app_dir.is_some()
    }
}

/// Where Orchestra itself unpacks the tools it installs.
pub fn own_bin_dir() -> PathBuf {
    crate::store::data_dir().join("craft").join("bin")
}

/// The folders tools are often unpacked to, looked at even when they aren't on the PATH.
fn bin_dirs(home: &Path, own: &Path) -> Vec<PathBuf> {
    let mut v = vec![
        own.to_path_buf(),
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join("bin"),
    ];
    if cfg!(windows) {
        if let Some(d) = dirs::data_local_dir() {
            v.push(d.join("Programs"));
        }
    } else {
        v.push(PathBuf::from("/opt/homebrew/bin"));
        v.push(PathBuf::from("/usr/local/bin"));
    }
    v
}

/// The folders apps are installed in.
fn app_roots(home: &Path) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![PathBuf::from("/Applications"), home.join("Applications")]
    } else if cfg!(windows) {
        let mut v = vec![];
        if let Some(d) = dirs::data_local_dir() {
            v.push(d.join("Programs"));
        }
        if let Some(p) = std::env::var_os("ProgramFiles") {
            v.push(PathBuf::from(p));
        }
        v
    } else {
        vec![PathBuf::from("/opt"), home.join(".local/opt")]
    }
}

/// The app's folder under one of `roots`: `WordCraft.app` on macOS, `WordCraft` or `wordcraft`
/// elsewhere.
fn app_dir_in(app: CraftApp, roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().find_map(|r| {
        [
            format!("{}.app", app.label),
            app.label.to_string(),
            app.id.to_string(),
        ]
        .into_iter()
        .map(|n| r.join(n))
        .find(|p| p.is_dir())
    })
}

/// Where a tool may sit inside its app's folder.
fn inside_app(dir: &Path) -> Vec<PathBuf> {
    vec![
        dir.join("Contents/MacOS"),
        dir.join("bin"),
        dir.to_path_buf(),
    ]
}

/// A program that can be run: a file, executable on Unix.
fn runnable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// The tool named `name` in one of `dirs` (with `.exe` on Windows).
fn in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ""]
    } else {
        &[""]
    };
    dirs.iter().find_map(|d| {
        exts.iter()
            .map(|e| d.join(format!("{name}{e}")))
            .find(|p| runnable(p))
    })
}

/// What is there for every app, looking at `path` (a PATH), then the folders `bins`, then
/// inside the apps found under `roots`.
pub fn detect_in(path: &str, bins: &[PathBuf], roots: &[PathBuf]) -> Vec<Found> {
    let on_path: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    APPS.iter()
        .map(|&app| {
            let name = app.cli_name();
            let app_dir = app_dir_in(app, roots);
            let cli = in_dirs(&name, &on_path)
                .or_else(|| in_dirs(&name, bins))
                .or_else(|| {
                    app_dir
                        .as_deref()
                        .and_then(|d| in_dirs(&name, &inside_app(d)))
                });
            Found { app, cli, app_dir }
        })
        .collect()
}

/// What is on this computer for every Crafting App.
pub fn detect() -> Vec<Found> {
    let home = dirs::home_dir().unwrap_or_default();
    detect_in(
        &crate::sync::shell_path(),
        &bin_dirs(&home, &own_bin_dir()),
        &app_roots(&home),
    )
}

/// Only the apps whose tool was found.
pub fn installed() -> Vec<Found> {
    detect().into_iter().filter(|f| f.cli.is_some()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchestra-craft-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn tool(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let p = dir.join(file);
        fs::write(&p, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }

    fn of<'a>(found: &'a [Found], id: &str) -> &'a Found {
        found.iter().find(|f| f.app.id == id).unwrap()
    }

    #[test]
    fn every_app_has_a_distinct_tool_name() {
        let mut names: Vec<String> = APPS.iter().map(CraftApp::cli_name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), APPS.len());
        assert_eq!(app("wordcraft").unwrap().cli_name(), "wordcraft-cli");
        assert!(app("craft-anything").is_none());
    }

    #[test]
    fn finds_tools_on_the_path_in_install_folders_and_inside_apps() {
        let t = tmp("places");
        let path_dir = t.join("path");
        let bins = t.join("bins");
        let apps = t.join("Applications");
        let on_path = tool(&path_dir, "wordcraft-cli");
        let unpacked = tool(&bins, "deckcraft-cli");
        let bundled = tool(&apps.join("GridCraft.app/Contents/MacOS"), "gridcraft-cli");
        // The app alone, without its tool.
        fs::create_dir_all(apps.join("PdfCraft.app/Contents/MacOS")).unwrap();

        let path = std::env::join_paths([&path_dir]).unwrap();
        let found = detect_in(&path.to_string_lossy(), &[bins], &[apps.clone()]);
        assert_eq!(found.len(), APPS.len());
        assert_eq!(of(&found, "wordcraft").cli.as_ref(), Some(&on_path));
        assert_eq!(of(&found, "deckcraft").cli.as_ref(), Some(&unpacked));
        assert_eq!(of(&found, "gridcraft").cli.as_ref(), Some(&bundled));
        let pdf = of(&found, "pdfcraft");
        assert_eq!(pdf.cli, None);
        assert_eq!(pdf.app_dir.as_ref(), Some(&apps.join("PdfCraft.app")));
        assert!(pdf.cli_missing());
        let cad = of(&found, "cadcraft");
        assert!(cad.cli.is_none() && cad.app_dir.is_none() && !cad.cli_missing());
    }

    #[test]
    fn the_path_wins_over_other_folders() {
        let t = tmp("order");
        let first = tool(&t.join("path"), "wordcraft-cli");
        tool(&t.join("bins"), "wordcraft-cli");
        let path = std::env::join_paths([t.join("path")]).unwrap();
        let found = detect_in(&path.to_string_lossy(), &[t.join("bins")], &[]);
        assert_eq!(of(&found, "wordcraft").cli.as_ref(), Some(&first));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_run_is_not_a_tool() {
        let t = tmp("runnable");
        let p = tool(&t.join("bins"), "gridcraft-cli");
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        // A folder of that name neither.
        fs::create_dir_all(t.join("bins/pdfcraft-cli")).unwrap();
        let found = detect_in("", &[t.join("bins")], &[]);
        assert_eq!(of(&found, "gridcraft").cli, None);
        assert_eq!(of(&found, "pdfcraft").cli, None);
    }
}
