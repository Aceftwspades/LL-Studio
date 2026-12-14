//! **Photo stacks** (PLAN M9, photo assisted; first cut: portraits and
//! scenes by **luminance posterisation**): a photo's brightness cut as a
//! spaced lace stack, bright areas the front surface and dark ones deep,
//! so the stack reads as the picture in light and shadow.
//!
//! - **Field:** the photo's brightness, scaled 0–1 and averaged down to at
//!   most 160 samples a side ([`crate::topo::Heights`]), its shorter side
//!   across the window and its centre at the window's.
//! - **Layers:** each layer's holes are the parts darker than its level;
//!   the levels sit at brightness quantiles, so each layer opens an equal
//!   share of the picture: the front opens all but the brightest share,
//!   the layer behind it a share less, and so on to the solid backer,
//!   which shows through the darkest parts.
//! - **Cut clean:** as the other field stacks (Chladni figures, reaction
//!   –diffusion): the level is moved off saddle points, holes are opened
//!   with walls and rounded corners, and loose wood (a highlight inside a
//!   shadow) is bridged back, the bars hidden behind the layer in front
//!   where they can be.

use crate::chladni::{cells, grid_step, open_and_bridge};
use crate::topo::Heights;
use ll_core::arrange::Opened;
use ll_core::ops::{OpError, Shape};

/// The largest side a photo is kept at (samples).
pub const PHOTO_MAX: usize = 160;

/// A photo layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// The level: holes where the brightness is under this, ‰ of the
    /// photo's range.
    pub level_milli: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Hole corner radius, µm.
    pub corner: i32,
}

/// The layer's holes (opened cells) and cells left solid. `cover` is the
/// layer in front's wood, for the bridger to hide its bars behind.
///
/// # Errors
/// A geometry failure.
pub fn lace(
    spec: &Spec,
    photo: &Heights,
    gap: i32,
    tol: i32,
    cover: Option<&[Shape]>,
) -> Result<Opened, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let t = f64::from(spec.level_milli.clamp(1, 999)) / 1_000.0;
    // The holes {L ≤ t} are {L − t ≤ 0}.
    let f = |x: f64, y: f64| photo.at(x / r, y / r) - t;
    let faces = cells(&f, r, grid_step(spec.wall, gap), tol)?;
    open_and_bridge(
        &faces,
        spec.diameter,
        spec.wall,
        spec.corner,
        gap,
        tol,
        cover,
    )
}

/// How much of the brightness range the background keeps when a subject
/// is marked: it is squeezed into the darkest quarter, so it opens on the
/// front layers and lies on the deepest planes.
pub const BACKGROUND_SHARE: f64 = 0.25;

/// `photo` with its subject brought forward (PLAN M9's assisted subject
/// cut): `mask` (white the subject, black the background, grey between,
/// stretched to fit the photo) lifts the subject's brightness into the
/// top three quarters of the range and squeezes the background into the
/// darkest quarter. With levels at brightness quantiles the subject then
/// stands on the front layers and the background lies behind it.
#[must_use]
pub fn with_subject(photo: &Heights, mask: &Heights) -> Heights {
    photo.with_mask(mask, |l, m| {
        let m = m.clamp(0.0, 1.0);
        let subject = BACKGROUND_SHARE + (1.0 - BACKGROUND_SHARE) * l;
        let background = BACKGROUND_SHARE * l;
        m * subject + (1.0 - m) * background
    })
}

/// How much of a depth-planed field is the photo's brightness, the rest
/// its depth ([`with_depth`]).
pub const DEPTH_DETAIL: f64 = 0.25;

/// `photo` laid out in depth planes (PLAN M9): `depth` (near 1, far 0,
/// stretched to fit the photo, as `ll_io::depth` estimates it) leads and
/// the photo's brightness adds `detail` (0–1) of light and shade. Both are
/// taken by rank first, so the mix is of order, not of raw values: with
/// levels at quantiles, the front layer keeps the nearest share of the
/// picture, each layer behind it the next share back, and brightness
/// breaks each plane's edge with the picture's own light and shade.
#[must_use]
pub fn with_depth(photo: &Heights, depth: &Heights, detail: f64) -> Heights {
    let b = detail.clamp(0.0, 1.0);
    photo
        .equalised()
        .with_mask(&depth.equalised(), |l, z| (1.0 - b) * z + b * l)
}

/// A made-up picture for tests and the acceptance matrix: a bright face
/// (an oval, two dark eyes with highlights, a darker mouth) on a dark
/// ground with a soft light from the left, 96 × 96.
#[must_use]
pub fn sample_portrait() -> Heights {
    let n = 96_usize;
    let mut v = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            #[expect(clippy::cast_precision_loss, reason = "a small grid")]
            let (x, y) = ((i as f64 - 47.5) / 48.0, (j as f64 - 47.5) / 48.0);
            let sq = |a: f64| a * a;
            let oval = sq(x / 0.55) + sq(y / 0.72);
            let mut l = if oval < 1.0 { 0.85 - 0.25 * oval } else { 0.15 };
            l += 0.12 * (-x).clamp(-1.0, 1.0);
            for ex in [-0.22, 0.22] {
                let d = libm::hypot(x - ex, y + 0.15);
                if d < 0.11 {
                    l = 0.1;
                }
                if libm::hypot(x - ex - 0.03, y + 0.18) < 0.025 {
                    l = 0.95;
                }
            }
            if sq(x / 0.22) + sq((y - 0.35) / 0.06) < 1.0 {
                l = 0.3;
            }
            v.push(l);
        }
    }
    Heights::from_samples(n, n, v, PHOTO_MAX).unwrap_or_else(|| unreachable!("a 96 × 96 grid"))
}

/// The levels (‰) for a stack of `layers` cut from `photo`: layer i (1 the
/// first in front of the backer) opens the darkest i/(n) of the picture
/// inside the window, as a brightness quantile.
#[must_use]
pub fn levels(photo: &Heights, layers: u32) -> Vec<i32> {
    let n = layers.max(2);
    (1..n)
        .map(|i| {
            let q = photo.quantile(f64::from(i) / f64::from(n));
            #[expect(clippy::cast_possible_truncation, reason = "‰")]
            let m = (q * 1_000.0).round() as i32;
            m.clamp(1, 999)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;
    use ll_core::ops::{Bool, boolean, total_area2};

    /// A soft dark disc on a light ground, 64 × 64.
    fn photo() -> Heights {
        let v: Vec<f64> = (0..64 * 64)
            .map(|k| {
                let (x, y) = (f64::from(k % 64) - 31.5, f64::from(k / 64) - 31.5);
                (libm::hypot(x, y) / 32.0).min(1.0)
            })
            .collect();
        Heights::from_samples(64, 64, v, PHOTO_MAX).unwrap_or_else(|| unreachable!())
    }

    #[test]
    fn a_marked_subject_stands_in_front_of_its_background() {
        let p = photo();
        // The subject: the left half.
        let mask = Heights::from_levels(2, 2, vec![1.0, 0.0, 1.0, 0.0], PHOTO_MAX)
            .unwrap_or_else(|| unreachable!());
        let s = with_subject(&p, &mask);
        // Even the subject's darkest part is brighter than the
        // background's brightest.
        assert!(s.at(-0.9, 0.9) >= BACKGROUND_SHARE - 0.01);
        // (A 2 × 2 mask blends across the picture: at the far right it is
        // almost all background.)
        assert!(s.at(0.95, 0.95) <= BACKGROUND_SHARE + 0.05);
    }

    #[test]
    fn depth_planes_put_the_near_in_front_whatever_its_brightness() {
        // The photo: dark centre, bright edge. The depth: the right half
        // near, the left far.
        let p = photo();
        let depth = Heights::from_levels(2, 2, vec![0.0, 1.0, 0.0, 1.0], PHOTO_MAX)
            .unwrap_or_else(|| unreachable!());
        let d = with_depth(&p, &depth, DEPTH_DETAIL);
        // Near and dark beats far and bright.
        assert!(
            d.at(0.6, 0.0) > d.at(-0.95, 0.95),
            "{} {}",
            d.at(0.6, 0.0),
            d.at(-0.95, 0.95)
        );
        // The front layer (the highest level) keeps mostly the near half.
        let lv = levels(&d, 5);
        let front = f64::from(lv[3]) / 1_000.0;
        let kept = |x0: f64, x1: f64| {
            let mut n = 0;
            for k in 0..40 {
                for j in 0..40 {
                    let x = x0 + (x1 - x0) * f64::from(k) / 39.0;
                    let y = -0.95 + 1.9 * f64::from(j) / 39.0;
                    n += i32::from(d.at(x, y) > front);
                }
            }
            n
        };
        assert!(kept(0.1, 0.95) > 4 * kept(-0.95, -0.1).max(1));
        // With no detail, the depth alone orders the field.
        let flat = with_depth(&p, &depth, 0.0);
        assert!(flat.at(0.9, 0.0) > flat.at(-0.9, 0.0));
        // Ranks: equalised samples run from 0 (the dark centre) to 1 (the
        // corners), in the same order.
        let e = p.equalised();
        assert!(e.at(0.0, 0.0) < 0.01 && e.at(1.0, 1.0) > 0.99);
        assert!(e.at(0.3, 0.0) < e.at(0.6, 0.0));
    }

    #[test]
    fn darker_levels_open_more_and_nest() {
        let p = photo();
        let lv = levels(&p, 5);
        assert_eq!(lv.len(), 4);
        assert!(lv.windows(2).all(|w| w[0] < w[1]), "{lv:?}");
        let open = |m: i32| {
            let spec = Spec {
                diameter: 200_000,
                rim: 18_000,
                level_milli: m,
                wall: 2_500,
                corner: 1_500,
            };
            let o = lace(&spec, &p, 2_500, 10, None).unwrap_or_else(|e| unreachable!("{e}"));
            total_area2(&o.holes)
        };
        // The dark centre opens; a higher level opens more of it.
        let (a, b) = (open(lv[0]), open(lv[3]));
        assert!(a > 0 && b > a, "{a} {b}");
        // Nothing opens outside the window.
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            level_milli: lv[3],
            wall: 2_500,
            corner: 1_500,
        };
        let o = lace(&spec, &p, 2_500, 10, None).unwrap_or_else(|e| unreachable!("{e}"));
        let out = boolean(&o.holes, &[circle(82_000.0)], Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(total_area2(&out), 0);
    }
}
