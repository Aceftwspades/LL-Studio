//! **Gothic tracery** (PLAN M8): rose windows cut as lace, the stone the
//! wood and the glass the holes.
//!
//! - **Lancets:** `lancets` lights radiating from a central oculus, their
//!   sides the spokes set in by half a bar, their heads equilateral
//!   pointed arches (two arcs, each centred on the other's springing,
//!   meeting at 60°) reaching to the rim.
//! - **Oculi:** a round light in the middle, and one in each spandrel
//!   between two arch heads, as big as keeps a bar to the heads, none where
//!   there's no room.
//! - **In orders** ([`crate::orders`]): one window for the whole piece. In
//!   front stand the bold lights, whole. Each layer behind comes in a step,
//!   and what divides a light stands farther back: in a lancet two smaller
//!   ones side by side with a round one above and openings in the corners
//!   (a large round one alone where it's wide for its height), in those the
//!   same again where there's room, and in a round one a foil (`foils` lobes
//!   for the middle one), the cusps between its lobes pointing in.
//! - **Cut clean:** narrow slivers filled and thin parts (the cusp tips)
//!   cut back to the wood's grain-aware width rule, by turns as for the
//!   landscapes, with a ring of frame; the stone is one piece.
//!
//! A layer without a `place` has a window of its own with all of it on the
//! one level, as every layer of an older project has.

use crate::family::Grain;
use crate::orders::{self, Figure, Kind, Light, Sunk};
use crate::recent::Recent;
use crate::relief::Place;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};
use std::sync::Arc;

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
    /// Its place among the layers that share one window; none if it's a layer
    /// of its own.
    pub place: Option<Place>,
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

/// A light with a pointed head, and what divides it.
#[derive(Clone, Debug)]
struct Pointed {
    /// The middles of its foot and of the line its head springs from.
    foot: P,
    spring: P,
    /// Half its width at each, µm.
    half: (f64, f64),
    /// Too wide for its height to have two others side by side.
    short: bool,
    /// How wide the bars between those are, µm, order by order.
    bars: Vec<f64>,
}

impl Pointed {
    fn new(foot: P, spring: P, half: (f64, f64), bars: Vec<f64>) -> Self {
        let mut new = Self {
            foot,
            spring,
            half,
            short: false,
            bars,
        };
        let (up, w) = new.two(new.bars.first().copied().unwrap_or(0.0));
        new.short = up < w.max(LIGHT);
        new
    }

    /// From its foot to where its head springs, µm.
    fn tall(&self) -> f64 {
        libm::hypot(self.spring.0 - self.foot.0, self.spring.1 - self.foot.1).max(1.0)
    }

    /// Half its width `up` µm from its foot.
    fn wide(&self, up: f64) -> f64 {
        self.half.0 + (self.half.1 - self.half.0) / self.tall() * up
    }

    /// How far up the heads of two lights in it spring, and how wide each is
    /// there: lower than its own, to make room for a round one above them.
    fn two(&self, bar: f64) -> (f64, f64) {
        let up = self.tall() - 0.6 * (self.half.1 - bar / 2.0);
        (up, self.wide(up) - bar / 2.0)
    }
}

/// What stands in a light of a rose window.
#[derive(Clone, Debug)]
enum Stone {
    /// Two lights side by side under a round one, in one with a pointed head.
    Lights(Pointed),
    /// The cusps of a foil, in a round one.
    Foil {
        at: P,
        r: f64,
        lobes: u32,
        turn: f64,
    },
}

/// The narrowest a light may be that shares another with one like it, µm.
const LIGHT: f64 = 7_500.0;

/// Half the narrowest gap between lights that's worth opening, µm.
const GAP: f64 = 2_100.0;

/// The least a round light may be across to have a foil in it, µm.
const FOIL: f64 = 11_000.0;

/// A round light, with a foil of `lobes` in it if there's room, one of them at
/// `turn`.
fn round(at: P, r: f64, lobes: u32, turn: f64) -> Light<Stone> {
    Light {
        shape: vec![disc(at, r)],
        width: 2.0 * r,
        figure: (2.0 * r >= FOIL).then_some(Stone::Foil { at, r, lobes, turn }),
    }
}

/// Two lights side by side in `light`, and a round one above them: that one
/// alone where they'd be wider than they're tall.
fn lights(light: &[Shape], of: &Pointed) -> Result<Vec<Light<Stone>>, OpError> {
    let Some((&bar, finer)) = of.bars.split_first() else {
        return Ok(Vec::new());
    };
    let (up, w) = of.two(bar);
    if LIGHT > if of.short { of.half.1 } else { w } {
        return Ok(Vec::new());
    }
    let sides: &[f64] = if of.short { &[] } else { &[-1.0, 1.0] };
    let (foot, half, tall) = (of.foot, of.half, of.tall());
    let (ux, uy) = ((of.spring.0 - foot.0) / tall, (of.spring.1 - foot.1) / tall);
    // Up along its middle, and across.
    let at = |up: f64, across: f64| {
        (
            foot.0 + ux * up - uy * across,
            foot.1 + uy * up + ux * across,
        )
    };
    // Where there's first room for both, above a narrow foot.
    let low = if half.0 < bar / 2.0 && half.1 > half.0 {
        (bar / 2.0 - half.0) * tall / (half.1 - half.0)
    } else {
        0.0
    };
    let far = 4.0 * (tall + half.1);
    let area = |from: (f64, f64), to: (f64, f64)| {
        ring(vec![
            pt(at(from.0, from.1)),
            pt(at(to.0, from.1)),
            pt(at(to.0, to.1)),
            pt(at(from.0, to.1)),
        ])
    };
    let mut all = Vec::new();
    let mut both = Vec::new();
    for &side in sides {
        let (inner, outer) = (side * bar / 2.0, side * of.wide(up));
        let lens = boolean(
            &[disc(at(up, inner), w)],
            &[disc(at(up, outer), w)],
            Bool::Intersect,
        )?;
        let body = boolean(&[area((-far, -far), (up, far))], &lens, Bool::Union)?;
        let beside = [area((-far, inner), (far, side * far))];
        let shape = boolean(
            &boolean(light, &beside, Bool::Intersect)?,
            &body,
            Bool::Intersect,
        )?;
        both.extend(shape.iter().cloned());
        let middle = |up: f64| at(up, side * (bar / 2.0 + of.wide(up)) / 2.0);
        let narrow = (of.wide(low) - bar / 2.0).max(0.0) / 2.0;
        all.push(Light {
            shape,
            width: w,
            figure: Some(Stone::Lights(Pointed::new(
                middle(low),
                middle(up),
                (narrow, w / 2.0),
                finer.to_vec(),
            ))),
        });
    }
    // The largest one on the middle line that keeps a bar to both and stays
    // inside.
    let top = tall + half.1 * libm::sqrt(3.0);
    let from = if both.is_empty() { 0.0 } else { up };
    let (mut best, mut on) = (0.0, tall);
    for k in 0..64 {
        let up = from + (top - from) * f64::from(k) / 64.0;
        let c = at(up, 0.0);
        let room = rings_distance(c, light).min(rings_distance(c, &both) - bar);
        if room > best && crate::flow::inside(c, light) {
            (best, on) = (room, up);
        }
    }
    if best >= 2.0 * bar / 3.0 {
        let c = at(on, 0.0);
        let along = libm::atan2(uy, ux);
        all.push(if both.is_empty() {
            round(c, best, 6, along)
        } else {
            round(c, best, 4, along + core::f64::consts::FRAC_PI_4)
        });
        both.push(disc(c, best));
    }
    // What's left between them, but for bars as wide as those.
    let bars = offset(&both, crate::lace::round(bar), 10)?;
    let left = boolean(light, &bars, Bool::Difference)?;
    for s in left {
        if orders::fits(std::slice::from_ref(&s), GAP) {
            let slim = crate::lace::round(GAP / 2.0);
            for s in offset(&offset(&[s], -slim, 10)?, slim, 10)? {
                if orders::fits(std::slice::from_ref(&s), GAP) {
                    all.push(Light::plain(vec![s], 0.0));
                }
            }
        }
    }
    Ok(all)
}

impl Figure for Stone {
    fn set_back(&self, by: f64) -> Self {
        match self {
            Stone::Lights(of) => Stone::Lights(Pointed {
                half: ((of.half.0 - by).max(0.0), of.half.1 - by),
                ..of.clone()
            }),
            Stone::Foil { at, r, lobes, turn } => Stone::Foil {
                at: *at,
                r: r - by,
                lobes: *lobes,
                turn: *turn,
            },
        }
    }

    fn parts(&self, light: &[Shape]) -> Result<Vec<Light<Self>>, OpError> {
        match self {
            Stone::Lights(of) => lights(light, of),
            Stone::Foil { at, r, lobes, turn } => {
                let shape = boolean(&foil(*at, *r, *lobes, *turn), &[], Bool::Union)?;
                Ok(vec![Light::plain(shape, 1.2 * r)])
            }
        }
    }
}

/// The windows asked for last, by the front layer's spec: every layer of a
/// piece needs the same.
static ROSES: Recent<Spec, Result<Arc<Vec<Sunk>>, OpError>> = Recent::new(8);

/// The rose window that the layer at `place` shares with the others.
fn sunk(spec: &Spec, place: Place) -> Result<Arc<Vec<Sunk>>, OpError> {
    let front = Spec {
        place: Some(place.front()),
        ..*spec
    };
    ROSES.get(front, || orders::sunk(rose(&front)?, place).map(Arc::new))
}

/// The kinds of lights in a rose window: the middle one, the lancets round it,
/// and the round ones between their heads.
fn rose(spec: &Spec) -> Result<Vec<Kind<Stone>>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = spec.lancets.clamp(3, 32);
    let wall = f64::from(spec.wall);
    let bar = f64::from(spec.bar.max(spec.wall));
    let turn = f64::from(spec.turn).to_radians() / 1_000.0;
    let step = core::f64::consts::TAU / f64::from(n);
    let rc = r * f64::from(spec.centre.clamp(50, 700)) / 1_000.0;
    // A lancet up the x axis: its sides half a bar from where it meets the
    // next one, and its head an equilateral arch with its point at the rim.
    let (t, c) = (libm::tan(step / 2.0), bar / 2.0 / libm::cos(step / 2.0));
    let sqrt3 = libm::sqrt(3.0);
    let spring = (r + sqrt3 * c) / (1.0 + sqrt3 * t);
    let half = |x: f64| (x * t - c).max(0.0);
    let y = half(spring);
    let foot = rc.max(c / t);
    let mut one = Vec::new();
    if y > 0.0 {
        let w = 2.0 * y;
        let far = 2.0 * r;
        let strip = ring(vec![
            pt((c / t, 0.0)),
            pt((far, c - far * t)),
            pt((far, far * t - c)),
        ]);
        let lens = boolean(
            &[disc((spring, y), w)],
            &[disc((spring, -y), w)],
            Bool::Intersect,
        )?;
        let below = ring(vec![
            pt((0.0, -far)),
            pt((spring, -far)),
            pt((spring, far)),
            pt((0.0, far)),
        ]);
        let head = boolean(&[below], &lens, Bool::Union)?;
        let sides = boolean(&[strip], &[disc((0.0, 0.0), rc)], Bool::Difference)?;
        one = boolean(&sides, &head, Bool::Intersect)?;
    }
    let turns = |from: u32, by: usize| -> Vec<f64> {
        let all = (from..n).step_by(by);
        all.map(|i| turn + step * f64::from(i)).collect()
    };
    let lobes = match spec.foils {
        0..3 => (n / (1 + n / 9)).max(3),
        k => k.min(12),
    };
    let middle = Kind {
        light: Arc::new(round((0.0, 0.0), rc - bar, lobes, turn)),
        turns: vec![0.0],
        beside: vec![1],
        bare: 1.0,
    };
    // (Few and wide, or round a large middle, they're no more than their heads.)
    let foot = foot.min(spring - 1_000.0);
    let lancet = Arc::new(Light {
        width: 2.0 * y,
        figure: Some(Stone::Lights(Pointed::new(
            (foot, 0.0),
            (spring, 0.0),
            (half(foot), y),
            vec![f64::midpoint(bar, wall), wall],
        ))),
        shape: one,
    });
    // The largest round one between two heads that keeps a bar to both and
    // stays in the window.
    let pair = [
        orders::turned(&lancet.shape, 0.0),
        orders::turned(&lancet.shape, step),
    ]
    .concat();
    let (mut lo, mut hi) = (0.0, r / 4.0);
    let centre = |rho: f64| rotate((r - rho, 0.0), step / 2.0);
    for _ in 0..30 {
        let mid = f64::midpoint(lo, hi);
        if rings_distance(centre(mid), &pair) >= mid + bar {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut kinds = vec![middle];
    let by = if n.is_multiple_of(2) { 2 } else { 1 };
    for from in 0..u32::try_from(by).unwrap_or(1) {
        kinds.push(Kind {
            light: Arc::clone(&lancet),
            turns: turns(from, by),
            beside: vec![0, 3 - usize::try_from(from + 1).unwrap_or(1)],
            bare: 1.0,
        });
    }
    if lo >= 2_500.0 {
        kinds.push(Kind {
            light: Arc::new(round(centre(lo), lo, 3, step / 2.0)),
            turns: turns(0, 1),
            beside: (1..kinds.len()).collect(),
            bare: 0.2,
        });
    }
    Ok(kinds)
}

/// The rose's holes.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let glass = match spec.place {
        Some(place) => orders::glass(&sunk(spec, place)?, place),
        None => alone(spec)?,
    };
    let window: Vec<Shape> = vec![disc((0.0, 0.0), r)];
    let stone = boolean(
        &window,
        &boolean(&glass, &[], Bool::Union)?,
        Bool::Difference,
    )?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

/// What's open in a rose window that's one layer's own.
fn alone(spec: &Spec) -> Result<Vec<Shape>, OpError> {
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
    Ok(glass)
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
            place: None,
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

    /// A rose window for the whole piece, from few wide lights to many
    /// narrow ones, on the smallest piece and the largest.
    #[test]
    fn a_rose_window_goes_back_layer_by_layer() {
        for (d, lancets, centre, of, lit) in [
            (120, 8, 300, 2, false),
            (120, 16, 300, 5, true),
            (200, 3, 200, 4, true),
            (200, 8, 300, 1, false),
            (260, 5, 500, 4, false),
            (260, 8, 300, 6, true),
            (290, 12, 360, 8, false),
        ] {
            let spec = Spec {
                diameter: d * 1_000,
                rim: 18_000,
                lancets,
                foils: 0,
                centre,
                bar: 4_000,
                turn: -90_000,
                wall: 2_500,
                place: None,
            };
            let open = crate::orders::tests::go_down(|p| sunk(&spec, p), (of, lit));
            // In front, the bold lights: a middle one and the lancets, and
            // a round one between each two (with one layer, what divides them
            // too).
            let n = usize::try_from(lancets).unwrap();
            assert!(open[0].len() > n && (of == 1 || open[0].len() <= 2 * n + 1));
            for behind in 0..of {
                let place = Some(Place { behind, of, lit });
                let h = holes(&Spec { place, ..spec }, 2_500, &Grain::PLY, 10).unwrap();
                let r = f64::from(d) * 500.0 - 5_000.0;
                let stone = boolean(&[disc((0.0, 0.0), r)], &h, Bool::Difference).unwrap();
                assert_eq!(stone.len(), 1, "{d} mm, {lancets} lights, {behind} of {of}");
            }
        }
    }

    /// A light wide enough for two has them, with a round one above and what's
    /// left in the corners; one too wide for its height has the round one
    /// alone; a narrow one stays as it is.
    #[test]
    fn a_light_is_divided_by_its_shape() {
        let spec = Spec {
            diameter: 260_000,
            rim: 18_000,
            lancets: 8,
            foils: 0,
            centre: 300,
            bar: 4_000,
            turn: 0,
            wall: 2_500,
            place: None,
        };
        let inside = |lancets, diameter| {
            let kinds = rose(&Spec {
                lancets,
                diameter,
                ..spec
            })
            .unwrap();
            let light = &kinds[1].light;
            let parts = light.figure.as_ref().unwrap().parts(&light.shape).unwrap();
            for p in &parts {
                let out = boolean(&p.shape, &light.shape, Bool::Difference).unwrap();
                assert!(ll_core::ops::total_area2(&out) < 10_000);
            }
            let is = |f: fn(&Stone) -> bool| {
                let figures = parts.iter().filter_map(|p| p.figure.as_ref());
                figures.filter(|s| f(s)).count()
            };
            let two = is(|s| matches!(s, Stone::Lights(_)));
            (two, is(|s| matches!(s, Stone::Foil { .. })), parts.len())
        };
        let (two, foils, all) = inside(8, 260_000);
        assert!((two, foils) == (2, 1) && all > 3, "{two} {foils} {all}");
        let (two, foils, all) = inside(4, 260_000);
        assert!((two, foils) == (0, 1) && all > 1, "{two} {foils} {all}");
        assert_eq!(inside(16, 120_000), (0, 0, 0));
    }
}
