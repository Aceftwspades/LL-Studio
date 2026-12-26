//! Where a drawn shape's fixings go: its hang hole, spacers, registration
//! pins and layer number, all on a line inside its edge, behind the frame.
//!
//! - **Hang hole:** straight above the middle of the shape (its area's
//!   centre), so the piece hangs level: in a heart's cleft, not on one of its
//!   lobes. Where the shape is open above its middle (a U), at its highest
//!   point.
//! - **Spacers:** 1, 3, 5 and 7 eighths of the way round from there, as on a
//!   round piece (45°, 135°, 225° and 315°).
//! - **Pins:** a quarter and two thirds of the way round, a round piece's 0°
//!   and 150°: not opposite each other, so the layers fit only one way.
//! - **Layer number:** at the lowest point.
//!
//! One that would come too near another (at a point, or where the shape is
//! narrow) moves along the line until it doesn't.
//!
//! A ring of dots ([`rim_dots`]) fills what's left of the line, on a
//! rectangle too.

use crate::pipeline::{SPACER, label_centre, pin_centres, silhouette_inset, spacer_centres};
use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_model::project::Outline;

/// A drawn shape's fixings, µm.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Places {
    pub(crate) spacers: Vec<Point>,
    pub(crate) pins: Vec<Point>,
    pub(crate) label: Option<Point>,
}

/// How far apart two of them stay, µm between their centres: a spacer and
/// the hang hole (it shows through the hole at a slant), and the rest.
const CLEAR_OF_HANG: i32 = 16_000;
const CLEAR: i32 = 14_000;

/// A drawn `outline`'s fixings; none if it's nowhere wide enough.
pub(crate) fn places(outline: &Outline) -> Places {
    let Some(ring) = silhouette_inset(outline, SPACER.1) else {
        return Places::default();
    };
    let track = Track::new(ring);
    let hang = hang_hole(outline, SPACER.1);
    let start = hang.map_or(0.0, |h| track.nearest(h));
    let mut taken: Vec<(Point, i32)> = hang.map(|h| (h, CLEAR_OF_HANG)).into_iter().collect();
    let mut put = |s: f64| {
        let p = track.clear(s, &taken);
        taken.push((p, CLEAR));
        p
    };
    let spacers = [1.0, 3.0, 5.0, 7.0]
        .map(|k| put(start + track.length * k / 8.0))
        .to_vec();
    let pins = [1.0 / 4.0, 2.0 / 3.0]
        .map(|k| put(start + track.length * k))
        .to_vec();
    let label = track.end(false).map(|p| put(track.nearest(p)));
    Places {
        spacers,
        pins,
        label,
    }
}

/// Where a drawn `outline`'s hang hole goes, `inset` µm inside its edge.
pub(crate) fn hang_hole(outline: &Outline, inset: i32) -> Option<Point> {
    let track = Track::new(silhouette_inset(outline, inset)?);
    let whole = silhouette_inset(outline, 0)?;
    let (_, h) = outline.size();
    let (cx, cy) = middle(&whole);
    // Clear above the middle, or it wouldn't hang straight (or the right way
    // up). Hung on a nail, a heart 6 mm above its middle is level within a
    // few degrees.
    let above = track.crossings(cx).into_iter().min_by(f64::total_cmp);
    above
        .filter(|y| cy - y >= f64::from(h) / 30.0)
        .map(|y| point(cx, y))
        .or_else(|| track.end(true))
}

/// Where a ring of dots, `dot` µm across, goes on an `outline` that isn't
/// round: `inset` µm inside its edge, as close as `count` of them all the way
/// round would be, and clear of all else that's there. Between two of those
/// they're spread evenly.
pub(crate) fn rim_dots(outline: &Outline, inset: i32, dot: i32, count: u32) -> Vec<Point> {
    /// Looked at every so many µm along the line.
    const EVERY: f64 = 500.0;
    let Some(ring) = silhouette_inset(outline, inset) else {
        return Vec::new();
    };
    let track = Track::new(ring);
    let mut taken: Vec<Point> = spacer_centres(outline);
    taken.extend(pin_centres(outline));
    taken.extend(label_centre(outline));
    taken.extend(match outline {
        Outline::Silhouette { .. } => hang_hole(outline, SPACER.1),
        _ => Some(Point::new(0, SPACER.1 - outline.size().1 / 2)),
    });
    let far = |p: Point, from: &[Point], d: i32| {
        let least = i64::from(d) * i64::from(d);
        from.iter().all(|q| p.dist2(*q) >= least)
    };
    let free = |s: f64| far(track.at(s), &taken, CLEAR);
    // From a place that's taken, all the way round to it again.
    let Some(start) = taken.first().map(|p| track.nearest(*p)) else {
        return Vec::new();
    };
    // Where it turns from taken to free, or back, between `a` and `b`.
    let turn = |mut a: f64, mut b: f64| {
        let first = free(a);
        for _ in 0..12 {
            let m = f64::midpoint(a, b);
            if free(m) == first {
                a = m;
            } else {
                b = m;
            }
        }
        if first { a } else { b }
    };
    let step = track.length / f64::from(count.max(1));
    let mut out: Vec<Point> = Vec::new();
    let mut from: Option<f64> = None;
    let mut s = start;
    while s < start + track.length {
        let next = (s + EVERY).min(start + track.length);
        match (from, free(next)) {
            (None, true) => from = Some(turn(s, next)),
            (Some(a), false) => {
                let span = turn(s, next) - a;
                let gaps = libm::floor(span / step);
                let mut k = 0.0;
                while k <= gaps {
                    let along = if gaps > 0.0 {
                        span * k / gaps
                    } else {
                        span / 2.0
                    };
                    let p = track.at(a + along);
                    // Where the shape is narrow, one from its other side may
                    // be there already.
                    if far(p, &out, 2 * dot) {
                        out.push(p);
                    }
                    k += 1.0;
                }
                from = None;
            }
            _ => {}
        }
        s = next;
    }
    out
}

/// The centre of `ring`'s area.
fn middle(ring: &[Point]) -> (f64, f64) {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    // From a point of its own, to keep the numbers small.
    let o = ring.first().map_or((0.0, 0.0), at);
    for k in 0..ring.len() {
        let (p, q) = (at(&ring[k]), at(&ring[(k + 1) % ring.len()]));
        let (px, py) = (p.0 - o.0, p.1 - o.1);
        let (qx, qy) = (q.0 - o.0, q.1 - o.1);
        let c = px * qy - qx * py;
        a += c;
        x += (px + qx) * c;
        y += (py + qy) * c;
    }
    if a.abs() < 1.0 {
        return o;
    }
    (o.0 + x / (3.0 * a), o.1 + y / (3.0 * a))
}

fn at(p: &Point) -> (f64, f64) {
    (f64::from(p.x), f64::from(p.y))
}

#[expect(clippy::cast_possible_truncation, reason = "within the piece")]
fn point(x: f64, y: f64) -> Point {
    Point::new(x.round_ties_even() as i32, y.round_ties_even() as i32)
}

/// A closed line, measured along its length clockwise on screen.
struct Track {
    ring: Vec<Point>,
    /// How far along each point is, µm.
    along: Vec<f64>,
    length: f64,
}

impl Track {
    fn new(mut ring: Vec<Point>) -> Self {
        if area2(&ring) < 0 {
            ring.reverse();
        }
        let mut length = 0.0;
        let mut along = Vec::with_capacity(ring.len());
        for k in 0..ring.len() {
            along.push(length);
            let (p, q) = (at(&ring[k]), at(&ring[(k + 1) % ring.len()]));
            length += libm::hypot(q.0 - p.0, q.1 - p.1);
        }
        Self {
            ring,
            along,
            length,
        }
    }

    /// The sides: where each starts, both ends, and its length.
    fn sides(&self) -> impl Iterator<Item = (f64, (f64, f64), (f64, f64), f64)> + '_ {
        (0..self.ring.len()).map(|k| {
            let (p, q) = (at(&self.ring[k]), at(&self.ring[(k + 1) % self.ring.len()]));
            (self.along[k], p, q, libm::hypot(q.0 - p.0, q.1 - p.1))
        })
    }

    /// The point `s` µm along it (past the end, round again).
    fn at(&self, s: f64) -> Point {
        let s = if self.length > 0.0 {
            s - libm::floor(s / self.length) * self.length
        } else {
            0.0
        };
        let k = self.along.partition_point(|a| *a <= s).saturating_sub(1);
        let (p, q) = (at(&self.ring[k]), at(&self.ring[(k + 1) % self.ring.len()]));
        let l = libm::hypot(q.0 - p.0, q.1 - p.1);
        let t = if l > 0.0 {
            (s - self.along[k]) / l
        } else {
            0.0
        };
        point(p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
    }

    /// How far along it comes nearest `to`.
    fn nearest(&self, to: Point) -> f64 {
        let (x, y) = at(&to);
        let mut best = (f64::MAX, 0.0);
        for (s, p, q, l) in self.sides() {
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let t = if l > 0.0 {
                (((x - p.0) * dx + (y - p.1) * dy) / (l * l)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = libm::hypot(p.0 + t * dx - x, p.1 + t * dy - y);
            if d < best.0 {
                best = (d, s + t * l);
            }
        }
        best.1
    }

    /// The heights where the vertical line at `x` crosses it.
    fn crossings(&self, x: f64) -> Vec<f64> {
        self.sides()
            .filter(|(_, p, q, _)| (p.0 <= x) != (q.0 <= x))
            .map(|(_, p, q, _)| p.1 + (x - p.0) / (q.0 - p.0) * (q.1 - p.1))
            .collect()
    }

    /// Its highest or lowest point: the middle of the stretch there if it's
    /// flat.
    fn end(&self, top: bool) -> Option<Point> {
        let ys = self.ring.iter().map(|p| p.y);
        let y = f64::from(if top { ys.min()? } else { ys.max()? });
        // Half a millimetre in, so a point or a curve has a stretch too.
        let level = if top { y + 500.0 } else { y - 500.0 };
        let mut xs: Vec<f64> = self
            .sides()
            .filter(|(_, p, q, _)| (p.1 <= level) != (q.1 <= level))
            .map(|(_, p, q, _)| p.0 + (level - p.1) / (q.1 - p.1) * (q.0 - p.0))
            .collect();
        xs.sort_by(f64::total_cmp);
        let widest = xs
            .chunks_exact(2)
            .map(|c| (c[0], c[1]))
            .reduce(|a, b| if b.1 - b.0 > a.1 - a.0 + 1.0 { b } else { a })?;
        Some(point(f64::midpoint(widest.0, widest.1), y))
    }

    /// The place at `s`, or the nearest one along that keeps its distance
    /// from all `taken`; at `s` if none does.
    fn clear(&self, s: f64, taken: &[(Point, i32)]) -> Point {
        let free = |p: &Point| {
            taken
                .iter()
                .all(|(q, d)| p.dist2(*q) >= i64::from(*d) * i64::from(*d))
        };
        let step = 1_000.0;
        let mut off = 0.0;
        while off <= self.length / 2.0 {
            for s in [s + off, s - off] {
                let p = self.at(s);
                if free(&p) {
                    return p;
                }
            }
            off += step;
        }
        self.at(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;
    use std::sync::Arc;

    fn shape(points: &[(f64, f64)], size: f64) -> Outline {
        #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
        let v = |v: f64| (v * size * 500.0).round() as i32;
        let points: Vec<(i32, i32)> = points.iter().map(|p| (v(p.0), v(p.1))).collect();
        let span = |f: fn(&(i32, i32)) -> i32| {
            let (a, b) = (points.iter().map(f).min(), points.iter().map(f).max());
            Um::new_checked(i64::from(b.unwrap() - a.unwrap())).unwrap()
        };
        Outline::Silhouette {
            w: span(|p| p.0),
            h: span(|p| p.1),
            frame: Um::new_checked(18_000).unwrap(),
            regions: Arc::new(Vec::new()),
            points: Arc::new(points),
        }
    }

    fn heart() -> Vec<(f64, f64)> {
        (0..120)
            .map(|k| {
                let t = f64::from(k) * core::f64::consts::TAU / 120.0;
                let s = libm::sin(t);
                let c = |n: f64| libm::cos(n * t);
                (
                    s * s * s,
                    -(13.0 * c(1.0) - 5.0 * c(2.0) - 2.0 * c(3.0) - c(4.0)) / 16.0,
                )
            })
            .collect()
    }

    const FIR: [(f64, f64); 7] = [
        (0.0, -1.0),
        (0.4, -0.2),
        (0.2, -0.2),
        (0.8, 1.0),
        (-0.8, 1.0),
        (-0.2, -0.2),
        (-0.4, -0.2),
    ];

    #[test]
    fn a_heart_hangs_from_its_cleft_and_a_u_from_its_top() {
        let hang = hang_hole(&shape(&heart(), 200.0), 9_000).unwrap();
        // Between the lobes, a little under the cleft, not on top of one.
        assert!(hang.x.abs() < 1_500, "{hang:?}");
        assert!((-55_000..-20_000).contains(&hang.y), "{hang:?}");
        // Over its middle a U has only its bottom: that would turn it over.
        let u = [
            (-1.0, -1.0),
            (-0.5, -1.0),
            (-0.5, 0.5),
            (0.5, 0.5),
            (0.5, -1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
        ];
        let hang = hang_hole(&shape(&u, 200.0), 9_000).unwrap();
        assert_eq!((hang.x.abs(), hang.y), (75_000, -91_000));
    }

    #[test]
    fn fixings_keep_their_distance_on_a_pointed_shape() {
        for o in [
            shape(&FIR, 200.0),
            shape(&heart(), 200.0),
            shape(&heart(), 120.0),
        ] {
            let p = places(&o);
            assert_eq!((p.spacers.len(), p.pins.len()), (4, 2));
            let mut all: Vec<Point> = hang_hole(&o, 9_000).into_iter().collect();
            all.extend(p.spacers.iter().chain(&p.pins).copied());
            all.extend(p.label);
            assert_eq!(all.len(), 8);
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    let least = i64::from(CLEAR) * i64::from(CLEAR);
                    assert!(a.dist2(*b) >= least, "{a:?} and {b:?}");
                }
            }
            // The spacers stand round the middle, two to a side.
            let right = p.spacers.iter().filter(|p| p.x > 0).count();
            assert_eq!(right, 2, "{:?}", p.spacers);
            // The number's at the bottom.
            let (_, h) = o.size();
            assert!(p.label.unwrap().y > h / 5, "{:?}", p.label);
        }
    }

    #[test]
    fn dots_go_round_the_rim_clear_of_everything_in_it() {
        let um = |v: i64| Um::new_checked(v).unwrap();
        let rect = |w: i64, h: i64| Outline::RoundedRect {
            w: um(w),
            h: um(h),
            r: um(10_000),
            frame: None,
        };
        for (o, least) in [
            (rect(150_000, 200_000), 20),
            (rect(90_000, 120_000), 8),
            (rect(220_000, 290_000), 20),
            (shape(&FIR, 200.0), 12),
            (shape(&heart(), 200.0), 16),
            (shape(&heart(), 120.0), 8),
        ] {
            let dots = rim_dots(&o, 9_000, 4_000, 24);
            assert!((least..=24).contains(&dots.len()), "{} dots", dots.len());
            let mut else_there = spacer_centres(&o);
            else_there.extend(pin_centres(&o));
            else_there.extend(label_centre(&o));
            let least = |d: i32| i64::from(d) * i64::from(d);
            for (k, p) in dots.iter().enumerate() {
                for q in &else_there {
                    assert!(p.dist2(*q) >= least(CLEAR - 5), "{p:?} and {q:?}");
                }
                for q in &dots[..k] {
                    assert!(p.dist2(*q) >= least(8_000), "{p:?} and {q:?}");
                }
            }
            // Along a rectangle's top, those on the left mirror those on
            // the right (the pins aren't opposite each other).
            if let Outline::RoundedRect { h, .. } = o {
                let top = |p: &&Point| p.y < 10_000 - h.get() / 2;
                assert!(dots.iter().filter(top).count() >= 2);
                for p in dots.iter().filter(top) {
                    let twin = Point::new(-p.x, p.y);
                    assert!(
                        dots.iter().any(|q| q.dist2(twin) < 20 * 20),
                        "{p:?} has no twin"
                    );
                }
            }
        }
    }

    #[test]
    fn a_drawn_circle_has_a_round_pieces_places() {
        let ring: Vec<(f64, f64)> = (0..360)
            .map(|k| {
                let a = f64::from(k).to_radians();
                (libm::cos(a), libm::sin(a))
            })
            .collect();
        let drawn = shape(&ring, 200.0);
        let round = Outline::Circle {
            diameter: Um::new_checked(200_000).unwrap(),
        };
        let near = |a: &[Point], b: &[Point]| {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) {
                assert!(a.dist2(*b) < 300 * 300, "{a:?} and {b:?}");
            }
        };
        near(
            &places(&drawn).spacers,
            &crate::pipeline::spacer_centres(&round),
        );
        near(&places(&drawn).pins, &crate::pipeline::pin_centres(&round));
        let label = crate::pipeline::label_centre(&round);
        near(&[places(&drawn).label.unwrap()], &[label.unwrap()]);
    }
}
