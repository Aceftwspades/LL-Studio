//! Runs a piece through the engine (evaluate at Full LOD, report, gate,
//! export) for the piece commands. Findings are reported in sheet
//! coordinates, so they match what LightBurn shows.
//!
//! Errors block the file; notes to check block it unless `--accept-notes`
//! (the command-line "Cut as is"), which acknowledges every note.

use ll_core::geom::Point;
use ll_core::validate::Finding;
use ll_engine::export::{Layout, export, layout};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_export::svg::write::{Document, mm};
use ll_model::issue::{IssueCode, IssueId, Severity};
use ll_model::profiles::{AxisKerf, FaceKerf};
use ll_model::project::Piece;
use ll_model::units::Um;
use std::collections::BTreeSet;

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

impl Rules {
    /// Engine profile inputs: one kerf for every face, axis and op class.
    pub(crate) fn profiles(&self, thickness: i32) -> Result<ProfilesIn, String> {
        let k = Um::new_checked(i64::from(self.kerf)).map_err(|e| e.to_string())?;
        let face = FaceKerf { top: k, bottom: k };
        let axis = AxisKerf { x: face, y: face };
        Ok(ProfilesIn {
            inner: axis,
            release: axis,
            min_width: self.min_width,
            min_gap: self.min_gap,
            thickness,
        })
    }
}

/// What a run produced.
pub(crate) struct Made {
    /// The document, if the gate let it through.
    pub(crate) doc: Option<Document>,
    /// Plain-language report lines.
    pub(crate) report: Vec<String>,
    /// Sheet layout.
    pub(crate) layout: Layout,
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

/// Evaluates, reports and exports `piece`. `name(i)` names layer i in reports.
pub(crate) fn make(
    piece: &Piece,
    rules: &Rules,
    thickness: i32,
    name: impl Fn(usize) -> &'static str,
) -> Result<Made, String> {
    let profiles = rules.profiles(thickness)?;
    let eval = Evaluator::new(256 << 20)
        .evaluate(piece, &profiles, Lod::Full)
        .map_err(|e| e.to_string())?;
    let layout = layout(piece, thickness).ok_or("only round outlines are supported for now")?;
    let at = |i: usize, p: Point| {
        let (x, y) = layout.layer_at.get(i).copied().unwrap_or((0, 0));
        Point::new(p.x + x, p.y + y)
    };
    let mut report = Vec::new();
    for (i, layer) in eval.layers.iter().enumerate() {
        for failure in &layer.geom.layer().failures {
            let on = if name(i).is_empty() {
                String::new()
            } else {
                format!("{}: ", name(i))
            };
            report.push(format!("error: {on}{failure}"));
        }
        for issue in eval.issues.iter().filter(|x| x.index == i) {
            if issue.finding.code == IssueCode::FeatureFailed {
                continue; // reported above, in words
            }
            let f = Finding {
                at: at(i, issue.finding.at),
                ..issue.finding.clone()
            };
            report.push(describe(&f, name(i)));
        }
        report.extend(
            layer
                .geom
                .layer()
                .filled
                .iter()
                .map(|&p| describe_filled(at(i, p))),
        );
    }
    let acks: BTreeSet<IssueId> = if rules.accept_notes {
        eval.issues
            .iter()
            .filter(|i| i.finding.code.severity() == Severity::Advisory)
            .map(|i| i.id)
            .collect()
    } else {
        BTreeSet::new()
    };
    let doc = match export(piece, &eval, &acks).map_err(|e| e.to_string())? {
        Ok(sheet) => Some(sheet.doc),
        Err(why) => {
            report.extend(why.iter().map(ToString::to_string));
            None
        }
    };
    Ok(Made {
        doc,
        report,
        layout,
    })
}

/// Parses a length in mm to µm, for option `name`.
pub(crate) fn um(v: Option<&String>, name: &str) -> Result<i32, String> {
    let v = v.ok_or(format!("{name} needs a value in mm"))?;
    ll_model::units::Um::parse_mm(v)
        .map(ll_model::units::Um::get)
        .map_err(|e| format!("{name}: {e}"))
}
