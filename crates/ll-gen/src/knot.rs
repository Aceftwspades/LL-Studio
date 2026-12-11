//! **Celtic interlace** (PLAN M8's Celtic/knots): a Turk's-head knot cut
//! as lace, one closed strand winding round an annulus, its outer bends
//! joined to the rim.
//!
//! - **Strand:** the centre line r = m + a·cos(pθ/q) for θ over q turns
//!   (p lobes, q turns, p and q coprime) as a band `strand` wide; the band
//!   and the rim are the wood, the cells between the passes open. Too
//!   many lobes per turn would kink the inner bends, so the turns are
//!   chosen (unless given) to keep every bend's radius over the strand's
//!   width.
//! - **Over and under:** walking the strand, crossings go over, under,
//!   over… (every knot drawing can be made alternating). Cutting the
//!   under strand through would free pieces, so the over strand's two
//!   edges are **scored** across the under one instead: the weave reads
//!   on the face and the layer stays one piece.
//! - **Cut clean:** narrow wedges where passes meet are filled and thin
//!   parts cut back, as for the landscapes, with a ring of frame.

use crate::family::Grain;
use crate::web::HOLE_MIN;
use ll_core::geom::{Contour, Point, Seg};
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// A Turk's-head knot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Lobes round the ring, 3–40.
    pub lobes: u32,
    /// Turns the strand makes before it closes; 0 picks them.
    pub turns: u32,
    /// The knot's inner edge, ‰ of the window's radius (100–900).
    pub inner: i32,
    /// Strand width, µm.
    pub strand: i32,
    /// Turn of the whole knot, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
}

/// The knot's holes (the cells, opened) and scores (the over strand's
/// edges at each crossing).
#[derive(Clone, Debug, Default)]
pub struct Knot {
    /// Holes.
    pub holes: Vec<Shape>,
    /// Lines to score.
    pub score: Vec<Contour>,
}

const fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The centre line's radii and the turns: (m, a, q).
fn layout(spec: &Spec) -> (f64, f64, u32) {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let s = f64::from(spec.strand);
    // Outer bends a little into the rim (the strand joins it there), the
    // inner edge where asked.
    let ro = r - 0.35 * s;
    let ri = (r * f64::from(spec.inner.clamp(100, 900)) / 1_000.0 + s / 2.0).min(ro - 2.0 * s);
    let (m, a) = (f64::midpoint(ro, ri), (ro - ri) / 2.0);
    let p = spec.lobes.clamp(3, 40);
    let mut q = if spec.turns >= 2 {
        spec.turns
    } else {
        // The inner bend's radius is ri²/(ri + a·k²), k = p/q: keep it
        // over 1.2 strands.
        let rho = 1.2 * s;
        let k = libm::sqrt(((ri * ri / rho - ri) / a).max(0.01));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few turns"
        )]
        let q = libm::ceil(f64::from(p) / k).max(2.0) as u32;
        q
    };
    while gcd(p, q) != 1 {
        q += 1;
    }
    (m, a, q.min(40))
}

type P = (f64, f64);

/// The centre line, closed (the last point not repeated).
fn centre_line(spec: &Spec, m: f64, a: f64, q: u32) -> Vec<P> {
    let p = f64::from(spec.lobes.clamp(3, 40));
    let n = 48 * spec.lobes.clamp(3, 40) * q;
    let turn = f64::from(spec.turn) / 1_000.0;
    (0..n)
        .map(|i| {
            // Half a step in, so the crossings (on the lobes' mirror
            // lines) fall mid-segment, never on a sample.
            let th = core::f64::consts::TAU * f64::from(q) * (f64::from(i) + 0.5) / f64::from(n);
            let r = libm::fma(a, libm::cos(p * th / f64::from(q)), m);
            let t = th + turn.to_radians();
            (r * libm::cos(t), r * libm::sin(t))
        })
        .collect()
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

fn unit(d: P) -> P {
    let l = libm::hypot(d.0, d.1).max(1e-9);
    (d.0 / l, d.1 / l)
}

/// A crossing: the point, then (sample index, fraction) along each pass.
struct Crossing {
    at: P,
    t: [f64; 2],
}

/// Where the closed line `c` crosses itself.
fn crossings(c: &[P]) -> Vec<Crossing> {
    let n = c.len();
    let seg = |i: usize| (c[i], c[(i + 1) % n]);
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = seg(i);
        let (alo, ahi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c0, d) = seg(j);
            if c0.0.max(d.0) < alo.0
                || c0.0.min(d.0) > ahi.0
                || c0.1.max(d.1) < alo.1
                || c0.1.min(d.1) > ahi.1
            {
                continue;
            }
            let r = (b.0 - a.0, b.1 - a.1);
            let s = (d.0 - c0.0, d.1 - c0.1);
            let den = r.0 * s.1 - r.1 * s.0;
            if den.abs() < 1e-12 {
                continue;
            }
            let w = (c0.0 - a.0, c0.1 - a.1);
            let u = (w.0 * s.1 - w.1 * s.0) / den;
            let v = (w.0 * r.1 - w.1 * r.0) / den;
            if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                #[expect(clippy::cast_precision_loss, reason = "sample index")]
                let t = [i as f64 + u, j as f64 + v];
                out.push(Crossing {
                    at: (a.0 + u * r.0, a.1 + u * r.1),
                    t,
                });
            }
        }
    }
    out
}

/// The line's direction at parameter `t`.
fn tangent(c: &[P], t: f64) -> P {
    let n = c.len();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "sample index"
    )]
    let i = (t.floor() as usize) % n;
    let (a, b) = (c[i], c[(i + 1) % n]);
    unit((b.0 - a.0, b.1 - a.1))
}

/// For each crossing, which of its two passes goes over: alternating along
/// the strand. `None` if the drawing won't alternate (it always should).
fn over(cs: &[Crossing]) -> Option<Vec<usize>> {
    let mut events: Vec<(f64, usize, usize)> = cs
        .iter()
        .enumerate()
        .flat_map(|(k, c)| [(c.t[0], k, 0), (c.t[1], k, 1)])
        .collect();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut on: Vec<[Option<bool>; 2]> = vec![[None, None]; cs.len()];
    for (e, &(_, k, side)) in events.iter().enumerate() {
        on[k][side] = Some(e % 2 == 0);
    }
    on.iter()
        .map(|[a, b]| match (a, b) {
            (Some(true), Some(false)) => Some(0),
            (Some(false), Some(true)) => Some(1),
            _ => None,
        })
        .collect()
}

/// The band `w` wide round the closed line, in overlapping pieces.
fn band(c: &[P], w: f64) -> Vec<Shape> {
    let n = c.len();
    let h = w / 2.0;
    let normal = |i: usize| {
        let (a, b) = (c[(i + n - 1) % n], c[(i + 1) % n]);
        let t = unit((b.0 - a.0, b.1 - a.1));
        (-t.1, t.0)
    };
    let step = 12;
    (0..n.div_ceil(step))
        .map(|k| {
            let idx: Vec<usize> = (k * step..=k * step + step).map(|i| i % n).collect();
            let mut ring: Vec<Point> = idx
                .iter()
                .map(|&i| {
                    let nm = normal(i);
                    pt((c[i].0 + h * nm.0, c[i].1 + h * nm.1))
                })
                .collect();
            ring.extend(idx.iter().rev().map(|&i| {
                let nm = normal(i);
                pt((c[i].0 - h * nm.0, c[i].1 - h * nm.1))
            }));
            if ll_core::flatten::area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        })
        .collect()
}

fn circle(r: f64) -> Shape {
    vec![
        (0..256)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 256.0;
                pt((r * libm::cos(a), r * libm::sin(a)))
            })
            .collect(),
    ]
}

/// `p` inside the shape (even–odd over its rings).
fn inside(p: P, shape: &Shape) -> bool {
    let mut odd = false;
    for ring in shape {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let (ax, ay, bx, by) = (
                f64::from(a.x),
                f64::from(a.y),
                f64::from(b.x),
                f64::from(b.y),
            );
            if (ay > p.1) != (by > p.1) && p.0 < (bx - ax) * (p.1 - ay) / (by - ay) + ax {
                odd = !odd;
            }
        }
    }
    odd
}

fn line(a: P, b: P) -> Contour {
    Contour {
        start: pt(a),
        segs: vec![Seg::Line { to: pt(b) }],
        closed: false,
    }
}

/// The knot's holes and scores.
///
/// # Errors
/// A geometry failure.
pub fn knot(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Knot, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let (m, a, q) = layout(spec);
    let c = centre_line(spec, m, a, q);
    let s = f64::from(spec.strand);
    let window: Vec<Shape> = vec![circle(r)];
    let ring = boolean(
        &[circle(r + 4.0 * f64::from(spec.wall + min_gap))],
        &window,
        Bool::Difference,
    )?;
    let strand = boolean(
        &boolean(&band(&c, s), &[], Bool::Union)?,
        &window,
        Bool::Intersect,
    )?;
    let half_gap = min_gap / 2 + 2 * tol;
    let mut wood = boolean(&strand, &ring, Bool::Union)?;
    for _ in 0..4 {
        let closed = offset(&offset(&wood, half_gap, tol)?, -half_gap, tol)?;
        let next = crate::landscape::open_land(&closed, spec.wall, grain, tol)?;
        let moved = total_area2(&boolean(&next, &wood, Bool::Difference)?)
            + total_area2(&boolean(&wood, &next, Bool::Difference)?);
        wood = next;
        if moved == 0 {
            break;
        }
    }
    let mut pieces: Vec<(i64, Shape)> = wood
        .into_iter()
        .map(|p| (total_area2(std::slice::from_ref(&p)), p))
        .collect();
    pieces.sort_by_key(|(a, _)| core::cmp::Reverse(*a));
    let joined: Vec<Shape> = pieces.into_iter().take(1).map(|(_, p)| p).collect();
    let holes: Vec<Shape> = boolean(&window, &joined, Bool::Difference)?
        .into_iter()
        .filter(|h| total_area2(std::slice::from_ref(h)) / 2 >= HOLE_MIN)
        .collect();
    // The over strand's edges, across the under one.
    let cs = crossings(&c);
    let mut score = Vec::new();
    if let Some(top) = over(&cs) {
        let h = s / 2.0;
        for (x, &o) in cs.iter().zip(&top) {
            let u = tangent(&c, x.t[o]);
            let v = tangent(&c, x.t[1 - o]);
            let (nu, nv) = ((-u.1, u.0), (-v.1, v.0));
            let along = u.0 * nv.0 + u.1 * nv.1;
            if along.abs() < 0.2 {
                continue;
            }
            for side in [-1.0, 1.0] {
                let off = side * h * (nu.0 * nv.0 + nu.1 * nv.1);
                let (s0, s1) = ((-h - off) / along, (h - off) / along);
                let base = (x.at.0 + side * h * nu.0, x.at.1 + side * h * nu.1);
                let (lo, hi) = (s0.min(s1), s0.max(s1));
                let (a, b) = (
                    (base.0 + lo * u.0, base.1 + lo * u.1),
                    (base.0 + hi * u.0, base.1 + hi * u.1),
                );
                // Only where the cells either side of the under strand
                // are open (not where a closing filled them).
                let (past, out) = (0.4 * s, side * 0.3 * s);
                let open = |q: P, along: f64| {
                    let q = (
                        q.0 + along * u.0 + out * nu.0,
                        q.1 + along * u.1 + out * nu.1,
                    );
                    holes.iter().any(|hole| inside(q, hole))
                };
                if open(a, -past) && open(b, past) {
                    score.push(line(a, b));
                }
            }
        }
    }
    Ok(Knot { holes, score })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turks_head_alternates_and_is_one_piece() {
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            lobes: 10,
            turns: 0,
            inner: 400,
            strand: 6_000,
            turn: 0,
            wall: 2_500,
        };
        let (m, a, q) = layout(&spec);
        assert!(q >= 2 && gcd(10, q) == 1);
        let c = centre_line(&spec, m, a, q);
        let cs = crossings(&c);
        // A (p, q) Turk's head crosses itself p(q − 1) times.
        assert_eq!(cs.len(), 10 * (q as usize - 1));
        assert!(over(&cs).is_some());
        for lobes in 5..16 {
            let spec = Spec { lobes, ..spec };
            let (m, a, q) = layout(&spec);
            let cs = crossings(&centre_line(&spec, m, a, q));
            assert_eq!(cs.len(), lobes as usize * (q as usize - 1), "{lobes} lobes");
            assert!(over(&cs).is_some(), "{lobes} lobes");
        }
        let k = knot(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(k.holes.len() > 10);
        assert!(
            k.score.len() >= cs.len() / 2 && k.score.len() <= 2 * cs.len(),
            "{} scores for {} crossings, q {q}",
            k.score.len(),
            cs.len()
        );
        let wood = boolean(&[circle(100_000.0)], &k.holes, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
