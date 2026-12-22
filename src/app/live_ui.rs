//! Real-time collaboration in the window: start or stop the connection, merge what others send,
//! send what changed here (pages edited in the window, by the AI through MCP or by an import),
//! and show who is on which page.

use super::*;
use crate::live::{self, LiveMsg};
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Peer {
    pub page: Option<String>,
    pub seen: Instant,
    /// The shared project they are in, and whether an AI works on it at their place.
    pub project: Option<String>,
    pub ai: bool,
    /// A team space: the block their caret is in, and where (`crdt::caret_mark`).
    pub block: Option<String>,
    pub caret: Option<String>,
}

/// Where the carets of the others are on the page shown: (page, [(block, character, name)]).
/// Set by `live_tick`, drawn by `blocks_view`.
pub fn remote_carets_key() -> egui::Id {
    egui::Id::unique("remote-carets")
}

/// Where this person's caret is: (page, block, character). Set by `blocks_view` while a block
/// has the focus, read (and cleared) by `live_tick`.
pub fn my_caret_key() -> egui::Id {
    egui::Id::unique("my-caret")
}

/// A click on someone's face asks the view to go where they write: (page, name). Set by
/// `jump_to_peer`, used up by `blocks_view` in the same frame.
pub fn jump_key() -> egui::Id {
    egui::Id::unique("jump-to-caret")
}

/// Where someone writes on `page`: (block, character). None when they are on another page,
/// out of the text, or in a block that hasn't arrived here.
fn writing_place(page: &Page, peer: &Peer) -> Option<(String, usize)> {
    if peer.page.as_deref() != Some(page.id.as_str()) {
        return None;
    }
    let bid = peer.block.as_ref()?;
    let b = page.blocks.iter().find(|b| &b.id == bid)?;
    let at = crate::crdt::caret_pos(b, peer.caret.as_ref()?)?;
    Some((bid.clone(), at))
}

/// Brings the view to `caret`, in the middle when the page is long enough.
pub fn scroll_to_caret(ui: &egui::Ui, caret: egui::Rect) {
    ui.scroll_to_rect(caret, Some(egui::Align::Center));
}

/// A stable colour per name, from the tag palette.
pub fn peer_color(name: &str) -> Color32 {
    const COLORS: [[u8; 3]; 8] = [
        [35, 131, 226],
        [221, 0, 129],
        [217, 115, 13],
        [68, 131, 97],
        [144, 101, 176],
        [212, 76, 71],
        [203, 145, 47],
        [51, 126, 169],
    ];
    let h = name
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let c = COLORS[(h as usize) % COLORS.len()];
    Color32::from_rgb(c[0], c[1], c[2])
}

impl NotesApp {
    pub(super) fn my_name(&self) -> String {
        let a = self.ws.settings.collab.author.trim();
        if !a.is_empty() {
            return a.to_string();
        }
        std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "Moi".into())
    }

    pub(super) fn start_live(&mut self) {
        self.stop_live();
        if self.ws.settings.collab.live_code.trim().is_empty() {
            self.ws.settings.collab.live_code = super::invite_ui::new_code();
        }
        let code = self.ws.settings.collab.live_code.trim().to_string();
        let ctx = self.ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx.request_repaint());
        let c = &self.ws.settings.collab;
        if c.live_host {
            let port = super::invite_ui::host_port(c);
            let name = self.my_name();
            match live::host(port, &code, wake) {
                Ok(mut l) => {
                    l.announce(name);
                    self.info(crate::trf!(
                        "En direct : hébergé à l'adresse {}",
                        "Live: hosted at {}",
                        l.status().address
                    ));
                    self.live = Some(l);
                }
                Err(e) => {
                    self.fail(crate::trf!(
                        "Impossible d'héberger sur le port {port} : {e}",
                        "Couldn't host on port {port}: {e}"
                    ));
                    return;
                }
            }
        } else {
            if c.live_address.trim().is_empty() {
                self.fail(crate::tr!(
                    "Indiquez l'adresse de l'hôte.",
                    "Enter the host's address."
                ));
                return;
            }
            let name = self.my_name();
            self.live = Some(live::join(&c.live_address, &name, &code, wake));
        }
        self.ws.settings.collab.live_on = true;
        self.live_sent.clear();
        self.peers.clear();
    }

    pub(super) fn stop_live(&mut self) {
        if let Some(l) = self.live.take() {
            l.send(&LiveMsg::Bye {
                name: self.my_name(),
            });
        }
        self.ws.settings.collab.live_on = false;
        self.peers.clear();
    }

    /// A message leaves for a team server: note when, to know what its acknowledgement
    /// covers (see `LiveMsg::Synced`).
    fn team_mark(&mut self) {
        if self.ws.whole_shared {
            self.team_marks.push_back(crate::model::now_ms());
        }
    }

    pub(super) fn send_everything(&mut self) {
        if self.live.is_none() {
            return;
        }
        // Edits made here go into the blocks' documents before leaving (crdt.rs).
        crate::collab::give_documents(&mut self.ws, None, false);
        let Some(l) = &self.live else { return };
        // Only the shared projects leave this computer.
        let mut out = self.ws.shared_copy();
        // A team server already has what it acknowledged: only what is newer goes (with a
        // minute to spare, for an AI's edit stamped by another program's clock).
        if self.ws.whole_shared && self.ws.server_pushed > 0 {
            let after = self.ws.server_pushed.saturating_sub(60_000);
            out.pages.retain(|p| p.updated > after);
            out.deleted.retain(|_, t| *t > after);
            out.chat.retain(|_, m| m.at > after);
        }
        l.send(&LiveMsg::Pages {
            pages: out.pages.clone(),
            deleted: out.deleted.clone(),
        });
        l.send(&LiveMsg::Chat {
            msgs: out.chat.values().cloned().collect(),
        });
        for p in &out.pages {
            self.live_sent.insert(p.id.clone(), p.updated);
        }
        self.chat_sent.extend(out.chat.keys().cloned());
        self.send_teams(true);
        self.discussion_sent = None;
        self.send_discussion();
        self.debates_sent.clear();
        self.send_debates();
        self.live_presence = None;
        self.team_marks.clear();
        self.team_mark();
        self.team_mark();
    }

    /// A team space: its teams go to the server when they changed since they were last sent
    /// (with `again`, whatever was sent before: at each connection). Not acknowledged, so
    /// no `team_mark`.
    fn send_teams(&mut self, again: bool) {
        if !self.ws.whole_shared || self.live.is_none() {
            return;
        }
        if again {
            self.teams_sent = None;
        }
        if self.teams_sent_now() {
            return;
        }
        crate::teams::reconcile(&mut self.ws);
        let before = self.teams_sent.take().and_then(|(_, d)| d);
        if let Some(doc) = self.ws.teams_crdt.clone()
            && before.as_ref() != Some(&doc)
            && let Some(l) = &self.live
        {
            l.send(&LiveMsg::Teams { doc });
        }
        self.teams_sent = Some((self.ws.teams.clone(), self.ws.teams_crdt.clone()));
    }

    /// The teams as they are here were the last sent.
    fn teams_sent_now(&self) -> bool {
        self.teams_sent
            .as_ref()
            .is_some_and(|(t, d)| *t == self.ws.teams && *d == self.ws.teams_crdt)
    }

    /// A team space: what its team discussion has that its server wasn't sent yet, written
    /// here or by an AI through MCP. Not acknowledged, so no `team_mark`.
    fn send_discussion(&mut self) {
        if !self.ws.whole_shared || self.discussion_sent == self.ws.discussion_crdt {
            return;
        }
        let (Some(l), Some(doc)) = (&self.live, &self.ws.discussion_crdt) else {
            return;
        };
        if let Some(doc) = crate::discussion::news(doc, self.discussion_sent.as_deref()) {
            l.send(&LiveMsg::Discussion { doc });
        }
        self.discussion_sent = Some(doc.clone());
    }

    /// A team space: its debates that its server doesn't have as they are here (not for a
    /// reader, whose changes stay on this computer). Not acknowledged, so no `team_mark`.
    fn send_debates(&mut self) {
        let Some(l) = &self.live else { return };
        if !self.ws.whole_shared
            || self.ws.debates.is_empty()
            || crate::space::current().role == "reader"
        {
            return;
        }
        for debates in self.debates_sent.news(&self.ws.debates) {
            l.send(&LiveMsg::Debates { debates });
        }
    }

    /// Once per frame: merge what arrived, send what changed, keep presence fresh.
    pub(super) fn live_tick(&mut self) {
        let Some(l) = &self.live else { return };
        let msgs = l.drain();
        let mut merged_any = false;
        for msg in msgs {
            match msg {
                LiveMsg::Connected => {
                    self.send_everything();
                    let sp = crate::space::current();
                    if sp.role == "reader" {
                        self.info(crate::trf!(
                            "Vous êtes lecteur dans « {} » : vos modifications restent sur cet ordinateur.",
                            "You are a reader in « {} »: your changes stay on this computer.",
                            sp.name
                        ));
                    }
                }
                LiveMsg::AdminReply { reply } => {
                    if let Ok(view) = serde_json::from_value::<crate::team::AdminView>(reply) {
                        if !view.error.is_empty() {
                            self.fail(view.error.clone());
                        }
                        if !view.invite.is_empty() {
                            let url = crate::space::current()
                                .server()
                                .map(|(u, _)| u.to_string())
                                .unwrap_or_default();
                            self.copy_team_invitation(&url, &view.invite);
                        }
                        self.team_admin = Some(view);
                    }
                }
                LiveMsg::Admin { .. } => {}
                LiveMsg::Members { members } => {
                    if self.ws.set_space_members(members) {
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                }
                LiveMsg::Synced { seq, ack } => {
                    if self.ws.whole_shared {
                        self.ws.server_seq = self.ws.server_seq.max(seq);
                        if ack && let Some(at) = self.team_marks.pop_front() {
                            self.ws.server_pushed = self.ws.server_pushed.max(at);
                        }
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                }
                LiveMsg::Hello { name, .. } => {
                    // Someone joined (we host): give them everything.
                    self.peers.insert(
                        name,
                        live_ui::Peer {
                            page: None,
                            seen: Instant::now(),
                            project: None,
                            ai: false,
                            block: None,
                            caret: None,
                        },
                    );
                    self.send_everything();
                }
                LiveMsg::Presence {
                    name,
                    page,
                    project,
                    ai,
                    block,
                    caret,
                } => {
                    self.peers.insert(
                        name,
                        live_ui::Peer {
                            page,
                            seen: Instant::now(),
                            project,
                            ai,
                            block,
                            caret,
                        },
                    );
                }
                LiveMsg::Bye { name } => {
                    self.peers.remove(&name);
                }
                LiveMsg::Disconnected { reason } => {
                    self.peers.clear();
                    if self.live.as_ref().is_some_and(|l| l.stopped()) {
                        self.fail(crate::trf!(
                            "Connexion à l'espace refusée : {reason}",
                            "Connection to the space refused: {reason}"
                        ));
                    } else {
                        self.ack(crate::trf!(
                            "En direct : {reason}, nouvelle tentative…",
                            "Live: {reason}, trying again…"
                        ));
                    }
                }
                // An error: the popup stays long enough to be read, and the inbox keeps it.
                LiveMsg::Unreachable { reason } => {
                    self.peers.clear();
                    self.fail(crate::trf!(
                        "Connexion impossible. {reason}\nNouvel essai toutes les 3 secondes.",
                        "Couldn't connect. {reason}\nTrying again every 3 seconds."
                    ));
                }
                LiveMsg::Pages { pages, deleted } => {
                    merged_any |= self.merge_remote(pages, deleted);
                }
                // The space's teams, joined with ours (teams.rs). Not sent back when all of
                // ours had already left: the server has both.
                LiveMsg::Teams { doc } => {
                    let all_sent = self.teams_sent_now();
                    if self.ws.whole_shared && crate::teams::absorb(&mut self.ws, &doc) {
                        self.dirty_since.get_or_insert_with(Instant::now);
                        if all_sent {
                            self.teams_sent =
                                Some((self.ws.teams.clone(), self.ws.teams_crdt.clone()));
                        }
                    }
                }
                // The team discussion, joined with ours; not sent back either.
                LiveMsg::Discussion { doc } => {
                    let all_sent = self.discussion_sent == self.ws.discussion_crdt;
                    let had: std::collections::HashSet<String> =
                        self.ws.discussion.iter().map(|m| m.id.clone()).collect();
                    if self.ws.whole_shared && crate::discussion::absorb(&mut self.ws, &doc) {
                        self.dirty_since.get_or_insert_with(Instant::now);
                        if all_sent {
                            self.discussion_sent = self.ws.discussion_crdt.clone();
                        }
                        let new = self
                            .ws
                            .discussion
                            .iter()
                            .map(|m| m.id.clone())
                            .filter(|id| !had.contains(id))
                            .collect();
                        if let Some(me) = self.mention_me() {
                            self.ws
                                .notify_discussion_mentions(&new, &me, &self.inbox_removed);
                        }
                    }
                }
                // The space's debates, joined with ours (debate/share.rs).
                LiveMsg::Debates { debates } => {
                    if self.ws.whole_shared && self.debates_sent.receive(&mut self.ws, debates) {
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                }
                LiveMsg::Chat { msgs } => {
                    // Not echoed back; only those of projects shared here come in.
                    self.chat_sent.extend(msgs.iter().map(|m| m.id.clone()));
                    let new: Vec<String> = msgs
                        .iter()
                        .filter(|m| !self.ws.chat.contains_key(&m.id))
                        .map(|m| m.id.clone())
                        .collect();
                    if self.ws.accept_chat(msgs) > 0 {
                        merged_any = true;
                        if let Some(me) = self.mention_me() {
                            self.ws.notify_chat_mentions(&new, &me, &self.inbox_removed);
                        }
                    }
                }
            }
        }
        if merged_any {
            // Blocks that arrived without a document get one at once (crdt.rs).
            crate::collab::give_documents(&mut self.ws, None, true);
            // Remote edits are not ours to stamp or echo: refresh the snapshot, save to disk.
            self.take_snapshot();
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        // The space's people and AIs, on every project: one made here or just arrived too.
        if self.ws.whole_shared
            && self
                .ws
                .attach_members(&crate::space::current().ai_members())
        {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        // Send pages whose last edit hasn't gone out yet (window, AI through MCP, imports).
        let shared = self.ws.shared_ids();
        if self.ws.whole_shared {
            let leaving: std::collections::HashSet<String> = self
                .ws
                .pages
                .iter()
                .filter(|p| self.live_sent.get(&p.id).is_none_or(|t| p.updated > *t))
                .map(|p| p.id.clone())
                .collect();
            crate::collab::give_documents(&mut self.ws, Some(&leaving), false);
        }
        let changed: Vec<Page> = self
            .ws
            .pages
            .iter()
            .filter(|p| {
                shared.contains(&p.id)
                    && self
                        .live_sent
                        .get(&p.id)
                        .map(|t| p.updated > *t)
                        .unwrap_or(true)
            })
            .map(crate::project::shareable)
            .collect();
        let new_msgs: Vec<crate::model::ChatMsg> = self
            .ws
            .chat
            .values()
            .filter(|m| shared.contains(&m.project) && !self.chat_sent.contains(&m.id))
            .cloned()
            .collect();
        if !new_msgs.is_empty() {
            if let Some(l) = &self.live {
                l.send(&LiveMsg::Chat {
                    msgs: new_msgs.clone(),
                });
            }
            self.team_mark();
            self.chat_sent.extend(new_msgs.into_iter().map(|m| m.id));
        }
        self.send_teams(false);
        self.send_discussion();
        self.send_debates();
        let deleted_now = self.ws.deleted.len();
        if !changed.is_empty() || deleted_now != self.live_deleted_sent {
            if let Some(l) = &self.live {
                l.send(&LiveMsg::Pages {
                    pages: changed.clone(),
                    deleted: self.ws.deleted.clone(),
                });
            }
            self.team_mark();
            for p in changed {
                self.live_sent.insert(p.id, p.updated);
            }
            self.live_deleted_sent = deleted_now;
        }
        // Presence: when the open page changes, and every 5 s. Only pages of shared projects
        // are named: a private page shows as "elsewhere".
        let here = if self.view == View::Page {
            self.current.clone().filter(|p| shared.contains(p))
        } else {
            None
        };
        // A team space: where this person's caret is, as a place the others can follow.
        let mine: Option<(String, String, usize)> = self
            .ctx
            .data_mut(|d| d.remove_temp(live_ui::my_caret_key()));
        let caret_now = mine
            .filter(|(p, _, _)| self.ws.whole_shared && Some(p) == here.as_ref())
            .map(|(_, b, at)| (b, at));
        let caret_moved = self.ws.whole_shared
            && caret_now != self.live_caret
            && self
                .live_presence
                .as_ref()
                .is_none_or(|(_, at)| at.elapsed() > Duration::from_millis(150));
        let due = caret_moved
            || match &self.live_presence {
                Some((page, at)) => *page != here || at.elapsed() > Duration::from_secs(5),
                None => true,
            };
        if due {
            let project = here
                .as_deref()
                .and_then(|p| self.ws.project_of(p))
                .map(|p| p.id.clone());
            let now = crate::model::now_ms();
            let ai = project
                .as_ref()
                .and_then(|p| self.agents.by_project.get(p))
                .is_some_and(|v| v.iter().any(|s| s.is_live(now)));
            let (block, caret) = match &caret_now {
                Some((bid, at)) => {
                    let mark = here
                        .as_deref()
                        .and_then(|p| self.ws.page(p))
                        .and_then(|p| p.blocks.iter().find(|b| &b.id == bid))
                        .and_then(|b| crate::crdt::caret_mark(b, *at));
                    (Some(bid.clone()), mark)
                }
                None => (None, None),
            };
            if let Some(l) = &self.live {
                l.send(&LiveMsg::Presence {
                    name: self.my_name(),
                    page: here.clone(),
                    project,
                    ai,
                    block,
                    caret,
                });
            }
            self.live_presence = Some((here.clone(), Instant::now()));
            self.live_caret = caret_now;
        }
        // The others' carets on the page shown, for the editor to draw.
        let carets: Vec<(String, usize, String)> = here
            .as_deref()
            .and_then(|pid| self.ws.page(pid))
            .map(|page| {
                self.peers
                    .iter()
                    .filter_map(|(name, p)| {
                        let (bid, at) = writing_place(page, p)?;
                        Some((bid, at, name.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let shown = here.clone().unwrap_or_default();
        self.ctx
            .data_mut(|d| d.insert_temp(live_ui::remote_carets_key(), (shown, carets)));
        self.peers
            .retain(|_, p| p.seen.elapsed() < Duration::from_secs(16));
        self.ctx.request_repaint_after(Duration::from_millis(250));
    }

    /// Whose « @ » mentions are looked for in what arrives: in a team space, the member
    /// this computer's key makes them (None while its server hasn't named them); elsewhere,
    /// the name they collaborate under.
    fn mention_me(&self) -> Option<crate::mentions::Me> {
        if self.ws.whole_shared {
            let id = super::members_ui::team_cx(&self.ctx, false).me;
            crate::mentions::Me::member(&id, &self.ws.space_members)
        } else {
            Some(crate::mentions::Me {
                name: self.my_name(),
                ..Default::default()
            })
        }
    }

    /// Merge pages from another person. Returns true when something changed here.
    fn merge_remote(&mut self, pages: Vec<Page>, deleted: BTreeMap<String, u64>) -> bool {
        let mut changed = false;
        let me = self.mention_me();
        let my_id = super::members_ui::my_id(&self.ctx);
        // Each page received, with what mentioned the person in it before, and the steps
        // that were theirs.
        let mut received = vec![];
        // Only pages of shared projects come in: never one of our private pages, nor a page
        // slipped under one.
        let pages = self.ws.accept_remote(pages);
        // Deletions too: only pages of shared projects, even if they know another id.
        let deleted = self.ws.accept_remote_deletions(deleted);
        for (id, t) in deleted {
            let e = self.ws.deleted.entry(id).or_insert(t);
            *e = (*e).max(t);
        }
        let gone = self.ws.deleted.clone();
        let before = self.ws.pages.len();
        self.ws
            .pages
            .retain(|p| gone.get(&p.id).map(|t| p.updated > *t).unwrap_or(true));
        changed |= before != self.ws.pages.len();
        self.live_deleted_sent = self.ws.deleted.len();
        for incoming in pages {
            if gone
                .get(&incoming.id)
                .map(|t| incoming.updated <= *t)
                .unwrap_or(false)
            {
                continue;
            }
            let incoming_json = serde_json::to_string(&incoming).unwrap_or_default();
            let ours = self.ws.page(&incoming.id);
            received.push((
                incoming.id.clone(),
                ours.zip(me.as_ref())
                    .map(|(p, me)| crate::mentions::in_page(p, me))
                    .unwrap_or_default(),
                ours.map(|p| crate::assignments::in_page(p, &my_id))
                    .unwrap_or_default(),
                ours.map(crate::teams::vetoes_in).unwrap_or_default(),
            ));
            match self.ws.pages.iter_mut().find(|p| p.id == incoming.id) {
                Some(ours) => {
                    // Edited by the others: it waits for its version too (history.rs).
                    let was = (!self.history.waits(&ours.id)).then(|| ours.clone());
                    if collab::merge_page(ours, &incoming) {
                        changed = true;
                        if let Some(was) = was {
                            let dir = crate::history::dir();
                            self.history.edited(&dir, &was, ours, Instant::now());
                        }
                    }
                    // Only echo back if our merge kept something they don't have (what
                    // stays on this computer aside).
                    let shown = crate::project::shareable(ours);
                    if serde_json::to_string(&shown).unwrap_or_default() == incoming_json {
                        self.live_sent.insert(ours.id.clone(), ours.updated);
                    } else {
                        self.live_sent.remove(&ours.id);
                    }
                }
                None => {
                    self.live_sent.insert(incoming.id.clone(), incoming.updated);
                    self.ws.pages.push(collab::received_new(incoming));
                    changed = true;
                }
            }
        }
        // Once all are in: a new page's project may have come after it.
        for (id, mentioned, mine, vetoes) in received {
            if let Some(me) = &me {
                self.ws
                    .notify_page_mentions(&id, &mentioned, me, &self.inbox_removed);
            }
            self.ws
                .notify_assigned_steps(&id, &mine, &my_id, &self.inbox_removed);
            // A step the Security team sent back on another computer: told to the manager.
            self.ws.notify_sent_back(&id, &vetoes, &self.inbox_removed);
        }
        if let Some(c) = &self.current
            && self.ws.page(c).is_none()
        {
            self.current = None;
        }
        changed
    }

    /// The people in a shared project right now, and whether their AI is at work.
    pub(super) fn peers_in_project(&self, project: &str) -> Vec<(String, bool)> {
        let mut v: Vec<(String, bool)> = self
            .peers
            .iter()
            .filter(|(_, p)| p.project.as_deref() == Some(project))
            .map(|(n, p)| (n.clone(), p.ai))
            .collect();
        v.sort();
        v
    }

    /// A click on the face of `name`, in the bar of `page`: bring the view to where they
    /// write, or say why it can't.
    pub(super) fn jump_to_peer(&mut self, page: &str, name: &str) {
        let known = self
            .ws
            .page(page)
            .zip(self.peers.get(name))
            .and_then(|(page, peer)| writing_place(page, peer))
            .is_some();
        if known {
            let ask = (page.to_string(), name.to_string());
            self.ctx.data_mut(|d| d.insert_temp(jump_key(), ask));
        } else if self.ws.whole_shared {
            self.ack(crate::trf!(
                "{name} n'écrit pas dans le texte de cette page pour le moment.",
                "{name} isn't writing in this page's text right now."
            ));
        } else {
            // Carets are only sent in a team space (see `live_tick`).
            self.ack(crate::tr!(
                "L'endroit où un membre écrit n'est connu que dans un espace d'équipe.",
                "Where a member writes is only known in a team space."
            ));
        }
    }

    /// Small round faces of the people looking at `page`, for the page bar.
    pub(super) fn peers_on(&self, page: &str) -> Vec<String> {
        self.peers
            .iter()
            .filter(|(_, p)| p.page.as_deref() == Some(page))
            .map(|(n, _)| n.clone())
            .collect()
    }
}

/// The most circles a row of faces takes.
const MAX_FACES: usize = 5;

/// How many of `n` people get their own face, and how many the last circle (« +3 ») counts.
fn face_slots(n: usize) -> (usize, usize) {
    if n <= MAX_FACES {
        (n, 0)
    } else {
        (MAX_FACES - 1, n - (MAX_FACES - 1))
    }
}

/// Draw overlapping round faces with initials, each with its name when the pointer is on
/// it. Too many people: the last circle counts the others and names them.
pub fn faces(ui: &mut egui::Ui, names: &[String], bg: Color32) {
    // Hover only: a click goes to whatever the row sits on (a project's card).
    face_row(ui, names, bg, egui::Sense::hover());
}

/// The same row where a face can be clicked: gives the name of the one just clicked (the
/// « +3 » circle stands for several people and gives none).
pub fn clickable_faces(ui: &mut egui::Ui, names: &[String], bg: Color32) -> Option<String> {
    face_row(ui, names, bg, egui::Sense::click())
}

fn face_row(
    ui: &mut egui::Ui,
    names: &[String],
    bg: Color32,
    sense: egui::Sense,
) -> Option<String> {
    let (shown, others) = face_slots(names.len());
    let n = shown + usize::from(others > 0);
    if n == 0 {
        return None;
    }
    let mut clicked = None;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(24.0 + (n as f32 - 1.0) * 16.0, 28.0),
        egui::Sense::hover(),
    );
    // Left to right: each one is on top of the one before, for the pointer too.
    for i in 0..n {
        let c = egui::pos2(rect.left() + 12.0 + i as f32 * 16.0, rect.center().y);
        let (label, fill, tip) = match names.get(i).filter(|_| i < shown) {
            Some(name) => (initial(name), peer_color(name), name.clone()),
            None => (
                format!("+{others}"),
                Color32::from_gray(110),
                names[shown..].join(", "),
            ),
        };
        ui.painter().circle_filled(c, 12.0, bg);
        ui.painter().circle_filled(c, 10.5, fill);
        ui.painter().text(
            c,
            egui::Align2::CENTER_CENTER,
            label,
            semibold(if i < shown { 11.0 } else { 9.5 }),
            Color32::WHITE,
        );
        let area = egui::Rect::from_center_size(c, egui::Vec2::splat(24.0));
        let person = names.get(i).filter(|_| i < shown);
        // « +3 » takes the click too, and does nothing: left to hover only, egui would give
        // it to the face next to it.
        let mut face = ui.interact(area, resp.id.with(i), sense);
        if let Some(name) = person.filter(|_| sense.senses_click()) {
            face = face.on_hover_cursor(egui::CursorIcon::PointingHand);
            // For a screen reader: a painted face says nothing by itself.
            face.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name)
            });
            if face.clicked() {
                clicked = Some(name.clone());
            }
        }
        face.on_hover_text(tip);
    }
    clicked
}

/// The first letter of a name, as a capital: what a face or a bubble shows.
fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_default()
}

const BUBBLE_RADIUS: f32 = 8.0;
/// How far apart two bubbles sit when their carets are at the same place.
const BUBBLE_STEP: f32 = 14.0;

/// Where the bubble of each caret goes: just above it, moved to the right of the bubbles
/// already there so every initial stays readable.
fn bubble_centers(carets: &[egui::Rect]) -> Vec<egui::Pos2> {
    let mut placed: Vec<egui::Pos2> = Vec::with_capacity(carets.len());
    for r in carets {
        let mut c = egui::pos2(r.left(), r.top() - BUBBLE_RADIUS);
        // Each move goes further right, so this ends.
        while let Some(other) = placed.iter().find(|o| {
            (o.y - c.y).abs() < 2.0 * BUBBLE_RADIUS && (o.x - c.x).abs() < BUBBLE_STEP - 0.1
        }) {
            c.x = other.x + BUBBLE_STEP;
        }
        placed.push(c);
    }
    placed
}

/// The others' carets in a block: a bar of their colour, topped by a round bubble with
/// their initial, and their name when the pointer is on it. `bg` rings the bubble, to set
/// it apart from the text behind. Called after the text is shown, so the bubbles are on top.
pub fn remote_carets(ui: &egui::Ui, carets: &[(egui::Rect, &str)], bg: Color32) {
    let painter = ui.painter();
    for (r, name) in carets {
        painter.line_segment(
            [r.left_top(), r.left_bottom()],
            egui::Stroke::new(2.0, peer_color(name)),
        );
    }
    let rects: Vec<egui::Rect> = carets.iter().map(|(r, _)| *r).collect();
    // After every bar, so none crosses a bubble.
    for (c, (_, name)) in bubble_centers(&rects).into_iter().zip(carets) {
        painter.circle_filled(c, BUBBLE_RADIUS + 1.0, bg);
        painter.circle_filled(c, BUBBLE_RADIUS, peer_color(name));
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            initial(name),
            semibold(10.0),
            Color32::WHITE,
        );
        // One caret per person on a page: the name tells the bubbles apart.
        let area = egui::Rect::from_center_size(c, egui::Vec2::splat(2.0 * BUBBLE_RADIUS));
        ui.interact(
            area,
            egui::Id::unique(("remote-bubble", name)),
            egui::Sense::hover(),
        )
        .on_hover_text(*name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caret(x: f32, y: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(0.0, 20.0))
    }

    #[test]
    fn a_bubble_sits_on_its_caret() {
        let at = bubble_centers(&[caret(100.0, 50.0), caret(200.0, 50.0)]);
        assert_eq!(at, [egui::pos2(100.0, 42.0), egui::pos2(200.0, 42.0)]);
    }

    #[test]
    fn bubbles_at_the_same_place_stand_side_by_side() {
        let at = bubble_centers(&[
            caret(100.0, 50.0),
            caret(100.0, 50.0),
            caret(105.0, 50.0),
            // Another line: it stays on its caret.
            caret(100.0, 90.0),
        ]);
        let xs: Vec<f32> = at.iter().map(|c| c.x).collect();
        assert_eq!(xs, [100.0, 114.0, 128.0, 100.0]);
    }

    /// Every text of the last frame of `draw`, once the pointer has rested at `at`.
    fn texts_drawn(at: egui::Pos2, mut draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        fn collect(shape: &egui::Shape, into: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, into)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        // The app's fonts, `semibold` among them.
        crate::app::setup_fonts(&ctx);
        let mut seen = vec![];
        // The pointer arrives, then stays still long enough for a tooltip to open.
        for frame in 0..20 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                time: Some(frame as f64 * 0.2),
                ..Default::default()
            };
            if frame == 2 {
                raw.events.push(egui::Event::PointerMoved(at));
            }
            let mut out = ctx.run_ui(raw, &mut draw);
            // Nothing is painted here: the font textures are of no use.
            out.textures_delta.clear();
            seen.clear();
            out.shapes.iter().for_each(|s| collect(&s.shape, &mut seen));
        }
        seen
    }

    /// A text field with the caret of « Émile » in it, the pointer at `at`.
    fn texts_with_the_pointer_at(at: egui::Pos2) -> Vec<String> {
        let mut text = String::from("Bonjour");
        texts_drawn(at, |ui| {
            ui.add(egui::TextEdit::multiline(&mut text));
            remote_carets(ui, &[(caret(100.0, 50.0), "Émile")], Color32::BLACK);
        })
    }

    /// A row of faces for `names`, the pointer on the circle number `circle`.
    fn texts_over_a_face(names: &[&str], circle: usize) -> Vec<String> {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let mut row = egui::Pos2::ZERO;
        // Where the row starts, whatever the margins around it.
        texts_drawn(egui::Pos2::ZERO, |ui| row = ui.cursor().min);
        let at = row + egui::vec2(12.0 + circle as f32 * 16.0, 14.0);
        texts_drawn(at, |ui| faces(ui, &names, Color32::BLACK))
    }

    #[test]
    fn each_face_shows_its_own_name() {
        let seen = texts_over_a_face(&["Ana", "Bruno"], 1);
        assert!(seen.iter().any(|t| t == "Bruno"), "{seen:?}");
        assert!(!seen.iter().any(|t| t.contains("Ana")), "{seen:?}");
    }

    #[test]
    fn the_last_circle_counts_and_names_the_others() {
        let seen = texts_over_a_face(&["Ana", "Bruno", "Chloé", "David", "Emma", "Farid"], 4);
        assert!(seen.iter().any(|t| t == "+2"), "{seen:?}");
        assert!(seen.iter().any(|t| t == "Emma, Farid"), "{seen:?}");
    }

    /// Who a click on the circle number `circle` of a clickable row gives.
    fn clicked_on_a_face(names: &[&str], circle: usize) -> Vec<String> {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let mut row = egui::Pos2::ZERO;
        texts_drawn(egui::Pos2::ZERO, |ui| row = ui.cursor().min);
        let at = row + egui::vec2(12.0 + circle as f32 * 16.0, 14.0);
        let ctx = egui::Context::default();
        crate::app::setup_fonts(&ctx);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let frames = [
            vec![],
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ];
        let mut clicked = vec![];
        for (n, events) in frames.into_iter().enumerate() {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                time: Some(n as f64 * 0.05),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                clicked.extend(clickable_faces(ui, &names, Color32::BLACK));
            });
            out.textures_delta.clear();
        }
        clicked
    }

    #[test]
    fn a_click_on_a_face_gives_its_person() {
        assert_eq!(clicked_on_a_face(&["Ana", "Bruno"], 1), ["Bruno"]);
        // « +2 » stands for two people: it leads nowhere.
        let six = ["Ana", "Bruno", "Chloé", "David", "Emma", "Farid"];
        assert!(clicked_on_a_face(&six, 4).is_empty());
    }

    #[test]
    fn the_view_goes_to_a_caret_further_down() {
        let ctx = egui::Context::default();
        let (mut offset, mut top) = (0.0, 0.0);
        for frame in 0..60 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                time: Some(frame as f64 * 0.1),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let shown = egui::ScrollArea::vertical().show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(300.0, 2000.0), egui::Sense::hover());
                    // Asked once, as after a click.
                    if frame == 1 {
                        scroll_to_caret(ui, caret(100.0, rect.top() + 1000.0));
                    }
                    top = rect.top();
                });
                offset = shown.state.offset().y;
            });
            out.textures_delta.clear();
        }
        // The caret, 1000 down the page, is now around the middle of the 300 high view.
        let on_screen = top + 1010.0;
        assert!(offset > 700.0, "{offset}");
        assert!((100.0..200.0).contains(&on_screen), "{on_screen}");
    }

    #[test]
    fn a_member_writes_only_where_their_caret_is_known() {
        let mut b = Block::new(crate::model::BlockKind::Paragraph, "Le plan de la semaine.");
        crate::crdt::reconcile(&mut b);
        let mut page = Page::new("Plan", None);
        page.blocks = vec![b.clone()];
        let peer = Peer {
            page: Some(page.id.clone()),
            seen: Instant::now(),
            project: None,
            ai: false,
            block: Some(b.id.clone()),
            caret: crate::crdt::caret_mark(&b, 14),
        };
        assert_eq!(writing_place(&page, &peer), Some((b.id.clone(), 14)));
        // Elsewhere, out of the text, or in a block not here yet: nowhere to go.
        let elsewhere = Peer {
            page: Some("autre".into()),
            block: peer.block.clone(),
            caret: peer.caret.clone(),
            project: None,
            ..peer
        };
        assert_eq!(writing_place(&page, &elsewhere), None);
        let out_of_the_text = Peer {
            page: Some(page.id.clone()),
            block: None,
            caret: None,
            ..elsewhere
        };
        assert_eq!(writing_place(&page, &out_of_the_text), None);
        let unknown_block = Peer {
            block: Some("pas-encore-là".into()),
            caret: crate::crdt::caret_mark(&b, 14),
            ..out_of_the_text
        };
        assert_eq!(writing_place(&page, &unknown_block), None);
    }

    #[test]
    fn five_people_all_have_a_face() {
        assert_eq!(face_slots(0), (0, 0));
        assert_eq!(face_slots(5), (5, 0));
        assert_eq!(face_slots(6), (4, 2));
        assert_eq!(face_slots(12), (4, 8));
    }

    #[test]
    fn hovering_a_bubble_shows_the_name() {
        let on_it = texts_with_the_pointer_at(egui::pos2(100.0, 42.0));
        assert!(on_it.iter().any(|t| t == "Émile"), "{on_it:?}");
        let away = texts_with_the_pointer_at(egui::pos2(250.0, 200.0));
        assert!(!away.iter().any(|t| t == "Émile"), "{away:?}");
    }

    #[test]
    fn the_initial_is_a_capital() {
        assert_eq!(initial(" émile"), "É");
        assert_eq!(initial(""), "");
    }
}
