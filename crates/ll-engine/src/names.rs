//! Named copies (PLAN §4a batch mode): names from an order CSV, each
//! engraved along the bottom of its ornament's rim.

use ll_core::geom::{Contour, Point};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_model::project::Piece;

#[must_use]
/// The names in an order CSV: the first column, or the one headed `name`;
/// blank rows skipped, surrounding quotes and spaces trimmed.
pub fn from_csv(text: &str) -> Vec<String> {
    let cells = |l: &str| -> Vec<String> {
        let (mut out, mut cur, mut quoted) = (Vec::new(), String::new(), false);
        for ch in l.chars() {
            match ch {
                '"' => quoted = !quoted,
                ',' if !quoted => out.push(core::mem::take(&mut cur).trim().to_owned()),
                c => cur.push(c),
            }
        }
        out.push(cur.trim().to_owned());
        out
    };
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(first) = lines.next() else {
        return Vec::new();
    };
    let head = cells(first);
    let (col, skip_head) = match head.iter().position(|c| c.eq_ignore_ascii_case("name")) {
        Some(i) => (i, true),
        None => (0, false),
    };
    let rows = (!skip_head).then_some(first).into_iter().chain(lines);
    rows.filter_map(|l| cells(l).get(col).cloned().filter(|c| !c.is_empty()))
        .collect()
}

/// A name's engrave contours, centred at (cx, cy), along the bottom of a
/// `rim` µm rim on `piece`.
fn name_at(
    piece: &Piece,
    name: &str,
    rim: i32,
    (cx, cy): (i32, i32),
) -> Result<Vec<Contour>, String> {
    let (w, _) = piece.outline.size();
    let cap = (rim * 45 / 100).clamp(1_500, 5_000);
    let baseline = w / 2 - (rim - cap) / 2;
    let l = ll_gen::text::line(name, cap)?;
    if ll_gen::text::arc_half_angle(&l, baseline) > 1.3 {
        return Err(format!(
            "“{name}” is too long for a {} mm ornament's rim",
            mm(w)
        ));
    }
    Ok(ll_gen::text::on_arc(&l, baseline)
        .iter()
        .flatten()
        .filter_map(|r| {
            let pts: Vec<Point> = r.iter().map(|q| Point::new(q.x + cx, q.y + cy)).collect();
            ll_core::finalize::refit(&pts, true, 10)
        })
        .collect())
}

fn add_engrave(doc: &mut Document, contours: Vec<Contour>) {
    match doc.paths.iter_mut().find(|q| q.op == Op::Engrave) {
        Some(item) => item.contours.extend(contours),
        None => doc.paths.insert(
            0,
            PathItem {
                op: Op::Engrave,
                contours,
            },
        ),
    }
}

/// Engraves `names` on a set's `sheets` (as [`crate::export::export_copies`]
/// nested them: the same order).
///
/// # Errors
/// A name too long for the rim, or a missing sheet.
pub fn engrave(
    piece: &Piece,
    stock: (i32, i32),
    names: &[String],
    rim: i32,
    sheets: &mut [Document],
) -> Result<(), String> {
    let places = crate::export::plan_copies(piece, stock, names.len())?;
    for (name, q) in names.iter().zip(places) {
        let c = name_at(piece, name, rim, (q.x + q.w / 2, q.y + q.h / 2))?;
        add_engrave(
            sheets.get_mut(q.sheet).ok_or("a name's sheet is missing")?,
            c,
        );
    }
    Ok(())
}

/// Engraves one `name` on a single ornament's `doc` (centred on it).
///
/// # Errors
/// A name too long for the rim.
pub fn engrave_one(piece: &Piece, name: &str, rim: i32, doc: &mut Document) -> Result<(), String> {
    let c = name_at(piece, name, rim, (doc.width_um / 2, doc.height_um / 2))?;
    add_engrave(doc, c);
    Ok(())
}
