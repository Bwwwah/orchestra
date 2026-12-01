//! The one invitation link a person copies and another pastes in « Rejoindre », whichever way
//! the sharing works: a computer hosting live (live.rs) or a team server (team.rs).

/// How a live invitation starts: `orchestra://invitation/192.168.1.20:7878?code=…`.
const LIVE_PREFIX: &str = "orchestra://invitation/";

/// What a pasted link asks to join.
#[derive(Debug, PartialEq)]
pub enum Invitation {
    /// A computer hosting live: where it is, and the code that encrypts the connection.
    Live { address: String, code: String },
    /// A team server: its address and the one-time token.
    Team { url: String, token: String },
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
