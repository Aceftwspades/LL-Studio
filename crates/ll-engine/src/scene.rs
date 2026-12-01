//! The assembled piece in 3D (PLAN §9.1, "one source of truth"): every
//! physical part at its true place in the stack, from the measured
//! thickness, for the 3D preview and its PNG mock-ups.
//!
//! - **Layers** stack back to front. Glued layers touch; spaced layers stand
//!   on spacer stacks, and a stack is whole discs of the same stock, so the
//!   real gap is `spacers per gap × thickness` (a 5 mm gap on 3 mm ply
//!   builds as 6 mm), which is what's drawn.
//! - **Spacers** sit at their four places in every gap.
//! - **Frame** (when on): the rings from the back of the stack to its front,
//!   the lip on top, and the back panel behind, if asked for.
//! - **Backlit:** the diffuser stands on its spacer stacks behind the back
//!   layer.
//!
//! Lengths are µm; z is 0 at the back of the back layer and grows towards
//! the viewer.

use crate::backlit::DIFFUSER_GAP;
use crate::export::{FENCE_WIDTH, FRAME_LIP, frame_rings};
use crate::pipeline::{spacer_centres, spacer_disc};
use ll_core::flatten::{area2, flatten};
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_model::project::{Assembly, Piece};

/// What a part is (its colour and material in the renderer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Art layer `i` (0 = back).
    Layer(usize),
    /// A spacer disc.
    Spacer,
    /// A ring of the stacked-ring frame.
    FrameRing,
    /// The frame's front lip.
    FrameLip,
    /// The frame's back panel.
    FrameBack,
    /// The backlit piece's diffuser (opal acrylic, bought).
    Diffuser,
}

/// A part's shape, µm, centred like the layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outline {
    /// Art layer `i`'s evaluated material (the renderer uses its mesh).
    Layer(usize),
    /// Material shapes, made here.
    Shapes(Vec<Shape>),
}

/// One part placed: which outline, its offset in the layer plane, and its
/// bottom and thickness, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// What it is.
    pub role: Role,
    /// Index into [`Scene::outlines`].
    pub outline: usize,
    /// Offset in the layer plane.
    pub at: (i32, i32),
    /// The part's back face.
    pub z: i32,
    /// Its thickness.
    pub thick: i32,
}

/// The assembled piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// Distinct outlines (a spacer disc is meshed once, drawn many times).
    pub outlines: Vec<Outline>,
    /// Every part, back to front.
    pub parts: Vec<Part>,
    /// From the back of the rearmost part to the front of the frontmost.
    pub depth: i32,
    /// The front face of the front layer (where a viewer's eye lands).
    pub front: i32,
}

/// The real gap between spaced layers: whole spacer discs of `thickness`.
#[must_use]
pub fn real_gap(piece: &Piece, thickness: i32) -> i32 {
    match piece.assembly {
        Assembly::Spaced { gap } if piece.layers.len() > 1 && thickness > 0 => {
            let per = (gap.get() + thickness - 1) / thickness;
            per * thickness
        }
        _ => 0,
    }
}

/// The piece's outline grown by `by` (negative shrinks), as material.
fn grown(piece: &Piece, by: i32) -> Option<Vec<Shape>> {
    let c = crate::pipeline::outline_contour(&piece.outline)?;
    let mut o = flatten(&c, crate::pipeline::TOL_FULL);
    if area2(&o) < 0 {
        o.reverse();
    }
    offset(&[vec![o]], by, crate::pipeline::TOL_FULL).ok()
}

/// The scene for `piece` cut from stock `thickness` µm thick (sheets of
/// `stock`, which decides whether the frame fits).
#[must_use]
pub fn scene(piece: &Piece, thickness: i32, stock: (i32, i32)) -> Scene {
    let t = thickness.max(1);
    let n = piece.layers.len();
    let gap = real_gap(piece, t);
    let mut outlines: Vec<Outline> = (0..n).map(Outline::Layer).collect();
    let mut parts = Vec::new();
    let mut back = 0;
    // Backlit: the diffuser (3 mm acrylic) on spacer stacks behind.
    if piece.make.backlit {
        let per = (DIFFUSER_GAP + t - 1) / t;
        let disc = outlines.len();
        outlines.push(Outline::Shapes(spacer_shape()));
        for c in spacer_centres(&piece.outline) {
            for k in 0..per {
                parts.push(Part {
                    role: Role::Spacer,
                    outline: disc,
                    at: (c.x, c.y),
                    z: -(k + 1) * t,
                    thick: t,
                });
            }
        }
        if let Some(d) = grown(piece, 0) {
            let i = outlines.len();
            outlines.push(Outline::Shapes(d));
            parts.push(Part {
                role: Role::Diffuser,
                outline: i,
                at: (0, 0),
                z: -per * t - 3_000,
                thick: 3_000,
            });
            back = -per * t - 3_000;
        }
    }
    for i in 0..n {
        let z = i32::try_from(i).unwrap_or(0) * (t + gap);
        parts.push(Part {
            role: Role::Layer(i),
            outline: i,
            at: (0, 0),
            z,
            thick: t,
        });
    }
    // Spacer stacks in every gap.
    if gap > 0 && n > 1 {
        let disc = outlines.len();
        outlines.push(Outline::Shapes(spacer_shape()));
        for g in 0..n - 1 {
            let z0 = i32::try_from(g).unwrap_or(0) * (t + gap) + t;
            for c in spacer_centres(&piece.outline) {
                for k in 0..gap / t {
                    parts.push(Part {
                        role: Role::Spacer,
                        outline: disc,
                        at: (c.x, c.y),
                        z: z0 + k * t,
                        thick: t,
                    });
                }
            }
        }
    }
    let n32 = i32::try_from(n).unwrap_or(0);
    let front = n32 * t + (n32 - 1).max(0) * gap;
    let mut top = front;
    // The frame: rings from the back to the stack's depth, the lip on top,
    // the back panel behind.
    if let Some(extra) = frame_rings(piece, stock, t) {
        let rings = n + extra;
        if let (Some(outer), Some(slot), Some(window)) = (
            grown(piece, FENCE_WIDTH),
            grown(piece, 0),
            grown(piece, -FRAME_LIP),
        ) {
            let ring = boolean(&outer, &slot, Bool::Difference).unwrap_or_default();
            let lip = boolean(&outer, &window, Bool::Difference).unwrap_or_default();
            let (ri, li) = (outlines.len(), outlines.len() + 1);
            outlines.push(Outline::Shapes(ring));
            outlines.push(Outline::Shapes(lip));
            for k in 0..rings {
                parts.push(Part {
                    role: Role::FrameRing,
                    outline: ri,
                    at: (0, 0),
                    z: i32::try_from(k).unwrap_or(0) * t,
                    thick: t,
                });
            }
            let ring_top = i32::try_from(rings).unwrap_or(0) * t;
            parts.push(Part {
                role: Role::FrameLip,
                outline: li,
                at: (0, 0),
                z: ring_top,
                thick: t,
            });
            top = top.max(ring_top + t);
            if piece.make.frame_back {
                let bi = outlines.len();
                outlines.push(Outline::Shapes(outer));
                parts.push(Part {
                    role: Role::FrameBack,
                    outline: bi,
                    at: (0, 0),
                    z: -t,
                    thick: t,
                });
                back = back.min(-t);
            }
        }
    }
    Scene {
        outlines,
        parts,
        depth: top - back,
        front,
    }
}

/// The scene as slabs to draw: each distinct (outline, thickness) meshed
/// and extruded once, with its back face at z = 0, and every part placed.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// The slabs.
    pub slabs: Vec<ll_mesh::Slab>,
    /// Every part: its slab, its offset (mm; z its back face), its role.
    pub parts: Vec<(usize, [f32; 3], Role)>,
}

/// `scene`'s parts as slabs, the art layers from `layer_meshes` (their
/// evaluated meshes; a missing one is left out).
#[must_use]
pub fn drawn(scene: &Scene, layer_meshes: &[Option<&ll_mesh::Mesh2D>]) -> Drawn {
    let mut out = Drawn::default();
    let mut made = std::collections::BTreeMap::<(usize, i32), usize>::new();
    #[expect(clippy::cast_precision_loss, reason = "µm to mm, well within f32")]
    let mm = |v: i32| v as f32 / 1_000.0;
    for part in &scene.parts {
        let key = (part.outline, part.thick);
        let slab = if let Some(&k) = made.get(&key) {
            k
        } else {
            let mesh = match &scene.outlines[part.outline] {
                Outline::Layer(i) => match layer_meshes.get(*i).copied().flatten() {
                    Some(m) => m.clone(),
                    None => continue,
                },
                Outline::Shapes(s) => ll_mesh::triangulate(s),
            };
            out.slabs.push(ll_mesh::extrude(&mesh, 0.0, mm(part.thick)));
            made.insert(key, out.slabs.len() - 1);
            out.slabs.len() - 1
        };
        // The layer plane's y points down (as in the cut files); the slabs'
        // y points up.
        out.parts
            .push((slab, [mm(part.at.0), -mm(part.at.1), mm(part.z)], part.role));
    }
    out
}

/// A spacer disc at the origin, as material.
fn spacer_shape() -> Vec<Shape> {
    let mut ring = flatten(
        &spacer_disc(ll_core::geom::Point::new(0, 0)),
        crate::pipeline::TOL_FULL,
    );
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![vec![ring]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;

    fn piece(n: u32, assembly: Assembly) -> Piece {
        let mut p = ll_gen::recipe::mandala_piece(n, 200_000, 6_000, ll_gen::recipe::Wood::PLY);
        p.assembly = assembly;
        p
    }

    #[test]
    fn the_stack_is_its_measured_thicknesses_plus_real_gaps() {
        // 7 spaced layers of 3.1 mm on 6 mm gaps: each gap is 2 discs,
        // 6.2 mm, so 7 × 3.1 + 6 × 6.2 = 58.9 mm (PLAN §13.7: ±0.1 mm).
        let gap = Um::new_checked(6_000).unwrap();
        let p = piece(7, Assembly::Spaced { gap });
        assert_eq!(real_gap(&p, 3_100), 6_200);
        let s = scene(&p, 3_100, (304_800, 304_800));
        assert_eq!(s.depth, 58_900);
        assert_eq!(s.front, 58_900);
        // The front layer's back face sits at 6 × (3.1 + 6.2) mm.
        let front = s.parts.iter().find(|q| q.role == Role::Layer(6)).unwrap();
        assert_eq!(front.z, 6 * 9_300);
        // 6 gaps × 4 stacks × 2 discs, each on the one below.
        let spacers: Vec<&Part> = s.parts.iter().filter(|q| q.role == Role::Spacer).collect();
        assert_eq!(spacers.len(), 6 * 4 * 2);
        assert!(
            spacers
                .iter()
                .all(|q| q.thick == 3_100 && (q.z - 3_100) % 9_300 % 3_100 == 0)
        );
        // Glued: thicknesses only.
        let g = scene(&piece(5, Assembly::Glued), 3_000, (304_800, 304_800));
        assert_eq!((g.depth, g.parts.len()), (15_000, 5));
    }

    #[test]
    fn a_frame_and_a_backlit_diffuser_join_the_stack() {
        let gap = Um::new_checked(6_000).unwrap();
        let mut p = piece(3, Assembly::Spaced { gap });
        p.make.frame = true;
        p.make.frame_back = true;
        let s = scene(&p, 3_000, (304_800, 304_800));
        let n = |r: Role| s.parts.iter().filter(|q| q.role == r).count();
        // 3 layers + 2 gaps of 6 mm = 21 mm: 7 rings, the lip, the back.
        assert_eq!(
            (n(Role::FrameRing), n(Role::FrameLip), n(Role::FrameBack)),
            (7, 1, 1)
        );
        assert_eq!(s.depth, 3_000 + 21_000 + 3_000);
        let mut b = piece(3, Assembly::Spaced { gap });
        b.make.backlit = true;
        let s = scene(&b, 3_000, (304_800, 304_800));
        let d = s.parts.iter().find(|q| q.role == Role::Diffuser).unwrap();
        // 6 discs of 3 mm reach the 18 mm gap; the diffuser behind them.
        assert_eq!(d.z, -18_000 - 3_000);
        assert_eq!(s.depth, 21_000 + 21_000);
    }

    #[test]
    fn the_scene_becomes_slabs_meshed_once() {
        let gap = Um::new_checked(6_000).unwrap();
        let p = piece(3, Assembly::Spaced { gap });
        let s = scene(&p, 3_000, (304_800, 304_800));
        // Stand-in layer meshes: a 10 mm square each.
        let sq = ll_mesh::Mesh2D {
            vertices: vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let d = drawn(&s, &[Some(&sq), Some(&sq), None]);
        // Two layers drawn (the third has no mesh), 2 gaps × 4 × 2 spacers.
        let layers = d
            .parts
            .iter()
            .filter(|q| matches!(q.2, Role::Layer(_)))
            .count();
        assert_eq!(layers, 2);
        assert_eq!(d.parts.iter().filter(|q| q.2 == Role::Spacer).count(), 16);
        // One slab per layer drawn and one spacer disc for all 16.
        assert_eq!(d.slabs.len(), 3);
        // The second layer's back face at 3 + 6 mm.
        let second = d.parts.iter().find(|q| q.2 == Role::Layer(1)).unwrap();
        assert!((second.1[2] - 9.0).abs() < 1e-6);
    }
}
