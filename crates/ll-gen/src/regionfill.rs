//! **Region fills** (PLAN M8; "tangle-style", named so in the UI to keep
//! clear of the trademark): a few smooth strings cross the window and cut
//! it into regions, and each region is filled with its own small repeating
//! pattern, cut as lace.
//!
//! - **Strings:** each runs rim to rim, a chord bent into a gentle S, and
//!   is a band of wood a bar wide; the regions are what lies between.
//! - **Patterns:** orbs (a hexagonal grid of round holes), stripes,
//!   waves, bricks, honeycomb, diamonds, scales (rows of crescents) and
//!   checks (every other square). Each region takes the next pattern in
//!   that order from a seeded start, turned by its own angle, so
//!   neighbours differ.
//! - **Border:** each region is shrunk by half a bar before its pattern is
//!   cut, so every region keeps a rim of wood along its strings.
//! - **In a stack** ([`Place`]) the layers share their strings, and each
//!   region's pattern is on one of them: those in front of it are open
//!   there, each edge a step further in than the last, and the one behind it
//!   is plain wood, or open too for light to come through. The regions are
//!   dealt out so that each layer has as much to show as the next, and
//!   neighbours are on different ones. One too small for a pattern is open
//!   all the way down. The strings are the best of a few draws, by how much
//!   alike the regions are in size.
//! - **Cut clean:** the shared clean-up ([`crate::tidy`]) fills narrow
//!   gaps, cuts back thin wood (crescent tips, pattern slivers at a
//!   region's edge) and keeps the wood joined to the rim.

use crate::deal::{Part, deal};
use crate::family::Grain;
use crate::recent::Recent;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use std::cmp::Ordering;
use std::sync::Arc;

/// A region's pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Round holes on a hexagonal grid.
    Orbs,
    /// Parallel slots.
    Stripes,
    /// Wavy slots.
    Waves,
    /// Staggered rectangles.
    Bricks,
    /// Hexagons.
    Honeycomb,
    /// Diamonds, sharp at 60°, like a harlequin's.
    Diamonds,
    /// Rows of fish scales.
    Scales,
    /// Every other square of a grid.
    Checks,
}

impl Pattern {
    /// Every pattern, in the order regions take them.
    pub const ALL: [Self; 8] = [
        Self::Orbs,
        Self::Stripes,
        Self::Scales,
        Self::Honeycomb,
        Self::Waves,
        Self::Diamonds,
        Self::Bricks,
        Self::Checks,
    ];
}

/// A region-filled piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Strings across the window, 1–9.
    pub strings: u32,
    /// The patterns' repeat, µm.
    pub cell: i32,
    /// The strings' bends and the patterns' turns: the same seed draws the
    /// same piece.
    pub seed: u64,
    /// Bar: the strings' width, µm.
    pub bar: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Its place among the layers that share its regions; none if they're
    /// its own.
    pub place: Option<Place>,
}

/// Where a layer stands among those that share their regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// How many of them are in front of it.
    pub behind: u32,
    /// How many there are.
    pub of: u32,
    /// Light comes from behind: what's behind a pattern is open too, where
    /// it would be plain wood.
    pub lit: bool,
}

/// How far apart shared regions are before a layer's bar comes between
/// them, µm: the same whatever wood the layer is of.
const APART: i32 = 1_000;

/// The least of a region that a pattern is made for, µm².
const LEAST: i64 = 220_000_000;

type P = (f64, f64);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a uniform")]
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u
    }
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

/// A ring of points as a counter-clockwise shape.
fn ring(pts: &[P]) -> Shape {
    let mut r: Vec<Point> = pts.iter().map(|&p| pt(p)).collect();
    r.dedup();
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    vec![r]
}

/// A polygon of `n` sides round `c`, radius `r`, turned `a`.
fn poly(c: P, r: f64, n: u32, a: f64) -> Shape {
    let pts: Vec<P> = (0..n)
        .map(|k| {
            let t = a + core::f64::consts::TAU * f64::from(k) / f64::from(n);
            (c.0 + r * libm::cos(t), c.1 + r * libm::sin(t))
        })
        .collect();
    ring(&pts)
}

/// The string from angle `a` to angle `b` on the circle of radius `r`, bent
/// sideways by `bend` × its length in an S.
fn string(r: f64, a: f64, b: f64, bend: f64) -> Vec<P> {
    let p = (r * libm::cos(a), r * libm::sin(a));
    let q = (r * libm::cos(b), r * libm::sin(b));
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let whole = core::f64::consts::TAU;
    let n = crate::sides::of_curve(libm::hypot(dx, dy) * bend.abs() * whole * whole);
    (0..=n)
        .map(|s| {
            let t = f64::from(s) / f64::from(n);
            let w = bend * libm::sin(whole * t);
            (p.0 + dx * t - dy * w, p.1 + dy * t + dx * w)
        })
        .collect()
}

/// A band `w` wide along a gently bent line, square at both ends.
fn band(line: &[P], w: f64) -> Shape {
    let side = |h: f64| {
        let at = |k: usize| line[k.min(line.len() - 1)];
        (0..line.len()).map(move |k| {
            let (a, b) = (at(k.saturating_sub(1)), at(k + 1));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let k_h = h / libm::hypot(dx, dy).max(1e-9);
            (at(k).0 - dy * k_h, at(k).1 + dx * k_h)
        })
    };
    let pts: Vec<P> = side(w / 2.0).chain(side(-w / 2.0).rev()).collect();
    ring(&pts)
}

/// The pattern's holes over the square of half-side `r` round the origin,
/// cell `c`, walls between neighbouring holes at least `g`, turned `turn`.
fn holes_of(pattern: Pattern, r: f64, c: f64, g: f64, turn: f64) -> Vec<Shape> {
    let (ct, st) = (libm::cos(turn), libm::sin(turn));
    let at = |p: P| (p.0 * ct - p.1 * st, p.0 * st + p.1 * ct);
    let shape = |pts: &[P]| -> Shape { ring(&pts.iter().map(|&p| at(p)).collect::<Vec<_>>()) };
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
    let n = (r / c).ceil() as i32 + 1;
    let mut out = Vec::new();
    let pi = core::f64::consts::PI;
    match pattern {
        Pattern::Orbs => {
            let h = c * libm::sqrt(3.0) / 2.0;
            for j in -n - 1..=n + 1 {
                for i in -n - 1..=n + 1 {
                    let x = f64::from(i) * c + if j % 2 == 0 { 0.0 } else { c / 2.0 };
                    let y = f64::from(j) * h;
                    let rr = (c - g) / 2.0;
                    out.push(poly(at((x, y)), rr, crate::sides::of_circle(rr), 0.0));
                }
            }
        }
        Pattern::Stripes => {
            for i in -n..=n {
                let x = f64::from(i) * c;
                out.push(shape(&[
                    (x - (c - g) / 2.0, -r - c),
                    (x + (c - g) / 2.0, -r - c),
                    (x + (c - g) / 2.0, r + c),
                    (x - (c - g) / 2.0, r + c),
                ]));
            }
        }
        Pattern::Waves => {
            // One wave every three cells, 0.15 of one high.
            let (long, k) = (2.0 * (r + c), 2.0 * pi / (3.0 * c));
            let m = crate::sides::of_curve(0.15 * c * k * k * long * long);
            for i in -n..=n {
                let x0 = f64::from(i) * c;
                let side = |dx: f64| -> Vec<P> {
                    (0..=m)
                        .map(|s| {
                            let y = -r - c + long * f64::from(s) / f64::from(m);
                            (x0 + dx + 0.15 * c * libm::sin(k * y), y)
                        })
                        .collect()
                };
                // The wave leans the slots: a wall measured across them is
                // thinner than along x, so a fifth more.
                let h = (c - 1.2 * g) / 2.0;
                let mut pts = side(-h);
                pts.extend(side(h).into_iter().rev());
                out.push(shape(&pts));
            }
        }
        Pattern::Bricks => {
            let (bw, bh) = (2.0 * c, c);
            for j in -n..=n {
                let off = if j % 2 == 0 { 0.0 } else { c };
                for i in -n / 2 - 1..=n / 2 + 1 {
                    let x = f64::from(i) * bw + off;
                    let y = f64::from(j) * bh;
                    let (hw, hh) = ((bw - g) / 2.0, (bh - g) / 2.0);
                    out.push(shape(&[
                        (x - hw, y - hh),
                        (x + hw, y - hh),
                        (x + hw, y + hh),
                        (x - hw, y + hh),
                    ]));
                }
            }
        }
        Pattern::Honeycomb => {
            // Pointy hexagons on a hexagonal grid, `g` between flats.
            let h = c * libm::sqrt(3.0) / 2.0;
            for j in -n - 1..=n + 1 {
                for i in -n - 1..=n + 1 {
                    let x = f64::from(i) * c + if j % 2 == 0 { 0.0 } else { c / 2.0 };
                    let y = f64::from(j) * h;
                    out.push(poly(
                        at((x, y)),
                        (c - g) / libm::sqrt(3.0),
                        6,
                        turn + pi / 6.0,
                    ));
                }
            }
        }
        Pattern::Diamonds => {
            // Two triangles of equal sides back to back, each pair as big
            // as a cell: `a` across the middle, `b` to the tips.
            let b = c * (libm::sqrt(3.0) / 2.0).sqrt();
            let a = b / libm::sqrt(3.0);
            // Half a wall less all round.
            let k = 1.0 - g / b;
            for j in -n - 1..=n + 1 {
                for i in -2 * n..=2 * n {
                    if (i + j) % 2 != 0 {
                        continue;
                    }
                    let (x, y) = (f64::from(i) * a, f64::from(j) * b);
                    out.push(shape(&[
                        (x + k * a, y),
                        (x, y + k * b),
                        (x - k * a, y),
                        (x, y - k * b),
                    ]));
                }
            }
        }
        Pattern::Scales => {
            // Each scale is a half disc under the rims of the two above it,
            // so they'd cover everything: in rows a radius apart, staggered,
            // each as big as a cell. Less half a wall all round, `g` stays
            // between them.
            let (rr, h) = (c * core::f64::consts::FRAC_1_SQRT_2, g / 2.0);
            let arc = |r: f64, a: f64, b: f64| {
                let m = crate::sides::of_arc(r, b - a);
                (0..=m).map(move |k| {
                    let t = a + (b - a) * f64::from(k) / f64::from(m);
                    (r * libm::cos(t), r * libm::sin(t))
                })
            };
            // Its corners are h inside its own rim and h outside another's,
            // its tip h outside both.
            let s = 2.0 * h - rr;
            let low = (s + (2.0 * (rr - h) * (rr - h) - s * s).max(0.0).sqrt()) / 2.0;
            let corner = libm::atan2(low, low - s);
            let from = libm::atan2(rr + low, rr + s - low);
            let to = libm::acos(rr / (rr + h));
            let left: Vec<P> = arc(rr + h, from, to)
                .map(|p| (p.0 - rr, p.1 - rr))
                .collect();
            let mut scale: Vec<P> = arc(rr - h, corner, pi - corner).collect();
            scale.extend(&left);
            scale.extend(left.iter().rev().map(|p| (-p.0, p.1)));
            for j in -2 * n..=2 * n {
                let off = if j % 2 == 0 { 0.0 } else { rr };
                for i in -n - 1..=n + 1 {
                    let (x, y) = (f64::from(i) * 2.0 * rr + off, f64::from(j) * rr);
                    let pts: Vec<P> = scale.iter().map(|p| (p.0 + x, p.1 + y)).collect();
                    out.push(shape(&pts));
                }
            }
        }
        Pattern::Checks => {
            for j in -n..=n {
                for i in -n..=n {
                    if (i + j) % 2 != 0 {
                        continue;
                    }
                    let (x, y) = (f64::from(i) * c, f64::from(j) * c);
                    // Corner to corner across the diagonal.
                    let h = (c - g / core::f64::consts::SQRT_2) / 2.0;
                    out.push(shape(&[
                        (x - h, y - h),
                        (x + h, y - h),
                        (x + h, y + h),
                        (x - h, y + h),
                    ]));
                }
            }
        }
    }
    out
}

/// The least and the greatest corner of a box round `shapes`.
fn bounds(shapes: &[Shape]) -> (Point, Point) {
    let (mut lo, mut hi) = (
        Point::new(i32::MAX, i32::MAX),
        Point::new(i32::MIN, i32::MIN),
    );
    for p in shapes.iter().flatten().flatten() {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo, hi)
}

/// The window of radius `r` parted by strings along `lines`, `wide` across.
fn parted(r: f64, lines: &[Vec<P>], wide: i32) -> Result<Vec<Shape>, OpError> {
    let all: Vec<Shape> = lines.iter().map(|l| band(l, f64::from(wide))).collect();
    let strings = boolean(&all, &[], Bool::Union)?;
    boolean(&[crate::tidy::circle(r)], &strings, Bool::Difference)
}

/// One of eight, by a draw in [0, 1).
fn one_of_eight(draw: f64) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an index from a uniform in [0, 1)"
    )]
    let k = (draw * 8.0) as usize;
    k
}

/// A pattern's holes in `room`, turned `turn`.
fn filled(
    pattern: Pattern,
    room: &[Shape],
    (r, cell, g): (f64, f64, f64),
    turn: f64,
) -> Result<Vec<Shape>, OpError> {
    let mut cut = holes_of(pattern, r, cell, g, turn);
    let (lo, hi) = bounds(room);
    cut.retain(|s| {
        let (a, b) = bounds(std::slice::from_ref(s));
        a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y
    });
    boolean(&cut, room, Bool::Intersect)
}

/// The holes the piece cuts in its window.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    // Walls between a region's holes: a quarter of a cell, but never under
    // the wall rule with a margin (so the clean-up keeps them).
    let wall = f64::from(spec.wall);
    // A cell holds a wall and a hole at least two gaps across.
    let cell = f64::from(spec.cell).max(1.3 * wall + 2.0 * f64::from(min_gap));
    let g = (1.3 * wall).max(0.25 * cell);
    let glass = match spec.place {
        Some(place) => shared(spec, place, (r, cell, g), tol)?,
        None => alone(spec, (r, cell, g), tol)?,
    };
    let stone = boolean(&[crate::tidy::circle(r)], &glass, Bool::Difference)?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

/// The holes of a layer with regions of its own, each filled.
fn alone(spec: &Spec, size: (f64, f64, f64), tol: i32) -> Result<Vec<Shape>, OpError> {
    let bar = spec.bar.max(spec.wall);
    let mut rng = Rng(spec.seed ^ 0x7A6E_0F11_5EED_0000);
    // Strings: their ends spread round the rim, each bent its own way.
    let n = spec.strings.clamp(1, 9);
    let mut strings = Vec::new();
    for k in 0..n {
        let base = core::f64::consts::PI * f64::from(k) / f64::from(n);
        let a = base + 0.5 * (rng.next() - 0.5);
        let b = a + core::f64::consts::PI * (0.55 + 0.4 * rng.next());
        let bend = 0.12 * (2.0 * rng.next() - 1.0);
        // Past the rim at both ends, so a string meets it cleanly.
        strings.push(string(size.0 + f64::from(bar), a, b, bend));
    }
    let regions = parted(size.0, &strings, bar)?;
    let first = one_of_eight(rng.next());
    let mut glass = Vec::new();
    for (k, region) in regions.iter().enumerate() {
        let inner = offset(std::slice::from_ref(region), -bar / 2, tol)?;
        if inner.is_empty() {
            continue;
        }
        let pattern = Pattern::ALL[(first + k) % Pattern::ALL.len()];
        let turn = core::f64::consts::PI * rng.next();
        glass.extend(filled(pattern, &inner, size, turn)?);
    }
    Ok(glass)
}

/// The holes of a layer that shares its regions.
fn shared(
    spec: &Spec,
    place: Place,
    size: (f64, f64, f64),
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let of = place.of.max(1);
    let behind = place.behind.min(of - 1);
    let key = (spec.diameter, spec.rim, spec.strings, spec.seed, of);
    let plan = PLANS.get(key, || {
        Plan::of(size.0, spec.strings, of, spec.seed).map(Arc::new)
    })?;
    let half = f64::from(spec.bar.max(spec.wall) - APART) / 2.0;
    let mut glass = Vec::new();
    for (k, (region, begin)) in plan.regions.iter().enumerate() {
        // Behind a pattern it's plain wood, or for light to come through it,
        // as open as the strings leave it.
        if behind > *begin && !place.lit {
            continue;
        }
        let steps = if behind > *begin { 0 } else { behind };
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let inset = (half + step(of) * f64::from(steps)).round() as i32;
        let room = offset(std::slice::from_ref(region), -inset, tol)?;
        if behind != *begin {
            glass.extend(room);
        } else if !room.is_empty() {
            let pattern = Pattern::ALL[(plan.first + k) % Pattern::ALL.len()];
            let mut own = Rng(spec.seed ^ (k as u64 + 1));
            let turn = core::f64::consts::PI * own.next();
            glass.extend(filled(pattern, &room, size, turn)?);
        }
    }
    Ok(glass)
}

/// How a stack's window is parted, the same for every layer of it.
struct Plan {
    /// Each region, and the layer, counted from the front, that its pattern
    /// is on. (One after the last: it's open all the way down.)
    regions: Vec<(Shape, u32)>,
    /// The first region's pattern.
    first: usize,
}

/// What a plan is made from: the piece's size, its rim, the strings, the
/// seed and how many layers there are.
type Of = (i32, i32, u32, u64, u32);

/// The plans asked for last: every layer of a piece needs the same.
static PLANS: Recent<Of, Result<Arc<Plan>, OpError>> = Recent::new(8);

impl Plan {
    /// The best of a few ways to lay `strings` across a window of radius
    /// `r`: the one whose regions are the most alike in size, and hold a
    /// pattern for each of `of` layers.
    fn of(r: f64, strings: u32, of: u32, seed: u64) -> Result<Self, OpError> {
        let mut rng = Rng(seed ^ 0x7A6E_0F11_5EED_0000);
        let whole = core::f64::consts::PI * r * r;
        let mut best: Option<(f64, Vec<Part>, Vec<Shape>)> = None;
        for _ in 0..TRIES {
            let regions = parted(r, &evenly(r, strings, &mut rng), APART)?;
            let mut parts = Vec::with_capacity(regions.len());
            for region in &regions {
                parts.push(Part {
                    shows: shows(region, of)?,
                    beside: Vec::new(),
                });
            }
            // What the last layer would have of each.
            let last = |p: &Part| p.shows.last().map_or(0.0, |s| s.iter().rev().take(2).sum());
            let held = parts.iter().filter(|p| last(p) > 0.0).count();
            let few = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
            let short = (f64::from(of) + 1.0 - few(held)).max(0.0);
            let uneven: f64 = parts.iter().map(|p| last(p) / whole).map(|s| s * s).sum();
            let worse = uneven + 0.02 * few(parts.len() - held) + 0.2 * short;
            if best.as_ref().is_none_or(|(b, ..)| worse < *b) {
                best = Some((worse, parts, regions));
            }
        }
        let (_, mut parts, regions) = best.unwrap_or_default();
        for (k, part) in parts.iter_mut().enumerate() {
            part.beside = beside(&regions, k);
        }
        let dealt = deal(&parts, seed);
        let on = dealt.into_iter().map(|l| {
            let l = l.and_then(|l| u32::try_from(l).ok());
            l.unwrap_or(of)
        });
        Ok(Self {
            regions: regions.into_iter().zip(on).collect(),
            first: one_of_eight(rng.next()),
        })
    }
}

/// How much each of `of` layers and what's behind them show of `region`, by
/// the layer its pattern is on, µm²: a step of each layer in front, and what
/// the pattern leaves of its own, the rest showing through. Nothing where
/// it's too small for a pattern.
fn shows(region: &Shape, of: u32) -> Result<Vec<Vec<f64>>, OpError> {
    let mut open = Vec::new();
    for behind in 0..of {
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let inset = (1_250.0 + step(of) * f64::from(behind)).round() as i32;
        let room = offset(std::slice::from_ref(region), -inset, 50)?;
        open.push(total_area2(&room) / 2);
    }
    #[expect(clippy::cast_precision_loss, reason = "µm² of a piece")]
    let area = |k: usize| open.get(k).copied().unwrap_or(0) as f64;
    let on = |own: usize| -> Vec<f64> {
        if open.get(own).is_none_or(|a| *a < LEAST) {
            return Vec::new();
        }
        let shown = |layer: usize| {
            let in_front = layer.checked_sub(1).map_or(area(layer), area);
            match layer.cmp(&own) {
                Ordering::Less => in_front - area(layer),
                Ordering::Equal => in_front - HOLES * area(layer),
                Ordering::Greater if layer == own + 1 => HOLES * area(own),
                Ordering::Greater => 0.0,
            }
        };
        (0..=open.len()).map(shown).collect()
    };
    Ok((0..open.len()).map(on).collect())
}

/// How much of a region its pattern opens, about.
const HOLES: f64 = 0.4;

/// How far a layer's edge comes in from the one in front of it, among `of`
/// layers, µm.
fn step(of: u32) -> f64 {
    (6_000.0 / f64::from(of.max(2) - 1)).min(1_200.0)
}

/// How many ways to lay the strings are tried.
const TRIES: u32 = 12;

/// `n` strings across the window that go every which way, at every distance
/// from its middle: their lines.
fn evenly(r: f64, n: u32, rng: &mut Rng) -> Vec<Vec<P>> {
    let n = n.clamp(1, 9);
    let mut places: Vec<u32> = (0..n).collect();
    let turn = core::f64::consts::PI * rng.next();
    let out = r + 2.0 * f64::from(APART);
    (0..n)
        .map(|k| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "an index from a uniform in [0, 1)"
            )]
            let at = (rng.next() * f64::from(n - k)) as usize;
            let place = places.swap_remove(at.min(places.len() - 1));
            let way = turn
                + core::f64::consts::PI * (f64::from(k) + 0.7 * (rng.next() - 0.5)) / f64::from(n);
            // From the middle, one way or the other.
            let off = 0.6 * r * ((2.0 * f64::from(place) + 2.0 * rng.next()) / f64::from(n) - 1.0);
            let half = libm::acos((off / out).clamp(-1.0, 1.0));
            let bend = 0.05 + 0.1 * rng.next();
            let bend = if rng.next() < 0.5 { -bend } else { bend };
            string(out, way - half, way + half, bend)
        })
        .collect()
}

/// The regions that have a stretch of string in common with region `k`.
fn beside(regions: &[Shape], k: usize) -> Vec<usize> {
    let Some(ring) = regions[k].first() else {
        return Vec::new();
    };
    let mut met = vec![0_u32; regions.len()];
    let reach = 1.5 * f64::from(APART);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        let long = libm::hypot(dx, dy).max(1.0);
        // Every 2 mm, just across the string: outside is to the right of a
        // ring that runs counter-clockwise.
        let mut at = 1_000.0;
        while at < long {
            let p = (
                f64::from(a.x) + (dx * at + dy * reach) / long,
                f64::from(a.y) + (dy * at - dx * reach) / long,
            );
            for (j, other) in regions.iter().enumerate() {
                if j != k && crate::flow::inside(p, std::slice::from_ref(other)) {
                    met[j] += 1;
                }
            }
            at += 2_000.0;
        }
    }
    (0..regions.len()).filter(|&j| met[j] >= 3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;

    #[test]
    fn every_pattern_cuts_and_the_wood_is_one_piece() {
        for p in Pattern::ALL {
            let holes = holes_of(p, 50_000.0, 10_000.0, 3_250.0, 0.3);
            assert!(holes.len() > 10);
            // Half a wall wider all round, they still don't touch.
            let grown = offset(&holes, 1_600, 10).unwrap_or_else(|e| unreachable!("{e}"));
            assert_eq!(grown.len(), holes.len(), "{p:?}");
        }
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            strings: 4,
            cell: 9_000,
            seed: 5,
            bar: 3_500,
            wall: 2_500,
            place: None,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(h.len() > 40, "{} holes", h.len());
        let wood = boolean(&[circle(100_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
        // The same seed draws the same piece.
        assert_eq!(
            h,
            holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"))
        );
    }

    #[test]
    fn layers_that_share_their_strings_show_one_as_well_as_the_next() {
        // What each layer of `of` leaves open, the front one first.
        let stack = |of: u32, lit: bool| -> Vec<Vec<Shape>> {
            (0..of)
                .map(|behind| {
                    let spec = Spec {
                        diameter: 260_000,
                        rim: 18_000,
                        strings: 4 + of / 3,
                        cell: 9_000,
                        seed: 41,
                        bar: 3_500,
                        wall: 2_500,
                        place: Some(Place { behind, of, lit }),
                    };
                    holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"))
                })
                .collect()
        };
        let both = |a: &[Shape], b: &[Shape], how| {
            boolean(a, b, how).unwrap_or_else(|e| unreachable!("{e}"))
        };
        let all = total_area2(&[circle(112_000.0)]);
        for of in [2, 4, 6] {
            let through = [false, true].map(|lit| {
                let layers = stack(of, lit);
                let mut open = vec![circle(112_000.0)];
                for (k, mine) in layers.iter().enumerate() {
                    let left = both(&open, mine, Bool::Intersect);
                    let shows = total_area2(&open) - total_area2(&left);
                    assert!(20 * shows > all, "layer {k} of {of} shows {shows}, {lit}");
                    // Nothing's cut that the layer in front hides, but to
                    // let the light through.
                    if k > 0 && !lit {
                        let hidden = both(mine, &layers[k - 1], Bool::Difference);
                        assert_eq!(total_area2(&hidden), 0, "layer {k} of {of}, {lit}");
                    }
                    open = left;
                }
                total_area2(&open)
            });
            // Lit from behind, the light comes through every pattern, not
            // the deepest ones alone.
            assert!(2 * through[1] > 3 * through[0], "{of}: {through:?}");
        }
    }
}
