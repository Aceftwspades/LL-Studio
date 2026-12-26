//! **Street maps** (PLAN M7, §4a): a layered map of a place's roads from
//! OpenStreetMap data (read by `ll_io::osm`), as layers drawn for the
//! bring-your-own path ([`crate::byo`]), which gives it its frame, checks
//! and every make option.
//!
//! - **Projection:** equirectangular about the centre (north up), scaled
//!   so the map's radius in metres reaches the window's edge.
//! - **Roads** are bands of wood, never thinner than a wall: main roads two
//!   walls wide, other through roads one and a half, streets one. Each road
//!   is first simplified to [`SIMPLIFY`] on the piece (generalisation);
//!   service roads are left off a map over [`SERVICE_MAX_M`] across.
//! - **Cut clean:** a road end stopping closer than a gap and a wall to
//!   another road is extended to join it (it reads as a junction). The
//!   bands are closed by half a gap (a block narrower than a gap stays wood,
//!   a block's sharp corners are rounded) and opened by the wood's
//!   grain-aware width rule, by turns until stable, with a ring of frame;
//!   a gap the validator would still find narrow is filled with a disc of
//!   wood joining the two sides; road pieces the crop leaves loose (not
//!   reaching the frame) are left off.
//! - **Dead ends that hold** (PLAN §6.3's neck rule, [`ll_core::hold`]): what
//!   hangs by one road is held by that road alone. Where it reaches farther
//!   than a wall holds, the road is as much wider, tapering toward the end.
//!   Never a bar on land: on a map that would be a street that isn't there.
//!   But where a street goes on from a road's end that isn't on the layer,
//!   it comes forward to hold it (`onward.rs`).
//! - **Water** is cut through the back plate, a wall clear of the frame, so
//!   that stays whole: lakes, docks and wide rivers with their islands, the
//!   sea on the wet side of its coast ([`crate::shore`]), and rivers and
//!   canals mapped as lines, two gaps wide. It's [`settled`] as the roads
//!   are: water narrower than a gap is filled, and land between waters too
//!   thin to cut goes or grows to a wall. A shore that would put most of the
//!   roads under water has a part missing in the file: it's left out.
//! - **Land that's loose** beside a river or in the sea is tied back by the
//!   bridger (`byo::Opts::bridge`), its bars hidden behind the roads in front
//!   where they can be. An islet that goes less than half as far as its bar
//!   isn't worth it, unless a road leads there.
//! - **Roads over the water** are the ones that do get bars: an island's town
//!   that no bridge joins to the frame, or one bridge alone, and long piers.
//!   They run across the water, and stand behind each other on every layer,
//!   the back plate's too.
//! - **Layers**, back first: the back plate, then all the roads, then the
//!   wider classes alone, so that each stands proud of the finer ones. Which
//!   classes a layer leaves off depends on the place ([`deal`]): through
//!   roads go to the front, and as much as can be shows of the layer that
//!   shows least. A layer that would hardly show isn't made.

use crate::byo::{Bridge, DrawnLayer};
use crate::shore;
use ll_core::bridge::{bridge_holes, tapered};
use ll_core::geom::Point;
use ll_core::hold::{Hold, neck};
use ll_core::ops::{Bool, OpError, Shape, boolean, even_odd, offset, total_area2};
use ll_model::geo::{Line, Road, Water};
use ll_model::words::count;

mod names;
mod onward;
pub use names::{Names, Stroke, Which, street_names};
use onward::{Forward, Stretch};

/// Roads are simplified to this on the piece, µm.
pub const SIMPLIFY: f64 = 200.0;

/// Service roads are left off a map wider than this, metres.
pub const SERVICE_MAX_M: f64 = 2_000.0;

/// How far off the window roads and water still matter, µm: half the widest
/// river, and how far a road's end reaches for another.
const BEYOND: f64 = 15_000.0;

/// Roads that reach nothing else on the map are tied on when they go farther
/// than this, µm: a town, not a lane or two.
const LEAST_TOWN: f64 = 25_000.0;

/// And, on land, when they're this much of all the roads there, in
/// thousandths. (An island's are, however few.)
const MUCH_OF_THEM: i64 = 100;

/// A shore that would put more of the roads under water than this has a part
/// missing. (Long bridges are roads over water too.)
const DROWNED: f64 = 0.6;

/// What has to show of a road layer past those in front of it, for it to be
/// worth its sheet: this much of the window, in thousandths. (A little over
/// what the check asks for, `pipeline::REVEAL_LEAST_PPM`: the roads aren't
/// tidied yet when it's worked out.)
const LEAST_SEEN: i64 = 11;

/// And this much of the layer's own roads, in thousandths.
const LEAST_OF_IT: i64 = 120;

/// A place on the piece, µm from its middle, y down.
type P = (f64, f64);

/// How a map is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    /// The piece: `w` across, `h` high (0 for a circle `w` across), µm.
    pub w: i32,
    /// See `w`.
    pub h: i32,
    /// The solid frame round the window, µm.
    pub rim: i32,
    /// The map's centre (lat, lon) degrees.
    pub centre: (f64, f64),
    /// Metres from the centre to the window's nearer edge.
    pub radius_m: f64,
    /// Layers, 2–4 (a back plate and up to 3 of roads).
    pub layers: u32,
    /// The wood's wall and minimum gap, µm.
    pub wall: i32,
    /// See `wall`.
    pub min_gap: i32,
    /// The wood's width rule (minimum width and grain).
    pub grain: ll_gen::family::Grain,
}

/// A map's layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// Each one's name and lines, back first.
    pub layers: Vec<DrawnLayer>,
    /// Which of them have wood to tie on with bars.
    pub bridge: Bridge,
    /// What was assumed, in words.
    pub notes: Vec<String>,
}

/// Points along `line` (µm) no further than `tol` from it
/// (Douglas–Peucker). One that ends where it begins still does, and keeps
/// what lies farthest from there, so it goes round what it did.
fn simplify(line: &[P], tol: f64) -> Vec<P> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut stack = vec![(0, line.len() - 1)];
    if line.first() == line.last() {
        let off = |k: &usize| libm::hypot(line[*k].0 - line[0].0, line[*k].1 - line[0].1);
        let far = (1..line.len() - 1).max_by(|a, b| off(a).total_cmp(&off(b)));
        if let Some(k) = far {
            keep[k] = true;
            stack = vec![(0, k), (k, line.len() - 1)];
        }
    }
    while let Some((a, b)) = stack.pop() {
        let (p, q) = (line[a], line[b]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let len = libm::hypot(dx, dy).max(1e-9);
        let mut best = (0.0, a);
        for (k, r) in line.iter().enumerate().take(b).skip(a + 1) {
            let d = ((r.0 - p.0) * dy - (r.1 - p.1) * dx).abs() / len;
            if d > best.0 {
                best = (d, k);
            }
        }
        if best.0 > tol {
            keep[best.1] = true;
            stack.push((a, best.1));
            stack.push((best.1, b));
        }
    }
    line.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

/// A band `w` wide along `line`: a rectangle per segment and a 12-gon at
/// each point (round joins).
fn band(line: &[P], w: f64) -> Vec<Shape> {
    let at = line.iter().map(|&p| (p, w / 2.0));
    tapered(&at.collect::<Vec<_>>())
}

/// `line` with points on it no farther apart than `step`, µm.
fn divided(line: &[P], step: f64) -> Vec<P> {
    let mut out: Vec<P> = line.first().copied().into_iter().collect();
    for s in line.windows(2) {
        let (p, q) = (s[0], s[1]);
        let n = (libm::hypot(q.0 - p.0, q.1 - p.1) / step).ceil().max(1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a road's length in steps"
        )]
        let n = n as u32;
        out.extend((1..=n).map(|k| {
            let t = f64::from(k) / f64::from(n);
            (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))
        }));
    }
    out
}

/// The nearest point to `p` on the segment `a`–`b`.
fn nearest(p: P, a: P, b: P) -> P {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx, a.1 + t * dy)
}

/// What joins road ends that stop closer than a gap and a wall (band edge to
/// band edge) to another road, without touching it, to its centre line: a
/// gap that narrow can't be cut clean, and on a map it reads as a junction.
fn joins(lines: &[(Road, Vec<P>)], map: &Map) -> Vec<(Road, Vec<P>)> {
    let clear = f64::from(map.min_gap + map.wall);
    // Where the lines are, for those far off to be passed over.
    let around = |l: &[P]| {
        let low = |(a, b): P, p: &P| (a.min(p.0), b.min(p.1));
        let high = |(a, b): P, p: &P| (a.max(p.0), b.max(p.1));
        let (lo, hi) = (f64::MAX, f64::MIN);
        (l.iter().fold((lo, lo), low), l.iter().fold((hi, hi), high))
    };
    let boxes: Vec<(P, P)> = lines.iter().map(|(_, l)| around(l)).collect();
    let mut out = Vec::new();
    for (i, (class, line)) in lines.iter().enumerate() {
        let ends = match line[..] {
            [first, .., last] => [first, last],
            _ => continue,
        };
        for p in ends {
            // How far the nearest road is, and where.
            let mut best: Option<(f64, P)> = None;
            for (j, (other, along)) in lines.iter().enumerate() {
                let half = f64::midpoint(width(*class, map), width(*other, map));
                let (lo, hi) = boxes[j];
                let off = (lo.0 - p.0).max(p.0 - hi.0).max(lo.1 - p.1).max(p.1 - hi.1);
                if i == j || off > half + clear {
                    continue;
                }
                for s in along.windows(2) {
                    let q = nearest(p, s[0], s[1]);
                    let gap = libm::hypot(q.0 - p.0, q.1 - p.1) - half;
                    if best.is_none_or(|(b, _)| gap < b) {
                        best = Some((gap, q));
                    }
                }
            }
            if let Some((_, q)) = best.filter(|(gap, _)| *gap > 0.0 && *gap < clear) {
                out.push((*class, vec![p, q]));
            }
        }
    }
    out
}

/// The outline (and, inset by `by`, a window) as a ring, µm, y down.
fn outline(map: &Map, by: i32) -> Vec<Point> {
    if map.h == 0 {
        let r = f64::from(map.w / 2 - by);
        (0..256)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 256.0;
                pt(r * libm::cos(a), r * libm::sin(a))
            })
            .collect()
    } else {
        let (hw, hh) = (map.w / 2 - by, map.h / 2 - by);
        vec![
            Point::new(-hw, -hh),
            Point::new(hw, -hh),
            Point::new(hw, hh),
            Point::new(-hw, hh),
        ]
    }
}

fn rings(shapes: &[Shape]) -> Vec<Vec<(i32, i32)>> {
    shapes
        .iter()
        .flatten()
        .map(|r| r.iter().map(|p| (p.x, p.y)).collect())
        .collect()
}

/// `wood`, a map's roads or its land with a ring of the frame round them,
/// without its narrowest gaps and thinnest walls: holes narrower than a gap
/// stay wood and their corners are rounded (the wood closed by half a gap),
/// and wood thinner than its width rule is cut back (opened by its grain
/// ellipse), in that order: a street ending a hair short of another would
/// otherwise be joined to it by a thin waist. (The ring is there so that
/// where wood meets the frame isn't an edge.)
fn tidied(wood: &[Shape], map: &Map) -> Result<Vec<Shape>, OpError> {
    let half_gap = map.min_gap / 2 + 20;
    let closed = offset(&offset(wood, half_gap, 10)?, -half_gap, 10)?;
    ll_gen::landscape::open_land(&closed, map.wall, &map.grain, 10)
}

/// `wood`, a map's roads or its land with a ring of the frame round them, so
/// that it cuts clean.
fn settled(wood: &[Shape], map: &Map) -> Result<Vec<Shape>, OpError> {
    finished(&tidied(wood, map)?, map)
}

/// `wood`, which is [`tidied`], with what its two steps leave for each other
/// to do done as well.
fn finished(wood: &[Shape], map: &Map) -> Result<Vec<Shape>, OpError> {
    // A gap still narrower than the wood allows (two road ends a hair
    // apart) is filled: a disc of wood joining them, closed in so it
    // meets the roads smoothly. Checked as the validator will, but a
    // little more strictly, so that nothing on the edge passes here and
    // not there. And where two holes nearly meet, closing them in puts a
    // sliver of wood between them: `settle` makes it a wall.
    let settle = |wood: &[Shape]| ll_gen::tidy::settle(wood, map.wall, map.min_gap, &map.grain, 10);
    let mut cur = settle(wood)?;
    for _ in 0..3 {
        let narrow = ll_core::validate::min_gap(&cur, map.min_gap + 40, 10)?;
        if narrow.is_empty() {
            break;
        }
        let r = f64::from(map.min_gap) + f64::from(map.wall) / 2.0;
        let discs: Vec<Shape> = narrow
            .iter()
            .map(|f| {
                let (x, y) = (f64::from(f.at.x), f64::from(f.at.y));
                let mut round: Vec<Point> = (0..24)
                    .map(|k| {
                        let a = core::f64::consts::TAU * f64::from(k) / 24.0;
                        pt(x + r * libm::cos(a), y + r * libm::sin(a))
                    })
                    .collect();
                if ll_core::flatten::area2(&round) < 0 {
                    round.reverse();
                }
                vec![round]
            })
            .collect();
        cur = settle(&boolean(&cur, &discs, Bool::Union)?)?;
    }
    Ok(cur)
}

/// How many metres a degree goes at the latitude `lat`: north, and east.
#[must_use]
pub fn degree(lat: f64) -> (f64, f64) {
    (110_574.0, 111_320.0 * libm::cos(lat.to_radians()))
}

/// Where a map's places lie on the piece.
struct Onto {
    /// The middle, degrees.
    centre: (f64, f64),
    /// µm on the piece for each metre.
    k: f64,
}

impl Onto {
    fn new(map: &Map) -> Self {
        let half = f64::from(if map.h == 0 { map.w } else { map.w.min(map.h) } / 2 - map.rim);
        Self {
            centre: map.centre,
            k: half / map.radius_m,
        }
    }

    fn line(&self, line: &Line) -> Vec<P> {
        let (lat0, lon0) = self.centre;
        let (north, east) = degree(lat0);
        line.iter()
            .map(|&(lat, lon)| ((lon - lon0) * east * self.k, -(lat - lat0) * north * self.k))
            .collect()
    }
}

/// The `roads` that belong on a map as big as this one and come within
/// `beyond` µm of its window, as they lie on the piece.
fn placed(roads: &[(Road, Line)], map: &Map, beyond: f64) -> impl Iterator<Item = (Road, Vec<P>)> {
    let onto = Onto::new(map);
    let services = 2.0 * map.radius_m <= SERVICE_MAX_M;
    let reach = window_reach(map) + beyond;
    roads
        .iter()
        .filter(move |(r, _)| *r != Road::Service || services)
        .map(move |(r, l)| (*r, onto.line(l)))
        .filter(move |(_, l)| comes_within(l, reach))
}

/// Those roads ([`placed`]), simplified.
fn near(roads: &[(Road, Line)], map: &Map, beyond: f64) -> Vec<(Road, Vec<P>)> {
    placed(roads, map, beyond)
        .map(|(r, l)| (r, simplify(&l, SIMPLIFY)))
        .collect()
}

/// A road on a [`sketch`].
#[derive(Clone, Debug, PartialEq)]
pub struct Sketched {
    /// Its class.
    pub road: Road,
    /// How wide it is, µm.
    pub width: f64,
    /// Its middle line, µm from the middle of the piece.
    pub line: Vec<(f64, f64)>,
}

/// The roads of a map as lines, to look at until it's made: no further than
/// its window reaches, and the widest last.
#[must_use]
pub fn sketch(roads: &[(Road, Line)], map: &Map) -> Vec<Sketched> {
    let reach = window_reach(map);
    if reach <= 0.0 || map.radius_m <= 0.0 {
        return Vec::new();
    }
    let mut lines = near(roads, map, 0.0);
    lines.sort_by_key(|(r, _)| std::cmp::Reverse(*r));
    let mut out = Vec::new();
    for (road, line) in lines {
        let mut end = |line: Vec<P>| {
            if line.len() > 1 {
                let width = width(road, map);
                out.push(Sketched { road, width, line });
            }
        };
        let mut now: Vec<P> = Vec::new();
        for s in line.windows(2) {
            let Some((from, to)) = within(s[0], s[1], reach) else {
                continue;
            };
            let at = |t: f64| {
                let way = |a: f64, b: f64| a + (b - a) * t;
                (way(s[0].0, s[1].0), way(s[0].1, s[1].1))
            };
            // It comes in here, or it starts.
            if from > 0.0 || now.is_empty() {
                now = vec![at(from)];
            }
            now.push(at(to));
            if to < 1.0 {
                end(std::mem::take(&mut now));
            }
        }
        end(now);
    }
    out
}

/// The part of the way from `a` to `b` that's no further than `r` from the
/// middle: from where to where, of 1.
fn within(a: P, b: P, r: f64) -> Option<(f64, f64)> {
    let way = (b.0 - a.0, b.1 - a.1);
    let long = way.0 * way.0 + way.1 * way.1;
    let to_middle = -(a.0 * way.0 + a.1 * way.1);
    let off = a.0 * a.0 + a.1 * a.1 - r * r;
    let square = to_middle * to_middle - long * off;
    if long <= 0.0 || square <= 0.0 {
        return None;
    }
    let half = square.sqrt();
    let from = ((to_middle - half) / long).max(0.0);
    let to = ((to_middle + half) / long).min(1.0);
    (from < to).then_some((from, to))
}

/// Whether `line` comes within `r` of the middle, µm.
fn comes_within(line: &[P], r: f64) -> bool {
    line.windows(2).any(|s| {
        let q = nearest((0.0, 0.0), s[0], s[1]);
        libm::hypot(q.0, q.1) < r
    })
}

/// How far from the middle the window reaches, µm.
fn window_reach(map: &Map) -> f64 {
    let side = |s: i32| f64::from(s / 2 - map.rim);
    if map.h == 0 {
        side(map.w)
    } else {
        libm::hypot(side(map.w), side(map.h))
    }
}

/// Whether `p` is in the window.
fn in_window(p: P, map: &Map) -> bool {
    if map.h == 0 {
        return libm::hypot(p.0, p.1) < window_reach(map);
    }
    let side = |s: i32| f64::from(s / 2 - map.rim);
    p.0.abs() < side(map.w) && p.1.abs() < side(map.h)
}

/// Whether any of `line` is in the window.
fn crosses(line: &[P], map: &Map) -> bool {
    if map.h == 0 {
        return comes_within(line, window_reach(map));
    }
    let side = |s: i32| f64::from(s / 2 - map.rim);
    line.windows(2).any(|s| {
        // The stretch of it that's between both pairs of sides.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (a, b, side) in [(s[0].0, s[1].0, side(map.w)), (s[0].1, s[1].1, side(map.h))] {
            let way = b - a;
            if way == 0.0 {
                if a.abs() >= side {
                    return false;
                }
                continue;
            }
            let (t, u) = ((-side - a) / way, (side - a) / way);
            from = from.max(t.min(u));
            to = to.min(t.max(u));
        }
        from < to
    })
}

/// The water of the map as mapped: areas with their islands, the wet side of
/// every shore, and rivers mapped as lines. `roads` are those near the
/// window. What's worth telling goes into `notes`.
fn mapped_water(
    water: &Water,
    roads: &[(Road, Vec<P>)],
    (onto, map): (&Onto, &Map),
    notes: &mut Vec<String>,
) -> Result<Vec<Shape>, OpError> {
    let reach = window_reach(map) + BEYOND;
    let mut wet: Vec<Shape> = Vec::new();
    for area in &water.areas {
        let lines: Vec<Vec<P>> = area.iter().map(|l| onto.line(l)).collect();
        if !lines.iter().any(|l| comes_within(l, reach)) {
            continue;
        }
        let rings: Vec<Vec<Point>> = lines
            .iter()
            .map(|l| {
                let mut ring: Vec<Point> = simplify(l, SIMPLIFY)
                    .iter()
                    .skip(1)
                    .map(|&(x, y)| pt(x, y))
                    .collect();
                ring.dedup();
                ring
            })
            .filter(|r| r.len() >= 3)
            .collect();
        wet.extend(even_odd(&rings)?);
    }
    let (mut stops, mut drowns) = (false, false);
    let streets: Vec<Vec<P>> = roads.iter().map(|(_, l)| l.clone()).collect();
    for s in &water.shores {
        let on = |lines: &[Line]| -> Vec<Vec<P>> {
            let on = lines.iter().map(|l| simplify(&onto.line(l), SIMPLIFY));
            on.collect()
        };
        let lines = shore::Lines {
            sided: on(&s.sided),
            open: on(&s.open),
        };
        let side = shore::water(&lines, reach, &streets)?;
        if side.under > DROWNED {
            drowns = true;
            continue;
        }
        // (A line there and back is the place itself.)
        stops |= side
            .ends
            .iter()
            .any(|&p| crosses(&[p, (p.0 + 1.0, p.1)], map));
        wet.extend(side.water);
    }
    if stops {
        notes.push(
            "A shore ends on the map, where the file does: its water goes straight on from there"
                .to_owned(),
        );
    }
    if drowns {
        notes.push(
            "The file has only part of a shore, and by that most of the roads would be under water: left out"
                .to_owned(),
        );
    }
    for line in &water.rivers {
        let line = onto.line(line);
        if comes_within(&line, reach) {
            let wide = f64::from(2 * map.min_gap);
            wet.extend(band(&simplify(&line, SIMPLIFY), wide));
        }
    }
    boolean(&wet, &[], Bool::Union)
}

/// A class of road that's on the map.
struct Class {
    road: Road,
    /// Its roads and those of every wider class, in the window and a little
    /// into the frame.
    roads: Vec<Shape>,
    /// How much of the window it takes up beside the wider ones (twice µm²,
    /// as [`total_area2`] has it).
    adds: i64,
}

/// The classes of road there are in the window, the widest first.
fn classes(near: &[(Road, Vec<P>)], framed: &Framed, map: &Map) -> Result<Vec<Class>, OpError> {
    let crossing = near.iter().filter(|(_, l)| crosses(l, map));
    let there: std::collections::BTreeSet<Road> = crossing.map(|(r, _)| *r).collect();
    let mut out: Vec<Class> = Vec::new();
    let mut before = 0;
    for road in there {
        let of_it = near.iter().filter(|(r, _)| *r == road);
        let bands = of_it.flat_map(|(_, line)| band(line, width(road, map)));
        let mut roads = boolean(&bands.collect::<Vec<_>>(), &framed.joining, Bool::Intersect)?;
        if let Some(wider) = out.last() {
            roads = boolean(&roads, &wider.roads, Bool::Union)?;
        }
        let takes = total_area2(&boolean(&roads, &framed.window, Bool::Intersect)?);
        let adds = takes - before;
        before = takes;
        out.push(Class { road, roads, adds });
    }
    Ok(out)
}

/// Which classes of road each road layer gets, back first: every one of
/// `classes` (as [`takes`] has them) on the one at the back, and on each in
/// front the widest of those behind it.
///
/// Of all the ways to do that it's the one with the most layers, up to
/// `most`, that all show ([`LEAST_SEEN`], [`LEAST_OF_IT`]); then one with
/// through roads and rail alone in front; then the one that leaves most to
/// see of the layer that shows least.
fn deal(classes: &[(Road, i64)], window: i64, most: usize) -> Vec<Vec<Road>> {
    let n = classes.len();
    // Bit `k` of `cuts`: a layer ends with class `k`, so the next one behind
    // it begins to show with the class after.
    let ways = (0..1_u32 << n.saturating_sub(1)).map(|cuts| -> Vec<usize> {
        let ends = (1..=n).filter(|&k| k == n || cuts >> (k - 1) & 1 == 1);
        ends.collect()
    });
    let worth = ways.filter(|ends| ends.len() <= most).filter_map(|ends| {
        let (mut from, mut on) = (0, 0);
        let mut seen: Vec<i64> = Vec::new();
        for &end in &ends {
            let shows: i64 = classes[from..end].iter().map(|c| c.1).sum();
            (from, on) = (end, on + shows);
            let least = (LEAST_SEEN * window).max(LEAST_OF_IT * on);
            // (All of them on one layer are worth it, however few.)
            if ends.len() > 1 && 1_000 * shows < least {
                return None;
            }
            seen.push(shows);
        }
        seen.sort_unstable();
        let through = ends
            .first()
            .is_some_and(|&k| classes[k - 1].0 < Road::Street);
        Some(((ends.len(), through, seen), ends))
    });
    let ends = worth.max().map_or_else(Vec::new, |(_, ends)| ends);
    let with = |&k: &usize| classes[..k].iter().map(|c| c.0).collect();
    ends.iter().rev().map(with).collect()
}

/// How wide a street is, and a bar: a hair over a wall, so that [`settled`]
/// leaves it.
fn street(map: &Map) -> i32 {
    map.wall + 100
}

/// How wide a road is, µm.
fn width(road: Road, map: &Map) -> f64 {
    match road {
        Road::Major => 2.0 * f64::from(map.wall),
        Road::Main => 1.5 * f64::from(map.wall),
        Road::Rail | Road::Street | Road::Service => f64::from(street(map)),
    }
}

/// What a map is cut to.
struct Framed {
    /// The piece.
    sheet: Vec<Shape>,
    /// The window.
    window: Vec<Shape>,
    /// The window and a millimetre of the frame, so that roads join it.
    joining: Vec<Shape>,
    /// A ring of the frame round the window.
    ring: Vec<Shape>,
}

impl Framed {
    fn new(map: &Map) -> Result<Self, OpError> {
        let window: Vec<Shape> = vec![vec![outline(map, map.rim)]];
        let round = offset(&window, 2 * (map.wall + map.min_gap), 10)?;
        Ok(Self {
            sheet: vec![vec![outline(map, 0)]],
            joining: vec![vec![outline(map, map.rim - 1_000)]],
            ring: boolean(&round, &window, Bool::Difference)?,
            window,
        })
    }

    /// `roads` in the window, with the ring of frame round them.
    fn laid(&self, roads: &[Shape]) -> Result<Vec<Shape>, OpError> {
        let clipped = boolean(roads, &self.joining, Bool::Intersect)?;
        boolean(&clipped, &self.ring, Bool::Union)
    }

    /// The roads of `wood` that reach the frame, and those that don't.
    fn held(&self, wood: &[Shape]) -> Result<(Vec<Shape>, Vec<Shape>), OpError> {
        let edge = offset(&self.joining, -2_000, 10)?;
        let edge = boolean(&self.joining, &edge, Bool::Difference)?;
        let (mut held, mut loose) = (Vec::new(), Vec::new());
        for piece in boolean(wood, &self.joining, Bool::Intersect)? {
            let on_it = boolean(std::slice::from_ref(&piece), &edge, Bool::Intersect)?;
            if on_it.is_empty() {
                loose.push(piece);
            } else {
                held.push(piece);
            }
        }
        Ok((held, loose))
    }
}

/// A road layer as it's cut.
struct RoadLayer {
    name: &'static str,
    /// Their middle lines.
    lines: Vec<(Road, Vec<P>)>,
    /// Its roads, a little into the frame.
    roads: Vec<Shape>,
    /// Those of them that are loose: an island's, or a town's that has no
    /// road out of the map.
    isles: Vec<Shape>,
}

/// The roads of a layer, laid out.
struct Laid {
    name: &'static str,
    /// Their middle lines.
    lines: Vec<(Road, Vec<P>)>,
    /// How many of those join the end of one to another.
    short: usize,
    /// Their wood, with the ring of the frame, loose pieces and all.
    wood: Vec<Shape>,
}

impl Class {
    /// The layer that has the classes `on`, of which this one is the finest,
    /// of all the roads `near`. If it hasn't got them all, streets come
    /// `forward` to hold what hangs in it, besides those that already have
    /// for the layers in front of it.
    fn laid(
        &self,
        on: &[Road],
        near: &[(Road, Vec<P>)],
        mut forward: Option<&mut Forward>,
        framed: &Framed,
        map: &Map,
    ) -> Result<Laid, OpError> {
        let bands = |of: &[Stretch]| -> Vec<Shape> {
            let of = of.iter();
            of.flat_map(|(r, l)| band(l, width(*r, map))).collect()
        };
        let of_them = near.iter().filter(|(r, _)| on.contains(r));
        let mut lines: Vec<(Road, Vec<P>)> = of_them.cloned().collect();
        let mut more = joins(&lines, map);
        let short = more.len();
        if let Some(forward) = &forward {
            more.extend(forward.beside(on));
        }
        let roads = [&self.roads[..], &bands(&more)].concat();
        lines.extend(more);
        let mut wood = tidied(&framed.laid(&roads)?, map)?;
        // Now it's known how far what hangs by a road reaches.
        let mut held = hangs(&wood, map);
        if let (Some(hold), Some(forward)) = (&held, &mut forward) {
            let streets = forward.bring(on, hold, map);
            if !streets.is_empty() {
                wood = tidied(&framed.laid(&[wood, bands(&streets)].concat())?, map)?;
                held = hangs(&wood, map);
                lines.extend(streets);
            }
        }
        let wide = held.map_or_else(Vec::new, |held| holding(&lines, &held, map));
        if !wide.is_empty() {
            wood = tidied(&framed.laid(&[wood, wide].concat())?, map)?;
        }
        Ok(Laid {
            // By the finest class on it.
            name: match self.road {
                Road::Major => "Motorways",
                Road::Main => "Main roads",
                Road::Rail if on.len() == 1 => "Rail",
                Road::Rail => "Main roads and rail",
                Road::Street => "Streets",
                Road::Service => "All roads",
            },
            lines,
            short,
            wood: finished(&wood, map)?,
        })
    }
}

/// `wet` as holes that cut clean through the back plate, a wall clear of the
/// frame, so that stays whole, and with `bars` across them. What's between
/// them is [`settled`] as the roads are: water narrower than a gap is filled,
/// and land between waters too thin to cut goes or grows to a wall.
fn cut_water(
    wet: &[Shape],
    bars: &[Shape],
    framed: &Framed,
    map: &Map,
) -> Result<Vec<Shape>, OpError> {
    let inside: Vec<Shape> = vec![vec![outline(map, map.rim + map.wall)]];
    let wet = boolean(wet, &inside, Bool::Intersect)?;
    if wet.is_empty() {
        return Ok(wet);
    }
    let whole = boolean(&framed.window, &framed.ring, Bool::Union)?;
    let dry = boolean(&whole, &wet, Bool::Difference)?;
    let dry = settled(&boolean(&dry, bars, Bool::Union)?, map)?;
    let mut wet = boolean(&inside, &dry, Bool::Difference)?;
    wet.retain(|w| total_area2(std::slice::from_ref(w)) / 2 >= ll_gen::web::HOLE_MIN);
    Ok(wet)
}

/// Bars for the loose ones among the `roads` (`isles`), and over the water
/// for what hangs by too little there: a long pier's, say. On land there are
/// none but those that a loose town is held by: they'd be streets that aren't
/// there.
///
/// `water` is `wet` with the strips of land beside it.
fn bars_over(
    (wet, water): (&[Shape], &[Shape]),
    roads: &[Shape],
    isles: &[Shape],
    framed: &Framed,
    map: &Map,
) -> Result<Vec<Shape>, OpError> {
    let area = |a: &[Shape], b: &[Shape]| boolean(a, b, Bool::Intersect).map(|s| total_area2(&s));
    let beside = offset(isles, map.wall, 10)?;
    // The openings between the roads that are water for the most part, and
    // those an island's roads stand in.
    let openings = boolean(&framed.window, roads, Bool::Difference)?;
    let near: Vec<Extent> = wet.iter().chain(&beside).map(|w| extent(&w[0])).collect();
    let mut at_sea: Vec<Shape> = Vec::new();
    for opening in &openings {
        let here = extent(&opening[0]);
        if !near.iter().any(|n| meet(*n, here)) {
            continue;
        }
        let one = std::slice::from_ref(opening);
        if 2 * area(one, wet)? > total_area2(one) || area(one, &beside)? > 0 {
            at_sea.push(opening.clone());
        }
    }
    if at_sea.is_empty() {
        return Ok(Vec::new());
    }
    // The bridger likes a bar best behind a layer's wood, and goes a long way
    // round for it: here that's the water.
    let tied = bridge_holes(
        &framed.sheet,
        &at_sea,
        street(map),
        20,
        ll_gen::web::HOLE_MIN,
        f64::from(map.w.max(map.h)),
        Some((water, 0)),
        10,
    )?;
    // And of the bars across those, the ones that cross water, and those that
    // take a road's end the last bit to the frame.
    let bit = i64::from(street(map)) * i64::from(3 * map.wall);
    let mut over = Vec::new();
    for bar in tied.bars {
        let one = std::slice::from_ref(&bar);
        let at_sea = area(one, wet)? / 2;
        let on_land = area(one, &openings)? / 2 - at_sea;
        if area(one, isles)? > 0 || on_land < at_sea.max(bit) {
            over.push(bar);
        }
    }
    Ok(over)
}

/// What hangs from what in `wood`, if anything hangs by less than it should.
fn hangs(wood: &[Shape], map: &Map) -> Option<Hold> {
    Hold::new(wood, &[], &[], map.wall).filter(|h| !h.hanging().is_empty())
}

/// Those of the roads `lines` that more hangs by (`held`) than their width
/// can hold, as wide there as that asks for.
fn holding(lines: &[(Road, Vec<P>)], held: &Hold, map: &Map) -> Vec<Shape> {
    let wall = f64::from(map.wall);
    let mut wide = Vec::new();
    for (r, line) in lines {
        let usual = width(*r, map) / 2.0;
        let half = |p: P| (p, usual.max(neck(held.beyond(p), wall) / 2.0));
        let at: Vec<(P, f64)> = divided(line, 2.0 * wall).into_iter().map(half).collect();
        let more = at.windows(2).filter(|s| s[0].1.max(s[1].1) > usual);
        wide.extend(more.flat_map(tapered));
    }
    wide
}

/// Those of `bars` that tie something on the back plate too, where the water
/// is `wet`: at both ends on land there or on the frame.
fn on_the_plate(bars: &[Shape], wet: &[Shape], framed: &Framed) -> Result<Vec<Shape>, OpError> {
    // Tied on: a piece fewer, or another hole.
    let told = |wood: &[Shape]| (wood.len(), wood.iter().map(Vec::len).sum::<usize>());
    let mut plate = boolean(&framed.sheet, wet, Bool::Difference)?;
    let mut held = Vec::new();
    for bar in bars {
        let one = std::slice::from_ref(bar);
        let with = boolean(&plate, one, Bool::Union)?;
        let ((pieces, rings), (now, rings_now)) = (told(&plate), told(&with));
        if now < pieces || (now == pieces && rings_now > rings) {
            held.push(bar.clone());
            plate = with;
        }
    }
    Ok(held)
}

/// How far the nearest of `others` is from `piece`, µm.
fn apart(piece: &[Point], others: &[&[Point]]) -> f64 {
    let at = |p: &Point| (f64::from(p.x), f64::from(p.y));
    let sides = |ring: &[Point]| -> Vec<(P, P)> {
        let next = ring.iter().cycle().skip(1);
        ring.iter().zip(next).map(|(a, b)| (at(a), at(b))).collect()
    };
    let sides: Vec<(P, P)> = others.iter().flat_map(|r| sides(r)).collect();
    // A few dozen places round it say where it's nearest.
    let some = piece.iter().step_by(piece.len().div_ceil(48).max(1));
    some.flat_map(|p| {
        let p = at(p);
        sides.iter().map(move |&(a, b)| {
            let q = nearest(p, a, b);
            libm::hypot(q.0 - p.0, q.1 - p.1)
        })
    })
    .fold(f64::MAX, f64::min)
}

/// From where to where something goes, across and down, µm.
type Extent = [(i32, i32); 2];

fn extent(ring: &[Point]) -> Extent {
    [|p: &Point| p.x, |p: &Point| p.y].map(|of| {
        let (lo, hi) = (ring.iter().map(of).min(), ring.iter().map(of).max());
        (lo.unwrap_or(0), hi.unwrap_or(0))
    })
}

fn meet(a: Extent, b: Extent) -> bool {
    a.iter().zip(&b).all(|(a, b)| a.0 <= b.1 && b.0 <= a.1)
}

/// How far `ring` goes, across or up and down, µm.
fn size(ring: &[Point]) -> f64 {
    let [across, down] = extent(ring).map(|(lo, hi)| hi - lo);
    f64::from(across.max(down))
}

/// `wet` without the islets that aren't worth the bar they'd hang on: those
/// that go less than half as far as it, and have no road. How many there
/// were.
fn without_islets(wet: &mut [Shape], roads: &[(Road, Vec<P>)], map: &Map) -> usize {
    let mut gone = 0;
    for water in wet {
        let mut isles = water.split_off(1);
        isles.sort_by_key(|r| ll_core::flatten::area2(r));
        for isle in isles {
            let land: Vec<&[Point]> = water.iter().map(Vec::as_slice).collect();
            let small = 2.0 * size(&isle) < apart(&isle, &land);
            let isle = [vec![isle]];
            let has_road = || {
                let places = |l: &Vec<P>| divided(l, f64::from(map.wall));
                let mut there = roads.iter().flat_map(|(_, l)| places(l));
                there.any(|p| shore::holds(&isle, p))
            };
            if small && !has_road() {
                gone += 1;
            } else {
                water.extend(isle.into_iter().flatten());
            }
        }
    }
    gone
}

/// Whether roads whose outline is `out` are an island's: mostly over
/// `afloat` (the waters with what stands in them), a town's, and near enough
/// to the `frame` to be tied to it.
fn an_islands(out: &[Point], afloat: &[Shape], frame: &[Point]) -> bool {
    let at_sea = |p: &&Point| shore::holds(afloat, (f64::from(p.x), f64::from(p.y)));
    2 * out.iter().filter(at_sea).count() > out.len()
        && size(out) > LEAST_TOWN
        && size(out) > apart(out, &[frame])
}

/// Whether the loose roads `piece`, on land, are a town's: much of `all` the
/// roads on the map (their area, twice µm²), and near enough to the `rest` to
/// be tied to it. The map would be missing its town without them.
fn a_town(piece: &Shape, all: i64, rest: &[&[Point]]) -> bool {
    let out = &piece[0];
    1_000 * total_area2(std::slice::from_ref(piece)) >= MUCH_OF_THEM * all
        && size(out) > LEAST_TOWN
        && size(out) > apart(out, rest)
}

/// The map's layers (back first) from `roads` (class, places) and `water`.
///
/// # Errors
/// A geometry failure, or no road crossing the window.
pub fn layers(roads: &[(Road, Line)], water: &Water, map: &Map) -> Result<Drawn, String> {
    let geometry = |e: OpError| e.to_string();
    let half = f64::from(if map.h == 0 { map.w } else { map.w.min(map.h) } / 2 - map.rim);
    if half <= 0.0 || map.radius_m <= 0.0 {
        return Err("the map has no room inside its frame".to_owned());
    }
    // Those on the map, or just off it.
    let near = near(roads, map, BEYOND);
    let framed = Framed::new(map).map_err(geometry)?;
    let most = map.layers.clamp(2, 4) as usize - 1;
    let classes = classes(&near, &framed, map).map_err(geometry)?;
    let adds: Vec<(Road, i64)> = classes.iter().map(|c| (c.road, c.adds)).collect();
    let road_layers = deal(&adds, total_area2(&framed.window), most);
    let mut notes = Vec::new();
    if (1..most).contains(&road_layers.len()) {
        notes.push(format!(
            "{} layers, not {}: another would hardly show",
            road_layers.len() + 1,
            most + 1
        ));
    }
    let onto = Onto::new(map);
    let mapped = mapped_water(water, &near, (&onto, map), &mut notes).map_err(geometry)?;
    let mut wet = cut_water(&mapped, &[], &framed, map).map_err(geometry)?;
    let islets = without_islets(&mut wet, &near, map);
    // The water with what stands in it: a place there isn't on the mainland.
    let afloat: Vec<Shape> = wet.iter().map(|w| vec![w[0].clone()]).collect();
    // The front layers first: a street that comes forward to one of them is
    // on all those behind it. (The layer at the back has them all.)
    let mut forward = Forward::new(roads);
    let mut laid: Vec<Laid> = Vec::new();
    for (k, on) in road_layers.iter().enumerate().rev() {
        let Some(finest) = classes.iter().find(|c| Some(&c.road) == on.last()) else {
            continue;
        };
        let forward = (k > 0).then_some(&mut forward);
        laid.push(
            finest
                .laid(on, &near, forward, &framed, map)
                .map_err(geometry)?,
        );
    }
    laid.reverse();
    // Told once for the whole map: the first road layer has every road that
    // the others have.
    let short = laid.first().map_or(0, |l| l.short);
    let mut loose = None;
    let frame: &[Point] = &framed.window[0][0];
    // The towns on land that reach nothing else on the map, by that layer.
    let mut towns: Vec<Shape> = Vec::new();
    let mut cut: Vec<RoadLayer> = Vec::new();
    for Laid {
        name, lines, wood, ..
    } in laid
    {
        // Pieces the crop leaves loose (not reaching the window's edge) go,
        // but for an island's roads and a whole town's.
        let (mut roads, astray) = framed.held(&wood).map_err(geometry)?;
        let (mut isles, mut off): (Vec<Shape>, Vec<Shape>) = astray
            .into_iter()
            .partition(|piece| an_islands(&piece[0], &afloat, frame));
        if loose.is_none() {
            let all = [&roads, &isles, &off].map(|r| total_area2(r));
            let held = roads.iter().chain(&isles).flatten().map(Vec::as_slice);
            let rest: Vec<&[Point]> = held.chain([frame]).collect();
            let a_town = |piece: &Shape| a_town(piece, all.iter().sum(), &rest);
            (towns, off) = off.into_iter().partition(a_town);
            isles.extend(towns.iter().cloned());
            loose = Some(off.len());
        } else {
            // What's of a town that's tied on there is tied on here.
            for piece in off {
                let one = std::slice::from_ref(&piece);
                let there = boolean(one, &towns, Bool::Intersect).map_err(geometry)?;
                if 2 * total_area2(&there) > total_area2(one) && size(&piece[0]) > LEAST_TOWN {
                    isles.push(piece);
                }
            }
        }
        roads.extend(isles.iter().cloned());
        // Nothing but the frame.
        if boolean(&roads, &framed.window, Bool::Intersect)
            .map_err(geometry)?
            .is_empty()
        {
            continue;
        }
        cut.push(RoadLayer {
            name,
            lines,
            roads,
            isles,
        });
    }
    // The roads over the water and the loose ones are tied on from the front
    // back. A layer has all the roads of those in front of it, so their bars
    // fit it too, and stand behind each other.
    let mut bars: Vec<Shape> = Vec::new();
    if !wet.is_empty() || !towns.is_empty() {
        let water = offset(&wet, 2 * map.wall, 10).map_err(geometry)?;
        for layer in cut.iter_mut().rev() {
            let with = |roads: &[Shape], more: &[Shape]| {
                let laid = framed.laid(&[roads, more].concat()).map_err(geometry)?;
                settled(&laid, map).map_err(geometry)
            };
            let mut roads = layer.roads.clone();
            if !bars.is_empty() {
                roads = with(&roads, &bars)?;
            }
            let sea = (&wet[..], &water[..]);
            let more = bars_over(sea, &roads, &layer.isles, &framed, map).map_err(geometry)?;
            if !more.is_empty() {
                roads = with(&roads, &more)?;
                bars.extend(more);
            }
            // What hangs from an island's roads is known only now.
            if !layer.isles.is_empty()
                && let Some(held) = hangs(&roads, map)
            {
                let wide = holding(&layer.lines, &held, map);
                if !wide.is_empty() {
                    roads = with(&roads, &wide)?;
                }
            }
            layer.roads = framed.held(&roads).map_err(geometry)?.0;
        }
    }
    let mut at_sea = 0;
    for bar in &bars {
        let over = boolean(std::slice::from_ref(bar), &wet, Bool::Intersect);
        at_sea += usize::from(!over.map_err(geometry)?.is_empty());
    }
    let mut plate = framed.sheet.clone();
    let mut bridge = Bridge::None;
    if !wet.is_empty() {
        notes.push(format!(
            "{} of water cut through the back plate",
            count(wet.len(), "stretch")
        ));
        if islets > 0 {
            notes.push(format!(
                "{} left off, too small to be worth a bar",
                count(islets, "islet")
            ));
        }
        let held = on_the_plate(&bars, &wet, &framed).map_err(geometry)?;
        if !held.is_empty() {
            wet = cut_water(&wet, &held, &framed, map).map_err(geometry)?;
        }
        plate = boolean(&plate, &wet, Bool::Difference).map_err(geometry)?;
        bridge = Bridge::Back;
    }
    let mut out: Vec<DrawnLayer> = vec![("Back plate".to_owned(), rings(&plate))];
    out.extend(cut.iter().map(|l| (l.name.to_owned(), rings(&l.roads))));
    if out.len() < 2 {
        return Err("there's no road in that part of the map".to_owned());
    }
    if short > 0 {
        notes.push(format!(
            "{} stopping a hair short of another road joined to it",
            count(short, "road end")
        ));
    }
    if forward.count() > 0 {
        notes.push(format!(
            "{} of street brought forward, to hold longer roads that end there",
            count(forward.count(), "stretch")
        ));
    }
    if let Some(loose) = loose.filter(|n| *n > 0) {
        notes.push(format!(
            "{} left loose by the crop, left off",
            count(loose, "road piece")
        ));
    }
    if at_sea > 0 {
        let bars = count(at_sea, "bar");
        notes.push(format!("{bars} across the water, to hold the roads there"));
    }
    if bars.len() > at_sea {
        let bars = count(bars.len() - at_sea, "bar");
        notes.push(format!(
            "{bars} on land, to hold roads that no other road joins to the frame"
        ));
    }
    notes.push(format!(
        "{} m from the centre to the window's edge: 1 mm on the piece is {:.1} m",
        libm::round(map.radius_m),
        1_000.0 / onto.k
    ));
    Ok(Drawn {
        layers: out,
        bridge,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::profiles;
    use ll_model::geo::Shore;
    use ll_model::project::Assembly;
    use ll_model::units::Um;

    /// The place `x` m east and `y` m north of (51.5, 0).
    fn at((x, y): P) -> P {
        let (lat0, lon0): (f64, f64) = (51.5, 0.0);
        let east = 111_320.0 * libm::cos(lat0.to_radians());
        (lat0 + y / 110_574.0, lon0 + x / east)
    }

    pub(super) fn line(places: &[P]) -> Line {
        places.iter().copied().map(at).collect()
    }

    /// The circle `r` m round (x, y), its first place its last, going round
    /// with what's inside on its left.
    fn circle((x, y): P, r: f64) -> Line {
        let round = (0..=48).map(|k| {
            let a = core::f64::consts::TAU * f64::from(k % 48) / 48.0;
            at((x + r * libm::cos(a), y + r * libm::sin(a)))
        });
        round.collect()
    }

    /// A grid of streets 100 m apart round (51.5, 0), with a main road
    /// across and a motorway slanting through.
    fn town() -> Vec<(Road, Line)> {
        let mut roads = Vec::new();
        for i in -8..=8 {
            let f = 100.0 * f64::from(i);
            roads.push((Road::Street, line(&[(-900.0, f), (900.0, f)])));
            roads.push((Road::Street, line(&[(f, -900.0), (f, 900.0)])));
        }
        roads.push((Road::Main, line(&[(-900.0, 50.0), (900.0, 50.0)])));
        roads.push((Road::Major, line(&[(-700.0, -900.0), (600.0, 900.0)])));
        roads
    }

    /// A round map 200 mm across that reaches 600 m each way: 1 mm is 7.3 m.
    pub(super) fn map() -> Map {
        Map {
            w: 200_000,
            h: 0,
            rim: 18_000,
            centre: (51.5, 0.0),
            radius_m: 600.0,
            layers: 4,
            wall: 2_500,
            min_gap: 2_500,
            grain: ll_gen::family::Grain::PLY,
        }
    }

    /// Lines lie where the map will have their roads, stop at its window and
    /// have the widest last.
    #[test]
    fn a_sketch_has_the_roads_of_the_window() {
        let reach = f64::from(100_000 - 18_000);
        let onto = reach / 600.0;
        let across = line(&[(-900.0, 50.0), (0.0, 50.0), (900.0, 50.0)]);
        // In and out and in again, off the map, and a lane on a big map.
        let loops = line(&[(0.0, 0.0), (0.0, 900.0), (200.0, 900.0), (200.0, 0.0)]);
        let roads = [
            (Road::Major, across),
            (Road::Street, loops),
            (Road::Street, line(&[(-900.0, 700.0), (900.0, 700.0)])),
            (Road::Service, line(&[(-100.0, -100.0), (100.0, -100.0)])),
        ];
        let near = |a: P, b: P| libm::hypot(a.0 - b.0, a.1 - b.1) < 5.0;
        let lines = sketch(&roads, &map());
        let classes: Vec<Road> = lines.iter().map(|l| l.road).collect();
        assert_eq!(
            classes,
            [Road::Service, Road::Street, Road::Street, Road::Major]
        );
        for l in &lines {
            assert!(l.line.iter().all(|p| libm::hypot(p.0, p.1) < reach + 1.0));
            assert!((l.width - width(l.road, &map())).abs() < 1e-9);
        }
        // (North is up, and y goes down.)
        let up = [(0.0, 0.0), (0.0, -reach)];
        assert!(lines[1].line.len() == 2 && lines[1].line.iter().zip(up).all(|(a, b)| near(*a, b)));
        let half = libm::sqrt(reach * reach - 2_500.0 * onto * onto);
        let (first, last) = (lines[3].line[0], lines[3].line[lines[3].line.len() - 1]);
        assert!(near(first, (-half, -50.0 * onto)) && near(last, (half, -50.0 * onto)));
        let far = Map {
            radius_m: 1_100.0,
            ..map()
        };
        assert!(sketch(&roads, &far).iter().all(|l| l.road != Road::Service));
        assert!(sketch(&roads, &Map { w: 30_000, ..map() }).is_empty());
    }

    pub(super) fn drawn(roads: &[(Road, Line)], water: &Water, map: &Map) -> Drawn {
        layers(roads, water, map).unwrap_or_else(|e| unreachable!("{e}"))
    }

    /// Whether `layer` of a [`map`] has wood at the place `x` m east and `y`
    /// m north of the middle.
    pub(super) fn wood(layer: &DrawnLayer, (x, y): P) -> bool {
        let k = 82_000.0 / 600.0;
        let ring = |r: &Vec<(i32, i32)>| r.iter().map(|&(x, y)| Point::new(x, y)).collect();
        shore::holds(&[layer.1.iter().map(ring).collect()], (x * k, -y * k))
    }

    /// What the checks find wrong with `drawn`.
    pub(super) fn faults(drawn: &Drawn) -> Vec<(usize, ll_model::issue::IssueCode, Point)> {
        let gap = Um::new_checked(6_000).unwrap_or(Um::ZERO);
        let opts = crate::byo::Opts {
            frame: crate::byo::Frame::Border,
            bridge: drawn.bridge,
            across: None,
        };
        let made = crate::byo::piece(&drawn.layers, Assembly::Spaced { gap }, opts);
        let piece = made.unwrap_or_else(|e| unreachable!("{e}")).piece;
        let e = Evaluator::new(1 << 29).evaluate(&piece, profiles(), Lod::Full);
        let e = e.unwrap_or_else(|e| unreachable!("{e:?}"));
        let told = e.issues.iter();
        told.filter(|i| i.finding.code.severity() != ll_model::issue::Severity::Info)
            .map(|i| (i.index, i.finding.code, i.finding.at))
            .collect()
    }

    pub(super) fn says(drawn: &Drawn, words: &str) -> bool {
        drawn.notes.iter().any(|n| n.contains(words))
    }

    #[test]
    fn a_town_map_is_layered_by_road_class_and_cuts_clean() {
        let drawn = drawn(&town(), &Water::default(), &map());
        let names: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        // A layer per class the town has (no service roads, no rail),
        // each dropping the finest: the motorway alone in front.
        assert_eq!(names, ["Back plate", "Streets", "Main roads", "Motorways"]);
        assert!(says(&drawn, "1 mm on the piece is"), "{:?}", drawn.notes);
        assert_eq!(drawn.bridge, Bridge::None);
        assert_eq!(faults(&drawn), []);
    }

    #[test]
    fn the_classes_are_dealt_out_so_that_every_layer_shows() {
        use Road::{Main, Major, Rail, Service, Street};
        // Of each class, how many thousandths of the window it adds to the
        // wider ones, on maps of real places; and each layer's finest.
        let finest = |classes: &[(Road, i64)], most: usize| -> Vec<Road> {
            let dealt = deal(classes, 1_000, most);
            // Each layer has all there is up to its finest.
            for on in &dealt {
                let all: Vec<Road> = classes.iter().map(|c| c.0).collect();
                assert_eq!(on[..], all[..on.len()]);
            }
            dealt.iter().filter_map(|on| on.last().copied()).collect()
        };
        let monaco = [(Main, 124), (Street, 123), (Service, 36)];
        assert_eq!(finest(&monaco, 1), [Service]);
        assert_eq!(finest(&monaco, 2), [Service, Main]);
        assert_eq!(finest(&monaco, 3), [Service, Street, Main]);
        let moscow = [(Main, 53), (Rail, 47), (Street, 18), (Service, 68)];
        assert_eq!(finest(&moscow, 2), [Service, Rail]);
        assert_eq!(finest(&moscow, 3), [Service, Street, Main]);
        // More would show of both layers with the streets on the front, but
        // the through roads stand there alone.
        let baltimore = [(Main, 55), (Rail, 10), (Street, 42), (Service, 82)];
        assert_eq!(finest(&baltimore, 2), [Service, Rail]);
        assert_eq!(finest(&baltimore, 3), [Service, Street, Main]);
        // Of the service roads you'd see 0.3%: they go with the streets.
        let new_york = [(Major, 38), (Main, 20), (Street, 157), (Service, 3)];
        assert_eq!(finest(&new_york, 2), [Service, Main]);
        assert_eq!(finest(&new_york, 3), [Service, Main, Major]);
        // Few roads on a map of the country are worth a layer, if there's
        // much of them beside the others.
        let country = [(Main, 38), (Street, 12), (Service, 11)];
        assert_eq!(finest(&country, 3), [Service, Street, Main]);
        let country = [(Main, 38), (Street, 12), (Service, 10)];
        assert_eq!(finest(&country, 3), [Service, Main]);
        // Two layers where a third would hardly show, and one for a road or
        // two.
        let village = [(Main, 29), (Street, 15), (Service, 5)];
        assert_eq!(finest(&village, 3), [Service, Main]);
        let island = [(Main, 14), (Street, 1)];
        assert_eq!(finest(&island, 3), [Street]);
        assert_eq!(finest(&[(Service, 2)], 3), [Service]);
        assert!(finest(&[], 3).is_empty());
    }

    #[test]
    fn a_layer_that_would_hardly_show_isnt_made() {
        // The town's service roads lie under its streets, but for a short
        // one.
        let lane = |x: f64| (Road::Service, line(&[(x, 10.0), (x, 90.0)]));
        let mut roads = town();
        roads.extend([lane(-300.0), lane(200.0), lane(250.0)]);
        let drawn = drawn(&roads, &Water::default(), &map());
        let names: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(
            names,
            ["Back plate", "All roads", "Main roads", "Motorways"]
        );
        assert!(
            wood(&drawn.layers[1], (250.0, 50.0)),
            "the short one's there"
        );
        assert!(!says(&drawn, "hardly show"), "{:?}", drawn.notes);
        assert_eq!(faults(&drawn), []);
        // With streets and lanes alone there's one layer of roads.
        let small = |r: &Road| *r > Road::Main;
        let roads: Vec<_> = roads.into_iter().filter(|(r, _)| small(r)).collect();
        let drawn = drawn_as(&roads, 3);
        let names: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(names, ["Back plate", "All roads"]);
        let told = "2 layers, not 3: another would hardly show";
        assert!(says(&drawn, told), "{:?}", drawn.notes);
        assert!(!says(&drawn_as(&roads, 2), "hardly show"));
        assert_eq!(faults(&drawn), []);
    }

    /// `roads` on a [`map`] of `layers` layers.
    fn drawn_as(roads: &[(Road, Line)], layers: u32) -> Drawn {
        let map = Map { layers, ..map() };
        drawn(roads, &Water::default(), &map)
    }

    #[test]
    fn a_road_is_there_wherever_its_points_are() {
        // One that runs in a ring ends where it begins, and one that runs
        // straight through may have no point for miles.
        let ring = (Road::Street, circle((50.0, 50.0), 42.0));
        let far = (Road::Main, line(&[(-20_000.0, -340.0), (20_000.0, -340.0)]));
        // (Off the street that the ring touches.)
        let streets = town().into_iter().filter(|(r, _)| *r == Road::Street);
        let roads: Vec<_> = streets.chain([ring, far]).collect();
        let drawn = drawn(&roads, &Water::default(), &map());
        let names: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(names, ["Back plate", "Streets", "Main roads"]);
        for a in [45.0f64, 135.0, 225.0, 315.0] {
            let (x, y) = (libm::cos(a.to_radians()), libm::sin(a.to_radians()));
            let on = (50.0 + 42.0 * x, 50.0 + 42.0 * y);
            assert!(wood(&drawn.layers[1], on), "the ring at {a}°");
        }
        assert!(!wood(&drawn.layers[1], (50.0, 50.0)), "open in its middle");
        for x in [-400.0, 0.0, 400.0] {
            assert!(wood(&drawn.layers[2], (x, -340.0)), "the straight road");
        }
    }

    #[test]
    fn a_road_beside_a_rectangular_window_makes_no_layer() {
        // The window is 164 × 114 mm. A motorway passes 62 mm above its
        // middle: outside it, though nearer than its corners.
        let map = Map {
            h: 150_000,
            ..map()
        };
        let k = 600.0 / 57.0;
        let beside = (
            Road::Major,
            line(&[(-2_000.0, 62.0 * k), (2_000.0, 62.0 * k)]),
        );
        let inside = (
            Road::Major,
            line(&[(-2_000.0, 50.0 * k), (2_000.0, 50.0 * k)]),
        );
        let across = (Road::Main, line(&[(-2_000.0, 0.0), (2_000.0, 0.0)]));
        let names = |roads: &[(Road, Line)]| -> Vec<String> {
            let layers = drawn(roads, &Water::default(), &map).layers;
            layers.into_iter().map(|l| l.0).collect()
        };
        assert_eq!(
            names(&[beside, across.clone()]),
            ["Back plate", "Main roads"]
        );
        let both = ["Back plate", "Main roads", "Motorways"];
        assert_eq!(names(&[inside, across]), both);
    }

    #[test]
    fn a_lake_is_cut_out_and_its_island_stays() {
        let water = Water {
            areas: vec![vec![
                circle((150.0, -150.0), 200.0),
                circle((150.0, -150.0), 70.0),
            ]],
            ..Water::default()
        };
        let drawn = drawn(&town(), &water, &map());
        let plate = &drawn.layers[0];
        for (place, dry) in [
            ((150.0, -150.0), true),
            ((150.0, -10.0), false),
            ((290.0, -150.0), false),
            ((150.0, 100.0), true),
            ((-300.0, 300.0), true),
        ] {
            assert_eq!(wood(plate, place), dry, "{place:?}");
        }
        assert_eq!(drawn.bridge, Bridge::Back);
        assert!(says(&drawn, "1 stretch of water"), "{:?}", drawn.notes);
        assert_eq!(faults(&drawn), []);
    }

    #[test]
    fn the_sea_is_cut_out_and_a_river_runs_into_it() {
        // A coast from west to east has the sea in the south, on its right.
        let water = Water {
            shores: vec![Shore {
                sided: vec![line(&[
                    (-3_000.0, -250.0),
                    (0.0, -300.0),
                    (3_000.0, -200.0),
                ])],
                open: Vec::new(),
            }],
            rivers: vec![line(&[(-250.0, 3_000.0), (-250.0, 0.0), (-150.0, -600.0)])],
            ..Water::default()
        };
        let drawn = drawn(&town(), &water, &map());
        let plate = &drawn.layers[0];
        for (place, dry) in [
            ((0.0, -450.0), false),
            ((300.0, -450.0), false),
            ((300.0, 0.0), true),
            ((-250.0, 300.0), false),
            // 5 mm wide: 18 m to each side of its middle.
            ((-235.0, 300.0), false),
            ((-265.0, 300.0), false),
            ((-225.0, 300.0), true),
            ((-275.0, 300.0), true),
        ] {
            assert_eq!(wood(plate, place), dry, "{place:?}");
        }
        assert_eq!(faults(&drawn), []);
    }

    /// A town of streets on an island 700 m across, all round it the sea,
    /// its middle `east` m east of the map's.
    fn island(east: f64) -> (Vec<(Road, Line)>, Water) {
        let mut roads = vec![(Road::Main, circle((east, 0.0), 300.0))];
        for i in -2..=2 {
            let y = 100.0 * f64::from(i);
            let x = (300.0 * 300.0 - y * y).sqrt();
            roads.push((Road::Street, line(&[(east - x, y), (east + x, y)])));
            roads.push((Road::Street, line(&[(east + y, -x), (east + y, x)])));
        }
        let coast = Shore {
            sided: vec![circle((east, 0.0), 350.0)],
            open: Vec::new(),
        };
        let water = Water {
            shores: vec![coast],
            ..Water::default()
        };
        (roads, water)
    }

    /// Where bars cross the circle `r` m round the middle of a [`map`]: the
    /// degrees where `layer` has wood there.
    fn crossings(layer: &DrawnLayer, r: f64) -> Vec<bool> {
        let at = |a: u32| (f64::from(a) / 4.0).to_radians();
        let there = (0..1_440).map(|a| wood(layer, (r * libm::cos(at(a)), r * libm::sin(at(a)))));
        there.collect()
    }

    /// How many there are of them, round the circle.
    fn runs(there: &[bool]) -> usize {
        let before = there.iter().cycle().skip(there.len() - 1);
        there
            .iter()
            .zip(before)
            .filter(|(now, b)| **now && !**b)
            .count()
    }

    #[test]
    fn an_islands_town_is_tied_on_across_the_water() {
        let (roads, water) = island(0.0);
        let drawn = drawn(&roads, &water, &map());
        let names: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(names, ["Back plate", "Streets", "Main roads"]);
        // The town is all there, and the same few bars go through every
        // layer, each behind the one in front.
        assert!(wood(&drawn.layers[1], (100.0, 50.0)));
        assert!(wood(&drawn.layers[2], (0.0, 300.0)));
        let bars: Vec<Vec<bool>> = drawn.layers.iter().map(|l| crossings(l, 450.0)).collect();
        let n = runs(&bars[2]);
        assert!((2..=4).contains(&n), "{n} bars");
        for behind in &bars[..2] {
            assert_eq!(runs(behind), n);
            let hidden = bars[2].iter().zip(behind).filter(|(f, _)| **f);
            assert!(hidden.clone().all(|(_, b)| *b));
        }
        assert!(
            says(&drawn, &format!("{n} bars across the water")),
            "{:?}",
            drawn.notes
        );
        assert_eq!(faults(&drawn), []);
        // With a bridge to it, that holds it, but not alone.
        let bridge = (Road::Main, line(&[(-300.0, 0.0), (-900.0, 0.0)]));
        let bridged = drawn_with(&roads, bridge, &water);
        let bars = crossings(&bridged.layers[2], 450.0);
        assert!(bars[720], "the bridge in the west");
        assert!((2..=4).contains(&runs(&bars)));
        assert_eq!(faults(&bridged), []);
    }

    #[test]
    fn a_town_without_a_road_out_of_the_map_is_there_too() {
        // On dry land, with nothing else on the map.
        let (roads, _) = island(0.0);
        let dry = drawn(&roads, &Water::default(), &map());
        let names: Vec<&str> = dry.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(names, ["Back plate", "Streets", "Main roads"]);
        assert!(wood(&dry.layers[1], (100.0, 50.0)));
        let bars = crossings(&dry.layers[2], 450.0);
        let told = format!("{} on land", count(runs(&bars), "bar"));
        assert!(says(&dry, &told), "{told}: {:?}", dry.notes);
        assert_eq!((dry.bridge, faults(&dry)), (Bridge::None, vec![]));
        // On an island whose shore comes to the window's edge, so that the
        // land there is the frame's.
        for east in [-255.0, -240.0, 270.0] {
            let (roads, water) = island(east);
            let near = drawn(&roads, &water, &map());
            assert!(wood(&near.layers[1], (east + 100.0, 50.0)), "{east} m");
            assert!(wood(&near.layers[2], (east, 300.0)), "{east} m");
            assert!(!says(&near, "left off"), "{:?}", near.notes);
            assert_eq!(faults(&near), [], "{east} m");
        }
        // Beside a road through the map as well. But a lane or two by
        // themselves aren't a town.
        let through = (Road::Main, line(&[(-900.0, 450.0), (900.0, 450.0)]));
        let lane = (Road::Street, line(&[(-60.0, 520.0), (60.0, 520.0)]));
        let both = [roads, vec![lane.clone()]].concat();
        let both = drawn_with(&both, through.clone(), &Water::default());
        assert!(wood(&both.layers[1], (100.0, 50.0)));
        assert!(!wood(&both.layers[1], (0.0, 520.0)));
        assert!(says(&both, "1 road piece left loose"), "{:?}", both.notes);
        assert_eq!(faults(&both), []);
        let lane = drawn(&[lane, through], &Water::default(), &map());
        assert!(!wood(&lane.layers[1], (0.0, 520.0)));
        assert!(!says(&lane, "bar"), "{:?}", lane.notes);
    }

    fn drawn_with(roads: &[(Road, Line)], one: (Road, Line), water: &Water) -> Drawn {
        let mut roads = roads.to_vec();
        roads.push(one);
        drawn(&roads, water, &map())
    }

    #[test]
    fn a_shore_that_would_drown_the_town_is_left_out() {
        // Half a coast: its other part, that should bring the sea round, is
        // missing, and by this one the town is on its wet side.
        let town_side = |drawn: &Drawn| wood(&drawn.layers[0], (0.0, 100.0));
        let shore = |west_to_east: bool| {
            let mut coast = vec![(-3_000.0, -450.0), (3_000.0, -450.0)];
            if !west_to_east {
                coast.reverse();
            }
            Water {
                shores: vec![Shore {
                    sided: vec![line(&coast)],
                    open: Vec::new(),
                }],
                ..Water::default()
            }
        };
        let right = drawn(&town(), &shore(true), &map());
        assert!(town_side(&right) && !wood(&right.layers[0], (0.0, -530.0)));
        assert!(!says(&right, "left out"), "{:?}", right.notes);
        let wrong = drawn(&town(), &shore(false), &map());
        assert!(town_side(&wrong) && wood(&wrong.layers[0], (0.0, -530.0)));
        assert!(says(&wrong, "only part of a shore"), "{:?}", wrong.notes);
        assert_eq!(wrong.bridge, Bridge::None);
    }

    #[test]
    fn an_islet_smaller_than_its_bar_goes_unless_a_road_leads_there() {
        // 3 mm across, in the middle of a lake 41 mm across.
        let water = Water {
            areas: vec![vec![
                circle((50.0, 50.0), 150.0),
                circle((50.0, 50.0), 11.0),
            ]],
            ..Water::default()
        };
        let without = town().into_iter().filter(|(r, _)| *r == Road::Street);
        let without: Vec<_> = without.collect();
        let bare = drawn(&without, &water, &map());
        assert!(!wood(&bare.layers[0], (50.0, 50.0)));
        assert!(says(&bare, "1 islet left off"), "{:?}", bare.notes);
        let main = (Road::Main, line(&[(-900.0, 50.0), (900.0, 50.0)]));
        let reached = drawn_with(&without, main, &water);
        assert!(wood(&reached.layers[0], (50.0, 50.0)));
        assert!(!says(&reached, "islet"), "{:?}", reached.notes);
        assert_eq!(faults(&reached), []);
    }

    #[test]
    fn a_line_that_ends_where_it_begins_stays_a_ring() {
        let round = |r: f64| -> Vec<P> {
            let at = |k: u32| core::f64::consts::TAU * f64::from(k % 100) / 100.0;
            (0..=100)
                .map(|k| (r * libm::cos(at(k)), r * libm::sin(at(k))))
                .collect()
        };
        let area = |l: &[P]| -> f64 {
            let twice = l.windows(2).map(|s| s[0].0 * s[1].1 - s[1].0 * s[0].1);
            twice.sum::<f64>() / 2.0
        };
        let big = round(20_000.0);
        let small = simplify(&big, SIMPLIFY);
        assert!(small.len() < 40, "{}", small.len());
        assert!(area(&small) > 0.97 * area(&big));
        // One of a few hair's breadths comes to little, but doesn't fail.
        assert!(simplify(&round(50.0), SIMPLIFY).len() >= 2);
        assert_eq!(simplify(&[(1.0, 1.0); 5], SIMPLIFY).len(), 3);
    }

    #[test]
    fn simplify_keeps_corners_and_drops_wobbles() {
        let line = [
            (0.0, 0.0),
            (1_000.0, 50.0),
            (2_000.0, 0.0),
            (2_000.0, 2_000.0),
        ];
        assert_eq!(
            simplify(&line, 200.0),
            vec![(0.0, 0.0), (2_000.0, 0.0), (2_000.0, 2_000.0)]
        );
    }
}
