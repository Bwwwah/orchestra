//! Several windows side by side: each is an Orchestra program of its own, on its own space.
//!
//! A space is shown by one window at a time: the window holds `window.lock` in the space's
//! folder for as long as it shows it. Asked for a space another window shows, Orchestra asks
//! that window to come to the front (`window.front`) instead of opening a second one.
//!
//! One of the windows, the first one opened, also holds `main-window.lock` in the data folder:
//! it alone does what must be done once on this computer (the messaging bot, the servers, the
//! update). When it closes, another one takes over.
//!
//! The system lets go of a lock when its program ends, even after a crash.

use crate::space::dir_of;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A lock held until dropped. `None` inside: the disk knows no locks; the work goes on
/// without, as for the workspace (`store::lock_file`).
pub struct Held(Option<File>);

impl Drop for Held {
    /// As for `store::WorkspaceLock`: a program being started may have the file open too.
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = f.unlock();
        }
    }
}

/// Holds the file `path`, unless another window does.
fn hold_file(path: &Path) -> Option<Held> {
    match crate::store::open_lock(path) {
        Ok(f) => match f.try_lock() {
            Ok(()) => Some(Held(Some(f))),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Error(_)) => Some(Held(None)),
        },
        Err(_) => Some(Held(None)),
    }
}

/// Shows space `id` in this window from now on; None while another window shows it.
pub fn hold(id: &str) -> Option<Held> {
    hold_file(&dir_of(id).join("window.lock"))
}

/// Makes this window the main one; None while another is.
pub fn hold_main() -> Option<Held> {
    hold_main_in(&crate::store::data_dir())
}

fn hold_main_in(data: &Path) -> Option<Held> {
    hold_file(&data.join("main-window.lock"))
}

/// Whether a window works in the data folder `data`.
pub fn any_in(data: &Path) -> bool {
    data.is_dir() && hold_main_in(data).is_none()
}

fn front_file(id: &str) -> PathBuf {
    dir_of(id).join("window.front")
}

/// Asks the window that shows space `id` to come to the front, on `page` if given.
pub fn ask_front(id: &str, page: Option<&str>) {
    let _ = crate::store::write_atomic(&front_file(id), page.unwrap_or("").as_bytes());
}

/// Whether the window that shows space `id` is asked to come to the front.
pub fn front_asked(id: &str) -> bool {
    front_file(id).exists()
}

/// Takes that request: the page to show, empty when none was given.
pub fn take_front(id: &str) -> Option<String> {
    let file = front_file(id);
    let page = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    Some(page.trim().to_string())
}

/// At launch: holds space `id`, or has the window that shows it come to the front (on `page`),
/// then None. A window that is closing answers no more: its space is taken once it is free.
pub fn enter(id: &str, page: Option<&str>) -> Option<Held> {
    enter_within(id, page, Duration::from_secs(10))
}

fn enter_within(id: &str, page: Option<&str>, limit: Duration) -> Option<Held> {
    let start = Instant::now();
    let mut asked = false;
    loop {
        if let Some(held) = hold(id) {
            // Asked just above, or left by a window that ended before answering.
            let _ = std::fs::remove_file(front_file(id));
            return Some(held);
        }
        if !asked {
            ask_front(id, page);
            asked = true;
        } else if !front_asked(id) || start.elapsed() > limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The title of the window that shows the space called `space`, which tells it from the others
/// in the system's lists of windows.
pub fn title(space: &str) -> String {
    let app = match crate::test_copy::current() {
        Some(_) => crate::tr!("Orchestra — version de test", "Orchestra — test version"),
        None => "Orchestra",
    };
    match space.trim() {
        "" => app.to_string(),
        name => format!("{app} — {name}"),
    }
}

/// The developer aids of one window (a script to play, a picture to take): not for the others.
const ONE_WINDOW: [&str; 6] = [
    "ORCHESTRA_AUTO_RUN",
    "ORCHESTRA_DEMO",
    "ORCHESTRA_DRIVE",
    "ORCHESTRA_SHOT",
    "ORCHESTRA_SHOT_FRAME",
    "ORCHESTRA_SHOT_RESIZE",
];

/// Opens a window of its own on space `id`: this same program, in the same data folder.
pub fn open(id: &str) -> std::io::Result<()> {
    let mut c = crate::proc::command(std::env::current_exe()?);
    c.args(["ouvrir", "--espace", id])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for v in ONE_WINDOW {
        c.env_remove(v);
    }
    // Ctrl+C in the terminal this window was started from stops this one only.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn()?;
    // Waited for: on Unix it would stay listed as a dead process once closed.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A space of its own in the tests' data folder.
    fn space() -> String {
        crate::store::test_data_dir();
        crate::model::new_id()
    }

    #[test]
    fn a_space_is_shown_by_one_window() {
        let (a, b) = (space(), space());
        let held = hold(&a).unwrap();
        assert!(hold(&a).is_none(), "already shown");
        assert!(hold(&b).is_some(), "another space is free");
        drop(held);
        assert!(hold(&a).is_some(), "free once closed");
    }

    #[test]
    fn a_second_launch_brings_the_window_to_the_front() {
        let id = space();
        let _held = hold(&id).unwrap();
        std::thread::scope(|s| {
            let second = s.spawn(|| enter_within(&id, Some("p1"), Duration::from_secs(20)));
            let start = Instant::now();
            let page = loop {
                if let Some(p) = take_front(&id) {
                    break p;
                }
                assert!(start.elapsed() < Duration::from_secs(10), "never asked");
                std::thread::sleep(Duration::from_millis(10));
            };
            assert_eq!(page, "p1");
            assert!(second.join().unwrap().is_none(), "no second window");
        });
        assert!(!front_asked(&id));
    }

    /// The window shown was closing: the new one opens once the space is free.
    #[test]
    fn a_launch_waits_for_a_window_that_closes() {
        let id = space();
        let held = hold(&id).unwrap();
        std::thread::scope(|s| {
            let second = s.spawn(|| enter_within(&id, None, Duration::from_secs(20)));
            while !front_asked(&id) {
                std::thread::sleep(Duration::from_millis(10));
            }
            drop(held);
            assert!(second.join().unwrap().is_some());
        });
        assert!(!front_asked(&id), "the request is over");
    }

    #[test]
    fn one_window_is_the_main_one_and_another_takes_over() {
        let data = std::env::temp_dir().join(format!("orchestra-win-{}", crate::model::new_id()));
        assert!(!any_in(&data), "no folder yet, and none made");
        assert!(!data.exists());
        std::fs::create_dir_all(&data).unwrap();
        let first = hold_main_in(&data).unwrap();
        assert!(any_in(&data) && hold_main_in(&data).is_none());
        drop(first);
        assert!(!any_in(&data));
        assert!(hold_main_in(&data).is_some());
        std::fs::remove_dir_all(&data).unwrap();
    }
}
