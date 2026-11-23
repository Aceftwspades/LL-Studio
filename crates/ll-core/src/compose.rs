//! Composition, first step (PLAN §3.1, C0): material = outline − holes.
//!
//! Contours are flattened with the material-preserving rule first (outlines
//! clockwise, holes counter-clockwise), so the composed material always
//! contains the designed material.
//!
//! **Hole rule** (PLAN §3.1a face filter): every hole must admit a circle of
//! radius `g/2`. Each hole is opened (shrunk by g/2 and grown back), which
//! rounds narrow tips that a laser would burn rather than cut. A hole that
//! vanishes entirely is too small and stays solid (reported as info). Opening
//! only ever *adds* material.

use crate::flatten::{area2, flatten};
use crate::geom::{Contour, Point};
use crate::ops::{Bool, OpError, Shape, boolean, offset};

fn positive(c: &Contour, tol: i32) -> Shape {
    let mut p = flatten(c, tol);
    if area2(&p) < 0 {
        p.reverse();
    }
    vec![p]
}

/// The result of composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composed {
    /// Material shapes.
    pub material: Vec<Shape>,
    /// Holes left solid by the hole rule (start point of each, for an Info issue).
    pub filled: Vec<Point>,
}

/// Material from outlines (clockwise) minus holes (counter-clockwise),
/// flattened at `tol` µm, with the hole rule for minimum gap `g` µm.
pub fn cut_holes(
    outlines: &[Contour],
    holes: &[Contour],
    tol: i32,
    g: i32,
) -> Result<Composed, OpError> {
    let a: Vec<Shape> = outlines.iter().map(|c| positive(c, tol)).collect();
    let mut b: Vec<Shape> = Vec::new();
    let mut filled = Vec::new();
    for h in holes {
        let shape = positive(h, tol);
        let opened = if g > 0 {
            offset(
                &offset(std::slice::from_ref(&shape), -g / 2, tol)?,
                g / 2,
                tol,
            )?
        } else {
            vec![shape]
        };
        if opened.is_empty() {
            filled.push(h.start);
        }
        b.extend(opened);
    }
    Ok(Composed {
        material: boolean(&a, &b, Bool::Difference)?,
        filled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Seg;

    fn rect(x: i32, y: i32, w: i32, h: i32, clockwise: bool) -> Contour {
        let mut pts = vec![
            Point::new(x, y),
            Point::new(x + w, y),
            Point::new(x + w, y + h),
            Point::new(x, y + h),
        ];
        if !clockwise {
            pts.reverse();
        }
        Contour::polygon(&pts).unwrap_or(Contour {
            start: Point::new(0, 0),
            segs: Vec::<Seg>::new(),
            closed: true,
        })
    }

    #[test]
    fn a_hole_smaller_than_the_gap_stays_solid() {
        let out = rect(0, 0, 30_000, 30_000, true);
        let tiny = rect(10_000, 10_000, 1_500, 1_500, false);
        let big = rect(20_000, 20_000, 5_000, 5_000, false);
        let c = cut_holes(&[out], &[tiny, big], 10, 2_500).unwrap();
        assert_eq!(c.filled.len(), 1);
        assert_eq!(c.material.len(), 1);
        assert_eq!(c.material[0].len(), 2, "outer + the big hole only");
    }

    #[test]
    fn opening_only_adds_material() {
        let out = rect(0, 0, 30_000, 30_000, true);
        let hole = rect(5_000, 5_000, 20_000, 20_000, false);
        let with_rule = cut_holes(
            std::slice::from_ref(&out),
            std::slice::from_ref(&hole),
            10,
            2_500,
        )
        .unwrap();
        let without = cut_holes(&[out], &[hole], 10, 0).unwrap();
        let area = |s: &[Shape]| crate::ops::total_area2(s);
        assert!(area(&with_rule.material) >= area(&without.material));
    }
}
