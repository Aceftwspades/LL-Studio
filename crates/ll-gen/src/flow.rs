//! `flow`: scales that follow a shape (PLAN §8's direction-field flow,
//! M3a): rows of cells parallel to the outline, staggered like brickwork,
//! so a silhouette region's pattern runs with its form (feathers along a
//! wing).
//!
//! - **Rows:** the shape offset inward by (k + ½)·pitch, k = 0, 1, … until
//!   nothing is left: exact polygon offsets, the level sets of its distance
//!   field, so every row keeps a pitch from the next all the way round.
//! - **Seeds:** along the first row at an even spacing of `stretch`·pitch;
//!   each later row's at the midpoints of the row before, carried straight
//!   across onto it (its nearest point), so the rows stagger round every
//!   bend. As a row shrinks round a convex bend its seeds crowd: those
//!   closer than 0.6 of the spacing go; round a concave bend it grows:
//!   gaps over 1.6 of the spacing are filled.
//! - **Cells:** the seeds' Voronoi cells (guard seeds on a row half a pitch
//!   outside keep every edge near the shape finite), noded with the
//!   shape's outline set in half a wall and opened as every lace is (a
//!   wall between cells and along the edge, corners rounded, cells too
//!   small left solid).
//!
//! Lengths are µm.

use crate::lace::round;
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::geom::Point;
use ll_core::ops::{OpError, Shape, offset};
use spade::{DelaunayTriangulation, Point2, Triangulation};

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowSpec {
    /// Rows this far apart.
    pub pitch: i32,
    /// The seeds' spacing along a row over the pitch, thousandths (over
    /// 1000, cells longer along the rows: scales; under, longer across
    /// them: feathers).
    pub stretch_milli: u32,
    /// Wall between cells.
    pub wall: i32,
    /// Corner radius of the cells.
    pub corner: i32,
}

impl FlowSpec {
    /// 8 mm rows, cells about as long along them as across.
    pub fn scales() -> Self {
        Self {
            pitch: 8_000,
            stretch_milli: 1_000,
            wall: 2_500,
            corner: 0,
        }
    }
}

type P = (f64, f64);

/// The rings of `shape` offset by `d` µm (negative: inward), as closed
/// polylines.
fn rows(shape: &[Shape], d: i32, tol: i32) -> Result<Vec<Vec<P>>, OpError> {
    Ok(offset(shape, d, tol)?
        .into_iter()
        .flatten()
        .filter(|r| r.len() >= 3)
        .map(|r| r.iter().map(|p| (f64::from(p.x), f64::from(p.y))).collect())
        .collect())
}

fn seg_len(a: P, b: P) -> f64 {
    libm::hypot(b.0 - a.0, b.1 - a.1)
}

fn ring_len(r: &[P]) -> f64 {
    (0..r.len())
        .map(|i| seg_len(r[i], r[(i + 1) % r.len()]))
        .sum()
}

/// The point `s` µm along closed ring `r` from its first vertex.
fn at(r: &[P], s: f64) -> P {
    let total = ring_len(r);
    let mut s = s.rem_euclid(total.max(1e-9));
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let l = seg_len(a, b);
        if s <= l || i + 1 == r.len() {
            let t = if l > 0.0 {
                (s / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        }
        s -= l;
    }
    r[0]
}

/// Where `p` lands on ring `r`: (distance to it, arc position).
fn project(p: P, r: &[P]) -> (f64, f64) {
    let mut best = (f64::MAX, 0.0);
    let mut along = 0.0;
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = (a.0 + dx * t, a.1 + dy * t);
        let d = seg_len(p, q);
        if d < best.0 {
            best = (d, along + t * libm::sqrt(l2));
        }
        along += libm::sqrt(l2);
    }
    best
}

/// Seeds on ring `r` at arc positions `pos` (any order), thinned where
/// closer than 0.6 × `spacing` and filled where further than 1.6 ×.
fn even_out(r: &[P], mut pos: Vec<f64>, spacing: f64) -> Vec<P> {
    let total = ring_len(r);
    if total < spacing * 0.6 {
        return Vec::new();
    }
    if pos.is_empty() {
        pos.push(0.0);
    }
    pos.sort_by(f64::total_cmp);
    let mut kept: Vec<f64> = Vec::new();
    for s in pos {
        if kept.last().is_none_or(|&k| s - k >= 0.6 * spacing) {
            kept.push(s);
        }
    }
    // The wrap-around pair.
    while kept.len() > 1 && kept[0] + total - kept[kept.len() - 1] < 0.6 * spacing {
        kept.pop();
    }
    let mut out = Vec::new();
    for i in 0..kept.len() {
        let s = kept[i];
        let next = if i + 1 < kept.len() {
            kept[i + 1]
        } else {
            kept[0] + total
        };
        out.push(at(r, s));
        let gap = next - s;
        if gap > 1.6 * spacing {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few seeds"
            )]
            let n = libm::round(gap / spacing) as u32;
            for k in 1..n {
                out.push(at(r, s + gap * f64::from(k) / f64::from(n)));
            }
        }
    }
    out
}

/// Whether `p` is inside `shape` (even-odd over every ring).
pub(crate) fn inside(p: P, shape: &[Shape]) -> bool {
    let mut c = false;
    for ring in shape.iter().flatten() {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let (ax, ay, bx, by) = (
                f64::from(a.x),
                f64::from(a.y),
                f64::from(b.x),
                f64::from(b.y),
            );
            if (ay > p.1) != (by > p.1) && p.0 < ax + (p.1 - ay) / (by - ay) * (bx - ax) {
                c = !c;
            }
        }
    }
    c
}

/// The seeds: rows staggered inward from the outline (see the module
/// notes).
pub fn seeds(shape: &[Shape], spec: &FlowSpec, tol: i32) -> Result<Vec<P>, OpError> {
    let pitch = f64::from(spec.pitch.max(3_000));
    let spacing = pitch * f64::from(spec.stretch_milli.clamp(300, 4_000)) / 1000.0;
    let mut out = Vec::new();
    let mut prev: Vec<Vec<P>> = Vec::new();
    for k in 0..400 {
        let d = round((f64::from(k) + 0.5) * pitch);
        let here = rows(shape, -d, tol)?;
        if here.is_empty() {
            break;
        }
        let next: Vec<Vec<P>> = if prev.is_empty() {
            here.iter()
                .map(|r| {
                    let total = ring_len(r);
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a few seeds"
                    )]
                    let n = libm::round(total / spacing).max(1.0) as u32;
                    (0..n)
                        .map(|i| at(r, total * f64::from(i) / f64::from(n)))
                        .collect()
                })
                .collect()
        } else {
            // The previous row's midpoints, each onto its nearest ring.
            let mut on: Vec<Vec<f64>> = vec![Vec::new(); here.len()];
            for row in &prev {
                for i in 0..row.len() {
                    let (a, b) = (row[i], row[(i + 1) % row.len()]);
                    let m = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                    let best = here
                        .iter()
                        .enumerate()
                        .map(|(j, r)| (j, project(m, r)))
                        .min_by(|x, y| x.1.0.total_cmp(&y.1.0));
                    if let Some((j, (dist, s))) = best
                        && dist < 2.0 * pitch
                    {
                        on[j].push(s);
                    }
                }
            }
            here.iter()
                .zip(on)
                .map(|(r, pos)| even_out(r, pos, spacing))
                .collect()
        };
        // Kept 0.6 of the spacing (and of the pitch) from every seed so far:
        // where a narrow part brings a row's two sides together, or a row
        // splits, seeds far apart along it can meet across it.
        let least = 0.6 * spacing.min(pitch);
        let next: Vec<Vec<P>> = next
            .into_iter()
            .map(|row| {
                let mut kept: Vec<P> = Vec::new();
                for p in row {
                    if out
                        .iter()
                        .chain(kept.iter())
                        .all(|q: &P| seg_len(p, *q) >= least)
                    {
                        kept.push(p);
                    }
                }
                kept
            })
            .collect();
        for row in &next {
            out.extend(row.iter().copied());
        }
        prev = next;
    }
    Ok(out)
}

/// The cells, opened (see the module notes).
pub fn flow(shape: &[Shape], spec: &FlowSpec, min_gap: i32, tol: i32) -> Result<Opened, OpError> {
    let pitch = f64::from(spec.pitch.max(3_000));
    let spacing = pitch * f64::from(spec.stretch_milli.clamp(300, 4_000)) / 1000.0;
    let mut pts = seeds(shape, spec, tol)?;
    if pts.is_empty() {
        return Ok(Opened::default());
    }
    let inner = pts.len();
    // Guard seeds half a pitch outside.
    for r in rows(shape, round(pitch / 2.0), tol)? {
        let total = ring_len(&r);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few seeds"
        )]
        let n = libm::round(total / spacing).max(3.0) as u32;
        pts.extend((0..n).map(|i| at(&r, total * f64::from(i) / f64::from(n))));
    }
    let mut tri: DelaunayTriangulation<Point2<f64>> = DelaunayTriangulation::new();
    for p in &pts {
        let _ = tri.insert(Point2::new(p.0, p.1));
    }
    // The cells stop half a wall inside the shape, so with their own half
    // wall a whole wall stands along its edge.
    let edge = offset(shape, -spec.wall / 2, tol)?;
    let mut paths = Vec::new();
    let mut source = 0u32;
    for ring in edge.iter().flatten() {
        source += 1;
        paths.push(Path {
            source,
            points: ring.clone(),
            closed: true,
        });
    }
    // Voronoi edges with an end near the shape.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in shape.iter().flatten().flatten() {
        let (x, y) = (f64::from(p.x), f64::from(p.y));
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let pad = 2.0 * pitch;
    let near = |x: f64, y: f64| x >= x0 - pad && x <= x1 + pad && y >= y0 - pad && y <= y1 + pad;
    for e in tri.undirected_voronoi_edges() {
        let [a, b] = e.vertices();
        let (Some(a), Some(b)) = (a.position(), b.position()) else {
            continue;
        };
        if !near(a.x, a.y) && !near(b.x, b.y) {
            continue;
        }
        let (pa, pb) = (
            Point::new(round(a.x), round(a.y)),
            Point::new(round(b.x), round(b.y)),
        );
        if pa == pb {
            continue;
        }
        source += 1;
        paths.push(Path {
            source,
            points: vec![pa, pb],
            closed: false,
        });
    }
    let _ = inner;
    let cells: Vec<_> = faces(&node(&paths))
        .into_iter()
        .filter(|f| {
            #[expect(clippy::cast_precision_loss, reason = "a face's corners")]
            let n = f.outer.len().max(1) as f64;
            let c = f.outer.iter().fold((0.0, 0.0), |(x, y), p| {
                (x + f64::from(p.x) / n, y + f64::from(p.y) / n)
            });
            inside(c, &edge)
        })
        .collect();
    open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    /// A crescent: a wing-like shape with a convex and a concave side.
    fn crescent() -> Vec<Shape> {
        let ring = |r: f64, cx: f64, n: u32| -> Vec<Point> {
            (0..n)
                .map(|k| {
                    let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
                    Point::new(round(cx + r * libm::cos(a)), round(r * libm::sin(a)))
                })
                .collect()
        };
        let outer = vec![vec![ring(70_000.0, 0.0, 360)]];
        let bite = vec![vec![ring(55_000.0, 35_000.0, 360)]];
        // Its horns rounded (a silhouette's region is never sharper than
        // its frame allows).
        let c = boolean(&outer, &bite, Bool::Difference).unwrap();
        offset(&offset(&c, -4_000, 10).unwrap(), 4_000, 10).unwrap()
    }

    #[test]
    fn rows_stagger_a_pitch_apart_and_follow_the_outline() {
        let shape = crescent();
        let spec = FlowSpec::scales();
        let s = seeds(&shape, &spec, 10).unwrap();
        assert!(s.len() > 40, "{} seeds", s.len());
        // Every seed sits on a row: (k + ½) pitches in from the outline.
        let outline: Vec<P> = shape[0][0]
            .iter()
            .map(|p| (f64::from(p.x), f64::from(p.y)))
            .collect();
        let rings: Vec<Vec<P>> = shape
            .iter()
            .flatten()
            .map(|r| r.iter().map(|p| (f64::from(p.x), f64::from(p.y))).collect())
            .collect();
        let _ = outline;
        for p in &s {
            let d = rings
                .iter()
                .map(|r| project(*p, r).0)
                .fold(f64::MAX, f64::min);
            let k = (d / 8_000.0 - 0.5).round();
            assert!(
                (d - (k + 0.5) * 8_000.0).abs() < 300.0,
                "a seed {d:.0} µm in"
            );
        }
        // Neighbours along a row keep about the spacing (no crowding).
        let min_pair = s
            .iter()
            .enumerate()
            .flat_map(|(i, a)| s[i + 1..].iter().map(move |b| seg_len(*a, *b)))
            .fold(f64::MAX, f64::min);
        assert!(
            min_pair >= 0.6 * 8_000.0 - 1.0,
            "two seeds {min_pair:.0} µm apart"
        );
    }

    #[test]
    fn the_scales_cut_one_clean_sheet() {
        let shape = crescent();
        for spec in [
            FlowSpec::scales(),
            FlowSpec {
                stretch_milli: 800,
                pitch: 10_000,
                ..FlowSpec::scales()
            },
        ] {
            let opened = flow(&shape, &spec, 2_500, 10).unwrap();
            assert!(opened.holes.len() > 20, "{} cells", opened.holes.len());
            // The cells inside the shape, the wood the shape's own.
            let m = boolean(&shape, &opened.holes, Bool::Difference).unwrap();
            assert!(connectivity(&m).is_empty(), "falls apart");
            assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin walls");
            assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "narrow gaps");
        }
    }
}
