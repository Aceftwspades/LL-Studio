//! `spectre`: the spectre, a chiral aperiodic monotile (Smith, Myers,
//! Kaplan and Goodman-Strauss, "A chiral aperiodic monotile", 2023): one
//! shape that tiles the plane, never with its mirror image, and only
//! without ever repeating (PLAN §4's tile sources, M3a).
//!
//! - **The polygon:** Tile(1, 1) of the hat's family Tile(a, b) (the hat
//!   is Tile(1, √3)): fourteen sides, all of length 1, each at a multiple
//!   of 30°. It is the hat's mirror image with its √3 sides shortened to 1
//!   (checked in the tests). Corner 10 is straight, as the hat's corner 3
//!   is: every side is one whole side of a neighbour.
//! - **The spectre:** each side bent into the same S, an arc out to its
//!   left and then one out to its right, the two halves a half-turn apart
//!   about the side's middle ([`bend`]). The side bent from either end is
//!   the same curve, so neighbours still meet along whole sides, but a
//!   mirror image fits nowhere: the spectre tiles alone, turned, never
//!   flipped. The bends keep every corner's angle.
//! - **Clusters:** the paper's substitution, with two kinds of cluster. A
//!   spectre cluster is eight clusters of the level below, seven spectre
//!   clusters and a mystic one; a mystic cluster is the same with its third
//!   place left empty. At the first level a spectre cluster is one spectre,
//!   and a mystic two: the second turned 30° on the first's corner 8. Each
//!   level places its eight by four key corners of the clusters below
//!   (corners 3, 5, 7 and 11 of a spectre, [`KEYS`]): each place is turned
//!   on from the last by 60°, 0° or −120° and moved so that one of its key
//!   corners meets one of the last place's ([`JOINS`]); then the cluster is
//!   mirrored. Four of the places' key corners are the new cluster's. Each
//!   level is about √(4 + √15) ≈ 2.8 times larger across.
//! - **The middle:** a cluster is deepest near the apex of the equilateral
//!   triangle on its key quadrilateral's first side, inside it. Every point
//!   within [`REACH`] of that side's length of the apex is in exactly one
//!   tile (checked in the tests to level 5).
//! - About one spectre in nine (1/(5 + √15) in the limit) is a mystic's
//!   turned one, at an odd multiple of 30° to the rest.
//!
//! Lengths are the side, y up.

type P = [f64; 2];
/// An affine map `[a, b, c, d, e, f]`: x′ = a·x + b·y + c, y′ = d·x + e·y + f.
type M = [f64; 6];

const IDENT: M = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
/// x ↦ −x.
const MIRROR: M = [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
/// The most levels built (level 5 holds about 35 000 spectres, a disc some
/// 250 sides across).
const MAX_LEVELS: usize = 5;
/// How far round a cluster's middle every point is covered, as a share of
/// its key quadrilateral's first side.
const REACH: f64 = 0.35;
/// The polygon's sides' directions, in steps of 30° anticlockwise from +x.
const SIDES: [i32; 14] = [0, -2, 1, 3, 0, 2, 5, 7, 4, 6, 6, 8, 11, 9];
/// A spectre's key corners.
const KEYS: [usize; 4] = [3, 5, 7, 11];
/// How a cluster's places after the first are found, each from the last:
/// `(turn, from, to)` turns it on by `turn` degrees and moves it so that
/// its key corner `to` meets the last place's key corner `from`.
const JOINS: [(i32, usize, usize); 7] = [
    (60, 3, 1),
    (0, 2, 0),
    (60, 3, 1),
    (60, 3, 1),
    (0, 2, 0),
    (60, 3, 1),
    (-120, 3, 3),
];
/// How far each half of a side bends, degrees: the angle between the side
/// and its arc where the arc leaves the side's end, or meets its middle.
pub const BEND: f64 = 40.0;
/// A curved spectre's arcs, two a side. [`bend`] cuts every side of one
/// spectre into the same number of points, so its outline splits evenly
/// into its arcs.
pub const ARCS: usize = 28;

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[1] * b[3],
        a[0] * b[1] + a[1] * b[4],
        a[0] * b[2] + a[1] * b[5] + a[2],
        a[3] * b[0] + a[4] * b[3],
        a[3] * b[1] + a[4] * b[4],
        a[3] * b[2] + a[4] * b[5] + a[5],
    ]
}

fn rot(a: f64) -> M {
    let (s, c) = (libm::sin(a), libm::cos(a));
    [c, -s, 0.0, s, c, 0.0]
}

fn trans(p: P) -> M {
    [1.0, 0.0, p[0], 0.0, 1.0, p[1]]
}

fn at(m: &M, p: P) -> P {
    [
        m[0] * p[0] + m[1] * p[1] + m[2],
        m[3] * p[0] + m[4] * p[1] + m[5],
    ]
}

/// The average of `pts`.
fn centre(pts: &[P]) -> P {
    #[expect(clippy::cast_precision_loss, reason = "a few hundred points")]
    let n = pts.len() as f64;
    [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

/// Tile(1, 1), the spectre's polygon (side 1): its corners, anticlockwise
/// from the origin. Corner 10 is straight.
#[must_use]
pub fn outline() -> [P; 14] {
    let mut out = [[0.0; 2]; 14];
    for (i, &dir) in SIDES[..13].iter().enumerate() {
        let a = f64::from(dir) * core::f64::consts::PI / 6.0;
        out[i + 1] = [out[i][0] + libm::cos(a), out[i][1] + libm::sin(a)];
    }
    out
}

/// One level of clusters: the places of its eight (from the key corners of
/// the level below) and its clusters' own key corners.
struct Level {
    places: [M; 8],
    keys: [P; 4],
}

/// The next level, from the key corners `keys` of the level below.
fn next(keys: &[P; 4]) -> Level {
    let mut places = [IDENT; 8];
    let mut turn = 0;
    for (i, &(by, from, to)) in JOINS.iter().enumerate() {
        turn += by;
        let r = rot(f64::from(turn).to_radians());
        let target = at(&places[i], keys[from]);
        let here = at(&r, keys[to]);
        places[i + 1] = mul(&trans(sub(target, here)), &r);
    }
    let places = places.map(|t| mul(&MIRROR, &t));
    let keys = [
        at(&places[6], keys[2]),
        at(&places[5], keys[1]),
        at(&places[3], keys[2]),
        at(&places[0], keys[1]),
    ];
    Level { places, keys }
}

/// Every tile of a cluster `levels.len()` levels deep (a mystic cluster if
/// `mystic`), placed by `top`: each tile's map, and whether it's a mystic's
/// turned spectre.
fn tiles(levels: &[Level], mystic: bool, top: &M) -> Vec<(M, bool)> {
    let turned = mul(&trans(outline()[8]), &rot(30f64.to_radians()));
    let mut out = Vec::new();
    let mut stack = vec![(levels.len(), mystic, *top)];
    while let Some((n, mystic, t)) = stack.pop() {
        if n == 0 {
            out.push((t, false));
            if mystic {
                out.push((mul(&t, &turned), true));
            }
            continue;
        }
        for (i, place) in levels[n - 1].places.iter().enumerate() {
            // A mystic cluster's third place is empty; every eighth is a
            // mystic cluster.
            if !(mystic && i == 2) {
                stack.push((n - 1, i == 7, mul(&t, place)));
            }
        }
    }
    out
}

/// A cluster's middle (the apex of the equilateral triangle on its key
/// quadrilateral's first side, inside it) and that side's length.
fn middle(keys: &[P; 4]) -> (P, f64) {
    let u = sub(keys[1], keys[0]);
    let w = sub(keys[2], keys[0]);
    let v = if u[0] * w[1] - u[1] * w[0] > 0.0 {
        [-u[1], u[0]]
    } else {
        [u[1], -u[0]]
    };
    let h = libm::sqrt(3.0) / 2.0;
    (
        add(keys[0], [0.5 * u[0] + h * v[0], 0.5 * u[1] + h * v[1]]),
        libm::hypot(u[0], u[1]),
    )
}

/// The levels of clusters needed to cover the disc of radius `r` round a
/// cluster's middle (at most [`MAX_LEVELS`]).
fn levels_for(r: f64) -> Vec<Level> {
    let shape = outline();
    let mut keys = KEYS.map(|k| shape[k]);
    let mut levels = Vec::new();
    loop {
        let level = next(&keys);
        keys = level.keys;
        levels.push(level);
        if REACH * middle(&keys).1 >= r || levels.len() == MAX_LEVELS {
            return levels;
        }
    }
}

/// The spectres (side 1) covering at least the disc of radius `r` round
/// the origin (up to about 125 sides; [`MAX_LEVELS`]), each as its
/// polygon's corners (anticlockwise, from [`outline`]'s first; every one
/// the same way round, none mirrored) and whether it's a mystic's turned
/// one. Spectres whose corners' average is more than `r` + 3 away are left
/// out: none of them reaches the disc.
#[must_use]
pub fn spectres(r: f64) -> Vec<(Vec<P>, bool)> {
    let levels = levels_for(r);
    let (mid, _) = middle(&levels[levels.len() - 1].keys);
    // Each level mirrors its tiles: after an odd number, mirror them back.
    let flip = if levels.len() % 2 == 1 { MIRROR } else { IDENT };
    let m = at(&flip, mid);
    let top = mul(&trans([-m[0], -m[1]]), &flip);
    let shape = outline();
    tiles(&levels, false, &top)
        .into_iter()
        .filter_map(|(t, turned)| {
            let pts: Vec<P> = shape.iter().map(|&p| at(&t, p)).collect();
            let c = centre(&pts);
            (libm::hypot(c[0], c[1]) <= r + 3.0).then_some((pts, turned))
        })
        .collect()
}

/// Side `p`→`q` of a spectre, bent into its S (see the module notes): the
/// points along it from `p`, up to but not including `q`, each half an arc
/// cut into equal steps whose chords stray no more than `tol` from it (at
/// least three steps, so the arcs can be fitted back exactly), every point
/// on its arc. The same points, bit for bit, as side `q`→`p`'s, the other
/// way round.
#[must_use]
pub fn bend(p: P, q: P, tol: f64) -> Vec<P> {
    if (q[0], q[1]) < (p[0], p[1]) {
        // Always from the lesser end, so both tiles get the same points.
        let mut v = bend(q, p, tol);
        v[0] = p;
        v[1..].reverse();
        return v;
    }
    let d = sub(q, p);
    let l = libm::hypot(d[0], d[1]);
    if l <= 0.0 {
        return vec![p];
    }
    // Left of the way along.
    let n = [-d[1] / l, d[0] / l];
    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let th = BEND.to_radians();
    let radius = l / 4.0 / libm::sin(th);
    let h = radius * libm::cos(th);
    // The first half bulges left, round a centre on its right; the second
    // bulges right, round one on its left.
    let c1 = [
        (p[0] + m[0]) / 2.0 - n[0] * h,
        (p[1] + m[1]) / 2.0 - n[1] * h,
    ];
    let c2 = [
        (m[0] + q[0]) / 2.0 + n[0] * h,
        (m[1] + q[1]) / 2.0 + n[1] * h,
    ];
    // A step's chord strays radius·(1 − cos(step/2)) from its arc.
    let half_step = libm::acos((1.0 - tol / radius).max(-1.0));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive count of a few hundred at most"
    )]
    let steps = (libm::ceil(th / half_step).max(3.0) as u32).min(1_000);
    let mut out = Vec::with_capacity(2 * steps as usize);
    for (c, from, sign) in [(c1, p, -1.0), (c2, m, 1.0)] {
        // Each arc from its start exactly (round its centre, it would be
        // off in the last bits).
        out.push(from);
        let v = sub(from, c);
        for k in 1..steps {
            let a = sign * 2.0 * th * f64::from(k) / f64::from(steps);
            let (s, co) = (libm::sin(a), libm::cos(a));
            out.push([c[0] + co * v[0] - s * v[1], c[1] + s * v[0] + co * v[1]]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A side by its ends, to the millionth.
    type Side = ((i64, i64), (i64, i64));

    fn area2(p: &[P]) -> f64 {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    }

    fn contains(poly: &[P], p: P) -> bool {
        let mut inside = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// The turn from each side to the next, whole degrees.
    #[expect(clippy::cast_possible_truncation, reason = "whole degrees")]
    fn turns(pts: &[P]) -> Vec<i64> {
        let n = pts.len();
        let side = |i: usize| sub(pts[(i + 1) % n], pts[i % n]);
        (0..n)
            .map(|i| {
                let (a, b) = (side(i), side(i + 1));
                let t = libm::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
                libm::round(t.to_degrees()) as i64
            })
            .collect()
    }

    #[test]
    fn the_spectres_polygon_is_the_hats_mirror_image_with_its_long_sides_shortened() {
        let s = outline();
        // Fourteen unit sides, closing, area 3 + 3√3.
        for i in 0..14 {
            let e = sub(s[(i + 1) % 14], s[i]);
            assert!((libm::hypot(e[0], e[1]) - 1.0).abs() < 1e-12, "side {i}");
        }
        assert!((area2(&s) / 2.0 - (3.0 + 3.0 * libm::sqrt(3.0))).abs() < 1e-12);
        // The hat mirrored (y ↦ −y, run backwards to stay anticlockwise),
        // each side made unit: the same turns, from some corner.
        let h = crate::hat::outline();
        let mut mirrored = vec![[0.0, 0.0]];
        for i in (0..14).rev() {
            let e = sub(h[(i + 1) % 14], h[i]);
            let l = libm::hypot(e[0], e[1]);
            let last = mirrored[mirrored.len() - 1];
            mirrored.push([last[0] - e[0] / l, last[1] + e[1] / l]);
        }
        mirrored.pop();
        let (a, b) = (turns(&s), turns(&mirrored));
        assert!(
            (0..14).any(|k| (0..14).all(|i| a[i] == b[(i + k) % 14])),
            "{a:?} vs {b:?}"
        );
        // Corner 10 is straight.
        assert_eq!(a[9], 0);
    }

    #[test]
    fn each_level_covers_the_disc_round_its_middle() {
        let shape = outline();
        let mut keys = KEYS.map(|k| shape[k]);
        let mut levels = Vec::new();
        for lev in 1..=MAX_LEVELS {
            let level = next(&keys);
            keys = level.keys;
            levels.push(level);
            let (mid, side) = middle(&keys);
            let r = REACH * side;
            let polys: Vec<Vec<P>> = tiles(&levels, false, &IDENT)
                .iter()
                .map(|(t, _)| shape.iter().map(|&p| at(t, p)).collect())
                .collect();
            let boxes: Vec<[f64; 4]> = polys
                .iter()
                .map(|q| {
                    q.iter()
                        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                            [
                                b[0].min(p[0]),
                                b[1].min(p[1]),
                                b[2].max(p[0]),
                                b[3].max(p[1]),
                            ]
                        })
                })
                .collect();
            // Every point of the disc in exactly one tile.
            for k in 0..600 {
                let (rad, th) = (
                    r * libm::sqrt(f64::from(k) / 600.0),
                    f64::from(k) * 2.399_963,
                );
                let p = [
                    mid[0] + rad * libm::cos(th) + 1e-4,
                    mid[1] + rad * libm::sin(th) + 2e-4,
                ];
                let n = polys
                    .iter()
                    .zip(&boxes)
                    .filter(|(q, b)| {
                        p[0] >= b[0]
                            && p[0] <= b[2]
                            && p[1] >= b[1]
                            && p[1] <= b[3]
                            && contains(q, p)
                    })
                    .count();
                assert_eq!(n, 1, "level {lev}: {p:?} in {n} tiles");
            }
        }
    }

    #[test]
    fn spectres_meet_edge_to_edge_all_one_way_round_one_in_nine_turned() {
        let all = spectres(60.0);
        // None mirrored: every one anticlockwise, its sides' turns the
        // polygon's own.
        let base = turns(&outline());
        for (pts, _) in &all {
            assert!(area2(pts) > 0.0);
            assert_eq!(turns(pts), base);
        }
        let turned = all.iter().filter(|t| t.1).count();
        #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
        let share = turned as f64 / all.len() as f64;
        let limit = 1.0 / (5.0 + libm::sqrt(15.0));
        assert!((share - limit).abs() < 0.02, "{share} vs {limit}");
        // No side run twice the same way; round the middle, every side met
        // by a neighbour's, the other way.
        #[expect(clippy::cast_possible_truncation, reason = "small coordinates")]
        let key = |p: P| {
            (
                libm::round(p[0] * 1e6) as i64,
                libm::round(p[1] * 1e6) as i64,
            )
        };
        let mut sides: BTreeMap<Side, usize> = BTreeMap::new();
        for (pts, _) in &all {
            for i in 0..14 {
                *sides
                    .entry((key(pts[i]), key(pts[(i + 1) % 14])))
                    .or_default() += 1;
            }
        }
        assert!(sides.values().all(|&n| n == 1));
        for (pts, _) in &all {
            let c = centre(pts);
            if libm::hypot(c[0], c[1]) < 50.0 {
                for i in 0..14 {
                    let back = (key(pts[(i + 1) % 14]), key(pts[i]));
                    assert!(sides.contains_key(&back), "an unmatched side at {c:?}");
                }
            }
        }
    }

    #[test]
    fn a_bent_side_is_one_s_the_same_from_either_end() {
        let (p, q) = ([0.3, -1.7], [2.9, 4.1]);
        let tol = 1e-3;
        let a = bend(p, q, tol);
        let b = bend(q, p, tol);
        // The same points, the other way round.
        let mut whole_a = a.clone();
        whole_a.push(q);
        let mut whole_b = b.clone();
        whole_b.push(p);
        whole_b.reverse();
        assert_eq!(whole_a.len(), whole_b.len());
        for (x, y) in whole_a.iter().zip(&whole_b) {
            assert_eq!(x.map(f64::to_bits), y.map(f64::to_bits));
        }
        // Out to the left by the sagitta, then as far to the right; through
        // the side's middle, with no kink there.
        let d = sub(q, p);
        let l = libm::hypot(d[0], d[1]);
        let off = |x: P| (d[0] * (x[1] - p[1]) - d[1] * (x[0] - p[0])) / l;
        let sag = l / 4.0 * libm::tan(BEND.to_radians() / 2.0);
        let max = whole_a.iter().map(|&x| off(x)).fold(f64::MIN, f64::max);
        let min = whole_a.iter().map(|&x| off(x)).fold(f64::MAX, f64::min);
        assert!(
            (max - sag).abs() < tol && (min + sag).abs() < tol,
            "{max} {min} {sag}"
        );
        let mid = whole_a.len() / 2;
        let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
        assert!(libm::hypot(whole_a[mid][0] - m[0], whole_a[mid][1] - m[1]) < 1e-12);
        let (u, v) = (
            sub(whole_a[mid], whole_a[mid - 1]),
            sub(whole_a[mid + 1], whole_a[mid]),
        );
        assert!((u[0] * v[1] - u[1] * v[0]).abs() < 1e-12 * l * l);
        // Every chord within `tol` of its arc.
        let steps = a.len() / 2;
        assert!(steps >= 3);
        let radius = l / 4.0 / libm::sin(BEND.to_radians());
        let chord = libm::hypot(whole_a[1][0] - whole_a[0][0], whole_a[1][1] - whole_a[0][1]);
        let stray = radius - libm::sqrt(radius * radius - chord * chord / 4.0);
        assert!(stray <= tol, "{stray}");
    }

    #[test]
    fn a_bent_spectre_keeps_its_area_and_never_crosses_itself() {
        let s = outline();
        let bent: Vec<P> = (0..14)
            .flat_map(|i| bend(s[i], s[(i + 1) % 14], 1e-3))
            .collect();
        assert!((area2(&bent) - area2(&s)).abs() < 1e-3 * area2(&s));
        let n = bent.len();
        let cross =
            |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        for i in 0..n {
            for j in i + 2..n {
                if (j + 1) % n == i {
                    continue;
                }
                let (a, b, c, d) = (bent[i], bent[(i + 1) % n], bent[j], bent[(j + 1) % n]);
                let hit =
                    cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0;
                assert!(!hit, "segments {i} and {j} cross");
            }
        }
    }
}
