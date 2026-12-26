//! What « Lancer une IA » starts on a project's page, and what keeps it greyed out.

use super::*;
use crate::project::Step;

/// What « Lancer une IA » starts when some open steps are entrusted to other AIs: the AI
/// starting (None: the one Orchestra picks at the start) with how many steps it may take,
/// and the AIs left waiting with theirs. None: one session covers every open step.
pub(super) struct LaunchSplit {
    pub(super) starter: Option<crate::auto::Agent>,
    pub(super) covered: usize,
    pub(super) left: Vec<(crate::auto::Agent, usize)>,
}

/// `me`: the person (`ProjectMember::id`); steps given to another member aren't counted.
pub(super) fn launch_split(pr: &Project, me: &str) -> Option<LaunchSplit> {
    let (computer, now) = (crate::store::computer_id(), crate::model::now_ms());
    let plan = pr.launch_plan(&computer, me, now);
    let prefs = pr.launch.as_ref();
    // The AI of the free steps: the one kept in the launch settings, unless Orchestra picks.
    let free_ai = match prefs {
        Some(l) if !l.auto_agent => Some(l.agent.unwrap_or(crate::auto::Agent::ClaudeCode)),
        _ => None,
    };
    let starter = pr.next_step_as(&computer, Some(me), now)?.agent.or(free_ai);
    let mut covered = 0;
    let mut left = Vec::new();
    for (a, n) in plan {
        match a {
            None => covered += n,
            Some(a) if Some(a) == starter => covered += n,
            Some(a) => left.push((a, n)),
        }
    }
    (!left.is_empty()).then_some(LaunchSplit { starter, covered, left })
}

/// The popup of « Lancer une IA » for a `LaunchSplit`. Some(true): a session per AI;
/// Some(false): the first one alone; None: nothing yet.
pub(super) fn launch_split_ui(ui: &mut egui::Ui, split: &LaunchSplit, t: &Tone) -> Option<bool> {
    let who = split.starter.map_or(
        crate::tr!("L'IA choisie par Orchestra", "The AI Orchestra picks").to_string(),
        |a| a.label().to_string(),
    );
    ui.label(
        RichText::new(crate::tr!("Une session par IA", "One session per AI"))
            .font(semibold(14.0))
            .color(t.text),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(crate::trf!(
            "▶ {who} : {} tâche(s), les siennes et les tâches libres",
            "▶ {who}: {} task(s), its own and the free ones",
            split.covered
        ))
        .size(12.5)
        .color(t.secondary),
    );
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(crate::tr!(
                "Confiées à une autre IA, ces tâches ont leur propre session, en parallèle, chacune dans sa copie :",
                "Entrusted to another AI, these tasks get its own session, in parallel, each in its own copy:"
            ))
            .size(12.5)
            .color(t.secondary),
        )
        .wrap(),
    );
    for (a, n) in &split.left {
        ui.label(
            RichText::new(crate::trf!("▶ {} : {n} tâche(s)", "▶ {}: {n} task(s)", a.label()))
                .size(12.5)
                .color(t.tertiary),
        );
    }
    ui.add_space(6.0);
    let mut go = None;
    let n = split.left.len() + 1;
    ui.horizontal(|ui| {
        if crate::app::style::primary(ui, &crate::trf!("Lancer les {n} sessions", "Start the {n} sessions"))
            .clicked()
        {
            go = Some(true);
        }
        let alone = match split.starter {
            Some(a) => crate::trf!("Seulement {}", "Only {}", a.label()),
            None => crate::tr!("Seulement la première", "Only the first").to_string(),
        };
        if ui.button(alone).clicked() {
            go = Some(false);
        }
        if ui.button(crate::tr!("Annuler", "Cancel")).clicked() {
            ui.close();
        }
    });
    if go.is_some() {
        ui.close();
    }
    go
}

/// What keeps « Lancer une IA » greyed out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LaunchBlock {
    NoAi,
    NoFolder,
    NoStep,
    /// There are steps, all of them finished.
    AllDone,
}

impl LaunchBlock {
    pub(super) fn why(self) -> &'static str {
        match self {
            LaunchBlock::NoAi => crate::tr!(
                "Pour lancer une IA, branchez d'abord Claude Code (Paramètres › IA).",
                "To start an AI, plug in Claude Code first (Settings › AI)."
            ),
            LaunchBlock::NoFolder => crate::tr!(
                "Pour lancer une IA, indiquez d'abord le dossier du projet.",
                "To start an AI, set the project's folder first."
            ),
            LaunchBlock::NoStep => crate::tr!(
                "Pour lancer une IA, ajoutez d'abord une tâche : elle les prend une à une.",
                "To start an AI, add a task first: it takes them one by one."
            ),
            LaunchBlock::AllDone => crate::tr!(
                "Toutes les tâches sont terminées : ajoutez-en une pour relancer une IA.",
                "All tasks are finished: add one to start an AI again."
            ),
        }
    }
}

/// The first thing missing to start an AI on this project, if any. The endless mode
/// needs no open step.
pub(super) fn launch_block(can_launch: bool, folder_ok: bool, pr: &Project) -> Option<LaunchBlock> {
    let open = pr.steps.iter().any(|s| s.status != StepStatus::Done);
    let endless = pr.launch.as_ref().is_some_and(|l| l.endless);
    if !can_launch {
        Some(LaunchBlock::NoAi)
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder)
    } else if open || endless {
        None
    } else if pr.steps.is_empty() {
        Some(LaunchBlock::NoStep)
    } else {
        Some(LaunchBlock::AllDone)
    }
}

/// Room kept at the end of a step's row for its « Lancer » button.
pub(super) const STEP_LAUNCH_W: f32 = 60.0;
/// The same for the longer « Lancer avec mon IA ».
pub(super) const MY_STEP_LAUNCH_W: f32 = 132.0;

/// What keeps a step's « Lancer » greyed out, said on hover.
pub(super) fn step_launch_block(
    can_launch: bool,
    folder_ok: bool,
    held_elsewhere: bool,
) -> Option<&'static str> {
    if held_elsewhere {
        Some(crate::tr!(
            "Une IA d'un autre ordinateur a réservé cette tâche.",
            "An AI on another computer has reserved this task."
        ))
    } else if !can_launch {
        Some(LaunchBlock::NoAi.why())
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder.why())
    } else {
        None
    }
}

/// Why no session can be started on `s`: its AI doesn't work alone.
pub(super) fn by_hand_why(s: &Step, teams: &[crate::model::Team]) -> Option<String> {
    let (agent, _) = crate::team_ai::by_hand(s, teams)?;
    Some(crate::trf!(
        "{} ne travaille pas seule : ouvre-la depuis le menu « ⋯ » de la tâche.",
        "{} doesn't work alone: open it from the task's « ⋯ » menu.",
        agent.label()
    ))
}

/// What keeps « Lancer » greyed out in « Mes tâches » for `s`, whose turn has come.
pub(in crate::app) fn task_block(
    pr: &Project,
    s: &Step,
    teams: &[crate::model::Team],
    can_launch: bool,
) -> Option<String> {
    if !pr.has_module(Module::Autonomous) {
        let why = crate::tr!(
            "Le travail autonome est coupé dans ce projet : ses réglages le rétablissent.",
            "Autonomous work is off in this project: its settings turn it back on."
        );
        return Some(why.into());
    }
    let held = s.held_by_other_computer(&crate::store::computer_id(), crate::model::now_ms());
    by_hand_why(s, teams).or_else(|| {
        step_launch_block(can_launch, !pr.folder.trim().is_empty(), held).map(str::to_string)
    })
}

/// The reason under the greyed button, in the head's « … » menu; when a step is what is
/// missing, with the way to add one. True when that is asked.
pub(super) fn launch_block_line(ui: &mut egui::Ui, block: LaunchBlock, t: &Tone) -> bool {
    let mut add = false;
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.add(egui::Label::new(RichText::new(block.why()).size(12.5).color(t.secondary)).wrap());
        if matches!(block, LaunchBlock::NoStep | LaunchBlock::AllDone) {
            add = action_link(ui, crate::tr!("+ Ajouter une tâche", "+ Add a task")).clicked();
        }
    });
    add
}
