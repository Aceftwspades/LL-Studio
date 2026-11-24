//! Face trace over noded edges (PLAN §3.1a step 3): a half-edge structure,
//! outgoing edges sorted by exact angle at each vertex, and cycles traced
//! with the face on the left.
//!
//! Bounded faces come out with positive `area2` (the `ops::Shape` outer
//! convention); each connected component's outer boundary comes out
//! negative and becomes a hole of the smallest face of another component
//! that contains it (or bounds nothing, if no face does). Dangling edges add
//! nothing to any area.

use super::snap::Edge;
use crate::flatten::area2;
use crate::geom::Point;
use std::cmp::Ordering;

/// One bounded face: its outer cycle (area2 > 0) and hole cycles (area2 < 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// Outer boundary.
    pub outer: Vec<Point>,
    /// Islands inside the face.
    pub holes: Vec<Vec<Point>>,
}

impl Face {
    /// As an `ops::Shape` (outer first, then holes).
    pub fn shape(&self) -> Vec<Vec<Point>> {
        let mut s = vec![self.outer.clone()];
        s.extend(self.holes.iter().cloned());
        s
    }

    /// Twice the face's area (outer minus holes), exact.
    pub fn area2(&self) -> i64 {
        area2(&self.outer) + self.holes.iter().map(|h| area2(h)).sum::<i64>()
    }
}

/// Exact angular order of direction vectors, counter-clockwise from +x
/// (in the `area2` sense).
fn angle_cmp(a: (i64, i64), b: (i64, i64)) -> Ordering {
    let half = |v: (i64, i64)| u8::from(!(v.1 > 0 || (v.1 == 0 && v.0 > 0)));
    half(a).cmp(&half(b)).then_with(|| {
        let cross = i128::from(a.0) * i128::from(b.1) - i128::from(a.1) * i128::from(b.0);
        0.cmp(&cross)
    })
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Even–odd point-in-polygon (exact; `p` must not lie on the boundary).
fn inside(p: Point, poly: &[Point]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            // x of the edge at p.y, compared exactly: (p.x − a.x)(b.y − a.y) < (b.x − a.x)(p.y − a.y)
            let lhs = (i128::from(p.x) - i128::from(a.x)) * (i128::from(b.y) - i128::from(a.y));
            let rhs = (i128::from(b.x) - i128::from(a.x)) * (i128::from(p.y) - i128::from(a.y));
            if (b.y > a.y && lhs < rhs) || (b.y < a.y && lhs > rhs) {
                c = !c;
            }
        }
    }
    c
}

/// Traces the bounded faces of a noded, non-crossing edge set, sorted by
/// their outer cycle (deterministic).
pub fn faces(edges: &[Edge]) -> Vec<Face> {
    let mut verts: Vec<Point> = edges.iter().flat_map(|e| [e.a, e.b]).collect();
    verts.sort_unstable();
    verts.dedup();
    let vid = |p: Point| verts.binary_search(&p).unwrap_or(0);
    // Half-edge 2i: a → b, 2i + 1: b → a. Twin = h ^ 1.
    let n_he = edges.len() * 2;
    let origin = |h: usize| {
        let e = &edges[h / 2];
        if h.is_multiple_of(2) { e.a } else { e.b }
    };
    let target = |h: usize| origin(h ^ 1);
    let mut out_by_vertex: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    for h in 0..n_he {
        out_by_vertex[vid(origin(h))].push(h);
    }
    let dir = |h: usize| {
        let (o, t) = (origin(h), target(h));
        (
            i64::from(t.x) - i64::from(o.x),
            i64::from(t.y) - i64::from(o.y),
        )
    };
    let mut pos = vec![0usize; n_he];
    for list in &mut out_by_vertex {
        list.sort_by(|&a, &b| angle_cmp(dir(a), dir(b)).then(a.cmp(&b)));
        for (i, &h) in list.iter().enumerate() {
            pos[h] = i;
        }
    }
    // next(h): at h's target, the outgoing edge just before twin(h) in
    // counter-clockwise order (turn as far left as possible… seen from the
    // face on the left).
    let next = |h: usize| {
        let t = h ^ 1;
        let list = &out_by_vertex[vid(origin(t))];
        list[(pos[t] + list.len() - 1) % list.len()]
    };

    // Components (union–find over vertices).
    let mut parent: Vec<usize> = (0..verts.len()).collect();
    for e in edges {
        let (a, b) = (find(&mut parent, vid(e.a)), find(&mut parent, vid(e.b)));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }

    let mut seen = vec![false; n_he];
    let mut cycles: Vec<(Vec<Point>, usize)> = Vec::new();
    for start in 0..n_he {
        if seen[start] {
            continue;
        }
        let mut pts = Vec::new();
        let mut h = start;
        while !seen[h] {
            seen[h] = true;
            pts.push(origin(h));
            h = next(h);
        }
        let comp = find(&mut parent, vid(pts[0]));
        cycles.push((pts, comp));
    }

    let (pos_cycles, neg_cycles): (Vec<_>, Vec<_>) =
        cycles.into_iter().partition(|(c, _)| area2(c) > 0);
    let mut faces: Vec<Face> = pos_cycles
        .iter()
        .map(|(c, _)| Face {
            outer: c.clone(),
            holes: Vec::new(),
        })
        .collect();
    for (hole, comp) in neg_cycles {
        if area2(&hole) == 0 {
            continue; // a tree of dangling edges: encloses nothing
        }
        let probe = hole[0];
        let host = pos_cycles
            .iter()
            .enumerate()
            .filter(|(_, (c, k))| *k != comp && inside(probe, c))
            .min_by_key(|(i, (c, _))| (area2(c), *i))
            .map(|(i, _)| i);
        if let Some(i) = host {
            faces[i].holes.push(hole);
        }
    }
    for f in &mut faces {
        f.holes.sort();
    }
    faces.sort_by(|a, b| a.outer.cmp(&b.outer));
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::snap::{Path, node};

    fn poly(source: u32, pts: &[(i32, i32)], closed: bool) -> Path {
        Path {
            source,
            points: pts.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            closed,
        }
    }

    fn square(source: u32, x: i32, y: i32, s: i32) -> Path {
        poly(
            source,
            &[(x, y), (x + s, y), (x + s, y + s), (x, y + s)],
            true,
        )
    }

    #[test]
    fn a_square_is_one_face() {
        let f = faces(&node(&[square(1, 0, 0, 10_000)]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].area2(), 2 * 10_000 * 10_000);
    }

    #[test]
    fn a_square_with_both_diagonals_is_four_faces_tiling_it() {
        let f = faces(&node(&[
            square(1, 0, 0, 10_000),
            poly(2, &[(0, 0), (10_000, 10_000)], false),
            poly(3, &[(0, 10_000), (10_000, 0)], false),
        ]));
        assert_eq!(f.len(), 4);
        assert_eq!(f.iter().map(Face::area2).sum::<i64>(), 2 * 10_000 * 10_000);
    }

    #[test]
    fn a_grid_of_lines_makes_a_grid_of_faces() {
        let mut paths = vec![square(0, 0, 0, 30_000)];
        for k in 1..3 {
            paths.push(poly(
                k,
                &[(k as i32 * 10_000, 0), (k as i32 * 10_000, 30_000)],
                false,
            ));
            paths.push(poly(
                10 + k,
                &[(0, k as i32 * 10_000), (30_000, k as i32 * 10_000)],
                false,
            ));
        }
        let f = faces(&node(&paths));
        assert_eq!(f.len(), 9);
        assert!(f.iter().all(|x| x.area2() == 2 * 10_000 * 10_000));
    }

    #[test]
    fn an_island_becomes_a_hole_of_its_face() {
        let f = faces(&node(&[
            square(1, 0, 0, 30_000),
            square(2, 10_000, 10_000, 10_000),
        ]));
        assert_eq!(f.len(), 2);
        let ring = f.iter().find(|x| !x.holes.is_empty()).unwrap();
        assert_eq!(ring.holes.len(), 1);
        assert_eq!(ring.area2(), 2 * (30_000 * 30_000 - 10_000 * 10_000));
    }

    #[test]
    fn dangling_edges_add_no_faces() {
        let f = faces(&node(&[
            square(1, 0, 0, 10_000),
            poly(2, &[(5_000, 5_000), (5_000, 10_000)], false),
            poly(3, &[(20_000, 0), (30_000, 0)], false),
        ]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].area2(), 2 * 10_000 * 10_000);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

        /// Random segments inside a 30 mm square (plus circles): the faces
        /// tile the square exactly, whatever crosses whatever.
        #[test]
        fn faces_tile_the_bounding_square(
            segs in proptest::collection::vec(((1i32..29_999, 1i32..29_999), (1i32..29_999, 1i32..29_999)), 0..12),
        ) {
            let mut paths = vec![square(0, 0, 0, 30_000)];
            for (i, (a, b)) in segs.iter().enumerate() {
                paths.push(poly(u32::try_from(i + 1).unwrap(), &[*a, *b], false));
            }
            let edges = node(&paths);
            crate::arrange::snap::assert_planar(&edges);
            let f = faces(&edges);
            proptest::prop_assert_eq!(f.iter().map(Face::area2).sum::<i64>(), 2 * 30_000 * 30_000);
            proptest::prop_assert!(f.iter().all(|x| x.area2() > 0));
        }
    }
}
