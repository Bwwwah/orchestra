//! « Relecture du code » on a project's page: what the code measures, the linter's warnings and
//! the review by an AI, in a popup under the head's « … » button.

use super::*;

/// Whether the project's page has « Relecture du code »: the Git module is on and the
/// folder has tests, what lets a simplification be checked to change nothing.
pub(super) fn offers_code_review(pr: &Project) -> bool {
    !pr.read_only && pr.has_module(Module::Git) && crate::verify::detected_tests(&pr.folder)
}

/// « Relecture du code », the popup `id` under `anchor` (the project's « … » button), opened
/// with `open`: says what the review is and what the code measures, without AI.
pub(super) fn code_review_popup(
    anchor: &egui::Response,
    id: egui::Id,
    open: bool,
    t: &Tone,
    folder: &str,
    steps: (&mut crate::app::ai_fill::AiJobs, &str, &[String]),
) {
    // A click inside, such as on the scroll bar, must not close it.
    let popup = egui::Popup::from_response(anchor)
        .id(id)
        .kind(egui::PopupKind::Menu)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    popup.show(|ui| {
        ui.set_width(380.0);
        ui.label(
            RichText::new(crate::tr!("Relecture du code", "Code review"))
                .font(semibold(14.0))
                .color(t.text),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Chercher comment simplifier le code sans changer ce qu'il fait. Les simplifications trouvées sont classées par gain et risque ; vous pouvez les proposer comme tâches.",
                    "Looking for ways to simplify the code without changing what it does. The simplifications found are ranked by gain and risk; you can propose them as tasks."
                ))
                .size(12.5)
                .color(t.secondary),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.separator();
        let ctx = ui.ctx().clone();
        match crate::measure::of_folder(folder, move || ctx.request_repaint()) {
            Some(m) => {
                let height = ui.ctx().content_rect().height() * 0.6;
                // Else the popup keeps the few lines of height it had while measuring.
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(ui, |ui| {
                        code_measures(ui, t, &m);
                        linter_warnings(ui, t, folder);
                        ai_review(ui, t, folder, &m, steps);
                    });
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(crate::tr!("Mesure du code…", "Measuring the code…"))
                            .size(12.5)
                            .color(t.secondary),
                    );
                });
            }
        }
    });
}

/// The rows shown in each list of the code's measures.
const MEASURED_ROWS: usize = 5;

fn measure_note(ui: &mut egui::Ui, t: &Tone, text: impl Into<String>) {
    let text = RichText::new(text).size(12.0).color(t.tertiary);
    ui.add(egui::Label::new(text).wrap());
}

fn measure_title(ui: &mut egui::Ui, t: &Tone, text: impl Into<String>) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(semibold(12.5)).color(t.text));
}

/// One line of a list, cut off when too long; `more` shows on hover.
fn measure_row(ui: &mut egui::Ui, t: &Tone, text: String, more: String) {
    let text = RichText::new(text)
        .font(FontId::monospace(11.5))
        .color(t.secondary);
    ui.add(egui::Label::new(text).truncate())
        .on_hover_text(more);
}

/// What was measured: the longest files and functions, the copied code and the
/// dependencies without use.
fn code_measures(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    if m.files.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!("Aucun fichier de code mesuré.", "No code file measured."),
        );
    } else {
        measure_note(
            ui,
            t,
            crate::trf!(
                "Fichiers de code : {} · lignes : {} · fonctions repérées : {}",
                "Code files: {} · lines: {} · functions found: {}",
                m.files.len(),
                m.lines(),
                m.functions.len()
            ),
        );
    }
    if !m.files.is_empty() {
        measure_note(
            ui,
            t,
            crate::trf!(
                "Coût estimé d'une relecture par une IA : {} tokens pour tout le code (ordre de grandeur, avant tout lancement).",
                "Estimated cost of an AI review: {} tokens for all the code (rough, before any launch).",
                crate::measure::estimate::range(m.lines())
            ),
        );
    }
    code_parts(ui, t, &m.parts);
    code_lengths(ui, t, m);
    code_copies(ui, t, m);
    unused_dependencies(ui, t, &m.dependencies);
    if m.left_out > 0 {
        ui.add_space(4.0);
        measure_note(
            ui,
            t,
            crate::trf!(
                "Fichiers laissés de côté (trop gros ou produits automatiquement) : {}",
                "Files left out (too big or generated): {}",
                m.left_out
            ),
        );
    }
}

/// The modules shown of a large project; the others are listed on hover.
const SHOWN_PARTS: usize = 10;

/// The files named on hovering a module.
const HOVERED_FILES: usize = 20;

/// A large project: the review proposed module by module, and what each one holds.
fn code_parts(ui: &mut egui::Ui, t: &Tone, parts: &[crate::measure::Part]) {
    if parts.is_empty() {
        return;
    }
    measure_title(
        ui,
        t,
        crate::trf!(
            "Relecture module par module proposée ({} modules)",
            "Review module by module proposed ({} modules)",
            parts.len()
        ),
    );
    measure_note(
        ui,
        t,
        crate::trf!(
            "Ce projet dépasse {} lignes de code : mieux vaut le relire un module à la fois. Le découpage suit les dossiers.",
            "This project is over {} lines of code: better to review it one module at a time. The cut follows the folders.",
            crate::measure::LARGE_PROJECT
        ),
    );
    for p in parts.iter().take(SHOWN_PARTS) {
        let text = format!(
            "{:>5}  {}  ~{} tok",
            p.lines,
            part_name(p),
            crate::measure::estimate::range(p.lines)
        );
        let mut files: Vec<String> = p.files.iter().take(HOVERED_FILES).cloned().collect();
        if p.files.len() > HOVERED_FILES {
            files.push(crate::trf!(
                "et {} de plus",
                "and {} more",
                p.files.len() - HOVERED_FILES
            ));
        }
        measure_row(ui, t, text, files.join("\n"));
    }
    if parts.len() > SHOWN_PARTS {
        let rest: Vec<String> = parts[SHOWN_PARTS..]
            .iter()
            .map(|p| format!("{:>5}  {}", p.lines, part_name(p)))
            .collect();
        let more = crate::trf!("et {} de plus", "and {} more", parts.len() - SHOWN_PARTS);
        measure_row(ui, t, more, rest.join("\n"));
    }
}

/// A module's name: its folder, and what of it when it isn't the whole.
fn part_name(p: &crate::measure::Part) -> String {
    let mut name = if p.folder.is_empty() {
        crate::tr!("Racine du projet", "Project root").to_string()
    } else {
        format!("{}/", p.folder)
    };
    if p.direct {
        name.push_str(crate::tr!(" (hors sous-dossiers)", " (without subfolders)"));
    }
    if let Some((n, count)) = p.slice {
        name.push_str(&format!("  {n}/{count}"));
    }
    name
}

fn code_lengths(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    use crate::measure::{LONG_FILE, LONG_FUNCTION};
    // The length first, so a long path is the part cut off.
    if !m.files.is_empty() {
        measure_title(
            ui,
            t,
            crate::trf!(
                "Fichiers les plus longs ({} de plus de {} lignes)",
                "Longest files ({} over {} lines)",
                m.long_files(),
                LONG_FILE
            ),
        );
        for f in m.files.iter().take(MEASURED_ROWS) {
            let text = format!("{:>5}  {}", f.lines, f.path);
            measure_row(ui, t, text, f.path.clone());
        }
    }
    if !m.functions.is_empty() {
        measure_title(
            ui,
            t,
            crate::trf!(
                "Fonctions les plus longues ({} de plus de {} lignes)",
                "Longest functions ({} over {} lines)",
                m.long_functions(),
                LONG_FUNCTION
            ),
        );
        for f in m.functions.iter().take(MEASURED_ROWS) {
            let file = f.path.rsplit('/').next().unwrap_or(&f.path);
            let text = format!("{:>5}  {}  ·  {file}", f.lines, f.name);
            measure_row(ui, t, text, format!("{}:{}", f.path, f.line));
        }
    }
    ui.add_space(4.0);
    measure_note(
        ui,
        t,
        crate::tr!(
            "Longueurs en lignes ; les fonctions sont repérées dans le texte, sans compiler.",
            "Lengths in lines; functions are found in the text, without compiling."
        ),
    );
}

/// The copied blocks with the most lines to spare.
fn code_copies(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    if m.files.is_empty() {
        return;
    }
    measure_title(
        ui,
        t,
        crate::trf!(
            "Code répété (blocs : {} · lignes en trop : {})",
            "Copied code (blocks: {} · lines to spare: {})",
            m.duplicates.len(),
            m.copied_lines()
        ),
    );
    for d in m.duplicates.iter().take(MEASURED_ROWS) {
        let mut files: Vec<&str> = d
            .places
            .iter()
            .map(|p| p.path.rsplit('/').next().unwrap_or(&p.path))
            .collect();
        files.dedup();
        let text = format!("{:>5}  ×{}  {}", d.lines, d.places.len(), files.join(", "));
        let places: Vec<String> = d
            .places
            .iter()
            .map(|p| format!("{}:{}-{}", p.path, p.line, p.end))
            .collect();
        measure_row(ui, t, text, places.join("\n"));
    }
    ui.add_space(4.0);
    measure_note(
        ui,
        t,
        crate::trf!(
            "Au moins {} lignes identiques, sans compter les lignes vides, les commentaires, les accolades seules et les imports. Une copie aux noms changés n'est pas repérée.",
            "At least {} identical lines, not counting blank lines, comments, lone braces and imports. A copy with renamed names isn't found.",
            crate::measure::COPY_LINES
        ),
    );
}

fn unused_dependencies(ui: &mut egui::Ui, t: &Tone, d: &crate::measure::Dependencies) {
    measure_title(
        ui,
        t,
        crate::trf!(
            "Dépendances sans usage trouvé : {}",
            "Dependencies with no use found: {}",
            d.unused.len()
        ),
    );
    if d.checked.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!(
                "Non vérifiées : seuls Cargo (Cargo.toml) et npm (package.json) le sont.",
                "Not checked: only Cargo (Cargo.toml) and npm (package.json) are."
            ),
        );
        return;
    }
    for u in d.unused.iter().take(MEASURED_ROWS) {
        let text = format!("{}  ·  {}", u.name, u.manifest);
        measure_row(ui, t, text.clone(), text);
    }
    // All of them on hover: each one may be removed.
    if d.unused.len() > MEASURED_ROWS {
        let rest: Vec<String> = d.unused[MEASURED_ROWS..]
            .iter()
            .map(|u| format!("{}  ·  {}", u.name, u.manifest))
            .collect();
        let more = crate::trf!(
            "et {} de plus",
            "and {} more",
            d.unused.len() - MEASURED_ROWS
        );
        measure_row(ui, t, more, rest.join("\n"));
    }
    measure_note(
        ui,
        t,
        crate::trf!(
            "Fichiers vérifiés : {}. À confirmer avant de retirer une dépendance : un outil ou un module chargé sans être nommé dans le code peut apparaître ici. Les dépendances de développement npm ne sont pas vérifiées.",
            "Files checked: {}. Confirm before removing a dependency: a tool or a plugin loaded without being named in the code may be listed. npm development dependencies aren't checked.",
            d.checked.join(", ")
        ),
    );
}

/// The review by an AI, read-only, started on a click from the measures (and the linter's
/// warnings when they were collected). It only gives its list: nothing is changed.
fn ai_review(
    ui: &mut egui::Ui,
    t: &Tone,
    folder: &str,
    m: &std::sync::Arc<crate::measure::Measures>,
    steps: (&mut crate::app::ai_fill::AiJobs, &str, &[String]),
) {
    let (ai, page_id, existing) = steps;
    use crate::measure::{lint, session};
    measure_title(ui, t, crate::tr!("Relecture par une IA", "AI review"));
    let answer = match session::state(folder) {
        session::State::Running => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(crate::tr!(
                        "Relecture en cours, souvent plusieurs minutes…",
                        "Review running, often for several minutes…"
                    ))
                    .size(12.5)
                    .color(t.secondary),
                );
            });
            return;
        }
        session::State::NotRun => None,
        session::State::Done(answer) => Some(answer),
    };
    match answer.as_deref() {
        Some(Ok(review)) => {
            measure_note(
                ui,
                t,
                crate::trf!("Relecture par {}", "Reviewed by {}", review.ai),
            );
            if review.ranked.is_empty() {
                // The AI ignored the format: show what it wrote.
                ui.add(
                    egui::Label::new(RichText::new(&review.text).size(12.0).color(t.secondary))
                        .wrap(),
                );
            }
            for (i, s) in review.ranked.iter().enumerate() {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{}. {}", i + 1, s.title))
                            .size(13.0)
                            .strong()
                            .color(t.text),
                    )
                    .wrap(),
                );
                let line = crate::trf!(
                    "Gain {} · risque {} · {}",
                    "Gain {} · risk {} · {}",
                    s.gain.label(),
                    s.risk.label(),
                    s.place
                );
                measure_note(ui, t, line);
                ui.add(egui::Label::new(RichText::new(&s.change).size(12.0).color(t.secondary)).wrap());
            }
            if !review.ranked.is_empty() {
                ui.add_space(4.0);
                let n = review.ranked.len();
                let label = crate::trf!("Proposer comme tâches ({n})", "Propose as tasks ({n})");
                if crate::app::style::secondary(ui, &label)
                    .on_hover_text(crate::tr!(
                        "Les ajoute aux tâches proposées par une IA : vous cochez celles à garder, rien n'est ajouté sans votre clic.",
                        "Adds them to the tasks proposed by an AI: you tick the ones to keep, nothing is added without your click."
                    ))
                    .clicked()
                {
                    let titles = crate::measure::rank::step_titles(&review.ranked);
                    let list = ai.proposals.entry(page_id.to_string()).or_default();
                    crate::app::ai_fill::merge_proposals(list, existing, titles);
                    if list.is_empty() {
                        ai.proposals.remove(page_id);
                    }
                    ui.ctx().request_repaint();
                }
                measure_note(
                    ui,
                    t,
                    crate::tr!(
                        "Elles apparaissent dans l'onglet « Tâches » du projet.",
                        "They appear in the project's “Tasks” tab."
                    )
                    .to_string(),
                );
            }
        }
        Some(Err(why)) => {
            let text = crate::trf!("La relecture a échoué : {}", "The review failed: {}", why);
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.secondary)).wrap());
        }
        None => {}
    }
    ui.add_space(4.0);
    let label = if answer.is_some() {
        crate::tr!("Relancer la relecture", "Run the review again")
    } else {
        crate::tr!("Lancer la relecture", "Start the review")
    };
    if crate::app::style::secondary(ui, label).clicked() {
        let report = match lint::state(folder) {
            lint::State::Done(r) => Some(r),
            _ => None,
        };
        let ctx = ui.ctx().clone();
        session::start(folder, m.clone(), report, move || ctx.request_repaint());
        ui.ctx().request_repaint();
    }
    measure_note(
        ui,
        t,
        crate::trf!(
            "Une IA lit le code, sans rien modifier (lecture seule, sans commande qui écrit), et propose des simplifications. Coût estimé : {} tokens.",
            "An AI reads the code without changing anything (read-only, no command that writes) and proposes simplifications. Estimated cost: {} tokens.",
            crate::measure::estimate::range(m.lines())
        ),
    );
}

/// The linter's warnings, run on a click only: unlike the other measures, it runs code.
fn linter_warnings(ui: &mut egui::Ui, t: &Tone, folder: &str) {
    use crate::measure::lint::{self, State};
    measure_title(
        ui,
        t,
        crate::tr!("Avertissements du linter", "Linter warnings"),
    );
    let report = match lint::state(folder) {
        State::Running => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(crate::tr!(
                        "Linter en cours, parfois plusieurs minutes…",
                        "Linter running, sometimes for several minutes…"
                    ))
                    .size(12.5)
                    .color(t.secondary),
                );
            });
            return;
        }
        State::NotRun => None,
        State::Done(report) => Some(report),
    };
    if let Some(report) = &report {
        linter_report(ui, t, report);
    }
    ui.add_space(4.0);
    let label = if report.is_some() {
        crate::tr!("Relancer le linter", "Run the linter again")
    } else {
        crate::tr!("Lancer le linter", "Run the linter")
    };
    if crate::app::style::secondary(ui, label).clicked() {
        let ctx = ui.ctx().clone();
        lint::start(folder, move || ctx.request_repaint());
        ui.ctx().request_repaint();
    }
    measure_note(
        ui,
        t,
        crate::tr!(
            "Clippy, ESLint ou Ruff, s'ils sont installés. Cela peut exécuter du code du projet sur cet ordinateur (scripts de compilation, configuration d'ESLint). Aucune correction n'est appliquée.",
            "Clippy, ESLint or Ruff, when installed. This may run the project's code on this computer (build scripts, ESLint's configuration). No fix is applied."
        ),
    );
}

/// For each linter run, how many warnings it gave and the first ones.
fn linter_report(ui: &mut egui::Ui, t: &Tone, report: &crate::measure::lint::Report) {
    if report.runs.is_empty() && report.skipped.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!(
                "Aucun linter pris en charge à la racine du projet (Cargo, npm, Python).",
                "No supported linter at the project's root (Cargo, npm, Python)."
            ),
        );
    }
    for run in &report.runs {
        let errors = run.warnings.iter().filter(|w| w.error).count();
        // Nothing to count when it couldn't give its list.
        if run.failure.is_none() || !run.warnings.is_empty() {
            measure_note(
                ui,
                t,
                crate::trf!(
                    "{} · avertissements : {} · erreurs : {}",
                    "{} · warnings: {} · errors: {}",
                    run.linter.name(),
                    run.warnings.len() - errors,
                    errors
                ),
            );
        }
        if let Some(why) = &run.failure {
            let text = format!("{} : {why}", run.linter.name());
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.secondary)).wrap());
        }
        for w in run.warnings.iter().take(MEASURED_ROWS) {
            let file = w.path.rsplit('/').next().unwrap_or(&w.path);
            let rule = if w.rule.is_empty() {
                &w.message
            } else {
                &w.rule
            };
            let text = format!("{file}:{}  {rule}", w.line);
            measure_row(
                ui,
                t,
                text,
                format!("{}:{}\n{}\n{}", w.path, w.line, w.rule, w.message),
            );
        }
        if run.warnings.len() > MEASURED_ROWS {
            measure_note(
                ui,
                t,
                crate::trf!(
                    "et {} de plus",
                    "and {} more",
                    run.warnings.len() - MEASURED_ROWS
                ),
            );
        }
    }
    for skipped in &report.skipped {
        measure_note(ui, t, skipped.clone());
    }
}
