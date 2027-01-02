//! The spaces: making or joining one, and the move from one to another (see space.rs and
//! docs/collaboration-serveur.md). The menu of the space shown is in `menu`.
//!
//! Changing space is refused while an AI works: its results (a filled page, proposed steps,
//! a session's report…) would otherwise land in the space shown at the time they come back.

mod menu;

use super::icons::Icon;
#[cfg(test)]
use super::settings::menu_item;
use super::settings::{Look, field, look};
use super::*;
use crate::space::{self, LOCAL};
use crate::windows;

/// The room between two groups of the window that joins a space: no line, only space.
const GROUP_GAP: f32 = 10.0;

/// Who sees what a new space holds, as its window offers it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// A space of this computer, nothing of it going to anyone.
    Private,
    /// A team space: all its pages are the members'.
    Team,
}

impl Reach {
    fn badge(self) -> &'static str {
        match self {
            Reach::Private => crate::tr!("Privé", "Private"),
            Reach::Team => crate::tr!("Partagé", "Shared"),
        }
    }
}

/// What the line at the top of `page` reminds: that the space's members see it. None for a
/// page that stays on this computer: all of a team space is seen, and elsewhere the
/// shared projects and what is under them, once a way of sharing is set up. Nothing for a
/// reader of a team space: what they write there doesn't leave this computer.
fn members_notice(ws: &Workspace, page: &str, role: &str) -> Option<&'static str> {
    if ws.whole_shared {
        return (role != "reader").then(|| {
            crate::tr!(
                "Espace partagé : cette page est visible par ses membres.",
                "Shared space: its members see this page."
            )
        });
    }
    let shared = ws.settings.collab.connector != ConnectorKind::None
        && ws.path_of(page).iter().any(|id| {
            ws.page(id)
                .is_some_and(|p| p.project.as_ref().is_some_and(|x| x.shared))
        });
    shared.then(|| {
        crate::tr!(
            "Projet partagé : cette page est visible par ses membres.",
            "Shared project: its members see this page."
        )
    })
}

/// The reminder's line: the people icon then `text`, in the grey of the « Shared » badge
/// (blue is for actions), level with the top bar's breadcrumb. It wraps in a narrow window.
fn notice_line(ui: &mut egui::Ui, text: &str) {
    let ink = tone(ui.visuals().dark_mode).secondary;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 18,
            right: 12,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (icon, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                super::icons::paint(ui.painter(), icon, Icon::People, ink);
                ui.add(egui::Label::new(RichText::new(text).size(12.5).color(ink)).wrap());
            });
        });
}

impl NotesApp {
    /// The name of the space shown: « Mon espace » keeps the name chosen in the settings.
    pub(super) fn space_name(&self) -> String {
        let id = store::space_id();
        if id == LOCAL {
            let n = self.ws.settings.workspace_name.trim();
            return if n.is_empty() {
                crate::tr!("Mon espace", "My workspace").to_string()
            } else {
                n.to_string()
            };
        }
        space::load()
            .get(&id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| crate::tr!("Espace", "Space").to_string())
    }

    /// Under the page's top bar, outside what scrolls: the reminder that others see this
    /// page. Nothing on a page that stays on this computer.
    pub(super) fn page_members_notice(&self, ui: &mut egui::Ui, page: &str) {
        // The role is only read in a team space: the list of spaces is a file.
        let role = if self.ws.whole_shared {
            space::current().role
        } else {
            String::new()
        };
        let Some(text) = members_notice(&self.ws, page, &role) else {
            return;
        };
        notice_line(ui, text);
    }

    /// Why the space can't be changed right now (an AI or a terminal at work), if so.
    pub(super) fn space_busy(&self) -> Option<String> {
        let runs = self.runs_working();
        if runs == 1 {
            return Some(
                crate::tr!(
                    "une session autonome est en cours",
                    "an autonomous session is running"
                )
                .into(),
            );
        }
        if runs > 1 {
            return Some(crate::trf!(
                "{runs} sessions autonomes sont en cours",
                "{runs} autonomous sessions are running"
            ));
        }
        if self.ai.any() || !self.reviews.is_empty() {
            return Some(
                crate::tr!("une IA est en train de répondre", "an AI is answering").into(),
            );
        }
        if self.sync_run.as_ref().is_some_and(|r| !r.snapshot().2) {
            return Some(
                crate::tr!(
                    "un état des lieux est en cours",
                    "a state-of-play is running"
                )
                .into(),
            );
        }
        let terms = self.terms.iter().filter(|t| !t.exited()).count();
        if terms == 1 {
            return Some(crate::tr!("un terminal est ouvert", "a terminal is open").into());
        }
        if terms > 1 {
            return Some(crate::trf!(
                "{terms} terminaux sont ouverts",
                "{terms} terminals are open"
            ));
        }
        None
    }

    /// Show space `id`: save this one, then load that one with the person's own settings. A
    /// space another window shows stays there: that window comes to the front.
    pub(super) fn switch_space(&mut self, id: &str) {
        if id == store::space_id() || space::load().get(id).is_none() {
            return;
        }
        let Some(held) = windows::hold(id) else {
            windows::ask_front(id, None);
            self.info(crate::tr!(
                "Cet espace est déjà ouvert dans une autre fenêtre : elle passe devant.",
                "This space is already open in another window: it comes to the front."
            ));
            return;
        };
        if let Some(why) = self.space_busy() {
            self.info(crate::trf!(
                "Changement d'espace impossible pour l'instant : {why}. Attendez la fin (ou fermez les terminaux), puis réessayez. Ou ouvrez-le à côté : clic droit sur l'espace, « Ouvrir dans une nouvelle fenêtre ».",
                "Can't change space right now: {why}. Wait for the end (or close the terminals), then try again. Or open it beside: right-click the space, « Open in a new window »."
            ));
            return;
        }
        self.keep_unsorted();
        self.detect_changes();
        // While this space is still the one used: its versions stay in its own folder.
        self.history.flush(&crate::history::dir(), &self.ws);
        self.save_now();
        self.follow_settings(true);
        let live_on = self.ws.settings.collab.live_on;
        self.stop_live();
        if !self.windows.main() {
            // The real-time collaboration left on is the main window's.
            self.ws.settings.collab.live_on = live_on;
        }
        let settings = self.ws.settings.clone();
        self.flush_chats();
        store::use_space(id);
        self.windows.moved(held);
        let path = store::workspace_path();
        let existed = path.exists();
        let mut ws = if existed {
            store::load()
        } else {
            Workspace::default()
        };
        // The person's settings, with that space's own last screen.
        let own = std::mem::replace(&mut ws.settings, settings);
        ws.settings.take_place(&own);
        // A team space: all its pages are the team's (a new one too, made empty here).
        ws.whole_shared = space::current().server().is_some();
        crate::collab::give_documents(&mut ws, None, true);
        self.ws = ws;
        self.warn_newer_data();
        self.known_mtime = store::modified(&path);
        // The space of the next launch is the first window's.
        if !self.windows.beside
            && let Err(e) = space::edit(|l| l.active = id.to_string())
        {
            self.fail(crate::trf!(
                "Espace choisi non retenu pour le prochain lancement : {e}",
                "Chosen space not kept for the next launch: {e}"
            ));
        }
        // Everything that pointed into the other space's pages.
        let first = self
            .ws
            .pages
            .iter()
            .find(|p| !p.trashed && p.parent.is_none())
            .map(|p| p.id.clone());
        self.leave_settings();
        self.view = if first.is_some() {
            View::Page
        } else {
            View::Home
        };
        self.current = first;
        self.trail = Default::default();
        self.expanded.clear();
        self.focus = None;
        self.search_open = false;
        self.inbox_removed.clear();
        self.live_sent.clear();
        self.live_deleted_sent = 0;
        self.chat_sent.clear();
        self.new_project = None;
        self.launch_settings = None;
        self.project_settings = Default::default();
        self.sync_dialog = None;
        self.ai_session = None;
        self.ask = Default::default();
        self.ask_tabs.clear();
        self.ai.proposals.clear();
        self.ai.forget_answers();
        // The new space's conversations are read at the next tick.
        self.ai.chats = None;
        // Before the snapshot: the pages aren't edited by this.
        let taken = crate::skills::picker::take_over(&mut self.ws);
        self.take_snapshot();
        self.dirty_since = taken.then(Instant::now);
        if !existed {
            self.save_now();
        }
        self.start_team();
        let name = self.space_name();
        self.ack(crate::trf!("Espace « {name} »", "Space « {name} »"));
    }

    /// A team space: connect to its server (nothing for a space of this computer).
    pub(super) fn start_team(&mut self) {
        let sp = space::current();
        let Some((url, invite)) = sp.server() else {
            return;
        };
        // Not `stop_live`: the person's live setting of « Mon espace » stays as it is.
        if let Some(l) = self.live.take() {
            l.send(&crate::live::LiveMsg::Bye {
                name: self.my_name(),
            });
        }
        let ctx = self.ctx.clone();
        let wake: crate::live::Wake = std::sync::Arc::new(move || ctx.request_repaint());
        self.live = Some(crate::team::connect(
            &sp.id,
            url,
            invite,
            &self.my_name(),
            self.ws.server_seq,
            wake,
        ));
        self.live_sent.clear();
        self.team_marks.clear();
        self.peers.clear();
    }

    /// Space `s`'s name in a list of spaces. The settings shown are this space's: a space of
    /// this computer, while shown, takes the name chosen in them; another one, its listed name.
    pub(super) fn listed_name(&self, s: &space::Space) -> String {
        if s.is_local() && s.id == store::space_id() {
            let n = self.ws.settings.workspace_name.trim();
            if !n.is_empty() {
                return n.to_string();
            }
        }
        s.name.clone()
    }

    /// The small window of « Nouvel espace… » or « Rejoindre un espace… », while open.
    pub(super) fn space_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.space_dialog.take() else {
            return;
        };
        let dark = ctx.global_style().visuals.dark_mode;
        let (t, lk) = (tone(dark), look(dark));
        let title = match dialog {
            SpaceDialog::New(_) => crate::tr!("Nouvel espace", "New space"),
            SpaceDialog::Join(_) => crate::tr!("Rejoindre un espace", "Join a space"),
        };
        let mut done: Option<DialogEnd> = None;
        let resp = super::style::modal("space-dialog", &lk)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                super::style::modal_title(ui, title, &t);
                ui.add_space(4.0);
                match &mut dialog {
                    SpaceDialog::New(draft) => {
                        let taken = || self.served_space_taken();
                        done = new_space_form(ui, draft, taken, &t, &lk).map(DialogEnd::New);
                    }
                    SpaceDialog::Join(draft) => {
                        done = join_form(ui, draft, &t, &lk);
                        ui.add_space(GROUP_GAP);
                        self.lan_section(ui, &t);
                    }
                }
            });
        if resp.should_close() {
            done.get_or_insert(DialogEnd::Cancel);
        }
        let Some(end) = done else {
            self.space_dialog = Some(dialog);
            return;
        };
        ctx.data_mut(|d| d.remove_temp::<bool>(dialog_focus_id()));
        match (end, dialog) {
            (DialogEnd::New(NewSpaceAction::Create), SpaceDialog::New(made)) => {
                if made.choice == Some(NewReach::Private) {
                    match space::edit(|l| l.add(made.name.trim(), space::SpaceKind::Local)) {
                        Ok(id) => self.switch_space(&id),
                        Err(e) => self.fail(crate::trf!(
                            "Espace non créé : {e}",
                            "Space not created: {e}"
                        )),
                    }
                } else {
                    self.create_shared_space(&made.name);
                }
            }
            (DialogEnd::New(NewSpaceAction::ServerSettings), _) => {
                self.open_settings(SettingsTab::Collab);
            }
            (DialogEnd::Join(invitation), _) => self.join_invitation(invitation),
            _ => {}
        }
    }

    /// Opens the window that makes or joins a space, empty; a space picked is shown.
    pub(super) fn add_space(&mut self, pick: super::space_rail::RailPick) {
        use super::space_rail::RailPick;
        match pick {
            RailPick::Open(id) => self.switch_space(&id),
            RailPick::Window(id) => self.open_space_window(&id),
            RailPick::New => self.space_dialog = Some(SpaceDialog::New(NewSpace::default())),
            RailPick::Join => self.space_dialog = Some(SpaceDialog::Join(Default::default())),
        }
    }

    /// Where the space shown stands with its team's server, in plain words.
    fn server_line(&self) -> &'static str {
        match self.live.as_ref().map(|l| l.status()) {
            Some(s) if s.connected => {
                crate::tr!("Relié au serveur de l'équipe", "Connected to the team's server")
            }
            Some(s) if s.error.is_some() => crate::tr!(
                "Serveur de l'équipe injoignable pour l'instant",
                "The team's server can't be reached for now"
            ),
            Some(_) => crate::tr!(
                "Connexion au serveur de l'équipe…",
                "Connecting to the team's server…"
            ),
            None => crate::tr!(
                "Pas relié au serveur de l'équipe",
                "Not connected to the team's server"
            ),
        }
    }

    /// Export the whole space (the settings' button and the space menu's). The result is kept
    /// in the inbox; a success also pops up, since the menu has closed by then.
    pub(super) fn export_space(&mut self) {
        let r = export_message(&self.ws, &self.export_dir);
        if let Ok(done) = &r {
            self.ack(done.clone());
        }
        self.notice(super::notices::Notice::from_result(r));
    }

    /// Take space `id` off the list, after leaving it if it is the one shown. Its folder
    /// stays on disk (nothing is deleted).
    fn remove_space(&mut self, id: &str) {
        let Some(name) = self.unlist_space(id) else {
            return;
        };
        self.ack(crate::trf!(
            "Espace « {name} » retiré de la liste ; ses fichiers restent dans {}",
            "Space « {name} » taken off the list; its files stay in {}",
            space::dir_of(id).display()
        ));
    }

    /// Delete space `id` from this computer: off the list, then its files, for good.
    pub(super) fn delete_space(&mut self, id: &str) {
        // Off the list first: its files only go once nothing opens it any more.
        let Some(name) = self.unlist_space(id) else {
            return;
        };
        match space::delete_files(id) {
            Ok(()) => self.ack(crate::trf!(
                "Espace « {name} » supprimé de cet ordinateur.",
                "Space « {name} » deleted from this computer."
            )),
            Err(e) => self.fail(crate::trf!(
                "Espace « {name} » retiré de la liste, mais ses fichiers n'ont pas tous été effacés ({e}). Dossier : {}",
                "Space « {name} » taken off the list, but not all its files were deleted ({e}). Folder: {}",
                space::dir_of(id).display()
            )),
        }
    }

    /// Take space `id` off the list, going back to « Mon espace » first when it is shown.
    /// Its name once done; None when refused or not saved (and said so).
    fn unlist_space(&mut self, id: &str) -> Option<String> {
        if id == LOCAL {
            return None;
        }
        if store::space_id() == id {
            if windows::hold(LOCAL).is_none() {
                self.info(crate::tr!(
                    "« Mon espace » est ouvert dans une autre fenêtre, et celle-ci doit y revenir : fermez l'autre, puis réessayez.",
                    "« My workspace » is open in another window, and this one must go back to it: close the other one, then try again."
                ));
                return None;
            }
            self.switch_space(LOCAL);
            if store::space_id() == id {
                return None; // refused (an AI at work): said by `switch_space`
            }
        }
        let name = space::load().get(id)?.name.clone();
        match space::edit(|l| l.remove(id)) {
            Ok(_) => Some(name),
            Err(e) => {
                self.fail(crate::trf!(
                    "Espace non retiré : {e}",
                    "Space not removed: {e}"
                ));
                None
            }
        }
    }
}

/// Is the person's own AI `key` ticked in « IA autorisées »: allowed there. `allowed` empty
/// means all of them (`Space::allowed_ai`).
fn ai_ticked(allowed: &[String], key: &str) -> bool {
    allowed.is_empty() || allowed.iter().any(|k| k == key)
}

/// `allowed` once AI `key` is ticked (`on`) or unticked, in `Ai::ALL`'s order: empty again
/// once every AI is ticked; None when none is left (no AI may work there).
fn tick_ai(allowed: &[String], key: &str, on: bool) -> Option<Vec<String>> {
    let all: Vec<&str> = crate::setup::Ai::ALL.iter().map(|a| a.key()).collect();
    let now: Vec<String> = all
        .iter()
        .filter(|k| if **k == key { on } else { ai_ticked(allowed, k) })
        .map(|k| k.to_string())
        .collect();
    if now.is_empty() {
        None
    } else if now.len() == all.len() {
        Some(vec![])
    } else {
        Some(now)
    }
}

/// The small window opened from the space's menu, with what is typed in it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SpaceDialog {
    New(NewSpace),
    /// The invitation being pasted.
    Join(JoinDraft),
}

/// The invitation link being pasted, and the code that opens a sealed one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct JoinDraft {
    link: String,
    code: String,
}

/// How the window of a new space or of a link was left.
enum DialogEnd {
    Cancel,
    New(NewSpaceAction),
    Join(crate::invite::Invitation),
}

/// The space being made in « Nouvel espace… ».
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct NewSpace {
    name: String,
    /// Who will see it: nothing until the person says.
    choice: Option<NewReach>,
}

#[derive(Clone, Debug, PartialEq)]
enum NewReach {
    Private,
    /// `taken`: the shared space this computer already serves, which leaves no room for
    /// another one. Asked once, when « Shared » is ticked.
    Shared {
        taken: Option<String>,
    },
}

impl NewSpace {
    fn ready(&self) -> bool {
        !self.name.trim().is_empty()
            && matches!(
                self.choice,
                Some(NewReach::Private | NewReach::Shared { taken: None })
            )
    }
}

/// What to do once the new space's window was used.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NewSpaceAction {
    Create,
    /// To the settings of the server that already serves a space.
    ServerSettings,
    Cancel,
}

/// Remembers that the window's field got the focus when it opened.
fn dialog_focus_id() -> egui::Id {
    egui::Id::unique("space-dialog-focused")
}

/// The field `r` takes the keyboard once, when its window opens: the person types at once,
/// and a later click elsewhere keeps its focus.
fn focus_once(ui: &egui::Ui, r: &egui::Response) {
    if !ui.data(|d| d.get_temp::<bool>(dialog_focus_id()).unwrap_or(false)) {
        r.request_focus();
        ui.data_mut(|d| d.insert_temp(dialog_focus_id(), true));
    }
}

/// A field's name above it, in grey; its id names the field for screen readers.
fn field_label(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Id {
    ui.label(
        RichText::new(text)
            .size(super::style::SMALL)
            .color(t.secondary),
    )
    .id
}

/// The window's buttons, on the right: « Annuler » then its main one (greyed out until
/// `ready`). True when the main one is clicked, false for « Annuler », None otherwise.
fn dialog_buttons(ui: &mut egui::Ui, main: &str, ready: bool) -> Option<bool> {
    ui.add_space(6.0);
    let row = egui::vec2(ui.available_width(), super::style::BUTTON_H);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if ui
            .add_enabled_ui(ready, |ui| super::style::primary(ui, main))
            .inner
            .clicked()
        {
            return Some(true);
        }
        super::style::quiet(ui, crate::tr!("Annuler", "Cancel"))
            .clicked()
            .then_some(false)
    })
    .inner
}

/// « Rejoindre un espace »: the invitation link, the code of a sealed one, what is wrong
/// with them, and « Rejoindre ».
fn join_form(ui: &mut egui::Ui, draft: &mut JoinDraft, t: &Tone, lk: &Look) -> Option<DialogEnd> {
    let JoinDraft { link, code } = draft;
    let wrong = |ui: &mut egui::Ui, text: &str| {
        ui.label(
            RichText::new(text)
                .size(super::style::SMALL)
                .color(super::style::RED),
        );
    };
    let label = field_label(
        ui,
        crate::tr!("Lien d'invitation", "Invitation link"),
        t,
    );
    let r = ui
        .add(field(
            link,
            crate::tr!("Collez le lien reçu…", "Paste the link you got…"),
            ui.available_width(),
            t,
            lk,
        ))
        .labelled_by(label);
    focus_once(ui, &r);
    let mut parsed = crate::invite::parse(link);
    let mut enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if !link.trim().is_empty() && parsed.is_none() {
        wrong(
            ui,
            crate::tr!(
                "Collez le lien d'invitation en entier.",
                "Paste the whole invitation link."
            ),
        );
    }
    if let Some(crate::invite::Invitation::Sealed(sealed)) = &parsed {
        let label = field_label(ui, crate::tr!("Code de l'invitation", "Invitation code"), t);
        let r = ui
            .add(field(
                code,
                crate::tr!("Donné par la personne qui invite", "Given by the person who invites"),
                ui.available_width(),
                t,
                lk,
            ))
            .labelled_by(label);
        enter |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let opened = crate::invite::open(sealed, code);
        if opened.is_none() && crate::invite::whole_code(code) {
            wrong(
                ui,
                crate::tr!(
                    "Ce code n'ouvre pas ce lien.",
                    "This code doesn't open this link."
                ),
            );
        }
        parsed = opened;
    }
    if matches!(parsed, Some(crate::invite::Invitation::Live { .. })) {
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Vos projets déjà partagés seront visibles des personnes reliées.",
                    "Your already shared projects will be visible to the people connected."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
    }
    match dialog_buttons(ui, crate::tr!("Rejoindre", "Join"), parsed.is_some()) {
        Some(false) => Some(DialogEnd::Cancel),
        Some(true) => parsed.map(DialogEnd::Join),
        None if enter => parsed.map(DialogEnd::Join),
        None => None,
    }
}

/// The line that warns about a choice: an orange dot, then `text` in the body's ink (not a
/// grey footnote).
pub(super) fn warning_line(ui: &mut egui::Ui, text: &str, t: &Tone) {
    dot_line(ui, text, t.text);
}

/// An orange dot, then `text` in `ink`: `warning_line`, or a quieter note in the
/// secondary ink (« Peut-être périmé » over a project's state of play).
pub(super) fn dot_line(ui: &mut egui::Ui, text: &str, ink: egui::Color32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(dot.center(), 3.5, super::style::ORANGE);
        ui.add(egui::Label::new(RichText::new(text).size(super::style::SMALL).color(ink)).wrap());
    });
}

/// « Nouvel espace »: its name, then private or shared with what each means, the warning of
/// a shared space, and « Créer » (« Créer et partager » for a shared one). `taken` is asked
/// when « Partagé » is chosen.
fn new_space_form(
    ui: &mut egui::Ui,
    draft: &mut NewSpace,
    taken: impl FnOnce() -> Option<String>,
    t: &Tone,
    lk: &Look,
) -> Option<NewSpaceAction> {
    let label = field_label(ui, crate::tr!("Nom", "Name"), t);
    let r = ui
        .add(field(
            &mut draft.name,
            crate::tr!("Par exemple : Projet client", "For example: Client project"),
            ui.available_width(),
            t,
            lk,
        ))
        .labelled_by(label);
    focus_once(ui, &r);
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(GROUP_GAP);
    field_label(ui, crate::tr!("Qui le verra ?", "Who will see it?"), t);
    let private = draft.choice == Some(NewReach::Private);
    let shared = matches!(draft.choice, Some(NewReach::Shared { .. }));
    let choice = |ui: &mut egui::Ui, on: bool, name: &str, said: &str| {
        let clicked = ui.radio(on, name).clicked();
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 24,
                ..egui::Margin::ZERO
            })
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(said)
                            .size(super::style::SMALL)
                            .color(t.secondary),
                    )
                    .wrap(),
                );
            });
        clicked
    };
    if choice(
        ui,
        private,
        Reach::Private.badge(),
        crate::tr!("Sur cet ordinateur seulement.", "On this computer only."),
    ) {
        draft.choice = Some(NewReach::Private);
    }
    if choice(
        ui,
        shared,
        Reach::Team.badge(),
        crate::tr!(
            "Pour les membres que vous inviterez.",
            "For the members you invite."
        ),
    ) && !shared
    {
        draft.choice = Some(NewReach::Shared { taken: taken() });
    }
    let mut action = None;
    match &draft.choice {
        Some(NewReach::Shared { taken: None }) => {
            ui.add_space(4.0);
            warning_line(
                ui,
                crate::tr!(
                    "Les ordinateurs de votre réseau pourront s'y connecter, sans chiffrement : à utiliser chez vous ou au bureau.",
                    "Computers on your network will be able to connect to it, without encryption: use it at home or at the office."
                ),
                t,
            );
        }
        Some(NewReach::Shared { taken: Some(other) }) => {
            ui.add_space(4.0);
            warning_line(
                ui,
                &crate::trf!(
                    "Cet ordinateur sert déjà l'espace partagé « {other} » : il n'en sert qu'un.",
                    "This computer already serves the shared space « {other} »: it serves only one."
                ),
                t,
            );
            if super::style::secondary(
                ui,
                crate::tr!("Paramètres du serveur…", "Server settings…"),
            )
            .clicked()
            {
                action = Some(NewSpaceAction::ServerSettings);
            }
        }
        _ => {}
    }
    let main = if shared {
        crate::tr!("Créer et partager", "Create and share")
    } else {
        crate::tr!("Créer", "Create")
    };
    let ready = draft.ready();
    match dialog_buttons(ui, main, ready) {
        Some(true) => Some(NewSpaceAction::Create),
        Some(false) => Some(NewSpaceAction::Cancel),
        None if enter && ready => Some(NewSpaceAction::Create),
        None => action,
    }
}

/// Export every page of `ws` into `dir`, and say what happened: how many pages and in
/// which folder, or why not.
fn export_message(ws: &Workspace, dir: &str) -> Result<String, String> {
    store::export_all(ws, std::path::Path::new(dir))
        .map(|e| match e.pages {
            0 => crate::trf!(
                "Aucune page à exporter dans {}",
                "No page to export to {}",
                e.dir.display()
            ),
            1 => crate::trf!(
                "1 page exportée dans {}",
                "1 page exported to {}",
                e.dir.display()
            ),
            n => crate::trf!(
                "{n} pages exportées dans {}",
                "{n} pages exported to {}",
                e.dir.display()
            ),
        })
        .map_err(|e| crate::trf!("Export impossible : {e}", "Export failed: {e}"))
}

/// Drafts of the administration window, kept between frames.
#[derive(Clone, Default)]
struct AdminDraft {
    invite_role: Option<crate::team::Role>,
    ai_name: String,
    ai_tool: String,
    ai_url: String,
    ai_model: String,
    /// Per AI: the key being typed, and the quota.
    keys: std::collections::HashMap<String, String>,
    quotas: std::collections::HashMap<String, String>,
    name: Option<String>,
}

impl NotesApp {
    /// Ask the team server for something (administrators only; it checks).
    pub(super) fn send_admin(&mut self, op: crate::team::AdminOp) {
        match &self.live {
            Some(l) if l.status().connected => l.send(&crate::live::LiveMsg::Admin {
                req: serde_json::to_value(op).unwrap_or_default(),
            }),
            _ => self.fail(crate::tr!(
                "Pas relié au serveur de l'espace.",
                "Not connected to the space's server."
            )),
        }
    }

    /// The administration window of a team space: members, invitations, the space's AIs.
    pub(super) fn team_admin_window(&mut self, ctx: &egui::Context) {
        use crate::team::{AdminOp, Role};
        if !self.admin_open {
            return;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let (t, lk) = (tone(dark), look(dark));
        let key = egui::Id::unique("team-admin-draft");
        let mut d: AdminDraft = ctx.data(|x| x.get_temp(key)).unwrap_or_default();
        let view = self.team_admin.clone().unwrap_or_default();
        let mut ops: Vec<AdminOp> = vec![];
        let mut close = false;
        let roles = Role::ALL;
        let role_names: Vec<&str> = roles.iter().map(|r| r.label()).collect();
        let role_index = |r: Role| roles.iter().position(|x| *x == r).unwrap_or(1);
        // A section's title: the app's card titles, not egui's bold.
        let section = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(14.0);
            ui.label(RichText::new(text).font(semibold(14.0)).color(t.text));
        };
        let small = |text: String| RichText::new(text).size(super::style::SMALL).color(t.secondary);
        let resp = super::style::modal("team-admin", &lk).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            let title = crate::trf!("Administrer « {} »", "Manage « {} »", view.name);
            super::style::modal_title(ui, &title, &t);
            egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                // The space.
                section(ui, crate::tr!("Espace", "Space"));
                let mut name = d.name.clone().unwrap_or_else(|| view.name.clone());
                ui.horizontal(|ui| {
                    ui.add(field(&mut name, "", 260.0, &t, &lk));
                    if ui
                        .add_enabled_ui(
                            !name.trim().is_empty() && name.trim() != view.name,
                            |ui| super::style::secondary(ui, crate::tr!("Renommer", "Rename")),
                        )
                        .inner
                        .clicked()
                    {
                        ops.push(AdminOp::Rename {
                            name: name.trim().to_string(),
                        });
                    }
                });
                // Kept only once changed: until the server's answer, the name is unknown.
                d.name = (name != view.name).then_some(name);
                let mut rule = view.rule;
                ui.horizontal(|ui| {
                    ui.label(small(crate::tr!("IA autorisées :", "AIs allowed:").into()));
                    ui.radio_value(&mut rule, crate::space::AiRule::Free, crate::tr!("leurs IA", "their AIs"));
                    ui.radio_value(
                        &mut rule,
                        crate::space::AiRule::SpaceOnly,
                        crate::tr!("celles de l'espace", "the space's"),
                    );
                    ui.radio_value(&mut rule, crate::space::AiRule::NoAi, crate::tr!("aucune", "none"));
                });
                if rule != view.rule {
                    ops.push(AdminOp::Rule {
                        rule,
                        allowed: view.allowed.clone(),
                    });
                }

                // Members.
                section(ui, crate::tr!("Membres", "Members"));
                egui::Grid::new("admin-members")
                    .spacing(egui::vec2(10.0, 8.0))
                    .show(ui, |ui| {
                    for m in &view.members {
                        let mut label = m.name.clone();
                        if m.me {
                            label.push_str(crate::tr!(" (vous)", " (you)"));
                        }
                        // The key tells two members of the same name apart: on hover only.
                        ui.label(if m.revoked {
                            RichText::new(label).strikethrough().color(t.tertiary)
                        } else {
                            RichText::new(label).color(t.text)
                        })
                        .on_hover_text(crate::trf!(
                            "Clé de cet ordinateur : {}…",
                            "This computer's key: {}…",
                            &m.key[..12.min(m.key.len())]
                        ));
                        ui.add_enabled_ui(!m.me && !m.revoked, |ui| {
                            let id = format!("role-{}", m.key);
                            if let Some(i) =
                                super::settings::dropdown(ui, &id, &role_names, role_index(m.role), &t, &lk)
                                && roles[i] != m.role
                            {
                                ops.push(AdminOp::SetRole {
                                    key: m.key.clone(),
                                    role: roles[i],
                                });
                            }
                        });
                        if !m.revoked
                            && super::style::quiet(ui, crate::tr!("Nouveau jeton", "New token"))
                                .on_hover_text(crate::tr!(
                                    "Régénère le jeton relais de ce membre : l'ancien ne marche plus, le nouveau lui arrive à sa prochaine connexion",
                                    "Renews this member's relay token: the old one stops working, the new one reaches them at their next connection"
                                ))
                                .clicked()
                        {
                            ops.push(AdminOp::RenewToken { key: m.key.clone() });
                        } else if m.revoked {
                            ui.label("");
                        }
                        if !m.me {
                            if m.revoked {
                                if super::style::secondary(ui, crate::tr!("Réintégrer", "Restore")).clicked() {
                                    ops.push(AdminOp::Restore { key: m.key.clone() });
                                }
                            } else if ui
                                .button(RichText::new(crate::tr!("Retirer", "Remove")).color(super::style::RED))
                                .clicked()
                            {
                                ops.push(AdminOp::Revoke { key: m.key.clone() });
                            }
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    let r = d.invite_role.unwrap_or(Role::Member);
                    ui.label(small(crate::tr!("Inviter comme", "Invite as").into()));
                    if let Some(i) = super::settings::dropdown(ui, "invite-role", &role_names, role_index(r), &t, &lk) {
                        d.invite_role = Some(roles[i]);
                    }
                    if super::style::secondary(
                        ui,
                        crate::tr!("Créer une invitation (copiée)", "Create an invitation (copied)"),
                    )
                    .clicked()
                    {
                        ops.push(AdminOp::Invite { role: r });
                    }
                });

                // The space's AIs.
                section(ui, crate::tr!("IA de l'espace", "The space's AIs"));
                ui.add(
                    egui::Label::new(small(crate::tr!(
                        "Les membres passent par ce serveur : ils ne voient jamais la clé, et un membre retiré est coupé aussitôt.",
                        "Members go through this server: they never see the key, and a removed member is cut off at once."
                    ).into()))
                    .wrap(),
                );
                let tool_label = |key: &str| {
                    crate::setup::Ai::ALL
                        .into_iter()
                        .find(|x| x.key() == key)
                        .map(|x| x.label().to_string())
                        .unwrap_or_else(|| key.to_string())
                };
                for a in &view.ais {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&a.name).font(semibold(14.0)).color(t.text));
                        let model = if a.model.is_empty() { "—" } else { &a.model };
                        ui.label(small(format!("{} · {} · {model}", tool_label(&a.tool), a.base_url)));
                        if ui
                            .small_button(RichText::new(crate::tr!("Supprimer", "Delete")).color(super::style::RED))
                            .clicked()
                        {
                            ops.push(AdminOp::RemoveAi { name: a.name.clone() });
                        }
                    });
                    ui.horizontal(|ui| {
                        let keys = match a.keys {
                            0 => crate::tr!("Aucune clé", "No key").to_string(),
                            1 => crate::tr!("1 clé", "1 key").to_string(),
                            n => crate::trf!("{n} clés", "{n} keys"),
                        };
                        ui.label(small(keys));
                        let k = d.keys.entry(a.name.clone()).or_default();
                        ui.add(
                            field(
                                k,
                                crate::tr!("clé de l'entreprise, pour tous", "company key, for everyone"),
                                200.0,
                                &t,
                                &lk,
                            )
                            .password(true),
                        );
                        if ui
                            .add_enabled_ui(!k.trim().is_empty(), |ui| {
                                super::style::secondary(ui, crate::tr!("Enregistrer", "Save"))
                            })
                            .inner
                            .clicked()
                        {
                            ops.push(AdminOp::SetKey {
                                ai: a.name.clone(),
                                member: "*".into(),
                                key: k.trim().to_string(),
                            });
                            k.clear();
                        }
                        let q = d
                            .quotas
                            .entry(a.name.clone())
                            .or_insert_with(|| a.quota.to_string());
                        ui.label(small(crate::tr!("Appels par jour", "Calls per day").into()));
                        ui.add(field(q, "", 50.0, &t, &lk));
                        if let Ok(n) = q.trim().parse::<u64>()
                            && n != a.quota
                            && super::style::secondary(ui, crate::tr!("Enregistrer", "Save"))
                                .clicked()
                        {
                            ops.push(AdminOp::Quota {
                                ai: a.name.clone(),
                                per_day: n,
                            });
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.add(field(&mut d.ai_name, crate::tr!("Nom", "Name"), 100.0, &t, &lk));
                    if d.ai_tool.is_empty() {
                        d.ai_tool = "claude-code".into();
                    }
                    // Named as everywhere else in the app; the key is what the server keeps.
                    let tools = ["claude-code", "codex"];
                    let tool_names: Vec<String> = tools.iter().map(|k| tool_label(k)).collect();
                    let tool_names: Vec<&str> = tool_names.iter().map(String::as_str).collect();
                    let at = tools.iter().position(|k| *k == d.ai_tool).unwrap_or(0);
                    if let Some(i) = super::settings::dropdown(ui, "ai-tool", &tool_names, at, &t, &lk) {
                        d.ai_tool = tools[i].to_string();
                    }
                    ui.add(field(&mut d.ai_url, "https://…", 150.0, &t, &lk));
                    ui.add(field(&mut d.ai_model, crate::tr!("Modèle", "Model"), 80.0, &t, &lk));
                    if super::style::secondary(ui, crate::tr!("Ajouter", "Add")).clicked() {
                        ops.push(AdminOp::AddAi {
                            ai: crate::space::SpaceAi {
                                name: d.ai_name.trim().to_string(),
                                tool: d.ai_tool.clone(),
                                base_url: d.ai_url.trim().to_string(),
                                model: d.ai_model.trim().to_string(),
                                ..Default::default()
                            },
                        });
                        d.ai_name.clear();
                        d.ai_url.clear();
                        d.ai_model.clear();
                    }
                });
                if !view.today.is_empty() {
                    section(ui, crate::tr!("Appels aujourd'hui", "Calls today"));
                    for (who, ai, n) in &view.today {
                        ui.label(small(format!("{who} · {ai} · {n}")));
                    }
                }
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Les changements atteignent les membres à leur prochaine connexion (un membre retiré : dans les secondes).",
                            "Changes reach members at their next connection (a removed member: within seconds)."
                        ))
                        .size(11.5)
                        .color(t.tertiary),
                    )
                    .wrap(),
                );
            });
            ui.add_space(6.0);
            let row = egui::vec2(ui.available_width(), super::style::BUTTON_H);
            ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if super::style::secondary(ui, crate::tr!("Fermer", "Close")).clicked() {
                    close = true;
                }
                if super::style::quiet(ui, crate::tr!("Actualiser", "Refresh")).clicked() {
                    ops.push(AdminOp::List);
                }
            });
        });
        if resp.should_close() {
            close = true;
        }
        ctx.data_mut(|x| x.insert_temp(key, d));
        for op in ops {
            self.send_admin(op);
        }
        if close {
            self.admin_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_sealed_invitation_is_joined_once_its_code_is_typed() {
        type S = (bool, JoinDraft, Option<crate::invite::Invitation>);
        let code = crate::invite::new_code();
        let plain = "ws://192.168.1.20:7879/?invitation=0123456789abcdef0123456789abcdef";
        let link = crate::invite::seal(plain, &code).unwrap();
        let mut h = Harness::builder().with_size([420.0, 300.0]).build_ui_state(
            |ui, s: &mut S| {
                if !s.0 {
                    return;
                }
                let (t, lk) = (tone(false), look(false));
                if let Some(DialogEnd::Join(i)) = join_form(ui, &mut s.1, &t, &lk) {
                    s.2 = Some(i);
                }
            },
            (false, JoinDraft { link: plain.into(), code: String::new() }, None),
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().0 = true;
        h.run();
        // A plain link needs no code.
        assert!(h.query_by_label("Code de l'invitation").is_none());
        h.state_mut().1.link = link;
        h.run();
        h.get_by_label("Code de l'invitation");
        h.get_by_label("Rejoindre").click();
        h.run();
        assert_eq!(h.state().2, None, "no code yet");
        assert!(h.query_by_label("Ce code n'ouvre pas ce lien.").is_none());
        h.state_mut().1.code = crate::invite::new_code();
        h.run();
        h.get_by_label("Ce code n'ouvre pas ce lien.");
        h.state_mut().1.code = code;
        h.run();
        h.get_by_label("Rejoindre").click();
        h.run();
        assert_eq!(h.state().2, crate::invite::parse(plain));
    }

    #[test]
    fn a_new_space_is_made_only_once_said_private_or_shared() {
        struct New {
            draft: NewSpace,
            taken: Option<String>,
            actions: Vec<NewSpaceAction>,
            /// The main button's semibold is drawn once the app's fonts are in.
            draw: bool,
        }
        let mut h = Harness::builder().with_size([500.0, 500.0]).build_ui_state(
            |ui, s: &mut New| {
                if !s.draw {
                    return;
                }
                ui.allocate_ui(egui::vec2(380.0, 400.0), |ui| {
                    ui.set_max_width(380.0);
                    let dark = ui.visuals().dark_mode;
                    let (t, lk) = (tone(dark), look(dark));
                    let taken = s.taken.clone();
                    s.actions
                        .extend(new_space_form(ui, &mut s.draft, || taken, &t, &lk));
                });
            },
            New {
                draft: NewSpace::default(),
                taken: None,
                actions: vec![],
                draw: false,
            },
        );
        let (private, shared) = (Reach::Private.badge(), Reach::Team.badge());
        let create = crate::tr!("Créer", "Create");
        let create_shared = crate::tr!("Créer et partager", "Create and share");
        let warning = crate::tr!("sans chiffrement", "without encryption");
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h.run();
        // The buttons' row doesn't stretch the window down to the screen's bottom.
        let bottom = h.get_by_label(create).rect().bottom();
        assert!(bottom < 300.0, "{bottom}");
        // No name yet: « Create » does nothing, even once a choice is made.
        h.get_by_label(private).click();
        h.run();
        h.get_by_label(create).click();
        h.run();
        assert!(h.state().actions.is_empty());
        h.state_mut().draft = NewSpace {
            name: "Atelier".into(),
            choice: None,
        };
        h.run();
        // Named, nothing chosen: neither box ticked, « Create » does nothing.
        h.get_by_label(create).click();
        h.run();
        assert!(h.state().actions.is_empty());
        h.get_by_label(private).click();
        h.run();
        assert_eq!(h.state().draft.choice, Some(NewReach::Private));
        assert!(h.query_by_label_contains(warning).is_none());
        h.get_by_label(create).click();
        h.run();
        assert_eq!(h.state().actions, [NewSpaceAction::Create]);

        // Shared: the warning in plain words, and the button says it shares.
        h.state_mut().actions.clear();
        h.get_by_label(shared).click();
        h.run();
        assert_eq!(
            h.state().draft.choice,
            Some(NewReach::Shared { taken: None })
        );
        h.get_by_label_contains(warning);
        assert!(h.query_by_label(create).is_none());
        h.get_by_label(create_shared).click();
        h.run();
        assert_eq!(h.state().actions, [NewSpaceAction::Create]);

        // A computer that already serves a space: no other one, only the way to settings.
        h.state_mut().actions.clear();
        h.state_mut().draft.choice = None;
        h.state_mut().taken = Some("Équipe".into());
        h.run();
        h.get_by_label(shared).click();
        h.run();
        h.get_by_label(create_shared).click();
        h.run();
        assert!(h.state().actions.is_empty());
        h.get_by_label(crate::tr!("Paramètres du serveur…", "Server settings…"))
            .click();
        h.run();
        assert_eq!(h.state().actions, [NewSpaceAction::ServerSettings]);

        h.state_mut().actions.clear();
        h.get_by_label(crate::tr!("Annuler", "Cancel")).click();
        h.run();
        assert_eq!(h.state().actions, [NewSpaceAction::Cancel]);
    }

    #[test]
    fn a_tick_is_an_ai_allowed() {
        let keys: Vec<&str> = crate::setup::Ai::ALL.iter().map(|a| a.key()).collect();
        let (first, second) = (keys[0], keys[1]);
        // Nothing in the file: all allowed, all ticked.
        assert!(keys.iter().all(|k| ai_ticked(&[], k)));
        // Unticking one keeps all the others, instead of allowing it alone.
        let without = tick_ai(&[], first, false).unwrap();
        assert_eq!(without.len(), keys.len() - 1);
        assert!(!ai_ticked(&without, first));
        assert!(ai_ticked(&without, second));
        // Ticking it again: all of them, written as an empty list as before.
        assert_eq!(tick_ai(&without, first, true), Some(vec![]));
        // Unticking the last one left: no AI.
        let only = vec![first.to_string()];
        assert_eq!(tick_ai(&only, first, false), None);
    }

    #[test]
    fn only_a_page_others_see_says_so() {
        let mut ws = Workspace::default();
        let project = ws.create_page("Projet", None);
        ws.page_mut(&project).unwrap().project = Some(Default::default());
        let under = ws.create_page("Notes", Some(project.clone()));
        let apart = ws.create_page("Journal", None);
        ws.settings.collab.connector = ConnectorKind::Live;
        assert_eq!(members_notice(&ws, &project, ""), None);
        ws.page_mut(&project)
            .unwrap()
            .project
            .as_mut()
            .unwrap()
            .shared = true;
        assert!(members_notice(&ws, &project, "").is_some());
        assert!(members_notice(&ws, &under, "").is_some());
        assert_eq!(members_notice(&ws, &apart, ""), None);
        // Shared, but no way to reach anyone was set up.
        ws.settings.collab.connector = ConnectorKind::None;
        assert_eq!(members_notice(&ws, &under, ""), None);

        // A team space: every page, except what a reader sees.
        ws.whole_shared = true;
        assert!(members_notice(&ws, &apart, "admin").is_some());
        assert!(members_notice(&ws, &apart, "member").is_some());
        assert_eq!(members_notice(&ws, &apart, "reader"), None);
    }

    #[test]
    fn the_export_says_where_it_went_or_why_not() {
        let root =
            std::env::temp_dir().join(format!("orchestra-export-msg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("export");
        let said = export_message(&Workspace::default(), &out.display().to_string()).unwrap();
        assert!(said.contains(&out.display().to_string()), "{said}");
        assert!(out.is_dir());
        // A file where the folder should go.
        let file = root.join("fichier");
        std::fs::write(&file, "x").unwrap();
        assert!(export_message(&Workspace::default(), &file.display().to_string()).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    // On the Mac only: the placement is set for its font.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_gear_is_level_with_its_label() {
        // The Mac's pixel density; capitals, then small letters with nothing above or below.
        for words in ["HHHH", "xxxx"] {
            let mut h = Harness::builder()
                .with_size([300.0, 100.0])
                .with_pixels_per_point(2.0)
                .build_ui_state(
                    move |ui, draw: &mut bool| {
                        if !*draw {
                            return;
                        }
                        let t = tone(ui.visuals().dark_mode);
                        menu_item(ui, Some(Icon::Gear), words, false, &t);
                    },
                    false,
                );
            setup_style(&h.ctx);
            setup_fonts(&h.ctx);
            h.run();
            *h.state_mut() = true;
            h.run();
            let (mut gear, mut text) = (None, None);
            for s in &h.output().shapes {
                if let egui::Shape::Circle(c) = &s.shape {
                    gear = Some(c.center.y);
                }
                ink(&s.shape, words, &mut text);
            }
            let off = gear.expect("gear not painted") - text.expect("label not painted").center().y;
            assert!(off.abs() <= 0.75, "{words}: {off}");
        }
    }

    /// Where the glyphs of the text reading `words` are painted.
    fn ink(shape: &egui::Shape, words: &str, out: &mut Option<egui::Rect>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| ink(s, words, out)),
            egui::Shape::Text(s) if s.galley.job.text == words => {
                *out = Some(s.galley.mesh_bounds.translate(s.pos.to_vec2()));
            }
            _ => {}
        }
    }
}
