//! First validators (PLAN §6.3), run on material shapes.
//!
//! - **Connectivity** (Hard): a layer must be one connected sheet.
//! - **Minimum width** (Advisory): morphological opening. Material lost when
//!   shrinking by w/2 and growing back is thinner than w.
//! - **Minimum gap** (Advisory): morphological closing. Space filled when
//!   growing by g/2 and shrinking back is narrower than g.
//!
//! Regions smaller than half of (w/2)² are ignored, so the ordinary rounding of
//! convex corners isn't reported. Sharp spikes are large enough to report, and
//! they are fragile, so that is intended.

use crate::flatten::area2;
use crate::geom::Point;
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

fn regions(shapes: &[Shape], min_area: i64, code: IssueCode) -> Vec<Finding> {
    let mut out: Vec<Finding> = shapes
        .iter()
        .map(|s| (s, s.iter().map(|c| area2(c)).sum::<i64>() / 2))
        .filter(|(_, a)| *a >= min_area)
        .map(|(s, area)| Finding {
            code,
            at: centre(s),
            area,
        })
        .collect();
    out.sort_by_key(|f| (f.at.y, f.at.x));
    out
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
    let half = w / 2;
    let opened = offset(&offset(material, -half, tol)?, half, tol)?;
    let thin = boolean(material, &opened, Bool::Difference)?;
    Ok(regions(
        &thin,
        i64::from(half) * i64::from(half) / 2,
        IssueCode::ThinWall,
    ))
}

/// Advisory: gaps narrower than `g` µm.
pub fn min_gap(material: &[Shape], g: i32, tol: i32) -> Result<Vec<Finding>, OpError> {
    let half = g / 2;
    let closed = offset(&offset(material, half, tol)?, -half, tol)?;
    let narrow = boolean(&closed, material, Bool::Difference)?;
    Ok(regions(
        &narrow,
        i64::from(half) * i64::from(half) / 2,
        IssueCode::NarrowGap,
    ))
}

/// tan 30°, the design viewing angle (PLAN §6.4), in parts per million.
pub const TAN_VIEW_PPM: i64 = 577_350;

/// Smallest exposed area reported for a hidden feature, µm² (0.25 mm²):
/// below this it is flattening noise, not a feature you can see.
const HIDDEN_SLACK: i64 = 250_000;

/// One term of the hidden area: `cover` eroded by `depth`·tan 30°.
pub fn erode_for_view(cover: &[Shape], depth: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let erode = i32::try_from(i64::from(depth) * TAN_VIEW_PPM / 1_000_000)
        .map_err(|_| OpError::OutOfRange)?;
    offset(cover, -erode, tol)
}

/// The hidden area behind a layer, H = ⋃ⱼ erode(Mⱼ, dⱼ·tan θ) (ARCHITECTURE
/// S5): each layer in front, eroded by its distance `dⱼ` µm times tan 30°.
/// Eroding each before the union matters: eroding the union over-estimates it.
pub fn hidden_area(covers: &[(&[Shape], i32)], tol: i32) -> Result<Vec<Shape>, OpError> {
    let mut parts = Vec::new();
    for (cover, depth) in covers {
        parts.extend(erode_for_view(cover, *depth, tol)?);
    }
    if covers.len() > 1 {
        boolean(&parts, &[], Bool::Union)
    } else {
        Ok(parts)
    }
}

/// Advisory: each feature must lie inside `area` (a hidden area already
/// intersected with its layer). One finding per feature that pokes out.
pub fn outside(features: &[Shape], area: &[Shape]) -> Result<Vec<Finding>, OpError> {
    let mut out = Vec::new();
    for f in features {
        let exposed = boolean(std::slice::from_ref(f), area, Bool::Difference)?;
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

/// Advisory: hidden construction features (spacers, labels, pins) on a layer
/// must sit inside its hidden area behind one `cover` at `depth` µm, and on
/// the layer's own material (not over a hole).
pub fn hidden(
    features: &[Shape],
    layer: &[Shape],
    cover: &[Shape],
    depth: i32,
    tol: i32,
) -> Result<Vec<Finding>, OpError> {
    let area = boolean(
        &hidden_area(&[(cover, depth)], tol)?,
        layer,
        Bool::Intersect,
    )?;
    outside(features, &area)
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
    fn hidden_area_erodes_each_cover_before_the_union() {
        // Two touching 10 mm bands: eroded separately they leave a seam; eroded
        // as a union they wouldn't.
        let a = [rect(0, 0, 10_000, 50_000)];
        let b = [rect(10_000, 0, 10_000, 50_000)];
        let h = hidden_area(&[(&a, 3_464), (&b, 3_464)], 10).unwrap();
        assert_eq!(h.len(), 2, "two strips with a gap between");
        // Deeper covers erode more.
        let near = total_area2(&hidden_area(&[(&a, 1_000)], 10).unwrap());
        let far = total_area2(&hidden_area(&[(&a, 6_000)], 10).unwrap());
        assert!(far < near);
    }

    #[test]
    fn hidden_features_must_sit_under_the_eroded_cover() {
        let layer = [rect(0, 0, 100_000, 100_000)];
        // A 20 mm frame band at the left edge of the layer in front.
        let cover = [rect(0, 0, 20_000, 100_000)];
        let spacer = |x| rect(x, 40_000, 8_000, 8_000);
        // Depth 6 mm erodes the band by 3.46 mm: 3.46–16.54 mm stays hidden.
        let ok = hidden(&[spacer(6_000)], &layer, &cover, 6_000, 10).unwrap();
        assert!(ok.is_empty(), "{ok:?}");
        let shows = hidden(&[spacer(10_000)], &layer, &cover, 6_000, 10).unwrap();
        assert_eq!(shows.len(), 1);
        assert_eq!(shows[0].code, IssueCode::FeatureVisible);
        // Flush against the band's inner edge is hidden face-on but not at 30°.
        let flush = hidden(&[spacer(12_000)], &layer, &cover, 0, 10).unwrap();
        assert!(flush.is_empty());
        assert_eq!(
            hidden(&[spacer(12_000)], &layer, &cover, 6_000, 10)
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
            hidden(&[spacer(6_000)], &holed, &cover, 6_000, 10)
                .unwrap()
                .len(),
            1
        );
    }
}
