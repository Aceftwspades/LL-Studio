//! Flat printed diffusers (PLAN §9.2, diffusers): a backlit piece's
//! diffuser printed in white as one solid panel, and the printed-diffuser
//! thickness coupon to choose how thick.
//!
//! Print them flat on the textured plate, all solid layers with one wall
//! loop and no ironing (the generic 3MF can't carry those settings, so the
//! assembly sheet says so).

use ll_core::geom::Point;
use ll_core::ops::Shape;
use ll_mesh::solid::{SlabSpec, Solid, SolidError, slab_stack};

use crate::estimate::Process;

/// The panel's thickness by default, µm: the middle of the coupon's range
/// until the thickness coupon is printed and read.
pub const THICKNESS: i32 = 800;
/// The thickness coupon's steps, µm (PLAN §9.2).
pub const COUPON: [i32; 4] = [400, 600, 800, 1_200];
/// The coupon's squares, µm.
const SQUARE: i32 = 30_000;
/// Hole diameter marking each square (1 hole for the thinnest), µm.
const MARK: i32 = 2_500;

/// The diffuser process: solid layers, one wall loop.
pub const SOLID: Process = Process {
    walls: 1,
    line: 420,
    skin: 0,
    infill: 1_000,
};

/// A flat panel: `shapes` (µm, x right, y up) `thickness` µm thick.
///
/// # Errors
/// When the shapes are empty or can't be meshed.
pub fn panel(shapes: Vec<Shape>, thickness: i32) -> Result<Solid, SolidError> {
    slab_stack(&[SlabSpec {
        shapes,
        z0: 0,
        z1: thickness,
    }])
}

/// The thickness coupon: one 30 mm square per step, marked by as many
/// holes along its top edge as its place (1 = 0.4 mm … 4 = 1.2 mm), each
/// with its thickness, in [`COUPON`] order.
///
/// # Errors
/// When meshing fails (a bug).
pub fn thickness_coupon() -> Result<Vec<(i32, Solid)>, SolidError> {
    COUPON
        .iter()
        .zip(1..)
        .map(|(&t, k)| {
            let mut rings = vec![square(0, 0, SQUARE)];
            let pitch = SQUARE / 5;
            for i in 0..k {
                let mut hole = circle(pitch * (i + 1), SQUARE - MARK * 3 / 2, MARK / 2);
                hole.reverse();
                rings.push(hole);
            }
            panel(vec![rings], t).map(|s| (t, s))
        })
        .collect()
}

fn square(x: i32, y: i32, s: i32) -> Vec<Point> {
    vec![
        Point::new(x, y),
        Point::new(x + s, y),
        Point::new(x + s, y + s),
        Point::new(x, y + s),
    ]
}

/// A 24-gon about (x, y), counter-clockwise.
fn circle(x: i32, y: i32, r: i32) -> Vec<Point> {
    (0..24)
        .map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / 24.0;
            #[expect(clippy::cast_possible_truncation, reason = "a few mm")]
            Point::new(
                x + (f64::from(r) * libm::cos(a)).round_ties_even() as i32,
                y + (f64::from(r) * libm::sin(a)).round_ties_even() as i32,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_coupon_squares_are_told_apart_by_their_holes() {
        let c = thickness_coupon().unwrap_or_else(|e| unreachable!("{e}"));
        let t: Vec<i32> = c.iter().map(|q| q.0).collect();
        assert_eq!(t, COUPON);
        for (k, (t, s)) in c.iter().enumerate() {
            assert!(s.is_closed());
            assert_eq!(s.bounds().1[2], *t);
            // Each hole adds a cylinder's worth of walls: 24 quads, so 48
            // triangles more per hole than the square before it.
            let holes = (s.triangles.len() - 12) / 48;
            assert!(holes > k, "{k}: {} triangles", s.triangles.len());
        }
    }

    #[test]
    fn a_panel_is_its_outline_through_its_thickness() {
        let s = panel(vec![vec![square(0, 0, 100_000)]], THICKNESS)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(
            s.volume6(),
            6 * 100_000i128 * 100_000 * i128::from(THICKNESS)
        );
    }
}
