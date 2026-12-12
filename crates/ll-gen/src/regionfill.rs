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
//! - **Cut clean:** the shared clean-up ([`crate::tidy`]) fills narrow
//!   gaps, cuts back thin wood (crescent tips, pattern slivers at a
//!   region's edge) and keeps the wood joined to the rim.

use crate::family::Grain;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};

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
    /// Squares turned 45°.
    Diamonds,
    /// Rows of crescents, like fish scales.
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
}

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
    let pi = core::f64::consts::PI;
    (0..=48)
        .map(|s| {
            let t = f64::from(s) / 48.0;
            let w = bend * libm::sin(2.0 * pi * t);
            (p.0 + dx * t - dy * w, p.1 + dy * t + dx * w)
        })
        .collect()
}

/// A band `w` wide along a polyline (round joins and ends).
fn band(line: &[P], w: f64) -> Vec<Shape> {
    line.windows(2)
        .flat_map(|s| crate::tidy::stroke(s[0], s[1], w))
        .collect()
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
                    out.push(poly(at((x, y)), (c - g) / 2.0, 20, 0.0));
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
            for i in -n..=n {
                let x0 = f64::from(i) * c;
                let side = |dx: f64| -> Vec<P> {
                    (0..=64)
                        .map(|s| {
                            let y = -r - c + (2.0 * r + 2.0 * c) * f64::from(s) / 64.0;
                            (x0 + dx + 0.15 * c * libm::sin(2.0 * pi * y / (3.0 * c)), y)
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
            for j in -n..=n {
                for i in -n..=n {
                    let (x, y) = (f64::from(i) * c, f64::from(j) * c);
                    // Corners on the axes, tip to tip a cell apart.
                    out.push(poly(at((x, y)), (c - g) / 2.0, 4, turn));
                }
            }
        }
        Pattern::Scales => {
            // A crescent: a disc less the disc a little above it, rows half
            // a cell apart, staggered.
            let rr = 0.55 * c;
            for j in -2 * n..=2 * n {
                let off = if j % 2 == 0 { 0.0 } else { c / 2.0 };
                for i in -n - 1..=n + 1 {
                    let x = f64::from(i) * c + off;
                    let y = f64::from(j) * c / 2.0;
                    let lower: Vec<P> = (0..=16)
                        .map(|k| {
                            let t = pi * f64::from(k) / 16.0;
                            (x + rr * libm::cos(t), y + rr * libm::sin(t))
                        })
                        .collect();
                    let upper: Vec<P> = (0..=16)
                        .rev()
                        .map(|k| {
                            let t = pi * f64::from(k) / 16.0;
                            (x + rr * libm::cos(t), y + 0.45 * rr * libm::sin(t))
                        })
                        .collect();
                    let mut pts = lower;
                    pts.extend(upper.into_iter().skip(1));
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

/// The holes the piece cuts in its window.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let bar = spec.bar.max(spec.wall);
    // Walls between a region's holes: a quarter of a cell, but never under
    // the wall rule with a margin (so the clean-up keeps them).
    let wall = f64::from(spec.wall);
    // A cell holds a wall and a hole at least two gaps across.
    let cell = f64::from(spec.cell).max(1.3 * wall + 2.0 * f64::from(min_gap));
    let g = (1.3 * wall).max(0.25 * cell);
    let mut rng = Rng(spec.seed ^ 0x7A6E_0F11_5EED_0000);
    let window: Vec<Shape> = vec![crate::tidy::circle(r)];
    // Strings: their ends spread round the rim, each bent its own way.
    let n = spec.strings.clamp(1, 9);
    let mut strings = Vec::new();
    for k in 0..n {
        let base = core::f64::consts::PI * f64::from(k) / f64::from(n);
        let a = base + 0.5 * (rng.next() - 0.5);
        let b = a + core::f64::consts::PI * (0.55 + 0.4 * rng.next());
        let bend = 0.12 * (2.0 * rng.next() - 1.0);
        // Past the rim at both ends, so a string meets it cleanly.
        strings.extend(band(
            &string(r + f64::from(bar), a, b, bend),
            f64::from(bar),
        ));
    }
    let strings = boolean(&strings, &[], Bool::Union)?;
    let regions = boolean(&window, &strings, Bool::Difference)?;
    let start = rng.next();
    let mut glass = Vec::new();
    for (k, region) in regions.iter().enumerate() {
        let inner = offset(std::slice::from_ref(region), -bar / 2, tol)?;
        if inner.is_empty() {
            continue;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an index from a uniform in [0, 1)"
        )]
        let first = (start * 8.0) as usize;
        let pattern = Pattern::ALL[(first + k) % Pattern::ALL.len()];
        let turn = core::f64::consts::PI * rng.next();
        let cut = holes_of(pattern, r, cell, g, turn);
        glass.extend(boolean(&cut, &inner, Bool::Intersect)?);
    }
    let stone = boolean(&window, &glass, Bool::Difference)?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;

    #[test]
    fn every_pattern_cuts_and_the_wood_is_one_piece() {
        for p in Pattern::ALL {
            assert!(holes_of(p, 50_000.0, 8_000.0, 3_000.0, 0.3).len() > 10);
        }
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            strings: 4,
            cell: 9_000,
            seed: 5,
            bar: 3_500,
            wall: 2_500,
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
}
