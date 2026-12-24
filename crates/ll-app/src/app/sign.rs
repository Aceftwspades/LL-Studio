//! The name-sign window (PLAN §4a): words on a plate, stencil-cut or
//! engraved, previewed and exported.

use super::App;
use super::inlay::{paint_doc, span_of};
use crate::io;
use eframe::egui;
use ll_engine::pipeline::ProfilesIn;

/// A built sign: its document and lines, or why not.
type Made = Result<(ll_export::svg::write::Document, Vec<String>), String>;

/// The window's settings.
pub(super) struct SignState {
    pub(super) open: bool,
    text: String,
    cap: f64,
    cut: bool,
    message: String,
    made: Option<(String, Made)>,
}

impl Default for SignState {
    fn default() -> Self {
        Self {
            open: false,
            text: "The Robinsons".to_owned(),
            cap: 40.0,
            cut: true,
            message: String::new(),
            made: None,
        }
    }
}

impl App {
    pub(super) fn sign_window(&mut self, ctx: &egui::Context) {
        if !self.sign.open {
            return;
        }
        let s = &self.sign;
        let key = format!(
            "{}|{}|{}|{}|{}",
            s.text,
            s.cap,
            s.cut,
            self.material,
            self.thickness()
        );
        if self.sign.made.as_ref().is_none_or(|(k, _)| *k != key) {
            let r = self
                .profiles
                .as_ref()
                .and_then(|b| b.material(&self.material))
                .ok_or_else(|| "no wood profile".to_owned())
                .and_then(|m| {
                    let p = ProfilesIn::new(m, self.thickness());
                    #[expect(clippy::cast_possible_truncation, reason = "capitals in µm")]
                    let cap = (s.cap * 1_000.0).round() as i32;
                    if s.text.trim().is_empty() {
                        return Err("Type the words for the sign.".to_owned());
                    }
                    ll_engine::sign::piece(&s.text, cap, s.cut, &p, super::STOCK)
                });
            self.sign.made = Some((key, r));
        }
        let mut open = true;
        let mut export = false;
        egui::Window::new("Name sign")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(250.0);
                        let s = &mut self.sign;
                        ui.horizontal(|ui| {
                            let l = ui.label("Words").id;
                            ui.add(egui::TextEdit::singleline(&mut s.text).desired_width(170.0))
                                .labelled_by(l);
                        });
                        ui.horizontal(|ui| {
                            let l = ui.label("Capitals").id;
                            ui.add(
                                egui::DragValue::new(&mut s.cap)
                                    .range(10.0..=120.0)
                                    .suffix(" mm"),
                            )
                            .labelled_by(l)
                            .on_hover_text("How tall the capital letters are");
                        });
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.cut, true, "Cut through")
                                .on_hover_text(
                                    "Stencil letters: a bridge holds the middle of each O, B, e …",
                                );
                            ui.selectable_value(&mut s.cut, false, "Engraved");
                        });
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(
                                matches!(s.made, Some((_, Ok(_)))),
                                egui::Button::new("Export"),
                            )
                            .on_hover_text(
                                "Write sign.svg to a folder of its own in the LL Studio folder",
                            )
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match &self.sign.made {
                        Some((_, Ok((doc, lines)))) => {
                            paint_doc(ui, doc, "", span_of(doc));
                            for l in lines {
                                ui.label(l);
                            }
                        }
                        Some((_, Err(e))) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        None => {}
                    });
                });
            });
        if export && let Some((_, Ok((doc, _)))) = &self.sign.made {
            // Named after its words, so each sign keeps its own files.
            let words: Vec<&str> = self.sign.text.split_whitespace().collect();
            let mut out = io::export_for(&self.export_dir, &format!("Sign {}", words.join(" ")));
            let mut failed = None;
            for (suffix, d) in ll_export::adapter::files(doc, self.software) {
                let file = if suffix.is_empty() {
                    "sign.svg".to_owned()
                } else {
                    format!("sign_{suffix}.svg")
                };
                if let Err(e) = io::export_sheet(&mut out, &file, &d) {
                    failed = Some(e);
                    break;
                }
            }
            self.sign.message = failed.unwrap_or_else(|| io::finished(out, "Wrote sign.svg"));
        }
        self.sign.open = open;
    }
}
