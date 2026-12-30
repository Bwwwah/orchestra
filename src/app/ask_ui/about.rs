//! What a question of « Demander à l'IA » is about: the project named in its words, found
//! without any AI, and what the AI will read to answer.

use crate::app::chat_history::NO_PROJECT;
use crate::app::settings::fold;
use crate::model::Workspace;

/// The shortest project name looked for in a question (letters and digits): under it, « a » or
/// « ui » would be found everywhere.
const NAME_MIN: usize = 3;

/// `text` as words, in lower case without accents: « l'Atelier-photo » is « l atelier photo ».
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The one project of `projects` (id, name) that `text` names, in whole words, whatever the
/// case and the accents. None when it names none, or several: nothing says which one is meant.
pub(super) fn named(text: &str, projects: &[(String, String)]) -> Option<String> {
    let text = words(text);
    let names: Vec<(&str, Vec<String>)> = projects
        .iter()
        .map(|(id, name)| (id.as_str(), words(name)))
        .filter(|(_, name)| name.iter().map(|w| w.chars().count()).sum::<usize>() >= NAME_MIN)
        .collect();
    let mut found: Vec<&str> = vec![];
    let mut at = 0;
    while at < text.len() {
        let here = |name: &[String]| text[at..].starts_with(name);
        // « Orchestra web » is not « Orchestra » too: the longest name takes its words.
        let longest = names
            .iter()
            .filter(|(_, n)| here(n))
            .map(|(_, n)| n.len())
            .max();
        let Some(longest) = longest else {
            at += 1;
            continue;
        };
        for (id, _) in names.iter().filter(|(_, n)| n.len() == longest && here(n)) {
            if !found.contains(id) {
                found.push(id);
            }
        }
        at += longest;
    }
    match found[..] {
        [one] => Some(one.to_string()),
        _ => None,
    }
}

/// What the AI has to answer a question with.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Reads {
    /// The project's folder: its code, or its documents.
    Code,
    Documents,
    /// The project has no folder, or this one isn't on this computer: what Orchestra knows of
    /// the project, no file.
    NoFolder,
    Missing(String),
    /// No project: neither a folder nor a project.
    Nothing,
}

impl Reads {
    /// For a question about `project` (`NO_PROJECT`: none).
    pub(super) fn of(ws: &Workspace, project: &str) -> Reads {
        let page = ws.page(project).filter(|_| project != NO_PROJECT);
        let Some(pr) = page.and_then(|p| p.project.as_ref()) else {
            return Reads::Nothing;
        };
        let folder = pr.folder.trim();
        if folder.is_empty() {
            Reads::NoFolder
        } else if !crate::project::normalize_folder(folder).is_dir() {
            Reads::Missing(folder.to_string())
        } else if pr
            .code
            .unwrap_or_else(|| crate::project::detected_code(folder))
        {
            Reads::Code
        } else {
            Reads::Documents
        }
    }

    /// The project's folder can't be read, which the person may not expect.
    pub(super) fn lacks(&self) -> bool {
        matches!(self, Reads::NoFolder | Reads::Missing(_))
    }

    /// Said over the field; `name`: the project's.
    pub(super) fn said(&self, name: &str) -> String {
        match self {
            Reads::Code => crate::trf!(
                "L'IA lira le code et les décisions du projet {name}.",
                "The AI will read the code and the decisions of the project {name}."
            ),
            Reads::Documents => crate::trf!(
                "L'IA lira les documents et les décisions du projet {name}.",
                "The AI will read the documents and the decisions of the project {name}."
            ),
            Reads::NoFolder => crate::trf!(
                "Le projet {name} n'a pas de dossier : l'IA n'ouvrira aucun fichier. Elle lira seulement ce qu'Orchestra en sait : état des lieux, tâches, décisions et pages.",
                "The project {name} has no folder: the AI will open no file. It will only read what Orchestra knows of it: state of play, tasks, decisions and pages."
            ),
            Reads::Missing(folder) => crate::trf!(
                "Le dossier du projet {name} est introuvable sur cet ordinateur ({folder}) : l'IA n'ouvrira aucun fichier. Elle lira seulement ce qu'Orchestra en sait : état des lieux, tâches, décisions et pages.",
                "The folder of the project {name} can't be found on this computer ({folder}): the AI will open no file. It will only read what Orchestra knows of it: state of play, tasks, decisions and pages."
            ),
            Reads::Nothing => crate::tr!(
                "Question générale : l'IA ne lira aucun de tes dossiers ni de tes projets.",
                "General question: the AI will read none of your folders or projects."
            )
            .to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, names: &[&str]) -> Option<String> {
        // Each project's id is its rank.
        let projects: Vec<(String, String)> = names
            .iter()
            .enumerate()
            .map(|(i, n)| (i.to_string(), n.to_string()))
            .collect();
        named(text, &projects)
    }

    #[test]
    fn a_project_is_found_by_its_name_in_whole_words() {
        let names = ["Orchestra", "Dépenses", "Atelier photo"];
        let is = |text: &str, want: Option<&str>| {
            assert_eq!(found(text, &names).as_deref(), want, "{text}");
        };
        is("Faut-il un thème clair dans Orchestra ?", Some("0"));
        is("ORCHESTRA rame", Some("0"));
        is("Que manque-t-il à l’orchestra?", Some("0"));
        is("Et depenses, on en est où ?", Some("1"));
        is("Dans atelier-photo, par quoi commencer ?", Some("2"));
        // Twice the same project is still one.
        is("Orchestra, toujours Orchestra", Some("0"));
        is("Un orchestral, des orchestras", None);
        is("Un atelier de photo", None);
        is("Une question", None);
        is("", None);
    }

    #[test]
    fn two_projects_named_choose_none() {
        assert_eq!(found("Du Site à l'Atelier", &["Site", "Atelier"]), None);
        // Two projects of the same name: nothing says which one.
        assert_eq!(found("Le site", &["Site", "Site"]), None);
    }

    #[test]
    fn the_longest_name_wins_over_the_one_it_holds() {
        let names = ["Orchestra", "Orchestra web"];
        assert_eq!(
            found("Où en est Orchestra Web ?", &names).as_deref(),
            Some("1")
        );
        assert_eq!(found("Où en est Orchestra ?", &names).as_deref(), Some("0"));
        assert_eq!(found("Orchestra ou Orchestra web ?", &names), None);
    }

    #[test]
    fn a_name_too_short_or_empty_is_not_looked_for() {
        assert_eq!(
            found("Il y a une UI, en C++", &["A", "UI", "C++", "", "  "]),
            None
        );
        assert_eq!(found("Le R2D2 ?", &["R2D2"]).as_deref(), Some("0"));
    }
}
