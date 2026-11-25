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

/// A Voronoi lace workload: `n` seeded random sites in a square, Voronoi
/// edges from spade's Delaunay dual (cells near the border clipped by the
/// bounding square). Integer output, so noding sees exact input.
pub(crate) fn voronoi(side_um: i32, n: usize, seed: u64) -> Vec<ll_core::arrange::snap::Path> {
    use ll_core::arrange::snap::Path;
    use ll_core::geom::Point;
    use spade::{DelaunayTriangulation, Point2, Triangulation};
    let mut rng = ll_model::rng::Rng::new(seed);
    let s = f64::from(side_um);
    let mut t: DelaunayTriangulation<Point2<f64>> = DelaunayTriangulation::new();
    for _ in 0..n {
        let p = Point2::new(rng.range_f64(0.0, s), rng.range_f64(0.0, s));
        let _ = t.insert(p);
    }
    let to_int = |v: f64| {
        #[expect(clippy::cast_possible_truncation, reason = "inside the bench square")]
        let r = v.round() as i32;
        r
    };
    let mut paths = vec![Path {
        source: 0,
        points: vec![
            Point::new(0, 0),
            Point::new(side_um, 0),
            Point::new(side_um, side_um),
            Point::new(0, side_um),
        ],
        closed: true,
    }];
    // Liang–Barsky clip of segment ab to the square [0, s]².
    let clip = |a: Point2<f64>, b: Point2<f64>| -> Option<(Point2<f64>, Point2<f64>)> {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for (p, q) in [(-dx, a.x), (dx, s - a.x), (-dy, a.y), (dy, s - a.y)] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
        (t0 < t1).then(|| {
            (
                Point2::new(a.x + t0 * dx, a.y + t0 * dy),
                Point2::new(a.x + t1 * dx, a.y + t1 * dy),
            )
        })
    };
    for (i, e) in t.undirected_voronoi_edges().enumerate() {
        let [a, b] = e.vertices();
        // Edges to infinity bound only hull cells, outside the square here.
        let (Some(a), Some(b)) = (a.position(), b.position()) else {
            continue;
        };
        let Some((a, b)) = clip(a, b) else {
            continue;
        };
        paths.push(Path {
            source: u32::try_from(i + 1).unwrap_or(u32::MAX),
            points: vec![
                Point::new(to_int(a.x), to_int(a.y)),
                Point::new(to_int(b.x), to_int(b.y)),
            ],
            closed: false,
        });
    }
    paths
}
