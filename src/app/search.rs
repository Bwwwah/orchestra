//! "Chercher ou demander": the veil that dims the page under the ⌘K palette (palette.rs), and
//! the question asked from it to the AI plugged in, which can read the workspace through the
//! dashboard's MCP tools.

use super::*;
use std::sync::{Arc, Mutex};

/// Ok((answer, by)) or Err(message), once done: filled by the background thread.
pub type AskResult = Arc<Mutex<Option<Result<(String, String), String>>>>;

#[derive(Default)]
pub struct Ask {
    pub question: String,
    /// Ok((answer, by)) or Err(message), once done.
    pub result: AskResult,
    pub answer: Option<Result<(String, String), String>>,
    pub running: bool,
    /// Where the question was asked from (the project's folder, or home).
    pub folder: String,
    /// The palette should close (the question went to the terminal).
    pub close: bool,
}

const WIDTH: f32 = 660.0;

fn ask_prompt(q: &str, folder: &str) -> String {
    crate::trf!(
        "Question posée depuis Orchestra (le tableau de bord de projets de l'utilisateur) : « {q} »\n\
         Pour y répondre, tu peux consulter son espace avec les outils MCP du serveur orchestra \
         (search_pages, read_page, list_projects, get_project_state…) et lire les fichiers du dossier « {folder} ». \
         Ne modifie rien. Réponds en français, directement et brièvement, en Markdown simple (pas de tableau large).",
        "Question asked from Orchestra (the user's project dashboard): « {q} »\n\
         To answer, you may look at their workspace with the orchestra MCP server's tools \
         (search_pages, read_page, list_projects, get_project_state…) and read the files of the folder « {folder} ». \
         Don't change anything. Answer in English, directly and briefly, in simple Markdown (no wide table)."
    )
}

impl NotesApp {
    pub(super) fn search_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // Collect a finished answer.
        if self.search_ask.running {
            if let Some(r) = self.search_ask.result.lock_or_recover().take() {
                self.search_ask.answer = Some(r);
                self.search_ask.running = false;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        let shown =
            ctx.animate_bool_with_time(egui::Id::unique("search-shown"), self.search_open, 0.16);
        if shown <= 0.0 {
            return;
        }
        let screen = ctx.viewport_rect();
        // The veil: dims the whole window; a click on it closes.
        let veil_layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("search-veil-paint"),
        );
        let alpha = if ctx.global_style().visuals.dark_mode {
            160.0
        } else {
            100.0
        };
        ctx.layer_painter(veil_layer)
            .with_clip_rect(screen)
            .rect_filled(
                screen,
                0.0,
                Color32::from_black_alpha((alpha * shown) as u8),
            );
        let veil = egui::Area::new(egui::Id::unique("search-veil"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.allocate_exact_size(screen.size(), egui::Sense::click())
                    .1
            });
        let close = veil.inner.clicked() || ctx.input(|i| i.key_pressed(Key::Escape));
        if !self.search_open {
            return;
        }
        self.palette_window(ctx, shown, close, actions);
    }

    /// The AI a question of the palette goes to: Claude Code first, else Codex, else none.
    pub(super) fn ask_ai_name(&self) -> Option<&'static str> {
        let plugged = self.ais.plugged();
        if plugged.contains(&crate::setup::Ai::ClaudeCode) {
            Some("Claude Code")
        } else if plugged.contains(&crate::setup::Ai::Codex) {
            Some("Codex")
        } else {
            None
        }
    }

    /// Where a quick question is asked from: the open project's folder, else home.
    pub(super) fn ask_folder(&self) -> String {
        self.current
            .as_ref()
            .and_then(|c| self.ws.project_of(c))
            .and_then(|p| p.project.as_ref())
            .map(|x| x.folder.trim().to_string())
            .filter(|f| !f.is_empty() && crate::project::normalize_folder(f).is_dir())
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .map(|h| h.display().to_string())
                    .unwrap_or_default()
            })
    }

    /// Sends `query` to the AI, from the open project's folder (else home); the answer
    /// arrives in `search_ask`.
    pub(super) fn start_ask(
        &mut self,
        ctx: &egui::Context,
        query: String,
        ai_name: Option<&str>,
    ) {
        let folder = self.ask_folder();
        let prefer = ask_tool(ai_name);
        self.search_ask.question = query.clone();
        self.search_ask.folder = folder.clone();
        self.search_ask.running = true;
        self.search_ask.answer = None;
        let (slot, c) = (self.search_ask.result.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = crate::sync::ask(
                &folder,
                ask_prompt(&query, &folder),
                "mcp__orchestra,Read,Glob,Grep,WebSearch,WebFetch",
                20,
                prefer,
            )
            .map(|(a, tool)| (a, tool.label().to_string()));
            *slot.lock_or_recover() = Some(r);
            c.request_repaint();
        });
    }
}

/// The tool a quick question goes to, from `ask_ai_name`.
pub(super) fn ask_tool(ai_name: Option<&str>) -> Option<crate::sessions::Tool> {
    if ai_name == Some("Codex") {
        Some(crate::sessions::Tool::Codex)
    } else {
        Some(crate::sessions::Tool::ClaudeCode)
    }
}

pub(super) fn answer_view(ui: &mut egui::Ui, ask: &mut Ask, t: &Tone) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 22,
            right: 22,
            top: 6,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(WIDTH - 44.0);
            faces::Faces::OURS.apply(ui);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new(format!("« {} »", ask.question))
                    .size(13.0)
                    .color(t.tertiary),
            );
            match &ask.answer {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0));
                        ui.label(
                            RichText::new(crate::tr!(
                                "L'IA lit vos pages et vos projets…",
                                "The AI is reading your pages and projects…"
                            ))
                            .color(t.secondary),
                        );
                    });
                }
                Some(Err(e)) if e == crate::sync::AUTH_ERROR => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::sync::auth_error_text())
                                .color(super::style::ORANGE),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    let (mut login, mut in_term) = (false, false);
                    ui.horizontal(|ui| {
                        login = super::projects::action_link(
                            ui,
                            crate::tr!("Se reconnecter à Claude", "Sign in to Claude again"),
                        )
                        .clicked();
                        // Grey: signing in again is the way out, the one blue.
                        in_term = super::projects::quiet_link(
                            ui,
                            crate::tr!(
                                "Poser la question dans le terminal",
                                "Ask the question in the terminal"
                            ),
                            t,
                        )
                        .clicked();
                    });
                    if login {
                        super::term_ui::request_with_input(
                            ui.ctx(),
                            crate::tr!("Connexion · Claude Code", "Sign in · Claude Code"),
                            &ask.folder,
                            Some("claude".into()),
                            Some("/login".into()),
                        );
                        ask.close = true;
                    }
                    if in_term {
                        // Interactive Claude Code renews its sign-in by itself.
                        let cmd = format!(
                            "claude {}",
                            crate::sessions::launch_quote(&ask_prompt(&ask.question, &ask.folder))
                        );
                        super::term_ui::request(
                            ui.ctx(),
                            crate::tr!("Question · Claude Code", "Question · Claude Code"),
                            &ask.folder,
                            Some(cmd),
                        );
                        ask.close = true;
                    }
                }
                Some(Err(e)) => {
                    ui.label(
                        RichText::new(crate::trf!("Pas de réponse : {e}", "No answer: {e}"))
                            .color(super::style::RED),
                    );
                }
                Some(Ok((text, by))) => {
                    egui::ScrollArea::vertical()
                        .max_height(380.0)
                        .show(ui, |ui| {
                            super::rich::markdown(ui, text, 14.0, t);
                        });
                    ui.add_space(4.0);
                    let mut copy = false;
                    let mut again = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::trf!("Réponse de {by}", "Answer from {by}"))
                                .size(12.0)
                                .color(t.tertiary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            again = super::projects::action_link(
                                ui,
                                crate::tr!("Nouvelle question", "New question"),
                            )
                            .clicked();
                            copy = super::projects::quiet_link(ui, crate::tr!("Copier", "Copy"), t)
                                .clicked();
                        });
                    });
                    if copy {
                        ui.ctx().copy_text(text.clone());
                    }
                    if again {
                        ask.answer = None;
                    }
                }
            }
        });
}
