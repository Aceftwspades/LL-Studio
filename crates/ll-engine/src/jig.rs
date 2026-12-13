//! Printed jig corners (PLAN §9.2, M4): where a glued piece gets corner
//! locators (too big for a whole fence ring on the sheet, not round), the
//! two L-shaped corners can be printed in one piece each, as tall as the
//! courses they replace, instead of cutting a laser pair per course.

use crate::export::{corner_locators, frame_rings, locator_shapes};
use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset, total_area2};
use ll_mesh::solid::Solid;
use ll_model::project::Piece;
use ll_print::printer::X2D;

/// Room left round printed parts on the bed, and between the two corners,
/// µm.
const ROOM: i32 = 5_000;

/// The printed corners, laid out on the X2D's plate.
#[derive(Clone, Debug)]
pub struct JigCorners {
    /// The two corners (top left, bottom right of the piece as cut), y up.
    pub solids: [Solid; 2],
    /// Where each sits on the plate, µm.
    pub at: [[i32; 3]; 2],
    /// Their height, µm: one course per layer behind the front.
    pub height: i32,
    /// The print check, when it finds something.
    pub check: Option<String>,
    /// The filament they're printed in (the piece's structural filament).
    pub filament: ll_print::printer::Filament,
}

/// Cut-file shapes (y down) as plate shapes (y up): the same outline seen
/// from above, so no mirroring, with each ring turned back to its winding.
fn y_up(shapes: &[Shape]) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|ring| ring.iter().rev().map(|p| Point::new(p.x, -p.y)).collect())
                .collect()
        })
        .collect()
}

fn bbox(shapes: &[Shape]) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in shapes.iter().flatten().flatten() {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    b
}

fn shifted(shapes: &[Shape], dx: i32, dy: i32) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|r| r.iter().map(|p| Point::new(p.x + dx, p.y + dy)).collect())
                .collect()
        })
        .collect()
}

/// Whether `piece` asks for printed corners where it would get laser
/// corner locators.
#[must_use]
pub fn jig_asked(piece: &Piece, stock: (i32, i32), thickness: i32) -> bool {
    piece.make.printed_jig
        && corner_locators(piece, stock)
        && frame_rings(piece, stock, thickness).is_none()
}

/// `piece`'s printed corners: `Ok(None)` when it gets no corner locators,
/// didn't ask for printed ones, or the pair doesn't fit the bed (the laser
/// locators stay then).
///
/// The second corner nests against the first, [`ROOM`] apart (for a
/// rectangle, the pair takes a square about 14 mm bigger than one corner),
/// else beside it.
///
/// # Errors
/// When a boolean or meshing fails (a bug).
pub fn jig_corners(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<Option<JigCorners>, String> {
    if !jig_asked(piece, stock, thickness) {
        return Ok(None);
    }
    let courses = i32::try_from(piece.layers.len().saturating_sub(1)).unwrap_or(0);
    let height = courses * thickness;
    let [a, b] = locator_shapes(piece).map_err(|e| e.to_string())?;
    let (a, b) = (y_up(&a), y_up(&b));
    let mut slabs = ll_print::jig::corner_slabs(a.clone(), height)?;
    slabs.extend(ll_print::jig::corner_slabs(b.clone(), height)?);
    let check = crate::print_check::sentence("jig corners", &slabs)?;
    let (ba, bb) = (bbox(&a), bbox(&b));
    // The first corner at the origin. The second (the opposite corner,
    // its legs on the other two sides) is tried nested against it, moved
    // diagonally out from the first's box until they're `ROOM` apart, then
    // beside it, then above it.
    let a = shifted(&a, -ba.0, -ba.1);
    let (wa, ha) = (ba.2 - ba.0, ba.3 - ba.1);
    let grown = offset(&a, ROOM, 50).map_err(|e| e.to_string())?;
    let mut tries: Vec<(i32, i32)> = (0..)
        .map(|k| ROOM + 2_000 * k)
        .take_while(|&d| d <= wa.max(ha))
        .map(|d| (d, -d))
        .collect();
    tries.extend([(wa + ROOM, 0), (0, ha + ROOM)]);
    let mut placed = None;
    for (dx, dy) in tries {
        let c = shifted(&b, dx - bb.0, dy - bb.1);
        let hit = boolean(&grown, &c, Bool::Intersect).map_err(|e| e.to_string())?;
        if total_area2(&hit) == 0 {
            placed = Some(c);
            break;
        }
    }
    let Some(b) = placed else {
        return Ok(None);
    };
    let both = bbox(&[a.clone(), b.clone()].concat());
    let (w, h) = (both.2 - both.0, both.3 - both.1);
    if w > X2D.bed.0 - 2 * ROOM || h > X2D.bed.1 - 2 * ROOM {
        return Ok(None);
    }
    let solids = [
        ll_print::jig::corner(a, height)?,
        ll_print::jig::corner(b, height)?,
    ];
    let at = [
        (X2D.bed.0 - w) / 2 - both.0,
        (X2D.bed.1 - h) / 2 - both.1,
        0,
    ];
    Ok(Some(JigCorners {
        solids,
        at: [at, at],
        height,
        check,
        filament: crate::filament::structural(piece),
    }))
}

/// The corners' 3MF: both on one plate, in their filament.
///
/// # Errors
/// When writing fails (a bug).
pub fn three_mf(j: &JigCorners) -> Result<Vec<u8>, String> {
    let parts: Vec<ll_print::Part> = j
        .solids
        .iter()
        .zip(j.at)
        .enumerate()
        .map(|(k, (solid, at))| ll_print::Part {
            name: format!("jig corner {}", k + 1),
            solid,
            material: j.filament.name.to_string(),
            colour: j.filament.colour,
            at,
        })
        .collect();
    ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())
}

/// Both corners in one STL, as laid out on the plate.
#[must_use]
pub fn stl(j: &JigCorners) -> Vec<u8> {
    let mut all = j.solids[0].clone();
    let base = u32::try_from(all.vertices.len()).unwrap_or(u32::MAX);
    all.vertices.extend(j.solids[1].vertices.iter().copied());
    all.triangles
        .extend(j.solids[1].triangles.iter().map(|t| t.map(|i| i + base)));
    ll_print::stl::stl(&all)
}

/// The seconds to print both corners on one plate (our estimate).
#[must_use]
pub fn print_seconds(j: &JigCorners) -> f64 {
    let parts: Vec<_> = j.solids.iter().map(|s| (s, 1)).collect();
    ll_print::estimate::plate_time(
        &parts,
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    )
}

/// Filament for both corners, in words.
#[must_use]
pub fn filament_words(j: &JigCorners) -> String {
    let (mut g, mut m) = (0.0, 0.0);
    for s in &j.solids {
        let e = ll_print::estimate::filament(s, 1, ll_print::estimate::STRUCTURAL, &j.filament);
        g += e.grams;
        m += e.metres;
    }
    let t = print_seconds(j);
    format!(
        "about {g:.0} g ({m:.1} m) of {}, {}, an estimate",
        j.filament.name,
        ll_print::estimate::time_words(t)
    )
}
