//! `chladni`: Chladni figures and wave interference (PLAN §4's field
//! patterns, M3b), cut with the nodal band as the wood.
//!
//! - **Chladni:** the nodal lines of a vibrating square plate's two
//!   superposed modes, f = cos(nπx)·cos(mπy) ± cos(mπx)·cos(nπy) over the
//!   plate 0 ≤ x, y ≤ 1 (Chladni's figures, as Rayleigh wrote them). The
//!   plate is the square round the pattern circle, so the circle shows its
//!   middle.
//! - **Nodal band = material** (PLAN §4): sand gathers on the nodal lines,
//!   so they're the wood. Every cell between them, where the plate moves
//!   one way, is opened as an arrangement face (half a wall in, so a wall
//!   stands along each nodal line, corners rounded); cells too small stay
//!   solid. Cutting the nodal bands instead would island every cell.
//! - **Islands:** a closed nodal loop touching no other is a ring of wood
//!   round its cell, loose; the component bridger ([`ll_core::bridge`])
//!   ties it back with bars a wall wide.
//! - **Plugs:** where two nodal lines nearly cross, the cell passing between
//!   them has a waist too narrow to open; the opening fills it, and if the
//!   cell is joined the long way round the wood left there can be thinner
//!   than a wall, so the holes are cut back until it's a wall wide.
//! - **Interference:** f = Σ cos(2π·|p − sᵢ|/λ) / k from k point sources
//!   evenly round a circle; the crests {f ≥ t} are the holes, each opened
//!   the same way, islands bridged. The level is kept 0.03 clear of the
//!   field's saddle values (found on a 1 mm grid): a level through a saddle
//!   pinches two crests together at a point.
//!
//! Lengths are µm; the piece is centred on (0, 0), y down.

use crate::field::{Grid, clear_of, region};
use crate::lace::{circle, round};
use crate::level::{Levels, spread};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::Face;
use ll_core::arrange::{Opened, open_faces};
use ll_core::bridge::{bridge_and_round, cut_back_thin};
use ll_core::flatten::flatten;
use ll_core::geom::Contour;
use ll_core::ops::{Bool, OpError, Shape, boolean};

/// How far an interference level is kept from the field's saddle values
/// (the field runs −1 to 1).
pub(crate) const SADDLE_CLEAR: f64 = 0.03;

/// A Chladni figure's parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChladniSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The first mode number.
    pub n: u32,
    /// The second.
    pub m: u32,
    /// How the two modes add: +1 or −1.
    pub sign: i32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// The nodal band's width (the wall).
    pub wall: i32,
    /// Corner radius of the cells.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl ChladniSpec {
    /// A 200 mm (2, 5) figure, the modes subtracted.
    pub fn plate_200() -> Self {
        Self {
            diameter: 200_000,
            rim: 12_000,
            n: 2,
            m: 5,
            sign: -1,
            turn_mdeg: 0,
            wall: 2_500,
            corner: 0,
            hang_hole: 4_000,
        }
    }
}

/// Wave interference's parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// Point sources, evenly round a circle.
    pub sources: u32,
    /// That circle's radius.
    pub spread: i32,
    /// Wavelength.
    pub wavelength: i32,
    /// The crest level the holes reach down to, thousandths (−900..900).
    pub level_milli: i32,
    /// How much of the window the crests are cut down to, thousandths, in
    /// place of a level (0: cut at `level_milli`).
    pub open_milli: i32,
    /// Rotation, millidegrees.
    pub turn_mdeg: i32,
    /// Narrowest wall between holes.
    pub wall: i32,
    /// Corner radius of the holes.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl WaveSpec {
    /// A 200 mm piece: three sources 30 mm out, 24 mm waves, the crests
    /// cut down to level 0 (half the field).
    pub fn ripple_200() -> Self {
        Self {
            diameter: 200_000,
            rim: 12_000,
            sources: 3,
            spread: 30_000,
            wavelength: 24_000,
            level_milli: 0,
            open_milli: 0,
            turn_mdeg: 0,
            wall: 2_500,
            corner: 0,
            hang_hole: 4_000,
        }
    }
}

/// The plate of a figure: the square round the pattern circle, turned.
struct Plate {
    /// Half its side, µm.
    r: f64,
    /// Its turn's cosine and sine.
    turn: (f64, f64),
    /// The two modes, radians from side to side.
    n: f64,
    m: f64,
    /// How they add.
    sign: f64,
}

impl Plate {
    fn new(spec: &ChladniSpec, r: f64) -> Self {
        let t = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
        let pi = core::f64::consts::PI;
        Self {
            r,
            turn: (libm::cos(t), libm::sin(t)),
            n: f64::from(spec.n) * pi,
            m: f64::from(spec.m) * pi,
            sign: f64::from(spec.sign.signum()),
        }
    }

    /// Chladni's f at a point of the piece.
    fn f(&self, x: f64, y: f64) -> f64 {
        let (c, s) = self.turn;
        let across = |v: f64| (v + self.r) / (2.0 * self.r);
        let (u, v) = (across(c * x + s * y), across(-s * x + c * y));
        libm::cos(self.n * u) * libm::cos(self.m * v)
            + self.sign * libm::cos(self.m * u) * libm::cos(self.n * v)
    }

    /// The most f's slope changes in any direction, per µm: each mode's by
    /// n² + m² for every (2r)² µm² at most.
    fn bend(&self) -> f64 {
        (self.n * self.n + self.m * self.m) / (2.0 * self.r * self.r)
    }
}

/// The sources' places.
fn sources(spec: &WaveSpec) -> Vec<(f64, f64)> {
    let k = spec.sources.max(1);
    let t0 = f64::from(spec.turn_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
    (0..k)
        .map(|i| {
            let a = t0 - core::f64::consts::FRAC_PI_2
                + core::f64::consts::TAU * f64::from(i) / f64::from(k);
            let r = if k == 1 { 0.0 } else { f64::from(spec.spread) };
            (r * libm::cos(a), r * libm::sin(a))
        })
        .collect()
}

/// The interference field at `p`, −1 to 1.
fn wave_f(src: &[(f64, f64)], wavelength: f64, p: (f64, f64)) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a few sources")]
    let k = src.len().max(1) as f64;
    let turn = core::f64::consts::TAU / wavelength;
    src.iter()
        .map(|s| {
            let (dx, dy) = (p.0 - s.0, p.1 - s.1);
            libm::cos(turn * (dx * dx + dy * dy).sqrt())
        })
        .sum::<f64>()
        / k
}

/// The sampling step for these walls and gaps, µm.
pub(crate) fn grid_step(wall: i32, gap: i32) -> f64 {
    (f64::from(wall.min(gap)) / 10.0).clamp(150.0, 400.0)
}

/// `f` inside radius `r`, and nothing outside.
fn within(r: f64, f: impl Fn(f64, f64) -> f64) -> impl Fn(f64, f64) -> f64 {
    move |x, y| {
        if x * x + y * y > r * r {
            f64::MAX
        } else {
            f(x, y)
        }
    }
}

/// `f` (about −1 to 1) sampled inside radius `r`, finely only where it may
/// pass zero, which is told from how fast its slope changes (`bend`, per µm).
fn sampled(f: impl Fn(f64, f64) -> f64, r: f64, step: f64, bend: f64) -> Grid {
    // Between the coarse nodes f is then within a tenth of their blend.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few steps"
    )]
    let coarse = ((0.4 / bend).sqrt() / step).clamp(1.0, 16.0) as usize;
    let edge = r + 2.0 * step;
    Grid::sample_adaptive((-edge, -edge), (edge, edge), step, coarse, bend, f)
}

/// The regions {f ≤ 0} inside radius `r`, as faces.
pub(crate) fn cells(
    f: &dyn Fn(f64, f64) -> f64,
    r: f64,
    step: f64,
    tol: i32,
) -> Result<Vec<Face>, OpError> {
    let f = within(r, f);
    let edge = r + 2.0 * step;
    let grid = Grid::sample((-edge, -edge), (edge, edge), step, &f);
    below(&grid, &f, r, tol)
}

/// The regions {f ≤ 0} in a `window` that goes `half` either way from (0, 0),
/// as faces.
pub(crate) fn cells_in(
    f: &dyn Fn(f64, f64) -> f64,
    (window, half): (&[Shape], (f64, f64)),
    step: f64,
    tol: i32,
) -> Result<Vec<Face>, OpError> {
    let edge = (half.0 + 2.0 * step, half.1 + 2.0 * step);
    let grid = Grid::sample((-edge.0, -edge.1), edge, step, f);
    seen(&grid, f, window, tol)
}

/// The same of a field that's been sampled.
fn below(grid: &Grid, f: &dyn Fn(f64, f64) -> f64, r: f64, tol: i32) -> Result<Vec<Face>, OpError> {
    let disc = vec![flatten(&circle(0, 0, 2 * round(r), false), tol)];
    seen(grid, f, &[disc], tol)
}

/// The regions of a sampled field through a `window`.
fn seen(
    grid: &Grid,
    f: &dyn Fn(f64, f64) -> f64,
    window: &[Shape],
    tol: i32,
) -> Result<Vec<Face>, OpError> {
    let shapes = region(&grid.loops(0.0, Some(f)), f64::from(tol))?;
    Ok(boolean(&shapes, window, Bool::Intersect)?
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| Face {
            outer: s[0].clone(),
            holes: s[1..].to_vec(),
        })
        .collect())
}

/// The cells opened and the sheet bridged into one piece.
pub(crate) fn open_and_bridge(
    faces: &[Face],
    diameter: i32,
    wall: i32,
    corner: i32,
    gap: i32,
    tol: i32,
    cover: Option<&[Shape]>,
) -> Result<Opened, OpError> {
    let mut opened = open_faces(faces, wall, corner, gap, HOLE_MIN, tol)?;
    let sheet: Vec<Shape> = vec![vec![flatten(&circle(0, 0, diameter, false), tol)]];
    let rc = corner.max(gap / 2 + crate::tidy::past(tol));
    // Wood left thinner than a wall (a cell whose waist was too narrow to
    // open, joined the long way round, leaves a plug in it) is widened, then
    // the loose rings are tied back.
    let holes = cut_back_thin(&sheet, &opened.holes, wall, rc, HOLE_MIN, tol)?;
    // Bridged, cut back round the bars and, where two crests merge and
    // the wood between them comes to a point, rounded.
    opened.holes = bridge_and_round(
        &sheet,
        &holes,
        wall,
        rc,
        HOLE_MIN,
        f64::from(diameter),
        cover.map(|c| (c, gap)),
        tol,
    )?;
    Ok(opened)
}

fn hang(diameter: i32, rim: i32, hang_hole: i32) -> Vec<Contour> {
    if hang_hole > 0 {
        vec![circle(0, -(diameter / 2 - rim / 2), hang_hole, false)]
    } else {
        Vec::new()
    }
}

/// A Chladni figure's holes: the hang hole and the opened cells, the bars
/// that tie its islands back preferring to hide behind `cover` (the wood of
/// the layer in front, if any).
pub fn chladni(
    spec: &ChladniSpec,
    gap: i32,
    tol: i32,
    cover: Option<&[Shape]>,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let step = grid_step(spec.wall, gap);
    let plate = Plate::new(spec, r);
    // Where the plate moves one way, then where it moves the other.
    let f = within(r, |x, y| plate.f(x, y));
    let grid = sampled(&f, r, step, plate.bend());
    let mut faces = below(&grid, &f, r, tol)?;
    let f = within(r, |x, y| -plate.f(x, y));
    faces.extend(below(&grid.turned_about(), &f, r, tol)?);
    let opened = open_and_bridge(
        &faces,
        spec.diameter,
        spec.wall,
        spec.corner,
        gap,
        tol,
        cover,
    )?;
    Ok((hang(spec.diameter, spec.rim, spec.hang_hole), opened))
}

/// The level `t` of the waves from `src`, kept 0.03 clear of the field's
/// saddle values inside radius `r` (PLAN §4: a level through a saddle
/// pinches two crests together at a point).
fn kept_clear(t: f64, src: &[(f64, f64)], lambda: f64, r: f64) -> f64 {
    let rough = within(r, |x, y| wave_f(src, lambda, (x, y)));
    let coarse = Grid::sample((-r, -r), (r, r), 1_000.0, rough);
    clear_of(t, &coarse.saddles(), SADDLE_CLEAR)
}

/// Wave interference's holes: the hang hole and the opened crests (bars
/// as [`chladni`]'s).
pub fn interference(
    spec: &WaveSpec,
    gap: i32,
    tol: i32,
    cover: Option<&[Shape]>,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let step = grid_step(spec.wall, gap);
    let src = sources(spec);
    let lambda = f64::from(spec.wavelength.max(1_000));
    let t = if spec.open_milli > 0 {
        let crests = Levels::of(spread(r), |p| -wave_f(&src, lambda, p));
        -crests.at(f64::from(spec.open_milli) / 1000.0)
    } else {
        kept_clear(
            f64::from(spec.level_milli.clamp(-900, 900)) / 1000.0,
            &src,
            lambda,
            r,
        )
    };
    // The crests {f ≥ t} are {t − f ≤ 0}. A wave's slope changes by no more
    // than (2π/λ)² per µm, and so does the mean of several.
    let f = within(r, |x, y| t - wave_f(&src, lambda, (x, y)));
    let turn = core::f64::consts::TAU / lambda;
    let faces = below(&sampled(&f, r, step, turn * turn), &f, r, tol)?;
    let opened = open_and_bridge(
        &faces,
        spec.diameter,
        spec.wall,
        spec.corner,
        gap,
        tol,
        cover,
    )?;
    Ok((hang(spec.diameter, spec.rim, spec.hang_hole), opened))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn check(diameter: i32, holes: &(Vec<Contour>, Opened), what: &str) -> usize {
        let outline = circle(0, 0, diameter, true);
        let m = cut_holes(&[outline], &holes.0, 10, 2_500).unwrap().material;
        let m = boolean(&m, &holes.1.holes, Bool::Difference).unwrap();
        assert!(
            connectivity(&m).is_empty(),
            "{what} falls apart ({} pieces)",
            m.len()
        );
        assert!(
            min_width(&m, 2_400, 10).unwrap().is_empty(),
            "{what}: thin walls"
        );
        assert!(
            min_gap(&m, 2_500, 10).unwrap().is_empty(),
            "{what}: narrow gaps"
        );
        holes.1.holes.len()
    }

    #[test]
    fn the_plate_field_is_chladni_s() {
        // (1, 2) minus: f = cos πx cos 2πy − cos 2πx cos πy vanishes on the
        // diagonal x = y and is antisymmetric about it.
        let spec = ChladniSpec {
            n: 1,
            m: 2,
            ..ChladniSpec::plate_200()
        };
        let plate = Plate::new(&spec, 88_000.0);
        for p in [0.0, 30_000.0, -50_000.0] {
            assert!(plate.f(p, p).abs() < 1e-12, "{p}");
        }
        let a = plate.f(20_000.0, -35_000.0);
        let b = plate.f(-35_000.0, 20_000.0);
        assert!((a + b).abs() < 1e-12 && a.abs() > 0.1);
    }

    /// What tells where to look closely must never be less than the truth.
    #[test]
    fn no_field_bends_more_than_it_says() {
        let r = 88_000.0;
        let most = |f: &dyn Fn(f64, f64) -> f64| {
            let mut rng = ll_model::rng::Rng::new(5);
            let h = 50.0;
            (0..40_000)
                .map(|_| {
                    let (x, y) = (rng.range_f64(-r, r), rng.range_f64(-r, r));
                    let a = rng.range_f64(0.0, core::f64::consts::TAU);
                    let (dx, dy) = (h * libm::cos(a), h * libm::sin(a));
                    ((f(x + dx, y + dy) + f(x - dx, y - dy) - 2.0 * f(x, y)) / (h * h)).abs()
                })
                .fold(0.0, f64::max)
        };
        for (n, m, sign, turn_mdeg) in [(2, 5, -1, 0), (4, 9, 1, 30_000), (1, 2, -1, 45_000)] {
            let spec = ChladniSpec {
                n,
                m,
                sign,
                turn_mdeg,
                ..ChladniSpec::plate_200()
            };
            let plate = Plate::new(&spec, r);
            let (is, says) = (most(&|x, y| plate.f(x, y)), plate.bend());
            assert!(is <= says && is > 0.3 * says, "({n}, {m}): {is} of {says}");
        }
        for k in [1, 3, 6] {
            let spec = WaveSpec {
                sources: k,
                ..WaveSpec::ripple_200()
            };
            let src = sources(&spec);
            let turn = core::f64::consts::TAU / 24_000.0;
            let (is, says) = (most(&|x, y| wave_f(&src, 24_000.0, (x, y))), turn * turn);
            assert!(
                is <= says * 1.0001 && is > 0.3 * says,
                "{k}: {is} of {says}"
            );
        }
    }

    #[test]
    fn chladni_figures_cut_one_clean_sheet_islands_tied_back() {
        // (3, 7, +), (4, 9, −) and (2, 4, +) have closed nodal loops that
        // would come loose: 5, 7 and 2 pieces before bridging.
        for (n, m, sign) in [
            (2, 5, -1),
            (1, 4, -1),
            (4, 7, 1),
            (3, 7, 1),
            (4, 9, -1),
            (2, 4, 1),
        ] {
            let spec = ChladniSpec {
                n,
                m,
                sign,
                ..ChladniSpec::plate_200()
            };
            let h = chladni(&spec, 2_500, 10, None).unwrap();
            let cells = check(spec.diameter, &h, &format!("({n}, {m}, {sign})"));
            assert!(cells >= 6, "({n}, {m}): {cells} cells");
        }
    }

    #[test]
    fn interference_levels_keep_clear_of_saddles() {
        let spec = WaveSpec::ripple_200();
        let r = 88_000.0;
        let src = sources(&spec);
        let rough = |x: f64, y: f64| {
            if libm::hypot(x, y) > r {
                f64::MAX
            } else {
                wave_f(&src, 24_000.0, (x, y))
            }
        };
        let saddles = Grid::sample((-r, -r), (r, r), 1_000.0, rough).saddles();
        assert!(saddles.len() >= 3, "{saddles:?}");
        // A level right on one moves off it; the cut still comes out clean.
        let on = saddles[0];
        let moved = clear_of(on, &saddles, SADDLE_CLEAR);
        assert!(
            saddles
                .iter()
                .all(|s| (moved - s).abs() >= SADDLE_CLEAR - 1e-12)
        );
        #[expect(clippy::cast_possible_truncation, reason = "a level in thousandths")]
        let level_milli = libm::round(on * 1000.0) as i32;
        let h = interference(
            &WaveSpec {
                level_milli,
                ..WaveSpec::ripple_200()
            },
            2_500,
            10,
            None,
        )
        .unwrap();
        check(spec.diameter, &h, "a level on a saddle");
    }

    #[test]
    fn interference_crests_cut_clean() {
        for (k, level) in [(3, 0), (2, 200), (6, 0), (5, -300)] {
            let spec = WaveSpec {
                sources: k,
                level_milli: level,
                ..WaveSpec::ripple_200()
            };
            let h = interference(&spec, 2_500, 10, None).unwrap();
            check(spec.diameter, &h, &format!("{k} sources at {level}"));
            // Open, but not all hole: below 0 the crests merge into one
            // hole round the troughs, which are bridged.
            #[expect(clippy::cast_precision_loss, reason = "areas for a ratio")]
            let open = ll_core::ops::total_area2(&h.1.holes) as f64
                / 2.0
                / (core::f64::consts::PI * 88_000.0 * 88_000.0);
            assert!(
                (0.12..0.85).contains(&open),
                "{k} sources at {level}: {open:.2} open"
            );
        }
    }

    #[test]
    fn a_waist_moved_off_a_saddle_is_rounded_without_a_knob() {
        // The ripple mandala's 250 mm layer at level 150, six sources: the
        // level moves off the saddles at 0.145 to 0.1125, leaving crests
        // joined at waists with points of wood either side. Rounding them
        // once grew a sliver the hole's offset left uncovered (a corner
        // that barely turns) into a knob of wood 1.2 mm round, 1.4 mm from
        // the far side.
        let spec = WaveSpec {
            diameter: 250_000,
            rim: 18_000,
            sources: 6,
            spread: 37_500,
            wavelength: 30_000,
            level_milli: 150,
            ..WaveSpec::ripple_200()
        };
        let h = interference(&spec, 2_500, 10, None).unwrap();
        check(spec.diameter, &h, "the 250 mm ripple at 150");
    }

    #[test]
    fn a_hole_with_a_corner_beside_a_tiny_side_is_rounded_without_a_knob() {
        // The ripple mandala's 230 mm layer at level 150, six sources.
        // Rounding the holes once left a speck of wood uncovered beside a
        // 5 µm side, between two spokes of the offset that its rounding had
        // crossed, and grew it into a knob 1.2 mm round.
        let spec = WaveSpec {
            diameter: 230_000,
            rim: 18_000,
            sources: 6,
            spread: 34_500,
            wavelength: 27_600,
            level_milli: 150,
            ..WaveSpec::ripple_200()
        };
        let h = interference(&spec, 2_500, 10, None).unwrap();
        check(spec.diameter, &h, "the 230 mm ripple at 150");
    }
}
