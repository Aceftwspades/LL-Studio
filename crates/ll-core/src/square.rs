//! Bars that stand square on what they tie together.
//!
//! The bridger takes the shortest way across a hole, and any way that's
//! longer by no more than a hair ([`TIE`]) is as good. But across a gap of
//! 50 mm a hair is several degrees, and in a drawing that's the same left
//! and right a bar that leans looks like a mistake. So once a bar's place is
//! chosen, each of its ends goes to the middle of what's as near:
//!
//! - opposite a point, that's straight across from it;
//! - where two sides run along each other, halfway along them;
//! - where they do so round a bend (a ring in a ring), as much of it counts
//!   to one side as to the other, so the bar stays where it was put.
//!
//! And a bar that ends on a point runs on into it until the point is as wide
//! as the bar ([`Outlines::depth`]), so it's as strong there as anywhere.
//!
//! Lengths are µm.

use crate::bridge::{P, Seg, Span, TIE, dist, nearest_on};
use crate::geom::Point;
use crate::ops::Shape;

/// How finely an outline is followed, µm.
const STEP: f64 = 250.0;

/// How far an outline may turn off square to the bar and still run along
/// what's opposite: the sine of the angle (30°).
const TURN: f64 = 0.5;

/// Over how much of an outline its direction is taken, µm.
const NEAR: f64 = 1_000.0;

/// How far along an outline the place straight across from an end is looked
/// for, µm.
const ALONG: f64 = 20_000.0;

/// How far the first end may move to stand square on its side: this, or a
/// tenth of the bar if that's more, µm. (Between two sides at an angle a bar
/// is square on one of them, and would else slide off to where they meet.)
const SHIFT: f64 = 2_000.0;

/// An end of a bar farther than this from every outline is on another bar,
/// µm.
const OFF: f64 = 1_000.0;

type Bounds = (f64, f64, f64, f64);

/// The outlines of a sheet, each with its box.
pub(crate) struct Outlines<'a>(Vec<(&'a [Point], Bounds)>);

/// A place on an outline: on which edge, and where.
#[derive(Clone, Copy)]
struct Place<'a> {
    ring: &'a [Point],
    edge: usize,
    at: P,
}

/// A place along an outline: how far along it is, the edge that leads there,
/// and how far it is from what's opposite.
#[derive(Clone, Copy)]
struct Step {
    along: f64,
    edge: usize,
    at: P,
    far: f64,
}

/// Edge `k` of a ring.
fn edge(ring: &[Point], k: usize) -> Seg {
    let (p, q) = (ring[k % ring.len()], ring[(k + 1) % ring.len()]);
    (
        (f64::from(p.x), f64::from(p.y)),
        (f64::from(q.x), f64::from(q.y)),
    )
}

/// How far a box is from a point.
fn off(b: Bounds, p: P) -> f64 {
    let dx = (b.0 - p.0).max(p.0 - b.2).max(0.0);
    let dy = (b.1 - p.1).max(p.1 - b.3).max(0.0);
    libm::hypot(dx, dy)
}

fn between(a: P, b: P, t: f64) -> P {
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

impl<'a> Outlines<'a> {
    pub(crate) fn new(material: &'a [Shape]) -> Self {
        let bounds = |ring: &[Point]| {
            ring.iter().fold(
                (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                |b: Bounds, p: &Point| {
                    let (x, y) = (f64::from(p.x), f64::from(p.y));
                    (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
                },
            )
        };
        let rings = material.iter().flatten().filter(|r| r.len() > 2);
        Self(rings.map(|r| (r.as_slice(), bounds(r))).collect())
    }

    /// The place on any outline nearest `p`.
    fn nearest(&self, p: P) -> Option<Place<'a>> {
        let mut best: Option<(f64, Place<'a>)> = None;
        for &(ring, bounds) in &self.0 {
            if best.is_some_and(|(d, _)| off(bounds, p) >= d) {
                continue;
            }
            for k in 0..ring.len() {
                let at = nearest_on(edge(ring, k), p);
                let d = dist(at, p);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, Place { ring, edge: k, at }));
                }
            }
        }
        best.filter(|(d, _)| *d <= OFF).map(|(_, place)| place)
    }

    /// `s` stood square on the outlines it goes between, and with `slide`
    /// halfway along where those run along each other. `None` where it
    /// doesn't end on two outlines.
    pub(crate) fn squared(&self, s: &Span, slide: bool) -> Option<Span> {
        let (mut a, mut b) = (self.nearest(s.a)?, self.nearest(s.b)?);
        b = b.facing(a.at).unwrap_or(b);
        if slide && let Some(middle) = a.halfway(&b) {
            a = middle;
            b = b.opposite(a.at);
            b = b.facing(a.at).unwrap_or(b);
        }
        let most = SHIFT.max(dist(a.at, b.at) / 10.0);
        if let Some(near) = a.facing(b.at).filter(|n| dist(n.at, a.at) <= most) {
            a = near;
            b = b.facing(a.at).unwrap_or(b);
        }
        let (a, b) = (a.at, b.at);
        let len = dist(a, b);
        (len > 0.0 && len <= s.len + 2.0 * TIE).then_some(Span { a, b, len })
    }
}

impl Outlines<'_> {
    /// How far a bar `wide` that ends at `end`, going `way` (of length 1),
    /// has to run on into the wood for that to be as wide across it; `None`
    /// if that's farther than `most`.
    pub(crate) fn depth(&self, end: P, way: P, wide: f64, most: f64) -> Option<f64> {
        // How far on a place is, and how far to the left.
        let turn = |p: P| {
            let (x, y) = (p.0 - end.0, p.1 - end.1);
            (x * way.0 + y * way.1, x * way.1 - y * way.0)
        };
        let room = most + wide;
        let near = |b: &Bounds| off(*b, end) <= room;
        let mut edges: Vec<Seg> = Vec::new();
        for (ring, _) in self.0.iter().filter(|r| near(&r.1)) {
            for k in 0..ring.len() {
                let (p, q) = edge(ring, k);
                if near(&(p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1))) {
                    edges.push((turn(p), turn(q)));
                }
            }
        }
        let across = |deep: f64| {
            let (mut left, mut right) = (f64::MAX, f64::MAX);
            for &(p, q) in &edges {
                if (p.0 > deep) != (q.0 > deep) {
                    let side = between(p, q, (deep - p.0) / (q.0 - p.0)).1;
                    let nearer = if side < 0.0 { &mut left } else { &mut right };
                    *nearer = nearer.min(side.abs());
                }
            }
            left + right
        };
        let mut deep = STEP / 2.0;
        while deep <= most {
            if across(deep) >= wide {
                return Some(deep);
            }
            deep += STEP / 2.0;
        }
        None
    }
}

impl Place<'_> {
    /// The place on this outline nearest `p`.
    fn opposite(&self, p: P) -> Self {
        let ends = (0..self.ring.len()).map(|k| (k, nearest_on(edge(self.ring, k), p)));
        let near = ends.min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p)));
        near.map_or(*self, |(edge, at)| Self { edge, at, ..*self })
    }

    /// The middle of what's as near `p` as this outline comes round here.
    fn facing(&self, p: P) -> Option<Self> {
        // First to where it's nearest, however the bar leaned.
        let (mut near, mut least) = (*self, dist(self.at, p));
        for ahead in [false, true] {
            self.follow(ahead, |along, edge, at| {
                let far = dist(at, p);
                if far < least {
                    (near, least) = (Self { edge, at, ..*self }, far);
                }
                far <= least + TIE && along < ALONG
            });
        }
        near.middle(p, |q| dist(q, p))
    }

    /// The middle of where this outline runs along `other`'s round here.
    fn halfway(&self, other: &Self) -> Option<Self> {
        let len = dist(self.at, other.at);
        // The edges it might run along: those near here, or farther off
        // where it goes on that long.
        for room in [10_000.0, 40_000.0, 160_000.0] {
            let near: Vec<Seg> = (0..other.ring.len())
                .map(|k| edge(other.ring, k))
                .filter(|&(p, q)| {
                    let b = (p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1));
                    off(b, self.at) <= len + room + TIE
                })
                .collect();
            let far = |p: P| {
                let each = near.iter().map(|&s| dist(nearest_on(s, p), p));
                each.fold(f64::MAX, f64::min)
            };
            let found = self.middle(other.at, far);
            if found.is_none_or(|m| dist(m.at, self.at) <= room / 2.0) {
                return found;
            }
        }
        None
    }

    /// Of the run of this outline round here where it's within [`TIE`] of
    /// the nearest it comes to what's opposite, `far` having how near, the
    /// middle. The run ends at a corner, or as far round a bend as is a third
    /// of the way to alongside the bar (to `opposite`).
    fn middle(&self, opposite: P, far: impl Fn(P) -> f64) -> Option<Self> {
        let way = (opposite.0 - self.at.0, opposite.1 - self.at.1);
        let turned = |a: P, b: P| {
            let to = (b.0 - a.0, b.1 - a.1);
            let along = (to.0 * way.0 + to.1 * way.1).abs();
            along > TURN * libm::hypot(to.0, to.1) * libm::hypot(way.0, way.1)
        };
        let here = Step {
            along: 0.0,
            edge: self.edge,
            at: self.at,
            far: far(self.at),
        };
        let mut least = here.far;
        let mut run = vec![here];
        for ahead in [false, true] {
            // How many of the run's places are behind the next by `NEAR`.
            let mut behind = run.len() - 1;
            self.follow(ahead, |along, edge, at| {
                let far = far(at);
                run.push(Step {
                    along: if ahead { along } else { -along },
                    edge,
                    at,
                    far,
                });
                while dist(run[behind + 1].at, at) >= NEAR {
                    behind += 1;
                }
                if dist(run[behind].at, at) >= NEAR && turned(run[behind].at, at) {
                    // It began to turn no sooner than there.
                    run.truncate(behind + 1);
                    return false;
                }
                least = least.min(far);
                far <= least + TIE
            });
            if !ahead {
                run.reverse();
            }
        }
        // The nearest place, and from there as far as it goes either way.
        let nearest = (0..run.len()).min_by(|&i, &j| run[i].far.total_cmp(&run[j].far))?;
        let most = run[nearest].far + TIE;
        let end = |inside: usize, beyond: Option<usize>| {
            let i = run[inside];
            beyond.map_or(i.along, |o| {
                let o = run[o];
                i.along + (most - i.far) / (o.far - i.far) * (o.along - i.along)
            })
        };
        let before = (0..nearest).rev().find(|&k| run[k].far > most);
        let after = (nearest..run.len()).find(|&k| run[k].far > most);
        let from = end(before.map_or(0, |k| k + 1), before);
        let upto = end(after.map_or(run.len(), |k| k) - 1, after);
        let along = f64::midpoint(from, upto);
        let k = run.partition_point(|s| s.along < along);
        let (p, q) = (run[k.saturating_sub(1)], run[k.min(run.len() - 1)]);
        let t = (along - p.along) / (q.along - p.along).max(f64::MIN_POSITIVE);
        Some(Self {
            ring: self.ring,
            // The one that leads from the one to the other: what's before
            // here was followed backwards.
            edge: if p.along < 0.0 { p.edge } else { q.edge },
            at: between(p.at, q.at, t.clamp(0.0, 1.0)),
        })
    }

    /// Follows the outline from here, ahead or back, a [`STEP`] or an edge at
    /// a time, once round at most or till `on` says to stop: told how far
    /// it's gone, by which edge, and where it is.
    fn follow(&self, ahead: bool, mut on: impl FnMut(f64, usize, P) -> bool) {
        let n = self.ring.len();
        let (mut gone, mut from, mut k) = (0.0, self.at, self.edge);
        for _ in 0..n {
            let (start, end) = edge(self.ring, k);
            let to = if ahead { end } else { start };
            let len = dist(from, to);
            if len > 0.0 {
                let steps = (len / STEP).ceil();
                let mut i = 0.0;
                while i < steps {
                    i += 1.0;
                    if !on(gone + len * i / steps, k, between(from, to, i / steps)) {
                        return;
                    }
                }
            }
            gone += len;
            from = to;
            k = if ahead { (k + 1) % n } else { (k + n - 1) % n };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::cast_possible_truncation, reason = "test points")]
    fn point(x: f64, y: f64) -> Point {
        Point::new(libm::round(x) as i32, libm::round(y) as i32)
    }

    /// A circle of `n` corners round the middle, the first at the right.
    fn circle(r: f64, n: u32) -> Vec<Point> {
        let at = |k: u32| core::f64::consts::TAU * f64::from(k) / f64::from(n);
        (0..n)
            .map(|k| point(r * libm::cos(at(k)), r * libm::sin(at(k))))
            .collect()
    }

    fn block(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
        let p = Point::new;
        vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
    }

    fn line(a: P, b: P) -> Span {
        Span {
            a,
            b,
            len: dist(a, b),
        }
    }

    /// How far a line leans from straight up, in degrees.
    fn lean(s: &Span) -> f64 {
        libm::atan2(s.b.0 - s.a.0, (s.b.1 - s.a.1).abs()).to_degrees()
    }

    #[test]
    fn a_bar_from_a_point_goes_straight_across() {
        // A star's point 26 mm above the middle of a round window, however
        // many corners the window's outline has and wherever they are.
        for n in [90, 181, 256, 720, 1_440] {
            let point = vec![
                Point::new(0, -26_000),
                Point::new(8_000, 4_000),
                Point::new(-8_000, 4_000),
            ];
            let material = [vec![circle(80_000.0, n)], vec![point]];
            let outlines = Outlines::new(&material);
            for off in [-5_000.0, -2_000.0, 1_500.0, 6_000.0] {
                let ring = -libm::sqrt(80_000.0 * 80_000.0 - off * off);
                let s = line((0.0, -26_000.0), (off, ring));
                let s = outlines.squared(&s, false).unwrap();
                assert!(lean(&s).abs() < 0.35, "{n}, {off}: {}°", lean(&s));
                assert!(s.a.0.abs() < 30.0 && s.a.1 < -25_900.0, "{:?}", s.a);
                // The same the other way about.
                let s = outlines.squared(&line(s.b, s.a), true).unwrap();
                assert!(lean(&s).abs() < 0.35, "{n}, {off}: {}°", lean(&s));
            }
        }
    }

    #[test]
    fn a_bar_between_two_sides_goes_halfway_along_them() {
        // A block 40 mm wide, 30 mm under a window's side that begins 10 mm
        // to the right of its left end: they run along each other for 30 mm.
        let material = [
            vec![block(-10_000, -80_000, 60_000, -50_000)],
            vec![block(-20_000, -20_000, 20_000, 20_000)],
        ];
        let outlines = Outlines::new(&material);
        for x in [-10_000.0, 5_000.0, 20_000.0] {
            let s = line((x, -20_000.0), (x, -50_000.0));
            let s = outlines.squared(&s, true).unwrap();
            // A hair past the ends counts as beside them.
            assert!((s.a.0 - 5_000.0).abs() < 1_000.0, "{x}: {:?}", s.a);
            assert!(lean(&s).abs() < 0.1, "{x}: {}°", lean(&s));
        }
        // One that's there for what it holds stays where it is.
        let s = line((15_000.0, -20_000.0), (15_500.0, -50_000.0));
        let s = outlines.squared(&s, false).unwrap();
        assert!((s.a.0 - 15_000.0).abs() < 300.0, "{:?}", s.a);
        assert!(lean(&s).abs() < 0.1, "{}°", lean(&s));
    }

    #[test]
    fn a_bar_between_two_rings_stays_where_its_put() {
        let material = [vec![circle(60_000.0, 720)], vec![circle(40_000.0, 512)]];
        let outlines = Outlines::new(&material);
        for degrees in [0.0_f64, 33.0, 90.0, 201.0, 359.0] {
            let a = degrees.to_radians();
            let on = |r: f64, a: f64| (r * libm::cos(a), r * libm::sin(a));
            let s = line(on(40_000.0, a), on(60_000.0, a + 0.02));
            for slide in [false, true] {
                let s = outlines.squared(&s, slide).unwrap();
                let turn = |p: P| {
                    let d = libm::atan2(p.1, p.0).to_degrees() - degrees;
                    (d + 540.0).rem_euclid(360.0) - 180.0
                };
                assert!(turn(s.a).abs() < 1.0, "{degrees}: {}", turn(s.a));
                assert!((turn(s.a) - turn(s.b)).abs() < 0.3, "{degrees}");
            }
        }
    }

    #[test]
    fn a_point_is_as_wide_as_a_bar_some_way_in() {
        // A point of 53° that looks up: it's 2.5 mm wide 2.5 mm down.
        let point = vec![
            Point::new(0, 0),
            Point::new(20_000, 40_000),
            Point::new(-20_000, 40_000),
        ];
        let material = [vec![block(-50_000, -60_000, 50_000, -40_000)], vec![point]];
        let outlines = Outlines::new(&material);
        let deep =
            |x: f64, y: f64, way: f64, most: f64| outlines.depth((x, y), (0.0, way), 2_500.0, most);
        for x in [0.0, 500.0, -1_000.0] {
            let from = 2.0 * f64::abs(x);
            let down = deep(x, from, 1.0, 9_000.0).unwrap();
            assert!((from + down - 2_500.0).abs() <= STEP, "{x}: {down}");
        }
        assert_eq!(deep(0.0, 0.0, 1.0, 2_000.0), None);
        // At a flat side it's as wide at once, right up to its corner.
        for x in [0.0, 30_000.0, 49_900.0] {
            for (y, way) in [(-40_000.0, -1.0), (-60_000.0, 1.0)] {
                assert!(deep(x, y, way, 9_000.0).unwrap() < STEP, "{x}, {y}");
            }
        }
    }

    #[test]
    fn an_end_on_no_outline_leaves_a_bar_as_it_is() {
        let material = [vec![circle(60_000.0, 720)]];
        let outlines = Outlines::new(&material);
        let s = line((0.0, 0.0), (0.0, -60_000.0));
        assert!(outlines.squared(&s, true).is_none());
    }
}
