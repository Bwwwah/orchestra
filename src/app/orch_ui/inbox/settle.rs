//! « À traiter » in the running app: what it knows that the workspace doesn't (`Live`), the
//! number on the app's icon, and the look, off the UI thread, at what gets done elsewhere than
//! in the inbox: a skill allowed on its screen, a security point fixed in a file, a copy gone.

use super::*;
use crate::attention::{ABOUT_FOLDER, Live, Rule, Why};
use crate::preflight::known;
use crate::preflight::points::Points;
use crate::project::Project;
use crate::skills::autonomous::Open;
use crate::skills::consent::{self, Consent};
use crate::skills::github;
use crate::start_asks::{self, Ask, Skills};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

/// What waits is looked at again this often.
const LOOK_EVERY: Duration = Duration::from_secs(30);
/// And the old activity deleted this often (activity.rs).
const TRIM_EVERY: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub(in crate::app) struct Settling {
    at: Option<Instant>,
    /// When the old activity was last deleted.
    trimmed: Option<Instant>,
    /// Gives the ids of the messages with nothing left to do.
    running: Option<JoinHandle<Vec<String>>>,
    /// The number on the app's icon.
    icon: usize,
}

/// Where to look whether what a message asks is done.
enum Check {
    /// Its project is gone.
    Gone,
    /// The session's copy: gone, nothing is left to merge.
    Copy(String),
    /// The project's folder, which wasn't there: found again.
    Folder(PathBuf),
    Points(Points, String, Option<PathBuf>),
    Skills(Skills, String, Box<Project>),
    Consent(Consent, String, Box<Project>),
}

impl Check {
    fn settled(&self) -> bool {
        match self {
            Check::Gone => true,
            Check::Copy(w) => !Path::new(w).is_dir(),
            Check::Folder(f) => f.is_dir(),
            Check::Points(p, id, root) => {
                let known = known::of(id);
                p.handled(&p.now(&known, root.as_deref()), &known)
            }
            Check::Skills(k, id, pr) => {
                let added = github::added(&github::store_dir());
                let (kept, open) = (start_asks::kept(&k.team), Open::of(id, pr));
                let done = |n: &String| asks::skill_now(n, &added, &open, &kept).settled();
                k.skills.iter().all(done)
            }
            Check::Consent(c, id, pr) => {
                let added = github::added(&github::store_dir());
                let open = Open::of(id, pr);
                let now = |k| consent::card(&added, &open, k, &c.team).now;
                c.skills.iter().all(|k| now(k) != consent::Now::Waiting)
            }
        }
    }
}

impl NotesApp {
    pub(in crate::app) fn inbox_live(&self) -> Live {
        let runs = self.orch.runs.iter();
        let busy = runs.clone().map(|r| &r.id).chain(&self.orch.to_main);
        let busy = busy.chain(self.orch.copy_jobs.iter().map(|j| &j.id));
        let stopped = |r: &&LiveRun| matches!(r.asks(), Some(Wait::Trust | Wait::Permission));
        Live {
            me: crate::app::members_ui::my_id(&self.ctx),
            busy: busy.cloned().collect(),
            approvals: runs
                .filter(stopped)
                .map(|r| (r.project.clone(), waiting_title(&r.title)))
                .collect(),
        }
    }

    /// The messages « À traiter », by their place in the inbox.
    pub(in crate::app) fn inbox_waiting(&self) -> Vec<(usize, Why)> {
        Rule::new(&self.ws, &self.inbox_live()).waiting(&self.ws.inbox)
    }

    /// What a message asked may just have been done, or undone: looked at again at once.
    pub(in crate::app) fn inbox_look_again(&mut self) {
        // What a look under way saw may no longer be true.
        let Settling { icon, trimmed, .. } = self.settling;
        self.settling = Settling { icon, trimmed, ..Default::default() };
    }

    /// Each frame, whatever the screen.
    pub(in crate::app) fn inbox_tick(&mut self, ctx: &egui::Context) {
        if self.ws.sort_former_inbox() | (self.ws.tell_debates() > 0) {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        if self.settling.trimmed.is_none_or(|t| t.elapsed() >= TRIM_EVERY) {
            self.settling.trimmed = Some(Instant::now());
            let live = self.inbox_live();
            if self.ws.trim_inbox(&live, crate::model::wall_ms()) > 0 {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        if self.settling.running.as_ref().is_some_and(|t| t.is_finished()) {
            let done = self.settling.running.take().and_then(|t| t.join().ok());
            let (done, now) = (done.unwrap_or_default(), crate::model::now_ms());
            // An error: what failed is seen to work. The rest was dealt with elsewhere.
            let mut settled = self.ws.settle_failures(now, |m| done.contains(&m.id));
            for m in self.ws.inbox.iter_mut().filter(|m| m.settled_at == 0 && done.contains(&m.id)) {
                m.settle(now);
                settled += 1;
            }
            if settled > 0 {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        let waiting = self.inbox_waiting();
        if self.settling.icon != waiting.len() {
            self.settling.icon = waiting.len();
            crate::app::dock::badge(waiting.len());
        }
        let due = self.settling.at.is_none_or(|t| t.elapsed() >= LOOK_EVERY);
        if !due || self.settling.running.is_some() {
            return;
        }
        self.settling.at = Some(Instant::now());
        let checks: Vec<(String, Check)> = waiting
            .iter()
            .filter_map(|(i, why)| {
                let m = &self.ws.inbox[*i];
                Some((m.id.clone(), self.to_check(m, *why)?))
            })
            .collect();
        if checks.is_empty() {
            return;
        }
        ctx.request_repaint_after(LOOK_EVERY);
        let c = ctx.clone();
        self.settling.running = Some(std::thread::spawn(move || {
            let done = checks.into_iter().filter(|(_, k)| k.settled());
            let done = done.map(|(id, _)| id).collect();
            c.request_repaint_after(Duration::from_millis(50));
            done
        }));
    }

    fn to_check(&self, m: &crate::model::InboxMsg, why: Why) -> Option<Check> {
        if why == Why::Merge {
            let live = self.inbox_live();
            let copy = Rule::new(&self.ws, &live).run(m)?.worktree.clone();
            return Some(Check::Copy(copy));
        }
        if why == Why::Failure && m.about == ABOUT_FOLDER {
            let pr = self.ws.page(&m.project).filter(|p| !p.trashed)?.project.as_ref()?;
            // Where it is now: the person may have shown it again. None given proves nothing.
            let folder = Some(pr.folder.trim()).filter(|f| !f.is_empty())?;
            return Some(Check::Folder(crate::project::normalize_folder(folder)));
        }
        if !matches!(why, Why::Skill | Why::Security) {
            return None;
        }
        let id = m.project.clone();
        let pr = self.ws.page(&id).filter(|p| !p.trashed).and_then(|p| p.project.clone());
        // A team's skills are asked about in a project too.
        let Some(pr) = pr.map(Box::new) else {
            return Some(Check::Gone);
        };
        match (&m.security, &m.asks) {
            (Some(p), _) => Some(Check::Points(p.clone(), id.clone(), self.security_root(&id))),
            (_, Some(Ask::Skills(k))) => Some(Check::Skills(k.clone(), id, pr)),
            (_, Some(Ask::Consent(c))) => Some(Check::Consent(c.clone(), id, pr)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_gone_leaves_nothing_to_merge() {
        let dir = std::env::temp_dir().join(format!("orchestra-settle-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let check = Check::Copy(dir.to_string_lossy().into_owned());
        let found = Check::Folder(dir.clone());
        assert!(!check.settled() && found.settled());
        std::fs::remove_dir(&dir).unwrap();
        assert!(check.settled() && !found.settled());
        assert!(Check::Gone.settled());
    }
}
