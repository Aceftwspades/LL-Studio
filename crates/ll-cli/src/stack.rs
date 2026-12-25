//! `ll-cli stack`: the M1 two-layer spaced test stack (PLAN §6.4, §13).
//!
//! One sheet: the back lace layer (left), the front frame layer (right) and a
//! row of spacer discs. Every part goes through the piece pipeline; then the
//! spacers are checked against the back layer's hidden area (the front frame
//! eroded for a 30° view across the gap). The back layer gets scored circles
//! where the spacers go.

use crate::ornament::lace_band;
use crate::piece::{Rules, make};
use ll_export::svg::write::{Document, mm};
use ll_gen::stack::StackSpec;
use ll_model::ids::{BandId, LayerId};
use ll_model::project::{
    Assembly, Band, Form, Layer, LayerRole, MakeOptions, Outline, ParamKey, ParamValue, Piece,
};
use ll_model::units::Um;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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

fn um(v: i32) -> Result<Um, String> {
    Um::new_checked(i64::from(v)).map_err(|e| e.to_string())
}

/// The stack as a two-layer spaced piece: a lace back and a frame front.
pub(crate) fn piece(opts: &Options) -> Result<Piece, String> {
    let s = &opts.spec;
    let frame = Arc::new(Band {
        id: BandId::new(4),
        family: "frame".to_owned(),
        params: [
            ("band", ParamValue::Len(um(s.band)?)),
            ("hang_hole", ParamValue::Len(um(s.hang_hole)?)),
            ("petals", ParamValue::Int(i64::from(s.petals))),
        ]
        .into_iter()
        .map(|(k, v)| (ParamKey(k.to_owned()), v))
        .collect::<BTreeMap<_, _>>(),
        seed: 0,
    });
    Ok(Piece {
        form: Form::ShadowBox,
        assembly: Assembly::Spaced {
            gap: um(opts.gap())?,
        },
        gaps: Vec::new(),
        outline: Outline::Circle {
            diameter: um(s.diameter)?,
        },
        layers: vec![
            Arc::new(Layer {
                id: LayerId::new(1),
                role: LayerRole::Back,
                name: None,
                bands: vec![lace_band(3, &s.back_lace())?],
            }),
            Arc::new(Layer {
                id: LayerId::new(2),
                role: LayerRole::Front,
                name: None,
                bands: vec![frame],
            }),
        ],
        make: MakeOptions::default(),
        locks: BTreeSet::new(),
        next_id: 5,
    })
}

/// Runs the stack through the engine: both layers, the hidden-spacer check,
/// the gate, kerf and the sheet layout.
pub(crate) fn run(opts: &Options) -> Result<Outcome, String> {
    let names = |i: usize| if i == 0 { "back layer" } else { "front layer" };
    let made = make(&piece(opts)?, &opts.rules, opts.thickness, names)?;
    let l = &made.layout;
    let assembly = if made.doc.is_some() {
        vec![
            format!(
                "Sheet: {} × {} mm. Left: back layer (scored circles mark the spacers). Right: front layer.",
                mm(l.width),
                mm(l.height)
            ),
            format!(
                "Spacers: {} discs = 4 stacks of {}, a {} mm gap.",
                l.spacer_at.len(),
                l.spacers_per_gap,
                mm(opts.gap())
            ),
            "1. Glue each stack of spacers onto a scored circle on the back layer (scored face up).".to_owned(),
            "2. Glue the front layer on top with the hang holes lined up at the top.".to_owned(),
            "3. Seal both faces of each layer equally (one-sided sealing cups thin lace).".to_owned(),
        ]
    } else {
        Vec::new()
    };
    let mut report = made.report;
    report.extend(ll_export::adapter::notes(opts.rules.software));
    Ok(Outcome {
        doc: made.doc.map(|d| crate::piece::adapt(&opts.rules, &d)),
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
            "--kerf" => o.rules.kerf = Some(um(val, name)?),
            "--min-width" => o.rules.min_width = Some(um(val, name)?),
            "--min-gap" => o.rules.min_gap = Some(um(val, name)?),
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--grain" => crate::piece::grain(&mut o.rules, val)?,
            "--software" => crate::piece::software(&mut o.rules, val)?,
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
    if o.rules.kerf.is_some_and(|k| !(0..=1_000).contains(&k)) {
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
        // 4 spacer locators + the "1" label (2 strokes) on the back layer.
        assert_eq!(doc.paths[0].contours.len(), 6);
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

    const EXPECTED_STACK: &str = "c1c739732f54f6603d4ab9b79bd41c785160445a498c76400f1eec1e8bf88647";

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
            .filter(|l| l.contains("spacer or label would show"))
            .count();
        assert_eq!(shows, 5, "4 spacers and the label: {:?}", out.report);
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
        let back_right = ll_engine::export::MARGIN + StackSpec::test_120().diameter;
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
