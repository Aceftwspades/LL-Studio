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

/// The shortest span between two pieces' boundaries.
fn span(a: &[Seg], b: &[Seg]) -> Span {
    let mut best = Span {
        a: (0.0, 0.0),
        b: (0.0, 0.0),
        len: f64::MAX,
    };
    for &s in a {
        let bs = bbox(&[s]);
        for &t in b {
            if box_gap(bs, bbox(&[t])) >= best.len {
                continue;
            }
            let (d, p, q) = closest(s, t);
            if d < best.len {
                best = Span { a: p, b: q, len: d };
            }
        }
    }
    best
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
}

/// `holes` in `sheet` bridged so the sheet stays one piece: bars `wall`
/// wide along the spanning tree's spans (out to `reach`), taken out of the
/// holes as [`cut_holes`] does.
pub fn bridge_holes(
    sheet: &[Shape],
    holes: &[Shape],
    wall: i32,
    rc: i32,
    hole_min: i64,
    reach: f64,
    tol: i32,
) -> Result<Bridged, OpError> {
    let material = boolean(sheet, holes, Bool::Difference)?;
    let found = spans(&material, reach);
    if found.is_empty() {
        return Ok(Bridged {
            holes: holes.to_vec(),
            bars: Vec::new(),
        });
    }
    let bars: Vec<Shape> = found.iter().map(|s| bar(s, wall)).collect();
    Ok(Bridged {
        holes: cut_holes(holes, &bars, wall, rc, hole_min, tol)?,
        bars,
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
/// `wall` − 4·`tol` but at such points: grown by the radius, holes that far
/// apart still miss each other by 4·`tol`, so they never merge (a closing
/// any closer could join two across a wall at the offset's precision and
/// leave a sliver through it). Specks under `wall`² inside a hole are
/// dropped, and so are pieces under `hole_min` µm²: the offsets can return
/// a sliver of a few µm² where there's no hole at all.
pub fn round_points(
    holes: &[Shape],
    wall: i32,
    hole_min: i64,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let r = (wall - 8 * tol) / 2;
    if r <= 0 || holes.is_empty() {
        return Ok(holes.to_vec());
    }
    let speck = i64::from(wall) * i64::from(wall);
    let mut out = Vec::new();
    for mut h in offset(&offset(holes, r, tol)?, -r, tol)? {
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
    fn a_point_of_wood_between_two_overlapping_holes_is_rounded() {
        // Two overlapping squares, turned 45°: the hole has two notches,
        // and the wood comes to a right-angled point in each.
        let sheet = vec![square(-50_000, -50_000, 100_000)];
        let diamond = |cx: i32| -> Shape {
            vec![vec![
                Point::new(cx, -20_000),
                Point::new(cx + 20_000, 0),
                Point::new(cx, 20_000),
                Point::new(cx - 20_000, 0),
            ]]
        };
        let mut holes = boolean(&[diamond(-12_000), diamond(12_000)], &[], Bool::Union).unwrap();
        for h in &mut holes {
            if area2(&h[0]) < 0 {
                h[0].reverse();
            }
        }
        let round = round_points(&holes, 2_500, 6_000_000, 10).unwrap();
        let m = boolean(&sheet, &round, Bool::Difference).unwrap();
        // The grain check (1.5 × a 2.2 mm wall along x) no longer flags the
        // points.
        let grain = crate::validate::min_width_grain(&m, 2_200, 1_500, true, 10).unwrap();
        assert!(grain.is_empty(), "{grain:?}");
        let before = boolean(&sheet, &holes, Bool::Difference).unwrap();
        assert!(
            !crate::validate::min_width_grain(&before, 2_200, 1_500, true, 10)
                .unwrap()
                .is_empty()
        );
        // Barely any hole lost.
        assert!(total_area2(&round) * 100 > total_area2(&holes) * 99);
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
        let out = bridge_holes(&sheet, &holes, 2_500, 1_300, 6_000_000, 1e9, 10).unwrap();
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
