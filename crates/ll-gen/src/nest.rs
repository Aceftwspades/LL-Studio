//! Nesting (PLAN §7.2, M2a; §5.0's tile sets, M3a).
//!
//! - **Shelves:** rectangular part boxes packed onto sheets, in the order
//!   given (callers pass parts in cut order, front layer first, so the
//!   front sheet is cut first). Rotation and grain-aware placement come
//!   later (M2b, M2f).
//! - **Double lattices, by exact no-fit polygons** ([`double_lattice`]):
//!   many copies of one shape, as close as a clearance allows. The copies
//!   are the shape and its half-turn, repeated on a lattice (for a convex
//!   shape the densest double lattice covers at least √3/2 of the plane).
//!   - Where a copy of B may not go, for it to stay `clear` away from A, is
//!     the no-fit polygon A ⊕ (−B), grown by `clear`. The shape is cut into
//!     triangles; each pair's Minkowski sum is the convex hull of the
//!     differences of their corners, and the sums' union, grown with round
//!     joins, is the forbidden region. It's exact up to the joins'
//!     flattening (5 µm, which the growth covers) and the µm grid.
//!   - The search: along each direction (every 2°), the row step t₁ is the
//!     shortest clear step whose multiples are clear too. The half-turned
//!     row goes at the lowest clear place over 24 offsets along the row,
//!     then the next row at the lowest clear place over 24 offsets, no
//!     lower than the cell's area allows. The best cell (least area per
//!     copy) is refined round its direction by ¼°, 48 offsets each. Each
//!     candidate is checked whole: every lattice step within reach clear of
//!     both regions.

use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};
use ll_model::words::tenths;
use std::collections::BTreeMap;

/// Where one part went: sheet index and the box's top-left corner, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Sheet, from 0.
    pub sheet: usize,
    /// Left edge of the part's box.
    pub x: i32,
    /// Top edge of the part's box.
    pub y: i32,
}

/// Why parts couldn't be placed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NestError {
    /// A part is bigger than the usable sheet.
    #[error(
        "a {} × {} mm part needs a bigger sheet: this one has room for {} × {} mm",
        tenths(*w), tenths(*h), tenths(*sw), tenths(*sh)
    )]
    TooBig {
        /// Part index.
        index: usize,
        /// Part width.
        w: i32,
        /// Part height.
        h: i32,
        /// Usable sheet width.
        sw: i32,
        /// Usable sheet height.
        sh: i32,
    },
}

/// Packs boxes `(w, h)` onto sheets of `sheet` size with `margin` at the
/// edges and `gap` between parts. Shelves fill left to right, then top to
/// bottom; a part that doesn't fit the current sheet starts a new one.
pub fn shelf(
    parts: &[(i32, i32)],
    sheet: (i32, i32),
    margin: i32,
    gap: i32,
) -> Result<Vec<Placement>, NestError> {
    let (sw, sh) = (sheet.0 - 2 * margin, sheet.1 - 2 * margin);
    let mut out = Vec::with_capacity(parts.len());
    let (mut s, mut x, mut y, mut row_h) = (0usize, 0i32, 0i32, 0i32);
    for (index, &(w, h)) in parts.iter().enumerate() {
        if w > sw || h > sh {
            return Err(NestError::TooBig {
                index,
                w,
                h,
                sw,
                sh,
            });
        }
        if x > 0 && x + w > sw {
            // New shelf.
            y += row_h + gap;
            x = 0;
            row_h = 0;
        }
        if y + h > sh {
            // New sheet.
            s += 1;
            x = 0;
            y = 0;
            row_h = 0;
        }
        out.push(Placement {
            sheet: s,
            x: margin + x,
            y: margin + y,
        });
        x += w + gap;
        row_h = row_h.max(h);
    }
    Ok(out)
}

type Pf = [f64; 2];

/// Growth beyond the clearance, µm: the round joins' flattening (they cut
/// inside the true offset by up to 5 µm) and the µm grid.
const SLACK: i32 = 8;
/// Bins along a direction, for line queries.
const BINS: usize = 64;
/// [`BINS`] as a length factor.
const BINS_F: f64 = 64.0;
/// A nudge off a boundary, µm.
const EPS: f64 = 2.0;
/// Outlines with more corners than this are simplified before the search.
const FINE: usize = 48;

/// A shape's double lattice: the shape where it is and its half-turn
/// `p ↦ m − p`, both repeated on the lattice of `t1` and `t2` (µm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoubleLattice {
    /// Twice the half-turn's centre.
    pub m: [f64; 2],
    /// The step along a row.
    pub t1: [f64; 2],
    /// The step from row to row.
    pub t2: [f64; 2],
}

impl DoubleLattice {
    /// The share of the plane the copies of a shape of area `area` cover.
    #[must_use]
    pub fn density(&self, area: f64) -> f64 {
        2.0 * area / (self.t1[0] * self.t2[1] - self.t1[1] * self.t2[0]).abs()
    }
}

fn cross3(a: Pf, b: Pf, c: Pf) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn area2f(p: &[Pf]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// The flatness threshold for `poly`'s corners: twice the area of a
/// triangle that counts as straight.
fn flatness(poly: &[Pf]) -> f64 {
    let scale = poly
        .iter()
        .map(|p| p[0].abs().max(p[1].abs()))
        .fold(1.0, f64::max);
    1e-9 * scale * scale
}

/// `poly` (anticlockwise, simple) cut into triangles by ear clipping, its
/// straight corners dropped first: each as its corners' indices.
fn triangles(poly: &[Pf]) -> Vec<[usize; 3]> {
    let n = poly.len();
    let flat = flatness(poly);
    let mut idx: Vec<usize> = (0..n)
        .filter(|&i| cross3(poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]).abs() > flat)
        .collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let m = idx.len();
        let ear = (0..m).find(|&k| {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if cross3(a, b, c) <= flat {
                return false; // reflex
            }
            // No other corner inside or on it (a corner repeated isn't
            // another).
            let apart = |p: Pf, q: Pf| (p[0] - q[0]).abs() + (p[1] - q[1]).abs() > 0.0;
            !idx.iter().any(|&j| {
                j != ia
                    && j != ib
                    && j != ic
                    && apart(poly[j], a)
                    && apart(poly[j], b)
                    && apart(poly[j], c)
                    && cross3(a, b, poly[j]) >= -flat
                    && cross3(b, c, poly[j]) >= -flat
                    && cross3(c, a, poly[j]) >= -flat
            })
        });
        let Some(k) = ear else {
            break; // not simple: what's left is dropped
        };
        let m = idx.len();
        out.push([idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]]);
        idx.remove(k);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// `poly` (anticlockwise, simple) cut into convex pieces: its ear-clipped
/// triangles merged across their diagonals while the merged piece stays
/// convex (Hertel and Mehlhorn's: at most four times the fewest pieces).
fn pieces(poly: &[Pf]) -> Vec<Vec<Pf>> {
    let flat = flatness(poly);
    let tris = triangles(poly);
    let mut cycles: Vec<Option<Vec<usize>>> = tris.iter().map(|t| Some(t.to_vec())).collect();
    // Which piece runs along each edge, which way.
    let mut owner: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (k, t) in tris.iter().enumerate() {
        for i in 0..3 {
            owner.insert((t[i], t[(i + 1) % 3]), k);
        }
    }
    let mut merged = true;
    while merged {
        merged = false;
        for p in 0..cycles.len() {
            let Some(pc) = cycles[p].clone() else {
                continue;
            };
            for i in 0..pc.len() {
                let (a, b) = (pc[i], pc[(i + 1) % pc.len()]);
                let Some(&q) = owner.get(&(b, a)) else {
                    continue; // the outline
                };
                let Some(qc) = cycles[q].clone() else {
                    continue;
                };
                // This piece from b round to a, then the other from a round
                // to b, the shared ends once.
                let mut m: Vec<usize> = (0..pc.len()).map(|k| pc[(i + 1 + k) % pc.len()]).collect();
                let Some(qa) = qc.iter().position(|&x| x == a) else {
                    continue;
                };
                m.extend((1..qc.len() - 1).map(|k| qc[(qa + k) % qc.len()]));
                let n = m.len();
                let convex = |j: usize| {
                    cross3(poly[m[(j + n - 1) % n]], poly[m[j]], poly[m[(j + 1) % n]]) >= -flat
                };
                if convex(0) && convex(pc.len() - 1) {
                    owner.remove(&(a, b));
                    owner.remove(&(b, a));
                    for k in 0..n {
                        owner.insert((m[k], m[(k + 1) % n]), p);
                    }
                    cycles[q] = None;
                    cycles[p] = Some(m);
                    merged = true;
                    break;
                }
            }
        }
    }
    let out: Vec<Vec<Pf>> = cycles
        .into_iter()
        .flatten()
        .map(|c| c.iter().map(|&i| poly[i]).collect())
        .collect();
    // An outline that crosses itself leaves triangles out: then its hull,
    // which holds it all.
    let covered: f64 = out.iter().map(|c| area2f(c)).sum();
    if (covered - area2f(poly)).abs() > 1e-6 * area2f(poly).abs() {
        return vec![hull(poly.to_vec())];
    }
    out
}

/// The distance from `p` to the segment `a`–`b`.
fn seg_dist(p: Pf, a: Pf, b: Pf) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    libm::hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)
}

/// The closed outline `poly` simplified (Douglas and Peucker's): some of its
/// corners, every point of the outline within `tol` of the result's.
fn simplify(poly: &[Pf], tol: f64) -> Vec<Pf> {
    let n = poly.len();
    if n <= 4 {
        return poly.to_vec();
    }
    // Split at corner 0 and the corner farthest from it.
    let d2 = |a: Pf, b: Pf| (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]);
    let far = (1..n)
        .max_by(|&a, &b| d2(poly[0], poly[a]).total_cmp(&d2(poly[0], poly[b])))
        .unwrap_or(n / 2);
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[far] = true;
    // Index ranges, the second wrapping round to corner 0 (as n).
    let mut stack = vec![(0, far), (far, n)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (poly[i % n], poly[j % n]);
        let mut worst = (0.0, 0);
        for k in i + 1..j {
            let d = seg_dist(poly[k % n], a, b);
            if d > worst.0 {
                worst = (d, k);
            }
        }
        if worst.0 > tol {
            keep[worst.1 % n] = true;
            stack.push((i, worst.1));
            stack.push((worst.1, j));
        }
    }
    (0..n).filter(|&k| keep[k]).map(|k| poly[k]).collect()
}

/// The convex hull of `pts`, anticlockwise (monotone chain).
fn hull(mut pts: Vec<Pf>) -> Vec<Pf> {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let mut lower: Vec<Pf> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2 && cross3(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pf> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross3(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// The forbidden region for a copy's reference point: the union of the
/// triangles' Minkowski sums `a + sign·b`, grown by `clear` (and
/// [`SLACK`]), as rings.
fn region(convex: &[Vec<Pf>], sign: f64, clear: f64) -> Result<Vec<Vec<Pf>>, OpError> {
    let mut pieces: Vec<Shape> = Vec::with_capacity(convex.len() * convex.len());
    for a in convex {
        for b in convex {
            let mut pts = Vec::with_capacity(a.len() * b.len());
            for p in a {
                for q in b {
                    pts.push([p[0] + sign * q[0], p[1] + sign * q[1]]);
                }
            }
            #[expect(clippy::cast_possible_truncation, reason = "within the working range")]
            let mut ring: Vec<Point> = hull(pts)
                .iter()
                .map(|p| Point::new(libm::round(p[0]) as i32, libm::round(p[1]) as i32))
                .collect();
            ring.dedup();
            if ring.len() >= 3 && area2(&ring) != 0 {
                if area2(&ring) < 0 {
                    ring.reverse();
                }
                pieces.push(vec![ring]);
            }
        }
    }
    let union = boolean(&pieces, &[], Bool::Union)?;
    #[expect(clippy::cast_possible_truncation, reason = "a clearance in µm")]
    let grow = libm::ceil(clear.max(0.0)) as i32 + SLACK;
    let grown = offset(&union, grow, 5)?;
    Ok(grown
        .iter()
        .flatten()
        .map(|r| r.iter().map(|p| [f64::from(p.x), f64::from(p.y)]).collect())
        .collect())
}

/// A region seen along a direction `u`: its edges in the frame (along
/// `u`, along its left normal), binned by their extent along `u` for
/// lines across it.
struct View {
    edges: Vec<(Pf, Pf)>,
    lo: f64,
    width: f64,
    bins: Vec<Vec<u32>>,
}

impl View {
    fn new(rings: &[Vec<Pf>], u: Pf, ext: f64) -> Self {
        let to = |p: Pf| [p[0] * u[0] + p[1] * u[1], -p[0] * u[1] + p[1] * u[0]];
        let mut edges = Vec::new();
        for r in rings {
            for i in 0..r.len() {
                edges.push((to(r[i]), to(r[(i + 1) % r.len()])));
            }
        }
        let lo = -ext - 1.0;
        let width = (2.0 * ext + 2.0) / BINS_F;
        let mut bins = vec![Vec::new(); BINS];
        let bin = |s: f64| -> usize {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to the bins"
            )]
            let b = ((s - lo) / width).floor().max(0.0) as usize;
            b.min(BINS - 1)
        };
        for (k, (a, b)) in edges.iter().enumerate() {
            let (s0, s1) = (a[0].min(b[0]), a[0].max(b[0]));
            for bucket in &mut bins[bin(s0)..=bin(s1)] {
                bucket.push(u32::try_from(k).unwrap_or(u32::MAX));
            }
        }
        Self {
            edges,
            lo,
            width,
            bins,
        }
    }

    /// Where the line across at `s` crosses the region's edges (along the
    /// normal), sorted; empty beyond the region.
    fn across(&self, s: f64, out: &mut Vec<f64>) {
        out.clear();
        let b = (s - self.lo) / self.width;
        if !(0.0..BINS_F).contains(&b) {
            return;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked to be within the bins"
        )]
        let b = b as usize;
        for &k in &self.bins[b] {
            let (p, q) = self.edges[k as usize];
            if (p[0] <= s) != (q[0] <= s) {
                out.push(p[1] + (s - p[0]) * (q[1] - p[1]) / (q[0] - p[0]));
            }
        }
        out.sort_by(f64::total_cmp);
    }

    /// Where the line along `u` through the origin crosses the region's
    /// edges, sorted.
    fn along(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .edges
            .iter()
            .filter(|(p, q)| (p[1] <= 0.0) != (q[1] <= 0.0))
            .map(|(p, q)| p[0] + (0.0 - p[1]) * (q[0] - p[0]) / (q[1] - p[1]))
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    /// Whether `(s, t)` in the frame is inside.
    fn inside(&self, s: f64, t: f64, scratch: &mut Vec<f64>) -> bool {
        self.across(s, scratch);
        scratch.iter().filter(|&&c| c > t).count() % 2 == 1
    }
}

/// Crossings in pairs: the intervals inside.
fn pairs(c: &[f64], out: &mut Vec<(f64, f64)>) {
    for w in c.chunks_exact(2) {
        out.push((w[0], w[1]));
    }
}

/// The lowest point at or above `from` outside every interval.
fn lowest_clear(iv: &mut [(f64, f64)], from: f64) -> f64 {
    iv.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut x = from;
    for &(lo, hi) in iv.iter() {
        if lo > x {
            break;
        }
        if hi + EPS > x {
            x = hi + EPS;
        }
    }
    x
}

/// The integers k with |s − k·step| ≤ ext.
fn ks(s: f64, step: f64, ext: f64) -> core::ops::RangeInclusive<i32> {
    #[expect(clippy::cast_possible_truncation, reason = "a few steps")]
    let lo = libm::ceil((s - ext) / step) as i32;
    #[expect(clippy::cast_possible_truncation, reason = "a few steps")]
    let hi = libm::floor((s + ext) / step) as i32;
    lo..=hi
}

/// One candidate cell, in the frame of its direction.
#[derive(Clone, Copy, Debug)]
struct Cell {
    deg: f64,
    r1: f64,
    x: f64,
    h: f64,
    a: f64,
    b: f64,
}

/// The two regions and their reach.
struct Nfp {
    f1: Vec<Vec<Pf>>,
    f2: Vec<Vec<Pf>>,
    ext1: f64,
    ext2: f64,
    area: f64,
}

impl Nfp {
    /// Every lattice step within reach clear of both regions.
    fn whole(&self, v1: &View, v2: &View, c: &Cell) -> bool {
        let mut scratch = Vec::new();
        let ext = self.ext1.max(self.ext2 + libm::hypot(c.x, c.h));
        #[expect(clippy::cast_possible_truncation, reason = "a few rows")]
        let rows = libm::ceil(ext / c.b) as i32 + 1;
        for j in -rows..=rows {
            let (ja, jb) = (f64::from(j) * c.a, f64::from(j) * c.b);
            for i in ks(-ja, c.r1, ext + c.r1) {
                let s = f64::from(i) * c.r1 + ja;
                if (i, j) != (0, 0)
                    && libm::hypot(s, jb) <= self.ext1 + 1.0
                    && v1.inside(s, jb, &mut scratch)
                {
                    return false;
                }
                let (ms, mt) = (s + c.x, jb + c.h);
                if libm::hypot(ms, mt) <= self.ext2 + 1.0 && v2.inside(ms, mt, &mut scratch) {
                    return false;
                }
            }
        }
        true
    }

    /// The best cell along the direction `deg`, over `nx` offsets of the
    /// half-turned row and `na` of the next, if it beats `best`.
    fn direction(&self, deg: f64, nx: u32, na: u32, best: &mut Option<Cell>) {
        let th = deg.to_radians();
        let u = [libm::cos(th), libm::sin(th)];
        let v1 = View::new(&self.f1, u, self.ext1);
        let v2 = View::new(&self.f2, u, self.ext2);
        // The row step: the first clear step whose multiples are clear.
        let mut iv: Vec<(f64, f64)> = Vec::new();
        pairs(&v1.along(), &mut iv);
        let blocked = |s: f64| iv.iter().any(|&(lo, hi)| s > lo && s < hi);
        let mut ends: Vec<f64> = iv.iter().map(|w| w.1 + EPS).filter(|&e| e > 0.0).collect();
        ends.sort_by(f64::total_cmp);
        let r1 = ends
            .iter()
            .copied()
            .find(|&e| {
                (2..)
                    .map(|k| f64::from(k) * e)
                    .take_while(|&s| s <= self.ext1 + 1.0)
                    .all(|s| !blocked(s))
            })
            .unwrap_or(self.ext1 + EPS);
        let bmin = 2.0 * self.area / r1;
        let mut cuts = Vec::new();
        let mut hiv: Vec<(f64, f64)> = Vec::new();
        let mut biv: Vec<(f64, f64)> = Vec::new();
        for xi in 0..nx {
            let x = r1 * f64::from(xi) / f64::from(nx);
            // The half-turned row: clear of the row at 0.
            hiv.clear();
            for k in ks(x, r1, self.ext2) {
                v2.across(x - f64::from(k) * r1, &mut cuts);
                pairs(&cuts, &mut hiv);
            }
            let h = lowest_clear(&mut hiv, 0.0);
            for ai in 0..na {
                let a = r1 * f64::from(ai) / f64::from(na);
                biv.clear();
                // The next row clear of the row at 0…
                for k in ks(a, r1, self.ext1) {
                    v1.across(a - f64::from(k) * r1, &mut cuts);
                    pairs(&cuts, &mut biv);
                }
                // …of the half-turned row (its copy at d is in reach of the
                // next row's at t₂ + k·t₁ where d − t₂ − k·t₁ is in F₂)…
                for k in ks(a - x, r1, self.ext2) {
                    v2.across(x + f64::from(k) * r1 - a, &mut cuts);
                    for w in cuts.chunks_exact(2) {
                        biv.push((h - w[1], h - w[0]));
                    }
                }
                // …and the next half-turned row clear of the row at 0.
                for k in ks(a + x, r1, self.ext2) {
                    v2.across(a + x - f64::from(k) * r1, &mut cuts);
                    for w in cuts.chunks_exact(2) {
                        biv.push((w[0] - h, w[1] - h));
                    }
                }
                let b = lowest_clear(&mut biv, bmin);
                let cell = Cell {
                    deg,
                    r1,
                    x,
                    h,
                    a,
                    b,
                };
                let better = best.is_none_or(|o| r1 * b < o.r1 * o.b * (1.0 - 1e-9));
                if better && self.whole(&v1, &v2, &cell) {
                    *best = Some(cell);
                }
            }
        }
    }
}

/// The densest double lattice the search finds for `poly` (µm, simple,
/// either way round), the copies at least `clear` apart (see the module
/// notes).
///
/// # Errors
/// Geometry outside the working range.
pub fn double_lattice(poly: &[[f64; 2]], clear: f64) -> Result<DoubleLattice, OpError> {
    #[expect(clippy::cast_precision_loss, reason = "a few dozen corners")]
    let n = poly.len().max(1) as f64;
    let c = [
        poly.iter().map(|p| p[0]).sum::<f64>() / n,
        poly.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let mut q: Vec<Pf> = poly.iter().map(|p| [p[0] - c[0], p[1] - c[1]]).collect();
    if area2f(&q) < 0.0 {
        q.reverse();
    }
    // A fine outline (a curve's many short chords) is simplified first, at
    // the finest tolerance, halving from a twentieth of its reach, that
    // leaves at most `FINE` corners. Every point of it is then within that
    // tolerance of the simpler outline, so the simpler outline's copies are
    // kept twice that further apart.
    let (q, clear) = if q.len() > FINE {
        let size = q
            .iter()
            .map(|p| libm::hypot(p[0], p[1]))
            .fold(0.0, f64::max);
        let mut tol = size / 20.0;
        let mut simple = simplify(&q, tol);
        while tol > 1.0 {
            let finer = simplify(&q, tol / 2.0);
            if finer.len() > FINE {
                break;
            }
            tol /= 2.0;
            simple = finer;
        }
        (simple, clear + 2.0 * tol)
    } else {
        (q, clear)
    };
    let convex = pieces(&q);
    let f1 = region(&convex, -1.0, clear)?;
    let f2 = region(&convex, 1.0, clear)?;
    let reach = |rings: &[Vec<Pf>]| {
        rings
            .iter()
            .flatten()
            .map(|p| libm::hypot(p[0], p[1]))
            .fold(0.0, f64::max)
    };
    let nfp = Nfp {
        ext1: reach(&f1),
        ext2: reach(&f2),
        f1,
        f2,
        area: area2f(&q) / 2.0,
    };
    let mut best: Option<Cell> = None;
    for k in 0..90 {
        nfp.direction(2.0 * f64::from(k), 24, 24, &mut best);
    }
    if let Some(b) = best {
        for k in -8..=8 {
            if k != 0 {
                nfp.direction(b.deg + 0.25 * f64::from(k), 48, 48, &mut best);
            }
        }
    }
    // Always found: a row step and rows beyond the regions' reach are clear.
    let b = best.unwrap_or(Cell {
        deg: 0.0,
        r1: nfp.ext1 + EPS,
        x: 0.0,
        h: nfp.ext2 + EPS,
        a: 0.0,
        b: 2.0 * (nfp.ext1 + nfp.ext2) + EPS,
    });
    let th = b.deg.to_radians();
    let (u, v) = (
        [libm::cos(th), libm::sin(th)],
        [-libm::sin(th), libm::cos(th)],
    );
    let at = |s: f64, t: f64| [s * u[0] + t * v[0], s * u[1] + t * v[1]];
    let d = at(b.x, b.h);
    Ok(DoubleLattice {
        // Back where the shape was: q ↦ d − q about its centre is
        // p ↦ (d + 2c) − p.
        m: [d[0] + 2.0 * c[0], d[1] + 2.0 * c[1]],
        t1: at(b.r1, 0.0),
        t2: at(b.a, b.b),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: (i32, i32) = (304_800, 304_800);

    #[test]
    fn one_260mm_layer_per_12_inch_sheet() {
        let p = shelf(&[(270_000, 270_000); 3], SHEET, 5_000, 4_000).unwrap();
        assert_eq!(p.iter().map(|x| x.sheet).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!(p.iter().all(|x| (x.x, x.y) == (5_000, 5_000)));
    }

    #[test]
    fn small_parts_fill_rows_then_sheets() {
        let p = shelf(&[(8_000, 8_000); 100], SHEET, 5_000, 4_000).unwrap();
        // 294.8 mm usable: 24 per row (24·12 − 4 = 284 mm), 24 rows per sheet.
        assert_eq!(
            p.iter().filter(|x| x.sheet == 0 && x.y == 5_000).count(),
            24
        );
        assert!(p.iter().all(|x| x.sheet == 0));
        for w in p.windows(2) {
            if w[0].y == w[1].y {
                assert_eq!(w[1].x - w[0].x, 12_000);
            }
        }
    }

    /// The copies of `poly` the lattice puts near the origin.
    fn copies(poly: &[[f64; 2]], l: &DoubleLattice) -> Vec<Vec<[f64; 2]>> {
        let mut out = Vec::new();
        for i in -3..=3 {
            for j in -3..=3 {
                let t = [
                    f64::from(i) * l.t1[0] + f64::from(j) * l.t2[0],
                    f64::from(i) * l.t1[1] + f64::from(j) * l.t2[1],
                ];
                out.push(poly.iter().map(|p| [p[0] + t[0], p[1] + t[1]]).collect());
                out.push(
                    poly.iter()
                        .map(|p| [l.m[0] - p[0] + t[0], l.m[1] - p[1] + t[1]])
                        .collect(),
                );
            }
        }
        out
    }

    fn seg_dist(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
        let e = [b[0] - a[0], b[1] - a[1]];
        let l2 = e[0] * e[0] + e[1] * e[1];
        let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0);
        libm::hypot(p[0] - a[0] - t * e[0], p[1] - a[1] - t * e[1])
    }

    fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut c = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            {
                c = !c;
            }
        }
        c
    }

    /// The least distance between two polygons (0 if they overlap).
    fn dist(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
        if a.iter().any(|&p| inside(b, p)) || b.iter().any(|&p| inside(a, p)) {
            return 0.0;
        }
        let mut d = f64::MAX;
        for (x, y) in [(a, b), (b, a)] {
            for &p in x {
                for i in 0..y.len() {
                    d = d.min(seg_dist(y[i], y[(i + 1) % y.len()], p));
                }
            }
        }
        d
    }

    fn check(poly: &[[f64; 2]], clear: f64) -> f64 {
        let l = double_lattice(poly, clear).unwrap();
        let all = copies(poly, &l);
        let centre = |p: &[[f64; 2]]| {
            #[expect(clippy::cast_precision_loss, reason = "a test")]
            let n = p.len() as f64;
            [
                p.iter().map(|q| q[0]).sum::<f64>() / n,
                p.iter().map(|q| q[1]).sum::<f64>() / n,
            ]
        };
        let mid = centre(&all[all.len() / 2]);
        let near: Vec<&Vec<[f64; 2]>> = all
            .iter()
            .filter(|p| {
                let c = centre(p);
                libm::hypot(c[0] - mid[0], c[1] - mid[1])
                    < 4.0 * libm::hypot(l.t1[0], l.t1[1]) + 4.0 * libm::hypot(l.t2[0], l.t2[1])
            })
            .collect();
        for (i, a) in near.iter().enumerate() {
            for b in &near[i + 1..] {
                let d = dist(a, b);
                assert!(d >= clear - 0.5, "copies {d:.1} µm apart, {clear} asked");
            }
        }
        let area = poly
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let b = poly[(i + 1) % poly.len()];
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            .abs()
            / 2.0;
        l.density(area)
    }

    #[test]
    fn a_square_nests_on_its_grid_the_clearance_apart() {
        let sq = [
            [0.0, 0.0],
            [10_000.0, 0.0],
            [10_000.0, 10_000.0],
            [0.0, 10_000.0],
        ];
        let d = check(&sq, 1_000.0);
        // 10 mm squares on an 11 mm grid (the slack and the samples cost a
        // little).
        let ideal = 100.0 / 121.0;
        assert!(d > ideal * 0.985 && d <= ideal + 1e-9, "{d} vs {ideal}");
    }

    #[test]
    fn a_hat_and_its_half_turn_nest_densely_and_clear() {
        let hat: Vec<[f64; 2]> = crate::hat::outline()
            .iter()
            .map(|p| [p[0] * 10_000.0, p[1] * 10_000.0])
            .collect();
        // Touching, a hat and its half-turn take 18 kites of the grid's
        // 16: 8/9 of the plane.
        let d0 = check(&hat, 0.0);
        assert!(d0 > 0.88, "{d0}");
        // 2 mm apart (short edge 10 mm): still better than three quarters.
        let d = check(&hat, 2_000.0);
        assert!(d > 0.75, "{d}");
    }

    #[test]
    fn convex_pieces_are_convex_and_make_up_the_outline() {
        let hat: Vec<[f64; 2]> = crate::hat::outline()
            .iter()
            .map(|p| [p[0] * 10_000.0, p[1] * 10_000.0])
            .collect();
        let s = crate::spectre::outline();
        let bent: Vec<[f64; 2]> = (0..14)
            .flat_map(|i| {
                let (a, b) = (s[i], s[(i + 1) % 14]);
                crate::spectre::bend(
                    [a[0] * 12_000.0, a[1] * 12_000.0],
                    [b[0] * 12_000.0, b[1] * 12_000.0],
                    200.0,
                )
            })
            .collect();
        for poly in [hat, bent] {
            let p = pieces(&poly);
            // Fewer pieces than the triangles they're merged from.
            assert!(p.len() < triangles(&poly).len(), "{} pieces", p.len());
            let total: f64 = p.iter().map(|c| area2f(c)).sum();
            assert!((total - area2f(&poly)).abs() < 1e-6 * area2f(&poly));
            for c in &p {
                for i in 0..c.len() {
                    let (a, b, d) = (c[i], c[(i + 1) % c.len()], c[(i + 2) % c.len()]);
                    assert!(cross3(a, b, d) >= -flatness(&poly), "a reflex corner");
                }
            }
        }
    }

    #[test]
    fn a_curved_outline_is_nested_simplified_and_still_clear() {
        // A spectre (12 mm sides) with its sides bent: some 140 corners,
        // simplified for the search; its true copies still 2 mm apart.
        let s = crate::spectre::outline();
        let bent: Vec<[f64; 2]> = (0..14)
            .flat_map(|i| {
                let (a, b) = (s[i], s[(i + 1) % 14]);
                crate::spectre::bend(
                    [a[0] * 12_000.0, a[1] * 12_000.0],
                    [b[0] * 12_000.0, b[1] * 12_000.0],
                    60.0,
                )
            })
            .collect();
        assert!(bent.len() > 2 * FINE, "{}", bent.len());
        let d = check(&bent, 2_000.0);
        assert!(d > 0.7, "{d}");
    }

    #[test]
    fn a_part_too_big_is_refused() {
        assert!(matches!(
            shelf(&[(300_000, 10_000)], SHEET, 5_000, 4_000),
            Err(NestError::TooBig { index: 0, .. })
        ));
    }
}
