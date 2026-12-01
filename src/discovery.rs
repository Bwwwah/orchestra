//! Announcing on the local network (mDNS, Apple's Bonjour) the spaces served by this
//! computer: live sharing (live.rs) and the team space server (team.rs). The others can then
//! find them without typing an address.
//!
//! Everyone on the network reads an announcement, so it says only the kind of space, its name
//! and the port: never the code nor an invitation, which are still needed to get in.

use mdns_sd::{IfKind, IfPredicate, ServiceDaemon, ServiceInfo};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// The type of service Orchestra's spaces are announced as (also in packaging/Info.plist).
pub const SERVICE: &str = "_orchestra._tcp.local.";

/// How often the space's name is read again: renaming it changes the announcement.
const NAME_CHECK: Duration = Duration::from_secs(30);
/// How long, at most, stopping waits for the network to be told the space is gone.
const GOODBYE: Duration = Duration::from_millis(500);
/// Bytes the space's name takes at most (a property holds 255 with its key).
const NAME_BYTES: usize = 200;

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
        // The servers listen on IPv4 only.
        daemon
            .disable_interface(IfKind::IPv6)
            .map_err(|e| e.to_string())?;
        // Nothing on VPNs, containers and virtual machines, except on the network whose
        // address is the one given to the others.
        let main = crate::live::local_ip();
        daemon
            .disable_interface(IfKind::Predicate(IfPredicate::new(move |i| {
                !i.is_loopback()
                    && crate::live::is_virtual_interface(&i.name)
                    && i.ip().to_string() != main
            })))
            .map_err(|e| e.to_string())?;
        // Tells apart this announcement from the others, whatever their names.
        let id = crate::identity::random_hex(4);
        let mut said = name();
        let info = service_info(kind, &said, port, &id)?;
        let fullname = info.get_fullname().to_string();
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
    use mdns_sd::ServiceEvent;
    use std::time::Instant;

    #[test]
    fn an_announcement_says_the_kind_the_name_and_the_port_only() {
        let info = service_info(Kind::Team, " Équipe produit ", 7879, "0a1b2c3d").unwrap();
        assert_eq!(info.get_fullname(), "Orchestra-0a1b2c3d._orchestra._tcp.local.");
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
