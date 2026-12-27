//! The pictures the person joined to a task (`Step::images`): their names only, never their
//! content. The files are in the folder of the space (`task_images.rs`), on the computer where
//! they were added: a shared project doesn't carry them.

use crate::richtext::one_line;
use serde::{Deserialize, Serialize};

/// The most pictures joined to one task.
pub const IMAGES_MAX: usize = 6;
/// What a picture's file can end with.
pub const KINDS: [&str; 4] = ["png", "jpg", "gif", "webp"];

/// The pictures of a task, and the computer that has them (`store::computer_id`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepImages {
    #[serde(deserialize_with = "crate::lenient::or_default")]
    pub on: String,
    /// Names of files, each given by `task_images::add`.
    #[serde(deserialize_with = "crate::lenient::vec")]
    pub files: Vec<String>,
}

/// Whether `name` is one `task_images::add` gives: it can't lead out of the folder.
pub fn is_image_name(name: &str) -> bool {
    name.split_once('.').is_some_and(|(id, kind)| {
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && KINDS.contains(&kind)
    })
}

impl StepImages {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Whether this computer is the one that has the files.
    pub fn here(&self) -> bool {
        self.on == crate::store::computer_id()
    }

    /// `files`, just added on this computer.
    pub fn of(files: Vec<String>) -> StepImages {
        if files.is_empty() {
            return StepImages::default();
        }
        StepImages {
            on: crate::store::computer_id(),
            files,
        }
    }

    /// As received from another copy: only names that can be a picture's.
    pub(super) fn cleaned(&self) -> StepImages {
        let names = self.files.iter().filter(|f| is_image_name(f));
        let files: Vec<String> = names.take(IMAGES_MAX).cloned().collect();
        if files.is_empty() {
            return StepImages::default();
        }
        StepImages {
            on: one_line(&self.on, 80),
            files,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{GroupPlan, Project, Step};

    fn name(n: usize, kind: &str) -> String {
        format!("{n:032x}.{kind}")
    }

    #[test]
    fn a_name_never_leads_out_of_the_folder() {
        for kind in KINDS {
            assert!(is_image_name(&name(1, kind)), "{kind}");
        }
        let id = "0".repeat(32);
        for bad in ["", "a.png", "../x.png", "/etc/passwd"] {
            assert!(!is_image_name(bad), "{bad}");
        }
        for bad in [
            format!("{id}.svg"),
            format!("{id}.png/.."),
            format!("../{id}.png"),
            id,
        ] {
            assert!(!is_image_name(&bad), "{bad}");
        }
    }

    #[test]
    fn another_copy_learns_the_names_and_nothing_else() {
        let mut pr = Project::default();
        let id = pr.add_step("Export : écrire", "moi");
        let mut theirs = pr.clone();
        let mut files: Vec<String> = (0..IMAGES_MAX + 2).map(|n| name(n, "png")).collect();
        files.insert(0, "../../secret.png".into());
        theirs.steps[0].images = StepImages {
            on: "bureau\nd'Ana".into(),
            files,
        };
        theirs.steps[0].updated += 10;
        // Already here, then new here: cleaned both times.
        assert!(pr.merge_steps(&theirs.steps, &Default::default()));
        let mut empty = Project::default();
        assert!(empty.merge_steps(&theirs.steps, &Default::default()));
        for s in [&pr.steps[0], &empty.steps[0]] {
            assert_eq!(s.id, id);
            assert_eq!(s.images.files.len(), IMAGES_MAX);
            assert_eq!(s.images.files[0], name(0, "png"));
            assert!(!s.images.on.contains('\n') && !s.images.here());
        }
        // Taken off there: taken off here.
        theirs.steps[0].images = StepImages::default();
        theirs.steps[0].updated += 10;
        assert!(pr.merge_steps(&theirs.steps, &Default::default()));
        assert!(pr.steps[0].images.is_empty());
    }

    #[test]
    fn an_older_file_and_an_unreadable_field_have_no_picture() {
        let mut pr = Project::default();
        pr.add_step("A", "moi");
        let mut v = serde_json::to_value(&pr.steps[0]).unwrap();
        assert!(v.get("images").is_none(), "nothing written without one");
        for odd in [
            serde_json::json!(3),
            serde_json::json!({"files": "x"}),
            serde_json::json!(null),
        ] {
            v["images"] = odd;
            assert!(
                serde_json::from_value::<Step>(v.clone())
                    .unwrap()
                    .images
                    .is_empty()
            );
        }
        let plan: GroupPlan = serde_json::from_str(r#"{"text":"x"}"#).unwrap();
        assert!(plan.images.is_empty());
        // Kept through the file.
        pr.steps[0].images = StepImages::of(vec![name(1, "jpg")]);
        let text = serde_json::to_string(&pr.steps[0]).unwrap();
        let back: Step = serde_json::from_str(&text).unwrap();
        assert_eq!(back.images, pr.steps[0].images);
        assert!(back.images.here());
    }
}
