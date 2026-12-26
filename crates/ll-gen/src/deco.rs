//! **Art deco sunbursts** (PLAN M8's art deco): rays round a sun, cut as
//! lace.
//!
//! - **Rays:** `rays` pairs round the sun, each pair a long ray and a
//!   short one. The stone between rays is spokes of constant width (a
//!   bar), so each ray is a wedge widening outward, with a gable at the rim.
//! - **Zigzags:** the short rays end at `tier` in a point, and beyond it
//!   their wedge has zigzags across it up to the rim, all pointing out.
//! - **In orders** ([`crate::orders`]): one sunburst for the whole piece. In
//!   front, the sun and the long rays are whole; each layer behind comes in a
//!   step, and the long rays' own bars, first one at `tier`, then the
//!   zigzags beyond it, stand farther back.
//! - **Cut clean:** [`crate::tidy`] fills narrow gaps and cuts thin parts
//!   back; the stone is one piece.
//!
//! A layer without a `place` has a sunburst of its own round a stone sun, all
//! on the one level, as every layer of an older project has.

use crate::family::Grain;
use crate::orders::{self, Figure, Kind, Light, Sunk};
use crate::recent::Recent;
use crate::relief::Place;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};
use std::sync::Arc;

/// A sunburst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Ray pairs (a long and a short ray each), 4–48.
    pub rays: u32,
    /// The sun's radius, ‰ of the window's.
    pub sun: i32,
    /// The tier ring's radius, ‰ of the window's.
    pub tier: i32,
    /// Bar (the stone between rays), µm.
    pub bar: i32,
    /// Turn, millidegrees.
    pub turn: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Its place among the layers that share one sunburst; none if it's a
    /// layer of its own.
    pub place: Option<Place>,
}

type P = (f64, f64);

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

fn poly(pts: &[P], a: f64) -> Shape {
    let (c, s) = (libm::cos(a), libm::sin(a));
    let mut r: Vec<Point> = pts
        .iter()
        .map(|p| pt((p.0 * c - p.1 * s, p.0 * s + p.1 * c)))
        .collect();
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    vec![r]
}

/// How far a zigzag falls back on each side of its point, for each µm out from
/// the middle of its ray.
const GABLE: f64 = 0.6;

/// How far apart the zigzags of a ray's outer part are, µm, more or less.
const ZIGZAG: f64 = 15_000.0;

/// What divides a ray: bars across it, each pointing out like a gable.
#[derive(Clone, Debug)]
struct Zigzags {
    /// How far out their points are, µm: those that divide it first, then
    /// those that divide what's outside the first.
    at: Vec<Vec<f64>>,
    /// How wide they are, µm.
    bar: f64,
}

/// What of `light`, a ray along the x axis, is between two zigzags whose
/// points are at `from` and `to`.
fn between(light: &[Shape], from: f64, to: f64) -> Result<Vec<Shape>, OpError> {
    let far = to.abs() + from.abs();
    let back = GABLE * far;
    let band = [
        (from - back, -far),
        (from, 0.0),
        (from - back, far),
        (to - back, far),
        (to, 0.0),
        (to - back, -far),
    ];
    boolean(light, &[poly(&band, 0.0)], Bool::Intersect)
}

impl Zigzags {
    /// Half of what a zigzag takes along the middle of the ray.
    fn half(&self) -> f64 {
        self.bar / 2.0 * libm::sqrt(1.0 + GABLE * GABLE)
    }
}

impl Figure for Zigzags {
    fn set_back(&self, _by: f64) -> Self {
        self.clone()
    }

    fn parts(&self, light: &[Shape]) -> Result<Vec<Light<Self>>, OpError> {
        let Some((now, then)) = self.at.split_first() else {
            return Ok(Vec::new());
        };
        let half = self.half();
        let far = 1e6;
        let from = core::iter::once(0.0).chain(now.iter().map(|t| t + half));
        let to = now.iter().map(|t| t - half).chain(core::iter::once(far));
        let mut all = Vec::new();
        for (from, to) in from.zip(to) {
            let shape = between(light, from, to)?;
            let inside: Vec<Vec<f64>> = then
                .iter()
                .map(|ts| {
                    ts.iter()
                        .copied()
                        .filter(|t| (from..to).contains(t))
                        .collect()
                })
                .filter(|ts: &Vec<f64>| !ts.is_empty())
                .collect();
            let wide = if to < far { to - from } else { ZIGZAG };
            let mut part = Light::plain(shape, wide.min(ZIGZAG));
            if !inside.is_empty() {
                part.figure = Some(Self {
                    at: inside,
                    bar: self.bar,
                });
            }
            all.push(part);
        }
        Ok(all)
    }
}

/// The sunbursts asked for last, by the front layer's spec: every layer of a
/// piece needs the same.
static BURSTS: Recent<Spec, Result<Arc<Vec<Sunk>>, OpError>> = Recent::new(8);

/// The sunburst that the layer at `place` shares with the others.
fn sunk(spec: &Spec, place: Place) -> Result<Arc<Vec<Sunk>>, OpError> {
    let front = Spec {
        place: Some(place.front()),
        ..*spec
    };
    BURSTS.get(front, || orders::sunk(burst(&front)?, place).map(Arc::new))
}

/// The kinds of openings in a sunburst: the sun, the long rays, and the short
/// ones with their zigzags.
fn burst(spec: &Spec) -> Result<Vec<Kind<Zigzags>>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = spec.rays.clamp(4, 48);
    let bar = f64::from(spec.bar.max(spec.wall));
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let share = |v: i32| r * f64::from(v) / 1_000.0;
    let sun = share(spec.sun.clamp(50, 600));
    // Rays that end right at the sun would be no more than dots.
    let tier = share(spec.tier.clamp(200, 900)).max(sun + 4.0 * bar);
    // And where nothing would fit outside the ring, there's none.
    let ring = r - tier > 2.0 * bar;
    // A ray's sides, half a bar from where it meets the next one.
    let half = core::f64::consts::PI / f64::from(2 * n);
    let (t, c) = (libm::tan(half), bar / 2.0 / libm::cos(half));
    let from = sun + bar;
    // Where the gable's shoulders are when its point is at the edge.
    let shoulder = (r + GABLE * c) / (1.0 + GABLE * t);
    let start = (libm::sqrt(from * from * (1.0 + t * t) - c * c) + c * t) / (1.0 + t * t);
    let (start, w0) = if start * t > c {
        (start, start * t - c)
    } else {
        (c / t, 0.0)
    };
    let out = shoulder * t - c;
    let mut sides = vec![(start, w0), (shoulder, out), (r, 0.0), (shoulder, -out)];
    if w0 > 0.0 {
        sides.push((start, -w0));
        sides.push((from, 0.0));
    }
    let ray = [poly(&sides, 0.0)];
    let ranks = ((r - tier) / ZIGZAG).round().max(1.0);
    let zigzags: Vec<f64> = (1..)
        .map(f64::from)
        .take_while(|k| *k < ranks)
        .map(|k| tier + (r - tier) * k / ranks)
        .collect();
    let all = Zigzags {
        at: if ring {
            vec![vec![tier], zigzags.clone()]
        } else {
            Vec::new()
        },
        bar,
    };
    let half_bar = all.half();
    let (inner, at) = if ring {
        (between(&ray, 0.0, tier - half_bar)?, tier)
    } else {
        (ray.to_vec(), r)
    };
    let turns = |by: f64| -> Vec<f64> {
        let step = core::f64::consts::TAU / f64::from(n);
        (0..n).map(|i| turn + by + step * f64::from(i)).collect()
    };
    let kind = |light, turns, beside| Kind {
        light: Arc::new(light),
        turns,
        beside,
        bare: 1.0,
    };
    let short = turns(2.0 * half);
    let mut kinds = vec![
        kind(
            Light::plain(vec![crate::tidy::circle(sun)], 2.0 * sun),
            vec![0.0],
            vec![1, 2],
        ),
        kind(
            Light {
                shape: ray.to_vec(),
                width: 1.4 * out,
                figure: Some(all),
            },
            turns(0.0),
            Vec::new(),
        ),
        kind(
            Light::plain(inner, 2.0 * (at * t - c)),
            short.clone(),
            vec![0, 1],
        ),
    ];
    let tips = core::iter::once(tier).chain(zigzags.iter().copied());
    let ends = zigzags
        .iter()
        .map(|z| z - half_bar)
        .chain(core::iter::once(r));
    for (tip, end) in tips.zip(ends).filter(|_| ring) {
        let k = kinds.len();
        kinds.push(kind(
            Light::plain(between(&ray, tip + half_bar, end)?, end - tip - half_bar),
            short.clone(),
            vec![1, k - 1],
        ));
    }
    Ok(kinds)
}

/// The sunburst's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let glass = match spec.place {
        Some(place) => orders::glass(&sunk(spec, place)?, place),
        None => alone(spec, min_gap),
    };
    let window: Vec<Shape> = vec![crate::tidy::circle(r)];
    let stone = boolean(
        &window,
        &boolean(&glass, &[], Bool::Union)?,
        Bool::Difference,
    )?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

/// What's open in a sunburst that's one layer's own.
fn alone(spec: &Spec, min_gap: i32) -> Vec<Shape> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = spec.rays.clamp(4, 48);
    let bar = f64::from(spec.bar.max(spec.wall));
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    // Each ray's wedge: half-angle `half` about its axis, the sides set in
    // by half a bar.
    let pitch = core::f64::consts::PI / f64::from(n);
    let (t, c) = (libm::tan(pitch / 2.0), bar / 2.0 / libm::cos(pitch / 2.0));
    let w = |x: f64| (x * t - c).max(0.0);
    // The sun past where the spokes' sides meet; the rays start there as
    // points toward it (the clean-up blunts them where they're too thin).
    let floor = c / t + bar;
    let rs = (r * f64::from(spec.sun.clamp(50, 600)) / 1_000.0).max(floor);
    let tier = (r * f64::from(spec.tier.clamp(200, 900)) / 1_000.0).max(rs + 4.0 * bar);
    let (x0, x1, x2) = (rs + bar, tier - bar / 2.0, r - bar);
    if x1 <= x0 + bar {
        return Vec::new();
    }
    let wedge = |a: f64, b: f64| -> Vec<P> { vec![(a, -w(a)), (b, -w(b)), (b, w(b)), (a, w(a))] };
    // From a point at `a` toward the sun, widening to the wedge.
    let pointed = |a: f64, b: f64| -> Vec<P> {
        let s = (a + 2.0 * w(a + 2.0 * bar)).min(f64::midpoint(a, b));
        vec![(a, 0.0), (s, -w(s)), (b, -w(b)), (b, w(b)), (s, w(s))]
    };
    let mut glass = Vec::new();
    for i in 0..n {
        let a = turn + 2.0 * pitch * f64::from(i);
        // The long ray, stepped by the tier ring.
        glass.push(poly(&pointed(x0, x1), a));
        glass.push(poly(&wedge(tier + bar / 2.0, x2), a));
        // The short ray, ending in an arrow point under the tier ring.
        let b = a + pitch;
        let tip = w(x1);
        let shoulder = x1 - tip;
        let start = x0 + 2.0 * bar;
        let s = (start + 2.0 * w(start + 2.0 * bar)).min(f64::midpoint(start, shoulder));
        if shoulder > s + bar {
            glass.push(poly(
                &[
                    (start, 0.0),
                    (s, -w(s)),
                    (shoulder, -w(shoulder)),
                    (x1, 0.0),
                    (shoulder, w(shoulder)),
                    (s, w(s)),
                ],
                b,
            ));
        }
        // Stacked chevrons above it, pointing out.
        let mut x = tier + bar / 2.0;
        loop {
            let hw = w(x) * 0.9;
            let d = hw * 0.8;
            let slant = libm::hypot(hw, d) / hw.max(1.0);
            let thick = (f64::from(min_gap) * 1.6).max(3_000.0) * slant;
            if hw < f64::from(min_gap) || x + thick + d > x2 {
                break;
            }
            glass.push(poly(
                &[
                    (x, -hw),
                    (x + d, 0.0),
                    (x, hw),
                    (x + thick, hw),
                    (x + thick + d, 0.0),
                    (x + thick, -hw),
                ],
                b,
            ));
            x += thick + bar * slant;
        }
    }
    glass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;

    #[test]
    fn a_sunburst_is_one_piece_of_stone() {
        let spec = Spec {
            diameter: 220_000,
            rim: 18_000,
            rays: 12,
            sun: 220,
            tier: 600,
            bar: 3_500,
            turn: 0,
            wall: 2_500,
            place: None,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        // Two long-ray parts and a short ray a pair at least, and chevrons.
        assert!(h.len() > 3 * 12, "{} holes", h.len());
        let stone = boolean(&[circle(102_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(stone.len(), 1);
    }

    /// A sunburst for the whole piece, from few wide rays to many narrow
    /// ones, on the smallest piece and the largest.
    #[test]
    fn a_sunburst_goes_back_layer_by_layer() {
        for (d, rays, of, lit) in [
            (120, 8, 2, false),
            (120, 24, 5, true),
            (200, 4, 4, false),
            (200, 8, 1, false),
            (260, 8, 6, true),
            (290, 14, 8, false),
        ] {
            let spec = Spec {
                diameter: d * 1_000,
                rim: 18_000,
                rays,
                sun: 220,
                tier: 560,
                bar: 3_500,
                turn: -90_000,
                wall: 2_500,
                place: None,
            };
            let open = crate::orders::tests::go_down(|p| sunk(&spec, p), (of, lit));
            // In front, the sun and the rays: the long ones whole.
            assert!(open[0].len() > 2 * usize::try_from(rays).unwrap());
            for behind in 0..of {
                let place = Some(Place { behind, of, lit });
                let h = holes(&Spec { place, ..spec }, 2_500, &Grain::PLY, 10).unwrap();
                let r = f64::from(d) * 500.0 - 5_000.0;
                let stone = boolean(&[circle(r)], &h, Bool::Difference).unwrap();
                assert_eq!(stone.len(), 1, "{d} mm, {rays} rays, {behind} of {of}");
            }
        }
    }

    /// Thick spokes on a small piece leave no room for a ring: the rays go
    /// to the rim.
    #[test]
    fn a_small_sunburst_in_hardwood_is_rays_alone() {
        let spec = Spec {
            diameter: 120_000,
            rim: 18_000,
            rays: 8,
            sun: 220,
            tier: 560,
            bar: 6_580,
            turn: 0,
            wall: 4_700,
            place: None,
        };
        let kinds = burst(&spec).unwrap();
        assert_eq!(kinds.len(), 3);
        crate::orders::tests::go_down(|p| sunk(&spec, p), (3, true));
    }
}
