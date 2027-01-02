//! Who the person is in the team space shown, and the names of its AIs, for the screens that show
//! its members. The members themselves: « Réglages du projet » (projects/settings_panel/people.rs)
//! for a project, the space's administration window (spaces_ui.rs) for all of it.

use super::*;

/// What the card needs to know about the team space shown, beyond the members themselves.
#[derive(Clone, Debug, Default)]
pub(super) struct TeamCx {
    /// The person's own member id (the public half of their key).
    pub me: String,
}

/// The person's own member id (empty when their key can't be read).
pub(super) fn my_id(ctx: &egui::Context) -> String {
    // The key is a file: read once, not at each frame.
    let id = egui::Id::unique("my-member-id");
    ctx.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| {
        let me = crate::identity::key()
            .map(|k| crate::identity::public_hex(&k))
            .unwrap_or_default();
        ctx.data_mut(|d| d.insert_temp(id, me.clone()));
        me
    })
}

/// The name of the agent an AI member runs (its key when Orchestra doesn't know it).
pub(super) fn agent_label(key: &str) -> &str {
    crate::setup::Ai::ALL
        .into_iter()
        .find(|a| a.key() == key)
        .map_or(key, |a| a.label())
}
