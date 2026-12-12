//! **Kolam** (PLAN M8's Celtic/kolam/knots): a single line woven round a
//! grid of dots, as drawn at thresholds in South India, cut as lace (the
//! line is wood, the rest open).
//!
//! - **Mirror curves** (Gerdes's Lunda designs): dots sit at the centres
//!   of an n × n grid of unit squares. The line runs diagonally from the
//!   midpoint of one square's side to the next, round the dots. Each side
//!   inside the grid either lets it straight through (where it crosses
//!   itself) or holds a two-sided mirror that turns it back; the grid's
//!   border is all mirror, so the line stays in the grid and closes.
//! - **One line:** mirrors are placed by a seeded draw with the grid's
//!   four-fold turn (a mirror and its three turned copies come together),
//!   and the draw is repeated (up to 400 tries) until the line is a single
//!   closed loop, as a traditional kolam is; failing that, the draw with
//!   the fewest loops is kept.
//! - **Drawing:** the line's corners are rounded by corner-cutting
//!   (Chaikin, four rounds), so it sweeps round the dots, and it is a band
//!   of wood a strand wide. The grid is turned 45° (a diamond, as kolams
//!   are often laid out) and fills the window.
//! - **Ties:** a line inside the window doesn't reach the rim, so four
//!   ties run out to it from the line's outermost points toward the
//!   grid's corners, and the shared clean-up ([`crate::tidy`]) does the
//!   rest.

use crate::family::Grain;
use ll_core::ops::{OpError, Shape};
use std::collections::BTreeSet;

/// A kolam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// Dots along a side, 2–15.
    pub dots: u32,
    /// Share of the inner sides that hold mirrors, ‰ (more: more loops
    /// round single dots; fewer: more crossings).
    pub mirrors: i32,
    /// The strand's width, µm.
    pub strand: i32,
    /// Turn of the whole kolam, millidegrees.
    pub turn: i32,
    /// The mirrors' draw: the same seed weaves the same kolam.
    pub seed: u64,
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

/// A side of a grid square, by its midpoint in half-units: (2x + 1, 2y)
/// for a horizontal side, (2x, 2y + 1) for a vertical one.
type Side = (i32, i32);

/// The mirrors: the inner sides that hold one (the border always does).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Mirrors(BTreeSet<Side>);

impl Mirrors {
    fn at(&self, s: Side, n: i32) -> bool {
        let (a, b) = s;
        // The border: x = 0 or n on a vertical side, y = 0 or n on a
        // horizontal one.
        let border = if a % 2 == 0 {
            a == 0 || a == 2 * n
        } else {
            b == 0 || b == 2 * n
        };
        border || self.0.contains(&s)
    }
}

/// A seeded draw of mirrors with the four-fold turn.
fn draw(n: i32, share: f64, rng: &mut Rng) -> Mirrors {
    let (mut m, mut decided) = (BTreeSet::new(), BTreeSet::new());
    // Turning a midpoint (a, b) (half-units) a quarter about the grid's
    // centre (n, n): (2n − b, a).
    let turn = |(a, b): Side| (2 * n - b, a);
    for a in 1..2 * n {
        for b in 1..2 * n {
            // A side's midpoint has exactly one odd coordinate; each orbit
            // of four is drawn once.
            if (a + b) % 2 == 0 || decided.contains(&(a, b)) {
                continue;
            }
            let orbit = [
                (a, b),
                turn((a, b)),
                turn(turn((a, b))),
                turn(turn(turn((a, b)))),
            ];
            decided.extend(orbit);
            if rng.next() < share {
                m.extend(orbit);
            }
        }
    }
    Mirrors(m)
}

/// Every closed line through the grid, each as its midpoints in order
/// (half-units).
fn trace(n: i32, mirrors: &Mirrors) -> Vec<Vec<Side>> {
    // A step goes from one midpoint to the next diagonally: a state is a
    // midpoint and a direction (±1, ±1). Each diagonal segment (between
    // two midpoints) is drawn once.
    let mut used: BTreeSet<(Side, Side)> = BTreeSet::new();
    let seg = |p: Side, q: Side| if p <= q { (p, q) } else { (q, p) };
    let mut loops = Vec::new();
    for a in 0..=2 * n {
        for b in 0..=2 * n {
            if (a + b) % 2 == 0 {
                continue;
            }
            for d in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let start = ((a, b), d);
                let next = ((a + d.0, b + d.1), d);
                if !(0..=2 * n).contains(&next.0.0) || !(0..=2 * n).contains(&next.0.1) {
                    continue;
                }
                if used.contains(&seg(start.0, next.0)) {
                    continue;
                }
                let mut line = Vec::new();
                let (mut p, mut dir) = start;
                loop {
                    let q = (p.0 + dir.0, p.1 + dir.1);
                    if !used.insert(seg(p, q)) {
                        break;
                    }
                    line.push(p);
                    // At q: a mirror turns the line back across its side.
                    if mirrors.at(q, n) {
                        if q.0 % 2 == 0 {
                            dir.0 = -dir.0;
                        } else {
                            dir.1 = -dir.1;
                        }
                    }
                    p = q;
                    if (p, dir) == start {
                        break;
                    }
                }
                if line.len() > 2 {
                    loops.push(line);
                }
            }
        }
    }
    loops
}

/// Chaikin's corner cutting, `rounds` times, on a closed line.
fn chaikin(line: &[P], rounds: u32) -> Vec<P> {
    let mut l = line.to_vec();
    for _ in 0..rounds {
        let n = l.len();
        let mut out = Vec::with_capacity(2 * n);
        for k in 0..n {
            let (a, b) = (l[k], l[(k + 1) % n]);
            out.push((0.75 * a.0 + 0.25 * b.0, 0.75 * a.1 + 0.25 * b.1));
            out.push((0.25 * a.0 + 0.75 * b.0, 0.25 * a.1 + 0.75 * b.1));
        }
        l = out;
    }
    l
}

/// The kolam's lines: its mirrors drawn until the line is one loop (or
/// the fewest loops found), each line smoothed, in grid units (0–n).
fn lines(spec: &Spec) -> Vec<Vec<P>> {
    let n = i32::try_from(spec.dots.clamp(2, 15)).unwrap_or(5);
    let share = f64::from(spec.mirrors.clamp(0, 900)) / 1_000.0;
    let mut rng = Rng(spec.seed ^ 0x6B01_A0D0_75EE_D000);
    let mut best: Option<Vec<Vec<Side>>> = None;
    for _ in 0..400 {
        let loops = trace(n, &draw(n, share, &mut rng));
        let better = best.as_ref().is_none_or(|b| loops.len() < b.len());
        if better {
            let one = loops.len() == 1;
            best = Some(loops);
            if one {
                break;
            }
        }
    }
    best.unwrap_or_default()
        .iter()
        .map(|l| {
            let pts: Vec<P> = l
                .iter()
                .map(|&(a, b)| (f64::from(a) / 2.0, f64::from(b) / 2.0))
                .collect();
            chaikin(&pts, 4)
        })
        .collect()
}

/// The holes the kolam cuts in its window.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let n = f64::from(spec.dots.clamp(2, 15));
    // The grid as a diamond filling the window: its half-diagonal (n/√2
    // units from the centre to a corner, turned 45°) reaching 0.94 r.
    let unit = 0.94 * r / (n / core::f64::consts::SQRT_2);
    let turn = (f64::from(spec.turn) / 1_000.0).to_radians() + core::f64::consts::FRAC_PI_4;
    let (ct, st) = (libm::cos(turn), libm::sin(turn));
    let place = |p: P| {
        let (x, y) = ((p.0 - n / 2.0) * unit, (p.1 - n / 2.0) * unit);
        (x * ct - y * st, x * st + y * ct)
    };
    let strand = f64::from(spec.strand.max(spec.wall));
    let mut wood = Vec::new();
    let mut far: Vec<(f64, P)> = vec![(f64::MIN, (0.0, 0.0)); 4];
    for line in lines(spec) {
        let pts: Vec<P> = line.iter().map(|&p| place(p)).collect();
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            wood.extend(crate::tidy::stroke(a, b, strand));
            for (j, f) in far.iter_mut().enumerate() {
                let t =
                    // Toward the grid's corners: 45° off its sides.
                    core::f64::consts::FRAC_PI_2 * f64::from(u32::try_from(j).unwrap_or(0))
                        + turn
                        + core::f64::consts::FRAC_PI_4;
                let along = a.0 * libm::cos(t) + a.1 * libm::sin(t);
                if along > f.0 {
                    *f = (along, a);
                }
            }
        }
    }
    // Ties out to the rim, past it so they meet it cleanly.
    for (_, p) in far.into_iter().filter(|(d, _)| *d > f64::MIN) {
        let l = libm::hypot(p.0, p.1).max(1.0);
        let out = ((r + strand) * p.0 / l, (r + strand) * p.1 / l);
        wood.extend(crate::tidy::stroke(p, out, strand));
    }
    crate::tidy::holes(r, &wood, spec.wall, min_gap, grain, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;
    use ll_core::ops::{Bool, boolean};

    #[test]
    fn the_mirrors_weave_one_closed_line_where_they_can() {
        // No inner mirrors: the plain mirror curve of a square grid; all
        // mirrors: a loop round every dot.
        let n = 4;
        let none = trace(n, &Mirrors::default());
        let segs: usize = none.iter().map(Vec::len).sum();
        // Every diagonal step is drawn once: 4 per square.
        assert_eq!(segs, 4 * 16);
        let all = Mirrors(
            (1..2 * n)
                .flat_map(|a| (1..2 * n).map(move |b| (a, b)))
                .filter(|(a, b)| (a + b) % 2 == 1)
                .collect(),
        );
        assert_eq!(trace(n, &all).len(), 16, "a loop round each dot");
        // A drawn kolam: one line, for a range of sizes.
        for dots in [3, 5, 7] {
            let spec = Spec {
                diameter: 200_000,
                rim: 18_000,
                dots,
                mirrors: 300,
                strand: 2_800,
                turn: 0,
                seed: 7,
                wall: 2_500,
            };
            assert_eq!(lines(&spec).len(), 1, "{dots} dots");
        }
    }

    #[test]
    fn a_kolam_is_one_piece_of_wood_with_the_rim() {
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            dots: 5,
            mirrors: 300,
            strand: 2_800,
            turn: 0,
            seed: 3,
            wall: 2_500,
        };
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(h.len() > 10, "{} holes", h.len());
        let wood = boolean(&[circle(100_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
