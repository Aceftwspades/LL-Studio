//! `ll-cli ornament`: the first end-to-end piece. It generates a lace
//! ornament, composes it with the hole rule, checks it (one sheet, minimum
//! width, minimum gap), compensates kerf, and writes a contract-checked SVG.
//!
//! Errors block the file; notes to check block it unless `--accept-notes`
//! (the command-line "Cut as is"), mirroring the export gate (ARCHITECTURE §4).

use crate::piece::Rules;
use ll_export::svg::write::Document;
use ll_gen::lace::{LaceSpec, Motif};
use ll_model::ids::{BandId, LayerId};
use ll_model::project::{
    Assembly, Band, Form, Layer, LayerRole, MakeOptions, Outline, ParamKey, ParamValue, Piece,
};
use ll_model::units::Um;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) spec: LaceSpec,
    pub(crate) rules: Rules,
    /// Stock thickness, µm.
    pub(crate) thickness: i32,
    /// `--pattern web`: the web band's parameters (None = lace petals).
    pub(crate) web: Option<WebParams>,
    /// `--pattern flower`: rings of circles (None = not a flower).
    pub(crate) flower: Option<FlowerParams>,
    /// `--pattern rosette`: band motifs, innermost first (None = not a rosette).
    pub(crate) rosette: Option<String>,
    /// `--pattern islamic`: the tiling (None = not Islamic).
    pub(crate) islamic: Option<String>,
    /// `--pattern voronoi`: the seed (None = not Voronoi).
    pub(crate) voronoi: Option<u64>,
    /// `--pattern penrose`.
    pub(crate) penrose: bool,
    /// `--pattern sunflower`: Voronoi cells on a sunflower's spiral.
    pub(crate) sunflower: bool,
    /// `--pattern apollonian`: the first ring's circle count (None = not a
    /// packing).
    pub(crate) apollonian: Option<u32>,
    /// `--pattern kumiko`: the pattern name (None = not kumiko).
    pub(crate) kumiko: Option<String>,
    /// `--pattern doyle`: the spiral's arm counts (None = not Doyle).
    pub(crate) doyle: Option<(u32, u32)>,
    /// `--pattern dotfield`: the field's seed (None = not a dot field).
    pub(crate) dotfield: Option<u64>,
    /// `--pattern hilbert|gosper`: a scored space-filling curve.
    pub(crate) curve: Option<String>,
    /// `--pattern julia`: an escape-time web (None = not Julia).
    pub(crate) julia: Option<JuliaParams>,
    /// `--pattern chladni`: the plate's modes (n, m, ±) (None = not
    /// Chladni).
    pub(crate) chladni: Option<(u32, u32, i32)>,
    /// `--pattern interference`: the point sources (None = not
    /// interference).
    pub(crate) interference: Option<u32>,
    /// `--level`: the interference crests' level, thousandths.
    pub(crate) level: Option<i32>,
    /// `--pattern shape`: (expression, grown by µm) (None = not a shape;
    /// no expression = the default).
    pub(crate) shape: Option<(Option<String>, i32)>,
    /// `--folk`: a folk paper-cut preset's name (a shape pattern).
    pub(crate) folk: Option<String>,
    /// `--pattern flow`: scales following the outline, (pitch µm,
    /// stretch thousandths) when given.
    pub(crate) flow: Option<(Option<i32>, Option<u32>)>,
    /// `--pattern truchet`: (seed, two-colour) (None = not Truchet).
    pub(crate) truchet: Option<(u64, bool)>,
    /// `--bridges corners`: Truchet corner bridges instead of the grid.
    pub(crate) corner_bridges: bool,
    /// `--copies N`: nest N on stock-sized sheets (1 = one ornament).
    pub(crate) copies: usize,
    /// `--names FILE`: one copy per name, each engraved along its rim.
    pub(crate) names: Vec<String>,
    /// Sheet size for a set, µm.
    pub(crate) stock: (i32, i32),
    /// Its outline, unless it's round: a rectangle, or a shape
    /// (`--outline-svg`), the pattern filling it to its frame.
    pub(crate) outline: Option<Outline>,
}

/// The flower options the CLI exposes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlowerParams {
    pub(crate) generations: u32,
    /// `petals` or `all`.
    pub(crate) fill: String,
}

impl Default for FlowerParams {
    fn default() -> Self {
        Self {
            generations: 1,
            fill: "petals".to_owned(),
        }
    }
}

/// The Julia web's options the CLI exposes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JuliaParams {
    /// A preset's name or "x,y".
    pub(crate) c: String,
    /// External rays.
    pub(crate) spokes: u32,
    /// Equipotential rings.
    pub(crate) rings: u32,
}

impl Default for JuliaParams {
    fn default() -> Self {
        Self {
            c: "rabbit".to_owned(),
            spokes: 24,
            rings: 4,
        }
    }
}

/// A `--chladni` value: N,M or N,M,+ or N,M,- (the modes add or
/// subtract; - by default).
pub(crate) fn parse_chladni(v: Option<&str>) -> Result<(u32, u32, i32), String> {
    let usage = "--chladni needs N,M or N,M,+ (two different mode numbers from 1 to 16), e.g. 2,5";
    let v = v.ok_or(usage)?;
    let parts: Vec<&str> = v.split(',').map(str::trim).collect();
    let num = |s: &str| s.parse::<u32>().ok().filter(|k| (1..=16).contains(k));
    let (n, m) = match parts.as_slice() {
        [a, b] | [a, b, _] => (num(a).ok_or(usage)?, num(b).ok_or(usage)?),
        _ => return Err(usage.to_owned()),
    };
    let sign = match parts.get(2).copied() {
        None | Some("-") => -1,
        Some("+") => 1,
        Some(_) => return Err(usage.to_owned()),
    };
    if n == m {
        return Err("--chladni: the two mode numbers must differ".to_owned());
    }
    Ok((n, m, sign))
}

/// Checks a `--julia` value: a preset or x,y whose Julia set is connected.
pub(crate) fn check_julia(v: &str) -> Result<(), String> {
    let c = ll_gen::julia::parse_c(v).ok_or_else(|| {
        format!(
            "--julia needs x,y (each within ±2) or a preset: {}",
            ll_gen::julia::PRESETS.map(|p| p.0).join(", ")
        )
    })?;
    if ll_gen::julia::connected(c) {
        Ok(())
    } else {
        Err(format!(
            "c = {v} is outside the Mandelbrot set: its Julia set is dust, which would cut \
             into pieces; pick c inside it, or a preset"
        ))
    }
}

/// The web options the CLI exposes; everything else takes the family's
/// diameter-scaled defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WebParams {
    pub(crate) spokes: u32,
    pub(crate) rings: u32,
    /// Twist, millidegrees.
    pub(crate) twist: i32,
    /// Wall between cells, µm.
    pub(crate) wall: i32,
}

impl Default for WebParams {
    fn default() -> Self {
        let d = ll_gen::web::WebSpec::ornament_70();
        Self {
            spokes: d.spokes,
            rings: d.rings,
            twist: d.twist_mdeg,
            wall: d.wall,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            spec: LaceSpec::ornament_70(),
            rules: Rules::default(),
            thickness: 3_000,
            web: None,
            flower: None,
            rosette: None,
            islamic: None,
            voronoi: None,
            truchet: None,
            julia: None,
            chladni: None,
            interference: None,
            level: None,
            shape: None,
            folk: None,
            flow: None,
            penrose: false,
            sunflower: false,
            apollonian: None,
            kumiko: None,
            doyle: None,
            dotfield: None,
            curve: None,
            corner_bridges: false,
            copies: 1,
            names: Vec::new(),
            stock: (304_800, 304_800),
            outline: None,
        }
    }
}

fn web_band(id: u32, w: &WebParams) -> Result<Arc<Band>, String> {
    let params = [
        ("spokes", ParamValue::Int(i64::from(w.spokes))),
        ("rings", ParamValue::Int(i64::from(w.rings))),
        ("twist", ParamValue::Int(i64::from(w.twist))),
        ("wall", len(w.wall)?),
    ];
    Ok(Arc::new(Band {
        id: BandId::new(id),
        family: "web".to_owned(),
        params: params
            .into_iter()
            .map(|(k, v)| (ParamKey(k.to_owned()), v))
            .collect(),
        seed: 0,
    }))
}

/// What the run produced.
pub(crate) struct Outcome {
    /// The document, if the gate let it through.
    pub(crate) doc: Option<Document>,
    /// Plain-language report lines.
    pub(crate) report: Vec<String>,
    /// A set's sheets (`--copies` > 1), in cut order.
    pub(crate) sheets: Vec<Document>,
}

fn len(v: i32) -> Result<ParamValue, String> {
    Um::new_checked(i64::from(v))
        .map(ParamValue::Len)
        .map_err(|e| e.to_string())
}

/// A lace band carrying every field of `spec` explicitly.
pub(crate) fn lace_band(id: u32, spec: &LaceSpec) -> Result<Arc<Band>, String> {
    let params = [
        ("motif", ParamValue::Text(spec.motif.name().to_owned())),
        ("petals", ParamValue::Int(i64::from(spec.petals))),
        ("petal_len", len(spec.petal_len)?),
        ("petal_width", len(spec.petal_width)?),
        ("ring_radius", len(spec.ring_radius)?),
        ("centre_hole", len(spec.centre_hole)?),
        ("hang_hole", len(spec.hang_hole)?),
        ("rim", len(spec.rim)?),
    ];
    Ok(Arc::new(Band {
        id: BandId::new(id),
        family: "lace".to_owned(),
        params: params
            .into_iter()
            .map(|(k, v)| (ParamKey(k.to_owned()), v))
            .collect(),
        seed: 0,
    }))
}

/// The ornament as a one-layer piece.
pub(crate) fn piece(spec: &LaceSpec) -> Result<Piece, String> {
    Ok(Piece {
        form: Form::Ornament,
        assembly: Assembly::Glued,
        gaps: Vec::new(),
        outline: Outline::Circle {
            diameter: Um::new_checked(i64::from(spec.diameter)).map_err(|e| e.to_string())?,
        },
        layers: vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![lace_band(2, spec)?],
        })],
        make: MakeOptions::default(),
        locks: BTreeSet::new(),
        next_id: 3,
    })
}

/// Runs the ornament through the engine: generate, check, gate, kerf, write.
pub(crate) fn run(opts: &Options) -> Result<Outcome, String> {
    let mut p = piece(&opts.spec)?;
    let field_band = |family: &str, params: Vec<(&str, ParamValue)>| {
        Arc::new(Band {
            id: BandId::new(2),
            family: family.to_owned(),
            params: params
                .into_iter()
                .map(|(k, v)| (ParamKey(k.to_owned()), v))
                .collect(),
            seed: 0,
        })
    };
    if let Some((pitch, stretch)) = opts.flow {
        let mut params = Vec::new();
        if let Some(v) = pitch {
            params.push(("pitch", len(v)?));
        }
        if let Some(v) = stretch {
            params.push(("stretch", ParamValue::Int(i64::from(v))));
        }
        let band = field_band("flow", params);
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some((expr, grow)) = &opts.shape {
        let mut params = vec![("level", len(*grow)?)];
        if let Some(e) = expr {
            params.push(("shape", ParamValue::Text(e.clone())));
        }
        if let Some(f) = &opts.folk {
            params.push(("folk", ParamValue::Text(f.clone())));
        }
        let band = field_band("shape", params);
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some((n, m, sign)) = opts.chladni {
        let band = field_band(
            "chladni",
            vec![
                ("n", ParamValue::Int(i64::from(n))),
                ("m", ParamValue::Int(i64::from(m))),
                ("sign", ParamValue::Int(i64::from(sign))),
            ],
        );
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(k) = opts.interference {
        let mut params = vec![("sources", ParamValue::Int(i64::from(k)))];
        if let Some(l) = opts.level {
            params.push(("level", ParamValue::Int(i64::from(l))));
        }
        let band = field_band("interference", params);
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(j) = &opts.julia {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "julia".to_owned(),
            params: [
                (ParamKey("c".to_owned()), ParamValue::Text(j.c.clone())),
                (
                    ParamKey("spokes".to_owned()),
                    ParamValue::Int(i64::from(j.spokes)),
                ),
                (
                    ParamKey("rings".to_owned()),
                    ParamValue::Int(i64::from(j.rings)),
                ),
            ]
            .into_iter()
            .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some((seed, two)) = opts.truchet {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "truchet".to_owned(),
            params: [
                (
                    ParamKey("fill".to_owned()),
                    ParamValue::Text(if two { "two-colour" } else { "all" }.to_owned()),
                ),
                (
                    ParamKey("bridges".to_owned()),
                    ParamValue::Text(
                        if opts.corner_bridges {
                            "corners"
                        } else {
                            "grid"
                        }
                        .to_owned(),
                    ),
                ),
            ]
            .into_iter()
            .collect(),
            seed,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if opts.penrose {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "penrose".to_owned(),
            params: std::collections::BTreeMap::new(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(kind) = &opts.curve {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "curve".to_owned(),
            params: [(ParamKey("kind".to_owned()), ParamValue::Text(kind.clone()))]
                .into_iter()
                .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(seed) = opts.dotfield {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "dotfield".to_owned(),
            params: std::collections::BTreeMap::new(),
            seed,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some((pa, qa)) = opts.doyle {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "doyle".to_owned(),
            params: [
                (ParamKey("p".to_owned()), ParamValue::Int(i64::from(pa))),
                (ParamKey("q".to_owned()), ParamValue::Int(i64::from(qa))),
            ]
            .into_iter()
            .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(pattern) = &opts.kumiko {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "kumiko".to_owned(),
            params: [(
                ParamKey("pattern".to_owned()),
                ParamValue::Text(pattern.clone()),
            )]
            .into_iter()
            .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(circles) = opts.apollonian {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "apollonian".to_owned(),
            params: [(
                ParamKey("circles".to_owned()),
                ParamValue::Int(i64::from(circles)),
            )]
            .into_iter()
            .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if opts.sunflower {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "sunflower".to_owned(),
            params: std::collections::BTreeMap::new(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(seed) = opts.voronoi {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "voronoi".to_owned(),
            params: std::collections::BTreeMap::new(),
            seed,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(tiling) = &opts.islamic {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "islamic".to_owned(),
            params: [("tiling", ParamValue::Text(tiling.clone()))]
                .into_iter()
                .map(|(k, v)| (ParamKey(k.to_owned()), v))
                .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(motifs) = &opts.rosette {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "rosette".to_owned(),
            params: [("motifs", ParamValue::Text(motifs.clone()))]
                .into_iter()
                .map(|(k, v)| (ParamKey(k.to_owned()), v))
                .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(f) = &opts.flower {
        let band = Arc::new(Band {
            id: BandId::new(2),
            family: "flower".to_owned(),
            params: [
                ("generations", ParamValue::Int(i64::from(f.generations))),
                ("fill", ParamValue::Text(f.fill.clone())),
            ]
            .into_iter()
            .map(|(k, v)| (ParamKey(k.to_owned()), v))
            .collect(),
            seed: 0,
        });
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![band],
        })];
    } else if let Some(w) = &opts.web {
        p.layers = vec![Arc::new(Layer {
            id: LayerId::new(1),
            role: LayerRole::Front,
            name: None,
            bands: vec![web_band(2, w)?],
        })];
    }
    if let Some(outline) = &opts.outline {
        p.outline = outline.clone();
        ll_gen::recipe::without_hang_holes(&mut p);
    }
    let set = (opts.copies > 1).then_some((opts.copies, opts.stock));
    let notes = if set.is_some() {
        crate::piece::machine_check(&opts.rules, opts.stock)?
    } else {
        Vec::new()
    };
    let mut report = notes;
    if let Some(p) = opts.folk.as_deref().and_then(ll_gen::folk::preset) {
        report.push(format!("Folk paper-cut `{}`: {}.", p.name, p.credit));
    }
    let mut made = crate::piece::make_set(&p, &opts.rules, opts.thickness, |_| "", set)?;
    if !opts.names.is_empty() {
        engrave_names(&p, opts, &mut made)?;
        report.push(format!(
            "{} named ornaments, each name engraved along the bottom of its rim (in the CSV's order, left to right, top to bottom).",
            opts.names.len()
        ));
    }
    report.extend(made.report);
    report.extend(ll_export::adapter::notes(opts.rules.software));
    Ok(Outcome {
        doc: made.doc.map(|d| crate::piece::adapt(&opts.rules, &d)),
        report,
        sheets: made
            .sheets
            .into_iter()
            .map(|d| crate::piece::adapt(&opts.rules, &d))
            .collect(),
    })
}

/// Engraves each copy's name (in nesting order) via the engine.
fn engrave_names(
    p: &ll_model::project::Piece,
    opts: &Options,
    made: &mut crate::piece::Made,
) -> Result<(), String> {
    if opts.copies > 1 {
        ll_engine::names::engrave(p, opts.stock, &opts.names, opts.spec.rim, &mut made.sheets)
    } else {
        let d = made.doc.as_mut().ok_or("no ornament to name")?;
        ll_engine::names::engrave_one(p, &opts.names[0], opts.spec.rim, d)
    }
}

/// Parses `--name value` options over the defaults.
pub(crate) fn parse(args: &[String]) -> Result<(Options, Option<String>), String> {
    let mut o = Options::default();
    let mut out = None;
    let (mut svg, mut size, mut frame) = (None::<String>, 100_000, 6_000);
    let mut shaped: Option<crate::piece::Shaped> = None;
    // `--outline rect`: (width, height, corner), filled to its frame.
    let mut rect: Option<(i32, i32, i32)> = None;
    let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or_default();
    let shape = |(points, w, h): (Vec<(i32, i32)>, i32, i32), frame: i32| Outline::Silhouette {
        w: um(w),
        h: um(h),
        frame: um(frame),
        points: Arc::new(points),
        regions: Arc::default(),
    };
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--diameter" => o.spec.diameter = crate::piece::um(val, name)?,
            "--outline-svg" => {
                let f = val.ok_or("--outline-svg needs an SVG file")?;
                svg =
                    Some(crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?);
            }
            "--size" => size = crate::piece::um(val, name)?,
            "--frame" => frame = crate::piece::um(val, name)?,
            "--outline" => match val.map(String::as_str) {
                Some("round") => (shaped, rect) = (None, None),
                Some("rect") => {
                    shaped = None;
                    rect = Some(rect.unwrap_or((size, size, 6_000)));
                }
                Some(s @ ("superellipse" | "superformula" | "koch")) => {
                    let mut sh = crate::piece::Shaped::new(s == "superellipse");
                    if let Some(old) = shaped {
                        (sh.exponent, sh.sf, sh.koch) = (old.exponent, old.sf, old.koch);
                    }
                    if s == "koch" {
                        sh.koch = Some(sh.koch.unwrap_or(3));
                    } else {
                        sh.koch = None;
                    }
                    shaped = Some(sh);
                }
                _ => {
                    return Err(
                        "--outline must be round, rect, superellipse, superformula or koch"
                            .to_owned(),
                    );
                }
            },
            "--width" | "--height" | "--corner" => {
                let v = crate::piece::um(val, name)?;
                let r = rect.get_or_insert((size, size, 6_000));
                match name {
                    "--width" => r.0 = v,
                    "--height" => r.1 = v,
                    _ => r.2 = v,
                }
            }
            "--exponent" | "--m" | "--n1" | "--n2" | "--n3" | "--depth" => {
                let sh =
                    shaped.get_or_insert_with(|| crate::piece::Shaped::new(name == "--exponent"));
                sh.option(name, val)?;
            }
            "--petals" => {
                o.spec.petals = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (3..=72).contains(n))
                    .ok_or("--petals needs a number from 3 to 72")?;
            }
            "--kerf" => o.rules.kerf = Some(crate::piece::um(val, name)?),
            "--min-width" => o.rules.min_width = Some(crate::piece::um(val, name)?),
            "--min-gap" => o.rules.min_gap = Some(crate::piece::um(val, name)?),
            "--motif" => {
                let v = val.ok_or("--motif needs lens or drop")?;
                o.spec.motif = Motif::ALL
                    .into_iter()
                    .find(|m| m.name() == v)
                    .ok_or("--motif must be lens or drop")?;
            }
            "--pattern" => match val.map(String::as_str) {
                Some("lace") => (o.web, o.flower, o.rosette) = (None, None, None),
                Some("web") => {
                    (o.web, o.flower, o.rosette) = (Some(o.web.unwrap_or_default()), None, None);
                }
                Some("flower") => {
                    o.flower = Some(o.flower.take().unwrap_or_default());
                    o.rosette = None;
                }
                Some("rosette") => {
                    o.rosette = Some(
                        o.rosette
                            .take()
                            .unwrap_or_else(|| "petals,zigzag,scallop".to_owned()),
                    );
                }
                Some("voronoi") => o.voronoi = Some(o.voronoi.unwrap_or(1)),
                Some("truchet") => o.truchet = Some(o.truchet.unwrap_or((1, false))),
                Some("penrose") => o.penrose = true,
                Some("sunflower") => o.sunflower = true,
                Some("apollonian") => o.apollonian = Some(o.apollonian.unwrap_or(3)),
                Some("kumiko") => {
                    o.kumiko = Some(o.kumiko.take().unwrap_or_else(|| "asanoha".to_owned()));
                }
                Some("doyle") => o.doyle = Some(o.doyle.unwrap_or((8, 13))),
                Some("dotfield") => o.dotfield = Some(o.dotfield.unwrap_or(1)),
                Some(k @ ("hilbert" | "gosper")) => o.curve = Some(k.to_owned()),
                Some("julia") => o.julia = Some(o.julia.take().unwrap_or_default()),
                Some("chladni") => o.chladni = Some(o.chladni.unwrap_or((2, 5, -1))),
                Some("shape") => o.shape = Some(o.shape.take().unwrap_or((None, 0))),
                Some("flow") => o.flow = Some(o.flow.unwrap_or((None, None))),
                Some("interference") => o.interference = Some(o.interference.unwrap_or(3)),
                Some("islamic") => {
                    o.islamic = Some(o.islamic.take().unwrap_or_else(|| "octagon".to_owned()));
                }
                _ => {
                    return Err(
                        "--pattern must be lace, web, flower, rosette, islamic, voronoi, sunflower, apollonian, doyle, dotfield, kumiko, hilbert, gosper, julia, chladni, interference, shape, flow, truchet or penrose"
                            .to_owned(),
                    );
                }
            },
            "--seed" => {
                let seed: u64 = val
                    .and_then(|v| v.parse().ok())
                    .ok_or("--seed needs a whole number")?;
                if let Some(t) = &mut o.truchet {
                    t.0 = seed;
                } else if o.dotfield.is_some() {
                    o.dotfield = Some(seed);
                } else {
                    o.voronoi = Some(seed);
                }
            }
            "--bridges" => {
                o.corner_bridges = match val.map(String::as_str) {
                    Some("corners") => true,
                    Some("grid") => false,
                    _ => return Err("--bridges is grid or corners (Truchet)".to_owned()),
                };
                o.truchet.get_or_insert((1, false));
            }
            "--two-colour" => {
                let t = o.truchet.get_or_insert((1, false));
                t.1 = true;
                i += 1;
                continue;
            }
            "--tiling" => {
                let v = val.ok_or("--tiling needs a tiling name, e.g. octagon")?;
                if ll_gen::islamic::Tiling::parse(v).is_none() {
                    return Err(format!(
                        "--tiling must be one of: {}",
                        ll_gen::islamic::Tiling::NAMES.join(", ")
                    ));
                }
                o.islamic = Some(v.clone());
            }
            "--bands" => {
                let v = val.ok_or("--bands needs motifs, e.g. petals,zigzag,scallop")?;
                if v.split(',')
                    .any(|m| ll_gen::rosette::Motif::parse(m).is_none())
                {
                    return Err(format!(
                        "--bands: use {}",
                        ll_gen::rosette::Motif::NAMES.join(", ")
                    ));
                }
                o.rosette = Some(v.clone());
            }
            "--doyle" => {
                let v = val.ok_or("--doyle needs P,Q, e.g. 8,13")?;
                let (a, b) = v.split_once(',').ok_or("--doyle needs P,Q, e.g. 8,13")?;
                let pq = (a.trim().parse::<u32>(), b.trim().parse::<u32>());
                let (Ok(pa), Ok(qa)) = pq else {
                    return Err("--doyle needs two whole numbers, e.g. 8,13".to_owned());
                };
                if ll_gen::doyle::Spiral::solve(pa, qa).is_none() {
                    return Err(format!(
                        "there's no ({pa}, {qa}) Doyle spiral; try 8,13 or 5,8"
                    ));
                }
                o.doyle = Some((pa, qa));
            }
            "--kumiko" => {
                let v = val.ok_or("--kumiko needs a pattern name")?;
                if ll_gen::kumiko::Pattern::parse(v).is_none() {
                    return Err(format!(
                        "--kumiko must be one of: {}",
                        ll_gen::kumiko::Pattern::ALL
                            .map(ll_gen::kumiko::Pattern::name)
                            .join(", ")
                    ));
                }
                o.kumiko = Some(v.clone());
            }
            "--circles" => {
                o.apollonian = Some(
                    val.and_then(|v| v.parse().ok())
                        .filter(|n| (3..=12).contains(n))
                        .ok_or("--circles needs a number from 3 to 12")?,
                );
            }
            "--generations" => {
                let f = o.flower.get_or_insert_with(FlowerParams::default);
                f.generations = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=4).contains(n))
                    .ok_or("--generations needs a number from 1 to 4")?;
            }
            "--fill" => {
                let f = o.flower.get_or_insert_with(FlowerParams::default);
                let v = val.ok_or("--fill needs petals or all")?;
                if v != "petals" && v != "all" {
                    return Err("--fill must be petals or all".to_owned());
                }
                f.fill.clone_from(v);
            }
            "--julia" => {
                let v = val.ok_or("--julia needs a preset or x,y, e.g. rabbit or -0.12,0.75")?;
                check_julia(v)?;
                o.julia.get_or_insert_with(JuliaParams::default).c = v.trim().to_owned();
            }
            "--shape" => {
                let v =
                    val.ok_or("--shape needs an expression, e.g. \"polar(6, star(5, 20, 9))\"")?;
                ll_gen::sdf::parse(v).map_err(|e| format!("--shape: {e}"))?;
                o.shape.get_or_insert((None, 0)).0 = Some(v.trim().to_owned());
            }
            "--folk" => {
                let v = val.ok_or("--folk needs a preset")?;
                let p = ll_gen::folk::preset(v.trim()).ok_or_else(|| {
                    format!("--folk must be one of: {}", ll_gen::folk::NAMES.join(", "))
                })?;
                o.folk = Some(p.name.to_owned());
                o.shape = Some(o.shape.take().unwrap_or((None, 0)));
            }
            "--pitch" => {
                let v = ll_model::units::Um::parse_mm(val.ok_or("--pitch needs mm")?)
                    .map_err(|_| "--pitch needs a length in mm")?
                    .get();
                if !(4_000..=40_000).contains(&v) {
                    return Err("--pitch must be 4–40 mm".to_owned());
                }
                o.flow.get_or_insert((None, None)).0 = Some(v);
            }
            "--stretch" => {
                let v: f64 = val
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f64| (0.4..=4.0).contains(v))
                    .ok_or("--stretch needs a number from 0.4 to 4")?;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "checked to 0.4–4"
                )]
                let m = libm::round(v * 1000.0) as u32;
                o.flow.get_or_insert((None, None)).1 = Some(m);
            }
            "--grow" => {
                let g = ll_model::units::Um::parse_mm(val.ok_or("--grow needs mm")?)
                    .map_err(|_| "--grow needs a length in mm")?
                    .get();
                if !(-60_000..=60_000).contains(&g) {
                    return Err("--grow must be between -60 and 60 mm".to_owned());
                }
                o.shape.get_or_insert((None, 0)).1 = g;
            }
            "--chladni" => {
                o.chladni = Some(parse_chladni(val.map(String::as_str))?);
            }
            "--level" => {
                let v: f64 = val
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f64| (-0.9..=0.9).contains(v))
                    .ok_or("--level needs a number from -0.9 to 0.9")?;
                #[expect(clippy::cast_possible_truncation, reason = "checked to ±0.9")]
                let l = libm::round(v * 1000.0) as i32;
                o.level = Some(l);
                o.interference.get_or_insert(3);
            }
            "--sources" => {
                o.interference = Some(
                    val.and_then(|v| v.parse().ok())
                        .filter(|n| (1..=12).contains(n))
                        .ok_or("--sources needs a number from 1 to 12")?,
                );
            }
            "--spokes" | "--rings" if o.julia.is_some() => {
                let v = val.ok_or(format!("{name} needs a value"))?;
                let j = o.julia.get_or_insert_with(JuliaParams::default);
                if name == "--spokes" {
                    j.spokes = v
                        .parse()
                        .ok()
                        .filter(|n| *n <= 96)
                        .ok_or("--spokes needs a number from 0 to 96")?;
                } else {
                    j.rings = v
                        .parse()
                        .ok()
                        .filter(|n| (1..=12).contains(n))
                        .ok_or("--rings needs a number from 1 to 12")?;
                }
            }
            "--spokes" | "--rings" | "--twist" | "--wall" => {
                let w = o.web.get_or_insert_with(WebParams::default);
                let v = val.ok_or(format!("{name} needs a value"))?;
                match name {
                    "--spokes" => {
                        w.spokes = v
                            .parse()
                            .ok()
                            .filter(|n| (3..=96).contains(n))
                            .ok_or("--spokes needs a number from 3 to 96")?;
                    }
                    "--rings" => {
                        w.rings = v
                            .parse()
                            .ok()
                            .filter(|n| *n <= 12)
                            .ok_or("--rings needs a number from 0 to 12")?;
                    }
                    "--twist" => {
                        let deg = ll_model::units::Um::parse_mm(v)
                            .map_err(|_| "--twist needs an angle in degrees")?
                            .get();
                        if !(-180_000..=180_000).contains(&deg) {
                            return Err("--twist must be between -180 and 180 degrees".to_owned());
                        }
                        w.twist = deg;
                    }
                    _ => w.wall = crate::piece::um(val, name)?,
                }
            }
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--grain" => crate::piece::grain(&mut o.rules, val)?,
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--names" => {
                let f = val.ok_or("--names needs a CSV file")?;
                let text =
                    crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
                o.names = ll_engine::names::from_csv(&text);
                if o.names.is_empty() || o.names.len() > 200 {
                    return Err(format!(
                        "{f}: 1 to 200 names, one per row (got {})",
                        o.names.len()
                    ));
                }
                o.copies = o.names.len();
            }
            "--copies" => {
                o.copies = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=200).contains(n))
                    .ok_or("--copies needs a number from 1 to 200")?;
            }
            "--sheet" => o.stock = crate::mandala::sheet(val)?,
            "--thickness" => o.thickness = crate::piece::um(val, name)?,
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
    if o.folk.is_some() {
        let other = args
            .windows(2)
            .any(|w| w[0] == "--pattern" && w[1] != "shape");
        match &o.shape {
            _ if other => {
                return Err(
                    "--folk is a shape pattern: leave out --pattern, or give --pattern shape"
                        .to_owned(),
                );
            }
            None => {
                return Err(
                    "--folk is a shape pattern: leave out --pattern, or give --pattern shape"
                        .to_owned(),
                );
            }
            Some((Some(_), _)) => {
                return Err("--folk takes the place of --shape: give one or the other".to_owned());
            }
            Some((None, _)) => {}
        }
    }
    if let Some((w, h, r)) = rect {
        // A rectangle filled to its frame (a jali or kumiko screen).
        if svg.is_some() || shaped.is_some() {
            return Err("--outline rect can't take --outline-svg or another shape".to_owned());
        }
        if !(40_000..=290_000).contains(&w) || !(40_000..=290_000).contains(&h) {
            return Err("--width and --height must be 40–290 mm".to_owned());
        }
        if !(5_000..=40_000).contains(&frame) {
            return Err("--frame must be 5–40 mm".to_owned());
        }
        let (wl, hl) = (i64::from(w), i64::from(h));
        o.spec.diameter = i32::try_from((wl * wl + hl * hl).isqrt())
            .unwrap_or(290_000)
            .min(290_000);
        if !(0..=w.min(h) / 2).contains(&r) {
            return Err("--corner can be at most half the shorter side".to_owned());
        }
        o.outline = Some(Outline::RoundedRect {
            w: um(w),
            h: um(h),
            r: um(r),
            frame: Some(um(frame)),
        });
    }
    if let Some(sh) = shaped {
        if svg.is_some() {
            return Err("a shaped --outline can't take --outline-svg".to_owned());
        }
        if !(40_000..=290_000).contains(&size) {
            return Err("--size must be 40–290 mm".to_owned());
        }
        if !(5_000..=40_000).contains(&frame) {
            return Err("--frame must be 5–40 mm".to_owned());
        }
        let (pts, w, h) = sh.points(size, size, size)?;
        let (wl, hl) = (i64::from(w), i64::from(h));
        o.spec.diameter = i32::try_from((wl * wl + hl * hl).isqrt())
            .unwrap_or(290_000)
            .min(290_000);
        o.outline = Some(shape((pts, w, h), frame));
    }
    if let Some(text) = &svg {
        if !(40_000..=290_000).contains(&size) {
            return Err("--size must be 40–290 mm".to_owned());
        }
        if !(5_000..=40_000).contains(&frame) {
            return Err("--frame must be 5–40 mm".to_owned());
        }
        let (pts, w, h) = ll_io::svg_import::silhouette(text, size).map_err(|e| e.to_string())?;
        // The pattern is drawn in the circle covering the shape.
        let (wl, hl) = (i64::from(w), i64::from(h));
        o.spec.diameter = i32::try_from((wl * wl + hl * hl).isqrt())
            .unwrap_or(290_000)
            .min(290_000);
        o.outline = Some(shape((pts, w, h), frame));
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

    #[test]
    fn a_star_ornament_cuts_clean_with_rounded_tips() {
        let star = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><polygon points="50,0 66.46,27.35 97.55,34.55 76.63,58.65 79.39,90.45 50,78 20.61,90.45 23.37,58.65 2.45,34.55 33.54,27.35"/></svg>"#;
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/ll-test-star.svg").to_owned();
        crate::out::write_file(&path, star).unwrap();
        for pattern in [
            "lace",
            "voronoi",
            "sunflower",
            "apollonian",
            "doyle",
            "dotfield",
            "kumiko",
            "truchet",
            "penrose",
            "flow",
        ] {
            let a = [
                "--outline-svg",
                &path,
                "--size",
                "100",
                "--pattern",
                pattern,
            ];
            let (o, _) = parse(&a.map(str::to_owned)).unwrap();
            // The pattern circle covers the shape: the star is 95.1 × 90.45,
            // scaled to 100 × 95.1 mm, so √(100² + 95.1²) ≈ 138 mm.
            assert!(
                (137_500..138_500).contains(&o.spec.diameter),
                "{}",
                o.spec.diameter
            );
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{pattern}: {:?}",
                out.report
            );
            let svg = write(&out.doc.unwrap());
            assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        }
        let bad = ["--outline-svg", &path, "--size", "20"].map(str::to_owned);
        assert!(parse(&bad).is_err());
    }

    #[test]
    fn a_scored_curve_ornament_scores_and_doesnt_cut_it() {
        for k in ["hilbert", "gosper"] {
            let (o, _) = parse(&["--pattern", k, "--diameter", "160"].map(str::to_owned)).unwrap();
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{k}: {:?}",
                out.report
            );
            let doc = out.doc.unwrap();
            let scored: usize = doc
                .paths
                .iter()
                .filter(|p| p.op == ll_export::svg::Op::Score)
                .map(|p| p.contours.iter().map(|c| c.segs.len()).sum::<usize>())
                .sum();
            assert!(scored > 300, "{k}: {scored} scored segments");
            // Cut: only the outline and the hang hole.
            let cuts: usize = doc
                .paths
                .iter()
                .filter(|p| matches!(p.op, ll_export::svg::Op::Cut | ll_export::svg::Op::Release))
                .map(|p| p.contours.len())
                .sum();
            assert_eq!(cuts, 2, "{k}");
        }
    }

    #[test]
    fn rectangular_screens_cut_clean() {
        // A jali screen (an Islamic star lattice) and a kumiko panel.
        for extra in [
            &["--pattern", "islamic", "--tiling", "octagon"][..],
            &["--pattern", "kumiko", "--kumiko", "goma"][..],
        ] {
            let mut a: Vec<String> = [
                "--outline",
                "rect",
                "--width",
                "180",
                "--height",
                "260",
                "--frame",
                "10",
            ]
            .map(str::to_owned)
            .to_vec();
            a.extend(extra.iter().map(|s| (*s).to_owned()));
            let (o, _) = parse(&a).unwrap();
            let outline = o.outline.clone().unwrap();
            assert!(matches!(outline, Outline::RoundedRect { .. }));
            assert_eq!(outline.size(), (180_000, 260_000));
            assert_eq!(outline.frame().map(Um::get), Some(10_000));
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{extra:?}: {:?}",
                out.report
            );
        }
    }

    #[test]
    fn shaped_ornaments_cut_clean() {
        for (args, pattern) in [
            (
                &["--outline", "superellipse", "--exponent", "5"][..],
                "kumiko",
            ),
            (&["--outline", "superformula"][..], "voronoi"),
            (
                &[
                    "--outline",
                    "superformula",
                    "--m",
                    "12",
                    "--n1",
                    "15",
                    "--n2",
                    "20",
                    "--n3",
                    "3",
                ][..],
                "apollonian",
            ),
        ] {
            let mut a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
            a.extend(["--size", "120", "--pattern", pattern].map(str::to_owned));
            let (o, _) = parse(&a).unwrap();
            let (w, h) = o.outline.clone().unwrap().size();
            assert!((w.max(h) - 120_000).abs() <= 2, "{args:?}: {w} × {h}");
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{args:?}: {:?}",
                out.report
            );
            let svg = write(&out.doc.unwrap());
            assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        }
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
        "eefcddaba68513aa720559fa8029a30ca981c3300d15c786ece70566262c060c";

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
        // 65 arcs of 69 segments today: its outlines are arcs all round.
        assert!(arcs * 5 > segs * 4, "{arcs} arcs of {segs} segments");
        assert!(segs < 100, "{segs} segments: refit should keep files small");
    }

    #[test]
    fn kerf_compensation_grows_material_by_half_the_kerf() {
        let a = run(&Options {
            rules: Rules {
                kerf: Some(0),
                ..Rules::default()
            },
            ..Options::default()
        })
        .unwrap()
        .doc
        .unwrap();
        let b = run(&Options {
            rules: Rules {
                kerf: Some(200),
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
        let budget = 2 * (ll_engine::pipeline::TOL_FULL + 1);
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
    fn a_hardwood_profile_changes_the_kerf_and_rules() {
        let walnut = Options {
            rules: Rules {
                material: "walnut-3mm-20w".to_owned(),
                ..Rules::default()
            },
            ..Options::default()
        };
        let ply = write(&run(&Options::default()).unwrap().doc.unwrap());
        let out = run(&walnut).unwrap();
        // Walnut: kerf 0.18 mm (not 0.17) and walls ≥ 2.2 mm, which this ornament meets.
        assert!(out.report.is_empty(), "{:?}", out.report);
        assert_ne!(write(&out.doc.unwrap()), ply);
        let missing = Options {
            rules: Rules {
                material: "balsa".to_owned(),
                ..Rules::default()
            },
            ..Options::default()
        };
        let err = run(&missing).err().unwrap();
        assert!(err.contains("walnut-3mm-20w"), "{err}");
    }

    #[test]
    fn the_drop_motif_makes_a_clean_ornament() {
        let (o, _) = parse(&["--motif".to_owned(), "drop".to_owned()]).unwrap();
        let out = run(&o).unwrap();
        assert!(out.report.is_empty(), "{:?}", out.report);
        let svg = write(&out.doc.unwrap());
        assert!(ll_export::svg::lint::lint(&svg).is_empty());
        assert!(parse(&["--motif".to_owned(), "star".to_owned()]).is_err());
    }

    #[test]
    fn the_rosette_pattern_makes_a_clean_ornament() {
        let args: Vec<String> = [
            "--pattern",
            "rosette",
            "--diameter",
            "160",
            "--bands",
            "petals,zigzag,scallop",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let (o, _) = parse(&args).unwrap();
        let out = run(&o).unwrap();
        assert!(out.doc.is_some(), "{:?}", out.report);
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert!(parse(&["--bands".to_owned(), "petals,stars".to_owned()]).is_err());
    }

    #[test]
    fn a_set_of_sixteen_nests_on_one_sheet() {
        let args: Vec<String> = ["--copies", "16"].iter().map(|s| (*s).to_owned()).collect();
        let (o, _) = parse(&args).unwrap();
        let out = run(&o).unwrap();
        assert!(out.doc.is_none());
        assert_eq!(out.sheets.len(), 1, "16 × 70 mm fit a 12 in sheet");
        let svg = ll_export::svg::write::write(&out.sheets[0]);
        assert!(ll_export::svg::lint::lint(&svg).is_empty());
        let (o, _) = parse(&["--copies".to_owned(), "20".to_owned()]).unwrap();
        assert_eq!(
            run(&o).unwrap().sheets.len(),
            2,
            "the 17th starts a new sheet"
        );
    }

    #[test]
    fn the_web_pattern_makes_a_clean_ornament() {
        let (o, _) = parse(&["--pattern".to_owned(), "web".to_owned()]).unwrap();
        let out = run(&o).unwrap();
        assert!(out.report.is_empty(), "{:?}", out.report);
        let doc = out.doc.unwrap();
        // 32 cells + centre + hang hole.
        assert_eq!(doc.paths[0].contours.len(), 34);
        assert!(ll_export::svg::lint::lint(&write(&doc)).is_empty());
        // Too many spokes: cells stay solid and are reported as info.
        let (o, _) = parse(&["--spokes".to_owned(), "80".to_owned()]).unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: a hole near")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn the_flower_pattern_makes_a_clean_ornament_or_says_why_not() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let (o, _) = parse(&args(&["--diameter", "120", "--pattern", "flower"])).unwrap();
        let out = run(&o).unwrap();
        assert!(out.report.is_empty(), "{:?}", out.report);
        assert!(out.doc.is_some());
        let (o, _) = parse(&args(&["--diameter", "120", "--generations", "3"])).unwrap();
        let out = run(&o).unwrap();
        assert!(out.doc.is_none());
        assert!(
            out.report.iter().any(|l| l.contains("petals need")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn a_julia_web_cuts_clean_and_dust_is_refused() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for c in ["rabbit", "basilica", "-0.4,0.3"] {
            let (o, _) = parse(&args(&[
                "--diameter",
                "160",
                "--pattern",
                "julia",
                "--julia",
                c,
                "--spokes",
                "20",
                "--rings",
                "3",
            ]))
            .unwrap();
            let j = o.julia.clone().unwrap();
            assert_eq!((j.spokes, j.rings), (20, 3));
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{c}: {:?}",
                out.report
            );
            let doc = out.doc.unwrap();
            assert!(
                doc.paths.iter().map(|p| p.contours.len()).sum::<usize>() > 30,
                "{c}: too few cuts"
            );
            // Many solid cells fold into one line.
            assert!(out.report.len() <= 2, "{:?}", out.report);
        }
        // c = 0.285 + 0.01i, often pictured, is outside the Mandelbrot set.
        let e = parse(&args(&["--pattern", "julia", "--julia", "0.285,0.01"])).unwrap_err();
        assert!(e.contains("dust"), "{e}");
        assert!(parse(&args(&["--julia", "bunny"])).is_err());
    }

    #[test]
    fn folk_ornaments_cut_clean_and_credit_their_tradition() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for name in ll_gen::folk::NAMES {
            let (o, _) = parse(&args(&["--folk", name, "--diameter", "150"])).unwrap();
            let out = run(&o).unwrap();
            assert!(out.doc.is_some(), "{name}: {:?}", out.report);
            assert!(
                out.report[0].starts_with(&format!("Folk paper-cut `{name}`: after ")),
                "{:?}",
                out.report
            );
            assert!(
                out.report[1..].iter().all(|l| l.starts_with("info")),
                "{name}: {:?}",
                out.report
            );
        }
        let (o, _) = parse(&args(&[
            "--folk",
            "picado",
            "--outline",
            "rect",
            "--width",
            "200",
            "--height",
            "120",
        ]))
        .unwrap();
        assert!(run(&o).unwrap().doc.is_some(), "a picado banner");
        assert!(
            parse(&args(&["--folk", "origami"]))
                .unwrap_err()
                .contains("lowicz")
        );
        assert!(parse(&args(&["--folk", "kurpie", "--shape", "circle(9)"])).is_err());
        assert!(parse(&args(&["--folk", "kurpie", "--pattern", "web"])).is_err());
    }

    #[test]
    fn shape_ornaments_cut_clean_and_bad_expressions_say_why() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for a in [
            &["--pattern", "shape"][..],
            &[
                "--shape",
                "polar(5, move(35, 0, circle(14)))",
                "--grow",
                "-2",
            ],
            &["--shape", "twist(20, grid(24, 24, box(12, 12, 3)))"],
        ] {
            let mut a = a.to_vec();
            a.extend(["--diameter", "160"]);
            let (o, _) = parse(&args(&a)).unwrap();
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{a:?}: {:?}",
                out.report
            );
            assert!(out.doc.is_some(), "{a:?}");
        }
        let e = parse(&args(&["--shape", "blob(3)"])).unwrap_err();
        assert!(e.contains("unknown shape"), "{e}");
        // Flow's own sizes.
        let (o, _) = parse(&args(&[
            "--pattern",
            "flow",
            "--pitch",
            "9",
            "--stretch",
            "0.6",
        ]))
        .unwrap();
        assert_eq!(o.flow, Some((Some(9_000), Some(600))));
        assert!(
            run(&o)
                .unwrap()
                .report
                .iter()
                .all(|l| l.starts_with("info"))
        );
        assert!(parse(&args(&["--stretch", "9"])).is_err());
    }

    #[test]
    fn chladni_and_interference_ornaments_cut_clean() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for a in [
            &["--pattern", "chladni"][..],
            // Closed nodal loops that would come loose, tied back.
            &["--chladni", "3,7,+", "--pattern", "chladni"],
            &["--pattern", "interference", "--sources", "6"],
            &["--pattern", "interference", "--level", "-0.3"],
        ] {
            let mut a = a.to_vec();
            a.extend(["--diameter", "160"]);
            let (o, _) = parse(&args(&a)).unwrap();
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{a:?}: {:?}",
                out.report
            );
            assert!(out.doc.is_some(), "{a:?}");
        }
        assert_eq!(
            parse(&args(&["--chladni", "2,5"])).unwrap().0.chladni,
            Some((2, 5, -1))
        );
        for bad in ["3,3", "2", "0,4", "2,5,x"] {
            assert!(parse(&args(&["--chladni", bad])).is_err(), "{bad}");
        }
        assert!(parse(&args(&["--level", "1.5"])).is_err());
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
            (100_000, 16, Some(150), None)
        );
        assert_eq!(o.spec.ring_radius, 20_000 * 100 / 70);
        assert!(parse(&["--petals".to_owned(), "2".to_owned()]).is_err());
        assert!(parse(&["--diameter".to_owned(), "500".to_owned()]).is_err());
    }

    #[test]
    fn an_order_csv_gives_named_ornaments_on_one_sheet() {
        assert_eq!(
            ll_engine::names::from_csv("order,name,date\n1,\"Ava, Jr\",2024\n2, Ben ,2024\n\n"),
            ["Ava, Jr", "Ben"]
        );
        assert_eq!(ll_engine::names::from_csv("Ava\nBen\n"), ["Ava", "Ben"]);
        let names: Vec<String> = (1..=25).map(|k| format!("Name {k}")).collect();
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/ll-test-names.csv"
        );
        crate::out::write_file(path, &(String::from("name\n") + &names.join("\n"))).unwrap();
        let args: Vec<String> = ["--names", path, "--diameter", "55"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let (o, _) = parse(&args).unwrap();
        assert_eq!(o.copies, 25);
        let out = run(&o).unwrap();
        // 25 named 55 mm ornaments on one 12" sheet (PLAN §13.6).
        assert_eq!(out.sheets.len(), 1, "{:?}", out.report);
        let engraved = out.sheets[0]
            .paths
            .iter()
            .find(|p| p.op == ll_export::svg::Op::Engrave)
            .map_or(0, |p| p.contours.len());
        // At least the 25 names' letters (N, a, m, e and digits).
        assert!(engraved > 25 * 5, "{engraved}");
        assert!(
            ll_export::svg::lint::lint(&ll_export::svg::write::write(&out.sheets[0])).is_empty()
        );
    }
}
