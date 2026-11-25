//! Basic nesting (PLAN §7.2, M2a): shelf packing of rectangular part boxes
//! onto sheets, in the order given (callers pass parts in cut order, front
//! layer first, so the front sheet is cut first). Rotation, grain-aware
//! placement and NFP nesting come later (M2b, M2f).

/// Where one part went: sheet index and the box's top-left corner, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Sheet, from 0.
    pub sheet: usize,
    /// Left edge of the part's box.
    pub x: i32,
    /// Top edge of the part's box.
    pub y: i32,
}

/// Why parts couldn't be placed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NestError {
    /// A part is bigger than the usable sheet.
    #[error("part {index} ({w} × {h} µm) doesn't fit the sheet's usable {sw} × {sh} µm")]
    TooBig {
        /// Part index.
        index: usize,
        /// Part width.
        w: i32,
        /// Part height.
        h: i32,
        /// Usable sheet width.
        sw: i32,
        /// Usable sheet height.
        sh: i32,
    },
}

/// Packs boxes `(w, h)` onto sheets of `sheet` size with `margin` at the
/// edges and `gap` between parts. Shelves fill left to right, then top to
/// bottom; a part that doesn't fit the current sheet starts a new one.
pub fn shelf(
    parts: &[(i32, i32)],
    sheet: (i32, i32),
    margin: i32,
    gap: i32,
) -> Result<Vec<Placement>, NestError> {
    let (sw, sh) = (sheet.0 - 2 * margin, sheet.1 - 2 * margin);
    let mut out = Vec::with_capacity(parts.len());
    let (mut s, mut x, mut y, mut row_h) = (0usize, 0i32, 0i32, 0i32);
    for (index, &(w, h)) in parts.iter().enumerate() {
        if w > sw || h > sh {
            return Err(NestError::TooBig {
                index,
                w,
                h,
                sw,
                sh,
            });
        }
        if x > 0 && x + w > sw {
            // New shelf.
            y += row_h + gap;
            x = 0;
            row_h = 0;
        }
        if y + h > sh {
            // New sheet.
            s += 1;
            x = 0;
            y = 0;
            row_h = 0;
        }
        out.push(Placement {
            sheet: s,
            x: margin + x,
            y: margin + y,
        });
        x += w + gap;
        row_h = row_h.max(h);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: (i32, i32) = (304_800, 304_800);

    #[test]
    fn one_260mm_layer_per_12_inch_sheet() {
        let p = shelf(&[(270_000, 270_000); 3], SHEET, 5_000, 4_000).unwrap();
        assert_eq!(p.iter().map(|x| x.sheet).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!(p.iter().all(|x| (x.x, x.y) == (5_000, 5_000)));
    }

    #[test]
    fn small_parts_fill_rows_then_sheets() {
        let p = shelf(&[(8_000, 8_000); 100], SHEET, 5_000, 4_000).unwrap();
        // 294.8 mm usable: 24 per row (24·12 − 4 = 284 mm), 24 rows per sheet.
        assert_eq!(
            p.iter().filter(|x| x.sheet == 0 && x.y == 5_000).count(),
            24
        );
        assert!(p.iter().all(|x| x.sheet == 0));
        for w in p.windows(2) {
            if w[0].y == w[1].y {
                assert_eq!(w[1].x - w[0].x, 12_000);
            }
        }
    }

    #[test]
    fn a_part_too_big_is_refused() {
        assert!(matches!(
            shelf(&[(300_000, 10_000)], SHEET, 5_000, 4_000),
            Err(NestError::TooBig { index: 0, .. })
        ));
    }
}
