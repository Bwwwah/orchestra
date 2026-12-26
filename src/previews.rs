//! The PNG previews the Crafting Apps send back to an AI (a rendered page, a slide…), kept
//! for the person to see: on the session's card while it runs, then under its report. They
//! stay on this computer, in Orchestra's data folder, one folder per session: never in the
//! copy (`git add -A` would commit them) nor in the shared workspace.

use base64::Engine as _;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The most previews kept for one session: the latest ones.
pub const KEEP: usize = 24;
/// A bigger picture isn't kept: file size, then width or height in pixels.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_SIDE: u32 = 8000;

/// One picture a Crafting App sent back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// The app's id (`wordcraft`).
    pub app: &'static str,
    pub png: Vec<u8>,
}

/// The Crafting App a tool of Claude Code belongs to (`mcp__wordcraft__render_page`). None
/// for any other tool: only the Craft apps' pictures are kept.
pub fn craft_app_of(tool: &str) -> Option<&'static str> {
    let (server, _) = tool.strip_prefix("mcp__")?.split_once("__")?;
    crate::craft::app(server).map(|a| a.id)
}

/// The PNG pictures in the `content` of a tool's result, as Claude Code writes it in its
/// session file (`{"type":"image","source":{"data":…}}`) or as MCP names them
/// (`{"type":"image","data":…}`). Anything that isn't a real PNG of a sensible size is left
/// out.
pub fn pngs_in(content: &Value) -> Vec<Vec<u8>> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["type"] == "image")
        .filter_map(|c| c["source"]["data"].as_str().or_else(|| c["data"].as_str()))
        .filter(|d| d.len() <= MAX_BYTES / 3 * 4 + 4)
        .filter_map(|d| base64::engine::general_purpose::STANDARD.decode(d).ok())
        .filter(|png| fits(png))
        .collect()
}

/// Whether `png` is a PNG picture of a size kept.
pub fn fits(png: &[u8]) -> bool {
    png.len() <= MAX_BYTES
        && crate::clip::is_real_png(png)
        && [16, 20].iter().all(|&at| {
            u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) <= MAX_SIDE
        })
}

/// The folder of the previews of the session `run` (its id). None for an id that isn't a
/// plain name, which could lead elsewhere.
pub fn dir(run: &str) -> Option<PathBuf> {
    let plain = !run.is_empty() && run.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain.then(|| crate::store::data_dir().join("previews").join(run))
}

/// A kept preview: its file, its number in the session and its app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub path: PathBuf,
    pub number: u32,
    pub app: &'static str,
}

/// The previews kept in `dir`, oldest first.
pub fn list(dir: &Path) -> Vec<Kept> {
    let mut found: Vec<Kept> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let (number, app) = name.to_str()?.strip_suffix(".png")?.split_once('-')?;
            Some(Kept {
                number: number.parse().ok()?,
                app: crate::craft::app(app)?.id,
                path: e.path(),
            })
        })
        .collect();
    found.sort_by_key(|k| k.number);
    found
}

/// Keep `image` in `dir`; past `KEEP`, the oldest go. A number is never used twice, so a
/// file's name always means the same picture.
pub fn save(dir: &Path, image: &Image) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let kept = list(dir);
    let number = kept.last().map(|k| k.number + 1).unwrap_or(1);
    // Written aside then renamed: the window never reads half a picture.
    let part = dir.join(format!("{number:04}.part"));
    std::fs::write(&part, &image.png)?;
    std::fs::rename(&part, dir.join(format!("{number:04}-{}.png", image.app)))?;
    for old in kept.iter().take((kept.len() + 1).saturating_sub(KEEP)) {
        std::fs::remove_file(&old.path)?;
    }
    Ok(())
}

/// The report's section about these previews (empty without any).
pub fn report_note(kept: &[Kept]) -> String {
    if kept.is_empty() {
        return String::new();
    }
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for k in kept {
        let label = crate::craft::app(k.app).map(|a| a.label).unwrap_or(k.app);
        match counts.iter_mut().find(|(l, _)| *l == label) {
            Some((_, n)) => *n += 1,
            None => counts.push((label, 1)),
        }
    }
    let apps = counts
        .iter()
        .map(|(l, n)| format!("{l} × {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    crate::trf!(
        "\n## Aperçus Craft\n\n{apps} : affichés au bas de cette page, sur l'ordinateur de la session.\n",
        "\n## Craft previews\n\n{apps}: shown at the bottom of this page, on the session's computer.\n"
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The header of a PNG of `w`×`h`, enough to be taken for one.
    pub fn png(w: u32, h: u32) -> Vec<u8> {
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&w.to_be_bytes());
        png.extend_from_slice(&h.to_be_bytes());
        png
    }

    #[test]
    fn only_the_craft_apps_tools_count() {
        assert_eq!(craft_app_of("mcp__wordcraft__render_page"), Some("wordcraft"));
        for other in [
            "mcp__orchestra__take_screenshot",
            "mcp__wordcraft",
            "mcp__autre__render",
            "Read",
            "wordcraft__render",
        ] {
            assert_eq!(craft_app_of(other), None, "{other}");
        }
    }

    #[test]
    fn pictures_are_read_in_both_forms_and_checked() {
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let content = serde_json::json!([
            {"type": "text", "text": "rendu"},
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b64(&png(640, 480))}},
            {"type": "image", "mimeType": "image/png", "data": b64(&png(10, 10))},
            {"type": "image", "data": b64(b"pas une image")},
            {"type": "image", "data": b64(&png(100_000, 10))},
            {"type": "image", "data": "pas du base64 !"},
        ]);
        assert_eq!(pngs_in(&content), [png(640, 480), png(10, 10)]);
        assert!(pngs_in(&Value::String("texte seul".into())).is_empty());
    }

    #[test]
    fn only_the_latest_previews_are_kept() {
        let dir = std::env::temp_dir().join(format!("orch-previews-{}", uuid::Uuid::new_v4().simple()));
        assert!(list(&dir).is_empty());
        assert_eq!(report_note(&list(&dir)), "");
        for i in 0..KEEP + 2 {
            let app = if i == KEEP + 1 { "pdfcraft" } else { "wordcraft" };
            save(&dir, &Image { app, png: png(i as u32 + 1, 1) }).unwrap();
        }
        let kept = list(&dir);
        assert_eq!(kept.len(), KEEP);
        assert_eq!(kept[0].number, 3);
        assert_eq!(kept.last().unwrap().number, KEEP as u32 + 2);
        assert_eq!(std::fs::read(&kept[0].path).unwrap(), png(3, 1));
        let note = report_note(&kept);
        assert!(note.contains(&format!("WordCraft × {}, PdfCraft × 1", KEEP - 1)), "{note}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_session_id_never_leads_elsewhere() {
        assert!(dir("3f9a-12").is_some());
        for bad in ["", "..", "../x", "a/b", "a\\b"] {
            assert_eq!(dir(bad), None, "{bad}");
        }
    }
}
