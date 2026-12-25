//! The assembly sheet (PLAN §7.2, M2a minimal): one printable HTML page that
//! travels with the cut files: what to cut in which order, how the layers
//! stack, the spacers, the LightBurn settings to check, safety, and the
//! version footer (ARCHITECTURE §10: version data lives here and in
//! `exports.ron`, never in the SVG bytes).
//!
//! Pure: callers pass a [`Sheet`] summary and write the returned bytes.

use crate::svg::write::{d_attr, mm};
use ll_core::geom::Contour;
use ll_model::profiles::{Calibration, LaserSoftware, LaserSource, MaterialProfile};
use ll_model::words::{all_of, count, without_thickness};
use std::fmt::Write as _;

/// One layer's glue-dot map: where glue goes on its top face before the next
/// layer goes on (design coordinates, centred on the piece).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlueMap {
    /// Layer number (1 = back).
    pub number: u32,
    /// Piece radius, µm (the drawing's extent).
    pub radius: i32,
    /// The layer's material outline and holes.
    pub material: Vec<Contour>,
    /// The glue zone.
    pub zone: Vec<Contour>,
}

/// One cut file, in cut order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutFile {
    /// File name.
    pub name: String,
    /// What is on it, in words.
    pub contents: String,
    /// Estimated cutting time, in words ("about 14 min"; empty: unknown).
    pub time: String,
}

/// One layer, back to front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackLayer {
    /// Layer number (1 = back).
    pub number: u32,
    /// "Back", "Middle" or "Front".
    pub role: String,
    /// What it is: its name, its patterns, or both.
    pub pattern: String,
    /// Which of the sheet's woods it's cut from.
    pub wood: usize,
}

/// A wood the piece is cut from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wood {
    /// Its name.
    pub name: String,
    /// Whether its values come from a test cut.
    pub calibrated: bool,
    /// Its dust is a known sensitiser.
    pub sensitiser: bool,
    /// Solid wood (boards move with the season: acclimate them).
    pub solid: bool,
    /// Each operation's settings for it ([`Cutter::settings`]; the SVG
    /// carries no speeds: this is how they reach the program).
    pub settings: Vec<String>,
}

impl Wood {
    /// `m`, as `cutter` cuts it.
    #[must_use]
    pub fn of(m: &MaterialProfile, cutter: &Cutter) -> Self {
        let calibrated = matches!(m.calibration, Calibration::Tested(_));
        Self {
            name: m.name.clone(),
            calibrated,
            sensitiser: m.sensitiser,
            solid: m.grain_factor_milli > 1_000,
            settings: cutter.settings(m.speed_um_s, m.passes, calibrated),
        }
    }
}

/// What to set for `woods`: first the operations they're all set alike for,
/// said once, then by each one's name those it has settings of its own for.
/// (For one wood that's all of them, and nothing after.)
#[must_use]
pub fn settings(woods: &[Wood]) -> (&[String], Vec<(&str, &[String])>) {
    let first: &[String] = woods.first().map_or(&[], |w| &w.settings);
    let alike = |k: &usize| woods.iter().all(|w| w.settings.get(*k) == first.get(*k));
    let n = (0..first.len()).take_while(alike).count();
    let own = woods.iter().filter(|w| w.settings.len() > n);
    let own = own.map(|w| (w.name.as_str(), &w.settings[n..]));
    (&first[..n], own.collect())
}

/// Everything the assembly sheet shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// Piece title.
    pub title: String,
    /// Size and assembly, e.g. "260 mm, 7 layers, spaced 6 mm".
    pub summary: String,
    /// What it's cut from: the piece's own wood, then any other a layer has.
    pub woods: Vec<Wood>,
    /// Cut files in cut order.
    pub files: Vec<CutFile>,
    /// Estimated total cutting time, in words (empty: not shown).
    pub total_time: String,
    /// Layers, back to front.
    pub layers: Vec<StackLayer>,
    /// Assembly steps.
    pub steps: Vec<String>,
    /// Glue-dot maps, back to front (glued pieces; empty otherwise).
    pub glue_maps: Vec<GlueMap>,
    /// The stain plan, one line per layer back to front (empty: none chosen).
    pub finish: Vec<String>,
    /// Spaced (seal both faces of each layer) rather than glued.
    pub spaced: bool,
    /// Materials and parts (empty: not shown).
    pub bom: Vec<crate::bom::Line>,
    /// The stack seen from the side (None: not drawn).
    pub side: Option<Side>,
    /// What cuts them: its light, its program and its air.
    pub cutter: Cutter,
    /// App version.
    pub app_version: String,
    /// Engine fingerprint (8 hex characters).
    pub engine: String,
}

/// The stack seen from the side, for the diagram: µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// Layers.
    pub layers: u32,
    /// Stock thickness.
    pub thickness: i32,
    /// The gap between layers (0: glued).
    pub gap: i32,
    /// Gaps of their own, back to front (gap `k` between layers `k + 1`
    /// and `k + 2`, numbered from the back); a missing entry takes `gap`.
    pub gaps: Vec<i32>,
    /// A diffuser this far behind the back layer (backlit), if any.
    pub diffuser: Option<i32>,
}

/// The side view as an inline SVG: each layer a bar at its true depth
/// (front at the top), spacer stacks in the gaps, the diffuser dashed.
fn side_svg(s: &Side) -> String {
    let px = |um: i32| f64::from(um) / 1000.0 * 6.0; // 6 px per mm
    let n = s.layers.max(1);
    // The gap below layer `number` (numbered from the back, 1 = back).
    let gap_below = |number: u32| {
        let k = usize::try_from(number.saturating_sub(2)).unwrap_or(0);
        if s.gap == 0 {
            0
        } else {
            s.gaps.get(k).copied().unwrap_or(s.gap)
        }
    };
    let depth = i32::try_from(n).unwrap_or(1) * s.thickness
        + (2..=n).map(gap_below).sum::<i32>()
        + s.diffuser.unwrap_or(0);
    let (w, h) = (420.0, px(depth) + 24.0);
    let mut o = format!(
        "<svg width=\"{w}\" height=\"{h:.0}\" viewBox=\"0 0 {w} {h:.0}\" role=\"img\" aria-label=\"The stack from the side\">"
    );
    let mut y = 12.0;
    for k in 0..n {
        // Front (layer n) at the top.
        let number = n - k;
        let _ = write!(
            o,
            "<rect x=\"70\" y=\"{y:.1}\" width=\"300\" height=\"{:.1}\" fill=\"#c8a47a\" stroke=\"#7a5a3a\"/><text x=\"64\" y=\"{:.1}\" font-size=\"11\" text-anchor=\"end\" fill=\"#333\">{}{number}</text>",
            px(s.thickness),
            y + px(s.thickness) / 2.0 + 4.0,
            if number == n {
                "front "
            } else if number == 1 {
                "back "
            } else {
                ""
            },
        );
        y += px(s.thickness);
        let gap = gap_below(number);
        if k + 1 < n && gap > 0 {
            for x in [95.0, 330.0] {
                let _ = write!(
                    o,
                    "<rect x=\"{x}\" y=\"{y:.1}\" width=\"14\" height=\"{:.1}\" fill=\"#e2cba8\" stroke=\"#7a5a3a\" stroke-dasharray=\"2 2\"/>",
                    px(gap)
                );
            }
            y += px(gap);
        }
    }
    if let Some(d) = s.diffuser {
        for x in [95.0, 330.0] {
            let _ = write!(
                o,
                "<rect x=\"{x}\" y=\"{y:.1}\" width=\"14\" height=\"{:.1}\" fill=\"#e2cba8\" stroke=\"#7a5a3a\" stroke-dasharray=\"2 2\"/>",
                px(d)
            );
        }
        y += px(d);
        let _ = write!(
            o,
            "<line x1=\"70\" y1=\"{y:.1}\" x2=\"370\" y2=\"{y:.1}\" stroke=\"#d9a400\" stroke-width=\"3\" stroke-dasharray=\"6 3\"/><text x=\"64\" y=\"{:.1}\" font-size=\"11\" text-anchor=\"end\" fill=\"#333\">diffuser</text>",
            y + 4.0
        );
    }
    let total = f64::from(depth) / 1000.0;
    let _ = write!(
        o,
        "<text x=\"380\" y=\"{:.1}\" font-size=\"11\" fill=\"#333\">{total:.0} mm</text></svg>",
        h / 2.0
    );
    o
}

/// The stain plan's strengths, 0 (clear) to 1 (full stain), back to front:
/// the numbers behind [`finish_plan`]'s words (for the 3D preview).
#[must_use]
pub fn stain_strengths(preset: &str, n: usize) -> Option<Vec<f32>> {
    let words = finish_plan(preset, n)?;
    Some(
        words
            .iter()
            .map(|w| {
                if w.starts_with("full-strength") {
                    1.0
                } else if w.starts_with("clear") {
                    0.0
                } else {
                    w.strip_prefix("stain ")
                        .and_then(|r| r.split('%').next())
                        .and_then(|p| p.parse::<f32>().ok())
                        .map_or(0.0, |p| p / 100.0)
                }
            })
            .collect(),
    )
}

/// A stain plan for `n` layers (PLAN §7.4 presets), back to front:
/// `tunnel` (dark back → light front), `ombre` (light back → dark front) or
/// `alternate` (dark and light by turns, the front light), or `none` (no
/// plan: an empty list). One stain, mixed to strengths (stain : clear
/// base); `None` for an unknown preset.
pub fn finish_plan(preset: &str, n: usize) -> Option<Vec<String>> {
    if n == 0 || preset == "none" {
        return Some(Vec::new());
    }
    let step = |k: usize| -> u32 {
        // Evenly from 100% to 0% over the layers (0% = clear finish).
        let last = n.saturating_sub(1).max(1);
        u32::try_from((100 * (last - k.min(last)) + last / 2) / last).unwrap_or(0)
    };
    let words = |pct: u32| match pct {
        100 => "full-strength stain".to_owned(),
        0 => "clear finish only".to_owned(),
        p => format!("stain {p}% (stain {p} : clear base {})", 100 - p),
    };
    Some(match preset {
        "tunnel" => (0..n).map(|k| words(step(k))).collect(),
        "ombre" => (0..n).map(|k| words(step(n - 1 - k))).collect(),
        "alternate" => (0..n)
            .map(|k| {
                if (n - 1 - k).is_multiple_of(2) {
                    words(0)
                } else {
                    words(100)
                }
            })
            .collect(),
        _ => return None,
    })
}

/// What cuts the sheets, which decides what the steps and the safety lines
/// say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cutter {
    /// The laser's light (None: a laser there's no profile for).
    pub source: Option<LaserSource>,
    /// The program the files are for.
    pub software: LaserSoftware,
    /// Whether it has air assist.
    pub air: bool,
}

impl Cutter {
    /// How to keep your eyes safe from this laser's light.
    #[must_use]
    pub fn eyes(&self) -> &'static str {
        match self.source {
            Some(LaserSource::BlueDiode) => "Wear laser glasses rated OD5+ for 445–455 nm",
            Some(LaserSource::Co2Glass | LaserSource::Co2Rf) => {
                "Keep the lid shut while it runs; with it open, wear laser glasses rated OD5+ for 10,600 nm (glasses for a blue laser don't stop this light)"
            }
            Some(LaserSource::FiberGalvo | LaserSource::IrModule) => {
                "Wear laser glasses rated for 1,064 nm (glasses for a blue laser don't stop this light)"
            }
            None => "Wear laser glasses rated for your laser's wavelength",
        }
    }

    /// Whether the program has a kerf offset, which must be 0: the files
    /// already allow for the kerf.
    #[must_use]
    pub fn has_kerf_offset(&self) -> bool {
        !matches!(
            self.software,
            LaserSoftware::K40Whisperer | LaserSoftware::LaserGrbl
        )
    }

    /// The settings of each operation, in the order they run, for a material
    /// cut through at `speed_um_s` in `passes` (outlines get one more, to
    /// come free); `tested` says whether those come from a test cut.
    #[must_use]
    pub fn settings(&self, speed_um_s: u32, passes: u8, tested: bool) -> Vec<String> {
        const ENGRAVE: &str = "glue zones and names, where a piece has them: low power, just enough to bare the wood through the sealer";
        const SCORE: &str = "one fast, low-power pass that only marks the surface";
        let v = mm(i32::try_from(speed_um_s).unwrap_or(0));
        let mark = if tested {
            ""
        } else {
            " (estimated: a test cut firms these up)"
        };
        let air = if self.air { ", air assist on" } else { "" };
        let through = count(passes, "pass");
        let more = u32::from(passes) + 1;
        match self.software {
            // One red cut, and the power is a dial on the machine.
            LaserSoftware::K40Whisperer => vec![
                format!("Black, raster engrave: {ENGRAVE}."),
                format!(
                    "Blue, vector engrave (score): {SCORE} (about 4× the cut speed, the dial turned down to 20–30% to start)."
                ),
                format!(
                    "Red, vector cut (holes, then outlines): {v} mm/s × {through}, the dial at your cutting power{air}{mark}. If a part doesn't come free, cut it once more."
                ),
            ],
            // Its speeds are a scale of its own.
            LaserSoftware::Glowforge => vec![
                format!("Black, engrave: {ENGRAVE}."),
                format!("Blue, score: {SCORE}."),
                format!(
                    "Red, cut (holes): the app's own cut setting for 1/8 in (3 mm) plywood, {through}. Its speeds are a scale of their own, not mm/s."
                ),
                format!(
                    "Green, cut (outlines): the same, {more} passes: the extra pass frees the part cleanly."
                ),
            ],
            LaserSoftware::LightBurn | LaserSoftware::Xcs | LaserSoftware::LaserGrbl => {
                let power = match self.source {
                    // Full current wears a tube out.
                    Some(LaserSource::Co2Glass | LaserSource::Co2Rf) => "your cutting power",
                    _ => "full power",
                };
                vec![
                    format!("00 Engrave (black, Fill): {ENGRAVE}."),
                    format!(
                        "01 Score (blue): {SCORE} (about 4× the cut speed at 20–30% power to start)."
                    ),
                    format!("02 Holes (red): {v} mm/s × {through}, {power}{air}{mark}."),
                    format!(
                        "03 Outlines (green): {v} mm/s × {more} passes: the extra pass frees the part cleanly."
                    ),
                ]
            }
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The page as UTF-8 HTML (self-contained: inline CSS, no scripts, no
/// external resources; prints on one or two A4/Letter pages).
pub fn html(s: &Sheet) -> String {
    let mut o = String::new();
    let _ = write!(
        o,
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<title>{t} — assembly</title>\n<style>\n\
body{{font:15px/1.45 system-ui,-apple-system,Segoe UI,sans-serif;margin:24px auto;max-width:780px;padding:0 16px;color:#1d1d1f;background:#fff}}\n\
h1{{font-size:24px;margin:0 0 4px}} h2{{font-size:17px;margin:22px 0 6px;border-bottom:1px solid #ddd;padding-bottom:3px}}\n\
.sub{{color:#555;margin:0 0 12px}} table{{border-collapse:collapse;width:100%}}\n\
td,th{{text-align:left;padding:4px 8px;border-bottom:1px solid #eee;vertical-align:top}} th{{font-weight:600;color:#444}}\n\
.warn{{background:#fff4e0;border-left:4px solid #e0a020;padding:8px 12px;margin:10px 0}}\n\
.note{{background:#eef6ff;border-left:4px solid #3a7bd5;padding:8px 12px;margin:10px 0}}\n\
code{{font-family:ui-monospace,Consolas,monospace;font-size:13px}} footer{{color:#777;font-size:12px;margin-top:28px}}\n\
.maps{{display:flex;flex-wrap:wrap;gap:12px}} figure{{margin:0;width:180px;break-inside:avoid}} figcaption{{text-align:center;font-size:13px;color:#444}}\n\
@media print{{body{{margin:0}} .warn,.note{{break-inside:avoid}}}}\n\
</style></head><body>\n",
        t = esc(&s.title)
    );
    let known = |w: &Wood| {
        let state = if w.calibrated {
            "calibrated"
        } else {
            "estimated values: do a test cut to firm them up"
        };
        format!("{} ({state})", esc(&w.name))
    };
    let _ = writeln!(
        o,
        "<h1>{}</h1>\n<p class=\"sub\">{} · {}</p>",
        esc(&s.title),
        esc(&s.summary),
        s.woods.iter().map(known).collect::<Vec<_>>().join(", ")
    );

    o.push_str("<h2>Before you cut</h2>\n");
    let bad: Vec<String> = s
        .woods
        .iter()
        .filter(|w| w.sensitiser)
        .map(|w| esc(without_thickness(&w.name)))
        .collect();
    if !bad.is_empty() {
        let _ = writeln!(
            o,
            "<div class=\"warn\"><strong>{} dust and smoke can cause allergic reactions.</strong> \
Vent the laser outdoors or use an enclosure with an exhaust.</div>",
            all_of(&bad)
        );
    }
    let _ = writeln!(
        o,
        "<div class=\"warn\">Vent smoke outdoors (every wood and ply glue). {}. Keep an \
extinguisher within reach. Cut on a honeycomb or metal tray, never directly on a table. Never \
leave the laser running unattended.</div>",
        s.cutter.eyes()
    );
    if s.cutter.software == LaserSoftware::LightBurn {
        o.push_str(
            "<div class=\"note\"><strong>LightBurn:</strong> turn <em>Optimize cut path</em> off (the file \
order is the cut order); set kerf offset <code>0</code> on every layer (kerf is already in the \
file); layers run 00 → 01 → 02 → 03: score (blue) first, then holes (red), then outlines (green, \
your extra release pass goes on this layer).</div>\n",
        );
    } else {
        let _ = writeln!(
            o,
            "<div class=\"note\"><strong>{}:</strong> {} Run the operations in this order: engrave, \
score, holes, outlines last. The steps below say how to import the files.</div>",
            crate::adapter::name(s.cutter.software),
            if s.cutter.has_kerf_offset() {
                "set kerf offset <code>0</code> (kerf is already in the files)."
            } else {
                "kerf is already in the files."
            }
        );
    }

    if !s.bom.is_empty() {
        o.push_str("<h2>Materials and parts</h2>\n<table><tr><th></th><th>Qty</th><th>Item</th><th>For</th></tr>\n");
        for l in &s.bom {
            let _ = writeln!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                l.fab.word(),
                esc(&l.qty),
                esc(&l.item),
                esc(&l.note)
            );
        }
        o.push_str("</table>\n");
    }

    let several = s.woods.len() > 1;
    if s.woods.iter().any(|w| !w.settings.is_empty()) {
        let _ = writeln!(
            o,
            "<h2>Settings in {}</h2>",
            crate::adapter::name(s.cutter.software)
        );
        let list = |o: &mut String, lines: &[String]| {
            if !lines.is_empty() {
                let lines: Vec<String> = lines.iter().map(|l| esc(l)).collect();
                let _ = writeln!(o, "<ul>\n<li>{}</li>\n</ul>", lines.join("</li>\n<li>"));
            }
        };
        let (alike, own) = settings(&s.woods);
        list(&mut o, alike);
        // (The file names say which sheets are of another wood.)
        for (wood, lines) in own {
            let _ = writeln!(o, "<p><strong>For {}</strong></p>", esc(wood));
            list(&mut o, lines);
        }
    }

    o.push_str("<h2>Cut, in this order</h2>\n<table><tr><th>#</th><th>File</th><th>On the sheet</th><th>Time</th></tr>\n");
    for (k, f) in s.files.iter().enumerate() {
        let _ = writeln!(
            o,
            "<tr><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
            k + 1,
            esc(&f.name),
            esc(&f.contents),
            esc(&f.time)
        );
    }
    o.push_str("</table>\n");
    if !s.total_time.is_empty() {
        let _ = writeln!(
            o,
            "<p>Cutting time in all: <strong>{}</strong>, plus loading and focusing each sheet.{}</p>",
            esc(&s.total_time),
            if s.cutter.software == LaserSoftware::LightBurn {
                " LightBurn's preview gives its own estimate to compare."
            } else {
                ""
            }
        );
    }
    o.push_str("<p>The front layer comes first: it is the most detailed, so a failed cut wastes only one sheet.</p>\n");

    if !s.layers.is_empty() {
        let head = if several { "<th>Wood</th>" } else { "" };
        let _ = writeln!(
            o,
            "<h2>Stack, back to front</h2>\n<table><tr><th>Layer</th><th></th><th>Pattern</th>{head}</tr>"
        );
        for l in &s.layers {
            let wood = s.woods.get(l.wood).filter(|_| several);
            let wood = wood.map_or_else(String::new, |w| format!("<td>{}</td>", esc(&w.name)));
            let _ = writeln!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td>{wood}</tr>",
                l.number,
                esc(&l.role),
                esc(&l.pattern)
            );
        }
        o.push_str("</table>\n");
    }

    if let Some(side) = &s.side {
        o.push_str("<h2>From the side</h2>\n");
        o.push_str(&side_svg(side));
        o.push_str("\n<p>Front at the top. Spacer stacks (dashed) hold the gaps; the depth is to scale.</p>\n");
    }

    if s.woods.iter().any(|w| w.solid) {
        o.push_str("<div class=\"note\"><strong>Solid wood moves with the season.</strong> Let the boards acclimate at least 7 days in the room the piece will hang in, cut all the layers in one session, and glue up the same day, so they move together.</div>\n");
    }
    if !s.glue_maps.is_empty() {
        o.push_str("<p>Glue zones: if the light engrave was skipped, scuff them with 180-grit paper instead; glue holds to bare wood, not to the sealer.</p>\n");
    }

    o.push_str("<h2>Finish</h2>\n<ul>\n");
    o.push_str("<li><strong>Seal or stain before cutting</strong> (shellac or spray lacquer), not after: you can't sand or brush inside lace. Let lacquer cure at least 24 h before it goes under the laser, for fire safety. No masking tape on lace layers; wipe off smoke residue with alcohol afterwards.</li>\n");
    if s.spaced {
        o.push_str("<li><strong>Seal both faces of each layer the same way</strong>: one-sided sealing cups 3 mm lace once it hangs on spacers.</li>\n");
    } else {
        o.push_str("<li>Glued: seal the front faces, keep the glue zones bare (the engrave does that), and finish the exposed back of the back layer.</li>\n");
    }
    o.push_str("<li>Water-based stain warps 3 mm sheet: weight it flat while it dries, since the laser's focus depends on a flat sheet.</li>\n<li>After cutting, spray finish only. The cut edges stay dark; the design allows for it.</li>\n</ul>\n");
    if !s.finish.is_empty() {
        o.push_str("<table><tr><th>Layer</th><th>Stain</th></tr>\n");
        for (k, f) in s.finish.iter().enumerate() {
            let _ = writeln!(o, "<tr><td>{}</td><td>{}</td></tr>", k + 1, esc(f));
        }
        o.push_str("</table>\n");
    }

    if !s.steps.is_empty() {
        o.push_str("<h2>Assemble</h2>\n<ol>\n");
        for step in &s.steps {
            // Steps may already be numbered ("1. …"): keep only the text.
            let text = step
                .split_once(". ")
                .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
                .map_or(step.as_str(), |(_, t)| t);
            let _ = writeln!(o, "<li>{}</li>", esc(text));
        }
        o.push_str("</ol>\n");
    }

    if !s.glue_maps.is_empty() {
        o.push_str(
            "<h2>Glue map</h2>\n<p>Put small dots of glue only on the orange areas of each layer, \
then lay the next layer on. They keep glue at least 1.75 mm from every edge, so nothing squeezes \
out into the openings. The orange areas are lightly engraved on the cut layers (that bares the \
wood through any sealer); if you skipped the engrave, scuff them with 180 grit. Clamp with a flat \
board and weight, never point clamps.</p>\n<div class=\"maps\">\n",
        );
        for m in &s.glue_maps {
            let r = mm(m.radius);
            let d = mm(2 * m.radius);
            let _ = writeln!(
                o,
                "<figure><svg viewBox=\"-{r} -{r} {d} {d}\" width=\"180\" height=\"180\" \
role=\"img\" aria-label=\"Glue map for layer {n}\"><path d=\"{mat}\" fill=\"#eee\" \
fill-rule=\"evenodd\" stroke=\"#888\" stroke-width=\"0.4\"/><path d=\"{zone}\" \
fill=\"#e08a1e\" fill-rule=\"evenodd\"/></svg><figcaption>Layer {n}: glue here, then \
layer {next}</figcaption></figure>",
                n = m.number,
                next = m.number + 1,
                mat = d_attr(&m.material),
                zone = d_attr(&m.zone),
            );
        }
        o.push_str("</div>\n");
    }

    let _ = writeln!(
        o,
        "<footer>Made with LL Studio {} · engine {} · keep this page with the files: it says which \
software made them.</footer>\n</body></html>",
        esc(&s.app_version),
        esc(&s.engine)
    );
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    const A20: Cutter = Cutter {
        source: Some(LaserSource::BlueDiode),
        software: LaserSoftware::LightBurn,
        air: true,
    };

    fn walnut() -> Wood {
        Wood {
            name: "Walnut 3 mm".into(),
            calibrated: false,
            sensitiser: true,
            solid: true,
            settings: A20.settings(4_000, 2, false),
        }
    }

    fn ply() -> Wood {
        Wood {
            name: "Ply 3 mm".into(),
            calibrated: true,
            sensitiser: false,
            solid: false,
            settings: A20.settings(8_000, 1, true),
        }
    }

    fn sheet() -> Sheet {
        Sheet {
            title: "Mandala <test>".into(),
            summary: "260 mm, 7 layers, spaced 6 mm".into(),
            woods: vec![walnut()],
            files: vec![CutFile {
                name: "01_mandala_L7of7-FRONT.svg".into(),
                contents: "L7of7-FRONT".into(),
                time: "about 14 min".into(),
            }],
            total_time: "about 1.6 h".into(),
            layers: vec![StackLayer {
                number: 1,
                role: "Back".into(),
                pattern: "flower".into(),
                wood: 0,
            }],
            steps: vec!["1. Glue the spacers.".into()],
            glue_maps: Vec::new(),
            finish: vec!["100%".into()],
            spaced: true,
            bom: vec![crate::bom::Line::new(
                crate::bom::Fab::Buy,
                "3 mm dowel",
                "2 × 17 mm",
                "pins",
            )],
            cutter: A20,
            side: Some(Side {
                layers: 3,
                thickness: 3_000,
                gap: 6_000,
                gaps: Vec::new(),
                diffuser: Some(18_000),
            }),
            app_version: "0.0.0".into(),
            engine: "abcd1234".into(),
        }
    }

    #[test]
    fn the_page_is_self_contained_escaped_and_complete() {
        let h = html(&sheet());
        assert!(h.starts_with("<!doctype html>"));
        assert!(
            !h.contains("<script") && !h.contains("http"),
            "no scripts or links"
        );
        assert!(h.contains("Mandala &lt;test&gt;"), "escaped");
        assert!(h.contains("Walnut dust and smoke"), "sensitiser warning");
        assert!(h.contains("OD5+"), "safety on every job");
        assert!(h.contains("01_mandala_L7of7-FRONT.svg"));
        assert!(
            h.contains("<li>Glue the spacers.</li>"),
            "step numbers aren't doubled"
        );
        assert!(h.contains("engine abcd1234"));
        assert!(h.contains("Seal both faces") && h.contains("<td>100%</td>"));
        assert!(h.contains("02 Holes (red): 4 mm/s × 2 passes"));
        assert!(h.contains("03 Outlines (green): 4 mm/s × 3 passes"));
        assert!(h.contains("<td>about 14 min</td>") && h.contains("<strong>about 1.6 h</strong>"));
    }

    #[test]
    fn the_side_view_is_to_scale_and_solid_wood_gets_its_note() {
        let h = html(&sheet());
        assert!(h.contains("<h2>From the side</h2>"));
        // 3 layers × 3 + 2 gaps × 6 + an 18 mm diffuser = 39 mm.
        assert!(h.contains(">39 mm</text>"), "the depth");
        assert!(h.contains(">diffuser</text>") && h.contains(">front 3</text>"));
        assert!(h.contains("acclimate at least 7 days"));
        let flat = html(&Sheet {
            side: None,
            woods: vec![ply()],
            ..sheet()
        });
        assert!(!flat.contains("From the side") && !flat.contains("acclimate"));
    }

    /// Each wood has settings of its own: a walnut front cut as fast as the
    /// ply behind it doesn't come free.
    #[test]
    fn every_wood_of_a_piece_has_its_settings_and_its_warnings() {
        let one = html(&sheet());
        assert!(one.contains("Walnut 3 mm (estimated values: do a test cut to firm them up)</p>"));
        assert!(!one.contains("<th>Wood</th>") && !one.contains("For Walnut"));
        let front = StackLayer {
            number: 2,
            role: "Front".into(),
            pattern: "rosette".into(),
            wood: 1,
        };
        let two = html(&Sheet {
            woods: vec![ply(), walnut()],
            layers: vec![sheet().layers[0].clone(), front],
            ..sheet()
        });
        assert!(two.contains(
            "Ply 3 mm (calibrated), Walnut 3 mm (estimated values: do a test cut to firm them up)</p>"
        ));
        let at = |what: &str| {
            let found = two.find(what);
            assert!(found.is_some(), "no {what}");
            found
        };
        // What's alike for both is there once, before either.
        assert_eq!(two.matches("00 Engrave").count(), 1);
        assert_eq!(two.matches("01 Score").count(), 1);
        assert!(at("01 Score") < at("For Ply 3 mm"));
        assert!(at("For Ply 3 mm") < at("Holes (red): 8 mm/s × 1 pass"));
        assert!(at("Holes (red): 8 mm/s × 1 pass") < at("For Walnut 3 mm"));
        assert!(at("For Walnut 3 mm") < at("Holes (red): 4 mm/s × 2 passes"));
        assert!(two.contains("<td>1</td><td>Back</td><td>flower</td><td>Ply 3 mm</td>"));
        assert!(two.contains("<td>2</td><td>Front</td><td>rosette</td><td>Walnut 3 mm</td>"));
        // Only the walnut's dust, and only its boards.
        assert!(two.contains("<strong>Walnut dust and smoke"));
        assert!(two.contains("acclimate at least 7 days"));
    }

    #[test]
    fn materials_and_the_program_note() {
        let h = html(&sheet());
        assert!(h.contains("<h2>Materials and parts</h2>"));
        assert!(
            h.contains("<td>Buy / have</td><td>2 × 17 mm</td><td>3 mm dowel</td><td>pins</td>")
        );
        assert!(h.contains("<strong>LightBurn:</strong>"));
        let x = html(&Sheet {
            cutter: Cutter {
                software: LaserSoftware::Xcs,
                ..A20
            },
            bom: Vec::new(),
            ..sheet()
        });
        assert!(!x.contains("<strong>LightBurn:</strong>") && !x.contains("Materials and parts"));
        assert!(x.contains("<strong>xTool Creative Space:</strong> set kerf offset"));
        assert!(x.contains("<h2>Settings in xTool Creative Space</h2>"));
    }

    #[test]
    fn each_laser_gets_its_own_glasses_and_settings() {
        // Glasses for the wrong light stop nothing.
        assert!(A20.eyes().contains("445–455 nm"));
        let k40 = Cutter {
            source: Some(LaserSource::Co2Glass),
            software: LaserSoftware::K40Whisperer,
            air: false,
        };
        assert!(k40.eyes().contains("10,600 nm") && !k40.eyes().contains("445"));
        let h = html(&Sheet {
            cutter: k40,
            woods: vec![Wood {
                settings: k40.settings(10_000, 1, false),
                ..walnut()
            }],
            ..sheet()
        });
        assert!(h.contains("10,600 nm") && !h.contains("445–455"));
        // It has no kerf offset, no green layer, no air and no software power.
        assert!(!h.contains("offset") && !h.contains("Green") && !h.contains("green"));
        assert!(h.contains("10 mm/s × 1 pass, the dial at your cutting power (estimated"));
        // Glowforge's speeds aren't in mm/s.
        let g = Cutter {
            software: LaserSoftware::Glowforge,
            air: true,
            ..k40
        };
        assert!(
            g.settings(8_000, 2, true)
                .iter()
                .all(|l| !l.contains("8 mm/s"))
        );
        // A tube isn't run flat out; a diode is.
        let ruida = Cutter {
            software: LaserSoftware::LightBurn,
            ..g
        };
        let holes = |c: Cutter| c.settings(20_000, 1, true)[2].clone();
        assert_eq!(
            holes(ruida),
            "02 Holes (red): 20 mm/s × 1 pass, your cutting power, air assist on."
        );
        assert_eq!(
            holes(A20),
            "02 Holes (red): 20 mm/s × 1 pass, full power, air assist on."
        );
        let every = [
            LaserSource::BlueDiode,
            LaserSource::Co2Glass,
            LaserSource::Co2Rf,
            LaserSource::FiberGalvo,
            LaserSource::IrModule,
        ];
        for source in every.map(Some).into_iter().chain([None]) {
            assert!(Cutter { source, ..A20 }.eyes().contains("laser glasses"));
        }
    }

    #[test]
    fn glue_maps_draw_inline_per_layer() {
        let ring = |r: i32| Contour {
            start: ll_core::geom::Point::new(r, 0),
            segs: vec![
                ll_core::geom::Seg::Arc {
                    to: ll_core::geom::Point::new(-r, 0),
                    radius: r,
                    large: false,
                    clockwise: false,
                },
                ll_core::geom::Seg::Arc {
                    to: ll_core::geom::Point::new(r, 0),
                    radius: r,
                    large: false,
                    clockwise: false,
                },
            ],
            closed: true,
        };
        let h = html(&Sheet {
            glue_maps: vec![GlueMap {
                number: 1,
                radius: 80_000,
                material: vec![ring(80_000)],
                zone: vec![ring(78_000), ring(70_000)],
            }],
            ..sheet()
        });
        assert!(h.contains("<h2>Glue map</h2>"));
        assert!(h.contains("viewBox=\"-80 -80 160 160\""));
        assert!(h.contains("Layer 1: glue here, then layer 2"));
        assert!(!h.contains("http"), "inline SVG needs no namespace link");
        assert!(!html(&sheet()).contains("Glue map"));
    }

    #[test]
    fn finish_presets() {
        let t = finish_plan("tunnel", 5).unwrap();
        assert_eq!(t[0], "full-strength stain");
        assert_eq!(t[4], "clear finish only");
        assert!(t[2].starts_with("stain 50%"), "{t:?}");
        assert_eq!(finish_plan("ombre", 5).unwrap()[4], "full-strength stain");
        let a = finish_plan("alternate", 4).unwrap();
        assert_eq!(a[3], "clear finish only", "the front is light");
        assert_eq!(a[2], "full-strength stain");
        assert!(finish_plan("rainbow", 3).is_none());
    }

    #[test]
    fn calm_materials_get_no_dust_warning() {
        let h = html(&Sheet {
            woods: vec![ply()],
            ..sheet()
        });
        assert!(!h.contains("allergic"));
        assert!(h.contains("(calibrated)"));
    }
}
