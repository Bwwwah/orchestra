//! The card drawn from a state put in by hand: no git, no network, and the AI never asked.
//! The repository's folder doesn't exist, so an action that starts fails without touching
//! anything.

use super::*;
use crate::git::{Branch, Commit};
use crate::sessions::Tool;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

const ROOT: &str = "/nonexistent/orchestra-card";

/// In step with GitHub, nothing to save, two commits since the last version.
fn clean() -> GitState {
    GitState {
        root: ROOT.into(),
        branch: "main".into(),
        upstream: Some("origin/main".into()),
        commits: ["Corrige x", "Ajoute y"]
            .iter()
            .enumerate()
            .map(|(i, s)| Commit {
                hash: format!("abc123{i}"),
                subject: s.to_string(),
                at: 1_000_000_000_000,
                author: "A".into(),
            })
            .collect(),
        last_tag: Some("v0.1.0".into()),
        since_tag: 2,
        remote: Some("git@github.com:a/b.git".into()),
        github: Some("https://github.com/a/b".into()),
        gh: true,
        branches: vec!["main".into()],
        head: "abc".into(),
        ..Default::default()
    }
}

/// The card's memory with `state` just read and nothing left to ask.
fn card(state: Option<Result<GitState, String>>) -> Versions {
    let mut v = Versions {
        gh_checked: Some(Instant::now()),
        ..Default::default()
    };
    if let Some(Ok(s)) = &state {
        let list = s.branches.iter().chain(&s.remote_branches).map(|b| Branch {
            name: b.clone(),
            local: s.branches.contains(b),
            remote: s.remote_branches.contains(b),
            current: *b == s.branch,
            main: b == "main",
            missing: 2,
            last_at: 1_000_000_000_000,
            ..Default::default()
        });
        v.branch_lists.insert(
            s.root.clone(),
            BranchList {
                last: Some(Ok(list.collect())),
                asked: Some(Instant::now()),
                ..Default::default()
            },
        );
    }
    v.repos.insert(
        ROOT.into(),
        Entry {
            state: Arc::default(),
            last: state,
            fetched: Instant::now(),
            generation: 0,
            stale: false,
            checked: true,
            runs: Arc::default(),
            runs_last: vec![],
            runs_at: Some(Instant::now()),
            hot: None,
        },
    );
    v
}

fn shown<'a>(v: Versions, folder: &'a str, width: f32) -> Harness<'a, Versions> {
    let t = super::super::tone(false);
    // The version number's field has no accessible name: without this, its form can't be drawn.
    let b = Harness::builder()
        .with_size([width, 900.0])
        .with_accessibility_check(false);
    let mut h = b.build_ui_state(
        move |ui, v: &mut Versions| {
            let ready = egui::Id::unique("fonts-ready");
            if ui.data(|d| d.get_temp::<bool>(ready).is_none()) {
                super::super::setup_fonts(ui.ctx());
                ui.data_mut(|d| d.insert_temp(ready, true));
                return;
            }
            versions_tab(ui, v, "p", folder, "Mon projet", None, &t);
        },
        v,
    );
    h.run_steps(4);
    h
}

/// Whether the button can be clicked; None when it isn't there.
fn enabled(h: &Harness<Versions>, label: &str) -> Option<bool> {
    h.query_by_label(label)
        .map(|n| !n.accesskit_node().is_disabled())
}

/// The action that a click on the button starts.
fn started(v: Versions, label: &str) -> Option<&'static str> {
    let mut h = shown(v, ROOT, 900.0);
    h.get_by_label(label).click();
    h.run_steps(2);
    h.state().jobs.get("p").map(|j| j.what)
}

fn working(mut v: Versions) -> Versions {
    v.jobs.insert(
        "p".into(),
        Job {
            folder: ROOT.into(),
            what: "Envoi",
            out: Arc::default(),
        },
    );
    v
}

fn drafted(mut v: Versions, d: Draft) -> Versions {
    v.drafts.insert("p".into(), d);
    v
}

fn changed() -> GitState {
    GitState {
        changes: vec![" M src/a.rs".into(), "?? b.txt".into()],
        ..clean()
    }
}

#[test]
fn each_state_offers_its_own_actions() {
    let can = |s: GitState| {
        let h = shown(card(Some(Ok(s))), ROOT, 900.0);
        [
            "Enregistrer",
            "↓ Récupérer (3)",
            "Envoyer",
            "Demander la fusion dans main",
            "Publier une version",
        ]
        .map(|l| enabled(&h, l))
    };
    let (yes, no) = (Some(true), Some(false));
    assert_eq!(can(clean()), [no, None, no, None, yes]);
    assert_eq!(can(changed()), [yes, None, no, None, no]);
    let ahead = GitState {
        ahead: 1,
        ..clean()
    };
    assert_eq!(can(ahead), [no, None, yes, None, yes]);
    let diverged = GitState {
        ahead: 1,
        behind: 3,
        ..clean()
    };
    assert_eq!(can(diverged), [no, yes, no, None, yes]);
    let other = GitState {
        branch: "essai".into(),
        branches: vec!["essai".into(), "main".into()],
        since_tag: 0,
        ..clean()
    };
    assert_eq!(can(other), [no, None, no, yes, no]);
}

#[test]
fn nothing_can_be_clicked_while_an_action_runs() {
    let h = shown(working(card(Some(Ok(changed())))), ROOT, 900.0);
    h.get_by_label("Envoi…");
    for l in ["Enregistrer", "Envoyer", "Publier une version"] {
        assert_eq!(enabled(&h, l), Some(false), "{l}");
    }
}

#[test]
fn a_click_starts_the_action_of_its_button() {
    let behind = GitState {
        behind: 3,
        ..clean()
    };
    let ahead = GitState {
        ahead: 1,
        ..clean()
    };
    let other = GitState {
        branch: "essai".into(),
        ..clean()
    };
    for (s, label, what) in [
        (clean(), "Vérifier", "Vérification auprès de GitHub"),
        (behind, "↓ Récupérer (3)", "Récupération"),
        (ahead, "Envoyer", "Envoi"),
        (other, "Demander la fusion dans main", "Demande de fusion"),
    ] {
        assert_eq!(started(card(Some(Ok(s))), label), Some(what), "{label}");
    }
    let commit = Draft::Commit {
        msg: "Corrige z".into(),
        by: Some(Tool::Codex),
    };
    let v = drafted(card(Some(Ok(changed()))), commit);
    assert_eq!(started(v, "Enregistrer"), Some("Enregistrement"));
    let release = Draft::Release {
        version: "v0.2.0".into(),
        notes: "- z".into(),
        by: None,
    };
    let v = drafted(card(Some(Ok(clean()))), release);
    assert_eq!(started(v, "Publier v0.2.0"), Some("Publication"));
}

#[test]
fn cancelling_a_form_brings_the_buttons_back() {
    let commit = Draft::Commit {
        msg: "Corrige z".into(),
        by: None,
    };
    let release = Draft::Release {
        version: "v0.2.0".into(),
        notes: String::new(),
        by: None,
    };
    for d in [commit, release] {
        let mut h = shown(drafted(card(Some(Ok(changed()))), d), ROOT, 900.0);
        assert_eq!(enabled(&h, "Envoyer"), None);
        h.get_by_label("Annuler").click();
        h.run_steps(2);
        assert!(h.state().drafts.is_empty() && h.state().jobs.is_empty());
        assert_eq!(enabled(&h, "Envoyer"), Some(false));
    }
}

/// Only for a project that chose an account of its own.
#[test]
fn the_project_s_github_account_is_named() {
    for width in [900.0, 420.0] {
        let own = GitState {
            account: "ada-pro".into(),
            ..clean()
        };
        shown(card(Some(Ok(own))), ROOT, width).get_by_label("Compte GitHub : ada-pro");
        let h = shown(card(Some(Ok(clean()))), ROOT, width);
        assert!(h.query_by_label_contains("Compte GitHub").is_none());
    }
}

/// The panel that puts a project on GitHub, for ada and these organisations.
fn to_publish(orgs: &[&str], missing: Option<crate::git::Missing>, width: f32) -> Harness<'static, Versions> {
    let local = GitState {
        remote: None,
        github: None,
        upstream: None,
        ..clean()
    };
    let mut v = card(Some(Ok(local)));
    v.gh_of = "p".into();
    v.gh_last = Some((true, true));
    v.owners = crate::git::Owners {
        login: "ada".into(),
        orgs: orgs.iter().map(|o| o.to_string()).collect(),
        missing,
    };
    shown(v, ROOT, width)
}

#[test]
fn a_new_repository_can_belong_to_an_organisation() {
    for width in [900.0, 420.0] {
        let mut h = to_publish(&["acme", "zeta"], None, width);
        h.get_by_label("Dépôt à créer : ada/orchestra-card");
        h.get_by_label("Propriétaire : ada (compte personnel)").click();
        h.run_steps(4);
        h.get_by_label("acme").click();
        h.run_steps(4);
        h.get_by_label("Propriétaire : acme");
        h.get_by_label("Dépôt à créer : acme/orchestra-card");
        assert!(h.state().new_repo["p"].private, "private unless asked otherwise");
        // No longer listed: the choice shown doesn't move to the personal account.
        h.state_mut().owners.orgs.clear();
        h.run_steps(2);
        h.get_by_label("Dépôt à créer : acme/orchestra-card");
        assert_eq!(enabled(&h, "Créer sur GitHub"), Some(true));
    }
}

#[test]
fn without_an_organisation_the_panel_offers_no_owner() {
    let h = to_publish(&[], None, 900.0);
    assert_eq!(enabled(&h, "Créer sur GitHub"), Some(true));
    assert!(h.query_by_label_contains("Propriétaire").is_none());
    assert!(h.query_by_label_contains("Dépôt à créer").is_none());
    // One GitHub keeps back until a single sign-on is said, not left out silently.
    to_publish(&[], Some(crate::git::Missing::Sso), 900.0).get_by_label_contains("SSO");
}

#[test]
fn a_folder_without_a_repository_says_so() {
    shown(card(None), "", 900.0)
        .get_by_label("Indiquez le dossier du projet pour suivre ses versions.");
    shown(card(None), ROOT, 900.0).get_by_label("Lecture du dépôt…");
    let h = shown(card(Some(Err("pas un dépôt".into()))), ROOT, 900.0);
    h.get_by_label("Ce dossier n'est pas encore suivi par git.");
    assert_eq!(enabled(&h, "Créer le dépôt git"), Some(true));
    let h = shown(card(Some(Err("accès refusé".into()))), ROOT, 900.0);
    h.get_by_label("Ce dossier n'est pas lisible.");
    assert_eq!(enabled(&h, "Créer le dépôt git"), None);
}
