//! The full test cut's extras sheet (PLAN §10, M2b): what the mini test
//! cut doesn't measure. Cut it once per wood after the mini.
//!
//! On a 300 × 300 mm sheet: a block of tests in the top-left corner, and a
//! drift square in each of the other three corners, so pass registration is
//! tested across the bed.

use ll_core::geom::{Contour, Point, Seg};
use ll_export::shapes::{circle, rect};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};

const fn mm(v: i32) -> i32 {
    v * 1_000
}

/// One test on the sheet, for the printed key.
pub(crate) struct Entry {
    pub(crate) what: &'static str,
    pub(crate) measure: &'static str,
}

/// The extras sheet's size, µm.
pub(crate) const SHEET: (i32, i32) = (300_000, 300_000);

/// A closed polygon (lines only).
fn polygon(pts: &[Point]) -> Contour {
    Contour {
        start: pts[0],
        segs: pts[1..]
            .iter()
            .chain(std::iter::once(&pts[0]))
            .map(|&to| Seg::Line { to })
            .collect(),
        closed: true,
    }
}

/// `c` scaled by `k`/1000 about `about`.
fn scaled(c: &Contour, about: Point, k: i32) -> Contour {
    let s = |p: Point| {
        let f = |v: i32, o: i32| {
            o + i32::try_from((i64::from(v - o) * i64::from(k)) / 1_000).unwrap_or(0)
        };
        Point::new(f(p.x, about.x), f(p.y, about.y))
    };
    Contour {
        start: s(c.start),
        segs: c
            .segs
            .iter()
            .map(|g| match *g {
                Seg::Line { to } => Seg::Line { to: s(to) },
                Seg::Arc {
                    to,
                    radius,
                    large,
                    clockwise,
                } => Seg::Arc {
                    to: s(to),
                    radius: i32::try_from(i64::from(radius) * i64::from(k) / 1_000).unwrap_or(1),
                    large,
                    clockwise,
                },
            })
            .collect(),
        closed: c.closed,
    }
}

/// The extras sheet and its key.
pub(crate) fn extras() -> (Document, Vec<Entry>) {
    let (mut engrave, mut score, mut cut, mut release) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());

    // 1. Pin fits: holes for 3 mm dowel or rod, Ø3.0 / 3.1 / 3.2 / 3.3,
    //    marked by 1–4 engraved dots.
    for (i, d) in [3_000, 3_100, 3_200, 3_300].into_iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        let x = mm(10) + i * mm(8);
        cut.push(circle(x, mm(14), d));
        for dot in 0..=i {
            engrave.push(rect(x - mm(2) + dot * 1_100, mm(8), 700, 700));
        }
    }

    // 2. Tiny holes, two patches: left on bare (masked) wood, right on
    //    pre-sealed wood. Columns Ø1.0 / 1.2 / 1.5 / 1.8 / 2.0, 3 rows.
    for x0 in [mm(50), mm(85)] {
        for (c, d) in [1_000, 1_200, 1_500, 1_800, 2_000].into_iter().enumerate() {
            for r in 0..3 {
                let c = i32::try_from(c).unwrap_or(0);
                cut.push(circle(x0 + c * mm(6), mm(8) + r * mm(5), d));
            }
        }
    }

    // 3. Acute spikes: triangular holes 12 mm tall with tip angles 10°,
    //    15°, 20°, 30° and 45°, tips up.
    // tan(angle / 2) for 10°, 15°, 20°, 30° and 45°, in millionths.
    for (i, tan_half) in [87_489, 131_652, 176_327, 267_949, 414_214]
        .into_iter()
        .enumerate()
    {
        let i = i32::try_from(i).unwrap_or(0);
        let (tip_x, tip_y, h) = (mm(12) + i * mm(14), mm(28), mm(12));
        let half = i32::try_from(i64::from(h) * tan_half / 1_000_000).unwrap_or(0);
        cut.push(polygon(&[
            Point::new(tip_x, tip_y),
            Point::new(tip_x + half, tip_y + h),
            Point::new(tip_x - half, tip_y + h),
        ]));
    }

    // 4. Label legibility: the layer numbers' digits, scored at 3, 4, 5
    //    (the size used) and 6 mm tall.
    for (i, k) in [600, 800, 1_000, 1_200].into_iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        let at = Point::new(mm(15) + i * mm(25), mm(52));
        for c in ll_gen::label::number(1_234, at) {
            score.push(scaled(&c, at, k));
        }
    }

    // 5. Glue squeeze-out: two 50 × 14 mm strips, each with four Ø4 holes
    //    and its glue zone engraved 1.75 mm clear of them (as on a glued
    //    layer). Glue them face to face, holes lined up, and clamp.
    for y in [mm(62), mm(80)] {
        let x0 = mm(5);
        let holes: Vec<i32> = (0..4).map(|h| x0 + mm(8) + h * mm(12)).collect();
        for &hx in &holes {
            cut.push(circle(hx, y + mm(7), mm(4)));
        }
        // The zone: bands between the holes, each 2 + 1.75 mm clear of a
        // hole's centre line, and 1 mm in from the strip's ends.
        let clear = 2_000 + 1_750;
        let mut edges = vec![x0 + mm(1)];
        for &hx in &holes {
            edges.push(hx - clear);
            edges.push(hx + clear);
        }
        edges.push(x0 + mm(49));
        for band in edges.chunks_exact(2) {
            if band[1] > band[0] {
                engrave.push(rect(band[0], y + mm(1), band[1] - band[0], mm(12)));
            }
        }
        release.push(rect(x0, y, mm(50), mm(14)));
    }

    // 6. Timing shapes: nine Ø8 circles and nine 8 mm squares, cut.
    for k in 0..9 {
        cut.push(circle(mm(60) + k * mm(10), mm(70), mm(8)));
        cut.push(rect(mm(56) + k * mm(10), mm(80), mm(8), mm(8)));
    }

    // 7. Thickness: a 20 × 20 mm square to measure at its four corners.
    release.push(rect(mm(5), mm(98), mm(20), mm(20)));

    // 8. Edge-lit falloff strip: a 112 × 15 mm strip with 2 mm engraved
    //    bars 10–100 mm from its left edge (for acrylic; on wood it shows
    //    the engrave only).
    for k in 1..=10 {
        engrave.push(rect(mm(30) + k * mm(10) - mm(1), mm(100), mm(2), mm(11)));
    }
    release.push(rect(mm(30), mm(98), mm(112), mm(15)));

    // 9. Drift squares in the other three corners: 10 mm, cut by the
    //    outline layer (with its extra pass).
    for (x, y) in [(mm(285), mm(5)), (mm(5), mm(285)), (mm(285), mm(285))] {
        release.push(rect(x, y, mm(10), mm(10)));
    }
    // The block's carrier, cut last.
    release.push(rect(mm(1), mm(1), mm(150), mm(120)));

    let key = vec![
        Entry {
            what: "1 Pin holes Ø3.0 / 3.1 / 3.2 / 3.3 (dots 1–4)",
            measure: "the snuggest your 3 mm dowel or rod pushes into by hand",
        },
        Entry {
            what: "2 Tiny holes Ø1.0–2.0: left patch on bare wood, right on sealed wood",
            measure: "the smallest that dropped out in each, and how long weeding the rest took",
        },
        Entry {
            what: "3 Spikes 10° / 15° / 20° / 30° / 45°",
            measure: "the sharpest whose tip came out clean (no burnt-off point)",
        },
        Entry {
            what: "4 Digits 3 / 4 / 5 / 6 mm tall (scored)",
            measure: "the smallest you can read at arm's length",
        },
        Entry {
            what: "5 Glue strips: glue face to face, holes lined up, clamp",
            measure: "whether glue squeezed into the holes (the zone stops 1.75 mm short)",
        },
        Entry {
            what: "6 Timing shapes: 9 circles + 9 squares",
            measure: "time the whole sheet with a stopwatch, then `ll-cli time-calibrate`",
        },
        Entry {
            what: "7 Thickness square 20 × 20",
            measure: "thickness at its 4 corners with calipers: give the mean as --thickness",
        },
        Entry {
            what: "8 Falloff strip (bars 10–100 mm from the edge)",
            measure: "on acrylic, edge-lit from the left: the last bar that still glows",
        },
        Entry {
            what: "9 Drift squares in the three far corners",
            measure: "a doubled edge on any square means the passes drift there",
        },
    ];
    let item = |op, contours| PathItem { op, contours };
    let doc = Document {
        width_um: SHEET.0,
        height_um: SHEET.1,
        paths: [
            item(Op::Engrave, engrave),
            item(Op::Score, score),
            item(Op::Cut, cut),
            item(Op::Release, release),
        ]
        .into_iter()
        .filter(|p| !p.contours.is_empty())
        .collect(),
    };
    (doc, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn the_extras_sheet_lints_and_has_every_test() {
        let (doc, key) = extras();
        let svg = write(&doc);
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        assert_eq!(key.len(), 9);
        let n = |op: Op| {
            doc.paths
                .iter()
                .find(|p| p.op == op)
                .map_or(0, |p| p.contours.len())
        };
        // 4 pin holes + 30 tiny holes + 5 spikes + 8 glue holes + 18 timing.
        assert_eq!(n(Op::Cut), 4 + 30 + 5 + 8 + 18);
        // Every test sits inside the block's carrier (its last outline),
        // except the drift squares in the far corners.
        let carrier = (1_000, 1_000, 151_000, 121_000);
        for p in doc.paths.iter().filter(|p| p.op != Op::Release) {
            for c in &p.contours {
                for v in c.vertices() {
                    assert!(
                        v.x > carrier.0 && v.x < carrier.2 && v.y > carrier.1 && v.y < carrier.3,
                        "{v:?} outside the carrier"
                    );
                }
            }
        }
        // 2 strips, thickness square, falloff strip, 3 drift squares, carrier.
        assert_eq!(n(Op::Release), 8);
        // Everything inside the sheet.
        for p in &doc.paths {
            for c in &p.contours {
                for v in c.vertices() {
                    assert!((0..=SHEET.0).contains(&v.x) && (0..=SHEET.1).contains(&v.y));
                }
            }
        }
    }

    #[test]
    fn a_spike_has_its_tip_angle() {
        let (doc, _) = extras();
        let cut = &doc.paths.iter().find(|p| p.op == Op::Cut).unwrap().contours;
        let spikes: Vec<&Contour> = cut.iter().filter(|c| c.segs.len() == 3).collect();
        assert_eq!(spikes.len(), 5);
        let base = |c: &Contour| {
            let xs: Vec<i32> = c.vertices().map(|p| p.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        // 10°: base = 2 · 12 mm · tan 5° ≈ 2.10 mm.
        assert!((base(spikes[0]) - 2_100).abs() < 20, "{}", base(spikes[0]));
    }
}
