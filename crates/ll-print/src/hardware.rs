//! The print fit coupon's hardware rows (PLAN §9.2, print fit coupon):
//! magnet pockets (−0.05…+0.15 mm) for 6 × 3, 8 × 3 and 10 × 2 mm
//! magnets, M3 heat-set insert holes (4.0 / 4.1 / 4.2 mm) and 1.75 mm pin
//! holes (+0.05…+0.25 mm), each labelled, on one flat plate.
//!
//! Press a magnet into each pocket of its row: the tightest it goes into
//! fully, by thumb, without cracking the wall, is the press fit. Melt an
//! insert into each M3 hole; pick the one that sits straight and holds.
//! Push filament into each pin hole: the snug one that still slides is
//! the pin fit for half-laps.
//!
//! Holes are polygons whose flats sit on the nominal circle (the corners
//! outside it), so a hole is never printed smaller than it says, beyond
//! what the printer does. Printed flat with the combs' first-layer relief.

use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// The plate's thickness, µm.
pub const THICKNESS: i32 = 6_000;
/// Column pitch, µm.
pub const PITCH: i32 = 16_000;
/// Row pitch, µm.
pub const ROW: i32 = 20_000;
/// The left column, for each row's name, µm.
pub const TITLE: i32 = 18_000;
/// The plate's margin, µm.
pub const MARGIN: i32 = 4_000;
/// How deep the labels are pressed in, µm.
pub const DEBOSS: i32 = 600;
/// Label capital height, µm.
pub const CAP: i32 = 4_000;
/// Sides of each hole's polygon.
const SIDES: i32 = 96;
const TOL: i32 = 5;

/// A row of holes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// The row's name, debossed at its left.
    pub name: &'static str,
    /// Each hole: diameter µm and its label.
    pub holes: &'static [(i32, &'static str)],
    /// Depth from the top, µm (`THICKNESS` or more: through).
    pub depth: i32,
}

/// The rows, top to bottom.
pub const ROWS: [Row; 5] = [
    Row {
        name: "6x3",
        holes: &[
            (5_950, "-5"),
            (6_000, "0"),
            (6_050, "+5"),
            (6_100, "+10"),
            (6_150, "+15"),
        ],
        depth: 3_100,
    },
    Row {
        name: "8x3",
        holes: &[
            (7_950, "-5"),
            (8_000, "0"),
            (8_050, "+5"),
            (8_100, "+10"),
            (8_150, "+15"),
        ],
        depth: 3_100,
    },
    Row {
        name: "10x2",
        holes: &[
            (9_950, "-5"),
            (10_000, "0"),
            (10_050, "+5"),
            (10_100, "+10"),
            (10_150, "+15"),
        ],
        depth: 2_100,
    },
    Row {
        name: "M3",
        holes: &[(4_000, "4.0"), (4_100, "4.1"), (4_200, "4.2")],
        depth: THICKNESS,
    },
    Row {
        name: "PIN",
        holes: &[
            (1_800, "+5"),
            (1_850, "+10"),
            (1_900, "+15"),
            (1_950, "+20"),
            (2_000, "+25"),
        ],
        depth: THICKNESS,
    },
];

/// The coupon.
#[derive(Clone, Debug)]
pub struct Hardware {
    /// Each hole: row, centre and diameter, µm.
    pub holes: Vec<(usize, Point, i32)>,
    /// Width and depth on the plate, µm.
    pub size: (i32, i32),
    /// The printed solid, z = 0 on the plate.
    pub solid: Solid,
}

/// A hole of diameter `d` about `c`: its flats on the circle.
fn hole(c: Point, d: i32) -> Vec<Point> {
    let r = f64::from(d) / 2.0 / libm::cos(core::f64::consts::PI / f64::from(SIDES));
    (0..SIDES)
        .map(|k| {
            let a = core::f64::consts::TAU * (f64::from(k) + 0.5) / f64::from(SIDES);
            #[expect(clippy::cast_possible_truncation, reason = "a few mm")]
            Point::new(
                c.x + (r * libm::cos(a)).round_ties_even() as i32,
                c.y + (r * libm::sin(a)).round_ties_even() as i32,
            )
        })
        .collect()
}

fn shifted(shapes: &[Shape], dx: i32, dy: i32) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|r| r.iter().map(|p| Point::new(p.x + dx, p.y + dy)).collect())
                .collect()
        })
        .collect()
}

/// A label's outlines and advance width, or why it can't be made.
pub type Label = Result<(Vec<Shape>, i32), String>;

/// The coupon, `text` giving a label's outlines (x from 0 along the
/// baseline, y up, [`CAP`] capitals) and advance width.
///
/// # Errors
/// When a label can't be made, or a boolean or meshing fails.
pub fn hardware(text: &dyn Fn(&str) -> Label) -> Result<Hardware, String> {
    let e = |e: ll_core::ops::OpError| e.to_string();
    let cols = ROWS.iter().map(|r| r.holes.len()).max().unwrap_or(0);
    let cols = i32::try_from(cols).map_err(|e| e.to_string())?;
    let rows = i32::try_from(ROWS.len()).map_err(|e| e.to_string())?;
    let w = 2 * MARGIN + TITLE + cols * PITCH;
    let h = 2 * MARGIN + rows * ROW;
    let plate: Vec<Shape> = vec![vec![vec![
        Point::new(0, 0),
        Point::new(w, 0),
        Point::new(w, h),
        Point::new(0, h),
    ]]];
    let mut holes = Vec::new();
    // Holes by depth, and the labels.
    let mut by_depth: Vec<(i32, Vec<Shape>)> = Vec::new();
    let mut labels: Vec<Shape> = Vec::new();
    for (k, row) in ROWS.iter().enumerate() {
        let base = h - MARGIN - (i32::try_from(k).map_err(|e| e.to_string())? + 1) * ROW;
        let cy = base + 13_500;
        let (name, _) = text(row.name)?;
        labels.extend(shifted(&name, MARGIN, cy - CAP / 2));
        let mut shapes = Vec::new();
        for (j, &(d, label)) in row.holes.iter().enumerate() {
            let cx =
                MARGIN + TITLE + PITCH / 2 + i32::try_from(j).map_err(|e| e.to_string())? * PITCH;
            let c = Point::new(cx, cy);
            holes.push((k, c, d));
            shapes.push(vec![hole(c, d)]);
            let (l, lw) = text(label)?;
            labels.extend(shifted(&l, cx - lw / 2, base + 2_500));
        }
        let depth = row.depth.min(THICKNESS);
        match by_depth.iter_mut().find(|(dd, _)| *dd == depth) {
            Some((_, v)) => v.extend(shapes),
            None => by_depth.push((depth, shapes)),
        }
    }
    // Cross-sections between every level where something starts.
    let relief = crate::comb::RELIEF;
    let mut levels = vec![0, relief.0, THICKNESS - DEBOSS, THICKNESS];
    levels.extend(by_depth.iter().map(|(d, _)| THICKNESS - d));
    levels.sort_unstable();
    levels.dedup();
    let mut slabs = Vec::new();
    for pair in levels.windows(2) {
        let (z0, z1) = (pair[0], pair[1]);
        let mut cut: Vec<Shape> = by_depth
            .iter()
            .filter(|(d, _)| z0 >= THICKNESS - d)
            .flat_map(|(_, s)| s.iter().cloned())
            .collect();
        if z0 >= THICKNESS - DEBOSS {
            cut.extend(labels.iter().cloned());
        }
        let mut section = if cut.is_empty() {
            plate.clone()
        } else {
            boolean(&plate, &cut, Bool::Difference).map_err(e)?
        };
        if z1 <= relief.0 {
            section = offset(&section, -relief.1, TOL).map_err(e)?;
        }
        slabs.push(SlabSpec {
            shapes: section,
            z0,
            z1,
        });
    }
    let solid = slab_stack(&slabs).map_err(|e| e.to_string())?;
    Ok(Hardware {
        holes,
        size: (w, h),
        solid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in label: a bar 1 mm tall, 2 mm per character.
    fn bar(s: &str) -> Label {
        let w = 2_000 * i32::try_from(s.len()).unwrap_or(1);
        Ok((
            vec![vec![vec![
                Point::new(0, 0),
                Point::new(w, 0),
                Point::new(w, 1_000),
                Point::new(0, 1_000),
            ]]],
            w,
        ))
    }

    #[test]
    fn every_hole_is_there_at_its_depth() {
        let c = hardware(&bar).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(c.solid.is_closed());
        assert_eq!(c.holes.len(), 23);
        assert_eq!(
            c.size,
            (2 * MARGIN + TITLE + 5 * PITCH, 2 * MARGIN + 5 * ROW)
        );
        let (lo, hi) = c.solid.bounds();
        assert_eq!((lo[2], hi[2]), (0, THICKNESS));
        // Each pocket's floor at its depth, each M3 hole down to the bed
        // (bar the relief), its flats on the circle (within the 10 µm grid).
        let at = |p: Point, r: i32, z: i32| {
            c.solid.vertices.iter().any(|v| {
                v[2] == z
                    && (libm::hypot(f64::from(v[0] - p.x), f64::from(v[1] - p.y)) - f64::from(r))
                        .abs()
                        < 40.0
            })
        };
        let (_, p6, d6) = c.holes[1];
        assert!(at(p6, d6 / 2, THICKNESS - 3_100));
        let (_, p10, d10) = c.holes[10];
        assert!(at(p10, d10 / 2, THICKNESS - 2_100));
        let (_, m3, dm3) = c.holes[15];
        assert!(at(m3, dm3 / 2, crate::comb::RELIEF.0));
        // No hole runs into another or off the plate.
        for (i, &(_, a, da)) in c.holes.iter().enumerate() {
            assert!(a.x - da / 2 > MARGIN + TITLE - 2_000 && a.x + da / 2 < c.size.0);
            for &(_, b, db) in &c.holes[i + 1..] {
                let gap = libm::hypot(f64::from(a.x - b.x), f64::from(a.y - b.y));
                assert!(gap > f64::from(da + db) / 2.0 + 2_000.0);
            }
        }
    }
}
