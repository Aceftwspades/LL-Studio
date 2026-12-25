//! `checker`: Vasarely-style op-art (PLAN §4's domain-warp operator, M3a;
//! its default, crossing grids, after his *Vega* series): a square grid
//! warped by a bulge, every other cell cut out. Two layers spaced apart,
//! one opening the even cells and the other the odd, read from the front as
//! one checkerboard swelling toward you, half its squares recessed.
//!
//! - The grid lines are sampled every millimetre and warped before noding
//!   (the operator's rule: curves, never faces), with the rim's circle.
//! - The bulge is clamped so no cell is squeezed below what a wall, a gap
//!   and two corner radii need (see [`crate::warp`]).
//! - Which cells open: a cell's centre, un-warped, names its square (i, j);
//!   it opens when i + j has the layer's parity. A cell centre is at the
//!   piece's centre (the crop rule).
//!
//! Lengths are µm; the piece is centred on (0, 0).

use crate::lace::{circle, round};
use crate::warp::Warp;
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a).
const EPS_F: i32 = 5;

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckerSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The grid's pitch before warping.
    pub pitch: i32,
    /// The bulge's strength, thousandths (the centre magnified about
    /// 1 + this/1000 times).
    pub bulge_milli: i32,
    /// The bulge's width (σ).
    pub sigma: i32,
    /// Which cells open: (i + j) mod 2.
    pub parity: u32,
    /// Wall between cells.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl CheckerSpec {
    /// A 260 mm checkerboard: 16 mm squares, the centre magnified about
    /// 2.2 times over a 50 mm bulge.
    pub fn vega_260() -> Self {
        Self {
            diameter: 260_000,
            rim: 18_000,
            pitch: 16_000,
            bulge_milli: 1_200,
            sigma: 50_000,
            parity: 0,
            wall: 2_500,
            corner: 1_000,
            hang_hole: 4_000,
        }
    }

    /// The warp used, clamped for this pitch, wall, gap and corner radius.
    pub fn warp(&self, min_gap: i32, tol: i32) -> Warp {
        let r_out = f64::from(self.diameter / 2 - self.rim);
        let rc = f64::from(self.corner.max(min_gap / 2 + crate::tidy::past(tol)));
        let need = f64::from(self.wall + min_gap) + 2.0 * rc;
        Warp::Bulge {
            k: f64::from(self.bulge_milli) / 1000.0,
            sigma: f64::from(self.sigma.max(1_000)),
            rim: r_out,
        }
        .clamped(f64::from(self.pitch), need, r_out)
    }
}

/// The holes: (round holes, opened cells).
pub fn checker(
    spec: &CheckerSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let warp = spec.warp(min_gap, tol);
    let r_out = f64::from(spec.diameter / 2 - spec.rim);
    let p = f64::from(spec.pitch);
    // The grid out past the rim: the bulge pulls the edge cells inward, so
    // go a pitch further than the rim reaches un-warped.
    let reach = warp.invert((r_out, 0.0)).0.max(r_out) + 2.0 * p;
    let mut paths = Vec::new();
    let mut ring = flatten(&circle(0, 0, 2 * round(r_out), true), EPS_F);
    ring.dedup();
    paths.push(Path {
        source: 1,
        points: ring,
        closed: true,
    });
    #[expect(clippy::cast_possible_truncation, reason = "a grid line count")]
    let k_max = libm::ceil(reach / p) as i32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "samples along a line"
    )]
    let steps = libm::ceil(2.0 * reach / 1_000.0) as u32;
    let mut source = 100;
    for k in -k_max..k_max {
        let c = (f64::from(k) + 0.5) * p;
        for vertical in [false, true] {
            let mut pts: Vec<Point> = (0..=steps)
                .map(|i| {
                    let t = -reach + 2.0 * reach * f64::from(i) / f64::from(steps);
                    let q = warp.apply(if vertical { (c, t) } else { (t, c) });
                    Point::new(round(q.0), round(q.1))
                })
                .collect();
            pts.dedup();
            source += 1;
            paths.push(Path {
                source,
                points: pts,
                closed: false,
            });
        }
    }
    let cells: Vec<_> = faces(&node(&paths))
        .into_iter()
        .filter(|f| {
            let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for (p0, q) in f.outer.iter().zip(f.outer.iter().cycle().skip(1)) {
                let (px, py, qx, qy) = (
                    f64::from(p0.x),
                    f64::from(p0.y),
                    f64::from(q.x),
                    f64::from(q.y),
                );
                let k = px * qy - qx * py;
                (a, cx, cy) = (a + k, cx + (px + qx) * k, cy + (py + qy) * k);
            }
            if a.abs() < 1.0 {
                return false;
            }
            let (x, y) = (cx / (3.0 * a), cy / (3.0 * a));
            if libm::hypot(x, y) >= r_out {
                return false;
            }
            let (u, v) = warp.invert((x, y));
            #[expect(clippy::cast_possible_truncation, reason = "a cell index")]
            let (i, j) = (libm::round(u / p) as i64, libm::round(v / p) as i64);
            (i + j).rem_euclid(2) == i64::from(spec.parity % 2)
        })
        .collect();
    let opened = open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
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
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn material(spec: &CheckerSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = checker(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn both_parities_cut_clean_and_the_centre_cells_are_biggest() {
        for parity in [0, 1] {
            let spec = CheckerSpec {
                parity,
                ..CheckerSpec::vega_260()
            };
            let (m, opened) = material(&spec);
            assert!(opened.holes.len() > 40, "{} cells", opened.holes.len());
            assert!(connectivity(&m).is_empty(), "parity {parity} falls apart");
            assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin walls");
            assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "narrow gaps");
            // The bulge: the hole nearest the centre is the largest.
            let area =
                |h: &ll_core::ops::Shape| ll_core::ops::total_area2(core::slice::from_ref(h));
            let dist = |h: &ll_core::ops::Shape| {
                let r = &h[0];
                #[expect(clippy::cast_precision_loss, reason = "a test's centre")]
                let n = r.len() as f64;
                let x = r.iter().map(|q| f64::from(q.x)).sum::<f64>() / n;
                let y = r.iter().map(|q| f64::from(q.y)).sum::<f64>() / n;
                libm::hypot(x, y)
            };
            let nearest = opened
                .holes
                .iter()
                .min_by(|a, b| dist(a).total_cmp(&dist(b)))
                .unwrap();
            let biggest = opened.holes.iter().map(area).max().unwrap();
            assert!(area(nearest) * 10 >= biggest * 9, "the centre swells");
        }
    }

    #[test]
    fn the_two_parities_share_no_cell() {
        let a = checker(&CheckerSpec::vega_260(), 2_500, 10).unwrap().1;
        let b = checker(
            &CheckerSpec {
                parity: 1,
                ..CheckerSpec::vega_260()
            },
            2_500,
            10,
        )
        .unwrap()
        .1;
        let overlap = boolean(&a.holes, &b.holes, Bool::Intersect).unwrap();
        assert!(overlap.is_empty(), "a cell open on both layers");
    }

    #[test]
    fn a_strong_bulge_is_clamped() {
        let spec = CheckerSpec {
            bulge_milli: 9_000,
            sigma: 25_000,
            ..CheckerSpec::vega_260()
        };
        let w = spec.warp(2_500, 10);
        assert!(matches!(w, Warp::Bulge { k, .. } if k < 9.0), "{w:?}");
        let (m, _) = material(&spec);
        assert!(min_gap(&m, 2_500, 10).unwrap().is_empty());
        assert!(min_width(&m, 2_400, 10).unwrap().is_empty());
    }
}
