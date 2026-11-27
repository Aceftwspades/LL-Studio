//! The arrangement (ARCHITECTURE §4 S2, PLAN §3.1a): noding by clustering
//! and iterated snap rounding, a half-edge face trace, and the face filter
//! that turns `open` faces into holes.

pub mod faces;
pub mod snap;

use crate::geom::Point;
use crate::ops::{OpError, Shape, offset, total_area2};
use faces::Face;

/// What the face filter made of a set of faces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    /// Holes to cut, one shape per opened face.
    pub holes: Vec<Shape>,
    /// Faces left solid because they are too small or too thin (a point on each).
    pub solid: Vec<Point>,
}

/// Face filter (PLAN §3.1a step 4). Each face becomes a hole inset by
/// `wall / 2` with corner radius `rc` (shrink by wall/2 + rc, grow by rc), so
/// neighbouring holes leave a wall of `wall` between them. Per face, no
/// global union.
///
/// - The opening radius is max(rc, g/2), never below `g / 2`: a face that
///   can't take a circle of radius wall/2 + that radius retries with
///   rc' = g/2, and is left solid if even that fails (thin lobes, slivers).
/// - `hole_min` (µm²) is tested on the resulting hole, not the face.
/// - No specks inside a hole: inner rings smaller than wall² (left by a
///   degenerate spike in the face) are dropped; the wall around an island
///   face stays.
/// - If the inset splits a face at a neck, a piece closer than `wall` to a
///   larger piece of the same face stays solid (both grown back would leave
///   a wall thinner than `wall` between them).
pub fn open_faces(
    faces: &[Face],
    wall: i32,
    rc: i32,
    g: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Opened, OpError> {
    let mut out = Opened::default();
    let half = wall / 2;
    // The opening radius is the corner radius, never below g/2 (plus twice
    // the flattening tolerance, so a hole tip exactly g wide can't come out
    // a few µm under it): a sharper hole corner would be a gap narrower than g.
    let rmin = g / 2 + 2 * tol;
    let rc = rc.max(rmin);
    for f in faces {
        let shape = vec![f.shape()];
        let open = |r: i32| -> Result<Vec<Shape>, OpError> {
            offset(&offset(&shape, -(half + r), tol)?, r, tol)
        };
        let mut hole = if offset(&shape, -(half + rc), tol)?.is_empty() {
            Vec::new()
        } else {
            open(rc)?
        };
        if hole.is_empty() && rc > rmin {
            // Too tight for the full corner radius: the smallest allowed one.
            hole = open(rmin)?;
        }
        if hole.len() > 1 {
            // The erosion split the face at a neck. Pieces at least `wall`
            // apart are fine; a piece closer than that to a larger one would
            // leave a thin wall between them, so it stays solid.
            let mut pieces: Vec<(i64, Shape)> = hole
                .into_iter()
                .map(|h| (total_area2(std::slice::from_ref(&h)), h))
                .collect();
            pieces.sort_by_key(|p| std::cmp::Reverse(p.0));
            let mut kept: Vec<(Shape, Vec<Shape>)> = Vec::new();
            for (_, h) in pieces {
                let grown = offset(std::slice::from_ref(&h), half, tol)?;
                let mut clear = true;
                for (_, g) in &kept {
                    if !crate::ops::boolean(&grown, g, crate::ops::Bool::Intersect)?.is_empty() {
                        clear = false;
                        break;
                    }
                }
                if clear {
                    kept.push((h, grown));
                } else if let Some(p) = h.first().and_then(|r| r.first()) {
                    out.solid.push(*p);
                }
            }
            hole = kept.into_iter().map(|(h, _)| h).collect();
        }
        // Specks the offsets leave inside a hole (from a degenerate spike in
        // the face) would fall out: drop inner rings smaller than wall². Real
        // material inside a hole (the wall around an island face, which holds
        // its own hole) is always bigger than that.
        let speck = i64::from(wall) * i64::from(wall);
        for h in &mut hole {
            let outer = h.remove(0);
            h.retain(|ring| crate::flatten::area2(ring).abs() / 2 >= speck);
            h.insert(0, outer);
        }
        if hole.is_empty() || total_area2(&hole) / 2 < hole_min {
            out.solid.push(f.outer[0]);
            continue;
        }
        out.holes.extend(hole);
    }
    enforce_walls(&mut out, half, tol)?;
    Ok(out)
}

/// Bounding box of a shape.
fn bbox(s: &Shape) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in s.iter().flatten() {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    b
}

/// The face filter's promise, checked: no two holes closer than a wall.
/// Neighbours opened from adjacent faces sit exactly a wall apart; a pair
/// closer than that (an edge case where faces overlap slightly, such as a
/// curve ending just past a spoke) keeps the larger hole and leaves the
/// smaller one solid. The margin of twice the tolerance keeps correctly
/// spaced neighbours from ever counting.
fn enforce_walls(out: &mut Opened, half: i32, tol: i32) -> Result<(), OpError> {
    let r = half - 2 * tol;
    if r <= 0 || out.holes.len() < 2 {
        return Ok(());
    }
    let n = out.holes.len();
    let boxes: Vec<_> = out.holes.iter().map(bbox).collect();
    let area: Vec<i64> = out
        .holes
        .iter()
        .map(|h| total_area2(std::slice::from_ref(h)))
        .collect();
    let mut grown: Vec<Option<Vec<Shape>>> = vec![None; n];
    let mut dropped = vec![false; n];
    // Largest first, so a large hole is never lost to a small one.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(area[i]));
    for (k, &i) in order.iter().enumerate() {
        if dropped[i] {
            continue;
        }
        for &j in &order[k + 1..] {
            if dropped[j] {
                continue;
            }
            let (a, b) = (boxes[i], boxes[j]);
            let m = 2 * r;
            if a.2 + m < b.0 || b.2 + m < a.0 || a.3 + m < b.1 || b.3 + m < a.1 {
                continue;
            }
            for x in [i, j] {
                if grown[x].is_none() {
                    grown[x] = Some(offset(std::slice::from_ref(&out.holes[x]), r, tol)?);
                }
            }
            let (Some(gi), Some(gj)) = (&grown[i], &grown[j]) else {
                continue;
            };
            if !crate::ops::boolean(gi, gj, crate::ops::Bool::Intersect)?.is_empty() {
                dropped[j] = true;
            }
        }
    }
    let mut kept = Vec::with_capacity(n);
    for (i, h) in std::mem::take(&mut out.holes).into_iter().enumerate() {
        if dropped[i] {
            if let Some(p) = h.first().and_then(|r| r.first()) {
                out.solid.push(*p);
            }
        } else {
            kept.push(h);
        }
    }
    out.holes = kept;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::faces::faces;
    use super::snap::{Path, node};
    use super::*;
    use crate::validate::{min_gap, min_width};

    fn grid(n: i32, pitch: i32) -> Vec<Face> {
        let s = n * pitch;
        let mut paths = vec![Path {
            source: 0,
            points: vec![
                Point::new(0, 0),
                Point::new(s, 0),
                Point::new(s, s),
                Point::new(0, s),
            ],
            closed: true,
        }];
        for k in 1..n {
            let u = u32::try_from(k).unwrap();
            paths.push(Path {
                source: u,
                points: vec![Point::new(k * pitch, 0), Point::new(k * pitch, s)],
                closed: false,
            });
            paths.push(Path {
                source: 100 + u,
                points: vec![Point::new(0, k * pitch), Point::new(s, k * pitch)],
                closed: false,
            });
        }
        faces(&node(&paths))
    }

    #[test]
    fn opened_cells_leave_walls_of_the_wall_width() {
        let f = grid(4, 10_000);
        let o = open_faces(&f, 2_000, 1_000, 2_500, 6_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 16);
        assert!(o.solid.is_empty());
        // Material = a sheet larger than the grid minus the holes, so only
        // the inner walls are thin: exactly 2 mm (1.9 passes, 2.1 doesn't),
        // and every hole respects the 2.5 mm gap.
        let sheet = vec![vec![
            Point::new(-5_000, -5_000),
            Point::new(45_000, -5_000),
            Point::new(45_000, 45_000),
            Point::new(-5_000, 45_000),
        ]];
        let material =
            crate::ops::boolean(&[sheet], &o.holes, crate::ops::Bool::Difference).unwrap();
        let gaps = min_gap(&material, 2_500, 10).unwrap();
        assert!(gaps.is_empty(), "{gaps:?}");
        assert!(min_width(&material, 1_900, 10).unwrap().is_empty());
        assert!(!min_width(&material, 2_100, 10).unwrap().is_empty());
    }

    #[test]
    fn a_face_split_by_the_inset_keeps_pieces_that_are_a_wall_apart() {
        // A dumbbell: two 12 mm squares joined by a 4 mm neck. The inset
        // (wall/2 + rc) splits it; the two holes end up more than a wall
        // apart, so both are cut and no wall is thin.
        let p = |x: i32, y: i32| Point::new(x, y);
        let outer = vec![
            p(0, 0),
            p(12_000, 0),
            p(12_000, 4_000),
            p(16_000, 4_000),
            p(16_000, 0),
            p(28_000, 0),
            p(28_000, 12_000),
            p(16_000, 12_000),
            p(16_000, 8_000),
            p(12_000, 8_000),
            p(12_000, 12_000),
            p(0, 12_000),
        ];
        let f = Face {
            outer,
            holes: Vec::new(),
        };
        let o = open_faces(&[f], 2_000, 1_000, 2_500, 1_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 2);
        let sheet = vec![vec![
            p(-5_000, -5_000),
            p(33_000, -5_000),
            p(33_000, 17_000),
            p(-5_000, 17_000),
        ]];
        let m = crate::ops::boolean(&[sheet], &o.holes, crate::ops::Bool::Difference).unwrap();
        assert!(min_width(&m, 1_900, 10).unwrap().is_empty());
    }

    #[test]
    fn holes_closer_than_a_wall_keep_the_larger() {
        // Two faces that overlap by 1 mm (an arrangement edge case): their
        // holes would be 1 mm apart instead of a 2 mm wall.
        let sq = |x: i32, w: i32| Face {
            outer: vec![
                Point::new(x, 0),
                Point::new(x + w, 0),
                Point::new(x + w, 12_000),
                Point::new(x, 12_000),
            ],
            holes: Vec::new(),
        };
        let o = open_faces(
            &[sq(0, 14_000), sq(13_000, 10_000)],
            2_000,
            1_000,
            2_500,
            1_000_000,
            10,
        )
        .unwrap();
        assert_eq!(o.holes.len(), 1, "the smaller hole stays solid");
        assert_eq!(o.solid.len(), 1);
        // Correctly spaced neighbours are untouched.
        let ok = open_faces(
            &[sq(0, 12_000), sq(12_000, 12_000)],
            2_000,
            1_000,
            2_500,
            1_000_000,
            10,
        )
        .unwrap();
        assert_eq!(ok.holes.len(), 2);
    }

    #[test]
    fn small_cells_stay_solid_and_are_reported() {
        // 4 mm cells: 4 − 2 (wall) = 2 mm of hole, under the 2.5 mm gap.
        let f = grid(3, 4_000);
        let o = open_faces(&f, 2_000, 1_000, 2_500, 6_000_000, 10).unwrap();
        assert!(o.holes.is_empty());
        assert_eq!(o.solid.len(), 9);
    }

    #[test]
    fn tight_cells_fall_back_to_the_minimum_corner_radius() {
        // 6 mm cells, wall 2, rc 2: wall/2 + rc = 3 → empty; g/2 = 1.25 opens.
        let f = grid(2, 6_000);
        let o = open_faces(&f, 2_000, 2_000, 2_500, 1_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 4);
    }

    #[test]
    fn hole_min_is_tested_on_the_hole() {
        // 10 mm cells → 8 mm holes (≈ 62 mm² with rounded corners).
        let f = grid(1, 10_000);
        assert_eq!(
            open_faces(&f, 2_000, 1_000, 2_500, 70_000_000, 10)
                .unwrap()
                .solid
                .len(),
            1
        );
        assert_eq!(
            open_faces(&f, 2_000, 1_000, 2_500, 50_000_000, 10)
                .unwrap()
                .holes
                .len(),
            1
        );
    }
}
