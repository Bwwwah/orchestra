//! Where a debate comes from: an idea (a row of a base named « Idées de fonctionnalités »), a
//! question of the inbox, a text typed in the discussion, or a new task the AI took for a
//! feature (`app/ai_sort.rs`). An idea or a question has one
//! debate going at a time: starting it again gives the one there is.
//!
//! The idea's « Statut » follows its debates (`follow_idea`): « En débat », then « Acceptée »
//! or « Refusée ».

use super::{Debate, SUBJECT_MAX, Status};
use crate::model::{Column, ColumnKind, Database, DbView, Page, Workspace, new_id, split_analysis};
use serde::{Deserialize, Serialize};

/// A row of a base of ideas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idea {
    /// The base's page.
    pub page: String,
    pub row: String,
}

const STATUS_COLS: [&str; 2] = ["statut", "status"];
const PROJECT_COLS: [&str; 2] = ["projet", "project"];

/// A base of ideas is known by its name, in either language.
pub fn is_ideas(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    [
        "idées de fonctionnalités",
        "idees de fonctionnalites",
        "feature ideas",
    ]
    .contains(&t.as_str())
}

/// The space's base of ideas: the first one there is.
pub fn ideas_page(ws: &Workspace) -> Option<&Page> {
    ws.pages
        .iter()
        .find(|p| !p.trashed && p.database.is_some() && is_ideas(&p.title))
}

/// An empty base of ideas, at the root of the space. Its page's id.
pub fn create_ideas(ws: &mut Workspace) -> String {
    let column = |name: &str, kind: ColumnKind, options: Vec<String>| Column {
        id: new_id(),
        name: name.into(),
        kind,
        options,
    };
    let text = |name: &str| column(name, ColumnKind::Text, vec![]);
    let mut states: Vec<String> = vec![crate::tr!("Nouvelle", "New").into()];
    states.extend(
        [Status::Debating, Status::Accepted, Status::Dropped].map(|s| idea_status(s).0.into()),
    );
    let columns = vec![
        text(crate::tr!("Nom", "Name")),
        column(crate::tr!("Statut", "Status"), ColumnKind::Select, states),
        text(crate::tr!("Projet", "Project")),
        text(crate::tr!("Équipe", "Team")),
        text(crate::tr!("Auteur", "Author")),
    ];
    let title = crate::tr!("Idées de fonctionnalités", "Feature ideas");
    let id = ws.create_page(title, None);
    if let Some(p) = ws.page_mut(&id) {
        p.icon = "💡".into();
        p.blocks.clear();
        p.database = Some(Database {
            columns,
            rows: vec![],
            view: DbView::Board,
            sort: None,
            filter: String::new(),
        });
    }
    id
}

/// What an idea's status says for its debates' state, then the words (lowercase, in either
/// language) an existing option may already say it with.
fn idea_status(s: Status) -> (&'static str, &'static [&'static str]) {
    match s {
        Status::Debating | Status::ToDecide => (
            crate::tr!("En débat", "Under debate"),
            &["en débat", "under debate"],
        ),
        Status::Accepted => (
            crate::tr!("Acceptée", "Accepted"),
            &["acceptée", "accepté", "accepted"],
        ),
        Status::Dropped => (
            crate::tr!("Refusée", "Rejected"),
            &["refusée", "refusé", "rejected"],
        ),
    }
}

/// Writes in `idea`'s row where its debates stand: accepted as soon as one is, rejected once
/// all are given up, else under debate.
pub fn follow_idea(ws: &mut Workspace, idea: &Idea) {
    let states: Vec<Status> = ws
        .debates
        .iter()
        .filter(|d| d.idea.as_ref() == Some(idea))
        .map(|d| d.status)
        .collect();
    let state = if states.is_empty() {
        return;
    } else if states.contains(&Status::Accepted) {
        Status::Accepted
    } else if states.iter().all(|s| *s == Status::Dropped) {
        Status::Dropped
    } else {
        Status::Debating
    };
    let (word, known) = idea_status(state);
    let Some(page) = ws.page_mut(&idea.page) else {
        return;
    };
    let Some(db) = page.database.as_mut() else {
        return;
    };
    if !db.rows.iter().any(|r| r.id == idea.row) {
        return;
    }
    let named = |c: &Column| STATUS_COLS.contains(&c.name.trim().to_lowercase().as_str());
    let at = db.columns.iter().position(named).unwrap_or_else(|| {
        db.columns.push(Column {
            id: new_id(),
            name: crate::tr!("Statut", "Status").into(),
            kind: ColumnKind::Select,
            options: vec![],
        });
        db.columns.len() - 1
    });
    let col = &mut db.columns[at];
    let there = col
        .options
        .iter()
        .find(|o| known.contains(&o.trim().to_lowercase().as_str()));
    let value = match there {
        Some(o) => o.clone(),
        None => {
            if col.kind == ColumnKind::Select {
                col.options.push(word.into());
            }
            word.into()
        }
    };
    let id = col.id.clone();
    if let Some(r) = db.rows.iter_mut().find(|r| r.id == idea.row) {
        r.cells.insert(id, value);
    }
    page.touch();
}

/// The last debate `about` picks; one given up doesn't count, so that the proposal can be
/// debated again.
fn going(ws: &Workspace, about: impl Fn(&Debate) -> bool) -> Option<String> {
    ws.debates
        .iter()
        .rev()
        .find(|d| about(d) && d.status != Status::Dropped)
        .map(|d| d.id.clone())
}

/// The debate about question `msg` of the inbox, if there is one.
pub fn of_question(ws: &Workspace, msg: &str) -> Option<String> {
    going(ws, |d| !msg.is_empty() && d.question == msg)
}

/// A debate on `text`: its first line is the subject, and the whole of it is given to the AIs
/// when the subject doesn't say everything.
fn on(text: &str, project: &str) -> Result<Debate, String> {
    let text = text.trim();
    let mut d = Debate::new(text, project);
    if d.subject.is_empty() {
        return Err(crate::tr!(
            "Il n'y a rien à débattre : écris d'abord la proposition.",
            "There is nothing to debate: write the proposal first."
        )
        .into());
    }
    if text.lines().nth(1).is_some() || text.chars().count() > SUBJECT_MAX {
        d.set_details(text);
    }
    Ok(d)
}

fn add(ws: &mut Workspace, d: Debate) -> String {
    let id = d.id.clone();
    ws.debates.push(d);
    id
}

/// Debate `new` was started again from `old`: the tasks debated in `old` go on in `new`, open
/// again if they were closed with it.
pub fn follow_tasks(ws: &mut Workspace, old: &str, new: &str) {
    for pr in ws.pages.iter_mut().filter_map(|p| p.project.as_mut()) {
        let mine = pr.debated().chain(pr.dropped());
        let mine = mine.filter(|g| g.debate.as_deref() == Some(old));
        for id in mine.map(|g| g.id.clone()).collect::<Vec<_>>() {
            pr.set_group_debate(&id, new);
        }
    }
}

/// Debate `id` was given up: the tasks it was about are closed, without sub-tasks. True when
/// there was one.
pub fn close_tasks(ws: &mut Workspace, id: &str) -> bool {
    let mut closed = false;
    for page in ws.pages.iter_mut().filter(|p| !p.trashed) {
        let Some(pr) = page.project.as_mut().filter(|pr| !pr.read_only) else {
            continue;
        };
        let mine = pr.debated().filter(|g| g.debate.as_deref() == Some(id));
        let mine: Vec<String> = mine.map(|g| g.id.clone()).collect();
        if mine.is_empty() {
            continue;
        }
        for g in &mine {
            pr.set_group_closed(g, true);
        }
        page.touch();
        closed = true;
    }
    closed
}

/// The debate on what was typed in the discussion, or asked for as a new task; its id.
/// `project` may be empty.
pub fn from_text(ws: &mut Workspace, text: &str, project: &str) -> Result<String, String> {
    let d = on(text, project)?;
    Ok(add(ws, d))
}

/// The debate on an idea already talked over with an AI (« Demander à l'IA »): `details` has
/// what that gave. Its id. `project` may be empty.
pub fn from_talk(
    ws: &mut Workspace,
    idea: &str,
    details: &str,
    project: &str,
) -> Result<String, String> {
    let mut d = on(idea, project)?;
    d.set_details(details);
    Ok(add(ws, d))
}

/// Takes back debate `id`, just started, before any AI spoke in it. It stays, given up: one
/// removed would come back from another copy of the space. False: too late, or no such debate.
pub fn take_back(ws: &mut Workspace, id: &str) -> bool {
    let found = ws.debates.iter_mut().find(|d| d.id == id);
    found.is_some_and(|d| !d.begun() && d.decide(false).is_ok())
}

/// The debate on question `msg` of the inbox, with the options the responder found; its id.
pub fn from_question(ws: &mut Workspace, msg: &str) -> Result<String, String> {
    if let Some(id) = of_question(ws, msg) {
        return Ok(id);
    }
    let m = ws.inbox.iter().find(|m| m.id == msg).ok_or_else(|| {
        crate::tr!(
            "Cette question n'existe plus.",
            "This question no longer exists."
        )
        .to_string()
    })?;
    // Without the responder's analysis: the two roles make up their own minds.
    let (asked, _) = split_analysis(&m.text);
    let mut text = if asked.trim().is_empty() {
        m.title.clone()
    } else {
        asked.trim().to_string()
    };
    if !m.options.is_empty() {
        text.push_str(crate::tr!(
            "\n\nOptions envisagées :",
            "\n\nOptions considered:"
        ));
        for o in &m.options {
            text.push_str(&format!("\n- {o}"));
        }
    }
    let mut d = on(&text, &m.project)?;
    d.question = msg.into();
    Ok(add(ws, d))
}

/// The debate on an idea, with its other cells and its page's text; its id. The idea goes
/// « En débat ».
pub fn from_idea(ws: &mut Workspace, idea: &Idea) -> Result<String, String> {
    if let Some(id) = going(ws, |d| d.idea.as_ref() == Some(idea)) {
        return Ok(id);
    }
    let gone =
        || crate::tr!("Cette idée n'existe plus.", "This idea no longer exists.").to_string();
    let db = ws
        .page(&idea.page)
        .filter(|p| !p.trashed)
        .and_then(|p| p.database.as_ref())
        .ok_or_else(gone)?;
    let row = db.rows.iter().find(|r| r.id == idea.row).ok_or_else(gone)?;
    // The project that holds the base, else the one the idea names.
    let named = db.cell_named(row, &PROJECT_COLS).map(str::to_lowercase);
    let project = ws.project_of(&idea.page).or_else(|| {
        let named = named?;
        ws.projects()
            .into_iter()
            .find(|p| p.title.trim().to_lowercase() == named)
    });
    if project
        .and_then(|p| p.project.as_ref())
        .is_some_and(|pr| pr.read_only)
    {
        return Err(crate::tr!(
            "Ce projet est en lecture seule.",
            "This project is read-only."
        )
        .into());
    }
    let mut d = on(&db.row_title(row), project.map_or("", |p| p.id.as_str()))?;
    let mut details: Vec<String> = db
        .columns
        .iter()
        .skip(1)
        .filter(|c| !STATUS_COLS.contains(&c.name.trim().to_lowercase().as_str()))
        .filter(|c| c.kind != ColumnKind::Checkbox)
        .filter_map(|c| {
            let v = row.cells.get(&c.id)?.trim();
            (!v.is_empty()).then(|| format!("{} : {v}", c.name))
        })
        .collect();
    let page = row.page.as_deref().and_then(|p| ws.page(p));
    if let Some(p) = page.filter(|p| !p.trashed) {
        let md = crate::store::page_to_markdown(ws, p);
        // Its first line is its title, which is the idea's.
        let body = md.split_once('\n').map_or("", |(_, rest)| rest).trim();
        if !body.is_empty() {
            details.push(format!("\n{body}"));
        }
    }
    d.set_details(&details.join("\n"));
    d.idea = Some(idea.clone());
    let id = add(ws, d);
    follow_idea(ws, idea);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::InboxMsg;

    /// A base of ideas with one, « Un thème clair », for the project « Site ».
    fn space() -> (Workspace, Idea, String) {
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let page = create_ideas(&mut ws);
        let db = ws.page_mut(&page).unwrap().database.as_mut().unwrap();
        let row = db.add_row("Un thème clair");
        for (name, value) in [("Projet", "site"), ("Auteur", "Ana")] {
            let col = db.column_by_name(name).unwrap().id.clone();
            db.rows[0].cells.insert(col, value.into());
        }
        (ws, Idea { page, row }, site)
    }

    fn status(ws: &Workspace, idea: &Idea) -> String {
        let db = ws.page(&idea.page).unwrap().database.as_ref().unwrap();
        let row = db.rows.iter().find(|r| r.id == idea.row).unwrap();
        db.cell_named(row, &STATUS_COLS).unwrap_or("").to_string()
    }

    fn debate<'a>(ws: &'a mut Workspace, id: &str) -> &'a mut Debate {
        ws.debates.iter_mut().find(|d| d.id == id).unwrap()
    }

    #[test]
    fn the_base_of_ideas_is_known_by_its_name() {
        for yes in [
            "Idées de fonctionnalités",
            " idées de Fonctionnalités ",
            "Feature ideas",
        ] {
            assert!(is_ideas(yes), "{yes}");
        }
        assert!(!is_ideas("Idées") && !is_ideas(""));
        let (mut ws, idea, _) = space();
        assert_eq!(ideas_page(&ws).unwrap().id, idea.page);
        ws.page_mut(&idea.page).unwrap().trashed = true;
        assert!(ideas_page(&ws).is_none());
    }

    #[test]
    fn an_idea_is_debated_once_and_goes_under_debate() {
        let (mut ws, idea, site) = space();
        assert_eq!(status(&ws, &idea), "Nouvelle");
        let id = from_idea(&mut ws, &idea).unwrap();
        assert_eq!(status(&ws, &idea), "En débat");
        let d = debate(&mut ws, &id).clone();
        assert_eq!((d.subject.as_str(), &d.project), ("Un thème clair", &site));
        assert_eq!(d.details, "Projet : site\nAuteur : Ana");
        assert_eq!(from_idea(&mut ws, &idea).unwrap(), id, "the same debate");
        assert_eq!(ws.debates.len(), 1);
        // The words were there: no option added twice.
        let db = ws.page(&idea.page).unwrap().database.as_ref().unwrap();
        assert_eq!(db.status_col().unwrap().options.len(), 4);
    }

    #[test]
    fn an_idea_follows_the_decision_of_its_debates() {
        let (mut ws, idea, _) = space();
        let first = from_idea(&mut ws, &idea).unwrap();
        let again = debate(&mut ws, &first).again("Client", "Exploitation");
        let second = add(&mut ws, again);
        // Given up, but another debate on it goes on.
        debate(&mut ws, &first).decide(false).unwrap();
        follow_idea(&mut ws, &idea);
        assert_eq!(status(&ws, &idea), "En débat");
        debate(&mut ws, &second).decide(false).unwrap();
        follow_idea(&mut ws, &idea);
        assert_eq!(status(&ws, &idea), "Refusée");
        // It can be debated again, and accepted.
        let third = from_idea(&mut ws, &idea).unwrap();
        assert!(third != first && third != second);
        assert_eq!(status(&ws, &idea), "En débat");
        debate(&mut ws, &third).status = Status::Accepted;
        follow_idea(&mut ws, &idea);
        assert_eq!(status(&ws, &idea), "Acceptée");
    }

    #[test]
    fn a_base_made_by_hand_gets_the_status_it_lacks() {
        let (mut ws, idea, _) = space();
        let db = ws.page_mut(&idea.page).unwrap().database.as_mut().unwrap();
        db.columns.retain(|c| c.name != "Statut");
        from_idea(&mut ws, &idea).unwrap();
        assert_eq!(status(&ws, &idea), "En débat");
        let db = ws.page(&idea.page).unwrap().database.as_ref().unwrap();
        assert_eq!(db.status_col().unwrap().options, ["En débat"]);
    }

    #[test]
    fn an_idea_without_a_name_gone_or_read_only_is_not_debated() {
        let (mut ws, idea, site) = space();
        let gone = Idea {
            row: "absent".into(),
            ..idea.clone()
        };
        assert!(from_idea(&mut ws, &gone).is_err());
        let read_only = |ws: &mut Workspace, on: bool| {
            let p = ws.page_mut(&site).unwrap();
            p.project.as_mut().unwrap().read_only = on;
        };
        read_only(&mut ws, true);
        assert!(from_idea(&mut ws, &idea).is_err());
        read_only(&mut ws, false);
        let db = ws.page_mut(&idea.page).unwrap().database.as_mut().unwrap();
        let title = db.columns[0].id.clone();
        db.rows[0].cells.insert(title, "  ".into());
        assert!(from_idea(&mut ws, &idea).is_err());
        assert!(ws.debates.is_empty());
        assert_eq!(status(&ws, &idea), "Nouvelle");
    }

    #[test]
    fn a_question_is_debated_whole_with_its_options() {
        let (mut ws, _, site) = space();
        ws.inbox.push(InboxMsg {
            id: "q1".into(),
            kind: "question".into(),
            project: site.clone(),
            title: "Question sur Site".into(),
            text: "Garder l'export ?\nIl ne sert plus.".into(),
            options: vec!["Le garder".into(), "Le retirer".into()],
            ..serde_json::from_str(r#"{"id":"","at":0,"kind":"","title":""}"#).unwrap()
        });
        assert_eq!(of_question(&ws, "q1"), None);
        let id = from_question(&mut ws, "q1").unwrap();
        let d = debate(&mut ws, &id).clone();
        assert_eq!(
            (d.subject.as_str(), &d.project),
            ("Garder l'export ?", &site)
        );
        assert!(d.details.contains("Il ne sert plus.") && d.details.contains("- Le retirer"));
        assert_eq!(from_question(&mut ws, "q1").unwrap(), id);
        assert_eq!(of_question(&ws, "q1"), Some(id));
        assert!(from_question(&mut ws, "absent").is_err());
    }

    #[test]
    fn a_task_follows_its_debate_started_again() {
        let (mut ws, _, site) = space();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let debated = pr.add_group("Export", Some("a"));
        pr.set_group_plan(&debated, Some(Default::default()));
        // Its sub-tasks are already there: its debate stays the one they come from.
        pr.add_group("Import", Some("a"));
        follow_tasks(&mut ws, "autre", "b");
        follow_tasks(&mut ws, "a", "b");
        let pr = ws.page(&site).unwrap().project.as_ref().unwrap();
        let debates: Vec<_> = pr.groups.iter().map(|g| g.debate.as_deref()).collect();
        assert_eq!(debates, [Some("b"), Some("a")]);
    }

    #[test]
    fn a_task_closes_with_its_debate_and_opens_again_with_the_next() {
        let (mut ws, _, site) = space();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let g = pr.add_group("Export", Some("a"));
        pr.set_group_plan(&g, Some(Default::default()));
        // Already with its teams: they go on.
        let started = pr.add_group("Import", Some("a"));
        let step = pr.add_step("Import : lire", "moi");
        pr.set_step_group(&step, Some(&started), &[]);
        let count = |ws: &Workspace| {
            let pr = ws.page(&site).unwrap().project.as_ref().unwrap();
            (pr.debated().count(), pr.dropped().count(), pr.steps.len())
        };
        assert!(!close_tasks(&mut ws, "autre"));
        assert!(close_tasks(&mut ws, "a"));
        assert_eq!(count(&ws), (0, 1, 1));
        assert!(!close_tasks(&mut ws, "a"), "once");
        follow_tasks(&mut ws, "a", "b");
        assert_eq!(count(&ws), (1, 0, 1));
        // A project that is only read stays as it is.
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        pr.read_only = true;
        assert!(!close_tasks(&mut ws, "b"));
        assert_eq!(count(&ws), (1, 0, 1));
    }

    #[test]
    fn a_debate_from_a_talk_is_taken_back_until_an_ai_speaks() {
        use crate::debate::Side;
        let (mut ws, _, site) = space();
        let id = from_talk(&mut ws, "Un export PDF", "Avis : oui.", &site).unwrap();
        let d = debate(&mut ws, &id).clone();
        assert_eq!((d.subject.as_str(), &d.project), ("Un export PDF", &site));
        assert_eq!(d.details, "Avis : oui.");
        assert!(take_back(&mut ws, &id));
        assert_eq!(debate(&mut ws, &id).status, Status::Dropped);
        assert!(!take_back(&mut ws, &id), "once");

        let id = from_talk(&mut ws, "Un export PDF", "", "").unwrap();
        debate(&mut ws, &id).argue(Side::First, "Oui", "codex").unwrap();
        assert!(!take_back(&mut ws, &id));
        assert_eq!(debate(&mut ws, &id).status, Status::Debating);
        assert!(!take_back(&mut ws, "absent"));
        assert!(from_talk(&mut ws, " ", "Avis", &site).is_err());
    }

    #[test]
    fn a_typed_text_keeps_its_details_only_when_the_subject_is_not_enough() {
        let mut ws = Workspace::default();
        let id = from_text(&mut ws, " Un thème clair ", "").unwrap();
        assert!(debate(&mut ws, &id).details.is_empty());
        let long = "mot ".repeat(200);
        let id = from_text(&mut ws, &long, "").unwrap();
        assert_eq!(debate(&mut ws, &id).details, long.trim());
        assert!(from_text(&mut ws, " \n", "").is_err());
    }
}
