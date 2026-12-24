//! Small pictures of pieces (UI_DESIGN §3.5, §4.2): of each style in the
//! New piece window, and of your projects and the samples on Home. They're
//! made from the pieces themselves, evaluated and drawn as the Stack view
//! does it, on threads of their own; then kept in the user's folder for
//! such things ([`ll_io::shelf`]), so each is made once.
//!
//! A picture's name there is a digest of the project it shows, everything
//! that decides how a piece is worked out, and [`LOOK`]: whatever changes
//! makes another picture, and nothing here can show an old one for new.

use super::front::{self, Front};
use super::{Style, made_document, new_document, stain_for, um};
use crate::icon::Icon;
use crate::io;
use crate::theme::{colors, over};
use eframe::egui;
use eframe::egui_wgpu::wgpu;
use egui::{Color32, Rect, Vec2, pos2};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn, Up};
use ll_gen::recipe::Wood;
use ll_mesh::Mesh2D;
use ll_model::project::{Document, Outline, Piece, Project};
use ll_model::recipe::Recipe;
use ll_model::words::{count, tenths};
use ll_render::flat::{Flat, Look};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// A picture's sides, px: enough for a card on a sharp screen.
const SIDE: u32 = 400;
/// It's drawn this many times larger, then averaged down.
const FINE: u32 = 2;
/// How pictures are drawn: another number, and they're all made again.
const LOOK: &[u8] = b"1";
/// What a style's picture shows: layers, and mm across.
const STYLE: (u32, i32) = (5, 260);
/// The PNG text that says what the piece is.
const ABOUT: &str = "Description";
/// Textures made in one frame, so a window full of new ones doesn't stall.
const A_FRAME: usize = 6;

/// What there's a picture of.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Of {
    /// A style, by its id.
    Style(&'static str),
    /// One of Home's samples.
    Sample(usize),
    /// A project file.
    File(PathBuf),
}

/// A picture: straight RGBA, [`SIDE`] pixels square, and what the piece is
/// in a few words ("7 layers, 260 mm").
#[derive(Clone, Debug, PartialEq, Eq)]
struct Picture {
    rgba: Vec<u8>,
    about: String,
}

/// A picture asked for: `at` tells one state of a file from the next.
#[derive(Clone, Debug)]
struct Order {
    of: Of,
    at: u64,
}

/// What came of one: `None` if there's nothing to show.
struct Made {
    order: Order,
    picture: Option<Picture>,
}

/// The orders waiting. What was asked for last comes first (it's what's on
/// the screen now); within a frame, the first asked for.
#[derive(Default)]
struct Orders {
    asked: BTreeMap<(Reverse<u64>, u64), Order>,
    /// Those nobody's waiting for yet.
    quiet: VecDeque<Order>,
    /// Being made.
    busy: BTreeSet<(Of, u64)>,
    closed: bool,
}

impl Orders {
    /// The next one to make; the quiet ones only for whoever does those.
    fn next(&mut self, quiet: bool) -> Option<Order> {
        loop {
            let order = match self.asked.pop_first() {
                Some((_, o)) => o,
                None if quiet => self.quiet.pop_front()?,
                None => return None,
            };
            // Somebody's on it already: that one will do for both.
            if self.busy.insert((order.of.clone(), order.at)) {
                return Some(order);
            }
        }
    }
}

type Desk = Arc<(Mutex<Orders>, Condvar)>;

fn open(desk: &Mutex<Orders>) -> MutexGuard<'_, Orders> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the makers draw with.
#[derive(Clone)]
struct Kit {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// One set of pipelines between them: drawing takes no time beside
    /// working the piece out.
    flat: Arc<Mutex<Option<Flat>>>,
    shelf: Option<ll_io::shelf::Shelf>,
    /// What each sample is.
    samples: Arc<[Document]>,
}

/// The pictures there are, and the makers of the rest. (Without a GPU to
/// draw on there are no makers, and every card keeps its plain face.)
pub(super) struct Pictures {
    desk: Option<Desk>,
    made: Option<Receiver<Made>>,
    have: BTreeMap<Of, Have>,
    /// Frames, and orders in this one.
    frame: u64,
    asked: u64,
    /// Textures made in this frame.
    fresh: usize,
}

/// What's known of one picture.
#[derive(Default)]
struct Have {
    /// The state of the file it was last asked for in.
    at: Option<u64>,
    picture: Option<Picture>,
    /// It couldn't be made.
    failed: bool,
    /// Its texture, and how many pixels that is across.
    texture: Option<(egui::TextureHandle, u32)>,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        if let Some(desk) = &self.desk {
            open(&desk.0).closed = true;
            desk.1.notify_all();
        }
    }
}

impl Pictures {
    /// No makers: nothing to draw with.
    pub(super) fn none() -> Self {
        Self {
            desk: None,
            made: None,
            have: BTreeMap::new(),
            frame: 0,
            asked: 0,
            fresh: 0,
        }
    }

    /// Makers on `rs`'s GPU. The first of them goes on to make every
    /// style's picture, so they're there when the New piece window opens.
    pub(super) fn new(
        rs: &eframe::egui_wgpu::RenderState,
        ctx: &egui::Context,
        samples: Vec<Document>,
    ) -> Self {
        let kit = Kit {
            device: rs.device.clone(),
            queue: rs.queue.clone(),
            flat: Arc::default(),
            shelf: io::picture_shelf(),
            samples: samples.into(),
        };
        let makers = io::cores().div_ceil(3).clamp(1, 4);
        let ctx = ctx.clone();
        let quiet = Style::ALL.map(|s| Order {
            of: Of::Style(s.id()),
            at: 0,
        });
        Self::start(&kit, makers, quiet.into(), move || ctx.request_repaint())
    }

    /// `makers` threads, `quiet` for the first of them to get on with, and
    /// `wake` called when there's something new to show.
    fn start(
        kit: &Kit,
        makers: usize,
        quiet: VecDeque<Order>,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        let desk = Desk::default();
        open(&desk.0).quiet = quiet;
        let (tx, rx) = channel();
        for k in 0..makers {
            let (desk, kit, tx, wake) = (Arc::clone(&desk), kit.clone(), tx.clone(), wake.clone());
            std::thread::spawn(move || work(&desk, &kit, k == 0, &tx, &wake));
        }
        let mut all = Self::none();
        (all.desk, all.made) = (Some(desk), Some(rx));
        all
    }

    /// Takes in what's been made since the last frame.
    pub(super) fn poll(&mut self) {
        self.frame += 1;
        (self.asked, self.fresh) = (0, 0);
        let Some(made) = &self.made else {
            return;
        };
        for m in made.try_iter() {
            let have = self.have.entry(m.order.of).or_default();
            // A file saved again while its picture was being made: that
            // one's still better than none, but not than the next.
            let late = *have.at.get_or_insert(m.order.at) != m.order.at;
            if late && have.picture.is_some() {
                continue;
            }
            have.failed = m.picture.is_none();
            if m.picture.is_some() {
                have.picture = m.picture;
                have.texture = None;
            }
        }
    }

    /// Asks for the picture of `of` as it is `at` that time, unless it's
    /// here or on its way.
    fn want(&mut self, of: &Of, at: u64) {
        let Some(desk) = &self.desk else {
            return;
        };
        let have = self.have.entry(of.clone()).or_default();
        if have.at == Some(at) {
            return;
        }
        have.at = Some(at);
        self.asked += 1;
        let order = Order { of: of.clone(), at };
        let mut orders = open(&desk.0);
        orders
            .asked
            .insert((Reverse(self.frame), self.asked), order);
        drop(orders);
        desk.1.notify_all();
    }

    /// What the piece is in a few words, once its picture is here.
    pub(super) fn about(&self, of: &Of) -> Option<&str> {
        let p = self.have.get(of)?.picture.as_ref()?;
        Some(&p.about)
    }

    /// Paints the picture of `of` in the largest square in `rect`, and asks
    /// for it if it isn't here. `at` is when the file was last written.
    pub(super) fn show(&mut self, ui: &egui::Ui, of: &Of, at: u64, rect: Rect) {
        self.want(of, at);
        let square =
            Rect::from_center_size(rect.center(), Vec2::splat(rect.width().min(rect.height())));
        let px = pixels(square.width() * ui.ctx().pixels_per_point());
        let c = colors(ui);
        let painter = ui.painter_at(rect);
        let have = self.have.entry(of.clone()).or_default();
        if let Some(p) = &have.picture {
            let ready = have.texture.as_ref().is_some_and(|t| t.1 == px);
            if !ready && self.fresh < A_FRAME {
                self.fresh += 1;
                let image = fitted(&p.rgba, px);
                let name = format!("{of:?}");
                let t = ui
                    .ctx()
                    .load_texture(name, image, egui::TextureOptions::LINEAR);
                have.texture = Some((t, px));
            } else if !ready {
                ui.ctx().request_repaint();
            }
            if let Some((t, _)) = &have.texture {
                painter.image(t.id(), square, WHOLE, Color32::WHITE);
                return;
            }
        }
        // Not here yet, or not to be had: a plain round.
        let plain = over(c.raised, c.border, 0.14);
        painter.circle_filled(square.center(), square.width() * 0.44, plain);
        if have.failed {
            let icon = Rect::from_center_size(square.center(), Vec2::splat(22.0));
            Icon::WARNING.paint(&painter, icon, c.secondary);
        }
    }
}

/// The whole of a texture.
const WHOLE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1.0, 1.0),
};

/// A picture's side in whole pixels, never more than it was made with.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a card's size in pixels"
)]
fn pixels(side: f32) -> u32 {
    (side.round().max(1.0) as u32).min(SIDE)
}

/// A maker: one picture after another until the window closes.
fn work(desk: &Desk, kit: &Kit, quiet: bool, made: &Sender<Made>, wake: &impl Fn()) {
    let mut tidied = !quiet;
    loop {
        let order = {
            let mut orders = open(&desk.0);
            loop {
                if orders.closed {
                    return;
                }
                if let Some(order) = orders.next(quiet) {
                    break order;
                }
                if !tidied {
                    // Everything's made that was to be: whatever hasn't
                    // been looked at for longest can go.
                    tidied = true;
                    drop(orders);
                    if let Some(shelf) = &kit.shelf {
                        shelf.tidy();
                    }
                    orders = open(&desk.0);
                    continue;
                }
                orders = desk.1.wait(orders).unwrap_or_else(PoisonError::into_inner);
            }
        };
        // A piece that can't be worked out mustn't take its maker along.
        let make = std::panic::AssertUnwindSafe(|| picture(kit, &order.of));
        let picture = std::panic::catch_unwind(make).ok().flatten();
        open(&desk.0).busy.remove(&(order.of.clone(), order.at));
        if made.send(Made { order, picture }).is_err() {
            return;
        }
        wake();
    }
}

/// The picture of `of`: from the shelf if it's there, else made and put
/// there.
fn picture(kit: &Kit, of: &Of) -> Option<Picture> {
    let bytes = match of {
        Of::Style(id) => file_of(&of_style(Style::from_id(id)?))?,
        Of::Sample(k) => file_of(kit.samples.get(*k)?)?,
        Of::File(path) => io::read_bytes(&path.to_string_lossy()).ok()?,
    };
    let engine = ll_engine::fingerprint::fingerprint();
    let name = ll_io::shelf::name(&[LOOK, &engine, &bytes]);
    if let Some(p) = kit.shelf.as_ref().and_then(|s| from_png(&s.get(&name)?)) {
        return Some(p);
    }
    let loaded = ll_io::project_file::from_bytes(&bytes).ok()?;
    let project = &loaded.document.project;
    let picture = Picture {
        rgba: draw(kit, project)?,
        about: in_a_few_words(&project.piece),
    };
    if let (Some(shelf), Some(png)) = (&kit.shelf, to_png(&picture)) {
        shelf.put(&name, &png);
    }
    Some(picture)
}

fn file_of(doc: &Document) -> Option<Vec<u8>> {
    ll_io::project_file::to_bytes(doc, &BTreeMap::new()).ok()
}

/// The piece that shows what `style` looks like.
fn of_style(style: Style) -> Document {
    let layers = style.layers();
    let n = STYLE.0.clamp(*layers.start(), *layers.end());
    let mm = super::new_piece::sizes(style);
    let mm = STYLE.1.clamp(*mm.start(), *mm.end());
    let mut recipe = Recipe::new(style.id(), n, um(mm * 1_000));
    if style == Style::Photo {
        recipe.photo = Some(ll_gen::photo::sample_cat().encode().into());
    }
    made_document(recipe, false, Wood::PLY)
        .unwrap_or_else(|| new_document(n, mm, style, false, Wood::PLY))
}

/// "7 layers, 260 mm".
pub(super) fn in_a_few_words(piece: &Piece) -> String {
    let size = match &piece.outline {
        Outline::Circle { diameter } => tenths(diameter.get()),
        Outline::RoundedRect { w, h, .. } | Outline::Silhouette { w, h, .. } => {
            format!("{} × {}", tenths(w.get()), tenths(h.get()))
        }
    };
    let lit = if piece.make.backlit { ", backlit" } else { "" };
    format!("{}, {size} mm{lit}", count(piece.layers.len(), "layer"))
}

/// The project's piece from the front on a clear ground: straight RGBA,
/// [`SIDE`] square.
#[expect(
    clippy::cast_precision_loss,
    reason = "a picture's pixels and a piece's size in µm"
)]
fn draw(kit: &Kit, project: &Project) -> Option<Vec<u8>> {
    let piece: &Piece = &project.piece;
    let builtins = ll_export::builtins::builtins().ok()?;
    let material = builtins.material(super::DEFAULT_MATERIAL)?;
    let profiles = ProfilesIn::new(material, THICKNESS);
    let mut evaluator = Evaluator::new(1 << 28).with_meshes();
    let e = evaluator.evaluate(piece, &profiles, Lod::Coarse).ok()?;
    let none = Mesh2D {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let outline = if piece.make.backlit {
        ll_engine::scene::outline_shape(piece).map(|o| ll_mesh::triangulate(&o))
    } else {
        None
    };
    let layers = e
        .layers
        .iter()
        .map(|l| l.mesh.as_ref().map_or(&none, Up::mesh));
    let meshes: Vec<&Mesh2D> = core::iter::once(outline.as_ref().unwrap_or(&none))
        .chain(layers)
        .collect();
    let (least, most) = bounds(&meshes)?;
    let size = [most[0] - least[0], most[1] - least[1]];
    let px = SIDE * FINE;
    let across = size[0].max(size[1]).max(1) as f32;
    // Room at the edge for the shadow, which falls to the lower right.
    let scale = px as f32 * 0.88 / across;
    let middle = px as f32 * 0.485;
    let at = [0, 1].map(|k| middle - (least[k] + size[k] / 2) as f32 * scale);
    let n = piece.layers.len();
    let style = project
        .recipe
        .as_ref()
        .and_then(|r| Style::from_id(&r.style));
    let stain = style
        .and_then(stain_for)
        .and_then(|plan| ll_export::assembly::stain_strengths(plan, n))
        .unwrap_or_else(|| vec![0.0; n]);
    let ply = ll_render::wood_tone("ply");
    let tones: Vec<[f32; 3]> = stain
        .into_iter()
        .map(|s| ll_render::stained(ply, s))
        .collect();
    let grains = front::any_grain(n);
    let front = Front {
        outline: 0,
        back: 1,
        tones: &tones,
        grains: &grains,
    };
    let items = front.items(piece.make.backlit, at, |_| true);
    // A deep stack on a small piece would throw its shadow out of the
    // picture.
    let deepest = px as f32 * 0.052 / n.max(3) as f32;
    let look = Look {
        scale,
        pitch: front::pitch(piece, THICKNESS, scale).min(deepest),
        ground: [0.0; 4],
        shade: 0.62,
        grain_along_x: true,
    };
    let (device, queue) = (&kit.device, &kit.queue);
    let mut flat = kit.flat.lock().unwrap_or_else(PoisonError::into_inner);
    let flat = flat.get_or_insert_with(|| Flat::new(device));
    flat.set_meshes(device, &meshes);
    flat.render((device, queue), 0, [px; 2], &items, &look)?;
    let (rgba, size) = flat.read_rgba(device, queue, 0)?;
    Some(ll_render::downsample(&straight(&rgba), size, FINE).0)
}

/// The stock a picture's piece is cut from, µm.
const THICKNESS: i32 = 3_000;

/// The corners of everything in `meshes`, µm.
fn bounds(meshes: &[&Mesh2D]) -> Option<([i32; 2], [i32; 2])> {
    let mut all = meshes.iter().flat_map(|m| &m.vertices);
    let first = *all.next()?;
    Some(all.fold((first, first), |(a, b), v| {
        (
            [a[0].min(v[0]), a[1].min(v[1])],
            [b[0].max(v[0]), b[1].max(v[1])],
        )
    }))
}

/// sRGB as light, 0–1.
fn light() -> [f32; 256] {
    core::array::from_fn(|c| {
        #[expect(clippy::cast_precision_loss, reason = "0–255")]
        let c = c as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            libm::powf((c + 0.055) / 1.055, 2.4)
        }
    })
}

/// Light, 0–1, as sRGB.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "0–255"
)]
fn srgb(l: f32) -> u8 {
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * libm::powf(l, 1.0 / 2.4) - 0.055
    };
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The renderer's pixels, whose light is multiplied by their alpha, with
/// their own colours again.
fn straight(rgba: &[u8]) -> Vec<u8> {
    let light = light();
    let mut out = rgba.to_vec();
    for p in out.chunks_exact_mut(4) {
        let a = f32::from(p[3]) / 255.0;
        if p[3] > 0 && p[3] < 255 {
            for v in &mut p[..3] {
                *v = srgb(light[usize::from(*v)] / a);
            }
        }
    }
    out
}

/// A picture `px` across, every pixel of it the mean of what it covers.
fn fitted(rgba: &[u8], px: u32) -> egui::ColorImage {
    let from = SIDE as usize;
    let to = px as usize;
    if to >= from {
        return egui::ColorImage::from_rgba_unmultiplied([from; 2], rgba);
    }
    let light = light();
    let spans: Vec<Vec<(usize, f32)>> = (0..to).map(|k| covered(k, from, to)).collect();
    // Across first, then down.
    let mut rows = vec![[0.0_f32; 4]; to * from];
    for y in 0..from {
        for (x, span) in spans.iter().enumerate() {
            let out = &mut rows[y * to + x];
            for &(k, w) in span {
                let p = &rgba[(y * from + k) * 4..][..4];
                let a = f32::from(p[3]) / 255.0 * w;
                for c in 0..3 {
                    out[c] += light[usize::from(p[c])] * a;
                }
                out[3] += a;
            }
        }
    }
    let mut out = Vec::with_capacity(to * to * 4);
    for span in &spans {
        for x in 0..to {
            let mut sum = [0.0_f32; 4];
            for &(k, w) in span {
                for (s, v) in sum.iter_mut().zip(rows[k * to + x]) {
                    *s += v * w;
                }
            }
            let a = sum[3].max(1e-6);
            out.extend([srgb(sum[0] / a), srgb(sum[1] / a), srgb(sum[2] / a)]);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0–255"
            )]
            out.push((sum[3] * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([to; 2], &out)
}

/// Which of `from` pixels lie under pixel `k` of `to`, and how much of it
/// each is.
#[expect(clippy::cast_precision_loss, reason = "a few hundred pixels")]
fn covered(k: usize, from: usize, to: usize) -> Vec<(usize, f32)> {
    let step = from as f32 / to as f32;
    let (a, b) = (k as f32 * step, (k + 1) as f32 * step);
    (0..from)
        .filter_map(|i| {
            let w = (b.min((i + 1) as f32) - a.max(i as f32)) / step;
            (w > 1e-4).then_some((i, w))
        })
        .collect()
}

fn to_png(p: &Picture) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, SIDE, SIDE);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    enc.add_itxt_chunk(ABOUT.to_owned(), p.about.clone()).ok()?;
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(&p.rgba).ok()?;
    writer.finish().ok()?;
    Some(bytes)
}

/// `None` for anything but a picture as [`to_png`] writes it.
fn from_png(bytes: &[u8]) -> Option<Picture> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let info = reader.info();
    if (info.width, info.height) != (SIDE, SIDE) || info.color_type != png::ColorType::Rgba {
        return None;
    }
    let about = info
        .utf8_text
        .iter()
        .find(|t| t.keyword == ABOUT)?
        .get_text()
        .ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    reader.next_frame(&mut rgba).ok()?;
    (rgba.len() == (SIDE * SIDE * 4) as usize).then_some(Picture { rgba, about })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A picture with something different in every pixel.
    fn noise() -> Picture {
        let mut seed = 7_u32;
        let rgba = (0..SIDE * SIDE * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed.to_be_bytes()[0]
            })
            .collect();
        Picture {
            rgba,
            about: "1 layer, 60 × 80 mm, backlit".to_owned(),
        }
    }

    fn plain(rgba: [u8; 4]) -> Vec<u8> {
        rgba.repeat((SIDE * SIDE) as usize)
    }

    #[test]
    fn a_kept_picture_reads_back_as_it_was() {
        let p = noise();
        let png = to_png(&p).unwrap();
        assert_eq!(from_png(&png), Some(p));
        // Anything else is no picture: it's made again.
        assert_eq!(from_png(&png[..png.len() / 2]), None);
        assert_eq!(from_png(b"not a picture"), None);
        assert_eq!(from_png(&[]), None);
    }

    #[test]
    fn a_smaller_picture_keeps_its_colours() {
        for to in [1, 37, 131, 200, 399] {
            for k in [0, to / 2, to - 1] {
                let sum: f32 = covered(k, SIDE as usize, to).iter().map(|c| c.1).sum();
                assert!((sum - 1.0).abs() < 1e-3, "{k} of {to}: {sum}");
            }
        }
        let wood = [208, 171, 122, 255];
        for px in [37, 131, 400] {
            let small = fitted(&plain(wood), px);
            assert_eq!(small.size, [px as usize; 2]);
            let [r, g, b, a] = small.pixels[small.pixels.len() / 2].to_array();
            for (now, was) in [r, g, b, a].into_iter().zip(wood) {
                assert!(now.abs_diff(was) <= 1, "{px}: {now} for {was}");
            }
        }
        // Beside clear ground it gets clearer, not darker.
        let mut half = plain(wood);
        for y in 0..SIDE as usize {
            for x in 0..201 {
                let at = (y * SIDE as usize + x) * 4;
                half[at..at + 4].fill(0);
            }
        }
        let small = fitted(&half, 100);
        let [r, _, _, a] = small.pixels[50 * 100 + 50].to_srgba_unmultiplied();
        assert!((180..=200).contains(&a), "three quarters of it: {a}");
        assert!(r.abs_diff(wood[0]) <= 2, "{r}");
    }

    #[test]
    fn whats_on_the_screen_now_is_made_first() {
        let order = |k: usize| Order {
            of: Of::Sample(k),
            at: 0,
        };
        let mut o = Orders {
            quiet: [9, 4].map(order).into(),
            ..Orders::default()
        };
        // Two asked for in one frame, then two in the next.
        for (n, (frame, k)) in [(1, 1), (1, 2), (2, 3), (2, 4)].into_iter().enumerate() {
            o.asked.insert((Reverse(frame), n as u64), order(k));
        }
        let mut next = |quiet| o.next(quiet).map(|o| o.of);
        let got = [false, true, false, true].map(&mut next);
        assert_eq!(got, [3, 4, 1, 2].map(|k| Some(Of::Sample(k))));
        // Then the quiet ones, for the maker who does those, but not one
        // that's being made.
        assert_eq!(next(false), None);
        assert_eq!(next(true), Some(Of::Sample(9)));
        assert_eq!(next(true), None);
    }

    #[test]
    fn a_late_picture_never_replaces_a_newer_one() {
        let (tx, rx) = channel();
        let mut all = Pictures::none();
        all.made = Some(rx);
        let of = Of::File("Mine.llproj".into());
        let named = |about: &str| Picture {
            rgba: Vec::new(),
            about: about.to_owned(),
        };
        let made = |at, picture| Made {
            order: Order { of: of.clone(), at },
            picture,
        };
        let asked = Have {
            at: Some(2),
            ..Have::default()
        };
        all.have.insert(of.clone(), asked);
        // The older one's better than none, until the newer one's here.
        tx.send(made(1, Some(named("old")))).unwrap();
        all.poll();
        assert_eq!(all.about(&of), Some("old"));
        tx.send(made(2, Some(named("new")))).unwrap();
        tx.send(made(1, Some(named("old")))).unwrap();
        all.poll();
        assert_eq!(all.about(&of), Some("new"));
        // A file that can't be read any more keeps the picture it had.
        tx.send(made(2, None)).unwrap();
        all.poll();
        assert_eq!(all.about(&of), Some("new"));
        assert!(all.have[&of].failed);
    }

    /// Runs `all` until it has settled what `of` looks like.
    fn settled(all: &mut Pictures, of: &Of) -> Option<Picture> {
        for _ in 0..12_000 {
            all.poll();
            all.want(of, 0);
            let have = &all.have[of];
            if have.failed || have.picture.is_some() {
                return have.picture.clone();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{of:?} never came");
    }

    #[test]
    fn a_picture_is_made_once_and_kept() {
        let Some((device, queue)) = ll_render::headless() else {
            return;
        };
        let dir = PathBuf::from(io::default_export_dir());
        let shelf = || Some(ll_io::shelf::Shelf::new(dir.clone(), 1 << 24));
        let kit = Kit {
            device,
            queue,
            flat: Arc::default(),
            shelf: shelf(),
            samples: super::super::home::samples().into(),
        };
        let of = Of::Style(Style::Rosette.id());
        let mut all = Pictures::start(&kit, 1, VecDeque::new(), || {});
        let p = settled(&mut all, &of).unwrap();
        assert_eq!(p.about, "5 layers, 260 mm");
        // Wood at the rim, and no shadow cut off at the border.
        let side = SIDE as usize;
        let alpha = |x: usize, y: usize| p.rgba[(y * side + x) * 4 + 3];
        assert_eq!(alpha(30, side * 485 / 1_000), 255);
        for k in 0..side {
            let border = [
                alpha(k, 0),
                alpha(k, side - 1),
                alpha(0, k),
                alpha(side - 1, k),
            ];
            assert!(border.iter().all(|a| *a < 40), "{k}: {border:?}");
        }
        // The same one off the shelf, without a piece worked out for it.
        let file = file_of(&of_style(Style::Rosette)).unwrap();
        let engine = ll_engine::fingerprint::fingerprint();
        let name = ll_io::shelf::name(&[LOOK, &engine, &file]);
        assert_eq!(
            shelf().unwrap().get(&name).and_then(|b| from_png(&b)),
            Some(p.clone())
        );
        let marked = Picture {
            about: "from the shelf".to_owned(),
            ..p
        };
        shelf().unwrap().put(&name, &to_png(&marked).unwrap());
        let mut again = Pictures::start(&kit, 1, VecDeque::new(), || {});
        assert_eq!(settled(&mut again, &of), Some(marked));
        // What there's no picture of is known not to have one.
        assert_eq!(
            settled(&mut again, &Of::File(dir.join("Gone.llproj"))),
            None
        );
        assert_eq!(settled(&mut again, &Of::Sample(99)), None);
    }
}
