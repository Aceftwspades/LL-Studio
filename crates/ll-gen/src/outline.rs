//! Shaped outlines (PLAN §4: the superformula and superellipse, merged into
//! the outline library rather than made a family): polygons for a
//! silhouette outline, inside which any pattern is clipped to a solid
//! frame.
//!
//! - **Superformula** (Gielis): r(θ) = (|cos(mθ/4)|^n₂ + |sin(mθ/4)|^n₃)^(−1/n₁).
//!   m must be whole: a fractional m doesn't close in one turn, and drawn
//!   on until it does, the curve crosses itself. With whole m and positive
//!   exponents r is finite and positive at every angle, so the shape is
//!   star-shaped about its centre and its polygon never crosses itself.
//! - **Superellipse** (Lamé): |x/a|^e + |y/b|^e = 1: e = 2 is an ellipse, 4
//!   a squircle, larger e squarer.
//!
//! Both are sampled every quarter degree (or finer along the curve),
//! centred on their bounding box and scaled to size. Lengths are µm.

use crate::lace::round;

/// Why a shaped outline can't be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OutlineError {
    /// A parameter is out of range.
    #[error("{0}")]
    Bad(String),
}

/// Samples round the curve.
const STEPS: u32 = 1_440;

/// `pts` (any scale) centred on their bounding box and scaled so the
/// bounding box is `w` × `h` µm, as rounded vertices without repeats.
fn fit(pts: &[(f64, f64)], w: f64, h: f64) -> Vec<(i32, i32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (sx, sy) = (w / (x1 - x0), h / (y1 - y0));
    let mut out: Vec<(i32, i32)> = pts
        .iter()
        .map(|p| (round((p.0 - cx) * sx), round((p.1 - cy) * sy)))
        .collect();
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// The superformula with whole `m` (1–24) and exponents `n1`, `n2`, `n3`
/// (each 0.1–50), its longer side `size` µm, the first lobe pointing up.
pub fn superformula(
    m: u32,
    n1: f64,
    n2: f64,
    n3: f64,
    size: i32,
) -> Result<Vec<(i32, i32)>, OutlineError> {
    if !(1..=24).contains(&m) {
        return Err(OutlineError::Bad(
            "--m must be a whole number from 1 to 24 (a fractional m crosses itself)".to_owned(),
        ));
    }
    for (name, n) in [("n1", n1), ("n2", n2), ("n3", n3)] {
        if !(0.1..=50.0).contains(&n) {
            return Err(OutlineError::Bad(format!("--{name} must be 0.1–50")));
        }
    }
    let mf = f64::from(m);
    let pts: Vec<(f64, f64)> = (0..STEPS)
        .map(|i| {
            // Starting at the top (y down), so the first lobe points up.
            let t = core::f64::consts::TAU * f64::from(i) / f64::from(STEPS)
                - core::f64::consts::FRAC_PI_2;
            let u = mf * (t + core::f64::consts::FRAC_PI_2) / 4.0;
            let r = libm::pow(
                libm::pow(libm::fabs(libm::cos(u)), n2) + libm::pow(libm::fabs(libm::sin(u)), n3),
                -1.0 / n1,
            );
            (r * libm::cos(t), r * libm::sin(t))
        })
        .collect();
    // A square bounding box would distort the shape: keep its proportions,
    // the longer side `size`.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &pts {
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let k = f64::from(size) / bw.max(bh);
    Ok(fit(&pts, bw * k, bh * k))
}

/// A superellipse of exponent `e` (2–12) filling `w` × `h` µm.
pub fn superellipse(w: i32, h: i32, e: f64) -> Result<Vec<(i32, i32)>, OutlineError> {
    if !(2.0..=12.0).contains(&e) {
        return Err(OutlineError::Bad(
            "--exponent must be 2–12 (2 is an ellipse, 4 a squircle)".to_owned(),
        ));
    }
    let pts: Vec<(f64, f64)> = (0..STEPS)
        .map(|i| {
            let t = core::f64::consts::TAU * f64::from(i) / f64::from(STEPS);
            let (c, s) = (libm::cos(t), libm::sin(t));
            // x = sgn(c)·|c|^(2/e), y = sgn(s)·|s|^(2/e).
            (
                libm::copysign(libm::pow(libm::fabs(c), 2.0 / e), c),
                libm::copysign(libm::pow(libm::fabs(s), 2.0 / e), s),
            )
        })
        .collect();
    Ok(fit(&pts, f64::from(w), f64::from(h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area2(p: &[(i32, i32)]) -> i64 {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1))
            .sum()
    }

    /// No two non-adjacent edges cross.
    fn simple(p: &[(i32, i32)]) -> bool {
        let n = p.len();
        let cross = |o: (i32, i32), a: (i32, i32), b: (i32, i32)| {
            (i64::from(a.0) - i64::from(o.0)) * (i64::from(b.1) - i64::from(o.1))
                - (i64::from(a.1) - i64::from(o.1)) * (i64::from(b.0) - i64::from(o.0))
        };
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (c, d) = (p[j], p[(j + 1) % n]);
                let (d1, d2) = (cross(a, b, c), cross(a, b, d));
                let (d3, d4) = (cross(c, d, a), cross(c, d, b));
                if d1.signum() * d2.signum() < 0 && d3.signum() * d4.signum() < 0 {
                    return false;
                }
            }
        }
        true
    }

    fn bbox(p: &[(i32, i32)]) -> (i32, i32, i32, i32) {
        p.iter()
            .fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, q| {
                (b.0.min(q.0), b.1.min(q.1), b.2.max(q.0), b.3.max(q.1))
            })
    }

    #[test]
    fn superformula_shapes_are_simple_centred_and_sized() {
        for (m, n1, n2, n3) in [
            (6, 1.0, 1.0, 1.0),
            (5, 0.3, 0.3, 0.3),
            (8, 2.0, 7.0, 7.0),
            (4, 12.0, 15.0, 15.0),
            (3, 4.5, 10.0, 10.0),
        ] {
            let p = superformula(m, n1, n2, n3, 200_000).unwrap();
            assert!(simple(&p), "m {m} crosses itself");
            assert!(area2(&p).abs() > 0);
            let (x0, y0, x1, y1) = bbox(&p);
            assert!(
                (x0 + x1).abs() <= 2 && (y0 + y1).abs() <= 2,
                "m {m}: off centre"
            );
            assert!(
                ((x1 - x0).max(y1 - y0) - 200_000).abs() <= 2,
                "m {m}: {}×{}",
                x1 - x0,
                y1 - y0
            );
        }
    }

    #[test]
    fn whole_lobes_and_symmetry() {
        // m = 6, n1 = n2 = n3 = 1: six lobes, so the shape maps onto itself
        // turned a sixth of a turn (to sampling and rounding).
        let p = superformula(6, 1.0, 1.0, 1.0, 200_000).unwrap();
        let r = |q: &(i32, i32)| libm::hypot(f64::from(q.0), f64::from(q.1));
        let n = p.len();
        for k in (0..n).step_by(37) {
            let q = p[(k + n / 6) % n];
            assert!(
                (r(&p[k]) - r(&q)).abs() < 300.0,
                "{} vs {}",
                r(&p[k]),
                r(&q)
            );
        }
        assert!(superformula(0, 1.0, 1.0, 1.0, 1).is_err());
        assert!(superformula(5, 0.0, 1.0, 1.0, 1).is_err());
    }

    #[test]
    fn superellipse_fills_its_box_and_squares_up() {
        let p = superellipse(180_000, 240_000, 4.0).unwrap();
        assert!(simple(&p));
        assert_eq!(bbox(&p), (-90_000, -120_000, 90_000, 120_000));
        // A squircle's corner reaches 2^(−1/4) = 0.841 of the way out on the
        // diagonal; an ellipse's only 0.707.
        let corner = |e: f64| {
            let q = superellipse(200_000, 200_000, e).unwrap();
            q.iter()
                .map(|c| f64::from(c.0.min(c.1)))
                .fold(0.0, f64::max)
                / 100_000.0
        };
        assert!((corner(4.0) - 0.841).abs() < 0.01, "{}", corner(4.0));
        assert!((corner(2.0) - 0.707).abs() < 0.01, "{}", corner(2.0));
        assert!(superellipse(1, 1, 1.5).is_err());
    }
}
