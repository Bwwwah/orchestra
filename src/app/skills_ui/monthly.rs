//! « Refaire ce tri chaque mois », in the settings of the screen Skills: once a month, what it
//! would switch off or suggest for each project is worked out on this computer, off the UI
//! thread, and told in one message of the inbox (`skills::monthly`). No AI is asked, nothing is
//! read on GitHub, and nothing is switched off or added: the person does it from the screen.

use super::clean::{candidates, text};
use super::screen::{uses_in, work_folders};
use super::suggestions::taken;
use super::*;
use crate::app::projects::check_box;
use crate::app::style::{palette, typo};
use crate::sessions::SessionInfo;
use crate::skills::ProjectFolder;
use crate::skills::cleanup;
use crate::skills::monthly::{self, Found};
use crate::skills::picker::Picker;
use crate::skills::recommend::recommend;
use crate::skills::signals::{self, Signals};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// How often the day of the next sort is looked at. The first time is this long after the
/// launch: the AIs' sessions are read by then, and tell which skills are used.
const CHECK_EVERY: Duration = Duration::from_secs(120);

/// The sort of the month, as it goes.
#[derive(Default)]
pub(super) struct Monthly {
    checked: Option<Instant>,
    running: bool,
    /// What it found, with the space whose projects were looked at.
    done: Arc<Mutex<Option<(String, Vec<Found>)>>>,
}

/// A project to look at.
struct Job {
    project: ProjectFolder,
    template: Option<crate::templates::Template>,
    /// Where its sessions work (`work_folders`).
    folders: Vec<PathBuf>,
    /// « Manuel »: only what is to be switched off is told.
    picker: Picker,
    /// The skills read through Orchestra, in every project (`skills::loads`).
    loads: Arc<Vec<crate::skills::loads::Load>>,
}

/// Today's local day, in days since 1970.
pub(super) fn today() -> i64 {
    crate::dates::day_index(&crate::dates::local_day(now_ms())).unwrap_or_default()
}

/// The day of the next sort as the screen says it: one that is late comes today.
pub(super) fn next_shown(since: &str) -> Option<i64> {
    let today = today();
    monthly::next(since, today).map(|day| day.max(today))
}

/// The box and what it does, `next` being the day of the next sort when it is ticked; what it
/// becomes when clicked.
pub(super) fn choice(ui: &mut egui::Ui, next: Option<i64>) -> Option<bool> {
    let on = next.is_some();
    let label = crate::tr!("Refaire ce tri chaque mois", "Sort again every month");
    let clicked = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let mut clicked = check_box(ui, on, true, label).clicked();
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let title = RichText::new(label)
                    .font(typo::semibold(typo::TEXT))
                    .color(palette::TEXT);
                let title = egui::Label::new(title).sense(egui::Sense::click());
                clicked |= ui.add(title).clicked();
                let said = match next {
                    Some(day) => {
                        let day = crate::app::ai_ui::date_label(day);
                        crate::trf!(
                            "Prochain tri le {day}. S'il y a quelque chose à proposer, tu auras un message dans la boîte de réception.",
                            "Next sort on {day}. If there is something to propose, you will get a message in the inbox."
                        )
                    }
                    None => crate::tr!(
                        "Un message dans la boîte de réception s'il y a des skills à éteindre ou à ajouter. Rien ne change sans ton accord.",
                        "A message in the inbox if there are skills to switch off or to add. Nothing changes without your say."
                    )
                    .into(),
                };
                text(ui, said, typo::CAPTION, palette::TEXT_FAINT);
            });
            clicked
        })
        .inner;
    clicked.then_some(!on)
}

/// What the screen would propose for the project of `job`, made of `signals`: `s` and
/// `installed` are the skills just read, `now` is in seconds since 1970.
fn look(
    s: &SkillAdd,
    installed: &[crate::skills::Skill],
    job: &Job,
    signals: &Signals,
    sessions: &[SessionInfo],
    teams: &[crate::model::Team],
    now: u64,
) -> Found {
    let active = active_skills(s, installed, &job.project.id);
    let uses = uses_in(sessions, &job.loads, &job.folders);
    let uses = uses.as_ref().map(|f| f as &dyn Fn(&[String]) -> u32);
    let off = cleanup::propose(&candidates(s, &active, uses, teams), signals, &[], now);
    let add = match job.picker {
        Picker::Auto => recommend(signals, &taken(s, installed, &job.project.id), &s.known),
        Picker::Manual => Vec::new(),
    };
    Found {
        title: job.project.title.clone(),
        off,
        add,
    }
}

impl NotesApp {
    /// The box was ticked or not: the month counts from today.
    pub(super) fn sort_monthly(&mut self, on: bool) {
        self.ws.settings.skill_sort_since = if on {
            crate::dates::local_day(now_ms())
        } else {
            String::new()
        };
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    /// Starts the sort of the month when its day came, and tells what it found. Each frame,
    /// whatever the screen.
    pub(in crate::app) fn monthly_tick(&mut self, ctx: &egui::Context) {
        let got = self.skill_add.monthly.done.lock_or_recover().take();
        if let Some((space, found)) = got {
            self.skill_add.monthly.running = false;
            self.monthly_found(&space, &found);
        }
        let m = &mut self.skill_add.monthly;
        let checked = *m.checked.get_or_insert_with(Instant::now);
        if m.running || checked.elapsed() < CHECK_EVERY {
            return;
        }
        m.checked = Some(Instant::now());
        if monthly::due(&self.ws.settings.skill_sort_since, today()) {
            self.start_monthly(ctx);
        }
    }

    fn start_monthly(&mut self, ctx: &egui::Context) {
        let jobs: Vec<Job> = self
            .project_folders()
            .into_iter()
            .filter_map(|project| {
                let pr = self.ws.page(&project.id)?.project.as_ref()?;
                // Nothing to tidy up in what is over.
                (pr.status != crate::project::ProjectStatus::Done).then(|| Job {
                    template: pr.template,
                    folders: work_folders(&project.folder, &self.ws.runs, &project.id),
                    picker: pr.skills_picked_by(),
                    loads: crate::skills::loads::all(),
                    project,
                })
            })
            .collect();
        let sessions = self.watcher.as_ref().map(|w| w.sessions());
        let teams = self.ws.teams.clone();
        let space = crate::store::space_id();
        let m = &mut self.skill_add.monthly;
        m.running = true;
        let (done, c) = (m.done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let projects: Vec<ProjectFolder> = jobs.iter().map(|j| j.project.clone()).collect();
            let installed = crate::skills::installed(&projects);
            let mut s = SkillAdd {
                known: crate::skills::trust::load(),
                suggested: crate::skills::suggest::load(),
                ..Default::default()
            };
            s.read(projects, &crate::skills::github::store_dir());
            s.read_spots();
            let sessions = sessions.as_ref().map_or(&[][..], |all| all);
            let here = jobs.iter().filter(|j| j.project.folder.is_dir());
            let found = here.map(|j| {
                let signals = signals::detect(&j.project.folder.to_string_lossy(), j.template);
                let now = now_ms() / 1000;
                look(&s, &installed, j, &signals, sessions, &teams, now)
            });
            let found = found.collect();
            *done.lock_or_recover() = Some((space, found));
            c.request_repaint();
        });
    }

    /// Writes the message about what was `found` in the projects of `space`, if there is
    /// anything to propose; the next sort is in a month.
    fn monthly_found(&mut self, space: &str, found: &[Found]) {
        // Another space was opened, or the box unticked meanwhile.
        if space != crate::store::space_id() || self.ws.settings.skill_sort_since.is_empty() {
            return;
        }
        self.sort_monthly(true);
        if let Some((title, text)) = monthly::message(found) {
            self.ws.notify(monthly::KIND, "", &title, &text, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::link::{Root, Spot};
    use crate::skills::signals::Language;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn job() -> Job {
        Job {
            project: ProjectFolder {
                id: "p".into(),
                title: "Site".into(),
                folder: "/w/site".into(),
            },
            template: None,
            folders: vec!["/w/site".into()],
            picker: Picker::Auto,
            loads: Default::default(),
        }
    }

    /// `python-testing`, a skill of Orchestra switched on in the project « p ».
    fn state() -> SkillAdd {
        let dir = PathBuf::from("/store/python-testing");
        let mut s = SkillAdd::default();
        s.added.push(crate::skills::github::Added {
            fetched: crate::skills::github::Fetched {
                name: "python-testing".into(),
                repo: "acme/skills".into(),
                path: String::new(),
                commit: String::new(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
                facts: Default::default(),
            },
            description: String::new(),
            dir: dir.clone(),
        });
        let root = Root {
            dir: "/w/site/.claude/skills".into(),
            agents: vec![crate::skills::Agent::ClaudeCode],
        };
        s.project_spots
            .insert(dir, vec![("p".into(), vec![(root, Spot::On)])]);
        s
    }

    #[test]
    fn a_project_is_told_what_its_two_cards_would_propose() {
        let rust = Signals {
            languages: vec![Language::Rust],
            tests: true,
            ..Signals::default()
        };
        let got = look(&state(), &[], &job(), &rust, &[], &[], 1_800_000_000);
        assert_eq!(got.title, "Site");
        let off: Vec<_> = got.off.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(off, ["python-testing"]);
        assert!(!got.add.is_empty());
        assert!(got.add.iter().all(|r| r.record.is_none()));
        // « Manuel »: only what is to be switched off.
        let manual = Job {
            picker: Picker::Manual,
            ..job()
        };
        let got = look(&state(), &[], &manual, &rust, &[], &[], 1_800_000_000);
        assert_eq!((got.off.len(), got.add.len()), (1, 0));
        // The same skill suits a project in Python.
        let python = Signals {
            languages: vec![Language::Python],
            ..rust
        };
        let got = look(&state(), &[], &job(), &python, &[], &[], 1_800_000_000);
        assert!(got.off.is_empty());
    }

    type State = (bool, Option<i64>, Option<bool>);

    fn harness(next: Option<i64>) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([600.0, 200.0]).build_ui_state(
            |ui, (ready, next, asked): &mut State| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                if let Some(on) = choice(ui, *next) {
                    *asked = Some(on);
                }
            },
            (false, next, None),
        );
        h.run();
        h
    }

    const LABEL: &str = "Refaire ce tri chaque mois";

    #[test]
    fn the_box_is_ticked_and_unticked_and_says_the_next_day() {
        let mut h = harness(None);
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, LABEL)
            .click();
        h.run();
        assert_eq!(h.state().2, Some(true));
        let mut h = harness(crate::dates::day_index("2027-01-23"));
        h.get_by_label("Prochain tri le 23 janvier 2027. S'il y a quelque chose à proposer, tu auras un message dans la boîte de réception.");
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, LABEL)
            .click();
        h.run();
        assert_eq!(h.state().2, Some(false));
    }
}
