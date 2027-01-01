//! The welcome's live preview: a miniature of norte in the layout, theme and
//! icons being chosen, built from the real layout presets and a fixed
//! sample listing (spec 2027-01-01). Pure geometry and rows; each frontend
//! paints it with its own widgets.

use norte_i18n::{Lang, t_in};

use super::wizard::PreviewSpec;
use crate::layout::{KindRegistry, Rect, presets, resolve};

/// One slot of the miniature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSlot {
    /// Where, inside the area given.
    pub rect: Rect,
    /// Its kind (`browser`, `places`, `viewer`…).
    pub kind: String,
    /// What it shows.
    pub rows: Vec<PreviewRow>,
    /// The focused listing.
    pub active: bool,
}

/// One line of a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRow {
    /// The picture, when icons are on (an emoji: what the terminal's font
    /// must be able to draw — the point of showing it).
    pub icon: &'static str,
    /// The ASCII badge, when they are off.
    pub badge: &'static str,
    /// The name or the line.
    pub name: String,
    /// Right-aligned: a size, a count.
    pub right: String,
    /// A folder (painted in the directory role).
    pub dir: bool,
    /// Under the cursor.
    pub selected: bool,
}

fn row(icon: &'static str, badge: &'static str, name: &str, right: &str, dir: bool) -> PreviewRow {
    PreviewRow {
        icon,
        badge,
        name: name.to_owned(),
        right: right.to_owned(),
        dir,
        selected: false,
    }
}

fn listing() -> Vec<PreviewRow> {
    vec![
        row("↰", "..", "..", "", true),
        row("📁", "DIR", "photos", "128", true),
        row("📁", "DIR", "projects", "12", true),
        row("📝", "MD", "README.md", "4.1K", false),
        row("📄", "PDF", "report.pdf", "2.3M", false),
        row("📊", "CSV", "data.csv", "88K", false),
        row("📝", "TXT", "notes.txt", "912", false),
    ]
}

fn rows_for(kind: &str, lang: Lang) -> Vec<PreviewRow> {
    match kind {
        "browser" => listing(),
        "places" => vec![
            row("💽", "HD", "/", "", true),
            row("💾", "USB", "usb", "", true),
            row("★", "*", "projects", "", true),
            row("★", "*", "photos", "", true),
        ],
        "viewer" => vec![
            row("", "", "# README", "", false),
            row("", "", "", "", false),
            row("", "", &t_in(lang, "wizard-preview-readme"), "", false),
        ],
        "metadata" => vec![
            row("", "", "README.md", "", false),
            row("", "", "4.1K", "", false),
            row("", "", "rw-r--r--", "", false),
        ],
        "tasks" | "processes" => vec![row(
            "✓",
            "OK",
            &t_in(lang, "wizard-preview-task"),
            "100%",
            false,
        )],
        "status" => vec![row("", "", "~/projects", "", false)],
        _ => Vec::new(),
    }
}

/// The miniature of `spec.layout` laid out in `area`: the real preset
/// through the real resolver, so what is chosen is what opens. A name that
/// is not a factory preset is drawn as `orthodox`.
#[must_use]
pub fn preview(spec: &PreviewSpec, area: Rect, lang: Lang) -> Vec<PreviewSlot> {
    let Some(tree) = presets::tree(&spec.layout)
        .ok()
        .or_else(|| presets::tree("orthodox").ok())
    else {
        return Vec::new();
    };
    let resolved = resolve(area, &tree, &KindRegistry::builtin());
    let mut first_browser = true;
    resolved
        .placements
        .iter()
        .filter_map(|(id, rect)| {
            let kind = tree.kind_of(*id)?.as_str().to_owned();
            let mut rows = rows_for(&kind, lang);
            let active = kind == "browser" && std::mem::take(&mut first_browser);
            if active && let Some(r) = rows.get_mut(1) {
                r.selected = true;
            }
            Some(PreviewSlot {
                rect: *rect,
                kind,
                rows,
                active,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(layout: &str) -> PreviewSpec {
        PreviewSpec {
            layout: layout.into(),
            theme: "default".into(),
            icons: true,
        }
    }

    const AREA: Rect = Rect::new(2, 1, 60, 20);

    fn kinds(layout: &str) -> Vec<String> {
        preview(&spec(layout), AREA, Lang::En)
            .into_iter()
            .map(|s| s.kind)
            .collect()
    }

    fn browsers(layout: &str) -> usize {
        kinds(layout).iter().filter(|k| *k == "browser").count()
    }

    #[test]
    fn the_preview_takes_the_layout_shape() {
        assert_eq!(browsers("simple"), 1);
        assert_eq!(browsers("orthodox"), 2);
        assert_eq!(browsers("krusader"), 2);
        assert!(kinds("krusader").contains(&"places".to_owned()));
        // `full` needs room: at 60×20 the resolver tabs the viewer away, as
        // the real screen would.
        let full: Vec<String> = preview(&spec("full"), Rect::new(0, 0, 120, 36), Lang::En)
            .into_iter()
            .map(|s| s.kind)
            .collect();
        assert!(full.contains(&"viewer".to_owned()), "{full:?}");
        assert!(full.contains(&"metadata".to_owned()), "{full:?}");
        for layout in ["simple", "orthodox", "krusader", "explorer", "full"] {
            for s in preview(&spec(layout), AREA, Lang::En) {
                let r = s.rect;
                assert!(
                    r.x >= AREA.x
                        && r.y >= AREA.y
                        && r.x + r.width <= AREA.x + AREA.width
                        && r.y + r.height <= AREA.y + AREA.height,
                    "{layout}: {r:?} outside {AREA:?}"
                );
            }
        }
    }

    #[test]
    fn only_the_first_listing_is_active_with_a_row_selected() {
        let slots = preview(&spec("orthodox"), AREA, Lang::En);
        let active: Vec<_> = slots.iter().filter(|s| s.active).collect();
        assert_eq!(active.len(), 1);
        assert!(active[0].rows[1].selected);
    }

    #[test]
    fn an_unknown_layout_falls_back_to_orthodox() {
        assert_eq!(kinds("nope"), kinds("orthodox"));
    }

    #[test]
    fn a_tiny_area_still_yields_a_listing() {
        let tiny = Rect::new(0, 0, 20, 6);
        let slots = preview(&spec("full"), tiny, Lang::En);
        assert!(slots.iter().any(|s| s.kind == "browser"), "{slots:?}");
    }
}
