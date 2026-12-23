//! « Mode design » of « Aperçu »: the element of the page the person clicked, as design.js
//! describes it. The script runs in the page, which may answer anything in its place: what
//! comes back is bounded and written legibly here before it is shown or kept.

use serde::Deserialize;
use std::time::Duration;

/// Lays the mode over the page if it isn't yet, and answers the element clicked since.
pub const SCRIPT: &str = include_str!("design.js");
/// Leaves the page as it was.
pub const STOP: &str = "try { window.__orchestraDesign.stop() } catch (e) {}";

/// How often the page is asked, and after how long without an answer it is asked again.
pub const EVERY: Duration = Duration::from_millis(200);
pub const PATIENCE: Duration = Duration::from_secs(2);

/// The most that is kept, in UTF-16 units as the page counts them; the same numbers are in
/// design.js, which sends one unit more when it cuts.
const HTML_MAX: usize = 2048;
const SELECTOR_MAX: usize = 1000;
const NAME_MAX: usize = 200;
const STYLE_MAX: usize = 300;
/// The longest answer read at all.
const ANSWER_MAX: usize = 1_000_000;

/// The styles kept, in the order they are shown.
const STYLES: [&str; 8] = [
    "color",
    "background-color",
    "font-family",
    "font-size",
    "font-weight",
    "margin",
    "padding",
    "border-radius",
];

/// An element chosen in the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked {
    /// Finds this element, and only it, in the page.
    pub selector: String,
    /// « button.primary »: its tag and its first class.
    pub name: String,
    /// Its HTML, ending with « … » when it was longer than 2 KB.
    pub html: String,
    /// In the page's own pixels.
    pub width: u32,
    pub height: u32,
    /// CSS property and computed value.
    pub styles: Vec<(&'static str, String)>,
}

#[derive(Deserialize)]
struct Answer {
    selector: String,
    name: String,
    html: String,
    width: f64,
    height: f64,
    styles: Vec<(String, String)>,
}

/// `s` within `max` UTF-16 units, « … » after it when it was longer.
fn cut(s: &str, max: usize) -> String {
    let mut units = 0;
    let end = s.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > max
    });
    let kept = end.map_or(s, |(i, _)| &s[..i]);
    let lines: Vec<String> = kept.lines().map(crate::changes::legible).collect();
    lines.join("\n") + if end.is_some() { "…" } else { "" }
}

fn one_line(s: &str, max: usize) -> String {
    cut(&s.replace(['\n', '\r'], " "), max)
}

/// The element in `raw`, what the web view gives back for `SCRIPT`: a JSON text that holds the
/// page's own JSON. None: nothing was clicked, or the answer makes no sense.
pub fn read(raw: &str) -> Option<Picked> {
    if raw.len() > ANSWER_MAX {
        return None;
    }
    let said: String = serde_json::from_str(raw).ok()?;
    let a: Answer = serde_json::from_str(&said).ok()?;
    let style = |name: &'static str| {
        let (_, value) = a.styles.iter().find(|(k, _)| k == name)?;
        (!value.trim().is_empty()).then(|| (name, one_line(value, STYLE_MAX)))
    };
    let selector = one_line(&a.selector, SELECTOR_MAX);
    (!selector.trim().is_empty()).then(|| Picked {
        selector,
        name: one_line(&a.name, NAME_MAX),
        html: cut(&a.html, HTML_MAX),
        width: a.width.round() as u32,
        height: a.height.round() as u32,
        styles: STYLES.into_iter().filter_map(style).collect(),
    })
}

/// What a style is called for the person.
pub fn style_label(name: &str) -> &str {
    match name {
        "color" => crate::tr!("Couleur", "Colour"),
        "background-color" => crate::tr!("Fond", "Background"),
        "font-family" => crate::tr!("Police", "Font"),
        "font-size" => crate::tr!("Taille du texte", "Text size"),
        "font-weight" => crate::tr!("Graisse", "Weight"),
        "margin" => crate::tr!("Marge autour", "Margin"),
        "padding" => crate::tr!("Marge intérieure", "Padding"),
        "border-radius" => crate::tr!("Rayon des coins", "Corner radius"),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What the web view hands over for an element: JSON in a JSON text.
    fn raw(v: serde_json::Value) -> String {
        serde_json::to_string(&v.to_string()).unwrap()
    }

    #[test]
    fn a_clicked_element_is_read() {
        let p = read(&raw(json!({
            "selector": "#menu > button.primary",
            "name": "button.primary",
            "html": "<button class=\"primary\">\n\tEnvoyer\n</button>",
            "width": 120, "height": 36,
            // In any order, with one that isn't asked for and an empty one.
            "styles": [["margin", "0px"], ["cursor", "pointer"], ["color", "rgb(1, 2, 3)"],
                ["padding", ""]],
        })))
        .unwrap();
        assert_eq!(p.selector, "#menu > button.primary");
        assert_eq!(
            (p.name.as_str(), p.width, p.height),
            ("button.primary", 120, 36)
        );
        assert_eq!(p.html, "<button class=\"primary\">\n    Envoyer\n</button>");
        assert_eq!(
            p.styles,
            [
                ("color", "rgb(1, 2, 3)".to_string()),
                ("margin", "0px".into())
            ]
        );
    }

    #[test]
    fn no_click_and_nonsense_give_nothing() {
        let no_selector = raw(json!({
            "selector": " ", "name": "p", "html": "", "width": 1, "height": 1, "styles": []
        }));
        let huge = format!("\"{}\"", "a".repeat(ANSWER_MAX));
        for s in [
            "",
            "\"\"",
            "null",
            "12",
            "\"{}\"",
            "{}",
            &no_selector,
            &huge,
        ] {
            assert_eq!(read(s), None, "{}", &s[..s.len().min(40)]);
        }
    }

    /// The page may send more than the script does, and characters that hide what they say.
    #[test]
    fn what_the_page_says_is_bounded_and_legible() {
        let long = "é".repeat(5000);
        let p = read(&raw(json!({
            "selector": long, "name": "p\n.a\u{202E}b", "html": long,
            "width": -5, "height": 1e300,
            "styles": [["color", long]],
        })))
        .unwrap();
        assert_eq!(p.html.chars().count(), HTML_MAX + 1);
        assert!(p.html.ends_with('…'));
        assert_eq!(p.selector.chars().count(), SELECTOR_MAX + 1);
        assert_eq!(p.styles[0].1.chars().count(), STYLE_MAX + 1);
        assert_eq!(p.name, "p .a<U+202E>b");
        assert_eq!((p.width, p.height), (0, u32::MAX));
    }

    /// Exactly the limit isn't cut; a character of two units isn't cut in half.
    #[test]
    fn the_limit_counts_as_the_page_does() {
        let at = "a".repeat(HTML_MAX);
        assert_eq!(cut(&at, HTML_MAX), at);
        let emoji = format!("{}😀", "a".repeat(HTML_MAX - 1));
        assert_eq!(
            cut(&emoji, HTML_MAX),
            format!("{}…", "a".repeat(HTML_MAX - 1))
        );
    }

    /// The script and this file agree on what is sent.
    #[test]
    fn the_script_sends_what_is_read() {
        for s in STYLES {
            assert!(SCRIPT.contains(&format!("'{s}'")), "{s}");
            assert_ne!(style_label(s), s);
        }
        for (field, max) in [
            ("selector(e)", SELECTOR_MAX),
            ("name(e)", NAME_MAX),
            ("html(e)", HTML_MAX),
            ("style(k)", STYLE_MAX),
        ] {
            assert!(SCRIPT.contains(&format!("cut({field}, {max})")), "{field}");
        }
        assert!(SCRIPT.contains("KEY = '__orchestraDesign'"));
    }
}
