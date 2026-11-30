//! `islamic`: Islamic star lace by the **Hankin method** (PLAN §4) on a
//! tiling, clipped to a round piece.
//!
//! From the midpoint of every polygon edge two rays leave at the contact
//! angle θ to the edge, one toward each end; the rays heading for the same
//! corner meet, giving a star in every polygon, and the lines of neighbouring
//! polygons cross at their shared edge midpoints. The strap lines become
//! walls and the spaces between them holes, through the same arrangement and
//! face filter as the web and rosette families, so every wall is `wall` wide.
//!
//! Tilings: `square` (4.4.4.4, classic θ 67.5°: eight-point stars; 45° gives a plain diagonal lattice), `hex` (6.6.6, θ 60°) and
//! `octagon` (4.8.8, θ 67.5°: the eight-point stars). A polygon is centred on
//! the piece, so the pattern is too.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Solid ring between a window and the first cells, µm.
const HUB_RING: i32 = 6_000;
/// Flattening tolerance for arrangement input, µm.
const EPS_F: i32 = 5;

/// The base tiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiling {
    /// 4.4.4.4: squares.
    Square,
    /// 6.6.6: hexagons.
    Hex,
    /// 4.8.8: octagons and squares.
    Octagon,
    /// Cairo: pentagons (angles 120°, 120°, 90°, 120°, 90°), in pairs
    /// that form hexagons crossing at right angles.
    Cairo,
}

impl Tiling {
    /// Parses a tiling name.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "square" => Self::Square,
            "hex" => Self::Hex,
            "octagon" => Self::Octagon,
            "cairo" => Self::Cairo,
            _ => return None,
        })
    }

    /// The classic contact angle, millidegrees.
    pub const fn classic_mdeg(self) -> i32 {
        match self {
            Self::Square => 67_500,
            Self::Hex => 60_000,
            Self::Octagon => 67_500,
            Self::Cairo => 60_000,
        }
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IslamicSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The tiling.
    pub tiling: Tiling,
    /// Polygon edge length.
    pub edge: i32,
    /// Contact angle θ, millidegrees (between 10° and 85°).
    pub angle_mdeg: i32,
    /// Wall (strap) width.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl IslamicSpec {
    /// A 160 mm eight-point star lace.
    pub fn star_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            tiling: Tiling::Octagon,
            edge: 14_000,
            angle_mdeg: Tiling::Octagon.classic_mdeg(),
            wall: 2_500,
            corner: 1_000,
            centre_hole: 0,
            hang_hole: 4_000,
        }
    }
}

/// A convex polygon's vertices, counter-clockwise (angles increase).
type Poly = Vec<(f64, f64)>;

/// A regular polygon: centre, vertex count, circumradius, rotation (rad).
fn regular(c: (f64, f64), n: u32, r: f64, rot: f64) -> Poly {
    let tau = core::f64::consts::TAU;
    (0..n)
        .map(|k| {
            let a = rot + tau * f64::from(k) / f64::from(n);
            (c.0 + r * libm::cos(a), c.1 + r * libm::sin(a))
        })
        .collect()
}

/// The tiling's polygons whose circumcircle reaches inside radius `reach`.
fn polygons(t: Tiling, a: f64, reach: f64) -> Vec<Poly> {
    use core::f64::consts::{FRAC_PI_4, FRAC_PI_6, PI, SQRT_2};
    let mut out = Vec::new();
    let mut add = |p: Poly| {
        let n = f64::from(u32::try_from(p.len()).unwrap_or(1).max(1));
        let c = (
            p.iter().map(|v| v.0).sum::<f64>() / n,
            p.iter().map(|v| v.1).sum::<f64>() / n,
        );
        let r = p
            .iter()
            .map(|v| libm::hypot(v.0 - c.0, v.1 - c.1))
            .fold(0.0, f64::max);
        if libm::hypot(c.0, c.1) - r < reach {
            out.push(p);
        }
    };
    let k = round(reach / a) + 3;
    match t {
        Tiling::Square => {
            // Axis-aligned squares of side a, one centred on the origin.
            for i in -k..=k {
                for j in -k..=k {
                    add(regular(
                        (f64::from(i) * a, f64::from(j) * a),
                        4,
                        a / SQRT_2,
                        FRAC_PI_4,
                    ));
                }
            }
        }
        Tiling::Hex => {
            // Pointy-top hexagons of side a: centres √3·a apart in rows,
            // rows 1.5·a apart, odd rows shifted half a step.
            let w = 3.0_f64.sqrt() * a;
            for j in -k..=k {
                for i in -k..=k {
                    let x = f64::from(i) * w + if j % 2 == 0 { 0.0 } else { w / 2.0 };
                    add(regular((x, f64::from(j) * 1.5 * a), 6, a, FRAC_PI_6));
                }
            }
        }
        Tiling::Octagon => {
            // Octagons of side a with flat edges on the axes, on a square
            // grid of pitch s = a(1 + √2); squares of side a (vertices on the
            // axes) in the gaps.
            let s = a * (1.0 + SQRT_2);
            let r8 = a / (2.0 * libm::sin(PI / 8.0));
            for i in -k..=k {
                for j in -k..=k {
                    let (x, y) = (f64::from(i) * s, f64::from(j) * s);
                    add(regular((x, y), 8, r8, PI / 8.0));
                    add(regular((x + s / 2.0, y + s / 2.0), 4, a / SQRT_2, 0.0));
                }
            }
        }
        Tiling::Cairo => {
            for p in cairo(a, k) {
                add(p);
            }
        }
    }
    out
}

/// The Cairo tiling with long edges `a`, cells `-k..=k` each way.
///
/// The four-way corners sit on a square lattice of pitch q = √3·a. Each
/// lattice cell holds one short edge b = (√3 − 1)·a through its centre,
/// horizontal where i + j is even and vertical where it's odd, whose ends
/// join the cell's two nearer corners. Each short edge borders two
/// pentagons, closed by the end of the neighbouring cell's short edge.
/// With these lengths the angles are 120°, 120°, 90°, 120°, 90°.
fn cairo(a: f64, k: i32) -> Vec<Poly> {
    let q = 3.0_f64.sqrt() * a;
    let hb = (3.0_f64.sqrt() - 1.0) * a / 2.0;
    let mut out = Vec::new();
    for i in -k..=k {
        for j in -k..=k {
            let (x0, y0) = (f64::from(i) * q - q / 2.0, f64::from(j) * q - q / 2.0);
            let (x1, y1) = (x0 + q, y0 + q);
            let (xc, yc) = (x0 + q / 2.0, y0 + q / 2.0);
            if (i + j).rem_euclid(2) == 0 {
                // Horizontal short edge L–R; the cells above and below are
                // vertical, their nearer ends B (above) and T (below).
                let (l, r) = ((xc - hb, yc), (xc + hb, yc));
                out.push(vec![(x0, y1), l, r, (x1, y1), (xc, y1 + q / 2.0 - hb)]);
                out.push(vec![(x1, y0), r, l, (x0, y0), (xc, y0 - q / 2.0 + hb)]);
            } else {
                // Vertical short edge B–T; the cells left and right are
                // horizontal.
                let (b, t) = ((xc, yc - hb), (xc, yc + hb));
                out.push(vec![b, (x1, y0), (x1 + q / 2.0 - hb, yc), (x1, y1), t]);
                out.push(vec![t, (x0, y1), (x0 - q / 2.0 + hb, yc), (x0, y0), b]);
            }
        }
    }
    // Counter-clockwise, as hankin() expects.
    for p in &mut out {
        let area: f64 = (0..p.len())
            .map(|i| {
                let (u, v) = (p[i], p[(i + 1) % p.len()]);
                u.0 * v.1 - v.0 * u.1
            })
            .sum();
        if area < 0.0 {
            p.reverse();
        }
    }
    out
}

/// The Hankin strap segments of one polygon at contact angle `theta`.
/// A strap segment, µm.
type Strap = ((f64, f64), (f64, f64));

fn hankin(p: &Poly, theta: f64, out: &mut Vec<Strap>) {
    let n = p.len();
    let v = |k: usize| p[k % n];
    let rot = |d: (f64, f64), a: f64| {
        let (s, c) = (libm::sin(a), libm::cos(a));
        (d.0 * c - d.1 * s, d.0 * s + d.1 * c)
    };
    let unit = |d: (f64, f64)| {
        let l = libm::hypot(d.0, d.1);
        (d.0 / l, d.1 / l)
    };
    for k in 0..n {
        // Edges k (v_k → v_k+1) and k+1 (v_k+1 → v_k+2) share corner v_k+1.
        let (a0, a1, a2) = (v(k), v(k + 1), v(k + 2));
        let m0 = ((a0.0 + a1.0) / 2.0, (a0.1 + a1.1) / 2.0);
        let m1 = ((a1.0 + a2.0) / 2.0, (a1.1 + a2.1) / 2.0);
        // Vertices run counter-clockwise (angles increase): inward is to the
        // left of each edge's direction.
        let u = rot(unit((a1.0 - a0.0, a1.1 - a0.1)), theta);
        let w = rot(unit((a1.0 - a2.0, a1.1 - a2.1)), -theta);
        // m0 + t·u = m1 + s·w.
        let det = u.0 * (-w.1) - u.1 * (-w.0);
        if det.abs() < 1e-9 {
            // Collinear rays (squares at 45°): the strap runs straight from
            // midpoint to midpoint.
            out.push((m0, m1));
            continue;
        }
        let (dx, dy) = (m1.0 - m0.0, m1.1 - m0.1);
        let t = (dx * (-w.1) - dy * (-w.0)) / det;
        let q = (m0.0 + t * u.0, m0.1 + t * u.1);
        out.push((m0, q));
        out.push((q, m1));
    }
}

/// The lace's holes: (round holes, opened cells).
pub fn islamic(
    spec: &IslamicSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r_out = spec.diameter / 2 - spec.rim;
    let theta =
        f64::from(spec.angle_mdeg.clamp(10_000, 85_000)) / 1000.0 * core::f64::consts::PI / 180.0;
    let mut segs = Vec::new();
    for p in polygons(
        spec.tiling,
        f64::from(spec.edge.max(1_000)),
        f64::from(r_out),
    ) {
        hankin(&p, theta, &mut segs);
    }
    // Each strap segment once (neighbours share midpoints, not segments);
    // straps far outside the rim circle are dropped.
    let lim = f64::from(r_out) + f64::from(spec.edge);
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
    // With a window, a hub circle 6 mm outside it bounds the cells, so the
    // cells next to the window keep a full wall to it.
    let r_in = if spec.centre_hole > 0 {
        spec.centre_hole / 2 + HUB_RING
    } else {
        0
    };
    if r_in > 0 {
        ring(u32::MAX, r_in, &mut paths);
    }
    let pt = |p: (f64, f64)| Point::new(round(p.0), round(p.1));
    let mut seen = std::collections::BTreeSet::new();
    for (k, (a, b)) in segs.into_iter().enumerate() {
        if libm::hypot(a.0, a.1).min(libm::hypot(b.0, b.1)) > lim {
            continue;
        }
        let (pa, pb) = (pt(a), pt(b));
        if pa == pb
            || !seen.insert(if (pa.x, pa.y) < (pb.x, pb.y) {
                (pa, pb)
            } else {
                (pb, pa)
            })
        {
            continue;
        }
        paths.push(Path {
            source: 1 + u32::try_from(k).unwrap_or(0),
            points: vec![pa, pb],
            closed: false,
        });
    }
    let all = faces(&node(&paths));
    let hi = i64::from(r_out);
    let lo = i64::from(r_in);
    // Inside the rim and outside the hub: every vertex, not an average (a
    // sliver hugging the rim circle from outside averages to inside it).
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

    fn check(spec: &IslamicSpec) -> usize {
        let (round, opened) = islamic(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "{:?} falls apart", spec.tiling);
        assert!(
            min_width(&m, 2_000, 10).unwrap().is_empty(),
            "{:?} thin",
            spec.tiling
        );
        assert!(
            min_gap(&m, 2_500, 10).unwrap().is_empty(),
            "{:?} narrow",
            spec.tiling
        );
        opened.holes.len()
    }

    #[test]
    fn every_tiling_cuts_one_clean_sheet() {
        for t in [Tiling::Square, Tiling::Hex, Tiling::Octagon, Tiling::Cairo] {
            let s = IslamicSpec {
                tiling: t,
                angle_mdeg: t.classic_mdeg(),
                ..IslamicSpec::star_160()
            };
            let n = check(&s);
            assert!(n > 20, "{t:?}: {n} holes");
        }
    }

    #[test]
    fn cairo_pentagons_have_the_classic_angles_and_tile() {
        let a = 10_000.0;
        let ps = cairo(a, 2);
        let q = 3.0_f64.sqrt() * a;
        assert_eq!(ps.len(), 2 * 5 * 5);
        let mut corners: Vec<(f64, f64)> = Vec::new();
        for p in &ps {
            assert_eq!(p.len(), 5);
            let mut angles: Vec<i64> = (0..5)
                .map(|k| {
                    let (u, v, w) = (p[(k + 4) % 5], p[k], p[(k + 1) % 5]);
                    let (d1, d2) = ((u.0 - v.0, u.1 - v.1), (w.0 - v.0, w.1 - v.1));
                    let c = (d1.0 * d2.0 + d1.1 * d2.1)
                        / (libm::hypot(d1.0, d1.1) * libm::hypot(d2.0, d2.1));
                    round(libm::acos(c).to_degrees()).into()
                })
                .collect();
            angles.sort_unstable();
            assert_eq!(angles, [90, 90, 120, 120, 120], "{p:?}");
            // Counter-clockwise, half a lattice cell each.
            let area2: f64 = (0..5)
                .map(|k| p[k].0 * p[(k + 1) % 5].1 - p[(k + 1) % 5].0 * p[k].1)
                .sum();
            assert!((area2 / 2.0 - q * q / 2.0).abs() < 1.0, "{area2}");
            corners.extend(p.iter().copied());
        }
        // No two pentagons are the same (each short edge has one on each side).
        let key = |p: &Poly| {
            let n = 5.0;
            (
                round(p.iter().map(|v| v.0).sum::<f64>() / n),
                round(p.iter().map(|v| v.1).sum::<f64>() / n),
            )
        };
        let mut keys: Vec<_> = ps.iter().map(key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ps.len());
        assert!(!corners.is_empty());
    }

    #[test]
    fn a_window_keeps_its_hub_wall() {
        let s = IslamicSpec {
            centre_hole: 60_000,
            ..IslamicSpec::star_160()
        };
        let n = check(&s);
        assert!(n > 10, "{n} holes around the window");
    }

    #[test]
    fn deterministic_and_the_angle_matters() {
        let s = IslamicSpec::star_160();
        assert_eq!(
            islamic(&s, 2_500, 10).unwrap(),
            islamic(&s, 2_500, 10).unwrap()
        );
        let other = IslamicSpec {
            angle_mdeg: 55_000,
            ..s
        };
        assert_ne!(
            islamic(&s, 2_500, 10).unwrap(),
            islamic(&other, 2_500, 10).unwrap()
        );
    }
}
