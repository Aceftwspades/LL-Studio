//! Name signs (PLAN §4a): words on a rounded plate with two hang holes,
//! the letters cut through as stencils (a bridge holds each counter) or
//! engraved.

use crate::pipeline::ProfilesIn;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_model::words::{count, tenths};

/// Builds a sign: `text` with `cap` µm capitals, cut through as stencils
/// or engraved, from wood `p`. Returns its document and lines about it.
///
/// # Errors
/// Text the font can't draw, a sign that would fall apart, or a geometry
/// failure.
pub fn piece(
    text: &str,
    cap: i32,
    cut: bool,
    p: &ProfilesIn,
    sheet: (i32, i32),
) -> Result<(Document, Vec<String>), String> {
    let extra = if cut { p.min_width } else { 0 };
    let l = ll_gen::text::spaced(text.trim(), cap, extra)?;
    // The plate: the text with a margin of 0.6 capitals, room for descenders.
    // The margin: 0.6 capitals, but room above the letters for a hang hole
    // with the minimum width of wood either side of it.
    let hole_d = 5_000;
    let margin = (cap * 6 / 10).max(2 * p.min_width + hole_d + 1_000);
    let (w, h) = (l.width - extra + 2 * margin, cap * 125 / 100 + 2 * margin);
    let base = margin + cap;
    let place = |s: &Shape| -> Shape {
        s.iter()
            .map(|r| {
                r.iter()
                    .map(|q| Point::new(q.x + margin, base - q.y))
                    .collect()
            })
            .collect()
    };
    let r = (cap / 4).min(10_000);
    let plate = rounded_rect(w, h, r);
    // Hang holes centred in the margin above the letters.
    let hang: Vec<Shape> = [margin / 2 + hole_d / 2, w - margin / 2 - hole_d / 2]
        .iter()
        .map(|&x| disc((x, margin / 2), hole_d / 2))
        .collect();
    // Too big for the sheet: say so, and the capitals that would fit.
    let fits = w + 10_000 <= sheet.0.max(sheet.1) && h + 10_000 <= sheet.0.min(sheet.1);
    let too_big = (!fits).then(|| {
        let k = (f64::from(sheet.0.max(sheet.1) - 10_000) / f64::from(w))
            .min(f64::from(sheet.0.min(sheet.1) - 10_000) / f64::from(h));
        #[expect(clippy::cast_possible_truncation, reason = "capitals in µm")]
        let max_cap = (f64::from(cap) * k) as i32 / 1_000 * 1_000;
        format!(
            "warning: {} × {} mm doesn't fit your {} × {} mm sheet: shorten the words or use capitals of {} mm or less",
            tenths(w),
            tenths(h),
            mm(sheet.0),
            mm(sheet.1),
            mm(max_cap)
        )
    });
    let mut lines = vec![format!(
        "“{}”: {} × {} mm, capitals {} mm, {}.",
        text.trim(),
        tenths(w),
        tenths(h),
        mm(cap),
        if cut {
            "letters cut through as stencils (each counter held by a bridge)"
        } else {
            "letters engraved"
        }
    )];
    let (mut engrave, mut holes): (Vec<Contour>, Vec<Shape>) = (Vec::new(), hang);
    if cut {
        let st = ll_gen::text::stencil(&l, p.min_width + 50)?;
        holes.extend(st.iter().map(place));
    } else {
        for g in &l.shapes {
            for ring in place(g) {
                if let Some(c) = ll_core::finalize::refit(&ring, true, 10) {
                    engrave.push(c);
                }
            }
        }
    }
    let material = boolean(&[plate], &holes, Bool::Difference).map_err(|e| e.to_string())?;
    if cut {
        // The wood between letters and round counters, checked.
        let thin =
            ll_core::validate::min_width(&material, p.min_width, 10).map_err(|e| e.to_string())?;
        let narrow =
            ll_core::validate::min_gap(&material, p.min_gap, 10).map_err(|e| e.to_string())?;
        // The font's sharp corners (wedge tips, ink traps) show as specks;
        // a stroke or a bridge too thin shows over a length. Only count
        // spots of at least min_width² (a speck at a tip just chars).
        let speck = i64::from(p.min_width) * i64::from(p.min_width);
        let thin: Vec<_> = thin.into_iter().filter(|f| f.area >= speck).collect();
        let narrow: Vec<_> = narrow.into_iter().filter(|f| f.area >= speck).collect();
        let loose = ll_core::validate::connectivity(&material);
        if !loose.is_empty() {
            return Err(format!(
                "{} would fall out: make the letters bigger",
                count(loose.len(), "piece")
            ));
        }
        if !thin.is_empty() || !narrow.is_empty() {
            let at = |n: usize, what: &str, least: i32| {
                let spots = count(n, "spot");
                (n > 0).then(|| format!("{spots} where {what} is under {} mm", mm(least)))
            };
            let spots = [
                at(thin.len(), "the wood", p.min_width),
                at(narrow.len(), "a cut", p.min_gap),
            ];
            let spots: Vec<String> = spots.into_iter().flatten().collect();
            lines.push(format!(
                "note: {}: the letters are too small for this wood; make them bigger",
                spots.join(" and ")
            ));
        }
    }
    lines.extend(too_big);
    let (cut, release) = crate::export::kerfed(&material, p.kerf())?;
    let mv = |cs: Vec<Contour>| -> Vec<Contour> {
        cs.into_iter().map(|c| c.translated(5_000, 5_000)).collect()
    };
    let doc = Document {
        width_um: w + 10_000,
        height_um: h + 10_000,
        paths: [
            (Op::Engrave, mv(engrave)),
            (Op::Cut, mv(cut)),
            (Op::Release, mv(release)),
        ]
        .into_iter()
        .filter(|(_, c)| !c.is_empty())
        .map(|(op, contours)| PathItem { op, contours })
        .collect(),
    };
    Ok((doc, lines))
}

fn disc(c: (i32, i32), r: i32) -> Shape {
    vec![
        (0..48)
            .map(|k| {
                let t = 2.0 * core::f64::consts::PI * f64::from(k) / 48.0;
                #[expect(clippy::cast_possible_truncation, reason = "within the plate, µm")]
                let q = Point::new(
                    c.0 + libm::round(f64::from(r) * libm::cos(t)) as i32,
                    c.1 + libm::round(f64::from(r) * libm::sin(t)) as i32,
                );
                q
            })
            .collect(),
    ]
}

/// A `w` × `h` rectangle at the origin with corners of radius `r`,
/// counter-clockwise.
fn rounded_rect(w: i32, h: i32, r: i32) -> Shape {
    let mut pts = Vec::new();
    for (cx, cy, a0) in [
        (w - r, h - r, 0.0),
        (r, h - r, 90.0),
        (r, r, 180.0),
        (w - r, r, 270.0),
    ] {
        for k in 0..=12 {
            let a = (a0 + 90.0 * f64::from(k) / 12.0_f64).to_radians();
            #[expect(clippy::cast_possible_truncation, reason = "within the plate, µm")]
            pts.push(Point::new(
                cx + libm::round(f64::from(r) * libm::cos(a)) as i32,
                cy + libm::round(f64::from(r) * libm::sin(a)) as i32,
            ));
        }
    }
    pts.dedup();
    vec![pts]
}
