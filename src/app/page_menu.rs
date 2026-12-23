//! The menu of a page in the new interface (`kit::menu`): the same under the « … » of the bar
//! over the page and with a right click in the Wiki's tree. A project has its own
//! (`projects::project_menu`).

use super::chrome::relative_time;
use super::icons::Icon;
use super::parts::kit::menu::{Item, Menu};
use super::*;

/// What a row asks for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PageAsk {
    NewPage,
    NewDatabase,
    History,
    Export,
    Duplicate,
    /// Under this page (None: at the top).
    MoveTo(Option<String>),
    Reformat,
    FullWidth(bool),
    Trash,
}

/// The page a menu is for.
pub(super) struct PageFacts<'a> {
    pub page: &'a Page,
    /// Nothing can be added in it: it is in a read-only project.
    pub locked: bool,
    /// A repository's README: it lives where its file is, not moved, copied nor trashed here.
    pub readme: bool,
    /// The pages it can be moved under (id, title).
    pub move_to: &'a [(String, String)],
}

/// The pages that page `id` can be moved under (id, title): not itself nor one inside it.
pub(super) fn move_choices(ws: &Workspace, id: &str) -> Vec<(String, String)> {
    let inside = ws.descendants(id);
    let banned: HashSet<&str> = inside.iter().map(String::as_str).chain([id]).collect();
    ws.pages
        .iter()
        .filter(|p| !p.trashed && !banned.contains(p.id.as_str()) && p.database.is_none())
        .map(|p| (p.id.clone(), title_with_icon(p)))
        .collect()
}

/// The menu's rows, and what one of them asks for.
pub(super) fn rows(m: &mut Menu, f: &PageFacts) -> Option<PageAsk> {
    let mut ask = None;
    // A database holds rows, not pages.
    if !f.locked && !f.readme && f.page.database.is_none() {
        let sub = Item::new(crate::tr!("Ajouter une sous-page", "Add a subpage"));
        if m.item(sub.icon(Icon::Plus)) {
            ask = Some(PageAsk::NewPage);
        }
        let base = Item::new(crate::tr!("Ajouter une base", "Add a database"));
        if m.item(base.icon(Icon::Database)) {
            ask = Some(PageAsk::NewDatabase);
        }
    }
    m.separator();
    let help = crate::tr!(
        "Les versions gardées sur cet ordinateur, à remettre en place",
        "The versions kept on this computer, to put back"
    );
    if m.item(Item::new(crate::tr!("Historique", "History")).help(help)) {
        ask = Some(PageAsk::History);
    }
    if m.item(Item::new(crate::tr!("Exporter en Markdown", "Export as Markdown"))) {
        ask = Some(PageAsk::Export);
    }
    if !f.readme {
        if m.item(Item::new(crate::tr!("Dupliquer", "Duplicate"))) {
            ask = Some(PageAsk::Duplicate);
        }
        m.sub(Item::new(crate::tr!("Déplacer vers", "Move to")), |m| {
            let parent = f.page.parent.as_deref();
            let top = Item::new(crate::tr!("Niveau principal", "Top level"));
            if m.choice(top, parent.is_none()) {
                ask = Some(PageAsk::MoveTo(None));
            }
            for (id, title) in f.move_to {
                if m.choice(Item::new(title), parent == Some(id)) {
                    ask = Some(PageAsk::MoveTo(Some(id.clone())));
                }
            }
        });
        let help = crate::tr!(
            "Tableaux, listes et titres écrits en Markdown brut redeviennent des blocs propres",
            "Tables, lists and headings written in raw Markdown become clean blocks again"
        );
        let tidy = Item::new(crate::tr!("Remettre le texte en forme", "Reformat the text"));
        if m.item(tidy.help(help)) {
            ask = Some(PageAsk::Reformat);
        }
    }
    m.separator();
    let mut full = f.page.full_width;
    if m.check(Item::new(crate::tr!("Pleine largeur", "Full width")), &mut full) {
        ask = Some(PageAsk::FullWidth(full));
    }
    m.separator();
    if !f.readme {
        let label = crate::tr!("Mettre à la corbeille", "Move to trash");
        let question = crate::tr!(
            "Mettre cette page et ses sous-pages à la corbeille ? Tu pourras les restaurer depuis la corbeille.",
            "Move this page and its subpages to the trash? You can restore them from the trash."
        );
        if m.confirm(Item::new(label).icon(Icon::Trash).danger(), question, label) {
            ask = Some(PageAsk::Trash);
        }
    }
    m.separator();
    let blocks = &f.page.blocks;
    let words: usize = blocks.iter().map(|b| b.text.split_whitespace().count()).sum();
    m.note(&crate::trf!(
        "{words} mots · modifiée {}",
        "{words} words · edited {}",
        relative_time(f.page.updated)
    ));
    ask
}

impl NotesApp {
    /// Does what the menu of page `id` asked for.
    pub(super) fn page_asked(&mut self, id: &str, ask: PageAsk, actions: &mut Vec<Action>) {
        let own = || id.to_string();
        match ask {
            PageAsk::NewPage => actions.push(Action::NewPage(Some(own()))),
            PageAsk::NewDatabase => actions.push(Action::NewDatabase(Some(own()))),
            PageAsk::History => {
                // Shown beside the page: opened first from the tree.
                if self.view != View::Page || self.current.as_deref() != Some(id) {
                    actions.push(Action::Open(own()));
                }
                actions.push(Action::PageVersions(own()));
            }
            PageAsk::Export => actions.push(Action::Export(own())),
            PageAsk::Duplicate => actions.push(Action::Duplicate(own())),
            PageAsk::Trash => actions.push(Action::Trash(own())),
            PageAsk::MoveTo(parent) => {
                if let Some(page) = self.ws.page_mut(id) {
                    page.parent = parent;
                }
            }
            PageAsk::FullWidth(on) => {
                if let Some(page) = self.ws.page_mut(id) {
                    page.full_width = on;
                }
            }
            PageAsk::Reformat => {
                let Some(page) = self.ws.page_mut(id) else { return };
                let n = crate::store::reformat_page(page);
                self.ack(crate::trf!(
                    "{n} bloc{s} remis en forme.",
                    "{n} block{s} reformatted.",
                    s = crate::i18n::plural(n)
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parts::kit::menu;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        page: Page,
        readme: bool,
        asked: Vec<PageAsk>,
        fonts: bool,
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn opened(readme: bool) -> Harness<'static, Tested> {
        let page = Page::new("Notes", None);
        let mut h = Harness::builder().with_size([600.0, 700.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !s.fonts {
                    crate::app::setup_fonts(ui.ctx());
                    s.fonts = true;
                    return;
                }
                let more = ui.button("Plus");
                let move_to = [("p2".to_string(), "Archives".to_string())];
                let f = PageFacts { page: &s.page, locked: false, readme: s.readme, move_to: &move_to };
                if let Some(ask) = menu::show(&more, |m| rows(m, &f)).and_then(|r| r.inner) {
                    s.asked.push(ask);
                }
            },
            Tested { page, readme, asked: vec![], fonts: false },
        );
        h.run();
        click(&mut h, "Plus");
        h
    }

    /// The rows in the mockup's order, the trash last, and confirmed.
    #[test]
    fn a_page_has_the_mockups_rows() {
        let mut h = opened(false);
        let tops: Vec<f32> = [
            "Ajouter une sous-page",
            "Ajouter une base",
            "Historique",
            "Exporter en Markdown",
            "Dupliquer",
            "Déplacer vers",
            "Remettre le texte en forme",
            "Pleine largeur",
            "Mettre à la corbeille",
        ]
        .iter()
        .map(|l| h.get_by_label(l).rect().top())
        .collect();
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
        click(&mut h, "Déplacer vers");
        click(&mut h, "Archives");
        assert_eq!(h.state().asked, [PageAsk::MoveTo(Some("p2".into()))]);
        click(&mut h, "Plus");
        click(&mut h, "Pleine largeur");
        assert_eq!(h.state().asked.last(), Some(&PageAsk::FullWidth(true)));
        click(&mut h, "Mettre à la corbeille");
        assert_eq!(h.state().asked.len(), 2, "confirmed first");
        click(&mut h, "Mettre à la corbeille");
        assert_eq!(h.state().asked.last(), Some(&PageAsk::Trash));
    }

    /// A repository's README is only read here.
    #[test]
    fn a_readme_stays_where_its_file_is() {
        let h = opened(true);
        for gone in ["Ajouter une sous-page", "Dupliquer", "Déplacer vers", "Mettre à la corbeille"] {
            assert!(h.query_by_label(gone).is_none(), "{gone}");
        }
        h.get_by_label("Historique");
        h.get_by_label("Exporter en Markdown");
    }
}
