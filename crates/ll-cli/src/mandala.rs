//! `ll-cli mandala`: a layered spaced mandala (M2a acceptance piece: 7
//! layers at 260 mm). The recipe sets each layer's bands; the engine
//! evaluates and checks every layer; export nests the layers and spacers onto
//! stock-sized sheets, front layer first, one file per sheet.

use crate::piece::{Rules, describe, describe_filled, um};
use ll_engine::export::{NestBlocked, PartKind, export_sheets};
use ll_engine::key::Lod;
use ll_engine::pipeline::Evaluator;
use ll_export::svg::write::{Document, mm};
use ll_gen::recipe::mandala_piece;
use ll_model::issue::{IssueCode, IssueId, Severity};
use ll_model::project::{LayerRole, Piece};
use std::collections::BTreeSet;

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) layers: u32,
    pub(crate) diameter: i32,
    pub(crate) spacers_high: u32,
    pub(crate) thickness: i32,
    /// Stock sheet size (default 12″ × 12″).
    pub(crate) stock: (i32, i32),
    pub(crate) rules: Rules,
    /// `lace` (web laces) or `vortex` (rotating polygon frames).
    pub(crate) vortex: bool,
    /// `aligned`: webs with shared straight spokes, made for gluing.
    pub(crate) aligned: bool,
    /// Glued flat (with registration pins) instead of spaced.
    pub(crate) glued: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            layers: 7,
            diameter: 260_000,
            spacers_high: 2,
            thickness: 3_000,
            stock: (304_800, 304_800),
            rules: Rules::default(),
            vortex: false,
            aligned: false,
            glued: false,
        }
    }
}

/// A sheet to write.
pub(crate) struct SheetFile {
    pub(crate) name: String,
    pub(crate) doc: Document,
    pub(crate) contents: String,
}

/// What the run produced.
pub(crate) struct Outcome {
    pub(crate) sheets: Vec<SheetFile>,
    pub(crate) report: Vec<String>,
    pub(crate) assembly: Vec<String>,
    /// The printable assembly sheet (HTML), written next to the SVGs.
    pub(crate) assembly_html: String,
}

fn role_word(r: LayerRole) -> &'static str {
    match r {
        LayerRole::Back => "BACK",
        LayerRole::Body => "MID",
        LayerRole::Front => "FRONT",
    }
}

fn layer_label(i: usize, n: usize, role: LayerRole) -> String {
    format!("L{}of{n}-{}", i + 1, role_word(role))
}

/// The mandala as a piece.
pub(crate) fn piece(o: &Options) -> Piece {
    let gap = i32::try_from(o.spacers_high).unwrap_or(2) * o.thickness;
    let mut p = if o.aligned {
        ll_gen::recipe::aligned_piece(o.layers, o.diameter, gap)
    } else if o.vortex {
        ll_gen::recipe::vortex_piece(o.layers, o.diameter, gap, 2_500)
    } else {
        mandala_piece(o.layers, o.diameter, gap, 2_500)
    };
    if o.glued {
        p.assembly = ll_model::project::Assembly::Glued;
    }
    p
}

/// "spaced 6 mm" or "glued".
fn assembly_words(o: &Options) -> String {
    if o.glued {
        "glued".to_owned()
    } else {
        format!(
            "spaced {} mm",
            mm(i32::try_from(o.spacers_high).unwrap_or(2) * o.thickness)
        )
    }
}

/// Evaluates, reports, gates and nests the mandala.
pub(crate) fn run(o: &Options) -> Result<Outcome, String> {
    let p = piece(o);
    let profiles = o.rules.profiles(o.thickness)?;
    let eval = Evaluator::new(1 << 30)
        .evaluate(&p, &profiles, Lod::Full)
        .map_err(|e| e.to_string())?;
    let n = p.layers.len();
    let mut report = Vec::new();
    for (i, layer) in eval.layers.iter().enumerate() {
        let name = format!("layer {} of {n}", i + 1);
        for failure in &layer.geom.layer().failures {
            report.push(format!("error: {name}: {failure}"));
        }
        for issue in eval.issues.iter().filter(|x| x.index == i) {
            if issue.finding.code != IssueCode::FeatureFailed {
                report.push(format!(
                    "{} (from the layer's centre)",
                    describe(&issue.finding, &name)
                ));
            }
        }
        let solid = layer.geom.layer().filled.len();
        if solid > 0 {
            report.push(format!(
                "info: {name}: {solid} cell(s) too small to cut stay solid, e.g. {}",
                describe_filled(layer.geom.layer().filled[0]).trim_start_matches("info: ")
            ));
        }
    }
    let acks: BTreeSet<IssueId> = if o.rules.accept_notes {
        eval.issues
            .iter()
            .filter(|i| i.finding.code.severity() == Severity::Advisory)
            .map(|i| i.id)
            .collect()
    } else {
        BTreeSet::new()
    };
    let sheets = match export_sheets(&p, &eval, &acks, o.stock).map_err(|e| e.to_string())? {
        Ok(s) => s,
        Err(NestBlocked::Gate(why)) => {
            report.extend(why.iter().map(ToString::to_string));
            return Ok(Outcome {
                sheets: Vec::new(),
                report,
                assembly: Vec::new(),
                assembly_html: String::new(),
            });
        }
        Err(NestBlocked::TooBig(why)) => {
            report.push(format!("Not written: {why}."));
            return Ok(Outcome {
                sheets: Vec::new(),
                report,
                assembly: Vec::new(),
                assembly_html: String::new(),
            });
        }
    };
    let roles: Vec<LayerRole> = p.layers.iter().map(|l| l.role).collect();
    let files: Vec<SheetFile> = sheets
        .into_iter()
        .enumerate()
        .map(|(k, s)| {
            let layers: Vec<String> = s
                .parts
                .iter()
                .filter_map(|part| match part {
                    PartKind::Layer(i) => Some(layer_label(*i, n, roles[*i])),
                    PartKind::Spacer => None,
                })
                .collect();
            let spacers = s.parts.iter().filter(|x| **x == PartKind::Spacer).count();
            let what = if layers.is_empty() {
                "spacers".to_owned()
            } else {
                layers.join("+")
            };
            let mut contents = layers.join(", ");
            if spacers > 0 {
                if !contents.is_empty() {
                    contents.push_str(", ");
                }
                contents.push_str(&format!("{spacers} spacers"));
            }
            SheetFile {
                name: format!("{:02}_mandala_{what}.svg", k + 1),
                doc: s.doc,
                contents,
            }
        })
        .collect();
    let gaps = n - 1;
    let cut = format!(
        "Cut the sheets in file order (front layer first): {} sheet(s) of {} × {} mm.",
        files.len(),
        mm(o.stock.0),
        mm(o.stock.1)
    );
    let assembly = if o.glued {
        vec![
            cut,
            format!(
                "Pins: 2 lengths of 3 mm dowel or brass rod, {} mm long (through every layer behind the front, less 1 mm).",
                mm((i32::try_from(n).unwrap_or(2) - 1) * o.thickness - 1_000)
            ),
            "Glue: small dots only on each layer's engraved glue zone (the glue map below), never near an opening; clamp with a flat board and weight.".to_owned(),
            "1. Each layer except the front has its number scored at the bottom of its rim (1 = back) and two pin holes. Push the pins into layer 1 from behind.".to_owned(),
            format!(
                "2. Glue {} on in order over the pins (thin glue, kept clear of the openings); the pins only fit one way round.",
                if n > 3 { format!("layers 2 to {}", n - 1) } else { "layer 2".to_owned() }
            ),
            format!("3. Glue the front (layer {n}) on last, lined up by eye with the hang holes at the top, and clamp flat until dry."),
            "4. Seal both faces of the stack before hanging.".to_owned(),
        ]
    } else {
        vec![
        cut,
        format!(
            "Spacers: {} discs = {} stacks of {} per gap × {gaps} gaps ({} mm each).",
            4 * o.spacers_high as usize * gaps,
            4,
            o.spacers_high,
            mm(i32::try_from(o.spacers_high).unwrap_or(2) * o.thickness)
        ),
        "1. Each layer except the front has its number scored at the bottom of its rim (1 = back). Start with layer 1 face up and glue a stack of spacers on each scored circle."
            .to_owned(),
        format!(
            "2. Add layers 2 to {n} in order, hang holes lined up at the top; glue spacers on each layer's scored circles before the next."
        ),
        "3. Seal both faces of each layer equally before assembly.".to_owned(),
    ]
    };
    let material = o.rules.material()?;
    let html = ll_export::assembly::html(&ll_export::assembly::Sheet {
        title: format!(
            "{} {}",
            if o.glued { "Glued" } else { "Spaced" },
            if o.vortex {
                "vortex"
            } else if o.aligned {
                "aligned mandala"
            } else {
                "mandala"
            }
        ),
        summary: format!("{} mm, {n} layers, {}", mm(o.diameter), assembly_words(o)),
        material: material.name.clone(),
        calibrated: matches!(
            material.calibration,
            ll_model::profiles::Calibration::Tested(_)
        ),
        sensitiser: material.sensitiser,
        files: files
            .iter()
            .map(|f| ll_export::assembly::CutFile {
                name: f.name.clone(),
                contents: f.contents.clone(),
            })
            .collect(),
        layers: p
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| ll_export::assembly::StackLayer {
                number: u32::try_from(i + 1).unwrap_or(0),
                role: match l.role {
                    LayerRole::Back => "Back",
                    LayerRole::Body => "Middle",
                    LayerRole::Front => "Front",
                }
                .to_owned(),
                pattern: l
                    .bands
                    .iter()
                    .map(|b| b.family.clone())
                    .collect::<Vec<_>>()
                    .join(", "),
            })
            .collect(),
        steps: assembly.clone(),
        glue_maps: ll_engine::export::glue_maps(&p, &eval),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: ll_engine::fingerprint::fingerprint_hex8(),
    });
    Ok(Outcome {
        sheets: files,
        report,
        assembly,
        assembly_html: html,
    })
}

/// Parses options over the defaults; returns (options, output folder).
pub(crate) fn parse(args: &[String]) -> Result<(Options, String), String> {
    let mut o = Options::default();
    let mut dir = ".".to_owned();
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--layers" => {
                o.layers = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (2..=9).contains(n))
                    .ok_or("--layers needs a number from 2 to 9")?;
            }
            "--diameter" => o.diameter = um(val, name)?,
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
            "--style" => match val.map(String::as_str) {
                Some("lace") => (o.vortex, o.aligned) = (false, false),
                Some("vortex") => (o.vortex, o.aligned) = (true, false),
                Some("aligned") => (o.vortex, o.aligned) = (false, true),
                _ => return Err("--style must be lace, vortex or aligned".to_owned()),
            },
            "--assembly" => match val.map(String::as_str) {
                Some("spaced") => o.glued = false,
                Some("glued") => o.glued = true,
                _ => return Err("--assembly must be spaced or glued".to_owned()),
            },
            "--out-dir" => dir = val.ok_or("--out-dir needs a folder")?.clone(),
            "--accept-notes" => {
                o.rules.accept_notes = true;
                i += 1;
                continue;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if !(120_000..=290_000).contains(&o.diameter) {
        return Err("--diameter must be between 120 and 290 mm".to_owned());
    }
    Ok((o, dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn a_five_layer_vortex_cuts_clean() {
        let o = Options {
            layers: 5,
            diameter: 200_000,
            vortex: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert_eq!(out.sheets.len(), 5);
        assert!(out.assembly_html.contains("vortex"));
    }

    #[test]
    fn a_glued_mandala_has_pins_and_no_spacers() {
        let mut o = Options {
            layers: 4,
            diameter: 180_000,
            glued: true,
            ..Options::default()
        };
        // The mandala layers are designed for spacing: glued, the glue
        // checks flag the lace that sits over the windows behind it.
        o.rules.accept_notes = true;
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .all(|l| l.starts_with("info") || l.contains("35 mm from any glue")),
            "{:?}",
            out.report
        );
        assert!(
            out.assembly_html
                .contains("Layer 3: glue here, then layer 4")
        );
        assert!(out.sheets.iter().all(|s| !s.contents.contains("spacers")));
        assert!(out.assembly.iter().any(|l| l.contains("Pins: 2 lengths")));
        assert!(out.assembly_html.contains("Glued mandala"));
        let spaced = run(&Options { glued: false, ..o }).unwrap();
        assert!(spaced.sheets.iter().any(|s| s.contents.contains("spacers")));
    }

    #[test]
    fn an_aligned_glued_mandala_needs_no_glue_notes() {
        let o = Options {
            layers: 5,
            diameter: 200_000,
            aligned: true,
            glued: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert_eq!(out.sheets.len(), 5);
        assert!(out.assembly_html.contains("Glued aligned mandala"));
    }

    #[test]
    fn a_three_layer_160mm_mandala_cuts_clean() {
        let o = Options {
            layers: 3,
            diameter: 160_000,
            stock: (304_800, 304_800),
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert!(!out.sheets.is_empty());
        assert!(
            out.sheets[0].name.contains("FRONT"),
            "{}",
            out.sheets[0].name
        );
        for s in &out.sheets {
            assert!(lint(&write(&s.doc)).is_empty(), "{}", s.name);
        }
    }
}
