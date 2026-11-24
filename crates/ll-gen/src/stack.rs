//! A 2-layer spaced test stack (PLAN §6.4, M1 exit): a back lace layer, a
//! front frame layer with a scalloped window, and spacer discs that sit in
//! the hidden band behind the front frame.
//!
//! Layout of one stack (radii from the centre, defaults for 120 mm):
//!
//! - both layers: outer edge at D/2 (60 mm), a solid band `band` wide
//!   (16 mm: 44–60 mm) that carries the spacers and the hang hole;
//! - back: the lace ornament with the band as its rim;
//! - front: a round window (36 mm) with 12 petal notches reaching 42 mm,
//!   turned half a step against the back petals so they show between;
//! - spacers: 4 discs at 45°, 135°, 225° and 315° from the top, centred
//!   `spacer_inset` in from the edge (9 mm), stacked `spacers_high` per gap.
//!
//! The interior (everything inside the band) scales with D; the band, the
//! spacers and the hang hole don't, since they are sized by hardware and
//! hiding, not by looks.

use crate::lace::{LaceSpec, circle, lace, lens, round};
use ll_core::geom::{Contour, Point};

/// Parameters, all lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackSpec {
    /// Outer diameter of both layers.
    pub diameter: i32,
    /// Solid band width at the edge of both layers.
    pub band: i32,
    /// Hang hole diameter, centred in the band at the top of both layers.
    pub hang_hole: i32,
    /// Spacer disc diameter.
    pub spacer: i32,
    /// Distance from the outer edge in to each spacer's centre.
    pub spacer_inset: i32,
    /// Petals on each layer.
    pub petals: u32,
}

impl StackSpec {
    /// The 120 mm test stack.
    pub fn test_120() -> Self {
        Self {
            diameter: 120_000,
            band: 16_000,
            hang_hole: 4_000,
            spacer: 8_000,
            spacer_inset: 9_000,
            petals: 12,
        }
    }

    /// Inner radius of the band; the interior design scales with it (44 mm at 120 mm).
    fn inner(&self) -> i32 {
        self.diameter / 2 - self.band
    }

    fn scale(&self, v: i32) -> i32 {
        i32::try_from(i64::from(v) * i64::from(self.inner()) / 44_000).unwrap_or(v)
    }

    /// The back layer's lace spec.
    pub fn back_lace(&self) -> LaceSpec {
        LaceSpec {
            motif: crate::lace::Motif::Lens,
            diameter: self.diameter,
            petals: self.petals,
            petal_len: self.scale(29_000),
            petal_width: self.scale(9_000),
            ring_radius: self.scale(27_000),
            centre_hole: self.scale(12_000),
            hang_hole: self.hang_hole,
            rim: self.band,
        }
    }

    /// Hang hole centre relative to the stack centre (same on both layers).
    pub fn hang_offset(&self) -> Point {
        Point::new(0, -(self.diameter / 2 - self.band / 2))
    }

    /// Spacer centres relative to the stack centre, clockwise from top-right.
    pub fn spacer_offsets(&self) -> Vec<Point> {
        let r = f64::from(self.diameter / 2 - self.spacer_inset) * core::f64::consts::FRAC_1_SQRT_2;
        let r = round(r);
        vec![
            Point::new(r, -r),
            Point::new(r, r),
            Point::new(-r, r),
            Point::new(-r, -r),
        ]
    }
}

/// One layer as (outline contours, hole contours).
pub type Layer = (Vec<Contour>, Vec<Contour>);

/// The back layer, centred at (cx, cy).
pub fn back(spec: &StackSpec, cx: i32, cy: i32) -> Layer {
    lace(&spec.back_lace(), cx, cy)
}

/// The front frame layer, centred at (cx, cy).
pub fn front(spec: &StackSpec, cx: i32, cy: i32) -> Layer {
    let outline = vec![circle(cx, cy, spec.diameter, true)];
    let window = spec.scale(36_000);
    let mut holes = vec![circle(cx, cy, 2 * window, false)];
    let (r0, r1) = (f64::from(spec.scale(26_000)), f64::from(spec.scale(42_000)));
    let tau = 2.0 * core::f64::consts::PI;
    for i in 0..spec.petals {
        // On the whole steps (the back's petals sit on the half steps).
        let a = tau * f64::from(i) / f64::from(spec.petals) - core::f64::consts::FRAC_PI_2;
        let (c, s) = (libm::cos(a), libm::sin(a));
        let p0 = Point::new(cx + round(r0 * c), cy + round(r0 * s));
        let p1 = Point::new(cx + round(r1 * c), cy + round(r1 * s));
        holes.push(lens(p0, p1, spec.scale(10_000)));
    }
    let h = spec.hang_offset();
    holes.push(circle(cx + h.x, cy + h.y, spec.hang_hole, false));
    (outline, holes)
}

/// One spacer disc centred at (cx, cy).
pub fn spacer(spec: &StackSpec, cx: i32, cy: i32) -> Contour {
    circle(cx, cy, spec.spacer, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn clean(layer: &Layer) {
        let m = cut_holes(&layer.0, &layer.1, 10, 2_500).unwrap().material;
        assert!(connectivity(&m).is_empty());
        let w = min_width(&m, 2_000, 10).unwrap();
        assert!(w.is_empty(), "{w:?}");
        let g = min_gap(&m, 2_500, 10).unwrap();
        assert!(g.is_empty(), "{g:?}");
    }

    #[test]
    fn both_layers_of_the_120mm_stack_are_clean_sheets() {
        let s = StackSpec::test_120();
        clean(&back(&s, 70_000, 70_000));
        clean(&front(&s, 70_000, 70_000));
    }

    #[test]
    fn smallest_and_largest_stacks_are_clean_too() {
        for d in [80_000, 140_000] {
            let s = StackSpec {
                diameter: d,
                ..StackSpec::test_120()
            };
            clean(&back(&s, 80_000, 80_000));
            clean(&front(&s, 80_000, 80_000));
        }
    }

    #[test]
    fn hang_holes_line_up() {
        let s = StackSpec::test_120();
        let b = back(&s, 0, 0).1;
        let f = front(&s, 0, 0).1;
        assert_eq!(b.last().unwrap().start, f.last().unwrap().start);
    }
}
