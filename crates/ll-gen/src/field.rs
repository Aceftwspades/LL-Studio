//! Scalar fields and their contours (PLAN §4's fields, M3b): marching
//! squares on a grid, the region {f ≤ t} as shapes ready to cut.
//!
//! - **Marching squares:** f sampled on a square grid, every edge where it
//!   crosses t interpolated linearly; an ambiguous (saddle) cell is decided
//!   by its centre's value. The grid's border is taken as outside, so every
//!   contour closes. Contours run with the region on their left, so outer
//!   boundaries and the holes in them wind opposite ways and a non-zero
//!   union of the loops is exactly the region.
//! - **Refined:** where the field itself is at hand, each crossing is found
//!   on it to within a thousandth of a step, mostly in two or three looks.
//! - **Simplified:** each loop is thinned (Ramer–Douglas–Peucker, 10 µm)
//!   before it's handed on.
//!
//! The fields themselves live with their families: escape time (Julia
//! sets) in [`crate::julia`].
//!
//! Lengths are µm; the piece is centred on (0, 0), y down.

use crate::lace::round;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};
use std::collections::BTreeMap;

/// Samples of a field on a grid of `nx + 1` × `ny + 1` nodes `step` µm
/// apart, from (x0, y0).
pub struct Grid {
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    step: f64,
    v: Vec<f64>,
}

/// A refining function: the field itself, evaluated anywhere.
pub type Refine<'a> = &'a dyn Fn(f64, f64) -> f64;

impl Grid {
    /// `f` sampled over the box (x0, y0)–(x1, y1) µm at `step` µm (the box
    /// grows to a whole number of steps).
    pub fn sample(
        (x0, y0): (f64, f64),
        (x1, y1): (f64, f64),
        step: f64,
        f: impl Fn(f64, f64) -> f64,
    ) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a grid's cell count, at least one"
        )]
        let cells = |a: f64, b: f64| (libm::ceil((b - a) / step) as usize).max(1);
        let (nx, ny) = (cells(x0, x1), cells(y0, y1));
        let mut v = Vec::with_capacity((nx + 1) * (ny + 1));
        for j in 0..=ny {
            for i in 0..=nx {
                #[expect(clippy::cast_precision_loss, reason = "grid indices")]
                let (x, y) = (x0 + i as f64 * step, y0 + j as f64 * step);
                v.push(f(x, y));
            }
        }
        Self {
            x0,
            y0,
            nx,
            ny,
            step,
            v,
        }
    }

    /// `f` sampled as [`Grid::sample`] does at `step`, but finely only
    /// where its zero level could pass: first on a grid `coarse` steps
    /// apart, then at `step` in those of its cells that the level may
    /// cross, or that straddle `f64::MAX` (outside).
    ///
    /// Which those are follows from `bend`, the fastest f's slope changes in
    /// any direction, per µm: in a cell of side h, f is within bend·h²/4 of
    /// a blend of its corners, linear each way. Where all four are farther
    /// than that from zero, and on one side of it, f keeps that side all
    /// over the cell. Its fine nodes take the first corner's value, and the
    /// loops come out as a full sample's.
    pub fn sample_adaptive(
        (x0, y0): (f64, f64),
        (x1, y1): (f64, f64),
        step: f64,
        coarse: usize,
        bend: f64,
        f: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let k = coarse.max(1);
        #[expect(clippy::cast_precision_loss, reason = "a small factor")]
        let cstep = step * k as f64;
        let rough = Self::sample((x0, y0), (x1, y1), cstep, &f);
        let (nx, ny) = (rough.nx * k, rough.ny * k);
        let reach = bend * cstep * cstep / 4.0;
        let mut v = vec![0.0; (nx + 1) * (ny + 1)];
        let mut done = vec![false; v.len()];
        let mut placed = vec![false; v.len()];
        for cj in 0..rough.ny {
            for ci in 0..rough.nx {
                let corners = [
                    rough.at(ci, cj),
                    rough.at(ci + 1, cj),
                    rough.at(ci + 1, cj + 1),
                    rough.at(ci, cj + 1),
                ];
                let outside = corners.iter().filter(|c| **c >= f64::MAX).count();
                let under = corners.iter().filter(|c| **c < -reach).count();
                let over = corners.iter().filter(|c| **c > reach).count();
                let active = (outside > 0 && outside < 4) || (under < 4 && over < 4);
                for jj in 0..=k {
                    for ii in 0..=k {
                        let (i, j) = (ci * k + ii, cj * k + jj);
                        let at = j * (nx + 1) + i;
                        if active && !done[at] {
                            #[expect(clippy::cast_precision_loss, reason = "grid indices")]
                            let (x, y) = (x0 + i as f64 * step, y0 + j as f64 * step);
                            v[at] = f(x, y);
                            done[at] = true;
                        } else if !done[at] && !placed[at] {
                            v[at] = corners[0];
                            placed[at] = true;
                        }
                    }
                }
            }
        }
        Self {
            x0,
            y0,
            nx,
            ny,
            step,
            v,
        }
    }

    /// The same field with its sign turned about; outside stays outside.
    pub(crate) fn turned_about(mut self) -> Self {
        for v in &mut self.v {
            if *v < f64::MAX {
                *v = -*v;
            }
        }
        self
    }

    /// A square grid of `cells` steps a side from `from`, outside all over:
    /// for [`Grid::inside`] and [`Grid::set`] to fill where it isn't.
    pub(crate) fn outside(from: (f64, f64), step: f64, cells: usize) -> Self {
        Self {
            x0: from.0,
            y0: from.1,
            nx: cells,
            ny: cells,
            step,
            v: vec![f64::INFINITY; (cells + 1) * (cells + 1)],
        }
    }

    /// The nodes from `lo` to `hi` (both included) are inside, but for those
    /// already [`Grid::set`].
    pub(crate) fn inside(&mut self, lo: (usize, usize), hi: (usize, usize)) {
        let across = self.nx + 1;
        for j in lo.1..=hi.1.min(self.ny) {
            for v in &mut self.v[j * across + lo.0..=j * across + hi.0.min(self.nx)] {
                if v.is_infinite() {
                    *v = f64::NEG_INFINITY;
                }
            }
        }
    }

    /// Samples `f` at the nodes from `lo` to `hi` (both included), but for
    /// those already sampled.
    pub(crate) fn set(
        &mut self,
        lo: (usize, usize),
        hi: (usize, usize),
        f: impl Fn(f64, f64) -> f64,
    ) {
        for j in lo.1..=hi.1.min(self.ny) {
            for i in lo.0..=hi.0.min(self.nx) {
                #[expect(clippy::cast_precision_loss, reason = "grid indices")]
                let (x, y) = self.pos(i as f64, j as f64);
                let v = &mut self.v[j * (self.nx + 1) + i];
                if v.is_infinite() {
                    *v = f(x, y);
                }
            }
        }
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        self.v[j * (self.nx + 1) + i]
    }

    fn pos(&self, i: f64, j: f64) -> (f64, f64) {
        (self.x0 + i * self.step, self.y0 + j * self.step)
    }

    /// The field's values at its saddles: the interior nodes whose eight
    /// neighbours, taken round, rise above and fall below them at least
    /// four times (nodes beside an outside one are skipped).
    pub fn saddles(&self) -> Vec<f64> {
        const RING: [(i64, i64); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let mut out = Vec::new();
        for j in 1..self.ny {
            for i in 1..self.nx {
                let c = self.at(i, j);
                if c >= f64::MAX {
                    continue;
                }
                let mut above = [false; 8];
                let mut ok = true;
                for (k, (di, dj)) in RING.iter().enumerate() {
                    let (Ok(x), Ok(y)) = (
                        usize::try_from(i64::try_from(i).unwrap_or(0) + di),
                        usize::try_from(i64::try_from(j).unwrap_or(0) + dj),
                    ) else {
                        ok = false;
                        break;
                    };
                    let v = self.at(x, y);
                    if v >= f64::MAX {
                        ok = false;
                        break;
                    }
                    above[k] = v > c;
                }
                if !ok {
                    continue;
                }
                let changes = (0..8).filter(|&k| above[k] != above[(k + 1) % 8]).count();
                if changes >= 4 {
                    out.push(c);
                }
            }
        }
        out
    }

    /// The box round the nodes where the field is at most `t` (none if
    /// there are none).
    pub fn bounds_below(&self, t: f64) -> Option<((f64, f64), (f64, f64))> {
        let mut b: Option<((f64, f64), (f64, f64))> = None;
        for j in 0..=self.ny {
            for i in 0..=self.nx {
                if self.at(i, j) <= t {
                    #[expect(clippy::cast_precision_loss, reason = "grid indices")]
                    let p = self.pos(i as f64, j as f64);
                    b = Some(match b {
                        None => (p, p),
                        Some((lo, hi)) => (
                            (lo.0.min(p.0), lo.1.min(p.1)),
                            (hi.0.max(p.0), hi.1.max(p.1)),
                        ),
                    });
                }
            }
        }
        b
    }

    /// The region {f ≤ t} as closed loops, µm, the region on each loop's
    /// left; nodes on the grid's border count as outside. With `refine`,
    /// each crossing is found on the field itself rather than by
    /// interpolation, so every vertex lies on the level to within a
    /// thousandth of a step.
    pub fn loops(&self, t: f64, refine: Option<Refine<'_>>) -> Vec<Vec<(f64, f64)>> {
        type Key = (usize, usize, bool);
        let (nx, ny) = (self.nx, self.ny);
        let interior = |i: usize, j: usize| i > 0 && j > 0 && i < nx && j < ny;
        let inside = |i: usize, j: usize| interior(i, j) && self.at(i, j) <= t;
        // Where the level crosses the edge from node a to node b.
        let cross = |a: (usize, usize), b: (usize, usize)| -> (f64, f64) {
            #[expect(clippy::cast_precision_loss, reason = "grid indices")]
            let (pa, pb) = (
                self.pos(a.0 as f64, a.1 as f64),
                self.pos(b.0 as f64, b.1 as f64),
            );
            let at = |s: f64| (pa.0 + s * (pb.0 - pa.0), pa.1 + s * (pb.1 - pa.1));
            if !interior(a.0, a.1) || !interior(b.0, b.1) {
                return at(0.5);
            }
            let (fa, fb) = (self.at(a.0, a.1), self.at(b.0, b.1));
            match refine {
                Some(f) => at(passes(
                    |s| {
                        let p = at(s);
                        f(p.0, p.1) - t
                    },
                    (fa - t, fb - t),
                )),
                None => {
                    let s = if (fb - fa).abs() < 1e-300 {
                        0.5
                    } else {
                        ((t - fa) / (fb - fa)).clamp(0.0, 1.0)
                    };
                    at(s)
                }
            }
        };
        // Directed segments from one edge crossing to the next, the inside
        // on the left.
        let mut next: BTreeMap<Key, Key> = BTreeMap::new();
        let mut point: BTreeMap<Key, (f64, f64)> = BTreeMap::new();
        for j in 0..ny {
            for i in 0..nx {
                // Corners: a (i, j), b (i+1, j), c (i+1, j+1), d (i, j+1);
                // edges: bottom (a–b) = (i, j, h), right (b–c) = (i+1, j, v),
                // top (d–c) = (i, j+1, h), left (a–d) = (i, j, v).
                let (a, b, c, d) = (
                    inside(i, j),
                    inside(i + 1, j),
                    inside(i + 1, j + 1),
                    inside(i, j + 1),
                );
                let code =
                    u8::from(a) | (u8::from(b) << 1) | (u8::from(c) << 2) | (u8::from(d) << 3);
                if code == 0 || code == 15 {
                    continue;
                }
                let bottom = (i, j, true);
                let right = (i + 1, j, false);
                let top = (i, j + 1, true);
                let left = (i, j, false);
                let mut seg = |from: Key, to: Key| {
                    next.insert(from, to);
                };
                // Walking with the inside on the left: in a frame with i to
                // the right and j up, the loop around an inside corner runs
                // counter-clockwise.
                match code {
                    1 => seg(left, bottom),
                    2 => seg(bottom, right),
                    3 => seg(left, right),
                    4 => seg(right, top),
                    5 | 10 => {
                        // A saddle: the centre's value decides whether the
                        // two inside corners join.
                        let centre = (self.at(i, j)
                            + self.at(i + 1, j)
                            + self.at(i + 1, j + 1)
                            + self.at(i, j + 1))
                            / 4.0;
                        let joined = centre <= t;
                        match (code, joined) {
                            (5, true) => {
                                seg(left, top);
                                seg(right, bottom);
                            }
                            (5, false) => {
                                seg(left, bottom);
                                seg(right, top);
                            }
                            (_, true) => {
                                seg(bottom, left);
                                seg(top, right);
                            }
                            (_, false) => {
                                seg(bottom, right);
                                seg(top, left);
                            }
                        }
                    }
                    6 => seg(bottom, top),
                    7 => seg(left, top),
                    8 => seg(top, left),
                    9 => seg(top, bottom),
                    11 => seg(top, right),
                    12 => seg(right, left),
                    13 => seg(right, bottom),
                    14 => seg(bottom, left),
                    _ => {}
                }
                for k in [bottom, right, top, left] {
                    let (p, q) = if k.2 {
                        ((k.0, k.1), (k.0 + 1, k.1))
                    } else {
                        ((k.0, k.1), (k.0, k.1 + 1))
                    };
                    // Only edges the level crosses carry a point.
                    if inside(p.0, p.1) != inside(q.0, q.1) {
                        point.entry(k).or_insert_with(|| cross(p, q));
                    }
                }
            }
        }
        let mut loops = Vec::new();
        while let Some((&start, _)) = next.iter().next() {
            let mut ring = Vec::new();
            let mut k = start;
            while let Some(to) = next.remove(&k) {
                ring.push(point[&k]);
                k = to;
                if k == start {
                    break;
                }
            }
            if ring.len() >= 3 {
                loops.push(ring);
            }
        }
        loops
    }
}

/// Where between 0 and 1 `f` passes zero, to within a thousandth. `ends` are
/// its values at 0 and at 1, one above zero and one not.
///
/// Two or three looks where `f` is all but straight there, and never more
/// than a dozen or so, whatever it's like: halving alone would take ten.
fn passes(f: impl Fn(f64) -> f64, ends: (f64, f64)) -> f64 {
    const CLOSE: f64 = 1.0 / 1024.0;
    // Each end and its value, the one that isn't above zero first.
    let (mut a, mut b): (Look, Look) = if ends.0 <= 0.0 {
        ((0.0, ends.0), (1.0, ends.1))
    } else {
        ((1.0, ends.1), (0.0, ends.0))
    };
    // The end left behind last, and how much may be left after a look.
    let (mut c, mut left) = (None, 4.0_f64);
    loop {
        let wide = b.0 - a.0;
        if wide.abs() <= CLOSE {
            return a.0 + chord(a, b) * wide;
        }
        // Where it should be, and a hair toward the farther end: so a good
        // guess comes down just past the zero, and the next look brings the
        // other end in to it.
        let hair = 0.4 * CLOSE / wide.abs();
        let s = c.and_then(|c| bend(a, b, c)).unwrap_or(chord(a, b));
        let s = if s < 0.5 { s + hair } else { s - hair };
        // Where the guesses are no good, what's left halves all the same,
        // but for the two looks they had to begin with.
        left *= 0.5;
        let most = (left / wide.abs()).max(0.5);
        let at = a.0 + s.clamp(1.0 - most, most) * wide;
        let v = f(at);
        if v <= 0.0 {
            (c, a) = (Some(a), (at, v));
        } else {
            (c, b) = (Some(b), (at, v));
        }
    }
}

/// A place, and what a function is there.
type Look = (f64, f64);

/// Past any value of a field: outside the window, where there's none.
const FAR: f64 = 1e300;

/// How far from `a` to `b` a straight line through both passes zero; half
/// way when one of them has no value.
fn chord(a: Look, b: Look) -> f64 {
    if a.1 < -FAR || b.1 > FAR {
        0.5
    } else {
        a.1 / (a.1 - b.1)
    }
}

/// The same for the curve through `a`, `b` and `c`, a place outside the two
/// (the place as a parabola of the value). None if the values don't rise
/// from each to the next, or the curve passes zero outside.
fn bend(a: Look, b: Look, c: Look) -> Option<f64> {
    let past = (c.0 - a.0) / (b.0 - a.0);
    let before = past < 0.0 && c.1 < a.1 && c.1 > -FAR;
    let after = past > 1.0 && c.1 > b.1 && c.1 < FAR;
    if !(before || after) || a.1 < -FAR || b.1 > FAR {
        return None;
    }
    let (p, q, r) = (a.1, b.1, c.1);
    let s = (p * r) / ((q - p) * (q - r)) + past * (p * q) / ((r - p) * (r - q));
    (s > 0.0 && s < 1.0).then_some(s)
}

/// `t`, or the nearest level to it at least `delta` from every value in
/// `critical` (searched out to 40 steps of `delta`/4 either side; `t`
/// itself if none is clear). A level through a saddle pinches two regions
/// together at a point: cut there, they'd nearly touch.
pub fn clear_of(t: f64, critical: &[f64], delta: f64) -> f64 {
    let clear = |v: f64| critical.iter().all(|c| (v - c).abs() >= delta);
    if clear(t) {
        return t;
    }
    for k in 1..=40 {
        let d = f64::from(k) * delta / 4.0;
        for v in [t + d, t - d] {
            if clear(v) {
                return v;
            }
        }
    }
    t
}

/// Ramer–Douglas–Peucker on a closed ring, tolerance `tol`.
fn simplify(ring: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    fn rdp(p: &[(f64, f64)], tol: f64, out: &mut Vec<(f64, f64)>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = libm::hypot(dx, dy).max(1e-12);
        let (mut far, mut at) = (0.0, 0);
        for (k, q) in p.iter().enumerate().take(p.len() - 1).skip(1) {
            let d = ((q.0 - a.0) * dy - (q.1 - a.1) * dx).abs() / len;
            if d > far {
                (far, at) = (d, k);
            }
        }
        if far > tol {
            rdp(&p[..=at], tol, out);
            rdp(&p[at..], tol, out);
        } else {
            out.push(a);
        }
    }
    if ring.len() < 4 {
        return ring.to_vec();
    }
    // Split the ring at its first point and the point farthest from it.
    let far = (1..ring.len())
        .max_by(|&i, &j| {
            let d = |k: usize| libm::hypot(ring[k].0 - ring[0].0, ring[k].1 - ring[0].1);
            d(i).total_cmp(&d(j))
        })
        .unwrap_or(1);
    let mut out = Vec::new();
    let first: Vec<(f64, f64)> = ring[..=far].to_vec();
    let mut second: Vec<(f64, f64)> = ring[far..].to_vec();
    second.push(ring[0]);
    rdp(&first, tol, &mut out);
    rdp(&second, tol, &mut out);
    out
}

/// The region bounded by `loops` (from [`Grid::loops`]) as shapes (outer
/// rings with their holes), each loop simplified to `tol` µm first.
pub fn region(loops: &[Vec<(f64, f64)>], tol: f64) -> Result<Vec<Shape>, OpError> {
    let rings: Vec<Shape> = loops
        .iter()
        .map(|l| {
            let mut pts: Vec<Point> = simplify(l, tol)
                .iter()
                .map(|p| Point::new(round(p.0), round(p.1)))
                .collect();
            pts.dedup();
            vec![pts]
        })
        .filter(|s| s[0].len() >= 3)
        .collect();
    boolean(&rings, &[], Bool::Union)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::ops::total_area2;

    #[test]
    fn adaptive_sampling_gives_the_full_sample_s_loops() {
        // Two waves across each other, seen through a round window: cells
        // of every size, some of them all but touching.
        let (a, b) = (3.1e-4, 1.9e-4);
        let looks = core::cell::Cell::new(0_u32);
        let f = |x: f64, y: f64| {
            looks.set(looks.get() + 1);
            if libm::hypot(x, y) > 48_000.0 {
                return f64::MAX;
            }
            libm::sin(a * x + b * y) * libm::cos(a * y - b * x) + 0.01
        };
        let lo = (-50_000.0, -50_000.0);
        let hi = (50_000.0, 50_000.0);
        let full = Grid::sample(lo, hi, 250.0, f);
        let every = looks.replace(0);
        // Neither wave's slope changes by more than a² + b² per µm.
        let bend = 2.0 * (a * a + b * b);
        for coarse in [1, 4, 8, 20] {
            looks.set(0);
            let fast = Grid::sample_adaptive(lo, hi, 250.0, coarse, bend, f);
            if coarse == 4 {
                assert!(looks.get() < every / 2, "{} of {every}", looks.get());
            }
            assert_eq!(full.loops(0.0, None).len(), fast.loops(0.0, None).len());
            for (what, one, other) in [
                ("below", &full, &fast),
                (
                    "above",
                    &Grid::sample(lo, hi, 250.0, f).turned_about(),
                    &Grid::sample_adaptive(lo, hi, 250.0, coarse, bend, f).turned_about(),
                ),
            ] {
                let g = |x: f64, y: f64| {
                    let v = f(x, y);
                    if what == "above" && v < f64::MAX {
                        -v
                    } else {
                        v
                    }
                };
                assert_eq!(
                    region(&one.loops(0.0, Some(&g)), 10.0).unwrap(),
                    region(&other.loops(0.0, Some(&g)), 10.0).unwrap(),
                    "{what}, {coarse} steps apart"
                );
            }
        }
    }

    #[test]
    fn a_zero_is_found_in_a_few_looks() {
        use core::cell::Cell;
        let looks = Cell::new(0_u32);
        let mut most = 0;
        // Straight, bent, kinked, all but flat to one side, and cut off at
        // the window's edge; both ways round.
        type F = fn(f64, f64) -> f64;
        let shapes: [(F, u32); 5] = [
            (|s, z| 250.0 * (s - z), 2),
            (|s, z| (s - z) * (300.0 + 90.0 * s), 4),
            (|s, z| ((s - z) * 40.0).max((s - z) * 250.0), 13),
            (|s, z| if s > z { 1e-3 } else { 200.0 * (s - z) }, 13),
            (|s, z| if s > z { f64::MAX } else { -3.0 }, 13),
        ];
        for (f, few) in shapes {
            for k in 1..100 {
                let z = f64::from(k) / 100.0;
                for back in [false, true] {
                    looks.set(0);
                    let g = |s: f64| {
                        looks.set(looks.get() + 1);
                        f(if back { 1.0 - s } else { s }, z)
                    };
                    let at = passes(g, (g(0.0), g(1.0)));
                    let at = if back { 1.0 - at } else { at };
                    assert!((at - z).abs() <= 1.0 / 1024.0, "{at} for {z}");
                    assert!(looks.get() - 2 <= few, "{} looks for {z}", looks.get() - 2);
                    most = most.max(looks.get() - 2);
                }
            }
        }
        assert!(most > 3, "the hard ones take longer");
    }

    #[test]
    fn saddles_are_found_and_levels_kept_clear_of_them() {
        // f = x·y has one saddle, at the origin, value 0.
        let f = |x: f64, y: f64| x * y / 1.0e6;
        let g = Grid::sample((-10_000.0, -10_000.0), (10_000.0, 10_000.0), 500.0, f);
        let s = g.saddles();
        assert_eq!(s.len(), 1, "{s:?}");
        assert!(s[0].abs() < 1e-9);
        // A disc's field has none.
        let disc = |x: f64, y: f64| libm::hypot(x, y);
        let g = Grid::sample((-10_000.0, -10_000.0), (10_000.0, 10_000.0), 500.0, disc);
        assert!(g.saddles().is_empty());
        assert!((clear_of(0.01, &[0.0], 0.05) - 0.06).abs() < 1e-12);
        assert!((clear_of(0.3, &[0.0], 0.05) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn a_disc_field_contours_to_a_disc() {
        // f = |p| − 40 mm: the region {f ≤ 0} is a 40 mm disc.
        let f = |x: f64, y: f64| libm::hypot(x, y) - 40_000.0;
        let g = Grid::sample((-60_000.0, -60_000.0), (60_000.0, 60_000.0), 500.0, f);
        let r = region(&g.loops(0.0, None), 10.0).unwrap();
        assert_eq!(r.len(), 1);
        let a = total_area2(&r) as f64 / 2.0;
        let want = core::f64::consts::PI * 40_000.0 * 40_000.0;
        assert!((a / want - 1.0).abs() < 0.002, "{a} vs {want}");
    }

    #[test]
    fn an_annulus_keeps_its_hole() {
        // f = | |p| − 30 mm | − 10 mm: an annulus 20–40 mm.
        let f = |x: f64, y: f64| (libm::hypot(x, y) - 30_000.0).abs() - 10_000.0;
        let g = Grid::sample((-60_000.0, -60_000.0), (60_000.0, 60_000.0), 500.0, f);
        let r = region(&g.loops(0.0, Some(&f)), 10.0).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].len(), 2, "outer ring and hole");
        let a = total_area2(&r) as f64 / 2.0;
        let want = core::f64::consts::PI * (40_000.0f64 * 40_000.0 - 20_000.0 * 20_000.0);
        assert!((a / want - 1.0).abs() < 0.005, "{a} vs {want}");
    }
}
