//! What the parts of a sheet hang by (PLAN §6.3's neck rule), and where
//! further bars would hold them.
//!
//! A part that's joined to the rest in one narrow place turns about that
//! place when it's touched, and the farther out it's touched the longer the
//! lever. A bar 2.5 mm wide in 3 mm ply takes a light touch 35 mm away
//! without harm; 150 mm away the same touch breaks it.
//!
//! - **The lines:** the wood on a grid of a fifth of a wall, thinned to its
//!   middle lines: cells are taken off from the edges inward for as long as
//!   what's left holds together as before, down to lines one cell wide that
//!   run along every wall, through every bar and out to the middle of every
//!   round. Each cell of a line knows how far the wood's edge is, so how
//!   wide the wood is there.
//! - **What hangs:** seen from the rim (whatever has the biggest box and
//!   isn't parted by one cut), a place on a line whose cut parts the wood
//!   lets go of everything beyond it: such a part hangs by that place
//!   alone. Places on a loop don't count, so a lattice hangs by none.
//! - **Reach:** how far the part's farthest point is from what holds it:
//!   from the place it hangs by, where that's all there is; from the line
//!   between two, from the triangle between three. A touch inside that
//!   triangle turns nothing. A part may reach [`FREE`] from a place a wall
//!   wide, and twice as far from one twice as wide.
//! - **Further bars** ([`Hold::further`]): a part that reaches farther than
//!   that beyond what holds it gets up to [`MORE`] bars more, wherever
//!   they do the most good: the set of them is taken for which their
//!   length (a quarter of it, behind the cover) and what the part then still
//!   reaches too far come to the least. So a bar is added only where it's
//!   worth its length, and none is long that a short one could spare. Of
//!   sets as good as each other the evenest wins, so a ring hangs by its top
//!   and by two places a third of the way round from it. Each bar runs
//!   straight across a hole from where the part is nearest the rest.
//! - **Wider bars:** what still reaches too far from the one place it hangs
//!   by, because no bar was worth it, asks for a wider place: twice as wide
//!   for twice the reach, up to [`WIDEST`]. A bar is made as wide as that; a
//!   wall the pattern left stays as it is.
//!
//! Lengths are µm.

use crate::bridge::{HIDDEN_COST, Seg, Span, closest, dist, nearest_on};
use crate::ops::Shape;
use crate::raster::{Raster, nearest};

type P = (f64, f64);

/// How far a part may reach beyond a place a wall wide that holds it before
/// that's too far.
pub const FREE: f64 = 35_000.0;

/// The most bars one part gets besides what it hangs by.
pub const MORE: usize = 3;

/// What a bar costs besides its length.
const EACH: f64 = 5_000.0;

/// The longest bar there may be.
const LONGEST: f64 = 60_000.0;

/// What a µm less of reach on the whole is worth, where a part doesn't
/// reach too far.
const EVEN: f64 = 0.1;

/// What a bar gets on top of what it needs for what it carries, in walls:
/// the map may take it for a cell narrower than it is.
const SLACK: f64 = 0.2;

/// The widest a bar gets for what it carries, in walls.
pub const WIDEST: f64 = 2.4;

/// How wide a place should be that holds, alone, a part reaching `reach` µm
/// from it, where walls are `wall` wide: the neck rule. It's a wall up to
/// about [`FREE`], and [`WIDEST`] walls at most.
pub fn neck(reach: f64, wall: f64) -> f64 {
    wall * (reach / FREE + SLACK).clamp(1.0, WIDEST)
}

/// Directions a part's extent is kept in.
const DIRECTIONS: usize = 64;

/// How far something goes in each direction, µm from the middle of the
/// sheet: right, then round by way of down.
type Far = [f32; DIRECTIONS];

/// A cell that's no wood; a place not come to from the rim.
const NONE: u32 = u32::MAX;

/// A part of a sheet that hangs from the rest by one narrow place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hang {
    /// Where it hangs.
    pub at: (f64, f64),
    /// How wide the wood is there.
    pub width: f64,
    /// How far it reaches from there.
    pub reach: f64,
    /// Its area, µm².
    pub area: f64,
}

/// A sheet, and what hangs from what in it.
pub struct Hold {
    x0: f64,
    y0: f64,
    /// A cell's side, and how many there are across and down.
    cell: f64,
    w: usize,
    h: usize,
    /// A wall's width.
    wall: f64,
    /// Whether a cell is wood, and whether it's a hole in the sheet.
    wood: Vec<bool>,
    hole: Vec<bool>,
    /// The place on the lines each cell of wood is nearest to.
    node: Vec<u32>,
    /// The outlines, and which of them pass through which cell (sorted).
    edges: Vec<Seg>,
    passing: Vec<(u32, u32)>,
    /// When the walk from the rim came to each place on the lines, and when
    /// it had seen all beyond it.
    enter: Vec<u32>,
    leave: Vec<u32>,
    /// What hangs by one place and reaches farther from it than it should,
    /// each once: a part comes before those that hang from it.
    hangs: Vec<By>,
    /// Each place with all beyond it: how far it goes, and the area.
    far: Vec<Far>,
    area: Vec<f64>,
    /// The directions of [`Far`], and what they're measured from.
    ways: [P; DIRECTIONS],
    middle: P,
}

/// A cell of the middle lines.
#[derive(Clone, Copy, Debug)]
struct Line {
    cell: usize,
    /// How far the nearest air is, and how wide the wood is there, in cells.
    deep: f64,
    wide: f64,
}

/// The one place a part hangs by.
#[derive(Clone, Copy, Debug)]
struct By {
    /// The first place on the lines beyond it.
    node: usize,
    at: P,
    /// How wide the wood is there.
    width: f64,
    /// How far the part may reach from it.
    free: f64,
}

/// What holds the parts of a sheet better.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ties {
    /// The bars to add, and whether each lies wholly behind the cover.
    pub(crate) more: Vec<(Span, bool)>,
    /// Where a part still hangs by one place that's too narrow for it, and
    /// how wide that should be.
    pub(crate) wider: Vec<(P, f64)>,
}

/// A bar that could be added.
#[derive(Clone, Copy, Debug)]
struct Choice {
    cost: f64,
    span: Span,
    hidden: bool,
    /// The places on the lines at its two ends.
    from: u32,
    to: u32,
    /// How far what it holds a part by, its far end, goes.
    held: Far,
}

/// The square of the distance between two points.
fn apart2(p: P, q: P) -> f64 {
    let (dx, dy) = (p.0 - q.0, p.1 - q.1);
    dx * dx + dy * dy
}

/// How far a part that goes as far as `far` reaches beyond the hull of what
/// holds it, which goes as far as `held`: the most it does so in any
/// direction, and what a push from any side finds on the whole (the root of
/// the mean square).
fn reach(far: &Far, held: &Far) -> (f64, f64) {
    let (mut most, mut sum) = (0.0f32, 0.0f32);
    for (f, h) in far.iter().zip(held) {
        let past = (f - h).max(0.0);
        most = most.max(past);
        sum += past * past;
    }
    #[expect(clippy::cast_precision_loss, reason = "a few dozen")]
    let mean = f64::from(sum) / DIRECTIONS as f64;
    (f64::from(most), mean.sqrt())
}

/// What a part reaching that far costs, where it may reach `free`.
fn worth(reach: (f64, f64), free: f64) -> f64 {
    (reach.0 - free).max(0.0) + EVEN * reach.1
}

/// The farther of the two in each direction.
fn farther(a: &Far, b: &Far) -> Far {
    core::array::from_fn(|k| a[k].max(b[k]))
}

/// The piece of `s` within `by` of `p`.
fn clip(s: Seg, p: P, by: f64) -> Option<Seg> {
    let (a, b) = s;
    let d = (b.0 - a.0, b.1 - a.1);
    let l2 = d.0 * d.0 + d.1 * d.1;
    let mid = nearest_on(s, p);
    let left = by * by - apart2(mid, p);
    if left < 0.0 {
        return None;
    }
    if l2 <= 0.0 {
        return Some(s);
    }
    // Along the line from its point nearest `p` (off the piece's end, that
    // only makes what's kept shorter).
    let half = (left / l2).sqrt();
    let t = ((mid.0 - a.0) * d.0 + (mid.1 - a.1) * d.1) / l2;
    let at = |t: f64| (a.0 + t * d.0, a.1 + t * d.1);
    Some((at((t - half).max(0.0)), at((t + half).min(1.0))))
}

/// The eight cells round one, in order.
const ROUND: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Whether a cell may be taken off, by which of the eight round it are on
/// (bit k for [`ROUND`]'s k): the rest still holds together there, and no
/// hole opens (its Yokoi number is 1).
fn spare(round: u8) -> bool {
    let off = |k: u32| (round >> (k % 8)) & 1 == 0;
    let joined = [0u32, 2, 4, 6]
        .into_iter()
        .filter(|&k| off(k) && !(off(k + 1) && off(k + 2)))
        .count();
    joined == 1
}

impl Hold {
    /// `sheet` less `holes`, with `bars` across them; its walls are `wall`
    /// wide. `None` where the walls are too fine for the map.
    pub fn new(sheet: &[Shape], holes: &[Shape], bars: &[Shape], wall: i32) -> Option<Self> {
        let b = sheet.iter().flatten().flatten().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |b, p| {
                let (x, y) = (f64::from(p.x), f64::from(p.y));
                (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
            },
        );
        let side = (b.2 - b.0).max(b.3 - b.1);
        let wall = f64::from(wall);
        let cell = (wall / 5.0).max(side / 1_200.0);
        if side <= 0.0 || cell > wall / 4.0 {
            return None;
        }
        // Air all round.
        let b = (
            b.0 - 2.0 * cell,
            b.1 - 2.0 * cell,
            b.2 + 2.0 * cell,
            b.3 + 2.0 * cell,
        );
        let whole = Raster::new(sheet.iter().flatten(), b, cell);
        let cut = Raster::new(holes.iter().flatten(), b, cell);
        let mut tied = Raster::empty(b, cell);
        for bar in bars {
            tied.fill(bar);
        }
        let (w, h) = (whole.w, whole.h);
        let wood: Vec<bool> = (0..w * h)
            .map(|k| whole.on[k] && (!cut.on[k] || tied.on[k]))
            .collect();
        let hole = (0..w * h).map(|k| whole.on[k] && !wood[k]).collect();
        let mut held = Self {
            x0: b.0,
            y0: b.1,
            cell,
            w,
            h,
            wall,
            wood,
            hole,
            node: vec![NONE; w * h],
            edges: Vec::new(),
            passing: Vec::new(),
            enter: Vec::new(),
            leave: Vec::new(),
            hangs: Vec::new(),
            far: Vec::new(),
            area: Vec::new(),
            ways: ways(),
            middle: ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0),
        };
        let lines = held.thin();
        held.walk(&lines);
        if held.strains() {
            held.index(sheet.iter().chain(holes).chain(bars));
        }
        Some(held)
    }

    /// The steps from a cell to the eight round it, as [`ROUND`] has them.
    /// There's air all round the sheet, so a cell of wood has all eight.
    fn steps(&self) -> [isize; 8] {
        let w = self.w.cast_signed();
        ROUND.map(|(dx, dy)| dx as isize + dy as isize * w)
    }

    /// The wood's middle lines.
    fn thin(&self) -> Vec<Line> {
        let (w, h) = (self.w, self.h);
        let edge = nearest(w, h, |x, y| !self.wood[y * w + x]);
        // From the edges inward, those as far from them in order.
        let mut order: Vec<u32> = Vec::new();
        let mut upto: Vec<u32> = Vec::new();
        let deep = |k: usize| edge[k].d2 as usize;
        for k in (0..w * h).filter(|k| self.wood[*k]) {
            if upto.len() <= deep(k) + 1 {
                upto.resize(deep(k) + 2, 0);
            }
            upto[deep(k) + 1] += 1;
        }
        for d in 1..upto.len() {
            upto[d] += upto[d - 1];
        }
        order.resize(upto.last().map_or(0, |n| *n as usize), 0);
        for k in (0..w * h).filter(|k| self.wood[*k]) {
            let at = &mut upto[deep(k)];
            order[*at as usize] = u32::try_from(k).unwrap_or(NONE);
            *at += 1;
        }
        // A line may end only where the wood is about a wall wide or more:
        // where the nearest edges lie to either side, not all at one end.
        let steps = self.steps();
        let apart2 = |k: usize| {
            let e = edge[k];
            let to = steps.map(|s| {
                let f = edge[k.wrapping_add_signed(s)];
                let (x, y) = (e.x.abs_diff(f.x), e.y.abs_diff(f.y));
                x * x + y * y
            });
            f64::from(to.into_iter().max().unwrap_or(0))
        };
        let wide = 0.8 * self.wall / self.cell;
        let end = |k: usize| apart2(k) > wide * wide;
        let taken: [bool; 256] = core::array::from_fn(|r| spare(r.to_le_bytes()[0]));
        let mut on = self.wood.clone();
        loop {
            let before = order.len();
            order.retain(|&k| {
                let k = k as usize;
                let round = (0..8).fold(0usize, |bits, b| {
                    bits | usize::from(on[k.wrapping_add_signed(steps[b])]) << b
                });
                let off = taken[round] && !(round.is_power_of_two() && end(k));
                on[k] = !off;
                !off
            });
            if order.len() == before {
                break;
            }
        }
        order.sort_unstable();
        order
            .into_iter()
            .map(|k| {
                let cell = k as usize;
                let deep = f64::from(edge[cell].d2).sqrt();
                // Between two cells of air there's a cell less of wood than
                // from the one to the other. Where the line has left the
                // middle, only the nearer is known.
                let wide = (2.0 * deep).max(apart2(cell).sqrt()) - 1.0;
                Line { cell, deep, wide }
            })
            .collect()
    }

    /// The middle of a cell, µm.
    fn place(&self, k: usize) -> P {
        #[expect(clippy::cast_precision_loss, reason = "a grid a thousand across")]
        let (x, y) = ((k % self.w) as f64, (k / self.w) as f64);
        (
            self.x0 + (x + 0.5) * self.cell,
            self.y0 + (y + 0.5) * self.cell,
        )
    }

    /// Whether one of the four cells beside `k` is `on`.
    fn beside(&self, k: usize, on: impl Fn(usize) -> bool) -> bool {
        let (x, y) = (k % self.w, k / self.w);
        (x > 0 && on(k - 1))
            || (x + 1 < self.w && on(k + 1))
            || (y > 0 && on(k - self.w))
            || (y + 1 < self.h && on(k + self.w))
    }

    /// Notes each place's own extent: as far as the round goes that fits in
    /// the wood there.
    fn measure(&mut self, lines: &[Line]) {
        for (n, l) in lines.iter().enumerate() {
            self.node[l.cell] = u32::try_from(n).unwrap_or(NONE);
        }
        self.far = lines
            .iter()
            .map(|l| self.round_at(self.place(l.cell), (l.deep - 0.5) * self.cell))
            .collect();
    }

    /// Gives every cell of wood to the place on the `lines` it's nearest to
    /// by way of the wood, and each place the area of its own.
    fn share(&mut self, lines: &[Line]) {
        let steps = self.steps();
        let mut ring: Vec<usize> = lines.iter().map(|l| l.cell).collect();
        while !ring.is_empty() {
            let mut outer = Vec::with_capacity(ring.len());
            for k in ring {
                for s in steps {
                    let n = k.wrapping_add_signed(s);
                    if self.wood[n] && self.node[n] == NONE {
                        self.node[n] = self.node[k];
                        outer.push(n);
                    }
                }
            }
            ring = outer;
        }
        self.area = vec![0.0; lines.len()];
        for n in self.node.iter().filter(|n| **n != NONE) {
            self.area[*n as usize] += self.cell * self.cell;
        }
    }

    /// How far a round of radius `r` at `p` goes.
    #[expect(clippy::cast_possible_truncation, reason = "µm, to a tenth")]
    fn round_at(&self, p: P, r: f64) -> Far {
        let (x, y) = (p.0 - self.middle.0, p.1 - self.middle.1);
        self.ways.map(|way| (x * way.0 + y * way.1 + r) as f32)
    }

    /// Walks the `lines` from place `from`: the places in the order they're
    /// come to, each with where from; and the least time each can get back
    /// to but by the way it was come to.
    fn follow(
        &mut self,
        lines: &[Line],
        from: usize,
        clock: &mut u32,
        low: &mut [u32],
    ) -> Vec<(usize, usize)> {
        let steps = self.steps();
        let mut order = vec![(from, usize::MAX)];
        // The place, where from, and which of the eight round it is next.
        let mut path = vec![(from, usize::MAX, 0usize)];
        self.enter[from] = *clock;
        low[from] = *clock;
        *clock += 1;
        while let Some((v, by, next)) = path.pop() {
            if let Some(&s) = steps.get(next) {
                path.push((v, by, next + 1));
                let n = self.node[lines[v].cell.wrapping_add_signed(s)];
                if n == NONE || n as usize == by {
                    continue;
                }
                let n = n as usize;
                if self.enter[n] == NONE {
                    self.enter[n] = *clock;
                    low[n] = *clock;
                    *clock += 1;
                    order.push((n, v));
                    path.push((n, v, 0));
                } else {
                    low[v] = low[v].min(self.enter[n]);
                }
                continue;
            }
            self.leave[v] = *clock - 1;
            if by != usize::MAX {
                low[by] = low[by].min(low[v]);
            }
        }
        order
    }

    /// Finds the rim, walks the lines from it, and notes what hangs from
    /// what.
    fn walk(&mut self, lines: &[Line]) {
        self.measure(lines);
        let count = lines.len();
        // From anywhere: what holds together without any one place.
        self.enter = vec![NONE; count];
        self.leave = vec![NONE; count];
        let mut low = vec![NONE; count];
        let mut clock = 0;
        let mut whole = vec![0usize; count];
        // Its box: right, down, left, up.
        let side = |f: &Far| [0, 1, 2, 3].map(|k| f[k * DIRECTIONS / 4]);
        let mut size: Vec<[f32; 4]> = self.far.iter().map(side).collect();
        for start in 0..count {
            if self.enter[start] != NONE {
                continue;
            }
            for (v, by) in self.follow(lines, start, &mut clock, &mut low) {
                let own = by == usize::MAX || low[v] > self.enter[by];
                whole[v] = if own { v } else { whole[by] };
                if !own {
                    let mine = side(&self.far[v]);
                    for (s, m) in size[whole[v]].iter_mut().zip(mine) {
                        *s = s.max(m);
                    }
                }
            }
        }
        let area = |v: &usize| {
            let s = &size[*v];
            (s[0] + s[2]) * (s[1] + s[3])
        };
        let Some(rim) = (0..count)
            .filter(|v| whole[*v] == *v)
            .max_by(|a, b| area(a).total_cmp(&area(b)).then(b.cmp(a)))
        else {
            return;
        };
        // From the rim.
        self.enter.fill(NONE);
        self.leave.fill(NONE);
        low.fill(NONE);
        clock = 0;
        let order = self.follow(lines, rim, &mut clock, &mut low);
        let mut beyond = vec![0u32; count];
        for &(v, by) in order.iter().skip(1).rev() {
            self.far[by] = farther(&self.far[by], &self.far[v]);
            beyond[by] += 1;
        }
        // Of each stretch between two forks the place that's the weakest
        // for what hangs by it.
        let mut stretch = vec![usize::MAX; count];
        let mut found: Vec<(f64, By)> = Vec::new();
        for &(v, by) in order.iter().skip(1) {
            if low[v] <= self.enter[by] {
                continue;
            }
            let at = self.place(lines[by].cell);
            let width = lines[by].wide.min(lines[v].wide) * self.cell;
            let here = By {
                node: v,
                at,
                width,
                free: FREE * (width / self.wall).max(1.0),
            };
            let strain = reach(&self.far[v], &self.round_at(at, 0.0)).0 / here.free;
            let s = stretch[by];
            if beyond[by] == 1 && s != usize::MAX {
                stretch[v] = s;
                if strain > found[s].0 {
                    found[s] = (strain, here);
                }
            } else {
                stretch[v] = found.len();
                found.push((strain, here));
            }
        }
        // Only what strains is of use to anyone.
        found.retain(|f| f.0 > 1.0);
        self.hangs = found.into_iter().map(|f| f.1).collect();
        if !self.hangs.is_empty() {
            self.share(lines);
            for &(v, by) in order.iter().skip(1).rev() {
                self.area[by] += self.area[v];
            }
        }
    }

    /// Notes which of the outlines pass through which cell.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cells of a grid a thousand across"
    )]
    fn index<'a>(&mut self, shapes: impl Iterator<Item = &'a Shape>) {
        self.edges = shapes.flat_map(crate::bridge::edges).collect();
        for (e, &(a, b)) in self.edges.iter().enumerate() {
            let n = (2.0 * dist(a, b) / self.cell).ceil().max(1.0);
            let mut last = NONE;
            for i in 0..=n as u32 {
                let t = f64::from(i) / n;
                let p = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
                let Some(k) = self.cell_at(p) else { continue };
                if k as u32 != last {
                    last = k as u32;
                    self.passing.push((last, e as u32));
                }
            }
        }
        self.passing.sort_unstable();
        self.passing.dedup();
    }

    /// The cell at a place.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a grid index, range-checked"
    )]
    fn cell_at(&self, p: P) -> Option<usize> {
        let (x, y) = ((p.0 - self.x0) / self.cell, (p.1 - self.y0) / self.cell);
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        (x < self.w && y < self.h).then_some(y * self.w + x)
    }

    /// The outlines' pieces next to cell `k`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "cells of a grid a thousand across"
    )]
    fn outlines(&self, k: usize) -> Vec<Seg> {
        let (x, y, at) = (k % self.w, k / self.w, self.place(k));
        let mut out: Vec<u32> = Vec::new();
        for yy in y.saturating_sub(2)..=(y + 2).min(self.h - 1) {
            let (a, b) = (
                (yy * self.w + x.saturating_sub(2)) as u32,
                (yy * self.w + (x + 2).min(self.w - 1)) as u32,
            );
            let from = self.passing.partition_point(|e| e.0 < a);
            let row = self.passing[from..].iter().take_while(|e| e.0 <= b);
            out.extend(row.map(|e| e.1));
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter()
            .filter_map(|e| clip(self.edges[e as usize], at, 1.6 * self.cell))
            .collect()
    }

    /// The line from cell `p` to cell `q`, as the outlines beside them have
    /// it: from edge to edge by the shortest way.
    fn settled(&self, p: usize, q: usize) -> Span {
        let (a, b) = (self.place(p), self.place(q));
        let raw = Span {
            a,
            b,
            len: dist(a, b),
        };
        let theirs = self.outlines(q);
        let mut best: Option<Span> = None;
        for s in self.outlines(p) {
            for &t in &theirs {
                let (len, a, b) = closest(s, t);
                if best.is_none_or(|s| len < s.len) {
                    best = Some(Span { a, b, len });
                }
            }
        }
        // Edges beside both ends would make it nothing at all.
        best.filter(|s| s.len >= raw.len - 3.0 * self.cell && s.len > self.cell)
            .unwrap_or(raw)
    }

    /// Whether place `n` is part of what hangs by place `v`.
    fn hangs_by(&self, n: u32, v: usize) -> bool {
        let e = self.enter[n as usize];
        e != NONE && self.enter[v] <= e && e <= self.leave[v]
    }

    /// Whether only hole lies between cells `p` and `q`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a count of steps"
    )]
    fn clear(&self, p: usize, q: usize) -> bool {
        let (a, b) = (self.place(p), self.place(q));
        let len = dist(a, b);
        let n = (2.0 * len / self.cell).ceil().max(1.0);
        (1..n as u32).all(|i| {
            let t = f64::from(i) / n;
            let from_end = t.min(1.0 - t) * len;
            from_end <= 1.5 * self.cell
                || self
                    .cell_at((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)))
                    .is_some_and(|k| self.hole[k])
        })
    }

    /// The bars that could tie what hangs by place `v` to the rest, none
    /// longer than `most`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cells of a grid a thousand across"
    )]
    fn choices(&self, v: usize, most: f64, cover: Option<&Raster>) -> Vec<Choice> {
        // The part's box, and as far round it as a bar may go.
        let side = |k: usize| f64::from(self.far[v][k * DIRECTIONS / 4]) + most;
        let (mx, my) = (self.middle.0 - self.x0, self.middle.1 - self.y0);
        let from = |low: f64| (low / self.cell - 2.0).max(0.0) as usize;
        let upto = |high: f64| (high / self.cell + 2.0).max(0.0) as usize;
        let (x0, y0) = (from(mx - side(2)), from(my - side(3)));
        let (x1, y1) = (
            upto(mx + side(0)).min(self.w),
            upto(my + side(1)).min(self.h),
        );
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let rest = nearest(w, h, |x, y| {
            let n = self.node[(y + y0) * self.w + x + x0];
            n != NONE && self.enter[n as usize] != NONE && !self.hangs_by(n, v)
        });
        let limit = (most / self.cell) * (most / self.cell);
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let k = (y + y0) * self.w + x + x0;
                let n = self.node[k];
                let near = rest[y * w + x];
                if n == NONE
                    || near.d2 == u32::MAX
                    || f64::from(near.d2) > limit
                    || !self.hangs_by(n, v)
                    || !self.beside(k, |k| self.hole[k])
                {
                    continue;
                }
                let to = (near.y as usize + y0) * self.w + near.x as usize + x0;
                if !self.clear(k, to) {
                    continue;
                }
                let span = self.settled(k, to);
                let (cost, hidden) = cost(&span, cover);
                out.push(Choice {
                    cost,
                    span,
                    hidden,
                    from: n,
                    to: self.node[to],
                    held: self.round_at(span.b, 0.0),
                });
            }
        }
        out
    }

    /// Every part that hangs by one narrow place and reaches farther from it
    /// than it should.
    pub fn hanging(&self) -> Vec<Hang> {
        self.hangs
            .iter()
            .map(|h| Hang {
                at: h.at,
                width: h.width,
                reach: self.reach(h),
                area: self.area[h.node],
            })
            .collect()
    }

    /// Whether another bar may be worth it anywhere.
    pub(crate) fn strains(&self) -> bool {
        self.hangs.iter().any(|h| too_far(self.reach(h), h.free))
    }

    /// How far a part reaches from the one place it hangs by.
    fn reach(&self, h: &By) -> f64 {
        reach(&self.far[h.node], &self.round_at(h.at, 0.0)).0
    }

    /// How far what holds the part at `h` goes: the place it hangs by, and
    /// the far ends of those of the `added` bars that tie it to the rest;
    /// and how many those are.
    fn held(&self, h: &By, added: &[Choice]) -> (Far, usize) {
        let (mut held, mut ties) = (self.round_at(h.at, 0.0), 0);
        for c in added {
            let end = match (self.hangs_by(c.from, h.node), self.hangs_by(c.to, h.node)) {
                (true, false) => c.held,
                (false, true) => self.round_at(c.span.a, 0.0),
                _ => continue,
            };
            held = farther(&held, &end);
            ties += 1;
        }
        (held, ties)
    }

    /// The bars to add and the places to widen (see the module notes).
    /// `cover` is the wood of the layer in front, less the room it needs to
    /// hide a bar.
    pub(crate) fn further(&self, cover: Option<&Raster>) -> Ties {
        let mut added: Vec<Choice> = Vec::new();
        // Parts no bar was worth it for: what hangs from one and reaches
        // about as far would fare no better. (It may reach farther, where
        // the part itself is held in other places too.)
        let mut given_up: Vec<(usize, f64)> = Vec::new();
        for h in &self.hangs {
            let far = &self.far[h.node];
            let (held, _) = self.held(h, &added);
            let now = reach(far, &held);
            let inside = |v: usize| {
                let e = self.enter[h.node];
                self.enter[v] <= e && e <= self.leave[v]
            };
            let as_far = |r: f64| now.0 > 0.9 * r && now.0 < 1.05 * r;
            if !too_far(now.0, h.free) || given_up.iter().any(|(v, r)| inside(*v) && as_far(*r)) {
                continue;
            }
            let most = ((now.0 - h.free) / HIDDEN_COST - EACH).min(LONGEST);
            let mut choices = self.choices(h.node, most, cover);
            let few = spread(&mut choices, (now.0 / 12.0).max(5.0 * self.cell));
            let mut search = Search {
                held,
                far,
                free: h.free,
                taken: Vec::new(),
                best: (worth(now, h.free), Vec::new()),
            };
            search.pick(&few, 0, 0.0);
            let taken = search.evened(&choices, now.0 / 8.0);
            if taken.is_empty() {
                given_up.push((h.node, now.0));
            }
            added.extend(taken);
        }
        // With all the bars there are to be: what still hangs by one place.
        let wider = self.hangs.iter().filter_map(|h| {
            let far = self.reach(h);
            let alone = self.held(h, &added).1 == 0;
            (alone && too_far(far, h.free)).then(|| (h.at, neck(far, self.wall)))
        });
        let wider = wider.collect();
        Ties {
            more: added.into_iter().map(|c| (c.span, c.hidden)).collect(),
            wider,
        }
    }
}

/// Whether a part that reaches that far, and may reach `free`, may be worth
/// a bar: the cheapest there is costs a hidden one's [`EACH`].
fn too_far(reach: f64, free: f64) -> bool {
    reach - free > HIDDEN_COST * EACH
}

/// The directions of [`Far`], as unit vectors: right, then round by way of
/// down.
fn ways() -> [P; DIRECTIONS] {
    core::array::from_fn(|k| {
        #[expect(clippy::cast_precision_loss, reason = "a few dozen")]
        let a = core::f64::consts::TAU * k as f64 / DIRECTIONS as f64;
        (libm::cos(a), libm::sin(a))
    })
}

/// What a bar costs: its length and [`EACH`], a quarter of them where it's
/// behind the cover; and whether all of it is.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a count of steps"
)]
fn cost(s: &Span, cover: Option<&Raster>) -> (f64, bool) {
    let all = s.len + EACH;
    let Some(cover) = cover else {
        return (all, false);
    };
    let n = (s.len / cover.cell).ceil().max(1.0) as u32;
    let seen = (0..n)
        .filter(|k| {
            let t = (f64::from(*k) + 0.5) / f64::from(n);
            !cover.at((s.a.0 + t * (s.b.0 - s.a.0), s.a.1 + t * (s.b.1 - s.a.1)))
        })
        .count();
    #[expect(clippy::cast_precision_loss, reason = "a count of steps")]
    let part = seen as f64 / f64::from(n);
    (all * (part + HIDDEN_COST * (1.0 - part)), seen == 0)
}

/// The cheapest of `choices`, no two of them within `by` of each other; the
/// cheapest first, and of those as cheap the highest.
fn spread(choices: &mut [Choice], by: f64) -> Vec<Choice> {
    choices.sort_by(|a, b| {
        a.cost
            .total_cmp(&b.cost)
            .then(a.span.a.0.total_cmp(&b.span.a.0))
            .then(a.span.a.1.total_cmp(&b.span.a.1))
    });
    crate::bridge::highest_first(choices, |c| c.cost, |c| &c.span);
    let mut out: Vec<Choice> = Vec::new();
    for c in choices.iter() {
        let near = |k: &Choice| {
            apart2(k.span.a, c.span.a) < by * by && apart2(k.span.b, c.span.b) < by * by
        };
        if !out.iter().any(near) {
            out.push(*c);
        }
    }
    out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    out
}

/// The search for the bars that hold a part best.
struct Search<'a> {
    /// How far what holds the part goes: as it is, and with the bars tried.
    held: Far,
    /// How far the part goes, and how far beyond what holds it it may.
    far: &'a Far,
    free: f64,
    /// The bars tried, and the best set so far with what it comes to.
    taken: Vec<Choice>,
    best: (f64, Vec<Choice>),
}

impl Search<'_> {
    /// What the part's reach costs, held as far as `held`.
    fn rest(&self, held: &Far) -> f64 {
        worth(reach(self.far, held), self.free)
    }

    /// Tries every set of up to [`MORE`] of `few` (from number `next` on, the
    /// cheapest first) and keeps the one that comes to the least.
    fn pick(&mut self, few: &[Choice], next: usize, spent: f64) {
        let held = self.held;
        for (k, c) in few.iter().enumerate().skip(next) {
            let spent = spent + c.cost;
            // The rest cost as much or more.
            if spent >= self.best.0 {
                break;
            }
            self.held = farther(&held, &c.held);
            self.taken.push(*c);
            let sum = spent + self.rest(&self.held);
            if sum < self.best.0 {
                self.best = (sum, self.taken.clone());
            }
            if self.taken.len() < MORE {
                self.pick(few, k + 1, spent);
            }
            self.taken.pop();
        }
        self.held = held;
    }

    /// The best set, each bar moved to the best place within `by` of where
    /// it is, one after the other until none moves (at most a few times
    /// round).
    fn evened(mut self, choices: &[Choice], by: f64) -> Vec<Choice> {
        let mut taken = std::mem::take(&mut self.best.1);
        let first: Vec<P> = taken.iter().map(|c| c.span.a).collect();
        for _ in 0..8 {
            let mut moved = false;
            for k in 0..taken.len() {
                let others = taken.iter().enumerate().filter(|(i, _)| *i != k);
                let held = others.fold(self.held, |h, (_, c)| farther(&h, &c.held));
                let sum = |c: &Choice| c.cost + self.rest(&farther(&held, &c.held));
                // By a µm at least, so it comes to rest.
                let mut least = sum(&taken[k]) - 1.0;
                for other in choices {
                    if other.cost < least && apart2(other.span.a, first[k]) <= by * by {
                        let s = sum(other);
                        if s < least {
                            least = s;
                            taken[k] = *other;
                            moved = true;
                        }
                    }
                }
            }
            if !moved {
                break;
            }
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::bar;
    use crate::geom::Point;

    fn round(x: f64) -> i32 {
        #[expect(clippy::cast_possible_truncation, reason = "test points")]
        let r = libm::round(x) as i32;
        r
    }

    fn ring(c: (i32, i32), r: i32) -> Vec<Point> {
        (0..360)
            .map(|k| {
                let a = f64::from(k).to_radians();
                let r = f64::from(r);
                Point::new(c.0 + round(r * libm::cos(a)), c.1 + round(r * libm::sin(a)))
            })
            .collect()
    }

    /// A hole between two circles round the same middle.
    fn gap(c: (i32, i32), out: i32, inside: i32) -> Shape {
        let mut i = ring(c, inside);
        i.reverse();
        vec![ring(c, out), i]
    }

    fn line(a: (i32, i32), b: (i32, i32)) -> (Span, Shape) {
        let p = |p: (i32, i32)| (f64::from(p.0), f64::from(p.1));
        let s = Span {
            a: p(a),
            b: p(b),
            len: dist(p(a), p(b)),
        };
        (s, bar(&s, 2_500))
    }

    /// The angle of a place seen from the middle, degrees from the top,
    /// clockwise.
    fn angle(p: P) -> f64 {
        libm::atan2(p.0, -p.1).to_degrees().rem_euclid(360.0)
    }

    #[test]
    fn a_disc_on_one_bar_hangs_and_on_two_it_doesnt() {
        // A disc 80 mm across, 5 mm from the rim all round.
        let sheet = [vec![ring((0, 0), 60_000)]];
        let holes = [gap((0, 0), 45_000, 40_000)];
        let top = line((0, -40_000), (0, -45_000)).1;
        let one = Hold::new(&sheet, &holes, std::slice::from_ref(&top), 2_500).unwrap();
        let hangs = one.hanging();
        assert_eq!(hangs.len(), 1, "{hangs:?}");
        let h = hangs[0];
        assert!(dist(h.at, (0.0, -45_000.0)) < 2_000.0, "{h:?}");
        assert!((h.width - 2_500.0).abs() < 600.0, "{h:?}");
        assert!((h.reach - 85_000.0).abs() < 2_000.0, "{h:?}");
        let disc = core::f64::consts::PI * 40_000.0 * 40_000.0;
        assert!((h.area / disc - 1.0).abs() < 0.02, "{h:?}");
        let left = line((-40_000, 0), (-45_000, 0)).1;
        let two = Hold::new(&sheet, &holes, &[top, left], 2_500).unwrap();
        assert_eq!(two.hanging(), []);
        // Nothing beyond the rim, nothing hangs.
        let none = Hold::new(&sheet, &[], &[], 2_500).unwrap();
        assert_eq!(none.hanging(), []);
    }

    #[test]
    fn a_part_gets_as_many_bars_as_its_size_asks_for() {
        for (r, more) in [(15_000, 0), (35_000, 1), (70_000, 2), (110_000, 3)] {
            let sheet = [vec![ring((0, 0), r + 20_000)]];
            let holes = [gap((0, 0), r + 5_000, r)];
            let top = line((0, -r), (0, -r - 5_000)).1;
            let hold = Hold::new(&sheet, &holes, &[top], 2_500).unwrap();
            let Ties { more: bars, wider } = hold.further(None);
            assert_eq!(bars.len(), more, "{r}: {bars:?}");
            // What gets another needs none wider.
            assert_eq!(wider, [], "{r}");
            // Spread evenly round from the one at the top.
            let mut at: Vec<f64> = bars.iter().map(|b| angle(b.0.a)).collect();
            at.sort_by(f64::total_cmp);
            for (k, a) in (1u32..).zip(&at) {
                let even = 360.0 * f64::from(k) / f64::from(u32::try_from(more).unwrap() + 1);
                assert!((a - even).abs() < 4.0, "{r}: {at:?}");
            }
            // Each straight across.
            for (s, hidden) in &bars {
                assert!(!hidden);
                assert!((s.len - 5_000.0).abs() < 30.0, "{s:?}");
                assert!((angle(s.a) - angle(s.b)).abs() < 1.0, "{s:?}");
            }
        }
    }

    #[test]
    fn a_bar_isnt_added_where_it_isnt_worth_its_length() {
        // A disc 40 mm across at the top of a hole 120 mm wide: it reaches
        // 43 mm from its bar, and the next place to tie it to is far off.
        // So its one bar should be wider.
        let sheet = [vec![ring((0, 0), 75_000)]];
        let mut island = ring((0, -37_000), 20_000);
        island.reverse();
        let holes = [vec![ring((0, 0), 60_000), island]];
        let top = line((0, -57_000), (0, -60_000)).1;
        let hold = Hold::new(&sheet, &holes, std::slice::from_ref(&top), 2_500).unwrap();
        let ties = hold.further(None);
        assert_eq!(ties.more, []);
        assert_eq!(ties.wider.len(), 1, "{ties:?}");
        let (at, wide) = ties.wider[0];
        assert!(dist(at, (0.0, -60_000.0)) < 2_500.0, "{ties:?}");
        assert!(
            (wide - 2_500.0 * (43.0 / 35.0 + 0.2)).abs() < 150.0,
            "{ties:?}"
        );
    }

    #[test]
    fn bars_go_behind_the_cover_where_there_is_one() {
        // The layer in front covers the left half: a bar there costs a
        // quarter, so both the disc's further bars are on that side as far
        // as they still hold it.
        let r = 50_000;
        let sheet = [vec![ring((0, 0), r + 20_000)]];
        let holes = [gap((0, 0), r + 8_000, r)];
        let top = line((0, -r), (0, -r - 8_000)).1;
        let hold = Hold::new(&sheet, &holes, &[top], 2_500).unwrap();
        let half = [vec![
            Point::new(-90_000, -90_000),
            Point::new(-2_000, -90_000),
            Point::new(-2_000, 90_000),
            Point::new(-90_000, 90_000),
        ]];
        let b = (-90_000.0, -90_000.0, 90_000.0, 90_000.0);
        let cover = Raster::new(&half, b, 250.0);
        let bars = hold.further(Some(&cover)).more;
        let hidden = bars.iter().filter(|b| b.1).count();
        assert!(hidden >= 1, "{bars:?}");
        for (s, h) in &bars {
            assert_eq!(*h, s.a.0 < -2_000.0 && s.b.0 < -2_000.0, "{s:?}");
        }
    }

    #[test]
    fn rings_in_rings_are_each_held() {
        // A disc in a ring in the rim, each on one bar at the top: the ring
        // gets its own, and so does the disc.
        let sheet = [vec![ring((0, 0), 110_000)]];
        let holes = [gap((0, 0), 90_000, 85_000), gap((0, 0), 50_000, 45_000)];
        let bars = [
            line((0, -85_000), (0, -90_000)).1,
            line((0, -45_000), (0, -50_000)).1,
        ];
        let hold = Hold::new(&sheet, &holes, &bars, 2_500).unwrap();
        let more = hold.further(None).more;
        let out = |r: f64| {
            let near = |s: &&(Span, bool)| (dist(s.0.b, (0.0, 0.0)) - r).abs() < 500.0;
            more.iter().filter(near).count()
        };
        assert!(out(90_000.0) >= 2, "{more:?}");
        assert_eq!(out(50_000.0), 2, "{more:?}");
        // With them, nothing hangs by one place any more.
        let mut all = bars.to_vec();
        all.extend(more.iter().map(|(s, _)| bar(s, 2_500)));
        let after = Hold::new(&sheet, &holes, &all, 2_500).unwrap();
        assert_eq!(after.hanging(), []);
        assert_eq!(after.further(None), Ties::default());
    }

    #[test]
    fn a_wall_the_pattern_left_counts_as_a_bar_does() {
        // The same disc, held by a wall that's part of the drawing: no bar
        // was needed, and still it hangs by one place.
        let sheet = [vec![ring((0, 0), 80_000)]];
        // A C-shaped hole, open for 2.5 mm at the top.
        let (from, to) = (0.024f64, core::f64::consts::TAU - 0.024);
        let along = |r: f64, a: f64| Point::new(round(r * libm::sin(a)), round(-r * libm::cos(a)));
        let at = |k: i32| from + (to - from) * f64::from(k) / 360.0;
        let mut c: Vec<Point> = (0..=360).map(|k| along(55_000.0, at(k))).collect();
        c.extend((0..=360).rev().map(|k| along(48_000.0, at(k))));
        let hold = Hold::new(&sheet, &[vec![c]], &[], 2_500).unwrap();
        assert!(!hold.hanging().is_empty());
        let more = hold.further(None).more;
        assert_eq!(more.len(), 2, "{more:?}");
        assert!(more.iter().all(|(s, _)| (s.len - 7_000.0).abs() < 50.0));
    }

    #[test]
    fn a_thin_ring_hangs_from_thin_walls_too() {
        // A square frame of walls tied to the rim at its corners, and in it
        // a ring as thin, on one bar at the top: walls all of them, no wider
        // anywhere than where they meet.
        let sheet = [vec![ring((0, 0), 80_000)]];
        let square = |r: i32| {
            vec![
                Point::new(-r, -r),
                Point::new(r, -r),
                Point::new(r, r),
                Point::new(-r, r),
            ]
        };
        let mut frame = square(47_500);
        frame.reverse();
        let mut inside = ring((0, 0), 32_000);
        inside.reverse();
        let holes = [
            vec![ring((0, 0), 70_000), frame],
            vec![square(45_000), inside],
            vec![ring((0, 0), 29_500)],
        ];
        let corner = |x: i32, y: i32| line((47_000 * x, 47_000 * y), (50_000 * x, 50_000 * y)).1;
        let mut bars = vec![
            corner(1, 1),
            corner(1, -1),
            corner(-1, 1),
            corner(-1, -1),
            line((0, -32_000), (0, -45_000)).1,
        ];
        let hold = Hold::new(&sheet, &holes, &bars, 2_500).unwrap();
        let hangs = hold.hanging();
        assert_eq!(hangs.len(), 1, "{hangs:?}");
        assert!(dist(hangs[0].at, (0.0, -45_000.0)) < 2_500.0, "{hangs:?}");
        let more = hold.further(None).more;
        assert_eq!(more.len(), 1, "{more:?}");
        assert!((angle(more[0].0.a) - 180.0).abs() < 4.0, "{more:?}");
        bars.push(bar(&more[0].0, 2_500));
        let after = Hold::new(&sheet, &holes, &bars, 2_500).unwrap();
        assert_eq!(after.hanging(), []);
    }

    #[test]
    fn a_wider_place_holds_what_reaches_farther() {
        // A disc 60 mm across on a neck: a wall wide it's too much for it,
        // two walls wide it isn't.
        let sheet = [vec![ring((0, 0), 60_000)]];
        for (wide, hangs) in [(2_500, 1), (3_000, 1), (7_000, 0), (9_000, 0)] {
            let from = f64::from(wide) / 2.0 / 35_000.0;
            let to = core::f64::consts::TAU - from;
            let along =
                |r: f64, a: f64| Point::new(round(r * libm::sin(a)), round(-r * libm::cos(a)));
            let at = |k: i32| from + (to - from) * f64::from(k) / 360.0;
            let mut c: Vec<Point> = (0..=360).map(|k| along(36_000.0, at(k))).collect();
            c.extend((0..=360).rev().map(|k| along(30_000.0, at(k))));
            let hold = Hold::new(&sheet, &[vec![c]], &[], 2_500).unwrap();
            assert_eq!(hold.hanging().len(), hangs, "{wide}: {:?}", hold.hanging());
            assert_eq!(hold.further(None).more.len(), hangs, "{wide}");
        }
    }

    #[test]
    fn a_cell_is_spare_where_the_rest_holds_together_without_it() {
        // By the eight round it, read as three rows (the middle is the cell).
        let bits = |rows: [&str; 3]| {
            let on = |dx: i32, dy: i32| {
                let row = rows[usize::try_from(dy + 1).unwrap()];
                row.as_bytes()[usize::try_from(dx + 1).unwrap()] == b'#'
            };
            ROUND
                .iter()
                .enumerate()
                .filter(|(_, (dx, dy))| on(*dx, *dy))
                .fold(0u8, |b, (k, _)| b | 1 << k)
        };
        for (rows, may) in [
            // At an edge, a corner, the end of a line.
            (["...", "#o#", "###"], true),
            (["...", ".o#", ".##"], true),
            (["...", ".o.", ".#."], true),
            // In a line, straight or bent; on its own; amid wood.
            ([".#.", ".o.", ".#."], false),
            (["#..", ".o.", ".#."], false),
            (["...", ".o.", "..."], false),
            (["###", "#o#", "###"], false),
            // It would open a hole, a corner away from one; or make one
            // longer.
            (["###", "#o#", "##."], false),
            (["###", "#o#", "#.#"], true),
            // Joined round a corner by the cells beside it.
            (["##.", "#o.", "..."], true),
            (["#.#", "#o#", "..."], false),
        ] {
            assert_eq!(spare(bits(rows)), may, "{rows:?}");
        }
    }

    #[test]
    fn walls_too_fine_for_the_map_are_left_alone() {
        let sheet = [vec![ring((0, 0), 145_000)]];
        assert!(Hold::new(&sheet, &[], &[], 500).is_none());
        assert!(Hold::new(&sheet, &[], &[], 1_000).is_some());
        assert!(Hold::new(&[], &[], &[], 2_500).is_none());
    }

    #[test]
    fn the_reach_is_from_whats_between_the_roots() {
        let ways = ways();
        #[expect(clippy::cast_possible_truncation, reason = "a test's numbers")]
        let at = |p: P| -> Far { ways.map(|w| (p.0 * w.0 + p.1 * w.1) as f32) };
        let far = |roots: &[P], p: P| {
            let none = [f32::MIN; DIRECTIONS];
            let held = roots.iter().fold(none, |h, r| farther(&h, &at(*r)));
            reach(&at(p), &held).0
        };
        // To a direction in 64: a little under what it is.
        let near = |a: f64, b: f64| a <= b + 1e-3 && a >= 0.998 * b - 1e-3;
        let three = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
        assert!(near(far(&three, (20.0, 20.0)), 0.0));
        assert!(near(far(&three, (-30.0, -40.0)), 50.0));
        assert!(near(far(&three, (50.0, -20.0)), 20.0));
        assert!(near(far(&three, (100.0, 100.0)), 5_000.0f64.sqrt()));
        assert!(near(far(&[(10.0, 10.0)], (40.0, 50.0)), 50.0));
        // In line: from the line.
        let line = [(0.0, 0.0), (50.0, 0.0), (100.0, 0.0)];
        assert!(near(far(&line, (70.0, 30.0)), 30.0));
    }
}
