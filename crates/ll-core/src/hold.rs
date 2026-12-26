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
//!   straight across a hole from where the part is nearest the rest. What
//!   lies beyond where a bar meets the part still hangs as it did, so a bar
//!   next to a part's foot is worth nothing to the rest of it.
//! - **Other ways** ([`Hold::ways`]): what's tied by something else than a
//!   straight bar, a map's street, is weighed just the same.
//! - **Wider places:** what still reaches too far from the one place it
//!   hangs by, because no bar was worth it, asks for a wider place: twice as
//!   wide for twice the reach, up to [`WIDEST`]. A bar is made as wide as
//!   that; a wall the pattern left gets as wide as what's beyond it needs at
//!   every place, from one fork to the next, so it tapers.
//! - **The check** ([`weak`]): the same rule for a sheet anyone drew, with a
//!   quarter to spare. There each place's width is taken from the outlines
//!   themselves, the shortest way across the wood, and on solid wood it
//!   counts for more along the grain than across it. Of an arm that's too
//!   weak all along, only the weakest place is told.
//!
//! Lengths are µm.

use crate::bridge::{HIDDEN_COST, P, Seg, Span, TIE, closest, dist, nearest_on};
use crate::ops::Shape;
use crate::raster::{Raster, nearest};

/// How far a part may reach beyond a place a wall wide that holds it before
/// that's too far.
pub const FREE: f64 = 35_000.0;

/// The most bars one part gets besides what it hangs by.
pub const MORE: usize = 3;

/// What a bar costs besides its length.
const EACH: f64 = 5_000.0;

/// The longest bar there may be, but for a part that reaches more than twice
/// as far as this: one of those may have bars half as long as it reaches. (A
/// face in the middle of a big frame is that far from it all round.)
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
    trunk(reach, wall).min(WIDEST * wall)
}

/// As [`neck`], as wide as it takes: for what may be, like a tree's trunk.
pub fn trunk(reach: f64, wall: f64) -> f64 {
    wall * (reach / FREE + SLACK).max(1.0)
}

/// How much farther than the rule has it a part may reach before the check
/// says so ([`weak`]): the rule is careful, and a note that's no use hides
/// one that is.
pub const SPARE: f64 = 1.25;

/// Directions a part's extent is kept in.
const DIRECTIONS: usize = 64;

/// How many times as finely it's looked at for where exactly a bar goes: the
/// farthest place of a part that's held in two is halfway between them,
/// wherever that is.
const FINER: usize = 4;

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
    /// How far what hangs by each place alone reaches from it: nothing on a
    /// loop.
    beyond: Vec<f64>,
    /// Each place's cell; and if it hangs by the one before it alone: how
    /// far it may reach from that with all beyond it, and which stretch
    /// they're on, from one fork to the next.
    cells: Vec<usize>,
    free: Vec<f64>,
    stretch: Vec<u32>,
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
    /// The stretch it's on, and where that starts.
    stretch: u32,
    start: P,
}

/// What a wood asks of a wall that holds something ([`weak`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holding {
    /// How wide a wall is that may hold what reaches [`FREE`] from it,
    /// across the grain, µm.
    pub wall: f64,
    /// The thinnest a wall may be along the grain, µm. (One that's thinner
    /// still is told as that.)
    pub least: f64,
    /// How much weaker the wood is across the grain, in thousandths (ply:
    /// 1,000).
    pub grain_milli: u32,
    /// Whether the grain runs left to right.
    pub along_x: bool,
}

impl Holding {
    /// How much wider than along the grain a wall must be whose shortest way
    /// across goes `way`: all of the grain's factor when that's along it.
    fn factor(&self, way: P) -> f64 {
        let along = if self.along_x { way.0 } else { way.1 };
        1.0 + (f64::from(self.grain_milli) / 1_000.0 - 1.0).max(0.0) * along * along
    }

    /// How far a part may reach that hangs by `width` µm of wood, the
    /// shortest way across it going `way`.
    fn free(&self, width: f64, way: P) -> f64 {
        // `wall` is for the worst way, whichever that is.
        let (here, most) = (self.factor(way), self.factor((1.0, 1.0)));
        let wall = self.wall * here / most;
        SPARE * FREE * width.max(self.least * here) / wall
    }
}

/// What holds the parts of a sheet better.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ties {
    /// The bars to add, and whether each lies wholly behind the cover.
    pub(crate) more: Vec<(Span, bool)>,
    /// Where a part still hangs by one place that's too narrow for it.
    pub(crate) wider: Vec<Neck>,
}

/// A place that's too narrow for what hangs by it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Neck {
    /// Where it's worst, and how wide the wood should be there.
    pub(crate) at: P,
    pub(crate) width: f64,
    /// The way from the fork before it to the one after as far as no bar
    /// holds it, in one run or more, and how wide the wood should be along
    /// it.
    pub(crate) along: Vec<Vec<(P, f64)>>,
}

/// Where a place is, for a part that hangs ([`Hold::ways`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// On the part.
    Part,
    /// On the wood it hangs from.
    Rest,
    /// On neither: in a hole, or on a piece that's loose.
    Neither,
}

/// A way that could hold a part that hangs, other than by a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Where on the part it starts, µm.
    pub from: (f64, f64),
    /// Where on the rest it ends.
    pub to: (f64, f64),
    /// What it costs, besides being one: as much as a bar in the open that
    /// long.
    pub cost: f64,
}

/// A bar that could be added, or a [`Way`].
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
    /// How much too far what lies beyond it reaches, still hanging by one
    /// place.
    left: f64,
    /// Which of the ways it is.
    way: usize,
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

/// As [`reach`], with all it's held by as points, µm from the middle, and in
/// all the directions of `ways`, [`FINER`] times as many.
fn finely(far: &Far, held: &[P], ways: &[P]) -> (f64, f64) {
    let (mut most, mut sum) = (0.0f64, 0.0f64);
    for (k, way) in ways.iter().enumerate() {
        let (at, part) = (k / FINER, k % FINER);
        #[expect(clippy::cast_precision_loss, reason = "a few")]
        let part = part as f64 / FINER as f64;
        let (a, b) = (f64::from(far[at]), f64::from(far[(at + 1) % DIRECTIONS]));
        let held = held.iter().map(|p| p.0 * way.0 + p.1 * way.1);
        let past = a + part * (b - a) - held.fold(f64::MIN, f64::max);
        if past > 0.0 {
            most = most.max(past);
            sum += past * past;
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
    let mean = sum / ways.len() as f64;
    (most, mean.sqrt())
}

/// What a part reaching that far costs, where it may reach `free` and some
/// of it hangs by one place still and reaches `left` too far from there.
fn worth(reach: (f64, f64), free: f64, left: f64) -> f64 {
    (reach.0 - free).max(left).max(0.0) + EVEN * reach.1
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

/// The parts of a finished sheet that hang by one place too narrow for how
/// far they reach from it, as `wood` has it: the place where each is weakest.
pub fn weak(material: &[Shape], wood: &Holding) -> Vec<Hang> {
    let Some((mut held, lines)) = Hold::map(material, &[], &[], wood.wall) else {
        return Vec::new();
    };
    // By the map a wall may be a cell wider than it is, or narrower: first
    // whether anything could be too weak at all.
    let slack = 1.5 * held.cell;
    let least = |width: f64| {
        let across = |way| wood.free((width - slack).max(0.0), way);
        across((1.0, 0.0)).min(across((0.0, 1.0)))
    };
    held.walk(&lines, |_, _, width, _| (width, least(width)));
    if held.hangs.is_empty() {
        return Vec::new();
    }
    held.index(material.iter());
    held.walk(&lines, |held, cell, width, reach| {
        if reach <= least(width) {
            return (width, least(width));
        }
        held.across(cell, width)
            .map_or((width, f64::MAX), |(width, way)| {
                (width, wood.free(width, way))
            })
    });
    held.weakest()
}

impl Hold {
    /// `sheet` less `holes`, with `bars` across them; its walls are `wall`
    /// wide. `None` where the walls are too fine for the map.
    pub fn new(sheet: &[Shape], holes: &[Shape], bars: &[Shape], wall: i32) -> Option<Self> {
        let wall = f64::from(wall);
        let (mut held, lines) = Self::map(sheet, holes, bars, wall)?;
        // What's narrower than a wall is one: the map may take it for less.
        held.walk(&lines, |_, _, width, _| {
            (width, FREE * (width / wall).max(1.0))
        });
        if held.strains() {
            held.index(sheet.iter().chain(holes).chain(bars));
        }
        Some(held)
    }

    /// The wood on its grid, and its middle lines.
    fn map(
        sheet: &[Shape],
        holes: &[Shape],
        bars: &[Shape],
        wall: f64,
    ) -> Option<(Self, Vec<Line>)> {
        let b = sheet.iter().flatten().flatten().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |b, p| {
                let (x, y) = (f64::from(p.x), f64::from(p.y));
                (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
            },
        );
        let side = (b.2 - b.0).max(b.3 - b.1);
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
        let held = Self {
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
            beyond: Vec::new(),
            cells: Vec::new(),
            free: Vec::new(),
            stretch: Vec::new(),
            ways: ways(),
            middle: ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0),
        };
        let lines = held.thin();
        Some((held, lines))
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
        self.node.fill(NONE);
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
    /// what. `judge` says how wide the wood is at a cell and how far what
    /// hangs there may reach, by the width the map has there and how far it
    /// does.
    fn walk(&mut self, lines: &[Line], judge: impl Fn(&Self, usize, f64, f64) -> (f64, f64)) {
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
        let mut stretch = vec![NONE; count];
        let mut found: Vec<(f64, By)> = Vec::new();
        self.beyond = vec![0.0; count];
        self.free = vec![f64::MAX; count];
        for &(v, by) in order.iter().skip(1) {
            if low[v] <= self.enter[by] {
                continue;
            }
            let cell = lines[by].cell;
            let at = self.place(cell);
            let width = lines[by].wide.min(lines[v].wide) * self.cell;
            let reaches = reach(&self.far[v], &self.round_at(at, 0.0)).0;
            self.beyond[by] = self.beyond[by].max(reaches);
            let (width, free) = judge(self, cell, width, reaches);
            self.free[v] = free;
            let strain = reaches / free;
            let on = beyond[by] == 1 && stretch[by] != NONE;
            let fresh = || u32::try_from(found.len()).unwrap_or(NONE);
            stretch[v] = if on { stretch[by] } else { fresh() };
            let mut here = By {
                node: v,
                at,
                width,
                free,
                stretch: stretch[v],
                start: at,
            };
            if !on {
                found.push((strain, here));
            } else if let Some(worst) = found.get_mut(stretch[v] as usize)
                && strain > worst.0
            {
                here.start = worst.1.start;
                *worst = (strain, here);
            }
        }
        self.stretch = stretch;
        self.cells = lines.iter().map(|l| l.cell).collect();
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

    /// The outlines that pass within `by` cells of cell `k`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "cells of a grid a thousand across"
    )]
    fn round(&self, k: usize, by: usize) -> Vec<u32> {
        let (x, y) = (k % self.w, k / self.w);
        let mut out: Vec<u32> = Vec::new();
        for yy in y.saturating_sub(by)..=(y + by).min(self.h - 1) {
            let (a, b) = (
                (yy * self.w + x.saturating_sub(by)) as u32,
                (yy * self.w + (x + by).min(self.w - 1)) as u32,
            );
            let from = self.passing.partition_point(|e| e.0 < a);
            let row = self.passing[from..].iter().take_while(|e| e.0 <= b);
            out.extend(row.map(|e| e.1));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The outlines' pieces next to cell `k`.
    fn outlines(&self, k: usize) -> Vec<Seg> {
        let at = self.place(k);
        self.round(k, 2)
            .into_iter()
            .filter_map(|e| clip(self.edges[e as usize], at, 1.6 * self.cell))
            .collect()
    }

    /// The shortest way across the wood through the middle of cell `k`, from
    /// outline to outline: how long it is and which way it goes. The map has
    /// it `about` as wide there: `None` when it's more than twice that.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a wall's width in cells"
    )]
    fn across(&self, k: usize, about: f64) -> Option<(f64, P)> {
        let p = self.place(k);
        // Where the line isn't in the middle, one side is that far off.
        let round = self.round(k, (about / self.cell).ceil().max(0.0) as usize + 3);
        let mut best: Option<(f64, P)> = None;
        // Half the round: the other half has the same ways, backwards.
        for &way in &self.ways[..DIRECTIONS / 2] {
            let (mut ahead, mut back) = (f64::MAX, f64::MAX);
            for &e in &round {
                let (a, b) = self.edges[e as usize];
                let (d, to) = ((b.0 - a.0, b.1 - a.1), (a.0 - p.0, a.1 - p.1));
                let turn = way.0 * d.1 - way.1 * d.0;
                if turn == 0.0 {
                    continue;
                }
                let along = (to.0 * way.1 - to.1 * way.0) / turn;
                if (-1e-9..=1.0 + 1e-9).contains(&along) {
                    let t = (to.0 * d.1 - to.1 * d.0) / turn;
                    let side = if t < 0.0 { &mut back } else { &mut ahead };
                    *side = side.min(t.abs());
                }
            }
            let long = ahead + back;
            if long < f64::MAX && best.is_none_or(|b| long < b.0) {
                best = Some((long, way));
            }
        }
        best
    }

    /// The parts that hang by too little, each where it's weakest: of two
    /// places one beyond the other on the way to the same far end, the one
    /// that's worse off.
    fn weakest(&self) -> Vec<Hang> {
        let strain = |h: &By| self.reach(h) / h.free;
        // The way a part reaches farthest, and how far it goes there.
        let end = |h: &By| {
            let from = self.round_at(h.at, 0.0);
            let far = &self.far[h.node];
            (0..DIRECTIONS)
                .map(|k| (k, far[k] - from[k]))
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map_or((0, 0.0), |(k, _)| (k, far[k]))
        };
        let mut told: Vec<By> = Vec::new();
        for h in &self.hangs {
            // The one before it that it hangs from, if it holds the same end.
            let node = u32::try_from(h.node).unwrap_or(NONE);
            let same = told.iter().rposition(|t| {
                let (k, far) = end(t);
                self.hangs_by(node, t.node) && self.far[h.node][k] >= far - 1.0
            });
            match same {
                Some(t) if strain(h) > strain(&told[t]) => told[t] = *h,
                Some(_) => {}
                None => told.push(*h),
            }
        }
        told.iter().map(|h| self.told(h)).collect()
    }

    /// A part that hangs, as others have it.
    fn told(&self, h: &By) -> Hang {
        Hang {
            at: h.at,
            width: h.width,
            reach: self.reach(h),
            area: self.area[h.node],
        }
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
                    left: 0.0,
                    way: 0,
                });
            }
        }
        out
    }

    /// Every part that hangs by one narrow place and reaches farther from it
    /// than it should.
    pub fn hanging(&self) -> Vec<Hang> {
        self.hangs.iter().map(|h| self.told(h)).collect()
    }

    /// How far what hangs by the wood at `p` alone reaches from there: 0
    /// where it's held from more sides than one, and everywhere if nothing
    /// in the sheet reaches too far.
    pub fn beyond(&self, p: P) -> f64 {
        let node = self.cell_at(p).map(|k| self.node[k]);
        let node = node.filter(|n| *n != NONE && !self.hangs.is_empty());
        node.map_or(0.0, |n| self.beyond[n as usize])
    }

    /// Whether another bar may be worth it anywhere.
    pub(crate) fn strains(&self) -> bool {
        self.hangs.iter().any(|h| too_far(self.reach(h), h.free))
    }

    /// How far a part reaches from the one place it hangs by.
    fn reach(&self, h: &By) -> f64 {
        reach(&self.far[h.node], &self.round_at(h.at, 0.0)).0
    }

    /// What holds the part at `h`: the place it hangs by, and the far ends of
    /// those of the `added` bars that tie it to the rest.
    fn held(&self, h: &By, added: &[Choice]) -> Vec<P> {
        let ends = added.iter().filter_map(|c| {
            match (self.hangs_by(c.from, h.node), self.hangs_by(c.to, h.node)) {
                (true, false) => Some(c.span.b),
                (false, true) => Some(c.span.a),
                _ => None,
            }
        });
        core::iter::once(h.at).chain(ends).collect()
    }

    /// The places on the stretch `h` is on, in order: where each is, and the
    /// next on the lines, which hangs by it.
    fn places(&self, h: &By) -> Vec<(P, usize)> {
        let on = |v: &usize| self.stretch[*v] == h.stretch;
        let mut nodes: Vec<usize> = (0..self.stretch.len()).filter(on).collect();
        nodes.sort_unstable_by_key(|v| self.enter[*v]);
        let own = nodes.iter().map(|v| self.place(self.cells[*v]));
        let at = core::iter::once(h.start).chain(own);
        at.zip(nodes.iter().copied()).collect()
    }

    /// How far what hangs by a place on a stretch reaches from it.
    fn reaches(&self, &(at, v): &(P, usize)) -> f64 {
        reach(&self.far[v], &self.round_at(at, 0.0)).0
    }

    /// How wide the wood should be along `run`, some of a stretch's places:
    /// about every wall, for what's beyond.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a wall's width in cells"
    )]
    fn along(&self, run: &[(P, usize)]) -> Vec<(P, f64)> {
        let end = run.last().map(|&(_, v)| (self.place(self.cells[v]), v));
        let places: Vec<(P, usize)> = run.iter().copied().chain(end).collect();
        let last = places.len().saturating_sub(1);
        // The middle line goes from cell to cell: smoothed, but for its ends.
        let smooth = |k: usize| {
            let by = k.min(last - k).min(2);
            let near = &places[k - by..=k + by];
            let sum = near
                .iter()
                .fold((0.0, 0.0), |s, (p, _)| (s.0 + p.0, s.1 + p.1));
            #[expect(clippy::cast_precision_loss, reason = "five at most")]
            let n = near.len() as f64;
            (sum.0 / n, sum.1 / n)
        };
        let step = ((self.wall / self.cell) as usize).max(1);
        let at = (0..places.len()).filter(|k| k % step == 0 || *k == last);
        at.map(|k| (smooth(k), neck(self.reaches(&places[k]), self.wall)))
            .collect()
    }

    /// Where on the stretch `h` is on what's beyond hangs by one place still
    /// with the `added` bars, if that's too narrow for it.
    fn narrow(&self, h: &By, added: &[Choice]) -> Option<Neck> {
        let places = self.places(h);
        let alone = |&(_, v): &(P, usize)| {
            let ties = |c: &Choice| self.hangs_by(c.from, v) != self.hangs_by(c.to, v);
            !added.iter().any(ties)
        };
        let strain = |p: &(P, usize)| self.reaches(p) / self.free[p.1];
        let left = places.iter().filter(|p| alone(p));
        let worst = left.max_by(|a, b| strain(a).total_cmp(&strain(b)))?;
        let far = self.reaches(worst);
        too_far(far, self.free[worst.1]).then(|| Neck {
            at: worst.0,
            width: neck(far, self.wall),
            along: places
                .chunk_by(|a, b| alone(a) == alone(b))
                .filter(|run| run.first().is_some_and(alone))
                .map(|run| self.along(run))
                .collect(),
        })
    }

    /// The bars to add and the places to widen (see the module notes).
    /// `cover` is the wood of the layer in front, less the room it needs to
    /// hide a bar.
    pub(crate) fn further(&self, cover: Option<&Raster>) -> Ties {
        let added = self.best(|h, most| self.choices(h.node, most, cover));
        // With all the bars there are to be: what still hangs by one place.
        let wider = self.hangs.iter().filter_map(|h| self.narrow(h, &added));
        let wider = wider.collect();
        Ties {
            more: added.into_iter().map(|c| (c.span, c.hidden)).collect(),
            wider,
        }
    }

    /// Which ways to lay to what hangs by too little, chosen as further bars
    /// are. `ways` gives those there are for one part: it's told where a
    /// place is, and each way comes with what's to be handed back for it.
    pub fn ways<W>(&self, mut ways: impl FnMut(&dyn Fn(P) -> Side) -> Vec<(Way, W)>) -> Vec<W> {
        let node = |p: P| {
            let node = self.cell_at(p).map(|k| self.node[k]);
            node.filter(|n| *n != NONE && self.enter[*n as usize] != NONE)
        };
        let mut all: Vec<Option<W>> = Vec::new();
        let taken = self.best(|h, _| {
            let side = |p: P| match node(p) {
                Some(n) if self.hangs_by(n, h.node) => Side::Part,
                Some(_) => Side::Rest,
                None => Side::Neither,
            };
            let mut choices = Vec::new();
            for (way, what) in ways(&side) {
                let (Some(from), Some(to)) = (node(way.from), node(way.to)) else {
                    continue;
                };
                choices.push(Choice {
                    cost: way.cost + EACH,
                    span: Span {
                        a: way.from,
                        b: way.to,
                        len: dist(way.from, way.to),
                    },
                    hidden: false,
                    from,
                    to,
                    held: self.round_at(way.to, 0.0),
                    left: 0.0,
                    way: all.len(),
                });
                all.push(Some(what));
            }
            choices
        });
        taken.iter().filter_map(|c| all[c.way].take()).collect()
    }

    /// The best ties for the parts that hang by too little, one part after
    /// the other: of those that `choices` gives for it, given how long one
    /// may be.
    fn best(&self, mut choices: impl FnMut(&By, f64) -> Vec<Choice>) -> Vec<Choice> {
        let mut added: Vec<Choice> = Vec::new();
        // Parts no bar was worth it for: what hangs from one and reaches
        // about as far would fare no better. (It may reach farther, where
        // the part itself is held in other places too.)
        let mut given_up: Vec<(usize, f64)> = Vec::new();
        let ways = ways::<{ DIRECTIONS * FINER }>();
        for h in &self.hangs {
            let far = &self.far[h.node];
            let by = self.held(h, &added);
            let ends = by.iter().map(|&p| self.round_at(p, 0.0));
            let held = ends.fold([f32::MIN; DIRECTIONS], |a, b| farther(&a, &b));
            let now = reach(far, &held);
            // How much too far what's left of the stretch reaches from each
            // place on, if a bar holds what's before that.
            let mut places = self.places(h);
            let first = places.iter().position(|p| p.1 == h.node);
            places.drain(..first.unwrap_or(0));
            let mut left = vec![0.0f64; places.len() + 1];
            for (k, p) in places.iter().enumerate().rev() {
                left[k] = (self.reaches(p) - self.free[p.1]).max(left[k + 1]);
            }
            let beyond = |n: u32| left[places.partition_point(|p| self.hangs_by(n, p.1))];
            let rest_of = |c: &Choice| beyond(c.from).min(beyond(c.to));
            let alone = added.iter().map(rest_of).fold(left[0], f64::min);
            let inside = |v: usize| {
                let e = self.enter[h.node];
                self.enter[v] <= e && e <= self.leave[v]
            };
            let as_far = |r: f64| now.0 > 0.9 * r && now.0 < 1.05 * r;
            let over = (now.0 - h.free).max(alone);
            if !too_far(over, 0.0) || given_up.iter().any(|(v, r)| inside(*v) && as_far(*r)) {
                continue;
            }
            let longest = LONGEST.max(now.0 / 2.0);
            let most = (over / HIDDEN_COST - EACH).min(longest);
            let mut choices = choices(h, most);
            for c in &mut choices {
                c.left = beyond(c.from);
            }
            let few = spread(&mut choices, (now.0 / 12.0).max(5.0 * self.cell));
            let mut search = Search {
                held,
                left: alone,
                far,
                free: h.free,
                taken: Vec::new(),
                best: (worth(now, h.free, alone), Vec::new()),
            };
            search.pick(&few, 0, 0.0);
            let middle = self.middle;
            let off = |p: P| (p.0 - middle.0, p.1 - middle.1);
            let by: Vec<P> = by.into_iter().map(off).collect();
            let rest = |others: &[Choice], c: &Choice| {
                let ends = others.iter().map(|c| off(c.span.b));
                let held: Vec<P> = by.iter().copied().chain(ends).collect();
                let held = [&held[..], &[off(c.span.b)]].concat();
                let left = others.iter().fold(alone.min(c.left), |l, c| l.min(c.left));
                worth(finely(far, &held, &ways), h.free, left)
            };
            let taken = evened(search.best.1, &choices, now.0 / 8.0, rest);
            if taken.is_empty() {
                given_up.push((h.node, now.0));
            }
            added.extend(taken);
        }
        added
    }
}

/// Whether a part that reaches that far, and may reach `free`, may be worth
/// a bar: the cheapest there is costs a hidden one's [`EACH`].
fn too_far(reach: f64, free: f64) -> bool {
    reach - free > HIDDEN_COST * EACH
}

/// So many directions, as unit vectors: right, then round by way of down.
/// [`DIRECTIONS`] of them are those of [`Far`].
fn ways<const N: usize>() -> [P; N] {
    core::array::from_fn(|k| {
        #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
        let a = core::f64::consts::TAU * k as f64 / N as f64;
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
pub(crate) fn cost(s: &Span, cover: Option<&Raster>) -> (f64, bool) {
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
    /// How much too far what hangs by one place still reaches with those.
    left: f64,
    /// How far the part goes, and how far beyond what holds it it may.
    far: &'a Far,
    free: f64,
    /// The bars tried, and the best set so far with what it comes to.
    taken: Vec<Choice>,
    best: (f64, Vec<Choice>),
}

impl Search<'_> {
    /// What the part's reach costs, held as it is now.
    fn rest(&self) -> f64 {
        worth(reach(self.far, &self.held), self.free, self.left)
    }

    /// Tries every set of up to [`MORE`] of `few` (from number `next` on, the
    /// cheapest first) and keeps the one that comes to the least.
    fn pick(&mut self, few: &[Choice], next: usize, spent: f64) {
        let (held, left) = (self.held, self.left);
        for (k, c) in few.iter().enumerate().skip(next) {
            let spent = spent + c.cost;
            // The rest cost as much or more.
            if spent >= self.best.0 {
                break;
            }
            self.held = farther(&held, &c.held);
            self.left = left.min(c.left);
            self.taken.push(*c);
            let sum = spent + self.rest();
            if sum < self.best.0 {
                self.best = (sum, self.taken.clone());
            }
            if self.taken.len() < MORE {
                self.pick(few, k + 1, spent);
            }
            self.taken.pop();
        }
        (self.held, self.left) = (held, left);
    }
}

/// The bars `taken`, each moved to the best of the `choices` within `by` of
/// where it is, one after the other until none moves (at most a few times
/// round). `rest` is what the part's reach costs with some bars and one more.
fn evened(
    mut taken: Vec<Choice>,
    choices: &[Choice],
    by: f64,
    rest: impl Fn(&[Choice], &Choice) -> f64,
) -> Vec<Choice> {
    // Those that cost a hair more than the cheapest cost the same, so a bar
    // goes where it holds best and not where an outline's corner is nearer.
    let cheapest = choices.iter().fold(f64::MAX, |l, c| l.min(c.cost));
    let price = |c: &Choice| c.cost.max(cheapest + TIE);
    let first: Vec<P> = taken.iter().map(|c| c.span.a).collect();
    for _ in 0..8 {
        let mut moved = false;
        for (k, first) in first.iter().enumerate() {
            let mut others = taken.clone();
            let mut best = others.remove(k);
            // By a little at least, so it comes to rest.
            let mut least = price(&best) + rest(&others, &best) - 0.01;
            for other in choices {
                if price(other) < least && apart2(other.span.a, *first) <= by * by {
                    let sum = price(other) + rest(&others, other);
                    if sum < least {
                        (best, least) = (*other, sum - 0.01);
                        moved = true;
                    }
                }
            }
            taken[k] = best;
        }
        if !moved {
            break;
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::bar;
    use crate::geom::Point;
    use crate::ops::{Bool, boolean};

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
                assert!((a - even).abs() < 1.25, "{r}: {at:?}");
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
    fn a_part_far_from_everything_gets_long_bars() {
        // A disc 80 mm across in the middle of a hole 210 mm wide, 65 mm
        // from its edge all round.
        let sheet = [vec![ring((0, 0), 125_000)]];
        let holes = [gap((0, 0), 105_000, 40_000)];
        let top = line((0, -40_000), (0, -105_000)).1;
        let hold = Hold::new(&sheet, &holes, &[top], 2_500).unwrap();
        let Ties { more: bars, wider } = hold.further(None);
        assert_eq!(bars.len(), 1, "{bars:?}");
        assert!((bars[0].0.len - 65_000.0).abs() < 100.0, "{bars:?}");
        // As near opposite the other as it can be told.
        assert!((angle(bars[0].0.a) - 180.0).abs() < 5.0, "{bars:?}");
        assert_eq!(wider, []);
    }

    #[test]
    fn a_bar_at_a_parts_foot_is_worth_nothing_to_the_rest() {
        // A disc on a long stalk, and next to its foot a tongue that all but
        // touches the rim. A bar there would be the cheapest there is, but
        // the disc would hang by the stalk as before.
        let sheet = [vec![ring((0, 0), 75_000)]];
        let block = |x0: i32, x1: i32, y0: i32, y1: i32| {
            vec![
                [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                    .map(|(x, y)| Point::new(x, y))
                    .to_vec(),
            ]
        };
        let wood = [
            vec![ring((0, 22_000), 14_000)],
            block(-1_250, 1_250, 30_000, 61_000),
            block(0, 9_000, 56_000, 58_500),
        ];
        let holes = boolean(&[vec![ring((0, 0), 60_000)]], &wood, Bool::Difference).unwrap();
        let hold = Hold::new(&sheet, &holes, &[], 2_500).unwrap();
        let Ties { more: bars, wider } = hold.further(None);
        assert_eq!(bars, []);
        // The stalk should be as wide as what's beyond each place on it asks
        // for, before the tongue and after it, to the disc.
        let run: Vec<_> = wider.iter().flat_map(|n| n.along.concat()).collect();
        let foot = run.iter().find(|r| r.0.1 < 60_000.0).unwrap();
        let top = run.last().unwrap();
        let reaches = foot.0.1 - 8_000.0;
        let asks = 2_500.0 * (reaches / 35_000.0 + 0.2);
        assert!((foot.1 - asks).abs() < 100.0, "{foot:?}");
        assert!(foot.1 > 4_000.0 && top.1 < 2_600.0, "{run:?}");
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
        let (at, wide) = (ties.wider[0].at, ties.wider[0].width);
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

    const PLY: Holding = Holding {
        wall: 2_500.0,
        least: 2_000.0,
        grain_milli: 1_000,
        along_x: true,
    };

    /// A bar from one place to another, and how wide.
    type Laid = ((i32, i32), (i32, i32), i32);

    /// A ring 20 mm wide, 150 mm across the outside, with bars in it.
    fn barred(bars: &[Laid]) -> Vec<Shape> {
        let ring = vec![gap((0, 0), 150_000, 130_000)];
        let bars = bars
            .iter()
            .map(|&(a, b, wide)| vec![bar(&line(a, b).0, wide)]);
        bars.fold(ring, |m, b| boolean(&m, &b, Bool::Union).unwrap())
    }

    /// A disc of radius `r` in a hole 5 mm wider all round, on one bar
    /// `wide` that goes off at `angle` degrees.
    fn disc_on(r: i32, wide: i32, angle: i32) -> Vec<Shape> {
        let a = f64::from(angle).to_radians();
        let at = |r: i32| {
            let r = f64::from(r);
            (round(r * libm::cos(a)), round(r * libm::sin(a)))
        };
        let tie = bar(&line(at(r), at(r + 5_000)).0, wide);
        let sheet = [vec![ring((0, 0), r + 25_000)]];
        let left = boolean(&sheet, &[gap((0, 0), r + 5_000, r)], Bool::Difference).unwrap();
        boolean(&left, &[tie], Bool::Union).unwrap()
    }

    #[test]
    fn a_part_is_weak_that_reaches_too_far_for_what_holds_it() {
        // The disc's radius, its bar's width, and whether that's too little:
        // it reaches 5 mm and its width from the rim, and 2.5 mm hold 44 mm.
        for (r, wide, told) in [
            (18_000, 2_500, false),
            (21_000, 2_500, true),
            (26_000, 3_400, false),
            (26_000, 3_100, true),
            // Thinner than any wall may be: that's told of as such.
            (14_000, 1_200, false),
            (16_500, 1_200, true),
        ] {
            let found = weak(&disc_on(r, wide, -90), &PLY);
            assert_eq!(found.len(), usize::from(told), "{r}, {wide}: {found:?}");
            for h in found {
                let far = f64::from(2 * r + 5_000);
                assert!((h.reach - far).abs() < 1_500.0, "{r}, {wide}: {h:?}");
            }
        }
        // Held twice, or nothing in it at all.
        let twice = barred(&[((-130_000, 0), (130_000, 0), 2_500)]);
        assert_eq!(weak(&twice, &PLY), []);
        assert_eq!(weak(&[vec![ring((0, 0), 60_000)]], &PLY), []);
    }

    #[test]
    fn a_place_tells_how_far_what_hangs_by_it_reaches() {
        // One arm in from the top to 40 mm past the middle, and a wall right
        // across below that.
        let sheet = barred(&[
            ((0, -130_000), (0, 40_000), 2_500),
            ((-130_000, 70_000), (130_000, 70_000), 2_500),
        ]);
        let hold = Hold::new(&sheet, &[], &[], 2_500).unwrap();
        for y in [-120_000.0, -60_000.0, 0.0, 30_000.0] {
            let far = hold.beyond((0.0, y));
            assert!((far - (41_250.0 - y)).abs() < 1_500.0, "{y}: {far}");
        }
        for p in [(-140_000.0, 0.0), (20_000.0, 70_000.0), (60_000.0, 0.0)] {
            assert!(hold.beyond(p) < 1.0, "{p:?}");
        }
        // An arm that's short enough asks nothing of anyone.
        let sheet = barred(&[((0, -130_000), (0, -100_000), 2_500)]);
        let hold = Hold::new(&sheet, &[], &[], 2_500).unwrap();
        assert!(hold.beyond((0.0, -120_000.0)) < 1.0);
    }

    #[test]
    fn a_way_is_chosen_as_a_bar_is() {
        // One arm in from the top to 40 mm past the middle.
        let sheet = barred(&[((0, -130_000), (0, 40_000), 2_500)]);
        let hold = Hold::new(&sheet, &[], &[], 2_500).unwrap();
        let (end, foot, rim) = ((0.0, 39_000.0), (0.0, -125_000.0), (0.0, 140_000.0));
        let way = |from, cost| Way {
            from,
            to: rim,
            cost,
        };
        let chosen = |ways: &[Way]| {
            hold.ways(|side| {
                let there = [end, foot, rim, (60_000.0, 0.0)].map(side);
                assert_eq!(there, [Side::Part, Side::Part, Side::Rest, Side::Neither]);
                let ways = ways.iter().enumerate();
                ways.map(|(k, w)| (*w, k)).collect()
            })
        };
        // The cheaper of two as good, however long; none that costs more than
        // the arm reaches too far; and one at its foot does little for it.
        let ways = [way(end, 90_000.0), way(end, 60_000.0)];
        assert_eq!(chosen(&ways), [1]);
        assert_eq!(chosen(&[way(end, 180_000.0)]), [0_usize; 0]);
        assert_eq!(chosen(&[way(foot, 20_000.0)]), [0_usize; 0]);
        // One that ends nowhere isn't one; and held off to one side, the arm
        // still turns about the line from there to its foot.
        for to in [(60_000.0, 0.0), (-140_000.0, 0.0)] {
            let bad = Way {
                to,
                ..way(end, 59_000.0)
            };
            assert_eq!(chosen(&[bad, way(end, 60_000.0)]), [1]);
        }
    }

    #[test]
    fn a_places_width_is_what_the_outlines_have() {
        // However the bar lies on the grid.
        for angle in (0..360).step_by(17) {
            for wide in [2_100, 2_500, 3_300] {
                let found = weak(&disc_on(45_000, wide, angle), &PLY);
                assert_eq!(found.len(), 1, "{angle}, {wide}: {found:?}");
                let off = found[0].width / f64::from(wide) - 1.0;
                assert!((0.0..0.02).contains(&(off + 0.001)), "{angle}: {found:?}");
            }
        }
    }

    #[test]
    fn solid_wood_holds_more_along_the_grain() {
        // The bar goes up: across a grain that runs left to right.
        let part = disc_on(20_500, 2_600, -90);
        let walnut = |along_x| Holding {
            wall: 3_500.0,
            least: 2_200.0,
            grain_milli: 1_500,
            along_x,
        };
        assert_eq!(weak(&part, &walnut(true)).len(), 1);
        assert_eq!(weak(&part, &walnut(false)), []);
    }

    #[test]
    fn an_arm_is_told_once_where_its_weakest() {
        let at = |h: &Hang, p: P| dist(h.at, p) < 6_000.0;
        // An arm in from the rim, and one off it that ends elsewhere.
        let arms = |wide| {
            barred(&[
                ((0, -130_000), (0, -60_000), wide),
                ((0, -60_000), (0, 40_000), 2_500),
                ((0, -60_000), (60_000, -60_000), 2_500),
                ((0, 0), (-20_000, 0), 2_500),
            ])
        };
        let found = weak(&arms(2_500), &PLY);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(at(&found[0], (0.0, -130_000.0)), "{found:?}");
        assert!((found[0].reach - 170_000.0).abs() < 3_000.0, "{found:?}");
        assert!(at(&found[1], (0.0, -60_000.0)), "{found:?}");
        assert!((found[1].reach - 60_000.0).abs() < 3_000.0, "{found:?}");
        // With a wide wall from the rim it's weakest where the thin ones
        // leave that.
        let found = weak(&arms(9_000), &PLY);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|h| at(h, (0.0, -60_000.0))), "{found:?}");
    }

    #[test]
    fn a_wide_wall_off_a_thin_one_is_as_wide_as_it_is() {
        // It leaves the middle of a wall that's held at both ends.
        let tee = |wide| {
            barred(&[
                ((-130_000, 0), (130_000, 0), 2_500),
                ((0, 0), (0, 80_000), wide),
            ])
        };
        assert_eq!(weak(&tee(5_000), &PLY), []);
        assert_eq!(weak(&tee(4_000), &PLY).len(), 1);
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
