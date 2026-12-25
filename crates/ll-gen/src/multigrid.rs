//! **Quasicrystal multigrids** (PLAN M8): de Bruijn's n-grids as lace.
//! `n` families of evenly spaced parallel lines, the k-th at k·180°/n
//! (the whole grid turned, if asked), each shifted by its own offset; their crossings are the quasiperiodic
//! tilings (5 gives the Penrose rhombs' grid, 7, 8 and 12 others), never
//! repeating, with an n-fold (2n-fold) feel.
//!
//! The lines and the rim make an arrangement whose cells are opened with
//! walls between them, as the other arrangement families do
//! ([`ll_core::arrange::open_faces`]): a cell too small or too thin to cut
//! stays wood, and the walls, a net of straight lines tied to the rim, are
//! one piece.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::{Face, faces};
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::Point;
use ll_core::ops::OpError;
use ll_model::rng::Rng;

/// A multigrid lace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The piece's pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Line families, 3–12.
    pub n: u32,
    /// Spacing between a family's lines, µm.
    pub spacing: i32,
    /// Wall between cells, µm.
    pub wall: i32,
    /// Cell corner radius, µm.
    pub corner: i32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// The offsets' seed; 0 for the symmetric grid (every family offset
    /// alike, the pattern n-fold symmetric about the centre).
    pub seed: u64,
}

/// The lines and the rim, as arrangement paths.
fn paths(spec: &Spec) -> Vec<Path> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let mut out = Vec::new();
    let mut ring = flatten(&circle(0, 0, 2 * (spec.diameter / 2 - spec.rim), true), 5);
    ring.dedup();
    out.push(Path {
        source: 1,
        points: ring,
        closed: true,
    });
    let mut rng = Rng::new(spec.seed);
    let n = spec.n.clamp(3, 12);
    let s = f64::from(spec.spacing);
    // Lines a little past the rim, so every cell inside is closed.
    let reach = r + s;
    #[expect(clippy::cast_possible_truncation, reason = "a few dozen lines")]
    let count = (reach / s).ceil() as i32 + 1;
    let turn = (f64::from(spec.turn_mdeg) / 1_000.0).to_radians();
    let mut source = 100;
    for k in 0..n {
        let a = core::f64::consts::PI * f64::from(k) / f64::from(n) + turn;
        let (c, si) = (libm::cos(a), libm::sin(a));
        // Symmetric: every family offset by half a spacing. Turning the grid
        // by 180°/n carries each family onto the next, the last onto the
        // first reversed, which is the same lines only at a half (γ = 1 − γ);
        // no line then runs through the centre.
        let gamma = if spec.seed == 0 {
            0.5
        } else {
            rng.range_f64(0.05, 0.95)
        };
        for j in -count..=count {
            let d = (f64::from(j) + gamma) * s;
            if d.abs() >= reach {
                continue;
            }
            let half = libm::sqrt(reach * reach - d * d);
            // The line x·(c, s) = d, from one side of the reach to the other.
            let (px, py) = (d * c, d * si);
            let (tx, ty) = (-si, c);
            source += 1;
            out.push(Path {
                source,
                points: vec![
                    Point::new(round(px - half * tx), round(py - half * ty)),
                    Point::new(round(px + half * tx), round(py + half * ty)),
                ],
                closed: false,
            });
        }
    }
    out
}

/// The cells inside the rim.
fn cells(spec: &Spec) -> Vec<Face> {
    let hi = i64::from(spec.diameter / 2 - spec.rim);
    faces(&node(&paths(spec)))
        .into_iter()
        .filter(|f| {
            let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for (p, q) in f.outer.iter().zip(f.outer.iter().cycle().skip(1)) {
                let (px, py, qx, qy) = (
                    f64::from(p.x),
                    f64::from(p.y),
                    f64::from(q.x),
                    f64::from(q.y),
                );
                let k = px * qy - qx * py;
                (a, cx, cy) = (a + k, cx + (px + qx) * k, cy + (py + qy) * k);
            }
            if a.abs() < 1.0 {
                return false;
            }
            #[expect(clippy::cast_possible_truncation, reason = "a cell's centre, µm")]
            let (x, y) = ((cx / (3.0 * a)) as i64, (cy / (3.0 * a)) as i64);
            x * x + y * y < hi * hi
        })
        .collect()
}

/// The opened cells (holes) and the cells left solid.
///
/// # Errors
/// A geometry failure.
pub fn lace(spec: &Spec, min_gap: i32, tol: i32) -> Result<Opened, OpError> {
    open_faces(&cells(spec), spec.wall, spec.corner, min_gap, HOLE_MIN, tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pentagrid_opens_many_cells_tied_to_the_rim() {
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            n: 5,
            spacing: 22_000,
            wall: 2_500,
            corner: 1_500,
            turn_mdeg: 0,
            seed: 0,
        };
        let o = lace(&spec, 2_500, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(o.holes.len() > 40, "{}", o.holes.len());
        // The wood (the disc less the holes) is one piece.
        let disc = vec![flatten(&circle(0, 0, 200_000, false), 10)];
        let wood = ll_core::ops::boolean(&[disc], &o.holes, ll_core::ops::Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
        // A different seed, a different grid; the same seed, the same.
        let other =
            lace(&Spec { seed: 9, ..spec }, 2_500, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert_ne!(other.holes, o.holes);
        assert_eq!(lace(&spec, 2_500, 10).map(|x| x.holes).ok(), Some(o.holes));
    }
}
