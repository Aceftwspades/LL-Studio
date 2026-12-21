//! **Click to select a photo's subject** (PLAN M9's subject segmentation):
//! MobileSAM (Apache-2.0, by Chaoning Zhang and others; SAM's prompt
//! encoder and mask decoder behind a 5 M-parameter TinyViT image encoder)
//! run on the CPU through candle. Click on the subject and it comes back
//! as a mask; click again to add to it or (marked "not this") take away.
//! The model file ships with the install ([`MODEL_FILE`], checked against
//! [`MODEL_SHA256`] when the release is packaged) and is looked for where
//! the depth model is ([`crate::depth::locations`]).
//!
//! - **Once per picture, then per click:** [`Model::embed`] runs the image
//!   encoder (the slow part, a second or two) and keeps the result;
//!   [`Embedding::mask`] runs the small decoder for each set of clicks, so
//!   a click answers at once.
//! - **Input:** the picture resized so its longer side is [`INPUT`] (box
//!   averaged going down), its pixels normalised with SAM's mean and
//!   deviation and padded to a square at the bottom and right, as the
//!   reference code does.
//! - **Output:** the mask as the chance each spot is the subject (0–1),
//!   over the picture's own shape at a quarter of the input's resolution
//!   (the decoder's own); it's stretched over the photo when it's used,
//!   and the project keeps it, so evaluation never runs the model.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::segment_anything::sam;
use std::path::{Path, PathBuf};

/// The model's file name, as the MobileSAM authors publish it.
pub const MODEL_FILE: &str = "mobile_sam.pt";
/// Its SHA-256 (`weights/mobile_sam.pt` in the authors' GitHub repository
/// `ChaoningZhang/MobileSAM`, commit [`MODEL_REVISION`]).
pub const MODEL_SHA256: &str = "6dbb90523a35330fedd7f1d3dfc66f995213d81b29a5ca8108dbcdd4e37d6c2f";
/// The commit the release packaging downloads.
pub const MODEL_REVISION: &str = "f706ad9c4eb7f219c00d9050e46328518ffb65d2";
/// The longer side the picture is given to the model at, pixels.
pub const INPUT: usize = sam::IMAGE_SIZE;
/// The decoder's mask side for the whole (padded) input, cells.
const LOW_RES: usize = INPUT / 4;

/// Where the model is looked for: as [`crate::depth::locations`], with
/// this model's file name.
#[must_use]
pub fn default_locations() -> Vec<PathBuf> {
    crate::depth::default_locations()
        .into_iter()
        .map(|p| p.with_file_name(MODEL_FILE))
        .collect()
}

/// A click: where (0–1 across and down the picture) and whether it marks
/// the subject (`true`) or something that isn't (`false`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// Across, 0 at the left edge, 1 at the right.
    pub u: f64,
    /// Down, 0 at the top edge, 1 at the bottom.
    pub v: f64,
    /// The subject (`true`) or not (`false`).
    pub subject: bool,
}

/// A loaded segmentation model.
pub struct Model {
    net: sam::Sam,
}

/// A picture as the model sees it, kept so each set of clicks only runs
/// the decoder ([`Model::mask`]).
pub struct Embedding {
    emb: Tensor,
    /// The picture's size at the model's input.
    w: usize,
    h: usize,
}

fn say(e: &candle_core::Error) -> String {
    e.to_string()
}

impl Model {
    /// Loads the model file at `path` ([`MODEL_FILE`]).
    ///
    /// # Errors
    /// If the file can't be read or isn't the MobileSAM checkpoint.
    pub fn load(path: &Path) -> Result<Self, String> {
        let vb = VarBuilder::from_pth(path, DType::F32, &Device::Cpu)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let net = sam::Sam::new_tiny(vb).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { net })
    }

    /// Runs the image encoder on a `w` × `h` picture (`rgb`, rows top
    /// first).
    ///
    /// # Errors
    /// If the picture is empty or the model fails.
    pub fn embed(&self, w: usize, h: usize, rgb: &[[u8; 3]]) -> Result<Embedding, String> {
        if w == 0 || h == 0 || rgb.len() < w * h {
            return Err("the picture is empty".to_owned());
        }
        let (rw, rh) = input_size(w, h);
        let img = Tensor::from_vec(resized(w, h, rgb, rw, rh), (3, rh, rw), &Device::Cpu)
            .map_err(|e| say(&e))?;
        let emb = self.net.embeddings(&img).map_err(|e| say(&e))?;
        Ok(Embedding { emb, w: rw, h: rh })
    }

    /// The subject the `clicks` pick out in `picture`: its width and
    /// height in cells and the chance each cell (rows top first) is the
    /// subject, 0–1. With one click the model offers three guesses (a
    /// part, the thing, the whole: an eye, a face, the cat) and
    /// [`choose`] takes the largest it scores nearly as well as its best,
    /// since a subject is a whole thing; with more, the clicks settle it.
    ///
    /// # Errors
    /// If there are no clicks or the model fails.
    pub fn mask(
        &self,
        picture: &Embedding,
        clicks: &[Click],
    ) -> Result<(usize, usize, Vec<f64>), String> {
        if clicks.is_empty() {
            return Err("click on the subject first".to_owned());
        }
        let points: Vec<(f64, f64, bool)> = clicks
            .iter()
            .map(|c| (c.u.clamp(0.0, 1.0), c.v.clamp(0.0, 1.0), c.subject))
            .collect();
        let one = points.len() == 1;
        let (masks, iou) = self
            .net
            .forward_for_embeddings(&picture.emb, picture.h, picture.w, &points, one)
            .map_err(|e| say(&e))?;
        let scores: Vec<f32> = iou
            .flatten_all()
            .and_then(|t| t.to_vec1())
            .map_err(|e| say(&e))?;
        // (1, k, 256, 256) logits over the padded square; keep the
        // picture's part of each.
        let (cw, ch) = (cells(picture.w), cells(picture.h));
        let mut guesses = Vec::with_capacity(scores.len());
        for (k, &score) in scores.iter().enumerate() {
            let m = masks
                .i((0, k, ..ch, ..cw))
                .and_then(|t| t.flatten_all())
                .and_then(|t| t.to_vec1::<f32>())
                .map_err(|e| say(&e))?;
            let m: Vec<f64> = m.into_iter().map(|x| chance(f64::from(x))).collect();
            guesses.push((f64::from(score), m));
        }
        let k = choose(&guesses);
        let m = guesses.swap_remove(k).1;
        Ok((cw, ch, m))
    }
}

/// How close to its best score the model must rate a larger guess for it
/// to be taken instead.
const NEARLY: f64 = 0.92;

/// Of the model's guesses (its score, then the chance per cell), the
/// largest (the most cells more likely in than out) scored at least
/// [`NEARLY`] of the best.
fn choose(guesses: &[(f64, Vec<f64>)]) -> usize {
    let best = guesses.iter().map(|g| g.0).fold(f64::MIN, f64::max);
    let area = |m: &[f64]| m.iter().filter(|&&p| p > 0.5).count();
    guesses
        .iter()
        .enumerate()
        .filter(|(_, g)| g.0 >= best * NEARLY)
        .max_by_key(|(_, g)| area(&g.1))
        .map_or(0, |(k, _)| k)
}

/// The automatic first guess at a photo's subject, before any click: a
/// click on the middle of what's nearest, from the photo's depth (`n` ×
/// `n`, rows top first, near 1, as [`crate::depth::Model::depth`] gives
/// it) if there is one, or on the picture's centre. The nearest share is
/// looked for away from the edges (the middle four fifths each way), where
/// a subject is framed, so a near floor or foreground edge doesn't win.
#[must_use]
pub fn first_guess(depth: Option<(usize, &[f64])>) -> Click {
    let centre = Click {
        u: 0.5,
        v: 0.5,
        subject: true,
    };
    let Some((n, d)) = depth.filter(|(n, d)| *n >= 5 && d.len() >= n * n) else {
        return centre;
    };
    let (lo, hi) = (n / 10, n - n / 10);
    let mut inner: Vec<f64> = (lo..hi)
        .flat_map(|j| d[j * n + lo..j * n + hi].iter().copied())
        .collect();
    inner.sort_by(f64::total_cmp);
    // The nearest seventh of the middle.
    // (Above it, or the nearest of all where many tie at it.)
    let cut = inner[inner.len() * 6 / 7];
    let top = inner[inner.len() - 1];
    let near = |x: f64| x > cut || x >= top;
    let (mut su, mut sv, mut count) = (0.0, 0.0, 0.0);
    for j in lo..hi {
        for i in lo..hi {
            if near(d[j * n + i]) {
                #[expect(clippy::cast_precision_loss, reason = "a small grid")]
                {
                    su += (i as f64 + 0.5) / n as f64;
                    sv += (j as f64 + 0.5) / n as f64;
                }
                count += 1.0;
            }
        }
    }
    if count == 0.0 {
        return centre;
    }
    let (u, v) = (su / count, sv / count);
    // The middle of a ring or a pair of near things can fall between
    // them: click the nearest near cell to it instead.
    let mut best = (f64::MAX, u, v);
    for j in lo..hi {
        for i in lo..hi {
            if near(d[j * n + i]) {
                #[expect(clippy::cast_precision_loss, reason = "a small grid")]
                let (ci, cj) = ((i as f64 + 0.5) / n as f64, (j as f64 + 0.5) / n as f64);
                let e = (ci - u) * (ci - u) + (cj - v) * (cj - v);
                if e < best.0 {
                    best = (e, ci, cj);
                }
            }
        }
    }
    Click {
        u: best.1,
        v: best.2,
        subject: true,
    }
}

/// The cells of the decoder's mask a side of `n` input pixels covers.
fn cells(n: usize) -> usize {
    n.div_ceil(INPUT / LOW_RES).clamp(1, LOW_RES)
}

/// A logit as a chance.
fn chance(x: f64) -> f64 {
    1.0 / (1.0 + libm::exp(-x))
}

/// The picture's size at the model's input: the longer side [`INPUT`].
fn input_size(w: usize, h: usize) -> (usize, usize) {
    let side = |a: usize, b: usize| ((a * INPUT + b / 2) / b).clamp(1, INPUT);
    if w >= h {
        (INPUT, side(h, w))
    } else {
        (side(w, h), INPUT)
    }
}

/// `rgb` (`w` × `h`) at `rw` × `rh` as channel planes of 0–255 values,
/// each input pixel the average of the source pixels under it (or the
/// nearest one when enlarging).
fn resized(w: usize, h: usize, rgb: &[[u8; 3]], rw: usize, rh: usize) -> Vec<f32> {
    let span = |k: usize, size: usize, n: usize| {
        let a = k * size / n;
        (a, ((k + 1) * size / n).max(a + 1).min(size))
    };
    let mut out = vec![0.0f32; 3 * rw * rh];
    for j in 0..rh {
        let (y0, y1) = span(j, h, rh);
        for i in 0..rw {
            let (x0, x1) = span(i, w, rw);
            let mut sum = [0u32; 3];
            for y in y0..y1 {
                for p in &rgb[y * w + x0..y * w + x1] {
                    for c in 0..3 {
                        sum[c] += u32::from(p[c]);
                    }
                }
            }
            #[expect(clippy::cast_precision_loss, reason = "a few pixels' sums")]
            let count = ((y1 - y0) * (x1 - x0)) as f32;
            for c in 0..3 {
                #[expect(clippy::cast_precision_loss, reason = "a few pixels' sums")]
                let mean = sum[c] as f32 / count;
                out[c * rw * rh + j * rw + i] = mean;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_looked_for_where_the_depth_model_is() {
        let l = default_locations();
        assert!(!l.is_empty());
        assert!(l.iter().all(|p| p.file_name() == Some(MODEL_FILE.as_ref())));
    }

    #[test]
    fn the_release_packaging_fetches_this_model() {
        let script = include_str!("../../../packaging/models/fetch.sh");
        assert!(script.contains(&format!("sam_file={MODEL_FILE}")));
        assert!(script.contains(&format!("sam_revision={MODEL_REVISION}")));
        assert!(script.contains(&format!("sam_sha256={MODEL_SHA256}")));
    }

    #[test]
    fn the_input_keeps_the_pictures_shape_and_averages_it() {
        assert_eq!(input_size(4000, 3000), (1024, 768));
        assert_eq!(input_size(300, 600), (512, 1024));
        assert_eq!(input_size(1, 5000), (1, 1024));
        assert_eq!(cells(1024), 256);
        assert_eq!(cells(768), 192);
        assert_eq!(cells(1), 1);
        // 2 × 2 down to 1 × 1: the mean; 1 × 1 up to 2 × 2: copied.
        let v = resized(
            2,
            2,
            &[[0, 0, 0], [255, 0, 0], [255, 0, 0], [0, 0, 0]],
            1,
            1,
        );
        assert_eq!(v, [127.5, 0.0, 0.0]);
        let v = resized(1, 1, &[[10, 20, 30]], 2, 2);
        assert_eq!(
            v,
            [
                10.0, 10.0, 10.0, 10.0, 20.0, 20.0, 20.0, 20.0, 30.0, 30.0, 30.0, 30.0
            ]
        );
        assert!((chance(0.0) - 0.5).abs() < 1e-12);
        // The whole when it scores nearly as well as the part; the part
        // when the whole is a poor guess.
        let part = (0.97, vec![1.0, 0.0, 0.0, 0.0]);
        let whole = (0.93, vec![1.0, 1.0, 1.0, 0.0]);
        let poor = (0.60, vec![1.0; 4]);
        assert_eq!(choose(&[part.clone(), whole.clone(), poor.clone()]), 1);
        assert_eq!(choose(&[part, poor]), 0);
        assert_eq!(choose(&[whole]), 0);
        assert!(chance(20.0) > 0.999_999);
    }

    #[test]
    fn the_first_guess_is_the_middle_of_whats_nearest() {
        assert!((first_guess(None).u - 0.5).abs() < 1e-12);
        // A near blob up and to the right, a near strip along the bottom
        // edge (a floor) left out.
        let n = 50;
        let mut d = vec![0.1; n * n];
        for j in 10..20 {
            for i in 30..40 {
                d[j * n + i] = 0.9;
            }
        }
        for i in 0..n {
            for j in 46..n {
                d[j * n + i] = 1.0;
            }
        }
        let c = first_guess(Some((n, &d)));
        assert!(
            (c.u - 0.7).abs() < 0.02 && (c.v - 0.3).abs() < 0.02,
            "{c:?}"
        );
        // A ring: the click lands on it, not in its hole.
        let mut d = vec![0.0; n * n];
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (i as f64 - 24.5, j as f64 - 24.5);
                let r = (x * x + y * y).sqrt();
                if (10.0..13.0).contains(&r) {
                    d[j * n + i] = 1.0;
                }
            }
        }
        let c = first_guess(Some((n, &d)));
        let (x, y) = (c.u * 50.0 - 25.0, c.v * 50.0 - 25.0);
        assert!((9.0..14.0).contains(&(x * x + y * y).sqrt()), "{c:?}");
    }

    /// Runs the real model (`LL_SAM_MODEL` names its file): a click on a
    /// bright disc on a dark ground picks out the disc and not the ground.
    #[test]
    #[ignore = "needs the model file (LL_SAM_MODEL)"]
    fn a_click_on_a_disc_picks_out_the_disc() {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test names the model file in the environment"
        )]
        let path = std::env::var_os("LL_SAM_MODEL").expect("LL_SAM_MODEL");
        let m = Model::load(Path::new(&path)).unwrap();
        let (w, h) = (640_usize, 480_usize);
        let inside = |x: usize, y: usize| {
            #[expect(clippy::cast_precision_loss, reason = "a small picture")]
            let (dx, dy) = (x as f64 - 400.0, y as f64 - 240.0);
            dx * dx + dy * dy < 120.0 * 120.0
        };
        let px: Vec<[u8; 3]> = (0..w * h)
            .map(|k| {
                if inside(k % w, k / w) {
                    [230, 180, 60]
                } else {
                    [40, 60, 90]
                }
            })
            .collect();
        let e = m.embed(w, h, &px).unwrap();
        let (cw, ch, mask) = m
            .mask(
                &e,
                &[Click {
                    u: 400.0 / 640.0,
                    v: 0.5,
                    subject: true,
                }],
            )
            .unwrap();
        assert_eq!((cw, ch), (256, 192));
        let mut right = 0usize;
        for j in 0..ch {
            for i in 0..cw {
                let (x, y) = (i * w / cw + 1, j * h / ch + 1);
                if (mask[j * cw + i] > 0.5) == inside(x, y) {
                    right += 1;
                }
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "cell counts")]
        let share = right as f64 / (cw * ch) as f64;
        assert!(share > 0.97, "{share}");
    }
}
