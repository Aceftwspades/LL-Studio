//! A first lace ornament: a circular disc with a solid rim, a ring of
//! lens-shaped petal holes, an optional centre hole and a hang hole.
//!
//! This is the M1 "minimal motif set" used to exercise the pipeline end to end.
//! The full band composer and motif library come in M2a. Coordinates are µm in
//! sheet space (y down). The outline runs clockwise and holes counter-clockwise
//! (material on the right).

use ll_core::geom::{Contour, Point, Seg};

/// Parameters, all lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaceSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Number of petals.
    pub petals: u32,
    /// Petal length (radial).
    pub petal_len: i32,
    /// Petal width (widest point).
    pub petal_width: i32,
    /// Distance from the centre to the middle of each petal.
    pub ring_radius: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none); centred in the rim at the top.
    pub hang_hole: i32,
    /// Solid rim width (from the edge inwards). Keep it ≥ hang hole + 2 × the
    /// minimum width: a 6 mm rim around a 3 mm hang hole leaves 1.5 mm walls,
    /// which the width check reports.
    pub rim: i32,
}

impl LaceSpec {
    /// A 70 mm ornament with 12 petals (the M2a acceptance ornament size).
    pub fn ornament_70() -> Self {
        Self {
            diameter: 70_000,
            petals: 12,
            petal_len: 18_000,
            petal_width: 6_000,
            ring_radius: 20_000,
            centre_hole: 8_000,
            hang_hole: 3_000,
            rim: 8_000,
        }
    }
}

pub(crate) fn round(v: f64) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "ornament coordinates are far within i32"
    )]
    let r = v.round_ties_even() as i32;
    r
}

pub(crate) fn circle(cx: i32, cy: i32, d: i32, clockwise: bool) -> Contour {
    let r = d / 2;
    let arc = |to| Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise,
    };
    Contour {
        start: Point::new(cx + r, cy),
        segs: vec![arc(Point::new(cx - r, cy)), arc(Point::new(cx + r, cy))],
        closed: true,
    }
}

/// A lens (two equal arcs) from `a` to `b` with the given maximum width, as a
/// counter-clockwise hole.
pub(crate) fn lens(a: Point, b: Point, width: i32) -> Contour {
    let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
    let chord = (dx * dx + dy * dy).sqrt();
    let s = f64::from(width) / 2.0; // sagitta of each arc
    let radius = round((chord * chord / 4.0 + s * s) / (2.0 * s));
    let arc = |to| Seg::Arc {
        to,
        radius,
        large: false,
        clockwise: false,
    };
    Contour {
        start: a,
        segs: vec![arc(b), arc(a)],
        closed: true,
    }
}

/// The ornament as (outline contours, hole contours), centred at (cx, cy).
pub fn lace(spec: &LaceSpec, cx: i32, cy: i32) -> (Vec<Contour>, Vec<Contour>) {
    let outline = vec![circle(cx, cy, spec.diameter, true)];
    let mut holes = Vec::new();
    let tau = 2.0 * core::f64::consts::PI;
    let (r0, r1) = (
        f64::from(spec.ring_radius - spec.petal_len / 2),
        f64::from(spec.ring_radius + spec.petal_len / 2),
    );
    for i in 0..spec.petals {
        // Start at the top (−y) offset by half a step, so the hang hole sits between petals.
        let a = tau * (f64::from(i) + 0.5) / f64::from(spec.petals) - core::f64::consts::FRAC_PI_2;
        let (c, s) = (libm::cos(a), libm::sin(a));
        let p0 = Point::new(cx + round(r0 * c), cy + round(r0 * s));
        let p1 = Point::new(cx + round(r1 * c), cy + round(r1 * s));
        holes.push(lens(p0, p1, spec.petal_width));
    }
    if spec.centre_hole > 0 {
        holes.push(circle(cx, cy, spec.centre_hole, false));
    }
    if spec.hang_hole > 0 {
        holes.push(circle(
            cx,
            cy - spec.diameter / 2 + spec.rim / 2,
            spec.hang_hole,
            false,
        ));
    }
    (outline, holes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn the_70mm_ornament_is_one_clean_sheet() {
        let (o, h) = lace(&LaceSpec::ornament_70(), 40_000, 40_000);
        assert_eq!(h.len(), 14, "12 petals + centre + hang hole");
        let material = cut_holes(&o, &h, 10, 2_500).unwrap().material;
        assert!(connectivity(&material).is_empty());
        assert!(
            min_width(&material, 2_000, 10).unwrap().is_empty(),
            "{:?}",
            min_width(&material, 2_000, 10)
        );
        assert!(min_gap(&material, 2_500, 10).unwrap().is_empty());
    }

    #[test]
    fn crowding_the_petals_is_reported() {
        let spec = LaceSpec {
            petals: 30,
            ..LaceSpec::ornament_70()
        };
        let (o, h) = lace(&spec, 40_000, 40_000);
        let material = cut_holes(&o, &h, 10, 2_500).unwrap().material;
        let thin = min_width(&material, 2_000, 10).unwrap();
        assert!(!thin.is_empty(), "30 petals leave walls under 2 mm");
    }

    #[test]
    fn a_hang_hole_too_close_to_the_edge_is_reported() {
        let spec = LaceSpec {
            rim: 6_000,
            ..LaceSpec::ornament_70()
        };
        let (o, h) = lace(&spec, 40_000, 40_000);
        let material = cut_holes(&o, &h, 10, 2_500).unwrap().material;
        let thin = min_width(&material, 2_000, 10).unwrap();
        assert_eq!(thin.len(), 1);
        assert!(thin[0].at.y < 8_000, "above the hang hole, at the top edge");
    }

    #[test]
    fn deterministic() {
        assert_eq!(
            lace(&LaceSpec::ornament_70(), 0, 0),
            lace(&LaceSpec::ornament_70(), 0, 0)
        );
    }
}

#[cfg(test)]
mod lens_tests {
    use super::*;
    use ll_core::flatten::flatten;

    #[test]
    fn lens_bulges_equally_on_both_sides() {
        let a = Point::new(0, 0);
        let b = Point::new(18_000, 0);
        let poly = flatten(&lens(a, b, 6_000), 10);
        let max_up = poly.iter().map(|p| -p.y).max().unwrap();
        let max_down = poly.iter().map(|p| p.y).max().unwrap();
        assert!(
            (max_up - max_down).abs() <= 2,
            "up {max_up} down {max_down}"
        );
        assert!((2_990..=3_001).contains(&max_up), "sagitta {max_up}");
    }
}
