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

use crate::pipeline::{EvalError, Evaluation, Kerf, LayerResult, SPACER, TOL_FULL, spacer_disc};
use ll_core::compose::cut_holes;
use ll_core::finalize::refit;
use ll_core::flatten::{area2, flatten};
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean, offset, total_area2};
use ll_export::assembly::GlueMap;
use ll_export::order::{HEAT_DIST, HEAT_RECENT, corner_start, heat_spread};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_model::issue::{IssueId, Severity};
use ll_model::offcut::{Free, Offcut};
use ll_model::project::{Assembly, Outline, Piece};
use ll_model::words::count;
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
                "Not written: {} to check. Re-run with --accept-notes to cut as is.",
                count(*n, "note")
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
    /// Spacers stacked per gap (the assembly's gap).
    pub spacers_per_gap: u32,
    /// Spacers stacked in each gap, back to front.
    pub spacers_by_gap: Vec<u32>,
}

/// The layout for `piece` on stock `thickness` µm thick.
pub fn layout(piece: &Piece, thickness: i32) -> Option<Layout> {
    let (w, h) = piece.outline.size();
    let n = i32::try_from(piece.layers.len()).ok()?;
    let discs = |gap: i32| u32::try_from((gap + thickness - 1) / thickness).unwrap_or(0);
    let spaced = n > 1 && thickness > 0 && !piece.make.combs;
    let per_gap = match piece.assembly {
        Assembly::Spaced { gap } if spaced => discs(gap.get()),
        _ => 0,
    };
    let by_gap: Vec<u32> = if spaced {
        piece.gap_list().into_iter().map(discs).collect()
    } else {
        Vec::new()
    };
    let count = 4 * i32::try_from(by_gap.iter().sum::<u32>()).ok()?;
    let s = SPACER.0;
    let row = count * (s + SPACER_SPACING) - SPACER_SPACING;
    let width = (MARGIN * (n + 1) + n * w).max(2 * MARGIN + row);
    let height = 2 * MARGIN + h + if count > 0 { MARGIN + s } else { 0 };
    let row_y = 2 * MARGIN + h + s / 2;
    Some(Layout {
        width,
        height,
        layer_at: (0..n)
            .map(|i| (MARGIN * (i + 1) + w * i + w / 2, MARGIN + h / 2))
            .collect(),
        spacer_at: (0..count)
            .map(|i| (MARGIN + s / 2 + i * (s + SPACER_SPACING), row_y))
            .collect(),
        spacers_per_gap: per_gap,
        spacers_by_gap: by_gap,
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
fn emit(material: &[Shape], kerf: Kerf) -> Result<(Vec<Contour>, Vec<Contour>), EvalError> {
    emit_tabbed(material, kerf, false)
}

/// A material's cut paths with `kerf` applied, as every export cuts them:
/// (inner cuts, outlines). For pieces made outside the pipeline (sound
/// waves).
///
/// # Errors
/// A geometry failure.
pub fn kerfed(material: &[Shape], kerf: Kerf) -> Result<(Vec<Contour>, Vec<Contour>), String> {
    emit(material, kerf).map_err(|e| e.to_string())
}

/// Offsets by `kx/2` across X and `ky/2` across Y: an elliptical offset,
/// done exactly as a circular one in coordinates with Y scaled by kx/ky
/// (a diode's spot is rectangular, so its kerf differs by axis).
fn offset_xy(shapes: &[Shape], (kx, ky): (i32, i32)) -> Result<Vec<Shape>, EvalError> {
    if kx == ky || kx <= 0 || ky <= 0 {
        return Ok(offset(shapes, kx.max(ky) / 2, TOL_FULL)?);
    }
    let (a, b) = (i64::from(kx), i64::from(ky));
    let scale = |shapes: &[Shape], num: i64, den: i64| -> Vec<Shape> {
        shapes
            .iter()
            .map(|sh| {
                sh.iter()
                    .map(|ring| {
                        let mut r: Vec<Point> = ring
                            .iter()
                            .map(|p| {
                                let y = (i64::from(p.y) * num * 2 + den).div_euclid(den * 2);
                                Point::new(p.x, i32::try_from(y).unwrap_or(p.y))
                            })
                            .collect();
                        r.dedup();
                        r
                    })
                    .collect()
            })
            .collect()
    };
    let grown = offset(&scale(shapes, a, b), kx / 2, TOL_FULL)?;
    Ok(scale(&grown, b, a))
}

/// Micro-tab width left uncut in a tabbed outline, µm (PLAN §7.1: 0.3–0.5 mm).
pub const TAB_WIDTH: i32 = 400;
/// Where the tabs go on the outline, degrees (y down: 90° is the bottom):
/// clear of the hang hole (270°), the label (90°) and the pins (0°, 150°).
pub const TAB_ANGLES: [f64; 4] = [45.0, 135.0, 225.0, 315.0];

fn wrap(a: f64) -> f64 {
    let t = core::f64::consts::TAU;
    let r = a - t * libm::floor(a / t);
    if r > core::f64::consts::PI { r - t } else { r }
}

/// Splits a closed ring (centred on the origin) at the tab windows into open
/// pieces; a gap of `gap` µm along the outline is left at each tab angle.
/// Returns the ring whole (one closed piece) when it can't be tabbed.
pub fn split_tabs(ring: &[Point], gap: i32) -> Vec<(Vec<Point>, bool)> {
    let n = ring.len();
    if n < 3 {
        return vec![(ring.to_vec(), true)];
    }
    let f = |p: Point| (f64::from(p.x), f64::from(p.y));
    let r = ring
        .iter()
        .map(|&p| libm::hypot(f(p).0, f(p).1))
        .sum::<f64>()
        / f64::from(u32::try_from(n).unwrap_or(1));
    if r <= f64::from(gap) {
        return vec![(ring.to_vec(), true)];
    }
    let h = libm::asin(f64::from(gap) / 2.0 / r);
    let centres: Vec<f64> = TAB_ANGLES.iter().map(|d| d.to_radians()).collect();
    let in_window = |a: f64| centres.iter().any(|&c| wrap(a - c).abs() < h);
    let bounds: Vec<f64> = centres.iter().flat_map(|&c| [c - h, c + h]).collect();
    let ang = |p: (f64, f64)| libm::atan2(p.1, p.0);
    // The ring with a vertex inserted wherever an edge crosses a window edge.
    let mut pts: Vec<Point> = Vec::with_capacity(n + bounds.len());
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        pts.push(p);
        let (fp, fq) = (f(p), f(q));
        let (ap, d) = (ang(fp), wrap(ang(fq) - ang(fp)));
        let mut cuts: Vec<f64> = bounds
            .iter()
            .filter_map(|&b| {
                let e = wrap(b - ap);
                if d == 0.0 || e * d <= 0.0 || e.abs() >= d.abs() {
                    return None;
                }
                // p + t(q − p) on the ray at angle b.
                let (bx, by) = (libm::cos(b), libm::sin(b));
                let (dx, dy) = (fq.0 - fp.0, fq.1 - fp.1);
                let den = bx * dy - by * dx;
                (den != 0.0).then(|| -(bx * fp.1 - by * fp.0) / den)
            })
            .filter(|t| *t > 0.0 && *t < 1.0)
            .collect();
        cuts.sort_by(f64::total_cmp);
        for t in cuts {
            #[expect(clippy::cast_possible_truncation, reason = "between two i32 points")]
            let c = Point::new(
                libm::round(fp.0 + t * (fq.0 - fp.0)) as i32,
                libm::round(fp.1 + t * (fq.1 - fp.1)) as i32,
            );
            if pts.last() != Some(&c) {
                pts.push(c);
            }
        }
    }
    let m = pts.len();
    let seg_in: Vec<bool> = (0..m)
        .map(|i| {
            let (a, b) = (f(pts[i]), f(pts[(i + 1) % m]));
            in_window(ang(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)))
        })
        .collect();
    let Some(k) = (0..m).find(|&i| seg_in[i] && !seg_in[(i + 1) % m]) else {
        return vec![(ring.to_vec(), true)];
    };
    let mut out = Vec::new();
    let mut run: Vec<Point> = Vec::new();
    for s in 1..=m {
        let i = (k + s) % m;
        if seg_in[i] {
            if run.len() >= 2 {
                out.push((std::mem::take(&mut run), false));
            }
            run.clear();
        } else {
            if run.is_empty() {
                run.push(pts[i]);
            }
            run.push(pts[(i + 1) % m]);
        }
    }
    if run.len() >= 2 {
        out.push((run, false));
    }
    out
}

/// [`emit`], with micro-tabs in the outline when `tabs` is set.
fn emit_tabbed(
    material: &[Shape],
    kerf: Kerf,
    tabs: bool,
) -> Result<(Vec<Contour>, Vec<Contour>), EvalError> {
    let inner = offset_xy(material, kerf.inner)?;
    let outer = if kerf.release == kerf.inner {
        inner.clone()
    } else {
        offset_xy(material, kerf.release)?
    };
    let kerf_release = (kerf.release.0 + kerf.release.1) / 2;
    let pick = |shapes: &[Shape], holes: bool| -> Vec<Contour> {
        shapes
            .iter()
            .flatten()
            .filter(|p| (area2(p) < 0) == holes)
            // Finalize: fit true arcs back onto the polyline (ADR-0007).
            .filter_map(|p| refit(p, true, TOL_FULL))
            .collect()
    };
    if !tabs {
        return Ok((pick(&inner, true), pick(&outer, false)));
    }
    // The cut ends burn half a kerf further each: the wood left is TAB_WIDTH.
    let gap = TAB_WIDTH + kerf_release;
    // Only the outline (the largest outer ring) gets tabs; islands don't.
    let rings: Vec<&Vec<Point>> = outer.iter().flatten().filter(|p| area2(p) >= 0).collect();
    let outline = rings
        .iter()
        .enumerate()
        .max_by_key(|(_, p)| area2(p))
        .map(|(k, _)| k);
    let release = rings
        .iter()
        .enumerate()
        .flat_map(|(k, p)| {
            if Some(k) == outline {
                split_tabs(p, gap)
            } else {
                vec![((*p).clone(), true)]
            }
        })
        .filter_map(|(p, closed)| refit(&p, closed, TOL_FULL))
        .collect();
    Ok((pick(&inner, true), release))
}

/// A layer's face engraving (engrave textures; op 00, on its top face,
/// before its cuts), filled.
fn face_engrave(layer: &LayerResult) -> Vec<Contour> {
    layer
        .written
        .written()
        .engrave
        .iter()
        .flatten()
        .filter_map(|p| refit(p, true, TOL_FULL))
        .collect()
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

const TAB_STEP: &str = "Tabs: each layer behind the front stays held in its sheet by 4 small uncut tabs (0.4 mm). Lift the sheet off the bed in one piece, cut the tabs with a craft knife from the back, and sand the nubs flush.";

/// The assembly sheet's steps for `piece` (spaced or glued), with `sheets`
/// cut files of `stock` µm and stock `thickness` µm. Shared by the CLI and
/// the app so both print the same instructions.
pub fn assembly_steps(
    piece: &Piece,
    sheets: usize,
    stock: (i32, i32),
    thickness: i32,
) -> Vec<String> {
    let mut steps = assembly_steps_without_frame(piece, sheets, stock, thickness);
    if !piece.make.printed_layers.is_empty() {
        // A mixed stack: the printed plates take their layers' places.
        let mut l: Vec<String> = piece
            .make
            .printed_layers
            .iter()
            .map(|p| {
                format!(
                    "{} (L{}_plate.3mf, {})",
                    p.layer + 1,
                    p.layer + 1,
                    p.filament.name
                )
            })
            .collect();
        l.sort();
        steps.insert(
            1,
            format!(
                "Printed layers: {} are printed, not cut. Print each plate face up as it comes, and stack it in its layer's place, the same way up as the cut layers.",
                l.join(", ")
            ),
        );
    }
    if piece.make.backlit {
        let discs = |gap: i32| {
            if thickness > 0 {
                (gap + thickness - 1) / thickness
            } else {
                0
            }
        };
        let per = discs(crate::backlit::DIFFUSER_GAP);
        let diffuser = if crate::backlit::diffuser_printed(piece) {
            format!(
                "the printed diffuser (diffuser.3mf: {} mm of white PLA, printed flat on the textured plate with every layer solid, one wall loop and no ironing)",
                ll_export::svg::write::mm(crate::backlit::diffuser_thickness(piece))
            )
        } else {
            "an opal (white) acrylic diffuser".to_owned()
        };
        let light = match crate::backlight::of(piece) {
            Some(m) => {
                format!(
                    "Then the light board (light_board.svg, cut from the stock): stick the {} strip along its {} scored lines, each a whole number of LEDs long, starting at the end with the tick (data in) and going the way the runs snake, top to bottom; link each run's end to the next run's start with three short wires (5 V, data, ground), so one data line feeds all {} LEDs. Glue 4 stacks of {} spacers ({} mm) on the diffuser's back and stand the board on them, strips facing the diffuser, so the dots blend into an even glow.",
                    m.strip.name,
                    m.runs.len(),
                    m.leds(),
                    discs(m.distance),
                    ll_export::svg::write::mm(m.distance)
                ) + &crate::baffles::step(piece, &m, thickness)
            }
            None => {
                "Put the light behind the diffuser (an LED panel, a strip grid or a light box)."
                    .to_owned()
            }
        };
        steps.push(format!(
            "Backlit: there is no solid back. Glue 4 stacks of {per} spacers ({} mm) on the back of layer 1, behind the scored circles, and stand {diffuser} on them. {light} The diffuser spreads the light so no single LED shows through the lace.",
            ll_export::svg::write::mm(crate::backlit::DIFFUSER_GAP)
        ));
    }
    if crate::frame_print::frame_printed(piece) {
        steps.push(crate::frame_print::step(piece, stock, thickness));
    }
    if let Some(extra) = frame_rings(piece, stock, thickness) {
        let n = piece.layers.len();
        let insert = crate::hanger::glue_step();
        steps.push(format!(
            "Frame: {} rings ({n} cut around the layers, {extra} on their own) and a front lip. Glue the rings in a flat stack under a board and weight. Once the stack of layers is done, set it into the frame from the front, back layer first and hang hole at the top, and glue the lip on top, its inner edge 3 mm over the front layer's rim. A few dots of glue where the back layer's edge meets the bottom ring hold the stack. {}",
            n + extra,
            if crate::hanger::keyhole_printed(piece) {
                insert.as_str()
            } else if frame_back(piece, true) {
                "Then glue the back panel onto the back ring, scored face out (it's cut mirrored, so it matches the frame once turned over) and its scored rectangle at the top. Glue the pocket plate (the wide slot) inside the rectangle, then the keyhole plate on it, slots lined up and rising from the round hole. Hang it on a nail or screw whose head goes through the round hole and slides up the slot."
            } else {
                "Hang it from the back layer's hang hole as before."
            }
        ));
    }
    if let Some(l) = led_step(piece) {
        steps.push(l);
    }
    steps
}

/// The smallest common supply rating, A, that gives `watts` at `volts` with
/// a fifth to spare.
#[must_use]
pub fn led_supply_amps(watts: f64, volts: u32) -> u32 {
    const SIZES: [u32; 12] = [1, 2, 3, 4, 5, 6, 8, 10, 15, 20, 30, 40];
    let need = watts * 1.2 / f64::from(volts.max(1));
    SIZES
        .into_iter()
        .find(|&a| f64::from(a) >= need)
        .unwrap_or_else(|| {
            #[expect(clippy::cast_possible_truncation, reason = "a supply's amps")]
            #[expect(clippy::cast_sign_loss, reason = "positive")]
            let a = libm::ceil(need) as u32;
            a
        })
}

/// The length of one LED ring round the piece's outline, µm.
#[must_use]
pub fn ring_length(piece: &Piece) -> i32 {
    let Some(c) = crate::pipeline::outline_contour(&piece.outline) else {
        return 0;
    };
    let pts = flatten(&c, TOL_FULL);
    let len: f64 = pts
        .iter()
        .zip(pts.iter().cycle().skip(1))
        .map(|(a, b)| libm::hypot(f64::from(b.x - a.x), f64::from(b.y - a.y)))
        .sum();
    #[expect(clippy::cast_possible_truncation, reason = "a piece's outline")]
    let len = libm::ceil(len) as i32;
    len
}

/// The assembly step for the piece's LED rings, if it has any.
fn led_step(piece: &Piece) -> Option<String> {
    let n = piece.layers.len();
    let rings: Vec<String> = piece
        .make
        .led_rings
        .iter()
        .filter(|r| usize::try_from(r.gap).is_ok_and(|g| g + 1 < n))
        .filter_map(|r| {
            let s = r.strip()?;
            let g = usize::try_from(r.gap).ok()?;
            Some(format!(
                "{} between layers {} and {} (a {} mm gap for its {} mm strip)",
                if r.width_um.is_some() {
                    "a strip"
                } else {
                    s.name
                },
                g + 1,
                g + 2,
                ll_export::svg::write::mm(piece.gap(g).unwrap_or(0)),
                ll_export::svg::write::mm(s.width)
            ))
        })
        .collect();
    if rings.is_empty() {
        return None;
    }
    Some(format!(
        "LEDs: each ring is a strip about {} mm long, {}, LEDs facing in, before the layer in front of it goes on; {} Rings: {}.",
        ll_export::svg::write::mm(ring_length(piece)),
        if piece.make.ring_grooves && crate::frame_print::frame_printed(piece) {
            "pressed into its groove round the inside of the printed frame's wall, flush with the wall (warm the strip's back in your hand first so it bends)"
        } else {
            "stuck on its edge round the inside of the frame wall (or round the comb spines)"
        },
        if crate::frame_print::frame_printed(piece) {
            "start and end each ring at the bottom, where the printed frame's wall has a channel for the wires, and run every ring's wires down the channel to the back (the back panel has a hole over it)."
        } else {
            "lead its wires out between the comb or spacer and the wall to the back."
        },
        join_words(&rings.iter().map(String::as_str).collect::<Vec<_>>())
    ))
}

fn assembly_steps_without_frame(
    piece: &Piece,
    sheets: usize,
    stock: (i32, i32),
    thickness: i32,
) -> Vec<String> {
    use ll_export::svg::write::mm;
    let n = piece.layers.len();
    let cut = format!(
        "Cut the sheets in file order (front layer first): {} of {} × {} mm.",
        count(sheets, "sheet"),
        mm(stock.0),
        mm(stock.1)
    );
    let hold = "Hold-down: the small crosses scored in the waste beside each layer mark where pins or magnets go. Put one on each before the cuts start, so the sheet can't lift as it is cut free.".to_owned();
    if n == 1 {
        // A single layer (an ornament or a set of them): nothing to stack.
        return vec![
            cut,
            hold,
            "Lift the parts out once the sheet is done; wipe off smoke residue with alcohol and spray-finish if you like. A ribbon or hook goes through the hang hole.".to_owned(),
        ];
    }
    match piece.assembly {
        Assembly::Glued => {
            let mut steps = vec![cut, hold];
            let pinned = piece.make.pins && n > 1;
            if pinned {
                steps.push(format!(
                    "Pins: 2 lengths of 3 mm dowel or brass rod, {} mm long (through every layer behind the front, less 1 mm).",
                    mm((i32::try_from(n).unwrap_or(2) - 1) * thickness - 1_000)
                ));
            }
            if fenced(piece, stock) && frame_rings(piece, stock, thickness).is_none() {
                steps.push(format!(
                    "Fence: each layer behind the front is cut with an 8 mm ring around it. Glue the {} rings in a stack on a flat base board (waxed paper on top of the board), then drop each layer into the fence as you glue it; the fence holds the outline while the glue sets.",
                    n - 1
                ));
            }
            if let Ok(Some(j)) = crate::jig::jig_corners(piece, stock, thickness) {
                steps.push(format!(
                    "Jig corners: the piece is too big for a whole fence ring on the sheet, so 2 printed L-shaped corners ({} mm tall, 0.2 mm clear of the outline) hug two opposite corners. Stick them to a flat base board (waxed paper on top) with double-sided tape around layer 1, as it lies in the cut file, and put a strip of tape on their inner faces so squeeze-out doesn't stick; drop each layer in between them as you glue it. The front layer stands above them, so the board and weights press it flat.",
                    ll_export::svg::write::mm(j.height)
                ));
            } else if corner_locators(piece, stock)
                && frame_rings(piece, stock, thickness).is_none()
            {
                steps.push(format!(
                    "Corner locators: the piece is too big for a whole fence ring on the sheet, so each course is 2 L-shaped locators that hug two opposite corners ({} in all, 0.2 mm clear of the outline). Glue the first pair to a flat base board (waxed paper on top) around layer 1, then each next pair on top; drop each layer in between them as you glue it.",
                    2 * (n - 1)
                ));
            }
            if let Some(k) = fence_segments(piece, stock) {
                steps.push(format!(
                    "Fence: the whole ring doesn't fit the sheet, so each ring is cut as {k} arcs ({} in all, 8 mm wide, 0.2 mm clear of the layer). On a flat base board (waxed paper on top), set layer 1 down, lay {k} arcs end to end around it as the first course and glue them to the board. Glue each next course on top with its joints over the middle of the arcs below, like brickwork, so the courses lock together; drop each layer in as you glue it. Glue the arcs to each other, never to the layers.",
                    k * u32::try_from(n - 1).unwrap_or(1)
                ));
            }
            if piece.make.tabs {
                steps.push(TAB_STEP.to_owned());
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
        Assembly::Spaced { gap } if piece.make.combs => {
            let in_frame = crate::frame_print::frame_printed(piece);
            let sites = crate::combs::sites(&piece.outline);
            let places: Vec<&str> = sites
                .iter()
                .map(|s| crate::combs::place_words(s.name))
                .collect();
            vec![
                cut,
                hold,
                format!(
                    "Combs: print {} edge combs (combs.3mf) flat in {}, Bambu Studio's elephant-foot compensation at 0 (the combs allow for it). Each slot fits its own layer{} and every finger holds {}.",
                    sites.len(),
                    crate::filament::structural(piece).name,
                    if piece.make.comb_ribs {
                        ", with a crush rib on each wall that gives as the layer goes in (a sheet up to 0.3 mm thinner or thicker than its slot still holds),"
                    } else {
                        ""
                    },
                    {
                        let g = piece.gap_list();
                        if g.windows(2).all(|w| w[0] == w[1]) {
                            format!("the {} mm gap", mm(g.first().copied().unwrap_or(gap.get())))
                        } else {
                            format!(
                                "its own gap ({} mm, back to front)",
                                g.iter().map(|&x| mm(x)).collect::<Vec<_>>().join(", ")
                            )
                        }
                    }
                ),
                if piece.make.tabs { TAB_STEP.to_owned() } else { String::new() },
                if in_frame {
                    format!(
                        "1. Stand the combs on their open ends (the front: the end slot has no finger beyond it), slots up, the combs at the {} of the layers, and push layer {} into the lowest closed slot of each.",
                        join_words(&places),
                        n - 1
                    )
                } else {
                    format!(
                        "1. Stand the combs with their slots up and push layer 1 (the back) into the first slot of each, the combs at the {} of the layer.",
                        join_words(&places)
                    )
                },
                if in_frame {
                    format!(
                        "2. {}The front layer (layer {n}) goes into the frame first, and the combs' open front slots take it there (the Frame step below). No glue: the frame's notches and lip hold the combs and the front layer.",
                        if n > 2 {
                            format!("Push layers {} down to 1 (the back) into the next slots in order, hang holes lined up at the top. ", n - 2)
                        } else {
                            String::new()
                        }
                    )
                } else {
                    format!(
                        "2. Push layers 2 to {n} into the next slots in order, hang holes lined up at the top. The combs hold by their slots; a drop of {} in each slot makes it permanent (not wood glue: it can't grip the printed comb), and without glue the stack comes apart for cleaning.",
                        ll_model::join::adhesive(ll_model::join::Stuff::Pla, ll_model::join::Stuff::Wood)
                    )
                },
                "3. Seal both faces of each layer equally before assembly.".to_owned(),
            ]
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect()
        }
        Assembly::Spaced { gap } => {
            let by_gap = layout(piece, thickness).map_or_else(Vec::new, |l| l.spacers_by_gap);
            let gaps = n.saturating_sub(1);
            let total: u32 = 4 * by_gap.iter().sum::<u32>();
            let spacers = if by_gap.windows(2).all(|w| w[0] == w[1]) {
                let per = by_gap.first().copied().unwrap_or(0);
                format!(
                    "Spacers: {total} discs = 4 stacks of {per} per gap × {gaps} gaps ({} mm each).",
                    mm(piece.gap(0).unwrap_or(gap.get()))
                )
            } else {
                let each: Vec<String> = by_gap
                    .iter()
                    .zip(piece.gap_list())
                    .enumerate()
                    .map(|(k, (per, g))| {
                        format!(
                            "4 stacks of {per} between layers {} and {} ({} mm)",
                            k + 1,
                            k + 2,
                            mm(g)
                        )
                    })
                    .collect();
                format!(
                    "Spacers: {total} discs: {}.",
                    join_words(&each.iter().map(String::as_str).collect::<Vec<_>>())
                )
            };
            vec![
                cut,
                hold,
                spacers,
                if piece.make.tabs { TAB_STEP.to_owned() } else { String::new() },
                "1. Each layer except the front has its number scored at the bottom of its rim (1 = back). Start with layer 1 face up and glue a stack of spacers on each scored circle.".to_owned(),
                format!("2. Add layers 2 to {n} in order, hang holes lined up at the top; glue spacers on each layer's scored circles before the next."),
                "3. Seal both faces of each layer equally before assembly.".to_owned(),
            ]
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect()
        }
    }
}

/// "a, b, c and d".
fn join_words(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Drawing tolerance for the printed glue maps, µm (a 180 px drawing of a
/// 260 mm piece is 1.4 mm per pixel).
const MAP_TOL: i32 = 100;

/// The assembly sheet's glue-dot maps: one per glued layer that has a glue
/// zone (every layer but the front), back to front. Empty for spaced pieces.
pub fn glue_maps(piece: &Piece, eval: &Evaluation) -> Vec<GlueMap> {
    let (w, h) = piece.outline.size();
    let half = w.max(h) / 2;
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
                radius: half,
                material: contours(&l.written.written().material),
                zone: contours(&g.glue().zone),
            })
        })
        .collect()
}

fn place(cs: &[Contour], (x, y): (i32, i32)) -> Vec<Contour> {
    cs.iter().map(|c| c.translated(x, y)).collect()
}

/// A counter-clockwise circle of radius `r` at the origin.
fn ring_circle(r: i32) -> Contour {
    let arc = |to| ll_core::geom::Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: false,
    };
    Contour {
        start: Point::new(r, 0),
        segs: vec![arc(Point::new(-r, 0)), arc(Point::new(r, 0))],
        closed: true,
    }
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
        let (sc, sr) = emit(&disc.material, s.kerf)?;
        for &at in &layout.spacer_at {
            cut.extend(place(&sc, at));
            release.extend(place(&sr, at));
        }
    }
    for (i, (layer, &at)) in eval.layers.iter().zip(&layout.layer_at).enumerate() {
        // A printed layer (a mixed stack) isn't cut.
        if piece.make.printed(i).is_some() {
            continue;
        }
        let w = layer.written.written();
        let tabbed = piece.make.tabs
            && !matches!(piece.outline, Outline::Silhouette { .. })
            && i + 1 < eval.layers.len();
        let (c, r) = emit_tabbed(&w.material, s.kerf, tabbed)?;
        cut.extend(place(&c, at));
        release.extend(place(&r, at));
        // Score lines are written at design size: a locator, not a cut.
        score.extend(place(&w.score, at));
        engrave.extend(place(&glue_engrave(piece, layer), at));
        engrave.extend(place(&face_engrave(layer), at));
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
    fn an_led_supply_leaves_a_fifth_over() {
        // 20.7 W at 5 V is 4.1 A, 5.0 A with a fifth over: a 5 A supply.
        assert_eq!(led_supply_amps(20.7, 5), 5);
        // Just over a size goes up one.
        assert_eq!(led_supply_amps(21.0, 5), 6);
        assert_eq!(led_supply_amps(30.0, 12), 3);
        // Past the common sizes, whole amps.
        assert_eq!(led_supply_amps(300.0, 5), 72);
    }

    #[test]
    fn the_stack_exports_and_lints() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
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
                .evaluate(&p, profiles(), Lod::Full)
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
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let maps = glue_maps(&p, &e);
        assert_eq!(maps.len(), 1, "the back layer only");
        assert!(!maps[0].zone.is_empty());
        let off = sheet(false);
        assert!(off.doc.paths.iter().all(|p| p.op != Op::Engrave));
    }

    /// LightBurn golden file (TESTS_TODO): the 2-layer test stack's sheet,
    /// byte for byte. A change here is a change to the cut files: bump the
    /// stage version that caused it, write the "Cut output" changelog line,
    /// then update the hash.
    #[test]
    fn the_stack_sheet_bytes_are_pinned() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let sheet = export(&p, &e, &BTreeSet::new()).unwrap().unwrap();
        let svg = write(&sheet.doc);
        assert_eq!(
            blake3::hash(svg.as_bytes()).to_hex().to_string()[..16].to_owned(),
            STACK_GOLDEN
        );
    }

    const STACK_GOLDEN: &str = "c1c739732f54f660";

    #[test]
    fn kerf_differs_by_axis() {
        // A 20 mm square part: kerf 0.30 across X, 0.10 across Y. The cut
        // path sits half a kerf outside: 20.30 wide, 20.10 tall.
        let sq = vec![vec![
            Point::new(0, 0),
            Point::new(20_000, 0),
            Point::new(20_000, 20_000),
            Point::new(0, 20_000),
        ]];
        let k = Kerf {
            inner: (300, 100),
            release: (300, 100),
        };
        let (_, r) = emit(&[sq], k).unwrap();
        let v: Vec<Point> = r[0].vertices().collect();
        let (x0, x1) = (
            v.iter().map(|p| p.x).min().unwrap(),
            v.iter().map(|p| p.x).max().unwrap(),
        );
        let (y0, y1) = (
            v.iter().map(|p| p.y).min().unwrap(),
            v.iter().map(|p| p.y).max().unwrap(),
        );
        assert!((x1 - x0 - 20_300).abs() <= 2, "width {}", x1 - x0);
        assert!((y1 - y0 - 20_100).abs() <= 2, "height {}", y1 - y0);
    }

    #[test]
    fn coarse_evaluations_never_export() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Coarse)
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
            .evaluate(&p, profiles(), Lod::Full)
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

/// The bill of materials (PLAN §9, M2b: laser + buy) for `piece` cut as
/// `sheets` from `stock` of `material` (its name) `thickness` µm thick.
pub fn bom(
    piece: &Piece,
    sheets: &[NestedSheet],
    stock: (i32, i32),
    thickness: i32,
    material: &str,
) -> Vec<ll_export::bom::Line> {
    bom_woods(piece, sheets, stock, thickness, &[material.to_owned()])
}

/// [`bom`] for a piece cut from more than one wood: `woods[k]` names wood
/// k (0: the piece's own); one sheet line per wood.
pub fn bom_woods(
    piece: &Piece,
    sheets: &[NestedSheet],
    stock: (i32, i32),
    thickness: i32,
    woods: &[String],
) -> Vec<ll_export::bom::Line> {
    bom_priced(piece, sheets, stock, thickness, woods, &[])
}

/// [`bom_woods`] with filament prices per kg
/// ([`ll_print::estimate::parse_prices`]): each filament's line gives its
/// cost where a price applies.
pub fn bom_priced(
    piece: &Piece,
    sheets: &[NestedSheet],
    stock: (i32, i32),
    thickness: i32,
    woods: &[String],
    prices: &[(String, f64)],
) -> Vec<ll_export::bom::Line> {
    use ll_print::estimate::{STRUCTURAL, filament};
    use ll_print::printer::PLA_BASIC_JADE_WHITE;
    let mut tally = ll_print::estimate::Tally::default();
    let material = woods.first().map_or("", String::as_str);
    use ll_export::bom::{Fab, Line};
    use ll_export::svg::write::mm;
    let count = |k: &dyn Fn(&PartKind) -> bool| {
        sheets
            .iter()
            .flat_map(|s| &s.parts)
            .filter(|p| k(p))
            .count()
    };
    let n = piece.layers.len();
    let fresh = sheets
        .iter()
        .filter(|s| s.offcut.is_none() && s.wood == 0)
        .count();
    let leftovers = sheets.iter().filter(|s| s.offcut.is_some()).count();
    let mut out = vec![Line::new(
        Fab::Laser,
        format!(
            "{material}, {} × {} mm sheet, {} mm thick",
            mm(stock.0),
            mm(stock.1),
            mm(thickness)
        ),
        fresh.to_string(),
        if leftovers > 0 {
            let saved = ll_model::words::count(leftovers, "saved leftover");
            format!("plus {saved} for the small parts")
        } else {
            String::new()
        },
    )];
    for (g, name) in woods.iter().enumerate().skip(1) {
        let k = sheets.iter().filter(|s| s.wood == g).count();
        if k > 0 {
            out.push(Line::new(
                Fab::Laser,
                format!(
                    "{name}, {} × {} mm sheet, {} mm thick",
                    mm(stock.0),
                    mm(stock.1),
                    mm(thickness)
                ),
                k.to_string(),
                "for the layers cut from it",
            ));
        }
    }
    let layers = count(&|p| matches!(p, PartKind::Layer(_)));
    out.push(Line::new(
        Fab::Laser,
        if n == 1 { "ornament" } else { "layer" },
        layers.to_string(),
        if n == 1 { "" } else { "front first" },
    ));
    let rings = count(&|p| matches!(p, PartKind::Fence(_)));
    let plain = count(&|p| *p == PartKind::FrameRing);
    if count(&|p| *p == PartKind::FrameLip) > 0 {
        out.push(Line::new(
            Fab::Laser,
            "8 mm frame ring",
            (rings + plain).to_string(),
            format!("{rings} cut around the layers, {plain} on their own"),
        ));
        out.push(Line::new(
            Fab::Laser,
            "frame front lip",
            "1",
            "holds the stack in the frame",
        ));
        if count(&|p| *p == PartKind::FrameBack) > 0 {
            back_panel_lines(
                "glued to the back ring",
                crate::hanger::keyhole_printed(piece),
                &mut out,
                &mut tally,
            );
        }
    } else if rings > 0 {
        out.push(Line::new(
            Fab::Laser,
            "8 mm fence ring",
            rings.to_string(),
            "the gluing jig",
        ));
    }
    if let Ok(Some(j)) = crate::jig::jig_corners(piece, stock, thickness) {
        for solid in &j.solids {
            tally.add(
                j.filament.clone(),
                filament(solid, 1, STRUCTURAL, &j.filament),
            );
        }
        out.push(Line::new(
            Fab::Print,
            format!("jig corner ({} mm tall), {}", mm(j.height), j.filament.name),
            "2",
            format!(
                "the gluing jig: print jig.3mf upright, no supports; {}",
                crate::jig::filament_words(&j)
            ),
        ));
    }
    if crate::frame_print::frame_printed(piece) {
        let made = crate::frame_print::printed_frame(piece, stock, thickness).ok();
        let structural = crate::filament::structural(piece);
        for solid in made.iter().flat_map(|f| &f.solids) {
            tally.add(
                structural.clone(),
                filament(solid, 1, STRUCTURAL, &structural),
            );
        }
        let words = made
            .as_ref()
            .map(|f| format!("; {}", f.words))
            .unwrap_or_default();
        let files = made.map_or_else(
            || "frame.3mf".to_owned(),
            |f| match f.plates.as_slice() {
                [one] => one.clone(),
                [first, .., last] => format!("{first} to {last}"),
                [] => String::new(),
            },
        );
        let n = crate::frame_print::pieces(piece);
        let deep = crate::frame_print::frame_depth(piece, thickness);
        out.push(Line::new(
            Fab::Print,
            format!(
                "frame{} ({} mm deep, its lip 3 mm over the front's rim{}), {}",
                if n > 1 { " piece" } else { "" },
                mm(deep),
                if crate::frame_print::with_combs(piece) {
                    ", notched for the combs"
                } else {
                    ""
                },
                structural.name
            ),
            n.to_string(),
            format!("print {files} front face down, no supports{words}"),
        ));
        if n > 1 {
            out.push(Line::new(
                Fab::Buy,
                format!(
                    "frame pin, 1.75 mm filament, {} mm long",
                    mm(deep + ll_print::frame::LIP)
                ),
                n.to_string(),
                "cut from any 1.75 mm PLA filament: one per joint",
            ));
        }
        if count(&|p| *p == PartKind::FrameBack) > 0 {
            back_panel_lines(
                "screwed to the frame's back edge",
                piece.make.printed_keyhole,
                &mut out,
                &mut tally,
            );
            let k = crate::frame_print::pockets(piece, stock, thickness)
                .ok()
                .flatten()
                .map_or(0, |p| p.at.len());
            out.push(Line::new(
                Fab::Buy,
                "M3 heat-set insert, up to 6 mm long",
                k.to_string(),
                format!(
                    "pressed with a soldering iron into the frame's {} mm pockets",
                    mm(crate::frame_print::insert_hole(piece))
                ),
            ));
            out.push(Line::new(
                Fab::Buy,
                match crate::frame_print::screw_length(thickness) {
                    Some(l) => format!("M3 × {} mm screw, pan or button head", mm(l)),
                    None => "M3 screw, pan or button head".to_owned(),
                },
                k.to_string(),
                "through the back panel into the inserts",
            ));
        }
    }
    let locs = count(&|p| matches!(p, PartKind::Locator(_)));
    if locs > 0 {
        out.push(Line::new(
            Fab::Laser,
            "corner locator",
            locs.to_string(),
            "the gluing jig: 2 per course",
        ));
    }
    let arcs = count(&|p| *p == PartKind::FenceSegment);
    if arcs > 0 {
        out.push(Line::new(
            Fab::Laser,
            "8 mm fence arc",
            arcs.to_string(),
            "the gluing jig, in courses like brickwork",
        ));
    }
    if piece.make.combs && matches!(piece.assembly, Assembly::Spaced { .. }) && n > 1 {
        out.push(Line::new(
            Fab::Print,
            format!("edge comb, {}", crate::filament::structural(piece).name),
            crate::combs::sites(&piece.outline).len().to_string(),
            match crate::combs::combs(
                piece,
                None,
                &vec![thickness; piece.layers.len()],
                crate::combs::fit(piece),
            ) {
                Ok(c) => {
                    let n = u32::try_from(c.sites.len()).unwrap_or(0);
                    tally.add(
                        c.filament.clone(),
                        filament(&c.comb.solid, n, STRUCTURAL, &c.filament),
                    );
                    format!(
                        "holds the layers by their edges; print combs.3mf flat; {}",
                        crate::combs::filament_words(&c)
                    )
                }
                Err(_) => "holds the layers by their edges; print combs.3mf flat".to_owned(),
            },
        ));
    }
    let spacers = count(&|p| *p == PartKind::Spacer);
    if spacers > 0 {
        out.push(Line::new(
            Fab::Laser,
            "8 mm spacer disc",
            spacers.to_string(),
            "glued in stacks between the layers",
        ));
    }
    if matches!(piece.outline, Outline::Circle { .. }) {
        out.push(Line::new(
            Fab::Buy,
            "hold-down pins or magnets",
            "4",
            "on the scored crosses while cutting",
        ));
    }
    // LED strip by type: every ring of it, round the outline (a forward
    // ring round its channel): (strip, total length, rings).
    let ring = ring_length(piece);
    let mut strips: Vec<(ll_model::led::Strip, i32, usize)> = Vec::new();
    let mut add = |s: ll_model::led::Strip, len: i32| match strips
        .iter_mut()
        .find(|(x, _, _)| x.id == s.id && x.width == s.width)
    {
        Some((_, l, k)) => {
            *l += len;
            *k += 1;
        }
        None => strips.push((s, len, 1)),
    };
    for r in &piece.make.led_rings {
        if let Some(s) = r.strip()
            && usize::try_from(r.gap).is_ok_and(|g| g + 1 < n)
        {
            add(s, ring);
        }
    }
    for s in crate::frame_print::front_wash(piece)
        .into_iter()
        .chain(crate::frame_print::back_wash(piece))
    {
        add(s, ring);
    }
    if let Some(s) = crate::front_ring::strip(piece) {
        add(s, crate::front_ring::length(piece));
    }
    // Power at full white, per supply voltage: (volts, watts, all known).
    let mut power: Vec<(u32, f64, bool)> = Vec::new();
    for (s, total, _) in &strips {
        let metres = f64::from(*total) / 1_000_000.0;
        if s.volts == 0 {
            continue;
        }
        let w = metres * f64::from(s.watts_per_metre);
        match power.iter_mut().find(|p| p.0 == s.volts) {
            Some(p) => {
                p.1 += w;
                p.2 &= s.watts_per_metre > 0;
            }
            None => power.push((s.volts, w, s.watts_per_metre > 0)),
        }
    }
    for (s, total, k) in strips {
        let name = if s.id == "custom" {
            format!("LED strip, {} mm wide", mm(s.width))
        } else {
            format!("LED strip, {}", s.name)
        };
        let volts = if s.volts > 0 {
            format!(", {} V", s.volts)
        } else {
            String::new()
        };
        let each = if total == ring * i32::try_from(k).unwrap_or(0) {
            format!("{} mm", mm(ring))
        } else {
            format!("{} mm in all", mm(total))
        };
        out.push(Line::new(
            Fab::Buy,
            name,
            format!("{:.2} m", f64::from(total) / 1_000_000.0),
            format!(
                "{k} ring{} of {each}, one per gap (or front wash or forward ring) it lights{volts}; buy a little over to cut at the marks",
                if k == 1 { "" } else { "s" },
            ),
        ));
    }
    for (volts, watts, known) in power {
        if !known || watts <= 0.0 {
            out.push(Line::new(
                Fab::Buy,
                format!("{volts} V power supply for the LEDs"),
                "1",
                "size it from the strip's watts per metre (not listed for this strip) times its length, plus a fifth",
            ));
            continue;
        }
        let amps = led_supply_amps(watts, volts);
        out.push(Line::new(
            Fab::Buy,
            format!("{volts} V power supply for the LEDs, {amps} A or more"),
            "1",
            format!(
                "the rings draw up to {watts:.0} W ({:.1} A) at full white, and this leaves a fifth over; feed each ring from the supply, and set WLED's (or your controller's) current limit to the supply's",
                watts / f64::from(volts)
            ),
        ));
    }
    if crate::frame_print::back_wash(piece).is_some() {
        out.push(Line::new(
            Fab::Buy,
            "white paint or primer",
            "1",
            if crate::frame_print::screwed_back(piece, stock, thickness) {
                "the back panel's inner face, which the edge-lit back's ring lights"
            } else {
                "the wall behind the piece lights instead without a back panel; paint nothing, or add --frame-back"
            },
        ));
    }
    if let Some(m) = crate::backlight::of(piece) {
        out.push(Line::new(
            Fab::Laser,
            "light board (light_board.svg)",
            "1",
            format!(
                "the piece's shape, its {} strip runs scored on it; stands {} mm behind the diffuser",
                m.runs.len(),
                mm(m.distance)
            ),
        ));
        if piece.make.baffles {
            let (slats, height) = crate::baffles::baffles(piece, &m, thickness);
            out.push(Line::new(
                Fab::Laser,
                "pixel baffles (baffles_*.svg)",
                format!("{}", slats.len()),
                format!(
                    "slats {} mm tall, of the stock; black paint (or a dark stain) on both faces, so they don't glow",
                    mm(height)
                ),
            ));
        }
        out.push(Line::new(
            Fab::Buy,
            format!("LED strip, {}", m.strip.name),
            format!("{:.2} m", f64::from(m.length()) / 1_000_000.0),
            format!(
                "the light board's {} runs, {} LEDs, cut at the marks; plus a little wire to link them",
                m.runs.len(),
                m.leds()
            ),
        ));
        if m.strip.watts_per_metre > 0 && m.strip.volts > 0 {
            let w = m.watts();
            out.push(Line::new(
                Fab::Buy,
                format!(
                    "{} V power supply for the light board, {} A or more",
                    m.strip.volts,
                    led_supply_amps(w, m.strip.volts)
                ),
                "1",
                format!(
                    "the board draws up to {w:.0} W ({:.1} A) at full white, with a fifth to spare; feed power in at both ends of the snake for a long one, and set WLED's current limit to the supply's",
                    w / f64::from(m.strip.volts)
                ),
            ));
        }
    }
    out.push(Line::new(
        Fab::Buy,
        "clear sealer (spray lacquer or shellac)",
        "1",
        "seal the stock before cutting; let it cure 24 h",
    ));
    let combs = piece.make.combs && piece.assembly != Assembly::Glued;
    if n > 1 && combs && !crate::frame_print::frame_printed(piece) {
        // Printed comb ↔ ply: not wood glue (PLAN §9.2's join matrix).
        out.push(Line::new(
            Fab::Buy,
            ll_model::join::adhesive(ll_model::join::Stuff::Pla, ll_model::join::Stuff::Wood),
            "1",
            "a drop in each comb slot, if the stack is to be permanent",
        ));
    }
    if n > 1 && (!combs || piece.make.backlit) {
        out.push(Line::new(
            Fab::Buy,
            "wood glue (PVA)",
            "1",
            if piece.assembly == Assembly::Glued {
                "small dots on the glue zones"
            } else if combs {
                "the diffuser's spacer stacks"
            } else {
                "the spacer stacks"
            },
        ));
    }
    if piece.assembly == Assembly::Glued && n > 1 {
        if piece.make.pins {
            out.push(Line::new(
                Fab::Buy,
                "3 mm dowel or brass rod",
                format!(
                    "2 × {} mm",
                    mm((i32::try_from(n).unwrap_or(2) - 1) * thickness - 1_000)
                ),
                "registration pins",
            ));
        }
        if rings + arcs + locs > 0 {
            let (w, h) = piece.outline.size();
            out.push(Line::new(
                Fab::Buy,
                format!(
                    "flat base board, at least {} × {} mm, and waxed paper",
                    mm(w + 2 * FENCE_WIDTH + 20_000),
                    mm(h + 2 * FENCE_WIDTH + 20_000)
                ),
                "1",
                "the fence is glued to it",
            ));
        }
        out.push(Line::new(
            Fab::Buy,
            "flat board and weights (or clamps)",
            "1",
            "to press the stack while the glue sets",
        ));
    }
    if crate::front_ring::strip(piece).is_some() {
        out.push(Line::new(
            Fab::Print,
            format!(
                "forward ring's band, {}, {} mm",
                PLA_BASIC_JADE_WHITE.name,
                mm(crate::front_ring::band(piece))
            ),
            "1",
            match crate::front_ring::printed_band(piece) {
                Ok((solid, _, words)) => {
                    tally.add(
                        PLA_BASIC_JADE_WHITE,
                        filament(&solid, 1, ll_print::diffuser::SOLID, &PLA_BASIC_JADE_WHITE),
                    );
                    format!("print ring_band.3mf flat, solid; it sits in the frame's front face over the strip; {words}")
                }
                Err(_) => "print ring_band.3mf flat, solid".to_owned(),
            },
        ));
    }
    if crate::backlit::diffuser_printed(piece) {
        out.push(Line::new(
            Fab::Print,
            format!(
                "diffuser, {}, {} mm",
                ll_print::printer::PLA_BASIC_JADE_WHITE.name,
                mm(crate::backlit::diffuser_thickness(piece))
            ),
            "1",
            match crate::backlit::printed_diffuser(piece) {
                Ok((solid, _, words)) => {
                    tally.add(
                        PLA_BASIC_JADE_WHITE,
                        filament(&solid, 1, ll_print::diffuser::SOLID, &PLA_BASIC_JADE_WHITE),
                    );
                    format!("print diffuser.3mf flat, solid; {words}")
                }
                Err(_) => "print diffuser.3mf flat, solid".to_owned(),
            },
        ));
        if crate::backlight::of(piece).is_none() {
            out.push(Line::new(
                Fab::Buy,
                "LED panel, strip grid or light box",
                "1",
                "the light behind the diffuser",
            ));
        }
    } else if piece.make.backlit {
        let (w, h) = piece.outline.size();
        out.push(Line::new(
            Fab::Buy,
            format!(
                "opal (white) acrylic, 2–3 mm, cut to {} × {} mm or the outline",
                mm(w),
                mm(h)
            ),
            "1",
            "the diffuser; a diode laser can't cut it (blue light passes through), so buy it cut or saw it",
        ));
        if crate::backlight::of(piece).is_none() {
            out.push(Line::new(
                Fab::Buy,
                "LED panel, strip grid or light box",
                "1",
                "the light behind the diffuser",
            ));
        }
    }
    for (f, e) in &tally.0 {
        let cost = ll_print::estimate::price_for(prices, &f.name).map_or_else(String::new, |p| {
            format!("; about {:.2} at {p:.2} a kg", e.grams / 1_000.0 * p)
        });
        out.push(Line::new(
            Fab::Buy,
            format!("1.75 mm filament, {}", f.name),
            format!("{:.0} g", e.grams),
            format!(
                "{:.1} m, for the printed parts; an estimate, without purge or supports{cost}",
                e.metres
            ),
        ));
    }
    out.push(if n == 1 {
        Line::new(
            Fab::Buy,
            "ribbon or cord",
            layers.to_string(),
            "through the hang hole",
        )
    } else {
        Line::new(
            Fab::Buy,
            "picture hook or nail",
            "1",
            "through the hang hole",
        )
    });
    out
}

/// The back panel's BOM lines: the panel (`how` it's fixed), the hanger
/// (printed `keyhole` insert or laser plates) and the wall nail.
fn back_panel_lines(
    how: &str,
    keyhole: bool,
    out: &mut Vec<ll_export::bom::Line>,
    tally: &mut ll_print::estimate::Tally,
) {
    use ll_export::bom::{Fab, Line};
    use ll_print::estimate::{STRUCTURAL, filament};
    use ll_print::printer::PETG_HF_BLACK;
    out.push(Line::new(
        Fab::Laser,
        "frame back panel",
        "1",
        if keyhole {
            format!("{how}; the keyhole insert's place scored at the top")
        } else {
            format!("{how}; the hanger plates' place scored at the top")
        },
    ));
    if keyhole {
        out.push(Line::new(
            Fab::Print,
            format!("keyhole insert (50 × 30 × 6 mm), {}", PETG_HF_BLACK.name),
            "1",
            match crate::hanger::keyhole_insert() {
                Ok((solid, _, words)) => {
                    tally.add(
                        PETG_HF_BLACK,
                        filament(&solid, 1, STRUCTURAL, &PETG_HF_BLACK),
                    );
                    format!(
                        "print keyhole.3mf keyhole face down, no supports; glue with {}; {words}",
                        crate::hanger::GLUE
                    )
                }
                Err(_) => format!(
                    "print keyhole.3mf keyhole face down, no supports; glue with {}",
                    crate::hanger::GLUE
                ),
            },
        ));
    } else {
        out.push(Line::new(
            Fab::Laser,
            "hanger plates (50 × 30 mm)",
            "2",
            "the keyhole plate and the pocket plate under it",
        ));
    }
    out.push(Line::new(
        Fab::Buy,
        "nail or screw for the wall",
        "1",
        "a head 6–8.5 mm across, a shank under 4.5 mm",
    ));
}

/// The stack from the side, for the assembly sheet's diagram (pieces of
/// more than one layer).
pub fn side(piece: &Piece, thickness: i32) -> Option<ll_export::assembly::Side> {
    let n = u32::try_from(piece.layers.len()).ok().filter(|&n| n > 1)?;
    Some(ll_export::assembly::Side {
        layers: n,
        thickness,
        gap: match piece.assembly {
            Assembly::Spaced { gap } => gap.get(),
            Assembly::Glued => 0,
        },
        gaps: piece.gap_list(),
        diffuser: piece.make.backlit.then_some(crate::backlit::DIFFUSER_GAP),
    })
}

/// Outline fence ring width, µm (PLAN §6.5).
pub const FENCE_WIDTH: i32 = 8_000;
/// Room allowed for the kerf around a fenced layer when nesting, µm.
const FENCE_KERF_ROOM: i32 = 500;

/// Whether glued `piece` gets fence rings on `stock`: the fence is on, the
/// outline is round, and a layer with its ring fits the stock. (Bigger
/// pieces need a segmented fence, M2b.)
pub fn fenced(piece: &Piece, stock: (i32, i32)) -> bool {
    let (w, h) = piece.outline.size();
    piece.make.fence
        && piece.assembly == Assembly::Glued
        && piece.layers.len() > 1
        && fence_box(w) + 2 * MARGIN <= stock.0
        && fence_box(h) + 2 * MARGIN <= stock.1
}

const fn fence_box(d: i32) -> i32 {
    d + 2 * (FENCE_WIDTH + FENCE_KERF_ROOM)
}

/// How far the frame's front lip overlaps the front layer's rim, µm.
pub const FRAME_LIP: i32 = 3_000;

/// A hanger plate's size, µm (the printed insert's too).
pub const HANGER: (i32, i32) = ll_print::keyhole::SIZE;
/// The keyhole: the head hole's diameter, the slot's length above it
/// (centre to end) and its width on the outer plate and the inner, as the
/// printed insert has them.
const KEYHOLE: (i32, i32, i32, i32) = {
    use ll_print::keyhole::{HEAD, POCKET_WIDTH, SLOT_LENGTH, SLOT_WIDTH};
    (HEAD, SLOT_LENGTH, SLOT_WIDTH, POCKET_WIDTH)
};

/// The frame's back panel and hanger plates (with the frame on and
/// `make.frame_back`).
fn frame_back(piece: &Piece, frame: bool) -> bool {
    frame && piece.make.frame_back
}

/// Whether a back panel as big as `piece`'s frame's outer edge (a ring
/// frame's part box, or a printed frame's wider walls) fits `stock`.
#[must_use]
pub fn back_fits(piece: &Piece, stock: (i32, i32)) -> bool {
    let (w, h) = piece.outline.size();
    let grow = 2 * (screwed_back_width(piece) + 200 - FENCE_WIDTH - FENCE_KERF_ROOM).max(0);
    fence_box(w) + grow + 2 * MARGIN <= stock.0 && fence_box(h) + grow + 2 * MARGIN <= stock.1
}

/// Whether `piece` gets a laser back panel: on its ring frame, or screwed
/// to its printed frame (`frame_print::screwed_back`).
#[must_use]
pub fn back_panel(piece: &Piece, stock: (i32, i32), thickness: i32) -> bool {
    frame_back(piece, frame_rings(piece, stock, thickness).is_some())
        || crate::frame_print::screwed_back(piece, stock, thickness)
}

/// How far the printed frame's back panel reaches past the outline: to the
/// frame's outer edge (inside a ring's part box at the usual 8 mm wall).
fn screwed_back_width(piece: &Piece) -> i32 {
    ll_print::frame::FIT + crate::frame_print::wall(piece)
}
const _: () =
    assert!(ll_print::frame::FIT + ll_print::frame::WALL + 200 <= FENCE_WIDTH + FENCE_KERF_ROOM);

/// The clearance hole for the back panel's M3 screws, µm.
pub const SCREW_HOLE: i32 = 3_400;

/// A screw hole about `c`: 32 sides, flats on the circle.
fn screw_hole(c: Point) -> Shape {
    round_hole(c, SCREW_HOLE)
}

/// A hole `d` µm across about `c`: 32 sides, flats on the circle.
fn round_hole(c: Point, d: i32) -> Shape {
    let n = 32;
    let r = f64::from(d) / 2.0 / libm::cos(core::f64::consts::PI / f64::from(n));
    vec![
        (0..n)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
                #[expect(clippy::cast_possible_truncation, reason = "within a sheet")]
                Point::new(
                    c.x + libm::round(r * libm::cos(a)) as i32,
                    c.y + libm::round(r * libm::sin(a)) as i32,
                )
            })
            .collect(),
    ]
}

/// A rectangle as a material polygon (counter-clockwise), µm.
fn rect_shape(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    vec![vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]]
}

/// A hanger plate centred on the origin: the outer (k = 0) with a
/// keyhole, the inner (k = 1) with a pocket as wide as the head hole.
/// The head hole sits low, the slot rising from it.
fn hanger_plate(k: u8) -> Result<Vec<Shape>, EvalError> {
    let (hw, hh) = (HANGER.0 / 2, HANGER.1 / 2);
    let plate = vec![rect_shape(-hw, -hh, hw, hh)];
    let (d, len, w_out, w_in) = KEYHOLE;
    let w = if k == 0 { w_out } else { w_in };
    let head_y = hh - ll_print::keyhole::HEAD_FROM_TOP;
    let head = vec![vec![ll_core::flatten::flatten(
        &crate::pipeline::disc(Point::new(0, head_y), d / 2),
        TOL_FULL,
    )]];
    let slot = vec![rect_shape(-w / 2, head_y - len, w / 2, head_y)];
    let hole = boolean(&head, &slot, Bool::Union)?;
    Ok(boolean(&plate, &hole, Bool::Difference)?)
}

/// The stacked-ring frame for `piece` on `stock` (PLAN §7.2, M2b): the
/// number of plain rings beyond the rings cut around the layers, when the
/// frame is on and a layer with its ring fits the stock; `None` otherwise.
/// The rings reach the stack's depth: every layer, plus the spacer gaps of
/// a spaced piece.
pub fn frame_rings(piece: &Piece, stock: (i32, i32), thickness: i32) -> Option<usize> {
    let (w, h) = piece.outline.size();
    if !piece.make.frame
        || piece.layers.len() < 2
        || thickness <= 0
        || fence_box(w) + 2 * MARGIN > stock.0
        || fence_box(h) + 2 * MARGIN > stock.1
    {
        return None;
    }
    let n = i32::try_from(piece.layers.len()).ok()?;
    let gaps = piece.gap_list().iter().sum::<i32>();
    let rings = (n * thickness + gaps + thickness - 1) / thickness;
    usize::try_from(rings - n).ok()
}

/// Whether layer `i` of `n` gets a ring cut around it: every layer with
/// the frame on, every layer behind the front with the fence.
fn ringed(fence: bool, frame: bool, i: usize, n: usize) -> bool {
    frame || (fence && i + 1 < n)
}

/// The piece's outline as material (positive area), about its centre.
fn outline_material(piece: &Piece) -> Option<Vec<Shape>> {
    let c = crate::pipeline::outline_contour(&piece.outline)?;
    let mut o = flatten(&c, TOL_FULL);
    if area2(&o) < 0 {
        o.reverse();
    }
    Some(vec![vec![o]])
}

/// A frame's plain ring and its front lip, as material.
type RingAndLip = (Vec<Shape>, Vec<Shape>);

/// The stacked-ring frame's plain ring and its front lip, as material: the
/// ring between the layer's slot (the outline and `kr`, the release kerf,
/// as if cut around a layer) and the fence width beyond; the lip from 3 mm
/// inside the outline.
fn frame_material(piece: &Piece, kr: i32) -> Result<Option<RingAndLip>, EvalError> {
    let Some(o) = outline_material(piece) else {
        return Ok(None);
    };
    let outer = offset(&o, kr + FENCE_WIDTH, TOL_FULL)?;
    let slot = offset(&o, kr, TOL_FULL)?;
    let window = offset(&o, -FRAME_LIP, TOL_FULL)?;
    Ok(Some((
        boolean(&outer, &slot, Bool::Difference)?,
        boolean(&outer, &window, Bool::Difference)?,
    )))
}

/// The back panel as material: the frame's outer edge, and when it's
/// `screwed` to a printed frame, its screws' holes and the LED wires' way
/// out. Mirrored: it's cut scored face up and glued scored face out (to the
/// wall), flipped left to right, so it matches the stack. `None` when the
/// outline or the frame's pockets can't be made.
fn back_material(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
    screwed: bool,
) -> Result<Option<Vec<Shape>>, EvalError> {
    let Some(mut o) = outline_material(piece) else {
        return Ok(None);
    };
    for ring in o.iter_mut().flatten() {
        for q in ring.iter_mut() {
            q.x = -q.x;
        }
        ring.reverse();
    }
    if !screwed {
        return Ok(Some(offset(&o, FENCE_WIDTH, TOL_FULL)?));
    }
    let outer = offset(&o, screwed_back_width(piece), TOL_FULL)?;
    // The screws' holes over the frame's pockets: plate (y up) to design
    // (y down), then mirrored like the panel.
    let Ok(pockets) = crate::frame_print::pockets(piece, stock, thickness) else {
        return Ok(None);
    };
    let mut holes: Vec<Shape> = pockets
        .map(|p| p.at)
        .unwrap_or_default()
        .iter()
        .map(|q| screw_hole(Point::new(-q.x, -q.y)))
        .collect();
    // The LED wires' way out, over the frame's wire channel.
    if let Some((at, dir)) = crate::frame_print::wire_channel_at(piece) {
        let mid = f64::from(ll_print::frame::FIT + crate::frame_print::WIRE_CHANNEL.1 / 2);
        #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
        let c = Point::new(
            -(f64::from(at.x) + dir.0 * mid).round() as i32,
            -(f64::from(at.y) + dir.1 * mid).round() as i32,
        );
        holes.push(round_hole(c, crate::frame_print::WIRE_HOLE));
    }
    Ok(Some(boolean(&outer, &holes, Bool::Difference)?))
}

/// Where the hanger plates go on the back panel, `back` (scored on it): at
/// the top, moved down until it's inside.
fn hanger_place(piece: &Piece, back: &[Shape]) -> Result<Vec<Contour>, EvalError> {
    let (hw, hh) = (HANGER.0 / 2, HANGER.1 / 2);
    let mut y = -piece.outline.size().1 / 2 + FENCE_WIDTH / 2 + hh;
    let mark = loop {
        let m = vec![rect_shape(-hw, y - hh, hw, y + hh)];
        let inside = boolean(&m, back, Bool::Intersect)?;
        if total_area2(&inside) >= total_area2(&m) || y > 0 {
            break m;
        }
        y += 2_000;
    };
    let ring = |r: &Vec<Point>| refit(r, true, TOL_FULL);
    Ok(mark.iter().flatten().filter_map(ring).collect())
}

/// Hold-down marks in the corners of a layer's box, outside the layer and
/// the ring cut round it with the release kerf `ring`, if it has one. Round
/// parts only: a rectangle's box has no waste corners.
fn beside(piece: &Piece, ring: Option<i32>) -> Vec<Contour> {
    if !matches!(piece.outline, Outline::Circle { .. }) {
        return Vec::new();
    }
    let room = ring.map_or(0, |kerf| kerf + FENCE_WIDTH);
    hold_down_marks(piece.outline.size().0 / 2 + room)
}

/// What's scored on a sheet besides the layers' own marks, to show it, about
/// the middle of the part's box: the hold-down marks beside each layer, and
/// where the hanger goes on the back panel. As in [`export_sheets_woods`];
/// `kr` is the release kerf.
pub fn part_marks(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
    kr: i32,
) -> Result<Vec<(PartKind, Vec<Contour>)>, EvalError> {
    let n = piece.layers.len();
    let frame = frame_rings(piece, stock, thickness).is_some();
    let fence = fenced(piece, stock);
    let mut out: Vec<(PartKind, Vec<Contour>)> = (0..n)
        .map(|i| {
            let ring = ringed(fence, frame, i, n).then_some(kr);
            (PartKind::Layer(i), beside(piece, ring))
        })
        .collect();
    let screwed = !frame && crate::frame_print::screwed_back(piece, stock, thickness);
    if (frame_back(piece, frame) || screwed)
        && let Some(back) = back_material(piece, stock, thickness, screwed)?
    {
        out.push((PartKind::FrameBack, hanger_place(piece, &back)?));
    }
    Ok(out)
}

/// What the parts of a sheet plan look like, to show it: every kind but the
/// layers (their own meshes are their shapes), as material about the middle
/// of the part's box. [`PartKind::Fence`]`(0)` stands for the ring cut
/// around any layer whose box has room for one. `kr` is the release kerf.
pub fn part_shapes(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
    kr: i32,
) -> Result<Vec<(PartKind, Vec<Shape>)>, EvalError> {
    let mut disc = flatten(&spacer_disc(Point::new(0, 0)), TOL_FULL);
    if area2(&disc) < 0 {
        disc.reverse();
    }
    let mut out = vec![(PartKind::Spacer, vec![vec![disc]])];
    let frame = frame_rings(piece, stock, thickness).is_some();
    if (frame || fenced(piece, stock))
        && let Some((ring, lip)) = frame_material(piece, kr)?
    {
        out.push((PartKind::Fence(0), ring.clone()));
        out.push((PartKind::FrameRing, ring));
        out.push((PartKind::FrameLip, lip));
    }
    let screwed = !frame && crate::frame_print::screwed_back(piece, stock, thickness);
    if (frame_back(piece, frame) || screwed)
        && let Some(back) = back_material(piece, stock, thickness, screwed)?
    {
        out.push((PartKind::FrameBack, back));
        for k in [0, 1] {
            out.push((PartKind::Hanger(k), hanger_plate(k)?));
        }
    }
    if corner_locators(piece, stock) && !frame {
        for (k, sh) in (0..).zip(locator_shapes(piece)?) {
            let b = shape_box(&sh);
            let (cx, cy) = ((b.0 + b.2) / 2, (b.1 + b.3) / 2);
            let mut sh = sh;
            for q in sh.iter_mut().flatten().flatten() {
                *q = Point::new(q.x - cx, q.y - cy);
            }
            out.push((PartKind::Locator(k), sh));
        }
    }
    if let Some(k) = fence_segments(piece, stock).filter(|_| !frame) {
        let r = piece.outline.size().0 / 2;
        out.push((PartKind::FenceSegment, fence_segment(r, k)));
    }
    Ok(out)
}

/// Clearance between a layer and its segmented fence, µm: the segments are
/// cut apart from the layer, so their inner edge sits this far out (the
/// planned 0.2 mm fit, PLAN §6.5).
pub const SEGMENT_FIT: i32 = 200;

/// Segments per ring tried, fewest first.
const SEGMENT_COUNTS: [u32; 4] = [4, 6, 8, 12];

/// The segmented fence for glued `piece` on `stock`, as segments per ring:
/// when the fence is on, the outline is round, and the whole ring doesn't
/// fit ([`fenced`] is false), the ring is cut as the fewest equal arcs
/// (4, 6, 8 or 12) that nest two to a row on the stock. `None`: no
/// segmented fence (a whole ring, no fence, or not round).
pub fn fence_segments(piece: &Piece, stock: (i32, i32)) -> Option<u32> {
    let Outline::Circle { diameter } = piece.outline else {
        return None;
    };
    if !piece.make.fence
        || piece.assembly != Assembly::Glued
        || piece.layers.len() < 2
        || fenced(piece, stock)
    {
        return None;
    }
    let r = diameter.get() / 2;
    let usable = (stock.0 - 2 * MARGIN, stock.1 - 2 * MARGIN);
    SEGMENT_COUNTS.into_iter().find(|&k| {
        let (w, h) = segment_box(r, k);
        2 * w + SPACER_SPACING <= usable.0 && h <= usable.1
    })
}

/// Corner locators (PLAN §6.5 jig fallback): a glued piece that isn't
/// round, with the fence on, whose whole ring doesn't fit the stock, gets
/// two L-shaped locators per course instead.
pub fn corner_locators(piece: &Piece, stock: (i32, i32)) -> bool {
    piece.make.fence
        && piece.assembly == Assembly::Glued
        && piece.layers.len() > 1
        && !matches!(piece.outline, Outline::Circle { .. })
        && !fenced(piece, stock)
}

/// The two locators' material, in piece coordinates: the fence ring
/// (0.2 mm clear of the outline, 8 mm wide) inside two opposite corner
/// windows of the outline's box, each 35% of its longer side.
pub(crate) fn locator_shapes(piece: &Piece) -> Result<[Vec<Shape>; 2], EvalError> {
    let Some(o) = outline_material(piece) else {
        return Ok([Vec::new(), Vec::new()]);
    };
    let outer = offset(&o, SEGMENT_FIT + FENCE_WIDTH, TOL_FULL)?;
    let slot = offset(&o, SEGMENT_FIT, TOL_FULL)?;
    let ring = boolean(&outer, &slot, Bool::Difference)?;
    let (w, h) = piece.outline.size();
    let (hw, hh) = (
        w / 2 + SEGMENT_FIT + FENCE_WIDTH,
        h / 2 + SEGMENT_FIT + FENCE_WIDTH,
    );
    let side = w.max(h) * 35 / 100;
    let window = |x0: i32, y0: i32| -> Vec<Shape> {
        let pts = vec![
            Point::new(x0, y0),
            Point::new(x0 + side, y0),
            Point::new(x0 + side, y0 + side),
            Point::new(x0, y0 + side),
        ];
        let mut p = pts;
        if area2(&p) < 0 {
            p.reverse();
        }
        vec![vec![p]]
    };
    Ok([
        boolean(&ring, &window(-hw, -hh), Bool::Intersect)?,
        boolean(&ring, &window(hw - side, hh - side), Bool::Intersect)?,
    ])
}

/// A shape's bounding box: (x0, y0, x1, y1).
fn shape_box(s: &[Shape]) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in s.iter().flatten().flatten() {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    b
}

/// A segment's inner and outer radius for a layer of radius `r`, µm.
const fn segment_radii(r: i32) -> (i32, i32) {
    (r + SEGMENT_FIT, r + SEGMENT_FIT + FENCE_WIDTH)
}

/// The box (width, height) of one of `k` arcs of the fence around a round
/// layer of radius `r`, µm (chord horizontal).
fn segment_box(r: i32, k: u32) -> (i32, i32) {
    let (ri, ro) = segment_radii(r);
    let half = core::f64::consts::PI / f64::from(k.max(2));
    let w = 2.0 * f64::from(ro) * libm::sin(half);
    let h = f64::from(ro) - f64::from(ri) * libm::cos(half);
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred mm")]
    let b = (
        libm::ceil(w) as i32 + 2 * FENCE_KERF_ROOM,
        libm::ceil(h) as i32 + 2 * FENCE_KERF_ROOM,
    );
    b
}

/// One of `k` fence arcs around a round layer of radius `r`, as material
/// (positive area), centred on its box: the arc spans 360°/k about the
/// downward axis, chord horizontal.
fn fence_segment(r: i32, k: u32) -> Vec<Shape> {
    let (ri, ro) = segment_radii(r);
    let half = core::f64::consts::PI / f64::from(k.max(2));
    let mid = core::f64::consts::FRAC_PI_2;
    let steps = 96 / k.max(1) + 8;
    // Box centre in ring coordinates: x 0, y halfway between the chord of
    // the inner arc's ends and the outer arc's lowest point.
    let cy = (f64::from(ri) * libm::cos(half) + f64::from(ro)) / 2.0;
    let pt = |rad: i32, a: f64| {
        #[expect(clippy::cast_possible_truncation, reason = "within the box")]
        let p = Point::new(
            libm::round(f64::from(rad) * libm::cos(a)) as i32,
            libm::round(f64::from(rad) * libm::sin(a) - cy) as i32,
        );
        p
    };
    let mut ring = Vec::new();
    for j in 0..=steps {
        let a = mid - half + 2.0 * half * f64::from(j) / f64::from(steps);
        ring.push(pt(ro, a));
    }
    for j in (0..=steps).rev() {
        let a = mid - half + 2.0 * half * f64::from(j) / f64::from(steps);
        ring.push(pt(ri, a));
    }
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![vec![ring]]
}

/// Hold-down mark: cross arm length and clearance outside the part, µm.
const MARK: (i32, i32) = (2_000, 6_000);

/// Four scored crosses on the diagonals, `MARK.1` outside a round part of
/// radius `r` (in its box's waste corners, PLAN §7.1): where pins or magnets
/// go, each within 20 mm of the outline.
pub fn hold_down_marks(r: i32) -> Vec<Contour> {
    let c = i64::from(r + MARK.1) * 707_107 / 1_000_000;
    let c = i32::try_from(c).unwrap_or(0);
    let line = |a: Point, b: Point| Contour {
        start: a,
        segs: vec![ll_core::geom::Seg::Line { to: b }],
        closed: false,
    };
    let a = MARK.0;
    [(c, c), (-c, c), (-c, -c), (c, -c)]
        .into_iter()
        .flat_map(|(x, y)| {
            [
                line(Point::new(x - a, y), Point::new(x + a, y)),
                line(Point::new(x, y - a), Point::new(x, y + a)),
            ]
        })
        .collect()
}

/// What a nested part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A layer (index, back = 0).
    Layer(usize),
    /// A fence ring cut around layer i (its inner edge is that layer's outline cut).
    Fence(usize),
    /// One arc of a segmented fence ring (a round piece whose whole ring
    /// doesn't fit the stock; every segment is the same).
    FenceSegment,
    /// A spacer disc.
    Spacer,
    /// A plain ring of the stacked-ring frame (the rings around the layers
    /// are [`PartKind::Fence`] parts of their layers).
    FrameRing,
    /// The frame's front lip: a ring overlapping the front layer's rim.
    FrameLip,
    /// A corner locator (0 = top left, 1 = bottom right): the fence of a
    /// piece too big for its whole ring, clipped to a corner.
    Locator(u8),
    /// The frame's back panel, glued to its back ring.
    FrameBack,
    /// A hanger plate on the back panel: 0 the outer (the keyhole), 1 the
    /// inner (a wider pocket for the nail's head).
    Hanger(u8),
}

/// One sheet of a nested export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NestedSheet {
    /// The document for this sheet (the sheet's size).
    pub doc: Document,
    /// What is on it, in cut order.
    pub parts: Vec<PartKind>,
    /// `Some(i)`: cut into the i-th offcut given, not a fresh sheet.
    pub offcut: Option<usize>,
    /// The free rectangles this sheet leaves, in its coordinates (worth
    /// keeping as an offcut).
    pub free: Vec<Free>,
    /// Its wood (0: the piece's own; see [`Woods`]).
    pub wood: usize,
}

/// The woods of a piece cut from more than one (per-stock multi-nest): for
/// each layer (back = 0) the index of its wood, and each wood's kerf (wood
/// 0 is the piece's own, with the evaluation's kerf; its entry is unused).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Woods {
    /// Wood per layer (missing: 0).
    pub of_layer: Vec<usize>,
    /// Kerf per wood (index 0 unused).
    pub kerf: Vec<crate::pipeline::Kerf>,
}

/// Why nested export was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NestBlocked {
    /// The export gate.
    Gate(Vec<Blocked>),
    /// A part doesn't fit the stock.
    TooBig(String),
}

/// One part's place on a sheet (the box's top-left corner and size, µm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlannedPart {
    /// What it is.
    pub kind: PartKind,
    /// Sheet, from 0.
    pub sheet: usize,
    /// Box left edge.
    pub x: i32,
    /// Box top edge.
    pub y: i32,
    /// Box width.
    pub w: i32,
    /// Box height.
    pub h: i32,
}

/// One sheet of a plan: fresh stock, or a saved offcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedSheet {
    /// `Some(i)`: the i-th offcut given.
    pub offcut: Option<usize>,
    /// The sheet's size, µm.
    pub size: (i32, i32),
    /// The free rectangles it leaves afterwards.
    pub free: Vec<Free>,
    /// Its wood (0: the piece's own; see [`plan_sheets_woods`]).
    pub wood: usize,
}

/// A plan: the parts, and the sheets they're on (fresh sheets first, in cut
/// order, then offcuts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetPlan {
    /// Every part; within a sheet, in cut order.
    pub parts: Vec<PlannedPart>,
    /// Sheet `k` of `parts`.
    pub sheets: Vec<PlannedSheet>,
}

/// The free rectangles a shelf-packed `area` leaves after `boxes` (x, y, w,
/// h): the strip under the last shelf and the space right of the last
/// shelf, each `gap` clear of the parts; only rectangles worth keeping.
pub fn free_after(boxes: &[(i32, i32, i32, i32)], area: Free, gap: i32) -> Vec<Free> {
    let Some(last_y) = boxes.iter().map(|b| b.1).max() else {
        return vec![area].into_iter().filter(Free::useful).collect();
    };
    let bottom = boxes.iter().map(|b| b.1 + b.3).max().unwrap_or(area.y) + gap;
    let x_end = boxes
        .iter()
        .filter(|b| b.1 == last_y)
        .map(|b| b.0 + b.2)
        .max()
        .unwrap_or(area.x)
        + gap;
    [
        Free {
            x: x_end,
            y: last_y,
            w: area.x + area.w - x_end,
            h: bottom - gap - last_y,
        },
        Free {
            x: area.x,
            y: bottom,
            w: area.w,
            h: area.y + area.h - bottom,
        },
    ]
    .into_iter()
    .filter(Free::useful)
    .collect()
}

/// Shelf-packs as many of `parts` (index, (w, h)) as fit into `area`, in
/// order, skipping parts too big for it: their places (index, x, y) and the
/// free rectangles left.
fn fill(
    area: Free,
    parts: &[(usize, (i32, i32))],
    gap: i32,
) -> (Vec<(usize, i32, i32)>, Vec<Free>) {
    let (mut x, mut y, mut row_h) = (0, 0, 0);
    let mut placed = Vec::new();
    for &(index, (w, h)) in parts {
        if w > area.w || h > area.h {
            continue;
        }
        if x > 0 && x + w > area.w {
            y += row_h + gap;
            x = 0;
            row_h = 0;
        }
        if y + h > area.h {
            break;
        }
        placed.push((index, area.x + x, area.y + y));
        x += w + gap;
        row_h = row_h.max(h);
    }
    if placed.is_empty() {
        return (placed, vec![area]);
    }
    let boxes: Vec<(i32, i32, i32, i32)> = placed
        .iter()
        .map(|&(i, px, py)| {
            let (w, h) = parts.iter().find(|p| p.0 == i).map_or((0, 0), |p| p.1);
            (px, py, w, h)
        })
        .collect();
    (placed, free_after(&boxes, area, gap))
}

/// The sheet plan [`export_sheets`] cuts: every part in cut order (layers
/// front first, then spacers) placed on `stock`-sized sheets. Used for the
/// sheet preview too, so the preview is the export. `Err` says why a part
/// doesn't fit.
pub fn plan_sheets(
    piece: &Piece,
    thickness: i32,
    stock: (i32, i32),
) -> Result<Vec<PlannedPart>, String> {
    Ok(plan_sheets_with(piece, thickness, stock, &[])?.parts)
}

/// [`plan_sheets`], with saved `offcuts` (of this material) offered first
/// to the small parts, spacers and fence arcs (PLAN §2.3): what fits in an
/// offcut's free rectangles is cut there, on a sheet of the offcut's size,
/// after the fresh sheets. Layers always get fresh sheets.
pub fn plan_sheets_with(
    piece: &Piece,
    thickness: i32,
    stock: (i32, i32),
    offcuts: &[Offcut],
) -> Result<SheetPlan, String> {
    plan_sheets_woods(piece, thickness, stock, offcuts, &[])
}

/// [`plan_sheets_with`] for a piece cut from more than one wood (PLAN §2,
/// per-stock multi-nest): `wood_of[i]` is layer i's wood (0 = the piece's
/// own, as is any layer not listed). Each wood is nested on its own
/// sheets, the woods in cut order (the wood of the front layer first); the
/// spacers, fence and frame parts are cut from wood 0, and only wood 0 can
/// use the offcuts.
pub fn plan_sheets_woods(
    piece: &Piece,
    thickness: i32,
    stock: (i32, i32),
    offcuts: &[Offcut],
    wood_of: &[usize],
) -> Result<SheetPlan, String> {
    let layout = layout(piece, thickness).ok_or("this outline isn't supported yet")?;
    let (w, h) = piece.outline.size();
    let fence = fenced(piece, stock);
    let n = piece.layers.len();
    // Printed layers (a mixed stack) aren't cut.
    let mut kinds: Vec<PartKind> = (0..n)
        .rev()
        .filter(|&i| piece.make.printed(i).is_none())
        .map(PartKind::Layer)
        .collect();
    let frame = frame_rings(piece, stock, thickness);
    if let Some(extra) = frame {
        // After the layers: the plain rings, then the lip.
        kinds.extend(std::iter::repeat_n(PartKind::FrameRing, extra));
        kinds.push(PartKind::FrameLip);
        if piece.make.frame_back {
            kinds.push(PartKind::FrameBack);
            // A printed keyhole insert takes the laser plates' place.
            if !crate::hanger::keyhole_printed(piece) {
                kinds.extend([PartKind::Hanger(0), PartKind::Hanger(1)]);
            }
        }
    }
    if frame.is_none() && crate::frame_print::screwed_back(piece, stock, thickness) {
        kinds.push(PartKind::FrameBack);
        if !piece.make.printed_keyhole {
            kinds.extend([PartKind::Hanger(0), PartKind::Hanger(1)]);
        }
    }
    let segments = if frame.is_some() {
        None
    } else {
        fence_segments(piece, stock)
    };
    if let Some(k) = segments {
        // One ring per layer behind the front, after the layers.
        kinds.extend(std::iter::repeat_n(
            PartKind::FenceSegment,
            (n - 1) * usize::try_from(k).unwrap_or(0),
        ));
    }
    // Printed jig corners take the laser locators' place where they fit.
    let printed_jig = crate::jig::jig_corners(piece, stock, thickness)?.is_some();
    let locators = corner_locators(piece, stock) && frame.is_none() && !printed_jig;
    let loc_boxes = if locators {
        let shapes = locator_shapes(piece).map_err(|e| e.to_string())?;
        shapes.map(|s| {
            let b = shape_box(&s);
            (
                b.2 - b.0 + 2 * FENCE_KERF_ROOM,
                b.3 - b.1 + 2 * FENCE_KERF_ROOM,
            )
        })
    } else {
        [(0, 0), (0, 0)]
    };
    if locators {
        for _ in 1..n {
            kinds.push(PartKind::Locator(0));
            kinds.push(PartKind::Locator(1));
        }
    }
    kinds.extend(std::iter::repeat_n(
        PartKind::Spacer,
        layout.spacer_at.len() + crate::backlit::diffuser_spacers(piece, thickness),
    ));
    let seg_box = segments.map_or((0, 0), |k| segment_box(w / 2, k));
    let boxes: Vec<(i32, i32)> = kinds
        .iter()
        .map(|k| match k {
            PartKind::Layer(i) if ringed(fence, frame.is_some(), *i, n) => {
                (fence_box(w), fence_box(h))
            }
            PartKind::FrameRing | PartKind::FrameLip | PartKind::FrameBack => {
                (fence_box(w), fence_box(h))
            }
            PartKind::Hanger(_) => (
                HANGER.0 + 2 * FENCE_KERF_ROOM,
                HANGER.1 + 2 * FENCE_KERF_ROOM,
            ),
            PartKind::Locator(k) => loc_boxes[usize::from(*k).min(1)],
            PartKind::Layer(_) | PartKind::Fence(_) => (w, h),
            PartKind::FenceSegment => seg_box,
            PartKind::Spacer => (SPACER.0, SPACER.0),
        })
        .collect();
    // Everything on fresh sheets first; the offcuts are only used when the
    // small parts on sheets of their own (no layer on them) all fit there,
    // so an offcut always saves a fresh sheet and never moves a spacer off
    // a layer's sheet, where it costs nothing.
    let group = |i: usize| match kinds[i] {
        PartKind::Layer(l) => wood_of.get(l).copied().unwrap_or(0),
        _ => 0,
    };
    let own: Vec<usize> = (0..kinds.len()).filter(|&i| group(i) == 0).collect();
    let own_boxes: Vec<(i32, i32)> = own.iter().map(|&i| boxes[i]).collect();
    let alone = ll_gen::nest::shelf(&own_boxes, stock, MARGIN, SPACER_SPACING)
        .map_err(|e| e.to_string())?;
    let sheet_of = |i: usize| own.iter().position(|&j| j == i).map(|k| alone[k].sheet);
    let layer_sheets: Vec<usize> = own
        .iter()
        .filter(|&&i| matches!(kinds[i], PartKind::Layer(_)))
        .filter_map(|&i| sheet_of(i))
        .collect();
    let mut waiting: Vec<(usize, (i32, i32))> = own
        .iter()
        .copied()
        .filter(|&i| {
            matches!(kinds[i], PartKind::Spacer | PartKind::FenceSegment)
                && sheet_of(i).is_some_and(|sh| !layer_sheets.contains(&sh))
        })
        .map(|i| (i, boxes[i]))
        .collect();
    let wanted = waiting.len();
    // Per offcut used: (its index, the parts placed (part, x, y), what's left).
    type Used = (usize, Vec<(usize, i32, i32)>, Vec<Free>);
    let mut in_offcut: Vec<Used> = Vec::new();
    for (oi, off) in offcuts.iter().enumerate() {
        if waiting.is_empty() {
            break;
        }
        let (mut here, mut free) = (Vec::new(), Vec::new());
        for r in &off.free {
            let (placed, left) = fill(*r, &waiting, SPACER_SPACING);
            waiting.retain(|(i, _)| !placed.iter().any(|p| p.0 == *i));
            here.extend(placed);
            free.extend(left);
        }
        if !here.is_empty() {
            in_offcut.push((oi, here, free));
        }
    }
    if !waiting.is_empty() || wanted == 0 {
        // Not all of them fit: no sheet saved, so no offcut used.
        in_offcut.clear();
    }
    let taken: Vec<usize> = in_offcut
        .iter()
        .flat_map(|(_, here, _)| here.iter().map(|p| p.0))
        .collect();
    // Everything else on fresh sheets.
    let main: Vec<usize> = (0..kinds.len()).filter(|i| !taken.contains(i)).collect();
    let usable = Free {
        x: MARGIN,
        y: MARGIN,
        w: stock.0 - 2 * MARGIN,
        h: stock.1 - 2 * MARGIN,
    };
    // Each wood on its own sheets, in the order the woods first come up.
    let mut order: Vec<usize> = Vec::new();
    for &i in &main {
        if !order.contains(&group(i)) {
            order.push(group(i));
        }
    }
    let mut parts: Vec<PlannedPart> = Vec::new();
    let mut sheets: Vec<PlannedSheet> = Vec::new();
    for g in order {
        let idx: Vec<usize> = main.iter().copied().filter(|&i| group(i) == g).collect();
        let gb: Vec<(i32, i32)> = idx.iter().map(|&i| boxes[i]).collect();
        let placed =
            ll_gen::nest::shelf(&gb, stock, MARGIN, SPACER_SPACING).map_err(|e| e.to_string())?;
        let base = sheets.len();
        let count = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
        let start = parts.len();
        parts.extend(idx.iter().zip(&placed).map(|(&i, p)| PlannedPart {
            kind: kinds[i],
            sheet: base + p.sheet,
            x: p.x,
            y: p.y,
            w: boxes[i].0,
            h: boxes[i].1,
        }));
        for k in 0..count {
            let on: Vec<(i32, i32, i32, i32)> = parts[start..]
                .iter()
                .filter(|p| p.sheet == base + k)
                .map(|p| (p.x, p.y, p.w, p.h))
                .collect();
            sheets.push(PlannedSheet {
                offcut: None,
                size: stock,
                free: free_after(&on, usable, SPACER_SPACING),
                wood: g,
            });
        }
    }
    let fresh = sheets.len();
    for (j, (oi, here, free)) in in_offcut.into_iter().enumerate() {
        for (i, x, y) in here {
            parts.push(PlannedPart {
                kind: kinds[i],
                sheet: fresh + j,
                x,
                y,
                w: boxes[i].0,
                h: boxes[i].1,
            });
        }
        sheets.push(PlannedSheet {
            offcut: Some(oi),
            size: offcuts[oi].sheet,
            free,
            wood: 0,
        });
    }
    Ok(SheetPlan { parts, sheets })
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
    export_sheets_with(piece, eval, acks, stock, &[])
}

/// [`export_sheets`] with saved `offcuts` of this material offered first
/// to the spacers and fence arcs ([`plan_sheets_with`]).
pub fn export_sheets_with(
    piece: &Piece,
    eval: &Evaluation,
    acks: &BTreeSet<IssueId>,
    stock: (i32, i32),
    offcuts: &[Offcut],
) -> Result<Result<Vec<NestedSheet>, NestBlocked>, EvalError> {
    export_sheets_woods(piece, eval, acks, stock, offcuts, &Woods::default())
}

/// [`export_sheets_with`] for a piece cut from more than one wood: each
/// layer is cut with its own wood's kerf, on that wood's sheets
/// ([`plan_sheets_woods`]). Evaluate the piece with each layer's own rules
/// ([`crate::stock::Stock::profiles`]).
pub fn export_sheets_woods(
    piece: &Piece,
    eval: &Evaluation,
    acks: &BTreeSet<IssueId>,
    stock: (i32, i32),
    offcuts: &[Offcut],
    woods: &Woods,
) -> Result<Result<Vec<NestedSheet>, NestBlocked>, EvalError> {
    if let Err(why) = gate(eval, acks) {
        return Ok(Err(NestBlocked::Gate(why)));
    }
    if layout(piece, eval.setup.thickness).is_none() {
        return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
    }
    let (w, h) = piece.outline.size();
    let round = matches!(piece.outline, Outline::Circle { .. });
    let s = eval.setup;
    let fence = fenced(piece, stock);
    let n = eval.layers.len();
    let SheetPlan {
        parts: plan,
        sheets: planned,
    } = match plan_sheets_woods(piece, s.thickness, stock, offcuts, &woods.of_layer) {
        Ok(p) => p,
        Err(e) => return Ok(Err(NestBlocked::TooBig(e))),
    };
    let kinds: Vec<PartKind> = plan.iter().map(|p| p.kind).collect();
    let placed: Vec<ll_gen::nest::Placement> = plan
        .iter()
        .map(|p| ll_gen::nest::Placement {
            sheet: p.sheet,
            x: p.x,
            y: p.y,
        })
        .collect();
    let disc = cut_holes(&[spacer_disc(Point::new(0, 0))], &[], TOL_FULL, s.min_gap)?;
    let spacer = emit(&disc.material, s.kerf)?;
    // The ring's outer edge: one release cut. Its inner edge is the layer's
    // own outline cut, one kerf clear of the layer (≈ the 0.2 mm fit).
    let frame = frame_rings(piece, stock, s.thickness).is_some();
    // A layer's wood: its kerf, and its mean release kerf (the ring's gap).
    let kerf_of = |i: usize| -> (crate::pipeline::Kerf, i32) {
        match woods.of_layer.get(i).copied().unwrap_or(0) {
            0 => (s.kerf, s.kerf_release),
            g => woods.kerf.get(g).map_or((s.kerf, s.kerf_release), |k| {
                (*k, (k.release.0 + k.release.1) / 2)
            }),
        }
    };
    let ring_for = |kerf: crate::pipeline::Kerf, kr: i32| -> Result<Vec<Contour>, EvalError> {
        if !fence && !frame {
            return Ok(Vec::new());
        }
        if round {
            let r = w / 2 + kr + FENCE_WIDTH;
            let mut outer = flatten(&ring_circle(r), TOL_FULL);
            if area2(&outer) < 0 {
                outer.reverse(); // material: positive area
            }
            return Ok(emit(&[vec![outer]], kerf)?.1);
        }
        // Any other outline: the outline grown by a kerf plus the width.
        let Some(o) = outline_material(piece) else {
            return Ok(Vec::new());
        };
        let grown = offset(&o, kr + FENCE_WIDTH, TOL_FULL)?;
        Ok(emit(&grown, kerf)?.1)
    };
    // The frame's plain rings and lip, cut on their own.
    let (plain_ring, lip) = if frame {
        let Some((ring_m, lip_m)) = frame_material(piece, s.kerf_release)? else {
            return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
        };
        (emit(&ring_m, s.kerf)?, emit(&lip_m, s.kerf)?)
    } else {
        ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()))
    };
    // The back panel: the frame's outer edge, with the hanger plates'
    // place scored at the top (moved down until it's inside the outline);
    // and the two plates.
    let screwed = !frame && crate::frame_print::screwed_back(piece, stock, s.thickness);
    let (back, back_marks, plates) = if frame_back(piece, frame) || screwed {
        let Some(outer) = back_material(piece, stock, s.thickness, screwed)? else {
            return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
        };
        (
            emit(&outer, s.kerf)?,
            hanger_place(piece, &outer)?,
            [
                emit(&hanger_plate(0)?, s.kerf)?,
                emit(&hanger_plate(1)?, s.kerf)?,
            ],
        )
    } else {
        (Default::default(), Vec::new(), Default::default())
    };
    // Corner locators: each placed by its box, the shape shifted to it.
    let locators: Vec<(Vec<Contour>, (i32, i32))> = if corner_locators(piece, stock) && !frame {
        locator_shapes(piece)?
            .iter()
            .map(|sh| {
                let b = shape_box(sh);
                let moved: Vec<Shape> = sh
                    .iter()
                    .map(|shape| {
                        shape
                            .iter()
                            .map(|r| r.iter().map(|p| Point::new(p.x - b.0, p.y - b.1)).collect())
                            .collect()
                    })
                    .collect();
                Ok((emit(&moved, s.kerf)?.1, (b.2 - b.0, b.3 - b.1)))
            })
            .collect::<Result<_, EvalError>>()?
    } else {
        Vec::new()
    };
    let (segment, seg_box) = match fence_segments(piece, stock).filter(|_| !frame) {
        Some(k) => (
            emit(&fence_segment(w / 2, k), s.kerf)?.1,
            segment_box(w / 2, k),
        ),
        None => (Vec::new(), (0, 0)),
    };
    let mut out = Vec::with_capacity(planned.len());
    for (sheet, this) in planned.iter().enumerate() {
        let (mut engrave, mut score, mut cut, mut release, mut parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (kind, p) in kinds.iter().zip(&placed).filter(|(_, p)| p.sheet == sheet) {
            parts.push(*kind);
            match kind {
                PartKind::Layer(i) => {
                    let at = if ringed(fence, frame, *i, n) {
                        (p.x + fence_box(w) / 2, p.y + fence_box(h) / 2)
                    } else {
                        (p.x + w / 2, p.y + h / 2)
                    };
                    let wr = eval.layers[*i].written.written();
                    let tabbed = piece.make.tabs
                        && !matches!(piece.outline, Outline::Silhouette { .. })
                        && *i + 1 < n;
                    let (kerf, kr) = kerf_of(*i);
                    let (c, r) = emit_tabbed(&wr.material, kerf, tabbed)?;
                    cut.extend(place(&c, at));
                    release.extend(place(&r, at));
                    score.extend(place(&wr.score, at));
                    engrave.extend(place(&glue_engrave(piece, &eval.layers[*i]), at));
                    engrave.extend(place(&face_engrave(&eval.layers[*i]), at));
                    let fenced_here = ringed(fence, frame, *i, n);
                    if fenced_here {
                        // After the layer's outline: cut inside out.
                        release.extend(place(&ring_for(kerf, kr)?, at));
                        parts.push(PartKind::Fence(*i));
                    }
                    score.extend(place(&beside(piece, fenced_here.then_some(kr)), at));
                }
                PartKind::Fence(_) => {}
                PartKind::FrameRing | PartKind::FrameLip => {
                    let (c, r) = if *kind == PartKind::FrameLip {
                        &lip
                    } else {
                        &plain_ring
                    };
                    let at = (p.x + fence_box(w) / 2, p.y + fence_box(h) / 2);
                    cut.extend(place(c, at));
                    release.extend(place(r, at));
                }
                PartKind::FrameBack => {
                    let at = (p.x + fence_box(w) / 2, p.y + fence_box(h) / 2);
                    score.extend(place(&back_marks, at));
                    cut.extend(place(&back.0, at));
                    release.extend(place(&back.1, at));
                }
                PartKind::Hanger(k) => {
                    let (c, r) = &plates[usize::from(*k).min(1)];
                    let at = (
                        p.x + HANGER.0 / 2 + FENCE_KERF_ROOM,
                        p.y + HANGER.1 / 2 + FENCE_KERF_ROOM,
                    );
                    cut.extend(place(c, at));
                    release.extend(place(r, at));
                }
                PartKind::Locator(k) => {
                    if let Some((c, _)) = locators.get(usize::from(*k)) {
                        // Shapes start at their box's corner (plus the room).
                        release.extend(place(c, (p.x + FENCE_KERF_ROOM, p.y + FENCE_KERF_ROOM)));
                    }
                }
                PartKind::FenceSegment => {
                    release.extend(place(&segment, (p.x + seg_box.0 / 2, p.y + seg_box.1 / 2)));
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
                width_um: this.size.0,
                height_um: this.size.1,
                paths,
            },
            parts,
            offcut: this.offcut,
            free: this.free.clone(),
            wood: this.wood,
        });
    }
    Ok(Ok(out))
}

/// The sheet plan for `copies` of a one-layer piece (what
/// [`export_copies`] cuts, and the app's set preview).
pub fn plan_copies(
    piece: &Piece,
    stock: (i32, i32),
    copies: usize,
) -> Result<Vec<PlannedPart>, String> {
    let (w, h) = piece.outline.size();
    let boxes = vec![(w, h); copies.max(1)];
    let placed =
        ll_gen::nest::shelf(&boxes, stock, MARGIN, SPACER_SPACING).map_err(|e| e.to_string())?;
    Ok(placed
        .iter()
        .map(|p| PlannedPart {
            kind: PartKind::Layer(0),
            sheet: p.sheet,
            x: p.x,
            y: p.y,
            w,
            h,
        })
        .collect())
}

/// S13 for a set: `copies` of a one-layer piece (an ornament) nested onto
/// `stock`-sized sheets (PLAN §5.0 multi-copy nesting). The layer is checked
/// once; its cut paths are placed at each copy, with heat-spread hole order
/// across each sheet and hold-down marks beside every copy.
pub fn export_copies(
    piece: &Piece,
    eval: &Evaluation,
    acks: &BTreeSet<IssueId>,
    stock: (i32, i32),
    copies: usize,
) -> Result<Result<Vec<NestedSheet>, NestBlocked>, EvalError> {
    if let Err(why) = gate(eval, acks) {
        return Ok(Err(NestBlocked::Gate(why)));
    }
    let Some(layer) = eval.layers.first() else {
        return Ok(Err(NestBlocked::Gate(vec![Blocked::Outline])));
    };
    let (w, h) = piece.outline.size();
    let s = eval.setup;
    let placed = match plan_copies(piece, stock, copies) {
        Ok(p) => p,
        Err(e) => return Ok(Err(NestBlocked::TooBig(e))),
    };
    let wr = layer.written.written();
    let (c, r) = emit(&wr.material, s.kerf)?;
    let (engraved, marks) = (face_engrave(layer), beside(piece, None));
    let sheets = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
    let mut out = Vec::with_capacity(sheets);
    for sheet in 0..sheets {
        let (mut engrave, mut score, mut cut, mut release, mut parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for p in placed.iter().filter(|p| p.sheet == sheet) {
            let at = (p.x + w / 2, p.y + h / 2);
            parts.push(PartKind::Layer(0));
            cut.extend(place(&c, at));
            release.extend(place(&r, at));
            engrave.extend(place(&engraved, at));
            score.extend(place(&wr.score, at));
            score.extend(place(&marks, at));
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
        let on: Vec<(i32, i32, i32, i32)> = placed
            .iter()
            .filter(|p| p.sheet == sheet)
            .map(|p| (p.x, p.y, p.w, p.h))
            .collect();
        let usable = Free {
            x: MARGIN,
            y: MARGIN,
            w: stock.0 - 2 * MARGIN,
            h: stock.1 - 2 * MARGIN,
        };
        out.push(NestedSheet {
            doc: Document {
                width_um: stock.0,
                height_um: stock.1,
                paths,
            },
            parts,
            offcut: None,
            free: free_after(&on, usable, SPACER_SPACING),
            wood: 0,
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
    fn tabs_leave_four_bridges_behind_the_front_only() {
        let mut p = stack_piece(6_000);
        p.make.tabs = true;
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let sheets = export_sheets(&p, &e, &BTreeSet::new(), (140_000, 140_000))
            .unwrap()
            .unwrap();
        let release = |sh: &NestedSheet| -> Vec<Contour> {
            sh.doc
                .paths
                .iter()
                .filter(|x| x.op == Op::Release)
                .flat_map(|x| x.contours.clone())
                .collect()
        };
        // Sheet 0 is the front: closed outline. Sheet 1, the back: 4 pieces.
        assert!(release(&sheets[0]).iter().all(|c| c.closed));
        let back = release(&sheets[1]);
        let open: Vec<&Contour> = back.iter().filter(|c| !c.closed).collect();
        assert_eq!(open.len(), 4, "four tab gaps");
        // Each gap is TAB_WIDTH + kerf long (chord between consecutive pieces).
        let k = e.setup.kerf_release;
        for (a, b) in open.iter().zip(open.iter().cycle().skip(1)) {
            let end = a.segs.last().unwrap().to();
            let g2 = i64::from(end.x - b.start.x).pow(2) + i64::from(end.y - b.start.y).pow(2);
            let want = i64::from(TAB_WIDTH + k);
            assert!((g2 - want * want).abs() < 2 * 15 * want, "gap² {g2}");
        }
        for s in &sheets {
            assert!(
                lint(&write(&s.doc)).is_empty(),
                "{:?}",
                lint(&write(&s.doc))
            );
        }
    }

    #[test]
    fn hold_down_marks_sit_in_the_waste_corners() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let sheets = export_sheets(&p, &e, &BTreeSet::new(), (304_800, 304_800))
            .unwrap()
            .unwrap();
        let score: usize = sheets
            .iter()
            .flat_map(|s| s.doc.paths.iter().filter(|x| x.op == Op::Score))
            .map(|x| x.contours.len())
            .sum();
        // 2 layers × 4 crosses × 2 strokes, plus the back's locators and label.
        assert!(score >= 16, "{score}");
        let m = hold_down_marks(60_000);
        for c in &m {
            for v in c.vertices() {
                let r2 = i64::from(v.x).pow(2) + i64::from(v.y).pow(2);
                assert!(r2 > 63_000_i64.pow(2), "clear of the outline");
                assert!(
                    v.x.abs() <= 60_000 && v.y.abs() <= 60_000,
                    "inside the part's box"
                );
            }
        }
        for s in &sheets {
            assert!(lint(&write(&s.doc)).is_empty());
        }
    }

    #[test]
    fn glued_fences_ring_each_layer_behind_the_front() {
        let mut p = stack_piece(6_000);
        p.assembly = Assembly::Glued;
        p.make.fence = true;
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, (304_800, 304_800))
            .unwrap()
            .unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        assert_eq!(
            parts,
            vec![PartKind::Layer(1), PartKind::Layer(0), PartKind::Fence(0)]
        );
        assert!(lint(&write(&sheets[0].doc)).is_empty());
        // The ring is one more release cut, 8 mm outside the layer's slot.
        let releases = |sh: &NestedSheet| {
            sh.doc
                .paths
                .iter()
                .find(|x| x.op == Op::Release)
                .map_or(0, |x| x.contours.len())
        };
        p.make.fence = false;
        let plain = export_sheets(&p, &e, &acks, (304_800, 304_800))
            .unwrap()
            .unwrap();
        let total = |v: &[NestedSheet]| v.iter().map(releases).sum::<usize>();
        assert_eq!(total(&sheets), total(&plain) + 1);
        // Too big for the stock: no whole ring, a segmented one instead.
        p.make.fence = true;
        assert!(!fenced(&p, (130_000, 130_000)));
        assert!(fenced(&p, (304_800, 304_800)));
        assert_eq!(fence_segments(&p, (304_800, 304_800)), None);
    }

    #[test]
    fn a_printed_frame_back_panel_has_a_hole_over_each_insert() {
        let mut p = stack_piece(6_000);
        p.make.printed_frame = true;
        p.make.frame_back = true;
        let stock = (304_800, 304_800);
        assert!(crate::frame_print::screwed_back(&p, stock, 3_000));
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        assert!(parts.contains(&PartKind::FrameBack));
        assert!(!parts.contains(&PartKind::FrameRing));
        assert_eq!(
            parts
                .iter()
                .filter(|k| matches!(k, PartKind::Hanger(_)))
                .count(),
            2
        );
        for s in &sheets {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // The screw holes: 3.4 mm, less the kerf, one per pocket.
        let back = sheets
            .iter()
            .find(|s| s.parts.contains(&PartKind::FrameBack))
            .unwrap();
        let k = crate::frame_print::pockets(&p, stock, 3_000)
            .unwrap()
            .unwrap()
            .at
            .len();
        assert_eq!(k, 4);
        let small = back
            .doc
            .paths
            .iter()
            .filter(|x| x.op != Op::Score)
            .flat_map(|x| &x.contours)
            .filter(|c| {
                let a =
                    ll_core::flatten::area2(&ll_core::flatten::flatten(c, TOL_FULL)).unsigned_abs();
                (12_000_000..=20_000_000).contains(&a)
            })
            .count();
        assert_eq!(small, k);
        let b = ll_export::bom::text(&bom(&p, &sheets, stock, 3_000, "Ply")).join("\n");
        for want in [
            "Laser: 1 × frame back panel (screwed to the frame's back edge",
            "4 × M3 heat-set insert, up to 6 mm long",
            "4 × M3 × 8 mm screw",
            "hanger plates",
        ] {
            assert!(b.contains(want), "{want}: {b}");
        }
        assert!(!b.contains("8 mm frame ring"), "{b}");
        // The 3D view puts the panel behind the stack.
        let sc = crate::scene::scene(&p, 3_000, stock);
        assert_eq!(
            sc.parts
                .iter()
                .filter(|q| q.role == crate::scene::Role::FrameBack)
                .count(),
            1
        );
    }

    #[test]
    fn a_frame_back_panel_and_its_keyhole_hanger() {
        let mut p = stack_piece(6_000);
        p.make.frame = true;
        p.make.frame_back = true;
        let stock = (304_800, 304_800);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        let n = |k: PartKind| parts.iter().filter(|x| **x == k).count();
        assert_eq!(
            (
                n(PartKind::FrameBack),
                n(PartKind::Hanger(0)),
                n(PartKind::Hanger(1))
            ),
            (1, 1, 1)
        );
        for s in &sheets {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // The plates: each one hole (keyhole or pocket) in one outline; the
        // pocket wider than the keyhole's slot.
        let plates = hanger_plate(0).unwrap();
        let pocket = hanger_plate(1).unwrap();
        assert_eq!(plates.len(), 1);
        assert_eq!(plates[0].len(), 2, "an outline and the keyhole");
        let area = |s: &[Shape]| total_area2(s);
        assert!(area(&pocket) < area(&plates), "the pocket takes more wood");
        // The keyhole's head hole: 9 mm; its slot 4.5 mm: the plate keeps
        // 50·30 − (π·4.5² + 4.5·10) − a little for the overlap, mm².
        let a = f64::from(u32::try_from(area(&plates) / 2).unwrap()) / 1e6;
        assert!((a - (1_500.0 - 63.6 - 45.0 + 9.0)).abs() < 12.0, "{a}");
        // The back panel scores the plates' place: one rectangle, at the top.
        let back = sheets
            .iter()
            .find(|s| s.parts.contains(&PartKind::FrameBack))
            .unwrap();
        let score = &back
            .doc
            .paths
            .iter()
            .find(|x| x.op == Op::Score)
            .unwrap()
            .contours;
        assert!(!score.is_empty());
        let steps = assembly_steps(&p, sheets.len(), stock, 3_000);
        assert!(
            steps
                .iter()
                .any(|l| l.contains("glue the back panel onto the back ring"))
        );
        let b = ll_export::bom::text(&bom(&p, &sheets, stock, 3_000, "Ply"));
        assert!(
            b.iter().any(|l| l.contains("hanger plates"))
                && b.iter().any(|l| l.contains("nail or screw"))
        );
        // A printed keyhole insert takes the plates' place: no plates cut,
        // a printed line instead, the back panel still scored for it.
        let mut q = p.clone();
        q.make.printed_keyhole = true;
        let sheets = export_sheets(&q, &e, &acks, stock).unwrap().unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        assert!(parts.contains(&PartKind::FrameBack));
        assert!(!parts.iter().any(|k| matches!(k, PartKind::Hanger(_))));
        let b = ll_export::bom::text(&bom(&q, &sheets, stock, 3_000, "Ply"));
        assert!(!b.iter().any(|l| l.contains("hanger plates")));
        assert!(
            b.iter()
                .any(|l| l.contains("keyhole insert") && l.contains("PETG")),
            "{b:?}"
        );
        let steps = assembly_steps(&q, sheets.len(), stock, 3_000);
        assert!(steps.iter().any(|l| l.contains("printed keyhole insert")));
        // Without the frame, no back panel.
        p.make.frame = false;
        assert!(!frame_back(&p, frame_rings(&p, stock, 3_000).is_some()));
        q.make.frame = false;
        assert!(!crate::hanger::keyhole_printed(&q));
    }

    #[test]
    fn a_ring_frame_reaches_the_stacks_depth() {
        let mut p = stack_piece(6_000);
        p.make.frame = true;
        let stock = (304_800, 304_800);
        // 2 layers of 3 mm and one 6 mm gap: 12 mm, 4 rings, 2 of them plain.
        assert_eq!(frame_rings(&p, stock, 3_000), Some(2));
        let (w, _) = p.outline.size();
        assert_eq!(
            frame_rings(&p, (w + 2 * MARGIN, w + 2 * MARGIN), 3_000),
            None
        );
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        let n = |k: PartKind| parts.iter().filter(|x| **x == k).count();
        // Both layers ringed (the front too), 2 plain rings, 1 lip.
        assert_eq!(n(PartKind::Fence(0)) + n(PartKind::Fence(1)), 2);
        assert_eq!((n(PartKind::FrameRing), n(PartKind::FrameLip)), (2, 1));
        for s in &sheets {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // A plain ring on a sheet of its own is one hole (the slot) and one
        // outline.
        let ops = |s: &NestedSheet, op: Op| {
            s.doc
                .paths
                .iter()
                .find(|x| x.op == op)
                .map_or(0, |x| x.contours.len())
        };
        if let Some(ring) = sheets.iter().find(|s| s.parts == [PartKind::FrameRing]) {
            assert_eq!((ops(ring, Op::Cut), ops(ring, Op::Release)), (1, 1));
        }
        let steps = assembly_steps(&p, sheets.len(), stock, 3_000);
        assert!(
            steps
                .iter()
                .any(|l| l.starts_with("Frame: 4 rings (2 cut around the layers, 2 on their own)"))
        );
        let b = ll_export::bom::text(&bom(&p, &sheets, stock, 3_000, "Ply"));
        assert!(b.iter().any(|l| l.contains("4 × 8 mm frame ring")));
        // Glued: as deep as the layers, so no plain rings, and the fence
        // step gives way to the frame.
        p.assembly = Assembly::Glued;
        p.make.fence = true;
        assert_eq!(frame_rings(&p, stock, 3_000), Some(0));
        let steps = assembly_steps(&p, 3, stock, 3_000);
        assert!(!steps.iter().any(|l| l.starts_with("Fence:")));
    }

    #[test]
    fn a_front_in_another_wood_gets_its_own_sheets_and_kerf() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let stock = (304_800, 304_800);
        let plain = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let wide = crate::pipeline::Kerf::uniform(400);
        let woods = Woods {
            of_layer: vec![0, 1],
            kerf: vec![e.setup.kerf, wide],
        };
        let two = export_sheets_woods(&p, &e, &acks, stock, &[], &woods)
            .unwrap()
            .unwrap();
        // The front (layer 1) first, on a sheet of wood 1 of its own; the
        // back and the spacers on wood 0.
        assert_eq!(two[0].wood, 1);
        assert_eq!(two[0].parts, [PartKind::Layer(1)]);
        assert!(two[1..].iter().all(|s| s.wood == 0));
        assert!(
            two.iter()
                .flat_map(|s| &s.parts)
                .filter(|k| **k == PartKind::Spacer)
                .count()
                > 0
        );
        assert!(
            two.iter()
                .filter(|s| s.wood == 1)
                .all(|s| !s.parts.contains(&PartKind::Spacer))
        );
        // The front's outline is cut with wood 1's kerf: a different path.
        let release = |v: &[NestedSheet], k: PartKind| {
            v.iter()
                .find(|s| s.parts.contains(&k))
                .and_then(|s| s.doc.paths.iter().find(|x| x.op == Op::Release))
                .map(|x| x.contours.len())
        };
        assert_eq!(release(&two, PartKind::Layer(1)), Some(1));
        let front_two = &two[0].doc;
        let front_plain = plain
            .iter()
            .find(|s| s.parts.contains(&PartKind::Layer(1)))
            .map(|s| &s.doc)
            .unwrap();
        assert_ne!(write(front_two), write(front_plain));
        for s in &two {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // The BOM has a sheet line per wood.
        let b = ll_export::bom::text(&bom_woods(
            &p,
            &two,
            stock,
            3_000,
            &["Ply".to_owned(), "Walnut".to_owned()],
        ));
        assert!(b.iter().any(|l| l.contains("× Ply, 304.8")));
        assert!(b.iter().any(|l| l.starts_with("Laser: 1 × Walnut, 304.8")));
        // One wood: exactly as before.
        let same = export_sheets_woods(&p, &e, &acks, stock, &[], &Woods::default())
            .unwrap()
            .unwrap();
        assert_eq!(same, plain);
    }

    #[test]
    fn the_strictest_rules_of_two_woods() {
        let a = profiles();
        let b = crate::pipeline::ProfilesIn {
            min_width: a.min_width + 500,
            min_gap: a.min_gap - 100,
            grain_milli: 1_800,
            ..a
        };
        let s = a.strictest(&b);
        assert_eq!(
            (s.min_width, s.min_gap, s.grain_milli),
            (a.min_width + 500, a.min_gap, 1_800)
        );
        assert_eq!(s.kerf(), a.kerf());
    }

    #[test]
    fn the_bom_counts_what_was_nested_and_what_to_buy() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let stock = (304_800, 304_800);
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let spaced = ll_export::bom::text(&bom(&p, &sheets, stock, 3_000, "Ply"));
        let spacers = sheets
            .iter()
            .flat_map(|s| &s.parts)
            .filter(|k| **k == PartKind::Spacer)
            .count();
        assert!(spaced[0].starts_with(&format!(
            "Laser: {} × Ply, 304.8 × 304.8 mm sheet",
            sheets.len()
        )));
        assert!(spaced.contains(&"Laser: 2 × layer (front first)".to_owned()));
        assert!(spaced.contains(&format!(
            "Laser: {spacers} × 8 mm spacer disc (glued in stacks between the layers)"
        )));
        assert!(
            spaced
                .iter()
                .any(|l| l.contains("wood glue (PVA) (the spacer stacks)"))
        );
        assert!(!spaced.iter().any(|l| l.contains("dowel")));
        let mut g = p.clone();
        g.assembly = Assembly::Glued;
        g.make.fence = true;
        let e = Evaluator::new(64 << 20)
            .evaluate(&g, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&g, &e, &acks, stock).unwrap().unwrap();
        let glued = ll_export::bom::text(&bom(&g, &sheets, stock, 3_000, "Ply"));
        assert!(glued.contains(&"Laser: 1 × 8 mm fence ring (the gluing jig)".to_owned()));
        assert!(
            glued
                .iter()
                .any(|l| l.contains("3 mm dowel or brass rod") && l.contains("2 × 2 mm"))
        );
        assert!(glued.iter().any(|l| l.contains("flat base board")));
        assert!(!glued.iter().any(|l| l.contains("spacer")));
    }

    #[test]
    fn offcuts_take_the_small_parts_only_when_that_saves_a_sheet() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let spacers = |v: &[NestedSheet]| {
            v.iter()
                .flat_map(|s| &s.parts)
                .filter(|k| **k == PartKind::Spacer)
                .count()
        };
        let offcut = |free: Vec<Free>| Offcut {
            id: "t".to_owned(),
            material: "ply".to_owned(),
            thickness: 3_000,
            sheet: (304_800, 304_800),
            from: "old.svg".to_owned(),
            free,
        };
        // A 12 in sheet: the spacers fit beside the layers, free; an offcut
        // would only add a sheet to load, so it isn't used.
        let stock = (304_800, 304_800);
        let first = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        assert!(spacers(&first) > 0);
        let big = Free {
            x: 5_000,
            y: 5_000,
            w: 200_000,
            h: 200_000,
        };
        let same = export_sheets_with(&p, &e, &acks, stock, &[offcut(vec![big])])
            .unwrap()
            .unwrap();
        assert_eq!(same, first);
        // Every free rectangle a sheet reports is clear of its parts.
        let plan = plan_sheets(&p, 3_000, stock).unwrap();
        for (k, s) in first.iter().enumerate() {
            for f in &s.free {
                assert!(f.useful());
                for q in plan.iter().filter(|q| q.sheet == k) {
                    let apart = q.x + q.w <= f.x
                        || f.x + f.w <= q.x
                        || q.y + q.h <= f.y
                        || f.y + f.h <= q.y;
                    assert!(apart, "{f:?} overlaps {q:?}");
                }
            }
        }
        // Stock just big enough for a layer: the spacers need a sheet of
        // their own, and an offcut saves it.
        let (w, _) = p.outline.size();
        let tight = (w + 2 * MARGIN + 2_000, w + 2 * MARGIN + 2_000);
        let alone = export_sheets(&p, &e, &acks, tight).unwrap().unwrap();
        let small = Free {
            x: 5_000,
            y: 5_000,
            w: 60_000,
            h: 60_000,
        };
        let with = export_sheets_with(&p, &e, &acks, tight, &[offcut(vec![small])])
            .unwrap()
            .unwrap();
        assert_eq!(with.len(), alone.len());
        assert_eq!(spacers(&with), spacers(&alone));
        let fresh: Vec<&NestedSheet> = with.iter().filter(|s| s.offcut.is_none()).collect();
        assert_eq!(fresh.len(), alone.len() - 1, "one fresh sheet saved");
        assert!(fresh.iter().all(|s| !s.parts.contains(&PartKind::Spacer)));
        let last = with.last().unwrap();
        assert_eq!(last.offcut, Some(0));
        assert_eq!((last.doc.width_um, last.doc.height_um), (304_800, 304_800));
        let planned = plan_sheets_with(&p, 3_000, tight, &[offcut(vec![small])]).unwrap();
        for q in planned.parts.iter().filter(|q| q.kind == PartKind::Spacer) {
            assert!(
                q.x >= small.x
                    && q.y >= small.y
                    && q.x + q.w <= small.x + small.w
                    && q.y + q.h <= small.y + small.h,
                "{q:?} outside the offcut's free area"
            );
        }
        for s in &with {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // Too small for them all: not used.
        let tiny = Free {
            x: 5_000,
            y: 5_000,
            w: 20_000,
            h: 20_000,
        };
        let none = export_sheets_with(&p, &e, &acks, tight, &[offcut(vec![tiny])])
            .unwrap()
            .unwrap();
        assert_eq!(none, alone);
    }

    #[test]
    fn a_big_rectangle_gets_corner_locators() {
        let mut p = stack_piece(6_000);
        p.assembly = Assembly::Glued;
        p.make.fence = true;
        let um = |v: i32| ll_model::units::Um::new_checked(i64::from(v)).unwrap();
        p.outline = Outline::RoundedRect {
            w: um(100_000),
            h: um(120_000),
            r: um(10_000),
            frame: None,
        };
        // A whole ring fits a 12 in sheet: no locators.
        assert!(!corner_locators(&p, (304_800, 304_800)));
        // On a sheet just bigger than the piece: two per course.
        let stock = (100_000 + 2 * MARGIN + 4_000, 120_000 + 2 * MARGIN + 4_000);
        assert!(corner_locators(&p, stock));
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks: BTreeSet<_> = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let locs: Vec<PartKind> = sheets
            .iter()
            .flat_map(|s| s.parts.clone())
            .filter(|k| matches!(k, PartKind::Locator(_)))
            .collect();
        assert_eq!(locs, [PartKind::Locator(0), PartKind::Locator(1)]);
        for s in &sheets {
            assert!(lint(&write(&s.doc)).is_empty());
        }
        // An L: the ring in a corner window, 8 mm wide, hugging the outline.
        let [a, b] = locator_shapes(&p).unwrap();
        for l in [&a, &b] {
            let bx = shape_box(l);
            assert!(bx.2 - bx.0 > 30_000 && bx.3 - bx.1 > 30_000, "{bx:?}");
            let area = ll_core::ops::total_area2(l) / 2;
            // Two arms of about 42 mm × 8 mm.
            assert!((500_000_000..800_000_000).contains(&area), "{area}");
        }
        // Opposite corners.
        assert!(shape_box(&a).0 < 0 && shape_box(&b).2 > 0);
        let steps = assembly_steps(&p, sheets.len(), stock, 3_000);
        assert!(steps.iter().any(|l| l.starts_with("Corner locators:")));
        // Printed jig corners take their place: none cut, two printed, one
        // course tall (2 layers: 3 mm), side by side within the bed.
        let mut q = p.clone();
        q.make.printed_jig = true;
        let j = crate::jig::jig_corners(&q, stock, 3_000).unwrap().unwrap();
        assert_eq!(j.height, 3_000);
        for (s, at) in j.solids.iter().zip(j.at) {
            assert!(s.is_closed());
            let (lo, hi) = s.bounds();
            assert_eq!((lo[2], hi[2]), (0, 3_000));
            assert!(at[0] + lo[0] >= 5_000 && at[0] + hi[0] <= 251_000);
            assert!(at[1] + lo[1] >= 5_000 && at[1] + hi[1] <= 251_000);
        }
        // The two don't touch.
        let (a0, a1) = j.solids[0].bounds();
        let (b0, b1) = j.solids[1].bounds();
        let apart = a1[0] < b0[0] || b1[0] < a0[0] || a1[1] < b0[1] || b1[1] < a0[1];
        let footprint = |s: &ll_mesh::solid::Solid| {
            let top: std::collections::BTreeSet<(i32, i32)> = s
                .vertices
                .iter()
                .filter(|v| v[2] == 3_000)
                .map(|v| (v[0], v[1]))
                .collect();
            top
        };
        assert!(apart || footprint(&j.solids[0]).is_disjoint(&footprint(&j.solids[1])));
        // Nested: the pair takes little more than one corner's box.
        let side = 120_000 * 35 / 100;
        let span = |k: usize| a1[k].max(b1[k]) - a0[k].min(b0[k]);
        assert!(
            span(0) < side + 20_000 && span(1) < side + 20_000,
            "{} × {}",
            span(0),
            span(1)
        );
        assert!(crate::jig::three_mf(&j).unwrap().starts_with(b"PK"));
        let sheets = export_sheets(&q, &e, &acks, stock).unwrap().unwrap();
        assert!(
            !sheets
                .iter()
                .flat_map(|s| s.parts.clone())
                .any(|k| matches!(k, PartKind::Locator(_)))
        );
        let b = ll_export::bom::text(&bom(&q, &sheets, stock, 3_000, "Ply"));
        assert!(!b.iter().any(|l| l.contains("corner locator")));
        assert!(
            b.iter().any(|l| l.contains("2 × jig corner (3 mm tall)")),
            "{b:?}"
        );
        let steps = assembly_steps(&q, sheets.len(), stock, 3_000);
        assert!(steps.iter().any(|l| l.starts_with("Jig corners:")));
        // Not asked: none.
        assert!(crate::jig::jig_corners(&p, stock, 3_000).unwrap().is_none());
    }

    /// Pieces that have every kind of part between them, each with the sheet
    /// it's cut from.
    fn pieces_with_every_part() -> [(Piece, (i32, i32)); 5] {
        let big = (304_800, 304_800);
        let mut framed = stack_piece(6_000);
        framed.make.frame = true;
        framed.make.frame_back = true;
        let mut fenced = stack_piece(6_000);
        fenced.assembly = Assembly::Glued;
        fenced.make.fence = true;
        let (d, _) = fenced.outline.size();
        let tight = |w: i32, h: i32| (w + 2 * MARGIN + 4_000, h + 2 * MARGIN + 4_000);
        let mut corners = fenced.clone();
        let um = |v| ll_model::units::Um::new_checked(v).unwrap();
        corners.outline = Outline::RoundedRect {
            w: um(100_000),
            h: um(120_000),
            r: um(5_000),
            frame: None,
        };
        [
            (stack_piece(6_000), big),
            (framed, big),
            (fenced.clone(), big),
            (fenced, tight(d, d)),
            (corners, tight(100_000, 120_000)),
        ]
    }

    /// What the views show as scored on a sheet is what its cut file scores.
    #[test]
    fn what_is_shown_as_scored_is_what_the_sheets_score() {
        let mut on_back = 0;
        for (p, stock) in pieces_with_every_part() {
            let e = Evaluator::new(64 << 20)
                .evaluate(&p, profiles(), Lod::Full)
                .unwrap();
            let acks = e.issues.iter().map(|i| i.id).collect();
            let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
            let words = |sheet: usize, c: &Contour| format!("{sheet}: {c:?}");
            let mut cut: Vec<String> = Vec::new();
            for (k, sheet) in sheets.iter().enumerate() {
                let scored = sheet.doc.paths.iter().filter(|q| q.op == Op::Score);
                cut.extend(scored.flat_map(|q| &q.contours).map(|c| words(k, c)));
            }
            let marks = part_marks(&p, stock, 3_000, e.setup.kerf_release).unwrap();
            let mut shown = Vec::new();
            for q in plan_sheets(&p, 3_000, stock).unwrap() {
                let at = (q.x + q.w / 2, q.y + q.h / 2);
                let mut its = |all: &[Contour]| {
                    shown.extend(place(all, at).iter().map(|c| words(q.sheet, c)));
                };
                if let PartKind::Layer(i) = q.kind {
                    its(&e.layers[i].written.written().score);
                }
                if let Some((_, m)) = marks.iter().find(|(k, _)| *k == q.kind) {
                    its(m);
                    on_back += usize::from(q.kind == PartKind::FrameBack);
                }
            }
            cut.sort();
            shown.sort();
            assert!(!cut.is_empty());
            assert!(cut == shown, "{} scored, {} shown", cut.len(), shown.len());
        }
        assert!(on_back > 0, "no hanger's place");
    }

    /// A single layer keeps what's engraved on it, on every copy.
    #[test]
    fn copies_are_engraved_like_the_layer() {
        use ll_gen::recipe::{Wood, mandala_piece, with_texture};
        use ll_gen::texture::{Kind, Tone};
        let mut p = with_texture(
            mandala_piece(2, 120_000, 6_000, Wood::PLY),
            Kind::Halftone,
            Tone::Flat,
        );
        p.layers.truncate(1);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks = e.issues.iter().map(|i| i.id).collect();
        let dots = face_engrave(&e.layers[0]).len();
        assert!(dots > 10, "{dots} dots");
        let sheets = export_copies(&p, &e, &acks, (304_800, 304_800), 3)
            .unwrap()
            .unwrap();
        let [sheet] = &sheets[..] else {
            panic!("{} sheets", sheets.len());
        };
        // Before anything's cut.
        assert_eq!(sheet.doc.paths[0].op, Op::Engrave);
        assert_eq!(sheet.doc.paths[0].contours.len(), 3 * dots);
        assert!(lint(&write(&sheet.doc)).is_empty());
    }

    /// Every part a plan places has a shape to show it by, about the middle
    /// of its box and as big as the box less its room for the kerf.
    #[test]
    fn every_planned_part_has_its_shape() {
        let mut seen = BTreeSet::new();
        for (p, stock) in &pieces_with_every_part() {
            let shapes = part_shapes(p, *stock, 3_000, 150).unwrap();
            let (w, _) = p.outline.size();
            for q in plan_sheets(p, 3_000, *stock).unwrap() {
                // A layer's box has room for the ring round it, or none.
                let kind = match q.kind {
                    PartKind::Layer(_) if q.w == w => continue,
                    PartKind::Layer(_) => PartKind::Fence(0),
                    k => k,
                };
                let sh = &shapes.iter().find(|(k, _)| *k == kind).unwrap().1;
                let b = shape_box(sh);
                for (lo, hi, size) in [(b.0, b.2, q.w), (b.1, b.3, q.h)] {
                    assert!((lo + hi).abs() <= 2, "{kind:?} is at {b:?}");
                    // A circle's flats lie a few µm outside it.
                    let room = size - (hi - lo);
                    assert!((-20..=1_020).contains(&room), "{kind:?}: {b:?} in {q:?}");
                }
                seen.insert(format!("{kind:?}"));
            }
        }
        assert_eq!(seen.len(), 10, "{seen:?}");
    }

    #[test]
    fn too_big_for_a_whole_ring_gets_a_segmented_fence() {
        let mut p = stack_piece(6_000);
        p.assembly = Assembly::Glued;
        p.make.fence = true;
        let (w, _) = p.outline.size();
        let stock = (w + 2 * MARGIN + 4_000, w + 2 * MARGIN + 4_000);
        assert!(!fenced(&p, stock));
        let k = fence_segments(&p, stock).unwrap();
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let acks = e.issues.iter().map(|i| i.id).collect();
        let sheets = export_sheets(&p, &e, &acks, stock).unwrap().unwrap();
        let parts: Vec<PartKind> = sheets.iter().flat_map(|s| s.parts.clone()).collect();
        let arcs = parts
            .iter()
            .filter(|x| **x == PartKind::FenceSegment)
            .count();
        // One ring of k arcs per layer behind the front, after the layers.
        assert_eq!(arcs, usize::try_from(k).unwrap() * (p.layers.len() - 1));
        assert_eq!(parts[..2], [PartKind::Layer(1), PartKind::Layer(0)]);
        for sh in &sheets {
            assert!(lint(&write(&sh.doc)).is_empty());
        }
        // An arc is the ring's 1/k: 8 mm wide, 0.2 mm clear of the layer.
        let (ri, ro) = segment_radii(w / 2);
        let arc = fence_segment(w / 2, k);
        let area = f64::from(u32::try_from(ll_core::ops::total_area2(&arc) / 2).unwrap());
        let want = core::f64::consts::PI
            * (f64::from(ro) * f64::from(ro) - f64::from(ri) * f64::from(ri))
            / f64::from(k);
        assert!((area / want - 1.0).abs() < 0.01, "{area} vs {want}");
        let (bw, bh) = segment_box(w / 2, k);
        for pt in arc.iter().flatten().flatten() {
            assert!(
                2 * pt.x.abs() <= bw && 2 * pt.y.abs() <= bh,
                "{pt:?} outside its box"
            );
        }
        // Not round, or spaced, or fence off: none.
        p.make.fence = false;
        assert_eq!(fence_segments(&p, stock), None);
    }

    #[test]
    fn the_stack_nests_front_first_with_spacers_after() {
        let p = stack_piece(6_000);
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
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
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        assert!(matches!(
            export_sheets(&p, &e, &BTreeSet::new(), (100_000, 100_000)).unwrap(),
            Err(NestBlocked::TooBig(_))
        ));
    }
}
