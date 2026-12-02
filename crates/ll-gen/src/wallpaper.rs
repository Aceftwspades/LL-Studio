//! Wallpaper groups (PLAN §3.4, M3a): a motif drawn in one fundamental
//! domain, replicated under p4, p4m, p6, p6m or p3m1 to cover a disc.
//!
//! - **Symmorphic groups:** every element is a point-group element about
//!   the lattice origin followed by a lattice translation, so the motif's
//!   orbit is ⋃ over translations t and point-group elements g of t + g·M.
//!   p4 and p4m sit on the square lattice (point groups C₄ and D₄), p6, p6m
//!   and p3m1 on the triangular one (C₆, D₆ and D₃, p3m1's mirrors at 30°,
//!   90° and 150°, so they pass through every 3-fold centre).
//! - **Replicate curves, not faces:** the copies are curves, noded with the
//!   rest of the arrangement afterwards. A motif curve lying on a mirror
//!   line or a rotation centre comes back onto itself; such copies are
//!   dropped, so no two arrangement curves coincide.
//! - **Crop rule:** the lattice origin, a centre of the group's highest
//!   rotation, sits at the piece's centre (0, 0), never at random; a turn
//!   rotates the whole pattern about it.
//!
//! Lengths are µm.

use std::collections::BTreeSet;

/// A wallpaper group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Square lattice, quarter turns.
    P4,
    /// Square lattice, quarter turns and mirrors (D₄).
    P4m,
    /// Triangular lattice, sixth turns.
    P6,
    /// Triangular lattice, sixth turns and mirrors (D₆).
    P6m,
    /// Triangular lattice, third turns and mirrors through every 3-fold
    /// centre (D₃).
    P3m1,
}

/// A 2×2 matrix [a, b, c, d]: x′ = a·x + b·y, y′ = c·x + d·y.
type Mat = [f64; 4];

impl Group {
    /// Every group, for tests and help text.
    pub const ALL: [Group; 5] = [Group::P4, Group::P4m, Group::P6, Group::P6m, Group::P3m1];

    /// The group's crystallographic name.
    pub const fn name(self) -> &'static str {
        match self {
            Group::P4 => "p4",
            Group::P4m => "p4m",
            Group::P6 => "p6",
            Group::P6m => "p6m",
            Group::P3m1 => "p3m1",
        }
    }

    /// The lattice basis for an edge of `a`.
    pub fn basis(self, a: f64) -> [(f64, f64); 2] {
        match self {
            Group::P4 | Group::P4m => [(a, 0.0), (0.0, a)],
            Group::P6 | Group::P6m | Group::P3m1 => {
                [(a, 0.0), (a / 2.0, a * libm::sqrt(3.0) / 2.0)]
            }
        }
    }

    /// The point group about the lattice origin.
    fn point_group(self) -> Vec<Mat> {
        let rot = |deg: f64| {
            let t = deg.to_radians();
            [libm::cos(t), -libm::sin(t), libm::sin(t), libm::cos(t)]
        };
        // The mirror in the line through the origin at `deg`.
        let mirror = |deg: f64| {
            let t = 2.0 * deg.to_radians();
            [libm::cos(t), libm::sin(t), libm::sin(t), -libm::cos(t)]
        };
        let turns = |n: u32| (0..n).map(move |k| rot(360.0 * f64::from(k) / f64::from(n)));
        match self {
            Group::P4 => turns(4).collect(),
            Group::P4m => turns(4)
                .chain((0..4).map(|k| mirror(45.0 * f64::from(k))))
                .collect(),
            Group::P6 => turns(6).collect(),
            Group::P6m => turns(6)
                .chain((0..6).map(|k| mirror(30.0 * f64::from(k))))
                .collect(),
            Group::P3m1 => turns(3).chain([30.0, 90.0, 150.0].map(mirror)).collect(),
        }
    }

    /// The highest rotation's order: 4 or 6, or 3 for p3m1.
    pub const fn order(self) -> u32 {
        match self {
            Group::P4 | Group::P4m => 4,
            Group::P6 | Group::P6m => 6,
            Group::P3m1 => 3,
        }
    }
}

/// `motif` (polylines in one fundamental domain, µm, about the lattice
/// origin) replicated under `group` on a lattice of edge `a`, wherever a
/// copy can reach the disc of `radius` about the origin; the whole pattern
/// turned by `turn` radians. Copies that land on one already made
/// (forwards or backwards, to 10 µm) are dropped.
pub fn replicate(
    group: Group,
    a: f64,
    motif: &[Vec<(f64, f64)>],
    radius: f64,
    turn: f64,
) -> Vec<Vec<(f64, f64)>> {
    let [e1, e2] = group.basis(a);
    let point = group.point_group();
    let reach = motif
        .iter()
        .flatten()
        .map(|p| libm::hypot(p.0, p.1))
        .fold(0.0, f64::max);
    let limit = radius + reach;
    // |i·e₁ + j·e₂| ≥ (√3/2)·a·max(|i|, |j|) on either lattice.
    #[expect(clippy::cast_possible_truncation, reason = "a lattice index range")]
    let n = libm::ceil(limit / (a * libm::sqrt(3.0) / 2.0)) as i32 + 1;
    let (ct, st) = (libm::cos(turn), libm::sin(turn));
    let mut seen: BTreeSet<Vec<(i64, i64)>> = BTreeSet::new();
    let mut out = Vec::new();
    #[expect(clippy::cast_possible_truncation, reason = "a dedupe key, 10 µm steps")]
    let key = |p: &(f64, f64)| ((p.0 / 10.0).round() as i64, (p.1 / 10.0).round() as i64);
    for i in -n..=n {
        for j in -n..=n {
            let t = (
                f64::from(i) * e1.0 + f64::from(j) * e2.0,
                f64::from(i) * e1.1 + f64::from(j) * e2.1,
            );
            if libm::hypot(t.0, t.1) > limit {
                continue;
            }
            for g in &point {
                for curve in motif {
                    let pts: Vec<(f64, f64)> = curve
                        .iter()
                        .map(|p| {
                            let (x, y) =
                                (t.0 + g[0] * p.0 + g[1] * p.1, t.1 + g[2] * p.0 + g[3] * p.1);
                            (ct * x - st * y, st * x + ct * y)
                        })
                        .collect();
                    let fwd: Vec<(i64, i64)> = pts.iter().map(key).collect();
                    let mut back = fwd.clone();
                    back.reverse();
                    let k = fwd.min(back);
                    if seen.insert(k) {
                        out.push(pts);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(curves: &[Vec<(f64, f64)>]) -> BTreeSet<Vec<(i64, i64)>> {
        #[expect(clippy::cast_possible_truncation, reason = "test keys, 100 µm steps")]
        let k = |p: &(f64, f64)| ((p.0 / 100.0).round() as i64, (p.1 / 100.0).round() as i64);
        curves
            .iter()
            .map(|c| {
                let f: Vec<_> = c.iter().map(k).collect();
                let mut b = f.clone();
                b.reverse();
                f.min(b)
            })
            .collect()
    }

    /// The curves within `r` of the origin, as keys.
    fn inside(curves: &[Vec<(f64, f64)>], r: f64) -> BTreeSet<Vec<(i64, i64)>> {
        let near: Vec<_> = curves
            .iter()
            .filter(|c| c.iter().all(|p| libm::hypot(p.0, p.1) < r))
            .cloned()
            .collect();
        keys(&near)
    }

    fn apply(curves: &[Vec<(f64, f64)>], m: Mat, t: (f64, f64)) -> Vec<Vec<(f64, f64)>> {
        curves
            .iter()
            .map(|c| {
                c.iter()
                    .map(|p| (t.0 + m[0] * p.0 + m[1] * p.1, t.1 + m[2] * p.0 + m[3] * p.1))
                    .collect()
            })
            .collect()
    }

    /// A motif with no symmetry of its own: a bent stroke inside every
    /// group's fundamental domain.
    fn stroke(a: f64) -> Vec<Vec<(f64, f64)>> {
        vec![vec![
            (0.12 * a, 0.02 * a),
            (0.3 * a, 0.05 * a),
            (0.33 * a, 0.12 * a),
        ]]
    }

    #[test]
    fn every_group_maps_the_pattern_onto_itself() {
        let a = 40_000.0;
        for g in Group::ALL {
            let all = replicate(g, a, &stroke(a), 200_000.0, 0.0);
            let base = inside(&all, 120_000.0);
            // Each point-group element and each lattice translation, as
            // far as the copies reach.
            let [e1, e2] = g.basis(a);
            let mut moves: Vec<(Mat, (f64, f64))> = g
                .point_group()
                .into_iter()
                .map(|m| (m, (0.0, 0.0)))
                .collect();
            moves.push(([1.0, 0.0, 0.0, 1.0], e1));
            moves.push(([1.0, 0.0, 0.0, 1.0], e2));
            for (m, t) in moves {
                let moved = inside(&apply(&all, m, t), 120_000.0 - 50_000.0);
                assert!(
                    moved.is_subset(&base),
                    "{}: a move leaves the pattern",
                    g.name()
                );
            }
            // And nothing more: an asymmetric stroke has no copy fixed by
            // any element, so every lattice point carries exactly |G|
            // copies, the ones starting within 0.2a of it.
            let per_point = g.point_group().len();
            for (i, j) in [(0, 0), (1, 0), (0, 1), (-1, 1), (1, 1)] {
                let t = (
                    f64::from(i) * e1.0 + f64::from(j) * e2.0,
                    f64::from(i) * e1.1 + f64::from(j) * e2.1,
                );
                let n = all
                    .iter()
                    .filter(|c| libm::hypot(c[0].0 - t.0, c[0].1 - t.1) < 0.2 * a)
                    .count();
                assert_eq!(
                    n,
                    per_point,
                    "{}: {n} copies at lattice point ({i}, {j})",
                    g.name()
                );
            }
        }
    }

    #[test]
    fn copies_on_a_mirror_or_centre_are_dropped() {
        let a = 50_000.0;
        // Half a triangle edge, on a p6m mirror: 12 elements but only 6
        // distinct copies about each lattice point, each edge half once.
        let half_edge = vec![vec![(0.0, 0.0), (a / 2.0, 0.0)]];
        let all = replicate(Group::P6m, a, &half_edge, 10.0, 0.0);
        let at_origin: Vec<_> = all
            .iter()
            .filter(|c| c.iter().any(|p| libm::hypot(p.0, p.1) < 1.0))
            .collect();
        assert_eq!(at_origin.len(), 6);
        assert_eq!(keys(&all).len(), all.len(), "no curve twice");
    }

    #[test]
    fn the_lattice_origin_is_the_centre_and_a_turn_turns_it() {
        let a = 50_000.0;
        let half_edge = vec![vec![(0.0, 0.0), (a / 2.0, 0.0)]];
        for g in Group::ALL {
            let all = replicate(g, a, &half_edge, 60_000.0, 0.0);
            // A highest-order rotation centre at (0, 0): the curves through
            // it are spread evenly round it.
            let n = all
                .iter()
                .filter(|c| libm::hypot(c[0].0, c[0].1) < 1.0)
                .count();
            assert_eq!(u32::try_from(n).unwrap() % g.order(), 0, "{}", g.name());
        }
        let turned = replicate(Group::P4m, a, &half_edge, 60_000.0, 0.3);
        let plain = replicate(Group::P4m, a, &half_edge, 60_000.0, 0.0);
        let back = apply(
            &turned,
            [
                libm::cos(-0.3),
                -libm::sin(-0.3),
                libm::sin(-0.3),
                libm::cos(-0.3),
            ],
            (0.0, 0.0),
        );
        // 70 mm: no curve ends within a float's width of it.
        assert_eq!(inside(&back, 70_000.0), inside(&plain, 70_000.0));
        assert!(inside(&plain, 70_000.0).len() > 4);
    }
}
