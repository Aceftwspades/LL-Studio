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
//! - **Layers**, back first: the back plate, then the roads finest
//!   class first, each layer dropping the finest class left (service roads,
//!   streets, then railways), so the front carries the main roads alone and
//!   each class stands proud of the next.

use crate::byo::{Bridge, DrawnLayer};
use crate::shore;
use ll_core::bridge::{bridge_holes, tapered};
use ll_core::geom::Point;
use ll_core::hold::{Hold, neck};
use ll_core::ops::{Bool, OpError, Shape, boolean, even_odd, offset, total_area2};
use ll_model::geo::{Line, Road, Water};
use ll_model::words::count;

/// Roads are simplified to this on the piece, µm.
pub const SIMPLIFY: f64 = 200.0;

/// Service roads are left off a map wider than this, metres.
pub const SERVICE_MAX_M: f64 = 2_000.0;

/// How far off the window roads and water still matter, µm: half the widest
/// river, and how far a road's end reaches for another.
const BEYOND: f64 = 15_000.0;

/// An island's roads are tied on when they go farther than this, µm: a town,
/// not a lane or two.
const LEAST_TOWN: f64 = 25_000.0;

/// A shore that would put more of the roads under water than this has a part
/// missing. (Long bridges are roads over water too.)
const DROWNED: f64 = 0.6;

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

/// Road ends that stop closer than a gap and a wall (band edge to band edge)
/// to another road, without touching it, extended to its centre line: a gap
/// that narrow can't be cut clean, and on a map it reads as a junction.
/// How many were joined.
fn snap_ends(lines: &mut [(Road, Vec<P>)], map: &Map) -> usize {
    let clear = f64::from(map.min_gap + map.wall);
    let mut joins: Vec<(usize, bool, (f64, f64))> = Vec::new();
    for (i, (ri, li)) in lines.iter().enumerate() {
        if li.len() < 2 {
            continue;
        }
        for start in [true, false] {
            let p = if start { li[0] } else { li[li.len() - 1] };
            let mut best: Option<(f64, (f64, f64))> = None;
            for (j, (rj, lj)) in lines.iter().enumerate() {
                if i == j {
                    continue;
                }
                for s in lj.windows(2) {
                    let q = nearest(p, s[0], s[1]);
                    let d = libm::hypot(q.0 - p.0, q.1 - p.1);
                    let gap = d - f64::midpoint(width(*ri, map), width(*rj, map));
                    if best.is_none_or(|(b, _)| gap < b) {
                        best = Some((gap, q));
                    }
                }
            }
            if let Some((gap, q)) = best
                && gap > 0.0
                && gap < clear
            {
                joins.push((i, start, q));
            }
        }
    }
    for &(i, start, q) in &joins {
        let l = &mut lines[i].1;
        if start {
            l.insert(0, q);
        } else {
            l.push(q);
        }
    }
    joins.len()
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

/// `wood`, a map's roads or its land with a ring of the frame round them, so
/// it cuts clean.
///
/// Holes narrower than a gap stay wood and their corners are rounded (the
/// wood closed by half a gap), and wood thinner than its width rule is cut
/// back (opened by its grain ellipse), by turns until neither changes, the
/// opening last: a street ending a hair short of another would otherwise be
/// joined to it by a thin waist. (The ring is there so that where wood meets
/// the frame isn't an edge.)
fn settled(wood: &[Shape], map: &Map) -> Result<Vec<Shape>, OpError> {
    let half_gap = map.min_gap / 2 + 20;
    let mut cur = wood.to_vec();
    for _ in 0..4 {
        let closed = offset(&offset(&cur, half_gap, 10)?, -half_gap, 10)?;
        let next = ll_gen::landscape::open_land(&closed, map.wall, &map.grain, 10)?;
        let moved = total_area2(&boolean(&next, &cur, Bool::Difference)?)
            + total_area2(&boolean(&cur, &next, Bool::Difference)?);
        cur = next;
        if moved == 0 {
            break;
        }
    }
    // A gap still narrower than the wood allows (two road ends a hair
    // apart) is filled: a disc of wood joining them, closed in so it
    // meets the roads smoothly. Checked as the validator will, but a
    // little more strictly, so that nothing on the edge passes here and
    // not there. And where two holes nearly meet, closing them in puts a
    // sliver of wood between them: `settle` makes it a wall.
    let settle = |wood: &[Shape]| ll_gen::tidy::settle(wood, map.wall, map.min_gap, &map.grain, 10);
    cur = settle(&cur)?;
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

/// Where a map's places lie on the piece.
struct Onto {
    /// The middle, degrees.
    centre: (f64, f64),
    /// µm on the piece for each metre.
    k: f64,
}

impl Onto {
    fn line(&self, line: &Line) -> Vec<P> {
        let (lat0, lon0) = self.centre;
        let east = 111_320.0 * libm::cos(lat0.to_radians());
        let north = 110_574.0;
        line.iter()
            .map(|&(lat, lon)| ((lon - lon0) * east * self.k, -(lat - lat0) * north * self.k))
            .collect()
    }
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

    /// `roads` in the window, with the ring of frame round them, [`settled`].
    fn laid(&self, roads: &[Shape], map: &Map) -> Result<Vec<Shape>, OpError> {
        let united = boolean(roads, &[], Bool::Union)?;
        let clipped = boolean(&united, &self.joining, Bool::Intersect)?;
        settled(&boolean(&clipped, &self.ring, Bool::Union)?, map)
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
    /// Those of them that are loose, on an island.
    isles: Vec<Shape>,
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

/// Bars over the water for those of `roads` that are loose there (`isles`,
/// among them) or hang by too little: an island's, or a long pier's. On land
/// there are none: there they'd be streets that aren't there.
fn bars_over(
    wet: &[Shape],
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
    let mut at_sea: Vec<Shape> = Vec::new();
    for opening in &openings {
        let one = std::slice::from_ref(opening);
        if 2 * area(one, wet)? > total_area2(one) || area(one, &beside)? > 0 {
            at_sea.push(opening.clone());
        }
    }
    if at_sea.is_empty() {
        return Ok(Vec::new());
    }
    // The bridger likes a bar best behind a layer's wood, and goes a long way
    // round for it: here that's the water, with the strips of land beside it.
    let water = offset(wet, 2 * map.wall, 10)?;
    let tied = bridge_holes(
        &framed.sheet,
        &at_sea,
        street(map),
        20,
        ll_gen::web::HOLE_MIN,
        f64::from(map.w.max(map.h)),
        Some((&water, 0)),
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

/// The bands of `lines` as wide as what hangs by them in `wood` asks for.
/// `None` where nothing there reaches too far.
fn holding(lines: &[(Road, Vec<P>)], wood: &[Shape], map: &Map) -> Option<Vec<Shape>> {
    let wall = f64::from(map.wall);
    let held = Hold::new(wood, &[], &[], map.wall).filter(|h| !h.hanging().is_empty())?;
    let bands = lines.iter().flat_map(|(r, line)| {
        let at = divided(line, 2.0 * wall).into_iter();
        let half = |p| width(*r, map).max(neck(held.beyond(p), wall)) / 2.0;
        tapered(&at.map(|p| (p, half(p))).collect::<Vec<_>>())
    });
    Some(bands.collect())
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

/// How far `ring` goes, across or up and down, µm.
fn size(ring: &[Point]) -> f64 {
    let span = |of: fn(&Point) -> i32| {
        let (lo, hi) = (ring.iter().map(of).min(), ring.iter().map(of).max());
        f64::from(hi.unwrap_or(0) - lo.unwrap_or(0))
    };
    span(|p| p.x).max(span(|p| p.y))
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
    let onto = Onto {
        centre: map.centre,
        k: half / map.radius_m,
    };
    let services = 2.0 * map.radius_m <= SERVICE_MAX_M;
    // Those on the map, or just off it.
    let near: Vec<(Road, Vec<P>)> = roads
        .iter()
        .filter(|(r, _)| *r != Road::Service || services)
        .map(|(r, l)| (*r, onto.line(l)))
        .filter(|(_, l)| comes_within(l, window_reach(map) + BEYOND))
        .map(|(r, l)| (r, simplify(&l, SIMPLIFY)))
        .collect();
    let framed = Framed::new(map).map_err(geometry)?;
    // The classes that cross the window, widest first: each road layer
    // drops the finest left, so no two layers are alike.
    let mut kept: Vec<Road> = near
        .iter()
        .filter(|(_, l)| crosses(l, map))
        .map(|(r, _)| *r)
        .collect::<std::collections::BTreeSet<Road>>()
        .into_iter()
        .collect();
    let mut road_layers: Vec<Vec<Road>> = Vec::new();
    for _ in 1..map.layers.clamp(2, 4) {
        if kept.is_empty() {
            break;
        }
        road_layers.push(kept.clone());
        kept.pop();
    }
    let mut notes = Vec::new();
    let mapped = mapped_water(water, &near, (&onto, map), &mut notes).map_err(geometry)?;
    let mut wet = cut_water(&mapped, &[], &framed, map).map_err(geometry)?;
    let islets = without_islets(&mut wet, &near, map);
    // The water with what stands in it: a place there isn't on the mainland.
    let afloat: Vec<Shape> = wet.iter().map(|w| vec![w[0].clone()]).collect();
    // Told once for the whole map: the first road layer has every road that
    // the others have.
    let (mut short, mut loose) = (0, None);
    let mut cut: Vec<RoadLayer> = Vec::new();
    for classes in road_layers {
        let mut lines: Vec<(Road, Vec<P>)> = near
            .iter()
            .filter(|(r, _)| classes.contains(r))
            .cloned()
            .collect();
        short = short.max(snap_ends(&mut lines, map));
        let mut bands = Vec::new();
        for (r, line) in &lines {
            bands.extend(band(line, width(*r, map)));
        }
        if bands.is_empty() {
            continue;
        }
        let mut cur = framed.laid(&bands, map).map_err(geometry)?;
        // Then how far what hangs by a road reaches is known.
        if let Some(bands) = holding(&lines, &cur, map) {
            cur = framed.laid(&bands, map).map_err(geometry)?;
        }
        // Pieces the crop leaves loose (not reaching the window's edge) go,
        // but for an island's roads.
        let (mut roads, astray) = framed.held(&cur).map_err(geometry)?;
        let (isles, off): (Vec<Shape>, Vec<Shape>) = astray
            .into_iter()
            .partition(|piece| an_islands(&piece[0], &afloat, &framed.window[0][0]));
        loose = loose.or(Some(off.len()));
        roads.extend(isles.iter().cloned());
        // Nothing but the frame.
        if boolean(&roads, &framed.window, Bool::Intersect)
            .map_err(geometry)?
            .is_empty()
        {
            continue;
        }
        // Named by the finest class actually on it.
        let name = match lines.iter().map(|(r, _)| *r).max() {
            Some(Road::Major) => "Motorways",
            Some(Road::Main) => "Main roads",
            Some(Road::Rail) => "Main roads and rail",
            Some(Road::Street) => "Streets",
            _ => "All roads",
        };
        cut.push(RoadLayer {
            name,
            lines,
            roads,
            isles,
        });
    }
    // The roads over the water are tied on from the front back. A layer has
    // all the roads of those in front of it, so their bars fit it too, and
    // stand behind each other.
    let mut bars: Vec<Shape> = Vec::new();
    if !wet.is_empty() {
        for layer in cut.iter_mut().rev() {
            let with = |bars: &[Shape]| {
                let roads = [&layer.roads, bars].concat();
                framed.laid(&roads, map).map_err(geometry)
            };
            let mut roads = layer.roads.clone();
            if !bars.is_empty() {
                roads = with(&bars)?;
            }
            let more = bars_over(&wet, &roads, &layer.isles, &framed, map).map_err(geometry)?;
            if !more.is_empty() {
                bars.extend(more);
                roads = with(&bars)?;
            }
            // What hangs from an island's roads is known only now.
            if !layer.isles.is_empty()
                && let Some(mut wood) = holding(&layer.lines, &roads, map)
            {
                wood.extend(bars.iter().cloned());
                roads = framed.laid(&wood, map).map_err(geometry)?;
            }
            layer.roads = framed.held(&roads).map_err(geometry)?.0;
        }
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
        return Err("no road crosses the map's window: check the centre and radius".to_owned());
    }
    if short > 0 {
        notes.push(format!(
            "{} stopping a hair short of another road joined to it",
            count(short, "road end")
        ));
    }
    if let Some(loose) = loose.filter(|n| *n > 0) {
        notes.push(format!(
            "{} left loose by the crop, left off",
            count(loose, "road piece")
        ));
    }
    if !bars.is_empty() {
        notes.push(format!(
            "{} across the water, to hold the roads there",
            count(bars.len(), "bar")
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

    fn line(places: &[P]) -> Line {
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
    fn map() -> Map {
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

    fn drawn(roads: &[(Road, Line)], water: &Water, map: &Map) -> Drawn {
        layers(roads, water, map).unwrap_or_else(|e| unreachable!("{e}"))
    }

    /// Whether `layer` of a [`map`] has wood at the place `x` m east and `y`
    /// m north of the middle.
    fn wood(layer: &DrawnLayer, (x, y): P) -> bool {
        let k = 82_000.0 / 600.0;
        let ring = |r: &Vec<(i32, i32)>| r.iter().map(|&(x, y)| Point::new(x, y)).collect();
        shore::holds(&[layer.1.iter().map(ring).collect()], (x * k, -y * k))
    }

    /// What the checks find wrong with `drawn`.
    fn faults(drawn: &Drawn) -> Vec<(usize, ll_model::issue::IssueCode, Point)> {
        let gap = Um::new_checked(6_000).unwrap_or(Um::ZERO);
        let opts = crate::byo::Opts {
            frame: crate::byo::Frame::Border,
            bridge: drawn.bridge,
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

    fn says(drawn: &Drawn, words: &str) -> bool {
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

    /// A town of streets on an island 700 m across, all round it the sea.
    fn island() -> (Vec<(Road, Line)>, Water) {
        let mut roads = vec![(Road::Main, circle((0.0, 0.0), 300.0))];
        for i in -2..=2 {
            let y = 100.0 * f64::from(i);
            let x = (300.0 * 300.0 - y * y).sqrt();
            roads.push((Road::Street, line(&[(-x, y), (x, y)])));
            roads.push((Road::Street, line(&[(y, -x), (y, x)])));
        }
        let coast = Shore {
            sided: vec![circle((0.0, 0.0), 350.0)],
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
        let (roads, water) = island();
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
        // On land there are none: a street that's loose is left off.
        let dry = drawn_with(
            &roads,
            (Road::Main, line(&[(-900.0, 500.0), (900.0, 500.0)])),
            &Water::default(),
        );
        assert!(says(&dry, "1 road piece left loose"), "{:?}", dry.notes);
        assert!(!says(&dry, "bar"), "{:?}", dry.notes);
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
