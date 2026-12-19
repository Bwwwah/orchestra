//! Settings › Application › À propos: the software shipped with Orchestra, and what to do
//! before uninstalling it.

use super::*;

/// The attributions and licences of the software shipped with Orchestra, shown in Settings ›
/// About: the same files the packages put next to the program.
const THIRD_PARTY_TEXTS: &[&str] = &[
    include_str!("../../../packaging/licenses/LICENCES-TIERCES.txt"),
    include_str!("../../../packaging/licenses/rtk-LICENSE.txt"),
];

impl NotesApp {
    /// « À propos »: Orchestra itself, for every space of this computer: the software
    /// shipped with it, and what to do before uninstalling.
    pub(super) fn tab_about(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("À propos", "About"),
            crate::tr!(
                "Ce que contient Orchestra et ce qu'il faut faire avant de le désinstaller",
                "What Orchestra contains and what to do before uninstalling it"
            ),
            t,
        );
        self.third_party(ui, t, l);
        danger_zone(ui, t, |ui| self.uninstall_row(ui, t, l));
    }

    /// « Avant de désinstaller »: on macOS the app goes to the Trash with no uninstaller, so
    /// this undoes, first, what Orchestra set up outside its folder (Windows' uninstaller
    /// runs it by itself).
    fn uninstall_row(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        if explained_confirmation_row(
            ui,
            &mut self.danger_armed,
            "unplug",
            (
                crate::tr!("Avant de désinstaller", "Before uninstalling"),
                crate::tr!(
                    "Remet la ligne d'état de Claude Code comme avant, débranche Orchestra des IA et retire de leurs dossiers les skills qu'il a activés, pour que rien ne tente de le relancer une fois supprimé. Vos pages restent dans le dossier des données.",
                    "Puts Claude Code's status line back as before, unplugs Orchestra from the AIs and removes the skills it switched on from their folders, so that nothing tries to start it once removed. Your pages stay in the data folder."
                ),
            ),
            &unplug_consequences(!self.ws.settings.no_auto_mcp),
            (
                crate::tr!(
                    "Tout débrancher de cet ordinateur…",
                    "Unplug everything from this computer…"
                ),
                crate::tr!(
                    "Confirmer : tout débrancher de cet ordinateur",
                    "Confirm: unplug everything from this computer"
                ),
            ),
            t,
            l,
        ) {
            // Runs the AIs' CLIs: off the UI thread, the result comes back as a message.
            let (done, c) = (self.uninstall_report.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                *done.lock_or_recover() = Some(crate::setup::clean_up_for_uninstall());
                c.request_repaint();
            });
        }
    }

    /// « Licences tierces »: the software shipped with Orchestra, its licence and where it
    /// comes from (packaging/licenses, the same text shipped next to the program).
    fn third_party(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Licences tierces", "Third-party licences"), t, l);
        let open_key = egui::Id::unique("third-party-open");
        let mut open: bool = ui.ctx().data(|d| d.get_temp(open_key)).unwrap_or(false);
        row(
            ui,
            "RTK (rtk-oss) 0.49.0",
            crate::tr!(
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Raccourcit la sortie des commandes dans les sessions autonomes ; livré sans son moteur, qui a une licence restrictive.",
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Shortens the output of commands in autonomous sessions; shipped without its engine, which has a restrictive licence."
            ),
            t,
            |ui| {
                let label = if open {
                    crate::tr!("Masquer la licence", "Hide the licence")
                } else {
                    crate::tr!("Lire la licence", "Read the licence")
                };
                if button(ui, label, t, l).clicked() {
                    open = !open;
                    ui.ctx().data_mut(|d| d.insert_temp(open_key, open));
                }
            },
        );
        if open {
            egui::ScrollArea::vertical()
                .id_salt("third-party-text")
                .max_height(320.0)
                .show(ui, |ui| {
                    ui.style_mut().interaction.selectable_labels = true;
                    for text in THIRD_PARTY_TEXTS {
                        ui.label(RichText::new(*text).monospace().size(11.5).color(t.secondary));
                        ui.add_space(12.0);
                    }
                });
        }
    }
}

#[cfg(test)]
mod third_party_tests {
    /// The licences shown in Settings › General are those shipped: RTK's Apache-2.0 text, and
    /// an attribution naming the very version packaging/build-rtk.sh builds, without its engine.
    #[test]
    fn the_shipped_rtk_is_attributed() {
        let [notes, licence] = super::THIRD_PARTY_TEXTS else { panic!() };
        assert!(licence.trim_start().starts_with("Apache License"));
        assert!(licence.contains("Version 2.0, January 2004"));
        let script = include_str!("../../../packaging/build-rtk.sh");
        let rev = script
            .lines()
            .find_map(|l| l.strip_prefix("RTK_REV=\""))
            .and_then(|r| r.strip_suffix('"'))
            .unwrap();
        assert!(notes.contains(rev), "attribution for another RTK version than {rev}");
        assert!(script.contains("--no-default-features"));
        for w in ["Apache License 2.0", "RTK AI Labs", "rtk-LICENSE.txt", "BUSL-1.1"] {
            assert!(notes.contains(w), "{w}");
        }
    }
}
