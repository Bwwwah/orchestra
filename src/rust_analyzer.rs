//! Why Claude Code says « Language server "plugin:rust-analyzer-lsp:rust-analyzer" couldn't
//! start »: its Rust plugin only starts `rust-analyzer`, which the person installs. rustup puts
//! a `rust-analyzer` shortcut on the PATH even without the component behind it, so the program
//! looks installed and stops at once, in any terminal as in Orchestra's sessions.
//!
//! Looked for at start, in the background, and told once in the inbox with the command to copy
//! (`Settings::rust_analyzer_told`). Nothing is installed and no plugin is switched off.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// The plugin, whatever the marketplace it comes from (`<name>@<marketplace>`).
const PLUGIN: &str = "rust-analyzer-lsp@";
const COMMAND: &str = "rustup component add rust-analyzer";

/// The plugin is on and its program doesn't run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Missing {
    /// rustup is there to add it.
    pub rustup: bool,
}

/// Blocks (it starts programs): off the window's thread.
pub fn missing() -> Option<Missing> {
    let homes = crate::accounts::homes(crate::auto::Agent::ClaudeCode);
    missing_in(&homes, &crate::sync::terminal_path())
}

fn missing_in(homes: &[PathBuf], path: &str) -> Option<Missing> {
    if !homes.iter().any(|h| plugin_on(h)) {
        return None;
    }
    if let Some(bin) = crate::sync::which("rust-analyzer", path) {
        let mut cmd = crate::proc::command(bin);
        cmd.arg("--version")
            .env("PATH", path)
            // Only a look: the shortcut must not download a toolchain.
            .env("RUSTUP_AUTO_INSTALL", "0");
        if let Some(home) = dirs::home_dir() {
            cmd.current_dir(home);
        }
        // No answer in time doesn't tell that it is missing.
        let said = crate::proc::output_within(cmd, Duration::from_secs(20))?;
        if !said.trim().is_empty() {
            return None;
        }
    }
    Some(Missing {
        rustup: crate::sync::which("rustup", path).is_some(),
    })
}

/// Whether the plugin is switched on in the Claude Code account kept in `home`.
fn plugin_on(home: &Path) -> bool {
    std::fs::read(home.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| {
            let plugins = v.get("enabledPlugins")?.as_object()?;
            Some(plugins.iter().any(|(k, on)| k.starts_with(PLUGIN) && on == true))
        })
        .unwrap_or(false)
}

impl Missing {
    pub fn title(self) -> &'static str {
        crate::tr!(
            "Claude Code : rust-analyzer n'est pas installé",
            "Claude Code: rust-analyzer isn't installed"
        )
    }

    /// In Markdown: the inbox draws the command with its « Copier ».
    pub fn text(self) -> String {
        let why = crate::tr!(
            "Le plugin Rust de Claude Code est activé, mais le programme qu'il lance ne démarre pas. C'est la cause du message « Language server … couldn't start ». Les sessions fonctionnent quand même, sans l'analyse du code Rust.",
            "Claude Code's Rust plugin is on, but the program it starts doesn't run. This is what causes the message « Language server … couldn't start ». Sessions still work, without the analysis of Rust code."
        );
        let what = if self.rustup {
            crate::trf!(
                "Pour l'installer, lancez cette commande dans un terminal, puis ouvrez une nouvelle session :\n\n```sh\n{COMMAND}\n```",
                "To install it, run this command in a terminal, then open a new session:\n\n```sh\n{COMMAND}\n```"
            )
        } else {
            crate::tr!(
                "Pour l'installer, suivez https://rust-analyzer.github.io, puis ouvrez une nouvelle session.",
                "To install it, follow https://rust-analyzer.github.io, then open a new session."
            )
            .to_string()
        };
        let not_told_again = crate::tr!(
            "Orchestra n'installe rien et ne le redira pas.",
            "Orchestra installs nothing and won't say it again."
        );
        format!("{why}\n\n{what}\n\n{not_told_again}")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A Claude Code folder with these settings, and a PATH of only these programs.
    fn look(settings: &str, programs: &[(&str, &str)]) -> Option<Missing> {
        let dir = std::env::temp_dir().join(format!("orch-ra-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("settings.json"), settings).unwrap();
        for (name, script) in programs {
            let bin = dir.join("bin").join(name);
            std::fs::write(&bin, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let homes = [dir.join("no-account"), dir.clone()];
        let found = missing_in(&homes, &dir.join("bin").display().to_string());
        let _ = std::fs::remove_dir_all(dir);
        found
    }

    const ON: &str = r#"{"enabledPlugins": {"rust-analyzer-lsp@claude-plugins-official": true}}"#;
    /// What rustup's shortcut does without the component.
    const SHORTCUT: (&str, &str) = (
        "rust-analyzer",
        "echo \"error: Unknown binary 'rust-analyzer'\" >&2; exit 1",
    );

    #[test]
    fn a_shortcut_without_its_component_is_missing() {
        let rustup = ("rustup", "exit 0");
        assert_eq!(look(ON, &[SHORTCUT, rustup]), Some(Missing { rustup: true }));
        assert_eq!(look(ON, &[rustup]), Some(Missing { rustup: true }));
        assert_eq!(look(ON, &[]), Some(Missing { rustup: false }));
    }

    #[test]
    fn nothing_is_said_when_it_runs_or_the_plugin_is_off() {
        assert_eq!(look(ON, &[("rust-analyzer", "echo rust-analyzer 1.92.0")]), None);
        for off in [
            r#"{"enabledPlugins": {"rust-analyzer-lsp@claude-plugins-official": false}}"#,
            r#"{"enabledPlugins": {"other@claude-plugins-official": true}}"#,
            "{}",
            "not json",
        ] {
            assert_eq!(look(off, &[SHORTCUT]), None, "{off}");
        }
    }

    #[test]
    fn the_command_is_given_only_with_rustup() {
        let block = format!("```sh\n{COMMAND}\n```");
        assert!(Missing { rustup: true }.text().contains(&block));
        assert!(!Missing { rustup: false }.text().contains("rustup"));
    }
}
