//! **Depth from a photo** (PLAN M9's depth planes): how near each part of
//! a picture is, estimated by Depth Anything V2 Small (Apache-2.0, by the
//! Depth Anything authors; ViT-S/14 DINOv2 backbone and DPT head, 25 M
//! parameters) run on the CPU through candle. The model file ships with
//! the install ([`MODEL_FILE`], checked against [`MODEL_SHA256`] when the
//! release is packaged) and is looked for beside the program
//! ([`locations`]).
//!
//! - **Relative, not metric:** the model gives inverse depth up to an
//!   unknown scale and shift, which is all depth planes need: what is in
//!   front of what. [`Model::depth`] returns it scaled 0–1, near 1.
//! - **Once, on import:** the depth is estimated when a photo comes in and
//!   folded into the photo's field, which the project keeps; evaluation
//!   never runs the model, so the same project always cuts the same.
//! - **Input:** the picture box-averaged to [`INPUT`] × [`INPUT`] (the
//!   size the model was trained at, so its position embeddings aren't
//!   resampled) and normalised with the ImageNet mean and deviation, as
//!   the reference code does; the depth comes back square and is
//!   stretched over the photo's own shape when it's used.

#![expect(
    clippy::disallowed_methods,
    reason = "ll-io finds the depth model beside the running program (current_exe) and in the user's folder"
)]

use candle_core::{DType, Device, Shape, Tensor};
use candle_nn::var_builder::SimpleBackend;
use candle_nn::{Init, Module, VarBuilder};
use candle_transformers::models::{depth_anything_v2 as da, dinov2};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The model's file name, as the Depth Anything authors publish it.
pub const MODEL_FILE: &str = "depth_anything_v2_vits.pth";
/// Its SHA-256 (the `depth-anything/Depth-Anything-V2-Small` repository
/// on Hugging Face, revision [`MODEL_REVISION`]).
pub const MODEL_SHA256: &str = "715fade13be8f229f8a70cc02066f656f2423a59effd0579197bbf57860e1378";
/// The Hugging Face revision the release packaging downloads.
pub const MODEL_REVISION: &str = "03876f8651c73a60fe4c2c48294e09fcb6838fcf";
/// The side the picture is given to the model at, pixels (37 patches of
/// 14).
pub const INPUT: usize = 518;

/// Where the model is looked for, first found wins, for the program at
/// `exe` and the user's model folder `user`:
/// - `models/` beside the program (the Windows zip, a Linux build);
/// - the app bundle's `Contents/Resources/models/` (macOS: the app's own
///   program, and `ll-cli` beside `LL Studio.app` in the zip);
/// - the user's folder (`…/LL Studio/models`), for a model put there by
///   hand.
#[must_use]
pub fn locations(exe: &Path, user: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe.parent() {
        out.push(dir.join("models").join(MODEL_FILE));
        if let Some(contents) = dir.parent() {
            out.push(contents.join("Resources").join("models").join(MODEL_FILE));
        }
        out.push(
            dir.join("LL Studio.app")
                .join("Contents")
                .join("Resources")
                .join("models")
                .join(MODEL_FILE),
        );
    }
    if let Some(u) = user {
        out.push(u.join(MODEL_FILE));
    }
    out
}

/// [`locations`] for this program and user.
#[must_use]
pub fn default_locations() -> Vec<PathBuf> {
    let exe = std::env::current_exe().unwrap_or_default();
    let user = crate::dirs::this_user_dir("models");
    locations(&exe, user.as_deref())
}

/// The first of `candidates` that is a file.
#[must_use]
pub fn find(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

/// The model file's weights, as candle asks for them: the backbone's
/// classifier (`pretrained.head`), which depth never uses and the file
/// doesn't carry, comes back as zeros.
struct Weights(candle_core::pickle::PthTensors);

impl Weights {
    fn tensor(&self, name: &str) -> candle_core::Result<Tensor> {
        self.0
            .get(name)?
            .ok_or_else(|| candle_core::Error::CannotFindTensor {
                path: name.to_owned(),
            })
    }
}

/// The backbone's classifier, not in the file and not used.
fn unused(name: &str) -> bool {
    name.starts_with("pretrained.head.")
}

impl SimpleBackend for Weights {
    fn get(
        &self,
        s: Shape,
        name: &str,
        _: Init,
        dtype: DType,
        dev: &Device,
    ) -> candle_core::Result<Tensor> {
        if unused(name) {
            return Tensor::zeros(s, dtype, dev);
        }
        let t = self.tensor(name)?;
        if t.shape() != &s {
            candle_core::bail!(
                "{name}: the file has {:?}, the model wants {s:?}",
                t.shape()
            );
        }
        t.to_dtype(dtype)?.to_device(dev)
    }

    fn get_unchecked(&self, name: &str, dtype: DType, dev: &Device) -> candle_core::Result<Tensor> {
        self.tensor(name)?.to_dtype(dtype)?.to_device(dev)
    }

    fn contains_tensor(&self, name: &str) -> bool {
        unused(name) || self.0.get(name).ok().flatten().is_some()
    }
}

/// A loaded depth model.
pub struct Model {
    net: da::DepthAnythingV2,
}

impl Model {
    /// Loads the model file at `path` ([`MODEL_FILE`]).
    ///
    /// # Errors
    /// If the file can't be read or isn't the Depth Anything V2 Small
    /// checkpoint.
    pub fn load(path: &Path) -> Result<Self, String> {
        let say = |e: candle_core::Error| format!("{}: {e}", path.display());
        let pth = candle_core::pickle::PthTensors::new(path, None).map_err(say)?;
        let vb = VarBuilder::from_backend(Box::new(Weights(pth)), DType::F32, Device::Cpu);
        let backbone = dinov2::vit_small(vb.pp("pretrained")).map_err(say)?;
        let net = da::DepthAnythingV2::new(
            Arc::new(backbone),
            da::DepthAnythingV2Config::vit_small(),
            vb,
        )
        .map_err(say)?;
        Ok(Self { net })
    }

    /// The depth of a `w` × `h` picture (`rgb`, rows top first): a square
    /// grid (side and values, rows top first) scaled 0–1, near 1.
    ///
    /// # Errors
    /// If the picture is empty or the model fails.
    pub fn depth(&self, w: usize, h: usize, rgb: &[[u8; 3]]) -> Result<(usize, Vec<f64>), String> {
        if w == 0 || h == 0 || rgb.len() < w * h {
            return Err("the picture is empty".to_owned());
        }
        let x = Tensor::from_vec(input(w, h, rgb), (1, 3, INPUT, INPUT), &Device::Cpu)
            .map_err(|e| e.to_string())?;
        let y = self.net.forward(&x).map_err(|e| e.to_string())?;
        let (_, _, oh, ow) = y.dims4().map_err(|e| e.to_string())?;
        let v: Vec<f32> = y
            .flatten_all()
            .and_then(|t| t.to_vec1())
            .map_err(|e| e.to_string())?;
        // Square in, square out (the head may round the side up a little).
        let n = oh.min(ow);
        let mut out = Vec::with_capacity(n * n);
        for j in 0..n {
            out.extend(v[j * ow..j * ow + n].iter().map(|&d| f64::from(d)));
        }
        Ok((n, scaled(out)))
    }
}

/// `v` scaled to 0–1 (all 0 if flat).
fn scaled(mut v: Vec<f64>) -> Vec<f64> {
    let (lo, hi) = v
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let span = hi - lo;
    for x in &mut v {
        *x = if span > 0.0 { (*x - lo) / span } else { 0.0 };
    }
    v
}

/// The model's input: the picture box-averaged to [`INPUT`] square, as
/// channel planes normalised with the ImageNet mean and deviation.
fn input(w: usize, h: usize, rgb: &[[u8; 3]]) -> Vec<f32> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const DEV: [f32; 3] = [0.229, 0.224, 0.225];
    let n = INPUT;
    let span = |k: usize, size: usize| {
        let a = k * size / n;
        (a, ((k + 1) * size / n).max(a + 1).min(size))
    };
    let mut out = vec![0.0f32; 3 * n * n];
    for j in 0..n {
        let (y0, y1) = span(j, h);
        for i in 0..n {
            let (x0, x1) = span(i, w);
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
                let mean = sum[c] as f32 / count / 255.0;
                out[c * n * n + j * n + i] = (mean - MEAN[c]) / DEV[c];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_looked_for_beside_the_program_and_in_the_users_folder() {
        let l = locations(
            Path::new("/Apps/LL Studio.app/Contents/MacOS/ll-studio"),
            Some(Path::new("/home/u/models")),
        );
        assert_eq!(
            l[0],
            Path::new("/Apps/LL Studio.app/Contents/MacOS/models").join(MODEL_FILE)
        );
        assert_eq!(
            l[1],
            Path::new("/Apps/LL Studio.app/Contents/Resources/models").join(MODEL_FILE)
        );
        assert_eq!(
            *l.last().unwrap(),
            Path::new("/home/u/models").join(MODEL_FILE)
        );
        // ll-cli beside the app in the macOS zip.
        let l = locations(Path::new("/zip/ll-cli"), None);
        assert!(
            l.contains(&Path::new("/zip/LL Studio.app/Contents/Resources/models").join(MODEL_FILE))
        );
        assert!(find(&[PathBuf::from("/no/such/model")]).is_none());
    }

    #[test]
    fn the_release_packaging_fetches_this_model() {
        let script = include_str!("../../../packaging/models/fetch.sh");
        assert!(script.contains(&format!("file={MODEL_FILE}")));
        assert!(script.contains(&format!("revision={MODEL_REVISION}")));
        assert!(script.contains(&format!("sha256={MODEL_SHA256}")));
    }

    #[test]
    fn the_input_is_the_picture_averaged_and_normalised() {
        // A 2 × 1 picture, red then blue: the left half of the input red.
        let v = input(2, 1, &[[255, 0, 0], [0, 0, 255]]);
        let n = INPUT;
        assert_eq!(v.len(), 3 * n * n);
        let red = |i: usize| v[i];
        let blue = |i: usize| v[2 * n * n + i];
        assert!((red(0) - (1.0 - 0.485) / 0.229).abs() < 1e-5);
        assert!((blue(0) - (0.0 - 0.406) / 0.225).abs() < 1e-5);
        assert!((blue(n - 1) - (1.0 - 0.406) / 0.225).abs() < 1e-5);
        // A larger picture is averaged: a 4 × 4 checkerboard of black and
        // white reads mid-grey at 518 only where cells are mixed, and the
        // average over the whole input is mid-grey.
        let px: Vec<[u8; 3]> = (0..1036 * 1036)
            .map(|k| {
                if (k % 1036 + k / 1036) % 2 == 0 {
                    [0; 3]
                } else {
                    [255; 3]
                }
            })
            .collect();
        let v = input(1036, 1036, &px);
        let g = (127.5 / 255.0 - 0.485) / 0.229;
        assert!(v[..n * n].iter().all(|&x| (x - g).abs() < 1e-5));
        assert_eq!(scaled(vec![2.0, 4.0, 3.0]), [0.0, 1.0, 0.5]);
        assert_eq!(scaled(vec![1.0, 1.0]), [0.0, 0.0]);
    }

    /// Runs the real model (`LL_DEPTH_MODEL` names its file): a picture
    /// whose bottom is a near floor and top a far wall reads nearer at the
    /// bottom.
    #[test]
    #[ignore = "needs the model file (LL_DEPTH_MODEL)"]
    fn the_model_sees_the_floor_nearer_than_the_far_wall() {
        let path = std::env::var_os("LL_DEPTH_MODEL").expect("LL_DEPTH_MODEL");
        let m = Model::load(Path::new(&path)).unwrap();
        // A corridor: a checkered floor narrowing to a far grey wall.
        let (w, h) = (320_usize, 240_usize);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                #[expect(clippy::cast_precision_loss, reason = "a small picture")]
                let (fx, fy) = (x as f64 / w as f64 - 0.5, y as f64 / h as f64);
                let c = if fy > 0.5 {
                    // The floor in perspective: tiles shrink to the horizon.
                    let z = 1.0 / (fy - 0.5).max(0.01);
                    let u = fx * z;
                    #[expect(clippy::cast_possible_truncation, reason = "tile indices")]
                    let on = ((u * 4.0).floor() as i64 + (z * 2.0).floor() as i64) % 2 == 0;
                    if on { [200, 190, 170] } else { [90, 70, 50] }
                } else {
                    [150, 150, 160]
                };
                px.push(c);
            }
        }
        let (n, d) = m.depth(w, h, &px).unwrap();
        let row = |j: usize| d[j * n..(j + 1) * n].iter().sum::<f64>() / n as f64;
        assert!(
            row(n - 5) > row(n / 4) + 0.2,
            "{} vs {}",
            row(n - 5),
            row(n / 4)
        );
    }
}
