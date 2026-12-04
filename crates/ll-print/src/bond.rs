//! The bond-test coupon (PLAN §9.2, "bond test: PLA↔PETG `fused`,
//! `interlock` and `mechanical` clip samples, pulled by hand to choose the
//! default"): pairs of tabs, one PLA and one PETG, each with a hole at its
//! free end to hook a finger through.
//!
//! - [`lap_pair`]: the tabs printed overlapping in a half-lap, the PLA
//!   below, the PETG on it, [`LAP`] long: `fused` as printed, `interlock`
//!   with the slicer's beam interlocking on.
//! - [`clip_pair`]: a PLA tab with a dovetail tongue and a PETG tab with
//!   its socket, [`CLEAR`] clear all round, printed apart and slid together
//!   from above: `mechanical`.
//!
//! Coordinates: µm, y up, z = 0 on the plate, the pair assembled along x
//! (PLA from x = 0, PETG to the right).

use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// Each tab's length, µm (the lap pair's PLA tab; the PETG tab is the
/// same).
pub const TAB: i32 = 35_000;
/// The lap pair's width, µm.
pub const WIDTH: i32 = 12_000;
/// The clip pair's width, µm: room for the socket's walls.
pub const CLIP_WIDTH: i32 = 16_000;
/// Every tab's thickness, µm.
pub const THICKNESS: i32 = 4_000;
/// The lap's length, µm.
pub const LAP: i32 = 10_000;
/// The finger holes' diameter, µm, and their centres' distance from the
/// tabs' free ends.
pub const HOLE: (i32, i32) = (6_000, 7_000);
/// The dovetail: neck width, tip width, length, µm.
pub const DOVETAIL: (i32, i32, i32) = (6_000, 10_000, 8_000);
/// The clearance round the dovetail in its socket, µm.
pub const CLEAR: i32 = 150;
/// Arc tolerance, µm.
const TOL: i32 = 5;

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    vec![vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]]
}

/// A hole of diameter `d` at `(x, y)`: 48 sides, flats on the circle.
fn hole(x: i32, y: i32, d: i32) -> Shape {
    let n = 48;
    let r = f64::from(d) / 2.0 / libm::cos(core::f64::consts::PI / f64::from(n));
    let mut ring: Vec<Point> = (0..n)
        .map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
            #[expect(clippy::cast_possible_truncation, reason = "µm, a few mm")]
            let p = Point::new(
                x + libm::round(r * libm::cos(a)) as i32,
                y + libm::round(r * libm::sin(a)) as i32,
            );
            p
        })
        .collect();
    ring.reverse();
    vec![ring]
}

/// `shapes` less `holes`.
fn less(shapes: &[Shape], holes: &[Shape]) -> Result<Vec<Shape>, String> {
    boolean(shapes, holes, Bool::Difference).map_err(|e| e.to_string())
}

/// `slabs` with the combs' first-layer relief under the bottom one.
fn relieved(slabs: Vec<SlabSpec>) -> Result<Solid, String> {
    let relief = crate::comb::RELIEF;
    let mut all = Vec::with_capacity(slabs.len() + 1);
    for s in slabs {
        if s.z0 == 0 {
            let bottom = offset(&s.shapes, -relief.1, TOL).map_err(|e| e.to_string())?;
            all.push(SlabSpec {
                shapes: bottom,
                z0: 0,
                z1: relief.0,
            });
            all.push(SlabSpec {
                shapes: s.shapes,
                z0: relief.0,
                z1: s.z1,
            });
        } else {
            all.push(s);
        }
    }
    slab_stack(&all).map_err(|e| e.to_string())
}

/// The lap pair: (PLA, PETG). The PLA tab runs from x = 0 to [`TAB`], its
/// last [`LAP`] the lap's lower half; the PETG tab from `TAB − LAP` to
/// `2·TAB − LAP`, its first [`LAP`] the lap's upper half, on the PLA.
///
/// # Errors
/// Only if a boolean or meshing fails (a bug).
pub fn lap_pair() -> Result<(Solid, Solid), String> {
    let (h, half) = (WIDTH / 2, THICKNESS / 2);
    let end = 2 * TAB - LAP;
    let pla_hole = hole(HOLE.1, 0, HOLE.0);
    let petg_hole = hole(end - HOLE.1, 0, HOLE.0);
    let pla = relieved(vec![
        SlabSpec {
            shapes: less(&[rect(0, -h, TAB, h)], std::slice::from_ref(&pla_hole))?,
            z0: 0,
            z1: half,
        },
        SlabSpec {
            shapes: less(&[rect(0, -h, TAB - LAP, h)], &[pla_hole])?,
            z0: half,
            z1: THICKNESS,
        },
    ])?;
    let petg = relieved(vec![
        SlabSpec {
            shapes: less(&[rect(TAB, -h, end, h)], std::slice::from_ref(&petg_hole))?,
            z0: 0,
            z1: half,
        },
        SlabSpec {
            shapes: less(&[rect(TAB - LAP, -h, end, h)], &[petg_hole])?,
            z0: half,
            z1: THICKNESS,
        },
    ])?;
    Ok((pla, petg))
}

/// The dovetail tongue on the PLA tab's end at x = `at`, along +x.
fn tongue(at: i32) -> Shape {
    let (neck, tip, len) = DOVETAIL;
    vec![vec![
        Point::new(at - 1, -neck / 2),
        Point::new(at + len, -tip / 2),
        Point::new(at + len, tip / 2),
        Point::new(at - 1, neck / 2),
    ]]
}

/// The clip pair, assembled: (PLA, PETG). The PLA tab runs from x = 0 to
/// [`TAB`] with the dovetail beyond; the PETG tab from `TAB + CLEAR`, its
/// socket the dovetail grown by [`CLEAR`].
///
/// # Errors
/// Only if a boolean or meshing fails (a bug).
pub fn clip_pair() -> Result<(Solid, Solid), String> {
    let e = |e: ll_core::ops::OpError| e.to_string();
    let h = CLIP_WIDTH / 2;
    let start = TAB + CLEAR;
    let end = start + TAB;
    let t = tongue(TAB);
    let pla_shape = boolean(
        &[rect(0, -h, TAB, h)],
        std::slice::from_ref(&t),
        Bool::Union,
    )
    .map_err(e)?;
    let pla_shape = less(&pla_shape, &[hole(HOLE.1, 0, HOLE.0)])?;
    let socket = offset(&[t], CLEAR, TOL).map_err(e)?;
    let petg_shape = less(&[rect(start, -h, end, h)], &socket)?;
    let petg_shape = less(&petg_shape, &[hole(end - HOLE.1, 0, HOLE.0)])?;
    let pla = relieved(vec![SlabSpec {
        shapes: pla_shape,
        z0: 0,
        z1: THICKNESS,
    }])?;
    let petg = relieved(vec![SlabSpec {
        shapes: petg_shape,
        z0: 0,
        z1: THICKNESS,
    }])?;
    Ok((pla, petg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lap_pair_overlaps_by_the_lap_one_half_each() {
        let (pla, petg) = lap_pair().unwrap();
        assert!(pla.is_closed() && petg.is_closed());
        let ((pl, ph), (gl, gh)) = (pla.bounds(), petg.bounds());
        assert_eq!((pl[0], ph[0]), (0, TAB));
        assert_eq!((gl[0], gh[0]), (TAB - LAP, 2 * TAB - LAP));
        assert_eq!((pl[2], ph[2], gl[2], gh[2]), (0, THICKNESS, 0, THICKNESS));
        // They meet, not cross: together they're the tabs' box less the
        // holes and the first layers' relief, give or take rounding.
        let vol = |s: &Solid| s.volume6() / 6;
        let box_ = i128::from(2 * TAB - LAP) * i128::from(WIDTH) * i128::from(THICKNESS);
        let holes = 2.0
            * core::f64::consts::PI
            * f64::from(HOLE.0 / 2)
            * f64::from(HOLE.0 / 2)
            * f64::from(THICKNESS);
        #[expect(clippy::cast_possible_truncation, reason = "µm³")]
        let want = box_ - holes as i128;
        let got = vol(&pla) + vol(&petg);
        assert!(got < want && got > want * 99 / 100, "{got} vs {want}");
    }

    #[test]
    fn the_dovetail_sits_in_its_socket_with_the_clearance() {
        let (pla, petg) = clip_pair().unwrap();
        assert!(pla.is_closed() && petg.is_closed());
        let ((pl, ph), (gl, gh)) = (pla.bounds(), petg.bounds());
        assert_eq!(ph[0], TAB + DOVETAIL.2);
        assert_eq!((gl[0], gh[0]), (TAB + CLEAR, 2 * TAB + CLEAR));
        assert_eq!(pl[1], -CLIP_WIDTH / 2);
        assert_eq!(gl[1], -CLIP_WIDTH / 2);
        // The socket's walls beside the tip stay thicker than two lines.
        let wall = (CLIP_WIDTH - DOVETAIL.1 - 2 * CLEAR) / 2;
        assert!(wall >= 840, "{wall}");
        // Their footprints don't touch: the tongue's sides are CLEAR from
        // the socket's.
        let t = tongue(TAB);
        let socket = offset(std::slice::from_ref(&t), CLEAR - 20, TOL).unwrap();
        let petg_ring = less(
            &[rect(
                TAB + CLEAR,
                -CLIP_WIDTH / 2,
                2 * TAB + CLEAR,
                CLIP_WIDTH / 2,
            )],
            &offset(&[t], CLEAR, TOL).unwrap(),
        )
        .unwrap();
        let hit = boolean(&socket, &petg_ring, Bool::Intersect).unwrap();
        assert_eq!(ll_core::ops::total_area2(&hit), 0);
    }
}
