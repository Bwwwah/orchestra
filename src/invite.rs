//! The one invitation link a person copies and another pastes in « Rejoindre », whichever way
//! the sharing works: a computer hosting live (live.rs) or a team server (team.rs).
//!
//! A team server's invitation leaves the app sealed: the link holds the server's address and
//! the one-time token encrypted (ChaCha20-Poly1305) with a code given apart, so the link
//! alone, forwarded or read by someone else, says nothing and lets nobody in. The code is
//! drawn at random (64 bits, far beyond what can be tried in the invitation's 24 hours) and
//! seals one link only. A plain `ws://…/?invitation=…` link (`orchestra equipe inviter`, older
//! versions) is still read.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

/// How a live invitation starts: `orchestra://invitation/192.168.1.20:7878?code=…`.
const LIVE_PREFIX: &str = "orchestra://invitation/";

/// How a sealed team invitation starts: `orchestra://equipe/<sealed>`.
const SEALED_PREFIX: &str = "orchestra://equipe/";
/// The digits of a code, without its dashes.
const CODE_LEN: usize = 16;

/// What a pasted link asks to join.
#[derive(Debug, PartialEq)]
pub enum Invitation {
    /// A computer hosting live: where it is, and the code that encrypts the connection.
    Live { address: String, code: String },
    /// A team server: its address and the one-time token.
    Team { url: String, token: String },
    /// A team server's invitation still sealed: `open` reads it with its code.
    Sealed(Vec<u8>),
}

/// A new code to seal a link with: « 3f9a-1c07-b2e4-88d1 ».
pub fn new_code() -> String {
    let hex = crate::identity::random_hex(CODE_LEN / 2);
    let groups: Vec<&str> = (0..CODE_LEN).step_by(4).map(|i| &hex[i..i + 4]).collect();
    groups.join("-")
}

/// The cipher of `code`, however it was typed (capitals, spaces, dashes or none). None: it
/// isn't a whole code.
fn cipher(code: &str) -> Option<ChaCha20Poly1305> {
    let digits: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if digits.len() != CODE_LEN || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(b"orchestra"), digits.as_bytes())
        .expand(b"invitation", &mut key)
        .ok()?;
    Some(ChaCha20Poly1305::new(Key::from_slice(&key)))
}

/// The link of the team invitation `plain` (`ws://…/?invitation=…`) sealed with `code`, which
/// must be new (`new_code`): the nonce is fixed, so a code never seals two links.
pub fn seal(plain: &str, code: &str) -> Option<String> {
    let sealed = cipher(code)?.encrypt(&Nonce::default(), plain.as_bytes()).ok()?;
    Some(format!("{SEALED_PREFIX}{}", URL_SAFE_NO_PAD.encode(sealed)))
}

/// `code` is a whole code: one that doesn't open a link is then a wrong one.
pub fn whole_code(code: &str) -> bool {
    cipher(code).is_some()
}

/// What the invitation `sealed` holds; None when `code` isn't its own.
pub fn open(sealed: &[u8], code: &str) -> Option<Invitation> {
    let plain = cipher(code)?.decrypt(&Nonce::default(), sealed).ok()?;
    let (url, token) = crate::team::parse_invitation(std::str::from_utf8(&plain).ok()?)?;
    Some(Invitation::Team { url, token })
}

/// The link to join the host at `address` with `code`. The code is escaped, so the link stays
/// one word whatever the code holds.
pub fn live_link(address: &str, code: &str) -> String {
    let mut out = format!("{LIVE_PREFIX}{address}?code=");
    for b in code.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The `host:port` a link can hold, from what the person typed as the address that leads to
/// their computer from afar; `port` is added when they gave none (a tunnel often gives its
/// own). None when it can't be one, such as a web address: the connection is plain TCP.
pub fn remote_address(typed: &str, port: u16) -> Option<String> {
    let text = typed.trim();
    let text = text.strip_prefix("tcp://").unwrap_or(text);
    let text = text.strip_suffix('/').unwrap_or(text);
    if text.is_empty() || text.contains(|c: char| c.is_whitespace() || "/?#@".contains(c)) {
        return None;
    }
    // A bare IPv6 address (Tailscale gives one too) needs brackets before a port.
    if text.parse::<std::net::Ipv6Addr>().is_ok() {
        return Some(format!("[{text}]:{port}"));
    }
    let (host, port) = match text.rsplit_once(':') {
        // The last « : » of « [::1] » is inside the brackets: no port was given.
        Some((host, given)) if !given.ends_with(']') => (host, given.parse::<u16>().ok()?),
        _ => (text, port),
    };
    let bracketed = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .is_some_and(|h| h.parse::<std::net::Ipv6Addr>().is_ok());
    let plain = !host.is_empty() && !host.contains([':', '[', ']']);
    (port != 0 && (bracketed || plain)).then(|| format!("{host}:{port}"))
}

/// What `link` invites to, if it is an invitation.
pub fn parse(link: &str) -> Option<Invitation> {
    let link = link.trim();
    if let Some(sealed) = link.strip_prefix(SEALED_PREFIX) {
        // Shorter than the seal's own mark: a link cut in two.
        return URL_SAFE_NO_PAD
            .decode(sealed)
            .ok()
            .filter(|s| s.len() > 16)
            .map(Invitation::Sealed);
    }
    let Some(rest) = link.strip_prefix(LIVE_PREFIX) else {
        return crate::team::parse_invitation(link)
            .map(|(url, token)| Invitation::Team { url, token });
    };
    let (address, code) = rest.split_once("?code=")?;
    let (host, port) = address.rsplit_once(':')?;
    let code = unescape(code)?;
    let bad_host = host.is_empty() || host.contains(|c: char| c.is_whitespace() || c == '/');
    if bad_host || port.parse::<u16>().map_or(true, |p| p == 0) || code.trim().is_empty() {
        return None;
    }
    Some(Invitation::Live {
        address: address.to_string(),
        code,
    })
}

fn unescape(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                let hex = std::str::from_utf8(&hex).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
            }
            // A link cut in two, or text pasted after it.
            b if b.is_ascii_whitespace() => return None,
            b => out.push(b),
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(address: &str, code: &str) -> Option<Invitation> {
        Some(Invitation::Live {
            address: address.into(),
            code: code.into(),
        })
    }

    #[test]
    fn a_live_link_gives_back_the_address_and_the_code() {
        for code in ["a1b2c3d4", "trois mots à moi", "a&b?code=%2F#"] {
            let link = live_link("192.168.1.20:7878", code);
            assert!(!link.contains(char::is_whitespace), "{link}");
            assert_eq!(
                parse(&format!("  {link}\n")),
                live("192.168.1.20:7878", code)
            );
        }
    }

    /// The link is all the other person needs: what it holds connects them to the host.
    #[test]
    fn the_link_alone_connects_to_the_host() {
        use std::sync::Arc;
        use std::time::{Duration, Instant};
        let code = "un code à moi";
        let host = crate::live::host(0, code, Arc::new(|| {})).unwrap();
        let link = live_link(&format!("127.0.0.1:{}", host.port().unwrap()), code);
        let Some(Invitation::Live { address, code }) = parse(&link) else {
            panic!("{link}");
        };
        let guest = crate::live::join(&address, "Camille", &code, Arc::new(|| {}));
        let until = Instant::now() + Duration::from_secs(10);
        while !(guest.status().connected && host.status().peers == 1) {
            assert!(Instant::now() < until, "{:?}", guest.status());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_team_link_is_an_invitation_too() {
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse(&format!("wss://equipe.example/?invitation={token}")),
            Some(Invitation::Team {
                url: "wss://equipe.example".into(),
                token: token.into()
            })
        );
    }

    #[test]
    fn a_sealed_link_says_nothing_and_opens_only_with_its_code() {
        let token = "0123456789abcdef0123456789abcdef";
        let code = new_code();
        let link = seal(&format!("wss://equipe.example/?invitation={token}"), &code).unwrap();
        assert!(!link.contains("equipe.example") && !link.contains(token), "{link}");
        let Some(Invitation::Sealed(sealed)) = parse(&format!(" {link}\n")) else {
            panic!("{link}");
        };
        let team = Some(Invitation::Team {
            url: "wss://equipe.example".into(),
            token: token.into(),
        });
        // As shown, or as someone may type it.
        assert_eq!(open(&sealed, &code), team);
        assert_eq!(open(&sealed, &code.to_uppercase().replace('-', " ")), team);
        // Another code, one cut short, none; a link changed on its way.
        assert_ne!(new_code(), code);
        assert_eq!(open(&sealed, &new_code()), None);
        assert!(!whole_code(&code[..12]) && whole_code(&code));
        assert_eq!(open(&sealed, &code[..12]), None);
        assert_eq!(open(&sealed, ""), None);
        let mut changed = sealed.clone();
        changed[0] ^= 1;
        assert_eq!(open(&changed, &code), None);
        // Cut in two.
        assert_eq!(parse("orchestra://equipe/"), None);
        assert_eq!(parse("orchestra://equipe/abcd"), None);
        assert_eq!(parse("orchestra://equipe/pas du base64"), None);
    }

    #[test]
    fn a_remote_address_gets_the_port_unless_it_has_one() {
        for (typed, address) in [
            ("100.101.102.103", "100.101.102.103:7878"),
            (
                "  mon-mac.tail1234.ts.net \n",
                "mon-mac.tail1234.ts.net:7878",
            ),
            ("0.tcp.ngrok.io:15432", "0.tcp.ngrok.io:15432"),
            ("tcp://0.tcp.ngrok.io:15432/", "0.tcp.ngrok.io:15432"),
            ("fd7a:115c:a1e0::1", "[fd7a:115c:a1e0::1]:7878"),
            ("[fd7a:115c:a1e0::1]", "[fd7a:115c:a1e0::1]:7878"),
            ("[fd7a:115c:a1e0::1]:9000", "[fd7a:115c:a1e0::1]:9000"),
        ] {
            let got = remote_address(typed, 7878);
            assert_eq!(got.as_deref(), Some(address), "{typed}");
            // What goes in a link comes out of it unchanged.
            assert_eq!(parse(&live_link(address, "abc")), live(address, "abc"));
        }
    }

    #[test]
    fn what_cannot_lead_to_a_computer_is_not_a_remote_address() {
        for typed in [
            "",
            "   ",
            "https://exemple.trycloudflare.com",
            "wss://equipe.example",
            "mon ordinateur",
            "exemple.net/chemin",
            "moi@exemple.net",
            "exemple.net:",
            "exemple.net:0",
            "exemple.net:99999",
            ":7878",
            "a:b:7878",
            "[exemple.net]",
            "[::1",
        ] {
            assert_eq!(remote_address(typed, 7878), None, "{typed}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for link in [
            "",
            "orchestra://page/abc",
            "orchestra://invitation/192.168.1.20:7878",
            "orchestra://invitation/192.168.1.20?code=abc",
            "orchestra://invitation/192.168.1.20:0?code=abc",
            "orchestra://invitation/:7878?code=abc",
            "orchestra://invitation/hote/x:7878?code=abc",
            "orchestra://invitation/192.168.1.20:7878?code=",
            "orchestra://invitation/192.168.1.20:7878?code=%2",
            "orchestra://invitation/192.168.1.20:7878?code=%zz",
            "orchestra://invitation/192.168.1.20:7878?code=abc def",
        ] {
            assert_eq!(parse(link), None, "{link}");
        }
    }
}
