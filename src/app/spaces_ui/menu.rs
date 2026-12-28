//! The space's menu, under its name at the top of the navigation column: inviting, its members
//! and teams, the AIs it allows, its name, then another space, and taking this one off the list.

use super::super::parts::kit::menu::{self, Item, Menu};
use super::super::space_rail::{self, RailPick};
use super::*;
use crate::space::{AiRule, Space};

/// What a row asks for.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Invite,
    Members,
    /// The AIs allowed in the space, as `Space::ai_rule` and `Space::allowed_ai`.
    Allow(AiRule, Vec<String>),
    Rename(String),
    Admin,
    Reconnect,
    Add(RailPick),
    Export,
    Remove,
}

/// The space a menu is for, read before drawing.
struct Facts {
    space: Space,
    name: String,
    /// Its link to the team's server is down for good, until « Se reconnecter ».
    cut_off: bool,
    /// Where it stands with its server, empty for a space of this computer.
    server: String,
    export_dir: String,
    /// The other spaces, (id, name).
    others: Vec<(String, String)>,
}

fn rows(m: &mut Menu, f: &Facts, typed: &mut String) -> Option<Ask> {
    let mut ask = None;
    let served = f.space.server().is_some();
    let role = crate::team::Role::from_key(&f.space.role).filter(|_| served);
    let mut item = |m: &mut Menu, row: Item, then: Ask| {
        if m.item(row) {
            ask = Some(then);
        }
    };
    let invite = Item::new(crate::tr!("Inviter", "Invite"));
    item(m, invite.icon(Icon::Plus), Ask::Invite);
    let members = Item::new(crate::tr!("Membres et équipes", "Members and teams"));
    item(m, members.icon(Icon::People), Ask::Members);
    if role == Some(crate::team::Role::Admin) {
        let admin = Item::new(crate::tr!("Administrer l'espace…", "Manage the space…"));
        item(m, admin.icon(Icon::Gear), Ask::Admin);
    }
    // « Mon espace »: the person's own AIs always work there.
    let allowed = if f.space.is_local() { None } else { ai_rows(m, &f.space) };
    let help = if served {
        crate::tr!("Son nom vient du serveur de l'équipe.", "The team's server names it.")
    } else {
        ""
    };
    let rename = Item::new(crate::tr!("Renommer", "Rename")).icon(Icon::TextT);
    let renamed = m.sub(rename.enabled(!served).help(help), |m| {
        let ready = !typed.trim().is_empty() && typed.trim() != f.name;
        let hint = crate::tr!("Nom de l'espace", "Space name");
        m.field(typed, hint, crate::tr!("Renommer", "Rename"), ready)
    });
    if f.cut_off {
        let again = Item::new(crate::tr!("Se reconnecter", "Reconnect"));
        item(m, again, Ask::Reconnect);
    }
    m.separator();
    let mut added = space_rail::add_rows(m);
    if !f.others.is_empty() {
        let beside = crate::tr!("Autre espace dans une nouvelle fenêtre", "Another space in a new window");
        m.sub(Item::new(beside), |m| {
            for (id, name) in &f.others {
                if m.item(Item::new(name)) {
                    added = Some(RailPick::Window(id.clone()));
                }
            }
        });
    }
    m.separator();
    let help = crate::trf!(
        "Toutes les pages de cet espace, dans {} (dossier modifiable dans Paramètres › Importer et exporter). Rien n'est écrasé.",
        "All the pages of this space, in {} (folder set in Settings › Import and export). Nothing is overwritten.",
        f.export_dir
    );
    let export = Item::new(crate::tr!("Exporter tout en Markdown", "Export all as Markdown"));
    item(m, export.icon(Icon::Download).help(&help), Ask::Export);
    m.separator();
    let mut removed = false;
    if !f.space.is_local() {
        let remove = Item::new(crate::tr!("Retirer cet espace", "Remove this space"));
        removed = m.confirm(
            remove.icon(Icon::Trash).danger(),
            crate::tr!(
                "Retirer cet espace de la liste ? Ses fichiers restent sur cet ordinateur.",
                "Take this space off the list? Its files stay on this computer."
            ),
            crate::tr!("Retirer", "Remove"),
        );
    }
    if served {
        m.separator();
        m.note(&f.server);
        if let Some(role) = role {
            let role = role.label();
            m.note(&crate::trf!("Ton rôle : {role}", "Your role: {role}"));
        }
    }
    ask.or(allowed)
        .or(renamed
            .unwrap_or(false)
            .then(|| Ask::Rename(typed.trim().to_string())))
        .or(added.map(Ask::Add))
        .or(removed.then_some(Ask::Remove))
}

/// « IA autorisées »: whose AIs work in the space, and which of the person's own.
fn ai_rows(m: &mut Menu, s: &Space) -> Option<Ask> {
    let all = crate::setup::Ai::ALL;
    let on = all.iter().filter(|a| ai_ticked(&s.allowed_ai, a.key())).count();
    let now = match s.ai_rule {
        AiRule::NoAi => crate::tr!("Aucune", "None").to_string(),
        AiRule::SpaceOnly => crate::tr!("Celles de l'espace", "The space's").to_string(),
        AiRule::Free if on == all.len() => crate::tr!("Toutes", "All").to_string(),
        AiRule::Free => crate::trf!("{on} sur {}", "{on} of {}", all.len()),
    };
    // Set by the team's server, it is only read here.
    let mine = s.server().is_none();
    let mut ask = None;
    let row = Item::new(crate::tr!("IA autorisées", "Allowed AIs")).icon(Icon::Sparkle);
    m.sub(row.value(&now), |m| {
        let mut rules = vec![(AiRule::Free, crate::tr!("Tes IA", "Your AIs"))];
        // Only a space that provides AIs offers them: elsewhere it would mean « no AI ».
        if !mine || !s.ais.is_empty() || s.ai_rule == AiRule::SpaceOnly {
            let theirs = crate::tr!("IA de l'espace seulement", "The space's AIs only");
            rules.push((AiRule::SpaceOnly, theirs));
        }
        rules.push((AiRule::NoAi, crate::tr!("Aucune IA", "No AI")));
        for (rule, label) in rules {
            let on = s.ai_rule == rule;
            if m.choice(Item::new(label).enabled(mine), on) && !on {
                ask = Some(Ask::Allow(rule, s.allowed_ai.clone()));
            }
        }
        if s.ai_rule == AiRule::Free {
            m.separator();
            for a in all {
                let mut on = ai_ticked(&s.allowed_ai, a.key());
                if m.check(Item::new(a.label()).enabled(mine), &mut on) {
                    ask = Some(match tick_ai(&s.allowed_ai, a.key(), on) {
                        Some(now) => Ask::Allow(AiRule::Free, now),
                        None => Ask::Allow(AiRule::NoAi, vec![]),
                    });
                }
            }
        }
        m.separator();
        if !s.ais.is_empty() {
            let theirs: Vec<&str> = s.ais.iter().map(|a| a.name.as_str()).collect();
            m.note(&crate::trf!(
                "Fournies par l'espace, à la place de ton abonnement : {}.",
                "Provided by the space, instead of your subscription: {}.",
                theirs.join(", ")
            ));
        } else if s.ai_rule == AiRule::SpaceOnly {
            m.note(crate::tr!(
                "L'espace ne fournit pas encore d'IA : aucune IA ne travaille ici.",
                "The space provides no AI yet: no AI works here."
            ));
        }
        if !mine {
            m.note(crate::tr!(
                "Fixées par le serveur de l'espace.",
                "Set by the space's server."
            ));
        }
        m.note(crate::tr!(
            "Orchestra respecte cette règle ; il ne peut pas empêcher de lancer une IA hors de l'application.",
            "Orchestra keeps to this rule; it can't stop an AI being started outside the app."
        ));
    });
    ask
}

impl NotesApp {
    /// The menu of the space shown, under its `name` in the navigation column, and the
    /// « Inviter » popup it opens.
    pub(in crate::app) fn nav_space_menu(&mut self, name: &egui::Response, actions: &mut Vec<Action>) {
        let ctx = name.ctx.clone();
        let draft = egui::Id::unique("nav-space-name");
        let shown = menu::show(name, |m| {
            let space = space::current();
            let f = Facts {
                name: self.listed_name(&space),
                cut_off: space.server().is_some() && self.live.as_ref().is_none_or(|l| l.stopped()),
                server: if space.server().is_some() { self.server_line().to_string() } else { String::new() },
                export_dir: self.export_dir.to_string(),
                others: space::load()
                    .spaces
                    .into_iter()
                    .filter(|s| s.id != space.id)
                    .map(|s| (s.id, s.name))
                    .collect(),
                space,
            };
            let mut typed: String = ctx.data(|d| d.get_temp(draft)).unwrap_or_else(|| f.name.clone());
            let ask = rows(m, &f, &mut typed);
            ctx.data_mut(|d| d.insert_temp(draft, typed));
            ask
        });
        if shown.is_none() {
            ctx.data_mut(|d| d.remove::<String>(draft));
        }
        let ask = shown.and_then(|r| r.inner);
        let invite = ask == Some(Ask::Invite);
        match ask {
            None => {}
            Some(Ask::Invite) => crate::app::projects::forget_invited_project(&ctx),
            Some(Ask::Members) => self.open_settings(SettingsTab::General),
            Some(Ask::Allow(rule, allowed)) => self.change_space(|s| {
                s.ai_rule = rule;
                s.allowed_ai = allowed;
            }),
            Some(Ask::Rename(n)) => {
                if store::space_id() == LOCAL {
                    // « Mon espace » keeps its name in the settings.
                    self.ws.settings.workspace_name = n.clone();
                }
                self.change_space(|s| s.name = n);
            }
            Some(Ask::Admin) => {
                self.admin_open = true;
                self.send_admin(crate::team::AdminOp::List);
            }
            Some(Ask::Reconnect) => self.start_team(),
            Some(Ask::Add(pick)) => self.add_space(pick),
            Some(Ask::Export) => self.export_space(),
            Some(Ask::Remove) => self.remove_space(&store::space_id()),
        }
        egui::Popup::from_response(name)
            .id(egui::Id::unique("nav-space-invite"))
            .kind(egui::PopupKind::Menu)
            .open_memory(invite.then_some(egui::SetOpenCommand::Bool(true)))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.choice_invite_menu(ui, actions));
    }

    /// Changes the space shown in the list of spaces, and saves the list.
    fn change_space(&mut self, change: impl FnOnce(&mut Space)) {
        let here = store::space_id();
        let done = space::edit(|l| l.spaces.iter_mut().find(|s| s.id == here).map(change));
        if let Err(e) = done {
            self.fail(crate::trf!("Espace non enregistré : {e}", "Space not saved: {e}"));
        }
        self.dirty_since.get_or_insert_with(Instant::now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        facts: Facts,
        typed: String,
        asked: Option<Ask>,
        fonts: bool,
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }

    /// The menu open of a space of this computer, « Mon espace » or another one.
    fn opened(local: bool) -> Harness<'static, Tested> {
        let mut list = space::Spaces::default();
        let id = list.add("Atelier", space::SpaceKind::Local);
        let id = if local { LOCAL.to_string() } else { id };
        let facts = Facts {
            space: list.get(&id).unwrap().clone(),
            name: "Atelier".into(),
            cut_off: false,
            server: String::new(),
            export_dir: "~/Documents".into(),
            others: if local { vec![] } else { vec![("team".into(), "Équipe".into())] },
        };
        let mut h = Harness::builder().with_size([600.0, 700.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                let more = ui.button("Plus");
                let shown = menu::show(&more, |m| rows(m, &s.facts, &mut s.typed));
                if let Some(ask) = shown.and_then(|r| r.inner) {
                    s.asked = Some(ask);
                }
            },
            Tested { facts, typed: "Atelier".into(), asked: None, fonts: false },
        );
        h.run();
        click(&mut h, "Plus");
        h
    }

    #[test]
    fn a_space_has_the_mockups_rows() {
        let mut h = opened(false);
        let tops: Vec<f32> = [
            "Inviter",
            "Membres et équipes",
            "IA autorisées : Toutes",
            "Renommer",
            "Nouvel espace…",
            "Rejoindre un espace…",
            "Exporter tout en Markdown",
            "Retirer cet espace",
        ]
        .iter()
        .map(|l| h.get_by_label(l).rect().top())
        .collect();
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
        click(&mut h, "Retirer cet espace");
        assert_eq!(h.state().asked, None, "confirmed first");
        click(&mut h, "Retirer");
        assert_eq!(h.state().asked, Some(Ask::Remove));
    }

    /// Another space opens beside this one; alone, a space offers no other.
    #[test]
    fn another_space_opens_in_a_window_of_its_own() {
        let label = "Autre espace dans une nouvelle fenêtre";
        let mut h = opened(false);
        click(&mut h, label);
        click(&mut h, "Équipe");
        let beside = Ask::Add(RailPick::Window("team".into()));
        assert_eq!(h.state().asked, Some(beside));
        assert!(opened(true).query_by_label(label).is_none());
    }

    /// « Mon espace » stays, and the person's AIs always work there.
    #[test]
    fn my_own_space_is_not_removed_nor_limited() {
        let h = opened(true);
        assert!(h.query_by_label("Retirer cet espace").is_none());
        assert!(h.query_by_label("IA autorisées : Toutes").is_none());
        h.get_by_label("Renommer");
    }

    #[test]
    fn its_ais_and_its_name_change_from_the_menu() {
        let mut h = opened(false);
        click(&mut h, "IA autorisées : Toutes");
        let first = crate::setup::Ai::ALL[0];
        click(&mut h, first.label());
        let left = tick_ai(&[], first.key(), false).unwrap();
        assert_eq!(h.state().asked, Some(Ask::Allow(AiRule::Free, left)));
        click(&mut h, "Aucune IA");
        assert_eq!(h.state().asked, Some(Ask::Allow(AiRule::NoAi, vec![])));

        click(&mut h, "Plus");
        click(&mut h, "Renommer");
        h.state_mut().typed = "Studio".into();
        h.run_steps(24);
        click(&mut h, "Renommer");
        assert_eq!(h.state().asked, Some(Ask::Rename("Studio".into())));
    }
}
