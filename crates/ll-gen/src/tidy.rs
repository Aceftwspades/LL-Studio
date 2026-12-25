//! The clean-up the drawn lace families share (L-system wreaths, Celtic
//! knots, rose windows, art deco): from the wood drawn in a round window,
//! the holes that cut clean.
//!
//! - A ring of frame is added round the window, so the clean-up treats
//!   the rim as wood that carries on.
//! - Narrow gaps (under the profile's minimum) are filled by a closing,
//!   then parts thinner than the wood's grain-aware width rule cut back by
//!   [`crate::landscape::open_land`]. Once is enough: a closing and then an
//!   opening leave nothing for a second turn of the two to change, and all
//!   it would add is its rounding.
//! - A last closing fills the notches the opening leaves. Where it brings
//!   back a wall the opening took (two holes nearly meeting), the wall is
//!   thickened to the wall rule and the closing repeated (at most six
//!   times; wood only grows).
//! - Outlines are thinned (Douglas–Peucker) to the arc tolerance, or the
//!   rounding piles up points.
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

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

/// A band `w` µm wide from `p` to `q` with round ends (a rectangle and
/// two 12-sided discs), for drawn veins, branches and strands.
#[must_use]
pub fn stroke(p: (f64, f64), q: (f64, f64), w: f64) -> Vec<Shape> {
    let h = w / 2.0;
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let l = libm::hypot(dx, dy).max(1e-9);
    let (nx, ny) = (-dy / l * h, dx / l * h);
    let mut r = vec![
        pt(p.0 + nx, p.1 + ny),
        pt(q.0 + nx, q.1 + ny),
        pt(q.0 - nx, q.1 - ny),
        pt(p.0 - nx, p.1 - ny),
    ];
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    let disc = |c: (f64, f64)| -> Shape {
        let mut d: Vec<Point> = (0..12)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 12.0;
                pt(c.0 + h * libm::cos(a), c.1 + h * libm::sin(a))
            })
            .collect();
        if ll_core::flatten::area2(&d) < 0 {
            d.reverse();
        }
        vec![d]
    };
    vec![vec![r], disc(p), disc(q)]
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
    let drawn = boolean(&inside, &frame, Bool::Union)?;
    let filled = close(&drawn, min_gap, tol)?;
    let opened: Vec<Shape> = crate::landscape::open_land(&filled, wall, grain, tol)?
        .iter()
        .map(|p| thin(p, f64::from(tol)))
        .collect();
    // Closed and opened, the wood is what opening its closing would leave.
    let closed = close(&opened, min_gap, tol)?;
    let closed = thickened(closed, opened, wall, min_gap, grain, tol)?;
    let wood: Vec<Shape> = closed.iter().map(|p| thin(p, f64::from(tol))).collect();
    let mut pieces: Vec<(i64, Shape)> = wood
        .into_iter()
        .map(|p| (total_area2(std::slice::from_ref(&p)), p))
        .collect();
    pieces.sort_by_key(|(a, _)| core::cmp::Reverse(*a));
    let joined: Vec<Shape> = pieces.into_iter().take(1).map(|(_, p)| p).collect();
    let raw = boolean(&window, &joined, Bool::Difference)?;
    let thinned: Vec<Shape> = raw.iter().map(|h| thin(h, f64::from(tol))).collect();
    Ok(boolean(&thinned, &[], Bool::Union)?
        .into_iter()
        .filter(|h| total_area2(std::slice::from_ref(h)) / 2 >= HOLE_MIN)
        .collect())
}

/// How far past half a limit (a gap's, a wall's) to open or close, µm, so
/// the rounding of the arcs, to `tol`, never leaves what fails it. A quick
/// look, at a coarser `tol`, goes no farther than the cut does, or it would
/// lose walls and gaps that the cut keeps.
pub(crate) fn past(tol: i32) -> i32 {
    2 * tol.min(10)
}

/// `wood` with every gap too narrow for `min_gap` filled.
fn close(wood: &[Shape], min_gap: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let half = min_gap / 2 + past(tol);
    offset(&offset(wood, half, tol)?, -half, tol)
}

/// After an opening: a last closing fills the V-notches left between the
/// discs it rounds wood with (it can't narrow anything). Where two holes
/// nearly meet, the closing brings back the thin wall the opening took (a
/// waist too narrow to cut, between walls too thin to keep): there the
/// wall is thickened to the wall rule instead, and the closing repeated
/// (wood only grows, so it settles; at most six times).
///
/// # Errors
/// A geometry failure.
pub fn settle(
    wood: &[Shape],
    wall: i32,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let closed = close(wood, min_gap, tol)?;
    let opened = crate::landscape::open_land(&closed, wall, grain, tol)?;
    thickened(closed, opened, wall, min_gap, grain, tol)
}

/// `closed` with the walls thickened that opening it (to `opened`) takes
/// away, and the gaps that narrows filled in turn: see [`settle`].
fn thickened(
    mut closed: Vec<Shape>,
    mut opened: Vec<Shape>,
    wall: i32,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    // Only walls as big as the width check reports (half the width rule
    // squared, halved), and none that are all sliver: the rounding between
    // two passes runs on along a whole outline.
    let w = grain.min_width.min(wall) / 2;
    let least = i64::from(w) * i64::from(w) / 2;
    for _ in 0..6 {
        let mut bridges = Vec::new();
        for b in boolean(&closed, &opened, Bool::Difference)? {
            let one = std::slice::from_ref(&b);
            if total_area2(one) / 2 >= least && !offset(one, -2 * tol, tol)?.is_empty() {
                bridges.push(b);
            }
        }
        if bridges.is_empty() {
            break;
        }
        let thick = offset(&bridges, wall / 2 + past(tol), tol)?;
        let grown = boolean(&closed, &thick, Bool::Union)?;
        closed = close(&grown, min_gap, tol)?;
        opened = crate::landscape::open_land(&closed, wall, grain, tol)?;
    }
    Ok(closed)
}

/// Douglas–Peucker on one closed ring: drops points within `tol` of the
/// chord, splitting at the ring's two farthest-apart points.
fn thin_ring(r: &[Point], tol: f64) -> Vec<Point> {
    fn dp(p: &[Point], tol: f64, keep: &mut [bool], lo: usize, hi: usize) {
        if hi <= lo + 1 {
            return;
        }
        let (a, b) = (p[lo], p[hi % p.len()]);
        let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        let l = libm::hypot(dx, dy);
        let (mut far, mut at) = (0.0, lo);
        for (k, q) in p.iter().enumerate().take(hi).skip(lo + 1) {
            let (qx, qy) = (f64::from(q.x - a.x), f64::from(q.y - a.y));
            let d = if l < 1e-9 {
                libm::hypot(qx, qy)
            } else {
                (qx * dy - qy * dx).abs() / l
            };
            if d > far {
                (far, at) = (d, k);
            }
        }
        if far > tol {
            keep[at] = true;
            dp(p, tol, keep, lo, at);
            dp(p, tol, keep, at, hi);
        }
    }
    let n = r.len();
    if n < 8 {
        return r.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    let mid = (1..n)
        .max_by_key(|&k| {
            let (dx, dy) = (i64::from(r[k].x - r[0].x), i64::from(r[k].y - r[0].y));
            dx * dx + dy * dy
        })
        .unwrap_or(n / 2);
    keep[mid] = true;
    dp(r, tol, &mut keep, 0, mid);
    dp(r, tol, &mut keep, mid, n);
    let out: Vec<Point> = r
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect();
    if out.len() < 3 { r.to_vec() } else { out }
}

/// A shape thinned to within `tol` µm.
fn thin(s: &Shape, tol: f64) -> Shape {
    s.iter().map(|r| thin_ring(r, tol)).collect()
}
