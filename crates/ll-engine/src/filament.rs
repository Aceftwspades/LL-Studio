//! Which filament a piece's printed parts are printed in (PLAN §9.2's
//! catalogue): the structural parts (edge combs, printed frame, jig
//! corners) in the piece's pick, else Bambu PLA Basic Black.

use std::borrow::Cow;

use ll_model::project::Piece;
use ll_print::printer::{Filament, PLA_BASIC_BLACK};

/// The filament `piece`'s structural printed parts are printed in.
#[must_use]
pub fn structural(piece: &Piece) -> Filament {
    piece
        .make
        .print_filament
        .as_ref()
        .map_or(PLA_BASIC_BLACK, |f| Filament {
            name: Cow::Owned(f.name.clone()),
            kind: Cow::Owned(f.kind.clone()),
            line: Cow::Owned(f.line.clone()),
            colour: f.colour,
            density: f.density,
        })
}

/// `f` as the piece records it.
#[must_use]
pub fn record(f: &Filament) -> ll_model::project::PrintFilament {
    ll_model::project::PrintFilament {
        name: f.name.to_string(),
        line: f.line.to_string(),
        kind: f.kind.to_string(),
        colour: f.colour,
        density: f.density,
    }
}
