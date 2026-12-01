//! `ll-cli sign` (PLAN §4a): words on a plate, cut through as stencil
//! letters or engraved, with two hang holes.

use crate::piece::{Rules, um};
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};

/// What to make.
pub(crate) struct Options {
    text: String,
    cap: i32,
    cut: bool,
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) out: String,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        text: String::new(),
        cap: 40_000,
        cut: true,
        rules: Rules::default(),
        thickness: 3_000,
        out: "ll-sign.svg".to_owned(),
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--text" => o.text = val.ok_or("--text needs words")?.clone(),
            "--height" => o.cap = um(val, name)?,
            "--style" => {
                o.cut = match val.map(String::as_str) {
                    Some("cut") => true,
                    Some("engrave") => false,
                    _ => return Err("--style is cut or engrave".to_owned()),
                };
            }
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out" => o.out = val.ok_or("--out needs a file")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if o.text.trim().is_empty() {
        return Err("sign needs --text WORDS".to_owned());
    }
    Ok(o)
}

/// Builds the sign: its document and the lines to print.
pub(crate) fn run(o: &Options) -> Result<(Document, Vec<String>), String> {
    let p = o.rules.profiles(o.thickness)?;
    let extra = if o.cut { p.min_width } else { 0 };
    let l = ll_gen::text::spaced(o.text.trim(), o.cap, extra)?;
    // The plate: the text with a margin of 0.6 capitals, room for descenders.
    let margin = o.cap * 6 / 10;
    let (w, h) = (l.width - extra + 2 * margin, o.cap * 125 / 100 + 2 * margin);
    let base = margin + o.cap;
    let place = |s: &Shape| -> Shape {
        s.iter()
            .map(|r| {
                r.iter()
                    .map(|q| Point::new(q.x + margin, base - q.y))
                    .collect()
            })
            .collect()
    };
    let r = (o.cap / 4).min(10_000);
    let plate = rounded_rect(w, h, r);
    let hole_d = 5_000;
    let hang: Vec<Shape> = [margin / 2 + hole_d / 2, w - margin / 2 - hole_d / 2]
        .iter()
        .map(|&x| disc((x, margin / 2 + hole_d / 2), hole_d / 2))
        .collect();
    let mut lines = vec![format!(
        "“{}”: {} × {} mm, capitals {} mm, {}.",
        o.text.trim(),
        mm(w),
        mm(h),
        mm(o.cap),
        if o.cut {
            "letters cut through as stencils (each counter held by a bridge)"
        } else {
            "letters engraved"
        }
    )];
    let (mut engrave, mut holes): (Vec<Contour>, Vec<Shape>) = (Vec::new(), hang);
    if o.cut {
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
    if o.cut {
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
                "{} piece(s) would fall out: make the letters bigger",
                loose.len()
            ));
        }
        if !thin.is_empty() || !narrow.is_empty() {
            lines.push(format!(
                "note: {} spot(s) of wood under {} mm and {} cut under {} mm: the letters are too small for this wood; try a larger --height",
                thin.len(),
                mm(p.min_width),
                narrow.len(),
                mm(p.min_gap)
            ));
        }
    }
    let (cut, release) = ll_engine::export::kerfed(&material, p.kerf())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stencil_sign_holds_together() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&["--text", "The Robinsons", "--height", "40"])).unwrap();
        let (doc, lines) = run(&o).unwrap();
        // At 40 mm nothing to note; at 15 mm the strokes are too thin.
        assert!(!lines.iter().any(|l| l.starts_with("note")), "{lines:?}");
        let small = parse(&args(&["--text", "The Robinsons", "--height", "15"])).unwrap();
        assert!(run(&small).unwrap().1.iter().any(|l| l.starts_with("note")));
        let svg = ll_export::svg::write::write(&doc);
        assert!(ll_export::svg::lint::lint(&svg).is_empty());
        let release = doc.paths.iter().find(|p| p.op == Op::Release).unwrap();
        assert_eq!(release.contours.len(), 1, "one plate");
        // Engraved instead: no letter holes, only the two hang holes.
        let o = parse(&args(&["--text", "The Robinsons", "--style", "engrave"])).unwrap();
        let (doc, _) = run(&o).unwrap();
        let cut = doc.paths.iter().find(|p| p.op == Op::Cut).unwrap();
        assert_eq!(cut.contours.len(), 2);
        assert!(parse(&args(&["--height", "30"])).is_err());
    }
}
