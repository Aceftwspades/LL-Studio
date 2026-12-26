//! A piece seen from the front, its layers stacked: how the Stack view, the
//! New piece window's piece and the small pictures of pieces all draw it.

use ll_engine::pipeline::{Evaluation, Up};
use ll_mesh::Mesh2D;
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
    /// The mesh of the piece's outline, of its back layer's wood and of
    /// what's burnt into that: the other layers' follow each ([`faces`]).
    pub(super) outline: usize,
    pub(super) back: usize,
    pub(super) burnt: usize,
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
        let mut items = Vec::with_capacity(2 * n + 1);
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
            let wood = Item {
                mesh: self.back + i,
                at,
                level,
                color: self.tones[i].map(|v| v * depth(i, n)),
                skin: Skin::Wood,
                grain: self.grains.get(i).copied().unwrap_or_default(),
            };
            items.extend([wood, marks(wood, self.burnt + i)]);
            level += 1;
        }
        items
    }
}

/// The layer with the meshes `its` brought out among `items`, to find it: in
/// the colour `accent`, linear.
pub(super) fn bring_out(items: &mut [Item], its: [usize; 2], accent: [f32; 4]) {
    for item in items.iter_mut().filter(|item| its.contains(&item.mesh)) {
        for (v, a) in item.color.iter_mut().zip(accent) {
            *v += (a - *v) * 0.55;
        }
    }
}

/// What's burnt into the layer that's drawn as `wood`: the mesh `burnt`.
pub(super) fn marks(wood: Item, burnt: usize) -> Item {
    Item {
        mesh: burnt,
        skin: Skin::Burnt,
        ..wood
    }
}

/// The meshes of a piece's layers, back to front: the wood of each, then
/// what's burnt into each. A layer that isn't worked out yet has empty ones.
pub(super) fn faces(e: &Evaluation) -> impl Iterator<Item = &Mesh2D> {
    static NONE: Mesh2D = Mesh2D {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let faces = || e.layers.iter().map(|l| l.mesh.as_ref().map(Up::face));
    let wood = faces().map(|f| f.map_or(&NONE, |f| &f.wood));
    wood.chain(faces().map(|f| f.map_or(&NONE, |f| &f.burnt)))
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

    /// A piece's meshes are in the order [`Front`] takes them in.
    #[test]
    fn what_is_burnt_into_the_layers_comes_after_their_wood() {
        use ll_engine::{key::Lod, pipeline::Evaluator, pipeline::ProfilesIn};
        let p = ll_gen::recipe::mandala_piece(3, 160_000, 6_000, ll_gen::recipe::Wood::PLY);
        let builtins = ll_export::builtins::builtins().unwrap();
        let ply = builtins.material(super::super::DEFAULT_MATERIAL).unwrap();
        let e = Evaluator::new(1 << 26)
            .with_meshes()
            .evaluate(&p, ProfilesIn::new(ply, 3_000), Lod::Coarse)
            .unwrap();
        let all: Vec<&Mesh2D> = faces(&e).collect();
        assert_eq!(all.len(), 6);
        for (i, l) in e.layers.iter().enumerate() {
            let face = l.mesh.as_ref().unwrap().face();
            assert!(core::ptr::eq(all[i], &raw const face.wood));
            assert!(core::ptr::eq(all[3 + i], &raw const face.burnt));
            // Where the spacers go is on every layer but the front.
            assert_eq!(face.burnt.triangles() > 0, i < 2);
        }
    }

    #[test]
    fn a_hidden_layer_leaves_no_step() {
        let tones = [[1.0; 3]; 4];
        let grains = any_grain(4);
        let front = Front {
            outline: 0,
            back: 7,
            burnt: 11,
            tones: &tones,
            grains: &grains,
        };
        let items = front.items(true, [5.0, 6.0], |i| i != 1);
        let got: Vec<_> = items.iter().map(|i| (i.mesh, i.level)).collect();
        // Each layer has its marks with it.
        let (back, third, front) = ([(7, 2), (11, 2)], [(9, 3), (13, 3)], [(10, 4), (14, 4)]);
        assert_eq!(got, [&[(0, 1)], &back[..], &third, &front].concat());
        assert_eq!(items[0].skin, Skin::Light);
        // A layer is as bright as its place in the whole piece makes it.
        assert!((items[3].color[0] - depth(2, 4)).abs() < 1e-6);
        let off = |k: usize| (items[5].grain[k] - grains[3][k]).abs();
        assert!(off(0) < 1e-3 && off(1) < 1e-3);
        for k in [1, 3, 5] {
            assert_eq!(items[k].skin, Skin::Wood);
            assert_eq!(items[k + 1], marks(items[k], items[k].mesh + 4));
        }
    }
}
