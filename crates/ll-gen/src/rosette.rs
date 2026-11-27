//! `rosette`: a banded mandala layer (PLAN §3.2–3.4). Concentric bands
//! between the hub and the rim, each with its own motif:
//!
//! - **Proportion rules (§3.3):** band heights grow outward in a geometric
//!   progression (ratio 1.25–1.6); each band's fold count is the base fold
//!   count times a power of two, chosen so a cell's aspect (2πr/n ÷ band
//!   height) is as near 1 as it can be, so n doubles in the outer bands.
//! - **Half-wedge offsets:** every other band turns by π/n, so cells
//!   interleave instead of lining up.
//! - **Replicate curves, not faces (§3.4):** each motif is one fold's curves,
//!   replicated n times; the whole set is noded at once (the arrangement), so
//!   neighbouring folds meet without slivers. Every motif has members that
//!   run across its band, so the layer stays one connected sheet.
//!
//! Motifs: `spokes` (radial bars), `zigzag` (triangles), `petals` (two arcs
//! per fold, vesica petals between diamonds), `scallop` (spokes plus an
//! outward arc per fold).

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a).
const EPS_F: i32 = 5;
/// Curves run this far past the circles they end on, µm, so every meeting
/// is a proper crossing (the overhang adds no faces worth opening).
const OVER: f64 = 200.0;

/// A band's motif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motif {
    /// Radial bars.
    Spokes,
    /// A zigzag: triangles pointing in and out.
    Zigzag,
    /// Two crossing arcs per fold: petals and diamonds.
    Petals,
    /// Spokes with an outward arc in each cell.
    Scallop,
}

impl Motif {
    /// Parses one motif name.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "spokes" => Self::Spokes,
            "zigzag" => Self::Zigzag,
            "petals" => Self::Petals,
            "scallop" => Self::Scallop,
            _ => return None,
        })
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosetteSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Inner radius of the first band (the solid hub inside it).
    pub hub: i32,
    /// Band motifs, innermost first (1–6 bands).
    pub motifs: Vec<Motif>,
    /// Band height ratio, thousandths (1250–1600).
    pub ratio_milli: u32,
    /// Base fold count (each band uses this × a power of two).
    pub folds: u32,
    /// Rotation of the whole rosette, millidegrees (per-layer progression).
    pub phase_mdeg: i32,
    /// Wall between cells.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl RosetteSpec {
    /// A 160 mm, three-band rosette.
    pub fn rosette_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            hub: 16_000,
            motifs: vec![Motif::Petals, Motif::Zigzag, Motif::Scallop],
            ratio_milli: 1_400,
            folds: 12,
            phase_mdeg: 0,
            wall: 2_500,
            corner: 1_000,
            centre_hole: 10_000,
            hang_hole: 4_000,
        }
    }

    /// Band edges, innermost first: (inner, outer) radius, µm.
    pub fn bands(&self) -> Vec<(f64, f64)> {
        let (r_in, r_out) = (f64::from(self.hub), f64::from(self.diameter / 2 - self.rim));
        let b = self.motifs.len().max(1);
        let q = f64::from(self.ratio_milli) / 1000.0;
        let bi = i32::try_from(b).unwrap_or(1);
        // h0 (1 + q + … + q^(b−1)) = r_out − r_in.
        let sum = if (q - 1.0).abs() < 1e-9 {
            f64::from(bi)
        } else {
            (libm::pow(q, f64::from(bi)) - 1.0) / (q - 1.0)
        };
        let h0 = (r_out - r_in) / sum;
        let mut out = Vec::with_capacity(b);
        let mut r = r_in;
        for k in 0..bi {
            let h = h0 * libm::pow(q, f64::from(k));
            out.push((r, r + h));
            r += h;
        }
        out
    }

    /// Each band's fold count: `folds` × 2^k with the cell aspect nearest 1.
    pub fn band_folds(&self) -> Vec<u32> {
        self.bands()
            .iter()
            .map(|&(a, b)| {
                let (mid, h) = ((a + b) / 2.0, b - a);
                let mut best = (f64::MAX, self.folds);
                let mut n = self.folds.max(3);
                while n <= 192 {
                    let aspect = core::f64::consts::TAU * mid / f64::from(n) / h;
                    let score = libm::fabs(libm::log(aspect));
                    if score < best.0 {
                        best = (score, n);
                    }
                    n *= 2;
                }
                best.1
            })
            .collect()
    }
}

fn polar(r: f64, a: f64) -> Point {
    Point::new(round(r * libm::cos(a)), round(r * libm::sin(a)))
}

/// Points on the circle through `a`, `m`, `b`, from `a` to `b` via `m`
/// (`steps` segments); a straight line if they're collinear.
fn arc3(a: (f64, f64), m: (f64, f64), b: (f64, f64), steps: u32) -> Vec<Point> {
    let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
    let pt = |p: (f64, f64)| Point::new(round(p.0), round(p.1));
    if d.abs() < 1e-6 {
        return vec![pt(a), pt(b)];
    }
    let sq = |p: (f64, f64)| p.0 * p.0 + p.1 * p.1;
    let cx = (sq(a) * (m.1 - b.1) + sq(m) * (b.1 - a.1) + sq(b) * (a.1 - m.1)) / d;
    let cy = (sq(a) * (b.0 - m.0) + sq(m) * (a.0 - b.0) + sq(b) * (m.0 - a.0)) / d;
    let r = libm::hypot(a.0 - cx, a.1 - cy);
    let ang = |p: (f64, f64)| libm::atan2(p.1 - cy, p.0 - cx);
    let wrap = |x: f64| {
        let t = core::f64::consts::TAU;
        x - t * libm::floor(x / t)
    };
    let (t0, tm, tb) = (ang(a), ang(m), ang(b));
    // Go the way that passes through m.
    let (ccw_m, ccw_b) = (wrap(tm - t0), wrap(tb - t0));
    let sweep = if ccw_m < ccw_b {
        ccw_b
    } else {
        ccw_b - core::f64::consts::TAU
    };
    (0..=steps)
        .map(|i| {
            let t = t0 + sweep * f64::from(i) / f64::from(steps);
            pt((cx + r * libm::cos(t), cy + r * libm::sin(t)))
        })
        .collect()
}

/// One band's curves (all folds), as arrangement paths.
fn band_paths(m: Motif, (ra, rb): (f64, f64), n: u32, phase: f64, source: &mut u32) -> Vec<Path> {
    let mut out = Vec::new();
    let w = core::f64::consts::TAU / f64::from(n);
    let mut push = |points: Vec<Point>, closed: bool, out: &mut Vec<Path>| {
        *source += 1;
        out.push(Path {
            source: *source,
            points,
            closed,
        });
    };
    let (ia, ob) = (ra - OVER, rb + OVER);
    match m {
        Motif::Spokes | Motif::Scallop => {
            for j in 0..n {
                let a = phase + w * f64::from(j);
                push(vec![polar(ia, a), polar(ob, a)], false, &mut out);
                if m == Motif::Scallop {
                    // An outward arc from spoke to spoke at 40% of the band,
                    // bulging to 70%, running a little past both spokes.
                    let rs = ra + 0.4 * (rb - ra);
                    let rm = ra + 0.7 * (rb - ra);
                    let e = OVER / rs;
                    let p = |r: f64, a: f64| (r * libm::cos(a), r * libm::sin(a));
                    push(
                        arc3(p(rs, a - e), p(rm, a + w / 2.0), p(rs, a + w + e), 24),
                        false,
                        &mut out,
                    );
                }
            }
        }
        Motif::Zigzag => {
            let pts: Vec<Point> = (0..2 * n)
                .map(|k| {
                    let a = phase + w * f64::from(k) / 2.0;
                    polar(if k % 2 == 0 { ia } else { ob }, a)
                })
                .collect();
            push(pts, true, &mut out);
        }
        Motif::Petals => {
            // Two arcs per fold, from the inner circle at the fold line to
            // the outer circle at the next fold line, bulging each way:
            // neighbouring folds' arcs cross, making petals and diamonds.
            let p = |r: f64, a: f64| (r * libm::cos(a), r * libm::sin(a));
            for j in 0..n {
                let a = phase + w * f64::from(j);
                for dir in [1.0, -1.0] {
                    let mid_r = (ra + rb) / 2.0;
                    let mid_a = a + dir * w * 0.5;
                    push(
                        arc3(
                            p(ia, a),
                            p(mid_r, mid_a + dir * w * 0.12),
                            p(ob, a + dir * w),
                            32,
                        ),
                        false,
                        &mut out,
                    );
                }
            }
        }
    }
    out
}

/// The rosette's holes: (round holes, opened cells).
pub fn rosette(
    spec: &RosetteSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let bands = spec.bands();
    let folds = spec.band_folds();
    let mut paths = Vec::new();
    let ring = |source: u32, r: f64, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * round(r), true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, f64::from(spec.hub), &mut paths);
    for (k, &(_, b)) in bands.iter().enumerate() {
        ring(1 + u32::try_from(k).unwrap_or(0), b, &mut paths);
    }
    let phase0 = f64::from(spec.phase_mdeg) / 1000.0 * core::f64::consts::PI / 180.0
        - core::f64::consts::FRAC_PI_2;
    let mut source = 100;
    for (k, (&m, (&band, &n))) in spec.motifs.iter().zip(bands.iter().zip(&folds)).enumerate() {
        // Every other band turns by half a wedge (π/n).
        let half = if k % 2 == 1 {
            core::f64::consts::PI / f64::from(n)
        } else {
            0.0
        };
        paths.extend(band_paths(m, band, n, phase0 + half, &mut source));
    }
    let all = faces(&node(&paths));
    let (lo, hi) = (i64::from(spec.hub), i64::from(spec.diameter / 2 - spec.rim));
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| {
            let n = i64::try_from(f.outer.len()).unwrap_or(1).max(1);
            let cx = f.outer.iter().map(|p| i64::from(p.x)).sum::<i64>() / n;
            let cy = f.outer.iter().map(|p| i64::from(p.y)).sum::<i64>() / n;
            let r2 = cx * cx + cy * cy;
            r2 > lo * lo && r2 < hi * hi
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

    fn material(spec: &RosetteSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = rosette(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn bands_widen_outward_and_fill_the_annulus() {
        let s = RosetteSpec::rosette_160();
        let b = s.bands();
        assert_eq!(b.len(), 3);
        assert!((b[0].0 - 16_000.0).abs() < 1e-6 && (b[2].1 - 68_000.0).abs() < 1e-6);
        let h: Vec<f64> = b.iter().map(|(a, z)| z - a).collect();
        assert!((h[1] / h[0] - 1.4).abs() < 1e-9 && (h[2] / h[1] - 1.4).abs() < 1e-9);
        let n = s.band_folds();
        assert!(
            n.windows(2).all(|w| w[0] <= w[1]),
            "folds never drop outward: {n:?}"
        );
        assert!(
            n.iter().all(|k| k % 12 == 0),
            "multiples of the base: {n:?}"
        );
    }

    #[test]
    fn every_motif_cuts_one_clean_connected_sheet() {
        for motifs in [
            vec![Motif::Petals, Motif::Zigzag, Motif::Scallop],
            vec![Motif::Spokes, Motif::Petals],
            vec![Motif::Zigzag, Motif::Spokes, Motif::Zigzag, Motif::Petals],
        ] {
            let spec = RosetteSpec {
                motifs: motifs.clone(),
                ..RosetteSpec::rosette_160()
            };
            let (m, opened) = material(&spec);
            assert!(
                opened.holes.len() > 40,
                "{motifs:?}: {} holes",
                opened.holes.len()
            );
            assert!(connectivity(&m).is_empty(), "{motifs:?} falls apart");
            assert!(
                min_width(&m, 2_000, 10).unwrap().is_empty(),
                "{motifs:?} thin walls"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "{motifs:?} narrow gaps"
            );
        }
    }

    #[test]
    fn deterministic_and_the_phase_turns_it() {
        let s = RosetteSpec::rosette_160();
        assert_eq!(
            rosette(&s, 2_500, 10).unwrap(),
            rosette(&s, 2_500, 10).unwrap()
        );
        let turned = RosetteSpec {
            phase_mdeg: 7_500,
            ..s.clone()
        };
        assert_ne!(
            rosette(&s, 2_500, 10).unwrap(),
            rosette(&turned, 2_500, 10).unwrap()
        );
    }
}
