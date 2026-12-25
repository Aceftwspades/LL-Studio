//! **Mazes** (PLAN M8, mazes/labyrinths): a theta maze, concentric rings
//! of cells round an open centre, the passages carved by a seeded random
//! depth-first search (a perfect maze: one way between any two cells).
//!
//! - **Cells:** `rings` rings between the centre hole and the rim, each
//!   split into as many cells as keep them about square (a ring has the
//!   inner ring's count, or twice it once its cells grow twice as wide).
//! - **Connected by construction:** a perfect maze's walls are a tree
//!   joined to its outer wall (the planar dual of the passages' spanning
//!   tree), so the walls are one piece with the rim, and the passages one
//!   hole with the open centre.
//! - **Cut clean:** walls are bands `wall` wide with round ends; the rings
//!   are spaced so a passage (a ring's width less a wall) is at least
//!   `min_gap` and a wall's worth more, and a cell's arc at least a ring's
//!   width. The inner ring has few enough cells for a gate of `min_gap` from
//!   one of them to the open centre.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};
use ll_model::rng::Rng;

/// A theta maze.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The maze's outer radius (the rim's inner edge), µm.
    pub radius: i32,
    /// The open centre's radius, µm.
    pub centre: i32,
    /// Rings of cells.
    pub rings: u32,
    /// Wall width, µm.
    pub wall: i32,
    /// The carving's seed.
    pub seed: u64,
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

/// A disc of radius `r` at (x, y), 16-gon.
fn disc(x: f64, y: f64, r: f64) -> Shape {
    vec![
        (0..16)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 16.0;
                pt(x + r * libm::cos(a), y + r * libm::sin(a))
            })
            .collect(),
    ]
}

/// A band `w` wide along the arc of radius `r` from angle `a0` to `a1`,
/// with round ends.
fn arc_band(r: f64, a0: f64, a1: f64, w: f64) -> Vec<Shape> {
    let h = w / 2.0;
    let n = (((a1 - a0).abs() * r / 1_500.0).ceil()).max(2.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few hundred"
    )]
    let n = n as u32;
    let at = |k: u32, rr: f64| {
        let a = a0 + (a1 - a0) * f64::from(k) / f64::from(n);
        pt(rr * libm::cos(a), rr * libm::sin(a))
    };
    let mut ring: Vec<Point> = (0..=n).map(|k| at(k, r + h)).collect();
    ring.extend((0..=n).rev().map(|k| at(k, r - h)));
    if ll_core::flatten::area2(&ring) < 0 {
        ring.reverse();
    }
    vec![
        vec![ring],
        disc(r * libm::cos(a0), r * libm::sin(a0), h),
        disc(r * libm::cos(a1), r * libm::sin(a1), h),
    ]
}

/// A band `w` wide along the ray at angle `a` from radius `r0` to `r1`,
/// with round ends.
fn ray_band(a: f64, r0: f64, r1: f64, w: f64) -> Vec<Shape> {
    let h = w / 2.0;
    let (c, s) = (libm::cos(a), libm::sin(a));
    let (nx, ny) = (-s * h, c * h);
    let mut ring = vec![
        pt(r0 * c + nx, r0 * s + ny),
        pt(r1 * c + nx, r1 * s + ny),
        pt(r1 * c - nx, r1 * s - ny),
        pt(r0 * c - nx, r0 * s - ny),
    ];
    if ll_core::flatten::area2(&ring) < 0 {
        ring.reverse();
    }
    vec![vec![ring], disc(r0 * c, r0 * s, h), disc(r1 * c, r1 * s, h)]
}

/// The cells per ring, innermost first, for rings `width` apart from
/// radius `centre`: each the inner count, or twice it once its cells would
/// be twice a ring's width along the arc.
fn counts(spec: &Spec, width: f64, min_gap: i32) -> Vec<u32> {
    // The most cells with a gate wide enough between two walls' round ends.
    let across = f64::from(spec.wall + min_gap) / f64::from(2 * spec.centre);
    let gates = (core::f64::consts::PI / libm::asin(across.min(1.0))).floor();
    let mut out = Vec::new();
    let mut n = 0_u32;
    for k in 0..spec.rings {
        let r_mid = f64::from(spec.centre) + width * (f64::from(k) + 0.5);
        let around = core::f64::consts::TAU * r_mid;
        if n == 0 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a handful"
            )]
            let first = (around / width).floor().max(4.0).min(gates).max(3.0) as u32;
            n = first;
        } else if around / f64::from(n) >= 2.0 * width {
            n *= 2;
        }
        out.push(n);
    }
    out
}

/// The holes a theta maze cuts in its window (its passages and the open
/// centre, one shape), or the walls it keeps if `walls` (for tests).
///
/// # Errors
/// Rings too close for a passage and a wall, or a geometry failure.
pub fn holes(spec: &Spec, min_gap: i32) -> Result<Vec<Shape>, String> {
    let geometry = |e: OpError| e.to_string();
    let width = f64::from(spec.radius - spec.centre) / f64::from(spec.rings.max(1));
    let wall = f64::from(spec.wall);
    if spec.rings == 0 || width < wall + f64::from(min_gap) + wall / 2.0 || spec.centre <= 0 {
        return Err("the maze's rings are too close for a passage and a wall: fewer rings or a larger piece".to_owned());
    }
    let n = counts(spec, width, min_gap);
    // Cells: (ring, index); id = offset[ring] + index.
    let mut offset = vec![0_usize];
    for c in &n {
        offset.push(offset.last().copied().unwrap_or(0) + *c as usize);
    }
    let total = offset.last().copied().unwrap_or(0);
    let id = |k: usize, j: u32| offset[k] + j as usize;
    // Neighbours: around the ring, and out to the cells beyond.
    let mut nbr: Vec<Vec<usize>> = vec![Vec::new(); total];
    for (k, &c) in n.iter().enumerate() {
        for j in 0..c {
            let a = id(k, j);
            nbr[a].push(id(k, (j + 1) % c));
            nbr[id(k, (j + 1) % c)].push(a);
            if k + 1 < n.len() {
                let ratio = n[k + 1] / c;
                for m in 0..ratio {
                    let b = id(k + 1, j * ratio + m);
                    nbr[a].push(b);
                    nbr[b].push(a);
                }
            }
        }
    }
    // Carve: depth-first, from a random cell of the inner ring.
    let mut rng = Rng::new(spec.seed);
    let mut seen = vec![false; total];
    let mut open: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
    #[expect(clippy::cast_possible_truncation, reason = "a cell index")]
    let start = rng.below(u64::from(n[0])) as usize;
    let mut stack = vec![start];
    seen[start] = true;
    while let Some(&c) = stack.last() {
        let fresh: Vec<usize> = nbr[c].iter().copied().filter(|&d| !seen[d]).collect();
        if fresh.is_empty() {
            stack.pop();
            continue;
        }
        #[expect(clippy::cast_possible_truncation, reason = "a handful")]
        let d = fresh[rng.below(fresh.len() as u64) as usize];
        seen[d] = true;
        open.insert((c.min(d), c.max(d)));
        stack.push(d);
    }
    let passage = |a: usize, b: usize| open.contains(&(a.min(b), a.max(b)));
    // The walls: between neighbours with no passage.
    let r_of = |k: usize| f64::from(spec.centre) + width * k as f64;
    let mut walls: Vec<Shape> = Vec::new();
    let tau = core::f64::consts::TAU;
    for (k, &c) in n.iter().enumerate() {
        let step = tau / f64::from(c);
        for j in 0..c {
            // Radial wall after cell j (to j + 1).
            if !passage(id(k, j), id(k, (j + 1) % c)) {
                walls.extend(ray_band(
                    step * f64::from(j + 1),
                    r_of(k),
                    r_of(k + 1),
                    wall,
                ));
            }
            // The arc on the cell's inner side: the open centre for the
            // innermost ring has a gate where the start cell opens to it.
            let inner_open = if k == 0 {
                id(k, j) == start
            } else {
                let ratio = c / n[k - 1];
                passage(id(k, j), id(k - 1, j / ratio))
            };
            if !inner_open {
                walls.extend(arc_band(
                    r_of(k),
                    step * f64::from(j),
                    step * f64::from(j + 1),
                    wall,
                ));
            }
        }
    }
    // The outer wall: the rim's inner edge.
    walls.extend(arc_band(r_of(n.len()), 0.0, tau / 2.0, wall));
    walls.extend(arc_band(r_of(n.len()), tau / 2.0, tau, wall));
    let walls = boolean(&walls, &[], Bool::Union).map_err(geometry)?;
    // Closed by a hair: where a band's chord meets another band's side the
    // union leaves voids of a few dozen µm², which aren't passages.
    let walls = ll_core::ops::offset(
        &ll_core::ops::offset(&walls, 50, 10).map_err(geometry)?,
        -50,
        10,
    )
    .map_err(geometry)?;
    // To the outer wall's centre line: its outer half is the rim's.
    let window = disc_n(f64::from(spec.radius));
    boolean(&[window], &walls, Bool::Difference).map_err(geometry)
}

/// A fine disc (256-gon) of radius `r` about the origin.
fn disc_n(r: f64) -> Shape {
    vec![
        (0..256)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 256.0;
                pt(r * libm::cos(a), r * libm::sin(a))
            })
            .collect(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theta_maze_is_one_passage_and_one_wall() {
        let spec = Spec {
            radius: 80_000,
            centre: 12_000,
            rings: 8,
            wall: 2_500,
            seed: 3,
        };
        let h = holes(&spec, 2_500).unwrap_or_else(|e| unreachable!("{e}"));
        // One passage region (with the open centre).
        assert_eq!(h.len(), 1, "{}", h.len());
        // The walls with the rim are one piece: the disc less the holes,
        // inside a wider ring, is connected.
        let rim = disc_n(95_000.0);
        let wood = boolean(&[rim], &h, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
        // Too many rings for the room is said.
        assert!(holes(&Spec { rings: 40, ..spec }, 2_500).is_err());
        // The counts double outward.
        let c = counts(&spec, 8_500.0, 2_500);
        assert!(
            c.windows(2).all(|w| w[1] == w[0] || w[1] == 2 * w[0]),
            "{c:?}"
        );
    }

    #[test]
    fn a_small_maze_has_a_gate_to_its_centre() {
        // Ply, walnut and oak: the wall and the gap each needs.
        for (wall, gap) in [(2_500, 2_500), (3_500, 2_500), (4_700, 2_800)] {
            for radius in [27_000, 30_750, 42_000] {
                for seed in 0..12 {
                    let spec = Spec {
                        radius,
                        centre: 6_000,
                        rings: 2,
                        wall,
                        seed,
                    };
                    let h = holes(&spec, gap).unwrap_or_else(|e| unreachable!("{e}"));
                    let rim = disc_n(f64::from(radius) + 18_000.0);
                    let wood = boolean(&[rim], &h, Bool::Difference)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                    let narrow = ll_core::validate::min_gap(&wood, gap, 10)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                    assert_eq!(narrow, [], "{spec:?}");
                }
            }
        }
    }
}
