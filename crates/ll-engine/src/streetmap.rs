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
//!   Never a bar: on a map that would be a street that isn't there.
//! - **Water** (lakes and wide rivers as outlines, rivers and canals as
//!   lines three walls wide) is cut through the back plate, a wall clear of
//!   the frame; water narrower than a gap is filled and land between waters
//!   thinner than the width rule cut away. A river that cuts the plate in
//!   two is tied back by the bridger (`byo::Opts::bridge`), its bars hidden
//!   behind the roads in front where they can be.
//! - **Layers**, back first: the back plate, then the roads finest
//!   class first, each layer dropping the finest class left (service roads,
//!   streets, then railways), so the front carries the main roads alone and
//!   each class stands proud of the next.

use crate::byo::DrawnLayer;
use ll_core::geom::Point;
use ll_core::hold::{Hold, neck};
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use ll_model::words::count;

/// Water on a map, (lat, lon) degrees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    /// Lakes, wide rivers and the like: closed outlines.
    pub areas: Vec<Vec<(f64, f64)>>,
    /// Rivers and canals mapped as centre lines.
    pub rivers: Vec<Vec<(f64, f64)>>,
}

/// A road's rank, widest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Motorways and trunk roads.
    Major,
    /// Primary, secondary and tertiary roads.
    Main,
    /// Railways: kept with the main roads, one wall wide.
    Rail,
    /// Residential streets.
    Street,
    /// Service roads.
    Service,
}

/// Roads are simplified to this on the piece, µm.
pub const SIMPLIFY: f64 = 200.0;

/// Service roads are left off a map wider than this, metres.
pub const SERVICE_MAX_M: f64 = 2_000.0;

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

/// Points along `line` (µm) no further than `tol` from it
/// (Douglas–Peucker).
fn simplify(line: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut stack = vec![(0, line.len() - 1)];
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
fn band(line: &[(f64, f64)], w: f64) -> Vec<Shape> {
    let at = line.iter().map(|&p| (p, w / 2.0));
    tapered(&at.collect::<Vec<_>>())
}

/// A band along `line`, at each of its points so far to either side, with
/// round ends and corners.
fn tapered(line: &[((f64, f64), f64)]) -> Vec<Shape> {
    let mut out = Vec::new();
    for s in line.windows(2) {
        let ((p, h), (q, g)) = (s[0], s[1]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = libm::hypot(dx, dy);
        if l < 1.0 {
            continue;
        }
        let (nx, ny) = (-dy / l, dx / l);
        let mut r = vec![
            pt(p.0 + nx * h, p.1 + ny * h),
            pt(q.0 + nx * g, q.1 + ny * g),
            pt(q.0 - nx * g, q.1 - ny * g),
            pt(p.0 - nx * h, p.1 - ny * h),
        ];
        if ll_core::flatten::area2(&r) < 0 {
            r.reverse();
        }
        out.push(vec![r]);
    }
    for &((x, y), h) in line {
        let mut r: Vec<Point> = (0..12)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 12.0;
                pt(x + h * libm::cos(a), y + h * libm::sin(a))
            })
            .collect();
        if ll_core::flatten::area2(&r) < 0 {
            r.reverse();
        }
        out.push(vec![r]);
    }
    out
}

/// `line` with points on it no farther apart than `step`, µm.
fn divided(line: &[(f64, f64)], step: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = line.first().copied().into_iter().collect();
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
fn nearest(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx, a.1 + t * dy)
}

/// Road ends that stop closer than `clear` (band edge to band edge, µm) to
/// another road, without touching it, extended to its centre line: a gap
/// that narrow can't be cut clean, and on a map it reads as a junction.
/// How many were joined.
fn snap_ends(
    lines: &mut [(Rank, Vec<(f64, f64)>)],
    width: &dyn Fn(Rank) -> f64,
    clear: f64,
) -> usize {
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
                    let gap = d - (width(*ri) + width(*rj)) / 2.0;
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

/// Road `bands` as one shape that cuts clean, in the window `win` with
/// `ring`, a ring of the frame.
fn settled(
    bands: &[Shape],
    win: &[Shape],
    ring: &[Shape],
    map: &Map,
) -> Result<Vec<Shape>, String> {
    let geometry = |e: OpError| e.to_string();
    let half_gap = map.min_gap / 2 + 20;
    let united = boolean(bands, &[], Bool::Union).map_err(geometry)?;
    let clipped = boolean(&united, win, Bool::Intersect).map_err(geometry)?;
    // Blocks narrower than a gap stay wood and their corners are
    // rounded (the roads closed by half a gap), and road thinner than
    // the wood's width rule is cut back (opened by its grain ellipse),
    // by turns until neither changes, the opening last: a street ending
    // a hair short of another road would otherwise be joined to it by a
    // thin waist. Both with a ring of frame, so where roads meet it
    // isn't an edge.
    let mut cur = boolean(&clipped, ring, Bool::Union).map_err(geometry)?;
    for _ in 0..4 {
        let closed = offset(
            &offset(&cur, half_gap, 10).map_err(geometry)?,
            -half_gap,
            10,
        )
        .map_err(geometry)?;
        let next =
            ll_gen::landscape::open_land(&closed, map.wall, &map.grain, 10).map_err(geometry)?;
        let moved = total_area2(&boolean(&next, &cur, Bool::Difference).map_err(geometry)?)
            + total_area2(&boolean(&cur, &next, Bool::Difference).map_err(geometry)?);
        cur = next;
        if moved == 0 {
            break;
        }
    }
    // A gap still narrower than the wood allows (two road ends a hair
    // apart) is filled: a disc of wood joining them, closed in so it
    // meets the roads smoothly. Checked as the validator will, but a
    // little more strictly, so that nothing on the edge passes here and
    // not there. And where two blocks nearly meet, closing them in puts a
    // sliver of road between them: `settle` makes it a road's width.
    let settle = |roads: &[Shape]| {
        ll_gen::tidy::settle(roads, map.wall, map.min_gap, &map.grain, 10).map_err(geometry)
    };
    cur = settle(&cur)?;
    for _ in 0..3 {
        let narrow = ll_core::validate::min_gap(&cur, map.min_gap + 40, 10).map_err(geometry)?;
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
        cur = settle(&boolean(&cur, &discs, Bool::Union).map_err(geometry)?)?;
    }
    Ok(cur)
}

/// The map's layers (back first) from `roads` (rank, (lat, lon) points),
/// and what was assumed, in words.
///
/// # Errors
/// A geometry failure, or no road crossing the window.
pub fn layers(
    roads: &[(Rank, Vec<(f64, f64)>)],
    water: &Water,
    map: &Map,
) -> Result<(Vec<DrawnLayer>, Vec<String>), String> {
    let geometry = |e: OpError| e.to_string();
    let half = f64::from(if map.h == 0 { map.w } else { map.w.min(map.h) } / 2 - map.rim);
    if half <= 0.0 || map.radius_m <= 0.0 {
        return Err("the map has no room inside its frame".to_owned());
    }
    let k = half / map.radius_m;
    let (lat0, lon0) = map.centre;
    let east = 111_320.0 * libm::cos(lat0.to_radians());
    let north = 110_574.0;
    let to = |(lat, lon): (f64, f64)| ((lon - lon0) * east * k, -(lat - lat0) * north * k);
    let services = 2.0 * map.radius_m <= SERVICE_MAX_M;
    let reach = half * 1.5;
    let wall = f64::from(map.wall);
    let width = |r: Rank| match r {
        Rank::Major => 2.0 * wall,
        Rank::Main => 1.5 * wall,
        Rank::Rail | Rank::Street | Rank::Service => wall + 100.0,
    };
    // The window, a millimetre into the frame so roads join it.
    let win: Vec<Shape> = vec![vec![outline(map, map.rim - 1_000)]];
    // The frame's inner edge, and a ring of frame outside it.
    let inner: Vec<Shape> = vec![vec![outline(map, map.rim)]];
    let frame_ring = boolean(
        &offset(&inner, 2 * (map.wall + map.min_gap), 10).map_err(geometry)?,
        &inner,
        Bool::Difference,
    )
    .map_err(geometry)?;
    let n = map.layers.clamp(2, 4);
    // The classes on each road layer: all, then dropping the finest.
    // The classes that cross the window, widest first: each road layer
    // drops the finest left, so no two layers are alike.
    let mut kept: Vec<Rank> = roads
        .iter()
        .filter(|(r, l)| {
            (*r != Rank::Service || services) && {
                // Its box overlaps the window's (a long straight road
                // may have points only at its ends, outside it).
                let (x0, y0, x1, y1) = l
                    .iter()
                    .map(|&p| to(p))
                    .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| {
                        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
                    });
                x0 <= half && x1 >= -half && y0 <= half && y1 >= -half
            }
        })
        .map(|(r, _)| *r)
        .collect::<std::collections::BTreeSet<Rank>>()
        .into_iter()
        .collect();
    let mut road_layers: Vec<Vec<Rank>> = Vec::new();
    for _ in 1..n {
        if kept.is_empty() {
            break;
        }
        road_layers.push(kept.clone());
        kept.pop();
    }
    let mut notes = Vec::new();
    let half_gap = map.min_gap / 2 + 20;
    // Water: holes through the back plate.
    let mut plate = vec![vec![outline(map, 0)]];
    let mut areas: Vec<Shape> = Vec::new();
    for line in &water.areas {
        let pts: Vec<(f64, f64)> = line.iter().map(|&p| to(p)).collect();
        if pts.iter().all(|p| p.0.abs() > reach || p.1.abs() > reach) {
            continue;
        }
        let mut r: Vec<Point> = simplify(&pts, SIMPLIFY)
            .into_iter()
            .map(|(x, y)| pt(x, y))
            .collect();
        r.dedup();
        if r.len() >= 3 {
            if ll_core::flatten::area2(&r) < 0 {
                r.reverse();
            }
            areas.push(vec![r]);
        }
    }
    for line in &water.rivers {
        let pts: Vec<(f64, f64)> = line.iter().map(|&p| to(p)).collect();
        if pts.iter().all(|p| p.0.abs() > reach || p.1.abs() > reach) {
            continue;
        }
        areas.extend(band(&simplify(&pts, SIMPLIFY), 3.0 * wall));
    }
    if !areas.is_empty() {
        // A wall clear of the frame, so the frame stays whole.
        let inside: Vec<Shape> = vec![vec![outline(map, map.rim + map.wall)]];
        let wet = boolean(
            &boolean(&areas, &[], Bool::Union).map_err(geometry)?,
            &inside,
            Bool::Intersect,
        )
        .map_err(geometry)?;
        let opened = |s: &[Shape]| -> Result<Vec<Shape>, String> {
            offset(&offset(s, -half_gap, 10).map_err(geometry)?, half_gap, 10).map_err(geometry)
        };
        // Water narrower than a gap is filled, land between waters thinner
        // than the wood's width rule is cut away, by turns, the land last.
        let mut wet = opened(&wet)?;
        for _ in 0..4 {
            let dry = boolean(&inside, &wet, Bool::Difference).map_err(geometry)?;
            let dry = boolean(&dry, &frame_ring, Bool::Union).map_err(geometry)?;
            let kept =
                ll_gen::landscape::open_land(&dry, map.wall, &map.grain, 10).map_err(geometry)?;
            let next = opened(&boolean(&inside, &kept, Bool::Difference).map_err(geometry)?)?;
            let moved = total_area2(&boolean(&next, &wet, Bool::Difference).map_err(geometry)?)
                + total_area2(&boolean(&wet, &next, Bool::Difference).map_err(geometry)?);
            wet = next;
            if moved == 0 {
                break;
            }
        }
        let wet: Vec<Shape> = wet
            .into_iter()
            .filter(|w| total_area2(std::slice::from_ref(w)) / 2 >= ll_gen::web::HOLE_MIN)
            .collect();
        if !wet.is_empty() {
            notes.push(format!(
                "{} of water cut through the back plate",
                ll_model::words::count(wet.len(), "stretch")
            ));
            plate = boolean(&plate, &wet, Bool::Difference).map_err(geometry)?;
        }
    }
    let mut out: Vec<DrawnLayer> = vec![("Back plate".to_owned(), rings(&plate))];
    // Told once for the whole map: the first road layer has every road that
    // the others have.
    let (mut short, mut loose) = (0, 0);
    for ranks in road_layers {
        let mut lines: Vec<(Rank, Vec<(f64, f64)>)> = Vec::new();
        for (r, line) in roads {
            if !ranks.contains(r) {
                continue;
            }
            let pts: Vec<(f64, f64)> = line.iter().map(|&p| to(p)).collect();
            if pts.iter().all(|p| p.0.abs() > reach || p.1.abs() > reach) {
                continue;
            }
            lines.push((*r, simplify(&pts, SIMPLIFY)));
        }
        let ends = snap_ends(&mut lines, &width, f64::from(map.min_gap) + wall);
        short = short.max(ends);
        let mut bands = Vec::new();
        for (r, line) in &lines {
            bands.extend(band(line, width(*r)));
        }
        if bands.is_empty() {
            continue;
        }
        let mut cur = settled(&bands, &win, &frame_ring, map)?;
        // Then how far what hangs by a road reaches is known.
        let held = Hold::new(&cur, &[], &[], map.wall);
        if let Some(held) = held.filter(|h| !h.hanging().is_empty()) {
            let bands = lines.iter().flat_map(|(r, line)| {
                let at = divided(line, 2.0 * wall).into_iter();
                let half = |p| width(*r).max(neck(held.beyond(p), wall)) / 2.0;
                tapered(&at.map(|p| (p, half(p))).collect::<Vec<_>>())
            });
            cur = settled(&bands.collect::<Vec<_>>(), &win, &frame_ring, map)?;
        }
        let roads_in = boolean(&cur, &win, Bool::Intersect).map_err(geometry)?;
        // Pieces the crop leaves loose (not reaching the window's edge) go.
        let edge = boolean(
            &win,
            &offset(&win, -2_000, 10).map_err(geometry)?,
            Bool::Difference,
        )
        .map_err(geometry)?;
        let mut joined = Vec::new();
        for piece in roads_in {
            let one = std::slice::from_ref(&piece);
            if boolean(one, &edge, Bool::Intersect)
                .map_err(geometry)?
                .is_empty()
            {
                loose += 1;
            } else {
                joined.push(piece);
            }
        }
        if total_area2(&joined) == 0 {
            continue;
        }
        // Named by the finest class actually on it.
        let name = match lines.iter().map(|(r, _)| *r).max() {
            Some(Rank::Major) => "Motorways",
            Some(Rank::Main) => "Main roads",
            Some(Rank::Rail) => "Main roads and rail",
            Some(Rank::Street) => "Streets",
            _ => "All roads",
        };
        out.push((name.to_owned(), rings(&joined)));
    }
    if out.len() < 2 {
        return Err("no road crosses the map's window: check the centre and radius".to_owned());
    }
    if short > 0 {
        notes.push(format!(
            "{} stopping a hair short of another road joined to it",
            count(short, "road end")
        ));
    }
    if loose > 0 {
        notes.push(format!(
            "{} left loose by the crop, left off",
            count(loose, "road piece")
        ));
    }
    notes.push(format!(
        "{} m from the centre to the window's edge: 1 mm on the piece is {:.1} m",
        libm::round(map.radius_m),
        1_000.0 / k
    ));
    Ok((out, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::profiles;
    use ll_model::project::Assembly;
    use ll_model::units::Um;

    /// A grid of streets 100 m apart round (51.5, 0), with a main road
    /// across and a motorway slanting through.
    fn town() -> Vec<(Rank, Vec<(f64, f64)>)> {
        let (lat0, lon0): (f64, f64) = (51.5, 0.0);
        let dlat = 100.0 / 110_574.0;
        let dlon = 100.0 / (111_320.0 * libm::cos(lat0.to_radians()));
        let mut roads = Vec::new();
        for i in -8..=8 {
            let f = f64::from(i);
            roads.push((
                Rank::Street,
                vec![
                    (lat0 + f * dlat, lon0 - 9.0 * dlon),
                    (lat0 + f * dlat, lon0 + 9.0 * dlon),
                ],
            ));
            roads.push((
                Rank::Street,
                vec![
                    (lat0 - 9.0 * dlat, lon0 + f * dlon),
                    (lat0 + 9.0 * dlat, lon0 + f * dlon),
                ],
            ));
        }
        roads.push((
            Rank::Main,
            vec![
                (lat0 + 0.5 * dlat, lon0 - 9.0 * dlon),
                (lat0 + 0.5 * dlat, lon0 + 9.0 * dlon),
            ],
        ));
        roads.push((
            Rank::Major,
            vec![
                (lat0 - 9.0 * dlat, lon0 - 7.0 * dlon),
                (lat0 + 9.0 * dlat, lon0 + 6.0 * dlon),
            ],
        ));
        // A short stub alone in the middle of a block: loose, left off.
        roads.push((
            Rank::Street,
            vec![
                (lat0 + 0.3 * dlat, lon0 + 0.3 * dlon),
                (lat0 + 0.35 * dlat, lon0 + 0.3 * dlon),
            ],
        ));
        roads
    }

    #[test]
    fn a_town_map_is_layered_by_road_class_and_cuts_clean() {
        let map = Map {
            w: 200_000,
            h: 0,
            rim: 18_000,
            centre: (51.5, 0.0),
            radius_m: 600.0,
            layers: 4,
            wall: 2_500,
            min_gap: 2_500,
            grain: ll_gen::family::Grain::PLY,
        };
        let (layers, notes) =
            layers(&town(), &Water::default(), &map).unwrap_or_else(|e| unreachable!("{e}"));
        let names: Vec<&str> = layers.iter().map(|l| l.0.as_str()).collect();
        // A layer per class the town has (no service roads, no rail),
        // each dropping the finest: the motorway alone in front.
        assert_eq!(names, ["Back plate", "Streets", "Main roads", "Motorways"]);
        assert!(
            notes.iter().any(|n| n.contains("1 mm on the piece is")),
            "{notes:?}"
        );
        let b = crate::byo::piece(
            &layers,
            Assembly::Spaced {
                gap: Um::new_checked(6_000).unwrap_or(Um::ZERO),
            },
            crate::byo::Opts {
                frame: crate::byo::Frame::Border,
                bridge: crate::byo::Bridge::None,
            },
        )
        .unwrap_or_else(|e| unreachable!("{e}"));
        let e = Evaluator::new(1 << 29)
            .evaluate(&b.piece, profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        let bad: Vec<_> = e
            .issues
            .iter()
            .filter(|i| i.finding.code.severity() != ll_model::issue::Severity::Info)
            .map(|i| (i.index, i.finding.code, i.finding.at))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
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
