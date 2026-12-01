//! LL Studio meshing: triangulation, extrusion and slab meshes as plain vertex/index data (pure, wgpu-free).
//!
//! See `docs/ARCHITECTURE.md` §1 for this crate's responsibilities. M1: the
//! canvas mesh (S14 Mesh2D), integer triangulation of material shapes with
//! i_triangle. M2c: [`extrude`], a layer as a watertight slab for the 3D
//! preview (PLAN §9.1). Slab meshes for printing arrive in M4.

use i_triangle::i_overlay::i_float::int::point::IntPoint;
use i_triangle::int::triangulatable::IntTriangulatable;
use ll_core::ops::Shape;

/// A triangle mesh in µm: vertices and counter-clockwise (y-up) triangles,
/// three indices each. Plain data for `ll-render`'s vertex buffers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mesh2D {
    /// Vertex positions, µm.
    pub vertices: Vec<[i32; 2]>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
}

impl Mesh2D {
    /// Number of triangles.
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// Bytes owned (for the cache's byte budget).
    pub fn bytes(&self) -> u64 {
        u64::try_from(self.vertices.len() * 8 + self.indices.len() * 4).unwrap_or(u64::MAX)
    }

    /// Twice the total triangle area, exact (each triangle's signed cross product).
    pub fn area2(&self) -> i64 {
        self.indices
            .chunks_exact(3)
            .map(|t| {
                let p = |i: u32| {
                    let v = self.vertices[usize::try_from(i).unwrap_or(0)];
                    (i64::from(v[0]), i64::from(v[1]))
                };
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
            })
            .sum()
    }
}

/// Triangulates material shapes (outer contour positive, holes negative, as
/// `ll_core::ops` produces them). Shapes are meshed one by one and joined.
pub fn triangulate(shapes: &[Shape]) -> Mesh2D {
    let mut mesh = Mesh2D::default();
    for shape in shapes {
        let int: Vec<Vec<IntPoint<i32>>> = shape
            .iter()
            .map(|c| c.iter().map(|p| IntPoint::new(p.x, p.y)).collect())
            .collect();
        let raw = int.triangulate();
        let base = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
        mesh.vertices
            .extend(raw.points().iter().map(|p| [p.x, p.y]));
        mesh.indices.extend(
            raw.triangle_indices::<u32>()
                .into_iter()
                .map(|i| base.saturating_add(i)),
        );
    }
    mesh
}

/// One vertex of a slab: position and normal in mm, and where it is down a
/// wall (0 at the top face, 1 at the bottom; 0 on the faces).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// Position, mm: x right, y up, z towards the viewer.
    pub p: [f32; 3],
    /// Unit normal, outward.
    pub n: [f32; 3],
    /// Down the wall: 0 at the top edge, 1 at the bottom; 0 on the caps.
    pub wall: f32,
}

/// A layer as a watertight slab (PLAN §9.1): its top cap, its bottom cap
/// and its side walls.
///
/// - **Caps share one index list:** `cap` indexes the top cap's vertices
///   (`vertices[..cap_n]`); the bottom cap is the same list over the next
///   `cap_n` vertices, wound the other way (draw it with the opposite front
///   face, or use [`Slab::indices`]).
/// - **Walls** are a quad per boundary edge, flat-shaded, outward-facing.
/// - **Winding:** every face is counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slab {
    /// Top cap, bottom cap, then the walls' vertices.
    pub vertices: Vec<Vertex>,
    /// The caps' triangles (the top's; the bottom's with `cap_n` added).
    pub cap: Vec<u32>,
    /// Vertices per cap.
    pub cap_n: u32,
    /// The walls' triangles.
    pub walls: Vec<u32>,
}

impl Slab {
    /// Every triangle as one counter-clockwise list: the top cap, the
    /// bottom cap (offset and reversed), the walls.
    #[must_use]
    pub fn indices(&self) -> Vec<u32> {
        let mut out = self.cap.clone();
        out.extend(
            self.cap
                .chunks_exact(3)
                .flat_map(|t| [t[0] + self.cap_n, t[2] + self.cap_n, t[1] + self.cap_n]),
        );
        out.extend_from_slice(&self.walls);
        out
    }

    /// Triangles in all.
    #[must_use]
    pub fn triangles(&self) -> usize {
        self.cap.len() * 2 / 3 + self.walls.len() / 3
    }
}

/// `m` (µm, y down as in the cut files) extruded into a slab from
/// `z_bottom` to `z_bottom + thickness` (mm), y flipped so it points up.
#[must_use]
pub fn extrude(m: &Mesh2D, z_bottom: f32, thickness: f32) -> Slab {
    #[expect(clippy::cast_precision_loss, reason = "µm to mm, well within f32")]
    let mm = |q: [i32; 2]| [q[0] as f32 / 1_000.0, -(q[1] as f32) / 1_000.0];
    let z_top = z_bottom + thickness;
    let n = u32::try_from(m.vertices.len()).unwrap_or(u32::MAX);
    let mut vertices = Vec::with_capacity(m.vertices.len() * 2);
    for (z, nz) in [(z_top, 1.0), (z_bottom, -1.0)] {
        vertices.extend(m.vertices.iter().map(|&q| {
            let p = mm(q);
            Vertex {
                p: [p[0], p[1], z],
                n: [0.0, 0.0, nz],
                wall: 0.0,
            }
        }));
    }
    // The top's triangles counter-clockwise seen from +z (y is flipped, so
    // each is checked).
    let mut cap = Vec::with_capacity(m.indices.len());
    for t in m.indices.chunks_exact(3) {
        let at = |i: u32| mm(m.vertices[usize::try_from(i).unwrap_or(0)]);
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if cross >= 0.0 {
            cap.extend_from_slice(&[t[0], t[1], t[2]]);
        } else {
            cap.extend_from_slice(&[t[0], t[2], t[1]]);
        }
    }
    // Boundary edges: used by one triangle only, kept in that triangle's
    // direction (the material on their left).
    let mut count = std::collections::BTreeMap::<(u32, u32), (u32, u32, u32)>::new();
    for t in cap.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            count.entry((a.min(b), a.max(b))).or_insert((a, b, 0)).2 += 1;
        }
    }
    let mut walls = Vec::new();
    for &(a, b, uses) in count.values() {
        if uses != 1 {
            continue;
        }
        let (pa, pb) = (vertices[a as usize].p, vertices[b as usize].p);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = libm::sqrtf(dx * dx + dy * dy);
        if len <= 0.0 {
            continue;
        }
        // Material on the left: outward is to the right.
        let nrm = [dy / len, -dx / len, 0.0];
        let k = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        for (p, wall) in [
            ([pa[0], pa[1], z_top], 0.0),
            ([pa[0], pa[1], z_bottom], 1.0),
            ([pb[0], pb[1], z_bottom], 1.0),
            ([pb[0], pb[1], z_top], 0.0),
        ] {
            vertices.push(Vertex { p, n: nrm, wall });
        }
        walls.extend_from_slice(&[k, k + 1, k + 2, k, k + 2, k + 3]);
    }
    Slab {
        vertices,
        cap,
        cap_n: n,
        walls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::geom::{Contour, Point};
    use ll_core::ops::total_area2;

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
        Contour::polygon(&pts).unwrap()
    }

    #[test]
    fn a_square_is_two_triangles() {
        let m = cut_holes(&[rect(0, 0, 10_000, 10_000, true)], &[], 10, 0)
            .unwrap()
            .material;
        let mesh = triangulate(&m);
        assert_eq!(mesh.triangles(), 2);
        assert_eq!(mesh.area2().abs(), total_area2(&m).abs());
    }

    #[test]
    fn holes_stay_open_and_the_area_is_exact() {
        let m = cut_holes(
            &[rect(0, 0, 30_000, 30_000, true)],
            &[
                rect(5_000, 5_000, 5_000, 5_000, false),
                rect(18_000, 12_000, 6_000, 9_000, false),
            ],
            10,
            0,
        )
        .unwrap()
        .material;
        let mesh = triangulate(&m);
        assert_eq!(mesh.area2().abs(), total_area2(&m).abs());
        // Every triangle turns the same way.
        let signs: std::collections::BTreeSet<bool> = mesh
            .indices
            .chunks_exact(3)
            .map(|t| {
                let one = Mesh2D {
                    vertices: mesh.vertices.clone(),
                    indices: t.to_vec(),
                };
                one.area2() > 0
            })
            .collect();
        assert_eq!(signs.len(), 1);
    }

    #[test]
    fn several_shapes_join_with_offset_indices() {
        let m = cut_holes(
            &[
                rect(0, 0, 10_000, 10_000, true),
                rect(20_000, 0, 10_000, 10_000, true),
            ],
            &[],
            10,
            0,
        )
        .unwrap()
        .material;
        assert_eq!(m.len(), 2);
        let mesh = triangulate(&m);
        assert_eq!(mesh.triangles(), 4);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| usize::try_from(i).unwrap() < mesh.vertices.len())
        );
        assert_eq!(triangulate(&m), mesh, "deterministic");
    }

    fn slab_of_square_with_hole() -> (Slab, i64) {
        let m = cut_holes(
            &[rect(0, 0, 30_000, 20_000, true)],
            &[rect(10_000, 5_000, 8_000, 6_000, false)],
            10,
            0,
        )
        .unwrap()
        .material;
        let mesh = triangulate(&m);
        (extrude(&mesh, 6.0, 3.0), total_area2(&m).abs())
    }

    #[test]
    fn a_slab_is_watertight_and_consistently_wound() {
        let (s, _) = slab_of_square_with_hole();
        // Positions merged (walls duplicate their corners): every edge of
        // the closed surface is used exactly twice, once each way.
        #[expect(clippy::cast_possible_truncation, reason = "a test's µm keys")]
        let key = |v: &Vertex| v.p.map(|c| (f64::from(c) * 1_000.0).round() as i64);
        let idx = s.indices();
        let mut directed = std::collections::BTreeMap::<([i64; 3], [i64; 3]), i32>::new();
        for t in idx.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (ka, kb) = (key(&s.vertices[a as usize]), key(&s.vertices[b as usize]));
                *directed.entry((ka, kb)).or_default() += 1;
            }
        }
        // No edge is used twice the same way (consistent winding), and every
        // edge has its reverse (closed: no hole in the surface).
        assert!(
            directed.values().all(|&c| c == 1),
            "an edge is wound the same way twice"
        );
        for &(a, b) in directed.keys() {
            assert!(
                directed.contains_key(&(b, a)),
                "an open edge at {a:?}–{b:?}"
            );
        }
    }

    #[test]
    fn a_slab_has_its_volume_and_outward_normals() {
        let (s, area2) = slab_of_square_with_hole();
        // Divergence theorem: V = Σ (a · (b × c)) / 6 over the outward
        // triangles.
        let idx = s.indices();
        let mut v6 = 0.0_f64;
        for t in idx.chunks_exact(3) {
            let p = |i: u32| s.vertices[i as usize].p.map(f64::from);
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            v6 += a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2];
        }
        // Area (µm² ×2 → mm²) × 3 mm.
        let want = area2 as f64 / 2.0 / 1e6 * 3.0;
        assert!(
            (v6 / 6.0 - want).abs() < 1e-3 * want,
            "{} vs {want}",
            v6 / 6.0
        );
        // Each triangle's geometric normal agrees with its vertices' normal.
        for t in idx.chunks_exact(3) {
            let p = |i: u32| s.vertices[i as usize].p;
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let g = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let n = s.vertices[t[0] as usize].n;
            assert!(
                g[0] * n[0] + g[1] * n[1] + g[2] * n[2] > 0.0,
                "a face points inwards"
            );
        }
        // The caps share one list; z from 6 to 9 mm.
        assert_eq!(
            s.cap_n as usize * 2 + s.walls.len() / 6 * 4,
            s.vertices.len()
        );
        assert!(
            s.vertices
                .iter()
                .all(|v| (v.p[2] - 6.0).abs() < 1e-6 || (v.p[2] - 9.0).abs() < 1e-6)
        );
        // A rectangle with a rectangular hole: 8 walls.
        assert_eq!(s.walls.len(), 8 * 6);
    }
}
