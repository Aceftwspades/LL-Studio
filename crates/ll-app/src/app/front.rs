//! A piece seen from the front, its layers stacked: how the Stack view, the
//! New piece window's piece and the small pictures of pieces all draw it.

use ll_model::project::{Assembly, Piece};
use ll_render::flat::{Item, Skin};

/// The light behind a backlit piece, linear.
const LAMP: [f32; 3] = [1.0, 0.78, 0.44];

/// How bright layer `i` of `n` is drawn: the front in full light and those
/// behind it dimmer step by step, so they read apart.
#[expect(clippy::cast_precision_loss, reason = "at most 12 layers")]
pub(super) fn depth(i: usize, n: usize) -> f32 {
    if n < 2 {
        return 1.0;
    }
    let steps = (n - 1) as f32;
    let back = (1.0 - 0.17 * steps).max(0.32);
    back + (1.0 - back) * i as f32 / steps
}

/// A piece's layers, and what they're drawn with.
pub(super) struct Front<'a> {
    /// The mesh of the piece's outline, and of its back layer: the others
    /// follow it.
    pub(super) outline: usize,
    pub(super) back: usize,
    /// Each layer's own colour, linear, and where its grain is from, mm.
    pub(super) tones: &'a [[f32; 3]],
    pub(super) grains: &'a [[f32; 2]],
}

impl Front<'_> {
    /// The layers that are `shown`, back to front, with the light behind a
    /// `backlit` piece: the piece's middle at `at`, px.
    pub(super) fn items(
        &self,
        backlit: bool,
        at: [f32; 2],
        shown: impl Fn(usize) -> bool,
    ) -> Vec<Item> {
        let n = self.tones.len();
        let mut items = Vec::with_capacity(n + 1);
        let mut level = 1;
        if backlit {
            items.push(Item {
                mesh: self.outline,
                at,
                level,
                color: LAMP,
                skin: Skin::Light,
                grain: [0.0; 2],
            });
            level += 1;
        }
        for i in (0..n).filter(|&i| shown(i)) {
            items.push(Item {
                mesh: self.back + i,
                at,
                level,
                color: self.tones[i].map(|v| v * depth(i, n)),
                skin: Skin::Wood,
                grain: self.grains.get(i).copied().unwrap_or_default(),
            });
            level += 1;
        }
        items
    }
}

/// From one layer to the next as it's drawn, at `scale` a µm: the thickness
/// and the gap, seen with the light rather high.
#[expect(clippy::cast_precision_loss, reason = "a few mm, in µm")]
pub(super) fn pitch(piece: &Piece, thickness: i32, scale: f32) -> f32 {
    let gap = match piece.assembly {
        Assembly::Spaced { gap } => gap.get(),
        Assembly::Glued => 0,
    };
    ((thickness + gap) as f32 * scale * 0.42).clamp(1.0, 28.0)
}

/// Grain for `n` layers cut from anywhere, no two alike, mm.
#[expect(clippy::cast_precision_loss, reason = "at most 12 layers")]
pub(super) fn any_grain(n: usize) -> Vec<[f32; 2]> {
    let at = |i: usize| [i as f32 * 397.0, i as f32 * 211.0];
    (0..n).map(at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_is_brightest_and_every_layer_apart() {
        for n in 1..=12 {
            let d: Vec<f32> = (0..n).map(|i| depth(i, n)).collect();
            assert!((d[n - 1] - 1.0).abs() < 1e-6);
            assert!(d.windows(2).all(|w| w[1] - w[0] > 0.05), "{d:?}");
            assert!(d[0] > 0.3, "{d:?}");
        }
    }

    #[test]
    fn a_hidden_layer_leaves_no_step() {
        let tones = [[1.0; 3]; 4];
        let grains = any_grain(4);
        let front = Front {
            outline: 0,
            back: 7,
            tones: &tones,
            grains: &grains,
        };
        let items = front.items(true, [5.0, 6.0], |i| i != 1);
        let got: Vec<_> = items.iter().map(|i| (i.mesh, i.level)).collect();
        assert_eq!(got, [(0, 1), (7, 2), (9, 3), (10, 4)]);
        assert_eq!(items[0].skin, Skin::Light);
        // A layer is as bright as its place in the whole piece makes it.
        assert!((items[2].color[0] - depth(2, 4)).abs() < 1e-6);
        let off = |k: usize| (items[3].grain[k] - grains[3][k]).abs();
        assert!(off(0) < 1e-3 && off(1) < 1e-3);
    }
}
