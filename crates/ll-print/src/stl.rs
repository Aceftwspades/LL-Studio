//! Binary STL.
//!
//! STL has no units; slicers read millimetres, so positions are written in
//! mm. Each facet's normal is computed from its winding (outward for a
//! [`Solid`] from `ll_mesh::solid`).

use ll_mesh::solid::Solid;

/// The fixed 80-byte header (it must not start with `solid`, or some
/// readers take the file for ASCII STL).
const HEADER: &[u8; 80] =
    b"LL Studio binary STL, millimetres                                               ";

/// A solid as binary STL bytes.
#[must_use]
pub fn stl(solid: &Solid) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + 50 * solid.triangles.len());
    out.extend_from_slice(HEADER);
    let count = u32::try_from(solid.triangles.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&count.to_le_bytes());
    for t in solid.triangles.iter().take(count as usize) {
        let p = t.map(|i| solid.vertices[i as usize]);
        for c in normal(p) {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for v in p {
            for c in v {
                out.extend_from_slice(&mm(c).to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

/// µm to mm as an `f32` (exact to well under a µm across a 3 m part).
#[expect(
    clippy::cast_possible_truncation,
    reason = "f32 is STL's type; mm values up to 3000 keep 0.25 µm"
)]
fn mm(um: i32) -> f32 {
    (f64::from(um) / 1000.0) as f32
}

/// A triangle's unit normal from its winding (zero for a degenerate one).
#[expect(
    clippy::cast_possible_truncation,
    reason = "f32 is STL's type; a unit vector loses nothing that matters"
)]
fn normal(p: [[i32; 3]; 3]) -> [f32; 3] {
    let d = |a: [i32; 3], b: [i32; 3]| -> [i64; 3] {
        [0, 1, 2].map(|k| i64::from(b[k]) - i64::from(a[k]))
    };
    let (u, v) = (d(p[0], p[1]), d(p[0], p[2]));
    // i64 holds the products: sides up to 2^31 µm give 2^63 at most.
    let n = [
        i128::from(u[1]) * i128::from(v[2]) - i128::from(u[2]) * i128::from(v[1]),
        i128::from(u[2]) * i128::from(v[0]) - i128::from(u[0]) * i128::from(v[2]),
        i128::from(u[0]) * i128::from(v[1]) - i128::from(u[1]) * i128::from(v[0]),
    ];
    #[expect(clippy::cast_precision_loss, reason = "a direction only")]
    let n = n.map(|c| c as f64);
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 0.0 {
        n.map(|c| (c / len) as f32)
    } else {
        [0.0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(s: i32) -> Solid {
        let v = |x: i32, y: i32, z: i32| [x * s, y * s, z * s];
        Solid {
            vertices: vec![
                v(0, 0, 0),
                v(1, 0, 0),
                v(1, 1, 0),
                v(0, 1, 0),
                v(0, 0, 1),
                v(1, 0, 1),
                v(1, 1, 1),
                v(0, 1, 1),
            ],
            triangles: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [1, 2, 6],
                [1, 6, 5],
                [2, 3, 7],
                [2, 7, 6],
                [3, 0, 4],
                [3, 4, 7],
            ],
        }
    }

    #[test]
    fn a_cube_writes_as_twelve_facets_in_millimetres_with_outward_normals() {
        let solid = cube(10_000);
        assert!(solid.is_closed());
        let b = stl(&solid);
        assert_eq!(b.len(), 84 + 12 * 50);
        assert!(!b.starts_with(b"solid"));
        assert_eq!(u32::from_le_bytes([b[80], b[81], b[82], b[83]]), 12);
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let mut centroid_dot = 0usize;
        for k in 0..12 {
            let o = 84 + 50 * k;
            let n = [f(o), f(o + 4), f(o + 8)];
            let c: Vec<f32> = (0..3)
                .map(|a| (f(o + 12 + 4 * a) + f(o + 24 + 4 * a) + f(o + 36 + 4 * a)) / 3.0)
                .collect();
            // Every coordinate is 0 or 10 mm.
            for i in 0..9 {
                let x = f(o + 12 + 4 * i);
                assert!(x == 0.0 || (x - 10.0).abs() < 1e-6, "{x}");
            }
            // The normal points away from the cube's centre (5, 5, 5).
            let dot: f32 = (0..3).map(|a| n[a] * (c[a] - 5.0)).sum();
            assert!(dot > 0.0);
            centroid_dot += 1;
            let len: f32 = n.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((len - 1.0).abs() < 1e-6);
        }
        assert_eq!(centroid_dot, 12);
    }
}
