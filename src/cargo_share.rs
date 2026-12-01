//! One Cargo build folder (CARGO_TARGET_DIR) per project, shared by the copies of its
//! sessions: each new copy would otherwise compile every dependency again.
//!
//! The shared folder alone is not safe. Cargo gives the project's own crates the same file
//! names in every copy and judges them up to date by file dates: a copy whose files are older
//! than the last build, made in another copy, would be told it is up to date, and would run
//! and test the other copy's code. So each copy also gets its own RUSTC_WORKSPACE_WRAPPER, a
//! script which only runs the compiler: Cargo puts its path in the file names of the
//! workspace's own crates, kept apart per copy, while the dependencies stay shared.
//!
//! What stays shared: `cargo clippy` sets that variable to its own program, so its warnings
//! (not what is built or tested) can be another copy's; and the programs copied out under
//! their plain name (`target/debug/<name>`) are those of the copy that built last.

use crate::auto::Agent;
use std::path::{Path, PathBuf};

/// The script's name, in the folder of the copy's settings (`Agent::config_dir`).
const WRAPPER: &str = "rustc-copy";
const SCRIPT: &str = "#!/bin/sh\n\
# Written by Orchestra: only runs the compiler. Its path, one per copy, keeps the project's\n\
# own crates of each copy apart in the shared build folder.\n\
exec \"$@\"\n";

/// What the session of `agent` and the checks of its work are given in the copy `worktree`
/// of the repository `root`. Empty (the copy builds in its own `target`):
/// - for an AI kept in a sandbox (Codex, Antigravity): what it wrote in a folder shared with
///   other sessions could later be run outside any sandbox (see `verify::runs_for`);
/// - without a copy (the session works in the project's folder), without a Cargo project at
///   its root, or with local crates the wrapper wouldn't keep apart (`shareable`);
/// - on Windows, where the wrapper would have to be a program.
pub fn vars(agent: Agent, root: &str, worktree: &str) -> Vec<(&'static str, String)> {
    if !cfg!(unix) || !crate::verify::runs_for(agent) {
        return Vec::new();
    }
    let wrapper_dir = agent.config_dir(Path::new(worktree));
    vars_in(&crate::store::data_dir(), &wrapper_dir, root, worktree)
}

/// `vars` with Orchestra's data folder and the copy's settings folder given.
fn vars_in(
    data: &Path,
    wrapper_dir: &Path,
    root: &str,
    worktree: &str,
) -> Vec<(&'static str, String)> {
    if root.is_empty() || Path::new(root) == Path::new(worktree) {
        return Vec::new();
    }
    let manifest = Path::new(worktree).join("Cargo.toml");
    if !std::fs::read_to_string(manifest).is_ok_and(|t| shareable(&t)) {
        return Vec::new();
    }
    // Without its wrapper a copy must not share: both variables or neither.
    let wrapper = match write_wrapper(wrapper_dir) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("orchestra: build folder not shared ({e})");
            return Vec::new();
        }
    };
    vec![
        (
            "CARGO_TARGET_DIR",
            target_dir(data, root).display().to_string(),
        ),
        ("RUSTC_WORKSPACE_WRAPPER", wrapper.display().to_string()),
    ]
}

/// The shared build folder of the repository at `root`, in Orchestra's data folder: named
/// after it, with a fingerprint of its whole path (two repositories may have the same name).
fn target_dir(data: &Path, root: &str) -> PathBuf {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(root.as_bytes());
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let name: String = Path::new(root)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(30)
        .collect();
    data.join("targets").join(format!("{name}-{hex}"))
}

/// Left alone when already there: rewriting it would change nothing, but could fail a build
/// reading it.
fn write_wrapper(dir: &Path) -> std::io::Result<PathBuf> {
    let file = dir.join(WRAPPER);
    if std::fs::read_to_string(&file).ok().as_deref() != Some(SCRIPT) {
        std::fs::create_dir_all(dir)?;
        std::fs::write(&file, SCRIPT)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(file)
}

/// Whether every local crate of this root `Cargo.toml` is one of the workspace's own, the
/// only ones the wrapper keeps apart. Local dependencies (`path = …`) are, in a workspace
/// which excludes nothing; those of `[patch]` and `[replace]` are not. In doubt, no.
fn shareable(manifest: &str) -> bool {
    let (mut workspace, mut excludes) = (false, false);
    let (mut local, mut patched) = (false, false);
    let mut section = String::new();
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']).trim().to_string();
            workspace |= section == "workspace" || section.starts_with("workspace.");
            continue;
        }
        excludes |= section == "workspace" && line.starts_with("exclude");
        if has_path_key(line) {
            if section.starts_with("patch") || section.starts_with("replace") {
                patched = true;
            } else if section.contains("dependencies") {
                local = true;
            }
        }
    }
    !patched && (!local || (workspace && !excludes))
}

/// `path = …` on its own, inside `{ … }` or after a dotted name (`foo.path = …`).
fn has_path_key(line: &str) -> bool {
    line.match_indices("path").any(|(i, word)| {
        let starts = line[..i]
            .chars()
            .next_back()
            .is_none_or(|c| " \t{,.".contains(c));
        starts && line[i + word.len()..].trim_start().starts_with('=')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orch-share-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A tiny project in `dir`, its program printing `says`.
    fn project(dir: &Path, says: &str) {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            format!("fn main() {{ print!(\"{says}\"); }}\n"),
        )
        .unwrap();
    }

    #[test]
    fn local_crates_the_wrapper_misses_forbid_sharing() {
        assert!(shareable(
            "[package]\nname = \"a\"\n[dependencies]\nserde = \"1\"\n"
        ));
        // A target's own path is not a dependency.
        assert!(shareable("[lib]\npath = \"src/x.rs\"\n"));
        assert!(shareable(
            "[dependencies]\n# b = { path = \"b\" }\nc = \"1\"\n"
        ));
        assert!(shareable("[dependencies]\nserde_path_to_error = \"1\"\n"));
        assert!(shareable(
            "[workspace]\n[dependencies]\nb = { path = \"b\" }\n"
        ));
        assert!(!shareable("[dependencies]\nb = { path = \"b\" }\n"));
        assert!(!shareable("[dev-dependencies.b]\npath = \"b\"\n"));
        assert!(!shareable("[dependencies]\nb.path = \"b\"\n"));
        assert!(!shareable(
            "[workspace]\nexclude = [\"b\"]\n[dependencies]\nb={path=\"b\"}\n"
        ));
        assert!(!shareable(
            "[workspace]\n[patch.crates-io]\nb = { path = \"vendor/b\" }\n"
        ));
    }

    #[test]
    fn copies_of_one_repository_share_the_folder_and_not_the_wrapper() {
        let data = temp();
        let (a, b) = (data.join("a"), data.join("b"));
        project(&a, "a");
        project(&b, "b");
        let of = |copy: &Path, root: &str| {
            vars_in(
                &data,
                &copy.join("settings"),
                root,
                &copy.display().to_string(),
            )
        };
        let (va, vb) = (of(&a, "/code/app"), of(&b, "/code/app"));
        assert_eq!(va[0].0, "CARGO_TARGET_DIR");
        assert_eq!(va[0], vb[0]);
        assert_eq!(va[1].0, "RUSTC_WORKSPACE_WRAPPER");
        assert_ne!(va[1], vb[1]);
        assert_ne!(of(&a, "/other/app")[0], va[0]);
        // Not a copy, or not a Cargo project: nothing.
        assert!(of(&a, &a.display().to_string()).is_empty());
        assert!(of(&a, "").is_empty());
        assert!(of(&data.join("none"), "/code/app").is_empty());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn sandboxed_ais_keep_their_own_folder() {
        for agent in [Agent::Codex, Agent::Antigravity] {
            assert!(vars(agent, "/code/app", "/copies/app").is_empty());
        }
    }

    /// With the real Cargo: after the other copy has built, each copy still runs its own
    /// code. Without the wrapper, the second one would be told it is up to date.
    #[cfg(unix)]
    #[test]
    fn each_copy_runs_its_own_code_from_the_shared_folder() {
        let data = temp();
        let (a, b) = (data.join("a"), data.join("b"));
        // Both written before any build, as two copies already at work.
        project(&a, "code of a");
        project(&b, "code of b");
        let run = |copy: &Path| {
            let vars = vars_in(
                &data,
                &copy.join("settings"),
                "/code/app",
                &copy.display().to_string(),
            );
            assert_eq!(vars.len(), 2);
            let o = std::process::Command::new(env!("CARGO"))
                .args(["run", "--offline", "--quiet"])
                .current_dir(copy)
                .envs(vars)
                .env_remove("CARGO_BUILD_TARGET")
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        assert_eq!(run(&a), "code of a");
        assert_eq!(run(&b), "code of b");
        assert_eq!(run(&a), "code of a");
        assert!(!a.join("target").exists() && !b.join("target").exists());
        let _ = std::fs::remove_dir_all(data);
    }
}
