//! A ring's outline moved out or in, for offsets ([`crate::ops::offset`]): one
//! closed line round everything the offset covers. It can cross itself; what
//! it winds round is the offset.
//!
//! Each side moves along its normal, and where two sides meet:
//!
//! - **Parting** (the ring turns away from the side it moves to): an arc
//!   joins them. Where it barely turns, the point where they'd cross does.
//! - **Closing in** (it turns towards it): they cross, and the crossing is
//!   the corner. A bend tighter than the distance swallows whole sides: the
//!   ones either side of it cross each other.
//! - **Spokes** where neither can be told from the corner alone (a side too
//!   short for how far it moves): in to the ring's own corner and out again.
//!
//! # Why that's the offset
//!
//! Call the rectangle a side sweeps as it moves its *strip*. With spokes at
//! every corner that closes in, the line winds round a point as often as the
//! ring does, and once more (going in, once less) for each strip and each
//! arc's sector the point is in. So it winds round just what the wood covers
//! when it's moved. That's always right, but slow: the spokes round a bend
//! are as long as the distance, and cross each other and everything near.
//!
//! Now take a **run** of sides that close in at every corner, turning no more
//! than a right angle in all. On the side they move to, a point's distance
//! from them is its least distance from their lines, so what their strips
//! cover ends at the *envelope* of the moved lines, some of which drop out.
//! If no strip of the run reaches past the far end of its first or of its
//! last side, what's between the run and its envelope holds all its strips,
//! once. That's what the line then winds round there, in place of every strip
//! on its own.
//!
//! Runs follow each other round the ring, each starting with the side the one
//! before ends with. A point in several of them is counted once for each,
//! less once for each shared side's strip it's in; as it takes two
//! neighbouring runs to share one, at least one is always left. Only if every
//! run round the whole ring held the point could none be: so a ring that would
//! have no other corners keeps the spokes of one run.
//!
//! It's all IEEE arithmetic and `libm`, so it's the same on every machine.

use crate::geom::Point;
use i_overlay::i_float::int::point::IntPoint;

/// The most sides a run has on either side of the corner that needs one.
const REACH: usize = 32;

/// A side of a ring.
struct Side {
    /// Its direction.
    along: (f64, f64),
    /// The direction it moves in.
    out: (f64, f64),
    len: f64,
}

/// What joins two moved sides.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Corner {
    /// The point where they cross; `inner` if they close in on each other.
    Meet { inner: bool },
    /// An arc turning by that many radians.
    Part(f64),
    /// In to the corner and out again.
    Spokes,
    /// A run's: at its first, the points of that run's envelope.
    Run(Option<usize>),
}

/// `ring` moved by `delta` µm, out of the wood it bounds or, if negative,
/// into it, as a closed `line` (cleared first; see the module notes). Arcs
/// are flattened to `tol` µm, and none's drawn at a corner where the sides
/// meet within `near` µm of it. The line of a ring that's swallowed whole is
/// empty.
pub(crate) fn moved(
    ring: &[Point],
    delta: i32,
    tol: i32,
    near: f64,
    line: &mut Vec<IntPoint<i32>>,
) {
    line.clear();
    let m = Mover::new(ring, delta, near);
    let n = m.sides.len();
    let mut corners: Vec<Corner> = (0..n).map(|k| m.corner(k)).collect();
    let closing = |c: &Corner| matches!(c, Corner::Meet { inner: true } | Corner::Spokes);
    let all_closing = corners.iter().all(closing);
    if all_closing && m.swallowed() {
        return;
    }
    let mut runs = m.runs(&mut corners);
    let open = |c: &Corner| matches!(c, Corner::Meet { inner: true } | Corner::Run(_));
    if all_closing && corners.iter().all(open) {
        // Nothing breaks the ring: one corner (or one run) goes back to
        // spokes.
        if let Some(k) = (0..n).find(|k| matches!(corners[*k], Corner::Meet { .. })) {
            corners[k] = Corner::Spokes;
        } else if let Some(run) = runs.pop() {
            for k in run.corners() {
                corners[k % n] = Corner::Spokes;
            }
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "within the engine's range (checked)"
    )]
    let mut to = |p: Point, (x, y): (f64, f64)| {
        let q = IntPoint::new(p.x + libm::round(x) as i32, p.y + libm::round(y) as i32);
        if line.last() != Some(&q) {
            line.push(q);
        }
    };
    let r = m.by;
    let step = arc_step(r, f64::from(tol));
    for (k, &p) in ring.iter().enumerate() {
        let (a, b) = (m.before(k).far(r), m.sides[k].far(r));
        match corners[k] {
            Corner::Meet { .. } => to(p, m.crossing(k)),
            Corner::Part(turn) => {
                let steps = libm::ceil(turn.abs() / step).max(1.0);
                to(p, a);
                let mut i = 1.0;
                while i < steps {
                    let (sin, cos) = libm::sincos(turn * i / steps);
                    to(p, (cos * a.0 - sin * a.1, sin * a.0 + cos * a.1));
                    i += 1.0;
                }
                to(p, b);
            }
            Corner::Spokes => {
                to(p, a);
                to(p, (0.0, 0.0));
                to(p, b);
            }
            Corner::Run(at) => {
                for &q in at.iter().flat_map(|&i| &runs[i].points) {
                    to(p, q);
                }
            }
        }
    }
}

/// The most an arc of `r` µm turns from one point to the next, in radians: so
/// its sides stay within `t` µm of it, and at most an eighth of a turn.
fn arc_step(r: f64, t: f64) -> f64 {
    let most = core::f64::consts::FRAC_PI_4;
    if t < r {
        most.min(2.0 * libm::atan2((2.0 * r * t - t * t).sqrt(), r - t))
    } else {
        most
    }
}

/// A run of sides, from `first` to `last` (which may be past the ring's end),
/// and its envelope's points from the corner after the first side.
struct Run {
    first: usize,
    last: usize,
    points: Vec<(f64, f64)>,
}

impl Run {
    /// Its corners, which may be past the ring's end.
    fn corners(&self) -> core::ops::RangeInclusive<usize> {
        self.first + 1..=self.last
    }
}

impl Side {
    /// What it moves by.
    fn far(&self, by: f64) -> (f64, f64) {
        (by * self.out.0, by * self.out.1)
    }
}

fn dot(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// A ring on its way.
struct Mover<'a> {
    ring: &'a [Point],
    /// Side k goes from corner k to the next.
    sides: Vec<Side>,
    /// How far.
    by: f64,
    /// 1 moving out, −1 moving in.
    sign: f64,
    near: f64,
}

impl<'a> Mover<'a> {
    fn new(ring: &'a [Point], delta: i32, near: f64) -> Self {
        let n = ring.len();
        let sign = f64::from(delta.signum());
        let side = |k: usize| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let (x, y) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
            let len = (x * x + y * y).sqrt().max(1.0);
            let (x, y) = (x / len, y / len);
            Side {
                along: (x, y),
                out: (sign * y, -sign * x),
                len,
            }
        };
        Self {
            ring,
            sides: (0..n).map(side).collect(),
            by: f64::from(delta).abs(),
            sign,
            near,
        }
    }

    fn side(&self, k: usize) -> &Side {
        &self.sides[k % self.sides.len()]
    }

    /// The side that ends at corner `k`.
    fn before(&self, k: usize) -> &Side {
        self.side(k + self.sides.len() - 1)
    }

    /// Corner `k` from corner `from`, µm.
    fn at(&self, k: usize, from: usize) -> (f64, f64) {
        let n = self.ring.len();
        let (p, q) = (self.ring[k % n], self.ring[from % n]);
        (f64::from(p.x - q.x), f64::from(p.y - q.y))
    }

    /// How the ring turns at corner `k`: the sine (positive where the moved
    /// sides part) and the cosine.
    fn turn(&self, k: usize) -> (f64, f64) {
        let (a, b) = (self.before(k), self.side(k));
        (self.sign * cross(a.along, b.along), dot(a.along, b.along))
    }

    /// Where the moved sides at corner `k` cross, from the corner.
    fn crossing(&self, k: usize) -> (f64, f64) {
        let (a, b) = (self.before(k).out, self.side(k).out);
        let d = self.by / (1.0 + dot(a, b)).max(1e-12);
        (d * (a.0 + b.0), d * (a.1 + b.1))
    }

    /// What corner `k` is, going by its own two sides.
    fn corner(&self, k: usize) -> Corner {
        let (sin, cos) = self.turn(k);
        let straight = sin.abs() < 1e-12;
        if sin < 0.0 && !straight || straight && cos > 0.0 {
            // How far along each the other's strip reaches, at its far end.
            let reach = self.by * sin.abs();
            let short = self.before(k).len.min(self.side(k).len);
            return if cos >= 0.0 && reach <= short {
                Corner::Meet { inner: true }
            } else {
                Corner::Spokes
            };
        }
        if straight {
            // Straight back.
            return Corner::Part(self.sign * core::f64::consts::PI);
        }
        // How far past the arc the crossing is.
        let half = sin / (1.0 + cos).max(1e-12);
        if self.by * ((1.0 + half * half).sqrt() - 1.0) <= self.near {
            return Corner::Meet { inner: false };
        }
        Corner::Part(self.sign * libm::atan2(sin, cos))
    }

    /// Whether the ring, closing in all the way round, has nothing left: it's
    /// narrower than twice the distance one way, so every point in it is
    /// nearer than that to one of its sides.
    fn swallowed(&self) -> bool {
        let n = self.ring.len();
        // (A circle in it is as big as its area over its outline, at least.)
        let round: f64 = self.sides.iter().map(|s| s.len).sum();
        let area: f64 = (0..n)
            .map(|k| cross(self.at(k, 0), self.at(k + 1, 0)))
            .sum();
        if area.abs() / 2.0 >= self.by * round {
            return false;
        }
        let turned: f64 = (0..n)
            .map(|k| self.turn(k))
            .map(|(sin, cos)| libm::atan2(sin, cos).abs())
            .sum();
        // (Once round, not twice.)
        turned < 6.5
            && (0..n).any(|k| {
                let deep = |j: usize| dot(self.at(j, k), self.sides[k].out);
                (0..n).map(deep).fold(0.0, f64::max) < 2.0 * self.by - 1.0
            })
    }

    /// Finds a run round each corner that needs spokes, as far as there is
    /// one, and marks its corners.
    fn runs(&self, corners: &mut [Corner]) -> Vec<Run> {
        let n = corners.len();
        let mut runs: Vec<Run> = Vec::new();
        for k in 0..n {
            if corners[k] != Corner::Spokes {
                continue;
            }
            // (Counted from n, so a run can start before the ring does.)
            let Some(run) = self.run(corners, k + n) else {
                continue;
            };
            for c in run.corners() {
                corners[c % n] = Corner::Run((c == run.first + 1).then_some(runs.len()));
            }
            runs.push(run);
        }
        runs
    }

    /// The shortest run there is round corner `k`.
    fn run(&self, corners: &[Corner], k: usize) -> Option<Run> {
        let n = corners.len();
        let most = REACH.min(n / 2);
        let free = |c: usize| {
            matches!(
                corners[c % n],
                Corner::Spokes | Corner::Meet { inner: true }
            )
        };
        for back in 1..=most {
            let first = k - back;
            if back > 1 && !free(first + 1) || !self.square(first, k) {
                return None;
            }
            for last in k..k + most {
                // No strip may reach back past the first side's start. (With
                // the last one farther on, those before have been looked at.)
                let new = if last > k { last } else { first + 1 };
                if last > k && !free(last)
                    || !self.square(first, last)
                    || !self.within(first, new..=last, true)
                {
                    break;
                }
                if self.within(last, first..=last - 1, false)
                    && let Some(points) = self.envelope(first, last)
                {
                    return Some(Run {
                        first,
                        last,
                        points,
                    });
                }
            }
        }
        None
    }

    /// Whether the ring turns no more than a right angle from side `a` to
    /// side `b` (closing in all the way, and by less than that at each
    /// corner).
    fn square(&self, a: usize, b: usize) -> bool {
        self.turn(b).1 >= 0.0
            && self.turn(a + 1).1 >= 0.0
            && dot(self.side(a).along, self.side(b).along) >= 0.0
    }

    /// Whether the strips of sides `of` stay within the length of side `k`,
    /// back from its end (`back`) or on from its start.
    fn within(&self, k: usize, of: core::ops::RangeInclusive<usize>, back: bool) -> bool {
        let side = self.side(k);
        let (from, way) = if back { (k + 1, -1.0) } else { (k, 1.0) };
        of.into_iter().all(|j| {
            let far = self.side(j).far(self.by);
            [j, j + 1].into_iter().all(|c| {
                let p = self.at(c, from);
                way * dot((p.0 + far.0, p.1 + far.1), side.along) <= side.len
            })
        })
    }

    /// The corners of the moved lines' envelope from side `first` to `last`,
    /// from the ring's corner after the first. None if the first or the last
    /// side isn't on it, or isn't long enough.
    fn envelope(&self, first: usize, last: usize) -> Option<Vec<(f64, f64)>> {
        let from = first + 1;
        // How deep a point is under side k's line.
        let deep = |k: usize, p: (f64, f64)| {
            let q = self.at(k, from);
            dot((p.0 - q.0, p.1 - q.1), self.side(k).out)
        };
        let cross_at = |a: usize, b: usize| {
            let (u, v) = (self.side(a), self.side(b));
            // The point p with p·u.out = c and p·v.out = e.
            let (c, e) = (
                self.by + dot(self.at(a, from), u.out),
                self.by + dot(self.at(b, from), v.out),
            );
            let det = cross(u.out, v.out);
            (det.abs() > 1e-9).then(|| {
                (
                    (c * v.out.1 - e * u.out.1) / det,
                    (e * u.out.0 - c * v.out.0) / det,
                )
            })
        };
        let mut on = vec![first];
        let mut points: Vec<(f64, f64)> = Vec::new();
        for k in first + 1..=last {
            while let Some(&p) = points.last()
                && deep(k, p) <= self.by
            {
                points.pop();
                on.pop();
            }
            let p = cross_at(*on.last()?, k)?;
            points.push(p);
            on.push(k);
        }
        // On the first side, back from its end, and on the last, on from its
        // start.
        let (a, b) = (*points.first()?, *points.last()?);
        let start = self.at(last, from);
        let fits = -dot(a, self.side(first).along) <= self.side(first).len
            && dot((b.0 - start.0, b.1 - start.1), self.side(last).along) <= self.side(last).len;
        fits.then_some(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatten::{Polyline, area2};
    use crate::ops::{Bool, Shape, boolean, dist2_to_side, offset, tidied};
    use core::f64::consts::{PI, TAU};

    /// Random numbers, the same every time.
    struct Dice(u64);

    impl Dice {
        fn new(seed: u64) -> Self {
            Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
        }

        /// From `a` to `b`.
        fn roll(&mut self, a: f64, b: f64) -> f64 {
            for (left, by) in [(true, 13), (false, 7), (true, 17)] {
                self.0 ^= if left { self.0 << by } else { self.0 >> by };
            }
            #[expect(clippy::cast_precision_loss, reason = "only 52 bits of it")]
            let u = (self.0 >> 12) as f64 / (1_u64 << 52) as f64;
            a + (b - a) * u
        }
    }

    fn point((x, y): (f64, f64)) -> Point {
        #[expect(clippy::cast_possible_truncation, reason = "within a metre")]
        let p = Point::new(libm::round(x) as i32, libm::round(y) as i32);
        p
    }

    /// `n` points round (`x`, 0), turned by `turn`, `far(k)` from it, wound
    /// as an outer ring is.
    fn round(x: f64, n: u32, turn: f64, mut far: impl FnMut(u32) -> f64) -> Polyline {
        let mut ring: Polyline = (0..n)
            .map(|k| {
                let (sin, cos) = libm::sincos(turn + TAU * f64::from(k) / f64::from(n));
                let r = far(k);
                point((x + r * cos, r * sin))
            })
            .collect();
        ring.dedup();
        if ring.first() == ring.last() {
            ring.pop();
        }
        if area2(&ring) < 0 {
            ring.reverse();
        }
        ring
    }

    /// A circle, a jagged ring, petals, a star with round corners or a
    /// rectangle, about `size` from (`x`, 0).
    fn any_ring(dice: &mut Dice, x: f64, size: f64) -> Polyline {
        let turn = dice.roll(0.0, TAU);
        let (kind, n) = (dice.roll(0.0, 5.0), dice.roll(3.0, 12.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "from 0 to 12"
        )]
        let (kind, n) = (kind as u32, n as u32);
        match kind {
            0 => round(x, 80, turn, |_| size),
            1 => round(x, n, turn, |_| size * dice.roll(0.3, 1.0)),
            2 => {
                let deep = dice.roll(0.05, 0.45);
                let wave = |k: u32| libm::cos(f64::from(n * k) * TAU / 360.0);
                round(x, 360, turn, |k| size * (1.0 - deep + deep * wave(k)))
            }
            3 => {
                let star = round(
                    x,
                    2 * n,
                    turn,
                    |k| {
                        if k % 2 == 0 { size } else { 0.4 * size }
                    },
                );
                rounded(&star, size * dice.roll(0.02, 0.15))
            }
            _ => {
                let (w, h) = (size, size * dice.roll(0.05, 1.0));
                let corner = libm::atan2(h, w);
                let (sin, cos) = libm::sincos(turn);
                let ring = [corner, PI - corner, PI + corner, -corner].map(|a| {
                    let (s, c) = libm::sincos(a);
                    let r = (w * w + h * h).sqrt();
                    let (px, py) = (r * c, r * s);
                    point((x + cos * px - sin * py, sin * px + cos * py))
                });
                ring.to_vec()
            }
        }
    }

    /// `ring` with a curve round each corner, from `by` before it to `by`
    /// after.
    fn rounded(ring: &[Point], by: f64) -> Polyline {
        let n = ring.len();
        let mut out = Polyline::new();
        for k in 0..n {
            let at = |j: usize| (f64::from(ring[j % n].x), f64::from(ring[j % n].y));
            let (a, b, c) = (at(k + n - 1), at(k), at(k + 1));
            let to = |p: (f64, f64)| {
                let (dx, dy) = (p.0 - b.0, p.1 - b.1);
                let len = (dx * dx + dy * dy).sqrt();
                (dx / len * by, dy / len * by)
            };
            let (u, v) = (to(a), to(c));
            for i in 0..=8 {
                let t = f64::from(i) / 8.0;
                let (p, q) = ((1.0 - t) * (1.0 - t), t * t);
                out.push(point((b.0 + p * u.0 + q * v.0, b.1 + p * u.1 + q * v.1)));
            }
        }
        out.dedup();
        out
    }

    /// The square of how far `p` is from the outline of `s`, µm².
    fn off(s: &[Shape], p: Point) -> f64 {
        s.iter()
            .flatten()
            .flat_map(|r| (0..r.len()).map(move |k| (r[k], r[(k + 1) % r.len()])))
            .map(|(a, b)| dist2_to_side(p, a, b))
            .fold(f64::MAX, f64::min)
    }

    fn inside(s: &[Shape], p: Point) -> bool {
        let y = |q: Point| q.y > p.y;
        let sides = s
            .iter()
            .flatten()
            .flat_map(|r| (0..r.len()).map(move |k| (r[k], r[(k + 1) % r.len()])));
        let right = sides.filter(|&(a, b)| {
            y(a) != y(b) && {
                let (dx, dy) = (i64::from(b.x - a.x), i64::from(b.y - a.y));
                let over = dx * i64::from(p.y - a.y) - dy * i64::from(p.x - a.x);
                (over > 0) == (dy > 0)
            }
        });
        right.count() % 2 == 1
    }

    /// The first thing wrong with `out`, `wood` offset by `delta` to `tol`,
    /// going by distances measured from the wood's outline: a point of
    /// `out`'s that isn't `delta` from it, or a place that's wood and
    /// shouldn't be, or the other way round.
    fn wrong(
        wood: &[Shape],
        delta: i32,
        tol: i32,
        out: &[Shape],
        dice: &mut Dice,
    ) -> Option<String> {
        let wood = tidied(wood.to_vec(), tol);
        let by = f64::from(delta.abs());
        let (least, most) = (by - f64::from(tol) - 6.0, by + 8.0);
        for ring in out.iter().flatten() {
            for (k, &a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                for p in [
                    a,
                    Point::new(i32::midpoint(a.x, b.x), i32::midpoint(a.y, b.y)),
                ] {
                    let d = off(&wood, p).sqrt();
                    if !(least..=most).contains(&d) {
                        return Some(format!("its edge at {p:?} is {d:.1} from the wood's"));
                    }
                }
            }
        }
        // Places near the outline, where it matters.
        let corners: Vec<Point> = wood.iter().flatten().flatten().copied().collect();
        for _ in 0..40 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "a place in the list"
            )]
            let q = corners[dice.roll(0.0, corners.len() as f64 - 0.01) as usize];
            let (sin, cos) = libm::sincos(dice.roll(0.0, TAU));
            let far = by * dice.roll(0.0, 1.4);
            let p = point((f64::from(q.x) + far * cos, f64::from(q.y) + far * sin));
            let d = off(&wood, p).sqrt();
            if (least..=most).contains(&d) {
                continue;
            }
            let was = inside(&wood, p);
            let is = if delta > 0 {
                was || d < by
            } else {
                was && d > by
            };
            if inside(out, p) != is {
                return Some(format!(
                    "{p:?} should be {}",
                    if is { "wood" } else { "air" }
                ));
            }
        }
        None
    }

    #[test]
    fn an_arcs_sides_stay_within_the_tolerance() {
        for r in [1.0, 5.0, 8.0, 60.0, 1_240.0, 9_000.0, 1e9] {
            for t in [1.0, 5.0, 10.0, 17.0, 50.0] {
                let step = arc_step(r, t);
                assert!(step > 0.0 && step <= PI / 4.0, "{r} to {t}: {step}");
                let away = r * (1.0 - libm::cos(step / 2.0));
                assert!(away <= t * 1.001 + 1e-6 * r, "{r} to {t}: {away}");
            }
        }
    }

    #[test]
    fn offsets_are_where_measured_distances_say() {
        for seed in 1..=240_u8 {
            let mut dice = Dice::new(seed.into());
            let size = dice.roll(400.0, 25_000.0);
            let mut wood: Vec<Shape> = vec![vec![any_ring(&mut dice, 0.0, size)]];
            if dice.roll(0.0, 1.0) < 0.6 {
                let hole = vec![vec![any_ring(&mut dice, 0.0, size * 0.25)]];
                wood = boolean(&wood, &hole, Bool::Difference).unwrap();
            }
            if dice.roll(0.0, 1.0) < 0.3 {
                // One beside it, which growing may join on.
                let x = size * 2.0 + dice.roll(10.0, 4_000.0);
                let two = vec![vec![any_ring(&mut dice, x, size)]];
                wood = boolean(&wood, &two, Bool::Union).unwrap();
            }
            // Some of them less than the tolerance.
            let most = [1_500.0, 9_000.0, 1_500.0, 40.0][usize::from(seed % 4)];
            #[expect(clippy::cast_possible_truncation, reason = "at most 9 mm")]
            let by = dice.roll(1.0, most) as i32;
            for delta in [by, -by] {
                let out = offset(&wood, delta, 10).unwrap();
                if let Some(what) = wrong(&wood, delta, 10, &out, &mut dice) {
                    panic!("seed {seed} by {delta}: {what}");
                }
            }
        }
    }

    /// A plate 80 mm across with one hole in it.
    fn plate(hole: Polyline) -> Vec<Shape> {
        let plate = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
        let plate = plate.map(|(x, y)| Point::new(x * 40_000, y * 40_000));
        boolean(&[vec![plate.to_vec()]], &[vec![hole]], Bool::Difference).unwrap()
    }

    #[test]
    fn a_hole_goes_once_its_no_wider_than_twice_the_offset() {
        // Round ones, squares, triangles and slots, that a circle of 0.4 to
        // 6 mm just fits.
        for r in [400, 1_900, 2_000, 6_000] {
            let wide = f64::from(r);
            let slot = [(-3, -1), (3, -1), (3, 1), (-3, 1)];
            let holes = [
                // (Outside the circle, so that just fits.)
                round(0.0, 64, 0.1, |_| wide / libm::cos(PI / 64.0)),
                round(0.0, 4, 0.3, |_| wide * 2.0_f64.sqrt()),
                round(0.0, 3, 0.5, |_| wide * 2.0),
                slot.map(|(x, y)| Point::new(x * r, y * r)).to_vec(),
            ];
            for (k, hole) in holes.into_iter().enumerate() {
                let wood = plate(hole.clone());
                for by in [r / 2, r - 60, r - 15, r + 15, r + 60, r * 3 / 2, r * 3] {
                    let holes = offset(&wood, by, 10).unwrap()[0].len() - 1;
                    assert_eq!(holes, usize::from(by < r), "hole {k} of {r} by {by}");
                    // The same of a piece of wood that shape, cut down.
                    let left = offset(&[vec![hole.clone()]], -by, 10).unwrap();
                    assert_eq!(left.len(), usize::from(by < r), "wood {k} of {r} by {by}");
                }
            }
        }
    }

    #[test]
    fn hardly_a_corner_needs_spokes() {
        // Petals, and a star whose corners (of up to 84°) are bent tighter
        // than it's moved.
        let petals = |k: u32| 40_000.0 + 8_000.0 * libm::cos(f64::from(7 * k) * TAU / 720.0);
        let star = |k: u32| {
            if k.is_multiple_of(2) {
                50_000.0
            } else {
                38_000.0
            }
        };
        let star = round(0.0, 12, 0.2, star);
        for (what, ring) in [
            ("petals", round(0.0, 720, 0.0, petals)),
            ("star", rounded(&star, 1_000.0)),
        ] {
            for delta in [1_240, -1_240, 3_000, -3_000] {
                let mut line = Vec::new();
                moved(&ring, delta, 10, 2.0, &mut line);
                let spokes = |q: &&IntPoint<i32>| ring.contains(&Point::new(q.x, q.y));
                assert_eq!(line.iter().filter(spokes).count(), 0, "{what} by {delta}");
                let wood = vec![vec![ring.clone()]];
                let out = offset(&wood, delta, 10).unwrap();
                let wrong = wrong(&wood, delta, 10, &out, &mut Dice::new(7));
                assert_eq!(wrong, None, "{what} by {delta}");
            }
        }
    }
}
