//! A large project is better reviewed module by module: here it is cut along its folders
//! into parts that each hold no more than `LARGE_PROJECT` lines.

use super::File;
use std::collections::BTreeMap;

/// Past this many lines of code, a review module by module is proposed. It is also the
/// most a module holds, unless a single file is longer.
pub const LARGE_PROJECT: usize = 15_000;

/// One module of the review: a folder, or the files lying directly in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Relative to the project's folder, with `/`; empty for the folder itself.
    pub folder: String,
    /// Without the subfolders, which make modules of their own.
    pub direct: bool,
    /// Which slice this is, from 1, and of how many, when those files are too many for one.
    pub slice: Option<(usize, usize)>,
    /// The paths of its files, in order.
    pub files: Vec<String>,
    pub lines: usize,
}

/// The modules of a project of more than `max` lines, the biggest first. None for a
/// smaller one, nor when it can't be cut in two.
pub fn cut(files: &[File], max: usize) -> Vec<Part> {
    let mut parts = Vec::new();
    if files.iter().map(|f| f.lines).sum::<usize>() > max {
        let mut all: Vec<(&str, &File)> = files.iter().map(|f| (f.path.as_str(), f)).collect();
        all.sort_by(|a, b| a.1.path.cmp(&b.1.path));
        split("", all, max, &mut parts);
    }
    if parts.len() < 2 {
        return Vec::new();
    }
    parts.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.files.cmp(&b.files)));
    parts
}

/// Cut the files of `folder`, each given with its path from there.
fn split(folder: &str, files: Vec<(&str, &File)>, max: usize, parts: &mut Vec<Part>) {
    let folders: Vec<&str> = files
        .iter()
        .filter_map(|(rest, _)| rest.split_once('/').map(|(first, _)| first))
        .collect();
    let mut below: BTreeMap<&str, Vec<(&str, &File)>> = BTreeMap::new();
    let mut direct: Vec<&File> = Vec::new();
    for (rest, file) in files {
        if let Some((first, rest)) = rest.split_once('/') {
            below.entry(first).or_default().push((rest, file));
            continue;
        }
        // `app.rs` goes with `app/`: together they are one module.
        let stem = rest.rsplit_once('.').map_or(rest, |(stem, _)| stem);
        if folders.contains(&stem) {
            below.entry(stem).or_default().push((rest, file));
        } else {
            direct.push(file);
        }
    }
    let has_folders = !below.is_empty();
    for (name, inside) in below {
        let path = if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        };
        if inside.iter().map(|(_, f)| f.lines).sum::<usize>() > max {
            split(&path, inside, max, parts);
        } else {
            let inside = inside.into_iter().map(|(_, f)| f).collect();
            parts.push(part(&path, false, inside));
        }
    }
    // The files directly here, in as many slices as it takes, in the order of their names.
    let mut slices: Vec<Vec<&File>> = Vec::new();
    let mut size = 0;
    for file in direct {
        match slices.last_mut() {
            Some(slice) if size + file.lines <= max => slice.push(file),
            _ => {
                slices.push(vec![file]);
                size = 0;
            }
        }
        size += file.lines;
    }
    let count = slices.len();
    for (n, slice) in slices.into_iter().enumerate() {
        let mut p = part(folder, has_folders, slice);
        p.slice = (count > 1).then_some((n + 1, count));
        parts.push(p);
    }
}

fn part(folder: &str, direct: bool, files: Vec<&File>) -> Part {
    let lines = files.iter().map(|f| f.lines).sum();
    let mut files: Vec<String> = files.into_iter().map(|f| f.path.clone()).collect();
    files.sort();
    Part {
        folder: folder.to_string(),
        direct,
        slice: None,
        files,
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, usize)]) -> Vec<File> {
        list.iter()
            .map(|&(path, lines)| File {
                path: path.to_string(),
                lines,
            })
            .collect()
    }

    /// `folder`, whether without its subfolders, its slice, its lines and its files.
    type Seen = (String, bool, Option<(usize, usize)>, usize, String);

    fn seen(parts: &[Part]) -> Vec<Seen> {
        parts
            .iter()
            .map(|p| {
                let files = p.files.join(" ");
                (p.folder.clone(), p.direct, p.slice, p.lines, files)
            })
            .collect()
    }

    fn of(
        folder: &str,
        direct: bool,
        slice: Option<(usize, usize)>,
        lines: usize,
        files: &str,
    ) -> Seen {
        (folder.into(), direct, slice, lines, files.into())
    }

    #[test]
    fn a_small_project_is_reviewed_whole() {
        let small = files(&[("a/x.rs", 60), ("b/y.rs", 40)]);
        assert!(cut(&small, 100).is_empty());
        assert!(cut(&[], 100).is_empty());
        // Too big, but a single file: there is nothing to cut.
        assert!(cut(&files(&[("src/all.rs", 500)]), 100).is_empty());
    }

    #[test]
    fn a_large_project_is_cut_along_its_folders() {
        let list = files(&[
            ("src/app.rs", 30),
            ("src/app/menu.rs", 40),
            ("src/main.rs", 20),
            ("src/store/disk.rs", 90),
            ("web/index.js", 80),
        ]);
        assert_eq!(
            seen(&cut(&list, 100)),
            [
                of("src/store", false, None, 90, "src/store/disk.rs"),
                of("web", false, None, 80, "web/index.js"),
                of("src/app", false, None, 70, "src/app.rs src/app/menu.rs"),
                of("src", true, None, 20, "src/main.rs"),
            ]
        );
    }

    /// A flat folder is sliced, and a file longer than a module stands alone.
    #[test]
    fn too_many_files_in_one_folder_are_sliced() {
        let list = files(&[("a.py", 60), ("b.py", 40), ("c.py", 150), ("d.py", 10)]);
        assert_eq!(
            seen(&cut(&list, 100)),
            [
                of("", false, Some((2, 3)), 150, "c.py"),
                of("", false, Some((1, 3)), 100, "a.py b.py"),
                of("", false, Some((3, 3)), 10, "d.py"),
            ]
        );
    }

    /// A module too big for one review is cut again; `app.rs` then lies directly in it.
    #[test]
    fn a_large_module_is_cut_again() {
        let list = files(&[
            ("src/app.rs", 30),
            ("src/app/menu/a.rs", 90),
            ("src/app/page.rs", 50),
        ]);
        assert_eq!(
            seen(&cut(&list, 100)),
            [
                of("src/app/menu", false, None, 90, "src/app/menu/a.rs"),
                of("src/app", true, None, 80, "src/app.rs src/app/page.rs"),
            ]
        );
    }
}
