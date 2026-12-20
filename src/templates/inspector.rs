//! Template Studio's on-page measurements, in document points.

use render::templates::{Region, Theme};

/// A source line can produce several runs on the page. Inspect them as one element,
/// but keep hit testing on the runs so the gaps don't swallow links or other elements.
pub(super) fn elements(regions: &[Region]) -> Vec<Region> {
    let mut seen = std::collections::HashMap::new();
    let mut out: Vec<Region> = Vec::new();
    for r in regions {
        if r.line != 0 {
            let key = (r.kind.as_str(), r.line, r.level);
            let i = *seen.entry(key).or_insert(out.len());
            if let Some(prev) = out.get_mut(i) {
                let right = (prev.x + prev.w).max(r.x + r.w);
                let bottom = (prev.y + prev.h).max(r.y + r.h);
                prev.x = prev.x.min(r.x);
                prev.y = prev.y.min(r.y);
                prev.w = right - prev.x;
                prev.h = bottom - prev.y;
                continue;
            }
        }
        out.push(r.clone());
    }
    out
}

pub(super) fn same_element(a: &Region, b: &Region) -> bool {
    if a.line == 0 {
        a == b
    } else {
        a.kind == b.kind && a.level == b.level && a.line == b.line
    }
}

/// Illustrated templates draw only a subset of the theme. Columns are also provided by
/// the outer page layout when the template doesn't draw its own.
pub(super) fn reads(keys: Option<&[String]>, key: &str) -> bool {
    let Some(keys) = keys else { return true };
    let has = |k: &str| keys.iter().any(|s| s == k);
    key == "columns"
        || (key == "columnGap" && !has("columns"))
        || has(key)
        || (key.starts_with("bullets.") && has("bullets"))
}

#[derive(Clone, Copy)]
pub(super) struct Guide {
    pub key: &'static str,
    pub level: usize,
    pub value: f64,
    pub vertical: bool,
    pub start: f32,
    pub length: f32,
    origin: f32,
    points_per_unit: f32,
}

impl Guide {
    pub fn position(self, value: f64) -> f32 {
        self.origin + value as f32 * self.points_per_unit
    }

    pub fn dragged(self, pixels: f32, scale: f32) -> f64 {
        self.value + f64::from(pixels / scale / self.points_per_unit)
    }
}

pub(super) fn guides(
    theme: &Theme,
    keys: Option<&[String]>,
    width: f32,
    height: f32,
    regions: &[Region],
    selected: Option<&Region>,
) -> Vec<Guide> {
    let mut out = Vec::with_capacity(6);
    for (key, value, vertical, origin, points_per_unit) in [
        ("marginTop", theme.margin_top, false, 0., 72.),
        ("marginBottom", theme.margin_bottom, false, height, -72.),
        ("marginLeft", theme.margin_left, true, 0., 72.),
        ("marginRight", theme.margin_right, true, width, -72.),
    ] {
        if reads(keys, key) {
            out.push(Guide {
                key,
                level: 0,
                value,
                vertical,
                start: 0.,
                length: if vertical { height } else { width },
                origin,
                points_per_unit,
            });
        }
    }
    let Some(r) = selected else { return out };
    let mut space = |key: &'static str, value, level, origin, points_per_unit| {
        if reads(keys, key) {
            out.push(Guide {
                key,
                level,
                value,
                vertical: false,
                start: r.x,
                length: r.w,
                origin,
                points_per_unit,
            });
        }
    };
    match r.kind.as_str() {
        "heading" => {
            let level = (r.level as usize).clamp(1, theme.headings.len()) - 1;
            let h = &theme.headings[level];
            space("headings.spaceAbove", h.space_above, level, r.y, -1.);
            space("headings.spaceBelow", h.space_below, level, r.y + r.h, 1.);
        }
        "text" => space(
            "paragraphSpacing",
            theme.paragraph_spacing,
            0,
            r.y + r.h,
            1.,
        ),
        "title" | "subtitle" | "byline" => {
            let bottom = regions
                .iter()
                .filter(|p| matches!(p.kind.as_str(), "title" | "subtitle" | "byline"))
                .map(|p| p.y + p.h)
                .fold(r.y + r.h, f32::max);
            space("titleSpaceBelow", theme.title_space_below, 0, bottom, 1.);
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_follows_the_whole_heading_and_uses_its_last_style() {
        let mut th = Theme::default();
        let h = th.headings.last_mut().unwrap();
        h.space_above = 10.;
        h.space_below = 4.;
        let r = Region {
            kind: "heading".into(),
            level: 6,
            line: 7,
            x: 20.,
            y: 100.,
            w: 50.,
            h: 12.,
        };
        let runs = [
            r.clone(),
            Region {
                y: 115.,
                w: 35.,
                ..r
            },
        ];
        let items = elements(&runs);
        assert_eq!(items.len(), 1);
        let g = guides(&th, None, 612., 792., &runs, items.first());
        assert_eq!(g[4].position(g[4].value), 90.);
        assert_eq!(g[5].position(g[5].value), 131.);
        assert_eq!(g[4].dragged(-3., 0.5), 16.);
        assert_eq!(g[3].dragged(-36., 0.5), th.margin_right + 1.);
    }

    #[test]
    fn illustrated_templates_do_not_offer_unused_heading_controls() {
        let keys = [
            "headings".into(),
            "headings.size".into(),
            "marginTop".into(),
        ];
        assert!(!reads(Some(&keys), "headings.spaceBelow"));
        assert!(reads(Some(&keys), "headings.size"));
        assert!(reads(Some(&keys), "columnGap"));
        let g = guides(&Theme::default(), Some(&keys), 612., 792., &[], None);
        assert_eq!(g.iter().map(|g| g.key).collect::<Vec<_>>(), ["marginTop"]);
    }
}
