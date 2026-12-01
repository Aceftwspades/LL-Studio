//! `penrose`: Penrose rhomb lace (PLAN §4, M3a tile sources): the P3
//! tiling of thick (72°) and thin (36°) rhombs, never repeating, its edges
//! as walls and every rhomb opened.
//!
//! - **Tiling:** a wheel of ten golden (Robinson) triangles about the
//!   centre, subdivided by the golden ratio until the rhomb edge is about
//!   `edge`. Each triangle's two legs are rhomb edges; its base is the
//!   rhomb's diagonal, shared with its mirror, and isn't drawn. The wheel
//!   gives the tiling its five-fold star at the centre.
//! - Noded and opened like every lace, so every wall is `wall` wide; rhombs
//!   too small to cut (thin ones cut by the rim) stay solid.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;
use std::collections::BTreeSet;

/// Flattening tolerance for arrangement input, µm.
const EPS_F: i32 = 5;
/// Solid ring between a window and the first cells, µm.
const HUB_RING: i32 = 6_000;
/// The golden ratio.
const PHI: f64 = 1.618_033_988_749_895;

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PenroseSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The rhombs' edge, roughly (the subdivision steps by φ).
    pub edge: i32,
    /// Wall width.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none; a solid 6 mm hub ring surrounds it).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl PenroseSpec {
    /// A 160 mm Penrose lace.
    #[must_use]
    pub fn lace_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            edge: 16_000,
            wall: 2_500,
            corner: 1_000,
            centre_hole: 0,
            hang_hole: 4_000,
        }
    }
}

type P = (f64, f64);

/// The rhomb edges covering radius `r`, edge about `edge`: point pairs.
fn rhomb_edges(r: f64, edge: f64) -> Vec<(P, P)> {
    let lerp = |a: P, b: P, t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    // (thin?, A, B, C): A the apex, B–C the base.
    let mut tris: Vec<(bool, P, P, P)> = (0..10)
        .map(|i| {
            let ang = |k: i32| core::f64::consts::PI * f64::from(k) / 10.0;
            let (b, c) = (ang(2 * i - 1), ang(2 * i + 1));
            let (mut pb, mut pc) = (
                (r * libm::cos(b), r * libm::sin(b)),
                (r * libm::cos(c), r * libm::sin(c)),
            );
            if i % 2 == 0 {
                core::mem::swap(&mut pb, &mut pc);
            }
            (true, (0.0, 0.0), pb, pc)
        })
        .collect();
    // Each step shrinks the edge by φ: the fewest steps reaching `edge`.
    let mut len = r;
    while len / PHI >= edge * 0.8 {
        len /= PHI;
        let mut next = Vec::with_capacity(tris.len() * 3);
        for (thin, a, b, c) in tris {
            if thin {
                let p = lerp(a, b, 1.0 / PHI);
                next.push((true, c, p, b));
                next.push((false, p, c, a));
            } else {
                let q = lerp(b, a, 1.0 / PHI);
                let rr = lerp(b, c, 1.0 / PHI);
                next.push((false, rr, c, a));
                next.push((false, q, rr, b));
                next.push((true, rr, q, a));
            }
        }
        tris = next;
    }
    // The legs A–B and A–C, each once.
    let key = |p: P| (round(p.0), round(p.1));
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (_, a, b, c) in tris {
        for (u, v) in [(a, b), (a, c)] {
            let (ku, kv) = (key(u), key(v));
            let k = if ku <= kv { (ku, kv) } else { (kv, ku) };
            if seen.insert(k) {
                out.push((u, v));
            }
        }
    }
    out
}

/// The lace's holes: (round holes, opened cells).
///
/// # Errors
/// A geometry failure.
pub fn penrose(
    spec: &PenroseSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r_out = spec.diameter / 2 - spec.rim;
    let r_in = if spec.centre_hole > 0 {
        spec.centre_hole / 2 + HUB_RING
    } else {
        0
    };
    let mut paths = Vec::new();
    let ring = |source: u32, r: i32, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * r, true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, r_out, &mut paths);
    if r_in > 0 {
        ring(1, r_in, &mut paths);
    }
    // A wheel a little bigger than the window, so the rim cuts it.
    let reach = f64::from(r_out) * 1.15;
    for (k, (a, b)) in rhomb_edges(reach, f64::from(spec.edge.max(6_000)))
        .into_iter()
        .enumerate()
    {
        // Edges wholly outside the window add nothing: the segment's
        // nearest point to the centre (a chord can cross the window with
        // both its ends outside).
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (-(a.0 * dx + a.1 * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
        if libm::hypot(a.0 + t * dx, a.1 + t * dy) > f64::from(r_out) + 1_000.0 {
            continue;
        }
        paths.push(Path {
            source: 10 + u32::try_from(k).unwrap_or(0),
            points: vec![
                Point::new(round(a.0), round(a.1)),
                Point::new(round(b.0), round(b.1)),
            ],
            closed: false,
        });
    }
    let all = faces(&node(&paths));
    let (lo, hi) = (i64::from(r_in), i64::from(r_out));
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| {
            f.outer.iter().all(|p| {
                let r2 = i64::from(p.x).pow(2) + i64::from(p.y).pow(2);
                r2 <= (hi + 10).pow(2) && r2 >= (lo - 10).max(0).pow(2)
            })
        })
        .collect();
    let opened = open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
    let mut round_holes = Vec::new();
    if spec.centre_hole > 0 {
        round_holes.push(circle(0, 0, spec.centre_hole, false));
    }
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
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn rhombs_have_one_edge_length() {
        let e = rhomb_edges(100_000.0, 15_000.0);
        let lens: Vec<f64> = e
            .iter()
            .map(|(a, b)| libm::hypot(a.0 - b.0, a.1 - b.1))
            .collect();
        let (lo, hi) = lens
            .iter()
            .fold((f64::MAX, 0.0_f64), |m, &l| (m.0.min(l), m.1.max(l)));
        // Every rhomb edge the same length, about 15 mm (a step of φ).
        assert!(hi - lo < 2.0, "{lo} – {hi}");
        assert!(lo > 15_000.0 * 0.8 && lo < 15_000.0 * PHI, "{lo}");
    }

    #[test]
    fn a_penrose_lace_cuts_clean() {
        for edge in [12_000, 16_000, 22_000] {
            let spec = PenroseSpec {
                edge,
                ..PenroseSpec::lace_160()
            };
            let (round_h, opened) = penrose(&spec, 2_500, 10).unwrap();
            let outline = circle(0, 0, spec.diameter, true);
            let m = cut_holes(&[outline], &round_h, 10, 2_500).unwrap().material;
            let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
            assert!(connectivity(&m).is_empty(), "edge {edge} falls apart");
            assert!(
                min_width(&m, 2_000, 10).unwrap().is_empty(),
                "edge {edge} thin"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "edge {edge} narrow"
            );
            assert!(
                opened.holes.len() > 20,
                "edge {edge}: {}",
                opened.holes.len()
            );
        }
    }
}
