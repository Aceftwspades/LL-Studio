//! Small integer shape helpers for the M0 test files (µm, sheet space, y down).

use ll_core::geom::{Contour, Point, Seg};

/// mm (whole or with up to 3 decimals, given as µm) → µm, for readability.
pub(crate) const fn mm(v: i32) -> i32 {
    v * 1000
}

/// An axis-aligned rectangle with its top-left corner at (x, y).
pub(crate) fn rect(x: i32, y: i32, w: i32, h: i32) -> Contour {
    Contour {
        start: Point::new(x, y),
        segs: vec![
            Seg::Line {
                to: Point::new(x + w, y),
            },
            Seg::Line {
                to: Point::new(x + w, y + h),
            },
            Seg::Line {
                to: Point::new(x, y + h),
            },
            Seg::Line {
                to: Point::new(x, y),
            },
        ],
        closed: true,
    }
}

/// A circle of diameter `d` centred on (cx, cy), as two SVG arcs (ADR-0007).
pub(crate) fn circle(cx: i32, cy: i32, d: i32) -> Contour {
    let r = d / 2;
    let arc = |to| Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    Contour {
        start: Point::new(cx + r, cy),
        segs: vec![arc(Point::new(cx - r, cy)), arc(Point::new(cx + r, cy))],
        closed: true,
    }
}

/// An open zig-zag (for the serpentine): `rows` horizontal runs of width `w`, `pitch` apart.
pub(crate) fn serpentine(x: i32, y: i32, w: i32, rows: i32, pitch: i32) -> Contour {
    let mut segs = Vec::new();
    for i in 0..rows {
        let yy = y + i * pitch;
        let (x0, x1) = if i % 2 == 0 { (x, x + w) } else { (x + w, x) };
        if i > 0 {
            segs.push(Seg::Line {
                to: Point::new(x0, yy),
            });
        }
        segs.push(Seg::Line {
            to: Point::new(x1, yy),
        });
    }
    Contour {
        start: Point::new(x, y),
        segs,
        closed: false,
    }
}
