//! The per-part pipeline shared by the piece commands: compose with the hole
//! rule, check, gate, then kerf-compensate and refit for writing.
//!
//! Errors block the file; notes to check block it unless `--accept-notes`
//! (the command-line "Cut as is"), mirroring the export gate (ARCHITECTURE §4).

use ll_core::compose::cut_holes;
use ll_core::finalize::refit;
use ll_core::flatten::area2;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Shape, offset};
use ll_core::validate::{Finding, connectivity, min_gap, min_width};
use ll_export::svg::write::mm;
use ll_model::issue::{IssueCode, Severity};

/// Flattening tolerance, µm.
pub(crate) const TOL: i32 = 10;

/// Design rules for one run (µm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rules {
    pub(crate) kerf: i32,
    pub(crate) min_width: i32,
    pub(crate) min_gap: i32,
    pub(crate) accept_notes: bool,
}

impl Default for Rules {
    fn default() -> Self {
        // Seeds: 3 mm ply on a 20 W diode (PLAN §10): kerf (0.22 + 0.12) / 2, w 2.0, g 2.5.
        Self {
            kerf: 170,
            min_width: 2_000,
            min_gap: 2_500,
            accept_notes: false,
        }
    }
}

/// A composed and checked part.
pub(crate) struct Checked {
    pub(crate) material: Vec<Shape>,
    pub(crate) findings: Vec<Finding>,
    /// Holes the hole rule left solid (a point on each).
    pub(crate) filled: Vec<Point>,
}

/// Composes outline − holes and runs the connectivity, width and gap checks.
pub(crate) fn check(
    outlines: &[Contour],
    holes: &[Contour],
    rules: &Rules,
) -> Result<Checked, String> {
    let composed = cut_holes(outlines, holes, TOL, rules.min_gap).map_err(|e| e.to_string())?;
    let m = &composed.material;
    let mut findings = connectivity(m);
    findings.extend(min_width(m, rules.min_width, TOL).map_err(|e| e.to_string())?);
    findings.extend(min_gap(m, rules.min_gap, TOL).map_err(|e| e.to_string())?);
    Ok(Checked {
        material: composed.material,
        findings,
        filled: composed.filled,
    })
}

/// One plain-language report line; `part` names the part ("" for a single part).
pub(crate) fn describe(f: &Finding, part: &str) -> String {
    let what = match f.code {
        IssueCode::NotConnected => {
            if part.is_empty() {
                "a piece would fall out (the ornament isn't one connected sheet)".to_owned()
            } else {
                "a piece would fall out (it isn't one connected sheet)".to_owned()
            }
        }
        IssueCode::ThinWall => "a wall is thinner than the minimum width".to_owned(),
        IssueCode::NarrowGap => "a gap is narrower than the minimum gap".to_owned(),
        IssueCode::FeatureVisible => {
            "a spacer would show from the front at 30°, or sits over a hole".to_owned()
        }
        _ => "a problem was found".to_owned(),
    };
    let mark = match f.code.severity() {
        Severity::Hard => "error",
        Severity::Advisory => "note to check",
        Severity::Info => "info",
    };
    let on = if part.is_empty() {
        String::new()
    } else {
        format!("{part}: ")
    };
    format!(
        "{mark}: {on}{what} near ({}, {}) mm",
        mm(f.at.x),
        mm(f.at.y)
    )
}

/// The report line for a hole the hole rule left solid.
pub(crate) fn describe_filled(p: Point) -> String {
    format!(
        "info: a hole near ({}, {}) mm is smaller than the minimum gap and stays solid",
        mm(p.x),
        mm(p.y)
    )
}

/// The export gate: `Some(reason)` when the file must not be written.
pub(crate) fn gate(findings: &[Finding], accept_notes: bool) -> Option<String> {
    if findings.iter().any(|f| f.code.severity() == Severity::Hard) {
        return Some("Not written: fix the errors above.".to_owned());
    }
    let notes = findings
        .iter()
        .filter(|f| f.code.severity() == Severity::Advisory)
        .count();
    if notes > 0 && !accept_notes {
        return Some(format!(
            "Not written: {notes} note(s) to check. Re-run with --accept-notes to cut as is."
        ));
    }
    None
}

/// Kerf compensation and refit: the laser removes k/2 each side, so the
/// written material is grown by k/2 and the cut part matches the design.
/// Returns (inner cuts, release cuts).
pub(crate) fn emit(material: &[Shape], kerf: i32) -> Result<(Vec<Contour>, Vec<Contour>), String> {
    let written = offset(material, kerf / 2, TOL).map_err(|e| e.to_string())?;
    let (mut cut, mut release) = (Vec::new(), Vec::new());
    for poly in written.iter().flatten() {
        // Finalize: fit true arcs back onto the polyline (ADR-0007).
        let Some(contour) = refit(poly, true, TOL) else {
            continue;
        };
        if area2(poly) < 0 {
            cut.push(contour);
        } else {
            release.push(contour);
        }
    }
    Ok((cut, release))
}

/// Parses a length in mm to µm, for option `name`.
pub(crate) fn um(v: Option<&String>, name: &str) -> Result<i32, String> {
    let v = v.ok_or(format!("{name} needs a value in mm"))?;
    ll_model::units::Um::parse_mm(v)
        .map(ll_model::units::Um::get)
        .map_err(|e| format!("{name}: {e}"))
}
