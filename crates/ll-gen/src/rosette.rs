//! `rosette`: a banded mandala layer (PLAN §3.2–3.4). Concentric bands
//! between the hub and the rim, each with its own motif:
//!
//! - **Proportion rules (§3.3):** band heights grow outward in a geometric
//!   progression (ratio 1.25–1.6); each band's fold count is the base fold
//!   count times a power of two, chosen so a cell's aspect (2πr/n ÷ band
//!   height) is as near 1 as it can be, so n doubles in the outer bands.
//! - **Half-wedge offsets:** every other band turns by π/n, so cells
//!   interleave instead of lining up.
//! - **Replicate curves, not faces (§3.4):** each motif is one fold's curves,
//!   replicated n times; the whole set is noded at once (the arrangement), so
//!   neighbouring folds meet without slivers. Every motif has members that
//!   run across its band, so the layer stays one connected sheet.
//!
//! Motifs: `spokes` (radial bars), `zigzag` (triangles), `petals` (two arcs
//! per fold, vesica petals between diamonds), `scallop` (spokes plus an
//! outward arc per fold).
//!
//! Guilloché and spiral bands (PLAN §4, M3a), crossing curve families clipped
//! to the band: `wave` (two sine strands crossing, a chain of eyes), `braid`
//! (three strands a third of a wave apart), `loops` (looping strands, a
//! prolate trochoid and its mirror, loops in and out), `spiral` (logarithmic
//! arms, each turning one fold across the band) and `lattice` (arms both
//! ways, curved diamonds as on a pine cone). Strands cross each other and
//! the band's circles at 20° or more: the wave count is chosen for it, and a
//! spiral's twist is capped so no arm runs on as a spring.

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a).
const EPS_F: i32 = 5;
/// Curves run this far past the circles they end on, µm, so every meeting
/// is a proper crossing (the overhang adds no faces worth opening).
const OVER: f64 = 200.0;

/// A band's motif.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motif {
    /// Radial bars.
    Spokes,
    /// A zigzag: triangles pointing in and out.
    Zigzag,
    /// Two crossing arcs per fold: petals and diamonds.
    Petals,
    /// Spokes with an outward arc in each cell.
    Scallop,
    /// Two sine strands crossing: a chain of eyes (guilloché).
    Wave,
    /// Three sine strands a third of a wave apart (guilloché).
    Braid,
    /// Looping strands, loops in and out (guilloché).
    Loops,
    /// Logarithmic spiral arms, one way.
    Spiral,
    /// Spiral arms both ways: curved diamonds.
    Lattice,
    /// A chain of Lissajous figure-eights, one per fold (guilloché).
    Lissajous,
}

impl Motif {
    /// Every motif's name, in the order the app lists them.
    pub const NAMES: [&'static str; 10] = [
        "petals",
        "zigzag",
        "scallop",
        "spokes",
        "wave",
        "braid",
        "loops",
        "spiral",
        "lattice",
        "lissajous",
    ];

    /// Its name, one of [`Motif::NAMES`].
    pub fn name(self) -> &'static str {
        let own = |n: &&str| Self::parse(n) == Some(self);
        Self::NAMES.into_iter().find(own).unwrap_or("petals")
    }

    /// Parses one motif name.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "spokes" => Self::Spokes,
            "zigzag" => Self::Zigzag,
            "petals" => Self::Petals,
            "scallop" => Self::Scallop,
            "wave" => Self::Wave,
            "braid" => Self::Braid,
            "loops" => Self::Loops,
            "spiral" => Self::Spiral,
            "lattice" => Self::Lattice,
            "lissajous" => Self::Lissajous,
            _ => return None,
        })
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosetteSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Inner radius of the first band (the solid hub inside it).
    pub hub: i32,
    /// Band motifs, innermost first (1–6 bands).
    pub motifs: Vec<Motif>,
    /// Band height ratio, thousandths (1250–1600).
    pub ratio_milli: u32,
    /// Base fold count (each band uses this × a power of two).
    pub folds: u32,
    /// Rotation of the whole rosette, millidegrees (per-layer progression).
    pub phase_mdeg: i32,
    /// Wall between cells.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl RosetteSpec {
    /// A 160 mm, three-band rosette.
    pub fn rosette_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            hub: 16_000,
            motifs: vec![Motif::Petals, Motif::Zigzag, Motif::Scallop],
            ratio_milli: 1_400,
            folds: 12,
            phase_mdeg: 0,
            wall: 2_500,
            corner: 1_000,
            centre_hole: 10_000,
            hang_hole: 4_000,
        }
    }

    /// Band edges, innermost first: (inner, outer) radius, µm.
    pub fn bands(&self) -> Vec<(f64, f64)> {
        let (r_in, r_out) = (f64::from(self.hub), f64::from(self.diameter / 2 - self.rim));
        let b = self.motifs.len().max(1);
        let q = f64::from(self.ratio_milli) / 1000.0;
        let bi = i32::try_from(b).unwrap_or(1);
        // h0 (1 + q + … + q^(b−1)) = r_out − r_in.
        let sum = if (q - 1.0).abs() < 1e-9 {
            f64::from(bi)
        } else {
            (libm::pow(q, f64::from(bi)) - 1.0) / (q - 1.0)
        };
        let h0 = (r_out - r_in) / sum;
        let mut out = Vec::with_capacity(b);
        let mut r = r_in;
        for k in 0..bi {
            let h = h0 * libm::pow(q, f64::from(k));
            out.push((r, r + h));
            r += h;
        }
        out
    }

    /// Each band's fold count: `folds` × 2^k with the cell aspect nearest 1.
    pub fn band_folds(&self) -> Vec<u32> {
        self.bands()
            .iter()
            .map(|&(a, b)| {
                let (mid, h) = ((a + b) / 2.0, b - a);
                let mut best = (f64::MAX, self.folds);
                let mut n = self.folds.max(3);
                while n <= 192 {
                    let aspect = core::f64::consts::TAU * mid / f64::from(n) / h;
                    let score = libm::fabs(libm::log(aspect));
                    if score < best.0 {
                        best = (score, n);
                    }
                    n *= 2;
                }
                best.1
            })
            .collect()
    }
}

fn polar(r: f64, a: f64) -> Point {
    Point::new(round(r * libm::cos(a)), round(r * libm::sin(a)))
}

/// Points on the circle through `a`, `m`, `b`, from `a` to `b` via `m`
/// (`steps` segments); a straight line if they're collinear.
fn arc3(a: (f64, f64), m: (f64, f64), b: (f64, f64), steps: u32) -> Vec<Point> {
    let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
    let pt = |p: (f64, f64)| Point::new(round(p.0), round(p.1));
    if d.abs() < 1e-6 {
        return vec![pt(a), pt(b)];
    }
    let sq = |p: (f64, f64)| p.0 * p.0 + p.1 * p.1;
    let cx = (sq(a) * (m.1 - b.1) + sq(m) * (b.1 - a.1) + sq(b) * (a.1 - m.1)) / d;
    let cy = (sq(a) * (b.0 - m.0) + sq(m) * (a.0 - b.0) + sq(b) * (m.0 - a.0)) / d;
    let r = libm::hypot(a.0 - cx, a.1 - cy);
    let ang = |p: (f64, f64)| libm::atan2(p.1 - cy, p.0 - cx);
    let wrap = |x: f64| {
        let t = core::f64::consts::TAU;
        x - t * libm::floor(x / t)
    };
    let (t0, tm, tb) = (ang(a), ang(m), ang(b));
    // Go the way that passes through m.
    let (ccw_m, ccw_b) = (wrap(tm - t0), wrap(tb - t0));
    let sweep = if ccw_m < ccw_b {
        ccw_b
    } else {
        ccw_b - core::f64::consts::TAU
    };
    (0..=steps)
        .map(|i| {
            let t = t0 + sweep * f64::from(i) / f64::from(steps);
            pt((cx + r * libm::cos(t), cy + r * libm::sin(t)))
        })
        .collect()
}

/// Smallest angle a strand may cross another strand or a circle at.
const MIN_CROSSING_DEG: f64 = 20.0;
/// A sine strand is cut off where it reaches this fraction of its
/// amplitude, so it crosses the band's circles (at a fair angle) instead of
/// touching them at its crests.
const CLIP_AT: f64 = 0.8;
/// Sample spacing along a strand, µm (its chord error stays under 5 µm).
const STEP: f64 = 200.0;

/// The pieces of the polyline `pts` (closed back to its start if `closed`)
/// between radii `r0` and `r1`, each with whether it is still closed (only
/// a strand that never leaves the band).
fn clip_annulus(
    pts: &[(f64, f64)],
    closed: bool,
    r0: f64,
    r1: f64,
) -> Vec<(Vec<(f64, f64)>, bool)> {
    let inside = |p: (f64, f64)| (r0..=r1).contains(&libm::hypot(p.0, p.1));
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let segs = if closed { n } else { n - 1 };
    let mut pieces: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let mut crossed = false;
    for i in 0..segs {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let at = |t: f64| (p.0 + t * dx, p.1 + t * dy);
        let mut ts = vec![0.0, 1.0];
        let a = dx * dx + dy * dy;
        for r in [r0, r1] {
            // |p + t (q − p)|² = r²
            let b = 2.0 * (p.0 * dx + p.1 * dy);
            let c = p.0 * p.0 + p.1 * p.1 - r * r;
            let disc = b * b - 4.0 * a * c;
            if a > 0.0 && disc >= 0.0 {
                let sq = libm::sqrt(disc);
                for t in [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] {
                    if t > 0.0 && t < 1.0 {
                        ts.push(t);
                    }
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        for w in ts.windows(2) {
            if w[1] - w[0] < 1e-12 {
                continue;
            }
            if inside(at(f64::midpoint(w[0], w[1]))) {
                if cur.is_empty() {
                    cur.push(at(w[0]));
                }
                cur.push(at(w[1]));
            } else {
                crossed = true;
                if !cur.is_empty() {
                    pieces.push(core::mem::take(&mut cur));
                }
            }
        }
    }
    if !crossed {
        return if cur.is_empty() {
            Vec::new()
        } else {
            vec![(cur, closed)]
        };
    }
    if !cur.is_empty() {
        // A closed strand that starts inside: its last piece runs on into
        // its first.
        if closed && !pieces.is_empty() && inside(pts[0]) {
            let first = pieces.remove(0);
            cur.extend(first.into_iter().skip(1));
        }
        pieces.push(cur);
    }
    pieces.into_iter().map(|p| (p, false)).collect()
}

/// `pts` in µm, repeated points dropped.
fn to_points(pts: &[(f64, f64)]) -> Vec<Point> {
    let mut out: Vec<Point> = pts
        .iter()
        .map(|p| Point::new(round(p.0), round(p.1)))
        .collect();
    out.dedup();
    out
}

/// The acute angle between two directions with slopes `a` and `b` (rise
/// over run), degrees.
fn crossing_deg(a: f64, b: f64) -> f64 {
    let d = libm::fabs(libm::atan(a) - libm::atan(b)).to_degrees();
    d.min(180.0 - d)
}

/// The number of waves round the band for `strands` sine strands (2 or 3),
/// from the fold count `n`: n/2 (eyes as long as the band is high) if it is
/// whole, else n; failing that, the nearest count a power of two away whose
/// strands cross each other and the band's circles at 20° or more (or, if
/// none does, the one whose worst crossing is widest). Returns (waves,
/// amplitude).
fn wave_count(n: u32, strands: u32, (ra, rb): (f64, f64)) -> (u32, f64) {
    let (mid, h) = (f64::midpoint(ra, rb), rb - ra);
    let amp = h / 2.0 / CLIP_AT;
    // Strands j and j+1 cross where their phases differ by 2π/k: at phase
    // ±(π/2 − π/k), radius mid ± amp·cos(π/k), sloping ±sin(π/k)·amp·m/r
    // against the circle there. Where a strand leaves the band, amp·sin =
    // h/2, it slopes amp·m·cos/r (shallowest at the outer circle).
    let k = core::f64::consts::PI / f64::from(strands);
    let (c, off) = (libm::sin(k), amp * libm::cos(k));
    let cos_clip = libm::sqrt(1.0 - CLIP_AT * CLIP_AT);
    let worst = |m: u32| {
        let am = amp * f64::from(m);
        let each_other = [mid - off, mid + off]
            .iter()
            .map(|&r| crossing_deg(c * am / r, -c * am / r))
            .fold(90.0, f64::min);
        each_other.min(crossing_deg(am * cos_clip / rb, 0.0))
    };
    let base = if n.is_multiple_of(2) { n / 2 } else { n };
    let tries = [base, base / 2, base * 2, base / 4, base * 4];
    let m = tries
        .iter()
        .copied()
        .filter(|&m| m >= 2)
        .find(|&m| worst(m) >= MIN_CROSSING_DEG)
        .unwrap_or_else(|| {
            tries
                .iter()
                .copied()
                .filter(|&m| m >= 2)
                .max_by(|&a, &b| worst(a).total_cmp(&worst(b)))
                .unwrap_or(base)
        });
    (m, amp)
}

/// Loops round the band: one per fold if that makes the trochoid's b/a
/// 1.8–3.6 (b ≈ 0.6 × the band's height, a = mid/m), else the nearest count
/// a power of two away that does (the window spans a factor of two, so one
/// always does). Below 1 there are no loops; at 4.6 (λ·sin t₀ − t₀ = π, cos
/// t₀ = 1/λ) each loop's widest point grazes its neighbour's, crossing at a
/// few degrees, so the window stops well short of it.
fn loop_count(n: u32, (ra, rb): (f64, f64)) -> u32 {
    let (mid, h) = (f64::midpoint(ra, rb), rb - ra);
    let ratio = |m: u32| h / 2.0 / CLIP_AT * f64::from(m) / mid;
    let tries = [n, n / 2, n * 2, n / 4, n * 4, n / 8, n * 8];
    tries
        .iter()
        .copied()
        .filter(|&m| m >= 2)
        .find(|&m| (1.8..=3.6).contains(&ratio(m)))
        .unwrap_or(n)
}

/// A spiral band's twist across the band, radians, from one fold. A
/// logarithmic arm meets every circle at the same angle, 90° − α with
/// tan α = twist / ln(rb/ra).
///
/// - `spiral`: one fold, less if an arm would run on longer than twice the
///   band's height (α over 60°: a thin wall that long is a spring).
/// - `lattice`: a fold times a power of two, α nearest 45° (arms crossing
///   square) within 10°–70°, so arms cross each other and the circles at
///   20° or more; powers of two keep every crossing off the circles.
fn spiral_twist(m: Motif, fold: f64, (ra, rb): (f64, f64)) -> f64 {
    let span = libm::log(rb / ra);
    let alpha = |twist: f64| libm::atan(twist / span).to_degrees();
    if m == Motif::Spiral {
        return fold.min(libm::tan(60f64.to_radians()) * span);
    }
    let mut best = fold;
    for e in [-2, -1, 0, 1, 2] {
        let twist = fold * libm::pow(2.0, f64::from(e));
        let a = alpha(twist);
        if (10.0..=70.0).contains(&a) && (a - 45.0).abs() < (alpha(best) - 45.0).abs() {
            best = twist;
        }
    }
    best
}

/// Whether `m` is a crossing curve family (guilloché or spiral), whose
/// bands get the speck filter.
fn curve_family(m: Motif) -> bool {
    matches!(
        m,
        Motif::Wave
            | Motif::Braid
            | Motif::Loops
            | Motif::Spiral
            | Motif::Lattice
            | Motif::Lissajous
    )
}

/// The face filter for crossing curve families (PLAN §4): curves that meet
/// a band's circle near each other leave small triangles there, which open
/// as specks beside the band's cells. A hole under a quarter of its band's
/// median hole is left solid.
fn drop_specks(opened: Opened, bands: &[(f64, f64)], motifs: &[Motif]) -> Opened {
    let band_of = |s: &ll_core::ops::Shape| -> Option<usize> {
        let ring = s.first()?;
        let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
        for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (px, py, qx, qy) = (
                f64::from(p.x),
                f64::from(p.y),
                f64::from(q.x),
                f64::from(q.y),
            );
            let c = px * qy - qx * py;
            (a, cx, cy) = (a + c, cx + (px + qx) * c, cy + (py + qy) * c);
        }
        if a.abs() < 1.0 {
            return None;
        }
        let r = libm::hypot(cx / (3.0 * a), cy / (3.0 * a));
        bands.iter().position(|&(lo, hi)| r >= lo && r < hi)
    };
    let area = |s: &ll_core::ops::Shape| ll_core::ops::total_area2(core::slice::from_ref(s));
    let mut per_band: Vec<Vec<i64>> = vec![Vec::new(); bands.len()];
    let homes: Vec<Option<usize>> = opened.holes.iter().map(band_of).collect();
    for (s, home) in opened.holes.iter().zip(&homes) {
        if let Some(k) = *home {
            per_band[k].push(area(s));
        }
    }
    let floor: Vec<Option<i64>> = per_band
        .iter_mut()
        .zip(motifs)
        .map(|(v, &m)| {
            if !curve_family(m) || v.is_empty() {
                return None;
            }
            v.sort_unstable();
            Some(v[v.len() / 2] / 4)
        })
        .collect();
    let mut out = Opened {
        holes: Vec::new(),
        solid: opened.solid,
    };
    for (s, home) in opened.holes.into_iter().zip(homes) {
        match home.and_then(|k| floor[k]) {
            Some(f) if area(&s) < f => {
                if let Some(p) = s.first().and_then(|r| r.first()) {
                    out.solid.push(*p);
                }
            }
            _ => out.holes.push(s),
        }
    }
    out
}

/// One band's curves (all folds), as arrangement paths.
fn band_paths(m: Motif, (ra, rb): (f64, f64), n: u32, phase: f64, source: &mut u32) -> Vec<Path> {
    let mut out = Vec::new();
    let w = core::f64::consts::TAU / f64::from(n);
    let mut push = |points: Vec<Point>, closed: bool, out: &mut Vec<Path>| {
        *source += 1;
        out.push(Path {
            source: *source,
            points,
            closed,
        });
    };
    let (ia, ob) = (ra - OVER, rb + OVER);
    match m {
        Motif::Spokes | Motif::Scallop => {
            for j in 0..n {
                let a = phase + w * f64::from(j);
                push(vec![polar(ia, a), polar(ob, a)], false, &mut out);
                if m == Motif::Scallop {
                    // An outward arc from spoke to spoke at 40% of the band,
                    // bulging to 70%, running a little past both spokes.
                    let rs = ra + 0.4 * (rb - ra);
                    let rm = ra + 0.7 * (rb - ra);
                    let e = OVER / rs;
                    let p = |r: f64, a: f64| (r * libm::cos(a), r * libm::sin(a));
                    push(
                        arc3(p(rs, a - e), p(rm, a + w / 2.0), p(rs, a + w + e), 24),
                        false,
                        &mut out,
                    );
                }
            }
        }
        Motif::Zigzag => {
            let pts: Vec<Point> = (0..2 * n)
                .map(|k| {
                    let a = phase + w * f64::from(k) / 2.0;
                    polar(if k % 2 == 0 { ia } else { ob }, a)
                })
                .collect();
            push(pts, true, &mut out);
        }
        Motif::Petals => {
            // Two arcs per fold, from the inner circle at the fold line to
            // the outer circle at the next fold line, bulging each way:
            // neighbouring folds' arcs cross, making petals and diamonds.
            let p = |r: f64, a: f64| (r * libm::cos(a), r * libm::sin(a));
            for j in 0..n {
                let a = phase + w * f64::from(j);
                for dir in [1.0, -1.0] {
                    let mid_r = (ra + rb) / 2.0;
                    let mid_a = a + dir * w * 0.5;
                    push(
                        arc3(
                            p(ia, a),
                            p(mid_r, mid_a + dir * w * 0.12),
                            p(ob, a + dir * w),
                            32,
                        ),
                        false,
                        &mut out,
                    );
                }
            }
        }
        Motif::Wave | Motif::Braid => {
            let k = if m == Motif::Wave { 2 } else { 3 };
            let (waves, amp) = wave_count(n, k, (ra, rb));
            let mid = f64::midpoint(ra, rb);
            let steps = waves * per_wave(core::f64::consts::TAU * rb / f64::from(waves));
            for j in 0..k {
                let shift = core::f64::consts::TAU * f64::from(j) / f64::from(k);
                let pts: Vec<(f64, f64)> = (0..steps)
                    .map(|i| {
                        let a = core::f64::consts::TAU * f64::from(i) / f64::from(steps);
                        let r = mid + amp * libm::sin(f64::from(waves) * (a - phase) + shift);
                        (r * libm::cos(a), r * libm::sin(a))
                    })
                    .collect();
                for (piece, closed) in clip_annulus(&pts, true, ia, ob) {
                    push(to_points(&piece), closed, &mut out);
                }
            }
        }
        Motif::Loops => {
            // A prolate trochoid round the band, about one loop per fold:
            // x = a·t − b·sin t along the middle circle, y = b·cos t across
            // it. With b 1.8–3.6 × a it loops back on itself at every crest,
            // the loop cut off by the outer circle.
            let (mid, h) = (f64::midpoint(ra, rb), rb - ra);
            let waves = loop_count(n, (ra, rb));
            let a = mid / f64::from(waves);
            let b = h / 2.0 / CLIP_AT;
            let steps = waves * per_wave(core::f64::consts::TAU * rb / f64::from(waves)) * 2;
            let pts: Vec<(f64, f64)> = (0..steps)
                .map(|i| {
                    let t =
                        core::f64::consts::TAU * f64::from(waves) * f64::from(i) / f64::from(steps);
                    let x = a * t - b * libm::sin(t);
                    let (r, ang) = (mid + b * libm::cos(t), phase + x / mid);
                    (r * libm::cos(ang), r * libm::sin(ang))
                })
                .collect();
            for (piece, closed) in clip_annulus(&pts, true, ia, ob) {
                push(to_points(&piece), closed, &mut out);
            }
        }
        Motif::Lissajous => {
            // A 1:2 Lissajous figure-eight in each fold, lying along the
            // band: u = (W/2)·sin s along the middle circle, v = (H/2)·sin 2s
            // across it. W is 1.3 folds, so each eight's lobes cross its
            // neighbours'; H overshoots the band like a wave's and is cut
            // off at the circles. In a band under 22 mm tall the crossings
            // would leave cells too small to open, so there each eight takes
            // two folds and overlaps less.
            let (mid, h) = (f64::midpoint(ra, rb), rb - ra);
            let (eights, overlap) = if h < 22_000.0 && n.is_multiple_of(2) {
                (n / 2, 1.15)
            } else {
                (n, 1.3)
            };
            let fold = core::f64::consts::TAU / f64::from(eights);
            let w = overlap * fold * mid;
            let hh = h / CLIP_AT;
            let steps = per_wave(core::f64::consts::TAU * rb / f64::from(eights)) * 2;
            for j in 0..eights {
                let c = phase + fold * (f64::from(j) + 0.5);
                let pts: Vec<(f64, f64)> = (0..steps)
                    .map(|i| {
                        let s = core::f64::consts::TAU * f64::from(i) / f64::from(steps);
                        let (u, v) = (w / 2.0 * libm::sin(s), hh / 2.0 * libm::sin(2.0 * s));
                        let (r, ang) = (mid + v, c + u / mid);
                        (r * libm::cos(ang), r * libm::sin(ang))
                    })
                    .collect();
                for (piece, closed) in clip_annulus(&pts, true, ia, ob) {
                    push(to_points(&piece), closed, &mut out);
                }
            }
        }
        Motif::Spiral | Motif::Lattice => {
            let fold = core::f64::consts::TAU / f64::from(n);
            let twist = spiral_twist(m, fold, (ra, rb));
            let span = libm::log(rb / ra);
            let len = (ob - ia) / libm::cos(libm::atan(twist / span));
            let steps = u32::try_from(round(len / STEP).max(8)).unwrap_or(8);
            let dirs: &[f64] = if m == Motif::Spiral {
                &[1.0]
            } else {
                &[1.0, -1.0]
            };
            for &dir in dirs {
                // The second family is half a fold on, so no two arms
                // cross on a circle.
                let off = if dir < 0.0 { fold / 2.0 } else { 0.0 };
                for j in 0..n {
                    let a0 = phase + fold * f64::from(j) + off;
                    let pts: Vec<(f64, f64)> = (0..=steps)
                        .map(|i| {
                            let r = ia * libm::pow(ob / ia, f64::from(i) / f64::from(steps));
                            let ang = a0 + dir * twist * libm::log(r / ra) / span;
                            (r * libm::cos(ang), r * libm::sin(ang))
                        })
                        .collect();
                    push(to_points(&pts), false, &mut out);
                }
            }
        }
    }
    out
}

/// Samples per wave of length `len` µm: one every [`STEP`], at least 64.
fn per_wave(len: f64) -> u32 {
    u32::try_from(round(len / STEP).max(64)).unwrap_or(64)
}

/// The rosette's holes: (round holes, opened cells).
pub fn rosette(
    spec: &RosetteSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let bands = spec.bands();
    let folds = spec.band_folds();
    let mut paths = Vec::new();
    let ring = |source: u32, r: f64, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * round(r), true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, f64::from(spec.hub), &mut paths);
    for (k, &(_, b)) in bands.iter().enumerate() {
        ring(1 + u32::try_from(k).unwrap_or(0), b, &mut paths);
    }
    let phase0 = f64::from(spec.phase_mdeg) / 1000.0 * core::f64::consts::PI / 180.0
        - core::f64::consts::FRAC_PI_2;
    let mut source = 100;
    for (k, (&m, (&band, &n))) in spec.motifs.iter().zip(bands.iter().zip(&folds)).enumerate() {
        // Every other band turns by half a wedge (π/n).
        let half = if k % 2 == 1 {
            core::f64::consts::PI / f64::from(n)
        } else {
            0.0
        };
        paths.extend(band_paths(m, band, n, phase0 + half, &mut source));
    }
    let all = faces(&node(&paths));
    let (lo, hi) = (i64::from(spec.hub), i64::from(spec.diameter / 2 - spec.rim));
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| {
            let n = i64::try_from(f.outer.len()).unwrap_or(1).max(1);
            let cx = f.outer.iter().map(|p| i64::from(p.x)).sum::<i64>() / n;
            let cy = f.outer.iter().map(|p| i64::from(p.y)).sum::<i64>() / n;
            let r2 = cx * cx + cy * cy;
            r2 > lo * lo && r2 < hi * hi
        })
        .collect();
    let mut opened = open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
    if spec.motifs.iter().any(|&m| curve_family(m)) {
        opened = drop_specks(opened, &bands, &spec.motifs);
    }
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

    fn material(spec: &RosetteSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = rosette(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn bands_widen_outward_and_fill_the_annulus() {
        let s = RosetteSpec::rosette_160();
        let b = s.bands();
        assert_eq!(b.len(), 3);
        assert!((b[0].0 - 16_000.0).abs() < 1e-6 && (b[2].1 - 68_000.0).abs() < 1e-6);
        let h: Vec<f64> = b.iter().map(|(a, z)| z - a).collect();
        assert!((h[1] / h[0] - 1.4).abs() < 1e-9 && (h[2] / h[1] - 1.4).abs() < 1e-9);
        let n = s.band_folds();
        assert!(
            n.windows(2).all(|w| w[0] <= w[1]),
            "folds never drop outward: {n:?}"
        );
        assert!(
            n.iter().all(|k| k % 12 == 0),
            "multiples of the base: {n:?}"
        );
    }

    #[test]
    fn every_motif_cuts_one_clean_connected_sheet() {
        for motifs in [
            vec![Motif::Petals, Motif::Zigzag, Motif::Scallop],
            vec![Motif::Spokes, Motif::Petals],
            vec![Motif::Zigzag, Motif::Spokes, Motif::Zigzag, Motif::Petals],
        ] {
            let spec = RosetteSpec {
                motifs: motifs.clone(),
                ..RosetteSpec::rosette_160()
            };
            let (m, opened) = material(&spec);
            assert!(
                opened.holes.len() > 40,
                "{motifs:?}: {} holes",
                opened.holes.len()
            );
            assert!(connectivity(&m).is_empty(), "{motifs:?} falls apart");
            assert!(
                min_width(&m, 2_000, 10).unwrap().is_empty(),
                "{motifs:?} thin walls"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "{motifs:?} narrow gaps"
            );
        }
    }

    /// The rosette at `d` µm with `motifs`, scaled as the family scales it.
    fn spec_at(d: i32, motifs: Vec<Motif>) -> RosetteSpec {
        let base = RosetteSpec::rosette_160();
        let s = |v: i32| round(f64::from(v) * f64::from(d) / 160_000.0);
        RosetteSpec {
            diameter: d,
            rim: s(base.rim).max(8_000),
            hub: s(base.hub),
            centre_hole: s(base.centre_hole),
            motifs,
            ..base
        }
    }

    #[test]
    fn curve_bands_cut_one_clean_connected_sheet() {
        use Motif::{Braid, Lattice, Lissajous, Loops, Spiral, Wave};
        for d in [120_000, 160_000, 220_000] {
            for motifs in [
                vec![Wave, Braid, Loops],
                vec![Spiral, Lattice, Wave],
                vec![Lattice, Loops, Braid],
                vec![Loops, Spiral],
                vec![Lissajous, Wave, Lissajous],
            ] {
                let spec = spec_at(d, motifs.clone());
                let (m, opened) = material(&spec);
                let what = format!("{motifs:?} at {} mm", d / 1000);
                assert!(
                    opened.holes.len() >= 20,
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

    /// The smallest angle, degrees, at which two of `paths`' segments cross
    /// (a path's own segments too, but for neighbours), or an open path's
    /// end crosses the circle through it.
    fn worst_crossing(paths: &[Path]) -> f64 {
        use std::collections::BTreeMap;
        let f = |p: Point| (f64::from(p.x), f64::from(p.y));
        // (path, index, from, to, closing segment's index or none)
        let mut segs = Vec::new();
        for (k, path) in paths.iter().enumerate() {
            let n = path.points.len();
            let count = if path.closed { n } else { n - 1 };
            for i in 0..count {
                segs.push((k, i, f(path.points[i]), f(path.points[(i + 1) % n]), count));
            }
        }
        let cell = 2_000.0;
        let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        #[expect(clippy::cast_possible_truncation, reason = "grid cells of a test")]
        let key = |v: f64| libm::floor(v / cell) as i64;
        for (s, &(_, _, a, b, _)) in segs.iter().enumerate() {
            for x in key(a.0.min(b.0))..=key(a.0.max(b.0)) {
                for y in key(a.1.min(b.1))..=key(a.1.max(b.1)) {
                    grid.entry((x, y)).or_default().push(s);
                }
            }
        }
        let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        };
        let angle = |u: (f64, f64), v: (f64, f64)| {
            let c = (u.0 * v.0 + u.1 * v.1).abs() / (libm::hypot(u.0, u.1) * libm::hypot(v.0, v.1));
            libm::acos(c.min(1.0)).to_degrees()
        };
        let mut worst: f64 = 90.0;
        for list in grid.values() {
            for (x, &i) in list.iter().enumerate() {
                for &j in &list[x + 1..] {
                    let (pi, ii, a, b, ni) = segs[i];
                    let (pj, ij, c, d, _) = segs[j];
                    let near = ii.abs_diff(ij) <= 1 || ii.abs_diff(ij) + 1 == ni;
                    if pi == pj && near {
                        continue;
                    }
                    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
                    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
                    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                        worst = worst.min(angle((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1)));
                    }
                }
            }
        }
        // Open ends: against the circle, from the end to the first point
        // 0.1 mm or more along.
        for path in paths.iter().filter(|p| !p.closed) {
            for pts in [
                path.points.clone(),
                path.points.iter().rev().copied().collect(),
            ] {
                let e = f(pts[0]);
                let Some(q) = pts
                    .iter()
                    .map(|&p| f(p))
                    .find(|q| libm::hypot(q.0 - e.0, q.1 - e.1) > 100.0)
                else {
                    continue;
                };
                // The circle's tangent at e is perpendicular to e.
                worst = worst.min(angle((q.0 - e.0, q.1 - e.1), (-e.1, e.0)));
            }
        }
        worst
    }

    #[test]
    fn strands_cross_each_other_and_the_circles_at_twenty_degrees_or_more() {
        use Motif::{Braid, Lattice, Lissajous, Loops, Spiral, Wave};
        for d in [100_000, 160_000, 220_000, 300_000] {
            for folds in [6, 8, 12, 16] {
                for count in 1..=3 {
                    let spec = RosetteSpec {
                        folds,
                        ..spec_at(d, vec![Wave; count])
                    };
                    for (&band, &n) in spec.bands().iter().zip(&spec.band_folds()) {
                        for m in [Wave, Braid, Loops, Spiral, Lattice, Lissajous] {
                            let paths = band_paths(m, band, n, 0.3, &mut 0);
                            let w = worst_crossing(&paths);
                            assert!(
                                w >= MIN_CROSSING_DEG - 0.5,
                                "{m:?} in {:.1}–{:.1} mm, {n} folds: crossing at {w:.1}°",
                                band.0 / 1000.0,
                                band.1 / 1000.0
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_speck_filter_leaves_whole_orbits_solid_and_keeps_the_cells() {
        use Motif::{Lattice, Spiral, Wave};
        let spec = spec_at(200_000, vec![Spiral, Lattice, Wave]);
        let (_, opened) = rosette(&spec, 2_500, 10).unwrap();
        let bands = spec.bands();
        let folds = spec.band_folds();
        let mut per_band = vec![Vec::new(); bands.len()];
        for h in &opened.holes {
            let ring = &h[0];
            let n = i64::try_from(ring.len()).unwrap();
            let cx = ring.iter().map(|p| i64::from(p.x)).sum::<i64>() / n;
            let cy = ring.iter().map(|p| i64::from(p.y)).sum::<i64>() / n;
            #[expect(clippy::cast_precision_loss, reason = "a test's radius")]
            let r = libm::hypot(cx as f64, cy as f64);
            if let Some(k) = bands.iter().position(|&(lo, hi)| r >= lo && r < hi) {
                per_band[k].push(ll_core::ops::total_area2(core::slice::from_ref(h)));
            }
        }
        for (k, areas) in per_band.iter_mut().enumerate() {
            areas.sort_unstable();
            let median = areas[areas.len() / 2];
            assert!(
                areas[0] >= median / 4,
                "band {k}: a speck of {} beside {median}",
                areas[0]
            );
            // The pattern is symmetric, so what's left solid goes in whole
            // orbits: each band's count is a multiple of its symmetry.
            let sym = if k == 2 { folds[k] / 2 } else { folds[k] };
            assert_eq!(
                areas.len() % usize::try_from(sym).unwrap(),
                0,
                "band {k}: {}",
                areas.len()
            );
        }
        // The lattice's triangles at its outer circle are specks, left
        // solid; the wave's triangles at both circles are cells, kept.
        assert_eq!(
            per_band[2].len(),
            3 * usize::try_from(folds[2]).unwrap(),
            "eyes and triangles"
        );
    }

    #[test]
    fn deterministic_and_the_phase_turns_it() {
        let s = RosetteSpec::rosette_160();
        assert_eq!(
            rosette(&s, 2_500, 10).unwrap(),
            rosette(&s, 2_500, 10).unwrap()
        );
        let turned = RosetteSpec {
            phase_mdeg: 7_500,
            ..s.clone()
        };
        assert_ne!(
            rosette(&s, 2_500, 10).unwrap(),
            rosette(&turned, 2_500, 10).unwrap()
        );
    }
}
