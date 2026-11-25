//! `vortex`: one frame per layer with a regular-polygon window (PLAN §3.1
//! table, M2a). Stacked with the window rotating and shrinking toward the
//! back, the layers make the spiral "tunnel" shadow box.
//!
//! The window is a regular n-gon with rounded corners (arc corners tangent
//! to both sides), so it cuts cleanly and never has a corner sharper than the
//! minimum gap allows.

use crate::lace::{circle, round};
use ll_core::geom::{Contour, Point, Seg};

/// Parameters, lengths in µm, angles in millidegrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VortexSpec {
    /// Outer diameter of the piece.
    pub diameter: i32,
    /// Window polygon sides (3–12).
    pub sides: u32,
    /// Window circumradius (centre to corner, before rounding).
    pub window: i32,
    /// Window rotation, millidegrees (0 = a corner at the top).
    pub rotation: i32,
    /// Corner radius of the window.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred `rim` / 2 from the edge.
    pub hang_hole: i32,
    /// Rim width the hang hole sits in.
    pub rim: i32,
}

impl VortexSpec {
    /// A 120 mm frame with a hexagonal window.
    pub fn frame_120() -> Self {
        Self {
            diameter: 120_000,
            sides: 6,
            window: 40_000,
            rotation: 0,
            corner: 3_000,
            hang_hole: 4_000,
            rim: 18_000,
        }
    }
}

/// The window as a counter-clockwise hole: straight sides joined by arcs of
/// radius `corner`, tangent to both neighbouring sides.
pub fn window(spec: &VortexSpec, cx: i32, cy: i32) -> Contour {
    let n = spec.sides.clamp(3, 12);
    let nf = f64::from(n);
    let rot = f64::from(spec.rotation) / 1_000.0 * core::f64::consts::PI / 180.0;
    let r = f64::from(spec.window);
    let rc = f64::from(spec.corner).min(r * libm::cos(core::f64::consts::PI / nf) * 0.9);
    // Interior half-angle at each corner: (π − 2π/n)/2. A corner arc of
    // radius rc touches both sides rc / tan(half) from the corner.
    let half = (core::f64::consts::PI - 2.0 * core::f64::consts::PI / nf) / 2.0;
    let tangent = rc / libm::tan(half);
    let corner = |k: u32| {
        // −90° puts corner 0 at the top (y down). Counter-clockwise on screen
        // = decreasing angle with y down.
        let a =
            -core::f64::consts::FRAC_PI_2 + rot - 2.0 * core::f64::consts::PI * f64::from(k) / nf;
        (
            f64::from(cx) + r * libm::cos(a),
            f64::from(cy) + r * libm::sin(a),
        )
    };
    let towards = |from: (f64, f64), to: (f64, f64), d: f64| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let l = (dx * dx + dy * dy).sqrt();
        (from.0 + dx / l * d, from.1 + dy / l * d)
    };
    let p = |q: (f64, f64)| Point::new(round(q.0), round(q.1));
    let mut segs = Vec::new();
    let mut start = None;
    for k in 0..n {
        let (prev, here, next) = (corner((k + n - 1) % n), corner(k), corner((k + 1) % n));
        let t_in = towards(here, prev, tangent);
        let t_out = towards(here, next, tangent);
        if start.is_none() {
            start = Some(p(t_in));
        } else {
            segs.push(Seg::Line { to: p(t_in) });
        }
        segs.push(Seg::Arc {
            to: p(t_out),
            radius: round(rc),
            large: false,
            clockwise: false,
        });
    }
    let start = start.unwrap_or(Point::new(cx, cy));
    segs.push(Seg::Line { to: start });
    Contour {
        start,
        segs,
        closed: true,
    }
}

/// The frame's holes (window and hang hole), centred at (cx, cy).
pub fn holes(spec: &VortexSpec, cx: i32, cy: i32) -> Vec<Contour> {
    let mut h = vec![window(spec, cx, cy)];
    if spec.hang_hole > 0 {
        h.push(circle(
            cx,
            cy - (spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::flatten::{area2, flatten};
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn a_hexagon_window_is_a_rounded_hexagon_wound_like_other_holes() {
        let spec = VortexSpec::frame_120();
        let w = flatten(&window(&spec, 0, 0), 5);
        let lens = flatten(
            &crate::lace::lens(Point::new(0, 0), Point::new(10_000, 0), 3_000),
            5,
        );
        assert_eq!(area2(&w).signum(), area2(&lens).signum(), "a hole");
        // Area just under a sharp hexagon of circumradius 40 mm.
        let sharp = 3.0 * 3f64.sqrt() / 2.0 * 40.0 * 40.0; // mm²
        #[expect(clippy::cast_precision_loss, reason = "µm² to mm² for a test")]
        let a = area2(&w).abs() as f64 / 2e6;
        assert!(a < sharp && a > sharp * 0.98, "{a} vs {sharp}");
    }

    #[test]
    fn frames_are_clean_sheets_for_every_side_count_and_rotation() {
        for sides in 3..=12 {
            for rot in [0, 7_500, 30_000] {
                let spec = VortexSpec {
                    sides,
                    rotation: rot,
                    ..VortexSpec::frame_120()
                };
                let outline = circle(0, 0, spec.diameter, true);
                let m = cut_holes(&[outline], &holes(&spec, 0, 0), 10, 2_500)
                    .unwrap()
                    .material;
                assert!(connectivity(&m).is_empty(), "{sides} sides");
                assert!(
                    min_width(&m, 2_000, 10).unwrap().is_empty(),
                    "{sides} sides"
                );
                assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "{sides} sides");
            }
        }
    }
}
