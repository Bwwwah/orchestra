//! The folder of a project: « Parcourir… », the same wherever it is set, the field in the head
//! of a project that has none or whose folder is gone, and its change, asked first when a
//! session is at work in the folder left.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{self, hues, palette, typo};

/// The form the folder picker answers to, for a project that exists.
const PICKER: &str = "project-folder";

/// A project's folder being changed.
#[derive(Default)]
pub(in crate::app) struct FolderChange {
    /// The project a folder is being picked for: another screen may show meanwhile.
    picking: Option<String>,
    /// The project and its new folder, until the person confirms.
    asking: Option<(String, String)>,
}

/// What the head's folder field asks for.
#[derive(Debug, PartialEq)]
pub(super) enum FolderAsk {
    Browse,
    Set(String),
}

/// « Parcourir… »: true when clicked. `main`: no folder is given yet, it is the thing to do.
pub(in crate::app) fn browse_button(ui: &mut egui::Ui, main: bool) -> bool {
    ui.add_enabled_ui(!folder_picker::busy(), |ui| {
        kit::button(ui, crate::tr!("Parcourir…", "Browse…"), main)
    })
    .inner
    .on_hover_text(crate::tr!(
        "Choisir le dossier dans le Finder / l'explorateur",
        "Pick the folder in the Finder / file explorer"
    ))
    .on_disabled_hover_text(crate::tr!("Fenêtre de choix ouverte", "Picker window open"))
    .clicked()
}

/// Opens the system's picker for `form`, on the folder `from` when it is there.
pub(in crate::app) fn browse(ctx: &egui::Context, form: &'static str, from: &str) {
    let from = Some(crate::project::normalize_folder(from)).filter(|p| p.is_dir());
    let prompt = crate::tr!("Dossier du projet", "Project folder");
    folder_picker::start(ctx, form, prompt, from.or_else(dirs::home_dir));
}

/// Whether `folder`, as typed, is a full path to a folder of this computer.
fn is_there(folder: &str) -> bool {
    let path = crate::project::normalize_folder(folder);
    path.is_absolute() && path.is_dir()
}

/// The project's folder, in its head, while it has none or it isn't on this computer (moved, a
/// disk unplugged, a project shared by someone else): typed or picked. What is typed is kept
/// aside until it is a folder.
pub(super) fn folder_field(ui: &mut egui::Ui, page_id: &str, pr: &Project) -> Option<FolderAsk> {
    let kept = pr.folder.trim();
    if pr.read_only || is_there(kept) {
        return None;
    }
    let key = egui::Id::unique(("project-folder-draft", page_id));
    let draft: Option<String> = ui.data(|d| d.get_temp(key));
    let mut draft = draft.unwrap_or_else(|| kept.to_string());
    let mut ask = None;
    let line = egui::vec2(ui.available_width(), kit::BUTTON_H);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let field = ui.allocate_ui_with_layout(line, layout, |ui| {
        if browse_button(ui, true) {
            ask = Some(FolderAsk::Browse);
        }
        let hint = crate::tr!(
            "Dossier du projet, ex. ~/Code/mon-projet",
            "Project folder, e.g. ~/Code/my-project"
        );
        ui.add(
            egui::TextEdit::singleline(&mut draft)
                .hint_text(faces::hint(ui, hint))
                .font(faces::Faces::OURS.code(12.5))
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(f32::INFINITY),
        )
    });
    let field = field.inner;
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(key, draft.clone()));
    }
    if field.lost_focus() && is_there(&draft) {
        ui.data_mut(|d| d.remove_temp::<String>(key));
        ask.get_or_insert(FolderAsk::Set(draft.trim().to_string()));
    } else if !field.has_focus() && !draft.trim().is_empty() {
        let gone = crate::tr!(
            "Ce dossier n'existe pas sur cette machine.",
            "This folder doesn't exist on this computer."
        );
        let gone = RichText::new(gone).font(typo::text(typo::CAPTION));
        ui.add(egui::Label::new(gone.color(hues(ui).orange)).wrap());
    }
    ask
}

/// Asked before the folder changes under a session at work: Some(true) to change it.
fn question(ui: &mut egui::Ui, old: &str, new: &str, t: &Tone) -> Option<bool> {
    let say = |ui: &mut egui::Ui, text: &str| {
        let text = RichText::new(text).font(typo::text(typo::TEXT));
        ui.add(egui::Label::new(text.color(palette::TEXT_SECOND)).wrap());
    };
    let title = crate::tr!(
        "Changer le dossier du projet ?",
        "Change the project's folder?"
    );
    style::modal_title(ui, title, t);
    ui.add_space(8.0);
    say(
        ui,
        crate::tr!(
            "Une session travaille en ce moment dans l'ancien dossier. Elle y continue jusqu'à sa fin ; les prochaines partiront du nouveau.",
            "A session is at work in the old folder right now. It goes on there until it ends; the next ones start from the new one."
        ),
    );
    ui.add_space(8.0);
    for (name, folder) in [
        (crate::tr!("Ancien", "Old"), old),
        (crate::tr!("Nouveau", "New"), new),
    ] {
        let line = RichText::new(format!("{name} : {}", tilde(folder)));
        let line = line.font(typo::code(typo::CAPTION)).color(palette::TEXT);
        ui.add(egui::Label::new(line).wrap());
    }
    ui.add_space(8.0);
    say(
        ui,
        crate::tr!(
            "Les tâches et les pages du projet restent.",
            "The project's tasks and pages stay."
        ),
    );
    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        let yes = kit::button(ui, crate::tr!("Changer le dossier", "Change the folder"), true);
        let no = kit::button(ui, crate::tr!("Garder l'ancien", "Keep the old one"), false);
        match (yes.clicked(), no.clicked()) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            _ => None,
        }
    })
    .inner
}

impl NotesApp {
    /// « Parcourir… » for the project `id`.
    pub(in crate::app) fn pick_project_folder(&mut self, ctx: &egui::Context, id: &str) {
        let pr = self.ws.page(id).and_then(|p| p.project.as_ref());
        let Some(pr) = pr.filter(|pr| !pr.read_only && !folder_picker::busy()) else {
            return;
        };
        browse(ctx, PICKER, &pr.folder);
        self.folder_change.picking = Some(id.to_string());
    }

    /// Gives the project `id` the folder `new`, or asks first when a session is at work in the
    /// one it has.
    pub(in crate::app) fn set_project_folder(&mut self, id: &str, new: String) {
        let pr = self.ws.page(id).and_then(|p| p.project.as_ref());
        let Some(old) = pr.filter(|pr| !pr.read_only).map(|pr| pr.folder.trim()) else {
            return;
        };
        let path = crate::project::normalize_folder;
        if !old.is_empty() && path(old) == path(&new) {
            return;
        }
        if !old.is_empty() && self.at_work_on(id) {
            self.folder_change.asking = Some((id.to_string(), new));
        } else {
            self.change_project_folder(id, &new);
        }
    }

    /// An autonomous session runs on the project, or an AI wrote in its folder a moment ago.
    fn at_work_on(&self, id: &str) -> bool {
        let now = crate::model::now_ms();
        let live = self.agents.by_project.get(id);
        self.orch.runs.iter().any(|r| r.project == id)
            || live.is_some_and(|l| l.iter().any(|s| s.is_live(now)))
    }

    fn change_project_folder(&mut self, id: &str, new: &str) {
        crate::docs::change_folder(&mut self.ws, id, new);
        crate::docs::sync_project(&mut self.ws, id);
        self.dirty_since.get_or_insert_with(Instant::now);
        self.ack(crate::trf!(
            "Dossier du projet : {}",
            "Project folder: {}",
            tilde(new)
        ));
    }

    /// Takes the folder picked, whatever screen shows, and asks about it when it has to.
    pub(in crate::app) fn folder_change_window(&mut self, ctx: &egui::Context) {
        if let Some(dir) = folder_picker::take(PICKER)
            && let Some(id) = self.folder_change.picking.take()
        {
            self.set_project_folder(&id, dir.display().to_string());
        }
        let Some((id, new)) = self.folder_change.asking.clone() else {
            return;
        };
        let pr = self.ws.page(&id).and_then(|p| p.project.as_ref());
        let Some(old) = pr.map(|pr| pr.folder.clone()) else {
            self.folder_change.asking = None;
            return;
        };
        let (t, l) = crate::app::settings::screen_look();
        let resp = style::modal("project-folder-window", &l).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(280.0, 480.0));
            question(ui, &old, &new, &t)
        });
        let close = resp.should_close().then_some(false);
        if let Some(yes) = resp.inner.or(close) {
            self.folder_change.asking = None;
            if yes {
                self.change_project_folder(&id, &new);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Default)]
    struct Tested {
        pr: Project,
        asked: Vec<FolderAsk>,
        answer: Option<bool>,
        fonts: bool,
    }

    fn harness(folder: &str, draw: fn(&mut egui::Ui, &mut Tested)) -> Harness<'static, Tested> {
        let s = Tested {
            pr: Project::new(folder),
            ..Default::default()
        };
        let mut h = Harness::builder().with_size([420.0, 400.0]).build_ui_state(
            move |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                style::skin(ui);
                draw(ui, s);
            },
            s,
        );
        h.run();
        h
    }

    fn field(folder: &str) -> Harness<'static, Tested> {
        harness(folder, |ui, s| {
            s.asked.extend(folder_field(ui, "p1", &s.pr));
        })
    }

    const GONE: &str = "Ce dossier n'existe pas sur cette machine.";

    #[test]
    fn a_project_without_its_folder_offers_to_browse() {
        let mut h = field("");
        assert!(h.query_by_label(GONE).is_none(), "nothing given yet");
        let r = h.get_by_label("Parcourir…").rect();
        assert!(r.left() >= 0.0 && r.right() <= 420.0, "{r:?}");
        h.get_by_label("Parcourir…").click();
        h.run();
        assert_eq!(h.state().asked, [FolderAsk::Browse]);
        let h = field("/nulle/part/orchestra");
        h.get_by_label(GONE);
        h.get_by_label("Parcourir…");
        // On this computer, or read-only: nothing to set here.
        let here = std::env::temp_dir().display().to_string();
        assert!(field(&here).query_by_label("Parcourir…").is_none());
        let mut h = field("");
        h.state_mut().pr.read_only = true;
        h.run();
        assert!(h.query_by_label("Parcourir…").is_none());
    }

    /// Typed letter by letter, the field stays; the project only gets a folder that is there.
    #[test]
    fn a_typed_folder_is_given_once_it_is_one() {
        let mut h = field("");
        let input = |h: &Harness<'static, Tested>| {
            h.get_by_role(egui::Role::TextInput).focus();
        };
        input(&h);
        h.run();
        for c in ["/", "n", "o", "n"] {
            h.event(egui::Event::Text(c.into()));
            h.run();
        }
        h.key_press(egui::Key::Enter);
        h.run();
        h.get_by_label(GONE);
        assert!(h.state().asked.is_empty() && h.state().pr.folder.is_empty());
        let here = std::env::temp_dir().display().to_string();
        input(&h);
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.event(egui::Event::Text(here.clone()));
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().asked, [FolderAsk::Set(here)]);
    }

    #[test]
    fn a_session_at_work_is_told_before_the_change() {
        for (label, yes) in [("Changer le dossier", true), ("Garder l'ancien", false)] {
            let mut h = harness("", |ui, s| {
                let (t, _) = crate::app::settings::screen_look();
                s.answer = question(ui, "/avant/site", "/après/site", &t).or(s.answer);
            });
            h.get_by_label("Ancien : /avant/site");
            h.get_by_label("Nouveau : /après/site");
            h.get_by_label_contains("Une session travaille");
            h.get_by_label(label).click();
            h.run();
            assert_eq!(h.state().answer, Some(yes));
        }
    }
}
