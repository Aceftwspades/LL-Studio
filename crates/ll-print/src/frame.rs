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

/// The walls' thickness, µm (the laser frame's ring width).
pub const WALL: i32 = 8_000;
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
    if !(1_000..=250_000).contains(&depth) {
        return Err(format!("a frame must be 1–250 mm deep, not {depth} µm"));
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let outer = offset(outline, FIT + WALL, TOL).map_err(e)?;
    let slot = offset(outline, FIT, TOL).map_err(e)?;
    let window = offset(outline, -OVERLAP, TOL).map_err(e)?;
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

/// The frame's footprint across, µm, for an outline `size` across.
#[must_use]
pub const fn across(size: i32) -> i32 {
    size + 2 * (FIT + WALL)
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
fn region(a: Station, b: Station, far: f64) -> Shape {
    use core::f64::consts::{PI, TAU};
    // Past the window inside and the walls outside.
    let inside = f64::from(FIT + WALL / 2 + OVERLAP + 3_000);
    let outside = f64::from(WALL / 2 + 3_000);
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
/// turn, two are closer than a lap, or [`frame`]'s errors.
pub fn split(outline: &[Shape], depth: i32, cuts: &[f64]) -> Result<Vec<Piece>, String> {
    use core::f64::consts::{FRAC_PI_2, TAU};
    if cuts.len() < 2 {
        return Err("a split frame needs at least 2 cuts".to_owned());
    }
    if cuts.windows(2).any(|w| w[1] <= w[0]) || cuts[cuts.len() - 1] - cuts[0] >= TAU {
        return Err("the cuts must increase within one turn".to_owned());
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let whole = slabs(outline, depth)?;
    let middle = offset(outline, FIT + WALL / 2, TOL).map_err(e)?;
    let inner = offset(outline, FIT + WALL / 2 - JOINT / 2, TOL).map_err(e)?;
    let outer = offset(outline, FIT + WALL / 2 + JOINT / 2, TOL).map_err(e)?;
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
        + f64::from(FIT + WALL) * 4.0;
    // Each cut's stations along the wall's middle: the cut, the end
    // clearance, the pin, the neighbour's lap end and the lap end.
    let lap = f64::from(LAP);
    let joint = f64::from(JOINT);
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
        let full = region(here[4], next[0], far);
        let start =
            boolean(&[region(here[1], here[4], far)], &inner, Bool::Intersect).map_err(e)?;
        let end = boolean(&[region(next[0], next[3], far)], &outer, Bool::Difference).map_err(e)?;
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
        let pieces = split(&outline, 12_000, &cuts).unwrap();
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
        assert!(split(&outline, 12_000, &[0.0]).is_err());
        assert!(split(&outline, 12_000, &[0.0, 0.05]).is_err());
    }
}
