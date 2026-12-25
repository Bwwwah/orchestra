//! Settings › AIs and accounts, under the AIs Orchestra knows: those the person added by hand
//! (`own_ai`), and « Ajouter une autre IA ».

use super::*;
use crate::app::parts::kit;
use crate::own_ai::{OwnAi, TASK};

/// What the person did on these cards.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Keep(OwnAi),
    Remove(String),
}

fn draft_key() -> egui::Id {
    egui::Id::unique("own-ai-draft")
}

/// The AIs added, then the form that adds one (its text is kept while it is open).
fn own_ais_ui(ui: &mut egui::Ui, list: &[OwnAi], t: &Tone, l: &Look) -> Option<Act> {
    let mut act = None;
    section(ui, crate::tr!("Autres IA", "Other AIs"), t, l);
    super::teams::caption(
        ui,
        crate::tr!(
            "Une IA en terminal qu'Orchestra ne connaît pas. Orchestra ne lit ni ses conversations ni sa consommation, et ne la lance jamais seule. Elle s'ouvre depuis le menu « … » d'un projet ou d'une tâche, après ton accord.",
            "An AI in a terminal that Orchestra doesn't know. Orchestra reads neither its conversations nor its use, and never starts it alone. It opens from the « … » menu of a project or a task, once you agree."
        ),
    );
    ui.add_space(8.0);
    for ai in list {
        ui.push_id(("own-ai", &ai.id), |ui| {
            kit::card(ui, |ui| {
                let mcp = if ai.mcp_file.is_empty() {
                    crate::tr!("sans les outils d'Orchestra", "without Orchestra's tools")
                } else {
                    crate::tr!("outils d'Orchestra branchés", "Orchestra's tools plugged in")
                };
                let about = format!("{} · {mcp}", ai.command);
                kit::setting_row(ui, &ai.name, Some(&about), |ui| {
                    let r = button(ui, crate::tr!("Retirer", "Remove"), t, l);
                    let says = crate::trf!("Retirer {}", "Remove {}", ai.name);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &says));
                    if r.clicked() {
                        act = Some(Act::Remove(ai.id.clone()));
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
    let Some(mut draft) = ui.data(|d| d.get_temp::<OwnAi>(draft_key())) else {
        let add = crate::tr!("Ajouter une autre IA", "Add another AI");
        if action_button(ui, add, false).clicked() {
            ui.data_mut(|d| d.insert_temp(draft_key(), OwnAi::default()));
        }
        return act;
    };
    let mut open = true;
    kit::card(ui, |ui| {
        let line = |ui: &mut egui::Ui, name: &str, desc: &str, text: &mut String, hint: &str| {
            row(ui, name, desc, t, |ui| {
                let r = ui.add(field(text, hint, 260.0, t, l));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
            });
        };
        line(ui, crate::tr!("Nom", "Name"), "", &mut draft.name, crate::tr!("Mon IA", "My AI"));
        line(
            ui,
            crate::tr!("Commande", "Command"),
            crate::tr!("Celle que tu tapes pour l'ouvrir et lui parler.", "The one you type to open it and talk with it."),
            &mut draft.command,
            "monia",
        );
        line(
            ui,
            crate::tr!("Commande pour une seule tâche (facultatif)", "Command for a single task (optional)"),
            crate::tr!(
                "Elle fait la tâche puis s'arrête. Écris {consigne} là où va le texte de la tâche.",
                "It does the task then ends. Write {consigne} where the task's text goes."
            ),
            &mut draft.one_run,
            &format!("monia run {TASK}"),
        );
        line(
            ui,
            crate::tr!("Fichier MCP (facultatif)", "MCP file (optional)"),
            crate::tr!(
                "Son fichier .json de serveurs MCP : Orchestra s'y ajoute, pour que l'IA lise et mette à jour tes projets.",
                "Its .json file of MCP servers: Orchestra adds itself to it, so that the AI reads and updates your projects."
            ),
            &mut draft.mcp_file,
            "~/.monia/mcp.json",
        );
        let checked = draft.checked();
        // Nothing to blame before anything is typed.
        if let Err(why) = &checked
            && !draft.name.is_empty()
            && !draft.command.is_empty()
        {
            super::teams::caption(ui, why);
        }
        ui.horizontal(|ui| {
            let add = crate::tr!("Ajouter", "Add");
            let r = ui.add_enabled_ui(checked.is_ok(), |ui| action_button(ui, add, true)).inner;
            if let (true, Ok(ai)) = (r.clicked(), &checked) {
                act = Some(Act::Keep(ai.clone()));
                open = false;
            }
            if action_button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                open = false;
            }
        });
    });
    ui.data_mut(|d| {
        if open {
            d.insert_temp(draft_key(), draft);
        } else {
            d.remove::<OwnAi>(draft_key());
        }
    });
    act
}

impl NotesApp {
    pub(super) fn own_ai_cards(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        match own_ais_ui(ui, &self.ws.settings.own_ais, t, l) {
            None => return,
            Some(Act::Keep(mut ai)) => {
                ai.id = uuid::Uuid::new_v4().simple().to_string();
                if let Some(Err(why)) = ai.plug() {
                    self.fail(crate::trf!(
                        "{} ajoutée, mais pas branchée à Orchestra : {why}",
                        "{} added, but not plugged into Orchestra: {why}",
                        ai.name
                    ));
                } else {
                    self.ack(crate::trf!("{} ajoutée.", "{} added.", ai.name));
                }
                self.ws.settings.own_ais.push(ai);
            }
            Some(Act::Remove(id)) => {
                let list = &mut self.ws.settings.own_ais;
                let Some(i) = list.iter().position(|a| a.id == id) else {
                    return;
                };
                let ai = list.remove(i);
                // Another one added by hand may be plugged in through the same file.
                let shared = list.iter().any(|a| a.mcp_file == ai.mcp_file);
                if !shared && let Err(why) = ai.unplug() {
                    self.fail(crate::trf!(
                        "{} retirée, mais Orchestra est encore dans son fichier MCP : {why}",
                        "{} removed, but Orchestra is still in its MCP file: {why}",
                        ai.name
                    ));
                }
            }
        }
        self.dirty_since.get_or_insert_with(Instant::now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn an_ai_is_added_then_removed_by_hand() {
        type S = (Vec<OwnAi>, Option<Act>);
        let mut h = Harness::builder().with_size([760.0, 700.0]).build_ui_state(
            |ui, s: &mut S| {
                crate::app::setup_fonts(ui.ctx());
                let (t, l) = screen_look();
                if let Some(a) = own_ais_ui(ui, &s.0, &t, &l) {
                    s.1 = Some(a);
                }
            },
            (vec![], None),
        );
        h.run();
        let click = |h: &mut Harness<'static, S>, label: &str| {
            h.get_by_label(label).click();
            // Enough frames that the next click isn't taken for a double click.
            h.run_steps(24);
        };
        // The row's title has the same words.
        let pick = |h: &mut Harness<'static, S>, name: &str| {
            h.get_by_role_and_label(egui::Role::TextInput, name).click();
            h.run_steps(24);
        };
        click(&mut h, "Ajouter une autre IA");
        for (name, text) in [
            ("Nom", "Mon IA"),
            ("Commande", "monia"),
            ("Commande pour une seule tâche (facultatif)", "monia run"),
        ] {
            pick(&mut h, name);
            h.event(egui::Event::Text(text.into()));
            h.run_steps(4);
        }
        // The task has no place in it yet.
        click(&mut h, "Ajouter");
        assert_eq!(h.state().1, None);
        pick(&mut h, "Commande pour une seule tâche (facultatif)");
        h.key_press(egui::Key::End);
        h.event(egui::Event::Text(" {consigne}".into()));
        h.run_steps(4);
        click(&mut h, "Ajouter");
        let Some(Act::Keep(ai)) = h.state().1.clone() else {
            panic!("{:?}", h.state().1);
        };
        assert_eq!((ai.name.as_str(), ai.one_run.as_str()), ("Mon IA", "monia run {consigne}"));
        h.state_mut().0 = vec![OwnAi { id: "a".into(), ..ai }];
        h.run();
        click(&mut h, "Retirer Mon IA");
        assert_eq!(h.state().1, Some(Act::Remove("a".into())));
    }
}
