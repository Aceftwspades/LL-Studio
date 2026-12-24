//! `web`: a lace band built as a **face arrangement** (PLAN §3.1, §3.1a):
//! concentric rings crossed by spokes (straight or twisted), noded with snap
//! rounding, faces traced, and every cell between the hub and the rim opened
//! into a hole with rounded corners. Walls between neighbouring cells are
//! exactly `wall` wide.

use crate::lace::{circle, round};
use ll_core::arrange::faces::{Face, faces};
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a: ε_f = 5 µm).
const EPS_F: i32 = 5;
/// Smallest hole worth cutting, µm² (PLAN §10: 6 mm² on a diode).
pub const HOLE_MIN: i64 = 6_000_000;

/// Whether `face` lies between the circles of radius `lo` and `hi` µm: a cell
/// inside the rim and outside the hub. Every corner is looked at, not their
/// average (a sliver hugging the rim's circle from outside averages to inside
/// it).
///
/// The margin covers the noding: snapping to the 10 µm grid moves a crossing
/// up to 7 µm and the rim's flattening another 5, so a cell the rim cuts can
/// have a corner 12 µm past it; 50 µm is still far thinner than any sliver
/// that could open.
pub fn between(face: &Face, lo: i32, hi: i32) -> bool {
    const MARGIN: i64 = 50;
    let far = (i64::from(hi) + MARGIN).pow(2);
    let near = (i64::from(lo) - MARGIN).max(0).pow(2);
    face.outer
        .iter()
        .all(|p| (near..=far).contains(&(i64::from(p.x).pow(2) + i64::from(p.y).pow(2))))
}

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebSpec {
    /// Outer diameter of the piece.
    pub diameter: i32,
    /// Solid rim width at the edge.
    pub rim: i32,
    /// Solid hub radius at the centre.
    pub hub: i32,
    /// Rings between hub and rim (0 = spokes only).
    pub rings: u32,
    /// Spokes.
    pub spokes: u32,
    /// Spoke twist from hub to rim, millidegrees (0 = straight).
    pub twist_mdeg: i32,
    /// Wall between cells.
    pub wall: i32,
    /// Corner radius of each hole.
    pub corner: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl WebSpec {
    /// A 70 mm web ornament.
    pub fn ornament_70() -> Self {
        Self {
            diameter: 70_000,
            rim: 8_000,
            hub: 10_000,
            rings: 1,
            spokes: 16,
            twist_mdeg: 30_000,
            wall: 2_500,
            corner: 1_000,
            centre_hole: 6_000,
            hang_hole: 3_000,
        }
    }
}

/// The web's holes: (round holes as contours, opened cells as shapes,
/// cells left solid).
pub fn web(spec: &WebSpec, min_gap: i32, tol: i32) -> Result<(Vec<Contour>, Opened), OpError> {
    let r_out = spec.diameter / 2 - spec.rim;
    let r_in = spec.hub;
    let mut paths = Vec::new();
    let mut ring = |source: u32, r: i32| {
        // Clockwise circles; orientation doesn't matter to the arrangement.
        let mut pts = flatten(&circle(0, 0, 2 * r, true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, r_out);
    ring(1, r_in);
    let n_rings = spec.rings.min(32);
    for k in 1..=n_rings {
        let r = r_in
            + (r_out - r_in) * i32::try_from(k).unwrap_or(0)
                / i32::try_from(n_rings + 1).unwrap_or(1);
        ring(1 + k, r);
    }
    // Spokes: from just inside the hub to just outside the rim circle, so they
    // cross both (the overhang is a dangling edge and adds no faces).
    let over = 200;
    let steps = 48;
    let twist = f64::from(spec.twist_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
    let tau = 2.0 * core::f64::consts::PI;
    for s in 0..spec.spokes {
        let a0 = tau * f64::from(s) / f64::from(spec.spokes) - core::f64::consts::FRAC_PI_2;
        let (ra, rb) = (f64::from(r_in - over), f64::from(r_out + over));
        let pts: Vec<Point> = (0..=steps)
            .map(|i| {
                let t = f64::from(i) / f64::from(steps);
                let r = ra + (rb - ra) * t;
                let a = a0 + twist * t;
                Point::new(round(r * libm::cos(a)), round(r * libm::sin(a)))
            })
            .collect();
        paths.push(Path {
            source: 100 + s,
            points: pts,
            closed: false,
        });
    }
    let all = faces(&node(&paths));
    // Only cells between the hub and the rim are opened.
    let (lo, hi) = (i64::from(r_in), i64::from(r_out));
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

    fn material(spec: &WebSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = web(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn cells_the_rim_cuts_are_kept_all_the_way_round() {
        // Spokes across the hub and the rim, off the axes: whatever way a
        // crossing rounds, its cell is still inside.
        for mm in 25..150 {
            let (hub, rim) = (mm * 600, mm * 1_000);
            let ring = |source, r| Path {
                source,
                points: flatten(&circle(0, 0, 2 * r, true), EPS_F),
                closed: true,
            };
            let mut paths = vec![ring(0, rim), ring(1, hub)];
            for k in 0..120_u32 {
                let a = f64::from(k).to_radians() * 3.0 + f64::from(mm);
                let at = |r: f64| Point::new(round(r * libm::cos(a)), round(r * libm::sin(a)));
                let (r0, r1) = (f64::from(hub) * 0.9, f64::from(rim) * 1.1);
                paths.push(Path {
                    source: 10 + k,
                    points: vec![at(r0), at(r1)],
                    closed: false,
                });
            }
            let all = faces(&node(&paths));
            let kept = all.iter().filter(|f| between(f, hub, rim)).count();
            assert_eq!(kept, 120, "in a rim of {mm} mm");
        }
    }

    #[test]
    fn the_70mm_web_is_one_clean_sheet() {
        let spec = WebSpec::ornament_70();
        let (m, opened) = material(&spec);
        assert_eq!(opened.holes.len(), 16 * 2, "16 spokes × 2 cells");
        assert!(opened.solid.is_empty(), "{:?}", opened.solid);
        assert!(connectivity(&m).is_empty());
        let w = min_width(&m, 2_000, 10).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(min_gap(&m, 2_500, 10).unwrap().is_empty());
    }

    #[test]
    fn straight_spokes_and_no_rings_work_too() {
        let spec = WebSpec {
            rings: 0,
            twist_mdeg: 0,
            spokes: 12,
            ..WebSpec::ornament_70()
        };
        let (m, opened) = material(&spec);
        assert_eq!(opened.holes.len(), 12);
        assert!(connectivity(&m).is_empty());
    }

    #[test]
    fn crowded_cells_stay_solid() {
        let spec = WebSpec {
            spokes: 72,
            rings: 6,
            ..WebSpec::ornament_70()
        };
        let (_, opened) = material(&spec);
        assert!(!opened.solid.is_empty());
    }

    #[test]
    fn deterministic() {
        let spec = WebSpec::ornament_70();
        assert_eq!(
            web(&spec, 2_500, 10).unwrap(),
            web(&spec, 2_500, 10).unwrap()
        );
    }
}
