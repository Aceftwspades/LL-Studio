//! `ll-cli stack`: the M1 two-layer spaced test stack (PLAN §6.4, §13).
//!
//! One sheet: the back lace layer (left), the front frame layer (right) and a
//! row of spacer discs. Every part goes through the piece pipeline; then the
//! spacers are checked against the back layer's hidden area (the front frame
//! eroded for a 30° view across the gap). The back layer gets scored circles
//! where the spacers go.

use crate::piece::{Rules, check, describe, describe_filled, emit, gate};
use ll_core::flatten::{area2, flatten};
use ll_core::geom::{Contour, Point};
use ll_core::validate::{Finding, hidden};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::stack::{StackSpec, back, front, spacer};

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) spec: StackSpec,
    /// Spacer discs stacked per gap.
    pub(crate) spacers_high: u32,
    /// Stock thickness (sets the gap: spacers_high × thickness).
    pub(crate) thickness: i32,
    pub(crate) rules: Rules,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            spec: StackSpec::test_120(),
            spacers_high: 2,
            thickness: 3_000,
            rules: Rules::default(),
        }
    }
}

impl Options {
    /// The gap between the layers, µm.
    pub(crate) fn gap(&self) -> i32 {
        i32::try_from(self.spacers_high).unwrap_or(1) * self.thickness
    }
}

/// What the run produced.
pub(crate) struct Outcome {
    pub(crate) doc: Option<Document>,
    pub(crate) report: Vec<String>,
    /// Assembly steps, printed when the file is written.
    pub(crate) assembly: Vec<String>,
}

const MARGIN: i32 = 5_000;
const SPACER_PITCH_GAP: i32 = 4_000;

fn positive(c: &Contour) -> Vec<ll_core::flatten::Polyline> {
    let mut p = flatten(c, crate::piece::TOL);
    if area2(&p) < 0 {
        p.reverse();
    }
    vec![p]
}

/// Runs generation, checks, the hidden-spacer check and kerf compensation.
pub(crate) fn run(opts: &Options) -> Result<Outcome, String> {
    let s = &opts.spec;
    let r = s.diameter / 2;
    // Everything is designed centred on (0, 0), then placed on the sheet.
    let (bo, bh) = back(s, 0, 0);
    let (fo, fh) = front(s, 0, 0);
    let disc = spacer(s, 0, 0);
    // Sheet layout: back, front, then the spacer row underneath.
    let count = 4 * opts.spacers_high;
    let row = i32::try_from(count).unwrap_or(4) * (s.spacer + SPACER_PITCH_GAP) - SPACER_PITCH_GAP;
    let width = (MARGIN * 3 + 2 * s.diameter).max(2 * MARGIN + row);
    let height = MARGIN * 3 + s.diameter + s.spacer;
    let back_at = (MARGIN + r, MARGIN + r);
    let front_at = (2 * MARGIN + s.diameter + r, MARGIN + r);
    let row_y = 2 * MARGIN + s.diameter + s.spacer / 2;
    let first_spacer_at = (MARGIN + s.spacer / 2, row_y);

    let parts = [
        ("back layer", check(&bo, &bh, &opts.rules)?, back_at),
        ("front layer", check(&fo, &fh, &opts.rules)?, front_at),
        (
            "spacer",
            check(std::slice::from_ref(&disc), &[], &opts.rules)?,
            first_spacer_at,
        ),
    ];
    // Findings are reported where they are on the sheet.
    let on_sheet = |mut f: Finding, (x, y): (i32, i32)| {
        f.at = Point::new(f.at.x + x, f.at.y + y);
        f
    };
    let mut report = Vec::new();
    let mut findings = Vec::new();
    for (name, c, at) in &parts {
        for f in &c.findings {
            let f = on_sheet(f.clone(), *at);
            report.push(describe(&f, name));
            findings.push(f);
        }
        report.extend(
            c.filled
                .iter()
                .map(|p| describe_filled(Point::new(p.x + at.0, p.y + at.1))),
        );
    }
    // Spacers must sit in the back layer's hidden area.
    let offsets = s.spacer_offsets();
    let placed: Vec<Contour> = offsets.iter().map(|o| spacer(s, o.x, o.y)).collect();
    let features: Vec<_> = placed.iter().map(positive).collect();
    let shows = hidden(
        &features,
        &parts[0].1.material,
        &parts[1].1.material,
        opts.gap(),
        crate::piece::TOL,
    )
    .map_err(|e| e.to_string())?;
    for f in shows {
        let f = on_sheet(f, back_at);
        report.push(describe(&f, "back layer"));
        findings.push(f);
    }
    if let Some(reason) = gate(&findings, opts.rules.accept_notes) {
        report.push(reason);
        return Ok(Outcome {
            doc: None,
            report,
            assembly: Vec::new(),
        });
    }

    let (mut cut, mut release) = (Vec::new(), Vec::new());
    let place = |cs: Vec<Contour>, (x, y): (i32, i32)| -> Vec<Contour> {
        cs.iter().map(|c| c.translated(x, y)).collect()
    };
    let (sc, sr) = emit(&parts[2].1.material, opts.rules.kerf)?;
    for i in 0..count {
        let x =
            MARGIN + s.spacer / 2 + i32::try_from(i).unwrap_or(0) * (s.spacer + SPACER_PITCH_GAP);
        cut.extend(place(sc.clone(), (x, row_y)));
        release.extend(place(sr.clone(), (x, row_y)));
    }
    for (part, at) in [(&parts[0].1, back_at), (&parts[1].1, front_at)] {
        let (c, rl) = emit(&part.material, opts.rules.kerf)?;
        cut.extend(place(c, at));
        release.extend(place(rl, at));
    }
    // Spacer locators: scored on the back layer's top face, at design size.
    let score = place(placed, back_at);

    let doc = Document {
        width_um: width,
        height_um: height,
        paths: vec![
            PathItem {
                op: Op::Score,
                contours: score,
            },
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
    let assembly = vec![
        format!(
            "Sheet: {} × {} mm. Left: back layer (scored circles mark the spacers). Right: front layer.",
            mm(width),
            mm(height)
        ),
        format!(
            "Spacers: {count} discs = 4 stacks of {}, a {} mm gap.",
            opts.spacers_high,
            mm(opts.gap())
        ),
        "1. Glue each stack of spacers onto a scored circle on the back layer (scored face up)."
            .to_owned(),
        "2. Glue the front layer on top with the hang holes lined up at the top.".to_owned(),
        "3. Seal both faces of each layer equally (one-sided sealing cups thin lace).".to_owned(),
    ];
    Ok(Outcome {
        doc: Some(doc),
        report,
        assembly,
    })
}

/// Parses `--name value` options over the defaults.
pub(crate) fn parse(args: &[String]) -> Result<(Options, Option<String>), String> {
    use crate::piece::um;
    let mut o = Options::default();
    let mut out = None;
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--diameter" => o.spec.diameter = um(val, name)?,
            "--spacers-high" => {
                o.spacers_high = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=4).contains(n))
                    .ok_or("--spacers-high needs a number from 1 to 4")?;
            }
            "--thickness" => o.thickness = um(val, name)?,
            "--kerf" => o.rules.kerf = um(val, name)?,
            "--min-width" => o.rules.min_width = um(val, name)?,
            "--min-gap" => o.rules.min_gap = um(val, name)?,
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
    // 140 mm keeps both layers side by side on a 12" (304.8 mm) sheet.
    if !(80_000..=140_000).contains(&o.spec.diameter) {
        return Err("--diameter must be between 80 and 140 mm".to_owned());
    }
    if !(1_000..=12_000).contains(&o.thickness) {
        return Err("--thickness must be between 1 and 12 mm".to_owned());
    }
    if !(0..=1_000).contains(&o.rules.kerf) {
        return Err("--kerf must be between 0 and 1 mm".to_owned());
    }
    Ok((o, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn default_stack_passes_and_lints() {
        let out = run(&Options::default()).unwrap();
        assert!(out.report.is_empty(), "{:?}", out.report);
        let doc = out.doc.unwrap();
        let svg = write(&doc);
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        // 8 spacers + 2 layers released; 4 locators scored.
        assert_eq!(doc.paths[2].contours.len(), 10);
        assert_eq!(doc.paths[0].contours.len(), 4);
    }

    /// The whole pipeline must give the same bytes on every OS; CI asserts this on Windows too.
    #[test]
    fn output_bytes_are_fixed_across_platforms() {
        let svg = write(&run(&Options::default()).unwrap().doc.unwrap());
        assert_eq!(
            blake3::hash(svg.as_bytes()).to_hex().to_string(),
            EXPECTED_STACK
        );
    }

    const EXPECTED_STACK: &str = "1e82ee48c3c3fe4ddb74235237f61319da7edc236b1a2d6a7c0c3910bda67299";

    #[test]
    fn the_largest_stack_fits_a_12_inch_sheet() {
        let (o, _) = parse(&["--diameter".to_owned(), "140".to_owned()]).unwrap();
        let doc = run(&o).unwrap().doc.unwrap();
        assert!(doc.width_um <= 304_800 && doc.height_um <= 304_800);
    }

    #[test]
    fn a_deep_gap_shows_the_spacers() {
        // 4 × 6 mm = 24 mm: the 30° erosion (13.9 mm) eats the whole frame band.
        let deep = Options {
            spacers_high: 4,
            thickness: 6_000,
            ..Options::default()
        };
        let out = run(&deep).unwrap();
        assert!(out.doc.is_none());
        let shows = out
            .report
            .iter()
            .filter(|l| l.contains("spacer would show"))
            .count();
        assert_eq!(shows, 4, "{:?}", out.report);
    }

    #[test]
    fn notes_are_placed_on_the_sheet() {
        let deep = Options {
            spacers_high: 4,
            thickness: 6_000,
            ..Options::default()
        };
        let out = run(&deep).unwrap();
        assert!(
            out.report[0].ends_with("near (28.938, 28.938) mm"),
            "{}",
            out.report[0]
        );
    }

    #[test]
    fn spacer_locators_sit_on_the_back_layer() {
        let doc = run(&Options::default()).unwrap().doc.unwrap();
        let back_right = MARGIN + StackSpec::test_120().diameter;
        for c in &doc.paths[0].contours {
            assert!(c.vertices().all(|p| p.x < back_right));
        }
    }

    #[test]
    fn options_parse() {
        let args: Vec<String> = [
            "--diameter",
            "100",
            "--spacers-high",
            "3",
            "--thickness",
            "3.2",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let (o, out) = parse(&args).unwrap();
        assert_eq!(
            (o.spec.diameter, o.spacers_high, o.gap(), out),
            (100_000, 3, 9_600, None)
        );
        assert!(parse(&["--diameter".to_owned(), "150".to_owned()]).is_err());
        assert!(parse(&["--spacers-high".to_owned(), "5".to_owned()]).is_err());
    }
}
