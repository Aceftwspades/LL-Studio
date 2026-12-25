//! The general component bridger (PLAN §4's iso-field stack, M3b): bars
//! that tie every loose piece of material back into one sheet.
//!
//! - **Spans:** for every pair of pieces, the shortest segment between their
//!   boundaries (the closest pair of edges, exactly; edges whose boxes are
//!   already farther apart than the best so far are skipped).
//! - **Which spans:** a minimum spanning tree over the pieces by span length
//!   (Kruskal), so each loose piece is tied in by the shortest bars that do
//!   it. A span never passes through a third piece: its two spans to that
//!   piece would both be shorter, so they'd have joined the three first.
//! - **Ties:** where several spans are as short as each other (to 50 µm: a
//!   six-fold design has six), the highest is taken, never whichever came
//!   out a µm shorter: so each layer's bars line up with the next one's, and
//!   what a bar holds hangs from it.
//! - **Twins:** a tree leaves one side of a ring of pieces open, and ties a
//!   piece halfway between two others to one of them: a flower or a star
//!   that's the same all round would look broken there. So the spans that
//!   close a ring of spans as long as they are (to a 25th) are taken too,
//!   and for a piece the tree ties by one short span alone (to six walls),
//!   the others as short.
//! - **Hidden spans** ([`bridge_holes`] with a cover, PLAN §4: "preferring
//!   spans hidden by layer i+1"): where the layer in front covers this one,
//!   a bar behind its wood doesn't show. Each pair's span is then the one
//!   that costs least, its visible length plus a quarter of its hidden
//!   length, of the shortest span from every edge of either piece to the
//!   other, none more than twice the shortest (plus a wall) and none
//!   through a third piece; the tree is built on those costs. "Hidden" is
//!   judged against the cover shrunk by half a wall and the gap, so the
//!   whole bar's width hides with some room for the eye's angle. Lengths
//!   are sampled on a bitmap of about a tenth of a wall.
//! - **Square:** a bar's ends then go to the middle of what's as near, so it
//!   stands square on what it ties, and halfway along two straight sides
//!   ([`crate::square`]); one that's hidden only where it stays so.
//! - **Further bars** ([`crate::hold`]): what the spanning tree ties back
//!   with one bar, or the pattern itself holds by one wall, may be big. A
//!   part that reaches too far beyond the one place it hangs by gets a
//!   second bar, or a third, where they hold it best; where none is worth
//!   its length, the one bar gets wider, or the wall.
//! - **Points** ([`bridge_and_round`]): before any of that, every tip of the
//!   wood is rounded as it will be in the end. A bar tied to a sharp one, or
//!   to the spike that opening leaves where two holes meet, would lean toward
//!   it and hold next to nothing.
//! - **Bars:** a rectangle a wall wide along each span (or wider, for what
//!   it carries), run half a wall into the pieces at both ends, and into a
//!   point as far as it takes for that to be as wide. The holes lose the
//!   bars and are opened again by the corner radius, so every corner a bar
//!   makes is rounded (the bars meet the pieces in fillets).
//!   Of two pieces of a hole nearer each other than a wall the smaller gives
//!   way there, and one that's left too small to cut stays solid.
//!
//! Lengths are µm.

use crate::arrange::spaced;
use crate::flatten::area2;
use crate::geom::Point;
use crate::hold::{Hold, cost};
use crate::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use crate::raster::Raster;
use crate::square::Outlines;

/// A bar's line: from a point on one piece to the nearest point on another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// On the first piece, µm.
    pub a: (f64, f64),
    /// On the second piece, µm.
    pub b: (f64, f64),
    /// Its length, µm.
    pub len: f64,
}

pub(crate) type P = (f64, f64);
pub(crate) type Seg = (P, P);

pub(crate) fn edges(shape: &Shape) -> Vec<Seg> {
    let mut out = Vec::new();
    for ring in shape {
        let n = ring.len();
        for i in 0..n {
            let (p, q) = (ring[i], ring[(i + 1) % n]);
            out.push((
                (f64::from(p.x), f64::from(p.y)),
                (f64::from(q.x), f64::from(q.y)),
            ));
        }
    }
    out
}

/// The point of segment `s` nearest `p`.
pub(crate) fn nearest_on(s: Seg, p: (f64, f64)) -> (f64, f64) {
    let (a, b) = s;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx, a.1 + t * dy)
}

pub(crate) fn dist(p: (f64, f64), q: (f64, f64)) -> f64 {
    libm::hypot(p.0 - q.0, p.1 - q.1)
}

/// The closest points of two disjoint segments (one of them is always an
/// endpoint when they don't cross).
pub(crate) fn closest(s: Seg, t: Seg) -> (f64, (f64, f64), (f64, f64)) {
    let mut best = (f64::MAX, s.0, t.0);
    for (p, on_s) in [(s.0, true), (s.1, true), (t.0, false), (t.1, false)] {
        let q = nearest_on(if on_s { t } else { s }, p);
        let d = dist(p, q);
        if d < best.0 {
            best = if on_s { (d, p, q) } else { (d, q, p) };
        }
    }
    best
}

fn bbox(s: &[Seg]) -> (f64, f64, f64, f64) {
    s.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), (p, q)| {
            (
                x0.min(p.0).min(q.0),
                y0.min(p.1).min(q.1),
                x1.max(p.0).max(q.0),
                y1.max(p.1).max(q.1),
            )
        },
    )
}

fn box_gap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    let dx = (b.0 - a.2).max(a.0 - b.2).max(0.0);
    let dy = (b.1 - a.3).max(a.1 - b.3).max(0.0);
    libm::hypot(dx, dy)
}

/// Spans no longer than this past the shortest are as good as it, µm.
pub(crate) const TIE: f64 = 50.0;

/// How far down a span is, for choosing between spans as good as each
/// other: the higher goes first, and of two as high the left one (the scale
/// leans a hair, so mirror images never tie, but the top of a ring is still
/// its top).
fn low(s: &Span) -> f64 {
    (s.a.1 + s.b.1) + (s.a.0 + s.b.0) / 256.0
}

/// Puts what's sorted by `cost` in order of choice: the cheapest first, and
/// of those within [`TIE`] of it the highest.
pub(crate) fn highest_first<T>(
    sorted: &mut [T],
    cost: impl Fn(&T) -> f64,
    span: impl Fn(&T) -> &Span,
) {
    let mut rest = sorted;
    while let Some(first) = rest.first() {
        let most = cost(first) + TIE;
        let same = rest.partition_point(|c| cost(c) <= most);
        let (ties, after) = rest.split_at_mut(same.max(1));
        ties.sort_by(|x, y| low(span(x)).total_cmp(&low(span(y))));
        rest = after;
    }
}

/// The shortest span between two pieces' boundaries; of several, the
/// highest.
fn span(a: &[Seg], b: &[Seg]) -> Span {
    let mut least = f64::MAX;
    let mut found: Vec<Span> = Vec::new();
    for &s in a {
        let bs = bbox(&[s]);
        for &t in b {
            if box_gap(bs, bbox(&[t])) > least + TIE {
                continue;
            }
            let (len, a, b) = closest(s, t);
            if len < least {
                least = len;
                found.retain(|s| s.len <= least + TIE);
            }
            if len <= least + TIE {
                found.push(Span { a, b, len });
            }
        }
    }
    found
        .into_iter()
        .min_by(|x, y| low(x).total_cmp(&low(y)))
        .unwrap_or(Span {
            a: (0.0, 0.0),
            b: (0.0, 0.0),
            len: f64::MAX,
        })
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The spans that tie every piece of `material` into one: a minimum
/// spanning tree over the pieces whose boxes lie within `reach` of each
/// other (pieces with none that close stay loose), and the twins of its
/// spans (see the module notes; walls are `wall` wide).
pub fn spans(material: &[Shape], reach: f64, wall: f64) -> Vec<Span> {
    if material.len() <= 1 {
        return Vec::new();
    }
    let segs: Vec<Vec<Seg>> = material.iter().map(edges).collect();
    let boxes: Vec<_> = segs.iter().map(|s| bbox(s)).collect();
    let mut candidates: Vec<(f64, usize, usize, Span)> = Vec::new();
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            if box_gap(boxes[i], boxes[j]) > reach {
                continue;
            }
            let s = span(&segs[i], &segs[j]);
            if s.len <= reach {
                candidates.push((s.len, i, j, s));
            }
        }
    }
    candidates.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    highest_first(&mut candidates, |c| c.0, |c| &c.3);
    let pairs: Vec<_> = candidates.iter().map(|c| (c.1, c.2, c.3.len)).collect();
    let taken = tree(segs.len(), &pairs, TWINS * wall);
    taken.into_iter().map(|k| candidates[k].3).collect()
}

/// The longest span with twins, in walls: where bars get longer, what they
/// carry says how many there are ([`crate::hold`]).
const TWINS: f64 = 6.0;

/// By how much of their length spans that are as long as each other differ:
/// a pattern is sampled on a grid, so what's alike in it isn't quite.
const LIKE: f64 = 0.04;

/// Which of the `spans` (the two pieces, and how long; the best first) tie
/// `n` pieces into one, and which besides, so a design that's the same all
/// round stays so (see the module notes): twins no longer than `short`.
fn tree(n: usize, spans: &[(usize, usize, f64)], short: f64) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..n).collect();
    let mut at: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let (mut taken, mut rest) = (Vec::new(), Vec::new());
    for (k, &(i, j, len)) in spans.iter().enumerate() {
        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
        if a == b {
            rest.push(k);
            continue;
        }
        parent[a.max(b)] = a.min(b);
        at[i].push((j, len));
        at[j].push((i, len));
        taken.push(k);
    }
    let same = |a: f64, b: f64| (a - b).abs() <= (2.0 * TIE).max(LIKE * a.max(b));
    // The other end of a piece's only span is as good as this one's.
    let twin = |i: usize, len: f64| matches!(at[i][..], [(_, l)] if len <= short && same(l, len));
    // From one end to the other by spans as long as this one.
    let ring = |i: usize, j: usize, len: f64| {
        let next = |p: usize| at[p].iter().filter(move |s| same(s.1, len)).map(|s| s.0);
        if next(j).next().is_none() {
            return false;
        }
        // A tree has no way round: only where it came from is behind it.
        let mut todo: Vec<(usize, usize)> = next(i).map(|p| (p, i)).collect();
        while let Some((p, by)) = todo.pop() {
            if p == j {
                return true;
            }
            todo.extend(next(p).filter(|q| *q != by).map(|q| (q, p)));
        }
        false
    };
    rest.retain(|k| {
        let (i, j, len) = spans[*k];
        twin(i, len) || twin(j, len) || ring(i, j, len)
    });
    taken.extend(rest);
    taken
}

/// A bar `wall` wide along `s`, run `wall`/2 past both ends.
pub fn bar(s: &Span, wall: i32) -> Shape {
    let half = f64::from(wall) / 2.0;
    band(s, wall, (half, half))
}

/// A bar `wide` along `s`, run into the wood past both ends: half a `wall`,
/// or where that's a point, till it's as wide as the bar (to three times
/// that).
fn rooted(s: &Span, wide: i32, wall: i32, outlines: &Outlines<'_>) -> Shape {
    let (half, wide_) = (f64::from(wall) / 2.0, f64::from(wide));
    // Two pieces that touch.
    if s.len < 1.0 {
        return band(s, wide, (half, half));
    }
    let way = ((s.b.0 - s.a.0) / s.len, (s.b.1 - s.a.1) / s.len);
    let past = |end: P, way: P| {
        let deep = outlines.depth(end, way, wide_, 3.0 * wide_);
        deep.map_or(half, |d| d.max(half))
    };
    band(s, wide, (past(s.a, (-way.0, -way.1)), past(s.b, way)))
}

/// A bar `wide` along `s`, run so far `past` either end.
fn band(s: &Span, wide: i32, past: (f64, f64)) -> Shape {
    let (dx, dy) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
    let l = libm::hypot(dx, dy);
    let (ux, uy) = if l > 1e-9 {
        (dx / l, dy / l)
    } else {
        (1.0, 0.0)
    };
    let side = f64::from(wide) / 2.0;
    let (a, b) = (
        (s.a.0 - past.0 * ux, s.a.1 - past.0 * uy),
        (s.b.0 + past.1 * ux, s.b.1 + past.1 * uy),
    );
    let (nx, ny) = (-uy * side, ux * side);
    #[expect(clippy::cast_possible_truncation, reason = "µm coordinates on a piece")]
    let pt = |x: f64, y: f64| Point::new(libm::round(x) as i32, libm::round(y) as i32);
    let mut ring = vec![
        pt(a.0 + nx, a.1 + ny),
        pt(b.0 + nx, b.1 + ny),
        pt(b.0 - nx, b.1 - ny),
        pt(a.0 - nx, a.1 - ny),
    ];
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![ring]
}

/// A band along `line`, at each of its points so far to either side, with
/// round ends and corners.
pub fn tapered(line: &[((f64, f64), f64)]) -> Vec<Shape> {
    #[expect(clippy::cast_possible_truncation, reason = "µm coordinates on a piece")]
    let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    let facing = |mut ring: Vec<Point>| {
        if area2(&ring) < 0 {
            ring.reverse();
        }
        vec![ring]
    };
    let mut out = Vec::new();
    for s in line.windows(2) {
        let ((p, h), (q, g)) = (s[0], s[1]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = libm::hypot(dx, dy);
        if l < 1.0 {
            continue;
        }
        let (nx, ny) = (-dy / l, dx / l);
        out.push(facing(vec![
            pt(p.0 + nx * h, p.1 + ny * h),
            pt(q.0 + nx * g, q.1 + ny * g),
            pt(q.0 - nx * g, q.1 - ny * g),
            pt(p.0 - nx * h, p.1 - ny * h),
        ]));
    }
    for &((x, y), h) in line {
        let corner = |k: i32| {
            let a = core::f64::consts::TAU * f64::from(k) / 12.0;
            pt(x + h * libm::cos(a), y + h * libm::sin(a))
        };
        out.push(facing((0..12).map(corner).collect()));
    }
    out
}

/// What bridging did: the holes with the bars taken out, and the bars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bridged {
    /// The holes, bars taken out and re-opened.
    pub holes: Vec<Shape>,
    /// The bars added.
    pub bars: Vec<Shape>,
    /// The sheet's own walls that hold too much, as wide as they should be.
    pub thick: Vec<Shape>,
    /// How many of the bars lie wholly behind the cover.
    pub hidden: usize,
}

/// What a span is judged against: the cover (shrunk) and the pieces.
struct Judge<'a> {
    cover: &'a Raster,
    pieces: Raster,
}

impl Judge<'_> {
    /// The cost of span `s` (visible + a quarter of hidden length), or
    /// `None` if it passes through a piece on its way.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a sample count along a span"
    )]
    fn cost(&self, s: &Span) -> Option<(f64, bool)> {
        let step = self.cover.cell;
        let n = ((s.len / step).ceil() as usize).max(1);
        let (mut seen, mut hid) = (0usize, 0usize);
        for k in 0..n {
            let t = (k as f64 + 0.5) / n as f64;
            let p = (s.a.0 + t * (s.b.0 - s.a.0), s.a.1 + t * (s.b.1 - s.a.1));
            let from_end = (t.min(1.0 - t)) * s.len;
            if from_end > 2.0 * step && self.pieces.at(p) {
                return None;
            }
            if self.cover.at(p) {
                hid += 1;
            } else {
                seen += 1;
            }
        }
        let each = s.len / n as f64;
        Some((each * (seen as f64 + HIDDEN_COST * hid as f64), seen == 0))
    }
}

/// A hidden bar's cost per µm, against a visible one's 1.
pub(crate) const HIDDEN_COST: f64 = 0.25;

/// `edges` in pieces no longer than `most`.
fn pieces(edges: &[Seg], most: f64) -> impl Iterator<Item = Seg> {
    edges.iter().flat_map(move |&(a, b)| {
        let n = (dist(a, b) / most).ceil().max(1.0);
        let at = move |i: f64| (a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n);
        let ends = core::iter::successors(Some(0.0), move |i| (i + 1.0 < n).then_some(i + 1.0));
        ends.map(move |i| (at(i), at(i + 1.0)))
    })
}

/// The shortest span from each edge of `a` to `b` (and of `b` to `a`), no
/// longer than `limit`, a long edge in pieces no longer than `piece`; spans
/// starting within `near` of one already kept are skipped.
fn candidates(a: &[Seg], b: &[Seg], limit: f64, piece: f64, near: f64) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for (from, to, flip) in [(a, b, false), (b, a, true)] {
        for s in pieces(from, piece) {
            let one = span(&[s], to);
            if one.len > limit {
                continue;
            }
            let one = if flip {
                Span {
                    a: one.b,
                    b: one.a,
                    len: one.len,
                }
            } else {
                one
            };
            if out
                .iter()
                .any(|k| dist(k.a, one.a) < near && dist(k.b, one.b) < near)
            {
                continue;
            }
            out.push(one);
        }
    }
    out
}

/// The spans that tie every piece of `material` into one, as [`spans`]
/// does, but each pair's the cheapest against `judge` (see the module
/// notes); and whether each lies wholly behind the cover.
fn spans_judged(material: &[Shape], reach: f64, wall: f64, judge: &Judge<'_>) -> Vec<(Span, bool)> {
    if material.len() <= 1 {
        return Vec::new();
    }
    let segs: Vec<Vec<Seg>> = material.iter().map(edges).collect();
    let boxes: Vec<_> = segs.iter().map(|s| bbox(s)).collect();
    let mut found: Vec<(f64, usize, usize, Span, bool)> = Vec::new();
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            if box_gap(boxes[i], boxes[j]) > reach {
                continue;
            }
            let short = span(&segs[i], &segs[j]);
            if short.len > reach {
                continue;
            }
            // The shortest is always a choice (it can't pass through a
            // third piece that matters: the tree takes shorter spans first).
            let (c0, h0) = judge.cost(&short).unwrap_or((short.len, false));
            let limit = 2.0 * short.len + wall;
            let mut choices = vec![(c0, short, h0)];
            let near = 2.0 * judge.cover.cell;
            for c in candidates(&segs[i], &segs[j], limit, wall, near) {
                choices.extend(judge.cost(&c).map(|(k, h)| (k, c, h)));
            }
            // Costs are counted in steps of a cell: closer ones are the same.
            let least = choices.iter().fold(f64::MAX, |l, c| l.min(c.0));
            let most = least + TIE.max(judge.cover.cell);
            let as_good = choices.into_iter().filter(|c| c.0 <= most);
            let Some(best) = as_good.min_by(|x, y| low(&x.1).total_cmp(&low(&y.1))) else {
                continue;
            };
            found.push((best.0, i, j, best.1, best.2));
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    highest_first(&mut found, |f| f.0, |f| &f.3);
    let pairs: Vec<_> = found.iter().map(|f| (f.1, f.2, f.3.len)).collect();
    let taken = tree(segs.len(), &pairs, TWINS * wall);
    taken
        .into_iter()
        .map(|k| (found[k].3, found[k].4))
        .collect()
}

/// `s` stood square on the outlines (with `slide`, halfway along two sides
/// too), unless more of it would show past the cover then; and whether it's
/// all behind it.
fn stood(
    (s, hidden): (Span, bool),
    outlines: &Outlines<'_>,
    slide: bool,
    cover: Option<&Raster>,
) -> (Span, bool) {
    let most = cost(&s, cover).0 + cover.map_or(TIE, |c| c.cell.max(TIE)) + TIE;
    let ways = if slide { &[true, false][..] } else { &[false] };
    let found = ways.iter().find_map(|&slide| {
        let new = outlines.squared(&s, slide)?;
        let (cost, all) = cost(&new, cover);
        (cost <= most && (all || !hidden)).then_some((new, all))
    });
    found.unwrap_or((s, hidden))
}

fn shapes_box(s: &[Shape]) -> (f64, f64, f64, f64) {
    s.iter()
        .map(shape_box)
        .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, c| {
            (b.0.min(c.0), b.1.min(c.1), b.2.max(c.2), b.3.max(c.3))
        })
}

/// `holes` in `sheet` bridged so the sheet stays one piece: bars `wall`
/// wide along the spanning tree's spans (out to `reach`) and the further
/// ones its big parts need, taken out of the holes as [`cut_holes`] does.
/// With `cover` (the wood of the layer in front, same frame), spans behind
/// it are preferred (see the module notes); `gap` is then the extra room
/// kept inside its edge.
#[expect(
    clippy::too_many_arguments,
    reason = "the bridger's rules, each a length"
)]
pub fn bridge_holes(
    sheet: &[Shape],
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    reach: f64,
    cover: Option<(&[Shape], i32)>,
    tol: i32,
) -> Result<Bridged, OpError> {
    bridge(sheet, holes, wall, rc, hole_min, reach, cover, tol, true)
}

/// [`bridge_holes`], with the further bars or without.
#[expect(
    clippy::too_many_arguments,
    reason = "the bridger's rules, each a length"
)]
fn bridge(
    sheet: &[Shape],
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    reach: f64,
    cover: Option<(&[Shape], i32)>,
    tol: i32,
    further: bool,
) -> Result<Bridged, OpError> {
    let material = boolean(sheet, holes, Bool::Difference)?;
    // The cover as a bitmap, less the room it needs to hide a bar.
    let b = shapes_box(&material);
    let cell = (f64::from(wall) / 10.0).max((b.2 - b.0).max(b.3 - b.1) / 2_000.0);
    let hiding = || -> Result<Option<Raster>, OpError> {
        Ok(match cover {
            Some((c, gap)) if !c.is_empty() => {
                let shrunk = offset(c, -(wall / 2 + gap), tol)?;
                Some(Raster::new(shrunk.iter().flatten(), b, cell))
            }
            _ => None,
        })
    };
    let mut cover_map = None;
    let outlines = Outlines::new(&material);
    let mut found: Vec<(Span, bool)> = Vec::new();
    if material.len() > 1 {
        cover_map = hiding()?;
        found = match &cover_map {
            Some(cover) => {
                let judge = Judge {
                    cover,
                    pieces: Raster::new(material.iter().flatten(), b, cell),
                };
                spans_judged(&material, reach, f64::from(wall), &judge)
            }
            None => {
                let plain = spans(&material, reach, f64::from(wall)).into_iter();
                plain.map(|s| (s, false)).collect()
            }
        };
        for s in &mut found {
            *s = stood(*s, &outlines, true, cover_map.as_ref());
        }
    }
    let mut wide = vec![wall; found.len()];
    let mut thick: Vec<Shape> = Vec::new();
    if further {
        let bars = found.iter().map(|(s, _)| rooted(s, wall, wall, &outlines));
        let bars: Vec<Shape> = bars.collect();
        if let Some(hold) = Hold::new(sheet, holes, &bars, wall).filter(Hold::strains) {
            if cover_map.is_none() {
                cover_map = hiding()?;
            }
            let ties = hold.further(cover_map.as_ref());
            for neck in ties.wider {
                // The bar there, if it's a bar.
                let near = |at: P| {
                    let off = |(s, _): &(Span, bool)| dist(nearest_on((s.a, s.b), at), at);
                    let near = found.iter().map(off).enumerate();
                    near.min_by(|a, b| a.1.total_cmp(&b.1))
                        .filter(|(_, d)| *d <= f64::from(wall))
                };
                if let Some((i, _)) = near(neck.at) {
                    #[expect(clippy::cast_possible_truncation, reason = "a few mm, in µm")]
                    let width = neck.width.round() as i32;
                    wide[i] = wide[i].max(width);
                }
                // And the wood the pattern left, before and after it.
                for run in &neck.along {
                    for own in run.split(|(p, _)| near(*p).is_some()) {
                        let half = own.iter().map(|&(p, w)| (p, w / 2.0));
                        thick.extend(tapered(&half.collect::<Vec<_>>()));
                    }
                }
            }
            let more = ties.more.into_iter();
            found.extend(more.map(|s| stood(s, &outlines, false, cover_map.as_ref())));
            wide.resize(found.len(), wall);
        }
    }
    if found.is_empty() && thick.is_empty() {
        return Ok(Bridged {
            holes: holes.to_vec(),
            ..Bridged::default()
        });
    }
    let bars = found.iter().zip(&wide);
    let bars = bars.map(|((s, _), w)| rooted(s, *w, wall, &outlines));
    let bars: Vec<Shape> = bars.collect();
    let wood = [&bars[..], &thick[..]].concat();
    Ok(Bridged {
        holes: cut_holes(holes, &wood, wall, rc, hole_min, tol)?,
        bars,
        thick,
        hidden: found.iter().filter(|(_, h)| *h).count(),
    })
}

fn shape_box(s: &Shape) -> (f64, f64, f64, f64) {
    s.iter().flatten().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), p| {
            let (x, y) = (f64::from(p.x), f64::from(p.y));
            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
        },
    )
}

/// `holes` less `cutter`. Only the holes it touches change: each is cut,
/// opened again by `rc` (rounding every corner the cut makes) and, if that
/// splits it, its pieces are kept a wall apart ([`spaced`]). Pieces under
/// `hole_min` µm² stay solid, and specks under `wall`² inside a hole
/// (slivers the booleans leave) are dropped. Holes the cutter misses are
/// left exactly as they were, so nothing else can change.
pub fn cut_holes(
    holes: &[Shape],
    cutter: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let speck = i64::from(wall) * i64::from(wall);
    let boxes: Vec<_> = cutter.iter().map(shape_box).collect();
    let mut out = Vec::new();
    for h in holes {
        let hb = shape_box(h);
        let near: Vec<Shape> = cutter
            .iter()
            .zip(&boxes)
            .filter(|(_, b)| box_gap(hb, **b) <= 0.0)
            .map(|(c, _)| c.clone())
            .collect();
        let one = std::slice::from_ref(h);
        if near.is_empty() || boolean(one, &near, Bool::Intersect)?.is_empty() {
            out.push(h.clone());
            continue;
        }
        let mut pieces = Vec::new();
        for c in boolean(one, &near, Bool::Difference)? {
            let shrunk = offset(std::slice::from_ref(&c), -rc, tol)?;
            pieces.extend(offset(&shrunk, rc, tol)?);
        }
        let area = |p: &Shape| total_area2(std::slice::from_ref(p)) / 2;
        pieces.retain(|p| !p.is_empty() && area(p) >= hole_min);
        pieces.sort_by_key(|p| std::cmp::Reverse(area(p)));
        for mut p in spaced(pieces, wall, rc, hole_min, tol)?.0 {
            let outer = p.remove(0);
            p.retain(|ring| area2(ring).abs() / 2 >= speck);
            p.insert(0, outer);
            out.push(p);
        }
    }
    Ok(out)
}

/// `holes` in `sheet` cut back wherever the wood is thinner than `wall`:
/// between two holes, or between two ends of one hole that comes round to
/// nearly meet itself (a cell whose waist was too narrow to open, but which
/// stays joined the long way round, leaves such a plug). Each thin spot,
/// the part of the wood an opening by (`wall` − 4·`tol`)/2 removes (so a
/// wall exactly `wall` wide isn't one; counted from (`wall`/2)²/2 µm², as
/// the width check counts them), grown to a wall ([`widened`]), is taken
/// out of the holes as [`cut_holes`] does.
///
/// But for a tip, where the wood comes to a point: that's grown only if it
/// then joins other wood across a narrow place in the hole. Else it's left
/// for rounding ([`round_points`]); grown, it would have a knob.
///
/// Up to four rounds; it only ever takes hole away, so it can't cut the
/// sheet apart.
pub fn cut_back_thin(
    sheet: &[Shape],
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let half = wall / 2;
    let probe = (wall - 4 * tol) / 2;
    let least = i64::from(half) * i64::from(half) / 2;
    let mut holes = holes.to_vec();
    for _ in 0..4 {
        let material = boolean(sheet, &holes, Bool::Difference)?;
        let opened = offset(&offset(&material, -probe, tol)?, probe, tol)?;
        let thin = counted(boolean(&material, &opened, Bool::Difference)?, least);
        if thin.is_empty() {
            break;
        }
        let thin = Thin::new(thin, &opened, wall, tol)?;
        let grow =
            |leaves: &[Shape], lacking: &[Shape]| widened(&material, leaves, lacking, wall, tol);
        let (rest, tips) = (grow(&thin.leaves, &thin.walls)?, grow(&[], &thin.tips)?);
        let cut = |tips: &[Shape]| {
            let grown = [&rest[..], tips].concat();
            cut_holes(&holes, &grown, wall, rc, hole_min, tol)
        };
        let with = cut(&tips)?;
        if thin.tips.is_empty() {
            holes = with;
            continue;
        }
        let wood = boolean(sheet, &with, Bool::Difference)?;
        let joins = joining(&material, &wood, &thin.tips, wall + 2 * rc, tol)?;
        let of_use = alike(&thin.tips, &joins);
        if of_use.len() == thin.tips.len() {
            holes = with;
            continue;
        }
        if of_use.is_empty() && rest.is_empty() {
            break;
        }
        let of_use = Near::all(of_use);
        let mut grown = Vec::new();
        for tip in tips {
            if !of_use.within(std::slice::from_ref(&tip))?.is_empty() {
                grown.push(tip);
            }
        }
        holes = cut(&grown)?;
    }
    Ok(holes)
}

/// Some wood round a few places, piece by piece, so what's asked of each
/// place has little to go over.
struct Near(Vec<((f64, f64, f64, f64), Shape)>);

impl Near {
    fn new(wood: &[Shape], places: &[Vec<Shape>]) -> Result<Self, OpError> {
        boolean(wood, &places.concat(), Bool::Intersect).map(Self::all)
    }

    fn all(wood: Vec<Shape>) -> Self {
        Self(wood.into_iter().map(|s| (shape_box(&s), s)).collect())
    }

    /// The pieces of it that lie in one `place`.
    fn within(&self, place: &[Shape]) -> Result<Vec<Shape>, OpError> {
        let boxes: Vec<_> = place.iter().map(shape_box).collect();
        let meets = |a: &(f64, f64, f64, f64)| boxes.iter().any(|b| box_gap(*a, *b) <= 0.0);
        let by = self.0.iter().filter(|(a, _)| meets(a));
        let by: Vec<Shape> = by.map(|(_, s)| s.clone()).collect();
        if by.is_empty() {
            return Ok(by);
        }
        boolean(&by, place, Bool::Intersect)
    }
}

/// The thin spots of some wood, by how they hold on to its body, what isn't
/// thin.
struct Thin {
    /// Not at all: small pieces that are thin all over.
    leaves: Vec<Shape>,
    /// In one place, with up to a `wall`² to them: the wood comes to a point.
    tips: Vec<Shape>,
    /// The rest, most of them walls.
    walls: Vec<Shape>,
}

impl Thin {
    fn new(spots: Vec<Shape>, body: &[Shape], wall: i32, tol: i32) -> Result<Self, OpError> {
        let most = i64::from(wall) * i64::from(wall);
        let edge = |s: &Shape| offset(std::slice::from_ref(s), 2 * tol, tol);
        let edges: Vec<Vec<Shape>> = spots.iter().map(edge).collect::<Result<_, _>>()?;
        let body = Near::new(body, &edges)?;
        let (mut leaves, mut tips, mut walls) = (Vec::new(), Vec::new(), Vec::new());
        for (spot, edge) in spots.into_iter().zip(&edges) {
            let small = total_area2(std::slice::from_ref(&spot)) / 2 <= most;
            let of = match body.within(edge)?.len() {
                0 => &mut leaves,
                1 if small => &mut tips,
                _ => &mut walls,
            };
            of.push(spot);
        }
        Ok(Self {
            leaves,
            tips,
            walls,
        })
    }
}

/// Which of the `tips` reach other wood when they're as wide as a wall, and
/// so part the hole between: of the pieces the wood `before` has round it, as
/// far as `reach`, two are one in the wood `with` all of them grown.
fn joining(
    before: &[Shape],
    with: &[Shape],
    tips: &[Shape],
    reach: i32,
    tol: i32,
) -> Result<Vec<bool>, OpError> {
    let round: Vec<Vec<Shape>> = tips
        .iter()
        .map(|t| offset(std::slice::from_ref(t), reach, tol))
        .collect::<Result<_, _>>()?;
    let (before, with) = (Near::new(before, &round)?, Near::new(with, &round)?);
    let joins = |round: &Vec<Shape>| {
        let was = before.within(round)?;
        if was.len() < 2 {
            return Ok(false);
        }
        // What only now reaches in from outside doesn't count.
        let mut still = 0;
        for piece in with.within(round)? {
            still += usize::from(!boolean(&[piece], &was, Bool::Intersect)?.is_empty());
        }
        Ok(still < was.len())
    };
    round.iter().map(joins).collect()
}

/// The `tips` that are `joining`, and those as big as one of them, to a
/// tenth: of a flower's petals, all alike, either every one is grown or none.
fn alike(tips: &[Shape], joining: &[bool]) -> Vec<Shape> {
    let area = |t: &Shape| total_area2(std::slice::from_ref(t));
    let joined = tips.iter().zip(joining).filter(|(_, joins)| **joins);
    let joined: Vec<i64> = joined.map(|(tip, _)| area(tip)).collect();
    let like = |a: i64| joined.iter().any(|&b| a.min(b) * 10 >= a.max(b) * 9);
    let kept = tips.iter().filter(|tip| like(area(tip)));
    kept.cloned().collect()
}

/// The `spots` that count: those of `least` µm² or more, and those nearly as
/// big as one that does, to a tenth, down to half of it. So of a flower's
/// petals, all alike, either every one has a spot that counts or none.
fn counted(spots: Vec<Shape>, least: i64) -> Vec<Shape> {
    let mut all: Vec<(i64, Shape)> = spots
        .into_iter()
        .map(|s| (total_area2(std::slice::from_ref(&s)) / 2, s))
        .collect();
    all.sort_by_key(|(area, _)| std::cmp::Reverse(*area));
    let mut last = None;
    all.into_iter()
        .take_while(|&(area, _)| {
            let like = last.is_some_and(|last: i64| area * 10 >= last * 9);
            last = Some(area);
            area >= least || (like && area * 2 >= least)
        })
        .map(|(_, s)| s)
        .collect()
}

/// The thin spots of the `material`, as wide as a `wall` or a little more:
/// each part of what's `lacking` is grown by as much as it lacks there,
/// measured in steps that double, from a sixteenth of a wall to a whole one.
/// So a wall that's a hair too thin gets a hair wider, and like walls stay
/// alike. The `leaves` grow evenly until there's a place in each that's wide
/// enough.
fn widened(
    material: &[Shape],
    leaves: &[Shape],
    lacking: &[Shape],
    wall: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    if leaves.is_empty() && lacking.is_empty() {
        return Ok(Vec::new());
    }
    let (mut whole, mut lacking) = (leaves.to_vec(), lacking.to_vec());
    // As far as the largest circle that tells how wide a spot is reaches.
    let near = boolean(material, &offset(&lacking, wall, tol)?, Bool::Intersect)?;
    let mut grown = Vec::new();
    for step in [16, 8, 4, 2, 1] {
        let by = wall / (2 * step) + 2 * tol;
        // What lacks more than that.
        let r = (wall - wall / step) / 2;
        let mut still = Vec::new();
        for spot in whole {
            if r <= 0 || !offset(std::slice::from_ref(&spot), -r, tol)?.is_empty() {
                grown.extend(offset(&[spot], by, tol)?);
            } else {
                still.push(spot);
            }
        }
        whole = still;
        grown.extend(offset(&lacking, by, tol)?);
        if r <= 0 {
            break;
        }
        if !lacking.is_empty() {
            let body = offset(&offset(&near, -r, tol)?, r, tol)?;
            let least = i64::from(r) * i64::from(r) / 2;
            lacking = counted(boolean(&lacking, &body, Bool::Difference)?, least);
        }
        if lacking.is_empty() && whole.is_empty() {
            break;
        }
    }
    Ok(grown)
}

/// `holes` closed by just under half a wall ((`wall` − 8·`tol`)/2): every
/// point of wood between two holes that meet at a notch (two grown shapes
/// overlapping) is rounded to about half a wall, as the opening of the wood
/// rounds it. Run after [`cut_back_thin`], which leaves no wood under
/// `wall` − 4·`tol` but at such points and in spots too small to count:
/// grown by the radius, holes that far apart still miss each other by
/// 4·`tol`. Across a spot too small to count they'd be joined by a neck, as
/// narrow as may be: there they're cut back instead ([`cut_holes`], opened
/// again by `rc`), so the wood between them is a wall thick. Specks under
/// `wall`² inside a hole are dropped, and so are pieces under `hole_min`
/// µm²: the offsets can return a sliver of a few µm² where there's no hole
/// at all.
pub fn round_points(
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let speck = i64::from(wall) * i64::from(wall);
    rounded(holes, (wall, rc), (hole_min, speck), tol)
}

/// [`round_points`], with the least a piece of wood inside a hole may have:
/// `speck` µm².
fn rounded(
    holes: &[Shape],
    (wall, rc): (i32, i32),
    (hole_min, speck): (i64, i64),
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let r = (wall - 8 * tol) / 2;
    if r <= 0 || holes.is_empty() {
        return Ok(holes.to_vec());
    }
    let mut holes = holes.to_vec();
    let mut closed = offset(&offset(&holes, r, tol)?, -r, tol)?;
    for _ in 0..ROUNDS {
        let necks = necks(&holes, &closed, rc, tol)?;
        if necks.is_empty() {
            break;
        }
        let grown = offset(&necks, wall / 2, tol)?;
        holes = cut_holes(&holes, &grown, wall, rc, hole_min, tol)?;
        closed = offset(&offset(&holes, r, tol)?, -r, tol)?;
    }
    let mut out = Vec::new();
    for mut h in closed {
        if h.is_empty() || total_area2(std::slice::from_ref(&h)) / 2 < hole_min {
            continue;
        }
        let outer = h.remove(0);
        h.retain(|ring| area2(ring).abs() / 2 >= speck);
        h.insert(0, outer);
        out.push(h);
    }
    Ok(out)
}

/// Where closing `holes` (to `closed`) joined two of them, or two ends of
/// one, by a neck under 2·`rc` wide: the wood it took there.
fn necks(holes: &[Shape], closed: &[Shape], rc: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    // Anything less is what flattening leaves along an edge. Along a long
    // one that can be as much, but no wider than the tolerance.
    let least = i64::from(rc) * i64::from(rc) / 32;
    let round = |s: &Shape| -> f64 {
        let ring = |r: &Vec<Point>| -> f64 {
            let next = r.iter().cycle().skip(1);
            let side = |(a, b): (&Point, &Point)| {
                libm::hypot(
                    f64::from(a.x) - f64::from(b.x),
                    f64::from(a.y) - f64::from(b.y),
                )
            };
            r.iter().zip(next).map(side).sum()
        };
        s.iter().map(ring).sum()
    };
    let opened = offset(&offset(closed, -rc, tol)?, rc, tol)?;
    let narrow = boolean(closed, &opened, Bool::Difference)?;
    let mut taken = boolean(&narrow, holes, Bool::Difference)?;
    taken.retain(|s| {
        let area = total_area2(std::slice::from_ref(s)) / 2;
        #[expect(clippy::cast_precision_loss, reason = "an area on a piece, in µm²")]
        let mean = area as f64 / (round(s) / 2.0);
        area >= least && mean > f64::from(2 * tol)
    });
    Ok(taken)
}

/// How far off the next piece of wood is, in walls, for a crumb to be left
/// out.
const LONE: f64 = 4.0;

/// The crumbs among the pieces of the `material`: those that are hardly more
/// than a bar is wide (under two `wall`²), with nothing within [`LONE`] walls
/// of them. A bar to one would be a matchstick.
fn crumbs(material: &[Shape], wall: i32) -> Vec<Shape> {
    let most = 2 * i64::from(wall) * i64::from(wall);
    let small = |s: &Shape| total_area2(std::slice::from_ref(s)) / 2 < most;
    if !material.iter().any(small) {
        return Vec::new();
    }
    let lone = LONE * f64::from(wall);
    let segs: Vec<Vec<Seg>> = material.iter().map(edges).collect();
    let boxes: Vec<_> = segs.iter().map(|s| bbox(s)).collect();
    let near = |i: usize, j: usize| {
        box_gap(boxes[i], boxes[j]) <= lone
            && segs[j].iter().any(|&t| {
                box_gap(boxes[i], bbox(&[t])) <= lone
                    && segs[i].iter().any(|&s| closest(s, t).0 <= lone)
            })
    };
    let all = 0..material.len();
    all.clone()
        .filter(|&i| small(&material[i]) && !all.clone().any(|j| j != i && near(i, j)))
        .map(|i| material[i].clone())
        .collect()
}

/// `holes` in `sheet` tied into one piece and finished, as the field
/// styles cut them: bridged ([`bridge_holes`]), wood left thinner than a
/// wall round the bars cut back ([`cut_back_thin`]), and the points where
/// holes meet rounded ([`round_points`], which makes a wall of the wood that
/// hangs on by a pinch at such a point). Where there's anything to tie, the
/// points are rounded before, too, and [`crumbs`] left out. Should rounding
/// part the sheet all the same, the island it leaves is bridged in turn, as
/// firmly as what it carries asks for, and the whole rounded again, up to
/// [`ROUNDS`] times: the bars are a wall wide, and rounding never cuts one.
#[expect(
    clippy::too_many_arguments,
    reason = "the bridger's rules, each a length"
)]
pub fn bridge_and_round(
    sheet: &[Shape],
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    reach: f64,
    cover: Option<(&[Shape], i32)>,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let mut holes = holes.to_vec();
    if boolean(sheet, &holes, Bool::Difference)?.len() > 1 {
        // A leaf as small as a wall is wide is still one, and gets its bars.
        let speck = i64::from(wall) * i64::from(wall) / 2;
        holes = rounded(&holes, (wall, rc), (hole_min, speck), tol)?;
        let crumbs = crumbs(&boolean(sheet, &holes, Bool::Difference)?, wall);
        if !crumbs.is_empty() {
            let crumbs = offset(&crumbs, 2 * tol, tol)?;
            holes = boolean(&holes, &crumbs, Bool::Union)?;
        }
    }
    for round in 0..ROUNDS {
        let bridged = bridge_holes(sheet, &holes, wall, rc, hole_min, reach, cover, tol)?;
        // Re-opened round the bars, a hole can split at a neck and leave a
        // plug thinner than a wall: cut back once more (it never cuts the
        // sheet apart).
        let cut = if bridged.holes == holes {
            bridged.holes
        } else {
            cut_back_thin(sheet, &bridged.holes, wall, rc, hole_min, tol)?
        };
        holes = round_points(&cut, wall, rc, hole_min, tol)?;
        if round + 1 == ROUNDS || boolean(sheet, &holes, Bool::Difference)?.len() <= 1 {
            break;
        }
    }
    Ok(holes)
}

/// How many times [`bridge_and_round`] bridges what rounding parts, and
/// [`round_points`] cuts back holes that would join.
pub const ROUNDS: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::{connectivity, min_gap, min_width};

    fn square(x0: i32, y0: i32, s: i32) -> Shape {
        vec![vec![
            Point::new(x0, y0),
            Point::new(x0 + s, y0),
            Point::new(x0 + s, y0 + s),
            Point::new(x0, y0 + s),
        ]]
    }

    fn disc(r: i32, n: u32) -> Shape {
        let ring: Vec<Point> = (0..n)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
                #[expect(clippy::cast_possible_truncation, reason = "test points")]
                let p = Point::new(
                    libm::round(f64::from(r) * libm::cos(a)) as i32,
                    libm::round(f64::from(r) * libm::sin(a)) as i32,
                );
                p
            })
            .collect();
        vec![ring]
    }

    #[test]
    fn a_hole_that_nearly_meets_itself_is_cut_back_to_a_wall() {
        // A C-shaped hole whose two ends come within 1.4 mm.
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let c = vec![vec![
            Point::new(-30_000, -30_000),
            Point::new(30_000, -30_000),
            Point::new(30_000, 30_000),
            Point::new(700, 30_000),
            Point::new(700, 20_000),
            Point::new(20_000, 20_000),
            Point::new(20_000, -20_000),
            Point::new(-20_000, -20_000),
            Point::new(-20_000, 20_000),
            Point::new(-700, 20_000),
            Point::new(-700, 30_000),
            Point::new(-30_000, 30_000),
        ]];
        let mut c = vec![c];
        if area2(&c[0][0]) < 0 {
            c[0][0].reverse();
        }
        let before = boolean(&sheet, &c, Bool::Difference).unwrap();
        assert!(!min_width(&before, 2_400, 10).unwrap().is_empty());
        let holes = cut_back_thin(&sheet, &c, 2_500, 1_300, 6_000_000, 10).unwrap();
        let after = boolean(&sheet, &holes, Bool::Difference).unwrap();
        assert!(connectivity(&after).is_empty());
        assert!(
            min_width(&after, 2_400, 10).unwrap().is_empty(),
            "still thin"
        );
        assert!(
            min_gap(&after, 2_500, 10).unwrap().is_empty(),
            "sharp corners"
        );
        // Most of the hole is still there.
        assert!(total_area2(&holes) > total_area2(&c) * 9 / 10);
    }

    #[test]
    fn rounding_never_joins_two_holes_by_a_neck() {
        // Two round holes 20 mm across, less than a wall apart. Closed as
        // they are, those up to 2.29 mm apart would be joined by a neck, the
        // farther the narrower; those farther yet stay as they were.
        let at = |x: i32| {
            let mut d = disc(10_000, 180);
            d[0].iter_mut().for_each(|p| p.x += x);
            d
        };
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let (wall, rc, min, tol) = (2_500, 1_270, 6_000_000, 10);
        for (apart, joined) in [(2_000, true), (2_200, true), (2_280, true), (2_300, false)] {
            let holes = vec![at(0), at(20_000 + apart)];
            let r = (wall - 8 * tol) / 2;
            let closed = offset(&offset(&holes, r, tol).unwrap(), -r, tol).unwrap();
            assert_eq!(closed.len(), if joined { 1 } else { 2 }, "{apart} apart");
            let round = round_points(&holes, wall, rc, min, tol).unwrap();
            assert_eq!(round.len(), 2, "{apart} apart, and joined");
            let m = boolean(&sheet, &round, Bool::Difference).unwrap();
            assert!(min_gap(&m, 2_500, tol).unwrap().is_empty(), "{apart} apart");
            // A wall between those that would have been joined.
            let between = span(&edges(&round[0]), &edges(&round[1])).len;
            let least = if joined { 2_400.0 } else { 2_290.0 };
            assert!(between >= least, "{apart} apart, {between} left");
        }
    }

    #[test]
    fn of_equally_short_bars_the_highest_is_taken() {
        // An island in a square hole, 5 mm from every side of it but for a
        // few µm: whichever side is nearest, it hangs from the top.
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        for (dx, dy) in [(0, 0), (0, 8), (8, 0), (-8, 3), (3, -8)] {
            let mut island = square(-15_000 + dx, -15_000 + dy, 30_000).remove(0);
            island.reverse();
            let hole = vec![square(-20_000, -20_000, 40_000).remove(0), island];
            let front = [square(-50_000, -50_000, 100_000)];
            for cover in [None, Some((&front[..], 1_000))] {
                let b = bridge(
                    &sheet,
                    std::slice::from_ref(&hole),
                    2_500,
                    1_300,
                    1_000_000,
                    100_000.0,
                    cover,
                    10,
                    false,
                )
                .unwrap();
                assert_eq!(b.bars.len(), 1);
                let y = b.bars[0][0].iter().map(|p| p.y).max().unwrap();
                assert!(y < -13_000, "island off by ({dx}, {dy}): a bar at {y}");
            }
        }
    }

    #[test]
    fn a_point_of_wood_between_two_overlapping_holes_is_rounded() {
        // Two overlapping diamonds, twice as high as they're wide: the hole
        // has two notches, and the wood comes to a point of 53° in each.
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let diamond = |cx: i32| -> Shape {
            vec![vec![
                Point::new(cx, -40_000),
                Point::new(cx + 20_000, 0),
                Point::new(cx, 40_000),
                Point::new(cx - 20_000, 0),
            ]]
        };
        let mut holes = boolean(&[diamond(-12_000), diamond(12_000)], &[], Bool::Union).unwrap();
        for h in &mut holes {
            if area2(&h[0]) < 0 {
                h[0].reverse();
            }
        }
        let round = round_points(&holes, 2_500, 1_270, 6_000_000, 10).unwrap();
        // The points are thin walls to the check for 2.2 mm, in ply and in
        // solid wood (1.5 × as much along x), until they're rounded.
        let before = boolean(&sheet, &holes, Bool::Difference).unwrap();
        let after = boolean(&sheet, &round, Bool::Difference).unwrap();
        for grain in [1_000, 1_500] {
            let thin =
                |m: &[Shape]| crate::validate::min_width_grain(m, 2_200, grain, true, 10).unwrap();
            assert_eq!(thin(&before).len(), 2, "{grain}");
            assert_eq!(thin(&after), [], "{grain}");
        }
        // Barely any hole lost.
        assert!(total_area2(&round) * 100 > total_area2(&holes) * 99);
    }

    #[test]
    fn an_island_held_by_pinches_is_held_by_walls_once_its_rounded() {
        // Two holes, each a bar with a spike reaching across at top and
        // bottom: the wood between the bars is held only where the spikes'
        // blunt ends (half a millimetre) nearly meet, 1 mm apart. Too small
        // a pinch for the thin-wood pass, so the sheet looks whole, but
        // rounding the points closes it.
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let side = |s: i32| -> Shape {
            let p = |x: i32, y: i32| Point::new(s * x, y);
            let mut ring = vec![
                p(-30_000, -30_000),
                p(-20_000, -30_000),
                p(-20_000, -26_000),
                p(-500, -25_250),
                p(-500, -24_750),
                p(-20_000, -24_000),
                p(-20_000, 24_000),
                p(-500, 24_750),
                p(-500, 25_250),
                p(-20_000, 26_000),
                p(-20_000, 30_000),
                p(-30_000, 30_000),
            ];
            if area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        };
        let holes = vec![side(1), side(-1)];
        let (wall, rc, min, tol) = (2_500, 1_300, 6_000_000, 10);
        let holes = cut_back_thin(&sheet, &holes, wall, rc, min, tol).unwrap();
        assert_eq!(boolean(&sheet, &holes, Bool::Difference).unwrap().len(), 1);
        // It's whole, so it gets no bars; closed as it is, the island would
        // fall out.
        let once = bridge_holes(&sheet, &holes, wall, rc, min, 1e9, None, tol).unwrap();
        assert!(once.bars.is_empty());
        let r = (wall - 8 * tol) / 2;
        let closed = offset(&offset(&holes, r, tol).unwrap(), -r, tol).unwrap();
        assert_eq!(boolean(&sheet, &closed, Bool::Difference).unwrap().len(), 2);
        // The spikes cut back where they'd meet: one sheet, no thin wood, no
        // narrow gap.
        let done = bridge_and_round(&sheet, &holes, wall, rc, min, 1e9, None, tol).unwrap();
        let m = boolean(&sheet, &done, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "{} pieces", m.len());
        assert!(min_width(&m, wall - 100, tol).unwrap().is_empty());
        assert!(min_gap(&m, 2_400, tol).unwrap().is_empty());
    }

    /// A bar's middle line, from its first end to its second.
    fn middle(bar: &Shape) -> (P, P) {
        let half = |i: usize, j: usize| {
            let (p, q) = (bar[0][i], bar[0][j]);
            (
                f64::midpoint(f64::from(p.x), f64::from(q.x)),
                f64::midpoint(f64::from(p.y), f64::from(q.y)),
            )
        };
        (half(0, 3), half(1, 2))
    }

    #[test]
    fn a_star_hangs_straight_from_the_top_by_whole_walls() {
        // A star 52 mm across in the middle of a round window, bridged as a
        // drawing is, its corners as they are: for a wall of ply, and of
        // walnut.
        let sheet = vec![disc(100_000, 360)];
        let mut star = disc(26_000, 10).remove(0);
        for (k, p) in (0i32..).zip(star.iter_mut()) {
            let (r, a) = (if k % 2 == 0 { 26_000.0 } else { 12_000.0 }, 36 * k - 90);
            let a = f64::from(a).to_radians();
            #[expect(clippy::cast_possible_truncation, reason = "test points")]
            let at = |x: f64| libm::round(r * x) as i32;
            *p = Point::new(at(libm::cos(a)), at(libm::sin(a)));
        }
        star.reverse();
        let hole = vec![vec![disc(80_000, 180).remove(0), star]];
        for wall in [2_500, 3_500] {
            let b = bridge_holes(&sheet, &hole, wall, 20, 1_000_000, 1e9, None, 10).unwrap();
            let lines: Vec<(P, P)> = b.bars.iter().map(middle).collect();
            assert_eq!(lines.len(), 2, "{lines:?}");
            // Straight down from the top, and straight out of a point below.
            for (k, (p, q)) in lines.iter().enumerate() {
                let way = libm::atan2(q.1 - p.1, q.0 - p.0).to_degrees();
                let way = way.rem_euclid(180.0);
                let straight = if k == 0 { [90.0; 2] } else { [54.0, 126.0] };
                let off = straight.map(|s| (way - s).abs());
                assert!(off[0].min(off[1]) < 0.6, "{wall}, {k}: {way}");
            }
            assert!(lines[0].0.0.abs() < 150.0 && lines[0].1.0.abs() < 150.0);
            // Its three free points are thin; those it hangs by aren't.
            let after = boolean(&sheet, &b.holes, Bool::Difference).unwrap();
            assert!(connectivity(&after).is_empty());
            let thin = min_width(&after, wall - 100, 10).unwrap();
            assert_eq!(thin.len(), 3, "{wall}: {thin:?}");
            for f in thin {
                let at = (f64::from(f.at.x), f64::from(f.at.y));
                let near = |l: &(P, P)| dist(nearest_on(*l, at), at);
                assert!(lines.iter().all(|l| near(l) > 10_000.0), "{f:?}");
            }
        }
    }

    #[test]
    fn a_bar_hides_behind_a_strip_anywhere_along_a_side() {
        // A block 100 mm wide, 10 mm under its window's side; the layer in
        // front has a strip 8 mm wide across it. Without that the bar goes
        // to the middle of the block.
        let sheet = vec![square(-80_000, -80_000, 160_000)];
        let p = Point::new;
        let block = |x: i32, top: i32, low: i32| vec![p(-x, top), p(x, top), p(x, low), p(-x, low)];
        let mut inside = block(50_000, -20_000, 20_000);
        inside.reverse();
        let holes = vec![vec![block(70_000, -30_000, 60_000), inside]];
        for at in [-41_000, -17_000, 9_500, 33_000] {
            let strip = vec![vec![
                p(at - 4_000, -80_000),
                p(at + 4_000, -80_000),
                p(at + 4_000, 80_000),
                p(at - 4_000, 80_000),
            ]];
            let cover = [strip];
            for (cover, hidden) in [(Some((&cover[..], 1_000)), 1), (None, 0)] {
                let b = bridge(
                    &sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, cover, 10, false,
                )
                .unwrap();
                assert_eq!((b.bars.len(), b.hidden), (1, hidden), "{at}");
                let x = middle(&b.bars[0]).0.0;
                let there = if hidden == 1 { f64::from(at) } else { 0.0 };
                assert!((x - there).abs() < 2_000.0, "{at}: {x}");
            }
        }
    }

    #[test]
    fn spans_are_the_shortest_and_form_a_tree() {
        // Three squares in a row and one off to the side.
        let m = vec![
            square(0, 0, 10_000),
            square(14_000, 0, 10_000),
            square(30_000, 0, 10_000),
            square(14_000, 25_000, 10_000),
        ];
        let s = spans(&m, 1e9, 2_500.0);
        assert_eq!(s.len(), 3);
        let mut lens: Vec<f64> = s.iter().map(|x| x.len).collect();
        lens.sort_by(f64::total_cmp);
        assert_eq!(lens, vec![4_000.0, 6_000.0, 15_000.0]);
        // A piece out of reach stays loose.
        assert_eq!(spans(&m, 5_000.0, 2_500.0).len(), 1);
    }

    #[test]
    fn bars_hide_behind_the_layer_in_front_where_they_can() {
        // The same rings, with the layer in front's wood a strip across the
        // left of the piece: every ring is as near its neighbour all round,
        // so the bars go behind the strip (and without it, they don't).
        let sheet = vec![disc(60_000, 720)];
        let mut holes = Vec::new();
        for (r_out, r_in) in [(50_000, 40_000), (35_000, 20_000)] {
            let mut h = disc(r_out, 720);
            let mut inner = disc(r_in, 720).remove(0);
            inner.reverse();
            h.push(inner);
            holes.push(h);
        }
        let strip = vec![vec![
            Point::new(-70_000, -6_000),
            Point::new(0, -6_000),
            Point::new(0, 6_000),
            Point::new(-70_000, 6_000),
        ]];
        let cover = [strip];
        let behind = |b: &Shape| b[0].iter().all(|p| p.x < 0 && p.y.abs() <= 6_000);
        let plain = bridge(
            &sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, None, 10, false,
        )
        .unwrap();
        assert_eq!(plain.hidden, 0);
        assert!(
            !plain.bars.iter().all(behind),
            "the plain bars happen to hide"
        );
        let out = bridge(
            &sheet,
            &holes,
            2_500,
            1_300,
            6_000_000,
            1e9,
            Some((&cover, 1_000)),
            10,
            false,
        )
        .unwrap();
        assert_eq!(out.bars.len(), 2);
        assert_eq!(out.hidden, 2);
        assert!(out.bars.iter().all(behind), "{:?}", out.bars);
        let after = boolean(&sheet, &out.holes, Bool::Difference).unwrap();
        assert!(connectivity(&after).is_empty(), "{} pieces", after.len());
        assert!(min_width(&after, 2_400, 10).unwrap().is_empty());
        assert!(min_gap(&after, 2_500, 10).unwrap().is_empty());
        // A cover that hides nothing changes nothing.
        let far = [vec![vec![
            Point::new(200_000, 200_000),
            Point::new(210_000, 200_000),
            Point::new(210_000, 210_000),
            Point::new(200_000, 210_000),
        ]]];
        let same = bridge(
            &sheet,
            &holes,
            2_500,
            1_300,
            6_000_000,
            1e9,
            Some((&far, 1_000)),
            10,
            false,
        )
        .unwrap();
        assert_eq!(same.bars, plain.bars);
    }

    #[test]
    fn rings_in_an_annular_hole_are_tied_back_and_cut_clean() {
        // A disc with a ring-shaped hole, and two loose rings inside it:
        // material = rim, an island ring, a centre disc.
        let sheet = vec![disc(60_000, 720)];
        let mut holes = Vec::new();
        for (r_out, r_in) in [(50_000, 40_000), (35_000, 20_000)] {
            let mut h = disc(r_out, 720);
            let mut inner = disc(r_in, 720).remove(0);
            inner.reverse();
            h.push(inner);
            holes.push(h);
        }
        let before = boolean(&sheet, &holes, Bool::Difference).unwrap();
        assert_eq!(before.len(), 3, "rim, island ring, centre");
        let out = bridge(
            &sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, None, 10, false,
        )
        .unwrap();
        assert_eq!(out.bars.len(), 2);
        let after = boolean(&sheet, &out.holes, Bool::Difference).unwrap();
        assert!(connectivity(&after).is_empty(), "{} pieces", after.len());
        assert!(
            min_width(&after, 2_400, 10).unwrap().is_empty(),
            "thin bars"
        );
        assert!(
            min_gap(&after, 2_500, 10).unwrap().is_empty(),
            "sharp corners"
        );
    }

    #[test]
    fn a_piece_too_near_another_gives_way_only_there() {
        // A hole like a U with 2.3 mm of wood between its arms, cut in two
        // at the bottom.
        let p = |x, y| Point::new(x, y);
        let u = vec![vec![
            p(0, 0),
            p(22_300, 0),
            p(22_300, 40_000),
            p(12_300, 40_000),
            p(12_300, 10_000),
            p(10_000, 10_000),
            p(10_000, 40_000),
            p(0, 40_000),
        ]];
        let bar = vec![vec![
            p(9_900, -1_000),
            p(12_400, -1_000),
            p(12_400, 11_000),
            p(9_900, 11_000),
        ]];
        let (wall, tol) = (2_500, 10);
        let out = cut_holes(&[u], &[bar], wall, 1_300, 6_000_000, tol).unwrap();
        // Two arms of 10 × 40 mm, one of them less 0.2 mm of its side.
        assert_eq!(out.len(), 2);
        let area = |s: &Shape| total_area2(std::slice::from_ref(s)) / 2_000_000;
        assert!(area(&out[0]) > 393, "{}", area(&out[0]));
        assert!((385..393).contains(&area(&out[1])), "{}", area(&out[1]));
        let grown = |s: &Shape| offset(std::slice::from_ref(s), wall / 2 - 2 * tol, tol).unwrap();
        let both = boolean(&grown(&out[0]), &grown(&out[1]), Bool::Intersect).unwrap();
        assert_eq!(
            both,
            Vec::<Shape>::new(),
            "the wood between is under a wall"
        );
    }

    #[test]
    fn two_bars_across_a_ring_leave_both_halves_open() {
        // Straight across, aslant and near the axes: whichever way the
        // corners round, both halves stay.
        let mut inner = disc(40_000, 720).remove(0);
        inner.reverse();
        let ring = vec![disc(50_000, 720).remove(0), inner];
        let whole = total_area2(std::slice::from_ref(&ring));
        for turn in [0.0, 0.1, 0.7, 1.3, 2.0, 2.9] {
            let at = |a: f64, r: f64| (r * libm::cos(a), r * libm::sin(a));
            let across = |a: f64| {
                let s = Span {
                    a: at(a, 40_000.0),
                    b: at(a, 50_000.0),
                    len: 10_000.0,
                };
                bar(&s, 2_500)
            };
            let bars = [across(turn), across(turn + 2.5)];
            for tol in [10, 50] {
                let left = cut_holes(
                    std::slice::from_ref(&ring),
                    &bars,
                    2_500,
                    1_300,
                    6_000_000,
                    tol,
                )
                .unwrap();
                assert_eq!(left.len(), 2, "turned {turn}, to {tol} µm");
                assert!(total_area2(&left) * 100 > whole * 97, "turned {turn}");
            }
        }
    }

    #[test]
    fn big_rings_are_tied_back_in_more_places_and_cut_clean() {
        // The same rings: the outer, 80 mm across, turns about one bar at a
        // touch, so it gets a second and a third.
        let sheet = vec![disc(60_000, 720)];
        let mut holes = Vec::new();
        for (r_out, r_in) in [(50_000, 40_000), (35_000, 20_000)] {
            let mut h = disc(r_out, 720);
            let mut inner = disc(r_in, 720).remove(0);
            inner.reverse();
            h.push(inner);
            holes.push(h);
        }
        let (wall, rc, min) = (2_500, 1_300, 6_000_000);
        let out = bridge_holes(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
        let tree = bridge(&sheet, &holes, wall, rc, min, 1e9, None, 10, false).unwrap();
        // The tree's own come first, as they were.
        assert_eq!(out.bars[..2], tree.bars[..]);
        assert!(out.bars.len() >= 4, "{} bars", out.bars.len());
        // Finished as the styles are, nothing hangs far from what holds it,
        // and nothing's thin or narrow.
        let done = bridge_and_round(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
        let farthest = |holes: &[Shape]| {
            let hold = Hold::new(&sheet, holes, &[], wall).unwrap();
            hold.hanging().iter().fold(0.0, |m, h| h.reach.max(m))
        };
        let once = cut_back_thin(&sheet, &tree.holes, wall, rc, min, 10).unwrap();
        assert!(farthest(&once) > 80_000.0);
        assert!(farthest(&done) <= 0.0, "{}", farthest(&done));
        let m = boolean(&sheet, &done, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "{} pieces", m.len());
        assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin bars");
        assert!(min_gap(&m, 2_400, 10).unwrap().is_empty(), "sharp corners");
        // The bars are all that was filled in.
        let open = total_area2(&holes);
        assert!(total_area2(&done) * 100 > open * 96, "a hole went");
    }

    /// How wide a bar is (its shorter side).
    fn width(bar: &Shape) -> f64 {
        let side = |k: usize| {
            let (p, q) = (bar[0][k], bar[0][(k + 1) % 4]);
            libm::hypot(f64::from(q.x - p.x), f64::from(q.y - p.y))
        };
        side(0).min(side(1))
    }

    #[test]
    fn a_ring_of_islands_is_closed_rather_than_its_bars_widened() {
        // Ten discs in a ring, which hangs from the rim by a small square at
        // the top. The tree ties each disc to the next, but for one pair. A
        // bar at the bottom holds the ring as a whole well enough; either
        // half of it still hangs from the top, and reaches farther from
        // there than the ring does beyond its two bars.
        let (wall, rc, min) = (2_500, 1_300, 6_000_000);
        let sheet = vec![disc(66_000, 720)];
        let mut h = disc(56_000, 720);
        let mut island = |ring: Vec<Point>, x: i32, y: i32| {
            h.push(
                ring.iter()
                    .rev()
                    .map(|p| Point::new(p.x + x, p.y + y))
                    .collect(),
            );
        };
        island(square(-4_000, -4_000, 8_000).remove(0), 0, -49_000);
        for k in 0..10 {
            let a = (f64::from(k) * 36.0).to_radians();
            #[expect(clippy::cast_possible_truncation, reason = "test points")]
            let (x, y) = (
                libm::round(33_000.0 * libm::sin(a)) as i32,
                libm::round(-33_000.0 * libm::cos(a)) as i32,
            );
            // Two in three a hair smaller, so no two sides next to each
            // other are as good.
            island(disc(9_000 - 150 * (k % 3), 180).remove(0), x, y);
        }
        let holes = [h];
        let tree = bridge(&sheet, &holes, wall, rc, min, 1e9, None, 10, false).unwrap();
        assert_eq!(tree.bars.len(), 11);
        let out = bridge_holes(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
        // 2.4 mm between two discs and 14 to the rim, and half a wall in at
        // either end.
        let long = |b: &&Shape| total_area2(std::slice::from_ref(*b)) / 2 > 30_000_000;
        let across = out.bars.iter().filter(long).count();
        assert!(across >= 1, "nothing holds the bottom");
        assert_eq!(out.bars.len() - across, 12, "the ring isn't closed");
        assert!(out.bars.iter().all(|b| width(b) < 2_510.0), "a wider bar");
        let hold = Hold::new(&sheet, &out.holes, &[], wall).unwrap();
        assert_eq!(hold.hanging(), []);
    }

    #[test]
    fn a_bar_is_as_wide_as_what_it_carries_asks_for() {
        // A disc far from the rim all round: a second bar isn't worth its
        // length, so the one there is gets wider the farther the disc
        // reaches from it.
        let (wall, rc, min) = (2_500, 1_300, 6_000_000);
        let wide = |r: i32, gap: i32| {
            let mut h = disc(r + gap, 720);
            let mut inner = disc(r, 720).remove(0);
            inner.reverse();
            h.push(inner);
            let sheet = vec![disc(r + gap + 15_000, 720)];
            let out = bridge_holes(&sheet, &[h], wall, rc, min, 1e9, None, 10).unwrap();
            assert_eq!(out.bars.len(), 1, "{r}: {} bars", out.bars.len());
            let hold = Hold::new(&sheet, &out.holes, &[], wall).unwrap();
            assert_eq!(hold.hanging(), [], "{r}");
            width(&out.bars[0])
        };
        // From the rim to the far side: 30 mm, then 52 and 61.
        let c = wide(9_000, 12_000);
        assert!((c - 2_500.0).abs() < 2.0, "{c}");
        let (a, b) = (wide(16_000, 20_000), wide(18_000, 25_000));
        assert!((a - 2_500.0 * (52.0 / 35.0 + 0.2)).abs() < 150.0, "{a}");
        assert!((b - 2_500.0 * (61.0 / 35.0 + 0.2)).abs() < 150.0, "{b}");
    }

    /// `sheet`'s hole of radius `r` with the `wood` in it.
    fn round_hole(r: i32, wood: &[Shape]) -> Vec<Shape> {
        boolean(&[disc(r, 720)], wood, Bool::Difference).unwrap()
    }

    /// A disc of radius `r`, `far` from the middle at `turn` (of a whole).
    fn disc_at(r: i32, far: f64, turn: f64) -> Shape {
        let a = core::f64::consts::TAU * turn;
        #[expect(clippy::cast_possible_truncation, reason = "test points")]
        let (x, y) = (
            libm::round(far * libm::cos(a)) as i32,
            libm::round(far * libm::sin(a)) as i32,
        );
        let mut s = disc(r, 360);
        s.iter_mut().flatten().for_each(|p| {
            p.x += x;
            p.y += y;
        });
        s
    }

    #[test]
    fn a_ring_of_pieces_as_far_apart_gets_all_its_bars() {
        // Eight discs in a ring, 6 mm from each other and 30 from the rim: a
        // tree would leave one of the eight sides open. One bar holds the
        // ring: those are too long to have twins for the looks of it.
        let sheet = vec![disc(75_000, 720)];
        let far = 6_500.0 / libm::sin(core::f64::consts::PI / 8.0);
        let ring: Vec<Shape> = (0..8)
            .map(|k| disc_at(3_500, far, f64::from(k) / 8.0))
            .collect();
        let holes = round_hole(50_000, &ring);
        let material = boolean(&sheet, &holes, Bool::Difference).unwrap();
        let mut all = spans(&material, 1e9, 2_500.0);
        assert_eq!(all.len(), 9);
        all.sort_by(|a, b| a.len.total_cmp(&b.len));
        assert!(all[7].len < 6_100.0 && all[8].len > 25_000.0, "{all:?}");
        // One disc farther out: the ring's no ring of equals any more.
        let mut uneven = ring;
        uneven[3] = disc_at(3_500, far + 1_000.0, 3.0 / 8.0);
        let holes = round_hole(50_000, &uneven);
        let material = boolean(&sheet, &holes, Bool::Difference).unwrap();
        assert_eq!(spans(&material, 1e9, 2_500.0).len(), 8);
    }

    #[test]
    fn a_hub_stands_on_all_its_spokes() {
        // Six petals near the rim and a hub in the middle, as far from each
        // of them.
        let sheet = vec![disc(75_000, 720)];
        let petals = (0..6).map(|k| disc_at(12_000, 35_000.0, f64::from(k) / 6.0));
        let wood: Vec<Shape> = petals.chain([disc(10_000, 720)]).collect();
        let holes = round_hole(50_000, &wood);
        let material = boolean(&sheet, &holes, Bool::Difference).unwrap();
        let to_hub = |s: &&Span| (s.len - 13_000.0).abs() < 2.0 * TIE;
        let all = spans(&material, 1e9, 2_500.0);
        assert_eq!((all.len(), all.iter().filter(to_hub).count()), (12, 6));
        // With walls so thin that's long.
        let all = spans(&material, 1e9, 2_000.0);
        assert_eq!((all.len(), all.iter().filter(to_hub).count()), (7, 1));
    }

    #[test]
    fn no_bar_is_tied_to_a_splinter() {
        // A big disc with a spike on it that hangs on at its very foot, the
        // nearest thing to the rim there is. It goes, and the disc hangs by
        // bars of its own.
        let sheet = vec![disc(100_000, 720)];
        let spike = vec![vec![
            Point::new(-450, -51_800),
            Point::new(0, -54_000),
            Point::new(450, -51_800),
            Point::new(0, -49_990),
        ]];
        let wood = boolean(&[disc(50_000, 720)], &[spike], Bool::Union).unwrap();
        let holes = round_hole(60_000, &wood);
        let (wall, rc, min) = (2_500, 1_300, 6_000_000);
        let holes = bridge_and_round(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
        let left = boolean(&sheet, &holes, Bool::Difference).unwrap();
        let wood = crate::hold::Holding {
            wall: 2_500.0,
            least: 2_000.0,
            grain_milli: 1_000,
            along_x: true,
        };
        assert_eq!(left.len(), 1);
        assert_eq!(crate::hold::weak(&left, &wood), []);
    }

    /// Two discs of radius 15 mm whose middles are so far apart that where
    /// they meet they're `neck` wide.
    fn two_lobes(neck: f64) -> Vec<Shape> {
        let half = libm::sqrt(15_000.0 * 15_000.0 - neck * neck / 4.0);
        let lobes = [disc_at(15_000, half, 0.0), disc_at(15_000, half, 0.5)];
        boolean(&lobes, &[], Bool::Union).unwrap()
    }

    #[test]
    fn a_point_is_grown_only_where_it_meets_another() {
        let sheet = vec![disc(75_000, 720)];
        let (wall, rc, min) = (2_500, 1_270, 6_000_000);
        let clean = |holes: &[Shape]| cut_back_thin(&sheet, holes, wall, rc, min, 10).unwrap();
        // The wood comes to a point from either side, 8 mm apart: they stay
        // as they are, for rounding.
        let wide = two_lobes(8_000.0);
        assert_eq!((wide.len(), clean(&wide)), (1, wide));
        // 4 mm apart they'd be joined by growing them: two holes.
        let narrow = two_lobes(4_000.0);
        let two = clean(&narrow);
        assert_eq!((narrow.len(), two.len()), (1, 2));
        let left = boolean(&sheet, &two, Bool::Difference).unwrap();
        assert_eq!(min_width(&left, 2_400, 10).unwrap(), []);
    }

    #[test]
    fn a_wall_a_hair_too_thin_gets_a_hair_wider() {
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let (rc, min) = (1_270, 6_000_000);
        for (is, most) in [(2_430, 2_700), (2_000, 3_100), (1_000, 3_600)] {
            let holes = [
                square(-20_000, -10_000, 20_000),
                square(is, -10_000, 20_000),
            ];
            let out = cut_back_thin(&sheet, &holes, 2_500, rc, min, 10).unwrap();
            let left = out.iter().find(|h| h[0].iter().all(|p| p.x < is)).unwrap();
            let right = out.iter().find(|h| h[0].iter().all(|p| p.x > 0)).unwrap();
            let edge = left[0].iter().map(|p| p.x).max().unwrap();
            let next = right[0].iter().map(|p| p.x).min().unwrap();
            assert!(
                (2_460..most).contains(&(next - edge)),
                "{is}: {}",
                next - edge
            );
        }
    }

    #[test]
    fn what_is_nearly_as_big_as_a_spot_that_counts_counts_too() {
        let spot = |area: i32| vec![Point::new(0, 0), Point::new(area, 0), Point::new(0, 200)];
        let counts = |areas: &[i32]| {
            let spots = areas.iter().map(|a| vec![spot(*a / 100)]).collect();
            counted(spots, 100_000).len()
        };
        // Each within a tenth of the last, till there's a gap.
        assert_eq!(
            counts(&[84_000, 200_000, 95_000, 100_000, 90_000, 70_000]),
            5
        );
        // Never under half.
        let all: Vec<i32> = (1..=120).map(|k| k * 1_000).collect();
        assert_eq!(counts(&all), 71);
        // With none that does, none does.
        assert_eq!(counts(&[99_000, 98_000]), 0);
    }

    #[test]
    fn a_long_straight_edge_is_no_neck() {
        // A hole 140 mm long, at every angle, and as it is after closing: the
        // offsets have moved its edges by a few µm. Along edges that long
        // that comes to as much as a small neck.
        for k in 0..180 {
            let a = f64::from(k).to_radians();
            let (c, s) = (libm::cos(a), libm::sin(a));
            let hole = |by: f64| -> Vec<Shape> {
                let (x, y) = (70_000.0 + by, 20_000.0 + by);
                let ring = [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| {
                    #[expect(clippy::cast_possible_truncation, reason = "test points")]
                    let at = |v: f64| libm::round(v) as i32;
                    Point::new(at(x * c - y * s), at(x * s + y * c))
                });
                vec![vec![ring.to_vec()]]
            };
            let found = necks(&hole(0.0), &hole(3.0), 1_270, 10).unwrap();
            assert_eq!(found, Vec::<Shape>::new(), "{k}°");
        }
        // Two holes 2.24 mm apart, which closing joins by a neck 1 mm wide,
        // do have one.
        let lobes = [
            disc_at(15_000, 16_120.0, 0.0),
            disc_at(15_000, 16_120.0, 0.5),
        ];
        let closed = offset(&offset(&lobes, 1_210, 10).unwrap(), -1_210, 10).unwrap();
        assert_eq!(closed.len(), 1);
        assert_eq!(necks(&lobes, &closed, 1_270, 10).unwrap().len(), 1);
    }

    #[test]
    fn a_crumb_far_from_everything_gets_no_bar() {
        let sheet = vec![disc(75_000, 720)];
        let (wall, rc, min) = (2_500, 1_270, 6_000_000);
        let with = |r: i32, far: f64| {
            let holes = round_hole(30_000, &[disc_at(r, far, 0.0)]);
            let out = bridge_and_round(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
            // The hole's area says whether there's anything in it.
            let hole = total_area2(&out) / 2;
            let left = boolean(&sheet, &out, Bool::Difference).unwrap();
            assert_eq!(left.len(), 1);
            hole < total_area2(&[disc(30_000, 720)]) / 2 - 5_000_000
        };
        // A dot 3.4 mm across in the middle of a hole 60 mm wide is a crumb;
        // near the edge, or 6 mm across, it isn't.
        assert!(!with(1_700, 0.0));
        assert!(with(1_700, 20_000.0));
        assert!(with(3_000, 0.0));
    }

    #[test]
    fn a_wall_the_pattern_left_gets_as_wide_as_what_it_carries_asks_for() {
        // A disc on a stalk of its own, 24 mm long and a wall wide, far from
        // everything else: no bar is worth it.
        let (wall, rc, min) = (2_500, 1_300, 6_000_000);
        let at = |mut s: Shape, y: i32| {
            s.iter_mut().flatten().for_each(|p| p.y += y);
            s
        };
        let sheet = vec![disc(75_000, 720)];
        let block = |x: i32, y0: i32, y1: i32| {
            let corners = [(-x, y0), (x, y0), (x, y1), (-x, y1)];
            vec![corners.map(|(x, y)| Point::new(x, y)).to_vec()]
        };
        let stalk = block(1_250, 10_000, 61_000);
        let wood = [at(disc(14_000, 720), 22_000), stalk];
        let holes = boolean(&[disc(60_000, 720)], &wood, Bool::Difference).unwrap();
        let wide = |holes: &[Shape], y: i32| {
            let left = boolean(&[block(9_000, y, y + 100)], holes, Bool::Difference).unwrap();
            let middle = |s: &&Shape| s.iter().flatten().any(|p| p.x.abs() < 6_000);
            let one = left.iter().find(middle).map(shape_box);
            one.map_or(0.0, |b| b.2 - b.0)
        };
        assert!(Hold::new(&sheet, &holes, &[], wall).unwrap().strains());
        let out = bridge_holes(&sheet, &holes, wall, rc, min, 1e9, None, 10).unwrap();
        assert!(out.bars.is_empty(), "{:?}", out.bars);
        let hold = Hold::new(&sheet, &out.holes, &[], wall).unwrap();
        assert!(!hold.strains(), "{:?}", hold.hanging());
        // At the rim it carries what reaches 52 mm; next to the disc, 29 mm.
        let (foot, half, top) = (
            wide(&out.holes, 57_500),
            wide(&out.holes, 48_000),
            wide(&out.holes, 38_500),
        );
        assert!(
            (foot - 2_500.0 * (49.5 / 35.0 + 0.2)).abs() < 250.0,
            "{foot}"
        );
        assert!(
            (half - 2_500.0 * (40.0 / 35.0 + 0.2)).abs() < 250.0,
            "{half}"
        );
        assert!(top < half && top < 3_100.0, "{top}");
    }
}
