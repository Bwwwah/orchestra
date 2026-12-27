//! The rules of « Aperçu », the web view that shows a project's app (src/app/browser_ui.rs):
//! which addresses it opens, whether the app's server answers, and how large the page is for a
//! computer, a tablet or a phone.
//!
//! It opens this computer's own servers (`localhost`, 127.0.0.1, ::1, any port) and the
//! addresses the person declared for the project (`project::Preview::sites`), nothing else: it
//! is no web browser, and a page that sends elsewhere must not take the person along unseen.
//! Addresses are read by the `url` crate, with the browsers' own rules, so that what is checked
//! here is what the web view opens (`http://localhost@evil.com`, `http://localhost.evil.com`).

use crate::LockOrRecover;
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::{Host, Url};

pub mod design;

/// What the person typed, as an address: « 3000 », « :3000/page », « localhost:3000 » (http) or
/// « demo.exemple.fr » (https); a whole address as it is. None when it can't be one.
pub fn read(typed: &str) -> Option<Url> {
    let typed = typed.trim();
    if typed.is_empty() || typed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let port = typed.strip_prefix(':').unwrap_or(typed);
    let digits = port.split(['/', '?', '#']).next().unwrap_or("");
    let whole = if typed.contains("://") {
        typed.to_string()
    } else if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        format!("http://localhost:{port}")
    } else {
        // Without a scheme: http here, https elsewhere.
        let http = Url::parse(&format!("http://{typed}")).ok()?;
        if near(&http) {
            return web(http);
        }
        format!("https://{typed}")
    };
    let mut url = web(Url::parse(&whole).ok()?)?;
    // What a server that listens everywhere prints: it is opened from here at localhost.
    if url.host_str() == Some("0.0.0.0") {
        url.set_host(Some("localhost")).ok()?;
    }
    Some(url)
}

/// `url` if it is a web page's, without a name or a password in it.
fn web(url: Url) -> Option<Url> {
    let plain = url.username().is_empty() && url.password().is_none();
    let host = url.host_str().is_some_and(|h| !h.is_empty());
    (matches!(url.scheme(), "http" | "https") && plain && host).then_some(url)
}

/// A server of this very computer.
fn here(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => d == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// This computer or its local network, where servers have no certificate.
fn near(url: &Url) -> bool {
    here(url)
        || match url.host() {
            Some(Host::Domain(d)) => d.ends_with(".localhost") || d.ends_with(".local"),
            Some(Host::Ipv4(ip)) => ip.is_private(),
            _ => false,
        }
}

/// « https://demo.exemple.fr », « http://localhost:3000 »: what a declared address is kept as.
fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

/// « localhost:3000 », « demo.exemple.fr »: the server's name, as said to the person.
pub fn shown_host(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    }
}

/// Whether « Aperçu » opens `url` for a project whose declared addresses are `sites`.
pub fn allows(url: &str, sites: &[String]) -> bool {
    let Some(url) = Url::parse(url).ok().and_then(web) else {
        return false;
    };
    here(&url) || sites.contains(&origin(&url))
}

/// The empty documents a page makes for its own frames: they load nothing.
pub fn is_blank(url: &str) -> bool {
    matches!(url, "about:blank" | "about:srcdoc")
}

/// What declaring `url` for a project would add to its addresses: its site, any page of it.
/// None when it can't be declared: no web page, or an unprotected one out on the Internet.
pub fn site_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok().and_then(web)?;
    (url.scheme() == "https" || near(&url)).then(|| origin(&url))
}

/// Whether the server of the page shown answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    /// Not known yet.
    Checking,
    Up,
    Down,
}

/// How often the server is looked at, and how long it is waited for.
const EVERY: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_secs(2);

/// Whether a server accepts a connection at `url`, on any of its host's addresses.
fn answers(url: &Url, patience: Duration) -> bool {
    url.socket_addrs(|| None)
        .unwrap_or_default()
        .iter()
        .any(|a| TcpStream::connect_timeout(a, patience).is_ok())
}

/// Looks at one server again and again, on a thread: the window never waits for it.
#[derive(Default)]
pub struct Watch {
    origin: String,
    asked: Option<Instant>,
    busy: bool,
    slot: Arc<Mutex<Option<bool>>>,
    last: Option<bool>,
}

impl Watch {
    /// The state of the server of `url`, asked again when it is old; `wake` is called when the
    /// answer comes.
    pub fn look(&mut self, url: &Url, wake: impl FnOnce() + Send + 'static) -> Server {
        let origin = origin(url);
        if self.origin != origin {
            // A new slot too: a late answer about the other server is dropped.
            *self = Watch {
                origin,
                ..Default::default()
            };
        }
        if let Some(up) = self.slot.lock_or_recover().take() {
            self.last = Some(up);
            self.busy = false;
        }
        if !self.busy && self.asked.is_none_or(|t| t.elapsed() >= EVERY) {
            self.asked = Some(Instant::now());
            self.busy = true;
            let (slot, url) = (self.slot.clone(), url.clone());
            std::thread::spawn(move || {
                let up = answers(&url, PATIENCE);
                *slot.lock_or_recover() = Some(up);
                wake();
            });
        }
        match self.last {
            None => Server::Checking,
            Some(true) => Server::Up,
            Some(false) => Server::Down,
        }
    }

    /// The page went to `url` by itself: its server counts as answering until it is looked at,
    /// or the page would close in the middle of a sign-in that goes from one server to another.
    pub fn went_to(&mut self, url: &Url) {
        let origin = origin(url);
        if self.origin != origin {
            *self = Watch {
                origin,
                last: Some(true),
                ..Default::default()
            };
        }
    }

    /// Look now rather than in a few seconds.
    pub fn again(&mut self) {
        self.asked = None;
    }
}

/// The ports development servers usually take (not 5000 nor 7000: macOS answers there).
const USUAL_PORTS: [u16; 10] = [3000, 3001, 4200, 4321, 5173, 5174, 8000, 8080, 8081, 8888];

/// The usual ports of this computer where a server answers. Blocks a moment: off the window's
/// thread.
pub fn usual_servers() -> Vec<u16> {
    let answers_at = |port: &u16| {
        Url::parse(&format!("http://localhost:{port}"))
            .is_ok_and(|u| answers(&u, Duration::from_millis(200)))
    };
    USUAL_PORTS.into_iter().filter(answers_at).collect()
}

/// The screen the page is shown for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    #[default]
    Desktop,
    Tablet,
    Phone,
}

/// The least width a computer's page is laid out for, however narrow the window.
const DESKTOP_W: f32 = 1280.0;

/// How a page is shown in the room there is: its place there, `zoom` that makes it hold, and
/// the size it believes it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub w: f32,
    pub h: f32,
    pub zoom: f32,
    pub page: (u32, u32),
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Desktop, Size::Tablet, Size::Phone];

    pub fn label(self) -> &'static str {
        match self {
            Size::Desktop => crate::tr!("Bureau", "Desktop"),
            Size::Tablet => crate::tr!("Tablette", "Tablet"),
            Size::Phone => crate::tr!("Téléphone", "Phone"),
        }
    }

    /// The page in a room of `w` × `h` points. A computer's fills it; a tablet's (768 × 1024)
    /// and a phone's (390 × 844) are shown whole. Never larger than life.
    pub fn fit(self, w: f32, h: f32) -> Fit {
        let (w, h) = (w.max(1.0), h.max(1.0));
        let device = match self {
            Size::Desktop => {
                let zoom = (w / DESKTOP_W).min(1.0);
                return Fit {
                    w,
                    h,
                    zoom,
                    page: ((w / zoom).round() as u32, (h / zoom).round() as u32),
                };
            }
            Size::Tablet => (768.0, 1024.0),
            Size::Phone => (390.0, 844.0),
        };
        let zoom = (w / device.0).min(h / device.1).min(1.0);
        Fit {
            w: device.0 * zoom,
            h: device.1 * zoom,
            zoom,
            page: (device.0 as u32, device.1 as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> Option<String> {
        read(s).map(|u| u.to_string())
    }

    #[test]
    fn what_is_typed_becomes_an_address() {
        for (s, want) in [
            ("3000", "http://localhost:3000/"),
            (" :5173/admin?x=1 ", "http://localhost:5173/admin?x=1"),
            ("localhost:3000/a", "http://localhost:3000/a"),
            ("LOCALHOST:3000", "http://localhost:3000/"),
            ("127.0.0.1:8080", "http://127.0.0.1:8080/"),
            ("[::1]:8080", "http://[::1]:8080/"),
            ("192.168.1.20:3000", "http://192.168.1.20:3000/"),
            ("demo.exemple.fr/x", "https://demo.exemple.fr/x"),
            ("https://demo.exemple.fr", "https://demo.exemple.fr/"),
            ("http://localhost:3000", "http://localhost:3000/"),
            ("http://0.0.0.0:8000/a", "http://localhost:8000/a"),
        ] {
            assert_eq!(typed(s).as_deref(), Some(want), "{s}");
        }
        for s in [
            "",
            "  ",
            "99999",
            "deux mots",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "ftp://localhost/",
            "http://moi:secret@localhost:3000/",
            "http://localhost@evil.com/",
        ] {
            assert_eq!(typed(s), None, "{s}");
        }
    }

    #[test]
    fn only_this_computer_and_the_declared_addresses_open() {
        let sites = ["https://demo.exemple.fr".to_string()];
        for ok in [
            "http://localhost:3000/a?b#c",
            "https://localhost/",
            "http://127.0.0.1:8080/",
            "http://[::1]:5173/",
            "https://demo.exemple.fr/page",
            "https://demo.exemple.fr:443/",
        ] {
            assert!(allows(ok, &sites), "{ok}");
        }
        for no in [
            "https://exemple.fr/",
            // Declared in https, on its usual port: not another scheme, port or name.
            "http://demo.exemple.fr/",
            "https://demo.exemple.fr:8443/",
            "https://a.demo.exemple.fr/",
            "https://demo.exemple.fr.evil.com/",
            // Look-alikes of this computer.
            "http://localhost.evil.com/",
            "http://localhost@evil.com/",
            "http://evil.com/localhost",
            "http://127.0.0.1.evil.com/",
            "http://0.0.0.0:3000/",
            "http://192.168.1.20:3000/",
            // No web page.
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:blank",
            "pas une adresse",
        ] {
            assert!(!allows(no, &sites), "{no}");
        }
        assert!(!allows("https://demo.exemple.fr/page", &[]));
        assert!(is_blank("about:blank") && !is_blank("about:config"));
    }

    #[test]
    fn a_declared_address_is_its_site_and_protected_out_there() {
        assert_eq!(
            site_of("https://demo.exemple.fr/a/b?c").as_deref(),
            Some("https://demo.exemple.fr")
        );
        assert_eq!(
            site_of("http://192.168.1.20:3000/a").as_deref(),
            Some("http://192.168.1.20:3000")
        );
        assert_eq!(site_of("http://exemple.fr/"), None);
        assert_eq!(site_of("file:///etc/passwd"), None);
        assert_eq!(site_of("https://moi:x@exemple.fr/"), None);
        // What is declared is then open.
        let sites = [site_of("https://demo.exemple.fr/a").unwrap()];
        assert!(allows("https://demo.exemple.fr/z", &sites));
    }

    /// A shared project: another member's addresses never come in, ours never leave, and a
    /// file from before « Aperçu » still reads.
    #[test]
    fn the_addresses_of_a_project_stay_on_this_computer() {
        use crate::project::{Preview, Project};
        let with = |site: &str| Project {
            preview: Preview {
                address: "http://localhost:3000/".into(),
                sites: vec![site.into()],
            },
            ..Default::default()
        };
        let ours = with("https://a.fr");
        let mut theirs = with("https://evil.com");
        theirs.keep_local(Some(&ours));
        assert_eq!(theirs.preview, ours.preview);
        let mut new = with("https://evil.com");
        new.keep_local(None);
        assert_eq!(new.preview, Preview::default());
        let json = serde_json::to_string(&new).unwrap();
        assert!(!json.contains("preview"), "{json}");
        assert_eq!(
            serde_json::from_str::<Project>("{}").unwrap().preview,
            new.preview
        );
        let json = serde_json::to_string(&ours).unwrap();
        assert_eq!(
            serde_json::from_str::<Project>(&json).unwrap().preview,
            ours.preview
        );
    }

    #[test]
    fn the_watch_tells_a_server_that_answers_from_one_that_does_not() {
        let state = |url: &Url| {
            let mut w = Watch::default();
            assert_eq!(w.look(url, || {}), Server::Checking);
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                let s = w.look(url, || {});
                if s != Server::Checking || Instant::now() > end {
                    return s;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let url = Url::parse(&format!("http://127.0.0.1:{port}/a")).unwrap();
        assert_eq!(state(&url), Server::Up);
        // The port of an open connection: nothing listens there, and no other test can take it,
        // unlike the port of a server just closed.
        let held = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let port = held.local_addr().unwrap().port();
        let url = Url::parse(&format!("http://127.0.0.1:{port}/a")).unwrap();
        assert_eq!(state(&url), Server::Down);
    }

    #[test]
    fn the_page_holds_in_its_room_and_keeps_its_own_width() {
        // A wide room: as it is.
        let d = Size::Desktop.fit(1400.0, 700.0);
        assert_eq!(
            (d.w, d.h, d.zoom, d.page),
            (1400.0, 700.0, 1.0, (1400, 700))
        );
        // A narrower one: still laid out for a computer.
        let d = Size::Desktop.fit(640.0, 500.0);
        assert_eq!((d.w, d.zoom, d.page), (640.0, 0.5, (1280, 1000)));
        // A phone keeps its proportions, whole, and is never blown up.
        let p = Size::Phone.fit(1000.0, 422.0);
        assert_eq!((p.w, p.h, p.zoom, p.page), (195.0, 422.0, 0.5, (390, 844)));
        assert_eq!(Size::Phone.fit(2000.0, 2000.0).zoom, 1.0);
        let t = Size::Tablet.fit(384.0, 2000.0);
        assert_eq!((t.w, t.h, t.page), (384.0, 512.0, (768, 1024)));
    }
}
