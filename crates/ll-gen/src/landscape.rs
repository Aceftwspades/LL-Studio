//! **Landscape scenes** (PLAN M7, v2.1 §8.1): a layered shadow-box scene,
//! each layer a ridge of land under a seeded skyline, the sky above it cut
//! away so the layers behind show through.
//!
//! - **Skyline:** 1D fractal noise (value noise in `octaves` octaves, each
//!   twice the last's frequency at half its height) across the window,
//!   `hills` features wide, `amp` high, about the layer's `horizon`.
//!   *Organic* skylines follow it every 1.5 mm (its finest hills are a
//!   few mm across); *faceted* ones join points a quarter of a hill apart
//!   with straight lines. *Ridged* noise (folded about its middle) gives
//!   the far layers peaked summits; the near ones roll.
//! - **Coulisse:** `lean` tilts the layer's land up on one side (the stage
//!   wings of a theatre: alternate layers lean opposite ways, so each
//!   frames the next), and every layer dips at the `focal` point, the gap
//!   the eye goes to.
//! - **Trees:** `trees` groups of 1, 3 or 5 pines (odd groupings) stand on
//!   the ridge, placed by dart throwing clear of the focal dip and each
//!   other, each a broad triangle sunk into the ridge.
//! - **Cabin:** the focal motif (v2.1 §8.1), a body and gable roof at the
//!   focal point of the nearest ridge, with a square window cut through it
//!   if every wall round it is a wall thick.
//! - **Birds** ([`birds`]): a flock of gulls cut through the sky backdrop,
//!   flying away from the sun.
//! - **Cut clean:** the skyline keeps a gap and a wall inside the window's
//!   top and bottom, so ridges meet the frame only at the sides. Sky
//!   narrower than the minimum gap is filled and land thinner than the
//!   wood's width rule cut back (on solid wood an ellipse the grain factor
//!   wider along the grain, as the checks apply it), by turns until
//!   neither changes, the land last, opened with a ring of frame so where
//!   a ridge meets the frame isn't a corner. Sky pockets closed in by wood
//!   are filled, sky under [`crate::web::HOLE_MIN`] stays wood, and wood
//!   not joined to the rest goes to the sky, so each layer's land is one
//!   piece with the frame. A layer with trees is then checked as the
//!   validator will; trees near a finding are left off and the layer cut
//!   again, and if it still isn't clean the ridge goes bare.

use crate::family::Grain;
use crate::web::HOLE_MIN;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use ll_core::validate::{connectivity, min_width_grain};
use ll_model::project::Outline;
use ll_model::rng::Rng;

/// One layer's skyline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Solid frame round the window, µm.
    pub rim: i32,
    /// Where the skyline sits, ‰ of the window's height down from its top.
    pub horizon: i32,
    /// How far the noise lifts or drops it, µm (each way).
    pub amp: i32,
    /// Hills across the window, ×1000.
    pub hills: i32,
    /// Noise octaves, 1–6.
    pub octaves: u32,
    /// Coulisse lean, ‰ of `amp`: positive lifts the left side.
    pub lean: i32,
    /// Where the layers dip, ‰ of the window's width from its left.
    pub focal: i32,
    /// How deep they dip there, µm.
    pub dip: i32,
    /// Straight-sided (faceted) rather than organic.
    pub faceted: bool,
    /// Peaked (ridged noise: sharp summits, rounded valleys, as distant
    /// mountains look) rather than rolling.
    pub ridged: bool,
    /// Wall: the thinnest land kept, µm.
    pub wall: i32,
    /// The noise's seed (and the trees').
    pub seed: u64,
    /// Groups of pine trees on the ridge (0: none).
    pub trees: u32,
    /// A tree's height, µm.
    pub tree: i32,
    /// A cabin's width at the focal point, µm (0: none).
    pub cabin: i32,
}

/// The window inside `outline`'s rim, flattened within `tol`; `None` for
/// a silhouette (landscapes take a circle or a rectangle).
fn window(outline: &Outline, rim: i32, tol: i32) -> Option<Vec<Point>> {
    let arc_steps = |r: i32, turn: f64| -> u32 {
        if r <= 0 {
            return 1;
        }
        let r = f64::from(r);
        let step = 2.0 * libm::acos((1.0 - f64::from(tol.max(1)) / r).clamp(-1.0, 1.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped"
        )]
        let n = (turn / step.max(1e-6)).ceil().clamp(1.0, 4_096.0) as u32;
        n
    };
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    match outline {
        Outline::Circle { diameter } => {
            let r = diameter.get() / 2 - rim;
            if r <= 0 {
                return None;
            }
            let n = arc_steps(r, core::f64::consts::TAU).max(16);
            Some(
                (0..n)
                    .map(|i| {
                        let a = core::f64::consts::TAU * f64::from(i) / f64::from(n);
                        pt(f64::from(r) * libm::cos(a), f64::from(r) * libm::sin(a))
                    })
                    .collect(),
            )
        }
        Outline::RoundedRect { w, h, r } => {
            let (hw, hh) = (w.get() / 2 - rim, h.get() / 2 - rim);
            if hw <= 0 || hh <= 0 {
                return None;
            }
            let rr = (r.get() - rim).clamp(0, hw.min(hh));
            let n = arc_steps(rr, core::f64::consts::FRAC_PI_2);
            let mut out = Vec::new();
            // Corners clockwise on screen from the top right (y down).
            for (cx, cy, a0) in [
                (hw - rr, -(hh - rr), -core::f64::consts::FRAC_PI_2),
                (hw - rr, hh - rr, 0.0),
                (-(hw - rr), hh - rr, core::f64::consts::FRAC_PI_2),
                (-(hw - rr), -(hh - rr), core::f64::consts::PI),
            ] {
                for i in 0..=n {
                    let a = a0 + core::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(n);
                    out.push(pt(
                        f64::from(cx) + f64::from(rr) * libm::cos(a),
                        f64::from(cy) + f64::from(rr) * libm::sin(a),
                    ));
                }
            }
            out.dedup();
            Some(out)
        }
        Outline::Silhouette { .. } => None,
    }
}

/// A sun (or moon) for the backdrop: a round aperture `r` µm across its
/// radius, centred `x`‰ of the window's width from its left and `y`‰ of
/// its height from its top, kept a `wall` inside the window; `None` if it
/// doesn't fit or the outline is a silhouette. Behind the ridges it sets:
/// lit from behind, it glows; unlit, it reads as a moon.
#[must_use]
pub fn sun(
    outline: &Outline,
    rim: i32,
    x: i32,
    y: i32,
    r: i32,
    wall: i32,
    tol: i32,
) -> Option<ll_core::geom::Contour> {
    let win = window(outline, rim, tol)?;
    let (x0, x1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let (y0, y1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let w = i64::from(x1 - x0);
    let h = i64::from(y1 - y0);
    let cx = x0 + i32::try_from(w * i64::from(x) / 1_000).ok()?;
    let cy = y0 + i32::try_from(h * i64::from(y) / 1_000).ok()?;
    // Inside the window, a wall clear of its edge, all round.
    let clear = r + wall;
    let (top, bottom) = span(&win, f64::from(cx))?;
    let fits = r > 0
        && cx - clear >= x0
        && cx + clear <= x1
        && f64::from(cy - clear) >= top
        && f64::from(cy + clear) <= bottom
        && [(cx - clear, cy), (cx + clear, cy)]
            .iter()
            .all(|&(px, py)| {
                span(&win, f64::from(px))
                    .is_some_and(|(t, b)| f64::from(py) >= t && f64::from(py) <= b)
            });
    fits.then(|| crate::lace::circle(cx, cy, 2 * r, false))
}

/// A flock of `count` birds for the backdrop (v2.1 §8.1's bird flock on
/// a designed line): gulls cut through the sky, dark against it unlit,
/// glowing when lit from behind. They fly in a line rising away from the
/// sun (`sun`: its centre ‰ of the window and radius µm, or `None`), on
/// the far side of the window from it, the nearest `size` µm across and
/// each further one smaller. Each gull's wings are 1.3 gaps thick and the
/// hole is opened by half a gap, so nothing in it is narrower than the
/// wood allows; birds that don't fit a wall clear of the sun and the
/// window's edge are left out.
///
/// # Errors
/// A geometry failure.
#[expect(
    clippy::too_many_arguments,
    reason = "a flock's choices and the wood's rules"
)]
pub fn birds(
    outline: &Outline,
    rim: i32,
    sun: Option<(i32, i32, i32)>,
    count: u32,
    size: i32,
    min_gap: i32,
    wall: i32,
    seed: u64,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let Some(win) = window(outline, rim, tol) else {
        return Ok(Vec::new());
    };
    if count == 0 || size <= 0 {
        return Ok(Vec::new());
    }
    let (x0, x1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let (y0, y1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let (w, h) = (f64::from(x1 - x0), f64::from(y1 - y0));
    let mut rng = Rng::new(seed ^ 0x6269_7264);
    let (sx, sy, sr) = sun.map_or((0.5, 0.33, 0.0), |(x, y, r)| {
        (f64::from(x) / 1_000.0, f64::from(y) / 1_000.0, f64::from(r))
    });
    // The far side from the sun, a little above it; rising away from it.
    let side = if sx < 0.5 { 1.0 } else { -1.0 };
    let start = (sx + side * 0.18, (sy - 0.06).max(0.16));
    let s0 = f64::from(size);
    let t = 1.3 * f64::from(min_gap);
    let sun_c = (f64::from(x0) + sx * w, f64::from(y0) + sy * h);
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    let mut chevrons: Vec<Shape> = Vec::new();
    let (mut x, mut y) = (f64::from(x0) + start.0 * w, f64::from(y0) + start.1 * h);
    // Each bird further off is smaller.
    let mut fade = 1.0;
    for _ in 0..count {
        let sc = s0 * fade * rng.range_f64(0.9, 1.1);
        fade *= 0.86;
        let half = sc / 2.0;
        // Clear of the window's edge and the sun by a wall, or left out.
        let clear = f64::from(wall) + half + t;
        let off_sun = libm::hypot(x - sun_c.0, y - sun_c.1) >= sr + clear;
        let inside = span(&win, x - clear).is_some_and(|(top, _)| y - clear >= top)
            && span(&win, x + clear).is_some_and(|(top, _)| y - clear >= top)
            && x - clear >= f64::from(x0)
            && x + clear <= f64::from(x1)
            && y + clear <= f64::from(y0) + 0.45 * h;
        if off_sun && inside && sc > 2.2 * t {
            // A gull (y down): wing tips dipping, shoulders raised, the
            // body the low point between; a band `t` wide round that line.
            let (tip, shoulder) = (0.04 * sc, 0.26 * sc);
            let line = [
                (x - half, y - tip),
                (x - 0.24 * sc, y - shoulder),
                (x, y),
                (x + 0.24 * sc, y - shoulder),
                (x + half, y - tip),
            ];
            chevrons.push(vec![
                stroke(&line, t / 2.0)
                    .into_iter()
                    .map(|(px, py)| pt(px, py))
                    .collect(),
            ]);
        }
        // Two walls of wood between one bird and the next, at least.
        x += side * (sc * rng.range_f64(1.0, 1.4) + t + 2.0 * f64::from(wall));
        y -= sc * rng.range_f64(-0.25, 0.5);
    }
    if chevrons.is_empty() {
        return Ok(chevrons);
    }
    let half_gap = min_gap / 2 + 2 * tol;
    let united = boolean(&chevrons, &[], Bool::Union)?;
    let opened = offset(&offset(&united, -half_gap, tol)?, half_gap, tol)?;
    // And closed by half a wall, so the wood between the shoulders, where
    // the hole turns in, ends in a rounded point, not a sharp one.
    let half_wall = wall / 2 + 2 * tol;
    let opened = offset(&offset(&opened, half_wall, tol)?, -half_wall, tol)?;
    Ok(opened
        .into_iter()
        .filter(|c| total_area2(std::slice::from_ref(c)) / 2 >= HOLE_MIN / 4)
        .collect())
}

/// A band `hw` either side of the open line `line`, mitred at its joints
/// (the miter capped at twice `hw`), as one closed ring.
fn stroke(line: &[P2], hw: f64) -> Vec<P2> {
    let n = line.len();
    let normal = |a: P2, b: P2| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = libm::hypot(dx, dy).max(1e-9);
        (-dy / l, dx / l)
    };
    let side = |sign: f64| -> Vec<P2> {
        (0..n)
            .map(|i| {
                let m = if i == 0 {
                    normal(line[0], line[1])
                } else if i == n - 1 {
                    normal(line[n - 2], line[n - 1])
                } else {
                    let (a, b) = (normal(line[i - 1], line[i]), normal(line[i], line[i + 1]));
                    let (sx, sy) = (a.0 + b.0, a.1 + b.1);
                    let l = libm::hypot(sx, sy).max(1e-9);
                    // Lengthened by 1 / cos(half the turn), 2 / |a + b|,
                    // so the band keeps its width round the joint; capped.
                    let k = (2.0 / l).min(2.0);
                    (sx / l * k, sy / l * k)
                };
                (line[i].0 + sign * hw * m.0, line[i].1 + sign * hw * m.1)
            })
            .collect()
    };
    let mut ring = side(1.0);
    let mut back = side(-1.0);
    back.reverse();
    ring.extend(back);
    ring
}

/// A point, f64 µm.
type P2 = (f64, f64);

/// Where the vertical line at `x` crosses the window `win`: its top and
/// bottom, µm (y down); `None` outside it.
fn span(win: &[Point], x: f64) -> Option<(f64, f64)> {
    let n = win.len();
    let mut ys: Option<(f64, f64)> = None;
    for k in 0..n {
        let (a, b) = (win[k], win[(k + 1) % n]);
        let (ax, bx) = (f64::from(a.x), f64::from(b.x));
        if (ax <= x && x <= bx) || (bx <= x && x <= ax) {
            let y = if (bx - ax).abs() < 1e-9 {
                f64::from(a.y.min(b.y))
            } else {
                f64::from(a.y) + (x - ax) / (bx - ax) * f64::from(b.y - a.y)
            };
            ys = Some(ys.map_or((y, y), |(t, u)| (t.min(y), u.max(y))));
        }
    }
    ys
}

/// Fractal value noise in [0, 1] at `t` (in hills), `octaves` deep, from
/// `lattice` (a value per integer point per octave).
fn fbm(t: f64, lattice: &[Vec<f64>]) -> f64 {
    let (mut sum, mut norm, mut a, mut f) = (0.0, 0.0, 1.0, 1.0);
    for row in lattice {
        let u = t * f;
        let i = libm::floor(u);
        let s = u - i;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "t ≥ 0, within the lattice"
        )]
        let k = (i as usize).min(row.len().saturating_sub(2));
        let s = s * s * (3.0 - 2.0 * s);
        sum += a * (row[k] * (1.0 - s) + row[k + 1] * s);
        norm += a;
        a *= 0.5;
        f *= 2.0;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

/// `land` opened by the wood's width rule, as the checks apply it: an
/// ellipse `grain`'s factor × the width along the grain and the width
/// across (a circle on ply), at least `wall` across. Squashed along the
/// grain, opened by a circle, stretched back.
///
/// # Errors
/// A geometry failure.
pub fn open_land(
    land: &[Shape],
    wall: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let a = i64::from(grain.milli.max(1_000));
    let scale = |v: i32, up: bool| {
        let v = i64::from(v);
        i32::try_from(if up { v * a / 1_000 } else { v * 1_000 / a }).unwrap_or(0)
    };
    let map = |s: &[Shape], up: bool| -> Vec<Shape> {
        s.iter()
            .map(|sh| {
                sh.iter()
                    .map(|r| {
                        let mut q: Vec<Point> = r
                            .iter()
                            .map(|p| {
                                if grain.along_x {
                                    Point::new(scale(p.x, up), p.y)
                                } else {
                                    Point::new(p.x, scale(p.y, up))
                                }
                            })
                            .collect();
                        q.dedup();
                        q
                    })
                    .collect()
            })
            .collect()
    };
    // Across the grain the width rule is w; the wall asked for, if wider,
    // across too.
    let across = grain.min_width.max(scale(wall, false));
    let half = across / 2 + 2 * tol;
    let squashed = map(land, false);
    let opened = offset(&offset(&squashed, -half, tol)?, half, tol)?;
    Ok(map(&opened, true))
}

/// One pine, centred on `x`, standing on `base` (y down), `h` high: a
/// tall triangle, as layered scenes cut them (tiers and a trunk would close
/// slivers of sky between them), sunk a fifth of its height into the ridge
/// so it stays joined where the ridge slopes.
fn pine(x: f64, base: f64, h: f64) -> Shape {
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |px: f64, py: f64| Point::new(px.round() as i32, py.round() as i32);
    // 0.3 × its height each side at the ridge: broad enough to read as a
    // pine once the width rule rounds its point.
    let half = 0.3 * h * 1.2;
    // Clockwise on screen (y down), as the outlines are.
    vec![vec![
        pt(x - half, base + 0.2 * h),
        pt(x, base - h),
        pt(x + half, base + 0.2 * h),
    ]]
}

/// A cabin `cw` µm wide standing on `base` at `x` (y down): a body and a
/// gable roof as one outline, sunk a quarter of its width into the ridge,
/// and a square window at least 1.3 gaps across, if every wall round it is
/// at least `wall` and a little; none if it would reach above `ceiling`.
fn cabin(
    x: f64,
    base: f64,
    cw: f64,
    min_gap: i32,
    wall: i32,
    ceiling: Option<f64>,
) -> Option<(Shape, Option<Shape>)> {
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |px: f64, py: f64| Point::new(px.round() as i32, py.round() as i32);
    let (half, body, roof) = (cw / 2.0, 0.55 * cw, 0.45 * cw);
    let top = base - body - roof;
    if ceiling.is_some_and(|c| top < c) {
        return None;
    }
    // Clockwise on screen (y down), as the outlines are.
    let outline = vec![vec![
        pt(x - half, base + 0.25 * cw),
        pt(x - half, base - body),
        pt(x - 1.2 * half, base - body),
        pt(x, top),
        pt(x + 1.2 * half, base - body),
        pt(x + half, base - body),
        pt(x + half, base + 0.25 * cw),
    ]];
    let side = (1.3 * f64::from(min_gap)).max(0.22 * cw);
    let (cy, s2) = (base - 0.32 * cw, side / 2.0);
    let w = f64::from(wall) + 200.0;
    let fits =
        half - s2 >= w && (base - (cy + s2)) >= w && (cy - s2) - (base - body) >= -0.5 * roof;
    let window = fits.then(|| {
        vec![vec![
            pt(x - s2, cy + s2),
            pt(x - s2, cy - s2),
            pt(x + s2, cy - s2),
            pt(x + s2, cy + s2),
        ]]
    });
    Some((outline, window))
}

/// The trees `spec` asks for on its ridge: `trees` groups of 1, 3 or 5
/// pines (odd groupings), placed by dart throwing (Poisson-disc) along the
/// window `x0`..`x0 + w`, clear of the focal dip and of each other, each
/// standing on `skyline` and no taller than its `ceiling` allows.
fn trees(
    spec: &Spec,
    x0: i32,
    w: f64,
    skyline: &dyn Fn(f64) -> f64,
    ceiling: &dyn Fn(f64) -> Option<f64>,
) -> Vec<(f64, Shape)> {
    if spec.trees == 0 || spec.tree <= 0 {
        return Vec::new();
    }
    let mut rng = Rng::new(spec.seed ^ 0x7265_6573);
    let h0 = f64::from(spec.tree);
    let width = 0.6 * h0;
    let focal = f64::from(spec.focal) / 1_000.0;
    let mut centres: Vec<f64> = Vec::new();
    for _ in 0..spec.trees {
        for _ in 0..40 {
            let u = rng.range_f64(0.08, 0.92);
            let x = f64::from(x0) + u * w;
            if (u - focal).abs() < 0.2 || centres.iter().any(|c| (c - x).abs() < 3.0 * width) {
                continue;
            }
            centres.push(x);
            break;
        }
    }
    let mut out = Vec::new();
    for c in centres {
        let n = [1, 3, 3, 5][usize::try_from(rng.below(4)).unwrap_or(0)];
        for k in 0..n {
            let off = (f64::from(k) - f64::from(n - 1) / 2.0) * width * rng.range_f64(0.55, 0.8);
            let x = c + off;
            // The middle of a group tallest.
            let middle = 1.0 - 0.25 * (f64::from(k) - f64::from(n - 1) / 2.0).abs() / 2.0;
            let mut h = h0 * middle * rng.range_f64(0.8, 1.1);
            let base = skyline(x);
            if let Some(top) = ceiling(x) {
                h = h.min(base - top);
            }
            // A tree under 8 walls tall is mostly its rounded point: left off.
            if h > 8.0 * f64::from(spec.wall) {
                out.push((x, pine(x, base, h)));
            }
        }
    }
    out
}

/// The sky `spec` cuts from the window inside `outline`'s rim (the holes
/// of one landscape layer), at `min_gap` and the `grain` width rule,
/// flattened within `tol`.
///
/// # Errors
/// A silhouette outline, a rim that leaves no window, or a geometry
/// failure.
pub fn sky(
    outline: &Outline,
    spec: &Spec,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, String> {
    let win = window(outline, spec.rim, tol).ok_or_else(|| {
        "landscapes need a round or rectangular outline with room inside its rim".to_owned()
    })?;
    let geometry = |e: OpError| e.to_string();
    let (x0, x1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let (y0, y1) = win
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let (w, h) = (f64::from(x1 - x0), f64::from(y1 - y0));
    // The noise: a lattice per octave, enough points to cross the window.
    let hills = f64::from(spec.hills.max(100)) / 1_000.0;
    let mut rng = Rng::new(spec.seed);
    let octaves = spec.octaves.clamp(1, 6);
    let lattice: Vec<Vec<f64>> = (0..octaves)
        .map(|o| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few hundred points"
            )]
            let n = (hills * f64::from(1_u32 << o)).ceil() as usize + 3;
            (0..n).map(|_| rng.f64()).collect()
        })
        .collect();
    let base = f64::from(y0) + h * f64::from(spec.horizon) / 1_000.0;
    let amp = f64::from(spec.amp);
    let focal = f64::from(spec.focal) / 1_000.0;
    let lean = f64::from(spec.lean) / 1_000.0;
    let y_at = |u: f64| {
        // u: 0 at the window's left, 1 at its right.
        let v = fbm(u * hills, &lattice);
        // Ridged: folded about the middle so summits come to a point.
        let noise = if spec.ridged {
            let r = 1.0 - (v - 0.5).abs() * 2.0;
            (r * r - 0.5) * 2.0
        } else {
            (v - 0.5) * 2.0
        };
        // A dip a third of the window wide, smooth to its edges.
        let d = (u - focal) / (1.0 / 6.0);
        let bump = if d.abs() < 1.0 {
            let q = 1.0 - d * d;
            q * q
        } else {
            0.0
        };
        // Lean lifts one side (y down: lifting is smaller y).
        base - amp * noise - amp * lean * (0.5 - u) * 2.0 + f64::from(spec.dip) * bump
    };
    // Sample the skyline a little past the window each side.
    let step = if spec.faceted {
        w / (hills * 4.0).max(2.0)
    } else {
        1_500.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a window's width in steps"
    )]
    let n = ((w + 2_000.0) / step).ceil().max(2.0) as u32;
    let margin = 1_000.0;
    // The skyline keeps a gap and a wall inside the window's top and bottom
    // edges, so no summit comes near the frame above (where filling the
    // narrow sky between would leave a thin neck of wood) and no valley
    // reaches it below: ridges meet the frame only at the sides, square on.
    let keep = f64::from(min_gap + spec.wall);
    let room = |x: f64| span(&win, x.clamp(f64::from(x0) + 1.0, f64::from(x1) - 1.0));
    let skyline = |x: f64| {
        let y = y_at((x - f64::from(x0)) / w);
        match room(x) {
            Some((top, bottom)) if bottom - top > 2.0 * keep => y.clamp(top + keep, bottom - keep),
            Some((top, bottom)) => (top + bottom) / 2.0,
            None => y,
        }
    };
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let mut ring: Vec<Point> = (0..=n)
        .map(|i| {
            let x = f64::from(x0) - margin + (w + 2.0 * margin) * f64::from(i) / f64::from(n);
            Point::new(x.round() as i32, skyline(x).round() as i32)
        })
        .collect();
    let top = y0 - 2 * min_gap - 1_000;
    ring.push(Point::new(x1 + 1_000, top));
    ring.push(Point::new(x0 - 1_000, top));
    let win_shape: Vec<Shape> = vec![vec![win.clone()]];
    // The land runs on into the frame: opened with a ring of frame round
    // the window, so where a ridge meets the frame isn't a corner to round
    // (rounding it would open a sliver of sky against the frame).
    let ring_out = 2 * (spec.wall + min_gap);
    let frame_ring = boolean(
        &offset(&win_shape, ring_out, tol).map_err(geometry)?,
        &win_shape,
        Bool::Difference,
    )
    .map_err(geometry)?;
    // Near the window's edge, land joins the frame: whatever thin bit is
    // left there is the frame's.
    let bare = boolean(&win_shape, &[vec![ring]], Bool::Intersect).map_err(geometry)?;
    // The tidy-up below cuts the sky as the checks want it; trees stand on
    // the ridge, their wood out of the sky.
    let cut = |trees: &[Shape]| -> Result<Vec<Shape>, String> {
        let raw = if trees.is_empty() {
            bare.clone()
        } else {
            boolean(&bare, trees, Bool::Difference).map_err(geometry)?
        };
        // Sky narrower than a gap is filled and land thinner than a wall cut
        // back, by turns: each can leave a little of the other (filling the
        // sky beside a tree's narrow waist widens it again; cutting a point
        // back can open a sliver of sky), so the pair is applied until neither
        // changes, at most four times, the land last: what's left is never
        // thinner than the width rule, and a treetop cut off at its waist is
        // loose, so it goes below.
        let half_gap = min_gap / 2 + 2 * tol;
        let open_sky = |s: &[Shape]| -> Result<Vec<Shape>, String> {
            offset(&offset(s, -half_gap, tol).map_err(geometry)?, half_gap, tol).map_err(geometry)
        };
        let inner = offset(&win_shape, -(min_gap / 4).max(4 * tol), tol).map_err(geometry)?;
        let mut land = boolean(&win_shape, &raw, Bool::Difference).map_err(geometry)?;
        for _ in 0..4 {
            let sky = open_sky(&boolean(&win_shape, &land, Bool::Difference).map_err(geometry)?)?;
            let with_frame = boolean(
                &boolean(&win_shape, &sky, Bool::Difference).map_err(geometry)?,
                &frame_ring,
                Bool::Union,
            )
            .map_err(geometry)?;
            // Only what the opening takes away comes off the land, and only
            // away from the window's edge: the edge comes back from the offsets
            // a little off, and those hairlines aren't wood to cut.
            let thin = boolean(
                &boolean(
                    &with_frame,
                    &open_land(&with_frame, spec.wall, grain, tol).map_err(geometry)?,
                    Bool::Difference,
                )
                .map_err(geometry)?,
                &inner,
                Bool::Intersect,
            )
            .map_err(geometry)?;
            let next = boolean(
                &boolean(&win_shape, &sky, Bool::Difference).map_err(geometry)?,
                &thin,
                Bool::Difference,
            )
            .map_err(geometry)?;
            // What changed is the difference each way.
            let moved = total_area2(&boolean(&next, &land, Bool::Difference).map_err(geometry)?)
                + total_area2(&boolean(&land, &next, Bool::Difference).map_err(geometry)?);
            land = next;
            if moved == 0 {
                break;
            }
        }
        let mut sky = boolean(&win_shape, &land, Bool::Difference).map_err(geometry)?;
        // A ridge's sky is one piece, along the window's top (the skyline
        // keeps clear of it): any other piece is a pocket closed in by wood,
        // as between the tiers of trees standing close in a group, with only
        // thin webs between pockets. They're filled.
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let band: Vec<Shape> = vec![vec![vec![
            Point::new(x0 - 1_000, y0 - 1_000),
            Point::new(x1 + 1_000, y0 - 1_000),
            Point::new(x1 + 1_000, y0 + (keep / 2.0) as i32),
            Point::new(x0 - 1_000, y0 + (keep / 2.0) as i32),
        ]]];
        let mut open_air = Vec::new();
        for piece in &sky {
            if !boolean(std::slice::from_ref(piece), &band, Bool::Intersect)
                .map_err(geometry)?
                .is_empty()
            {
                open_air.push(piece.clone());
            }
        }
        if !open_air.is_empty() {
            sky = open_air;
        }
        // The booleans can leave the sky a hairline lip along the window's
        // edge that closes round a sliver of wood: opened by a hair, which
        // changes nothing a laser could cut.
        let hair = 2 * tol.max(5);
        let sky =
            offset(&offset(&sky, -hair, tol).map_err(geometry)?, hair, tol).map_err(geometry)?;
        // Wood not joined to the rest (a ridge's tip cut off at a thin neck)
        // would fall out: it goes to the sky. Joined as the checks see it:
        // the land and a ring of frame, every piece but the largest loose.
        let wood = boolean(
            &boolean(&win_shape, &sky, Bool::Difference).map_err(geometry)?,
            &frame_ring,
            Bool::Union,
        )
        .map_err(geometry)?;
        let sky = if wood.len() > 1 {
            let mut pieces: Vec<(i64, Shape)> = wood
                .into_iter()
                .map(|p| (total_area2(std::slice::from_ref(&p)), p))
                .collect();
            pieces.sort_by_key(|(a, _)| std::cmp::Reverse(*a));
            let loose: Vec<Shape> = pieces.into_iter().skip(1).map(|(_, p)| p).collect();
            boolean(&sky, &loose, Bool::Union).map_err(geometry)?
        } else {
            sky
        };
        Ok(sky
            .into_iter()
            .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN)
            .collect())
    };
    // Trees are decoration: a group that can't be cut clean (two tips a
    // hair under a gap apart, a waist too thin across the grain) is left
    // off. Each try is checked as the validator will (connectivity, gap,
    // the grain-aware width, on the land with a ring of frame), the trees
    // nearest each finding dropped, at most three times; then the ridge
    // goes bare, as it always cuts clean.
    let mut kept = trees(spec, x0, w, &skyline, &|x| room(x).map(|(t, _)| t + keep));
    // The cabin at the focal point, and its window (cut once the land is
    // settled, if it lies wholly in wood with a wall all round).
    let mut window: Option<Shape> = None;
    let mut cabin_x = None;
    if spec.cabin > 0 {
        let x = f64::from(x0) + f64::from(spec.focal) / 1_000.0 * w;
        if let Some((c, win)) = cabin(
            x,
            skyline(x),
            f64::from(spec.cabin),
            min_gap,
            spec.wall,
            room(x).map(|(t, _)| t + keep),
        ) {
            kept.push((x, c));
            window = win;
            cabin_x = Some(x);
        }
    }
    let with_window = |sky: Vec<Shape>, kept: &[(f64, Shape)]| -> Result<Vec<Shape>, String> {
        let (Some(win), Some(cx)) = (&window, cabin_x) else {
            return Ok(sky);
        };
        if !kept.iter().any(|(x, _)| (x - cx).abs() < 1.0) {
            return Ok(sky);
        }
        let one = std::slice::from_ref(win);
        let grown = offset(one, spec.wall, tol).map_err(geometry)?;
        if boolean(&grown, &sky, Bool::Intersect)
            .map_err(geometry)?
            .is_empty()
        {
            let mut out = sky;
            out.push(win.clone());
            Ok(out)
        } else {
            Ok(sky)
        }
    };
    let reach = f64::from(spec.tree.max(spec.cabin)) * 0.6;
    for attempt in 0..4 {
        if attempt == 3 {
            kept.clear();
        }
        let shapes: Vec<Shape> = kept.iter().map(|(_, t)| t.clone()).collect();
        let sky = with_window(cut(&shapes)?, &kept)?;
        if kept.is_empty() {
            return Ok(sky);
        }
        let wood = boolean(
            &boolean(&win_shape, &sky, Bool::Difference).map_err(geometry)?,
            &frame_ring,
            Bool::Union,
        )
        .map_err(geometry)?;
        let mut found = connectivity(&wood);
        found.extend(
            min_width_grain(&wood, grain.min_width, grain.milli, grain.along_x, tol)
                .map_err(geometry)?,
        );
        found.extend(ll_core::validate::min_gap(&wood, min_gap, tol).map_err(geometry)?);
        if found.is_empty() {
            return Ok(sky);
        }
        kept.retain(|(x, _)| found.iter().all(|f| (f64::from(f.at.x) - x).abs() > reach));
    }
    cut(&[])
}

/// The scene's layers, back first: `layers` skylines (2–9) for a window
/// `height` µm high, seeded `seed`. The back layer is a solid backdrop
/// (the sky); the others descend toward the front, alternate their lean,
/// and dip together at one focal point: the farthest are peaked mountains,
/// tallest and most jagged, the nearest low rolling hills.
#[must_use]
pub fn plan(
    layers: u32,
    height: i32,
    rim: i32,
    wall: i32,
    faceted: bool,
    seed: u64,
) -> Vec<Option<Spec>> {
    let n = layers.clamp(2, 9);
    let mut rng = Rng::new(seed);
    // The focal point on a third, left or right.
    let focal = if rng.below(2) == 0 { 333 } else { 667 };
    let lean_first = if rng.below(2) == 0 { 1 } else { -1 };
    let art = n - 1;
    (0..n)
        .map(|i| {
            if i == 0 {
                return None;
            }
            // 0 for the farthest ridge, 1 for the nearest.
            let t = if art > 1 {
                f64::from(i - 1) / f64::from(art - 1)
            } else {
                0.5
            };
            #[expect(clippy::cast_possible_truncation, reason = "‰ and µm")]
            let spec = Spec {
                rim,
                // The sky (above the farthest ridge) about 2/5 of the
                // window; the nearest ridge in its lowest fifth.
                horizon: (380.0 + 420.0 * t).round() as i32,
                amp: (f64::from(height) * (0.17 - 0.07 * t)).round() as i32,
                // Adjacent layers' frequencies at least 20% apart.
                hills: (1_000.0 * (2.4 - 1.0 * t) * if i % 2 == 0 { 1.25 } else { 1.0 }).round()
                    as i32,
                octaves: 5 - u32::from(t > 0.25) - u32::from(t > 0.5) - u32::from(t > 0.75),
                lean: 600 * lean_first * if i % 2 == 0 { -1 } else { 1 },
                focal,
                dip: (f64::from(height) * (0.06 + 0.04 * t)).round() as i32,
                faceted,
                ridged: t < 0.5,
                wall,
                seed: rng.next_u64(),
                // Pines on the nearest ridges only, bigger the nearer.
                trees: if t > 0.99 {
                    3
                } else if t > 0.6 {
                    2
                } else {
                    0
                },
                tree: (f64::from(height) * (0.06 + 0.12 * t)).round() as i32,
                // A cabin at the focal point of the nearest ridge.
                cabin: if t > 0.99 {
                    (f64::from(height) * 0.11).round() as i32
                } else {
                    0
                },
            };
            Some(spec)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;

    fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO)
    }

    #[test]
    fn layers_descend_and_each_cuts_one_clean_sky() {
        let outline = Outline::RoundedRect {
            w: um(240_000),
            h: um(180_000),
            r: um(6_000),
        };
        let plan = plan(6, 144_000, 18_000, 2_500, false, 7);
        assert!(plan[0].is_none(), "the back is the sky");
        let mut areas = Vec::new();
        for s in plan.iter().flatten() {
            let sky =
                sky(&outline, s, 2_500, &Grain::PLY, 20).unwrap_or_else(|e| unreachable!("{e}"));
            assert!(!sky.is_empty());
            areas.push(total_area2(&sky) / 2);
            // The sky stays inside the window.
            for p in sky.iter().flatten().flatten() {
                assert!(p.x.abs() <= 102_000 && p.y.abs() <= 72_000, "{p:?}");
            }
        }
        // Nearer ridges sit lower: more sky on each layer toward the front,
        // and about 2/5 of the window above the farthest.
        assert!(areas.windows(2).all(|p| p[0] < p[1]), "{areas:?}");
        let window = 204_000_i64 * 144_000;
        assert!(
            (window * 3 / 10..window / 2).contains(&areas[0]),
            "{areas:?}"
        );
        // Same seed, same skylines; another seed, another.
        let again = super::plan(6, 144_000, 18_000, 2_500, false, 7);
        assert_eq!(again, plan);
        assert_ne!(super::plan(6, 144_000, 18_000, 2_500, false, 8), plan);
    }

    #[test]
    fn a_silhouette_is_refused() {
        let s = Outline::Silhouette {
            w: um(10_000),
            h: um(10_000),
            frame: um(0),
            points: std::sync::Arc::new(vec![(0, 0), (10_000, 0), (0, 10_000)]),
            regions: std::sync::Arc::new(Vec::new()),
        };
        let p = plan(3, 100_000, 10_000, 2_500, true, 1);
        assert!(
            p[1].as_ref()
                .is_some_and(|s0| sky(&s, s0, 2_500, &Grain::PLY, 20).is_err())
        );
    }
}
