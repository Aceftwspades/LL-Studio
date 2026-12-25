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

use crate::family::Grain;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};
use std::collections::BTreeSet;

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
    /// Turn, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
}

impl Spec {
    /// Whether {p, q} tiles the hyperbolic plane.
    #[must_use]
    pub const fn hyperbolic(p: u32, q: u32) -> bool {
        p >= 3 && q >= 3 && (p - 2) * (q - 2) > 4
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

/// The tiles at least `smallest` across (in units of the disc's radius),
/// at most `cap` of them.
fn tiles(p: u32, q: u32, turn: f64, smallest: f64, cap: usize) -> Vec<Tile> {
    let (pp, qq) = (f64::from(p), f64::from(q));
    let pi = core::f64::consts::PI;
    let cosh_r = 1.0 / libm::tan(pi / pp) / libm::tan(pi / qq);
    let big_r = libm::acosh(cosh_r);
    let re = libm::tanh(big_r / 2.0);
    let first = Tile {
        centre: C(0.0, 0.0),
        corners: (0..p)
            .map(|k| {
                let a = turn + core::f64::consts::TAU * f64::from(k) / pp;
                C(re * libm::cos(a), re * libm::sin(a))
            })
            .collect(),
    };
    let key = |c: C| {
        #[expect(clippy::cast_possible_truncation, reason = "a grid key")]
        let k = ((c.0 * 1e6).round() as i64, (c.1 * 1e6).round() as i64);
        k
    };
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

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: (f64, f64)) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

/// The tiling's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let (p, q) = if Spec::hyperbolic(spec.p, spec.q) {
        (spec.p.min(12), spec.q.min(12))
    } else {
        (5, 4)
    };
    let bar = spec.bar.max(spec.wall);
    // A tile needs room for a hole a gap wide inside its bars.
    let smallest = f64::from(bar + 2 * min_gap) / r;
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let mut glass = Vec::new();
    for t in tiles(p, q, turn, smallest, 4_000) {
        let n = t.corners.len();
        let mut ring: Vec<Point> = (0..n)
            .flat_map(|e| geodesic(t.corners[e], t.corners[(e + 1) % n], r))
            .map(pt)
            .collect();
        ring.dedup();
        if ll_core::flatten::area2(&ring) < 0 {
            ring.reverse();
        }
        glass.extend(offset(&[vec![ring]], -bar / 2, tol)?);
    }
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
        let ts = tiles(5, 4, 0.0, 0.05, 400);
        assert!(ts.len() > 30);
        let c = ts[0].corners[0];
        let round = ts
            .iter()
            .filter(|t| t.corners.iter().any(|z| z.sub(c).abs() < 1e-9))
            .count();
        assert_eq!(round, 4);
    }

    #[test]
    fn a_tiling_is_one_piece() {
        let spec = Spec {
            diameter: 220_000,
            rim: 18_000,
            p: 6,
            q: 4,
            bar: 3_500,
            turn: 0,
            wall: 2_500,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(h.len() > 20, "{} holes", h.len());
        let wood = boolean(&[circle(102_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
