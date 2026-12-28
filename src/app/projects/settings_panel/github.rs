//! « Compte GitHub »: the account the project works with (`git::account`), and whether it may
//! push to the project's repository. Asked to `gh` in the background.

use super::*;
use crate::LockOrRecover;
use crate::git::account::{self, Account};
use std::sync::{Arc, Mutex};

/// What the group shows, as last read.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    /// The accounts `gh` is signed in to.
    known: Result<Vec<String>, String>,
    chosen: Result<Option<Account>, String>,
    /// The repository the account may push to, or why it may not; None: can't be told.
    access: Result<Option<String>, String>,
    /// Why the account just picked wasn't kept.
    refused: Option<String>,
}

#[derive(Default)]
pub(super) struct Github {
    seen: Option<Seen>,
    /// The answer of the read under way.
    waiting: Option<Arc<Mutex<Option<Seen>>>>,
}

/// An account's name, or None for the computer's.
type Pick = Option<String>;

fn read(project: &str, folder: &str, pick: Option<Pick>) -> Seen {
    let refused = pick.and_then(|p| account::choose(project, p.as_deref()).err());
    let dir = crate::project::normalize_folder(folder);
    Seen {
        known: account::known(),
        chosen: account::chosen(project),
        access: account::of_project(project, &dir).and_then(|w| w.may_push(&dir)),
        refused,
    }
}

impl Github {
    fn ask(&mut self, ctx: &egui::Context, project: &str, folder: &str, pick: Option<Pick>) {
        let slot = Arc::new(Mutex::new(None));
        self.waiting = Some(slot.clone());
        let (ctx, p, f) = (ctx.clone(), project.to_string(), folder.to_string());
        std::thread::spawn(move || {
            let seen = read(&p, &f, pick);
            *slot.lock_or_recover() = Some(seen);
            ctx.request_repaint();
        });
    }

    /// The group. True: the project now works with another account.
    pub(super) fn group(
        &mut self,
        ui: &mut egui::Ui,
        project: &str,
        folder: &str,
        t: &Tone,
        l: &Look,
    ) -> bool {
        let done = self.waiting.as_ref().and_then(|w| w.lock_or_recover().take());
        let mut changed = false;
        if let Some(now) = done {
            changed = self.seen.as_ref().is_some_and(|was| was.chosen != now.chosen);
            self.seen = Some(now);
            self.waiting = None;
        } else if self.seen.is_none() && self.waiting.is_none() {
            self.ask(ui.ctx(), project, folder, None);
        }
        line(ui);
        group(ui, crate::tr!("GitHub", "GitHub"));
        if let Some(pick) = rows(ui, self.seen.as_ref(), self.waiting.is_some(), t, l) {
            self.ask(ui.ctx(), project, folder, Some(pick));
        }
        changed
    }
}

fn rows(ui: &mut egui::Ui, seen: Option<&Seen>, busy: bool, t: &Tone, l: &Look) -> Option<Pick> {
    let label = crate::tr!("Compte GitHub", "GitHub account");
    let help = crate::tr!(
        "Pour envoyer et publier ce projet, sessions comprises. Vos autres terminaux ne changent pas.",
        "To push and publish this project, sessions included. Your other terminals don't change."
    );
    let own = match seen.map(|s| &s.chosen) {
        Some(Ok(a)) => a.as_ref(),
        _ => None,
    };
    let mut logins: Vec<&str> = match seen.map(|s| &s.known) {
        Some(Ok(k)) => k.iter().map(String::as_str).collect(),
        _ => vec![],
    };
    // Chosen, and signed out since: still the one the project works with.
    if let Some(a) = own
        && !logins.contains(&a.login.as_str())
    {
        logins.push(&a.login);
    }
    let names: Vec<&str> = std::iter::once(crate::tr!("Celui de l'ordinateur", "The computer's"))
        .chain(logins.iter().copied())
        .collect();
    let at = own.map_or(0, |a| {
        logins.iter().position(|x| *x == a.login).map_or(0, |i| i + 1)
    });
    let ready = seen.is_some_and(|s| s.chosen.is_ok()) && !busy;
    let now = ui
        .add_enabled_ui(ready, |ui| {
            kit::setting_row(ui, label, Some(help), |ui| {
                named(ui, label, |ui| {
                    crate::app::settings::dropdown(ui, "project-github-account", &names, at, t, l)
                })
            })
        })
        .inner;
    let small = |ui: &mut egui::Ui, words: &str, color: Color32| {
        text(ui, words, typo::text(typo::CAPTION), color);
        ui.add_space(4.0);
    };
    if busy {
        small(ui, crate::tr!("Vérification auprès de GitHub…", "Checking with GitHub…"), t.tertiary);
    } else if let Some(s) = seen {
        said(ui, s, own, small, t);
    }
    now.filter(|i| *i != at)
        .map(|i| i.checked_sub(1).map(|i| logins[i].to_string()))
}

/// Under the row: what doesn't work, else what the account may do.
fn said(
    ui: &mut egui::Ui,
    s: &Seen,
    own: Option<&Account>,
    small: impl Fn(&mut egui::Ui, &str, Color32),
    t: &Tone,
) {
    let orange = hues(ui).orange;
    let sentence = |e: &str| format!("{}.", crate::app::nav_column::capitalized(e));
    if let Some(why) = &s.refused {
        let words = crate::trf!("Compte non changé : {why}.", "Account not changed: {why}.");
        small(ui, &words, orange);
    }
    if let Err(e) = &s.chosen {
        small(ui, &sentence(e), orange);
        return;
    }
    if let Some(a) = own {
        match &s.access {
            Err(e) => small(ui, &sentence(e), orange),
            Ok(Some(repo)) => {
                let words = crate::trf!("Peut envoyer sur « {repo} ».", "May push to « {repo} ».");
                small(ui, &words, t.secondary);
            }
            Ok(None) => {}
        }
        if !a.email.is_empty() {
            let words = crate::trf!(
                "Commits au nom de {} <{}>, sauf si le dépôt a son propre réglage git.",
                "Commits in the name of {} <{}>, unless the repository has its own git setting.",
                a.name,
                a.email
            );
            small(ui, &words, t.tertiary);
        }
    }
    match &s.known {
        Err(e) => small(ui, &sentence(e), orange),
        Ok(k) if k.len() < 2 => small(
            ui,
            crate::tr!(
                "Pour ajouter un compte : « gh auth login » dans un terminal, puis « gh auth switch » pour que l'ordinateur garde le sien.",
                "To add an account: « gh auth login » in a terminal, then « gh auth switch » so that the computer keeps its own."
            ),
            t.tertiary,
        ),
        Ok(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        seen: Option<Seen>,
        busy: bool,
        picked: Option<Pick>,
        fonts: bool,
    }

    fn shown(seen: Option<Seen>, busy: bool) -> Harness<'static, Tested> {
        let s = Tested {
            seen,
            busy,
            picked: None,
            fonts: false,
        };
        let mut h = Harness::builder()
            .with_size([WIDTH_MIN, 700.0])
            .build_ui_state(
                |ui, s: &mut Tested| {
                    if !s.fonts {
                        crate::app::setup_fonts(ui.ctx());
                        s.fonts = true;
                        return;
                    }
                    skin(ui);
                    let (t, l) = screen_look();
                    if let Some(p) = rows(ui, s.seen.as_ref(), s.busy, &t, &l) {
                        s.picked = Some(p);
                    }
                },
                s,
            );
        h.run();
        h
    }

    fn two(chosen: Option<&str>) -> Seen {
        Seen {
            known: Ok(vec!["ada".into(), "ada-pro".into()]),
            chosen: Ok(chosen.map(|login| Account {
                login: login.into(),
                name: "Ada".into(),
                email: "ada@example.com".into(),
            })),
            access: Ok(None),
            refused: None,
        }
    }

    fn pick(h: &mut Harness<'static, Tested>, name: &str) -> Option<Pick> {
        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        h.run();
        h.get_by_label(name).click();
        h.run();
        h.state_mut().picked.take()
    }

    #[test]
    fn an_account_is_picked_then_the_computer_s_again() {
        let mut h = shown(Some(two(None)), false);
        assert_eq!(pick(&mut h, "ada-pro"), Some(Some("ada-pro".into())));
        let mut h = shown(Some(two(Some("ada-pro"))), false);
        assert_eq!(pick(&mut h, "Celui de l'ordinateur"), Some(None));
    }

    #[test]
    fn what_the_account_may_do_is_said() {
        let mut s = two(Some("ada-pro"));
        s.access = Ok(Some("acme/site".into()));
        let h = shown(Some(s.clone()), false);
        h.get_by_label("Peut envoyer sur « acme/site ».");
        h.get_by_label_contains("Ada <ada@example.com>");
        s.access = Err("pas d'accès".into());
        s.refused = Some("panne".into());
        let h = shown(Some(s), false);
        h.get_by_label("Pas d'accès.");
        h.get_by_label("Compte non changé : panne.");
        let h = shown(None, true);
        h.get_by_label("Vérification auprès de GitHub…");
    }
}
