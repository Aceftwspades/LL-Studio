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
