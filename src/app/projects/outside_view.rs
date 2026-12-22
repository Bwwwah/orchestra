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

/// "### Points forts / ### Points faibles / ### À faire en premier" (older reviews: "### Avis /
/// ### Projets similaires / ### Suggestions", shown as written): side by side when there is room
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

/// The project's folder is there: an AI can read it.
fn folder_ok(folder: &str) -> bool {
    !folder.is_empty() && crate::project::normalize_folder(folder).is_dir()
}

/// The button asking for a review, `r` (enabled when `ok`): what it does on hover, and the
/// request when clicked.
fn asked_review(
    ui: &mut egui::Ui,
    r: egui::Response,
    ok: bool,
    page_id: &str,
    folder: String,
    prefer: Option<crate::sessions::Tool>,
) {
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
}

/// A review's sections: (heading, body), in its order. Text before any heading goes in a
/// section without a heading.
fn sections(text: &str) -> Vec<(String, String)> {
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
    parts
}

/// Whether a section says what to do next (« Suggestions », « À faire en premier »).
fn is_todo(heading: &str) -> bool {
    let h = heading.trim().to_lowercase();
    ["suggestion", "à faire", "a faire", "do first", "next", "prochaines"]
        .iter()
        .any(|k| h.contains(k))
}

/// The bullets of the section saying what to do next, as step titles (without their
/// Markdown); none when the review has no such section.
fn todo_items(text: &str) -> Vec<String> {
    let Some((_, body)) = sections(text).into_iter().find(|(h, _)| is_todo(h)) else {
        return vec![];
    };
    body.lines()
        .filter_map(|l| {
            let l = l.trim();
            let item = l
                .strip_prefix("- ")
                .or_else(|| l.strip_prefix("* "))
                .or_else(|| {
                    let digits = l.find(|c: char| !c.is_ascii_digit())?;
                    (digits > 0).then(|| l[digits..].strip_prefix(". "))?
                })?;
            let item = crate::richtext::one_line(&item.replace("**", "").replace('`', ""), 200);
            (!item.trim().is_empty()).then(|| item.trim().to_string())
        })
        .collect()
}

/// The items of `todo` that no step of the project already has as its title.
fn new_steps(todo: &[String], steps: &[crate::project::Step]) -> Vec<String> {
    todo.iter()
        .filter(|t| {
            let title = crate::richtext::step_title(t, crate::project::STEP_MAX);
            !steps.iter().any(|s| s.title == title)
        })
        .cloned()
        .collect()
}

/// The « Regard extérieur » tab of the new interface: who wrote the review and when, the
/// way to ask for one again, then a card per section of the review (« Suggestions » being
/// « À faire en premier », with « Transformer en étapes » adding each of its points as a
/// step). The same review and request as `review_card`.
pub(super) fn review_tab(ui: &mut egui::Ui, cx: &mut Cx) {
    use crate::app::parts::kit;
    use crate::app::style::{palette, typo};
    let page_id = cx.page_id;
    let prefer = cx.live.first().map(|s| s.tool);
    let reviewing = cx.reviewing || cx.ai.filling(page_id);
    let code = cx.pr.is_code();
    let folder = cx.pr.folder.trim().to_string();
    let ok = folder_ok(&folder);
    let review = cx.pr.review.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let by = review
            .as_ref()
            .map(|r| crate::trf!("Par {} · {}", "By {} · {}", r.by, relative_time(r.at)));
        ui.label(
            RichText::new(by.unwrap_or_else(|| {
                crate::tr!("Pas encore d'avis", "No opinion yet").to_string()
            }))
            .font(typo::text(typo::CAPTION))
            .color(palette::TEXT_FAINT),
        );
        if !reviewing {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if review.is_some() {
                    crate::tr!("Redemander un avis", "Ask again")
                } else {
                    crate::tr!("Demander un avis à l'IA", "Ask the AI for an opinion")
                };
                let r = ui
                    .add_enabled_ui(ok, |ui| kit::button(ui, label, review.is_none()))
                    .inner;
                asked_review(ui, r, ok, page_id, folder.clone(), prefer);
            });
        }
    });
    ui.add_space(16.0);
    if reviewing {
        kit::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                let text = if code {
                    crate::tr!("L'IA lit le projet et cherche des projets similaires… (1 à 3 minutes)", "The AI reads the project and looks for similar projects… (1 to 3 minutes)")
                } else {
                    crate::tr!("L'IA parcourt les documents et cherche des ressources utiles… (1 à 3 minutes)", "The AI looks through the documents and for useful resources… (1 to 3 minutes)")
                };
                ui.label(
                    RichText::new(text)
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT_SECOND),
                );
            });
        });
        return;
    }
    let Some(review) = review else {
        kit::card(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(if code {
                        crate::tr!("Demandez à l'IA branchée sur ce projet un avis court et sans complaisance, les projets similaires apparus récemment, et des idées pour la suite.", "Ask the AI plugged into this project for a short, frank opinion, the similar projects that appeared recently, and ideas for what's next.")
                    } else {
                        crate::tr!("Demandez à l'IA un avis court et sans complaisance sur ce projet, des ressources utiles (sites officiels, guides, modèles) et les prochaines actions.", "Ask the AI for a short, frank opinion on this project, useful resources (official sites, guides, templates) and the next actions.")
                    })
                    .font(typo::text(typo::TEXT))
                    .color(palette::TEXT_SECOND),
                )
                .wrap(),
            );
        });
        return;
    };
    let parts = sections(&review.text);
    let todo = new_steps(&todo_items(&review.text), &cx.pr.steps);
    let can_add = !cx.pr.read_only && !todo.is_empty();
    let mut add = false;
    let w = ui.available_width();
    let cols = if parts.len() >= 3 && w >= 860.0 {
        3
    } else if parts.len() >= 2 && w >= 560.0 {
        2
    } else {
        1
    };
    let gap = 16.0;
    let cw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let key = egui::Id::unique(("review-tab-rows", page_id));
    let tallest: Vec<f32> = ui.ctx().data(|d| d.get_temp(key)).unwrap_or_default();
    let mut now: Vec<f32> = vec![];
    for (ri, row) in parts.chunks(cols).enumerate() {
        let min_h = tallest.get(ri).copied().unwrap_or(0.0);
        let mut row_h = 0.0f32;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (title, body) in row {
                let todo_part = is_todo(title);
                let r = ui.vertical(|ui| {
                    ui.set_width(cw);
                    kit::card(ui, |ui| {
                        ui.set_min_height((min_h - 2.0 * kit::CARD_PAD as f32 - 2.0).max(0.0));
                        ui.spacing_mut().item_spacing.y = 8.0;
                        if !title.is_empty() {
                            let shown = if todo_part {
                                crate::tr!("À faire en premier", "Do first").to_string()
                            } else {
                                title.clone()
                            };
                            ui.label(
                                RichText::new(shown)
                                    .font(typo::title(typo::CARD_TITLE))
                                    .color(palette::TEXT),
                            );
                        }
                        crate::app::rich::markdown(ui, body.trim(), typo::TEXT, cx.t);
                        if todo_part && can_add {
                            ui.add_space(4.0);
                            let n = todo.len();
                            let s = crate::i18n::plural(n);
                            if kit::button(
                                ui,
                                crate::tr!("Transformer en étapes", "Turn into steps"),
                                true,
                            )
                            .on_hover_text(crate::trf!(
                                "Ajoute {n} étape{s} au projet, une par point qui n'en est pas déjà une",
                                "Adds {n} step{s} to the project, one per point not already a step"
                            ))
                            .clicked()
                            {
                                add = true;
                            }
                        }
                    })
                });
                row_h = row_h.max(r.response.rect.height());
            }
        });
        now.push(row_h);
        ui.add_space(gap);
    }
    if now != tallest {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
        ui.ctx().request_repaint();
    }
    if add {
        for title in &todo {
            cx.pr.add_step(title, crate::project::SOURCE_ACCEPTED);
        }
        let n = todo.len();
        let s = crate::i18n::plural(n);
        cx.msg = Some(super::super::notices::Notice::Ack(crate::trf!(
            "{n} étape{s} ajoutée{s}",
            "{n} step{s} added"
        )));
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
            let ok = folder_ok(&folder);
            let r = ui.add_enabled(ok, egui::Button::new(RichText::new(label).size(13.0)));
            asked_review(ui, r, ok, page_id, folder, prefer);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The points to do come from the « Suggestions » section (or « À faire en premier »),
    /// as bullets or numbered, without their Markdown.
    #[test]
    fn the_points_to_do_are_the_suggestions_bullets() {
        let text = "### Avis\n- Solide\n### Suggestions\n- Un\n* **Deux**\n3. `Trois`\nfin\n";
        assert_eq!(todo_items(text), ["Un", "Deux", "Trois"]);
        assert_eq!(todo_items("### À faire en premier\n- A\n"), ["A"]);
        assert!(todo_items("### Avis\n- Solide\n").is_empty());
        // The three sections asked for now (`sync::review_prompt`), in both languages.
        for text in [
            "### Points forts\n- Solide\n### Points faibles\n- Lent\n### À faire en premier\n- A\n- B\n",
            "### Strengths\n- Solid\n### Weaknesses\n- Slow\n### Do first\n- A\n- B\n",
        ] {
            assert_eq!(todo_items(text), ["A", "B"]);
        }
    }
}
