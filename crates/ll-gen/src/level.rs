//! How a field's levels share a window: a stack of windows cut from one
//! field, each at its own level, shows every layer only if enough of the
//! window lies between one level and the next.

use core::f64::consts::PI;

/// How many places a round window is looked at.
const PLACES: u32 = 3_000;

/// Places spread evenly over a circle `r` µm in radius about (0, 0), as the
/// seeds of a sunflower: in step with no symmetry a pattern may have.
pub(crate) fn spread(r: f64) -> impl Iterator<Item = (f64, f64)> {
    let turn = PI * (3.0 - 5.0_f64.sqrt());
    (0..PLACES).map(move |k| {
        let k = f64::from(k);
        let out = r * ((k + 0.5) / f64::from(PLACES)).sqrt();
        (out * libm::cos(k * turn), out * libm::sin(k * turn))
    })
}

/// A field's values at places spread evenly over a window, the lowest first.
pub(crate) struct Levels(Vec<f64>);

impl Levels {
    /// Those of `f` at `places`.
    pub(crate) fn of(
        places: impl Iterator<Item = (f64, f64)>,
        f: impl Fn((f64, f64)) -> f64,
    ) -> Self {
        let mut all: Vec<f64> = places.map(f).collect();
        all.sort_by(f64::total_cmp);
        Self(all)
    }

    /// The level that `share` of the window lies below.
    pub(crate) fn at(&self, share: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
        let last = self.0.len().saturating_sub(1) as f64;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "one of a few thousand"
        )]
        let k = libm::round(share.clamp(0.0, 1.0) * last) as usize;
        self.0.get(k).copied().unwrap_or(0.0)
    }

    /// The share of the window below `level`.
    pub(crate) fn below(&self, level: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a few thousand")]
        let share = self.0.partition_point(|v| *v <= level) as f64 / self.0.len().max(1) as f64;
        share
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_share_a_window_by_its_area() {
        // The distance from the middle: half of a circle's area is inside
        // 1/√2 of its radius.
        let all = Levels::of(spread(100_000.0), |(x, y)| libm::hypot(x, y));
        for share in [0.1, 0.25, 0.5, 0.9] {
            let r = all.at(share);
            assert!(
                (r / 100_000.0 - f64::sqrt(share)).abs() < 0.002,
                "{share}: {r}"
            );
            assert!((all.below(r) - share).abs() < 0.002, "{share}");
        }
        // Off the middle too: a straight edge has half of it on each side.
        let half = Levels::of(spread(100_000.0), |(x, _)| x);
        assert!(half.at(0.5).abs() < 500.0, "{}", half.at(0.5));
        assert!((half.below(0.0) - 0.5).abs() < 0.005);
    }
}
