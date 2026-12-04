//! The print fit coupon's ply slots (PLAN §9.2, print fit coupon): a comb
//! with one slot per clearance, −0.1 to +0.4 mm in 0.05 mm steps, each
//! numbered on the spine below it in hundredths of a mm. Push a scrap of
//! the ply into each slot; the snuggest slot that takes it without forcing
//! is the fit for the combs.
//!
//! It is printed flat with the combs' first-layer relief, so it measures
//! the same thing the combs will meet.

use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

use crate::comb::{CHAMFER, CombError, RELIEF};

/// The clearances tried, µm.
pub const STEPS: [i32; 11] = [-100, -50, 0, 50, 100, 150, 200, 250, 300, 350, 400];
/// Slot pitch, µm: room for a label under each slot.
pub const PITCH: i32 = 11_000;
/// How deep the sheet goes in, µm.
pub const DEPTH: i32 = 8_000;
/// The spine, below the slots, µm.
pub const SPINE: i32 = 9_000;
/// The ends, µm.
pub const END: i32 = 5_000;
/// The coupon's printed thickness, µm.
pub const THICKNESS: i32 = 4_000;
/// How deep the labels are pressed into the top, µm.
pub const DEBOSS: i32 = 600;
/// The labels' capital height, µm (strokes about 0.55 mm, wide enough for
/// a 0.4 mm nozzle to leave clean grooves).
pub const CAP: i32 = 4_500;
const TOL: i32 = 5;

/// The ply-slot coupon.
#[derive(Clone, Debug)]
pub struct Coupon {
    /// Each slot's x range, in [`STEPS`] order.
    pub slots: Vec<(i32, i32)>,
    /// Width and depth on the plate, µm.
    pub size: (i32, i32),
    /// The printed solid, z = 0 on the plate.
    pub solid: Solid,
}

/// The coupon for ply `thickness` µm thick, `labels` giving each step's
/// number as text outlines (x from 0 along the baseline, y up, `CAP`
/// capitals) with its advance width, in [`STEPS`] order.
///
/// # Errors
/// [`CombError::Range`] for a thickness out of range or the wrong number
/// of labels; [`CombError::Mesh`] if meshing fails.
pub fn ply_slots(thickness: i32, labels: &[(Vec<Shape>, i32)]) -> Result<Coupon, CombError> {
    if !(1_000..=8_000).contains(&thickness) {
        return Err(CombError::Range("the ply must be 1–8 mm thick"));
    }
    if labels.len() != STEPS.len() {
        return Err(CombError::Range("one label per step"));
    }
    let n = i32::try_from(STEPS.len()).unwrap_or(0);
    let length = 2 * END + n * PITCH;
    let height = DEPTH + SPINE;
    let c = CHAMFER;
    // Slots centred on their pitch, opening at y = 0; the spine, with the
    // labels, beyond them.
    let slots: Vec<(i32, i32)> = STEPS
        .iter()
        .zip(0..)
        .map(|(&s, k)| {
            let mid = END + k * PITCH + PITCH / 2;
            let w = thickness + s;
            (mid - w / 2, mid - w / 2 + w)
        })
        .collect();
    // Down the left end, along the mouths (chamfered into each slot), up
    // the right end, back along the spine.
    let mut ring = vec![Point::new(0, height), Point::new(0, c), Point::new(c, 0)];
    for &(a, b) in &slots {
        ring.extend([
            Point::new(a - c, 0),
            Point::new(a, c),
            Point::new(a, DEPTH),
            Point::new(b, DEPTH),
            Point::new(b, c),
            Point::new(b + c, 0),
        ]);
    }
    ring.extend([
        Point::new(length - c, 0),
        Point::new(length, c),
        Point::new(length, height),
    ]);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    let profile: Shape = vec![ring];
    // The labels, centred under their slots on the spine.
    let mut text: Vec<Shape> = Vec::new();
    for ((shapes, width), &(a, b)) in labels.iter().zip(&slots) {
        let dx = (a + b) / 2 - width / 2;
        let dy = DEPTH + (SPINE - CAP) / 2;
        for s in shapes {
            text.push(
                s.iter()
                    .map(|r| r.iter().map(|p| Point::new(p.x + dx, p.y + dy)).collect())
                    .collect(),
            );
        }
    }
    let mesh = |e: ll_core::ops::OpError| CombError::Mesh(e.to_string());
    let text = if text.is_empty() {
        Vec::new()
    } else {
        boolean(&text, &[], Bool::Union).map_err(mesh)?
    };
    let top = boolean(std::slice::from_ref(&profile), &text, Bool::Difference).map_err(mesh)?;
    let relieved = offset(std::slice::from_ref(&profile), -RELIEF.1, TOL).map_err(mesh)?;
    let solid = slab_stack(&[
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: RELIEF.0,
        },
        SlabSpec {
            shapes: vec![profile],
            z0: RELIEF.0,
            z1: THICKNESS - DEBOSS,
        },
        SlabSpec {
            shapes: top,
            z0: THICKNESS - DEBOSS,
            z1: THICKNESS,
        },
    ])?;
    Ok(Coupon {
        slots,
        size: (length, height),
        solid,
    })
}

/// A step's label: hundredths of a mm, signed (`-10`, `0`, `+25`).
#[must_use]
pub fn label(step: i32) -> String {
    let h = step / 10;
    if h > 0 {
        format!("+{h}")
    } else {
        h.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_label() -> (Vec<Shape>, i32) {
        // A 2 × 3 mm block with a 1 mm hole, standing in for a number.
        let r = |x0: i32, y0: i32, x1: i32, y1: i32| {
            vec![
                Point::new(x0, y0),
                Point::new(x1, y0),
                Point::new(x1, y1),
                Point::new(x0, y1),
            ]
        };
        let mut hole = r(500, 1_000, 1_500, 2_000);
        hole.reverse();
        (vec![vec![r(0, 0, 2_000, 3_000), hole]], 2_000)
    }

    #[test]
    fn eleven_slots_from_a_tenth_under_to_four_tenths_over() {
        let labels = vec![square_label(); STEPS.len()];
        let c = ply_slots(3_000, &labels).unwrap_or_else(|e| unreachable!("{e}"));
        let widths: Vec<i32> = c.slots.iter().map(|(a, b)| b - a).collect();
        assert_eq!(
            widths,
            [
                2_900, 2_950, 3_000, 3_050, 3_100, 3_150, 3_200, 3_250, 3_300, 3_350, 3_400
            ]
        );
        assert_eq!(c.size, (2 * END + 11 * PITCH, DEPTH + SPINE));
        assert!(c.solid.is_closed());
        let (lo, hi) = c.solid.bounds();
        assert_eq!((lo, hi), ([0, 0, 0], [c.size.0, c.size.1, THICKNESS]));
        // The labels are pressed in: vertices on the deboss floor, inside
        // the spine.
        let floor: Vec<&[i32; 3]> = c
            .solid
            .vertices
            .iter()
            .filter(|v| v[2] == THICKNESS - DEBOSS && v[1] > DEPTH)
            .collect();
        assert!(floor.len() >= 11 * 8, "{}", floor.len());
        // The volume: the profile through the thickness, less 11 labels'
        // area (2 × 3 mm less the 1 mm hole) 0.6 mm deep, less the relief.
        let wood = c.solid.volume6() / 6;
        let label = 5_000_000i128 * i128::from(DEBOSS) * 11;
        let mut slots_area = 0i128;
        for (a, b) in &c.slots {
            slots_area += i128::from(b - a) * i128::from(DEPTH);
        }
        let full =
            (i128::from(c.size.0) * i128::from(c.size.1) - slots_area) * i128::from(THICKNESS);
        let lost = full - wood - label;
        // The chamfers and the relief: small and positive.
        assert!(lost > 0 && lost < full / 100, "{lost} of {full}");
        assert_eq!(
            label_text(),
            [
                "-10", "-5", "0", "+5", "+10", "+15", "+20", "+25", "+30", "+35", "+40"
            ]
        );
    }

    fn label_text() -> Vec<String> {
        STEPS.iter().map(|&s| label(s)).collect()
    }

    #[test]
    fn out_of_range_ply_and_missing_labels_are_refused() {
        let labels = vec![square_label(); STEPS.len()];
        assert!(ply_slots(500, &labels).is_err());
        assert!(ply_slots(3_000, &labels[..3]).is_err());
    }
}
