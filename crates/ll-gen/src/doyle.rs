//! `doyle`: a Doyle spiral packing (PLAN §4 "dot fields / circle packings",
//! M3a). Every circle touches six others, and the circles grow steadily
//! outward along two families of crossing spirals: centres at aᵐbⁿ with
//! radius r·|aᵐbⁿ|, for complex a and b.
//!
//! - **Tangency:** the circle at 1 touches those at a, b and b/a (so, by
//!   self-similarity, a⁻¹, b⁻¹ and a/b too): |a − 1| = r(1 + |a|),
//!   |b − 1| = r(1 + |b|) and |a − b| = r(|a| + |b|).
//! - **Closure:** going once round the centre returns to the same circle:
//!   p·log a + q·log b = 2πi, so p arms spiral one way and q the other.
//! - Three equations in ln|a|, arg a and r once closure fixes b; solved by
//!   Newton's method from the equilateral lattice the circles make in
//!   log-polar coordinates (where they're nearly equal discs).
//! - Each circle becomes a hole shrunk by half a wall, as in the Apollonian
//!   packing, so tangent neighbours leave exactly a wall; circles too small
//!   for a hole (toward the centre, where the spiral winds in forever) stay
//!   solid, and only circles wholly between the hub and the rim are kept.
//!
//! Lengths are µm; the piece is centred on (0, 0).

use crate::lace::{circle, round};
use ll_core::geom::Contour;

/// A complex number (re, im), the few operations the spiral needs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct C(f64, f64);

impl C {
    fn exp(self) -> Self {
        let m = libm::exp(self.0);
        C(m * libm::cos(self.1), m * libm::sin(self.1))
    }
    fn abs(self) -> f64 {
        libm::hypot(self.0, self.1)
    }
    fn sub(self, o: Self) -> Self {
        C(self.0 - o.0, self.1 - o.1)
    }
}

/// The solved spiral: ln a, ln b (as (ln|·|, arg)) and r.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spiral {
    /// ln a.
    la: (f64, f64),
    /// ln b.
    lb: (f64, f64),
    /// Radius over distance from the centre, every circle.
    pub r: f64,
}

impl Spiral {
    /// The (p, q) Doyle spiral (p, q ≥ 2), or none if Newton's method
    /// doesn't settle.
    pub fn solve(p: u32, q: u32) -> Option<Self> {
        if p < 2 || q < 2 {
            return None;
        }
        let (pf, qf) = (f64::from(p), f64::from(q));
        let lb = |la: (f64, f64)| (-pf * la.0 / qf, (core::f64::consts::TAU - pf * la.1) / qf);
        let resid = |x: [f64; 3]| -> [f64; 3] {
            let la = (x[0], x[1]);
            let (a, b) = (C(la.0, la.1).exp(), {
                let l = lb(la);
                C(l.0, l.1).exp()
            });
            let one = C(1.0, 0.0);
            [
                a.sub(one).abs() - x[2] * (1.0 + a.abs()),
                b.sub(one).abs() - x[2] * (1.0 + b.abs()),
                a.sub(b).abs() - x[2] * (a.abs() + b.abs()),
            ]
        };
        for turn in [1.0, -1.0] {
            // The log-lattice guess: u = (ln|a|, arg a), v = R(±60°)·u, with
            // p·u + q·v = (0, 2π).
            let (c, s) = (0.5, turn * libm::sqrt(3.0) / 2.0);
            let m = [[pf + qf * c, -qf * s], [qf * s, pf + qf * c]];
            let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
            if det.abs() < 1e-12 {
                continue;
            }
            let u = (
                -m[0][1] * core::f64::consts::TAU / det,
                m[0][0] * core::f64::consts::TAU / det,
            );
            let mut x = [u.0, u.1, libm::hypot(u.0, u.1) / 2.0];
            for _ in 0..100 {
                let f = resid(x);
                if f.iter().all(|v| v.abs() < 1e-13) {
                    break;
                }
                // The Jacobian by forward differences, then Cramer's rule.
                let mut j = [[0.0; 3]; 3];
                for k in 0..3 {
                    let mut y = x;
                    y[k] += 1e-8;
                    let g = resid(y);
                    for i in 0..3 {
                        j[i][k] = (g[i] - f[i]) / 1e-8;
                    }
                }
                let det3 = |m: &[[f64; 3]; 3]| {
                    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
                };
                let d = det3(&j);
                if d.abs() < 1e-18 {
                    break;
                }
                for k in 0..3 {
                    let mut mk = j;
                    for i in 0..3 {
                        mk[i][k] = -f[i];
                    }
                    x[k] += det3(&mk) / d;
                }
            }
            if resid(x).iter().all(|v| v.abs() < 1e-9) && x[2] > 0.0 && x[2] < 1.0 {
                let la = (x[0], x[1]);
                return Some(Self {
                    la,
                    lb: lb(la),
                    r: x[2],
                });
            }
        }
        None
    }

    /// The circle (m, n): its centre (unit scale) and radius.
    fn circle(&self, m: i32, n: i32) -> (C, f64) {
        let l = C(
            f64::from(m) * self.la.0 + f64::from(n) * self.lb.0,
            f64::from(m) * self.la.1 + f64::from(n) * self.lb.1,
        );
        let z = l.exp();
        (z, self.r * z.abs())
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoyleSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Arms one way.
    pub p: u32,
    /// Arms the other way.
    pub q: u32,
    /// Where the unit circle lands, thousandths of the pattern radius
    /// (scales the whole spiral; it repeats every |a|).
    pub scale_milli: u32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Solid ring round the centre hole.
    pub hub: i32,
    /// Wall between tangent holes.
    pub wall: i32,
    /// Each hole's size, thousandths of what its circle leaves it.
    pub open_milli: u32,
    /// Smallest hole worth cutting, across.
    pub min_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl DoyleSpec {
    /// A 200 mm (8, 13) spiral.
    pub fn spiral_200() -> Self {
        Self {
            diameter: 200_000,
            rim: 12_000,
            p: 8,
            q: 13,
            scale_milli: 1_000,
            turn_mdeg: 0,
            centre_hole: 0,
            hub: 6_000,
            wall: 2_500,
            open_milli: 1_000,
            min_hole: 3_500,
            hang_hole: 4_000,
        }
    }
}

/// The circles kept, as (x, y, r) µm, or none if the spiral has no
/// solution.
pub fn circles(spec: &DoyleSpec) -> Option<Vec<(f64, f64, f64)>> {
    let s = Spiral::solve(spec.p, spec.q)?;
    let r_out = f64::from(spec.diameter / 2 - spec.rim);
    let r_in = if spec.centre_hole > 0 {
        f64::from(spec.centre_hole / 2 + spec.hub)
    } else {
        0.0
    };
    let k = r_out * f64::from(spec.scale_milli.max(1)) / 1000.0;
    let t = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
    let (ct, st) = (libm::cos(t), libm::sin(t));
    let min_r = f64::from(spec.min_hole) / 2.0 + f64::from(spec.wall) / 2.0;
    // Every circle is (m, n) with n in 0..q (the closure repeats it every
    // (p, q) step); m runs until the circles leave the disc both ways.
    let mut out = Vec::new();
    for n in 0..i32::try_from(spec.q).unwrap_or(0) {
        for m in -2_000..=2_000 {
            let (z, rho) = s.circle(m, n);
            let (d, rho) = (z.abs() * k, rho * k);
            if d - rho > r_out {
                continue;
            }
            if d + rho > r_out || d - rho < r_in || rho < min_r {
                continue;
            }
            let (x, y) = (z.0 * k, z.1 * k);
            out.push((ct * x - st * y, st * x + ct * y, rho));
        }
    }
    Some(out)
}

/// The holes: each circle less half a wall (and 2 µm), or as much of that as
/// [`DoyleSpec::open_milli`] says, the centre hole and the hang hole; none if
/// the spiral has no solution.
pub fn doyle(spec: &DoyleSpec) -> Option<Vec<Contour>> {
    let half = f64::from(spec.wall) / 2.0 + 2.0;
    let mut out: Vec<Contour> = circles(spec)?
        .into_iter()
        .filter_map(|(x, y, r)| {
            let d = round(2.0 * (r - half) * f64::from(spec.open_milli) / 1_000.0);
            (d >= spec.min_hole).then(|| circle(round(x), round(y), d, false))
        })
        .collect();
    if spec.centre_hole > 0 {
        out.push(circle(0, 0, spec.centre_hole, false));
    }
    if spec.hang_hole > 0 {
        out.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn every_circle_touches_six_neighbours() {
        for (p, q) in [(8, 13), (5, 8), (6, 9), (8, 8), (3, 5)] {
            let s = Spiral::solve(p, q).unwrap_or_else(|| panic!("({p}, {q}) has no solution"));
            let (z0, r0) = s.circle(0, 0);
            for (m, n) in [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)] {
                let (z, r) = s.circle(m, n);
                let gap = z.sub(z0).abs() - r - r0;
                assert!(gap.abs() < 1e-9, "({p}, {q}): ({m}, {n}) off by {gap}");
            }
            // Closure: (p, q) steps lead back to the same circle.
            let (z, _) = s.circle(i32::try_from(p).unwrap(), i32::try_from(q).unwrap());
            assert!(z.sub(z0).abs() < 1e-9, "({p}, {q}) doesn't close");
        }
    }

    #[test]
    fn no_two_holes_overlap_and_the_sheet_cuts_clean() {
        for spec in [
            DoyleSpec::spiral_200(),
            DoyleSpec {
                p: 5,
                q: 8,
                turn_mdeg: 20_000,
                ..DoyleSpec::spiral_200()
            },
            DoyleSpec {
                diameter: 260_000,
                rim: 18_000,
                centre_hole: 100_000,
                ..DoyleSpec::spiral_200()
            },
        ] {
            let c = circles(&spec).unwrap();
            assert!(c.len() > 20, "{} circles", c.len());
            for (i, a) in c.iter().enumerate() {
                for b in &c[i + 1..] {
                    let gap = libm::hypot(a.0 - b.0, a.1 - b.1) - a.2 - b.2;
                    assert!(gap > -1.0, "circles overlap by {:.1} µm", -gap);
                }
            }
            let holes = doyle(&spec).unwrap();
            let outline = circle(0, 0, spec.diameter, true);
            let m = cut_holes(&[outline], &holes, 10, 2_500).unwrap().material;
            assert!(
                connectivity(&m).is_empty(),
                "({}, {}) falls apart",
                spec.p,
                spec.q
            );
            assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin walls");
            assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "narrow gaps");
        }
    }

    #[test]
    fn bad_arm_counts_are_refused() {
        assert!(Spiral::solve(1, 5).is_none());
        assert!(
            circles(&DoyleSpec {
                q: 1,
                ..DoyleSpec::spiral_200()
            })
            .is_none()
        );
    }
}
