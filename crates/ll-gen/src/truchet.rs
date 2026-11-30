//! `truchet`: Truchet lace (PLAN §4, M2b): quarter-circle (Smith) tiles,
//! each turned at random by the band's seed, on a square grid.
//!
//! - **Bridges:** the tile grid stays as thin walls. Truchet arcs alone form
//!   closed loops, and in wood a loop of lace falls out; the grid ties every
//!   piece to its neighbours. With **corner bridges** only half the grid is
//!   kept: a cross through every other tile corner (x + y even), reaching
//!   the four edge midpoints round it. Every edge midpoint (where the arcs
//!   cross the grid) has one even corner, so every arc is still tied, and
//!   the lattice shows half as much. (With the two-colour fill the full
//!   grid already shows only these crosses: its other half runs through the
//!   solid colour, so corner bridges change the `all` fill only.)
//! - **Fill:** `all` opens every region; `two-colour` opens one colour of
//!   the Truchet two-colouring (a region's colour is the parity of the tile
//!   corner it contains) and leaves the other solid.
//! - Noded and opened like every lace, so every wall is `wall` wide.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;
use ll_model::rng::Rng;

/// Flattening tolerance for arrangement input, µm.
const EPS_F: i32 = 5;
/// Solid ring between a window and the first cells, µm.
const HUB_RING: i32 = 6_000;
/// Segments per quarter arc.
const ARC_STEPS: u32 = 16;

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TruchetSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Tile size.
    pub tile: i32,
    /// Wall width (arcs and grid).
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Open only one colour of the two-colouring.
    pub two_colour: bool,
    /// Bridges only as crosses through every other tile corner, not the
    /// whole grid.
    pub corner_bridges: bool,
    /// Centre hole diameter (0 = none; a solid 6 mm hub ring surrounds it).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
    /// Random seed (tile turns).
    pub seed: u64,
}

impl TruchetSpec {
    /// A 160 mm Truchet lace.
    pub fn lace_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            tile: 16_000,
            wall: 2_500,
            corner: 1_000,
            two_colour: false,
            corner_bridges: false,
            centre_hole: 0,
            hang_hole: 4_000,
            seed: 1,
        }
    }
}

/// Quarter arc of radius `r` about `c`, from angle `a0` to `a0 + π/2`.
fn quarter(c: (f64, f64), r: f64, a0: f64) -> Vec<Point> {
    (0..=ARC_STEPS)
        .map(|k| {
            let a = a0 + core::f64::consts::FRAC_PI_2 * f64::from(k) / f64::from(ARC_STEPS);
            Point::new(round(c.0 + r * libm::cos(a)), round(c.1 + r * libm::sin(a)))
        })
        .collect()
}

/// The lace's holes: (round holes, opened cells).
pub fn truchet(
    spec: &TruchetSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    use core::f64::consts::{FRAC_PI_2, PI};
    let r_out = spec.diameter / 2 - spec.rim;
    let r_in = if spec.centre_hole > 0 {
        spec.centre_hole / 2 + HUB_RING
    } else {
        0
    };
    let a = f64::from(spec.tile.max(6_000));
    let half = a / 2.0;
    // Tiles cover [-k·a, k·a]²; the grid is centred so a tile corner sits
    // on the centre.
    let k = round(f64::from(r_out) / a) + 1;
    let ku = usize::try_from(2 * k).unwrap_or(0);
    let mut rng = Rng::new(spec.seed);
    let turned: Vec<bool> = (0..ku * ku).map(|_| rng.below(2) == 1).collect();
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
    let edge = f64::from(k) * a;
    let mut source = 10;
    let mut push = |points: Vec<Point>, paths: &mut Vec<Path>| {
        source += 1;
        paths.push(Path {
            source,
            points,
            closed: false,
        });
    };
    // Two-colour already shows only the even crosses (the grid's other half
    // is inside the solid colour, and the colouring reads each face's tile),
    // so corner bridges change the `all` fill only.
    let corners = spec.corner_bridges && !spec.two_colour;
    if corners {
        // Crosses through the even corners, out to the edge midpoints.
        for j in -k..=k {
            for i in -k..=k {
                if (i + j).rem_euclid(2) != 0 {
                    continue;
                }
                let (x, y) = (f64::from(i) * a, f64::from(j) * a);
                if libm::hypot(x, y) - half > f64::from(r_out) {
                    continue;
                }
                let p = |dx: f64, dy: f64| Point::new(round(x + dx), round(y + dy));
                push(vec![p(-half, 0.0), p(half, 0.0)], &mut paths);
                push(vec![p(0.0, -half), p(0.0, half)], &mut paths);
            }
        }
    } else {
        // The grid (the bridges), past the rim on both ends.
        for i in -k..=k {
            let v = round(f64::from(i) * a);
            let e = round(edge);
            push(vec![Point::new(v, -e), Point::new(v, e)], &mut paths);
            push(vec![Point::new(-e, v), Point::new(e, v)], &mut paths);
        }
    }
    // Two quarter arcs per tile, about opposite corners.
    for j in 0..ku {
        for i in 0..ku {
            let x0 = f64::from(i32::try_from(i).unwrap_or(0) - k) * a;
            let y0 = f64::from(i32::try_from(j).unwrap_or(0) - k) * a;
            if libm::hypot(x0 + half, y0 + half) - a > f64::from(r_out) {
                continue;
            }
            if turned[j * ku + i] {
                push(quarter((x0 + a, y0), half, FRAC_PI_2), &mut paths);
                push(quarter((x0, y0 + a), half, -FRAC_PI_2), &mut paths);
            } else {
                push(quarter((x0, y0), half, 0.0), &mut paths);
                push(quarter((x0 + a, y0 + a), half, PI), &mut paths);
            }
        }
    }
    let (lo, hi) = (i64::from(r_in), i64::from(r_out));
    let build = |paths: &[Path]| -> Result<Opened, OpError> {
        let all = faces(&node(paths));
        // A region's colour: the parity of the tile corner it holds (the arc's
        // centre for a quarter disc, the other two corners for the band).
        let colour = |f: &ll_core::arrange::faces::Face| -> bool {
            let n = f64::from(u32::try_from(f.outer.len()).unwrap_or(1).max(1));
            let cx = f.outer.iter().map(|p| f64::from(p.x)).sum::<f64>() / n;
            let cy = f.outer.iter().map(|p| f64::from(p.y)).sum::<f64>() / n;
            let (ti, tj) = (libm::floor(cx / a), libm::floor(cy / a));
            let (x0, y0) = (ti * a, tj * a);
            let ii = usize::try_from(round(ti) + k)
                .unwrap_or(0)
                .min(ku.saturating_sub(1));
            let jj = usize::try_from(round(tj) + k)
                .unwrap_or(0)
                .min(ku.saturating_sub(1));
            let arcs: [(f64, f64); 2] = if turned[jj * ku + ii] {
                [(x0 + a, y0), (x0, y0 + a)]
            } else {
                [(x0, y0), (x0 + a, y0 + a)]
            };
            let corner = arcs
                .iter()
                .find(|c| libm::hypot(cx - c.0, cy - c.1) < half)
                .copied()
                .unwrap_or(if turned[jj * ku + ii] {
                    (x0, y0)
                } else {
                    (x0 + a, y0)
                });
            (round(corner.0 / a) + round(corner.1 / a)).rem_euclid(2) == 0
        };
        let cells: Vec<_> = all
            .into_iter()
            .filter(|f| {
                f.outer.iter().all(|p| {
                    let r2 = i64::from(p.x).pow(2) + i64::from(p.y).pow(2);
                    r2 <= (hi + 10).pow(2) && r2 >= (lo - 10).max(0).pow(2)
                })
            })
            .filter(|f| !spec.two_colour || colour(f))
            .collect();
        open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)
    };
    // Corner bridges leave a loop with the even colour inside (a circle
    // of four arcs round an even corner, most often) tied only to its own
    // inside: each piece that comes loose gets the full grid row through
    // it, which ties everything it crosses, and the lace is rebuilt.
    let disc = vec![vec![flatten(&circle(0, 0, spec.diameter, true), EPS_F)]];
    let mut rows: Vec<i32> = Vec::new();
    let mut tries = 0;
    let opened = loop {
        let mut all_paths = paths.clone();
        for (n, &j) in rows.iter().enumerate() {
            let (v, e) = (round(f64::from(j) * a), round(edge));
            all_paths.push(Path {
                source: 1_000_000 + u32::try_from(n).unwrap_or(0),
                points: vec![Point::new(-e, v), Point::new(e, v)],
                closed: false,
            });
        }
        let opened = build(&all_paths)?;
        tries += 1;
        if !corners || tries > 8 {
            break opened;
        }
        let m = ll_core::ops::boolean(&disc, &opened.holes, ll_core::ops::Bool::Difference)?;
        let lost = ll_core::validate::connectivity(&m);
        let before = rows.len();
        for f in &lost {
            let j = round(f64::from(f.at.y) / a);
            if !rows.contains(&j) {
                rows.push(j);
            }
        }
        if lost.is_empty() || rows.len() == before {
            break opened;
        }
    };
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

    fn check(spec: &TruchetSpec) -> usize {
        let (round, opened) = truchet(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        let lost = connectivity(&m);
        assert!(
            lost.is_empty(),
            "seed {} falls apart: {:?}",
            spec.seed,
            lost
        );
        assert!(
            min_width(&m, 2_000, 10).unwrap().is_empty(),
            "seed {} thin",
            spec.seed
        );
        assert!(
            min_gap(&m, 2_500, 10).unwrap().is_empty(),
            "seed {} narrow",
            spec.seed
        );
        opened.holes.len()
    }

    #[test]
    fn twenty_seeds_cut_clean_both_fills() {
        for seed in 1..=20 {
            for two_colour in [false, true] {
                let n = check(&TruchetSpec {
                    seed,
                    two_colour,
                    ..TruchetSpec::lace_160()
                });
                assert!(n > 15, "seed {seed} two-colour {two_colour}: {n}");
            }
        }
    }

    #[test]
    fn corner_bridges_hold_every_seed_with_bigger_holes() {
        for seed in 1..=20 {
            for two_colour in [false, true] {
                let s = TruchetSpec {
                    seed,
                    two_colour,
                    ..TruchetSpec::lace_160()
                };
                let grid = check(&s);
                let corners = check(&TruchetSpec {
                    corner_bridges: true,
                    ..s
                });
                if two_colour {
                    // The same lace: two-colour shows only the even crosses
                    // of the grid anyway.
                    assert_eq!(corners, grid, "seed {seed}");
                } else {
                    // Half the bridges: fewer, larger holes.
                    assert!(corners < grid, "seed {seed}: {corners} vs {grid}");
                }
            }
        }
    }

    #[test]
    fn two_colour_opens_about_half() {
        let all = check(&TruchetSpec::lace_160());
        let two = check(&TruchetSpec {
            two_colour: true,
            ..TruchetSpec::lace_160()
        });
        assert!(two * 3 > all && two * 3 < all * 2, "{two} of {all}");
    }

    #[test]
    fn a_seed_is_reproducible() {
        let s = TruchetSpec::lace_160();
        assert_eq!(
            truchet(&s, 2_500, 10).unwrap(),
            truchet(&s, 2_500, 10).unwrap()
        );
        assert_ne!(
            truchet(&s, 2_500, 10).unwrap(),
            truchet(&TruchetSpec { seed: 9, ..s }, 2_500, 10).unwrap()
        );
    }
}
