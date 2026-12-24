//! Inlay (PLAN §5.0, M2f): a motif cut as through-pockets in a ground
//! board and as inserts from a second wood, pressed in and glued.
//!
//! - **Offsets per wood** (the insert is flipped, so its taper mates): the
//!   insert is drawn at +k_ins/2 − c/2 per side and the pocket at
//!   −k_pkt/2 + c/2, with k = (top + bottom) / 2 of that wood's inner kerf
//!   and c the per-side gap from the fit ladder (T8c). Cutting removes k/2
//!   per side, so the pocket ends c/2 outside the motif and the insert c/2
//!   inside it: a gap of exactly c.
//! - **Same passes:** pockets and inserts are both inner cuts (layer 02),
//!   so both edges see the same kerf; the board's outline is the release.
//! - **Mirrored inserts:** cut mirrored, then flipped face down, so the
//!   diode's taper mates (otherwise the seam opens by about
//!   (kerf_top − kerf_bottom) / 2).
//! - **Corners** are rounded to r ≥ kerf_top/2 + c (at least 0.3 mm), both
//!   ways, since a laser can't cut a sharper inside corner.
//! - **Checks:** an insert narrower than its wood's minimum width, or a
//!   bridge of ground between two pockets narrower than the ground's, is
//!   an error; ground islands (inside a letter O) fall out and need a
//!   backer or gluing back.

use crate::pipeline::{ProfilesIn, TOL_FULL};
use ll_core::finalize::refit;
use ll_core::flatten::area2;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean, offset, total_area2};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};

/// Margin round the board and inserts on their sheets, µm.
const MARGIN: i32 = 5_000;
/// Space between inserts, µm.
const SPACING: i32 = 4_000;

/// What to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlaySpec {
    /// The motif's closed shapes, µm, centred on the board's centre (y
    /// down). Overlaps toggle (even–odd), so a letter O keeps its hole.
    pub motif: Vec<Vec<(i32, i32)>>,
    /// The ground board: (width, height) of a rectangle with corner radius,
    /// µm; or a circle when width = height = corner × 2.
    pub board: (i32, i32, i32),
    /// The per-side gap c from the fit ladder, µm (may be negative: a
    /// press fit).
    pub gap: i32,
    /// Also cut a backer (the board's outline, glued behind).
    pub backer: bool,
    /// The insert wood's sheet, µm.
    pub insert_stock: (i32, i32),
}

/// The files and the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inlay {
    /// The ground board with its pockets.
    pub ground: Document,
    /// The insert sheets (inserts mirrored).
    pub inserts: Vec<Document>,
    /// The backer, if asked for.
    pub backer: Option<Document>,
    /// Errors (nothing is written) and notes, in words.
    pub errors: Vec<String>,
    /// Notes and info.
    pub notes: Vec<String>,
    /// How many inserts.
    pub pieces: usize,
}

fn mean_kerf(p: &ProfilesIn) -> (i32, i32) {
    let k = p.kerf().inner;
    let mean = (k.0 + k.1) / 2;
    let top = i32::max(p.inner.x.top.get(), p.inner.y.top.get());
    (mean, top)
}

fn polygon(pts: &[(i32, i32)]) -> Shape {
    let mut p: Vec<Point> = pts.iter().map(|&(x, y)| Point::new(x, y)).collect();
    if area2(&p) < 0 {
        p.reverse();
    }
    vec![p]
}

/// The motif as one shape set, overlaps toggled (even–odd).
fn motif_shapes(m: &[Vec<(i32, i32)>]) -> Result<Vec<Shape>, String> {
    let mut acc: Vec<Shape> = Vec::new();
    for pts in m.iter().filter(|p| p.len() >= 3) {
        let p = vec![polygon(pts)];
        let both = boolean(&acc, &p, Bool::Intersect).map_err(|e| e.to_string())?;
        let all = boolean(&acc, &p, Bool::Union).map_err(|e| e.to_string())?;
        acc = boolean(&all, &both, Bool::Difference).map_err(|e| e.to_string())?;
    }
    Ok(acc)
}

/// The board's outline as a shape (µm, centred).
fn board_shape(b: (i32, i32, i32)) -> Shape {
    let (w, h, r) = b;
    let r = r.clamp(0, w.min(h) / 2);
    let mut pts = Vec::new();
    let corners = [
        (w / 2 - r, h / 2 - r, 0.0),
        (-(w / 2 - r), h / 2 - r, 90.0),
        (-(w / 2 - r), -(h / 2 - r), 180.0),
        (w / 2 - r, -(h / 2 - r), 270.0),
    ];
    for (cx, cy, a0) in corners {
        let steps = if r > 0 { 24 } else { 1 };
        for k in 0..=steps {
            let a = (a0 + 90.0 * f64::from(k) / f64::from(steps)).to_radians();
            #[expect(clippy::cast_possible_truncation, reason = "a board, a few hundred mm")]
            pts.push((
                cx + (f64::from(r) * libm::cos(a)).round() as i32,
                cy + (f64::from(r) * libm::sin(a)).round() as i32,
            ));
        }
    }
    pts.dedup();
    polygon(&pts)
}

fn contours(shapes: &[Shape], dx: i32, dy: i32) -> Vec<Contour> {
    shapes
        .iter()
        .flatten()
        .filter_map(|ring| {
            let moved: Vec<Point> = ring
                .iter()
                .map(|p| Point::new(p.x + dx, p.y + dy))
                .collect();
            refit(&moved, true, TOL_FULL)
        })
        .collect()
}

/// A motif as through-windows (a lamp's panels): its shapes, overlaps
/// toggled, shrunk by `shrink` (half the inner kerf, so each cut ends at
/// the motif's edge). Only the outer edges are kept, since a window's
/// island would fall out. Returns the windows and how many islands were
/// dropped; place them with [`place`].
///
/// # Errors
/// A geometry failure.
pub fn windows(m: &[Vec<(i32, i32)>], shrink: i32) -> Result<(Vec<Shape>, usize), String> {
    let raw = motif_shapes(m)?;
    let w = offset(&raw, -shrink, TOL_FULL).map_err(|e| e.to_string())?;
    let islands = w.iter().map(|s| s.len().saturating_sub(1)).sum();
    Ok((
        w.into_iter()
            .filter_map(|s| s.into_iter().next().map(|r| vec![r]))
            .collect(),
        islands,
    ))
}

/// A closed polygon grown by `by` (negative shrinks), with round
/// corners, as contours.
///
/// # Errors
/// A geometry failure.
pub fn grown(pts: &[(i32, i32)], by: i32) -> Result<Vec<Contour>, String> {
    let g = offset(&[polygon(pts)], by, TOL_FULL).map_err(|e| e.to_string())?;
    Ok(contours(&g, 0, 0))
}

/// Shapes as contours, moved by (dx, dy).
#[must_use]
pub fn place(shapes: &[Shape], dx: i32, dy: i32) -> Vec<Contour> {
    contours(shapes, dx, dy)
}

fn bbox(s: &[Shape]) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in s.iter().flatten().flatten() {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    b
}

fn mm(v: i32) -> String {
    ll_export::svg::write::mm(v)
}

/// Makes the inlay: the ground board cut from `ground`, the inserts from
/// `insert` (their kerf, minimum widths and the measured `gap`).
pub fn inlay(spec: &InlaySpec, ground: &ProfilesIn, insert: &ProfilesIn) -> Result<Inlay, String> {
    let (mut errors, mut notes) = (Vec::new(), Vec::new());
    let t = TOL_FULL;
    let off = |s: &[Shape], by: i32| offset(s, by, t).map_err(|e| e.to_string());
    let raw = motif_shapes(&spec.motif)?;
    if raw.is_empty() {
        return Err("the motif has no closed shapes".to_owned());
    }
    let board = vec![board_shape(spec.board)];
    // Corners no sharper than the beam can cut, both ways round.
    let (k_ins, top_ins) = mean_kerf(insert);
    let (k_pkt, top_pkt) = mean_kerf(ground);
    let r = (top_ins.max(top_pkt) / 2 + spec.gap.max(0)).max(300);
    // Tips no thinner than the insert wood holds (a star's points), and
    // notches no narrower than the ground holds between them (a heart's
    // cleft): opened and closed, so pocket and insert still match.
    let open_r = r.max(insert.min_width / 2 + 2 * t);
    let close_r = r.max(ground.min_width / 2 + 2 * t);
    let motif = off(
        &off(&off(&off(&raw, close_r)?, -close_r)?, -open_r)?,
        open_r,
    )?;
    // Rounding takes a tip's end; a whole feature gone is an error.
    let near = off(&motif, 3 * insert.min_width.max(ground.min_width))?;
    let gone = boolean(&raw, &near, Bool::Difference).map_err(|e| e.to_string())?;
    if total_area2(&gone) / 2 > i64::from(insert.min_width) * i64::from(insert.min_width) {
        let b = bbox(&gone);
        errors.push(format!(
            "part of the motif near ({}, {}) mm is thinner than {} mm and would be lost: make it bolder or bigger",
            mm((b.0 + b.2) / 2),
            mm((b.1 + b.3) / 2),
            mm(insert.min_width)
        ));
    }
    let lost = (total_area2(&raw) - total_area2(&motif)).abs();
    if lost * 100 > total_area2(&raw).max(1) {
        notes.push(format!(
            "info: points and notches were rounded (inserts no thinner than {} mm, ground no narrower than {} mm), changing the motif's area by {:.1}%",
            mm(open_r * 2),
            mm(close_r * 2),
            100.0 * lost as f64 / total_area2(&raw).max(1) as f64
        ));
    }
    // The motif must sit inside the board, a ground-wall clear of its edge.
    let inside = off(&board, -ground.min_width)?;
    if !boolean(&motif, &inside, Bool::Difference)
        .map_err(|e| e.to_string())?
        .is_empty()
    {
        errors.push(format!(
            "the motif comes within {} mm of the board's edge (or past it): make it smaller or the board bigger",
            mm(ground.min_width)
        ));
    }
    // Inserts too thin for their wood; ground bridges too thin for its.
    for f in ll_core::validate::min_width(&motif, insert.min_width, t).map_err(|e| e.to_string())? {
        errors.push(format!(
            "an insert is narrower than {} mm near ({}, {}) mm: it would break",
            mm(insert.min_width),
            mm(f.at.x),
            mm(f.at.y)
        ));
    }
    let ground_m = boolean(&board, &motif, Bool::Difference).map_err(|e| e.to_string())?;
    for f in
        ll_core::validate::min_width(&ground_m, ground.min_width, t).map_err(|e| e.to_string())?
    {
        errors.push(format!(
            "the ground between two pockets is narrower than {} mm near ({}, {}) mm: it would break",
            mm(ground.min_width),
            mm(f.at.x),
            mm(f.at.y)
        ));
    }
    // Islands of ground inside the motif (a letter O's middle) fall out.
    let islands = ground_m.len().saturating_sub(1);
    if islands > 0 {
        notes.push(format!(
            "note: {} of the board (inside a closed letter or shape) to keep when the pockets are cut, and to glue back{}",
            ll_model::words::count(islands, "loose island"),
            if spec.backer { " on the backer" } else { ", or add a backer" }
        ));
    }
    // Pockets: −k/2 + c/2; inserts: +k/2 − c/2 (then mirrored).
    let pockets = off(&motif, -k_pkt / 2 + spec.gap / 2)?;
    let inserts = off(&motif, k_ins / 2 - spec.gap / 2)?;
    let (kr, _) = (ground.kerf().release, 0);
    let board_cut = off(&board, (kr.0 + kr.1) / 4)?;
    // The ground's sheet: the board at the margin.
    let (bw, bh) = (spec.board.0, spec.board.1);
    let at = (MARGIN + bw / 2 + 500, MARGIN + bh / 2 + 500);
    let doc = |cut: Vec<Contour>, release: Vec<Contour>, w: i32, h: i32| Document {
        width_um: w,
        height_um: h,
        paths: [(Op::Cut, cut), (Op::Release, release)]
            .into_iter()
            .filter(|(_, c)| !c.is_empty())
            .map(|(op, contours)| PathItem { op, contours })
            .collect(),
    };
    let ground_doc = doc(
        contours(&pockets, at.0, at.1),
        contours(&board_cut, at.0, at.1),
        bw + 2 * MARGIN + 1_000,
        bh + 2 * MARGIN + 1_000,
    );
    let backer = spec.backer.then(|| {
        doc(
            Vec::new(),
            contours(&board_cut, at.0, at.1),
            bw + 2 * MARGIN + 1_000,
            bh + 2 * MARGIN + 1_000,
        )
    });
    // Inserts: each piece mirrored (x → −x), nested on the insert stock.
    let pieces: Vec<Vec<Shape>> = inserts
        .iter()
        .map(|s| {
            vec![
                s.iter()
                    .map(|ring| {
                        let mut r: Vec<Point> =
                            ring.iter().map(|p| Point::new(-p.x, p.y)).collect();
                        r.reverse();
                        r
                    })
                    .collect(),
            ]
        })
        .collect();
    let boxes: Vec<(i32, i32)> = pieces
        .iter()
        .map(|p| {
            let b = bbox(p);
            (b.2 - b.0 + 1_000, b.3 - b.1 + 1_000)
        })
        .collect();
    let placed = ll_gen::nest::shelf(&boxes, spec.insert_stock, MARGIN, SPACING)
        .map_err(|e| format!("an insert doesn't fit the insert wood's sheet: {e}"))?;
    let sheets = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
    let mut insert_docs = Vec::new();
    for k in 0..sheets {
        let mut cut = Vec::new();
        for (piece, p) in pieces.iter().zip(&placed).filter(|(_, p)| p.sheet == k) {
            let b = bbox(piece);
            cut.extend(contours(piece, p.x + 500 - b.0, p.y + 500 - b.1));
        }
        insert_docs.push(doc(
            cut,
            Vec::new(),
            spec.insert_stock.0,
            spec.insert_stock.1,
        ));
    }
    if insert.thickness < ground.thickness {
        notes.push(format!(
            "note: the insert wood ({} mm) is thinner than the ground ({} mm): the whole ground would have to be sanded down to it",
            mm(insert.thickness),
            mm(ground.thickness)
        ));
    }
    Ok(Inlay {
        ground: ground_doc,
        inserts: insert_docs,
        backer,
        errors,
        notes,
        pieces: pieces.len(),
    })
}

/// The glue-up and sanding guide (PLAN §5.0).
pub fn guide(ground: &str, insert: &str, backer: bool) -> Vec<String> {
    let mut g = vec![
        "1. Cut the board (its pockets, then its outline) and the inserts' sheets, with the same passes for pockets and inserts (layer 02): no extra pass on the inserts.".to_owned(),
        "2. The inserts are cut mirrored: flip each one face down before pressing it in, so the tapers of insert and pocket mate.".to_owned(),
        "3. Dry-fit every insert first: it should press in by hand, and a 0.10 mm feeler gauge shouldn't enter the seam more than 1 mm. Too tight: sand the insert's edge lightly. Too loose: re-cut the inserts with a smaller gap.".to_owned(),
    ];
    let oily = |w: &str| {
        let w = w.to_lowercase();
        w.contains("padauk") || w.contains("purpleheart")
    };
    if oily(ground) || oily(insert) {
        g.push("4. Padauk and purpleheart are oily, and padauk's red dust bleeds into pale woods: wipe the edges with acetone before gluing (or use CA or epoxy), seal the pale wood first, and sand the oily wood last.".to_owned());
    } else {
        g.push("4. Glue: a thin film of PVA on the pocket walls, press the insert in flush, wipe off the squeeze-out at once.".to_owned());
    }
    if backer {
        g.push("5. Glue the backer behind the board (and any islands back in place on it); clamp flat with a board and weight.".to_owned());
    } else {
        g.push("5. Clamp flat with a board and weight until dry.".to_owned());
    }
    g.push("6. Sand both faces flush (start at 120 grit), then seal.".to_owned());
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::tests::profiles;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    fn square(c: (i32, i32), s: i32) -> Vec<(i32, i32)> {
        let h = s / 2;
        vec![
            (c.0 - h, c.1 - h),
            (c.0 + h, c.1 - h),
            (c.0 + h, c.1 + h),
            (c.0 - h, c.1 + h),
        ]
    }

    fn spec(motif: Vec<Vec<(i32, i32)>>) -> InlaySpec {
        InlaySpec {
            motif,
            board: (100_000, 100_000, 5_000),
            gap: 50,
            backer: false,
            insert_stock: (304_800, 304_800),
        }
    }

    #[test]
    fn pockets_and_inserts_follow_the_offsets() {
        let p = profiles();
        let out = inlay(&spec(vec![square((0, 0), 30_000)]), &p, &p).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        assert_eq!(out.pieces, 1);
        let k = p.kerf().inner.0;
        let width = |d: &Document| {
            let c = &d.paths.iter().find(|x| x.op == Op::Cut).unwrap().contours[0];
            let xs: Vec<i32> = c.vertices().map(|v| v.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        // Pocket drawn 30 − k + c, insert 30 + k − c (corners rounded, the
        // flats unchanged).
        assert!(
            (width(&out.ground) - (30_000 - k + 50)).abs() <= 20,
            "{}",
            width(&out.ground)
        );
        assert!(
            (width(&out.inserts[0]) - (30_000 + k - 50)).abs() <= 20,
            "{}",
            width(&out.inserts[0])
        );
        for d in std::iter::once(&out.ground).chain(&out.inserts) {
            assert!(lint(&write(d)).is_empty());
        }
    }

    #[test]
    fn inserts_are_mirrored() {
        let p = profiles();
        // An L: mirrored, its foot points the other way.
        let l = vec![
            (-10_000, -15_000),
            (0, -15_000),
            (0, 5_000),
            (15_000, 5_000),
            (15_000, 15_000),
            (-10_000, 15_000),
        ];
        let out = inlay(&spec(vec![l]), &p, &p).unwrap();
        let c = &out.inserts[0].paths[0].contours[0];
        let pts: Vec<Point> = c.vertices().collect();
        let (x0, x1) = (
            pts.iter().map(|q| q.x).min().unwrap(),
            pts.iter().map(|q| q.x).max().unwrap(),
        );
        // In the original the long side (x = −10) is on the left; mirrored,
        // it is on the right: the right edge has the tall run of vertices.
        let tall = |x: i32| {
            let ys: Vec<i32> = pts
                .iter()
                .filter(|q| (q.x - x).abs() < 1_500)
                .map(|q| q.y)
                .collect();
            ys.iter().max().unwrap_or(&0) - ys.iter().min().unwrap_or(&0)
        };
        assert!(tall(x1) > tall(x0), "the long side moved to the right");
    }

    #[test]
    fn a_letter_o_keeps_its_middle_and_thin_parts_are_refused() {
        let p = profiles();
        let o = spec(vec![square((0, 0), 40_000), square((0, 0), 20_000)]);
        let out = inlay(&o, &p, &p).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        assert!(out.notes.iter().any(|n| n.contains("1 loose island")));
        // A 1 mm sliver: too thin an insert.
        let thin = spec(vec![square((0, 0), 1_000)]);
        let out = inlay(
            &InlaySpec {
                motif: vec![vec![
                    (-20_000, -500),
                    (20_000, -500),
                    (20_000, 500),
                    (-20_000, 500),
                ]],
                ..thin
            },
            &p,
            &p,
        )
        .unwrap();
        assert!(
            out.errors.iter().any(|e| e.contains("would be lost")),
            "{:?}",
            out.errors
        );
        // Off the board.
        let off = inlay(&spec(vec![square((48_000, 0), 20_000)]), &p, &p).unwrap();
        assert!(off.errors.iter().any(|e| e.contains("board's edge")));
    }

    #[test]
    fn the_guide_warns_about_padauk() {
        assert!(
            guide("Basswood 3 mm", "Padauk 3 mm", true)
                .iter()
                .any(|l| l.contains("acetone"))
        );
        assert!(
            !guide("Basswood 3 mm", "Walnut 3 mm", false)
                .iter()
                .any(|l| l.contains("acetone"))
        );
    }
}
