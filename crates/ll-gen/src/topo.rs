//! **Topographic relief** (PLAN M8's topo with glued relief): a terrain
//! cut in contour layers and glued face to face, each layer the land
//! above its level, so the stack stands up as a relief model.
//!
//! - **Terrain:** a seeded island: fractal value noise (five octaves)
//!   over a dome that falls away toward the rim, so the land rises from a
//!   sea at the edge to peaks inland. The same seed raises the same land.
//! - **Levels:** layer k (1 the first above the backer) is the land above
//!   the k-th of `levels` heights spread evenly between the window's
//!   lowest and highest ground.
//! - **Islands:** a layer may be several pieces (a peak, a ridge cut off
//!   by a saddle); each rests on the layer below. To make sure, every
//!   layer's land is kept a step (0.8 mm) inside the layer below's,
//!   which also leaves a visible terrace and a glue margin at every edge.
//! - **Cut clean:** channels narrower than the gap rule are closed, parts
//!   thinner than the wood's width rule opened away, and specks smaller
//!   than a few walls dropped, layer by layer from the back, so a layer is
//!   cleaned before the next is fitted inside it.
//! - **Guides:** each layer is scored with the outline of the land on the
//!   layer above, so the islands go back where they belong when glued.
//!
//! Lengths are µm; the piece is centred on (0, 0), y down.

use crate::family::Grain;
use crate::field::Grid;
use ll_core::geom::Contour;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// A topographic layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// This layer's level, 1 the lowest above the backer.
    pub level: u32,
    /// Levels in the stack.
    pub levels: u32,
    /// The terrain: the same seed raises the same land.
    pub seed: u64,
    /// Wall, µm.
    pub wall: i32,
}

/// How far each layer's land stays inside the layer below's, µm.
pub const STEP_IN: i32 = 800;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a uniform")]
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u
    }
}

/// Value noise lattice: `N` × `N` random heights, wrapped.
const N: usize = 64;

/// The terrain's height at (u, v) (the window's radius = 1), about 0–1.
struct Terrain {
    lattice: Vec<f64>,
    shift: (f64, f64),
}

impl Terrain {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed ^ 0x70B0_5EED_0000_0001);
        let lattice = (0..N * N).map(|_| rng.next()).collect();
        let shift = (rng.next() * 32.0, rng.next() * 32.0);
        Self { lattice, shift }
    }

    fn value(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (libm::floor(x), libm::floor(y));
        let (tx, ty) = (x - fx, y - fy);
        // Smoothstep between lattice points.
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "wrapped into the lattice"
        )]
        let at = |i: f64, j: f64| {
            let (i, j) = (
                (i.rem_euclid(N as f64)) as usize,
                (j.rem_euclid(N as f64)) as usize,
            );
            self.lattice[j * N + i]
        };
        let a = at(fx, fy) + (at(fx + 1.0, fy) - at(fx, fy)) * sx;
        let b = at(fx, fy + 1.0) + (at(fx + 1.0, fy + 1.0) - at(fx, fy + 1.0)) * sx;
        a + (b - a) * sy
    }

    fn height(&self, u: f64, v: f64) -> f64 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 2.0, 0.0);
        for _ in 0..5 {
            sum += amp * self.value(u * freq + self.shift.0, v * freq + self.shift.1);
            norm += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        let d2 = u * u + v * v;
        // A dome falling to the rim: sea at the edge, land inland.
        1.1 * sum / norm + 0.45 * (1.0 - d2)
    }
}

/// The coastlines of a layer's land (joined to the frame ring outside
/// the window of radius `r`) as contours: every ring but the frame's own,
/// which lies outside the window.
fn outlines(shapes: &[Shape], r: f64) -> Vec<Contour> {
    shapes
        .iter()
        .flatten()
        .filter(|ring| {
            ring.iter()
                .all(|p| libm::hypot(f64::from(p.x), f64::from(p.y)) <= r + 1_000.0)
        })
        .filter_map(|ring| Contour::polygon(ring))
        .collect()
}

/// Every layer's land up to `top` (index 0 the window, k the land above
/// level k), each cleaned and a step inside the one below.
fn lands(
    spec: &Spec,
    top: u32,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Vec<Shape>>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let t = Terrain::new(spec.seed);
    let step = (r / 120.0).max(400.0);
    let grid = Grid::sample((-r, -r), (r, r), step, |x, y| -t.height(x / r, y / r));
    // The window's lowest and highest ground, from the samples.
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    let n = 48;
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (
                2.0 * f64::from(i) / f64::from(n) - 1.0,
                2.0 * f64::from(j) / f64::from(n) - 1.0,
            );
            if u * u + v * v <= 1.0 {
                let h = t.height(u, v);
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
    }
    let levels = spec.levels.max(1);
    let window = vec![crate::tidy::circle(r)];
    // A ring of frame round the window, as the shared clean-up adds: land
    // reaching the edge joins the rim (which every layer keeps) rather
    // than leaving a sliver of sea along it.
    let outer = vec![crate::tidy::circle(
        r + 4.0 * f64::from(spec.wall + min_gap),
    )];
    let frame = boolean(&outer, &window, Bool::Difference)?;
    let half_gap = min_gap / 2 + 2 * tol;
    // Specks under four walls square aren't worth a piece.
    let least = 4 * i64::from(spec.wall) * i64::from(spec.wall);
    let mut out = vec![outer];
    for k in 1..=top.min(levels) {
        let h = lo + (hi - lo) * f64::from(k) / f64::from(levels + 1);
        let raw = crate::field::region(&grid.loops(-h, None), f64::from(tol))?;
        let below = out.last().cloned().unwrap_or_default();
        let inside = offset(&below, -STEP_IN, tol)?;
        let mut land = boolean(
            &boolean(
                &boolean(&raw, &window, Bool::Intersect)?,
                &inside,
                Bool::Intersect,
            )?,
            &frame,
            Bool::Union,
        )?;
        // Close narrow channels, open thin necks (the opening last), then
        // fit inside the layer below again.
        land = offset(&offset(&land, half_gap, tol)?, -half_gap, tol)?;
        land = crate::landscape::open_land(&land, spec.wall, grain, tol)?;
        land = boolean(
            &boolean(&land, &inside, Bool::Intersect)?,
            &frame,
            Bool::Union,
        )?;
        land = crate::landscape::open_land(&land, spec.wall, grain, tol)?;
        // Fill the notches the opening leaves (as the drawn styles do).
        land = crate::tidy::settle(&land, spec.wall, min_gap, grain, tol)?;
        land.retain(|p| total_area2(std::slice::from_ref(p)) / 2 >= least);
        out.push(land);
    }
    Ok(out)
}

/// The layer's holes (the window less its land) and its guides (the
/// outline of the land on the layer above).
///
/// # Errors
/// A geometry failure.
pub fn layer(
    spec: &Spec,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<(Vec<Shape>, Vec<Contour>), OpError> {
    let k = spec.level.clamp(1, spec.levels.max(1));
    let lands = lands(spec, k + 1, min_gap, grain, tol)?;
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let window = vec![crate::tidy::circle(r)];
    let idx = usize::try_from(k).unwrap_or(1);
    let own = lands.get(idx).cloned().unwrap_or_default();
    let holes = boolean(&window, &own, Bool::Difference)?;
    let guides = lands
        .get(idx + 1)
        .map(|l| outlines(l, r))
        .unwrap_or_default();
    Ok((holes, guides))
}

/// The outline of the land at `spec.level`: the backer's guides.
///
/// # Errors
/// A geometry failure.
pub fn guides(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Contour>, OpError> {
    let k = spec.level.clamp(1, spec.levels.max(1));
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let lands = lands(spec, k, min_gap, grain, tol)?;
    Ok(lands
        .get(usize::try_from(k).unwrap_or(1))
        .map(|l| outlines(l, r))
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(level: u32) -> Spec {
        Spec {
            diameter: 200_000,
            rim: 18_000,
            level,
            levels: 6,
            seed: 11,
            wall: 2_500,
        }
    }

    #[test]
    fn each_layer_rests_on_the_one_below() {
        let l = lands(&spec(6), 6, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(l.len(), 7);
        let area = |s: &[Shape]| total_area2(s);
        for k in 1..l.len() {
            // Shrinking upward, and every piece inside the layer below
            // with the step to spare.
            assert!(area(&l[k]) <= area(&l[k - 1]), "level {k}");
            // (Away from the rim: there the land joins the frame, which
            // rests on the rim below.)
            let room = offset(&l[k - 1], -STEP_IN + 20, 10).unwrap_or_else(|e| unreachable!("{e}"));
            let inner = vec![crate::tidy::circle(70_000.0)];
            let mine =
                boolean(&l[k], &inner, Bool::Intersect).unwrap_or_else(|e| unreachable!("{e}"));
            let out =
                boolean(&mine, &room, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}"));
            assert!(area(&out) < area(&mine) / 1_000 + 1, "level {k} overhangs");
        }
        assert!(!l[1].is_empty() && area(&l[1]) > 0, "there is land");
        // The same seed, the same layer; the guides are the next layer's
        // outline.
        let (h, g) =
            layer(&spec(2), 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(
            (h.clone(), g.clone()),
            layer(&spec(2), 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"))
        );
        assert!(!g.is_empty());
    }
}
