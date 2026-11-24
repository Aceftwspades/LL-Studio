//! Cut order within a layer (PLAN §7.1). LightBurn keeps file order with
//! optimisation off (M0 T5), so the order written is the order cut.
//!
//! - **Heat-spreading hole order:** each next hole is at least `min_dist` from
//!   the last `recent` holes cut, so heat from one cut has time to leave
//!   before the laser returns nearby. Among those, the nearest to the laser's
//!   position is taken, which keeps travel short (travel at 100+ mm/s is
//!   nearly free next to cuts at 5–10 mm/s). If none is far enough, the one
//!   farthest from the recent holes is taken.
//! - **Start points at corners:** a closed contour starts at its sharpest
//!   corner (the lead-in mark lands where it doesn't show), not mid-edge.
//!
//! Integer arithmetic only, ties broken by input order: deterministic.

use ll_core::geom::{Contour, Point, Seg};

/// Minimum distance between consecutive holes, µm: the 20 mm heat window
/// of the density check (PLAN §6.3).
pub const HEAT_DIST: i64 = 20_000;
/// How many recent holes the distance applies to.
pub const HEAT_RECENT: usize = 3;
/// A vertex turning less than this (degrees, via its cosine) isn't a corner.
const CORNER_COS_MILLI: i64 = 866; // cos 30°

fn centroid(c: &Contour) -> (i64, i64) {
    let (mut x, mut y, mut n) = (0i64, 0i64, 0i64);
    for v in c.vertices() {
        x += i64::from(v.x);
        y += i64::from(v.y);
        n += 1;
    }
    if n == 0 { (0, 0) } else { (x / n, y / n) }
}

fn dist2(a: (i64, i64), b: (i64, i64)) -> i64 {
    (a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)
}

/// Orders holes for heat spreading (see the module docs). A permutation of
/// the input; the first hole is the top-left one.
pub fn heat_spread(contours: Vec<Contour>, min_dist: i64, recent: usize) -> Vec<Contour> {
    let centres: Vec<(i64, i64)> = contours.iter().map(centroid).collect();
    let mut left: Vec<usize> = (0..contours.len()).collect();
    let mut order: Vec<usize> = Vec::with_capacity(contours.len());
    let min2 = min_dist * min_dist;
    while !left.is_empty() {
        let pick = if let Some(&last) = order.last() {
            let tail = &order[order.len().saturating_sub(recent)..];
            let clearance = |i: usize| {
                tail.iter()
                    .map(|&t| dist2(centres[i], centres[t]))
                    .min()
                    .unwrap_or(i64::MAX)
            };
            let far: Vec<usize> = left
                .iter()
                .copied()
                .filter(|&i| clearance(i) >= min2)
                .collect();
            if far.is_empty() {
                // Farthest from the recent holes; ties by input order.
                left.iter()
                    .copied()
                    .max_by_key(|&i| (clearance(i), std::cmp::Reverse(i)))
            } else {
                // Nearest to the laser among those far enough.
                far.into_iter()
                    .min_by_key(|&i| (dist2(centres[i], centres[last]), i))
            }
        } else {
            left.iter()
                .copied()
                .min_by_key(|&i| (centres[i].1, centres[i].0, i))
        };
        let Some(i) = pick else { break };
        left.retain(|&j| j != i);
        order.push(i);
    }
    let mut slots: Vec<Option<Contour>> = contours.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|i| slots.get_mut(i).and_then(Option::take))
        .collect()
}

/// The vertex index (0 = start) with the sharpest turn, if any turns at
/// least 30°. Directions are the chords to the neighbouring vertices.
fn sharpest(vs: &[Point]) -> Option<usize> {
    let n = vs.len();
    if n < 3 {
        return None;
    }
    let mut best: Option<(i64, usize)> = None;
    for i in 0..n {
        let (p, v, q) = (vs[(i + n - 1) % n], vs[i], vs[(i + 1) % n]);
        let (ax, ay) = (i64::from(v.x - p.x), i64::from(v.y - p.y));
        let (bx, by) = (i64::from(q.x - v.x), i64::from(q.y - v.y));
        let la = ax * ax + ay * ay;
        let lb = bx * bx + by * by;
        if la == 0 || lb == 0 {
            continue;
        }
        // Turn sharpness as cos·|cos| in millionths (monotonic in cos, exact
        // in integers): smaller is sharper. Corners turn ≥ 30°: cos ≤ 0.866.
        let dot = i128::from(ax * bx + ay * by);
        let den = i128::from(la) * i128::from(lb);
        let score = i64::try_from(dot * dot.abs() * 1_000_000 / den).unwrap_or(i64::MAX);
        let lim = CORNER_COS_MILLI * CORNER_COS_MILLI;
        if score > lim {
            continue;
        }
        if best.is_none_or(|(s, _)| score < s) {
            best = Some((score, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Rotates a closed contour to start at its sharpest corner (unchanged if it
/// has none, e.g. a circle). The geometry is identical.
pub fn corner_start(c: Contour) -> Contour {
    if !c.closed || c.segs.is_empty() {
        return c;
    }
    let mut vs: Vec<Point> = c.vertices().collect();
    // A closed contour's last segment returns to the start: drop the repeat.
    if vs.len() > 1 && vs.last() == Some(&c.start) {
        vs.pop();
    }
    let Some(k) = sharpest(&vs) else {
        return c;
    };
    if k == 0 || vs.len() != c.segs.len() {
        return c;
    }
    // Segment i runs from vertex i to vertex i + 1; start at vertex k.
    let mut segs: Vec<Seg> = c.segs[k..].to_vec();
    segs.extend_from_slice(&c.segs[..k]);
    Contour {
        start: vs[k],
        segs,
        closed: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i32, y: i32, s: i32) -> Contour {
        Contour::polygon(&[
            Point::new(x, y),
            Point::new(x + s, y),
            Point::new(x + s, y + s),
            Point::new(x, y + s),
        ])
        .unwrap()
        .closed_back()
    }

    trait Back {
        fn closed_back(self) -> Self;
    }
    impl Back for Contour {
        // Contour::polygon leaves the closing edge implicit; add it so
        // segments and vertices line up like refit output.
        fn closed_back(mut self) -> Self {
            self.segs.push(Seg::Line { to: self.start });
            self
        }
    }

    #[test]
    fn holes_keep_their_distance_when_they_can() {
        // A 10 × 10 grid of holes 5 mm apart.
        let holes: Vec<Contour> = (0..100)
            .map(|i| square((i % 10) * 5_000, (i / 10) * 5_000, 1_000))
            .collect();
        let out = heat_spread(holes.clone(), HEAT_DIST, HEAT_RECENT);
        assert_eq!(out.len(), 100);
        let mut a: Vec<_> = out.iter().map(|c| c.start).collect();
        let mut b: Vec<_> = holes.iter().map(|c| c.start).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b, "a permutation");
        assert_eq!(out[0].start, Point::new(0, 0), "starts top-left");
        let c: Vec<(i64, i64)> = out.iter().map(centroid).collect();
        // Early on there is room: consecutive holes are ≥ 20 mm apart.
        for w in c[..40].windows(2) {
            assert!(dist2(w[0], w[1]) >= HEAT_DIST * HEAT_DIST, "{w:?}");
        }
        assert_eq!(
            heat_spread(holes, HEAT_DIST, HEAT_RECENT),
            out,
            "deterministic"
        );
    }

    #[test]
    fn a_square_starts_at_a_corner_and_a_triangle_at_its_sharpest() {
        let sq = square(0, 0, 10_000);
        assert_eq!(
            corner_start(sq.clone()).start,
            sq.start,
            "every corner ties: keep"
        );
        let tri = Contour::polygon(&[
            Point::new(20_000, 0),
            Point::new(20_000, 2_000),
            Point::new(0, 0),
        ])
        .unwrap()
        .closed_back();
        let r = corner_start(tri.clone());
        assert_eq!(r.start, Point::new(0, 0), "the 6° tip");
        // vertices() repeats the start at the end; compare the corners only.
        let mut a: Vec<_> = r.vertices().skip(1).collect();
        let mut b: Vec<_> = tri.vertices().skip(1).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b, "same geometry");
    }
}
