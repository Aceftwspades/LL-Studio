//! The frame back's printed keyhole insert (PLAN §9.2, M4): one PETG part
//! glued inside the back panel's scored rectangle, in place of the two
//! laser hanger plates.

use ll_mesh::solid::Solid;
use ll_model::join::{Stuff, adhesive, adhesive_note};
use ll_model::project::Piece;
use ll_print::printer::{PETG_HF_BLACK, X2D};

/// The insert's glue: PETG to the ply panel (PLAN §9.2's join matrix).
pub const GLUE: &str = "epoxy or CA";

/// The back panel's assembly step with the printed insert.
#[must_use]
pub fn glue_step() -> String {
    format!(
        "Then glue the back panel onto the back ring, scored face out (it's cut mirrored, so it matches the frame once turned over) and its scored rectangle at the top. Glue the printed keyhole insert inside the rectangle with {} ({}), its flat face to the panel, keyhole out and the slot rising from the round hole. Hang it on a nail or screw whose head goes through the round hole and slides up the slot.",
        adhesive(Stuff::Petg, Stuff::Wood),
        adhesive_note(Stuff::Petg, Stuff::Wood).unwrap_or("")
    )
}

/// Whether `piece`'s hanger is printed: a frame's back panel is on and
/// the printed insert asked for. (The panel itself must be made, which
/// `export::back_panel` says.)
#[must_use]
pub fn keyhole_printed(piece: &Piece) -> bool {
    (piece.make.frame || piece.make.printed_frame)
        && piece.make.frame_back
        && piece.make.printed_keyhole
}

/// The seconds to print the keyhole insert `solid` (our estimate).
#[must_use]
pub fn keyhole_seconds(solid: &Solid) -> f64 {
    ll_print::estimate::plate_time(
        &[(solid, 1)],
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    )
}

/// The keyhole insert's solid, its 3MF (in the middle of the X2D's plate,
/// PETG HF Black) and its filament estimate in words.
///
/// # Errors
/// Only if meshing fails (a bug).
pub fn keyhole_insert() -> Result<(Solid, Vec<u8>, String), String> {
    let solid = ll_print::keyhole::insert()?;
    let (lo, hi) = solid.bounds();
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: "keyhole insert".to_owned(),
        solid: &solid,
        material: PETG_HF_BLACK.name.to_string(),
        colour: PETG_HF_BLACK.colour,
        at: [
            (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
            0,
        ],
    }])
    .map_err(|e| e.to_string())?;
    let e = ll_print::estimate::filament(&solid, 1, ll_print::estimate::STRUCTURAL, &PETG_HF_BLACK);
    let t = keyhole_seconds(&solid);
    let words = format!(
        "about {:.0} g ({:.1} m) of {}, {}, an estimate",
        e.grams,
        e.metres,
        PETG_HF_BLACK.name,
        ll_print::estimate::time_words(t)
    );
    Ok((solid, bytes, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glue_is_the_join_matrixs() {
        assert_eq!(GLUE, adhesive(Stuff::Petg, Stuff::Wood));
        assert!(glue_step().contains("with epoxy or CA (wood glue"));
    }

    #[test]
    fn the_insert_sits_on_the_plate_in_petg() {
        let (solid, bytes, words) = keyhole_insert().unwrap();
        assert!(solid.is_closed());
        assert_eq!(&bytes[..2], b"PK");
        assert!(words.contains("PETG"), "{words}");
        // 50 × 30 × 6 mm less the keyhole, about 8.5 cm³ of shells and
        // infill: a few grams.
        let g: f64 = words
            .split_whitespace()
            .nth(1)
            .and_then(|w| w.parse().ok())
            .unwrap();
        assert!((2.0..=10.0).contains(&g), "{words}");
    }
}
