//! A working copy of an existing document, made by Orchestra itself (MCP tool
//! `copy_document`) so that an autonomous session changes the copy with the Crafting Apps and
//! leaves the original as it was. It matters most for a project without git, worked on right
//! in its folder. Orchestra copies rather than the AI: a prudent session refuses `cp`, and a
//! copy made here never overwrites a file.

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// The largest document copied.
const MAX_BYTES: u64 = 500 * 1024 * 1024;

/// How many copies of one document may sit side by side.
const MAX_COPIES: u32 = 99;

/// Only an autonomous session gets the tool: Orchestra names its AI in `ORCHESTRA_HOLDER`.
/// The read-only requests allowed Orchestra's tools (`sync`) must not write files with it.
pub fn offered(holder: Option<&str>) -> bool {
    holder.is_some_and(|h| !h.trim().is_empty())
}

/// Copy the document at `path` (relative to `root`, or absolute) beside itself, as
/// « name (copie IA).ext », then « (copie IA 2) »…, and give the copy's path. `root` is the
/// session's folder: nothing outside it is read or written (links are resolved first), nor
/// any hidden file or folder in it (`.git`, `.env`: a copy would escape what ignores them).
pub fn copy_document(root: &Path, path: &str) -> Result<PathBuf, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("missing argument: path".into());
    }
    let root = std::fs::canonicalize(root).map_err(|e| format!("session folder: {e}"))?;
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
    if root.parent().is_none() || home.as_deref() == Some(root.as_path()) {
        return Err(crate::tr!(
            "le dossier de la session est trop large (disque ou dossier personnel entier)",
            "the session's folder is too wide (whole disk or whole home folder)"
        )
        .into());
    }
    let src = std::fs::canonicalize(root.join(path))
        .map_err(|_| crate::trf!("aucun document « {path} »", "no document « {path} »"))?;
    let Ok(inside) = src.strip_prefix(&root) else {
        return Err(crate::trf!(
            "« {path} » est hors du dossier de la session",
            "« {path} » is outside the session's folder"
        ));
    };
    let hidden = inside
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.')));
    if hidden {
        return Err(crate::trf!(
            "« {path} » est un fichier caché : il n'est pas copié",
            "« {path} » is a hidden file: it is not copied"
        ));
    }
    let meta = std::fs::metadata(&src).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(crate::trf!(
            "« {path} » n'est pas un fichier",
            "« {path} » is not a file"
        ));
    }
    if meta.len() > MAX_BYTES {
        return Err(crate::trf!(
            "« {path} » dépasse {} Mo",
            "« {path} » is over {} MB",
            MAX_BYTES / (1024 * 1024)
        ));
    }
    let mut from = std::fs::File::open(&src).map_err(|e| e.to_string())?;
    for n in 1..=MAX_COPIES {
        let dest = src.with_file_name(copy_name(&src, n));
        // `create_new`: a name already taken (even by a link) is passed over, never written.
        let mut to = match std::fs::File::create_new(&dest) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        if let Err(e) = std::io::copy(&mut from, &mut to) {
            let _ = std::fs::remove_file(&dest);
            return Err(e.to_string());
        }
        return Ok(dest);
    }
    Err(crate::trf!(
        "trop de copies de « {path} » déjà présentes",
        "too many copies of « {path} » already there"
    ))
}

/// The name of the `n`th copy of `src`, its extension kept so the apps still open it.
fn copy_name(src: &Path, n: u32) -> String {
    let part = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().into_owned());
    let stem = part(src.file_stem()).unwrap_or_default();
    let mark = crate::tr!("copie IA", "AI copy");
    let number = if n > 1 {
        format!(" {n}")
    } else {
        String::new()
    };
    match part(src.extension()) {
        Some(ext) => format!("{stem} ({mark}{number}).{ext}"),
        None => format!("{stem} ({mark}{number})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session folder of its own, with one document, removed at the end of the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let d = std::env::temp_dir()
                .join(format!("orchestra-doc-copy-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("session/dossier")).unwrap();
            std::fs::write(d.join("session/dossier/lettre.docx"), "original").unwrap();
            Folder(d)
        }
        fn root(&self) -> PathBuf {
            self.0.join("session")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_copy_sits_beside_the_original_and_overwrites_nothing() {
        let f = Folder::new("beside");
        let first = copy_document(&f.root(), "dossier/lettre.docx").unwrap();
        assert_eq!(
            first.file_name().unwrap().to_string_lossy(),
            copy_name(Path::new("lettre.docx"), 1)
        );
        assert_eq!(first.extension().unwrap(), "docx");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "original");
        // The AI changes its copy; asking again gives another one and leaves it alone.
        std::fs::write(&first, "changed").unwrap();
        let second = copy_document(&f.root(), "dossier/lettre.docx").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "changed");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "original");
        let original = f.root().join("dossier/lettre.docx");
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "original");
        // The full path is taken too.
        assert!(copy_document(&f.root(), &original.to_string_lossy()).is_ok());
    }

    #[test]
    fn nothing_outside_the_folder_nor_hidden_is_copied() {
        let f = Folder::new("outside");
        std::fs::write(f.0.join("secret.docx"), "x").unwrap();
        std::fs::write(f.root().join(".env"), "KEY=1").unwrap();
        std::fs::create_dir_all(f.root().join(".git")).unwrap();
        std::fs::write(f.root().join(".git/config"), "x").unwrap();
        let outside = f.0.join("secret.docx").display().to_string();
        for p in [
            "../secret.docx",
            &outside,
            ".env",
            ".git/config",
            "dossier",
            "absent.docx",
            " ",
        ] {
            assert!(copy_document(&f.root(), p).is_err(), "{p}");
        }
        let home = dirs::home_dir().unwrap();
        assert!(copy_document(&home, "x").is_err());
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 2);
        assert_eq!(std::fs::read_dir(f.root()).unwrap().count(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_before_the_folder_is_checked() {
        let f = Folder::new("links");
        std::fs::write(f.0.join("secret.docx"), "x").unwrap();
        std::os::unix::fs::symlink(f.0.join("secret.docx"), f.root().join("lien.docx")).unwrap();
        assert!(copy_document(&f.root(), "lien.docx").is_err());
        // A link waiting where the copy would go is passed over, not written through.
        let waiting = f
            .root()
            .join("dossier")
            .join(copy_name(Path::new("lettre.docx"), 1));
        std::os::unix::fs::symlink(f.0.join("ailleurs.docx"), &waiting).unwrap();
        let copy = copy_document(&f.root(), "dossier/lettre.docx").unwrap();
        assert_eq!(
            copy.file_name().unwrap().to_string_lossy(),
            copy_name(Path::new("lettre.docx"), 2)
        );
        assert!(!f.0.join("ailleurs.docx").exists());
    }

    #[test]
    fn the_tool_is_only_offered_to_autonomous_sessions() {
        assert!(offered(Some("claude-code")));
        assert!(!offered(None));
        assert!(!offered(Some("  ")));
    }
}
