//! `ll-cli ornament`: the first end-to-end piece. It generates a lace
//! ornament, composes it with the hole rule, checks it (one sheet, minimum
//! width, minimum gap), compensates kerf, and writes a contract-checked SVG.
//!
//! Errors block the file; notes to check block it unless `--accept-notes`
//! (the command-line "Cut as is"), mirroring the export gate (ARCHITECTURE §4).

use ll_core::compose::cut_holes;
use ll_core::finalize::refit;
use ll_core::flatten::area2;
use ll_core::ops::offset;
use ll_core::validate::{Finding, connectivity, min_gap, min_width};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::lace::{LaceSpec, lace};
use ll_model::issue::{IssueCode, Severity};

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) spec: LaceSpec,
    pub(crate) kerf: i32,
    pub(crate) min_width: i32,
    pub(crate) min_gap: i32,
    pub(crate) accept_notes: bool,
}

impl Default for Options {
    fn default() -> Self {
        // Seeds: 3 mm ply on a 20 W diode (PLAN §10): kerf (0.22 + 0.12) / 2, w 2.0, g 2.5.
        Self {
            spec: LaceSpec::ornament_70(),
            kerf: 170,
            min_width: 2_000,
            min_gap: 2_500,
            accept_notes: false,
        }
    }
}

/// What the run produced.
pub(crate) struct Outcome {
    /// The document, if the gate let it through.
    pub(crate) doc: Option<Document>,
    /// Plain-language report lines.
    pub(crate) report: Vec<String>,
}

const TOL: i32 = 10; // flattening tolerance, µm

fn describe(f: &Finding) -> String {
    let what = match f.code {
        IssueCode::NotConnected => {
            "a piece would fall out (the ornament isn't one connected sheet)"
        }
        IssueCode::ThinWall => "a wall is thinner than the minimum width",
        IssueCode::NarrowGap => "a gap is narrower than the minimum gap",
        _ => "a problem was found",
    };
    let mark = match f.code.severity() {
        Severity::Hard => "error",
        Severity::Advisory => "note to check",
        Severity::Info => "info",
    };
    format!("{mark}: {what} near ({}, {}) mm", mm(f.at.x), mm(f.at.y))
}

/// Runs generation, checks and kerf compensation.
pub(crate) fn run(opts: &Options) -> Result<Outcome, String> {
    let margin = 5_000;
    let side = opts.spec.diameter + 2 * margin;
    let c = side / 2;
    let (outlines, holes) = lace(&opts.spec, c, c);
    let composed = cut_holes(&outlines, &holes, TOL, opts.min_gap).map_err(|e| e.to_string())?;
    let mut findings = connectivity(&composed.material);
    findings.extend(min_width(&composed.material, opts.min_width, TOL).map_err(|e| e.to_string())?);
    findings.extend(min_gap(&composed.material, opts.min_gap, TOL).map_err(|e| e.to_string())?);
    let mut report: Vec<String> = findings.iter().map(describe).collect();
    for p in &composed.filled {
        report.push(format!(
            "info: a hole near ({}, {}) mm is smaller than the minimum gap and stays solid",
            mm(p.x),
            mm(p.y)
        ));
    }
    let hard = findings.iter().any(|f| f.code.severity() == Severity::Hard);
    let notes = findings
        .iter()
        .filter(|f| f.code.severity() == Severity::Advisory)
        .count();
    if hard {
        report.push("Not written: fix the errors above.".to_owned());
        return Ok(Outcome { doc: None, report });
    }
    if notes > 0 && !opts.accept_notes {
        report.push(format!(
            "Not written: {notes} note(s) to check. Re-run with --accept-notes to cut as is."
        ));
        return Ok(Outcome { doc: None, report });
    }
    // Kerf compensation: the laser removes k/2 each side, so the written
    // material is grown by k/2 and the cut piece matches the design.
    let written = offset(&composed.material, opts.kerf / 2, TOL).map_err(|e| e.to_string())?;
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
    let doc = Document {
        width_um: side,
        height_um: side,
        paths: vec![
            PathItem {
                op: Op::Cut,
                contours: cut,
            },
            PathItem {
                op: Op::Release,
                contours: release,
            },
        ],
    };
    Ok(Outcome {
        doc: Some(doc),
        report,
    })
}

/// Parses `--name value` options over the defaults.
pub(crate) fn parse(args: &[String]) -> Result<(Options, Option<String>), String> {
    let mut o = Options::default();
    let mut out = None;
    let mut i = 0;
    let um = |v: Option<&String>, name: &str| -> Result<i32, String> {
        let v = v.ok_or(format!("{name} needs a value in mm"))?;
        ll_model::units::Um::parse_mm(v)
            .map(ll_model::units::Um::get)
            .map_err(|e| format!("{name}: {e}"))
    };
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--diameter" => o.spec.diameter = um(val, name)?,
            "--petals" => {
                o.spec.petals = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (3..=72).contains(n))
                    .ok_or("--petals needs a number from 3 to 72")?;
            }
            "--kerf" => o.kerf = um(val, name)?,
            "--min-width" => o.min_width = um(val, name)?,
            "--min-gap" => o.min_gap = um(val, name)?,
            "--out" => out = Some(val.ok_or("--out needs a file name")?.clone()),
            "--accept-notes" => {
                o.accept_notes = true;
                i += 1;
                continue;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if !(20_000..=290_000).contains(&o.spec.diameter) {
        return Err("--diameter must be between 20 and 290 mm".to_owned());
    }
    // Keep the motif proportional to the diameter (the defaults are for 70 mm).
    let diameter = i64::from(o.spec.diameter);
    let scale = |v: i32| i32::try_from(i64::from(v) * diameter / 70_000).unwrap_or(v);
    let d = LaceSpec::ornament_70();
    o.spec = LaceSpec {
        petal_len: scale(d.petal_len),
        petal_width: scale(d.petal_width),
        ring_radius: scale(d.ring_radius),
        centre_hole: scale(d.centre_hole),
        ..o.spec
    };
    Ok((o, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn default_ornament_passes_and_lints() {
        let out = run(&Options::default()).unwrap();
        assert!(out.report.is_empty(), "{:?}", out.report);
        let svg = write(&out.doc.unwrap());
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
    }

    /// The whole pipeline (generate → compose → check → kerf → refit → write)
    /// must give the same bytes on every OS; CI asserts this on Windows too.
    #[test]
    fn output_bytes_are_fixed_across_platforms() {
        let svg = write(&run(&Options::default()).unwrap().doc.unwrap());
        assert_eq!(
            blake3::hash(svg.as_bytes()).to_hex().to_string(),
            EXPECTED_ORNAMENT
        );
    }

    const EXPECTED_ORNAMENT: &str =
        "100e980946401c1bfae04e144fdf602bd7e03d8690a195feaf758e7763a1e8e6";

    #[test]
    fn the_file_uses_true_arcs() {
        let doc = run(&Options::default()).unwrap().doc.unwrap();
        let segs: usize = doc
            .paths
            .iter()
            .flat_map(|p| &p.contours)
            .map(|c| c.segs.len())
            .sum();
        let arcs: usize = doc
            .paths
            .iter()
            .flat_map(|p| &p.contours)
            .flat_map(|c| &c.segs)
            .filter(|s| matches!(s, ll_core::geom::Seg::Arc { .. }))
            .count();
        assert!(arcs * 2 > segs, "{arcs} arcs of {segs} segments");
        assert!(segs < 400, "{segs} segments: refit should keep files small");
    }

    #[test]
    fn kerf_compensation_grows_material_by_half_the_kerf() {
        let a = run(&Options {
            kerf: 0,
            ..Options::default()
        })
        .unwrap()
        .doc
        .unwrap();
        let b = run(&Options {
            kerf: 200,
            ..Options::default()
        })
        .unwrap()
        .doc
        .unwrap();
        let width = |d: &Document| {
            // Measure the true extent: flatten the arcs first.
            let poly = ll_core::flatten::flatten(&d.paths[1].contours[0], 1);
            let xs: Vec<i32> = poly.iter().map(|p| p.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        let grow = width(&b) - width(&a);
        // k = 200 µm grows the width by k. Each side's refitted arc may sit up to
        // TOL + 1 µm from its polygon, so allow 2 × (TOL + 1) either way.
        let budget = 2 * (TOL + 1);
        assert!(
            (200 - budget..=200 + budget).contains(&grow),
            "outline grew {grow} µm (expect 200 ± {budget})"
        );
    }

    #[test]
    fn notes_block_the_file_unless_accepted() {
        let crowded = Options {
            spec: LaceSpec {
                petals: 18,
                ..LaceSpec::ornament_70()
            },
            ..Options::default()
        };
        let out = run(&crowded).unwrap();
        assert!(out.doc.is_none());
        assert!(
            out.report
                .iter()
                .all(|l| l.starts_with("note to check") || l.starts_with("Not written")),
            "{:?}",
            out.report
        );
        assert!(
            run(&Options {
                accept_notes: true,
                ..crowded
            })
            .unwrap()
            .doc
            .is_some()
        );
    }

    #[test]
    fn errors_block_the_file_even_when_notes_are_accepted() {
        // 30 petals overlap and cut the centre loose: it would fall out.
        let broken = Options {
            spec: LaceSpec {
                petals: 30,
                ..LaceSpec::ornament_70()
            },
            accept_notes: true,
            ..Options::default()
        };
        let out = run(&broken).unwrap();
        assert!(out.doc.is_none());
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("error: a piece would fall out"))
        );
    }

    #[test]
    fn options_parse_and_scale() {
        let args: Vec<String> = ["--diameter", "100", "--petals", "16", "--kerf", "0.15"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let (o, out) = parse(&args).unwrap();
        assert_eq!(
            (o.spec.diameter, o.spec.petals, o.kerf, out),
            (100_000, 16, 150, None)
        );
        assert_eq!(o.spec.ring_radius, 20_000 * 100 / 70);
        assert!(parse(&["--petals".to_owned(), "2".to_owned()]).is_err());
        assert!(parse(&["--diameter".to_owned(), "500".to_owned()]).is_err());
    }
}
