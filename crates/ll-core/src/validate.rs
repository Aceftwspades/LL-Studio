//! First validators (PLAN §6.3), run on material shapes.
//!
//! - **Connectivity** (Hard): a layer must be one connected sheet.
//! - **Minimum width** (Advisory): morphological opening. Material lost when
//!   shrinking by w/2 and growing back is thinner than w.
//! - **Minimum gap** (Advisory): morphological closing. Space filled when
//!   growing by g/2 and shrinking back is narrower than g.
//! - **Neck strength** (Advisory): a part held by one place that's too narrow
//!   for how far it reaches from there ([`crate::hold::weak`]).
//!
//! Regions smaller than half of (w/2)² are ignored, so the ordinary rounding of
//! convex corners isn't reported. Sharp spikes are large enough to report, and
//! they are fragile, so that is intended. A region's hairs don't count, nor do
//! they make one of the regions they join ([`regions`]).

use crate::flatten::area2;
use crate::geom::Point;
use crate::hold::{Holding, weak};
use crate::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use ll_model::issue::IssueCode;

/// One finding, before it becomes an `Issue` with subjects and an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// What was found.
    pub code: IssueCode,
    /// Where (centre of the region's bounding box), µm.
    pub at: Point,
    /// Region area, µm² (for value buckets and sorting).
    pub area: i64,
}

fn centre(shape: &Shape) -> Point {
    let pts = shape.iter().flatten();
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    // The midpoint of two i32 values always fits in i32.
    let mid = |a: i32, b: i32| i32::try_from((i64::from(a) + i64::from(b)) / 2).unwrap_or(a);
    Point::new(mid(x0, x1), mid(y0, y1))
}

/// The regions in `shapes` of at least `min_area` µm².
///
/// An offset moves an outline by a µm or two ([`crate::ops::tidied`]), so
/// growing and shrinking back leaves hairs that thin along it, and they string
/// together what's too small to report: the rounded corners all along the
/// passages of a maze were one narrow gap, in the middle of a wide one. So a
/// region that's large enough is measured again without whatever is thinner
/// than `tol` (10 µm at least), a tenth of what a laser burns away.
fn regions(
    shapes: &[Shape],
    min_area: i64,
    tol: i32,
    code: IssueCode,
) -> Result<Vec<Finding>, OpError> {
    let large = |s: &Shape| {
        let area = s.iter().map(|c| area2(c)).sum::<i64>() / 2;
        (area >= min_area).then_some(area)
    };
    let hair = (tol / 2).max(5);
    let mut out = Vec::new();
    for s in shapes.iter().filter(|s| large(s).is_some()) {
        let bare = offset(&offset(std::slice::from_ref(s), -hair, tol)?, hair, tol)?;
        out.extend(bare.iter().filter_map(|s| {
            Some(Finding {
                code,
                at: centre(s),
                area: large(s)?,
            })
        }));
    }
    out.sort_by_key(|f| (f.at.y, f.at.x));
    Ok(out)
}

/// Hard: the material must be exactly one shape.
pub fn connectivity(material: &[Shape]) -> Vec<Finding> {
    if material.len() <= 1 {
        return Vec::new();
    }
    // Report every piece except the largest (the sheet itself).
    let mut sized: Vec<(i64, &Shape)> = material
        .iter()
        .map(|s| (s.iter().map(|c| area2(c)).sum::<i64>() / 2, s))
        .collect();
    sized.sort_by_key(|(a, _)| std::cmp::Reverse(*a));
    sized
        .iter()
        .skip(1)
        .map(|(a, s)| Finding {
            code: IssueCode::NotConnected,
            at: centre(s),
            area: *a,
        })
        .collect()
}

/// Advisory: walls thinner than `w` µm.
pub fn min_width(material: &[Shape], w: i32, tol: i32) -> Result<Vec<Finding>, OpError> {
    thin_walls(material, w, 500, tol)
}

/// Where the wood is thinner than `w`, in spots of at least `least`
/// thousandths of (`w`/2)² (under that they're corners).
fn thin_walls(material: &[Shape], w: i32, least: i64, tol: i32) -> Result<Vec<Finding>, OpError> {
    let half = w / 2;
    let opened = offset(&offset(material, -half, tol)?, half, tol)?;
    let thin = boolean(material, &opened, Bool::Difference)?;
    regions(
        &thin,
        i64::from(half) * i64::from(half) * least / 1_000,
        tol,
        IssueCode::ThinWall,
    )
}

/// Advisory: parts that hang by one place too narrow for how far they reach
/// from it, as `wood` has it (PLAN §6.3's neck rule); each with its area, at
/// the place it hangs by.
pub fn thin_bridges(material: &[Shape], wood: &Holding) -> Vec<Finding> {
    let mut out: Vec<Finding> = weak(material, wood)
        .into_iter()
        .map(|h| {
            #[expect(clippy::cast_possible_truncation, reason = "a place on a sheet, in µm")]
            let round = |v: f64| v.round() as i64;
            let on = |v: f64| i32::try_from(round(v)).unwrap_or(0);
            Finding {
                code: IssueCode::ThinBridge,
                at: Point::new(on(h.at.0), on(h.at.1)),
                area: round(h.area),
            }
        })
        .collect();
    out.sort_by_key(|f| (f.at.y, f.at.x));
    out
}

/// Advisory: walls thinner than the grain-aware minimum (PLAN §6.3 neck
/// rule without the length term): a wall bridging **across** the grain needs
/// `a`·`w`, one running along it `w` (`a` = `grain_milli` / 1000; ply is 1).
///
/// Opening with an ellipse (semi-axes a·w/2 along the grain, w/2 across) is
/// exactly a circular opening of radius w/2 in coordinates shrunk by 1/a
/// along the grain, so the material is scaled, checked as [`min_width`]
/// does, and the findings are mapped back.
///
/// There the round end of a wall across the grain comes to a blunt point the
/// circle can't fill, though the wall is wide enough: half an ellipse less
/// half the circle at most, π/2·(a − 1) of (w/2)² for a wall that's just as
/// wide as it must be. Only spots larger than that count.
pub fn min_width_grain(
    material: &[Shape],
    w: i32,
    grain_milli: u32,
    grain_along_x: bool,
    tol: i32,
) -> Result<Vec<Finding>, OpError> {
    if grain_milli <= 1_000 {
        return min_width(material, w, tol);
    }
    let a = i64::from(grain_milli);
    let shrink = |v: i32| i32::try_from(i64::from(v) * 1_000 / a).unwrap_or(v);
    let grow = |v: i32| i32::try_from(i64::from(v) * a / 1_000).unwrap_or(v);
    let map = |p: Point, f: &dyn Fn(i32) -> i32| {
        if grain_along_x {
            Point::new(f(p.x), p.y)
        } else {
            Point::new(p.x, f(p.y))
        }
    };
    let scaled: Vec<Shape> = material
        .iter()
        .map(|sh| {
            sh.iter()
                .map(|ring| {
                    let mut r: Vec<Point> = ring.iter().map(|&p| map(p, &shrink)).collect();
                    r.dedup();
                    r
                })
                .collect()
        })
        .collect();
    let ends = 1_571 * (a - 1_000) / 1_000;
    Ok(thin_walls(&scaled, w, 500 + ends, tol)?
        .into_iter()
        .map(|f| Finding {
            at: map(f.at, &grow),
            area: f.area * a / 1_000,
            ..f
        })
        .collect())
}

/// Advisory: gaps narrower than `g` µm.
pub fn min_gap(material: &[Shape], g: i32, tol: i32) -> Result<Vec<Finding>, OpError> {
    let half = g / 2;
    let closed = offset(&offset(material, half, tol)?, -half, tol)?;
    let narrow = boolean(&closed, material, Bool::Difference)?;
    regions(
        &narrow,
        i64::from(half) * i64::from(half) / 2,
        tol,
        IssueCode::NarrowGap,
    )
}

/// tan 30°, the design viewing angle (PLAN §6.4), in parts per million.
pub const TAN_VIEW_PPM: i64 = 577_350;

/// Smallest exposed area reported for a hidden feature, µm² (0.25 mm²):
/// below this it is flattening noise, not a feature you can see.
const HIDDEN_SLACK: i64 = 250_000;

/// What of `features` shows past `cover`, the wood of a layer `depth` µm in
/// front of them, looking at up to 30° from straight on: every place with no
/// wood right in front of it, or less than `depth`·tan 30° to one side.
///
/// (So a place is hidden if a circle of that radius round it is all wood.
/// The circles of all the places in `features` make up `features` grown by
/// it. What's open in there, grown back, shows.)
fn seen_past(
    features: &[Shape],
    cover: &[Shape],
    depth: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let by = i32::try_from(i64::from(depth) * TAN_VIEW_PPM / 1_000_000)
        .map_err(|_| OpError::OutOfRange)?;
    let open = boolean(&offset(features, by, tol)?, cover, Bool::Difference)?;
    if open.is_empty() {
        return Ok(open);
    }
    boolean(features, &offset(&open, by, tol)?, Bool::Intersect)
}

/// Advisory: what's put on a layer to build the piece with (`features`: its
/// spacers, pins and number) must be on the layer's own wood, and out of
/// sight behind one of the `covers`: the wood of each layer in front, the
/// nearest first, and how far in front it is, µm. One finding for each that
/// isn't.
pub fn hidden(
    features: &[Shape],
    layer: &[Shape],
    covers: &[(&[Shape], i32)],
    tol: i32,
) -> Result<Vec<Finding>, OpError> {
    if features.is_empty() {
        return Ok(Vec::new());
    }
    let mut seen = features.to_vec();
    for &(cover, depth) in covers {
        // (Nearly always it's the nearest that hides them all.)
        if seen.is_empty() {
            break;
        }
        seen = seen_past(&seen, cover, depth, tol)?;
    }
    let off_the_wood = boolean(features, layer, Bool::Difference)?;
    let mut out = Vec::new();
    if seen.is_empty() && off_the_wood.is_empty() {
        return Ok(out);
    }
    let wrong = boolean(&seen, &off_the_wood, Bool::Union)?;
    for f in features {
        let exposed = boolean(std::slice::from_ref(f), &wrong, Bool::Intersect)?;
        let a = total_area2(&exposed) / 2;
        if a >= HIDDEN_SLACK {
            out.push(Finding {
                code: IssueCode::FeatureVisible,
                at: centre(f),
                area: a,
            });
        }
    }
    out.sort_by_key(|f| (f.at.y, f.at.x));
    Ok(out)
}

/// Glue kept this far from every hole edge, µm (squeeze-out; PLAN §6.5).
pub const GLUE_SQUEEZE: i32 = 1_750;
/// Every point of a glued layer must be within this of glue, µm.
pub const GLUE_REACH: i32 = 35_000;
/// Minimum glueable share of the upper layer's area, ppm (8%).
pub const GLUE_SHARE_PPM: i64 = 80_000;
/// Smallest unreached region reported, µm² (25 mm²).
const REACH_SLACK: i64 = 25_000_000;

/// The glueable zone between a layer and the one glued on top of it:
/// G = erode(back ∩ front, [`GLUE_SQUEEZE`]), so glue stays clear of every
/// hole edge of both layers.
pub fn glue_zone(back: &[Shape], front: &[Shape], tol: i32) -> Result<Vec<Shape>, OpError> {
    let both = boolean(back, front, Bool::Intersect)?;
    offset(&both, -GLUE_SQUEEZE, tol)
}

/// Raster cell for the glue reach check, µm. Cell-centre sampling is off by
/// at most a cell diagonal (2.8 mm), small against the 35 mm reach.
const REACH_CELL: i32 = 2_000;

/// Cell-centre coverage of `shapes` (non-zero fill) on an `nx` × `ny` grid of
/// `cell` µm cells whose corner is `origin`: an exact scanline fill.
fn raster(shapes: &[Shape], origin: Point, cell: i32, nx: usize, ny: usize) -> Vec<bool> {
    let mut on = vec![false; nx * ny];
    let mut xs: Vec<(i64, i32)> = Vec::new();
    for row in 0..ny {
        let y = i64::from(origin.y)
            + i64::from(cell) * i64::try_from(row).unwrap_or(0)
            + i64::from(cell / 2);
        xs.clear();
        for ring in shapes.iter().flatten() {
            for (k, a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                let (ay, by) = (i64::from(a.y), i64::from(b.y));
                // Half-open: an edge covers rows with min ≤ y < max.
                if (ay <= y) == (by <= y) {
                    continue;
                }
                let x = i64::from(a.x) + (i64::from(b.x) - i64::from(a.x)) * (y - ay) / (by - ay);
                xs.push((x, if by > ay { 1 } else { -1 }));
            }
        }
        xs.sort_unstable();
        let mut wind = 0;
        for k in 0..xs.len() {
            wind += xs[k].1;
            if wind == 0 || k + 1 == xs.len() {
                continue;
            }
            // Cells whose centre lies in [xs[k], xs[k+1]).
            let c0 = i64::from(origin.x) + i64::from(cell / 2);
            let first = (xs[k].0 - c0 + i64::from(cell) - 1)
                .div_euclid(i64::from(cell))
                .max(0);
            let last = (xs[k + 1].0 - c0 - 1).div_euclid(i64::from(cell));
            let nx_i = i64::try_from(nx).unwrap_or(0);
            for col in first..=last.min(nx_i - 1) {
                if let Ok(c) = usize::try_from(col) {
                    on[row * nx + c] = true;
                }
            }
        }
    }
    on
}

/// Advisory glue checks for the layer glued on `zone` (PLAN §6.5): the zone
/// is at least 8% of `front`'s area ([`IssueCode::GlueArea`]), and every
/// part of `front` lies within [`GLUE_REACH`] of it
/// ([`IssueCode::GlueReach`]: one finding with the total unreached area, at
/// the largest unreached region's centroid). The reach is measured on a 2 mm raster with an exact
/// (integer, separable) distance transform: offsetting an intricate lace
/// zone by 35 mm costs seconds, the raster milliseconds.
pub fn glue_coverage(zone: &[Shape], front: &[Shape]) -> Result<Vec<Finding>, OpError> {
    let mut out = Vec::new();
    let (g, f) = (total_area2(zone) / 2, total_area2(front) / 2);
    if i128::from(g) * 1_000_000 < i128::from(f) * i128::from(GLUE_SHARE_PPM) {
        out.push(Finding {
            code: IssueCode::GlueArea,
            at: Point::new(0, 0),
            area: g,
        });
    }
    let pts = || front.iter().flatten().flatten();
    let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
        pts().map(|p| p.x).min(),
        pts().map(|p| p.y).min(),
        pts().map(|p| p.x).max(),
        pts().map(|p| p.y).max(),
    ) else {
        return Ok(out);
    };
    let cell = REACH_CELL;
    let cells = |lo: i32, hi: i32| {
        usize::try_from((i64::from(hi) - i64::from(lo)) / i64::from(cell) + 1).unwrap_or(0)
    };
    let (nx, ny) = (cells(x0, x1), cells(y0, y1));
    if nx.saturating_mul(ny) > 4_000_000 {
        return Err(OpError::OutOfRange);
    }
    let origin = Point::new(x0, y0);
    let glue = raster(zone, origin, cell, nx, ny);
    let wood = raster(front, origin, cell, nx, ny);
    // Pass 1, per column: cells to the nearest glue cell in that column.
    let far = i64::try_from(nx + ny).unwrap_or(i64::MAX / 4);
    let mut col = vec![far; nx * ny];
    for x in 0..nx {
        let mut d = far;
        for y in 0..ny {
            d = if glue[y * nx + x] { 0 } else { d + 1 };
            col[y * nx + x] = d;
        }
        let mut d = far;
        for y in (0..ny).rev() {
            d = if glue[y * nx + x] { 0 } else { d + 1 };
            col[y * nx + x] = col[y * nx + x].min(d);
        }
    }
    // Pass 2, per row: exact squared distance, then the unreached wood cells.
    let r_cells = i64::from(GLUE_REACH / cell);
    let mut unreached = vec![false; nx * ny];
    for y in 0..ny {
        let row = &col[y * nx..(y + 1) * nx];
        for x in 0..nx {
            if !wood[y * nx + x] {
                continue;
            }
            let xi = i64::try_from(x).unwrap_or(0);
            let best = row
                .iter()
                .enumerate()
                .map(|(k, &c)| {
                    let dx = i64::try_from(k).unwrap_or(0) - xi;
                    dx * dx + c * c
                })
                .min()
                .unwrap_or(i64::MAX);
            unreached[y * nx + x] = best > r_cells * r_cells;
        }
    }
    // Regions (4-connected) of unreached wood: one finding in all, at the
    // largest region, with the total area (one note per layer, not dozens).
    let mut total = 0_i64;
    let mut largest: Option<(i64, Point)> = None;
    let mut seen = vec![false; nx * ny];
    let cell_area = i64::from(cell) * i64::from(cell);
    for start in 0..nx * ny {
        if !unreached[start] || seen[start] {
            continue;
        }
        let (mut count, mut sx, mut sy) = (0_i64, 0_i64, 0_i64);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(k) = stack.pop() {
            let (x, y) = (k % nx, k / nx);
            count += 1;
            sx += i64::try_from(x).unwrap_or(0);
            sy += i64::try_from(y).unwrap_or(0);
            let mut push = |n: usize| {
                if unreached[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            };
            if x > 0 {
                push(k - 1);
            }
            if x + 1 < nx {
                push(k + 1);
            }
            if y > 0 {
                push(k - nx);
            }
            if y + 1 < ny {
                push(k + nx);
            }
        }
        let area = count * cell_area;
        if area >= REACH_SLACK {
            let at = |o: i32, s: i64| {
                i32::try_from(i64::from(o) + i64::from(cell / 2) + s * i64::from(cell) / count)
                    .unwrap_or(o)
            };
            total += area;
            if largest.is_none_or(|(a, _)| area > a) {
                largest = Some((area, Point::new(at(x0, sx), at(y0, sy))));
            }
        }
    }
    if let Some((_, at)) = largest {
        out.push(Finding {
            code: IssueCode::GlueReach,
            at,
            area: total,
        });
    }
    out.sort_by_key(|f| (f.code.tag(), f.at.y, f.at.x));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Shape {
        vec![vec![
            Point::new(x, y),
            Point::new(x + w, y),
            Point::new(x + w, y + h),
            Point::new(x, y + h),
        ]]
    }

    /// 20 squares `side` µm wide in a row, 4 mm apart, joined by a hair 3 µm
    /// wide.
    fn beads(side: i32) -> Vec<Shape> {
        let mut parts: Vec<Shape> = (0..20).map(|k| rect(k * 4_000, 0, side, side)).collect();
        parts.push(rect(0, 100, 76_000, 3));
        boolean(&parts, &[], Bool::Union).unwrap()
    }

    #[test]
    fn hairs_dont_make_one_finding_of_what_is_too_small() {
        // Each is 0.16 mm², all of them 3.4 mm² in one piece.
        let small = beads(400);
        assert_eq!(small.len(), 1);
        assert!(total_area2(&small) / 2 > 3_000_000);
        let found = |s: &[Shape]| regions(s, 781_250, 10, IssueCode::NarrowGap).unwrap();
        assert!(found(&small).is_empty(), "{:?}", found(&small));
        // Large enough by themselves: one each, where it is, not one in the
        // middle of them all.
        let large = found(&beads(1_000));
        assert_eq!(large.len(), 20, "{large:?}");
        for (k, f) in (0..).zip(&large) {
            assert!((f.at.x - (k * 4_000 + 500)).abs() <= 2 && (f.at.y - 500).abs() <= 2);
            assert!((f.area - 1_000_000).abs() < 10_000, "{f:?}");
        }
    }

    #[test]
    fn a_long_wall_or_slit_is_found_however_thin() {
        // Two 60 mm holes with 0.05 mm of wood between them, in a 200 mm
        // board; and the same the other way round.
        let board = [rect(0, 0, 200_000, 200_000)];
        let holes = [
            rect(40_000, 40_000, 60_000, 60_000),
            rect(100_050, 40_000, 60_000, 60_000),
        ];
        let wall = boolean(&board, &holes, Bool::Difference).unwrap();
        let at = Point::new(100_025, 70_000);
        let one = |f: &[Finding]| {
            assert_eq!(f.len(), 1, "{f:?}");
            assert!(
                (f[0].at.x - at.x).abs() <= 10 && (f[0].at.y - at.y).abs() <= 1_000,
                "{f:?}"
            );
        };
        one(&min_width(&wall, 2_000, 10).unwrap());
        assert!(min_gap(&wall, 2_500, 10).unwrap().is_empty());
        let slit = boolean(
            &board,
            &[rect(100_000, 40_000, 50, 60_000)],
            Bool::Difference,
        )
        .unwrap();
        one(&min_gap(&slit, 2_500, 10).unwrap());
        assert!(min_width(&slit, 2_000, 10).unwrap().is_empty());
    }

    #[test]
    fn the_glue_zone_keeps_clear_of_both_layers_holes() {
        // Back: a 100 mm square; front: the same with a 40 mm window.
        let back = [rect(0, 0, 100_000, 100_000)];
        let front = boolean(
            &back,
            &[rect(30_000, 30_000, 40_000, 40_000)],
            Bool::Difference,
        )
        .unwrap();
        let g = glue_zone(&back, &front, 10).unwrap();
        // The ring, squeezed 1.75 mm from both edges: (96.5² − 43.5²) mm².
        let a = total_area2(&g) / 2;
        let want = 96_500_i64 * 96_500 - 43_500 * 43_500;
        assert!((a - want).abs() < want / 1_000, "{a} vs {want}");
        assert!(glue_coverage(&g, &front).unwrap().is_empty());
    }

    #[test]
    fn the_raster_fills_cell_centres_with_holes_open() {
        // A 10 × 10 mm square with a 4 mm hole, on 1 mm cells.
        let sq = boolean(
            &[rect(0, 0, 10_000, 10_000)],
            &[rect(3_000, 3_000, 4_000, 4_000)],
            Bool::Difference,
        )
        .unwrap();
        let on = raster(&sq, Point::new(0, 0), 1_000, 12, 12);
        let count = on.iter().filter(|b| **b).count();
        assert_eq!(count, 100 - 16);
        assert!(!on[5 * 12 + 5], "the hole is open");
        assert!(!on[10], "outside the square");
    }

    #[test]
    fn sparse_or_distant_glue_is_reported() {
        let front = [rect(0, 0, 200_000, 100_000)];
        // A 10 mm pad at one end: 0.5% of the area, and the far end is 180 mm away.
        let zone = [rect(5_000, 45_000, 10_000, 10_000)];
        let f = glue_coverage(&zone, &front).unwrap();
        let codes: Vec<IssueCode> = f.iter().map(|x| x.code).collect();
        assert_eq!(codes, vec![IssueCode::GlueArea, IssueCode::GlueReach]);
        assert!(f[1].at.x > 100_000, "the far end is reported");
    }

    #[test]
    fn a_round_end_isnt_a_thin_wall_in_hardwood() {
        // A wall from the frame into a hole, `w` wide with a round end,
        // across the grain.
        let sheet = |w: i32| {
            let r = w / 2;
            let mut wall = vec![Point::new(-r, 30_000), Point::new(-r, 0)];
            wall.extend((1..24).map(|k| {
                let a = core::f64::consts::PI * (1.0 + f64::from(k) / 24.0);
                #[expect(clippy::cast_possible_truncation, reason = "test points")]
                let at = |v: f64| libm::round(v * f64::from(r)) as i32;
                Point::new(at(libm::cos(a)), at(libm::sin(a)))
            }));
            wall.extend([Point::new(r, 0), Point::new(r, 30_000)]);
            let hole = vec![vec![
                Point::new(-20_000, -20_000),
                Point::new(20_000, -20_000),
                Point::new(20_000, 20_000),
                Point::new(-20_000, 20_000),
            ]];
            let frame = vec![vec![
                Point::new(-30_000, -30_000),
                Point::new(30_000, -30_000),
                Point::new(30_000, 30_000),
                Point::new(-30_000, 30_000),
            ]];
            let cut = boolean(&[hole], &[vec![wall]], Bool::Difference).unwrap();
            boolean(&[frame], &cut, Bool::Difference).unwrap()
        };
        for (grain, just) in [(1_500, 3_000), (2_250, 4_500)] {
            let found = |w: i32| min_width_grain(&sheet(w), 2_000, grain, true, 10).unwrap();
            assert_eq!(found(just + 50), []);
            assert_eq!(found(just + 200), []);
            assert_eq!(found(just - 200).len(), 1, "{grain}: a wall too thin");
        }
    }

    #[test]
    fn walls_across_the_grain_need_more_width() {
        // Two 10 mm squares joined by a 2.5 mm bar: one pair stacked in Y
        // (a vertical bar), one side by side in X (a horizontal bar).
        let vertical = boolean(
            &[rect(0, 0, 10_000, 10_000), rect(0, 16_000, 10_000, 10_000)],
            &[rect(3_750, 9_000, 2_500, 8_000)],
            Bool::Union,
        )
        .unwrap();
        let horizontal = boolean(
            &[rect(0, 0, 10_000, 10_000), rect(16_000, 0, 10_000, 10_000)],
            &[rect(9_000, 3_750, 8_000, 2_500)],
            Bool::Union,
        )
        .unwrap();
        // Ply (a = 1): both are fine at w = 2 mm.
        assert!(
            min_width_grain(&vertical, 2_000, 1_000, true, 10)
                .unwrap()
                .is_empty()
        );
        assert!(
            min_width_grain(&horizontal, 2_000, 1_000, true, 10)
                .unwrap()
                .is_empty()
        );
        // Walnut (a = 1.5) with the grain along X: the vertical bar's fibres
        // run across it (short grain), so it needs 3 mm and 2.5 mm fails;
        // the horizontal bar's fibres run along it and it passes.
        let f = min_width_grain(&vertical, 2_000, 1_500, true, 10).unwrap();
        assert_eq!(f.len(), 1, "the vertical bar is short grain");
        assert!(
            (f[0].at.x - 5_000).abs() < 500 && (f[0].at.y - 13_000).abs() < 1_500,
            "{:?}",
            f[0].at
        );
        assert!(
            min_width_grain(&horizontal, 2_000, 1_500, true, 10)
                .unwrap()
                .is_empty()
        );
        // Grain along Y swaps them.
        assert!(
            min_width_grain(&vertical, 2_000, 1_500, false, 10)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            min_width_grain(&horizontal, 2_000, 1_500, false, 10)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn two_pieces_are_not_connected() {
        let f = connectivity(&[rect(0, 0, 10_000, 10_000), rect(20_000, 0, 5_000, 5_000)]);
        assert_eq!(f.len(), 1);
        assert_eq!(
            f[0].at,
            Point::new(22_500, 2_500),
            "the smaller piece is reported"
        );
        assert!(connectivity(&[rect(0, 0, 1, 1)]).is_empty());
    }

    #[test]
    fn a_thin_wall_is_found_and_a_thick_one_is_not() {
        // Two 10 mm squares joined by a 1 mm × 6 mm wall.
        let joined = boolean(
            &[rect(0, 0, 10_000, 10_000), rect(16_000, 0, 10_000, 10_000)],
            &[rect(9_000, 4_500, 8_000, 1_000)],
            Bool::Union,
        )
        .unwrap();
        let f = min_width(&joined, 2_000, 10).unwrap();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].code, IssueCode::ThinWall);
        assert!((10_000..=16_000).contains(&f[0].at.x));
        assert!(
            min_width(&joined, 800, 10).unwrap().is_empty(),
            "1 mm ≥ 0.8 mm"
        );
        assert!(
            min_width(&[rect(0, 0, 20_000, 20_000)], 2_000, 10)
                .unwrap()
                .is_empty(),
            "square corners aren't thin"
        );
    }

    #[test]
    fn a_narrow_gap_is_found() {
        // A 30 mm square with a 1 mm slot cut into it.
        let slotted = boolean(
            &[rect(0, 0, 30_000, 30_000)],
            &[rect(14_500, 0, 1_000, 20_000)],
            Bool::Difference,
        )
        .unwrap();
        let f = min_gap(&slotted, 2_000, 10).unwrap();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].code, IssueCode::NarrowGap);
        assert!(min_gap(&slotted, 800, 10).unwrap().is_empty());
    }

    #[test]
    fn each_layer_in_front_hides_on_its_own() {
        // Two 10 mm bands side by side, 6 mm in front: each hides what's
        // 3.46 mm or more inside it, so not the seam between them.
        let a = [rect(0, 0, 10_000, 50_000)];
        let b = [rect(10_000, 0, 10_000, 50_000)];
        let both = [rect(0, 0, 20_000, 50_000)];
        let label = [rect(8_000, 20_000, 4_000, 4_000)];
        let behind = |covers: &[(&[Shape], i32)]| hidden(&label, &both, covers, 10).unwrap();
        assert_eq!(behind(&[(&a, 6_000), (&b, 6_000)]).len(), 1);
        assert!(behind(&[(&both, 6_000)]).is_empty());
        // One layer of the several that hides it is enough, near or far.
        assert!(behind(&[(&a, 3_000), (&both, 9_000)]).is_empty());
        assert!(behind(&[(&both, 3_000), (&a, 9_000)]).is_empty());
        // Two halves may be hidden by different ones.
        let halves = [rect(4_000, 20_000, 2_000, 4_000)];
        let halves = [halves[0].clone(), rect(14_000, 20_000, 2_000, 4_000)];
        assert!(
            hidden(&halves, &both, &[(&a, 6_000), (&b, 6_000)], 10)
                .unwrap()
                .is_empty()
        );
        assert_eq!(hidden(&halves, &both, &[(&a, 6_000)], 10).unwrap().len(), 1);
        // Nothing in front: it's all on show.
        let shows = behind(&[]);
        assert_eq!((shows.len(), shows[0].area), (1, 16_000_000));
    }

    #[test]
    fn whats_seen_past_a_layer_is_what_its_wood_shrunk_doesnt_hide() {
        // A plate of 7 mm round holes on a 15 mm grid, and 8 mm squares put
        // here and there behind it.
        let hole = |x: i32, y: i32| -> Shape {
            let ring = (0..48).map(|k| {
                let (s, c) = libm::sincos(-f64::from(k) * core::f64::consts::TAU / 48.0);
                #[expect(clippy::cast_possible_truncation, reason = "3.5 mm")]
                let p = Point::new(
                    x + libm::round(3_500.0 * c) as i32,
                    y + libm::round(3_500.0 * s) as i32,
                );
                p
            });
            vec![ring.collect()]
        };
        let holes: Vec<Shape> = (0..36)
            .map(|k| hole(10_000 + k % 6 * 15_000, 10_000 + k / 6 * 15_000))
            .collect();
        let plate = boolean(&[rect(0, 0, 95_000, 95_000)], &holes, Bool::Difference).unwrap();
        for depth in [0, 3_000, 6_000, 9_000] {
            let left = offset(&plate, -depth * 577 / 1_000, 10).unwrap();
            for k in 0..20 {
                let spot = [rect(1_000 + k * 4_100, 2_000 + k * 3_300, 8_000, 8_000)];
                let shrunk = boolean(&spot, &left, Bool::Difference).unwrap();
                let got = seen_past(&spot, &plate, depth, 10).unwrap();
                let less = |a: &[Shape], b: &[Shape]| {
                    total_area2(&boolean(a, b, Bool::Difference).unwrap()) / 2
                };
                let off = less(&shrunk, &got) + less(&got, &shrunk);
                assert!(off < 200_000, "spot {k}, {depth} behind: {off} µm² apart");
            }
        }
    }

    #[test]
    fn whats_hidden_must_sit_well_inside_the_wood_in_front() {
        let layer = [rect(0, 0, 100_000, 100_000)];
        // A 20 mm frame band at the left edge of the layer in front.
        let cover = [rect(0, 0, 20_000, 100_000)];
        let spacer = |x| rect(x, 40_000, 8_000, 8_000);
        // Depth 6 mm erodes the band by 3.46 mm: 3.46–16.54 mm stays hidden.
        let ok = hidden(&[spacer(6_000)], &layer, &[(&cover, 6_000)], 10).unwrap();
        assert!(ok.is_empty(), "{ok:?}");
        let shows = hidden(&[spacer(10_000)], &layer, &[(&cover, 6_000)], 10).unwrap();
        assert_eq!(shows.len(), 1);
        assert_eq!(shows[0].code, IssueCode::FeatureVisible);
        // Flush against the band's inner edge is hidden face-on but not at 30°.
        let flush = hidden(&[spacer(12_000)], &layer, &[(&cover, 0)], 10).unwrap();
        assert!(flush.is_empty());
        assert_eq!(
            hidden(&[spacer(12_000)], &layer, &[(&cover, 6_000)], 10)
                .unwrap()
                .len(),
            1
        );
        // Over a hole in its own layer: nothing to glue to.
        let holed = boolean(
            &layer,
            &[rect(4_000, 38_000, 6_000, 6_000)],
            Bool::Difference,
        )
        .unwrap();
        assert_eq!(
            hidden(&[spacer(6_000)], &holed, &[(&cover, 6_000)], 10)
                .unwrap()
                .len(),
            1
        );
    }
}
