//! A message of the AI in a conversation turned, in one click, into a project task, a
//! decision or a page (« + Tâche », « + Décision », « + Page » under each answer). The thread
//! queues the click (`queue`), the app applies it to the workspace on its next frame.

use eframe::egui;

use crate::model::Workspace;
use crate::project::Project;

/// What a message becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Task,
    Decision,
    Page,
}

/// A click under an answer, waiting for the app.
#[derive(Clone, Debug)]
pub struct Action {
    pub project: String,
    /// The conversation it is in (`chat_history`), which keeps count of what came out of it.
    pub chat: String,
    pub kind: Kind,
    /// The answer, as Markdown.
    pub text: String,
    /// The AI that wrote it (« Claude Code »…), empty when unknown.
    pub by: String,
}

/// The longest task title taken from a message; the whole message goes in its details.
pub const TITLE_MAX: usize = 120;
/// The longest task details.
pub const DETAILS_MAX: usize = 4000;
/// The longest decision: whole paragraphs up to this, then « … ».
pub const DECISION_MAX: usize = 1500;
/// The longest page title.
pub const PAGE_TITLE_MAX: usize = 80;

fn key() -> egui::Id {
    egui::Id::unique("chat-message-actions")
}

fn done_key(project: &str, text: &str, kind: Kind) -> egui::Id {
    egui::Id::unique(("chat-message-action-done", project, text, kind))
}

/// Queue a click for the app; the message remembers it, so its link says it was done.
pub fn queue(ctx: &egui::Context, a: Action) {
    ctx.data_mut(|d| {
        d.insert_temp(done_key(&a.project, &a.text, a.kind), true);
        d.get_temp_mut_or_default::<Vec<Action>>(key()).push(a);
    });
}

/// The clicks since the last frame.
pub fn take(ctx: &egui::Context) -> Vec<Action> {
    ctx.data_mut(|d| d.remove_temp::<Vec<Action>>(key()))
        .unwrap_or_default()
}

/// This message was already turned into this kind (during this run of the app).
pub fn done(ctx: &egui::Context, project: &str, text: &str, kind: Kind) -> bool {
    ctx.data(|d| d.get_temp::<bool>(done_key(project, text, kind)))
        .unwrap_or(false)
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    format!(
        "{}…",
        text.chars().take(max - 1).collect::<String>().trim_end()
    )
}

/// The task a message makes: its first line as the title, the whole message as its details
/// when there is more to it. None for an empty message.
pub fn task_of(md: &str) -> Option<(String, String)> {
    let md = md.trim();
    let title = crate::richtext::one_line(md, TITLE_MAX);
    if title.is_empty() {
        return None;
    }
    let whole = crate::richtext::one_line(md, usize::MAX);
    let details = if whole == title && !md.contains('\n') {
        String::new()
    } else {
        cut(md, DETAILS_MAX)
    };
    Some((title, details))
}

/// The decision a message makes: the message, cut after whole paragraphs when it is long.
pub fn decision_of(md: &str) -> Option<String> {
    let md = md.trim();
    if md.is_empty() {
        return None;
    }
    if md.chars().count() <= DECISION_MAX {
        return Some(md.to_string());
    }
    let mut out = String::new();
    for para in md.split("\n\n") {
        let next = if out.is_empty() {
            para.to_string()
        } else {
            format!("{out}\n\n{para}")
        };
        if next.chars().count() > DECISION_MAX - 1 {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        return Some(cut(md, DECISION_MAX));
    }
    Some(format!("{}\n\n…", out.trim_end()))
}

/// Adds the message's task to the project; its title, or None when there was nothing to add.
pub fn add_task(pr: &mut Project, md: &str) -> Option<String> {
    let (title, details) = task_of(md)?;
    let id = pr.add_step(&title, crate::project::SOURCE_ACCEPTED);
    if let Some(s) = pr.steps.iter_mut().find(|s| s.id == id) {
        s.description = details;
    }
    Some(title)
}

/// Notes the message as a decision of the project, signed by `author` and the AI that wrote it.
pub fn add_decision(pr: &mut Project, md: &str, author: &str, by: &str) -> bool {
    let Some(text) = decision_of(md) else {
        return false;
    };
    pr.add_decision(&text, author, by, crate::model::now_ms());
    true
}

/// A page of the project made of the message: its first line as the title, the message as its
/// blocks, and a last line saying where it comes from. The new page's id and title.
pub fn add_page(ws: &mut Workspace, project: &str, md: &str, by: &str) -> Option<(String, String)> {
    let md = md.trim();
    ws.page(project)?;
    let mut title = crate::richtext::one_line(md, PAGE_TITLE_MAX);
    if title.is_empty() {
        return None;
    }
    let mut blocks = crate::store::page_from_markdown(&format!("# _\n{md}"), "_").blocks;
    blocks.retain(|b| !(b.kind == crate::model::BlockKind::Paragraph && b.text.trim().is_empty()));
    // A message starting with a heading: the heading is the page's title, not its first block.
    if let Some(first) = blocks.first()
        && matches!(
            first.kind,
            crate::model::BlockKind::Heading1
                | crate::model::BlockKind::Heading2
                | crate::model::BlockKind::Heading3
        )
        && crate::richtext::one_line(&first.text, PAGE_TITLE_MAX) == title
    {
        blocks.remove(0);
    }
    // A sentence as a title: without its final period or colon (an ellipsis stays).
    let trimmed = title.trim_end_matches([':', '.']).trim_end();
    if !trimmed.is_empty() && !title.ends_with("...") {
        title = trimmed.to_string();
    }
    let from = if by.is_empty() {
        crate::tr!(
            "Tiré d'une conversation avec l'IA.",
            "Taken from a conversation with the AI."
        )
        .to_string()
    } else {
        crate::trf!(
            "Tiré d'une conversation avec {}.",
            "Taken from a conversation with {}.",
            by
        )
    };
    blocks.push(crate::model::Block::new(
        crate::model::BlockKind::Paragraph,
        format!("_{from}_"),
    ));
    let id = ws.create_page(&title, Some(project.to_string()));
    if let Some(p) = ws.page_mut(&id) {
        p.blocks = blocks;
    }
    Some((id, title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_takes_the_first_line_and_keeps_the_message() {
        let md = "## Export : ajouter le CSV\n\nIl faut une option dans le menu.\n- colonne date";
        let (title, details) = task_of(md).unwrap();
        assert_eq!(title, "Export : ajouter le CSV");
        assert_eq!(details, md);
        // One line: no details repeating the title.
        assert_eq!(
            task_of("  Relire le README  ").unwrap(),
            ("Relire le README".into(), String::new())
        );
        assert!(task_of("   \n ").is_none());
        let long = "a".repeat(300);
        assert_eq!(task_of(&long).unwrap().0.chars().count(), TITLE_MAX);
    }

    #[test]
    fn a_long_decision_keeps_whole_paragraphs() {
        assert_eq!(
            decision_of(" On garde SQLite. ").unwrap(),
            "On garde SQLite."
        );
        assert!(decision_of("").is_none());
        let p = "x".repeat(600);
        let md = format!("{p}\n\n{p}\n\n{p}");
        let d = decision_of(&md).unwrap();
        assert_eq!(d, format!("{p}\n\n{p}\n\n…"));
        assert!(d.chars().count() <= DECISION_MAX + 3);
        // One paragraph too long: cut.
        let one = "y".repeat(3000);
        assert_eq!(decision_of(&one).unwrap().chars().count(), DECISION_MAX);
    }

    #[test]
    fn adds_the_task_and_the_decision_to_the_project() {
        let mut pr = Project::new("/tmp/x");
        let title = add_task(&mut pr, "Tests : couvrir l'export\n\nAvec un fichier vide.").unwrap();
        assert_eq!(title, "Tests : couvrir l'export");
        let s = &pr.steps[0];
        assert_eq!(s.title, title);
        assert_eq!(s.source, crate::project::SOURCE_ACCEPTED);
        assert!(s.by_person());
        assert!(s.description.contains("Avec un fichier vide."));
        assert!(add_task(&mut pr, " ").is_none());
        assert_eq!(pr.steps.len(), 1);

        assert!(add_decision(
            &mut pr,
            "On garde SQLite : un seul fichier.",
            "Ana",
            "Claude Code"
        ));
        assert!(!add_decision(&mut pr, "", "Ana", "Claude Code"));
        assert_eq!(pr.decisions.len(), 1);
        let d = &pr.decisions[0];
        assert_eq!(
            (d.text.as_str(), d.author.as_str(), d.ai.as_str()),
            ("On garde SQLite : un seul fichier.", "Ana", "Claude Code")
        );
        assert!(d.at > 0);
    }

    #[test]
    fn makes_a_page_of_the_project_from_the_message() {
        let mut ws = Workspace::default();
        let pid = ws.create_project("Projet", "/tmp/x");
        let md =
            "# Plan de test\n\nTrois parcours :\n\n- créer\n- modifier\n\n```sh\ncargo test\n```";
        let (id, title) = add_page(&mut ws, &pid, md, "Codex").unwrap();
        assert_eq!(title, "Plan de test");
        let p = ws.page(&id).unwrap();
        assert_eq!(p.title, "Plan de test");
        assert_eq!(p.parent.as_deref(), Some(pid.as_str()));
        // The heading became the title; the rest is kept, with where it comes from.
        let texts: Vec<&str> = p.blocks.iter().map(|b| b.text.as_str()).collect();
        assert!(!texts.contains(&"Plan de test"), "{texts:?}");
        assert!(
            texts.contains(&"créer") && texts.contains(&"modifier"),
            "{texts:?}"
        );
        assert!(
            p.blocks
                .iter()
                .any(|b| b.kind == crate::model::BlockKind::Code && b.text.contains("cargo test"))
        );
        assert!(texts.last().unwrap().contains("Codex"), "{texts:?}");
        // Nothing to make, or no such project: no page.
        assert!(add_page(&mut ws, &pid, "  ", "").is_none());
        assert!(add_page(&mut ws, "inconnu", "Texte", "").is_none());
        // A sentence: its final period is not part of the title.
        let (_, title) = add_page(&mut ws, &pid, "Oui, pour les déplacements.", "").unwrap();
        assert_eq!(title, "Oui, pour les déplacements");
    }
}
