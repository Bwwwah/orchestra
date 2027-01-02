//! This window among the others, each on its own space (windows.rs): coming to the front when
//! asked, taking over what one window alone does, and following the person's settings, which
//! every window may change.

use super::*;
use crate::model::Settings;
use crate::space::{self, LOCAL};
use crate::windows;

/// How often the window looks whether it is asked to come to the front.
const LOOK_EVERY: Duration = Duration::from_millis(300);
/// How often it tries to become the main one, and reads the settings changed elsewhere.
const FOLLOW_EVERY: Duration = Duration::from_secs(3);
/// How long it tries to come to the front: some systems refuse it, the taskbar then blinks.
const FRONT_FOR: Duration = Duration::from_secs(2);

pub struct Windows {
    /// The space the window opens on.
    pub(super) shown: String,
    /// Keeps the other windows out of the space shown.
    held: Option<windows::Held>,
    /// This window is the main one.
    main: Option<windows::Held>,
    tried: Instant,
    /// Opened beside the first window: it leaves alone the space and the terminals that come
    /// back at the next launch, which are the first one's.
    pub(super) beside: bool,
    looked: Option<Instant>,
    /// Asked to come to the front, not there yet.
    front: Option<Instant>,
    title: String,
    /// The person's settings as last seen in « Mon espace », when, and the file's time then.
    pub(super) seen: Settings,
    read: Instant,
    file_time: Option<std::time::SystemTime>,
}

impl Windows {
    /// The window that opens on space `shown`, `held` for it.
    pub fn new(shown: &str, held: windows::Held, beside: bool) -> Self {
        Windows {
            shown: shown.to_string(),
            held: Some(held),
            main: windows::hold_main(),
            tried: Instant::now(),
            beside,
            looked: None,
            front: None,
            title: String::new(),
            seen: Settings::default(),
            read: Instant::now(),
            file_time: None,
        }
    }

    /// Whether this window does what one window alone does on this computer.
    pub(super) fn main(&self) -> bool {
        self.main.is_some()
    }

    /// Another space is shown, `held` for it: the one left is free for another window.
    pub(super) fn moved(&mut self, held: windows::Held) {
        self.held = Some(held);
    }

    /// About to quit for the new version: it takes this window's place.
    pub(super) fn leave(&mut self) {
        self.held = None;
        self.main = None;
    }
}

/// The person's settings as text, without what belongs to a space.
fn personal(s: &Settings) -> String {
    let mut s = s.clone();
    s.take_place(&Settings::default());
    serde_json::to_string(&s).unwrap_or_default()
}

fn local_file() -> std::path::PathBuf {
    store::workspace_path_in(LOCAL)
}

impl NotesApp {
    /// Comes to the front when asked, even hidden or in the Dock, and keeps the window's title
    /// on the space's name.
    pub(super) fn front_tick(&mut self, ctx: &egui::Context) {
        if self.windows.looked.is_none_or(|t| t.elapsed() >= LOOK_EVERY) {
            self.windows.looked = Some(Instant::now());
            if let Some(page) = windows::take_front(&store::space_id()) {
                if self.ws.page(&page).is_some_and(|p| !p.trashed) {
                    self.navigate(page);
                }
                self.windows.front = Some(Instant::now());
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
            let title = windows::title(&self.space_name());
            if self.windows.title != title {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
                self.windows.title = title;
            }
        }
        // Again until it is there: a window leaving the Dock can't take the front at once.
        let Some(since) = self.windows.front else {
            return;
        };
        if ctx.input(|i| i.viewport().focused) == Some(true) {
            self.windows.front = None;
        } else if since.elapsed() > FRONT_FOR {
            self.windows.front = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Becomes the main window once the one that was has closed.
    pub(super) fn main_tick(&mut self) {
        if self.windows.main() || self.windows.tried.elapsed() < FOLLOW_EVERY {
            return;
        }
        self.windows.tried = Instant::now();
        self.windows.main = windows::hold_main();
        if self.windows.main() {
            self.start_servers();
        }
    }

    /// The main window: the real-time collaboration and the team space's server that were on
    /// last time start again.
    pub(super) fn start_servers(&mut self) {
        let c = &self.ws.settings.collab;
        let (live, server) = (
            c.connector == ConnectorKind::Live && c.live_on && self.live.is_none(),
            c.server_on,
        );
        if live {
            self.start_live();
        }
        if server {
            self.start_server();
        }
    }

    /// Opens space `id` in a window of its own, or brings the one it has to the front.
    pub(super) fn open_space_window(&mut self, id: &str) {
        if self.update_waits() {
            self.info(crate::tr!(
                "Une mise à jour est installée : redémarre Orchestra avant d'ouvrir une autre fenêtre.",
                "An update is installed: restart Orchestra before opening another window."
            ));
            return;
        }
        // Let go of at once: the new window takes it.
        let free = windows::hold(id).is_some();
        if !free {
            windows::ask_front(id, None);
        } else if let Err(e) = windows::open(id) {
            self.fail(crate::trf!(
                "Fenêtre non ouverte : {e}",
                "Window not opened: {e}"
            ));
        }
    }

    /// The name of a space shown by another window, if there is one.
    pub(super) fn other_window(&self) -> Option<String> {
        let here = store::space_id();
        let mut others = space::load().spaces.into_iter().filter(|s| s.id != here);
        others
            .find(|s| windows::hold(&s.id).is_none())
            .map(|s| s.name)
    }

    /// Takes the person's settings `now`, changed in another window; what isn't read from them
    /// at each frame follows.
    pub(super) fn take_settings(&mut self, now: Settings) {
        let was = &self.ws.settings;
        if was.language != now.language {
            crate::i18n::set(&now.language);
        }
        if was.zoom != now.zoom && now.zoom > 0.0 {
            self.ctx.set_zoom_factor(original::clamp_zoom(now.zoom));
        }
        self.ws.settings = now;
    }

    /// After a save: in another space than « Mon espace », the settings changed here go back
    /// there, where they live.
    pub(super) fn keep_settings(&mut self) {
        if store::space_id() == LOCAL {
            self.windows.seen = self.ws.settings.clone();
            return;
        }
        if personal(&self.windows.seen) == personal(&self.ws.settings) {
            return;
        }
        match store::keep_personal(&self.windows.seen, &self.ws.settings) {
            Ok(now) => {
                self.windows.seen = now.clone();
                self.take_settings(now);
                self.settings_snapshot = self.settings_key();
                self.saved_again("reglages");
            }
            Err(e) => self.fail_saving("reglages", crate::trf!(
                "Réglages non enregistrés : {e}",
                "Settings not saved: {e}"
            )),
        }
    }

    /// In another space than « Mon espace »: takes the settings another window changed there.
    /// `now`: without waiting for the next look.
    pub(super) fn follow_settings(&mut self, now: bool) {
        if store::space_id() == LOCAL || (!now && self.windows.read.elapsed() < FOLLOW_EVERY) {
            return;
        }
        self.windows.read = Instant::now();
        let time = store::modified(&local_file());
        if time == self.windows.file_time {
            return;
        }
        let Some(theirs) = store::read_personal() else {
            return;
        };
        self.windows.file_time = time;
        let merged = store::merge_settings(&self.windows.seen, &self.ws.settings, &theirs);
        self.windows.seen = theirs;
        if personal(&merged) != personal(&self.ws.settings) {
            self.take_settings(merged);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }
}
