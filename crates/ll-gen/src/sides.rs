//! Curves drawn with straight sides: as many as each needs, whatever its
//! size. (A fixed number would cut the corners of a big curve and spend
//! points on a small one.)

/// How far a pattern's curves may be from the sides they're drawn with, µm
/// (PLAN §3.1a's ε_f).
pub(crate) const EPS: f64 = 5.0;

/// How many sides keep an arc of radius `r` µm, turning by `turn` radians,
/// within [`EPS`]: a side that turns by s passes r·(1 − cos(s/2)) from it.
pub(crate) fn of_arc(r: f64, turn: f64) -> u32 {
    let step = 2.0 * libm::acos(1.0 - EPS / r.max(EPS));
    count(turn.abs() / step)
}

/// How many equal steps of t from 0 to 1 keep a curve p(t) within [`EPS`] of
/// its sides, if its second derivative is nowhere over `bend` µm: over a step
/// s, a curve strays at most `bend`·s²/8.
pub(crate) fn of_curve(bend: f64) -> u32 {
    count((bend / 8.0 / EPS).sqrt())
}

/// How many sides keep a whole circle of radius `r` µm within [`EPS`], at
/// least eight.
pub(crate) fn of_circle(r: f64) -> u32 {
    of_arc(r, core::f64::consts::TAU).max(8)
}

fn count(n: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped"
    )]
    let n = n.ceil().clamp(1.0, 4_096.0) as u32;
    n
}

/// Points on the circle through `a`, `m` and `b`, from `a` to `b` by way of
/// `m`; `a` and `b` alone if they're in a line.
pub(crate) fn arc_through(a: (f64, f64), m: (f64, f64), b: (f64, f64)) -> Vec<(f64, f64)> {
    let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
    // In a line but for the rounding: its circle would be too large to tell
    // where the middle of it is.
    if d.abs() < 0.02 * libm::hypot(b.0 - a.0, b.1 - a.1).max(1e-4) {
        return vec![a, b];
    }
    let sq = |p: (f64, f64)| p.0 * p.0 + p.1 * p.1;
    let cx = (sq(a) * (m.1 - b.1) + sq(m) * (b.1 - a.1) + sq(b) * (a.1 - m.1)) / d;
    let cy = (sq(a) * (b.0 - m.0) + sq(m) * (a.0 - b.0) + sq(b) * (m.0 - a.0)) / d;
    let r = libm::hypot(a.0 - cx, a.1 - cy);
    let ang = |p: (f64, f64)| libm::atan2(p.1 - cy, p.0 - cx);
    let wrap = |x: f64| {
        let t = core::f64::consts::TAU;
        x - t * libm::floor(x / t)
    };
    let (t0, tm, tb) = (ang(a), ang(m), ang(b));
    // Go the way that passes through m.
    let (ccw_m, ccw_b) = (wrap(tm - t0), wrap(tb - t0));
    let sweep = if ccw_m < ccw_b {
        ccw_b
    } else {
        ccw_b - core::f64::consts::TAU
    };
    let n = of_arc(r, sweep);
    let between = (1..n).map(|i| {
        let t = t0 + sweep * f64::from(i) / f64::from(n);
        (cx + r * libm::cos(t), cy + r * libm::sin(t))
    });
    core::iter::once(a).chain(between).chain([b]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_points_in_a_line_are_a_line() {
        // As the edges are that go through the middle of a round tiling.
        for turn in 0..360 {
            let t = f64::from(turn).to_radians();
            let at = |r: f64| (r * libm::cos(t), r * libm::sin(t));
            let (a, m, b) = (at(0.0), at(31_234.5), at(74_321.0));
            assert_eq!(arc_through(a, m, b), vec![a, b], "{turn}°");
            // And one that bends by half a millimetre is an arc.
            let m = (m.0 - 500.0 * libm::sin(t), m.1 + 500.0 * libm::cos(t));
            assert!(arc_through(a, m, b).len() > 5, "{turn}°");
        }
    }

    #[test]
    fn an_arc_gets_the_sides_it_needs_and_no_more() {
        for r in [1_250.0, 15_000.0, 130_000.0] {
            for turn in [0.3, 1.5, 6.0] {
                let n = f64::from(of_arc(r, turn));
                let off = |n: f64| r * (1.0 - libm::cos(turn / n / 2.0));
                assert!(off(n) <= EPS + 1e-6, "{r} µm, {turn}: {} µm off", off(n));
                assert!(n < 1.5 || off(n - 1.0) > EPS, "{r} µm, {turn}: too many");
            }
        }
        assert_eq!((of_arc(3.0, 1.0), of_circle(3.0)), (1, 8));
    }

    #[test]
    fn a_curve_stays_within_its_sides_reach() {
        // A parabola 40 mm wide and 10 mm high: p'' is 80 mm.
        let p = |t: f64| (40_000.0 * t, 40_000.0 * t * (1.0 - t));
        let n = of_curve(80_000.0);
        for k in 0..n {
            let at = |s: f64| p((f64::from(k) + s) / f64::from(n));
            let (a, m, b) = (at(0.0), at(0.5), at(1.0));
            let off = libm::hypot(m.0 - (a.0 + b.0) / 2.0, m.1 - (a.1 + b.1) / 2.0);
            assert!(off <= EPS + 1e-6 && off > EPS / 2.0, "{off}");
        }
    }

    #[test]
    fn an_arc_goes_through_all_three_points() {
        let (a, m, b) = ((10_000.0, 0.0), (0.0, 10_000.0), (0.0, -10_000.0));
        let arc = arc_through(a, m, b);
        assert_eq!((arc[0], arc[arc.len() - 1]), (a, b));
        // The long way round: three quarters of the circle, by way of m.
        for p in &arc {
            assert!((libm::hypot(p.0, p.1) - 10_000.0).abs() < 1e-6);
            assert!(p.0 < 1e-6 || p.1 > -1e-6, "{p:?}");
        }
        let line = arc_through((0.0, 0.0), (1_000.0, 0.0), (5_000.0, 0.0));
        assert_eq!(line, [(0.0, 0.0), (5_000.0, 0.0)]);
    }
}
