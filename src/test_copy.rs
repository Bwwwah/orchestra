//! The data a test version of Orchestra works on: the « ▶ TEST » button of the project card
//! starts Orchestra's own code with `ORCHESTRA_DIR` pointing to a copy of « Mon espace »,
//! made afresh at each launch, so the version being tried never reads or writes the real
//! pages. A marker left in the copy's folder makes that version say so in its window.

use std::fs;
use std::path::{Path, PathBuf};

/// Whether `root` holds Orchestra's own code (the Cargo package named `orchestra`): only
/// then does the test get a copy of the data. Any other project starts as it is.
pub fn is_orchestra(root: &Path) -> bool {
    let Ok(text) = fs::read_to_string(root.join("Cargo.toml")) else {
        return false;
    };
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            let value = value.split('#').next().unwrap_or("").trim();
            return value.trim_matches(['"', '\'']) == "orchestra";
        }
    }
    false
}

/// The file `prepare` leaves in the copy's folder: a version started on that folder shows
/// in its window that it works on a copy (`current`).
pub const MARKER: &str = "copie-de-test.json";

/// What the marker says: the data folder copied and the branch being tried.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Marker {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub branch: String,
}

/// The marker of data folder `dir`, when it's a test copy made by `prepare`. A marker that
/// can't be read still says it's a copy, with nothing more.
pub fn marker_in(dir: &Path) -> Option<Marker> {
    let bytes = fs::read(dir.join(MARKER)).ok()?;
    Some(serde_json::from_slice(&bytes).unwrap_or_default())
}

/// Whether this Orchestra works on a test copy: the marker of its data folder, read once
/// (a program keeps the same folder from start to end).
pub fn current() -> Option<Marker> {
    static CURRENT: std::sync::OnceLock<Option<Marker>> = std::sync::OnceLock::new();
    CURRENT
        .get_or_init(|| marker_in(&crate::store::data_dir()))
        .clone()
}

/// Where the copy goes: next to the data folder, under its name followed by `-test`
/// (`…/orchestra-test` for the usual one). A test version that starts another test thus
/// gets `…/orchestra-test-test`, never its own folder.
pub fn copy_dir_for(data: &Path) -> PathBuf {
    match (data.parent(), data.file_name().and_then(|n| n.to_str())) {
        (Some(parent), Some(name)) if !name.is_empty() => parent.join(format!("{name}-test")),
        _ => std::env::temp_dir().join("orchestra-test"),
    }
}

/// Copy « Mon espace » from data folder `data` into `dest` (made if needed) and return
/// `dest`. Only workspace.json is copied: the team spaces would sync with their server, and
/// the keys, backups and history aren't needed to try a version. In the copy, nothing acts
/// outside it at start: no AI is plugged into the test version (`no_auto_mcp`), no
/// terminal of the real app is reopened, live sharing and the team server stay off. The
/// rest of the file is kept as it is, fields the running version doesn't know included. A
/// file that isn't JSON is copied unchanged (the test version handles it as it would), and
/// with no file at all the test version starts as on a first launch.
pub fn prepare(data: &Path, dest: &Path, branch: &str) -> Result<PathBuf, String> {
    let src = data.join("workspace.json");
    if src == dest.join("workspace.json") {
        return Err(crate::tr!(
            "La copie de test serait le dossier des données lui-même",
            "The test copy would be the data folder itself"
        )
        .into());
    }
    create_private_dir(dest).map_err(|e| e.to_string())?;
    // Written first: whatever follows, the version started on this folder knows it's a copy.
    let marker = Marker {
        source: data.to_string_lossy().into_owned(),
        branch: branch.to_string(),
    };
    let text = serde_json::to_vec_pretty(&marker).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&dest.join(MARKER), &text).map_err(|e| e.to_string())?;
    let to = dest.join("workspace.json");
    let bytes = match fs::read(&src) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Nothing to copy: the copy of an earlier test mustn't stand in for it.
            match fs::remove_file(&to) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
            return Ok(dest.to_path_buf());
        }
        Err(e) => return Err(e.to_string()),
    };
    let bytes = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(mut ws) => {
            quiet(&mut ws);
            serde_json::to_vec_pretty(&ws).unwrap_or(bytes)
        }
        Err(_) => bytes,
    };
    crate::store::write_atomic(&to, &bytes).map_err(|e| e.to_string())?;
    Ok(dest.to_path_buf())
}

/// What the test version must not do at start, switched off in the copied workspace.
fn quiet(ws: &mut serde_json::Value) {
    let Some(ws) = ws.as_object_mut() else {
        return;
    };
    let settings = ws
        .entry("settings")
        .or_insert_with(|| serde_json::json!({}));
    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    settings.insert("no_auto_mcp".into(), true.into());
    settings.remove("open_terms");
    if let Some(collab) = settings.get_mut("collab").and_then(|c| c.as_object_mut()) {
        collab.insert("live_on".into(), false.into());
        collab.insert("server_on".into(), false.into());
    }
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "orchestra-test-copy-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn orchestra_is_known_by_its_package_name() {
        let d = temp();
        assert!(!is_orchestra(&d));
        fs::write(
            d.join("Cargo.toml"),
            "[package]\nname = \"orchestra\" # the app\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        assert!(is_orchestra(&d));
        fs::write(
            d.join("Cargo.toml"),
            "[package]\nname = \"orchestra-cli\"\n\n[dependencies]\nname = \"orchestra\"\n",
        )
        .unwrap();
        assert!(!is_orchestra(&d));
        fs::write(d.join("Cargo.toml"), "[workspace]\nmembers = [\"a\"]\n").unwrap();
        assert!(!is_orchestra(&d));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_copy_sits_next_to_the_data_folder() {
        assert_eq!(
            copy_dir_for(Path::new("/x/orchestra")),
            PathBuf::from("/x/orchestra-test")
        );
        assert_eq!(
            copy_dir_for(Path::new("/x/orchestra-test")),
            PathBuf::from("/x/orchestra-test-test")
        );
    }

    #[test]
    fn the_copy_keeps_the_pages_and_starts_nothing() {
        let d = temp();
        let data = d.join("orchestra");
        fs::create_dir_all(&data).unwrap();
        let original = serde_json::json!({
            "pages": [{"id": "p1", "title": "Ma page"}],
            "future_field": {"kept": true},
            "settings": {
                "dark": true,
                "no_auto_mcp": false,
                "open_terms": [{"title": "Claude", "cwd": "/x", "cmd": "claude"}],
                "collab": {"connector": "live", "live_on": true, "server_on": true, "live_port": 4000}
            }
        });
        let text = serde_json::to_string(&original).unwrap();
        fs::write(data.join("workspace.json"), &text).unwrap();
        let dest = copy_dir_for(&data);
        assert_eq!(prepare(&data, &dest, "dev").unwrap(), dest);
        let copy: serde_json::Value =
            serde_json::from_slice(&fs::read(dest.join("workspace.json")).unwrap()).unwrap();
        assert_eq!(copy["pages"], original["pages"]);
        assert_eq!(copy["future_field"], original["future_field"]);
        assert_eq!(copy["settings"]["dark"], true);
        assert_eq!(copy["settings"]["no_auto_mcp"], true);
        assert!(copy["settings"].get("open_terms").is_none());
        assert_eq!(copy["settings"]["collab"]["live_on"], false);
        assert_eq!(copy["settings"]["collab"]["server_on"], false);
        assert_eq!(copy["settings"]["collab"]["live_port"], 4000);
        // The real data is untouched.
        assert_eq!(fs::read_to_string(data.join("workspace.json")).unwrap(), text);
        // The copy reads as a workspace.
        let ws = crate::store::load_path(&dest.join("workspace.json"));
        assert!(ws.settings.no_auto_mcp);
        assert!(ws.settings.open_terms.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&dest), 0o700);
            assert_eq!(mode(&dest.join("workspace.json")), 0o600);
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn each_launch_makes_a_fresh_copy() {
        let d = temp();
        let data = d.join("orchestra");
        fs::create_dir_all(&data).unwrap();
        let dest = copy_dir_for(&data);
        fs::write(data.join("workspace.json"), r#"{"pages":[{"id":"a"}]}"#).unwrap();
        prepare(&data, &dest, "main").unwrap();
        // Changed in the test version, then the real data moves on.
        fs::write(dest.join("workspace.json"), r#"{"pages":[{"id":"test"}]}"#).unwrap();
        fs::write(data.join("workspace.json"), r#"{"pages":[{"id":"b"}]}"#).unwrap();
        prepare(&data, &dest, "main").unwrap();
        let copy: serde_json::Value =
            serde_json::from_slice(&fs::read(dest.join("workspace.json")).unwrap()).unwrap();
        assert_eq!(copy["pages"][0]["id"], "b");
        // An unreadable file is copied as it is; no file at all leaves no copy behind.
        fs::write(data.join("workspace.json"), "{ pas du json").unwrap();
        prepare(&data, &dest, "main").unwrap();
        assert_eq!(
            fs::read_to_string(dest.join("workspace.json")).unwrap(),
            "{ pas du json"
        );
        fs::remove_file(data.join("workspace.json")).unwrap();
        prepare(&data, &dest, "main").unwrap();
        assert!(!dest.join("workspace.json").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_data_folder_is_never_its_own_copy() {
        let d = temp();
        assert!(prepare(&d, &d, "main").is_err());
        assert!(marker_in(&d).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_copy_says_it_is_one() {
        let d = temp();
        let data = d.join("orchestra");
        fs::create_dir_all(&data).unwrap();
        // The real data folder isn't a copy.
        assert!(marker_in(&data).is_none());
        let dest = copy_dir_for(&data);
        prepare(&data, &dest, "orchestra/essai").unwrap();
        assert_eq!(
            marker_in(&dest),
            Some(Marker {
                source: data.to_string_lossy().into_owned(),
                branch: "orchestra/essai".into(),
            })
        );
        assert!(marker_in(&data).is_none());
        // Even with nothing to copy, and with a marker it can't read.
        fs::write(dest.join(MARKER), "abîmé").unwrap();
        assert_eq!(marker_in(&dest), Some(Marker::default()));
        prepare(&data, &dest, "main").unwrap();
        assert!(!dest.join("workspace.json").exists());
        assert_eq!(marker_in(&dest).unwrap().branch, "main");
        let _ = fs::remove_dir_all(&d);
    }
}
