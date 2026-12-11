//! **Reaction–diffusion** (PLAN M8): Turing patterns grown by the
//! Gray–Scott model, cut as lace.
//!
//! - **The model:** two chemicals on a 96 × 96 grid over the pattern
//!   circle; U feeds V (U + 2V → 3V), U is fed in at rate `f`, V removed
//!   at `k`, both diffuse (V half as fast), for 6,000 steps from a dozen
//!   seeded 6 × 6 drops of V. Plain arithmetic, so the same seed grows the same
//!   pattern on every platform.
//! - **Presets:** `coral` (branching fronds), `spots` (dividing dots) and
//!   `labyrinth` (winding stripes), each a classic (f, k) pair.
//! - **Lace:** the field is sampled smoothly (bilinear) and the cells where
//!   V stands above a `level` are opened with walls between them, as the
//!   interference crests are (`chladni`): the level kept clear of the
//!   field's saddle values, islands tied back by the bridger. A lower
//!   level opens wider: a stack cuts one pattern at levels falling toward
//!   the front, so the windows nest.

use crate::chladni::{SADDLE_CLEAR, cells, grid_step, open_and_bridge};
use crate::field::{Grid, clear_of};
use ll_core::arrange::Opened;
use ll_core::ops::{OpError, Shape};
use ll_model::rng::Rng;

/// Grid cells along each side.
const N: usize = 96;
/// Simulation steps.
const STEPS: u32 = 6_000;

/// A preset's feed and kill rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Branching fronds.
    Coral,
    /// Dividing dots.
    Spots,
    /// Winding stripes.
    Labyrinth,
}

impl Preset {
    /// Every preset, for help and tests.
    pub const ALL: [Self; 3] = [Self::Coral, Self::Spots, Self::Labyrinth];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Coral => "coral",
            Self::Spots => "spots",
            Self::Labyrinth => "labyrinth",
        }
    }

    /// The preset named `s`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == s)
    }

    const fn rates(self) -> (f64, f64) {
        match self {
            Self::Coral => (0.0545, 0.062),
            Self::Spots => (0.0367, 0.0649),
            Self::Labyrinth => (0.029, 0.057),
        }
    }
}

/// A reaction–diffusion lace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// The pattern.
    pub preset: Preset,
    /// V's level the holes stand above, thousandths (0.05–0.45).
    pub level_milli: i32,
    /// Wall between cells, µm.
    pub wall: i32,
    /// Corner radius, µm.
    pub corner: i32,
    /// The drops' seed.
    pub seed: u64,
}

/// V after the simulation, row by row, N × N.
fn grow(preset: Preset, seed: u64) -> Vec<f64> {
    let (f, k) = preset.rates();
    let (du, dv) = (1.0, 0.5);
    let mut u = vec![1.0; N * N];
    let mut v = vec![0.0; N * N];
    let mut rng = Rng::new(seed);
    // A few drops of V, 6 × 6 cells each (smaller ones die out).
    for _ in 0..12 {
        #[expect(clippy::cast_possible_truncation, reason = "a cell index")]
        let (cx, cy) = (
            4 + rng.below((N - 10) as u64) as usize,
            4 + rng.below((N - 10) as u64) as usize,
        );
        for y in cy..cy + 6 {
            for x in cx..cx + 6 {
                v[y * N + x] = 1.0;
            }
        }
    }
    let at = |g: &[f64], x: usize, y: usize, dx: isize, dy: isize| {
        // Zero flux at the edges: a neighbour off the grid is the cell.
        let xx = x.saturating_add_signed(dx).min(N - 1);
        let yy = y.saturating_add_signed(dy).min(N - 1);
        g[yy * N + xx]
    };
    let lap = |g: &[f64], x: usize, y: usize| {
        let c = g[y * N + x];
        0.2 * (at(g, x, y, 1, 0) + at(g, x, y, -1, 0) + at(g, x, y, 0, 1) + at(g, x, y, 0, -1))
            + 0.05
                * (at(g, x, y, 1, 1)
                    + at(g, x, y, -1, 1)
                    + at(g, x, y, 1, -1)
                    + at(g, x, y, -1, -1))
            - c
    };
    let (mut u2, mut v2) = (u.clone(), v.clone());
    for _ in 0..STEPS {
        for y in 0..N {
            for x in 0..N {
                let i = y * N + x;
                let (a, b) = (u[i], v[i]);
                let r = a * b * b;
                u2[i] = (a + du * lap(&u, x, y) - r + f * (1.0 - a)).clamp(0.0, 1.0);
                v2[i] = (b + dv * lap(&v, x, y) + r - (k + f) * b).clamp(0.0, 1.0);
            }
        }
        std::mem::swap(&mut u, &mut u2);
        std::mem::swap(&mut v, &mut v2);
    }
    v
}

/// The lace's holes (opened cells) and cells left solid. `cover` is the
/// layer in front's wood, for the bridger to hide its bars behind.
///
/// # Errors
/// A geometry failure.
pub fn lace(spec: &Spec, gap: i32, tol: i32, cover: Option<&[Shape]>) -> Result<Opened, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let v = grow(spec.preset, spec.seed);
    // V at (x, y) µm, bilinear over the grid spanning the pattern circle.
    #[expect(clippy::cast_precision_loss, reason = "a small grid")]
    let cell = 2.0 * r / (N - 1) as f64;
    let sample = |x: f64, y: f64| {
        let (gx, gy) = (
            ((x + r) / cell).clamp(0.0, (N - 1) as f64),
            ((y + r) / cell).clamp(0.0, (N - 1) as f64),
        );
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to the grid"
        )]
        let (i, j) = ((gx as usize).min(N - 2), (gy as usize).min(N - 2));
        #[expect(clippy::cast_precision_loss, reason = "grid indices")]
        let (tx, ty) = (gx - i as f64, gy - j as f64);
        let g = |a: usize, b: usize| v[b * N + a];
        g(i, j) * (1.0 - tx) * (1.0 - ty)
            + g(i + 1, j) * tx * (1.0 - ty)
            + g(i, j + 1) * (1.0 - tx) * ty
            + g(i + 1, j + 1) * tx * ty
    };
    let t = f64::from(spec.level_milli.clamp(50, 450)) / 1000.0;
    let rough = |x: f64, y: f64| {
        if libm::hypot(x, y) > r {
            f64::MAX
        } else {
            sample(x, y)
        }
    };
    let coarse = Grid::sample((-r, -r), (r, r), 1_000.0, rough);
    let t = clear_of(t, &coarse.saddles(), SADDLE_CLEAR / 10.0);
    // The holes {v ≥ t} are {t − v ≤ 0}.
    let f = |x: f64, y: f64| t - sample(x, y);
    let faces = cells(&f, r, grid_step(spec.wall, gap), tol)?;
    open_and_bridge(
        &faces,
        spec.diameter,
        spec.wall,
        spec.corner,
        gap,
        tol,
        cover,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coral_pattern_grows_and_cuts_as_one_sheet() {
        let v = grow(Preset::Coral, 3);
        let high = v.iter().filter(|&&x| x > 0.2).count();
        // The pattern has spread over a good part of the grid.
        assert!(high > N * N / 10, "{high}");
        assert_eq!(grow(Preset::Coral, 3), v);
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            preset: Preset::Coral,
            level_milli: 200,
            wall: 2_500,
            corner: 1_500,
            seed: 3,
        };
        let o = lace(&spec, 2_500, 10, None).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(!o.holes.is_empty());
        let disc = vec![ll_core::flatten::flatten(
            &crate::lace::circle(0, 0, 200_000, false),
            10,
        )];
        let wood = ll_core::ops::boolean(&[disc], &o.holes, ll_core::ops::Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
    }
}
