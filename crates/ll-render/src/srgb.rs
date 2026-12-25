//! Light and sRGB. Screens and pictures are in sRGB, and light is what adds
//! up, so averaging a picture down goes there and back for every pixel. The
//! formula takes a power each time; here it's looked up.

use std::sync::OnceLock;

/// sRGB as light, 0–1 both.
pub(crate) fn light(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        libm::powf((v + 0.055) / 1.055, 2.4)
    }
}

/// Light as sRGB, 0–1 both.
fn srgb(l: f32) -> f32 {
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * libm::powf(l, 1.0 / 2.4) - 0.055
    }
}

/// The curve between the two, worked out once.
#[derive(Debug)]
pub struct Curve {
    light: [f32; 256],
    /// At every [`FINELY`]th of the way to full light, and one beyond.
    srgb: Vec<f32>,
}

/// How finely light is looked up. Between two entries it's a straight line.
const FINELY: u16 = 4096;

impl Curve {
    /// The one there is.
    #[must_use]
    pub fn get() -> &'static Self {
        static CURVE: OnceLock<Curve> = OnceLock::new();
        CURVE.get_or_init(|| Self {
            light: core::array::from_fn(|c| {
                #[expect(clippy::cast_precision_loss, reason = "0–255")]
                let c = c as f32 / 255.0;
                light(c)
            }),
            srgb: (0..=FINELY + 1)
                .map(|k| srgb(f32::from(k) / f32::from(FINELY)))
                .collect(),
        })
    }

    /// A colour's byte as light, 0–1.
    #[must_use]
    pub fn light(&self, c: u8) -> f32 {
        self.light[usize::from(c)]
    }

    /// Light as sRGB, 0–1 both.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "within the table"
    )]
    pub fn srgb(&self, l: f32) -> f32 {
        let at = l.clamp(0.0, 1.0) * f32::from(FINELY);
        let k = at as usize;
        let (a, b) = (self.srgb[k], self.srgb[k + 1]);
        a + (b - a) * (at - k as f32)
    }
}

/// 0–1 as a byte.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "0–255"
)]
pub fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_comes_back() {
        let curve = Curve::get();
        for c in 0..=255 {
            assert_eq!(byte(curve.srgb(curve.light(c))), c);
        }
        assert_eq!([-1.0, 2.0].map(|l| byte(curve.srgb(l))), [0, 255]);
    }

    /// Nowhere further off than a hundredth of the step between two bytes.
    #[test]
    fn the_curve_is_as_good_as_the_formula() {
        let curve = Curve::get();
        for k in 0..=1_000_000_u32 {
            #[expect(clippy::cast_precision_loss, reason = "a million")]
            let l = k as f32 / 1e6;
            let off = (curve.srgb(l) - srgb(l)).abs() * 255.0;
            assert!(off < 0.01, "{off} at {l}");
        }
    }
}
