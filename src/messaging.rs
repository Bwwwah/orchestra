//! Messaging: a Telegram or Discord bot through which Orchestra can reach the person away
//! from the computer (Settings › Messaging).
//!
//! Off by default: nothing goes through the bot until the person switches it on, and it can
//! only be switched on once a bot token is kept. The token goes to the Keychain (secret.rs),
//! never to workspace.json. The calls go through `curl`, everything handed over on its
//! standard input: the token (part of Telegram's address) never shows on a command line.
//! Nothing the bot sends holds a secret, a full path or a file's content (`safe_text`).

use crate::attention::Why;
use crate::model::InboxMsg;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::Stdio;

/// The messaging service whose bot Orchestra goes through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    #[default]
    Telegram,
    Discord,
}

impl Service {
    pub const ALL: [Service; 2] = [Service::Telegram, Service::Discord];

    pub fn label(self) -> &'static str {
        match self {
            Service::Telegram => "Telegram",
            Service::Discord => "Discord",
        }
    }

    /// The name its token is kept under in the Keychain (`secret::api_key`).
    fn secret_name(self) -> &'static str {
        match self {
            Service::Telegram => "telegram-bot",
            Service::Discord => "discord-bot",
        }
    }
}

/// Settings › Messaging, kept in workspace.json (never the token).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MessagingSettings {
    /// The person switched the bot on. Off by default.
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub service: Service,
    /// Where the bot writes: a Telegram chat id, or a Discord channel id (see `chat_shape`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat: String,
    /// When the person last switched the bot on (ms): only the messages that came to the
    /// inbox since are sent, never its history.
    #[serde(default, skip_serializing_if = "crate::model::is_zero")]
    pub since: u64,
    /// Where reading the replies goes on from: Telegram's next update id, or the last
    /// Discord message read (digits). Empty: from `since`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cursor: String,
    /// The person's own account on `service` (its id), linked with a one-time code
    /// (`LinkCode`): the only one whose replies are taken. Empty: none yet, no reply taken.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user: String,
    /// That account's name, as the service gave it (« @dupont »), to show in Settings.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_name: String,
}

impl MessagingSettings {
    /// Whether Orchestra may go through the bot: switched on, its token still kept, and
    /// somewhere to write.
    pub fn active(&self) -> bool {
        self.on && self.reachable()
    }

    /// Whether the bot can be reached, switched on or not: its token kept, and somewhere
    /// to write.
    pub fn reachable(&self) -> bool {
        has_token(self.service) && chat_shape(self.service, &self.chat).is_ok()
    }
}

/// How long a link code (`LinkCode`) can be sent to the bot: 10 minutes.
pub const LINK_FOR_MS: u64 = 10 * 60 * 1000;

/// The letters of a link code: no 0/O, 1/I/L, nothing to mistake.
const CODE_LETTERS: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

/// A one-time code the person sends to the bot from their own account, so that Orchestra
/// knows whose replies to take (`MessagingSettings::user`). Kept in memory only: it is good
/// once, for `LINK_FOR_MS`, and a new one replaces it.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkCode {
    /// « 4K7P-Q2M9 ».
    pub code: String,
    /// When it was made (ms).
    pub made: u64,
}

impl LinkCode {
    /// A new code made at `now` (ms), from the system's randomness.
    pub fn new(now: u64) -> Result<LinkCode, String> {
        let mut b = [0u8; 8];
        getrandom::getrandom(&mut b).map_err(|e| e.to_string())?;
        let mut code = String::new();
        for (i, x) in b.iter().enumerate() {
            if i == 4 {
                code.push('-');
            }
            code.push(CODE_LETTERS[*x as usize % CODE_LETTERS.len()] as char);
        }
        Ok(LinkCode { code, made: now })
    }

    pub fn expired(&self, now: u64) -> bool {
        now > self.made + LINK_FOR_MS
    }

    /// Whether `r` is this code, sent from an account while it was good. Case, spaces and
    /// dashes don't count, nor a « /start » first (Telegram's button).
    pub fn sent_in(&self, r: &Incoming) -> bool {
        let plain = |s: &str| -> String {
            s.chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .collect::<String>()
                .to_ascii_uppercase()
        };
        let text = r.text.trim();
        let text = text.strip_prefix("/start").unwrap_or(text);
        !r.from.is_empty()
            && r.at >= self.made
            && !self.expired(r.at)
            && plain(text) == plain(&self.code)
    }
}

/// What the bot writes once the person's account is linked.
pub fn linked_text() -> String {
    crate::tr!(
        "✅ Compte relié : Orchestra prendra vos réponses aux questions des IA, et seulement les vôtres.",
        "✅ Account linked: Orchestra will take your answers to the AIs' questions, and only yours."
    )
    .to_string()
}

/// The inbox messages to send through the bot: those « À traiter » (`waiting`, by their place
/// in `inbox`), come since the bot was switched on (`since`), not read yet in Orchestra, and
/// never sent before. Oldest first.
pub fn to_send<'a>(
    inbox: &'a [InboxMsg],
    waiting: &[(usize, Why)],
    since: u64,
) -> Vec<(&'a InboxMsg, Why)> {
    let all = waiting.iter().filter_map(|(i, why)| Some((inbox.get(*i)?, *why)));
    all.filter(|(m, _)| m.at >= since && !m.read && !m.sent_to_bot)
        .collect()
}

/// How the bot's message about something « À traiter » starts.
fn head(why: Why) -> &'static str {
    match why {
        Why::Question => crate::tr!("❓ Question d'une IA", "❓ Question from an AI"),
        Why::Mockup => crate::tr!("🎨 Maquette à choisir", "🎨 Mockup to choose"),
        Why::Approval => crate::tr!("🔐 Une IA attend ton accord", "🔐 An AI waits for your approval"),
        Why::Security => crate::tr!("🔐 Sécurité : à regarder", "🔐 Security: to look at"),
        Why::Failure => crate::tr!("⚠️ Échec à régler", "⚠️ Failure to settle"),
        Why::SentBack => crate::tr!("↩️ Travail renvoyé", "↩️ Work sent back"),
        Why::Merge => crate::tr!("✅ Travail à relire et fusionner", "✅ Work to read and merge"),
        Why::Skill => crate::tr!("🧩 Skill à autoriser", "🧩 Skill to allow"),
        Why::Debate => crate::tr!("⚖️ Débat à trancher", "⚖️ Debate to decide"),
    }
}

/// What the bot writes for `m`, in plain text (`project`: its project's title, if any),
/// cut to what both services take in one message. An error's text, a security point or a
/// debate's synthesis may quote a file: only their title leaves the computer.
pub fn message_text(m: &InboxMsg, why: Why, project: &str) -> String {
    let mut out = head(why).to_string();
    if !project.trim().is_empty() {
        out.push_str(" · ");
        out.push_str(project.trim());
    }
    let (body, _) = crate::model::split_analysis(&m.text);
    let quotes = matches!(why, Why::Failure | Why::Security | Why::SentBack | Why::Debate);
    let body = if quotes {
        crate::tr!(
            "Le détail est dans la boîte de réception d'Orchestra.",
            "The details are in Orchestra's inbox."
        )
    } else {
        body
    };
    for part in [m.title.trim(), body.trim()] {
        if !part.is_empty() {
            out.push_str("\n\n");
            out.push_str(part);
        }
    }
    if m.kind == "question" {
        // The responder's options, numbered: a reply « 2 » picks the second (`take`).
        if !m.options.is_empty() {
            out.push_str("\n\n");
            out.push_str(crate::tr!("Options :", "Options:"));
            for (i, o) in m.options.iter().enumerate() {
                out.push_str(&format!("\n{}. {}", i + 1, o.trim()));
            }
        }
        out.push_str("\n\n");
        out.push_str(if m.options.is_empty() {
            crate::tr!(
                "Pour répondre, répondez à ce message (ou dans la boîte de réception d'Orchestra).",
                "To answer, reply to this message (or in Orchestra's inbox)."
            )
        } else {
            crate::tr!(
                "Pour répondre, répondez à ce message par un numéro ou par votre propre réponse (ou dans la boîte de réception d'Orchestra).",
                "To answer, reply to this message with a number or your own answer (or in Orchestra's inbox)."
            )
        });
    }
    cut(&safe_text(&out), MAX_CHARS)
}

/// A message the person wrote to the bot.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    /// The bot's message it replies to (`InboxMsg::bot_msg`), if it is a reply.
    pub to: Option<String>,
    pub text: String,
    /// When it was written (ms).
    pub at: u64,
    /// The account that wrote it (its id on the service; "" if unknown).
    pub from: String,
    /// That account's name (« @dupont »).
    pub name: String,
}

/// What a message to the bot does.
#[derive(Clone, Debug, PartialEq)]
pub enum Taken {
    /// It answers the inbox question `id` with `text`.
    Answer { id: String, text: String },
    /// It answers nothing: the bot says why.
    Notice(String),
    /// Nothing to do (a message written before the question it could answer).
    Ignore,
}

/// What `r` does: only a message from the linked account `user` does anything. A reply to a
/// question the bot sent answers it; a plain message answers the only question sent through
/// the bot that waits for the person, if it came after it.
pub fn take(inbox: &[InboxMsg], service: Service, user: &str, r: &Incoming) -> Taken {
    let text = r.text.trim();
    let notice = |s: &str| Taken::Notice(s.to_string());
    if user.is_empty() {
        return notice(crate::tr!(
            "Orchestra ne prend encore aucune réponse : dans Paramètres › Messagerie, cliquez « Relier mon compte », puis envoyez ici le code affiché.",
            "Orchestra takes no answer yet: in Settings › Messaging, click “Link my account”, then send the code shown here."
        ));
    }
    // Someone else in the chat or channel: never an answer, and nothing said back.
    if r.from != user {
        return Taken::Ignore;
    }
    let answer = |m: &InboxMsg| {
        if text.is_empty() {
            return notice(match service {
                Service::Telegram => crate::tr!(
                    "Répondez par un message écrit : Orchestra ne lit que le texte.",
                    "Reply with a written message: Orchestra only reads text."
                ),
                // Without the « Message Content Intent », Discord hands the bot no text.
                Service::Discord => crate::tr!(
                    "Orchestra ne peut pas lire ce message : sur discord.com/developers, activez « Message Content Intent » dans l'onglet « Bot » de votre application, puis répondez à nouveau.",
                    "Orchestra can't read this message: on discord.com/developers, turn on “Message Content Intent” in the “Bot” tab of your application, then reply again."
                ),
            });
        }
        if !m.waits_for_person() {
            return notice(crate::tr!(
                "Cette question a déjà une réponse : changez-la dans la boîte de réception d'Orchestra.",
                "This question already has an answer: change it in Orchestra's inbox."
            ));
        }
        Taken::Answer {
            id: m.id.clone(),
            text: answer_from(m, text),
        }
    };
    if let Some(to) = r.to.as_deref().filter(|t| !t.is_empty())
        && let Some(m) = inbox.iter().find(|m| m.bot_msg == to)
    {
        if m.kind != "question" {
            return notice(crate::tr!(
                "Ce message n'attend pas de réponse : seules les questions des IA en attendent une.",
                "This message waits for no answer: only the AIs' questions do."
            ));
        }
        return answer(m);
    }
    let sent: Vec<&InboxMsg> = inbox
        .iter()
        .filter(|m| !m.bot_msg.is_empty() && m.waits_for_person())
        .collect();
    let after: Vec<&InboxMsg> = sent.iter().copied().filter(|m| m.at <= r.at).collect();
    match after.as_slice() {
        [m] => answer(m),
        [] if sent.is_empty() => notice(crate::tr!(
            "Aucune question n'attend votre réponse.",
            "No question waits for your answer."
        )),
        [] => Taken::Ignore,
        many => Taken::Notice(crate::trf!(
            "{} questions attendent votre réponse : répondez directement au message de celle que vous voulez.",
            "{} questions wait for your answer: reply directly to the message of the one you mean.",
            many.len()
        )),
    }
}

/// The answer `text` gives to `m`: one of the responder's options when it is its number
/// (« 2 », « 2. »), else the text itself.
fn answer_from(m: &InboxMsg, text: &str) -> String {
    let picked = text
        .trim_end_matches(['.', ')'])
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| m.options.get(i));
    match picked {
        Some(o) => o.trim().to_string(),
        None => crate::richtext::clean(text, 8000),
    }
}

/// What the bot writes once it took an answer.
pub fn answer_saved(title: &str) -> String {
    cut(
        &crate::trf!(
            "✅ Réponse enregistrée pour « {} » : l'IA la verra au prochain état des lieux du projet.",
            "✅ Answer saved for “{}”: the AI will see it in the project's next state of play.",
            title.trim()
        ),
        MAX_CHARS,
    )
}

/// Discord takes 2,000 characters in a message, Telegram 4,096.
const MAX_CHARS: usize = 1900;

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// What the bot of `token` really sends for `text`: `safe_text`, without the bot's own token
/// even in a form not recognised as a key, cut to what both services take.
fn outgoing(text: &str, token: &str) -> String {
    cut(&safe_text(&without(text, token)), MAX_CHARS)
}

/// What stands, in a message of the bot, for a file's content left out.
fn content_left_out() -> &'static str {
    crate::tr!(
        "[contenu de fichier non envoyé : à lire dans Orchestra]",
        "[file content not sent: read it in Orchestra]"
    )
}

/// `text` fit to leave the computer through a bot: no secret (masked « ••• »), no full path
/// (only its last name, « …/main.rs »), no file content (a fenced block or a private key, left
/// out). It errs on the side of hiding too much: the whole text stays in Orchestra's inbox.
/// Masked before it is cut: half a key would no longer be recognised.
pub fn safe_text(text: &str) -> String {
    filtered(text, true)
}

/// `text` without the secrets recognised in it, for what stays in Orchestra (the team
/// discussion): the same masks as `safe_text`, its paths and its code kept.
pub fn without_secrets(text: &str) -> String {
    filtered(text, false)
}

/// `safe_text` when it goes `outside` Orchestra, else `without_secrets`.
fn filtered(text: &str, outside: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    // The fence (« ``` », « ~~~ ») of the block being left out, or the end of a private key.
    let mut inside: Option<&str> = None;
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(end) = inside {
            if t.starts_with(end) {
                inside = None;
            }
            continue;
        }
        if outside && let Some(fence) = ["```", "~~~"].into_iter().find(|f| t.starts_with(f)) {
            inside = Some(fence);
            lines.push(content_left_out().to_string());
            continue;
        }
        if let Some(at) = line.find("-----BEGIN") {
            if !line[at..].contains("-----END") {
                inside = Some("-----END");
            }
            lines.push(format!("{}{}", safe_line(&line[..at], outside), crate::risk::MASK));
            continue;
        }
        lines.push(safe_line(line, outside));
    }
    lines.join("\n")
}

/// One line of `filtered`: its secrets masked and, `outside`, its full paths shortened.
fn safe_line(line: &str, outside: bool) -> String {
    let runs = runs(line);
    let mut out = String::new();
    // The word before was a secret's name followed by « : » (« token: », « mot de passe : »).
    let mut named = false;
    let mut last_name = false;
    let mut i = 0;
    while i < runs.len() {
        let w = runs[i];
        i += 1;
        if w.starts_with(char::is_whitespace) {
            out.push_str(w);
            continue;
        }
        let (lead, core, mut trail) = punct(w);
        if outside && full_path(core) {
            // A name with spaces (« Application Support/orchestra ») goes on in the next word.
            let mut path = core.to_string();
            while runs.get(i) == Some(&" ")
                && let Some(next) = runs.get(i + 1)
                && let ("", c, t) = punct(next)
                && c.contains('/')
                && !c.starts_with('/')
                && !c.contains("://")
            {
                path.push(' ');
                path.push_str(c);
                trail = t;
                i += 2;
            }
            out.push_str(lead);
            out.push_str(&short_path(&path));
            out.push_str(trail);
            last_name = false;
            named = false;
            continue;
        }
        // Whatever follows a secret's name is its value, whatever its shape (« token : hunter »).
        if named {
            out.push_str(lead);
            out.push_str(crate::risk::MASK);
            out.push_str(trail);
            named = false;
            continue;
        }
        let name = core.trim_end_matches(':');
        named = (core.ends_with(':') && secret_word(name)) || (core == ":" && last_name);
        last_name = secret_word(name);
        out.push_str(&mask_keys(w));
    }
    out
}

/// A name whose value is a secret, in English (`risk::secret_name`) or in French
/// (« mot de passe », « jeton », « clé »).
fn secret_word(name: &str) -> bool {
    let n = name.to_lowercase();
    crate::risk::secret_name(&n)
        || matches!(
            n.as_str(),
            "passe" | "jeton" | "clé" | "clef" | "cle" | "mdp"
        )
}

/// `line` cut into its runs of spaces and of the rest, in order.
fn runs(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev = None;
    for (i, c) in line.char_indices() {
        let space = c.is_whitespace();
        if prev.is_some_and(|p| p != space) {
            out.push(&line[start..i]);
            start = i;
        }
        prev = Some(space);
    }
    if start < line.len() {
        out.push(&line[start..]);
    }
    out
}

/// `word` as what opens it (« ( », « ` », « « »), its core, and what closes it (« ), », « . »).
fn punct(word: &str) -> (&str, &str, &str) {
    let lead = word.len()
        - word
            .trim_start_matches(['(', '[', '«', '"', '\'', '`', '<'])
            .len();
    let rest = &word[lead..];
    let core = rest.trim_end_matches([')', ']', '»', '"', '\'', '`', '>', '.', ',', ';', '!', '?']);
    (&word[..lead], core, &rest[core.len()..])
}

/// Whether `word` is a full path on this computer: from the root (`/Users/…`, two names at
/// least), the home (`~/…`, `$HOME/…`), a drive (`C:\…`) or a `file://` address.
fn full_path(word: &str) -> bool {
    let word = word.strip_prefix("file://").unwrap_or(word);
    let b = word.as_bytes();
    let rooted = word.starts_with('/')
        && b.get(1)
            .is_some_and(|c| c.is_ascii_alphanumeric() || b"._".contains(c))
        && word[1..].contains('/');
    let home = word.starts_with("~/") || word.starts_with("$HOME/") || word.starts_with("${HOME}/");
    let drive = b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/');
    rooted || home || drive
}

/// A full path as its last name only: « …/main.rs ».
fn short_path(path: &str) -> String {
    match path.split(['/', '\\']).rfind(|p| !p.is_empty()) {
        Some(name) => format!("…/{name}"),
        None => "…".to_string(),
    }
}

/// `word` with what is secret in it masked: the value given to a secret's name
/// (`password=…`), the sign-in of an address (`https://user:pass@host`), the keys.
fn mask_keys(word: &str) -> String {
    let mask = crate::risk::MASK;
    if let Some(eq) = word.find('=') {
        let name = word[..eq].trim_start_matches(['(', '"', '\'', '`', '-', '$']);
        let name = name.trim_end_matches(['"', '\'']);
        if secret_word(name) && eq + 1 < word.len() {
            return format!("{}{mask}", &word[..=eq]);
        }
    }
    let mut word = word.to_string();
    if let Some(s) = word.find("://") {
        let host = s + 3;
        let end = word[host..]
            .find(['/', '?', '#'])
            .map_or(word.len(), |e| host + e);
        if let Some(at) = word[host..end].rfind('@') {
            word.replace_range(host..host + at, mask);
        }
    }
    let in_key = |x: char| x.is_ascii_alphanumeric() || "_-.+/=".contains(x);
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let parts: Vec<&str> = run.split_inclusive(['/', '=']).collect();
        for p in parts {
            let sep = p.ends_with(['/', '=']);
            let body = if sep { &p[..p.len() - 1] } else { p };
            if crate::risk::keylike(body) {
                out.push_str(mask);
            } else {
                out.push_str(body);
            }
            if sep {
                out.push_str(&p[p.len() - 1..]);
            }
        }
        run.clear();
    };
    for c in word.chars() {
        if in_key(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Whether `chat` names where the bot writes: a Telegram chat id (digits, `-` first for a
/// group), or a Discord channel id (digits). The trimmed id, or why not.
pub fn chat_shape(service: Service, chat: &str) -> Result<String, String> {
    let chat = chat.trim();
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit());
    let ok = match service {
        Service::Telegram => digits(chat.strip_prefix('-').unwrap_or(chat)),
        Service::Discord => chat.len() >= 15 && digits(chat),
    };
    if ok {
        Ok(chat.to_string())
    } else {
        Err(match service {
            Service::Telegram => crate::tr!(
                "Ce n'est pas un identifiant de conversation Telegram : des chiffres, comme 123456789.",
                "This isn't a Telegram chat id: digits, like 123456789."
            ),
            Service::Discord => crate::tr!(
                "Ce n'est pas un identifiant de salon Discord : une longue suite de chiffres.",
                "This isn't a Discord channel id: a long string of digits."
            ),
        }
        .to_string())
    }
}

/// The bot token kept for `service` ("" when none).
pub fn token(service: Service) -> String {
    crate::secret::api_key(service.secret_name())
}

pub fn has_token(service: Service) -> bool {
    !token(service).is_empty()
}

/// Keep `typed` as the bot token of `service`, once it looks like one.
pub fn set_token(service: Service, typed: &str) -> Result<(), String> {
    let typed = typed.trim();
    token_shape(service, typed)?;
    crate::secret::set_api_key(service.secret_name(), typed)
}

/// Forget the bot token of `service`.
pub fn remove_token(service: Service) -> Result<(), String> {
    crate::secret::remove_api_key(service.secret_name())
}

/// Whether `token` has the shape of a bot token of `service`: Telegram's is
/// `<bot id>:<secret>`, Discord's three parts joined by dots. Only letters, digits, `_` and
/// `-` are taken, so a token can never change the address or the header it goes in.
pub fn token_shape(service: Service, token: &str) -> Result<(), String> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    let ok = match service {
        Service::Telegram => token.split_once(':').is_some_and(|(id, secret)| {
            !id.is_empty()
                && id.chars().all(|c| c.is_ascii_digit())
                && secret.len() >= 30
                && plain(secret)
        }),
        Service::Discord => {
            let parts: Vec<&str> = token.split('.').collect();
            token.len() >= 50 && parts.len() == 3 && parts.iter().all(|p| plain(p))
        }
    };
    if ok {
        Ok(())
    } else {
        Err(match service {
            Service::Telegram => crate::tr!(
                "Ce n'est pas un jeton de bot Telegram : il ressemble à 123456789:AAH… (donné par @BotFather).",
                "This isn't a Telegram bot token: it looks like 123456789:AAH… (given by @BotFather)."
            ),
            Service::Discord => crate::tr!(
                "Ce n'est pas un jeton de bot Discord : trois parties séparées par des points (onglet « Bot » de votre application).",
                "This isn't a Discord bot token: three parts joined by dots (the “Bot” tab of your application)."
            ),
        }
        .to_string())
    }
}

/// A value between quotes in a `curl` config file (the token has no quote nor backslash:
/// see `token_shape`).
fn quoted(value: &str) -> String {
    let v: String = value
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n'))
        .collect();
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The `curl` config that asks `service` who the bot of `token` is.
fn whoami_config(service: Service, token: &str) -> String {
    match service {
        Service::Telegram => format!(
            "url = {}\n",
            quoted(&format!("https://api.telegram.org/bot{token}/getMe"))
        ),
        Service::Discord => format!(
            "url = {}\nheader = {}\n",
            quoted("https://discord.com/api/v10/users/@me"),
            quoted(&format!("Authorization: Bot {token}"))
        ),
    }
}

/// The bot's name from `service`'s answer to « who am I » (HTTP `status`, `body`), or why not.
fn bot_name(service: Service, status: u16, body: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    if status == 401 || status == 403 || status == 404 {
        return Err(crate::trf!(
            "{} refuse ce jeton : vérifiez-le ou créez-en un nouveau.",
            "{} refuses this token: check it or make a new one.",
            service.label()
        ));
    }
    let name = match service {
        Service::Telegram if v["ok"] == true => {
            v["result"]["username"].as_str().map(|u| format!("@{u}"))
        }
        Service::Discord if status == 200 => v["username"].as_str().map(str::to_string),
        _ => None,
    };
    name.filter(|n| !n.trim().is_empty()).ok_or_else(|| {
        crate::trf!(
            "Réponse inattendue de {} (erreur {}).",
            "Unexpected answer from {} (error {}).",
            service.label(),
            status
        )
    })
}

/// `text` with every copy of `token` hidden, so that an error never shows it.
fn without(text: &str, token: &str) -> String {
    if token.is_empty() {
        text.to_string()
    } else {
        text.replace(token, "…")
    }
}

/// The `curl` config that has the bot of `token` write `text` in `chat` (checked by
/// `chat_shape`). The text goes in a JSON body, as plain text: no Telegram markup, and no
/// Discord mention (`@everyone`…) pings anyone.
fn send_config(service: Service, token: &str, chat: &str, text: &str) -> String {
    let (url, auth, body) = match service {
        Service::Telegram => (
            format!("https://api.telegram.org/bot{token}/sendMessage"),
            None,
            serde_json::json!({ "chat_id": chat, "text": text }),
        ),
        Service::Discord => (
            format!("https://discord.com/api/v10/channels/{chat}/messages"),
            Some(format!("Authorization: Bot {token}")),
            serde_json::json!({ "content": text, "allowed_mentions": { "parse": [] } }),
        ),
    };
    config(&url, auth.as_deref(), Some(&body))
}

/// A `curl` config for `url`, with the `auth` header and the JSON `body` (a POST) if any.
fn config(url: &str, auth: Option<&str>, body: Option<&serde_json::Value>) -> String {
    let mut c = format!("url = {}\n", quoted(url));
    if let Some(auth) = auth {
        c.push_str(&format!("header = {}\n", quoted(auth)));
    }
    if let Some(body) = body {
        c.push_str(&format!(
            "header = {}\n",
            quoted("Content-Type: application/json")
        ));
        // serde_json writes no raw line break: the body stays on its line.
        c.push_str(&format!("data-raw = {}\n", quoted(&body.to_string())));
    }
    c
}

/// The `curl` config that reads what was written to the bot since `cursor` (see
/// `MessagingSettings::cursor`; empty: since `since`), in `chat` (checked by `chat_shape`).
fn read_config(service: Service, token: &str, chat: &str, cursor: &str, since: u64) -> String {
    let digits =
        !cursor.is_empty() && cursor.len() <= 20 && cursor.chars().all(|c| c.is_ascii_digit());
    match service {
        Service::Telegram => {
            let mut body = serde_json::json!({ "timeout": 0, "allowed_updates": ["message"] });
            if digits {
                body["offset"] = cursor.parse::<u64>().unwrap_or(0).into();
            }
            config(
                &format!("https://api.telegram.org/bot{token}/getUpdates"),
                None,
                Some(&body),
            )
        }
        Service::Discord => {
            let after = if digits {
                cursor.to_string()
            } else {
                snowflake(since).to_string()
            };
            config(
                &format!(
                    "https://discord.com/api/v10/channels/{chat}/messages?after={after}&limit=50"
                ),
                Some(&format!("Authorization: Bot {token}")),
                None,
            )
        }
    }
}

/// Discord's ids tell when they were made: ms since 2015.
const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// The smallest Discord id made at `ms`.
fn snowflake(ms: u64) -> u64 {
    ms.saturating_sub(DISCORD_EPOCH) << 22
}

/// The messages the person wrote, read from `service`'s answer `v` (`chat`: where the bot
/// writes; only messages since `since`), and where reading goes on from next time.
fn incoming_in(
    service: Service,
    v: &serde_json::Value,
    chat: &str,
    since: u64,
) -> (Vec<Incoming>, Option<String>) {
    let mut out = vec![];
    let mut next = None;
    match service {
        Service::Telegram => {
            for u in v["result"].as_array().into_iter().flatten() {
                if let Some(id) = u["update_id"].as_u64() {
                    next = Some((id + 1).to_string());
                }
                let m = &u["message"];
                let from_chat = m["chat"]["id"].as_i64().map(|i| i.to_string());
                if m.is_null() || m["from"]["is_bot"] == true || from_chat.as_deref() != Some(chat)
                {
                    continue;
                }
                // Telegram dates to the second: the end of it.
                let at = m["date"].as_u64().unwrap_or(0) * 1000 + 999;
                if at < since {
                    continue;
                }
                let from = &m["from"];
                let name = match from["username"].as_str() {
                    Some(u) => format!("@{u}"),
                    None => from["first_name"].as_str().unwrap_or("").to_string(),
                };
                out.push(Incoming {
                    to: m["reply_to_message"]["message_id"]
                        .as_i64()
                        .map(|i| i.to_string()),
                    text: m["text"].as_str().unwrap_or("").to_string(),
                    at,
                    from: from["id"]
                        .as_i64()
                        .map(|i| i.to_string())
                        .unwrap_or_default(),
                    name,
                });
            }
        }
        Service::Discord => {
            // Newest first: put back in order.
            let mut ms: Vec<(u64, &serde_json::Value)> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| Some((m["id"].as_str()?.parse().ok()?, m)))
                .collect();
            ms.sort_by_key(|(id, _)| *id);
            for (id, m) in ms {
                next = Some(id.to_string());
                if m["author"]["bot"] == true {
                    continue;
                }
                // Type 19: a reply (a message reference can also be a forward).
                let to = (m["type"] == 19)
                    .then(|| m["message_reference"]["message_id"].as_str())
                    .flatten()
                    .map(str::to_string);
                let author = &m["author"];
                out.push(Incoming {
                    to,
                    text: m["content"].as_str().unwrap_or("").to_string(),
                    at: (id >> 22) + DISCORD_EPOCH,
                    from: author["id"].as_str().unwrap_or("").to_string(),
                    name: author["global_name"]
                        .as_str()
                        .or(author["username"].as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    (out, next)
}

/// The id `service` gave to the message it took (its answer `v`).
fn sent_id(service: Service, v: &serde_json::Value) -> String {
    let id = match service {
        Service::Telegram => &v["result"]["message_id"],
        Service::Discord => &v["id"],
    };
    match id {
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => s.clone(),
        _ => String::new(),
    }
}

/// Whether `service` took the message (HTTP `status`, `body`): the id it gave it ("" if
/// none), or why not.
fn sent(service: Service, status: u16, body: &str) -> Result<String, String> {
    accepted(service, status, body).map(|v| sent_id(service, &v))
}

/// `service`'s answer (HTTP `status`, `body`) when it did what was asked, or why not.
fn accepted(service: Service, status: u16, body: &str) -> Result<serde_json::Value, String> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let ok = match service {
        Service::Telegram => v["ok"] == true,
        Service::Discord => (200..300).contains(&status),
    };
    if ok {
        return Ok(v);
    }
    if status == 401 {
        return Err(crate::trf!(
            "{} refuse ce jeton : vérifiez-le ou créez-en un nouveau.",
            "{} refuses this token: check it or make a new one.",
            service.label()
        ));
    }
    let said = match service {
        Service::Telegram => v["description"].as_str(),
        Service::Discord => v["message"].as_str(),
    }
    .unwrap_or("")
    .chars()
    .take(200)
    .collect::<String>();
    Err(match (service, status) {
        (Service::Telegram, 400 | 403) => crate::trf!(
            "Telegram ne peut pas écrire dans cette conversation : écrivez d'abord à votre bot, puis vérifiez l'identifiant ({}).",
            "Telegram can't write in this chat: write to your bot first, then check the id ({}).",
            said
        ),
        (Service::Telegram, 409) => crate::trf!(
            "Telegram : un autre programme lit déjà les messages de ce bot ; donnez à Orchestra un bot à lui ({}).",
            "Telegram: another program already reads this bot's messages; give Orchestra a bot of its own ({}).",
            said
        ),
        (Service::Discord, 403 | 404) => crate::trf!(
            "Discord ne laisse pas le bot écrire dans ce salon : invitez-le sur le serveur avec le droit d'envoyer des messages, puis vérifiez l'identifiant ({}).",
            "Discord doesn't let the bot write in this channel: invite it to the server with the right to send messages, then check the id ({}).",
            said
        ),
        _ => crate::trf!(
            "Réponse inattendue de {} (erreur {}).",
            "Unexpected answer from {} (error {}).",
            service.label(),
            status
        ),
    })
}

/// Have the bot of `service` write `text` in `chat`: the id of its message ("" if the
/// service gave none). Runs `curl` and waits for it (up to 20 s): call it off the UI thread.
/// Whatever `text` holds, no secret, full path or file content leaves (`outgoing`).
pub fn send(service: Service, chat: &str, text: &str) -> Result<String, String> {
    let token = token(service);
    if token.is_empty() {
        return Err(crate::tr!("Aucun jeton enregistré.", "No token saved.").into());
    }
    token_shape(service, &token)?;
    let chat = chat_shape(service, chat)?;
    let text = outgoing(text, &token);
    let (status, body) = run_curl(service, &token, &send_config(service, &token, &chat, &text))?;
    sent(service, status, &body).map_err(|e| without(&e, &token))
}

/// What the person wrote to the bot of `service` in `chat` since `cursor` (or since
/// `since`), and where to go on from next time (`cursor` itself when nothing came). Runs
/// `curl` and waits for it (up to 20 s): call it off the UI thread.
pub fn incoming(
    service: Service,
    chat: &str,
    cursor: &str,
    since: u64,
) -> Result<(Vec<Incoming>, String), String> {
    let token = token(service);
    if token.is_empty() {
        return Err(crate::tr!("Aucun jeton enregistré.", "No token saved.").into());
    }
    token_shape(service, &token)?;
    let chat = chat_shape(service, chat)?;
    let config = read_config(service, &token, &chat, cursor, since);
    let (status, body) = run_curl(service, &token, &config)?;
    let v = accepted(service, status, &body).map_err(|e| without(&e, &token))?;
    let (got, next) = incoming_in(service, &v, &chat, since);
    Ok((got, next.unwrap_or_else(|| cursor.to_string())))
}

/// Ask `service` who the bot of the kept token is: its name (« @orchestra_bot »), or why not.
/// Runs `curl` and waits for it (up to 20 s): call it off the UI thread.
pub fn check(service: Service) -> Result<String, String> {
    let token = token(service);
    if token.is_empty() {
        return Err(crate::tr!("Aucun jeton enregistré.", "No token saved.").into());
    }
    token_shape(service, &token)?;
    let (status, body) = run_curl(service, &token, &whoami_config(service, &token))?;
    bot_name(service, status, &body).map_err(|e| without(&e, &token))
}

/// Run `curl` with `config` on its standard input: the HTTP status and the body, or why
/// it couldn't reach `service` (never showing `token`).
fn run_curl(service: Service, token: &str, config: &str) -> Result<(u16, String), String> {
    let path = crate::sync::shell_path();
    let curl = crate::sync::which("curl", &path)
        .ok_or(crate::tr!("« curl » introuvable.", "« curl » not found."))?;
    // `-q` first: the person's .curlrc doesn't apply. No redirect is followed, so the token
    // only ever goes to the service's own address.
    let mut child = crate::proc::command(curl)
        .args(["-q", "-sS", "--globoff", "--proto", "=https"])
        .args(["--connect-timeout", "10", "--max-time", "20"])
        .args(["-w", "\n%{http_code}", "-K", "-"])
        .env("PATH", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&o.stdout);
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let said = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(without(
            &crate::trf!(
                "{} injoignable : êtes-vous connecté à Internet ? ({})",
                "{} unreachable: are you online? ({})",
                service.label(),
                said.trim()
            ),
            token,
        ));
    }
    let (body, code) = out.rsplit_once('\n').unwrap_or(("", &out));
    Ok((code.trim().parse().unwrap_or(0), body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TELEGRAM: &str = "123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw";

    fn discord_token() -> String {
        format!("{}.{}.{}", "x".repeat(20), "y".repeat(8), "z".repeat(24))
    }

    #[test]
    fn off_by_default_and_in_older_files() {
        let s: MessagingSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, MessagingSettings::default());
        assert!(!s.on);
        assert_eq!(s.service, Service::Telegram);
        let s: MessagingSettings =
            serde_json::from_str(r#"{"on":true,"service":"discord"}"#).unwrap();
        assert!(s.on);
        assert_eq!(s.service, Service::Discord);
    }

    #[test]
    fn only_a_bot_token_is_taken() {
        let discord = discord_token();
        assert!(token_shape(Service::Telegram, TELEGRAM).is_ok());
        assert!(token_shape(Service::Discord, &discord).is_ok());
        assert!(token_shape(Service::Telegram, &discord).is_err());
        assert!(token_shape(Service::Discord, TELEGRAM).is_err());
        assert!(token_shape(Service::Telegram, "").is_err());
        assert!(token_shape(Service::Telegram, "abc:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw").is_err());
        // Nothing that could change the address or end the line it is written in.
        for bad in ["/../getUpdates", "\"", "\n", " ", "?x=1", "#"] {
            let t = format!("{TELEGRAM}{bad}");
            assert!(token_shape(Service::Telegram, &t).is_err(), "{bad:?}");
            let d = format!("{discord}{bad}");
            assert!(token_shape(Service::Discord, &d).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_token_only_goes_to_the_service() {
        let c = whoami_config(Service::Telegram, TELEGRAM);
        assert_eq!(
            c,
            format!("url = \"https://api.telegram.org/bot{TELEGRAM}/getMe\"\n")
        );
        let discord = discord_token();
        let c = whoami_config(Service::Discord, &discord);
        assert!(c.starts_with("url = \"https://discord.com/api/v10/users/@me\"\n"));
        assert!(c.contains(&format!("header = \"Authorization: Bot {discord}\"")));
    }

    #[test]
    fn the_bot_is_named_or_the_refusal_said() {
        let ok = r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"O","username":"orchestra_bot"}}"#;
        assert_eq!(
            bot_name(Service::Telegram, 200, ok).unwrap(),
            "@orchestra_bot"
        );
        let refused = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
        let e = bot_name(Service::Telegram, 401, refused).unwrap_err();
        assert!(e.contains("Telegram"), "{e}");
        let ok = r#"{"id":"1","username":"Orchestra","bot":true}"#;
        assert_eq!(bot_name(Service::Discord, 200, ok).unwrap(), "Orchestra");
        let e = bot_name(Service::Discord, 401, r#"{"message":"401: Unauthorized"}"#).unwrap_err();
        assert!(e.contains("Discord"), "{e}");
        assert!(bot_name(Service::Discord, 500, "<html>").is_err());
    }

    #[test]
    fn an_error_never_shows_the_token() {
        let e = format!("could not reach https://api.telegram.org/bot{TELEGRAM}/getMe");
        assert!(!without(&e, TELEGRAM).contains(TELEGRAM));
    }

    fn msg(id: &str, kind: &str, at: u64) -> InboxMsg {
        InboxMsg {
            id: id.into(),
            kind: kind.into(),
            at,
            title: format!("titre {id}"),
            ..Default::default()
        }
    }

    #[test]
    fn only_what_waits_for_the_person_is_sent_once() {
        let mut read = msg("read", "fin", 20);
        read.read = true;
        let mut sent = msg("sent", "question", 20);
        sent.sent_to_bot = true;
        let inbox = vec![
            msg("old", "question", 5),
            msg("q", "question", 10),
            msg("report", "rapport", 20),
            msg("error", "erreur", 20),
            read,
            sent,
            msg("end", "fin", 30),
        ];
        // All but the report.
        let waiting = [
            (0, Why::Question),
            (1, Why::Question),
            (3, Why::Failure),
            (4, Why::Merge),
            (5, Why::Question),
            (6, Why::Merge),
        ];
        let sent = to_send(&inbox, &waiting, 10);
        let ids: Vec<&str> = sent.iter().map(|(m, _)| m.id.as_str()).collect();
        assert_eq!(ids, ["q", "error", "end"]);
    }

    #[test]
    fn what_an_error_or_a_security_point_quotes_stays_in_orchestra() {
        let mut e = msg("e", "erreur", 1);
        e.text = "assertion failed: let prix = 12;".into();
        for why in [Why::Failure, Why::Security, Why::SentBack, Why::Debate] {
            let t = message_text(&e, why, "Site");
            assert!(t.contains("titre e") && t.contains("Site"), "{t}");
            assert!(!t.contains("prix"), "{t}");
        }
    }

    #[test]
    fn the_message_says_what_and_where_in_plain_text() {
        let mut q = msg("q", "question", 1);
        q.title = "Quelle base de données ?".into();
        q.text = format!(
            "SQLite ou Postgres ?\n\n{} rien trouvé.",
            crate::model::ANALYSIS_MARK
        );
        let t = message_text(&q, Why::Question, "Orchestra");
        assert!(t.contains("Orchestra"), "{t}");
        assert!(t.contains("Quelle base de données ?"), "{t}");
        assert!(t.contains("SQLite ou Postgres ?"), "{t}");
        // The responder's analysis stays in Orchestra.
        assert!(!t.contains("rien trouvé"), "{t}");
        let mut end = msg("end", "fin", 1);
        end.text = "x".repeat(5000);
        let t = message_text(&end, Why::Merge, "");
        assert!(t.chars().count() <= MAX_CHARS, "{}", t.chars().count());
        assert!(t.ends_with('…'));
    }

    #[test]
    fn no_secret_leaves_through_the_bot() {
        let key = concat!("sk-ant-", "api03-AbCdEf0123456789GhIjKl");
        let gh = concat!("ghp_", "0123456789abcdefABCDEF0123456789abcd");
        for (text, gone) in [
            (format!("La clé {key} marche-t-elle ?"), key),
            (format!("export GITHUB_TOKEN={gh}"), gh),
            ("password=hunter2 est refusé".to_string(), "hunter2"),
            ("API_KEY: x9Yq-77rT est-il bon ?".to_string(), "x9Yq-77rT"),
            ("mot de passe : Az3!kq".to_string(), "Az3!kq"),
            ("token : Az3-kq9".to_string(), "Az3-kq9"),
            (
                "Clone https://bob:s3cret@git.example.com/x".to_string(),
                "s3cret",
            ),
            (format!("Bearer {gh}"), gh),
        ] {
            let safe = safe_text(&text);
            assert!(!safe.contains(gone), "{text} → {safe}");
            assert!(safe.contains(crate::risk::MASK), "{text} → {safe}");
        }
        // A value of letters only is masked too: the name decides, not the value's shape.
        for (text, gone) in [("token : hunter", "hunter"), ("password: secret", "secret")] {
            let safe = safe_text(text);
            assert!(!safe.contains(gone), "{text} → {safe}");
        }
        // Only the word right after the name: the rest of the line stays readable.
        assert_eq!(
            safe_text("Quel token : l'ancien ou le nouveau ?"),
            format!("Quel token : {} ou le nouveau ?", crate::risk::MASK)
        );
        // The address itself stays.
        assert!(safe_text("https://bob:pw@git.example.com/x").contains("git.example.com/x"));
        // A private key: nothing of it.
        let pem = concat!(
            "Voici :\n-----BEGIN OPENSSH PRIVATE",
            " KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE",
            " KEY-----\nOK ?"
        );
        let safe = safe_text(pem);
        assert!(!safe.contains("b3BlbnNzaC1rZXktdjEAAAAA"), "{safe}");
        assert!(!safe.contains("PRIVATE KEY"), "{safe}");
        assert!(
            safe.starts_with("Voici :") && safe.ends_with("OK ?"),
            "{safe}"
        );
    }

    #[test]
    fn no_full_path_leaves_through_the_bot() {
        for (text, kept, gone) in [
            (
                "Voir /Users/dupont/Code/app/src/main.rs.",
                "…/main.rs.",
                "dupont",
            ),
            ("(~/Code/app/Cargo.toml)", "(…/Cargo.toml)", "Code/app"),
            ("`/home/dupont/x/y.txt`", "`…/y.txt`", "dupont"),
            ("C:\\Users\\dupont\\a.txt", "…/a.txt", "dupont"),
            ("file:///Users/dupont/a.txt", "…/a.txt", "dupont"),
            ("$HOME/.ssh/config", "…/config", ".ssh"),
            (
                "dans /Users/dupont/Library/Application Support/orchestra/worktrees ?",
                "dans …/worktrees ?",
                "dupont",
            ),
        ] {
            let safe = safe_text(text);
            assert!(safe.contains(kept), "{text} → {safe}");
            assert!(!safe.contains(gone), "{text} → {safe}");
        }
        // Not full paths: a project's own path, a command, an address, a date.
        for text in [
            "src/app/main.rs et and/or",
            "/start",
            "https://github.com/x/y",
            "le 08/12/2026",
        ] {
            assert_eq!(safe_text(text), text);
        }
    }

    #[test]
    fn what_stays_in_orchestra_keeps_its_paths_and_its_code_but_no_secret() {
        let text = "Voir /Users/dupont/app/main.rs :\n```rust\nfn main() {}\nlet password=hunter2\n```";
        assert_eq!(
            without_secrets(text),
            text.replace("hunter2", crate::risk::MASK)
        );
        let pem = concat!(
            "Clé :\n```\n-----BEGIN PRIVATE",
            " KEY-----\nb3BlbnNzaC1\n-----END PRIVATE",
            " KEY-----\n```\nOK ?"
        );
        let safe = without_secrets(pem);
        assert!(!safe.contains("b3BlbnNzaC1") && safe.ends_with("OK ?"), "{safe}");
    }

    #[test]
    fn no_file_content_leaves_through_the_bot() {
        let text = "Je change ceci :\n```rust\nfn secret() {}\n```\nD'accord ?\n~~~\nTOKEN=1\n~~~";
        let safe = safe_text(text);
        assert!(!safe.contains("fn secret"), "{safe}");
        assert!(!safe.contains("TOKEN"), "{safe}");
        assert!(safe.contains("Je change ceci :"), "{safe}");
        assert!(safe.contains("D'accord ?"), "{safe}");
        assert_eq!(safe.matches(content_left_out()).count(), 2, "{safe}");
        // A block left open goes to the end.
        let safe = safe_text("Ceci :\n```\nlet a = 1;\nlet b = 2;");
        assert_eq!(safe, format!("Ceci :\n{}", content_left_out()));
    }

    #[test]
    fn what_the_bot_sends_is_safe_and_short() {
        let mut q = msg("q", "question", 1);
        q.title = "Le build casse".into();
        q.text = format!(
            concat!(
                "Dans /Users/dupont/app/build.rs :\n```\n{}\n```\nAvec la clé sk-ant-",
                "api03-AbCdEf0123456789GhIjKl ?"
            ),
            "x".repeat(4000)
        );
        q.options = vec!["Ouvrir ~/app/build.rs".into()];
        let t = message_text(&q, Why::Question, "App");
        assert!(!t.contains("dupont") && !t.contains("~/app"), "{t}");
        assert!(!t.contains("xxxx") && !t.contains("AbCdEf0123"), "{t}");
        assert!(
            t.contains("…/build.rs") && t.contains("1. Ouvrir …/build.rs"),
            "{t}"
        );
        // The bot's own token, even in no key's form, and the length.
        let out = outgoing(&format!("abc tokenpart {}", "é".repeat(3000)), "tokenpart");
        assert!(!out.contains("tokenpart"), "{out}");
        assert!(out.chars().count() <= MAX_CHARS);
    }

    #[test]
    fn only_a_chat_id_is_taken() {
        assert_eq!(
            chat_shape(Service::Telegram, " 123456789 ").unwrap(),
            "123456789"
        );
        assert!(chat_shape(Service::Telegram, "-1001234567890").is_ok());
        assert!(chat_shape(Service::Discord, "1098765432109876543").is_ok());
        for bad in [
            "",
            "-",
            "@moi",
            "12/../getMe",
            "123 456",
            "12\"",
            "1\n2",
            "123456",
        ] {
            assert!(chat_shape(Service::Discord, bad).is_err(), "{bad:?}");
        }
        for bad in ["", "-", "@moi", "12/../getMe", "123 456", "12\"", "1\n2"] {
            assert!(chat_shape(Service::Telegram, bad).is_err(), "{bad:?}");
        }
        let s = MessagingSettings {
            on: true,
            ..Default::default()
        };
        // Nowhere to write: never active, token or not.
        assert!(!s.active());
    }

    #[test]
    fn a_message_goes_as_plain_json_to_the_chat() {
        let text = "Ligne 1\nLigne \"2\" \\ @everyone";
        let c = send_config(Service::Telegram, TELEGRAM, "42", text);
        assert!(c.starts_with(&format!(
            "url = \"https://api.telegram.org/bot{TELEGRAM}/sendMessage\"\n"
        )));
        // One line per option: the text can't add one.
        assert_eq!(c.lines().count(), 3, "{c}");
        let data = c.lines().find(|l| l.starts_with("data-raw = ")).unwrap();
        // curl unescapes \\ and \" inside quotes: what reaches Telegram is the JSON.
        let body = data["data-raw = \"".len()..data.len() - 1]
            .replace("\\\\", "\u{1}")
            .replace("\\\"", "\"")
            .replace('\u{1}', "\\");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["text"], text);
        assert_eq!(v["chat_id"], "42");
        assert!(v.get("parse_mode").is_none());
        let discord = discord_token();
        let c = send_config(Service::Discord, &discord, "1098765432109876543", text);
        assert!(c.starts_with(
            "url = \"https://discord.com/api/v10/channels/1098765432109876543/messages\"\n"
        ));
        assert!(c.contains(&format!("header = \"Authorization: Bot {discord}\"")));
        assert!(c.contains(r#"\"allowed_mentions\":{\"parse\":[]}"#), "{c}");
        assert_eq!(c.lines().count(), 4, "{c}");
    }

    #[test]
    fn a_refused_send_says_why() {
        assert!(sent(Service::Telegram, 200, r#"{"ok":true,"result":{}}"#).is_ok());
        assert!(sent(Service::Discord, 200, r#"{"id":"1"}"#).is_ok());
        let e = sent(
            Service::Telegram,
            403,
            r#"{"ok":false,"description":"Forbidden: bot can't initiate conversation with a user"}"#,
        )
        .unwrap_err();
        assert!(e.contains("initiate"), "{e}");
        let e = sent(Service::Discord, 403, r#"{"message":"Missing Access"}"#).unwrap_err();
        assert!(e.contains("Missing Access"), "{e}");
        assert!(
            sent(Service::Discord, 401, "{}")
                .unwrap_err()
                .contains("Discord")
        );
        assert!(sent(Service::Telegram, 500, "<html>").is_err());
    }

    fn sent_q(id: &str, at: u64, bot_msg: &str) -> InboxMsg {
        let mut m = msg(id, "question", at);
        m.sent_to_bot = true;
        m.bot_msg = bot_msg.into();
        m
    }

    /// The linked account in these tests.
    const ME: &str = "42";

    fn reply(to: Option<&str>, text: &str, at: u64) -> Incoming {
        Incoming {
            to: to.map(str::to_string),
            text: text.into(),
            at,
            from: ME.into(),
            name: "@moi".into(),
        }
    }

    #[test]
    fn only_the_linked_account_answers() {
        let inbox = vec![sent_q("q", 100, "10")];
        let t = Service::Telegram;
        let mut other = reply(Some("10"), "Oui", 150);
        other.from = "5".into();
        // Someone else in the group: nothing taken, nothing said back.
        assert_eq!(take(&inbox, t, ME, &other), Taken::Ignore);
        other.from.clear();
        assert_eq!(take(&inbox, t, ME, &other), Taken::Ignore);
        // No account linked yet: no answer, the bot says how to link one.
        let Taken::Notice(n) = take(&inbox, t, "", &reply(Some("10"), "Oui", 150)) else {
            panic!()
        };
        assert!(n.contains("Relier mon compte"), "{n}");
        assert_eq!(
            take(&inbox, t, ME, &reply(Some("10"), "Oui", 150)),
            answer("q", "Oui")
        );
    }

    #[test]
    fn a_link_code_is_good_once_for_ten_minutes() {
        let a = LinkCode::new(1_000).unwrap();
        let b = LinkCode::new(1_000).unwrap();
        assert_ne!(a.code, b.code);
        assert_eq!(a.code.len(), 9);
        assert_eq!(&a.code[4..5], "-");
        assert!(
            a.code
                .bytes()
                .filter(|c| *c != b'-')
                .all(|c| CODE_LETTERS.contains(&c))
        );
        let code = LinkCode {
            code: "4K7P-Q2M9".into(),
            made: 1_000,
        };
        for text in ["4K7P-Q2M9", " 4k7p q2m9 ", "4K7PQ2M9", "/start 4K7P-Q2M9"] {
            assert!(code.sent_in(&reply(None, text, 2_000)), "{text:?}");
        }
        for text in ["4K7P-Q2M", "4K7P-Q2M9 merci", "", "code 4K7P-Q2M9"] {
            assert!(!code.sent_in(&reply(None, text, 2_000)), "{text:?}");
        }
        // Before it was made, or once it expired.
        assert!(!code.sent_in(&reply(None, "4K7P-Q2M9", 999)));
        assert!(code.sent_in(&reply(None, "4K7P-Q2M9", 1_000 + LINK_FOR_MS)));
        assert!(!code.sent_in(&reply(None, "4K7P-Q2M9", 1_001 + LINK_FOR_MS)));
        assert!(code.expired(1_001 + LINK_FOR_MS));
        // From no known account: nothing to link.
        let mut anon = reply(None, "4K7P-Q2M9", 2_000);
        anon.from.clear();
        assert!(!code.sent_in(&anon));
    }

    #[test]
    fn older_settings_have_no_linked_account() {
        let s: MessagingSettings =
            serde_json::from_str(r#"{"on":true,"chat":"42","cursor":"7"}"#).unwrap();
        assert!(s.user.is_empty());
        let json = serde_json::to_string(&MessagingSettings::default()).unwrap();
        assert!(!json.contains("user"), "{json}");
    }

    fn answer(id: &str, text: &str) -> Taken {
        Taken::Answer {
            id: id.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_reply_answers_the_question_it_replies_to() {
        let mut done = sent_q("done", 50, "9");
        done.answer = "déjà".into();
        let mut end = msg("end", "fin", 60);
        end.bot_msg = "12".into();
        let inbox = vec![sent_q("a", 100, "10"), sent_q("b", 200, "11"), done, end];
        let t = Service::Telegram;
        assert_eq!(
            take(&inbox, t, ME, &reply(Some("11"), " Oui ", 300)),
            answer("b", "Oui")
        );
        assert_eq!(
            take(&inbox, t, ME, &reply(Some("10"), "Non", 300)),
            answer("a", "Non")
        );
        // Two wait: a plain message can't tell which.
        let Taken::Notice(n) = take(&inbox, t, ME, &reply(None, "Oui", 300)) else {
            panic!()
        };
        assert!(n.starts_with('2'), "{n}");
        // A reply to a message unknown here is a plain message.
        assert!(matches!(
            take(&inbox, t, ME, &reply(Some("99"), "Oui", 300)),
            Taken::Notice(_)
        ));
        assert!(matches!(
            take(&inbox, t, ME, &reply(Some("9"), "Oui", 300)),
            Taken::Notice(_)
        ));
        assert!(matches!(
            take(&inbox, t, ME, &reply(Some("12"), "Oui", 300)),
            Taken::Notice(_)
        ));
        // No text: never an empty answer.
        let Taken::Notice(n) = take(&inbox, Service::Discord, ME, &reply(Some("11"), "  ", 300))
        else {
            panic!()
        };
        assert!(n.contains("Message Content Intent"), "{n}");
    }

    #[test]
    fn a_plain_message_answers_the_only_question_waiting() {
        let mut never_sent = msg("never", "question", 10);
        never_sent.sent_to_bot = false;
        let inbox = vec![never_sent, sent_q("q", 100, "10")];
        let t = Service::Telegram;
        assert_eq!(
            take(&inbox, t, ME, &reply(None, "Postgres", 150)),
            answer("q", "Postgres")
        );
        // Written before the question: it can't be its answer.
        assert_eq!(
            take(&inbox, t, ME, &reply(None, "merci", 50)),
            Taken::Ignore
        );
        let none = vec![msg("never", "question", 10)];
        assert!(matches!(
            take(&none, t, ME, &reply(None, "Oui", 150)),
            Taken::Notice(_)
        ));
    }

    #[test]
    fn a_number_picks_the_responders_option() {
        let mut q = sent_q("q", 100, "10");
        q.options = vec!["SQLite, pour commencer.".into(), " Postgres ".into()];
        let inbox = vec![q.clone()];
        let t = Service::Telegram;
        for n in ["2", "2.", " 2) "] {
            assert_eq!(
                take(&inbox, t, ME, &reply(Some("10"), n, 150)),
                answer("q", "Postgres")
            );
        }
        assert_eq!(
            take(&inbox, t, ME, &reply(Some("10"), "3", 150)),
            answer("q", "3")
        );
        assert_eq!(
            take(&inbox, t, ME, &reply(Some("10"), "0", 150)),
            answer("q", "0")
        );
        let text = message_text(&q, Why::Question, "");
        assert!(
            text.contains("1. SQLite, pour commencer.\n2. Postgres"),
            "{text}"
        );
        assert!(text.contains("répondez à ce message"), "{text}");
    }

    #[test]
    fn telegram_replies_come_from_the_chat_only() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"ok":true,"result":[
                {"update_id":7,"message":{"message_id":20,"from":{"id":42,"is_bot":false,"username":"moi"},"chat":{"id":42},"date":1000,"text":"Oui","reply_to_message":{"message_id":11}}},
                {"update_id":8,"message":{"message_id":21,"from":{"id":5,"is_bot":false},"chat":{"id":5},"date":1000,"text":"intrus"}},
                {"update_id":9,"message":{"message_id":22,"from":{"id":6,"is_bot":true},"chat":{"id":42},"date":1000,"text":"bot"}},
                {"update_id":10,"message":{"message_id":23,"from":{"id":42,"is_bot":false},"chat":{"id":42},"date":10,"text":"vieux"}},
                {"update_id":11,"edited_message":{"message_id":20,"chat":{"id":42},"date":1000,"text":"Non"}},
                {"update_id":12,"message":{"message_id":24,"from":{"id":7,"is_bot":false,"first_name":"Léa"},"chat":{"id":42},"date":1001,"text":"Postgres"}}
            ]}"#,
        )
        .unwrap();
        let (got, next) = incoming_in(Service::Telegram, &v, "42", 500_000);
        assert_eq!(
            got,
            [
                reply(Some("11"), "Oui", 1_000_999),
                Incoming {
                    from: "7".into(),
                    name: "Léa".into(),
                    ..reply(None, "Postgres", 1_001_999)
                }
            ]
        );
        assert_eq!(next.as_deref(), Some("13"));
        let empty = serde_json::json!({ "ok": true, "result": [] });
        assert_eq!(
            incoming_in(Service::Telegram, &empty, "42", 0),
            (vec![], None)
        );
    }

    #[test]
    fn discord_replies_in_order_without_the_bots() {
        let id = |ms: u64| (snowflake(ms) + 1).to_string();
        let (a, b, c) = (
            id(1_700_000_000_000),
            id(1_700_000_001_000),
            id(1_700_000_002_000),
        );
        let v = serde_json::json!([
            { "id": c, "type": 0, "content": "Postgres",
              "author": { "id": "7", "username": "lea", "global_name": null, "bot": false } },
            { "id": b, "type": 0, "content": "✅", "author": { "id": "1", "bot": true } },
            { "id": a, "type": 19, "content": "Oui",
              "author": { "id": "42", "username": "moi_42", "global_name": "@moi", "bot": false },
              "message_reference": { "message_id": "11" } }
        ]);
        let (got, next) = incoming_in(Service::Discord, &v, "1", 0);
        assert_eq!(
            got,
            [
                reply(Some("11"), "Oui", 1_700_000_000_000),
                Incoming {
                    from: "7".into(),
                    name: "lea".into(),
                    ..reply(None, "Postgres", 1_700_000_002_000)
                }
            ]
        );
        assert_eq!(next, Some(c));
    }

    #[test]
    fn replies_are_read_from_where_reading_stopped() {
        let c = read_config(Service::Telegram, TELEGRAM, "42", "13", 0);
        assert!(c.starts_with(&format!(
            "url = \"https://api.telegram.org/bot{TELEGRAM}/getUpdates\"\n"
        )));
        assert!(c.contains(r#"\"offset\":13"#), "{c}");
        assert_eq!(c.lines().count(), 3, "{c}");
        let c = read_config(Service::Telegram, TELEGRAM, "42", "", 0);
        assert!(!c.contains("offset"), "{c}");
        let discord = discord_token();
        let since = 1_700_000_000_000;
        for cursor in ["", "12&limit=1", "abc"] {
            let c = read_config(
                Service::Discord,
                &discord,
                "1098765432109876543",
                cursor,
                since,
            );
            assert!(
                c.starts_with(&format!(
                    "url = \"https://discord.com/api/v10/channels/1098765432109876543/messages?after={}&limit=50\"\n",
                    snowflake(since)
                )),
                "{c}"
            );
            // A GET: no body.
            assert_eq!(c.lines().count(), 2, "{c}");
        }
        let c = read_config(
            Service::Discord,
            &discord,
            "1098765432109876543",
            "123",
            since,
        );
        assert!(c.contains("after=123&"), "{c}");
    }

    #[test]
    fn a_sent_message_keeps_its_id() {
        let ok = r#"{"ok":true,"result":{"message_id":11}}"#;
        assert_eq!(sent(Service::Telegram, 200, ok).unwrap(), "11");
        let ok = r#"{"id":"1098765432109876543"}"#;
        assert_eq!(
            sent(Service::Discord, 200, ok).unwrap(),
            "1098765432109876543"
        );
        let e = sent(
            Service::Telegram,
            409,
            r#"{"ok":false,"description":"Conflict: terminated by other getUpdates request"}"#,
        )
        .unwrap_err();
        assert!(e.contains("Conflict"), "{e}");
    }

    #[test]
    fn a_wrong_token_is_never_kept() {
        // Refused before anything is written, Keychain or file.
        assert!(set_token(Service::Discord, "not a token").is_err());
        assert!(set_token(Service::Telegram, &discord_token()).is_err());
    }
}
