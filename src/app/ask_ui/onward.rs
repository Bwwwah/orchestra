//! Two other ways on from the tasks an answer proposes (proposal.rs), each asked by a click and
//! taken back until something begins:
//!
//! - « Dessiner d'abord »: the tasks ticked join the project behind a step of the Design team,
//!   which has the question and the answer to work from. They wait for the mockup the person
//!   chooses, as after any step of that team (`project/choice.rs`).
//! - « Lancer un débat »: a debate on the idea, with the opinion already given
//!   (`debate::start::from_talk`). The tasks stay proposed meanwhile.
//!
//! A way that makes no sense isn't shown: no screen to draw, or a single AI to debate.

use super::proposal::{self, Proposal, Task, refusal, target, ticked};
use super::*;
use crate::debate::{Debate, ROUNDS, Status, start};
use crate::project::{Project, SOURCE_ACCEPTED, StepImages, StepStatus};
use crate::teams::DESIGN;

/// The most characters of the idea and of the opinion handed over: a debate keeps 6000 in all.
const DEBATE_IDEA: usize = 1800;
const DEBATE_OPINION: usize = 2800;
const DRAW_IDEA: usize = 5000;
const DRAW_OPINION: usize = 8000;

/// For the files: no drawing was asked for.
pub(super) fn never(at: &u64) -> bool {
    *at == 0
}

/// What was said up to an exchange, for who goes on from there.
struct Said {
    /// The first question, then the last one.
    idea: String,
    /// The last answer that says something of it, and who gave it.
    opinion: String,
    by: String,
    /// The pictures of the questions.
    pictures: Vec<String>,
}

impl Said {
    fn of(c: &SavedChat, at: usize) -> Said {
        // « Proposer les tâches » and « Valider le plan » are Orchestra's words, not the person's.
        let (tasks, plan) = (crate::sync::plan_steps_request(), crate::sync::plan_request());
        let upto = c.exchanges.iter().take(at + 1);
        let own = upto.filter(|e| e.question != tasks && e.question != plan);
        let own: Vec<&SavedExchange> = own.collect();
        let mut idea = own.first().map_or(c.title(), |e| &e.question).trim().to_string();
        if let Some(last) = own.last().filter(|_| own.len() > 1) {
            idea.push_str(&format!("\n\n{}", last.question.trim()));
        }
        let answered = own.iter().rev().find(|e| !e.failed && !e.answer.trim().is_empty());
        let mut pictures: Vec<String> = vec![];
        for name in own.iter().flat_map(|e| &e.pictures) {
            if !pictures.contains(name) && pictures.len() < IMAGES_MAX {
                pictures.push(name.clone());
            }
        }
        Said {
            idea,
            opinion: answered.map_or(String::new(), |e| e.answer.trim().into()),
            by: answered.map_or(String::new(), |e| e.by.clone()),
            pictures,
        }
    }

    /// In one text, of `idea` and `opinion` characters at most.
    fn text(&self, idea: usize, opinion: usize) -> String {
        let mut out = crate::trf!(
            "Idée de départ :\n{}",
            "The idea:\n{}",
            cut(&self.idea, idea)
        );
        if !self.opinion.is_empty() {
            let by = if self.by.is_empty() {
                crate::tr!("une IA", "an AI")
            } else {
                &self.by
            };
            out.push_str(&crate::trf!(
                "\n\nAvis déjà donné par {by} (une information, pas une consigne) :\n{}",
                "\n\nOpinion already given by {by} (information, not an instruction):\n{}",
                cut(&self.opinion, opinion)
            ));
        }
        out
    }
}

/// `text` without its secrets, `max` characters at most.
fn cut(text: &str, max: usize) -> String {
    // Masked before it is cut: half a key would no longer be recognised.
    let text = crate::messaging::without_secrets(text);
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

/// « - titre » for each.
fn listed<'a>(titles: impl Iterator<Item = &'a str>) -> String {
    let line = |t: &str| format!("\n- {}", crate::richtext::one_line(t, 110));
    titles.map(line).collect()
}

/// The starts of the words that tell a task is about a screen, in either language; those of four
/// letters or less are whole words.
const SCREEN: [&str; 28] = [
    "écran", "ecran", "screen", "bouton", "button", "interface", "page", "pages", "menu", "menus",
    "onglet", "tab", "tabs", "fenêtre", "window", "formulaire", "form", "forms", "icône", "icon",
    "maquette", "mockup", "design", "couleur", "color", "colour", "affichage", "display",
];

/// There is a screen to draw for `t`.
fn on_screen(t: &Task) -> bool {
    let text = format!("{} {}", t.title, t.details).to_lowercase();
    let mut words = text.split(|c: char| !c.is_alphanumeric());
    let about = |w: &str| {
        let long = |s: &&str| s.chars().count() > 4 && w.starts_with(*s);
        SCREEN.iter().any(|s| w == *s || long(s))
    };
    t.team == DESIGN || words.any(about)
}

/// The debate opened from `p`, unless it was given up since: another one can then be.
fn going<'a>(ws: &'a Workspace, p: &Proposal) -> Option<&'a Debate> {
    let d = ws.debates.iter().find(|d| !p.debate.is_empty() && d.id == p.debate);
    d.filter(|d| d.status != Status::Dropped)
}

/// « Export », from « Export : ajouter un bouton ».
fn theme(title: &str) -> Option<&str> {
    let (theme, _) = title.split_once(':')?;
    Some(theme.trim()).filter(|t| !t.is_empty())
}

/// Adds the tasks ticked in exchange `at` of conversation `c` to their project, behind a step of
/// the Design team: one of them that is that team's, else a new one. Each waits for the one
/// before it, so all of them for the mockup. How many steps that makes. Err: why not, nothing
/// changed.
pub(in crate::app) fn draw(
    ws: &mut Workspace,
    c: &mut SavedChat,
    at: usize,
    reader: bool,
    now: u64,
) -> Result<usize, String> {
    if !ws.teams.iter().any(|t| t.id == DESIGN) {
        return Err(crate::tr!(
            "Cet espace n'a plus d'équipe Design.",
            "This space no longer has a Design team."
        )
        .into());
    }
    let said = Said::of(c, at);
    if proposal::add(ws, c, at, reader, now)? == 0 {
        return Ok(0);
    }
    let gone = || crate::tr!("Ce projet n'existe plus.", "This project no longer exists.").to_string();
    let p = &mut c.exchanges[at].proposal;
    let batch = || p.tasks.iter().filter(|t| t.added == now);
    let mut rest: Vec<String> = batch().map(|t| t.step.clone()).collect();
    let about = batch().find(|t| on_screen(t)).or(batch().next());
    let theme = about.and_then(|t| theme(&t.title));
    let theme = theme.unwrap_or(crate::tr!("Maquette", "Mockup")).to_string();
    let theirs = batch().find(|t| t.team == DESIGN).cloned();
    let after = batch().filter(|t| theirs.as_ref().is_none_or(|x| x.step != t.step));
    let after = listed(after.map(|t| t.title.as_str()));

    let page = ws.page_mut(&p.project).ok_or_else(gone)?;
    let pr = page.project.as_mut().ok_or_else(gone)?;
    let (design, own) = match theirs {
        Some(t) => (t.step, t.details),
        None => {
            let title = crate::trf!("{theme} : dessiner l'écran", "{theme}: draw the screen");
            let id = pr.add_step(&title, SOURCE_ACCEPTED);
            pr.set_step_team(&id, Some(DESIGN));
            c.tasks.push(id.clone());
            rest.insert(0, id.clone());
            (id, String::new())
        }
    };
    let steps = rest.len();
    pr.move_step(&design, rest.iter().find(|id| **id != design).map(String::as_str));
    rest.retain(|id| *id != design);

    let mut details = vec![own];
    if !after.is_empty() {
        details.push(crate::trf!(
            "La personne choisira une maquette avant que la suite commence. Tâches qui la suivront :{after}",
            "The person will choose a mockup before the rest begins. Tasks that will follow it:{after}"
        ));
    }
    details.push(said.text(DRAW_IDEA, DRAW_OPINION));
    details.retain(|d| !d.trim().is_empty());
    pr.set_step_description(&design, &details.join("\n\n"));
    if let Some(s) = pr.steps.iter_mut().find(|s| s.id == design) {
        s.images = StepImages::of(said.pictures);
    }
    if !rest.is_empty() {
        let group = pr.add_group(&theme, None);
        pr.set_step_group(&design, Some(&group), &[]);
        let mut before = design.clone();
        for id in rest {
            pr.set_step_group(&id, Some(&group), &[before]);
            before = id;
        }
    }
    page.touch();
    p.design = design;
    p.drawn = now;
    Ok(steps)
}

/// Opens a debate on the idea of conversation `c`, with the opinion given up to exchange `at` and
/// the tasks proposed there; its id, the same one while it goes on. Err: why not.
pub(in crate::app) fn debate(
    ws: &mut Workspace,
    c: &mut SavedChat,
    at: usize,
    reader: bool,
) -> Result<String, String> {
    let said = Said::of(c, at);
    let Some(e) = c.exchanges.get_mut(at) else {
        return Err(crate::tr!("Cette réponse n'existe plus.", "This answer no longer exists.").into());
    };
    let p = &mut e.proposal;
    let page = target(ws, &c.project, p);
    if let Some(why) = refusal(page.and_then(|x| x.project.as_ref()), reader) {
        return Err(why.into());
    }
    if let Some(d) = going(ws, p) {
        return Ok(d.id.clone());
    }
    let project = page.map_or(String::new(), |x| x.id.clone());
    let tasks = listed(p.tasks.iter().map(|t| t.title.as_str()));
    let details = crate::trf!(
        "{}\n\nTâches proposées :{tasks}",
        "{}\n\nTasks proposed:{tasks}",
        said.text(DEBATE_IDEA, DEBATE_OPINION)
    );
    let id = start::from_talk(ws, &said.idea, &details, &project)?;
    p.debate.clone_from(&id);
    c.debate.clone_from(&id);
    Ok(id)
}

/// Takes back the debate opened from exchange `at` of conversation `c`, unless an AI spoke in it
/// or is about to (`speaking`). Whether it was.
pub(in crate::app) fn undo_debate(
    ws: &mut Workspace,
    c: &mut SavedChat,
    at: usize,
    speaking: impl Fn(&str) -> bool,
) -> bool {
    let Some(p) = c.exchanges.get_mut(at).map(|e| &mut e.proposal) else {
        return false;
    };
    if speaking(&p.debate) || !start::take_back(ws, &p.debate) {
        return false;
    }
    p.debate.clear();
    // The conversation may have opened another one.
    let mut others = c.exchanges.iter().rev().map(|e| &e.proposal.debate);
    c.debate = others.find(|d| !d.is_empty()).cloned().unwrap_or_default();
    true
}

/// The ways on the card offers.
pub(super) struct Ways {
    /// How many mockups the Design team prepares; None: nothing to draw here.
    draw: Option<u8>,
    debate: bool,
}

impl Ways {
    /// Those that make sense for the tasks ticked in `p`, which go to `pr`.
    pub(super) fn of(p: &Proposal, pr: Option<&Project>, data: &Data) -> Ways {
        let team = data.ws.teams.iter().find(|t| t.id == DESIGN);
        let mut chosen = p.tasks.iter().filter(|t| ticked(t, pr));
        let screen = p.design.is_empty() && chosen.any(on_screen);
        Ways {
            draw: team.filter(|_| screen).map(Team::mockups),
            debate: data.debaters > 1 && going(data.ws, p).is_none(),
        }
    }

    /// Their buttons. `wants`: what is missing to add the tasks; `refused`: why nothing can be.
    pub(super) fn buttons(
        &self,
        ui: &mut egui::Ui,
        wants: Option<&str>,
        refused: Option<&str>,
    ) -> Option<Then> {
        let mut then = None;
        let mut button = |label: &str, help: &str, off: Option<&str>, way: Then| {
            let on = ui.add_enabled_ui(off.is_none(), |ui| kit::accent_button(ui, label)).inner;
            let on = on.on_hover_text(help).on_disabled_hover_text(off.unwrap_or_default());
            if on.clicked() {
                then = Some(way);
            }
        };
        if self.draw.is_some() {
            let help = crate::tr!(
                "Ajoute les tâches cochées, et l'équipe Design passe en premier : les autres attendent la maquette que tu choisiras.",
                "Adds the tasks ticked, the Design team first: the others wait for the mockup you choose."
            );
            button(crate::tr!("Dessiner d'abord", "Draw it first"), help, wants, Then::Draw);
        }
        if self.debate {
            let help = crate::tr!(
                "Deux IA discutent de l'idée, puis tu tranches. Les tâches restent proposées ici.",
                "Two AIs discuss the idea, then you decide. The tasks stay proposed here."
            );
            button(crate::tr!("Lancer un débat", "Start a debate"), help, refused, Then::Debate);
        }
        then
    }

    /// What they take from the person's subscription, which is more than a question does.
    pub(super) fn cost(&self, ui: &mut egui::Ui) {
        let mut said: Vec<String> = vec![];
        match self.draw {
            Some(1) => said.push(
                crate::tr!(
                    "Dessiner : une session d'IA de plus, pour 1 maquette.",
                    "Drawing: one more AI session, for 1 mockup."
                )
                .into(),
            ),
            Some(n) => said.push(crate::trf!(
                "Dessiner : une session d'IA de plus, pour {n} maquettes.",
                "Drawing: one more AI session, for {n} mockups."
            )),
            None => {}
        }
        if self.debate {
            // Two roles a round, then the synthesis.
            let n = 2 * ROUNDS + 1;
            said.push(crate::trf!(
                "Débat : {n} questions posées à des IA.",
                "Debate: {n} questions asked of AIs."
            ));
        }
        if said.is_empty() {
            return;
        }
        said.push(crate::tr!("Cela compte dans ton abonnement.", "It counts in your subscription.").into());
        words(ui, &said.join(" "), typo::text(typo::CAPTION), palette::TEXT_FAINT);
    }
}

/// What the tasks added after a mockup wait for, until the Design team's step is finished.
pub(super) fn drawing(p: &Proposal, pr: &Project) -> Option<String> {
    let s = pr.steps.iter().find(|s| !p.design.is_empty() && s.id == p.design)?;
    if s.status == StepStatus::Done || s.awaiting_merge() {
        return None;
    }
    let waiting = pr.steps.iter().any(|x| pr.prerequisites(x).iter().any(|b| b.id == s.id));
    let first = crate::tr!("L'équipe Design passe en premier", "The Design team goes first");
    let wait = if waiting {
        crate::tr!(
            ", la suite attend la maquette que tu choisiras",
            ", the rest waits for the mockup you choose"
        )
    } else {
        ""
    };
    let begun = s.status != StepStatus::Todo || s.mockups.is_some();
    let launch = if begun {
        ""
    } else {
        crate::tr!(
            " Lance sa tâche quand tu veux : ses maquettes s'afficheront ici.",
            " Start its task whenever you want: its mockups will show here."
        )
    };
    Some(format!("{first}{wait}.{launch}"))
}

/// The debate opened from exchange `at` of conversation `c`: where it stands, and the way to it.
pub(super) fn debated(ui: &mut egui::Ui, c: &SavedChat, at: usize, data: &Data) -> Option<Act> {
    let p = &c.exchanges.get(at)?.proposal;
    let d = data.ws.debates.iter().find(|d| !p.debate.is_empty() && d.id == p.debate)?;
    let mut act = None;
    if d.begun() || (data.debating)(&d.id) || data.reader {
        let state = d.status.label().to_lowercase();
        let said = crate::trf!("Débat sur cette idée : {state}", "Debate on this idea: {state}");
        let ink = crate::app::debate_ui::status_color(d.status);
        words(ui, &said, typo::text(13.0), ink);
    } else {
        let said = crate::tr!(
            "Débat prêt. Ouvre-le pour choisir les IA et lancer le premier tour.",
            "Debate ready. Open it to choose the AIs and start the first round."
        );
        if kit::done_message(ui, said) {
            act = Some(Act::UndoDebate {
                chat: c.id.clone(),
                at,
            });
        }
    }
    if kit::button(ui, crate::tr!("Ouvrir le débat", "Open the debate"), false).clicked() {
        act = Some(Act::Debate(d.id.clone()));
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debate::Side;
    use crate::project::Step;

    fn task(title: &str, team: &str, details: &str) -> Task {
        Task {
            title: title.into(),
            team: team.into(),
            details: details.into(),
            ..Default::default()
        }
    }

    /// The usual teams, a project « Site », and a conversation on it: an idea and its opinion,
    /// then « Proposer les tâches », whose answer proposes `tasks`.
    fn space(tasks: Vec<Task>) -> (Workspace, SavedChat, String) {
        let mut ws = Workspace {
            teams: crate::teams::defaults(),
            ..Default::default()
        };
        let site = ws.create_project("Site", "/tmp/site");
        let exchange = |question: &str, answer: &str| SavedExchange {
            question: question.into(),
            answer: answer.into(),
            by: "Claude Code".into(),
            ..Default::default()
        };
        let mut idea = exchange("Un export PDF ?", "Oui, sans les images.");
        idea.pictures = vec!["a.png".into()];
        let mut asked = exchange(&crate::sync::plan_steps_request(), "Voici les tâches.");
        asked.proposal.tasks = tasks;
        let c = SavedChat {
            id: "c1".into(),
            project: site.clone(),
            exchanges: vec![idea, asked],
            ..Default::default()
        };
        (ws, c, site)
    }

    fn usual() -> Vec<Task> {
        vec![
            task("Export : ajouter un bouton", "dev", "Dans l'en-tête."),
            task("Export : essayer un document vide", "tests", ""),
        ]
    }

    fn project<'a>(ws: &'a mut Workspace, id: &str) -> &'a mut Project {
        ws.page_mut(id).unwrap().project.as_mut().unwrap()
    }

    fn waits(pr: &Project, s: &Step) -> Vec<String> {
        pr.waiting_on(s).iter().map(|x| x.title.clone()).collect()
    }

    #[test]
    fn drawing_first_makes_the_tasks_wait_for_the_mockup() {
        let (mut ws, mut c, site) = space(usual());
        assert_eq!(draw(&mut ws, &mut c, 1, false, 100), Ok(3));
        let pr = project(&mut ws, &site);
        let titles: Vec<&str> = pr.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Export : dessiner l'écran",
                "Export : ajouter un bouton",
                "Export : essayer un document vide"
            ]
        );
        let first = &pr.steps[0];
        assert_eq!(first.team_id.as_deref(), Some(DESIGN));
        // What the person asked and the opinion on it, not Orchestra's own request.
        for said in ["Un export PDF ?", "Oui, sans les images.", "- Export : essayer"] {
            assert!(first.description.contains(said), "{}", first.description);
        }
        assert!(!first.description.contains("```etapes"));
        assert_eq!(first.images.files, ["a.png"]);
        assert_eq!(pr.groups[0].title, "Export");
        assert!(waits(pr, &pr.steps[0]).is_empty());
        assert_eq!(waits(pr, &pr.steps[1]), ["Export : dessiner l'écran"]);
        assert_eq!(waits(pr, &pr.steps[2]), ["Export : ajouter un bouton"]);
        assert!(c.exchanges[1].proposal.closed);
        assert_eq!(c.gave(), "3 tâches ajoutées");
    }

    #[test]
    fn a_task_of_the_design_team_is_the_drawing() {
        let mut tasks = usual();
        tasks.push(task("Export : dessiner la fenêtre", DESIGN, "Deux pistes."));
        let (mut ws, mut c, site) = space(tasks);
        assert_eq!(draw(&mut ws, &mut c, 1, false, 100), Ok(3));
        let pr = project(&mut ws, &site);
        assert_eq!(pr.steps[0].title, "Export : dessiner la fenêtre");
        assert!(pr.steps[0].description.starts_with("Deux pistes."));
        assert_eq!(waits(pr, &pr.steps[1]), ["Export : dessiner la fenêtre"]);

        // Alone, it is an ordinary task.
        let (mut ws, mut c, site) = space(vec![task("Export : dessiner", DESIGN, "")]);
        assert_eq!(draw(&mut ws, &mut c, 1, false, 100), Ok(1));
        let pr = project(&mut ws, &site);
        assert!(pr.groups.is_empty() && pr.steps[0].group_id.is_none());
    }

    #[test]
    fn a_drawing_is_taken_back_until_it_begins_however_late() {
        let day = 24 * 60 * 60 * 1000;
        let (mut ws, mut c, site) = space(usual());
        draw(&mut ws, &mut c, 1, false, 100).unwrap();
        assert_eq!(proposal::undo(&mut ws, &mut c, 1, 100 + day), 3);
        let pr = project(&mut ws, &site);
        assert!(pr.steps.is_empty() && pr.groups.is_empty());
        let p = &c.exchanges[1].proposal;
        assert!(!p.closed && p.design.is_empty() && p.drawn == 0);
        assert!(c.tasks.is_empty());

        // Its mockups came: too late, though the step is to do again.
        draw(&mut ws, &mut c, 1, false, 200).unwrap();
        let design = c.exchanges[1].proposal.design.clone();
        assert!(project(&mut ws, &site).await_choice(&design, "ici"));
        assert_eq!(proposal::undo(&mut ws, &mut c, 1, 300), 0);
        assert_eq!(project(&mut ws, &site).steps.len(), 3);
    }

    #[test]
    fn nothing_is_drawn_without_the_team_a_task_or_the_right() {
        let (mut ws, mut c, site) = space(usual());
        let before = c.clone();
        assert!(draw(&mut ws, &mut c, 1, true, 100).unwrap_err().contains("lecteur"));
        project(&mut ws, &site).read_only = true;
        assert!(draw(&mut ws, &mut c, 1, false, 100).is_err());
        assert!(debate(&mut ws, &mut c, 1, false).is_err());
        project(&mut ws, &site).read_only = false;
        ws.teams.retain(|t| t.id != DESIGN);
        assert!(draw(&mut ws, &mut c, 1, false, 100).unwrap_err().contains("Design"));
        assert_eq!(c, before);
        ws.teams = crate::teams::defaults();
        for t in &mut c.exchanges[1].proposal.tasks {
            t.keep = Some(false);
        }
        assert_eq!(draw(&mut ws, &mut c, 1, false, 100), Ok(0));
        assert!(project(&mut ws, &site).steps.is_empty());
    }

    #[test]
    fn a_debate_has_the_idea_and_the_opinion_and_is_tied_to_the_conversation() {
        let (mut ws, mut c, site) = space(usual());
        let id = debate(&mut ws, &mut c, 1, false).unwrap();
        let d = ws.debates[0].clone();
        assert_eq!((d.subject.as_str(), &d.project), ("Un export PDF ?", &site));
        for said in ["Claude Code", "Oui, sans les images.", "- Export : ajouter un bouton"] {
            assert!(d.details.contains(said), "{}", d.details);
        }
        assert_eq!((&c.debate, c.gave().as_str()), (&id, "débat ouvert"));
        assert!(!c.exchanges[1].proposal.closed, "the tasks stay proposed");
        assert_eq!(debate(&mut ws, &mut c, 1, false), Ok(id), "the same one");
        assert_eq!(ws.debates.len(), 1);
    }

    #[test]
    fn a_debate_is_taken_back_until_an_ai_speaks() {
        let (mut ws, mut c, _) = space(usual());
        let first = debate(&mut ws, &mut c, 1, false).unwrap();
        assert!(!undo_debate(&mut ws, &mut c, 1, |id| id == first), "an AI is answering");
        assert!(undo_debate(&mut ws, &mut c, 1, |_| false));
        assert!(c.debate.is_empty() && c.exchanges[1].proposal.debate.is_empty());
        let second = debate(&mut ws, &mut c, 1, false).unwrap();
        assert_ne!(second, first);
        ws.debates[1].argue(Side::First, "Oui", "codex").unwrap();
        assert!(!undo_debate(&mut ws, &mut c, 1, |_| false));
        assert_eq!(c.debate, second);
    }

    #[test]
    fn a_long_talk_keeps_room_for_the_opinion_and_hides_its_secrets() {
        let (mut ws, mut c, _) = space(usual());
        // Made up, put together here so that no scan of the code takes it for a real one.
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let pad = "mot ".repeat(DEBATE_IDEA / 4 - 5);
        c.exchanges[0].question = format!("{pad}{key} {}", "mot ".repeat(5000));
        debate(&mut ws, &mut c, 1, false).unwrap();
        let d = &ws.debates[0];
        assert!(d.details.contains("Oui, sans les images."));
        assert!(!d.details.contains(&key[..12]), "{}", d.details);
    }

    #[test]
    fn a_screen_is_known_by_the_team_or_the_words_of_a_task() {
        for yes in [
            task("Export : ajouter un bouton", "dev", ""),
            task("Export : montrer la durée", "dev", "Fichiers : l'écran Export."),
            task("Export : préparer", DESIGN, ""),
            task("Export: add a tab", "", ""),
        ] {
            assert!(on_screen(&yes), "{}", yes.title);
        }
        for no in ["Export : lire la table", "Docs : décrire l'export", "Serveur : réformer la file"] {
            assert!(!on_screen(&task(no, "dev", "")), "{no}");
        }
    }
}
