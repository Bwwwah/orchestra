//! Database views view tabs, a flat toolbar, a table with grey
//! headers, thin grid lines, coloured tags and a "+ Nouveau" row.

use super::faces::{self, Faces};
use super::parts::kit::menu::{self, Item, Menu};
use super::*;

/// Tag colours for select options, cycling default/brown/orange/yellow/green/
/// blue/purple/pink/red.
fn tag_colors(i: usize, dark: bool) -> (Color32, Color32) {
    const LIGHT: [([u8; 3], [u8; 3]); 9] = [
        ([227, 226, 224], [50, 48, 44]),
        ([238, 224, 218], [68, 42, 30]),
        ([250, 222, 201], [73, 41, 14]),
        ([253, 236, 200], [64, 44, 27]),
        ([219, 237, 219], [28, 56, 41]),
        ([211, 229, 239], [24, 51, 71]),
        ([232, 222, 238], [65, 36, 84]),
        ([245, 224, 233], [76, 35, 55]),
        ([255, 226, 221], [93, 23, 21]),
    ];
    const DARK: [[u8; 3]; 9] = [
        [55, 55, 55],
        [68, 50, 40],
        [92, 59, 35],
        [86, 67, 40],
        [36, 61, 48],
        [20, 58, 78],
        [60, 45, 73],
        [78, 44, 60],
        [82, 46, 42],
    ];
    if dark {
        (rgb(DARK[i % 9]), Color32::from_rgb(240, 239, 237))
    } else {
        let (bg, fg) = LIGHT[i % 9];
        (rgb(bg), rgb(fg))
    }
}

pub(super) fn tag(ui: &mut egui::Ui, text: &str, index: usize) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let (bg, fg) = tag_colors(index, dark);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), Faces::of(ui.ctx()).text(14.0), fg);
    let size = galley.size() + egui::vec2(12.0, 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    ui.painter().rect_filled(rect, 3.0, bg);
    ui.painter()
        .galley(rect.min + egui::vec2(6.0, 2.0), galley, fg);
    resp
}

fn kind_glyph(k: ColumnKind) -> &'static str {
    match k {
        ColumnKind::Text => "Aa",
        ColumnKind::Number => "#",
        ColumnKind::Select => "◉",
        ColumnKind::Checkbox => "☑",
        ColumnKind::Date => "◷",
    }
}

/// Adds the property being typed, `new_col`, whose name is then cleared.
fn add_column(db: &mut Database, new_col: &mut (String, ColumnKind)) {
    let name = if new_col.0.trim().is_empty() {
        crate::tr!("Propriété", "Property").to_string()
    } else {
        new_col.0.trim().to_string()
    };
    let options = if new_col.1 == ColumnKind::Select {
        vec!["Option 1".into(), crate::tr!("Option 2", "Option 2").into()]
    } else {
        vec![]
    };
    db.columns.push(Column {
        id: new_id(),
        name,
        kind: new_col.1,
        options,
    });
    new_col.0.clear();
}

/// « a, b » → the options of a property.
fn split_options(text: &str) -> Vec<String> {
    text.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// « Type »: the kinds of property, `kind` ticked.
fn kind_rows(m: &mut Menu, kind: &mut ColumnKind) {
    let row = Item::new(crate::tr!("Type", "Type"));
    m.sub(row.value(kind.label()), |m| {
        for k in ColumnKind::ALL {
            if m.choice(Item::new(k.label()), *kind == k) {
                *kind = k;
            }
        }
    });
}

/// « + Propriété » in the new interface: a click on a type adds the property typed.
fn new_column_rows(m: &mut Menu, db: &mut Database, new_col: &mut (String, ColumnKind)) {
    m.text(&mut new_col.0, crate::tr!("Nom de la propriété", "Property name"));
    m.separator();
    for k in ColumnKind::ALL {
        if m.item(Item::new(k.label())) {
            new_col.1 = k;
            add_column(db, new_col);
        }
    }
}

/// « Trier » in the new interface.
fn sort_rows(m: &mut Menu, db: &mut Database) {
    let none = Item::new(crate::tr!("Aucun tri", "No sorting"));
    if m.choice(none, db.sort.is_none()) {
        db.sort = None;
    }
    m.separator();
    for c in &db.columns {
        for (arrow, up) in [("↑", true), ("↓", false)] {
            let label = format!("{arrow}  {}", c.name);
            let on = db.sort.as_ref().is_some_and(|(id, asc)| *id == c.id && *asc == up);
            if m.choice(Item::new(&label), on) {
                db.sort = Some((c.id.clone(), up));
            }
        }
    }
}

/// The options of a cell in the new interface, each with its tag's colour.
fn option_rows(m: &mut Menu, options: &[String], value: &mut String) {
    m.note(crate::tr!("Choisissez une option", "Choose an option"));
    for (i, o) in options.iter().enumerate() {
        // The tag's own colour, twice as bright: its fill is lost on the menu's.
        let [r, g, b, _] = tag_colors(i, true).0.to_array();
        let [r, g, b] = [r, g, b].map(|c| c.saturating_mul(2));
        let row = Item::new(o).dot(Color32::from_rgb(r, g, b));
        if m.choice(row, value == o) {
            *value = o.clone();
        }
    }
    m.separator();
    if !value.is_empty() && m.item(Item::new(crate::tr!("Effacer", "Clear"))) {
        value.clear();
    }
}

/// A property's menu in the new interface: its name, its type, its options. True when it is to
/// be removed (`removable`: every one but the title).
fn column_rows(m: &mut Menu, c: &mut Column, removable: bool) -> bool {
    m.text(&mut c.name, crate::tr!("Nom de la propriété", "Property name"));
    kind_rows(m, &mut c.kind);
    if c.kind == ColumnKind::Select {
        m.note(crate::tr!(
            "Options (séparées par des virgules)",
            "Options (comma separated)"
        ));
        let mut opts = c.options.join(", ");
        if m.text(&mut opts, crate::tr!("Options", "Options")) {
            c.options = split_options(&opts);
        }
    }
    m.separator();
    let label = crate::tr!("Retirer la propriété", "Remove the property");
    removable
        && m.confirm(
            Item::new(label).icon(icons::Icon::Trash).danger(),
            crate::tr!(
                "Retirer cette propriété et ce qu'elle contient sur chaque ligne ?",
                "Remove this property and what it holds on every row?"
            ),
            crate::tr!("Retirer", "Remove"),
        )
}

/// What a row's menu asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RowAsk {
    Debate,
    Open,
    Remove,
}

/// The menu of a row in the new interface; `ideas`: it can be debated.
fn row_rows(m: &mut Menu, ideas: bool) -> Option<RowAsk> {
    let mut ask = None;
    let open = Item::new(crate::tr!("Ouvrir comme page", "Open as page"));
    if m.item(open.icon(icons::Icon::Page)) {
        ask = Some(RowAsk::Open);
    }
    if ideas && m.item(Item::new(debate_label()).icon(icons::Icon::People)) {
        ask = Some(RowAsk::Debate);
    }
    m.separator();
    let remove = Item::new(crate::tr!("Retirer la ligne", "Remove the row"));
    if m.item(remove.icon(icons::Icon::Trash).danger()) {
        ask = Some(RowAsk::Remove);
    }
    ask
}

/// A flat text button in secondary grey with a hover tint, like the database toolbar's.
fn flat_button(ui: &mut egui::Ui, text: impl Into<String>, t: &Tone) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text.into()).size(14.0).color(t.secondary))
            .frame_when_inactive(false),
    )
}

pub(super) fn database_view(
    ui: &mut egui::Ui,
    page_id: &str,
    block_id: Option<&str>,
    db: &mut Database,
    new_col: &mut (String, ColumnKind),
    // The page is a base of ideas (`debate::start::is_ideas`): its rows can be debated.
    ideas: bool,
    actions: &mut Vec<Action>,
) {
    let t = tone(ui.visuals().dark_mode);
    let kit = chrome::new_ui(ui.ctx());
    let own_styles = Faces::of(ui.ctx()).apply(ui);
    // The debates' screen is the new interface's.
    let ideas = ideas && kit;
    // View tabs on the left (the active one underlined; in the new interface, a segmented
    // group), tools on the right.
    let bar = ui.horizontal(|ui| {
        if kit {
            let r = parts::kit::segmented(
                ui,
                &mut db.view,
                &[
                    (DbView::Board, crate::tr!("Kanban", "Kanban")),
                    (DbView::Table, crate::tr!("Tableau", "Table")),
                    (DbView::List, crate::tr!("Liste", "List")),
                ],
            );
            note_first_line(ui, r.rect.center().y);
        }
        for (v, label) in [
            (DbView::Table, crate::tr!("▦  Tableau", "▦  Table")),
            (DbView::Board, crate::tr!("▥  Kanban", "▥  Kanban")),
            (DbView::List, crate::tr!("☰  Liste", "☰  List")),
        ]
        .into_iter()
        .filter(|_| !kit)
        {
            let active = db.view == v;
            let color = if active { t.text } else { t.secondary };
            let font = if active {
                semibold(14.0)
            } else {
                FontId::proportional(14.0)
            };
            let r = ui.add(
                egui::Button::new(RichText::new(label).font(font).color(color))
                    .frame_when_inactive(false),
            );
            note_first_line(ui, r.rect.center().y);
            if active {
                ui.painter().hline(
                    r.rect.x_range(),
                    r.rect.bottom() + 5.0,
                    egui::Stroke::new(2.0, t.text),
                );
            }
            if r.clicked() {
                db.view = v;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = flat_button(ui, crate::tr!("+ Propriété", "+ Property"), &t);
            if kit {
                menu::show(&add, |m| new_column_rows(m, db, new_col));
            }
            // The old interface's.
            let old = (!kit).then(|| egui::Popup::menu(&add));
            old.and_then(|popup| popup.show(|ui| {
                ui.set_min_width(220.0);
                ui.add(
                    egui::TextEdit::singleline(&mut new_col.0)
                        .hint_text(crate::tr!("Nom de la propriété", "Property name")),
                );
                for k in ColumnKind::ALL {
                    ui.radio_value(
                        &mut new_col.1,
                        k,
                        format!("{}  {}", kind_glyph(k), k.label()),
                    );
                }
                if ui.button(crate::tr!("Ajouter", "Add")).clicked() {
                    add_column(db, new_col);
                    ui.close();
                }
            }));
            let sort_label = match &db.sort {
                Some((c, asc)) => format!(
                    "{} {}",
                    if *asc { "↑" } else { "↓" },
                    db.columns
                        .iter()
                        .find(|x| &x.id == c)
                        .map(|x| x.name.as_str())
                        .unwrap_or("?")
                ),
                None => crate::tr!("Trier", "Sort").into(),
            };
            let sort_btn = flat_button(ui, sort_label, &t);
            if kit {
                menu::show(&sort_btn, |m| sort_rows(m, db));
            }
            let old = (!kit).then(|| egui::Popup::menu(&sort_btn));
            old.and_then(|popup| popup.show(|ui| {
                ui.set_min_width(200.0);
                if ui.button(crate::tr!("Aucun tri", "No sorting")).clicked() {
                    db.sort = None;
                    ui.close();
                }
                for c in db.columns.clone() {
                    if ui.button(format!("↑  {}", c.name)).clicked() {
                        db.sort = Some((c.id.clone(), true));
                        ui.close();
                    }
                    if ui.button(format!("↓  {}", c.name)).clicked() {
                        db.sort = Some((c.id.clone(), false));
                        ui.close();
                    }
                }
            }));
            ui.add(
                egui::TextEdit::singleline(&mut db.filter)
                    .hint_text(RichText::new(crate::tr!("Filtrer…", "Filter…")).color(t.tertiary))
                    .desired_width(130.0)
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::TRANSPARENT)
                            .inner_margin(egui::Margin::symmetric(6, 4)),
                    ),
            );
        });
    });
    let line_y = bar.response.rect.bottom() + 6.0;
    ui.painter().hline(
        bar.response.rect.x_range(),
        line_y,
        egui::Stroke::new(1.0, t.border),
    );
    ui.add_space(12.0);
    match db.view {
        DbView::Table => table_view(ui, page_id, block_id, db, ideas, actions),
        DbView::Board => board_view(ui, page_id, block_id, db, actions, kit, ideas),
        DbView::List => list_view(ui, page_id, block_id, db, ideas, actions),
    }
    faces::restore(ui, own_styles);
}

fn cell_editor(ui: &mut egui::Ui, col: &Column, value: &mut String, width: f32) {
    let t = tone(ui.visuals().dark_mode);
    match col.kind {
        ColumnKind::Checkbox => {
            let mut v = value == "true";
            todo_box(ui, &mut v, &t);
            *value = v.to_string();
        }
        ColumnKind::Select => {
            let resp = if value.is_empty() {
                let w = width.min(80.0);
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
                if resp.hovered() {
                    ui.painter().text(
                        r.left_center(),
                        egui::Align2::LEFT_CENTER,
                        crate::tr!("Choisir…", "Choose…"),
                        Faces::of(ui.ctx()).text(14.0),
                        t.tertiary,
                    );
                }
                resp
            } else {
                let idx = col.options.iter().position(|o| o == value).unwrap_or(0);
                tag(ui, value, idx)
            };
            if chrome::new_ui(ui.ctx()) {
                menu::show(&resp, |m| option_rows(m, &col.options, value));
                return;
            }
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(180.0);
                ui.label(
                    RichText::new(crate::tr!("Choisissez une option", "Choose an option"))
                        .small()
                        .color(t.secondary),
                );
                for (i, o) in col.options.iter().enumerate() {
                    if tag(ui, o, i).clicked() {
                        *value = o.clone();
                        ui.close();
                    }
                }
                if !value.is_empty() && ui.button(crate::tr!("Effacer", "Clear")).clicked() {
                    value.clear();
                    ui.close();
                }
            });
        }
        ColumnKind::Date | ColumnKind::Number | ColumnKind::Text => {
            let ok = col.kind != ColumnKind::Number
                || value.trim().is_empty()
                || value.trim().replace(',', ".").parse::<f64>().is_ok();
            let hint = "";
            let mut te = egui::TextEdit::singleline(value)
                .hint_text(RichText::new(hint).color(t.tertiary))
                .frame(egui::Frame::NONE)
                .font(Faces::of(ui.ctx()).text(14.0))
                .text_color(if ok {
                    t.text
                } else {
                    Color32::from_rgb(205, 60, 58)
                })
                .desired_width(width);
            if col.kind == ColumnKind::Number {
                te = te.align(egui::Align2::RIGHT_CENTER);
            }
            ui.add(te);
        }
    }
}

fn table_view(
    ui: &mut egui::Ui,
    page_id: &str,
    block_id: Option<&str>,
    db: &mut Database,
    ideas: bool,
    actions: &mut Vec<Action>,
) {
    let t = tone(ui.visuals().dark_mode);
    let kit = chrome::new_ui(ui.ctx());
    let faces = Faces::of(ui.ctx());
    let mut remove_col: Option<usize> = None;
    let mut remove_row: Option<String> = None;
    let rows = db.visible_rows();
    // Column widths: the title column wider.
    let widths: Vec<f32> = db
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == 0 {
                280.0
            } else if c.kind == ColumnKind::Checkbox {
                100.0
            } else {
                180.0
            }
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let row_h = 34.0;
    let stroke = egui::Stroke::new(1.0, t.border);
    egui::ScrollArea::horizontal()
        .id_salt(("dbh", page_id))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let origin = ui.cursor().min;
            // Header.
            ui.horizontal(|ui| {
                for (ci, c) in db.columns.iter_mut().enumerate() {
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(widths[ci], row_h), egui::Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, 0.0, t.hover);
                    }
                    ui.painter().with_clip_rect(rect.shrink(4.0)).text(
                        rect.left_center() + egui::vec2(8.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        format!("{}  {}", kind_glyph(c.kind), c.name),
                        faces.text(14.0),
                        t.secondary,
                    );
                    if kit {
                        let gone = menu::show(&resp, |m| column_rows(m, c, ci > 0));
                        if gone.is_some_and(|r| r.inner) {
                            remove_col = Some(ci);
                        }
                        continue;
                    }
                    egui::Popup::menu(&resp).show(|ui| {
                        ui.set_min_width(220.0);
                        ui.text_edit_singleline(&mut c.name);
                        ui.label(
                            RichText::new(crate::tr!("Type", "Type"))
                                .small()
                                .color(t.secondary),
                        );
                        for k in ColumnKind::ALL {
                            ui.radio_value(
                                &mut c.kind,
                                k,
                                format!("{}  {}", kind_glyph(k), k.label()),
                            );
                        }
                        if c.kind == ColumnKind::Select {
                            ui.label(
                                RichText::new(crate::tr!(
                                    "Options (séparées par des virgules)",
                                    "Options (comma separated)"
                                ))
                                .small()
                                .color(t.secondary),
                            );
                            let mut opts = c.options.join(", ");
                            if ui.text_edit_singleline(&mut opts).changed() {
                                c.options = split_options(&opts);
                            }
                        }
                        if ci > 0
                            && ui
                                .button(crate::tr!("Retirer la propriété", "Remove the property"))
                                .clicked()
                        {
                            remove_col = Some(ci);
                            ui.close();
                        }
                    });
                }
            });
            // Rows.
            for &ri in &rows {
                let row_id = db.rows[ri].id.clone();
                let row = ui.horizontal(|ui| {
                    for (ci, &w) in widths.iter().enumerate().take(db.columns.len()) {
                        let col = db.columns[ci].clone();
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
                        let hovered = ui.rect_contains_pointer(rect);
                        let value = db.rows[ri].cells.entry(col.id.clone()).or_default();
                        let inner = rect.shrink2(egui::vec2(8.0, 6.0));
                        let edit_w = if ci == 0 {
                            inner.width() - if ideas { 144.0 } else { 64.0 }
                        } else {
                            inner.width()
                        };
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(inner)
                                .layout(egui::Layout::left_to_right(egui::Align::Center))
                                .id_salt((&row_id, &col.id)),
                        );
                        if ci == 0 {
                            child.add(
                                egui::TextEdit::singleline(value)
                                    .hint_text(
                                        RichText::new(crate::tr!("Sans titre", "Untitled"))
                                            .color(t.tertiary),
                                    )
                                    .frame(egui::Frame::NONE)
                                    .font(faces.strong(14.0))
                                    .text_color(t.text)
                                    .desired_width(edit_w),
                            );
                        } else {
                            cell_editor(&mut child, &col, value, edit_w);
                        }
                        // "OUVRIR" appears in the title cell on hover,
                        if ci == 0 && hovered {
                            let button = |right: f32, w: f32, id: &str, name: &str| {
                                let b = egui::Rect::from_min_size(
                                    egui::pos2(rect.right() - right - w, rect.top() + 6.0),
                                    egui::vec2(w, 22.0),
                                );
                                let r = ui.interact(
                                    b,
                                    ui.scope_id().with((id, &row_id)),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(b, 4.0, ui.visuals().panel_fill);
                                ui.painter()
                                    .rect_stroke(b, 4.0, stroke, egui::StrokeKind::Inside);
                                ui.painter().text(
                                    b.center(),
                                    egui::Align2::CENTER_CENTER,
                                    name,
                                    faces.strong(11.0),
                                    t.secondary,
                                );
                                r.clicked()
                            };
                            if ideas
                                && button(66.0, 74.0, "debate", crate::tr!("DÉBATTRE", "DEBATE"))
                            {
                                actions.push(Action::DebateIdea(page_id.into(), row_id.clone()));
                            }
                            if button(8.0, 54.0, "open", crate::tr!("OUVRIR", "OPEN")) {
                                actions.push(Action::OpenRow {
                                    page: page_id.to_string(),
                                    block: block_id.map(str::to_string),
                                    row: row_id.clone(),
                                });
                            }
                        }
                    }
                });
                let rr = row.response.rect;
                ui.painter().hline(rr.x_range(), rr.top(), stroke);
                let line = row.response.interact(egui::Sense::click());
                if kit {
                    let popup = egui::Popup::context_menu(&line);
                    match menu::show_in(popup, |m| row_rows(m, ideas)).and_then(|r| r.inner) {
                        Some(RowAsk::Debate) => {
                            actions.push(Action::DebateIdea(page_id.into(), row_id));
                        }
                        Some(RowAsk::Open) => actions.push(Action::OpenRow {
                            page: page_id.to_string(),
                            block: block_id.map(str::to_string),
                            row: row_id,
                        }),
                        Some(RowAsk::Remove) => remove_row = Some(row_id),
                        None => {}
                    }
                    continue;
                }
                line.context_menu(|ui| {
                        if ideas && ui.button(debate_label()).clicked() {
                            actions.push(Action::DebateIdea(page_id.into(), row_id.clone()));
                            ui.close();
                        }
                        if ui
                            .button(crate::tr!("Ouvrir comme page", "Open as page"))
                            .clicked()
                        {
                            actions.push(Action::OpenRow {
                                page: page_id.to_string(),
                                block: block_id.map(str::to_string),
                                row: row_id.clone(),
                            });
                            ui.close();
                        }
                        if ui
                            .button(crate::tr!("Retirer la ligne", "Remove the row"))
                            .clicked()
                        {
                            remove_row = Some(row_id.clone());
                            ui.close();
                        }
                    });
            }
            // "+ Nouveau" row.
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(total, row_h), egui::Sense::click());
            ui.painter().hline(rect.x_range(), rect.top(), stroke);
            if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, t.hover);
            }
            ui.painter().text(
                rect.left_center() + egui::vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                crate::tr!("+  Nouveau", "+  New"),
                faces.text(14.0),
                t.tertiary,
            );
            if resp.clicked() {
                db.add_row("");
            }
            ui.painter().hline(rect.x_range(), rect.bottom(), stroke);
            // Lines between columns.
            let mut x = origin.x;
            for w in &widths[..widths.len().saturating_sub(1)] {
                x += w;
                ui.painter()
                    .vline(x, egui::Rangef::new(origin.y + row_h, rect.top()), stroke);
            }
        });
    ui.add_space(6.0);
    ui.label(
        RichText::new(crate::trf!("NOMBRE  {}", "NUMBER  {}", rows.len()))
            .size(11.0)
            .color(t.tertiary),
    );
    if let Some(ci) = remove_col {
        let id = db.columns.remove(ci).id;
        for r in db.rows.iter_mut() {
            r.cells.remove(&id);
        }
        if db.sort.as_ref().map(|s| s.0 == id).unwrap_or(false) {
            db.sort = None;
        }
    }
    // To the trash, where it can be brought back from for 30 days.
    if let Some(row) = remove_row {
        actions.push(Action::TrashRow {
            page: page_id.to_string(),
            block: block_id.map(str::to_string),
            row,
        });
    }
}

/// On an idea: its debate, started or opened again.
pub(super) fn debate_label() -> &'static str {
    crate::tr!("Débattre", "Debate")
}

/// The columns a Kanban card reads its team and its author from, by name.
const TEAM_COLS: [&str; 3] = ["équipe", "equipe", "team"];
const AUTHOR_COLS: [&str; 6] = ["auteur", "author", "responsable", "owner", "par", "by"];

/// A team's colour, by its name; the accent for a team of another name.
fn team_color(name: &str) -> Color32 {
    use style::palette;
    let n = name.to_lowercase();
    if n.starts_with("design") {
        palette::TEAM_DESIGN
    } else if n.starts_with("dév") || n.starts_with("dev") {
        palette::TEAM_DEV
    } else if n.starts_with("test") {
        palette::TEAM_TESTS
    } else if n.starts_with("sécu") || n.starts_with("secu") {
        palette::TEAM_SECURITY
    } else {
        palette::ACCENT_LIGHT
    }
}

/// The AI named in `who`, if any (« Claude Code », « codex »…).
fn ai_named(who: &str) -> Option<crate::setup::Ai> {
    let w = who.to_lowercase();
    crate::setup::Ai::ALL.into_iter().find(|a| {
        w.contains(a.key()) || w.contains(&a.label().to_lowercase()) || a.launch() == Some(&w)
    })
}

/// Under a Kanban card's title, in the new interface: its team (a dot of the team's colour
/// and its name) and its author (round for a person, a square of its colour for an AI),
/// from the base's « Équipe » and « Auteur » columns. Nothing when the base has neither.
pub(super) fn card_meta(ui: &mut egui::Ui, db: &Database, row: &Row) {
    use style::{palette, typo};
    let team = db.cell_named(row, &TEAM_COLS);
    let author = db.cell_named(row, &AUTHOR_COLS);
    if team.is_none() && author.is_none() {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(team) = team {
            parts::kit::status_dot(ui, team_color(team), team);
            ui.label(
                RichText::new(team)
                    .font(typo::medium(12.0))
                    .color(palette::TEXT_SECOND),
            );
        }
        if let Some(who) = author {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ai = ai_named(who).map(palette::ai);
                parts::kit::member_chip(ui, &parts::kit::Member { name: who, ai }, 20.0);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(cols: &[(&str, ColumnKind)]) -> Database {
        let mut db = Database::new_default();
        db.columns = cols
            .iter()
            .map(|(n, k)| Column {
                id: new_id(),
                name: n.to_string(),
                kind: *k,
                options: vec!["A".into()],
            })
            .collect();
        db
    }

    /// A property changes its type from its menu, and only goes once confirmed; the title's
    /// never does.
    #[test]
    fn a_property_changes_from_its_menu() {
        use egui_kittest::kittest::Queryable;
        use menu::testing::{click, opened};
        let col = || base(&[("Statut", ColumnKind::Select)]).columns.remove(0);
        let mut h = opened((col(), false), |m, (c, gone)| *gone |= column_rows(m, c, true));
        click(&mut h, "Retirer la propriété");
        assert!(!h.state().1.1, "confirmed first");
        click(&mut h, "Retirer");
        assert!(h.state().1.1);
        click(&mut h, "Plus");
        click(&mut h, &format!("Type : {}", ColumnKind::Select.label()));
        click(&mut h, ColumnKind::Text.label());
        assert_eq!(h.state().1.0.kind, ColumnKind::Text);

        let h = opened(col(), |m, c| {
            column_rows(m, c, false);
        });
        assert!(h.query_by_label("Retirer la propriété").is_none());
    }

    #[test]
    fn a_new_property_a_sort_and_an_option_come_from_their_menus() {
        use menu::testing::{click, opened};
        let state = (base(&[("Nom", ColumnKind::Text)]), ("Date".to_string(), ColumnKind::Text));
        let mut h = opened(state, |m, (db, new_col)| new_column_rows(m, db, new_col));
        click(&mut h, ColumnKind::Select.label());
        let (db, new_col) = &h.state().1;
        assert_eq!((db.columns[1].name.as_str(), db.columns[1].kind), ("Date", ColumnKind::Select));
        assert!(new_col.0.is_empty(), "ready for another one");

        let mut h = opened(base(&[("Nom", ColumnKind::Text)]), sort_rows);
        click(&mut h, "↓  Nom");
        let db = &h.state().1;
        assert_eq!(db.sort, Some((db.columns[0].id.clone(), false)));

        let mut h = opened(String::new(), |m, value| option_rows(m, &["A".into(), "B".into()], value));
        click(&mut h, "B");
        assert_eq!(h.state().1, "B");
        click(&mut h, "Plus");
        click(&mut h, "Effacer");
        assert_eq!(h.state().1, "");
    }

    #[test]
    fn the_kanban_groups_by_the_status_column() {
        let db = base(&[
            ("Nom", ColumnKind::Text),
            ("Priorité", ColumnKind::Select),
            ("Statut", ColumnKind::Select),
        ]);
        assert_eq!(db.status_col().unwrap().name, "Statut");
        let db = base(&[("Nom", ColumnKind::Text), ("Priorité", ColumnKind::Select)]);
        assert_eq!(db.status_col().unwrap().name, "Priorité");
        // A text column named « Statut » does not group.
        let db = base(&[("Statut", ColumnKind::Text)]);
        assert!(db.status_col().is_none());
    }

    #[test]
    fn a_card_reads_its_team_and_author_by_column_name() {
        let mut db = base(&[
            ("Nom", ColumnKind::Text),
            ("Équipe", ColumnKind::Text),
            ("Auteur", ColumnKind::Text),
        ]);
        let id = db.add_row("Idée");
        let (team, author) = (db.columns[1].id.clone(), db.columns[2].id.clone());
        let row = db.rows.iter_mut().find(|r| r.id == id).unwrap();
        row.cells.insert(team, "Sécurité".into());
        row.cells.insert(author, "  ".into());
        let row = db.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(db.cell_named(row, &TEAM_COLS), Some("Sécurité"));
        assert_eq!(db.cell_named(row, &AUTHOR_COLS), None);
        assert_eq!(team_color("Sécurité"), style::palette::TEAM_SECURITY);
        assert_eq!(ai_named("Claude Code"), Some(crate::setup::Ai::ClaudeCode));
        assert_eq!(ai_named("codex"), Some(crate::setup::Ai::Codex));
        assert_eq!(ai_named("Damien"), None);
    }
}
