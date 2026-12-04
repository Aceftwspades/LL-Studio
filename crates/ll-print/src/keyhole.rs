//! Keyhole inserts (PLAN §9.2's part table: "laser panel + printed keyhole
//! insert (PETG)"): one printed part in place of the frame back's two
//! laser hanger plates.
//!
//! It prints keyhole face down: the bottom 3 mm has the keyhole (a round
//! hole for the nail's head and a narrow slot rising from it), the top
//! 3 mm the wide pocket the head slides up in. Every layer stands on the
//! one below, so there are no bridges and no supports, and the slot the
//! nail's shank rides in is the part's most accurate face. The flat top
//! glues to the back panel inside its scored rectangle.
//!
//! Coordinates: µm, x right, y up (the slot rises toward +y), the plate
//! centred on the origin, z = 0 on the bed (the wall side).

use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// The insert's size, µm (the laser hanger plates').
pub const SIZE: (i32, i32) = (50_000, 30_000);
/// The head hole's diameter, µm.
pub const HEAD: i32 = 9_000;
/// The slot's length above the head hole's centre, µm.
pub const SLOT_LENGTH: i32 = 10_000;
/// The keyhole slot's width, µm: a shank under 4.5 mm rides in it.
pub const SLOT_WIDTH: i32 = 4_500;
/// The pocket's width, µm: a head up to 8.5 mm slides in it.
pub const POCKET_WIDTH: i32 = 9_500;
/// The head hole's centre below the plate's top edge, µm.
pub const HEAD_FROM_TOP: i32 = 6_000 + HEAD / 2;
/// The keyhole layer's thickness, µm.
pub const KEY: i32 = 3_000;
/// The pocket layer's thickness, µm: room for the nail's head.
pub const POCKET: i32 = 3_000;
/// First-layer relief (as [`crate::comb::RELIEF`]): the bottom 0.3 mm is
/// shrunk 0.125 mm all round, which also opens the keyhole by as much, so
/// the first layer's squash doesn't narrow it.
pub const RELIEF: (i32, i32) = crate::comb::RELIEF;
/// Arc tolerance, µm.
const TOL: i32 = 5;
/// Sides of the head hole's polygon: its corners sit on the circle, its
/// flats 4 µm inside.
const SIDES: i32 = 72;

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    vec![vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]]
}

/// The plate with a keyhole of slot width `w` cut through it.
fn plate(w: i32) -> Result<Vec<Shape>, String> {
    let (hw, hh) = (SIZE.0 / 2, SIZE.1 / 2);
    let head_y = hh - HEAD_FROM_TOP;
    let circle: Vec<Point> = (0..SIDES)
        .map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / f64::from(SIDES);
            let r = f64::from(HEAD / 2);
            #[expect(clippy::cast_possible_truncation, reason = "a few mm")]
            Point::new(
                (r * libm::cos(a)).round_ties_even() as i32,
                head_y + (r * libm::sin(a)).round_ties_even() as i32,
            )
        })
        .collect();
    let hole = boolean(
        &[vec![circle]],
        &[rect(-w / 2, head_y, w / 2, head_y + SLOT_LENGTH)],
        Bool::Union,
    )
    .map_err(|e| e.to_string())?;
    boolean(&[rect(-hw, -hh, hw, hh)], &hole, Bool::Difference).map_err(|e| e.to_string())
}

/// The keyhole insert, `KEY + POCKET` thick, keyhole face on the bed.
///
/// # Errors
/// Only if a boolean or meshing fails (a bug).
pub fn insert() -> Result<Solid, String> {
    let key = plate(SLOT_WIDTH)?;
    let relieved = offset(&key, -RELIEF.1, TOL).map_err(|e| e.to_string())?;
    slab_stack(&[
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: RELIEF.0,
        },
        SlabSpec {
            shapes: key,
            z0: RELIEF.0,
            z1: KEY,
        },
        SlabSpec {
            shapes: plate(POCKET_WIDTH)?,
            z0: KEY,
            z1: KEY + POCKET,
        },
    ])
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_insert_is_closed_and_its_keyhole_and_pocket_are_where_the_plates_had_them() {
        let s = insert().unwrap_or_else(|e| unreachable!("{e}"));
        assert!(s.is_closed());
        let (hw, hh) = (SIZE.0 / 2, SIZE.1 / 2);
        assert_eq!(s.bounds(), ([-hw, -hh, 0], [hw, hh, KEY + POCKET]));
        let head_y = hh - HEAD_FROM_TOP;
        // At the top of the slot, the keyhole layer's walls are 4.5 mm
        // apart and the pocket layer's 9.5 mm (on the 10 µm grid).
        let at = |z0: i32, z1: i32, x: i32| {
            s.vertices.iter().any(|v| {
                (z0..=z1).contains(&v[2])
                    && (v[0] - x).abs() <= 10
                    && (v[1] - (head_y + SLOT_LENGTH)).abs() <= 10
            })
        };
        assert!(at(RELIEF.0, KEY, SLOT_WIDTH / 2) && at(RELIEF.0, KEY, -SLOT_WIDTH / 2));
        assert!(at(KEY, KEY + POCKET, POCKET_WIDTH / 2));
        // The volume: the plate less the holes, give or take the relief.
        let v = s.volume6() / 6;
        let full = i128::from(SIZE.0) * i128::from(SIZE.1) * i128::from(KEY + POCKET);
        assert!(v < full && v > full * 9 / 10, "{v} of {full}");
    }
}
