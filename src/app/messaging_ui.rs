//! Settings › Messaging: the Telegram or Discord bot through which Orchestra can reach the
//! person away from the computer, off by default (see messaging.rs).

use super::settings::{Look, button, dropdown, field, page_title, row, section, switch};
use super::*;
use crate::messaging::{self, Service};

/// The result of « Vérifier » for one service, filled off the UI thread.
type CheckSlot = std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>;

/// Settings › Messaging: the token being typed and the last connection check.
#[derive(Default)]
pub(super) struct BotCheck {
    typed: String,
    /// The check running off the UI thread, for this service.
    running: Option<(Service, CheckSlot)>,
    /// The last check: the bot's name, or why not.
    last: Option<(Service, Result<String, String>)>,
}

impl NotesApp {
    pub(super) fn tab_messaging(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Messagerie", "Messaging"),
            crate::tr!(
                "Un bot Telegram ou Discord par lequel Orchestra peut vous joindre loin de l'ordinateur",
                "A Telegram or Discord bot through which Orchestra can reach you away from the computer"
            ),
            t,
        );
        self.poll_bot_check(ui.ctx());
        section(ui, crate::tr!("Bot", "Bot"), t, l);
        let service = self.ws.settings.messaging.service;
        let names: Vec<&str> = Service::ALL.iter().map(|s| s.label()).collect();
        let current = Service::ALL.iter().position(|s| *s == service).unwrap_or(0);
        row(
            ui,
            crate::tr!("Service", "Service"),
            crate::tr!(
                "La messagerie où se trouve votre bot.",
                "The messaging service your bot lives on."
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(ui, "messaging-service", &names, current, t, l) {
                    let m = &mut self.ws.settings.messaging;
                    m.service = Service::ALL[i];
                    // The other service's bot is a new one: it starts switched off.
                    if m.service != service {
                        m.on = false;
                        self.bot_check.typed.clear();
                    }
                }
            },
        );
        let service = self.ws.settings.messaging.service;
        self.bot_token_row(ui, service, t, l);
        let kept = messaging::has_token(service);
        if kept {
            self.bot_check_row(ui, service, t, l);
        }
        section(ui, crate::tr!("Activation", "Switching on"), t, l);
        let mut on = self.ws.settings.messaging.active();
        let desc = if kept {
            crate::tr!(
                "Désactivé par défaut. Rien ne passe par le bot tant que c'est désactivé.",
                "Off by default. Nothing goes through the bot while it is off."
            )
        } else {
            crate::tr!(
                "Enregistrez d'abord le jeton du bot.",
                "Save the bot's token first."
            )
        };
        row(
            ui,
            crate::trf!(
                "Passer par le bot {}",
                "Go through the {} bot",
                service.label()
            )
            .as_str(),
            desc,
            t,
            |ui| {
                ui.add_enabled_ui(kept, |ui| {
                    if switch(ui, &mut on, l).changed() {
                        self.ws.settings.messaging.on = on;
                    }
                });
            },
        );
    }

    /// The bot token: a field to save it in the Keychain, or a button to remove the one kept.
    fn bot_token_row(&mut self, ui: &mut egui::Ui, service: Service, t: &Tone, l: &Look) {
        let kept = messaging::has_token(service);
        let desc = match (service, kept) {
            (Service::Telegram, false) => crate::tr!(
                "Créez un bot avec @BotFather dans Telegram, puis collez le jeton qu'il vous donne. Gardé dans le trousseau, jamais dans vos données.",
                "Make a bot with @BotFather in Telegram, then paste the token it gives you. Kept in the Keychain, never in your data."
            ),
            (Service::Discord, false) => crate::tr!(
                "Créez une application sur discord.com/developers, puis collez le jeton de son onglet « Bot ». Gardé dans le trousseau, jamais dans vos données.",
                "Make an application on discord.com/developers, then paste the token from its “Bot” tab. Kept in the Keychain, never in your data."
            ),
            (Service::Telegram, true) => crate::tr!(
                "Un jeton est enregistré. Il n'est envoyé qu'à Telegram.",
                "A token is saved. It is only sent to Telegram."
            ),
            (Service::Discord, true) => crate::tr!(
                "Un jeton est enregistré. Il n'est envoyé qu'à Discord.",
                "A token is saved. It is only sent to Discord."
            ),
        };
        let mut done: Option<Result<bool, String>> = None;
        let typed = &mut self.bot_check.typed;
        row(ui, crate::tr!("Jeton du bot", "Bot token"), desc, t, |ui| {
            if kept {
                if button(ui, crate::tr!("Retirer le jeton", "Remove the token"), t, l).clicked() {
                    done = Some(messaging::remove_token(service).map(|()| false));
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
                    input(ui, typed);
                    clicked
                } else {
                    input(ui, typed);
                    save(ui)
                };
                if clicked && !typed.trim().is_empty() {
                    done = Some(messaging::set_token(service, typed).map(|()| true));
                }
            }
        });
        match done {
            Some(Ok(saved)) => {
                self.bot_check.typed.clear();
                self.bot_check.last = None;
                if saved {
                    self.start_bot_check(service);
                } else {
                    // No token, no bot: it can't stay switched on.
                    self.ws.settings.messaging.on = false;
                }
            }
            Some(Err(e)) => self.fail(crate::trf!(
                "Jeton du bot non enregistré : {e}",
                "The bot token wasn't saved: {e}"
            )),
            None => {}
        }
    }

    /// « Vérifier »: whether the service knows the kept token, and the bot's name.
    fn bot_check_row(&mut self, ui: &mut egui::Ui, service: Service, t: &Tone, l: &Look) {
        let running = self
            .bot_check
            .running
            .as_ref()
            .is_some_and(|(s, _)| *s == service);
        let last = self
            .bot_check
            .last
            .as_ref()
            .filter(|(s, _)| *s == service)
            .map(|(_, r)| r.clone());
        let (desc, color) = match (&last, running) {
            (_, true) => (
                crate::tr!("Vérification…", "Checking…").to_string(),
                t.secondary,
            ),
            (Some(Ok(name)), _) => (
                crate::trf!("Relié au bot {}.", "Linked to the bot {}.", name),
                super::style::GREEN,
            ),
            (Some(Err(e)), _) => (e.clone(), super::style::RED),
            (None, _) => (
                crate::trf!(
                    "Demande à {} si le jeton est valable et le nom du bot.",
                    "Asks {} whether the token is valid, and the bot's name.",
                    service.label()
                ),
                t.secondary,
            ),
        };
        let mut start = false;
        row(ui, crate::tr!("Connexion", "Connection"), "", t, |ui| {
            ui.add_enabled_ui(!running, |ui| {
                start = button(ui, crate::tr!("Vérifier", "Check"), t, l).clicked();
            });
        });
        ui.add(egui::Label::new(RichText::new(desc).size(super::style::SMALL).color(color)).wrap());
        ui.add_space(8.0);
        if start {
            self.start_bot_check(service);
        }
    }

    fn start_bot_check(&mut self, service: Service) {
        let slot: CheckSlot = Default::default();
        let out = slot.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let got = messaging::check(service);
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
            ctx.request_repaint();
        });
        self.bot_check.running = Some((service, slot));
    }

    fn poll_bot_check(&mut self, ctx: &egui::Context) {
        let Some((service, slot)) = &self.bot_check.running else {
            return;
        };
        let got = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        match got {
            Some(r) => {
                self.bot_check.last = Some((*service, r));
                self.bot_check.running = None;
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }
}
