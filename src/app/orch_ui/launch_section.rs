//! « Sessions de ce projet », in the panel « Réglages du projet » of the new interface: the
//! launch settings of `launch_settings_window` as rows, kept as they change.

use super::*;
use crate::accounts::Choice;
use crate::app::parts::kit;
use crate::app::settings::{Look, named, switch};
use crate::app::style::{hues, typo};

/// An account picked for an AI in this project; None as its id: the default again.
pub(in crate::app) type AccountPick = (Agent, Option<String>);

impl NotesApp {
    /// The rows for the project `id`, drawn in a `ui` that `style::skin` was put on. What
    /// changes is kept in the project at once, but the account, which is returned.
    pub(in crate::app) fn launch_section(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        accounts: &[Choice],
        t: &Tone,
        l: &Look,
    ) -> Option<AccountPick> {
        let mut seen = self.launch_seen(id)?;
        let d = self.orch.drafts.get_mut(id)?;
        let picked = rows(ui, id, d, &mut seen, accounts, t, l);
        self.keep_launch(id, &seen);
        picked
    }
}

/// Closed without a yes: « Libre » stays off, and its warning goes.
pub(in crate::app) fn forget_auto_warning(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|s| s.remove::<bool>(auto_warn_id(id)));
}

fn small(ui: &mut egui::Ui, text: &str, color: Color32) {
    let text = RichText::new(text)
        .font(typo::text(typo::CAPTION))
        .color(color);
    ui.add(egui::Label::new(text).wrap());
}

fn rows(
    ui: &mut egui::Ui,
    id: &str,
    d: &mut Draft,
    seen: &mut LaunchSeen,
    accounts: &[Choice],
    t: &Tone,
    l: &Look,
) -> Option<AccountPick> {
    let (code, busy) = (seen.code, seen.busy);
    let commits = seen.limits.allow_commits;
    if busy {
        small(
            ui,
            crate::tr!(
                "Une session est en cours : l'IA, le modèle et le plafond se règlent une fois qu'elle est finie.",
                "A session is running: the AI, the model and the ceiling can be set once it is over."
            ),
            hues(ui).orange,
        );
        ui.add_space(6.0);
    }
    if is_automatic(d, commits, code, seen.on_main(id)) {
        small(
            ui,
            &automatic_explained(seen.limits.default_limit),
            t.tertiary,
        );
    } else if ui
        .add_enabled(
            !busy,
            egui::Link::new(
                RichText::new(crate::tr!("Revenir en automatique", "Back to automatic"))
                    .font(typo::text(13.0))
                    .color(ui.visuals().hyperlink_color),
            ),
        )
        .on_hover_text(automatic_explained(seen.limits.default_limit))
        .clicked()
    {
        reset_to_automatic(d, commits, seen.to_main.get_mut(id));
        forget_auto_warning(ui.ctx(), id);
    }

    ui.add_space(6.0);

    let help = crate::tr!(
        "Pour les étapes qui ne sont confiées à aucune IA.",
        "For the steps entrusted to no AI."
    );
    kit::setting_row(ui, crate::tr!("IA", "AI"), Some(help), |ui| {
        agent_pick(ui, id, d, busy, &seen.connected)
    });
    let picked = crate::app::accounts_ui::project_rows(ui, accounts, t, l);
    let help = crate::tr!(
        "Celui choisi sur une étape passe avant.",
        "The one chosen on a step comes first."
    );
    kit::setting_row(ui, crate::tr!("Modèle", "Model"), Some(help), |ui| {
        model_pick(ui, id, d, busy)
    });
    kit::setting_row(
        ui,
        crate::tr!("Plafond", "Ceiling"),
        Some(crate::tr!(
            "La session s'arrête à ce niveau de la fenêtre de 5 h de l'abonnement.",
            "The session stops at this level of the subscription's 5-hour window."
        )),
        |ui| ceiling_pick(ui, d, seen),
    );
    let endless = crate::tr!("Mode sans fin", "Endless mode");
    kit::setting_row(
        ui,
        endless,
        Some(crate::tr!(
            "L'IA trouve elle-même les étapes suivantes.",
            "The AI finds the next steps by itself."
        )),
        |ui| {
            named(ui, endless, |ui| switch(ui, &mut d.endless, l))
                .on_hover_text(endless_explained())
        },
    );
    if d.endless {
        small(
            ui,
            crate::tr!(
                "S'arrête dès que l'une est atteinte :",
                "Stops as soon as one is reached:"
            ),
            t.tertiary,
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            end_conditions(ui, &mut d.end, t);
        });
        ui.add_space(8.0);
    }
    if endless_on_main(d.endless, seen.on_main(id)) {
        small(
            ui,
            &format!("⚠ {}", endless_main_warning()),
            hues(ui).orange,
        );
        ui.add_space(8.0);
    }
    more_rows(ui, id, d, seen, t, l);
    picked
}

/// What the mockup leaves out of the panel, folded: the economy, the mode, the commits and
/// « sur main » of a code project, the mission. Open from the start when one was changed.
fn more_rows(
    ui: &mut egui::Ui,
    id: &str,
    d: &mut Draft,
    seen: &mut LaunchSeen,
    t: &Tone,
    l: &Look,
) {
    use crate::project::SessionMode;
    let busy = seen.busy;
    let changed = d.saving != crate::model::Saving::default()
        || d.mode != SessionMode::Careful
        || !d.mission.trim().is_empty()
        || (seen.code && (d.commits != seen.limits.allow_commits || seen.on_main(id)));
    let key = egui::Id::unique(("project-settings-more", id));
    let open = ui.data_mut(|s| *s.get_temp_mut_or_insert_with(key, || changed));
    let label = if open {
        crate::tr!("Moins de réglages", "Fewer settings")
    } else {
        crate::tr!("Plus de réglages", "More settings")
    };
    if crate::app::projects::quiet_link_flush(ui, label, t).clicked() {
        ui.data_mut(|s| s.insert_temp(key, !open));
    }
    if !open {
        return;
    }
    let help = crate::tr!(
        "Un modèle plus léger, ou plus de réflexion.",
        "A lighter model, or more thinking."
    );
    kit::setting_row(ui, crate::tr!("Économie", "Economy"), Some(help), |ui| {
        saving_pick(ui, id, d, busy)
    });
    let help = if d.mode == SessionMode::Auto {
        crate::tr!("Sans liste d'autorisations.", "Without allow lists.")
    } else {
        crate::tr!(
            "Seulement les commandes autorisées.",
            "Only the allowed commands."
        )
    };
    kit::setting_row(ui, crate::tr!("Mode", "Mode"), Some(help), |ui| {
        mode_choice(ui, id, d, busy)
    });
    auto_warning(ui, id, d, &seen.craft_open);
    if let Some(to_main) = seen.to_main.get_mut(id) {
        let name = crate::tr!("Commits", "Commits");
        let help = crate::tr!(
            "L'IA peut faire des commits sur sa branche, envoyée sur GitHub après chaque tour.",
            "The AI may commit on its branch, pushed to GitHub after each turn."
        );
        kit::setting_row(ui, name, Some(help), |ui| {
            named(ui, name, |ui| switch(ui, &mut d.commits, l))
        });
        let name = crate::tr!("Fusionner dans main", "Merge into main");
        let help = crate::tr!(
            "À la fin de chaque session, son travail est fusionné tout seul, si le dossier du projet est sur main ou master.",
            "At the end of each session, its work is merged by itself, if the project's folder is on main or master."
        );
        kit::setting_row(ui, name, Some(help), |ui| {
            named(ui, name, |ui| switch(ui, to_main, l))
        });
    }
    ui.add_space(8.0);
    let mission = ui.label(
        RichText::new(crate::tr!("Consigne (facultatif)", "Mission (optional)"))
            .font(typo::medium(typo::TEXT))
            .color(t.text),
    );
    ui.add_space(6.0);
    ui.add(
        egui::TextEdit::multiline(&mut d.mission)
            .hint_text(faces::hint(ui, default_mission()))
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .font(typo::text(13.0)),
    )
    .labelled_by(mission.id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        d: Draft,
        seen: LaunchSeen,
        accounts: Vec<Choice>,
        picked: Option<AccountPick>,
        fonts: bool,
    }

    fn shown(change: impl FnOnce(&mut Tested)) -> Harness<'static, Tested> {
        let d = Draft::new(None, true);
        let limits = crate::model::OrchSettings {
            allow_commits: true,
            ..Default::default()
        };
        let mut s = Tested {
            seen: LaunchSeen {
                code: true,
                busy: false,
                connected: vec![Agent::ClaudeCode],
                craft_open: vec![],
                stands: HashMap::new(),
                limits,
                to_main: HashMap::from([("p".to_string(), false)]),
                before: d.prefs(),
            },
            d,
            accounts: vec![],
            picked: None,
            fonts: false,
        };
        change(&mut s);
        let mut h = Harness::builder()
            .with_size([380.0, 1100.0])
            .build_ui_state(
                |ui, s: &mut Tested| {
                    if !s.fonts {
                        crate::app::setup_fonts(ui.ctx());
                        // « ✨ » is in none of the fonts of the tests.
                        ui.ctx()
                            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                        s.fonts = true;
                        return;
                    }
                    crate::app::style::skin(ui);
                    let (t, l) = crate::app::settings::screen_look();
                    let picked = rows(ui, "p", &mut s.d, &mut s.seen, &s.accounts, &t, &l);
                    s.picked = picked.or(s.picked.take());
                },
                s,
            );
        h.run();
        h
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    /// A row's own switch or menu, which has the row's name.
    fn control(h: &mut Harness<'static, Tested>, role: egui::Role, label: &str) {
        h.get_by_role_and_label(role, label).click();
        h.run();
    }

    /// Only shown, the settings stay « Automatique » and nothing is there to keep.
    #[test]
    fn showing_the_rows_changes_nothing() {
        let h = shown(|_| {});
        for row in ["IA", "Modèle", "Plafond", "Plus de réglages"] {
            h.get_by_label(row);
        }
        assert!(h.query_by_label("Revenir en automatique").is_none());
        let s = h.state();
        assert!(s.d.prefs() == s.seen.before && !s.d.touched);
    }

    #[test]
    fn endless_mode_is_switched_on_then_everything_goes_back_to_automatic() {
        let mut h = shown(|_| {});
        control(&mut h, egui::Role::Switch, "Mode sans fin");
        assert!(h.state().d.endless);
        h.get_by_label("une durée");
        click(&mut h, "Plus de réglages");
        control(&mut h, egui::Role::Switch, "Fusionner dans main");
        assert!(h.state().seen.on_main("p"));
        h.get_by_label_contains("sera fusionné tout seul dans main");
        click(&mut h, "Revenir en automatique");
        let s = h.state();
        assert!(is_automatic(&s.d, true, true, s.seen.on_main("p")));
    }

    /// The rest of the launch settings is one click away, and there from the start once
    /// one of them was changed. Without code, no word of git.
    #[test]
    fn no_launch_setting_is_lost() {
        let mut h = shown(|_| {});
        assert!(h.query_by_label("Commits").is_none());
        click(&mut h, "Plus de réglages");
        for row in ["Économie", "Mode", "Commits", "Fusionner dans main"] {
            assert!(h.query_all_by_label(row).next().is_some(), "{row}");
        }
        control(&mut h, egui::Role::Switch, "Commits");
        assert!(!h.state().d.commits);
        let h = shown(|s| {
            s.d.mission = "Corrige les tests".into();
            s.seen.code = false;
            s.seen.to_main.clear();
        });
        h.get_by_label("Moins de réglages");
        assert!(h.query_by_label("Commits").is_none());
    }

    #[test]
    fn an_account_is_picked_for_the_project() {
        let mut h = shown(|s| {
            s.accounts = vec![Choice {
                agent: Agent::Codex,
                accounts: vec![],
                default: crate::accounts::USUAL.into(),
                project: None,
            }];
        });
        control(&mut h, egui::Role::ComboBox, "Compte Codex");
        click(&mut h, "habituel");
        let usual = crate::accounts::USUAL.to_string();
        assert_eq!(h.state().picked, Some((Agent::Codex, Some(usual))));
    }

    /// While a session runs, what it was started with can't be changed, and why is said.
    #[test]
    fn a_running_session_holds_its_settings() {
        let h = shown(|s| s.seen.busy = true);
        h.get_by_label_contains("Une session est en cours");
    }
}
