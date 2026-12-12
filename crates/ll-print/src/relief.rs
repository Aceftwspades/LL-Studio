//! **Monolithic colour relief** (PLAN §9 M8): a layered piece printed in
//! one go, face up, one colour per layer.
//!
//! - **Bands:** band k (0 the back) is printed from k·t to (k + 1)·t and
//!   is the union of layer k and every layer in front of it
//!   (M_k ∪ M_{k+1} ∪ … ∪ M_N): the wood the layers in front stand on is
//!   filled in under them, so nothing overhangs and the piece is one solid.
//! - **Colour:** each band is a part of its own; a slicer gives each its
//!   filament, so a print changes filament only at band boundaries: N − 1
//!   swaps for N layers, each a small purge.
//! - **First layer:** the bottom band gets the combs' first-layer relief
//!   (the bottom 0.3 mm set in), so elephant's foot doesn't flare the
//!   outline.

use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// Arc tolerance for the relief's offsets, µm.
const TOL: i32 = 10;

/// The relief's bands, back first: one solid per layer, `thickness` µm
/// each, stacked from z = 0. `layers` are each layer's material, back
/// first, in one frame.
///
/// # Errors
/// A geometry failure, or a layer with nothing in it.
pub fn bands(layers: &[Vec<Shape>], thickness: i32) -> Result<Vec<Solid>, String> {
    let t = thickness.max(200);
    let relief = crate::comb::RELIEF;
    let mut out = Vec::with_capacity(layers.len());
    // From the front back, so each band adds its layer to those in front.
    let mut above: Vec<Shape> = Vec::new();
    let mut unions = Vec::with_capacity(layers.len());
    for l in layers.iter().rev() {
        above = boolean(&above, l, Bool::Union).map_err(|e| e.to_string())?;
        unions.push(above.clone());
    }
    unions.reverse();
    for (k, shapes) in unions.into_iter().enumerate() {
        if shapes.is_empty() {
            return Err(format!("layer {} has nothing in it", k + 1));
        }
        let z0 = i32::try_from(k).map_err(|e| e.to_string())? * t;
        let slabs = if k == 0 {
            vec![
                SlabSpec {
                    shapes: offset(&shapes, -relief.1, TOL).map_err(|e| e.to_string())?,
                    z0,
                    z1: z0 + relief.0,
                },
                SlabSpec {
                    shapes,
                    z0: z0 + relief.0,
                    z1: z0 + t,
                },
            ]
        } else {
            vec![SlabSpec {
                shapes,
                z0,
                z1: z0 + t,
            }]
        };
        out.push(slab_stack(&slabs).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    fn square(c: i32, s: i32) -> Shape {
        vec![
            [
                (c - s, c - s),
                (c + s, c - s),
                (c + s, c + s),
                (c - s, c + s),
            ]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        ]
    }

    #[test]
    fn each_band_holds_up_every_layer_in_front() {
        // A back plate with a hole, a smaller middle, a front square over
        // the back's hole: the back band fills the hole, being under the
        // front.
        let back = boolean(&[square(0, 50_000)], &[square(0, 10_000)], Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        let mid = vec![square(0, 30_000)];
        let front = vec![square(0, 12_000)];
        let b = bands(&[back, mid, front], 3_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(b.len(), 3);
        for (k, s) in (0..).zip(&b) {
            assert!(s.is_watertight(), "band {k}");
            let (lo, hi) = s.bounds();
            assert_eq!((lo[2], hi[2]), (3_000 * k, 3_000 * (k + 1)));
        }
        // The back band is the whole back plate, its hole filled by the
        // layers in front (bar the first layer's relief).
        let v = |s: &Solid| s.volume6() / 6;
        let full = 100_000_i128 * 100_000 * 3_000;
        assert!((v(&b[0]) - full).abs() < full / 100, "{}", v(&b[0]));
        assert_eq!(v(&b[1]), 60_000_i128 * 60_000 * 3_000);
        assert_eq!(v(&b[2]), 24_000_i128 * 24_000 * 3_000);
    }
}
