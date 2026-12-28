//! Drawing AI-written Markdown (state of play, notes) in the app's own style. The text is
//! parsed by `richtext`, so every AI's output looks the same: wrapped to the panel width,
//! headings, lists, to-dos, quotes, code and tables that scroll sideways instead of
//! overflowing.

use super::faces::Faces;
use super::table_look as look;
use super::*;
use crate::richtext::{RBlock, clean, parse};

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

/// Split inline Markdown into styled runs. Styles nest (`**bold with `code`**`), markers
/// without a partner stay as text, and `_` only marks italics at word edges, so
/// `USE_MOCK_MESSAGES` or `snake_case` stay as written.
fn runs(text: &str) -> Vec<(String, Style)> {
    let c: Vec<char> = text.chars().collect();
    let n = c.len();
    let word = |i: usize| i < n && c[i].is_alphanumeric();
    let find = |from: usize, pat: &[char]| {
        (from..n.saturating_sub(pat.len() - 1)).find(|&k| c[k..k + pat.len()] == *pat)
    };
    let mut out: Vec<(String, Style)> = vec![];
    let mut cur = String::new();
    let mut st = Style::default();
    let mut italic_mark = '*';
    let push = |out: &mut Vec<(String, Style)>, cur: &mut String, st: Style| {
        if !cur.is_empty() {
            out.push((std::mem::take(cur), st));
        }
    };
    let mut i = 0;
    while i < n {
        let ch = c[i];
        if ch == '`'
            && let Some(end) = find(i + 1, &['`']).filter(|&e| e > i + 1)
        {
            push(&mut out, &mut cur, st);
            out.push((c[i + 1..end].iter().collect(), Style { code: true, ..st }));
            i = end + 1;
            continue;
        }
        let mut toggled = false;
        for (pat, bold) in [(['*', '*'], true), (['~', '~'], false)] {
            if i + 1 < n && c[i] == pat[0] && c[i + 1] == pat[1] {
                let on = if bold { st.bold } else { st.strike };
                if on || find(i + 2, &pat).is_some() {
                    push(&mut out, &mut cur, st);
                    if bold {
                        st.bold = !on
                    } else {
                        st.strike = !on
                    }
                    i += 2;
                    toggled = true;
                    break;
                }
            }
        }
        if toggled {
            continue;
        }
        if (ch == '*' && !(i + 1 < n && c[i + 1] == '*')) || ch == '_' {
            let opening = !st.italic
                && i + 1 < n
                && !c[i + 1].is_whitespace()
                && (ch == '*' || i == 0 || !word(i - 1))
                && (i + 2..n).any(|k| {
                    c[k] == ch && !c[k - 1].is_whitespace() && (ch == '*' || !word(k + 1))
                });
            let closing = st.italic
                && ch == italic_mark
                && i > 0
                && !c[i - 1].is_whitespace()
                && (ch == '*' || !word(i + 1));
            if opening || closing {
                push(&mut out, &mut cur, st);
                st.italic = !st.italic;
                italic_mark = ch;
                i += 1;
                continue;
            }
        }
        cur.push(ch);
        i += 1;
    }
    push(&mut out, &mut cur, st);
    out
}

/// Inline `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, markers hidden, with a
/// comfortable line height, in the faces of the interface shown.
pub(super) fn inline_job(
    text: &str,
    size: f32,
    color: Color32,
    bold_all: bool,
    faces: Faces,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (txt, st) in runs(text) {
        let mut f = egui::TextFormat {
            font_id: if bold_all || st.bold {
                faces.strong(size)
            } else {
                faces.text(size)
            },
            color,
            line_height: Some((size * 1.5).round()),
            valign: egui::Align::Center,
            ..Default::default()
        };
        f.italics = st.italic;
        if st.strike {
            f.strikethrough = egui::Stroke::new(1.0, color);
        }
        if st.code {
            f.font_id = faces.code(size * 0.86);
            f.color = Color32::from_rgb(224, 108, 108);
            f.background = Color32::from_rgba_unmultiplied(135, 131, 120, 34);
        }
        job.append(&txt, 0.0, f);
    }
    job
}

/// A wrapped paragraph that uses exactly the width left on the line.
/// A paragraph of read text. Selectable with the mouse (drag over it, then ⌘C / Ctrl+C), unlike
/// the app's other labels, which a click acts on: every text shown here (state of play,
/// outside view, answers, discussions, release notes) is meant to be read and copied.
fn wrapped(ui: &mut egui::Ui, job: egui::text::LayoutJob) {
    let w = ui.available_width().max(40.0);
    ui.vertical(|ui| {
        ui.set_max_width(w);
        ui.add(egui::Label::new(job).wrap().selectable(true));
    });
}

/// A list line: indent, a marker column, then the wrapped text.
fn list_line(
    ui: &mut egui::Ui,
    indent: u8,
    marker: &str,
    marker_color: Color32,
    job: egui::text::LayoutJob,
    size: f32,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(indent as f32 * 18.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(20.0, size * 1.35), egui::Sense::hover());
        ui.painter().text(
            r.left_center() + egui::vec2(2.0, 0.0),
            egui::Align2::LEFT_CENTER,
            marker,
            Faces::OURS.text(size),
            marker_color,
        );
        wrapped(ui, job);
    });
}

/// How long « Copié » stays in place of « Copier » after a click, in seconds.
const COPIED_FOR: f64 = 2.0;

/// The top line of a code block: its language in grey on the left (if the AI wrote one),
/// and « Copier » on the right, which puts the whole code on the clipboard, as written,
/// and says « Copié » for two seconds. Right-aligned, so the link does not move.
fn code_head(ui: &mut egui::Ui, lang: &str, code: &str, i: usize, t: &Tone) {
    let key = ui.id().with(("code-copied", i));
    let now = ui.input(|inp| inp.time);
    let copied = ui
        .data(|d| d.get_temp::<f64>(key))
        .is_some_and(|at| now - at < COPIED_FOR);
    ui.horizontal(|ui| {
        Faces::OURS.apply(ui);
        ui.label(RichText::new(lang).size(11.5).color(t.tertiary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if copied {
                crate::tr!("Copié ✓", "Copied ✓")
            } else {
                crate::tr!("Copier", "Copy")
            };
            if super::projects::quiet_link(ui, label, t)
                .on_hover_text(crate::tr!("Copier le code", "Copy the code"))
                .clicked()
            {
                ui.ctx().copy_text(code.to_string());
                ui.data_mut(|d| d.insert_temp(key, now));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_FOR));
            }
        });
    });
}

/// A table, drawn as a page's own (`table_look`): the columns share the width and the cells
/// wrap; with too many columns for the room, it scrolls sideways.
fn table(ui: &mut egui::Ui, rows: &[Vec<String>], i: usize, size: f32, t: &Tone) {
    let count = rows.first().map_or(0, Vec::len);
    if count == 0 {
        return;
    }
    let room = ui.available_width();
    let widths = look::columns(room, &[], count);
    let laid: Vec<Vec<egui::text::LayoutJob>> = rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let job = |(text, width): (&String, &f32)| {
                let mut job = inline_job(text, size - 1.0, t.text, r == 0, Faces::OURS);
                job.wrap.max_width = width - 2.0 * look::PAD.x;
                job
            };
            row.iter().zip(&widths).map(job).collect()
        })
        .collect();
    let line = ((size - 1.0) * 1.5).round();
    let height = |row: &Vec<egui::text::LayoutJob>| {
        let tall = |job: &egui::text::LayoutJob| ui.fonts_mut(|f| f.layout_job(job.clone())).size().y;
        row.iter().map(tall).fold(line, f32::max).ceil() + 2.0 * look::PAD.y
    };
    let heights: Vec<f32> = laid.iter().map(height).collect();
    egui::ScrollArea::horizontal().id_salt(("table", i)).max_width(room).show(ui, |ui| {
        let size = look::Grid::size(&widths, &heights);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let grid = look::Grid::new(rect.min, &widths, &heights);
        grid.paint(ui.painter(), t);
        for (r, row) in laid.into_iter().enumerate() {
            for (c, job) in row.into_iter().enumerate() {
                let place = egui::UiBuilder::new().max_rect(grid.text(r, c));
                ui.new_child(place).add(egui::Label::new(job).wrap().selectable(true));
            }
        }
    });
}

/// Draw AI Markdown at `size` px (body text).
pub(super) fn markdown(ui: &mut egui::Ui, md: &str, size: f32, t: &Tone) {
    ui.spacing_mut().item_spacing.y = 3.0;
    let faces = Faces::OURS;
    // Parsing on every frame is wasted work: keep the last results, keyed by the text.
    let key = egui::Id::unique(("md-cache", md));
    let blocks: std::sync::Arc<Vec<RBlock>> = match ui
        .ctx()
        .data(|d| d.get_temp::<std::sync::Arc<Vec<RBlock>>>(key))
    {
        Some(b) => b,
        None => {
            let mut v = parse(&clean(md, 20_000));
            if matches!(v.first(), Some(RBlock::Heading(1, _))) {
                v.remove(0);
            }
            let v = std::sync::Arc::new(v);
            ui.ctx().data_mut(|d| d.insert_temp(key, v.clone()));
            v
        }
    };
    for (i, b) in blocks.iter().enumerate() {
        match b {
            RBlock::Heading(level, text) => {
                if i > 0 {
                    ui.add_space(12.0);
                }
                let s = match level {
                    1 => size + 4.0,
                    2 => size + 2.0,
                    _ => size + 1.0,
                };
                wrapped(ui, inline_job(text, s, t.text, true, faces));
            }
            RBlock::Para(text) => {
                if i > 0 && !matches!(blocks.get(i - 1), Some(RBlock::Heading(..))) {
                    ui.add_space(6.0);
                }
                wrapped(ui, inline_job(text, size, t.text, false, faces));
            }
            RBlock::Bullet { indent, text } => {
                let m = if *indent % 2 == 0 { "•" } else { "◦" };
                list_line(
                    ui,
                    *indent,
                    m,
                    t.secondary,
                    inline_job(text, size, t.text, false, faces),
                    size,
                );
            }
            RBlock::Numbered { indent, num, text } => {
                list_line(
                    ui,
                    *indent,
                    &format!("{num}."),
                    t.secondary,
                    inline_job(text, size, t.text, false, faces),
                    size,
                );
            }
            RBlock::Todo { indent, done, text } => {
                let color = if *done { t.tertiary } else { t.text };
                let mut job = inline_job(text, size, color, false, faces);
                if *done {
                    for s in job.sections.iter_mut() {
                        s.format.strikethrough = egui::Stroke::new(1.0, color);
                    }
                }
                list_line(
                    ui,
                    *indent,
                    if *done { "☑" } else { "☐" },
                    t.secondary,
                    job,
                    size,
                );
            }
            RBlock::Quote(text) => {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 12,
                        right: 0,
                        top: 2,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        let top = ui.cursor().top();
                        wrapped(ui, inline_job(text, size, t.secondary, false, faces));
                        let x = ui.min_rect().left() - 10.0;
                        ui.painter().vline(
                            x,
                            top..=ui.min_rect().bottom(),
                            egui::Stroke::new(3.0, t.border),
                        );
                    });
            }
            RBlock::Code { lang, code } => {
                egui::Frame::new()
                    .fill(t.fill)
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 4,
                        bottom: 10,
                    })
                    .show(ui, |ui| {
                        let w = ui.available_width();
                        ui.set_width(w);
                        code_head(ui, lang, code, i, t);
                        egui::ScrollArea::horizontal()
                            .id_salt(("code", i))
                            .max_width(w)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(code)
                                            .font(faces.code(size * 0.85))
                                            .color(t.text),
                                    )
                                    .extend()
                                    .selectable(true),
                                );
                            });
                    });
            }
            RBlock::Table(rows) => {
                if i > 0 {
                    ui.add_space(6.0);
                }
                table(ui, rows, i, size, t);
                ui.add_space(6.0);
            }
            RBlock::Rule => {
                ui.add_space(2.0);
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter()
                    .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, t.border));
                ui.add_space(2.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The font families of all the text drawn for a Markdown text of every kind, a field and
    /// a message of the person's.
    fn families() -> Vec<(String, egui::FontFamily)> {
        use egui_kittest::Harness;
        fn read(shape: &egui::Shape, out: &mut Vec<(String, egui::FontFamily)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| read(s, out)),
                egui::Shape::Text(t) => {
                    let job = &t.galley.job;
                    for s in &job.sections {
                        let text = &job.text[s.byte_range.start.0..s.byte_range.end.0];
                        out.push((text.to_string(), s.format.font_id.family.clone()));
                    }
                }
                _ => {}
            }
        }
        let t = super::super::tone(true);
        let md = "Texte **gras** et `code`\n\n## Titre\n\n- point\n\n1. un\n\n- [ ] à faire\n\n\
                  > citation\n\n```sh\ncargo test\n```\n\n| a | b |\n|---|---|\n| c | d |";
        let mut h = Harness::builder().with_size([600.0, 900.0]).build_ui_state(
            move |ui, (ready, typed): &mut (bool, String)| {
                // No font of this computer may have the to-do boxes: not what is looked at.
                ui.ctx()
                    .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                if !*ready {
                    super::super::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                markdown(ui, md, 14.0, &t);
                side::user_bubble(ui, "Mon message", &t);
                side::composer(ui, typed, "Écrire…", true);
            },
            (false, String::new()),
        );
        h.run_steps(3);
        let mut out = vec![];
        for s in &h.output().shapes {
            read(&s.shape, &mut out);
        }
        out
    }

    #[test]
    fn messages_and_fields_are_in_our_faces() {
        use style::typo;
        let system = [
            FontId::proportional(1.0).family,
            FontId::monospace(1.0).family,
            semibold(1.0).family,
        ];
        let drawn = families();
        let font = |text: &str| {
            let found = drawn.iter().find(|(t, _)| t == text);
            found.unwrap_or_else(|| panic!("{text} in {drawn:?}")).1.clone()
        };
        assert_eq!(font("Texte "), typo::text(1.0).family);
        assert_eq!(font("gras"), typo::semibold(1.0).family);
        assert_eq!(font("code"), typo::code(1.0).family);
        assert_eq!(font("cargo test"), typo::code(1.0).family);
        assert_eq!(font("Mon message"), typo::text(1.0).family);
        assert_eq!(font("Écrire…"), typo::text(1.0).family);
        for (text, f) in drawn.iter().filter(|(t, _)| t != "Envoyer") {
            assert!(!system.contains(f), "« {text} » is in {f:?}");
        }
    }

    /// The text of a box (state of play, answer…) can be selected with the mouse and copied:
    /// a drag over it, then Copy, gives the words dragged over.
    #[test]
    fn a_box_text_can_be_selected_and_copied() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let t = super::super::tone(false);
        let mut h = Harness::builder().with_size([500.0, 200.0]).build_ui(move |ui| {
            if !fonts_ready(ui) {
                return;
            }
            markdown(ui, "Bonjour tout le monde", 14.0, &t);
        });
        h.run();
        let r = h.get_by_label("Bonjour tout le monde").rect();
        let (from, to) = (
            egui::pos2(r.left() + 1.0, (r.top() + r.bottom()) / 2.0),
            egui::pos2(r.right() - 1.0, (r.top() + r.bottom()) / 2.0),
        );
        h.event(egui::Event::PointerMoved(from));
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        h.run();
        h.event(egui::Event::PointerMoved(to));
        h.run();
        h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        h.run();
        h.event(egui::Event::Copy);
        // One frame: the copy is in that frame's output.
        h.step();
        let copied: Vec<String> = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert!(
            copied.iter().any(|s| s.contains("tout le")),
            "{copied:?}"
        );
    }

    /// A drag from the first line of a box to its last one selects every line in between,
    /// heading, paragraphs and list lines alike, and Copy gives them all.
    #[test]
    fn every_line_of_a_box_can_be_selected_at_once() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let t = super::super::tone(false);
        let md = "## Fait\n\nPremière ligne\n\n- Deuxième ligne\n- Troisième ligne\n\nDernière ligne";
        let mut h = Harness::builder().with_size([500.0, 400.0]).build_ui(move |ui| {
            // The app's fonts (semibold headings) first; they take effect on the next frame.
            let ready = egui::Id::unique("fonts-ready");
            if ui.data(|d| d.get_temp::<bool>(ready).is_none()) {
                super::super::setup_fonts(ui.ctx());
                ui.data_mut(|d| d.insert_temp(ready, true));
                return;
            }
            markdown(ui, md, 14.0, &t);
        });
        h.run();
        let first = h.get_by_label("Fait").rect();
        let last = h.get_by_label("Dernière ligne").rect();
        let (from, to) = (
            egui::pos2(first.left() + 1.0, first.center().y),
            egui::pos2(last.right() - 1.0, last.center().y),
        );
        h.event(egui::Event::PointerMoved(from));
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        h.run();
        for k in 1..=8 {
            h.event(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 8.0)));
            h.run();
        }
        h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        h.run();
        h.event(egui::Event::Copy);
        h.step();
        let copied: String = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        for line in ["Fait", "Première", "Deuxième", "Troisième", "Dernière"] {
            assert!(copied.contains(line), "{line} missing in {copied:?}");
        }
    }

    /// A code block shows its language and a « Copier » link that copies the code exactly
    /// (indentation and line breaks kept, no fence), then reads « Copié ✓ ».
    #[test]
    fn a_code_block_is_copied_whole_by_its_link() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let t = super::super::tone(false);
        let md = "Lancez :\n\n```sh\ncargo test\n  -- rich::\n```\n\nPuis :\n\n```\nbrut\n```";
        let mut h = Harness::builder().with_size([500.0, 400.0]).build_ui(move |ui| {
            // The app's fonts (for « ✓ ») first; they take effect on the next frame.
            let ready = egui::Id::unique("fonts-ready");
            if ui.data(|d| d.get_temp::<bool>(ready).is_none()) {
                super::super::setup_fonts(ui.ctx());
                ui.data_mut(|d| d.insert_temp(ready, true));
                return;
            }
            markdown(ui, md, 14.0, &t);
        });
        h.run();
        let _ = h.get_by_label("sh");
        let links = h.get_all_by_label("Copier").count();
        assert_eq!(links, 2);
        h.get_all_by_label("Copier").next().unwrap().click();
        h.step();
        let copied: Vec<String> = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(copied, vec!["cargo test\n  -- rich::".to_string()]);
        h.run();
        let _ = h.get_by_label("Copié ✓");
        assert_eq!(h.get_all_by_label("Copier").count(), 1);
    }

    fn show(text: &str) -> String {
        runs(text)
            .into_iter()
            .map(|(t, s)| {
                let mut m = String::new();
                if s.bold {
                    m.push('B')
                }
                if s.italic {
                    m.push('I')
                }
                if s.code {
                    m.push('C')
                }
                if s.strike {
                    m.push('S')
                }
                format!("[{m}]{t}")
            })
            .collect()
    }

    #[test]
    fn nesting_and_underscores() {
        assert_eq!(
            show("Travail **directement sur `main`**, ok"),
            "[]Travail [B]directement sur [BC]main[], ok"
        );
        assert_eq!(
            show("retirer USE_MOCK_MESSAGES"),
            "[]retirer USE_MOCK_MESSAGES"
        );
        assert_eq!(show("un _mot_ et *autre*"), "[]un [I]mot[] et [I]autre");
        assert_eq!(show("2 * 3 = 6"), "[]2 * 3 = 6");
        assert_eq!(show("**gras sans fin"), "[]**gras sans fin");
        assert_eq!(show("~~barré~~"), "[S]barré");
    }
}
