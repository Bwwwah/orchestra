//! A task's card held by the pointer, from one frame to the next: what the kanban's columns
//! and those of the teams share. Each board says where the card can be dropped.

use eframe::egui;

/// The card being dragged: its task, the column it was taken from, and where it is held.
#[derive(Clone)]
pub(in crate::app::projects) struct Held<K> {
    pub id: String,
    pub from: K,
    pub width: f32,
    grab: egui::Vec2,
}

impl<K: Clone + Send + Sync + 'static> Held<K> {
    /// The card held on the board `key`. None once let go: with Escape, or when it is no
    /// longer where it was taken (`still`), an AI having moved it.
    pub fn load(ui: &egui::Ui, key: egui::Id, still: impl Fn(&Self) -> bool) -> Option<Self> {
        ui.data(|d| d.get_temp::<Self>(key))
            .filter(|h| still(h) && !ui.input(|i| i.key_pressed(egui::Key::Escape)))
    }

    /// Task `id` of column `from`, when its `card` starts to be dragged.
    pub fn start(ui: &egui::Ui, card: &egui::Response, id: &str, from: K) -> Option<Self> {
        if !card.drag_started() {
            return None;
        }
        let at = ui.input(|i| i.pointer.press_origin())?;
        Some(Self {
            id: id.to_string(),
            from,
            width: card.rect.width(),
            grab: at - card.rect.min,
        })
    }

    /// The card under the pointer, drawn by `add` in `frame`.
    pub fn show(&self, ui: &egui::Ui, frame: egui::Frame, add: impl FnOnce(&mut egui::Ui)) {
        let Some(pos) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        let frame = frame.shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 16,
            spread: 0,
            color: egui::Color32::from_black_alpha(48),
        });
        egui::Area::new(egui::Id::unique("card-held"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .constrain(false)
            .fixed_pos(pos - self.grab)
            .show(ui.ctx(), |ui| {
                frame.show(ui, add);
            });
    }

    /// Whether the pointer has let the card go.
    pub fn released(ui: &egui::Ui) -> bool {
        ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down())
    }

    /// Keeps `held` for the next frame of the board `key`.
    pub fn store(ui: &egui::Ui, key: egui::Id, held: Option<Self>) {
        if held.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| match held {
            Some(h) => {
                d.insert_temp(key, h);
            }
            None => d.remove::<Self>(key),
        });
    }
}
