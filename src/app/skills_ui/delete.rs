//! « Supprimer » on a skill: Orchestra's own goes to the trash at once, with where it was
//! switched on; one of an AI's folder after a window that shows which folders go, and which
//! stay (`skills::bin`). Then a message on the screen, with « Annuler ».

use super::*;
use crate::app::style::{palette, typo};
use crate::skills::bin::{self, Item, Refused};
use crate::skills::{Origin, Scope, Skill, github, link};
use crate::trash::Ref;
use std::path::{Path, PathBuf};

/// The skill of an AI's folder the person asked to delete, until they answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Asking {
    name: String,
    /// What would go to the trash.
    items: Vec<Item>,
    /// Its folders in the project shown that Git tracks: left alone.
    tracked: Vec<PathBuf>,
    /// Its folders reached through a link out of the skill folders: left alone.
    elsewhere: Vec<PathBuf>,
}

/// The skill last deleted, until it is put back.
pub(super) struct Deleted {
    /// Where it waits in the trash.
    at: Ref,
    said: String,
}

impl Deleted {
    pub(super) fn said(&self) -> String {
        self.said.clone()
    }
}

/// The folders of the skill read from `dir` by an AI: all its copies that the person put for all
/// projects or in the project `id`, sorted by what may be done with each.
fn asking(installed: &[Skill], dir: &Path, id: &str, roots: &[bin::Root]) -> Option<Asking> {
    let of = |k: &&Skill| k.paths.iter().any(|p| p == dir);
    let name = &installed.iter().find(of)?.name;
    let mut out = Asking {
        name: name.clone(),
        ..Default::default()
    };
    let here = |k: &&Skill| match &k.scope {
        Scope::Global => true,
        Scope::Project { id: of, .. } => of == id,
    };
    let same = installed.iter().filter(here);
    let same = same.filter(|k| k.origin == Origin::Installed);
    let same = same.filter(|k| k.name.to_lowercase() == name.to_lowercase());
    for path in same.flat_map(|k| &k.paths) {
        match bin::check(path, roots) {
            Ok(item) => out.items.push(item),
            Err(Refused::Tracked) => out.tracked.push(path.clone()),
            Err(Refused::Outside | Refused::Provided) => out.elsewhere.push(path.clone()),
        }
    }
    Some(out)
}

/// Said once the skill `name` is deleted.
fn deleted_label(name: &str) -> String {
    crate::trf!(
        "« {name} » est dans la corbeille, pour {} jours.",
        "« {name} » is in the trash, for {} days.",
        crate::trash::KEEP_DAYS
    )
}

/// What the window says: the folders that go to the trash, then those left alone and why. Gives
/// (deleted, cancelled).
fn question(ui: &mut egui::Ui, a: &Asking, t: &Tone, l: &Look) -> (bool, bool) {
    let say = |ui: &mut egui::Ui, text: &str| {
        let text = RichText::new(text).font(typo::text(typo::TEXT));
        ui.add(egui::Label::new(text.color(palette::TEXT_SECOND)).wrap());
    };
    let list = |ui: &mut egui::Ui, paths: &[&PathBuf]| {
        for p in paths {
            let is_link = std::fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
            let mut text = crate::app::projects::tilde(&p.to_string_lossy());
            if is_link {
                text += crate::tr!(
                    " (un lien : le dossier où il mène reste en place)",
                    " (a link: the folder it leads to stays in place)"
                );
            }
            let text = RichText::new(text).monospace().size(12.0);
            ui.add(egui::Label::new(text.color(palette::TEXT)).wrap());
        }
    };
    let title = crate::trf!("Supprimer « {} » ?", "Delete « {} »?", a.name);
    crate::app::style::modal_title(ui, &title, t);
    ui.add_space(8.0);
    if !a.items.is_empty() {
        say(
            ui,
            &crate::trf!(
                "Va dans la corbeille d'Orchestra pour {} jours. Tes IA ne le liront plus à leur prochaine session.",
                "Goes to Orchestra's trash for {} days. Your AIs no longer read it from their next session.",
                crate::trash::KEEP_DAYS
            ),
        );
        let paths: Vec<&PathBuf> = a.items.iter().map(|i| &i.path).collect();
        list(ui, &paths);
        ui.add_space(8.0);
    }
    if !a.tracked.is_empty() {
        say(
            ui,
            crate::tr!(
                "Suivi par Git dans ce projet, donc Orchestra n'y touche pas. Pour l'enlever, supprime-le du dépôt :",
                "Tracked by Git in this project, so Orchestra leaves it alone. To remove it, delete it from the repository:"
            ),
        );
        list(ui, &a.tracked.iter().collect::<Vec<_>>());
        ui.add_space(8.0);
    }
    if !a.elsewhere.is_empty() {
        say(
            ui,
            crate::tr!(
                "Hors des dossiers de skills de tes IA, donc Orchestra n'y touche pas :",
                "Outside your AIs' skill folders, so Orchestra leaves it alone:"
            ),
        );
        list(ui, &a.elsewhere.iter().collect::<Vec<_>>());
        ui.add_space(8.0);
    }
    if a.items.is_empty() {
        let close = button(ui, crate::tr!("Fermer", "Close"), t, l);
        return (false, close.clicked());
    }
    risky_buttons(ui, crate::tr!("Supprimer", "Delete"), t, l)
}

impl NotesApp {
    /// « Supprimer » on the skill in `dir`, the project `id` being shown (empty: none).
    pub(super) fn delete_skill(&mut self, dir: &Path, id: &str) {
        if self.skill_add.added.iter().any(|a| a.dir == dir) {
            match self.trash_our_skill(dir) {
                Ok(deleted) => self.say_deleted(deleted),
                Err(e) => self.fail(e),
            }
            return;
        }
        let roots = bin::user_roots(&self.project_folders());
        let installed = self.skills_seen.as_ref().map_or(&[][..], |(_, k)| k);
        self.skill_add.deleting = asking(installed, dir, id, &roots);
    }

    /// Puts the skill of Orchestra in `dir` in the trash: its copy, and its links in the AIs'
    /// folders, for all projects and in each project.
    pub(super) fn trash_our_skill(&mut self, dir: &Path) -> Result<Deleted, String> {
        let gone = || {
            crate::tr!(
                "Ce skill n'est plus dans Orchestra.",
                "This skill is no longer in Orchestra."
            )
        };
        let added = &self.skill_add.added;
        let name = added.iter().find(|a| a.dir == dir).ok_or_else(gone)?;
        let name = name.fetched.name.clone();
        let folders = self.project_folders().into_iter().map(|p| p.folder);
        let folders: Vec<PathBuf> = folders.filter(|f| f.is_dir()).collect();
        let user = link::user_roots();
        let items = bin::of_orchestra(&github::store_dir(), dir, &user, &folders);
        let deleted = items.and_then(|items| self.trash_skill(&name, true, &items))?;
        // Its new version, shown and not installed, goes with it.
        let s = &mut self.skill_add;
        if s.from == AddFrom::Update(dir.to_path_buf()) && !s.busy {
            s.pending = None;
            s.note = None;
        }
        s.updates.remove(dir);
        Ok(deleted)
    }

    fn trash_skill(&mut self, name: &str, ours: bool, items: &[Item]) -> Result<Deleted, String> {
        let me = self.my_name();
        let at = self.ws.trash_skill(name, ours, items, &me).map_err(|e| {
            crate::trf!(
                "« {name} » n'est pas supprimé : {e}",
                "« {name} » isn't deleted: {e}"
            )
        })?;
        // Its files are already in the trash: what says where they go back is written now.
        self.save_now();
        self.skill_add.for_project = None;
        self.relist_skills();
        Ok(Deleted {
            at,
            said: deleted_label(name),
        })
    }

    fn say_deleted(&mut self, deleted: Deleted) {
        self.skill_add.gained = None;
        self.skill_add.deleted = Some(deleted);
    }

    /// What the last deletion says on the screen, while the skill is still in the trash.
    pub(super) fn deleted_said(&self) -> Option<String> {
        let d = self.skill_add.deleted.as_ref()?;
        let there = |it: &crate::trash::TrashedItem| Ref::Item(it.id.clone()) == d.at;
        let there = self.ws.trash.iter().any(there);
        there.then(|| d.said())
    }

    /// « Annuler »: the skill last deleted is back where it was.
    pub(super) fn undo_deleted(&mut self) {
        let Some(deleted) = self.skill_add.deleted.take() else {
            return;
        };
        match self.ws.restore(&deleted.at) {
            Ok(()) => {
                self.save_now();
                self.skill_add.for_project = None;
                self.relist_skills();
                self.ack(crate::tr!(
                    "Le skill est remis comme avant.",
                    "The skill is back as it was."
                ));
            }
            Err(e) => {
                self.skill_add.deleted = Some(deleted);
                self.fail(e);
            }
        }
    }

    /// The window that asks before a skill of an AI's folder goes.
    pub(super) fn delete_window(&mut self, ctx: &egui::Context, t: &Tone, l: &Look) {
        let Some(asked) = self.skill_add.deleting.clone() else {
            return;
        };
        let resp = crate::app::style::modal("skill-delete-window", l).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(280.0, 520.0));
            question(ui, &asked, t, l)
        });
        let (yes, no) = resp.inner;
        if !(yes || no || resp.should_close()) {
            return;
        }
        self.skill_add.deleting = None;
        if !yes {
            return;
        }
        // Git may track it since the window opened.
        let roots = bin::user_roots(&self.project_folders());
        let changed = |i: &Item| bin::check(&i.path, &roots).as_ref() != Ok(i);
        if asked.items.iter().any(changed) {
            self.skills_seen = None;
            self.fail(crate::trf!(
                "« {} » a changé entre-temps : rien n'est supprimé.",
                "« {} » changed meanwhile: nothing is deleted.",
                asked.name
            ));
            return;
        }
        match self.trash_skill(&asked.name, false, &asked.items) {
            Ok(deleted) => self.say_deleted(deleted),
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// (fonts ready, what is asked, the answer).
    type State = (bool, Asking, (bool, bool));

    fn harness(asking: Asking) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([560.0, 500.0]).build_ui_state(
            |ui, (ready, asking, answer): &mut State| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                let (t, l) = (tone(true), crate::app::settings::look(true));
                let (yes, no) = question(ui, asking, &t, &l);
                answer.0 |= yes;
                answer.1 |= no;
            },
            (false, asking, (false, false)),
        );
        h.run();
        h
    }

    fn item(path: &str) -> Item {
        Item {
            path: path.into(),
            project: None,
        }
    }

    #[test]
    fn the_window_shows_the_path_before_it_deletes() {
        let mut h = harness(Asking {
            name: "pdf".into(),
            items: vec![item("/ia/skills/pdf")],
            ..Default::default()
        });
        h.get_by_label("Supprimer « pdf » ?");
        h.get_by_label("/ia/skills/pdf");
        assert!(h.query_by_label_contains("Suivi par Git").is_none());
        h.get_by_label("Annuler").click();
        h.run();
        assert_eq!(h.state().2, (false, true));
        h.run_steps(24);
        h.get_by_label("Supprimer").click();
        h.run();
        assert_eq!(h.state().2, (true, true));
    }

    #[test]
    fn a_skill_tracked_by_git_is_said_and_cant_be_deleted() {
        let mut h = harness(Asking {
            name: "pdf".into(),
            tracked: vec!["/site/.claude/skills/pdf".into()],
            ..Default::default()
        });
        h.get_by_label_contains("Suivi par Git dans ce projet");
        h.get_by_label("/site/.claude/skills/pdf");
        assert!(h.query_by_label("Supprimer").is_none());
        h.get_by_label("Fermer").click();
        h.run();
        assert_eq!(h.state().2, (false, true));
    }

    /// Every copy the person put, for all projects or in the project shown; neither another
    /// project's nor the one the Claude account brings.
    #[test]
    fn all_the_copies_seen_here_are_asked_about() {
        let home = std::env::temp_dir().join(format!("orchestra-del-{}", crate::model::new_id()));
        let project = |id: &str| crate::skills::ProjectFolder {
            id: id.into(),
            title: id.into(),
            folder: home.join(id),
        };
        let projects = [project("p"), project("q")];
        for rel in [
            ".claude/skills/pdf",
            ".copilot/skills/pdf",
            ".claude/skills/synced/a/pdf",
            "p/.claude/skills/pdf",
            "q/.claude/skills/pdf",
        ] {
            std::fs::create_dir_all(home.join(rel)).unwrap();
            std::fs::write(home.join(rel).join("SKILL.md"), "---\nname: pdf\n---\n").unwrap();
        }
        let home = home.canonicalize().unwrap();
        let installed = crate::skills::scan(&home, &|_| None, &projects, None);
        let roots = bin::roots(&home, &|_| None, &projects);
        let ask = |id: &str| {
            let a = asking(&installed, &home.join(".claude/skills/pdf"), id, &roots).unwrap();
            assert!(a.tracked.is_empty() && a.elsewhere.is_empty());
            let mut paths: Vec<_> = a.items.into_iter().map(|i| i.path).collect();
            paths.sort();
            paths
        };
        let global = [
            home.join(".claude/skills/pdf"),
            home.join(".copilot/skills/pdf"),
        ];
        assert_eq!(ask(""), global);
        assert_eq!(
            ask("p"),
            [&global[..], &[home.join("p/.claude/skills/pdf")]].concat()
        );
        assert_eq!(asking(&installed, Path::new("/none"), "p", &roots), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
