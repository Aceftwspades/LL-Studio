//! LL Studio meshing: triangulation, extrusion and slab meshes as plain vertex/index data (pure, wgpu-free).
//!
//! See `docs/ARCHITECTURE.md` §1 for this crate's responsibilities. M1: the
//! canvas mesh (S14 Mesh2D), integer triangulation of material shapes with
//! i_triangle. Extrusion arrives in M2c, slab meshes in M4.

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
}
