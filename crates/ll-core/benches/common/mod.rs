//! Shared bench geometry: a lace-like layer (a square sheet with a grid of
//! hexagonal holes), integer µm, generated without trig so it is identical on
//! every platform.

use i_overlay::i_float::int::point::IntPoint;

/// One shape: CCW outer square, CW hexagonal holes.
pub(crate) fn lace(side_um: i32, cols: i32, rows: i32) -> Vec<Vec<IntPoint<i32>>> {
    let outer = vec![
        IntPoint::new(0, 0),
        IntPoint::new(side_um, 0),
        IntPoint::new(side_um, side_um),
        IntPoint::new(0, side_um),
    ];
    let pitch_x = side_um / (cols + 1);
    let pitch_y = side_um / (rows + 1);
    let r = pitch_x.min(pitch_y) * 2 / 5;
    let h = r * 866 / 1000; // r·sin 60°, integer
    let mut shape = vec![outer];
    for j in 1..=rows {
        for i in 1..=cols {
            let (cx, cy) = (i * pitch_x, j * pitch_y);
            // Clockwise hexagon (a hole).
            shape.push(vec![
                IntPoint::new(cx + r, cy),
                IntPoint::new(cx + r / 2, cy - h),
                IntPoint::new(cx - r / 2, cy - h),
                IntPoint::new(cx - r, cy),
                IntPoint::new(cx - r / 2, cy + h),
                IntPoint::new(cx + r / 2, cy + h),
            ]);
        }
    }
    shape
}

/// A noding workload without trig: `n` horizontal, `n` vertical and `n`
/// diagonal lines across a square, about 1.5·n² crossings (three lines meet
/// at many points: the degenerate case snap rounding must keep as one vertex).
pub(crate) fn lattice(side_um: i32, n: i32) -> Vec<ll_core::arrange::snap::Path> {
    use ll_core::arrange::snap::Path;
    use ll_core::geom::Point;
    let pitch = side_um / (n + 1);
    let mut paths = Vec::new();
    let mut id = 0u32;
    let mut line = |a: Point, b: Point| {
        paths.push(Path {
            source: id,
            points: vec![a, b],
            closed: false,
        });
        id += 1;
    };
    for k in 1..=n {
        let v = k * pitch;
        line(Point::new(v, 0), Point::new(v, side_um));
        line(Point::new(0, v), Point::new(side_um, v));
        line(Point::new(v, 0), Point::new(0, v));
    }
    paths
}
