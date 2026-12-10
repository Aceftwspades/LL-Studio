//! WLED setup for a piece's LEDs (PLAN §5.2): what to type into WLED's LED
//! Preferences, a presets file with a segment per ring, the light board as
//! a WLED 2D matrix with its gaps file, and every LED's place for the
//! owner's wled-effects-studio.
//!
//! - **Order:** one data line runs from the back to the front: the light
//!   board first (WLED's 2D matrix has to start at LED 0), then the
//!   edge-lit back's ring, the gap rings from the back gap forward, and
//!   the front wash or forward ring last. A ring starts at the bottom, where the printed
//!   frame's wire channel is, and runs clockwise as seen from the front.
//! - **Pixels**, not LEDs, are what WLED counts (a WS2811 chip drives 3
//!   LEDs, cut a pixel at a time); a ring is as many whole pixels as fit
//!   round it.
//! - **Two controllers** when a piece has both a light board and rings:
//!   WLED maps the LEDs after a 2D matrix as if the matrix had no gaps,
//!   so rings behind a light board that doesn't fill its rectangle would
//!   land on the wrong LEDs. The board gets its own files in `board/`.
//! - **Power:** pixels × mA per pixel at full white (PLAN §5.3; from the
//!   maker's watts where the strip lists them), one supply per voltage
//!   sized as the bill of materials sizes it, and the limit set to the
//!   supply.
//! - Files hold no GPIO pins (they depend on the board) and the cfg file
//!   is a **hint**, not one to upload: WLED replaces its whole config with
//!   an uploaded one.

use crate::frame_print::{back_bay, back_wash, frame_printed, front_wash, wash_bay};
use crate::pipeline::{TOL_FULL, outline_contour};
use crate::scene::real_gaps;
use core::fmt::Write as _;
use ll_core::flatten::{area2, flatten};
use ll_core::geom::Point;
use ll_core::ops::{Shape, offset};
use ll_model::led::{Pixels, Strip};
use ll_model::project::Piece;

/// A light board with more LEDs than this is split over two outputs, to
/// keep the frame rate up (PLAN §5.3).
pub const SPLIT_ABOVE: u32 = 500;

/// The colour every segment starts in: a warm white.
const WARM: [u32; 3] = [255, 160, 70];

/// One ring of LEDs on the data line.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    /// What it is, in words ("Gap 2 (layers 2–3)").
    pub name: String,
    /// Its strip.
    pub strip: Strip,
    /// Its pixels.
    pub px: Pixels,
    /// Each pixel's centre, in wiring order: x right, y down (design
    /// coordinates), z behind the front layer's face, µm.
    pub points: Vec<[f64; 3]>,
    /// Its LEDs face the viewer (a forward ring), not in across the piece.
    pub forward: bool,
}

impl Ring {
    /// Its pixels.
    #[must_use]
    pub fn pixels(&self) -> u32 {
        u32::try_from(self.points.len()).unwrap_or(u32::MAX)
    }
}

/// The light board as a WLED 2D matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    /// Its strip.
    pub strip: Strip,
    /// Its pixels.
    pub px: Pixels,
    /// Columns.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// Row-major over width × height: 1 where an LED is, −1 where none is
    /// (WLED's `2d-gaps.json`).
    pub gaps: Vec<i32>,
    /// Each LED's centre, in wiring order, as for [`Ring::points`].
    pub points: Vec<[f64; 3]>,
    /// Each LED's (column, row), in wiring order.
    pub cells: Vec<(u32, u32)>,
    /// Each run's LEDs, in wiring order.
    pub runs: Vec<u32>,
    /// Its distance behind the diffuser, µm (how far its light spreads).
    pub distance: i32,
}

impl Board {
    /// The LEDs from `a` to `b` (wiring order, `b` exclusive) that aren't
    /// dark in the gaps file.
    #[must_use]
    pub fn lit_between(&self, a: u32, b: u32) -> u32 {
        let w = self.width;
        let n = self
            .cells
            .iter()
            .skip(a as usize)
            .take(b.saturating_sub(a) as usize)
            .filter(|&&(c, r)| self.gaps.get((r * w + c) as usize) == Some(&1))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The LEDs dark in the gaps file (under solid wood).
    #[must_use]
    pub fn dark(&self) -> u32 {
        u32::try_from(self.cells.len()).unwrap_or(u32::MAX) - self.lit_between(0, u32::MAX)
    }
}

/// The through-light mask (PLAN §5.4): every light board LED with no open
/// lace within its spread (the board's distance) of it, where its light
/// would only fall on solid wood, set dark in the gaps file: counted, so
/// the chain still matches the wiring, but never lit. `open` is where light
/// passes through every layer ([`crate::backlit::through_light`]'s region),
/// in design coordinates. Returns how many went dark.
pub fn mask_dark(setup: &mut Setup, open: &[Shape]) -> u32 {
    let Some(b) = setup.board.as_mut() else {
        return 0;
    };
    // The open region on a 1 mm grid over the board, by scanlines.
    const CELL: i32 = 1_000;
    let reach = b.distance.max(CELL);
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in &b.points {
        #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
        let (x, y) = (p[0] as i32, p[1] as i32);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x0 > x1 {
        return 0;
    }
    let (x0, y0) = (x0 - reach - CELL, y0 - reach - CELL);
    let nx = usize::try_from((x1 + reach + CELL - x0) / CELL + 1).unwrap_or(0);
    let ny = usize::try_from((y1 + reach + CELL - y0) / CELL + 1).unwrap_or(0);
    let rings: Vec<&Vec<Point>> = open.iter().flatten().collect();
    let mut grid = vec![false; nx * ny];
    for j in 0..ny {
        let y = y0 + i32::try_from(j).unwrap_or(0) * CELL + CELL / 2;
        let mut xs: Vec<f64> = Vec::new();
        for ring in &rings {
            for k in 0..ring.len() {
                let (a, c) = (ring[k], ring[(k + 1) % ring.len()]);
                if (a.y <= y) != (c.y <= y) {
                    let t = f64::from(y - a.y) / f64::from(c.y - a.y);
                    xs.push(f64::from(a.x) + t * f64::from(c.x - a.x));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for w in xs.chunks_exact(2) {
            // Cells whose centres lie between the crossings.
            let at = |x: f64| (x - f64::from(x0) - f64::from(CELL / 2)) / f64::from(CELL);
            #[expect(clippy::cast_possible_truncation, reason = "within the grid")]
            let (first, last) = (libm::ceil(at(w[0])) as i64, libm::floor(at(w[1])) as i64);
            let top = i64::try_from(nx).unwrap_or(0) - 1;
            for i in first.max(0)..=last.min(top) {
                if let Ok(i) = usize::try_from(i) {
                    grid[j * nx + i] = true;
                }
            }
        }
    }
    let r_cells = reach / CELL;
    let mut dark = 0;
    for (k, p) in b.points.iter().enumerate() {
        #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
        let (ci, cj) = (((p[0] as i32) - x0) / CELL, ((p[1] as i32) - y0) / CELL);
        let mut seen = false;
        'look: for dj in -r_cells..=r_cells {
            for di in -r_cells..=r_cells {
                if di * di + dj * dj > r_cells * r_cells {
                    continue;
                }
                let (i, j) = (ci + di, cj + dj);
                if let (Ok(i), Ok(j)) = (usize::try_from(i), usize::try_from(j))
                    && i < nx
                    && j < ny
                    && grid[j * nx + i]
                {
                    seen = true;
                    break 'look;
                }
            }
        }
        if !seen {
            let (c, r) = b.cells[k];
            if let Some(g) = b.gaps.get_mut((r * b.width + c) as usize) {
                *g = 0;
                dark += 1;
            }
        }
    }
    dark
}

/// A piece's LEDs as WLED sees them.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// The board WLED runs on.
    pub controller: ll_model::led::Controller,
    /// The rings, in wiring order.
    pub rings: Vec<Ring>,
    /// The light board, if any.
    pub board: Option<Board>,
    /// LEDs left out, and why.
    pub skipped: Vec<String>,
}

/// The outline grown by `by`, as one ring of points clockwise on screen
/// (y down), starting where it crosses x = 0 at the bottom.
fn loop_at(piece: &Piece, by: i32) -> Option<Vec<Point>> {
    let c = outline_contour(&piece.outline)?;
    let mut o = flatten(&c, TOL_FULL);
    if area2(&o) < 0 {
        o.reverse();
    }
    let grown = offset(&[vec![o]], by, TOL_FULL).ok()?;
    let mut ring = grown
        .into_iter()
        .flatten()
        .max_by_key(|r| area2(r).unsigned_abs())?;
    if area2(&ring) < 0 {
        ring.reverse();
    }
    // Where it crosses x = 0 lowest down (largest y).
    let n = ring.len();
    let mut best: Option<(usize, Point)> = None;
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        if (a.x <= 0) != (b.x <= 0) {
            let t = f64::from(-a.x) / f64::from(b.x - a.x);
            #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
            let y = libm::round(f64::from(a.y) + t * f64::from(b.y - a.y)) as i32;
            if best.is_none_or(|(_, p)| y > p.y) {
                best = Some((k, Point::new(0, y)));
            }
        }
    }
    let Some((k, at)) = best else {
        return Some(ring);
    };
    let mut out = vec![at];
    out.extend(ring[k + 1..].iter().copied());
    out.extend(ring[..=k].iter().copied());
    out.dedup();
    Some(out)
}

/// Pixel centres round the closed loop `ring`, `pitch` µm apart, as many
/// whole pixels as fit, the first half a pitch from the start.
fn along(ring: &[Point], pitch: f64, z: f64) -> Vec<[f64; 3]> {
    let n = ring.len();
    let seg = |k: usize| (ring[k], ring[(k + 1) % n]);
    let len: f64 = (0..n)
        .map(|k| {
            let (a, b) = seg(k);
            libm::hypot(f64::from(b.x - a.x), f64::from(b.y - a.y))
        })
        .sum();
    if pitch <= 0.0 || n < 2 {
        return Vec::new();
    }
    #[expect(clippy::cast_possible_truncation, reason = "pixels in a ring")]
    #[expect(clippy::cast_sign_loss, reason = "positive")]
    let count = libm::floor(len / pitch) as usize;
    let mut out = Vec::with_capacity(count);
    let (mut k, mut done) = (0, 0.0);
    for i in 0..count {
        #[expect(clippy::cast_precision_loss, reason = "pixels in a ring")]
        let want = (i as f64 + 0.5) * pitch;
        loop {
            let (a, b) = seg(k);
            let l = libm::hypot(f64::from(b.x - a.x), f64::from(b.y - a.y));
            if want <= done + l || k + 1 == n {
                let t = if l > 0.0 { (want - done) / l } else { 0.0 };
                out.push([
                    f64::from(a.x) + t * f64::from(b.x - a.x),
                    f64::from(a.y) + t * f64::from(b.y - a.y),
                    z,
                ]);
                break;
            }
            done += l;
            k += 1;
        }
    }
    out
}

/// A pixel's pitch along `s`, µm (0 when it lists no LEDs per metre).
fn pixel_pitch(s: &Strip, px: &Pixels) -> f64 {
    if s.per_metre == 0 {
        return 0.0;
    }
    1_000_000.0 * f64::from(px.leds_per_pixel) / f64::from(s.per_metre)
}

/// The piece's LEDs for WLED, its layers cut from `thickness` µm stock.
#[must_use]
pub fn setup(piece: &Piece, thickness: i32) -> Setup {
    use ll_print::frame::FIT;
    let t = thickness.max(1);
    let n = piece.layers.len();
    let gaps = real_gaps(piece, t);
    // Scene depths: layer i's back face, and the front layer's face.
    let z_of = |i: usize| i32::try_from(i).unwrap_or(0) * t + gaps.iter().take(i).sum::<i32>();
    let front = z_of(n.saturating_sub(1)) + t;
    let mut out = Setup {
        controller: piece.make.led_controller(),
        rings: Vec::new(),
        board: None,
        skipped: Vec::new(),
    };
    let ring = |name: String, s: Strip, by: i32, z: i32, out: &mut Setup| {
        let Some(px) = s.pixels() else {
            out.skipped.push(format!(
                "{name}: {} isn't a strip WLED drives a pixel at a time (or its pixels per metre aren't known); set it up by hand",
                if s.id == "custom" { "a custom strip" } else { s.name }
            ));
            return;
        };
        let Some(lp) = loop_at(piece, by) else {
            return;
        };
        let points = along(&lp, pixel_pitch(&s, &px), f64::from(front - z));
        if !points.is_empty() {
            out.rings.push(Ring {
                name,
                strip: s,
                px,
                points,
                forward: false,
            });
        }
    };
    if let Some(s) = back_wash(piece) {
        let bay = back_bay(piece);
        ring(
            "Edge-lit back".to_owned(),
            s,
            FIT - s.height / 2,
            -bay / 2,
            &mut out,
        );
    }
    let framed = piece.make.frame || frame_printed(piece);
    let mut by_gap: Vec<&ll_model::led::Ring> = piece.make.led_rings.iter().collect();
    by_gap.sort_by_key(|r| r.gap);
    for r in by_gap {
        let (Some(s), Ok(g)) = (r.strip(), usize::try_from(r.gap)) else {
            continue;
        };
        let Some(&depth) = gaps.get(g) else {
            continue;
        };
        let grooved = piece.make.ring_grooves && frame_printed(piece);
        let by = if grooved {
            FIT + s.height / 2
        } else if framed || !piece.make.combs {
            FIT - s.height / 2
        } else {
            ll_print::comb::SPINE + FIT + s.height / 2
        };
        ring(
            format!("Gap {} (layers {}–{})", g + 1, g + 1, g + 2),
            s,
            by,
            z_of(g) + t + depth / 2,
            &mut out,
        );
    }
    if let Some(s) = front_wash(piece) {
        ring(
            "Front wash".to_owned(),
            s,
            FIT - s.height / 2,
            front + wash_bay(piece) / 2,
            &mut out,
        );
    }
    if let Some(s) = crate::front_ring::strip(piece) {
        // Lying flat in the frame's channel round the front layer, its LEDs
        // facing forward, the strip's middle this far behind the frame's face.
        let face = front + ll_print::frame::LIP;
        ring(
            "Forward ring".to_owned(),
            s,
            crate::front_ring::centre(piece, &s),
            face - crate::front_ring::floor(piece, &s) + s.height / 2,
            &mut out,
        );
        if let Some(r) = out.rings.last_mut()
            && r.name == "Forward ring"
        {
            r.forward = true;
        }
    }
    if let Some(m) = crate::backlight::of(piece) {
        match board(piece, &m, t, front) {
            Ok(b) => out.board = Some(b),
            Err(why) => out.skipped.push(format!("Light board: {why}")),
        }
    }
    out
}

/// The light board's LEDs as a WLED 2D matrix: one column per LED pitch,
/// one row per run row, first LED top left as seen from the front, rows
/// serpentine, and −1 wherever the shape leaves no LED.
fn board(piece: &Piece, m: &crate::backlight::Matrix, t: i32, front: i32) -> Result<Board, String> {
    let px = m
        .strip
        .pixels()
        .ok_or("its strip isn't one WLED drives a pixel at a time")?;
    if px.leds_per_pixel != 1 {
        return Err(format!(
            "{} drives {} LEDs a chip, and the board's runs are laid out by LED; set it up by hand",
            px.chip, px.leds_per_pixel
        ));
    }
    // Depth: as the scene stacks it behind the diffuser.
    let per = (crate::backlit::DIFFUSER_GAP + t - 1) / t;
    let back = -per * t - crate::backlit::diffuser_thickness(piece);
    let bay = (m.distance + t - 1) / t;
    let z = back - bay * t + m.strip.height / 2;
    let lp = f64::from(m.led_pitch);
    let mut centres: Vec<(f64, i32)> = Vec::new();
    for r in &m.runs {
        let dir = if r.to >= r.from { 1.0 } else { -1.0 };
        for i in 0..r.leds {
            centres.push((f64::from(r.from) + dir * (f64::from(i) + 0.5) * lp, r.y));
        }
    }
    let xmin = centres.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
    let ymin = m.runs.iter().map(|r| r.y).min().ok_or("no runs")?;
    // The matrix module numbers rows from its own first row, which may hold
    // no run; WLED's serpentine runs row 0 left to right, so a board whose
    // first run goes right to left gets an empty row on top.
    let extra = u32::from(m.runs.first().is_some_and(|r| r.to < r.from));
    let cells: Vec<(u32, u32)> = centres
        .iter()
        .map(|&(x, y)| {
            #[expect(clippy::cast_possible_truncation, reason = "columns on a board")]
            #[expect(clippy::cast_sign_loss, reason = "from the leftmost")]
            let col = libm::round((x - xmin) / lp) as u32;
            let row = u32::try_from((y - ymin) / m.pitch.max(1)).unwrap_or(0) + extra;
            (col, row)
        })
        .collect();
    let width = cells.iter().map(|c| c.0).max().unwrap_or(0) + 1;
    let height = cells.iter().map(|c| c.1).max().unwrap_or(0) + 1;
    if !(2..=255).contains(&width) || !(2..=255).contains(&height) {
        return Err(format!(
            "a {width} × {height} matrix is one WLED won't set up (each side 2 to 255)"
        ));
    }
    let size = usize::try_from(width * height).map_err(|e| e.to_string())?;
    let mut gaps = vec![-1; size];
    for &(c, r) in &cells {
        let k = usize::try_from(r * width + c).map_err(|e| e.to_string())?;
        if gaps[k] == 1 {
            return Err("two LEDs fall in one cell".to_owned());
        }
        gaps[k] = 1;
    }
    let points = centres
        .iter()
        .map(|&(x, y)| [x, f64::from(y), f64::from(front - z)])
        .collect();
    Ok(Board {
        strip: m.strip,
        px,
        width,
        height,
        gaps,
        points,
        cells,
        runs: m.runs.iter().map(|r| r.leds).collect(),
        distance: m.distance,
    })
}

/// `s` as a JSON string.
fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A segment's colours.
fn colours(px: &Pixels) -> String {
    if px.rgbw {
        "[[0,0,0,255],[0,0,0,0],[0,0,0,0]]".to_owned()
    } else {
        format!("[[{},{},{}],[0,0,0],[0,0,0]]", WARM[0], WARM[1], WARM[2])
    }
}

/// A presets file holding one preset, "1", of `segs`.
fn presets(name: &str, segs: &[String]) -> String {
    format!(
        "{{\"0\":{{}},\"1\":{{\"n\":{},\"on\":true,\"bri\":128,\"transition\":7,\"mainseg\":0,\"seg\":[\n{}\n]}}}}\n",
        json_str(name),
        segs.join(",\n")
    )
}

/// A presets file holding presets "1", "2", … of `(name, segments)`.
fn presets_many(list: &[(&str, &[String])]) -> String {
    let mut out = String::from("{\"0\":{}");
    for (k, (name, segs)) in list.iter().enumerate() {
        let _ = write!(
            out,
            ",\"{}\":{{\"n\":{},\"on\":true,\"bri\":128,\"transition\":7,\"mainseg\":0,\"seg\":[\n{}\n]}}",
            k + 1,
            json_str(name),
            segs.join(",\n")
        );
    }
    out.push_str("}\n");
    out
}

/// One WLED output: consecutive rings on the same chip and voltage.
struct Output {
    start: u32,
    len: u32,
    /// Its pixels that can light (a light board's under solid wood are
    /// dark): what the supply is sized for.
    lit: u32,
    px: Pixels,
    volts: u32,
}

/// The supply, mA, for `ma` drawn at `volts` (the bill of materials'
/// sizes, with a fifth to spare).
fn supply_ma(ma: u64, volts: u32) -> u64 {
    #[expect(clippy::cast_precision_loss, reason = "a strip's current")]
    let watts = ma as f64 / 1000.0 * f64::from(volts);
    u64::from(crate::export::led_supply_amps(watts, volts)) * 1000
}

/// The cfg hint: `hw.led` with the total, the current limit and each
/// output (no pins), plus `matrix` for a board.
fn cfg_hint(outputs: &[Output], matrix: Option<&Board>) -> (String, Vec<String>) {
    let total: u32 = outputs.iter().map(|o| o.len).sum();
    // Each voltage's draw and its supply.
    let mut volts: Vec<(u32, u64)> = Vec::new();
    for o in outputs {
        let ma = u64::from(o.lit) * u64::from(o.px.ma_per_pixel);
        match volts.iter_mut().find(|v| v.0 == o.volts) {
            Some(v) => v.1 += ma,
            None => volts.push((o.volts, ma)),
        }
    }
    let supplies: Vec<(u32, u64, u64)> = volts
        .iter()
        .map(|&(v, ma)| (v, ma, supply_ma(ma, v)))
        .collect();
    let maxpwr: u64 = supplies.iter().map(|s| s.2).sum::<u64>().min(65_000);
    let ledma = outputs.first().map_or(55, |o| o.px.ma_per_pixel);
    let same = outputs.iter().all(|o| o.px.ma_per_pixel == ledma);
    let mut ins = Vec::new();
    let mut words = Vec::new();
    for (k, o) in outputs.iter().enumerate() {
        let (_, draw, supply) = supplies
            .iter()
            .copied()
            .find(|s| s.0 == o.volts)
            .unwrap_or((o.volts, 1, 0));
        let own = u64::from(o.lit) * u64::from(o.px.ma_per_pixel);
        let share = (supply * own / draw.max(1)).min(65_000);
        ins.push(format!(
            "{{\"start\":{},\"len\":{},\"type\":{},\"order\":0,\"rev\":false,\"skip\":0,\"ledma\":{},\"maxpwr\":{share}}}",
            o.start, o.len, o.px.wled_type, o.px.ma_per_pixel
        ));
        words.push(format!(
            "LED output {}: {} ({}), start {}, length {}, colour order GRB, {} mA per LED, any free GPIO.",
            k + 1,
            o.px.chip,
            if o.px.wled_type == 30 {
                "WLED's \"SK6812/WS2814 RGBW\""
            } else {
                "WLED's \"WS281x\""
            },
            o.start,
            o.len,
            o.px.ma_per_pixel
        ));
    }
    for (v, ma, supply) in &supplies {
        #[expect(clippy::cast_precision_loss, reason = "a strip's current")]
        let a = *ma as f64 / 1000.0;
        words.push(format!(
            "{v} V: up to {a:.1} A at full white; a {} A supply, and WLED's maximum current set to {} mA{}.",
            supply / 1000,
            supply,
            if supplies.len() > 1 {
                " for this voltage's outputs (use the per-output limiter)"
            } else {
                ""
            }
        ));
    }
    let matrix_json = matrix.map_or(String::new(), |b| {
        format!(
            ",\"matrix\":{{\"mpc\":1,\"panels\":[{{\"w\":{},\"h\":{},\"x\":0,\"y\":0,\"b\":false,\"r\":false,\"v\":false,\"s\":true}}]}}",
            b.width, b.height
        )
    });
    let json = format!(
        "{{\"hw\":{{\"led\":{{\"total\":{total},\"maxpwr\":{maxpwr},\"ledma\":{},\"ins\":[\n{}\n]{matrix_json}}}}}}}\n",
        if same { ledma } else { 255 },
        ins.join(",\n")
    );
    (json, words)
}

/// The LED positions for the owner's wled-effects-studio: a JSON list of
/// `{x, y, z, i}` in LED pitches (its units), x right, y away from the
/// viewer (into the piece), z up, centred, in wiring order.
fn points_json(points: &[[f64; 3]], unit: f64) -> String {
    let (cx, cy) = centre(points);
    let rows: Vec<String> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let [x, y, z] = to_studio(*p, cx, cy, unit);
            format!("{{\"x\":{x:.3},\"y\":{y:.3},\"z\":{z:.3},\"i\":{i}}}")
        })
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n"))
}

/// The mean of `points`' x and y.
fn centre(points: &[[f64; 3]]) -> (f64, f64) {
    let n = points.len().max(1);
    #[expect(clippy::cast_precision_loss, reason = "LEDs in a piece")]
    let mean = |k: usize| points.iter().map(|p| p[k]).sum::<f64>() / n as f64;
    (mean(0), mean(1))
}

/// A point (design x, y down, z behind the front, µm) in the studio's
/// axes: x right, y away from the viewer, z up, in `unit`s about (cx, cy).
fn to_studio(p: [f64; 3], cx: f64, cy: f64, unit: f64) -> [f64; 3] {
    [(p[0] - cx) / unit, p[2] / unit, -(p[1] - cy) / unit]
}

/// Which way each of a ring's pixels faces, in the studio's axes: in
/// across the piece, square to the ring.
pub(crate) fn inward(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let n = points.len();
    let (cx, cy) = centre(points);
    (0..n)
        .map(|i| {
            let (a, b) = (points[(i + n - 1) % n], points[(i + 1) % n]);
            let (tx, ty) = (b[0] - a[0], b[1] - a[1]);
            let (mut nx, mut ny) = (ty, -tx);
            let p = points[i];
            if nx * (cx - p[0]) + ny * (cy - p[1]) < 0.0 {
                (nx, ny) = (-nx, -ny);
            }
            let l = libm::hypot(nx, ny);
            if l > 0.0 {
                [nx / l, 0.0, -ny / l]
            } else {
                [0.0, -1.0, 0.0]
            }
        })
        .collect()
}

/// One part of a studio project: its name, its pixels (design µm) and
/// which way each faces (studio axes).
pub type StudioPart<'a> = (&'a str, &'a [[f64; 3]], Vec<[f64; 3]>);

/// A wled-effects-studio project (`project.json` in a folder of its own,
/// zipped, as its File > Open project zip takes it): a shape geometry with
/// a `points` part per entry of `parts` (name, pixels, facing), in wiring
/// order, in LED pitches of `unit` µm.
///
/// # Errors
/// If the zip can't be made.
pub fn studio_project(
    folder: &str,
    parts: &[StudioPart<'_>],
    unit: f64,
) -> Result<Vec<u8>, String> {
    let all: Vec<[f64; 3]> = parts.iter().flat_map(|p| p.1.iter().copied()).collect();
    let (cx, cy) = centre(&all);
    let num = |v: f64| format!("{v:.4}");
    let list = |rows: &mut dyn Iterator<Item = [f64; 3]>| -> String {
        rows.map(|r| format!("[{},{},{}]", num(r[0]), num(r[1]), num(r[2])))
            .collect::<Vec<_>>()
            .join(",")
    };
    let items: Vec<String> = parts
        .iter()
        .map(|(name, pts, facing)| {
            format!(
                "{{\"kind\":\"points\",\"name\":{},\"params\":{{\"points\":[{}],\"normals\":[{}]}},\"pos\":[0.0,0.0,0.0],\"rot\":[0.0,0.0,0.0],\"scale\":1.0,\"reverse\":false}}",
                json_str(name),
                list(&mut pts.iter().map(|p| to_studio(*p, cx, cy, unit))),
                list(&mut facing.iter().copied())
            )
        })
        .collect();
    let project = format!(
        "{{\"geometry\":{{\"kind\":\"shape\",\"params\":{{\"parts\":[\n{}\n]}}}},\"selected\":\"\",\"options\":{{}},\"imported\":[]}}\n",
        items.join(",\n")
    );
    ll_print::threemf::zip_files(&[(&format!("{folder}/project.json"), project.as_bytes())])
}

/// The widest a depth map may be: WLED 0.15 takes a boot ledmap's width
/// and height up to 128 (later versions 255).
pub const DEPTH_MAP_MAX: u32 = 128;

/// The rings as a WLED 2D matrix (PLAN §5.2's ledmap through depth): a row
/// per ring in wiring order (the back ring on top), a column per step
/// round it from the bottom, clockwise from the front. Ring k's pixel i
/// sits in column ⌊i · width / its pixels⌋, so rings of different lengths
/// line up round the piece and each pixel is in the map once; the other
/// cells are −1. `None` with fewer than 2 rings or a ring wider than
/// [`DEPTH_MAP_MAX`]. Returns (width, height, map row-major).
#[must_use]
pub fn depth_map(rings: &[Ring]) -> Option<(u32, u32, Vec<i64>)> {
    let height = u32::try_from(rings.len()).ok()?;
    let width = rings.iter().map(Ring::pixels).max()?;
    if height < 2 || !(2..=DEPTH_MAP_MAX).contains(&width) {
        return None;
    }
    let w = usize::try_from(width).ok()?;
    let mut map = vec![-1_i64; w * rings.len()];
    let mut start = 0_i64;
    for (row, r) in rings.iter().enumerate() {
        let n = r.points.len();
        for i in 0..n {
            map[row * w + i * w / n] = start + i64::try_from(i).ok()?;
        }
        start += i64::try_from(n).ok()?;
    }
    Some((width, height, map))
}

/// The files for `setup` (paths under `wled/`) and what they say, or none
/// when the piece has no LEDs WLED can drive.
#[must_use]
pub fn files(setup: &Setup) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let mut files = Vec::new();
    let mut notes = setup.skipped.clone();
    let ring_dir = "wled/";
    let board_dir = if setup.rings.is_empty() {
        "wled/"
    } else {
        "wled/board/"
    };
    if !setup.rings.is_empty() {
        let mut outputs: Vec<Output> = Vec::new();
        let mut segs = Vec::new();
        let mut start = 0;
        let mut all = Vec::new();
        for (k, r) in setup.rings.iter().enumerate() {
            let len = r.pixels();
            segs.push(format!(
                "{{\"id\":{k},\"n\":{},\"start\":{start},\"stop\":{},\"grp\":1,\"spc\":0,\"of\":0,\"on\":true,\"rev\":false,\"fx\":0,\"col\":{}}}",
                json_str(&r.name),
                start + len,
                colours(&r.px)
            ));
            match outputs.last_mut() {
                Some(o) if o.px == r.px && o.volts == r.strip.volts => {
                    o.len += len;
                    o.lit += len;
                }
                _ => outputs.push(Output {
                    start,
                    len,
                    lit: len,
                    px: r.px,
                    volts: r.strip.volts,
                }),
            }
            all.extend(r.points.iter().copied());
            start += len;
        }
        let ctl = setup.controller;
        if segs.len() > ctl.segments as usize {
            notes.push(format!(
                "{} rings is more segments than WLED keeps on an {} ({}); the presets file has them all, but WLED drops the rest",
                segs.len(),
                ctl.name,
                ctl.segments
            ));
        }
        if outputs.len() > ctl.outputs as usize {
            notes.push(format!(
                "the rings need {} LED outputs (one per run of the same chip and voltage) and an {} has {}: put rings of one strip together, or pick a board with more",
                outputs.len(),
                ctl.name,
                ctl.outputs
            ));
        }
        let (cfg, words) = cfg_hint(&outputs, None);
        let unit = setup
            .rings
            .iter()
            .map(|r| pixel_pitch(&r.strip, &r.px))
            .fold(f64::INFINITY, f64::min);
        let mut readme = String::from(
            "WLED setup for this piece's LED rings (LL Studio)\n\n\
             One data line, back to front; each ring starts at the bottom (the wire channel) and runs clockwise as seen from the front.\n\n",
        );
        for r in &setup.rings {
            let _ = writeln!(
                readme,
                "- {}: {} pixels of {}",
                r.name,
                r.pixels(),
                r.strip.name
            );
        }
        let _ = writeln!(
            readme,
            "\nController: {} (WLED 0.15 drives {} LED outputs and keeps {} segments on it).",
            ctl.name, ctl.outputs, ctl.segments
        );
        readme.push_str("\nLED Preferences (WLED's Config > LED Preferences):\n");
        for w in &words {
            let _ = writeln!(readme, "- {w}");
        }
        readme.push_str(
            "\nThen Config > Security & Updates > Restore presets: presets.json (one preset, a segment per ring; it replaces the presets you have).\n\
             cfg_hint.json is the same settings in WLED's own form, to compare with yours: don't upload it, WLED would replace its whole config (Wi-Fi too) with it.\n\
             leds.json is every pixel's place, for wled-effects-studio's points import (units: LED pitches; y runs into the piece).\n\
             studio_project.zip opens in wled-effects-studio (File > Open project zip) as a shape with a part per ring, each LED facing in across the piece.\n",
        );
        files.push((
            format!("{ring_dir}presets.json"),
            presets("LL Studio layers", &segs).into_bytes(),
        ));
        files.push((format!("{ring_dir}cfg_hint.json"), cfg.into_bytes()));
        files.push((
            format!("{ring_dir}leds.json"),
            points_json(&all, unit).into_bytes(),
        ));
        let parts: Vec<StudioPart<'_>> = setup
            .rings
            .iter()
            .map(|r| {
                let facing = if r.forward {
                    vec![[0.0, -1.0, 0.0]; r.points.len()]
                } else {
                    inward(&r.points)
                };
                (r.name.as_str(), r.points.as_slice(), facing)
            })
            .collect();
        match studio_project("LL Studio rings", &parts, unit) {
            Ok(z) => files.push((format!("{ring_dir}studio_project.zip"), z)),
            Err(e) => notes.push(format!("the studio project couldn't be made: {e}")),
        }
        // The depth map: the rings as rows of a 2D matrix.
        if let Some((w, h, map)) = depth_map(&setup.rings) {
            let cells: Vec<String> = map.iter().map(i64::to_string).collect();
            files.push((
                format!("{ring_dir}depth/ledmap.json"),
                format!(
                    "{{\"n\":\"LL Studio depth\",\"width\":{w},\"height\":{h},\"map\":[{}]}}\n",
                    cells.join(",")
                )
                .into_bytes(),
            ));
            let rows: Vec<String> = setup
                .rings
                .iter()
                .enumerate()
                .map(|(k, r)| {
                    format!(
                        "{{\"id\":{k},\"n\":{},\"start\":0,\"stop\":{w},\"startY\":{k},\"stopY\":{},\"grp\":1,\"spc\":0,\"of\":0,\"on\":true,\"rev\":false,\"fx\":0,\"col\":{}}}",
                        json_str(&r.name),
                        k + 1,
                        colours(&r.px)
                    )
                })
                .collect();
            let whole = format!(
                "{{\"id\":0,\"n\":\"Whole piece\",\"start\":0,\"stop\":{w},\"startY\":0,\"stopY\":{h},\"grp\":1,\"spc\":0,\"of\":0,\"on\":true,\"rev\":false,\"fx\":0,\"col\":{}}}",
                colours(&setup.rings[0].px)
            );
            files.push((
                format!("{ring_dir}depth/presets.json"),
                presets_many(&[
                    ("LL Studio layers", &rows),
                    ("LL Studio whole piece", &[whole]),
                ])
                .into_bytes(),
            ));
            let _ = write!(
                readme,
                "\nDepth map (optional, instead of presets.json): lets WLED's 2D effects run round the piece (x) and through its layers (y).\n\
                 - LED Preferences > 2D Configuration: 2D Matrix, 1 panel, {w} wide × {h} high, first LED top left, horizontal, not serpentine.\n\
                 - Upload depth/ledmap.json at http://<your WLED>/edit as /ledmap.json, then restart WLED. Each ring is a row, the back ring on top; a ring shorter than {w} pixels leaves dark cells, spread round it.\n\
                 - Restore depth/presets.json: preset 1 is a segment per ring (a row each), preset 2 the whole piece as one 2D segment for 2D effects.\n\
                 - Works on WLED 0.15 and later. To go back, delete /ledmap.json, turn 2D off and restore presets.json.\n",
            );
        }
        files.push((format!("{ring_dir}README.txt"), readme.into_bytes()));
    }
    if let Some(b) = &setup.board {
        let len = u32::try_from(b.points.len()).unwrap_or(u32::MAX);
        // Over SPLIT_ABOVE LEDs, two outputs, split at the run end nearest
        // half way.
        let mut outputs = vec![Output {
            start: 0,
            len,
            lit: b.lit_between(0, len),
            px: b.px,
            volts: b.strip.volts,
        }];
        if len > SPLIT_ABOVE && setup.controller.outputs >= 2 {
            let mut at = 0_u32;
            let mut best = 0_u32;
            for n in &b.runs {
                at += n;
                if at.abs_diff(len / 2) < best.abs_diff(len / 2) {
                    best = at;
                }
            }
            if best > 0 && best < len {
                outputs = vec![
                    Output {
                        start: 0,
                        len: best,
                        lit: b.lit_between(0, best),
                        px: b.px,
                        volts: b.strip.volts,
                    },
                    Output {
                        start: best,
                        len: len - best,
                        lit: b.lit_between(best, len),
                        px: b.px,
                        volts: b.strip.volts,
                    },
                ];
            }
        }
        let (cfg, mut words) = cfg_hint(&outputs, Some(b));
        if outputs.len() == 2 {
            words.insert(
                0,
                format!(
                    "Over {SPLIT_ABOVE} LEDs, the board is fed from two outputs to keep its frame rate up: cut the data line where output 2 starts (LED {}, the start of a run) and wire that run's data in to a second GPIO.",
                    outputs[1].start
                ),
            );
        }
        let seg = format!(
            "{{\"id\":0,\"n\":\"Light board\",\"start\":0,\"stop\":{},\"startY\":0,\"stopY\":{},\"grp\":1,\"spc\":0,\"of\":0,\"on\":true,\"rev\":false,\"fx\":0,\"col\":{}}}",
            b.width,
            b.height,
            colours(&b.px)
        );
        let gaps: Vec<String> = b.gaps.iter().map(i32::to_string).collect();
        let mut readme = format!(
            "WLED setup for this piece's light board (LL Studio)\n\n\
             {} LEDs of {} in a {} × {} matrix: the first LED top left as seen from the front, rows, serpentine.\n",
            len, b.strip.name, b.width, b.height
        );
        if !setup.rings.is_empty() {
            readme.push_str(
                "This board needs its own WLED controller: WLED maps LEDs after a 2D matrix as if the matrix had no gaps, so the rings can't follow it on one line.\n",
            );
        }
        let _ = writeln!(
            readme,
            "\nController: {} (WLED 0.15 drives {} LED outputs on it).",
            setup.controller.name, setup.controller.outputs
        );
        readme.push_str("\nLED Preferences:\n");
        for w in &words {
            let _ = writeln!(readme, "- {w}");
        }
        let _ = write!(
            readme,
            "- 2D Configuration: 2D Matrix, 1 panel, {} wide × {} high, first LED top left, horizontal, serpentine.\n\n\
             Upload 2d-gaps.json at http://<your WLED>/edit (it marks the matrix cells with no LED; WLED ignores it unless it has exactly {} numbers), then restart WLED.\n\
             Then Config > Security & Updates > Restore presets: presets.json (one preset, the whole board as one segment).\n\
             cfg_hint.json is the same settings in WLED's own form, to compare with yours or for wled-effects-studio's 2D import: don't upload it to WLED.\n\
             leds.json is every LED's place, for wled-effects-studio's points import; studio_project.zip opens there as a shape (File > Open project zip), the LEDs facing you.\n",
            b.width,
            b.height,
            b.gaps.len()
        );
        files.push((
            format!("{board_dir}presets.json"),
            presets("LL Studio light board", &[seg]).into_bytes(),
        ));
        files.push((format!("{board_dir}cfg_hint.json"), cfg.into_bytes()));
        files.push((
            format!("{board_dir}2d-gaps.json"),
            format!("[{}]\n", gaps.join(",")).into_bytes(),
        ));
        files.push((
            format!("{board_dir}leds.json"),
            points_json(&b.points, pixel_pitch(&b.strip, &b.px)).into_bytes(),
        ));
        let facing = vec![[0.0, -1.0, 0.0]; b.points.len()];
        match studio_project(
            "LL Studio light board",
            &[("Light board", b.points.as_slice(), facing)],
            pixel_pitch(&b.strip, &b.px),
        ) {
            Ok(z) => files.push((format!("{board_dir}studio_project.zip"), z)),
            Err(e) => notes.push(format!("the board's studio project couldn't be made: {e}")),
        }
        files.push((format!("{board_dir}README.txt"), readme.into_bytes()));
        if !setup.rings.is_empty() {
            notes.push(
                "the light board needs its own WLED controller (wled/board/): WLED can't follow a gapped 2D matrix with more LEDs on the same line".to_owned(),
            );
        }
    }
    (files, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};
    use ll_model::led::Ring as LedRing;

    fn piece() -> Piece {
        let mut p = mandala_piece(4, 200_000, 12_000, Wood::PLY);
        p.make.led_rings = vec![
            LedRing {
                gap: 1,
                strip: "btf-ws2812b-eco-60-ip30".to_owned(),
                width_um: None,
            },
            LedRing {
                gap: 0,
                strip: "btf-ws2812b-eco-60-ip30".to_owned(),
                width_um: None,
            },
        ];
        p
    }

    /// WLED's own walk (WS2812FX::setUpMatrix, as the owner's
    /// `matrix2d.layout()` ports it): for each cell, the LED there.
    fn wled_table(w: u32, h: u32, serpentine: bool, gaps: &[i32]) -> Vec<i64> {
        let size = (w * h) as usize;
        let gaps = (gaps.len() >= size).then_some(gaps);
        let mut table = vec![-1; size];
        let mut pix = 0;
        for j in 0..h {
            for i in 0..w {
                let mut x = i;
                if serpentine && j % 2 == 1 {
                    x = w - x - 1;
                }
                let index = (j * w + x) as usize;
                let g = gaps.map(|g| g[index]);
                if g.is_none_or(|g| g > 0) {
                    table[index] = pix;
                }
                if g.is_none_or(|g| g >= 0) {
                    pix += 1;
                }
            }
        }
        table
    }

    #[test]
    fn rings_run_back_to_front_in_whole_pixels_from_the_bottom() {
        let p = piece();
        let s = setup(&p, 3_000);
        assert_eq!(s.rings.len(), 2);
        assert_eq!(s.rings[0].name, "Gap 1 (layers 1–2)");
        assert_eq!(s.rings[1].name, "Gap 2 (layers 2–3)");
        // The back gap is deeper behind the front.
        assert!(s.rings[0].points[0][2] > s.rings[1].points[0][2]);
        for r in &s.rings {
            // 60/m: a pixel every 16.67 mm, as many as fit round the ring.
            let len = crate::export::ring_length(&p);
            let n = r.pixels();
            assert!(
                n > 0 && f64::from(n) * 16_666.0 < f64::from(len) + 40_000.0,
                "{n} {len}"
            );
            // Starts at the bottom middle (y down), then heads left.
            let [x0, y0, _] = r.points[0];
            assert!(x0 < 0.0 && x0 > -17_000.0, "{x0}");
            assert!(y0 > 90_000.0, "{y0}");
            assert!(r.points[3][0] < x0);
            // Neighbours a pitch apart.
            let [a, b] = [r.points[5], r.points[6]];
            let d = libm::hypot(b[0] - a[0], b[1] - a[1]);
            assert!((d - 16_666.7).abs() < 150.0, "{d}");
        }
    }

    #[test]
    fn segments_stop_where_the_next_starts() {
        let s = setup(&piece(), 3_000);
        let (files, notes) = files(&s);
        assert!(notes.is_empty(), "{notes:?}");
        let get = |name: &str| {
            files
                .iter()
                .find(|f| f.0 == name)
                .map(|f| String::from_utf8_lossy(&f.1).into_owned())
                .unwrap_or_default()
        };
        let pre = get("wled/presets.json");
        let (a, b) = (s.rings[0].pixels(), s.rings[1].pixels());
        assert!(pre.contains(&format!("\"start\":0,\"stop\":{a},")), "{pre}");
        assert!(
            pre.contains(&format!("\"start\":{a},\"stop\":{},", a + b)),
            "{pre}"
        );
        assert!(pre.starts_with("{\"0\":{},\"1\":{"), "{pre}");
        let cfg = get("wled/cfg_hint.json");
        assert!(cfg.contains(&format!("\"total\":{}", a + b)), "{cfg}");
        // One output (same chip), BTF's 11 W/m as 37 mA a pixel, a 5 V
        // supply in whole amps.
        assert_eq!(cfg.matches("\"type\":22").count(), 1, "{cfg}");
        assert!(cfg.contains("\"ledma\":37"), "{cfg}");
        let leds = get("wled/leds.json");
        assert_eq!(leds.matches("\"i\":").count(), (a + b) as usize);
        assert!(get("wled/README.txt").contains("Restore presets"));
    }

    #[test]
    fn the_studio_project_has_a_part_per_ring() {
        let s = setup(&piece(), 3_000);
        let (files, _) = files(&s);
        let zip = files
            .iter()
            .find(|f| f.0 == "wled/studio_project.zip")
            .map(|f| f.1.clone())
            .unwrap_or_default();
        let mut a =
            zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap_or_else(|_| unreachable!());
        let mut text = String::new();
        std::io::Read::read_to_string(
            &mut a
                .by_name("LL Studio rings/project.json")
                .unwrap_or_else(|_| unreachable!()),
            &mut text,
        )
        .unwrap_or_else(|_| unreachable!());
        assert!(
            text.starts_with("{\"geometry\":{\"kind\":\"shape\""),
            "{text}"
        );
        assert_eq!(text.matches("\"kind\":\"points\"").count(), 2);
        assert!(text.contains("\"name\":\"Gap 1 (layers 1–2)\""));
        // Every pixel facing in, level: as many normals as points.
        let pts = s.rings.iter().map(|r| r.points.len()).sum::<usize>();
        assert_eq!(
            text.matches(",0.0000,").count() + text.matches(",-0.0000,").count(),
            pts
        );
    }

    #[test]
    fn a_forward_ring_ends_the_line_facing_the_viewer() {
        let mut p = piece();
        p.make.printed_frame = true;
        p.make.front_ring = Some(LedRing {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        });
        let s = setup(&p, 3_000);
        let last = s.rings.last().unwrap_or_else(|| unreachable!());
        assert_eq!(last.name, "Forward ring");
        assert!(last.forward);
        // Round the channel, outside the outline (radius 100 mm), so more
        // pixels than a gap ring's.
        assert!(last.pixels() > s.rings[0].pixels());
        let r = libm::hypot(last.points[5][0], last.points[5][1]);
        let want = 100_000.0 + f64::from(crate::front_ring::centre(&p, &last.strip));
        assert!((r - want).abs() < 1_500.0, "{r} {want}");
        let (files, _) = files(&s);
        let zip = files
            .iter()
            .find(|f| f.0 == "wled/studio_project.zip")
            .map(|f| f.1.clone())
            .unwrap_or_default();
        let mut a =
            zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap_or_else(|_| unreachable!());
        let mut text = String::new();
        std::io::Read::read_to_string(
            &mut a
                .by_name("LL Studio rings/project.json")
                .unwrap_or_else(|_| unreachable!()),
            &mut text,
        )
        .unwrap_or_else(|_| unreachable!());
        assert!(
            text.contains("[0.0000,-1.0000,0.0000]"),
            "facing the viewer"
        );
    }

    #[test]
    fn a_depth_map_puts_each_ring_on_a_row_each_pixel_once() {
        let mut p = piece();
        // A third ring of 30/m: half the pixels, spread round its row.
        p.make.led_rings.push(LedRing {
            gap: 2,
            strip: "btf-ws2812b-eco-30-ip30".to_owned(),
            width_um: None,
        });
        let s = setup(&p, 3_000);
        let (w, h, map) = depth_map(&s.rings).unwrap_or_else(|| unreachable!());
        let total: u32 = s.rings.iter().map(Ring::pixels).sum();
        assert_eq!(h, 3);
        assert_eq!(w, s.rings[0].pixels());
        assert_eq!(map.len(), (w * h) as usize);
        let mut seen: Vec<i64> = map.iter().copied().filter(|&v| v >= 0).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..i64::from(total)).collect::<Vec<_>>());
        // Row k holds ring k's pixels, in order, from column 0.
        let mut start = 0;
        for (k, r) in s.rings.iter().enumerate() {
            let row: Vec<i64> = map[k * w as usize..(k + 1) * w as usize]
                .iter()
                .copied()
                .filter(|&v| v >= 0)
                .collect();
            assert_eq!(row.len(), r.pixels() as usize);
            assert_eq!(row[0], start);
            assert!(row.windows(2).all(|p| p[1] == p[0] + 1));
            start += i64::from(r.pixels());
        }
        let (files, _) = files(&s);
        let get = |name: &str| {
            files
                .iter()
                .find(|f| f.0 == name)
                .map(|f| String::from_utf8_lossy(&f.1).into_owned())
                .unwrap_or_default()
        };
        let lm = get("wled/depth/ledmap.json");
        assert!(
            lm.starts_with(&format!(
                "{{\"n\":\"LL Studio depth\",\"width\":{w},\"height\":3,\"map\":["
            )),
            "{lm}"
        );
        let pre = get("wled/depth/presets.json");
        assert!(pre.contains("\"startY\":2,\"stopY\":3"), "{pre}");
        assert!(
            pre.contains("\"2\":{\"n\":\"LL Studio whole piece\""),
            "{pre}"
        );
        assert!(get("wled/README.txt").contains("Depth map"));
        // One ring: no depth to map.
        assert!(depth_map(&s.rings[..1]).is_none());
    }

    #[test]
    fn a_light_board_is_a_wled_matrix_its_gaps_the_whole_rectangle() {
        let mut p = mandala_piece(4, 200_000, 12_000, Wood::PLY);
        p.make.backlit = true;
        p.make.backlight_strip = Some("btf-ws2812b-eco-60-ip30".to_owned());
        let s = setup(&p, 3_000);
        let b = s.board.as_ref().unwrap_or_else(|| unreachable!());
        let m = crate::backlight::of(&p).unwrap_or_else(|| unreachable!());
        assert_eq!(b.points.len(), m.leds() as usize);
        assert_eq!(b.gaps.len(), (b.width * b.height) as usize);
        assert_eq!(
            b.gaps.iter().filter(|&&g| g == 1).count(),
            m.leds() as usize
        );
        // WLED's walk over the gaps puts LED k where the wiring has it.
        let table = wled_table(b.width, b.height, true, &b.gaps);
        for (k, &(c, r)) in b.cells.iter().enumerate() {
            assert_eq!(
                Some(table[(r * b.width + c) as usize]),
                i64::try_from(k).ok(),
                "LED {k} at {c},{r}"
            );
        }
        let (files, _) = files(&s);
        let gaps = files
            .iter()
            .find(|f| f.0 == "wled/2d-gaps.json")
            .map(|f| String::from_utf8_lossy(&f.1).into_owned())
            .unwrap_or_default();
        assert_eq!(
            gaps.trim().trim_matches(['[', ']']).split(',').count(),
            b.gaps.len()
        );
        let cfg = files
            .iter()
            .find(|f| f.0 == "wled/cfg_hint.json")
            .map(|f| String::from_utf8_lossy(&f.1).into_owned())
            .unwrap_or_default();
        assert!(
            cfg.contains(&format!("\"w\":{},\"h\":{}", b.width, b.height)),
            "{cfg}"
        );
    }

    #[test]
    fn a_big_light_board_is_fed_from_two_outputs_at_a_run_end() {
        let mut p = mandala_piece(3, 300_000, 12_000, Wood::PLY);
        p.make.backlit = true;
        p.make.backlight_strip = Some("btf-ws2812b-144-ip30".to_owned());
        let s = setup(&p, 3_000);
        let b = s.board.as_ref().unwrap_or_else(|| unreachable!());
        let total: u32 = b.runs.iter().sum();
        assert!(total > SPLIT_ABOVE, "{total}");
        let (files, _) = files(&s);
        let cfg = files
            .iter()
            .find(|f| f.0 == "wled/cfg_hint.json")
            .map(|f| String::from_utf8_lossy(&f.1).into_owned())
            .unwrap_or_default();
        assert_eq!(cfg.matches("\"start\":").count(), 2, "{cfg}");
        // Output 2 starts where a run starts, near half way.
        let ends: Vec<u32> = b
            .runs
            .iter()
            .scan(0, |a, n| {
                *a += n;
                Some(*a)
            })
            .collect();
        let at = ends
            .iter()
            .copied()
            .find(|e| cfg.contains(&format!("{{\"start\":{e},")))
            .unwrap_or_else(|| unreachable!("{cfg}"));
        assert!(at.abs_diff(total / 2) < 40, "{at} of {total}");
        // The README names the board.
        p.make.led_controller = Some("esp32c3".to_owned());
        let (files, _) = super::files(&setup(&p, 3_000));
        assert!(files.iter().any(|f| f.0 == "wled/README.txt"
            && String::from_utf8_lossy(&f.1).contains("Controller: ESP32-C3")));
    }

    #[test]
    fn rings_of_more_chips_than_the_board_has_outputs_are_warned() {
        let mut p = piece();
        p.make.led_rings[1].strip = "btf-ws2815-60-ip30".to_owned();
        p.make.led_rings.push(LedRing {
            gap: 2,
            strip: "btf-sk6812-rgbw-60-ip30".to_owned(),
            width_um: None,
        });
        p.make.led_controller = Some("esp32c3".to_owned());
        let (_, notes) = files(&setup(&p, 3_000));
        assert!(
            notes
                .iter()
                .any(|n| n.contains("3 LED outputs") && n.contains("ESP32-C3 has 2")),
            "{notes:?}"
        );
        // The owner's S3 has 4.
        p.make.led_controller = None;
        let (_, notes) = files(&setup(&p, 3_000));
        assert!(
            notes.iter().all(|n| !n.contains("LED outputs")),
            "{notes:?}"
        );
    }

    #[test]
    fn pixels_under_solid_wood_go_dark_but_stay_counted() {
        let mut p = mandala_piece(4, 200_000, 12_000, Wood::PLY);
        p.make.backlit = true;
        p.make.backlight_strip = Some("btf-ws2812b-eco-60-ip30".to_owned());
        let mut s = setup(&p, 3_000);
        let total = s.board.as_ref().map_or(0, |b| b.points.len());
        // Light gets through a 10 mm square in the middle only.
        let open = vec![vec![vec![
            Point::new(-5_000, -5_000),
            Point::new(5_000, -5_000),
            Point::new(5_000, 5_000),
            Point::new(-5_000, 5_000),
        ]]];
        let dark = mask_dark(&mut s, &open);
        let b = s.board.as_ref().unwrap_or_else(|| unreachable!());
        assert_eq!(b.dark(), dark);
        // Lit: the LEDs within the board's 25 mm spread of the square.
        let near = b
            .points
            .iter()
            .filter(|q| {
                let dx = (q[0].abs() - 5_000.0).max(0.0);
                let dy = (q[1].abs() - 5_000.0).max(0.0);
                libm::hypot(dx, dy) <= 25_000.0 - 1_500.0
            })
            .count();
        let lit = total - dark as usize;
        assert!(lit >= near && lit <= near + 12, "lit {lit} near {near}");
        assert!(dark > 0 && lit > 0);
        // Dark cells are 0 (counted), the rest of the rectangle stays −1.
        assert_eq!(b.gaps.iter().filter(|&&g| g == 0).count(), dark as usize);
        assert_eq!(b.gaps.iter().filter(|&&g| g >= 0).count(), total);
        // The supply is sized for the lit ones; the total is every LED.
        let (files, _) = files(&s);
        let cfg = files
            .iter()
            .find(|f| f.0 == "wled/cfg_hint.json")
            .map(|f| String::from_utf8_lossy(&f.1).into_owned())
            .unwrap_or_default();
        assert!(cfg.contains(&format!("\"total\":{total}")), "{cfg}");
    }

    #[test]
    fn a_board_with_rings_goes_on_its_own_controller() {
        let mut p = piece();
        p.make.backlit = true;
        p.make.backlight_strip = Some("btf-ws2812b-eco-60-ip30".to_owned());
        let (files, notes) = files(&setup(&p, 3_000));
        assert!(files.iter().any(|f| f.0 == "wled/board/2d-gaps.json"));
        assert!(files.iter().any(|f| f.0 == "wled/presets.json"));
        assert!(notes.iter().any(|n| n.contains("own WLED controller")));
    }

    #[test]
    fn strips_wled_cant_count_are_left_out_with_a_reason() {
        let mut p = piece();
        p.make.led_rings[0].strip = "cob-5mm".to_owned();
        let s = setup(&p, 3_000);
        assert_eq!(s.rings.len(), 1);
        assert!(
            s.skipped.iter().any(|w| w.contains("by hand")),
            "{:?}",
            s.skipped
        );
    }
}
