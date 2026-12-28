//! The first use, before the tutorial: the AIs to work with, the repositories to follow, the
//! teams and the space, in the five stages of one window (wizard.rs). Everything can be changed
//! later in the settings.

pub(super) mod wizard;

use super::projects::{folder, folder_picker};
use super::*;
use crate::setup::AiState;

/// The form the folder picker answers to.
const REPO_PICKER: &str = "first-run-folder";

impl NotesApp {
    /// Draw the first use's stages, if they are still open, or the small card left while they
    /// stand aside for the terminal.
    pub(super) fn first_run_ui(&mut self, ctx: &egui::Context) {
        use wizard::{Ask, Stage};
        let Some(mut w) = self.first_run.take() else {
            // The tutorial waits for the install or the sign-in under way in the terminal,
            // which its dimming would cover.
            if self.tour_waits && self.ais.installing.is_none() && self.ais.signing_in.is_none() {
                self.tour_waits = false;
                self.start_tour();
            }
            return;
        };
        if let Some(watched) = w.away {
            let over = watched && self.ais.installing.is_none() && self.ais.signing_in.is_none();
            if wizard::away_card(ctx) || over {
                w.away = None;
                ctx.request_repaint();
            }
            self.first_run = Some(w);
            return;
        }
        let states = self.ais.states.lock_or_recover().clone();
        if w.stage == Stage::Repos && w.repos.is_none() {
            w.repos = Some(self.code_repos());
        }
        if w.stage == Stage::Teams && w.teams.is_none() {
            w.teams = Some(self.proposed_teams(states.as_deref().unwrap_or_default()));
        }
        if let Some(dir) = folder_picker::take(REPO_PICKER) {
            let followed = self.followed_folders().contains(&dir);
            w.add_folder(dir, followed);
        }
        // The AIs found after the teams were proposed go to those still without one.
        if let (Some(teams), Some(states)) = (w.teams.as_mut(), &states) {
            wizard::give_ais(teams, states);
        }
        let busy = self.ais.busy.lock_or_recover().clone();
        let space = self.space_name();
        let seen = wizard::Seen {
            states: states.as_deref(),
            busy: busy.as_deref(),
            installing: self.ais.installing.map(|(a, ..)| a),
            space: &space,
            shared: crate::space::current().server().is_some(),
            code_dir: "~/Code",
        };
        let mut acts = Default::default();
        let before = w.stage;
        let ask = wizard::window(ctx, &mut w, &seen, &mut acts);
        if w.stage != before {
            ctx.request_repaint();
        }
        if let Some(watched) = acts.terminal() {
            w.away = Some(watched);
        }
        self.apply_ai_acts(ctx, acts);
        match ask {
            Some(Ask::Later) => return self.close_first_run(),
            Some(Ask::Finish) => {
                self.follow_repos(&w);
                self.keep_teams(&w);
                return self.close_first_run();
            }
            Some(Ask::NewSpace) => {
                self.space_dialog = Some(super::spaces_ui::SpaceDialog::New(Default::default()))
            }
            Some(Ask::JoinSpace) => {
                self.space_dialog = Some(super::spaces_ui::SpaceDialog::Join(Default::default()))
            }
            Some(Ask::Browse) => folder::browse(ctx, REPO_PICKER, seen.code_dir),
            None => {}
        }
        self.first_run = Some(w);
    }

    /// The repositories of `~/Code`, those that a project follows already marked.
    fn code_repos(&self) -> Vec<wizard::Repo> {
        let Some(home) = dirs::home_dir() else {
            return Vec::new();
        };
        wizard::repos_in(&home.join("Code"), &self.followed_folders())
    }

    /// The folders projects already have.
    fn followed_folders(&self) -> Vec<std::path::PathBuf> {
        self.ws
            .projects()
            .into_iter()
            .filter_map(|p| p.project.as_ref())
            .filter(|pr| !pr.folder.trim().is_empty())
            .map(|pr| crate::project::normalize_folder(&pr.folder))
            .collect()
    }

    /// The four teams with the AI and the skills proposed for each, from the AIs installed
    /// (Claude Code first, as in `Ai::ALL`) and the skills of this computer.
    fn proposed_teams(&mut self, states: &[AiState]) -> Vec<wizard::TeamDraft> {
        if self.skills_seen.is_none() {
            let projects = self.project_folders();
            self.skills_seen = Some((Instant::now(), crate::skills::installed(&projects)));
        }
        let skills: Vec<(String, String)> = self
            .skills_seen
            .iter()
            .flat_map(|(_, s)| s)
            .map(|s| (s.name.clone(), s.description.clone()))
            .collect();
        wizard::propose_teams(&wizard::team_ais(states), &skills)
    }

    /// Makes a project of each repository ticked, as « Nouveau projet » does.
    fn follow_repos(&mut self, w: &wizard::Wizard) {
        let repos: Vec<(String, String)> = w
            .to_follow()
            .iter()
            .map(|r| (r.name.clone(), r.folder.display().to_string()))
            .collect();
        if repos.is_empty() {
            return;
        }
        for (name, folder) in &repos {
            let id = self.ws.create_project(name, folder);
            crate::docs::sync_project(&mut self.ws, &id);
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        let n = repos.len();
        self.ack(if n == 1 {
            crate::tr!("1 projet ajouté", "1 project added").to_string()
        } else {
            crate::trf!("{n} projets ajoutés", "{n} projects added")
        });
    }

    /// The teams as chosen in their stage go to the space (when it showed).
    fn keep_teams(&mut self, w: &wizard::Wizard) {
        let Some(drafts) = &w.teams else { return };
        let teams = wizard::chosen_teams(drafts, &self.ws.teams);
        if teams != self.ws.teams {
            self.ws.teams = teams;
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// The stages are done (or put off): never shown again, the tutorial comes next.
    fn close_first_run(&mut self) {
        self.first_run = None;
        self.ws.settings.ai_choice_pending = false;
        self.dirty_since.get_or_insert_with(Instant::now);
        self.tour_waits = true;
        self.ctx.request_repaint();
    }
}
