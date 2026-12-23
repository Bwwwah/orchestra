//! « Calibrer mes IA » (Settings › AI): the calibration exercises (`calib::exercises`) given
//! to every AI and model that can work alone here, each in an autonomous session of its own,
//! then checked by Orchestra's own tests.
//!
//! Each AI and model gets a project of its own, under the « Calibration des IA » page: its
//! folder is a repository of the exercises in Orchestra's data folder (`calib::root`), away
//! from the person's projects, and each exercise is one of its steps, entrusted to that AI
//! with that model. The sessions go through the usual engine (`launch_run`), so they are
//! measured as any other (time, tokens, window, cost), one at a time per AI, the AIs side by
//! side. When one ends, what its AI left is copied aside and every exercise it worked on is
//! checked on its own thread; the results go to `Workspace::calibration`, not to the steps'
//! results of the real projects.

use super::*;
use crate::calib::{self, Measure, Target, exercises};
use std::sync::mpsc::{Receiver, TryRecvError};

/// A calibration under way, or about to be.
#[derive(Default)]
pub(in crate::app) struct Calibration {
    /// Asked for: what would be calibrated, waiting for the person's confirmation.
    confirm: Option<Vec<Target>>,
    /// The sessions still to start: (project page, what it calibrates), each AI's in order.
    queue: Vec<(String, Target)>,
    /// The projects of the calibration under way.
    pages: Vec<String>,
    /// The checks of the sessions that ended, each on its own thread.
    checks: Vec<Receiver<Result<Vec<Measure>, String>>>,
    /// What went wrong, shown under the button until the next calibration.
    errors: Vec<String>,
}

impl Calibration {
    fn under_way(&self, runs: &[LiveRun]) -> bool {
        !self.queue.is_empty()
            || !self.checks.is_empty()
            || runs.iter().any(|r| self.pages.contains(&r.project))
    }
}

/// The title of the page grouping the calibration's projects.
fn parent_title() -> &'static str {
    crate::tr!("Calibration des IA", "AI calibration")
}

const ICON: &str = "🎯";

impl NotesApp {
    /// The AIs to calibrate: those that can work alone, are plugged in and that the space
    /// allows.
    fn calibration_agents(&self) -> Vec<Agent> {
        let plugged = self.ais.plugged();
        Agent::ALL
            .into_iter()
            .filter(|a| {
                a.ready()
                    && plugged.contains(&a.ai())
                    && crate::space::refusal(a.ai().key(), a.label()).is_none()
            })
            .collect()
    }

    /// « Calibrer mes IA », in Settings › AI.
    pub(in crate::app) fn calibration_settings(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &super::settings::Look,
    ) {
        use super::settings::{button, row, section};
        section(ui, crate::tr!("Calibration", "Calibration"), t, l);
        let under_way = self.orch.calib.under_way(&self.orch.runs);
        if under_way {
            let total = self.orch.calib.pages.len();
            let running = self
                .orch
                .runs
                .iter()
                .filter(|r| self.orch.calib.pages.contains(&r.project))
                .count();
            let ended = total - self.orch.calib.queue.len() - running;
            let checking = !self.orch.calib.checks.is_empty();
            let mut stop = false;
            row(
                ui,
                crate::tr!("Calibration en cours", "Calibration under way"),
                &crate::trf!(
                    "{ended} session{} sur {total} terminée{}{}. Les sessions se suivent pour chaque IA ; Orchestra vérifie chaque exercice avec ses propres tests.",
                    "{ended} session{} of {total} finished{}{}. Each AI's sessions follow one another; Orchestra checks every exercise with its own tests.",
                    crate::i18n::plural(ended),
                    crate::i18n::plural(ended),
                    if checking {
                        crate::tr!(", vérification des exercices…", ", checking the exercises…")
                    } else {
                        ""
                    }
                ),
                t,
                |ui| {
                    if !self.orch.calib.queue.is_empty()
                        && button(ui, crate::tr!("Ne pas lancer la suite", "Don't start the rest"), t, l)
                            .on_hover_text(crate::tr!(
                                "Les sessions en cours vont jusqu'au bout ; celles qui restent ne partent pas.",
                                "The sessions running go to their end; those left don't start."
                            ))
                            .clicked()
                    {
                        stop = true;
                    }
                },
            );
            if stop {
                self.orch.calib.queue.clear();
            }
        } else if let Some(targets) = self.orch.calib.confirm.clone() {
            let mut go = None;
            row(
                ui,
                &crate::trf!(
                    "{} session{} de {} exercices",
                    "{} session{} of {} exercises",
                    targets.len(),
                    crate::i18n::plural(targets.len()),
                    exercises::EXERCISES.len()
                ),
                &crate::tr!(
                    "Une session autonome par IA et par modèle, sur votre abonnement ou votre clé API, avec les limites habituelles. Les sessions d'une même IA se suivent.",
                    "One autonomous session per AI and per model, on your subscription or API key, within the usual limits. One AI's sessions follow one another."
                ),
                t,
                |ui| {
                    if button(ui, crate::tr!("Annuler", "Cancel"), t, l).clicked() {
                        go = Some(false);
                    }
                    let start = crate::tr!("Lancer", "Start");
                    if super::settings::action_button(ui, start, true).clicked() {
                        go = Some(true);
                    }
                },
            );
            let (lines, total) = estimate_lines(&targets, &self.ws.calibration);
            for line in lines {
                ui.label(RichText::new(line).size(12.5).color(t.secondary));
            }
            ui.label(RichText::new(total).size(12.5).color(t.text)).on_hover_text(crate::tr!(
                "Au prix des API : ce qu'a coûté la dernière calibration de chaque exercice, sinon une session typique de sa difficulté. Un ordre de grandeur, pas une facture. Avec un abonnement, cela se décompte de ses limites ; la part de la fenêtre de 5 h n'est donnée que si une calibration précédente l'a mesurée.",
                "At API prices: what each exercise's last calibration cost, else a typical session of its difficulty. A rough figure, not a bill. With a subscription, it counts against its limits; the share of the 5-hour window is given only when an earlier calibration measured it."
            ));
            match go {
                Some(true) => {
                    self.orch.calib.confirm = None;
                    if let Err(e) = self.start_calibration(targets) {
                        self.orch.calib.errors = vec![e];
                    }
                }
                Some(false) => self.orch.calib.confirm = None,
                None => {}
            }
        } else {
            let mut ask = false;
            row(
                ui,
                crate::tr!("Calibrer mes IA", "Calibrate my AIs"),
                crate::tr!(
                    "Donne six exercices de code, du plus simple au plus difficile, à chaque IA et chaque modèle disponibles, puis vérifie leur travail avec ses propres tests : de quoi savoir lesquels réussissent, et à quel coût.",
                    "Gives six coding exercises, from the simplest to the hardest, to each AI and model available, then checks their work with its own tests: to know which ones succeed, and at what cost."
                ),
                t,
                |ui| {
                    ask = button(ui, crate::tr!("Calibrer mes IA", "Calibrate my AIs"), t, l)
                        .clicked();
                },
            );
            if ask {
                match self.calibration_targets() {
                    Ok(targets) => {
                        self.orch.calib.errors.clear();
                        self.orch.calib.confirm = Some(targets);
                    }
                    Err(e) => self.orch.calib.errors = vec![e],
                }
            }
        }
        let orange = super::style::hues(ui).orange;
        for e in &self.orch.calib.errors {
            ui.add(egui::Label::new(RichText::new(e).size(12.5).color(orange)).wrap());
        }
        calibration_table(ui, &self.ws.calibration, t);
    }

    /// `ORCHESTRA_DEMO=calibrate`: the confirmation before calibrating, with made-up AIs and
    /// models (none needs to be plugged in).
    pub(in crate::app) fn demo_calibration(&mut self) {
        let target = |agent: Agent, model: &str, label: &str| Target {
            agent,
            model: model.into(),
            label: label.into(),
        };
        self.orch.calib.confirm = Some(vec![
            target(Agent::ClaudeCode, "claude-sonnet-5-5", "Claude Sonnet"),
            target(Agent::ClaudeCode, "claude-haiku-5-5", "Claude Haiku"),
            target(Agent::Vibe, "", ""),
        ]);
    }

    /// What « Calibrer mes IA » would calibrate, or why it can't.
    fn calibration_targets(&self) -> Result<Vec<Target>, String> {
        // Every page of a team space is shared with its members: the calibration's projects
        // would be too.
        if self.ws.whole_shared {
            return Err(crate::tr!(
                "La calibration se fait dans votre espace personnel : ses projets seraient partagés avec l'équipe ici.",
                "Calibration happens in your personal space: its projects would be shared with the team here."
            )
            .into());
        }
        if exercises::python().is_none() {
            return Err(crate::tr!(
                "Python 3 est nécessaire pour vérifier les exercices : installez-le (python.org), puis réessayez.",
                "Python 3 is needed to check the exercises: install it (python.org), then try again."
            )
            .into());
        }
        let targets = calib::targets(&self.calibration_agents(), crate::catalog::available);
        if targets.is_empty() {
            return Err(crate::tr!(
                "Aucune IA capable de travailler seule n'est branchée : branchez-en une plus haut.",
                "No AI able to work alone is plugged in: plug one in above."
            )
            .into());
        }
        Ok(targets)
    }

    /// Write a repository of exercises and a project for each of `targets`, and queue their
    /// sessions (`calib_tick` starts them). The projects of an earlier calibration not
    /// running any more go to the trash.
    fn start_calibration(&mut self, targets: Vec<Target>) -> Result<(), String> {
        let running: Vec<String> = self.orch.runs.iter().map(|r| r.project.clone()).collect();
        let old: Vec<String> = self
            .ws
            .pages
            .iter()
            .filter(|p| {
                !p.trashed
                    && !running.contains(&p.id)
                    && p.project
                        .as_ref()
                        .is_some_and(|x| calib::is_calibration(&x.folder))
            })
            .map(|p| p.id.clone())
            .collect();
        for id in old {
            self.ws.set_trashed(&id, true);
        }
        let parent = match self.ws.pages.iter().find(|p| {
            !p.trashed && p.project.is_none() && p.icon == ICON && p.title == parent_title()
        }) {
            Some(p) => p.id.clone(),
            None => {
                let id = self.ws.create_page(parent_title(), None);
                if let Some(p) = self.ws.page_mut(&id) {
                    p.icon = ICON.into();
                    p.blocks = vec![crate::model::Block::new(
                        crate::model::BlockKind::Paragraph,
                        crate::tr!(
                            "Les projets de « Calibrer mes IA » (Paramètres › IA) : un par IA et par modèle, une étape par exercice. Leurs dossiers sont dans le dossier de données d'Orchestra.",
                            "The projects of « Calibrate my AIs » (Settings › AI): one per AI and per model, one step per exercise. Their folders are in Orchestra's data folder."
                        ),
                    )];
                }
                id
            }
        };
        let stamp = crate::model::now_ms().to_string();
        let mut queue = vec![];
        for target in targets {
            let dir = calib::root().join(&stamp).join(calib::slug(&format!(
                "{} {}",
                target.agent.bin(),
                target.model
            )));
            exercises::create(&dir)?;
            let title = crate::trf!("Calibration · {}", "Calibration · {}", target.name());
            let id = self.ws.create_project(&title, &dir.display().to_string());
            if let Some(page) = self.ws.page_mut(&id) {
                page.icon = ICON.into();
                page.parent = Some(parent.clone());
                if let Some(pr) = page.project.as_mut() {
                    pr.code = Some(true);
                    pr.commit_to_main = true;
                    pr.launch = Some(crate::project::LaunchPrefs {
                        agent: Some(target.agent),
                        auto_agent: false,
                        model: target.model.clone(),
                        ..default_prefs(true)
                    });
                    for ex in &exercises::EXERCISES {
                        let step = pr.add_step(&ex.step_title(), "Orchestra");
                        if let Some(s) = pr.steps.iter_mut().find(|s| s.id == step) {
                            s.description = ex.mission();
                            s.tier = Some(ex.tier);
                            s.agent = Some(target.agent);
                            // Every step on the model calibrated, never another chosen for it.
                            s.model = target.model.clone();
                        }
                    }
                }
            }
            queue.push((id, target));
        }
        self.orch.calib.pages = queue.iter().map(|(id, _)| id.clone()).collect();
        self.orch.calib.queue = queue;
        self.orch.calib.errors.clear();
        self.dirty_since.get_or_insert_with(Instant::now);
        Ok(())
    }

    /// Once per frame: the results of the checks, and the next session of each AI once its
    /// last one is over.
    pub(super) fn calib_tick(&mut self, ctx: &egui::Context) {
        let mut got = vec![];
        self.orch.calib.checks.retain(|rx| match rx.try_recv() {
            Ok(r) => {
                got.push(r);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        for r in got {
            match r {
                Ok(measures) => {
                    calib::keep(&mut self.ws.calibration, measures);
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
                Err(e) => self.orch.calib.errors.push(e),
            }
        }
        if self.orch.calib.queue.is_empty() {
            if !self.orch.calib.pages.is_empty() && !self.orch.calib.under_way(&self.orch.runs) {
                self.calibration_done();
            }
            return;
        }
        let mut busy: Vec<Agent> = self
            .orch
            .runs
            .iter()
            .filter(|r| self.orch.calib.pages.contains(&r.project))
            .map(|r| r.agent)
            .collect();
        let mut i = 0;
        while i < self.orch.calib.queue.len() {
            let agent = self.orch.calib.queue[i].1.agent;
            if busy.contains(&agent) {
                i += 1;
                continue;
            }
            let (page, target) = self.orch.calib.queue.remove(i);
            let o = &self.ws.settings.orch;
            let ceiling = ceiling_choice(
                None,
                self.project_figures(agent, &page).five,
                o.default_limit,
                o.five_limit(agent),
            );
            let l = Launch {
                model: &target.model,
                ..Launch::new(&page, agent, ceiling)
            };
            match self.launch_run(ctx, l) {
                Ok(()) => busy.push(agent),
                Err(e) => self
                    .orch
                    .calib
                    .errors
                    .push(format!("{} : {e}", target.name())),
            }
        }
    }

    /// The last check is in: said in the inbox.
    fn calibration_done(&mut self) {
        let pages = std::mem::take(&mut self.orch.calib.pages);
        if pages.is_empty() {
            return;
        }
        let projects: Vec<String> = pages
            .iter()
            .filter_map(|id| self.ws.page(id))
            .filter_map(|p| p.project.as_ref().map(|x| x.folder.clone()))
            .collect();
        let runs: Vec<&str> = self
            .ws
            .runs
            .iter()
            .filter(|r| pages.contains(&r.project))
            .map(|r| r.id.as_str())
            .collect();
        let mine: Vec<&Measure> = self
            .ws
            .calibration
            .iter()
            .filter(|m| runs.contains(&m.run.as_str()))
            .collect();
        // No exercise checked (no session could start): the reasons are under the button.
        if mine.is_empty() {
            return;
        }
        let passed = mine.iter().filter(|m| m.passed).count();
        let text = crate::trf!(
            "{passed} exercice{0} réussi{0} sur {1} faits, pour {2} IA et modèle{3}.",
            "{passed} exercise{0} passed out of {1} done, for {2} AI and model{3}.",
            crate::i18n::plural(passed),
            mine.len(),
            projects.len(),
            crate::i18n::plural(projects.len())
        );
        self.ws.notify(
            "info",
            "",
            crate::tr!("Calibration terminée", "Calibration finished"),
            &text,
            None,
        );
    }

    /// A session of the calibration ended (`finish_run`): what its AI left in `worktree` is
    /// copied aside, then each exercise it worked on (`done`, with how its step ended and
    /// what it took) is checked on its own thread.
    pub(super) fn calib_session_ended(
        &mut self,
        worktree: &str,
        done: Vec<(crate::calib::StepResult, &'static exercises::Exercise)>,
    ) {
        let Some(run) = done.first().map(|(r, _)| r.run.clone()) else {
            return;
        };
        let aside = calib::root().join("checked").join(&run);
        if let Err(e) = exercises::copy_work(std::path::Path::new(worktree), &aside) {
            self.orch.calib.errors.push(crate::trf!(
                "Le travail de la session n'a pas pu être copié pour être vérifié : {e}",
                "The session's work couldn't be copied to be checked: {e}"
            ));
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check_all(&aside, done));
            let _ = std::fs::remove_dir_all(&aside);
        });
        self.orch.calib.checks.push(rx);
    }
}

/// Check each exercise of `done` in `dir` with Orchestra's own tests.
fn check_all(
    dir: &std::path::Path,
    done: Vec<(crate::calib::StepResult, &'static exercises::Exercise)>,
) -> Result<Vec<Measure>, String> {
    let python = exercises::python().ok_or_else(|| {
        crate::tr!(
            "Python 3 introuvable : les exercices n'ont pas pu être vérifiés.",
            "Python 3 not found: the exercises couldn't be checked."
        )
        .to_string()
    })?;
    let mut out = vec![];
    for (r, ex) in done {
        let checked = exercises::check(dir, ex, &python)?;
        out.push(Measure {
            at: crate::model::wall_ms(),
            run: r.run,
            agent: r.agent,
            model: r.model,
            served: r.served,
            exercise: ex.id.to_string(),
            version: exercises::VERSION,
            tier: ex.tier,
            outcome: r.outcome,
            passed: checked.passed,
            late: checked.late,
            ms: r.ms,
            tokens: r.tokens,
            pct: r.pct,
            cost_micro: r.cost_micro,
        });
    }
    Ok(out)
}

/// Before starting: one line per AI and model with what it would cost (« • Claude Code ·
/// Claude Sonnet : ≈ $1,20 · ≈ 12 % de la fenêtre de 5 h »), and the total.
fn estimate_lines(targets: &[Target], log: &[Measure]) -> (Vec<String>, String) {
    let mut sum = 0;
    let mut unknown = false;
    let mut lines = vec![];
    for target in targets {
        let e = calib::estimate(target, log);
        sum += e.cost_micro;
        unknown |= e.cost_micro == 0;
        let mut parts = vec![if e.cost_micro == 0 {
            crate::tr!("coût inconnu", "cost unknown").to_string()
        } else {
            format!("≈ {}", crate::pricing::dollars(e.cost_micro))
        }];
        if let Some(p) = e.pct {
            parts.push(crate::trf!(
                "≈ {} % de la fenêtre de 5 h",
                "≈ {}% of the 5-hour window",
                p.round().max(1.0) as u32
            ));
        }
        if e.measured > 0 {
            parts.push(
                crate::tr!(
                    "d'après la dernière calibration",
                    "from the last calibration"
                )
                .into(),
            );
        }
        lines.push(crate::trf!(
            "• {} : {}",
            "• {}: {}",
            target.name(),
            parts.join(" · ")
        ));
    }
    let total = match (sum, unknown) {
        (0, _) => crate::tr!("Coût estimé : inconnu", "Estimated cost: unknown").to_string(),
        (s, false) => crate::trf!(
            "Coût estimé : ≈ {}",
            "Estimated cost: ≈ {}",
            crate::pricing::dollars(s)
        ),
        (s, true) => crate::trf!(
            "Coût estimé : ≈ {} sans les modèles par défaut",
            "Estimated cost: ≈ {} without the default models",
            crate::pricing::dollars(s)
        ),
    };
    (lines, total)
}

/// The columns of the calibration table.
fn table_header() -> [&'static str; 5] {
    [
        crate::tr!("IA · modèle", "AI · model"),
        crate::tr!("Réussite", "Success"),
        crate::tr!("Temps par exercice", "Time per exercise"),
        crate::tr!("Coût", "Cost"),
        crate::tr!("Mesuré le", "Measured on"),
    ]
}

/// A row of the table as shown: « Claude Code · sonnet », « 5 / 6 (83 %) », « 2 min »,
/// « $1.20 » (else the window share, else the tokens), « 5 décembre 2026 ».
fn table_cells(r: &calib::Row) -> [String; 5] {
    let model = if r.model.is_empty() {
        crate::tr!("modèle par défaut", "default model")
    } else {
        &r.model
    };
    let pct = (r.success() * 100.0).round() as u32;
    let success = crate::trf!("{} / {} ({pct} %)", "{} / {} ({pct}%)", r.passed, r.done);
    let ms = r.mean_ms();
    let time = match ms {
        0 => "—".to_string(),
        ..60_000 => format!("{} s", (ms / 1000).max(1)),
        _ => crate::usage::left_text(ms),
    };
    let cost = if r.cost_micro > 0 {
        crate::pricing::dollars(r.cost_micro)
    } else if let Some(p) = r.pct {
        crate::trf!(
            "{} % de la fenêtre de 5 h",
            "{}% of the 5-hour window",
            p.round().max(1.0) as u32
        )
    } else if r.tokens > 0 {
        format!("{} tokens", crate::sessions::human_tokens(r.tokens))
    } else {
        "—".to_string()
    };
    let day = (r.at as i64 + crate::auto::local_offset_ms()).div_euclid(86_400_000);
    [
        format!("{} · {model}", r.agent.label()),
        success,
        time,
        cost,
        crate::app::ai_ui::date_label(day),
    ]
}

/// The latest calibration of each AI and model, side by side: how many exercises passed, how
/// long each took, what they cost and when.
fn calibration_table(ui: &mut egui::Ui, log: &[Measure], t: &Tone) {
    let rows = calib::table(log);
    if rows.is_empty() {
        return;
    }
    ui.add_space(12.0);
    egui::Grid::new("calibration-table")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in table_header() {
                ui.label(RichText::new(h).size(12.5).strong().color(t.secondary));
            }
            ui.end_row();
            for r in &rows {
                let cells = table_cells(r);
                for (i, cell) in cells.into_iter().enumerate() {
                    let resp = ui.label(RichText::new(cell).size(12.5).color(t.text));
                    match i {
                        0 if !r.served.is_empty() => {
                            resp.on_hover_text(crate::trf!(
                                "Modèle qui a répondu : {}",
                                "Model that answered: {}",
                                r.served
                            ));
                        }
                        1 => {
                            resp.on_hover_text(crate::tr!(
                                "Exercices dont les tests d'Orchestra passent, sur ceux faits lors de la dernière calibration.",
                                "Exercises whose Orchestra tests pass, out of those done in the last calibration."
                            ));
                        }
                        2 => {
                            resp.on_hover_text(crate::tr!(
                                "Temps de travail moyen par exercice, sans les pauses d'attente.",
                                "Average working time per exercise, without the pauses waiting."
                            ));
                        }
                        3 => {
                            resp.on_hover_text(crate::tr!(
                                "Total de la calibration : en dollars avec une clé API, sinon la part de la fenêtre de 5 h de l'abonnement, sinon les tokens.",
                                "Whole calibration: in dollars with an API key, else the share of the subscription's 5-hour window, else the tokens."
                            ));
                        }
                        _ => {}
                    }
                }
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(run: &str, agent: Agent, model: &str, passed: bool) -> Measure {
        Measure {
            at: 1,
            run: run.into(),
            agent,
            model: model.into(),
            served: String::new(),
            exercise: "1-word-count".into(),
            version: exercises::VERSION,
            tier: crate::catalog::Tier::Light,
            outcome: crate::calib::Outcome::Done,
            passed,
            late: false,
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
        }
    }

    /// Fable, dearer than Opus, is only calibrated once the person has seen its price.
    #[test]
    fn the_confirmation_names_fable_with_its_price() {
        let targets = calib::targets(&[Agent::ClaudeCode], crate::catalog::builtin);
        let cost = |model: &str| {
            let target = targets.iter().find(|t| t.model == model).unwrap();
            calib::estimate(target, &[]).cost_micro
        };
        assert!(cost("opus") > 0);
        // Twice the price, except to read the cache: the same for both.
        assert!(cost("fable") > cost("opus") && cost("fable") < 2 * cost("opus"));
        let (lines, _) = estimate_lines(&targets, &[]);
        let price = crate::pricing::dollars(cost("fable"));
        assert!(
            lines.iter().any(|l| l.contains("Claude Fable") && l.contains(&price)),
            "{lines:?}"
        );
    }

    #[test]
    fn the_table_shows_success_speed_cost_and_date() {
        let log = vec![
            measure("a", Agent::ClaudeCode, "sonnet", false),
            measure("b", Agent::Codex, "", true),
            Measure {
                // 5 December 2025 at noon (UTC).
                at: 1_764_936_000_000,
                ms: 90_000,
                cost_micro: 1_200_000,
                ..measure("c", Agent::ClaudeCode, "sonnet", true)
            },
            Measure {
                ms: 150_000,
                ..measure("c", Agent::ClaudeCode, "sonnet", false)
            },
        ];
        let rows = calib::table(&log);
        assert_eq!(rows.len(), 2);
        let sonnet = table_cells(&rows[0]);
        assert!(sonnet[0].starts_with(Agent::ClaudeCode.label()) && sonnet[0].ends_with("sonnet"));
        assert!(sonnet[1].starts_with("1 / 2 (50"), "{sonnet:?}");
        assert_eq!(sonnet[2], "2 min");
        assert_eq!(sonnet[3], crate::pricing::dollars(1_200_000));
        assert!(sonnet[4].contains("2025"), "{sonnet:?}");
        // Nothing measured: dashes, and the default model said so.
        let codex = table_cells(&rows[1]);
        assert!(codex[0].contains("défaut") || codex[0].contains("default"));
        assert!(codex[1].starts_with("1 / 1 (100"));
        assert_eq!((codex[2].as_str(), codex[3].as_str()), ("—", "—"));
        // A subscription: the window share; under a minute: seconds.
        let sub = calib::Row {
            pct: Some(7.6),
            ms: 45_000,
            ..rows[1].clone()
        };
        let cells = table_cells(&sub);
        assert_eq!(cells[2], "45 s");
        assert!(cells[3].starts_with("8"), "{cells:?}");
        assert_eq!(table_header().len(), cells.len());
    }

    #[test]
    fn the_estimate_before_starting_has_a_line_per_ai_and_a_total() {
        let sonnet = Target {
            agent: Agent::ClaudeCode,
            model: "claude-sonnet-5-5".into(),
            label: "Sonnet".into(),
        };
        let (lines, total) = estimate_lines(std::slice::from_ref(&sonnet), &[]);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("Sonnet") && lines[0].contains("≈ $"),
            "{lines:?}"
        );
        assert!(
            total.contains("≈ $") && !total.contains("défaut"),
            "{total}"
        );
        // An AI's default model has no known price: the total says it leaves it out.
        let default = Target {
            agent: Agent::Codex,
            model: String::new(),
            label: String::new(),
        };
        let (lines, total) = estimate_lines(&[sonnet, default.clone()], &[]);
        assert!(
            lines[1].contains("inconnu") || lines[1].contains("unknown"),
            "{lines:?}"
        );
        assert!(
            total.contains("défaut") || total.contains("default"),
            "{total}"
        );
        let (_, total) = estimate_lines(&[default], &[]);
        assert!(
            total.contains("inconnu") || total.contains("unknown"),
            "{total}"
        );
    }
}
