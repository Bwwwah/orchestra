//! Tasks asked of the AI on a project's page: from the project itself or from a pasted text, and
//! the proposals to tick before they become tasks.

use super::*;

/// Under the steps: ask the AI for steps (from the project or from a pasted text), and
/// the proposals to tick before they become steps. Nothing is added without a click.
pub(super) fn ai_steps(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &mut Project,
    ai: &mut crate::app::ai_fill::AiJobs,
    prefer: Option<crate::sessions::Tool>,
    t: &Tone,
) {
    let folder = pr.folder.trim().to_string();
    let folder_ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let existing: Vec<String> = pr
        .steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .map(|s| s.title.clone())
        .collect();
    if let Some(list) = ai.proposals.get_mut(page_id) {
        let mut add = false;
        let mut drop = false;
        proposal_box(
            ui,
            crate::tr!(
                "Proposées par l'IA — cochez celles à garder",
                "Proposed by the AI — tick the ones to keep"
            ),
            |ui| {
                ui.add_space(2.0);
                for (title, keep) in list.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(keep, "");
                        let room = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(room, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(room);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title.as_str()).size(13.5).color(if *keep {
                                            t.text
                                        } else {
                                            t.tertiary
                                        }),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                    });
                }
                ui.add_space(4.0);
                let n = list.iter().filter(|(_, k)| *k).count();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            n > 0,
                            egui::Button::new(
                                RichText::new(crate::trf!("Ajouter ({n})", "Add ({n})")).size(13.0),
                            ),
                        )
                        .clicked()
                    {
                        add = true;
                    }
                    drop = bare_button(ui, crate::tr!("Ignorer", "Dismiss"), t.tertiary);
                });
            },
        );
        if add {
            for (title, _) in list.clone().into_iter().filter(|(_, keep)| *keep) {
                let id = pr.add_step(&title, crate::project::SOURCE_ACCEPTED);
                ai.proposal_added(page_id, &title, id);
            }
        }
        if add || drop {
            ai.proposals.remove(page_id);
        }
        return;
    }
    if ai.tasking(page_id) {
        let text = crate::tr!("L'IA prépare des tâches…", "The AI is preparing tasks…");
        if proposal_wait(ui, text, t) {
            ai.cancel_task(page_id);
        }
        return;
    }
    let paste_key = ("paste-open", page_id);
    if flag(ui, paste_key) {
        let text_key = egui::Id::unique(("paste-text", page_id));
        let mut text: String = ui.ctx().data(|d| d.get_temp(text_key)).unwrap_or_default();
        ui.add(
            egui::TextEdit::multiline(&mut text)
                .hint_text(faces::hint(ui, crate::tr!("Collez des notes, un mail, une liste en vrac… l'IA en fait des tâches claires.", "Paste notes, an email, a rough list… the AI turns it into clear tasks.")))
                .desired_rows(5)
                .desired_width(f32::INFINITY)
                .font(faces::Faces::OURS.text(13.0)),
        );
        // Joined images (screenshots…): pasted from the clipboard or dropped on the window.
        let img_key = egui::Id::unique(("paste-images", page_id));
        let err_key = egui::Id::unique(("paste-image-error", page_id));
        let mut images: Vec<String> = ui.ctx().data(|d| d.get_temp(img_key)).unwrap_or_default();
        let mut err: Option<String> = ui.ctx().data(|d| d.get_temp(err_key)).unwrap_or_default();
        let dropped: Vec<String> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| crate::sync::is_image(p))
                .map(|p| p.display().to_string())
                .collect()
        });
        for p in dropped {
            if !images.contains(&p) {
                images.push(p);
                err = None;
            }
        }
        let mut remove = None;
        for (i, p) in images.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let name = std::path::Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.clone());
                ui.label(
                    RichText::new(crate::trf!("Image : {name}", "Image: {name}"))
                        .size(12.5)
                        .color(t.secondary),
                )
                .on_hover_text(p.as_str());
                if icons::delete_cross(
                    ui,
                    18.0,
                    t.tertiary,
                    t.text,
                    t.selected,
                    crate::tr!("Retirer l'image", "Remove the image"),
                )
                .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            images.remove(i);
        }
        if let Some(e) = &err {
            ui.label(RichText::new(e.as_str()).size(12.5).color(t.tertiary));
        }
        let mut close = false;
        // The actions, set apart from the field and from one another.
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
            let ready = !text.trim().is_empty() || !images.is_empty();
            if ui.add_enabled(ready, egui::Button::new(RichText::new(crate::tr!("Transformer en tâches", "Turn into tasks")).size(13.0))).clicked() {
                crate::app::ai_fill::request(ui.ctx(), crate::app::ai_fill::AiReq::Tasks { page_id: page_id.to_string(), folder: folder.clone(), existing: existing.clone(), prefer, text: Some(text.clone()), images: images.clone() });
                close = true;
            }
            let paste = ui
                .add(egui::Button::new(RichText::new(crate::tr!("Coller une image", "Paste an image")).size(13.0)))
                .on_hover_text(crate::tr!("Joint l'image copiée (une capture d'écran…) ; vous pouvez aussi glisser des images sur la fenêtre", "Joins the copied image (a screenshot…); you can also drop images on the window"));
            if paste.clicked() {
                match crate::clip::paste_image() {
                    Ok(p) => {
                        images.push(p.display().to_string());
                        err = None;
                    }
                    Err(e) => err = Some(crate::trf!("Pas d'image : {e}", "No image: {e}")),
                }
            }
            if bare_button(ui, crate::tr!("Annuler", "Cancel"), t.tertiary) {
                close = true;
            }
        });
        ui.add_space(4.0);
        if close {
            text.clear();
            images.clear();
            err = None;
            toggle_flag(ui, paste_key);
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(text_key, text);
            d.insert_temp(img_key, images);
            d.insert_temp(err_key, err);
        });
        return;
    }
    // Once the project has tasks, both ways wait in the « … » of the tasks' title
    // (`more_tasks_menu`): here, they are how a project starts.
    if !pr.steps.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let r = ui
            .add_enabled_ui(folder_ok, |ui| action_link(ui, suggest_label()))
            .inner
            .on_hover_text(suggest_how(ai))
            .on_disabled_hover_text(crate::tr!("Indiquez d'abord le dossier du projet", "Set the project's folder first"));
        if r.clicked() && folder_ok {
            crate::app::ai_fill::request(ui.ctx(), crate::app::ai_fill::AiReq::Tasks { page_id: page_id.to_string(), folder: folder.clone(), existing: existing.clone(), prefer, text: None, images: vec![] });
        }
        if quiet_link(ui, from_text_label(), t).on_hover_text(from_text_how()).clicked() {
            toggle_flag(ui, paste_key);
        }
    });
}

fn suggest_label() -> &'static str {
    crate::tr!("Suggérer des tâches", "Suggest tasks")
}

fn suggest_how(ai: &crate::app::ai_fill::AiJobs) -> String {
    match ai.steps_via {
        Some(service) => crate::trf!("{} reçoit un résumé du dossier (Paramètres › Assistants) et propose des tâches ; vous choisissez celles à garder.", "{} gets a summary of the folder (Settings › Assistants) and proposes tasks; you choose which to keep.", service),
        None => crate::tr!("L'IA lit le code sans rien modifier et propose des tâches précises (fonctionnalité, technique, sécurité), faites pour être menées par une IA en autonomie ; vous choisissez celles à garder.", "The AI reads the code without changing anything and proposes precise tasks (feature, technical, security), made to be carried out by an AI on its own; you choose which to keep.").to_string(),
    }
}

fn from_text_label() -> &'static str {
    crate::tr!("Depuis un texte", "From a text")
}

fn from_text_how() -> &'static str {
    crate::tr!("Collez un texte, joignez des images : l'IA en fait des tâches", "Paste a text, join images: the AI turns them into tasks")
}

/// The « … » of the tasks' title, once the project has some: the AI suggests tasks, or makes
/// them out of a text (`ai_steps` goes on under the title).
pub(super) fn more_tasks_menu(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &Project,
    ai: &crate::app::ai_fill::AiJobs,
    prefer: Option<crate::sessions::Tool>,
    t: &Tone,
) {
    let folder = pr.folder.trim().to_string();
    let folder_ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let name = crate::tr!("Autres façons d'ajouter des tâches", "Other ways to add tasks");
    let more = icons::button(ui, icons::Icon::More, 24.0, t.secondary, t.hover, name);
    more.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(200.0);
        let r = ui
            .add_enabled(folder_ok, egui::Button::new(suggest_label()))
            .on_hover_text(suggest_how(ai))
            .on_disabled_hover_text(crate::tr!("Indiquez d'abord le dossier du projet", "Set the project's folder first"));
        if r.clicked() {
            let existing = pr
                .steps
                .iter()
                .filter(|s| s.status != StepStatus::Done)
                .map(|s| s.title.clone())
                .collect();
            crate::app::ai_fill::request(ui.ctx(), crate::app::ai_fill::AiReq::Tasks { page_id: page_id.to_string(), folder, existing, prefer, text: None, images: vec![] });
            ui.close();
        }
        if ui.button(from_text_label()).on_hover_text(from_text_how()).clicked() {
            toggle_flag(ui, ("paste-open", page_id));
            ui.close();
        }
    });
}
