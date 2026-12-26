//! The points of an inbox message about the scan, kept with it as data, and where each one
//! stands now. Nothing of that is written in the message: what the person accepted is in
//! `known`, and whether a point is fixed is read in the project's folder.

use super::known::{self, Known, News};
use super::{Issue, SETTINGS_FILES, check_settings, check_tracked, git};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Points kept in a message; the others are counted.
const KEPT: usize = 30;

/// The points of a message.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Points {
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub list: Vec<Point>,
    /// How many more there were.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub more: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub known: Known,
    /// `Issue::what`.
    #[serde(default)]
    pub what: String,
    /// Already told by a former message.
    #[serde(default)]
    pub old: bool,
    /// It was in the project's folder too when the message was written, not only in the
    /// session's copy: once it is no longer there, it is fixed.
    #[serde(default)]
    pub here: bool,
}

/// What became of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    /// « C'est normal ».
    Accepted,
    /// No longer in the project's folder.
    Fixed,
}

/// A point as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub state: State,
    /// It is in the project's folder.
    pub here: bool,
    /// Its line there, else the one the message was written with.
    pub line: Option<usize>,
}

impl Points {
    /// The points of `news`; `root`: where the project's files are.
    pub fn of(news: &News, root: Option<&Path>) -> Points {
        let all = news.new.iter().map(|i| (i, false)).chain(news.pending.iter().map(|i| (i, true)));
        let more = (news.new.len() + news.pending.len()).saturating_sub(KEPT);
        let mut list: Vec<Point> = all
            .take(KEPT)
            .map(|(i, old)| Point { known: Known::of(i), what: i.what.clone(), old, here: false })
            .collect();
        let mut found = Found::in_folder(root, &list);
        for p in &mut list {
            p.here = matches!(found.take(&p.known), Place::At(_));
        }
        Points { list, more }
    }

    /// Where each point stands, in the order of `list`, from what is `known` of the project
    /// and from its files in `root`.
    pub fn now(&self, known: &known::Project, root: Option<&Path>) -> Vec<Now> {
        let mut found = Found::in_folder(root, &self.list);
        let mut accepted = known.accepted.clone();
        self.list
            .iter()
            .map(|p| {
                let place = found.take(&p.known);
                let state = if known::take(&mut accepted, &p.known) {
                    State::Accepted
                } else if p.here && place == Place::Gone {
                    State::Fixed
                } else {
                    State::Waiting
                };
                let (here, line) = match place {
                    Place::At(line) => (true, line),
                    _ => (false, p.known.line),
                };
                Now { state, here, line }
            })
            .collect()
    }

    /// Whether nothing waits any more for the person, the points only counted included.
    pub fn handled(&self, now: &[Now], known: &known::Project) -> bool {
        now.iter().all(|n| n.state != State::Waiting) && (self.more == 0 || known.told.is_empty())
    }
}

/// Where a point is in the project's folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    At(Option<usize>),
    Gone,
    /// The folder or the file can't be read.
    Unknown,
}

/// What the files of the points hold now, by their name; None: it can't be read.
struct Found(BTreeMap<String, Option<Vec<Issue>>>);

impl Found {
    fn in_folder(root: Option<&Path>, list: &[Point]) -> Found {
        let mut files: BTreeMap<String, Option<Vec<Issue>>> =
            list.iter().map(|p| (p.known.file.clone(), None)).collect();
        let Some(root) = root.filter(|r| r.is_dir()) else { return Found(files) };
        let mut args = vec!["--literal-pathspecs", "ls-files", "-z", "--"];
        let names: Vec<String> = files.keys().filter(|f| inside(f)).cloned().collect();
        args.extend(names.iter().map(String::as_str));
        // Without Git, only the settings files were scanned.
        let tracked = if names.is_empty() { None } else { git(root, &args).ok() };
        for (file, found) in &mut files {
            if inside(file) {
                let settings = SETTINGS_FILES.contains(&file.as_str());
                let listed = tracked.as_ref().map(|t| t.split('\0').any(|x| x == file));
                *found = read_again(root, file, settings, listed);
            }
        }
        Found(files)
    }

    /// Takes the point `k` out of what was found: the same line written twice is two points.
    fn take(&mut self, k: &Known) -> Place {
        let Some(Some(issues)) = self.0.get_mut(&k.file) else { return Place::Unknown };
        match issues.iter().position(|i| Known::of(i).is(k)) {
            Some(at) => Place::At(issues.remove(at).line),
            None => Place::Gone,
        }
    }
}

/// The issues of one file now. `listed`: whether Git tracks it, None when Git can't say.
fn read_again(root: &Path, file: &str, settings: bool, listed: Option<bool>) -> Option<Vec<Issue>> {
    let path = root.join(file);
    let mut out = Vec::new();
    match std::fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(out),
        Err(_) => return None,
        Ok(m) if m.len() > super::FILE_MAX => return None,
        Ok(_) => {}
    }
    if settings {
        check_settings(file, &std::fs::read_to_string(&path).ok()?, &mut out);
    } else if listed.is_none() {
        return None;
    }
    if listed == Some(true) {
        check_tracked(root, file, &mut out);
    }
    Some(out)
}

/// A name that stays under the folder it is joined to.
fn inside(file: &str) -> bool {
    let mut parts = Path::new(file).components().peekable();
    parts.peek().is_some() && parts.all(|c| matches!(c, Component::Normal(_)))
}

/// Where the files named by the scan are, for a project whose folder is `folder`: the top of
/// its repository, which a session's copy holds whole.
pub fn root_of(folder: &str) -> Option<PathBuf> {
    if folder.trim().is_empty() {
        return None;
    }
    let folder = crate::project::normalize_folder(folder);
    let top = folder.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf);
    Some(top.unwrap_or(folder))
}

/// The file of `k` in the first of `roots` that has it.
pub fn file_in(k: &Known, roots: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    let roots = roots.iter().filter(|_| inside(&k.file));
    roots.map(|r| (r.clone(), r.join(&k.file))).find(|(_, f)| f.is_file())
}

/// What the project's AI is told when the person asks it to fix a point, in one paragraph:
/// where it is and its kind, never what the line holds.
pub fn fix_prompt(project: &str, k: &Known, line: Option<usize>) -> String {
    let project = crate::richtext::one_line(project, 80);
    let (kind, file) = (k.problem.name(), &k.file);
    let place = match line {
        Some(n) => crate::trf!("le fichier « {file} », ligne {n}", "the file “{file}”, line {n}"),
        None => crate::trf!("le fichier « {file} »", "the file “{file}”"),
    };
    crate::trf!(
        "Le contrôle de sécurité d'Orchestra a relevé un point dans le projet « {project} » : {kind}, dans {place}. Lis cet endroit, puis explique-moi en quelques lignes simples ce que c'est, ce que je risque et la correction que tu proposes. Ne modifie rien avant que je te dise oui. N'écris jamais la valeur d'une clé ou d'un secret dans tes réponses. Si c'est une vraie clé, rappelle-moi de la remplacer moi-même chez le service qui l'a créée : la retirer du fichier ne suffit pas, car Git la garde dans son historique. Ne pousse rien (aucun git push), et demande-moi avant toute action qu'on ne peut pas annuler. Si le point te semble normal, dis-le-moi : c'est à moi de l'accepter dans Orchestra.",
        "Orchestra's security check found a point in the project “{project}”: {kind}, in {place}. Read that place, then explain to me in a few simple lines what it is, what I risk and the fix you suggest. Change nothing before I say yes. Never write the value of a key or a secret in your answers. If it is a real key, remind me to replace it myself at the service that created it: removing it from the file isn't enough, because Git keeps it in its history. Don't push anything (no git push), and ask me before anything that can't be undone. If the point looks normal to you, tell me: accepting it in Orchestra is up to me."
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Problem, scan};
    use super::*;

    fn key(end: &str) -> String {
        format!("{}{end}", concat!("ghp_", "abcdefghijklmnopqrstuvwxyz01234567"))
    }

    struct Repo(PathBuf);

    impl Repo {
        fn new() -> Repo {
            let dir = std::env::temp_dir().join(format!("orchestra-points-{}", crate::model::new_id()));
            std::fs::create_dir_all(dir.join(".claude")).unwrap();
            let r = Repo(dir);
            git(&r.0, &["init", "-q"]).unwrap();
            r
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.0.join(file), text).unwrap();
            git(&self.0, &["add", "-A"]).unwrap();
        }

        fn points(&self) -> Points {
            Points::of(&News { new: scan(&self.0), pending: vec![] }, Some(&self.0))
        }

        fn states(&self, p: &Points, known: &known::Project) -> Vec<(State, Option<usize>)> {
            p.now(known, Some(&self.0)).iter().map(|n| (n.state, n.line)).collect()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_point_is_followed_until_it_is_fixed_or_accepted() {
        let r = Repo::new();
        r.write("k.txt", &format!("{}\n{}\n", key("88"), key("89")));
        r.write(".env", "A=1\n");
        r.write(".claude/settings.json", "{\"permissions\": {\"allow\": [\"Bash\"]}}");
        let p = r.points();
        let mut known = known::Project::default();
        let kinds: Vec<Problem> = p.list.iter().map(|p| p.known.problem).collect();
        assert_eq!(kinds, [Problem::AllowAll, Problem::EnvTracked, Problem::KeyInFile, Problem::KeyInFile]);
        assert!(p.list.iter().all(|p| p.here));
        let w = State::Waiting;
        assert_eq!(r.states(&p, &known), [(w, Some(1)), (w, None), (w, Some(1)), (w, Some(2))]);

        // The first key is removed, the other one goes up a line; `.env` leaves Git only.
        r.write("k.txt", &key("89"));
        git(&r.0, &["rm", "-q", "--cached", ".env"]).unwrap();
        known.accepted.push(p.list[0].known.clone());
        let now = r.states(&p, &known);
        assert_eq!(now, [(State::Accepted, Some(1)), (State::Fixed, None), (State::Fixed, Some(1)), (w, Some(1))]);
        assert!(!p.handled(&p.now(&known, Some(&r.0)), &known));
        std::fs::remove_file(r.0.join("k.txt")).unwrap();
        let now = p.now(&known, Some(&r.0));
        assert!(p.handled(&now, &known));
        // Points only counted wait too.
        let more = Points { more: 2, ..p.clone() };
        assert!(more.handled(&now, &known));
        known.told.push(p.list[3].known.clone());
        assert!(!more.handled(&now, &known));
    }

    /// Said fixed only when it was seen there: not with the folder away, nor for a point that
    /// was only in the session's copy.
    #[test]
    fn a_point_that_cannot_be_looked_for_still_waits() {
        let r = Repo::new();
        r.write("k.txt", &key("89"));
        let (p, known) = (r.points(), known::Project::default());
        for root in [None, Some(Path::new("/nulle/part/ici-42"))] {
            assert_eq!(p.now(&known, root)[0].state, State::Waiting);
        }
        let news = News { new: scan(&r.0), pending: vec![] };
        let elsewhere = Repo::new();
        let copy_only = Points::of(&news, Some(&elsewhere.0));
        assert!(!copy_only.list[0].here);
        let now = copy_only.now(&known, Some(&elsewhere.0))[0];
        assert_eq!((now.state, now.here, now.line), (State::Waiting, false, Some(1)));
    }

    #[test]
    fn the_same_line_twice_is_two_points() {
        let r = Repo::new();
        r.write("k.txt", &format!("{0}\n{0}\n", key("89")));
        let p = r.points();
        let mut known = known::Project::default();
        known.accepted.push(p.list[0].known.clone());
        let states = |known: &known::Project| -> Vec<State> {
            r.states(&p, known).into_iter().map(|(s, _)| s).collect()
        };
        assert_eq!(states(&known), [State::Accepted, State::Waiting]);
        r.write("k.txt", &key("89"));
        assert_eq!(states(&known), [State::Accepted, State::Fixed]);
    }

    #[test]
    fn a_message_keeps_a_few_points_and_never_a_key() {
        let r = Repo::new();
        let lines: Vec<String> = (10..50).map(|n| key(&n.to_string())).collect();
        r.write("k.txt", &lines.join("\n"));
        let p = r.points();
        assert_eq!((p.list.len(), p.more), (KEPT, 10));
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("ghp_"), "{json}");
        assert_eq!(serde_json::from_str::<Points>(&json).unwrap(), p);
        // Written by another version.
        let read: Points = serde_json::from_str(
            r#"{"list": [{"known": {"problem": "KeyInFile", "file": "a", "print": "x"}, "later": 1},
                {"known": {"problem": "FromTheFuture", "file": "b", "print": "y"}}], "more": "?"}"#,
        )
        .unwrap();
        assert_eq!((read.list.len(), read.more), (1, 0));
    }

    #[test]
    fn a_file_is_only_looked_for_under_the_project() {
        assert!(inside(".claude/settings.json") && inside("a b.txt"));
        for out in ["", "/etc/passwd", "../a", "a/../../b"] {
            assert!(!inside(out), "{out}");
        }
        assert_eq!(root_of("  "), None);
        let r = Repo::new();
        std::fs::create_dir_all(r.0.join("site/src")).unwrap();
        assert_eq!(root_of(&r.0.join("site/src").display().to_string()), Some(r.0.clone()));
        r.write("k.txt", &key("89"));
        let k = r.points().list[0].known.clone();
        let roots = [PathBuf::from("/nulle/part/ici-42"), r.0.clone()];
        assert_eq!(file_in(&k, &roots), Some((r.0.clone(), r.0.join("k.txt"))));
        let out = Known { file: "../k.txt".into(), ..k };
        assert_eq!(file_in(&out, &[r.0.join("site")]), None);
    }

    /// The AI is told where and what kind, never the key; it explains first, pushes nothing,
    /// and leaves accepting to the person.
    #[test]
    fn the_prompt_names_the_place_and_never_the_key() {
        let r = Repo::new();
        r.write("k.txt", &format!("un\n{}", key("89")));
        let p = &r.points().list[0];
        let prompt = fix_prompt("Site\nweb", &p.known, p.known.line);
        for want in [
            "« Site »",
            "Clé dans un fichier",
            "« k.txt », ligne 2",
            "Ne modifie rien avant que je te dise oui",
            "aucun git push",
            "remplacer moi-même chez le service",
            "c'est à moi de l'accepter",
        ] {
            assert!(prompt.contains(want), "{want} in {prompt}");
        }
        assert!(!prompt.contains("ghp_") && !prompt.contains('\n'), "{prompt}");
        assert!(!prompt.contains(&p.known.print));
        let env = Known { problem: Problem::EnvTracked, file: ".env".into(), line: None, ..p.known.clone() };
        assert!(fix_prompt("Site", &env, None).contains("dans le fichier « .env ». Lis"));
    }
}
