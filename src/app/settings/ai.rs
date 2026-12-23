//! Settings › IA › IA et comptes: the known AIs and their accounts, the subscription or API
//! key of each, what they used, and another MCP client.

use super::*;

impl NotesApp {
    pub(super) fn tab_ai(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("IA et comptes", "AIs and accounts"),
            crate::tr!(
                "Les IA branchées lisent et écrivent vos projets ; elles apparaissent sur les pages des projets",
                "The AIs plugged in read and write your projects; they show up on the project pages"
            ),
            t,
        );
        if self.ws.settings.new_ui {
            self.ai_cards(ui, t, l);
        } else {
            self.ai_list(ui, t, l);
        }
        let mcp = crate::tr!("Autre client MCP", "Other MCP client");
        folded_section(ui, crate::tr!("Avancé", "Advanced"), &[mcp], t, l, |ui| {
            self.mcp_client_settings(ui, t, l);
        });
    }

    /// « Autre client MCP »: what another app needs to start Orchestra's server itself.
    fn mcp_client_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "orchestra".into());
        let mut server = serde_json::json!({"command": exe, "args": ["mcp"]});
        if let Ok(d) = std::env::var("ORCHESTRA_DIR") {
            server["env"] = serde_json::json!({"ORCHESTRA_DIR": d});
        }
        let config =
            serde_json::to_string_pretty(&serde_json::json!({"mcpServers": {"orchestra": server}}))
                .unwrap_or_default();
        section(ui, crate::tr!("Autre client MCP", "Other MCP client"), t, l);
        let cmd = format!("{exe} mcp");
        row(
            ui,
            crate::tr!("Commande du serveur MCP", "MCP server command"),
            crate::tr!(
                "À donner à votre client MCP (Claude Desktop, Cursor, un modèle local…).",
                "To give to your MCP client (Claude Desktop, Cursor, a local model…)."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                    ui.ctx().copy_text(cmd.clone());
                    self.ack(crate::tr!("Commande copiée.", "Command copied."));
                }
            },
        );
        let mut c = cmd.clone();
        let code = Faces::in_ui(ui).code(13.0);
        ui.add(field(&mut c, "", f32::INFINITY, t, l).font(code.clone()));
        ui.add_space(8.0);
        row(
            ui,
            crate::tr!("Bloc de configuration", "Configuration block"),
            crate::tr!(
                "Le format attendu par la plupart des clients.",
                "The format most clients expect."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                    ui.ctx().copy_text(config.clone());
                    self.ack(crate::tr!("Configuration copiée.", "Configuration copied."));
                }
            },
        );
        let mut cfg = config.clone();
        ui.add(
            egui::TextEdit::multiline(&mut cfg)
                .font(code)
                .desired_width(f32::INFINITY)
                .desired_rows(8)
                .frame(
                    egui::Frame::new()
                        .fill(l.field)
                        .stroke(egui::Stroke::new(1.0, l.control_border))
                        .corner_radius(6.0)
                        .inner_margin(10.0),
                ),
        );
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Branchée ainsi, une app peut trouver, lire, écrire, modifier et ranger vos pages et vos bases de données. Ses modifications apparaissent dans Orchestra en une ou deux secondes.",
                    "Plugged in this way, an app can find, read, write, edit and organise your pages and databases. Its changes show up in Orchestra within a second or two."
                ))
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
    }

    /// The field that types the API key `var` into the Keychain, or removes the one kept there.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn key_field(
        &mut self,
        ui: &mut egui::Ui,
        var: &str,
        kept: bool,
        name: &str,
        desc: &str,
        t: &Tone,
        l: &Look,
    ) {
        let id = egui::Id::unique(("model-key", var));
        let mut typed: String = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let mut done = None;
        row(ui, name, desc, t, |ui| {
            if kept {
                if button(ui, crate::tr!("Retirer la clé", "Remove the key"), t, l).clicked() {
                    done = Some(crate::secret::remove_api_key(var));
                }
            } else {
                // In a narrow window the row runs left to right: the field stays first.
                let save = |ui: &mut egui::Ui| {
                    button(ui, crate::tr!("Enregistrer", "Save"), t, l).clicked()
                };
                let input = |ui: &mut egui::Ui, typed: &mut String| {
                    ui.add(field(typed, "", 200.0, t, l).password(true));
                };
                let clicked = if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    let clicked = save(ui);
                    input(ui, &mut typed);
                    clicked
                } else {
                    input(ui, &mut typed);
                    save(ui)
                };
                if clicked && !typed.trim().is_empty() {
                    done = Some(crate::secret::set_api_key(var, &typed));
                }
            }
        });
        match done {
            Some(Ok(())) => typed.clear(),
            Some(Err(e)) => self.fail(crate::trf!(
                "Clé API non enregistrée dans le trousseau : {e}",
                "The API key couldn't be changed in the Keychain: {e}"
            )),
            None => {}
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, typed));
    }

    /// One row per known AI: where it stands, and the button that plugs it in.
    fn ai_list(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::setup::Ai;
        section(ui, crate::tr!("Vos IA", "Your AIs"), t, l);
        let states = self.ais.states.lock_or_recover().clone();
        let busy = self.ais.busy.lock_or_recover().clone();
        let ctx = ui.ctx().clone();
        let mut acts = AiActs::default();
        let installing = self.ais.installing.map(|(a, ..)| a);
        let signing_in = self.ais.signing_in.is_some();
        let checking = states.is_none();
        if checking {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "Recherche des IA installées…",
                        "Checking for installed AIs…"
                    ))
                    .size(crate::app::style::SMALL)
                    .color(t.secondary),
                );
            });
        }
        for ai in Ai::ALL {
            if checking {
                continue;
            }
            let st = states
                .as_ref()
                .and_then(|s| s.iter().find(|x| x.ai == ai).cloned());
            let state = ai_state_text(ai, st.as_ref(), installing);
            let mut desc = format!("{} · {state}", ai.what());
            if let Some(account) = st.as_ref().and_then(|x| x.account.as_ref()) {
                desc.push_str(" · ");
                if ai == Ai::ClaudeCode && signing_in {
                    desc.push_str(crate::tr!(
                        "connexion en cours : terminez-la dans votre navigateur",
                        "signing in: finish in your browser"
                    ));
                } else {
                    desc.push_str(&account.describe());
                }
            }
            // An older Claude Code can't tell its account, nor sign in to one by a command.
            let more_accounts = st
                .as_ref()
                .is_some_and(|x| x.installed && (ai != Ai::ClaudeCode || x.account.is_some()));
            row(ui, ai.label(), &desc, t, |ui| {
                if busy.as_deref() == Some(ai.key()) {
                    ui.add(egui::Spinner::new().size(16.0));
                    return;
                }
                let Some(x) = st else { return };
                let b = Buttons::Settings(t, l);
                plug_buttons(ui, &x, installing, &mut acts, &b);
                if x.installed {
                    login_button(ui, &x, &mut acts, &b);
                }
            });
            self.added_accounts(ui, ai, more_accounts, t, l);
        }
        self.ai_settings_rows(ui, t, l, false);
        self.apply_ai_acts(&ctx, acts);
    }

    /// Under the AIs: plugging them at startup, looking for them again, the subscription or
    /// API key of each, the Claude subscription's use and, for the old interface (`cards`
    /// false), the other AIs' quotas, which the new one shows on each AI's card.
    pub(super) fn ai_settings_rows(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look, cards: bool) {
        let ctx = ui.ctx().clone();
        let mut auto =!self.ws.settings.no_auto_mcp;
        row(
            ui,
            crate::tr!("Au démarrage", "At startup"),
            crate::tr!(
                "Brancher les IA installées depuis la dernière fois (sauf celles que vous avez débranchées).",
                "Plug in the AIs installed since last time (except those you unplugged)."
            ),
            t,
            |ui| {
                if switch(ui, &mut auto, l).changed() {
                    self.ws.settings.no_auto_mcp = !auto;
                }
            },
        );
        row(
            ui,
            crate::tr!("Chercher les IA installées", "Look for installed AIs"),
            crate::tr!(
                "Après avoir installé une IA ou changé sa configuration.",
                "After installing an AI or changing its configuration."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Chercher les IA", "Look for AIs"), t, l).clicked() {
                    *self.ais.states.lock_or_recover() = None;
                    self.refresh_ais(&ctx, false);
                }
            },
        );
        // Subscription or API key, for each AI that bills by key.
        section(ui, crate::tr!("Abonnement ou clé API", "Subscription or API key"), t, l);
        for agent in crate::auto::Agent::ALL {
            if !crate::sync::API_KEY_AGENTS.contains(&agent) {
                continue;
            }
            let key = agent.ai().key();
            let mut api = self.ws.settings.api_mode(key);
            row(
                ui,
                &crate::trf!("{} : clé API", "{}: API key", agent.label()),
                crate::tr!(
                    "Désactivé : l'IA utilise votre abonnement. Activé : elle utilise la clé API gardée dans le trousseau et la dépense est facturée en dollars.",
                    "Off: the AI uses your subscription. On: it uses the API key kept in the Keychain and the spend is billed in dollars."
                ),
                t,
                |ui| {
                    if switch(ui, &mut api, l).changed() {
                        self.ws.settings.set_api_mode(key, api);
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                },
            );
            // The key that mode uses: the variable `sync::api_env` hands to this AI.
            let var = match agent {
                crate::auto::Agent::ClaudeCode => "ANTHROPIC_API_KEY",
                _ => "OPENAI_API_KEY",
            };
            let kept = !crate::secret::api_key(var).is_empty();
            let desc = if kept {
                crate::tr!(
                    "Une clé est enregistrée. Elle n'est utilisée que si le mode clé API est activé.",
                    "A key is saved. It is only used when the API key mode is on."
                )
            } else {
                crate::tr!(
                    "Utilisée seulement si le mode clé API est activé. Gardée dans le trousseau.",
                    "Used only when the API key mode is on. Kept in the Keychain."
                )
            };
            self.key_field(ui, var, kept, crate::tr!("Clé API", "API key"), desc, t, l);
        }
        // The Claude subscription.
        section(
            ui,
            crate::tr!("Abonnement Claude", "Claude subscription"),
            t,
            l,
        );
        let mut on = self.ais.tracking;
        row(
            ui,
            crate::tr!("Afficher l'utilisation", "Show the use"),
            crate::tr!(
                "Session de 5 h et semaine, telles que Claude Code les reçoit. Orchestra devient la ligne d'état de Claude Code (la vôtre continue de s'afficher) ; aucun jeton n'est lu.",
                "5-hour session and week, as Claude Code receives them. Orchestra becomes Claude Code's status line (yours keeps showing); no token is read."
            ),
            t,
            |ui| {
                if switch(ui, &mut on, l).changed() {
                    self.set_tracking(on);
                }
            },
        );
        match &self.ais.usage {
            _ if cards => {}
            Some(u) => {
                ui.add_space(4.0);
                crate::app::ai_ui::usage_strip(
                    ui,
                    crate::tr!("Abonnement Claude", "Claude subscription"),
                    u,
                    t,
                );
            }
            None if self.ais.tracking => {
                ui.label(RichText::new(crate::tr!("Les chiffres arrivent à la prochaine réponse de Claude Code (lancez-le depuis un projet).", "The figures arrive with Claude Code's next answer (start it from a project).")).size(13.0).color(t.tertiary));
            }
            None => {}
        }
        // The quota of the other plugged AIs: read when they tell it, else why not.
        let others = self.ais.others.clone();
        if !others.is_empty() && !cards {
            section(ui, crate::tr!("Quota des autres IA", "Quota of the other AIs"), t, l);
            for (agent, usage) in &others {
                let title = crate::app::ai_ui::quota_title(*agent);
                match (usage, crate::usage::unreadable_reason(*agent)) {
                    (Some(u), _) => {
                        crate::app::ai_ui::usage_strip(ui, &title, u, t);
                        if *agent == crate::auto::Agent::Vibe
                            && let Some(v) = &self.ais.vibe
                        {
                            crate::app::ai_ui::vibe_details(ui, v, t);
                        }
                    }
                    (None, None)
                        if *agent == crate::auto::Agent::Vibe && self.ais.vibe.is_some() =>
                    {
                        ui.label(RichText::new(&title).size(13.0).color(t.tertiary));
                        if let Some(v) = &self.ais.vibe {
                            crate::app::ai_ui::vibe_details(ui, v, t);
                            crate::app::ai_ui::vibe_budget_note(ui, v, t);
                        }
                    }
                    (None, why) => {
                        let why = why.map(str::to_string).or_else(|| {
                            (*agent == crate::auto::Agent::Copilot)
                                .then(crate::usage::copilot_quota_problem)
                                .flatten()
                        });
                        let why = why.unwrap_or_else(|| {
                            crate::trf!(
                                "Les chiffres arrivent à la prochaine réponse de {}.",
                                "The figures arrive with {}'s next answer.",
                                agent.label()
                            )
                        });
                        ui.label(
                            RichText::new(format!("{title} — {why}"))
                                .size(13.0)
                                .color(t.tertiary),
                        );
                    }
                }
                ui.add_space(4.0);
            }
        }
        // The RTK line of the sidebar's usage details sends here for how it is calculated.
        let rtk_shown = std::iter::once(crate::auto::Agent::ClaudeCode)
            .chain(others.iter().map(|(a, _)| *a))
            .any(|a| self.rtk_line_of(a).is_some());
        if rtk_shown {
            section(ui, crate::tr!("Économies RTK", "RTK savings"), t, l);
            crate::app::ai_ui::rtk_explanation(ui, t);
        }
    }

    /// Does what the AIs' buttons asked for, once they are all drawn.
    pub(in crate::app) fn apply_ai_acts(&mut self, ctx: &egui::Context, acts: AiActs) {
        if let Some((ai, on)) = acts.toggle {
            self.set_ai(ctx, ai, on);
        }
        if let Some(ai) = acts.install {
            self.watch_install(ai);
        }
        if acts.sign_in {
            self.watch_sign_in();
        }
        if let Some((title, cmd, input)) = acts.term {
            crate::app::term_ui::request_usual(ctx, &title, cmd, input);
            self.settings_tab = None;
        }
    }
}

/// What the AIs' buttons asked for, done once they are all drawn (`apply_ai_acts`).
#[derive(Default)]
pub(in crate::app) struct AiActs {
    /// Plug the AI in (true) or unplug it.
    toggle: Option<(crate::setup::Ai, bool)>,
    /// A command for the built-in terminal: its title, the command, what to type in it.
    term: Option<(String, String, Option<String>)>,
    /// The AI whose install was started.
    install: Option<crate::setup::Ai>,
    /// The sign-in of Claude Code's usual account was started: wait for it.
    sign_in: bool,
}

impl AiActs {
    /// Whether a command was asked for the terminal, and if so whether Orchestra watches
    /// it end by itself (an install, or the sign-in of Claude Code's usual account).
    pub(in crate::app) fn terminal(&self) -> Option<bool> {
        self.term
            .as_ref()
            .map(|_| self.install.is_some() || self.sign_in)
    }
}

/// The buttons of an AI's row: the settings window's (old interface) or the kit's.
pub(in crate::app) enum Buttons<'a> {
    Settings(&'a Tone, &'a Look),
    Kit,
}

impl Buttons<'_> {
    fn add(&self, ui: &mut egui::Ui, text: &str) -> egui::Response {
        match self {
            Buttons::Settings(t, l) => button(ui, text, t, l),
            Buttons::Kit => crate::app::parts::kit::button(ui, text, false),
        }
    }
}

/// Where an AI stands, in words: plugged in (here or into another Orchestra), installed only,
/// being installed (`installing`), absent; « vérification… » while not known (`st` None).
pub(in crate::app) fn ai_state_text(
    ai: crate::setup::Ai,
    st: Option<&crate::setup::AiState>,
    installing: Option<crate::setup::Ai>,
) -> String {
    match st {
        None => crate::tr!("vérification…", "checking…").to_string(),
        Some(x) if x.plugged => match &x.elsewhere {
            Some(c) => crate::trf!(
                "branchée sur un autre programme Orchestra que cette app ({c})",
                "plugged into another Orchestra program than this app ({c})"
            ),
            None => crate::tr!("branchée", "plugged in").to_string(),
        },
        Some(x) if x.installed => {
            crate::tr!("installée, pas branchée", "installed, not plugged in").to_string()
        }
        Some(_) if installing == Some(ai) => crate::tr!(
            "installation en cours dans le terminal ; branchée dès qu'elle est là",
            "installing in the terminal; plugged in as soon as it is there"
        )
        .to_string(),
        Some(_) => crate::tr!(
            "pas installée sur cette machine",
            "not installed on this computer"
        )
        .to_string(),
    }
}

/// The buttons that plug an AI in or out, or install it (`installing`: the AI whose install
/// runs in the terminal).
pub(in crate::app) fn plug_buttons(
    ui: &mut egui::Ui,
    x: &crate::setup::AiState,
    installing: Option<crate::setup::Ai>,
    acts: &mut AiActs,
    b: &Buttons,
) {
    use crate::setup::Ai;
    let ai = x.ai;
    if x.installed {
        if x.plugged {
            if x.elsewhere.is_some()
                && b.add(ui, crate::tr!("Rebrancher ici", "Plug in here"))
                    .on_hover_text(crate::tr!(
                        "Fait lancer à cette IA le serveur MCP de cette app",
                        "Makes this AI start this app's MCP server"
                    ))
                    .clicked()
            {
                acts.toggle = Some((ai, true));
            }
            if b.add(ui, crate::tr!("Débrancher", "Unplug"))
                .on_hover_text(crate::tr!(
                    "Retire seulement l'entrée « orchestra » de sa configuration",
                    "Only removes the « orchestra » entry from its configuration"
                ))
                .clicked()
            {
                acts.toggle = Some((ai, false));
            }
        } else if b.add(ui, crate::tr!("Brancher", "Plug in")).clicked() {
            acts.toggle = Some((ai, true));
        }
        return;
    }
    match &x.install {
        Some(crate::setup::Install::Run(cmd, how)) => {
            let label = if installing == Some(ai) {
                crate::tr!("Relancer l'installation", "Run the install again")
            } else {
                crate::tr!("Installer", "Install")
            };
            if b.add(ui, label)
                .on_hover_text({
                    let mut hover = crate::trf!("Lance « {cmd} » dans le terminal intégré ({how}). Orchestra la branche dès qu'elle est installée.", "Runs « {cmd} » in the built-in terminal ({how}). Orchestra plugs it in as soon as it is installed.");
                    if ai == Ai::ClaudeCode {
                        hover.push(' ');
                        hover.push_str(crate::tr!("La connexion à votre compte s'ouvre ensuite dans votre navigateur.", "Signing in to your account then opens in your browser."));
                    }
                    hover
                })
                .clicked()
            {
                acts.term = Some((crate::trf!("Installation · {}", "Installing · {}", ai.label()), cmd.clone(), None));
                acts.install = Some(ai);
            }
        }
        Some(crate::setup::Install::Download(url, why))
            if b.add(ui, crate::tr!("Télécharger", "Download"))
                .on_hover_text(format!("{why} · {url}"))
                .clicked() =>
        {
            let _ = crate::opener::open_url(url);
        }
        _ => {}
    }
}

/// « Se connecter » or « Changer de compte » for an installed AI's usual account, when it can
/// sign in by a command.
pub(in crate::app) fn login_button(
    ui: &mut egui::Ui,
    x: &crate::setup::AiState,
    acts: &mut AiActs,
    b: &Buttons,
) {
    let Some((cmd, input)) = x.login() else {
        return;
    };
    let label = if x.account.as_ref().is_some_and(|a| a.signed_in()) {
        crate::tr!("Changer de compte", "Switch account")
    } else {
        crate::tr!("Se connecter", "Sign in")
    };
    let hover = if x.account.is_some() {
        crate::trf!("Lance « {cmd} » dans le terminal intégré : la connexion à votre compte se fait dans votre navigateur. Orchestra ne voit ni mot de passe ni jeton.", "Runs « {cmd} » in the built-in terminal: you sign in to your account in your browser. Orchestra sees no password or token.")
    } else {
        crate::tr!("Ouvre l'IA dans le terminal intégré pour vous connecter à votre compte", "Opens the AI in the built-in terminal so you can sign in to your account").to_string()
    };
    if b.add(ui, label).on_hover_text(hover).clicked() {
        acts.sign_in = x.account.is_some();
        acts.term = Some((x.ai.label().to_string(), cmd.to_string(), (!input.is_empty()).then(|| input.to_string())));
    }
}
