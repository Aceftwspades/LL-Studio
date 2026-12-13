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
/// `thickness` µm a disc, and with a light board 4 more reaching its
/// distance behind the diffuser.
pub fn diffuser_spacers(piece: &Piece, thickness: i32) -> usize {
    if !piece.make.backlit || thickness <= 0 {
        return 0;
    }
    let stacks = |gap: i32| 4 * usize::try_from((gap + thickness - 1) / thickness).unwrap_or(0);
    // With a light board, 4 more stacks hold it its distance behind.
    stacks(DIFFUSER_GAP) + crate::backlight::of(piece).map_or(0, |m| stacks(m.distance))
}

/// Room left round a printed part on the bed, µm.
const BED_MARGIN: i32 = 5_000;

/// Whether `piece`'s diffuser is printed: backlit, printed asked for, and
/// the outline fits the printer's bed with a margin.
pub fn diffuser_printed(piece: &Piece) -> bool {
    let (w, h) = piece.outline.size();
    let bed = ll_print::printer::X2D.bed;
    piece.make.backlit
        && piece.make.printed_diffuser
        && w <= bed.0 - 2 * BED_MARGIN
        && h <= bed.1 - 2 * BED_MARGIN
}

/// The diffuser's thickness in the stack, µm: the printed panel's (its
/// recorded thickness from the coupon, 0.4–2 mm, else
/// `ll_print::diffuser::THICKNESS`), or 3 mm acrylic.
pub fn diffuser_thickness(piece: &Piece) -> i32 {
    if diffuser_printed(piece) {
        piece
            .make
            .diffuser_um
            .filter(|t| (400..=2_000).contains(t))
            .unwrap_or(ll_print::diffuser::THICKNESS)
    } else {
        3_000
    }
}

/// The print check of `piece`'s printed diffuser, or `None` when it
/// passes (or the diffuser isn't printed).
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn diffuser_check(piece: &Piece) -> Result<Option<String>, String> {
    if !diffuser_printed(piece) {
        return Ok(None);
    }
    let slabs = [ll_mesh::solid::SlabSpec {
        shapes: vec![crate::frame_print::plate_outline(piece)?],
        z0: 0,
        z1: diffuser_thickness(piece),
    }];
    crate::print_check::sentence("printed diffuser", &slabs)
}

/// The seconds to print the diffuser `solid` (our estimate).
#[must_use]
pub fn diffuser_seconds(solid: &ll_mesh::solid::Solid) -> f64 {
    ll_print::estimate::plate_time(
        &[(solid, 1)],
        ll_print::diffuser::SOLID,
        ll_print::estimate::X2D_STANDARD,
    )
}

/// The printed diffuser: the outline, flat, [`diffuser_thickness`] thick, with its 3MF (in the middle of the X2D's plate, Jade White) and
/// filament estimate in words.
///
/// # Errors
/// When the diffuser isn't printed for this piece, or meshing fails.
pub fn printed_diffuser(piece: &Piece) -> Result<(ll_mesh::solid::Solid, Vec<u8>, String), String> {
    if !diffuser_printed(piece) {
        return Err("the diffuser isn't printed for this piece".to_owned());
    }
    let outline = crate::frame_print::plate_outline(piece)?;
    let solid = ll_print::diffuser::panel(vec![outline], diffuser_thickness(piece))
        .map_err(|e| e.to_string())?;
    let white = ll_print::printer::PLA_BASIC_JADE_WHITE;
    let bed = ll_print::printer::X2D.bed;
    let (lo, hi) = solid.bounds();
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: "diffuser".to_owned(),
        solid: &solid,
        material: white.name.to_string(),
        colour: white.colour,
        at: [
            (bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
            0,
        ],
    }])
    .map_err(|e| e.to_string())?;
    let e = ll_print::estimate::filament(&solid, 1, ll_print::diffuser::SOLID, &white);
    let t = diffuser_seconds(&solid);
    let words = format!(
        "about {:.0} g ({:.1} m) of {}, {}, an estimate",
        e.grams,
        e.metres,
        white.name,
        ll_print::estimate::time_words(t)
    );
    Ok((solid, bytes, words))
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
    fn a_diffuser_is_printed_where_it_fits_the_bed() {
        use crate::export::{assembly_steps, bom};
        let mut p = mandala_piece(4, 200_000, 6_000, Wood::PLY);
        ll_gen::recipe::backlit(&mut p);
        p.make.printed_diffuser = true;
        assert!(diffuser_printed(&p));
        let (solid, bytes, words) = printed_diffuser(&p).unwrap();
        assert!(solid.is_closed() && bytes.starts_with(b"PK"));
        // A 200 mm disc 0.8 mm thick: π × 100² × 0.8 mm³ ≈ 25.1 cm³, 32 g
        // at PLA Basic's 1.26 g/cm³.
        let (lo, hi) = solid.bounds();
        assert_eq!((hi[0] - lo[0], hi[2]), (200_000, 800));
        assert!(words.starts_with("about 32 g"), "{words}");
        let lines =
            ll_export::bom::text(&bom(&p, &[], (304_800, 304_800), 3_000, "ply")).join("\n");
        assert!(
            lines.contains("Print: 1 × diffuser, Bambu PLA Basic Jade White, 0.8 mm"),
            "{lines}"
        );
        assert!(!lines.contains("acrylic"), "{lines}");
        let steps = assembly_steps(&p, 1, (304_800, 304_800), 3_000).join("\n");
        assert!(
            steps.contains("the printed diffuser (diffuser.3mf"),
            "{steps}"
        );
        // The scene stands the thin panel behind the spacer stacks.
        let s = crate::scene::scene(&p, 3_000, (304_800, 304_800));
        let d = s
            .parts
            .iter()
            .find(|q| q.role == crate::scene::Role::Diffuser)
            .unwrap();
        assert_eq!((d.z, d.thick), (-18_000 - 800, 800));
        // The thickness picked off the coupon is used everywhere: the
        // printed panel, the scene, the steps. Out of range, the default.
        let mut q = p.clone();
        q.make.diffuser_um = Some(600);
        assert_eq!(diffuser_thickness(&q), 600);
        let (solid, _, _) = printed_diffuser(&q).unwrap();
        assert_eq!(solid.bounds().1[2], 600);
        let s = crate::scene::scene(&q, 3_000, (304_800, 304_800));
        let d = s
            .parts
            .iter()
            .find(|x| x.role == crate::scene::Role::Diffuser)
            .unwrap();
        assert_eq!(d.thick, 600);
        assert!(
            assembly_steps(&q, 1, (304_800, 304_800), 3_000)
                .join("\n")
                .contains("0.6 mm of white PLA")
        );
        q.make.diffuser_um = Some(5_000);
        assert_eq!(diffuser_thickness(&q), 800);
        // 260 mm is too big for the X2D's 256 mm bed: acrylic it is.
        let mut big = mandala_piece(4, 260_000, 6_000, Wood::PLY);
        ll_gen::recipe::backlit(&mut big);
        big.make.printed_diffuser = true;
        assert!(!diffuser_printed(&big) && printed_diffuser(&big).is_err());
        let lines =
            ll_export::bom::text(&bom(&big, &[], (304_800, 304_800), 3_000, "ply")).join("\n");
        assert!(lines.contains("opal (white) acrylic"), "{lines}");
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

    #[test]
    fn a_round_diffuser_passes_the_print_check_and_a_spiky_star_does_not() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        ll_gen::recipe::backlit(&mut p);
        p.make.printed_diffuser = true;
        assert!(diffuser_printed(&p));
        assert_eq!(diffuser_check(&p), Ok(None));
        // An 8-point star, its points about 21° sharp.
        let points: Vec<(i32, i32)> = (0..16)
            .map(|k| {
                let a = f64::from(k) * core::f64::consts::PI / 8.0;
                let r = if k % 2 == 0 { 60_000.0 } else { 20_000.0 };
                #[expect(clippy::cast_possible_truncation, reason = "µm, within ±60 mm")]
                let pt = ((r * libm::cos(a)) as i32, (r * libm::sin(a)) as i32);
                pt
            })
            .collect();
        p.outline = ll_model::project::Outline::Silhouette {
            w: ll_model::units::Um::new_checked(120_000).unwrap(),
            h: ll_model::units::Um::new_checked(120_000).unwrap(),
            frame: ll_model::units::Um::new_checked(4_000).unwrap(),
            points: std::sync::Arc::new(points),
            regions: std::sync::Arc::new(Vec::new()),
        };
        let w = diffuser_check(&p).unwrap().unwrap();
        assert!(w.contains("8 places thinner than 0.84 mm"), "{w}");
    }
}
