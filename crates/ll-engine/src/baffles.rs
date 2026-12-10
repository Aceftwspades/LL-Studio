//! Pixel baffles for a light board (PLAN §5.4: "optional laser-cut
//! egg-crate baffles for a crisp pixel-art look"): slats of the piece's
//! wood standing on the light board up to the diffuser, one wall between
//! every two rows of LEDs and every two columns, so each LED lights its
//! own square of the diffuser.
//!
//! - **The grid is the board's:** horizontal slats lie between the strip
//!   runs, vertical ones between LED columns (the runs share one column
//!   grid, [`crate::backlight`]). A slat runs where there's an LED cell on
//!   either side of it, 6 mm past the last, and stops clear of the spacer
//!   stacks the diffuser stands on.
//! - **Egg-crate joints:** each horizontal slat has a slot from its top at
//!   every vertical slat it crosses, each vertical slat one from its
//!   bottom, each half the height and 0.2 mm more, [`SLOT_FIT`] wider than
//!   the wood. Vertical slats cross the strips: a notch at the bottom
//!   clears each one.
//! - **Height:** the real gap between board and diffuser (whole spacer
//!   discs) less 0.5 mm.
//! - **Labels:** H1, H2… top to bottom and V1, V2… left to right, scored on
//!   the half the slots leave whole.

use crate::backlight::Matrix;
use crate::pipeline::Kerf;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_model::project::Piece;
use std::collections::BTreeSet;

/// How far a slat reaches past its last cell, µm: an end slot keeps 4 mm
/// of wood outside it.
pub const EXTEND: i32 = 6_000;
/// A slot's width over the wood's thickness, µm.
pub const SLOT_FIT: i32 = 150;
/// The labels' capitals, µm.
const CAP: i32 = 3_500;
/// Room round each slat on the sheet, µm.
const GAP: i32 = 3_000;
/// The sheet's margin, µm.
const MARGIN: i32 = 5_000;
/// The shortest slat worth cutting, µm.
const SHORTEST: i32 = 12_000;

/// One slat (design coordinates, y down): along x at `at` (horizontal) or
/// along y at `at` (vertical), from `from` to `to`; slots and notches as
/// distances from `from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slat {
    /// Its name: H1… or V1….
    pub name: String,
    /// Between rows (along x), else between columns (along y).
    pub horizontal: bool,
    /// Its line's y (horizontal) or x (vertical).
    pub at: i32,
    /// Where it starts and ends along its line.
    pub from: i32,
    /// Where it ends.
    pub to: i32,
    /// Slots for the slats it crosses, from `from`.
    pub slots: Vec<i32>,
    /// Notches over the strips it crosses (vertical only), from `from`.
    pub notches: Vec<i32>,
}

impl Slat {
    /// Its length, µm.
    #[must_use]
    pub fn length(&self) -> i32 {
        self.to - self.from
    }
}

/// The baffles for board `m`: every slat and their height, for wood
/// `thick` µm thick, the board on stacks of discs that thick.
#[must_use]
pub fn baffles(piece: &Piece, m: &Matrix, thick: i32) -> (Vec<Slat>, i32) {
    let t = thick.max(1);
    let height = (m.distance + t - 1) / t * t - 500;
    let lp = m.led_pitch;
    // Every LED's cell: (column, row).
    let mut centres = Vec::new();
    for r in &m.runs {
        let dir = if r.to >= r.from { 1 } else { -1 };
        for i in 0..i32::try_from(r.leds).unwrap_or(0) {
            centres.push((r.from + dir * (i * lp + lp / 2), r.y));
        }
    }
    let Some(xmin) = centres.iter().map(|c| c.0).min() else {
        return (Vec::new(), height);
    };
    let ymin = m.runs.iter().map(|r| r.y).min().unwrap_or(0);
    let pitch = m.pitch.max(1);
    let cells: BTreeSet<(i32, i32)> = centres
        .iter()
        .map(|&(x, y)| ((x - xmin + lp / 2) / lp, (y - ymin) / pitch))
        .collect();
    let has = |c: i32, r: i32| cells.contains(&(c, r));
    let cmax = cells.iter().map(|c| c.0).max().unwrap_or(0);
    let rmax = cells.iter().map(|c| c.1).max().unwrap_or(0);
    let cx = |c: i32| xmin + c * lp;
    let ry = |r: i32| ymin + r * pitch;
    // Runs of consecutive true values in 0..=n as (first, last).
    let spans = |n: i32, on: &dyn Fn(i32) -> bool| {
        let mut out = Vec::new();
        let mut start = None;
        for k in 0..=n + 1 {
            match (on(k) && k <= n, start) {
                (true, None) => start = Some(k),
                (false, Some(s)) => {
                    out.push((s, k - 1));
                    start = None;
                }
                _ => {}
            }
        }
        out
    };
    let mut raw: Vec<(bool, i32, i32, i32)> = Vec::new();
    for b in 0..=rmax + 1 {
        let y = ry(b) - pitch / 2;
        for (c0, c1) in spans(cmax, &|c| has(c, b - 1) || has(c, b)) {
            raw.push((true, y, cx(c0) - lp / 2 - EXTEND, cx(c1) + lp / 2 + EXTEND));
        }
    }
    for b in 0..=cmax + 1 {
        let x = cx(b) - lp / 2;
        for (r0, r1) in spans(rmax, &|r| has(b - 1, r) || has(b, r)) {
            raw.push((
                false,
                x,
                ry(r0) - pitch / 2 - EXTEND,
                ry(r1) + pitch / 2 + EXTEND,
            ));
        }
    }
    // Clear of the spacer stacks: a slat's line through a stack's disc,
    // grown by half the wood and 0.5 mm, is cut there.
    let reach = f64::from(crate::pipeline::SPACER.0 / 2 + t / 2 + 500);
    let stacks = crate::pipeline::spacer_centres(&piece.outline);
    let mut lines: Vec<(bool, i32, i32, i32)> = Vec::new();
    for (h, at, from, to) in raw {
        let mut pieces = vec![(from, to)];
        for s in &stacks {
            let (across, along) = if h { (s.y, s.x) } else { (s.x, s.y) };
            let d = f64::from((at - across).abs());
            if d >= reach {
                continue;
            }
            #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
            let half = libm::sqrt(reach * reach - d * d).ceil() as i32;
            let (a, b) = (along - half, along + half);
            pieces = pieces
                .into_iter()
                .flat_map(|(p, q)| {
                    if b <= p || a >= q {
                        vec![(p, q)]
                    } else {
                        vec![(p, a.min(q)), (b.max(p), q)]
                    }
                })
                .filter(|(p, q)| q - p >= SHORTEST)
                .collect();
        }
        lines.extend(pieces.into_iter().map(|(p, q)| (h, at, p, q)));
    }
    // Slots where slats cross; notches where vertical slats cross strips.
    let mut slats: Vec<Slat> = Vec::new();
    let (mut hn, mut vn) = (0, 0);
    let mut sorted = lines.clone();
    sorted.sort_by_key(|l| (!l.0, l.1, l.2));
    for &(h, at, from, to) in &sorted {
        let slots: Vec<i32> = lines
            .iter()
            .filter(|o| o.0 != h && o.1 > from && o.1 < to && at > o.2 && at < o.3)
            .map(|o| o.1 - from)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let notches = if h {
            Vec::new()
        } else {
            m.runs
                .iter()
                .filter(|r| {
                    // Over the strip, its ends too: the slat is the wood's
                    // thickness wide.
                    r.from.min(r.to) - t / 2 <= at
                        && at <= r.from.max(r.to) + t / 2
                        && r.y > from
                        && r.y < to
                })
                .map(|r| r.y - from)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        let name = if h {
            hn += 1;
            format!("H{hn}")
        } else {
            vn += 1;
            format!("V{vn}")
        };
        slats.push(Slat {
            name,
            horizontal: h,
            at,
            from,
            to,
            slots,
            notches,
        });
    }
    (slats, height)
}

/// The assembly step's words for the baffles, if the piece has them
/// (starting with a space).
#[must_use]
pub fn step(piece: &Piece, m: &Matrix, thick: i32) -> String {
    if !piece.make.baffles {
        return String::new();
    }
    let (slats, height) = baffles(piece, m, thick);
    let (h, v) = slats.iter().fold(
        (0, 0),
        |(h, v), s| {
            if s.horizontal { (h + 1, v) } else { (h, v + 1) }
        },
    );
    format!(
        " Pixel baffles (baffles_*.svg): paint the {} slats black on both faces. Stand the horizontal ones (H1 to H{h}, top to bottom) on the board between the strips, slots up; lower the vertical ones (V1 to V{v}, left to right) onto them, slots down, each notch over a strip, so they lock in a grid; then the diffuser goes on the stacks and rests on the grid's {} mm top edge.",
        slats.len(),
        ll_export::svg::write::mm(height)
    )
}

/// A rectangle from (x0, y0) to (x1, y1), y up, counter-clockwise.
fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]
}

/// One slat as material in its own frame (x along it from 0, y up from its
/// bottom edge): its rectangle less its slots and notches.
///
/// # Errors
/// When a boolean fails.
pub fn slat_shape(
    s: &Slat,
    height: i32,
    thick: i32,
    strip: (i32, i32),
) -> Result<Vec<Shape>, String> {
    let w = (thick + SLOT_FIT) / 2;
    let depth = height / 2 + 200;
    let mut cuts: Vec<Shape> = s
        .slots
        .iter()
        .map(|&p| {
            if s.horizontal {
                vec![rect(p - w, height - depth, p + w, height + 1_000)]
            } else {
                vec![rect(p - w, -1_000, p + w, depth)]
            }
        })
        .collect();
    let half = (strip.0 + 1_000) / 2;
    cuts.extend(
        s.notches
            .iter()
            .map(|&p| vec![rect(p - half, -1_000, p + half, strip.1 + 500)]),
    );
    boolean(
        &[vec![rect(0, 0, s.length(), height)]],
        &cuts,
        Bool::Difference,
    )
    .map_err(|e| e.to_string())
}

/// The slats laid out on sheets of `stock`, longest first in shelves, each
/// cut (kerf-compensated) with its name scored on its whole half: the
/// sheets as documents.
///
/// # Errors
/// When a slat is longer than the sheet, or a boolean or the text fails.
pub fn sheets(
    slats: &[Slat],
    height: i32,
    thick: i32,
    strip: (i32, i32),
    stock: (i32, i32),
    kerf: Kerf,
) -> Result<Vec<Document>, String> {
    let room = (stock.0 - 2 * MARGIN, stock.1 - 2 * MARGIN);
    let mut order: Vec<&Slat> = slats.iter().collect();
    order.sort_by_key(|s| core::cmp::Reverse(s.length()));
    // Each sheet: its slats' places (x, y of the slat's top-left corner).
    let mut pages: Vec<Vec<(&Slat, i32, i32)>> = Vec::new();
    let (mut x, mut y) = (0, 0);
    for s in order {
        if s.length() > room.0 || height > room.1 {
            return Err(format!(
                "slat {} is {} mm long, longer than the sheet",
                s.name,
                ll_export::svg::write::mm(s.length())
            ));
        }
        if pages.is_empty() || x + s.length() > room.0 {
            x = 0;
            y += height + GAP;
            if pages.is_empty() || y + height > room.1 {
                pages.push(Vec::new());
                y = 0;
            }
        }
        if let Some(p) = pages.last_mut() {
            p.push((s, MARGIN + x, MARGIN + y));
        }
        x += s.length() + GAP;
    }
    let mut docs = Vec::new();
    for page in pages {
        let mut material: Vec<Shape> = Vec::new();
        let mut score: Vec<Contour> = Vec::new();
        for &(s, x0, y0) in &page {
            // Slat frame (y up from its bottom) to the sheet (y down).
            let place = |p: Point| Point::new(x0 + p.x, y0 + height - p.y);
            for sh in slat_shape(s, height, thick, strip)? {
                let mut placed: Shape = sh
                    .iter()
                    .map(|ring| ring.iter().map(|&p| place(p)).collect())
                    .collect();
                for ring in &mut placed {
                    ring.reverse();
                }
                material.push(placed);
            }
            // The name on the whole half, in the widest stretch between
            // slots.
            let label = ll_gen::text::line(&s.name, CAP)?;
            let mut marks: Vec<i32> = s.slots.clone();
            marks.extend(&s.notches);
            marks.push(0);
            marks.push(s.length());
            marks.sort_unstable();
            let (a, b) = marks
                .windows(2)
                .map(|w| (w[0], w[1]))
                .max_by_key(|(a, b)| b - a)
                .unwrap_or((0, s.length()));
            let u = (a + b - label.width) / 2;
            let v = if s.horizontal {
                1_200
            } else {
                height - 1_200 - CAP
            };
            for g in &label.shapes {
                for ring in g {
                    let pts: Vec<Point> = ring
                        .iter()
                        .map(|p| place(Point::new(u + p.x, v + p.y)))
                        .collect();
                    if let Some(c) = Contour::polygon(&pts) {
                        score.push(c);
                    }
                }
            }
        }
        let (cut, release) = crate::export::kerfed(&material, kerf)?;
        docs.push(Document {
            width_um: stock.0,
            height_um: stock.1,
            paths: [(Op::Score, score), (Op::Cut, cut), (Op::Release, release)]
                .into_iter()
                .filter(|(_, c)| !c.is_empty())
                .map(|(op, contours)| PathItem { op, contours })
                .collect(),
        });
    }
    Ok(docs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};

    fn board() -> (Piece, Matrix) {
        let mut p = mandala_piece(3, 200_000, 6_000, Wood::PLY);
        p.make.backlit = true;
        p.make.backlight_strip = Some("btf-ws2812b-eco-60-ip30".to_owned());
        let m = crate::backlight::of(&p).unwrap_or_else(|| unreachable!());
        (p, m)
    }

    #[test]
    fn slats_wall_every_row_and_column_and_interlock() {
        let (p, m) = board();
        let (slats, height) = baffles(&p, &m, 3_000);
        // 25 mm behind the diffuser on 3 mm discs: 27 mm of discs.
        assert_eq!(height, 27_000 - 500);
        let rows: BTreeSet<i32> = m.runs.iter().map(|r| r.y).collect();
        // A wall between each two rows, and outside the first and last.
        let h: BTreeSet<i32> = slats
            .iter()
            .filter(|s| s.horizontal)
            .map(|s| s.at)
            .collect();
        assert_eq!(h.len(), rows.len() + 1);
        for (a, b) in rows.iter().zip(rows.iter().skip(1)) {
            assert!(h.contains(&((a + b) / 2)), "{a} {b}");
        }
        // Every crossing is slotted on both slats, from opposite edges.
        let mut crossings = 0;
        for a in slats.iter().filter(|s| s.horizontal) {
            for b in slats.iter().filter(|s| !s.horizontal) {
                if b.at > a.from && b.at < a.to && a.at > b.from && a.at < b.to {
                    crossings += 1;
                    assert!(a.slots.contains(&(b.at - a.from)), "{} {}", a.name, b.name);
                    assert!(b.slots.contains(&(a.at - b.from)), "{} {}", a.name, b.name);
                }
            }
        }
        assert!(crossings > 60, "{crossings}");
        // Vertical slats are notched over each strip they cross.
        assert!(
            slats
                .iter()
                .filter(|s| !s.horizontal)
                .all(|s| !s.notches.is_empty())
        );
        // Clear of the stacks.
        let reach = crate::pipeline::SPACER.0 / 2 + 1_500 + 500;
        for s in &slats {
            for c in crate::pipeline::spacer_centres(&p.outline) {
                let (across, along) = if s.horizontal { (c.y, c.x) } else { (c.x, c.y) };
                let near = (s.at - across).abs() < reach && along > s.from && along < s.to;
                assert!(!near, "{} runs through the stack at {c:?}", s.name);
            }
        }
    }

    #[test]
    fn slats_lay_out_on_sheets_with_names() {
        let (p, m) = board();
        let (slats, height) = baffles(&p, &m, 3_000);
        let docs = sheets(
            &slats,
            height,
            3_000,
            (10_000, 2_000),
            (304_800, 304_800),
            crate::pipeline::Kerf::uniform(150),
        )
        .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(!docs.is_empty());
        let cuts: usize = docs
            .iter()
            .flat_map(|d| &d.paths)
            .filter(|p| p.op == Op::Cut || p.op == Op::Release)
            .map(|p| p.contours.len())
            .sum();
        assert!(cuts >= slats.len(), "{cuts} cuts for {} slats", slats.len());
        assert!(
            docs.iter()
                .all(|d| d.paths.iter().any(|p| p.op == Op::Score))
        );
        // A slat is its rectangle less half its height at each slot.
        let s = slats
            .iter()
            .find(|s| s.horizontal && s.slots.len() > 2)
            .unwrap_or_else(|| unreachable!());
        let shape =
            slat_shape(s, height, 3_000, (10_000, 2_000)).unwrap_or_else(|e| unreachable!("{e}"));
        let area: i64 = shape
            .iter()
            .map(|sh| ll_core::ops::total_area2(std::slice::from_ref(sh)))
            .sum::<i64>()
            / 2;
        let full = i64::from(s.length()) * i64::from(height);
        let slot = i64::from(3_150) * i64::from(height / 2 + 200);
        let want = full - slot * i64::try_from(s.slots.len()).unwrap_or(0);
        assert!((area - want).abs() < want / 100, "{area} {want}");
    }
}
