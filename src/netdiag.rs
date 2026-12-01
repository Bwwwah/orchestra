//! A connection that failed, said in plain words: the likely cause (firewall, another network,
//! server stopped) and what to do about it, for the live sharing (live.rs) and a team server
//! (team.rs). The system's own message follows, for whoever needs it.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr};

/// What is at the other end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Someone's Orchestra, sharing live.
    Live,
    Team,
}

/// Where an address stands, seen from this computer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// This computer, or one of the networks it is on.
    Here,
    /// A local network this computer isn't on.
    OtherLan,
    /// A VPN's address (100.64.0.0/10: Tailscale…).
    Vpn,
    /// This computer is on no network at all.
    NoNetwork,
    /// Anywhere else: over the Internet, or unknown.
    Far,
}

/// This computer's IPv4 networks: (its address, the mask).
fn networks() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) => Some((a.ip, a.netmask)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect()
}

fn place(ip: Option<IpAddr>, networks: &[(Ipv4Addr, Ipv4Addr)]) -> Place {
    let Some(IpAddr::V4(ip)) = ip else {
        return Place::Far;
    };
    let same = |(own, mask): &(Ipv4Addr, Ipv4Addr)| {
        let mask = mask.to_bits();
        mask != 0 && ip.to_bits() & mask == own.to_bits() & mask
    };
    if ip.is_loopback() || networks.iter().any(same) {
        return Place::Here;
    }
    if networks
        .iter()
        .all(|(own, _)| own.is_loopback() || own.is_link_local())
    {
        return Place::NoNetwork;
    }
    let [a, b, ..] = ip.octets();
    if a == 100 && (64..128).contains(&b) {
        Place::Vpn
    } else if ip.is_private() {
        Place::OtherLan
    } else {
        Place::Far
    }
}

fn with_detail(text: String, detail: &str) -> String {
    crate::trf!("{text} (Détail : {detail})", "{text} (Detail: {detail})")
}

/// The name in the address leads nowhere.
pub fn lookup(host: &str, detail: &str) -> String {
    with_detail(
        crate::trf!(
            "Adresse « {host} » introuvable : vérifiez le lien et la connexion de cet ordinateur. Un nom en .local ne marche que sur le même réseau.",
            "Address « {host} » not found: check the link and this computer's connection. A .local name only works on the same network."
        ),
        detail,
    )
}

/// No connection to `ip` (what `host` led to), port `port`.
pub fn connect(
    target: Target,
    host: &str,
    port: u16,
    ip: Option<IpAddr>,
    error: &std::io::Error,
) -> String {
    let text = connect_text(target, host, port, error.kind(), place(ip, &networks()));
    with_detail(text, &error.to_string())
}

fn connect_text(target: Target, host: &str, port: u16, kind: ErrorKind, place: Place) -> String {
    if kind == ErrorKind::PermissionDenied {
        return crate::tr!(
            "Pare-feu : cet ordinateur bloque la connexion. Autorisez Orchestra dans son pare-feu ou son antivirus.",
            "Firewall: this computer blocks the connection. Allow Orchestra in its firewall or antivirus."
        )
        .to_string();
    }
    // The machine answered « nobody listens »: it is there and reachable.
    if kind == ErrorKind::ConnectionRefused {
        return match target {
            Target::Live => crate::trf!(
                "Partage arrêté : {host} répond, mais rien n'écoute sur le port {port}. Vérifiez que l'autre personne a gardé Orchestra ouvert avec le partage en marche, et que son lien est à jour.",
                "Sharing stopped: {host} answers, but nothing listens on port {port}. Check that the other person kept Orchestra open with sharing on, and that their link is up to date."
            ),
            Target::Team => crate::trf!(
                "Serveur arrêté : {host} répond, mais rien n'écoute sur le port {port}. Demandez à la personne qui tient le serveur de le démarrer, et vérifiez l'adresse.",
                "Server stopped: {host} answers, but nothing listens on port {port}. Ask whoever runs the server to start it, and check the address."
            ),
        };
    }
    let unreachable = matches!(
        kind,
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable
    );
    match place {
        Place::NoNetwork => crate::tr!(
            "Pas de réseau : cet ordinateur n'est relié à aucun réseau. Vérifiez le Wi-Fi ou le câble.",
            "No network: this computer isn't connected to any. Check the Wi-Fi or the cable."
        )
        .to_string(),
        Place::OtherLan => crate::trf!(
            "Autre réseau : {host} est l'adresse d'un réseau local où cet ordinateur ne semble pas être. Rejoignez le même réseau (le même Wi-Fi), ou demandez un lien avec une adresse à distance.",
            "Another network: {host} is the address of a local network this computer doesn't seem to be on. Join the same network (the same Wi-Fi), or ask for a link with a remote address."
        ),
        Place::Vpn => crate::trf!(
            "{host} est une adresse de VPN (Tailscale…) : activez ce VPN sur les deux ordinateurs. S'il l'est déjà, le serveur est arrêté ou un pare-feu bloque le port {port}.",
            "{host} is a VPN address (Tailscale…): turn that VPN on on both computers. If it already is, the server is stopped or a firewall blocks port {port}."
        ),
        Place::Here if unreachable => {
            let text = crate::trf!(
                "{host} est injoignable : l'autre ordinateur est sans doute éteint, en veille ou parti du réseau.",
                "{host} is unreachable: the other computer is probably off, asleep or gone from the network."
            );
            // macOS says « no route to host » to an app it keeps off the local network.
            if cfg!(target_os = "macos") {
                crate::trf!(
                    "{text} Vérifiez aussi qu'Orchestra est autorisé dans Réglages Système › Confidentialité et sécurité › Réseau local.",
                    "{text} Also check that Orchestra is allowed in System Settings › Privacy & Security › Local Network."
                )
            } else {
                text
            }
        }
        Place::Here => crate::trf!(
            "Pas de réponse de {host}, sur votre réseau : son pare-feu bloque sans doute le port {port} (autorisez-y Orchestra), ou l'ordinateur est éteint ou en veille.",
            "No answer from {host}, on your network: its firewall probably blocks port {port} (allow Orchestra there), or the computer is off or asleep."
        ),
        Place::Far => crate::trf!(
            "Pas de réponse de {host}. Soit le serveur est arrêté, soit un pare-feu ou la box bloque le port {port}, soit cette adresse ne se joint pas depuis votre réseau.",
            "No answer from {host}. Either the server is stopped, or a firewall or router blocks port {port}, or this address can't be reached from your network."
        ),
    }
}

/// The connection opened, then the other end didn't speak as expected. `kind`: how reading
/// failed, when known.
pub fn greeting(
    target: Target,
    host: &str,
    port: u16,
    kind: Option<ErrorKind>,
    detail: &str,
) -> String {
    with_detail(greeting_text(target, host, port, kind), detail)
}

fn greeting_text(target: Target, host: &str, port: u16, kind: Option<ErrorKind>) -> String {
    if target == Target::Team {
        return crate::trf!(
            "{host}:{port} répond, mais pas comme un serveur d'équipe Orchestra : le serveur est peut-être arrêté derrière un proxy, ou l'adresse n'est pas la sienne.",
            "{host}:{port} answers, but not like an Orchestra team server: the server may be stopped behind a proxy, or the address isn't its own."
        );
    }
    match kind {
        Some(ErrorKind::InvalidData) => crate::trf!(
            "{host}:{port} répond, mais ce n'est pas un partage en direct d'Orchestra : vérifiez le lien.",
            "{host}:{port} answers, but it isn't an Orchestra live share: check the link."
        ),
        Some(ErrorKind::WouldBlock | ErrorKind::TimedOut) => crate::trf!(
            "{host}:{port} accepte la connexion puis se tait : vérifiez que le lien mène bien au partage d'Orchestra, et qu'un pare-feu ou un tunnel ne la retient pas.",
            "{host}:{port} accepts the connection, then stays silent: check that the link leads to Orchestra's sharing, and that no firewall or tunnel holds it back."
        ),
        // The host closes at once when it shuts an address out, or is full (live.rs, `Guard`).
        _ => crate::trf!(
            "{host}:{port} a coupé la connexion aussitôt : partage complet, trop d'essais ratés (un ancien lien, par exemple : attendez 10 minutes), ou autre programme sur ce port.",
            "{host}:{port} closed the connection at once: the share is full, too many attempts failed (an old link, for instance: wait 10 minutes), or another program uses this port."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nets() -> Vec<(Ipv4Addr, Ipv4Addr)> {
        vec![
            (Ipv4Addr::LOCALHOST, Ipv4Addr::new(255, 0, 0, 0)),
            (
                Ipv4Addr::new(192, 168, 1, 20),
                Ipv4Addr::new(255, 255, 255, 0),
            ),
        ]
    }

    fn at(ip: &str) -> Place {
        place(Some(ip.parse().unwrap()), &nets())
    }

    #[test]
    fn an_address_is_placed_against_this_computers_networks() {
        assert_eq!(at("192.168.1.31"), Place::Here);
        assert_eq!(at("127.0.0.1"), Place::Here);
        assert_eq!(at("192.168.0.31"), Place::OtherLan);
        assert_eq!(at("10.0.0.5"), Place::OtherLan);
        assert_eq!(at("100.101.102.103"), Place::Vpn);
        assert_eq!(at("203.0.113.7"), Place::Far);
        assert_eq!(place(None, &nets()), Place::Far);
        // A mask of zero would put the whole Internet next door.
        let open = [(Ipv4Addr::new(10, 8, 0, 2), Ipv4Addr::UNSPECIFIED)];
        assert_eq!(
            place(Some("203.0.113.7".parse().unwrap()), &open),
            Place::Far
        );
        assert_eq!(
            place(Some("192.168.1.31".parse().unwrap()), &nets()[..1]),
            Place::NoNetwork
        );
    }

    #[test]
    fn each_failure_names_its_likely_cause() {
        use ErrorKind::*;
        let said = |kind, place| connect_text(Target::Live, "hote", 7878, kind, place);
        for (text, cause) in [
            (
                said(ConnectionRefused, Place::Here),
                crate::tr!("Partage arrêté", "Sharing stopped"),
            ),
            // Refused: the machine answered, whatever network its address seems to be on.
            (
                said(ConnectionRefused, Place::OtherLan),
                crate::tr!("Partage arrêté", "Sharing stopped"),
            ),
            (
                said(TimedOut, Place::OtherLan),
                crate::tr!("Autre réseau", "Another network"),
            ),
            (
                said(TimedOut, Place::Here),
                crate::tr!("pare-feu bloque", "firewall probably blocks"),
            ),
            (
                said(HostUnreachable, Place::Here),
                crate::tr!("injoignable", "unreachable"),
            ),
            (said(TimedOut, Place::Vpn), "VPN"),
            (
                said(NetworkUnreachable, Place::NoNetwork),
                crate::tr!("Pas de réseau", "No network"),
            ),
            (
                said(TimedOut, Place::Far),
                crate::tr!("le serveur est arrêté", "the server is stopped"),
            ),
            (
                said(PermissionDenied, Place::Far),
                crate::tr!("Pare-feu", "Firewall"),
            ),
            (
                connect_text(Target::Team, "hote", 7879, ConnectionRefused, Place::Far),
                crate::tr!("Serveur arrêté", "Server stopped"),
            ),
        ] {
            assert!(text.contains(cause), "{cause} : {text}");
        }
    }

    #[test]
    fn the_systems_message_follows_the_explanation() {
        let e = std::io::Error::new(ErrorKind::ConnectionRefused, "os error 61");
        let ip = Some(Ipv4Addr::LOCALHOST.into());
        let text = connect(Target::Live, "127.0.0.1", 7878, ip, &e);
        assert!(
            text.contains("7878") && text.contains("os error 61"),
            "{text}"
        );
    }
}
