//! The Subject window (PLAN M9's subject segmentation): click on a
//! photo's subject to pick it out, so the photo stack brings it forward
//! and sets the rest back (`ll_gen::photo::with_subject`). MobileSAM,
//! which comes with the install, does the picking on this computer
//! (`ll_io::segment`): the picture is read once, on a worker thread, and
//! each click then answers at once. It opens with the model's first
//! guess, the middle of what's nearest by the depth model when that's
//! there too, or the picture's centre.

use super::App;
use super::window::Window;
use crate::controls::{Controls, Primary, Tone};
use crate::icon::Icon;
use crate::io;
use crate::theme::colors;
use eframe::egui;
use egui::{Align, Button, Color32, Layout, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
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

    /// Takes the worker's answer when it comes.
    fn take_answer(&mut self, ctx: &egui::Context) {
        if self.ready.is_some() || !self.error.is_empty() {
            return;
        }
        let got = self.worker.lock().ok().and_then(|mut s| s.take());
        match got {
            Some(Ok(r)) => {
                let (w, h, px) = &r.preview;
                self.photo = Some(ctx.load_texture(
                    "subject-photo",
                    egui::ColorImage::new([*w, *h], px.clone()),
                    egui::TextureOptions::LINEAR,
                ));
                self.clicks = vec![r.guess];
                self.ready = Some(r);
                self.remask(ctx);
            }
            Some(Err(e)) => self.error = e,
            None => {}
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
    pub(super) fn pick_subject(&mut self) {
        let path = self.new_photo_path.trim().to_owned();
        if path.is_empty() {
            self.new_problem = "Choose a photo first, or drop one on the window.".to_owned();
            return;
        }
        self.new_problem.clear();
        self.picker = Some(Picker::open(&self.ctx, &path));
        self.open_window(Window::Subject);
    }

    pub(super) fn subject_body(&mut self, ui: &mut Ui) {
        let Some(p) = &mut self.picker else {
            return;
        };
        p.take_answer(ui.ctx());
        ui.label("Click the subject, and again to add more of it. Right-click (or Shift-click) what isn't part of it. The subject comes forward onto the front layers and the rest is set back.");
        ui.add_space(4.0);
        if !p.error.is_empty() {
            ui.notice(Tone::Warning, p.error.as_str());
        }
        let (Some(photo), Some(r)) = (&p.photo, &p.ready) else {
            if p.error.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the picture (a few seconds)…");
                });
            }
            return;
        };
        let (w, h, _) = &r.preview;
        // The whole picture, however tall it is.
        #[expect(clippy::cast_precision_loss, reason = "a picture's sides")]
        let (w, h) = (*w as f32, *h as f32);
        let most = vec2(
            ui.available_width(),
            (ui.ctx().content_rect().height() - 260.0).max(200.0),
        );
        let size = vec2(w, h) * (most.x / w).min(most.y / h);
        let (rect, resp) = ui
            .vertical_centered(|ui| ui.allocate_exact_size(size, Sense::click()))
            .inner;
        let painter = ui.painter_at(rect);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        for t in [Some(photo), p.overlay.as_ref()].into_iter().flatten() {
            painter.image(t.id(), rect, whole, Color32::WHITE);
        }
        let c = colors(ui);
        for k in &p.clicks {
            #[expect(clippy::cast_possible_truncation, reason = "a share of the picture")]
            let at = rect.min + vec2(k.u as f32, k.v as f32) * rect.size();
            // A tick on what's in, a cross on what isn't: not told by
            // their colours alone.
            let (ink, icon) = if k.subject {
                (c.ok, Icon::CHECK)
            } else {
                (c.error, Icon::X)
            };
            painter.circle(at, 9.0, ink, Stroke::new(1.5, Color32::WHITE));
            let spot = Rect::from_center_size(at, Vec2::splat(12.0));
            icon.paint(&painter, spot, Color32::WHITE);
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let clicked = if resp.secondary_clicked() {
            Some(false)
        } else {
            resp.clicked().then_some(!shift)
        };
        if let (Some(subject), Some(pos)) = (clicked, resp.interact_pointer_pos()) {
            let at = (pos - rect.min) / rect.size();
            p.clicks.push(Click {
                u: f64::from(at.x.clamp(0.0, 1.0)),
                v: f64::from(at.y.clamp(0.0, 1.0)),
                subject,
            });
            p.remask(ui.ctx());
        }
    }

    pub(super) fn subject_foot(&mut self, ui: &mut Ui) {
        let Some(p) = &mut self.picker else {
            return;
        };
        let ready = p.ready.is_some();
        let mut done = None;
        if ui
            .add_enabled(p.mask.is_some(), Primary("Use this subject"))
            .clicked()
        {
            let m = p.mask.take().and_then(|(w, h, v)| {
                ll_gen::topo::Heights::from_levels(w, h, v, ll_gen::photo::PHOTO_MAX)
            });
            done = Some(m.map(|m| (p.path.clone(), Arc::new(m))));
        }
        if ui
            .button("No subject")
            .on_hover_text("Cut the photo by its light and shade (or depth) alone")
            .clicked()
        {
            done = Some(None);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(ready, Button::new("First guess"))
                .on_hover_text(
                    "Start again from the model's own guess: the middle of what's nearest",
                )
                .clicked()
            {
                p.clicks = p.ready.as_ref().map(|r| vec![r.guess]).unwrap_or_default();
                p.remask(ui.ctx());
            }
            if ui
                .add_enabled(ready && !p.clicks.is_empty(), Button::new("Undo click"))
                .clicked()
            {
                p.clicks.pop();
                p.remask(ui.ctx());
            }
        });
        if let Some(subject) = done {
            self.new_subject = subject;
            self.close_window();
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
