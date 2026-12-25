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
//! - **Bars:** a rectangle a wall wide along each span, run half a wall into
//!   the pieces at both ends. The holes lose the bars and are opened again
//!   by the corner radius, so every corner a bar makes is rounded (the
//!   bars meet the pieces in fillets); a hole piece the bars leave too small
//!   to cut stays solid.
//!
//! Lengths are µm.

use crate::flatten::area2;
use crate::geom::Point;
use crate::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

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

type Seg = ((f64, f64), (f64, f64));

fn edges(shape: &Shape) -> Vec<Seg> {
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
fn nearest_on(s: Seg, p: (f64, f64)) -> (f64, f64) {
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

fn dist(p: (f64, f64), q: (f64, f64)) -> f64 {
    libm::hypot(p.0 - q.0, p.1 - q.1)
}

/// The closest points of two disjoint segments (one of them is always an
/// endpoint when they don't cross).
fn closest(s: Seg, t: Seg) -> (f64, (f64, f64), (f64, f64)) {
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
const TIE: f64 = 50.0;

/// How far down a span is, for choosing between spans as good as each
/// other: the higher goes first, and of two as high the left one (the scale
/// leans a little, so mirror images never tie).
fn low(s: &Span) -> f64 {
    (s.a.1 + s.b.1) + (s.a.0 + s.b.0) / 8.0
}

/// Puts what's sorted by `cost` in order of choice: the cheapest first, and
/// of those within [`TIE`] of it the highest.
fn highest_first<T>(sorted: &mut [T], cost: impl Fn(&T) -> f64, span: impl Fn(&T) -> &Span) {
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
/// other (pieces with none that close stay loose).
pub fn spans(material: &[Shape], reach: f64) -> Vec<Span> {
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
    let mut parent: Vec<usize> = (0..segs.len()).collect();
    let mut out = Vec::new();
    for (_, i, j, s) in candidates {
        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
        if a != b {
            parent[a.max(b)] = a.min(b);
            out.push(s);
        }
    }
    out
}

/// A bar `wall` wide along `s`, run `wall`/2 past both ends.
pub fn bar(s: &Span, wall: i32) -> Shape {
    let (dx, dy) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
    let l = libm::hypot(dx, dy);
    let (ux, uy) = if l > 1e-9 {
        (dx / l, dy / l)
    } else {
        (1.0, 0.0)
    };
    let h = f64::from(wall) / 2.0;
    let (a, b) = (
        (s.a.0 - h * ux, s.a.1 - h * uy),
        (s.b.0 + h * ux, s.b.1 + h * uy),
    );
    let (nx, ny) = (-uy * h, ux * h);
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

/// What bridging did: the holes with the bars taken out, and the bars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bridged {
    /// The holes, bars taken out and re-opened.
    pub holes: Vec<Shape>,
    /// The bars added (one per span).
    pub bars: Vec<Shape>,
    /// How many of the bars lie wholly behind the cover.
    pub hidden: usize,
}

/// Shapes as a bitmap (even–odd), for sampling points fast.
struct Raster {
    x0: f64,
    y0: f64,
    cell: f64,
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Raster {
    /// `shapes` over the box `b` in cells `cell` µm across.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "bitmap indices of a piece-sized box"
    )]
    fn new(shapes: &[Shape], b: (f64, f64, f64, f64), cell: f64) -> Self {
        let w = (((b.2 - b.0) / cell).ceil() as usize).max(1);
        let h = (((b.3 - b.1) / cell).ceil() as usize).max(1);
        let mut on = vec![false; w * h];
        let mut xs: Vec<f64> = Vec::new();
        for r in 0..h {
            let y = b.1 + (r as f64 + 0.5) * cell;
            xs.clear();
            for ring in shapes.iter().flatten() {
                let n = ring.len();
                for i in 0..n {
                    let (p, q) = (ring[i], ring[(i + 1) % n]);
                    let (py, qy) = (f64::from(p.y), f64::from(q.y));
                    if (py > y) != (qy > y) {
                        let t = (y - py) / (qy - py);
                        xs.push(f64::from(p.x) + t * f64::from(q.x - p.x));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks_exact(2) {
                let c0 = ((pair[0] - b.0) / cell - 0.5).ceil().max(0.0) as usize;
                let c1 = ((pair[1] - b.0) / cell - 0.5).ceil().max(0.0) as usize;
                for c in c0..c1.min(w) {
                    on[r * w + c] = true;
                }
            }
        }
        Self {
            x0: b.0,
            y0: b.1,
            cell,
            w,
            h,
            on,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a bitmap index, range-checked"
    )]
    fn at(&self, p: (f64, f64)) -> bool {
        let (cx, cy) = ((p.0 - self.x0) / self.cell, (p.1 - self.y0) / self.cell);
        if cx < 0.0 || cy < 0.0 {
            return false;
        }
        let (c, r) = (cx as usize, cy as usize);
        c < self.w && r < self.h && self.on[r * self.w + c]
    }
}

/// What a span is judged against: the cover (shrunk) and the pieces.
struct Judge {
    cover: Raster,
    pieces: Raster,
}

impl Judge {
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
const HIDDEN_COST: f64 = 0.25;

/// The shortest span from each edge of `a` to `b` (and of `b` to `a`), no
/// longer than `limit`; spans starting within `near` of one already kept
/// are skipped.
fn candidates(a: &[Seg], b: &[Seg], limit: f64, near: f64) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for (from, to, flip) in [(a, b, false), (b, a, true)] {
        for &s in from {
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
fn spans_judged(material: &[Shape], reach: f64, wall: f64, judge: &Judge) -> Vec<(Span, bool)> {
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
            for c in candidates(&segs[i], &segs[j], limit, 2.0 * judge.cover.cell) {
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
    let mut parent: Vec<usize> = (0..segs.len()).collect();
    let mut out = Vec::new();
    for (_, i, j, s, h) in found {
        let (a, b) = (find(&mut parent, i), find(&mut parent, j));
        if a != b {
            parent[a.max(b)] = a.min(b);
            out.push((s, h));
        }
    }
    out
}

fn shapes_box(s: &[Shape]) -> (f64, f64, f64, f64) {
    s.iter()
        .map(shape_box)
        .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, c| {
            (b.0.min(c.0), b.1.min(c.1), b.2.max(c.2), b.3.max(c.3))
        })
}

/// `holes` in `sheet` bridged so the sheet stays one piece: bars `wall`
/// wide along the spanning tree's spans (out to `reach`), taken out of the
/// holes as [`cut_holes`] does. With `cover` (the wood of the layer in
/// front, same frame), spans behind it are preferred (see the module
/// notes); `gap` is then the extra room kept inside its edge.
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
    let material = boolean(sheet, holes, Bool::Difference)?;
    let found: Vec<(Span, bool)> = match cover {
        Some((c, gap)) if material.len() > 1 && !c.is_empty() => {
            let shrunk = offset(c, -(wall / 2 + gap), tol)?;
            let b = shapes_box(&material);
            let cell = (f64::from(wall) / 10.0).max((b.2 - b.0).max(b.3 - b.1) / 2_000.0);
            let judge = Judge {
                cover: Raster::new(&shrunk, b, cell),
                pieces: Raster::new(&material, b, cell),
            };
            spans_judged(&material, reach, f64::from(wall), &judge)
        }
        _ => spans(&material, reach)
            .into_iter()
            .map(|s| (s, false))
            .collect(),
    };
    if found.is_empty() {
        return Ok(Bridged {
            holes: holes.to_vec(),
            ..Bridged::default()
        });
    }
    let bars: Vec<Shape> = found.iter().map(|(s, _)| bar(s, wall)).collect();
    Ok(Bridged {
        holes: cut_holes(holes, &bars, wall, rc, hole_min, tol)?,
        bars,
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
/// splits it, keeps its largest piece and each other piece a wall clear of
/// those kept (two ends of one hole closer than a wall would leave a plug
/// thinner than a wall: the face filter's neck rule); pieces under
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
    let half = wall / 2;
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
        let mut pieces: Vec<(i64, Shape)> = Vec::new();
        for c in boolean(one, &near, Bool::Difference)? {
            let shrunk = offset(std::slice::from_ref(&c), -rc, tol)?;
            for p in offset(&shrunk, rc, tol)? {
                let a = total_area2(std::slice::from_ref(&p)) / 2;
                if a >= hole_min && !p.is_empty() {
                    pieces.push((a, p));
                }
            }
        }
        pieces.sort_by_key(|p| std::cmp::Reverse(p.0));
        let mut kept: Vec<(Shape, Vec<Shape>)> = Vec::new();
        for (_, mut p) in pieces {
            let grown = offset(std::slice::from_ref(&p), half, tol)?;
            let mut clear = true;
            for (_, g) in &kept {
                if !boolean(&grown, g, Bool::Intersect)?.is_empty() {
                    clear = false;
                    break;
                }
            }
            if clear {
                let outer = p.remove(0);
                p.retain(|ring| area2(ring).abs() / 2 >= speck);
                p.insert(0, outer);
                kept.push((p, grown));
            }
        }
        out.extend(kept.into_iter().map(|(p, _)| p));
    }
    Ok(out)
}

/// `holes` in `sheet` cut back wherever the wood is thinner than `wall`:
/// between two holes, or between two ends of one hole that comes round to
/// nearly meet itself (a cell whose waist was too narrow to open, but which
/// stays joined the long way round, leaves such a plug). Each thin spot,
/// the part of the wood an opening by (`wall` − 4·`tol`)/2 removes (so a
/// wall exactly `wall` wide isn't one; counted from (`wall`/2)²/2 µm², as
/// the width check counts them), grown by `wall`/2, is taken out of the
/// holes as [`cut_holes`] does. Up to four rounds; it only ever takes hole
/// away, so it can't cut the sheet apart.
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
        let thin: Vec<Shape> = boolean(&material, &opened, Bool::Difference)?
            .into_iter()
            .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= least)
            .collect();
        if thin.is_empty() {
            break;
        }
        let grown = offset(&thin, half, tol)?;
        holes = cut_holes(&holes, &grown, wall, rc, hole_min, tol)?;
    }
    Ok(holes)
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
    let speck = i64::from(wall) * i64::from(wall);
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
    // Anything less is what flattening leaves along an edge.
    let least = i64::from(rc) * i64::from(rc) / 32;
    let opened = offset(&offset(closed, -rc, tol)?, rc, tol)?;
    let narrow = boolean(closed, &opened, Bool::Difference)?;
    let mut taken = boolean(&narrow, holes, Bool::Difference)?;
    taken.retain(|s| total_area2(std::slice::from_ref(s)) / 2 >= least);
    Ok(taken)
}

/// `holes` in `sheet` tied into one piece and finished, as the field
/// styles cut them: bridged ([`bridge_holes`]), wood left thinner than a
/// wall round the bars cut back ([`cut_back_thin`]), and the points where
/// holes meet rounded ([`round_points`], which makes a wall of the wood that
/// hangs on by a pinch at such a point). Should rounding part the sheet all
/// the same, the island it leaves is bridged in turn and the whole rounded
/// again, up to [`ROUNDS`] times: the bars are a wall wide, and rounding
/// never cuts one.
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
    for round in 0..ROUNDS {
        let bridged = bridge_holes(sheet, &holes, wall, rc, hole_min, reach, cover, tol)?;
        // Re-opened round the bars, a hole can split at a neck and leave a
        // plug thinner than a wall: cut back once more (it never cuts the
        // sheet apart).
        let cut = if bridged.bars.is_empty() {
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
                let b = bridge_holes(
                    &sheet,
                    std::slice::from_ref(&hole),
                    2_500,
                    1_300,
                    1_000_000,
                    100_000.0,
                    cover,
                    10,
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

    #[test]
    fn spans_are_the_shortest_and_form_a_tree() {
        // Three squares in a row and one off to the side.
        let m = vec![
            square(0, 0, 10_000),
            square(14_000, 0, 10_000),
            square(30_000, 0, 10_000),
            square(14_000, 25_000, 10_000),
        ];
        let s = spans(&m, 1e9);
        assert_eq!(s.len(), 3);
        let mut lens: Vec<f64> = s.iter().map(|x| x.len).collect();
        lens.sort_by(f64::total_cmp);
        assert_eq!(lens, vec![4_000.0, 6_000.0, 15_000.0]);
        // A piece out of reach stays loose.
        assert_eq!(spans(&m, 5_000.0).len(), 1);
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
        let plain = bridge_holes(&sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, None, 10).unwrap();
        assert_eq!(plain.hidden, 0);
        assert!(
            !plain.bars.iter().all(behind),
            "the plain bars happen to hide"
        );
        let out = bridge_holes(
            &sheet,
            &holes,
            2_500,
            1_300,
            6_000_000,
            1e9,
            Some((&cover, 1_000)),
            10,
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
        let same = bridge_holes(
            &sheet,
            &holes,
            2_500,
            1_300,
            6_000_000,
            1e9,
            Some((&far, 1_000)),
            10,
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
        let out = bridge_holes(&sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, None, 10).unwrap();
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
}
