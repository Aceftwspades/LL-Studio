//! The sound-wave window (PLAN §4a, M2p): a voice memo or song as bars on
//! a baseline or round a ring, previewed and exported.

use super::App;
use super::document::{Want, browse_button, path_width};
use super::inlay::{paint_doc, span_of};
use crate::io;
use eframe::egui;
use ll_engine::pipeline::ProfilesIn;
use ll_gen::soundwave::{Layout, WaveSpec};
use ll_io::audio::Loudness;

/// The window's settings, mm and s.
pub(super) struct WaveState {
    pub(super) open: bool,
    pub(super) path: String,
    /// The decoded recording, and the path it came from.
    loaded: Option<(String, Result<Loudness, String>)>,
    from: f64,
    to: f64,
    radial: bool,
    width: f64,
    height: f64,
    diameter: f64,
    ring: f64,
    bars: usize,
    gamma: f64,
    qr: String,
    message: String,
}

impl Default for WaveState {
    fn default() -> Self {
        Self {
            open: false,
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
            message: String::new(),
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a piece's size in µm")]
fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

impl App {
    fn wave_piece(&self, l: &Loudness) -> Result<ll_engine::soundwave::Piece, String> {
        let s = &self.wave;
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .ok_or("no wood profile")?;
        let p = ProfilesIn::new(m, self.thickness());
        let to = if s.to > s.from { s.to } else { l.seconds() };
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
            bars: s.bars,
            min_width: p.min_width,
            min_gap: p.min_gap,
            baseline: p.min_width.max(3_000),
            gamma: s.gamma,
        };
        ll_engine::soundwave::piece(
            &spec,
            &l.windows(s.bars, s.from, to),
            p.kerf(),
            (!s.radial).then_some(s.qr.as_str()),
        )
    }

    pub(super) fn wave_window(&mut self, ctx: &egui::Context) {
        if !self.wave.open {
            return;
        }
        // A recording dropped on the window.
        if let Some(p) = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| {
                    p.extension().is_some_and(|e| {
                        ["m4a", "mp4", "aac", "opus", "ogg", "mp3", "wav"]
                            .contains(&e.to_ascii_lowercase().to_str().unwrap_or(""))
                    })
                })
        }) {
            self.wave.path = p.display().to_string();
        }
        let path = self.wave.path.trim().to_owned();
        if !path.is_empty() && self.wave.loaded.as_ref().is_none_or(|(p, _)| *p != path) {
            let ext = path.rsplit('.').next().map(str::to_ascii_lowercase);
            let r = io::read_bytes(&path)
                .and_then(|b| ll_io::audio::decode(b, ext.as_deref()).map_err(|e| e.to_string()));
            if let Ok(l) = &r {
                (self.wave.from, self.wave.to) = (0.0, l.seconds());
            }
            self.wave.loaded = Some((path, r));
        }
        let made = match &self.wave.loaded {
            Some((_, Ok(l))) => Some(self.wave_piece(l)),
            Some((_, Err(e))) => Some(Err(e.clone())),
            None => None,
        };
        let length = match &self.wave.loaded {
            Some((_, Ok(l))) => l.seconds(),
            _ => 0.0,
        };
        let mut open = true;
        let mut export = false;
        let mut browse = false;
        egui::Window::new("Sound wave")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        let s = &mut self.wave;
                        ui.horizontal(|ui| {
                            let l = ui.label("Recording").id;
                            ui.add(
                                egui::TextEdit::singleline(&mut s.path)
                                    .hint_text("M4A, Opus, MP3 or WAV, or drop one here")
                                    .desired_width(path_width(180.0)),
                            )
                            .labelled_by(l);
                            browse = browse_button(ui);
                        });
                        let secs = |ui: &mut egui::Ui, label: &str, v: &mut f64| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(
                                    egui::DragValue::new(v)
                                        .range(0.0..=length.max(0.01))
                                        .speed(0.05)
                                        .suffix(" s"),
                                )
                                .labelled_by(l);
                            });
                        };
                        secs(ui, "From", &mut s.from);
                        secs(ui, "To", &mut s.to);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.radial, false, "Linear");
                            ui.selectable_value(&mut s.radial, true, "Radial");
                        });
                        let num = |ui: &mut egui::Ui, label: &str, v: &mut f64, r: (f64, f64)| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::DragValue::new(v).range(r.0..=r.1).suffix(" mm"))
                                    .labelled_by(l);
                            });
                        };
                        if s.radial {
                            num(ui, "Diameter", &mut s.diameter, (40.0, 290.0));
                            num(ui, "Ring", &mut s.ring, (20.0, 200.0));
                        } else {
                            num(ui, "Width", &mut s.width, (40.0, 290.0));
                            num(ui, "Height", &mut s.height, (15.0, 200.0));
                        }
                        ui.horizontal(|ui| {
                            let l = ui.label("Bars").id;
                            ui.add(egui::DragValue::new(&mut s.bars).range(8..=400))
                                .labelled_by(l);
                        });
                        ui.horizontal(|ui| {
                            let l = ui.label("Gamma").id;
                            ui.add(
                                egui::DragValue::new(&mut s.gamma)
                                    .range(0.2..=2.0)
                                    .speed(0.01),
                            )
                            .labelled_by(l)
                            .on_hover_text("Below 1 lifts the quiet parts; 1 is true loudness");
                        });
                        if !s.radial {
                            ui.horizontal(|ui| {
                                let l = ui.label("QR link").id;
                                ui.add(egui::TextEdit::singleline(&mut s.qr).hint_text("optional").desired_width(170.0))
                                    .labelled_by(l)
                                    .on_hover_text("A link engraved as a QR code on a plate past the right tab. Test it with your phone first; \"QR Code\" is a registered trademark of DENSO WAVE INCORPORATED");
                            });
                        }
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(matches!(made, Some(Ok(_))), egui::Button::new("Export"))
                            .on_hover_text("Write soundwave.svg to a folder of its own in the LL Studio folder")
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match &made {
                        Some(Ok(p)) => {
                            paint_doc(ui, &p.doc, "", span_of(&p.doc));
                            ui.label(format!(
                                "{} bars, {} × {} mm, {:.1} s of {length:.1} s.",
                                p.wave.bars,
                                ll_export::svg::write::mm(p.size.0),
                                ll_export::svg::write::mm(p.size.1),
                                (self.wave.to - self.wave.from).max(0.0)
                            ));
                            for n in &p.wave.notes {
                                ui.label(n);
                            }
                        }
                        Some(Err(e)) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        None => {
                            ui.label("Choose a recording: a voice memo, a song or a message.");
                        }
                    });
                });
            });
        if export && let Some(Ok(p)) = &made {
            // Named after the recording.
            let from = io::stem(std::path::Path::new(self.wave.path.trim()));
            let mut out = io::export_for(&self.export_dir, &format!("Sound wave {from}"));
            let mut n = 0;
            let mut failed = None;
            for (suffix, d) in ll_export::adapter::files(&p.doc, self.software) {
                let file = if suffix.is_empty() {
                    "soundwave.svg".to_owned()
                } else {
                    format!("soundwave_{suffix}.svg")
                };
                if let Err(e) = io::export_sheet(&mut out, &file, &d) {
                    failed = Some(e);
                    break;
                }
                n += 1;
            }
            self.wave.message = failed.unwrap_or_else(|| {
                let what = if n > 1 {
                    format!("Wrote {n} files")
                } else {
                    "Wrote soundwave.svg".to_owned()
                };
                io::finished(out, &what)
            });
        }
        self.wave.open = open;
        if browse {
            self.want = Some(Want::Sound);
        }
    }
}
