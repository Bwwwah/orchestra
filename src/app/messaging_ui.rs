//! Settings › Messaging: the Telegram or Discord bot through which Orchestra can reach the
//! person away from the computer, off by default (see messaging.rs).

use super::settings::{Look, button, dropdown, field, page_title, row, section, switch};
use super::*;
use crate::messaging::{self, Service};

/// A result filled off the UI thread.
type Slot<T> = std::sync::Arc<std::sync::Mutex<Option<T>>>;

/// The result of « Vérifier » for one service.
type CheckSlot = Slot<Result<String, String>>;

/// The inbox messages the bot sent (with the id of the bot's message), and why it stopped
/// before the others.
type SendSlot = Slot<(Vec<(String, String)>, Option<String>)>;

/// What the person wrote to the bot, and where reading goes on from next time.
type ReadSlot = Slot<Result<(Vec<messaging::Incoming>, String), String>>;

/// How often the inbox is looked at for messages to send.
const SEND_EVERY: Duration = Duration::from_secs(3);
/// How often the bot is asked for replies, while a question it sent waits for the person.
const READ_EVERY: Duration = Duration::from_secs(5);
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
    /// The replies being read off the UI thread (for this service and chat), when they were
    /// last asked for, and when to try again after a failure, and why.
    reading: Option<(Service, String, ReadSlot)>,
    read_at: Option<Instant>,
    read_retry_at: Option<Instant>,
    read_error: Option<String>,
    /// What the bot says back to the person (an answer saved, why one wasn't), sent before
    /// the inbox's messages.
    notices: Vec<String>,
    /// The one-time code shown to link the person's account, while it waits to be sent.
    link: Option<messaging::LinkCode>,
    /// The bot already said that no account is linked (once until one is).
    told_unlinked: bool,
}

impl NotesApp {
    /// The bot's rounds: send what waits for it, and read the person's replies. The main
    /// window's alone: read twice, a reply would be lost for one of them.
    pub(super) fn messaging_tick(&mut self) {
        if !self.windows.main() {
            return;
        }
        self.bot_send_tick();
        self.bot_read_tick();
    }

    /// Read off the UI thread, while a question the bot sent waits for the person, what
    /// they wrote to the bot, and take each reply as the answer it gives (`messaging::take`).
    fn bot_read_tick(&mut self) {
        if let Some((service, chat, slot)) = &self.bot_check.reading {
            let Some(got) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                return;
            };
            let (service, chat) = (*service, chat.clone());
            self.bot_check.reading = None;
            let m = &self.ws.settings.messaging;
            // Switched off or moved elsewhere meanwhile: what was read is for nothing.
            if !(m.on || self.bot_check.link.is_some()) || m.service != service || m.chat != chat {
                return;
            }
            match got {
                Ok((replies, cursor)) => {
                    self.bot_check.read_error = None;
                    self.bot_check.read_retry_at = None;
                    if self.ws.settings.messaging.cursor != cursor {
                        self.ws.settings.messaging.cursor = cursor;
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                    for r in &replies {
                        if self.bot_check.link.as_ref().is_some_and(|c| c.sent_in(r)) {
                            self.link_bot_account(r);
                        } else if self.ws.settings.messaging.on
                            // Linking under way: the code first, nothing to say before it.
                            && !(self.ws.settings.messaging.user.is_empty()
                                && self.bot_check.link.is_some())
                        {
                            self.take_bot_reply(service, r);
                        }
                    }
                }
                Err(e) => {
                    self.bot_check.read_error = Some(e);
                    self.bot_check.read_retry_at = Some(Instant::now() + RETRY_AFTER);
                }
            }
        }
        let settings = &self.ws.settings.messaging;
        let now = crate::model::now_ms();
        let linking = self
            .bot_check
            .link
            .as_ref()
            .filter(|c| !c.expired(now))
            .map(|c| c.made);
        let waits = settings.on
            && self
                .ws
                .inbox
                .iter()
                .any(|m| !m.bot_msg.is_empty() && m.waits_for_person());
        if !(waits || linking.is_some())
            || self
                .bot_check
                .read_at
                .is_some_and(|t| t.elapsed() < READ_EVERY)
            || self
                .bot_check
                .read_retry_at
                .is_some_and(|t| Instant::now() < t)
        {
            return;
        }
        self.bot_check.read_at = Some(Instant::now());
        // Only now the Keychain: not on every frame.
        if !settings.reachable() {
            return;
        }
        let (service, chat) = (settings.service, settings.chat.clone());
        // Switched off: only what was written since the code was shown.
        let since = match linking {
            Some(made) if !settings.on => made,
            Some(made) => made.min(settings.since),
            None => settings.since,
        };
        let cursor = settings.cursor.clone();
        let slot: ReadSlot = Default::default();
        let out = slot.clone();
        let ctx = self.ctx.clone();
        let at = chat.clone();
        std::thread::spawn(move || {
            let got = messaging::incoming(service, &at, &cursor, since);
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
            ctx.request_repaint();
        });
        self.bot_check.reading = Some((service, chat, slot));
    }

    /// The link code came in `r`: its account is now the only one whose replies are taken.
    fn link_bot_account(&mut self, r: &messaging::Incoming) {
        self.bot_check.link = None;
        self.bot_check.told_unlinked = false;
        let m = &mut self.ws.settings.messaging;
        m.user = r.from.clone();
        m.user_name = r.name.trim().to_string();
        let name = if m.user_name.is_empty() {
            m.user.clone()
        } else {
            m.user_name.clone()
        };
        self.dirty_since.get_or_insert_with(Instant::now);
        self.bot_check.notices.push(messaging::linked_text());
        self.ack(crate::trf!(
            "Compte {} relié : Orchestra ne prendra que ses réponses.",
            "Account {} linked: Orchestra will only take its answers.",
            name
        ));
    }

    /// The person wrote `r` to the bot: the answer to a question, or a notice back.
    fn take_bot_reply(&mut self, service: Service, r: &messaging::Incoming) {
        let user = self.ws.settings.messaging.user.clone();
        // No account linked: the bot says how to link one once, not to every message.
        if user.is_empty() {
            if self.bot_check.told_unlinked {
                return;
            }
            self.bot_check.told_unlinked = true;
        }
        match messaging::take(&self.ws.inbox, service, &user, r) {
            messaging::Taken::Answer { id, text } => {
                let Some(m) = self.ws.inbox.iter_mut().find(|m| m.id == id) else {
                    return;
                };
                m.answer = text;
                m.answered_at = crate::model::now_ms();
                m.read = true;
                let title = m.title.clone();
                self.dirty_since.get_or_insert_with(Instant::now);
                self.bot_check.notices.push(messaging::answer_saved(&title));
                self.ack(crate::trf!(
                    "Réponse reçue par {} pour « {} » : l'IA la verra au prochain état des lieux du projet.",
                    "Answer received through {} for “{}”: the AI will see it in the project's next state of play.",
                    service.label(),
                    title.trim()
                ));
            }
            // Once per round: a busy group gets one notice, not one per message.
            messaging::Taken::Notice(text) => {
                if !self.bot_check.notices.contains(&text) {
                    self.bot_check.notices.push(text);
                }
            }
            messaging::Taken::Ignore => {}
        }
    }

    /// Send through the bot, off the UI thread, its notices and the inbox messages that wait
    /// for it (`messaging::to_send`), and mark those it took as sent.
    fn bot_send_tick(&mut self) {
        if let Some(slot) = &self.bot_check.sending {
            let Some((done, err)) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                return;
            };
            self.bot_check.sending = None;
            // The notices went first, in order: those sent are done with.
            let notices = done.iter().filter(|(id, _)| id.is_empty()).count();
            self.bot_check
                .notices
                .drain(..notices.min(self.bot_check.notices.len()));
            for (id, bot_msg) in done.iter().filter(|(id, _)| !id.is_empty()) {
                if let Some(m) = self.ws.inbox.iter_mut().find(|m| &m.id == id) {
                    m.sent_to_bot = true;
                    m.bot_msg = bot_msg.clone();
                }
            }
            if done.iter().any(|(id, _)| !id.is_empty()) {
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            self.bot_check.retry_at = err.as_ref().map(|_| Instant::now() + RETRY_AFTER);
            if err.is_some() || !done.is_empty() {
                self.bot_check.send_error = err;
            }
        }
        let settings = &self.ws.settings.messaging;
        // Switched off, only what the bot says back while linking (asked for by the person).
        if (!settings.on && self.bot_check.notices.is_empty())
            || self
                .bot_check
                .scanned
                .is_some_and(|t| t.elapsed() < SEND_EVERY)
            || self.bot_check.retry_at.is_some_and(|t| Instant::now() < t)
        {
            return;
        }
        self.bot_check.scanned = Some(Instant::now());
        // The notices first (no inbox id): the person is waiting for them.
        let notices = self
            .bot_check
            .notices
            .iter()
            .map(|n| (String::new(), n.clone()));
        let waiting = self.inbox_waiting();
        let inbox = messaging::to_send(&self.ws.inbox, &waiting, settings.since)
            .into_iter()
            .filter(|_| settings.on)
            .map(|(m, why)| {
                let project = self.ws.page(&m.project).map_or("", |p| p.title.as_str());
                (m.id.clone(), messaging::message_text(m, why, project))
            });
        let batch: Vec<(String, String)> = notices.chain(inbox).take(PER_ROUND).collect();
        // Only now the Keychain: not on every frame with nothing to send.
        if batch.is_empty() || !settings.reachable() {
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
                    Ok(bot_msg) => done.push((id, bot_msg)),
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
                        m.cursor.clear();
                        // An account of the other service: link it again.
                        m.user.clear();
                        m.user_name.clear();
                        self.bot_check.link = None;
                        self.bot_check.told_unlinked = false;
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
        let mut desc = if can {
            crate::tr!(
                "Désactivé par défaut. Une fois activé, le bot vous envoie ce qui arrive dans « À traiter » de la boîte de réception : les questions des IA, le travail à fusionner, les échecs, les maquettes à choisir (pas ce que vous avez déjà lu ni ce qui est plus ancien). Répondez au message d'une question depuis votre compte relié (ci-dessous) : votre réponse va à l'IA comme si vous l'aviez écrite dans Orchestra. Rien ne passe par le bot tant que c'est désactivé.",
                "Off by default. Once on, the bot sends you what comes to « To deal with » in the inbox: the AIs' questions, the work to merge, the failures, the mockups to choose (not what you already read nor what is older). Reply to a question's message from your linked account (below): your answer goes to the AI as if you had written it in Orchestra. Nothing goes through the bot while it is off."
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
        }
        .to_string();
        if !self.windows.main() {
            desc.push(' ');
            desc.push_str(crate::tr!(
                "Le bot suit l'espace de la première fenêtre d'Orchestra ouverte, pas celui de cette fenêtre.",
                "The bot follows the space of the first Orchestra window opened, not this window's."
            ));
        }
        row(
            ui,
            crate::trf!(
                "Passer par le bot {}",
                "Go through the {} bot",
                service.label()
            )
            .as_str(),
            &desc,
            t,
            |ui| {
                ui.add_enabled_ui(can, |ui| {
                    if switch(ui, &mut on, l).changed() {
                        let m = &mut self.ws.settings.messaging;
                        m.on = on;
                        if on {
                            // Only what comes from now on: never the inbox's history, nor
                            // what was written to the bot before.
                            m.since = crate::model::now_ms();
                            m.cursor.clear();
                            self.bot_check.send_error = None;
                            self.bot_check.retry_at = None;
                            self.bot_check.read_error = None;
                            self.bot_check.read_retry_at = None;
                            self.bot_check.told_unlinked = false;
                        }
                        self.bot_check.notices.clear();
                    }
                });
            },
        );
        self.bot_account_row(ui, service, kept && chat_ok, t, l);
        let send = self.bot_check.send_error.clone().map(|e| {
            crate::trf!(
                "Dernier envoi impossible, nouvel essai dans une minute : {}",
                "Last send failed, trying again in a minute: {}",
                e
            )
        });
        let read = self.bot_check.read_error.clone().map(|e| {
            crate::trf!(
                "Lecture de vos réponses impossible, nouvel essai dans une minute : {}",
                "Couldn't read your replies, trying again in a minute: {}",
                e
            )
        });
        let linking = self.bot_check.link.is_some();
        for e in [send, read].into_iter().flatten().filter(|_| on || linking) {
            ui.add(
                egui::Label::new(
                    RichText::new(e)
                        .size(super::style::SMALL)
                        .color(super::style::hues(ui).red),
                )
                .wrap(),
            );
        }
    }

    /// The person's own account, the only one whose replies are taken: linked by sending the
    /// bot a one-time code shown here (`can`: the bot's token and chat are saved).
    fn bot_account_row(
        &mut self,
        ui: &mut egui::Ui,
        service: Service,
        can: bool,
        t: &Tone,
        l: &Look,
    ) {
        let now = crate::model::now_ms();
        let m = &self.ws.settings.messaging;
        let linked = (!m.user.is_empty()).then(|| {
            if m.user_name.is_empty() {
                m.user.clone()
            } else {
                m.user_name.clone()
            }
        });
        let code = self.bot_check.link.clone();
        let place = match service {
            Service::Telegram => {
                crate::tr!("votre conversation avec le bot", "your chat with the bot")
            }
            Service::Discord => crate::tr!("le salon du bot", "the bot's channel"),
        };
        let desc = match (&code, &linked) {
            _ if !can => crate::tr!(
                "Enregistrez d'abord le jeton du bot et où il vous écrit.",
                "Save the bot's token and where it writes to you first."
            )
            .to_string(),
            (Some(c), _) if c.expired(now) => crate::tr!(
                "Le code a expiré sans être reçu : demandez-en un nouveau.",
                "The code expired before it came: ask for a new one."
            )
            .to_string(),
            (Some(_), _) => crate::trf!(
                "Envoyez ce code au bot dans {}, depuis votre propre compte. Il ne sert qu'une fois, pendant 10 minutes.",
                "Send this code to the bot in {}, from your own account. It works once, for 10 minutes.",
                place
            ),
            (None, Some(name)) => crate::trf!(
                "Orchestra ne prend que les réponses de {} : les messages des autres personnes du salon ou du groupe sont ignorés.",
                "Orchestra only takes the answers of {}: messages from other people in the channel or group are ignored.",
                name
            ),
            (None, None) => crate::tr!(
                "Aucun compte relié : le bot ne prend encore aucune réponse. Orchestra vous donne un code à usage unique à envoyer au bot depuis votre compte ; seul ce compte pourra répondre.",
                "No account linked: the bot takes no answer yet. Orchestra gives you a one-time code to send to the bot from your account; only that account will be able to answer."
            )
            .to_string(),
        };
        let (mut start, mut cancel, mut unlink) = (false, false, false);
        let pending = code.as_ref().filter(|c| !c.expired(now));
        row(
            ui,
            crate::tr!("Votre compte", "Your account"),
            &desc,
            t,
            |ui| {
                if !can {
                    ui.disable();
                }
                if let Some(c) = pending {
                    cancel = button(ui, crate::tr!("Annuler", "Cancel"), t, l).clicked();
                    ui.add(
                        egui::Label::new(RichText::new(&c.code).monospace().strong().color(t.text))
                            .selectable(true),
                    );
                } else if linked.is_some() {
                    unlink = button(ui, crate::tr!("Délier", "Unlink"), t, l).clicked();
                    start = button(
                        ui,
                        crate::tr!("Relier un autre compte", "Link another account"),
                        t,
                        l,
                    )
                    .clicked();
                } else {
                    start = button(ui, crate::tr!("Relier mon compte", "Link my account"), t, l)
                        .clicked();
                }
            },
        );
        if pending.is_some() {
            // The code expires on screen, and its arrival shows without a move of the mouse.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        if cancel {
            self.bot_check.link = None;
        }
        if unlink {
            let m = &mut self.ws.settings.messaging;
            m.user.clear();
            m.user_name.clear();
            self.bot_check.told_unlinked = false;
        }
        if start {
            match messaging::LinkCode::new(now) {
                Ok(c) => {
                    self.bot_check.link = Some(c);
                    // Read at once, without waiting for the last round's pause.
                    self.bot_check.read_at = None;
                    self.bot_check.read_retry_at = None;
                }
                Err(e) => self.fail(e),
            }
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
                m.cursor.clear();
                // The code shown was for the old place.
                self.bot_check.link = None;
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
                super::style::hues(ui).green,
            ),
            (Some(Err(e)), _) => (e.clone(), super::style::hues(ui).red),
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
                        "Orchestra est relié à ce bot : ce qui attend une action de votre part arrivera ici une fois l'envoi activé.",
                        "Orchestra is linked to this bot: what waits for something you do will come here once sending is on."
                    ),
                )
                .map(|_| ());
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
                "Créez une application sur discord.com/developers, puis collez le jeton de son onglet « Bot ». Dans ce même onglet, activez « Message Content Intent » pour que le bot lise vos réponses. Gardé dans le trousseau, jamais dans vos données.",
                "Make an application on discord.com/developers, then paste the token from its “Bot” tab. In that same tab, turn on “Message Content Intent” so that the bot reads your replies. Kept in the Keychain, never in your data."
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
                super::style::hues(ui).green,
            ),
            (Some(Err(e)), _) => (e.clone(), super::style::hues(ui).red),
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
