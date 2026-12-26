//! `julia`: escape-time fractals (PLAN §4, M3b): Julia sets drawn by their
//! continuous potential G = log|zₙ|/2ⁿ of zₖ₊₁ = zₖ² + c (see
//! [`crate::field`]), for connected c only.
//!
//! - **Windows (the iso-field stack):** a layer's window is the region
//!   {G ≤ t}. Round a connected set, G's level curves are smooth nested
//!   Jordan curves (G has no critical points outside the set), so a window
//!   is one simply connected hole and the sheet round it one piece. Stacked
//!   with t growing toward the front, the windows make a tunnel down onto
//!   the set, each step between layers one band of the classic escape-time
//!   colouring.
//! - **Levels:** the front window reaches 1/0.62 of the set's reach and
//!   just fills the pattern circle (which fixes the scale); the deepest
//!   keeps a mean clearance `depth` from the set (the near-set cap: closer
//!   in, the level curves' detail gets finer than a wall); between, the
//!   levels are spaced evenly in a mix of the bands' mean width and log G:
//!   each halving of G brings one more generation of the set's detail, and
//!   the widths see to it that each layer of a deep stack shows. A band's
//!   mean width comes from the coarea formula: the mean of 1/|∇G| over the
//!   level curve.
//! - **Cleaning:** a window is opened by g/2 (no part of the hole narrower
//!   than g), closed by w/2 (the material fingers reaching in between the
//!   set's lobes end in round tips a wall across) and opened again; an
//!   island the closing would cut free goes with the hole.
//! - **The set:** the filled Julia set's interior components (its Fatou
//!   components: the rabbit's ears, the basilica's bulbs) opened as
//!   arrangement faces, inset by half a wall, so a wall stands at each
//!   pinch point where two touch; components too small stay solid.
//! - **Web:** equipotential rings crossed by external rays (spokes at equal
//!   Böttcher angles: the gradient lines of G, square to every ring) as an
//!   arrangement, every cell opened; inside the innermost ring the centre
//!   stays solid, the set's components cut from it.
//! - **Rays:** by Newton's method in Böttcher coordinates (Kawahira's
//!   algorithm): the point at potential s and angle θ solves
//!   fⁿ(z) = W − c/(2W) with W = exp(2ⁿs + 2πi·2ⁿθ) and 2ⁿs ≥ 8, each from
//!   the last as s steps down by 2^(1/16).
//!
//! Lengths are µm; the piece is centred on (0, 0), y down; the plane's
//! imaginary axis points up the piece.

use crate::field::{Grid, region};
use crate::lace::{circle, round};
use crate::recent::Recent;
use crate::tidy::past;
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::{Face, faces};
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use std::sync::Arc;

/// Iterations before a point counts as in the set.
const ITER: u32 = 256;
/// The escape radius, squared (large, so the potential is smooth).
const BAIL2: f64 = 1.0e10;
/// The set's reach over the front window's.
const FRONT: f64 = 0.62;
/// The level taken for the filled set itself.
const SET_LEVEL: f64 = 1.0e-12;

/// Named parameters, c in millionths: centres of hyperbolic components
/// (and three boundary points) of the Mandelbrot set, so connected.
pub const PRESETS: [(&str, i32, i32); 9] = [
    ("rabbit", -122_561, 744_862),
    ("basilica", -1_000_000, 0),
    ("airplane", -1_754_878, 0),
    ("kokopelli", -156_520, 1_032_247),
    ("double-basilica", -1_310_703, 0),
    ("siegel", -390_541, -586_788),
    ("san-marco", -750_000, 0),
    ("cauliflower", 250_000, 0),
    ("dendrite", 0, 1_000_000),
];

/// The presets' names.
pub const NAMES: [&str; 9] = {
    let mut n = [""; 9];
    let mut i = 0;
    while i < n.len() {
        n[i] = PRESETS[i].0;
        i += 1;
    }
    n
};

/// A preset's c, millionths.
pub fn preset(name: &str) -> Option<(i32, i32)> {
    PRESETS
        .iter()
        .find(|p| p.0 == name.trim())
        .map(|p| (p.1, p.2))
}

/// c from a preset's name or "x,y" (−0.12,0.74); none if neither parses.
pub fn parse_c(text: &str) -> Option<(f64, f64)> {
    if let Some(m) = preset(text) {
        return Some(c_of(m));
    }
    let (x, y) = text.split_once(',')?;
    let c = (x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?);
    (c.0.is_finite() && c.1.is_finite() && c.0.abs() <= 2.0 && c.1.abs() <= 2.0).then_some(c)
}

/// c from millionths.
pub fn c_of(millionths: (i32, i32)) -> (f64, f64) {
    (
        f64::from(millionths.0) / 1.0e6,
        f64::from(millionths.1) / 1.0e6,
    )
}

/// Whether c's Julia set is connected (its critical orbit stays bounded
/// for 100 000 steps).
pub fn connected(c: (f64, f64)) -> bool {
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    for _ in 0..100_000 {
        if x * x + y * y > 4.0 {
            return false;
        }
        (x, y) = (x * x - y * y + c.0, 2.0 * x * y + c.1);
    }
    true
}

/// The potential G at z and the size of its gradient (0, 0 in the set).
pub fn potential(z: (f64, f64), c: (f64, f64)) -> (f64, f64) {
    slope_from(z, c, 0.0)
}

/// [`potential`] where G is at least `least`; where it's less, (0, 0) as
/// soon as that's certain (see [`potential_from`]).
fn slope_from(z: (f64, f64), c: (f64, f64), least: f64) -> (f64, f64) {
    let (mut x, mut y) = z;
    let (mut dx, mut dy) = (1.0_f64, 0.0_f64);
    let mut scale = 1.0_f64;
    for _ in 0..ITER {
        let r2 = x * x + y * y;
        if r2 > BAIL2 {
            let g = 0.5 * libm::log(r2) / scale;
            let grad = libm::hypot(dx, dy) / libm::sqrt(r2) / scale;
            return if g < least { (0.0, 0.0) } else { (g, grad) };
        }
        if r2 <= 4.0 && scale * least > 0.92 {
            return (0.0, 0.0);
        }
        // z′ ← 2 z z′, then z ← z² + c.
        (dx, dy) = (2.0 * (x * dx - y * dy), 2.0 * (x * dy + y * dx));
        (x, y) = (x * x - y * y + c.0, 2.0 * x * y + c.1);
        scale *= 2.0;
    }
    (0.0, 0.0)
}

/// The potential G at z where it's at least `least`; where it's less, 0, as
/// soon as that's certain. (An orbit still within 2 of the middle after n
/// steps has G < 0.92/2ⁿ, |c| being at most 2, so a point in the set or close
/// to it takes a dozen steps rather than [`ITER`].)
fn potential_from(z: (f64, f64), c: (f64, f64), least: f64) -> f64 {
    let (mut x, mut y) = z;
    let mut scale = 1.0_f64;
    for _ in 0..ITER {
        let r2 = x * x + y * y;
        if r2 > BAIL2 {
            let g = 0.5 * libm::log(r2) / scale;
            return if g < least { 0.0 } else { g };
        }
        if r2 <= 4.0 && scale * least > 0.92 {
            return 0.0;
        }
        (x, y) = (x * x - y * y + c.0, 2.0 * x * y + c.1);
        scale *= 2.0;
    }
    0.0
}

/// Where the plane sits on the piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The parameter.
    pub c: (f64, f64),
    /// µm per unit of the plane.
    pub unit: f64,
    cos: f64,
    sin: f64,
}

impl View {
    /// The plane at `unit` µm per unit, turned `turn_mdeg` millidegrees
    /// (clockwise as seen, as every family's turn).
    pub fn new(c: (f64, f64), unit: f64, turn_mdeg: i32) -> Self {
        let t = f64::from(turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
        Self {
            c,
            unit,
            cos: libm::cos(t),
            sin: libm::sin(t),
        }
    }

    /// The plane's point under piece point `p`.
    pub fn to_plane(&self, p: (f64, f64)) -> (f64, f64) {
        // Undo the turn, then flip y (the imaginary axis points up).
        let (u, v) = (
            self.cos * p.0 + self.sin * p.1,
            -self.sin * p.0 + self.cos * p.1,
        );
        (u / self.unit, -v / self.unit)
    }

    /// The piece's point over plane point `z`.
    pub fn to_piece(&self, z: (f64, f64)) -> (f64, f64) {
        let (u, v) = (z.0 * self.unit, -z.1 * self.unit);
        (self.cos * u - self.sin * v, self.sin * u + self.cos * v)
    }

    /// G under piece point `p`.
    pub fn g(&self, p: (f64, f64)) -> f64 {
        potential(self.to_plane(p), self.c).0
    }
}

/// A planned stack: the scale and the windows' levels.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// µm per unit of the plane.
    pub unit: f64,
    /// G at each window's edge, the front (largest) first.
    pub levels: Vec<f64>,
}

/// What a plan needs to know of a set, whatever the piece: none if the set
/// isn't connected.
#[derive(Debug)]
struct Around {
    /// The front window's level, and how far from the middle it reaches.
    front: (f64, f64),
    /// Levels from the set outwards, log-spaced, and the mean distance from
    /// the set out to each, in units of the plane.
    edges: Vec<f64>,
    out: Vec<f64>,
}

/// The sets looked at last. (Looking takes 20 ms, and a drag of the size or
/// a page of variations keeps to a few sets.)
static AROUND: Recent<[u64; 2], Option<Arc<Around>>> = Recent::new(16);

/// Looks at the plane around c's set.
fn around(c: (f64, f64)) -> Option<Around> {
    const HALF: f64 = 3.6;
    const N: u32 = 480;
    /// The least level that's told from the set.
    const LEAST: f64 = 1.0e-10;
    if !connected(c) {
        return None;
    }
    let h = 2.0 * HALF / f64::from(N);
    // (G, |∇G|, |z|) at every node but the middle one, which is in the set:
    // at one half of them, since it's the same at −z.
    let half = (0..=N / 2).flat_map(|j| {
        let row = if j < N / 2 { N + 1 } else { N / 2 };
        (0..row).map(move |i| (i, j))
    });
    let nodes: Vec<(f64, f64, f64)> = half
        .map(|(i, j)| {
            let z = (-HALF + f64::from(i) * h, -HALF + f64::from(j) * h);
            let (g, d) = slope_from(z, c, LEAST);
            (g, d, (z.0 * z.0 + z.1 * z.1).sqrt())
        })
        .collect();
    // The set's reach (its close neighbourhood's, for a set without
    // interior), then the front level: where the windows first reach
    // reach / FRONT.
    let close = nodes.iter().filter(|n| n.0 <= 0.002);
    let reach = close.map(|n| n.2).fold(0.0, f64::max);
    if reach <= 0.0 {
        return None;
    }
    let past = nodes.iter().filter(|n| n.2 >= reach / FRONT);
    let front = past.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let front = (front.0, front.2);
    // The mean distance from the set out to each level, D(t) = ∫ ⟨1/|∇G|⟩
    // dt, over log-spaced bins: in a bin, ⟨1/|∇G|⟩ = ΔA / ΔF, the area
    // over the gradient's integral (the coarea formula).
    let (lo, hi) = (LEAST, front.0 * 1.5);
    let steps = 600;
    let edges: Vec<f64> = (0..=steps)
        .map(|k| lo * libm::pow(hi / lo, f64::from(k) / f64::from(steps)))
        .collect();
    let mut bins = vec![(0.0_f64, 0.0_f64); edges.len()];
    for n in nodes.iter().filter(|n| lo < n.0 && n.0 <= hi) {
        if let Some((da, df)) = bins.get_mut(edges.partition_point(|&e| e < n.0)) {
            *da += 1.0;
            *df += n.1;
        }
    }
    let mut d = vec![0.0_f64; edges.len()];
    for k in 1..edges.len() {
        let (da, df) = bins[k];
        d[k] = d[k - 1]
            + if df > 0.0 {
                (edges[k] - edges[k - 1]) * da / df
            } else {
                0.0
            };
    }
    Some(Around {
        front,
        edges,
        out: d,
    })
}

/// Plans `windows` windows for c: the front one fits radius `r_win` µm, the
/// deepest keeps a mean clearance `depth` µm from the set (see the module
/// notes); a single window is the deepest. `even` is the share of the levels'
/// spacing that follows the bands' mean width, the rest following log G.
/// None if c's set isn't connected or the piece is too small for that
/// clearance.
pub fn plan(c: (f64, f64), windows: usize, r_win: f64, depth: f64, even: f64) -> Option<Plan> {
    if windows == 0 || r_win <= 0.0 {
        return None;
    }
    let key = [c.0, c.1].map(f64::to_bits);
    let around = AROUND.get(key, || around(c).map(Arc::new))?;
    let Around {
        front: (t_front, r_front),
        edges,
        out: d,
    } = &*around;
    let (t_front, r_front) = (*t_front, *r_front);
    let unit = 0.98 * r_win / r_front;
    let d_at = |t: f64| -> f64 {
        let k = edges.partition_point(|&e| e < t).clamp(1, edges.len() - 1);
        let s = ((t - edges[k - 1]) / (edges[k] - edges[k - 1])).clamp(0.0, 1.0);
        d[k - 1] + s * (d[k] - d[k - 1])
    };
    let t_back = edges
        .iter()
        .zip(d)
        .find(|(_, v)| **v * unit >= depth)
        .map(|(e, _)| *e)?;
    if t_back >= t_front {
        return None;
    }
    if windows == 1 {
        // One window: the set's own outline, at the deepest level.
        return Some(Plan {
            unit,
            levels: vec![t_back],
        });
    }
    let (db, df) = (d_at(t_back), d_at(t_front));
    let span = libm::log(t_front / t_back);
    let w =
        |t: f64| even * (d_at(t) - db) / (df - db) + (1.0 - even) * libm::log(t / t_back) / span;
    #[expect(clippy::cast_precision_loss, reason = "a few windows")]
    let last = (windows - 1) as f64;
    let levels = (0..windows)
        .map(|k| {
            #[expect(clippy::cast_precision_loss, reason = "a few windows")]
            let target = 1.0 - k as f64 / last;
            // w rises with t: bisection on log t.
            let (mut a, mut b) = (libm::log(t_back), libm::log(t_front));
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if w(libm::exp(m)) < target {
                    a = m;
                } else {
                    b = m;
                }
            }
            libm::exp(0.5 * (a + b))
        })
        .collect();
    Some(Plan { unit, levels })
}

/// The sampling step for these walls and gaps, µm.
fn grid_step(wall: i32, gap: i32) -> f64 {
    (f64::from(wall.min(gap)) / 10.0).clamp(150.0, 400.0)
}

/// G sampled finely over the box round {G ≤ t} inside radius `r` (found by
/// a coarse pass), to contour at levels from `least` to `t`; none if nothing
/// there is that low.
fn sample(
    view: &View,
    (least, t): (f64, f64),
    r: f64,
    step: f64,
) -> Option<(Grid, impl Fn(f64, f64) -> f64 + Copy + '_)> {
    // Its own value for a good way below the lowest level, so that the place
    // where it passes that is found in a few looks.
    let known = 0.1 * least;
    let f = move |x: f64, y: f64| {
        if x * x + y * y > r * r {
            f64::MAX
        } else {
            potential_from(view.to_plane((x, y)), view.c, known)
        }
    };
    let coarse = 8.0 * step;
    let edge = r + coarse;
    let rough = Grid::sample((-edge, -edge), (edge, edge), coarse, f);
    let ((x0, y0), (x1, y1)) = rough.bounds_below(t)?;
    let pad = 2.0 * coarse;
    let lim = r + step;
    let grid = Grid::sample(
        ((x0 - pad).max(-lim), (y0 - pad).max(-lim)),
        ((x1 + pad).min(lim), (y1 + pad).min(lim)),
        step,
        f,
    );
    Some((grid, f))
}

/// The disc of radius `r` as a shape.
fn disc(r: f64, tol: i32) -> Shape {
    vec![flatten(&circle(0, 0, 2 * round(r), false), tol)]
}

/// Shapes less pieces under (4·tol)² (below the offsets' precision).
fn no_specks(shapes: Vec<Shape>, tol: i32) -> Vec<Shape> {
    let speck = 16 * i64::from(tol) * i64::from(tol);
    shapes
        .into_iter()
        .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= speck)
        .collect()
}

/// A window cleaned to the rules: opened by g/2 (and a little more:
/// [`past`]), closed by w/2, opened again; islands go with the hole.
fn clean(w: &[Shape], wall: i32, gap: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let (rg, rw) = (gap / 2 + past(tol), wall / 2);
    let open = |s: &[Shape], r: i32| -> Result<Vec<Shape>, OpError> {
        offset(&no_specks(offset(s, -r, tol)?, tol), r, tol)
    };
    let close = |s: &[Shape], r: i32| -> Result<Vec<Shape>, OpError> {
        Ok(no_specks(offset(&offset(s, r, tol)?, -r, tol)?, tol))
    };
    let w = open(&close(&open(w, rg)?, rw)?, rg)?;
    Ok(w.into_iter()
        .map(|mut s| {
            s.truncate(1);
            s
        })
        .collect())
}

/// The window {G ≤ `level`} inside radius `r_win`, cleaned to these walls
/// and gaps.
pub fn window(
    view: &View,
    level: f64,
    r_win: f64,
    wall: i32,
    gap: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let step = grid_step(wall, gap);
    let Some((grid, f)) = sample(view, (level, level), r_win, step) else {
        return Ok(Vec::new());
    };
    let w = region(&grid.loops(level, Some(&f)), f64::from(tol))?;
    let w = boolean(&w, &[disc(r_win, tol)], Bool::Intersect)?;
    // A piece the opening split off too small to cut stays solid.
    Ok(clean(&w, wall, gap, tol)?
        .into_iter()
        .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN)
        .collect())
}

/// The filled set's interior components inside radius `r_win`, opened as
/// faces with this wall and corner radius (those too small stay solid).
pub fn set_holes(
    view: &View,
    r_win: f64,
    wall: i32,
    corner: i32,
    gap: i32,
    tol: i32,
) -> Result<Opened, OpError> {
    let step = grid_step(wall, gap);
    let Some((grid, f)) = sample(view, (SET_LEVEL, SET_LEVEL), r_win, step) else {
        return Ok(Opened::default());
    };
    let k = region(&grid.loops(SET_LEVEL, Some(&f)), f64::from(tol))?;
    let k = boolean(&k, &[disc(r_win, tol)], Bool::Intersect)?;
    let faces: Vec<Face> = k
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| Face {
            outer: s[0].clone(),
            holes: s[1..].to_vec(),
        })
        .collect();
    open_faces(&faces, wall, corner, gap, HOLE_MIN, tol)
}

type Cx = (f64, f64);

fn mul(a: Cx, b: Cx) -> Cx {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn div(a: Cx, b: Cx) -> Cx {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

/// The external ray of angle `theta` (turns) from potential `s_hi` down to
/// `s_lo`, as plane points (see the module notes); it stops early if
/// Newton's method loses it.
pub fn ray(c: Cx, theta: f64, s_hi: f64, s_lo: f64) -> Vec<Cx> {
    let ratio = libm::exp2(-1.0 / 16.0);
    // φ⁻¹(W) ≈ W − c/(2W), for W = exp(m + 2πi·a).
    let inverse = |m: f64, a: f64| -> Cx {
        let r = libm::exp(m);
        let ang = core::f64::consts::TAU * a;
        let w = (r * libm::cos(ang), r * libm::sin(ang));
        let k = div(c, (2.0 * w.0, 2.0 * w.1));
        (w.0 - k.0, w.1 - k.1)
    };
    // The ray point at potential s, by Newton from `z`.
    let solve = |s: f64, mut z: Cx| -> Option<Cx> {
        let (mut n, mut m, mut a) = (0u32, s, theta.rem_euclid(1.0));
        while m < 8.0 && n < 60 {
            m *= 2.0;
            a *= 2.0;
            if a >= 1.0 {
                a -= 1.0;
            }
            n += 1;
        }
        let target = inverse(m, a);
        for _ in 0..40 {
            let (mut w, mut d) = (z, (1.0, 0.0));
            for _ in 0..n {
                d = mul((2.0 * w.0, 2.0 * w.1), d);
                w = mul(w, w);
                w = (w.0 + c.0, w.1 + c.1);
            }
            let step = div((w.0 - target.0, w.1 - target.1), d);
            if !(step.0.is_finite() && step.1.is_finite()) {
                return None;
            }
            z = (z.0 - step.0, z.1 - step.1);
            if libm::hypot(step.0, step.1) <= 1e-12 * libm::hypot(z.0, z.1).max(1e-3) {
                return Some(z);
            }
        }
        None
    };
    let Some(mut z) = solve(s_hi, inverse(s_hi, theta.rem_euclid(1.0))) else {
        return Vec::new();
    };
    let mut out = vec![z];
    let mut s = s_hi;
    while s > s_lo {
        // A step down, smaller if Newton loses the ray or jumps from it:
        // the next point should lie about Δs / |∇G| away.
        let (_, grad) = potential(z, c);
        let mut k = ratio;
        let mut next = None;
        for _ in 0..8 {
            let s1 = (s * k).max(s_lo);
            let expect = (s - s1) / grad.max(1e-300);
            if let Some(z1) = solve(s1, z)
                && libm::hypot(z1.0 - z.0, z1.1 - z.1) <= 3.0 * expect + 1e-9
            {
                next = Some((s1, z1));
                break;
            }
            k = libm::sqrt(k);
        }
        let Some((s1, z1)) = next else { break };
        (s, z) = (s1, z1);
        out.push(z);
    }
    out
}

/// Plane points to piece points, rounded.
fn on_piece(view: &View, pts: &[Cx]) -> Vec<Point> {
    let mut out: Vec<Point> = pts
        .iter()
        .map(|&z| {
            let p = view.to_piece(z);
            Point::new(round(p.0), round(p.1))
        })
        .collect();
    out.dedup();
    out
}

/// What a web holds: rings at `levels` (outer first), `spokes` rays at
/// equal angles turned `spoke_turn` of a turn, out to the rim circle of
/// radius `r_win`.
#[derive(Clone, Debug, PartialEq)]
pub struct Web {
    /// The rings' levels, outer first.
    pub levels: Vec<f64>,
    /// Rays.
    pub spokes: u32,
    /// The rays' offset, turns.
    pub spoke_turn: f64,
    /// Cut the set's components from the solid centre.
    pub set: bool,
}

/// The web's holes (see the module notes).
pub fn web(
    view: &View,
    spec: &Web,
    r_win: f64,
    wall: i32,
    corner: i32,
    gap: i32,
    tol: i32,
) -> Result<Opened, OpError> {
    let Some(&inner) = spec.levels.last() else {
        return Ok(Opened::default());
    };
    let step = grid_step(wall, gap);
    let outer = spec.levels.first().copied().unwrap_or(inner);
    let mut paths = Vec::new();
    let mut id = 0u32;
    let mut push = |points: Vec<Point>, closed: bool, paths: &mut Vec<Path>| {
        if points.len() >= 2 {
            id += 1;
            paths.push(Path {
                source: id,
                points,
                closed,
            });
        }
    };
    push(disc(r_win, tol).remove(0), true, &mut paths);
    let least = spec.levels.iter().copied().fold(outer, f64::min);
    if let Some((grid, f)) = sample(view, (least, outer), r_win, step) {
        for &t in &spec.levels {
            for shape in region(&grid.loops(t, Some(&f)), f64::from(tol))? {
                for ring in shape {
                    push(ring, true, &mut paths);
                }
            }
        }
    }
    // Rays from outside the rim circle to just inside the innermost ring.
    let s_hi = libm::log(1.5 * r_win / view.unit).max(outer * 1.5);
    for j in 0..spec.spokes {
        let theta = (f64::from(j) + spec.spoke_turn) / f64::from(spec.spokes);
        let pts = ray(view.c, theta, s_hi, inner * 0.7);
        push(on_piece(view, &pts), false, &mut paths);
    }
    let cells: Vec<Face> = faces(&node(&paths))
        .into_iter()
        .filter(|f| {
            centroid(&f.outer).is_some_and(|p| libm::hypot(p.0, p.1) < r_win && view.g(p) > inner)
        })
        .collect();
    let mut opened = open_faces(&cells, wall, corner, gap, HOLE_MIN, tol)?;
    if spec.set {
        let set = set_holes(view, r_win, wall, corner, gap, tol)?;
        // Kept a wall clear of the cells (the rings' polygons are exact
        // only at their vertices).
        let clear = offset(&opened.holes, wall, tol)?;
        let kept = boolean(&set.holes, &clear, Bool::Difference)?;
        opened.holes.extend(
            no_specks(kept, tol)
                .into_iter()
                .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN),
        );
        opened.solid.extend(set.solid);
    }
    Ok(opened)
}

/// The centre of a polygon's area.
fn centroid(poly: &[Point]) -> Option<(f64, f64)> {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for (p, q) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let (px, py, qx, qy) = (
            f64::from(p.x),
            f64::from(p.y),
            f64::from(q.x),
            f64::from(q.y),
        );
        let k = px * qy - qx * py;
        (a, cx, cy) = (a + k, cx + (px + qx) * k, cy + (py + qy) * k);
    }
    (a.abs() >= 1.0).then(|| (cx / (3.0 * a), cy / (3.0 * a)))
}

/// The hang hole in the rim at the top, if any.
pub fn hang(diameter: i32, rim: i32, hang_hole: i32) -> Vec<Contour> {
    if hang_hole > 0 {
        vec![circle(0, -(diameter / 2 - rim / 2), hang_hole, false)]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    const RABBIT: (i32, i32) = (-122_561, 744_862);

    #[test]
    fn presets_are_connected_and_classics_outside_aren_t() {
        for (name, x, y) in PRESETS {
            assert!(connected(c_of((x, y))), "{name}");
        }
        // Often-pictured c whose sets are dust.
        assert!(!connected((0.285, 0.01)));
        assert!(!connected((-0.8, 0.156)));
        assert!(plan((0.285, 0.01), 5, 100_000.0, 4_000.0, 0.5).is_none());
    }

    #[test]
    fn the_potential_rises_outward_from_the_set() {
        let c = c_of(RABBIT);
        assert!(
            potential((0.0, 0.0), c).0 <= 0.0,
            "the critical point is in the set"
        );
        let g1 = potential((1.5, 0.0), c).0;
        let g2 = potential((3.0, 0.0), c).0;
        assert!(g1 > 0.0 && g2 > g1, "{g1} {g2}");
        // Far out, G ≈ log|z|.
        let far = potential((1000.0, 0.0), c).0;
        assert!((far - libm::log(1000.0)).abs() < 0.01, "{far}");
    }

    #[test]
    fn stopping_early_tells_the_same_of_every_level() {
        let mut rng = ll_model::rng::Rng::new(11);
        let (mut under, mut over) = (0, 0);
        for (name, x, y) in PRESETS {
            let c = c_of((x, y));
            for _ in 0..4_000 {
                let z = (rng.range_f64(-2.2, 2.2), rng.range_f64(-2.2, 2.2));
                let g = potential(z, c).0;
                for least in [SET_LEVEL, 1e-4, 0.03, 0.6] {
                    let quick = potential_from(z, c, least);
                    if g < least {
                        under += 1;
                        assert!(quick <= 0.0, "{name} {z:?}: {quick}, not under {least}");
                    } else {
                        over += 1;
                        assert!(
                            (quick / g - 1.0).abs() < 1e-12,
                            "{name} {z:?}: {quick}, {g}"
                        );
                    }
                }
            }
        }
        assert!(
            under > 10_000 && over > 10_000,
            "{under} under, {over} over"
        );
    }

    #[test]
    fn the_gradient_matches_the_potential() {
        let c = c_of(RABBIT);
        for z in [(1.6, 0.3), (0.5, -1.5), (-1.4, 1.0), (2.5, 2.0)] {
            let (g, grad) = potential(z, c);
            let e = 1e-7;
            let gx = (potential((z.0 + e, z.1), c).0 - potential((z.0 - e, z.1), c).0) / (2.0 * e);
            let gy = (potential((z.0, z.1 + e), c).0 - potential((z.0, z.1 - e), c).0) / (2.0 * e);
            assert!(g > 0.0);
            assert!(
                (libm::hypot(gx, gy) / grad - 1.0).abs() < 1e-4,
                "{z:?}: {grad} vs {gx}, {gy}"
            );
        }
    }

    #[test]
    fn rays_run_square_to_the_rings_at_their_own_potential() {
        // c = 0: rays are straight, z = e^(s + 2πiθ).
        let r = ray((0.0, 0.0), 0.125, 2.0, 0.05);
        assert!(r.len() > 50, "{} points", r.len());
        for z in &r {
            let s = libm::log(libm::hypot(z.0, z.1));
            let want = (
                libm::exp(s) * libm::cos(core::f64::consts::FRAC_PI_4),
                libm::exp(s) * libm::sin(core::f64::consts::FRAC_PI_4),
            );
            assert!(libm::hypot(z.0 - want.0, z.1 - want.1) < 1e-9, "{z:?}");
        }
        // The basilica's 0-ray is the real axis beyond the β fixed point.
        let beta = (1.0 + libm::sqrt(5.0)) / 2.0;
        let r = ray((-1.0, 0.0), 0.0, 2.0, 0.001);
        let last = r.last().copied().unwrap();
        assert!(r.iter().all(|z| z.1.abs() < 1e-9 && z.0 > beta - 1e-9));
        assert!(last.0 - beta < 0.05, "{last:?}");
        // The rabbit: each point at its own potential, the ray along ∇G.
        let c = c_of(RABBIT);
        let r = ray(c, 1.0 / 7.0, 1.5, 0.01);
        assert!(r.len() > 100, "{} points", r.len());
        for w in r.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ga, _) = potential(a, c);
            let (gb, _) = potential(b, c);
            assert!(gb < ga);
            // Direction of travel against the gradient (numerically).
            let e = 1e-7;
            let gx = (potential((b.0 + e, b.1), c).0 - potential((b.0 - e, b.1), c).0) / (2.0 * e);
            let gy = (potential((b.0, b.1 + e), c).0 - potential((b.0, b.1 - e), c).0) / (2.0 * e);
            let (dx, dy) = (a.0 - b.0, a.1 - b.1);
            let cos = (dx * gx + dy * gy) / (libm::hypot(dx, dy) * libm::hypot(gx, gy));
            assert!(
                cos > 0.99,
                "a ray crosses its ring at {:.1}°",
                libm::acos(cos).to_degrees()
            );
        }
    }

    #[test]
    fn levels_fill_the_piece_and_stop_short_of_the_set() {
        let p = plan(c_of(RABBIT), 7, 112_000.0, 4_000.0, 0.5).unwrap();
        assert_eq!(p.levels.len(), 7);
        assert!(p.levels.windows(2).all(|w| w[0] > w[1]), "{:?}", p.levels);
        assert!((40_000.0..55_000.0).contains(&p.unit), "{}", p.unit);
        let view = View::new(c_of(RABBIT), p.unit, 0);
        // The front window fills the circle (its farthest point within a
        // few mm of the rim); the deepest stays clear of the set.
        let front = window(&view, p.levels[0], 112_000.0, 2_500, 2_500, 10).unwrap();
        assert_eq!(front.len(), 1);
        let far = front[0][0]
            .iter()
            .map(|q| libm::hypot(f64::from(q.x), f64::from(q.y)))
            .fold(0.0, f64::max);
        assert!(far > 105_000.0 && far <= 112_000.0, "{far}");
        let back = window(&view, p.levels[6], 112_000.0, 2_500, 2_500, 10).unwrap();
        let set = window(&view, SET_LEVEL, 112_000.0, 2_500, 2_500, 10).unwrap();
        let a = |s: &[Shape]| total_area2(s) as f64 / 2.0;
        assert!(a(&back) > a(&set) * 1.1, "{} vs {}", a(&back), a(&set));
        // Nested: each window inside the one in front.
        let mut ahead = front.clone();
        for &t in &p.levels[1..] {
            let w = window(&view, t, 112_000.0, 2_500, 2_500, 10).unwrap();
            let out = boolean(&w, &ahead, Bool::Difference).unwrap();
            assert!(
                total_area2(&out) / 2 < 1_000_000,
                "a window pokes out by {} mm²",
                total_area2(&out) / 2_000_000
            );
            ahead = w;
        }
    }

    #[test]
    fn a_tunnel_of_wide_steps_shows_more_of_its_deep_ones() {
        // What the narrowest step's ring takes of the front window, ‰.
        let least = |even: f64| -> i64 {
            let p = plan(c_of(RABBIT), 8, 112_000.0, 4_000.0, even).unwrap();
            let view = View::new(c_of(RABBIT), p.unit, 0);
            let open: Vec<i64> = (p.levels.iter())
                .map(|&t| total_area2(&window(&view, t, 112_000.0, 2_500, 2_500, 20).unwrap()))
                .collect();
            let ring = open.windows(2).map(|w| (w[0] - w[1]) * 1_000 / open[0]);
            ring.min().unwrap()
        };
        let (by_detail, by_width) = (least(0.0), least(1.0));
        assert!(by_detail < 25 && by_width > 60, "{by_detail} {by_width}");
    }

    #[test]
    fn every_window_and_the_set_cut_clean() {
        for name in ["rabbit", "basilica", "dendrite", "siegel"] {
            let c = c_of(preset(name).unwrap());
            let r = 70_000.0;
            let p = plan(c, 5, r, 4_000.0, 0.5).unwrap();
            let view = View::new(c, p.unit, 30_000);
            let outline = circle(0, 0, 180_000, true);
            for &t in &p.levels {
                let w = window(&view, t, r, 2_500, 2_500, 10).unwrap();
                assert_eq!(w.len(), 1, "{name} at {t}: {} pieces", w.len());
                let m = cut_holes(std::slice::from_ref(&outline), &[], 10, 2_500)
                    .unwrap()
                    .material;
                let m = boolean(&m, &w, Bool::Difference).unwrap();
                assert!(connectivity(&m).is_empty(), "{name} at {t} falls apart");
                assert!(
                    min_width(&m, 2_400, 10).unwrap().is_empty(),
                    "{name} at {t}: thin walls"
                );
                assert!(
                    min_gap(&m, 2_400, 10).unwrap().is_empty(),
                    "{name} at {t}: narrow gaps"
                );
            }
            let set = set_holes(&view, r, 2_500, 0, 2_500, 10).unwrap();
            let m = cut_holes(std::slice::from_ref(&outline), &[], 10, 2_500)
                .unwrap()
                .material;
            let m = boolean(&m, &set.holes, Bool::Difference).unwrap();
            assert!(connectivity(&m).is_empty(), "{name}'s set falls apart");
            assert!(
                min_width(&m, 2_400, 10).unwrap().is_empty(),
                "{name}'s set: thin walls"
            );
            if name == "dendrite" {
                assert!(set.holes.is_empty(), "a dendrite has no interior");
            } else {
                assert!(!set.holes.is_empty(), "{name} has components");
            }
        }
    }

    #[test]
    fn a_web_cuts_one_clean_sheet() {
        let c = c_of(RABBIT);
        let r = 88_000.0;
        let p = plan(c, 5, r, 5_000.0, 0.5).unwrap();
        let view = View::new(c, p.unit, 0);
        let spec = Web {
            levels: p.levels[1..].to_vec(),
            spokes: 24,
            spoke_turn: 0.0,
            set: true,
        };
        let opened = web(&view, &spec, r, 2_500, 0, 2_500, 10).unwrap();
        assert!(opened.holes.len() > 40, "{} cells", opened.holes.len());
        let outline = circle(0, 0, 200_000, true);
        let m = cut_holes(&[outline], &hang(200_000, 12_000, 4_000), 10, 2_500)
            .unwrap()
            .material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "falls apart");
        assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin walls");
        assert!(min_gap(&m, 2_400, 10).unwrap().is_empty(), "narrow gaps");
    }
}
