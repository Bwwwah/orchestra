//! A real terminal inside the app: a shell in a pseudo-terminal (portable-pty), its output
//! decoded into a screen grid (vt100), so full-screen programs such as Claude Code or Codex
//! run in it as they would in Terminal.app. The window draws the grid (app/term_ui.rs) and
//! sends the keys typed into it.

use crate::LockOrRecover;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The person's PATH for a new terminal: the shell's, looked up once, and on Windows the
/// registry's, read again each time (see `sync::terminal_path`).
pub fn path() -> String {
    crate::sync::terminal_path()
}

/// The AI whose program `cmd` starts (after any `NAME=value` in front), when `found` can't
/// see it in any folder of `path`. PowerShell would only print "The term 'claude' is not
/// recognized…" in red; the terminal says instead what is missing and what to do.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn missing_agent(
    cmd: &str,
    path: &str,
    found: impl Fn(&std::path::Path, &str) -> bool,
) -> Option<crate::setup::Ai> {
    let prog = cmd
        .split_whitespace()
        .find(|w| !(w.contains('=') && !w.starts_with('=')))?;
    let ai = crate::setup::Ai::ALL
        .into_iter()
        .find(|a| a.launch() == Some(prog))?;
    let on_path = std::env::split_paths(path)
        .filter(|d| !d.as_os_str().is_empty())
        .any(|d| found(&d, prog));
    (!on_path).then_some(ai)
}

/// Whether `dir` holds `prog` as Windows runs it: with one of the PATHEXT extensions, or the
/// `.ps1` script npm installs next to the `.cmd`.
#[cfg(windows)]
fn program_in(dir: &std::path::Path, prog: &str) -> bool {
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    exts.split(';')
        .chain([".ps1"])
        .filter(|e| !e.is_empty())
        .any(|e| dir.join(format!("{prog}{e}")).is_file())
}

/// A PowerShell command that prints why `ai` didn't start and how to get it, in yellow.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn not_found_script(ai: crate::setup::Ai) -> String {
    let prog = ai.launch().unwrap_or_default();
    let label = ai.label();
    let lines = [
        crate::trf!(
            "{label} est introuvable : la commande « {prog} » n'est dans aucun dossier du PATH de ce terminal.",
            "{label} can't be found: the command \"{prog}\" is in no folder of this terminal's PATH."
        ),
        crate::trf!(
            "Installez {label} depuis Paramètres › IA d'Orchestra, puis ouvrez un nouveau terminal.",
            "Install {label} from Orchestra's Settings › AI, then open a new terminal."
        ),
        crate::trf!(
            "S'il est déjà installé, ajoutez son dossier au PATH (Variables d'environnement de Windows) : chaque nouveau terminal le relit.",
            "If it is already installed, add its folder to the PATH (Windows' environment variables): each new terminal reads it again."
        ),
    ];
    lines
        .iter()
        .map(|l| {
            format!(
                "Write-Host {} -ForegroundColor Yellow",
                crate::sessions::powershell_literal(l)
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub struct Term {
    pub title: String,
    pub cwd: String,
    /// What the shell was asked to run first (None: a plain shell).
    pub cmd: Option<String>,
    /// The added account `cmd` runs on (`accounts::Account::id`); empty: the usual one.
    pub account: String,
    /// Mouse selection, in screen cells: (row, col) where it started and where it ends.
    pub selection: Option<((u16, u16), (u16, u16))>,
    /// Text to type once the program had time to start (sent from the side panel).
    pub pending: Option<(std::time::Instant, String)>,
    parser: Arc<Mutex<vt100::Parser<Replies>>>,
    /// Shared with the reading thread, which answers the program's queries (`Replies`).
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    exited: Arc<AtomicBool>,
    size: (u16, u16),
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap()
}

/// What the terminal owes the program after the queries read so far: a terminal answers
/// them by "typing" the answer back. Windows' ConPTY asks where the cursor is (`ESC[6n`)
/// when it starts and waits for the answer before showing anything, so a terminal that
/// stays silent leaves PowerShell blank; it and others also ask what the terminal is
/// (`ESC[c`, device attributes). Filled while parsing, so a position is the one
/// the cursor had at the query, not after the rest of the chunk; sent by the reading thread.
#[derive(Default)]
pub struct Replies {
    out: Vec<u8>,
}

impl Replies {
    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }
}

impl vt100::Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i2.is_some() {
            return;
        }
        let first = params.first().and_then(|p| p.first()).copied();
        if c == 'c' {
            // Device attributes: which terminal is this? Programs (ConPTY, editors, TUI
            // libraries) ask once and may wait for the answer before going on.
            match (i1, first) {
                // Primary: a VT100 with advanced video, as xterm answers by default.
                (None, None | Some(0)) => self.out.extend_from_slice(b"\x1b[?1;2c"),
                // Secondary: terminal type 0 (VT100), version 10, no ROM cartridge.
                (Some(b'>'), None | Some(0)) => self.out.extend_from_slice(b"\x1b[>0;10;1c"),
                _ => {}
            }
            return;
        }
        if c != 'n' {
            return;
        }
        let (row, col) = screen.cursor_position();
        let (row, col) = (u32::from(row) + 1, u32::from(col) + 1);
        match (i1, first) {
            // Device status: "all is well".
            (None, Some(5)) => self.out.extend_from_slice(b"\x1b[0n"),
            // Cursor position report, 1-based: ESC[row;colR (ESC[?row;colR for the DEC form).
            (None, Some(6)) => self.out.extend(format!("\x1b[{row};{col}R").bytes()),
            (Some(b'?'), Some(6)) => self.out.extend(format!("\x1b[?{row};{col}R").bytes()),
            _ => {}
        }
    }
}

/// Parse `bytes` and give back what the program asked the terminal to answer.
fn process(parser: &Mutex<vt100::Parser<Replies>>, bytes: &[u8]) -> Vec<u8> {
    let mut p = parser.lock_or_recover();
    p.process(bytes);
    p.callbacks_mut().take()
}

fn new_parser(rows: u16, cols: u16) -> vt100::Parser<Replies> {
    vt100::Parser::new_with_callbacks(nz(rows), nz(cols), 5000, Replies::default())
}

/// The environment a session's command needs, handed to the terminal rather than written in
/// front of the command (`VAR=value claude`, which PowerShell refuses). Never a secret: on
/// macOS and Linux these values are also on the shell's command line (`after_profile`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SessionEnv {
    pub vars: Vec<(&'static str, String)>,
    /// A folder searched before the rest of the PATH.
    pub path_first: Option<std::path::PathBuf>,
}

impl SessionEnv {
    /// The terminal's PATH with `path_first` ahead.
    fn path(&self, rest: &str) -> String {
        let sep = if cfg!(windows) { ';' } else { ':' };
        match &self.path_first {
            Some(d) => format!("{}{sep}{rest}", d.display()),
            None => rest.to_string(),
        }
    }

    /// macOS and Linux: `cmd` runs in a login shell, whose profile comes after the
    /// terminal's environment and may reorder the PATH (macOS's path_helper) or export one
    /// of these variables again. They are set once more, after it, just before `cmd`.
    #[cfg(not(windows))]
    fn after_profile(&self, cmd: &str) -> String {
        let q = crate::sessions::shell_quote;
        let mut out = String::new();
        for (k, v) in &self.vars {
            out.push_str(&format!("export {k}={}; ", q(v)));
        }
        if let Some(d) = &self.path_first {
            out.push_str(&format!("export PATH={}:\"$PATH\"; ", q(&d.display().to_string())));
        }
        out + cmd
    }
}

impl Term {
    /// `spawn_env` with nothing more in the environment: left to the tests.
    #[cfg(test)]
    pub fn spawn(
        title: &str,
        cwd: &str,
        cmd: Option<&str>,
        on_output: impl Fn() + Send + 'static,
    ) -> Result<Term, String> {
        Self::spawn_with(title, cwd, cmd, true, &[], &SessionEnv::default(), on_output)
    }

    /// A login shell in `cwd`; with `cmd`, the shell runs it first, then stays open. With
    /// environment variables (a key: never on the command line), and those set again after the shell's profile (an added account's folder).
    pub fn spawn_env(
        title: &str,
        cwd: &str,
        cmd: Option<&str>,
        envs: &[(String, String)],
        session: &SessionEnv,
        on_output: impl Fn() + Send + 'static,
    ) -> Result<Term, String> {
        Self::spawn_with(title, cwd, cmd, true, envs, session, on_output)
    }

    /// The shell runs `cmd` and ends with it: `exited()` says when the program has quit.
    /// The sessions use `spawn_once_env`; this one is left to the tests.
    #[cfg(test)]
    pub fn spawn_once(
        title: &str,
        cwd: &str,
        cmd: &str,
        on_output: impl Fn() + Send + 'static,
    ) -> Result<Term, String> {
        Self::spawn_with(title, cwd, Some(cmd), false, &[], &SessionEnv::default(), on_output)
    }

    /// `spawn_once` with environment variables handed to the program: the API key of an AI
    /// that runs in API mode (`sync::api_env`; without them it uses the subscription), and
    /// what the session's command needs (`Agent::session_env`).
    pub fn spawn_once_env(
        title: &str,
        cwd: &str,
        cmd: &str,
        envs: &[(String, String)],
        session: &SessionEnv,
        on_output: impl Fn() + Send + 'static,
    ) -> Result<Term, String> {
        Self::spawn_with(title, cwd, Some(cmd), false, envs, session, on_output)
    }

    fn spawn_with(
        title: &str,
        cwd: &str,
        cmd: Option<&str>,
        keep_shell: bool,
        envs: &[(String, String)],
        session: &SessionEnv,
        on_output: impl Fn() + Send + 'static,
    ) -> Result<Term, String> {
        let (rows, cols) = (24u16, 80u16);
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())?;
        let term_path = session.path(&path());
        #[cfg(windows)]
        let c = {
            // PowerShell; with a command, it runs it then stays open. An AI missing from the
            // PATH gets a message saying so instead of PowerShell's own error.
            let mut c = CommandBuilder::new("powershell.exe");
            c.arg("-NoLogo");
            if let Some(cmd) = cmd {
                if keep_shell {
                    c.arg("-NoExit");
                }
                let run = match missing_agent(cmd, &term_path, program_in) {
                    Some(ai) => not_found_script(ai),
                    None => cmd.to_string(),
                };
                c.args(["-Command", &run]);
            }
            c
        };
        #[cfg(not(windows))]
        let c = {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let mut c = CommandBuilder::new(&shell);
            match cmd.map(|cmd| session.after_profile(cmd)) {
                Some(cmd) if keep_shell => {
                    c.args([
                        "-l",
                        "-c",
                        &format!("{cmd}; exec {} -l", crate::sessions::shell_quote(&shell)),
                    ]);
                }
                Some(cmd) => {
                    c.args(["-l", "-c", &cmd]);
                }
                None => c.arg("-l"),
            }
            c
        };
        let mut c = c;
        let dir = crate::project::normalize_folder(cwd);
        if dir.is_dir() {
            c.cwd(&dir);
        } else if let Some(h) = dirs::home_dir() {
            c.cwd(h);
        }
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        c.env("PATH", term_path);
        c.env("TERM_PROGRAM", "orchestra");
        // Not the marks of a Claude Code session Orchestra was started from (see sync.rs).
        for k in crate::sync::HOST_SESSION_VARS {
            c.env_remove(k);
        }
        if cmd.is_some() {
            // The agents use the account the person logged in with, not stray API keys.
            for k in crate::sync::API_KEY_VARS {
                c.env_remove(k);
            }
        }
        for (k, v) in envs {
            c.env(k, v);
        }
        for (k, v) in &session.vars {
            c.env(k, v);
        }
        let child = pair.slave.spawn_command(c).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(
            pair.master.take_writer().map_err(|e| e.to_string())?,
        ));
        let parser = Arc::new(Mutex::new(new_parser(rows, cols)));
        let exited = Arc::new(AtomicBool::new(false));
        let (p2, e2, w2) = (parser.clone(), exited.clone(), writer.clone());
        std::thread::Builder::new()
            .name("pty".into())
            .spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            // The parser lock is released before writing the answers.
                            let replies = process(&p2, &buf[..n]);
                            if !replies.is_empty() {
                                let mut w = w2.lock_or_recover();
                                let _ = w.write_all(&replies);
                                let _ = w.flush();
                            }
                            on_output();
                        }
                    }
                }
                e2.store(true, Ordering::Relaxed);
                on_output();
            })
            .map_err(|e| e.to_string())?;
        Ok(Term {
            title: title.to_string(),
            cwd: cwd.to_string(),
            cmd: cmd.map(String::from),
            account: String::new(),
            selection: None,
            pending: None,
            parser,
            writer,
            master: pair.master,
            child,
            exited,
            size: (rows, cols),
        })
    }

    /// The selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        let ((r0, c0), (r1, c1)) = ordered(self.selection?);
        if (r0, c0) == (r1, c1) {
            return None;
        }
        Some(self.with_screen(|s| s.contents_between(r0, c0, r1, c1 + 1)))
    }

    pub fn write(&mut self, bytes: &[u8]) {
        self.selection = None;
        // Typing brings the view back to the live screen.
        self.parser.lock_or_recover().screen_mut().set_scrollback(0);
        let mut w = self.writer.lock_or_recover();
        let _ = w.write_all(bytes);
        let _ = w.flush();
    }

    /// Paste text, wrapped in bracketed-paste markers when the program asked for them.
    pub fn paste(&mut self, text: &str) {
        let bracketed = self.parser.lock_or_recover().screen().bracketed_paste();
        let text = text.replace("\r\n", "\n").replace('\n', "\r");
        if bracketed {
            self.write(format!("\x1b[200~{text}\x1b[201~").as_bytes());
        } else {
            self.write(text.as_bytes());
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let (rows, cols) = (rows.max(2), cols.max(10));
        if (rows, cols) == self.size {
            return;
        }
        self.size = (rows, cols);
        self.parser.lock_or_recover().set_size(nz(rows), nz(cols));
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    pub fn with_screen<R>(&self, f: impl FnOnce(&vt100::Screen) -> R) -> R {
        f(self.parser.lock_or_recover().screen())
    }

    /// The mouse wheel over cell (row, col), `lines` > 0 going up. A program that tracks
    /// the mouse (Claude Code does) gets the wheel and scrolls itself; one on the alternate
    /// screen without it gets arrow keys, like in most terminals; otherwise our history moves.
    pub fn wheel(&mut self, lines: i32, row: u16, col: u16) {
        let (mode, enc, alt) = self.with_screen(|s| {
            (
                s.mouse_protocol_mode(),
                s.mouse_protocol_encoding(),
                s.alternate_screen(),
            )
        });
        match wheel_bytes(
            mode != vt100::MouseProtocolMode::None,
            enc == vt100::MouseProtocolEncoding::Sgr,
            alt,
            lines,
            row,
            col,
        ) {
            Some(out) => {
                let mut w = self.writer.lock_or_recover();
                let _ = w.write_all(&out);
                let _ = w.flush();
            }
            None => self.scroll(lines),
        }
    }

    /// Move through the history: positive goes back in time.
    pub fn scroll(&mut self, rows: i32) {
        self.selection = None;
        let mut p = self.parser.lock_or_recover();
        let cur = p.screen().scrollback() as i32;
        p.screen_mut().set_scrollback((cur + rows).max(0) as usize);
    }

    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    /// The whole screen as text (for "copy").
    pub fn text(&self) -> String {
        self.with_screen(|s| s.contents())
    }
}

/// A selection from its start to its end, whichever way it was dragged.
pub fn ordered(sel: ((u16, u16), (u16, u16))) -> ((u16, u16), (u16, u16)) {
    if sel.0 <= sel.1 { sel } else { (sel.1, sel.0) }
}

/// What to run to bring a saved terminal back: agents resume their conversation
/// (`claude --resume <id>` keeps its id; a plain `claude` continues the folder's latest one).
/// None: a plain shell, also for a command meant to run once.
pub fn restore_cmd(cmd: Option<&str>) -> Option<String> {
    let c = cmd?.trim();
    if runs_once(c) {
        return None;
    }
    let first = c.split_whitespace().next().unwrap_or("");
    Some(match first {
        "claude" if c.contains("--resume") || c.contains("--continue") => c.to_string(),
        "claude" => "claude --continue".to_string(),
        "codex" if c.starts_with("codex resume") => c.to_string(),
        "codex" => "codex resume --last".to_string(),
        // Their last conversation, with its model, rather than its first message sent again.
        "opencode" if !c.contains("--session") => "opencode --continue".to_string(),
        "qwen" if !c.contains("--resume") => "qwen --continue".to_string(),
        "kimi" if !c.contains("--session") => "kimi --continue".to_string(),
        "kiro-cli" if !c.contains("--resume") && !c.contains("login") => {
            "kiro-cli chat --resume".to_string()
        }
        _ => c.to_string(),
    })
}

/// Signing in or installing: running it again at the next start would open the browser or
/// reinstall unasked (and `claude auth login` isn't a conversation to continue).
fn runs_once(cmd: &str) -> bool {
    cmd == crate::claude_account::LOGIN_COMMAND
        || ["codex login", "kimi login", "kiro-cli login", "opencode auth login"].contains(&cmd)
        || [
            "gh auth login",
            "curl ",
            "brew install ",
            "npm install ",
            "uv tool install ",
        ]
        .iter()
        .any(|start| cmd.starts_with(start))
}

impl Term {
    /// Stop the shell and everything it started (claude, node, a build…), not only the
    /// shell: otherwise they keep running after Orchestra, and on Windows they hold its
    /// files, which then can't be replaced or uninstalled.
    pub fn stop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        if let Some(pid) = self.child.process_id() {
            let _ = crate::proc::command(tree_kill_program())
                .args(tree_kill_args(pid))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
        let _ = self.child.kill();
    }
}

/// Windows: `taskkill /F /T` ends the process and its whole tree. Elsewhere the shell leads
/// its own session in the pseudo-terminal (portable-pty calls setsid), so its process group
/// holds what it ran: `kill -TERM -- -<pid>` reaches all of it.
fn tree_kill_program() -> &'static str {
    if cfg!(windows) { "taskkill" } else { "kill" }
}

fn tree_kill_args(pid: u32) -> Vec<String> {
    if cfg!(windows) {
        vec!["/F".into(), "/T".into(), "/PID".into(), pid.to_string()]
    } else {
        vec!["-TERM".into(), "--".into(), format!("-{pid}")]
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod stop_tests {
    #[test]
    fn the_whole_tree_is_named() {
        let a = super::tree_kill_args(4242);
        if cfg!(windows) {
            assert_eq!(a, ["/F", "/T", "/PID", "4242"]);
        } else {
            assert_eq!(a, ["-TERM", "--", "-4242"]);
        }
    }

    /// A shell that started a long command: stopping the terminal ends that command too.
    #[cfg(unix)]
    #[test]
    fn stopping_ends_what_the_shell_started() {
        let dir = std::env::temp_dir().join(format!("orchestra-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pidfile = dir.join("pid");
        let cmd = format!("sleep 60 & echo $! > '{}'; wait", pidfile.display());
        let mut t =
            super::Term::spawn_once("test", &dir.display().to_string(), &cmd, || {}).unwrap();
        let mut pid = String::new();
        for _ in 0..100 {
            pid = std::fs::read_to_string(&pidfile)
                .unwrap_or_default()
                .trim()
                .to_string();
            if !pid.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!pid.is_empty(), "the command didn't start");
        let alive = |p: &str| {
            std::process::Command::new("kill")
                .args(["-0", p])
                .status()
                .is_ok_and(|s| s.success())
        };
        assert!(alive(&pid));
        t.stop();
        let mut gone = false;
        for _ in 0..40 {
            if !alive(&pid) {
                gone = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(gone, "sleep {pid} still runs after stop()");
    }
}

/// What the wheel sends to the program: mouse events when it tracks the mouse (SGR or
/// classic encoding), arrow keys on the alternate screen; None: move our own history.
pub fn wheel_bytes(
    tracking: bool,
    sgr: bool,
    alt: bool,
    lines: i32,
    row: u16,
    col: u16,
) -> Option<Vec<u8>> {
    let n = lines.unsigned_abs().min(10);
    let mut out = Vec::new();
    if tracking {
        let button = if lines > 0 { 64u8 } else { 65u8 };
        let (x, y) = (col as u32 + 1, row as u32 + 1);
        for _ in 0..n {
            if sgr {
                out.extend_from_slice(format!("\x1b[<{button};{x};{y}M").as_bytes());
            } else {
                out.extend_from_slice(b"\x1b[M");
                out.push(32 + button);
                out.push((32 + x).min(255) as u8);
                out.push((32 + y).min(255) as u8);
            }
        }
        Some(out)
    } else if alt {
        for _ in 0..n {
            out.extend_from_slice(if lines > 0 { b"\x1b[A" } else { b"\x1b[B" });
        }
        Some(out)
    } else {
        None
    }
}

/// The bytes a key sends, as xterm does. `app_cursor`: the program asked for the
/// "application" arrow keys (`ESC O A` instead of `ESC [ A`).
pub fn key_bytes(
    key: egui_keys::Key,
    ctrl: bool,
    alt: bool,
    shift: bool,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    use egui_keys::Key as K;
    let arrow = |c: char| {
        let mods = 1 + (shift as u8) + 2 * (alt as u8) + 4 * (ctrl as u8);
        if mods > 1 {
            format!("\x1b[1;{mods}{c}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let b: Vec<u8> = match key {
        K::Enter => {
            if alt || shift {
                // Newline inside the prompt (Claude Code: Option+Entrée).
                b"\x1b\r".to_vec()
            } else {
                b"\r".to_vec()
            }
        }
        K::Tab => {
            if shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        K::Backspace => {
            if alt {
                b"\x1b\x7f".to_vec()
            } else {
                b"\x7f".to_vec()
            }
        }
        K::Escape => b"\x1b".to_vec(),
        K::ArrowUp => arrow('A'),
        K::ArrowDown => arrow('B'),
        K::ArrowRight => arrow('C'),
        K::ArrowLeft => arrow('D'),
        K::Home => b"\x1b[H".to_vec(),
        K::End => b"\x1b[F".to_vec(),
        K::PageUp => b"\x1b[5~".to_vec(),
        K::PageDown => b"\x1b[6~".to_vec(),
        K::Delete => b"\x1b[3~".to_vec(),
        K::Insert => b"\x1b[2~".to_vec(),
        other if ctrl => {
            // Ctrl+letter → 0x01..0x1a.
            let name = other.name();
            let c = name.chars().next()?;
            if name.len() == 1 && c.is_ascii_alphabetic() {
                vec![(c.to_ascii_uppercase() as u8) - b'A' + 1]
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(b)
}

/// Re-exported so the key table above can be tested without a window.
pub mod egui_keys {
    pub use eframe::egui::Key;
}

/// A colour of the 256-colour palette, as RGB.
pub fn palette(i: u8, dark: bool) -> (u8, u8, u8) {
    const BASE_DARK: [(u8, u8, u8); 16] = [
        (40, 40, 40),
        (229, 83, 75),
        (110, 190, 112),
        (230, 190, 90),
        (88, 150, 230),
        (190, 120, 220),
        (80, 190, 200),
        (210, 210, 210),
        (110, 110, 110),
        (255, 120, 110),
        (140, 220, 140),
        (250, 215, 120),
        (120, 175, 255),
        (215, 150, 240),
        (110, 215, 225),
        (245, 245, 245),
    ];
    const BASE_LIGHT: [(u8, u8, u8); 16] = [
        (30, 30, 30),
        (200, 40, 40),
        (40, 140, 60),
        (170, 120, 0),
        (30, 90, 200),
        (150, 60, 180),
        (20, 140, 150),
        (190, 190, 190),
        (100, 100, 100),
        (230, 70, 60),
        (60, 170, 80),
        (200, 150, 20),
        (60, 120, 230),
        (180, 90, 210),
        (40, 170, 180),
        (250, 250, 250),
    ];
    match i {
        0..=15 => {
            if dark {
                BASE_DARK[i as usize]
            } else {
                BASE_LIGHT[i as usize]
            }
        }
        16..=231 => {
            let n = i - 16;
            let v = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
            (v(n / 36), v((n / 6) % 6), v(n % 6))
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            (g, g, g)
        }
    }
}

#[cfg(test)]
mod missing_agent_tests {
    use super::{missing_agent, not_found_script};
    use crate::setup::Ai;
    use std::path::Path;

    fn path(dirs: &[&str]) -> String {
        std::env::join_paths(dirs)
            .unwrap()
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn an_agent_off_the_path_is_named() {
        let p = path(&["/a", "/b"]);
        let has_codex = |d: &Path, prog: &str| d == Path::new("/b") && prog == "codex";
        assert_eq!(
            missing_agent("claude --continue", &p, has_codex),
            Some(Ai::ClaudeCode)
        );
        assert_eq!(missing_agent("codex resume --last", &p, has_codex), None);
        assert_eq!(missing_agent("agy", &p, has_codex), Some(Ai::Antigravity));
        // Variables set in front of the program are skipped.
        assert_eq!(
            missing_agent("RTK_DB_PATH='/x' claude -p", &p, has_codex),
            Some(Ai::ClaudeCode)
        );
        // An empty PATH finds nothing.
        assert_eq!(missing_agent("vibe", "", |_, _| true), Some(Ai::Vibe));
    }

    #[test]
    fn other_commands_are_left_alone() {
        let none = |_: &Path, _: &str| false;
        assert_eq!(missing_agent("git status", "/a", none), None);
        assert_eq!(missing_agent("claudette", "/a", none), None);
        assert_eq!(missing_agent("", "/a", none), None);
    }

    #[test]
    fn the_message_is_valid_powershell() {
        let s = not_found_script(Ai::ClaudeCode);
        assert!(s.starts_with("Write-Host '"));
        assert!(s.contains("claude"));
        assert!(s.contains("Claude Code"));
        // Each quote of the text is doubled inside PowerShell's single quotes.
        let body: String = s
            .split("Write-Host ")
            .filter(|l| !l.is_empty())
            .map(|l| {
                let l = l.trim_end_matches("; ");
                let inner = l
                    .strip_prefix('\'')
                    .and_then(|l| l.strip_suffix("' -ForegroundColor Yellow"))
                    .expect("one quoted line");
                inner.replace("''", "")
            })
            .collect();
        assert!(!body.contains('\''));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_keys::Key;

    /// Orchestra started from a Claude Code session: the programs of its terminals don't
    /// get that session's marks (Claude Code would save no transcript), the rest stays.
    #[cfg(not(windows))]
    #[test]
    fn terminals_lose_the_marks_of_a_claude_code_session_around_orchestra() {
        // SAFETY: no other test reads or writes these variables.
        unsafe {
            std::env::set_var("CLAUDE_CODE_CHILD_SESSION", "1");
            std::env::set_var("ORCHESTRA_TEST_KEPT", "garde");
        }
        let t = Term::spawn_once("env", "", "echo \"[${CLAUDE_CODE_CHILD_SESSION-absente}] [${ORCHESTRA_TEST_KEPT-perdue}]\"; sleep 1", || {}).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !t.text().contains("] [") && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let text = t.text();
        assert!(text.contains("[absente] [garde]"), "{text}");
    }

    /// The session's variables reach its command, even when the login shell's profile
    /// exports them again or rebuilds the PATH (here, a home of its own whose .zprofile does
    /// both); its folder comes first in the PATH.
    #[cfg(unix)]
    #[test]
    fn a_session_keeps_its_environment_after_the_profile() {
        let home = std::env::temp_dir().join(format!("orch-env-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&home).unwrap();
        let profile = "export VIBE_HOME=/du/profil\nexport PATH=/usr/bin:/bin\n";
        for f in [".zprofile", ".profile"] {
            std::fs::write(home.join(f), profile).unwrap();
        }
        let session = SessionEnv {
            vars: vec![("VIBE_HOME", "/de la session/l'IA $x".to_string())],
            path_first: Some("/premier dossier".into()),
        };
        let envs = ["HOME", "ZDOTDIR"].map(|k| (k.to_string(), home.display().to_string()));
        let t = Term::spawn_once_env(
            "env",
            "",
            "printf '[%s]\\n[%s]\\n' \"$VIBE_HOME\" \"${PATH%%:*}\"; sleep 1",
            &envs,
            &session,
            || {},
        )
        .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !t.text().contains("[/premier") && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let text = t.text();
        let _ = std::fs::remove_dir_all(&home);
        assert!(text.contains("[/de la session/l'IA $x]\n[/premier dossier]"), "{text}");
        // The command shown and restored is the session's own, without any variable.
        assert!(t.cmd.as_deref().is_some_and(|c| c.starts_with("printf ")));
    }

    #[test]
    fn keys() {
        assert_eq!(
            key_bytes(Key::Enter, false, false, false, false),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            key_bytes(Key::Tab, false, false, true, false),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowUp, false, false, false, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowUp, false, false, false, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowLeft, false, true, false, false),
            Some(b"\x1b[1;3D".to_vec())
        );
        assert_eq!(key_bytes(Key::C, true, false, false, false), Some(vec![3]));
        assert_eq!(key_bytes(Key::C, false, false, false, false), None);
    }

    #[test]
    fn restore() {
        assert_eq!(restore_cmd(None), None);
        // Signing in and installing aren't done again: a plain shell comes back.
        for once in [
            crate::claude_account::LOGIN_COMMAND,
            "codex login",
            "gh auth login",
        ] {
            assert_eq!(restore_cmd(Some(once)), None, "{once}");
        }
        // Every install Orchestra can start, whatever the machine has.
        for ai in crate::setup::Ai::ALL {
            for tool in ["npm", "brew", "uv", ""] {
                if let Some(crate::setup::Install::Run(cmd, _)) =
                    crate::setup::install_plan(ai, |c| c == tool)
                {
                    assert_eq!(restore_cmd(Some(&cmd)), None, "{cmd}");
                }
            }
        }
        assert_eq!(
            restore_cmd(Some("claude")).as_deref(),
            Some("claude --continue")
        );
        assert_eq!(
            restore_cmd(Some("claude --resume abc")).as_deref(),
            Some("claude --resume abc")
        );
        assert_eq!(
            restore_cmd(Some("codex")).as_deref(),
            Some("codex resume --last")
        );
        assert_eq!(
            restore_cmd(Some("codex resume x")).as_deref(),
            Some("codex resume x")
        );
        assert_eq!(ordered(((3, 1), (1, 5))), ((1, 5), (3, 1)));
    }

    /// The answers to the program's queries carry the cursor where the query was read, even
    /// with more text after it in the same chunk or a query cut between two chunks.
    #[test]
    fn queries_get_their_answer() {
        let p = Mutex::new(new_parser(24, 80));
        assert_eq!(process(&p, b"\x1b[6n"), b"\x1b[1;1R");
        assert_eq!(process(&p, b"\x1b[3;5Hab\x1b[6nplus loin"), b"\x1b[3;7R");
        assert_eq!(process(&p, b"\x1b[2;2H\x1b["), b"");
        assert_eq!(process(&p, b"6n"), b"\x1b[2;2R");
        assert_eq!(process(&p, b"\x1b[?6n\x1b[5n"), b"\x1b[?2;2R\x1b[0n");
        // Asked twice, answered twice; anything else stays silent.
        assert_eq!(process(&p, b"\x1b[6n\x1b[6n"), b"\x1b[2;2R\x1b[2;2R");
        assert_eq!(process(&p, b"\x1b[0m\x1b[2J\x1b[1n\x1b[>6n"), b"");
    }

    /// "What terminal are you?" gets an answer in both forms, and a reset (ESC c, no
    /// bracket) or an unknown parameter stays silent.
    #[test]
    fn identification_gets_its_answer() {
        let p = Mutex::new(new_parser(24, 80));
        assert_eq!(process(&p, b"\x1b[c"), b"\x1b[?1;2c");
        assert_eq!(process(&p, b"ab\x1b[0cplus"), b"\x1b[?1;2c");
        assert_eq!(process(&p, b"\x1b[>c\x1b[>0c"), b"\x1b[>0;10;1c\x1b[>0;10;1c");
        assert_eq!(process(&p, b"\x1b["), b"");
        assert_eq!(process(&p, b"c\x1b[6n"), b"\x1b[?1;2c\x1b[1;7R");
        assert_eq!(process(&p, b"\x1bc\x1b[1c\x1b[=c\x1b[?c"), b"");
    }

    /// A program that asks where the cursor is gets its answer through the pseudo-terminal,
    /// as PowerShell does under ConPTY before showing its prompt.
    #[cfg(unix)]
    #[test]
    fn a_program_gets_the_cursor_position() {
        let t = Term::spawn_once(
            "dsr",
            "",
            "printf '\\rab\\033[6n'; IFS= read -rs -d R pos; printf '\\n<%s>' \"$(printf '%s' \"$pos\" | tr -d '\\033')\"; sleep 1",
            || {},
        )
        .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !t.text().contains('>') && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let text = t.text();
        assert!(text.contains(";3>") && text.contains("<["), "{text}");
    }

    #[test]
    fn colours() {
        assert_eq!(palette(16, true), (0, 0, 0));
        assert_eq!(palette(231, true), (255, 255, 255));
        assert_eq!(palette(232, true), (8, 8, 8));
    }

    #[test]
    fn shell_runs_in_a_pty() {
        let dir = std::env::temp_dir();
        // PowerShell has no printf.
        let cmd = if cfg!(windows) {
            "Write-Output ('bonjour ' + 'tableau'); exit 0"
        } else {
            "printf 'bonjour %s' tableau; exit 0"
        };
        let mut t = Term::spawn(
            "test",
            &dir.display().to_string(),
            Some(cmd),
            || {},
        )
        .unwrap();
        t.resize(10, 40);
        let start = std::time::Instant::now();
        let patience = if cfg!(windows) { 60 } else { 5 };
        while !t.text().contains("bonjour tableau") && start.elapsed().as_secs() < patience {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            t.text().contains("bonjour tableau"),
            "écran : {:?}",
            t.text()
        );
        t.write(b"exit\r");
    }
}

/// Run by the CI on a Windows runner (`cargo test conpty`).
#[cfg(all(test, windows))]
mod conpty_tests {
    use super::Term;
    use std::time::{Duration, Instant};

    /// Waits for a line of the screen that `wanted` accepts. The first PowerShell of a
    /// fresh runner can take many seconds to start.
    fn wait_for_line(t: &Term, wanted: impl Fn(&str) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(60) {
            if t.text().lines().any(|l| wanted(l.trim_end())) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// ConPTY shows nothing until the terminal says where its cursor is: PowerShell's
    /// prompt on the screen proves the answer went through, then a typed command that the
    /// shell reads it.
    #[test]
    fn powershell_shows_its_prompt_under_conpty() {
        // A folder with a short name: the prompt stays on one line of 80 columns.
        let root = format!(
            "{}\\",
            std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
        );
        let mut t = Term::spawn("conpty", &root, None, || {}).unwrap();
        let prompt = |l: &str| l.starts_with("PS ") && l.ends_with('>');
        assert!(
            wait_for_line(&t, prompt),
            "no PowerShell prompt, screen: {:?}",
            t.text()
        );
        // The typed line doesn't hold the word: only PowerShell's output does.
        t.write(b"Write-Output ('con' + 'pty-ok')\r");
        assert!(
            wait_for_line(&t, |l| l == "conpty-ok"),
            "the command didn't run, screen: {:?}",
            t.text()
        );
        println!("{}", t.text());
    }
}

#[cfg(all(test, unix))]
mod wheel_tests {
    use super::*;

    fn wait_for(t: &Term, needle: &str) -> bool {
        for _ in 0..60 {
            if t.text().contains(needle) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn wheel_goes_to_a_program_that_tracks_the_mouse() {
        assert_eq!(
            wheel_bytes(true, true, false, 2, 2, 3).unwrap(),
            b"\x1b[<64;4;3M\x1b[<64;4;3M".to_vec()
        );
        assert_eq!(
            wheel_bytes(true, false, false, -1, 0, 0).unwrap(),
            vec![0x1b, b'[', b'M', 32 + 65, 33, 33]
        );
        assert_eq!(
            wheel_bytes(false, false, true, -2, 0, 0).unwrap(),
            b"\x1b[B\x1b[B".to_vec()
        );
        assert!(wheel_bytes(false, false, false, 3, 0, 0).is_none());
    }

    #[test]
    fn wheel_moves_history_otherwise() {
        let dir = std::env::temp_dir().display().to_string();
        let mut t = Term::spawn("t", &dir, Some("seq 1 200"), || {}).unwrap();
        assert!(wait_for(&t, "200"));
        t.wheel(5, 0, 0);
        assert_eq!(t.with_screen(|s| s.scrollback()), 5);
    }

    /// Reopened with the app: the conversation goes on, its first message isn't sent again.
    #[test]
    fn the_other_ais_go_on_with_their_last_conversation() {
        let again = |c: &str| restore_cmd(Some(c));
        assert_eq!(
            again("opencode --standalone --prompt 'Fais x'").as_deref(),
            Some("opencode --continue")
        );
        assert_eq!(again("opencode --session ses_1").as_deref(), Some("opencode --session ses_1"));
        assert_eq!(again("qwen -i 'Fais x'").as_deref(), Some("qwen --continue"));
        assert_eq!(again("kimi").as_deref(), Some("kimi --continue"));
        assert_eq!(again("kiro-cli chat 'Fais x'").as_deref(), Some("kiro-cli chat --resume"));
        for login in ["kimi login", "kiro-cli login", "opencode auth login"] {
            assert_eq!(again(login), None, "{login}");
        }
    }
}
