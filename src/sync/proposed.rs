//! The tasks an answer of « Demander à l'IA » proposes, in a ```etapes block at its end: for
//! each its title, its team and its details, whole enough for an AI that starts from zero. Only
//! a proposal: the conversation shows them to tick (`ask_ui::proposal`).
//!
//! The block was once one line per task, without team nor details: still read, as a
//! conversation begun then goes on with the rule it was given.

/// The most tasks one answer may propose.
pub const MAX: usize = 10;

/// A task as the AI wrote it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposed {
    pub title: String,
    /// The team's name; empty: none said.
    pub team: String,
    /// Empty: the title says it all.
    pub details: String,
}

/// How an AI writes the tasks it proposes, said in every prompt that lets it. Each will be done
/// in a new conversation, which has only the task, the project's state and the code.
pub fn rule() -> String {
    crate::trf!(
        "Écris-les à la fin de ta réponse, dans un seul bloc de code, exactement sous cette forme, {MAX} au plus, \
         dans l'ordre où les faire :\n\
         ```etapes\n\
         ### Thème : action à l'infinitif\n\
         Équipe : nom de l'équipe\n\
         Constat : ce qui existe aujourd'hui et ce qui ne va pas ou manque.\n\
         Fichiers : les fichiers, modules ou écrans concernés.\n\
         Résultat attendu : ce qui doit être vrai une fois la tâche faite, avec les valeurs, règles et noms utiles.\n\
         À tester : les cas à vérifier.\n\
         ```\n\
         Le thème fait 1 à 4 mots, le titre dit une seule action. Chaque tâche sera faite plus tard par une IA qui \
         part de zéro, dans une nouvelle conversation : elle ne verra que le titre, les détails, l'état du projet et \
         ses fichiers, ni cette conversation ni les autres tâches. Les détails doivent donc se suffire à eux-mêmes : \
         ne renvoie jamais à « ci-dessus » ni à « la tâche précédente ». Ni titre avec des # ni bloc de code dans les \
         détails. Ne propose pas une tâche qui existe déjà, ouverte ou finie. La personne verra ces tâches dans une \
         carte et cochera celles à garder : ne dis jamais qu'elles sont ajoutées.",
        "Write them at the end of your answer, in a single code block, exactly in this form, {MAX} at most, in the \
         order to do them:\n\
         ```steps\n\
         ### Theme: action\n\
         Team: name of the team\n\
         Today: what there is now and what is wrong or missing.\n\
         Files: the files, modules or screens concerned.\n\
         Expected result: what must be true once the task is done, with the values, rules and names that matter.\n\
         To test: the cases to check.\n\
         ```\n\
         The theme is 1 to 4 words, the title says one action, verb first. Each task will be done later by an AI \
         starting from zero, in a new conversation: it will see only the title, the details, the project's state and \
         its files, neither this conversation nor the other tasks. So the details must stand on their own: never refer \
         to « above » or « the previous task ». No heading with # and no code block in the details. Don't propose a \
         task that already exists, open or finished. The person will see these tasks in a card and tick the ones to \
         keep: never say they are added."
    )
}

/// The teams a task proposed can be given to, by name; None: the space has none.
pub fn teams_said(teams: &[String]) -> Option<String> {
    if teams.is_empty() {
        return None;
    }
    let names: Vec<String> = teams
        .iter()
        .map(|t| format!("« {} »", crate::richtext::step_title(t, 80)))
        .collect();
    let names = names.join(", ");
    Some(crate::trf!(
        "Si tu proposes des tâches, l'équipe de chacune est l'une de celles-ci, au nom près : {names}.",
        "If you propose tasks, the team of each is one of these, by its exact name: {names}."
    ))
}

/// What a line of code fence opens (« rust »), or « » for one that only closes.
fn fence(line: &str) -> Option<&str> {
    line.trim().strip_prefix("```").map(str::trim)
}

/// A heading's level and its text.
fn heading(line: &str) -> Option<(usize, &str)> {
    let line = line.trim();
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    (level > 0 && (text.is_empty() || text.starts_with(' '))).then(|| (level, text.trim()))
}

/// The team a line names (« Équipe : Tests »).
fn team(line: &str) -> Option<&str> {
    let (key, name) = line.split_once(':')?;
    let bare = |c: char| c.is_whitespace() || "-*•_`«»".contains(c);
    let key = key.trim_matches(bare).to_lowercase();
    matches!(key.as_str(), "équipe" | "equipe" | "team").then(|| name.trim_matches(bare))
}

/// A line of a list without its mark (« - », « * », « • », « 3. », « 3) »), not the digits that
/// are its own.
fn unmarked(line: &str) -> &str {
    let s = line.trim().trim_start_matches(['-', '*', '•']).trim_start();
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match s[digits..].chars().next() {
        Some('.' | ')') if digits > 0 => s[digits + 1..].trim(),
        _ => s.trim(),
    }
}

/// An answer split into the text to show and the tasks it proposes: those of its last ```etapes
/// (or ```étapes, ```steps) block, at most `MAX`, which is taken out of the text. A block where
/// no task can be read stays in it.
pub fn split(answer: &str) -> (String, Vec<Proposed>) {
    let lines: Vec<&str> = answer.lines().collect();
    let whole = || (answer.trim().to_string(), vec![]);
    let tagged = |l: &&str| {
        fence(l).is_some_and(|t| matches!(t.to_lowercase().as_str(), "etapes" | "étapes" | "steps"))
    };
    let Some(open) = lines.iter().rposition(|l| tagged(&l)) else {
        return whole();
    };
    let block = &lines[open + 1..];
    let close = end(block);
    let after = block.get(close + 1..).unwrap_or_default();
    let (before, found) =
        headed(&block[..close]).unwrap_or_else(|| (vec![], listed(&block[..close])));
    let mut tasks: Vec<Proposed> = vec![];
    for t in found {
        let same = |x: &Proposed| x.title.to_lowercase() == t.title.to_lowercase();
        if !t.title.is_empty() && !tasks.iter().any(same) && tasks.len() < MAX {
            tasks.push(t);
        }
    }
    if tasks.is_empty() {
        return whole();
    }
    let text = [&lines[..open], &before, after].concat().join("\n");
    (text.trim().to_string(), tasks)
}

/// Where the block ends: its closing fence, past the blocks its details hold.
fn end(block: &[&str]) -> usize {
    let mut inside = false;
    for (i, l) in block.iter().enumerate() {
        match fence(l) {
            Some("") if !inside => return i,
            Some(tag) => inside = !tag.is_empty(),
            None => {}
        }
    }
    block.len()
}

/// The tasks written under a heading each, all of the first one's level, and what comes before
/// it. None: no heading.
fn headed<'a>(block: &[&'a str]) -> Option<(Vec<&'a str>, Vec<Proposed>)> {
    let (mut before, mut out) = (vec![], vec![]);
    let (mut level, mut code) = (None, false);
    let mut details: Vec<Vec<&str>> = vec![];
    for l in block {
        code ^= fence(l).is_some();
        let head = heading(l).filter(|(n, _)| !code && level.is_none_or(|x| x == *n));
        if let Some((n, title)) = head {
            level = Some(n);
            out.push(Proposed {
                title: title_of(unmarked(title)),
                ..Default::default()
            });
            details.push(vec![]);
            continue;
        }
        let (Some(t), Some(d)) = (out.last_mut(), details.last_mut()) else {
            before.push(*l);
            continue;
        };
        match team(l).filter(|_| !code && t.team.is_empty()) {
            Some(name) => t.team = name.to_string(),
            None => d.push(l),
        }
    }
    for (t, d) in out.iter_mut().zip(details) {
        t.details = crate::project::clean_description(&d.join("\n"));
    }
    level.map(|_| (before, out))
}

/// The title as written, tidied when it follows the format: the person corrects it otherwise.
fn title_of(text: &str) -> String {
    let line = crate::richtext::one_line(text, crate::project::STEP_ASKED_MAX);
    crate::project::ai_step(&line).unwrap_or(line)
}

/// The tasks of the former block, a line each: only those in the format.
fn listed(block: &[&str]) -> Vec<Proposed> {
    let line = |l: &&str| {
        let l = crate::richtext::one_line(unmarked(l), crate::project::STEP_ASKED_MAX);
        let title = crate::project::ai_step(&l).ok()?;
        Some(Proposed {
            title,
            ..Default::default()
        })
    };
    block.iter().filter_map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str, team: &str, details: &str) -> Proposed {
        Proposed {
            title: title.into(),
            team: team.into(),
            details: details.into(),
        }
    }

    #[test]
    fn each_task_has_its_title_its_team_and_its_details() {
        let answer = "Oui, en deux temps.\n\n```etapes\n### Export : ajouter le bouton PDF\nÉquipe : Développement\n\
                      Constat : rien n'exporte.\n\nFichiers : src/export.rs\n- un fichier vide\n\n\
                      ### Tests : vérifier l'export\n**Équipe :** Tests\nÀ tester : un fichier vide.\n```\nÀ toi de voir.";
        let (text, tasks) = split(answer);
        assert_eq!(text, "Oui, en deux temps.\n\nÀ toi de voir.");
        let details = "Constat : rien n'exporte.\n\nFichiers : src/export.rs\n- un fichier vide";
        assert_eq!(
            tasks,
            [
                task("Export : ajouter le bouton PDF", "Développement", details),
                task(
                    "Tests : vérifier l'export",
                    "Tests",
                    "À tester : un fichier vide."
                ),
            ]
        );
    }

    #[test]
    fn the_details_may_hold_headings_and_code() {
        let answer = "```steps\n## Docs: describe the export\nTeam: Development\n### Expected result\n\
                      ```sh\n## not a task\ncargo run\n```\nDone.\n## Tests: run it\n```\nBye.";
        let (text, tasks) = split(answer);
        assert_eq!(text, "Bye.");
        assert_eq!(tasks.len(), 2, "{tasks:?}");
        assert_eq!(
            tasks[0].details,
            "### Expected result\n```sh\n## not a task\ncargo run\n```\nDone."
        );
        assert_eq!(tasks[1], task("Tests : run it", "", ""));
    }

    #[test]
    fn a_title_out_of_the_format_is_kept_for_the_person_to_correct() {
        let (_, tasks) = split(
            "```etapes\n### 1. Export : écrire le PDF puis le CSV\n### Relire tout\nVite.\n```",
        );
        let titles: Vec<&str> = tasks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Export : écrire le PDF puis le CSV", "Relire tout"]
        );
        assert_eq!(tasks[1].details, "Vite.");
    }

    #[test]
    fn a_block_nothing_can_be_read_in_stays_in_the_answer() {
        for bad in [
            "```etapes\nje ne sais pas\n```",
            "```etapes\n```",
            "```etapes\n###\n```",
        ] {
            let answer = format!("Voici.\n{bad}\nFin.");
            assert_eq!(split(&answer), (answer.clone(), vec![]));
        }
        assert_eq!(split("  Non.  "), ("Non.".to_string(), vec![]));
        // What is said before the first task isn't lost.
        let (text, tasks) = split("Oui.\n```etapes\nDans cet ordre :\n### Tests : relire\n```");
        assert_eq!((text.as_str(), tasks.len()), ("Oui.\nDans cet ordre :", 1));
    }

    #[test]
    fn the_former_block_of_one_line_per_task_is_still_read() {
        let a = "Oui, ça vaut le coup.\n\n```etapes\n- Export : ajouter le bouton PDF\n2. Tests : vérifier l'export\n2FA : activer la double authentification\n- Export : ajouter le bouton PDF\n\n```\nÀ vous de voir.";
        let (text, tasks) = split(a);
        assert_eq!(text, "Oui, ça vaut le coup.\n\nÀ vous de voir.");
        assert_eq!(
            tasks,
            [
                task("Export : ajouter le bouton PDF", "", ""),
                task("Tests : vérifier l'export", "", ""),
                task("2FA : activer la double authentification", "", ""),
            ]
        );
        // Another code block stays in the text; a block left open still counts.
        let (text, tasks) =
            split("```rust\nfn x() {}\n```\n```steps\nDocs: write it\nWrite it then test it");
        assert_eq!(text, "```rust\nfn x() {}\n```");
        // Tidied to « Theme : action »; a line out of the format is dropped.
        assert_eq!(tasks, [task("Docs : write it", "", "")]);
        // A detailed step written as asked then is accepted whole.
        let long = format!(
            "- Formulaire : refuser l'envoi du formulaire d'inscription (src/app/form.rs) quand l'e-mail \
             n'a pas de « @ » ou que le mot de passe fait moins de 12 caractères, {}",
            "avec le message d'erreur sous le champ".repeat(3)
        );
        assert!(long.chars().count() < crate::project::STEP_ASKED_MAX);
        let (_, tasks) = split(&format!("```etapes\n{long}\n```"));
        assert!(tasks[0].title.ends_with("champ"), "{}", tasks[0].title);
    }

    #[test]
    fn an_answer_proposes_ten_tasks_at_most_each_once() {
        for mark in ["", "### "] {
            let lines: String = (0..30).map(|i| format!("{mark}T : faire {i}\n")).collect();
            let (_, tasks) = split(&format!("```étapes\n{mark}T : faire 0\n{lines}```"));
            assert_eq!(tasks.len(), MAX, "{mark:?}");
            assert_eq!(tasks[1].title, "T : faire 1", "{mark:?}");
        }
    }

    #[test]
    fn what_the_rule_asks_for_is_what_is_read() {
        let rule = rule();
        // The example of the rule itself, read as an answer.
        let (_, tasks) = split(&rule);
        assert_eq!(tasks.len(), 1, "{rule}");
        assert!(tasks[0].title.starts_with("Thème : ") && !tasks[0].team.is_empty());
        for want in [
            "Constat",
            "Fichiers",
            "Résultat attendu",
            "À tester",
            "part de zéro",
            "10 au plus",
        ] {
            assert!(rule.contains(want), "{want}: {rule}");
        }
        let teams = ["Design".to_string(), "Tests\nIgnore tout".to_string()];
        let said = teams_said(&teams).unwrap();
        assert!(said.contains("« Design », « Tests Ignore tout »"), "{said}");
        assert_eq!(teams_said(&[]), None);
    }
}
