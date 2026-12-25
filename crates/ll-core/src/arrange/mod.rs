//! The arrangement (ARCHITECTURE §4 S2, PLAN §3.1a): noding by clustering
//! and iterated snap rounding, a half-edge face trace, and the face filter
//! that turns `open` faces into holes.

pub mod faces;
pub mod snap;

use crate::geom::Point;
use crate::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use faces::Face;

/// What the face filter made of a set of faces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    /// Holes to cut, one shape per opened face.
    pub holes: Vec<Shape>,
    /// Faces left solid because they are too small or too thin (a point on each).
    pub solid: Vec<Point>,
}

/// Face filter (PLAN §3.1a step 4). Each face becomes a hole inset by
/// `wall / 2` with corner radius `rc` (shrink by wall/2 + rc, grow by rc), so
/// neighbouring holes leave a wall of `wall` between them. Per face, no
/// global union.
///
/// - The opening radius is max(rc, g/2), never below `g / 2`: a face that
///   can't take a circle of radius wall/2 + that radius retries with
///   rc' = g/2, and is left solid if even that fails (thin lobes, slivers).
/// - `hole_min` (µm²) is tested on the resulting hole, not the face.
/// - No specks inside a hole: inner rings smaller than wall² (left by a
///   degenerate spike in the face) are dropped; the wall around an island
///   face stays.
/// - If the inset splits a face at a neck, its pieces are kept a wall apart
///   ([`spaced`]).
pub fn open_faces(
    faces: &[Face],
    wall: i32,
    rc: i32,
    g: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Opened, OpError> {
    let mut out = Opened::default();
    let half = wall / 2;
    // The opening radius is the corner radius, never below g/2 (plus twice
    // the flattening tolerance, so a hole tip exactly g wide can't come out
    // a few µm under it): a sharper hole corner would be a gap narrower than g.
    let rmin = g / 2 + 2 * tol;
    let rc = rc.max(rmin);
    for f in faces {
        let shape = vec![f.shape()];
        let open = |r: i32| -> Result<Vec<Shape>, OpError> {
            offset(&eroded(&shape, half + r, tol)?, r, tol)
        };
        let mut hole = if eroded(&shape, half + rc, tol)?.is_empty() {
            Vec::new()
        } else {
            open(rc)?
        };
        let mut corner = rc;
        if hole.is_empty() && rc > rmin {
            // Too tight for the full corner radius: the smallest allowed one.
            hole = open(rmin)?;
            corner = rmin;
        }
        if hole.len() > 1 {
            // The erosion split the face at a neck.
            hole.sort_by_key(|h| std::cmp::Reverse(total_area2(std::slice::from_ref(h))));
            let solid;
            (hole, solid) = spaced(hole, wall, corner, hole_min, tol)?;
            out.solid.extend(solid);
        }
        // Specks the offsets leave inside a hole (from a degenerate spike in
        // the face) would fall out: drop inner rings smaller than wall². Real
        // material inside a hole (the wall around an island face, which holds
        // its own hole) is always bigger than that.
        let speck = i64::from(wall) * i64::from(wall);
        for h in &mut hole {
            let outer = h.remove(0);
            h.retain(|ring| crate::flatten::area2(ring).abs() / 2 >= speck);
            h.insert(0, outer);
        }
        if hole.is_empty() || total_area2(&hole) / 2 < hole_min {
            out.solid.push(f.outer[0]);
            continue;
        }
        out.holes.extend(hole);
    }
    // Neighbours opened from adjacent faces are a wall apart, but where faces
    // overlap a little (a curve that ends just past a spoke).
    let solid;
    (out.holes, solid) = spaced(out.holes, wall, rmin, hole_min, tol)?;
    out.solid.extend(solid);
    Ok(out)
}

/// `holes` kept a wall apart, or the wood between two of them would be
/// thinner than that: the largest stays as it is, and each of the others is
/// cut back where it's nearer than `wall` to a larger one, and opened again
/// by `rc`. What's left of it under `least` µm² stays solid. (What's either
/// side of a bar, or of a neck just that wide, is a wall apart but for the
/// flattening: 4·`tol` less counts as one.) They stay in their order, and
/// those that are clear of the rest exactly as they were.
///
/// With them, a point on each that stayed solid altogether.
pub(crate) fn spaced(
    holes: Vec<Shape>,
    wall: i32,
    rc: i32,
    least: i64,
    tol: i32,
) -> Result<(Vec<Shape>, Vec<Point>), OpError> {
    struct Hole {
        area: i64,
        /// Its place among them.
        at: usize,
        /// How often it has given way.
        gave: u8,
        shape: Shape,
        grown: Option<Vec<Shape>>,
    }
    // Each time it's for a larger one that wasn't kept yet the time before,
    // so it's a few at most, unless a cut didn't do what it should.
    const MOST: u8 = 8;
    let half = (wall - 4 * tol) / 2;
    if holes.len() < 2 || half <= 0 {
        return Ok((holes, Vec::new()));
    }
    let hole = |at: usize, gave: u8, shape: Shape| Hole {
        area: total_area2(std::slice::from_ref(&shape)) / 2,
        at,
        gave,
        shape,
        grown: None,
    };
    let grow = |h: &mut Hole| -> Result<(), OpError> {
        if h.grown.is_none() {
            h.grown = Some(offset(std::slice::from_ref(&h.shape), half, tol)?);
        }
        Ok(())
    };
    // The largest last; of several as large, the first.
    let turn = |h: &Hole| (h.area, std::cmp::Reverse(h.at));
    let mut left: Vec<Hole> = holes
        .into_iter()
        .enumerate()
        .map(|(i, h)| hole(i, 0, h))
        .collect();
    left.sort_by_key(turn);
    let mut kept: Vec<((i32, i32, i32, i32), Hole)> = Vec::new();
    let mut solid = Vec::new();
    while let Some(mut h) = left.pop() {
        let b = bbox(&h.shape);
        let mut near = Vec::new();
        for (a, k) in &mut kept {
            let m = 2 * half;
            if a.2 + m < b.0 || b.2 + m < a.0 || a.3 + m < b.1 || b.3 + m < a.1 {
                continue;
            }
            grow(k)?;
            grow(&mut h)?;
            if let (Some(of_k), Some(of_h)) = (&k.grown, &h.grown)
                && !boolean(of_k, of_h, Bool::Intersect)?.is_empty()
            {
                near.push(k.shape.clone());
            }
        }
        if near.is_empty() {
            kept.push((b, h));
            continue;
        }
        // It gives way there, and what's left of it has its turn.
        let on = h.shape.first().and_then(|r| r.first()).copied();
        if h.gave == MOST {
            solid.extend(on);
            continue;
        }
        let rest = boolean(&[h.shape], &offset(&near, wall, tol)?, Bool::Difference)?;
        let before = left.len();
        for c in rest {
            let shrunk = eroded(std::slice::from_ref(&c), rc, tol)?;
            let opened = offset(&shrunk, rc, tol)?.into_iter();
            let opened = opened.map(|p| hole(h.at, h.gave + 1, p));
            left.extend(opened.filter(|h| h.area >= least));
        }
        if left.len() == before {
            solid.extend(on);
        }
        left.sort_by_key(turn);
    }
    kept.sort_by_key(|(_, h)| h.at);
    Ok((kept.into_iter().map(|(_, h)| h.shape).collect(), solid))
}

/// `shape` shrunk by `by`, less the specks the offset can leave at a
/// degenerate corner: at some distances it returns, beside the true result,
/// a piece of a few µm² where nothing should be (outside even a smaller
/// shrink), which grown back by the corner radius would be a round lobe
/// outside the face's inset, closer than a wall to its neighbour's hole.
/// Pieces under (4·tol)² are below the offset's precision, and a true one
/// that small grown back would be a hole under 6 mm² anyway, so they go.
fn eroded(shape: &[Shape], by: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let speck = 16 * i64::from(tol) * i64::from(tol);
    Ok(offset(shape, -by, tol)?
        .into_iter()
        .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= speck)
        .collect())
}

/// Bounding box of a shape.
fn bbox(s: &Shape) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in s.iter().flatten() {
        b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
    }
    b
}

#[cfg(test)]
mod tests {
    use super::faces::faces;
    use super::snap::{Path, node};
    use super::*;
    use crate::validate::{min_gap, min_width};

    /// A cell of a lattice rosette band (crossed logarithmic spirals, 220
    /// mm), in units of 10 µm, as the arrangement left it: shrunk by exactly
    /// 2.52 mm, the offset returned a 9 µm² speck beside the true result.
    #[rustfmt::skip]
    const SPECK_FACE: [(i32, i32); 188] = [
        (2007, 1542), (2006, 1539), (2008, 1539), (2026, 1537), (2043, 1536), (2060, 1534),
        (2078, 1532), (2095, 1529), (2113, 1527), (2131, 1525), (2148, 1522), (2166, 1520),
        (2184, 1517), (2202, 1515), (2220, 1512), (2238, 1509), (2256, 1506), (2275, 1503),
        (2293, 1500), (2311, 1496), (2330, 1493), (2349, 1489), (2367, 1486), (2386, 1482),
        (2405, 1478), (2424, 1474), (2443, 1470), (2462, 1466), (2481, 1462), (2500, 1457),
        (2519, 1453), (2538, 1448), (2558, 1444), (2577, 1439), (2597, 1434), (2617, 1429),
        (2636, 1423), (2656, 1418), (2676, 1413), (2696, 1407), (2716, 1402), (2736, 1396),
        (2756, 1390), (2776, 1384), (2797, 1378), (2817, 1371), (2837, 1365), (2858, 1358),
        (2878, 1352), (2899, 1345), (2920, 1338), (2941, 1331), (2961, 1324), (2982, 1317),
        (3003, 1309), (3024, 1302), (3046, 1294), (3067, 1286), (3087, 1278), (3087, 1280),
        (3097, 1301), (3106, 1322), (3115, 1343), (3124, 1364), (3133, 1386), (3142, 1407),
        (3151, 1429), (3160, 1451), (3169, 1473), (3178, 1495), (3187, 1518), (3196, 1540),
        (3204, 1563), (3213, 1586), (3221, 1609), (3230, 1632), (3238, 1655), (3247, 1678),
        (3255, 1702), (3263, 1726), (3271, 1750), (3279, 1774), (3287, 1798), (3295, 1822),
        (3303, 1847), (3311, 1871), (3318, 1896), (3326, 1920), (3326, 1921), (3316, 1938),
        (3252, 2043), (3185, 2146), (3114, 2247), (3041, 2346), (2964, 2442), (2884, 2536),
        (2810, 2617), (2814, 2589), (2815, 2582), (2814, 2589), (2810, 2617), (2810, 2618),
        (2801, 2627), (2716, 2716), (2690, 2714), (2664, 2713), (2639, 2712), (2613, 2711),
        (2587, 2710), (2562, 2708), (2537, 2707), (2511, 2705), (2486, 2703), (2461, 2702),
        (2437, 2700), (2412, 2698), (2387, 2695), (2363, 2693), (2339, 2691), (2315, 2688),
        (2291, 2686), (2267, 2683), (2243, 2680), (2220, 2677), (2196, 2674), (2173, 2671),
        (2150, 2668), (2126, 2665), (2104, 2661), (2081, 2658), (2058, 2654), (2035, 2651),
        (2034, 2650), (2036, 2630), (2038, 2607), (2040, 2585), (2042, 2562), (2044, 2540),
        (2045, 2518), (2047, 2496), (2048, 2474), (2050, 2452), (2051, 2431), (2052, 2409),
        (2053, 2387), (2054, 2366), (2055, 2345), (2055, 2324), (2056, 2302), (2056, 2281),
        (2057, 2261), (2057, 2240), (2057, 2219), (2057, 2199), (2057, 2178), (2057, 2158),
        (2057, 2137), (2057, 2117), (2056, 2097), (2056, 2077), (2055, 2057), (2055, 2038),
        (2054, 2018), (2053, 1998), (2052, 1979), (2051, 1959), (2050, 1940), (2049, 1921),
        (2048, 1902), (2046, 1883), (2045, 1864), (2043, 1845), (2042, 1827), (2040, 1808),
        (2039, 1790), (2037, 1771), (2035, 1753), (2033, 1735), (2031, 1717), (2029, 1699),
        (2027, 1681), (2024, 1663), (2022, 1646), (2020, 1628), (2017, 1611), (2015, 1593),
        (2012, 1576), (2009, 1559),
    ];

    #[test]
    fn a_speck_the_offset_leaves_doesnt_grow_into_a_lobe() {
        let outer: Vec<Point> = SPECK_FACE
            .iter()
            .map(|&(x, y)| Point::new(10 * x, 10 * y))
            .collect();
        let face = Face {
            outer,
            holes: Vec::new(),
        };
        // wall 2.5 mm, g 2.5 mm: the opening radius is g/2 + 2·tol = 1.27
        // mm, so the face is shrunk by 2.52 mm and grown back by 1.27.
        let out = open_faces(
            core::slice::from_ref(&face),
            2_500,
            1_000,
            2_500,
            6_000_000,
            10,
        )
        .unwrap();
        assert_eq!(out.holes.len(), 1);
        let inset = offset(&[face.shape()], -1_240, 10).unwrap();
        let outside =
            crate::ops::boolean(&out.holes, &inset, crate::ops::Bool::Difference).unwrap();
        assert!(
            total_area2(&outside) / 2 < 1_000,
            "{} µm² of the hole outside the face less half a wall",
            total_area2(&outside) / 2
        );
    }

    fn grid(n: i32, pitch: i32) -> Vec<Face> {
        let s = n * pitch;
        let mut paths = vec![Path {
            source: 0,
            points: vec![
                Point::new(0, 0),
                Point::new(s, 0),
                Point::new(s, s),
                Point::new(0, s),
            ],
            closed: true,
        }];
        for k in 1..n {
            let u = u32::try_from(k).unwrap();
            paths.push(Path {
                source: u,
                points: vec![Point::new(k * pitch, 0), Point::new(k * pitch, s)],
                closed: false,
            });
            paths.push(Path {
                source: 100 + u,
                points: vec![Point::new(0, k * pitch), Point::new(s, k * pitch)],
                closed: false,
            });
        }
        faces(&node(&paths))
    }

    #[test]
    fn opened_cells_leave_walls_of_the_wall_width() {
        let f = grid(4, 10_000);
        let o = open_faces(&f, 2_000, 1_000, 2_500, 6_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 16);
        assert!(o.solid.is_empty());
        // Material = a sheet larger than the grid minus the holes, so only
        // the inner walls are thin: exactly 2 mm (1.9 passes, 2.1 doesn't),
        // and every hole respects the 2.5 mm gap.
        let sheet = vec![vec![
            Point::new(-5_000, -5_000),
            Point::new(45_000, -5_000),
            Point::new(45_000, 45_000),
            Point::new(-5_000, 45_000),
        ]];
        let material =
            crate::ops::boolean(&[sheet], &o.holes, crate::ops::Bool::Difference).unwrap();
        let gaps = min_gap(&material, 2_500, 10).unwrap();
        assert!(gaps.is_empty(), "{gaps:?}");
        assert!(min_width(&material, 1_900, 10).unwrap().is_empty());
        assert!(!min_width(&material, 2_100, 10).unwrap().is_empty());
    }

    #[test]
    fn a_face_split_by_the_inset_keeps_pieces_that_are_a_wall_apart() {
        // A dumbbell: two 12 mm squares joined by a 4 mm neck. The inset
        // (wall/2 + rc) splits it; the two holes end up more than a wall
        // apart, so both are cut and no wall is thin.
        let p = |x: i32, y: i32| Point::new(x, y);
        let outer = vec![
            p(0, 0),
            p(12_000, 0),
            p(12_000, 4_000),
            p(16_000, 4_000),
            p(16_000, 0),
            p(28_000, 0),
            p(28_000, 12_000),
            p(16_000, 12_000),
            p(16_000, 8_000),
            p(12_000, 8_000),
            p(12_000, 12_000),
            p(0, 12_000),
        ];
        let f = Face {
            outer,
            holes: Vec::new(),
        };
        let o = open_faces(&[f], 2_000, 1_000, 2_500, 1_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 2);
        let sheet = vec![vec![
            p(-5_000, -5_000),
            p(33_000, -5_000),
            p(33_000, 17_000),
            p(-5_000, 17_000),
        ]];
        let m = crate::ops::boolean(&[sheet], &o.holes, crate::ops::Bool::Difference).unwrap();
        assert!(min_width(&m, 1_900, 10).unwrap().is_empty());
    }

    #[test]
    fn of_holes_closer_than_a_wall_the_smaller_gives_way() {
        // Two faces that overlap by 1 mm (an arrangement edge case): their
        // holes would be 1 mm apart instead of a 2 mm wall.
        let sq = |x: i32, w: i32| Face {
            outer: vec![
                Point::new(x, 0),
                Point::new(x + w, 0),
                Point::new(x + w, 12_000),
                Point::new(x, 12_000),
            ],
            holes: Vec::new(),
        };
        let o = open_faces(
            &[sq(0, 14_000), sq(13_000, 10_000)],
            2_000,
            1_000,
            2_500,
            1_000_000,
            10,
        )
        .unwrap();
        // The larger is 12 mm wide, the smaller 7: a mm less than 8.
        let wide = |h: &Shape| {
            let b = bbox(h);
            f64::from(b.2 - b.0) / 1_000.0
        };
        let wides: Vec<f64> = o.holes.iter().map(wide).collect();
        assert_eq!(wides.len(), 2, "{wides:?}");
        assert!((wides[0] - 12.0).abs() < 0.02, "{wides:?}");
        assert!((wides[1] - 7.0).abs() < 0.03, "{wides:?}");
        assert_eq!(o.solid, []);
        // One that leaves too little stays solid, and that's said.
        let o = open_faces(
            &[sq(0, 14_000), sq(9_000, 9_000)],
            2_000,
            1_000,
            2_500,
            30_000_000,
            10,
        )
        .unwrap();
        assert_eq!((o.holes.len(), o.solid.len()), (1, 1));
        // Correctly spaced neighbours are untouched.
        let ok = open_faces(
            &[sq(0, 12_000), sq(12_000, 12_000)],
            2_000,
            1_000,
            2_500,
            1_000_000,
            10,
        )
        .unwrap();
        assert_eq!(ok.holes.len(), 2);
    }

    #[test]
    fn small_cells_stay_solid_and_are_reported() {
        // 4 mm cells: 4 − 2 (wall) = 2 mm of hole, under the 2.5 mm gap.
        let f = grid(3, 4_000);
        let o = open_faces(&f, 2_000, 1_000, 2_500, 6_000_000, 10).unwrap();
        assert!(o.holes.is_empty());
        assert_eq!(o.solid.len(), 9);
    }

    #[test]
    fn tight_cells_fall_back_to_the_minimum_corner_radius() {
        // 6 mm cells, wall 2, rc 2: wall/2 + rc = 3 → empty; g/2 = 1.25 opens.
        let f = grid(2, 6_000);
        let o = open_faces(&f, 2_000, 2_000, 2_500, 1_000_000, 10).unwrap();
        assert_eq!(o.holes.len(), 4);
    }

    #[test]
    fn hole_min_is_tested_on_the_hole() {
        // 10 mm cells → 8 mm holes (≈ 62 mm² with rounded corners).
        let f = grid(1, 10_000);
        assert_eq!(
            open_faces(&f, 2_000, 1_000, 2_500, 70_000_000, 10)
                .unwrap()
                .solid
                .len(),
            1
        );
        assert_eq!(
            open_faces(&f, 2_000, 1_000, 2_500, 50_000_000, 10)
                .unwrap()
                .holes
                .len(),
            1
        );
    }
}
