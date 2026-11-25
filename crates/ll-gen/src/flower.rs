//! `flower`: Seed / Flower of Life lace (PLAN §3.1 table, §3.1a step 2).
//!
//! Equal circles of radius `r` centred on a triangular lattice of pitch `r`,
//! out to `generations` rings around the centre (1 → 7 circles, the Seed of
//! Life; 2 → 19, the Flower of Life; 3 → 37). Their arrangement's faces are
//! the familiar lens petals and curved triangles; each one is opened into a
//! hole with the face filter, so walls between petals are exactly `wall`.
//!
//! **Symbolic incidence:** every crossing and tangency of two lattice circles
//! lies on a lattice point, so each circle is generated **through its six
//! lattice neighbours**, each rounded once from its integer lattice
//! coordinates. Every circle meeting at a point therefore shares the exact
//! same vertex, and a 6-way point stays one vertex. Only the bounding circle
//! (offset so no lattice circle is tangent to it) is noded numerically.

use crate::lace::{circle, round};
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for the arcs between lattice points, µm (ε_f).
const EPS_F: f64 = 5.0;
/// Smallest hole worth cutting, µm² (PLAN §10).
pub const HOLE_MIN: i64 = 6_000_000;

/// Which faces become holes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Lens petals open, the curved triangles between them solid (the classic
    /// lace look; triangles are too small to cut at most sizes anyway).
    Petals,
    /// Every face that passes the face filter.
    All,
}

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowerSpec {
    /// Fill policy.
    pub fill: Fill,
    /// Outer diameter of the piece.
    pub diameter: i32,
    /// Solid rim width at the edge.
    pub rim: i32,
    /// Lattice rings around the centre circle (1–4).
    pub generations: u32,
    /// Wall between petals.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl FlowerSpec {
    /// A 120 mm Seed of Life (7 circles, r = 25 mm). A 19-circle Flower of
    /// Life needs about 170 mm at 2.5 mm walls (see [`FlowerSpec::min_radius`]).
    pub fn flower_120() -> Self {
        Self {
            fill: Fill::Petals,
            diameter: 120_000,
            rim: 10_000,
            generations: 1,
            wall: 2_500,
            corner: 1_000,
            hang_hole: 4_000,
        }
    }

    /// The circle radius. The outermost circles reach (g + 1)·r; the bound
    /// circle (the inside of the rim) sits one wall beyond that, so no circle
    /// is tangent to it and the gaps between the outer circles and the rim
    /// open as scalloped leaves instead of thin slivers.
    pub fn radius(&self) -> i32 {
        let inner = self.diameter / 2 - self.rim;
        let g = i32::try_from(self.generations).unwrap_or(2);
        (inner - self.wall) / (g + 1)
    }

    /// The smallest circle radius whose petals can open (PLAN §3.1 table:
    /// "minimum circle radius derived from the smallest-face inradius"). A
    /// petal is (2 − √3)·r wide; its hole needs wall/2 + max(corner, g/2) on
    /// each side of its centre line.
    pub fn min_radius(&self, min_gap: i32) -> i32 {
        let need = f64::from(self.wall / 2 + self.corner.max(min_gap / 2));
        round(2.0 * need / (2.0 - 3f64.sqrt()))
    }

    fn bound(&self) -> i32 {
        self.diameter / 2 - self.rim
    }
}

/// Lattice point (i, j) of pitch r: x = r(i + j/2), y = r·j·√3/2, rounded
/// once (the same (i, j) always gives the same point).
fn lattice(r: f64, i: i32, j: i32) -> Point {
    let (fi, fj) = (f64::from(i), f64::from(j));
    Point::new(
        round(r * (fi + fj / 2.0)),
        round(r * fj * 3f64.sqrt() / 2.0),
    )
}

/// Lattice centres within `g` rings of the origin (hex distance ≤ g).
fn centres(g: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for i in -g..=g {
        for j in -g..=g {
            let k = -i - j;
            if i.abs().max(j.abs()).max(k.abs()) <= g {
                out.push((i, j));
            }
        }
    }
    out
}

/// One lattice circle as a closed polyline through its six neighbours, with
/// the arcs between them flattened at ε_f.
fn lattice_circle(r: f64, i: i32, j: i32) -> Vec<Point> {
    // Neighbours counter-clockwise from +x, at 0°, 60°, … 300°.
    const N: [(i32, i32); 6] = [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)];
    let c = (
        r * (f64::from(i) + f64::from(j) / 2.0),
        r * f64::from(j) * 3f64.sqrt() / 2.0,
    );
    // Sub-steps per 60° arc so the sagitta stays under ε_f.
    let step = 2.0 * libm::acos(1.0 - EPS_F / r);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "small positive count"
    )]
    let sub = ((core::f64::consts::FRAC_PI_3 / step).ceil() as u32).max(1);
    let mut pts = Vec::new();
    for (k, (di, dj)) in N.iter().enumerate() {
        pts.push(lattice(r, i + di, j + dj));
        let a0 = core::f64::consts::FRAC_PI_3 * f64::from(u8::try_from(k).unwrap_or(0));
        for s in 1..sub {
            let a = a0 + core::f64::consts::FRAC_PI_3 * f64::from(s) / f64::from(sub);
            pts.push(Point::new(
                round(c.0 + r * libm::cos(a)),
                round(c.1 + r * libm::sin(a)),
            ));
        }
    }
    pts
}

/// Area centroid of a polygon (sampling-independent, unlike a vertex average).
fn centroid(poly: &[Point]) -> (f64, f64) {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    let n = poly.len();
    for k in 0..n {
        let (p, q) = (poly[k], poly[(k + 1) % n]);
        let (px, py, qx, qy) = (
            f64::from(p.x),
            f64::from(p.y),
            f64::from(q.x),
            f64::from(q.y),
        );
        let c = px * qy - qx * py;
        a += c;
        x += (px + qx) * c;
        y += (py + qy) * c;
    }
    if a == 0.0 {
        return (0.0, 0.0);
    }
    (x / (3.0 * a), y / (3.0 * a))
}

/// The flower's holes: (the hang hole as a contour, opened petals as shapes,
/// faces left solid).
pub fn flower(
    spec: &FlowerSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let g = i32::try_from(spec.generations.clamp(1, 4)).unwrap_or(2);
    let r = f64::from(spec.radius());
    let mut paths: Vec<Path> = centres(g)
        .into_iter()
        .enumerate()
        .map(|(k, (i, j))| Path {
            source: u32::try_from(k + 1).unwrap_or(0),
            points: lattice_circle(r, i, j),
            closed: true,
        })
        .collect();
    let bound = spec.bound();
    let mut b = flatten(&circle(0, 0, 2 * bound, true), 5);
    b.dedup();
    paths.push(Path {
        source: 0,
        points: b,
        closed: true,
    });
    let all = faces(&node(&paths));
    // Only faces inside the bound (the outside is the solid rim). With the
    // Petals policy, the curved triangles stay solid: a triangle's centroid
    // sits at thirds of the lattice and its area is (√3/2 − 3·(π/3 − √3/2))/2·r²
    // ≈ 0.161 r². (Toward the pattern's edge, where outer circles are
    // missing, petals and triangles merge into larger leaves: those open.)
    let lim = i64::from(bound);
    let tri_area = (3f64.sqrt() / 2.0 - 3.0 * (core::f64::consts::FRAC_PI_3 - 3f64.sqrt() / 2.0))
        / 2.0
        * r
        * r;
    let is_triangle = |cx: f64, cy: f64, area: f64| {
        let j = cy / (r * 3f64.sqrt() / 2.0);
        let i = cx / r - j / 2.0;
        let third = |v: f64| {
            let f = (3.0 * v - (3.0 * v).round()).abs();
            let whole = (v - v.round()).abs();
            f < 0.05 && whole > 0.1
        };
        third(i) && third(j) && (area - tri_area).abs() < 0.1 * tri_area
    };
    let inside: Vec<_> = all
        .into_iter()
        .filter(|f| {
            let (cx, cy) = centroid(&f.outer);
            #[expect(clippy::cast_precision_loss, reason = "µm², far below 2^52")]
            let (lim2, area) = ((lim * lim) as f64, f.area2() as f64 / 2.0);
            cx * cx + cy * cy < lim2 && (spec.fill == Fill::All || !is_triangle(cx, cy, area))
        })
        .collect();
    let opened = open_faces(&inside, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
    let mut round_holes = Vec::new();
    if spec.hang_hole > 0 {
        round_holes.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    Ok((round_holes, opened))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::arrange::snap::edges_cross;
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn neighbouring_circles_share_exact_vertices() {
        let r = 30_000.0;
        let a = lattice_circle(r, 0, 0);
        let b = lattice_circle(r, 1, 0);
        // Circles (0,0) and (1,0) cross at lattice points (0,1) and (1,−1).
        for p in [lattice(r, 0, 1), lattice(r, 1, -1)] {
            assert!(a.contains(&p) && b.contains(&p), "{p:?}");
        }
    }

    #[test]
    fn six_circles_meet_in_one_vertex() {
        // The centre of the Seed of Life is on its six outer circles.
        let r = 30_000.0;
        let paths: Vec<Path> = centres(1)
            .into_iter()
            .enumerate()
            .map(|(k, (i, j))| Path {
                source: u32::try_from(k).unwrap(),
                points: lattice_circle(r, i, j),
                closed: true,
            })
            .collect();
        let edges = node(&paths);
        for (i, e) in edges.iter().enumerate() {
            for f in &edges[i + 1..] {
                assert!(!edges_cross(e, f));
            }
        }
        let o = Point::new(0, 0);
        let degree = edges.iter().filter(|e| e.a == o || e.b == o).count();
        assert_eq!(degree, 12, "6 circles × 2 arcs at the centre");
        // Seed of Life: 6 petals in the centre circle plus 12 outer petals and
        // 6 outer triangles... the standard count of bounded faces is 6·(1+2)+…
        let f = faces(&edges);
        assert!(f.len() >= 18, "{} faces", f.len());
    }

    #[test]
    fn the_120mm_flower_is_one_clean_sheet() {
        let spec = FlowerSpec::flower_120();
        let (round_holes, opened) = flower(&spec, 2_500, 10).unwrap();
        // Seed of Life: 6 inner petals, 6 outer leaves and the clipped edges.
        assert!(
            opened.holes.len() >= 12,
            "{} petals opened",
            opened.holes.len()
        );
        assert!(
            opened.solid.is_empty(),
            "{} petals left solid",
            opened.solid.len()
        );
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round_holes, 10, 2_500)
            .unwrap()
            .material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty());
        let w = min_width(&m, 2_000, 10).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(min_gap(&m, 2_500, 10).unwrap().is_empty());
    }

    #[test]
    fn a_flower_of_life_opens_its_petals_at_170mm() {
        let spec = FlowerSpec {
            diameter: 170_000,
            generations: 2,
            ..FlowerSpec::flower_120()
        };
        assert!(
            spec.radius() >= spec.min_radius(2_500),
            "{} < {}",
            spec.radius(),
            spec.min_radius(2_500)
        );
        let (_, opened) = flower(&spec, 2_500, 10).unwrap();
        assert!(opened.holes.len() >= 36, "{} opened", opened.holes.len());
        assert!(opened.solid.is_empty(), "{} solid", opened.solid.len());
    }

    #[test]
    fn fill_all_also_tries_the_triangles() {
        let fol = FlowerSpec {
            diameter: 170_000,
            generations: 2,
            ..FlowerSpec::flower_120()
        };
        let spec = FlowerSpec {
            fill: Fill::All,
            ..fol
        };
        let (_, all) = flower(&spec, 2_500, 10).unwrap();
        let (_, petals) = flower(&fol, 2_500, 10).unwrap();
        assert!(all.holes.len() + all.solid.len() > petals.holes.len() + petals.solid.len());
    }

    #[test]
    fn deterministic() {
        let spec = FlowerSpec::flower_120();
        assert_eq!(
            flower(&spec, 2_500, 10).unwrap(),
            flower(&spec, 2_500, 10).unwrap()
        );
    }
}
