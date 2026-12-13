//! A layered piece as a **monolithic colour relief** (PLAN §9 M8): its
//! layers printed as one solid, face up, a band of colour per layer
//! ([`ll_print::relief`]), instead of cut from wood and spaced.
//!
//! - The bands come from each layer's written material, so the relief
//!   has every hole the cut piece has (the layers in front standing on
//!   the wood filled in under them).
//! - Seen from above as it hangs: the design's y runs down, the print's
//!   up, so the layers are mirrored top to bottom onto the plate and the
//!   relief comes off the bed the right way round.
//! - Colours run from dark at the back to light in front, so depth reads
//!   as shade; each band is named for its layer, for mapping filaments in
//!   the slicer.
//! - The whole relief must fit the X2D's bed.

use crate::pipeline::Evaluation;
use ll_core::geom::Point;
use ll_core::ops::Shape;
use ll_mesh::solid::Solid;
use ll_model::project::Piece;
use ll_print::printer::{Filament, X2D};
use std::borrow::Cow;

/// Room kept round the relief on the bed, µm.
const MARGIN: i32 = 5_000;

/// Each band's thickness, µm: the wood's, so the relief stands as deep as
/// the glued piece would.
#[must_use]
pub fn band_thickness(thickness: i32) -> i32 {
    thickness.clamp(1_000, 6_000)
}

/// Whether `piece` fits the X2D's bed as a relief.
#[must_use]
pub fn fits(piece: &Piece) -> bool {
    let (w, h) = piece.outline.size();
    w.max(h) <= X2D.bed.0.min(X2D.bed.1) - 2 * MARGIN
}

/// Band k of `n`'s filament: black at the back to white in front, greys
/// between (named for the layer: the slicer maps them to real spools).
#[must_use]
pub fn colour(k: usize, n: usize) -> Filament {
    let span = n.saturating_sub(1).max(1);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a shade in 0–255"
    )]
    #[expect(clippy::cast_precision_loss, reason = "a few layers")]
    let v = (40.0 + 200.0 * k as f64 / span as f64).round() as u8;
    Filament {
        name: Cow::Owned(format!("Layer {} (relief)", k + 1)),
        kind: Cow::Borrowed("PLA"),
        line: Cow::Borrowed("Bambu PLA Basic"),
        colour: [v, v, v, 0xFF],
        density: 1_260,
    }
}

/// The design's y down onto the plate's y up: mirrored top to bottom,
/// each ring's turn restored.
fn flip(shapes: &[Shape]) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|r| {
                    let mut q: Vec<Point> = r.iter().map(|p| Point::new(p.x, -p.y)).collect();
                    q.reverse();
                    q
                })
                .collect()
        })
        .collect()
}

/// The relief's bands (back first) and its 3MF, the bands parts of one
/// object centred on the bed, with a line of what it takes.
///
/// # Errors
/// If the piece is too big for the bed or the meshing fails.
pub fn relief(
    piece: &Piece,
    eval: &Evaluation,
    thickness: i32,
) -> Result<(Vec<Solid>, Vec<u8>, String), String> {
    if !fits(piece) {
        return Err(format!(
            "a relief must fit the {}'s bed ({} mm with a 5 mm margin)",
            X2D.name,
            (X2D.bed.0.min(X2D.bed.1) - 2 * MARGIN) / 1_000
        ));
    }
    let layers: Vec<Vec<Shape>> = eval
        .layers
        .iter()
        .map(|l| flip(&l.written.written().material))
        .collect();
    let t = band_thickness(thickness);
    let bands = ll_print::relief::bands(&layers, t)?;
    let n = bands.len();
    let filaments: Vec<Filament> = (0..n).map(|k| colour(k, n)).collect();
    let (lo, hi) = bands
        .first()
        .map_or(([0; 3], [0; 3]), ll_mesh::solid::Solid::bounds);
    let at = [
        (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
        (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
        0,
    ];
    let parts: Vec<ll_print::Part<'_>> = bands
        .iter()
        .zip(&filaments)
        .enumerate()
        .map(|(k, (solid, f))| ll_print::Part {
            name: format!("L{}_relief", k + 1),
            solid,
            material: f.name.to_string(),
            colour: f.colour,
            at,
        })
        .collect();
    let bytes =
        ll_print::threemf::three_mf_assembly("relief", &parts).map_err(|e| e.to_string())?;
    let grams: f64 = bands
        .iter()
        .zip(&filaments)
        .map(|(s, f)| ll_print::estimate::filament(s, 1, ll_print::estimate::STRUCTURAL, f).grams)
        .sum();
    let secs = print_seconds(&bands);
    let words = format!(
        "{n} bands of {} mm, one colour each ({} filament changes), about {grams:.0} g, {}, an estimate before purges",
        ll_export::svg::write::mm(t),
        n.saturating_sub(1),
        ll_print::estimate::time_words(secs)
    );
    Ok((bands, bytes, words))
}

/// The seconds to print `solids` on one plate (our estimate): a relief's
/// bands or a printed layer.
#[must_use]
pub fn print_seconds(solids: &[Solid]) -> f64 {
    let parts: Vec<(&Solid, u32)> = solids.iter().map(|s| (s, 1)).collect();
    ll_print::estimate::plate_time(
        &parts,
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    )
}

/// Layer `i` of `piece` printed as a plate (a mixed stack, PLAN M8):
/// its written material `thickness` µm deep (as thick as the wood, so it
/// fits the same combs and spacers), face up, the first 0.3 mm set in
/// against elephant's foot, in the layer's own filament, centred on the
/// bed; with a line of what it takes and any places the nozzle can't
/// print (walls under two lines, holes under 1 mm).
///
/// # Errors
/// If the layer isn't printed, the plate is too big for the bed, or the
/// meshing fails.
pub fn layer_plate(
    piece: &Piece,
    eval: &Evaluation,
    i: usize,
    thickness: i32,
) -> Result<(Solid, Vec<u8>, String), String> {
    let printed = piece
        .make
        .printed(i)
        .ok_or_else(|| format!("layer {} isn't printed", i + 1))?;
    if !fits(piece) {
        return Err(format!(
            "layer {} must fit the {}'s bed ({} mm with a 5 mm margin) to be printed",
            i + 1,
            X2D.name,
            (X2D.bed.0.min(X2D.bed.1) - 2 * MARGIN) / 1_000
        ));
    }
    let layer = eval
        .layers
        .get(i)
        .ok_or_else(|| format!("there is no layer {}", i + 1))?;
    let shapes = flip(&layer.written.written().material);
    let relief = ll_print::comb::RELIEF;
    let t = band_thickness(thickness);
    let solid = ll_mesh::solid::slab_stack(&[
        ll_mesh::solid::SlabSpec {
            shapes: ll_core::ops::offset(&shapes, -relief.1, 10).map_err(|e| e.to_string())?,
            z0: 0,
            z1: relief.0,
        },
        ll_mesh::solid::SlabSpec {
            shapes: shapes.clone(),
            z0: relief.0,
            z1: t,
        },
    ])
    .map_err(|e| e.to_string())?;
    let f = Filament {
        name: Cow::Owned(printed.filament.name.clone()),
        kind: Cow::Owned(printed.filament.kind.clone()),
        line: Cow::Owned(printed.filament.line.clone()),
        colour: printed.filament.colour,
        density: printed.filament.density,
    };
    let (lo, hi) = solid.bounds();
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: format!("L{}_plate", i + 1),
        solid: &solid,
        material: f.name.to_string(),
        colour: f.colour,
        at: [
            (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
            0,
        ],
    }])
    .map_err(|e| e.to_string())?;
    let e = ll_print::estimate::filament(&solid, 1, ll_print::estimate::STRUCTURAL, &f);
    let secs = print_seconds(core::slice::from_ref(&solid));
    let rules = ll_print::dfm::X2D_04;
    let issues = ll_print::dfm::check(&shapes, rules, (0, t)).map_err(|e| e.to_string())?;
    let mut words = format!(
        "{} mm thick in {}, about {:.0} g, {}",
        ll_export::svg::write::mm(t),
        f.name,
        e.grams,
        ll_print::estimate::time_words(secs)
    );
    if let Some(w) =
        ll_print::dfm::words(&format!("layer {}", i + 1), &issues, rules, "on the plate")
    {
        words.push_str("; ");
        words.push_str(&w);
    }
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
    fn a_mandala_prints_as_a_band_per_layer_dark_to_light() {
        let p = mandala_piece(4, 160_000, 6_000, Wood::PLY);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e}"));
        let (bands, bytes, words) = relief(&p, &e, 3_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(bands.len(), 4);
        assert!(bytes.len() > 1_000);
        assert!(words.contains("3 filament changes"), "{words}");
        // Each band's volume shrinks toward the front (each holds up only
        // the layers in front of it), and the back band is the most.
        let v: Vec<i128> = bands.iter().map(Solid::volume6).collect();
        assert!(v.windows(2).all(|w| w[0] >= w[1]), "{v:?}");
        assert!(colour(0, 4).colour[0] < colour(3, 4).colour[0]);
        // Too big for the bed: refused.
        let big = mandala_piece(4, 300_000, 6_000, Wood::PLY);
        assert!(!fits(&big));
    }

    #[test]
    fn a_printed_layer_leaves_the_sheets_and_becomes_a_plate() {
        let mut p = mandala_piece(4, 160_000, 6_000, Wood::PLY);
        p.make.printed_layers.push(ll_model::project::PrintedLayer {
            layer: 2,
            filament: crate::filament::record(&ll_print::printer::PLA_BASIC_JADE_WHITE),
        });
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e}"));
        let (solid, bytes, words) =
            layer_plate(&p, &e, 2, 3_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(solid.is_watertight());
        assert_eq!(solid.bounds().1[2], 3_000);
        assert!(bytes.len() > 1_000);
        assert!(words.contains("Jade White"), "{words}");
        assert!(layer_plate(&p, &e, 1, 3_000).is_err(), "layer 2 is cut");
        // The sheets hold the other three layers only.
        let layers: Vec<usize> = crate::export::plan_sheets(&p, 3_000, (304_800, 304_800))
            .unwrap_or_else(|e| unreachable!("{e}"))
            .iter()
            .filter_map(|part| match part.kind {
                crate::export::PartKind::Layer(i) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(layers.len(), 3);
        assert!(!layers.contains(&2));
    }
}
