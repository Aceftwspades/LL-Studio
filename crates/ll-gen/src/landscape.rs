//! **Landscape scenes** (PLAN M7, v2.1 §8.1): a layered shadow-box scene,
//! each layer a ridge of land under a seeded skyline, the sky above it cut
//! away so the layers behind show through.
//!
//! - **Skyline:** 1D fractal noise (value noise in `octaves` octaves, each
//!   twice the last's frequency at half its height) across the window,
//!   `hills` features wide, `amp` high, about the layer's `horizon`.
//!   *Organic* skylines follow it every 1.5 mm (its finest hills are a
//!   few mm across); *faceted* ones join points a quarter of a hill apart
//!   with straight lines. *Ridged* noise (folded about its middle) gives
//!   the far layers peaked summits; the near ones roll.
//! - **Coulisse:** `lean` tilts the layer's land up on one side (the stage
//!   wings of a theatre: alternate layers lean opposite ways, so each
//!   frames the next), and every layer dips at the `focal` point, the gap
//!   the eye goes to.
//! - **Trees** ([`Trees`]): `trees` groups stand on the ridge, thrown at random
//!   clear of the focal dip, the cabin and each other: firs in tiers,
//!   broadleaf trees, or cypresses in a row, each sunk into the ridge. A group
//!   that finds no place is tried again with fewer trees.
//! - **Rocks:** `rocks` groups of boulders lie between them where the ground is
//!   level.
//! - **Cabin:** the focal motif (v2.1 §8.1), a body and gable roof with eaves
//!   and a chimney at the focal point of the nearest ridge, with a square
//!   window cut through it if every wall round it is a wall thick.
//! - **Birds** ([`birds`]): a flock of gulls cut through the sky backdrop,
//!   flying away from the sun.
//! - **Sun, moon and stars** ([`Heavens`]): cut through the sky, the sun with
//!   rings round it if the sky is several layers deep.
//! - **Where it all stands** ([`plan`]): the sky takes about four tenths of
//!   the window, the nearest ridge its lowest fifth, and those between stand
//!   where each shows about as much as the next, the trees in front of it
//!   counted in. The hills hide about a quarter of the sun
//!   ([`Plan::sunset`]) and none of the birds ([`Plan::clear`]). It's worked
//!   out when the scene is made; a saved one keeps the heights it was given.
//! - **Drawn shapes:** in a heart or a star the window is the shape inside
//!   its frame. Heights are shares of the window's *area* there, not of its
//!   height, so as much sky stands over the hills in a shape that comes to a
//!   point at the top as in one that comes to a point at the bottom, and
//!   places across are measured along the shape's widest stretch at that
//!   height. The skyline follows the shape's top and bottom edges as it
//!   does a circle's.
//! - **Cut clean:** the skyline keeps a gap and a wall inside the window's
//!   top and bottom, so ridges meet the frame only at the sides. Sky
//!   narrower than the minimum gap is filled and land thinner than the
//!   wood's width rule cut back (on solid wood an ellipse the grain factor
//!   wider along the grain, as the checks apply it), by turns until
//!   neither changes, the land last, opened with a ring of frame so where
//!   a ridge meets the frame isn't a corner. Sky pockets closed in by wood
//!   are filled, sky under [`crate::web::HOLE_MIN`] stays wood, and wood
//!   not joined to the rest goes to the sky, so each layer's land is one
//!   piece with the frame. A layer with trees is then checked as the
//!   validator will; trees near a finding are left off and the layer cut
//!   again, and if it still isn't clean the ridge goes bare.

mod heavens;
mod stands;

pub(crate) use heavens::BIRD;
pub use heavens::{Heavens, Openings, Stars};
pub use stands::{Growth, Trees};

use stands::Stand;

use crate::family::Grain;
use crate::tidy::past;
use crate::web::HOLE_MIN;
use core::cell::OnceCell;
use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, tidied, total_area2};
use ll_core::validate::{Finding, connectivity, min_width_grain};
use ll_model::project::Outline;
use ll_model::rng::Rng;
use std::sync::Arc;

/// One layer's skyline.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each a switch of its own in the inspector"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Solid frame round the window, µm.
    pub rim: i32,
    /// Where the skyline sits, ‰ of the window's height down from its top.
    pub horizon: i32,
    /// How far the noise lifts or drops it, µm (each way).
    pub amp: i32,
    /// Hills across the window, ×1000.
    pub hills: i32,
    /// Noise octaves, 1–6.
    pub octaves: u32,
    /// Coulisse lean, ‰ of `amp`: positive lifts the left side.
    pub lean: i32,
    /// Where the layers dip, ‰ of the window's width from its left.
    pub focal: i32,
    /// How deep they dip there, µm.
    pub dip: i32,
    /// Straight-sided (faceted) rather than organic.
    pub faceted: bool,
    /// Peaked (ridged noise: sharp summits, rounded valleys, as distant
    /// mountains look) rather than rolling.
    pub ridged: bool,
    /// Wall: the thinnest land kept, µm.
    pub wall: i32,
    /// The noise's seed (and the trees').
    pub seed: u64,
    /// Groups of trees on the ridge (0: none).
    pub trees: u32,
    /// What trees they are.
    pub kind: Trees,
    /// A tree's height, µm.
    pub tree: i32,
    /// Groups of rocks on the ridge (0: none).
    pub rocks: u32,
    /// How wide the largest of a group is, µm.
    pub rock: i32,
    /// A cabin's width at the focal point, µm (0: none).
    pub cabin: i32,
    /// The cabin has eaves and a chimney. (Those saved before it could have
    /// them have neither.)
    pub chimney: bool,
    /// `focal` goes across the whole window at the skyline's height. (In a
    /// drawn shape saved before it did it goes along the widest stretch there,
    /// and in one with two as wide, such as a heart, either can be that.)
    pub whole: bool,
}

/// What a scene is drawn in: the window inside the frame.
struct Window {
    /// The window; a drawn shape's frame can part it into several.
    shapes: Vec<Shape>,
    /// Its bounds, µm.
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    /// The whole of a drawn shape; `None` for a circle or a rectangle.
    drawn: Option<Vec<Shape>>,
    /// See [`Spec::whole`].
    whole: bool,
    /// How wide it is at even steps down it ([`Self::widths`]).
    widths: OnceCell<Vec<f64>>,
}

/// Where the edge from `a` to `b` crosses the height `y`, µm.
fn crossing((a, b): (Point, Point), y: f64) -> Option<f64> {
    ((f64::from(a.y) <= y) != (f64::from(b.y) <= y)).then(|| {
        let t = (y - f64::from(a.y)) / f64::from(b.y - a.y);
        f64::from(a.x) + t * f64::from(b.x - a.x)
    })
}

/// The stretches inside between an outline's crossings at one height.
fn stretches(mut xs: Vec<f64>) -> impl Iterator<Item = (f64, f64)> {
    xs.sort_by(f64::total_cmp);
    (0..xs.len() / 2).map(move |k| (xs[2 * k], xs[2 * k + 1]))
}

/// Whether the edge from `a` to `b` touches the box from `lt` to `rb`.
fn touches((a, b): (Point, Point), lt: Point, rb: Point) -> bool {
    let beside = |a: i32, b: i32, lo: i32, hi: i32| a.max(b) < lo || a.min(b) > hi;
    if beside(a.x, b.x, lt.x, rb.x) || beside(a.y, b.y, lt.y, rb.y) {
        return false;
    }
    // Clear of it with every corner on the same side.
    let (dx, dy) = (
        i64::from(b.x) - i64::from(a.x),
        i64::from(b.y) - i64::from(a.y),
    );
    let side = |x: i32, y: i32| {
        (dx * (i64::from(y) - i64::from(a.y)) - dy * (i64::from(x) - i64::from(a.x))).signum()
    };
    let first = side(lt.x, lt.y);
    first == 0
        || [(rb.x, lt.y), (rb.x, rb.y), (lt.x, rb.y)]
            .into_iter()
            .any(|(x, y)| side(x, y) != first)
}

impl Window {
    fn new(shapes: Vec<Shape>, drawn: Option<Vec<Shape>>) -> Option<Self> {
        let mut points = shapes.iter().flatten().flatten();
        let p = points.next()?;
        let (mut x0, mut x1, mut y0, mut y1) = (p.x, p.x, p.y, p.y);
        for p in points {
            (x0, x1) = (x0.min(p.x), x1.max(p.x));
            (y0, y1) = (y0.min(p.y), y1.max(p.y));
        }
        Some(Self {
            shapes,
            x0,
            x1,
            y0,
            y1,
            drawn,
            whole: false,
            widths: OnceCell::new(),
        })
    }

    /// It, with places in it measured as [`Spec::whole`] says.
    fn measured(self, whole: bool) -> Self {
        Self { whole, ..self }
    }

    /// The window's width and height, µm.
    fn size(&self) -> (f64, f64) {
        (f64::from(self.x1 - self.x0), f64::from(self.y1 - self.y0))
    }

    /// Its edges, each from a point to the next.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.shapes
            .iter()
            .flatten()
            .flat_map(|r| (0..r.len()).map(move |k| (r[k], r[(k + 1) % r.len()])))
    }

    /// Where the vertical line at `x` crosses the window: its top and
    /// bottom, µm (y down); `None` outside it.
    fn span(&self, x: f64) -> Option<(f64, f64)> {
        let mut ys: Option<(f64, f64)> = None;
        for (a, b) in self.edges() {
            let (ax, bx) = (f64::from(a.x), f64::from(b.x));
            if (ax <= x && x <= bx) || (bx <= x && x <= ax) {
                let y = if (bx - ax).abs() < 1e-9 {
                    f64::from(a.y.min(b.y))
                } else {
                    f64::from(a.y) + (x - ax) / (bx - ax) * f64::from(b.y - a.y)
                };
                ys = Some(ys.map_or((y, y), |(t, u)| (t.min(y), u.max(y))));
            }
        }
        ys
    }

    /// The stretches of the horizontal line at `y` inside the window, µm
    /// (left, right).
    fn chords(&self, y: f64) -> Vec<(f64, f64)> {
        stretches(self.edges().filter_map(|e| crossing(e, y)).collect()).collect()
    }

    /// How wide it is in the middle of each of [`Self::STEPS`] even steps
    /// down it, µm.
    fn widths(&self) -> &[f64] {
        self.widths.get_or_init(|| {
            let step = self.size().1 / f64::from(Self::STEPS);
            let at = |k: u32| f64::from(self.y0) + (f64::from(k) + 0.5) * step;
            let mut crossed = vec![Vec::new(); Self::STEPS as usize];
            for (a, b) in self.edges() {
                // The steps it can cross, and one more each way.
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "at most the number of steps; none under 0"
                )]
                let near = |y: i32| (f64::from(y - self.y0) / step.max(1e-9)) as u32;
                let (first, last) = (near(a.y.min(b.y)), near(a.y.max(b.y)));
                for k in first.saturating_sub(1)..(last + 2).min(Self::STEPS) {
                    if let Some(x) = crossing((a, b), at(k)) {
                        crossed[k as usize].push(x);
                    }
                }
            }
            let wide = |xs| stretches(xs).map(|(l, r)| r - l).sum();
            crossed.into_iter().map(wide).collect()
        })
    }
    /// How finely the area of a drawn window is reckoned.
    const STEPS: u32 = 400;

    /// The height `share` ‰ of the way down, µm: of a drawn window's area,
    /// of any other's height.
    fn level(&self, share: i32) -> f64 {
        let (_, h) = self.size();
        let share = f64::from(share) / 1_000.0;
        let y0 = f64::from(self.y0);
        if self.drawn.is_none() {
            return y0 + h * share;
        }
        let step = h / f64::from(Self::STEPS);
        let widths = self.widths();
        let mut left = share * widths.iter().sum::<f64>();
        let mut y = y0;
        for w in widths {
            if left <= *w {
                return y + step * if *w > 0.0 { left / w } else { 0.0 };
            }
            left -= w;
            y += step;
        }
        y
    }

    /// The share of the window above the height `y` (see [`Self::level`]), ‰.
    fn share(&self, y: f64) -> i32 {
        let (_, h) = self.size();
        let down = (y - f64::from(self.y0)) / h.max(1.0);
        let share = if self.drawn.is_none() {
            down
        } else {
            let (mut above, mut all) = (0.0, 0.0);
            for (k, wide) in (0..Self::STEPS).zip(self.widths()) {
                all += wide;
                above += wide * (down * f64::from(Self::STEPS) - f64::from(k)).clamp(0.0, 1.0);
            }
            above / all.max(1.0)
        };
        #[expect(clippy::cast_possible_truncation, reason = "at most 1,000")]
        let share = (share.clamp(0.0, 1.0) * 1_000.0).round() as i32;
        share
    }

    /// The place `across` and `down` ‰ of the window (see [`Self::level`]).
    fn place(&self, across: i32, down: i32) -> (f64, f64) {
        let y = self.level(down);
        (self.across(across, y), y)
    }

    /// The place `share` ‰ of the way across at height `y`: in a drawn window
    /// from one side of it to the other there, or along its widest stretch
    /// ([`Spec::whole`]).
    fn across(&self, share: i32, y: f64) -> f64 {
        let chords = self.chords(y).into_iter();
        let there = if self.drawn.is_none() {
            None
        } else if self.whole {
            chords.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        } else {
            chords.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        };
        let (l, r) = there.unwrap_or((f64::from(self.x0), f64::from(self.x1)));
        l + (r - l) * f64::from(share) / 1_000.0
    }

    /// Whether `(x, y)` is in the window.
    fn contains(&self, x: f64, y: f64) -> bool {
        self.chords(y).iter().any(|(l, r)| *l <= x && x <= *r)
    }

    /// Whether the box from `(l, t)` to `(r, b)` lies in the window.
    fn holds(&self, (l, t, r, b): (f64, f64, f64, f64)) -> bool {
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
        let (lt, rb) = (pt(l, t), pt(r, b));
        // An edge through the box, or none near it, says it at once.
        let crossed = |by: i32| {
            let (lt, rb) = (
                Point::new(lt.x - by, lt.y - by),
                Point::new(rb.x + by, rb.y + by),
            );
            self.edges().any(|e| touches(e, lt, rb))
        };
        let near = 2;
        if !crossed(near) {
            return self.contains(f64::midpoint(l, r), f64::midpoint(t, b));
        }
        if crossed(-near) {
            return false;
        }
        let area = vec![vec![lt, pt(r, t), rb, pt(l, b)]];
        boolean(&[area], &self.shapes, Bool::Difference).is_ok_and(|out| out.is_empty())
    }

    /// See [`sun`]: one at `(x, y)` ‰ of it.
    fn sun(&self, (x, y): (i32, i32), r: i32, wall: i32, tol: i32) -> Option<Sun> {
        if r <= 0 {
            return None;
        }
        let at = self.place(x, y);
        let (cx, cy) = Room::new(self, r + wall, tol).nearest(at)?;
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let at = Point::new(cx.floor() as i32, cy.floor() as i32);
        Some(Sun { at, r })
    }

    /// The point of it nearest `(x, y)`.
    fn nearest(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        if self.contains(x, y) {
            return Some((x, y));
        }
        let mut best: Option<(f64, (f64, f64))> = None;
        for e in self.edges() {
            let near = nearest_on(e, x, y);
            if best.is_none_or(|(d, _)| near.0 < d) {
                best = Some(near);
            }
        }
        best.map(|(_, q)| q)
    }
}

/// How far `(x, y)` is from the edge from `a` to `b`, squared, and the point
/// of the edge nearest it.
fn nearest_on((a, b): (Point, Point), x: f64, y: f64) -> (f64, P2) {
    let (ax, ay) = (f64::from(a.x), f64::from(a.y));
    let (dx, dy) = (f64::from(b.x) - ax, f64::from(b.y) - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = (ax + t * dx, ay + t * dy);
    ((q.0 - x) * (q.0 - x) + (q.1 - y) * (q.1 - y), q)
}

/// What of a window is `clear` µm or more from its edge.
struct Room<'a> {
    win: &'a Window,
    clear: i32,
    tol: i32,
    /// It, once it's been needed; `None` if there's nothing of it.
    drawn: OnceCell<Option<Window>>,
}

impl<'a> Room<'a> {
    fn new(win: &'a Window, clear: i32, tol: i32) -> Self {
        Self {
            win,
            clear,
            tol,
            drawn: OnceCell::new(),
        }
    }

    /// The point of it nearest `(x, y)`.
    fn nearest(&self, (x, y): P2) -> Option<P2> {
        // Farther than that from every edge, it's the point itself.
        let far = f64::from(self.clear + 4 * self.tol);
        let mut edges = self.win.edges();
        if self.win.contains(x, y) && edges.all(|e| nearest_on(e, x, y).0 > far * far) {
            return Some((x, y));
        }
        let room = self.drawn.get_or_init(|| {
            // It takes much less to ask whether there's any.
            let shapes = &self.win.shapes;
            if !crate::orders::fits(shapes, f64::from(self.clear - ROUGH)) {
                return None;
            }
            Window::new(offset(shapes, -self.clear, self.tol).ok()?, None)
        });
        room.as_ref()?.nearest(x, y)
    }
}

/// A drawn window at the even steps of a [`Line`].
struct Edges {
    x0: f64,
    step: f64,
    /// How far from its edge something is clear of it, µm.
    keep: f64,
    /// Over all of it and under it, `keep` away.
    beyond: (f64, f64),
    /// Where each step is, and the top and bottom there: the window's, and
    /// those of what's clear of its edge.
    at: Vec<(f64, Span, Span)>,
}

/// From where to where down a line, if anywhere, µm.
type Span = Option<(f64, f64)>;

impl Edges {
    /// `None` for a circle or a rectangle.
    fn new(win: &Window, keep: i32, tol: i32) -> Result<Option<Self>, OpError> {
        if win.drawn.is_none() {
            return Ok(None);
        }
        let clear = Window::new(offset(&win.shapes, -keep, tol)?, None);
        let (x0, x1) = (f64::from(win.x0), f64::from(win.x1));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a window's width in steps"
        )]
        let n = ((x1 - x0) / LINE_STEP).ceil().max(2.0) as u32;
        let step = (x1 - x0) / f64::from(n);
        let at = |i| {
            let x = (x0 + step * f64::from(i)).clamp(x0 + 1.0, x1 - 1.0);
            (x, win.span(x), clear.as_ref().and_then(|c| c.span(x)))
        };
        Ok(Some(Self {
            x0,
            step,
            keep: f64::from(keep),
            beyond: (f64::from(win.y0 - keep), f64::from(win.y1 + keep)),
            at: (0..=n).map(at).collect(),
        }))
    }
}

/// The line of a layer's hills across a drawn window, at even steps.
struct Line {
    x0: f64,
    step: f64,
    /// Its height at each step, µm.
    ys: Vec<f64>,
    /// Whether it runs free of the window's edge there.
    free: Vec<bool>,
    /// How high something on it may reach there.
    ceilings: Vec<f64>,
}

impl Line {
    /// `hills` (a height for each x, µm) across a window. Where it comes
    /// nearer the window's `edges` than what they keep clear:
    ///
    /// - at the window's sides, and wherever a wide stretch goes past the
    ///   edge, the hills run on into the frame, and past the place where
    ///   they meet it the layer is all land (or, below the window, all sky);
    /// - else it keeps `keep` clear of the edge: a summit just under the
    ///   frame would leave a neck of wood too thin to cut.
    fn new(edges: &Edges, hills: &dyn Fn(f64) -> f64) -> Self {
        let step = edges.step;
        /// Which edge the line is too near.
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Near {
            Neither,
            Top,
            Bottom,
        }
        struct At {
            y: f64,
            near: Near,
            /// It's past that edge.
            past: bool,
            /// The nearest height that's clear of it.
            clear: f64,
            ceiling: f64,
        }
        let mut line: Vec<At> = edges
            .at
            .iter()
            .map(|&(x, all, clear)| {
                let y = hills(x);
                let (top, bottom) = all.unwrap_or((y, y));
                let middle = f64::midpoint(top, bottom);
                let (t, b) = clear.unwrap_or((middle, middle));
                let near = if y >= t && y <= b {
                    Near::Neither
                } else if y < middle {
                    Near::Top
                } else {
                    Near::Bottom
                };
                At {
                    y,
                    near,
                    past: y < top || y > bottom,
                    clear: y.clamp(t, b),
                    ceiling: t,
                }
            })
            .collect();
        let free = line.iter().map(|a| a.near == Near::Neither).collect();
        let last = line.len() - 1;
        let mut i = 0;
        while i <= last {
            let near = line[i].near;
            let run = line[i..].iter().take_while(|a| a.near == near).count();
            let j = i + run - 1;
            if near != Near::Neither {
                let past: Vec<usize> = (i..=j).filter(|&k| line[k].past).collect();
                #[expect(clippy::cast_precision_loss, reason = "a few hundred steps")]
                let wide = run as f64 * step >= 4.0 * edges.keep;
                if i == 0 || j == last || (wide && !past.is_empty()) {
                    if let (Some(&a), Some(&b)) = (past.first(), past.last()) {
                        // The steps where it meets the edge keep its slope.
                        let from = if i == 0 { 0 } else { a + 1 };
                        let to = if j == last { last + 1 } else { b };
                        let y = if near == Near::Top {
                            edges.beyond.0
                        } else {
                            edges.beyond.1
                        };
                        for at in line.iter_mut().take(to).skip(from) {
                            at.y = y;
                        }
                    }
                } else {
                    for at in &mut line[i..=j] {
                        at.y = at.clear;
                    }
                }
            }
            i = j + 1;
        }
        Self {
            x0: edges.x0,
            step,
            free,
            ceilings: line.iter().map(|a| a.ceiling).collect(),
            ys: line.into_iter().map(|a| a.y).collect(),
        }
    }

    /// The step at or before `x`, and how far on from it `x` is (0 to 1).
    fn step_at(&self, x: f64) -> (usize, f64) {
        let t = ((x - self.x0) / self.step).clamp(0.0, self.last());
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a step along the line"
        )]
        let i = (libm::floor(t) as usize).min(self.ys.len().saturating_sub(2));
        #[expect(clippy::cast_precision_loss, reason = "a few hundred steps")]
        let on = t - i as f64;
        (i, on)
    }

    #[expect(clippy::cast_precision_loss, reason = "a few hundred steps")]
    fn last(&self) -> f64 {
        self.ys.len().saturating_sub(1) as f64
    }

    /// Its height at `x`.
    fn at(&self, x: f64) -> f64 {
        let (i, t) = self.step_at(x);
        self.ys[i] * (1.0 - t) + self.ys[i + 1] * t
    }

    /// Whether it runs free of the window's edge from `a` to `b`.
    fn free(&self, a: f64, b: f64) -> bool {
        a >= self.x0
            && b <= self.x0 + self.step * self.last()
            && self.free[self.step_at(a).0..=self.step_at(b).0 + 1]
                .iter()
                .all(|f| *f)
    }

    /// How high something on it at `x` may reach.
    fn ceiling(&self, x: f64) -> f64 {
        self.ceilings[self.step_at(x).0]
    }
}

/// The steps of a drawn window's [`Line`], µm: as fine as a round window's.
const LINE_STEP: f64 = 1_500.0;

/// The window inside `outline`'s own frame ([`window`]): none where it hasn't
/// one, or no room in it.
pub(crate) fn in_frame(outline: &Outline, tol: i32) -> Option<Vec<Shape>> {
    let frame = outline.frame()?;
    window(outline, frame.get(), tol).map(|w| w.shapes)
}

/// The window inside `outline`'s rim, or its own frame if that's wider,
/// flattened within `tol`. Its layers are clipped at such a frame: it's a hair
/// in from there, so that what's cut here is cut as it is.
fn window(outline: &Outline, rim: i32, tol: i32) -> Option<Window> {
    let rim = outline
        .frame()
        .map_or(rim, |frame| rim.max(frame.get()) + 4 * tol);
    let arc_steps = |r: i32, turn: f64| -> u32 {
        if r <= 0 {
            return 1;
        }
        let r = f64::from(r);
        let step = 2.0 * libm::acos((1.0 - f64::from(tol.max(1)) / r).clamp(-1.0, 1.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped"
        )]
        let n = (turn / step.max(1e-6)).ceil().clamp(1.0, 4_096.0) as u32;
        n
    };
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    match outline {
        Outline::Circle { diameter } => {
            let r = diameter.get() / 2 - rim;
            if r <= 0 {
                return None;
            }
            let n = arc_steps(r, core::f64::consts::TAU).max(16);
            let ring = (0..n)
                .map(|i| {
                    let a = core::f64::consts::TAU * f64::from(i) / f64::from(n);
                    pt(f64::from(r) * libm::cos(a), f64::from(r) * libm::sin(a))
                })
                .collect();
            Window::new(vec![vec![ring]], None)
        }
        Outline::RoundedRect { w, h, r, .. } => {
            let (hw, hh) = (w.get() / 2 - rim, h.get() / 2 - rim);
            if hw <= 0 || hh <= 0 {
                return None;
            }
            let rr = (r.get() - rim).clamp(0, hw.min(hh));
            let n = arc_steps(rr, core::f64::consts::FRAC_PI_2);
            let mut out = Vec::new();
            // Corners clockwise on screen from the top right (y down).
            for (cx, cy, a0) in [
                (hw - rr, -(hh - rr), -core::f64::consts::FRAC_PI_2),
                (hw - rr, hh - rr, 0.0),
                (-(hw - rr), hh - rr, core::f64::consts::FRAC_PI_2),
                (-(hw - rr), -(hh - rr), core::f64::consts::PI),
            ] {
                for i in 0..=n {
                    let a = a0 + core::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(n);
                    out.push(pt(
                        f64::from(cx) + f64::from(rr) * libm::cos(a),
                        f64::from(cy) + f64::from(rr) * libm::sin(a),
                    ));
                }
            }
            out.dedup();
            Window::new(vec![vec![out]], None)
        }
        Outline::Silhouette { points, .. } => {
            let mut ring: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
            if area2(&ring) < 0 {
                ring.reverse();
            }
            let body = vec![vec![ring]];
            let open = offset(&body, -rim, tol).ok()?;
            Window::new(open, Some(body))
        }
    }
}

/// A sun (or moon) in the sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sun {
    /// Its centre.
    pub at: Point,
    /// Its radius, µm.
    pub r: i32,
}

impl Sun {
    /// The round hole it is.
    #[must_use]
    pub fn disc(&self) -> ll_core::geom::Contour {
        crate::lace::circle(self.at.x, self.at.y, 2 * self.r, false)
    }
}

/// A sun (or moon) for the backdrop: a round aperture `r` µm across its
/// radius, centred `x`‰ of the window's width from its left and `y`‰ of
/// its height from its top, or as near to that as it fits a `wall` inside
/// the window; `None` if it doesn't fit anywhere. Behind the ridges it sets:
/// lit from behind, it glows; unlit, it reads as a moon.
#[must_use]
pub fn sun(
    outline: &Outline,
    rim: i32,
    x: i32,
    y: i32,
    r: i32,
    wall: i32,
    tol: i32,
) -> Option<Sun> {
    window(outline, rim, tol)?.sun((x, y), r, wall, tol)
}

/// A flock of birds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flock {
    /// How many there are.
    pub count: u32,
    /// The nearest one's width from wing tip to wing tip, µm.
    pub size: i32,
    /// How far down the window the nearest one flies, ‰ of its height; 0 for
    /// a little above the sun.
    pub down: i32,
    /// Where across the window the middle of the flock is, ‰ of its width; 0
    /// for beside the sun. Only for `curved` ones.
    pub across: i32,
    /// Their wings are curved and they fly in a loose flock. (A scene saved
    /// before they did has straight ones in a line.)
    pub curved: bool,
    /// What their sizes and places are drawn from.
    pub seed: u64,
}

/// A flock for the backdrop (v2.1 §8.1's bird flock on a designed line):
/// gulls cut through the sky, dark against it unlit, glowing when lit from
/// behind. They fly in a line rising away from the `sun`, on the far side of
/// the window from it, each further one smaller. Each gull's wings are 1.3
/// gaps thick and the hole is opened by half a gap, so nothing in it is
/// narrower than the wood allows; birds that don't fit a wall clear of the
/// sun and the window's edge are left out.
///
/// # Errors
/// A geometry failure.
pub fn birds(
    outline: &Outline,
    rim: i32,
    sun: Option<Sun>,
    flock: &Flock,
    min_gap: i32,
    wall: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    window(outline, rim, tol).map_or(Ok(Vec::new()), |win| {
        birds_in(&win, sun, flock, min_gap, wall, tol)
    })
}

/// [`birds`] in a window.
fn birds_in(
    win: &Window,
    sun: Option<Sun>,
    flock: &Flock,
    min_gap: i32,
    wall: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let gulls = flying(win, sun, flock, min_gap, wall);
    if gulls.is_empty() {
        return Ok(gulls);
    }
    let half_gap = min_gap / 2 + past(tol);
    let united = boolean(&gulls, &[], Bool::Union)?;
    let opened = offset(&offset(&united, -half_gap, tol)?, half_gap, tol)?;
    // And closed by half a wall, so the wood between the shoulders, where
    // the hole turns in, ends in a rounded point, not a sharp one.
    let half_wall = wall / 2 + past(tol);
    let opened = offset(&offset(&opened, half_wall, tol)?, -half_wall, tol)?;
    Ok(opened
        .into_iter()
        .filter(|c| total_area2(std::slice::from_ref(c)) / 2 >= HOLE_MIN / 4)
        .collect())
}

/// The gulls of `flock` that fit in `win`, before they're tidied up.
fn flying(win: &Window, sun: Option<Sun>, flock: &Flock, min_gap: i32, wall: i32) -> Vec<Shape> {
    if flock.count == 0 || flock.size <= 0 {
        Vec::new()
    } else if flock.curved {
        heavens::flock(win, sun, flock, min_gap, wall)
            .flatten()
            .collect()
    } else {
        straight_gulls(win, sun, flock, min_gap, wall)
    }
}

/// Gulls in a line, their wings two straight lines each.
fn straight_gulls(
    win: &Window,
    sun: Option<Sun>,
    flock: &Flock,
    min_gap: i32,
    wall: i32,
) -> Vec<Shape> {
    let (x0, x1, y0) = (win.x0, win.x1, win.y0);
    let (w, h) = win.size();
    let mut rng = Rng::new(flock.seed ^ 0x6269_7264);
    let (sx, sy, sr) = sun.map_or((0.5, 0.33, 0.0), |s| {
        (
            f64::from(s.at.x - x0) / w,
            f64::from(s.at.y - y0) / h,
            f64::from(s.r),
        )
    });
    // The far side from the sun, a little above it; rising away from it.
    let side = if sx < 0.5 { 1.0 } else { -1.0 };
    let down = if flock.down > 0 {
        f64::from(flock.down) / 1_000.0
    } else {
        (sy - 0.06).max(0.16)
    };
    let start = (sx + side * 0.18, down);
    let s0 = f64::from(flock.size);
    let t = 1.3 * f64::from(min_gap);
    let sun_c = (f64::from(x0) + sx * w, f64::from(y0) + sy * h);
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let pt = |x: f64, y: f64| Point::new(x.round() as i32, y.round() as i32);
    // They keep to the sky: above the farthest hills, nearly.
    let horizon = win.level(450);
    let mut chevrons: Vec<Shape> = Vec::new();
    let (mut x, mut y) = (f64::from(x0) + start.0 * w, f64::from(y0) + start.1 * h);
    // Each bird further off is smaller.
    let mut fade = 1.0;
    for _ in 0..flock.count {
        let sc = s0 * fade * rng.range_f64(0.9, 1.1);
        fade *= 0.86;
        let half = sc / 2.0;
        // Clear of the window's edge and the sun by a wall, or left out.
        let clear = f64::from(wall) + half + t;
        let off_sun = libm::hypot(x - sun_c.0, y - sun_c.1) >= sr + clear;
        let inside = if win.drawn.is_some() {
            win.holds((x - clear, y - clear, x + clear, y + clear)) && y + clear <= horizon
        } else {
            win.span(x - clear).is_some_and(|(top, _)| y - clear >= top)
                && win.span(x + clear).is_some_and(|(top, _)| y - clear >= top)
                && x - clear >= f64::from(x0)
                && x + clear <= f64::from(x1)
                && y + clear <= horizon
        };
        if off_sun && inside && sc > 2.2 * t {
            // A gull (y down): wing tips dipping, shoulders raised, the
            // body the low point between; a band `t` wide round that line.
            let (tip, shoulder) = (0.04 * sc, 0.26 * sc);
            let line = [
                (x - half, y - tip),
                (x - 0.24 * sc, y - shoulder),
                (x, y),
                (x + 0.24 * sc, y - shoulder),
                (x + half, y - tip),
            ];
            chevrons.push(vec![
                stroke(&line, t / 2.0)
                    .into_iter()
                    .map(|(px, py)| pt(px, py))
                    .collect(),
            ]);
        }
        // Two walls of wood between one bird and the next, at least.
        x += side * (sc * rng.range_f64(1.0, 1.4) + t + 2.0 * f64::from(wall));
        y -= sc * rng.range_f64(-0.25, 0.5);
    }
    chevrons
}

/// A band `hw` either side of the open line `line`, mitred at its joints
/// (the miter capped at twice `hw`), as one closed ring.
fn stroke(line: &[P2], hw: f64) -> Vec<P2> {
    let n = line.len();
    let normal = |a: P2, b: P2| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = libm::hypot(dx, dy).max(1e-9);
        (-dy / l, dx / l)
    };
    let side = |sign: f64| -> Vec<P2> {
        (0..n)
            .map(|i| {
                let m = if i == 0 {
                    normal(line[0], line[1])
                } else if i == n - 1 {
                    normal(line[n - 2], line[n - 1])
                } else {
                    let (a, b) = (normal(line[i - 1], line[i]), normal(line[i], line[i + 1]));
                    let (sx, sy) = (a.0 + b.0, a.1 + b.1);
                    let l = libm::hypot(sx, sy).max(1e-9);
                    // Lengthened by 1 / cos(half the turn), 2 / |a + b|,
                    // so the band keeps its width round the joint; capped.
                    let k = (2.0 / l).min(2.0);
                    (sx / l * k, sy / l * k)
                };
                (line[i].0 + sign * hw * m.0, line[i].1 + sign * hw * m.1)
            })
            .collect()
    };
    let mut ring = side(1.0);
    let mut back = side(-1.0);
    back.reverse();
    ring.extend(back);
    ring
}

/// A point, f64 µm.
type P2 = (f64, f64);
/// The wood round a sky: the land with the frame it runs on into.
type WoodRound<'a> = Box<dyn Fn(&[Shape]) -> Result<Vec<Shape>, OpError> + 'a>;

/// Fractal value noise in [0, 1] at `t` (in hills), `octaves` deep, from
/// `lattice` (a value per integer point per octave).
fn fbm(t: f64, lattice: &[Vec<f64>]) -> f64 {
    let (mut sum, mut norm, mut a, mut f) = (0.0, 0.0, 1.0, 1.0);
    for row in lattice {
        let u = t * f;
        let i = libm::floor(u);
        let s = u - i;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "t ≥ 0, within the lattice"
        )]
        let k = (i as usize).min(row.len().saturating_sub(2));
        let s = s * s * (3.0 - 2.0 * s);
        sum += a * (row[k] * (1.0 - s) + row[k + 1] * s);
        norm += a;
        a *= 0.5;
        f *= 2.0;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

/// The rise and fall of a layer's hills about its horizon.
struct Hills {
    /// How many there are across the window.
    many: f64,
    /// The noise: a lattice per octave, enough points to cross the window.
    lattice: Vec<Vec<f64>>,
    ridged: bool,
    amp: f64,
    lean: f64,
    /// Where they dip, as a share of the window's width, and how deep.
    focal: f64,
    dip: f64,
}

impl Hills {
    /// The noise of `spec`, `rng` seeded with its seed.
    fn new(spec: &Spec, focal: f64, rng: &mut Rng) -> Self {
        let many = f64::from(spec.hills.max(100)) / 1_000.0;
        let lattice = (0..spec.octaves.clamp(1, 6))
            .map(|o| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a few hundred points"
                )]
                let n = (many * f64::from(1_u32 << o)).ceil() as usize + 3;
                (0..n).map(|_| rng.f64()).collect()
            })
            .collect();
        Self {
            many,
            lattice,
            ridged: spec.ridged,
            amp: f64::from(spec.amp),
            lean: f64::from(spec.lean) / 1_000.0,
            focal,
            dip: f64::from(spec.dip),
        }
    }

    /// Their height (y down) at `u`, 0 at the window's left and 1 at its
    /// right, where the horizon is at `base`.
    fn at(&self, base: f64, u: f64) -> f64 {
        let v = fbm(u * self.many, &self.lattice);
        // Ridged: folded about the middle so summits come to a point.
        let noise = if self.ridged {
            let r = 1.0 - (v - 0.5).abs() * 2.0;
            (r * r - 0.5) * 2.0
        } else {
            (v - 0.5) * 2.0
        };
        // A dip a third of the window wide, smooth to its edges.
        let d = (u - self.focal) / (1.0 / 6.0);
        let bump = if d.abs() < 1.0 {
            let q = 1.0 - d * d;
            q * q
        } else {
            0.0
        };
        // Lean lifts one side (y down: lifting is smaller y).
        base - self.amp * noise - self.amp * self.lean * (0.5 - u) * 2.0 + self.dip * bump
    }
}

/// Where a skyline is sampled, from a little past the window's left to a
/// little past its right.
struct Steps {
    /// The window's left and its width, µm.
    x0: f64,
    w: f64,
    many: u32,
}

impl Steps {
    const PAST: f64 = 1_000.0;

    /// For a window from `x0`, `w` wide: every 1.5 mm, or where the sides of
    /// `faceted` hills meet.
    fn new((x0, w): (f64, f64), hills: &Hills, faceted: bool) -> Self {
        let step = if faceted {
            w / (hills.many * 4.0).max(2.0)
        } else {
            1_500.0
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a window's width in steps"
        )]
        let many = ((w + 2.0 * Self::PAST) / step).ceil().max(2.0) as u32;
        Self { x0, w, many }
    }

    /// Where step `i` is, µm.
    fn at(&self, i: f64) -> f64 {
        self.x0 - Self::PAST + (self.w + 2.0 * Self::PAST) * i / f64::from(self.many)
    }

    /// `hills` at `x`, straight from each step to the next.
    fn straight(&self, hills: &dyn Fn(f64) -> f64, x: f64) -> f64 {
        let t = (x - self.at(0.0)) / (self.at(1.0) - self.at(0.0));
        let i = libm::floor(t);
        let on = t - i;
        hills(self.at(i)) * (1.0 - on) + hills(self.at(i + 1.0)) * on
    }

    /// The same where it's `heights` at the steps, the first to the last.
    fn between(&self, heights: &[f64], x: f64) -> f64 {
        let t = (x - self.at(0.0)) / (self.at(1.0) - self.at(0.0));
        let t = t.clamp(0.0, f64::from(self.many));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "one of the steps"
        )]
        let i = (libm::floor(t) as u32).min(self.many - 1);
        let on = t - f64::from(i);
        heights[i as usize] * (1.0 - on) + heights[i as usize + 1] * on
    }
}

/// `land` opened by the wood's width rule, as the checks apply it: an
/// ellipse `grain`'s factor × the width along the grain and the width
/// across (a circle on ply), at least `wall` across. Squashed along the
/// grain, opened by a circle, stretched back.
///
/// # Errors
/// A geometry failure.
pub fn open_land(
    land: &[Shape],
    wall: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let a = i64::from(grain.milli.max(1_000));
    let scale = |v: i32, up: bool| {
        let v = i64::from(v);
        i32::try_from(if up { v * a / 1_000 } else { v * 1_000 / a }).unwrap_or(0)
    };
    let map = |s: &[Shape], up: bool| -> Vec<Shape> {
        s.iter()
            .map(|sh| {
                sh.iter()
                    .map(|r| {
                        let mut q: Vec<Point> = r
                            .iter()
                            .map(|p| {
                                if grain.along_x {
                                    Point::new(scale(p.x, up), p.y)
                                } else {
                                    Point::new(p.x, scale(p.y, up))
                                }
                            })
                            .collect();
                        q.dedup();
                        q
                    })
                    .collect()
            })
            .collect()
    };
    // Across the grain the width rule is w; the wall asked for, if wider,
    // across too.
    let across = grain.min_width.max(scale(wall, false));
    let half = across / 2 + past(tol);
    let squashed = map(land, false);
    let opened = offset(&offset(&squashed, -half, tol)?, half, tol)?;
    Ok(map(&opened, true))
}

/// A layer's ridge across its window: how high it is, and where there's room
/// on it for something to stand.
struct Ridge<'a> {
    win: &'a Window,
    spec: &'a Spec,
    hills: Hills,
    steps: Steps,
    /// Where its horizon is, µm.
    base: f64,
    /// How far it keeps from the window's top and bottom, µm: no summit comes
    /// near the frame above (where filling the narrow sky between would leave
    /// a thin neck of wood) and no valley reaches it below. Ridges meet the
    /// frame only at the sides, square on.
    keep: f64,
    /// Its line in a drawn window. The edge of one goes up and down: the hills
    /// run into it or keep clear of it.
    line: Option<Line>,
    /// In any other, how high it is where its straight sides meet, if it has
    /// them. (Trees stood on the smooth hills once: a project saved then has
    /// none of these.)
    corners: Vec<f64>,
}

impl<'a> Ridge<'a> {
    /// `spec`'s in `win`, whose `edges` these are if it's a drawn one.
    fn new(win: &'a Window, spec: &'a Spec, edges: Option<&Edges>, keep: i32) -> Self {
        let hills = Hills::new(spec, 0.0, &mut Rng::new(spec.seed));
        let steps = Steps::new((f64::from(win.x0), win.size().0), &hills, spec.faceted);
        let mut ridge = Self {
            win,
            spec,
            hills,
            steps,
            base: 0.0,
            keep: f64::from(keep),
            line: None,
            corners: Vec::new(),
        };
        ridge.raise(win.level(spec.horizon), edges);
        ridge
    }

    /// Its horizon goes to `base`.
    fn raise(&mut self, base: f64, edges: Option<&Edges>) {
        self.base = base;
        self.hills.focal = self.part(self.focal());
        self.line = edges.map(|e| Line::new(e, &|x| self.straight(x)));
        if self.spec.faceted && self.spec.whole && self.line.is_none() {
            let there = (0..=self.steps.many).map(|i| self.steps.at(f64::from(i)));
            self.corners = there.map(|x| self.held(x, self.span(x))).collect();
        }
    }

    /// Where the layers dip, µm.
    fn focal(&self) -> f64 {
        self.win.across(self.spec.focal, self.base)
    }

    /// How far across the window `x` is, 0 to 1.
    fn part(&self, x: f64) -> f64 {
        (x - f64::from(self.win.x0)) / self.win.size().0
    }

    /// Its hills at `x`, as high as they'd be if the window had no edge.
    fn smooth(&self, x: f64) -> f64 {
        self.hills.at(self.base, self.part(x))
    }

    /// The same with straight sides, if it has them.
    fn straight(&self, x: f64) -> f64 {
        if self.spec.faceted {
            self.steps.straight(&|x| self.smooth(x), x)
        } else {
            self.smooth(x)
        }
    }

    /// The window's top and bottom at `x`, or at its side.
    fn span(&self, x: f64) -> Span {
        let (x0, x1) = (f64::from(self.win.x0), f64::from(self.win.x1));
        self.win.span(x.clamp(x0 + 1.0, x1 - 1.0))
    }

    /// How high it is at `x`.
    fn at(&self, x: f64) -> f64 {
        match &self.line {
            Some(l) => l.at(x),
            None => self.within(x, self.span(x)),
        }
    }

    /// How high it is at `x` in a circle or a rectangle that goes from the top
    /// to the bottom of `span` there.
    fn within(&self, x: f64, span: Span) -> f64 {
        if self.corners.is_empty() {
            self.held(x, span)
        } else {
            self.steps.between(&self.corners, x)
        }
    }

    /// Its smooth hills at `x`, held clear of the ends of `span`.
    fn held(&self, x: f64, span: Span) -> f64 {
        let (y, keep) = (self.smooth(x), self.keep);
        match span {
            Some((top, bottom)) if bottom - top > 2.0 * keep => y.clamp(top + keep, bottom - keep),
            Some((top, bottom)) => f64::midpoint(top, bottom),
            None => y,
        }
    }

    /// How high something on it may reach at `x`.
    fn ceiling(&self, x: f64) -> Option<f64> {
        match &self.line {
            Some(l) => Some(l.ceiling(x)),
            None => self.span(x).map(|(top, _)| top + self.keep),
        }
    }

    /// Whether something can stand between `from` and `to`: in a drawn shape
    /// there's ground only where the hills run free of the shape's edge.
    /// Beyond, a tree would grow out of the frame's flank.
    fn free(&self, from: f64, to: f64) -> bool {
        self.line.as_ref().is_none_or(|l| l.free(from, to))
    }

    /// Whether a plain pine or a cabin can stand at `x`.
    fn ground(&self, x: f64) -> bool {
        let half = 0.3 * f64::from(self.spec.tree);
        self.free(x - half, x + half)
    }

    /// How much higher the ground is at most within `far` of `x` than there.
    fn level(&self, x: f64, far: f64) -> f64 {
        let rises = |by: f64| self.at(x) - self.at(x + by * far);
        [-1.0, -0.5, 0.5, 1.0]
            .map(rises)
            .into_iter()
            .fold(0.0, f64::max)
    }

    /// The first of a few places thrown at random across the window that
    /// `suits`, or the first of all there are from a last one on.
    fn thrown(&self, rng: &mut Rng, suits: impl Fn(f64) -> bool) -> Option<f64> {
        /// How many there are.
        const ALL: u64 = 90;
        let (x0, w) = (f64::from(self.win.x0), self.win.size().0);
        let from = rng.below(ALL);
        #[expect(clippy::cast_precision_loss, reason = "under 90")]
        let each = (0..ALL).map(|k| 0.06 + 0.88 * ((from + k) % ALL) as f64 / ALL as f64);
        let thrown: Vec<f64> = (0..20).map(|_| rng.range_f64(0.06, 0.94)).collect();
        thrown
            .into_iter()
            .chain(each)
            .map(|part| x0 + part * w)
            .find(|&x| suits(x))
    }

    /// Where its cabin stands: at the focal point, or in a drawn shape at the
    /// place nearest that with room for all of it, `gap` clear of the edge.
    fn site(&self, gap: f64) -> Option<f64> {
        if self.spec.cabin == 0 {
            return None;
        }
        let wide = f64::from(self.spec.cabin);
        let (w, focal) = (self.win.size().0, self.focal());
        let (half, up) = (0.6 * wide + gap, wide + self.keep);
        let suits = |x: f64| {
            let base = self.at(x);
            self.ground(x) && self.win.holds((x - half, base - up, x + half, base))
        };
        if self.win.drawn.is_none() || suits(focal) {
            return Some(focal);
        }
        (1..=200)
            .flat_map(|k| [-1.0, 1.0].map(|side| focal + side * f64::from(k) * w / 200.0))
            .find(|&x| suits(x))
    }

    /// What stands on it but for its cabin: trees in groups, clear of that, of
    /// the focal dip and of each other, none taller than there's room for, and
    /// rocks beside them.
    fn stands(&self) -> Vec<Stand> {
        let spec = self.spec;
        if spec.kind == Trees::Plain && spec.trees > 0 {
            return self.pines();
        }
        let (w, focal) = (self.win.size().0, self.focal());
        // What stands where, from side to side.
        let mut taken: Vec<(f64, f64)> = Vec::new();
        if let Some(x) = self.site(HUT) {
            let half = 0.6 * f64::from(spec.cabin) + HUT;
            taken.push((x - half, x + half));
        }
        let clear = |taken: &[(f64, f64)], from: f64, to: f64| {
            self.free(from, to) && taken.iter().all(|&(a, b)| to < a || from > b)
        };
        let mut out = Vec::new();
        let (tree, wall) = (f64::from(spec.tree), f64::from(spec.wall));
        // The more groups there are, the closer they come to each other and to
        // the dip.
        let thin = (3.0 / f64::from(spec.trees.max(1))).min(1.0);
        let mut rng = Rng::new(spec.seed ^ 0x7265_6573);
        let first = rng.below(2);
        for g in 0..if spec.tree > 0 { spec.trees } else { 0 } {
            // Each has its own chances: one without a place changes nothing
            // about the others. It's tried with fewer trees first.
            let seed = rng.next_u64();
            let kind = spec.kind.of(g, first);
            let apart = 0.3 * thin * tree;
            let apart = if spec.kind == Trees::Firs {
                apart
            } else {
                apart.max(stands::APART)
            };
            let placed = kind.numbers(seed).into_iter().find_map(|n| {
                let mut rng = Rng::new(seed ^ u64::from(n));
                let group = stands::group(kind, n, tree, &mut rng);
                let half = group.iter().map(|t| t.off + t.half).fold(0.0, f64::max);
                if n > 1 && half > 0.21 * w {
                    return None;
                }
                let x = self.thrown(&mut rng, |x| {
                    (x - focal).abs() >= (half + 0.05 * w).max(0.2 * w) * thin
                        && clear(&taken, x - half - apart, x + half + apart)
                        && group.iter().all(|t| {
                            let (far, by) = t.level();
                            self.level(x + t.off, far) < by
                        })
                })?;
                Some((x, half, group))
            });
            let Some((x, half, group)) = placed else {
                continue;
            };
            taken.push((x - half, x + half));
            out.extend(group.iter().filter_map(|t| {
                let x = x + t.off;
                let base = self.at(x);
                let most = self.ceiling(x).map_or(f64::MAX, |top| base - top);
                t.stand((x, base), most, wall)
            }));
        }
        let wide = f64::from(spec.rock);
        let mut rng = Rng::new(spec.seed ^ 0x726f_636b);
        for _ in 0..if spec.rock > 0 { spec.rocks } else { 0 } {
            let mut rng = Rng::new(rng.next_u64());
            let group = stands::boulders(wide, &mut rng);
            let half = group.iter().map(|b| b.0 + 0.5 * b.1).fold(0.0, f64::max);
            // On a bank it's no rock but a lump of it.
            let place = self.thrown(&mut rng, |x| {
                self.level(x, half) < 0.3 * half
                    && clear(&taken, x - half - 0.2 * wide, x + half + 0.2 * wide)
            });
            if let Some(x) = place {
                taken.push((x - half, x + half));
                out.push(stands::rocks(x, &group, |x| self.at(x), &mut rng));
            }
        }
        out
    }

    /// Its trees as they once were ([`Trees::Plain`]): groups of 1, 3 or 5
    /// pines (odd groupings), placed by dart throwing (Poisson-disc) along the
    /// window, clear of the focal dip and of each other, none taller than
    /// there's room for.
    fn pines(&self) -> Vec<Stand> {
        let spec = self.spec;
        let (x0, w) = (f64::from(self.win.x0), self.win.size().0);
        let mut rng = Rng::new(spec.seed ^ 0x7265_6573);
        let h0 = f64::from(spec.tree);
        let width = 0.6 * h0;
        let focal = f64::from(spec.focal) / 1_000.0;
        let mut centres: Vec<f64> = Vec::new();
        for _ in 0..spec.trees {
            for _ in 0..40 {
                let u = rng.range_f64(0.08, 0.92);
                let x = x0 + u * w;
                if (u - focal).abs() < 0.2
                    || centres.iter().any(|c| (c - x).abs() < 3.0 * width)
                    || !self.ground(x)
                {
                    continue;
                }
                centres.push(x);
                break;
            }
        }
        let reach = f64::from(spec.tree.max(spec.cabin)) * 0.6;
        let mut out = Vec::new();
        for c in centres {
            let n = [1, 3, 3, 5][usize::try_from(rng.below(4)).unwrap_or(0)];
            for k in 0..n {
                let off =
                    (f64::from(k) - f64::from(n - 1) / 2.0) * width * rng.range_f64(0.55, 0.8);
                let x = c + off;
                // The middle of a group tallest.
                let middle = 1.0 - 0.25 * (f64::from(k) - f64::from(n - 1) / 2.0).abs() / 2.0;
                let mut h = h0 * middle * rng.range_f64(0.8, 1.1);
                let base = self.at(x);
                if let Some(top) = self.ceiling(x) {
                    h = h.min(base - top);
                }
                // A tree under 8 walls tall is mostly its rounded point: left
                // off.
                if h > 8.0 * f64::from(spec.wall) && self.ground(x) {
                    out.push(Stand {
                        x,
                        reach,
                        shapes: vec![stands::pine(x, base, h)],
                    });
                }
            }
        }
        out
    }
}

/// The sky `spec` cuts from the window inside `outline`'s rim (the holes
/// of one landscape layer), at `min_gap` and the `grain` width rule,
/// flattened within `tol`.
///
/// # Errors
/// A rim that leaves no window, or a geometry failure.
pub fn sky(
    outline: &Outline,
    spec: &Spec,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Shape>, String> {
    let win = window(outline, spec.rim, tol)
        .ok_or_else(|| "a landscape needs room inside its rim".to_owned())?
        .measured(spec.whole);
    let geometry = |e: OpError| e.to_string();
    let (x0, x1, y0) = (win.x0, win.x1, win.y0);
    // Just as its [`Plan`] has it: the same ridge and the same trees whatever
    // wood it's cut from and however finely it's drawn.
    let planned = if spec.whole {
        window(&rough(outline), spec.rim, FINE).map(|w| w.measured(true))
    } else {
        None
    };
    let room = min_gap + spec.wall;
    let (seen, room, fine) = match &planned {
        Some(p) => (p, room.max(KEEP), FINE),
        None => (&win, room, tol),
    };
    let edges = Edges::new(seen, room, fine).map_err(geometry)?;
    let ridge = Ridge::new(seen, spec, edges.as_ref(), room);
    let keep = ridge.keep;
    let xs: Vec<f64> = match &ridge.line {
        Some(l) => {
            let at = |i: usize| l.x0 + l.step * f64::from(u32::try_from(i).unwrap_or(0));
            let ends = [f64::from(x0) - Steps::PAST, f64::from(x1) + Steps::PAST];
            let steps = (0..l.ys.len()).map(at);
            ends[..1]
                .iter()
                .copied()
                .chain(steps)
                .chain(ends[1..].iter().copied())
                .collect()
        }
        None => {
            let steps = &ridge.steps;
            (0..=steps.many).map(|i| steps.at(f64::from(i))).collect()
        }
    };
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let mut ring: Vec<Point> = xs
        .into_iter()
        .map(|x| Point::new(x.round() as i32, ridge.at(x).round() as i32))
        .collect();
    let top = y0 - 2 * min_gap - 1_000;
    ring.push(Point::new(x1 + 1_000, top));
    ring.push(Point::new(x0 - 1_000, top));
    let win_shape: &[Shape] = &win.shapes;
    // The land runs on into the frame: opened with a ring of frame round
    // the window, so where a ridge meets the frame isn't a corner to round
    // (rounding it would open a sliver of sky against the frame). A drawn
    // shape has the whole of its frame, which joins its windows if it has
    // several, less the points too thin to cut, as its layer is made.
    let ring_out = 2 * (spec.wall + min_gap);
    let wood_round: WoodRound<'_> = match &win.drawn {
        Some(body) => {
            let (close, open) = (min_gap / 2 + past(tol), grain.min_width / 2 + past(tol));
            let step = |s: &[Shape], by: i32| offset(s, by, tol).map_err(geometry);
            let closed = step(&step(body, close)?, -close)?;
            let whole = step(&step(&closed, -open)?, open)?;
            Box::new(move |sky| boolean(&whole, sky, Bool::Difference))
        }
        None => {
            let ring = boolean(
                &offset(win_shape, ring_out, tol).map_err(geometry)?,
                win_shape,
                Bool::Difference,
            )
            .map_err(geometry)?;
            Box::new(move |sky| {
                let land = boolean(win_shape, sky, Bool::Difference)?;
                boolean(&land, &ring, Bool::Union)
            })
        }
    };
    // Near the window's edge, land joins the frame: whatever thin bit is
    // left there is the frame's.
    let bare = boolean(win_shape, &[vec![ring]], Bool::Intersect).map_err(geometry)?;
    // The tidy-up below cuts the sky as the checks want it; trees stand on
    // the ridge, their wood out of the sky.
    let cut = |trees: &[Shape]| -> Result<Vec<Shape>, String> {
        let raw = if trees.is_empty() {
            bare.clone()
        } else {
            boolean(&bare, trees, Bool::Difference).map_err(geometry)?
        };
        // Sky narrower than a gap is filled and land thinner than a wall cut
        // back, by turns: each can leave a little of the other (filling the
        // sky beside a tree's narrow waist widens it again; cutting a point
        // back can open a sliver of sky), so the pair is applied until neither
        // changes, at most four times, the land last: what's left is never
        // thinner than the width rule, and a treetop cut off at its waist is
        // loose, so it goes below.
        let half_gap = min_gap / 2 + past(tol);
        let open_sky = |s: &[Shape]| -> Result<Vec<Shape>, String> {
            offset(&offset(s, -half_gap, tol).map_err(geometry)?, half_gap, tol).map_err(geometry)
        };
        let inner = offset(win_shape, -(min_gap / 4).max(4 * tol), tol).map_err(geometry)?;
        let mut land = boolean(win_shape, &raw, Bool::Difference).map_err(geometry)?;
        let mut settled = false;
        for _ in 0..4 {
            let sky = open_sky(&boolean(win_shape, &land, Bool::Difference).map_err(geometry)?)?;
            let with_frame = wood_round(&sky).map_err(geometry)?;
            // Only what the opening takes away comes off the land, and only
            // away from the window's edge: the edge comes back from the offsets
            // a little off, and those hairlines aren't wood to cut.
            let thin = boolean(
                &boolean(
                    &with_frame,
                    &open_land(&with_frame, spec.wall, grain, tol).map_err(geometry)?,
                    Bool::Difference,
                )
                .map_err(geometry)?,
                &inner,
                Bool::Intersect,
            )
            .map_err(geometry)?;
            let next = boolean(
                &boolean(win_shape, &sky, Bool::Difference).map_err(geometry)?,
                &thin,
                Bool::Difference,
            )
            .map_err(geometry)?;
            // What changed is the difference each way.
            let moved = total_area2(&boolean(&next, &land, Bool::Difference).map_err(geometry)?)
                + total_area2(&boolean(&land, &next, Bool::Difference).map_err(geometry)?);
            land = next;
            settled = moved == 0;
            if settled {
                break;
            }
        }
        let mut sky = boolean(win_shape, &land, Bool::Difference).map_err(geometry)?;
        // Where the sky narrows between two wider parts of it (a summit
        // close to a drawn frame), the two undo each other for ever: the
        // neck filled is a wall too thin, and cut away it's the neck again.
        // There the wall is made a full one.
        if !settled {
            let wood = wood_round(&sky).map_err(geometry)?;
            let necks = ll_core::validate::min_gap(&wood, min_gap, tol).map_err(geometry)?;
            if !necks.is_empty() {
                let wood =
                    crate::tidy::settle(&wood, spec.wall, min_gap, grain, tol).map_err(geometry)?;
                let left = boolean(win_shape, &wood, Bool::Difference).map_err(geometry)?;
                sky = open_sky(&left)?;
            }
        }
        // A ridge's sky is one piece, along the window's top (the skyline
        // keeps clear of it): any other piece is a pocket closed in by wood,
        // as between the tiers of trees standing close in a group, with only
        // thin webs between pockets. They're filled. A drawn window has more
        // tops than one (a heart's two lobes): what's right under any of them
        // is sky.
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let under = (keep / 2.0) as i32;
        let band: Vec<Shape> = if win.drawn.is_some() {
            let lower: Vec<Shape> = win_shape
                .iter()
                .map(|s| {
                    let down = |p: &Point| Point::new(p.x, p.y + under);
                    s.iter().map(|r| r.iter().map(down).collect()).collect()
                })
                .collect();
            boolean(win_shape, &lower, Bool::Difference).map_err(geometry)?
        } else {
            vec![vec![vec![
                Point::new(x0 - 1_000, y0 - 1_000),
                Point::new(x1 + 1_000, y0 - 1_000),
                Point::new(x1 + 1_000, y0 + under),
                Point::new(x0 - 1_000, y0 + under),
            ]]]
        };
        let mut open_air = Vec::new();
        for piece in &sky {
            if !boolean(std::slice::from_ref(piece), &band, Bool::Intersect)
                .map_err(geometry)?
                .is_empty()
            {
                open_air.push(piece.clone());
            }
        }
        if !open_air.is_empty() {
            sky = open_air;
        }
        // The booleans can leave the sky a hairline lip along the window's
        // edge that closes round a sliver of wood: opened by a hair, which
        // changes nothing a laser could cut.
        let hair = 2 * tol.max(5);
        let sky =
            offset(&offset(&sky, -hair, tol).map_err(geometry)?, hair, tol).map_err(geometry)?;
        // Wood not joined to the rest (a ridge's tip cut off at a thin neck)
        // would fall out: it goes to the sky. Joined as the checks see it:
        // the land and a ring of frame, every piece but the largest loose.
        let wood = wood_round(&sky).map_err(geometry)?;
        let sky = if wood.len() > 1 {
            let mut pieces: Vec<(i64, Shape)> = wood
                .into_iter()
                .map(|p| (total_area2(std::slice::from_ref(&p)), p))
                .collect();
            pieces.sort_by_key(|(a, _)| std::cmp::Reverse(*a));
            let loose: Vec<Shape> = pieces.into_iter().skip(1).map(|(_, p)| p).collect();
            boolean(&sky, &loose, Bool::Union).map_err(geometry)?
        } else {
            sky
        };
        Ok(sky
            .into_iter()
            .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN)
            .collect())
    };
    // Trees are decoration: a group that can't be cut clean (two tips a
    // hair under a gap apart, a waist too thin across the grain) is left
    // off. Each try is checked as the validator will (connectivity, gap,
    // the grain-aware width, on the land with a ring of frame), the trees
    // nearest each finding dropped, at most three times; then the ridge
    // goes bare, as it always cuts clean.
    let mut kept = ridge.stands();
    // The cabin at the focal point, and its window (cut once the land is
    // settled, if it lies wholly in wood with a wall all round).
    let mut window: Option<Shape> = None;
    let mut cabin_x = None;
    // As its trees know of it, or as it was before they did.
    let gap = if spec.chimney {
        HUT
    } else {
        f64::from(min_gap)
    };
    if let Some(x) = ridge.site(gap)
        && let Some((shapes, win)) = stands::cabin(
            (x, ridge.at(x)),
            f64::from(spec.cabin),
            spec.chimney,
            min_gap,
            spec.wall,
            ridge.ceiling(x),
        )
    {
        let reach = f64::from(spec.tree.max(spec.cabin)) * 0.6;
        kept.push(Stand { x, reach, shapes });
        window = win;
        cabin_x = Some(x);
    }
    let with_window = |sky: Vec<Shape>, kept: &[Stand]| -> Result<Vec<Shape>, String> {
        let (Some(win), Some(cx)) = (&window, cabin_x) else {
            return Ok(sky);
        };
        if !kept.iter().any(|s| (s.x - cx).abs() < 1.0) {
            return Ok(sky);
        }
        let one = std::slice::from_ref(win);
        let grown = offset(one, spec.wall, tol).map_err(geometry)?;
        if boolean(&grown, &sky, Bool::Intersect)
            .map_err(geometry)?
            .is_empty()
        {
            let mut out = sky;
            out.push(win.clone());
            Ok(out)
        } else {
            Ok(sky)
        }
    };
    let near = if win.drawn.is_some() {
        Window::new(offset(win_shape, ring_out, tol).map_err(geometry)?, None)
    } else {
        None
    };
    for attempt in 0..4 {
        if attempt == 3 {
            kept.clear();
        }
        let shapes: Vec<Shape> = kept.iter().flat_map(|s| s.shapes.iter().cloned()).collect();
        let sky = with_window(cut(&shapes)?, &kept)?;
        if kept.is_empty() {
            return Ok(sky);
        }
        let wood = wood_round(&sky).map_err(geometry)?;
        let mut found = connectivity(&wood);
        found.extend(
            min_width_grain(&wood, grain.min_width, grain.milli, grain.along_x, tol)
                .map_err(geometry)?,
        );
        found.extend(ll_core::validate::min_gap(&wood, min_gap, tol).map_err(geometry)?);
        // The shape's own points and notches are none of the scene's.
        if let Some(near) = &near {
            found.retain(|f| near.contains(f64::from(f.at.x), f64::from(f.at.y)));
        }
        if found.is_empty() {
            return Ok(sky);
        }
        kept.retain(|s| {
            let off = |f: &Finding| (f64::from(f.at.x) - s.x).abs();
            found.iter().all(|f| off(f) > s.reach)
        });
    }
    cut(&[])
}

/// How much of the window is sky over the farthest ridge, where there are
/// two ridges or more.
const SKY: f64 = 0.4;

/// A scene as planned ([`plan`]).
pub struct Plan {
    /// Its layers' skylines, the back first; the back one is the sky itself,
    /// a solid backdrop.
    pub layers: Vec<Option<Spec>>,
    /// The window, and what's the hills' in it.
    seen: Option<(Window, Hilltops)>,
}

/// The highest of a scene's hills at even steps across its window: where
/// along it, and how high they reach there, µm.
type Hilltops = Vec<(f64, f64)>;

impl Plan {
    /// About where the [`sun`] is in its window; `None` if there may be no
    /// room for it.
    #[must_use]
    pub fn sun(&self, x: i32, y: i32, r: i32, wall: i32) -> Option<Sun> {
        self.seen.as_ref()?.0.sun((x, y), r, wall + ROUGH, FINE)
    }

    /// How far down the window a sun `r` µm in radius goes, `x` ‰ of the way
    /// across, so that the hills hide about a quarter of it: ‰.
    #[must_use]
    pub fn sunset(&self, x: i32, r: i32, wall: i32) -> i32 {
        let usual = 330;
        let Some((win, hills)) = &self.seen else {
            return usual;
        };
        let room = Room::new(win, r + wall, FINE);
        let r = f64::from(r);
        let seen = |down: i32| -> f64 {
            let at = win.place(x, down);
            let (cx, cy) = room.nearest(at).unwrap_or(at);
            let (mut over, mut all) = (0.0, 0.0);
            for (x, hill) in hills {
                let half = (r * r - (x - cx) * (x - cx)).max(0.0).sqrt();
                all += 2.0 * half;
                over += (hill - (cy - half)).clamp(0.0, 2.0 * half);
            }
            over / all.max(1.0)
        };
        let (mut high, mut low) = (150, 450);
        while low - high > 5 {
            let half = i32::midpoint(high, low);
            if seen(half) >= 0.75 {
                high = half;
            } else {
                low = half;
            }
        }
        high
    }

    /// `flock` (of [curved](Flock::curved) wings) where it's clear of the
    /// hills: beside `sun`, as low as it can be, or elsewhere. Where there's
    /// no room for it, its birds are smaller, and then there are fewer. All
    /// that are left fit wherever walls and gaps are no larger than these.
    /// `None` where there's no room for one.
    #[must_use]
    pub fn clear(&self, sun: Option<Sun>, flock: &Flock, min_gap: i32, wall: i32) -> Option<Flock> {
        let (win, hills) = self.seen.as_ref()?;
        // Wholly over the hills, a wall away from them.
        let flies = |gull: &Shape| {
            gull.iter().flatten().all(|p| {
                let at = hills.partition_point(|(x, _)| *x < f64::from(p.x));
                let hill = hills.get(at.min(hills.len().saturating_sub(1)));
                hill.is_none_or(|(_, y)| f64::from(p.y + wall) < *y)
            })
        };
        let fits = |f: &Flock| {
            let mut gulls = heavens::flock(win, sun, f, min_gap, wall + ROUGH);
            gulls.all(|g| g.is_some_and(|g| flies(&g)))
        };
        let sizes = [1_000, 800, 650].map(|k| {
            let smaller = crate::family::scaled(flock.size, k, 1_000);
            smaller.max(flock.size.min(BIRD))
        });
        for count in (1..=flock.count).rev() {
            for (k, size) in sizes.into_iter().enumerate() {
                if size <= 0 || (k > 0 && size == sizes[k - 1]) {
                    continue;
                }
                for across in [flock.across, 330, 670, 250, 750, 500, 170, 830] {
                    let mut there = (4..=20).rev().map(|k| Flock {
                        count,
                        size,
                        down: 20 * k,
                        across,
                        ..*flock
                    });
                    if let Some(f) = there.find(&fits) {
                        return Some(f);
                    }
                }
            }
        }
        None
    }
}

/// How finely the window of a [`Plan`] is followed, µm.
const FINE: i32 = 20;

/// How far from the real one the outline of a drawn shape may be in a
/// [`Plan`], µm.
const ROUGH: i32 = 100;

/// `outline` with the points left out that hardly show ([`ROUGH`]). Some
/// drawings have thousands, and where its curves are tighter than the frame is
/// wide, finding the window among them takes a third of a second.
pub(crate) fn rough(outline: &Outline) -> Outline {
    let mut rough = outline.clone();
    if let Outline::Silhouette { points, .. } = &mut rough {
        let ring = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
        // Within a fifth of the tolerance.
        let few = tidied(vec![vec![ring]], 5 * ROUGH);
        if let Some(ring) = few.first().and_then(|s| s.first()) {
            *points = Arc::new(ring.iter().map(|p| (p.x, p.y)).collect());
        }
    }
    rough
}

/// How far beyond its eaves nothing stands beside a cabin, µm: a gap in any
/// wood.
const HUT: f64 = 3_000.0;

/// What the walls and gaps of any wood take beside a [`Plan`]'s ridges, µm.
const KEEP: i32 = 7_500;

/// The thinnest walls of any wood, µm: the most trees stand with them.
const THIN: i32 = 2_500;

/// Lifts the line `ys` over `columns` (evenly across the window) to the top of
/// what `ring` goes round, where it's higher.
fn raise(ys: &mut [f64], columns: &[(f64, f64, f64)], ring: &[Point]) {
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (l, r) = if a.x <= b.x { (*a, b) } else { (b, *a) };
        let (from, to) = (f64::from(l.x), f64::from(r.x));
        let first = columns.partition_point(|c| c.0 < from);
        for (y, (x, ..)) in ys.iter_mut().zip(columns).skip(first) {
            if *x >= to {
                break;
            }
            let part = (x - from) / (to - from);
            *y = y.min(f64::from(l.y) + part * f64::from(r.y - l.y));
        }
    }
}

/// Raises or lowers the ridges behind the nearest until each, with the trees
/// on it, shows about as much of itself as the next: at even heights one can
/// happen to stand hardly over what's in front of it. How high they all reach
/// then.
fn share_out(plan: &mut [Option<Spec>], win: &Window) -> Result<Hilltops, OpError> {
    const COLUMNS: u32 = 240;
    let (w, _) = win.size();
    let x0 = f64::from(win.x0);
    // Where along the window, and its top and bottom there.
    let columns: Vec<(f64, f64, f64)> = (0..COLUMNS)
        .filter_map(|k| {
            let x = x0 + w * (f64::from(k) + 0.5) / f64::from(COLUMNS);
            win.span(x).map(|(top, bottom)| (x, top, bottom))
        })
        .collect();
    let all: f64 = columns.iter().map(|(_, top, bottom)| bottom - top).sum();
    let edges = Edges::new(win, KEEP, FINE)?;
    // The line of what's in front, and how much of the window a ridge shows
    // over it.
    let mut front: Vec<f64> = columns.iter().map(|c| c.2).collect();
    let line = |ridge: &Ridge<'_>| -> Vec<f64> {
        let at = |&(x, top, bottom): &(f64, f64, f64)| match &ridge.line {
            Some(l) => l.at(x).clamp(top, bottom),
            None => ridge.within(x, Some((top, bottom))).clamp(top, bottom),
        };
        let mut line: Vec<f64> = columns.iter().map(at).collect();
        for stand in ridge.stands() {
            for ring in stand.shapes.iter().flatten() {
                raise(&mut line, &columns, ring);
            }
        }
        line
    };
    let shows = |line: &[f64], front: &[f64]| -> f64 {
        let over = line.iter().zip(front).map(|(y, f)| (f - y).max(0.0));
        over.sum::<f64>() / all
    };
    let tops: Vec<f64> = columns.iter().map(|c| c.1).collect();
    let ridges = u32::try_from(plan.iter().flatten().count()).unwrap_or(1);
    for (spec, behind) in plan.iter_mut().rev().flatten().zip((1..=ridges).rev()) {
        // The scene is the same in every wood.
        let mut thin = Spec {
            wall: THIN,
            ..*spec
        };
        if behind < ridges {
            // The height at which it shows its share of what's left.
            let share = (shows(&tops, &front) - SKY) / f64::from(behind);
            let (mut low, mut high) = (f64::from(win.y1), f64::from(win.y0));
            let mut ridge = Ridge::new(win, &thin, edges.as_ref(), KEEP);
            for _ in 0..14 {
                ridge.raise(f64::midpoint(low, high), edges.as_ref());
                if shows(&line(&ridge), &front) < share {
                    low = ridge.base;
                } else {
                    high = ridge.base;
                }
            }
            thin.horizon = win.share(f64::midpoint(low, high));
            spec.horizon = thin.horizon;
        }
        let there = line(&Ridge::new(win, &thin, edges.as_ref(), KEEP));
        for (f, y) in front.iter_mut().zip(there) {
            *f = f.min(y);
        }
    }
    Ok(columns.iter().map(|c| c.0).zip(front).collect())
}

/// The scene's layers, back first: `layers` skylines (2–9) for the window
/// inside `outline`'s rim, seeded `seed`. The back layer is a solid backdrop
/// (the sky); the others descend toward the front, each showing about as much
/// as the next, alternate their lean, and dip together at one focal point: the
/// farthest are peaked mountains, tallest and most jagged, the nearest low
/// rolling hills, with trees, rocks and a cabin if there are to be `trees`.
/// But for the `wall`, and small trees that are nothing but that, it's the
/// same scene in every wood.
#[must_use]
pub fn plan(
    layers: u32,
    outline: &Outline,
    rim: i32,
    wall: i32,
    faceted: bool,
    trees: Option<Growth>,
    seed: u64,
) -> Plan {
    let n = layers.clamp(2, 9);
    let height = outline.size().1 - 2 * rim;
    let mut rng = Rng::new(seed);
    // The focal point on a third, left or right.
    let focal = if rng.below(2) == 0 { 333 } else { 667 };
    let lean_first = if rng.below(2) == 0 { 1 } else { -1 };
    let art = n - 1;
    let mut layers: Vec<Option<Spec>> = (0..n)
        .map(|i| {
            if i == 0 {
                return None;
            }
            // 0 for the farthest ridge, 1 for the nearest.
            let t = if art > 1 {
                f64::from(i - 1) / f64::from(art - 1)
            } else {
                0.5
            };
            // How near it is, for its trees: a scene's only ridge has them too.
            let near = if art > 1 { t } else { 1.0 };
            let part = |of: f64| f64::from(height) * of;
            // On a small piece the trees are larger beside the hills, or
            // there'd be nothing of them.
            let tall = trees.map_or(1.0, |t| f64::from(t.tall) / 1e3);
            let tree = part(tall * (0.06 + 0.12 * near))
                .max((12_000.0 * (1.0 + near)).min(part(0.26 * near)));
            let rock = part(0.03 + 0.045 * near);
            #[expect(clippy::cast_possible_truncation, reason = "‰ and µm")]
            let spec = Spec {
                rim,
                // The nearest ridge in the window's lowest fifth. The others
                // are moved to where each shows its share.
                horizon: (380.0 + 420.0 * t).round() as i32,
                amp: (f64::from(height) * (0.17 - 0.07 * t)).round() as i32,
                // Adjacent layers' frequencies at least 20% apart.
                hills: (1_000.0 * (2.4 - 1.0 * t) * if i % 2 == 0 { 1.25 } else { 1.0 }).round()
                    as i32,
                octaves: 5 - u32::from(t > 0.25) - u32::from(t > 0.5) - u32::from(t > 0.75),
                lean: 600 * lean_first * if i % 2 == 0 { -1 } else { 1 },
                focal,
                dip: (f64::from(height) * (0.06 + 0.04 * t)).round() as i32,
                faceted,
                ridged: t < 0.5,
                wall,
                seed: rng.next_u64(),
                // Trees and rocks on the nearest ridges only, bigger the nearer.
                trees: match trees {
                    Some(t) if near > 0.99 => t.groups,
                    Some(t) if near > 0.45 => t.groups * 2 / 3,
                    _ => 0,
                },
                kind: trees.map(|t| t.kind).unwrap_or_default(),
                tree: tree.round() as i32,
                // Smaller ones would only be bumps.
                rocks: if trees.is_none() || rock < 11_000.0 {
                    0
                } else if near > 0.99 {
                    2
                } else {
                    u32::from(near > 0.6)
                },
                rock: rock.max(13_000.0).round() as i32,
                // A cabin at the focal point of the nearest ridge.
                cabin: if trees.is_some() && t > 0.99 {
                    (f64::from(height) * 0.11).round() as i32
                } else {
                    0
                },
                chimney: true,
                whole: true,
            };
            Some(spec)
        })
        .collect();
    let seen = window(&rough(outline), rim, FINE).and_then(|win| {
        let win = win.measured(true);
        let hills = share_out(&mut layers, &win).ok()?;
        Some((win, hills))
    });
    Plan { layers, seen }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;

    fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO)
    }

    #[test]
    fn layers_descend_and_each_cuts_one_clean_sky() {
        let outline = Outline::RoundedRect {
            w: um(240_000),
            h: um(180_000),
            r: um(6_000),
            frame: None,
        };
        let trees = Growth::named("firs");
        let plan = plan(6, &outline, 18_000, 2_500, false, trees, 7).layers;
        assert!(plan[0].is_none(), "the back is the sky");
        let mut areas = Vec::new();
        for s in plan.iter().flatten() {
            let sky =
                sky(&outline, s, 2_500, &Grain::PLY, 20).unwrap_or_else(|e| unreachable!("{e}"));
            assert!(!sky.is_empty());
            areas.push(total_area2(&sky) / 2);
            // The sky stays inside the window.
            for p in sky.iter().flatten().flatten() {
                assert!(p.x.abs() <= 102_000 && p.y.abs() <= 72_000, "{p:?}");
            }
        }
        // Nearer ridges sit lower: more sky on each layer toward the front,
        // and about 2/5 of the window above the farthest.
        assert!(areas.windows(2).all(|p| p[0] < p[1]), "{areas:?}");
        let window = 204_000_i64 * 144_000;
        assert!(
            (window * 3 / 10..window / 2).contains(&areas[0]),
            "{areas:?}"
        );
        // Same seed, same skylines; another seed, another.
        let planned = |seed| super::plan(6, &outline, 18_000, 2_500, false, trees, seed).layers;
        assert_eq!(planned(7), plan);
        assert_ne!(planned(8), plan);
    }

    /// Another kind of trees for each seed.
    pub(super) fn kind_of(seed: u64) -> Option<Growth> {
        Some(Growth::ALL[usize::try_from(seed % 6).unwrap_or(0)].1)
    }

    /// A triangle 200 × 180 mm, point up or down, in an 18 mm frame.
    fn triangle(up: bool) -> Outline {
        let y = if up { 90_000 } else { -90_000 };
        Outline::Silhouette {
            w: um(200_000),
            h: um(180_000),
            frame: um(18_000),
            points: std::sync::Arc::new(vec![(0, -y), (100_000, y), (-100_000, y)]),
            regions: std::sync::Arc::new(Vec::new()),
        }
    }

    /// What's still open of the window past each of a scene's ridges, the
    /// nearest first; before those, the window.
    pub(super) fn open_past(outline: &Outline, plan: &Plan) -> Vec<Vec<Shape>> {
        let win = window(outline, 18_000, 20).unwrap_or_else(|| unreachable!("room"));
        let mut out = vec![win.shapes];
        for spec in plan.layers.iter().flatten().rev() {
            let sky =
                sky(outline, spec, 2_500, &Grain::PLY, 50).unwrap_or_else(|e| unreachable!("{e}"));
            let past = boolean(&out[out.len() - 1], &sky, Bool::Intersect).unwrap_or_default();
            out.push(past);
        }
        out
    }

    /// A round window, an upright one and one in a drawn shape.
    pub(super) fn windows() -> [Outline; 3] {
        let round = Outline::Circle {
            diameter: um(260_000),
        };
        let upright = Outline::RoundedRect {
            w: um(195_000),
            h: um(260_000),
            r: um(12_000),
            frame: None,
        };
        [round, upright, triangle(false)]
    }

    #[test]
    fn each_ridge_shows_about_as_much_as_the_next() {
        for outline in windows() {
            for (layers, seed) in [(5, 1), (7, 2), (7, 3), (9, 4)] {
                let trees = kind_of(seed);
                let plan = plan(layers, &outline, 18_000, 2_500, seed % 2 == 0, trees, seed);
                let open: Vec<i64> = open_past(&outline, &plan)
                    .iter()
                    .map(|s| total_area2(s))
                    .collect();
                // In thousandths of the window, the nearest first: that one is
                // most of the ground.
                let shown: Vec<i64> = open
                    .windows(2)
                    .map(|o| (o[0] - o[1]) * 1_000 / open[0])
                    .collect();
                let behind = &shown[1..];
                let even = behind.iter().sum::<i64>() / i64::try_from(behind.len()).unwrap_or(1);
                let of = format!("{layers} layers, {seed}, {:?}", outline.size());
                assert!(behind.iter().all(|s| 2 * s >= even), "{of}: {shown:?}");
                // And the sky above them all has its share.
                let sky = open[open.len() - 1] * 100 / open[0];
                assert!((33..=47).contains(&sky), "{of}: {sky} %");
            }
        }
    }

    /// What stands on `spec`'s ridge, as both its plan and its cut have it, and
    /// where its cabin is.
    fn stands_of(outline: &Outline, spec: &Spec) -> (Vec<Stand>, Option<f64>) {
        let win = window(&rough(outline), spec.rim, FINE).unwrap_or_else(|| unreachable!("room"));
        let win = win.measured(true);
        let edges = Edges::new(&win, KEEP, FINE).unwrap_or_else(|e| unreachable!("{e}"));
        let ridge = Ridge::new(&win, spec, edges.as_ref(), KEEP);
        (ridge.stands(), ridge.site(HUT))
    }

    /// How many stand on the nearest ridge and on the one behind it, in scenes
    /// of three ridges in these rolls.
    fn grown(
        outline: &Outline,
        growth: Growth,
        rolls: std::ops::Range<u64>,
    ) -> Vec<(usize, usize)> {
        let of = |seed| {
            let plan = plan(4, outline, 18_000, 2_500, seed % 2 == 0, Some(growth), seed);
            let on = |spec: &Option<Spec>| {
                let bare = |s: Spec| Spec { rocks: 0, ..s };
                spec.map_or(0, |s| stands_of(outline, &bare(s)).0.len())
            };
            (on(&plan.layers[3]), on(&plan.layers[2]))
        };
        rolls.map(of).collect()
    }

    #[test]
    fn small_pieces_have_trees_too() {
        for (name, growth) in &Growth::ALL[..5] {
            for (size, behind) in [(120_000, false), (140_000, false), (160_000, true)] {
                let round = Outline::Circle { diameter: um(size) };
                let all = grown(&round, *growth, 0..20);
                let bare = all.iter().filter(|(near, _)| *near == 0).count();
                assert!(bare < 2, "{name} on {size}: {all:?}");
                let wooded = all.iter().filter(|(_, far)| *far > 0).count();
                assert!(!behind || wooded > 10, "{name} on {size}: {all:?}");
            }
        }
    }

    #[test]
    fn a_forest_has_more_firs_than_a_few_groups() {
        for outline in windows() {
            let of = |name: &str| -> usize {
                let growth = Growth::named(name).unwrap_or_else(|| unreachable!("{name}"));
                let all = grown(&outline, growth, 0..16);
                all.iter().map(|(near, far)| near + far).sum()
            };
            let (firs, forest) = (of("firs"), of("forest"));
            assert!(forest * 10 > firs * 13, "{firs} firs, {forest} in a forest");
        }
    }

    #[test]
    fn nothing_stands_on_the_cabin() {
        for outline in windows() {
            for seed in 0..24 {
                let plan = plan(
                    5,
                    &outline,
                    18_000,
                    2_500,
                    seed % 3 == 0,
                    kind_of(seed % 5),
                    seed,
                );
                let Some(spec) = plan.layers[4] else {
                    unreachable!("a ridge")
                };
                let (stands, hut) = stands_of(&outline, &spec);
                let Some(hut) = hut else {
                    continue;
                };
                let half = 0.6 * f64::from(spec.cabin);
                for p in stands.iter().flat_map(|s| &s.shapes).flatten().flatten() {
                    let off = (f64::from(p.x) - hut).abs();
                    assert!(off > half, "{seed}: {off} from the middle of it");
                }
            }
        }
    }

    /// Trees, rocks and all are on the wood they're cut from as they were
    /// planned: none is left off for being hard to cut, whatever the wood.
    #[test]
    fn what_stands_on_a_ridge_is_cut() {
        let (mut all, mut lost) = (0, Vec::new());
        for outline in windows() {
            for seed in 0..8 {
                let (kind, growth) = Growth::ALL[usize::try_from(seed % 5).unwrap_or(0)];
                let faceted = seed % 3 == 0;
                let plan = plan(5, &outline, 18_000, 2_500, faceted, Some(growth), seed);
                for spec in plan.layers.iter().rev().take(2).flatten() {
                    for (min_width, gap, milli) in [
                        (2_000, 2_500, 1_000),
                        (2_200, 2_500, 1_500),
                        (2_500, 2_800, 1_800),
                    ] {
                        let wood = crate::recipe::Wood::of(min_width, gap, milli);
                        let spec = Spec {
                            wall: wood.wall,
                            ..*spec
                        };
                        let grain = Grain {
                            min_width,
                            milli,
                            along_x: true,
                        };
                        let sky = sky(&outline, &spec, gap, &grain, 20)
                            .unwrap_or_else(|e| unreachable!("{e}"));
                        for stand in stands_of(&outline, &spec).0 {
                            all += 1;
                            let open = boolean(&stand.shapes, &sky, Bool::Intersect);
                            let gone = total_area2(&open.unwrap_or_default());
                            if gone * 8 > total_area2(&stand.shapes) {
                                let (w, h) = outline.size();
                                lost.push(format!(
                                    "{w} × {h}, {seed}, {kind:?}, {} mm walls: at {:.0}, {} %",
                                    f64::from(wood.wall) / 1e3,
                                    stand.x / 1e3,
                                    gone * 100 / total_area2(&stand.shapes),
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(all > 300, "{all}");
        assert!(lost.is_empty(), "{} of {all}: {lost:#?}", lost.len());
    }

    #[test]
    fn the_sun_sets_behind_the_hills_and_the_birds_fly_over_them() {
        for outline in windows() {
            for (layers, seed) in [(3, 1), (5, 2), (7, 3), (9, 4)] {
                let (w, h) = outline.size();
                let of = format!("{layers} layers, {seed}, {w} × {h}");
                let trees = kind_of(seed);
                let plan = plan(layers, &outline, 18_000, 2_500, seed % 2 == 1, trees, seed);
                let focal = plan.layers[1].map_or(500, |s| s.focal);
                let open = open_past(&outline, &plan).pop().unwrap_or_default();
                // As large as a landscape's are.
                let height = h - 36_000;
                let r = height * 9 / 100;
                let down = plan.sunset(focal, r, 2_500);
                let sun = sun(&outline, 18_000, focal, down, r, 2_500, 20)
                    .unwrap_or_else(|| unreachable!("room for a sun"));
                let mut disc = ll_core::flatten::flatten(&sun.disc(), 20);
                disc.reverse();
                let disc = vec![vec![disc]];
                let seen = boolean(&disc, &open, Bool::Intersect).unwrap_or_default();
                let share = total_area2(&seen) * 100 / total_area2(&disc);
                assert!((55..=95).contains(&share), "{of}: {share} % of the sun");
                let flock = Flock {
                    count: 5,
                    size: height * 12 / 100,
                    down: 0,
                    across: 0,
                    curved: true,
                    seed,
                };
                // Room for the thickest walls, and all of them there with any.
                let flock = plan
                    .clear(Some(sun), &flock, 2_800, 4_700)
                    .unwrap_or_else(|| unreachable!("{of}: no room for birds"));
                for (gap, wall) in [(2_500, 2_500), (2_500, 3_500), (2_800, 4_700)] {
                    for tol in [10, 50] {
                        let gulls = birds(&outline, 18_000, Some(sun), &flock, gap, wall, tol)
                            .unwrap_or_default();
                        assert_eq!(gulls.len(), flock.count as usize, "{of}: {flock:?}");
                        let hidden = boolean(&gulls, &open, Bool::Difference).unwrap_or_default();
                        assert!(hidden.is_empty(), "{of}: a hill hides part of a bird");
                    }
                }
            }
        }
    }

    /// A drawn shape of `n` points, `far` µm from its middle at each angle.
    pub(super) fn drawn(n: u32, far: impl Fn(f64) -> f64) -> Outline {
        let at = |k: u32| {
            let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
            (
                crate::lace::round(far(a) * libm::cos(a)),
                crate::lace::round(far(a) * libm::sin(a)),
            )
        };
        Outline::Silhouette {
            w: um(200_000),
            h: um(200_000),
            frame: um(18_000),
            points: Arc::new((0..n).map(at).collect()),
            regions: Arc::new(Vec::new()),
        }
    }

    #[test]
    fn a_window_answers_quickly_what_its_edges_say() {
        // Five deep notches, for boxes to lie across.
        let star = drawn(400, |a| 100_000.0 * (0.7 + 0.3 * libm::cos(5.0 * a)));
        let win = window(&star, 5_000, 10).unwrap();
        let (_, h) = win.size();
        for (k, wide) in (0..Window::STEPS).zip(win.widths()) {
            let y = f64::from(win.y0) + (f64::from(k) + 0.5) * (h / f64::from(Window::STEPS));
            let across: f64 = win.chords(y).iter().map(|(l, r)| r - l).sum();
            assert_eq!(wide.to_bits(), across.to_bits(), "step {k}");
        }
        let mut rng = Rng::new(7);
        let mut held = 0;
        for _ in 0..2_000 {
            let l = rng.range_f64(-80_000.0, 70_000.0);
            let t = rng.range_f64(-80_000.0, 70_000.0);
            let (r, b) = (
                l + rng.range_f64(500.0, 15_000.0),
                t + rng.range_f64(500.0, 15_000.0),
            );
            let pt = |x, y| Point::new(crate::lace::round(x), crate::lace::round(y));
            let area = vec![vec![pt(l, t), pt(r, t), pt(r, b), pt(l, b)]];
            let beyond = boolean(&[area], &win.shapes, Bool::Difference).unwrap();
            assert_eq!(
                win.holds((l, t, r, b)),
                beyond.is_empty(),
                "{l} {t} {r} {b}"
            );
            held += u32::from(beyond.is_empty());
        }
        assert!((60..1_000).contains(&held), "{held} of 2,000 inside");
    }

    #[test]
    fn a_finely_drawn_shape_has_the_hills_of_a_coarse_one() {
        let egg = |a: f64| 90_000.0 * (1.0 + 0.1 * libm::sin(a) + 0.04 * libm::cos(3.0 * a));
        let of = |n: u32| plan(7, &drawn(n, egg), 18_000, 2_500, false, kind_of(1), 4);
        let (coarse, fine) = (of(180), of(9_000));
        let at = |p: &Plan| -> Vec<i32> { p.layers.iter().flatten().map(|s| s.horizon).collect() };
        for (a, b) in at(&coarse).iter().zip(at(&fine)) {
            // A pine can stand a little further on.
            assert!((a - b).abs() <= 12, "{:?} and {:?}", at(&coarse), at(&fine));
        }
    }

    /// The sun and the birds go by the plan, and it's cut from any wood.
    #[test]
    fn nothing_is_cut_higher_than_its_plan_has_it() {
        let heart = drawn(90, |a| {
            let up = (-libm::sin(a)).max(0.0);
            100_000.0 * (1.0 - 0.45 * libm::pow(up, 12.0))
        });
        let grain = |min_width, milli| Grain {
            min_width,
            milli,
            along_x: true,
        };
        let woods = [
            (2_500, 2_500, Grain::PLY),
            (2_500, 3_500, grain(2_200, 1_500)),
            (2_800, 4_700, grain(2_500, 1_800)),
        ];
        for outline in windows().into_iter().chain([heart]) {
            for (layers, seed) in [(2, 1), (4, 2), (7, 3)] {
                let trees = kind_of(seed);
                let plan = plan(layers, &outline, 18_000, 2_500, seed == 2, trees, seed);
                let (win, hills) = plan.seen.as_ref().unwrap();
                // All that's a bird's wall over them.
                let point =
                    |x: f64, y: f64| Point::new(crate::lace::round(x), crate::lace::round(y));
                let over = |p: &(f64, f64)| point(p.0, p.1 - 4_000.0);
                let mut air: Vec<Point> = hills.iter().map(over).collect();
                let top = win.y0 - 1_000;
                air.extend([Point::new(win.x1, top), Point::new(win.x0, top)]);
                let air = boolean(&[vec![air]], &win.shapes, Bool::Intersect).unwrap();
                for (gap, wall, grain) in &woods {
                    for spec in plan.layers.iter().flatten() {
                        let spec = Spec {
                            wall: *wall,
                            ..*spec
                        };
                        let sky = sky(&outline, &spec, *gap, grain, 50).unwrap();
                        let land = boolean(&air, &sky, Bool::Difference).unwrap();
                        // But for corners too narrow to cut.
                        let land = offset(&land, -gap / 2 - 100, 50).unwrap();
                        assert!(
                            land.is_empty(),
                            "{:?}, {layers} layers, {seed}, a wall of {wall}: {:?}",
                            outline.size(),
                            land[0][0][0]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_drawn_shapes_hills_stand_at_shares_of_its_area() {
        let share = |outline: &Outline, i: usize| {
            let whole = window(outline, 18_000, 20).unwrap_or_else(|| unreachable!("room"));
            let spec = plan(6, outline, 18_000, 2_500, false, kind_of(i as u64), 7).layers[i]
                .unwrap_or_else(|| unreachable!("a ridge"));
            let cut =
                sky(outline, &spec, 2_500, &Grain::PLY, 20).unwrap_or_else(|e| unreachable!("{e}"));
            // Inside the window it was drawn for.
            let out = boolean(&cut, &whole.shapes, Bool::Difference).unwrap_or_default();
            assert!(total_area2(&out) < 2 * 1_000_000, "{out:?}");
            total_area2(&cut) * 100 / total_area2(&whole.shapes)
        };
        for i in 1..6 {
            let (up, down) = (share(&triangle(true), i), share(&triangle(false), i));
            // About 2/5 of it sky over the farthest hills, 4/5 over the
            // nearest, whichever way it points.
            let want = 38 + 42 * (i64::try_from(i).unwrap_or(0) - 1) / 4;
            assert!((want - 20..=want + 14).contains(&up), "{i}: {up}% ({want})");
            assert!(
                (want - 20..=want + 14).contains(&down),
                "{i}: {down}% ({want})"
            );
        }
    }

    /// What was cut before places went across the whole window and gulls had
    /// curved wings: a project saved then has none of those settings.
    #[test]
    fn a_saved_landscape_keeps_its_cut() {
        use crate::family::{Ctx, holes};
        use ll_model::ids::BandId;
        use ll_model::project::{Band, ParamKey, ParamValue};
        let heart = drawn(200, |a| {
            let up = (-libm::sin(a)).max(0.0);
            100_000.0 * (1.0 - 0.45 * libm::pow(up, 12.0))
        });
        let round = Outline::Circle {
            diameter: um(260_000),
        };
        let len = |v: i32| ParamValue::Len(um(v));
        let int = ParamValue::Int;
        let sky = vec![
            ("backdrop", int(1)),
            ("rim", len(18_000)),
            ("wall", len(2_500)),
            ("sun", len(14_000)),
            ("sun_x", int(333)),
            ("sun_y", int(330)),
            ("birds", int(5)),
            ("bird", len(20_000)),
            ("bird_y", int(240)),
        ];
        let ridge = |horizon: i64| {
            vec![
                ("rim", len(18_000)),
                ("horizon", int(horizon)),
                ("amp", len(22_000)),
                ("hills", int(2_100)),
                ("octaves", int(3)),
                ("lean", int(-600)),
                ("focal", int(667)),
                ("dip", len(14_000)),
                ("faceted", int(0)),
                ("ridged", int(1)),
                ("trees", int(3)),
                ("tree", len(34_000)),
                ("cabin", len(22_000)),
                ("wall", len(2_500)),
            ]
        };
        let ctx = Ctx {
            min_gap: 2_500,
            tol: 10,
            cover: None,
            grain: Grain::PLY,
        };
        // The holes, the points of those that aren't round, and twice the
        // area of all of them.
        let mut cut = Vec::new();
        for outline in [&round, &heart] {
            for params in [sky.clone(), ridge(300), ridge(620)] {
                let band = Band {
                    id: BandId::new(1),
                    family: "landscape".to_owned(),
                    params: params
                        .into_iter()
                        .map(|(k, v)| (ParamKey(k.to_owned()), v))
                        .collect(),
                    seed: 11,
                };
                let cut_here = holes(&band, outline, &ctx).unwrap();
                let discs = cut_here
                    .contours
                    .iter()
                    .map(|c| ll_core::flatten::area2(&ll_core::flatten::flatten(c, 10)).abs());
                cut.push((
                    cut_here.contours.len() + cut_here.shapes.len(),
                    cut_here
                        .shapes
                        .iter()
                        .flatten()
                        .map(Vec::len)
                        .sum::<usize>(),
                    discs.sum::<i64>() + total_area2(&cut_here.shapes),
                ));
            }
        }
        assert_eq!(
            cut,
            [
                (3, 260, 1_546_101_453),
                (2, 405, 19_940_575_375),
                (2, 457, 50_514_650_649),
                (2, 126, 1_372_132_327),
                (2, 457, 10_340_685_537),
                (2, 374, 23_673_790_049),
            ]
        );
    }

    #[test]
    fn a_sun_that_doesnt_fit_moves_to_where_it_does() {
        let s = triangle(true);
        // A third across and down is about the triangle's edge.
        let sun = sun(&s, 18_000, 0, 330, 12_000, 2_500, 20).unwrap_or_else(|| unreachable!());
        let win = window(&s, 18_000, 20).unwrap_or_else(|| unreachable!("room"));
        let disc = vec![vec![ll_core::flatten::flatten(&sun.disc(), 20)]];
        let near = offset(&disc, 2_400, 20).unwrap_or_default();
        assert!(
            boolean(&near, &win.shapes, Bool::Difference).is_ok_and(|out| out.is_empty()),
            "{sun:?}"
        );
        // One wider than the window has nowhere to go.
        assert_eq!(super::sun(&s, 18_000, 500, 500, 60_000, 2_500, 20), None);
        // In a round piece it stays where it's asked to be.
        let round = Outline::Circle {
            diameter: um(200_000),
        };
        let at = super::sun(&round, 18_000, 333, 330, 14_760, 2_500, 20)
            .unwrap_or_else(|| unreachable!())
            .at;
        assert!(at.dist2(Point::new(-27_388, -27_880)) < 40 * 40, "{at:?}");
    }
}
