//! « État des lieux » on a project's page: its text, folded or whole, and the decisions the AIs
//! noted under it.

use super::*;

pub(super) fn summary_card(ui: &mut egui::Ui, cx: &mut Cx, folded_h: f32, extra: f32) -> f32 {
    let (page_id, pr, t) = (cx.page_id, &*cx.pr, cx.t);
    // ---- State of play: folded to ~8 lines unless unfolded.
    card(ui, t, extra, |ui| {
        let written = !pr.summary_by.is_empty();
        let folded = folded::is_folded(ui.ctx(), page_id);
        let mut turned = false;
        let left = ui.cursor().left();
        section_title(ui, crate::tr!("État des lieux", "Current state"), t, |ui| {
            turned = fold_arrow(ui, left, page_id, folded, t);
            if cx.side {
                let name = crate::tr!("Actions de l'état des lieux", "Current state actions");
                panel::section_menu(ui, name, t, |ui| {
                    panel::block_items(ui, crate::model::LiveKind::Summary, &mut cx.side_ask);
                });
            }
            if written {
                // Who wrote it, on hover: « Claude Code », not the « claude-code » it signs with.
                crate::app::parts::age(ui, pr.summary_updated, t).on_hover_text(crate::trf!(
                    "Écrit par {}",
                    "Written by {}",
                    tool_label(&pr.summary_by)
                ));
            }
        });
        if turned {
            folded::set_folded(ui.ctx(), page_id, !folded);
            // Opened again, it is the short text that shows.
            let whole = egui::Id::unique(("summary-open", page_id));
            ui.ctx().data_mut(|d| d.insert_temp(whole, false));
            ui.ctx().request_repaint();
        }
        if folded {
            return;
        }
        if cx.ai.filling(page_id) {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "L'IA lit le projet et écrit l'état des lieux…",
                        "The AI is reading the project and writing its state…"
                    ))
                    .size(13.0)
                    .color(t.secondary),
                );
            });
            ui.add_space(4.0);
        }
        if pr.summary.trim().is_empty() {
            if !cx.ai.filling(page_id) {
                let none = crate::tr!("Pas encore écrit. « Remplir avec l'IA » est dans le menu « … » en haut.", "Not written yet. « Fill in with the AI » is in the « … » menu at the top.");
                ui.add(egui::Label::new(RichText::new(none).size(TEXT).color(t.secondary)).wrap());
            }
        } else {
            summary_text(ui, page_id, pr, folded_h, cx.ai.filling(page_id), t);
        }
        decisions_section(ui, page_id, &pr.decisions, t);
    })
}

/// The arrow after the title « État des lieux », in the room `ui` left at its right. The whole
/// title, from `left`, folds or opens the section; true when clicked.
fn fold_arrow(ui: &mut egui::Ui, left: f32, page_id: &str, folded: bool, t: &Tone) -> bool {
    let room = ui.max_rect();
    let arrow = egui::Rect::from_center_size(
        egui::pos2(room.left() + 6.0, room.center().y),
        egui::vec2(12.0, 12.0),
    );
    let hit = egui::Rect::from_x_y_ranges(
        left..=arrow.right() + 4.0,
        arrow.center().y - 12.0..=arrow.center().y + 12.0,
    );
    let id = ui.scope_id().with(("summary-fold", page_id));
    let r = ui
        .interact(hit, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| {
        let name = if folded {
            crate::tr!("Déplier l'état des lieux", "Unfold the current state")
        } else {
            crate::tr!("Replier l'état des lieux", "Fold the current state")
        };
        egui::WidgetInfo::labeled(egui::Role::Button, true, name)
    });
    let icon = if folded {
        icons::Icon::ChevronRight
    } else {
        icons::Icon::ChevronDown
    };
    let lit = r.hovered() || r.has_focus();
    icons::paint(ui.painter(), arrow, icon, if lit { t.text } else { t.tertiary });
    r.clicked()
}

/// The decisions noted by the AIs (`add_decision`), under the state of play: a folded
/// line « Décisions (n) » that unfolds to the list, newest first, read only.
fn decisions_section(ui: &mut egui::Ui, page_id: &str, all: &[crate::project::Decision], t: &Tone) {
    if all.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let key = ("decisions-open", page_id);
    let open = flag(ui, key);
    let label = format!(
        "{} ({}) {}",
        crate::tr!("Décisions", "Decisions"),
        all.len(),
        if open { "▴" } else { "▾" }
    );
    if link(ui, &label) {
        toggle_flag(ui, key);
    }
    if !open {
        return;
    }
    ui.add_space(4.0);
    let mut sorted: Vec<&crate::project::Decision> = all.iter().collect();
    sorted.sort_by(|a, b| b.at.cmp(&a.at));
    let w = 760.0f32.min(ui.available_width());
    for (i, d) in sorted.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(8.0);
        }
        ui.scope(|ui| {
            ui.set_max_width(w);
            let meta = [crate::auto::local_day(d.at), d.author.clone(), d.ai.clone()]
                .into_iter()
                .filter(|x| !x.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            ui.label(RichText::new(meta).size(12.5).color(t.tertiary));
            crate::app::rich::markdown(ui, d.text.trim(), TEXT, t);
        });
    }
}

/// The state of play's text, folded to `folded_h` unless unfolded.
fn summary_text(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &Project,
    folded_h: f32,
    filling: bool,
    t: &Tone,
) {
    {
        // Above the text, so it shows while the card is folded.
        if !filling
            && let Some(note) = pr.stale_summary_note()
        {
            // An orange dot says it; the sentence itself stays quiet.
            crate::app::spaces_ui::dot_line(ui, &note, t.secondary);
            ui.add_space(6.0);
        }
        let key = ("summary-open", page_id);
        let open = flag(ui, key);
        // Written with the sections Fait / En cours / Bloquants: the first item of each, the
        // whole text once clicked.
        if let Some(d) = crate::project::summary_digest(&pr.summary) {
            let turn = if open {
                ui.scope(|ui| {
                    ui.set_max_width(760.0f32.min(ui.available_width()));
                    crate::app::rich::markdown(ui, &pr.summary, TEXT, t);
                });
                ui.add_space(2.0);
                link(ui, crate::tr!("Réduire ▴", "Show less ▴"))
            } else {
                digest_lines(ui, &d, t)
            };
            if turn {
                toggle_flag(ui, key);
            }
            return;
        }
        // Drawn in a clipped child, not a scroll area: the mouse wheel keeps scrolling
        // the page, wherever the pointer is.
        let w = ui.available_width();
        let top = ui.cursor().min;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(top, egui::vec2(w, f32::INFINITY)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if !open {
            child.set_clip_rect(
                egui::Rect::from_min_size(top, egui::vec2(w, folded_h)).intersect(ui.clip_rect()),
            );
        }
        child.set_max_width(760.0f32.min(w));
        crate::app::rich::markdown(&mut child, &pr.summary, TEXT, t);
        let content_h = child.min_rect().height();
        let overflows = content_h > folded_h + 4.0;
        let shown = if open || !overflows {
            content_h
        } else {
            folded_h
        };
        let shown_rect = egui::Rect::from_min_size(top, egui::vec2(w, shown));
        ui.allocate_rect(shown_rect, egui::Sense::hover());
        // Folded, the lines past the fold can't be selected: a mouse selection begun in the
        // text that reaches the fold unfolds the card, so it can go on to the last line.
        if overflows && !open {
            let reach = ui.input(|i| {
                (
                    i.pointer.primary_down(),
                    i.pointer.press_origin(),
                    i.pointer.interact_pos(),
                )
            });
            if selection_reaches_fold(reach.0, reach.1, reach.2, shown_rect) {
                toggle_flag(ui, key);
                ui.ctx().request_repaint();
            }
        }
        if overflows && !open {
            // Fade the last lines into the card.
            let fade = egui::Rect::from_min_max(
                egui::pos2(shown_rect.left(), shown_rect.bottom() - 48.0),
                shown_rect.max,
            );
            let mut mesh = egui::Mesh::default();
            let clear = t.card.gamma_multiply(0.0);
            mesh.colored_vertex(fade.left_top(), clear);
            mesh.colored_vertex(fade.right_top(), clear);
            mesh.colored_vertex(fade.right_bottom(), t.card);
            mesh.colored_vertex(fade.left_bottom(), t.card);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
        if overflows
            && link(
                ui,
                if open {
                    crate::tr!("Réduire ▴", "Collapse ▴")
                } else {
                    crate::tr!("Afficher tout ▾", "Show all ▾")
                },
            )
        {
            toggle_flag(ui, key);
        }
    }
}

/// A drag (button `down`, begun at `origin`) in a folded text shown in `shown`, whose pointer
/// is now at `pos`, near or past the fold.
fn selection_reaches_fold(
    down: bool,
    origin: Option<egui::Pos2>,
    pos: Option<egui::Pos2>,
    shown: egui::Rect,
) -> bool {
    down && origin.is_some_and(|p| shown.contains(p))
        && pos.is_some_and(|p| p.y > shown.bottom() - 12.0)
}

#[test]
fn a_selection_reaching_the_fold_unfolds_the_state_of_play() {
    let shown = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
    let (inside, near, past) = (
        egui::pos2(20.0, 10.0),
        egui::pos2(30.0, 195.0),
        egui::pos2(30.0, 260.0),
    );
    assert!(selection_reaches_fold(
        true,
        Some(inside),
        Some(near),
        shown
    ));
    assert!(selection_reaches_fold(
        true,
        Some(inside),
        Some(past),
        shown
    ));
    // Still in the visible lines, button up, or a drag begun elsewhere: stays folded.
    assert!(!selection_reaches_fold(
        true,
        Some(inside),
        Some(egui::pos2(30.0, 100.0)),
        shown
    ));
    assert!(!selection_reaches_fold(
        false,
        Some(inside),
        Some(past),
        shown
    ));
    assert!(!selection_reaches_fold(
        true,
        Some(egui::pos2(30.0, 300.0)),
        Some(past),
        shown
    ));
}
