//! `voronoi`: organic Voronoi lace (PLAN §4, M2b).
//!
//! - **Seeds:** Poisson-disc sampling (Bridson, on a grid) inside the rim,
//!   so cells come out even-sized without Lloyd iterations; the band's seed
//!   drives the generator, so a re-roll is a new, reproducible pattern.
//! - **Or a sunflower's** (phyllotaxis, PLAN §4, M3a): Vogel's spiral,
//!   seed n at radius c·√n and angle n·137.508° (the golden angle), c set
//!   so the seeds are a cell apart. The cells spiral out in the sunflower's
//!   crossing arcs (its parastichies). The first eight seeds' cells make a
//!   solid medallion at the centre, its edge following whole cells, and the
//!   spiral runs on past the rim before it's cut off, so no cell is cut but
//!   at the rim.
//! - **Edges:** each Voronoi edge once, from the Delaunay triangulation
//!   (circumcentre to circumcentre), so shared corners are exact. A ring of
//!   guard seeds just outside the rim makes every edge inside the piece
//!   finite; the rim circle clips them.
//! - **Cells → holes:** noded and opened like every lace, so every wall is
//!   `wall` wide.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;
use ll_model::rng::Rng;
use spade::{DelaunayTriangulation, Point2, Triangulation};

/// Flattening tolerance for arrangement input, µm.
const EPS_F: i32 = 5;
/// Solid ring between a window and the first cells, µm.
const HUB_RING: i32 = 6_000;

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoronoiSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Typical cell size (seed spacing).
    pub cell: i32,
    /// Wall between cells.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none; a solid 6 mm hub ring surrounds it).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
    /// Random seed.
    pub seed: u64,
    /// Seeds on a sunflower's spiral, not at random.
    pub sunflower: bool,
    /// The sunflower's turn, millidegrees (to vary stacked layers).
    pub turn: i32,
}

impl VoronoiSpec {
    /// A 160 mm Voronoi lace.
    pub fn lace_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            cell: 12_000,
            wall: 2_500,
            corner: 1_500,
            centre_hole: 0,
            hang_hole: 4_000,
            seed: 1,
            sunflower: false,
            turn: 0,
        }
    }
}

/// The golden angle, radians: 360° / φ².
const GOLDEN_ANGLE: f64 = 2.399_963_229_728_653;
/// The sunflower's medallion: its first seeds' cells.
const MEDALLION: usize = 8;

/// Vogel's sunflower seeds a cell `d` apart, from radius `r_in` to
/// `r_out`, turned by `turn` radians.
fn sunflower(r_in: f64, r_out: f64, d: f64, turn: f64) -> Vec<(f64, f64)> {
    // One seed per π c² of area; hexagonal packing a cell apart has one per
    // (√3/2) d²: so c = d·√(√3 / 2π).
    let c = d * libm::sqrt(libm::sqrt(3.0) / (2.0 * core::f64::consts::PI));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few thousand seeds"
    )]
    let (first, last) = (
        libm::ceil((r_in / c) * (r_in / c)) as u32,
        libm::floor((r_out / c) * (r_out / c)) as u32,
    );
    (first.max(1)..=last)
        .map(|n| {
            let (r, a) = (
                c * libm::sqrt(f64::from(n)),
                f64::from(n) * GOLDEN_ANGLE + turn,
            );
            (r * libm::cos(a), r * libm::sin(a))
        })
        .collect()
}

/// Poisson-disc seeds (minimum spacing `d`) in the annulus `r_in..r_out`.
fn seeds(r_in: f64, r_out: f64, d: f64, rng: &mut Rng) -> Vec<(f64, f64)> {
    let cell = d / core::f64::consts::SQRT_2;
    let n = round(2.0 * r_out / cell) + 3;
    let nu = usize::try_from(n).unwrap_or(1);
    let mut grid: Vec<Option<usize>> = vec![None; nu * nu];
    let idx = |p: (f64, f64)| -> Option<usize> {
        let gx = usize::try_from(round((p.0 + r_out) / cell)).ok()?;
        let gy = usize::try_from(round((p.1 + r_out) / cell)).ok()?;
        (gx < nu && gy < nu).then_some(gy * nu + gx)
    };
    let inside = |p: (f64, f64)| {
        let r = libm::hypot(p.0, p.1);
        r >= r_in && r <= r_out
    };
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let far = |p: (f64, f64), pts: &Vec<(f64, f64)>, grid: &Vec<Option<usize>>| -> bool {
        let Some(i) = idx(p) else { return false };
        let (gx, gy) = (i % nu, i / nu);
        for y in gy.saturating_sub(2)..=(gy + 2).min(nu - 1) {
            for x in gx.saturating_sub(2)..=(gx + 2).min(nu - 1) {
                if let Some(k) = grid[y * nu + x] {
                    let q = pts[k];
                    if libm::hypot(q.0 - p.0, q.1 - p.1) < d {
                        return false;
                    }
                }
            }
        }
        true
    };
    // Start on the middle radius at the top, then grow (Bridson, k = 30).
    let start = (0.0, -(r_in + r_out) / 2.0);
    let mut active = vec![0usize];
    pts.push(start);
    if let Some(i) = idx(start) {
        grid[i] = Some(0);
    }
    while let Some(&a) = active.last() {
        let base = pts[a];
        let mut placed = false;
        for _ in 0..30 {
            let ang = rng.range_f64(0.0, core::f64::consts::TAU);
            let rad = rng.range_f64(d, 2.0 * d);
            let p = (base.0 + rad * libm::cos(ang), base.1 + rad * libm::sin(ang));
            if inside(p) && far(p, &pts, &grid) {
                let k = pts.len();
                pts.push(p);
                if let Some(i) = idx(p) {
                    grid[i] = Some(k);
                }
                active.push(k);
                placed = true;
                break;
            }
        }
        if !placed {
            active.pop();
        }
    }
    pts
}

/// The lace's holes: (round holes, opened cells).
pub fn voronoi(
    spec: &VoronoiSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r_out = spec.diameter / 2 - spec.rim;
    let cell = f64::from(spec.cell.max(3_000));
    let r_in = if spec.centre_hole > 0 {
        spec.centre_hole / 2 + HUB_RING
    } else {
        0
    };
    // A sunflower without a window: every seed from the first, the
    // medallion its first seeds' cells.
    let medallion = spec.sunflower && r_in == 0;
    let mut pts = if spec.sunflower {
        // On past the rim, so its cells are whole when it's cut off.
        sunflower(
            if medallion {
                0.0
            } else {
                f64::from(r_in) + cell / 3.0
            },
            f64::from(r_out) + cell / 2.0,
            cell,
            f64::from(spec.turn).to_radians() / 1_000.0,
        )
    } else {
        let mut rng = Rng::new(spec.seed);
        seeds(
            f64::from(r_in) + cell / 3.0,
            f64::from(r_out) - cell / 3.0,
            cell,
            &mut rng,
        )
    };
    // Guard seeds outside the rim: every edge inside it is finite.
    let rg = f64::from(r_out) + if spec.sunflower { 1.5 * cell } else { cell };
    let ng = round(core::f64::consts::TAU * rg / cell).max(8);
    for k in 0..ng {
        let a = core::f64::consts::TAU * f64::from(k) / f64::from(ng);
        pts.push((rg * libm::cos(a), rg * libm::sin(a)));
    }
    let mut tri: DelaunayTriangulation<Point2<f64>> = DelaunayTriangulation::new();
    for p in &pts {
        // Duplicates can't occur (Poisson spacing); a failed insert just skips.
        let _ = tri.insert(Point2::new(p.0, p.1));
    }
    let mut paths = Vec::new();
    let ring = |source: u32, r: i32, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * r, true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, r_out, &mut paths);
    if r_in > 0 {
        ring(1, r_in, &mut paths);
    }
    let lim = f64::from(r_out) + cell;
    let mut source = 10;
    for e in tri.undirected_voronoi_edges() {
        let [a, b] = e.vertices();
        let (Some(a), Some(b)) = (a.position(), b.position()) else {
            continue;
        };
        if libm::hypot(a.x, a.y).min(libm::hypot(b.x, b.y)) > lim {
            continue;
        }
        let (pa, pb) = (
            Point::new(round(a.x), round(a.y)),
            Point::new(round(b.x), round(b.y)),
        );
        if pa == pb {
            continue;
        }
        source += 1;
        paths.push(Path {
            source,
            points: vec![pa, pb],
            closed: false,
        });
    }
    let all = faces(&node(&paths));
    let (lo, hi) = (i64::from(r_in), i64::from(r_out));
    // Inside the rim and outside the hub: every vertex, not an average (a
    // sliver hugging the rim circle from outside averages to inside it).
    let seeds_n = pts.len();
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| {
            f.outer.iter().all(|p| {
                let r2 = i64::from(p.x).pow(2) + i64::from(p.y).pow(2);
                r2 <= (hi + 10).pow(2) && r2 >= (lo - 10).max(0).pow(2)
            })
        })
        .filter(|f| {
            // The medallion: a cell nearest one of the first seeds stays.
            if !medallion || f.outer.is_empty() {
                return true;
            }
            #[expect(clippy::cast_precision_loss, reason = "a cell's corners")]
            let n = f.outer.len() as f64;
            let (cx, cy) = f.outer.iter().fold((0.0, 0.0), |(x, y), p| {
                (x + f64::from(p.x) / n, y + f64::from(p.y) / n)
            });
            let nearest = pts[..seeds_n]
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    let d = |q: &(f64, f64)| libm::hypot(q.0 - cx, q.1 - cy);
                    d(a.1).total_cmp(&d(b.1))
                })
                .map_or(usize::MAX, |(i, _)| i);
            nearest >= MEDALLION
        })
        .collect();
    let opened = open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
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

    fn check(spec: &VoronoiSpec) -> usize {
        let (round, opened) = voronoi(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        assert!(
            connectivity(&m).is_empty(),
            "seed {} falls apart",
            spec.seed
        );
        assert!(
            min_width(&m, 2_000, 10).unwrap().is_empty(),
            "seed {} thin",
            spec.seed
        );
        assert!(
            min_gap(&m, 2_500, 10).unwrap().is_empty(),
            "seed {} narrow",
            spec.seed
        );
        opened.holes.len()
    }

    #[test]
    fn twenty_seeds_cut_clean() {
        for seed in 1..=20 {
            let n = check(&VoronoiSpec {
                seed,
                ..VoronoiSpec::lace_160()
            });
            assert!(n > 40, "seed {seed}: {n} cells");
        }
    }

    #[test]
    fn a_seed_is_reproducible_and_a_reroll_differs() {
        let s = VoronoiSpec::lace_160();
        assert_eq!(
            voronoi(&s, 2_500, 10).unwrap(),
            voronoi(&s, 2_500, 10).unwrap()
        );
        let other = VoronoiSpec { seed: 2, ..s };
        assert_ne!(
            voronoi(&s, 2_500, 10).unwrap(),
            voronoi(&other, 2_500, 10).unwrap()
        );
    }

    #[test]
    fn a_sunflower_cuts_clean_and_spirals() {
        for (d, cell) in [(160_000, 12_000), (220_000, 10_000), (120_000, 9_000)] {
            let s = VoronoiSpec {
                diameter: d,
                cell,
                sunflower: true,
                ..VoronoiSpec::lace_160()
            };
            let n = check(&s);
            // About one cell per (√3/2)·cell² of the lace's annulus.
            let r_out = f64::from(d / 2 - s.rim);
            let r_in = f64::from(cell);
            let want = core::f64::consts::PI * (r_out * r_out - r_in * r_in)
                / (libm::sqrt(3.0) / 2.0 * f64::from(cell) * f64::from(cell));
            #[expect(clippy::cast_precision_loss, reason = "a cell count")]
            let got = n as f64;
            assert!(
                got > want * 0.6 && got < want * 1.2,
                "{d}: {n} cells, about {want:.0}"
            );
        }
        // No seed in it: the same spiral every time; a turn moves it.
        let s = VoronoiSpec {
            sunflower: true,
            ..VoronoiSpec::lace_160()
        };
        assert_eq!(
            voronoi(&s, 2_500, 10).unwrap(),
            voronoi(&VoronoiSpec { seed: 9, ..s }, 2_500, 10).unwrap()
        );
        assert_ne!(
            voronoi(&s, 2_500, 10).unwrap(),
            voronoi(&VoronoiSpec { turn: 20_000, ..s }, 2_500, 10).unwrap()
        );
    }

    #[test]
    fn a_window_keeps_its_hub() {
        let n = check(&VoronoiSpec {
            centre_hole: 60_000,
            ..VoronoiSpec::lace_160()
        });
        assert!(n > 20, "{n}");
    }
}
