//! The new interface's « Choix du projet » (`Settings::new_ui`), in place of the « Projets »
//! cards: the space shown (its sync, its members, « Inviter »), the question « Sur quoi tu
//! travailles ce matin ? », the space at a glance (in progress, blocked, finished yesterday)
//! and one card per project: its goal in a sentence, what waits for the person, its progress
//! by team, its last activity and who is at work on it.

use super::*;
use crate::app::nav_column::{NavTeam, default_teams};
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::Step;

/// The screen's widest.
const MAX_W: f32 = 1080.0;
/// The narrowest a project's card gets before there is one card less per row.
const CARD_MIN_W: f32 = 320.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// A progress bar's thickness, and the room on its left for the team's name.
const BAR_H: f32 = 6.0;
/// Wide enough for « Toutes les étapes » and « Développement » at 12 px.
const BAR_NAME_W: f32 = 124.0;
/// The room on a bar's right for « 12/20 ».
const BAR_COUNT_W: f32 = 44.0;
/// The chips of the people and the AIs, on the head and on the cards.
const CHIP: f32 = 22.0;
/// The most chips side by side, the others counted in « +3 ».
const MAX_CHIPS: usize = 4;
/// Below this width the head's buttons go under the question.
const ONE_ROW_W: f32 = 760.0;

/// The space at a glance: steps in progress, blocked, and finished yesterday.
#[derive(Debug, Default, PartialEq)]
struct Overview {
    doing: usize,
    blocked: usize,
    done_yesterday: usize,
}

/// The steps of `projects` at `now`. A blocked step counts once, as blocked, whatever its
/// status; « hier » is the local day before `now`'s.
fn overview<'a>(projects: impl IntoIterator<Item = &'a Project>, now: u64) -> Overview {
    let yesterday = crate::dates::local_day(now.saturating_sub(86_400_000));
    let mut o = Overview::default();
    for s in projects.into_iter().flat_map(|p| &p.steps) {
        match s.status {
            StepStatus::Done => {
                if s.updated > 0 && crate::dates::local_day(s.updated) == yesterday {
                    o.done_yesterday += 1;
                }
            }
            _ if !s.blocked.is_empty() => o.blocked += 1,
            StepStatus::Doing => o.doing += 1,
            StepStatus::Todo => {}
        }
    }
    o
}

/// One progress bar of a card: a team's steps finished out of all of its steps.
#[derive(Debug, PartialEq)]
struct Bar {
    name: String,
    color: Color32,
    done: usize,
    total: usize,
}

/// The team a step belongs to, by the team's id: none until steps carry their team (see the
/// step « Équipes : rattacher une étape à une équipe »).
pub(super) fn step_team(_: &Step) -> Option<&str> {
    None
}

/// A project's progress by team: one bar per team of `teams`, in their order, then one for
/// the steps of no team if there are some. While none of its steps has a team, a single bar
/// for all of them: four empty bars would say nothing.
fn team_bars<'s>(
    steps: &'s [Step],
    teams: &[NavTeam],
    team_of: impl Fn(&'s Step) -> Option<&'s str>,
) -> Vec<Bar> {
    let tally = |pick: &dyn Fn(Option<&str>) -> bool| {
        let (mut done, mut total) = (0, 0);
        for s in steps.iter().filter(|s| pick(team_of(s))) {
            total += 1;
            done += usize::from(s.status == StepStatus::Done);
        }
        (done, total)
    };
    if steps.iter().all(|s| team_of(s).is_none()) {
        let (done, total) = tally(&|_| true);
        return vec![Bar {
            name: crate::tr!("Toutes les étapes", "All steps").into(),
            color: palette::ACCENT,
            done,
            total,
        }];
    }
    let mut bars: Vec<Bar> = teams
        .iter()
        .map(|t| {
            let (done, total) = tally(&|of| of == Some(t.id.as_str()));
            Bar {
                name: t.name.clone(),
                color: t.color,
                done,
                total,
            }
        })
        .collect();
    let (done, total) = tally(&|of| of.is_none_or(|id| !teams.iter().any(|t| t.id == id)));
    if total > 0 {
        bars.push(Bar {
            name: crate::tr!("Sans équipe", "No team").into(),
            color: palette::TEXT_FAINT,
            done,
            total,
        });
    }
    bars
}

/// A goal in one sentence: its first line with words, without Markdown's marks, up to the
/// end of its first sentence.
fn goal_line(goal: &str) -> String {
    let line = goal
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(['#', '-', '*', '>', ' '])
                .trim()
        })
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let end = line
        .char_indices()
        .find(|&(i, c)| {
            let after = i + c.len_utf8();
            matches!(c, '.' | '!' | '?') && line[after..].starts_with(' ')
        })
        .map_or(line.len(), |(i, c)| i + c.len_utf8());
    line[..end].to_string()
}

/// The space's sync in a few words, and the colour of its dot. `server`: a team server's
/// space; `connected`: the connection that shares it, None while none runs; `others`: who
/// else is connected.
fn sync_line(server: bool, connected: Option<bool>, others: usize) -> (Color32, String) {
    match connected {
        None if !server => (
            palette::TEXT_FAINT,
            crate::tr!("Sur cet ordinateur seulement", "On this computer only").into(),
        ),
        Some(true) => {
            let who = match others {
                0 => crate::tr!("personne d'autre connecté", "nobody else connected").into(),
                1 => crate::tr!("1 autre connecté", "1 other connected").into(),
                n => crate::trf!("{n} autres connectés", "{n} others connected"),
            };
            (
                palette::DONE,
                crate::trf!("Synchronisé · {who}", "Synced · {who}"),
            )
        }
        _ => (
            palette::BLOCKED,
            crate::tr!(
                "Hors ligne : tes changements partiront au retour",
                "Offline: your changes will go when back"
            )
            .into(),
        ),
    }
}

/// « 2 pour toi »: the open steps `me` is responsible for. None when `me` is unknown: an
/// empty id would match every step nobody is responsible for.
fn mine(pr: &Project, me: &str) -> usize {
    if me.is_empty() {
        return 0;
    }
    pr.steps
        .iter()
        .filter(|s| s.assignee == me && s.status != StepStatus::Done)
        .count()
}

/// What a project's card shows.
struct ProjectCard {
    id: String,
    icon: String,
    title: String,
    /// In one sentence; empty: none written.
    goal: String,
    mine: usize,
    bars: Vec<Bar>,
    /// Its last activity (ms).
    last: u64,
    /// An AI works on it right now.
    live: bool,
    /// The AIs at work on it, then the people in it right now.
    ais: Vec<crate::setup::Ai>,
    people: Vec<String>,
}

/// The AI behind a session read on disk.
fn tool_ai(tool: crate::sessions::Tool) -> crate::setup::Ai {
    use crate::sessions::Tool;
    use crate::setup::Ai;
    match tool {
        Tool::ClaudeCode => Ai::ClaudeCode,
        Tool::Codex => Ai::Codex,
        Tool::Vibe => Ai::Vibe,
        Tool::Copilot => Ai::Copilot,
    }
}

/// A short pill: `text` in `color` on a faint fill of it.
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), typo::semibold(11.5), color);
    let size = egui::vec2(g.size().x + 16.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, color.gamma_multiply(0.16));
    p.galley(rect.center() - g.size() / 2.0, g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// A team's bar: its name, its share of finished steps, « 3/7 ».
fn bar_row(ui: &mut egui::Ui, b: &Bar) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
    let p = ui.painter();
    let mut job = egui::text::LayoutJob::single_section(
        b.name.clone(),
        egui::TextFormat::simple(typo::text(12.0), palette::TEXT_SECOND),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(BAR_NAME_W - 8.0);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(
        egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0),
        g,
        palette::TEXT_SECOND,
    );
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + BAR_NAME_W, rect.center().y - BAR_H / 2.0),
        egui::pos2(rect.right() - BAR_COUNT_W, rect.center().y + BAR_H / 2.0),
    );
    p.rect_filled(track, BAR_H / 2.0, palette::RAISED);
    if b.total > 0 && b.done > 0 {
        let share = b.done as f32 / b.total as f32;
        let mut fill = track;
        fill.set_width((track.width() * share).max(BAR_H));
        p.rect_filled(fill, BAR_H / 2.0, b.color);
    }
    p.text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        format!("{}/{}", b.done, b.total),
        typo::medium(12.0),
        palette::TEXT_FAINT,
    );
    let said = crate::trf!("{} : {} sur {}", "{}: {} of {}", b.name, b.done, b.total);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
}

/// Chips side by side, at most `MAX_CHIPS`, then « +2 ».
fn chips(ui: &mut egui::Ui, members: &[kit::Member]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for m in members.iter().take(MAX_CHIPS) {
        kit::member_chip(ui, m, CHIP);
    }
    if members.len() > MAX_CHIPS {
        let more = members.len() - MAX_CHIPS;
        let names: Vec<&str> = members[MAX_CHIPS..].iter().map(|m| m.name).collect();
        ui.label(
            RichText::new(format!("+{more}"))
                .font(typo::medium(12.0))
                .color(palette::TEXT_FAINT),
        )
        .on_hover_text(names.join("\n"));
    }
}

/// A project's card; clicked: open the project. Its « … » button is given back inside, for
/// the project's menu (`NotesApp::project_menu`).
fn card_ui(ui: &mut egui::Ui, c: &ProjectCard) -> egui::InnerResponse<egui::Response> {
    kit::card_button(ui, &c.title, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let more = ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = crate::trf!("Actions du projet {}", "Actions of project {}", c.title);
                let more = icons::button(
                    ui,
                    icons::Icon::More,
                    28.0,
                    palette::TEXT_SECOND,
                    palette::RAISED,
                    crate::tr!("Actions du projet", "Project actions"),
                );
                more.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name)
                });
                if c.mine > 0 {
                    let text = crate::trf!("{} pour toi", "{} for you", c.mine);
                    pill(ui, &text, palette::ACCENT_LIGHT).on_hover_text(crate::tr!(
                        "Étapes ouvertes dont tu es responsable",
                        "Open steps you are responsible for"
                    ));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&c.icon).size(20.0));
                    ui.add(
                        egui::Label::new(
                            RichText::new(&c.title)
                                .font(typo::semibold(typo::CARD_TITLE))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                });
                more
            })
            .inner
        });
        // The goal, on two lines at most, with room for two even when shorter: the bars
        // of the cards of a row stay level.
        let (text, color) = if c.goal.is_empty() {
            (
                crate::tr!("Pas encore d'objectif écrit", "No goal written yet"),
                palette::TEXT_FAINT,
            )
        } else {
            (c.goal.as_str(), palette::TEXT_SECOND)
        };
        let font = typo::text(13.0);
        let w = ui.available_width();
        let mut job = egui::text::LayoutJob::single_section(
            text.to_string(),
            egui::TextFormat::simple(font.clone(), color),
        );
        job.wrap = egui::text::TextWrapping {
            max_width: w,
            max_rows: 2,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let line = ui
            .painter()
            .layout_no_wrap("Ag".into(), font, color)
            .size()
            .y;
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(w, g.size().y.max(2.0 * line)),
            egui::Sense::hover(),
        );
        if g.elided {
            resp.on_hover_text(&c.goal);
        }
        ui.painter().galley(rect.min, g, color);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for b in &c.bars {
                bar_row(ui, b);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if c.live {
                kit::status_dot(
                    ui,
                    palette::DONE,
                    crate::tr!(
                        "Une IA travaille en ce moment sur ce projet",
                        "An AI is working on this project right now"
                    ),
                );
            }
            ui.label(
                RichText::new(relative_time(c.last))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let names: Vec<&str> = c.ais.iter().map(|a| a.label()).collect();
                let mut who: Vec<kit::Member> = c
                    .ais
                    .iter()
                    .zip(&names)
                    .map(|(a, name)| kit::Member {
                        name,
                        ai: Some(palette::ai(*a)),
                    })
                    .collect();
                who.extend(c.people.iter().map(|n| kit::Member { name: n, ai: None }));
                // Right to left: the first one ends up on the left.
                who.reverse();
                chips(ui, &who);
            });
        });
        more.inner
    })
}

/// One figure of the space at a glance: the number big, what it counts under it.
fn figure(ui: &mut egui::Ui, n: usize, label: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // A bare dot: the label under the number already names it, once for a screen reader.
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        ui.label(
            RichText::new(n.to_string())
                .font(typo::title(26.0))
                .color(palette::TEXT),
        );
    });
    ui.label(
        RichText::new(label)
            .font(typo::text(13.0))
            .color(palette::TEXT_SECOND),
    );
}

/// The card « Vue d'ensemble de l'espace ».
fn overview_card(ui: &mut egui::Ui, o: &Overview, projects: usize) {
    kit::card(ui, |ui| {
        ui.horizontal(|ui| {
            // The count first, from the right: on a narrow card the title is cut, not covered.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let line = match projects {
                    0 => crate::tr!("aucun projet", "no project").to_string(),
                    1 => crate::tr!("1 projet", "1 project").to_string(),
                    n => crate::trf!("{n} projets", "{n} projects"),
                };
                ui.label(
                    RichText::new(line)
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::tr!(
                                "Vue d'ensemble de l'espace",
                                "The space at a glance"
                            ))
                            .font(typo::semibold(typo::CARD_TITLE))
                            .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                });
            });
        });
        ui.add_space(8.0);
        ui.columns(3, |cols| {
            figure(
                &mut cols[0],
                o.doing,
                crate::tr!("En cours", "In progress"),
                palette::ACCENT,
            );
            figure(
                &mut cols[1],
                o.blocked,
                crate::tr!("Bloquées", "Blocked"),
                palette::BLOCKED,
            );
            figure(
                &mut cols[2],
                o.done_yesterday,
                crate::tr!("Finies hier", "Finished yesterday"),
                palette::DONE,
            );
        });
    });
}

/// How many cards side by side in `width`, and how wide each is.
fn grid(width: f32) -> (usize, f32) {
    let cols = ((width + GAP) / (CARD_MIN_W + GAP)).floor().clamp(1.0, 3.0);
    (cols as usize, (width - GAP * (cols - 1.0)) / cols)
}

/// The key under which the « Inviter » menu keeps the project chosen in it.
fn invite_pick_key() -> egui::Id {
    egui::Id::unique("project-choice-invite")
}

/// « Inviter » opens on the choice of a project again.
pub(in crate::app) fn forget_invited_project(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(invite_pick_key()));
}

impl NotesApp {
    /// What each project's card shows, most recent activity first.
    fn project_choice_cards(&self, me: &str, now: u64) -> Vec<ProjectCard> {
        let teams = default_teams();
        let mut cards: Vec<ProjectCard> = self
            .ws
            .projects()
            .into_iter()
            .filter_map(|p| {
                let pr = p.project.as_ref()?;
                let live: &[SessionInfo] = self
                    .agents
                    .by_project
                    .get(&p.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let (last, _, _) = activity(pr, p.updated, live);
                let mut ais: Vec<crate::setup::Ai> = live
                    .iter()
                    .filter(|s| s.is_live(now))
                    .map(|s| tool_ai(s.tool))
                    .collect();
                ais.extend(
                    self.orch
                        .runs
                        .iter()
                        .filter(|r| r.project == p.id)
                        .map(|r| r.agent().ai()),
                );
                ais.sort_by_key(|a| a.label());
                ais.dedup();
                Some(ProjectCard {
                    id: p.id.clone(),
                    icon: page_icon(p).to_string(),
                    title: p.display_title(),
                    goal: goal_line(&pr.goal),
                    mine: mine(pr, me),
                    bars: team_bars(&pr.steps, &teams, step_team),
                    last,
                    live: !ais.is_empty(),
                    ais,
                    people: self
                        .peers_in_project(&p.id)
                        .into_iter()
                        .map(|(n, _)| n)
                        .collect(),
                })
            })
            .collect();
        cards.sort_by_key(|c| std::cmp::Reverse(c.last));
        cards
    }

    /// The people of the space's projects (a person once, by id), else the person alone.
    fn space_people(&self) -> Vec<String> {
        let mut seen = std::collections::BTreeMap::new();
        for p in self.ws.pages.iter().filter(|p| !p.trashed) {
            for m in p.project.iter().flat_map(|pr| &pr.members) {
                if m.ai.is_empty() {
                    seen.entry(m.id.as_str()).or_insert_with(|| m.name.clone());
                }
            }
        }
        let mut names: Vec<String> = seen.into_values().filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            names.push(self.my_name());
        }
        names
    }

    /// The head: the space shown, its sync and its members, « Inviter ».
    fn choice_head(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let space = crate::space::current();
        let name = self.listed_name(&space);
        let connected = self.live.as_ref().map(|l| l.status().connected);
        let (dot, sync) = sync_line(space.server().is_some(), connected, self.peers.len());
        let people = self.space_people();
        ui.horizontal(|ui| {
            // Right to left first: on a narrow page the space's name and sync are cut to the
            // room the button and the chips leave, rather than slide under them.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = kit::button(ui, crate::tr!("Inviter", "Invite"), false).on_hover_text(
                    crate::tr!(
                        "Inviter quelqu'un à travailler avec toi",
                        "Invite someone to work with you"
                    ),
                );
                // The space's own menu opens the same one: only a click here starts it over.
                if r.clicked() {
                    forget_invited_project(ui.ctx());
                }
                crate::app::invite_ui::popup(&r).show(|ui| self.choice_invite_menu(ui, actions));
                ui.add_space(8.0);
                let mut who: Vec<kit::Member> = people
                    .iter()
                    .map(|n| kit::Member { name: n, ai: None })
                    .collect();
                who.reverse();
                chips(ui, &who);
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // The space's square, in its colour, as in the bar of spaces.
                    let (sq, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        sq,
                        10.0,
                        crate::app::space_rail::space_color(&space.id),
                    );
                    let initial: String = name
                        .chars()
                        .next()
                        .into_iter()
                        .flat_map(char::to_uppercase)
                        .collect();
                    ui.painter().text(
                        sq.center(),
                        egui::Align2::CENTER_CENTER,
                        initial,
                        typo::semibold(16.0),
                        palette::BG,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(&name)
                                    .font(typo::semibold(15.0))
                                    .color(palette::TEXT),
                            )
                            .truncate(),
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(6.0, 14.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.0, dot);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&sync)
                                        .font(typo::text(typo::CAPTION))
                                        .color(palette::TEXT_FAINT),
                                )
                                .truncate(),
                            );
                        });
                    });
                });
            });
        });
    }

    /// « Inviter »: in a team space, its own menu; elsewhere a project's, chosen first,
    /// since only shared projects leave this computer.
    pub(in crate::app) fn choice_invite_menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if crate::space::current().server().is_some() {
            self.invite_menu(ui, "", actions);
            return;
        }
        let picked = ui
            .ctx()
            .data(|d| d.get_temp::<String>(invite_pick_key()))
            .filter(|id| self.ws.page(id).is_some_and(|p| !p.trashed));
        if let Some(pid) = picked {
            self.invite_menu(ui, &pid, actions);
            return;
        }
        ui.set_min_width(260.0);
        ui.label(
            RichText::new(crate::tr!(
                "Inviter dans quel projet ?",
                "Invite to which project?"
            ))
            .strong(),
        );
        ui.label(
            RichText::new(crate::tr!(
                "Seuls les projets partagés quittent cet ordinateur.",
                "Only shared projects leave this computer."
            ))
            .size(12.5)
            .weak(),
        );
        ui.add_space(4.0);
        let projects: Vec<(String, String)> = self
            .ws
            .projects()
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    format!("{} {}", page_icon(p), p.display_title()),
                )
            })
            .collect();
        if projects.is_empty() {
            ui.label(crate::tr!(
                "Crée d'abord un projet.",
                "Create a project first."
            ));
        }
        for (id, label) in projects {
            if ui.button(label).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(invite_pick_key(), id));
            }
        }
    }

    /// The question's buttons: sync with the AIs, and « + Nouveau projet » while its form is
    /// closed.
    fn choice_buttons(&mut self, ui: &mut egui::Ui) {
        if self.new_project.is_none() {
            let r = kit::button(ui, crate::tr!("+ Nouveau projet", "+ New project"), true);
            crate::app::tutorial::mark(ui, "projects:new", r.rect);
            if r.clicked() {
                self.new_project = Some(NewProject::default());
            }
        }
        let busy = self.sync_dialog.is_some() || self.sync_run.is_some();
        let sync = ui
            .add_enabled_ui(!busy, |ui| {
                kit::button(ui, crate::tr!("Synchroniser avec les IA", "Sync with the AIs"), false)
            })
            .inner
            .on_hover_text(crate::tr!(
                "Demande à Claude Code (ou Codex) de se brancher au tableau de bord et de faire l'état des lieux de tes projets",
                "Asks Claude Code (or Codex) to plug into the dashboard and write where each of your projects stands"
            ));
        crate::app::tutorial::mark(ui, "projects:sync", sync.rect);
        if sync.clicked() {
            self.sync_dialog = Some(self.sync_candidates());
        }
    }

    /// « Choix du projet », the new interface's « Projets ».
    pub(super) fn project_choice_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // The new interface is dark only, whatever the theme.
        ui.painter().rect_filled(ui.clip_rect(), 0.0, palette::BG);
        let t = tone(true);
        let now = now();
        let me = crate::app::members_ui::my_id(ui.ctx());
        let avail = ui.available_width();
        let width = MAX_W.min(avail - 64.0).max(300.0);
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(20.0));
            ui.vertical(|ui| {
                ui.set_width(width);
                self.choice_head(ui, actions);
                ui.add_space(28.0);
                let title = RichText::new(crate::tr!(
                    "Sur quoi tu travailles ce matin ?",
                    "What are you working on this morning?"
                ))
                .font(typo::title(typo::SCREEN_TITLE))
                .color(palette::TEXT);
                if width >= ONE_ROW_W {
                    ui.horizontal(|ui| {
                        ui.label(title);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.choice_buttons(ui);
                        });
                    });
                } else {
                    ui.add(egui::Label::new(title).wrap());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.choice_buttons(ui);
                        });
                    });
                }
                ui.add_space(20.0);
                self.project_forms(ui, width, &t, actions);

                let cards = self.project_choice_cards(&me, now);
                let glance = overview(
                    self.ws.projects().iter().filter_map(|p| p.project.as_ref()),
                    now,
                );
                overview_card(ui, &glance, cards.len());
                ui.add_space(GAP);
                if cards.is_empty() {
                    kit::card(ui, |ui| {
                        ui.label(
                            RichText::new(crate::tr!("Aucun projet pour l'instant", "No project yet"))
                                .font(typo::semibold(typo::CARD_TITLE))
                                .color(palette::TEXT),
                        );
                        ui.label(
                            RichText::new(crate::tr!(
                                "Crée-en un, synchronise avec les IA, ou demande à ton IA de le faire une fois branchée :",
                                "Create one, sync with the AIs, or ask your AI to do it once plugged in:"
                            ))
                            .font(typo::text(13.0))
                            .color(palette::TEXT_SECOND),
                        );
                        let mut cmd = mcp_command();
                        ui.add(
                            egui::TextEdit::singleline(&mut cmd)
                                .font(typo::code(12.5))
                                .desired_width(f32::INFINITY),
                        );
                    });
                }
                let (cols, card_w) = grid(width);
                for (i, row) in cards.chunks(cols).enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for (j, c) in row.iter().enumerate() {
                            let r = ui
                                .vertical(|ui| {
                                    ui.set_width(card_w);
                                    card_ui(ui, c)
                                })
                                .inner;
                            if i == 0 && j == 0 {
                                crate::app::tutorial::mark(ui, "projects:card", r.response.rect);
                            }
                            if r.response.clicked() {
                                actions.push(Action::Open(c.id.clone()));
                            }
                            self.project_menu(&r.inner, &c.id, actions);
                        }
                    });
                    ui.add_space(GAP);
                }
                self.more_projects_view(ui, width, &t);
            });
        });
        ui.add_space(40.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn step(title: &str, status: StepStatus) -> Step {
        let mut s: Step =
            serde_json::from_value(serde_json::json!({ "id": title, "title": title })).unwrap();
        s.status = status;
        s
    }

    #[test]
    fn the_glance_counts_in_progress_blocked_and_finished_yesterday() {
        let now = crate::model::now_ms();
        let mut blocked = step("b", StepStatus::Doing);
        blocked.blocked = "Il manque un jeton".into();
        let mut yesterday = step("y", StepStatus::Done);
        yesterday.updated = now - 86_400_000;
        let mut today = step("t", StepStatus::Done);
        today.updated = now;
        let a = Project {
            steps: vec![
                step("d", StepStatus::Doing),
                blocked,
                step("todo", StepStatus::Todo),
            ],
            ..Default::default()
        };
        let b = Project {
            steps: vec![yesterday, today, step("d2", StepStatus::Doing)],
            ..Default::default()
        };
        assert_eq!(
            overview([&a, &b], now),
            Overview {
                doing: 2,
                blocked: 1,
                done_yesterday: 1
            }
        );
    }

    #[test]
    fn steps_without_teams_make_one_bar() {
        let steps = vec![
            step("a", StepStatus::Done),
            step("b", StepStatus::Todo),
            step("c", StepStatus::Doing),
        ];
        let bars = team_bars(&steps, &default_teams(), step_team);
        assert_eq!(bars.len(), 1);
        assert_eq!((bars[0].done, bars[0].total), (1, 3));
        assert_eq!(bars[0].name, "Toutes les étapes");
        assert_eq!(team_bars(&[], &default_teams(), step_team)[0].total, 0);
    }

    #[test]
    fn steps_with_teams_make_a_bar_per_team_in_their_order() {
        // The team taken from the step's `source`, for the test.
        let mut steps = vec![
            step("a", StepStatus::Done),
            step("b", StepStatus::Todo),
            step("c", StepStatus::Done),
            step("d", StepStatus::Todo),
        ];
        steps[0].source = "dev".into();
        steps[1].source = "dev".into();
        steps[2].source = "security".into();
        fn of(s: &Step) -> Option<&str> {
            (!s.source.is_empty()).then_some(s.source.as_str())
        }
        let bars = team_bars(&steps, &default_teams(), of);
        let got: Vec<(&str, usize, usize)> = bars
            .iter()
            .map(|b| (b.name.as_str(), b.done, b.total))
            .collect();
        assert_eq!(
            got,
            [
                ("Design", 0, 0),
                ("Développement", 1, 2),
                ("Tests", 0, 0),
                ("Sécurité", 1, 1),
                ("Sans équipe", 0, 1),
            ]
        );
        assert_eq!(bars[1].color, palette::TEAM_DEV);
    }

    #[test]
    fn the_goal_comes_down_to_its_first_sentence() {
        assert_eq!(
            goal_line("## Objectif\n\nUn tableau de bord pour les IA. Puis le reste."),
            "Objectif"
        );
        assert_eq!(
            goal_line("\n- Un tableau de bord pour les IA. Puis le reste."),
            "Un tableau de bord pour les IA."
        );
        assert_eq!(goal_line("Pourquoi pas ? Ensuite"), "Pourquoi pas ?");
        assert_eq!(goal_line("v1.2 sans fin"), "v1.2 sans fin");
        assert_eq!(goal_line("   "), "");
    }

    #[test]
    fn the_sync_says_where_the_space_lives() {
        assert_eq!(sync_line(false, None, 0).1, "Sur cet ordinateur seulement");
        assert_eq!(
            sync_line(true, Some(true), 2),
            (palette::DONE, "Synchronisé · 2 autres connectés".into())
        );
        assert_eq!(
            sync_line(false, Some(true), 0).1,
            "Synchronisé · personne d'autre connecté"
        );
        assert_eq!(sync_line(true, None, 0).0, palette::BLOCKED);
        assert_eq!(sync_line(false, Some(false), 0).0, palette::BLOCKED);
    }

    #[test]
    fn for_you_counts_the_open_steps_of_the_person() {
        let mut steps = vec![
            step("a", StepStatus::Todo),
            step("b", StepStatus::Done),
            step("c", StepStatus::Doing),
            step("d", StepStatus::Todo),
        ];
        for s in &mut steps[..3] {
            s.assignee = "me".into();
        }
        let pr = Project {
            steps,
            ..Default::default()
        };
        assert_eq!(mine(&pr, "me"), 2);
        assert_eq!(mine(&pr, ""), 0);
    }

    #[test]
    fn cards_go_three_at_most_side_by_side() {
        assert_eq!(grid(1080.0).0, 3);
        assert_eq!(grid(700.0).0, 2);
        assert_eq!(grid(500.0), (1, 500.0));
        let (cols, w) = grid(1000.0);
        assert!((w * cols as f32 + GAP * (cols as f32 - 1.0) - 1000.0).abs() < 0.01);
    }

    fn card() -> ProjectCard {
        ProjectCard {
            id: "p1".into(),
            icon: "🎻".into(),
            title: "Orchestra".into(),
            goal: "Un tableau de bord pour les IA.".into(),
            mine: 2,
            bars: vec![Bar {
                name: "Toutes les étapes".into(),
                color: palette::ACCENT,
                done: 3,
                total: 7,
            }],
            last: crate::model::now_ms(),
            live: true,
            ais: vec![crate::setup::Ai::ClaudeCode],
            people: vec!["Camille Martin".into()],
        }
    }

    #[test]
    fn a_card_shows_its_project_and_opens_it() {
        let mut h = Harness::builder().with_size([400.0, 320.0]).build_ui_state(
            |ui, (ready, clicked): &mut (bool, bool)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    ui.ctx()
                        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                    *ready = true;
                    return;
                }
                let r = card_ui(ui, &card());
                assert!(!(r.inner.clicked() && r.response.clicked()));
                if r.response.clicked() {
                    *clicked = true;
                }
            },
            (false, false),
        );
        h.run();
        h.get_by_label("2 pour toi");
        h.get_by_label("Toutes les étapes : 3 sur 7");
        h.get_by_label("Claude Code (IA)");
        h.get_by_label("Camille Martin");
        h.get_by_label("Actions du projet Orchestra").click();
        h.run();
        assert!(!h.state().1, "its « … » button doesn't open it");
        h.get_by_label("Orchestra").click();
        h.run();
        assert!(h.state().1);
    }

    #[test]
    fn the_glance_card_names_its_three_figures() {
        let h = Harness::builder().with_size([700.0, 200.0]).build_ui_state(
            |ui, ready: &mut bool| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    ui.ctx()
                        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                    *ready = true;
                    return;
                }
                overview_card(
                    ui,
                    &Overview {
                        doing: 4,
                        blocked: 1,
                        done_yesterday: 3,
                    },
                    2,
                );
            },
            false,
        );
        let mut h = h;
        h.run();
        for label in ["En cours", "Bloquées", "Finies hier", "2 projets"] {
            h.get_by_label(label);
        }
    }
}
