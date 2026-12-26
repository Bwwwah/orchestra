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

// ---------------------------------------------------------------------------------------------
// Installing a missing tool from the app's GitHub releases.
//
// The newest release of `github.com/storytold/<id>` is read; the archive (or bare program) of
// the tool for this system is downloaded with the release's `SHA256SUMS` file, and nothing is
// installed unless the file's SHA-256 is the one listed there. The tool is then put in
// `own_bin_dir()`, which `detect` looks at, and the fonts shipped beside it, if any, in
// `fonts_dir()`.

/// The GitHub account the Crafting Apps are published under.
pub const OWNER: &str = "storytold";

/// The app's GitHub repository (owner/name).
pub fn repo(app: CraftApp) -> String {
    format!("{OWNER}/{}", app.id)
}

/// This system, as release file names spell it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Linux,
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    Arm,
    Intel,
}

pub fn this_os() -> Os {
    if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    }
}

pub fn this_arch() -> Arch {
    if cfg!(target_arch = "aarch64") {
        Arch::Arm
    } else {
        Arch::Intel
    }
}

/// The system a file name is for, from its words (`wordcraft-cli-v1.2.0-macos-arm64.tar.gz`).
fn os_of(name: &str) -> Option<Os> {
    let words: Vec<&str> = name.split(['-', '_', '.']).collect();
    let has = |w: &[&str]| words.iter().any(|x| w.contains(x));
    if has(&["macos", "darwin", "mac", "osx", "apple"]) {
        Some(Os::Mac)
    } else if has(&["windows", "win", "win64", "win32", "msvc"]) {
        Some(Os::Windows)
    } else if has(&["linux", "gnu", "musl"]) {
        Some(Os::Linux)
    } else {
        None
    }
}

/// The processor a file name is for; None for none named or « universal ».
fn arch_of(name: &str) -> Option<Arch> {
    if name.contains("aarch64") || name.contains("arm64") {
        Some(Arch::Arm)
    } else if name.contains("x86_64")
        || name.contains("x86-64")
        || name.contains("amd64")
        || name.contains("x64")
    {
        Some(Arch::Intel)
    } else {
        None
    }
}

/// The kinds of file a tool can come in: archives, or the program itself.
fn is_archive(name: &str) -> bool {
    name.ends_with(".tar.gz") || name.ends_with(".tgz") || name.ends_with(".zip")
}

/// The release file holding `app`'s tool for `os` / `arch`: named after the tool, for this
/// system, an archive or the bare program; the one for this processor first, then one for
/// every processor. Installers, the full app and checksums are left out.
pub fn pick_asset(
    app: CraftApp,
    assets: &[(String, String)],
    os: Os,
    arch: Arch,
) -> Option<(String, String)> {
    let cli = app.cli_name();
    assets
        .iter()
        .filter_map(|(name, url)| {
            let n = name.to_ascii_lowercase();
            if !n.starts_with(&cli) || os_of(&n) != Some(os) {
                return None;
            }
            let bare = !n.contains(".tar") && {
                let ext = n.rsplit_once('.').map(|(_, e)| e);
                // What follows a version number's dot isn't an extension (`v1.2.0-macos`).
                ext.is_none_or(|e| {
                    e == "exe" || e.contains('-') || e.bytes().all(|b| b.is_ascii_digit())
                })
            };
            if !(is_archive(&n) || bare) {
                return None;
            }
            let score = match arch_of(&n) {
                Some(a) if a == arch => 2,
                Some(_) => return None,
                None => 1,
            };
            Some((score, (name.clone(), url.clone())))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

/// The release's checksum list (`SHA256SUMS`, `SHA256SUMS.txt`…).
fn sums_asset(assets: &[(String, String)]) -> Option<(String, String)> {
    assets
        .iter()
        .find(|(n, _)| {
            let n = n.to_ascii_lowercase();
            n == "sha256sums" || n == "sha256sums.txt"
        })
        .cloned()
}

/// The checksum of `file` in a `SHA256SUMS` list (`<hex>  <name>` or `<hex> *<name>` lines,
/// the name possibly with a folder), lowercase.
pub fn sum_for(list: &str, file: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let (hex, name) = l.trim().split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let hex = hex.to_ascii_lowercase();
        (base == file && hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then_some(hex)
    })
}

/// Download, check and install `app`'s tool from its newest release. Returns where it is.
pub fn install(app: CraftApp) -> Result<PathBuf, String> {
    let repo = repo(app);
    let rel = crate::update::latest(&repo).map_err(clear_failure)?;
    install_release(app, &rel, &own_bin_dir(), |name, url, dir| {
        crate::update::fetch(&repo, &rel, name, url, dir).map_err(clear_failure)
    })
}

/// What `curl` or `gh` said of a download, in words the person can act on; anything else as it
/// is.
fn clear_failure(e: String) -> String {
    let has = |words: &[&str]| words.iter().any(|w| e.contains(w));
    let network = [
        "curl: (5)",
        "curl: (6)",
        "curl: (7)",
        "curl: (28)",
        "curl: (35)",
        "curl: (56)",
        "error connecting to",
    ];
    if has(&network) {
        crate::tr!(
            "GitHub ne répond pas, vérifie ta connexion à Internet",
            "GitHub doesn't answer, check your Internet connection"
        )
        .into()
    } else if has(&["error: 403", "error: 429", "HTTP 403", "HTTP 429"]) {
        crate::tr!(
            "GitHub refuse pour l'instant, trop de demandes ont été faites, réessaie dans une heure",
            "GitHub refuses for now, too many requests were made, try again in an hour"
        )
        .into()
    } else if has(&["error: 404", "HTTP 404"]) {
        crate::tr!(
            "aucune version de l'app n'est publiée sur GitHub",
            "no version of the app is published on GitHub"
        )
        .into()
    } else {
        e
    }
}

/// Installs `apps` one after the other with `install`, telling what each gave as soon as it is
/// known: one that fails doesn't stop those that follow.
pub fn install_each(
    apps: &[CraftApp],
    install: impl Fn(CraftApp) -> Result<PathBuf, String>,
    mut told: impl FnMut(CraftApp, Result<PathBuf, String>),
) {
    for &app in apps {
        told(app, install(app));
    }
}

/// The work of `install`, with the release read and a way to download one of its files.
fn install_release(
    app: CraftApp,
    rel: &crate::update::Release,
    bin: &Path,
    fetch: impl Fn(&str, &str, &Path) -> Result<PathBuf, String>,
) -> Result<PathBuf, String> {
    use crate::update::{safe_name, sha256_file};
    let (name, url) = pick_asset(app, &rel.assets, this_os(), this_arch()).ok_or_else(|| {
        crate::trf!(
            "la version {} de {} n'a pas d'outil {} pour ce système",
            "version {} of {} has no {} tool for this system",
            rel.tag,
            app.label,
            app.cli_name()
        )
    })?;
    let (sums_name, sums_url) = sums_asset(&rel.assets).ok_or_else(|| {
        crate::trf!(
            "la version {} de {} ne publie pas de fichier SHA256SUMS : installation refusée",
            "version {} of {} publishes no SHA256SUMS file: install refused",
            rel.tag,
            app.label
        )
    })?;
    // These names come from the network and become paths and command arguments.
    if !safe_name(&rel.tag) || !safe_name(&name) || !safe_name(&sums_name) {
        return Err(crate::tr!(
            "nom de version ou de fichier invalide : installation refusée",
            "invalid version or file name: install refused"
        )
        .to_string());
    }
    let tmp = std::env::temp_dir().join(format!(
        "orchestra-craft-{}-{}-{}",
        app.id,
        rel.tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let done = (|| {
        let file = fetch(&name, &url, &tmp)?;
        let sums = fetch(&sums_name, &sums_url, &tmp)?;
        let list = std::fs::read_to_string(&sums).map_err(|e| e.to_string())?;
        let expected = sum_for(&list, &name).ok_or_else(|| {
            crate::trf!(
                "{} n'est pas dans SHA256SUMS : installation refusée",
                "{} isn't in SHA256SUMS: install refused",
                name
            )
        })?;
        if sha256_file(&file)? != expected {
            return Err(crate::tr!(
                "le fichier téléchargé ne correspond pas à son empreinte SHA-256 : installation refusée",
                "the downloaded file doesn't match its SHA-256 checksum: install refused"
            )
            .to_string());
        }
        let program = if is_archive(&name.to_ascii_lowercase()) {
            let out = tmp.join("x");
            crate::update::unpack(&file, &name, &out)?;
            let wanted = app.cli_name();
            crate::update::find(&out, |p| {
                p.is_file()
                    && p.file_stem()
                        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&wanted))
                    && p.extension().is_none_or(|e| e.eq_ignore_ascii_case("exe"))
            })
            .ok_or_else(|| {
                crate::trf!(
                    "l'archive téléchargée ne contient pas {}",
                    "the downloaded archive doesn't contain {}",
                    wanted
                )
            })?
        } else {
            file
        };
        // The fonts first: when they can't be written, the tool in place is left as it was.
        let fonts = program.with_file_name("fonts");
        let shipped = fonts.is_dir();
        if shipped {
            place_fonts(app, &fonts, bin)?;
        }
        let placed = place(app, &program, bin)?;
        if !shipped {
            // Those of an older version, which this one no longer ships.
            let _ = std::fs::remove_dir_all(fonts_dir(app, bin));
        }
        Ok(placed)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

/// Put the checked program in `bin` under the tool's name, runnable.
fn place(app: CraftApp, program: &Path, bin: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(bin).map_err(|e| e.to_string())?;
    let file = if cfg!(windows) {
        format!("{}.exe", app.cli_name())
    } else {
        app.cli_name()
    };
    let dst = bin.join(&file);
    // Copied beside it first, then renamed: a tool running meanwhile is never half-written.
    let part = bin.join(format!("{file}.nouveau"));
    std::fs::copy(program, &part).map_err(|e| {
        crate::trf!(
            "impossible d'écrire dans {} ({e})",
            "couldn't write to {} ({e})",
            bin.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&part, &dst).map_err(|e| e.to_string())?;
    crate::update::unquarantine(&dst);
    Ok(dst)
}

/// Where the tool of `app`, put in `bin`, looks for the fonts shipped with it. It also looks in
/// `bin/fonts`, but that one would be shared by every app: here each has its own.
fn fonts_dir(app: CraftApp, bin: &Path) -> PathBuf {
    bin.with_file_name("share").join(app.id).join("fonts")
}

/// Put the fonts folder `src` of a checked archive where the tool looks for it, in place of the
/// one of an older version.
fn place_fonts(app: CraftApp, src: &Path, bin: &Path) -> Result<(), String> {
    let dst = fonts_dir(app, bin);
    // Copied beside it first: a copy that stops halfway leaves the older fonts whole.
    let part = dst.with_file_name("fonts.nouveau");
    let _ = std::fs::remove_dir_all(&part);
    let put = copy_dir(src, &part).and_then(|()| {
        if dst.exists() {
            std::fs::remove_dir_all(&dst)?;
        }
        std::fs::rename(&part, &dst)
    });
    put.map_err(|e| {
        let _ = std::fs::remove_dir_all(&part);
        crate::trf!(
            "impossible d'écrire dans {} ({e})",
            "couldn't write to {} ({e})",
            dst.display()
        )
    })?;
    crate::update::unquarantine(&dst);
    Ok(())
}

/// Copy a folder's files and subfolders. Links are left out: one could point out of the archive.
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let (kind, to) = (e.file_type()?, dst.join(e.file_name()));
        if kind.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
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

    fn assets(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|n| (n.to_string(), format!("https://x/{n}")))
            .collect()
    }

    #[test]
    fn picks_the_tool_for_this_system() {
        let word = app("wordcraft").unwrap();
        let list = assets(&[
            "WordCraft-1.2.0-macOS.dmg",
            "wordcraft-cli-v1.2.0-macos-x86_64.tar.gz",
            "wordcraft-cli-v1.2.0-macos-arm64.tar.gz",
            "wordcraft-cli-v1.2.0-macos-arm64.tar.gz.sha256",
            "wordcraft-cli-v1.2.0-linux-x86_64.tar.gz",
            "wordcraft-cli-v1.2.0-windows-x86_64.zip",
            "SHA256SUMS",
        ]);
        let name = |os, arch| pick_asset(word, &list, os, arch).map(|a| a.0);
        assert_eq!(
            name(Os::Mac, Arch::Arm).as_deref(),
            Some("wordcraft-cli-v1.2.0-macos-arm64.tar.gz")
        );
        assert_eq!(
            name(Os::Mac, Arch::Intel).as_deref(),
            Some("wordcraft-cli-v1.2.0-macos-x86_64.tar.gz")
        );
        assert_eq!(
            name(Os::Windows, Arch::Intel).as_deref(),
            Some("wordcraft-cli-v1.2.0-windows-x86_64.zip")
        );
        // No Linux build for ARM: nothing rather than the Intel one.
        assert_eq!(name(Os::Linux, Arch::Arm), None);
        // Another app's tool is never taken.
        assert_eq!(pick_asset(app("deckcraft").unwrap(), &list, Os::Mac, Arch::Arm), None);

        // A universal file, or a bare program, when there's nothing for this processor.
        let list = assets(&[
            "gridcraft-cli-aarch64-apple-darwin",
            "gridcraft-cli-universal-apple-darwin.zip",
            "gridcraft-cli-x86_64-unknown-linux-gnu",
        ]);
        let grid = app("gridcraft").unwrap();
        let name = |os, arch| pick_asset(grid, &list, os, arch).map(|a| a.0);
        assert_eq!(name(Os::Mac, Arch::Arm).as_deref(), Some("gridcraft-cli-aarch64-apple-darwin"));
        assert_eq!(
            name(Os::Mac, Arch::Intel).as_deref(),
            Some("gridcraft-cli-universal-apple-darwin.zip")
        );
        assert_eq!(
            name(Os::Linux, Arch::Intel).as_deref(),
            Some("gridcraft-cli-x86_64-unknown-linux-gnu")
        );
        // "darwin" holds "win": the words are compared, not the letters.
        assert_eq!(name(Os::Windows, Arch::Intel), None);
    }

    #[test]
    fn reads_sha256sums() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let list = format!(
            "{a}  wordcraft-cli-v1-macos-arm64.tar.gz\n{b} *dist/wordcraft-cli-v1-linux-x86_64.tar.gz\nnot a line\n{}  short.zip\n",
            "c".repeat(10)
        );
        assert_eq!(sum_for(&list, "wordcraft-cli-v1-macos-arm64.tar.gz"), Some(a));
        assert_eq!(
            sum_for(&list, "wordcraft-cli-v1-linux-x86_64.tar.gz"),
            Some("b".repeat(64))
        );
        assert_eq!(sum_for(&list, "short.zip"), None);
        assert_eq!(sum_for(&list, "other.zip"), None);
        assert_eq!(
            sums_asset(&assets(&["x.zip", "SHA256SUMS.txt"])).map(|a| a.0).as_deref(),
            Some("SHA256SUMS.txt")
        );
    }

    /// A release whose tool for this system is a bare program, with its SHA256SUMS.
    fn release(dir: &Path, sums: &str) -> crate::update::Release {
        release_of("pdfcraft", dir, sums)
    }

    fn release_of(id: &str, dir: &Path, sums: &str) -> crate::update::Release {
        let name = format!(
            "{id}-cli-v2.0.0-{}-{}",
            match this_os() {
                Os::Mac => "macos",
                Os::Linux => "linux",
                Os::Windows => "windows",
            },
            match this_arch() {
                Arch::Arm => "arm64",
                Arch::Intel => "x86_64",
            }
        );
        fs::write(dir.join(&name), "#!/bin/sh\necho pdf\n").unwrap();
        fs::write(dir.join("SHA256SUMS"), sums.replace("{name}", &name)).unwrap();
        crate::update::Release {
            tag: "v2.0.0".into(),
            notes: String::new(),
            assets: vec![
                (name.clone(), name),
                ("SHA256SUMS".into(), "SHA256SUMS".into()),
            ],
        }
    }

    #[test]
    fn installs_only_what_matches_its_checksum() {
        let t = tmp("install");
        let (up, bin) = (t.join("release"), t.join("bin"));
        fs::create_dir_all(&up).unwrap();
        // "Downloading" copies from the release folder.
        let fetch = |name: &str, url: &str, dir: &Path| -> Result<PathBuf, String> {
            let to = dir.join(name);
            fs::copy(up.join(url), &to).map_err(|e| e.to_string())?;
            Ok(to)
        };
        let pdf = app("pdfcraft").unwrap();

        // Wrong checksum: nothing installed.
        let rel = release(&up, &format!("{}  {{name}}\n", "0".repeat(64)));
        let e = install_release(pdf, &rel, &bin, fetch).unwrap_err();
        assert!(e.contains("SHA-256"), "{e}");
        assert!(!bin.join("pdfcraft-cli").exists());

        // Not listed: refused too.
        let rel = release(&up, &format!("{}  other\n", "0".repeat(64)));
        assert!(install_release(pdf, &rel, &bin, fetch).is_err());

        // No SHA256SUMS published: refused.
        let mut bare = rel.clone();
        bare.assets.pop();
        let e = install_release(pdf, &bare, &bin, fetch).unwrap_err();
        assert!(e.contains("SHA256SUMS"), "{e}");

        // The right one: installed, runnable, and found by the detection.
        let rel = release(&up, "");
        let sum = crate::update::sha256_file(&up.join(&rel.assets[0].0)).unwrap();
        fs::write(up.join("SHA256SUMS"), format!("{sum}  {}\n", rel.assets[0].0)).unwrap();
        let got = install_release(pdf, &rel, &bin, fetch).unwrap();
        assert_eq!(got.parent(), Some(bin.as_path()));
        assert!(runnable(&got) || cfg!(windows));
        let found = detect_in("", &[bin.clone()], &[]);
        assert_eq!(of(&found, "pdfcraft").cli.as_ref(), Some(&got));

        // A tag that would escape the temporary folder is refused.
        let mut evil = rel.clone();
        evil.tag = "../../x".into();
        assert!(install_release(pdf, &evil, &bin, fetch).is_err());
    }

    #[test]
    fn a_failed_download_is_told_in_clear_words() {
        let said = |e: &str| clear_failure(format!("dépôt introuvable ou privé ({e}) ; connectez « gh »"));
        assert!(said("curl: (7) Failed to connect to api.github.com port 443").contains("connexion"));
        assert!(said("curl: (22) The requested URL returned error: 403").contains("une heure"));
        assert!(said("curl: (22) The requested URL returned error: 404").contains("aucune version"));
        assert!(clear_failure("error connecting to api.github.com".into()).contains("connexion"));
        assert_eq!(clear_failure("disque plein".into()), "disque plein");
    }

    /// Several apps from false releases: a tampered one is refused, and those after it are
    /// still installed.
    #[test]
    fn apps_are_installed_one_after_the_other_whatever_one_gives() {
        let t = tmp("each");
        let bin = t.join("bin");
        let install = |a: CraftApp| {
            let up = t.join(a.id);
            fs::create_dir_all(&up).unwrap();
            let rel = release_of(a.id, &up, &format!("{}  {{name}}\n", "0".repeat(64)));
            if a.id != "figcraft" {
                let name = &rel.assets[0].0;
                let sum = crate::update::sha256_file(&up.join(name)).unwrap();
                fs::write(up.join("SHA256SUMS"), format!("{sum}  {name}\n")).unwrap();
            }
            install_release(a, &rel, &bin, |name, url, dir| {
                let to = dir.join(name);
                fs::copy(up.join(url), &to).map_err(|e| e.to_string())?;
                Ok(to)
            })
        };
        let apps = ["figcraft", "vectorcraft", "photocraft"].map(|id| app(id).unwrap());
        let mut told = Vec::new();
        install_each(&apps, install, |a, r| told.push((a.id, r)));
        let ids: Vec<&str> = told.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["figcraft", "vectorcraft", "photocraft"]);
        assert!(told[0].1.as_ref().unwrap_err().contains("SHA-256"));
        assert!(told[1].1.is_ok() && told[2].1.is_ok());
        let found = detect_in("", &[bin], &[]);
        assert_eq!(of(&found, "figcraft").cli, None);
        assert!(of(&found, "vectorcraft").cli.is_some() && of(&found, "photocraft").cli.is_some());
    }

    /// Installs `id` in `t/bin` from an archive of the folder `t/pack`, with its SHA256SUMS.
    #[cfg(unix)]
    fn install_packed(t: &Path, id: &str) -> Result<PathBuf, String> {
        let up = t.join("release");
        fs::create_dir_all(&up).unwrap();
        let os = match this_os() {
            Os::Mac => "macos",
            _ => "linux",
        };
        let name = format!("{id}-cli-v1.0.0-{os}.tar.gz");
        let ok = crate::proc::command("tar")
            .arg("-czf")
            .arg(up.join(&name))
            .arg("-C")
            .arg(t.join("pack"))
            .arg("dist")
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let sum = crate::update::sha256_file(&up.join(&name)).unwrap();
        fs::write(up.join("SHA256SUMS"), format!("{sum}  {name}\n")).unwrap();
        let rel = crate::update::Release {
            tag: "v1.0.0".into(),
            notes: String::new(),
            assets: vec![(name.clone(), name), ("SHA256SUMS".into(), "SHA256SUMS".into())],
        };
        install_release(app(id).unwrap(), &rel, &t.join("bin"), |name, url, dir| {
            let to = dir.join(name);
            fs::copy(up.join(url), &to).map_err(|e| e.to_string())?;
            Ok(to)
        })
    }

    #[cfg(unix)]
    #[test]
    fn installs_from_an_archive() {
        let t = tmp("archive");
        tool(&t.join("pack/dist"), "deckcraft-cli");
        let got = install_packed(&t, "deckcraft").unwrap();
        assert_eq!(got, t.join("bin/deckcraft-cli"));
        assert!(runnable(&got));
        // No fonts in the archive: no folder for them.
        assert!(!t.join("share").exists());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_fonts_shipped_beside_the_tool() {
        let t = tmp("fonts");
        let (pack, fonts) = (t.join("pack/dist"), t.join("share/vectorcraft/fonts"));
        let inter = pack.join("fonts/bundled/Inter-Regular.ttf");
        tool(&pack, "vectorcraft-cli");
        fs::create_dir_all(inter.parent().unwrap()).unwrap();
        fs::write(&inter, "v1").unwrap();
        fs::write(pack.join("fonts/old.ttf"), "v1").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", pack.join("fonts/link.ttf")).unwrap();
        install_packed(&t, "vectorcraft").unwrap();
        let placed = fonts.join("bundled/Inter-Regular.ttf");
        assert_eq!(fs::read_to_string(&placed).unwrap(), "v1");
        assert!(fonts.join("old.ttf").exists());
        assert!(fonts.join("link.ttf").symlink_metadata().is_err());

        // A newer version replaces them all, and leaves another app's alone.
        let other = t.join("share/figcraft/fonts");
        fs::create_dir_all(&other).unwrap();
        fs::write(&inter, "v2").unwrap();
        fs::remove_file(pack.join("fonts/old.ttf")).unwrap();
        install_packed(&t, "vectorcraft").unwrap();
        assert_eq!(fs::read_to_string(&placed).unwrap(), "v2");
        assert!(!fonts.join("old.ttf").exists());
        assert!(!fonts.with_file_name("fonts.nouveau").exists());

        // One that ships none leaves none behind.
        fs::remove_dir_all(pack.join("fonts")).unwrap();
        install_packed(&t, "vectorcraft").unwrap();
        assert!(!fonts.exists() && other.exists());
    }

    /// The real VectorCraft, installed in a temporary folder: Inter must be one of its fonts.
    /// `ORCHESTRA_CRAFT_KEEP` names a folder to install it in and keep, to draw with it.
    #[test]
    #[ignore = "downloads VectorCraft (175 MB)"]
    fn the_real_vectorcraft_finds_its_fonts() {
        let keep = std::env::var_os("ORCHESTRA_CRAFT_KEEP").map(PathBuf::from);
        let t = keep.clone().unwrap_or_else(|| tmp("real"));
        let vector = app("vectorcraft").unwrap();
        let repo = repo(vector);
        let rel = crate::update::latest(&repo).unwrap();
        let cli = install_release(vector, &rel, &t.join("bin"), |name, url, dir| {
            crate::update::fetch(&repo, &rel, name, url, dir)
        })
        .unwrap();
        let out = crate::proc::command(&cli)
            .args(["run", "--cmd", "text.fontList", "--params", r#"{"family":"Inter"}"#])
            .env("HOME", &t)
            .env("VECTORCRAFT_NO_PREFS", "1")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && !err.contains("font folder"), "{err}");
        if keep.is_none() {
            let _ = fs::remove_dir_all(&t);
        }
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
