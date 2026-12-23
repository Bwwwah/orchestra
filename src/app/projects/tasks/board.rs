//! The tasks as a kanban: a column per state, a card per task. A card is dragged to another
//! column or another place in its own; its « … » does the same without dragging. The details
//! of the task picked open over the right of the page, so that the columns keep their width.

use super::*;

/// The tasks' room on a page that shows them as a kanban: past this, the cards would be
/// wider than their titles need.
pub(in crate::app) const BOARD_MAX: f32 = 1180.0;
/// A column no narrower than this: the board then scrolls sideways.
const COL_MIN: f32 = 210.0;
const COL_GAP: f32 = 12.0;
const COL_PAD: f32 = 8.0;
const CARD_GAP: f32 = 8.0;
/// How many cards a column shows at first.
const OPEN_SHOWN: usize = 12;
const DONE_SHOWN: usize = 5;
/// The details, over the right of the page.
const PEEK_W: f32 = 400.0;

/// Whether `page_id`'s tasks are shown as a kanban (the person's choice on this computer;
/// a kanban unless they chose the list).
pub(in crate::app) fn as_board(ctx: &egui::Context, page_id: &str) -> bool {
    !folded::is_set(ctx, folded::Kept::TaskList, page_id)
}

/// The filters that make sense here: the columns already say the state.
pub(super) fn board_filter(f: Filter) -> Filter {
    match f {
        Filter::Blocked | Filter::Mine => f,
        _ => Filter::default(),
    }
}

fn keeps(f: Filter, s: &Step, me: &str) -> bool {
    match f {
        Filter::Blocked => !s.blocked.is_empty(),
        Filter::Mine => !me.is_empty() && s.assignee == me,
        _ => true,
    }
}

/// The tasks of column `st`, in the project's order; the finished ones, latest first.
fn column(steps: &[Step], st: StepStatus, shown: impl Fn(&Step) -> bool) -> Vec<String> {
    let mut list: Vec<&Step> = steps
        .iter()
        .filter(|s| s.status == st && shown(s))
        .collect();
    if st == StepStatus::Done {
        list.sort_by_key(|s| std::cmp::Reverse(s.updated));
    }
    list.into_iter().map(|s| s.id.clone()).collect()
}

/// What dropping `id` in column `to` before `before` (None: at its end) changes; None when
/// it is already there. The finished tasks have no order of their own.
pub(super) fn dropped(
    id: &str,
    from: StepStatus,
    to: StepStatus,
    ids: &[String],
    before: Option<&str>,
) -> Option<Change> {
    if from == to {
        let next = ids
            .iter()
            .position(|x| x == id)
            .and_then(|i| ids.get(i + 1))
            .map(String::as_str);
        if to == StepStatus::Done || before == Some(id) || before == next {
            return None;
        }
    }
    let before = before.filter(|_| to != StepStatus::Done);
    Some(Change::Place(
        id.to_string(),
        to,
        before.map(str::to_string),
    ))
}

/// The card being dragged: its task, its state, and where it was taken.
#[derive(Clone)]
struct Held {
    id: String,
    from: StepStatus,
    grab: egui::Vec2,
    width: f32,
}

/// « Kanban » and « Liste », beside the title. Some(true) when the kanban is asked for.
pub(super) fn view_switch(ui: &mut egui::Ui, board: bool, t: &Tone) -> Option<bool> {
    let words = ui.available_width() > 330.0;
    let mut asked = None;
    ui.spacing_mut().item_spacing.x = 2.0;
    for (to_board, icon, name) in [
        (true, icons::Icon::Board, crate::tr!("Kanban", "Kanban")),
        (false, icons::Icon::BulletList, crate::tr!("Liste", "List")),
    ] {
        let on = to_board == board;
        let color = if on { t.text } else { t.secondary };
        let font = FontId::proportional(crate::app::style::SMALL);
        let g = ui.painter().layout_no_wrap(name.to_string(), font, color);
        let w = if words { 30.0 + g.size().x + 8.0 } else { 28.0 };
        let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
        let p = ui.painter();
        if on {
            p.rect_filled(r, 6.0, t.selected);
        } else if resp.hovered() {
            p.rect_filled(r, 6.0, t.hover);
        }
        focus_ring(ui, &resp, r, 6.0);
        let at = egui::pos2(r.left() + 14.0, r.center().y);
        icons::paint(
            p,
            egui::Rect::from_center_size(at, egui::vec2(15.0, 15.0)),
            icon,
            color,
        );
        if words {
            p.galley(
                egui::pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0),
                g,
                color,
            );
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = if words {
            resp
        } else {
            resp.on_hover_text(name)
        };
        if resp.clicked() && !on {
            asked = Some(to_board);
        }
    }
    asked
}

fn focus_ring(ui: &egui::Ui, resp: &egui::Response, r: egui::Rect, radius: f32) {
    if resp.has_focus() {
        let s = egui::Stroke::new(1.5, BLUE);
        ui.painter()
            .rect_stroke(r, radius, s, egui::StrokeKind::Inside);
    }
}

/// The board: the three columns, side by side.
#[allow(clippy::too_many_arguments)]
pub(super) fn task_board(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    pr: &mut Project,
    new_step: &mut String,
    folder: &str,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) {
    let w = ((ui.available_width() - 2.0 * COL_GAP) / 3.0).max(COL_MIN);
    let mut draw = |ui: &mut egui::Ui| columns(ui, w, c, v, pr, new_step, folder, actions, changes);
    if w > COL_MIN {
        draw(ui);
    } else {
        egui::ScrollArea::horizontal()
            .id_salt(("task-board", c.page_id))
            .show(ui, draw);
    }
}

#[allow(clippy::too_many_arguments)]
fn columns(
    ui: &mut egui::Ui,
    w: f32,
    c: &Ctx,
    v: &mut View,
    pr: &mut Project,
    new_step: &mut String,
    folder: &str,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) {
    let t = c.t;
    let query = v.query.trim().to_string();
    let filter = board_filter(v.filter);
    let filtered = filter != Filter::default() || !query.is_empty();
    let drag_key = egui::Id::unique(("card-drag", c.page_id));
    let mut held: Option<Held> = ui.ctx().data(|d| d.get_temp(drag_key));
    // A card gone, or moved by an AI while it was held: let go.
    if held.as_ref().is_some_and(|h| {
        !pr.steps.iter().any(|s| s.id == h.id && s.status == h.from)
            || ui.input(|i| i.key_pressed(Key::Escape))
    }) {
        held = None;
    }
    let mut cols: Vec<Column> = vec![];
    let row = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = COL_GAP;
        for st in StepStatus::ALL {
            let ids = column(&pr.steps, st, |s| {
                keeps(filter, s, c.me) && (query.is_empty() || matches_search(s, &query))
            });
            let ground = ui.painter().add(egui::Shape::Noop);
            let mut cards = vec![];
            let r = ui.allocate_ui_with_layout(
                egui::vec2(w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new().inner_margin(COL_PAD).show(ui, |ui| {
                        ui.set_width(w - 2.0 * COL_PAD);
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                        column_head(ui, st, ids.len(), t);
                        let all_key = (all_key(st), c.page_id);
                        let cap = if st == StepStatus::Done {
                            DONE_SHOWN
                        } else {
                            OPEN_SHOWN
                        };
                        let all = flag(ui, all_key);
                        let seen = if all { ids.len() } else { ids.len().min(cap) };
                        for id in &ids[..seen] {
                            let Some(s) = pr.steps.iter().find(|s| s.id == *id) else {
                                continue;
                            };
                            let mine = held.as_ref().is_some_and(|h| h.id == *id);
                            let resp = card(ui, c, v, pr, s, &ids, mine, folder, actions, changes);
                            if resp.drag_started()
                                && let Some(at) = ui.input(|i| i.pointer.press_origin())
                            {
                                held = Some(Held {
                                    id: id.clone(),
                                    from: st,
                                    grab: at - resp.rect.min,
                                    width: resp.rect.width(),
                                });
                            }
                            cards.push((id.clone(), resp.rect));
                            ui.add_space(CARD_GAP);
                        }
                        if ids.is_empty() {
                            empty_column(ui, st, filtered, pr.steps.is_empty(), t);
                        }
                        if ids.len() > cap {
                            let text = if all {
                                crate::tr!("Voir moins", "See less").to_string()
                            } else if ids.len() - cap == 1 {
                                crate::tr!("Voir 1 autre", "See 1 more").to_string()
                            } else {
                                crate::trf!("Voir les {} autres", "See {} more", ids.len() - cap)
                            };
                            // Lined up with the cards' text.
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                if quiet_link(ui, &text, t).clicked() {
                                    toggle_flag(ui, all_key);
                                }
                            });
                            ui.add_space(4.0);
                        }
                        if st == StepStatus::Done {
                            if seen == ids.len() && all {
                                clear_done(ui, c.page_id, pr, c.ro, t);
                            }
                        } else if !c.ro {
                            new_card(ui, c.page_id, pr, new_step, st, t);
                        }
                    });
                },
            );
            cols.push(Column {
                st,
                ground,
                rect: r.response.rect,
                ids,
                cards,
            });
        }
    });
    // Every column as tall as the tallest: a card is dropped anywhere in it.
    let bottom = row.response.rect.bottom();
    for col in &mut cols {
        col.rect.max.y = bottom;
    }
    let over = held.as_ref().and_then(|h| drag(ui, h, &cols, pr, t));
    let fill = column_fill(ui.visuals().dark_mode, t);
    for (i, col) in cols.iter().enumerate() {
        let p = ui.painter();
        p.set(
            col.ground,
            egui::epaint::RectShape::filled(col.rect, 12.0, fill),
        );
        if over.as_ref().is_some_and(|o| o.0 == i) {
            let s = egui::Stroke::new(1.5, BLUE.gamma_multiply(0.7));
            p.rect_stroke(col.rect, 12.0, s, egui::StrokeKind::Inside);
        }
    }
    if let Some(h) = &held {
        if ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down()) {
            if let Some((i, before)) = over {
                let col = &cols[i];
                changes.extend(dropped(&h.id, h.from, col.st, &col.ids, before.as_deref()));
            }
            held = None;
        }
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| match held {
        Some(h) => {
            d.insert_temp(drag_key, h);
        }
        None => d.remove::<Held>(drag_key),
    });
}

/// A column as drawn: its tasks, and the cards seen with where they are.
struct Column {
    st: StepStatus,
    ground: egui::layers::ShapeIdx,
    rect: egui::Rect,
    ids: Vec<String>,
    cards: Vec<(String, egui::Rect)>,
}

/// While `h` is dragged: the card under the pointer and a line where it would land.
/// Returns the column, and the task it would come before.
fn drag(
    ui: &egui::Ui,
    h: &Held,
    cols: &[Column],
    pr: &Project,
    t: &Tone,
) -> Option<(usize, Option<String>)> {
    let pos = ui.ctx().pointer_latest_pos()?;
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if let Some(s) = pr.steps.iter().find(|s| s.id == h.id) {
        egui::Area::new(egui::Id::unique("card-held"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .constrain(false)
            .fixed_pos(pos - h.grab)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(card_fill(ui.visuals().dark_mode, t))
                    .stroke(egui::Stroke::new(1.0, t.tertiary))
                    .corner_radius(10.0)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_black_alpha(48),
                    })
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(h.width - 24.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        card_text(ui, s, t);
                    });
            });
    }
    let i = cols.iter().position(|col| {
        col.rect
            .expand2(egui::vec2(COL_GAP / 2.0, 40.0))
            .contains(pos)
    })?;
    let col = &cols[i];
    if col.st == StepStatus::Done {
        return Some((i, None));
    }
    let target = col.cards.iter().position(|(_, r)| pos.y < r.center().y);
    // After the last card seen: before the first one left out, if any.
    let before = col.ids.get(target.unwrap_or(col.cards.len())).cloned();
    let y = match (target, col.cards.last()) {
        (Some(k), _) => Some(col.cards[k].1.top() - CARD_GAP / 2.0),
        (None, Some(last)) => Some(last.1.bottom() + CARD_GAP / 2.0),
        (None, None) => None,
    };
    if let Some(y) = y {
        let x = col.rect.x_range().shrink(COL_PAD);
        ui.painter().hline(x, y, egui::Stroke::new(2.0, BLUE));
    }
    Some((i, before))
}

fn all_key(st: StepStatus) -> &'static str {
    match st {
        StepStatus::Todo => "board-all-todo",
        StepStatus::Doing => "board-all-doing",
        StepStatus::Done => "board-all-done",
    }
}

/// The columns stand a shade off the page, the cards a shade off the columns.
fn column_fill(dark: bool, t: &Tone) -> Color32 {
    if dark {
        t.card
    } else {
        t.card.lerp_to_gamma(t.fill, 0.7)
    }
}

fn card_fill(dark: bool, t: &Tone) -> Color32 {
    if dark {
        t.card.lerp_to_gamma(t.fill, 0.55)
    } else {
        t.card
    }
}

/// The state's dot, its name and how many tasks it holds.
fn column_head(ui: &mut egui::Ui, st: StepStatus, n: usize, t: &Tone) {
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 24.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(r.center(), 4.0, step_color(st, t));
        ui.label(RichText::new(st.label()).font(semibold(13.5)).color(t.text));
        ui.label(
            RichText::new(n.to_string())
                .size(crate::app::style::SMALL)
                .color(t.secondary),
        );
    });
    ui.add_space(6.0);
}

/// What an empty column is for.
fn empty_column(ui: &mut egui::Ui, st: StepStatus, filtered: bool, no_task: bool, t: &Tone) {
    let text = match st {
        _ if filtered => crate::tr!("Aucune tâche avec ce filtre.", "No task with this filter."),
        StepStatus::Todo if no_task => crate::tr!(
            "Ajoutez une première tâche, ou demandez-en à l'IA.",
            "Add a first task, or ask the AI for some."
        ),
        StepStatus::Todo => crate::tr!("Plus rien à faire.", "Nothing left to do."),
        StepStatus::Doing => crate::tr!(
            "Rien en cours. Glissez une carte ici.",
            "Nothing in progress. Drag a card here."
        ),
        StepStatus::Done => crate::tr!(
            "Les tâches terminées arrivent ici.",
            "Finished tasks land here."
        ),
    };
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(4, 6))
        .show(ui, |ui| {
            let text = RichText::new(text).size(13.0).color(t.secondary);
            ui.add(egui::Label::new(text).wrap());
        });
}

/// « + Nouvelle tâche » at the end of a column, where the task lands; then its field.
fn new_card(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &mut Project,
    new_step: &mut String,
    st: StepStatus,
    t: &Tone,
) {
    let col_key = egui::Id::unique(("adding-in", page_id));
    let adding = flag(ui, ("adding-step", page_id));
    // Opened from elsewhere (the title's « + »): in the first column.
    let to: StepStatus = ui.ctx().data(|d| d.get_temp(col_key)).unwrap_or_default();
    if adding && to == st || st == StepStatus::Todo && steps_focus_age(ui.ctx(), page_id).is_some()
    {
        add_row(ui, page_id, pr, new_step, st, t);
        // Closed: the next one opened from elsewhere goes to the first column again.
        if !flag(ui, ("adding-step", page_id)) {
            ui.ctx().data_mut(|d| d.remove::<StepStatus>(col_key));
        }
        return;
    }
    let name = crate::tr!("Nouvelle tâche", "New task");
    let (r, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 8.0, t.hover);
    }
    focus_ring(ui, &resp, r, 8.0);
    let at = egui::pos2(r.left() + 12.0, r.center().y);
    let icon = egui::Rect::from_center_size(at, egui::vec2(15.0, 15.0));
    icons::paint(ui.painter(), icon, icons::Icon::Plus, t.secondary);
    ui.painter().text(
        egui::pos2(r.left() + 26.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.0),
        t.secondary,
    );
    let said = format!("{name} · {}", st.label());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    if resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(col_key, st));
        if !adding {
            toggle_flag(ui, ("adding-step", page_id));
        }
    }
}

/// The theme, then the title on four lines at most. True when the title is cut.
fn card_text(ui: &mut egui::Ui, s: &Step, t: &Tone) -> bool {
    let (theme, title) = split_theme(&s.title);
    // The « … » stands at the end of the first line.
    let first = ui.available_width() - 22.0;
    if let Some(theme) = theme {
        let mut job = egui::text::LayoutJob::simple_singleline(
            theme.to_string(),
            FontId::proportional(12.0),
            t.secondary,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(first);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let (r, _) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
        ui.painter().galley(r.min, g, t.secondary);
        ui.add_space(3.0);
    }
    let color = if s.status == StepStatus::Done {
        t.secondary
    } else {
        t.text
    };
    let faces = faces::Faces::of(ui.ctx());
    let mut job = super::super::super::rich::inline_job(title, TEXT, color, false, faces);
    job.wrap.max_width = if theme.is_some() {
        ui.available_width()
    } else {
        first
    };
    job.wrap.max_rows = 4;
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let cut = g.elided;
    let (r, _) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
    ui.painter().galley(r.min, g, color);
    cut
}

/// A task's card. The whole of it is dragged, and a click opens its details.
#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    pr: &Project,
    s: &Step,
    ids: &[String],
    held: bool,
    folder: &str,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) -> egui::Response {
    let t = c.t;
    let picked = v.selected.as_deref() == Some(s.id.as_str());
    let sense = if c.ro {
        egui::Sense::click()
    } else {
        egui::Sense::click_and_drag()
    };
    let builder = egui::UiBuilder::new()
        .id_salt(("task-card", &s.id))
        .sense(sense);
    let mut cut = false;
    let drawn = ui.scope_builder(builder, |ui| {
        if held {
            ui.multiply_opacity(0.35);
        }
        let resp = ui.response();
        let ground = ui.painter().add(egui::Shape::Noop);
        let frame = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                cut = card_text(ui, s, t);
                card_state(ui, c, s, actions);
                card_tags(ui, c, pr, s, folder, actions);
            });
        let r = frame.response.rect;
        let a = ui.ctx().animate_bool_with_time(
            resp.id.with("hot"),
            resp.contains_pointer() && !held,
            0.15,
        );
        let edge = if picked || resp.has_focus() {
            egui::Stroke::new(1.5, BLUE)
        } else {
            egui::Stroke::new(1.0, t.border.lerp_to_gamma(t.tertiary, 0.7 * a))
        };
        let fill = card_fill(ui.visuals().dark_mode, t);
        let shape = egui::epaint::RectShape::new(r, 10.0, fill, edge, egui::StrokeKind::Inside);
        ui.painter().set(ground, shape);
        card_more(ui, c, v, s, ids, folder, r, a, actions, changes);
    });
    let resp = drawn.response;
    resp.widget_info(|| {
        let title = split_theme(&s.title).1;
        egui::WidgetInfo::selected(egui::Role::Button, true, picked, title)
    });
    if resp.clicked() {
        v.selected = (!picked).then(|| s.id.clone());
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !c.ro {
        card_popup(egui::Popup::context_menu(&resp), c, v, s, ids, folder, actions, changes);
    }
    if cut && !held {
        return resp.on_hover_text(split_theme(&s.title).1);
    }
    resp
}

/// Why it is blocked, and the sessions at work on it.
fn card_state(ui: &mut egui::Ui, c: &Ctx, s: &Step, actions: &mut Vec<Action>) {
    if s.status != StepStatus::Done && !s.blocked.is_empty() {
        ui.add_space(6.0);
        let font = FontId::proportional(crate::app::style::SMALL);
        let mut job = egui::text::LayoutJob::default();
        let word = egui::TextFormat::simple(semibold(crate::app::style::SMALL), ORANGE);
        job.append(crate::tr!("Bloquée", "Blocked"), 0.0, word);
        let why = egui::TextFormat::simple(font, c.t.secondary);
        job.append(&format!(" · {}", s.blocked.replace('\n', " ")), 0.0, why);
        job.wrap.max_width = ui.available_width();
        job.wrap.max_rows = 2;
        ui.add(egui::Label::new(job).selectable(false))
            .on_hover_text(&s.blocked);
    }
    if let Some(b) = s.sent_back.as_ref().filter(|_| s.status != StepStatus::Done) {
        ui.add_space(6.0);
        let font = FontId::proportional(crate::app::style::SMALL);
        let mut job = egui::text::LayoutJob::default();
        let word = egui::TextFormat::simple(semibold(crate::app::style::SMALL), RED);
        job.append(crate::tr!("Renvoyée", "Sent back"), 0.0, word);
        let why = egui::TextFormat::simple(font, c.t.secondary);
        job.append(&format!(" · {}", b.reason), 0.0, why);
        job.wrap.max_width = ui.available_width();
        job.wrap.max_rows = 2;
        ui.add(egui::Label::new(job).selectable(false))
            .on_hover_text(&b.reason);
    }
    for live in c.sessions.iter().filter(|x| x.step == s.id) {
        ui.add_space(4.0);
        if step_session_line(ui, live, 0.0, c.t) {
            actions.push(Action::WatchRun(live.run.clone()));
        }
    }
}

/// The card's last line: branch, priority, day, AI and person, then « Lancer ».
fn card_tags(
    ui: &mut egui::Ui,
    c: &Ctx,
    pr: &Project,
    s: &Step,
    folder: &str,
    actions: &mut Vec<Action>,
) {
    let mut tags = row_tag_list(s, c);
    // Said above, with why.
    tags.retain(|tag| !matches!(tag, RowTag::Blocked | RowTag::SentBack));
    tags.reverse();
    let launch = c.launch(s);
    if tags.is_empty() && launch.is_none() {
        return;
    }
    ui.add_space(6.0);
    // A plain tag keeps 4 points around its text: the row starts that much to the left, in a
    // child of its own so that the card doesn't grow, to line up with the title.
    let at = ui.cursor().min;
    let w = ui.available_width();
    let left = if matches!(tags.first(), Some(RowTag::Face) | None) {
        0.0
    } else {
        4.0
    };
    let room = egui::Rect::from_min_max(
        at - egui::vec2(left, 0.0),
        egui::pos2(at.x + w, at.y + 20.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
    );
    row.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
    for tag in tags {
        if let RowTag::Priority(_) = tag {
            // Room here for the word the list leaves to its tooltip.
            let word = format!("↑ {}", s.priority.label());
            let said = crate::trf!(
                "Priorité {}",
                "Priority {}",
                s.priority.label().to_lowercase()
            );
            quiet_tag_said(&mut row, &word, &said, c.t.text, c.t);
            continue;
        }
        row_tag(&mut row, tag, s, pr, c);
    }
    if let Some(mine) = launch {
        launch_button(&mut row, c, s, mine, folder, actions);
    }
    let h = row.min_rect().bottom() - at.y;
    ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
}

/// The « … » at the card's top right, seen under the pointer (`a`) or with the keyboard.
#[allow(clippy::too_many_arguments)]
fn card_more(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    s: &Step,
    ids: &[String],
    folder: &str,
    card: egui::Rect,
    a: f32,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) {
    if c.ro {
        return;
    }
    let t = c.t;
    let size = 22.0;
    let at = egui::pos2(card.right() - size - 6.0, card.top() + 6.0);
    let r = egui::Rect::from_min_size(at, egui::Vec2::splat(size));
    let resp = ui.interact(r, ui.scope_id().with("more"), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let a = if open || resp.has_focus() { 1.0 } else { a };
    if resp.hovered() || open {
        ui.painter().rect_filled(r, 6.0, t.selected);
    }
    focus_ring(ui, &resp, r, 6.0);
    if a > 0.0 {
        let color = t.secondary.gamma_multiply(a);
        icons::paint(ui.painter(), r.shrink(4.0), icons::Icon::More, color);
    }
    let said = crate::trf!("Actions : {}", "Actions: {}", split_theme(&s.title).1);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    card_popup(egui::Popup::menu(&resp), c, v, s, ids, folder, actions, changes);
}

/// The card's menu, under its « … » or the pointer: the common one in the new interface.
#[allow(clippy::too_many_arguments)]
fn card_popup(
    popup: egui::Popup<'_>,
    c: &Ctx,
    v: &mut View,
    s: &Step,
    ids: &[String],
    folder: &str,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) {
    if !crate::app::chrome::new_ui(popup.ctx()) {
        popup.show(|ui| card_menu(ui, v, s, ids, changes));
        return;
    }
    let asked = crate::app::parts::kit::menu::show_in(popup, |m| {
        menu::rows(m, c, s, ids, folder, actions, changes)
    });
    if asked.is_some_and(|r| r.inner) {
        v.selected = Some(s.id.clone());
    }
}

/// The old interface's: everything dragging does, and the details.
fn card_menu(ui: &mut egui::Ui, v: &mut View, s: &Step, ids: &[String], changes: &mut Vec<Change>) {
    ui.set_min_width(190.0);
    if ui
        .button(crate::tr!("Ouvrir le détail", "Open the details"))
        .clicked()
    {
        v.selected = Some(s.id.clone());
        ui.close();
    }
    ui.separator();
    for st in StepStatus::ALL {
        if st == s.status {
            continue;
        }
        let text = crate::trf!("Passer à « {} »", "Move to « {} »", st.label());
        if ui.button(text).clicked() {
            changes.push(Change::Status(vec![s.id.clone()], st));
            ui.close();
        }
    }
    let Some(i) = ids.iter().position(|x| *x == s.id) else {
        return;
    };
    if s.status == StepStatus::Done || ids.len() < 2 {
        return;
    }
    ui.separator();
    let up = egui::Button::new(crate::tr!("Monter", "Move up"));
    if ui.add_enabled(i > 0, up).clicked() {
        changes.extend(dropped(&s.id, s.status, s.status, ids, Some(&ids[i - 1])));
        ui.close();
    }
    let down = egui::Button::new(crate::tr!("Descendre", "Move down"));
    if ui.add_enabled(i + 1 < ids.len(), down).clicked() {
        let before = ids.get(i + 2).map(String::as_str);
        changes.extend(dropped(&s.id, s.status, s.status, ids, before));
        ui.close();
    }
}

/// The details of the task picked, over the right of the page and as tall as it. Returns
/// true when Escape closes it.
pub(super) fn peek(ui: &egui::Ui, t: &Tone, add: impl FnOnce(&mut egui::Ui)) -> bool {
    let seen = ui.clip_rect();
    let w = PEEK_W.min(seen.width());
    // Read before the fields: the Escape that leaves one of them isn't for the panel.
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    let busy = typing || egui::Popup::is_any_open(ui.ctx());
    let at = egui::pos2(seen.right() - w, seen.top());
    egui::Area::new(egui::Id::unique("task-peek"))
        .order(egui::Order::Middle)
        .constrain(false)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            let r = egui::Rect::from_min_size(at, egui::vec2(w, seen.height()));
            // Its shadow falls on the page, never on the side bar.
            ui.set_clip_rect(r.expand2(egui::vec2(30.0, 0.0)).intersect(seen));
            let ground = egui::Frame::new()
                .fill(t.card)
                .shadow(egui::epaint::Shadow {
                    offset: [-4, 0],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(if ui.visuals().dark_mode { 90 } else { 24 }),
                });
            ground.show(ui, |ui| {
                ui.set_min_size(r.size());
                egui::ScrollArea::vertical()
                    .id_salt("task-peek")
                    .max_height(r.height())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(20, 18))
                            .show(ui, |ui| {
                                ui.set_width(w - 40.0);
                                add(ui);
                                ui.add_space(crate::app::parts::BALL_ROOM);
                            });
                    });
            });
        });
    !busy && ui.input(|i| i.key_pressed(Key::Escape))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_card_dropped_where_it_was_changes_nothing() {
        use StepStatus::*;
        let col = ids(&["a", "b", "c"]);
        assert!(dropped("a", Todo, Todo, &col, Some("a")).is_none());
        assert!(dropped("a", Todo, Todo, &col, Some("b")).is_none());
        assert!(dropped("c", Todo, Todo, &col, None).is_none());
        assert!(dropped("a", Done, Done, &col, None).is_none());
        assert!(dropped("a", Todo, Todo, &col, None).is_some());
        assert!(dropped("a", Todo, Todo, &col, Some("c")).is_some());
    }

    #[test]
    fn a_card_dropped_in_a_column_takes_its_state_and_place() {
        let mut pr = Project::default();
        let a = pr.add_step("A", "moi");
        let b = pr.add_step("B", "moi");
        let c = pr.add_step("C", "moi");
        pr.set_step_status(&c, StepStatus::Doing);
        let doing = column(&pr.steps, StepStatus::Doing, |_| true);
        let ch = dropped(&b, StepStatus::Todo, StepStatus::Doing, &doing, Some(&c)).unwrap();
        apply(&mut pr, ch, "", &[]);
        assert_eq!(column(&pr.steps, StepStatus::Doing, |_| true), [b, c]);
        assert_eq!(column(&pr.steps, StepStatus::Todo, |_| true), [a]);
    }

    /// The columns already say the state: only « Bloquées » and « À moi » filter them.
    #[test]
    fn the_board_leaves_the_state_filters_to_its_columns() {
        assert_eq!(board_filter(Filter::Done), Filter::default());
        assert_eq!(board_filter(Filter::Blocked), Filter::Blocked);
        assert_eq!(board_filter(Filter::Mine), Filter::Mine);
    }
}
