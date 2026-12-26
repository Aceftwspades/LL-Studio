//! Shapes as a bitmap: for sampling many points fast (the bridger's
//! judging, [`crate::bridge`]) and for telling what is near what
//! ([`crate::hold`]).

use crate::geom::Point;

/// A box: left, top, right, bottom, µm.
pub(crate) type Frame = (f64, f64, f64, f64);

/// Rings as a bitmap, read even–odd: a cell is on where its centre is
/// inside.
pub(crate) struct Raster {
    pub(crate) x0: f64,
    pub(crate) y0: f64,
    /// A cell's side, µm.
    pub(crate) cell: f64,
    /// Cells across and down.
    pub(crate) w: usize,
    pub(crate) h: usize,
    /// The cells, row by row.
    pub(crate) on: Vec<bool>,
}

impl Raster {
    /// `rings` over the box `b` in cells `cell` µm across.
    pub(crate) fn new<'a>(
        rings: impl IntoIterator<Item = &'a Vec<Point>>,
        b: Frame,
        cell: f64,
    ) -> Self {
        let mut r = Self::empty(b, cell);
        r.fill(rings);
        r
    }

    /// The box `b` with nothing in it.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the size of a piece in cells"
    )]
    pub(crate) fn empty(b: Frame, cell: f64) -> Self {
        let w = (((b.2 - b.0) / cell).ceil() as usize).max(1);
        let h = (((b.3 - b.1) / cell).ceil() as usize).max(1);
        Self {
            x0: b.0,
            y0: b.1,
            cell,
            w,
            h,
            on: vec![false; w * h],
        }
    }

    /// Turns on every cell whose centre is inside `rings`, read even–odd.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "bitmap indices of a piece-sized box"
    )]
    pub(crate) fn fill<'a>(&mut self, rings: impl IntoIterator<Item = &'a Vec<Point>>) {
        let cell = self.cell;
        // Where each row's middle line crosses the rings.
        let mut rows: Vec<Vec<f64>> = vec![Vec::new(); self.h];
        for ring in rings {
            let n = ring.len();
            for i in 0..n {
                let (p, q) = (ring[i], ring[(i + 1) % n]);
                let (py, qy) = (f64::from(p.y), f64::from(q.y));
                let (low, high) = (py.min(qy), py.max(qy));
                let first = ((low - self.y0) / cell - 1.5).floor().max(0.0) as usize;
                for (r, xs) in rows.iter_mut().enumerate().skip(first) {
                    let y = self.y0 + (r as f64 + 0.5) * cell;
                    if y >= high {
                        break;
                    }
                    if y >= low {
                        let t = (y - py) / (qy - py);
                        xs.push(f64::from(p.x) + t * f64::from(q.x - p.x));
                    }
                }
            }
        }
        for (xs, row) in rows.iter_mut().zip(self.on.chunks_exact_mut(self.w)) {
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks_exact(2) {
                let c0 = ((pair[0] - self.x0) / cell - 0.5).ceil().max(0.0) as usize;
                let c1 = ((pair[1] - self.x0) / cell - 0.5).ceil().max(0.0) as usize;
                if c0 < c1.min(self.w) {
                    row[c0..c1.min(self.w)].fill(true);
                }
            }
        }
    }

    /// Which cell `p` is in, if it's in the box.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a bitmap index, range-checked"
    )]
    fn cell_of(&self, p: (f64, f64)) -> Option<usize> {
        let (cx, cy) = ((p.0 - self.x0) / self.cell, (p.1 - self.y0) / self.cell);
        if cx < 0.0 || cy < 0.0 {
            return None;
        }
        let (c, r) = (cx as usize, cy as usize);
        (c < self.w && r < self.h).then_some(r * self.w + c)
    }

    /// Whether the cell at `p` is on (none is, outside the box).
    pub(crate) fn at(&self, p: (f64, f64)) -> bool {
        self.cell_of(p).is_some_and(|k| self.on[k])
    }
}

/// The nearest of some cells to another: the square of how far it is, in
/// cells ([`u32::MAX`] where there's none), and its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Near {
    pub(crate) d2: u32,
    pub(crate) x: u32,
    pub(crate) y: u32,
}

impl Near {
    const NONE: Self = Self {
        d2: u32::MAX,
        x: 0,
        y: 0,
    };
}

/// How far the places of a shape lie from its edge.
pub struct Depth {
    inside: Raster,
    near: Vec<Near>,
}

impl Depth {
    /// Of what's in every one of `of` and in none of `without`, each the
    /// rings of some shapes read even–odd, looked at in cells `cell` µm across
    /// from `least` to `most` (corners, µm), which leaves room round it.
    #[must_use]
    pub fn new(
        (least, most): (Point, Point),
        cell: i32,
        of: &[&[Vec<Point>]],
        without: &[&[Vec<Point>]],
    ) -> Self {
        let at = |p: Point| (f64::from(p.x), f64::from(p.y));
        let (lo, hi) = (at(least), at(most));
        let frame = (lo.0, lo.1, hi.0, hi.1);
        let cell = f64::from(cell.max(1));
        let mut inside = Raster::empty(frame, cell);
        inside.on.fill(true);
        for (rings, keep) in
            (of.iter().map(|r| (r, true))).chain(without.iter().map(|r| (r, false)))
        {
            let there = Raster::new(*rings, frame, cell);
            for (on, there) in inside.on.iter_mut().zip(&there.on) {
                *on &= *there == keep;
            }
        }
        let near = nearest(inside.w, inside.h, |x, y| !inside.on[y * inside.w + x]);
        Self { inside, near }
    }

    /// How far `p` is from the shape's edge, µm, to about half a cell; 0
    /// outside it.
    #[must_use]
    pub fn at(&self, p: (f64, f64)) -> f64 {
        self.inside.cell_of(p).map_or(0.0, |k| {
            let d2 = f64::from(self.near[k].d2);
            // (From the middle of a cell to the edge of another.)
            (d2.sqrt() - 0.5).max(0.0) * self.inside.cell
        })
    }
}

/// For every cell of a grid `w` × `h` the nearest one that's a `site`
/// (exactly: Meijster's two passes, in whole numbers).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "cells of a grid a few thousand across"
)]
pub(crate) fn nearest(w: usize, h: usize, site: impl Fn(usize, usize) -> bool) -> Vec<Near> {
    // The nearest site in each cell's own column, by its row.
    const NO: u32 = u32::MAX;
    let mut column = vec![NO; w * h];
    for y in 0..h {
        for x in 0..w {
            column[y * w + x] = if site(x, y) {
                y as u32
            } else if y > 0 {
                column[(y - 1) * w + x]
            } else {
                NO
            };
        }
    }
    for y in (0..h.saturating_sub(1)).rev() {
        for x in 0..w {
            let (above, below) = (column[y * w + x], column[(y + 1) * w + x]);
            if below != NO && (above == NO || below.abs_diff(y as u32) < above.abs_diff(y as u32)) {
                column[y * w + x] = below;
            }
        }
    }
    // Along each row, which column's is the nearest from where on. A site is
    // its own nearest, and what's between two of them has none nearer than
    // those two but in its own columns: so a row goes run by run.
    let mut out = vec![Near::NONE; w * h];
    let mut stack: Vec<(i64, i64)> = Vec::new();
    for y in 0..h {
        let row = &column[y * w..(y + 1) * w];
        let out = &mut out[y * w..(y + 1) * w];
        let up = |i: i64| -> i64 {
            let d = i64::from(row[i as usize].abs_diff(y as u32));
            d * d
        };
        let far = |x: i64, i: i64| (x - i) * (x - i) + up(i);
        let mut x = 0;
        while x < w {
            if row[x] == y as u32 {
                out[x] = Near {
                    d2: 0,
                    x: x as u32,
                    y: y as u32,
                };
                x += 1;
                continue;
            }
            // The run, and the site at either end of it.
            let from = x;
            while x < w && row[x] != y as u32 {
                x += 1;
            }
            let (first, last) = (from.saturating_sub(1) as i64, x.min(w - 1) as i64);
            stack.clear();
            for u in first..=last {
                if row[u as usize] == NO {
                    continue;
                }
                while stack.last().is_some_and(|&(s, t)| far(t, s) > far(t, u)) {
                    stack.pop();
                }
                if let Some(&(s, _)) = stack.last() {
                    let from = (u * u - s * s + up(u) - up(s)).div_euclid(2 * (u - s)) + 1;
                    if from <= last {
                        stack.push((u, from));
                    }
                } else {
                    stack.push((u, first));
                }
            }
            for i in (first..=last).rev() {
                let Some(&(s, t)) = stack.last() else { break };
                out[i as usize] = Near {
                    d2: u32::try_from(far(i, s)).unwrap_or(u32::MAX - 1),
                    x: s as u32,
                    y: row[s as usize],
                };
                if i == t {
                    stack.pop();
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_on_where_its_centre_is_inside() {
        // A square of 4 with a hole of 2 in it, in cells of 1, but shifted
        // by a third: the outer covers the centres 0.5 to 3.5.
        let ring = |a: i32, b: i32| {
            vec![
                Point::new(a, a),
                Point::new(b, a),
                Point::new(b, b),
                Point::new(a, b),
            ]
        };
        let r = Raster::new(
            &[ring(0, 400), ring(130, 330)],
            (0.0, 0.0, 500.0, 500.0),
            100.0,
        );
        let row = |y: usize| -> String {
            (0..5)
                .map(|x| if r.on[y * 5 + x] { '#' } else { '.' })
                .collect()
        };
        let all: Vec<String> = (0..5).map(row).collect();
        assert_eq!(all, ["####.", "#..#.", "#..#.", "####.", "....."]);
        assert!(r.at((50.0, 50.0)) && !r.at((150.0, 250.0)));
        assert!(!r.at((-1.0, 50.0)) && !r.at((50.0, 1e9)));
    }

    #[test]
    fn a_places_depth_is_how_far_it_is_from_the_edge() {
        let square = |x: i32, y: i32, side: i32| {
            vec![
                Point::new(x, y),
                Point::new(x + side, y),
                Point::new(x + side, y + side),
                Point::new(x, y + side),
            ]
        };
        // 20 mm across with a hole of 4 mm in its middle, less a corner that
        // something covers.
        let shape = [square(0, 0, 20_000), square(8_000, 8_000, 4_000)];
        let over = [square(-1_000, -1_000, 6_000)];
        let all = (Point::new(-2_000, -2_000), Point::new(22_000, 22_000));
        let depth = Depth::new(all, 200, &[&shape], &[&over]);
        let near = |p: (f64, f64), is: f64| {
            let d = depth.at(p);
            assert!((d - is).abs() < 200.0, "{d} µm at {p:?}, not {is}");
        };
        near((4_000.0, 10_000.0), 4_000.0);
        near((18_000.0, 10_000.0), 2_000.0);
        near((10_000.0, 10_000.0), 0.0);
        near((3_000.0, 3_000.0), 0.0);
        // From the covered corner: 1 mm beyond it each way.
        near((6_000.0, 6_000.0), 1_414.0);
        near((-1_500.0, 10_000.0), 0.0);
        assert!(depth.at((1e9, 0.0)) == 0.0 && depth.at((-1e9, 0.0)) == 0.0);
    }

    #[test]
    fn the_nearest_site_is_the_nearest() {
        // Scattered sites on grids of odd shapes, against looking at each.
        let mut seed = 7u64;
        for (w, h, one_in) in [(23, 17, 19), (40, 9, 60), (5, 31, 8), (12, 12, 2)] {
            let mut on = vec![false; w * h];
            for cell in &mut on {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                *cell = (seed >> 33).is_multiple_of(one_in);
            }
            let found = nearest(w, h, |x, y| on[y * w + x]);
            for y in 0..h {
                for x in 0..w {
                    let least = (0..w * h)
                        .filter(|k| on[*k])
                        .map(|k| (k % w).abs_diff(x).pow(2) + (k / w).abs_diff(y).pow(2))
                        .min();
                    let n = found[y * w + x];
                    assert_eq!(
                        (n.d2 != u32::MAX).then_some(n.d2 as usize),
                        least,
                        "{w}×{h} at ({x}, {y})"
                    );
                    if least.is_some() {
                        let (sx, sy) = (n.x as usize, n.y as usize);
                        assert!(on[sy * w + sx], "not a site");
                        assert_eq!(sx.abs_diff(x).pow(2) + sy.abs_diff(y).pow(2), n.d2 as usize);
                    }
                }
            }
        }
        // None at all.
        assert!(nearest(3, 3, |_, _| false).iter().all(|n| *n == Near::NONE));
    }
}
