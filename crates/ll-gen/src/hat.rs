//! `hat`: the hat, an aperiodic monotile (Smith, Myers, Kaplan and
//! Goodman-Strauss, "An aperiodic monotile", 2023): one polygon that
//! tiles the plane, with its mirror image, but only without ever repeating
//! (PLAN §4's tile sources, M3a).
//!
//! - **The hat:** eight kites of the grid that splits each hexagon of a
//!   hexagonal grid into six (kites with sides 1 and √3, corners 60°, 90°,
//!   120°, 90°). Its fourteen corners here are hatviz's thirteen plus the
//!   middle of its one side two short edges long, so every side is one kite
//!   edge and hats meet edge to edge (no corner of one in the middle of
//!   another's side).
//! - **Metatiles:** the paper's four, H, T, P and F, are clusters of hats:
//!   four, one, two and two, one of H's four mirrored. Each level of
//!   supertiles is built from the last by placing 29 of them edge to edge
//!   ([`RULES`]) and reading off the new outlines. Each level is about φ²
//!   larger across. Level n's H, its outline's centre at the origin, is cut
//!   down to the hats near the disc asked for; its outline's inradius
//!   bounds the disc its hats cover (checked in the tests).
//! - About one hat in eight is mirrored (1/(1 + φ⁴) in the limit).
//!
//! The metatile construction is ported from Craig S. Kaplan's hatviz
//! (<https://github.com/isohedral/hatviz>), under the BSD 3-Clause
//! License, Copyright (c) 2023, Craig S. Kaplan. The licence text that goes
//! with this file is in `assets/licenses/hatviz-BSD-3-Clause.txt`.
//!
//! Lengths are the hat's short edge, y up.

type P = [f64; 2];
/// An affine map `[a, b, c, d, e, f]`: x′ = a·x + b·y + c, y′ = d·x + e·y + f.
type M = [f64; 6];

/// √3/2.
const HR3: f64 = 0.866_025_403_784_438_6;
const IDENT: M = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
/// The most levels built (level 5 holds about 54 000 hats, a disc some 350
/// short edges across).
const MAX_LEVELS: usize = 5;

fn hex(x: f64, y: f64) -> P {
    [x + 0.5 * y, HR3 * y]
}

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

fn inv(t: &M) -> M {
    let det = t[0] * t[4] - t[1] * t[3];
    [
        t[4] / det,
        -t[1] / det,
        (t[1] * t[5] - t[2] * t[4]) / det,
        -t[3] / det,
        t[0] / det,
        (t[2] * t[3] - t[0] * t[5]) / det,
    ]
}

fn rot(a: f64) -> M {
    let (s, c) = (libm::sin(a), libm::cos(a));
    [c, -s, 0.0, s, c, 0.0]
}

fn trans(p: P) -> M {
    [1.0, 0.0, p[0], 0.0, 1.0, p[1]]
}

/// The turn by `a` about `p`.
fn rot_about(p: P, a: f64) -> M {
    mul(&trans(p), &mul(&rot(a), &trans([-p[0], -p[1]])))
}

fn at(m: &M, p: P) -> P {
    [
        m[0] * p[0] + m[1] * p[1] + m[2],
        m[3] * p[0] + m[4] * p[1] + m[5],
    ]
}

/// The similarity taking the unit interval to `p`→`q`.
fn seg(p: P, q: P) -> M {
    [
        q[0] - p[0],
        p[1] - q[1],
        p[0],
        q[1] - p[1],
        q[0] - p[0],
        p[1],
    ]
}

/// The similarity taking `p1`→`q1` to `p2`→`q2`.
fn match_two(p1: P, q1: P, p2: P, q2: P) -> M {
    mul(&seg(p2, q2), &inv(&seg(p1, q1)))
}

/// Where the lines `p1`–`q1` and `p2`–`q2` cross.
fn meet(p1: P, q1: P, p2: P, q2: P) -> P {
    let d = (q2[1] - p2[1]) * (q1[0] - p1[0]) - (q2[0] - p2[0]) * (q1[1] - p1[1]);
    let u = ((q2[0] - p2[0]) * (p1[1] - p2[1]) - (q2[1] - p2[1]) * (p1[0] - p2[0])) / d;
    [p1[0] + u * (q1[0] - p1[0]), p1[1] + u * (q1[1] - p1[1])]
}

/// hatviz's thirteen corners (the metatiles are built on these).
fn hat13() -> [P; 13] {
    [
        hex(0.0, 0.0),
        hex(-1.0, -1.0),
        hex(0.0, -2.0),
        hex(2.0, -2.0),
        hex(2.0, -1.0),
        hex(4.0, -2.0),
        hex(5.0, -1.0),
        hex(4.0, 0.0),
        hex(3.0, 0.0),
        hex(2.0, 2.0),
        hex(0.0, 3.0),
        hex(0.0, 2.0),
        hex(-1.0, 2.0),
    ]
}

/// The hat (short edge 1), anticlockwise: fourteen corners, every side one
/// kite edge (1 or √3; corner 3 halves the side two short edges long, a
/// straight corner).
#[must_use]
pub fn outline() -> [P; 14] {
    let h = hat13();
    [
        h[0],
        h[1],
        h[2],
        hex(1.0, -2.0),
        h[3],
        h[4],
        h[5],
        h[6],
        h[7],
        h[8],
        h[9],
        h[10],
        h[11],
        h[12],
    ]
}

/// A metatile's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    H,
    T,
    P,
    F,
}

/// A metatile's child: a hat, or a metatile of the level below.
#[derive(Clone, Copy, Debug)]
enum Child {
    Hat,
    Meta(usize),
}

/// One placement rule: `(i, j, two, kind, m)` (see [`RULES`]).
type Rule = (usize, usize, Option<(usize, usize)>, Kind, usize);

/// A metatile: its outline and its children, each placed by a map.
struct Meta {
    shape: Vec<P>,
    children: Vec<(M, Child)>,
}

/// How each of a patch's 29 metatiles is placed, after the first (an H at
/// the origin): `(i, j, two, kind, m)` puts the new metatile's edge `m`
/// (its corners `m`, `m + 1`) on child `i`'s edge `j`, reversed; or, with
/// `two = Some((k, l))`, from child `k`'s corner `l` to child `i`'s corner
/// `j`. hatviz's table, verbatim.
const RULES: [Rule; 28] = [
    (0, 0, None, Kind::P, 2),
    (1, 0, None, Kind::H, 2),
    (2, 0, None, Kind::P, 2),
    (3, 0, None, Kind::H, 2),
    (4, 4, None, Kind::P, 2),
    (0, 4, None, Kind::F, 3),
    (2, 4, None, Kind::F, 3),
    (4, 1, Some((3, 2)), Kind::F, 0),
    (8, 3, None, Kind::H, 0),
    (9, 2, None, Kind::P, 0),
    (10, 2, None, Kind::H, 0),
    (11, 4, None, Kind::P, 2),
    (12, 0, None, Kind::H, 2),
    (13, 0, None, Kind::F, 3),
    (14, 2, None, Kind::F, 1),
    (15, 3, None, Kind::H, 4),
    (8, 2, None, Kind::F, 1),
    (17, 3, None, Kind::H, 0),
    (18, 2, None, Kind::P, 0),
    (19, 2, None, Kind::H, 2),
    (20, 4, None, Kind::F, 3),
    (20, 0, None, Kind::P, 2),
    (22, 0, None, Kind::H, 2),
    (23, 4, None, Kind::F, 3),
    (23, 0, None, Kind::F, 3),
    (16, 0, None, Kind::P, 2),
    (9, 4, Some((0, 2)), Kind::T, 2),
    (4, 0, None, Kind::F, 3),
];

/// Every metatile built, by index.
struct Arena(Vec<Meta>);

impl Arena {
    fn push(&mut self, m: Meta) -> usize {
        self.0.push(m);
        self.0.len() - 1
    }

    /// Corner `i` of metatile `meta`'s child `n` (a metatile), placed.
    fn corner(&self, meta: usize, n: usize, i: usize) -> P {
        let (t, c) = self.0[meta].children[n];
        match c {
            Child::Meta(k) => at(&t, self.0[k].shape[i]),
            Child::Hat => at(&t, hat13()[i]),
        }
    }

    /// The four first metatiles, `[H, T, P, F]`, from hats.
    fn first(&mut self) -> [usize; 4] {
        let h = hat13();
        let ho = vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.5, HR3],
            [2.5, 5.0 * HR3],
            [1.5, 5.0 * HR3],
            [-0.5, HR3],
        ];
        let mirrored = mul(
            &trans([2.5, HR3]),
            &mul(
                &[-0.5, -HR3, 0.0, HR3, -0.5, 0.0],
                &[0.5, 0.0, 0.0, 0.0, -0.5, 0.0],
            ),
        );
        let hm = Meta {
            children: vec![
                (match_two(h[5], h[7], ho[5], ho[0]), Child::Hat),
                (match_two(h[9], h[11], ho[1], ho[2]), Child::Hat),
                (match_two(h[5], h[7], ho[3], ho[4]), Child::Hat),
                (mirrored, Child::Hat),
            ],
            shape: ho,
        };
        let tm = Meta {
            shape: vec![[0.0, 0.0], [3.0, 0.0], [1.5, 3.0 * HR3]],
            children: vec![([0.5, 0.0, 0.5, 0.0, 0.5, HR3], Child::Hat)],
        };
        // P and F hold the same two hats.
        let pair = || {
            vec![
                ([0.5, 0.0, 1.5, 0.0, 0.5, HR3], Child::Hat),
                (
                    mul(
                        &trans([0.0, 2.0 * HR3]),
                        &mul(
                            &[0.5, HR3, 0.0, -HR3, 0.5, 0.0],
                            &[0.5, 0.0, 0.0, 0.0, 0.5, 0.0],
                        ),
                    ),
                    Child::Hat,
                ),
            ]
        };
        let pm = Meta {
            shape: vec![[0.0, 0.0], [4.0, 0.0], [3.0, 2.0 * HR3], [-1.0, 2.0 * HR3]],
            children: pair(),
        };
        let fm = Meta {
            shape: vec![
                [0.0, 0.0],
                [3.0, 0.0],
                [3.5, HR3],
                [3.0, 2.0 * HR3],
                [-1.0, 2.0 * HR3],
            ],
            children: pair(),
        };
        [self.push(hm), self.push(tm), self.push(pm), self.push(fm)]
    }

    /// The patch of 29 metatiles round an H.
    fn patch(&mut self, [h, t, p, f]: [usize; 4]) -> usize {
        let of = |k: Kind| match k {
            Kind::H => h,
            Kind::T => t,
            Kind::P => p,
            Kind::F => f,
        };
        let me = self.push(Meta {
            shape: Vec::new(),
            children: vec![(IDENT, Child::Meta(h))],
        });
        for &(i, j, two, kind, m) in &RULES {
            let (pp, qq) = match two {
                None => {
                    let Child::Meta(k) = self.0[me].children[i].1 else {
                        unreachable!("a patch holds metatiles")
                    };
                    let n = self.0[k].shape.len();
                    (self.corner(me, i, (j + 1) % n), self.corner(me, i, j))
                }
                Some((k, l)) => (self.corner(me, k, l), self.corner(me, i, j)),
            };
            let new = of(kind);
            let poly = &self.0[new].shape;
            let n = poly.len();
            let t = match_two(poly[m], poly[(m + 1) % n], pp, qq);
            self.0[me].children.push((t, Child::Meta(new)));
        }
        me
    }

    /// The next level's `[H, T, P, F]`, read off a patch.
    fn next(&mut self, patch: usize) -> [usize; 4] {
        let c = |a: &Self, n: usize, i: usize| a.corner(patch, n, i);
        let bps1 = c(self, 8, 2);
        let bps2 = c(self, 21, 2);
        let rbps = at(&rot_about(bps1, -2.0 * core::f64::consts::PI / 3.0), bps2);
        let p72 = c(self, 7, 2);
        let p252 = c(self, 25, 2);
        let p62 = c(self, 6, 2);
        let llc = meet(bps1, rbps, p62, p72);
        let sixth = rot(-core::f64::consts::PI / 3.0);
        let mut w = sub(p62, llc);
        let mut ho = vec![llc, bps1];
        w = at(&sixth, w);
        ho.push(add(ho[1], w));
        ho.push(c(self, 14, 2));
        w = at(&sixth, w);
        ho.push(sub(ho[3], w));
        ho.push(p62);
        let kids = |a: &Self, list: &[usize]| -> Vec<(M, Child)> {
            list.iter().map(|&k| a.0[patch].children[k]).collect()
        };
        let hm = Meta {
            children: kids(self, &[0, 9, 16, 27, 26, 6, 1, 8, 10, 15]),
            shape: ho.clone(),
        };
        let pm = Meta {
            shape: vec![p72, add(p72, sub(bps1, llc)), bps1, llc],
            children: kids(self, &[7, 2, 3, 4, 28]),
        };
        let fm = Meta {
            shape: vec![
                bps2,
                c(self, 24, 2),
                c(self, 25, 0),
                p252,
                add(p252, sub(llc, bps1)),
            ],
            children: kids(self, &[21, 20, 22, 23, 24, 25]),
        };
        let aaa = ho[2];
        let bbb = add(ho[1], sub(ho[4], ho[5]));
        let ccc = at(&rot_about(bbb, -core::f64::consts::PI / 3.0), aaa);
        let tm = Meta {
            shape: vec![bbb, ccc, aaa],
            children: kids(self, &[11]),
        };
        let mut out = [0; 4];
        for (o, mut m) in out.iter_mut().zip([hm, tm, pm, fm]) {
            recentre(&mut m);
            *o = self.push(m);
        }
        out
    }

    /// Every hat in metatile `meta`, placed by `t`.
    fn hats(&self, meta: usize, t: &M) -> Vec<M> {
        let mut out = Vec::new();
        let mut stack = vec![(meta, *t)];
        while let Some((k, t)) = stack.pop() {
            for &(m, c) in &self.0[k].children {
                let tm = mul(&t, &m);
                match c {
                    Child::Hat => out.push(tm),
                    Child::Meta(j) => stack.push((j, tm)),
                }
            }
        }
        out
    }
}

/// Moves a metatile so its outline's corners average to the origin.
fn recentre(m: &mut Meta) {
    #[expect(clippy::cast_precision_loss, reason = "six corners at most")]
    let n = m.shape.len() as f64;
    let cx = m.shape.iter().map(|p| p[0]).sum::<f64>() / n;
    let cy = m.shape.iter().map(|p| p[1]).sum::<f64>() / n;
    for p in &mut m.shape {
        *p = [p[0] - cx, p[1] - cy];
    }
    let back = trans([-cx, -cy]);
    for (t, _) in &mut m.children {
        *t = mul(&back, t);
    }
}

/// The distance from the origin to the nearest side of `shape`.
fn inradius(shape: &[P]) -> f64 {
    (0..shape.len())
        .map(|i| {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            let e = sub(b, a);
            (a[0] * e[1] - a[1] * e[0]).abs() / libm::hypot(e[0], e[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// The hats (short edge 1) covering at least the disc of radius `r` round
/// the origin, each as its corners (anticlockwise, from [`outline`]'s
/// first, or its mirror image's) and whether it's mirrored. Hats
/// whose centre is more than `r` + 4 away are left out: none of them
/// reaches the disc.
#[must_use]
pub fn hats(r: f64) -> Vec<(Vec<P>, bool)> {
    let mut arena = Arena(Vec::new());
    let mut level = arena.first();
    // The hats sit at half scale in the metatiles: the patch is doubled.
    let double: M = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0];
    for _ in 0..MAX_LEVELS {
        let patch = arena.patch(level);
        level = arena.next(patch);
        if 2.0 * inradius(&arena.0[level[0]].shape) >= r + 4.0 {
            break;
        }
    }
    let shape = outline();
    let mut out = Vec::new();
    for t in arena.hats(level[0], &double) {
        let mirrored = t[0] * t[4] - t[1] * t[3] < 0.0;
        let mut pts: Vec<P> = shape.iter().map(|&p| at(&t, p)).collect();
        #[expect(clippy::cast_precision_loss, reason = "fourteen corners")]
        let n = pts.len() as f64;
        let centre = [
            pts.iter().map(|p| p[0]).sum::<f64>() / n,
            pts.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
        if libm::hypot(centre[0], centre[1]) > r + 4.0 {
            continue;
        }
        if mirrored {
            // Still from the first corner, the other way round.
            pts[1..].reverse();
        }
        out.push((pts, mirrored));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_hat_is_eight_kites_with_sides_of_one_and_root_three() {
        let h = outline();
        // Eight kites of area √3 (sides 1 and √3 at right angles).
        assert!((area2(&h) / 2.0 - 8.0 * libm::sqrt(3.0)).abs() < 1e-9);
        for i in 0..14 {
            let e = sub(h[(i + 1) % 14], h[i]);
            let l = libm::hypot(e[0], e[1]);
            assert!(
                (l - 1.0).abs() < 1e-9 || (l - libm::sqrt(3.0)).abs() < 1e-9,
                "side {i}: {l}"
            );
        }
    }

    #[test]
    fn each_level_covers_the_disc_its_outline_bounds() {
        let mut arena = Arena(Vec::new());
        let mut level = arena.first();
        let double: M = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0];
        let shape = outline();
        for lev in 1..=3 {
            let patch = arena.patch(level);
            level = arena.next(patch);
            let r = 2.0 * inradius(&arena.0[level[0]].shape);
            let hats: Vec<Vec<P>> = arena
                .hats(level[0], &double)
                .iter()
                .map(|t| shape.iter().map(|&p| at(t, p)).collect())
                .collect();
            // Every hat true to size, mirrored or not.
            for h in &hats {
                assert!((area2(h).abs() / 2.0 - 8.0 * libm::sqrt(3.0)).abs() < 1e-6);
            }
            // Every point of the disc in exactly one hat.
            for k in 0..600 {
                let (rad, th) = (
                    r * libm::sqrt(f64::from(k) / 600.0),
                    f64::from(k) * 2.399_963,
                );
                let p = [rad * libm::cos(th) + 1e-4, rad * libm::sin(th) + 2e-4];
                let n = hats.iter().filter(|h| contains(h, p)).count();
                assert_eq!(n, 1, "level {lev}: {p:?} in {n} hats");
            }
        }
    }

    #[test]
    fn about_one_hat_in_eight_is_mirrored_and_every_hat_turns_anticlockwise() {
        let hats = hats(60.0);
        let mirrored = hats.iter().filter(|h| h.1).count();
        #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
        let share = mirrored as f64 / hats.len() as f64;
        let limit = 1.0 / (1.0 + libm::pow(1.618_033_988_749_895, 4.0));
        assert!((share - limit).abs() < 0.03, "{share} vs {limit}");
        assert!(hats.iter().all(|h| area2(&h.0) > 0.0));
    }
}
