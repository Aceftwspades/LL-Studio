//! What a colour looks like in the 3D view. Its key light and its tone map
//! (AgX: [`crate::shaders::TONEMAP`]) make a colour lighter and stronger
//! than it is: left to them, walnut passes for mahogany and padauk for
//! plastic. So by day a wood's face reflects what comes out as the wood's
//! own colour ([`reflecting`]), the one the flat view paints it in. At night
//! there's no such light to undo, and it reflects its colour as it is.

use crate::LIGHT;

/// The tone map's two matrices, by columns. Each undoes the other.
const INSET: [[f64; 3]; 3] = [
    [0.842479062253094, 0.0423282422610123, 0.0423756549057051],
    [0.0784335999999992, 0.878468636469772, 0.0784336],
    [0.0792237451477643, 0.0791661274605434, 0.879142973793104],
];
const OUTSET: [[f64; 3]; 3] = [
    [1.19687900512017, -0.0528968517574562, -0.0529716355144438],
    [-0.0980208811401368, 1.15190312990417, -0.0980434501171241],
    [-0.0990297440797205, -0.0989611768448433, 1.15107367264116],
];
/// The darkest and the lightest it tells apart, as powers of two.
const EV: (f64, f64) = (-12.47393, 4.026069);

fn times(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2])
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The light on a face turned to the front: the scene shader's key light,
/// fill and ambient.
fn front_light() -> f64 {
    let key = LIGHT.map(f64::from);
    let fill = [0.6, -0.15, 0.8];
    2.8 * key[2] / length(key) + 0.26 * fill[2] / length(fill) + 0.14 + 0.08
}

/// The tone map's contrast curve, on 0 to 1.
fn contrast(x: f64) -> f64 {
    const K: [f64; 7] = [-0.00232, 0.1191, 0.4298, -6.868, 31.96, -40.14, 15.5];
    K.iter().rev().fold(0.0, |sum, k| sum * x + k)
}

/// Where the contrast curve gives `y`.
fn before_contrast(y: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = f64::midpoint(lo, hi);
        if contrast(mid) < y {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// What a face has to reflect to look like `color` (linear) in the 3D
/// view's light: that light and the tone map undone.
pub(crate) fn reflecting(color: [f32; 3]) -> [f32; 3] {
    let shown = color.map(|c| libm::pow(f64::from(c).max(0.0), 1.0 / 2.2));
    let shown = times(&INSET, shown);
    // The look moves each channel away from the brightness of what it's
    // given, which takes a few rounds to find.
    let brightness = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let mut given = shown;
    for _ in 0..40 {
        let b = brightness(given);
        given = shown.map(|v| libm::pow((b + (v - b) / 1.25).max(0.0), 1.0 / 1.2));
    }
    let light = given.map(|v| libm::exp2(EV.0 + (EV.1 - EV.0) * before_contrast(v)));
    // (What's lighter than the light can make it gets as much as looks
    // white.)
    #[expect(clippy::cast_possible_truncation, reason = "a colour")]
    times(&OUTSET, light).map(|v| (v / front_light()).clamp(0.0, 1.5) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wood_tone;

    #[test]
    fn the_matrices_undo_each_other() {
        for v in [[1.0, 0.0, 0.0], [0.2, 0.7, 0.4]] {
            let back = times(&OUTSET, times(&INSET, v));
            assert!((0..3).all(|k| (back[k] - v[k]).abs() < 1e-9), "{back:?}");
        }
        assert!((contrast(before_contrast(0.4)) - 0.4).abs() < 1e-9);
    }

    /// A dark wood reflects much less than its picture's colour says: the
    /// light and the tone map lift it that far.
    #[test]
    fn a_dark_wood_reflects_little() {
        let [r, g, b] = reflecting(wood_tone("walnut"));
        assert!((0.03..0.05).contains(&r) && r > g && g > b, "{r} {g} {b}");
        let ply = reflecting(wood_tone("birch ply"));
        assert!(ply[0] > 0.8 && ply[0] < 1.0, "{ply:?}");
        assert_eq!(reflecting([0.0; 3]).map(|c| c < 1e-3), [true; 3]);
        assert!(reflecting([1.0; 3]).iter().all(|c| *c <= 1.5));
    }
}
