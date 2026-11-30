//! Sound waves (PLAN §4a, M2p): a recording's loudness as bars on a
//! connecting baseline, cut as one piece.
//!
//! - **Linear:** bars mirrored above and below a baseline at least the
//!   wood's minimum width thick, with a rounded tab and a hang hole at each
//!   end.
//! - **Radial:** bars standing out from a ring (the baseline), which the
//!   piece hangs by.
//! - **Sizes:** each bar is a capsule at least the minimum width wide, with
//!   at least the minimum gap to the next at its foot; the bar count is
//!   lowered (and said) when the length can't hold that many.
//! - **Levels:** normalised to the loudest bar, then shaped by `gamma`
//!   (below 1 lifts quiet speech), so the loudest bar reaches the full
//!   height.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean};

/// The piece's layout, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Bars along a straight baseline: the piece's width and height.
    Linear {
        /// Overall width, tabs included.
        width: i32,
        /// Overall height (the tallest bars).
        height: i32,
    },
    /// Bars round a ring: the piece's diameter and the ring's.
    Radial {
        /// Overall diameter (the longest bars' tips).
        diameter: i32,
        /// The ring's mid diameter.
        ring: i32,
    },
}

/// What to make, µm.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveSpec {
    /// Linear or radial.
    pub layout: Layout,
    /// How many bars wanted.
    pub bars: usize,
    /// The wood's minimum solid width and gap.
    pub min_width: i32,
    /// The wood's minimum gap.
    pub min_gap: i32,
    /// The baseline's (or ring's) width (raised to `min_width`).
    pub baseline: i32,
    /// Level shaping: level^gamma.
    pub gamma: f64,
}

/// The piece and what was changed to make it.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    /// The material, one connected shape.
    pub material: Vec<Shape>,
    /// Round holes (hang holes): centre and diameter.
    pub holes: Vec<(Point, i32)>,
    /// Bars actually drawn.
    pub bars: usize,
    /// Notes in words.
    pub notes: Vec<String>,
}

/// A hang hole's diameter and its tab's.
const HANG: (i32, i32) = (4_000, 12_000);
/// Sizes are this far over the wood's minimums, µm.
const MARGIN: i32 = 50;
/// Points on a bar's round end.
const CAP_STEPS: u32 = 8;

#[expect(clippy::cast_possible_truncation, reason = "within the piece, µm")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(libm::round(x) as i32, libm::round(y) as i32)
}

/// A capsule from `a` to `b` (its two end centres), `w` wide, counter-
/// clockwise.
fn capsule(a: (f64, f64), b: (f64, f64), w: f64) -> Shape {
    use core::f64::consts::PI;
    let ang = libm::atan2(b.1 - a.1, b.0 - a.0);
    let r = w / 2.0;
    let mut pts = Vec::new();
    for (c, from) in [(b, ang - PI / 2.0), (a, ang + PI / 2.0)] {
        for k in 0..=CAP_STEPS {
            let t = from + PI * f64::from(k) / f64::from(CAP_STEPS);
            pts.push(pt(c.0 + r * libm::cos(t), c.1 + r * libm::sin(t)));
        }
    }
    pts.dedup();
    vec![pts]
}

/// A circle as a polygon, counter-clockwise.
fn disc(c: (f64, f64), r: f64, steps: u32) -> Shape {
    let pts = (0..steps)
        .map(|k| {
            let t = 2.0 * core::f64::consts::PI * f64::from(k) / f64::from(steps);
            pt(c.0 + r * libm::cos(t), c.1 + r * libm::sin(t))
        })
        .collect();
    vec![pts]
}

/// The levels normalised to the loudest and shaped.
fn shaped(levels: &[f32], gamma: f64) -> Vec<f64> {
    let top = levels.iter().copied().fold(0.0_f32, f32::max);
    levels
        .iter()
        .map(|&v| {
            if top <= 0.0 {
                0.0
            } else {
                libm::pow(f64::from(v / top).clamp(0.0, 1.0), gamma)
            }
        })
        .collect()
}

/// Builds the piece from `levels` (one per bar wanted, 0…1; usually the
/// recording's RMS in equal windows).
///
/// # Errors
/// A geometry failure, or a layout too small for any bars.
pub fn wave(spec: &WaveSpec, levels: &[f32]) -> Result<Wave, String> {
    let e = |e: OpError| e.to_string();
    let base = f64::from(spec.baseline.max(spec.min_width));
    // A margin over the wood's limits: the round ends are polygons, a few
    // µm inside their circles.
    let (wmin, gmin) = (
        f64::from(spec.min_width + MARGIN),
        f64::from(spec.min_gap + MARGIN),
    );
    let mut notes = Vec::new();
    let mut pieces: Vec<Shape> = Vec::new();
    let mut holes = Vec::new();
    let bars;
    match spec.layout {
        Layout::Linear { width, height } => {
            let (w, h) = (f64::from(width), f64::from(height));
            let tab = f64::from(HANG.1);
            let run = w - 2.0 * tab;
            if run <= 0.0 || h < base + 2.0 * wmin {
                return Err("the piece is too small for any bars".to_owned());
            }
            // Bars: as many as wanted while each is ≥ the minimum width with
            // ≥ the minimum gap.
            // n bars and the two tabs: n + 1 pitches.
            let fit = (libm::floor(run / (wmin + gmin)) - 1.0).max(1.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a bar count"
            )]
            let n = spec.bars.min(fit as usize).max(1);
            if n < spec.bars {
                notes.push(format!(
                    "{n} bars, not {}: at {:.1} mm wide with a {:.1} mm gap that's all {:.0} mm holds",
                    spec.bars,
                    wmin / 1_000.0,
                    gmin / 1_000.0,
                    run / 1_000.0
                ));
            }
            bars = n;
            #[expect(clippy::cast_precision_loss, reason = "a bar count")]
            let pitch = run / (n + 1) as f64;
            // Bars take 60% of the pitch, within the wood's limits.
            let bw = (pitch * 0.6).max(wmin).min(pitch - gmin);
            let cy = h / 2.0;
            let lv = shaped(&resample(levels, n), spec.gamma);
            // The baseline, end to end between the tabs' centres.
            pieces.push(capsule((tab / 2.0, cy), (w - tab / 2.0, cy), base));
            for (k, v) in lv.iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "a bar index")]
                let x = tab + pitch * (k as f64 + 1.0);
                // Half-length beyond the capsule's round ends: from the
                // baseline to the full height at the loudest. A bar shows
                // only when its whole round end clears the baseline (a part
                // of one leaves a thin wedge beside it).
                let reach = (h / 2.0 - bw / 2.0) * v;
                if reach >= base / 2.0 + bw / 2.0 {
                    pieces.push(capsule((x, cy - reach), (x, cy + reach), bw));
                }
            }
            for x in [tab / 2.0, w - tab / 2.0] {
                pieces.push(disc((x, cy), tab / 2.0, 32));
                holes.push((pt(x, cy), HANG.0));
            }
        }
        Layout::Radial { diameter, ring } => {
            let (rr, r_out) = (f64::from(ring) / 2.0, f64::from(diameter) / 2.0);
            let foot = rr + base / 2.0;
            if r_out < foot + 2.0 * wmin || rr - base / 2.0 < 5_000.0 {
                return Err("the ring leaves no room for bars".to_owned());
            }
            // At the foot each bar takes its width plus the gap.
            let fit = libm::floor(2.0 * core::f64::consts::PI * foot / (wmin + gmin)).max(3.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a bar count"
            )]
            let n = spec.bars.min(fit as usize).max(3);
            if n < spec.bars {
                notes.push(format!(
                    "{n} bars, not {}: that's all the ring's {:.0} mm round holds at {:.1} mm wide with a {:.1} mm gap",
                    spec.bars,
                    2.0 * core::f64::consts::PI * foot / 1_000.0,
                    wmin / 1_000.0,
                    gmin / 1_000.0
                ));
            }
            bars = n;
            #[expect(clippy::cast_precision_loss, reason = "a bar count")]
            let pitch = 2.0 * core::f64::consts::PI * foot / n as f64;
            let bw = (pitch * 0.6).max(wmin).min(pitch - gmin);
            let lv = shaped(&resample(levels, n), spec.gamma);
            // The ring: a disc less its centre.
            let outer = disc((0.0, 0.0), rr + base / 2.0, 128);
            let inner = disc((0.0, 0.0), rr - base / 2.0, 128);
            pieces.push(
                boolean(&[outer], &[inner], Bool::Difference)
                    .map_err(e)?
                    .into_iter()
                    .next()
                    .ok_or("the ring came out empty")?,
            );
            for (k, v) in lv.iter().enumerate() {
                // Clockwise from the top, like reading a clock.
                #[expect(clippy::cast_precision_loss, reason = "a bar index")]
                let a = -core::f64::consts::FRAC_PI_2
                    + 2.0 * core::f64::consts::PI * k as f64 / n as f64;
                let (c, s) = (libm::cos(a), libm::sin(a));
                let tip = foot + (r_out - bw / 2.0 - foot) * v;
                if tip > foot + bw / 2.0 {
                    // From inside the ring's band to the tip.
                    let start = rr;
                    pieces.push(capsule((start * c, start * s), (tip * c, tip * s), bw));
                }
            }
        }
    }
    let mut material: Vec<Shape> = Vec::new();
    for p in pieces {
        material = boolean(&material, &[p], Bool::Union).map_err(e)?;
    }
    Ok(Wave {
        material,
        holes,
        bars,
        notes,
    })
}

/// `levels` averaged (or repeated) into `n` values.
fn resample(levels: &[f32], n: usize) -> Vec<f32> {
    if levels.is_empty() || n == 0 {
        return vec![0.0; n];
    }
    (0..n)
        .map(|k| {
            let (a, b) = (
                k * levels.len() / n,
                ((k + 1) * levels.len() / n).max(k * levels.len() / n + 1),
            );
            let w = &levels[a..b.min(levels.len())];
            #[expect(clippy::cast_precision_loss, reason = "a window's length")]
            let m = w.iter().sum::<f32>() / w.len().max(1) as f32;
            m
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn speech(n: usize) -> Vec<f32> {
        (0..n)
            .map(|k| {
                let t = k as f64 / n as f64 * 10.0;
                let v = (0.2 + 0.8 * libm::fabs(libm::sin(t * 7.8)))
                    * if (0.5..9.0).contains(&t) { 1.0 } else { 0.05 };
                #[expect(clippy::cast_possible_truncation, reason = "a level, 0…1")]
                let v = v as f32;
                v
            })
            .collect()
    }

    fn check(w: &Wave) {
        assert_eq!(
            w.material.len(),
            1,
            "one piece: {:?}",
            connectivity(&w.material)
        );
        assert!(
            min_width(&w.material, 2_000, 10).unwrap().is_empty(),
            "thin"
        );
        assert!(
            min_gap(&w.material, 2_000, 10).unwrap().is_empty(),
            "narrow"
        );
    }

    fn spec(layout: Layout, bars: usize) -> WaveSpec {
        WaveSpec {
            layout,
            bars,
            min_width: 2_000,
            min_gap: 2_000,
            baseline: 3_000,
            gamma: 0.7,
        }
    }

    #[test]
    fn a_linear_wave_is_one_connected_piece() {
        let s = spec(
            Layout::Linear {
                width: 200_000,
                height: 60_000,
            },
            40,
        );
        let w = wave(&s, &speech(40)).unwrap();
        check(&w);
        assert_eq!((w.bars, w.holes.len()), (40, 2));
        assert!(w.notes.is_empty());
        // The loudest bar reaches the full height: the material spans it.
        let ys: Vec<i32> = w.material[0][0].iter().map(|p| p.y).collect();
        let span = ys.iter().max().unwrap() - ys.iter().min().unwrap();
        assert!((span - 60_000).abs() < 300, "{span}");
    }

    #[test]
    fn too_many_bars_are_thinned_and_said() {
        // 176 mm holds 42 pitches of 2.05 + 2.05 mm: 41 bars and the tabs.
        let s = spec(
            Layout::Linear {
                width: 200_000,
                height: 60_000,
            },
            120,
        );
        let w = wave(&s, &speech(120)).unwrap();
        check(&w);
        assert_eq!(w.bars, 41);
        assert!(w.notes[0].starts_with("41 bars, not 120"), "{:?}", w.notes);
    }

    #[test]
    fn a_radial_wave_is_one_connected_ring() {
        let s = spec(
            Layout::Radial {
                diameter: 120_000,
                ring: 50_000,
            },
            48,
        );
        let w = wave(&s, &speech(48)).unwrap();
        check(&w);
        assert_eq!(w.bars, 40);
        // The ring's hole stays open.
        assert_eq!(w.material[0].len(), 2);
    }
}
