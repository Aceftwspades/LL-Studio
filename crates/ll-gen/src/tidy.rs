//! The clean-up the drawn lace families share (L-system wreaths, Celtic
//! knots, rose windows, art deco): from the wood drawn in a round window,
//! the holes that cut clean.
//!
//! - A ring of frame is added round the window, so the clean-up treats
//!   the rim as wood that carries on.
//! - Narrow gaps (under the profile's minimum) are filled by a closing and
//!   parts thinner than the wood's grain-aware width rule cut back by
//!   [`crate::landscape::open_land`], by turns until neither changes (at
//!   most four rounds; the opening last).
//! - Only the wood joined to the rim (the largest piece, the frame being
//!   in it) is kept; holes under [`HOLE_MIN`] are dropped.

use crate::family::Grain;
use crate::web::HOLE_MIN;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// A circle of radius `r` µm about the origin (256 sides, counter-clockwise).
#[must_use]
pub fn circle(r: f64) -> Shape {
    vec![
        (0..256)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 256.0;
                #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
                Point::new(
                    (r * libm::cos(a)).round() as i32,
                    (r * libm::sin(a)).round() as i32,
                )
            })
            .collect(),
    ]
}

/// The holes in a round window `r` µm across that leave `wood` (drawn
/// inside it), cleaned to cut: gaps filled, thin parts cut back, loose
/// wood dropped.
///
/// # Errors
/// A geometry failure.
pub fn holes(
    r: f64,
    wood: &[Shape],
    wall: i32,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let window: Vec<Shape> = vec![circle(r)];
    let frame = boolean(
        &[circle(r + 4.0 * f64::from(wall + min_gap))],
        &window,
        Bool::Difference,
    )?;
    let inside = boolean(&boolean(wood, &[], Bool::Union)?, &window, Bool::Intersect)?;
    let mut wood = boolean(&inside, &frame, Bool::Union)?;
    let half_gap = min_gap / 2 + 2 * tol;
    for _ in 0..4 {
        let closed = offset(&offset(&wood, half_gap, tol)?, -half_gap, tol)?;
        let next = crate::landscape::open_land(&closed, wall, grain, tol)?;
        let moved = total_area2(&boolean(&next, &wood, Bool::Difference)?)
            + total_area2(&boolean(&wood, &next, Bool::Difference)?);
        wood = next;
        if moved == 0 {
            break;
        }
    }
    let mut pieces: Vec<(i64, Shape)> = wood
        .into_iter()
        .map(|p| (total_area2(std::slice::from_ref(&p)), p))
        .collect();
    pieces.sort_by_key(|(a, _)| core::cmp::Reverse(*a));
    let joined: Vec<Shape> = pieces.into_iter().take(1).map(|(_, p)| p).collect();
    Ok(boolean(&window, &joined, Bool::Difference)?
        .into_iter()
        .filter(|h| total_area2(std::slice::from_ref(h)) / 2 >= HOLE_MIN)
        .collect())
}
