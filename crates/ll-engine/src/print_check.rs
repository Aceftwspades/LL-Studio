//! The print check (PLAN §9.2, "print DFM") for printed parts whose
//! shape comes from the piece: `ll_print::dfm` over their slabs, with the
//! places it finds given on the design.

use ll_mesh::solid::SlabSpec;
use ll_print::dfm::{X2D_04, check_slabs, words};

/// The print check of `part`'s slabs (plate coordinates, y up, in the
/// design's place) in a sentence, or `None` when it passes.
///
/// # Errors
/// When an offset leaves the working range (a bug).
pub fn sentence(part: &str, slabs: &[SlabSpec]) -> Result<Option<String>, String> {
    let mut issues = check_slabs(slabs, X2D_04).map_err(|e| e.to_string())?;
    // The plate's y runs up; the design's down.
    for i in &mut issues {
        i.at.y = -i.at.y;
    }
    Ok(words(part, &issues, X2D_04, "on the design"))
}
