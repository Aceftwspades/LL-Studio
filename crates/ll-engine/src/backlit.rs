//! Backlit mode (PLAN §5.0, M2b): the piece has no solid back, a diffuser
//! sheet stands behind it and light comes through. The **through-light
//! set** is where light passes straight through every layer: the openings
//! of all layers intersected. A piece whose through-light is under 5% of
//! its window looks dark when lit.

use crate::pipeline::{Evaluation, TOL_FULL, outline_contour};
use ll_core::flatten::{area2, flatten};
use ll_core::ops::{Bool, Shape, boolean, offset, total_area2};
use ll_model::project::Piece;

/// The diffuser stands this far behind the back layer, µm (PLAN §5.4:
/// about 1.5–2× an LED pitch of 10 mm).
pub const DIFFUSER_GAP: i32 = 18_000;

/// Below this share of the window lit through, the piece looks dark.
pub const DARK_SHARE: f64 = 0.05;

/// The window the share is taken of: the outline inset by the rim, µm.
pub const WINDOW_INSET: i32 = 18_000;

/// The through-light set of an evaluated piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThroughLight {
    /// Where light passes straight through every layer (layer coordinates).
    pub region: Vec<Shape>,
    /// Its area, µm².
    pub area: i64,
    /// The window's area, µm².
    pub window: i64,
}

impl ThroughLight {
    /// The share of the window lit through, 0–1.
    pub fn share(&self) -> f64 {
        if self.window <= 0 {
            return 0.0;
        }
        #[expect(clippy::cast_precision_loss, reason = "a ratio")]
        let s = self.area as f64 / self.window as f64;
        s
    }

    /// Under [`DARK_SHARE`]: the piece looks dark when lit.
    pub fn dark(&self) -> bool {
        self.share() < DARK_SHARE
    }
}

/// The through-light set: the outline minus each layer's material, all
/// intersected. `None` for an outline that can't be drawn or no layers.
pub fn through_light(piece: &Piece, eval: &Evaluation) -> Option<ThroughLight> {
    let c = outline_contour(&piece.outline)?;
    let mut ring = flatten(&c, TOL_FULL);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    let body: Vec<Shape> = vec![vec![ring]];
    let mut open = body.clone();
    if eval.layers.is_empty() {
        return None;
    }
    for l in &eval.layers {
        let holes = boolean(&body, &l.written.written().material, Bool::Difference).ok()?;
        open = boolean(&open, &holes, Bool::Intersect).ok()?;
    }
    let window = offset(&body, -WINDOW_INSET, TOL_FULL).ok()?;
    Some(ThroughLight {
        area: total_area2(&open) / 2,
        window: total_area2(&window) / 2,
        region: open,
    })
}

/// Spacer discs for the diffuser: 4 stacks reaching [`DIFFUSER_GAP`] at
/// `thickness` µm a disc.
pub fn diffuser_spacers(piece: &Piece, thickness: i32) -> usize {
    if !piece.make.backlit || thickness <= 0 {
        return 0;
    }
    4 * usize::try_from((DIFFUSER_GAP + thickness - 1) / thickness).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::profiles;
    use ll_gen::recipe::{Wood, mandala_piece};

    #[test]
    fn a_backlit_mandala_loses_its_back_and_lets_light_through() {
        let mut p = mandala_piece(5, 200_000, 6_000, Wood::PLY);
        let back = p.layers[1].bands.clone();
        ll_gen::recipe::backlit(&mut p);
        assert!(p.make.backlit);
        assert_eq!(p.layers.len(), 4);
        assert_eq!(p.layers[0].bands, back);
        assert_eq!(p.layers[0].role, ll_model::project::LayerRole::Back);
        let e = Evaluator::new(1 << 30)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        let t = through_light(&p, &e).unwrap();
        assert!(t.area > 0 && t.area < t.window, "{t:?}");
        assert!(!t.dark(), "{}", t.share());
        // Light passes only where every layer is open: never more than the
        // front's own openings.
        let front = through_light(
            &Piece {
                layers: vec![p.layers[3].clone()],
                ..p.clone()
            },
            &Evaluation {
                layers: vec![e.layers[3].clone()],
                ..e.clone()
            },
        )
        .unwrap();
        assert!(t.area <= front.area);
        // 4 stacks reaching 18 mm of 3 mm discs.
        assert_eq!(diffuser_spacers(&p, 3_000), 24);
        let mut off = p.clone();
        off.make.backlit = false;
        assert_eq!(diffuser_spacers(&off, 3_000), 0);
        // A 2-layer piece keeps both layers.
        let mut two = mandala_piece(2, 200_000, 6_000, Wood::PLY);
        ll_gen::recipe::backlit(&mut two);
        assert_eq!(two.layers.len(), 2);
    }

    #[test]
    fn a_solid_layer_makes_a_dark_piece() {
        let t = ThroughLight {
            region: Vec::new(),
            area: 4,
            window: 100,
        };
        assert!(t.dark());
        assert!(
            !ThroughLight {
                area: 5,
                ..t.clone()
            }
            .dark()
        );
        assert!(ThroughLight { window: 0, ..t }.dark());
    }
}
