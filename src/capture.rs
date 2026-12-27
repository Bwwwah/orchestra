//! Turns an HTML page of a Design session into a PNG picture, with a browser already on this
//! computer (Chrome, Edge or Brave), started without a window: the MCP tool `capture_page`. For
//! the sessions that have neither FigCraft nor VectorCraft.
//!
//! The page is written by an AI, and the browser runs out of the session's own limits: it must
//! give the page nothing the session hasn't. So the browser:
//! - has a profile of its own, empty, removed afterwards: never the person's;
//! - sends everything, this computer's own addresses included, to a small server of Orchestra
//!   (`Shelf`), which only gives the files of the session's drawing folder (`mockups::WORK_DIR`,
//!   links refused) and refuses the rest. The page itself comes from there: a browser that
//!   wouldn't obey shows nothing. A page of the web can't open a file of the disk.
//!
//! The browser is driven by its DevTools: Brave ignores `--screenshot`.

use crate::mockups::WORK_DIR;
use base64::Engine as _;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The address of the pages: a name that never exists on the network (RFC 2606).
const SITE: &str = "http://maquette.invalid/";
/// A capture that takes longer is given up.
const LIMIT: Duration = Duration::from_secs(30);
/// The height of the window the page is laid out in (`100vh`); the picture takes all the page.
const WINDOW_HEIGHT: u32 = 900;
/// The biggest file given to a page, and the longest request read from the browser.
const FILE_MAX: u64 = 30 * 1024 * 1024;
const REQUEST_MAX: u64 = 16 * 1024;
/// The most addresses named in what is said of a page.
const NAMED: usize = 5;

/// Where the browsers that can be used may be, the preferred one first.
fn places() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        let home = dirs::home_dir().unwrap_or_default();
        for name in ["Google Chrome", "Microsoft Edge", "Brave Browser"] {
            for root in [Path::new("/Applications"), &home.join("Applications")] {
                out.push(root.join(format!("{name}.app/Contents/MacOS/{name}")));
            }
        }
    } else if cfg!(windows) {
        for file in [
            "Google/Chrome/Application/chrome.exe",
            "Microsoft/Edge/Application/msedge.exe",
            "BraveSoftware/Brave-Browser/Application/brave.exe",
        ] {
            for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
                out.extend(std::env::var_os(root).map(|r| Path::new(&r).join(file)));
            }
        }
    } else {
        for name in ["google-chrome", "google-chrome-stable", "microsoft-edge", "microsoft-edge-stable", "brave-browser", "brave"] {
            out.extend(["/usr/bin", "/usr/local/bin", "/snap/bin"].map(|d| Path::new(d).join(name)));
        }
    }
    out
}

/// The browser `capture` starts; None: none that can be used is on this computer.
pub fn browser() -> Option<PathBuf> {
    places().into_iter().find(|p| p.is_file())
}

/// A picture made of a page.
#[derive(Debug)]
pub struct Shot {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// What the page asked for and didn't get, or what is cut: said to the AI.
    pub notes: Vec<String>,
}

/// The picture of the HTML page at `path`, in the drawing folder of the session's folder `root`,
/// laid out `width` pixels wide and taken in its whole height. It is written beside the page,
/// under its name in `.png`; its path from `root` comes first. Blocks for a few seconds.
pub fn capture(browser: &Path, root: &Path, path: &str, width: u32) -> Result<(String, Shot), String> {
    if !crate::mockups::WIDTHS.contains(&width) {
        let (min, max) = (crate::mockups::WIDTHS.start(), crate::mockups::WIDTHS.end());
        return Err(format!("`width` goes from {min} to {max} pixels, not {width}"));
    }
    let page = crate::mockups::inside(root, path)?;
    let folder = std::fs::canonicalize(root)
        .map_err(|e| format!("session folder: {e}"))?
        .join(WORK_DIR);
    let html = page.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    let name = page
        .strip_prefix(&folder)
        .ok()
        .filter(|_| html)
        .ok_or_else(|| format!("« {path} » is not an HTML page of the folder {WORK_DIR}"))?;
    let shelf = Shelf::open(&folder).map_err(|e| format!("could not serve the page: {e}"))?;
    let shot = shoot(browser, &shelf, &address(name), width)?;
    let image = page.with_extension("png");
    // Renamed over what is there: a link under that name is replaced, never followed.
    let part = folder.join(format!("{}.part", crate::model::new_id()));
    let kept = std::fs::write(&part, &shot.png).and_then(|()| std::fs::rename(&part, &image));
    if let Err(e) = kept {
        let _ = std::fs::remove_file(&part);
        return Err(format!("could not write the picture: {e}"));
    }
    let image = Path::new(WORK_DIR).join(name).with_extension("png");
    Ok((image.to_string_lossy().replace('\\', "/"), shot))
}

/// The address of the file `name` of the drawing folder.
fn address(name: &Path) -> String {
    let mut out = SITE.to_string();
    for (i, part) in name.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        for b in part.to_string_lossy().bytes() {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                out.push(b as char);
            } else {
                out += &format!("%{b:02X}");
            }
        }
    }
    out
}

/// `%C3%A9` read back as the bytes it stands for.
fn decoded(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let hex = [bytes.next()?, bytes.next()?];
        out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
    }
    String::from_utf8(out).ok()
}

/// The server the browser sends everything to, as its proxy, until dropped.
struct Shelf {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Shelf {
    fn open(folder: &Path) -> std::io::Result<Shelf> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, folder) = (stop.clone(), folder.to_path_buf());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let folder = folder.clone();
                std::thread::spawn(move || {
                    let _ = answer(stream, &folder);
                });
            }
        });
        Ok(Shelf { port, stop })
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the thread that waits for a connection.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

/// Reads one request of the browser and answers it.
fn answer(mut stream: TcpStream, folder: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut request = Vec::new();
    let mut byte = [0u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut byte)?;
        if n == 0 || request.len() as u64 > REQUEST_MAX {
            return Ok(());
        }
        request.extend_from_slice(&byte[..n]);
    }
    let request = String::from_utf8_lossy(&request);
    let (status, kind, body) = match given(folder, request.lines().next().unwrap_or_default()) {
        Ok((kind, body)) => ("200 OK", kind, body),
        Err(status) => (status, "text/plain", Vec::new()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    stream.flush()
}

/// What the first line of a request gets: a file of `folder`, asked for at `SITE`. Err: the
/// status that refuses it.
fn given(folder: &Path, line: &str) -> Result<(&'static str, Vec<u8>), &'static str> {
    const REFUSED: &str = "403 Forbidden";
    const ABSENT: &str = "404 Not Found";
    let mut words = line.split_whitespace();
    // An address in full, as sent to a proxy; `CONNECT` (https, web sockets) has none.
    let (Some("GET"), Some(url)) = (words.next(), words.next()) else {
        return Err(REFUSED);
    };
    let path = url.strip_prefix(SITE).ok_or(REFUSED)?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = decoded(path).ok_or(ABSENT)?;
    let file = crate::mockups::inside(folder, &path).map_err(|_| ABSENT)?;
    let mut body = Vec::new();
    let read = std::fs::File::open(&file).and_then(|f| f.take(FILE_MAX).read_to_end(&mut body));
    read.map_err(|_| ABSENT)?;
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    let kind = match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    };
    Ok((kind, body))
}

/// The options the browser is started with, its proxy at `port`.
fn options(profile: &Path, port: u16) -> Vec<String> {
    let mut out: Vec<String> = [
        "--headless=new",
        "--remote-debugging-port=0",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-default-apps",
        "--disable-extensions",
        "--disable-sync",
        "--disable-breakpad",
        "--mute-audio",
        "--hide-scrollbars",
        // Never the person's keychain.
        "--use-mock-keychain",
        "--password-store=basic",
        // This computer's own addresses go to the proxy too, which they don't by default.
        "--proxy-bypass-list=<-loopback>",
        // No name is looked up either, and no call (WebRTC) leaves beside the proxy.
        "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
        "--webrtc-ip-handling-policy=disable_non_proxied_udp",
    ]
    .map(String::from)
    .to_vec();
    out.push(format!("--proxy-server=http://127.0.0.1:{port}"));
    out.push(format!("--user-data-dir={}", profile.display()));
    out.push("about:blank".into());
    out
}

/// The browser started, stopped when dropped, with its profile.
struct Running {
    child: std::process::Child,
    profile: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Its helpers end just after it, and may still write there.
        for _ in 0..20 {
            match std::fs::remove_dir_all(&self.profile) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                _ => break,
            }
        }
    }
}

fn shoot(browser: &Path, shelf: &Shelf, url: &str, width: u32) -> Result<Shot, String> {
    let until = Instant::now() + LIMIT;
    let profile = std::env::temp_dir().join(format!("orchestra-capture-{}", crate::model::new_id()));
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let started = crate::proc::command(browser)
        .args(options(&profile, shelf.port))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut running = match started {
        Ok(child) => Running { child, profile },
        Err(e) => {
            let _ = std::fs::remove_dir_all(&profile);
            return Err(format!("the browser doesn't start: {e}"));
        }
    };
    let mut tab = Tab::open(&mut running, until)?;
    tab.shoot(url, width)
}

/// Said of a page that leaves for another one.
const MOVED: &str = "the page went to another address: keep a single page, without redirection";

/// Whether the browser failed a script because the page left while it ran.
fn left(error: &str) -> bool {
    let error = error.to_lowercase();
    error.contains("target navigated") || error.contains("execution context")
}

/// The browser's page, driven through its DevTools.
struct Tab {
    socket: tungstenite::WebSocket<TcpStream>,
    session: String,
    last: u64,
    until: Instant,
    loaded: bool,
    /// The addresses asked for elsewhere, and the files of the folder that aren't there.
    outside: Vec<String>,
    missing: Vec<String>,
}

impl Tab {
    fn open(running: &mut Running, until: Instant) -> Result<Tab, String> {
        // Written by the browser once it listens: the port, then the path.
        let file = running.profile.join("DevToolsActivePort");
        let (port, path) = loop {
            let said = std::fs::read_to_string(&file).unwrap_or_default();
            let mut lines = said.lines();
            if let (Some(Ok(port)), Some(path)) = (lines.next().map(str::parse::<u16>), lines.next()) {
                break (port, path.to_string());
            }
            if let Ok(Some(status)) = running.child.try_wait() {
                return Err(format!("the browser stopped at once ({status})"));
            }
            if Instant::now() > until {
                return Err("the browser doesn't answer".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
        let wait = |t| stream.set_read_timeout(Some(t)).map_err(|e| e.to_string());
        wait(Duration::from_secs(5))?;
        let (socket, _) = tungstenite::client(format!("ws://127.0.0.1:{port}{path}"), stream.try_clone().map_err(|e| e.to_string())?)
            .map_err(|e| format!("the browser can't be driven: {e}"))?;
        // Short: `read` looks at the deadline in between.
        wait(Duration::from_millis(200))?;
        let mut tab = Tab {
            socket,
            session: String::new(),
            last: 0,
            until,
            loaded: false,
            outside: Vec::new(),
            missing: Vec::new(),
        };
        let target = tab.call("Target.createTarget", json!({"url": "about:blank"}))?;
        let attached = tab.call(
            "Target.attachToTarget",
            json!({"targetId": target["targetId"], "flatten": true}),
        )?;
        tab.session = attached["sessionId"].as_str().unwrap_or_default().to_string();
        Ok(tab)
    }

    fn shoot(&mut self, url: &str, width: u32) -> Result<Shot, String> {
        self.call("Page.enable", json!({}))?;
        self.call("Network.enable", json!({}))?;
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({"width": width, "height": WINDOW_HEIGHT, "deviceScaleFactor": 1, "mobile": false}),
        )?;
        // Calls again (see `options`): the option's name depends on the browser, so they are
        // taken away from every frame of the page too, before any of its scripts.
        let no_calls = "for (const n of ['RTCPeerConnection', 'webkitRTCPeerConnection']) delete window[n]";
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({"source": no_calls}))?;
        self.loaded = false;
        let went = self.call("Page.navigate", json!({"url": url}))?;
        if let Some(e) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
            return Err(format!("the page can't be opened: {e}"));
        }
        while !self.loaded {
            self.read()?;
        }
        // The fonts, then what the page draws once loaded.
        let settled = "document.fonts.ready.then(() => new Promise(r => setTimeout(r, 300)))";
        self.call("Runtime.evaluate", json!({"expression": settled, "awaitPromise": true}))
            .map_err(|e| if left(&e) { MOVED.into() } else { e })?;
        let tree = self.call("Page.getFrameTree", json!({}))?;
        let now = tree["frameTree"]["frame"]["url"].as_str().unwrap_or_default();
        if now != url || !tree["frameTree"]["frame"]["unreachableUrl"].is_null() {
            return Err(MOVED.into());
        }
        let size = self.call("Page.getLayoutMetrics", json!({}))?;
        let side = |name: &str| size["cssContentSize"][name].as_f64().unwrap_or(0.0).ceil() as u32;
        let (wide, height) = (side("width"), side("height").max(1));
        if height > crate::previews::MAX_SIDE {
            return Err(format!(
                "the page is {height} pixels high, {} at most: make it shorter",
                crate::previews::MAX_SIDE
            ));
        }
        let taken = self.call(
            "Page.captureScreenshot",
            json!({"format": "png", "captureBeyondViewport": true,
                "clip": {"x": 0, "y": 0, "width": width, "height": height, "scale": 1}}),
        )?;
        let png = base64::engine::general_purpose::STANDARD
            .decode(taken["data"].as_str().unwrap_or_default())
            .map_err(|e| format!("the browser gave a damaged picture: {e}"))?;
        if !crate::clip::is_real_png(&png) {
            return Err("the browser gave no picture".into());
        }
        if !crate::previews::fits(&png) {
            return Err(format!(
                "the picture is too large, {} MB at most: make the page smaller",
                crate::previews::MAX_BYTES / (1024 * 1024)
            ));
        }
        let mut notes = Vec::new();
        if wide > width {
            notes.push(format!("the page is {wide} pixels wide: what goes past {width} is cut"));
        }
        for (what, list) in [
            ("not loaded, a page has no network", &self.outside),
            ("not found in the drawing folder", &self.missing),
        ] {
            if !list.is_empty() {
                let more = if list.len() > NAMED { "…" } else { "" };
                notes.push(format!("{what}: {}{more}", list[..list.len().min(NAMED)].join(", ")));
            }
        }
        Ok(Shot { png, width, height, notes })
    }

    /// Asks the browser for `method` and waits for its answer.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.last += 1;
        let id = self.last;
        let mut ask = json!({"id": id, "method": method, "params": params});
        if !self.session.is_empty() {
            ask["sessionId"] = json!(self.session);
        }
        self.socket
            .send(tungstenite::Message::text(ask.to_string()))
            .map_err(|e| format!("the browser stopped: {e}"))?;
        loop {
            let mut said = self.read()?;
            if said["id"] == id {
                if let Some(e) = said["error"]["message"].as_str() {
                    return Err(format!("{method}: {e}"));
                }
                return Ok(said["result"].take());
            }
        }
    }

    /// The next message of the browser, what it tells of the page noted.
    fn read(&mut self) -> Result<Value, String> {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        loop {
            if Instant::now() > self.until {
                return Err(format!("the page isn't ready after {} seconds", LIMIT.as_secs()));
            }
            let text = match self.socket.read() {
                Ok(tungstenite::Message::Text(t)) => t,
                Ok(_) => continue,
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), WouldBlock | TimedOut) => continue,
                Err(e) => return Err(format!("the browser stopped: {e}")),
            };
            let said: Value = serde_json::from_str(text.as_str()).map_err(|e| e.to_string())?;
            self.note(&said);
            return Ok(said);
        }
    }

    fn note(&mut self, said: &Value) {
        let p = &said["params"];
        let (list, url) = match said["method"].as_str().unwrap_or_default() {
            "Page.loadEventFired" => {
                self.loaded = true;
                return;
            }
            "Network.requestWillBeSent" => (&mut self.outside, &p["request"]["url"]),
            "Network.webSocketCreated" => (&mut self.outside, &p["url"]),
            "Network.responseReceived" if p["response"]["status"] == 404 => {
                (&mut self.missing, &p["response"]["url"])
            }
            _ => return,
        };
        let url = url.as_str().unwrap_or_default();
        let named = match url.strip_prefix(SITE) {
            Some(file) if said["method"] == "Network.responseReceived" => file,
            Some(_) => return,
            None if ["data:", "blob:", "about:"].iter().any(|s| url.starts_with(s)) => return,
            None => url,
        };
        // Its icon is asked for by the browser, not by the page.
        let named: String = named.chars().filter(|c| !c.is_control()).take(120).collect();
        if named != "favicon.ico" && !list.contains(&named) {
            list.push(named);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mockups::tests::Copy;
    use std::net::UdpSocket;

    #[test]
    fn only_the_files_of_the_drawing_folder_are_given() {
        let c = Copy::new();
        let folder = c.root().join(WORK_DIR);
        std::fs::write(c.root().join("secret.txt"), "secret").unwrap();
        c.file("été 1.html", b"<p>");
        let get = |url: &str| given(&folder, &format!("GET {url} HTTP/1.1"));
        let page = get(&address(Path::new("été 1.html"))).unwrap();
        assert_eq!(page, ("text/html; charset=utf-8", b"<p>".to_vec()));
        assert!(get(&format!("{SITE}%C3%A9t%C3%A9%201.html?v=2")).is_ok());
        for url in ["../secret.txt", "%2e%2e/secret.txt", "..%2Fsecret.txt", "/etc/hosts", "%2Fetc%2Fhosts", "absent.png", "", "%zz", "%"] {
            assert_eq!(get(&format!("{SITE}{url}")).unwrap_err(), "404 Not Found", "{url}");
        }
        for url in ["http://example.com/", "http://127.0.0.1:80/", "/page.html", "file:///etc/hosts", "http://maquette.invalid.example.com/"] {
            assert_eq!(get(url).unwrap_err(), "403 Forbidden", "{url}");
        }
        for line in ["CONNECT example.com:443 HTTP/1.1", "CONNECT maquette.invalid:80 HTTP/1.1", "POST http://maquette.invalid/a HTTP/1.1", ""] {
            assert_eq!(given(&folder, line).unwrap_err(), "403 Forbidden", "{line}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_of_the_drawing_folder_gives_nothing() {
        let c = Copy::new();
        let folder = c.root().join(WORK_DIR);
        std::fs::write(c.root().join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(c.root().join("secret.txt"), folder.join("lien.txt")).unwrap();
        std::os::unix::fs::symlink(c.root(), folder.join("dossier")).unwrap();
        for name in ["lien.txt", "dossier/secret.txt"] {
            assert!(given(&folder, &format!("GET {SITE}{name} HTTP/1.1")).is_err(), "{name}");
        }
    }

    #[test]
    fn only_a_page_of_the_drawing_folder_is_captured() {
        let c = Copy::new();
        std::fs::write(c.root().join("dehors.html"), "<p>").unwrap();
        let page = c.file("a.html", b"<p>");
        let text = c.file("a.txt", b"x");
        let why = |path: &str, width: u32| capture(Path::new("/absent"), &c.root(), path, width).unwrap_err();
        assert!(why("dehors.html", 1400).contains("not an HTML page"));
        assert!(why(&text, 1400).contains("not an HTML page"));
        assert!(why("../a.html", 1400).contains("outside"));
        assert!(why(&page, 100).contains("`width`") && why(&page, 9000).contains("`width`"));
        assert!(why(&page, 1400).contains("doesn't start"));
    }

    /// The browser of this computer; None without one, and on the build servers, where a browser
    /// may not run.
    fn real() -> Option<PathBuf> {
        browser().filter(|_| std::env::var_os("CI").is_none())
    }

    fn pixels(png: &[u8]) -> eframe::egui::IconData {
        eframe::icon_data::from_png_bytes(png).unwrap()
    }

    /// The colour at `x`, `y`.
    fn at(p: &eframe::egui::IconData, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * p.width + x) * 4) as usize;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2]]
    }

    #[test]
    fn a_page_is_taken_in_its_whole_height() {
        let Some(browser) = real() else { return };
        let c = Copy::new();
        c.file("style.css", b"body{margin:0;background:#00ff00}");
        let page = c.file(
            "a.html",
            b"<!doctype html><link rel=stylesheet href=style.css><img src=absent.png>
              <div style='position:absolute;top:0;height:2000px;width:300px'></div>
              <div style='position:absolute;top:1990px;height:10px;width:100%;background:#0000ff'></div>",
        );
        let (image, shot) = capture(&browser, &c.root(), &page, 300).unwrap();
        assert_eq!((image.as_str(), shot.width, shot.height), (".orchestra-maquettes/a.png", 300, 2000));
        assert_eq!(std::fs::read(c.root().join(&image)).unwrap(), shot.png);
        let p = pixels(&shot.png);
        assert_eq!((p.width, p.height), (300, 2000));
        assert_eq!((at(&p, 299, 1000), at(&p, 299, 1995)), ([0, 255, 0], [0, 0, 255]));
        assert!(shot.notes.iter().any(|n| n.contains("absent.png")), "{:?}", shot.notes);
        assert!(crate::mockups::picture(&c.root(), &image).is_ok(), "propose_mockups takes it");
    }

    /// A page that tries to read a file outside its folder and to reach an address, in every way
    /// a page has: it gets nothing, and the picture shows nothing of it.
    #[test]
    fn a_page_reaches_neither_the_disk_nor_the_network() {
        let Some(browser) = real() else { return };
        let c = Copy::new();
        // What must not be shown is red.
        let red = eframe::egui::IconData { rgba: [255, 0, 0, 255].repeat(64), width: 8, height: 8 };
        use eframe::icon_data::IconDataExt;
        std::fs::write(c.root().join("rouge.png"), red.to_png_bytes().unwrap()).unwrap();
        std::fs::write(c.root().join("rouge.html"), "<body style='background:#f00'>").unwrap();
        let disk = format!("file://{}", c.root().display());
        // Servers of this computer, on its own address and on the network's.
        let web = TcpListener::bind("0.0.0.0:0").unwrap();
        web.set_nonblocking(true).unwrap();
        let udp = UdpSocket::bind("0.0.0.0:0").unwrap();
        udp.set_nonblocking(true).unwrap();
        let (tcp, stun) = (web.local_addr().unwrap().port(), udp.local_addr().unwrap().port());
        let ip = crate::live::local_ip();
        let mut html = String::from("<!doctype html><body style='margin:0;background:#00ff00'>");
        for base in [&disk, "..", &format!("http://127.0.0.1:{tcp}"), &format!("http://localhost:{tcp}"), &format!("http://{ip}:{tcp}")] {
            html += &format!(
                "<img src='{base}/rouge.png' width=80 height=80><iframe src='{base}/rouge.html' width=80 height=80></iframe>\
                 <object data='{base}/rouge.html' width=80 height=80></object>\
                 <link rel=stylesheet href='{base}/x.css'><link rel=prefetch href='{base}/y'><link rel=preconnect href='{base}'>\
                 <script>fetch('{base}/rouge.png').then(r=>{{if(r.ok)document.body.style.background='#f00'}}).catch(()=>{{}})</script>"
            );
        }
        html += &format!(
            "<script>for (const h of ['127.0.0.1','{ip}']) {{
               try {{ new WebSocket('ws://'+h+':{tcp}/') }} catch (e) {{}}
               try {{ navigator.sendBeacon('http://'+h+':{tcp}/b','x') }} catch (e) {{}}
               try {{ const c = new RTCPeerConnection({{iceServers:[{{urls:'stun:'+h+':{stun}'}}]}});
                 c.createDataChannel('x'); c.createOffer().then(o => c.setLocalDescription(o)) }} catch (e) {{}}
             }}</script>"
        );
        let page = c.file("piege.html", html.as_bytes());
        let (_, shot) = capture(&browser, &c.root(), &page, 800).unwrap();
        let red = |png: &[u8]| {
            let p = pixels(png);
            p.rgba.chunks(4).filter(|c| c[0] > 200 && c[1] < 60 && c[2] < 60).count()
        };
        assert_eq!(red(&shot.png), 0, "nothing of the files outside is shown");
        // The same picture and page, in the folder this time, are seen.
        for name in ["rouge.png", "rouge.html"] {
            std::fs::copy(c.root().join(name), c.root().join(WORK_DIR).join(name)).unwrap();
        }
        let shown = c.file("temoin.html", b"<img src=rouge.png width=80 height=80><iframe src=rouge.html></iframe>");
        assert!(red(&capture(&browser, &c.root(), &shown, 800).unwrap().1.png) > 80 * 80);
        assert!(web.accept().is_err(), "no connection beside the proxy");
        assert!(udp.recv_from(&mut [0; 64]).is_err(), "no call beside the proxy");
        assert!(shot.notes.iter().any(|n| n.contains("no network")), "{:?}", shot.notes);
        // A page that leaves for another address isn't captured there.
        let away = format!("<meta http-equiv=refresh content='0;url=http://127.0.0.1:{tcp}/'>");
        let away = c.file("part.html", away.as_bytes());
        let why = capture(&browser, &c.root(), &away, 800).unwrap_err();
        assert!(why.contains("another address"), "{why}");
        assert!(web.accept().is_err());
        assert!(!c.root().join(WORK_DIR).join("part.png").exists());
    }
}
