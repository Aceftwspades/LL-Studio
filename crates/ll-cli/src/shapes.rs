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

/// A rounded rectangle (corner radius `r` ≥ 0), clockwise on screen, arcs per ADR-0007.
pub(crate) fn rounded_rect(x: i32, y: i32, w: i32, h: i32, r: i32) -> Contour {
    if r <= 0 {
        return rect(x, y, w, h);
    }
    let arc = |to| Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    let line = |to| Seg::Line { to };
    Contour {
        start: Point::new(x + r, y),
        segs: vec![
            line(Point::new(x + w - r, y)),
            arc(Point::new(x + w, y + r)),
            line(Point::new(x + w, y + h - r)),
            arc(Point::new(x + w - r, y + h)),
            line(Point::new(x + r, y + h)),
            arc(Point::new(x, y + h - r)),
            line(Point::new(x, y + r)),
            arc(Point::new(x + r, y)),
        ],
        closed: true,
    }
}

/// A bending former: a circular cap of radius `r` (chord at most `max_chord`)
/// standing on a `base`-high strip, with its chord centre at (cx, chord_y).
pub(crate) fn former(cx: i32, chord_y: i32, r: i32, max_chord: i32, base: i32) -> Contour {
    let half = (max_chord / 2).min(r);
    // Cap height h = r − √(r² − half²), from integers.
    let inner = i64::from(r) * i64::from(r) - i64::from(half) * i64::from(half);
    let root = i32::try_from(isqrt(inner)).unwrap_or(0);
    let h = r - root;
    let (left, right) = (
        Point::new(cx - half, chord_y),
        Point::new(cx + half, chord_y),
    );
    let top = Point::new(cx, chord_y - h);
    let arc = |to| Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    Contour {
        start: left,
        // Two arcs through the top point keep each under 180°.
        segs: vec![
            arc(top),
            arc(right),
            Seg::Line {
                to: Point::new(cx + half, chord_y + base),
            },
            Seg::Line {
                to: Point::new(cx - half, chord_y + base),
            },
            Seg::Line { to: left },
        ],
        closed: true,
    }
}

/// Integer square root (floor).
pub(crate) fn isqrt(n: i64) -> i64 {
    if n < 2 {
        return n.max(0);
    }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Swaps x and y about the origin (x0, y0): turns a vertical pattern horizontal.
pub(crate) fn transpose(c: &Contour, x0: i32, y0: i32) -> Contour {
    let t = |p: Point| Point::new(x0 + (p.y - y0), y0 + (p.x - x0));
    Contour {
        start: t(c.start),
        segs: c
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Line { to } => Seg::Line { to: t(to) },
                // A reflection reverses the turning direction.
                Seg::Arc {
                    to,
                    radius,
                    large,
                    clockwise,
                } => Seg::Arc {
                    to: t(to),
                    radius,
                    large,
                    clockwise: !clockwise,
                },
            })
            .collect(),
        closed: c.closed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_is_exact_floor() {
        for n in [0i64, 1, 2, 3, 4, 15, 16, 17, 1_000_000, 999_999] {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "{n}");
        }
    }

    #[test]
    fn former_cap_height() {
        // R50, chord 80: h = 50 − √(2500 − 1600) = 20 mm.
        let f = former(0, 100_000, 50_000, 80_000, 10_000);
        let top = f.vertices().map(|p| p.y).min().unwrap();
        assert_eq!(100_000 - top, 20_000);
    }
}
