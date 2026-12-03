//! `tiles`: tile sets that never repeat (PLAN §4's tile sources, §5.0's
//! tile sets, M3a): Penrose's P2 kites and darts and P3 rhombs, the hat
//! ([`crate::hat`]) and the spectre ([`crate::spectre`]), as whole tiles.
//!
//! - **Halves:** both tilings are made of Robinson triangles, golden
//!   triangles that pair with their mirror image into tiles. Two acute
//!   halves (36°, 72°, 72°) make a kite, joined along a long leg (its
//!   axis), or a thin rhomb, joined along the short base. Two obtuse halves
//!   (108°, 36°, 36°) make a dart, joined along a leg, or a thick rhomb,
//!   joined along the long base.
//! - **Deflation:** a sun of five kites (or a wheel of ten thin halves for
//!   the rhombs) is split again and again, each half into two or three
//!   halves φ times smaller, until the long edge is about the one asked
//!   for.
//!   - The kite and dart rules here are worked out from the tiles' angles
//!     (a kite becomes two kites and two half-darts, a dart one kite and
//!     two half-darts). A half-kite (head H, side S, tail T, the axis H–T)
//!     holds a whole new kite with its head at S: its sides P, 1/φ² of the
//!     way from H to S, and T, its tail Q, 1/φ of the way from H to T. The
//!     rest is the half-dart P·Q·H, its axis along the long edge's head
//!     end.
//!   - A half-dart (reflex corner R, wing W, tip T, the axis R–T) holds the
//!     half-kite T·P·R (P 1/φ of the way from T to W), on its axis, and the
//!     half-dart P·R·W, its axis along the long edge's wing end.
//!   - The half-darts on long edges pair across them: where a kite's long
//!     edge meets a dart's, its head meets the dart's wing, so both put
//!     theirs at that end. Short edges carry none.
//!   - The rhombs' rules are the lace's (`penrose`).
//! - **Tiles:** each half finds its mirror (same kind, same mirror side);
//!   a pair is a tile. Halves at the edge of the sun have none and are left
//!   out.
//! - **Hats:** one shape and its mirror image, fourteen corners, meeting
//!   edge to edge. Any size: the long edge is the one asked for, exactly.
//!   No matching arcs: the shape alone forces the pattern.
//! - **Spectres:** one shape, never mirrored, its fourteen equal sides bent
//!   into the same S, or left straight (the polygon Tile(1, 1), which tiles
//!   the same way if no tile is flipped). Any size: the side is the one
//!   asked for, exactly. A bent side is points on its two arcs, every chord
//!   within [`BEND_TOL`] of them, shared bit for bit by the tiles either
//!   side. No matching arcs.
//!
//! Lengths are µm, y down.

use std::collections::BTreeMap;

/// The golden ratio.
const PHI: f64 = 1.618_033_988_749_895;
/// How far a curved spectre's chords stray from its arcs at most, µm (the
/// cut files' arc fitting finds the arcs again within this).
pub const BEND_TOL: f64 = 10.0;

/// Which tiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiling {
    /// P2: kites and darts.
    KitesDarts,
    /// P3: thick and thin rhombs.
    Rhombs,
    /// Hats and mirrored hats: one aperiodic monotile.
    Hats,
    /// Spectres (and the mystics' turned ones): one aperiodic monotile,
    /// never mirrored.
    Spectres {
        /// Its sides bent into S curves (the spectre proper), or straight
        /// (Tile(1, 1)).
        curved: bool,
    },
}

/// A tile's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TileKind {
    /// A kite: corners 72°, 72°, 144°, 72°; two long edges and two short.
    Kite,
    /// A dart: corners 72°, 36°, 216°, 36°; two long edges and two short.
    Dart,
    /// A thick rhomb: 72° and 108°.
    Thick,
    /// A thin rhomb: 36° and 144°.
    Thin,
    /// A hat: eight kites, fourteen corners (one straight), sides 1 and √3
    /// short edges.
    Hat,
    /// A hat's mirror image (about one in eight).
    HatMirror,
    /// A spectre: fourteen equal sides, bent or straight.
    Spectre,
    /// A mystic's turned spectre, at an odd multiple of 30° to the rest
    /// (about one in nine).
    SpectreTurned,
}

/// One tile: its kind and its corners (four, or a hat's or straight
/// spectre's fourteen; a curved spectre's are the points along its bent
/// sides), anticlockwise (y up; that's clockwise in the cut files' y-down
/// frame), µm.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// What it is.
    pub kind: TileKind,
    /// Its corners.
    pub corners: Vec<[f64; 2]>,
}

impl Tile {
    /// Its area, µm².
    #[must_use]
    pub fn area(&self) -> f64 {
        let c = &self.corners;
        let n = c.len();
        let mut a = 0.0;
        for i in 0..n {
            let (p, q) = (c[i], c[(i + 1) % n]);
            a += p[0] * q[1] - q[0] * p[1];
        }
        (a / 2.0).abs()
    }

    /// The corner angles inside it, degrees, in corner order.
    #[must_use]
    pub fn angles(&self) -> Vec<f64> {
        let c = &self.corners;
        let n = c.len();
        let mut out = vec![0.0; n];
        for (i, o) in out.iter_mut().enumerate() {
            let (prev, p, next) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            let a = libm::atan2(prev[1] - p[1], prev[0] - p[0])
                - libm::atan2(next[1] - p[1], next[0] - p[0]);
            let mut deg = a.to_degrees();
            while deg < 0.0 {
                deg += 360.0;
            }
            *o = deg;
        }
        out
    }

    /// The matching arcs (long edge `long`), as polylines in 2° steps.
    /// Laid on a tiling they join into continuous curves, crossing every
    /// edge at the same point from both tiles (and, centred on an edge's
    /// end, square to it from both, so the curves run smooth):
    /// - Conway's on kites and darts: a kite's round its head (radius
    ///   `long`/φ, across the long edges) and round its tail (`long`/φ²,
    ///   across the short edges); a dart's round its tip (`long`/φ²) and
    ///   round its reflex corner (`long`/φ³).
    /// - Penrose's on rhombs (edge `long`), round the corners where the two
    ///   Robinson halves' bases end, `b` (corner 1) and `c` (corner 3): a
    ///   thin rhomb's two 144° corners both `long`/φ², a thick rhomb's 72°
    ///   corners `long`/φ at `b` and `long`/φ² at `c`. Worked out on the
    ///   tiling itself: the arcs round `b` (one colour on both rhombs)
    ///   must meet across each edge with radii summing to the edge, those
    ///   round `c` with equal radii; this is that family's golden pair.
    /// - None on hats or spectres.
    #[must_use]
    pub fn arcs(&self, long: f64) -> Vec<Vec<[f64; 2]>> {
        let a = self.angles();
        // The corner by its angle (the far one, opposite, is the other
        // arc's centre).
        let find = |deg: f64| a.iter().position(|&x| (x - deg).abs() < 1.0);
        let (near, far, r_near, r_far) = match self.kind {
            TileKind::Kite => match find(144.0) {
                Some(t) => ((t + 2) % 4, t, long / PHI, long / (PHI * PHI)),
                None => return Vec::new(),
            },
            TileKind::Dart => match find(216.0) {
                Some(r) => ((r + 2) % 4, r, long / (PHI * PHI), long / (PHI * PHI * PHI)),
                None => return Vec::new(),
            },
            TileKind::Thin => (1, 3, long / (PHI * PHI), long / (PHI * PHI)),
            TileKind::Thick => (1, 3, long / PHI, long / (PHI * PHI)),
            TileKind::Hat | TileKind::HatMirror | TileKind::Spectre | TileKind::SpectreTurned => {
                return Vec::new();
            }
        };
        let c = &self.corners;
        let arc = |k: usize, radius: f64| {
            // From the direction of the next corner round to the previous
            // one, the inside of the tile (corners run anticlockwise).
            let p = c[k];
            let (next, prev) = (c[(k + 1) % 4], c[(k + 3) % 4]);
            let from = libm::atan2(next[1] - p[1], next[0] - p[0]);
            let mut span = libm::atan2(prev[1] - p[1], prev[0] - p[0]) - from;
            while span < 0.0 {
                span += core::f64::consts::TAU;
            }
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few hundred steps"
            )]
            let steps = (span.to_degrees() / 2.0).ceil().max(1.0) as u32;
            (0..=steps)
                .map(|i| {
                    let t = from + span * f64::from(i) / f64::from(steps);
                    [p[0] + radius * libm::cos(t), p[1] + radius * libm::sin(t)]
                })
                .collect::<Vec<_>>()
        };
        vec![arc(near, r_near), arc(far, r_far)]
    }

    /// Whether `p` is inside it (its edges count as inside).
    #[must_use]
    pub fn contains(&self, p: [f64; 2]) -> bool {
        // Even-odd: a dart (or a hat) is concave.
        let c = &self.corners;
        let n = c.len();
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (c[i], c[(i + 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x {
                    inside = !inside;
                }
            }
        }
        inside
    }
}

type P = [f64; 2];

fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// A point as a key (to the µm).
#[expect(clippy::cast_possible_truncation, reason = "within a metre")]
fn key(p: P) -> (i64, i64) {
    (libm::round(p[0]) as i64, libm::round(p[1]) as i64)
}

/// A half: its kind (true: the acute one), its apex, its other two
/// corners `a` and `b`. Kites and darts mirror across apex–b (the axis);
/// rhombs across a–b (the base).
type Half = (bool, P, P, P);

/// A half's mirror line: its kind and the line's two ends (to the µm).
type MirrorKey = (bool, (i64, i64), (i64, i64));

/// Deflates kite and dart halves once.
fn deflate_p2(halves: Vec<Half>) -> Vec<Half> {
    let s = 1.0 / PHI;
    let mut out = Vec::with_capacity(halves.len() * 3);
    for (kite, apex, a, b) in halves {
        if kite {
            // Head H, side S, tail T.
            let (h, side, tail) = (apex, a, b);
            let p = lerp(h, side, s * s);
            let q = lerp(h, tail, s);
            out.push((true, side, p, q));
            out.push((true, side, tail, q));
            out.push((false, p, q, h));
        } else {
            // Reflex corner R, wing W, tip T.
            let (r, wing, tip) = (apex, a, b);
            let p = lerp(tip, wing, s);
            out.push((true, tip, p, r));
            out.push((false, p, r, wing));
        }
    }
    out
}

/// Deflates rhomb halves once (the lace's rules: `penrose`).
fn deflate_p3(halves: Vec<Half>) -> Vec<Half> {
    let s = 1.0 / PHI;
    let mut out = Vec::with_capacity(halves.len() * 3);
    for (thin, a, b, c) in halves {
        if thin {
            let p = lerp(a, b, s);
            out.push((true, c, p, b));
            out.push((false, p, c, a));
        } else {
            let q = lerp(b, a, s);
            let r = lerp(b, c, s);
            out.push((false, r, c, a));
            out.push((false, q, r, b));
            out.push((true, r, q, a));
        }
    }
    out
}

/// The tiles of `tiling` covering at least the disc of radius `r` (µm)
/// round the origin, with their long edge (a spectre's side) about `edge`
/// (µm; Penrose tilings step by φ, hats and spectres take any size), and
/// that long edge exactly.
#[must_use]
pub fn cover(tiling: Tiling, r: f64, edge: f64) -> (Vec<Tile>, f64) {
    match tiling {
        Tiling::KitesDarts => penrose_tiles(true, r, edge),
        Tiling::Rhombs => penrose_tiles(false, r, edge),
        Tiling::Hats => {
            // A hat's long edges are √3 short ones.
            let short = edge / libm::sqrt(3.0);
            let tiles = crate::hat::hats(r / short)
                .into_iter()
                .map(|(poly, mirrored)| Tile {
                    kind: if mirrored {
                        TileKind::HatMirror
                    } else {
                        TileKind::Hat
                    },
                    corners: poly.iter().map(|p| [p[0] * short, p[1] * short]).collect(),
                })
                .collect();
            (tiles, edge)
        }
        Tiling::Spectres { curved } => {
            let tiles = crate::spectre::spectres(r / edge)
                .into_iter()
                .map(|(poly, turned)| {
                    let c: Vec<P> = poly.iter().map(|p| [p[0] * edge, p[1] * edge]).collect();
                    let corners = if curved {
                        (0..c.len())
                            .flat_map(|i| {
                                crate::spectre::bend(c[i], c[(i + 1) % c.len()], BEND_TOL)
                            })
                            .collect()
                    } else {
                        c
                    };
                    Tile {
                        kind: if turned {
                            TileKind::SpectreTurned
                        } else {
                            TileKind::Spectre
                        },
                        corners,
                    }
                })
                .collect();
            (tiles, edge)
        }
    }
}

/// The Penrose tiles, kites and darts (or rhombs), covering at least the
/// disc of radius `r` (µm) round the origin, with their long edge about
/// `edge` (µm; the deflation steps by φ), and that long edge exactly.
fn penrose_tiles(kites: bool, r: f64, edge: f64) -> (Vec<Tile>, f64) {
    let ang = |k: f64| k * core::f64::consts::PI / 180.0;
    let dir = |deg: f64| [libm::cos(ang(deg)), libm::sin(ang(deg))];
    // The start: big enough that its ragged rim (halves without mirrors)
    // stays outside the disc.
    let big = r / libm::cos(ang(18.0)) + 3.0 * edge;
    let mut halves: Vec<Half> = Vec::new();
    if kites {
        // A sun: five kites, heads at the centre, one pointing up.
        for k in 0..5 {
            let th = 90.0 + 72.0 * f64::from(k);
            let tail = dir(th).map(|c| c * big);
            for side in [th - 36.0, th + 36.0] {
                halves.push((true, [0.0, 0.0], dir(side).map(|c| c * big), tail));
            }
        }
    } else {
        // The lace's wheel of ten thin halves, mirrored in turn.
        for i in 0..10 {
            let (b, c) = (18.0 * f64::from(2 * i - 1), 18.0 * f64::from(2 * i + 1));
            let (mut pb, mut pc) = (dir(b).map(|v| v * big), dir(c).map(|v| v * big));
            if i % 2 == 0 {
                core::mem::swap(&mut pb, &mut pc);
            }
            halves.push((true, [0.0, 0.0], pb, pc));
        }
    }
    // The long edge now: the sun's kites' sides; the wheel's legs.
    let mut len = big;
    while len / PHI >= edge * 0.8 {
        len /= PHI;
        halves = if kites {
            deflate_p2(halves)
        } else {
            deflate_p3(halves)
        };
    }
    // Mirrors: kites and darts across apex–b, rhombs across a–b.
    let mut pairs: BTreeMap<MirrorKey, Vec<Half>> = BTreeMap::new();
    for h in halves {
        let (k1, k2) = if kites {
            (key(h.1), key(h.3))
        } else {
            let (x, y) = (key(h.2), key(h.3));
            if x <= y { (x, y) } else { (y, x) }
        };
        pairs.entry((h.0, k1, k2)).or_default().push(h);
    }
    let mut tiles = Vec::new();
    for ((acute, _, _), hs) in pairs {
        let [h1, h2] = hs.as_slice() else {
            continue; // at the rim
        };
        let (kind, corners) = match (kites, acute) {
            // Apex, one half's a, b, the other's a.
            (true, true) => (TileKind::Kite, vec![h1.1, h1.2, h1.3, h2.2]),
            (true, false) => (TileKind::Dart, vec![h1.1, h1.2, h1.3, h2.2]),
            // One apex, b, the other apex, c… round the shared base.
            (false, true) => (TileKind::Thin, vec![h1.1, h1.2, h2.1, h1.3]),
            (false, false) => (TileKind::Thick, vec![h1.1, h1.2, h2.1, h1.3]),
        };
        let mut t = Tile { kind, corners };
        // Anticlockwise (y up). A rhomb turns by swapping its apexes, so `b`
        // stays corner 1 and `c` corner 3 (its arcs need them).
        let c = &t.corners;
        let signed: f64 = (0..4)
            .map(|i| c[i][0] * c[(i + 1) % 4][1] - c[(i + 1) % 4][0] * c[i][1])
            .sum();
        if signed < 0.0 {
            if !kites {
                t.corners.swap(0, 2);
            } else {
                t.corners.reverse();
            }
        }
        tiles.push(t);
    }
    (tiles, len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(a: P, b: P) -> f64 {
        libm::hypot(a[0] - b[0], a[1] - b[1])
    }

    /// The corner angles, degrees, inside the tile (a dart's reflex corner
    /// over 180°).
    fn angles(t: &Tile) -> [f64; 4] {
        let c = &t.corners;
        assert_eq!(c.len(), 4);
        let mut out = [0.0; 4];
        for i in 0..4 {
            let (prev, p, next) = (c[(i + 3) % 4], c[i], c[(i + 1) % 4]);
            let (u, v) = (
                [prev[0] - p[0], prev[1] - p[1]],
                [next[0] - p[0], next[1] - p[1]],
            );
            // Anticlockwise: from next round to prev, inside.
            let a = libm::atan2(u[1], u[0]) - libm::atan2(v[1], v[0]);
            let mut deg = a.to_degrees();
            while deg < 0.0 {
                deg += 360.0;
            }
            out[i] = deg;
        }
        out
    }

    #[test]
    fn kites_and_darts_are_true_to_shape_and_fill_the_disc() {
        let (tiles, long) = cover(Tiling::KitesDarts, 150_000.0, 30_000.0);
        assert!((long - 30_000.0).abs() < 0.25 * 30_000.0, "{long}");
        let short = long / PHI;
        let (mut kites, mut darts) = (0, 0);
        for t in &tiles {
            // Two long edges, two short, in order.
            let e: Vec<f64> = (0..4)
                .map(|i| dist(t.corners[i], t.corners[(i + 1) % 4]))
                .collect();
            let longs = e.iter().filter(|&&x| (x - long).abs() < 2.0).count();
            let shorts = e.iter().filter(|&&x| (x - short).abs() < 2.0).count();
            assert_eq!((longs, shorts), (2, 2), "{:?} {e:?}", t.kind);
            let mut a = angles(t);
            a.sort_by(f64::total_cmp);
            let want: [f64; 4] = match t.kind {
                TileKind::Kite => {
                    kites += 1;
                    [72.0, 72.0, 72.0, 144.0]
                }
                TileKind::Dart => {
                    darts += 1;
                    [36.0, 36.0, 72.0, 216.0]
                }
                _ => panic!("{:?}", t.kind),
            };
            assert!(
                a.iter().zip(want).all(|(x, y)| (x - y).abs() < 0.01),
                "{:?} {a:?}",
                t.kind
            );
        }
        // Kites outnumber darts by about φ.
        let ratio = f64::from(kites) / f64::from(darts);
        assert!((ratio - PHI).abs() < 0.12, "{kites} kites, {darts} darts");
        // Every point of the disc in exactly one tile.
        for k in 0..400 {
            let (rad, th) = (
                140_000.0 * libm::sqrt(f64::from(k) / 400.0),
                f64::from(k) * 2.399_963,
            );
            let p = [rad * libm::cos(th) + 0.37, rad * libm::sin(th) + 0.71];
            let n = tiles.iter().filter(|t| t.contains(p)).count();
            assert_eq!(n, 1, "{p:?} in {n} tiles");
        }
    }

    #[test]
    fn the_matching_arcs_cross_every_shared_edge_at_one_point() {
        for tiling in [Tiling::KitesDarts, Tiling::Rhombs] {
            let (tiles, long) = cover(tiling, 150_000.0, 30_000.0);
            // Each tile's arc ends, on its edges (to 2 µm).
            #[expect(clippy::cast_possible_truncation, reason = "a test, within a metre")]
            let key = |p: P| {
                (
                    libm::round(p[0] / 2.0) as i64,
                    libm::round(p[1] / 2.0) as i64,
                )
            };
            let edge_key = |a: P, b: P| {
                let (x, y) = (key(a), key(b));
                if x <= y { (x, y) } else { (y, x) }
            };
            type Ends = BTreeMap<((i64, i64), (i64, i64)), Vec<Vec<(i64, i64)>>>;
            let mut ends: Ends = BTreeMap::new();
            for t in &tiles {
                let arcs = t.arcs(long);
                assert_eq!(arcs.len(), 2);
                for e in 0..4 {
                    let (a, b) = (t.corners[e], t.corners[(e + 1) % 4]);
                    let mut on: Vec<(i64, i64)> = Vec::new();
                    for arc in &arcs {
                        for &p in [arc[0], arc[arc.len() - 1]].iter() {
                            // On the segment a–b?
                            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                            let len = libm::hypot(dx, dy);
                            let cross = ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len;
                            let along = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len;
                            if cross < 1.0 && along > 1.0 && along < len - 1.0 {
                                on.push(key(p));
                            }
                        }
                    }
                    on.sort_unstable();
                    ends.entry(edge_key(a, b)).or_default().push(on);
                }
            }
            // Every arc crosses each edge once…
            let mut shared = 0;
            for (e, sides) in &ends {
                assert!(
                    sides.iter().all(|s| s.len() == 1),
                    "{tiling:?}: {e:?}: {sides:?}"
                );
                // …and where two tiles share it, at the same point.
                if let [x, y] = &sides[..] {
                    assert_eq!(x, y, "{tiling:?}: the arcs break at {e:?}");
                    shared += 1;
                }
            }
            assert!(shared > 100, "{tiling:?}: {shared}");
        }
    }

    #[test]
    fn hats_are_true_to_size_meet_edge_to_edge_and_fill_the_disc() {
        let (tiles, long) = cover(Tiling::Hats, 140_000.0, 20_000.0);
        assert!((long - 20_000.0).abs() < 1e-9, "a hat takes any size");
        let short = long / libm::sqrt(3.0);
        let (mut hats, mut mirrored) = (0, 0);
        #[expect(clippy::cast_possible_truncation, reason = "a test, within a metre")]
        let key = |p: P| (libm::round(p[0]) as i64, libm::round(p[1]) as i64);
        type Uses = BTreeMap<((i64, i64), (i64, i64)), usize>;
        let mut edges: Uses = BTreeMap::new();
        for t in &tiles {
            assert_eq!(t.corners.len(), 14);
            match t.kind {
                TileKind::Hat => hats += 1,
                TileKind::HatMirror => mirrored += 1,
                k => panic!("{k:?}"),
            }
            // Eight kites of area √3 short edges², sides 1 and √3.
            let kites = t.area() / (libm::sqrt(3.0) * short * short);
            assert!((kites - 8.0).abs() < 1e-6, "{kites}");
            for i in 0..14 {
                let (a, b) = (t.corners[i], t.corners[(i + 1) % 14]);
                let l = dist(a, b) / short;
                assert!(
                    (l - 1.0).abs() < 1e-6 || (l - libm::sqrt(3.0)).abs() < 1e-6,
                    "{l}"
                );
                let (x, y) = (key(a), key(b));
                *edges
                    .entry(if x <= y { (x, y) } else { (y, x) })
                    .or_default() += 1;
            }
            // Anticlockwise, mirrored or not.
            let c = &t.corners;
            let signed: f64 = (0..14)
                .map(|i| c[i][0] * c[(i + 1) % 14][1] - c[(i + 1) % 14][0] * c[i][1])
                .sum();
            assert!(signed > 0.0);
        }
        assert!(
            mirrored * 5 < hats && mirrored * 12 > hats,
            "{hats} hats, {mirrored} mirrored"
        );
        // Edge to edge: every side shared whole, or on the patch's rim.
        assert!(edges.values().all(|&n| n <= 2));
        let shared = edges.values().filter(|&&n| n == 2).count();
        assert!(shared > edges.len() / 2, "{shared} of {}", edges.len());
        for k in 0..400 {
            let (rad, th) = (
                135_000.0 * libm::sqrt(f64::from(k) / 400.0),
                f64::from(k) * 2.399_963,
            );
            let p = [rad * libm::cos(th) + 0.37, rad * libm::sin(th) + 0.71];
            let n = tiles.iter().filter(|t| t.contains(p)).count();
            assert_eq!(n, 1, "{p:?} in {n} tiles");
        }
        assert!(tiles.iter().all(|t| t.arcs(long).is_empty()));
    }

    #[test]
    fn spectres_are_true_to_size_meet_edge_to_edge_and_fill_the_disc() {
        #[expect(clippy::cast_possible_truncation, reason = "a test, within a metre")]
        let key = |p: P| (libm::round(p[0]) as i64, libm::round(p[1]) as i64);
        type Uses = BTreeMap<((i64, i64), (i64, i64)), usize>;
        for curved in [false, true] {
            let (tiles, side) = cover(Tiling::Spectres { curved }, 120_000.0, 12_000.0);
            assert!((side - 12_000.0).abs() < 1e-9, "a spectre takes any size");
            let (mut plain, mut turned) = (0, 0);
            let mut edges: Uses = BTreeMap::new();
            for t in &tiles {
                match t.kind {
                    TileKind::Spectre => plain += 1,
                    TileKind::SpectreTurned => turned += 1,
                    k => panic!("{k:?}"),
                }
                // Area 3 + 3√3 sides², the bends' bulges and dents alike.
                let a = t.area() / (side * side);
                assert!((a - (3.0 + 3.0 * libm::sqrt(3.0))).abs() < 1e-6, "{a}");
                let n = t.corners.len();
                if curved {
                    // Two arcs a side, three steps each at least.
                    assert!(n >= 14 * 6 && n % 28 == 0, "{n}");
                } else {
                    assert_eq!(n, 14);
                }
                for i in 0..n {
                    let (x, y) = (key(t.corners[i]), key(t.corners[(i + 1) % n]));
                    *edges
                        .entry(if x <= y { (x, y) } else { (y, x) })
                        .or_default() += 1;
                }
                let c = &t.corners;
                let signed: f64 = (0..n)
                    .map(|i| c[i][0] * c[(i + 1) % n][1] - c[(i + 1) % n][0] * c[i][1])
                    .sum();
                assert!(signed > 0.0);
            }
            assert!(
                turned * 6 < plain && turned * 12 > plain,
                "{plain} spectres, {turned} turned"
            );
            // Edge to edge, bent or not: every piece of a side shared whole,
            // or on the patch's rim.
            assert!(edges.values().all(|&n| n <= 2));
            let shared = edges.values().filter(|&&n| n == 2).count();
            assert!(shared > edges.len() / 2, "{shared} of {}", edges.len());
            for k in 0..400 {
                let (rad, th) = (
                    115_000.0 * libm::sqrt(f64::from(k) / 400.0),
                    f64::from(k) * 2.399_963,
                );
                let p = [rad * libm::cos(th) + 0.37, rad * libm::sin(th) + 0.71];
                let n = tiles.iter().filter(|t| t.contains(p)).count();
                assert_eq!(n, 1, "{p:?} in {n} tiles");
            }
            assert!(tiles.iter().all(|t| t.arcs(side).is_empty()));
        }
    }

    #[test]
    fn rhombs_are_true_to_shape_and_fill_the_disc() {
        let (tiles, long) = cover(Tiling::Rhombs, 120_000.0, 25_000.0);
        let (mut thick, mut thin) = (0, 0);
        for t in &tiles {
            // Four equal edges.
            assert!(
                (0..4).all(|i| (dist(t.corners[i], t.corners[(i + 1) % 4]) - long).abs() < 2.0)
            );
            let mut a = angles(t);
            a.sort_by(f64::total_cmp);
            let want: [f64; 4] = match t.kind {
                TileKind::Thick => {
                    thick += 1;
                    [72.0, 72.0, 108.0, 108.0]
                }
                TileKind::Thin => {
                    thin += 1;
                    [36.0, 36.0, 144.0, 144.0]
                }
                _ => panic!("{:?}", t.kind),
            };
            assert!(
                a.iter().zip(want).all(|(x, y)| (x - y).abs() < 0.01),
                "{:?} {a:?}",
                t.kind
            );
        }
        let ratio = f64::from(thick) / f64::from(thin);
        assert!((ratio - PHI).abs() < 0.15, "{thick} thick, {thin} thin");
        for k in 0..400 {
            let (rad, th) = (
                110_000.0 * libm::sqrt(f64::from(k) / 400.0),
                f64::from(k) * 2.399_963,
            );
            let p = [rad * libm::cos(th) + 0.37, rad * libm::sin(th) + 0.71];
            let n = tiles.iter().filter(|t| t.contains(p)).count();
            assert_eq!(n, 1, "{p:?} in {n} tiles");
        }
    }
}
