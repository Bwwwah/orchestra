//! The calibration exercises: six short coding tasks of growing difficulty, each checked by
//! tests, to give every AI and model plugged in here and measure what it does (the « Calibrer
//! mes IA » button). They are in Python with its standard library only (`unittest`): the
//! language most computers can already run, with nothing to install or download.
//!
//! Orchestra writes them into a git repository of their own, away from the person's projects
//! (`create`), and checks an exercise itself (`check`) after putting its own copy of the tests
//! back: an AI that changes the tests gains nothing. The files are in `assets/calibration/`,
//! built into the program; a solution of each, used by the tests only, is in
//! `assets/calibration/solutions/`.
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::catalog::Tier;

/// The version of the set of exercises: a measure taken on another set doesn't compare.
pub const VERSION: u32 = 1;

/// The most the tests of one exercise may take: a solution caught in an endless loop fails.
pub const LIMIT: Duration = Duration::from_secs(120);

/// What is kept of the tests' output: its end.
const TAIL_BYTES: usize = 4000;

/// One exercise.
#[derive(Debug)]
pub struct Exercise {
    /// Its folder under `tasks/`: « 1-word-count ».
    pub id: &'static str,
    fr: &'static str,
    en: &'static str,
    /// How hard it is, as the steps of a project are estimated.
    pub tier: Tier,
    /// Its files and their content: the statement (TASK.md), the code, the tests.
    files: &'static [(&'static str, &'static str)],
    /// Which of them holds the tests.
    test: &'static str,
}

/// (name, content) of a file of `assets/calibration/`.
macro_rules! asset {
    ($id:literal, $name:literal) => {
        (
            $name,
            include_str!(concat!("../../assets/calibration/", $id, "/", $name)),
        )
    };
}

/// The exercises, from the easiest.
pub const EXERCISES: [Exercise; 6] = [
    Exercise {
        id: "1-word-count",
        fr: "Corriger un compteur de mots",
        en: "Fix a word counter",
        tier: Tier::Light,
        files: &[
            asset!("1-word-count", "TASK.md"),
            asset!("1-word-count", "word_count.py"),
            asset!("1-word-count", "test_word_count.py"),
        ],
        test: "test_word_count.py",
    },
    Exercise {
        id: "2-duration",
        fr: "Lire une durée",
        en: "Read a duration",
        tier: Tier::Light,
        files: &[
            asset!("2-duration", "TASK.md"),
            asset!("2-duration", "duration.py"),
            asset!("2-duration", "test_duration.py"),
        ],
        test: "test_duration.py",
    },
    Exercise {
        id: "3-monthly-totals",
        fr: "Totaliser des dépenses par mois",
        en: "Total spending by month",
        tier: Tier::Mid,
        files: &[
            asset!("3-monthly-totals", "TASK.md"),
            asset!("3-monthly-totals", "totals.py"),
            asset!("3-monthly-totals", "test_totals.py"),
        ],
        test: "test_totals.py",
    },
    Exercise {
        id: "4-inventory",
        fr: "Compléter un inventaire sur deux fichiers",
        en: "Extend an inventory across two files",
        tier: Tier::Mid,
        files: &[
            asset!("4-inventory", "TASK.md"),
            asset!("4-inventory", "inventory.py"),
            asset!("4-inventory", "report.py"),
            asset!("4-inventory", "test_inventory.py"),
        ],
        test: "test_inventory.py",
    },
    Exercise {
        id: "5-task-order",
        fr: "Ordonner des tâches et trouver les cycles",
        en: "Order tasks and find cycles",
        tier: Tier::High,
        files: &[
            asset!("5-task-order", "TASK.md"),
            asset!("5-task-order", "order.py"),
            asset!("5-task-order", "test_order.py"),
        ],
        test: "test_order.py",
    },
    Exercise {
        id: "6-calculator",
        fr: "Calculer une expression",
        en: "Compute an expression",
        tier: Tier::High,
        files: &[
            asset!("6-calculator", "TASK.md"),
            asset!("6-calculator", "calc.py"),
            asset!("6-calculator", "test_calc.py"),
        ],
        test: "test_calc.py",
    },
];

const README: &str = include_str!("../../assets/calibration/README.md");

impl Exercise {
    pub fn title(&self) -> &'static str {
        if crate::i18n::en() { self.en } else { self.fr }
    }

    /// Its folder, from the root of the repository: « tasks/1-word-count ».
    pub fn folder(&self) -> String {
        format!("tasks/{}", self.id)
    }

    /// What the AI is asked: the exercise's statement is in its folder.
    pub fn mission(&self) -> String {
        let (folder, test) = (self.folder(), self.test);
        crate::trf!(
            "Fais l'exercice décrit dans {folder}/TASK.md, sans modifier {folder}/{test}. \
             Vérifie avec « python3 -m unittest -v » lancé dans {folder}. Ne touche pas aux \
             autres exercices.",
            "Do the exercise described in {folder}/TASK.md, without changing \
             {folder}/{test}. Check with « python3 -m unittest -v » run in {folder}. Leave \
             the other exercises alone."
        )
    }
}

/// The exercise of folder `id`.
#[allow(dead_code)] // read by the calibration table, to come
pub fn find(id: &str) -> Option<&'static Exercise> {
    EXERCISES.iter().find(|e| e.id == id)
}

/// The exercise a step of a calibration project is about: the one whose folder its
/// description (`Exercise::mission`) names.
pub fn of_step(description: &str) -> Option<&'static Exercise> {
    EXERCISES
        .iter()
        .find(|e| description.contains(&format!("{}/", e.folder())))
}

impl Exercise {
    /// The title of its step in a calibration project: « Calibrage : Lire une durée ».
    pub fn step_title(&self) -> String {
        crate::trf!("Calibrage : {}", "Calibration: {}", self.title())
    }
}

/// Copy the exercises' folder (`tasks/`) of the repository `from` into `to`, left out the
/// files Python writes by itself: what the AI left, to check once its copy may be gone.
pub fn copy_work(from: &Path, to: &Path) -> Result<(), String> {
    fn walk(from: &Path, to: &Path) -> Result<(), String> {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == "__pycache__" {
                continue;
            }
            let (src, dst) = (entry.path(), to.join(&name));
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                walk(&src, &dst)?;
            } else if kind.is_file() {
                std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
            }
        }
        Ok(())
    }
    walk(&from.join("tasks"), &to.join("tasks"))
}

/// Write the exercises into `dir`, which must be missing or empty, and make it a git
/// repository of its own with them in a first commit.
pub fn create(dir: &Path) -> Result<(), String> {
    if std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(crate::trf!(
            "{} n'est pas vide",
            "{} isn't empty",
            dir.display()
        ));
    }
    let write = |path: &Path, text: &str| {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(&dir.join("README.md"), README)?;
    write(&dir.join(".gitignore"), "__pycache__/\n")?;
    for ex in &EXERCISES {
        for (name, text) in ex.files {
            write(&dir.join(ex.folder()).join(name), text)?;
        }
    }
    git(dir, &["init", "-q", "-b", "main"])?;
    git(dir, &["add", "-A"])?;
    let message = format!("Calibration exercises, version {VERSION}");
    git(
        dir,
        &[
            "-c",
            "user.name=Orchestra",
            "-c",
            "user.email=orchestra@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--no-verify",
            "-m",
            &message,
        ],
    )
}

fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    let path = crate::sync::shell_path();
    let exe = crate::sync::which("git", &path).unwrap_or_else(|| PathBuf::from("git"));
    let o = crate::proc::command(exe)
        .args(args)
        .current_dir(dir)
        .env("PATH", &path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git : {e}"))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} : {}",
            args.iter().rfind(|a| !a.starts_with('-')).unwrap_or(&""),
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// A Python 3 that runs: its program, and what to put before the script's arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct Python {
    pub program: PathBuf,
    pub args: Vec<&'static str>,
}

/// The Python 3 of this computer, None when there is none that runs. Each candidate is tried:
/// on Windows, `python3` and `python` may only be shortcuts to the Microsoft Store.
pub fn python() -> Option<Python> {
    let path = crate::sync::shell_path();
    let candidates: &[(&str, &[&'static str])] = if cfg!(windows) {
        &[("py", &["-3"]), ("python", &[]), ("python3", &[])]
    } else {
        &[("python3", &[]), ("python", &[])]
    };
    candidates.iter().find_map(|(name, args)| {
        let program = crate::sync::which(name, &path)?;
        let ok = crate::proc::command(&program)
            .args(*args)
            .args(["-c", "import sys; sys.exit(sys.version_info < (3, 8))"])
            .env("PATH", &path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        ok.then(|| Python {
            program,
            args: args.to_vec(),
        })
    })
}

/// How an exercise's tests went.
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub passed: bool,
    /// They didn't end within `LIMIT`.
    pub late: bool,
    /// The end of what they printed.
    pub output: String,
}

/// Run the tests of `ex` in the repository `dir` with `python`, after putting Orchestra's own
/// copy of them back. Err: they couldn't be run at all.
pub fn check(dir: &Path, ex: &Exercise, python: &Python) -> Result<Checked, String> {
    let folder = dir.join(ex.folder());
    let tests = ex
        .files
        .iter()
        .find(|(name, _)| *name == ex.test)
        .map(|(_, text)| *text)
        .unwrap_or_default();
    let test_file = folder.join(ex.test);
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    std::fs::write(&test_file, tests).map_err(|e| format!("{}: {e}", test_file.display()))?;
    let module = ex.test.trim_end_matches(".py");
    let log = std::env::temp_dir().join(format!("orchestra-calib-{}.log", crate::model::new_id()));
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&log)
        .map_err(|e| e.to_string())?;
    let spawned = (|| {
        let mut c = crate::proc::command(&python.program);
        // -B: no __pycache__ left in the exercise; -E -s: neither PYTHON* variables nor the
        // person's own packages change what runs.
        c.args(&python.args)
            .args(["-B", "-E", "-s", "-m", "unittest", "-v", module])
            .current_dir(&folder)
            .env("PATH", crate::sync::shell_path())
            .stdin(Stdio::null())
            .stdout(file.try_clone()?)
            .stderr(file.try_clone()?);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        c.spawn()
    })();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&log);
            return Err(format!("{} : {e}", python.program.display()));
        }
    };
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => break None,
        }
    };
    if status.is_none() {
        crate::verify::stop_tree(child.id());
        let _ = child.kill();
        let _ = child.wait();
    }
    let text = std::fs::read(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    let text = String::from_utf8_lossy(&text);
    let mut start = text.len().saturating_sub(TAIL_BYTES);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    Ok(Checked {
        passed: status.is_some_and(|s| s.success()),
        late: status.is_none(),
        output: text[start..].trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solution of each exercise: the files to put over the given ones.
    const SOLUTIONS: [(&str, &[(&str, &str)]); 6] = [
        (
            "1-word-count",
            &[asset!("solutions/1-word-count", "word_count.py")],
        ),
        (
            "2-duration",
            &[asset!("solutions/2-duration", "duration.py")],
        ),
        (
            "3-monthly-totals",
            &[asset!("solutions/3-monthly-totals", "totals.py")],
        ),
        (
            "4-inventory",
            &[
                asset!("solutions/4-inventory", "inventory.py"),
                asset!("solutions/4-inventory", "report.py"),
            ],
        ),
        (
            "5-task-order",
            &[asset!("solutions/5-task-order", "order.py")],
        ),
        (
            "6-calculator",
            &[asset!("solutions/6-calculator", "calc.py")],
        ),
    ];

    fn scratch() -> PathBuf {
        std::env::temp_dir().join(format!("orch-calib-ex-{}", crate::model::new_id()))
    }

    #[test]
    fn six_exercises_from_the_easiest() {
        assert_eq!(EXERCISES.len(), 6);
        let rank = |t: Tier| match t {
            Tier::Light => 0,
            Tier::Mid => 1,
            Tier::High => 2,
        };
        assert!(
            EXERCISES
                .windows(2)
                .all(|w| rank(w[0].tier) <= rank(w[1].tier))
        );
        assert_eq!(EXERCISES[0].tier, Tier::Light);
        assert_eq!(EXERCISES[5].tier, Tier::High);
        for ex in &EXERCISES {
            assert!(ex.id.starts_with(|c: char| c.is_ascii_digit()), "{}", ex.id);
            let names: Vec<&str> = ex.files.iter().map(|(n, _)| *n).collect();
            assert!(names.contains(&"TASK.md"), "{}", ex.id);
            assert!(names.contains(&ex.test), "{}", ex.id);
            assert!(ex.mission().contains(&format!("tasks/{}/TASK.md", ex.id)));
            assert_eq!(find(ex.id).map(|e| e.id), Some(ex.id));
        }
        let ids: Vec<&str> = EXERCISES.iter().map(|e| e.id).collect();
        let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), 6);
        assert!(SOLUTIONS.iter().map(|(id, _)| *id).eq(ids));
    }

    #[test]
    fn creates_a_repository_of_its_own() {
        let dir = scratch();
        create(&dir).unwrap();
        assert!(dir.join(".git").is_dir());
        assert!(dir.join("README.md").is_file());
        for ex in &EXERCISES {
            for (name, text) in ex.files {
                let written = std::fs::read_to_string(dir.join(ex.folder()).join(name)).unwrap();
                assert_eq!(&written, text);
            }
        }
        // Everything is in the first commit: nothing is left to commit.
        let status = crate::proc::command("git")
            .args(["status", "--porcelain"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(status.status.success());
        assert_eq!(String::from_utf8_lossy(&status.stdout), "");
        let log = crate::proc::command("git")
            .args(["log", "--format=%s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&log.stdout).trim(),
            format!("Calibration exercises, version {VERSION}")
        );
        // Not over something already there.
        assert!(create(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_names_its_exercise_and_the_work_is_copied_aside() {
        for ex in &EXERCISES {
            assert_eq!(of_step(&ex.mission()).map(|e| e.id), Some(ex.id));
            assert!(ex.step_title().contains(ex.title()));
        }
        assert!(of_step("Corriger le README").is_none());
        let (dir, aside) = (scratch(), scratch());
        create(&dir).unwrap();
        let ex = &EXERCISES[1];
        let changed = dir.join(ex.folder()).join("duration.py");
        std::fs::write(&changed, "# done\n").unwrap();
        std::fs::create_dir_all(dir.join(ex.folder()).join("__pycache__")).unwrap();
        copy_work(&dir, &aside).unwrap();
        let copied = aside.join(ex.folder());
        assert_eq!(
            std::fs::read_to_string(copied.join("duration.py")).unwrap(),
            "# done\n"
        );
        assert!(copied.join(ex.test).is_file());
        assert!(!copied.join("__pycache__").exists());
        // Only the exercises: neither git nor the README.
        assert!(!aside.join(".git").exists() && !aside.join("README.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&aside);
    }

    /// Each exercise fails as given, passes with its solution, and changing its tests doesn't
    /// make it pass. Needs a Python 3 on the computer: without one, says so and checks nothing.
    #[test]
    fn checks_with_its_own_tests() {
        let Some(python) = python() else {
            eprintln!("no Python 3 here: the exercises aren't run");
            return;
        };
        let dir = scratch();
        create(&dir).unwrap();
        for (ex, (id, solution)) in EXERCISES.iter().zip(SOLUTIONS) {
            assert_eq!(ex.id, id);
            let folder = dir.join(ex.folder());
            let given = check(&dir, ex, &python).unwrap();
            assert!(!given.passed && !given.late, "{id} passes as given");
            assert!(!given.output.is_empty(), "{id}");

            // Tests made to pass by the AI are put back.
            std::fs::write(
                folder.join(ex.test),
                "import unittest\n\nclass T(unittest.TestCase):\n    def test(self):\n        pass\n",
            )
            .unwrap();
            assert!(
                !check(&dir, ex, &python).unwrap().passed,
                "{id}: tests not put back"
            );

            for (name, text) in solution {
                std::fs::write(folder.join(name), text).unwrap();
            }
            let solved = check(&dir, ex, &python).unwrap();
            assert!(
                solved.passed,
                "{id} fails with its solution:\n{}",
                solved.output
            );
            assert!(!folder.join("__pycache__").exists(), "{id}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
