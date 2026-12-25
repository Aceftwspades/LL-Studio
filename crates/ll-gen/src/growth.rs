//! **Organic growth** (PLAN M8): leaf venation grown by space
//! colonisation (Runions et al. 2005), cut as lace.
//!
//! - **Growth:** attractors are scattered over the window on a jittered
//!   grid `spacing` apart. Veins start at `roots` points on the rim; each
//!   round every attractor pulls on the nearest vein node within reach,
//!   each pulled node grows a step toward the mean pull, and attractors a
//!   kill radius from the new nodes die. Growth stops when no attractor is
//!   left or none brings the veins any farther: two attractors either side
//!   of a node pull it the same way every round, to a spot where it has
//!   grown already.
//! - **Taper:** Murray's law, a vein's width cubed the sum of its
//!   branches' cubes, from a tip 0.1 mm over a wall, clamped at 2.4 walls
//!   (blunt tips, never thinner than the wood allows). The kill radius is
//!   at least the widest vein plus a gap, so veins never crowd.
//! - **Closed venation:** veins that only hang from the rim would be
//!   fragile cantilevers, so each tip is joined to the nearest vein of
//!   another branch close by, making loops (as real leaves do).
//! - **Cut clean:** [`crate::tidy`]; the veins and the rim are one piece.

use crate::family::Grain;
use ll_core::ops::{OpError, Shape};

/// A venation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Veins starting on the rim, 1–24.
    pub roots: u32,
    /// Attractor spacing (about the size of the cells), µm.
    pub spacing: i32,
    /// Turn of the roots, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Seed for the attractors' jitter.
    pub seed: u64,
}

type P = (f64, f64);

/// splitmix64, for a jitter that is the same on every computer.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a uniform")]
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u
    }
}

/// A vein node: where it is and the node it grew from.
#[derive(Clone, Copy, Debug)]
struct Node {
    at: P,
    parent: Option<usize>,
}

fn dist(a: P, b: P) -> f64 {
    libm::hypot(a.0 - b.0, a.1 - b.1)
}

/// The grown veins: nodes (parents before children) and the extra
/// loop-closing joins.
fn grow(spec: &Spec, r: f64, step: f64, kill: f64) -> (Vec<Node>, Vec<(usize, usize)>) {
    let mut rng = Rng(spec.seed ^ 0x005E_ED0F_1EAF);
    let s = f64::from(spec.spacing.max(2_000));
    let mut attractors: Vec<P> = Vec::new();
    #[expect(clippy::cast_possible_truncation, reason = "a grid count")]
    let n = (2.0 * r / s).ceil() as i32;
    for i in -n..=n {
        for j in -n..=n {
            let p = (
                (f64::from(i) + rng.next() - 0.5) * s,
                (f64::from(j) + rng.next() - 0.5) * s,
            );
            if libm::hypot(p.0, p.1) < r - step {
                attractors.push(p);
            }
        }
    }
    let roots = spec.roots.clamp(1, 24);
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let mut nodes: Vec<Node> = Vec::new();
    for k in 0..roots {
        let a = turn + core::f64::consts::TAU * f64::from(k) / f64::from(roots);
        let (c, sn) = (libm::cos(a), libm::sin(a));
        nodes.push(Node {
            at: (r * c, r * sn),
            parent: None,
        });
        let base = nodes.len() - 1;
        nodes.push(Node {
            at: ((r - step) * c, (r - step) * sn),
            parent: Some(base),
        });
    }
    let reach = 4.0 * s;
    // Nodes bucketed on a grid `reach` wide, so an attractor looks only in
    // the 3 × 3 cells round it.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few cells"
    )]
    let side = (2.0 * r / reach).ceil() as usize + 1;
    let cell = |p: P| -> (usize, usize) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "inside the grid"
        )]
        let c = (
            (((p.0 + r) / reach).floor().max(0.0) as usize).min(side - 1),
            (((p.1 + r) / reach).floor().max(0.0) as usize).min(side - 1),
        );
        c
    };
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); side * side];
    for (i, nd) in nodes.iter().enumerate() {
        let (cx, cy) = cell(nd.at);
        grid[cy * side + cx].push(i);
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (i, nd) in nodes.iter().enumerate() {
        if let Some(p) = nd.parent {
            children[p].push(i);
        }
    }
    for _ in 0..2_000 {
        if attractors.is_empty() {
            break;
        }
        let mut pull: Vec<(f64, f64, u32)> = vec![(0.0, 0.0, 0); nodes.len()];
        for &a in &attractors {
            let mut best = (f64::MAX, usize::MAX);
            let (cx, cy) = cell(a);
            for gy in cy.saturating_sub(1)..=(cy + 1).min(side - 1) {
                for gx in cx.saturating_sub(1)..=(cx + 1).min(side - 1) {
                    for &i in &grid[gy * side + gx] {
                        let d = dist(a, nodes[i].at);
                        if d < best.0 {
                            best = (d, i);
                        }
                    }
                }
            }
            if best.0 < reach && best.1 != usize::MAX {
                let nd = nodes[best.1].at;
                let d = best.0.max(1e-9);
                let e = &mut pull[best.1];
                e.0 += (a.0 - nd.0) / d;
                e.1 += (a.1 - nd.1) / d;
                e.2 += 1;
            }
        }
        let before = nodes.len();
        for (i, &(x, y, k)) in pull.iter().enumerate() {
            if k == 0 {
                continue;
            }
            let l = libm::hypot(x, y);
            if l < 1e-6 {
                continue;
            }
            let at = (nodes[i].at.0 + step * x / l, nodes[i].at.1 + step * y / l);
            if libm::hypot(at.0, at.1) > r - step / 2.0 {
                continue;
            }
            // Grown there before (the same attractors still pull the same
            // way): a second twig on top of the first would only thicken
            // every vein behind it.
            if children[i]
                .iter()
                .any(|&c| dist(nodes[c].at, at) < step / 8.0)
            {
                continue;
            }
            children[i].push(nodes.len());
            children.push(Vec::new());
            nodes.push(Node {
                at,
                parent: Some(i),
            });
            let (cx, cy) = cell(at);
            grid[cy * side + cx].push(nodes.len() - 1);
        }
        if nodes.len() == before {
            break;
        }
        let fresh = &nodes[before..];
        attractors.retain(|&a| fresh.iter().all(|nd| dist(a, nd.at) > kill));
    }
    // Close the venation: each tip joins the nearest node of another
    // branch within reach, one sharing no ancestor within 30 steps (so the
    // loop it makes encloses a cell, not a sliver by a fork).
    let mut has_child = vec![false; nodes.len()];
    for nd in &nodes {
        if let Some(p) = nd.parent {
            has_child[p] = true;
        }
    }
    let ancestors = |mut i: usize, k: usize| -> Vec<usize> {
        let mut out = vec![i];
        for _ in 0..k {
            match nodes[i].parent {
                Some(p) => {
                    out.push(p);
                    i = p;
                }
                None => break,
            }
        }
        out
    };
    let mut joins = Vec::new();
    for t in 0..nodes.len() {
        if has_child[t] || nodes[t].parent.is_none() {
            continue;
        }
        let mine: std::collections::BTreeSet<usize> = ancestors(t, 30).into_iter().collect();
        let mut best = (3.0 * s, usize::MAX);
        for (j, nd) in nodes.iter().enumerate() {
            let d = dist(nodes[t].at, nd.at);
            if d >= best.0 || ancestors(j, 30).iter().any(|a| mine.contains(a)) {
                continue;
            }
            best = (d, j);
        }
        if best.1 != usize::MAX {
            joins.push((t, best.1));
        }
    }
    (nodes, joins)
}

/// The venation's holes (the cells between the veins).
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let wall = f64::from(spec.wall);
    // The thinnest veins keep clear of what the clean-up takes for too thin,
    // which is 4 × tol over the wall: or a quick look would lose them.
    let (w_min, w_max) = (wall + f64::from(6 * tol).max(100.0), 2.4 * wall);
    let step = (1.2 * wall).max(2_500.0);
    let kill = (w_max + f64::from(min_gap)).max(0.6 * f64::from(spec.spacing));
    let (nodes, joins) = grow(spec, r, step, kill);
    // Murray's law, tips up: children come after their parents.
    let mut cube = vec![w_min * w_min * w_min; nodes.len()];
    for i in (0..nodes.len()).rev() {
        if let Some(p) = nodes[i].parent {
            cube[p] += cube[i];
        }
    }
    let width = |i: usize| libm::cbrt(cube[i]).clamp(w_min, w_max);
    let mut veins = Vec::new();
    for (i, nd) in nodes.iter().enumerate() {
        if let Some(p) = nd.parent {
            veins.extend(crate::tidy::stroke(nodes[p].at, nd.at, width(i)));
        }
    }
    for &(a, b) in &joins {
        veins.extend(crate::tidy::stroke(nodes[a].at, nodes[b].at, w_min));
    }
    crate::tidy::holes(r, &veins, spec.wall, min_gap, grain, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;
    use ll_core::ops::{Bool, boolean};

    #[test]
    fn veins_grow_close_into_loops_and_are_one_piece() {
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            roots: 5,
            spacing: 10_000,
            turn: 0,
            wall: 2_500,
            seed: 3,
        };
        let r = 82_000.0;
        let (nodes, joins) = grow(&spec, r, 3_000.0, 9_000.0);
        assert!(nodes.len() > 200, "{} nodes", nodes.len());
        assert!(!joins.is_empty());
        // No twig on top of another.
        for (i, a) in nodes.iter().enumerate() {
            for b in &nodes[i + 1..] {
                assert!(
                    a.parent != b.parent || a.parent.is_none() || dist(a.at, b.at) > 300.0,
                    "{a:?} and {b:?}"
                );
            }
        }
        // The same seed grows the same veins.
        assert_eq!(grow(&spec, r, 3_000.0, 9_000.0).0.len(), nodes.len());
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(h.len() > 20, "{} holes", h.len());
        // Measured to the rim's edge: the wood is the veins and the rim.
        let wood = boolean(&[circle(100_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
