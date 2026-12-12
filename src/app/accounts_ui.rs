//! The accounts added to an AI besides its usual one (`accounts`), under its row in
//! Settings › AI: their names, who is signed in, the sign-in, and « Ajouter un compte ».

use super::settings::{Look, button, cancel_button, field, row};
use super::*;
use crate::accounts::{Account, SignIn};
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

/// Whether a sign-in just ended: signed in, and not as it was before.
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
                if a.login().is_some() {
                    let waiting = self
                        .ais
                        .added
                        .waiting
                        .as_ref()
                        .is_some_and(|w| w.id == a.id);
                    if account_row(ui, a, sign_in.as_ref(), waiting, offer, t, l) {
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
                self.key_field(ui, &a.key_name(), kept, &a.name, desc, t, l);
            }
            if offer {
                let typed = self.ais.added.form.as_mut().filter(|(a, _)| *a == agent);
                let browser = agent != Agent::Vibe;
                act = add_row(ui, typed.map(|(_, name)| name), browser, t, l).or(act.take());
            }
        });
        match act {
            Some(Act::Open) => self.ais.added.form = Some((agent, String::new())),
            Some(Act::Cancel) => self.ais.added.form = None,
            Some(Act::Add(name)) => match crate::accounts::add(agent, &name) {
                Ok(a) => {
                    self.ais.added.form = None;
                    self.ais
                        .added
                        .list
                        .lock_or_recover()
                        .push((a.clone(), None));
                    self.sign_in_to(ui.ctx(), &a);
                }
                Err(e) => self.fail(crate::trf!(
                    "Compte non ajouté : {e}.",
                    "Account not added: {e}."
                )),
            },
            Some(Act::SignIn(a)) => self.sign_in_to(ui.ctx(), &a),
            None => {}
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

/// An added account: its name, who is signed in, and the button that signs in (`can`: its AI
/// is installed). True when clicked.
fn account_row(
    ui: &mut egui::Ui,
    a: &Account,
    sign_in: Option<&SignIn>,
    waiting: bool,
    can: bool,
    t: &Tone,
    l: &Look,
) -> bool {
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
    let mut clicked = false;
    row(ui, &a.name, desc, t, |ui| {
        clicked = can
            && button(ui, label, t, l)
                .on_hover_text(browser_hint())
                .clicked();
    });
    clicked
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
}
