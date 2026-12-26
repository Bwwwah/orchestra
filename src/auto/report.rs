//! What the person reads about the sessions: their mode and model, the report of each and the
//! day's.

use super::*;

/// Why no model was written for the session: none of the AI's list could be chosen.
pub fn default_model_reason() -> &'static str {
    crate::tr!(
        "aucune liste de modèles pour cette IA : son réglage par défaut",
        "no list of models for this AI: its own default"
    )
}

/// Why a restarted session has the model it had: it keeps the one first chosen.
pub fn restart_model_reason() -> &'static str {
    crate::tr!(
        "reprise : le modèle choisi au départ de la session",
        "restart: the model chosen when the session first started"
    )
}

/// What the session's mode lets the AI do, as shown to the person.
pub fn mode_note(mode: SessionMode) -> String {
    let what = match mode {
        SessionMode::Careful => crate::tr!(
            "l'IA modifie les fichiers de sa copie et ne lance que les commandes autorisées",
            "the AI edits the files of its copy and only runs the allowed commands"
        ),
        SessionMode::Auto => crate::tr!(
            "l'IA décide seule des commandes qu'elle lance, avec vos droits",
            "the AI decides by itself which commands it runs, with your rights"
        ),
    };
    format!("{} — {what}", mode.label())
}

/// The model of a session as shown to the person: its name (or « réglage par défaut de
/// l'IA ») — why it was chosen (difficulty estimated : …). None for an older record that
/// knows neither the model nor why.
pub fn model_note(r: &crate::model::RunRecord) -> Option<String> {
    if r.model.is_empty() && r.model_reason.is_empty() && r.model_swap.is_none() {
        return None;
    }
    let mut s = if let Some(x) = &r.model_swap {
        crate::trf!(
            "`{}`, utilisé à la place de `{}`, que Vibe dit indisponible",
            "`{}`, used in place of `{}`, which Vibe says is not available",
            x.running,
            x.missing
        )
    } else if r.model.is_empty() {
        crate::tr!("réglage par défaut de l'IA", "the AI's own default").to_string()
    } else {
        format!("`{}`", r.model)
    };
    if !r.model_reason.is_empty() {
        // After a replacement, the reason was for the model set, not for the one used.
        s.push_str(if r.model_swap.is_some() {
            crate::tr!(" — au départ : ", " — at the start: ")
        } else {
            " — "
        });
        s.push_str(&r.model_reason);
    }
    if !r.difficulty.is_empty() {
        s.push_str(&crate::trf!(
            " (difficulté estimée : {})",
            " (estimated difficulty: {})",
            r.difficulty
        ));
    }
    Some(s)
}

/// The report of one work session, in Markdown.
pub fn session_report(
    r: &crate::model::RunRecord,
    commits: &[String],
    dirty: usize,
    summary: &str,
) -> String {
    let mins = r.ended.saturating_sub(r.started) / 60_000;
    let mut s = crate::trf!("# Rapport · {}\n\n", "# Report · {}\n\n", r.title);
    s.push_str(&crate::trf!("- **IA** : {} · {} tour(s) · {} → {} ({mins} min)\n- **Consommation** : ≈ {:.0} % de la session de 5 h · {} tokens\n- **Arrêt** : {}\n- **Branche** : `{}`\n", "- **AI**: {} · {} turn(s) · {} → {} ({mins} min)\n- **Usage**: ≈ {:.0} % of the 5-hour session · {} tokens\n- **Stopped**: {}\n- **Branch**: `{}`\n",
        r.tool,
        r.turns,
        hm(r.started),
        hm(r.ended),
        r.pct,
        crate::sessions::human_tokens(r.tokens),
        r.outcome,
        r.branch
    ));
    if let Some(m) = model_note(r) {
        s.push_str(&crate::trf!("- **Modèle** : {m}\n", "- **Model**: {m}\n"));
    }
    let m = mode_note(r.mode);
    s.push_str(&crate::trf!("- **Mode** : {m}\n", "- **Mode**: {m}\n"));
    if !r.skills_unread.is_empty() {
        let names = r.skills_unread.join(", ");
        s.push_str(&crate::trf!(
            "- **Skills actifs non lus** : {names} (pas validés pour une IA seule, voir l'écran Skills)\n",
            "- **Active skills not read**: {names} (not validated for an AI alone, see the Skills screen)\n"
        ));
    }
    s.push_str(crate::tr!(
        "\n## Étapes terminées\n\n",
        "\n## Steps finished\n\n"
    ));
    if r.steps_done.is_empty() {
        s.push_str(crate::tr!("- aucune\n", "- none\n"));
    }
    for x in &r.steps_done {
        s.push_str(&format!("- {x}\n"));
    }
    if !r.checks.is_empty() {
        s.push_str(crate::tr!("\n## Vérification\n\n", "\n## Checks\n\n"));
        for c in &r.checks {
            // The first line, then a failed command's output as it was, in a code block.
            match c.split_once('\n') {
                Some((line, output)) => s.push_str(&format!(
                    "- {line}\n\n```\n{}\n```\n\n",
                    output.replace("```", "ˋˋˋ")
                )),
                None => s.push_str(&format!("- {c}\n")),
            }
        }
    }
    s.push_str(crate::tr!("\n## Commits\n\n", "\n## Commits\n\n"));
    if commits.is_empty() {
        s.push_str(crate::tr!("- aucun\n", "- none\n"));
    }
    for c in commits.iter().take(30) {
        s.push_str(&format!("- `{c}`\n"));
    }
    if dirty > 0 {
        s.push_str(&crate::trf!(
            "\n{dirty} fichier(s) modifié(s) non enregistré(s) dans la copie.\n",
            "\n{dirty} unsaved changed file(s) in the copy.\n"
        ));
    }
    let summary = strip_markers(summary);
    if !summary.is_empty() {
        s.push_str(crate::tr!(
            "\n## Compte rendu de l'IA\n\n",
            "\n## The AI's summary\n\n"
        ));
        s.push_str(summary.trim());
        s.push('\n');
    }
    s.push_str(crate::tr!("\n## Et maintenant\n\nDans la boîte de réception, sur le message de fin de session : **Fusionner** pour intégrer ce travail dans votre branche, ou **Abandonner** pour le jeter.\n", "\n## What now\n\nIn the inbox, on the session's end message: **Merge** to bring this work into your branch, or **Discard** to throw it away.\n"));
    s
}

/// The days whose overall report is due at `now`, with their ended sessions: yesterday
/// (Orchestra may have been closed at the hour), and today once `hour` has come; not those
/// already written (`last`, YYYY-MM-DD), nor a day without any ended session. One project is
/// enough, and sessions still running don't hold it back (they always run on some setups).
pub fn daily_due(
    now: u64,
    hour: u8,
    last: &str,
    runs: &[crate::model::RunRecord],
) -> Vec<(String, Vec<crate::model::RunRecord>)> {
    let mut days = vec![local_day(now.saturating_sub(86_400_000))];
    if local_hour(now) >= hour {
        days.push(local_day(now));
    }
    days.into_iter()
        .filter(|d| last < d.as_str())
        .filter_map(|d| {
            let of_day: Vec<crate::model::RunRecord> = runs
                .iter()
                .filter(|r| r.ended > 0 && local_day(r.ended) == d)
                .cloned()
                .collect();
            (!of_day.is_empty()).then_some((d, of_day))
        })
        .collect()
}

/// The day's overall report, from the sessions of the day.
pub fn daily_report(day: &str, runs: &[&crate::model::RunRecord]) -> String {
    let total: f32 = runs.iter().map(|r| r.pct).sum();
    let tokens: u64 = runs.iter().map(|r| r.tokens).sum();
    let steps: usize = runs.iter().map(|r| r.steps_done.len()).sum();
    let mut projects: Vec<&str> = runs.iter().map(|r| r.title.as_str()).collect();
    projects.sort();
    projects.dedup();
    let mut s = crate::trf!(
        "# Bilan de la journée · {day}\n\n",
        "# Daily summary · {day}\n\n"
    );
    s.push_str(&crate::trf!("- **{} projet(s)**, {} session(s) de travail, {steps} étape(s) terminée(s)\n- **Consommation** : ≈ {total:.0} % de sessions de 5 h · {} tokens\n\n", "- **{} project(s)**, {} work session(s), {steps} step(s) finished\n- **Usage**: ≈ {total:.0} % of 5-hour sessions · {} tokens\n\n",
        projects.len(),
        runs.len(),
        crate::sessions::human_tokens(tokens)
    ));
    for p in projects {
        s.push_str(&format!("## {p}\n\n"));
        for r in runs.iter().filter(|r| r.title == p) {
            s.push_str(&crate::trf!(
                "- {} → {} · {} · ≈ {:.0} % · {} étape(s)\n",
                "- {} → {} · {} · ≈ {:.0} % · {} step(s)\n",
                hm(r.started),
                hm(r.ended),
                r.outcome,
                r.pct,
                r.steps_done.len()
            ));
            for x in &r.steps_done {
                s.push_str(&format!("  - {x}\n"));
            }
        }
        s.push('\n');
    }
    s
}
