//! The ⌘K palette: a window in the middle of a dimmed
//! window, with a field, the filters Tout, Actions, Étapes, Pages and Messages, and the
//! results grouped by kind, an icon for each and its shortcut on the right. The actions are
//! the app's commands and, on a page one can write in, the blocks of the "/" menu; a query
//! starting with "/" looks among the actions alone. A question can still go to the AI, as in
//! the old palette (search.rs), from the last row.

use super::icons::{self, Icon};
use super::nav_column::Entry;
use super::parts::kit;
use super::settings::fold;
use super::style::{palette, typo};
use super::*;
use crate::project::StepStatus;

/// The window's width.
pub(super) const WIDTH: f32 = 640.0;
/// A result on one line, and with its detail under its title.
const ROW_H: f32 = 38.0;
const ROW2_H: f32 = 50.0;
/// Results of each kind under « Tout »; with a filter, up to `MAX`.
pub(super) const PER_GROUP: usize = 5;
pub(super) const MAX: usize = 40;
/// Room on each side of the field, the filters and the footer.
const PAD: f32 = 16.0;
/// The window's place under the top of Orchestra's, whatever the height of that one.
const TOP: f32 = 110.0;
/// Room kept above and below the window when Orchestra's is too low for `TOP`.
const EDGE: f32 = 16.0;
/// The most the results take, and everything around them (field, filters, footer, border).
const LIST_H: f32 = 380.0;
const CHROME_H: f32 = 140.0;

/// Where the window starts: `TOP`, or higher when its bottom would not show. It counts with a
/// full list, so the window stays in place while the results change.
fn top(screen: egui::Rect) -> f32 {
    let lowest = screen.bottom() - EDGE - CHROME_H - LIST_H;
    (screen.top() + TOP).min(lowest).max(screen.top() + EDGE)
}

/// The most the results take in this window: less than `LIST_H` when it is very low, so the
/// footer still shows.
fn list_height(screen: egui::Rect) -> f32 {
    (screen.height() - 2.0 * EDGE - CHROME_H).clamp(ROW2_H, LIST_H)
}

/// A kind of result, in the order of the groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Action,
    Step,
    Page,
    Message,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Action, Kind::Step, Kind::Page, Kind::Message];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Action => crate::tr!("Actions", "Actions"),
            Kind::Step => crate::tr!("Étapes", "Steps"),
            Kind::Page => crate::tr!("Pages", "Pages"),
            Kind::Message => crate::tr!("Messages", "Messages"),
        }
    }

    /// The tint of its icons.
    fn color(self) -> Color32 {
        match self {
            Kind::Action => palette::ACCENT_LIGHT,
            Kind::Step => palette::TEAM_TESTS,
            Kind::Page => palette::TEXT_SECOND,
            Kind::Message => palette::TEAM_DEV,
        }
    }
}

/// The filters over the results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Only(Kind),
}

impl Filter {
    pub const ALL: [Filter; 5] = [
        Filter::All,
        Filter::Only(Kind::Action),
        Filter::Only(Kind::Step),
        Filter::Only(Kind::Page),
        Filter::Only(Kind::Message),
    ];

    fn label(self) -> &'static str {
        match self {
            Filter::All => crate::tr!("Tout", "All"),
            Filter::Only(k) => k.label(),
        }
    }

    /// The next filter (Tab), or the one before (Maj+Tab).
    fn step(self, back: bool) -> Filter {
        let n = Filter::ALL.len();
        let i = Filter::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Filter::ALL[if back { (i + n - 1) % n } else { (i + 1) % n }]
    }
}

/// What an action does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Command {
    /// Shows a screen of the navigation column.
    Go(Entry),
    NewPage,
    /// The debates, a filter of « Demander à l'IA ».
    Debates,
    /// The skills, in the settings.
    Skills,
    Settings,
    Trash,
    Sidebar,
    CopyLink,
    /// Adds a block of the "/" menu at the end of the page shown.
    Insert(slash::Item),
    /// Sends the query to the AI.
    Ask,
}

/// What a result opens.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Command(Command),
    /// A step, in its project's page.
    Step {
        project: String,
        step: String,
    },
    Page(String),
    /// A message of the inbox, by id.
    Inbox(String),
    /// A message of a project's team discussion.
    Chat {
        project: String,
    },
}

/// One result.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hit {
    pub kind: Kind,
    pub target: Target,
    pub title: String,
    /// Under the title, in grey (empty: nothing).
    pub detail: String,
    pub icon: Icon,
    /// The shortcut on the right (empty: none).
    pub key: String,
}

/// A group of results of one kind.
#[derive(Debug)]
pub(super) struct Group {
    pub kind: Kind,
    pub hits: Vec<Hit>,
}

/// What the palette shows for a query.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub groups: Vec<Group>,
    /// « Demander à … », after the groups: there is a query and an AI to ask.
    pub ask: Option<Hit>,
    /// The filter in force: « Actions » when the query starts with "/".
    pub filter: Filter,
    /// How many results of each kind the query finds (in `Kind::ALL`'s order); None with
    /// no query, where the filters list rather than find, and after "/", which only looks
    /// among the actions.
    pub counts: Option<[usize; 4]>,
}

impl Found {
    /// The rows, in order.
    pub fn rows(&self) -> Vec<&Hit> {
        self.groups
            .iter()
            .flat_map(|g| &g.hits)
            .chain(&self.ask)
            .collect()
    }
}

/// What the palette knows of the window around it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cx<'a> {
    /// A page is shown: its link can be copied.
    pub page_open: bool,
    /// The page shown takes new blocks (not a project's, a database, a file or read-only).
    pub writable: bool,
    /// The AI a question goes to.
    pub ai: Option<&'a str>,
}

/// A shortcut as this system writes it: « ⌘N » on macOS, « Ctrl+N » elsewhere.
fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

fn action(cmd: Command, title: &str, icon: Icon, key: String) -> Hit {
    Hit {
        kind: Kind::Action,
        target: Target::Command(cmd),
        title: title.to_string(),
        detail: String::new(),
        icon,
        key,
    }
}

/// The actions matching `q` (folded): the app's commands, then the "/" blocks.
fn actions(q: &str, cx: &Cx) -> Vec<Hit> {
    let mut all = vec![action(
        Command::NewPage,
        crate::tr!("Nouvelle page", "New page"),
        Icon::Compose,
        shortcut("N"),
    )];
    all.extend(
        Entry::ALL
            .into_iter()
            .map(|e| action(Command::Go(e), e.label(), e.icon(), String::new())),
    );
    all.push(action(
        Command::Debates,
        crate::tr!("Débats", "Debates"),
        Icon::Quote,
        String::new(),
    ));
    all.push(action(
        Command::Skills,
        crate::tr!("Skills", "Skills"),
        Icon::Library,
        String::new(),
    ));
    all.push(action(
        Command::Settings,
        crate::tr!("Réglages", "Settings"),
        Icon::Gear,
        shortcut(","),
    ));
    all.push(action(
        Command::Trash,
        crate::tr!("Corbeille", "Trash"),
        Icon::Trash,
        String::new(),
    ));
    all.push(action(
        Command::Sidebar,
        crate::tr!("Afficher ou masquer le volet", "Show or hide the side"),
        Icon::Sidebar,
        shortcut("\\"),
    ));
    if cx.page_open {
        all.push(action(
            Command::CopyLink,
            crate::tr!("Copier le lien de la page", "Copy the page's link"),
            Icon::Link,
            shortcut("L"),
        ));
    }
    let mut out: Vec<Hit> = all
        .into_iter()
        .filter(|h| q.is_empty() || fold(&h.title).contains(q))
        .collect();
    if cx.writable {
        // The "/" menu finds its blocks by their own words too (« h1 », « todo »…).
        out.extend(slash::matches(q).into_iter().map(|(item, hint)| {
            Hit {
                kind: Kind::Action,
                target: Target::Command(Command::Insert(item)),
                title: item.label().to_string(),
                detail: crate::tr!(
                    "Bloc ajouté à la fin de la page",
                    "Block added at the end of the page"
                )
                .to_string(),
                icon: item.icon(),
                key: hint.to_string(),
            }
        }));
    }
    out
}

/// The steps of every project matching `q` (folded); with no query, the open ones. Those in
/// progress first, then those to do, then those done.
fn steps(ws: &Workspace, q: &str) -> Vec<Hit> {
    let mut found: Vec<(StepStatus, Hit)> = vec![];
    for page in ws.projects() {
        let Some(pr) = &page.project else { continue };
        let name = page.display_title();
        for s in &pr.steps {
            let hit = if q.is_empty() {
                s.status != StepStatus::Done
            } else {
                fold(&s.title).contains(q)
            };
            if !hit {
                continue;
            }
            found.push((
                s.status,
                Hit {
                    kind: Kind::Step,
                    target: Target::Step {
                        project: page.id.clone(),
                        step: s.id.clone(),
                    },
                    title: s.title.clone(),
                    detail: format!("{name} · {}", s.status.label()),
                    icon: Icon::TodoList,
                    key: String::new(),
                },
            ));
        }
    }
    found.sort_by_key(|(st, _)| match st {
        StepStatus::Doing => 0,
        StepStatus::Todo => 1,
        StepStatus::Done => 2,
    });
    found.into_iter().map(|(_, h)| h).collect()
}

/// The pages matching `raw` as the old palette finds them, then those whose title matches
/// `q` (folded: « reunion » finds « Réunion »); with no query, the latest changed first.
fn pages(ws: &Workspace, raw: &str, q: &str) -> Vec<Hit> {
    let mut found = ws.search(raw);
    if q.is_empty() {
        found.sort_by_key(|(id, _)| std::cmp::Reverse(ws.page(id).map_or(0, |p| p.updated)));
    } else {
        let more: Vec<(String, String)> = ws
            .pages
            .iter()
            .filter(|p| !p.trashed && fold(&p.title).contains(q))
            .filter(|p| !found.iter().any(|(id, _)| *id == p.id))
            .map(|p| (p.id.clone(), String::new()))
            .collect();
        found.extend(more);
    }
    found
        .into_iter()
        .filter_map(|(id, snip)| {
            let p = ws.page(&id)?;
            let detail = if snip.is_empty() {
                p.parent
                    .as_deref()
                    .and_then(|pid| ws.page(pid))
                    .map(|par| crate::trf!("Dans {}", "In {}", par.display_title()))
                    .unwrap_or_default()
            } else {
                snip
            };
            let icon = if p.project.is_some() {
                Icon::Board
            } else if p.database.is_some() {
                Icon::Database
            } else {
                Icon::Page
            };
            Some(Hit {
                kind: Kind::Page,
                target: Target::Page(id),
                title: p.display_title(),
                detail,
                icon,
                key: String::new(),
            })
        })
        .collect()
}

/// What an inbox message is, in a word.
fn inbox_kind(kind: &str) -> &'static str {
    match kind {
        "question" => crate::tr!("Question", "Question"),
        "fin" => crate::tr!("Fin de session", "Session end"),
        "rapport" => crate::tr!("Rapport", "Report"),
        "erreur" => crate::tr!("Erreur", "Error"),
        crate::mentions::KIND => "Mention",
        crate::assignments::KIND => crate::tr!("Tâche", "Task"),
        crate::debate::TASK_KIND | crate::debate::DECIDE_KIND => crate::tr!("Débat", "Debate"),
        crate::preflight::known::KIND => crate::tr!("Sécurité", "Security"),
        _ => crate::tr!("Info", "Info"),
    }
}

/// The messages matching `q` (folded), the inbox's and the team discussions', newest first;
/// with no query, all of them.
fn messages(ws: &Workspace, q: &str) -> Vec<Hit> {
    let project = |id: &str| ws.page(id).map(|p| p.display_title());
    let mut found: Vec<(u64, Hit)> = vec![];
    for m in ws.inbox.iter().filter(|m| !m.being_sorted()) {
        if !q.is_empty() && !fold(&m.title).contains(q) && !fold(&m.text).contains(q) {
            continue;
        }
        let mut detail = inbox_kind(&m.kind).to_string();
        if let Some(name) = project(&m.project) {
            detail = format!("{detail} · {name}");
        }
        found.push((
            m.at,
            Hit {
                kind: Kind::Message,
                target: Target::Inbox(m.id.clone()),
                title: crate::richtext::one_line(&m.title, 90),
                detail,
                icon: Icon::Download,
                key: String::new(),
            },
        ));
    }
    for m in ws.chat.values() {
        if !q.is_empty() && !fold(&m.text).contains(q) && !fold(&m.author).contains(q) {
            continue;
        }
        let Some(page) = ws.page(&m.project).filter(|p| !p.trashed) else {
            continue;
        };
        let members = page.project.as_ref().map_or(&[][..], |p| &p.members[..]);
        found.push((
            m.at,
            Hit {
                kind: Kind::Message,
                target: Target::Chat {
                    project: m.project.clone(),
                },
                title: crate::richtext::one_line(&m.text, 90),
                detail: crate::trf!(
                    "{} · Discussion · {}",
                    "{} · Discussion · {}",
                    m.author_name(members),
                    page.display_title()
                ),
                icon: Icon::People,
                key: String::new(),
            },
        ));
    }
    found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    found.into_iter().map(|(_, h)| h).collect()
}

/// What the palette shows for `query` under `filter`.
pub(super) fn find(ws: &Workspace, query: &str, filter: Filter, cx: &Cx) -> Found {
    let (raw, filter, slash) = match query.trim_start().strip_prefix('/') {
        Some(rest) => (rest.trim(), Filter::Only(Kind::Action), true),
        None => (query.trim(), filter, false),
    };
    let q = fold(raw);
    let list = |k: Kind| match k {
        Kind::Action => actions(&q, cx),
        Kind::Step => steps(ws, &q),
        Kind::Page => pages(ws, raw, &q),
        Kind::Message => messages(ws, &q),
    };
    let mut lists: Vec<(Kind, Vec<Hit>)> = vec![];
    let counts = (!q.is_empty() && !slash).then(|| {
        let mut n = [0; 4];
        for (i, k) in Kind::ALL.into_iter().enumerate() {
            let l = list(k);
            n[i] = l.len();
            lists.push((k, l));
        }
        n
    });
    let wanted = |k: Kind| match filter {
        // With no query, « Tout » shows what can be done and the latest pages.
        Filter::All => !q.is_empty() || matches!(k, Kind::Action | Kind::Page),
        Filter::Only(only) => k == only,
    };
    let cap = if filter == Filter::All {
        PER_GROUP
    } else {
        MAX
    };
    let groups = Kind::ALL
        .into_iter()
        .filter(|k| wanted(*k))
        .filter_map(|k| {
            let mut hits = match lists.iter().position(|(lk, _)| *lk == k) {
                Some(i) => std::mem::take(&mut lists[i].1),
                None => list(k),
            };
            hits.truncate(cap);
            (!hits.is_empty()).then_some(Group { kind: k, hits })
        })
        .collect();
    let ask = cx.ai.filter(|_| !q.is_empty() && !slash).map(|ai| {
        let said = crate::richtext::one_line(query.trim(), 60);
        Hit {
            kind: Kind::Action,
            target: Target::Command(Command::Ask),
            title: crate::trf!("Demander à {ai} : « {said} »", "Ask {ai}: « {said} »"),
            detail: crate::tr!(
                "Elle lit tes pages et tes projets, sans rien changer.",
                "It reads your pages and projects, without changing anything."
            )
            .to_string(),
            icon: Icon::Sparkle,
            key: String::new(),
        }
    });
    Found {
        groups,
        ask,
        filter,
        counts,
    }
}

/// A key and what it does, in the footer.
fn key_hint(ui: &mut egui::Ui, key: &str, says: &str) {
    let p = ui.painter();
    let g = p.layout_no_wrap(key.into(), typo::semibold(11.0), palette::TEXT_SECOND);
    let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(10.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 4.0, palette::RAISED);
    ui.painter()
        .galley(r.center() - g.size() / 2.0, g, palette::TEXT_SECOND);
    ui.add_space(5.0);
    ui.label(
        RichText::new(says)
            .font(typo::text(12.0))
            .color(palette::TEXT_FAINT),
    );
    ui.add_space(12.0);
}

/// One result: its icon in a tinted square, its title and its detail, its shortcut on the
/// right (« ↵ » when chosen and it has none).
fn row(ui: &mut egui::Ui, hit: &Hit, selected: bool) -> egui::Response {
    let h = if hit.detail.is_empty() { ROW_H } else { ROW2_H };
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let r = rect.shrink2(egui::vec2(8.0, 1.0));
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 8.0, palette::RAISED);
    } else if resp.hovered() {
        p.rect_filled(r, 8.0, palette::CARD_HOVER);
    }
    let color = hit.kind.color();
    let ib = egui::Rect::from_center_size(
        egui::pos2(r.left() + 22.0, r.center().y),
        egui::Vec2::splat(26.0),
    );
    p.rect_filled(ib, 7.0, color.gamma_multiply(0.14));
    icons::paint(p, ib.shrink(5.0), hit.icon, color);
    let mut right = r.right() - 10.0;
    let key = if !hit.key.is_empty() {
        Some(hit.key.as_str())
    } else if selected {
        Some("↵")
    } else {
        None
    };
    if let Some(k) = key {
        let g = p.layout_no_wrap(k.into(), typo::semibold(11.0), palette::TEXT_SECOND);
        let kr = egui::Rect::from_min_size(
            egui::pos2(right - g.size().x - 10.0, r.center().y - 10.0),
            egui::vec2(g.size().x + 10.0, 20.0),
        );
        p.rect_filled(
            kr,
            5.0,
            if selected {
                palette::CARD
            } else {
                palette::RAISED
            },
        );
        p.galley(kr.center() - g.size() / 2.0, g, palette::TEXT_SECOND);
        right = kr.left() - 10.0;
    }
    let x = ib.right() + 12.0;
    let room = (right - x).max(40.0);
    let line = |text: &str, font: FontId, ink: Color32| {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_string(),
            egui::TextFormat::simple(font, ink),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let title = line(&hit.title, typo::medium(14.0), palette::TEXT);
    if hit.detail.is_empty() {
        ui.painter().galley(
            egui::pos2(x, r.center().y - title.size().y / 2.0),
            title,
            palette::TEXT,
        );
    } else {
        let detail = line(&hit.detail, typo::text(12.0), palette::TEXT_FAINT);
        let top = r.center().y - (title.size().y + 2.0 + detail.size().y) / 2.0;
        let th = title.size().y;
        ui.painter()
            .galley(egui::pos2(x, top), title, palette::TEXT);
        ui.painter()
            .galley(egui::pos2(x, top + th + 2.0), detail, palette::TEXT_FAINT);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &hit.title));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the person did in the palette this frame.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Out {
    /// A result opened (click, or Entrée on the chosen one).
    pub pick: Option<Target>,
    /// The query or the filter changed: the choice goes back to the first row.
    pub changed: bool,
}

/// The palette's content, in a window `WIDTH` wide: field, filters, groups and footer. Arrows
/// move `sel`, Tab and Maj+Tab change the filter, Entrée opens the chosen row.
pub(super) fn panel(
    ui: &mut egui::Ui,
    query: &mut String,
    filter: &mut Filter,
    sel: &mut usize,
    found: &Found,
    focus: bool,
) -> Out {
    let mut out = Out::default();
    let rows = found.rows();
    // Maj+Tab first: the plain Tab would take it too.
    let (back, next, up, down, enter) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::SHIFT, Key::Tab),
            i.consume_key(egui::Modifiers::NONE, Key::Tab),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::Enter),
        )
    });
    let mut moved = false;
    if down && !rows.is_empty() {
        *sel = (*sel + 1).min(rows.len() - 1);
        moved = true;
    }
    if up && *sel > 0 {
        *sel -= 1;
        moved = true;
    }
    if *sel >= rows.len().max(1) {
        *sel = 0;
    }
    if back || next {
        *filter = found.filter.step(back);
        if query.trim_start().starts_with('/') {
            *query = query.trim_start().trim_start_matches('/').to_string();
        }
        out.changed = true;
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    // The field.
    ui.horizontal(|ui| {
        ui.add_space(PAD + 2.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 48.0), egui::Sense::hover());
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(r.center(), egui::Vec2::splat(18.0)),
            Icon::Search,
            palette::TEXT_SECOND,
        );
        ui.add_space(10.0);
        let edit = ui.add(
            egui::TextEdit::singleline(query)
                .hint_text(faces::hint(ui, crate::tr!(
                    "Chercher une action, une étape, une page, un message…",
                    "Search an action, a step, a page, a message…"
                )))
                .font(typo::text(17.0))
                .text_color(palette::TEXT)
                .frame(egui::Frame::NONE)
                .desired_width(WIDTH - 2.0 * PAD - 90.0),
        );
        if focus || back || next {
            edit.request_focus();
        }
        if edit.changed() {
            out.changed = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(PAD);
            let g = ui.painter().layout_no_wrap(
                crate::tr!("Échap", "Esc").into(),
                typo::semibold(11.0),
                palette::TEXT_FAINT,
            );
            let (r, _) =
                ui.allocate_exact_size(g.size() + egui::vec2(10.0, 6.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 4.0, palette::RAISED);
            ui.painter()
                .galley(r.center() - g.size() / 2.0, g, palette::TEXT_FAINT);
        });
    });
    // The filters.
    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.vertical(|ui| {
            ui.set_width(WIDTH - 2.0 * PAD);
            let counts: Vec<Option<String>> = Filter::ALL
                .iter()
                .map(|f| match (f, found.counts) {
                    (Filter::Only(k), Some(n)) => {
                        let i = Kind::ALL.iter().position(|x| x == k).unwrap_or(0);
                        Some(n[i].to_string())
                    }
                    _ => None,
                })
                .collect();
            let tabs: Vec<kit::Tab<'_, Filter>> = Filter::ALL
                .iter()
                .zip(&counts)
                .map(|(f, c)| kit::Tab {
                    value: *f,
                    label: f.label(),
                    count: c.as_deref(),
                })
                .collect();
            let mut shown = found.filter;
            if kit::tabs(ui, &mut shown, &tabs).changed() {
                *filter = shown;
                if query.trim_start().starts_with('/') {
                    *query = query.trim_start().trim_start_matches('/').to_string();
                }
                out.changed = true;
            }
        });
    });
    ui.add_space(6.0);
    // The results.
    egui::ScrollArea::vertical()
        .id_salt("palette-results")
        .max_height(list_height(ui.ctx().viewport_rect()))
        .show(ui, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            if rows.is_empty() {
                let q = query.trim();
                let says = if q.is_empty() {
                    crate::tr!("Rien ici pour l'instant.", "Nothing here yet.").to_string()
                } else {
                    crate::trf!("Rien ne correspond à « {q} ».", "Nothing matches « {q} ».")
                };
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD + 4.0);
                    ui.label(
                        RichText::new(says)
                            .font(typo::text(13.5))
                            .color(palette::TEXT_FAINT),
                    );
                });
                ui.add_space(12.0);
            }
            let mut i = 0;
            let mut group = |ui: &mut egui::Ui,
                             head: &str,
                             hits: &mut dyn Iterator<Item = &Hit>| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(PAD + 4.0);
                    ui.label(
                        RichText::new(head.to_uppercase())
                            .font(typo::semibold(11.0))
                            .color(palette::TEXT_FAINT),
                    );
                });
                ui.add_space(4.0);
                for hit in hits {
                    let resp = row(ui, hit, i == *sel);
                    if i == *sel && moved {
                        resp.scroll_to_me(None);
                    }
                    if resp.hovered() && ui.input(|inp| inp.pointer.delta() != egui::Vec2::ZERO) {
                        *sel = i;
                    }
                    if resp.clicked() || (enter && i == *sel) {
                        out.pick = Some(hit.target.clone());
                    }
                    i += 1;
                }
            };
            for g in &found.groups {
                group(ui, g.kind.label(), &mut g.hits.iter());
            }
            if let Some(ask) = &found.ask {
                group(
                    ui,
                    crate::tr!("Demander à l'IA", "Ask the AI"),
                    &mut std::iter::once(ask),
                );
            }
            ui.add_space(6.0);
        });
    // The footer.
    let line = ui
        .allocate_exact_size(egui::vec2(WIDTH, 1.0), egui::Sense::hover())
        .0;
    ui.painter().rect_filled(line, 0.0, palette::BORDER);
    ui.add_space(9.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(PAD);
        key_hint(ui, "↑↓", crate::tr!("choisir", "choose"));
        key_hint(
            ui,
            crate::tr!("Entrée", "Enter"),
            crate::tr!("ouvrir", "open"),
        );
        key_hint(ui, "/", crate::tr!("commandes", "commands"));
        key_hint(ui, "Tab", crate::tr!("filtre suivant", "next filter"));
    });
    ui.add_space(9.0);
    out
}

impl NotesApp {
    /// What the palette needs to know of the window around it.
    fn palette_cx(&self) -> Cx<'static> {
        let page = (self.view == View::Page)
            .then_some(())
            .and(self.current.as_deref())
            .and_then(|id| self.ws.page(id))
            .filter(|p| !p.trashed);
        let writable = page.is_some_and(|p| {
            p.project.is_none()
                && p.database.is_none()
                && p.source.is_none()
                && !self.ws.is_locked(&p.id)
        });
        Cx {
            page_open: page.is_some(),
            writable,
            ai: self.ask_ai_name(),
        }
    }

    /// The palette, drawn over the veil of `search_window`. `close`: the
    /// veil was clicked or Échap pressed.
    pub(super) fn palette_window(
        &mut self,
        ctx: &egui::Context,
        shown: f32,
        mut close: bool,
        actions: &mut Vec<Action>,
    ) {
        let filter_id = egui::Id::unique("palette-filter");
        let mut filter: Filter = ctx.data(|d| d.get_temp(filter_id)).unwrap_or_default();
        let focus = std::mem::take(&mut self.search_focus);
        if focus {
            // Opened again: on everything.
            filter = Filter::All;
        }
        let cx = self.palette_cx();
        let found = find(&self.ws, &self.search_query, filter, &cx);
        let screen = ctx.viewport_rect();
        let top = top(screen) + 12.0 * (1.0 - shown);
        let mut out = Out::default();
        egui::Area::new(egui::Id::unique("palette-panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(egui::pos2(screen.center().x - WIDTH / 2.0, top))
            .show(ctx, |ui| {
                ui.multiply_opacity(shown);
                egui::Frame::new()
                    .fill(palette::CARD)
                    .stroke(egui::Stroke::new(1.0, palette::BORDER))
                    .corner_radius(14.0)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 18],
                        blur: 48,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        if self.search_ask.running || self.search_ask.answer.is_some() {
                            let t = tone(true);
                            ui.add_space(10.0);
                            search::answer_view(ui, &mut self.search_ask, &t);
                            return;
                        }
                        out = panel(
                            ui,
                            &mut self.search_query,
                            &mut filter,
                            &mut self.search_sel,
                            &found,
                            focus,
                        );
                    });
            });
        ctx.data_mut(|d| d.insert_temp(filter_id, filter));
        if out.changed {
            self.search_sel = 0;
            self.search_ask.answer = None;
        }
        if let Some(target) = out.pick
            && self.open_target(ctx, target, cx.ai, actions)
        {
            // Done: it opens empty next time.
            self.search_query.clear();
            close = true;
        }
        if std::mem::take(&mut self.search_ask.close) {
            self.search_ask.answer = None;
            close = true;
        }
        if close {
            self.search_open = false;
        }
    }

    /// Opens what a result points at. Returns whether the palette closes (not while the AI
    /// answers in it).
    fn open_target(
        &mut self,
        ctx: &egui::Context,
        target: Target,
        ai: Option<&str>,
        actions: &mut Vec<Action>,
    ) -> bool {
        match target {
            Target::Command(Command::Ask) => {
                let q = self.search_query.trim().to_string();
                self.start_ask(ctx, q, ai);
                return false;
            }
            Target::Command(Command::Go(e)) => self.go_to_entry(e, actions),
            Target::Command(Command::NewPage) => actions.push(Action::NewPage(None)),
            Target::Command(Command::Debates) => {
                self.leave_settings();
                self.show_debates();
            }
            Target::Command(Command::Skills) => self.show_skills(),
            Target::Command(Command::Settings) => self.open_settings(SettingsTab::Preferences),
            Target::Command(Command::Trash) => {
                self.leave_settings();
                self.view = View::Trash;
            }
            Target::Command(Command::Sidebar) => {
                self.ws.settings.sidebar_hidden = !self.ws.settings.sidebar_hidden
            }
            Target::Command(Command::CopyLink) => {
                if let Some(p) = self.current.as_ref().and_then(|c| self.ws.page(c)) {
                    ctx.copy_text(format!("orchestra://page/{}", p.id));
                    self.ack(crate::tr!("Lien copié.", "Link copied."));
                }
            }
            Target::Command(Command::Insert(item)) => self.palette_insert(item, actions),
            Target::Step { project, step } => {
                projects::show_steps(ctx, &project);
                projects::select_task(ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Target::Page(id) => actions.push(Action::Open(id)),
            Target::Inbox(id) => {
                if let Some(m) = self.ws.inbox.iter_mut().find(|m| m.id == id) {
                    m.read = true;
                    let (kind, page, project) = (m.kind.clone(), m.page.clone(), m.project.clone());
                    let debate = crate::debate::to_decide_told(m).map(str::to_string);
                    self.dirty_since.get_or_insert_with(Instant::now);
                    if let Some(debate) = debate {
                        self.leave_settings();
                        self.show_debate(debate);
                        return true;
                    }
                    if kind == crate::assignments::KIND {
                        projects::show_steps(ctx, &project);
                    } else if kind == crate::debate::TASK_KIND {
                        projects::show_steps(ctx, &project);
                        projects::show_new_task(ctx, &project);
                    }
                    // A question is answered in the inbox, where it opens.
                    if kind == "question" {
                        orch_ui::show_message(ctx, &id);
                    }
                    match page.filter(|p| !p.is_empty()) {
                        Some(p) if kind != "question" => actions.push(Action::Open(p)),
                        _ if kind != "question" && !project.is_empty() => {
                            actions.push(Action::Open(project))
                        }
                        _ => {
                            self.leave_settings();
                            self.view = View::Inbox;
                        }
                    }
                }
            }
            Target::Chat { project } => {
                actions.push(Action::Open(project));
                actions.push(Action::OpenDiscussion);
            }
        }
        true
    }

    /// Adds a block of the "/" menu at the end of the page shown, in its last line when that
    /// one is an empty paragraph, and writes in it.
    fn palette_insert(&mut self, item: slash::Item, actions: &mut Vec<Action>) {
        let Some(cur) = self.current.clone() else {
            return;
        };
        let Some(page) = self.ws.page_mut(&cur) else {
            return;
        };
        let reuse = page
            .blocks
            .last()
            .is_some_and(|b| b.kind == BlockKind::Paragraph && b.text.is_empty() && b.indent == 0);
        if !reuse {
            page.blocks.push(Block::new(BlockKind::Paragraph, ""));
        }
        let i = page.blocks.len() - 1;
        let mut b = page.blocks[i].clone();
        let (mut insert, mut new_focus) = (None, None);
        apply_item(&mut b, item, i, &cur, actions, &mut insert, &mut new_focus);
        let id = b.id.clone();
        page.blocks[i] = b;
        if let Some((at, nb)) = insert {
            page.blocks.insert(at.min(page.blocks.len()), nb);
        }
        page.touch();
        self.focus = new_focus.or(Some((id, None)));
        self.dirty_since.get_or_insert_with(Instant::now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// « Site » with three steps, a page « Notes de réunion », an inbox question and a
    /// message of the team discussion.
    fn workspace() -> Workspace {
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        // The tests' fonts have no emoji, the projects' own icon.
        ws.page_mut(&site).unwrap().icon = "S".into();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        for (title, status) in [
            ("Publier la version", StepStatus::Done),
            ("Écrire la page d'accueil", StepStatus::Todo),
            ("Relire la page des prix", StepStatus::Doing),
        ] {
            let id = pr.add_step(title, "moi");
            pr.set_step_status(&id, status);
        }
        ws.create_page("Notes de réunion", None);
        ws.inbox.push(crate::model::InboxMsg {
            id: "q1".into(),
            at: 10,
            kind: "question".into(),
            project: site.clone(),
            title: "Quelle page d'accueil garder ?".into(),
            ..Default::default()
        });
        ws.chat.insert(
            "c1".into(),
            crate::model::ChatMsg {
                id: "c1".into(),
                project: site,
                author: "Damien".into(),
                author_id: String::new(),
                text: "La page d'accueil est en ligne".into(),
                at: 20,
            },
        );
        ws
    }

    fn titles(f: &Found) -> Vec<(Kind, String)> {
        f.rows().iter().map(|h| (h.kind, h.title.clone())).collect()
    }

    #[test]
    fn a_query_finds_steps_pages_and_messages_grouped_by_kind() {
        let ws = workspace();
        let cx = Cx {
            ai: Some("Claude Code"),
            ..Default::default()
        };
        let f = find(&ws, "accueil", Filter::All, &cx);
        let kinds: Vec<Kind> = f.groups.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, [Kind::Step, Kind::Message]);
        assert_eq!(f.groups[0].hits[0].title, "Écrire la page d'accueil");
        assert_eq!(f.groups[0].hits[0].detail, "Site · À faire");
        // Newest first: the discussion's message, then the inbox's question.
        let msgs: Vec<&str> = f.groups[1].hits.iter().map(|h| h.title.as_str()).collect();
        assert_eq!(
            msgs,
            [
                "La page d'accueil est en ligne",
                "Quelle page d'accueil garder ?"
            ]
        );
        assert_eq!(f.counts, Some([0, 1, 0, 2]));
        // The question can still go to the AI, last.
        let ask = f.ask.as_ref().unwrap();
        assert_eq!(ask.target, Target::Command(Command::Ask));
        assert!(ask.title.contains("Claude Code"), "{}", ask.title);
        // Accents don't matter, and a page is found by its title.
        let f = find(&ws, "reunion", Filter::All, &cx);
        assert_eq!(titles(&f)[0], (Kind::Page, "Notes de réunion".into()));
    }

    #[test]
    fn the_steps_in_progress_come_first_and_done_ones_only_when_searched() {
        let ws = workspace();
        let f = find(&ws, "", Filter::Only(Kind::Step), &Cx::default());
        let t: Vec<String> = f.rows().iter().map(|h| h.title.clone()).collect();
        assert_eq!(t, ["Relire la page des prix", "Écrire la page d'accueil"]);
        let f = find(&ws, "page", Filter::Only(Kind::Step), &Cx::default());
        assert_eq!(f.rows().len(), 2);
        let f = find(&ws, "publier", Filter::Only(Kind::Step), &Cx::default());
        assert_eq!(f.rows()[0].detail, "Site · Terminé");
    }

    #[test]
    fn with_no_query_everything_shows_actions_and_latest_pages() {
        let ws = workspace();
        let f = find(&ws, "", Filter::All, &Cx::default());
        let kinds: Vec<Kind> = f.groups.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, [Kind::Action, Kind::Page]);
        assert!(f.groups.iter().all(|g| g.hits.len() <= PER_GROUP));
        assert_eq!(f.counts, None);
        assert!(f.ask.is_none());
        assert_eq!(f.groups[0].hits[0].title, "Nouvelle page");
        assert_eq!(f.groups[0].hits[0].key, shortcut("N"));
    }

    #[test]
    fn a_slash_looks_among_the_actions_and_the_blocks_of_a_page() {
        let ws = workspace();
        let page = Cx {
            page_open: true,
            writable: true,
            ai: Some("Claude Code"),
        };
        let f = find(&ws, "/titre", Filter::All, &page);
        assert_eq!(f.filter, Filter::Only(Kind::Action));
        assert!(f.ask.is_none(), "a command is no question");
        assert_eq!(f.counts, None);
        let t: Vec<String> = f.rows().iter().map(|h| h.title.clone()).collect();
        assert_eq!(t, ["Titre 1", "Titre 2", "Titre 3"]);
        assert_eq!(f.rows()[0].key, "#");
        assert_eq!(
            f.rows()[0].target,
            Target::Command(Command::Insert(slash::Item::Block(BlockKind::Heading1)))
        );
        // No block where one can't write; the screens are always there.
        let f = find(&ws, "/", Filter::All, &Cx::default());
        assert!(
            f.rows()
                .iter()
                .all(|h| !matches!(h.target, Target::Command(Command::Insert(_))))
        );
        assert!(
            f.rows()
                .iter()
                .any(|h| h.target == Target::Command(Command::Go(Entry::Tasks)))
        );
        assert!(
            f.rows()
                .iter()
                .all(|h| h.target != Target::Command(Command::CopyLink))
        );
        let f = find(&ws, "/", Filter::All, &page);
        assert!(
            f.rows()
                .iter()
                .any(|h| h.target == Target::Command(Command::CopyLink))
        );
    }

    /// They have no entry in the column any more: the palette still leads to them, once.
    #[test]
    fn the_skills_and_the_debates_are_found_though_the_column_has_no_entry_for_them() {
        for (q, title, command) in [
            ("skills", "Skills", Command::Skills),
            ("/", "Skills", Command::Skills),
            ("débats", "Débats", Command::Debates),
            ("/", "Débats", Command::Debates),
        ] {
            let f = find(&workspace(), q, Filter::All, &Cx::default());
            let rows = f.rows();
            let found: Vec<_> = rows.iter().filter(|h| h.title == title).collect();
            assert_eq!(found.len(), 1, "{q}");
            assert_eq!(found[0].target, Target::Command(command));
        }
    }

    #[test]
    fn tab_changes_the_filter_and_shift_tab_goes_back() {
        assert_eq!(Filter::All.step(false), Filter::Only(Kind::Action));
        assert_eq!(Filter::All.step(true), Filter::Only(Kind::Message));
        assert_eq!(Filter::Only(Kind::Message).step(false), Filter::All);
    }

    struct State {
        ready: bool,
        ws: Workspace,
        query: String,
        filter: Filter,
        sel: usize,
        out: Vec<Target>,
    }

    fn harness(query: &str) -> Harness<'static, State> {
        let mut h = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, s: &mut State| {
                if !s.ready {
                    crate::app::setup_fonts(ui.ctx());
                    s.ready = true;
                    return;
                }
                let cx = Cx {
                    ai: Some("Claude Code"),
                    ..Default::default()
                };
                let found = find(&s.ws, &s.query, s.filter, &cx);
                let out = panel(ui, &mut s.query, &mut s.filter, &mut s.sel, &found, false);
                if out.changed {
                    s.sel = 0;
                }
                s.out.extend(out.pick);
            },
            State {
                ready: false,
                ws: workspace(),
                query: query.into(),
                filter: Filter::All,
                sel: 0,
                out: vec![],
            },
        );
        h.run();
        h
    }

    #[test]
    fn the_window_starts_110_points_down_or_higher_in_a_low_window() {
        let screen = |h: f32| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, h));
        for h in [700.0, 900.0, 1080.0, 1600.0] {
            assert_eq!(top(screen(h)), 110.0, "{h}");
            assert_eq!(list_height(screen(h)), LIST_H, "{h}");
        }
        // Lower: all of it still shows.
        for h in [640.0, 560.0, crate::model::original::MIN_WINDOW_HEIGHT] {
            let s = screen(h);
            assert!(top(s) < 110.0 && top(s) >= EDGE, "{h}");
            assert!(top(s) + CHROME_H + list_height(s) <= h - EDGE, "{h}");
        }
    }

    /// `CHROME_H` is what surrounds the results, at the usual size and in the lowest window.
    #[test]
    fn a_full_list_fits_the_height_counted_for_it() {
        for h in [900.0, crate::model::original::MIN_WINDOW_HEIGHT] {
            let mut t = Harness::builder().with_size([700.0, h]).build_ui_state(
                |ui, s: &mut (bool, f32)| {
                    if !s.0 {
                        crate::app::setup_fonts(ui.ctx());
                        s.0 = true;
                        return;
                    }
                    let cx = Cx {
                        page_open: true,
                        writable: true,
                        ai: None,
                    };
                    let found = find(&workspace(), "/", Filter::All, &cx);
                    let (mut q, mut f, mut sel) = ("/".to_string(), Filter::All, 0);
                    s.1 = ui
                        .scope(|ui| panel(ui, &mut q, &mut f, &mut sel, &found, false))
                        .response
                        .rect
                        .height();
                },
                (false, 0.0),
            );
            t.run();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, h));
            // The border adds a point above and below.
            let around = t.state().1 + 2.0 - list_height(screen);
            assert!(
                around <= CHROME_H && around > CHROME_H - 12.0,
                "{h}: {around}"
            );
        }
    }

    #[test]
    fn the_palette_shows_its_filters_groups_and_footer() {
        let h = harness("accueil");
        for f in ["Tout", "Actions 0", "Étapes 1", "Pages 0", "Messages 2"] {
            h.get_by_label(f);
        }
        h.get_by_label_contains("ÉTAPES");
        h.get_by_label_contains("MESSAGES");
        h.get_by_label("Écrire la page d'accueil");
        h.get_by_label_contains("Demander à Claude Code");
        for k in ["choisir", "ouvrir", "commandes"] {
            h.get_by_label(k);
        }
    }

    #[test]
    fn arrows_choose_and_enter_opens() {
        let mut h = harness("accueil");
        h.key_press(Key::ArrowDown);
        h.run();
        assert_eq!(h.state().sel, 1);
        h.key_press(Key::Enter);
        h.run();
        assert_eq!(
            h.state().out,
            [Target::Chat {
                project: h.state().ws.projects()[0].id.clone()
            }]
        );
    }

    #[test]
    fn a_click_on_a_filter_narrows_the_results() {
        let mut h = harness("accueil");
        h.get_by_label("Messages 2").click();
        h.run();
        h.run();
        assert_eq!(h.state().filter, Filter::Only(Kind::Message));
        assert!(h.query_by_label("Écrire la page d'accueil").is_none());
        h.get_by_label("Quelle page d'accueil garder ?").click();
        h.run();
        assert_eq!(h.state().out, [Target::Inbox("q1".into())]);
    }
}
