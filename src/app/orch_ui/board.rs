//! The screen « Sessions IA »: one card per session at work or suspended (its team's stripe, its state, its AI,
//! what it is on, its budget, what the AI is doing, Regarder, Reprendre, Arrêter), the
//! reserve of each subscription with the part kept for the person hatched, the projects
//! ready to start, and the rules common to every session.

use super::*;
use crate::app::icons::{self, Icon};
use crate::app::parts::kit;
use crate::app::parts::kit::menu::{self, Item, Menu};
use crate::app::style::{palette, typo};

mod changes;
mod follow;

pub(in crate::app) use follow::Writable;

/// The screen's widest.
const MAX_W: f32 = 1080.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// The narrowest a session's card gets before there is one card less per row.
const CARD_MIN_W: f32 = 300.0;
/// Below this width, « Réserve » and « Prêts à lancer » go one under the other.
const TWO_COLS_W: f32 = 2.0 * CARD_MIN_W + GAP;
/// Below this width, « Réglages des sessions » goes under the title.
const HEAD_ONE_ROW_W: f32 = 480.0;
/// The team's stripe on the left of a session's card.
const STRIPE_W: f32 = 3.0;
/// A bar's thickness.
const BAR_H: f32 = 6.0;
/// The projects listed in « Prêts à lancer », the others counted.
const READY_MAX: usize = 5;
/// The AI's chip on a card.
const CHIP: f32 = 22.0;

/// Where a session stands, as its card says it.
#[derive(Clone, Debug, PartialEq)]
enum State {
    /// At work: « Tour 3 », « Démarre »…
    Working(String),
    /// At work, paused by hand once its turn is over.
    Pausing,
    /// Waiting for the person.
    Paused(Wait),
    /// Asked to stop: it finishes its turn and writes its summary.
    Stopping,
    /// Stopped by a quota, starts again by itself at `resume_at` (ms) if `again` is Ok.
    Suspended {
        resume_at: u64,
        again: Result<(), String>,
    },
}

impl State {
    fn color(&self) -> Color32 {
        match self {
            State::Working(_) => palette::DONE,
            State::Pausing | State::Paused(_) | State::Suspended { .. } => palette::BLOCKED,
            State::Stopping => palette::TEXT_FAINT,
        }
    }

    fn label(&self) -> String {
        match self {
            State::Working(s) => capitalized(s),
            State::Pausing => crate::tr!("Pause après ce tour", "Pausing after this turn").into(),
            State::Paused(_) => crate::tr!("En pause", "Paused").into(),
            State::Stopping => crate::tr!("S'arrête", "Stopping").into(),
            State::Suspended { .. } => crate::tr!("Suspendue", "Suspended").into(),
        }
    }
}

/// « tour 3 » → « Tour 3 ».
fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// What a session's card shows, read before drawing.
#[derive(Clone, Debug)]
struct SessionCard {
    /// The live session's id; for a suspended one, its record's.
    run: String,
    /// The project's page.
    project: String,
    project_name: String,
    /// The step it is on, else « Tout le projet ».
    title: String,
    agent: Agent,
    /// « opus · Prudent · ∞ sans fin », what tells it apart besides its AI.
    detail: String,
    /// The team's colour, once steps have a team (`choice::step_team`).
    team: Option<Color32>,
    state: State,
    /// Its budget's use, 0..1, and the words under the bar; None for a suspended one.
    budget: Option<(f32, String)>,
    /// What the AI is doing, or what it waits for.
    doing: String,
    /// Under `doing`: the question it waits on, its last output, why it stops.
    more: String,
    /// When it started (ms).
    since: u64,
    /// Its copy started from a known commit: what it changed can be read.
    changes: bool,
}

/// What a click on a card asks for.
#[derive(Clone, Debug, PartialEq)]
enum Click {
    Watch(String),
    Hide,
    /// The files it changed, on its own screen.
    Changes(String),
    /// « Mettre en pause », once the turn under way is over.
    Pause(String),
    /// Out of a pause, or the pause asked for no longer is.
    Resume(String),
    Stop(String),
    ForceStop(String),
    /// « Répondre » to the question it waits on: the inbox.
    Answer,
    CancelResume(String),
    OpenProject(String),
}

/// A session's budget on its bar: how far it went towards where it stops (0..1), and the
/// figures in words. With the 5-hour window's figure (`window`), from what was used before
/// it to where it stops; without, its share of its own budget.
fn budget(
    pct: f32,
    limit: f32,
    ceiling: Option<f32>,
    window: Option<f32>,
    global: f32,
) -> (f32, String) {
    match window {
        Some(w) => {
            let b = window_bar(w, pct, limit, ceiling, global);
            let room = b.stop - b.before;
            let frac = if room > 0.0 {
                (b.window - b.before) / room
            } else {
                1.0
            };
            (
                frac.clamp(0.0, 1.0),
                crate::trf!(
                    "{} % pris · arrêt à {:.0} % de la fenêtre de 5 h",
                    "{} % taken · stops at {:.0} % of the 5-hour window",
                    crate::i18n::dec1(pct),
                    b.stop
                ),
            )
        }
        None => (
            (pct / limit.max(0.1)).clamp(0.0, 1.0),
            crate::trf!(
                "{} % pris sur {:.0} %",
                "{} % taken of {:.0} %",
                crate::i18n::dec1(pct),
                limit
            ),
        ),
    }
}

/// What a paused session waits for, in a few words (`Wait::label` says it all, on hover).
fn wait_short(w: Wait) -> &'static str {
    match w {
        Wait::Trust => crate::tr!(
            "Claude Code demande si le dossier est sûr",
            "Claude Code asks whether the folder is safe"
        ),
        Wait::Permission => crate::tr!(
            "Claude Code demande une autorisation",
            "Claude Code asks for a permission"
        ),
        Wait::Silent => crate::tr!(
            "L'IA ne répond plus depuis 3 min",
            "The AI hasn't answered for 3 min"
        ),
        Wait::Question => crate::tr!(
            "Attend ta réponse à sa question",
            "Waits for your answer to its question"
        ),
        Wait::Hand => crate::tr!(
            "Tu l'as mise en pause : « Reprendre » relance l'IA",
            "You paused it: « Resume » sends the AI on"
        ),
    }
}

/// « Reprendre », the main button when the pause is by hand: nothing else to answer.
fn resume_button(ui: &mut egui::Ui, w: Wait) -> bool {
    let by_hand = w == Wait::Hand;
    kit::button(ui, crate::tr!("Reprendre", "Resume"), by_hand)
        .on_hover_text(if by_hand {
            crate::tr!(
                "L'IA repart où elle en était",
                "The AI goes on from where it was"
            )
        } else {
            crate::tr!(
                "L'IA repart ; une question restée à l'écran est refusée",
                "The AI goes on; a question still on the screen is refused"
            )
        })
        .clicked()
}

/// « Mettre en pause » for a session at work, « Annuler la pause » while its turn ends;
/// nothing in the other states.
fn pause_button(ui: &mut egui::Ui, c: &SessionCard) -> Option<Click> {
    match c.state {
        State::Working(_) => kit::button(ui, crate::tr!("Mettre en pause", "Pause"), false)
            .on_hover_text(crate::tr!(
                "Finit le tour en cours, puis attend « Reprendre »",
                "Finishes the current turn, then waits for « Resume »"
            ))
            .clicked()
            .then(|| Click::Pause(c.run.clone())),
        State::Pausing => kit::button(ui, crate::tr!("Annuler la pause", "Cancel the pause"), false)
            .on_hover_text(crate::tr!(
                "La session continue après ce tour",
                "The session goes on after this turn"
            ))
            .clicked()
            .then(|| Click::Resume(c.run.clone())),
        _ => None,
    }
}

/// The « … » of a session's card, and its menu. Tied to the session rather than to the
/// button: a card that moves while its menu is open keeps it.
fn session_menu(ui: &mut egui::Ui, c: &SessionCard, watched: bool) -> Option<Click> {
    let name = crate::trf!("Actions de la session : {}", "Session actions: {}", c.title);
    let more = icons::button(ui, Icon::More, CHIP, palette::TEXT_SECOND, palette::RAISED, &name);
    more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let popup = egui::Popup::menu(&more).id(egui::Id::unique(("session-menu", &c.run)));
    menu::show_in(popup, |m| session_rows(m, c, watched)).and_then(|r| r.inner)
}

/// The rows of a session's menu. The ways to take a session up again elsewhere stay on the
/// past ones: this one runs in Orchestra's own terminal.
fn session_rows(m: &mut Menu, c: &SessionCard, watched: bool) -> Option<Click> {
    let mut click = None;
    let run = || c.run.clone();
    let project = Item::new(crate::tr!("Ouvrir le projet", "Open the project"));
    if let State::Suspended { .. } = c.state {
        if m.item(project.icon(Icon::Page)) {
            click = Some(Click::OpenProject(c.project.clone()));
        }
        m.separator();
        let label = crate::tr!("Annuler la reprise", "Cancel the restart");
        let help = crate::tr!(
            "La session ne repartira pas d'elle-même",
            "The session won't start again by itself"
        );
        if m.item(Item::new(label).help(help).danger()) {
            click = Some(Click::CancelResume(c.project.clone()));
        }
        return click;
    }
    let (watch, then) = if watched {
        (crate::tr!("Masquer", "Hide"), Click::Hide)
    } else {
        (crate::tr!("Regarder", "Watch"), Click::Watch(run()))
    };
    if m.item(Item::new(watch).icon(Icon::Search)) {
        click = Some(then);
    }
    let turn = match c.state {
        State::Working(_) => Some((
            crate::tr!("Mettre en pause", "Pause"),
            crate::tr!(
                "Finit le tour en cours, puis attend « Reprendre »",
                "Finishes the current turn, then waits for « Resume »"
            ),
            Click::Pause(run()),
        )),
        State::Pausing => Some((
            crate::tr!("Annuler la pause", "Cancel the pause"),
            crate::tr!(
                "La session continue après ce tour",
                "The session goes on after this turn"
            ),
            Click::Resume(run()),
        )),
        State::Paused(_) => Some((
            crate::tr!("Reprendre", "Resume"),
            crate::tr!(
                "L'IA repart où elle en était",
                "The AI goes on from where it was"
            ),
            Click::Resume(run()),
        )),
        State::Stopping | State::Suspended { .. } => None,
    };
    if let Some((label, help, then)) = turn
        && m.item(Item::new(label).help(help))
    {
        click = Some(then);
    }
    let changes = Item::new(crate::tr!("Voir les changements", "See the changes"));
    if c.changes && m.item(changes.icon(Icon::Code)) {
        click = Some(Click::Changes(run()));
    }
    m.separator();
    if m.item(project.icon(Icon::Page)) {
        click = Some(Click::OpenProject(c.project.clone()));
    }
    m.separator();
    let (label, question, yes, then) = if c.state == State::Stopping {
        (
            crate::tr!("Forcer l'arrêt", "Force stop"),
            crate::tr!(
                "Fermer l'IA tout de suite, sans compte rendu ?",
                "Close the AI right away, without a summary?"
            ),
            crate::tr!("Forcer", "Force"),
            Click::ForceStop(run()),
        )
    } else {
        (
            crate::tr!("Arrêter la session", "Stop the session"),
            crate::tr!(
                "Arrêter cette session ? L'IA finit le tour en cours et écrit son compte rendu.",
                "Stop this session? The AI finishes the current turn and writes its summary."
            ),
            crate::tr!("Arrêter", "Stop"),
            Click::Stop(run()),
        )
    };
    if m.confirm(Item::new(label).icon(Icon::Close).danger(), question, yes) {
        click = Some(then);
    }
    click
}

/// A project ready for a session: a folder, open steps an AI of this computer may take, and
/// no session on it.
#[derive(Clone, Debug, PartialEq)]
struct Ready {
    id: String,
    name: String,
    open: usize,
    next: String,
}

/// The projects of `pages` ready for a session, in their order; `busy`: the projects with a
/// session running or suspended.
fn ready_projects(
    pages: &[&crate::model::Page],
    busy: &[&str],
    computer: &str,
    person: &str,
    now: u64,
) -> Vec<Ready> {
    pages
        .iter()
        .filter(|p| !busy.contains(&p.id.as_str()))
        .filter_map(|p| {
            let pr = p.project.as_ref()?;
            if pr.folder.trim().is_empty() {
                return None;
            }
            let open: usize = pr
                .launch_plan(computer, person, now)
                .iter()
                .map(|(_, n)| n)
                .sum();
            if open == 0 {
                return None;
            }
            let next = pr
                .next_step_as(computer, Some(person), now)
                .map(|s| s.title.clone())
                .unwrap_or_default();
            Some(Ready {
                id: p.id.clone(),
                name: format!("{} {}", p.icon, p.title).trim().to_string(),
                open,
                next,
            })
        })
        .collect()
}

/// One subscription in « Réserve des abonnements ».
#[derive(Clone, Debug, PartialEq)]
struct Subscription {
    agent: Agent,
    /// « Claude Code », « Claude Code · travail ».
    name: String,
    /// The week's use (the month's for an AI measured on its month).
    used: Measure,
    /// What is kept for the person, at the end of the bar (%).
    keep: f32,
    monthly: bool,
    /// When the window starts again (ms).
    reset: Option<u64>,
    /// The tools that use it, when there are several or another than its own, each with the
    /// tokens it took over the window's length (None: not known).
    tools: Vec<(Agent, Option<u64>)>,
}

impl Subscription {
    fn days(&self) -> u64 {
        if self.monthly { 30 } else { 7 }
    }
}

/// The AI whose own subscription is the one behind this provider of OpenCode, and its name.
fn owner_of(provider: &str) -> Option<(Agent, &'static str)> {
    match provider {
        "openai" => Some((Agent::Codex, "ChatGPT")),
        "github-copilot" => Some((Agent::Copilot, "GitHub Copilot")),
        "anthropic" => Some((Agent::ClaudeCode, "Claude")),
        _ => None,
    }
}

/// OpenCode has no subscription of its own: its row gives way to those it works on
/// (`providers`), one row each. The figure of a row is its subscription's, whatever the tool;
/// an added account's row is left alone, OpenCode being taken to use the usual one.
fn share_subscriptions(
    subs: &mut Vec<Subscription>,
    providers: &[String],
    keep_of: impl Fn(Agent) -> f32,
    tokens: impl Fn(Agent, Option<&str>, u64) -> Option<u64>,
) {
    if providers.is_empty() {
        return;
    }
    subs.retain(|s| s.agent != Agent::OpenCode);
    for p in providers {
        let owner = owner_of(p);
        // The usual account's comes first (`subscriptions`).
        let known = owner.and_then(|(a, _)| subs.iter().position(|s| s.agent == a));
        let monthly = matches!(owner, Some((Agent::Copilot, _)));
        let i = known.unwrap_or_else(|| {
            subs.push(Subscription {
                agent: Agent::OpenCode,
                name: String::new(),
                used: Measure::Off,
                keep: keep_of(owner.map_or(Agent::OpenCode, |(a, _)| a)),
                monthly,
                reset: None,
                tools: vec![],
            });
            subs.len() - 1
        });
        let s = &mut subs[i];
        s.name = owner.map_or(crate::catalog::provider_label(p), |(_, n)| n).to_string();
        let days = s.days();
        if known.is_some() {
            s.tools.push((s.agent, tokens(s.agent, None, days)));
        }
        s.tools.push((Agent::OpenCode, tokens(Agent::OpenCode, Some(p), days)));
    }
}

/// « Codex 1,2 M + OpenCode 300 k = 1,5 M jetons sur 7 jours ».
fn tools_line(s: &Subscription) -> String {
    use crate::sessions::human_tokens;
    let each: Vec<String> = s
        .tools
        .iter()
        .map(|(a, n)| match n {
            Some(n) => format!("{} {}", a.short_name(), human_tokens(*n)),
            None => a.short_name().to_string(),
        })
        .collect();
    let known: Vec<u64> = s.tools.iter().filter_map(|(_, n)| *n).collect();
    let days = s.days();
    let each = each.join(" + ");
    if known.is_empty() {
        return crate::trf!("Utilisé par {each}", "Used by {each}");
    }
    let all = if known.len() == s.tools.len() && known.len() > 1 {
        format!(" = {}", human_tokens(known.iter().sum()))
    } else {
        String::new()
    };
    crate::trf!("{each}{all} jetons sur {days} jours", "{each}{all} tokens over {days} days")
}

/// The tokens `agent` took in its sessions of the last `days` days, on the models of `provider`
/// for OpenCode; None: Orchestra doesn't read its conversations' tokens.
fn tokens_of(
    sessions: &[crate::sessions::SessionInfo],
    agent: Agent,
    provider: Option<&str>,
    now: u64,
    days: u64,
) -> Option<u64> {
    use crate::sessions::Tool;
    let tool = match agent {
        Agent::ClaudeCode => Tool::ClaudeCode,
        Agent::Codex => Tool::Codex,
        Agent::OpenCode => Tool::OpenCode,
        _ => return None,
    };
    let since = now.saturating_sub(days * 86_400_000);
    let counted = sessions.iter().filter(|s| {
        let on = s.model.split('/').next();
        s.tool == tool && s.last_activity >= since && (provider.is_none() || on == provider)
    });
    Some(counted.map(|s| s.tokens.billed).sum())
}

/// The share of a bar where the AIs stop: what is kept for the person starts there.
fn kept_from(keep: f32) -> f32 {
    ((100.0 - keep) / 100.0).clamp(0.0, 1.0)
}

/// An AI's colour on a chip.
fn ai_color(a: Agent) -> Color32 {
    palette::ai(a.ai())
}

/// A bar `frac` full, in `color` (orange once past 85 %).
fn bar(ui: &mut egui::Ui, frac: f32, color: Color32) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, BAR_H), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, BAR_H / 2.0, palette::RAISED);
    let frac = frac.clamp(0.0, 1.0);
    if frac > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * frac, BAR_H));
        let color = if frac > 0.85 { palette::BLOCKED } else { color };
        p.rect_filled(fill, BAR_H / 2.0, color);
    }
    resp
}

/// Thin diagonal lines over `rect`: the part of a bar kept for the person.
fn hatch(p: &egui::Painter, rect: egui::Rect, color: Color32) {
    let p = p.with_clip_rect(rect);
    let step = 4.0;
    let h = rect.height();
    let mut x = rect.left() - h;
    while x < rect.right() {
        p.line_segment(
            [egui::pos2(x, rect.bottom()), egui::pos2(x + h, rect.top())],
            egui::Stroke::new(1.0, color),
        );
        x += step;
    }
}

/// The left stripe of a session's card, in its team's colour (grey with none).
fn stripe(ui: &egui::Ui, card: egui::Rect, color: Option<Color32>) {
    let r = egui::Rect::from_min_max(
        egui::pos2(card.left() + 1.0, card.top() + kit::CARD_ROUND),
        egui::pos2(card.left() + 1.0 + STRIPE_W, card.bottom() - kit::CARD_ROUND),
    );
    ui.painter()
        .rect_filled(r, STRIPE_W / 2.0, color.unwrap_or(palette::RAISED));
}

/// Words in `font` and `color`, wrapped.
fn words(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap())
}

/// Words on `lines` lines at most, cut with « … », the whole on hover.
fn cut(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, lines: usize) {
    let mut job =
        egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: lines,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let cut = g.elided;
    let r = ui.add(egui::Label::new(g).selectable(false));
    if cut {
        r.on_hover_text(text);
    }
}

/// The team of the step a session is on: none until steps carry their team (see the step
/// « Équipes : rattacher une étape à une équipe »).
fn team_color(_: &crate::project::Step) -> Option<Color32> {
    None
}

/// One session's card; `watched`: its terminal is open under the cards. `height`: the card
/// is drawn at least that tall, so the cards of a row line up. Also gives the height its
/// content takes, for the next frame's `height`.
fn session_card(
    ui: &mut egui::Ui,
    c: &SessionCard,
    watched: bool,
    height: f32,
    now: u64,
) -> (Option<Click>, f32) {
    let mut click = None;
    let mut natural = 0.0;
    let r = kit::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let top = ui.cursor().top();
        // Before the content: egui counts a minimum height from the cursor.
        ui.set_min_height(height);
        // State, duration, and the AI's chip on the right.
        ui.horizontal(|ui| {
            let label = c.state.label();
            kit::status_dot(ui, c.state.color(), &label);
            ui.label(
                RichText::new(&label)
                    .font(typo::semibold(typo::CAPTION))
                    .color(c.state.color()),
            );
            if !matches!(c.state, State::Suspended { .. }) && c.since > 0 {
                ui.label(
                    RichText::new(crate::trf!(
                        "depuis {}",
                        "for {}",
                        crate::usage::left_text(now.saturating_sub(c.since))
                    ))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                click = session_menu(ui, c, watched);
                kit::member_chip(
                    ui,
                    &kit::Member {
                        name: c.agent.label(),
                        ai: Some(ai_color(c.agent)),
                    },
                    CHIP,
                );
            });
        });
        cut(ui, &c.title, typo::semibold(15.0), palette::TEXT, 2);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let link = ui
                .add(
                    egui::Label::new(
                        RichText::new(&c.project_name)
                            .font(typo::medium(typo::CAPTION))
                            .color(palette::ACCENT_LIGHT),
                    )
                    .truncate()
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::tr!("Ouvrir le projet", "Open the project"));
            if link.clicked() {
                click = Some(Click::OpenProject(c.project.clone()));
            }
            let detail = if c.detail.is_empty() {
                c.agent.label().to_string()
            } else {
                format!("{} · {}", c.agent.label(), c.detail)
            };
            ui.add(
                egui::Label::new(
                    RichText::new(format!("· {detail}"))
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                )
                .truncate(),
            );
        });
        if let Some((frac, words_under)) = &c.budget {
            bar(ui, *frac, palette::ACCENT).on_hover_text(crate::tr!(
                "Ce que la session a pris de sa part de l'abonnement, jusqu'où elle s'arrête.",
                "What the session took of its share of the subscription, up to where it stops."
            ));
            ui.label(
                RichText::new(words_under)
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
        }
        // What the AI is doing.
        let doing_color = match c.state {
            State::Paused(_) | State::Suspended { .. } => palette::BLOCKED,
            _ => palette::TEXT_SECOND,
        };
        let doing = ui
            .scope(|ui| cut(ui, &c.doing, typo::text(13.0), doing_color, 2))
            .response;
        if let State::Paused(w) = c.state {
            doing.on_hover_text(w.label());
        }
        if !c.more.is_empty() {
            cut(ui, &c.more, typo::text(typo::CAPTION), palette::TEXT_FAINT, 3);
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            match &c.state {
                State::Suspended { .. } => {
                    if kit::button(ui, crate::tr!("Annuler la reprise", "Cancel the restart"), false)
                        .on_hover_text(crate::tr!(
                            "La session ne repartira pas d'elle-même",
                            "The session won't start again by itself"
                        ))
                        .clicked()
                    {
                        click = Some(Click::CancelResume(c.project.clone()));
                    }
                }
                state => {
                    if let State::Paused(w) = state {
                        let (text, what) = match Unblock::of_wait(*w, &c.run) {
                            Unblock::Answer => (crate::tr!("Répondre", "Answer"), Click::Answer),
                            _ => (
                                crate::tr!("Ouvrir le terminal", "Open the terminal"),
                                Click::Watch(c.run.clone()),
                            ),
                        };
                        if *w != Wait::Hand
                            && !(watched && what != Click::Answer)
                            && kit::button(ui, text, true).clicked()
                        {
                            click = Some(what);
                        }
                        if resume_button(ui, *w) {
                            click = Some(Click::Resume(c.run.clone()));
                        }
                    }
                    let watch = if watched {
                        crate::tr!("Masquer", "Hide")
                    } else {
                        crate::tr!("Regarder", "Watch")
                    };
                    // « Ouvrir le terminal » or « Répondre » is there instead.
                    let paused_unwatched =
                        matches!(state, State::Paused(w) if *w != Wait::Hand) && !watched;
                    if !paused_unwatched && kit::button(ui, watch, false).clicked() {
                        click = Some(if watched {
                            Click::Hide
                        } else {
                            Click::Watch(c.run.clone())
                        });
                    }
                    if let Some(k) = pause_button(ui, c) {
                        click = Some(k);
                    }
                    if *state == State::Stopping {
                        if kit::button(ui, crate::tr!("Forcer l'arrêt", "Force stop"), false)
                            .on_hover_text(crate::tr!(
                                "Ferme l'IA tout de suite, sans compte rendu",
                                "Closes the AI right away, without a summary"
                            ))
                            .clicked()
                        {
                            click = Some(Click::ForceStop(c.run.clone()));
                        }
                    } else if kit::button(ui, crate::tr!("Arrêter", "Stop"), false)
                        .on_hover_text(crate::tr!(
                            "Finit le tour en cours, écrit le compte rendu, puis s'arrête",
                            "Finishes the current turn, writes the summary, then stops"
                        ))
                        .clicked()
                    {
                        click = Some(Click::Stop(c.run.clone()));
                    }
                }
            }
        });
        natural = ui.cursor().top() - ui.spacing().item_spacing.y - top;
    });
    stripe(ui, r.response.rect, c.team);
    (click, natural)
}

/// A card's title, and what it holds in a few words under it.
fn card_head(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.label(
        RichText::new(title)
            .font(typo::title(typo::CARD_TITLE))
            .color(palette::TEXT),
    );
    if !sub.is_empty() {
        words(ui, sub, typo::text(typo::CAPTION), palette::TEXT_FAINT);
    }
    ui.add_space(6.0);
}

/// One subscription's row: its AI, its bar with the part kept hatched, its figure.
fn subscription_row(ui: &mut egui::Ui, s: &Subscription, now: u64) {
    ui.horizontal(|ui| {
        kit::member_chip(
            ui,
            &kit::Member {
                name: s.agent.label(),
                ai: Some(ai_color(s.agent)),
            },
            18.0,
        );
        ui.label(
            RichText::new(&s.name)
                .font(typo::medium(13.0))
                .color(palette::TEXT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Words instead of a figure: grey, nothing is wrong.
            let (font, color) = match s.used {
                Measure::NotYet | Measure::Waiting => (typo::text(13.0), palette::TEXT_SECOND),
                _ => (typo::semibold(13.0), palette::TEXT),
            };
            ui.label(RichText::new(s.used.said()).font(font).color(color));
        });
    });
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, BAR_H + 2.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, rect.height() / 2.0, palette::RAISED);
    let from = kept_from(s.keep);
    let kept = egui::Rect::from_min_max(
        egui::pos2(rect.left() + rect.width() * from, rect.top()),
        rect.max,
    );
    hatch(p, kept, palette::TEXT_FAINT.gamma_multiply(0.7));
    if let Some(u) = s.used.value() {
        let frac = (u / 100.0).clamp(0.0, 1.0);
        if frac > 0.0 {
            let color = if frac >= from { palette::BLOCKED } else { palette::ACCENT };
            let fill = egui::Rect::from_min_size(
                rect.min,
                egui::vec2(rect.width() * frac, rect.height()),
            );
            p.rect_filled(fill, rect.height() / 2.0, color);
        }
    }
    let window = if s.monthly {
        crate::tr!("du mois", "of the month")
    } else {
        crate::tr!("de la semaine", "of the week")
    };
    resp.on_hover_text(crate::trf!(
        "En violet, ce qui est pris {window} ; en hachures, les {:.0} % gardés pour toi : les IA s'arrêtent avant.",
        "In violet, what is taken {window}; hatched, the {:.0} % kept for you: the AIs stop before it.",
        s.keep
    ));
    let mut under = crate::trf!("{:.0} % gardés pour toi", "{:.0} % kept for you", s.keep);
    match (s.used, s.used.age()) {
        (_, Some(age)) => under.push_str(&format!(" · {age}")),
        (Measure::Off | Measure::Lost { .. }, None) => {
            under.push_str(crate::tr!(" · non mesuré", " · not measured"));
        }
        _ => {}
    }
    if let Some(r) = s.reset.filter(|r| *r > now) {
        under.push_str(&crate::trf!(
            " · repart à zéro dans {}",
            " · resets in {}",
            crate::usage::left_text(r - now)
        ));
    }
    let small = |text: String| {
        RichText::new(text)
            .font(typo::text(typo::CAPTION))
            .color(palette::TEXT_FAINT)
    };
    ui.label(small(under));
    if !s.tools.is_empty() {
        ui.add(egui::Label::new(small(tools_line(s))).wrap())
            .on_hover_text(crate::tr!(
                "Ces outils utilisent le même abonnement : le pourcentage et la part gardée pour toi valent pour tous. Les jetons sont ceux des conversations lues sur cet ordinateur.",
                "These tools use the same subscription: the percentage and the share kept for you hold for all of them. The tokens are those of the conversations read on this computer."
            ));
    }
    ui.add_space(6.0);
}

/// One project of « Prêts à lancer »; true: « Lancer » clicked.
fn ready_row(ui: &mut egui::Ui, r: &Ready) -> bool {
    let mut go = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = kit::button(ui, crate::tr!("Lancer", "Start"), false)
                .on_hover_text(crate::tr!(
                    "Lance une IA sur le projet, avec ses réglages de lancement",
                    "Starts an AI on the project, with its launch settings"
                ))
                .clicked();
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(&r.name)
                            .font(typo::medium(13.5))
                            .color(palette::TEXT),
                    )
                    .truncate(),
                );
                let n = r.open;
                let mut line = crate::trf!(
                    "{n} étape{s} ouverte{s}",
                    "{n} open step{s}",
                    s = crate::i18n::plural(n)
                );
                if !r.next.is_empty() {
                    line.push_str(&crate::trf!(" · ensuite « {} »", " · next « {} »", r.next));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .font(typo::text(typo::CAPTION))
                            .color(palette::TEXT_FAINT),
                    )
                    .truncate(),
                );
            });
        });
    });
    ui.add_space(4.0);
    go
}

/// One column of the common rules: its title and its lines (name, value).
fn rules_column(ui: &mut egui::Ui, title: &str, lines: &[(&str, String)]) {
    ui.label(
        RichText::new(title)
            .font(typo::semibold(typo::CAPTION))
            .color(palette::TEXT_SECOND),
    );
    ui.add_space(2.0);
    for (name, value) in lines {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(format!("{name} :"))
                    .font(typo::text(13.0))
                    .color(palette::TEXT_FAINT),
            );
            ui.label(
                RichText::new(value)
                    .font(typo::medium(13.0))
                    .color(palette::TEXT),
            );
        });
    }
}

fn yes_no(b: bool) -> String {
    if b {
        crate::tr!("oui", "yes").into()
    } else {
        crate::tr!("non", "no").into()
    }
}

/// The rules common to every session, from the settings, in three columns (one under the
/// other when narrow).
fn rules(o: &crate::model::OrchSettings) -> [(&'static str, Vec<(&'static str, String)>); 3] {
    let extra = o.extra_tools.trim();
    [
        (
            crate::tr!("Limites", "Limits"),
            vec![
                (
                    crate::tr!("Arrêt par défaut", "Default stop"),
                    crate::trf!("{:.0} % des 5 h", "{:.0} % of 5 h", o.global_limit),
                ),
                (
                    crate::tr!("Gardé pour toi", "Kept for you"),
                    crate::trf!("{:.0} % de la semaine", "{:.0} % of the week", o.reserve()),
                ),
                (
                    crate::tr!("Échanges au plus", "Exchanges at most"),
                    o.max_turns.to_string(),
                ),
            ],
        ),
        (
            crate::tr!("Autorisations", "Permissions"),
            vec![
                (
                    crate::tr!("Enregistrements (commit)", "Saving (commit)"),
                    yes_no(o.allow_commits),
                ),
                (
                    crate::tr!("Commandes en plus", "Extra commands"),
                    if extra.is_empty() {
                        crate::tr!("aucune", "none").into()
                    } else {
                        extra.to_string()
                    },
                ),
            ],
        ),
        (
            crate::tr!("Quand l'IA attend", "When the AI waits"),
            vec![
                (
                    crate::tr!("Pause pour ta réponse", "Pause for your answer"),
                    yes_no(o.pause_for_answer),
                ),
                (
                    crate::tr!("Reprise après le quota", "Restart after the quota"),
                    yes_no(o.auto_resume),
                ),
                (
                    crate::tr!("Bilan de la journée", "Daily summary"),
                    format!("{} h", o.report_hour.min(23)),
                ),
            ],
        ),
    ]
}

/// `cols` columns as wide as `width` allows, and their width.
fn grid(width: f32) -> (usize, f32) {
    let cols = ((width + GAP) / (CARD_MIN_W + GAP)).floor().clamp(1.0, 3.0);
    (cols as usize, (width - GAP * (cols - 1.0)) / cols)
}

/// The tallest content of a row's cards last frame, kept under `id`: this frame's cards are
/// drawn at least as tall, so they line up.
fn row_height(ui: &egui::Ui, id: egui::Id) -> f32 {
    ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0)
}

/// Keeps `h` for the next frame, and asks for one more when it changed.
fn keep_row_height(ui: &egui::Ui, id: egui::Id, h: f32) {
    if (row_height(ui, id) - h).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, h));
        ui.ctx().request_repaint();
    }
}

/// `add` in a card that takes at least `height`; the height its content takes.
fn tall_card(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    kit::card(ui, |ui| {
        let top = ui.cursor().top();
        // Before the content: egui counts a minimum height from the cursor.
        ui.set_min_height(height);
        add(ui);
        ui.cursor().top() - ui.spacing().item_spacing.y - top
    })
    .inner
}

impl NotesApp {
    /// The cards of the sessions at work, then of the suspended ones.
    fn session_cards(&self, now: u64) -> Vec<SessionCard> {
        let me = crate::store::computer_id();
        let figs = self.figures_by_meter();
        let o = &self.ws.settings.orch;
        let name_of = |project: &str| {
            self.ws
                .page(project)
                .map(|p| format!("{} {}", p.icon, p.title).trim().to_string())
                .unwrap_or_default()
        };
        let mut cards: Vec<SessionCard> = self
            .orch
            .runs
            .iter()
            .map(|r| {
                let steps = self
                    .ws
                    .page(&r.project)
                    .and_then(|p| p.project.as_ref())
                    .map(|pr| pr.steps.as_slice())
                    .unwrap_or_default();
                let step = session_step(sent_on(&self.ws.runs, &r.id), steps, &holder_of(r.agent, &me));
                let rec = self.ws.runs.iter().find(|x| x.id == r.id);
                let mut detail = vec![];
                if let Some(x) = rec {
                    if let Some(swap) = &x.model_swap {
                        detail.push(swap.running.clone());
                    } else if !x.model.is_empty() {
                        detail.push(x.model.clone());
                    }
                    detail.push(x.mode.label().to_string());
                }
                if r.endless.is_some() {
                    detail.push(crate::tr!("∞ sans fin", "∞ endless").into());
                }
                let state = match (r.waiting, &r.stop) {
                    (Some(w), _) => State::Paused(w),
                    (None, Some(_)) => State::Stopping,
                    (None, None) if r.hold.asked => State::Pausing,
                    (None, None) => State::Working(r.state_text()),
                };
                let (doing, more) = match (&state, r.waiting) {
                    (State::Paused(_), Some(Wait::Question)) => {
                        let q = self
                            .ws
                            .inbox
                            .iter()
                            .rev()
                            .find(|m| {
                                m.kind == "question"
                                    && m.project == r.project
                                    && m.at >= r.started_wall
                                    && m.answer.trim().is_empty()
                            })
                            .map(|m| {
                                let text = if m.text.trim().is_empty() { &m.title } else { &m.text };
                                plain_text(crate::model::split_analysis(text).0)
                            })
                            .unwrap_or_default();
                        (wait_short(Wait::Question).to_string(), q)
                    }
                    (State::Paused(_), Some(w)) => (
                        wait_short(w).to_string(),
                        if w == Wait::Silent { r.silent.clone() } else { String::new() },
                    ),
                    _ => (
                        r.last_line.clone(),
                        r.stop
                            .as_ref()
                            .map(|why| crate::trf!("S'arrête : {why}", "Stopping: {why}"))
                            .unwrap_or_default(),
                    ),
                };
                let five = figs.get(&r.meter()).and_then(|f| f.five);
                let usual = budget(r.window_pct, r.limit, r.ceiling, five, o.five_limit(r.agent));
                // With an API key, no subscription measures it.
                let usage = if r.budget_micro.is_some() {
                    usual
                } else {
                    session_use(self.measure(&r.meter(), five), r.measured, r.ceiling, usual)
                };
                SessionCard {
                    run: r.id.clone(),
                    project: r.project.clone(),
                    project_name: name_of(&r.project),
                    title: step.map_or_else(
                        || crate::tr!("Tout le projet", "The whole project").to_string(),
                        |s| s.title.clone(),
                    ),
                    agent: r.agent,
                    detail: detail.join(" · "),
                    team: step.and_then(team_color),
                    state,
                    budget: Some(usage),
                    doing,
                    more,
                    since: r.started_wall,
                    changes: follow::safe_rev(&r.base),
                }
            })
            .collect();
        let running: Vec<&str> = self.orch.runs.iter().map(|r| r.project.as_str()).collect();
        for i in crate::model::suspended_runs(&self.ws.runs, now, &running) {
            let r = &self.ws.runs[i];
            let again = resumes_on_its_account(&self.ws, r);
            let doing = match &again {
                Ok(()) => crate::trf!(
                    "Reprend seule à {} (dans {}), quand le quota revient",
                    "Starts again by itself at {} (in {}), when the quota is back",
                    auto::hm(r.resume_at),
                    crate::usage::left_text(r.resume_at.saturating_sub(now))
                ),
                Err(why) => crate::trf!(
                    "Ne reprendra pas seule : {why}",
                    "Won't start again by itself: {why}"
                ),
            };
            cards.push(SessionCard {
                run: r.id.clone(),
                project: r.project.clone(),
                project_name: name_of(&r.project),
                // Sent on one step: that step; else the whole project, as for a live one.
                title: self
                    .ws
                    .page(&r.project)
                    .and_then(|p| p.project.as_ref())
                    .and_then(|pr| pr.steps.iter().find(|s| !r.step.is_empty() && s.id == r.step))
                    .map_or_else(
                        || crate::tr!("Tout le projet", "The whole project").to_string(),
                        |s| s.title.clone(),
                    ),
                agent: agent_of(r),
                detail: if r.endless.is_some() {
                    crate::tr!("∞ sans fin", "∞ endless").into()
                } else {
                    String::new()
                },
                team: None,
                state: State::Suspended {
                    resume_at: r.resume_at,
                    again,
                },
                budget: None,
                doing,
                more: r.outcome.clone(),
                since: r.started,
                changes: false,
            });
        }
        cards
    }

    /// The subscriptions the AIs work on: Claude Code's usual one, the other plugged AIs'
    /// and the added accounts, each with its figures as last read.
    fn subscriptions(&self) -> Vec<Subscription> {
        let o = &self.ws.settings.orch;
        let by_meter = self.figures_by_meter();
        let sub = |meter: Meter, name: String, fig: Figures| {
            let agent = meter.0;
            let monthly = matches!(agent, Agent::Vibe | Agent::Copilot);
            Subscription {
                agent,
                name,
                used: self.measure(&meter, if monthly { fig.five } else { fig.week }),
                keep: if monthly {
                    100.0 - o.five_limit(agent)
                } else {
                    o.reserve_of(agent)
                },
                monthly,
                reset: if monthly { fig.five_reset } else { fig.week_reset },
                tools: vec![],
            }
        };
        let claude = by_meter.get(&usual_claude()).copied().unwrap_or_default();
        let claude = if claude.week.is_some() {
            claude
        } else {
            self.ais.usage.as_ref().map(Figures::of).unwrap_or_default()
        };
        let mut out = vec![sub(usual_claude(), Agent::ClaudeCode.label().into(), claude)];
        for (a, u) in &self.ais.others {
            if *a == Agent::ClaudeCode {
                continue;
            }
            let fig = by_meter
                .get(&meter_of(*a, None))
                .copied()
                .or_else(|| u.as_ref().map(Figures::of))
                .unwrap_or_default();
            out.push(sub(meter_of(*a, None), a.label().into(), fig));
        }
        for (acc, u) in &self.ais.on_accounts {
            let fig = by_meter
                .get(&meter_of(acc.agent, Some(acc)))
                .copied()
                .or_else(|| u.as_ref().map(Figures::of))
                .unwrap_or_default();
            let name = format!("{} · {}", acc.agent.label(), acc.name);
            out.push(sub(meter_of(acc.agent, Some(acc)), name, fig));
        }
        let providers = &self.ais.through_opencode;
        if !providers.is_empty() {
            let (sessions, now) = (self.agents.all(), crate::model::wall_ms());
            let tokens = |agent, provider: Option<&str>, days| {
                tokens_of(&sessions, agent, provider, now, days)
            };
            share_subscriptions(&mut out, providers, |a| o.reserve_of(a), tokens);
        }
        out
    }

    /// The subscriptions' rows of « Réserve des abonnements », for another screen (the
    /// morning's dashboard); gives how many were drawn.
    pub(in crate::app) fn subscription_rows(&self, ui: &mut egui::Ui, now: u64) -> usize {
        let subs = self.subscriptions();
        for s in &subs {
            subscription_row(ui, s, now);
        }
        subs.len()
    }

    /// The « Sessions IA » screen.
    pub(super) fn sessions_board(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        ui.painter().rect_filled(ui.clip_rect(), 0.0, palette::BG);
        let t = tone(true);
        let now = crate::model::wall_ms();
        let avail = ui.available_width();
        // Narrow: smaller margins rather than a column wider than the room.
        let margin = if avail < 600.0 { 16.0 } else { 32.0 };
        let width = MAX_W.min(avail - 2.0 * margin).max(200.0);
        let cards = self.session_cards(now);
        let mut click: Option<Click> = None;
        let mut launch: Option<String> = None;
        let mut settings = false;
        let mut measure = None;
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(margin));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 8.0;
                // Head: the title, what is running in a few words, the settings.
                let title = RichText::new(crate::tr!("Sessions IA", "AI sessions"))
                    .font(typo::title(typo::SCREEN_TITLE))
                    .color(palette::TEXT);
                let settings_button = |ui: &mut egui::Ui| {
                    kit::button(ui, crate::tr!("Réglages des sessions", "Session settings"), false)
                        .clicked()
                };
                if width >= HEAD_ONE_ROW_W {
                    ui.horizontal(|ui| {
                        ui.label(title);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            settings |= settings_button(ui);
                        });
                    });
                } else {
                    ui.add(egui::Label::new(title).wrap());
                    settings |= settings_button(ui);
                }
                let count = |f: fn(&State) -> bool| cards.iter().filter(|c| f(&c.state)).count();
                let working = count(|s| matches!(s, State::Working(_) | State::Pausing | State::Stopping));
                let paused = count(|s| matches!(s, State::Paused(_)));
                let suspended = count(|s| matches!(s, State::Suspended { .. }));
                let mut glance = vec![crate::trf!("{working} au travail", "{working} at work")];
                if paused > 0 {
                    glance.push(crate::trf!("{paused} en pause", "{paused} paused"));
                }
                if suspended > 0 {
                    let s = crate::i18n::plural(suspended);
                    glance.push(crate::trf!("{suspended} suspendue{s}", "{suspended} suspended"));
                }
                let mut sub = glance.join(" · ");
                if self.orch.awake.held() {
                    sub.push_str(crate::tr!(
                        " · l'ordinateur reste éveillé, fermer la fenêtre ne coupe pas les sessions",
                        " · the computer stays awake, closing the window doesn't stop the sessions"
                    ));
                }
                words(ui, &sub, typo::text(13.0), palette::TEXT_SECOND);
                ui.add_space(14.0);
                // What keeps the sessions from working.
                self.screen_card(ui, &t);
                measure = self.measure_cards(ui);
                let top = ui.cursor().min;
                if cards.is_empty() {
                    kit::card(ui, |ui| {
                        card_head(
                            ui,
                            crate::tr!("Aucune session en cours", "No session running"),
                            crate::tr!(
                                "Lance une IA depuis « Prêts à lancer » ci-dessous, ou depuis la page d'un projet.",
                                "Start an AI from « Ready to start » below, or from a project's page."
                            ),
                        );
                    });
                    ui.add_space(GAP);
                }
                let (cols, card_w) = grid(width);
                let watching = self.orch.watching.clone();
                for (i, row) in cards.chunks(cols).enumerate() {
                    let id = egui::Id::unique(("sessions-board-row", i));
                    let height = row_height(ui, id);
                    let mut tallest: f32 = 0.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for c in row {
                            let watched = watching.as_deref() == Some(c.run.as_str());
                            let (k, natural) = ui
                                .vertical(|ui| {
                                    ui.set_width(card_w);
                                    session_card(ui, c, watched, height, now)
                                })
                                .inner;
                            tallest = tallest.max(natural);
                            if k.is_some() {
                                click = k;
                            }
                        }
                    });
                    keep_row_height(ui, id, tallest);
                    ui.add_space(GAP);
                }
                // A session watched has its own screen (`follow`): none here.
                mark_from(ui, "orch:running", top);
                // The subscriptions' reserve, and the projects ready to start.
                let subs = self.subscriptions();
                let busy: Vec<&str> = cards.iter().map(|c| c.project.as_str()).collect();
                let ready = ready_projects(
                    &self.ws.projects(),
                    &busy,
                    &crate::store::computer_id(),
                    &crate::identity::my_id(),
                    crate::model::now_ms(),
                );
                let pair = egui::Id::unique("sessions-board-pair");
                let two = width >= TWO_COLS_W;
                let pair_h = if two { row_height(ui, pair) } else { 0.0 };
                let reserve = |ui: &mut egui::Ui| {
                    tall_card(ui, pair_h, |ui| {
                        card_head(
                            ui,
                            crate::tr!("Réserve des abonnements", "Subscriptions' reserve"),
                            crate::tr!(
                                "Les IA s'arrêtent avant la part gardée pour toi (en hachures).",
                                "The AIs stop before the part kept for you (hatched)."
                            ),
                        );
                        for s in &subs {
                            subscription_row(ui, s, now);
                        }
                    })
                };
                let ready_card = |ui: &mut egui::Ui, launch: &mut Option<String>, more: &mut bool| {
                    tall_card(ui, pair_h, |ui| {
                        card_head(
                            ui,
                            crate::tr!("Prêts à lancer", "Ready to start"),
                            crate::tr!(
                                "Les projets avec des étapes ouvertes et aucune session.",
                                "The projects with open steps and no session."
                            ),
                        );
                        if ready.is_empty() {
                            words(
                                ui,
                                crate::tr!(
                                    "Rien à lancer : aucun projet avec un dossier n'a d'étape ouverte libre.",
                                    "Nothing to start: no project with a folder has a free open step."
                                ),
                                typo::text(13.0),
                                palette::TEXT_FAINT,
                            );
                        }
                        for r in ready.iter().take(READY_MAX) {
                            if ready_row(ui, r) {
                                *launch = Some(r.id.clone());
                            }
                        }
                        if ready.len() > READY_MAX {
                            let left = ready.len() - READY_MAX;
                            if super::projects::action_link(
                                ui,
                                &crate::trf!("+ {left} autre(s) projet(s)", "+ {left} other project(s)"),
                            )
                            .clicked()
                            {
                                *more = true;
                            }
                        }
                    })
                };
                let mut more = false;
                if two {
                    let half = (width - GAP) / 2.0;
                    let mut tallest: f32 = 0.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        let a = ui.vertical(|ui| {
                            ui.set_width(half);
                            reserve(ui)
                        });
                        let b = ui.vertical(|ui| {
                            ui.set_width(half);
                            ready_card(ui, &mut launch, &mut more)
                        });
                        tallest = a.inner.max(b.inner);
                    });
                    keep_row_height(ui, pair, tallest);
                } else {
                    reserve(ui);
                    ui.add_space(GAP);
                    ready_card(ui, &mut launch, &mut more);
                }
                if more {
                    actions.push(Action::ShowProjects);
                }
                ui.add_space(GAP);
                // The rules every session follows.
                let o = self.ws.settings.orch.clone();
                kit::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::tr!(
                                "Règles communes à toutes les sessions",
                                "Rules common to every session"
                            ))
                            .font(typo::title(typo::CARD_TITLE))
                            .color(palette::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::button(ui, crate::tr!("Modifier", "Edit"), false).clicked() {
                                settings = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let cols = rules(&o);
                    let inner = ui.available_width();
                    if inner >= 3.0 * 200.0 + 2.0 * GAP {
                        let w = (inner - 2.0 * GAP) / 3.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = GAP;
                            for (title, lines) in &cols {
                                ui.vertical(|ui| {
                                    ui.set_width(w);
                                    rules_column(ui, title, lines);
                                });
                            }
                        });
                    } else {
                        for (title, lines) in &cols {
                            rules_column(ui, title, lines);
                            ui.add_space(8.0);
                        }
                    }
                });
                ui.add_space(40.0);
            });
        });
        if let Some(act) = measure {
            self.measure_act(act);
        }
        if settings {
            self.open_settings(SettingsTab::Sessions);
        }
        if let Some(id) = launch {
            actions.push(Action::LaunchAuto(id));
        }
        if let Some(c) = click {
            self.board_click(ui, c, actions);
        }
        // The durations and the time before a restart change: keep them fresh.
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }

    /// What a click on a session's card does, as on the old page.
    fn board_click(&mut self, ui: &egui::Ui, c: Click, actions: &mut Vec<Action>) {
        let index = |me: &Self, id: &str| me.orch.runs.iter().position(|r| r.id == id);
        match c {
            Click::Watch(id) => self.orch.watching = Some(id),
            Click::Hide => self.orch.watching = None,
            Click::Changes(id) => {
                changes::open(ui.ctx(), &id);
                self.orch.watching = Some(id);
            }
            Click::Pause(id) => {
                if let Some(i) = index(self, &id) {
                    self.orch.runs[i].hold();
                }
            }
            Click::Resume(id) => {
                if let Some(i) = index(self, &id) {
                    self.orch.runs[i].resume(&mut self.ws);
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            }
            Click::Stop(id) => {
                if let Some(i) = index(self, &id) {
                    self.orch.runs[i].stop =
                        Some(crate::tr!("arrêtée à la main", "stopped by hand").into());
                }
            }
            Click::ForceStop(id) => {
                if let Some(i) = index(self, &id) {
                    let why = crate::tr!("arrêtée à la main", "stopped by hand");
                    self.orch.runs[i].stop = Some(why.into());
                    self.finish_run(i, why, "");
                    self.orch.runs.remove(i);
                }
            }
            Click::Answer => {
                ui.data_mut(|d| d.insert_temp(inbox_filter_id(), 1u8));
                self.view = View::Inbox;
            }
            Click::CancelResume(project) => {
                for left in cancel_resumes(&mut self.ws.runs, &project) {
                    let why = crate::tr!("tu as annulé la reprise de sa session", "you cancelled the restart of its session");
                    self.queue_failed(&left.id, why);
                    self.end_run_step(&left, &StepIssue::Interrupted);
                }
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Click::OpenProject(p) => actions.push(Action::Open(p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_budget_goes_from_the_use_before_the_session_to_where_it_stops() {
        // 30 % used before it, 10 taken by it, stops at 50 %: half way.
        let (frac, text) = budget(10.0, 20.0, Some(50.0), Some(40.0), 90.0);
        assert!((frac - 0.5).abs() < 0.01, "{frac}");
        assert!(text.contains("50 %"), "{text}");
        // No window figure: its share of its own budget.
        let (frac, _) = budget(5.0, 20.0, None, None, 90.0);
        assert!((frac - 0.25).abs() < 0.01, "{frac}");
        // Past where it stops: full, never more.
        let (frac, _) = budget(30.0, 20.0, Some(50.0), Some(70.0), 90.0);
        assert_eq!(frac, 1.0);
    }

    #[test]
    fn the_part_kept_starts_where_the_ais_stop() {
        assert_eq!(kept_from(20.0), 0.8);
        assert_eq!(kept_from(0.0), 1.0);
        assert_eq!(kept_from(150.0), 0.0);
    }

    fn page(id: &str, folder: &str, steps: &[(&str, crate::project::StepStatus)]) -> crate::model::Page {
        let mut p = crate::model::Page::new(id, None);
        p.id = id.into();
        let mut pr = crate::project::Project::default();
        pr.folder = folder.into();
        pr.steps = steps
            .iter()
            .map(|(t, st)| {
                let mut s: crate::project::Step =
                    serde_json::from_value(serde_json::json!({ "id": t, "title": t })).unwrap();
                s.status = *st;
                s
            })
            .collect();
        p.project = Some(pr);
        p
    }

    #[test]
    fn a_project_is_ready_with_a_folder_open_steps_and_no_session() {
        use crate::project::StepStatus::{Done, Todo};
        let a = page("a", "/code/a", &[("un", Done), ("deux", Todo), ("trois", Todo)]);
        let no_folder = page("b", "", &[("un", Todo)]);
        let all_done = page("c", "/code/c", &[("un", Done)]);
        let busy = page("d", "/code/d", &[("un", Todo)]);
        let pages = vec![&a, &no_folder, &all_done, &busy];
        let ready = ready_projects(&pages, &["d"], "ce-mac", "moi", 0);
        assert_eq!(ready.len(), 1, "{ready:?}");
        assert_eq!(ready[0].id, "a");
        assert_eq!(ready[0].open, 2);
        assert_eq!(ready[0].next, "deux");
    }

    fn card(state: State) -> SessionCard {
        SessionCard {
            run: "r1".into(),
            project: "p1".into(),
            project_name: "Orchestra".into(),
            title: "Refaire l'écran".into(),
            agent: Agent::ClaudeCode,
            detail: "opus · Prudent".into(),
            team: None,
            state,
            budget: Some((0.4, "4 % pris sur 10 %".into())),
            doing: "Lit les fichiers".into(),
            more: String::new(),
            since: 0,
            changes: true,
        }
    }

    /// Draws `c` and clicks the button named `button`: what the card asked for.
    fn click_on(c: SessionCard, watched: bool, button: &str) -> Option<Click> {
        let mut h = drawn(c, watched);
        h.get_by_label(button).click();
        h.run();
        h.state().1.clone()
    }

    /// `c` alone, what it asks for kept in the state.
    fn drawn(c: SessionCard, watched: bool) -> Harness<'static, (bool, Option<Click>)> {
        let mut h = Harness::builder().with_size([360.0, 600.0]).build_ui_state(
            move |ui, (ready, out): &mut (bool, Option<Click>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                let (k, _) = session_card(ui, &c, watched, 0.0, 0);
                if k.is_some() {
                    *out = k;
                }
            },
            (false, None),
        );
        h.run();
        h
    }

    #[test]
    fn a_session_is_driven_from_its_menu() {
        use menu::testing::{click, opened};
        let working = || card(State::Working("tour 2".into()));
        // The menu's rows alone: on the card, its buttons bear some of the same names.
        let menu = |c: SessionCard, rows: &[&str]| {
            let mut h = opened((c, None), |m, (c, asked): &mut (_, Option<Click>)| {
                if let Some(k) = session_rows(m, c, false) {
                    *asked = Some(k);
                }
            });
            for label in rows {
                click(&mut h, label);
            }
            h.state().1.1.clone()
        };
        let mut h = drawn(working(), false);
        h.get_by_label("Actions de la session : Refaire l'écran").click();
        h.run();
        h.get_by_label("Arrêter la session");
        let run = || "r1".to_string();
        assert_eq!(menu(working(), &["Regarder"]), Some(Click::Watch(run())));
        assert_eq!(menu(working(), &["Mettre en pause"]), Some(Click::Pause(run())));
        assert_eq!(menu(working(), &["Voir les changements"]), Some(Click::Changes(run())));
        assert_eq!(menu(working(), &["Ouvrir le projet"]), Some(Click::OpenProject("p1".into())));
        assert_eq!(menu(working(), &["Arrêter la session"]), None, "confirmed first");
        assert_eq!(menu(working(), &["Arrêter la session", "Arrêter"]), Some(Click::Stop(run())));
        assert_eq!(menu(card(State::Pausing), &["Annuler la pause"]), Some(Click::Resume(run())));
        assert_eq!(
            menu(card(State::Stopping), &["Forcer l'arrêt", "Forcer"]),
            Some(Click::ForceStop(run()))
        );
    }

    #[test]
    fn a_working_session_is_watched_and_stopped_from_its_card() {
        let working = || card(State::Working("tour 2".into()));
        assert_eq!(click_on(working(), false, "Regarder"), Some(Click::Watch("r1".into())));
        assert_eq!(click_on(working(), true, "Masquer"), Some(Click::Hide));
        assert_eq!(click_on(working(), false, "Arrêter"), Some(Click::Stop("r1".into())));
        assert_eq!(
            click_on(card(State::Stopping), false, "Forcer l'arrêt"),
            Some(Click::ForceStop("r1".into()))
        );
        assert_eq!(
            click_on(working(), false, "Orchestra"),
            Some(Click::OpenProject("p1".into()))
        );
    }

    #[test]
    fn a_paused_session_says_how_to_unblock_it() {
        assert_eq!(click_on(card(State::Paused(Wait::Question)), false, "Répondre"), Some(Click::Answer));
        assert_eq!(
            click_on(card(State::Paused(Wait::Permission)), false, "Ouvrir le terminal"),
            Some(Click::Watch("r1".into()))
        );
        assert_eq!(
            click_on(card(State::Paused(Wait::Permission)), false, "Reprendre"),
            Some(Click::Resume("r1".into()))
        );
    }

    /// Asked while it works, called off while its turn ends, then left with « Reprendre »
    /// only: nothing to answer, and its terminal can still be watched.
    #[test]
    fn a_session_is_paused_by_hand_from_its_card() {
        let working = card(State::Working("tour 2".into()));
        assert_eq!(click_on(working, false, "Mettre en pause"), Some(Click::Pause("r1".into())));
        assert_eq!(
            click_on(card(State::Pausing), false, "Annuler la pause"),
            Some(Click::Resume("r1".into()))
        );
        assert_eq!(click_on(card(State::Pausing), false, "Arrêter"), Some(Click::Stop("r1".into())));
        let paused = || card(State::Paused(Wait::Hand));
        assert_eq!(click_on(paused(), false, "Reprendre"), Some(Click::Resume("r1".into())));
        assert_eq!(click_on(paused(), false, "Regarder"), Some(Click::Watch("r1".into())));
    }

    #[test]
    fn a_suspended_session_only_cancels_its_restart() {
        let c = card(State::Suspended {
            resume_at: 0,
            again: Ok(()),
        });
        assert_eq!(click_on(c, false, "Annuler la reprise"), Some(Click::CancelResume("p1".into())));
    }

    /// ChatGPT through Codex and OpenCode: one row, both tools, one share kept.
    #[test]
    fn a_subscription_used_by_two_tools_has_one_row() {
        let row = |agent: Agent, used: Option<f32>| Subscription {
            agent,
            name: agent.label().into(),
            used: used.map_or(Measure::Off, Measure::Read),
            keep: 20.0,
            monthly: agent == Agent::Copilot,
            reset: None,
            tools: vec![],
        };
        let mut subs = vec![
            row(Agent::ClaudeCode, Some(10.0)),
            row(Agent::Codex, Some(40.0)),
            row(Agent::OpenCode, None),
        ];
        let before = subs.clone();
        let tokens = |a: Agent, p: Option<&str>, _| match (a, p) {
            (Agent::Codex, None) => Some(1_200_000),
            (Agent::OpenCode, Some("openai")) => Some(300_000),
            (Agent::OpenCode, _) => Some(0),
            _ => None,
        };
        share_subscriptions(&mut subs, &[], |_| 5.0, tokens);
        assert_eq!(subs, before, "nothing connected: as before");
        let on = ["github-copilot", "openai", "gitlab"].map(String::from);
        share_subscriptions(&mut subs, &on, |a| if a == Agent::Copilot { 30.0 } else { 5.0 }, tokens);
        let names: Vec<&str> = subs.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Claude Code", "ChatGPT", "GitHub Copilot", "GitLab Duo"]);
        assert_eq!((subs[1].used.value(), subs[1].keep), (Some(40.0), 20.0));
        let line = tools_line(&subs[1]);
        assert!(line.starts_with("Codex 1,2 M + OpenCode 300 k = 1,5 M"), "{line}");
        // Copilot CLI isn't on this computer: the share kept is still its subscription's.
        assert_eq!((subs[2].agent, subs[2].keep), (Agent::OpenCode, 30.0));
        assert!(subs[0].tools.is_empty());
    }

    #[test]
    fn opencodes_tokens_count_for_the_provider_that_gave_them() {
        use crate::sessions::{SessionInfo, Tool};
        let day = 86_400_000;
        let session = |tool, model: &str, at, billed| {
            let mut s = SessionInfo::new(tool, std::path::Path::new("/x"));
            (s.model, s.last_activity, s.tokens.billed) = (model.into(), at, billed);
            s
        };
        let all = [
            session(Tool::OpenCode, "openai/gpt-6", 99 * day, 10),
            session(Tool::OpenCode, "openai/gpt-6", 80 * day, 100),
            session(Tool::OpenCode, "ollama/qwen", 99 * day, 1000),
            session(Tool::Codex, "gpt-6", 99 * day, 5),
        ];
        let n = |a, p, days| tokens_of(&all, a, p, 100 * day, days);
        assert_eq!(n(Agent::OpenCode, Some("openai"), 7), Some(10));
        assert_eq!(n(Agent::OpenCode, Some("openai"), 30), Some(110));
        assert_eq!(n(Agent::Codex, None, 7), Some(5));
        assert_eq!(n(Agent::Copilot, None, 7), None);
    }
}
