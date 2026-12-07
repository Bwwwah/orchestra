//! Messaging: a Telegram or Discord bot through which Orchestra can reach the person away
//! from the computer (Settings › Messaging).
//!
//! Off by default: nothing goes through the bot until the person switches it on, and it can
//! only be switched on once a bot token is kept. The token goes to the Keychain (secret.rs),
//! never to workspace.json. The calls go through `curl`, everything handed over on its
//! standard input: the token (part of Telegram's address) never shows on a command line.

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
}

impl MessagingSettings {
    /// Whether Orchestra may go through the bot: switched on, its token still kept, and
    /// somewhere to write.
    pub fn active(&self) -> bool {
        self.on && has_token(self.service) && chat_shape(self.service, &self.chat).is_ok()
    }
}

/// The inbox messages to send through the bot: the AIs' questions that wait for the person
/// and the ends of sessions, come since the bot was switched on (`since`), not read yet in
/// Orchestra, and never sent before. Oldest first.
pub fn to_send(inbox: &[InboxMsg], since: u64) -> Vec<&InboxMsg> {
    inbox
        .iter()
        .filter(|m| m.at >= since && !m.read && !m.sent_to_bot)
        .filter(|m| m.waits_for_person() || m.kind == "fin")
        .collect()
}

/// What the bot writes for `m`, in plain text (`project`: its project's title, if any),
/// cut to what both services take in one message.
pub fn message_text(m: &InboxMsg, project: &str) -> String {
    let head = if m.kind == "question" {
        crate::tr!("❓ Question d'une IA", "❓ Question from an AI")
    } else {
        crate::tr!("✅ Session terminée", "✅ Session finished")
    };
    let mut out = head.to_string();
    if !project.trim().is_empty() {
        out.push_str(" · ");
        out.push_str(project.trim());
    }
    let (body, _) = crate::model::split_analysis(&m.text);
    for part in [m.title.trim(), body.trim()] {
        if !part.is_empty() {
            out.push_str("\n\n");
            out.push_str(part);
        }
    }
    if m.kind == "question" {
        out.push_str("\n\n");
        out.push_str(crate::tr!(
            "Répondez dans la boîte de réception d'Orchestra.",
            "Answer in Orchestra's inbox."
        ));
    }
    cut(&out, MAX_CHARS)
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
    let mut c = format!("url = {}\n", quoted(&url));
    if let Some(auth) = auth {
        c.push_str(&format!("header = {}\n", quoted(&auth)));
    }
    c.push_str(&format!(
        "header = {}\n",
        quoted("Content-Type: application/json")
    ));
    // serde_json writes no raw line break: the body stays on its line.
    c.push_str(&format!("data-raw = {}\n", quoted(&body.to_string())));
    c
}

/// Whether `service` took the message (HTTP `status`, `body`), or why not.
fn sent(service: Service, status: u16, body: &str) -> Result<(), String> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let ok = match service {
        Service::Telegram => v["ok"] == true,
        Service::Discord => (200..300).contains(&status),
    };
    if ok {
        return Ok(());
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

/// Have the bot of `service` write `text` in `chat`. Runs `curl` and waits for it (up to
/// 20 s): call it off the UI thread.
pub fn send(service: Service, chat: &str, text: &str) -> Result<(), String> {
    let token = token(service);
    if token.is_empty() {
        return Err(crate::tr!("Aucun jeton enregistré.", "No token saved.").into());
    }
    token_shape(service, &token)?;
    let chat = chat_shape(service, chat)?;
    let (status, body) = run_curl(service, &token, &send_config(service, &token, &chat, text))?;
    sent(service, status, &body).map_err(|e| without(&e, &token))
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
    fn only_new_questions_and_ends_of_sessions_are_sent() {
        let mut answered = msg("answered", "question", 20);
        answered.answer = "oui".into();
        let mut sorting = msg("sorting", "question", 20);
        sorting.triage = crate::model::TRIAGE_RUNNING.into();
        let mut read = msg("read", "fin", 20);
        read.read = true;
        let mut sent = msg("sent", "question", 20);
        sent.sent_to_bot = true;
        let inbox = vec![
            msg("old", "question", 5),
            msg("q", "question", 10),
            msg("report", "rapport", 20),
            msg("error", "erreur", 20),
            answered,
            sorting,
            read,
            sent,
            msg("end", "fin", 30),
        ];
        let ids: Vec<&str> = to_send(&inbox, 10).iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["q", "end"]);
    }

    #[test]
    fn the_message_says_what_and_where_in_plain_text() {
        let mut q = msg("q", "question", 1);
        q.title = "Quelle base de données ?".into();
        q.text = format!(
            "SQLite ou Postgres ?\n\n{} rien trouvé.",
            crate::model::ANALYSIS_MARK
        );
        let t = message_text(&q, "Orchestra");
        assert!(t.contains("Orchestra"), "{t}");
        assert!(t.contains("Quelle base de données ?"), "{t}");
        assert!(t.contains("SQLite ou Postgres ?"), "{t}");
        // The responder's analysis stays in Orchestra.
        assert!(!t.contains("rien trouvé"), "{t}");
        let mut end = msg("end", "fin", 1);
        end.text = "x".repeat(5000);
        let t = message_text(&end, "");
        assert!(t.chars().count() <= MAX_CHARS, "{}", t.chars().count());
        assert!(t.ends_with('…'));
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

    #[test]
    fn a_wrong_token_is_never_kept() {
        // Refused before anything is written, Keychain or file.
        assert!(set_token(Service::Discord, "not a token").is_err());
        assert!(set_token(Service::Telegram, &discord_token()).is_err());
    }
}
