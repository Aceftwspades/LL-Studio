//! `kumiko`: Japanese lattice patterns (PLAN §4, M3a), built with the
//! wallpaper groups: each pattern is a few strokes in one fundamental
//! domain, replicated, noded with the rim circle, and every cell opened
//! with walls and rounded corners like any arrangement.
//!
//! The strokes, for a lattice point O = (0, 0), the edge midpoint
//! M = (a/2, 0), and C, the centroid of the triangle O, (a, 0),
//! (a/2, a√3/2), or Q = (a/2, a/2), the square cell's centre:
//!
//! | pattern | group | strokes | cells |
//! |---|---|---|---|
//! | `triangle` | p6m | OM | the triangle grid |
//! | `asanoha` | p6m | OM, OC | hemp leaf: each triangle in three, 30° points |
//! | `mitsukude` | p6m | OM, CM | three legs: each triangle in three kites |
//! | `goma` | p6m | OM, OC, CM | sesame: each triangle in six |
//! | `kikko` | p6m | MC, its ⅗ copy, a spoke | tortoise shell: hexagons in hexagons |
//! | `kagome` | p6m | M to the 30° line | basket weave: hexagons and triangles |
//! | `mitsuba` | p3m1 | OM, CM | three leaves: kites in alternate triangles |
//! | `square` | p4m | OM | the square grid |
//! | `yotsude` | p4m | OM, OQ | four legs: each square in four |
//! | `octagon` | p4m | 4.8.8 | octagons and small squares |
//! | `shippo` | p4m | an arc | seven treasures: overlapping circles |
//!
//! The **frame** strokes (the lattice the infill sits in: the triangle,
//! hexagon or square grid) alone make a kumiko piece's back layer. As in
//! real kumiko, where the frame bars are deeper and wider than the infill,
//! the frame lines get their own wall, by default 1.8 × the infill's (4.5
//! mm at 2.5): wide enough that a glued layer's frame keeps a strip of glue
//! clear of squeeze-out (the zone is the overlap less 1.75 mm each side).
//! Each infill cell is opened at the infill wall, cut back to its frame
//! cell opened at the frame wall, and its corners rounded again.

use crate::lace::{circle, round};
use crate::wallpaper::{Group, replicate};
use crate::web::{HOLE_MIN, between};
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a).
const EPS_F: i32 = 5;

/// Polylines in a fundamental domain, µm.
type Strokes = Vec<Vec<(f64, f64)>>;

/// A kumiko pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// The triangle grid.
    Triangle,
    /// Hemp leaf.
    Asanoha,
    /// Three legs.
    Mitsukude,
    /// Sesame.
    Goma,
    /// Tortoise shell.
    Kikko,
    /// Basket weave.
    Kagome,
    /// Three leaves, in alternate triangles.
    Mitsuba,
    /// The square grid.
    Square,
    /// Four legs.
    Yotsude,
    /// Octagons and squares.
    Octagon,
    /// Seven treasures.
    Shippo,
}

impl Pattern {
    /// Every pattern, in the order the app lists them.
    pub const ALL: [Pattern; 11] = [
        Pattern::Asanoha,
        Pattern::Goma,
        Pattern::Mitsukude,
        Pattern::Kikko,
        Pattern::Kagome,
        Pattern::Mitsuba,
        Pattern::Triangle,
        Pattern::Square,
        Pattern::Yotsude,
        Pattern::Octagon,
        Pattern::Shippo,
    ];

    /// Every pattern's name, in [`Pattern::ALL`]'s order.
    pub const NAMES: [&'static str; 11] = [
        "asanoha",
        "goma",
        "mitsukude",
        "kikko",
        "kagome",
        "mitsuba",
        "triangle",
        "square",
        "yotsude",
        "octagon",
        "shippo",
    ];

    /// The pattern's name.
    pub const fn name(self) -> &'static str {
        match self {
            Pattern::Triangle => "triangle",
            Pattern::Asanoha => "asanoha",
            Pattern::Mitsukude => "mitsukude",
            Pattern::Goma => "goma",
            Pattern::Kikko => "kikko",
            Pattern::Kagome => "kagome",
            Pattern::Mitsuba => "mitsuba",
            Pattern::Square => "square",
            Pattern::Yotsude => "yotsude",
            Pattern::Octagon => "octagon",
            Pattern::Shippo => "shippo",
        }
    }

    /// Parses a pattern name.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == s.trim())
    }

    /// The pattern's wallpaper group.
    pub const fn group(self) -> Group {
        match self {
            Pattern::Mitsuba => Group::P3m1,
            Pattern::Square | Pattern::Yotsude | Pattern::Octagon | Pattern::Shippo => Group::P4m,
            _ => Group::P6m,
        }
    }

    /// The lattice edge that opens every cell with room to spare at a 2.5
    /// mm wall, µm: the smallest cell's inradius grows with the edge, and
    /// asanoha's and goma's 30° points need the most.
    pub const fn default_edge(self) -> i32 {
        match self {
            Pattern::Goma => 60_000,
            Pattern::Asanoha | Pattern::Mitsukude | Pattern::Mitsuba | Pattern::Kikko => 50_000,
            Pattern::Kagome | Pattern::Triangle => 40_000,
            Pattern::Square | Pattern::Shippo => 30_000,
            Pattern::Yotsude | Pattern::Octagon => 40_000,
        }
    }

    /// (frame strokes, infill strokes) for an edge of `a`, in the group's
    /// fundamental domain.
    fn strokes(self, a: f64) -> (Strokes, Strokes) {
        let s3 = libm::sqrt(3.0);
        let o = (0.0, 0.0);
        let m = (a / 2.0, 0.0);
        let c = (a / 2.0, a / (2.0 * s3));
        let q = (a / 2.0, a / 2.0);
        let seg = |p: (f64, f64), r: (f64, f64)| vec![p, r];
        let scale = |p: (f64, f64), k: f64| (p.0 * k, p.1 * k);
        match self {
            Pattern::Triangle => (vec![seg(o, m)], vec![]),
            Pattern::Asanoha => (vec![seg(o, m)], vec![seg(o, c)]),
            Pattern::Mitsukude | Pattern::Mitsuba => (vec![seg(o, m)], vec![seg(c, m)]),
            Pattern::Goma => (vec![seg(o, m)], vec![seg(o, c), seg(c, m)]),
            Pattern::Kikko => {
                // The hexagon grid (edges through M, vertices at the
                // centroids), a hexagon ⅗ the size inside each, and a spoke
                // from each inner corner to its outer one.
                let k = 0.6;
                (
                    vec![seg(m, c)],
                    vec![seg(scale(m, k), scale(c, k)), seg(scale(c, k), c)],
                )
            }
            Pattern::Kagome => {
                // The line through M parallel to an edge, as far as the
                // domain's 30° side: (3a/8, a√3/8).
                (vec![seg(m, (3.0 * a / 8.0, a * s3 / 8.0))], vec![])
            }
            Pattern::Square => (vec![seg(o, m)], vec![]),
            Pattern::Yotsude => (vec![seg(o, m)], vec![seg(o, q)]),
            Pattern::Octagon => {
                // 4.8.8: octagon side s = a/(1 + √2); half the octagon's
                // edge across M, then the small square's edge to the
                // diagonal.
                let s = a / (1.0 + libm::sqrt(2.0));
                let v = (a / 2.0, s / 2.0);
                let d = (a + s) / 4.0;
                (vec![seg(m, v), seg(v, (d, d))], vec![])
            }
            Pattern::Shippo => {
                // The circle of radius a/√2 about (a, 0), from the x axis
                // to Q.
                let r = a / libm::sqrt(2.0);
                let from = core::f64::consts::PI;
                let to = 3.0 * core::f64::consts::PI / 4.0;
                let steps = 48;
                let arc = (0..=steps)
                    .map(|i| {
                        let t = from + (to - from) * f64::from(i) / f64::from(steps);
                        (a + r * libm::cos(t), r * libm::sin(t))
                    })
                    .collect();
                (vec![arc], vec![])
            }
        }
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KumikoSpec {
    /// Outer diameter (the pattern circle; a silhouette clips it).
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The pattern.
    pub pattern: Pattern,
    /// Lattice edge: the triangle's or square's side.
    pub edge: i32,
    /// The frame strokes only (a kumiko piece's back layer).
    pub frame_only: bool,
    /// Wall between infill cells.
    pub wall: i32,
    /// Wall along the frame lines (at least `wall`).
    pub frame_wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl KumikoSpec {
    /// A 200 mm asanoha disc.
    pub fn asanoha_200() -> Self {
        Self {
            diameter: 200_000,
            rim: 12_000,
            pattern: Pattern::Asanoha,
            edge: Pattern::Asanoha.default_edge(),
            frame_only: false,
            wall: 2_500,
            frame_wall: 4_500,
            corner: 1_000,
            turn_mdeg: 0,
            centre_hole: 0,
            hang_hole: 4_000,
        }
    }
}

/// The arrangement curves: the pattern replicated over the disc inside the
/// rim (and a little past it), with the rim's and the centre hole's
/// circles; the infill too unless `frame_only`.
fn curves(spec: &KumikoSpec) -> Vec<Path> {
    let a = f64::from(spec.edge);
    let (frame, infill) = spec.pattern.strokes(a);
    let mut motif = frame;
    if !spec.frame_only {
        motif.extend(infill);
    }
    let r_out = f64::from(spec.diameter / 2 - spec.rim);
    let turn = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
    let mut paths = Vec::new();
    let mut source = 0;
    let mut ring = |r: i32, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * r, true), EPS_F);
        pts.dedup();
        source += 1;
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(spec.diameter / 2 - spec.rim, &mut paths);
    if spec.centre_hole > 0 {
        ring(spec.centre_hole / 2 + spec.wall, &mut paths);
    }
    let mut source = 100;
    for c in replicate(spec.pattern.group(), a, &motif, r_out + a, turn) {
        let mut pts: Vec<Point> = c
            .iter()
            .map(|p| Point::new(round(p.0), round(p.1)))
            .collect();
        pts.dedup();
        if pts.len() < 2 {
            continue;
        }
        source += 1;
        paths.push(Path {
            source,
            points: pts,
            closed: false,
        });
    }
    paths
}

/// The cells inside the rim (and outside the centre hole's ring) of the
/// arrangement `spec` draws. A lattice cell larger than the window leaves a
/// ring round it, which is none of them.
fn cells(spec: &KumikoSpec) -> Vec<ll_core::arrange::faces::Face> {
    let lo = if spec.centre_hole > 0 {
        spec.centre_hole / 2 + spec.wall
    } else {
        0
    };
    let hi = spec.diameter / 2 - spec.rim;
    let mut all = faces(&node(&curves(spec)));
    all.retain(|f| between(f, lo, hi));
    all
}

/// The holes: (round holes, opened cells). Cells outside the rim (or
/// inside the centre hole's ring) stay solid.
pub fn kumiko(
    spec: &KumikoSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let frame_wall = spec.frame_wall.max(spec.wall);
    let frame_spec = KumikoSpec {
        frame_only: true,
        ..spec.clone()
    };
    let frame = open_faces(
        &cells(&frame_spec),
        frame_wall,
        spec.corner,
        min_gap,
        HOLE_MIN,
        tol,
    )?;
    let opened = if spec.frame_only || frame_wall == spec.wall {
        if spec.frame_only {
            frame
        } else {
            open_faces(&cells(spec), spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?
        }
    } else {
        // Each infill cell at the infill wall, cut back to the frame cells
        // at the frame wall, then its corners rounded again (and anything
        // too small left solid).
        let infill = open_faces(&cells(spec), spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
        let cut =
            ll_core::ops::boolean(&infill.holes, &frame.holes, ll_core::ops::Bool::Intersect)?;
        let pieces: Vec<ll_core::arrange::faces::Face> = cut
            .into_iter()
            .filter_map(|mut s| {
                if s.is_empty() {
                    return None;
                }
                let outer = s.remove(0);
                Some(ll_core::arrange::faces::Face { outer, holes: s })
            })
            .collect();
        let mut rounded = open_faces(&pieces, 0, spec.corner, min_gap, HOLE_MIN, tol)?;
        rounded.solid.extend(infill.solid);
        rounded.solid.extend(frame.solid);
        rounded
    };
    let mut round_holes = Vec::new();
    if spec.centre_hole > 0 {
        round_holes.push(circle(0, 0, spec.centre_hole, false));
    }
    if spec.hang_hole > 0 {
        round_holes.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    Ok((round_holes, opened))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn material(spec: &KumikoSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = kumiko(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn every_pattern_cuts_one_clean_connected_sheet() {
        for p in Pattern::ALL {
            for frame_only in [false, true] {
                let spec = KumikoSpec {
                    pattern: p,
                    edge: p.default_edge(),
                    frame_only,
                    ..KumikoSpec::asanoha_200()
                };
                let (m, opened) = material(&spec);
                let what = format!("{}{}", p.name(), if frame_only { " (frame)" } else { "" });
                assert!(
                    opened.holes.len() >= 6,
                    "{what}: {} holes",
                    opened.holes.len()
                );
                assert!(connectivity(&m).is_empty(), "{what} falls apart");
                assert!(
                    min_width(&m, 2_000, 10).unwrap().is_empty(),
                    "{what}: thin walls"
                );
                assert!(
                    min_gap(&m, 2_500, 10).unwrap().is_empty(),
                    "{what}: narrow gaps"
                );
            }
        }
    }

    #[test]
    fn no_hole_reaches_into_the_rim_however_large_the_cells() {
        for pattern in Pattern::ALL {
            // From a third of the window to twice as wide as it.
            for (edge, frame_only) in
                (1..=6).flat_map(|k| [(k * 28_000, true), (k * 28_000, false)])
            {
                let spec = KumikoSpec {
                    diameter: 120_000,
                    rim: 18_000,
                    pattern,
                    edge,
                    frame_only,
                    ..KumikoSpec::asanoha_200()
                };
                let (_, opened) = kumiko(&spec, 2_500, 10).unwrap();
                let name = pattern.name();
                assert!(!opened.holes.is_empty(), "{name} at {edge}: a plain disc");
                let farthest = opened.holes.iter().flatten().flatten();
                let farthest = farthest.map(|p| i64::from(p.x).pow(2) + i64::from(p.y).pow(2));
                let farthest = farthest.max().unwrap_or(0);
                assert!(farthest < 42_000 * 42_000, "{name} at {edge}, {frame_only}");
            }
        }
    }

    #[test]
    fn the_infill_splits_the_frames_cells() {
        // Well inside the rim: asanoha splits each triangle in three, goma
        // in six, so (cells ÷ frame cells) is 3 and 6. Cells counted by
        // their centre (these are all convex), so the rim's edge costs both
        // counts alike.
        for (p, k) in [
            (Pattern::Asanoha, 3),
            (Pattern::Goma, 6),
            (Pattern::Mitsukude, 3),
            (Pattern::Yotsude, 4),
        ] {
            let spec = KumikoSpec {
                diameter: 600_000,
                rim: 12_000,
                pattern: p,
                edge: p.default_edge(),
                ..KumikoSpec::asanoha_200()
            };
            let count = |frame_only: bool| {
                let all = faces(&node(&curves(&KumikoSpec {
                    frame_only,
                    ..spec.clone()
                })));
                all.iter()
                    .filter(|f| {
                        #[expect(clippy::cast_precision_loss, reason = "a test's cell centre")]
                        let n = f.outer.len() as f64;
                        let x = f.outer.iter().map(|q| f64::from(q.x)).sum::<f64>() / n;
                        let y = f.outer.iter().map(|q| f64::from(q.y)).sum::<f64>() / n;
                        libm::hypot(x, y) < 250_000.0
                    })
                    .count()
            };
            let (full, frame) = (count(false), count(true));
            #[expect(clippy::cast_precision_loss, reason = "a test's ratio")]
            let ratio = full as f64 / frame as f64;
            assert!(
                (ratio - f64::from(k)).abs() < 0.6,
                "{}: {full} cells over {frame}",
                p.name()
            );
        }
    }

    #[test]
    fn the_cell_on_the_centre_opens() {
        // Kikko, kagome, octagon and shippo have a cell centred on the
        // lattice origin, which the crop rule puts at the piece's centre.
        for p in [
            Pattern::Kikko,
            Pattern::Kagome,
            Pattern::Octagon,
            Pattern::Shippo,
        ] {
            let spec = KumikoSpec {
                pattern: p,
                edge: p.default_edge(),
                ..KumikoSpec::asanoha_200()
            };
            let (_, opened) = kumiko(&spec, 2_500, 10).unwrap();
            let centre = opened.holes.iter().any(|h| {
                ll_core::ops::boolean(
                    core::slice::from_ref(h),
                    &[vec![vec![
                        Point::new(-100, -100),
                        Point::new(100, -100),
                        Point::new(100, 100),
                        Point::new(-100, 100),
                    ]]],
                    Bool::Intersect,
                )
                .is_ok_and(|x| !x.is_empty())
            });
            assert!(centre, "{}: the centre cell stays solid", p.name());
        }
    }

    #[test]
    fn a_turn_turns_the_pattern_about_the_centre() {
        let s = KumikoSpec::asanoha_200();
        let turned = KumikoSpec {
            turn_mdeg: 15_000,
            ..s.clone()
        };
        let a = kumiko(&s, 2_500, 10).unwrap();
        let b = kumiko(&turned, 2_500, 10).unwrap();
        assert_ne!(a, b);
        // A sixth of a turn maps p6m onto itself: the same cells.
        let sixth = KumikoSpec {
            turn_mdeg: 60_000,
            ..s.clone()
        };
        let c = kumiko(&sixth, 2_500, 10).unwrap();
        assert_eq!(a.1.holes.len(), c.1.holes.len());
    }
}
