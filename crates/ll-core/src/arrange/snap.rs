//! Noding by vertex clustering and **iterated snap rounding** (PLAN §3.1a).
//!
//! Input: polylines (flattened curves) with a source id each. Output: a set
//! of edges between snap-grid points that **never cross**: edges meet only
//! at shared endpoints. Each edge remembers which sources it came from
//! (provenance, for arc refitting later).
//!
//! 1. **Clustering:** vertices closer than `CLUSTER_DIAMETER / 2` to an
//!    earlier vertex (in sorted order) join its cluster (greedy,
//!    non-transitive, cluster diameter ≤ 20 µm). Collapsed segments vanish.
//! 2. **Hot pixels:** the grid cell of every vertex and of every proper
//!    crossing. Cells are `GRID` µm squares centred on multiples of `GRID`.
//! 3. **Iterated snap rounding:** every segment becomes the chain of centres
//!    of the hot pixels it passes through, in order; each new fragment that
//!    passes through further hot pixels is rerouted through them, until
//!    nothing changes. Rounding runs last, so no crossing is introduced
//!    after it.
//!
//! All predicates are exact integer arithmetic (i128); candidates come from
//! a sorted bucket grid, so the result is deterministic on every platform.

use crate::geom::Point;
use std::collections::BTreeSet;

/// Snap grid pitch, µm (one hot pixel).
pub const GRID: i32 = 10;
/// Largest cluster diameter, µm.
pub const CLUSTER_DIAMETER: i32 = 20;
/// Bucket size for candidate searches, µm.
const BUCKET: i32 = 2_000;

/// A polyline to node, with its source curve id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    /// Source curve id (provenance).
    pub source: u32,
    /// Vertices, µm.
    pub points: Vec<Point>,
    /// Closed (the last point joins the first).
    pub closed: bool,
}

/// One noded edge between two grid points (`a < b`), with its sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Lower endpoint.
    pub a: Point,
    /// Upper endpoint.
    pub b: Point,
    /// Source ids, sorted and unique.
    pub sources: Vec<u32>,
}

type Pixel = (i32, i32);

fn floor_div(a: i128, b: i128) -> i128 {
    let q = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

fn pixel_of(p: Point) -> Pixel {
    let g = i128::from(GRID);
    let h = g / 2;
    let k = |v: i32| i32::try_from(floor_div(i128::from(v) + h, g)).unwrap_or(0);
    (k(p.x), k(p.y))
}

fn centre(px: Pixel) -> Point {
    Point::new(px.0.saturating_mul(GRID), px.1.saturating_mul(GRID))
}

fn orient(a: Point, b: Point, c: Point) -> i128 {
    let (ax, ay) = (i128::from(a.x), i128::from(a.y));
    (i128::from(b.x) - ax) * (i128::from(c.y) - ay)
        - (i128::from(b.y) - ay) * (i128::from(c.x) - ax)
}

/// The pixel of the proper crossing of `ab` and `cd`, if they cross properly
/// (each strictly separates the other's endpoints).
fn crossing_pixel(a: Point, b: Point, c: Point, d: Point) -> Option<Pixel> {
    let (o1, o2) = (orient(a, b, c), orient(a, b, d));
    let (o3, o4) = (orient(c, d, a), orient(c, d, b));
    if !(o1.signum() * o2.signum() < 0 && o3.signum() * o4.signum() < 0) {
        return None;
    }
    // P = a + t (b − a), t = o3 / (o3 − o4) = num / den.
    let (mut num, mut den) = (o3, o3 - o4);
    if den < 0 {
        num = -num;
        den = -den;
    }
    let g = i128::from(GRID);
    let h = g / 2;
    let coord = |a: i32, b: i32| {
        // x = (a·den + (b − a)·num) / den; pixel = floor((x + h) / g).
        let xn = i128::from(a) * den + (i128::from(b) - i128::from(a)) * num;
        i32::try_from(floor_div(xn + h * den, g * den)).unwrap_or(0)
    };
    Some((coord(a.x, b.x), coord(a.y, b.y)))
}

/// Does segment `ab` meet pixel `px`? Pixels are half-open squares,
/// `[c − h, c + h)` on each axis, as [`pixel_of`] assigns points, so a point
/// on the line between two pixels belongs to exactly one of them. (With
/// closed squares a segment lying along that line met both rows, and the
/// order it took them in depended on its direction, so the same segment
/// walked both ways zigzagged into crossing edges.)
fn hits(a: Point, b: Point, px: Pixel) -> bool {
    let c = centre(px);
    let h = GRID / 2;
    let (x0, x1, y0, y1) = (
        i128::from(c.x - h),
        i128::from(c.x + h),
        i128::from(c.y - h),
        i128::from(c.y + h),
    );
    let (ax, ay) = (i128::from(a.x), i128::from(a.y));
    let (dx, dy) = (i128::from(b.x) - ax, i128::from(b.y) - ay);
    // The points a + t·d, t in [0, 1], with lo ≤ x < hi and lo ≤ y < hi.
    // Each bound gives t a bound, t = num / den with den > 0; track the
    // greatest lower and least upper bound, each closed or open.
    #[derive(Clone, Copy)]
    struct Bound {
        num: i128,
        den: i128,
        open: bool,
    }
    let less = |p: Bound, q: Bound| p.num * q.den < q.num * p.den;
    let mut lo = Bound {
        num: 0,
        den: 1,
        open: false,
    };
    let mut hi = Bound {
        num: 1,
        den: 1,
        open: false,
    };
    for (start, d, min, max) in [(ax, dx, x0, x1), (ay, dy, y0, y1)] {
        if d == 0 {
            if start < min || start >= max {
                return false;
            }
            continue;
        }
        // start + t·d ≥ min (closed) and start + t·d < max (open).
        let (t_min, t_max) = if d > 0 {
            (
                Bound {
                    num: min - start,
                    den: d,
                    open: false,
                },
                Bound {
                    num: max - start,
                    den: d,
                    open: true,
                },
            )
        } else {
            (
                Bound {
                    num: start - max,
                    den: -d,
                    open: true,
                },
                Bound {
                    num: start - min,
                    den: -d,
                    open: false,
                },
            )
        };
        // d > 0: t ≥ t_min, t < t_max; d < 0: t > t_min (from max), t ≤ t_max.
        if less(lo, t_min) || (!less(t_min, lo) && t_min.open) {
            lo = t_min;
        }
        if less(t_max, hi) || (!less(hi, t_max) && t_max.open) {
            hi = t_max;
        }
    }
    less(lo, hi) || (!less(hi, lo) && !lo.open && !hi.open)
}

/// A static spatial index: items registered in every bucket their box
/// touches, stored sorted for binary-search lookup (deterministic, no hashing).
struct Buckets {
    entries: Vec<(Pixel, u32)>,
}

fn bucket(v: i32) -> i32 {
    i32::try_from(floor_div(i128::from(v), i128::from(BUCKET))).unwrap_or(0)
}

/// The buckets a segment passes through (padded by `pad` µm), not its whole
/// bounding box: a long diagonal touches O(length) buckets, not O(length²).
fn segment_cells(a: Point, b: Point, pad: i32) -> Vec<Pixel> {
    let (dx, dy) = (
        i64::from(b.x) - i64::from(a.x),
        i64::from(b.y) - i64::from(a.y),
    );
    let n = dx.abs().max(dy.abs()) / i64::from(BUCKET / 2) + 1;
    let at = |k: i64| {
        let f = |o: i32, d: i64| i32::try_from(i64::from(o) + d * k / n).unwrap_or(o);
        Point::new(f(a.x, dx), f(a.y, dy))
    };
    let mut cells = Vec::new();
    for k in 0..n {
        let (lo, hi) = bbox(at(k), at(k + 1));
        for bx in bucket(lo.x - pad)..=bucket(hi.x + pad) {
            for by in bucket(lo.y - pad)..=bucket(hi.y + pad) {
                cells.push((bx, by));
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

impl Buckets {
    /// Items registered in explicit cells.
    fn from_cells(items: impl Iterator<Item = (u32, Vec<Pixel>)>) -> Self {
        let mut entries: Vec<(Pixel, u32)> = items
            .flat_map(|(id, cells)| cells.into_iter().map(move |c| (c, id)))
            .collect();
        entries.sort_unstable();
        entries.dedup();
        Self { entries }
    }

    /// Ids registered in any of `cells` (sorted, unique).
    fn query_cells(&self, cells: &[Pixel]) -> Vec<u32> {
        let mut out = Vec::new();
        for &cell in cells {
            let start = self.entries.partition_point(|e| e.0 < cell);
            out.extend(
                self.entries[start..]
                    .iter()
                    .take_while(|e| e.0 == cell)
                    .map(|e| e.1),
            );
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn new(boxes: impl Iterator<Item = (u32, Point, Point)>) -> Self {
        let mut entries = Vec::new();
        for (id, lo, hi) in boxes {
            for bx in bucket(lo.x)..=bucket(hi.x) {
                for by in bucket(lo.y)..=bucket(hi.y) {
                    entries.push(((bx, by), id));
                }
            }
        }
        entries.sort_unstable();
        entries.dedup();
        Self { entries }
    }

    /// Ids whose buckets meet the box (sorted, unique).
    fn query(&self, lo: Point, hi: Point) -> Vec<u32> {
        let mut out = Vec::new();
        for bx in bucket(lo.x)..=bucket(hi.x) {
            for by in bucket(lo.y)..=bucket(hi.y) {
                let start = self.entries.partition_point(|e| e.0 < (bx, by));
                out.extend(
                    self.entries[start..]
                        .iter()
                        .take_while(|e| e.0 == (bx, by))
                        .map(|e| e.1),
                );
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn bbox(a: Point, b: Point) -> (Point, Point) {
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x), a.y.max(b.y)),
    )
}

fn usize_of(i: u32) -> usize {
    usize::try_from(i).unwrap_or(usize::MAX)
}

/// Clusters vertices (greedy, non-transitive, diameter ≤ 20 µm) and returns
/// the segments between distinct cluster representatives.
fn clustered_segments(paths: &[Path]) -> Vec<(Point, Point, u32)> {
    let mut pts: Vec<Point> = paths
        .iter()
        .flat_map(|p| p.points.iter().copied())
        .collect();
    pts.sort_unstable();
    pts.dedup();
    let r = i64::from(CLUSTER_DIAMETER / 2);
    let idx = Buckets::new(
        pts.iter()
            .enumerate()
            .map(|(i, &p)| (u32::try_from(i).unwrap_or(u32::MAX), p, p)),
    );
    let mut rep: Vec<Option<Point>> = vec![None; pts.len()];
    for i in 0..pts.len() {
        if rep[i].is_some() {
            continue;
        }
        let p = pts[i];
        rep[i] = Some(p);
        let rr = i32::try_from(r).unwrap_or(0);
        let lo = Point::new(p.x - rr, p.y - rr);
        let hi = Point::new(p.x + rr, p.y + rr);
        for j in idx.query(lo, hi) {
            let j = usize_of(j);
            if rep[j].is_none() && pts[j].dist2(p) <= r * r {
                rep[j] = Some(p);
            }
        }
    }
    let lookup =
        |q: Point| -> Point { pts.binary_search(&q).ok().and_then(|i| rep[i]).unwrap_or(q) };
    let mut segs = Vec::new();
    for path in paths {
        let n = path.points.len();
        let count = if path.closed { n } else { n.saturating_sub(1) };
        for i in 0..count {
            let (a, b) = (lookup(path.points[i]), lookup(path.points[(i + 1) % n]));
            if a != b {
                segs.push((a, b, path.source));
            }
        }
    }
    segs
}

/// Nodes `paths`: clustering, hot pixels, iterated snap rounding. Returns
/// the unique edges, sorted.
pub fn node(paths: &[Path]) -> Vec<Edge> {
    let segs = clustered_segments(paths);

    // Hot pixels: every endpoint and every proper crossing.
    let mut hot: BTreeSet<Pixel> = BTreeSet::new();
    for &(a, b, _) in &segs {
        hot.insert(pixel_of(a));
        hot.insert(pixel_of(b));
    }
    let seg_cells: Vec<Vec<Pixel>> = segs
        .iter()
        .map(|&(a, b, _)| segment_cells(a, b, 1))
        .collect();
    let seg_index = Buckets::from_cells(
        seg_cells
            .iter()
            .enumerate()
            .map(|(i, c)| (u32::try_from(i).unwrap_or(u32::MAX), c.clone())),
    );
    for (i, &(a, b, _)) in segs.iter().enumerate() {
        for j in seg_index.query_cells(&seg_cells[i]) {
            let j = usize_of(j);
            if j <= i {
                continue;
            }
            let (c, d, _) = segs[j];
            if let Some(px) = crossing_pixel(a, b, c, d) {
                hot.insert(px);
            }
        }
    }
    let hot: Vec<Pixel> = hot.into_iter().collect();
    let h = GRID / 2;
    let hot_index = Buckets::new(hot.iter().enumerate().map(|(i, &px)| {
        let c = centre(px);
        (
            u32::try_from(i).unwrap_or(u32::MAX),
            Point::new(c.x - h, c.y - h),
            Point::new(c.x + h, c.y + h),
        )
    }));
    let pixels_on = |a: Point, b: Point| -> Vec<Pixel> {
        let cells = segment_cells(a, b, h + 1);
        let (dx, dy) = (
            i128::from(b.x) - i128::from(a.x),
            i128::from(b.y) - i128::from(a.y),
        );
        let mut found: Vec<(i128, Pixel)> = hot_index
            .query_cells(&cells)
            .into_iter()
            .map(|k| hot[usize_of(k)])
            .filter(|&px| hits(a, b, px))
            .map(|px| {
                let c = centre(px);
                let t = (i128::from(c.x) - i128::from(a.x)) * dx
                    + (i128::from(c.y) - i128::from(a.y)) * dy;
                (t, px)
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, px)| px).collect()
    };

    let mut edges: Vec<(Point, Point, u32)> = Vec::new();
    for &(a, b, source) in &segs {
        let mut chain: Vec<Pixel> = pixels_on(a, b);
        chain.dedup();
        // Iterate: reroute each fragment through hot pixels it passes.
        loop {
            let mut next: Vec<Pixel> = Vec::with_capacity(chain.len());
            let mut changed = false;
            for w in chain.windows(2) {
                let (p, q) = (w[0], w[1]);
                if next.last() != Some(&p) {
                    next.push(p);
                }
                for px in pixels_on(centre(p), centre(q)) {
                    if px != p && px != q && !next.contains(&px) {
                        next.push(px);
                        changed = true;
                    }
                }
            }
            if let Some(&last) = chain.last()
                && next.last() != Some(&last)
            {
                next.push(last);
            }
            chain = next;
            if !changed {
                break;
            }
        }
        for w in chain.windows(2) {
            let (p, q) = (centre(w[0]), centre(w[1]));
            if p != q {
                edges.push((p.min(q), p.max(q), source));
            }
        }
    }
    edges.sort_unstable();
    let mut out: Vec<Edge> = Vec::new();
    for (a, b, s) in edges {
        match out.last_mut() {
            Some(e) if e.a == a && e.b == b => {
                if e.sources.last() != Some(&s) {
                    e.sources.push(s);
                }
            }
            _ => out.push(Edge {
                a,
                b,
                sources: vec![s],
            }),
        }
    }
    for e in &mut out {
        e.sources.sort_unstable();
        e.sources.dedup();
    }
    out
}

/// Do two edges cross anywhere except at a shared endpoint? (For tests and
/// the arrangement fuzz target.)
pub fn edges_cross(e: &Edge, f: &Edge) -> bool {
    let (a, b, c, d) = (e.a, e.b, f.a, f.b);
    let (o1, o2, o3, o4) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    if o1.signum() * o2.signum() < 0 && o3.signum() * o4.signum() < 0 {
        return true;
    }
    // Touching or overlapping without a shared endpoint.
    let on = |p: Point, q: Point, r: Point| {
        orient(p, q, r) == 0
            && r.x >= p.x.min(q.x)
            && r.x <= p.x.max(q.x)
            && r.y >= p.y.min(q.y)
            && r.y <= p.y.max(q.y)
    };
    let shared = |p: Point| p == a || p == b;
    (on(a, b, c) && !shared(c))
        || (on(a, b, d) && !shared(d))
        || (on(c, d, a) && !(a == c || a == d))
        || (on(c, d, b) && !(b == c || b == d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(source: u32, a: (i32, i32), b: (i32, i32)) -> Path {
        Path {
            source,
            points: vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
            closed: false,
        }
    }

    pub(crate) fn assert_planar(edges: &[Edge]) {
        for (i, e) in edges.iter().enumerate() {
            assert!(
                e.a.x % GRID == 0 && e.a.y % GRID == 0 && e.b.x % GRID == 0 && e.b.y % GRID == 0
            );
            for f in &edges[i + 1..] {
                assert!(!edges_cross(e, f), "{e:?} crosses {f:?}");
            }
        }
    }

    #[test]
    fn a_cross_is_split_at_its_centre() {
        let e = node(&[
            line(1, (0, 0), (10_000, 10_000)),
            line(2, (0, 10_000), (10_000, 0)),
        ]);
        assert_planar(&e);
        assert_eq!(e.len(), 4);
        assert!(
            e.iter()
                .all(|x| x.a == Point::new(5_000, 5_000) || x.b == Point::new(5_000, 5_000))
        );
    }

    #[test]
    fn a_twelve_way_vertex_stays_one_vertex() {
        // Six lines through (5 mm, 5 mm) at 30° steps, endpoints rounded.
        let mut paths = Vec::new();
        for k in 0..6 {
            let a = f64::from(k) * core::f64::consts::PI / 6.0;
            let (c, s) = (libm::cos(a) * 4_000.0, libm::sin(a) * 4_000.0);
            #[expect(clippy::cast_possible_truncation, reason = "test geometry")]
            let (dx, dy) = (c.round() as i32, s.round() as i32);
            paths.push(line(k, (5_000 - dx, 5_000 - dy), (5_000 + dx, 5_000 + dy)));
        }
        let e = node(&paths);
        assert_planar(&e);
        let centre_degree = e
            .iter()
            .filter(|x| x.a == Point::new(5_000, 5_000) || x.b == Point::new(5_000, 5_000))
            .count();
        assert_eq!(centre_degree, 12);
    }

    #[test]
    fn overlapping_collinear_segments_merge() {
        let e = node(&[
            line(1, (0, 0), (10_000, 0)),
            line(2, (5_000, 0), (15_000, 0)),
        ]);
        assert_planar(&e);
        assert_eq!(e.len(), 3, "{e:?}");
        let shared: Vec<_> = e.iter().filter(|x| x.sources == vec![1, 2]).collect();
        assert_eq!(shared.len(), 1);
        assert_eq!(
            (shared[0].a, shared[0].b),
            (Point::new(5_000, 0), Point::new(10_000, 0))
        );
    }

    #[test]
    fn near_duplicate_vertices_cluster() {
        let e = node(&[
            line(1, (0, 0), (10_000, 0)),
            line(2, (10_007, 3), (10_000, 10_000)),
        ]);
        assert_planar(&e);
        let ends: BTreeSet<Point> = e.iter().flat_map(|x| [x.a, x.b]).collect();
        assert_eq!(
            ends.len(),
            3,
            "the near-duplicate corner is one vertex: {ends:?}"
        );
    }

    #[test]
    fn a_segment_along_a_pixel_edge_takes_one_row_either_way() {
        // Found by the arrange fuzz target: clustering moves endpoints onto
        // y = 65525, the line between two rows of pixels. Paths 0 and 2 are
        // then one segment, walked both ways; with closed pixels it met
        // both rows, and each direction zigzagged across them differently,
        // so the two walks crossed.
        let paths = [
            line(0, (65_282, 65_532), (65_345, 65_531)),
            line(1, (65_283, 65_516), (65_323, 65_533)),
            line(2, (65_343, 65_525), (65_277, 65_534)),
            line(3, (65_275, 65_525), (65_349, 65_515)),
        ];
        assert_planar(&node(&paths));
        // A pixel holds its lower and left edges, not its upper and right.
        assert!(hits(Point::new(0, 5), Point::new(20, 5), (1, 1)));
        assert!(!hits(Point::new(0, 5), Point::new(20, 5), (1, 0)));
        assert!(hits(Point::new(5, -20), Point::new(5, 20), (1, 0)));
        assert!(!hits(Point::new(5, -20), Point::new(5, 20), (0, 0)));
        // A segment ending on a pixel's upper edge doesn't meet it; one
        // through its lower-left corner does.
        assert!(!hits(Point::new(10, 30), Point::new(10, 15), (1, 1)));
        assert!(hits(Point::new(0, 0), Point::new(10, 10), (1, 1)));
        assert!(!hits(Point::new(20, 0), Point::new(30, -10), (1, 1)));
    }

    #[test]
    fn near_tangent_crossings_stay_planar() {
        // Two long, almost parallel segments crossing at a shallow angle.
        let e = node(&[
            line(1, (0, 0), (100_000, 13)),
            line(2, (0, 9), (100_000, 2)),
            line(3, (0, 4), (100_000, 6)),
        ]);
        assert_planar(&e);
    }
}

#[cfg(test)]
pub(crate) use tests::assert_planar;

#[cfg(test)]
mod props {
    use super::*;
    use crate::flatten::flatten;
    use crate::geom::{Contour, Seg};
    use proptest::prelude::*;

    fn circle(cx: i32, cy: i32, r: i32) -> Vec<Point> {
        let arc = |to| Seg::Arc {
            to,
            radius: r,
            large: false,
            clockwise: true,
        };
        let c = Contour {
            start: Point::new(cx + r, cy),
            segs: vec![arc(Point::new(cx - r, cy)), arc(Point::new(cx + r, cy))],
            closed: true,
        };
        flatten(&c, 5)
    }

    /// Distance from p to segment ab, as f64 (test oracle only).
    fn dist(p: Point, a: Point, b: Point) -> f64 {
        let (px, py, ax, ay, bx, by) = (
            f64::from(p.x),
            f64::from(p.y),
            f64::from(a.x),
            f64::from(a.y),
            f64::from(b.x),
            f64::from(b.y),
        );
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = dx * dx + dy * dy;
        let t = if l2 == 0.0 {
            0.0
        } else {
            (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0)
        };
        let (qx, qy) = (ax + t * dx, ay + t * dy);
        ((px - qx) * (px - qx) + (py - qy) * (py - qy)).sqrt()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Random segments: the output never crosses itself, and every output
        /// vertex lies within a pixel diagonal plus the cluster radius of its sources.
        #[test]
        fn random_segments_node_cleanly(
            segs in proptest::collection::vec(((0i32..20_000, 0i32..20_000), (0i32..20_000, 0i32..20_000)), 1..14)
        ) {
            let paths: Vec<Path> = segs
                .iter()
                .enumerate()
                .map(|(i, (a, b))| Path {
                    source: u32::try_from(i).unwrap(),
                    points: vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
                    closed: false,
                })
                .collect();
            let edges = node(&paths);
            assert_planar(&edges);
            let slack = f64::from(GRID) * core::f64::consts::SQRT_2 + f64::from(CLUSTER_DIAMETER);
            for e in &edges {
                for &s in &e.sources {
                    let p = &paths[usize::try_from(s).unwrap()].points;
                    for v in [e.a, e.b] {
                        prop_assert!(dist(v, p[0], p[1]) <= slack, "{v:?} is far from source {s}");
                    }
                }
            }
        }

        /// Tangent and overlapping circles (the Flower of Life degenerate cases).
        #[test]
        fn circles_node_cleanly(
            r in 2_000i32..8_000,
            gap in -50i32..50,
            third in proptest::bool::ANY,
        ) {
            let mut paths = vec![
                Path { source: 1, points: circle(20_000, 20_000, r), closed: true },
                // Tangent (gap 0), nearly tangent, or slightly overlapping.
                Path { source: 2, points: circle(20_000 + 2 * r + gap, 20_000, r), closed: true },
            ];
            if third {
                // A third circle through both centres (a Flower of Life petal).
                paths.push(Path { source: 3, points: circle(20_000 + r, 20_000, r), closed: true });
            }
            assert_planar(&node(&paths));
        }
    }
}
