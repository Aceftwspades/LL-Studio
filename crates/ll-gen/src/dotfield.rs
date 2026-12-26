//! `dotfield`: a Poisson-disc field of round holes (PLAN §4 "dot fields",
//! M3a): blue noise, every pair at least a wall apart, the dots' size graded
//! from the centre to the rim, as a starfield or bokeh.
//!
//! - **Placement:** Bridson's growth from a seed dot, 30 tries round each
//!   active dot at one to two spacings, where the spacing between dots i
//!   and j is rᵢ + rⱼ + wall: the pairwise wall check, on a grid of cells so
//!   only nearby dots are compared.
//! - **Sizes:** a dot's radius follows its distance from the centre, from
//!   `dot`/2 at the centre to `dot_edge`/2 at the rim, never under half the
//!   minimum gap nor a 6 mm² hole.
//! - **Mixed sizes** ([`mixed`], where `small` is given): large and small dots
//!   side by side, as lights out of focus. The large ones are placed first,
//!   then smaller and smaller ones in the gaps they leave, each as large as
//!   its gap allows, so more of the wood is open than equal dots can.
//! - Dots stay half a wall inside the rim and the hub; the band's seed
//!   decides the field, the same seed the same field.
//!
//! Lengths are µm; the piece is centred on (0, 0).

use crate::lace::{circle, round};
use ll_core::geom::Contour;
use ll_model::rng::Rng;

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DotSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Dot diameter at the centre.
    pub dot: i32,
    /// Dot diameter at the rim.
    pub dot_edge: i32,
    /// The smallest dots' diameter where sizes are mixed, the largest being
    /// `dot` (0: they go by the distance from the centre).
    pub small: i32,
    /// Narrowest wall between dots.
    pub wall: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Solid ring round the centre hole.
    pub hub: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
    /// Random seed.
    pub seed: u64,
}

impl DotSpec {
    /// A 200 mm field: 8 mm dots at the centre, 3 mm at the rim.
    pub fn field_200() -> Self {
        Self {
            diameter: 200_000,
            rim: 12_000,
            dot: 8_000,
            dot_edge: 3_000,
            small: 0,
            wall: 2_500,
            centre_hole: 0,
            hub: 6_000,
            hang_hole: 4_000,
            seed: 1,
        }
    }
}

/// How many sizes mixed dots are placed in, and how many places are tried
/// for each.
const SIZES: (u32, u32) = (9, 3_000);

/// Dots of mixed sizes as (x, y, r), µm; `min_r` the smallest radius allowed.
pub fn mixed(spec: &DotSpec, min_r: f64) -> Vec<(f64, f64, f64)> {
    let wall = f64::from(spec.wall);
    let r_out = f64::from(spec.diameter / 2 - spec.rim) - wall / 2.0;
    let r_in = if spec.centre_hole > 0 {
        f64::from(spec.centre_hole / 2 + spec.hub) + wall / 2.0
    } else {
        0.0
    };
    if r_out <= r_in {
        return Vec::new();
    }
    let small = (f64::from(spec.small) / 2.0).max(min_r);
    let large = (f64::from(spec.dot) / 2.0).clamp(small, (r_out - r_in) / 2.0);
    let mut rng = Rng::new(spec.seed);
    let mut dots: Vec<(f64, f64, f64)> = Vec::new();
    let (sizes, tries) = SIZES;
    let size = |k: u32| large * libm::pow(small / large, f64::from(k) / f64::from(sizes - 1));
    for k in 0..sizes {
        // No larger than the size before, no smaller than this one.
        let (least, most) = (size(k), if k == 0 { large } else { size(k - 1) });
        // Room for the smaller ones too: this size takes no more than its
        // share of what's open.
        let whole = core::f64::consts::PI * (r_out * r_out - r_in * r_in);
        let mut left = if k + 1 == sizes { whole } else { 0.24 * whole };
        for _ in 0..tries {
            let a = rng.range_f64(0.0, core::f64::consts::TAU);
            let d = libm::sqrt(rng.range_f64(r_in * r_in, r_out * r_out));
            let p = (d * libm::cos(a), d * libm::sin(a));
            let edge = (r_out - d).min(if r_in > 0.0 { d - r_in } else { f64::MAX });
            let room = dots
                .iter()
                .map(|q| libm::hypot(q.0 - p.0, q.1 - p.1) - q.2 - wall)
                .fold(edge, f64::min);
            if room >= least && left > 0.0 {
                let r = room.min(most);
                dots.push((p.0, p.1, r));
                left -= core::f64::consts::PI * r * r;
            }
        }
    }
    dots
}

/// The dots as (x, y, r), µm; `min_r` the smallest radius allowed.
pub fn dots(spec: &DotSpec, min_r: f64) -> Vec<(f64, f64, f64)> {
    let wall = f64::from(spec.wall);
    let r_out = f64::from(spec.diameter / 2 - spec.rim) - wall / 2.0;
    let r_in = if spec.centre_hole > 0 {
        f64::from(spec.centre_hole / 2 + spec.hub) + wall / 2.0
    } else {
        0.0
    };
    if r_out <= r_in {
        return Vec::new();
    }
    let (rc, re) = (f64::from(spec.dot) / 2.0, f64::from(spec.dot_edge) / 2.0);
    let radius = |p: (f64, f64)| {
        let t = (libm::hypot(p.0, p.1) / r_out).clamp(0.0, 1.0);
        (rc + (re - rc) * t).max(min_r)
    };
    let r_min = rc.min(re).max(min_r);
    let r_max = rc.max(re).max(min_r);
    let cell = (2.0 * r_min + wall) / core::f64::consts::SQRT_2;
    let n = usize::try_from(round(2.0 * r_out / cell) + 3).unwrap_or(1);
    let reach = usize::try_from(round(libm::ceil((2.0 * r_max + wall) / cell)) + 1).unwrap_or(1);
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); n * n];
    let idx = |p: (f64, f64)| -> Option<(usize, usize)> {
        let gx = usize::try_from(round((p.0 + r_out) / cell)).ok()?;
        let gy = usize::try_from(round((p.1 + r_out) / cell)).ok()?;
        (gx < n && gy < n).then_some((gx, gy))
    };
    let fits = |p: (f64, f64), r: f64| {
        let d = libm::hypot(p.0, p.1);
        d + r <= r_out && (r_in <= 0.0 || d - r >= r_in)
    };
    let mut pts: Vec<(f64, f64, f64)> = Vec::new();
    let clear = |p: (f64, f64), r: f64, pts: &[(f64, f64, f64)], grid: &[Vec<usize>]| -> bool {
        let Some((gx, gy)) = idx(p) else { return false };
        for y in gy.saturating_sub(reach)..=(gy + reach).min(n - 1) {
            for x in gx.saturating_sub(reach)..=(gx + reach).min(n - 1) {
                for &k in &grid[y * n + x] {
                    let q = pts[k];
                    if libm::hypot(q.0 - p.0, q.1 - p.1) < r + q.2 + wall {
                        return false;
                    }
                }
            }
        }
        true
    };
    let mut rng = Rng::new(spec.seed);
    // Start at the top of the middle ring (or the centre of a disc).
    let start = if r_in > 0.0 {
        (0.0, -(r_in + r_out) / 2.0)
    } else {
        (0.0, 0.0)
    };
    let r0 = radius(start);
    if !fits(start, r0) {
        return Vec::new();
    }
    pts.push((start.0, start.1, r0));
    if let Some((gx, gy)) = idx(start) {
        grid[gy * n + gx].push(0);
    }
    let mut active = vec![0usize];
    while let Some(&a) = active.last() {
        let base = pts[a];
        let mut placed = false;
        for _ in 0..30 {
            let ang = rng.range_f64(0.0, core::f64::consts::TAU);
            let step = base.2 + r_min + wall;
            let dist = rng.range_f64(step, 2.0 * (base.2 + r_max) + wall);
            let p = (
                base.0 + dist * libm::cos(ang),
                base.1 + dist * libm::sin(ang),
            );
            let r = radius(p);
            if fits(p, r) && clear(p, r, &pts, &grid) {
                let k = pts.len();
                pts.push((p.0, p.1, r));
                if let Some((gx, gy)) = idx(p) {
                    grid[gy * n + gx].push(k);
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

/// The holes: the dots (each 2 µm smaller, so rounding never leaves a pair
/// a hair under a wall apart), the centre hole and the hang hole.
pub fn dotfield(spec: &DotSpec, min_gap: i32) -> Vec<Contour> {
    // The smallest dot: half the minimum gap, and a 6 mm² hole.
    let min_r = (f64::from(min_gap) / 2.0).max(1_400.0);
    let dots = if spec.small > 0 {
        mixed(spec, min_r)
    } else {
        dots(spec, min_r)
    };
    let mut out: Vec<Contour> = dots
        .into_iter()
        .map(|(x, y, r)| circle(round(x), round(y), round(2.0 * r) - 4, false))
        .collect();
    if spec.centre_hole > 0 {
        out.push(circle(0, 0, spec.centre_hole, false));
    }
    if spec.hang_hole > 0 {
        out.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn every_pair_keeps_a_wall_and_sizes_follow_the_radius() {
        let spec = DotSpec::field_200();
        let d = dots(&spec, 1_400.0);
        assert!(d.len() > 80, "{} dots", d.len());
        for (i, a) in d.iter().enumerate() {
            for b in &d[i + 1..] {
                let gap = libm::hypot(a.0 - b.0, a.1 - b.1) - a.2 - b.2;
                assert!(gap >= 2_500.0 - 1e-6, "dots {gap:.0} µm apart");
            }
            let t = libm::hypot(a.0, a.1) / (88_000.0 - 1_250.0);
            let want = 4_000.0 + (1_500.0 - 4_000.0) * t.min(1.0);
            assert!(
                (a.2 - want.max(1_400.0)).abs() < 1.0,
                "a dot of {} at {t:.2}",
                a.2
            );
        }
        // Blue noise: the field is dense, not sparse: at least half as many
        // dots as a hexagonal packing of the mean spacing would hold.
        let area = core::f64::consts::PI * 86_750.0 * 86_750.0;
        #[expect(clippy::cast_precision_loss, reason = "a test's count")]
        let mean_r = d.iter().map(|p| p.2).sum::<f64>() / d.len() as f64;
        let hex =
            area / (3.0_f64.sqrt() / 2.0 * (2.0 * mean_r + 2_500.0) * (2.0 * mean_r + 2_500.0));
        #[expect(clippy::cast_precision_loss, reason = "a test's count")]
        let ratio = d.len() as f64 / hex;
        assert!(ratio > 0.5, "{} dots, {hex:.0} at best", d.len());
    }

    #[test]
    fn mixed_dots_fill_the_gaps_between_large_ones() {
        let spec = DotSpec {
            diameter: 260_000,
            rim: 18_000,
            dot: 30_000,
            small: 6_000,
            hang_hole: 0,
            ..DotSpec::field_200()
        };
        let d = mixed(&spec, 1_400.0);
        for (i, a) in d.iter().enumerate() {
            assert!((3_000.0..=15_000.0).contains(&a.2), "a dot of {}", a.2);
            assert!(
                libm::hypot(a.0, a.1) + a.2 <= 112_000.0 - 1_250.0 + 1e-6,
                "a dot over the rim"
            );
            for b in &d[i + 1..] {
                let gap = libm::hypot(a.0 - b.0, a.1 - b.1) - a.2 - b.2;
                assert!(gap >= 2_500.0 - 1e-6, "dots {gap:.0} µm apart");
            }
        }
        // Several of the largest, and many of the small ones.
        let count = |from: f64, to: f64| d.iter().filter(|p| (from..to).contains(&p.2)).count();
        let sizes = (count(14_000.0, 16_000.0), count(0.0, 5_000.0));
        assert!(sizes.0 >= 4 && sizes.1 >= 10, "{sizes:?}");
        // They leave more open than dots of one size in between do.
        let open = |d: &[(f64, f64, f64)]| -> f64 {
            d.iter()
                .map(|p| core::f64::consts::PI * p.2 * p.2)
                .sum::<f64>()
        };
        let even = DotSpec {
            dot: 16_000,
            dot_edge: 16_000,
            small: 0,
            ..spec
        };
        let (all, even) = (open(&d), open(&dots(&even, 1_400.0)));
        assert!(all > 1.2 * even, "{all:.0} against {even:.0}");
        // The seed decides the field.
        assert_eq!(d, mixed(&spec, 1_400.0));
        assert_ne!(d, mixed(&DotSpec { seed: 2, ..spec }, 1_400.0));
        // No less where the smallest and the largest are the same.
        let same = DotSpec {
            small: 30_000,
            ..spec
        };
        assert!(mixed(&same, 1_400.0).iter().all(|p| p.2 > 14_999.0));
    }

    #[test]
    fn the_seed_decides_the_field_and_the_sheet_cuts_clean() {
        let a = dotfield(&DotSpec::field_200(), 2_500);
        assert_eq!(a, dotfield(&DotSpec::field_200(), 2_500));
        let b = dotfield(
            &DotSpec {
                seed: 2,
                ..DotSpec::field_200()
            },
            2_500,
        );
        assert_ne!(a, b);
        for spec in [
            DotSpec::field_200(),
            DotSpec {
                diameter: 160_000,
                rim: 18_000,
                dot: 26_000,
                small: 4_000,
                ..DotSpec::field_200()
            },
            DotSpec {
                diameter: 260_000,
                rim: 18_000,
                centre_hole: 100_000,
                dot: 4_000,
                dot_edge: 9_000,
                ..DotSpec::field_200()
            },
        ] {
            let holes = dotfield(&spec, 2_500);
            let outline = circle(0, 0, spec.diameter, true);
            let m = cut_holes(&[outline], &holes, 10, 2_500).unwrap().material;
            assert!(connectivity(&m).is_empty(), "falls apart");
            assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin walls");
            assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "narrow gaps");
        }
    }
}
