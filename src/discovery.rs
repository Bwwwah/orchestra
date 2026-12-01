//! Announcing on the local network (mDNS, Apple's Bonjour) the spaces served by this
//! computer: live sharing (live.rs) and the team space server (team.rs). The others can then
//! find them without typing an address.
//!
//! Everyone on the network reads an announcement, so it says only the kind of space, its name
//! and the port: never the code nor an invitation, which are still needed to get in.
//!
//! The other way round, [`Browser`] finds the spaces the others announce. Anyone on the network
//! can announce anything: what is read is only shown, and never connected to by itself.

use crate::LockOrRecover;
use mdns_sd::{IfKind, IfPredicate, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::{BTreeMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The type of service Orchestra's spaces are announced as (also in packaging/Info.plist).
pub const SERVICE: &str = "_orchestra._tcp.local.";

/// How often the space's name is read again: renaming it changes the announcement.
const NAME_CHECK: Duration = Duration::from_secs(30);
/// How long, at most, stopping waits for the network to be told the space is gone.
const GOODBYE: Duration = Duration::from_millis(500);
/// Bytes the space's name takes at most (a property holds 255 with its key).
const NAME_BYTES: usize = 200;
/// How many spaces found are kept at most: a network can't fill the menu without end.
const FOUND_MAX: usize = 20;

/// The announcements made by this app, which its own list leaves out.
static OWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Live sharing: joined with the address and the code.
    Live,
    /// A team space: joined with an invitation.
    Team,
}

impl Kind {
    /// As written in the announcement's `kind` property.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Live => "live",
            Kind::Team => "team",
        }
    }

    fn from_key(key: &str) -> Option<Kind> {
        [Kind::Live, Kind::Team]
            .into_iter()
            .find(|k| k.key() == key)
    }
}

/// Only IPv4, which the servers listen on, and nothing on VPNs, containers and virtual
/// machines, except on the network whose address is `main`, the one given to the others.
fn local_network_only(daemon: &ServiceDaemon, main: String) -> Result<(), String> {
    daemon
        .disable_interface(IfKind::IPv6)
        .map_err(|e| e.to_string())?;
    daemon
        .disable_interface(IfKind::Predicate(IfPredicate::new(move |i| {
            !i.is_loopback()
                && crate::live::is_virtual_interface(&i.name)
                && i.ip().to_string() != main
        })))
        .map_err(|e| e.to_string())
}

/// A space being announced. Dropping it tells the network it is gone.
pub struct Announcement {
    stop: Option<Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Announcement {
    fn drop(&mut self) {
        drop(self.stop.take());
        // Waited for: when the app quits, the goodbye must have left.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Announcement {
    /// Tell the network that a space of `kind` is served here on `port`. `name` gives its
    /// name, read again from time to time.
    pub fn start(
        kind: Kind,
        port: u16,
        name: impl Fn() -> String + Send + 'static,
    ) -> Result<Announcement, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        Self::on(daemon, kind, port, name)
    }

    fn on(
        daemon: ServiceDaemon,
        kind: Kind,
        port: u16,
        name: impl Fn() -> String + Send + 'static,
    ) -> Result<Announcement, String> {
        local_network_only(&daemon, crate::live::local_ip())?;
        // Tells apart this announcement from the others, whatever their names.
        let id = crate::identity::random_hex(4);
        let mut said = name();
        let info = service_info(kind, &said, port, &id)?;
        let fullname = info.get_fullname().to_string();
        // Before it leaves: a browser of this app may hear it at once.
        OWN.lock_or_recover().push(fullname.clone());
        daemon.register(info).map_err(|e| e.to_string())?;
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(NAME_CHECK) {
                let now = name();
                if now != said
                    && let Ok(info) = service_info(kind, &now, port, &id)
                    && daemon.register(info).is_ok()
                {
                    said = now;
                }
            }
            if let Ok(gone) = daemon.unregister(&fullname) {
                let _ = gone.recv_timeout(GOODBYE);
            }
            let _ = daemon.shutdown();
        });
        Ok(Announcement {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

/// A space found on the local network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What tells its announcement apart from the others.
    pub id: String,
    pub kind: Kind,
    /// Empty when it gives none.
    pub name: String,
    /// `host:port`.
    pub address: String,
}

/// The spaces found, by announcement.
type List = BTreeMap<String, Found>;

/// Looks for the spaces announced on the local network, until dropped.
pub struct Browser {
    daemon: ServiceDaemon,
    list: Arc<Mutex<List>>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

impl Browser {
    /// Start looking. `wake` is called each time the list changes.
    pub fn start(wake: impl Fn() + Send + 'static) -> Result<Browser, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let main = crate::live::local_ip();
        local_network_only(&daemon, main.clone())?;
        let events = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
        let list = Arc::new(Mutex::new(List::new()));
        let shared = list.clone();
        // Ends with the daemon: its side of the channel is then closed.
        std::thread::spawn(move || {
            while let Ok(event) = events.recv() {
                let changed = {
                    let own = OWN.lock_or_recover().clone();
                    note_event(&mut shared.lock_or_recover(), event, &own, &main)
                };
                if changed {
                    wake();
                }
            }
        });
        Ok(Browser { daemon, list })
    }

    /// The spaces found so far, by name.
    pub fn spaces(&self) -> Vec<Found> {
        by_name(&self.list.lock_or_recover())
    }
}

fn by_name(list: &List) -> Vec<Found> {
    let mut all: Vec<Found> = list.values().cloned().collect();
    all.sort_by_cached_key(|f| (f.name.to_lowercase(), f.address.clone(), f.id.clone()));
    all
}

/// Bring `list` up to date with `event`; true when it changed.
fn note_event(list: &mut List, event: ServiceEvent, own: &[String], local: &str) -> bool {
    match event {
        ServiceEvent::ServiceResolved(s) => {
            let id = s.get_fullname();
            let found = read_found(
                id,
                s.get_property_val_str("kind"),
                s.get_property_val_str("name"),
                s.get_port(),
                &s.get_addresses_v4(),
                local,
            );
            keep(list, id, found, own)
        }
        ServiceEvent::ServiceRemoved(_, id) => list.remove(&id).is_some(),
        _ => false,
    }
}

/// What announcement `id` now says (None: nothing usable); true when `list` changed.
fn keep(list: &mut List, id: &str, found: Option<Found>, own: &[String]) -> bool {
    let Some(found) = found.filter(|_| !own.iter().any(|o| o == id)) else {
        return list.remove(id).is_some();
    };
    if list.get(id) == Some(&found) || (!list.contains_key(id) && list.len() >= FOUND_MAX) {
        return false;
    }
    list.insert(id.to_string(), found);
    true
}

/// An announcement read: None when it isn't a space this version can show.
fn read_found(
    id: &str,
    kind: Option<&str>,
    name: Option<&str>,
    port: u16,
    addresses: &HashSet<Ipv4Addr>,
    local: &str,
) -> Option<Found> {
    let kind = Kind::from_key(kind?)?;
    let address = pick_address(addresses, local)?;
    // Written by someone else: nothing in it may break the line it is shown on.
    let name: String = name
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    (port != 0).then(|| Found {
        id: id.to_string(),
        kind,
        name: cut(name.trim(), NAME_BYTES).to_string(),
        address: format!("{address}:{port}"),
    })
}

/// Among a computer's addresses, the one to show: on the same network as `local` if possible.
/// This computer's own loopback only when there is nothing else.
fn pick_address(addresses: &HashSet<Ipv4Addr>, local: &str) -> Option<Ipv4Addr> {
    let local = local.parse::<Ipv4Addr>().map(u32::from).ok();
    addresses
        .iter()
        .filter(|ip| !ip.is_unspecified())
        .min_by_key(|ip| {
            let shared = local.map_or(0, |l| (l ^ u32::from(**ip)).leading_zeros());
            (
                ip.is_loopback(),
                ip.is_link_local(),
                !ip.is_private(),
                std::cmp::Reverse(shared),
                **ip,
            )
        })
        .copied()
}

/// `text` cut to `bytes` at most, between two characters.
fn cut(text: &str, bytes: usize) -> &str {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// What is announced. `id` makes the instance and the host names unique: the host name is not
/// the computer's, which the system already announces itself.
fn service_info(kind: Kind, name: &str, port: u16, id: &str) -> Result<ServiceInfo, String> {
    let properties = [
        ("v", "1"),
        ("kind", kind.key()),
        ("name", cut(name.trim(), NAME_BYTES)),
    ];
    ServiceInfo::new(
        SERVICE,
        &format!("Orchestra-{id}"),
        &format!("orchestra-{id}.local."),
        // No address given: those of each network, followed as they change.
        "",
        port,
        &properties[..],
    )
    .map(ServiceInfo::enable_addr_auto)
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn ips(list: &[&str]) -> HashSet<Ipv4Addr> {
        list.iter().map(|a| a.parse().unwrap()).collect()
    }

    fn found(id: &str, name: &str) -> Option<Found> {
        read_found(
            id,
            Some("team"),
            Some(name),
            7879,
            &ips(&["192.168.1.30"]),
            "192.168.1.20",
        )
    }

    #[test]
    fn an_announcement_is_read_only_when_it_is_a_space() {
        let one = found("a", "  Équipe\n\u{202E}produit ").unwrap();
        assert_eq!(one.kind, Kind::Team);
        assert_eq!(one.name, "Équipeproduit");
        assert_eq!(one.address, "192.168.1.30:7879");
        let at = ips(&["192.168.1.30"]);
        let read = |kind, port, at: &HashSet<Ipv4Addr>| read_found("a", kind, None, port, at, "");
        assert_eq!(read(Some("live"), 7878, &at).unwrap().name, "");
        for kind in [None, Some(""), Some("autre")] {
            assert_eq!(read(kind, 7878, &at), None, "{kind:?}");
        }
        assert_eq!(read(Some("live"), 0, &at), None);
        assert_eq!(read(Some("live"), 7878, &ips(&[])), None);
        assert_eq!(read(Some("live"), 7878, &ips(&["0.0.0.0"])), None);
        let long = "é".repeat(300);
        assert_eq!(found("a", &long).unwrap().name, "é".repeat(100));
    }

    #[test]
    fn the_address_shown_is_the_one_on_this_network() {
        let pick = |list: &[&str], local| pick_address(&ips(list), local).map(|a| a.to_string());
        let several = ["127.0.0.1", "169.254.3.4", "10.0.0.5", "192.168.1.30"];
        assert_eq!(pick(&several, "192.168.1.20"), Some("192.168.1.30".into()));
        assert_eq!(pick(&several, "10.0.0.9"), Some("10.0.0.5".into()));
        assert_eq!(
            pick(&["127.0.0.1", "203.0.113.4"], "192.168.1.20"),
            Some("203.0.113.4".into())
        );
        assert_eq!(pick(&["127.0.0.1"], "?"), Some("127.0.0.1".into()));
    }

    #[test]
    fn the_list_follows_the_announcements_without_this_apps_own() {
        let mut list = List::new();
        let own = vec!["mine".to_string()];
        assert!(!keep(&mut list, "mine", found("mine", "Moi"), &own));
        assert!(keep(&mut list, "b", found("b", "zèbre"), &own));
        assert!(keep(&mut list, "a", found("a", "Atelier"), &own));
        // Heard again unchanged, then renamed.
        assert!(!keep(&mut list, "a", found("a", "Atelier"), &own));
        assert!(keep(&mut list, "a", found("a", "boutique"), &own));
        let names: Vec<String> = by_name(&list).into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["boutique", "zèbre"]);
        let gone = ServiceEvent::ServiceRemoved(SERVICE.into(), "a".into());
        assert!(note_event(&mut list, gone.clone(), &own, ""));
        assert!(!note_event(&mut list, gone, &own, ""));
        // No longer readable: taken off.
        assert!(keep(&mut list, "b", None, &own));
        assert!(list.is_empty());
        for i in 0..FOUND_MAX + 5 {
            let id = i.to_string();
            keep(&mut list, &id, found(&id, "x"), &own);
        }
        assert_eq!(list.len(), FOUND_MAX);
        // Full, but those already there are still followed.
        assert!(keep(&mut list, "0", found("0", "y"), &own));
    }

    #[test]
    fn an_announcement_says_the_kind_the_name_and_the_port_only() {
        let info = service_info(Kind::Team, " Équipe produit ", 7879, "0a1b2c3d").unwrap();
        assert_eq!(
            info.get_fullname(),
            "Orchestra-0a1b2c3d._orchestra._tcp.local."
        );
        assert_eq!(info.get_hostname(), "orchestra-0a1b2c3d.local.");
        assert_eq!(info.get_port(), 7879);
        assert!(info.is_addr_auto());
        let mut said: Vec<(&str, &str)> = info
            .get_properties()
            .iter()
            .map(|p| (p.key(), p.val_str()))
            .collect();
        said.sort_unstable();
        assert_eq!(
            said,
            vec![("kind", "team"), ("name", "Équipe produit"), ("v", "1")]
        );
        assert_eq!(Kind::Live.key(), "live");
    }

    #[test]
    fn a_long_name_is_cut_between_two_characters() {
        let long = "é".repeat(300);
        let info = service_info(Kind::Live, &long, 7878, "00").unwrap();
        assert_eq!(info.get_property_val_str("name"), Some(&*"é".repeat(100)));
        assert_eq!(cut("aé", 2), "a");
        assert_eq!(cut("abc", 8), "abc");
    }

    /// Announced then found, then gone, through the machine's real network. Left out of the
    /// usual run: a network or firewall without multicast would fail it.
    /// `cargo test -- discovery:: --include-ignored`
    #[test]
    #[ignore = "needs a network that carries multicast"]
    fn an_announcement_is_found_then_gone() {
        // Not the usual port: nothing of this test reaches a real Orchestra.
        let port = 45353;
        let browser = ServiceDaemon::new_with_port(port).unwrap();
        browser.disable_interface(IfKind::IPv6).unwrap();
        let events = browser.browse(SERVICE).unwrap();
        let announcement = Announcement::on(
            ServiceDaemon::new_with_port(port).unwrap(),
            Kind::Live,
            7878,
            || "Essai".to_string(),
        )
        .unwrap();
        let wait = |wanted: &dyn Fn(&ServiceEvent) -> bool| {
            let until = Instant::now() + Duration::from_secs(15);
            while let Ok(e) = events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if wanted(&e) {
                    return Some(e);
                }
            }
            None
        };
        let found = wait(&|e| matches!(e, ServiceEvent::ServiceResolved(_)));
        let Some(ServiceEvent::ServiceResolved(s)) = found else {
            panic!("not found")
        };
        assert_eq!(s.get_port(), 7878);
        assert_eq!(s.get_property_val_str("name"), Some("Essai"));
        assert!(!s.get_addresses().is_empty(), "no address");
        println!("found at {:?}", s.get_addresses());
        drop(announcement);
        assert!(
            wait(&|e| matches!(e, ServiceEvent::ServiceRemoved(..))).is_some(),
            "no goodbye"
        );
        let _ = browser.shutdown();
    }
}
