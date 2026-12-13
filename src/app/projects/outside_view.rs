//! « Regard extérieur » on a project's page: an AI's short opinion on the project, asked in the
//! background and shown in sections.

use super::*;

/// The review and the AI that wrote it, or why it failed: filled by the background thread.
type ReviewResult = Arc<std::sync::Mutex<Option<Result<(String, crate::sessions::Tool), String>>>>;

/// A review being written in the background.
pub struct ReviewJob {
    result: ReviewResult,
}

#[derive(Clone, Default)]
struct ReviewRequest {
    page_id: String,
    folder: String,
    prefer: Option<crate::sessions::Tool>,
}

fn review_key() -> egui::Id {
    egui::Id::unique("review-request")
}

impl NotesApp {
    /// Start the review a button asked for, and collect the finished ones.
    pub(in crate::app) fn review_tick(&mut self, ctx: &egui::Context) {
        if let Some(r) = ctx.data_mut(|d| d.remove_temp::<ReviewRequest>(review_key()))
            && !self.reviews.contains_key(&r.page_id)
        {
            let out: Arc<std::sync::Mutex<Option<_>>> = Arc::default();
            let (o2, c2) = (out.clone(), ctx.clone());
            let code = self.code_forced(&r.page_id);
            std::thread::spawn(move || {
                let res = crate::sync::ask_review(&r.folder, code, r.prefer);
                *o2.lock_or_recover() = Some(res);
                c2.request_repaint();
            });
            self.reviews
                .insert(r.page_id.clone(), ReviewJob { result: out });
        }
        let done: Vec<String> = self
            .reviews
            .iter()
            .filter(|(_, j)| j.result.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let Some(job) = self.reviews.remove(&id) else {
                continue;
            };
            let Some(res) = job.result.lock_or_recover().take() else {
                continue;
            };
            match res {
                Ok((text, tool)) => {
                    if let Some(pr) = self.ws.page_mut(&id).and_then(|p| p.project.as_mut()) {
                        pr.review = Some(crate::project::Review {
                            text: crate::richtext::clean(&text, 2500),
                            by: tool.label().to_string(),
                            at: crate::model::now_ms(),
                        });
                        pr.touch();
                    }
                    self.detect_changes();
                }
                Err(e) => self.fail(crate::trf!(
                    "Regard extérieur impossible : {e}",
                    "Outside view failed: {e}"
                )),
            }
        }
        if !self.reviews.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

/// "### Avis / ### Projets similaires / ### Suggestions": side by side when there is room
/// (each in a soft tile with its accent), one under the other otherwise.
fn review_sections(ui: &mut egui::Ui, text: &str, t: &Tone) {
    let mut parts: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if let Some(h) = line.trim().strip_prefix("### ") {
            parts.push((h.trim().to_string(), String::new()));
        } else if let Some(last) = parts.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        } else if !line.trim().is_empty() {
            parts.push((String::new(), format!("{line}\n")));
        }
    }
    let w = ui.available_width();
    let n = parts.len();
    let cols = if n >= 2 && w >= 860.0 {
        n.min(3)
    } else if n >= 2 && w >= 560.0 {
        2
    } else {
        1
    };
    if cols == 1 {
        crate::app::rich::markdown(ui, text, TEXT, t);
        return;
    }
    let accents = [crate::app::style::PINK, crate::app::style::PURPLE, GREEN];
    let gap = 12.0;
    // Tiles of a row share the tallest one's height (from the last frame); a row with
    // fewer tiles shares its width between them.
    for (ri, row) in parts.chunks(cols).enumerate() {
        let k = row.len() as f32;
        let cw = ((w - gap * (k - 1.0)) / k).floor();
        let key = egui::Id::unique(("review-row", ri, cols, (w as i32)));
        let tallest: f32 = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(0.0);
        let mut now = 0.0f32;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (ci, (title, body)) in row.iter().enumerate() {
                let accent = accents[(ri * cols + ci) % accents.len()];
                let r = egui::Frame::new()
                    .fill(accent.gamma_multiply(0.06))
                    .stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.25)))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(cw - 26.0);
                        ui.vertical(|ui| {
                            ui.set_width(cw - 26.0);
                            let top = ui.cursor().top();
                            if !title.is_empty() {
                                ui.label(
                                    RichText::new(title)
                                        .font(semibold(14.0))
                                        .color(accent.lerp_to_gamma(t.text, 0.4)),
                                );
                                ui.add_space(4.0);
                            }
                            crate::app::rich::markdown(ui, body.trim(), 13.5, t);
                            let used = ui.cursor().top() - top;
                            now = now.max(used);
                            if tallest > used {
                                ui.add_space(tallest - used);
                            }
                        });
                    });
                let _ = r;
            }
        });
        if (now - tallest).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(key, now));
            ui.ctx().request_repaint();
        }
        ui.add_space(gap);
    }
}

pub(super) fn review_card(ui: &mut egui::Ui, cx: &mut Cx) {
    let (page_id, t) = (cx.page_id, cx.t);
    let pr = &*cx.pr;
    let prefer = cx.live.first().map(|s| s.tool);
    let reviewing = cx.reviewing || cx.ai.filling(page_id);
    let code = pr.is_code();
    card(ui, t, 0.0, |ui| {
        let by = pr
            .review
            .as_ref()
            .map(|r| format!("{} · {}", r.by, relative_time(r.at)))
            .unwrap_or_default();
        card_title(ui, crate::tr!("Regard extérieur", "Outside view"), &by, t);
        let ask = |ui: &mut egui::Ui, label: &str| {
            let folder = pr.folder.trim().to_string();
            let ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
            let r = ui.add_enabled(ok, egui::Button::new(RichText::new(label).size(13.0)));
            let r = if ok {
                r.on_hover_text(crate::tr!("L'IA lit le projet sans rien modifier, regarde le web, puis répond en quelques lignes (1 à 3 min, sur votre abonnement).", "The AI reads the project without changing anything, looks at the web, then answers in a few lines (1 to 3 min, on your subscription)."))
            } else {
                r.on_disabled_hover_text(crate::tr!(
                    "Indiquez d'abord le dossier du projet",
                    "Set the project's folder first"
                ))
            };
            if r.clicked() {
                let req = ReviewRequest {
                    page_id: page_id.to_string(),
                    folder,
                    prefer,
                };
                ui.ctx().data_mut(|d| d.insert_temp(review_key(), req));
            }
        };
        if reviewing {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                let text = if code {
                    crate::tr!("L'IA lit le projet et cherche des projets similaires… (1 à 3 minutes)", "The AI reads the project and looks for similar projects… (1 to 3 minutes)")
                } else {
                    crate::tr!("L'IA parcourt les documents et cherche des ressources utiles… (1 à 3 minutes)", "The AI looks through the documents and for useful resources… (1 to 3 minutes)")
                };
                ui.label(RichText::new(text).color(t.secondary));
            });
        } else if let Some(r) = &pr.review {
            review_sections(ui, &r.text, t);
            ui.add_space(6.0);
            ask(ui, crate::tr!("Redemander un avis", "Ask again"));
        } else {
            ui.add(
                egui::Label::new(
                    RichText::new(if code {
                        crate::tr!("Demandez à l'IA branchée sur ce projet un avis court et sans complaisance, les projets similaires apparus récemment, et des idées pour la suite.", "Ask the AI plugged into this project for a short, frank opinion, the similar projects that appeared recently, and ideas for what's next.")
                    } else {
                        crate::tr!("Demandez à l'IA un avis court et sans complaisance sur ce projet, des ressources utiles (sites officiels, guides, modèles) et les prochaines actions.", "Ask the AI for a short, frank opinion on this project, useful resources (official sites, guides, templates) and the next actions.")
                    })
                        .color(t.secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ask(
                ui,
                crate::tr!("Demander un avis à l'IA", "Ask the AI for an opinion"),
            );
        }
    });
}
