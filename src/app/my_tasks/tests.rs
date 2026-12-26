//! The three parts of « Mes tâches », without any drawing.

use super::*;
use crate::launch_queue::{Act, Ended, How, Queued};
use crate::model::{InboxMsg, RunRecord, Team};
use crate::project::ProjectMember;
use crate::team::Role;

/// A space and what moves on beside it. The person is « moi ».
pub(super) struct World {
    pub ws: Workspace,
    queue: Queue,
    sessions: Vec<Session>,
    merging: Vec<String>,
}

pub(super) fn step_id(ws: &Workspace, project: &str, title: &str) -> String {
    let pr = ws.page(project).unwrap().project.as_ref().unwrap();
    pr.steps.iter().find(|s| s.title == title).unwrap().id.clone()
}

impl World {
    pub fn new() -> World {
        let mut ws = Workspace::default();
        let team = |id: &str, name: &str| Team { id: id.into(), name: name.into(), ..Default::default() };
        ws.teams = vec![team("design", "Design"), team("dev", "Développement")];
        World { ws, queue: Queue::default(), sessions: vec![], merging: vec![] }
    }

    pub fn now(&self) -> Now<'_> {
        Now {
            sessions: self.sessions.clone(),
            queue: &self.queue,
            merging: self.merging.clone(),
            at: crate::model::now_ms(),
        }
    }

    /// A project of one's own with these tasks to do; its id.
    pub fn project(&mut self, title: &str, tasks: &[&str]) -> String {
        let id = self.ws.create_project(title, "");
        // The tests' fonts have no emoji, the projects' own icon.
        self.ws.page_mut(&id).unwrap().icon = "P".into();
        for t in tasks {
            self.pr(&id).add_step(t, "moi");
        }
        id
    }

    fn pr(&mut self, id: &str) -> &mut Project {
        self.ws.page_mut(id).unwrap().project.as_mut().unwrap()
    }

    pub fn step(&mut self, project: &str, title: &str) -> &mut Step {
        self.pr(project).steps.iter_mut().find(|s| s.title == title).unwrap()
    }

    /// Shares the project between the person, with this role, and Ana.
    fn share(&mut self, project: &str, role: Role) {
        let member = |id: &str, role| ProjectMember { id: id.into(), name: id.into(), role, ai: String::new() };
        let pr = self.pr(project);
        pr.shared = true;
        pr.members = vec![member("moi", role), member("ana", Role::Member)];
    }

    pub fn session(&mut self, project: &str, task: &str) {
        self.sessions.push(Session {
            run: "run".into(),
            project: project.into(),
            step: step_id(&self.ws, project, task),
            ai: "Codex".into(),
            state: "tour 2".into(),
        });
    }

    pub fn queue(&mut self, project: &str, tasks: &[&str]) {
        let queued = |t: &&str| Queued { task: step_id(&self.ws, project, t), ..Default::default() };
        let tasks = tasks.iter().map(queued).collect();
        self.queue.add(project, tasks);
    }

    pub fn act(&mut self, project: &str, act: &Act) {
        self.queue.line_mut(project).unwrap().act(act);
    }

    pub fn question(&mut self, id: &str, project: &str) {
        self.ws.inbox.push(InboxMsg {
            id: id.into(),
            kind: "question".into(),
            project: project.into(),
            title: format!("Question {id}"),
            ..Default::default()
        });
    }

    fn waiting(&self) -> Vec<(Todo, String)> {
        waiting(&self.ws, "moi", &self.now()).into_iter().map(|w| (w.todo, w.title)).collect()
    }

    fn count(&self) -> usize {
        sidebar_count(&self.ws, "moi", &self.now())
    }

    /// The titles ready in each project, those that wait with why.
    fn ready(&self) -> Vec<Vec<String>> {
        let said = |t: &Next| match &t.waits {
            Some(why) => format!("{} ({why})", t.step.title),
            None => t.step.title.clone(),
        };
        let list = ready(&self.ws, "moi", &self.now());
        list.iter().map(|p| p.tasks.iter().map(said).collect()).collect()
    }
}

#[test]
fn a_space_of_one_s_own_shows_every_open_task() {
    let mut w = World::new();
    let site = w.project("Site", &["Écrire", "Finie", "Relire"]);
    let done = step_id(&w.ws, &site, "Finie");
    w.pr(&site).set_step_status(&done, StepStatus::Done);
    assert_eq!(w.ready(), [["Écrire", "Relire"]]);
    // Whoever the person is, and with their key unreadable.
    for me in ["", "bob"] {
        assert_eq!(ready(&w.ws, me, &w.now())[0].open, 2);
    }
    assert_eq!(w.count(), 0, "nothing waits for the person");
}

#[test]
fn a_shared_project_shows_mine_and_nobody_s_never_another_member_s() {
    let mut w = World::new();
    let site = w.project("Site", &["À moi", "À personne", "À Ana"]);
    w.share(&site, Role::Admin);
    w.step(&site, "À moi").assignee = "moi".into();
    w.step(&site, "À Ana").assignee = "ana".into();
    assert_eq!(w.ready(), [["À moi", "À personne"]]);
    assert_eq!(ready(&w.ws, "moi", &w.now())[0].open, 2);
    // Nor in what waits for the person.
    w.step(&site, "À Ana").blocked = "accès".into();
    assert_eq!(w.count(), 0);
    w.step(&site, "À moi").blocked = "accès".into();
    assert_eq!(w.count(), 1);
    // The person unknown: only nobody's.
    assert_eq!(ready(&w.ws, "", &w.now())[0].open, 1);
}

#[test]
fn a_project_closed_paused_read_only_or_trashed_gives_nothing() {
    let closed: [fn(&mut World, &str); 4] = [
        |w, id| w.pr(id).read_only = true,
        |w, id| w.pr(id).status = ProjectStatus::Paused,
        |w, id| w.pr(id).status = ProjectStatus::Done,
        |w, id| w.ws.page_mut(id).unwrap().trashed = true,
    ];
    for close in closed {
        let mut w = World::new();
        let site = w.project("Site", &["Prête", "Bloquée"]);
        w.step(&site, "Bloquée").blocked = "accès".into();
        w.question("q", &site);
        assert_eq!((w.ready().len(), w.count()), (1, 1));
        close(&mut w, &site);
        assert_eq!((w.ready().len(), w.count()), (0, 0));
    }
}

#[test]
fn what_waits_is_the_questions_the_merges_the_debates_and_the_blocked_tasks() {
    let mut w = World::new();
    let site = w.project("Site", &["À fusionner", "Prête"]);
    let blog = w.project("Blog", &["Bloquée"]);
    w.step(&site, "À fusionner").team_id = Some(crate::teams::MERGE.into());
    w.step(&site, "À fusionner").finished_by = Some("dev".into());
    w.step(&blog, "Bloquée").blocked = "Il manque un accès\nDétails".into();
    w.question("q", &site);
    w.question("sans projet", "");
    w.question("répondue", &site);
    w.ws.inbox[2].answer = "oui".into();
    for (id, status) in [("d", Status::ToDecide), ("en cours", Status::Debating)] {
        let debate = serde_json::json!({"id": id, "subject": format!("Débat {id}"), "project": site});
        let mut debate: crate::debate::Debate = serde_json::from_value(debate).unwrap();
        debate.status = status;
        w.ws.debates.push(debate);
    }
    let step = |p: &str, t: &str| (p.to_string(), step_id(&w.ws, p, t));
    let (project, merge) = step(&site, "À fusionner");
    let (blog, stuck) = step(&blog, "Bloquée");
    assert_eq!(
        w.waiting(),
        [
            (Todo::Answer("sans projet".into()), "Question sans projet".into()),
            (Todo::Answer("q".into()), "Question q".into()),
            (Todo::Merge { project, step: merge }, "À fusionner".into()),
            (Todo::Decide("d".into()), "Débat d".to_string()),
            (Todo::Unblock { project: blog, step: stuck }, "Bloquée".into()),
        ]
    );
    assert_eq!(w.count(), 5);
    let now = w.now();
    let list = waiting(&w.ws, "moi", &now);
    // The team that finished it, not the merge.
    assert_eq!(list[2].team.map(|t| t.name.as_str()), Some("Développement"));
    assert!(list[4].why.starts_with("Il manque un accès"));
    // None of them is ready too.
    assert_eq!(w.ready(), [["Prête"]]);
}

#[test]
fn a_blocked_task_whose_project_asks_a_question_waits_for_the_answer() {
    let mut w = World::new();
    let site = w.project("Site", &["Bloquée"]);
    w.step(&site, "Bloquée").blocked = "Quelle base ?".into();
    w.question("q", &site);
    assert_eq!(w.waiting(), [(Todo::Answer("q".into()), "Question q".into())]);
    assert_eq!(w.ready(), [["Bloquée (Attend ta réponse à une question.)"]]);
}

#[test]
fn only_who_may_merge_is_asked_to() {
    for (role, n) in [(Role::Admin, 1), (Role::Member, 0)] {
        let mut w = World::new();
        let site = w.project("Site", &["À fusionner"]);
        w.share(&site, role);
        w.step(&site, "À fusionner").team_id = Some(crate::teams::MERGE.into());
        assert_eq!(w.count(), n);
        assert!(w.ready().is_empty());
    }
}

#[test]
fn three_tasks_per_project_those_that_wait_last_with_why() {
    let mut w = World::new();
    let site = w.project("Site", &["Maquette", "Code"]);
    let group = w.pr(&site).add_group("Menu", None);
    let design = step_id(&w.ws, &site, "Maquette");
    let code = step_id(&w.ws, &site, "Code");
    w.pr(&site).set_step_group(&design, Some(&group), &[]);
    w.pr(&site).set_step_group(&code, Some(&group), &[design]);
    w.step(&site, "Maquette").team_id = Some("design".into());
    w.step(&site, "Code").team_id = Some("dev".into());
    w.pr(&site).add_step("Seule", "moi");
    assert_eq!(w.ready(), [["Maquette", "Seule", "Code (Attend Design.)"]]);
    let now = w.now();
    let list = ready(&w.ws, "moi", &now);
    let teams: Vec<_> = list[0].tasks.iter().map(|t| t.team.map(|t| t.name.as_str())).collect();
    assert_eq!(teams, [Some("Design"), None, Some("Développement")]);
    // A fourth isn't shown, only counted.
    w.pr(&site).add_step("Autre", "moi");
    assert_eq!(w.ready(), [["Maquette", "Seule", "Autre"]]);
    assert_eq!(ready(&w.ws, "moi", &w.now())[0].open, 4);
}

#[test]
fn a_task_reserved_outside_a_session_says_so() {
    let mut w = World::new();
    let site = w.project("Site", &["Prise"]);
    let s = w.step(&site, "Prise");
    s.status = StepStatus::Doing;
    s.held_by = "ailleurs#codex".into();
    s.held_at = crate::model::now_ms();
    assert_eq!(w.ready(), [["Prise (Une IA travaille déjà sur cette tâche.)"]]);
}

#[test]
fn the_most_recently_active_project_comes_first() {
    let mut w = World::new();
    let old = w.project("Ancien", &["A"]);
    let new = w.project("Récent", &["B"]);
    for (id, at) in [(&old, 1), (&new, 2)] {
        w.ws.page_mut(id).unwrap().updated = at;
        w.pr(id).last_activity = at;
    }
    assert_eq!(w.ready(), [["B"], ["A"]]);
    w.pr(&old).last_activity = 3;
    assert_eq!(w.ready(), [["A"], ["B"]]);
}

#[test]
fn what_is_under_way_is_the_sessions_then_the_queue() {
    let mut w = World::new();
    let site = w.project("Site", &["En session", "En file", "Suspendue", "Prête"]);
    w.session(&site, "En session");
    w.queue(&site, &["En file"]);
    w.queue.line_mut(&site).unwrap().act(&Act::Pause);
    w.ws.runs.push(RunRecord {
        project: site.clone(),
        step: step_id(&w.ws, &site, "Suspendue"),
        resume_at: 5,
        outcome: "limite".into(),
        ..Default::default()
    });
    let list = running(&w.ws, &w.now());
    let got: Vec<(&str, &str)> = list
        .iter()
        .map(|r| match r {
            Running::Session { run, title, .. } => (title.as_str(), run.as_str()),
            Running::Queued { title, said, .. } => (title.as_str(), said.as_str()),
        })
        .collect();
    assert_eq!(got, [("En session", "run"), ("Suspendue", ""), ("En file", "File en pause.")]);
    assert_eq!(w.ready(), [["Prête"]]);
    assert_eq!(w.count(), 0, "what is under way isn't counted");
}

#[test]
fn a_session_at_a_limit_says_when_it_goes_on() {
    let mut w = World::new();
    let site = w.project("Site", &["Suspendue"]);
    let step = step_id(&w.ws, &site, "Suspendue");
    let resume_at = w.now().at + 125 * 60_000 + 30_000;
    w.ws.runs.push(RunRecord { project: site, step, resume_at, ..Default::default() });
    match &running(&w.ws, &w.now())[..] {
        [Running::Session { state, .. }] => assert_eq!(state, "limite, reprend dans 2 h 05"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn mockups_wait_for_who_chooses_them() {
    let mut w = World::new();
    let site = w.project("Site", &["Dessiner", "Pied"]);
    let step = step_id(&w.ws, &site, "Dessiner");
    w.pr(&site).await_choice(&step, "ici");
    let todo = Todo::Choose { project: site.clone(), step };
    assert_eq!(w.waiting(), [(todo, "Dessiner".to_string())]);
    assert_eq!(w.ready(), [["Pied"]]);
    // A member who isn't responsible for it only sees that it waits.
    w.share(&site, Role::Member);
    assert_eq!(w.count(), 0);
    assert_eq!(w.ready(), [["Pied", "Dessiner (Attend le choix d'une maquette.)"]]);
}

/// « Question sur Site » says nothing that the project, under it, doesn't.
#[test]
fn a_question_is_shown_by_its_own_words() {
    let mut w = World::new();
    let site = w.project("Site", &[]);
    w.question("q", &site);
    w.ws.inbox[0].text = format!("Quel transporteur ?\n\n{}\nLa Poste.", crate::model::ANALYSIS_MARK);
    assert_eq!(w.waiting(), [(Todo::Answer("q".into()), "Quel transporteur ?".into())]);
}

#[test]
fn the_queue_waiting_for_a_merge_waits_for_the_person() {
    let mut w = World::new();
    let site = w.project("Site", &["Menu", "Pied"]);
    w.queue(&site, &["Menu", "Pied"]);
    let menu = step_id(&w.ws, &site, "Menu");
    w.pr(&site).set_module(crate::project::Module::Autonomous, Some(true));
    // The queue starts « Menu », whose session ends with work to merge.
    let pr = w.ws.page(&site).unwrap().project.clone().unwrap();
    let seen = crate::launch_queue::Seen {
        project: &site,
        pr: &pr,
        runs: &[],
        inbox: &[],
        busy: false,
        asks: false,
        merging: &[],
        me: "moi",
        computer: "ici",
        wall: 1,
    };
    w.queue.line_mut(&site).unwrap().advance(&seen);
    let rec = RunRecord {
        id: "r".into(),
        project: site.clone(),
        step: menu.clone(),
        started: crate::model::now_ms(),
        outcome: "mission terminée".into(),
        ..Default::default()
    };
    w.queue.ended(&rec, Ended { how: How::Finished, work: true });
    w.ws.runs.push(rec);
    assert_eq!(w.count(), 0, "not finished yet");
    w.pr(&site).set_step_status(&menu, StepStatus::Done);
    let todo = Todo::MergeRun { project: site.clone(), step: menu, message: None };
    assert_eq!(w.waiting(), [(todo, "Menu".to_string())]);
    // Orchestra is merging it: nothing to do.
    w.merging = vec!["r".into()];
    assert_eq!(w.count(), 0);
    w.merging.clear();
    w.ws.runs[0].closed = "fusionné".into();
    assert_eq!(w.count(), 0);
}
