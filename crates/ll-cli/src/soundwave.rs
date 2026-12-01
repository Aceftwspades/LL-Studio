//! `ll-cli soundwave` (PLAN §4a, M2p): a voice memo or song as a sound-wave
//! piece, bars on a baseline (or round a ring), cut in one piece.

use crate::piece::{Rules, um};
use ll_export::svg::write::Document;
use ll_gen::soundwave::{Layout, WaveSpec};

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
    qr: Option<String>,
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
        qr: None,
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
            "--qr" => o.qr = Some(val.ok_or("--qr needs a link")?.clone()),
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
    let made = ll_engine::soundwave::piece(&spec, &levels, p.kerf(), o.qr.as_deref())?;
    let (w, doc) = (made.wave, made.doc);
    let (sx, sy) = made.size;
    let mut lines = vec![format!(
        "{} bars from {:.2}–{to:.2} s of a {:.2} s recording; {} × {} mm{}.",
        w.bars,
        o.from,
        loud.seconds(),
        ll_export::svg::write::mm(sx),
        ll_export::svg::write::mm(sy),
        if o.radial {
            ", hangs by its ring"
        } else {
            ", hang holes at both ends"
        }
    )];
    lines.extend(w.notes.iter().map(|n| format!("note: {n}")));
    if o.qr.is_some() {
        lines.push("The QR code is engraved on a plate past the right tab: test it with your phone before cutting, and keep the link alive (a dead link can't be fixed once it's cut). \"QR Code\" is a registered trademark of DENSO WAVE INCORPORATED.".to_owned());
    }
    Ok((doc, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_memo_becomes_one_linted_piece() {
        let memo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/memo.m4a");
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        for extra in [
            &["--qr", "https://example.com/our-song"][..],
            &["--layout", "radial", "--bars", "48"][..],
        ] {
            let mut a = args(&["--audio", memo, "--from", "0.5", "--to", "9"]);
            a.extend(args(extra));
            let o = parse(&a).unwrap();
            let (doc, lines) = run(&o).unwrap();
            let svg = ll_export::svg::write::write(&doc);
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
            // One outline: a single connected piece.
            let release = doc
                .paths
                .iter()
                .find(|p| p.op == ll_export::svg::Op::Release)
                .unwrap();
            assert_eq!(release.contours.len(), 1, "{lines:?}");
            assert!(lines[0].contains("0.50–9.00 s"), "{}", lines[0]);
        }
        assert!(parse(&args(&["--bars", "60"])).is_err(), "needs --audio");
    }
}
