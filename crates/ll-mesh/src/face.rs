//! A layer's face as it's drawn: its wood, and what the laser burns into it
//! without cutting through (a texture, a knot's crossings, a map's title,
//! where the spacers go, the layer's number).

use crate::{Mesh2D, Slab, Vertex, face_up, triangulate};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::Shape;

/// How wide a scored line is drawn, µm: about as wide as a laser browns the
/// wood along one.
pub const LINE: i32 = 300;

/// How far a scored curve may be from the line it's drawn with, µm.
const TOL: i32 = 25;

/// How far above the wood a layer's marks lie in 3D, mm: nothing to see,
/// but in front of it.
pub const LIFT: f32 = 0.1;

/// One layer, drawn flat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    /// Its wood.
    pub wood: Mesh2D,
    /// What's burnt into the wood: engraved areas, and scored lines as wide
    /// as [`LINE`]. Its triangles can lie over each other.
    pub burnt: Mesh2D,
}

impl Face {
    /// Bytes owned (for the cache's byte budget).
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.wood.bytes() + self.burnt.bytes()
    }
}

/// `areas` engraved and `lines` scored, to draw over the wood they're in.
#[must_use]
pub fn burnt<'a>(areas: &[Shape], lines: impl IntoIterator<Item = &'a Contour>) -> Mesh2D {
    let mut mesh = triangulate(areas);
    for c in lines {
        let mut line = flatten(c, TOL);
        if c.closed {
            line.extend(line.first().copied());
        }
        stroke(&mut mesh, &line);
    }
    mesh
}

/// Adds `line` to `mesh`, [`LINE`] wide: a bar for every piece of it, each
/// going on by half its width past its ends, so corners are filled.
#[expect(
    clippy::cast_possible_truncation,
    reason = "within a line's width of points on a sheet"
)]
fn stroke(mesh: &mut Mesh2D, line: &[Point]) {
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let (dx, dy) = (
            f64::from(b.x) - f64::from(a.x),
            f64::from(b.y) - f64::from(a.y),
        );
        let len = libm::hypot(dx, dy);
        if len <= 0.0 {
            continue;
        }
        let k = f64::from(LINE) / 2.0 / len;
        let (along, over) = ((dx * k, dy * k), (-dy * k, dx * k));
        let base = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
        for (p, on, to) in [
            (a, -1.0, -1.0),
            (b, 1.0, -1.0),
            (b, 1.0, 1.0),
            (a, -1.0, 1.0),
        ] {
            mesh.vertices.push([
                (f64::from(p.x) + on * along.0 + to * over.0).round() as i32,
                (f64::from(p.y) + on * along.1 + to * over.1).round() as i32,
            ]);
        }
        let quad = [0, 1, 2, 0, 2, 3].map(|i| base.saturating_add(i));
        mesh.indices.extend(quad);
    }
}

/// `m` (µm, y down as in the cut files) as a face at height `z` (mm) with
/// nothing behind it, y flipped so it points up: a layer's marks, over its
/// wood.
#[must_use]
pub fn laid(m: &Mesh2D, z: f32) -> Slab {
    #[expect(clippy::cast_precision_loss, reason = "µm to mm, well within f32")]
    let at = |&[x, y]: &[i32; 2]| [x as f32 / 1_000.0, -(y as f32) / 1_000.0];
    let vertices = m.vertices.iter().map(at).map(|p| Vertex {
        p: [p[0], p[1], z],
        n: [0.0, 0.0, 1.0],
        wall: 0.0,
        uv: p,
    });
    Slab {
        vertices: vertices.collect(),
        cap: face_up(m),
        cap_n: 0,
        walls: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Seg;

    fn line(points: &[(i32, i32)], closed: bool) -> Contour {
        let p = |&(x, y): &(i32, i32)| Point::new(x, y);
        Contour {
            start: p(&points[0]),
            segs: points[1..].iter().map(|q| Seg::Line { to: p(q) }).collect(),
            closed,
        }
    }

    fn bounds(m: &Mesh2D) -> [i32; 4] {
        m.vertices
            .iter()
            .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, v| {
                [
                    b[0].min(v[0]),
                    b[1].min(v[1]),
                    b[2].max(v[0]),
                    b[3].max(v[1]),
                ]
            })
    }

    #[test]
    fn a_scored_line_is_as_wide_as_a_laser_burns_it() {
        let m = burnt(&[], [&line(&[(0, 0), (10_000, 0)], false)]);
        assert_eq!(m.triangles(), 2);
        assert_eq!(bounds(&m), [-150, -150, 10_150, 150]);
        assert_eq!(m.area2().abs(), 2 * 10_300 * 300);
    }

    #[test]
    fn a_closed_line_goes_all_the_way_round() {
        let square = [(0, 0), (8_000, 0), (8_000, 8_000), (0, 8_000)];
        let open = burnt(&[], [&line(&square, false)]);
        let closed = burnt(&[], [&line(&square, true)]);
        assert_eq!(open.triangles(), 6);
        assert_eq!(closed.triangles(), 8);
        // The corners are filled.
        assert_eq!(bounds(&closed), [-150, -150, 8_150, 8_150]);
    }

    #[test]
    fn areas_and_lines_are_burnt_together() {
        let area = vec![vec![vec![
            Point::new(0, 0),
            Point::new(5_000, 0),
            Point::new(5_000, 5_000),
            Point::new(0, 5_000),
        ]]];
        // A point on itself draws nothing.
        let dot = line(&[(1, 1), (1, 1)], false);
        let m = burnt(&area, [&line(&[(9_000, 0), (9_000, 3_000)], false), &dot]);
        assert_eq!(m.triangles(), 4);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    }

    #[test]
    fn marks_lie_flat_facing_up() {
        let m = burnt(&[], [&line(&[(0, 0), (0, 10_000)], false)]);
        let s = laid(&m, 3.0 + LIFT);
        assert!(s.walls.is_empty() && s.cap_n == 0);
        for t in s.cap.chunks_exact(3) {
            let p = |i: u32| s.vertices[i as usize].p;
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            // Down the sheet is down in the picture.
            assert!(a[1] <= 0.2 && a[2] > 3.0);
            assert!((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0);
        }
    }
}
