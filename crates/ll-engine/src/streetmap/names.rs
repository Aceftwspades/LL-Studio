//! **Street names** (PLAN M7): written along the middle of the roads that
//! have room for them, in single strokes to score
//! ([`ll_gen::lettering`]).
//!
//! - **Which roads:** motorways and main roads, or every street as well
//!   ([`Which`]). Rail and service roads have none. The capitals are half as
//!   high as the road is wide, but at least [`CAP`], or they can't be read.
//! - **Where:** on the foremost layer that has the road, clear of its edges
//!   and of whatever stands in front. Of all the places along a road
//!   the straightest, and of those one near the middle of the stretch, but
//!   sooner beside a crossing than on it. Names read from the left or, along
//!   a road that goes up the map, from below.
//! - **Once:** each name or number is on the map once, the widest roads'
//!   first, and of those the longest's. Two carriageways grown together have
//!   it between them.
//! - **Too long a name** is tried shortened ("St" for "Street"), then the
//!   road's number. What finds no place is told of.

use super::{
    Drawn, Map, Onto, P, SIMPLIFY, comes_within, nearest, outline, simplify, width, window_reach,
};
use ll_core::geom::Point;
use ll_core::raster::Depth;
use ll_gen::lettering;
use ll_model::geo::{Called, Line, Road};
use ll_model::project::Piece;
use ll_model::words::count;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How high a name's capitals are, at least and at most, µm.
const CAP: (f64, f64) = (1_600.0, 3_000.0);

/// How much of the road there has to be on either side of them, µm. (Half of
/// that where a name cuts a corner.)
const BESIDE: f64 = 500.0;

/// How far they keep from the frame, which stands in front, µm.
const INSIDE: i32 = 1_500;

/// How far two names keep apart, µm.
const APART: f64 = 2_000.0;

/// A road is followed in steps of this, µm.
const STEP: f64 = 500.0;

/// How far a letter may turn from the one before it, radians (15°).
const TURN: f64 = 0.27;

/// And all of them together (90°).
const BEND: f64 = 1.57;

/// A line to score, µm from the middle of the piece, y down: closed if it
/// ends where it begins.
pub type Stroke = Vec<(i32, i32)>;

/// Which of a map's roads have their names written on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    /// None.
    #[default]
    None,
    /// Motorways and main roads.
    Main,
    /// These and the streets.
    All,
}

/// The names along a map's roads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// What's scored on each of the map's layers, back first.
    pub lines: Vec<Vec<Stroke>>,
    /// Which roads have their names, in words, if they were to have them.
    pub note: Option<String>,
}

impl Names {
    /// Puts them on `piece`, which is made of the map's layers.
    pub fn onto(&self, piece: &mut Piece) {
        for (layer, lines) in piece.layers.iter_mut().zip(&self.lines) {
            if let Some(band) = Arc::make_mut(layer).bands.first_mut()
                && !lines.is_empty()
            {
                *band = ll_model::imported::with_names(band, lines);
            }
        }
    }
}

/// How a road's name is written.
#[derive(Clone, Copy)]
struct Size {
    /// How high its capitals are, µm.
    cap: f64,
    /// How far they keep from the road's edges at least, µm.
    clear: f64,
}

/// How the names of such roads are written, if they are.
fn size(road: Road, which: Which, map: &Map) -> Option<Size> {
    let has = match road {
        Road::Major | Road::Main => which != Which::None,
        Road::Street => which == Which::All,
        Road::Rail | Road::Service => false,
    };
    let wide = width(road, map);
    let cap = (wide / 2.0).clamp(CAP.0, CAP.1);
    let beside = (wide - cap) / 2.0;
    (has && beside >= BESIDE).then(|| Size {
        cap,
        clear: beside.min(2.0 * BESIDE) / 2.0,
    })
}

/// Words that are written shorter where there's no room.
const SHORTER: &[(&str, &str)] = &[
    ("street", "St"),
    ("avenue", "Ave"),
    ("road", "Rd"),
    ("boulevard", "Blvd"),
    ("drive", "Dr"),
    ("lane", "Ln"),
    ("parkway", "Pkwy"),
    ("highway", "Hwy"),
    ("expressway", "Expy"),
    ("freeway", "Fwy"),
    ("place", "Pl"),
    ("square", "Sq"),
    ("court", "Ct"),
    ("terrace", "Ter"),
    ("crescent", "Cres"),
    ("north", "N"),
    ("south", "S"),
    ("east", "E"),
    ("west", "W"),
    ("straße", "Str."),
    ("strasse", "Str."),
    ("platz", "Pl."),
    ("avenida", "Av."),
    ("carretera", "Ctra."),
    ("viale", "V.le"),
    ("corso", "C.so"),
    ("piazza", "P.za"),
    ("ulica", "ul."),
    ("aleja", "al."),
    ("улица", "ул."),
    ("проспект", "пр."),
    ("проезд", "пр."),
    ("переулок", "пер."),
    ("набережная", "наб."),
    ("площадь", "пл."),
    ("бульвар", "бул."),
    ("шоссе", "ш."),
];

/// What a name ends in that's written shorter in one word with it.
const ENDS: &[(&str, &str)] = &[("straße", "str."), ("strasse", "str."), ("straat", "str.")];

/// `name` written shorter, if it can be: without what's in brackets, and with
/// the usual short words for the first and the last.
fn shorter(name: &str) -> Option<String> {
    let bare = name.split('(').next().unwrap_or(name).trim();
    let words: Vec<&str> = bare.split_whitespace().collect();
    let last = words.len().checked_sub(1)?;
    let short = |(k, word): (usize, &&str)| -> String {
        let lower = word.to_lowercase();
        if k != 0 && k != last {
            return (*word).to_owned();
        }
        // French puts the word for it first, and shortens it otherwise.
        let first = match lower.as_str() {
            "avenue" => Some("Av."),
            "boulevard" => Some("Bd"),
            _ => None,
        };
        let whole = SHORTER.iter().find(|s| s.0 == lower && last > 0);
        let whole = first.filter(|_| k == 0 && last > 0).or(whole.map(|s| s.1));
        let end = || {
            let (long, short) = ENDS.iter().find(|e| lower.ends_with(e.0))?;
            let kept = word.chars().count().saturating_sub(long.chars().count());
            let kept: String = word.chars().take(kept).collect();
            (!kept.is_empty()).then(|| kept + short)
        };
        whole
            .map(str::to_owned)
            .or_else(end)
            .unwrap_or_else(|| (*word).to_owned())
    };
    let short: Vec<String> = words.iter().enumerate().map(short).collect();
    let short = short.join(" ");
    (short.chars().count() < name.chars().count()).then_some(short)
}

/// What can be written on a road that's `called` so, best first: its name,
/// that written shorter, its number.
fn texts(called: &Called) -> Vec<String> {
    let known = |t: &String| !t.trim().is_empty() && lettering::line(t, CAP.0).is_ok();
    let name = called.names.iter().find(|n| known(n));
    let short = name.and_then(|n| shorter(n)).filter(|t| known(t));
    let number = called.number.iter().filter(|t| known(t));
    let all = name.cloned().into_iter().chain(short);
    all.chain(number.cloned()).collect()
}

fn far((ax, ay): P, (bx, by): P) -> f64 {
    libm::hypot(bx - ax, by - ay)
}

/// How far the way `b` turns from the way `a`, radians.
fn turn(a: P, b: P) -> f64 {
    libm::atan2(a.0 * b.1 - a.1 * b.0, a.0 * b.0 + a.1 * b.1)
}

/// `ways` joined end to end where they meet, each to the one that goes on the
/// straightest: a street is mapped in many pieces, and at a fork both of its
/// carriageways have its name.
fn joined(ways: &[Vec<P>]) -> Vec<Vec<P>> {
    // An end: of which way, and whether it's its last place.
    type End = (usize, bool);
    let place = |(w, last): End| {
        if last {
            ways[w][ways[w].len() - 1]
        } else {
            ways[w][0]
        }
    };
    // Which way it goes there from the end, looked at a little farther on.
    let onward = |e: End| -> P {
        let from = place(e);
        let on = |p: &&P| far(from, **p) > 1_000.0;
        let to = if e.1 {
            ways[e.0].iter().rev().find(on)
        } else {
            ways[e.0].iter().find(on)
        };
        let to = to.copied().unwrap_or_else(|| place((e.0, !e.1)));
        (to.0 - from.0, to.1 - from.1)
    };
    let mut meet: BTreeMap<(u64, u64), Vec<End>> = BTreeMap::new();
    for e in (0..ways.len()).flat_map(|w| [(w, false), (w, true)]) {
        let (x, y) = place(e);
        meet.entry((x.to_bits(), y.to_bits())).or_default().push(e);
    }
    let mut pairs: Vec<(f64, End, End)> = Vec::new();
    for ends in meet.values() {
        for (k, &a) in ends.iter().enumerate() {
            for &b in ends[k + 1..].iter().filter(|b| b.0 != a.0) {
                let (x, y) = onward(a);
                pairs.push((turn((-x, -y), onward(b)).abs(), a, b));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut next: BTreeMap<End, End> = BTreeMap::new();
    for (bent, a, b) in pairs {
        if bent < core::f64::consts::FRAC_PI_3 && !next.contains_key(&a) && !next.contains_key(&b) {
            next.insert(a, b);
            next.insert(b, a);
        }
    }
    let mut done = vec![false; ways.len()];
    let mut out = Vec::new();
    // From the ends nothing goes on from, then what's left: rings.
    let ends = (0..ways.len()).flat_map(|w| [(w, false), (w, true)]);
    let loose = ends.filter(|e| !next.contains_key(e));
    for start in loose.chain((0..ways.len()).map(|w| (w, false))) {
        let (mut path, mut at): (Vec<P>, Option<End>) = (Vec::new(), Some(start));
        while let Some((w, last)) = at.filter(|e| !done[e.0]) {
            done[w] = true;
            let on = usize::from(!path.is_empty());
            if last {
                path.extend(ways[w].iter().rev().skip(on));
            } else {
                path.extend(ways[w].iter().skip(on));
            }
            at = next.get(&(w, !last)).copied();
        }
        if path.len() > 1 {
            out.push(path);
        }
    }
    out
}

/// `path` with a place every [`STEP`].
fn evenly(path: &[P]) -> Vec<P> {
    let mut out: Vec<P> = path.first().copied().into_iter().collect();
    // How far it is to the next one.
    let mut to = STEP;
    for s in path.windows(2) {
        let long = far(s[0], s[1]);
        while to <= long {
            let t = to / long;
            out.push((
                s[0].0 + (s[1].0 - s[0].0) * t,
                s[0].1 + (s[1].1 - s[0].1) * t,
            ));
            to += STEP;
        }
        to -= long;
    }
    out
}

/// `path` with its corners eased: each place the mean of those up to `by`
/// steps before and after it.
fn eased(path: &[P], by: usize) -> Vec<P> {
    let last = path.len().saturating_sub(1);
    let at = |i: usize| {
        let by = by.min(i).min(last - i);
        let some = &path[i - by..=i + by];
        let sum = some.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        #[expect(clippy::cast_precision_loss, reason = "a handful of places")]
        let n = some.len() as f64;
        (sum.0 / n, sum.1 / n)
    };
    (0..path.len()).map(at).collect()
}

/// `path` moved half way to the nearest of `others` where that's within
/// `near`: between two carriageways whose bands are one.
fn between(path: &[P], others: &[&Vec<P>], near: f64) -> Vec<P> {
    let at = |i: usize| {
        let p = path[i];
        let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(path.len() - 1)]);
        let long = far(a, b).max(1.0);
        let way = ((b.0 - a.0) / long, (b.1 - a.1) / long);
        let sides = others.iter().flat_map(|l| l.windows(2));
        let all = sides.map(|s| nearest(p, s[0], s[1]));
        let to = all.min_by(|a, b| far(p, *a).total_cmp(&far(p, *b)));
        let Some(q) = to.filter(|q| far(p, *q) < near) else {
            return p;
        };
        // (Across the road, not along it.)
        let half = ((q.1 - p.1) * way.0 - (q.0 - p.0) * way.1) / 2.0;
        (p.0 - way.1 * half, p.1 + way.0 * half)
    };
    (0..path.len()).map(at).collect()
}

/// A name on the map: how high it is, and the places its middle line goes by.
struct Written {
    cap: f64,
    along: Vec<P>,
}

/// A place for a name.
struct Spot {
    /// On which layer.
    layer: usize,
    /// Each letter's middle, and which way it runs.
    letters: Vec<(P, P)>,
    /// Along what.
    along: Vec<P>,
    /// What's to be said against it.
    cost: f64,
}

/// Where the map's roads can be written on.
struct Room<'a> {
    /// See [`seen`].
    layers: &'a [(usize, Depth)],
    written: &'a [Written],
}

impl Room<'_> {
    /// The best place for `text` along `path`, the middle of a road.
    fn spot(&self, text: &lettering::Line, size: Size, path: &[P]) -> Option<Spot> {
        let cap = size.cap;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a name's length in steps"
        )]
        let long = (text.width / STEP).ceil() as usize;
        if path.len() <= long {
            return None;
        }
        let apart = |p: P, w: &Written| {
            let least = f64::midpoint(cap, w.cap) + APART;
            w.along.iter().all(|q| far(p, *q) >= least)
        };
        let free: Vec<bool> = path
            .iter()
            .map(|&p| self.written.iter().all(|w| apart(p, w)))
            .collect();
        let mut best: Option<Spot> = None;
        for (layer, depth) in self.layers {
            let room = |k: usize| free[k] && depth.at(path[k]) >= cap / 2.0 + size.clear;
            let mut from = 0;
            while from < path.len() {
                if !room(from) {
                    from += 1;
                    continue;
                }
                let end = (from..path.len()).find(|&k| !room(k)).unwrap_or(path.len());
                let run = &path[from..end];
                // Where there's a crossing: the wood goes farther than it
                // does along the road.
                let mut wide: Vec<f64> = run.iter().map(|&p| depth.at(p)).collect();
                wide.sort_by(f64::total_cmp);
                let usual = wide[wide.len() / 2];
                let crossing = |p: &&P| depth.at(**p) > 1.25 * usual;
                from = end;
                if run.len() <= long {
                    continue;
                }
                let turned: Vec<P> = run.iter().rev().copied().collect();
                for run in [run, &turned[..]] {
                    for k in (0..run.len() - long).step_by(2) {
                        let Some((letters, bend)) = set(text, cap, &run[k..]) else {
                            continue;
                        };
                        // How far its middle is from the stretch's.
                        #[expect(clippy::cast_precision_loss, reason = "steps along a road")]
                        let off = (2 * k + long).abs_diff(run.len()) as f64 / 2.0 * STEP;
                        let along = &run[k..=k + long];
                        // And how much of it is on a crossing.
                        #[expect(clippy::cast_precision_loss, reason = "steps along a road")]
                        let on = along.iter().filter(crossing).count() as f64 / along.len() as f64;
                        let cost = bend + off / 100_000.0 + 0.4 * on;
                        if best.as_ref().is_none_or(|b| cost < b.cost) {
                            best = Some(Spot {
                                layer: *layer,
                                letters,
                                along: along.to_vec(),
                                cost,
                            });
                        }
                    }
                }
            }
        }
        best
    }
}

/// `text` along the start of `path`: each letter's middle and which way it
/// runs, and how far they turn in all; `None` where it would be upside down or
/// bend too much to be read.
fn set(text: &lettering::Line, cap: f64, path: &[P]) -> Option<(Vec<(P, P)>, f64)> {
    let at = |s: f64| -> P {
        let k = (s / STEP).max(0.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a step along a road"
        )]
        let i = (k as usize).min(path.len() - 2);
        #[expect(clippy::cast_precision_loss, reason = "a step along a road")]
        let t = (k - i as f64).min(1.0);
        let (a, b) = (path[i], path[i + 1]);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    };
    let way = |a: P, b: P| {
        let long = far(a, b).max(1e-9);
        ((b.0 - a.0) / long, (b.1 - a.1) / long)
    };
    // Upright, or leaning up to 100° back: along a road that goes up the map
    // all of them read from below, whichever way it leans.
    let whole = way(at(0.0), at(text.width));
    let lean = libm::atan2(whole.1, whole.0).to_degrees();
    if !(-100.0..80.0).contains(&lean) {
        return None;
    }
    let mut out: Vec<(P, P)> = Vec::with_capacity(text.letters.len());
    let mut bend = 0.0;
    for l in &text.letters {
        let (middle, half) = (l.at + l.wide / 2.0, (l.wide / 2.0).max(0.4 * cap));
        let runs = way(at(middle - half), at(middle + half));
        if let Some((_, before)) = out.last() {
            let by = turn(*before, runs).abs();
            bend += by;
            if by > TURN || bend > BEND {
                return None;
            }
        }
        out.push((at(middle), runs));
    }
    Some((out, bend))
}

/// The strokes of `text`, its letters set so.
fn strokes(text: &lettering::Line, cap: f64, letters: &[(P, P)]) -> Vec<Stroke> {
    let mut out = Vec::new();
    for (l, &(at, way)) in text.letters.iter().zip(letters) {
        let put = |&(x, y): &P| {
            let (along, up) = (x - l.wide / 2.0, y - cap / 2.0);
            let p = (
                at.0 + along * way.0 + up * way.1,
                at.1 + along * way.1 - up * way.0,
            );
            #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
            let p = (p.0.round() as i32, p.1.round() as i32);
            p
        };
        out.extend(
            l.strokes
                .iter()
                .map(|s| s.iter().map(put).collect::<Stroke>()),
        );
    }
    out
}

/// The roads of one name.
struct Street {
    /// What can be written on them, best first.
    texts: Vec<String>,
    /// Their lines, by class.
    ways: BTreeMap<Road, Vec<Vec<P>>>,
}

/// Where one name can go.
struct Along {
    texts: Vec<String>,
    /// The middles of its roads, by class, the widest first.
    middles: Vec<(Road, Vec<Vec<P>>)>,
    /// How far they go on the map, µm.
    long: f64,
}

impl Along {
    fn of(street: Street, map: &Map) -> Self {
        let reach = window_reach(map);
        let middles = street.ways.iter().map(|(&road, ways)| {
            let lines = joined(ways);
            let near = width(road, map) + f64::from(map.min_gap);
            // Corners are cut by about as much as a letter is high.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a letter's height in steps"
            )]
            let by = (width(road, map) / 2.0 / STEP).round() as usize;
            let middle = |k: usize| {
                let others = lines.iter().enumerate().filter(|(j, _)| *j != k);
                let others: Vec<&Vec<P>> = others.map(|(_, l)| l).collect();
                let path = between(&evenly(&lines[k]), &others, near);
                evenly(&eased(&eased(&path, by), by))
            };
            (road, (0..lines.len()).map(middle).collect())
        });
        let middles: Vec<(Road, Vec<Vec<P>>)> = middles.collect();
        let places = middles.iter().flat_map(|(_, paths)| paths.iter().flatten());
        let here = places.filter(|p| far(**p, (0.0, 0.0)) < reach).count();
        #[expect(clippy::cast_precision_loss, reason = "steps along a road")]
        let long = here as f64 * STEP;
        Self {
            texts: street.texts,
            middles,
            long,
        }
    }

    /// The widest class of its roads.
    fn widest(&self) -> Option<Road> {
        self.middles.first().map(|m| m.0)
    }
}

/// The roads that are to have their names, by name; and how many there are
/// whose names can't be lettered.
fn streets(
    roads: &[(Road, Line)],
    called: &[Called],
    which: Which,
    map: &Map,
) -> (Vec<Street>, usize) {
    let onto = Onto::new(map);
    let reach = window_reach(map);
    let mut streets: BTreeMap<String, Street> = BTreeMap::new();
    let mut unknown: BTreeSet<&str> = BTreeSet::new();
    for ((road, line), called) in roads.iter().zip(called) {
        if size(*road, which, map).is_none() || line.len() < 2 {
            continue;
        }
        let line = simplify(&onto.line(line), SIMPLIFY);
        if !comes_within(&line, reach) {
            continue;
        }
        let texts = texts(called);
        if let Some(first) = texts.first() {
            let new = || Street {
                texts: texts.clone(),
                ways: BTreeMap::new(),
            };
            let street = streets.entry(first.to_uppercase()).or_insert_with(new);
            street.ways.entry(*road).or_default().push(line);
        } else if let Some(name) = called.names.first() {
            unknown.insert(name);
        }
    }
    (streets.into_values().collect(), unknown.len())
}

/// For each of the layers of roads that are `drawn` which it is, and how far
/// the places of it that are seen are from their edges.
fn seen(drawn: &Drawn, map: &Map) -> Vec<(usize, Depth)> {
    let at = |p: &(i32, i32)| Point::new(p.0, p.1);
    let rings = |r: &Vec<(i32, i32)>| -> Vec<Point> { r.iter().map(at).collect() };
    let wood = drawn
        .layers
        .iter()
        .map(|(_, r)| r.iter().map(rings).collect());
    let wood: Vec<Vec<Vec<Point>>> = wood.collect();
    let window = [outline(map, map.rim + INSIDE)];
    let corner = Point::new(map.w / 2, if map.h == 0 { map.w } else { map.h } / 2);
    let frame = (Point::new(-corner.x, -corner.y), corner);
    let layer = |k: usize| {
        let front: Vec<&[Vec<Point>]> = wood[k + 1..].iter().map(Vec::as_slice).collect();
        (k, Depth::new(frame, 150, &[&window, &wood[k]], &front))
    };
    (1..wood.len()).map(layer).collect()
}

/// The names of the `roads` (class, places), which are `called` so in the
/// same order, on the map that's `drawn` of them.
#[must_use]
pub fn street_names(
    roads: &[(Road, Line)],
    called: &[Called],
    which: Which,
    drawn: &Drawn,
    map: &Map,
) -> Names {
    let mut out = Names {
        lines: vec![Vec::new(); drawn.layers.len()],
        note: None,
    };
    if which == Which::None {
        return out;
    }
    let (streets, unknown) = streets(roads, called, which, map);
    let mut all: Vec<Along> = streets.into_iter().map(|s| Along::of(s, map)).collect();
    all.sort_by(|a, b| {
        let wider = a.widest().cmp(&b.widest());
        wider.then(b.long.total_cmp(&a.long))
    });
    let layers = seen(drawn, map);
    let mut written: Vec<Written> = Vec::new();
    let mut said: BTreeSet<String> = BTreeSet::new();
    let mut left = 0;
    for along in &all {
        let room = Room {
            layers: &layers,
            written: &written,
        };
        let mut found = None;
        // (Its number is on the map already, on another part of that road.)
        let texts = along.texts.iter();
        let texts = texts.filter(|t| !said.contains(&t.to_uppercase()));
        'place: for text in texts {
            for (road, paths) in &along.middles {
                let Some(size) = size(*road, which, map) else {
                    continue;
                };
                let Ok(line) = lettering::line(text, size.cap) else {
                    continue;
                };
                let spots = paths.iter().filter_map(|p| room.spot(&line, size, p));
                if let Some(spot) = spots.min_by(|a, b| a.cost.total_cmp(&b.cost)) {
                    found = Some((text, line, size.cap, spot));
                    break 'place;
                }
            }
        }
        let Some((text, line, cap, spot)) = found else {
            left += 1;
            continue;
        };
        said.insert(text.to_uppercase());
        out.lines[spot.layer].extend(strokes(&line, cap, &spot.letters));
        written.push(Written {
            cap,
            along: spot.along,
        });
    }
    out.note = Some(told(which, written.len(), left, unknown));
    out
}

/// What there's to say about `named` roads, those there's no room to name and
/// those whose names can't be lettered.
fn told(which: Which, named: usize, left: usize, unknown: usize) -> String {
    if named + left + unknown == 0 {
        let road = if which == Which::Main {
            "main road"
        } else {
            "road"
        };
        return format!("No {road} here has its name in the file");
    }
    let mut all = vec![format!("{} named", count(named, "road"))];
    if left > 0 {
        all.push(format!("{left} too short or winding for their names"));
    }
    if unknown > 0 {
        all.push(format!(
            "{unknown} with names in letters LL Studio doesn't have"
        ));
    }
    all.join(", ")
}

#[cfg(test)]
mod tests {
    use super::super::tests::{drawn, line, map};
    use super::*;
    use crate::byo;
    use crate::shore::holds;
    use ll_model::geo::Water;
    use ll_model::project::Assembly;
    use ll_model::units::Um;

    fn called(name: &str) -> Called {
        Called {
            names: vec![name.to_owned()],
            number: None,
        }
    }

    /// The names of `roads` on their [`map`], and that.
    fn named(roads: &[((Road, Line), Called)], which: Which) -> (Drawn, Names) {
        let (roads, called): (Vec<_>, Vec<_>) = roads.iter().cloned().unzip();
        let drawn = drawn(&roads, &Water::default(), &map());
        let names = street_names(&roads, &called, which, &drawn, &map());
        (drawn, names)
    }

    /// A town of four streets, a main road, a motorway, a railway and a lane,
    /// each with its name.
    fn town() -> Vec<((Road, Line), Called)> {
        use Road::{Main, Major, Rail, Service, Street};
        let across = |y: f64| line(&[(-900.0, y), (900.0, y)]);
        let up = |x: f64| line(&[(x, -900.0), (x, 900.0)]);
        [
            (Street, across(300.0), "Elm Street"),
            (Street, across(-300.0), "Oak Street"),
            (Street, up(-300.0), "Station Road"),
            (Street, up(300.0), "Church Lane"),
            (Main, across(0.0), "High Street"),
            (Major, up(0.0), "Orbital"),
            (Rail, across(150.0), "Great Northern"),
            (Service, across(-150.0), "Back Lane"),
        ]
        .map(|(road, line, name)| ((road, line), called(name)))
        .to_vec()
    }

    /// The box round some strokes: from the left, from the top, how wide and
    /// how high, µm.
    fn box_of(strokes: &[Stroke]) -> (i32, i32, i32, i32) {
        let all = || strokes.iter().flatten();
        let (x0, x1) = (all().map(|p| p.0).min(), all().map(|p| p.0).max());
        let (y0, y1) = (all().map(|p| p.1).min(), all().map(|p| p.1).max());
        let (x0, y0) = (x0.unwrap_or(0), y0.unwrap_or(0));
        (x0, y0, x1.unwrap_or(0) - x0, y1.unwrap_or(0) - y0)
    }

    fn piece(of: &Drawn) -> Piece {
        let gap = Um::new_checked(6_000).unwrap_or(Um::ZERO);
        let opts = byo::Opts {
            frame: byo::Frame::Border,
            bridge: of.bridge,
            across: None,
        };
        let made = byo::piece(&of.layers, Assembly::Spaced { gap }, opts);
        made.unwrap_or_else(|e| unreachable!("{e}")).piece
    }

    #[test]
    fn every_road_has_its_name_where_its_seen() {
        let (drawn, names) = named(&town(), Which::All);
        assert_eq!(names.note.as_deref(), Some("6 roads named"));
        assert_eq!(names.lines.len(), drawn.layers.len());
        // The streets' on the layer of all the roads, the main road's and the
        // motorway's each on the foremost that has it, none on the plate.
        let layers: Vec<&str> = drawn.layers.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(
            layers,
            [
                "Back plate",
                "All roads",
                "Main roads and rail",
                "Motorways"
            ]
        );
        let strokes = |name: &str| {
            let line = lettering::line(name, 1_600.0);
            let line = line.unwrap_or_else(|c| unreachable!("{c}"));
            line.letters.iter().map(|l| l.strokes.len()).sum::<usize>()
        };
        let streets = ["Elm Street", "Oak Street", "Station Road", "Church Lane"];
        let of: Vec<usize> = names.lines.iter().map(Vec::len).collect();
        let streets = streets.map(strokes).iter().sum::<usize>();
        assert_eq!(of, [0, streets, strokes("High Street"), strokes("Orbital")]);
        // Everywhere on wood that nothing in front covers, and clear of its
        // edges.
        let ring = |r: &Vec<(i32, i32)>| r.iter().map(|&(x, y)| Point::new(x, y)).collect();
        let wood = |k: usize| vec![drawn.layers[k].1.iter().map(ring).collect::<Vec<_>>()];
        for (k, lines) in names.lines.iter().enumerate().skip(1) {
            let (own, front) = (wood(k), (k + 1..drawn.layers.len()).map(wood));
            let front: Vec<_> = front.collect();
            for &(x, y) in lines.iter().flatten() {
                let (x, y) = (f64::from(x), f64::from(y));
                for (dx, dy) in [
                    (0.0, 0.0),
                    (250.0, 0.0),
                    (-250.0, 0.0),
                    (0.0, 250.0),
                    (0.0, -250.0),
                ] {
                    let p = (x + dx, y + dy);
                    let seen = holds(&own, p) && front.iter().all(|f| !holds(f, p));
                    assert!(seen, "layer {k} at {p:?}");
                }
            }
        }
        // The main road's lies along it, as high as half its width; the
        // motorway's reads from below.
        let (_, y, wide, high) = box_of(&names.lines[2]);
        assert!((high - 1_875).abs() < 3, "{high}");
        assert!(wide > 10_000 && (y + high / 2).abs() < 60, "{y}");
        let (x, _, wide, high) = box_of(&names.lines[3]);
        assert!((wide - 2_500).abs() < 3, "{wide}");
        assert!(high > 10_000 && (x + wide / 2).abs() < 60, "{x}");
        let first = &names.lines[3][0];
        assert!(first.iter().all(|p| p.1 > 0), "it starts at the bottom");
    }

    #[test]
    fn only_the_main_roads_or_none() {
        let (_, names) = named(&town(), Which::Main);
        assert_eq!(names.note.as_deref(), Some("2 roads named"));
        assert!(names.lines[1].is_empty() && !names.lines[2].is_empty());
        let (drawn, names) = named(&town(), Which::None);
        assert_eq!(names.note, None);
        assert_eq!(names.lines, vec![Vec::<Stroke>::new(); 4]);
        let mut made = piece(&drawn);
        let was = made.clone();
        names.onto(&mut made);
        assert_eq!(made, was);
        // Nothing to go by.
        let bare = town().into_iter().map(|(r, _)| (r, Called::default()));
        let bare: Vec<_> = bare.collect();
        let note = |which| named(&bare, which).1.note;
        let says = |road: &str| Some(format!("No {road} here has its name in the file"));
        assert_eq!(note(Which::Main), says("main road"));
        assert_eq!(note(Which::All), says("road"));
    }

    /// Scored on the piece's layers, and nothing's wrong with it.
    #[test]
    fn a_map_with_names_cuts_clean() {
        use crate::key::Lod;
        use crate::pipeline::Evaluator;
        use crate::pipeline::tests::profiles;
        let (drawn, names) = named(&town(), Which::All);
        let mut made = piece(&drawn);
        names.onto(&mut made);
        let e = Evaluator::new(1 << 28).evaluate(&made, profiles(), Lod::Full);
        let e = e.unwrap_or_else(|e| unreachable!("{e:?}"));
        assert_eq!(
            e.issues.iter().map(|i| i.finding.code).collect::<Vec<_>>(),
            []
        );
        for (layer, lines) in e.layers.iter().zip(&names.lines) {
            let scored = &layer.geom.layer().score;
            assert_eq!(scored.len(), lines.len());
            // (An O goes round.)
            let closed = |s: &&Stroke| s.first() == s.last();
            let round = lines.iter().filter(closed).count();
            assert_eq!(scored.iter().filter(|c| c.closed).count(), round);
        }
    }

    #[test]
    fn a_name_is_there_once_and_the_number_on_another_part() {
        // One road in three pieces under one name, and one with a village's
        // name on each half but one number, which is there once.
        let road = |a: f64, b: f64, y: f64| (Road::Main, line(&[(a, y), (b, y)]));
        let numbered = |name: &str| Called {
            names: vec![name.to_owned()],
            number: Some("B 14".to_owned()),
        };
        let long = "Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch Road";
        let roads = [
            (road(-900.0, -100.0, 200.0), called("High Street")),
            (road(-100.0, 50.0, 200.0), called("High Street")),
            (road(50.0, 900.0, 200.0), called("HIGH STREET")),
            (road(-900.0, 0.0, -200.0), numbered(long)),
            (road(0.0, 900.0, -200.0), numbered(&format!("{long} South"))),
        ];
        let (_, names) = named(&roads, Which::Main);
        let note = "2 roads named, 1 too short or winding for their names";
        assert_eq!(names.note.as_deref(), Some(note));
        // The name's in the middle of the whole road.
        let upper: Vec<Stroke> = names.lines.concat();
        let upper: Vec<Stroke> = upper.into_iter().filter(|s| s[0].1 < 0).collect();
        let (x, _, wide, _) = box_of(&upper);
        assert!((x + wide / 2).abs() < 1_500, "{x} {wide}");
    }

    #[test]
    fn two_carriageways_have_it_between_them() {
        // 15 m apart: 2 mm, their bands one road 5.8 mm wide.
        let one = |y: f64| (Road::Main, line(&[(-900.0, y), (900.0, y)]));
        let roads = [
            (one(20.0), called("Ring Road")),
            (one(35.0), called("Ring Road")),
        ];
        let (_, names) = named(&roads, Which::Main);
        let (_, y, _, high) = box_of(&names.lines.concat());
        // (North is up, and y goes down.)
        let middle = -27.5 * 82_000.0 / 600.0;
        assert!((f64::from(y + high / 2) - middle).abs() < 100.0, "{y}");
        assert_eq!(names.note.as_deref(), Some("1 road named"));
    }

    #[test]
    fn what_there_are_no_letters_for_is_told() {
        let road = |y: f64| (Road::Main, line(&[(-900.0, y), (900.0, y)]));
        let both = |name: &str, other: &str| Called {
            names: vec![name.to_owned(), other.to_owned()],
            number: None,
        };
        let roads = [
            (road(-200.0), called("\u{4e2d}\u{5c71}\u{8def}")),
            (road(200.0), both("\u{4eac}\u{90fd}\u{901a}", "Kyoto")),
        ];
        let (_, names) = named(&roads, Which::Main);
        let note = "1 road named, 1 with names in letters LL Studio doesn't have";
        assert_eq!(names.note.as_deref(), Some(note));
        let road = both("\u{4eac}\u{90fd}\u{901a}", "Kyoto");
        assert_eq!(texts(&road), ["Kyoto"]);
    }

    #[test]
    fn names_are_shortened_the_usual_way() {
        for (name, short) in [
            ("North Elm Street", Some("N Elm St")),
            ("West Street", Some("W St")),
            ("Street", None),
            ("Broadway", None),
            ("Elm Street (one way)", Some("Elm St")),
            ("Saint North Road", Some("Saint North Rd")),
            ("Avenue de la Costa", Some("Av. de la Costa")),
            ("Fifth Avenue", Some("Fifth Ave")),
            ("Boulevard des Moulins", Some("Bd des Moulins")),
            ("Rue Grimaldi", None),
            ("Hauptstraße", Some("Hauptstr.")),
            ("Lange Nieuwstraat", Some("Lange Nieuwstr.")),
            ("улица Руставели", Some("ул. Руставели")),
        ] {
            assert_eq!(shorter(name).as_deref(), short, "{name}");
        }
        let road = Called {
            names: vec!["Elm Street".to_owned(), "Elm Street".to_owned()],
            number: Some("A 1".to_owned()),
        };
        assert_eq!(texts(&road), ["Elm Street", "Elm St", "A 1"]);
    }

    /// End to end, the straightest first, whichever way each piece runs.
    #[test]
    fn a_road_in_pieces_is_one() {
        let long = |path: &[P]| path.windows(2).map(|s| far(s[0], s[1])).sum::<f64>();
        let a = vec![(0.0, 0.0), (5e3, 0.0)];
        let b = vec![(12e3, 500.0), (5e3, 0.0)];
        let c = vec![(5e3, 0.0), (9e3, 4e3)];
        let far_off = vec![(0.0, 50e3), (5e3, 50e3)];
        let got = joined(&[c.clone(), b, far_off.clone(), a]);
        assert_eq!(got.len(), 3);
        let one = got.iter().find(|p| p.len() == 3);
        let one = one.unwrap_or_else(|| unreachable!("{got:?}"));
        assert!((long(one) - 5e3 - libm::hypot(7e3, 500.0)).abs() < 1e-6);
        assert!(got.contains(&c) && got.contains(&far_off));
        // Round a square there's no going on: it's corners.
        let square = [(0.0, 0.0), (9e3, 0.0), (9e3, 9e3), (0.0, 9e3)];
        let side = |k: usize| vec![square[k], square[(k + 1) % 4]];
        assert_eq!(joined(&[side(0), side(1), side(2), side(3)]).len(), 4);
        // Round a ring in two halves there is, and it's gone round once.
        let round = |from: u32, to: u32| -> Vec<P> {
            let at = |k: u32| {
                let a = f64::from(k % 24) * core::f64::consts::TAU / 24.0;
                (9e3 * libm::cos(a), 9e3 * libm::sin(a))
            };
            (from..=to).map(at).collect()
        };
        let ring = joined(&[round(0, 10), round(10, 24)]);
        assert_eq!(ring.iter().map(Vec::len).collect::<Vec<_>>(), [25]);
        assert!(joined(&[]).is_empty());
    }
}
