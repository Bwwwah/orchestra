//! The number on the app's icon, in the Dock: what is « À traiter » in the inbox, nothing else.
//! macOS only: eframe has no such thing for the other systems.

/// Shows `n` on the icon, or takes the number off at 0. From any thread: with the window
/// hidden, the conductor says it.
#[cfg(target_os = "macos")]
pub(super) fn badge(n: usize) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSString};
    dispatch2::DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let text = (n > 0).then(|| NSString::from_str(&super::parts::kit::badge_text(n)));
        NSApplication::sharedApplication(main).dockTile().setBadgeLabel(text.as_deref());
    });
}

#[cfg(not(target_os = "macos"))]
pub(super) fn badge(_: usize) {}
