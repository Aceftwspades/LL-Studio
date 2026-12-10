//! The back-lit strip matrix (PLAN §9.2, the owner's LED decisions): runs
//! of LED strip clipped to the piece's own shape on a laser-cut light
//! board, behind the backlit piece's diffuser.
//!
//! - **Runs** are horizontal, one LED pitch apart (or the strip's width and
//!   2 mm, if that's more), and keep [`MARGIN`] inside the outline. Each
//!   run is a whole number of LEDs (WS2812B-type strip cuts at every LED),
//!   on one column grid for every row (so the board is a square matrix, as
//!   WLED's 2D effects assume); a shape that a row crosses more than once
//!   gets a run per crossing.
//! - **Order:** the runs are wired one after the next, top to bottom, each
//!   the other way to the one before (serpentine), so one data line feeds
//!   them all.
//! - **Distance:** the board stands 1.5 × the row pitch behind the
//!   diffuser, so the dots blend into an even glow (PLAN §5.4: 1.5–2× the
//!   pitch).

use crate::pipeline::{TOL_FULL, outline_contour};
use ll_core::flatten::{area2, flatten};
use ll_core::geom::{Contour, Point, Seg};
use ll_core::ops::{Shape, offset};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_model::led::Strip;
use ll_model::project::Piece;

/// How far inside the outline a strip's edge keeps, µm.
pub const MARGIN: i32 = 6_000;

/// One run of strip on the light board, design coordinates (y down), µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// The run's centre line.
    pub y: i32,
    /// Where it starts (data in).
    pub from: i32,
    /// Where it ends (data out).
    pub to: i32,
    /// Its LEDs.
    pub leds: u32,
}

/// A piece's strip matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    /// The strip.
    pub strip: Strip,
    /// Rows apart, µm.
    pub pitch: i32,
    /// LEDs apart along a run, µm.
    pub led_pitch: i32,
    /// The runs, in wiring order.
    pub runs: Vec<Run>,
    /// The light board's distance behind the diffuser, µm.
    pub distance: i32,
}

impl Matrix {
    /// Every run's length together, µm.
    #[must_use]
    pub fn length(&self) -> i32 {
        self.runs.iter().map(|r| (r.to - r.from).abs()).sum()
    }

    /// Every LED.
    #[must_use]
    pub fn leds(&self) -> u32 {
        self.runs.iter().map(|r| r.leds).sum()
    }

    /// Most power at full white, W (0 when the strip lists none).
    #[must_use]
    pub fn watts(&self) -> f64 {
        f64::from(self.length()) / 1_000_000.0 * f64::from(self.strip.watts_per_metre)
    }
}

/// The piece's outline as a shape (design coordinates).
fn outline_shape(piece: &Piece) -> Option<Shape> {
    let c = outline_contour(&piece.outline)?;
    let mut ring = flatten(&c, TOL_FULL);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    Some(vec![ring])
}

/// Where the horizontal line `y` crosses `rings`, as sorted x.
fn crossings(rings: &[Vec<Point>], y: i32) -> Vec<f64> {
    let mut xs = Vec::new();
    for ring in rings {
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            // Half-open in y, so a vertex on the line counts once.
            if (a.y <= y) != (b.y <= y) {
                let t = f64::from(y - a.y) / f64::from(b.y - a.y);
                xs.push(f64::from(a.x) + t * f64::from(b.x - a.x));
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs
}

/// The strip matrix for `piece` in `strip`, or `None` when the strip lists
/// no LEDs per metre, the outline can't be drawn, or no run fits.
#[must_use]
pub fn matrix(piece: &Piece, strip: &Strip) -> Option<Matrix> {
    if strip.per_metre == 0 {
        return None;
    }
    let led_pitch = i32::try_from(1_000_000 / strip.per_metre).ok()?;
    let pitch = led_pitch.max(strip.width + 2_000);
    // Where a run's centre line may go: inside by the margin and half the
    // strip.
    let inner = offset(
        &[outline_shape(piece)?],
        -(MARGIN + strip.width / 2),
        TOL_FULL,
    )
    .ok()?;
    // Less the spacer stacks the board stands on (they'd stand on the
    // strip): each disc, grown by half the strip and 0.5 mm.
    let reach = crate::pipeline::SPACER.0 / 2 + strip.width / 2 + 500;
    let discs: Vec<Shape> = crate::pipeline::spacer_centres(&piece.outline)
        .into_iter()
        .map(|c| {
            let mut ring: Vec<Point> = (0..32)
                .map(|k| {
                    let a = core::f64::consts::TAU * f64::from(k) / 32.0;
                    // The 32-gon's flats on the circle.
                    let r = f64::from(reach) / libm::cos(core::f64::consts::PI / 32.0);
                    #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
                    Point::new(
                        c.x + libm::round(r * libm::cos(a)) as i32,
                        c.y + libm::round(r * libm::sin(a)) as i32,
                    )
                })
                .collect();
            if area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        })
        .collect();
    let inner = if discs.is_empty() {
        inner
    } else {
        ll_core::ops::boolean(&inner, &discs, ll_core::ops::Bool::Difference).ok()?
    };
    let rings: Vec<Vec<Point>> = inner.iter().flatten().cloned().collect();
    let (lo, hi) = rings
        .iter()
        .flatten()
        .fold((i32::MAX, i32::MIN), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    if lo > hi {
        return None;
    }
    // Rows centred on the shape.
    let rows = (hi - lo) / pitch + 1;
    let y0 = lo + ((hi - lo) - (rows - 1) * pitch) / 2;
    let lp = f64::from(led_pitch);
    let rows_x: Vec<(i32, Vec<f64>)> = (0..rows)
        .map(|k| {
            let y = y0 + k * pitch;
            (y, crossings(&rings, y))
        })
        .collect();
    // LED centres on one column grid for every row, so the board is a
    // square matrix (WLED's 2D effects assume one): a pitch apart from
    // `phase` (a fraction of a pitch), whole LEDs inside each crossing.
    let place = |phase: f64| -> Vec<Run> {
        let mut runs = Vec::new();
        for (k, (y, xs)) in rows_x.iter().enumerate() {
            let mut row: Vec<Run> = xs
                .chunks_exact(2)
                .filter_map(|w| {
                    // Centre j at (j + phase) · pitch; its LED from half a
                    // pitch before to half after.
                    let first = libm::ceil(w[0] / lp + 0.5 - phase);
                    let last = libm::floor(w[1] / lp - 0.5 - phase);
                    if last < first {
                        return None;
                    }
                    #[expect(clippy::cast_possible_truncation, reason = "LEDs in a row")]
                    #[expect(clippy::cast_sign_loss, reason = "positive")]
                    let leds = (last - first) as u32 + 1;
                    #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
                    let from = libm::round((first + phase - 0.5) * lp) as i32;
                    let run = i32::try_from(leds).ok()? * led_pitch;
                    Some(Run {
                        y: *y,
                        from,
                        to: from + run,
                        leds,
                    })
                })
                .collect();
            // Serpentine: every other row right to left.
            if k % 2 == 1 {
                row.reverse();
                for r in &mut row {
                    core::mem::swap(&mut r.from, &mut r.to);
                }
            }
            runs.extend(row);
        }
        runs
    };
    // The grid's offset that fits the most LEDs, of 16 tried (the first
    // of equals, so a symmetric shape keeps LEDs either side of the middle).
    let runs =
        (0..16)
            .map(|k| place(0.5 + f64::from(k) / 16.0))
            .fold(Vec::new(), |best: Vec<Run>, r| {
                let n = |v: &[Run]| v.iter().map(|r| r.leds).sum::<u32>();
                if n(&r) > n(&best) { r } else { best }
            });
    if runs.is_empty() {
        return None;
    }
    // As read off the diffuser distance coupon, else 1.5 × the pitch.
    let distance = piece
        .make
        .backlight_distance_um
        .filter(|d| ll_model::project::BACKLIGHT_DISTANCE_RANGE.contains(d))
        .unwrap_or((pitch * 3 / 2 + 999) / 1_000 * 1_000);
    Some(Matrix {
        strip: *strip,
        pitch,
        led_pitch,
        runs,
        distance,
    })
}

/// The light board as a laser sheet: the outline cut (released last),
/// each run's centre line scored, with a tick across its start (where the
/// data goes in), and its kerf from `kerf`.
///
/// # Errors
/// When the outline can't be drawn or emitted.
pub fn board(piece: &Piece, m: &Matrix, kerf: crate::pipeline::Kerf) -> Result<Document, String> {
    let shape = outline_shape(piece).ok_or("the outline can't be drawn")?;
    let (cut, release) = crate::export::kerfed(&[shape], kerf)?;
    let (w, h) = piece.outline.size();
    let (dx, dy) = (w / 2 + 5_000, h / 2 + 5_000);
    let line = |a: Point, b: Point| Contour {
        start: a,
        segs: vec![Seg::Line { to: b }],
        closed: false,
    };
    let tick = m.strip.width / 2;
    let mut score = Vec::new();
    for r in &m.runs {
        score.push(line(Point::new(r.from, r.y), Point::new(r.to, r.y)));
        score.push(line(
            Point::new(r.from, r.y - tick),
            Point::new(r.from, r.y + tick),
        ));
    }
    let mv = |cs: Vec<Contour>| -> Vec<Contour> {
        cs.into_iter().map(|c| c.translated(dx, dy)).collect()
    };
    Ok(Document {
        width_um: w + 10_000,
        height_um: h + 10_000,
        paths: [
            (Op::Score, mv(score)),
            (Op::Cut, mv(cut)),
            (Op::Release, mv(release)),
        ]
        .into_iter()
        .filter(|(_, c)| !c.is_empty())
        .map(|(op, contours)| PathItem { op, contours })
        .collect(),
    })
}

/// The piece's back-light matrix: backlit, with a strip picked
/// (`make.backlight_strip`).
#[must_use]
pub fn of(piece: &Piece) -> Option<Matrix> {
    if !piece.make.backlit {
        return None;
    }
    let strip = ll_model::led::strip(piece.make.backlight_strip.as_deref()?)?;
    matrix(piece, &strip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};

    #[test]
    fn runs_keep_clear_of_the_boards_spacer_stacks() {
        for d in [120_000, 150_000, 200_000, 250_000, 290_000] {
            for strip in [
                "btf-ws2812b-eco-60-ip30",
                "btf-ws2812b-144-ip30",
                "btf-ws2812b-30-ip67",
            ] {
                let p = mandala_piece(3, d, 6_000, Wood::PLY);
                let s = ll_model::led::strip(strip).unwrap_or_else(|| unreachable!());
                let Some(m) = matrix(&p, &s) else { continue };
                let r = crate::pipeline::SPACER.0 / 2;
                for c in crate::pipeline::spacer_centres(&p.outline) {
                    for run in &m.runs {
                        // The strip's rectangle against the disc.
                        let (x0, x1) = (run.from.min(run.to), run.from.max(run.to));
                        let dx = (x0 - c.x).max(c.x - x1).max(0);
                        let dy = ((run.y - c.y).abs() - s.width / 2).max(0);
                        let gap = libm::hypot(f64::from(dx), f64::from(dy)) - f64::from(r);
                        assert!(
                            gap >= 0.0,
                            "{d} {strip}: run {run:?} hits the stack at {c:?} ({gap:.0} µm)"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn runs_fill_the_shape_in_whole_leds_and_snake() {
        let p = mandala_piece(3, 200_000, 6_000, Wood::PLY);
        let s = ll_model::led::strip("btf-ws2812b-eco-60-ip30").unwrap_or_else(|| unreachable!());
        let m = matrix(&p, &s).unwrap();
        // 60 LEDs/m: 16.666 mm apart, rows the same.
        assert_eq!((m.led_pitch, m.pitch), (16_666, 16_666));
        assert_eq!(m.distance, 25_000);
        // Every run within the circle less the margin and half the strip,
        // a whole number of LEDs long, and each row the other way.
        let r = 100_000 - MARGIN - s.width / 2;
        for run in &m.runs {
            let len = (run.to - run.from).abs();
            assert_eq!(len, i32::try_from(run.leds).unwrap() * 16_666);
            for x in [run.from, run.to] {
                let d = libm::hypot(f64::from(x), f64::from(run.y));
                assert!(d <= f64::from(r) + 50.0, "{run:?}");
            }
        }
        for w in m.runs.windows(2) {
            assert!((w[0].to > w[0].from) != (w[1].to > w[1].from), "{w:?}");
        }
        // About π (89 mm)² / pitch² LEDs, less the ends rounded down.
        let n = m.leds();
        assert!((80..=95).contains(&n), "{n}");
        // Every run's LEDs on one column grid: their edges a whole number
        // of pitches from the first run's.
        let x0 = m.runs[0].from.min(m.runs[0].to);
        for run in &m.runs {
            let off = (run.from.min(run.to) - x0).rem_euclid(16_666);
            assert!(off <= 1 || off >= 16_665, "{run:?} {off}");
        }
        // 11 W/m.
        assert!((m.watts() - f64::from(m.length()) / 1e6 * 11.0).abs() < 1e-9);
        let doc = board(&p, &m, crate::pipeline::Kerf::uniform(150)).unwrap();
        assert!(doc.paths.iter().any(|p| p.op == Op::Score));
        // No strip without LEDs per metre.
        let custom = ll_model::led::Ring {
            gap: 0,
            strip: "custom".to_owned(),
            width_um: Some(10_000),
        };
        assert!(matrix(&p, &custom.strip().unwrap()).is_none());
    }
}
