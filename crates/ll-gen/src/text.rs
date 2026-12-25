//! Personalisation text (PLAN §4a, M2p): words as outlines in Inter
//! SemiBold (SIL Open Font License 1.1, bundled with its licence in
//! `assets/fonts/`), for engraving or scoring.
//!
//! - **Size:** set by the capital height, so "5 mm" text has 5 mm capitals.
//! - **Shapes:** each glyph's contours combine even–odd, so counters (the
//!   hole in an O) stay open. Advances and kerning (the font's GPOS `kern`
//!   pair adjustments) come from the font.
//! - **On an arc:** [`on_arc`] bends a line of text round a circle, upright
//!   along the bottom, for a rim.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};

/// Inter SemiBold.
const FONT: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.otf");

/// Text laid out on a baseline: shapes with x along the baseline from 0 and
/// y **up** from it (font units turned to µm), and the advance width.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Glyph shapes, x right, y up, µm.
    pub shapes: Vec<Shape>,
    /// The total advance, µm.
    pub width: i32,
}

/// Collects one glyph's contours, flattened.
struct Pen {
    k: f64,
    x0: f64,
    rings: Vec<Vec<Point>>,
    cur: Vec<Point>,
    last: (f64, f64),
}

impl Pen {
    fn pt(&self, x: f32, y: f32) -> (f64, f64) {
        (self.x0 + f64::from(x) * self.k, f64::from(y) * self.k)
    }
    fn push(&mut self, p: (f64, f64)) {
        #[expect(clippy::cast_possible_truncation, reason = "a glyph's point, µm")]
        let q = Point::new(libm::round(p.0) as i32, libm::round(p.1) as i32);
        if self.cur.last() != Some(&q) {
            self.cur.push(q);
        }
        self.last = p;
    }
}

/// How far a − 2b + c is from nothing: what a Bézier curve bends by at `b`.
fn bent(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    libm::hypot(a.0 - 2.0 * b.0 + c.0, a.1 - 2.0 * b.1 + c.1)
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        let p = self.pt(x, y);
        self.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last, self.pt(x1, y1), self.pt(x, y));
        let n = crate::sides::of_curve(2.0 * bent(a, b, c));
        for k in 1..=n {
            let t = f64::from(k) / f64::from(n);
            let u = 1.0 - t;
            self.push((
                u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0,
                u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1,
            ));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.last, self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        let n = crate::sides::of_curve(6.0 * bent(a, b, c).max(bent(b, c, d)));
        for k in 1..=n {
            let t = f64::from(k) / f64::from(n);
            let u = 1.0 - t;
            self.push((
                u * u * u * a.0 + 3.0 * u * u * t * b.0 + 3.0 * u * t * t * c.0 + t * t * t * d.0,
                u * u * u * a.1 + 3.0 * u * u * t * b.1 + 3.0 * u * t * t * c.1 + t * t * t * d.1,
            ));
        }
    }
    fn close(&mut self) {
        let mut r = core::mem::take(&mut self.cur);
        if r.first() == r.last() && r.len() > 1 {
            r.pop();
        }
        if r.len() >= 3 {
            // Material is counter-clockwise; even–odd sorts out the rest.
            if ll_core::flatten::area2(&r) < 0 {
                r.reverse();
            }
            self.rings.push(r);
        }
    }
}

/// The font's kerning between glyphs `a` and `b`, design units: the first
/// glyph's x-advance adjustment in the GPOS `kern` feature's pair lookups.
fn kern(face: &ttf_parser::Face<'_>, a: ttf_parser::GlyphId, b: ttf_parser::GlyphId) -> i16 {
    use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
    let Some(gpos) = face.tables().gpos else {
        return 0;
    };
    let tag = ttf_parser::Tag::from_bytes(b"kern");
    for feature in gpos.features.into_iter().filter(|f| f.tag == tag) {
        for li in feature.lookup_indices {
            let Some(lookup) = gpos.lookups.get(li) else {
                continue;
            };
            for k in 0..lookup.subtables.len() {
                let Some(PositioningSubtable::Pair(pair)) =
                    lookup.subtables.get::<PositioningSubtable<'_>>(k)
                else {
                    continue;
                };
                let found = match pair {
                    PairAdjustment::Format1 { coverage, sets } => coverage
                        .get(a)
                        .and_then(|i| sets.get(i))
                        .and_then(|set| set.get(b))
                        .map(|(v, _)| v.x_advance),
                    PairAdjustment::Format2 {
                        coverage,
                        classes,
                        matrix,
                    } => coverage
                        .get(a)
                        .and_then(|_| matrix.get((classes.0.get(a), classes.1.get(b))))
                        .map(|(v, _)| v.x_advance),
                };
                if let Some(v) = found {
                    return v;
                }
            }
        }
    }
    0
}

/// `text` as outlines with `cap` µm capitals.
///
/// # Errors
/// A character the font hasn't got, or a geometry failure.
pub fn line(text: &str, cap: i32) -> Result<Line, String> {
    spaced(text, cap, 0)
}

/// `text` as outlines with `cap` µm capitals and `extra` µm more between
/// letters (for cut text, the wood between them).
///
/// # Errors
/// A character the font hasn't got, or a geometry failure.
pub fn spaced(text: &str, cap: i32, extra: i32) -> Result<Line, String> {
    let face = ttf_parser::Face::parse(FONT, 0).map_err(|e| e.to_string())?;
    let cap_units = face.capital_height().unwrap_or(face.ascender());
    let k = f64::from(cap) / f64::from(cap_units.max(1));
    let mut x = 0.0;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut prev: Option<ttf_parser::GlyphId> = None;
    for ch in text.chars() {
        let g = face
            .glyph_index(ch)
            .ok_or_else(|| format!("the font has no `{ch}`"))?;
        if let Some(p) = prev {
            x += f64::from(kern(&face, p, g)) * k;
        }
        prev = Some(g);
        let mut pen = Pen {
            k,
            x0: x,
            rings: Vec::new(),
            cur: Vec::new(),
            last: (0.0, 0.0),
        };
        face.outline_glyph(g, &mut pen);
        ttf_parser::OutlineBuilder::close(&mut pen);
        // Even–odd: each contour toggles.
        let mut glyph: Vec<Shape> = Vec::new();
        for r in pen.rings {
            let p = vec![vec![r]];
            let e = |e: OpError| e.to_string();
            let both = boolean(&glyph, &p, Bool::Intersect).map_err(e)?;
            let all = boolean(&glyph, &p, Bool::Union).map_err(e)?;
            glyph = boolean(&all, &both, Bool::Difference).map_err(e)?;
        }
        shapes.extend(glyph);
        x += f64::from(face.glyph_hor_advance(g).unwrap_or(0)) * k + f64::from(extra);
    }
    #[expect(clippy::cast_possible_truncation, reason = "a line's width, µm")]
    let width = libm::round(x) as i32;
    Ok(Line { shapes, width })
}

/// `l` as stencil holes: each glyph with a counter (the middle of an O) is
/// split by a vertical bridge `bridge` µm wide through the counter's
/// middle, top to bottom, so the counter stays tied to the wood. Glyphs
/// without counters are unchanged.
///
/// # Errors
/// A geometry failure.
pub fn stencil(l: &Line, bridge: i32) -> Result<Vec<Shape>, String> {
    let mut out = Vec::new();
    for g in &l.shapes {
        if g.len() < 2 {
            out.push(g.clone());
            continue;
        }
        let ys = g.iter().flatten().map(|p| p.y);
        let (lo, hi) = (
            ys.clone().min().unwrap_or(0) - 1_000,
            ys.max().unwrap_or(0) + 1_000,
        );
        let mut cut: Vec<Shape> = vec![g.clone()];
        for counter in &g[1..] {
            let xs = counter.iter().map(|p| p.x);
            let cx = (xs.clone().min().unwrap_or(0) + xs.max().unwrap_or(0)) / 2;
            let bar = vec![vec![
                Point::new(cx - bridge / 2, lo),
                Point::new(cx + bridge / 2, lo),
                Point::new(cx + bridge / 2, hi),
                Point::new(cx - bridge / 2, hi),
            ]];
            cut = boolean(&cut, &[bar], Bool::Difference).map_err(|e| e.to_string())?;
        }
        // The counters themselves are wood, not holes: drop the inner rings.
        out.extend(cut.into_iter().map(|s| vec![s[0].clone()]));
    }
    Ok(out)
}

/// `l` bent round a circle about the origin (SVG axes, y down), upright
/// along the bottom: centred at the bottom, its baseline at radius
/// `baseline` and its capitals reaching towards the centre.
#[must_use]
pub fn on_arc(l: &Line, baseline: i32) -> Vec<Shape> {
    let r0 = f64::from(baseline);
    let half = f64::from(l.width) / 2.0;
    l.shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|ring| {
                    ring.iter()
                        .map(|p| {
                            // Along the bottom, left to right: the angle falls
                            // from past π/2 to below it.
                            let t = core::f64::consts::FRAC_PI_2 - (f64::from(p.x) - half) / r0;
                            let r = r0 - f64::from(p.y);
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "within the piece, µm"
                            )]
                            let q = Point::new(
                                libm::round(r * libm::cos(t)) as i32,
                                libm::round(r * libm::sin(t)) as i32,
                            );
                            q
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// The angle (radians, either side of the bottom) a line takes on an arc
/// at radius `baseline`.
#[must_use]
pub fn arc_half_angle(l: &Line, baseline: i32) -> f64 {
    f64::from(l.width) / 2.0 / f64::from(baseline.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_its_size_and_counters() {
        let l = line("HO", 5_000).unwrap();
        // H is one shape, O one shape with its counter.
        assert_eq!(l.shapes.len(), 2);
        assert_eq!(l.shapes[1].len(), 2, "the O keeps its hole");
        // The H's capitals are 5 mm tall.
        let ys: Vec<i32> = l.shapes[0].iter().flatten().map(|p| p.y).collect();
        let h = ys.iter().max().unwrap() - ys.iter().min().unwrap();
        assert!((h - 5_000).abs() < 30, "{h}");
        assert!(l.width > 7_000 && l.width < 12_000, "{}", l.width);
    }

    #[test]
    fn on_an_arc_the_text_sits_in_its_band() {
        let l = line("21 June 2024", 5_000).unwrap();
        let bent = on_arc(&l, 95_000);
        for p in bent.iter().flatten().flatten() {
            let r = libm::hypot(f64::from(p.x), f64::from(p.y));
            // Baseline at 95 mm, capitals 5 mm in (descenders a little out).
            assert!(r > 88_500.0 && r < 96_500.0, "{r}");
            assert!(p.y > 0, "on the bottom half");
        }
        assert!(arc_half_angle(&l, 95_000) < 0.4);
    }

    #[test]
    fn a_stencil_o_keeps_its_middle() {
        let l = line("OH", 30_000).unwrap();
        let st = stencil(&l, 2_500).unwrap();
        // The O splits into two holes either side of its bridge; the H stays
        // one.
        assert_eq!(st.len(), 3);
        assert!(st.iter().all(|s| s.len() == 1), "no rings left inside");
    }

    #[test]
    fn kerning_tucks_av_together() {
        let face = ttf_parser::Face::parse(FONT, 0).unwrap();
        let g = |c| face.glyph_index(c).unwrap();
        // Inter kerns A–V tighter, and H–H not at all.
        assert!(
            kern(&face, g('A'), g('V')) < 0,
            "{}",
            kern(&face, g('A'), g('V'))
        );
        assert_eq!(kern(&face, g('H'), g('H')), 0);
        let (av, hh) = (line("AV", 10_000).unwrap(), line("AVA", 10_000).unwrap());
        assert!(hh.width > av.width);
    }
}
