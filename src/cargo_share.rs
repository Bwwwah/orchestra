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
//!
//! What a copy built of its own crates is of no use once it is gone, and Cargo never deletes
//! it (several GB per copy): `clean_later` does, and leaves the dependencies.

use crate::auto::Agent;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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

/// What the project's own crates left in the shared folders and wasn't written for this long
/// goes even while an old copy is still there; that copy would only compile them again.
const KEPT: Duration = Duration::from_secs(3 * 24 * 3600);

/// In the background, delete what the copies now gone built in the shared folders: at start,
/// and each time a copy is removed.
pub fn clean_later() {
    // The tests' data folder may be the person's own.
    if cfg!(test) {
        return;
    }
    std::thread::spawn(|| {
        // One at a time: the last one sees every copy already removed.
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = crate::LockOrRecover::lock_or_recover(&ONE);
        clean(&crate::store::data_dir());
    });
}

fn clean(data: &Path) {
    for target in entries(&data.join("targets")) {
        // `debug`, `release`…, or the same inside a platform's folder.
        let profiles: Vec<PathBuf> = entries(&target)
            .into_iter()
            .flat_map(|d| {
                let inside = entries(&d);
                std::iter::once(d).chain(inside)
            })
            // Recent versions of Cargo make no `deps`.
            .filter(|d| d.join("deps").is_dir() || d.join(".cargo-lock").is_file())
            .collect();
        // Only the workspace's own crates are compiled incrementally, never the dependencies.
        let own: HashSet<String> = profiles
            .iter()
            .flat_map(|p| entries(&p.join("incremental")))
            .filter_map(|d| Some(file_name(&d).rsplit_once('-')?.0.to_string()))
            .collect();
        for profile in profiles {
            let Some(_locks) = lock_builds(&profile) else {
                eprintln!("orchestra: {} is in use, not cleaned", profile.display());
                continue;
            };
            // Read once no build runs: a copy made since writes files newer than this.
            clean_profile(&profile, &own, cutoff(data, SystemTime::now()));
        }
    }
}

/// Files last written before this belong to no copy still there (or to none for `KEPT`).
fn cutoff(data: &Path, now: SystemTime) -> SystemTime {
    entries(&data.join("worktrees"))
        .iter()
        // Written by git when it makes the copy.
        .filter_map(|c| c.join(".git").metadata().ok()?.modified().ok())
        .min()
        .map_or(now, |oldest| oldest.max(now - KEPT))
}

/// Cargo's own locks on a profile's folder, all of them, waiting for the builds under way to
/// end; `None` after an hour. Never holds one while waiting for another, as Cargo may.
fn lock_builds(profile: &Path) -> Option<Vec<std::fs::File>> {
    let files = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];
    for attempt in 0..360 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(10));
        }
        let locks: Option<Vec<_>> = files
            .iter()
            .filter_map(|f| std::fs::File::open(profile.join(f)).ok())
            .map(|f| f.try_lock().is_ok().then_some(f))
            .collect();
        if locks.is_some() {
            return locks;
        }
    }
    None
}

/// Delete from a profile's folder the builds of the crates `own` last written before `cutoff`.
fn clean_profile(profile: &Path, own: &HashSet<String>, cutoff: SystemTime) {
    // A build is all that carries its fingerprint, over these folders. `.fingerprint` first:
    // stopped halfway, Cargo compiles again rather than trust what is left.
    let mut builds: HashMap<String, (bool, SystemTime, Vec<PathBuf>)> = HashMap::new();
    for folder in [".fingerprint", "deps", "examples", "build"] {
        for path in entries(&profile.join(folder)) {
            let Some((name, hash)) = crate_and_hash(&file_name(&path)) else {
                continue;
            };
            let b = builds
                .entry(hash)
                .or_insert((false, SystemTime::UNIX_EPOCH, vec![]));
            b.0 |= own.contains(&name);
            b.1 = b.1.max(written(&path));
            b.2.push(path);
        }
    }
    // Recent versions of Cargo: `build/<package>/<fingerprint>/`, each with all of a build.
    for package in entries(&profile.join("build")) {
        if crate_and_hash(&file_name(&package)).is_some() {
            continue;
        }
        let units: Vec<PathBuf> = entries(&package)
            .into_iter()
            .filter(|u| is_hash(&file_name(u)))
            .collect();
        // Its crates may not have the package's name. Every package's build script has the
        // same one, which says nothing.
        let ours = own.contains(&file_name(&package).replace('-', "_"))
            || units
                .iter()
                .flat_map(|u| entries(&u.join("out")))
                .filter_map(|f| crate_of(&file_name(&f)))
                .any(|name| name != "build_script_build" && own.contains(&name));
        for unit in units {
            let last = entries(&unit)
                .iter()
                .map(|p| written(p))
                .fold(written(&unit), SystemTime::max);
            let key = unit.display().to_string();
            builds.insert(key, (ours, last, vec![unit]));
        }
    }
    let old = builds
        .into_values()
        .filter(|(own, last, _)| *own && *last < cutoff)
        .flat_map(|(_, _, paths)| paths);
    let incremental = entries(&profile.join("incremental"))
        .into_iter()
        .filter(|d| written(d) < cutoff);
    for path in old.chain(incremental) {
        let done = if path.is_dir() && !path.is_symlink() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = done {
            eprintln!("orchestra: {} not cleaned ({e})", path.display());
        }
    }
}

/// `libmy_app-0123456789abcdef.rlib` → (`my_app`, `0123456789abcdef`). Folders carry the
/// package's name, with its dashes.
fn crate_and_hash(file: &str) -> Option<(String, String)> {
    let stem = file.split('.').next()?;
    let (name, hash) = stem.rsplit_once('-')?;
    if !is_hash(hash) {
        return None;
    }
    // Only a library's files (`.rlib`, `.rmeta`…) have the prefix.
    let name = match name.strip_prefix("lib") {
        Some(n) if file.contains('.') => n,
        _ => name,
    };
    Some((name.replace('-', "_"), hash.to_string()))
}

fn is_hash(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The crate a compiled file is of, its name with a fingerprint or (a program) without.
fn crate_of(file: &str) -> Option<String> {
    match crate_and_hash(file) {
        Some((name, _)) => Some(name),
        None => Some(file.split('.').next()?.replace('-', "_")),
    }
}

/// When a file was last written; for a folder, it or anything right inside. Unreadable: now,
/// so that it is kept.
fn written(path: &Path) -> SystemTime {
    let of = |p: &Path| {
        p.symlink_metadata()
            .and_then(|m| m.modified())
            .unwrap_or_else(|_| SystemTime::now())
    };
    let inside = if path.is_symlink() {
        vec![]
    } else {
        entries(path)
    };
    inside.iter().map(|p| of(p)).fold(of(path), SystemTime::max)
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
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

    #[test]
    fn a_build_is_known_by_its_file_names() {
        let of = |f: &str| crate_and_hash(f).map(|(n, _)| n);
        assert_eq!(of("my_app-0123456789abcdef").unwrap(), "my_app");
        assert_eq!(of("my-app-0123456789abcdef").unwrap(), "my_app");
        assert_eq!(of("libmy_app-0123456789abcdef.rlib").unwrap(), "my_app");
        assert_eq!(of("app-0123456789abcdef.1x2y.rcgu.o").unwrap(), "app");
        assert_eq!(of("libloading-0123456789abcdef").unwrap(), "libloading");
        assert_eq!(of("orchestra.d"), None);
        assert_eq!(of("orchestra-3hu348mxwc65d"), None);
    }

    /// With the real Cargo: the builds of a copy that is gone are deleted, those of the copy
    /// still there and the dependencies are not.
    #[cfg(unix)]
    #[test]
    fn a_gone_copy_s_builds_are_deleted_and_nothing_else() {
        let data = temp();
        let copies = data.join("worktrees");
        let (a, b) = (copies.join("a"), copies.join("b"));
        let build = |copy: &Path| {
            let o = std::process::Command::new(env!("CARGO"))
                .args(["build", "--offline", "--quiet"])
                .current_dir(copy)
                .envs(vars_in(
                    &data,
                    &data.join("agents").join(file_name(copy)),
                    "/code/app",
                    &copy.display().to_string(),
                ))
                .env_remove("CARGO_BUILD_TARGET")
                // The CI turns it off; `clean` knows a copy's own crates by it.
                .env("CARGO_INCREMENTAL", "1")
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        project(&a, "a");
        std::fs::write(a.join(".git"), "").unwrap();
        build(&a);
        let debug = target_dir(&data, "/code/app").join("debug");
        let files = |folder: &str| -> HashSet<PathBuf> {
            entries(&debug.join(folder)).into_iter().collect()
        };
        // Before and since Cargo keeps each build in a folder of its own.
        let folders = ["deps", ".fingerprint", "build/probe", "incremental"];
        let of_a = folders.map(files);
        assert!(!of_a[3].is_empty());
        assert!(!of_a[2].is_empty() || !(of_a[0].is_empty() || of_a[1].is_empty()));
        // A dependency, as old as the first copy.
        let dep = debug.join("deps/libserde-0123456789abcdef.rlib");
        std::fs::create_dir_all(debug.join("deps")).unwrap();
        std::fs::write(&dep, "").unwrap();

        std::thread::sleep(Duration::from_millis(50));
        project(&b, "b");
        std::fs::write(b.join(".git"), "").unwrap();
        build(&b);
        let both = folders.map(files);

        // Both copies there: nothing goes.
        clean(&data);
        assert_eq!(folders.map(files), both);

        std::fs::remove_dir_all(&a).unwrap();
        clean(&data);
        for ((left, both), a) in folders.map(files).iter().zip(&both).zip(&of_a) {
            assert_eq!(left, &both.difference(a).cloned().collect::<HashSet<_>>());
        }
        assert!(dep.exists());

        std::fs::remove_dir_all(&b).unwrap();
        clean(&data);
        assert_eq!(files("deps"), HashSet::from([dep]));
        assert!(files("build/probe").is_empty() && files("incremental").is_empty());
        let _ = std::fs::remove_dir_all(data);
    }

    /// The folders of recent versions of Cargo, whichever is installed: every build of the
    /// project's packages goes once old, a dependency's never, build script included.
    #[test]
    fn builds_in_folders_of_their_own_are_cleaned() {
        let data = temp();
        let debug = data.join("targets/app-0/debug");
        let unit = |package: &str, hash: &str, file: &str| {
            let dir = debug.join("build").join(package).join(hash);
            std::fs::create_dir_all(dir.join("out")).unwrap();
            std::fs::write(dir.join("out").join(file), "").unwrap();
            dir
        };
        for name in ["other_bin", "build_script_build"] {
            std::fs::create_dir_all(debug.join(format!("incremental/{name}-3hu348mxwc65d"))).unwrap();
        }
        std::fs::write(debug.join(".cargo-lock"), "").unwrap();
        // A package known by its program's name only.
        let ours = [
            unit("my-pkg", "0123456789abcde0", "other_bin"),
            unit("my-pkg", "0123456789abcde1", "build_script_build"),
        ];
        let deps = [
            unit("libc", "0123456789abcde2", "liblibc-0123456789abcde2.rlib"),
            unit("libc", "0123456789abcde3", "build_script_build"),
        ];
        std::thread::sleep(Duration::from_millis(50));
        // A copy made since: what is older goes. One of its builds stays.
        let copy = data.join("worktrees/b");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join(".git"), "").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let new = unit("my-pkg", "0123456789abcde4", "other_bin-0123456789abcde4");
        clean(&data);
        assert!(ours.iter().all(|u| !u.exists()));
        assert!(new.exists() && deps.iter().all(|u| u.exists()));
        let _ = std::fs::remove_dir_all(data);
    }

    /// A copy left there for long doesn't keep everything built since.
    #[test]
    fn an_old_copy_keeps_only_the_last_days() {
        let data = temp();
        let now = SystemTime::now();
        assert_eq!(cutoff(&data, now), now);
        let copy = data.join("worktrees/a");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join(".git"), "").unwrap();
        let made = copy.join(".git").metadata().unwrap().modified().unwrap();
        assert_eq!(cutoff(&data, now), made);
        let later = made + KEPT * 2;
        assert_eq!(cutoff(&data, later), later - KEPT);
        let _ = std::fs::remove_dir_all(data);
    }
}
