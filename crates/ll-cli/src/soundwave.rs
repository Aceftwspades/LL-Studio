//! `ll-cli soundwave` (PLAN §4a, M2p): a voice memo or song as a sound-wave
//! piece, bars on a baseline (or round a ring), cut in one piece.

use crate::piece::{Rules, um};
use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_gen::soundwave::{Layout, WaveSpec, wave};

/// What to make.
pub(crate) struct Options {
    audio: String,
    from: f64,
    to: Option<f64>,
    radial: bool,
    size: (i32, i32),
    diameter: i32,
    ring: i32,
    bars: usize,
    gamma: f64,
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) out: String,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        audio: String::new(),
        from: 0.0,
        to: None,
        radial: false,
        size: (200_000, 60_000),
        diameter: 120_000,
        ring: 50_000,
        bars: 60,
        gamma: 0.7,
        rules: Rules::default(),
        thickness: 3_000,
        out: "ll-soundwave.svg".to_owned(),
    };
    let secs = |v: Option<&String>, name: &str| -> Result<f64, String> {
        v.and_then(|v| v.parse::<f64>().ok())
            .filter(|s| *s >= 0.0)
            .ok_or_else(|| format!("{name} needs a time in seconds"))
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--audio" => o.audio = val.ok_or("--audio needs a file")?.clone(),
            "--from" => o.from = secs(val, name)?,
            "--to" => o.to = Some(secs(val, name)?),
            "--layout" => {
                o.radial = match val.map(String::as_str) {
                    Some("linear") => false,
                    Some("radial") => true,
                    _ => return Err("--layout is linear or radial".to_owned()),
                };
            }
            "--size" => o.size = crate::mandala::sheet(val)?,
            "--diameter" => o.diameter = um(val, name)?,
            "--ring" => o.ring = um(val, name)?,
            "--bars" => {
                o.bars = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (8..=400).contains(n))
                    .ok_or("--bars is 8 to 400")?;
            }
            "--gamma" => {
                o.gamma = val
                    .and_then(|v| v.parse().ok())
                    .filter(|g: &f64| (0.2..=2.0).contains(g))
                    .ok_or("--gamma is 0.2 to 2 (below 1 lifts quiet parts)")?;
            }
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out" => o.out = val.ok_or("--out needs a file")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if o.audio.is_empty() {
        return Err("soundwave needs --audio FILE (M4A, Opus, MP3 or WAV)".to_owned());
    }
    Ok(o)
}

/// Builds the piece: its document and the lines to print.
pub(crate) fn run(o: &Options) -> Result<(Document, Vec<String>), String> {
    let bytes =
        crate::out::read_bytes(&o.audio).map_err(|e| format!("couldn't read {}: {e}", o.audio))?;
    let ext = o.audio.rsplit('.').next().map(str::to_ascii_lowercase);
    let loud = ll_io::audio::decode(bytes, ext.as_deref()).map_err(|e| e.to_string())?;
    let to = o.to.unwrap_or_else(|| loud.seconds()).min(loud.seconds());
    if to <= o.from {
        return Err(format!(
            "the trim range {:.2}–{to:.2} s is empty (the recording is {:.2} s)",
            o.from,
            loud.seconds()
        ));
    }
    let p = o.rules.profiles(o.thickness)?;
    let spec = WaveSpec {
        layout: if o.radial {
            Layout::Radial {
                diameter: o.diameter,
                ring: o.ring,
            }
        } else {
            Layout::Linear {
                width: o.size.0,
                height: o.size.1,
            }
        },
        bars: o.bars,
        min_width: p.min_width,
        min_gap: p.min_gap,
        baseline: p.min_width.max(3_000),
        gamma: o.gamma,
    };
    let levels = loud.windows(o.bars, o.from, to);
    let w = wave(&spec, &levels)?;
    // Hang holes out of the material, then kerf as every export does.
    let mut material = w.material.clone();
    for &(c, d) in &w.holes {
        let hole: Shape = vec![
            (0..48)
                .map(|k| {
                    let t = 2.0 * core::f64::consts::PI * f64::from(k) / 48.0;
                    #[expect(clippy::cast_possible_truncation, reason = "a hang hole, µm")]
                    let q = Point::new(
                        c.x + (f64::from(d / 2) * libm::cos(t)).round() as i32,
                        c.y + (f64::from(d / 2) * libm::sin(t)).round() as i32,
                    );
                    q
                })
                .collect(),
        ];
        material = boolean(&material, &[hole], Bool::Difference).map_err(|e| e.to_string())?;
    }
    let (cut, release) = ll_engine::export::kerfed(&material, p.kerf())?;
    // Placed on its own sheet, 5 mm in.
    let (x0, y0) = material
        .iter()
        .flatten()
        .flatten()
        .fold((i32::MAX, i32::MAX), |m, q| (m.0.min(q.x), m.1.min(q.y)));
    let (x1, y1) = material
        .iter()
        .flatten()
        .flatten()
        .fold((i32::MIN, i32::MIN), |m, q| (m.0.max(q.x), m.1.max(q.y)));
    let (dx, dy) = (5_000 - x0, 5_000 - y0);
    let mv =
        |cs: Vec<ll_core::geom::Contour>| cs.into_iter().map(|c| c.translated(dx, dy)).collect();
    let doc = Document {
        width_um: x1 - x0 + 10_000,
        height_um: y1 - y0 + 10_000,
        paths: [(Op::Cut, mv(cut)), (Op::Release, mv(release))]
            .into_iter()
            .filter(|(_, c): &(Op, Vec<_>)| !c.is_empty())
            .map(|(op, contours)| PathItem { op, contours })
            .collect(),
    };
    let mut lines = vec![format!(
        "{} bars from {:.2}–{to:.2} s of a {:.2} s recording; {} × {} mm{}.",
        w.bars,
        o.from,
        loud.seconds(),
        ll_export::svg::write::mm(x1 - x0),
        ll_export::svg::write::mm(y1 - y0),
        if o.radial {
            ", hangs by its ring"
        } else {
            ", hang holes at both ends"
        }
    )];
    lines.extend(w.notes.iter().map(|n| format!("note: {n}")));
    Ok((doc, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_memo_becomes_one_linted_piece() {
        let memo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/memo.m4a");
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        for extra in [&[][..], &["--layout", "radial", "--bars", "48"][..]] {
            let mut a = args(&["--audio", memo, "--from", "0.5", "--to", "9"]);
            a.extend(args(extra));
            let o = parse(&a).unwrap();
            let (doc, lines) = run(&o).unwrap();
            let svg = ll_export::svg::write::write(&doc);
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
            // One outline: a single connected piece.
            let release = doc.paths.iter().find(|p| p.op == Op::Release).unwrap();
            assert_eq!(release.contours.len(), 1, "{lines:?}");
            assert!(lines[0].contains("0.50–9.00 s"), "{}", lines[0]);
        }
        assert!(parse(&args(&["--bars", "60"])).is_err(), "needs --audio");
    }
}
