//! Deleting a skill: its folders go to Orchestra's trash (`<data>/skills-trash/<id>/`), its
//! links are taken away, and both can come back as they were for 30 days (`trash.rs`).
//!
//! A skill of an AI's own folder may only be a link to a folder elsewhere: the link alone is
//! taken, never what it leads to. A project's skill that Git tracks is left alone: deleting it
//! would change the project for everyone. Nothing outside the skill folders the AIs read, or
//! Orchestra's own, is ever touched (`check`, `of_orchestra`).

use super::{Origin, ProjectFolder, Scope, link};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where the folders of the skills in the trash wait, each deletion in a folder of its own.
pub fn dir() -> PathBuf {
    // Tests never write in this computer's data.
    if cfg!(test) {
        return std::env::temp_dir().join(format!("orchestra-skill-bin-{}", std::process::id()));
    }
    crate::store::data_dir().join("skills-trash")
}

/// A folder, a file or a link of a skill, that may be deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    /// The folder of the project it is in; None: outside the projects.
    pub project: Option<PathBuf>,
}

/// What was taken for one `Item`, and how it comes back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub path: String,
    /// The folder of the project it was in; empty: outside the projects.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// It was a symbolic link: where it led, as written in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// It was a folder or a file: its name in the deletion's folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kept: String,
}

/// Why a skill's folder isn't deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a skill in one of the folders the AIs read.
    Outside,
    /// Shipped with an AI, or brought by the Claude account: it would come back.
    Provided,
    /// In a project, tracked by its Git repository.
    Tracked,
}

/// A skill folder of the AIs.
pub struct Root {
    dir: PathBuf,
    project: Option<PathBuf>,
}

/// The skill folders of the AIs, for all projects and in each of `projects`.
pub fn roots(
    home: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    projects: &[ProjectFolder],
) -> Vec<Root> {
    let folder = |scope: &Scope| match scope {
        Scope::Global => None,
        Scope::Project { id, .. } => {
            let p = projects.iter().find(|p| p.id == *id);
            p.map(|p| p.folder.clone())
        }
    };
    let all = super::roots(home, env, projects).into_iter();
    all.map(|(dir, scope, _)| Root {
        dir,
        project: folder(&scope),
    })
    .collect()
}

/// This computer's `roots`.
pub fn user_roots(projects: &[ProjectFolder]) -> Vec<Root> {
    dirs::home_dir()
        .map(|home| roots(&home, &|v| std::env::var(v).ok(), projects))
        .unwrap_or_default()
}

/// Whether the skill at `path`, read by an AI from one of `roots`, may be deleted. A skill
/// reached through a linked folder that leads out of them may not: it is elsewhere.
pub fn check(path: &Path, roots: &[Root]) -> Result<Item, Refused> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Refused::Outside);
    };
    let parent = fs::canonicalize(parent).map_err(|_| Refused::Outside)?;
    let path = parent.join(name);
    let root = roots.iter().find(|r| parent.starts_with(&r.dir));
    let root = root.ok_or(Refused::Outside)?;
    if super::origin(&root.dir, &path) != Origin::Installed {
        return Err(Refused::Provided);
    }
    if !path.join("SKILL.md").is_file() {
        return Err(Refused::Outside);
    }
    if root.project.is_some() && tracked(&parent, &name.to_string_lossy()) {
        return Err(Refused::Tracked);
    }
    Ok(Item {
        path,
        project: root.project.clone(),
    })
}

/// Whether Git tracks `name` in `parent`, or anything in it. In a repository Git can't read,
/// it may: yes.
fn tracked(parent: &Path, name: &str) -> bool {
    if !parent.ancestors().any(|d| d.join(".git").exists()) {
        return false;
    }
    let args = ["--literal-pathspecs", "ls-files", "--", name];
    super::github::git(parent, &args).map_or(true, |listed| !listed.trim().is_empty())
}

/// All there is of the skill of Orchestra in `dir` (a folder of `store`): its folder, its
/// origin file, and its links in the AIs' folders, for all projects (`user`) and in each of
/// `projects`.
pub fn of_orchestra(
    store: &Path,
    dir: &Path,
    user: &[link::Root],
    projects: &[PathBuf],
) -> Result<Vec<Item>, String> {
    let json = link::origin_file(store, dir)?;
    let mut items = vec![Item {
        path: dir.to_path_buf(),
        project: None,
    }];
    if json.is_file() {
        items.push(Item {
            path: json,
            project: None,
        });
    }
    let mut add = |roots: &[link::Root], project: Option<&PathBuf>| {
        for (root, spot) in link::spots(dir, roots) {
            // Two AIs' folders may be one, through a link.
            let real = fs::canonicalize(&root.dir).unwrap_or(root.dir);
            let path = real.join(dir.file_name().unwrap_or_default());
            if spot == link::Spot::On && !items.iter().any(|i| i.path == path) {
                items.push(Item {
                    path,
                    project: project.cloned(),
                });
            }
        }
    };
    add(user, None);
    for p in projects {
        add(&link::project_roots(p), Some(p));
    }
    Ok(items)
}

/// The folder of the deletion `id` in `bin`. The id is read from the workspace's file: only a
/// plain name, never a path.
fn folder(bin: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(crate::tr!("Plus dans la corbeille.", "No longer in the trash.").into());
    }
    Ok(bin.join(id))
}

fn said(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{} : {e}", path.display())
}

/// Takes `items` away, into the folder `id` of `bin`: all of them, or nothing when one can't
/// be. The links go first, so that no AI is left with a link to nothing.
pub fn take(bin: &Path, id: &str, items: &[Item]) -> Result<Vec<Place>, String> {
    let to = folder(bin, id)?;
    fs::create_dir_all(&to).map_err(|e| said(&to, e))?;
    let is_link = |i: &&Item| fs::symlink_metadata(&i.path).is_ok_and(|m| m.is_symlink());
    let (links, others): (Vec<&Item>, Vec<&Item>) = items.iter().partition(is_link);
    let mut done: Vec<Place> = Vec::new();
    for item in links.into_iter().chain(others) {
        match take_one(&to, item, done.len()) {
            Ok(place) => done.push(place),
            Err(e) => {
                let back = put_all(&to, &done);
                let _ = fs::remove_dir(&to);
                return Err(match back {
                    Ok(()) => e,
                    Err(also) => format!("{e} ; {also}"),
                });
            }
        }
    }
    Ok(done)
}

fn take_one(to: &Path, item: &Item, n: usize) -> Result<Place, String> {
    let text = |p: &Path| match p.to_str() {
        Some(s) => Ok(s.to_string()),
        None => Err(said(p, crate::tr!("nom illisible", "unreadable name"))),
    };
    let mut place = Place {
        path: text(&item.path)?,
        project: item.project.as_deref().map_or(Ok(String::new()), text)?,
        link: None,
        kept: String::new(),
    };
    let err = |e: io::Error| said(&item.path, e);
    if fs::symlink_metadata(&item.path).map_err(err)?.is_symlink() {
        place.link = Some(text(&fs::read_link(&item.path).map_err(err)?)?);
        link::remove_link(&item.path).map_err(err)?;
    } else {
        place.kept = n.to_string();
        move_to(&item.path, &to.join(&place.kept)).map_err(err)?;
    }
    Ok(place)
}

/// Puts back what `take` took, where it was: all of it, or nothing when something else is
/// there now, or when its project's folder is gone. The links of a project whose folder is
/// gone are let go.
pub fn put_back(bin: &Path, id: &str, places: &[Place]) -> Result<(), String> {
    let from = folder(bin, id)?;
    let mut todo = Vec::new();
    for p in places {
        let path = Path::new(&p.path);
        if !p.project.is_empty() && !Path::new(&p.project).is_dir() {
            if p.link.is_some() {
                continue;
            }
            return Err(crate::trf!(
                "Le dossier de son projet n'est plus là : {}",
                "Its project's folder is gone: {}",
                p.project
            ));
        }
        if fs::symlink_metadata(path).is_ok() {
            let same = |l: &String| fs::read_link(path).is_ok_and(|to| to == Path::new(l));
            if p.link.as_ref().is_some_and(same) {
                continue;
            }
            return Err(crate::trf!(
                "Il y a déjà quelque chose à sa place : {}. Déplace-le, puis recommence.",
                "Something is already in its place: {}. Move it, then try again.",
                p.path
            ));
        }
        if p.link.is_none() && fs::symlink_metadata(from.join(&p.kept)).is_err() {
            return Err(crate::tr!(
                "Ses fichiers ne sont plus dans la corbeille d'Orchestra.",
                "Its files are no longer in Orchestra's trash."
            )
            .into());
        }
        todo.push(p.clone());
    }
    put_all(&from, &todo)?;
    let _ = fs::remove_dir(&from);
    Ok(())
}

/// Puts `places` back from the folder `from`, the folders before the links that may lead to
/// them. What was put back is taken again when one can't be.
fn put_all(from: &Path, places: &[Place]) -> Result<(), String> {
    let (links, others): (Vec<&Place>, Vec<&Place>) = places.iter().partition(|p| p.link.is_some());
    let mut done: Vec<&Place> = Vec::new();
    for p in others.into_iter().chain(links) {
        let path = Path::new(&p.path);
        let parent = path.parent().unwrap_or(path);
        let put = fs::create_dir_all(parent).and_then(|()| match &p.link {
            Some(to) => link::symlink(Path::new(to), path),
            None => move_to(&from.join(&p.kept), path),
        });
        if let Err(e) = put {
            for p in done.into_iter().rev() {
                let path = Path::new(&p.path);
                let _ = match p.link {
                    Some(_) => link::remove_link(path),
                    None => move_to(path, &from.join(&p.kept)),
                };
            }
            return Err(said(path, e));
        }
        done.push(p);
    }
    Ok(())
}

/// Deletes for good what the deletion `id` kept in `bin`.
pub fn erase(bin: &Path, id: &str) -> Result<(), String> {
    let dir = folder(bin, id)?;
    match fs::remove_dir_all(&dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(said(&dir, e)),
        _ => Ok(()),
    }
}

/// Moves the folder or file `from` to `to`, on another disk too.
fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => copy_over(from, to),
        r => r,
    }
}

/// `move_to` by a copy: `from` is only deleted once its whole copy is in place, and comes back
/// if that fails.
fn copy_over(from: &Path, to: &Path) -> io::Result<()> {
    // Hidden: no AI reads them as skills.
    let hidden = format!(".orchestra-{}", crate::model::new_id());
    let (copy, aside) = (to.with_file_name(&hidden), from.with_file_name(&hidden));
    let made = copy_all(from, &copy).and_then(|()| fs::rename(from, &aside));
    let moved = made.and_then(|()| {
        fs::rename(&copy, to).inspect_err(|_| {
            let _ = fs::rename(&aside, from);
        })
    });
    if moved.is_err() {
        let _ = remove_any(&copy);
        return moved;
    }
    let _ = remove_any(&aside);
    Ok(())
}

fn remove_any(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Copies `from` with all it holds; a link in it is copied as a link.
fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.is_symlink() {
        return copy_link(from, to);
    }
    if !meta.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_all(&entry.path(), &to.join(entry.file_name()))?;
    }
    fs::set_permissions(to, meta.permissions())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(windows)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    let target = fs::read_link(from)?;
    if from.is_dir() {
        std::os::windows::fs::symlink_dir(target, to)
    } else {
        std::os::windows::fs::symlink_file(target, to)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A folder of its own, as it really is, deleted at the end.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            let name = format!("orchestra-bin-{}", uuid::Uuid::new_v4().simple());
            let d = std::env::temp_dir().join(name);
            fs::create_dir_all(&d).unwrap();
            Tmp(d.canonicalize().unwrap())
        }

        fn at(&self, rel: &str) -> PathBuf {
            self.0.join(rel)
        }

        fn skill(&self, rel: &str) -> PathBuf {
            let dir = self.at(rel);
            fs::create_dir_all(dir.join("scripts")).unwrap();
            fs::write(dir.join("SKILL.md"), "---\nname: pdf\n---\n").unwrap();
            fs::write(dir.join("scripts/run.sh"), "echo\n").unwrap();
            dir
        }

        fn project(&self) -> ProjectFolder {
            fs::create_dir_all(self.at("proj")).unwrap();
            ProjectFolder {
                id: "p".into(),
                title: "Site".into(),
                folder: self.at("proj"),
            }
        }

        fn roots(&self) -> Vec<Root> {
            roots(&self.0, &|_| None, &[self.project()])
        }

        fn git(&self, args: &[&str]) {
            crate::skills::github::git(&self.at("proj"), args).unwrap();
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn there(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    #[test]
    fn a_skill_of_an_ai_goes_and_comes_back_as_it_was() {
        let t = Tmp::new();
        let (bin, dir) = (t.at("bin"), t.skill(".claude/skills/pdf"));
        symlink("run.sh", dir.join("scripts/again.sh")).unwrap();
        let item = check(&dir, &t.roots()).unwrap();
        assert_eq!(item.project, None);
        let places = take(&bin, "a1", &[item]).unwrap();
        assert!(!there(&dir));
        assert!(bin.join("a1/0/scripts/run.sh").is_file());
        put_back(&bin, "a1", &places).unwrap();
        assert!(dir.join("SKILL.md").is_file());
        let link = fs::read_link(dir.join("scripts/again.sh")).unwrap();
        assert_eq!(link, Path::new("run.sh"));
        assert!(!there(&bin.join("a1")));
    }

    #[test]
    fn a_link_goes_alone_never_what_it_leads_to() {
        let t = Tmp::new();
        let (bin, target) = (t.at("bin"), t.skill("dev/pdf"));
        let link = t.at(".claude/skills/pdf");
        fs::create_dir_all(t.at(".claude/skills")).unwrap();
        symlink("../../dev/pdf", &link).unwrap();
        let item = check(&link, &t.roots()).unwrap();
        let places = take(&bin, "a1", &[item]).unwrap();
        assert!(!there(&link));
        assert!(target.join("scripts/run.sh").is_file());
        // For good: the target is still not touched.
        erase(&bin, "a1").unwrap();
        assert!(target.join("SKILL.md").is_file());
        put_back(&bin, "a1", &places).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("../../dev/pdf"));
    }

    /// The same skill in two AIs' folders, one a link to the other: both go, both come back.
    #[test]
    fn two_copies_one_a_link_to_the_other_come_back() {
        let t = Tmp::new();
        let (bin, real) = (t.at("bin"), t.skill(".agents/skills/pdf"));
        let link = t.at(".claude/skills/pdf");
        fs::create_dir_all(t.at(".claude/skills")).unwrap();
        symlink(&real, &link).unwrap();
        let roots = t.roots();
        let items = [&real, &link].map(|p| check(p, &roots).unwrap());
        let places = take(&bin, "a1", &items).unwrap();
        assert!(!there(&real) && !there(&link));
        put_back(&bin, "a1", &places).unwrap();
        assert!(link.join("SKILL.md").is_file());
        assert!(!fs::symlink_metadata(&real).unwrap().is_symlink());
    }

    #[test]
    fn a_projects_skill_tracked_by_git_is_left_alone() {
        let t = Tmp::new();
        let dir = t.skill("proj/.claude/skills/pdf");
        let roots = t.roots();
        assert_eq!(check(&dir, &roots).unwrap().project, Some(t.at("proj")));
        t.git(&["init", "-q"]);
        // In the repository, but not tracked.
        assert!(check(&dir, &roots).is_ok());
        t.git(&["add", ".claude/skills/pdf/SKILL.md"]);
        assert_eq!(check(&dir, &roots), Err(Refused::Tracked));
        assert!(dir.join("SKILL.md").is_file());
        // A name that Git would read as a pattern is only a name.
        let star = t.skill("proj/.claude/skills/p*");
        assert!(check(&star, &roots).is_ok());
    }

    #[test]
    fn what_the_ais_bring_and_what_is_elsewhere_are_refused() {
        let t = Tmp::new();
        let shipped = t.skill(".codex/skills/.system/imagegen");
        let synced = t.skill(".claude/skills/synced/abc/docx");
        let elsewhere = t.skill("dev/pdf");
        let roots = t.roots();
        let refused = |p: &Path| check(p, &roots).unwrap_err();
        assert_eq!(refused(&shipped), Refused::Provided);
        assert_eq!(refused(&synced), Refused::Provided);
        assert_eq!(refused(&elsewhere), Refused::Outside);
        // Through « .. », through a linked folder, a skill folder itself, not a skill.
        let up = t.at(".claude/skills/../../dev/pdf");
        assert_eq!(refused(&up), Refused::Outside);
        symlink(t.at("dev"), t.at(".claude/skills/group")).unwrap();
        let through = t.at(".claude/skills/group/pdf");
        assert_eq!(refused(&through), Refused::Outside);
        assert_eq!(refused(&t.at(".claude/skills")), Refused::Outside);
        fs::create_dir_all(t.at(".claude/skills/notes")).unwrap();
        assert_eq!(refused(&t.at(".claude/skills/notes")), Refused::Outside);
        assert_eq!(refused(Path::new("/")), Refused::Outside);
    }

    /// Orchestra's own: its folder, its origin file and its links, in the projects too.
    #[test]
    fn a_skill_of_orchestra_comes_back_with_where_it_was_on() {
        let t = Tmp::new();
        let (bin, store) = (t.at("bin"), t.at("store"));
        let dir = t.skill("store/pdf");
        fs::write(store.join("pdf.json"), "{}").unwrap();
        let report = crate::skills::scan::scan(&dir);
        let user = link::roots(&t.0, &|_| None);
        let project = t.project().folder;
        link::switch_on(&dir, Some(&report), false, &user[..1]).unwrap();
        link::switch_on_in_project(&dir, Some(&report), false, &project).unwrap();
        // The person's own, of the same name, isn't Orchestra's to take.
        let own = t.skill(".copilot/skills/pdf");
        let projects = [project.clone()];
        let items = of_orchestra(&store, &dir, &user, &projects).unwrap();
        assert_eq!(items.len(), 2 + 1 + 3);
        let places = take(&bin, "a1", &items).unwrap();
        assert!(!there(&dir) && !there(&store.join("pdf.json")));
        assert!(!link::is_on(&dir, &user));
        assert!(own.join("SKILL.md").is_file());
        put_back(&bin, "a1", &places).unwrap();
        assert!(store.join("pdf.json").is_file());
        assert_eq!(of_orchestra(&store, &dir, &user, &projects).unwrap(), items);
        // Only a skill of the store.
        assert!(of_orchestra(&store, &store, &user, &projects).is_err());
        assert!(of_orchestra(&store, &own, &user, &projects).is_err());

        // Its project gone meanwhile: it comes back without its links there.
        let places = take(&bin, "a2", &items).unwrap();
        fs::remove_dir_all(&project).unwrap();
        put_back(&bin, "a2", &places).unwrap();
        assert!(link::is_on(&dir, &user) && !project.exists());
    }

    #[test]
    fn nothing_moves_when_one_place_cant_be_put_back_or_taken() {
        let t = Tmp::new();
        let bin = t.at("bin");
        let (a, b) = (
            t.skill(".claude/skills/pdf"),
            t.skill(".copilot/skills/pdf"),
        );
        let roots = t.roots();
        let items = [&a, &b].map(|p| check(p, &roots).unwrap());
        // One is gone since: the other stays.
        let gone = Item {
            path: t.at(".claude/skills/gone"),
            project: None,
        };
        assert!(take(&bin, "a1", &[items[0].clone(), gone]).is_err());
        assert!(a.join("scripts/run.sh").is_file());
        // Another skill came in one of the places.
        let places = take(&bin, "a2", &items).unwrap();
        fs::create_dir_all(&b).unwrap();
        assert!(put_back(&bin, "a2", &places).is_err());
        assert!(!there(&a) && bin.join("a2/0").is_dir());
        fs::remove_dir(&b).unwrap();
        put_back(&bin, "a2", &places).unwrap();
        assert!(a.is_dir() && b.join("SKILL.md").is_file());
        // Its files are gone.
        let places = take(&bin, "a3", &items).unwrap();
        erase(&bin, "a3").unwrap();
        assert!(put_back(&bin, "a3", &places).is_err());
        assert!(!there(&a));
    }

    #[test]
    fn a_deletion_is_only_ever_a_folder_of_the_trash() {
        let t = Tmp::new();
        let keep = t.skill("dev/pdf");
        for id in ["", ".", "..", "../dev", "/tmp"] {
            assert!(erase(&t.at("bin"), id).is_err(), "{id}");
        }
        assert!(keep.join("SKILL.md").is_file());
        assert!(erase(&t.at("bin"), "never").is_ok());
    }

    #[test]
    fn on_another_disk_it_is_copied_whole_before_it_goes() {
        let t = Tmp::new();
        let dir = t.skill("one/pdf");
        symlink("run.sh", dir.join("scripts/again.sh")).unwrap();
        fs::create_dir_all(t.at("two")).unwrap();
        copy_over(&dir, &t.at("two/0")).unwrap();
        assert!(!there(&dir) && t.at("two/0/scripts/run.sh").is_file());
        let again = t.at("two/0/scripts/again.sh");
        assert!(fs::symlink_metadata(again).unwrap().is_symlink());
        // It can't be put there: the original stays, and no copy is left.
        assert!(copy_over(&t.at("two/0"), &t.at("none/0")).is_err());
        assert!(t.at("two/0/SKILL.md").is_file());
        assert_eq!(fs::read_dir(t.at("two")).unwrap().count(), 1);
        assert_eq!(fs::read_dir(t.at("one")).unwrap().count(), 0);
    }
}
