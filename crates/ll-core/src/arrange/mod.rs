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
    // The opening radius is the corner radius, never below g/2: a sharper
    // hole corner would be a gap narrower than g.
    let rc = rc.max(g / 2);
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
        if hole.is_empty() && rc > g / 2 {
            // Too tight for the full corner radius: the smallest allowed one.
            hole = open(g / 2)?;
        }
        if hole.is_empty() || total_area2(&hole) / 2 < hole_min {
            out.solid.push(f.outer[0]);
            continue;
        }
        out.holes.extend(hole);
    }
    Ok(out)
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
