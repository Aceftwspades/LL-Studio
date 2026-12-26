//! **Hyperbolic tilings** (PLAN M8): the regular {p, q} tiling of the
//! Poincaré disc (p-gons, q round each corner, (p − 2)(q − 2) > 4) cut as
//! lace, the tiles shrinking toward the rim as in Escher's *Circle Limit*
//! prints.
//!
//! - **Tiles:** a central p-gon of hyperbolic circumradius R, where
//!   cosh R = cot(π/p)·cot(π/q), sits at Euclidean radius tanh(R/2);
//!   the rest are found by reflecting tiles across their edges (Möbius
//!   maps of the disc), breadth first, until they're too small to cut.
//!   Edges are geodesics, arcs of circles meeting the rim square-on,
//!   followed by mapping one end to the centre where they're straight.
//! - **Cut:** each tile is a hole set in half a bar from its edges (the
//!   bars a constant width on the wood, so the tiles near the rim, too
//!   small for a hole, stay solid and the pattern fades into the rim).
//! - **Cut clean:** [`crate::tidy`].
//! - **In a stack** the layers share one tiling, its tiles sunk to different
//!   depths ([`crate::relief`]): those of a ring, as far from the middle as
//!   each other, go down together.

use crate::family::Grain;
use crate::recent::Recent;
use crate::relief::{Kin, Place, Sunk, glass, room, sink};
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A {p, q} tiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Sides of a tile, 3–12.
    pub p: u32,
    /// Tiles round a corner, 3–12.
    pub q: u32,
    /// Bar (the wood along the edges), µm.
    pub bar: i32,
    /// Whether a corner of the tiles is in the middle, rather than a tile.
    pub corner: bool,
    /// Where the middle tile has a corner, or the tiles round a corner in the
    /// middle have one of theirs, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Its place among the layers that share its tiles; none if they're its
    /// own.
    pub place: Option<Place>,
}

impl Spec {
    /// Whether {p, q} tiles the hyperbolic plane.
    #[must_use]
    pub const fn hyperbolic(p: u32, q: u32) -> bool {
        p >= 3 && q >= 3 && (p - 2) * (q - 2) > 4
    }

    /// Its {p, q}, or {5, 4} where that's none.
    fn kind(&self) -> (u32, u32) {
        if Self::hyperbolic(self.p, self.q) {
            (self.p.min(12), self.q.min(12))
        } else {
            (5, 4)
        }
    }
}

/// A complex number.
#[derive(Clone, Copy, Debug)]
struct C(f64, f64);

impl C {
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: Self) -> Self {
        Self(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: Self) -> Self {
        let d = (o.0 * o.0 + o.1 * o.1).max(1e-300);
        Self(
            (self.0 * o.0 + self.1 * o.1) / d,
            (self.1 * o.0 - self.0 * o.1) / d,
        )
    }
    const fn conj(self) -> Self {
        Self(self.0, -self.1)
    }
    fn abs(self) -> f64 {
        libm::hypot(self.0, self.1)
    }
    fn scale(self, k: f64) -> Self {
        Self(self.0 * k, self.1 * k)
    }
}

const ONE: C = C(1.0, 0.0);

/// The Möbius map sending `a` to 0.
fn to_centre(z: C, a: C) -> C {
    z.sub(a).div(ONE.sub(a.conj().mul(z)))
}

/// Its inverse.
fn from_centre(w: C, a: C) -> C {
    w.add(a).div(ONE.add(a.conj().mul(w)))
}

/// `z` reflected across the geodesic through `a` and `b`.
fn reflect(z: C, a: C, b: C) -> C {
    let tb = to_centre(b, a);
    let th = libm::atan2(tb.1, tb.0);
    let e = C(libm::cos(2.0 * th), libm::sin(2.0 * th));
    from_centre(e.mul(to_centre(z, a).conj()), a)
}

/// Points along the geodesic from `a` to `b` (without `b`) in a disc of
/// radius `r` µm.
fn geodesic(a: C, b: C, r: f64) -> Vec<(f64, f64)> {
    let middle = from_centre(to_centre(b, a).scale(0.5), a);
    let at = |c: C| (c.0 * r, c.1 * r);
    let mut pts = crate::sides::arc_through(at(a), at(middle), at(b));
    pts.pop();
    pts
}

/// A tile: its centre and corners.
#[derive(Clone, Debug)]
struct Tile {
    centre: C,
    corners: Vec<C>,
}

/// A place in the disc, to tell tiles apart by.
fn key(c: C) -> (i64, i64) {
    #[expect(clippy::cast_possible_truncation, reason = "a grid key")]
    let k = |v: f64| (v * 1e6).round() as i64;
    (k(c.0), k(c.1))
}

/// The tiles at least `smallest` across (in units of the disc's radius),
/// at most `cap` of them; a tile in the middle with a corner at the angle
/// `turn`, or a corner with a tile there.
fn tiles((p, q): (u32, u32), corner: bool, turn: f64, smallest: f64, cap: usize) -> Vec<Tile> {
    let (pp, qq) = (f64::from(p), f64::from(q));
    let pi = core::f64::consts::PI;
    let cosh_r = 1.0 / libm::tan(pi / pp) / libm::tan(pi / qq);
    let big_r = libm::acosh(cosh_r);
    let re = libm::tanh(big_r / 2.0);
    let round = |a: f64| C(re * libm::cos(a), re * libm::sin(a));
    let step = core::f64::consts::TAU / pp;
    let mut first = Tile {
        centre: C(0.0, 0.0),
        corners: (0..p).map(|k| round(turn + step * f64::from(k))).collect(),
    };
    if corner {
        // Moved so that the corner across from `turn` is in the middle.
        let to = round(turn + pi);
        let at = |k: u32| round(turn + pi + step * f64::from(k));
        first = Tile {
            centre: to_centre(first.centre, to),
            corners: (0..p).map(|k| to_centre(at(k), to)).collect(),
        };
    }
    let size = |t: &Tile| {
        t.corners
            .iter()
            .map(|c| c.sub(t.centre).abs())
            .fold(0.0, f64::max)
    };
    let mut seen = BTreeSet::new();
    seen.insert(key(first.centre));
    let mut out = vec![first];
    let mut i = 0;
    while i < out.len() && out.len() < cap {
        let t = out[i].clone();
        i += 1;
        for e in 0..t.corners.len() {
            let (a, b) = (t.corners[e], t.corners[(e + 1) % t.corners.len()]);
            let n = Tile {
                centre: reflect(t.centre, a, b),
                corners: t.corners.iter().map(|&z| reflect(z, a, b)).collect(),
            };
            if size(&n) < smallest || !seen.insert(key(n.centre)) {
                continue;
            }
            out.push(n);
            if out.len() >= cap {
                break;
            }
        }
    }
    out
}

/// What a shared tiling is made from: the diameter and the rim, the kind,
/// what's in the middle, the turn and the layers.
type Of = ((i32, i32), (u32, u32), bool, i32, u32);

/// The tilings asked for last: every layer of a piece needs the same.
static TILINGS: Recent<Of, Result<Arc<Vec<Sunk>>, OpError>> = Recent::new(8);

/// The tiles of the tiling that `of` layers share, each with its depth.
fn sunk(spec: &Spec, of: u32) -> Result<Arc<Vec<Sunk>>, OpError> {
    let size = (spec.diameter, spec.rim);
    let key = (size, spec.kind(), spec.corner, spec.turn, of);
    TILINGS.get(key, || rings(spec, of).map(Arc::new))
}

/// What [`sunk`] keeps.
fn rings(spec: &Spec, of: u32) -> Result<Vec<Sunk>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let (p, q) = spec.kind();
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    // Smaller ones have no room for a hole, whatever the wood.
    let all = tiles((p, q), spec.corner, turn, SMALLEST / r, 4_000);
    // The tiles of a ring; where there are few rings for so many layers,
    // those of each take turns.
    let folds = if spec.corner { q } else { p };
    let ring = |t: &Tile, turns: bool| {
        let far = key(C(t.centre.abs(), 0.0)).0 / 10;
        (far, turns && other(t.centre, folds, turn))
    };
    let kinds = |turns: bool| all.iter().map(|t| ring(t, turns)).collect::<BTreeSet<_>>();
    let mut rings = kinds(false);
    let turns = folds.is_multiple_of(2) && rings.len() < 3 * usize::try_from(of).unwrap_or(0);
    if turns {
        rings = kinds(true);
    }
    let number: BTreeMap<_, usize> = rings.into_iter().zip(0..).collect();
    let of_tile = |t: &Tile| number.get(&ring(t, turns)).copied().unwrap_or(0);
    let mut kin = vec![Kin::default(); number.len()];
    let at: BTreeMap<_, usize> = all.iter().map(|t| (key(t.centre), of_tile(t))).collect();
    for t in &all {
        let k = of_tile(t);
        let shape = outline(t, r);
        if kin[k].shapes.is_empty() {
            kin[k].room = room(std::slice::from_ref(&shape), r)?;
        }
        kin[k].shapes.push(shape);
        for e in 0..t.corners.len() {
            let (a, b) = (t.corners[e], t.corners[(e + 1) % t.corners.len()]);
            if let Some(&j) = at.get(&key(reflect(t.centre, a, b)))
                && j != k
            {
                kin[k].beside.insert(j);
            }
        }
    }
    // With this few kinds of tiles there's one best way: no roll of it.
    Ok(sink(kin, of, 1))
}

/// The smallest tile that a hole is made in, µm across.
const SMALLEST: f64 = 8_500.0;

/// Whether the tile whose centre is at `c` is one of the odd ones of its
/// ring, in a tiling that `folds` turns carry onto itself, one of its mirrors
/// at the angle `turn`: every other one, two that mirror each other alike.
fn other(c: C, folds: u32, turn: f64) -> bool {
    let at = (libm::atan2(c.1, c.0) - turn) * f64::from(folds) / core::f64::consts::TAU;
    // The mirrors are at whole and at half turns: count from the other kind
    // than the one a tile lies on.
    let nearest = at.round();
    let k = if (at - nearest).abs() > 0.49 {
        at.floor()
    } else {
        nearest
    };
    k.rem_euclid(2.0) > 0.5
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: (f64, f64)) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

/// The tile's outline in a disc of radius `r` µm.
fn outline(t: &Tile, r: f64) -> Shape {
    let n = t.corners.len();
    let mut ring: Vec<Point> = (0..n)
        .flat_map(|e| geodesic(t.corners[e], t.corners[(e + 1) % n], r))
        .map(pt)
        .collect();
    ring.dedup();
    if ll_core::flatten::area2(&ring) < 0 {
        ring.reverse();
    }
    vec![ring]
}

/// The tiling's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let bar = spec.bar.max(spec.wall);
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let glass = if let Some(place) = spec.place {
        glass(&sunk(spec, place.of)?, place, bar, tol)?
    } else {
        // A tile needs room for a hole a gap wide inside its bars.
        let smallest = f64::from(bar + 2 * min_gap) / r;
        let mut glass = Vec::new();
        for t in tiles(spec.kind(), spec.corner, turn, smallest, 4_000) {
            glass.extend(offset(&[outline(&t, r)], -bar / 2, tol)?);
        }
        glass
    };
    let window: Vec<Shape> = vec![crate::tidy::circle(r)];
    let stone = boolean(
        &window,
        &boolean(&glass, &[], Bool::Union)?,
        Bool::Difference,
    )?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;

    #[test]
    fn a_reflection_is_its_own_inverse_and_keeps_the_disc() {
        let (a, b, z) = (C(0.3, 0.1), C(-0.2, 0.5), C(0.05, -0.4));
        let w = reflect(z, a, b);
        assert!(w.abs() < 1.0);
        let back = reflect(w, a, b);
        assert!(back.sub(z).abs() < 1e-12);
        // The edge's own ends stay put.
        assert!(reflect(a, a, b).sub(a).abs() < 1e-12);
    }

    #[test]
    fn the_5_4_tiling_has_four_tiles_round_each_corner() {
        let ts = tiles((5, 4), false, 0.0, 0.05, 400);
        assert!(ts.len() > 30);
        let c = ts[0].corners[0];
        let round = ts
            .iter()
            .filter(|t| t.corners.iter().any(|z| z.sub(c).abs() < 1e-9))
            .count();
        assert_eq!(round, 4);
    }

    #[test]
    fn edges_that_go_through_the_middle_are_straight() {
        for (kind, spokes) in [((4, 6), 6), ((6, 4), 4), ((3, 7), 7), ((5, 4), 4)] {
            for turn in 0..90 {
                let turn = f64::from(4 * turn).to_radians();
                let all = tiles(kind, true, turn, 0.05, 400);
                let round = |t: &&Tile| t.corners.iter().any(|c| c.abs() < 1e-9);
                let mut straight = 0;
                for t in all.iter().filter(round) {
                    for e in 0..t.corners.len() {
                        let (a, b) = (t.corners[e], t.corners[(e + 1) % t.corners.len()]);
                        if a.abs().min(b.abs()) < 1e-9 {
                            assert_eq!(geodesic(a, b, 112_000.0).len(), 1, "{kind:?}");
                            straight += 1;
                        }
                    }
                }
                // Each from both its sides.
                assert_eq!(straight, 2 * spokes, "{kind:?}");
            }
        }
    }

    #[test]
    fn a_tiling_is_one_piece() {
        let spec = Spec {
            diameter: 220_000,
            rim: 18_000,
            p: 6,
            q: 4,
            bar: 3_500,
            corner: false,
            turn: 0,
            wall: 2_500,
            place: None,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(h.len() > 20, "{} holes", h.len());
        let wood = boolean(&[circle(102_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
