//! Fractals (PLAN §4, M3a): the Sierpinski carpet and triangle as hole
//! patterns, and the Koch snowflake as an outline. Depth is capped where
//! the smallest feature would come under the wall or the smallest hole.
//!
//! - **Carpet:** a square (the largest the pattern circle holds, or
//!   `size`), its middle ninth cut out, then the middle ninth of each of
//!   the eight squares round it, and so on. At depth k the smallest holes
//!   and the narrowest walls are both S/3ᵏ, so a 300 mm carpet goes to depth
//!   4 (3.7 mm) and no further (1.2 mm at depth 5).
//! - **Triangle:** an equilateral triangle, its middle quarter (the
//!   triangle on its edge midpoints) cut out, then each corner triangle's,
//!   and so on. The cut triangles touch the kept ones along whole edges, so
//!   each is inset half a wall: the edges become the walls.
//! - **Koch snowflake:** a triangle with every edge's middle third raised
//!   into a spike, `depth` times; as an outline, its spikes are rounded
//!   where they're thinner than the wood allows.
//!
//! Holes get rounded corners (at least half the minimum gap). Lengths are
//! µm; the piece is centred on (0, 0), y down.

use crate::lace::{circle, round};
use ll_core::geom::{Contour, Point};

/// Which fractal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The Sierpinski carpet.
    Carpet,
    /// The Sierpinski triangle.
    Triangle,
}

impl Kind {
    /// The kind's name.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Carpet => "carpet",
            Kind::Triangle => "triangle",
        }
    }

    /// Parses a kind's name.
    pub fn parse(s: &str) -> Option<Self> {
        [Kind::Carpet, Kind::Triangle]
            .into_iter()
            .find(|k| k.name() == s.trim())
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FractalSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Which fractal.
    pub kind: Kind,
    /// The deepest level wanted (1–6); less where features would be too
    /// small.
    pub depth: u32,
    /// Narrowest wall.
    pub wall: i32,
    /// Smallest hole across.
    pub min_hole: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// How much smaller each hole is cut, all round; one left under
    /// `min_hole` stays solid.
    pub inset: i32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl FractalSpec {
    /// A 260 mm carpet, as deep as it goes.
    pub fn carpet_260() -> Self {
        Self {
            diameter: 260_000,
            rim: 18_000,
            kind: Kind::Carpet,
            depth: 6,
            wall: 2_500,
            min_hole: 3_000,
            corner: 1_000,
            inset: 0,
            turn_mdeg: 0,
            hang_hole: 4_000,
        }
    }

    /// The carpet's or triangle's size: the square's side or the
    /// triangle's edge, the largest the pattern circle holds.
    pub fn size(&self) -> f64 {
        let r = f64::from(self.diameter / 2 - self.rim);
        match self.kind {
            Kind::Carpet => r * core::f64::consts::SQRT_2,
            Kind::Triangle => r * libm::sqrt(3.0),
        }
    }

    /// The depth used: the wanted depth, less while the smallest holes or
    /// walls would be too small (or a triangle's holes too small to open
    /// after the half-wall inset and corner rounding).
    pub fn depth_used(&self, min_gap: i32) -> u32 {
        let s = self.size();
        let rc = f64::from(self.corner.max(min_gap / 2));
        let fits = |k: u32| match self.kind {
            Kind::Carpet => {
                let f = s / libm::pow(3.0, f64::from(k));
                f >= f64::from(self.wall) && f >= f64::from(self.min_hole.max(min_gap))
            }
            Kind::Triangle => {
                // The smallest cut triangle's inradius, less the half wall,
                // must hold the corner radius and a hole of min_hole.
                let side = s / libm::pow(2.0, f64::from(k));
                let inr = side / (2.0 * libm::sqrt(3.0)) - f64::from(self.wall) / 2.0;
                inr >= rc && 2.0 * inr >= f64::from(self.min_hole.max(min_gap))
            }
        };
        (1..=self.depth.clamp(1, 6))
            .take_while(|&k| fits(k))
            .last()
            .unwrap_or(0)
    }
}

/// The holes as polygons (corners still sharp), µm, in the piece's frame.
fn raw_holes(spec: &FractalSpec, depth: u32) -> Vec<Vec<(f64, f64)>> {
    let s = spec.size();
    let t = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
    let (ct, st) = (libm::cos(t), libm::sin(t));
    let turn = |p: (f64, f64)| (ct * p.0 - st * p.1, st * p.0 + ct * p.1);
    let mut out = Vec::new();
    match spec.kind {
        Kind::Carpet => {
            // Squares (centre, side) still to split.
            let mut level = vec![((0.0, 0.0), s)];
            for _ in 0..depth {
                let mut next = Vec::new();
                for ((cx, cy), side) in level {
                    let h = side / 6.0;
                    out.push(
                        [(-h, -h), (-h, h), (h, h), (h, -h)]
                            .map(|(x, y)| turn((cx + x, cy + y)))
                            .to_vec(),
                    );
                    let third = side / 3.0;
                    for i in -1..=1 {
                        for j in -1..=1 {
                            if i != 0 || j != 0 {
                                next.push((
                                    (cx + f64::from(i) * third, cy + f64::from(j) * third),
                                    third,
                                ));
                            }
                        }
                    }
                }
                level = next;
            }
        }
        Kind::Triangle => {
            // Upright triangles (apex up, y down) still to split.
            let r = s / libm::sqrt(3.0);
            let apex = (0.0, -r);
            let left = (-s / 2.0, r / 2.0);
            let right = (s / 2.0, r / 2.0);
            let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let mut level = vec![[apex, left, right]];
            for _ in 0..depth {
                let mut next = Vec::new();
                for [a, b, c] in level {
                    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
                    out.push([ab, bc, ca].map(turn).to_vec());
                    next.push([a, ab, ca]);
                    next.push([ab, b, bc]);
                    next.push([ca, bc, c]);
                }
                level = next;
            }
        }
    }
    out
}

/// The radius of the circle inside regular polygon `h`: twice its area over
/// the length round it.
fn inradius(h: &[(f64, f64)]) -> f64 {
    let (mut a2, mut round) = (0.0, 0.0);
    for k in 0..h.len() {
        let (p, q) = (h[k], h[(k + 1) % h.len()]);
        a2 += p.0 * q.1 - q.0 * p.1;
        round += libm::hypot(q.0 - p.0, q.1 - p.1);
    }
    if round > 0.0 { a2.abs() / round } else { 0.0 }
}

/// The holes: each fractal hole (a carpet's square as it is, a triangle's
/// inset half a wall, both by [`FractalSpec::inset`]) with rounded corners,
/// the hang hole, and the depth used.
pub fn fractal(
    spec: &FractalSpec,
    min_gap: i32,
    tol: i32,
) -> (Vec<Contour>, Vec<ll_core::ops::Shape>, u32) {
    let depth = spec.depth_used(min_gap);
    let rc = spec.corner.max(min_gap / 2 + crate::tidy::past(tol));
    let inset = spec.inset
        + match spec.kind {
            Kind::Carpet => 0,
            Kind::Triangle => spec.wall / 2,
        };
    let mut shapes = Vec::new();
    for h in raw_holes(spec, depth) {
        if spec.inset > 0
            && 2.0 * (inradius(&h) - f64::from(inset)) < f64::from(spec.min_hole.max(min_gap))
        {
            continue;
        }
        let mut pts: Vec<Point> = h
            .iter()
            .map(|p| Point::new(round(p.0), round(p.1)))
            .collect();
        if ll_core::flatten::area2(&pts) < 0 {
            pts.reverse();
        }
        let shape = vec![pts];
        // Shrink by the inset plus the corner radius, grow back by the
        // radius: the corners rounded, the triangle's edges half a wall in.
        let Ok(small) = ll_core::ops::offset(&[shape], -(inset + rc), tol) else {
            continue;
        };
        if let Ok(grown) = ll_core::ops::offset(&small, rc, tol) {
            shapes.extend(grown);
        }
    }
    let mut contours = Vec::new();
    if spec.hang_hole > 0 {
        contours.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    (contours, shapes, depth)
}

/// The Koch snowflake at `depth` (0–5), its longer side `size` µm, a point
/// up, centred on its bounding box.
pub fn koch(depth: u32, size: i32) -> Vec<(i32, i32)> {
    let s3 = libm::sqrt(3.0);
    // A triangle, point up (y down), walked so the spikes point outward.
    let mut pts = vec![(0.0, -1.0), (s3 / 2.0, 0.5), (-s3 / 2.0, 0.5)];
    for _ in 0..depth.min(5) {
        let mut next = Vec::with_capacity(pts.len() * 4);
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (dx, dy) = ((b.0 - a.0) / 3.0, (b.1 - a.1) / 3.0);
            let p = (a.0 + dx, a.1 + dy);
            let q = (a.0 + 2.0 * dx, a.1 + 2.0 * dy);
            // The spike: the middle third turned 60° outward. The triangle
            // runs clockwise on screen (y down), so outward is a turn of
            // −60° in these coordinates.
            let (c, s) = (0.5, s3 / 2.0);
            let tip = (p.0 + c * dx + s * dy, p.1 - s * dx + c * dy);
            next.extend([a, p, tip, q]);
        }
        pts = next;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &pts {
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let k = f64::from(size) / (x1 - x0).max(y1 - y0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let mut out: Vec<(i32, i32)> = pts
        .iter()
        .map(|p| (round((p.0 - cx) * k), round((p.1 - cy) * k)))
        .collect();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn the_carpet_goes_to_depth_4_at_300_mm_and_no_further() {
        // A 300 mm square: S = 300 mm needs r = 300/√2 inside the rim.
        let spec = FractalSpec {
            diameter: 2 * (212_132 + 18_000),
            ..FractalSpec::carpet_260()
        };
        assert!((spec.size() - 300_000.0).abs() < 2.0);
        assert_eq!(spec.depth_used(2_500), 4, "3.7 mm holes fit, 1.2 mm don't");
        // Holes per level: 1, 8, 64, 512.
        let (_, shapes, depth) = fractal(&spec, 2_500, 10);
        assert_eq!(depth, 4);
        assert_eq!(shapes.len(), 1 + 8 + 64 + 512);
    }

    #[test]
    fn every_fractal_cuts_one_clean_connected_sheet() {
        for spec in [
            FractalSpec::carpet_260(),
            FractalSpec {
                kind: Kind::Triangle,
                ..FractalSpec::carpet_260()
            },
            FractalSpec {
                turn_mdeg: 45_000,
                depth: 2,
                ..FractalSpec::carpet_260()
            },
            FractalSpec {
                diameter: 150_000,
                rim: 10_000,
                kind: Kind::Triangle,
                hang_hole: 3_000,
                ..FractalSpec::carpet_260()
            },
        ] {
            let (contours, shapes, depth) = fractal(&spec, 2_500, 10);
            let outline = circle(0, 0, spec.diameter, true);
            let m = cut_holes(&[outline], &contours, 10, 2_500)
                .unwrap()
                .material;
            let m = boolean(&m, &shapes, Bool::Difference).unwrap();
            let what = format!(
                "{:?} at {} mm, depth {depth}",
                spec.kind,
                spec.diameter / 1000
            );
            assert!(depth >= 2, "{what}");
            assert!(connectivity(&m).is_empty(), "{what} falls apart");
            assert!(
                min_width(&m, 2_400, 10).unwrap().is_empty(),
                "{what}: thin walls"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "{what}: narrow gaps"
            );
        }
    }

    #[test]
    fn the_triangles_levels_count_up_by_three() {
        let spec = FractalSpec {
            kind: Kind::Triangle,
            depth: 3,
            ..FractalSpec::carpet_260()
        };
        let (_, shapes, depth) = fractal(&spec, 2_500, 10);
        assert_eq!(depth, 3);
        assert_eq!(shapes.len(), 1 + 3 + 9);
    }

    #[test]
    fn koch_has_three_times_four_to_the_depth_corners() {
        for d in 0..=4 {
            let p = koch(d, 200_000);
            assert_eq!(p.len(), 3 * 4_usize.pow(d));
            let (x0, x1) = p
                .iter()
                .fold((i32::MAX, i32::MIN), |b, q| (b.0.min(q.0), b.1.max(q.0)));
            let (y0, y1) = p
                .iter()
                .fold((i32::MAX, i32::MIN), |b, q| (b.0.min(q.1), b.1.max(q.1)));
            assert!(((x1 - x0).max(y1 - y0) - 200_000).abs() <= 2);
            assert!((x0 + x1).abs() <= 2 && (y0 + y1).abs() <= 2);
        }
        // Spikes outward: from depth 1 its six main points span √3/2 as
        // wide as high (spikes turned inward would leave the triangle's
        // 2/√3).
        let p = koch(3, 200_000);
        let (x0, x1) = p
            .iter()
            .fold((i32::MAX, i32::MIN), |b, q| (b.0.min(q.0), b.1.max(q.0)));
        let (y0, y1) = p
            .iter()
            .fold((i32::MAX, i32::MIN), |b, q| (b.0.min(q.1), b.1.max(q.1)));
        let ratio = f64::from(x1 - x0) / f64::from(y1 - y0);
        assert!((ratio - libm::sqrt(3.0) / 2.0).abs() < 0.01, "{ratio}");
    }
}
