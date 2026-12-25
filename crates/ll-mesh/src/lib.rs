//! LL Studio meshing: triangulation, extrusion and slab meshes as plain vertex/index data (pure, wgpu-free).
//!
//! See `docs/ARCHITECTURE.md` §1 for this crate's responsibilities. M1: the
//! canvas mesh (S14 Mesh2D), integer triangulation of material shapes with
//! i_triangle. M2c: [`extrude`], a layer as a watertight slab for the 3D
//! preview (PLAN §9.1); [`bent`], a flat panel bent round a lamp shade;
//! [`sphere`], a bulb. M4: [`solid`], slab stacks as closed meshes for
//! printing. M12: [`face`], a layer with what's burnt into it.

pub mod face;
pub mod solid;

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
    /// Where the point lay in the flat, mm (y up): the wood's grain
    /// follows it, as cut.
    pub uv: [f32; 2],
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
    /// Vertices per cap; 0 when there's no bottom cap ([`face::laid`]).
    pub cap_n: u32,
    /// The walls' triangles.
    pub walls: Vec<u32>,
}

impl Slab {
    /// Every triangle as one counter-clockwise list: the top cap, the
    /// bottom cap if there's one (offset and reversed), the walls.
    #[must_use]
    pub fn indices(&self) -> Vec<u32> {
        let mut out = self.cap.clone();
        if self.cap_n > 0 {
            out.extend(
                self.cap
                    .chunks_exact(3)
                    .flat_map(|t| [t[0] + self.cap_n, t[2] + self.cap_n, t[1] + self.cap_n]),
            );
        }
        out.extend_from_slice(&self.walls);
        out
    }

    /// Triangles in all.
    #[must_use]
    pub fn triangles(&self) -> usize {
        let caps = if self.cap_n > 0 { 2 } else { 1 };
        (self.cap.len() * caps + self.walls.len()) / 3
    }
}

/// `m`'s triangles counter-clockwise seen from in front once y is flipped to
/// point up (they can be wound either way).
fn face_up(m: &Mesh2D) -> Vec<u32> {
    let mut cap = Vec::with_capacity(m.indices.len());
    for t in m.indices.chunks_exact(3) {
        let at = |i: u32| {
            let [x, y] = m.vertices[usize::try_from(i).unwrap_or(0)];
            (i64::from(x), -i64::from(y))
        };
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if cross >= 0 {
            cap.extend_from_slice(&[t[0], t[1], t[2]]);
        } else {
            cap.extend_from_slice(&[t[0], t[2], t[1]]);
        }
    }
    cap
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
                uv: p,
            }
        }));
    }
    let cap = face_up(m);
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
            vertices.push(Vertex {
                p,
                n: nrm,
                wall,
                uv: [p[0], p[1]],
            });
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

/// How a development is split before it's [`bent`], so no triangle spans
/// enough of the bend to show its facets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Strips {
    /// Along lines of constant x, this far apart (µm).
    Across(f64),
    /// Along rays from the origin (a cone's apex), this many radians apart;
    /// a point's angle is atan2(x, y).
    Rays(f64),
}

impl Strips {
    /// Which strip `p` is in, as a real number (strip k spans [k, k + 1]).
    fn coord(self, p: [f64; 2]) -> f64 {
        match self {
            Self::Across(w) => p[0] / w,
            Self::Rays(a) => libm::atan2(p[0], p[1]) / a,
        }
    }

    /// Which side of line `k` `p` is on: negative below, positive above.
    #[expect(clippy::cast_precision_loss, reason = "a strip index")]
    fn side(self, k: i64, p: [f64; 2]) -> f64 {
        match self {
            Self::Across(w) => p[0] - k as f64 * w,
            Self::Rays(a) => {
                let t = k as f64 * a;
                p[0] * libm::cos(t) - p[1] * libm::sin(t)
            }
        }
    }

    /// Where line `k` crosses the segment p–q, worked out from its ends in
    /// a fixed order, so both triangles sharing an edge get the very same
    /// point (no cracks).
    fn cross(self, k: i64, p: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        let first = p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1])).is_le();
        let (a, b) = if first { (p, q) } else { (q, p) };
        let (fa, fb) = (self.side(k, a), self.side(k, b));
        let t = fa / (fa - fb);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

/// A flat panel bent into a slab (a lamp shade's panel, PLAN §9.1).
///
/// - **Mesh:** `material` (µm, its development) is triangulated, then each
///   triangle split into `strips`, so none spans enough of the bend to
///   show its facets.
/// - **Shape:** each point goes through `map` onto the mid-surface (mm,
///   the renderer's frame), then out and in half of `thickness` (mm)
///   along the surface's normal.
/// - **Faces:** the outer face, toward `outward(p)`, is the slab's top (as
///   [`extrude`]'s is: the laser's entry face, the char's light end).
///   Walls run round every cut edge.
#[must_use]
pub fn bent(
    material: &[Shape],
    strips: Strips,
    thickness: f32,
    map: &dyn Fn(f64, f64) -> [f64; 3],
    outward: &dyn Fn([f64; 3]) -> [f64; 3],
) -> Slab {
    let m = triangulate(material);
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut seen = std::collections::BTreeMap::<(u64, u64), u32>::new();
    let mut id = |p: [f64; 2]| -> u32 {
        // +0.0 folds −0.0 in.
        let key = ((p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits());
        *seen.entry(key).or_insert_with(|| {
            pts.push(p);
            u32::try_from(pts.len() - 1).unwrap_or(u32::MAX)
        })
    };
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for t in m.indices.chunks_exact(3) {
        let corner = |i: u32| {
            let v = m.vertices[usize::try_from(i).unwrap_or(0)];
            [f64::from(v[0]), f64::from(v[1])]
        };
        let c = [corner(t[0]), corner(t[1]), corner(t[2])];
        // A corner within a µm of a strip line is on it (no slivers).
        let sc = c.map(|p| {
            let s = strips.coord(p);
            let k = libm::round(s);
            #[expect(clippy::cast_possible_truncation, reason = "a strip index")]
            let near = strips.side(k as i64, p).abs() < 1.0;
            if near { k } else { s }
        });
        let (lo, hi) = (
            libm::floor(sc[0].min(sc[1]).min(sc[2])),
            libm::ceil(sc[0].max(sc[1]).max(sc[2])),
        );
        if hi - lo <= 1.0 {
            tris.push([id(c[0]), id(c[1]), id(c[2])]);
            continue;
        }
        // Round the triangle: each corner, then where the strip lines
        // cross the edge on to the next, in order.
        let mut ring: Vec<([f64; 2], f64)> = Vec::new();
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            ring.push((c[i], sc[i]));
            let (a, b) = (sc[i], sc[j]);
            #[expect(clippy::cast_possible_truncation, reason = "a strip index")]
            let (k0, k1) = (
                libm::floor(a.min(b)) as i64 + 1,
                libm::ceil(a.max(b)) as i64 - 1,
            );
            let mut ks: Vec<i64> = (k0..=k1).collect();
            if a > b {
                ks.reverse();
            }
            for k in ks {
                #[expect(clippy::cast_precision_loss, reason = "a strip index")]
                let kf = k as f64;
                if kf > a.min(b) && kf < a.max(b) {
                    ring.push((strips.cross(k, c[i], c[j]), kf));
                }
            }
        }
        // Each strip's piece: the points round the triangle inside it, in
        // order (a convex polygon), fanned into triangles.
        #[expect(clippy::cast_possible_truncation, reason = "a strip index")]
        for k in lo as i64..hi as i64 {
            #[expect(clippy::cast_precision_loss, reason = "a strip index")]
            let (a, b) = (k as f64, (k + 1) as f64);
            let piece: Vec<[f64; 2]> = ring
                .iter()
                .filter(|q| q.1 >= a && q.1 <= b)
                .map(|q| q.0)
                .collect();
            for w in 1..piece.len().saturating_sub(1) {
                tris.push([id(piece[0]), id(piece[w]), id(piece[w + 1])]);
            }
        }
    }
    // On the mid-surface, with the normal out.
    let e = 5.0;
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let crossp = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |a: [f64; 3]| {
        let l = libm::sqrt(dot(a, a)).max(1e-12);
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let mids: Vec<[f64; 3]> = pts.iter().map(|p| map(p[0], p[1])).collect();
    let normals: Vec<[f64; 3]> = pts
        .iter()
        .zip(&mids)
        .map(|(p, mid)| {
            let du = sub(map(p[0] + e, p[1]), map(p[0] - e, p[1]));
            let dv = sub(map(p[0], p[1] + e), map(p[0], p[1] - e));
            let n = unit(crossp(du, dv));
            if dot(n, outward(*mid)) < 0.0 {
                n.map(|c| -c)
            } else {
                n
            }
        })
        .collect();
    let half = f64::from(thickness) / 2.0;
    #[expect(clippy::cast_possible_truncation, reason = "mm, well within f32")]
    let f = |a: [f64; 3]| a.map(|c| c as f32);
    #[expect(clippy::cast_possible_truncation, reason = "mm, well within f32")]
    let flat = |q: [f64; 2]| [(q[0] / 1_000.0) as f32, (-q[1] / 1_000.0) as f32];
    let n = u32::try_from(pts.len()).unwrap_or(u32::MAX);
    let mut vertices = Vec::with_capacity(pts.len() * 2);
    for side in [1.0, -1.0] {
        vertices.extend(
            mids.iter()
                .zip(&normals)
                .zip(&pts)
                .map(|((mid, nn), q)| Vertex {
                    p: f([
                        mid[0] + nn[0] * half * side,
                        mid[1] + nn[1] * half * side,
                        mid[2] + nn[2] * half * side,
                    ]),
                    n: f(nn.map(|c| c * side)),
                    wall: 0.0,
                    // The development is µm, y down.
                    uv: flat(*q),
                }),
        );
    }
    // The outer face's triangles counter-clockwise seen from outside: by
    // each one's turn in the flat (exact, even for slivers) and the bend's
    // one orientation (a smooth bend keeps or flips every triangle alike).
    let flips = pts.first().is_some_and(|p| {
        let du = sub(map(p[0] + e, p[1]), map(p[0] - e, p[1]));
        let dv = sub(map(p[0], p[1] + e), map(p[0], p[1] - e));
        dot(crossp(du, dv), outward(map(p[0], p[1]))) < 0.0
    });
    let mut cap = Vec::with_capacity(tris.len() * 3);
    for t in &tris {
        let [a, b, c] = t.map(|i| pts[i as usize]);
        let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if turn.abs() < 1e-6 {
            continue; // no area
        }
        if (turn > 0.0) != flips {
            cap.extend_from_slice(&[t[0], t[1], t[2]]);
        } else {
            cap.extend_from_slice(&[t[0], t[2], t[1]]);
        }
    }
    // Walls round the cut edges: those one triangle uses, in its direction
    // (the material on their left, seen from outside).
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
        let (ia, ib) = (a as usize, b as usize);
        let along = sub(mids[ib], mids[ia]);
        let up = [0, 1, 2].map(|k| normals[ia][k] + normals[ib][k]);
        let out = crossp(along, up);
        if dot(out, out) <= 0.0 {
            continue;
        }
        let nrm = f(unit(out));
        let k = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        for (v, wall) in [
            (ia, 0.0),
            (ia + pts.len(), 1.0),
            (ib + pts.len(), 1.0),
            (ib, 0.0),
        ] {
            vertices.push(Vertex {
                p: vertices[v].p,
                n: nrm,
                wall,
                uv: vertices[v].uv,
            });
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

/// A sphere of `radius` (mm) at the origin, `segments` round (a bulb's
/// glass): as a slab, its upper half the top cap and its lower half the
/// same list mirrored, so it draws like any other.
#[must_use]
pub fn sphere(radius: f32, segments: u32) -> Slab {
    let seg = segments.max(8);
    let rings = (seg / 4).max(2);
    let mut top = Vec::new();
    #[expect(clippy::cast_precision_loss, reason = "a few dozen steps")]
    for j in 0..=rings {
        // From the pole (j = 0) down to the equator.
        let a = core::f32::consts::FRAC_PI_2 * j as f32 / rings as f32;
        let (y, r) = (libm::cosf(a), libm::sinf(a));
        for i in 0..seg {
            let t = core::f32::consts::TAU * i as f32 / seg as f32;
            let n = [r * libm::sinf(t), y, r * libm::cosf(t)];
            top.push(n);
        }
    }
    let mut cap = Vec::new();
    for j in 0..rings {
        for i in 0..seg {
            let i2 = (i + 1) % seg;
            let (a, b) = (j * seg + i, j * seg + i2);
            let (c, d) = ((j + 1) * seg + i, (j + 1) * seg + i2);
            // Counter-clockwise from outside (above the upper half); at the
            // pole, a and b are one point.
            cap.extend_from_slice(&[a, c, d]);
            if j > 0 {
                cap.extend_from_slice(&[a, d, b]);
            }
        }
    }
    let n = u32::try_from(top.len()).unwrap_or(u32::MAX);
    let mut vertices: Vec<Vertex> = top
        .iter()
        .map(|&d| Vertex {
            p: d.map(|c| c * radius),
            n: d,
            wall: 0.0,
            uv: [d[0] * radius, d[1] * radius],
        })
        .collect();
    vertices.extend(top.iter().map(|&d| {
        let m = [d[0], -d[1], d[2]];
        Vertex {
            p: m.map(|c| c * radius),
            n: m,
            wall: 0.0,
            uv: [m[0] * radius, m[1] * radius],
        }
    }));
    Slab {
        vertices,
        cap,
        cap_n: n,
        walls: Vec::new(),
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

    /// Every edge of the closed surface used exactly twice, once each way
    /// (positions merged, to 0.1 µm: points are at least a µm apart).
    fn closed(s: &Slab) -> Result<(), String> {
        #[expect(clippy::cast_possible_truncation, reason = "a test's keys")]
        let key = |v: &Vertex| v.p.map(|c| (f64::from(c) * 10_000.0).round() as i64);
        let mut directed = std::collections::BTreeMap::<([i64; 3], [i64; 3]), i32>::new();
        for t in s.indices().chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (ka, kb) = (key(&s.vertices[a as usize]), key(&s.vertices[b as usize]));
                if ka != kb {
                    *directed.entry((ka, kb)).or_default() += 1;
                }
            }
        }
        if let Some((e, c)) = directed.iter().find(|(_, c)| **c != 1) {
            return Err(format!("edge {e:?} wound the same way {c} times"));
        }
        match directed
            .keys()
            .find(|(a, b)| !directed.contains_key(&(*b, *a)))
        {
            Some(e) => Err(format!("an open edge at {e:?}")),
            None => Ok(()),
        }
    }

    /// The enclosed volume, mm³ (divergence theorem).
    fn volume(s: &Slab) -> f64 {
        let mut v6 = 0.0_f64;
        for t in s.indices().chunks_exact(3) {
            let p = |i: u32| s.vertices[i as usize].p.map(f64::from);
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            v6 += a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        v6 / 6.0
    }

    /// Round a 50 mm cylinder: u along it (µm), v down (µm); y up (mm).
    fn round_50(u: f64, v: f64) -> [f64; 3] {
        let r = 50.0;
        let t = u / 1_000.0 / r;
        [r * libm::sin(t), -v / 1_000.0, r * libm::cos(t)]
    }

    fn radial(p: [f64; 3]) -> [f64; 3] {
        [p[0], 0.0, p[2]]
    }

    #[test]
    fn a_strip_bent_round_a_cylinder_is_closed_and_true() {
        // 100 × 20 mm with a 10 × 6 mm window, 3 mm thick.
        let m = cut_holes(
            &[rect(0, 0, 100_000, 20_000, true)],
            &[rect(40_000, 7_000, 10_000, 6_000, false)],
            10,
            0,
        )
        .unwrap()
        .material;
        let s = bent(&m, Strips::Across(2_000.0), 3.0, &round_50, &radial);
        closed(&s).unwrap();
        // The outer face 1.5 mm out from the mid-surface, the inner 1.5 in.
        let r = |v: &Vertex| f64::from(libm::hypotf(v.p[0], v.p[2]));
        let n = s.cap_n as usize;
        assert!(s.vertices[..n].iter().all(|v| (r(v) - 51.5).abs() < 1e-3));
        assert!(
            s.vertices[n..2 * n]
                .iter()
                .all(|v| (r(v) - 48.5).abs() < 1e-3)
        );
        // Pappus: the shell's volume is the mid-surface's area × 3 mm, the
        // chords taking off a hair.
        let want = (100.0 * 20.0 - 10.0 * 6.0) * 3.0;
        let v = volume(&s);
        assert!((v - want).abs() < want * 1e-3, "{v} vs {want}");
        // No triangle spans more than one 2 mm strip round the bend.
        for t in s.cap.chunks_exact(3) {
            let ang: Vec<f64> = t
                .iter()
                .map(|&i| {
                    let p = s.vertices[i as usize].p;
                    f64::from(libm::atan2f(p[0], p[2]))
                })
                .collect();
            let span = ang.iter().copied().fold(f64::MIN, f64::max)
                - ang.iter().copied().fold(f64::MAX, f64::min);
            // (A corner within a µm of a strip line counts as on it.)
            assert!(span <= 2.0 / 50.0 + 3e-5, "{span}");
        }
        // The outer face's normals point out, the inner's in.
        assert!(
            s.vertices[..n]
                .iter()
                .all(|v| v.n[0] * v.p[0] + v.n[2] * v.p[2] > 0.0)
        );
        assert!(
            s.vertices[n..2 * n]
                .iter()
                .all(|v| v.n[0] * v.p[0] + v.n[2] * v.p[2] < 0.0)
        );
    }

    #[test]
    fn a_cones_panel_splits_along_rays_and_lands_on_the_cone() {
        // A sector of the development, 30° about +y, from 100 to 160 mm,
        // onto a cone whose 3D radius is half the development's.
        let pts: Vec<Point> = (0..=12)
            .map(|k| {
                let a = (-15.0 + 2.5 * f64::from(k)).to_radians();
                (160_000.0 * libm::sin(a), 160_000.0 * libm::cos(a))
            })
            .chain((0..=12).rev().map(|k| {
                let a = (-15.0 + 2.5 * f64::from(k)).to_radians();
                (100_000.0 * libm::sin(a), 100_000.0 * libm::cos(a))
            }))
            .map(|(x, y)| {
                #[expect(clippy::cast_possible_truncation, reason = "a test")]
                let p = Point::new(x.round() as i32, y.round() as i32);
                p
            })
            .collect();
        let m = cut_holes(&[Contour::polygon(&pts).unwrap()], &[], 10, 0)
            .unwrap()
            .material;
        let cone = |x: f64, y: f64| {
            let (rho, a) = (libm::hypot(x, y) / 1_000.0, libm::atan2(x, y));
            let (r, t) = (rho / 2.0, a * 2.0);
            [r * libm::sin(t), -rho * 0.866, r * libm::cos(t)]
        };
        let step = 1.0_f64.to_radians();
        let s = bent(&m, Strips::Rays(step), 3.0, &cone, &radial);
        closed(&s).unwrap();
        // Every triangle within one degree of the development (and the
        // µm a corner may lie over a ray).
        for t in s.cap.chunks_exact(3) {
            let a: Vec<f64> = t
                .iter()
                .map(|&i| {
                    let p = s.vertices[i as usize].p;
                    f64::from(libm::atan2f(p[0], p[2])) / 2.0
                })
                .collect();
            let span = a.iter().copied().fold(f64::MIN, f64::max)
                - a.iter().copied().fold(f64::MAX, f64::min);
            assert!(span <= step + 2e-5, "{span}");
        }
    }

    #[test]
    fn a_sphere_is_closed_and_round() {
        let s = sphere(30.0, 24);
        closed(&s).unwrap();
        assert!(
            s.vertices
                .iter()
                .all(|v| (libm::hypotf(libm::hypotf(v.p[0], v.p[1]), v.p[2]) - 30.0).abs() < 1e-3)
        );
        // Close to 4/3 π r³.
        let want = 4.0 / 3.0 * core::f64::consts::PI * 27_000.0;
        let v = volume(&s);
        assert!(v < want && v > want * 0.97, "{v} vs {want}");
    }
}
