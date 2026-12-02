//! `curve`: space-filling curves scored on the face (PLAN §4's fractals,
//! M3a): the Hilbert curve and the Gosper curve (the flowsnake). They're
//! scored, not cut: cut, the one long channel would turn the sheet into a
//! noodle.
//!
//! - **Hilbert:** in the largest square the pattern circle holds, order n
//!   visiting 4ⁿ cells; passes S/2ⁿ apart.
//! - **Gosper:** the L-system A → A−B−−B+A++AA+B−, B → +A−BB−−B−A++A+B
//!   with 60° turns, 7ⁿ segments filling a Gosper island, scaled into the
//!   pattern circle.
//! - The order stops where passes would come closer than `spacing` (2 mm by
//!   default: wider than the scored line's char).
//!
//! Lengths are µm; the piece is centred on (0, 0), y down.

use crate::lace::{circle, round};
use ll_core::geom::{Contour, Point, Seg};

/// Which curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The Hilbert curve.
    Hilbert,
    /// The Gosper curve (flowsnake).
    Gosper,
}

impl Kind {
    /// The kind's name.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Hilbert => "hilbert",
            Kind::Gosper => "gosper",
        }
    }

    /// Parses a kind's name.
    pub fn parse(s: &str) -> Option<Self> {
        [Kind::Hilbert, Kind::Gosper]
            .into_iter()
            .find(|k| k.name() == s.trim())
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurveSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Which curve.
    pub kind: Kind,
    /// The deepest order wanted (1–8); less where passes would crowd.
    pub order: u32,
    /// Closest passes allowed.
    pub spacing: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl CurveSpec {
    /// A 160 mm Hilbert curve, as fine as 2 mm passes allow.
    pub fn hilbert_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            kind: Kind::Hilbert,
            order: 8,
            spacing: 2_000,
            hang_hole: 4_000,
        }
    }
}

/// The Hilbert curve of order `n` in the unit square, as cell centres.
fn hilbert(n: u32) -> Vec<(f64, f64)> {
    let side = 1u64 << n;
    let cells = side * side;
    (0..cells)
        .map(|d| {
            // The classic d → (x, y) walk.
            let (mut x, mut y, mut t) = (0u64, 0u64, d);
            let mut s = 1u64;
            while s < side {
                let rx = 1 & (t / 2);
                let ry = 1 & (t ^ rx);
                if ry == 0 {
                    if rx == 1 {
                        x = s - 1 - x;
                        y = s - 1 - y;
                    }
                    core::mem::swap(&mut x, &mut y);
                }
                x += s * rx;
                y += s * ry;
                t /= 4;
                s *= 2;
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "a few hundred thousand cells at most"
            )]
            let p = (
                (x as f64 + 0.5) / side as f64,
                (y as f64 + 0.5) / side as f64,
            );
            p
        })
        .collect()
}

/// The Gosper curve of order `n`, unit steps from the origin.
fn gosper(n: u32) -> Vec<(f64, f64)> {
    let mut s = String::from("A");
    for _ in 0..n {
        let mut next = String::with_capacity(s.len() * 8);
        for ch in s.chars() {
            match ch {
                'A' => next.push_str("A-B--B+A++AA+B-"),
                'B' => next.push_str("+A-BB--B-A++A+B"),
                c => next.push(c),
            }
        }
        s = next;
    }
    let (mut p, mut a) = ((0.0, 0.0), 0.0_f64);
    let mut out = vec![p];
    for ch in s.chars() {
        match ch {
            'A' | 'B' => {
                p = (p.0 + libm::cos(a), p.1 + libm::sin(a));
                out.push(p);
            }
            '+' => a += core::f64::consts::PI / 3.0,
            '-' => a -= core::f64::consts::PI / 3.0,
            _ => {}
        }
    }
    out
}

/// The curve, µm, and the order used.
pub fn points(spec: &CurveSpec) -> (Vec<(f64, f64)>, u32) {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let gap = f64::from(spec.spacing.max(500));
    match spec.kind {
        Kind::Hilbert => {
            let side = r * core::f64::consts::SQRT_2;
            let n = (1..=spec.order.clamp(1, 8))
                .take_while(|&k| side / libm::pow(2.0, f64::from(k)) >= gap)
                .last()
                .unwrap_or(1);
            let pts = hilbert(n)
                .into_iter()
                .map(|(x, y)| ((x - 0.5) * side, (y - 0.5) * side))
                .collect();
            (pts, n)
        }
        Kind::Gosper => {
            // Each order is √7 finer; scale so the island fills the circle,
            // its centre on the piece's.
            let mut best = (Vec::new(), 1);
            for n in 1..=spec.order.clamp(1, 6) {
                let raw = gosper(n);
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for p in &raw {
                    (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
                }
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let reach = raw
                    .iter()
                    .map(|p| libm::hypot(p.0 - cx, p.1 - cy))
                    .fold(0.0, f64::max);
                let k = r / reach;
                // A unit step becomes k: its neighbours run about that far
                // apart.
                if k < gap {
                    break;
                }
                best = (
                    raw.iter()
                        .map(|p| ((p.0 - cx) * k, (p.1 - cy) * k))
                        .collect(),
                    n,
                );
            }
            best
        }
    }
}

/// What the band scores (the curve as one open line) and cuts (the hang
/// hole).
pub fn curve(spec: &CurveSpec) -> (Vec<Contour>, Vec<Contour>) {
    let (pts, _) = points(spec);
    let mut line: Vec<Point> = pts
        .iter()
        .map(|p| Point::new(round(p.0), round(p.1)))
        .collect();
    line.dedup();
    let score = if line.len() >= 2 {
        vec![Contour {
            start: line[0],
            segs: line[1..].iter().map(|&to| Seg::Line { to }).collect(),
            closed: false,
        }]
    } else {
        Vec::new()
    };
    let mut cut = Vec::new();
    if spec.hang_hole > 0 {
        cut.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    (score, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hilbert_visits_every_cell_once_with_unit_steps() {
        for n in 1..=5 {
            let p = hilbert(n);
            assert_eq!(p.len(), 1 << (2 * n));
            let cell = 1.0 / f64::from(1u32 << n);
            for w in p.windows(2) {
                let d = libm::hypot(w[1].0 - w[0].0, w[1].1 - w[0].1);
                assert!((d - cell).abs() < 1e-9, "order {n}: a step of {d}");
            }
            let mut seen: Vec<_> = p
                .iter()
                .map(|q| (round(q.0 * 1e6), round(q.1 * 1e6)))
                .collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), p.len(), "order {n} visits a cell twice");
        }
    }

    #[test]
    fn gosper_has_seven_to_the_n_steps_and_never_crosses_back() {
        for n in 1..=3 {
            let p = gosper(n);
            assert_eq!(p.len(), 7_usize.pow(n) + 1);
            let mut seen: Vec<_> = p
                .iter()
                .map(|q| (round(q.0 * 1e6), round(q.1 * 1e6)))
                .collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), p.len(), "order {n} revisits a point");
        }
    }

    #[test]
    fn the_order_stops_where_passes_crowd() {
        // 160 mm, rim 12: a 96 mm square; 2 mm passes allow order 5 (3 mm),
        // not 6 (1.5 mm).
        let (pts, n) = points(&CurveSpec::hilbert_160());
        assert_eq!(n, 5);
        assert!(pts.iter().all(|p| libm::hypot(p.0, p.1) <= 68_000.0));
        let (g, m) = points(&CurveSpec {
            kind: Kind::Gosper,
            ..CurveSpec::hilbert_160()
        });
        assert!(m >= 3, "gosper order {m}");
        assert!(g.iter().all(|p| libm::hypot(p.0, p.1) <= 68_000.0 + 1.0));
        let (score, cut) = curve(&CurveSpec::hilbert_160());
        assert_eq!((score.len(), cut.len()), (1, 1));
        assert!(!score[0].closed);
    }
}
