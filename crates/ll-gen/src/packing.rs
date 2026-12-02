//! `apollonian`: an Apollonian circle packing (PLAN §4 "dot fields / circle
//! packings", M3a). Circles fill the pattern area, each tangent to its
//! neighbours; every circle becomes a round hole shrunk by half a wall, so
//! tangent neighbours leave exactly a wall between them, and the wood is
//! the curved triangles and walls between the holes.
//!
//! - **The first circles:** a Steiner chain, n equal circles round a ring,
//!   each tangent to its neighbours and to the ring's inner and outer
//!   circles. On a disc (no centre hole) the inner circle is a hole too, the
//!   centre one: three circles round it make the classic gasket. On a
//!   mandala's window layers (a centre hole) the inner circle is the edge of
//!   the solid hub round the window, and n is the most the ring holds, the
//!   hub growing a little so a whole number fit.
//! - **Filling:** every curved triangle between three tangent circles holds
//!   one circle tangent to all three (Descartes' theorem: curvatures k₄ =
//!   k₁ + k₂ + k₃ ± 2√(k₁k₂ + k₂k₃ + k₃k₁)), which leaves three smaller
//!   triangles, and so on. Once a triangle's fourth circle is known, the new
//!   one is its reflection: (k, k·x, k·y)′ = 2 Σ₁³ − the fourth's.
//! - **Stopping:** at circles whose hole would be under `min_hole` across,
//!   or after `depth` generations.
//!
//! Lengths are µm; the piece is centred on (0, 0).

use crate::lace::{circle, round};
use ll_core::geom::Contour;

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackingSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Centre hole diameter (0 = a disc packing, with a centre circle).
    pub centre_hole: i32,
    /// Solid ring round the centre hole (with a centre hole only).
    pub hub: i32,
    /// Circles in the first ring, on a disc (3–12; with a centre hole, the
    /// ring decides).
    pub circles: u32,
    /// Generations of filling after the first ring (0–12).
    pub depth: u32,
    /// Smallest hole worth cutting, across.
    pub min_hole: i32,
    /// Wall between tangent holes.
    pub wall: i32,
    /// Rotation of the first ring, millidegrees.
    pub turn_mdeg: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl PackingSpec {
    /// A 160 mm gasket: three circles round a centre one, filled down to
    /// 3.5 mm holes.
    pub fn gasket_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            centre_hole: 0,
            hub: 6_000,
            circles: 3,
            depth: 8,
            min_hole: 3_500,
            wall: 2_500,
            turn_mdeg: 0,
            hang_hole: 4_000,
        }
    }
}

/// A circle in curvature–centre coordinates: k (1/radius, negative for one
/// that encloses the others), k·x, k·y. Reflection is linear in these.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Disk {
    k: f64,
    kx: f64,
    ky: f64,
}

impl Disk {
    fn new(x: f64, y: f64, r: f64) -> Self {
        let k = 1.0 / r;
        Self {
            k,
            kx: k * x,
            ky: k * y,
        }
    }

    /// The circle enclosing the packing, radius `r` about (0, 0).
    fn enclosing(r: f64) -> Self {
        Self {
            k: -1.0 / r,
            kx: 0.0,
            ky: 0.0,
        }
    }

    fn radius(self) -> f64 {
        (1.0 / self.k).abs()
    }

    fn centre(self) -> (f64, f64) {
        (self.kx / self.k, self.ky / self.k)
    }

    /// The circle on the other side of the triangle `a`, `b`, `c` from
    /// `self` (all four mutually tangent).
    fn reflect(self, a: Self, b: Self, c: Self) -> Self {
        Self {
            k: 2.0 * (a.k + b.k + c.k) - self.k,
            kx: 2.0 * (a.kx + b.kx + c.kx) - self.kx,
            ky: 2.0 * (a.ky + b.ky + c.ky) - self.ky,
        }
    }
}

/// The circle in the curved triangle between mutually tangent `a`, `b`, `c`
/// (the smaller of the two tangent to all three): its curvature by
/// Descartes, its centre where its distances to the three centres are the
/// tangent distances (r ± rᵢ: inside an enclosing circle, minus).
fn inscribed(a: Disk, b: Disk, c: Disk) -> Disk {
    let k = a.k + b.k + c.k + 2.0 * libm::sqrt((a.k * b.k + b.k * c.k + c.k * a.k).max(0.0));
    let r = 1.0 / k;
    let dist = |d: Disk| {
        if d.k < 0.0 {
            d.radius() - r
        } else {
            d.radius() + r
        }
    };
    // The two points at the right distances from a's and b's centres; the
    // one nearer the right distance from c's.
    let ((ax, ay), (bx, by), (cx, cy)) = (a.centre(), b.centre(), c.centre());
    let (ra, rb, rc) = (dist(a), dist(b), dist(c));
    let (dx, dy) = (bx - ax, by - ay);
    let d = libm::hypot(dx, dy);
    let along = (ra * ra - rb * rb + d * d) / (2.0 * d);
    let h = libm::sqrt((ra * ra - along * along).max(0.0));
    let (mx, my) = (ax + along * dx / d, ay + along * dy / d);
    let pick = [
        (mx - h * dy / d, my + h * dx / d),
        (mx + h * dy / d, my - h * dx / d),
    ];
    let miss = |p: (f64, f64)| (libm::hypot(p.0 - cx, p.1 - cy) - rc).abs();
    let (x, y) = if miss(pick[0]) <= miss(pick[1]) {
        pick[0]
    } else {
        pick[1]
    };
    Disk::new(x, y, r)
}

/// The packing's circles as (x, y, r), µm, largest first: the first ring
/// (and, on a disc, the centre circle), then each generation's.
pub fn circles(spec: &PackingSpec) -> Vec<(f64, f64, f64)> {
    let half = f64::from(spec.wall) / 2.0;
    // The circles the packing fills between: the rim's inner edge and the
    // hub's outer edge. A hole tangent to one, shrunk by half a wall, stays
    // half a wall clear of it, as every family's cells do.
    let b = f64::from(spec.diameter / 2 - spec.rim);
    let turn = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0
        - core::f64::consts::FRAC_PI_2;
    let disc = spec.centre_hole <= 0;
    let (n, a) = if disc {
        let n = spec.circles.clamp(3, 12);
        let s = libm::sin(core::f64::consts::PI / f64::from(n));
        (n, b * (1.0 - s) / (1.0 + s))
    } else {
        // The most circles the ring holds: (b − a)/(b + a) = sin(π/n), the
        // hub's edge moving out until n is whole.
        let a0 = f64::from(spec.centre_hole / 2 + spec.hub);
        let s0 = (b - a0) / (b + a0);
        let n = libm::ceil(core::f64::consts::PI / libm::asin(s0.clamp(1e-6, 1.0)));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a ring's circle count, 3 and up"
        )]
        let n = (n as u32).max(3);
        let s = libm::sin(core::f64::consts::PI / f64::from(n));
        (n, b * (1.0 - s) / (1.0 + s))
    };
    let rho = (b - a) / 2.0;
    let m = (a + b) / 2.0;
    let outer = Disk::enclosing(b);
    let inner = Disk::new(0.0, 0.0, a);
    let ring: Vec<Disk> = (0..n)
        .map(|j| {
            let t = turn + core::f64::consts::TAU * f64::from(j) / f64::from(n);
            Disk::new(m * libm::cos(t), m * libm::sin(t), rho)
        })
        .collect();
    // A circle too small for a hole stays solid; the first ring's still
    // bound the triangles beside them.
    let min_r = f64::from(spec.min_hole) / 2.0 + half;
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    let keep = |d: Disk, out: &mut Vec<(f64, f64, f64)>| {
        if d.radius() >= min_r {
            let (x, y) = d.centre();
            out.push((x, y, d.radius()));
        }
    };
    if disc {
        keep(inner, &mut out);
    }
    for &c in &ring {
        keep(c, &mut out);
    }
    // Each curved triangle: three tangent circles, the fourth (on the
    // other side) once known, and its generation.
    let mut gaps: Vec<([Disk; 3], Option<Disk>, u32)> = Vec::new();
    for j in 0..ring.len() {
        let (p, q) = (ring[j], ring[(j + 1) % ring.len()]);
        gaps.push(([p, q, outer], None, 1));
        gaps.push(([p, q, inner], None, 1));
    }
    let mut next = Vec::new();
    while !gaps.is_empty() {
        for ([p, q, s], opposite, generation) in gaps.drain(..) {
            if generation > spec.depth {
                continue;
            }
            let x = match opposite {
                Some(o) => o.reflect(p, q, s),
                None => inscribed(p, q, s),
            };
            if x.k <= 0.0 || x.radius() < min_r {
                continue;
            }
            keep(x, &mut out);
            next.push(([p, q, x], Some(s), generation + 1));
            next.push(([q, s, x], Some(p), generation + 1));
            next.push(([s, p, x], Some(q), generation + 1));
        }
        core::mem::swap(&mut gaps, &mut next);
    }
    out
}

/// The holes: each circle less half a wall (and 2 µm, so float rounding
/// never leaves a tangent pair a hair under a wall apart), the centre hole
/// and the hang hole.
pub fn packing(spec: &PackingSpec) -> Vec<Contour> {
    let half = f64::from(spec.wall) / 2.0 + 2.0;
    let mut out: Vec<Contour> = circles(spec)
        .into_iter()
        .filter_map(|(x, y, r)| {
            let d = round(2.0 * (r - half));
            (d >= spec.min_hole).then(|| circle(round(x), round(y), d, false))
        })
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

    /// Every pair of circles is tangent or apart (never overlapping by
    /// more than a µm), and every circle is inside the ring.
    fn check_packing(spec: &PackingSpec) -> Vec<(f64, f64, f64)> {
        let c = circles(spec);
        let b = f64::from(spec.diameter / 2 - spec.rim);
        for (i, &(x, y, r)) in c.iter().enumerate() {
            assert!(
                libm::hypot(x, y) + r <= b + 1.0,
                "circle {i} leaves the ring"
            );
            for &(u, v, s) in &c[i + 1..] {
                let gap = libm::hypot(x - u, y - v) - r - s;
                assert!(gap > -1.0, "circles overlap by {:.1} µm", -gap);
            }
        }
        c
    }

    #[test]
    fn the_gasket_is_descartes_classic() {
        let spec = PackingSpec::gasket_160();
        let c = check_packing(&spec);
        // Inside the rim, b = 68 mm: three circles of radius b·(2√3 − 3),
        // and the centre one as Descartes has it, k = 6/r + 1/b.
        let b = 68_000.0;
        let r3 = b * (2.0 * libm::sqrt(3.0) - 3.0);
        assert!(
            (c[1].2 - r3).abs() < 1.0 && (c[3].2 - r3).abs() < 1.0,
            "{:?}",
            &c[..4]
        );
        let centre = 1.0 / (6.0 / r3 + 1.0 / b);
        assert!(
            (c[0].2 - centre).abs() < 1.0 && c[0].0.abs() < 1.0,
            "{:?}",
            c[0]
        );
        // Each triangle between the rim and two big circles holds one of
        // curvature 2(k₁ + k₂ − 1/b) − 1/rc.
        let k = 2.0 * (2.0 / r3 - 1.0 / b) - 1.0 / r3;
        assert!(c.iter().any(|p| (p.2 - 1.0 / k).abs() < 1.0));
        assert!(c.len() > 20, "{} circles", c.len());
    }

    #[test]
    fn every_tangent_pair_leaves_a_wall_and_the_sheet_cuts_clean() {
        for spec in [
            PackingSpec::gasket_160(),
            PackingSpec {
                circles: 5,
                turn_mdeg: 17_000,
                ..PackingSpec::gasket_160()
            },
            PackingSpec {
                diameter: 260_000,
                rim: 18_000,
                centre_hole: 120_000,
                depth: 4,
                ..PackingSpec::gasket_160()
            },
            PackingSpec {
                diameter: 100_000,
                rim: 8_000,
                circles: 4,
                // As the family caps it: the rim less 5 mm.
                hang_hole: 3_000,
                ..PackingSpec::gasket_160()
            },
        ] {
            check_packing(&spec);
            let holes = packing(&spec);
            let outline = circle(0, 0, spec.diameter, true);
            let m = cut_holes(&[outline], &holes, 10, 2_500).unwrap().material;
            assert!(connectivity(&m).is_empty(), "{spec:?} falls apart");
            assert!(
                min_width(&m, 2_400, 10).unwrap().is_empty(),
                "{spec:?} thin walls"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "{spec:?} narrow gaps"
            );
        }
    }

    #[test]
    fn a_window_ring_holds_a_whole_chain() {
        let spec = PackingSpec {
            diameter: 260_000,
            rim: 18_000,
            centre_hole: 120_000,
            depth: 0,
            ..PackingSpec::gasket_160()
        };
        let c = check_packing(&spec);
        // depth 0: just the chain, its circles equal, each tangent to both
        // neighbours.
        let n = c.len();
        assert!(n >= 6, "{n}");
        for (i, p) in c.iter().enumerate() {
            let q = c[(i + 1) % n];
            assert!((p.2 - q.2).abs() < 0.5);
            let gap = libm::hypot(p.0 - q.0, p.1 - q.1) - p.2 - q.2;
            assert!(
                gap.abs() < 1.0,
                "neighbours {i}, {}: {gap:.2} µm",
                (i + 1) % n
            );
        }
        // The hub keeps at least its width round the window.
        let a = c
            .iter()
            .map(|p| libm::hypot(p.0, p.1) - p.2)
            .fold(f64::MAX, f64::min);
        assert!(a >= 66_000.0 - 1.0, "{a}");
    }

    #[test]
    fn depth_and_min_hole_stop_the_filling() {
        let full = circles(&PackingSpec::gasket_160());
        let shallow = circles(&PackingSpec {
            depth: 2,
            ..PackingSpec::gasket_160()
        });
        // 4 first circles, then 6, 18 and 54 per generation at most.
        assert!(shallow.len() <= 4 + 6 + 18 && shallow.len() < full.len());
        let coarse = circles(&PackingSpec {
            min_hole: 8_000,
            ..PackingSpec::gasket_160()
        });
        assert!(coarse.len() < full.len());
        assert!(coarse.iter().all(|c| c.2 >= 4_000.0 + 1_250.0));
    }
}
