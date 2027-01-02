//! The screens shown one after the other: « Retour » and « Suivant », and the one the app
//! reopens at start. One page is open at a time: there are no tabs.

use super::*;

/// How many screens « Retour » remembers.
const REMEMBERED: usize = 200;

/// A screen, and the page on it when it shows one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    pub view: View,
    pub page: Option<String>,
}

/// Where the person came from, and where « Retour » brought them back from.
#[derive(Default)]
pub(super) struct Trail {
    back: Vec<Place>,
    fwd: Vec<Place>,
    here: Option<Place>,
}

impl Trail {
    /// The screen shown now, told at each frame: another than the last one is a step forward.
    pub fn arrive(&mut self, now: Place) {
        if self.here.as_ref() == Some(&now) {
            return;
        }
        if let Some(left) = self.here.replace(now) {
            self.back.push(left);
            if self.back.len() > REMEMBERED {
                self.back.remove(0);
            }
            self.fwd.clear();
        }
    }

    /// Whether a screen that still `exists` is behind (`back`) or ahead.
    pub fn can(&self, back: bool, exists: impl Fn(&Place) -> bool) -> bool {
        let list = if back { &self.back } else { &self.fwd };
        list.iter()
            .rev()
            .any(|p| Some(p) != self.here.as_ref() && exists(p))
    }

    /// Goes to the nearest screen behind (`back`) or ahead that still `exists`, if any.
    pub fn go(&mut self, back: bool, exists: impl Fn(&Place) -> bool) -> Option<Place> {
        if !self.can(back, &exists) {
            return None;
        }
        let (from, to) = if back {
            (&mut self.back, &mut self.fwd)
        } else {
            (&mut self.fwd, &mut self.back)
        };
        while let Some(p) = from.pop() {
            if Some(&p) != self.here.as_ref() && exists(&p) {
                to.extend(self.here.replace(p.clone()));
                return Some(p);
            }
        }
        None
    }
}

/// What `Settings::last_screen` holds when the skills were shown last, from the time they had a
/// screen of their own: still read, no longer written.
const SKILLS: &str = "skills";

/// The name `v` is saved under in `Settings::last_screen`: never changed once written. « Demander
/// à l'IA » on its filter « Débats » (`on_debates`) has the name of the debates, which had a
/// screen of their own: both reopen there (`debates_screen`).
fn key(v: View, on_debates: bool) -> &'static str {
    match v {
        View::Ask if on_debates => "debates",
        View::Page => "page",
        View::Home => "home",
        View::Trash => "trash",
        View::Projects => "projects",
        View::Tasks => "tasks",
        View::Orchestra => "sessions",
        View::Inbox => "inbox",
        View::Ask => "ask",
        View::Debates => "debates",
        View::Browser => "browser",
        View::DesignTeam => "design-team",
        View::Mockups => "mockups",
    }
}

/// The screen to reopen at start, None for the first page: the last one shown, or for a file
/// older than `last_screen` the page of the tab that was open.
pub(super) fn at_start(ws: &Workspace) -> Option<Place> {
    let s = &ws.settings;
    if s.start_fresh {
        return None;
    }
    let alive = |id: &String| ws.page(id).is_some_and(|p| !p.trashed);
    let page = |id: Option<&String>| {
        id.filter(|id| alive(id)).map(|id| Place {
            view: View::Page,
            page: Some(id.clone()),
        })
    };
    let view = match s.last_screen.as_str() {
        "" => {
            return page(s.open_tabs.get(s.active_tab))
                .or_else(|| page(s.open_tabs.iter().find(|id| alive(id))));
        }
        "home" => View::Home,
        "trash" => View::Trash,
        "projects" => View::Projects,
        "tasks" => View::Tasks,
        "sessions" => View::Orchestra,
        "inbox" => View::Inbox,
        "ask" => View::Ask,
        "debates" => View::Debates,
        // Behind the settings, which open (`settings_at_start`).
        SKILLS => View::Home,
        "design-team" => View::DesignTeam,
        // « Aperçu » needs its project's server, stopped since: its project's page. So does a
        // name written by a later version.
        _ => return page(Some(&s.last_page)),
    };
    Some(Place { view, page: None })
}

/// The settings' section to open at start: the skills', for a file whose last screen was theirs.
pub(super) fn settings_at_start(ws: &Workspace) -> Option<SettingsTab> {
    let s = &ws.settings;
    (!s.start_fresh && s.last_screen == SKILLS).then_some(SettingsTab::Skills)
}

impl NotesApp {
    /// The screen shown, the settings over it left aside.
    pub(super) fn place(&self) -> Place {
        Place {
            view: self.view,
            page: self.current.clone().filter(|_| self.view == View::Page),
        }
    }

    pub(super) fn show_place(&mut self, p: Place) {
        self.view = p.view;
        if p.page.is_some() {
            self.current = p.page;
        }
    }

    /// Whether « Retour » (`back`) or « Suivant » leads somewhere.
    pub(super) fn can_go(&self, back: bool) -> bool {
        (back && self.settings_shown()) || self.trail.can(back, |p| self.reachable(p))
    }

    /// A page deleted since, or « no page open », is passed over.
    fn reachable(&self, p: &Place) -> bool {
        p.view != View::Page
            || p.page
                .as_ref()
                .and_then(|id| self.ws.page(id))
                .is_some_and(|p| !p.trashed)
    }

    /// « Retour » (`back`) or « Suivant ». From the settings, « Retour » shows the screen they
    /// were opened over.
    pub(super) fn go(&mut self, back: bool) {
        if back && self.settings_shown() {
            self.leave_settings();
            return;
        }
        let mut trail = std::mem::take(&mut self.trail);
        let to = trail.go(back, |p| self.reachable(p));
        self.trail = trail;
        if let Some(p) = to {
            self.leave_settings();
            self.show_place(p);
        }
    }

    /// At the end of a frame: keeps the screen shown, for « Retour » and for the next start.
    pub(super) fn remember_place(&mut self) {
        // The guided tour goes from screen to screen by itself.
        if self.tour.is_some() {
            return;
        }
        let now = self.place();
        let page = match now.view {
            View::Browser => self.browser_project().to_string(),
            // Its step isn't kept: the app reopens on the project's page.
            View::Mockups => self.mockups.project().to_string(),
            _ => now.page.clone().unwrap_or_default(),
        };
        let screen = key(now.view, self.ask.on_debates());
        let s = &mut self.ws.settings;
        if s.last_screen != screen || s.last_page != page {
            s.last_screen = screen.into();
            s.last_page = page;
        }
        self.trail.arrive(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(view: View) -> Place {
        Place { view, page: None }
    }

    fn page(id: &str) -> Place {
        Place {
            view: View::Page,
            page: Some(id.into()),
        }
    }

    #[test]
    fn back_returns_to_the_screen_a_page_was_opened_from() {
        let mut t = Trail::default();
        let all = |_: &Place| true;
        t.arrive(on(View::Inbox));
        assert!(!t.can(true, all) && !t.can(false, all));
        // Told again at each frame: nothing more to go back to.
        t.arrive(on(View::Inbox));
        assert!(!t.can(true, all));
        t.arrive(page("a"));
        t.arrive(page("b"));
        assert_eq!(t.go(true, all), Some(page("a")));
        // The frame that follows sees the screen « Retour » showed.
        t.arrive(page("a"));
        assert_eq!(t.go(true, all), Some(on(View::Inbox)));
        assert_eq!(t.go(true, all), None);
        assert_eq!(t.go(false, all), Some(page("a")));
        // Going elsewhere forgets what was ahead.
        t.arrive(on(View::Home));
        assert!(!t.can(false, all));
        assert_eq!(t.go(true, all), Some(page("a")));
    }

    #[test]
    fn a_page_deleted_since_is_passed_over() {
        let mut t = Trail::default();
        for p in [page("a"), page("gone"), page("a")] {
            t.arrive(p);
        }
        let exists = |p: &Place| *p != page("gone");
        // Behind the deleted page is the very page shown: nowhere to go.
        assert!(!t.can(true, exists));
        assert_eq!(t.go(true, exists), None);
        t.arrive(page("b"));
        assert_eq!(t.go(true, exists), Some(page("a")));
        assert_eq!(t.go(false, exists), Some(page("b")));
    }

    #[test]
    fn the_app_reopens_the_last_screen() {
        let mut ws = Workspace::default();
        let ids: Vec<String> = ["Un", "Deux", "Corbeille"]
            .iter()
            .map(|title| {
                let p = Page::new(*title, None);
                let id = p.id.clone();
                ws.pages.push(p);
                id
            })
            .collect();
        ws.page_mut(&ids[2]).unwrap().trashed = true;
        assert_eq!(at_start(&ws), None, "a new workspace");

        // A file written while there were tabs: the one that was open.
        ws.settings.open_tabs = ids.clone();
        ws.settings.active_tab = 1;
        assert_eq!(at_start(&ws), Some(page(&ids[1])));
        ws.settings.active_tab = 2;
        assert_eq!(
            at_start(&ws),
            Some(page(&ids[0])),
            "its page is in the trash"
        );

        ws.settings.last_screen = "page".into();
        ws.settings.last_page = ids[1].clone();
        assert_eq!(at_start(&ws), Some(page(&ids[1])));
        ws.settings.last_page = ids[2].clone();
        assert_eq!(at_start(&ws), None);

        for v in [
            View::Home,
            View::Trash,
            View::Projects,
            View::Tasks,
            View::Orchestra,
            View::Inbox,
            View::Ask,
            View::Debates,
            View::DesignTeam,
        ] {
            ws.settings.last_screen = key(v, false).into();
            assert_eq!(at_start(&ws), Some(on(v)));
            assert_eq!(settings_at_start(&ws), None);
        }
        // The list of the debates, with or without one opened since.
        for v in [View::Ask, View::Debates] {
            assert_eq!(key(v, true), "debates");
        }
        assert_eq!(key(View::Home, true), "home");
        // « Aperçu » and the mockups come back as their project's page.
        ws.settings.last_page = ids[0].clone();
        for v in [View::Browser, View::Mockups] {
            ws.settings.last_screen = key(v, false).into();
            assert_eq!(at_start(&ws), Some(page(&ids[0])));
        }

        ws.settings.start_fresh = true;
        assert_eq!(at_start(&ws), None);
    }

    /// Written while the skills had a screen of their own.
    #[test]
    fn the_former_skills_screen_reopens_in_the_settings() {
        let mut ws = Workspace::default();
        ws.settings.last_screen = "skills".into();
        assert_eq!(settings_at_start(&ws), Some(SettingsTab::Skills));
        // What closing the settings shows.
        assert_eq!(at_start(&ws), Some(on(View::Home)));
        ws.settings.start_fresh = true;
        assert_eq!(settings_at_start(&ws), None);
        assert_eq!(at_start(&ws), None);
    }
}
