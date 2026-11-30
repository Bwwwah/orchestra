//! The team server relays the calls of a space's AIs (docs/collaboration-serveur.md, step 3).
//!
//! The members never get the company's key: each gets a token of their own (`Db::proxy_token`)
//! and their agent (Claude Code, Codex) calls the team server at `/ia/<ai>/…`, on the same port
//! as the space. For each request the server checks the token (a member taken off the space is
//! cut off at once), counts the call (and stops at the daily quota, if one is set), then sends
//! it on to the company's model with the real key and passes the answer back as it comes (the
//! models answer bit by bit).
//!
//! Plain HTTP/1.1 relaying, one request per connection (`Connection: close` both ways).

use crate::team::Db;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Largest request body taken (a long conversation with its files).
const MAX_BODY: usize = 64 * 1024 * 1024;

/// A request's head: method, path, headers (names in lower case).
pub struct Head {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Is it the start of a WebSocket connection (the space's own traffic)?
    pub fn is_websocket(&self) -> bool {
        self.header("upgrade")
            .is_some_and(|u| u.eq_ignore_ascii_case("websocket"))
    }
}

/// Parse a request head (up to the empty line). None when it isn't one.
pub fn parse_head(bytes: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers = lines
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();
    Some(Head {
        method,
        path,
        headers,
    })
}

/// `/ia/<slug>/<rest>` → (slug, "/<rest>" with its query).
pub fn ai_path(path: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix("/ia/")?;
    let (slug, after) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if slug.is_empty() {
        return None;
    }
    let after = if after.starts_with('?') {
        format!("/{after}")
    } else {
        after.to_string()
    };
    Some((slug.to_string(), after))
}

/// The name of an AI in its path: lower case, letters and digits, dashes between.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn answer(stream: &mut TcpStream, status: &str, msg: &str) {
    let body = serde_json::json!({"error": {"type": "orchestra", "message": msg}}).to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

/// Longest chunk-size line taken (hex size plus its extensions), so a peer that never sends
/// the line's end can't make the server keep everything it sends.
const MAX_SIZE_LINE: usize = 1024;

/// Take the complete chunks at the start of `raw` into `out`. `Ok(true)` once the last
/// (empty) chunk is seen, `Ok(false)` when more bytes are needed. Each chunk's size is
/// checked against what `MAX_BODY` still allows before waiting for its bytes, so neither
/// `raw` nor `out` can grow past it and the offsets below can't overflow.
fn take_chunks(raw: &mut Vec<u8>, out: &mut Vec<u8>) -> Result<bool, String> {
    loop {
        let Some(eol) = raw.windows(2).position(|w| w == b"\r\n") else {
            if raw.len() > MAX_SIZE_LINE {
                return Err("chunk size line too long".into());
            }
            return Ok(false);
        };
        if eol > MAX_SIZE_LINE {
            return Err("chunk size line too long".into());
        }
        let size_line = std::str::from_utf8(&raw[..eol]).map_err(|e| e.to_string())?;
        let digits = size_line.split(';').next().unwrap_or("").trim();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("bad chunk size".into());
        }
        let size = usize::from_str_radix(digits, 16).map_err(|_| "too large".to_string())?;
        if size == 0 {
            return Ok(true);
        }
        if size > MAX_BODY - out.len() {
            return Err("too large".into());
        }
        // size ≤ MAX_BODY and eol ≤ MAX_SIZE_LINE: no overflow.
        let end = eol + 2 + size + 2;
        if raw.len() < end {
            return Ok(false);
        }
        if &raw[end - 2..end] != b"\r\n" {
            return Err("bad chunk end".into());
        }
        out.extend_from_slice(&raw[eol + 2..end - 2]);
        raw.drain(..end);
    }
}

/// The request's body: `already` (read with the head) then the rest, by length or in chunks.
fn read_body(stream: &mut TcpStream, head: &Head, mut already: Vec<u8>) -> Result<Vec<u8>, String> {
    if head
        .header("transfer-encoding")
        .is_some_and(|t| t.to_ascii_lowercase().contains("chunked"))
    {
        // Read everything chunk by chunk.
        let mut raw = already;
        let mut out = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            if take_chunks(&mut raw, &mut out)? {
                return Ok(out);
            }
            let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("cut short".into());
            }
            raw.extend_from_slice(&buf[..n]);
        }
    }
    let len: usize = head
        .header("content-length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(0);
    if len > MAX_BODY {
        return Err("too large".into());
    }
    let mut buf = [0u8; 16 * 1024];
    while already.len() < len {
        let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("cut short".into());
        }
        already.extend_from_slice(&buf[..n]);
    }
    already.truncate(len);
    Ok(already)
}

/// `https://host:port/prefix` → (TLS, host, port, prefix without its last slash).
pub fn upstream(base: &str) -> Option<(bool, String, u16, String)> {
    let (tls, rest) = if let Some(r) = base.strip_prefix("https://") {
        (true, r)
    } else {
        (false, base.strip_prefix("http://")?)
    };
    let (hostport, prefix) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].trim_end_matches('/')),
        None => (rest, ""),
    };
    let default = if tls { 443 } else { 80 };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => (h, p.parse().ok()?),
        _ => (hostport, default),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return None;
    }
    Some((tls, host.to_string(), port, prefix.to_string()))
}

/// Headers never passed on: the connection's own, and the member's token.
const DROPPED: [&str; 9] = [
    "host",
    "authorization",
    "x-api-key",
    "connection",
    "keep-alive",
    "content-length",
    "transfer-encoding",
    "proxy-authorization",
    "proxy-connection",
];

/// Serve one HTTP request that came to the team server (not a WebSocket).
pub fn serve_http(mut stream: TcpStream, head: Head, rest: Vec<u8>, db: &Arc<Mutex<Db>>) {
    let Some((slug, path)) = ai_path(&head.path) else {
        answer(&mut stream, "404 Not Found", "unknown path");
        return;
    };
    // The member's token, as their agent sends it.
    let token = head
        .header("authorization")
        .and_then(|a| a.strip_prefix("Bearer ").or(a.strip_prefix("bearer ")))
        .or(head.header("x-api-key"))
        .unwrap_or("")
        .trim()
        .to_string();
    let grant = match db.lock() {
        Ok(d) => d.proxy_grant(&token, &slug),
        Err(_) => Err("server error".into()),
    };
    let (ai, key) = match grant {
        Ok(g) => g,
        Err(e) => {
            answer(&mut stream, "403 Forbidden", &e);
            return;
        }
    };
    // The call was counted by proxy_grant: give it back when the model is never reached.
    let refund = || {
        if let Ok(d) = db.lock() {
            d.proxy_refund(&token, &ai.name);
        }
    };
    let body = match read_body(&mut stream, &head, rest) {
        Ok(b) => b,
        Err(e) => {
            refund();
            answer(&mut stream, "400 Bad Request", &e);
            return;
        }
    };
    let Some((tls, host, port, prefix)) = upstream(&ai.base_url) else {
        refund();
        answer(
            &mut stream,
            "502 Bad Gateway",
            "the space's AI has an invalid address",
        );
        return;
    };
    // The request as it goes on: the company's key in the same place the member's token was.
    let mut out = format!(
        "{} {prefix}{path} HTTP/1.1\r\nHost: {host}\r\n",
        head.method
    );
    for (k, v) in head
        .headers
        .iter()
        .filter(|(k, _)| !DROPPED.contains(&k.as_str()))
    {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    if head.header("x-api-key").is_some() && head.header("authorization").is_none() {
        out.push_str(&format!("x-api-key: {key}\r\n"));
    } else {
        out.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    match relay(&mut stream, tls, &host, port, out.as_bytes(), &body) {
        Ok(()) => {}
        Err(Relay::Unreached(e)) => {
            refund();
            answer(
                &mut stream,
                "502 Bad Gateway",
                &format!("the space's AI: {e}"),
            );
        }
        // Part of the answer already went out: nothing sensible left to send.
        Err(Relay::Answered(_)) => {}
    }
}

/// Send the request to the company's model and pass its answer back as it comes.
fn relay(
    client: &mut TcpStream,
    tls: bool,
    host: &str,
    port: u16,
    head: &[u8],
    body: &[u8],
) -> Result<(), Relay> {
    let addrs: Vec<_> = std::net::ToSocketAddrs::to_socket_addrs(&(host, port))
        .map_err(|e| Relay::Unreached(e.to_string()))?
        .collect();
    let mut last = "address not found".to_string();
    let mut tcp = None;
    for a in &addrs {
        match TcpStream::connect_timeout(a, Duration::from_secs(10)) {
            Ok(s) => {
                tcp = Some(s);
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let unreached = |e: String| Relay::Unreached(e);
    let tcp = tcp.ok_or(last).map_err(unreached)?;
    // Models may think for a long while before the first byte.
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(600)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(60)));
    let mut up: Box<dyn ReadWrite> = if tls {
        let name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|e| unreached(e.to_string()))?;
        let conn = rustls::ClientConnection::new(crate::team::tls_config(), name)
            .map_err(|e| unreached(e.to_string()))?;
        Box::new(rustls::StreamOwned::new(conn, tcp))
    } else {
        Box::new(tcp)
    };
    up.write_all(head).map_err(|e| unreached(e.to_string()))?;
    up.write_all(body).map_err(|e| unreached(e.to_string()))?;
    up.flush().map_err(|e| unreached(e.to_string()))?;
    let mut buf = [0u8; 16 * 1024];
    let mut sent_any = false;
    loop {
        let n = match up.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            // TLS servers often end without a closing message: the answer is complete.
            Err(e) if sent_any && e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) if !sent_any => return Err(unreached(e.to_string())),
            Err(_) => break,
        };
        sent_any = true;
        // The model answered: the call counts even if the member's side hangs up.
        client
            .write_all(&buf[..n])
            .and_then(|_| client.flush())
            .map_err(|e| Relay::Answered(e.to_string()))?;
    }
    if !sent_any {
        return Err(unreached("no answer".into()));
    }
    Ok(())
}

/// Why a relayed call failed: before the model gave any answer (the call is given back to
/// the member's quota), or after (it counts).
enum Relay {
    Unreached(String),
    Answered(String),
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_names_and_addresses() {
        assert_eq!(
            ai_path("/ia/modele-maison/v1/messages?beta=true"),
            Some(("modele-maison".into(), "/v1/messages?beta=true".into()))
        );
        assert_eq!(ai_path("/ia/x?y=1"), Some(("x".into(), "/?y=1".into())));
        assert_eq!(ai_path("/autre"), None);
        assert_eq!(ai_path("/ia/"), None);
        assert_eq!(slug("Modèle maison (v2)"), "mod-le-maison-v2");
        assert_eq!(
            upstream("https://ia.example/v1/"),
            Some((true, "ia.example".into(), 443, "/v1".into()))
        );
        assert_eq!(
            upstream("http://10.0.0.5:4000"),
            Some((false, "10.0.0.5".into(), 4000, "".into()))
        );
        assert_eq!(upstream("ftp://x"), None);
        let h = parse_head(b"POST /ia/x/v1 HTTP/1.1\r\nHost: a\r\nX-Api-Key: k\r\n\r\n").unwrap();
        assert_eq!(h.header("x-api-key"), Some("k"));
        assert!(!h.is_websocket());
    }

    #[test]
    fn chunks_are_bounded() {
        // A whole body, given in two halves.
        let mut raw = b"5;ext=1\r\nhello\r\n6\r\n wor".to_vec();
        let mut out = Vec::new();
        assert_eq!(take_chunks(&mut raw, &mut out), Ok(false));
        assert_eq!(out, b"hello");
        raw.extend_from_slice(b"ld\r\n0\r\n\r\n");
        assert_eq!(take_chunks(&mut raw, &mut out), Ok(true));
        assert_eq!(out, b"hello world");

        // A size line that never ends.
        let mut raw = vec![b'a'; MAX_SIZE_LINE + 1];
        assert!(take_chunks(&mut raw, &mut Vec::new()).is_err());
        let mut raw = vec![b'a'; MAX_SIZE_LINE];
        assert_eq!(take_chunks(&mut raw, &mut Vec::new()), Ok(false));

        // Sizes that would overflow the addition, or exceed the body limit.
        let huge = format!("{:x}\r\n", usize::MAX);
        assert_eq!(
            take_chunks(&mut huge.into_bytes(), &mut Vec::new()),
            Err("too large".into())
        );
        let past = format!("{}\r\n", "f".repeat(40));
        assert_eq!(
            take_chunks(&mut past.into_bytes(), &mut Vec::new()),
            Err("too large".into())
        );
        let over = format!("{:x}\r\n", MAX_BODY + 1);
        assert_eq!(
            take_chunks(&mut over.into_bytes(), &mut Vec::new()),
            Err("too large".into())
        );
        let mut out = vec![0u8; MAX_BODY - 2];
        assert_eq!(
            take_chunks(&mut b"3\r\nabc\r\n".to_vec(), &mut out),
            Err("too large".into())
        );

        // Malformed sizes and chunk ends.
        assert!(take_chunks(&mut b"+5\r\nhello\r\n".to_vec(), &mut Vec::new()).is_err());
        assert!(take_chunks(&mut b"\r\n".to_vec(), &mut Vec::new()).is_err());
        assert!(take_chunks(&mut b"2\r\nabcd".to_vec(), &mut Vec::new()).is_err());
    }

    /// A stand-in for the company's model on this machine: each request it gets (head and
    /// body, as text) goes to the receiver, and it answers `200 OK` with `ok`.
    fn fake_model() -> (u16, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut s) = conn else { continue };
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                // The head, then as many bytes as its Content-Length says.
                let complete = |got: &[u8]| {
                    let end = got.windows(4).position(|w| w == b"\r\n\r\n")?;
                    let head = parse_head(&got[..end])?;
                    let len: usize = head.header("content-length")?.parse().ok()?;
                    (got.len() >= end + 4 + len).then_some(())
                };
                while complete(&got).is_none() {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&got).into_owned());
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
            }
        });
        (port, rx)
    }

    /// Send `request` (head and body) to `serve_http` as a member's agent would, and give back
    /// the whole answer.
    fn call(db: &Arc<Mutex<Db>>, request: &str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        let split = request.find("\r\n\r\n").unwrap();
        let head = parse_head(request[..split].as_bytes()).unwrap();
        let rest = request.as_bytes()[split + 4..].to_vec();
        serve_http(server, head, rest, db);
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn the_relay_checks_the_token_counts_calls_and_swaps_in_the_company_key() {
        let (port, seen) = fake_model();
        let (d, member) = crate::team::test_space_with_member();
        d.set_space_ai(&crate::space::SpaceAi {
            name: "Modèle maison".into(),
            tool: "claude-code".into(),
            base_url: format!("http://127.0.0.1:{port}/v1/"),
            ..Default::default()
        })
        .unwrap();
        d.set_ai_key("Modèle maison", "*", "cle-entreprise")
            .unwrap();
        let token = d.proxy_token(&member);
        let db = Arc::new(Mutex::new(d));
        let wait = |rx: &std::sync::mpsc::Receiver<String>| {
            rx.recv_timeout(Duration::from_secs(5)).unwrap()
        };

        // An unknown token: refused, and the model never called.
        let out = call(
            &db,
            "POST /ia/mod-le-maison/messages HTTP/1.1\r\nX-Api-Key: orch-faux\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert!(out.starts_with("HTTP/1.1 403 "), "{out}");
        assert!(seen.recv_timeout(Duration::from_millis(200)).is_err());
        // An unknown AI and a path outside the relay.
        let out = call(
            &db,
            &format!("GET /ia/autre/x HTTP/1.1\r\nX-Api-Key: {token}\r\n\r\n"),
        );
        assert!(out.starts_with("HTTP/1.1 403 "), "{out}");
        let out = call(&db, "GET /ailleurs HTTP/1.1\r\n\r\n");
        assert!(out.starts_with("HTTP/1.1 404 "), "{out}");

        // The token as x-api-key: the company key goes in its place, the member's token and
        // the connection's own headers are dropped, the others pass, the body is whole.
        let out = call(
            &db,
            &format!(
                "POST /ia/mod-le-maison/messages?beta=true HTTP/1.1\r\nHost: equipe.example\r\n\
                 X-Api-Key: {token}\r\nAnthropic-Version: 2023-06-01\r\nConnection: keep-alive\r\n\
                 Proxy-Authorization: Basic eA==\r\nContent-Length: 13\r\n\r\n{{\"a\":\"hello\"}}"
            ),
        );
        assert!(out.starts_with("HTTP/1.1 200 OK"), "{out}");
        assert!(out.ends_with("\r\n\r\nok"), "{out}");
        let req = wait(&seen);
        let (req_head, req_body) = req.split_once("\r\n\r\n").unwrap();
        assert!(
            req_head.starts_with("POST /v1/messages?beta=true HTTP/1.1\r\n"),
            "{req_head}"
        );
        let h = parse_head(req_head.as_bytes()).unwrap();
        assert_eq!(h.header("host"), Some("127.0.0.1"));
        assert_eq!(h.header("x-api-key"), Some("cle-entreprise"));
        assert_eq!(h.header("authorization"), None);
        assert_eq!(h.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(h.header("connection"), Some("close"));
        assert_eq!(h.header("proxy-authorization"), None);
        assert_eq!(h.header("content-length"), Some("13"));
        assert_eq!(h.headers.iter().filter(|(k, _)| k == "host").count(), 1);
        assert!(
            !req.contains(&token),
            "the member's token never reaches the model"
        );
        assert_eq!(req_body, "{\"a\":\"hello\"}");

        // The token as a Bearer, and a chunked body: the key comes as a Bearer too.
        let out = call(
            &db,
            &format!(
                "POST /ia/mod-le-maison/chat HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\
                 Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"
            ),
        );
        assert!(out.starts_with("HTTP/1.1 200 OK"), "{out}");
        let req = wait(&seen);
        let h = parse_head(req.split_once("\r\n\r\n").unwrap().0.as_bytes()).unwrap();
        assert_eq!(h.header("authorization"), Some("Bearer cle-entreprise"));
        assert_eq!(h.header("x-api-key"), None);
        assert_eq!(h.header("transfer-encoding"), None);
        assert!(req.ends_with("\r\n\r\nabcde"), "{req}");

        // The daily quota: two calls made, at 3 one more passes, then refused.
        db.lock().unwrap().set_quota("Modèle maison", 3).unwrap();
        let ask = format!("GET /ia/mod-le-maison/models HTTP/1.1\r\nX-Api-Key: {token}\r\n\r\n");
        assert!(call(&db, &ask).starts_with("HTTP/1.1 200 OK"));
        wait(&seen);
        let out = call(&db, &ask);
        assert!(out.starts_with("HTTP/1.1 403 "), "{out}");
        assert!(out.contains("quota"), "{out}");
        assert!(seen.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_call_that_never_reaches_the_model_is_given_back_to_the_quota() {
        // A port nobody listens on any more.
        let closed = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let (d, member) = crate::team::test_space_with_member();
        d.set_space_ai(&crate::space::SpaceAi {
            name: "Modèle maison".into(),
            tool: "claude-code".into(),
            base_url: format!("http://127.0.0.1:{closed}/v1/"),
            ..Default::default()
        })
        .unwrap();
        d.set_ai_key("Modèle maison", "*", "cle-entreprise")
            .unwrap();
        d.set_quota("Modèle maison", 1).unwrap();
        let token = d.proxy_token(&member);
        let db = Arc::new(Mutex::new(d));
        let ask = format!("GET /ia/mod-le-maison/models HTTP/1.1\r\nX-Api-Key: {token}\r\n\r\n");
        // With a quota of one call, the second would be refused if the first had counted.
        for _ in 0..3 {
            let out = call(&db, &ask);
            assert!(out.starts_with("HTTP/1.1 502 "), "{out}");
        }
        let usage = db.lock().unwrap().usage(1);
        assert!(usage.iter().all(|u| u.3 == 0), "{usage:?}");
        // A body that can't be read: refused with 400, not counted either.
        let bad = format!(
            "POST /ia/mod-le-maison/x HTTP/1.1\r\nX-Api-Key: {token}\r\n\
             Transfer-Encoding: chunked\r\n\r\nzz\r\n"
        );
        assert!(call(&db, &bad).starts_with("HTTP/1.1 400 "));
        assert!(call(&db, &ask).starts_with("HTTP/1.1 502 "));
    }
}
