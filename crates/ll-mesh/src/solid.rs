//! Slab stacks for printing (PLAN §9.2's 2.5D slab mesher, M4): a part as
//! `(shapes, z0, z1)` slabs, meshed into one closed, consistently wound
//! triangle mesh, watertight by construction.
//!
//! - **One arrangement:** every slab's outline is noded together
//!   ([`ll_core::arrange::snap`], 10 µm grid) and its faces traced, so
//!   every slab's outline is a union of the same edges and faces. Each face
//!   is in a slab or not, judged against that slab's own snapped edges
//!   (even–odd, from a point inside one of the face's triangles), so the
//!   judgement agrees with the edges exactly.
//! - **Columns:** a face's column is the union of the slabs it's in. A cap
//!   goes where the column starts (facing down) or stops (facing up); the
//!   horizontal faces are the differences of adjacent cross-sections.
//! - **Walls** stand on every edge where the face on one side is solid and
//!   the other isn't, over the heights where that holds, facing away from
//!   the solid side.
//! - **No T-junctions:** a wall's vertical sides are split at every height
//!   where anything round that vertex starts or stops, and caps and walls
//!   meet along the arrangement's own edges, so every edge of the mesh is
//!   shared by exactly two triangles, once each way (four where two solids
//!   touch along an edge only, the checkerboard case).
//!
//! Coordinates are µm, integer, right-handed (x, y, z), as given: a cut
//! file's y runs down, so flip it to print a part face up.

use ll_core::arrange::faces::{Face, faces};
use ll_core::arrange::snap::{Edge, Path, node};
use ll_core::geom::Point;
use ll_core::ops::Shape;
use std::collections::{BTreeMap, BTreeSet};

/// One slab: `shapes` (outer rings positive, holes negative) from `z0` up
/// to `z1`, µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlabSpec {
    /// The cross-section.
    pub shapes: Vec<Shape>,
    /// Bottom, µm.
    pub z0: i32,
    /// Top, µm (above `z0`).
    pub z1: i32,
}

/// A closed triangle mesh, µm: shared vertices, each triangle wound
/// counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Solid {
    /// Vertex positions, µm.
    pub vertices: Vec<[i32; 3]>,
    /// Triangles, three vertex indices each.
    pub triangles: Vec<[u32; 3]>,
}

impl Solid {
    /// Six times the enclosed volume, µm³ (exact; positive when the mesh
    /// faces outward).
    #[must_use]
    pub fn volume6(&self) -> i128 {
        self.triangles
            .iter()
            .map(|t| {
                let v = |i: u32| {
                    let p = self.vertices[i as usize];
                    [i128::from(p[0]), i128::from(p[1]), i128::from(p[2])]
                };
                let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum()
    }

    /// Whether every edge is used once each way (a closed, consistently
    /// wound, edge-manifold mesh) and no triangle is degenerate.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        let mut uses: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for t in &self.triangles {
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                return false;
            }
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *uses.entry((a, b)).or_insert(0) += 1;
            }
        }
        uses.iter()
            .all(|(&(a, b), &n)| n == 1 && uses.get(&(b, a)) == Some(&1))
    }

    /// Whether every edge is used as often one way as the other: closed
    /// and consistently wound, allowing two solids that touch along an
    /// edge (four triangles there, two each way). No degenerate triangles.
    #[must_use]
    pub fn is_watertight(&self) -> bool {
        let mut uses: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for t in &self.triangles {
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                return false;
            }
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *uses.entry((a, b)).or_insert(0) += 1;
            }
        }
        uses.iter()
            .all(|(&(a, b), &n)| uses.get(&(b, a)) == Some(&n))
    }

    /// The bounding box: (min, max) corners, µm.
    #[must_use]
    pub fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.vertices
            .iter()
            .fold(([i32::MAX; 3], [i32::MIN; 3]), |(lo, hi), p| {
                (
                    [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                    [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
                )
            })
    }
}

/// Why a stack couldn't be meshed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SolidError {
    /// A slab's top isn't above its bottom.
    #[error("slab {0} has no height")]
    Flat(usize),
    /// Nothing to mesh.
    #[error("the slabs hold no material")]
    Empty,
}

/// Builds the mesh, deduplicating vertices.
#[derive(Default)]
struct Builder {
    index: BTreeMap<[i32; 3], u32>,
    out: Solid,
}

impl Builder {
    fn vertex(&mut self, p: [i32; 3]) -> u32 {
        if let Some(&i) = self.index.get(&p) {
            return i;
        }
        let i = u32::try_from(self.out.vertices.len()).unwrap_or(u32::MAX);
        self.out.vertices.push(p);
        self.index.insert(p, i);
        i
    }

    /// A triangle, turned to face along `outward` (skipped if degenerate).
    fn triangle(&mut self, a: [i32; 3], b: [i32; 3], c: [i32; 3], outward: [i64; 3]) {
        let d = |p: [i32; 3], q: [i32; 3]| {
            [
                i64::from(q[0]) - i64::from(p[0]),
                i64::from(q[1]) - i64::from(p[1]),
                i64::from(q[2]) - i64::from(p[2]),
            ]
        };
        let (u, v) = (d(a, b), d(a, c));
        let n = [
            i128::from(u[1]) * i128::from(v[2]) - i128::from(u[2]) * i128::from(v[1]),
            i128::from(u[2]) * i128::from(v[0]) - i128::from(u[0]) * i128::from(v[2]),
            i128::from(u[0]) * i128::from(v[1]) - i128::from(u[1]) * i128::from(v[0]),
        ];
        let dot = n[0] * i128::from(outward[0])
            + n[1] * i128::from(outward[1])
            + n[2] * i128::from(outward[2]);
        if dot == 0 {
            return;
        }
        let (ia, ib, ic) = (self.vertex(a), self.vertex(b), self.vertex(c));
        self.out
            .triangles
            .push(if dot > 0 { [ia, ib, ic] } else { [ia, ic, ib] });
    }
}

type Tri = [[i32; 2]; 3];

/// Whether `p` lies strictly inside segment `a`–`b` (exact).
fn on_segment(p: [i32; 2], a: [i32; 2], b: [i32; 2]) -> bool {
    let (ax, ay, bx, by, px, py) = (
        i64::from(a[0]),
        i64::from(a[1]),
        i64::from(b[0]),
        i64::from(b[1]),
        i64::from(p[0]),
        i64::from(p[1]),
    );
    let cross =
        i128::from(bx - ax) * i128::from(py - ay) - i128::from(by - ay) * i128::from(px - ax);
    if cross != 0 || p == a || p == b {
        return false;
    }
    let dot = (px - ax) * (bx - ax) + (py - ay) * (by - ay);
    let len2 = (bx - ax) * (bx - ax) + (by - ay) * (by - ay);
    dot > 0 && dot < len2
}

/// `t` split at every point of `pts` on one of its edges (the triangulator
/// drops collinear boundary points; the walls keep them), so the caps meet
/// the walls edge to edge.
fn refine(t: Tri, pts: &[[i32; 2]], out: &mut Vec<Tri>) {
    for k in 0..3 {
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        if let Some(&m) = pts.iter().find(|&&p| on_segment(p, a, b)) {
            refine([a, m, c], pts, out);
            refine([m, b, c], pts, out);
            return;
        }
    }
    out.push(t);
}

/// A point strictly inside `face` (the centroid of its largest triangle),
/// and the face's triangles, split so every face vertex is a corner.
fn sample(face: &Face) -> Option<((f64, f64), Vec<Tri>)> {
    let m = crate::triangulate(&[face.shape()]);
    let at = |i: u32| m.vertices[i as usize];
    let best = m.indices.chunks_exact(3).max_by_key(|t| {
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        ((i64::from(b[0]) - i64::from(a[0])) * (i64::from(c[1]) - i64::from(a[1]))
            - (i64::from(b[1]) - i64::from(a[1])) * (i64::from(c[0]) - i64::from(a[0])))
        .abs()
    })?;
    let (a, b, c) = (at(best[0]), at(best[1]), at(best[2]));
    let p = (
        (f64::from(a[0]) + f64::from(b[0]) + f64::from(c[0])) / 3.0,
        (f64::from(a[1]) + f64::from(b[1]) + f64::from(c[1])) / 3.0,
    );
    let pts: Vec<[i32; 2]> = face.shape().iter().flatten().map(|q| [q.x, q.y]).collect();
    let mut tris = Vec::with_capacity(m.indices.len() / 3);
    for t in m.indices.chunks_exact(3) {
        refine([at(t[0]), at(t[1]), at(t[2])], &pts, &mut tris);
    }
    Some((p, tris))
}

/// Even–odd: `p` inside the edge soup `edges`.
fn inside(p: (f64, f64), edges: &[&Edge]) -> bool {
    let mut c = false;
    for e in edges {
        let (ay, by) = (f64::from(e.a.y), f64::from(e.b.y));
        if (ay > p.1) != (by > p.1) {
            let x = f64::from(e.a.x) + (p.1 - ay) / (by - ay) * f64::from(e.b.x - e.a.x);
            if p.0 < x {
                c = !c;
            }
        }
    }
    c
}

/// Meshes `slabs` (see the module notes).
///
/// # Errors
/// A slab with no height, or no material at all.
pub fn slab_stack(slabs: &[SlabSpec]) -> Result<Solid, SolidError> {
    for (i, s) in slabs.iter().enumerate() {
        if s.z1 <= s.z0 {
            return Err(SolidError::Flat(i));
        }
    }
    // One arrangement of every slab's rings; each ring's source id names
    // its slab.
    let mut paths = Vec::new();
    let mut slab_of: Vec<usize> = Vec::new();
    for (k, s) in slabs.iter().enumerate() {
        for ring in s.shapes.iter().flatten() {
            if ring.len() < 3 {
                continue;
            }
            paths.push(Path {
                source: u32::try_from(slab_of.len()).unwrap_or(u32::MAX),
                points: ring.clone(),
                closed: true,
            });
            slab_of.push(k);
        }
    }
    let edges = node(&paths);
    let fs = faces(&edges);
    let per_slab: Vec<Vec<&Edge>> = (0..slabs.len())
        .map(|k| {
            edges
                .iter()
                .filter(|e| e.sources.iter().any(|&s| slab_of[s as usize] == k))
                .collect()
        })
        .collect();
    // The heights, and each face's column: solid in each gap between them.
    let levels: Vec<i32> = slabs
        .iter()
        .flat_map(|s| [s.z0, s.z1])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let gaps = levels.len().saturating_sub(1);
    let mut column: Vec<Vec<bool>> = Vec::with_capacity(fs.len());
    let mut caps: Vec<Option<Vec<Tri>>> = Vec::with_capacity(fs.len());
    for f in &fs {
        let Some((p, m)) = sample(f) else {
            column.push(vec![false; gaps]);
            caps.push(None);
            continue;
        };
        let mut col = vec![false; gaps];
        for (k, s) in slabs.iter().enumerate() {
            if inside(p, &per_slab[k]) {
                for (g, c) in col.iter_mut().enumerate() {
                    if levels[g] >= s.z0 && levels[g + 1] <= s.z1 {
                        *c = true;
                    }
                }
            }
        }
        column.push(col);
        caps.push(Some(m));
    }
    if column.iter().all(|c| c.iter().all(|s| !s)) {
        return Err(SolidError::Empty);
    }
    // Which face lies left of each directed edge.
    let mut left: BTreeMap<(Point, Point), usize> = BTreeMap::new();
    for (i, f) in fs.iter().enumerate() {
        for ring in std::iter::once(&f.outer).chain(&f.holes) {
            for (k, &a) in ring.iter().enumerate() {
                left.insert((a, ring[(k + 1) % ring.len()]), i);
            }
        }
    }
    let solid = |f: Option<usize>, g: usize| f.is_some_and(|f| column[f][g]);
    // Every height round each vertex where a face there starts or stops.
    let mut round: BTreeMap<Point, BTreeSet<usize>> = BTreeMap::new();
    for e in &edges {
        for f in [left.get(&(e.a, e.b)), left.get(&(e.b, e.a))]
            .into_iter()
            .flatten()
        {
            round.entry(e.a).or_default().insert(*f);
            round.entry(e.b).or_default().insert(*f);
        }
    }
    let breaks: BTreeMap<Point, Vec<usize>> = round
        .into_iter()
        .map(|(v, near)| {
            let at: Vec<usize> = (1..gaps)
                .filter(|&g| near.iter().any(|&f| column[f][g - 1] != column[f][g]))
                .collect();
            (v, at)
        })
        .collect();
    let mut b = Builder::default();
    // Caps.
    for (f, m) in caps.iter().enumerate() {
        let Some(m) = m else {
            continue;
        };
        for lv in 0..levels.len() {
            let below = lv > 0 && column[f][lv - 1];
            let above = lv < gaps && column[f][lv];
            if below == above {
                continue;
            }
            let z = levels[lv];
            let up = if below { 1 } else { -1 };
            for t in m {
                let p = |q: [i32; 2]| [q[0], q[1], z];
                b.triangle(p(t[0]), p(t[1]), p(t[2]), [0, 0, up]);
            }
        }
    }
    // Walls.
    for e in &edges {
        let (l, r) = (
            left.get(&(e.a, e.b)).copied(),
            left.get(&(e.b, e.a)).copied(),
        );
        let mut g = 0;
        while g < gaps {
            let side = |g: usize| match (solid(l, g), solid(r, g)) {
                (true, false) => 1,
                (false, true) => -1,
                _ => 0,
            };
            let s = side(g);
            if s == 0 {
                g += 1;
                continue;
            }
            let start = g;
            while g < gaps && side(g) == s {
                g += 1;
            }
            // Heights up each side: the ends and every break between.
            let up = |v: Point| -> Vec<i32> {
                let mut zs = vec![levels[start]];
                zs.extend(
                    breaks
                        .get(&v)
                        .into_iter()
                        .flatten()
                        .filter(|&&k| k > start && k < g)
                        .map(|&k| levels[k]),
                );
                zs.push(levels[g]);
                zs
            };
            let (za, zb) = (up(e.a), up(e.b));
            // Outward: to the right of a→b when the left is solid.
            let (dx, dy) = (
                i64::from(e.b.x) - i64::from(e.a.x),
                i64::from(e.b.y) - i64::from(e.a.y),
            );
            let out = if s > 0 { [dy, -dx, 0] } else { [-dy, dx, 0] };
            let pa = |z: i32| [e.a.x, e.a.y, z];
            let pb = |z: i32| [e.b.x, e.b.y, z];
            // Zip the two sides together.
            let (mut i, mut j) = (0, 0);
            while i + 1 < za.len() || j + 1 < zb.len() {
                let step_a = j + 1 >= zb.len() || (i + 1 < za.len() && za[i + 1] <= zb[j + 1]);
                if step_a {
                    b.triangle(pa(za[i]), pa(za[i + 1]), pb(zb[j]), out);
                    i += 1;
                } else {
                    b.triangle(pa(za[i]), pb(zb[j + 1]), pb(zb[j]), out);
                    j += 1;
                }
            }
        }
    }
    Ok(b.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ]
    }

    fn slab(shapes: Vec<Shape>, z0: i32, z1: i32) -> SlabSpec {
        SlabSpec { shapes, z0, z1 }
    }

    #[test]
    fn a_box_is_closed_and_holds_its_volume() {
        let s = slab_stack(&[slab(vec![vec![rect(0, 0, 20_000, 10_000)]], 0, 3_000)]).unwrap();
        assert!(s.is_closed());
        assert_eq!(s.volume6(), 6 * 20_000 * 10_000 * 3_000);
        assert_eq!(s.triangles.len(), 12);
    }

    #[test]
    fn a_stepped_stack_with_holes_is_closed() {
        // A plate with a hole, a smaller ring on top offset so its outline
        // crosses the hole's, and a post standing in the hole: every kind
        // of step, crossing and island.
        let mut ring = rect(10_000, 10_000, 30_000, 30_000);
        ring.reverse();
        let plate = vec![rect(0, 0, 40_000, 40_000), ring];
        let mut inner = rect(20_000, 20_000, 32_000, 32_000);
        inner.reverse();
        let top = vec![rect(15_000, 15_000, 45_000, 45_000), inner];
        let post = vec![rect(14_000, 14_000, 18_000, 18_000)];
        let slabs = [
            slab(vec![plate], 0, 2_000),
            slab(vec![top], 2_000, 5_000),
            slab(vec![post], 0, 7_000),
        ];
        let s = slab_stack(&slabs).unwrap();
        assert!(s.is_closed(), "open edges");
        // The volume: each slab's area × height, less where they overlap
        // (the top over the plate is stacked, not overlapping).
        let plate_a: i128 = 40_000 * 40_000 - 20_000 * 20_000;
        let top_a: i128 = 30_000 * 30_000 - 12_000 * 12_000;
        let post_a: i128 = 4_000 * 4_000;
        // The post overlaps the top (15–18 in both) over 2–5 mm.
        let overlap: i128 = 3_000 * 3_000 * 3_000;
        let v = plate_a * 2_000 + top_a * 3_000 + post_a * 7_000 - overlap;
        assert_eq!(s.volume6(), 6 * v);
    }

    #[test]
    fn a_disc_with_collinear_points_and_a_through_hole_is_closed() {
        // Many-sided rings (collinear runs where the noding splits edges)
        // and a hole through two slabs that differ only outside it.
        let disc = |r: f64, n: u32, rev: bool| {
            let mut v: Vec<Point> = (0..n)
                .map(|k| {
                    let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
                    #[expect(clippy::cast_possible_truncation, reason = "test geometry")]
                    Point::new(
                        (r * libm::cos(a)).round() as i32,
                        (r * libm::sin(a)).round() as i32,
                    )
                })
                .collect();
            if rev {
                v.reverse();
            }
            v
        };
        let mut sq = rect(-50_000, -50_000, 50_000, 50_000);
        sq.insert(1, Point::new(0, -50_000));
        let slabs = [
            slab(vec![vec![sq, disc(10_000.0, 64, true)]], 0, 3_000),
            slab(
                vec![vec![disc(40_000.0, 128, false), disc(10_000.0, 64, true)]],
                3_000,
                6_000,
            ),
        ];
        let s = slab_stack(&slabs).unwrap();
        assert!(s.is_closed());
        assert!(s.volume6() > 0);
        let (lo, hi) = s.bounds();
        assert_eq!((lo[2], hi[2]), (0, 6_000));
    }

    mod random {
        use super::*;
        use ll_core::ops::{Bool, boolean, total_area2};
        use proptest::prelude::*;

        /// A piece: x, y, width, height (mm) and whether it's a triangle.
        type Piece = (i32, i32, i32, i32, bool);

        /// A slab: the union of a few rectangles and triangles on a 1 mm
        /// grid, from z0 for h mm.
        fn slab_strategy() -> impl Strategy<Value = (Vec<Piece>, i32, i32)> {
            (
                prop::collection::vec(
                    (0..30i32, 0..30i32, 1..15i32, 1..15i32, any::<bool>()),
                    1..4,
                ),
                0..4i32,
                1..4i32,
            )
        }

        fn shapes(parts: &[(i32, i32, i32, i32, bool)]) -> Vec<Shape> {
            let pieces: Vec<Shape> = parts
                .iter()
                .map(|&(x, y, w, h, tri)| {
                    let (x0, y0, x1, y1) = (x * 1_000, y * 1_000, (x + w) * 1_000, (y + h) * 1_000);
                    if tri {
                        vec![vec![
                            Point::new(x0, y0),
                            Point::new(x1, y0),
                            Point::new(x0, y1),
                        ]]
                    } else {
                        vec![rect(x0, y0, x1, y1)]
                    }
                })
                .collect();
            boolean(&pieces, &[], Bool::Union).unwrap()
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]
            #[test]
            fn random_stacks_are_closed_and_hold_their_volume(
                specs in prop::collection::vec(slab_strategy(), 1..4)
            ) {
                let slabs: Vec<SlabSpec> = specs
                    .iter()
                    .map(|(parts, z0, h)| slab(shapes(parts), z0 * 1_000, (z0 + h) * 1_000))
                    .collect();
                let s = slab_stack(&slabs).unwrap();
                // Pieces that touch at a corner meet along a vertical edge
                // there, four triangles round it: watertight, not 2-manifold.
                prop_assert!(s.is_watertight());
                // The volume: in each gap between heights, the union of the
                // slabs there.
                let mut levels: Vec<i32> = slabs.iter().flat_map(|s| [s.z0, s.z1]).collect();
                levels.sort_unstable();
                levels.dedup();
                let mut want: f64 = 0.0;
                // Each boundary point is moved at most half a grid
                // diagonal by the snap, so the area of a cross-section can
                // change by at most its perimeter times that.
                let mut slack: f64 = 1.0;
                for w in levels.windows(2) {
                    let here: Vec<Shape> = slabs
                        .iter()
                        .filter(|s| s.z0 <= w[0] && s.z1 >= w[1])
                        .flat_map(|s| s.shapes.clone())
                        .collect();
                    let union = boolean(&here, &[], Bool::Union).unwrap();
                    let a = total_area2(&union) as f64 / 2.0;
                    let perimeter: f64 = union
                        .iter()
                        .flatten()
                        .flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)))
                        .map(|(p, q)| libm::hypot(f64::from(q.x - p.x), f64::from(q.y - p.y)))
                        .sum();
                    want += a * f64::from(w[1] - w[0]);
                    slack += perimeter * 7.1 * f64::from(w[1] - w[0]);
                }
                let got = s.volume6() as f64 / 6.0;
                // Exact for rectangles; where triangles' diagonals cross,
                // the crossing is snapped to the 10 µm grid. A shallow
                // crossing moves 5 µm across a long edge, 0.3% of a small
                // shape, so the bound is the snap's, not a fraction.
                prop_assert!((got - want).abs() <= slack, "{got} vs {want} (slack {slack})");
            }
        }
    }

    #[test]
    fn errors_say_what_is_wrong() {
        assert_eq!(
            slab_stack(&[slab(vec![vec![rect(0, 0, 10, 10)]], 5, 5)]),
            Err(SolidError::Flat(0))
        );
        assert_eq!(slab_stack(&[]), Err(SolidError::Empty));
    }
}
