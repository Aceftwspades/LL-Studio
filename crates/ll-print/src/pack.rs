//! Plate packing (PLAN §9.2, "plate packing with 45°"): several printed
//! parts on as few plates as they fit, each turned in 45° steps.
//!
//! Greedy, biggest footprint first. Each part goes on the first plate it
//! fits, at the turn and place whose top edge is lowest (then leftmost):
//! for every turn, it's tried at the left margin and beside each part
//! already there, and slid up from the bottom margin in 1 mm steps until
//! its footprint is at least `gap` from every other part's. Footprints
//! are the parts' real outlines, not boxes, so arcs nest inside arcs and
//! a long part can lie on the diagonal.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use ll_mesh::solid::Solid;

/// The turns tried, degrees anticlockwise, in order of preference.
pub const TURNS: [i32; 8] = [0, 90, 180, 270, 45, 135, 225, 315];
/// The slide step, µm.
const STEP: i32 = 1_000;
/// Arc tolerance of the gap offset, µm.
const TOL: i32 = 50;

/// Where one part goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Its plate, from 0.
    pub plate: usize,
    /// Its turn, degrees anticlockwise about the origin, before moving.
    pub turn: i32,
    /// Its move after turning, µm.
    pub at: (i32, i32),
}

/// `shapes` turned `deg` degrees anticlockwise about the origin.
#[must_use]
pub fn turn_shapes(shapes: &[Shape], deg: i32) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|r| r.iter().map(|&p| turn_point(p, deg)).collect())
                .collect()
        })
        .collect()
}

/// `solid` turned `deg` degrees anticlockwise about the z axis. The
/// triangles don't change, so a closed mesh stays closed.
pub fn turn_solid(solid: &mut Solid, deg: i32) {
    for v in &mut solid.vertices {
        let p = turn_point(Point::new(v[0], v[1]), deg);
        (v[0], v[1]) = (p.x, p.y);
    }
}

fn turn_point(p: Point, deg: i32) -> Point {
    match deg.rem_euclid(360) {
        0 => p,
        90 => Point::new(-p.y, p.x),
        180 => Point::new(-p.x, -p.y),
        270 => Point::new(p.y, -p.x),
        d => {
            let a = f64::from(d).to_radians();
            let (c, s) = (libm::cos(a), libm::sin(a));
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "µm within the working range"
            )]
            let q = Point::new(
                libm::round(x * c - y * s) as i32,
                libm::round(x * s + y * c) as i32,
            );
            q
        }
    }
}

/// A box: x and y low, then high, µm.
type Box2 = (i32, i32, i32, i32);

fn bbox(shapes: &[Shape]) -> Option<Box2> {
    let mut it = shapes.iter().flatten().flatten();
    let first = it.next()?;
    let mut b = (first.x, first.y, first.x, first.y);
    for p in it {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    Some(b)
}

fn moved(shapes: &[Shape], dx: i32, dy: i32) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|r| r.iter().map(|p| Point::new(p.x + dx, p.y + dy)).collect())
                .collect()
        })
        .collect()
}

/// One plate: the parts on it, each grown by the gap, and their boxes.
struct Plate {
    grown: Vec<(Vec<Shape>, Box2)>,
}

impl Plate {
    fn clear(&self, shapes: &[Shape], b: Box2) -> Result<bool, OpError> {
        for (g, gb) in &self.grown {
            if b.2 < gb.0 || gb.2 < b.0 || b.3 < gb.1 || gb.3 < b.1 {
                continue;
            }
            if total_area2(&boolean(g, shapes, Bool::Intersect)?) != 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Places parts with footprints `footprints` (µm, y up, any origin) on
/// plates `bed` big, `margin` in from the edges and `gap` apart, in
/// [`TURNS`]: one [`Placement`] per part, in the parts' order.
///
/// # Errors
/// When a part doesn't fit an empty plate at any turn, or an offset or
/// boolean leaves the working range.
pub fn pack(
    footprints: &[Vec<Shape>],
    bed: (i32, i32),
    margin: i32,
    gap: i32,
) -> Result<Vec<Placement>, String> {
    let e = |e: OpError| e.to_string();
    let mut order: Vec<usize> = (0..footprints.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(total_area2(&footprints[i])));
    let mut plates: Vec<Plate> = Vec::new();
    let mut out = vec![
        Placement {
            plate: 0,
            turn: 0,
            at: (0, 0),
        };
        footprints.len()
    ];
    let (x_max, y_max) = (bed.0 - margin, bed.1 - margin);
    for i in order {
        let turned: Vec<(i32, Vec<Shape>, Box2)> = TURNS
            .iter()
            .filter_map(|&t| {
                let s = turn_shapes(&footprints[i], t);
                bbox(&s).map(|b| (t, s, b))
            })
            .filter(|(_, _, b)| b.2 - b.0 <= x_max - margin && b.3 - b.1 <= y_max - margin)
            .collect();
        if turned.is_empty() {
            return Err(format!(
                "part {} doesn't fit the plate at any 45° turn",
                i + 1
            ));
        }
        let mut done = None;
        for (p, plate) in plates.iter().enumerate() {
            // (top, left, turn, move)
            let mut best: Option<(i32, i32, i32, (i32, i32))> = None;
            for (t, s, b) in &turned {
                let (w, h) = (b.2 - b.0, b.3 - b.1);
                let mut xs = vec![margin];
                xs.extend(plate.grown.iter().map(|(_, gb)| gb.2 + 1));
                xs.retain(|&x| x + w <= x_max);
                xs.sort_unstable();
                xs.dedup();
                for x in xs {
                    let mut y = margin;
                    while y + h <= y_max {
                        if best.is_some_and(|bst| y + h >= bst.0) {
                            break;
                        }
                        let (dx, dy) = (x - b.0, y - b.1);
                        let at = moved(s, dx, dy);
                        let ab = (x, y, x + w, y + h);
                        if plate.clear(&at, ab).map_err(e)? {
                            best = Some((y + h, x, *t, (dx, dy)));
                            break;
                        }
                        y += STEP;
                    }
                }
            }
            if let Some((_, _, t, d)) = best {
                done = Some((p, t, d));
                break;
            }
        }
        let (p, t, d) = match done {
            Some(x) => x,
            None => {
                plates.push(Plate { grown: Vec::new() });
                let (t, _, b) = &turned[0];
                (plates.len() - 1, *t, (margin - b.0, margin - b.1))
            }
        };
        let s = moved(&turn_shapes(&footprints[i], t), d.0, d.1);
        let g = offset(&s, gap, TOL).map_err(e)?;
        let gb = bbox(&g).unwrap_or((0, 0, 0, 0));
        plates[p].grown.push((g, gb));
        out[i] = Placement {
            plate: p,
            turn: t,
            at: d,
        };
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: i32, h: i32) -> Vec<Shape> {
        vec![vec![vec![
            Point::new(0, 0),
            Point::new(w, 0),
            Point::new(w, h),
            Point::new(0, h),
        ]]]
    }

    /// An arc of a ring, radius `r` to `r + t`, from −45° to +45° about
    /// −y (its middle down), points every degree.
    fn arc(r: f64, t: f64) -> Vec<Shape> {
        let mut ring = Vec::new();
        let pt = |rad: f64, deg: f64| {
            let a = (deg - 90.0).to_radians();
            #[expect(clippy::cast_possible_truncation, reason = "µm")]
            let p = Point::new(
                libm::round(rad * libm::cos(a)) as i32,
                libm::round(rad * libm::sin(a)) as i32,
            );
            p
        };
        for k in -45..=45 {
            ring.push(pt(r + t, f64::from(k)));
        }
        for k in (-45..=45).rev() {
            ring.push(pt(r, f64::from(k)));
        }
        vec![vec![ring]]
    }

    fn check(fp: &[Vec<Shape>], placed: &[Placement], bed: (i32, i32), margin: i32, gap: i32) {
        for (i, (f, p)) in fp.iter().zip(placed).enumerate() {
            let s = moved(&turn_shapes(f, p.turn), p.at.0, p.at.1);
            let b = bbox(&s).unwrap();
            assert!(
                b.0 >= margin && b.1 >= margin && b.2 <= bed.0 - margin && b.3 <= bed.1 - margin,
                "part {i} at {b:?}"
            );
            for (j, (g, q)) in fp.iter().zip(placed).enumerate().skip(i + 1) {
                if q.plate != p.plate {
                    continue;
                }
                let o = moved(&turn_shapes(g, q.turn), q.at.0, q.at.1);
                let grown = offset(&s, gap - 100, TOL).unwrap();
                let hit = boolean(&grown, &o, Bool::Intersect).unwrap();
                assert_eq!(
                    total_area2(&hit),
                    0,
                    "parts {i} and {j} closer than the gap"
                );
            }
        }
    }

    #[test]
    fn small_parts_share_a_plate_and_too_many_spill_to_another() {
        let bed = (256_000, 256_000);
        let fp = vec![rect(100_000, 100_000); 5];
        let placed = pack(&fp, bed, 5_000, 5_000).unwrap();
        check(&fp, &placed, bed, 5_000, 5_000);
        // 4 squares of 100 mm on one 246 mm plate, the fifth on another.
        assert_eq!(placed.iter().filter(|p| p.plate == 0).count(), 4);
        assert_eq!(placed.iter().filter(|p| p.plate == 1).count(), 1);
    }

    #[test]
    fn a_long_part_lies_on_the_diagonal() {
        let bed = (256_000, 256_000);
        // 300 × 30 mm: too long for 246 mm across, fits the 348 mm diagonal.
        let fp = vec![rect(300_000, 30_000)];
        let placed = pack(&fp, bed, 5_000, 5_000).unwrap();
        assert_eq!(placed[0].turn % 90, 45);
        check(&fp, &placed, bed, 5_000, 5_000);
        assert!(pack(&[rect(400_000, 30_000)], bed, 5_000, 5_000).is_err());
    }

    #[test]
    fn ring_quarters_nest_on_one_plate() {
        let bed = (256_000, 256_000);
        // A 260 mm frame's quarters: 130 to 138 mm, 192 mm across each.
        let fp = vec![arc(130_000.0, 8_000.0); 4];
        let placed = pack(&fp, bed, 5_000, 5_000).unwrap();
        check(&fp, &placed, bed, 5_000, 5_000);
        assert!(placed.iter().all(|p| p.plate == 0), "{placed:?}");
    }
}
