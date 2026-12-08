//! Settings › Messaging: the Telegram or Discord bot through which Orchestra can reach the
//! person away from the computer, off by default (see messaging.rs).

use super::settings::{Look, button, dropdown, field, page_title, row, section, switch};
use super::*;
use crate::messaging::{self, Service};

/// A result filled off the UI thread.
type Slot<T> = std::sync::Arc<std::sync::Mutex<Option<T>>>;

/// The result of « Vérifier » for one service.
type CheckSlot = Slot<Result<String, String>>;

/// The inbox messages the bot sent, and why it stopped before the others.
type SendSlot = Slot<(Vec<String>, Option<String>)>;

/// How often the inbox is looked at for messages to send.
const SEND_EVERY: Duration = Duration::from_secs(3);
/// After a failed send, how long before trying again.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// At most this many messages per round, so that a burst reaches the person a few at a time.
const PER_ROUND: usize = 5;

/// Settings › Messaging: the token being typed and the last connection check, and the
/// messages being sent through the bot.
#[derive(Default)]
pub(super) struct BotCheck {
    typed: String,
    /// The check running off the UI thread, for this service.
    running: Option<(Service, CheckSlot)>,
    /// The last check: the bot's name, or why not.
    last: Option<(Service, Result<String, String>)>,
    /// The chat or channel id being typed.
    chat_typed: String,
    /// The trial message being sent, then its result.
    trial: Option<Slot<Result<(), String>>>,
    trial_last: Option<Result<(), String>>,
    /// The inbox messages being sent off the UI thread.
    sending: Option<SendSlot>,
    /// When the inbox was last looked at, and when to try again after a failure.
    scanned: Option<Instant>,
    retry_at: Option<Instant>,
    /// Why the last send failed (cleared by the next one that works).
    send_error: Option<String>,
}

impl NotesApp {
    /// Send through the bot, off the UI thread, the inbox messages that wait for it
    /// (`messaging::to_send`), and mark those it took as sent.
    pub(super) fn messaging_tick(&mut self) {
        if let Some(slot) = &self.bot_check.sending {
            let Some((ids, err)) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                return;
            };
            self.bot_check.sending = None;
            for m in self.ws.inbox.iter_mut().filter(|m| ids.contains(&m.id)) {
                m.sent_to_bot = true;
            }
            if !ids.is_empty() {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            self.bot_check.retry_at = err.as_ref().map(|_| Instant::now() + RETRY_AFTER);
            if err.is_some() || !ids.is_empty() {
                self.bot_check.send_error = err;
            }
        }
        let settings = &self.ws.settings.messaging;
        if !settings.on
            || self
                .bot_check
                .scanned
                .is_some_and(|t| t.elapsed() < SEND_EVERY)
            || self.bot_check.retry_at.is_some_and(|t| Instant::now() < t)
        {
            return;
        }
        self.bot_check.scanned = Some(Instant::now());
        let batch: Vec<(String, String)> = messaging::to_send(&self.ws.inbox, settings.since)
            .into_iter()
            .take(PER_ROUND)
            .map(|m| {
                let project = self.ws.page(&m.project).map_or("", |p| p.title.as_str());
                (m.id.clone(), messaging::message_text(m, project))
            })
            .collect();
        // Only now the Keychain: not on every frame with nothing to send.
        if batch.is_empty() || !settings.active() {
            return;
        }
        let (service, chat) = (settings.service, settings.chat.clone());
        let slot: SendSlot = Default::default();
        let out = slot.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut done = vec![];
            let mut err = None;
            for (id, text) in batch {
                match messaging::send(service, &chat, &text) {
                    Ok(()) => done.push(id),
                    Err(e) => {
                        err = Some(e);
                        break;
                    }
                }
            }
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some((done, err));
            ctx.request_repaint();
        });
        self.bot_check.sending = Some(slot);
    }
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
                        m.chat.clear();
                        self.bot_check.typed.clear();
                        self.bot_check.chat_typed.clear();
                        self.bot_check.trial_last = None;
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
        self.bot_chat_rows(ui, service, kept, t, l);
        let chat_ok = messaging::chat_shape(service, &self.ws.settings.messaging.chat).is_ok();
        section(ui, crate::tr!("Activation", "Switching on"), t, l);
        let mut on = self.ws.settings.messaging.active();
        let can = kept && chat_ok;
        let desc = if can {
            crate::tr!(
                "Désactivé par défaut. Une fois activé, le bot vous envoie les questions des IA qui vous attendent et les fins de session, dès leur arrivée dans la boîte de réception (pas celles déjà lues ni les plus anciennes). Rien ne passe par le bot tant que c'est désactivé.",
                "Off by default. Once on, the bot sends you the AIs' questions that wait for you and the ends of sessions, as they come to the inbox (not those already read nor older ones). Nothing goes through the bot while it is off."
            )
        } else if kept {
            crate::tr!(
                "Enregistrez d'abord où le bot écrit.",
                "Save first where the bot writes."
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
                ui.add_enabled_ui(can, |ui| {
                    if switch(ui, &mut on, l).changed() {
                        let m = &mut self.ws.settings.messaging;
                        m.on = on;
                        if on {
                            // Only what comes from now on: never the inbox's history.
                            m.since = crate::model::now_ms();
                            self.bot_check.send_error = None;
                            self.bot_check.retry_at = None;
                        }
                    }
                });
            },
        );
        if let Some(e) = self.bot_check.send_error.clone().filter(|_| on) {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::trf!(
                        "Dernier envoi impossible, nouvel essai dans une minute : {}",
                        "Last send failed, trying again in a minute: {}",
                        e
                    ))
                    .size(super::style::SMALL)
                    .color(super::style::RED),
                )
                .wrap(),
            );
        }
    }

    /// Where the bot writes: a Telegram chat id or a Discord channel id, and a trial message.
    fn bot_chat_rows(
        &mut self,
        ui: &mut egui::Ui,
        service: Service,
        kept: bool,
        t: &Tone,
        l: &Look,
    ) {
        self.poll_trial(ui.ctx());
        let chat = self.ws.settings.messaging.chat.clone();
        let label = crate::tr!("Où le bot vous écrit", "Where the bot writes to you");
        let (desc, hint) = match service {
            _ if !kept && chat.is_empty() => (
                crate::tr!(
                    "Enregistrez d'abord le jeton du bot.",
                    "Save the bot's token first."
                ),
                "",
            ),
            Service::Telegram => (
                crate::tr!(
                    "L'identifiant de votre conversation avec le bot, en chiffres. Écrivez d'abord à votre bot, puis demandez votre identifiant à @userinfobot.",
                    "The id of your chat with the bot, in digits. Write to your bot first, then ask @userinfobot for your id."
                ),
                "123456789",
            ),
            Service::Discord => (
                crate::tr!(
                    "L'identifiant du salon où le bot écrit : activez le mode développeur de Discord, puis clic droit sur le salon › Copier l'identifiant. Le bot doit être invité sur ce serveur.",
                    "The id of the channel where the bot writes: turn on Discord's developer mode, then right-click the channel › Copy ID. The bot must be invited to that server."
                ),
                "123456789012345678",
            ),
        };
        let mut done: Option<Result<String, String>> = None;
        let typed = &mut self.bot_check.chat_typed;
        row(ui, label, desc, t, |ui| {
            // Nothing to write to before the bot is known.
            if !kept && chat.is_empty() {
                ui.disable();
            }
            if !chat.is_empty() {
                if button(ui, crate::tr!("Changer", "Change"), t, l).clicked() {
                    done = Some(Ok(String::new()));
                }
                ui.label(RichText::new(&chat).color(t.secondary));
            } else {
                // In a narrow window the row runs left to right: the field stays first.
                let save = |ui: &mut egui::Ui| {
                    button(ui, crate::tr!("Enregistrer", "Save"), t, l).clicked()
                };
                let input = |ui: &mut egui::Ui, typed: &mut String| {
                    ui.add(field(typed, hint, 200.0, t, l));
                };
                let clicked = if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    let clicked = save(ui);
                    input(ui, typed);
                    clicked
                } else {
                    input(ui, typed);
                    save(ui)
                };
                if kept && clicked && !typed.trim().is_empty() {
                    done = Some(messaging::chat_shape(service, typed));
                }
            }
        });
        match done {
            Some(Ok(id)) => {
                let m = &mut self.ws.settings.messaging;
                if id.is_empty() {
                    // Nowhere to write: it can't stay switched on.
                    m.on = false;
                    self.bot_check.chat_typed = m.chat.clone();
                } else {
                    self.bot_check.chat_typed.clear();
                }
                m.chat = id;
                self.bot_check.trial_last = None;
            }
            Some(Err(e)) => self.fail(e),
            None => {}
        }
        let chat = self.ws.settings.messaging.chat.clone();
        if !kept || chat.is_empty() {
            return;
        }
        let running = self.bot_check.trial.is_some();
        let (desc, color) = match (&self.bot_check.trial_last, running) {
            (_, true) => (crate::tr!("Envoi…", "Sending…").to_string(), t.secondary),
            (Some(Ok(())), _) => (
                crate::tr!(
                    "Message d'essai envoyé : regardez s'il est arrivé.",
                    "Trial message sent: see whether it arrived."
                )
                .to_string(),
                super::style::GREEN,
            ),
            (Some(Err(e)), _) => (e.clone(), super::style::RED),
            (None, _) => (
                crate::tr!(
                    "Envoie un court message pour vérifier que le bot peut vous écrire.",
                    "Sends a short message to check that the bot can write to you."
                )
                .to_string(),
                t.secondary,
            ),
        };
        let mut start = false;
        row(ui, crate::tr!("Essai", "Trial"), "", t, |ui| {
            ui.add_enabled_ui(!running, |ui| {
                start = button(ui, crate::tr!("Envoyer un essai", "Send a trial"), t, l).clicked();
            });
        });
        ui.add(egui::Label::new(RichText::new(desc).size(super::style::SMALL).color(color)).wrap());
        ui.add_space(8.0);
        if start {
            let slot: Slot<Result<(), String>> = Default::default();
            let out = slot.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let got = messaging::send(
                    service,
                    &chat,
                    crate::tr!(
                        "Orchestra est relié à ce bot : les questions des IA et les fins de session arriveront ici une fois l'envoi activé.",
                        "Orchestra is linked to this bot: the AIs' questions and the ends of sessions will come here once sending is on."
                    ),
                );
                *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
                ctx.request_repaint();
            });
            self.bot_check.trial = Some(slot);
        }
    }

    fn poll_trial(&mut self, ctx: &egui::Context) {
        let Some(slot) = &self.bot_check.trial else {
            return;
        };
        let got = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        match got {
            Some(r) => {
                self.bot_check.trial_last = Some(r);
                self.bot_check.trial = None;
            }
            None => ctx.request_repaint_after(Duration::from_millis(200)),
        }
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
                // The shape of a token, as an example (Discord's are too long to show).
                let hint = match service {
                    Service::Telegram => "123456:ABC…",
                    Service::Discord => "",
                };
                let input = |ui: &mut egui::Ui, typed: &mut String| {
                    ui.add(field(typed, hint, 200.0, t, l).password(true));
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
