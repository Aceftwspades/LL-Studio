//! The Subject window (PLAN M9's subject segmentation): click on a
//! photo's subject to pick it out, so the photo stack brings it forward
//! and sets the rest back (`ll_gen::photo::with_subject`). MobileSAM,
//! which comes with the install, does the picking on this computer
//! (`ll_io::segment`): the picture is read once, on a worker thread, and
//! each click then answers at once. It opens with the model's first
//! guess, the middle of what's nearest by the depth model when that's
//! there too, or the picture's centre.

use super::App;
use crate::io;
use eframe::egui;
use ll_io::segment::{self, Click};
use std::sync::{Arc, Mutex};

/// The longest side of the picture shown in the window, pixels.
const PREVIEW: usize = 640;

/// What the worker thread hands back once the picture is read.
struct Ready {
    model: segment::Model,
    picture: segment::Embedding,
    guess: Click,
    /// The picture at preview size: width, height, pixels.
    preview: (usize, usize, Vec<egui::Color32>),
}

/// The window's state while it's open.
pub(super) struct Picker {
    /// The photo it's for.
    path: String,
    worker: Arc<Mutex<Option<Result<Ready, String>>>>,
    ready: Option<Ready>,
    photo: Option<egui::TextureHandle>,
    overlay: Option<egui::TextureHandle>,
    clicks: Vec<Click>,
    /// The chance each cell is the subject: width, height, cells.
    mask: Option<(usize, usize, Vec<f64>)>,
    error: String,
}

impl Picker {
    /// Starts reading the photo at `path` on a worker thread.
    pub(super) fn open(ctx: &egui::Context, path: &str) -> Self {
        let worker = Arc::new(Mutex::new(None));
        let (slot, ctx2, p) = (Arc::clone(&worker), ctx.clone(), path.to_owned());
        std::thread::spawn(move || {
            let got = read(&p);
            if let Ok(mut s) = slot.lock() {
                *s = Some(got);
            }
            ctx2.request_repaint();
        });
        Self {
            path: path.to_owned(),
            worker,
            ready: None,
            photo: None,
            overlay: None,
            clicks: Vec::new(),
            mask: None,
            error: String::new(),
        }
    }

    /// The subject the clicks pick out, again, and its picture over the
    /// photo.
    fn remask(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.ready else {
            return;
        };
        if self.clicks.is_empty() {
            self.mask = None;
            self.overlay = None;
            return;
        }
        match r.model.mask(&r.picture, &self.clicks) {
            Ok(m) => {
                self.overlay = Some(ctx.load_texture(
                    "subject-mask",
                    overlay(&m),
                    egui::TextureOptions::LINEAR,
                ));
                self.mask = Some(m);
                self.error.clear();
            }
            Err(e) => self.error = e,
        }
    }
}

/// Loads the models and reads the picture (the slow part).
fn read(path: &str) -> Result<Ready, String> {
    let places = segment::default_locations();
    let file = ll_io::depth::find(&places).ok_or_else(|| {
        format!(
            "Picking the subject needs the segmentation model ({}), which comes with the install, and it wasn't found beside LL Studio. Reinstall, or put the file in {}.",
            segment::MODEL_FILE,
            places
                .last()
                .and_then(|p| p.parent())
                .map_or_else(|| "the models folder".to_owned(), |p| p.display().to_string())
        )
    })?;
    let model = segment::Model::load(&file)?;
    let bytes = io::read_bytes(path)?;
    let (w, h, px) = ll_io::photo::rgb(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let picture = model.embed(w, h, &px)?;
    // The first guess: from the depth, if its model is there too.
    let guess = ll_io::depth::find(&ll_io::depth::default_locations())
        .and_then(|f| ll_io::depth::Model::load(&f).ok())
        .and_then(|d| d.depth(w, h, &px).ok())
        .map_or_else(
            || segment::first_guess(None),
            |(n, d)| segment::first_guess(Some((n, &d))),
        );
    Ok(Ready {
        model,
        picture,
        guess,
        preview: preview(w, h, &px),
    })
}

/// `rgb` (`w` × `h`) shrunk so its longer side is at most [`PREVIEW`],
/// each pixel the nearest.
fn preview(w: usize, h: usize, rgb: &[[u8; 3]]) -> (usize, usize, Vec<egui::Color32>) {
    let long = w.max(h);
    let (pw, ph) = if long <= PREVIEW {
        (w, h)
    } else {
        ((w * PREVIEW / long).max(1), (h * PREVIEW / long).max(1))
    };
    let mut out = Vec::with_capacity(pw * ph);
    for j in 0..ph {
        for i in 0..pw {
            let p = rgb[(j * h / ph) * w + i * w / pw];
            out.push(egui::Color32::from_rgb(p[0], p[1], p[2]));
        }
    }
    (pw, ph, out)
}

/// The mask as a picture laid over the photo: what isn't the subject
/// dimmed, the subject left clear.
fn overlay((w, h, m): &(usize, usize, Vec<f64>)) -> egui::ColorImage {
    let px = m
        .iter()
        .map(|&p| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0–170"
            )]
            let a = ((1.0 - p.clamp(0.0, 1.0)) * 170.0).round() as u8;
            egui::Color32::from_black_alpha(a)
        })
        .collect();
    egui::ColorImage::new([*w, *h], px)
}

impl App {
    /// Opens the Subject window for the New piece window's photo.
    pub(super) fn pick_subject(&mut self, ctx: &egui::Context) {
        let path = self.new_photo_path.trim().to_owned();
        if path.is_empty() {
            self.message = "Type or drop the path of a .png or .jpg photo first.".to_owned();
            return;
        }
        self.message.clear();
        self.picker = Some(Picker::open(ctx, &path));
    }

    pub(super) fn subject_window(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.picker.take() else {
            return;
        };
        // The worker's answer, once.
        if p.ready.is_none() && p.error.is_empty() {
            let got = p.worker.lock().ok().and_then(|mut s| s.take());
            match got {
                Some(Ok(r)) => {
                    let (w, h, px) = &r.preview;
                    p.photo = Some(ctx.load_texture(
                        "subject-photo",
                        egui::ColorImage::new([*w, *h], px.clone()),
                        egui::TextureOptions::LINEAR,
                    ));
                    p.clicks = vec![r.guess];
                    p.ready = Some(r);
                    p.remask(ctx);
                }
                Some(Err(e)) => p.error = e,
                None => {}
            }
        }
        let mut open = true;
        let mut done: Option<bool> = None;
        egui::Window::new("Subject")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label("Click the subject; click again to add more of it. Right-click (or Shift-click) what isn't part of it. The subject comes forward onto the front layers and the rest is set back.");
                ui.add_space(4.0);
                match (&p.photo, &p.ready) {
                    (Some(tex), Some(r)) => {
                        let (w, h, _) = &r.preview;
                        let avail = ui.available_width().clamp(240.0, 720.0);
                        #[expect(clippy::cast_precision_loss, reason = "a picture's sides")]
                        let size = egui::vec2(avail, avail * *h as f32 / *w as f32);
                        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                        let painter = ui.painter_at(rect);
                        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
                        if let Some(o) = &p.overlay {
                            painter.image(o.id(), rect, uv, egui::Color32::WHITE);
                        }
                        for c in &p.clicks {
                            #[expect(clippy::cast_possible_truncation, reason = "screen points")]
                            let at = rect.min + egui::vec2(c.u as f32 * rect.width(), c.v as f32 * rect.height());
                            let fill = if c.subject {
                                egui::Color32::from_rgb(60, 200, 90)
                            } else {
                                egui::Color32::from_rgb(220, 70, 60)
                            };
                            painter.circle(at, 5.0, fill, egui::Stroke::new(1.5, egui::Color32::WHITE));
                        }
                        let shift = ui.input(|i| i.modifiers.shift);
                        let clicked = if resp.secondary_clicked() {
                            Some(false)
                        } else if resp.clicked() {
                            Some(!shift)
                        } else {
                            None
                        };
                        if let (Some(subject), Some(pos)) = (clicked, resp.interact_pointer_pos()) {
                            let u = f64::from((pos.x - rect.min.x) / rect.width());
                            let v = f64::from((pos.y - rect.min.y) / rect.height());
                            p.clicks.push(Click {
                                u: u.clamp(0.0, 1.0),
                                v: v.clamp(0.0, 1.0),
                                subject,
                            });
                            p.remask(ctx);
                        }
                    }
                    _ if p.error.is_empty() => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Reading the picture… (a few seconds)");
                        });
                    }
                    _ => {}
                }
                if !p.error.is_empty() {
                    ui.colored_label(ui.visuals().warn_fg_color, &p.error);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let ready = p.ready.is_some();
                    if ui
                        .add_enabled(ready && !p.clicks.is_empty(), egui::Button::new("Undo click"))
                        .clicked()
                    {
                        p.clicks.pop();
                        p.remask(ctx);
                    }
                    if ui
                        .add_enabled(ready, egui::Button::new("First guess"))
                        .on_hover_text("Start again from the model's own guess: the middle of what's nearest")
                        .clicked()
                    {
                        p.clicks = p.ready.as_ref().map(|r| vec![r.guess]).unwrap_or_default();
                        p.remask(ctx);
                    }
                    if ui
                        .add_enabled(p.mask.is_some(), egui::Button::new("Use this subject"))
                        .clicked()
                    {
                        done = Some(true);
                    }
                    if ui
                        .button("No subject")
                        .on_hover_text("Cut the photo by its light and shade (or depth) alone")
                        .clicked()
                    {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) => {
                self.new_subject = p.mask.take().and_then(|(w, h, v)| {
                    ll_gen::topo::Heights::from_levels(w, h, v, ll_gen::photo::PHOTO_MAX)
                        .map(|m| (p.path.clone(), Arc::new(m)))
                });
            }
            Some(false) => self.new_subject = None,
            None if open => self.picker = Some(p),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_shrunk_and_the_overlay_dims_the_rest() {
        let px = vec![[10, 20, 30]; 1280 * 960];
        let (w, h, v) = preview(1280, 960, &px);
        assert_eq!((w, h, v.len()), (640, 480, 640 * 480));
        assert_eq!(v[0], egui::Color32::from_rgb(10, 20, 30));
        let (w, h, _) = preview(3, 2, &px[..6]);
        assert_eq!((w, h), (3, 2));
        let o = overlay(&(2, 1, vec![1.0, 0.0]));
        assert_eq!(o.pixels[0].a(), 0);
        assert_eq!(o.pixels[1].a(), 170);
    }
}
