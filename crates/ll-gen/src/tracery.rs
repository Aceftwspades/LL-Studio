//! **Gothic tracery** (PLAN M8): rose windows cut as lace, the stone the
//! wood and the glass the holes.
//!
//! - **Lancets:** `lancets` lights radiating from a central oculus, their
//!   sides the spokes set in by half a bar, their heads equilateral
//!   pointed arches (two arcs, each centred on the other's springing,
//!   meeting at 60°) reaching to a bar inside the rim.
//! - **Oculi:** a foiled circle in the middle (`foils` lobes: trefoil,
//!   quatrefoil…, the cusps between them pointing in), and one in each
//!   spandrel between two arch heads, as big as keeps a bar to the heads
//!   and the rim: a trefoil where there's room, a plain circle where
//!   there's less, none where there's none.
//! - **Cut clean:** narrow slivers filled and thin parts (the cusp tips)
//!   cut back to the wood's grain-aware width rule, by turns as for the
//!   landscapes, with a ring of frame; the stone is one piece.

use crate::family::Grain;
use crate::web::HOLE_MIN;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// A rose window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Lancets round the rose, 3–32.
    pub lancets: u32,
    /// Lobes of the central foil, 3–12; 0 picks them.
    pub foils: u32,
    /// The central oculus's radius, ‰ of the window's.
    pub centre: i32,
    /// Bar (the stone between lights), µm.
    pub bar: i32,
    /// Turn, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
}

type P = (f64, f64);

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

fn ring(pts: Vec<Point>) -> Shape {
    let mut r = pts;
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    vec![r]
}

fn disc(c: P, r: f64) -> Shape {
    ring(
        (0..128)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 128.0;
                pt((c.0 + r * libm::cos(a), c.1 + r * libm::sin(a)))
            })
            .collect(),
    )
}

/// A `k`-foil reaching `extent` from `c`: `k` overlapping lobes round a
/// middle disc, the cusps between them pointing in.
fn foil(c: P, extent: f64, k: u32, turn: f64) -> Vec<Shape> {
    let s = libm::sin(core::f64::consts::PI / f64::from(k));
    let f = extent / (1.0 + 1.35 * s);
    let lobe = 1.35 * s * f;
    let mut out = vec![disc(c, f)];
    for i in 0..k {
        let a = turn + core::f64::consts::TAU * f64::from(i) / f64::from(k);
        out.push(disc((c.0 + f * libm::cos(a), c.1 + f * libm::sin(a)), lobe));
    }
    out
}

fn rotate(p: P, a: f64) -> P {
    let (c, s) = (libm::cos(a), libm::sin(a));
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

/// One lancet on the +x axis (the window `r` µm, the lights from `r0`).
fn lancet(r: f64, r0: f64, n: u32, bar: f64) -> Result<Vec<Shape>, OpError> {
    let alpha = core::f64::consts::PI / f64::from(n);
    let (ta, ca) = (libm::tan(alpha), libm::cos(alpha));
    let c = bar / 2.0 / ca;
    // Half-width at x: the spoke set in by half a bar.
    let half = |x: f64| x * ta - c;
    // The springing, so the apex sits a bar inside the rim.
    let r1 = r - bar;
    let sqrt3 = libm::sqrt(3.0);
    let xs = (r1 + sqrt3 * c) / (1.0 + sqrt3 * ta);
    let y = half(xs);
    if xs <= r0 || y <= 0.0 {
        return Ok(Vec::new());
    }
    let far = 2.0 * r;
    let strip = ring(vec![
        pt((c / ta, 0.0)),
        pt((far, -half(far))),
        pt((far, half(far))),
    ]);
    // Two discs centred on the springings, radius the width: their lens's
    // outer half is the arch head.
    let w = 2.0 * y;
    let vesica = boolean(&[disc((xs, y), w)], &[disc((xs, -y), w)], Bool::Intersect)?;
    let below = ring(vec![
        pt((r0, -far)),
        pt((xs, -far)),
        pt((xs, far)),
        pt((r0, far)),
    ]);
    let head = boolean(&[below], &vesica, Bool::Union)?;
    let sides = boolean(&[strip], &[disc((0.0, 0.0), r0)], Bool::Difference)?;
    let light = boolean(&sides, &head, Bool::Intersect)?;
    // Geometric tracery where there's room: a mullion up the middle, two
    // pointed sub-lights either side of it springing lower than the
    // light, and a foiled oculus in the head above them.
    let w2 = y - bar / 2.0;
    if w2 < 2.5 * bar {
        return Ok(light);
    }
    let xs2 = xs - 0.6 * w2;
    if xs2 <= r0 + bar {
        return Ok(light);
    }
    let mut subs = Vec::new();
    for side in [-1.0, 1.0] {
        let (inner, outer) = (side * bar / 2.0, side * half(xs2));
        let w = (outer - inner).abs();
        let half_plane = ring(vec![
            pt((r0, inner)),
            pt((far, inner)),
            pt((far, side * far)),
            pt((r0, side * far)),
        ]);
        let sub_vesica = boolean(
            &[disc((xs2, inner), w)],
            &[disc((xs2, outer), w)],
            Bool::Intersect,
        )?;
        let below = ring(vec![
            pt((r0, -far)),
            pt((xs2, -far)),
            pt((xs2, far)),
            pt((r0, far)),
        ]);
        let shape = boolean(&[below], &sub_vesica, Bool::Union)?;
        subs.extend(boolean(
            &boolean(&light, &[half_plane], Bool::Intersect)?,
            &shape,
            Bool::Intersect,
        )?);
    }
    // The biggest circle on the axis above the sub-lights keeping a bar to
    // them and to the light's own edge.
    let apex = xs + y * libm::sqrt(3.0);
    let (mut best, mut at) = (0.0, xs);
    for k in 0..48 {
        let x = xs2 + (apex - xs2) * f64::from(k) / 48.0;
        let room = rings_distance((x, 0.0), &light).min(rings_distance((x, 0.0), &subs)) - bar;
        if room > best {
            (best, at) = (room, x);
        }
    }
    let oculus = if best >= 6_000.0 {
        foil((at, 0.0), best, 4, core::f64::consts::FRAC_PI_4)
    } else if best >= 2_500.0 {
        vec![disc((at, 0.0), best)]
    } else {
        Vec::new()
    };
    Ok([subs, oculus].concat())
}

fn rings_distance(p: P, shapes: &[Shape]) -> f64 {
    let mut best = f64::MAX;
    for s in shapes {
        for r in s {
            let n = r.len();
            for i in 0..n {
                let (a, b) = (r[i], r[(i + 1) % n]);
                let (ax, ay) = (f64::from(a.x), f64::from(a.y));
                let (dx, dy) = (f64::from(b.x) - ax, f64::from(b.y) - ay);
                let l2 = (dx * dx + dy * dy).max(1e-9);
                let t = (((p.0 - ax) * dx + (p.1 - ay) * dy) / l2).clamp(0.0, 1.0);
                best = best.min(libm::hypot(p.0 - ax - t * dx, p.1 - ay - t * dy));
            }
        }
    }
    best
}

/// The rose's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = spec.lancets.clamp(3, 32);
    let bar = f64::from(spec.bar.max(spec.wall));
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let rc = r * f64::from(spec.centre.clamp(50, 700)) / 1_000.0;
    let k = if spec.foils >= 3 {
        spec.foils.min(12)
    } else {
        (n / 2).clamp(3, 8)
    };
    let mut glass = foil((0.0, 0.0), rc - bar, k, turn);
    let one = lancet(r, rc, n, bar)?;
    let step = core::f64::consts::TAU / f64::from(n);
    let place = |shapes: &[Shape], a: f64| -> Vec<Shape> {
        shapes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|ring| {
                        ring.iter()
                            .map(|p| pt(rotate((f64::from(p.x), f64::from(p.y)), a)))
                            .collect()
                    })
                    .collect()
            })
            .collect()
    };
    // The spandrel oculus between lancet 0 and 1, as big as keeps a bar
    // to both heads and the rim.
    let pair: Vec<Shape> = [place(&one, 0.0), place(&one, step)].concat();
    let (mut lo, mut hi) = (0.0, r / 4.0);
    let centre_at = |rho: f64| rotate((r - bar - rho, 0.0), step / 2.0);
    for _ in 0..30 {
        let mid = f64::midpoint(lo, hi);
        if rings_distance(centre_at(mid), &pair) >= mid + bar {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let oculus = if lo >= 6_000.0 {
        foil((0.0, 0.0), lo, 3, 0.0)
    } else if lo >= 2_500.0 {
        vec![disc((0.0, 0.0), lo)]
    } else {
        Vec::new()
    };
    let rest = centre_at(lo);
    for i in 0..n {
        let a = turn + step * f64::from(i);
        glass.extend(place(&one, a));
        let c = rotate(rest, turn + step * f64::from(i));
        // Trefoil lobes pointing out, toward the rim.
        let a_out = libm::atan2(c.1, c.0);
        glass.extend(place(&oculus, a_out).into_iter().map(|s| {
            s.into_iter()
                .map(|ring| {
                    ring.into_iter()
                        .map(|p| pt((f64::from(p.x) + c.0, f64::from(p.y) + c.1)))
                        .collect()
                })
                .collect()
        }));
    }
    let window: Vec<Shape> = vec![disc((0.0, 0.0), r)];
    let frame = boolean(
        &[disc((0.0, 0.0), r + 4.0 * f64::from(spec.wall + min_gap))],
        &window,
        Bool::Difference,
    )?;
    let glass = boolean(
        &boolean(&glass, &[], Bool::Union)?,
        &window,
        Bool::Intersect,
    )?;
    let mut wood = boolean(
        &boolean(&window, &glass, Bool::Difference)?,
        &frame,
        Bool::Union,
    )?;
    let half_gap = min_gap / 2 + 2 * tol;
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
    let stone: Vec<Shape> = pieces.into_iter().take(1).map(|(_, p)| p).collect();
    Ok(boolean(&window, &stone, Bool::Difference)?
        .into_iter()
        .filter(|h| total_area2(std::slice::from_ref(h)) / 2 >= HOLE_MIN)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rose_window_is_one_piece_of_stone() {
        let spec = Spec {
            diameter: 220_000,
            rim: 18_000,
            lancets: 8,
            foils: 0,
            centre: 280,
            bar: 4_000,
            turn: 0,
            wall: 2_500,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        // The centre foil, eight lancets and eight spandrel oculi.
        assert!(h.len() >= 17, "{} holes", h.len());
        let stone = boolean(&[disc((0.0, 0.0), 110_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(stone.len(), 1);
        for n in [5, 24] {
            assert!(holes(&Spec { lancets: n, ..spec }, 2_500, &Grain::PLY, 10).is_ok());
        }
    }
}
