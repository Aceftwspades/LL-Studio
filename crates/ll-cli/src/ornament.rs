//! `ll-cli ornament`: the first end-to-end piece. It generates a lace
//! ornament, composes it with the hole rule, checks it (one sheet, minimum
//! width, minimum gap), compensates kerf, and writes a contract-checked SVG.
//!
//! Errors block the file; notes to check block it unless `--accept-notes`
//! (the command-line "Cut as is"), mirroring the export gate (ARCHITECTURE §4).

use crate::piece::{Rules, check, describe, describe_filled, emit, gate};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_gen::lace::{LaceSpec, lace};

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) spec: LaceSpec,
    pub(crate) rules: Rules,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            spec: LaceSpec::ornament_70(),
            rules: Rules::default(),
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

/// Runs generation, checks and kerf compensation.
pub(crate) fn run(opts: &Options) -> Result<Outcome, String> {
    let margin = 5_000;
    let side = opts.spec.diameter + 2 * margin;
    let c = side / 2;
    let (outlines, holes) = lace(&opts.spec, c, c);
    let checked = check(&outlines, &holes, &opts.rules)?;
    let mut report: Vec<String> = checked.findings.iter().map(|f| describe(f, "")).collect();
    report.extend(checked.filled.iter().map(|p| describe_filled(*p)));
    if let Some(reason) = gate(&checked.findings, opts.rules.accept_notes) {
        report.push(reason);
        return Ok(Outcome { doc: None, report });
    }
    let (cut, release) = emit(&checked.material, opts.rules.kerf)?;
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
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--diameter" => o.spec.diameter = crate::piece::um(val, name)?,
            "--petals" => {
                o.spec.petals = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (3..=72).contains(n))
                    .ok_or("--petals needs a number from 3 to 72")?;
            }
            "--kerf" => o.rules.kerf = crate::piece::um(val, name)?,
            "--min-width" => o.rules.min_width = crate::piece::um(val, name)?,
            "--min-gap" => o.rules.min_gap = crate::piece::um(val, name)?,
            "--out" => out = Some(val.ok_or("--out needs a file name")?.clone()),
            "--accept-notes" => {
                o.rules.accept_notes = true;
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
        "4104d56512cc16aa38fc78090c0ce55f73505781210f07e6accb3204f928ee7c";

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
        // 143 arcs of 412 segments today: the lens flanks between the kerf
        // offset's join points stay lines where an arc would bulge > 2·tol.
        assert!(arcs * 3 > segs, "{arcs} arcs of {segs} segments");
        assert!(segs < 450, "{segs} segments: refit should keep files small");
    }

    #[test]
    fn kerf_compensation_grows_material_by_half_the_kerf() {
        let a = run(&Options {
            rules: Rules {
                kerf: 0,
                ..Rules::default()
            },
            ..Options::default()
        })
        .unwrap()
        .doc
        .unwrap();
        let b = run(&Options {
            rules: Rules {
                kerf: 200,
                ..Rules::default()
            },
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
        let budget = 2 * (crate::piece::TOL + 1);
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
                rules: Rules {
                    accept_notes: true,
                    ..Rules::default()
                },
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
            rules: Rules {
                accept_notes: true,
                ..Rules::default()
            },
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
            (o.spec.diameter, o.spec.petals, o.rules.kerf, out),
            (100_000, 16, 150, None)
        );
        assert_eq!(o.spec.ring_radius, 20_000 * 100 / 70);
        assert!(parse(&["--petals".to_owned(), "2".to_owned()]).is_err());
        assert!(parse(&["--diameter".to_owned(), "500".to_owned()]).is_err());
    }
}
