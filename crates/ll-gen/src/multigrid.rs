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
//!
//! **In a stack** ([`relief`]) the layers share one tiling: the rhombs that
//! the crossings of the symmetric grid stand for (de Bruijn's dual), a star
//! of 2n of them in the middle. Each ring of them alike goes down to a layer
//! of its own, whose wood is its floor, its walls coming in a step on every
//! layer; the front layer is the net of the walls between them. The rings
//! are dealt out so that every layer has as much to show as the next.

use crate::deal::{Part, deal};
use crate::lace::{circle, round};
use crate::recent::Recent;
use crate::web::{HOLE_MIN, between};
use ll_core::arrange::faces::{Face, faces};
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, total_area2};
use ll_model::rng::Rng;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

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
    let mut all = faces(&node(&paths(spec)));
    all.retain(|f| between(f, 0, spec.diameter / 2 - spec.rim));
    all
}

/// The opened cells (holes) and the cells left solid.
///
/// # Errors
/// A geometry failure.
pub fn lace(spec: &Spec, min_gap: i32, tol: i32) -> Result<Opened, OpError> {
    open_faces(&cells(spec), spec.wall, spec.corner, min_gap, HOLE_MIN, tol)
}

/// A layer of a stack that shares one tiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles {
    /// The piece's pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Directions of the tiles' sides, 3–12: the star in the middle has
    /// twice as many points.
    pub n: u32,
    /// The tiles' side, µm.
    pub side: i32,
    /// Wall between tiles, µm.
    pub wall: i32,
    /// Corner radius, µm.
    pub corner: i32,
    /// How many of the layers that share the tiling are in front of this one.
    pub behind: u32,
    /// How many of them there are.
    pub of: u32,
    /// Light comes from behind: a tile's floor is a ledge round an opening.
    pub lit: bool,
    /// The roll of how deep the tiles go.
    pub seed: u64,
}

/// A tile, whole or cut by the rim, and how deep it goes.
struct Tile {
    face: Face,
    /// How many layers it's open on, from the front.
    deep: u32,
    /// How far its walls come in on each layer further back, µm.
    step: f64,
}

/// What a tiling is made from: its window's radius, the directions, the
/// side, the layers and the roll.
type Of = (i32, u32, i32, u32, u64);

/// The tilings asked for last: every layer of a piece needs the same.
static TILINGS: Recent<Of, Result<Arc<Vec<Tile>>, OpError>> = Recent::new(8);

type P = (f64, f64);

/// The opened tiles (holes) of one layer, and those left solid because
/// there's no room for one.
///
/// # Errors
/// A geometry failure.
pub fn relief(spec: &Tiles, min_gap: i32, tol: i32) -> Result<Opened, OpError> {
    let r = spec.diameter / 2 - spec.rim;
    let of = spec.of.max(1);
    let behind = spec.behind.min(of - 1);
    let tiles = TILINGS.get((r, spec.n, spec.side, of, spec.seed), || {
        tiling(r, spec.n, spec.side, of, spec.seed).map(Arc::new)
    })?;
    let mut all = Opened::default();
    for t in tiles.iter() {
        if behind >= t.deep && !spec.lit {
            continue;
        }
        // Behind the ledge it's as open as in front, for light from the side.
        let come_in = match behind.cmp(&t.deep) {
            Ordering::Less => f64::from(behind) * t.step,
            Ordering::Equal => f64::from(behind) * t.step + LEDGE,
            Ordering::Greater => 0.0,
        };
        let inset = f64::from(spec.wall) / 2.0 + come_in;
        let face = std::slice::from_ref(&t.face);
        let wide = round(2.0 * inset);
        let opened = open_faces(face, wide, spec.corner, min_gap, HOLE_MIN, tol)?;
        all.holes.extend(opened.holes);
        all.solid.extend(opened.solid);
    }
    Ok(all)
}

/// How wide the ledge round a tile's opening is where light comes through
/// it, µm.
const LEDGE: f64 = 2_600.0;

/// Tiles alike: the same angle, the same distance from the middle, and where
/// they take turns, every other one.
#[derive(Default)]
struct Ring {
    corners: Vec<[P; 4]>,
    /// What the window leaves of them.
    faces: Vec<Face>,
}

/// The tiles in a window of radius `r`, each with its depth.
fn tiling(r: i32, n: u32, side: i32, of: u32, seed: u64) -> Result<Vec<Tile>, OpError> {
    let n = n.clamp(3, 12);
    let window: Shape = vec![flatten(&circle(0, 0, 2 * r, false), 5)];
    let mut tiles = Vec::new();
    for (kind, corners) in rhombs(n, f64::from(side), f64::from(r)) {
        let ring: Vec<Point> = corners
            .iter()
            .map(|p| Point::new(round(p.0), round(p.1)))
            .collect();
        let whole = corners.iter().all(|p| libm::hypot(p.0, p.1) < f64::from(r));
        let mut faces = vec![vec![ring]];
        if !whole {
            let most = total_area2(&faces);
            faces = boolean(&faces, std::slice::from_ref(&window), Bool::Intersect)?;
            // The rim takes what it leaves less than a third of.
            faces.retain(|f| total_area2(std::slice::from_ref(f)) * 3 >= most);
        }
        if !faces.is_empty() {
            tiles.push((kind, corners, faces));
        }
    }
    // Where there are few rings for so many layers, the tiles of each take
    // turns.
    let rings = |turns: bool| {
        let mut rings: BTreeMap<(i32, u32, bool), Ring> = BTreeMap::new();
        for (kind, corners, faces) in &tiles {
            let middle = (
                f64::midpoint(corners[0].0, corners[2].0),
                f64::midpoint(corners[0].1, corners[2].1),
            );
            let far = round(libm::hypot(middle.0, middle.1) / 100.0);
            let ring = rings.entry((far, *kind, turns && odd(middle, n)));
            let ring = ring.or_default();
            ring.corners.push(*corners);
            ring.faces.extend(faces.iter().map(|f| Face {
                outer: f.first().cloned().unwrap_or_default(),
                holes: Vec::new(),
            }));
        }
        rings
    };
    let mut all = rings(false);
    if all.len() < 3 * of as usize {
        all = rings(true);
    }
    let all: Vec<(f64, &Ring)> = all
        .iter()
        .map(|((_, kind, _), ring)| (inradius(n, *kind, side), ring))
        .collect();
    let parts: Vec<Part> = all
        .iter()
        .map(|(room, ring)| {
            let whole: i64 = ring.faces.iter().map(Face::area2).sum();
            #[expect(clippy::cast_precision_loss, reason = "µm² of a piece")]
            let whole = whole as f64 / 2.0;
            Part {
                shows: (1..=of)
                    .map(|deep| floors(*room, deep, of, whole))
                    .collect(),
                beside: (0..all.len())
                    .filter(|&k| !std::ptr::eq(all[k].1, *ring))
                    .filter(|&k| touch(&all[k].1.corners, &ring.corners, f64::from(side)))
                    .collect(),
            }
        })
        .collect();
    let dealt = deal(&parts, seed);
    let mut out = Vec::new();
    for ((room, ring), on) in all.iter().zip(dealt) {
        let deep = on.and_then(|l| u32::try_from(l).ok()).map_or(of, |l| l + 1);
        out.extend(ring.faces.iter().map(|f| Tile {
            face: f.clone(),
            deep,
            step: step(*room, deep),
        }));
    }
    Ok(out)
}

/// How much the layers behind the front one show, `of` in all, of `whole`
/// µm² of tiles open on `deep` of them whose sides are `room` from their
/// middles: a step round each and the floor. Nothing where there's no room.
fn floors(room: f64, deep: u32, of: u32, whole: f64) -> Vec<f64> {
    let step = step(room, deep);
    let open = |behind: u32| {
        let left = room - 1_250.0 - step * f64::from(behind);
        whole * libm::pow(left.max(0.0) / room, 2.0)
    };
    if room < 1_250.0 + FLOOR {
        return Vec::new();
    }
    let shown = |layer: u32| match layer.cmp(&deep) {
        Ordering::Less => open(layer - 1) - open(layer),
        Ordering::Equal => open(layer - 1),
        Ordering::Greater => 0.0,
    };
    (1..=of).map(shown).collect()
}

/// How far a floor's edge is from its middle at the least, µm.
const FLOOR: f64 = 2_600.0;

/// Whether a tile with its middle at `p` is one of the odd ones of its ring,
/// which is the same turned by 180°/n: every other one, two that mirror each
/// other alike.
fn odd(p: P, n: u32) -> bool {
    let at = libm::atan2(p.1, p.0) * f64::from(n) / core::f64::consts::PI;
    // The mirrors are at whole and at half turns: count from the other kind
    // than the one a tile lies on.
    let nearest = at.round();
    let k = if (at - nearest).abs() > 0.49 {
        at.floor()
    } else {
        nearest
    };
    k.rem_euclid(2.0) > 0.5
}

/// How far a rhomb's sides are from its middle, µm, by its kind.
fn inradius(n: u32, kind: u32, side: i32) -> f64 {
    let a = core::f64::consts::PI * f64::from(kind) / f64::from(n);
    f64::from(side) * libm::sin(a) / 2.0
}

/// How far a tile's walls come in on each layer, where it's open on `deep`
/// of them and its sides are `room` from its middle: less in a narrow tile,
/// so that its floor shows.
fn step(room: f64, deep: u32) -> f64 {
    ((room - 1_250.0 - FLOOR) / f64::from(deep.max(1))).clamp(0.0, 1_200.0)
}

/// Whether a tile of `a` has a side in common with one of `b`.
fn touch(a: &[[P; 4]], b: &[[P; 4]], side: f64) -> bool {
    let middles = |t: &[P; 4]| -> [P; 4] {
        core::array::from_fn(|i| {
            let (p, q) = (t[i], t[(i + 1) % 4]);
            (f64::midpoint(p.0, q.0), f64::midpoint(p.1, q.1))
        })
    };
    let b: Vec<P> = b.iter().flat_map(middles).collect();
    a.iter().flat_map(middles).any(|p| {
        b.iter()
            .any(|q| libm::hypot(p.0 - q.0, p.1 - q.1) < side / 100.0)
    })
}

/// The rhombs with sides `side` long that reach into a circle of radius `r`:
/// one for every crossing of two lines of the symmetric grid of `n`
/// families, with how many turns of 180°/n its sharp corner is.
fn rhombs(n: u32, side: f64, r: f64) -> Vec<(u32, [P; 4])> {
    let way = |k: u32| {
        let a = core::f64::consts::PI * f64::from(k) / f64::from(n);
        (libm::cos(a), libm::sin(a))
    };
    let ways: Vec<P> = (0..n).map(way).collect();
    // A tile lies about n/2 sides from the middle for every spacing its
    // crossing does.
    let reach = 2.0 * r / (f64::from(n) * side) + 2.0;
    #[expect(clippy::cast_possible_truncation, reason = "a few dozen lines")]
    let lines = reach.ceil() as i32;
    let mut out = Vec::new();
    for (j, a) in (0_u32..).zip(&ways) {
        for (k, b) in (0_u32..).zip(&ways).skip(1 + j as usize) {
            let det = a.0 * b.1 - a.1 * b.0;
            for (m, l) in (-lines..=lines).flat_map(|m| (-lines..=lines).map(move |l| (m, l))) {
                let (u, v) = (f64::from(m) + 0.5, f64::from(l) + 0.5);
                let x = ((u * b.1 - v * a.1) / det, (v * a.0 - u * b.0) / det);
                if libm::hypot(x.0, x.1) > reach {
                    continue;
                }
                // How many lines of each family lie between it and the middle.
                let mut at = (0.0, 0.0);
                for (i, e) in (0_u32..).zip(&ways) {
                    let across = if i == j {
                        f64::from(m)
                    } else if i == k {
                        f64::from(l)
                    } else {
                        (x.0 * e.0 + x.1 * e.1 - 0.5).ceil()
                    };
                    at = (at.0 + across * e.0, at.1 + across * e.1);
                }
                let corner = |p: f64, q: f64| {
                    (
                        side * (at.0 + p * a.0 + q * b.0),
                        side * (at.1 + p * a.1 + q * b.1),
                    )
                };
                let corners = [
                    corner(0.0, 0.0),
                    corner(1.0, 0.0),
                    corner(1.0, 1.0),
                    corner(0.0, 1.0),
                ];
                if corners.iter().any(|p| libm::hypot(p.0, p.1) < r) {
                    out.push(((k - j).min(n + j - k), corners));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::flatten::area2;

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

    /// A layer of a stack of `of` that shares a tiling of `n` directions.
    fn tiles(n: u32, behind: u32, of: u32) -> Tiles {
        Tiles {
            diameter: 260_000,
            rim: 18_000,
            n,
            side: 26_000,
            wall: 2_500,
            corner: 1_500,
            behind,
            of,
            lit: false,
            seed: 1,
        }
    }

    #[test]
    fn the_tiles_fill_the_window_once() {
        for n in 3..=12 {
            let all = tiling(112_000, n, 26_000, 4, 1).unwrap_or_else(|e| unreachable!("{e}"));
            let window = std::f64::consts::PI * 112_000.0 * 112_000.0;
            #[expect(clippy::cast_precision_loss, reason = "µm²")]
            let area = all.iter().map(|t| t.face.area2()).sum::<i64>() as f64 / 2.0;
            // But for the slivers left to the rim.
            assert!(
                (0.9..1.001).contains(&(area / window)),
                "{n}: {}",
                area / window
            );
            assert!(all.iter().all(|t| area2(&t.face.outer) > 0), "{n}");
            // As many points as twice the directions.
            let star = rhombs(n, 26_000.0, 112_000.0);
            let middle = |c: &[P; 4]| c.iter().any(|p| libm::hypot(p.0, p.1) < 1.0);
            let star = star.iter().filter(|(_, c)| middle(c));
            assert_eq!(star.count(), 2 * n as usize, "{n}");
        }
    }

    #[test]
    fn a_tile_is_open_down_to_its_floor_and_its_walls_come_in() {
        let window = vec![flatten(&circle(0, 0, 224_000, false), 10)];
        let mut before: Option<Vec<Shape>> = None;
        for behind in 0..5 {
            let open = relief(&tiles(5, behind, 5), 2_500, 10)
                .unwrap_or_else(|e| unreachable!("{e}"))
                .holes;
            let within = |a: &[Shape], b: &[Shape]| {
                boolean(a, b, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}"))
            };
            assert!(within(&open, std::slice::from_ref(&window)).is_empty());
            // Every hole lies in one of the layer in front of it.
            if let Some(front) = &before {
                assert!(open.len() <= front.len(), "{behind}");
                let out = ll_core::ops::total_area2(&within(&open, front)) / 2;
                assert!(out < 200_000, "{behind}: {out}");
            }
            before = Some(open);
        }
        // Lit from behind, the last layer has an opening for nearly every one.
        let lit = Tiles {
            lit: true,
            ..tiles(5, 4, 5)
        };
        let all = relief(&tiles(5, 0, 5), 2_500, 10).map(|o| o.holes.len());
        let lit = relief(&lit, 2_500, 10).map(|o| o.holes.len());
        let (Ok(all), Ok(lit)) = (all, lit) else {
            unreachable!("both are cut")
        };
        assert!(lit * 10 > all * 6, "{lit} of {all}");
    }
}
