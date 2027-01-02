//! The « Code » tab of a project's page: its versions, its known vulnerabilities and the
//! outside view, one at a time, as chosen in its selector.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};

/// What the « Code » tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::app) enum CodeView {
    Versions,
    Flaws,
    /// The outside view.
    Review,
}

impl CodeView {
    fn label(self) -> &'static str {
        match self {
            CodeView::Versions => crate::tr!("Versions", "Versions"),
            CodeView::Flaws => crate::tr!("Failles", "Vulnerabilities"),
            CodeView::Review => crate::tr!("Relecture", "Review"),
        }
    }
}

/// The choices of the tab, none without code (`code`, or Git turned on by hand): the
/// versions and the vulnerabilities only with their modules (`modules`: those that are on).
pub(in crate::app) fn code_views(code: bool, modules: &[Module]) -> Vec<CodeView> {
    let git = modules.contains(&Module::Git);
    if !code && !git {
        return vec![];
    }
    let mut v = vec![];
    if git {
        if modules.contains(&Module::Versions) {
            v.push(CodeView::Versions);
        }
        v.push(CodeView::Flaws);
    }
    v.push(CodeView::Review);
    v
}

/// What the tab's label counts, in red: « 1 faille ». None when there is none.
pub(super) fn flaws_badge(cx: &Cx) -> Option<String> {
    if !cx.pr.has_module(Module::Git) {
        return None;
    }
    let n = crate::app::watch::known_count(cx.pr.folder.trim());
    (n > 0).then(|| {
        if crate::i18n::en() {
            format!("{n} vulnerabilit{}", if n == 1 { "y" } else { "ies" })
        } else {
            format!("{n} faille{}", crate::i18n::plural(n))
        }
    })
}

/// A choice and what it counts: the files changed and not saved, the known vulnerabilities.
fn counted(ui: &egui::Ui, cx: &mut Cx, view: CodeView) -> String {
    let folder = cx.pr.folder.trim();
    let n = match view {
        CodeView::Versions => cx.vers.changed_count(folder, ui.ctx()),
        CodeView::Flaws => crate::app::watch::known_count(folder),
        CodeView::Review => 0,
    };
    match n {
        0 => view.label().to_string(),
        n => format!("{} · {n}", view.label()),
    }
}

/// The tab: its selector (none for a single choice), then the choice last made on this
/// project, else the first.
pub(super) fn code_tab(ui: &mut egui::Ui, cx: &mut Cx) {
    let views = code_views(cx.pr.is_code(), &cx.pr.modules());
    let Some(&first) = views.first() else {
        return;
    };
    let kept = folded::code_view(ui.ctx(), cx.page_id);
    let mut shown = kept.filter(|v| views.contains(v)).unwrap_or(first);
    if views.len() > 1 {
        let labels: Vec<String> = views.iter().map(|&v| counted(ui, cx, v)).collect();
        let items: Vec<(CodeView, &str)> = views
            .iter()
            .copied()
            .zip(labels.iter().map(String::as_str))
            .collect();
        if kit::segmented(ui, &mut shown, &items).changed() {
            folded::set_code_view(ui.ctx(), cx.page_id, shown);
        }
        ui.add_space(16.0);
    }
    match shown {
        CodeView::Versions => {
            let folder = cx.pr.folder.trim().to_string();
            let prefer = cx.small_tasks.or(cx.live.first().map(|s| s.tool));
            let title = cx.title.clone();
            as_kit_cards(|| {
                cx.vers.manager_only = !cx.pr.role_of(&cx.team.me).may_merge();
                crate::app::versions::versions_tab(
                    ui, cx.vers, cx.page_id, &folder, &title, prefer, cx.t,
                )
            });
        }
        CodeView::Flaws => {
            let folder = cx.pr.folder.trim().to_string();
            let autonomous = cx.pr.has_module(Module::Autonomous);
            let auto = &mut cx.pr.cve_watch;
            as_kit_cards(|| {
                crate::app::watch::watch_card(ui, cx.page_id, &folder, auto, autonomous, cx.t, 0.0)
            });
        }
        CodeView::Review => outside_view::review_tab(ui, cx),
    }
}

/// The outside view of a project without a « Code » tab, opened from its menu: under its
/// name, as no tab says it.
pub(super) fn lone_review(ui: &mut egui::Ui, cx: &mut Cx) {
    ui.label(
        RichText::new(crate::tr!("Regard extérieur", "Outside view"))
            .font(typo::title(typo::CARD_TITLE))
            .color(palette::TEXT),
    );
    ui.add_space(8.0);
    outside_view::review_tab(ui, cx);
}
