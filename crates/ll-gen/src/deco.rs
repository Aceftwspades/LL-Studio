//! **Art deco sunbursts** (PLAN M8's art deco): rays round a stone sun,
//! cut as lace.
//!
//! - **Rays:** `rays` pairs round the sun, each pair a long ray and a
//!   short one. The stone between rays is spokes of constant width (a
//!   bar), so each ray is a wedge widening outward.
//! - **Tiers:** a stone ring at `tier` crosses the long rays, so they
//!   step; the short rays end at it in an arrow point, and above that
//!   their wedge carries stacked chevrons up to the rim (the deco
//!   zig-zag).
//! - **Cut clean:** [`crate::tidy`] fills narrow gaps and cuts thin parts
//!   back; the stone is one piece.

use crate::family::Grain;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};

/// A sunburst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Ray pairs (a long and a short ray each), 4–48.
    pub rays: u32,
    /// The sun's radius, ‰ of the window's.
    pub sun: i32,
    /// The tier ring's radius, ‰ of the window's.
    pub tier: i32,
    /// Bar (the stone between rays), µm.
    pub bar: i32,
    /// Turn, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
}

type P = (f64, f64);

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

fn poly(pts: &[P], a: f64) -> Shape {
    let (c, s) = (libm::cos(a), libm::sin(a));
    let mut r: Vec<Point> = pts
        .iter()
        .map(|p| pt((p.0 * c - p.1 * s, p.0 * s + p.1 * c)))
        .collect();
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    vec![r]
}

/// The sunburst's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = spec.rays.clamp(4, 48);
    let bar = f64::from(spec.bar.max(spec.wall));
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    // Each ray's wedge: half-angle `half` about its axis, the sides set in
    // by half a bar.
    let pitch = core::f64::consts::PI / f64::from(n);
    let (t, c) = (libm::tan(pitch / 2.0), bar / 2.0 / libm::cos(pitch / 2.0));
    let w = |x: f64| (x * t - c).max(0.0);
    // The sun past where the spokes' sides meet; the rays start there as
    // points toward it (the clean-up blunts them where they're too thin).
    let floor = c / t + bar;
    let rs = (r * f64::from(spec.sun.clamp(50, 600)) / 1_000.0).max(floor);
    let tier = (r * f64::from(spec.tier.clamp(200, 900)) / 1_000.0).max(rs + 4.0 * bar);
    let (x0, x1, x2) = (rs + bar, tier - bar / 2.0, r - bar);
    if x1 <= x0 + bar {
        return Ok(Vec::new());
    }
    let wedge = |a: f64, b: f64| -> Vec<P> { vec![(a, -w(a)), (b, -w(b)), (b, w(b)), (a, w(a))] };
    // From a point at `a` toward the sun, widening to the wedge.
    let pointed = |a: f64, b: f64| -> Vec<P> {
        let s = (a + 2.0 * w(a + 2.0 * bar)).min(f64::midpoint(a, b));
        vec![(a, 0.0), (s, -w(s)), (b, -w(b)), (b, w(b)), (s, w(s))]
    };
    let mut glass = Vec::new();
    for i in 0..n {
        let a = turn + 2.0 * pitch * f64::from(i);
        // The long ray, stepped by the tier ring.
        glass.push(poly(&pointed(x0, x1), a));
        glass.push(poly(&wedge(tier + bar / 2.0, x2), a));
        // The short ray, ending in an arrow point under the tier ring.
        let b = a + pitch;
        let tip = w(x1);
        let shoulder = x1 - tip;
        let start = x0 + 2.0 * bar;
        let s = (start + 2.0 * w(start + 2.0 * bar)).min(f64::midpoint(start, shoulder));
        if shoulder > s + bar {
            glass.push(poly(
                &[
                    (start, 0.0),
                    (s, -w(s)),
                    (shoulder, -w(shoulder)),
                    (x1, 0.0),
                    (shoulder, w(shoulder)),
                    (s, w(s)),
                ],
                b,
            ));
        }
        // Stacked chevrons above it, pointing out.
        let mut x = tier + bar / 2.0;
        loop {
            let hw = w(x) * 0.9;
            let d = hw * 0.8;
            let slant = libm::hypot(hw, d) / hw.max(1.0);
            let thick = (f64::from(min_gap) * 1.6).max(3_000.0) * slant;
            if hw < f64::from(min_gap) || x + thick + d > x2 {
                break;
            }
            glass.push(poly(
                &[
                    (x, -hw),
                    (x + d, 0.0),
                    (x, hw),
                    (x + thick, hw),
                    (x + thick + d, 0.0),
                    (x + thick, -hw),
                ],
                b,
            ));
            x += thick + bar * slant;
        }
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
    fn a_sunburst_is_one_piece_of_stone() {
        let spec = Spec {
            diameter: 220_000,
            rim: 18_000,
            rays: 12,
            sun: 220,
            tier: 600,
            bar: 3_500,
            turn: 0,
            wall: 2_500,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        // Two long-ray parts and a short ray a pair at least, and chevrons.
        assert!(h.len() > 3 * 12, "{} holes", h.len());
        let stone = boolean(&[circle(102_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(stone.len(), 1);
    }
}
