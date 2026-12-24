//! The sound wave (PLAN §4a, M2p): a voice memo or a song as bars, in a
//! line or a ring, cut in one piece.

use super::App;
use super::document::Want;
use super::tools::{Made, Not, Thing, file_row, um};
use crate::controls::{Controls, amount, tally};
use crate::io;
use eframe::egui;
use egui::{TextEdit, Ui};
use ll_gen::soundwave::{Layout, WaveSpec};
use ll_io::audio::Loudness;
use ll_model::words::tenths;

/// Its settings.
pub(super) struct WaveState {
    /// The recording's file, and what was read from it.
    pub(super) path: String,
    loaded: Option<(String, Result<Loudness, String>)>,
    /// The part of it that's cut, seconds.
    from: f64,
    to: f64,
    radial: bool,
    width: f64,
    height: f64,
    diameter: f64,
    ring: f64,
    bars: u32,
    gamma: f64,
    qr: String,
}

impl Default for WaveState {
    fn default() -> Self {
        Self {
            path: String::new(),
            loaded: None,
            from: 0.0,
            to: 0.0,
            radial: false,
            width: 200.0,
            height: 60.0,
            diameter: 120.0,
            ring: 50.0,
            bars: 60,
            gamma: 0.7,
            qr: String::new(),
        }
    }
}

impl WaveState {
    pub(super) fn key(&self) -> String {
        let shape = (self.width, self.height, self.diameter, self.ring);
        let sound = (self.from, self.to, self.bars, self.gamma);
        let read = self.loaded.is_some();
        format!(
            "{:?}",
            (&self.path, read, sound, self.radial, shape, &self.qr)
        )
    }

    /// How long the recording is, seconds.
    fn length(&self) -> f64 {
        match &self.loaded {
            Some((_, Ok(l))) => l.seconds(),
            _ => 0.0,
        }
    }
}

impl App {
    pub(super) fn wave_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.wave;
        let browse = file_row(
            ui,
            (
                "Recording",
                "M4A, Opus, MP3 or WAV",
                "A voice memo, a song or a message; you can also drop one on the window",
            ),
            &mut s.path,
        );
        let length = s.length();
        ui.section("The sound", true, |ui| {
            if length > 0.0 {
                let (from, to) = (
                    ("From", "Where in the recording it starts"),
                    ("To", "Where it ends"),
                );
                amount(ui, from, &mut s.from, 0.0..=length, (2, " s"));
                amount(ui, to, &mut s.to, 0.0..=length, (2, " s"));
            }
            tally(ui, ("Bars", "How many there are"), &mut s.bars, 8..=400);
            let quiet = (
                "Quiet parts",
                "How loudness becomes height: below 1 lifts the quiet parts, 1 is as it sounds",
            );
            amount(ui, quiet, &mut s.gamma, 0.2..=2.0, (2, ""));
        });
        ui.section("The piece", true, |ui| {
            ui.row("Shape", |ui, _| {
                ui.choose(
                    &mut s.radial,
                    &[
                        (false, None, "In a line", ""),
                        (true, None, "In a ring", ""),
                    ],
                );
            });
            let mm = (1, " mm");
            if s.radial {
                amount(ui, ("Diameter", ""), &mut s.diameter, 40.0..=290.0, mm);
                let ring = ("Ring", "The ring the bars stand on");
                amount(ui, ring, &mut s.ring, 20.0..=200.0, mm);
            } else {
                amount(ui, ("Width", ""), &mut s.width, 40.0..=290.0, mm);
                amount(ui, ("Height", ""), &mut s.height, 15.0..=200.0, mm);
                ui.row("QR link", |ui, id| {
                    ui.field(TextEdit::singleline(&mut s.qr).hint_text("none"))
                        .labelled_by(id)
                        .on_hover_text("A link engraved as a QR code on a plate past the right tab. Test it with your phone first. \"QR Code\" is a registered trademark of DENSO WAVE INCORPORATED");
                });
            }
        });
        if browse {
            self.want_file(Want::Sound);
        }
    }

    /// Reads the recording once its file is chosen: all of it is cut until
    /// a part is.
    pub(super) fn read_recording(&mut self) {
        let s = &mut self.wave;
        let path = s.path.trim().to_owned();
        if path.is_empty() {
            s.loaded = None;
            return;
        }
        if s.loaded.as_ref().is_some_and(|(p, _)| *p == path) {
            return;
        }
        let ext = path.rsplit('.').next().map(str::to_ascii_lowercase);
        let r = io::read_bytes(&path)
            .and_then(|b| ll_io::audio::decode(b, ext.as_deref()).map_err(|e| e.to_string()));
        if let Ok(l) = &r {
            (s.from, s.to) = (0.0, l.seconds());
        }
        s.loaded = Some((path, r));
    }

    pub(super) fn make_wave(&self) -> Result<Made, Not> {
        let s = &self.wave;
        let sound = match &s.loaded {
            Some((_, Ok(l))) => l,
            Some((_, Err(e))) => return Err(e.clone().into()),
            None => {
                return Err(Not::Yet(
                    "Choose a recording, or drop one here: a voice memo, a song or a message.",
                ));
            }
        };
        let p = self.own_profiles()?;
        let to = if s.to > s.from { s.to } else { s.length() };
        let bars = usize::try_from(s.bars).unwrap_or(60);
        let spec = WaveSpec {
            layout: if s.radial {
                Layout::Radial {
                    diameter: um(s.diameter),
                    ring: um(s.ring),
                }
            } else {
                Layout::Linear {
                    width: um(s.width),
                    height: um(s.height),
                }
            },
            bars,
            min_width: p.min_width,
            min_gap: p.min_gap,
            baseline: p.min_width.max(3_000),
            gamma: s.gamma,
        };
        let piece = ll_engine::soundwave::piece(
            &spec,
            &sound.windows(bars, s.from, to),
            p.kerf(),
            (!s.radial).then_some(s.qr.as_str()),
        )?;
        let mut notes = vec![format!(
            "{} bars, {} × {} mm: {:.1} s of the recording's {:.1} s.",
            piece.wave.bars,
            tenths(piece.size.0),
            tenths(piece.size.1),
            to - s.from,
            s.length()
        )];
        notes.extend(piece.wave.notes);
        // Named after the recording.
        let of = io::stem(std::path::Path::new(s.path.trim()));
        Ok(Made {
            title: format!("Sound wave {of}"),
            things: vec![Thing::cut(&piece.doc, "", self.wood_color(&self.material))],
            sheets: vec![("soundwave.svg".to_owned(), piece.doc)],
            notes,
            ..Made::default()
        })
    }
}
