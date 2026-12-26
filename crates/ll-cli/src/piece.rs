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
use ll_model::issue::{IssueCode, IssueId, Severity, hidden};
use ll_model::profiles::{AxisKerf, Calibration, FaceKerf, MaterialProfile};
use ll_model::project::Piece;
use ll_model::units::Um;
use ll_model::words::square_cm;
use std::collections::BTreeSet;

/// Design rules for one run: a built-in material profile plus overrides (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rules {
    /// Built-in material id (`ll-cli profiles` lists them).
    pub(crate) material: String,
    /// One kerf for every face, axis and op class, instead of the profile's.
    pub(crate) kerf: Option<i32>,
    pub(crate) min_width: Option<i32>,
    pub(crate) min_gap: Option<i32>,
    pub(crate) accept_notes: bool,
    /// The grain runs left ↔ right on the bed (`--grain x`, the default).
    pub(crate) grain_along_x: bool,
    /// The laser software the files are for (`--software`).
    pub(crate) software: ll_model::profiles::LaserSoftware,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            material: "ply-3mm-20w".to_owned(),
            kerf: None,
            min_width: None,
            min_gap: None,
            grain_along_x: true,
            software: ll_model::profiles::LaserSoftware::LightBurn,
            accept_notes: false,
        }
    }
}

impl Rules {
    /// The material profile.
    pub(crate) fn material(&self) -> Result<MaterialProfile, String> {
        let b = &crate::catalog::get()?.profiles;
        b.material(&self.material).cloned().ok_or_else(|| {
            let ids: Vec<&str> = b.materials.iter().map(|m| m.id.as_str()).collect();
            format!(
                "no material `{}`; built-ins: {}",
                self.material,
                ids.join(", ")
            )
        })
    }

    /// What cuts it, for the assembly sheet.
    pub(crate) fn cutter(&self) -> Result<ll_export::assembly::Cutter, String> {
        let m = self.material()?;
        let laser = crate::catalog::get()?.profiles.machine(&m.machine);
        Ok(ll_export::assembly::Cutter {
            source: laser.map(|l| l.source),
            software: self.software,
            air: laser.is_none_or(|l| l.air_assist != ll_model::profiles::AirAssist::None),
        })
    }

    /// Engine profile inputs: the material's values with the overrides applied.
    pub(crate) fn profiles(&self, thickness: i32) -> Result<ProfilesIn, String> {
        let mut p = ProfilesIn::new(&self.material()?, thickness);
        if let Some(kerf) = self.kerf {
            let k = Um::new_checked(i64::from(kerf)).map_err(|e| e.to_string())?;
            let face = FaceKerf { top: k, bottom: k };
            let axis = AxisKerf { x: face, y: face };
            p.inner = axis;
            p.release = axis;
        }
        p.min_width = self.min_width.unwrap_or(p.min_width);
        p.min_gap = self.min_gap.unwrap_or(p.min_gap);
        p.grain_along_x = self.grain_along_x;
        Ok(p)
    }

    /// One line naming the material and whether its values are measured.
    pub(crate) fn describe_material(&self) -> Result<String, String> {
        let m = self.material()?;
        Ok(format!("Material: {} {}", m.name, about(&m)))
    }
}

/// Whether a wood's values are measured, and what its dust does: what
/// follows its name.
pub(crate) fn about(m: &MaterialProfile) -> String {
    let state = match &m.calibration {
        Calibration::Estimated => {
            "seed values, not yet calibrated: run `ll-cli test-cut mini` and record the results"
                .to_owned()
        }
        Calibration::Tested(date) => format!("calibrated {date}"),
    };
    let mut words = format!("({state}).");
    if m.sensitiser {
        words.push_str(" Its dust and smoke can cause allergic reactions: vent the laser outdoors or use an enclosure with an exhaust.");
    }
    words
}

/// What a run produced.
pub(crate) struct Made {
    /// The document, if the gate let it through.
    pub(crate) doc: Option<Document>,
    /// Plain-language report lines.
    pub(crate) report: Vec<String>,
    /// Sheet layout.
    pub(crate) layout: Layout,
    /// A set's sheets (`copies` > 1), in cut order.
    pub(crate) sheets: Vec<Document>,
}

/// Checks the sheet against the material's machine: an error if it's bigger
/// than the bed (a file the machine can't run), and a warning line if the
/// machine has no air assist (dense lace flares up without it).
pub(crate) fn machine_check(rules: &Rules, stock: (i32, i32)) -> Result<Vec<String>, String> {
    use ll_export::svg::write::mm;
    let material = rules.material()?;
    let Some(m) = crate::catalog::get()?
        .profiles
        .machine(&material.machine)
        .cloned()
    else {
        return Ok(Vec::new());
    };
    let (bw, bh) = (m.bed_w.get(), m.bed_h.get());
    if stock.0 > bw || stock.1 > bh {
        let fits_turned = stock.1 <= bw && stock.0 <= bh;
        return Err(format!(
            "the {} × {} mm sheet is bigger than the {}'s bed ({} × {} mm): {}",
            mm(stock.0),
            mm(stock.1),
            m.name,
            mm(bw),
            mm(bh),
            if fits_turned {
                format!("turn it, `--sheet {}x{}`", mm(stock.1), mm(stock.0))
            } else {
                format!(
                    "trim it and give the size, e.g. `--sheet {}x{}`",
                    mm(bw),
                    mm(bh)
                )
            }
        ));
    }
    Ok(if m.air_assist == ll_model::profiles::AirAssist::None {
        vec![format!(
            "warning: the {} has no air assist: dense lace can flare up as it cuts. Fit air assist before cutting lace, or stay with the laser and keep the lid shut.",
            m.name
        )]
    } else {
        Vec::new()
    })
}

/// Parses `--grain x|y` into `rules`.
pub(crate) fn grain(rules: &mut Rules, val: Option<&String>) -> Result<(), String> {
    rules.grain_along_x = match val.map(String::as_str) {
        Some("x") => true,
        Some("y") => false,
        _ => return Err("--grain must be x (left-right on the bed) or y (front-back)".to_owned()),
    };
    Ok(())
}

/// Parses `--software lightburn|k40|lasergrbl|xcs|glowforge` into `rules`.
pub(crate) fn software(rules: &mut Rules, val: Option<&String>) -> Result<(), String> {
    use ll_model::profiles::LaserSoftware;
    rules.software = match val.map(String::as_str) {
        Some("lightburn") => LaserSoftware::LightBurn,
        Some("k40") => LaserSoftware::K40Whisperer,
        Some("lasergrbl") => LaserSoftware::LaserGrbl,
        Some("xcs") => LaserSoftware::Xcs,
        Some("glowforge") => LaserSoftware::Glowforge,
        _ => {
            return Err(
                "--software must be lightburn, k40, lasergrbl, xcs or glowforge".to_owned(),
            );
        }
    };
    Ok(())
}

/// The adapter for `rules.software` applied to `doc`.
pub(crate) fn adapt(rules: &Rules, doc: &Document) -> Document {
    ll_export::adapter::adapt(doc, rules.software)
}

/// One plain-language report line; `part` names the part ("" for a single
/// part), and `from` says what a place is measured from ("" on the sheet).
fn describe(f: &Finding, part: &str, from: &str) -> String {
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
            "a spacer or label would show from the front at 30°, or sits over a hole".to_owned()
        }
        IssueCode::GlueArea => {
            "it has little glue area on the layer behind (under 8% of its area): it may not hold"
                .to_owned()
        }
        IssueCode::GlueReach => {
            format!(
                "{} of it is more than 35 mm from any glue on the layer behind, so it may lift or rattle; the largest such area is",
                square_cm(f.area)
            )
        }
        IssueCode::ThinBridge => {
            format!(
                "a touch can snap off a part of {}: it reaches too far for the wall it hangs by",
                square_cm(f.area)
            )
        }
        IssueCode::LayerHidden => hidden(f.area),
        code => code.words().to_owned(),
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
    if matches!(f.code, IssueCode::GlueArea | IssueCode::LayerHidden) {
        // About the whole layer: no place to point at.
        return format!("{mark}: {on}{what}");
    }
    format!(
        "{mark}: {on}{what} near ({}, {}) mm{from}",
        mm(f.at.x),
        mm(f.at.y)
    )
}

/// Report lines for many findings on one part: up to 6 of a kind are listed;
/// more are one line, the first of them plus how many more there are.
pub(crate) fn describe_all(findings: &[Finding], part: &str, from: &str) -> Vec<String> {
    let mut codes: Vec<IssueCode> = Vec::new();
    for f in findings {
        if !codes.contains(&f.code) {
            codes.push(f.code);
        }
    }
    let mut out = Vec::new();
    for c in codes {
        let same: Vec<&Finding> = findings.iter().filter(|f| f.code == c).collect();
        if same.len() <= 6 {
            out.extend(same.iter().map(|f| describe(f, part, from)));
        } else {
            out.push(format!(
                "{}, and {} more like it",
                describe(same[0], part, from),
                same.len() - 1
            ));
        }
    }
    out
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
    make_set(piece, rules, thickness, name, None)
}

/// [`make`], or with `set` = (copies, stock) a one-layer piece nested `copies`
/// times onto stock-sized sheets.
pub(crate) fn make_set(
    piece: &Piece,
    rules: &Rules,
    thickness: i32,
    name: impl Fn(usize) -> &'static str,
    set: Option<(usize, (i32, i32))>,
) -> Result<Made, String> {
    let profiles = rules.profiles(thickness)?;
    let eval = Evaluator::new(256 << 20)
        .evaluate(piece, profiles, Lod::Full)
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
        let found: Vec<Finding> = eval
            .issues
            .iter()
            .filter(|x| x.index == i && x.finding.code != IssueCode::FeatureFailed)
            .map(|issue| Finding {
                at: at(i, issue.finding.at),
                ..issue.finding.clone()
            })
            .collect();
        report.extend(describe_all(&found, name(i), ""));
        // More than six cells left solid fold into one line, as findings do.
        let filled = &layer.geom.layer().filled;
        if filled.len() <= 6 {
            report.extend(filled.iter().map(|&p| describe_filled(at(i, p))));
        } else {
            report.push(format!(
                "{}, and {} more like it",
                describe_filled(at(i, filled[0])),
                filled.len() - 1
            ));
        }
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
    if let Some((copies, stock)) = set {
        let sheets = match ll_engine::export::export_copies(piece, &eval, &acks, stock, copies)
            .map_err(|e| e.to_string())?
        {
            Ok(s) => s.into_iter().map(|s| s.doc).collect(),
            Err(ll_engine::export::NestBlocked::Gate(why)) => {
                report.extend(why.iter().map(ToString::to_string));
                Vec::new()
            }
            Err(ll_engine::export::NestBlocked::TooBig(why)) => {
                report.push(format!("Not written: {why}."));
                Vec::new()
            }
        };
        return Ok(Made {
            doc: None,
            report,
            layout,
            sheets,
        });
    }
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
        sheets: Vec::new(),
    })
}

/// Parses a length in mm to µm, for option `name`.
pub(crate) fn um(v: Option<&String>, name: &str) -> Result<i32, String> {
    let v = v.ok_or(format!("{name} needs a value in mm"))?;
    ll_model::units::Um::parse_mm(v)
        .map(ll_model::units::Um::get)
        .map_err(|e| format!("{name}: {e}"))
}

/// A silhouette from `--outline-svg`: (vertices, width, height, frame), µm.
pub(crate) type Silhouette = (Vec<(i32, i32)>, i32, i32, i32);

/// A shaped outline's vertices, width and height, µm.
pub(crate) type ShapedPoints = (Vec<(i32, i32)>, i32, i32);

/// A shaped outline's parameters (PLAN §4's superformula and superellipse),
/// gathered from the command line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shaped {
    /// `superellipse` (true) or `superformula` (false).
    pub(crate) superellipse: bool,
    /// `koch`: the snowflake at this depth (overrides the others).
    pub(crate) koch: Option<u32>,
    /// The superellipse's exponent.
    pub(crate) exponent: f64,
    /// The superformula's m, n1, n2, n3.
    pub(crate) sf: (u32, f64, f64, f64),
}

impl Shaped {
    /// A superellipse (squircle) or superformula (an eight-lobed flower)
    /// with the defaults.
    pub(crate) fn new(superellipse: bool) -> Self {
        Self {
            superellipse,
            koch: None,
            exponent: 4.0,
            sf: (8, 3.0, 4.0, 4.0),
        }
    }

    /// Takes `--exponent`, `--m`, `--n1`, `--n2` or `--n3`; false for any
    /// other option.
    pub(crate) fn option(&mut self, name: &str, val: Option<&String>) -> Result<bool, String> {
        let num = |v: Option<&String>| -> Result<f64, String> {
            v.and_then(|s| s.parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .ok_or(format!("{name} needs a number"))
        };
        match name {
            "--exponent" => self.exponent = num(val)?,
            "--m" => {
                self.sf.0 = val
                    .and_then(|s| s.parse().ok())
                    .ok_or("--m needs a whole number (a fractional m crosses itself)")?;
            }
            "--n1" => self.sf.1 = num(val)?,
            "--n2" => self.sf.2 = num(val)?,
            "--n3" => self.sf.3 = num(val)?,
            "--depth" => {
                self.koch = Some(
                    val.and_then(|s| s.parse().ok())
                        .filter(|d| (1..=4).contains(d))
                        .ok_or("--depth needs a number from 1 to 4")?,
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The silhouette's vertices, width and height, µm: a superellipse
    /// filling `w` × `h`, or a superformula whose longer side is `size`.
    pub(crate) fn points(&self, w: i32, h: i32, size: i32) -> Result<ShapedPoints, String> {
        let pts = if let Some(d) = self.koch {
            Ok(ll_gen::fractal::koch(d, size))
        } else if self.superellipse {
            ll_gen::outline::superellipse(w, h, self.exponent)
        } else {
            let (m, n1, n2, n3) = self.sf;
            ll_gen::outline::superformula(m, n1, n2, n3, size)
        }
        .map_err(|e| e.to_string())?;
        let (x0, x1) = pts
            .iter()
            .fold((i32::MAX, i32::MIN), |b, p| (b.0.min(p.0), b.1.max(p.0)));
        let (y0, y1) = pts
            .iter()
            .fold((i32::MAX, i32::MIN), |b, p| (b.0.min(p.1), b.1.max(p.1)));
        Ok((pts, x1 - x0, y1 - y0))
    }
}

/// A `w` × `h` rectangle with corners of radius `r`, centred, as polygon
/// vertices (each corner in 16 steps, under 5 µm off the arc up to a 40 mm
/// radius).
pub(crate) fn rounded_rect_points(w: i32, h: i32, r: i32) -> Vec<(i32, i32)> {
    let r = r.clamp(0, w.min(h) / 2);
    let (hw, hh) = (f64::from(w / 2 - r), f64::from(h / 2 - r));
    let mut pts = Vec::new();
    for (k, (cx, cy)) in [(hw, hh), (-hw, hh), (-hw, -hh), (hw, -hh)]
        .into_iter()
        .enumerate()
    {
        let steps = if r > 0 { 16 } else { 0 };
        for s in 0..=steps {
            #[expect(clippy::cast_precision_loss, reason = "a corner's angle")]
            let t = core::f64::consts::FRAC_PI_2 * (k as f64 + f64::from(s) / 16.0);
            let (x, y) = (
                cx + f64::from(r) * libm::cos(t),
                cy + f64::from(r) * libm::sin(t),
            );
            #[expect(clippy::cast_possible_truncation, reason = "µm on a sheet")]
            pts.push((x.round() as i32, y.round() as i32));
        }
    }
    pts.dedup();
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_says_where_it_is_if_its_somewhere() {
        let told = |code: IssueCode, cm2: i64| {
            let at = Point::new(12_500, -3_000);
            let area = cm2 * 10_000_000;
            let found = Finding { code, at, area };
            let from = " (from the layer's centre)";
            describe_all(&[found], "layer 2 of 3 (Streets)", from).join("|")
        };
        assert_eq!(
            told(IssueCode::ThinBridge, 64),
            "note to check: layer 2 of 3 (Streets): a touch can snap off a part of 6.4 cm²: it reaches too far for the wall it hangs by near (12.5, -3) mm (from the layer's centre)"
        );
        // These are about the layer as a whole.
        assert_eq!(
            told(IssueCode::LayerHidden, 8),
            "info: layer 2 of 3 (Streets): hardly any of it shows past the layers in front: 0.8 cm² in all"
        );
        assert_eq!(
            told(IssueCode::LayerHidden, 0),
            "info: layer 2 of 3 (Streets): none of it shows past the layers in front"
        );
        assert!(told(IssueCode::GlueArea, 0).ends_with("it may not hold"));
    }
}
