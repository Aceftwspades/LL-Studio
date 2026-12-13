//! Printed frames for small pieces (PLAN §9.2's part table: frame /
//! shadow box, "laser for ≥ 230 mm; print for small pieces"): the
//! stacked-ring frame's shape in one printed part.
//!
//! It prints front face down: the bottom [`LIP`] is the lip, its window
//! [`OVERLAP`] inside the outline so it holds the front layer's rim; the
//! walls rise from it to the stack's depth, [`FIT`] clear of the outline
//! and [`WALL`] thick. Every layer stands on the one below, so there are no
//! overhangs, and the window and walls are the print's accurate XY faces.
//! The stack drops in from the back, front layer first.
//!
//! A frame too big for the bed is [`split`] into pieces along lines from
//! the outline's middle. Each joint is a half-lap through the wall's
//! thickness: the piece before the cut keeps the wall's outer half for
//! [`LAP`] past it, the piece after keeps the inner half (with the lip),
//! so both laps stand full height and print without supports. A
//! [`PIN_HOLE`] straddles the laps' faces mid-lap: a 1.75 mm filament pin
//! dropped in stops them sliding apart, and CA on the faces holds them.

use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// The walls' thickness, µm (the laser frame's ring width), unless a piece
/// asks for another ([`Extras::wall`]).
pub const WALL: i32 = 8_000;
/// The wall thicknesses a frame may be asked for, µm.
pub const WALL_RANGE: core::ops::RangeInclusive<i32> = 6_000..=20_000;
/// The thickest wall built, µm: a light channel ([`Channel`]) may widen
/// the wall past [`WALL_RANGE`] for a wide strip.
pub const WALL_MAX: i32 = 30_000;
/// Clearance between the walls and the layers' edges, µm (the laser
/// fence's).
pub const FIT: i32 = 200;
/// The lip's thickness, µm.
pub const LIP: i32 = 2_000;
/// How far the lip reaches over the front layer's rim, µm (the laser
/// frame's lip).
pub const OVERLAP: i32 = 3_000;
/// Arc tolerance, µm.
const TOL: i32 = 5;
/// The clearance in a split frame's joints, µm: between the laps' faces
/// and at each end, so the last piece drops in and CA has room.
pub const JOINT: i32 = 200;
/// The joint clearances [`split`] takes, µm.
pub const JOINT_RANGE: core::ops::RangeInclusive<i32> = 50..=500;
/// The front edge chamfers a frame may have, µm.
pub const CHAMFER_RANGE: core::ops::RangeInclusive<i32> = 400..=3_000;
/// The layer height a chamfer is stepped at, µm: the structural process's
/// 0.20 mm layers (`estimate::STRUCTURAL`), so each step is one printed
/// layer and the print is the smooth 45° face.
pub const CHAMFER_STEP: i32 = 200;
/// The joint coupon's clearances, µm.
pub const JOINT_STEPS: [i32; 5] = [100, 150, 200, 250, 300];
/// The joint coupon's pieces' height, µm.
pub const COUPON_HEIGHT: i32 = 10_000;
/// The joint coupon's pieces' length beyond the lap, µm.
pub const COUPON_ARM: i32 = 25_000;
/// The closing that joins a split piece's regions, µm.
const SEAM: i32 = 5;
/// A split frame's half-lap length along the wall, µm.
pub const LAP: i32 = 20_000;
/// A split frame's pin hole: 1.75 mm filament and the hardware coupon's
/// middle clearance, µm.
pub const PIN_HOLE: i32 = 1_900;

/// The frame around `outline` (µm, y up, positive rings) for a stack
/// `depth` deep: the lip, then the walls, with the combs' first-layer
/// relief.
///
/// # Errors
/// When `depth` is out of 1–250 mm, or an offset or meshing fails.
pub fn frame(outline: &[Shape], depth: i32) -> Result<Solid, String> {
    slab_stack(&slabs(outline, depth)?).map_err(|e| e.to_string())
}

/// [`frame`]'s slabs, bottom up, for the print check.
///
/// # Errors
/// As [`frame`], bar meshing.
pub fn slabs(outline: &[Shape], depth: i32) -> Result<Vec<SlabSpec>, String> {
    slabs_with(outline, depth, OVERLAP)
}

/// [`slabs`] with the lip reaching `overlap` µm over the front layer's rim
/// (more than [`OVERLAP`] hides an LED strip under it).
///
/// # Errors
/// As [`slabs`], or an overlap outside 1–20 mm.
pub fn slabs_with(outline: &[Shape], depth: i32, overlap: i32) -> Result<Vec<SlabSpec>, String> {
    slabs_walled(outline, depth, overlap, WALL)
}

/// [`slabs_with`] with walls `wall` µm thick.
///
/// # Errors
/// As [`slabs_with`], or a wall outside [`WALL_RANGE`].
pub fn slabs_walled(
    outline: &[Shape],
    depth: i32,
    overlap: i32,
    wall: i32,
) -> Result<Vec<SlabSpec>, String> {
    if !(*WALL_RANGE.start()..=WALL_MAX).contains(&wall) {
        return Err(format!(
            "a frame's walls must be 6–30 mm thick, not {wall} µm"
        ));
    }
    if !(1_000..=20_000).contains(&overlap) {
        return Err(format!("a lip must overlap 1–20 mm, not {overlap} µm"));
    }
    if !(1_000..=250_000).contains(&depth) {
        return Err(format!("a frame must be 1–250 mm deep, not {depth} µm"));
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let outer = offset(outline, FIT + wall, TOL).map_err(e)?;
    let slot = offset(outline, FIT, TOL).map_err(e)?;
    let window = offset(outline, -overlap, TOL).map_err(e)?;
    let walls = boolean(&outer, &slot, Bool::Difference).map_err(e)?;
    let lip = boolean(&outer, &window, Bool::Difference).map_err(e)?;
    let relief = crate::comb::RELIEF;
    let relieved = offset(&lip, -relief.1, TOL).map_err(e)?;
    Ok(vec![
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: relief.0,
        },
        SlabSpec {
            shapes: lip,
            z0: relief.0,
            z1: LIP,
        },
        SlabSpec {
            shapes: walls,
            z0: LIP,
            z1: LIP + depth,
        },
    ])
}

/// How deep the M3 heat-set insert pockets go into the wall's back edge,
/// µm: room for an insert up to 6 mm long and the plastic it pushes
/// ahead of it.
pub const INSERT_DEPTH: i32 = 6_500;
/// The insert pockets' diameter until one is read off the hardware
/// coupon (`print-coupon --hardware`: 4.0, 4.1 or 4.2 mm), µm.
pub const INSERT_HOLE: i32 = 4_000;
/// The insert pocket diameters accepted, µm.
pub const INSERT_HOLE_RANGE: core::ops::RangeInclusive<i32> = 3_800..=4_400;
/// The least stack depth that takes the pockets, µm: [`INSERT_DEPTH`]
/// with 1 mm of wall left in front of them.
pub const INSERT_MIN_DEPTH: i32 = INSERT_DEPTH + 1_000;

/// Insert pockets in the wall's back edge (the top as printed): their
/// centres (y up, as the outline) and diameter, µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pockets {
    /// The centres, on the wall's middle line.
    pub at: Vec<Point>,
    /// The diameter.
    pub hole: i32,
}

/// `whole` (a frame's slabs, bottom up) with `p`'s pockets, [`INSERT_DEPTH`]
/// deep from the top: the slabs reaching above that depth are cut there,
/// and the pockets taken out of the upper part.
///
/// # Errors
/// When the walls are shallower than [`INSERT_MIN_DEPTH`], the diameter is
/// outside [`INSERT_HOLE_RANGE`], or a boolean fails.
pub fn pocketed(whole: Vec<SlabSpec>, p: &Pockets) -> Result<Vec<SlabSpec>, String> {
    if !INSERT_HOLE_RANGE.contains(&p.hole) {
        return Err(format!(
            "an insert pocket must be 3.8–4.4 mm across, not {} µm",
            p.hole
        ));
    }
    let top = whole.iter().map(|s| s.z1).max().unwrap_or(0);
    if top - LIP < INSERT_MIN_DEPTH {
        return Err(format!(
            "insert pockets need a stack at least {} mm deep",
            f64::from(INSERT_MIN_DEPTH) / 1_000.0
        ));
    }
    let holes: Vec<Shape> = p.at.iter().map(|&c| hole(c, p.hole)).collect();
    let floor = top - INSERT_DEPTH;
    let mut out = Vec::with_capacity(whole.len() + 1);
    for s in whole {
        if s.z1 <= floor {
            out.push(s);
            continue;
        }
        if s.z0 < floor {
            out.push(SlabSpec {
                shapes: s.shapes.clone(),
                z0: s.z0,
                z1: floor,
            });
        }
        let shapes = boolean(&s.shapes, &holes, Bool::Difference).map_err(|e| e.to_string())?;
        out.push(SlabSpec {
            shapes,
            z0: s.z0.max(floor),
            z1: s.z1,
        });
    }
    Ok(out)
}

/// The clearance round an edge comb in its notch, µm, each side.
pub const NOTCH_FIT: i32 = 200;

/// `whole` (a frame's slabs, bottom up) with `notches` (y up, as the
/// outline) taken out of the walls above the lip, for edge combs that
/// stand in the walls and rest on the lip: the lip and its relief are
/// left whole.
///
/// # Errors
/// When a boolean fails.
pub fn notched(whole: Vec<SlabSpec>, notches: &[Shape]) -> Result<Vec<SlabSpec>, String> {
    if notches.is_empty() {
        return Ok(whole);
    }
    whole
        .into_iter()
        .map(|s| {
            if s.z0 < LIP {
                return Ok(s);
            }
            let shapes =
                boolean(&s.shapes, notches, Bool::Difference).map_err(|e| e.to_string())?;
            Ok(SlabSpec { shapes, ..s })
        })
        .collect()
}

/// What a frame carries beyond lip and walls: insert pockets in its back
/// edge and notches for edge combs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// The back panel's insert pockets.
    pub pockets: Option<Pockets>,
    /// The edge combs' notches ([`notched`]).
    pub notches: Vec<Shape>,
    /// Pads standing on the lip, holding the front layer off it (for an
    /// LED strip in front of it), and their height ([`padded`]).
    pub pads: Vec<Shape>,
    /// The pads' height, µm.
    pub pad_height: i32,
    /// The lip's overlap over the front layer's rim (None: [`OVERLAP`]).
    pub overlap: Option<i32>,
    /// The walls' thickness (None: [`WALL`]).
    pub wall: Option<i32>,
    /// A light channel in the walls for a forward-facing LED ring.
    pub channel: Option<Channel>,
    /// Grooves round the walls' inside (LED strips pressed in): each its
    /// material taken out and its z range from the front face, µm.
    pub grooves: Vec<(Vec<Shape>, i32, i32)>,
    /// The front face's outer edge chamfered this far (45°, in
    /// [`CHAMFER_RANGE`]; 0: square), µm ([`chamfered`]).
    pub chamfer: i32,
}

/// A light channel round the inside of the walls (z from the front face,
/// as printed, bottom up): open behind a diffuser band from the band's
/// rabbet back to `floor`, solid wall behind that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    /// The channel, as material taken out (a ring).
    pub ring: Vec<Shape>,
    /// The band's rabbet at the front, wider than the channel.
    pub rabbet: Vec<Shape>,
    /// The rabbet's depth (the band's thickness), µm.
    pub band: i32,
    /// Where the channel ends, from the front face, µm.
    pub floor: i32,
    /// Holes from the channel's floor out through the back (the strip's
    /// leads).
    pub lead: Vec<Shape>,
}

/// `whole` with `cut` taken out of it between `z0` and `z1`: slabs that
/// straddle either are split there.
///
/// # Errors
/// When a boolean fails.
pub fn carved(
    whole: Vec<SlabSpec>,
    cut: &[Shape],
    z0: i32,
    z1: i32,
) -> Result<Vec<SlabSpec>, String> {
    if cut.is_empty() || z1 <= z0 {
        return Ok(whole);
    }
    let mut out = Vec::with_capacity(whole.len() + 2);
    for s in whole {
        let mut bounds = vec![s.z0];
        for z in [z0, z1] {
            if z > s.z0 && z < s.z1 {
                bounds.push(z);
            }
        }
        bounds.push(s.z1);
        for w in bounds.windows(2) {
            let (a, b) = (w[0], w[1]);
            let shapes = if a >= z0 && b <= z1 {
                boolean(&s.shapes, cut, Bool::Difference).map_err(|e| e.to_string())?
            } else {
                s.shapes.clone()
            };
            if !shapes.is_empty() {
                out.push(SlabSpec {
                    shapes,
                    z0: a,
                    z1: b,
                });
            }
        }
    }
    Ok(out)
}

impl Extras {
    /// The walls' thickness, µm.
    #[must_use]
    pub fn wall(&self) -> i32 {
        self.wall.unwrap_or(WALL)
    }
}

/// `whole` (a frame's slabs, bottom up) with `pads` standing `height` µm
/// on the lip, joined to the walls: the walls' slab is split there and the
/// pads added below.
///
/// # Errors
/// When a boolean fails or the pads are taller than the walls.
pub fn padded(whole: Vec<SlabSpec>, pads: &[Shape], height: i32) -> Result<Vec<SlabSpec>, String> {
    if pads.is_empty() || height <= 0 {
        return Ok(whole);
    }
    let mut out = Vec::with_capacity(whole.len() + 1);
    let mut done = false;
    for s in whole {
        if !done && s.z0 == LIP {
            if s.z1 - s.z0 <= height {
                return Err("pads taller than the walls".to_owned());
            }
            let low = boolean(&s.shapes, pads, Bool::Union).map_err(|e| e.to_string())?;
            out.push(SlabSpec {
                shapes: low,
                z0: s.z0,
                z1: s.z0 + height,
            });
            out.push(SlabSpec {
                shapes: s.shapes,
                z0: s.z0 + height,
                z1: s.z1,
            });
            done = true;
        } else {
            out.push(s);
        }
    }
    Ok(out)
}

/// A frame's slabs with all of `x`: its lip's overlap, notches, pads and
/// pockets.
///
/// # Errors
/// As [`slabs_with`] and [`dressed`].
pub fn built(outline: &[Shape], depth: i32, x: &Extras) -> Result<Vec<SlabSpec>, String> {
    let s = dressed(
        slabs_walled(outline, depth, x.overlap.unwrap_or(OVERLAP), x.wall())?,
        x,
    )?;
    edged(s, outline, x)
}

/// `slabs` with `x`'s chamfer on the outer edge of the frame round
/// `outline`, if it has one.
fn edged(slabs: Vec<SlabSpec>, outline: &[Shape], x: &Extras) -> Result<Vec<SlabSpec>, String> {
    if x.chamfer == 0 {
        return Ok(slabs);
    }
    let outer = offset(outline, FIT + x.wall(), TOL).map_err(|e| e.to_string())?;
    chamfered(slabs, &outer, x.chamfer)
}

/// `slabs` (bottom up, the front face at z 0) with the outer edge of the
/// front face chamfered `c` µm at 45°: below `c`, the slabs are split
/// into [`CHAMFER_STEP`] layers, each kept inside `outer` (the frame's
/// outside) inset by `c` less the layer's middle height. A printer
/// slices each layer at its middle, so the print has the even 45° face;
/// face down, it's an overhang no steeper than 45° and needs no support.
/// Everything inside the outer edge (window, relief, rabbet) is kept.
///
/// # Errors
/// When `c` is outside [`CHAMFER_RANGE`] or a boolean fails.
pub fn chamfered(slabs: Vec<SlabSpec>, outer: &[Shape], c: i32) -> Result<Vec<SlabSpec>, String> {
    if !CHAMFER_RANGE.contains(&c) {
        return Err(format!("a frame's chamfer must be 0.4–3 mm, not {c} µm"));
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let mut out =
        Vec::with_capacity(slabs.len() + 2 * usize::try_from(c / CHAMFER_STEP).unwrap_or(0));
    for s in slabs {
        if s.z0 >= c {
            out.push(s);
            continue;
        }
        let mut bounds = vec![s.z0];
        let mut z = (s.z0 / CHAMFER_STEP + 1) * CHAMFER_STEP;
        while z < s.z1.min(c) {
            bounds.push(z);
            z += CHAMFER_STEP;
        }
        if c < s.z1 && bounds.last() != Some(&c) {
            bounds.push(c);
        }
        bounds.push(s.z1);
        for w in bounds.windows(2) {
            let (a, b) = (w[0], w[1]);
            let shapes = if a < c {
                let inset = c - (a + b) / 2;
                let edge = offset(outer, -inset, TOL).map_err(e)?;
                boolean(&s.shapes, &edge, Bool::Intersect).map_err(e)?
            } else {
                s.shapes.clone()
            };
            if !shapes.is_empty() {
                out.push(SlabSpec {
                    shapes,
                    z0: a,
                    z1: b,
                });
            }
        }
    }
    Ok(out)
}

/// `whole` with `x`'s notches and pockets.
///
/// # Errors
/// As [`notched`] and [`pocketed`].
pub fn dressed(whole: Vec<SlabSpec>, x: &Extras) -> Result<Vec<SlabSpec>, String> {
    let mut s = padded(notched(whole, &x.notches)?, &x.pads, x.pad_height)?;
    if let Some(c) = &x.channel {
        s = carved(s, &c.rabbet, 0, c.band)?;
        s = carved(s, &c.ring, c.band, c.floor)?;
        s = carved(s, &c.lead, c.floor, i32::MAX)?;
    }
    for (g, z0, z1) in &x.grooves {
        s = carved(s, g, *z0, *z1)?;
    }
    match &x.pockets {
        Some(p) => pocketed(s, p),
        None => Ok(s),
    }
}

/// Where the back panel's screws go into the frame round `outline` (y
/// up, one positive ring round the origin), on the wall's middle line:
/// whole, at 45°, 135°, 225° and 315°; split at `cuts`, in the middle of
/// each piece (two per piece, at its thirds, when there are fewer than 4
/// pieces), clear of the laps.
///
/// # Errors
/// When the offset fails or the outline is empty.
pub fn insert_points(outline: &[Shape], cuts: Option<&[f64]>) -> Result<Vec<Point>, String> {
    insert_points_clear(outline, cuts, &[], WALL)
}

/// How near an insert pocket's centre may come to a comb notch's, µm:
/// half a notch across its diagonal, half the widest pocket, and 1 mm of
/// wall between.
pub const POCKET_CLEAR: i32 = 7_000;

/// [`insert_points`] in walls `wall` µm thick, each moved along the wall, a
/// degree at a time either way, until it is [`POCKET_CLEAR`] from every
/// point of `avoid` (the comb notches' centres).
///
/// # Errors
/// As [`insert_points`], and when a point can't be moved clear within 30°.
pub fn insert_points_clear(
    outline: &[Shape],
    cuts: Option<&[f64]>,
    avoid: &[Point],
    wall: i32,
) -> Result<Vec<Point>, String> {
    use core::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
    let middle = offset(outline, FIT + wall / 2, TOL).map_err(|e| e.to_string())?;
    let ring = middle
        .first()
        .and_then(|s| s.first())
        .ok_or("the outline is empty")?;
    let angles: Vec<f64> = match cuts {
        None | Some([] | [_]) => (0..4)
            .map(|k| FRAC_PI_4 + FRAC_PI_2 * f64::from(k))
            .collect(),
        Some(c) => {
            let per = if c.len() < 4 { 2 } else { 1 };
            (0..c.len())
                .flat_map(|i| {
                    let a = c[i];
                    let b = c.get(i + 1).copied().unwrap_or(c[0] + TAU);
                    (1..=per).map(move |j| a + (b - a) * f64::from(j) / f64::from(per + 1))
                })
                .collect()
        }
    };
    let clear = |p: Point| {
        avoid.iter().all(|q| {
            libm::hypot(f64::from(p.x - q.x), f64::from(p.y - q.y)) >= f64::from(POCKET_CLEAR)
        })
    };
    angles
        .into_iter()
        .map(|a| {
            (0..=60)
                .map(|k| {
                    // 0, +1°, −1°, +2°, …
                    let step = f64::from((k + 1) / 2) * if k % 2 == 1 { 1.0 } else { -1.0 };
                    let b = a + step.to_radians();
                    at(reach(ring, b), b)
                })
                .find(|&p| clear(p))
                .ok_or_else(|| "no room in the wall for an insert pocket beside a comb".to_owned())
        })
        .collect()
}

/// The frame's footprint across, µm, for an outline `size` across.
#[must_use]
pub const fn across(size: i32) -> i32 {
    across_walled(size, WALL)
}

/// [`across`] with walls `wall` µm thick.
#[must_use]
pub const fn across_walled(size: i32, wall: i32) -> i32 {
    size + 2 * (FIT + wall)
}

/// One piece of a [`split`] frame.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Its slabs, bottom up, where it is in the frame (for the print
    /// check).
    pub slabs: Vec<SlabSpec>,
    /// Its solid, turned by `turn` to lie along x.
    pub solid: Solid,
    /// How far it was turned from its place in the frame, radians
    /// (anticlockwise).
    pub turn: f64,
    /// Its footprint on the plate, turned with the solid (for packing).
    pub footprint: Vec<Shape>,
}

/// `p` turned by the angle whose cosine and sine are `c` and `s`, to the
/// µm.
#[expect(
    clippy::cast_possible_truncation,
    reason = "µm within the working range"
)]
fn turn_by(p: (i32, i32), c: f64, s: f64) -> (i32, i32) {
    let (x, y) = (f64::from(p.0), f64::from(p.1));
    (
        libm::round(x * c - y * s) as i32,
        libm::round(x * s + y * c) as i32,
    )
}

/// The distance from the origin to `ring` along angle `a` (radians), µm:
/// the farthest crossing.
#[must_use]
pub fn reach(ring: &[Point], a: f64) -> f64 {
    let (dx, dy) = (libm::cos(a), libm::sin(a));
    let mut best = 0.0_f64;
    for k in 0..ring.len() {
        let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        let (ex, ey) = (f64::from(q.x) - px, f64::from(q.y) - py);
        // Solve t·d = p + u·e for t ≥ 0, u in [0, 1].
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = (px * ey - py * ex) / den;
        let u = (px * dy - py * dx) / den;
        if t >= 0.0 && (0.0..=1.0).contains(&u) {
            best = best.max(t);
        }
    }
    best
}

/// A place on the wall's middle line: the point and the outward normal
/// there (unit).
#[derive(Clone, Copy, Debug)]
struct Station {
    p: (f64, f64),
    n: (f64, f64),
}

impl Station {
    fn angle(self) -> f64 {
        libm::atan2(self.p.1, self.p.0)
    }
}

/// The place `along` µm on round `ring` (anticlockwise) from where the
/// ray at angle `a` (radians) leaves it.
fn station(ring: &[Point], a: f64, along: f64) -> Station {
    let len = ring.len();
    let f = |k: usize| (f64::from(ring[k % len].x), f64::from(ring[k % len].y));
    let (dx, dy) = (libm::cos(a), libm::sin(a));
    // The edge the ray leaves by, and how far along it.
    let mut hit = (0, 0.0, -1.0);
    for k in 0..len {
        let ((px, py), (qx, qy)) = (f(k), f(k + 1));
        let (ex, ey) = (qx - px, qy - py);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = (px * ey - py * ex) / den;
        let u = (px * dy - py * dx) / den;
        if t >= 0.0 && (0.0..=1.0).contains(&u) && t > hit.2 {
            hit = (k, u, t);
        }
    }
    let (mut k, mut u, mut left) = (hit.0, hit.1, along);
    for _ in 0..=len {
        let ((px, py), (qx, qy)) = (f(k), f(k + 1));
        let l = libm::hypot(qx - px, qy - py);
        let rest = l * (1.0 - u);
        if l > 0.0 && left <= rest {
            let t = u + left / l;
            let (ex, ey) = ((qx - px) / l, (qy - py) / l);
            return Station {
                p: (px + (qx - px) * t, py + (qy - py) * t),
                n: (ey, -ex),
            };
        }
        left -= rest;
        k += 1;
        u = 0.0;
    }
    Station {
        p: f(hit.0),
        n: (dx, dy),
    }
}

/// The region from station `a` round to station `b` (anticlockwise),
/// bounded at each by the line square to the wall there, reaching `far`.
fn region(a: Station, b: Station, far: f64, wall: i32, overlap: i32) -> Shape {
    use core::f64::consts::{PI, TAU};
    // Past the window inside and the walls outside.
    let inside = f64::from(FIT + wall / 2 + overlap + 3_000);
    let outside = f64::from(wall / 2 + 3_000);
    let pt = |s: Station, d: f64| (s.p.0 + s.n.0 * d, s.p.1 + s.n.1 * d);
    let (a_out, b_out) = (pt(a, outside), pt(b, outside));
    let aa = libm::atan2(a_out.1, a_out.0);
    let mut bb = libm::atan2(b_out.1, b_out.0);
    while bb <= aa {
        bb += TAU;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "µm within the working range"
    )]
    let ip = |(x, y): (f64, f64)| Point::new(libm::round(x) as i32, libm::round(y) as i32);
    let mut ring = vec![Point::new(0, 0), ip(pt(a, -inside)), ip(a_out)];
    let steps = libm::ceil((bb - aa) / (PI / 16.0)).max(1.0);
    #[expect(clippy::cast_possible_truncation, reason = "at most 32 steps")]
    #[expect(clippy::cast_sign_loss, reason = "positive")]
    let n = steps as u32;
    for k in 0..=n {
        let t = aa + (bb - aa) * f64::from(k) / f64::from(n);
        ring.push(at(far, t.rem_euclid(TAU)));
    }
    ring.extend([ip(b_out), ip(pt(b, -inside))]);
    vec![ring]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "µm within the working range"
)]
fn at(r: f64, a: f64) -> Point {
    Point::new(
        libm::round(r * libm::cos(a)) as i32,
        libm::round(r * libm::sin(a)) as i32,
    )
}

/// A pin hole of diameter `d` centred at `c`: 48 sides, flats on the
/// circle.
fn hole(c: Point, d: i32) -> Shape {
    let n = 48;
    let r = f64::from(d) / 2.0 / libm::cos(core::f64::consts::PI / f64::from(n));
    let ring = (0..n)
        .map(|k| {
            let p = at(r, core::f64::consts::TAU * f64::from(k) / f64::from(n));
            Point::new(p.x + c.x, p.y + c.y)
        })
        .collect();
    vec![ring]
}

/// The frame round `outline` (centred on the origin, y up, one positive
/// ring, round the origin) for a stack `depth` deep, split where the rays
/// at angles `cuts` (radians, increasing, all within one turn) cross the
/// wall, square to it: one piece per span, each from its cut round to the
/// next, turned so its middle points down (−y) and it lies along x.
///
/// # Errors
/// When there are fewer than 2 cuts, they aren't increasing within one
/// turn, two are closer than a lap, `joint` (the clearance, [`JOINT`] by
/// default) is outside [`JOINT_RANGE`], or [`frame`]'s errors.
pub fn split(
    outline: &[Shape],
    depth: i32,
    cuts: &[f64],
    joint: i32,
) -> Result<Vec<Piece>, String> {
    split_with(outline, depth, cuts, joint, &Extras::default())
}

/// [`split`], with `extras`: insert pockets ([`pocketed`]) in the wall's
/// back edge and notches for edge combs ([`notched`]).
///
/// # Errors
/// As [`split`], [`notched`] and [`pocketed`].
pub fn split_with(
    outline: &[Shape],
    depth: i32,
    cuts: &[f64],
    joint: i32,
    extras: &Extras,
) -> Result<Vec<Piece>, String> {
    use core::f64::consts::{FRAC_PI_2, TAU};
    if !JOINT_RANGE.contains(&joint) {
        return Err(format!(
            "a joint clearance must be 0.05–0.5 mm, not {joint} µm"
        ));
    }
    if cuts.len() < 2 {
        return Err("a split frame needs at least 2 cuts".to_owned());
    }
    if cuts.windows(2).any(|w| w[1] <= w[0]) || cuts[cuts.len() - 1] - cuts[0] >= TAU {
        return Err("the cuts must increase within one turn".to_owned());
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let whole = dressed(
        slabs_walled(
            outline,
            depth,
            extras.overlap.unwrap_or(OVERLAP),
            extras.wall(),
        )?,
        extras,
    )?;
    let wall = extras.wall();
    let overlap = extras.overlap.unwrap_or(OVERLAP);
    let middle = offset(outline, FIT + wall / 2, TOL).map_err(e)?;
    let inner = offset(outline, FIT + wall / 2 - joint / 2, TOL).map_err(e)?;
    let outer = offset(outline, FIT + wall / 2 + joint / 2, TOL).map_err(e)?;
    let ring = middle
        .first()
        .and_then(|s| s.first())
        .ok_or("the outline is empty")?
        .clone();
    let far = 4.0
        * outline
            .iter()
            .flatten()
            .flatten()
            .map(|p| libm::hypot(f64::from(p.x), f64::from(p.y)))
            .fold(0.0, f64::max)
        + f64::from(FIT + wall) * 4.0;
    // Each cut's stations along the wall's middle: the cut, the end
    // clearance, the pin, the neighbour's lap end and the lap end.
    let lap = f64::from(LAP);
    let joint = f64::from(joint);
    let stations: Vec<[Station; 5]> = cuts
        .iter()
        .map(|&c| [0.0, joint, lap / 2.0, lap - joint, lap].map(|d| station(&ring, c, d)))
        .collect();
    let n = cuts.len();
    for i in 0..n {
        let next = if i + 1 < n {
            cuts[i + 1]
        } else {
            cuts[0] + TAU
        };
        let mut end = stations[i][4].angle();
        while end < cuts[i] {
            end += TAU;
        }
        if end >= next {
            return Err("two cuts are closer than a lap".to_owned());
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "µm within the working range"
    )]
    let pins: Vec<Shape> = stations
        .iter()
        .map(|s| {
            let p = s[2].p;
            hole(
                Point::new(libm::round(p.0) as i32, libm::round(p.1) as i32),
                PIN_HOLE,
            )
        })
        .collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (c0, here) = (cuts[i], &stations[i]);
        let (c1, next) = if i + 1 < n {
            (cuts[i + 1], &stations[i + 1])
        } else {
            (cuts[0] + TAU, &stations[0])
        };
        // The whole wall from this cut's lap to the next cut; the inner
        // half back to this cut; the outer half on over the next lap,
        // each `JOINT` clear of the neighbour's. Every end is square to
        // the wall.
        let full = region(here[4], next[0], far, wall, overlap);
        let start = boolean(
            &[region(here[1], here[4], far, wall, overlap)],
            &inner,
            Bool::Intersect,
        )
        .map_err(e)?;
        let end = boolean(
            &[region(next[0], next[3], far, wall, overlap)],
            &outer,
            Bool::Difference,
        )
        .map_err(e)?;
        let mut own = boolean(&[full], &start, Bool::Union).map_err(e)?;
        own = boolean(&own, &end, Bool::Union).map_err(e)?;
        // The laps meet the rest along a line at a point rounded to the
        // µm, which can leave a hairline between them: a closing joins
        // them.
        own = offset(&offset(&own, SEAM, TOL).map_err(e)?, -SEAM, TOL).map_err(e)?;
        own = boolean(&own, &pins, Bool::Difference).map_err(e)?;
        let mid = (c0 + c1) / 2.0;
        let turn = -FRAC_PI_2 - mid;
        let mut piece = Vec::with_capacity(3);
        let mut lip = Vec::new();
        for s in &whole[1..] {
            let shapes = boolean(&s.shapes, &own, Bool::Intersect).map_err(e)?;
            if s.z0 < LIP {
                lip.clone_from(&shapes);
            }
            piece.push(SlabSpec {
                shapes,
                z0: s.z0,
                z1: s.z1,
            });
        }
        let relief = crate::comb::RELIEF;
        piece.insert(
            0,
            SlabSpec {
                shapes: offset(&lip, -relief.1, TOL).map_err(e)?,
                z0: 0,
                z1: relief.0,
            },
        );
        let piece = edged(piece, outline, extras)?;
        // Turned after meshing, so rounding the turn can't open the mesh.
        let mut solid = slab_stack(&piece).map_err(|e| e.to_string())?;
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        for v in &mut solid.vertices {
            (v[0], v[1]) = turn_by((v[0], v[1]), c, s);
        }
        let all: Vec<Shape> = piece.iter().flat_map(|s| s.shapes.clone()).collect();
        let footprint: Vec<Shape> = boolean(&all, &[], Bool::Union)
            .map_err(e)?
            .iter()
            .map(|sh| {
                sh.iter()
                    .map(|r| {
                        r.iter()
                            .map(|p| {
                                let q = turn_by((p.x, p.y), c, s);
                                Point::new(q.0, q.1)
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        out.push(Piece {
            slabs: piece,
            solid,
            turn,
            footprint,
        });
    }
    Ok(out)
}

/// One pair of the joint coupon: its clearance, and the two pieces,
/// assembled (µm, y up, z = 0 on the plate).
#[derive(Clone, Debug)]
pub struct JointPair {
    /// The clearance in the laps, µm.
    pub clearance: i32,
    /// The piece keeping the wall's outer half over the lap (y from the
    /// middle up), x from 0.
    pub outer: Solid,
    /// The piece keeping the inner half, with the clearance in hundredths
    /// pressed into its top.
    pub inner: Solid,
}

/// The joint coupon: for each of [`JOINT_STEPS`], a straight stretch of
/// split frame wall, [`WALL`] thick and [`COUPON_HEIGHT`] tall, cut at
/// x = [`COUPON_ARM`] into two pieces joined by the split frame's half-lap
/// and pin hole at that clearance. `text` gives a label's outlines and
/// width (the coupons' Inter, 4 mm capitals).
///
/// # Errors
/// When a label or a boolean or meshing fails.
pub fn joint_coupon(
    text: &dyn Fn(&str) -> crate::hardware::Label,
) -> Result<Vec<JointPair>, String> {
    let e = |e: ll_core::ops::OpError| e.to_string();
    let rect = |x0: i32, y0: i32, x1: i32, y1: i32| -> Shape {
        vec![vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ]]
    };
    let (cut, mid) = (COUPON_ARM, WALL / 2);
    let relief = crate::comb::RELIEF;
    let deboss = crate::hardware::DEBOSS;
    let mut out = Vec::with_capacity(JOINT_STEPS.len());
    for &c in &JOINT_STEPS {
        let pin = hole(Point::new(cut + LAP / 2, mid), PIN_HOLE);
        let outer = boolean(
            &[
                rect(0, 0, cut, WALL),
                rect(cut - 1, mid + c / 2, cut + LAP - c, WALL),
            ],
            &[],
            Bool::Union,
        )
        .map_err(e)?;
        let outer = boolean(&outer, std::slice::from_ref(&pin), Bool::Difference).map_err(e)?;
        let end = cut + LAP + COUPON_ARM;
        let inner = boolean(
            &[
                rect(cut + c, 0, cut + LAP + 1, mid - c / 2),
                rect(cut + LAP, 0, end, WALL),
            ],
            &[],
            Bool::Union,
        )
        .map_err(e)?;
        let inner = boolean(&inner, &[pin], Bool::Difference).map_err(e)?;
        // The clearance in hundredths, in the inner piece's arm.
        let (label, width) = text(&format!("{}", c / 10))?;
        let (lx, ly) = (
            cut + LAP + (COUPON_ARM - width) / 2,
            (WALL - crate::hardware::CAP) / 2,
        );
        let label: Vec<Shape> = label
            .iter()
            .map(|s| {
                s.iter()
                    .map(|r| r.iter().map(|p| Point::new(p.x + lx, p.y + ly)).collect())
                    .collect()
            })
            .collect();
        let pressed = boolean(&inner, &label, Bool::Difference).map_err(e)?;
        let stack = |shapes: Vec<Shape>, top: Option<Vec<Shape>>| -> Result<Solid, String> {
            let mut slabs = vec![
                SlabSpec {
                    shapes: offset(&shapes, -relief.1, TOL).map_err(e)?,
                    z0: 0,
                    z1: relief.0,
                },
                SlabSpec {
                    shapes: shapes.clone(),
                    z0: relief.0,
                    z1: COUPON_HEIGHT - deboss,
                },
            ];
            slabs.push(SlabSpec {
                shapes: top.unwrap_or(shapes),
                z0: COUPON_HEIGHT - deboss,
                z1: COUPON_HEIGHT,
            });
            slab_stack(&slabs).map_err(|e| e.to_string())
        };
        out.push(JointPair {
            clearance: c,
            outer: stack(outer, None)?,
            inner: stack(inner, Some(pressed))?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    #[test]
    fn a_square_frame_has_its_lip_walls_and_depth() {
        let sq = vec![vec![vec![
            Point::new(-50_000, -50_000),
            Point::new(50_000, -50_000),
            Point::new(50_000, 50_000),
            Point::new(-50_000, 50_000),
        ]]];
        let f = frame(&sq, 15_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(f.is_closed());
        let (lo, hi) = f.bounds();
        let r = 50_000 + FIT + WALL;
        assert_eq!((lo[2], hi[2]), (0, LIP + 15_000));
        assert!(
            (lo[0] + r).abs() <= 10 && (hi[0] - r).abs() <= 10,
            "{lo:?} {hi:?}"
        );
        assert_eq!(across(100_000), 2 * r);
        // The window's corner 3 mm inside the outline's, on the lip's top.
        let w = 50_000 - OVERLAP;
        assert!(
            f.vertices
                .iter()
                .any(|v| v[2] == LIP && (v[0] - w).abs() <= 10 && (v[1] - w).abs() <= 10)
        );
        // Volume: the walls' ring × depth plus the lip's, less a little
        // relief (rounded outer corners make it a touch less).
        let side = |s: i64| s * s;
        let ring = side(2 * i64::from(r)) - side(2 * i64::from(50_000 + FIT));
        let lip = side(2 * i64::from(r)) - side(2 * i64::from(50_000 - OVERLAP));
        let want = i128::from(ring) * 15_000 + i128::from(lip) * i128::from(LIP);
        let got = f.volume6() / 6;
        assert!(got < want && got > want * 98 / 100, "{got} vs {want}");
        assert!(frame(&sq, 0).is_err());
    }

    fn circle(r: i32) -> Shape {
        vec![
            (0..720)
                .map(|k| super::at(f64::from(r), core::f64::consts::TAU * f64::from(k) / 720.0))
                .collect(),
        ]
    }

    #[test]
    fn a_chamfer_bevels_the_front_faces_outer_edge_at_45_degrees() {
        let r = 100_000;
        let outline = vec![circle(r)];
        let chamfer = 1_000;
        let x = Extras {
            chamfer,
            ..Extras::default()
        };
        let square = built(&outline, 12_000, &Extras::default()).unwrap();
        let bevelled = built(&outline, 12_000, &x).unwrap();
        // Each layer below the chamfer reaches out to the frame's outside
        // less the chamfer left at its middle height; above it, all the way.
        let outside = f64::from(r + FIT + WALL);
        let reach = |s: &SlabSpec| {
            s.shapes
                .iter()
                .flatten()
                .flatten()
                .map(|p| libm::hypot(f64::from(p.x), f64::from(p.y)))
                .fold(0.0, f64::max)
        };
        let low: Vec<&SlabSpec> = bevelled.iter().filter(|s| s.z0 < chamfer).collect();
        assert!(low.len() >= 5, "{}", low.len());
        for s in &low {
            assert!(s.z1 - s.z0 <= CHAMFER_STEP, "{} {}", s.z0, s.z1);
            let want = outside - f64::from(chamfer) + f64::from(s.z0 + s.z1) / 2.0;
            assert!(
                (reach(s) - want).abs() < 30.0,
                "{} {} {want}",
                s.z0,
                reach(s)
            );
        }
        for s in bevelled.iter().filter(|s| s.z0 >= chamfer) {
            assert!((reach(s) - outside).abs() < 30.0);
        }
        // The window is untouched, the frame still meshes, and it lost
        // the bevel's triangle of material all round: 2πR × c²/2.
        let a = slab_stack(&square).unwrap();
        let b = slab_stack(&bevelled).unwrap();
        assert!(b.is_watertight());
        let lost = (a.volume6() - b.volume6()) as f64 / 6.0;
        let want = core::f64::consts::TAU * outside * f64::from(chamfer * chamfer) / 2.0;
        assert!((lost / want - 1.0).abs() < 0.08, "{lost} vs {want}");
        // Out of range: refused.
        let bad = Extras {
            chamfer: 5_000,
            ..Extras::default()
        };
        assert!(built(&outline, 12_000, &bad).is_err());
    }

    #[test]
    fn a_split_frames_pieces_are_chamfered_like_the_whole() {
        let outline = vec![circle(150_000)];
        let x = Extras {
            chamfer: 1_000,
            ..Extras::default()
        };
        let cuts = [0.3, 0.3 + core::f64::consts::FRAC_PI_2 * 2.0];
        let plain = split_with(&outline, 12_000, &cuts, JOINT, &Extras::default()).unwrap();
        let bevelled = split_with(&outline, 12_000, &cuts, JOINT, &x).unwrap();
        let whole_lost = slab_stack(&built(&outline, 12_000, &Extras::default()).unwrap())
            .unwrap()
            .volume6()
            - slab_stack(&built(&outline, 12_000, &x).unwrap())
                .unwrap()
                .volume6();
        let mut lost = 0;
        for (p, q) in plain.iter().zip(&bevelled) {
            assert!(q.solid.is_watertight());
            lost += p.solid.volume6() - q.solid.volume6();
        }
        // The pieces lose what the whole frame loses, to within the laps'
        // end clearances.
        let (lost, whole) = (lost as f64, whole_lost as f64);
        assert!((lost / whole - 1.0).abs() < 0.02, "{lost} vs {whole}");
    }

    #[test]
    fn a_split_frame_is_the_whole_frame_in_closed_pieces_with_laps_and_pins() {
        use core::f64::consts::FRAC_PI_2;
        let outline = vec![circle(150_000)];
        let whole = frame(&outline, 12_000).unwrap();
        let cuts = [
            0.3,
            0.3 + FRAC_PI_2,
            0.3 + 2.0 * FRAC_PI_2,
            0.3 + 3.0 * FRAC_PI_2,
        ];
        let pieces = split(&outline, 12_000, &cuts, JOINT).unwrap();
        assert_eq!(pieces.len(), 4);
        let mut volume = 0;
        for p in &pieces {
            assert!(p.solid.is_closed());
            let (lo, hi) = p.solid.bounds();
            assert_eq!((lo[2], hi[2]), (0, LIP + 12_000));
            // Turned to lie along x: wider than deep, and each fits the
            // X2D's bed where the whole doesn't.
            assert!(hi[0] - lo[0] > hi[1] - lo[1], "{lo:?} {hi:?}");
            assert!(hi[0] - lo[0] <= 246_000, "{lo:?} {hi:?}");
            volume += p.solid.volume6() / 6;
        }
        let (lo, hi) = whole.bounds();
        assert!(hi[0] - lo[0] > 246_000);
        // The pieces make the whole, less 4 pin holes.
        let pin = core::f64::consts::PI * (f64::from(PIN_HOLE) / 2.0) * (f64::from(PIN_HOLE) / 2.0);
        #[expect(clippy::cast_possible_truncation, reason = "a volume in µm³")]
        let pins = (4.0 * pin * f64::from(LIP + 12_000)) as i128;
        // The joints' clearances take a little more.
        let want = whole.volume6() / 6 - pins;
        assert!(
            volume < want && volume > want * 99 / 100,
            "{volume} vs {want}"
        );
        // The first piece's laps: the inner half of the wall at its own
        // cut, the outer half past the next, each with half a pin hole.
        let walls = &pieces[0].slabs[2].shapes;
        let r_in = 150_000 + FIT;
        let r_mid = r_in + WALL / 2;
        let probe = |r: i32, a: f64| {
            let p = at(f64::from(r), a);
            boolean(walls, &[hole(p, 200)], Bool::Intersect)
                .map(|x| !x.is_empty())
                .unwrap()
        };
        let past = |c: f64, d: i32| c + f64::from(d) / f64::from(r_mid);
        assert!(probe(r_in + WALL / 4, past(cuts[0], LAP / 4)));
        // The clearance: none of the outer half where the last piece's
        // lap goes, none of the wall just at the cut.
        assert!(!probe(r_mid + JOINT, past(cuts[0], LAP / 4)));
        assert!(!probe(r_in + WALL / 4, past(cuts[0], JOINT / 4)));
        assert!(!probe(r_in + 3 * WALL / 4, past(cuts[0], LAP / 4)));
        assert!(probe(r_in + 3 * WALL / 4, past(cuts[1], LAP / 4)));
        assert!(!probe(r_in + WALL / 4, past(cuts[1], LAP / 4)));
        assert!(!probe(r_mid, past(cuts[0], LAP / 2)));
        assert!(probe(r_mid, past(cuts[0], LAP + 2_000)));
        assert!(split(&outline, 12_000, &[0.0], JOINT).is_err());
        assert!(split(&outline, 12_000, &[0.0, 0.05], JOINT).is_err());
    }

    #[test]
    fn the_joint_coupon_pairs_lap_at_their_clearances() {
        // A plain bar for every label: the label's place doesn't matter.
        let text = |s: &str| {
            let w = 2_000 * i32::try_from(s.len()).unwrap_or(1);
            Ok((
                vec![vec![vec![
                    Point::new(0, 0),
                    Point::new(w, 0),
                    Point::new(w, 4_000),
                    Point::new(0, 4_000),
                ]]],
                w,
            ))
        };
        let pairs = joint_coupon(&text).unwrap();
        assert_eq!(pairs.len(), JOINT_STEPS.len());
        for p in &pairs {
            assert!(p.outer.is_closed() && p.inner.is_closed());
            let ((ol, oh), (il, ih)) = (p.outer.bounds(), p.inner.bounds());
            // The outer piece's lap stops `clearance` short of the inner
            // piece's full wall; the inner piece's lap starts `clearance`
            // past the outer piece's.
            assert_eq!(oh[0], COUPON_ARM + LAP - p.clearance);
            assert_eq!(il[0], COUPON_ARM + p.clearance);
            assert_eq!(
                (ol[2], oh[2], il[2], ih[2]),
                (0, COUPON_HEIGHT, 0, COUPON_HEIGHT)
            );
            assert_eq!((ol[1], oh[1], il[1], ih[1]), (0, WALL, 0, WALL));
        }
    }

    #[test]
    fn insert_pockets_sink_into_the_back_edge_on_the_wall_middle() {
        let r = 100_000.0_f64;
        let circle: Vec<Point> = (0..256)
            .map(|k| at(r, core::f64::consts::TAU * f64::from(k) / 256.0))
            .collect();
        let outline = vec![vec![circle]];
        // Whole: 4 at 45° steps, on the wall's middle line.
        let at4 = insert_points(&outline, None).unwrap();
        assert_eq!(at4.len(), 4);
        let mid = r + f64::from(FIT + WALL / 2);
        for p in &at4 {
            let d = libm::hypot(f64::from(p.x), f64::from(p.y));
            assert!((d - mid).abs() < 50.0, "{p:?} {d}");
            assert!(p.x != 0 && p.y != 0);
        }
        let pockets = Pockets {
            at: at4,
            hole: INSERT_HOLE,
        };
        let depth = 21_000;
        let plain = slab_stack(&slabs(&outline, depth).unwrap()).unwrap();
        let with = pocketed(slabs(&outline, depth).unwrap(), &pockets).unwrap();
        let top = LIP + depth;
        assert_eq!(
            with.last().map(|s| (s.z0, s.z1)),
            Some((top - INSERT_DEPTH, top))
        );
        let solid = slab_stack(&with).unwrap();
        assert!(solid.is_closed());
        // Each pocket takes π r² × depth (a 48-gon round the circle: a
        // touch more).
        #[expect(clippy::cast_precision_loss, reason = "µm³, far within f64's 2^53")]
        let taken = (plain.volume6() - solid.volume6()) as f64 / 6.0;
        let one = core::f64::consts::PI * 2_000.0 * 2_000.0 * f64::from(INSERT_DEPTH);
        assert!((taken / (4.0 * one) - 1.0).abs() < 0.01, "{taken}");
        // Too shallow, or a hole off the coupon's range: refused.
        assert!(pocketed(slabs(&outline, INSERT_MIN_DEPTH - 1).unwrap(), &pockets).is_err());
        assert!(pocketed(slabs(&outline, INSERT_MIN_DEPTH).unwrap(), &pockets).is_ok());
        let wide = Pockets {
            hole: 5_000,
            ..pockets.clone()
        };
        assert!(pocketed(slabs(&outline, depth).unwrap(), &wide).is_err());
        // Split in 3: two per piece, at its thirds, each piece closed with
        // its two pockets.
        let cuts = [0.3, 0.3 + 2.1, 0.3 + 4.2];
        let at6 = insert_points(&outline, Some(&cuts)).unwrap();
        assert_eq!(at6.len(), 6);
        let p6 = Pockets {
            at: at6,
            hole: INSERT_HOLE,
        };
        let pieces = split_with(
            &outline,
            depth,
            &cuts,
            JOINT,
            &Extras {
                pockets: Some(p6),
                ..Extras::default()
            },
        )
        .unwrap();
        let bare = split(&outline, depth, &cuts, JOINT).unwrap();
        for (a, b) in pieces.iter().zip(&bare) {
            assert!(a.solid.is_closed());
            #[expect(clippy::cast_precision_loss, reason = "µm³, far within f64's 2^53")]
            let taken = (b.solid.volume6() - a.solid.volume6()) as f64 / 6.0;
            assert!((taken / (2.0 * one) - 1.0).abs() < 0.01, "{taken}");
        }
    }

    #[test]
    fn comb_notches_go_through_the_walls_and_leave_the_lip() {
        let r = 100_000.0_f64;
        let circle: Vec<Point> = (0..256)
            .map(|k| at(r, core::f64::consts::TAU * f64::from(k) / 256.0))
            .collect();
        let outline = vec![vec![circle]];
        // A notch on +x: from inside the outline to 5.2 mm out, 5.4 mm wide.
        let (x0, x1, w) = (95_000, 105_200, 2_700);
        let notch: Shape = vec![vec![
            Point::new(x0, -w),
            Point::new(x1, -w),
            Point::new(x1, w),
            Point::new(x0, w),
        ]];
        let depth = 21_000;
        let plain = slabs(&outline, depth).unwrap();
        let with = notched(plain.clone(), std::slice::from_ref(&notch)).unwrap();
        // The relief and lip are untouched; the walls lose the notch.
        assert_eq!(with[0], plain[0]);
        assert_eq!(with[1], plain[1]);
        let walls = |v: &[SlabSpec]| ll_core::ops::total_area2(&v[2].shapes);
        let taken = walls(&plain) - walls(&with);
        // The notch over the walls: (x1 − (r + FIT)) × 2w, less the sliver
        // the circle's curve leaves (under 1%).
        let want = 2 * i64::from(x1 - 100_000 - FIT) * i64::from(2 * w);
        #[expect(clippy::cast_precision_loss, reason = "a test estimate")]
        let ratio = taken as f64 / want as f64;
        assert!((ratio - 1.0).abs() < 0.01, "{taken} vs {want}");
        let solid = slab_stack(&with).unwrap();
        assert!(solid.is_closed());
        // Insert pockets move off the notch: at 0° it would sit on it.
        let centre = Point::new((x0 + x1) / 2, 0);
        let at = insert_points_clear(&outline, None, &[centre], WALL).unwrap();
        assert_eq!(at, insert_points(&outline, None).unwrap());
        let cuts = [0.0, core::f64::consts::PI];
        let near = insert_points_clear(&outline, Some(&cuts), &[], WALL).unwrap();
        let moved = insert_points_clear(&outline, Some(&cuts), &[near[0]], WALL).unwrap();
        let d = libm::hypot(
            f64::from(moved[0].x - near[0].x),
            f64::from(moved[0].y - near[0].y),
        );
        // The first moves just far enough (whole degrees, 100 mm out), the
        // rest stay.
        assert!(
            d >= f64::from(POCKET_CLEAR) && d < f64::from(POCKET_CLEAR) + 2_000.0,
            "{d}"
        );
        assert_eq!(moved[1..], near[1..]);
    }
}
