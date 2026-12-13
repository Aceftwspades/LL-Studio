//! **GRBL G-code** (PLAN M10's direct GRBL G-code): a sheet written as a
//! program a GRBL laser (the A20 Pro's controller) runs as it is, for
//! running without LightBurn (LaserGRBL, a sender, the machine's own
//! offline controller).
//!
//! - **Safe by construction:** millimetres and absolute coordinates
//!   (`G21 G90`); the laser in **dynamic power** (`M4`: power scales with
//!   speed, so corners and slow-downs don't burn through), and **off on
//!   every travel** (`G0` moves with `S0`); the program starts and ends
//!   with the laser off (`M5`) and leaves the head where it finished.
//! - **Axes:** the bed's origin is its front left, y up; the sheet is
//!   flipped onto it, as the `.lbrn2` project is.
//! - **Order:** engrave, score, holes, outlines (the outlines last, every
//!   pass of the holes before them), within each the cut order as written
//!   (holes spread for heat). Each contour is cut `passes` times before
//!   the next.
//! - **Engrave:** GRBL has no fill, so engraved areas are hatched: rows
//!   0.1 mm apart, alternating direction, each run of the row inside the
//!   area cut as a line.
//! - **Settings:** the material's speed and passes; powers as fractions of
//!   the controller's maximum `S` (`$30`, 1000 by default): 100 % cut,
//!   15 % score at three times the cut speed, 20 % engrave at 100 mm/s.
//!   They are seeds: the header says so, and a dry run (power 0) first is
//!   the owner's check.

use crate::svg::Op;
use crate::svg::write::Document;
use crate::time::CutSettings;
use ll_core::flatten::flatten;
use ll_core::geom::Point;
use std::fmt::Write as _;

/// Arc flattening tolerance, µm.
const TOL: i32 = 5;
/// Engrave hatch row spacing, µm.
const HATCH: i32 = 100;

/// One operation's settings: feed (mm/min), power (share of `S` max,
/// ‰) and passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pass {
    feed: u32,
    power_milli: u32,
    passes: u32,
}

fn pass_for(op: Op, cut: CutSettings) -> Pass {
    // µm/s → mm/min.
    let cut_feed = cut.speed_um_s.saturating_mul(60) / 1_000;
    match op {
        Op::Engrave => Pass {
            feed: 6_000,
            power_milli: 200,
            passes: 1,
        },
        Op::Score => Pass {
            feed: cut_feed.saturating_mul(3),
            power_milli: 150,
            passes: 1,
        },
        Op::Cut | Op::Shared => Pass {
            feed: cut_feed,
            power_milli: 1_000,
            passes: u32::from(cut.passes),
        },
        // One pass more for the outlines, as the time estimate assumes.
        Op::Release => Pass {
            feed: cut_feed,
            power_milli: 1_000,
            passes: u32::from(cut.passes) + 1,
        },
    }
}

/// µm as mm with up to 3 decimals.
fn mm(um: i64) -> String {
    let sign = if um < 0 { "-" } else { "" };
    let a = um.unsigned_abs();
    let (int, frac) = (a / 1000, a % 1000);
    if frac == 0 {
        format!("{sign}{int}")
    } else {
        let f = format!("{frac:03}");
        format!("{sign}{int}.{}", f.trim_end_matches('0'))
    }
}

/// The hatch lines filling closed `rings` (even–odd), rows `HATCH` apart,
/// alternating direction: each a (from, to) pair.
fn hatch(rings: &[Vec<Point>]) -> Vec<(Point, Point)> {
    let (lo, hi) = rings
        .iter()
        .flatten()
        .fold((i32::MAX, i32::MIN), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    if lo > hi {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut row = 0_u32;
    let mut y = lo + HATCH / 2;
    while y < hi {
        // Crossings of the row with every edge (half-open, so a vertex on
        // the row counts once).
        let mut xs: Vec<i64> = Vec::new();
        for r in rings {
            let n = r.len();
            for k in 0..n {
                let (a, b) = (r[k], r[(k + 1) % n]);
                if (a.y <= y) != (b.y <= y) {
                    let t = f64::from(y - a.y) / f64::from(b.y - a.y);
                    #[expect(clippy::cast_possible_truncation, reason = "µm on a sheet")]
                    let x = (f64::from(a.x) + t * f64::from(b.x - a.x)).round() as i64;
                    xs.push(x);
                }
            }
        }
        xs.sort_unstable();
        let mut runs: Vec<(Point, Point)> = xs
            .chunks_exact(2)
            .filter_map(|c| {
                let (a, b) = (i32::try_from(c[0]).ok()?, i32::try_from(c[1]).ok()?);
                (b > a).then(|| (Point::new(a, y), Point::new(b, y)))
            })
            .collect();
        if row % 2 == 1 {
            runs.reverse();
            for r in &mut runs {
                *r = (r.1, r.0);
            }
        }
        out.extend(runs);
        row += 1;
        y += HATCH;
    }
    out
}

/// The sheet as a GRBL program, powers scaled to `s_max` (the
/// controller's `$30`).
#[must_use]
pub fn write(doc: &Document, cut: CutSettings, s_max: u32) -> String {
    let h = i64::from(doc.height_um);
    let at = |p: Point| format!("X{} Y{}", mm(i64::from(p.x)), mm(h - i64::from(p.y)));
    let s_of = |pass: Pass| u64::from(s_max) * u64::from(pass.power_milli) / 1_000;
    let mut g = String::new();
    let _ = writeln!(
        g,
        "; LL Studio: one sheet, {} × {} mm",
        mm(i64::from(doc.width_um)),
        mm(h)
    );
    g.push_str("; Seed settings: the material's speed and passes, power 100 % cut, 15 % score,\n");
    g.push_str("; 20 % engrave. Check them, and run once at power 0 (a dry run) first.\n");
    g.push_str("G21 G90\nM5\n");
    let order = [Op::Engrave, Op::Score, Op::Cut, Op::Shared, Op::Release];
    for op in order {
        let items: Vec<_> = doc.paths.iter().filter(|p| p.op == op).collect();
        if items.is_empty() {
            continue;
        }
        let pass = pass_for(op, cut);
        let s = s_of(pass);
        let _ = writeln!(
            g,
            "; {op:?}: F{} S{s} ({} ‰ of S{s_max}), {} pass(es)",
            pass.feed, pass.power_milli, pass.passes
        );
        g.push_str("M4 S0\n");
        if op == Op::Engrave {
            let rings: Vec<Vec<Point>> = items
                .iter()
                .flat_map(|i| i.contours.iter())
                .map(|c| flatten(c, TOL))
                .filter(|r| r.len() >= 3)
                .collect();
            for (a, b) in hatch(&rings) {
                let _ = writeln!(g, "G0 {} S0", at(a));
                let _ = writeln!(g, "G1 {} F{} S{s}", at(b), pass.feed);
            }
        } else {
            for c in items.iter().flat_map(|i| i.contours.iter()) {
                let pts = flatten(c, TOL);
                let Some(&first) = pts.first() else {
                    continue;
                };
                for _ in 0..pass.passes.max(1) {
                    let _ = writeln!(g, "G0 {} S0", at(first));
                    let mut line = format!("G1 F{} S{s}", pass.feed);
                    for &p in pts.iter().skip(1) {
                        let _ = write!(line, "\nG1 {}", at(p));
                    }
                    if c.closed {
                        let _ = write!(line, "\nG1 {}", at(first));
                    }
                    g.push_str(&line);
                    g.push('\n');
                }
            }
        }
        g.push_str("S0\n");
    }
    g.push_str("M5\n; end\n");
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::write::PathItem;
    use ll_core::geom::Contour;

    fn square(x: i32, y: i32, s: i32) -> Contour {
        Contour::polygon(&[
            Point::new(x, y),
            Point::new(x + s, y),
            Point::new(x + s, y + s),
            Point::new(x, y + s),
        ])
        .unwrap_or_else(|| unreachable!())
    }

    fn cut() -> CutSettings {
        CutSettings {
            speed_um_s: 5_000,
            passes: 2,
        }
    }

    #[test]
    fn a_program_is_safe_and_ordered() {
        let doc = Document {
            width_um: 100_000,
            height_um: 80_000,
            paths: vec![
                PathItem {
                    op: Op::Release,
                    contours: vec![square(5_000, 5_000, 60_000)],
                },
                PathItem {
                    op: Op::Cut,
                    contours: vec![square(10_000, 10_000, 20_000)],
                },
            ],
        };
        let g = write(&doc, cut(), 1_000);
        // Laser off at both ends; dynamic power; mm, absolute.
        assert!(g.contains("G21 G90\nM5\n"));
        assert!(g.trim_end().ends_with("M5\n; end"));
        assert!(g.contains("M4 S0"));
        assert!(!g.contains("M3"));
        // Every travel with the laser off.
        for line in g.lines().filter(|l| l.starts_with("G0")) {
            assert!(line.ends_with(" S0"), "{line}");
        }
        // Holes (2 passes) before outlines (3 passes); 5 mm/s = 300 mm/min.
        let holes = g.find("; Cut").unwrap_or(usize::MAX);
        let outlines = g.find("; Release").unwrap_or(0);
        assert!(holes < outlines);
        assert!(g.contains("F300 S1000"));
        assert_eq!(g.matches("G0 X10 Y70 S0").count(), 2, "the hole, twice");
        assert_eq!(
            g.matches("G0 X5 Y75 S0").count(),
            3,
            "the outline, three times"
        );
    }

    #[test]
    fn engraving_is_hatched_inside_the_area() {
        // A 2 mm square with a 1 mm hole: rows through the hole are split.
        let outer = vec![
            Point::new(0, 0),
            Point::new(2_000, 0),
            Point::new(2_000, 2_000),
            Point::new(0, 2_000),
        ];
        let inner = vec![
            Point::new(500, 500),
            Point::new(1_500, 500),
            Point::new(1_500, 1_500),
            Point::new(500, 1_500),
        ];
        let lines = hatch(&[outer, inner]);
        // 20 rows; the 10 through the hole are two runs each.
        assert_eq!(lines.len(), 30);
        for (a, b) in &lines {
            assert!(a.y == b.y);
            let (l, r) = (a.x.min(b.x), a.x.max(b.x));
            assert!(r <= 500 || l >= 1_500 || (a.y < 500 || a.y > 1_500));
        }
    }
}
