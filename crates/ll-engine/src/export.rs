//! S13 Export (ARCHITECTURE §4): the export gate, the sheet layout, kerf
//! compensation per op class, arc refit, and the SVG document.
//!
//! **Gate:** export runs only on a Full-LOD evaluation with zero Hard issues
//! and every Advisory acknowledged (by `IssueId`). Otherwise it returns
//! [`Blocked`] reasons, which the UI and CLI turn into the "why" message.
//! The written bytes are linted by the shell before they reach disk.
//!
//! **Layout (M1, until nesting in M2a):** layers left to right, back to front,
//! with a 5 mm margin; spacers in a row underneath.

use crate::pipeline::{EvalError, Evaluation, LayerResult, SPACER, TOL_FULL, spacer_disc};
use ll_core::compose::cut_holes;
use ll_core::finalize::refit;
use ll_core::flatten::area2;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Shape, offset};
use ll_export::assembly::GlueMap;
use ll_export::order::{HEAT_DIST, HEAT_RECENT, corner_start, heat_spread};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_model::issue::{IssueId, Severity};
use ll_model::project::{Assembly, Outline, Piece};
use std::collections::BTreeSet;

/// Sheet margin, µm.
pub const MARGIN: i32 = 5_000;
/// Space between spacers in the row, µm.
pub const SPACER_SPACING: i32 = 4_000;

/// Why export is blocked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The evaluation isn't the complete Full-LOD issue set.
    NotFull,
    /// Errors to fix (count).
    Errors(usize),
    /// Notes to check that aren't acknowledged (count).
    Unacked(usize),
    /// The outline isn't supported yet.
    Outline,
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Blocked::NotFull => f.write_str("Not written: the checks haven't finished."),
            Blocked::Errors(_) => f.write_str("Not written: fix the errors above."),
            Blocked::Unacked(n) => write!(
                f,
                "Not written: {n} note(s) to check. Re-run with --accept-notes to cut as is."
            ),
            Blocked::Outline => {
                f.write_str("Not written: only round outlines are supported for now.")
            }
        }
    }
}

/// Where everything goes on the sheet, µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Sheet width.
    pub width: i32,
    /// Sheet height.
    pub height: i32,
    /// Centre of each layer, back to front.
    pub layer_at: Vec<(i32, i32)>,
    /// Centre of each spacer part.
    pub spacer_at: Vec<(i32, i32)>,
    /// Spacers stacked per gap.
    pub spacers_per_gap: u32,
}

/// The layout for `piece` on stock `thickness` µm thick.
pub fn layout(piece: &Piece, thickness: i32) -> Option<Layout> {
    let Outline::Circle { diameter } = piece.outline else {
        return None;
    };
    let d = diameter.get();
    let r = d / 2;
    let n = i32::try_from(piece.layers.len()).ok()?;
    let per_gap = match piece.assembly {
        Assembly::Spaced { gap } if n > 1 && thickness > 0 => {
            u32::try_from((gap.get() + thickness - 1) / thickness).ok()?
        }
        _ => 0,
    };
    let count = i32::try_from(per_gap).ok()? * 4 * (n - 1).max(0);
    let s = SPACER.0;
    let row = count * (s + SPACER_SPACING) - SPACER_SPACING;
    let width = (MARGIN * (n + 1) + n * d).max(2 * MARGIN + row);
    let height = 2 * MARGIN + d + if count > 0 { MARGIN + s } else { 0 };
    let row_y = 2 * MARGIN + d + s / 2;
    Some(Layout {
        width,
        height,
        layer_at: (0..n)
            .map(|i| (MARGIN * (i + 1) + d * i + r, MARGIN + r))
            .collect(),
        spacer_at: (0..count)
            .map(|i| (MARGIN + s / 2 + i * (s + SPACER_SPACING), row_y))
            .collect(),
        spacers_per_gap: per_gap,
    })
}

/// A written sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// The document (bytes come from `ll_export::svg::write::write`).
    pub doc: Document,
    /// Where everything went.
    pub layout: Layout,
}

/// The export gate on its own: `Err(reasons)` when export must not run.
pub fn gate(eval: &Evaluation, acks: &BTreeSet<IssueId>) -> Result<(), Vec<Blocked>> {
    let mut why = Vec::new();
    if !eval.complete() {
        why.push(Blocked::NotFull);
    }
    let hard = eval
        .issues
        .iter()
        .filter(|i| i.finding.code.severity() == Severity::Hard)
        .count();
    if hard > 0 {
        why.push(Blocked::Errors(hard));
    } else {
        let unacked = eval
            .issues
            .iter()
            .filter(|i| i.finding.code.severity() == Severity::Advisory && !acks.contains(&i.id))
            .count();
        if unacked > 0 {
            why.push(Blocked::Unacked(unacked));
        }
    }
    if why.is_empty() { Ok(()) } else { Err(why) }
}

/// Kerf compensation and refit, per op class: holes are offset by the inner
/// kerf, outlines by the release kerf (k/2 each side, so the cut part matches
/// the design). Returns (inner cuts, release cuts).
fn emit(
    material: &[Shape],
    kerf_inner: i32,
    kerf_release: i32,
) -> Result<(Vec<Contour>, Vec<Contour>), EvalError> {
    let inner = offset(material, kerf_inner / 2, TOL_FULL)?;
    let outer = if kerf_release == kerf_inner {
        inner.clone()
    } else {
        offset(material, kerf_release / 2, TOL_FULL)?
    };
    let pick = |shapes: &[Shape], holes: bool| -> Vec<Contour> {
        shapes
            .iter()
            .flatten()
            .filter(|p| (area2(p) < 0) == holes)
            // Finalize: fit true arcs back onto the polyline (ADR-0007).
            .filter_map(|p| refit(p, true, TOL_FULL))
            .collect()
    };
    Ok((pick(&inner, true), pick(&outer, false)))
}

/// The glue-zone engrave for a layer (op 00, on its top face, before its
/// cuts): bares the wood under the glue through any pre-sealing (PLAN §6.5).
/// Empty unless the piece is glued with the glue map on.
fn glue_engrave(piece: &Piece, layer: &LayerResult) -> Vec<Contour> {
    if !piece.make.glue_map {
        return Vec::new();
    }
    layer.glue.as_ref().map_or_else(Vec::new, |g| {
        g.glue()
            .zone
            .iter()
            .flatten()
            .filter_map(|p| refit(p, true, TOL_FULL))
            .collect()
    })
}

/// The assembly sheet's steps for `piece` (spaced or glued), with `sheets`
/// cut files of `stock` µm and stock `thickness` µm. Shared by the CLI and
/// the app so both print the same instructions.
pub fn assembly_steps(
    piece: &Piece,
    sheets: usize,
    stock: (i32, i32),
    thickness: i32,
) -> Vec<String> {
    use ll_export::svg::write::mm;
    let n = piece.layers.len();
    let cut = format!(
        "Cut the sheets in file order (front layer first): {sheets} sheet(s) of {} × {} mm.",
        mm(stock.0),
        mm(stock.1)
    );
    match piece.assembly {
        Assembly::Glued => {
            let mut steps = vec![cut];
            let pinned = piece.make.pins && n > 1;
            if pinned {
                steps.push(format!(
                    "Pins: 2 lengths of 3 mm dowel or brass rod, {} mm long (through every layer behind the front, less 1 mm).",
                    mm((i32::try_from(n).unwrap_or(2) - 1) * thickness - 1_000)
                ));
            }
            if piece.make.glue_map {
                steps.push("Glue: small dots only on each layer's engraved glue zone (the glue map below), never near an opening; clamp with a flat board and weight.".to_owned());
            }
            steps.push(if pinned {
                "1. Each layer except the front has its number scored at the bottom of its rim (1 = back) and two pin holes. Push the pins into layer 1 from behind.".to_owned()
            } else {
                "1. Each layer except the front has its number scored at the bottom of its rim (1 = back). Start with layer 1 face up.".to_owned()
            });
            if n > 2 {
                steps.push(format!(
                    "2. Glue {} on in order{} (thin glue, kept clear of the openings){}.",
                    if n > 3 {
                        format!("layers 2 to {}", n - 1)
                    } else {
                        "layer 2".to_owned()
                    },
                    if pinned {
                        " over the pins"
                    } else {
                        ", hang holes lined up at the top"
                    },
                    if pinned {
                        "; the pins only fit one way round"
                    } else {
                        ""
                    }
                ));
            }
            steps.push(format!(
                "{}. Glue the front (layer {n}) on last, lined up by eye with the hang holes at the top, and clamp flat until dry.",
                if n > 2 { 3 } else { 2 }
            ));
            steps.push(format!(
                "{}. Seal both faces of the stack before hanging.",
                if n > 2 { 4 } else { 3 }
            ));
            steps
        }
        Assembly::Spaced { gap } => {
            let per = layout(piece, thickness).map_or(0, |l| l.spacers_per_gap);
            let gaps = n.saturating_sub(1);
            vec![
                cut,
                format!(
                    "Spacers: {} discs = 4 stacks of {per} per gap × {gaps} gaps ({} mm each).",
                    4 * per as usize * gaps,
                    mm(gap.get())
                ),
                "1. Each layer except the front has its number scored at the bottom of its rim (1 = back). Start with layer 1 face up and glue a stack of spacers on each scored circle.".to_owned(),
                format!("2. Add layers 2 to {n} in order, hang holes lined up at the top; glue spacers on each layer's scored circles before the next."),
                "3. Seal both faces of each layer equally before assembly.".to_owned(),
            ]
        }
    }
}

/// Drawing tolerance for the printed glue maps, µm (a 180 px drawing of a
/// 260 mm piece is 1.4 mm per pixel).
const MAP_TOL: i32 = 100;

/// The assembly sheet's glue-dot maps: one per glued layer that has a glue
/// zone (every layer but the front), back to front. Empty for spaced pieces.
pub fn glue_maps(piece: &Piece, eval: &Evaluation) -> Vec<GlueMap> {
    let Outline::Circle { diameter } = piece.outline else {
        return Vec::new();
    };
    let contours = |shapes: &[Shape]| -> Vec<Contour> {
        shapes
            .iter()
            .flatten()
            .filter_map(|p| refit(p, true, MAP_TOL))
            .collect()
    };
    eval.layers
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let g = l.glue.as_ref()?;
            Some(GlueMap {
                number: u32::try_from(i + 1).ok()?,
                radius: diameter.get() / 2,
                material: contours(&l.written.written().material),
                zone: contours(&g.glue().zone),
            })
        })
        .collect()
}

fn place(cs: &[Contour], (x, y): (i32, i32)) -> Vec<Contour> {
    cs.iter().map(|c| c.translated(x, y)).collect()
}

/// S13: the gate, then the sheet.
pub fn export(
    piece: &Piece,
    eval: &Evaluation,
    acks: &BTreeSet<IssueId>,
) -> Result<Result<Sheet, Vec<Blocked>>, EvalError> {
    if let Err(why) = gate(eval, acks) {
        return Ok(Err(why));
    }
    let Some(layout) = layout(piece, eval.setup.thickness) else {
        return Ok(Err(vec![Blocked::Outline]));
    };
    let s = eval.setup;
    let (mut engrave, mut score, mut cut, mut release) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if !layout.spacer_at.is_empty() {
        let disc = cut_holes(&[spacer_disc(Point::new(0, 0))], &[], TOL_FULL, s.min_gap)?;
        let (sc, sr) = emit(&disc.material, s.kerf_inner, s.kerf_release)?;
        for &at in &layout.spacer_at {
            cut.extend(place(&sc, at));
            release.extend(place(&sr, at));
        }
    }
    for (layer, &at) in eval.layers.iter().zip(&layout.layer_at) {
        let w = layer.written.written();
        let (c, r) = emit(&w.material, s.kerf_inner, s.kerf_release)?;
        cut.extend(place(&c, at));
        release.extend(place(&r, at));
        // Score lines are written at design size: a locator, not a cut.
        score.extend(place(&w.score, at));
        engrave.extend(place(&glue_engrave(piece, layer), at));
    }
    // Cut order within each layer (PLAN §7.1): every contour starts at a
    // corner; holes are spread sheet-wide so heat can leave between nearby cuts.
    let cut = heat_spread(
        cut.into_iter().map(corner_start).collect(),
        HEAT_DIST,
        HEAT_RECENT,
    );
    let release: Vec<Contour> = release.into_iter().map(corner_start).collect();
    let paths = [
        (Op::Engrave, engrave),
        (Op::Score, score),
        (Op::Cut, cut),
        (Op::Release, release),
    ]
    .into_iter()
    .filter(|(_, c)| !c.is_empty())
    .map(|(op, contours)| PathItem { op, contours })
    .collect();
    Ok(Ok(Sheet {
        doc: Document {
            width_um: layout.width,
            height_um: layout.height,
            paths,
        },
        layout,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::{profiles, stack_piece};
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn the_stack_exports_and_lints() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        let sheet = export(&p, &e, &BTreeSet::new()).unwrap().unwrap();
        assert_eq!(
            (sheet.layout.width, sheet.layout.height),
            (255_000, 143_000)
        );
        assert_eq!(sheet.layout.spacer_at.len(), 8);
        let svg = write(&sheet.doc);
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
    }

    #[test]
    fn glued_layers_get_a_glue_engrave_except_the_front() {
        let sheet = |glue_map: bool| {
            let mut p = stack_piece(6_000);
            p.assembly = Assembly::Glued;
            p.make.glue_map = glue_map;
            let e = Evaluator::new(64 << 20)
                .evaluate(&p, &profiles(), Lod::Full)
                .unwrap();
            assert!(e.layers[0].glue.is_some() && e.layers[1].glue.is_none());
            let acks = e.issues.iter().map(|i| i.id).collect();
            export(&p, &e, &acks).unwrap().unwrap()
        };
        let on = sheet(true);
        assert_eq!(on.doc.paths[0].op, Op::Engrave, "engrave runs first");
        let svg = write(&on.doc);
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        // Only on the back layer: every engrave point is left of the front layer.
        let front_left = on.layout.layer_at[1].0 - 60_000;
        assert!(
            on.doc.paths[0]
                .contours
                .iter()
                .all(|c| c.start.x < front_left)
        );
        let mut p = stack_piece(6_000);
        p.assembly = Assembly::Glued;
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        let maps = glue_maps(&p, &e);
        assert_eq!(maps.len(), 1, "the back layer only");
        assert!(!maps[0].zone.is_empty());
        let off = sheet(false);
        assert!(off.doc.paths.iter().all(|p| p.op != Op::Engrave));
    }

    #[test]
    fn coarse_evaluations_never_export() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Coarse)
            .unwrap();
        assert_eq!(
            export(&p, &e, &BTreeSet::new()).unwrap().unwrap_err(),
            vec![Blocked::NotFull]
        );
    }

    #[test]
    fn notes_block_until_each_is_acknowledged() {
        let p = stack_piece(24_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        let mut acks: BTreeSet<IssueId> = BTreeSet::new();
        assert_eq!(
            export(&p, &e, &acks).unwrap().unwrap_err(),
            vec![Blocked::Unacked(5)]
        );
        acks.extend(e.issues.iter().take(4).map(|i| i.id));
        assert_eq!(
            export(&p, &e, &acks).unwrap().unwrap_err(),
            vec![Blocked::Unacked(1)]
        );
        acks.extend(e.issues.iter().map(|i| i.id));
        assert!(export(&p, &e, &acks).unwrap().is_ok());
    }
}

/// What a nested part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A layer (index, back = 0).
    Layer(usize),
    /// A spacer disc.
    Spacer,
}

/// One sheet of a nested export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NestedSheet {
    /// The document for this sheet (stock-sized).
    pub doc: Document,
    /// What is on it, in cut order.
    pub parts: Vec<PartKind>,
}

/// Why nested export was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NestBlocked {
    /// The export gate.
    Gate(Vec<Blocked>),
    /// A part doesn't fit the stock.
    TooBig(String),
}

/// S13 for pieces bigger than one sheet: the gate, then the parts nested onto
/// `stock`-sized sheets (shelf packing; PLAN §7.2) in **cut order**: layers
/// front first (the most detailed and most likely to fail, so a failure
/// wastes one sheet), then the spacers.
pub fn export_sheets(
    piece: &Piece,
    eval: &Evaluation,
    acks: &BTreeSet<IssueId>,
    stock: (i32, i32),
) -> Result<Result<Vec<NestedSheet>, NestBlocked>, EvalError> {
    if let Err(why) = gate(eval, acks) {
        return Ok(Err(NestBlocked::Gate(why)));
    }
    let Some(layout) = layout(piece, eval.setup.thickness) else {
        return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
    };
    let Outline::Circle { diameter } = piece.outline else {
        return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
    };
    let d = diameter.get();
    let s = eval.setup;
    // Parts in cut order.
    let mut kinds: Vec<PartKind> = (0..eval.layers.len()).rev().map(PartKind::Layer).collect();
    kinds.extend(std::iter::repeat_n(
        PartKind::Spacer,
        layout.spacer_at.len(),
    ));
    let boxes: Vec<(i32, i32)> = kinds
        .iter()
        .map(|k| match k {
            PartKind::Layer(_) => (d, d),
            PartKind::Spacer => (SPACER.0, SPACER.0),
        })
        .collect();
    let placed = match ll_gen::nest::shelf(&boxes, stock, MARGIN, SPACER_SPACING) {
        Ok(p) => p,
        Err(e) => return Ok(Err(NestBlocked::TooBig(e.to_string()))),
    };
    let disc = cut_holes(&[spacer_disc(Point::new(0, 0))], &[], TOL_FULL, s.min_gap)?;
    let spacer = emit(&disc.material, s.kerf_inner, s.kerf_release)?;
    let sheets = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
    let mut out = Vec::with_capacity(sheets);
    for sheet in 0..sheets {
        let (mut engrave, mut score, mut cut, mut release, mut parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (kind, p) in kinds.iter().zip(&placed).filter(|(_, p)| p.sheet == sheet) {
            parts.push(*kind);
            match kind {
                PartKind::Layer(i) => {
                    let at = (p.x + d / 2, p.y + d / 2);
                    let w = eval.layers[*i].written.written();
                    let (c, r) = emit(&w.material, s.kerf_inner, s.kerf_release)?;
                    cut.extend(place(&c, at));
                    release.extend(place(&r, at));
                    score.extend(place(&w.score, at));
                    engrave.extend(place(&glue_engrave(piece, &eval.layers[*i]), at));
                }
                PartKind::Spacer => {
                    let at = (p.x + SPACER.0 / 2, p.y + SPACER.0 / 2);
                    cut.extend(place(&spacer.0, at));
                    release.extend(place(&spacer.1, at));
                }
            }
        }
        let cut = heat_spread(
            cut.into_iter().map(corner_start).collect(),
            HEAT_DIST,
            HEAT_RECENT,
        );
        let release: Vec<Contour> = release.into_iter().map(corner_start).collect();
        let paths = [
            (Op::Engrave, engrave),
            (Op::Score, score),
            (Op::Cut, cut),
            (Op::Release, release),
        ]
        .into_iter()
        .filter(|(_, c)| !c.is_empty())
        .map(|(op, contours)| PathItem { op, contours })
        .collect();
        out.push(NestedSheet {
            doc: Document {
                width_um: stock.0,
                height_um: stock.1,
                paths,
            },
            parts,
        });
    }
    Ok(Ok(out))
}

#[cfg(test)]
mod nested_tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::{profiles, stack_piece};
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn the_stack_nests_front_first_with_spacers_after() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        // A sheet that takes one 120 mm layer at a time.
        let sheets = export_sheets(&p, &e, &BTreeSet::new(), (140_000, 140_000))
            .unwrap()
            .unwrap();
        assert_eq!(sheets[0].parts, vec![PartKind::Layer(1)], "front first");
        assert_eq!(sheets[1].parts[0], PartKind::Layer(0));
        let spacers: usize = sheets
            .iter()
            .map(|s| s.parts.iter().filter(|k| **k == PartKind::Spacer).count())
            .sum();
        assert_eq!(spacers, 8);
        for s in &sheets {
            let svg = write(&s.doc);
            assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        }
    }

    #[test]
    fn a_piece_bigger_than_the_stock_is_refused() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, &profiles(), Lod::Full)
            .unwrap();
        assert!(matches!(
            export_sheets(&p, &e, &BTreeSet::new(), (100_000, 100_000)).unwrap(),
            Err(NestBlocked::TooBig(_))
        ));
    }
}
