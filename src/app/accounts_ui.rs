//! The accounts added to an AI besides its usual one (`accounts`), under its row in
//! Settings › AI: their names, who is signed in, the sign-in, the one used by default, and
//! « Ajouter un compte ». In a project's « … » menu, the one its work goes to.

use super::settings::{Look, button, cancel_button, dropdown, field, row};
use super::*;
use crate::accounts::{Account, Choice, SignIn, USUAL};
use crate::auto::Agent;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// An added account, and where its sign-in stands (None: not read yet, or it can't be told).
type Known = (Account, Option<SignIn>);

#[derive(Default)]
pub struct Added {
    /// Read in the background (`refresh`).
    list: Arc<Mutex<Vec<Known>>>,
    /// The account being added: its AI, and the name typed so far.
    form: Option<(Agent, String)>,
    waiting: Option<Waiting>,
}

/// A sign-in under way in the built-in terminal, then the browser.
struct Waiting {
    id: String,
    before: Option<SignIn>,
    started: Instant,
    last: Instant,
}

/// What the person asked for in the accounts of an AI.
#[derive(Debug, PartialEq)]
enum Act {
    Open,
    Cancel,
    Add(String),
    SignIn(Account),
    /// Work on this account by default (its id, or `USUAL`).
    Default(String),
}

impl Added {
    /// Read the accounts again, in the background: each one's sign-in starts its AI.
    pub(super) fn refresh(&self, ctx: &egui::Context) {
        let (list, ctx) = (self.list.clone(), ctx.clone());
        std::thread::spawn(move || {
            put(&list, crate::accounts::list(), &[]);
            let read: Vec<Known> = crate::accounts::list()
                .into_iter()
                .map(|a| {
                    let s = a.sign_in();
                    (a, s)
                })
                .collect();
            // Read once more: an account may have been added meanwhile.
            put(&list, crate::accounts::list(), &read);
            ctx.request_repaint();
        });
    }

    fn of(&self, agent: Agent) -> Vec<Known> {
        let all = self.list.lock_or_recover();
        all.iter()
            .filter(|(a, _)| a.agent == agent)
            .cloned()
            .collect()
    }

    /// The accounts added to `agent`, as last read.
    pub(super) fn accounts_of(&self, agent: Agent) -> Vec<Account> {
        self.of(agent).into_iter().map(|(a, _)| a).collect()
    }

    fn find(&self, id: &str) -> Option<Known> {
        let all = self.list.lock_or_recover();
        all.iter().find(|(a, _)| a.id == id).cloned()
    }
}

/// Show `accounts`, each with its sign-in just `read`, else the one known until now.
fn put(list: &Mutex<Vec<Known>>, accounts: Vec<Account>, read: &[Known]) {
    let mut shown = list.lock_or_recover();
    let of = |all: &[Known], a: &Account| {
        let (_, s) = all.iter().find(|(x, _)| x.id == a.id)?;
        Some(s.clone())
    };
    let next = accounts
        .into_iter()
        .map(|a| {
            let s = of(read, &a).or_else(|| of(&shown, &a)).flatten();
            (a, s)
        })
        .collect();
    *shown = next;
}

/// Whether a new account of `ai` is plugged into the dashboard: never when the person unplugged
/// the AI (`off`), and when nothing is plugged by itself (`by_hand`), only if the AI is.
fn follows_its_ai(
    ai: crate::setup::Ai,
    off: &[String],
    by_hand: bool,
    plugged: &[crate::setup::Ai],
) -> bool {
    !off.iter().any(|k| k == ai.key()) && (!by_hand || plugged.contains(&ai))
}

/// Whether a sign-in just ended:signed in, and not as it was before.
fn ended(before: Option<&SignIn>, now: Option<&SignIn>) -> bool {
    now.is_some_and(|s| s.done && Some(s) != before)
}

impl NotesApp {
    /// Under the row of `ai`: its added accounts, then the link that adds one (`offer`: the
    /// AI is there and can sign in to another account).
    pub(super) fn added_accounts(
        &mut self,
        ui: &mut egui::Ui,
        ai: crate::setup::Ai,
        offer: bool,
        t: &Tone,
        l: &Look,
    ) {
        let Some(agent) = Agent::ALL
            .into_iter()
            .find(|a| a.ai() == ai && crate::accounts::home_var(*a).is_some())
        else {
            return;
        };
        let list = self.ais.added.of(agent);
        if list.is_empty() && !offer {
            return;
        }
        let mut act = None;
        indented(ui, ai.key(), |ui| {
            for (a, sign_in) in &list {
                let used = self.ais.on_accounts.iter().find(|(x, _)| x.id == a.id);
                let used = used
                    .and_then(|(_, u)| u.as_ref())
                    .map(super::ai_ui::figures_text)
                    .unwrap_or_default();
                if a.login().is_some() {
                    let waiting = self
                        .ais
                        .added
                        .waiting
                        .as_ref()
                        .is_some_and(|w| w.id == a.id);
                    if account_row(ui, a, sign_in.as_ref(), &used, waiting, offer, t, l) {
                        act = Some(Act::SignIn(a.clone()));
                    }
                    continue;
                }
                let kept = a.key().is_ok();
                let desc = if kept {
                    crate::tr!("connecté", "signed in")
                } else {
                    crate::tr!(
                        "Collez la clé Mistral de ce compte ; elle est gardée dans le trousseau.",
                        "Paste this account's Mistral key; it is kept in the Keychain."
                    )
                };
                self.key_field(ui, &a.key_name(), kept, &a.name, &with_use(desc, &used), t, l);
            }
            let choices = if list.is_empty() { vec![] } else { crate::accounts::choices(None) };
            if let Some(c) = choices.iter().find(|c| c.agent == agent) {
                act = default_row(ui, c, t, l).map(Act::Default).or(act.take());
            }
            if offer {
                let typed = self.ais.added.form.as_mut().filter(|(a, _)| *a == agent);
                let browser = agent != Agent::Vibe;
                act = add_row(ui, typed.map(|(_, name)| name), browser, t, l).or(act.take());
            }
        });
        if let Some(act) = act {
            self.account_act(ui.ctx(), agent, act);
        }
    }

    /// Does what was asked in the accounts of `agent`.
    fn account_act(&mut self, ctx: &egui::Context, agent: Agent, act: Act) {
        match act {
            Act::Open => self.ais.added.form = Some((agent, String::new())),
            Act::Cancel => self.ais.added.form = None,
            Act::Add(name) => match crate::accounts::add(agent, &name) {
                Ok(a) => {
                    self.ais.added.form = None;
                    self.ais
                        .added
                        .list
                        .lock_or_recover()
                        .push((a.clone(), None));
                    self.plug_added(ctx, &a);
                    self.sign_in_to(ctx, &a);
                }
                Err(e) => self.fail(crate::trf!(
                    "Compte non ajouté : {e}.",
                    "Account not added: {e}."
                )),
            },
            Act::SignIn(a) => self.sign_in_to(ctx, &a),
            Act::Default(id) => self.choose_account(agent, None, Some(&id)),
        }
    }

    /// On an AI's card (new interface): its usual account, `usual` saying who is signed in
    /// and `usual_used` what it has used, with its sign-in button (`login`); then its added
    /// accounts, one line each with what it has used; each with its role, « Par défaut », or
    /// the button that makes it the default; then « Ajouter un compte » (`offer`: the AI is
    /// there and can sign in to another account).
    pub(super) fn kit_accounts(
        &mut self,
        ui: &mut egui::Ui,
        ai: crate::setup::Ai,
        usual: &str,
        usual_used: &str,
        offer: bool,
        login: impl FnOnce(&mut egui::Ui),
    ) {
        use super::parts::kit;
        // The card is dark whatever the theme: the old widgets reused in it take dark colours.
        let (t, l) = (tone(true), super::settings::look(true));
        let agent = Agent::ALL
            .into_iter()
            .find(|a| a.ai() == ai && crate::accounts::home_var(*a).is_some());
        let list = agent.map(|a| self.ais.added.of(a)).unwrap_or_default();
        // Only an AI with added accounts has a choice to show.
        let default = agent
            .filter(|_| !list.is_empty())
            .and_then(|a| crate::accounts::choices(None).into_iter().find(|c| c.agent == a))
            .map_or_else(|| USUAL.to_string(), |c| c.default);
        let many = !list.is_empty();
        let mut act = None;
        let help = with_use(usual, usual_used);
        let usual_name = crate::tr!("Compte habituel", "Usual account");
        kit::setting_row(ui, usual_name, (!help.is_empty()).then_some(help.as_str()), |ui| {
            login(ui);
            if many && let Some(a) = role(ui, USUAL, default == USUAL) {
                act = Some(a);
            }
        });
        for (a, sign_in) in &list {
            let used = self.ais.on_accounts.iter().find(|(x, _)| x.id == a.id);
            let used = used
                .and_then(|(_, u)| u.as_ref())
                .map(super::ai_ui::figures_text)
                .unwrap_or_default();
            let is_default = default == a.id;
            if a.login().is_some() {
                let waiting = self.ais.added.waiting.as_ref().is_some_and(|w| w.id == a.id);
                let (said, label) = sign_in_words(sign_in.as_ref(), waiting);
                let help = with_use(said, &used);
                kit::setting_row(ui, &a.name, (!help.is_empty()).then_some(help.as_str()), |ui| {
                    if offer
                        && kit::button(ui, label, false)
                            .on_hover_text(browser_hint())
                            .clicked()
                    {
                        act = Some(Act::SignIn(a.clone()));
                    }
                    if let Some(x) = role(ui, &a.id, is_default) {
                        act = Some(x);
                    }
                });
                continue;
            }
            let kept = a.key().is_ok();
            let said = if kept {
                crate::tr!("connecté", "signed in")
            } else {
                crate::tr!("clé à coller ci-dessous", "key to paste below")
            };
            let help = with_use(said, &used);
            kit::setting_row(ui, &a.name, Some(help.as_str()), |ui| {
                if let Some(x) = role(ui, &a.id, is_default) {
                    act = Some(x);
                }
            });
            let desc = crate::tr!(
                "Gardée dans le trousseau.",
                "Kept in the Keychain."
            );
            let name = crate::tr!("Clé Mistral de ce compte", "This account's Mistral key");
            self.key_field(ui, &a.key_name(), kept, name, desc, &t, &l);
        }
        if let (true, Some(agent)) = (offer, agent) {
            ui.add_space(4.0);
            let typed = self.ais.added.form.as_mut().filter(|(a, _)| *a == agent);
            let browser = agent != Agent::Vibe;
            if let Some(a) = add_row(ui, typed.map(|(_, name)| name), browser, &t, &l) {
                act = Some(a);
            }
        }
        if let (Some(agent), Some(act)) = (agent, act) {
            self.account_act(ui.ctx(), agent, act);
        }
    }

    /// Plug an account just added into the dashboard, in the background, as its AI is. Only a
    /// failure is told.
    fn plug_added(&self, ctx: &egui::Context, a: &Account) {
        let ai = a.agent.ai();
        let s = &self.ws.settings;
        if !follows_its_ai(ai, &s.ai_off, s.no_auto_mcp, &self.ais.plugged()) {
            return;
        }
        let (a, msg, ctx) = (a.clone(), self.ais.done_msg.clone(), ctx.clone());
        std::thread::spawn(move || {
            let exe = std::env::current_exe().unwrap_or_default();
            if let crate::setup::Outcome::Failed(e) = crate::setup::plug_account(&a, &exe) {
                *msg.lock_or_recover() = Some(Err(crate::trf!(
                    "{} : branchement impossible ({e}).",
                    "{}: couldn't plug it in ({e}).",
                    crate::setup::account_label(&a)
                )));
                ctx.request_repaint();
            }
        });
    }

    /// Keep the account chosen for an AI, by default or in `project` (None: as by default).
    pub(super) fn choose_account(&mut self, agent: Agent, project: Option<&str>, id: Option<&str>) {
        if let Err(e) = crate::accounts::choose(agent, project, id) {
            self.fail(crate::trf!(
                "Choix du compte non enregistré : {e}.",
                "Choice of account not saved: {e}."
            ));
        }
    }

    /// Start the sign-in to an added account in the built-in terminal, and wait for it.
    /// Nothing to start for Mistral Vibe, whose key is typed in the settings.
    fn sign_in_to(&mut self, ctx: &egui::Context, a: &Account) {
        if !super::term_ui::request_login(ctx, a) {
            return;
        }
        let now = Instant::now();
        self.ais.added.waiting = Some(Waiting {
            id: a.id.clone(),
            before: self.ais.added.find(&a.id).and_then(|(_, s)| s),
            started: now,
            last: now,
        });
        self.settings_tab = None;
    }

    /// While a sign-in to an added account runs: read it every few seconds, and say when it
    /// is done. Gives up after a while (browser closed, sign-in abandoned).
    pub(super) fn account_tick(&mut self, ctx: &egui::Context) {
        const EVERY: Duration = Duration::from_secs(5);
        const GIVE_UP: Duration = Duration::from_secs(10 * 60);
        let Some(w) = &self.ais.added.waiting else {
            return;
        };
        let known = self.ais.added.find(&w.id);
        if let Some((a, s)) = &known
            && ended(w.before.as_ref(), s.as_ref())
        {
            let who = s.as_ref().map(|s| s.text.clone()).unwrap_or_default();
            let text = format!("{} · {} : {who}", a.agent.label(), a.name);
            self.ais.added.waiting = None;
            self.info(text);
            return;
        }
        if known.is_none() || w.started.elapsed() > GIVE_UP {
            self.ais.added.waiting = None;
            return;
        }
        if w.last.elapsed() >= EVERY {
            self.ais.added.refresh(ctx);
            if let Some(w) = &mut self.ais.added.waiting {
                w.last = Instant::now();
            }
        }
        ctx.request_repaint_after(EVERY);
    }
}

/// The accounts sit under their AI, set in from its name.
fn indented(ui: &mut egui::Ui, key: &str, content: impl FnOnce(&mut egui::Ui)) {
    const INDENT: i8 = 20;
    let w = ui.available_width() - f32::from(INDENT);
    // Closer to their AI's row than to the next one's.
    ui.add_space(-8.0);
    ui.push_id(("added-accounts", key), |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: INDENT,
                ..Default::default()
            })
            .show(ui, |ui| {
                ui.set_width(w);
                content(ui);
            });
    });
    ui.add_space(8.0);
}

/// What is said of an account, then what it has used of its own subscription (empty: not read).
fn with_use(said: &str, used: &str) -> String {
    let parts = [said, used];
    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(" · ")
}

/// An added account: its name, who is signed in, what it has `used`, and the button that
/// signs in (`can`: its AI is installed). True when clicked.
#[allow(clippy::too_many_arguments)]
fn account_row(
    ui: &mut egui::Ui,
    a: &Account,
    sign_in: Option<&SignIn>,
    used: &str,
    waiting: bool,
    can: bool,
    t: &Tone,
    l: &Look,
) -> bool {
    let (desc, label) = sign_in_words(sign_in, waiting);
    let mut clicked = false;
    row(ui, &a.name, &with_use(desc, used), t, |ui| {
        clicked = can
            && button(ui, label, t, l)
                .on_hover_text(browser_hint())
                .clicked();
    });
    clicked
}

/// What is said of an added account's sign-in (who is signed in, or that it is under way:
/// `waiting`), and its button's words.
fn sign_in_words(sign_in: Option<&SignIn>, waiting: bool) -> (&str, &'static str) {
    let desc = match sign_in {
        _ if waiting => crate::tr!(
            "connexion en cours dans votre navigateur",
            "signing in, in your browser"
        ),
        Some(s) => &s.text,
        None => "",
    };
    let label = if sign_in.is_some_and(|s| s.done) {
        crate::tr!("Changer de compte", "Switch account")
    } else {
        crate::tr!("Se connecter", "Sign in")
    };
    (desc, label)
}

/// An account's role on its AI's card: « Par défaut », or the button that makes it the
/// default (then its id, `USUAL` for the usual one).
fn role(ui: &mut egui::Ui, id: &str, is_default: bool) -> Option<Act> {
    use super::style::palette;
    let hover = crate::tr!(
        "Les sessions, questions et terminaux de cette IA utilisent ce compte, sauf dans un projet qui en choisit un autre (menu « … » du projet).",
        "This AI's sessions, questions and terminals use this account, except in a project that chooses another (the project's “…” menu)."
    );
    if is_default {
        let word = crate::tr!("Par défaut", "Default");
        let r = super::projects::chip(ui, word, palette::ACCENT_LIGHT, egui::Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, word));
        r.on_hover_text(hover);
        return None;
    }
    let label = crate::tr!("Choisir par défaut", "Make it the default");
    let clicked = ui
        .push_id(("make-default", id), |ui| {
            super::parts::kit::button(ui, label, false).on_hover_text(hover).clicked()
        })
        .inner;
    clicked.then(|| Act::Default(id.to_string()))
}

/// The ids an AI's accounts are chosen by: the usual one, then the added ones.
fn ids(c: &Choice) -> Vec<&str> {
    std::iter::once(USUAL)
        .chain(c.accounts.iter().map(|a| a.id.as_str()))
        .collect()
}

/// The account of an AI used by default; the id of another once picked.
fn default_row(ui: &mut egui::Ui, c: &Choice, t: &Tone, l: &Look) -> Option<String> {
    let ids = ids(c);
    let names: Vec<&str> = ids.iter().map(|id| c.name(id)).collect();
    let at = ids.iter().position(|id| *id == c.default);
    let mut picked = None;
    row(
        ui,
        crate::tr!("Compte par défaut", "Default account"),
        crate::tr!(
            "Un projet peut en choisir un autre dans son menu « … ».",
            "A project can choose another in its “…” menu."
        ),
        t,
        |ui| {
            let id = format!("account-{}", c.agent.ai().key());
            picked = dropdown(ui, &id, &names, at.unwrap_or(usize::MAX), t, l);
        },
    );
    picked.filter(|i| Some(*i) != at).map(|i| ids[i].to_string())
}

/// In a project's « … » menu, one line for each AI with several accounts: the one its work
/// goes to here. Another once picked; None as its id: the default again.
pub(super) fn project_menu(ui: &mut egui::Ui, choices: &[Choice]) -> Option<(Agent, Option<String>)> {
    let mut picked = None;
    for c in choices {
        let by_default = crate::trf!(
            "Par défaut ({})",
            "Default ({})",
            c.name(&c.default)
        );
        let now = match &c.project {
            Some(id) => c.name(id),
            None => &by_default,
        };
        let label = crate::trf!(
            "Compte {} : {now}",
            "{} account: {now}",
            c.agent.label()
        );
        ui.menu_button(label, |ui| {
            ui.set_min_width(200.0);
            let own = ids(c).into_iter().map(|id| (Some(id), c.name(id)));
            for (id, name) in std::iter::once((None, by_default.as_str())).chain(own) {
                if ui.selectable_label(c.project.as_deref() == id, name).clicked() {
                    picked = Some((c.agent, id.map(String::from)));
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(crate::tr!(
            "Le compte des prochaines sessions, questions et ouvertures de cette IA dans ce projet, sur cet ordinateur. Une conversation déjà commencée reste sur le sien.",
            "The account of this AI's next sessions, questions and terminals in this project, on this computer. A conversation already started stays on its own."
        ));
    }
    picked
}

/// The same lines in the new interface's settings of a project, a row with a menu for each.
pub(super) fn project_rows(
    ui: &mut egui::Ui,
    choices: &[Choice],
    t: &Tone,
    l: &Look,
) -> Option<(Agent, Option<String>)> {
    let mut picked = None;
    for c in choices {
        let by_default = crate::trf!("Par défaut ({})", "Default ({})", c.name(&c.default));
        let own = ids(c);
        let names: Vec<&str> = std::iter::once(by_default.as_str())
            .chain(own.iter().map(|id| c.name(id)))
            .collect();
        let at = match c.project.as_deref() {
            None => 0,
            // An account since removed is none of them: the row then shows no name.
            Some(p) => own.iter().position(|id| *id == p).map_or(usize::MAX, |i| i + 1),
        };
        let label = crate::trf!("Compte {}", "{} account", c.agent.label());
        let help = crate::tr!(
            "Pour les prochaines sessions de cette IA dans ce projet, sur cet ordinateur.",
            "For this AI's next sessions in this project, on this computer."
        );
        let now = super::parts::kit::setting_row(ui, &label, Some(help), |ui| {
            let id = format!("project-account-{}", c.agent.ai().key());
            super::settings::named(ui, &label, |ui| dropdown(ui, &id, &names, at, t, l))
        });
        if let Some(i) = now.filter(|i| *i != at) {
            let id = i.checked_sub(1).map(|i| own[i].to_string());
            picked = Some((c.agent, id));
        }
    }
    picked
}

/// What to do in the browser, which is often still signed in to the usual account: said
/// before it opens, as it then covers the window.
fn browser_hint() -> &'static str {
    crate::tr!(
        "Votre navigateur va s'ouvrir : connectez-vous avec cet autre compte, pas l'habituel.",
        "Your browser will open: sign in with that other account, not your usual one."
    )
}

/// « Ajouter un compte », or the name being `typed` once it was clicked. `browser`: adding it
/// opens the browser to sign in.
fn add_row(
    ui: &mut egui::Ui,
    typed: Option<&mut String>,
    browser: bool,
    t: &Tone,
    l: &Look,
) -> Option<Act> {
    let Some(name) = typed else {
        let add = crate::tr!("Ajouter un compte", "Add an account");
        let clicked = super::projects::quiet_link(ui, add, t)
            .on_hover_text(crate::tr!(
                "Un compte à part, avec sa propre connexion ; votre compte habituel ne change pas",
                "A separate account, with its own sign-in; your usual account doesn't change"
            ))
            .clicked();
        return clicked.then_some(Act::Open);
    };
    let mut act = None;
    ui.horizontal(|ui| {
        let hint = crate::tr!("perso, travail, client…", "personal, work, client…");
        let r = ui.add(field(name, hint, 200.0, t, l));
        r.widget_info(|| {
            let label = crate::tr!("Nom du compte", "Account name");
            egui::WidgetInfo::labeled(egui::Role::TextInput, true, label)
        });
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = button(ui, crate::tr!("Ajouter", "Add"), t, l).clicked();
        if (enter || clicked) && !name.trim().is_empty() {
            act = Some(Act::Add(name.trim().to_string()));
        }
        if cancel_button(ui, t, l) {
            act = Some(Act::Cancel);
        }
    });
    if browser {
        let hint = RichText::new(browser_hint())
            .size(super::style::SMALL)
            .color(t.secondary);
        ui.add(egui::Label::new(hint).wrap());
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn account(id: &str) -> Account {
        Account {
            id: id.into(),
            agent: Agent::ClaudeCode,
            name: "travail".into(),
            home: "/x".into(),
        }
    }

    fn sign_in(done: bool, text: &str) -> SignIn {
        SignIn {
            done,
            text: text.into(),
            written: None,
        }
    }

    #[test]
    fn a_sign_in_ends_once_the_account_changes() {
        let (out, ada, bob) = (
            sign_in(false, "x"),
            sign_in(true, "ada"),
            sign_in(true, "bob"),
        );
        assert!(ended(None, Some(&ada)));
        assert!(ended(Some(&out), Some(&ada)));
        assert!(ended(Some(&ada), Some(&bob)));
        // Still waiting: signed out, the same account, or no answer.
        assert!(!ended(Some(&ada), Some(&out)));
        assert!(!ended(Some(&ada), Some(&ada)));
        assert!(!ended(Some(&out), None));
    }

    #[test]
    fn a_new_account_is_plugged_only_when_its_ai_may_be() {
        use crate::setup::Ai;
        let ai = Ai::Codex;
        let off = [ai.key().to_string()];
        assert!(follows_its_ai(ai, &[], false, &[]));
        assert!(follows_its_ai(ai, &[], true, &[ai]));
        assert!(!follows_its_ai(ai, &[], true, &[Ai::Vibe]));
        // Unplugged by the person: on all its accounts, even before the next check.
        assert!(!follows_its_ai(ai, &off, false, &[ai]));
    }

    /// An account added while the others were being read stays, and one whose AI gives no
    /// answer this time is no longer said to be signed in.
    #[test]
    fn reading_the_accounts_keeps_one_added_meanwhile() {
        let ada = Some(sign_in(true, "ada"));
        let list = Mutex::new(vec![(account("a"), ada.clone())]);
        put(&list, vec![account("a"), account("b")], &[]);
        let shown = |list: &Mutex<Vec<Known>>| list.lock_or_recover().clone();
        assert_eq!(shown(&list), [(account("a"), ada), (account("b"), None)]);
        put(
            &list,
            vec![account("a"), account("b")],
            &[(account("a"), None)],
        );
        assert_eq!(shown(&list), [(account("a"), None), (account("b"), None)]);
        put(&list, vec![account("b")], &[]);
        assert_eq!(shown(&list), [(account("b"), None)]);
    }

    type Form = (Option<String>, Option<Act>);

    fn form() -> Harness<'static, Form> {
        let mut ready = false;
        let mut h = Harness::builder().with_size([600.0, 120.0]).build_ui_state(
            move |ui, (typed, act): &mut Form| {
                if !std::mem::replace(&mut ready, true) {
                    super::super::setup_fonts(ui.ctx());
                    return;
                }
                let (t, l) = (tone(false), super::super::settings::look(false));
                if let Some(a) = add_row(ui, typed.as_mut(), true, &t, &l) {
                    *act = Some(a);
                }
            },
            (None, None),
        );
        h.run();
        h
    }

    #[test]
    fn an_account_is_added_under_the_name_typed() {
        let mut h = form();
        h.get_by_label(crate::tr!("Ajouter un compte", "Add an account"))
            .click();
        h.run();
        assert_eq!(h.state().1, Some(Act::Open));

        *h.state_mut() = (Some(String::new()), None);
        h.run();
        // Nothing is added without a name.
        h.get_by_label(crate::tr!("Ajouter", "Add")).click();
        h.run();
        assert_eq!(h.state().1, None);

        h.state_mut().0 = Some(" client ".into());
        h.run();
        h.get_by_label(crate::tr!("Ajouter", "Add")).click();
        h.run();
        assert_eq!(h.state().1, Some(Act::Add("client".into())));
        h.get_by_label(crate::tr!("Annuler", "Cancel")).click();
        h.run();
        assert_eq!(h.state().1, Some(Act::Cancel));
    }

    /// On an AI's card, the default account says so; another can be made the default.
    #[test]
    fn an_accounts_role_is_the_default_or_a_button_to_make_it_so() {
        let mut ready = false;
        let mut h = Harness::builder().with_size([500.0, 120.0]).build_ui_state(
            move |ui, (is_default, got): &mut (bool, Option<Act>)| {
                if !std::mem::replace(&mut ready, true) {
                    super::super::setup_fonts(ui.ctx());
                    return;
                }
                if let Some(a) = role(ui, "a", *is_default) {
                    *got = Some(a);
                }
            },
            (true, None),
        );
        h.run();
        let make = crate::tr!("Choisir par défaut", "Make it the default");
        assert!(h.query_by_label(crate::tr!("Par défaut", "Default")).is_some());
        assert!(h.query_by_label(make).is_none());
        h.state_mut().0 = false;
        h.run();
        h.get_by_label(make).click();
        h.run();
        assert_eq!(h.state().1, Some(Act::Default("a".into())));
    }

    /// A project's menu says the account used, and gives another, the usual one or the default.
    #[test]
    fn a_projects_menu_chooses_its_account() {
        let usual = crate::tr!("habituel", "usual");
        let choice = Choice {
            agent: Agent::ClaudeCode,
            accounts: vec![account("a")],
            default: USUAL.into(),
            project: None,
        };
        let picked = |project: Option<&str>, click: &str| {
            let c = Choice {
                project: project.map(String::from),
                ..choice.clone()
            };
            let mut h = Harness::builder().with_size([700.0, 400.0]).build_ui_state(
                move |ui, got: &mut Option<(Agent, Option<String>)>| {
                    let open = ui.button("…");
                    egui::Popup::menu(&open).show(|ui| {
                        if let Some(p) = project_menu(ui, std::slice::from_ref(&c)) {
                            *got = Some(p);
                        }
                    });
                },
                None,
            );
            h.get_by_label("…").click();
            h.run();
            h.get_by_label_contains("Claude Code").click();
            h.run();
            h.get_by_label(click).click();
            h.run();
            h.state().clone()
        };
        let claude = |id: Option<&str>| Some((Agent::ClaudeCode, id.map(String::from)));
        assert_eq!(picked(None, "travail"), claude(Some("a")));
        assert_eq!(picked(None, usual), claude(Some(USUAL)));
        let by_default = crate::trf!("Par défaut ({usual})", "Default ({usual})");
        assert_eq!(picked(Some("a"), &by_default), claude(None));
    }
}
