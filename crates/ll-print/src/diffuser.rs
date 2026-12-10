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

/// The distance coupon's steps: the diffuser this far above the LEDs, µm.
pub const DISTANCES: [i32; 5] = [5_000, 10_000, 15_000, 20_000, 25_000];
/// A distance coupon cell's inside across the strip, µm.
const CELL_ACROSS: i32 = 30_000;
/// The holder's walls, µm.
const CELL_WALL: i32 = 1_600;
/// The ledge a chip rests on, each side, µm.
const LEDGE: i32 = 1_000;
/// A chip's clearance in its cell, each side, µm.
const CHIP_FIT: i32 = 150;

/// The diffuser distance coupon (PLAN §5.4, M5): a holder of
/// [`DISTANCES`]`.len()` cells in a row over an LED strip lying on the
/// table, and a white chip for each that rests on a ledge that far above
/// the LEDs.
#[derive(Debug)]
pub struct DistanceCoupon {
    /// The holder (x along the strip, y across, z up; the bottom on the
    /// plate).
    pub holder: Solid,
    /// The chips, in [`DISTANCES`] order.
    pub chips: Vec<Solid>,
    /// Each cell's inside along the strip, µm.
    pub cell: i32,
    /// The holder's size, µm.
    pub size: (i32, i32, i32),
}

/// A rectangle from (x0, y0) to (x1, y1), counter-clockwise.
fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]
}

/// The distance coupon for a strip `width` × `height` µm with LEDs `pitch`
/// µm apart, its chips `chip` µm thick: each cell two LED pitches long (at
/// least 20 mm), so a chip shows how the dots of two LEDs blend; a slot
/// under the whole length straddles the strip.
///
/// # Errors
/// When meshing fails, or the strip is outside 2–40 mm × 0.5–10 mm.
pub fn distance_coupon(
    width: i32,
    height: i32,
    pitch: i32,
    chip: i32,
) -> Result<DistanceCoupon, String> {
    use ll_core::ops::{Bool, boolean};
    if !(2_000..=40_000).contains(&width) || !(500..=10_000).contains(&height) {
        return Err(format!(
            "a strip {width} × {height} µm is outside 2–40 × 0.5–10 mm"
        ));
    }
    let n = i32::try_from(DISTANCES.len()).map_err(|e| e.to_string())?;
    let cell = ((2 * pitch).max(20_000) + 999) / 1_000 * 1_000;
    let across = CELL_ACROSS.max(width + 2 * LEDGE + 4_000);
    let (x1, y1) = (n * cell + (n + 1) * CELL_WALL, across + 2 * CELL_WALL);
    // The strip's slot: its width and 0.5 mm, its height and 0.3 mm.
    let slot_h = height + 300;
    let slot = rect(-1, (y1 - width - 500) / 2, x1 + 1, (y1 + width + 500) / 2);
    let top = slot_h + DISTANCES[DISTANCES.len() - 1] + chip + 1_000;
    let inside = |k: i32, inset: i32| {
        let x = CELL_WALL + k * (cell + CELL_WALL);
        rect(
            x + inset,
            CELL_WALL + inset,
            x + cell - inset,
            CELL_WALL + across - inset,
        )
    };
    // Every height where the section changes: the slot's top, each ledge.
    let mut zs = vec![0, slot_h, top];
    zs.extend(DISTANCES.iter().map(|d| slot_h + d));
    zs.sort_unstable();
    zs.dedup();
    let mut slabs = Vec::new();
    for w in zs.windows(2) {
        let (z0, z1) = (w[0], w[1]);
        let mut holes: Vec<Shape> = (0..n)
            .map(|k| {
                // Below its ledge a cell is a ledge narrower each side.
                let ledge = slot_h + DISTANCES[usize::try_from(k).unwrap_or(0)];
                vec![inside(k, if z0 < ledge { LEDGE } else { 0 })]
            })
            .collect();
        if z0 < slot_h {
            holes.push(vec![slot.clone()]);
        }
        let shapes = boolean(&[vec![rect(0, 0, x1, y1)]], &holes, Bool::Difference)
            .map_err(|e| e.to_string())?;
        slabs.push(SlabSpec { shapes, z0, z1 });
    }
    let holder = slab_stack(&slabs).map_err(|e| e.to_string())?;
    let chips = (0..n)
        .map(|_| {
            panel(
                vec![vec![rect(0, 0, cell - 2 * CHIP_FIT, across - 2 * CHIP_FIT)]],
                chip,
            )
            .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(DistanceCoupon {
        holder,
        chips,
        cell,
        size: (x1, y1, top),
    })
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
    fn the_distance_coupon_holds_each_chip_its_distance_over_the_leds() {
        // The owner's strip: 10 mm wide, 2 mm high, 60 LEDs/m.
        let c = distance_coupon(10_000, 2_000, 16_667, THICKNESS)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(c.holder.is_closed());
        // Two pitches a cell, to the mm.
        assert_eq!(c.cell, 34_000);
        assert_eq!(c.size.0, 5 * 34_000 + 6 * 1_600);
        // Tall enough for the furthest chip and 1 mm over it.
        assert_eq!(c.size.2, 2_300 + 25_000 + THICKNESS + 1_000);
        assert_eq!(c.chips.len(), DISTANCES.len());
        for chip in &c.chips {
            let (lo, hi) = chip.bounds();
            // Wider than the ledge's opening, narrower than the cell.
            assert!(hi[0] - lo[0] > c.cell - 2 * LEDGE && hi[0] - lo[0] < c.cell);
            assert_eq!(hi[2] - lo[2], THICKNESS);
        }
        assert!(distance_coupon(60_000, 2_000, 16_667, 800).is_err());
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
