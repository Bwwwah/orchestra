//! Messaging: a Telegram or Discord bot through which Orchestra can reach the person away
//! from the computer (Settings › Messaging).
//!
//! Off by default: nothing goes through the bot until the person switches it on, and it can
//! only be switched on once a bot token is kept. The token goes to the Keychain (secret.rs),
//! never to workspace.json. The calls go through `curl`, everything handed over on its
//! standard input: the token (part of Telegram's address) never shows on a command line.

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
}

impl MessagingSettings {
    /// Whether Orchestra may go through the bot: switched on, and its token still kept.
    pub fn active(&self) -> bool {
        self.on && has_token(self.service)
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

/// Ask `service` who the bot of the kept token is: its name (« @orchestra_bot »), or why not.
/// Runs `curl` and waits for it (up to 20 s): call it off the UI thread.
pub fn check(service: Service) -> Result<String, String> {
    let token = token(service);
    if token.is_empty() {
        return Err(crate::tr!("Aucun jeton enregistré.", "No token saved.").into());
    }
    token_shape(service, &token)?;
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
        let _ = stdin.write_all(whoami_config(service, &token).as_bytes());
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
            &token,
        ));
    }
    let (body, code) = out.rsplit_once('\n').unwrap_or(("", &out));
    bot_name(service, code.trim().parse().unwrap_or(0), body).map_err(|e| without(&e, &token))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TELEGRAM: &str = "123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw";
    const DISCORD: &str = "fake-discord-token";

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
        assert!(token_shape(Service::Telegram, TELEGRAM).is_ok());
        assert!(token_shape(Service::Discord, DISCORD).is_ok());
        assert!(token_shape(Service::Telegram, DISCORD).is_err());
        assert!(token_shape(Service::Discord, TELEGRAM).is_err());
        assert!(token_shape(Service::Telegram, "").is_err());
        assert!(token_shape(Service::Telegram, "abc:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw").is_err());
        // Nothing that could change the address or end the line it is written in.
        for bad in ["/../getUpdates", "\"", "\n", " ", "?x=1", "#"] {
            let t = format!("{TELEGRAM}{bad}");
            assert!(token_shape(Service::Telegram, &t).is_err(), "{bad:?}");
            let d = format!("{DISCORD}{bad}");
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
        let c = whoami_config(Service::Discord, DISCORD);
        assert!(c.starts_with("url = \"https://discord.com/api/v10/users/@me\"\n"));
        assert!(c.contains(&format!("header = \"Authorization: Bot {DISCORD}\"")));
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

    #[test]
    fn a_wrong_token_is_never_kept() {
        // Refused before anything is written, Keychain or file.
        assert!(set_token(Service::Discord, "not a token").is_err());
        assert!(set_token(Service::Telegram, DISCORD).is_err());
    }
}
