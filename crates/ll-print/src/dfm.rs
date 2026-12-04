//! Print DFM (PLAN §9.2, "print DFM"): what a slicer can't print well in
//! a part's cross-sections.
//!
//! - **Thin**: material narrower than [`Rules::wall`] (≈ two line widths,
//!   so a wall gets at least two perimeters). Found as the material an
//!   opening by half that width takes away.
//! - **Narrow**: a hole, slot or notch narrower than [`Rules::gap`]
//!   (≈ 1 mm, below which squish and ooze close it). Found as the space a
//!   closing by half that width fills.
//!
//! Every convex corner loses a sliver to an opening and every concave one
//! gains one from a closing, so a place counts only when it's at least
//! half the limit squared in area, after slivers under [`SLIVER`] wide are
//! dropped. A 45° point is under that; a 30° spike isn't, and doesn't
//! print sharp either.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use ll_mesh::solid::SlabSpec;

/// The limits, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Narrowest material.
    pub wall: i32,
    /// Narrowest hole, slot or notch.
    pub gap: i32,
}

/// The X2D with its 0.4 mm nozzle: 0.42 mm lines, so 0.84 mm walls; 1 mm
/// holes.
pub const X2D_04: Rules = Rules {
    wall: 840,
    gap: 1_000,
};

/// Slivers narrower than this are rounding, not features, µm.
pub const SLIVER: i32 = 25;
/// Arc tolerance of the openings and closings, µm.
const TOL: i32 = 5;

/// What's wrong at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Material narrower than [`Rules::wall`].
    Thin,
    /// A hole, slot or notch narrower than [`Rules::gap`].
    Narrow,
}

/// One place that won't print well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    /// What's wrong.
    pub kind: Kind,
    /// The middle of its bounding box, µm (the shapes' coordinates).
    pub at: Point,
    /// Its area, µm².
    pub area: i64,
    /// The slab's height range, µm.
    pub z: (i32, i32),
}

/// The places in `shapes` that break `rules`, reported for heights `z`,
/// largest first.
///
/// # Errors
/// When an offset leaves the working range.
pub fn check(shapes: &[Shape], rules: Rules, z: (i32, i32)) -> Result<Vec<Issue>, OpError> {
    let mut out = Vec::new();
    if shapes.is_empty() {
        return Ok(out);
    }
    let (w, g) = (rules.wall / 2, rules.gap / 2);
    let opened = offset(&offset(shapes, -w, TOL)?, w, TOL)?;
    let thin = boolean(shapes, &opened, Bool::Difference)?;
    places(&thin, rules.wall, Kind::Thin, z, &mut out)?;
    let closed = offset(&offset(shapes, g, TOL)?, -g, TOL)?;
    let narrow = boolean(&closed, shapes, Bool::Difference)?;
    places(&narrow, rules.gap, Kind::Narrow, z, &mut out)?;
    out.sort_by_key(|i| std::cmp::Reverse(i.area));
    Ok(out)
}

/// [`check`] over every slab of a part.
///
/// # Errors
/// As [`check`].
pub fn check_slabs(slabs: &[SlabSpec], rules: Rules) -> Result<Vec<Issue>, OpError> {
    let mut out = Vec::new();
    for s in slabs {
        out.extend(check(&s.shapes, rules, (s.z0, s.z1))?);
    }
    out.sort_by_key(|i| std::cmp::Reverse(i.area));
    Ok(out)
}

fn places(
    found: &[Shape],
    limit: i32,
    kind: Kind,
    z: (i32, i32),
    out: &mut Vec<Issue>,
) -> Result<(), OpError> {
    let clean = offset(&offset(found, -SLIVER, TOL)?, SLIVER, TOL)?;
    let least = i64::from(limit) * i64::from(limit) / 2;
    for s in clean {
        let area = total_area2(std::slice::from_ref(&s)) / 2;
        if area < least {
            continue;
        }
        let (mut lo, mut hi) = (
            Point::new(i32::MAX, i32::MAX),
            Point::new(i32::MIN, i32::MIN),
        );
        for p in s.iter().flatten() {
            lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let mid = |a: i32, b: i32| i32::try_from((i64::from(a) + i64::from(b)) / 2).unwrap_or(a);
        out.push(Issue {
            kind,
            at: Point::new(mid(lo.x, hi.x), mid(lo.y, hi.y)),
            area,
            z,
        });
    }
    Ok(())
}

/// `issues` in a sentence for a part called `part`, or `None` when there
/// are none. Places are given in mm, as they are in `issues`, `place`
/// saying from where ("on the design").
#[must_use]
pub fn words(part: &str, issues: &[Issue], rules: Rules, place: &str) -> Option<String> {
    if issues.is_empty() {
        return None;
    }
    let mm = |v: i32| f64::from(v) / 1000.0;
    let count = |k: Kind| issues.iter().filter(|i| i.kind == k).count();
    let mut said = Vec::new();
    for (k, what, limit) in [
        (Kind::Thin, "thinner than", rules.wall),
        (Kind::Narrow, "with a gap narrower than", rules.gap),
    ] {
        let n = count(k);
        if n == 0 {
            continue;
        }
        let first = issues
            .iter()
            .find(|i| i.kind == k)
            .map_or(Point::new(0, 0), |i| i.at);
        said.push(format!(
            "{n} {} {what} {} mm (the largest near {:.0}, {:.0} mm {place})",
            if n == 1 { "place" } else { "places" },
            mm_text(limit),
            mm(first.x),
            mm(first.y),
        ));
    }
    Some(format!(
        "Print check: the {part} has {}; the slicer may drop or fill them. Check the slicer's preview there.",
        said.join(" and ")
    ))
}

fn mm_text(v: i32) -> String {
    let s = format!("{:.2}", f64::from(v) / 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ]
    }

    fn hole(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
        let mut r = rect(x0, y0, x1, y1);
        r.reverse();
        r
    }

    #[test]
    fn a_plain_plate_with_a_big_hole_passes() {
        let s = vec![vec![
            rect(0, 0, 40_000, 30_000),
            hole(10_000, 10_000, 20_000, 15_000),
        ]];
        assert_eq!(check(&s, X2D_04, (0, 3_000)).unwrap(), vec![]);
    }

    #[test]
    fn a_thin_rib_and_a_narrow_slot_are_found_where_they_are() {
        // A plate with a 0.6 mm rib standing off its right side, and a
        // 0.6 mm slot cut into it.
        let s = vec![
            vec![
                rect(0, 0, 40_000, 30_000),
                hole(5_000, 10_000, 25_000, 10_600),
            ],
            vec![rect(40_000, 14_700, 50_000, 15_300)],
        ];
        let s = boolean(&s, &[], Bool::Union).unwrap();
        let found = check(&s, X2D_04, (0, 3_000)).unwrap();
        let thin: Vec<_> = found.iter().filter(|i| i.kind == Kind::Thin).collect();
        let narrow: Vec<_> = found.iter().filter(|i| i.kind == Kind::Narrow).collect();
        assert_eq!(thin.len(), 1, "{found:?}");
        assert_eq!(narrow.len(), 1, "{found:?}");
        assert!((44_000..=46_000).contains(&thin[0].at.x), "{thin:?}");
        assert!((14_000..=16_000).contains(&narrow[0].at.x), "{narrow:?}");
        let w = words("frame", &found, X2D_04, "on the design").unwrap();
        assert!(
            w.contains("1 place thinner than 0.84 mm")
                && w.contains("narrower than 1 mm")
                && w.contains("45, 15 mm on the design"),
            "{w}"
        );
    }

    #[test]
    fn right_angles_and_45_degree_points_are_not_reported() {
        // A plate with a 45° point.
        let s = vec![vec![vec![
            Point::new(0, 0),
            Point::new(30_000, 0),
            Point::new(60_000, 30_000),
            Point::new(0, 30_000),
        ]]];
        assert_eq!(check(&s, X2D_04, (0, 3_000)).unwrap(), vec![]);
        // A 1.2 mm wall: two lines and some.
        let w = vec![vec![rect(0, 0, 30_000, 1_200)]];
        assert_eq!(check(&w, X2D_04, (0, 3_000)).unwrap(), vec![]);
    }

    #[test]
    fn a_sharp_spike_is_thin() {
        // A 20° spike off a plate.
        let s = vec![vec![vec![
            Point::new(0, 0),
            Point::new(20_000, 0),
            Point::new(20_000, 10_000),
            Point::new(48_000, 15_000),
            Point::new(20_000, 20_000),
            Point::new(20_000, 30_000),
            Point::new(0, 30_000),
        ]]];
        let found = check(&s, X2D_04, (0, 3_000)).unwrap();
        assert!(
            found
                .iter()
                .any(|i| i.kind == Kind::Thin && i.at.x > 40_000),
            "{found:?}"
        );
    }

    #[test]
    fn the_built_in_parts_pass() {
        // A comb for three 3 mm layers 6 mm apart.
        let c = crate::comb::comb(&crate::comb::CombSpec::new(vec![3_000; 3], 6_000)).unwrap();
        assert_eq!(check(&[vec![c.profile]], X2D_04, (0, 1)).unwrap(), vec![]);
        // A frame round a 150 mm circle, 21 mm deep.
        let circle: Vec<Point> = (0..360)
            .map(|k| {
                let a = f64::from(k).to_radians();
                #[expect(clippy::cast_possible_truncation, reason = "µm, within ±75 mm")]
                let p = Point::new(
                    (75_000.0 * libm::cos(a)) as i32,
                    (75_000.0 * libm::sin(a)) as i32,
                );
                p
            })
            .collect();
        let slabs = crate::frame::slabs(&[vec![circle]], 21_000).unwrap();
        assert_eq!(check_slabs(&slabs, X2D_04).unwrap(), vec![]);
        // An L jig corner, 8 mm legs.
        let l = vec![vec![vec![
            Point::new(0, 0),
            Point::new(60_000, 0),
            Point::new(60_000, 8_000),
            Point::new(8_000, 8_000),
            Point::new(8_000, 60_000),
            Point::new(0, 60_000),
        ]]];
        let slabs = crate::jig::corner_slabs(l, 9_000).unwrap();
        assert_eq!(check_slabs(&slabs, X2D_04).unwrap(), vec![]);
    }
}
