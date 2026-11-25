//! Layer labels (PLAN §6.4): single-stroke digits scored in a layer's hidden
//! area, numbering layers 1..N back to front. The front layer is never
//! labelled.
//!
//! Glyphs are seven-segment strokes on a 4 × 6 grid: readable at 4–5 mm,
//! one pass of the score layer each, nothing to fall out.

use ll_core::geom::{Contour, Point};

/// Label digit height, µm.
pub const LABEL_HEIGHT: i32 = 5_000;

/// Strokes of one digit on the 4 × 6 grid (y down).
fn strokes(d: u8) -> &'static [&'static [(i32, i32)]] {
    match d {
        0 => &[&[(0, 0), (4, 0), (4, 6), (0, 6), (0, 0)]],
        1 => &[&[(1, 1), (2, 0), (2, 6)], &[(1, 6), (3, 6)]],
        2 => &[&[(0, 0), (4, 0), (4, 3), (0, 3), (0, 6), (4, 6)]],
        3 => &[&[(0, 0), (4, 0), (4, 6), (0, 6)], &[(1, 3), (4, 3)]],
        4 => &[&[(0, 0), (0, 3), (4, 3)], &[(4, 0), (4, 6)]],
        5 => &[&[(4, 0), (0, 0), (0, 3), (4, 3), (4, 6), (0, 6)]],
        6 => &[&[(4, 0), (0, 0), (0, 6), (4, 6), (4, 3), (0, 3)]],
        7 => &[&[(0, 0), (4, 0), (2, 6)]],
        8 => &[&[(0, 0), (4, 0), (4, 6), (0, 6), (0, 0)], &[(0, 3), (4, 3)]],
        _ => &[&[(4, 3), (0, 3), (0, 0), (4, 0), (4, 6), (0, 6)]],
    }
}

/// The number `n` as open score strokes, centred at `centre`.
pub fn number(n: u32, centre: Point) -> Vec<Contour> {
    let digits: Vec<u8> = n
        .to_string()
        .bytes()
        .map(|b| b.saturating_sub(b'0'))
        .collect();
    let unit = LABEL_HEIGHT / 6;
    let advance = 6 * unit; // 4 wide + 2 gap
    let count = i32::try_from(digits.len()).unwrap_or(1);
    let width = count * advance - 2 * unit;
    let (x0, y0) = (centre.x - width / 2, centre.y - 3 * unit);
    let mut out = Vec::new();
    for (k, d) in digits.into_iter().enumerate() {
        let dx = x0 + i32::try_from(k).unwrap_or(0) * advance;
        for s in strokes(d) {
            let pts: Vec<Point> = s
                .iter()
                .map(|&(x, y)| Point::new(dx + x * unit, y0 + y * unit))
                .collect();
            if let Some((&start, rest)) = pts.split_first() {
                out.push(Contour {
                    start,
                    segs: rest
                        .iter()
                        .map(|&to| ll_core::geom::Seg::Line { to })
                        .collect(),
                    closed: false,
                });
            }
        }
    }
    out
}

/// The label's bounding box (for the hidden-area check), µm: (min, max).
pub fn bounds(n: u32, centre: Point) -> (Point, Point) {
    let pts: Vec<Point> = number(n, centre)
        .iter()
        .flat_map(|c| c.vertices().collect::<Vec<_>>())
        .collect();
    let first = pts.first().copied().unwrap_or(centre);
    let (mut lo, mut hi) = (first, first);
    for p in pts {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_has_strokes_and_labels_are_centred() {
        for n in 0..=9 {
            assert!(!number(n, Point::new(0, 0)).is_empty());
        }
        let (lo, hi) = bounds(80, Point::new(10_000, 20_000));
        assert_eq!(lo.x + hi.x, 20_000, "centred in x");
        assert_eq!(lo.y + hi.y, 40_000, "centred in y");
        assert!(hi.y - lo.y <= LABEL_HEIGHT);
        assert!(
            number(7, Point::new(0, 0)).iter().all(|c| !c.closed),
            "open strokes"
        );
    }
}
