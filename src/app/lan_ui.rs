//! « Sur ce réseau », under the link in « Rejoindre un espace »: the spaces the other computers
//! announce on the local network (discovery.rs). An announcement holds neither a code nor an
//! invitation, so clicking a space says what to ask its owner for.

use super::settings::{MENU_INDENT, MENU_TEXT};
use super::*;
use crate::discovery::{Browser, Found, Kind};

/// How long « looking » is said before saying nothing was found. The search goes on.
const LOOKING: Duration = Duration::from_secs(4);
/// The list's height before it scrolls.
const LIST_HEIGHT: f32 = 190.0;

/// The search under way, while « Rejoindre un espace » is open.
pub(super) struct LanSearch {
    /// Err: the search couldn't start, and why.
    browser: Result<Browser, String>,
    since: Instant,
    /// The space clicked, whose explanation is shown (`Found::id`).
    open: Option<String>,
    /// The menu was drawn this frame.
    shown: bool,
}

/// What the list says when it has no space to show.
#[derive(Debug, PartialEq)]
enum Empty<'a> {
    Looking,
    Nothing,
    Failed(&'a str),
}

/// A space's row: its name, then its kind and address, in grey. True when clicked.
fn space_row(ui: &mut egui::Ui, name: &str, detail: &str, t: &Tone) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 40.0), egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("{name}, {detail}"),
        )
    });
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.selected);
    }
    let left = rect.left() + f32::from(MENU_INDENT);
    for (text, size, color, y) in [
        (name, MENU_TEXT, t.text, 11.5),
        (detail, 11.5, t.tertiary, 29.0),
    ] {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_string(),
            egui::TextFormat::simple(FontId::proportional(size), color),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(w - 2.0 * f32::from(MENU_INDENT));
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let at = egui::pos2(left, rect.top() + y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, color);
    }
    resp.clicked()
}

/// The section: its title, then the spaces found or what the search says.
fn lan_list(
    ui: &mut egui::Ui,
    spaces: &[Found],
    empty: Empty,
    open: &mut Option<String>,
    t: &Tone,
) {
    let small = |ui: &mut egui::Ui, text: String| {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: MENU_INDENT,
                ..egui::Margin::ZERO
            })
            .show(ui, |ui| {
                ui.label(RichText::new(text).size(11.5).color(t.tertiary));
            });
    };
    // A group's title, set apart from what it holds.
    ui.label(
        RichText::new(crate::tr!("Sur ce réseau", "On this network"))
            .font(semibold(13.0))
            .color(t.secondary),
    );
    if spaces.is_empty() {
        let text = match empty {
            Empty::Looking => crate::tr!("Recherche d'espaces…", "Looking for spaces…").to_string(),
            Empty::Nothing => crate::tr!("Aucun espace trouvé.", "No space found.").to_string(),
            Empty::Failed(why) => {
                crate::trf!("Recherche impossible : {why}", "Can't search: {why}")
            }
        };
        small(ui, text);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("lan-spaces")
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            for s in spaces {
                let name = if s.name.is_empty() {
                    crate::tr!("Sans nom", "Unnamed")
                } else {
                    &s.name
                };
                let kind = match s.kind {
                    Kind::Live => crate::tr!("Partage en direct", "Live sharing"),
                    Kind::Team => crate::tr!("Espace d'équipe", "Team space"),
                };
                let opened = open.as_ref() == Some(&s.id);
                if space_row(ui, name, &format!("{kind} · {}", s.address), t) {
                    *open = (!opened).then(|| s.id.clone());
                }
                if opened {
                    let how = match s.kind {
                        Kind::Live => crate::tr!(
                            "Pour y entrer, demandez à la personne qui partage son lien d'invitation (bouton « Inviter »), puis collez-le ci-dessus.",
                            "To get in, ask the person sharing for their invitation link (“Invite” button), then paste it above."
                        ),
                        Kind::Team => crate::tr!(
                            "Pour y entrer, demandez une invitation à un administrateur de l'espace, puis collez son lien ci-dessus.",
                            "To get in, ask an administrator of the space for an invitation, then paste its link above."
                        ),
                    };
                    small(ui, how.to_string());
                }
            }
        });
}

impl NotesApp {
    /// The section, drawn in « Rejoindre un espace »: the search starts with it.
    pub(super) fn lan_section(&mut self, ui: &mut egui::Ui, t: &Tone) {
        // The tests of the window open the menu too: nothing of theirs goes on the network.
        if cfg!(test) {
            return;
        }
        let search = self.lan.get_or_insert_with(|| {
            let ctx = ui.ctx().clone();
            LanSearch {
                browser: Browser::start(move || ctx.request_repaint()),
                since: Instant::now(),
                open: None,
                shown: true,
            }
        });
        search.shown = true;
        let spaces = search
            .browser
            .as_ref()
            .map(Browser::spaces)
            .unwrap_or_default();
        let empty = match &search.browser {
            Err(why) => Empty::Failed(why),
            Ok(_) => match LOOKING.checked_sub(search.since.elapsed()) {
                Some(left) => {
                    // Nothing may happen on the network: drawn again to say so.
                    ui.ctx().request_repaint_after(left);
                    Empty::Looking
                }
                None => Empty::Nothing,
            },
        };
        lan_list(ui, &spaces, empty, &mut search.open, t);
    }

    /// At the end of each frame: the search stops once the window is no longer drawn.
    pub(super) fn lan_tick(&mut self) {
        if let Some(search) = &mut self.lan
            && !std::mem::take(&mut search.shown)
        {
            self.lan = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn list(spaces: Vec<Found>, empty: Empty<'static>) -> Harness<'static, Option<String>> {
        use std::sync::atomic::{AtomicBool, Ordering};
        // The title's semibold is drawn once the app's fonts are in.
        let draw = std::sync::Arc::new(AtomicBool::new(false));
        let drawn = draw.clone();
        let mut h = Harness::builder().with_size([300.0, 400.0]).build_ui_state(
            move |ui, open: &mut Option<String>| {
                if !drawn.load(Ordering::Relaxed) {
                    return;
                }
                let t = tone(ui.visuals().dark_mode);
                let empty = match &empty {
                    Empty::Looking => Empty::Looking,
                    Empty::Nothing => Empty::Nothing,
                    Empty::Failed(why) => Empty::Failed(why),
                };
                lan_list(ui, &spaces, empty, open, &t);
            },
            None,
        );
        setup_fonts(&h.ctx);
        h.run();
        draw.store(true, Ordering::Relaxed);
        h.run();
        h
    }

    #[test]
    fn an_empty_list_says_why() {
        for (empty, said) in [
            (
                Empty::Looking,
                crate::tr!("Recherche d'espaces…", "Looking for spaces…").to_string(),
            ),
            (
                Empty::Nothing,
                crate::tr!("Aucun espace trouvé.", "No space found.").to_string(),
            ),
            (
                Empty::Failed("port pris"),
                crate::trf!("Recherche impossible : {}", "Can't search: {}", "port pris"),
            ),
        ] {
            list(vec![], empty).get_by_label(&said);
        }
    }

    #[test]
    fn a_space_is_listed_and_a_click_says_how_to_get_in() {
        let spaces = vec![
            Found {
                id: "a".into(),
                kind: Kind::Live,
                name: "Camille".into(),
                address: "192.168.1.30:7878".into(),
            },
            Found {
                id: "b".into(),
                kind: Kind::Team,
                name: String::new(),
                address: "192.168.1.31:7879".into(),
            },
        ];
        let mut h = list(spaces, Empty::Looking);
        let live = crate::tr!(
            "Camille, Partage en direct · 192.168.1.30:7878",
            "Camille, Live sharing · 192.168.1.30:7878"
        );
        h.get_by_label(crate::tr!(
            "Sans nom, Espace d'équipe · 192.168.1.31:7879",
            "Unnamed, Team space · 192.168.1.31:7879"
        ));
        let how = crate::tr!(
            "Pour y entrer, demandez à la personne qui partage",
            "To get in, ask the person sharing"
        );
        assert!(h.query_by_label_contains(how).is_none());
        h.get_by_label(live).click();
        h.run();
        assert_eq!(h.state().as_deref(), Some("a"));
        h.get_by_label_contains(how);
        h.get_by_label(live).click();
        h.run();
        assert_eq!(h.state().as_deref(), None);
    }
}
