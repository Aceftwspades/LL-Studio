//! The printed frame (PLAN §9.2, M4): for a stacked piece small enough
//! for the printer's bed, the stacked-ring frame's shape printed in one
//! piece (`ll_print::frame`), lip and walls, instead of a ring cut around
//! every layer.

use crate::pipeline::{TOL_FULL, outline_contour};
use ll_core::flatten::{area2, flatten};
use ll_mesh::solid::Solid;
use ll_model::join::{Stuff, adhesive};
use ll_model::project::{Assembly, Piece};
use ll_print::printer::{PLA_BASIC_BLACK, X2D};

/// Room left round a printed part on the bed, µm.
const BED_MARGIN: i32 = 5_000;

/// Whether the frame for `piece` fits the X2D's bed.
#[must_use]
pub fn fits(piece: &Piece) -> bool {
    let (w, h) = piece.outline.size();
    let room = X2D.bed.0.min(X2D.bed.1) - 2 * BED_MARGIN;
    ll_print::frame::across(w) <= room && ll_print::frame::across(h) <= room
}

/// Whether `piece` gets the printed frame: asked for, stacked, not with
/// the laser frame, combs (they stand where the frame goes) or a backlit
/// diffuser behind, and small enough for the bed.
#[must_use]
pub fn frame_printed(piece: &Piece) -> bool {
    piece.make.printed_frame
        && !piece.make.frame
        && !piece.make.combs
        && !piece.make.backlit
        && piece.layers.len() > 1
        && fits(piece)
}

/// The stack's depth, µm: every layer and every gap.
#[must_use]
pub fn depth(piece: &Piece, thickness: i32) -> i32 {
    let n = i32::try_from(piece.layers.len()).unwrap_or(0);
    let gap = match piece.assembly {
        Assembly::Spaced { gap } => gap.get(),
        Assembly::Glued => 0,
    };
    n * thickness + (n - 1).max(0) * gap
}

/// The piece's outline on the plate: y up, one positive ring.
///
/// # Errors
/// When the outline can't be drawn.
pub fn plate_outline(piece: &Piece) -> Result<ll_core::ops::Shape, String> {
    let c = outline_contour(&piece.outline).ok_or("the outline can't be drawn")?;
    // Cut-file y runs down; the plate's runs up.
    let mut ring: Vec<_> = flatten(&c, TOL_FULL)
        .into_iter()
        .map(|p| ll_core::geom::Point::new(p.x, -p.y))
        .collect();
    if area2(&ring) < 0 {
        ring.reverse();
    }
    Ok(vec![ring])
}

/// The print check of `piece`'s printed frame, or `None` when it passes
/// (or there's no printed frame).
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn print_check(piece: &Piece, thickness: i32) -> Result<Option<String>, String> {
    if !frame_printed(piece) {
        return Ok(None);
    }
    let slabs = ll_print::frame::slabs(&[plate_outline(piece)?], depth(piece, thickness))?;
    crate::print_check::sentence("printed frame", &slabs)
}

/// The printed frame's solid, its 3MF (in the middle of the X2D's plate,
/// PLA Basic Black) and its filament and time in words.
///
/// # Errors
/// When the piece doesn't get a printed frame, or meshing fails.
pub fn printed_frame(piece: &Piece, thickness: i32) -> Result<(Solid, Vec<u8>, String), String> {
    if !frame_printed(piece) {
        return Err("this piece doesn't get a printed frame".to_owned());
    }
    let solid = ll_print::frame::frame(&[plate_outline(piece)?], depth(piece, thickness))?;
    let (lo, hi) = solid.bounds();
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: "frame".to_owned(),
        solid: &solid,
        material: PLA_BASIC_BLACK.name.to_owned(),
        colour: PLA_BASIC_BLACK.colour,
        at: [
            (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
            0,
        ],
    }])
    .map_err(|e| e.to_string())?;
    let e =
        ll_print::estimate::filament(&solid, 1, ll_print::estimate::STRUCTURAL, PLA_BASIC_BLACK);
    let t = ll_print::estimate::plate_time(
        &[(&solid, 1)],
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    );
    let words = format!(
        "about {:.0} g ({:.1} m) of {}, {}, an estimate",
        e.grams,
        e.metres,
        PLA_BASIC_BLACK.name,
        ll_print::estimate::time_words(t)
    );
    Ok((solid, bytes, words))
}

/// The assembly step for the printed frame.
#[must_use]
pub fn step(piece: &Piece, thickness: i32) -> String {
    format!(
        "Frame (printed, frame.3mf: print it front face down, no supports): lay it face down, drop the finished stack in from the back, front layer first, so the front layer's rim rests on the 3 mm lip, and fix the back layer's edge to the walls with a few dots of {} (wood glue can't grip the print). The walls are {} mm deep, the stack's depth. Hang it from the back layer's hang hole.",
        adhesive(Stuff::Pla, Stuff::Wood),
        ll_export::svg::write::mm(depth(piece, thickness))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};

    #[test]
    fn a_small_stack_gets_a_frame_its_depth_and_a_big_one_none() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert!(frame_printed(&p));
        // 3 layers of 3 mm, 2 gaps of 6 mm.
        assert_eq!(depth(&p, 3_000), 21_000);
        let (solid, bytes, words) = printed_frame(&p, 3_000).unwrap();
        assert!(solid.is_closed());
        assert_eq!(solid.bounds().1[2], ll_print::frame::LIP + 21_000);
        assert!(bytes.starts_with(b"PK"));
        assert!(words.contains("min to print"), "{words}");
        assert!(step(&p, 3_000).contains("21 mm deep"));
        // The scene shows its walls through the stack and its lip in front.
        let s = crate::scene::scene(&p, 3_000, (304_800, 304_800));
        let f: Vec<_> = s
            .parts
            .iter()
            .filter(|q| q.role == crate::scene::Role::PrintedFrame)
            .collect();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].z, f[0].thick), (0, 21_000));
        assert_eq!((f[1].z, f[1].thick), (21_000, ll_print::frame::LIP));
        assert_eq!(s.depth, 21_000 + ll_print::frame::LIP);
        // 260 mm: 276.4 mm across, too big for the bed.
        let mut big = mandala_piece(3, 260_000, 6_000, Wood::PLY);
        big.make.printed_frame = true;
        assert!(!frame_printed(&big) && printed_frame(&big, 3_000).is_err());
        // Not with the laser frame or combs.
        p.make.frame = true;
        assert!(!frame_printed(&p));
        p.make.frame = false;
        p.make.combs = true;
        assert!(!frame_printed(&p));
    }

    #[test]
    fn a_round_frame_passes_the_print_check() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert_eq!(print_check(&p, 3_000), Ok(None));
        p.make.printed_frame = false;
        assert_eq!(print_check(&p, 3_000), Ok(None));
    }
}
