//! Adding a skill from a folder of this computer.
//!
//! The folder is a skill's (it holds `SKILL.md`) or holds skills a few levels down, like a
//! repository fetched from GitHub. Each skill is copied into Orchestra's data folder, the
//! same way (`github::install`: no `.git`, no symbolic link, size limits), and the folder it
//! came from is written down in `<data>/skills/<name>.json`. It is a copy: what changes in
//! the folder afterwards reaches Orchestra only when the person adds it again, so what is
//! checked and switched on is what was copied.

use super::github::{self, Fetched, Pending};
use std::fs;
use std::path::Path;

/// Copies the skills in `dir` into `store` at once (`preview_folder`, then installed).
#[cfg(test)]
pub fn add_folder(dir: &Path, store: &Path) -> Result<Vec<super::github::Added>, String> {
    preview_folder(dir, store)?.install()
}

/// Stages the skills in `dir`, to be shown before they are installed into `store`. Adding
/// again a skill from the same folder replaces it; another skill of the same name stops
/// everything, and nothing is written.
pub fn preview_folder(dir: &Path, store: &Path) -> Result<Pending, String> {
    let shown = dir.display().to_string();
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(crate::trf!(
            "« {shown} » n'est pas un dossier",
            "« {shown} » is not a folder"
        ));
    }
    let base = dir.canonicalize().map_err(|e| format!("{shown} : {e}"))?;
    fs::create_dir_all(store).map_err(|e| e.to_string())?;
    let store = store.canonicalize().map_err(|e| e.to_string())?;
    if base.starts_with(&store) {
        return Err(crate::tr!(
            "ce dossier est déjà celui des skills d'Orchestra",
            "this folder is already Orchestra's skills folder"
        )
        .to_string());
    }
    let now = github::now_secs();
    github::stage_into(&store, |work| {
        github::stage(&base, &shown, &store, work, None, |skill| Fetched {
            name: String::new(),
            repo: String::new(),
            path: String::new(),
            commit: String::new(),
            reference: String::new(),
            added_at: now,
            folder: skill.display().to_string(),
            scan: None,
            autonomous: None,
            facts: Default::default(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "orchestra-skillloc-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    fn write_skill(dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Le skill {name}\n---\n# {name}\n"),
        )
        .unwrap();
    }

    /// A skill's folder, then a folder of skills: copied without links, the folder each
    /// came from noted; adding again replaces, a homonym from elsewhere is refused.
    #[test]
    fn skills_are_copied_from_a_folder() {
        let src = tmp("src");
        let store = tmp("store");
        write_skill(&src.join("pdf"), "pdf");
        fs::create_dir_all(src.join("pdf/scripts")).unwrap();
        fs::write(src.join("pdf/scripts/run.sh"), "echo v1\n").unwrap();
        fs::create_dir_all(src.join("pdf/.git")).unwrap();
        fs::write(src.join("pdf/.git/HEAD"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", src.join("pdf/hosts")).unwrap();
        write_skill(&src.join("group/notes"), "notes");

        // One skill's folder.
        let got = add_folder(&src.join("pdf"), &store).unwrap();
        assert_eq!(got.len(), 1);
        let f = &got[0].fetched;
        assert_eq!(f.name, "pdf");
        assert!(f.is_local() && f.repo.is_empty() && f.commit.is_empty());
        assert_eq!(f.folder, src.join("pdf").display().to_string());
        assert_eq!(f.url(), f.folder);
        assert_eq!(got[0].description, "Le skill pdf");
        assert_eq!(
            fs::read_to_string(store.join("pdf/scripts/run.sh")).unwrap(),
            "echo v1\n"
        );
        assert!(fs::symlink_metadata(store.join("pdf/hosts")).is_err());
        assert!(!store.join("pdf/.git").exists());

        // A copy: the folder changes, Orchestra's skill doesn't until added again.
        fs::write(src.join("pdf/scripts/run.sh"), "echo v2\n").unwrap();
        assert_eq!(
            fs::read_to_string(store.join("pdf/scripts/run.sh")).unwrap(),
            "echo v1\n"
        );

        // The folder above: both skills, the first one replaced by its new content.
        let got = add_folder(&src, &store).unwrap();
        let names: Vec<_> = got.iter().map(|a| a.fetched.name.as_str()).collect();
        assert_eq!(names, ["notes", "pdf"]);
        assert_eq!(
            fs::read_to_string(store.join("pdf/scripts/run.sh")).unwrap(),
            "echo v2\n"
        );
        let listed = github::added(&store);
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|a| a.fetched.is_local()));

        // Another « pdf », from another folder: refused, the first one kept.
        let other = tmp("other");
        write_skill(&other.join("pdf"), "pdf");
        let err = add_folder(&other.join("pdf"), &store).unwrap_err();
        assert!(err.contains("pdf"), "{err}");
        assert_eq!(
            github::added(&store)[1].fetched.folder,
            src.join("pdf").display().to_string()
        );

        // No skill, not a folder, Orchestra's own folder.
        assert!(add_folder(&src.join("pdf/scripts"), &store).is_err());
        assert!(add_folder(&src.join("nothing"), &store).is_err());
        assert!(add_folder(Path::new("relative/pdf"), &store).is_err());
        assert!(add_folder(&store, &store).is_err());
        assert!(add_folder(&store.join("pdf"), &store).is_err());

        // No work folder left behind.
        assert!(
            fs::read_dir(&store)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().starts_with(".work-"))
        );

        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&other);
        let _ = fs::remove_dir_all(&store);
    }

    /// A folder chosen above Orchestra's data folder doesn't copy Orchestra's skills again.
    #[test]
    fn the_store_inside_the_folder_is_skipped() {
        let root = tmp("root");
        let store = root.join("data/skills");
        write_skill(&root.join("mine"), "mine");
        write_skill(&store.join("kept"), "kept");
        let got = add_folder(&root, &store).unwrap();
        let names: Vec<_> = got.iter().map(|a| a.fetched.name.as_str()).collect();
        assert_eq!(names, ["mine"]);
        let _ = fs::remove_dir_all(&root);
    }
}
