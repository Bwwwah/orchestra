//! Opening a web page or a folder with the system (`open`, `xdg-open`, `explorer`), in one
//! place. What is opened may come from outside (a GitHub answer, a repository's remote, a
//! shared page): `open` would just as well start an application, run a script or follow a
//! `file:` or custom-scheme link, so only https pages and existing folders or files named
//! in full go through.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    }
}

/// A web page in the browser: an https address only, with a host, and nothing that a
/// shell or the opener could read as something else.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url_ok(url) {
        return Err(crate::trf!(
            "adresse refusée : {url}",
            "address refused: {url}"
        ));
    }
    crate::proc::command(opener())
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A page of « Aperçu » in the browser: one it opens itself for a project whose declared
/// addresses are `sites` (a server of this computer, in http too), else as `open_url`.
pub fn open_preview(url: &str, sites: &[String]) -> Result<(), String> {
    if !crate::browser::allows(url, sites) {
        return open_url(url);
    }
    crate::proc::command(opener())
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && !host.starts_with('-')
        && !host.contains('@')
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A folder (or a file) in the Finder / file manager: a full path that exists.
pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || !path.exists() {
        return Err(crate::trf!(
            "introuvable : {}",
            "not found: {}",
            path.display()
        ));
    }
    crate::proc::command(opener())
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The code editors looked for, by their macOS application's name, the first found first.
const EDITORS: [&str; 4] = ["Cursor", "Visual Studio Code", "Zed", "Windsurf"];

/// The first editor of `EDITORS` installed in `/Applications` or `~/Applications`, as
/// `installed` says of an application's bundle.
fn pick_editor(home: &Path, installed: impl Fn(&Path) -> bool) -> Option<&'static str> {
    pick_editor_app(home, installed).map(|(name, _)| name)
}

/// `pick_editor`, with where its bundle is.
fn pick_editor_app(
    home: &Path,
    installed: impl Fn(&Path) -> bool,
) -> Option<(&'static str, PathBuf)> {
    EDITORS.into_iter().find_map(|name| {
        let app = format!("{name}.app");
        let places = [Path::new("/Applications").join(&app), home.join("Applications").join(&app)];
        Some((name, places.into_iter().find(|p| installed(p))?))
    })
}

/// The command that opens `file` at `line` in the editor `name`, whose bundle is `app`, in
/// the window of `folder`: its own command-line tool, inside the bundle, and its arguments.
fn at_line(name: &str, app: &Path, folder: &Path, file: &Path, line: usize) -> (PathBuf, Vec<OsString>) {
    let mut place = file.as_os_str().to_owned();
    place.push(format!(":{line}"));
    let folder = folder.as_os_str().to_owned();
    if name == "Zed" {
        return (app.join("Contents/MacOS/cli"), vec![folder, place]);
    }
    let tool = match name {
        "Cursor" => "cursor",
        "Windsurf" => "windsurf",
        _ => "code",
    };
    let tool = app.join("Contents/Resources/app/bin").join(tool);
    (tool, vec![folder, "--goto".into(), place])
}

/// A file of the project in `folder` in the code editor, at `line` when it can go there, else
/// as text. True: it opened at the line. The file may come from anyone: it is never handed to
/// the system as is, which would run a script or start an application.
pub fn open_at_line(folder: &Path, file: &Path, line: Option<usize>) -> Result<bool, String> {
    if !file.is_absolute() || !file.is_file() {
        return Err(crate::trf!("introuvable : {}", "not found: {}", file.display()));
    }
    let editor = dirs::home_dir()
        .filter(|_| cfg!(target_os = "macos"))
        .and_then(|home| pick_editor_app(&home, |p| p.is_dir()));
    if let (Some((name, app)), Some(line)) = (&editor, line) {
        let (tool, args) = at_line(name, app, folder, file, line);
        if tool.is_file() && crate::proc::command(tool).args(args).spawn().is_ok() {
            return Ok(true);
        }
    }
    let mut c = if cfg!(target_os = "macos") {
        let mut c = crate::proc::command("open");
        match editor {
            Some((name, _)) => c.args(["-a", name]),
            // The person's text editor, whatever the file.
            None => c.arg("-t"),
        };
        c.arg(file);
        c
    } else if cfg!(windows) {
        let mut c = crate::proc::command("notepad");
        c.arg(file);
        c
    } else {
        // No text editor known for sure: its folder.
        let mut c = crate::proc::command(opener());
        c.arg(file.parent().unwrap_or(folder));
        c
    };
    c.spawn().map(|_| false).map_err(|e| e.to_string())
}

/// The code editor « Ouvrir dans l'éditeur » opens a folder with: on macOS the first of
/// `EDITORS` installed; None elsewhere or when none is (the folder then opens in the file
/// manager).
pub fn editor() -> Option<&'static str> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = dirs::home_dir()?;
    pick_editor(&home, |p| p.is_dir())
}

/// A project's folder in its code editor (`editor`), else in the file manager. Ok: the name
/// of what opened it.
pub fn open_in_editor(path: &Path) -> Result<String, String> {
    match editor() {
        Some(app) if path.is_absolute() && path.is_dir() => crate::proc::command("open")
            .args(["-a", app])
            .arg(path)
            .spawn()
            .map(|_| app.to_string())
            .map_err(|e| e.to_string()),
        _ => open_path(path).map(|_| file_manager().to_string()),
    }
}

/// What opens a folder when no editor is found.
pub fn file_manager() -> &'static str {
    if cfg!(target_os = "macos") {
        crate::tr!("le Finder", "the Finder")
    } else {
        crate::tr!("le gestionnaire de fichiers", "the file manager")
    }
}

/// The system's "choose a folder" dialog (Finder, Explorer, GTK/KDE), opened on `start` when
/// it is a folder. Blocks until the person picks a folder or cancels (`None`): call it off
/// the interface thread.
pub fn pick_folder(prompt: &str, start: Option<&Path>) -> Option<std::path::PathBuf> {
    let start = start
        .filter(|p| p.is_absolute() && p.is_dir())
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let out = pick_folder_cmd(prompt, &start)?;
    let s = String::from_utf8_lossy(&out)
        .trim_end_matches(['\r', '\n'])
        .to_string();
    // Finder answers "/Users/me/Code/x/": keep the folder without its last slash.
    let t = s.trim_end_matches('/');
    let p = std::path::PathBuf::from(if t.is_empty() { "/" } else { t });
    (p.is_absolute() && p.is_dir()).then_some(p)
}

fn run_out(cmd: &mut Command) -> Option<Vec<u8>> {
    let o = cmd
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    (o.status.success() && !o.stdout.is_empty()).then_some(o.stdout)
}

#[cfg(target_os = "macos")]
fn pick_folder_cmd(prompt: &str, start: &str) -> Option<Vec<u8>> {
    // The prompt and the start folder go in as arguments, never inside the script.
    let script = "on run argv\n\
        set p to item 1 of argv\n\
        set s to item 2 of argv\n\
        activate\n\
        if s is \"\" then\n\
        return POSIX path of (choose folder with prompt p)\n\
        else\n\
        return POSIX path of (choose folder with prompt p default location (POSIX file s))\n\
        end if\n\
        end run";
    run_out(crate::proc::command("osascript").args(["-e", script, prompt, start]))
}

#[cfg(windows)]
fn pick_folder_cmd(prompt: &str, start: &str) -> Option<Vec<u8>> {
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
        $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
        $d.Description = $env:ORCHESTRA_PICK_PROMPT; \
        if ($env:ORCHESTRA_PICK_START) { $d.SelectedPath = $env:ORCHESTRA_PICK_START }; \
        if ($d.ShowDialog() -eq 'OK') { [Console]::OutputEncoding = [Text.Encoding]::UTF8; Write-Output $d.SelectedPath }";
    run_out(
        crate::proc::command("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .env("ORCHESTRA_PICK_PROMPT", prompt)
            .env("ORCHESTRA_PICK_START", start),
    )
}

#[cfg(not(any(target_os = "macos", windows)))]
fn pick_folder_cmd(prompt: &str, start: &str) -> Option<Vec<u8>> {
    linux_dialog(
        &["--file-selection", "--directory", "--title", prompt],
        "--getexistingdirectory",
        &["--title", prompt],
        start,
    )
}

/// Runs zenity (GTK), or kdialog (KDE) when zenity is missing, opened on the folder `start`.
/// kdialog wants its start folder between its `mode` and its other arguments.
#[cfg(not(any(target_os = "macos", windows)))]
fn linux_dialog(zenity: &[&str], mode: &str, kdialog: &[&str], start: &str) -> Option<Vec<u8>> {
    let mut zen = crate::proc::command("zenity");
    zen.args(zenity);
    if !start.is_empty() {
        zen.arg(format!("--filename={start}/"));
    }
    // zenity there (even if cancelled) settles it; only a missing zenity falls back to kdialog.
    if let Ok(o) = zen
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    {
        return (o.status.success() && !o.stdout.is_empty()).then_some(o.stdout);
    }
    let home = dirs::home_dir()
        .map(|h| h.display().to_string())
        .unwrap_or_else(|| "/".into());
    run_out(
        crate::proc::command("kdialog")
            .args([mode, if start.is_empty() { &home } else { start }])
            .args(kdialog),
    )
}

/// The files a dialog offers: their name in the list of kinds, and what they end with.
type Kinds = (&'static str, &'static [&'static str]);
const MARKDOWN: Kinds = ("Markdown", &["md", "markdown", "txt"]);
/// Those of `sync::is_image`.
const IMAGES: Kinds = ("Images", &["png", "jpg", "jpeg", "gif", "webp"]);

/// `*.md` for each of `kinds`, with `between` them.
#[cfg(not(target_os = "macos"))]
fn patterns(kinds: Kinds, between: &str) -> String {
    let all: Vec<String> = kinds.1.iter().map(|k| format!("*.{k}")).collect();
    all.join(between)
}

/// The system's "choose a file" dialog for a Markdown file (.md, .markdown or .txt), opened
/// on the folder `start`. Blocks until the person picks one or cancels (`None`): call it off
/// the interface thread.
pub fn pick_markdown_file(prompt: &str, start: Option<&Path>) -> Option<std::path::PathBuf> {
    pick_file(prompt, start, MARKDOWN)
}

/// The same for a picture, opened where the system wants.
pub fn pick_image(prompt: &str) -> Option<std::path::PathBuf> {
    pick_file(prompt, None, IMAGES)
}

fn pick_file(prompt: &str, start: Option<&Path>, kinds: Kinds) -> Option<std::path::PathBuf> {
    let start = start
        .filter(|p| p.is_absolute() && p.is_dir())
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let out = pick_file_cmd(prompt, &start, kinds)?;
    let s = String::from_utf8_lossy(&out)
        .trim_end_matches(['\r', '\n'])
        .to_string();
    let p = std::path::PathBuf::from(s);
    (p.is_absolute() && p.is_file()).then_some(p)
}

#[cfg(target_os = "macos")]
fn pick_file_cmd(prompt: &str, start: &str, kinds: Kinds) -> Option<Vec<u8>> {
    // The prompt, the start folder and the kinds go in as arguments, never inside the script.
    let script = "on run argv\n\
        set p to item 1 of argv\n\
        set s to item 2 of argv\n\
        set k to items 3 thru -1 of argv\n\
        activate\n\
        if s is \"\" then\n\
        return POSIX path of (choose file with prompt p of type k)\n\
        else\n\
        return POSIX path of (choose file with prompt p of type k default location (POSIX file s))\n\
        end if\n\
        end run";
    let mut ask = crate::proc::command("osascript");
    ask.args(["-e", script, prompt, start]).args(kinds.1);
    if kinds == MARKDOWN {
        ask.arg("public.plain-text");
    }
    run_out(&mut ask)
}

#[cfg(windows)]
fn pick_file_cmd(prompt: &str, start: &str, kinds: Kinds) -> Option<Vec<u8>> {
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
        $d = New-Object System.Windows.Forms.OpenFileDialog; \
        $d.Title = $env:ORCHESTRA_PICK_PROMPT; \
        $d.Filter = $env:ORCHESTRA_PICK_KINDS; \
        if ($env:ORCHESTRA_PICK_START) { $d.InitialDirectory = $env:ORCHESTRA_PICK_START }; \
        if ($d.ShowDialog() -eq 'OK') { [Console]::OutputEncoding = [Text.Encoding]::UTF8; Write-Output $d.FileName }";
    let all = patterns(kinds, ";");
    run_out(
        crate::proc::command("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .env("ORCHESTRA_PICK_KINDS", format!("{} ({all})|{all}", kinds.0))
            .env("ORCHESTRA_PICK_PROMPT", prompt)
            .env("ORCHESTRA_PICK_START", start),
    )
}

#[cfg(not(any(target_os = "macos", windows)))]
fn pick_file_cmd(prompt: &str, start: &str, kinds: Kinds) -> Option<Vec<u8>> {
    let all = patterns(kinds, " ");
    let filter = format!("--file-filter={} | {all}", kinds.0);
    linux_dialog(
        &["--file-selection", "--title", prompt, &filter],
        "--getopenfilename",
        &[&all, "--title", prompt],
        start,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_https_pages() {
        for ok in [
            "https://github.com/Bwwwah/orchestra",
            "https://cli.github.com",
            "https://github.com/a/b/actions/runs/1?x=1#y",
        ] {
            assert!(super::url_ok(ok), "{ok}");
        }
        for bad in [
            "http://example.com",
            "file:///Applications/Calculator.app",
            "javascript:alert(1)",
            "x-apple.systempreferences:com.apple.preference",
            "https://",
            "https:///etc/passwd",
            "https://-a",
            "https://user@evil.example/",
            "https://a.com/ b",
            "https://a.com/\nb",
            "/Applications/Calculator.app",
            "-a Calculator",
        ] {
            assert!(!super::url_ok(bad), "{bad}");
        }
    }

    #[test]
    fn the_first_editor_installed_opens_a_folder() {
        use std::path::Path;
        let home = Path::new("/Users/moi");
        // None installed: no editor.
        assert_eq!(super::pick_editor(home, |_| false), None);
        // Only VS Code, in the person's own Applications.
        let vscode = |p: &Path| p == Path::new("/Users/moi/Applications/Visual Studio Code.app");
        assert_eq!(super::pick_editor(home, vscode), Some("Visual Studio Code"));
        // Cursor comes before VS Code.
        let both = |p: &Path| {
            p == Path::new("/Applications/Visual Studio Code.app")
                || p == Path::new("/Applications/Cursor.app")
        };
        assert_eq!(super::pick_editor(home, both), Some("Cursor"));
    }

    #[test]
    fn an_editor_goes_to_the_line_in_the_projects_window() {
        use std::path::{Path, PathBuf};
        let (folder, file) = (Path::new("/code/mon site"), Path::new("/code/mon site/src/a b.rs"));
        let args = |name: &str| {
            let app = PathBuf::from(format!("/Applications/{name}.app"));
            let (tool, args) = super::at_line(name, &app, folder, file, 12);
            let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
            // Compared as paths: on Windows, `join` writes `\` between folders.
            (tool, args.join("|"))
        };
        let goto = "/code/mon site|--goto|/code/mon site/src/a b.rs:12".to_string();
        for (name, tool) in [("Cursor", "cursor"), ("Visual Studio Code", "code"), ("Windsurf", "windsurf")] {
            let tool = PathBuf::from(format!("/Applications/{name}.app/Contents/Resources/app/bin/{tool}"));
            assert_eq!(args(name), (tool, goto.clone()));
        }
        let zed = args("Zed");
        assert_eq!(zed.0, Path::new("/Applications/Zed.app/Contents/MacOS/cli"));
        assert_eq!(zed.1, "/code/mon site|/code/mon site/src/a b.rs:12");
    }

    #[test]
    fn only_existing_full_paths() {
        assert!(super::open_at_line(std::path::Path::new("/"), std::path::Path::new("/nulle/part/ici-42"), Some(1)).is_err());
        assert!(super::open_path(std::path::Path::new("relatif/dossier")).is_err());
        assert!(super::open_path(std::path::Path::new("/nulle/part/ici-42")).is_err());
    }
}
