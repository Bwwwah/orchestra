//! Who chooses the skills of a project: the AI (« Automatique ») or the person (« Manuel »).
//! The choice is the project's (`Project::skill_picker`), shared with it like its modules, and
//! made on the screen Skills.
//!
//! It takes the place of a setting that held for all of Orchestra (`model::SkillSuggest`):
//! `take_over` gives each project of a space what that setting meant, once, and one message
//! says so, with « Passer en Manuel » (`start_asks::Ask::Picker`).

use crate::model::{SkillSuggest, Workspace};
use crate::project::Project;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Picker {
    /// Skills are added without a click, within the rules of `skills::auto`.
    #[default]
    Auto,
    /// The person's skills only: none is added without a click.
    Manual,
}

impl Project {
    /// Who chooses the skills of this project; « Automatique » as long as nobody said.
    pub fn skills_picked_by(&self) -> Picker {
        self.skill_picker.unwrap_or_default()
    }
}

/// Gives the projects of `ws` what the former setting meant, the first time this version opens
/// the space: « Je choisis » is « Manuel », the two others « Automatique ». A choice already
/// made on a project stays. Whether there is something to save.
///
/// To be called before the pages are compared for edits: nobody edited these ones, and a shared
/// project mustn't win over another member's copy for that.
pub fn take_over(ws: &mut Workspace) -> bool {
    if ws.stand_in || std::mem::replace(&mut ws.skill_pickers_set, true) {
        return false;
    }
    let manual = ws.settings.skill_suggest == SkillSuggest::Choose;
    if manual {
        // Those of the trash too: they may come back.
        for pr in ws.pages.iter_mut().filter_map(|p| p.project.as_mut()) {
            pr.skill_picker.get_or_insert(Picker::Manual);
        }
    }
    // Nothing changed for who has no project yet.
    if !ws.projects().is_empty() && !std::mem::replace(&mut ws.settings.skill_picker_told, true) {
        tell(ws, manual);
    }
    true
}

fn tell(ws: &mut Workspace, manual: bool) {
    if manual {
        let title = crate::tr!(
            "Skills : tes projets restent en Manuel",
            "Skills: your projects stay on Manual"
        );
        let text = crate::tr!(
            "« Je choisis » devient « Manuel », un réglage propre à chaque projet. Rien n'est ajouté à tes projets sans ton clic. Des suggestions s'affichent maintenant dans Réglages › Skills.\n\nUn nouveau projet commence en « Automatique » : Orchestra peut y ajouter lui-même des skills d'auteurs connus, si le contrôle de sécurité n'a rien relevé. Le réglage se change en haut de Réglages › Skills.",
            "« I choose » becomes « Manual », a setting of each project. Nothing is added to your projects without your click. Suggestions now show in Settings › Skills.\n\nA new project starts on « Automatic »: Orchestra may add skills from known authors to it by itself, if the security check found nothing. The setting is changed at the top of Settings › Skills."
        );
        ws.notify(super::monthly::KIND, "", title, text, None);
    } else {
        crate::start_asks::send(ws, "", crate::start_asks::Ask::Picker(Default::default()));
    }
}

/// The projects of `ws` « Passer en Manuel » would change, by page id.
pub fn automatic(ws: &Workspace) -> Vec<String> {
    let may = |pr: &Project| !pr.read_only && pr.skills_picked_by() == Picker::Auto;
    let projects = ws.projects().into_iter();
    let these = projects.filter(|p| p.project.as_ref().is_some_and(may));
    these.map(|p| p.id.clone()).collect()
}

/// Makes `picker` the choice of the project `id`; false when it can't be edited or is gone.
pub fn choose(ws: &mut Workspace, id: &str, picker: Picker) -> bool {
    let page = ws.page_mut(id).filter(|p| !p.trashed);
    let Some(pr) = page.and_then(|p| p.project.as_mut()) else {
        return false;
    };
    if pr.read_only {
        return false;
    }
    if pr.skills_picked_by() != picker {
        pr.skill_picker = Some(picker);
        pr.touch();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Page;
    use crate::start_asks::Ask;

    fn space(former: SkillSuggest, projects: &[&str]) -> Workspace {
        let mut ws = Workspace::default();
        ws.settings.skill_suggest = former;
        for id in projects {
            let mut p = Page::new(*id, None);
            p.id = id.to_string();
            p.project = Some(Project::default());
            ws.pages.push(p);
        }
        ws
    }

    fn picker(ws: &Workspace, id: &str) -> Picker {
        ws.page(id).unwrap().project.as_ref().unwrap().skills_picked_by()
    }

    #[test]
    fn the_former_setting_is_taken_over_once() {
        for (former, wanted) in [
            (SkillSuggest::Choose, Picker::Manual),
            (SkillSuggest::Propose, Picker::Auto),
            (SkillSuggest::Auto, Picker::Auto),
        ] {
            let mut ws = space(former, &["a", "b"]);
            ws.page_mut("b").unwrap().trashed = true;
            let updated = ws.page("a").unwrap().updated;
            assert!(take_over(&mut ws));
            assert_eq!((picker(&ws, "a"), picker(&ws, "b")), (wanted, wanted));
            assert_eq!(ws.page("a").unwrap().updated, updated, "nobody edited it");
            // Kept as it was, for the spaces not opened yet and the older versions.
            assert_eq!(ws.settings.skill_suggest, former);
            // One message, with its button only when there is something to change.
            assert_eq!(ws.inbox.len(), 1);
            let button = matches!(ws.inbox[0].asks, Some(Ask::Picker(_)));
            assert_eq!(button, wanted == Picker::Auto);
            // A new project, then the next launch.
            let mut p = Page::new("c", None);
            p.id = "c".into();
            p.project = Some(Project::default());
            ws.pages.push(p);
            assert!(!take_over(&mut ws));
            assert_eq!(picker(&ws, "c"), Picker::Auto);
            assert_eq!(ws.inbox.len(), 1);
        }
    }

    #[test]
    fn a_choice_already_made_stays() {
        let mut ws = space(SkillSuggest::Choose, &["a", "b"]);
        let pr = ws.page_mut("a").unwrap().project.as_mut().unwrap();
        pr.skill_picker = Some(Picker::Auto);
        take_over(&mut ws);
        assert_eq!(picker(&ws, "a"), Picker::Auto);
        assert_eq!(picker(&ws, "b"), Picker::Manual);
    }

    #[test]
    fn the_change_is_told_once_whatever_the_space() {
        // Without a project there is nothing to tell yet.
        let mut empty = space(SkillSuggest::Propose, &[]);
        assert!(take_over(&mut empty));
        assert!(empty.inbox.is_empty() && !empty.settings.skill_picker_told);
        let mut first = space(SkillSuggest::Propose, &["a"]);
        take_over(&mut first);
        // The settings follow the person into the next space.
        let mut second = space(SkillSuggest::Propose, &["b"]);
        second.settings = first.settings.clone();
        assert!(take_over(&mut second));
        assert!(second.inbox.is_empty());
        // A file that couldn't be read is left alone.
        let mut broken = space(SkillSuggest::Choose, &["a"]);
        broken.stand_in = true;
        assert!(!take_over(&mut broken));
    }

    #[test]
    fn a_read_only_project_keeps_its_choice() {
        let mut ws = space(SkillSuggest::Propose, &["a", "b"]);
        ws.page_mut("b").unwrap().project.as_mut().unwrap().read_only = true;
        assert_eq!(automatic(&ws), ["a"]);
        assert!(choose(&mut ws, "a", Picker::Manual));
        assert!(!choose(&mut ws, "b", Picker::Manual));
        assert!(!choose(&mut ws, "gone", Picker::Manual));
        assert_eq!((picker(&ws, "a"), picker(&ws, "b")), (Picker::Manual, Picker::Auto));
        assert!(automatic(&ws).is_empty());
    }

    /// Absent or unknown, it is automatic; it goes with a shared project, and a copy that went
    /// through an older version doesn't erase it.
    #[test]
    fn the_choice_is_read_and_shared_with_the_project() {
        for json in ["{}", r#"{"skill_picker":"later"}"#, r#"{"skill_picker":7}"#] {
            let pr: Project = serde_json::from_str(json).unwrap();
            assert_eq!(pr.skills_picked_by(), Picker::Auto, "{json}");
            assert!(!serde_json::to_string(&pr).unwrap().contains("skill_picker"));
        }
        let at = |updated, skill_picker| {
            let mut p = Page::new("P", None);
            (p.id, p.updated) = ("p".into(), updated);
            p.project = Some(Project { skill_picker, shared: true, ..Default::default() });
            crate::project::shareable(&p)
        };
        let (auto, manual) = (Some(Picker::Auto), Some(Picker::Manual));
        for (ours, theirs, wanted) in [
            // The copy edited last wins.
            (at(1, auto), at(2, manual), Picker::Manual),
            (at(2, auto), at(1, manual), Picker::Auto),
            // The other says nothing.
            (at(1, manual), at(2, None), Picker::Manual),
            (at(2, None), at(1, manual), Picker::Manual),
        ] {
            let mut merged = ours.clone();
            crate::collab::merge_page(&mut merged, &theirs);
            assert_eq!(merged.project.unwrap().skills_picked_by(), wanted);
            let mut mine = Workspace::default();
            mine.pages.push(ours);
            let mut disk = Workspace::default();
            disk.pages.push(theirs);
            crate::collab::merge_disk(&mut mine, &disk);
            assert_eq!(picker(&mine, "p"), wanted);
        }
    }
}
