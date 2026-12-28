//! The skills active in a project that an autonomous session of it doesn't read, for want of a
//! validation (`skills::autonomous`): found as the session starts, then said on one line, each
//! a link to its skill. Nothing is validated from here.

use super::*;
use crate::app::style::{palette, typo};
use crate::skills::{autonomous, github, link};

/// The names of those of the project in `folder`; `open`: its `autonomous::open_roots`.
pub(in crate::app) fn unread_in(folder: &std::path::Path, open: &[link::Root]) -> Vec<String> {
    let mut roots = link::user_roots();
    roots.extend(link::project_roots(folder));
    autonomous::unread(&github::added(&github::store_dir()), &roots, open)
}

/// The line, nothing when `names` is empty; the skill clicked.
pub(in crate::app) fn unread_line(ui: &mut egui::Ui, names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let said = if names.len() == 1 {
            crate::tr!(
                "Skill actif non lu, car pas validé pour une IA seule :",
                "Active skill not read, as it isn't validated for an AI alone:"
            )
        } else {
            crate::tr!(
                "Skills actifs non lus, car pas validés pour une IA seule :",
                "Active skills not read, as they aren't validated for an AI alone:"
            )
        };
        let font = typo::text(typo::CAPTION);
        ui.label(RichText::new(said).font(font).color(palette::BLOCKED));
        for name in names {
            let link = RichText::new(name)
                .font(typo::medium(typo::CAPTION))
                .color(palette::ACCENT_LIGHT);
            let link = ui
                .add(egui::Label::new(link).sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::tr!("Voir ce skill", "See this skill"));
            if link.clicked() {
                out = Some(name.clone());
            }
        }
    });
    out
}

impl NotesApp {
    /// Opens the window of the skill `name` on the screen Skills, for the project `id`.
    pub(in crate::app) fn show_skill(&mut self, id: &str, name: &str) {
        self.show_skills_of(id);
        let projects = self.project_folders();
        self.read_added_skills(projects);
        let mut added = self.skill_add.added.iter();
        let found = added.find(|a| a.fetched.name.eq_ignore_ascii_case(name));
        if let Some(dir) = found.map(|a| a.dir.clone()) {
            self.skill_detail(dir);
        }
    }

    /// `show_skill`, with the request that makes it usable by an AI working alone open: what it
    /// can run, then the person's click. Nothing is validated from here; one whose check found
    /// a danger only shows why it can't be.
    pub(in crate::app) fn ask_alone(&mut self, id: &str, name: &str) {
        self.show_skill(id, name);
        let mut added = self.skill_add.added.iter();
        let Some(a) = added.find(|a| a.fetched.name.eq_ignore_ascii_case(name)) else {
            self.fail(crate::tr!(
                "Ce skill n'est plus dans Orchestra.",
                "This skill is no longer in Orchestra."
            ));
            return;
        };
        let scan = a.fetched.scan.as_ref();
        let danger = scan.is_none_or(|r| r.verdict() == crate::skills::scan::Verdict::Danger);
        if danger || autonomous::validated_as_listed(&a.fetched) {
            return;
        }
        let dir = a.dir.clone();
        let holds = crate::skills::preview::read(&dir);
        self.skill_add.switch_note = None;
        self.skill_add.autonomous_ask = Some((dir, holds));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn draw(names: &[&str]) -> Harness<'static, Option<String>> {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let mut h = Harness::builder().with_size([640.0, 100.0]).build_ui_state(
            move |ui, out: &mut Option<String>| {
                if crate::app::fonts_ready(ui)
                    && let Some(name) = unread_line(ui, &names)
                {
                    *out = Some(name);
                }
            },
            None,
        );
        h.run();
        h
    }

    #[test]
    fn each_skill_not_read_is_a_link() {
        let mut h = draw(&["pdf", "tdd"]);
        h.get_by_label("Skills actifs non lus, car pas validés pour une IA seule :");
        h.get_by_label("tdd").click();
        h.run();
        assert_eq!(h.state().as_deref(), Some("tdd"));
        draw(&["pdf"]).get_by_label("Skill actif non lu, car pas validé pour une IA seule :");
    }

    #[test]
    fn nothing_is_said_when_all_are_read() {
        assert!(draw(&[]).query_by_label_contains("non lu").is_none());
    }
}
