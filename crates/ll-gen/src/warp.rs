//! The domain-warp operator (PLAN §4, M3a): a smooth map of the plane
//! applied to a family's curves before noding, for op-art: a Vasarely
//! bulge, Riley waves. It must keep orientation (det J > 0) and never
//! squeeze a pitch below what a wall, a gap and two corner radii need:
//! σ_min(J) · pitch ≥ wall + g + 2·rc. A warp that would is clamped: its
//! strength halved toward zero until it fits.
//!
//! - **Bulge:** r ↦ r·(1 + k·e^(−r²/σ²)) / (1 + k·e^(−R²/σ²)), a magnifying
//!   lens at the centre that leaves the rim (R) where it was. Its singular
//!   values are the tangential stretch f(r)/r and the radial f′(r); the
//!   radial one dips below 1 round r ≈ σ, where the cells crowd.
//! - **Wave:** v ↦ v + a·sin(2πu/λ) across bars running along u (a shear,
//!   det J = 1); bars a pitch apart stay a pitch apart measured across v
//!   but only p / √(1 + s²) apart square to themselves, s = 2πa/λ at the
//!   steepest.
//!
//! Lengths are µm.

/// A warp of the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warp {
    /// No warp.
    None,
    /// A radial bulge: strength k (centre magnified 1 + k, about), width σ,
    /// the rim R left in place.
    Bulge {
        /// Strength.
        k: f64,
        /// Width, µm.
        sigma: f64,
        /// The radius left in place, µm.
        rim: f64,
    },
    /// Waves of amplitude `a` and wavelength `lambda` across bars running at
    /// `angle` radians, shifted `phase` µm along them.
    Wave {
        /// Amplitude, µm.
        a: f64,
        /// Wavelength, µm.
        lambda: f64,
        /// The bars' direction, radians.
        angle: f64,
        /// Shift along the bars, µm.
        phase: f64,
    },
}

impl Warp {
    /// The bulge's radial map and its derivative at `r`.
    fn bulge(k: f64, sigma: f64, rim: f64, r: f64) -> (f64, f64) {
        let g = |x: f64| libm::exp(-x * x / (sigma * sigma));
        let norm = 1.0 + k * g(rim);
        let f = r * (1.0 + k * g(r)) / norm;
        let df = (1.0 + k * g(r) * (1.0 - 2.0 * r * r / (sigma * sigma))) / norm;
        (f, df)
    }

    /// `p` warped.
    pub fn apply(&self, p: (f64, f64)) -> (f64, f64) {
        match *self {
            Warp::None => p,
            Warp::Bulge { k, sigma, rim } => {
                let r = libm::hypot(p.0, p.1);
                if r < 1e-9 {
                    return p;
                }
                let (f, _) = Self::bulge(k, sigma, rim, r);
                (p.0 * f / r, p.1 * f / r)
            }
            Warp::Wave {
                a,
                lambda,
                angle,
                phase,
            } => {
                let (c, s) = (libm::cos(angle), libm::sin(angle));
                let (u, v) = (c * p.0 + s * p.1, -s * p.0 + c * p.1);
                let v = v + a * libm::sin(core::f64::consts::TAU * (u + phase) / lambda);
                (c * u - s * v, s * u + c * v)
            }
        }
    }

    /// For a wave: how far apart bars a pitch apart along v end up, square
    /// to themselves, at the steepest: 1 / √(1 + s²), s = 2πa/λ (1 for any
    /// other warp's bars, as it doesn't shear them).
    pub fn bar_factor(&self) -> f64 {
        match *self {
            Warp::Wave { a, lambda, .. } => {
                let s = core::f64::consts::TAU * a / lambda;
                1.0 / libm::sqrt(1.0 + s * s)
            }
            _ => 1.0,
        }
    }

    /// The warp undone (the bulge by bisection on its monotone radial map).
    pub fn invert(&self, q: (f64, f64)) -> (f64, f64) {
        match *self {
            Warp::None => q,
            Warp::Bulge { k, sigma, rim } => {
                let rq = libm::hypot(q.0, q.1);
                if rq < 1e-9 {
                    return q;
                }
                let (mut lo, mut hi) = (0.0, rq.max(rim) * 4.0);
                for _ in 0..80 {
                    let mid = 0.5 * (lo + hi);
                    if Self::bulge(k, sigma, rim, mid).0 < rq {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let r = 0.5 * (lo + hi);
                (q.0 * r / rq, q.1 * r / rq)
            }
            Warp::Wave {
                a,
                lambda,
                angle,
                phase,
            } => {
                let (c, s) = (libm::cos(angle), libm::sin(angle));
                let (u, v) = (c * q.0 + s * q.1, -s * q.0 + c * q.1);
                let v = v - a * libm::sin(core::f64::consts::TAU * (u + phase) / lambda);
                (c * u - s * v, s * u + c * v)
            }
        }
    }

    /// The smallest singular value of the warp's Jacobian over the disc of
    /// radius `r_max` (negative if it folds the plane over).
    pub fn sigma_min(&self, r_max: f64) -> f64 {
        match *self {
            Warp::None => 1.0,
            Warp::Bulge { k, sigma, rim } => (1..=400)
                .map(|i| {
                    let r = r_max * f64::from(i) / 400.0;
                    let (f, df) = Self::bulge(k, sigma, rim, r);
                    (f / r).min(df)
                })
                .fold(f64::MAX, f64::min),
            Warp::Wave { a, lambda, .. } => {
                // A shear by s: σ_min = (√(s² + 4) − |s|) / 2.
                let s = core::f64::consts::TAU * a / lambda;
                (libm::sqrt(s * s + 4.0) - s.abs()) / 2.0
            }
        }
    }

    /// The warp, its strength halved (up to 20 times, then none) until
    /// `σ_min · pitch ≥ need` over the disc of radius `r_max`.
    pub fn clamped(self, pitch: f64, need: f64, r_max: f64) -> Self {
        let mut w = self;
        for _ in 0..20 {
            if w.sigma_min(r_max) * pitch >= need {
                return w;
            }
            w = match w {
                Warp::None => return Warp::None,
                Warp::Bulge { k, sigma, rim } => Warp::Bulge {
                    k: k / 2.0,
                    sigma,
                    rim,
                },
                Warp::Wave {
                    a,
                    lambda,
                    angle,
                    phase,
                } => Warp::Wave {
                    a: a / 2.0,
                    lambda,
                    angle,
                    phase,
                },
            };
        }
        Warp::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bulge_magnifies_the_centre_and_leaves_the_rim() {
        let w = Warp::Bulge {
            k: 1.0,
            sigma: 50_000.0,
            rim: 110_000.0,
        };
        let q = w.apply((110_000.0, 0.0));
        assert!((q.0 - 110_000.0).abs() < 1e-6 && q.1.abs() < 1e-9, "{q:?}");
        // Near the centre, (1 + k) / (1 + k·e^(−R²/σ²)) = 1.984 times.
        let c = w.apply((1_000.0, 0.0));
        let expect = 2.0 / (1.0 + libm::exp(-(110.0_f64 / 50.0) * (110.0 / 50.0)));
        assert!((c.0 / 1_000.0 - expect).abs() < 0.001, "{c:?}");
        // Undone, back where it was.
        for p in [
            (3_000.0, 4_000.0),
            (-60_000.0, 20_000.0),
            (100_000.0, -30_000.0),
        ] {
            let back = w.invert(w.apply(p));
            assert!(
                (back.0 - p.0).abs() < 0.01 && (back.1 - p.1).abs() < 0.01,
                "{p:?} → {back:?}"
            );
        }
        assert!(w.sigma_min(110_000.0) > 0.0, "keeps orientation");
    }

    #[test]
    fn the_clamp_keeps_every_pitch_cuttable() {
        // A strong, tight bulge folds the plane (σ_min < 0); clamped for a
        // 16 mm pitch and 7.5 mm (wall + gap + 2 rc), it fits.
        let w = Warp::Bulge {
            k: 8.0,
            sigma: 20_000.0,
            rim: 110_000.0,
        };
        assert!(w.sigma_min(110_000.0) * 16_000.0 < 7_500.0);
        let c = w.clamped(16_000.0, 7_500.0, 110_000.0);
        assert!(c.sigma_min(110_000.0) * 16_000.0 >= 7_500.0, "{c:?}");
        assert!(matches!(c, Warp::Bulge { k, .. } if k > 0.0 && k < 8.0));
        // Waves: s = 2πa/λ; a 5.5 mm pitch needing 5 mm allows s ≤ 0.46.
        let wave = Warp::Wave {
            a: 10_000.0,
            lambda: 40_000.0,
            angle: 0.0,
            phase: 3_000.0,
        }
        .clamped(5_500.0, 5_000.0, 110_000.0);
        assert!(wave.sigma_min(110_000.0) * 5_500.0 >= 5_000.0);
        let back = wave.invert(wave.apply((12_345.0, -6_789.0)));
        assert!((back.0 - 12_345.0).abs() < 1e-6 && (back.1 + 6_789.0).abs() < 1e-6);
    }
}
