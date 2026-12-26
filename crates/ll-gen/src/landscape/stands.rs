//! **What stands on a ridge:** trees, rocks and a cabin, each an outline of
//! wood sunk a little into the ridge, so it stays joined where that slopes.
//!
//! All of it is drawn for a laser and 3 mm wood, where nothing finer than a
//! gap or a wall stays: a fir has a few bold tiers and no needles, a crown
//! bumps as large as a gap can part, a cabin's eaves the thickness of a wall.
//! What an outline is depends on its seed and its height, and on the wood
//! only where something carries something else (a trunk, a fir's waist).

use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_core::hold::trunk;
use ll_core::ops::Shape;
use ll_model::rng::Rng;

/// What trees a scene has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trees {
    /// Plain triangles, as pines once were: what a project saved then keeps.
    #[default]
    Plain,
    /// Firs, their boughs in tiers.
    Firs,
    /// Broadleaf trees: a round crown on a trunk.
    Broadleaf,
    /// Cypresses: slender flames in a row.
    Cypresses,
    /// Firs and broadleaf trees by turns.
    Mixed,
}

impl Trees {
    /// All there are.
    pub const ALL: [Self; 5] = [
        Self::Plain,
        Self::Firs,
        Self::Broadleaf,
        Self::Cypresses,
        Self::Mixed,
    ];

    /// Its name in a project.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Firs => "firs",
            Self::Broadleaf => "broadleaf",
            Self::Cypresses => "cypresses",
            Self::Mixed => "mixed",
        }
    }

    /// The one of that name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// How many walls high a tree has to be at least: of a smaller one there's
    /// little left but its roundings.
    fn least(self) -> f64 {
        match self {
            Self::Broadleaf => 5.0,
            _ => 6.0,
        }
    }

    /// How many trees a group may have, as `seed` has it: that many, or fewer
    /// where there's no room for them.
    pub(super) fn numbers(self, seed: u64) -> Vec<u32> {
        // Odd groupings look less set, but for a row someone planted.
        let (of, by, least): (&[u32], usize, u32) = match self {
            Self::Broadleaf => (&[1, 1, 2, 3], 1, 1),
            Self::Cypresses => (&[3, 3, 4, 5], 1, 2),
            _ => (&[1, 3, 3, 5], 2, 1),
        };
        let pick = Rng::new(seed).below(of.len() as u64);
        let most = usize::try_from(pick).map_or(1, |i| of[i]);
        (least..=most).rev().step_by(by).collect()
    }

    /// What the `group`th group is of, in a scene that starts with `first`.
    pub(super) fn of(self, group: u32, first: u64) -> Self {
        match self {
            Self::Mixed if (u64::from(group) + first).is_multiple_of(2) => Self::Firs,
            Self::Mixed => Self::Broadleaf,
            one => one,
        }
    }
}

/// What the nearest ridges of a scene are grown over with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Growth {
    /// What trees.
    pub kind: Trees,
    /// How many groups of them stand on the nearest ridge, if there's room
    /// for all; there are two thirds as many on the one behind it.
    pub groups: u32,
    /// How high they are against a few that stand alone, in thousandths.
    pub tall: u32,
}

impl Growth {
    /// Firs wherever there's room for them.
    const FOREST: Self = Self {
        kind: Trees::Firs,
        groups: 9,
        tall: 800,
    };

    /// All a scene can have, and what they're called.
    pub const ALL: [(&'static str, Self); 6] = [
        ("firs", Self::of(Trees::Firs)),
        ("forest", Self::FOREST),
        ("broadleaf", Self::of(Trees::Broadleaf)),
        ("cypresses", Self::of(Trees::Cypresses)),
        ("mixed", Self::of(Trees::Mixed)),
        ("plain", Self::of(Trees::Plain)),
    ];

    /// A few groups of `kind`.
    const fn of(kind: Trees) -> Self {
        Self {
            kind,
            groups: 3,
            tall: 1_000,
        }
    }

    /// The one called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.0 == name).map(|g| g.1)
    }
}

/// Something that stands on a ridge.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    /// Where, µm across.
    pub(super) x: f64,
    /// How far from there a fault in the cut can be its own, µm.
    pub(super) reach: f64,
    /// Its outlines.
    pub(super) shapes: Vec<Shape>,
}

/// One tree of a group, before it has a place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tree {
    /// From the group's middle, µm.
    pub(super) off: f64,
    /// How high it is, µm.
    pub(super) height: f64,
    /// Half its width, µm.
    pub(super) half: f64,
    kind: Trees,
    seed: u64,
}

impl Tree {
    /// How far to either side of it the ground matters, and by how much it may
    /// rise there, µm: beside a trunk it would close the air under the crown,
    /// a row of cypresses isn't planted up a bank, and even a fir is lost
    /// beside a cliff.
    pub(super) fn level(&self) -> (f64, f64) {
        match self.kind {
            Trees::Broadleaf => (self.half, 0.6 * CLEAR * self.height),
            Trees::Cypresses => (2.0 * self.half, 0.12 * self.height),
            _ => (self.half, 1.3 * self.half),
        }
    }

    /// It stands on `base` at `x` (y down), no higher than `most`, in wood
    /// whose walls are `wall`; `None` if it would be too small for that.
    pub(super) fn stand(&self, (x, base): (f64, f64), most: f64, wall: f64) -> Option<Stand> {
        let h = self.height.min(most);
        if h < self.kind.least() * wall {
            return None;
        }
        let mut rng = Rng::new(self.seed);
        let shapes = match self.kind {
            Trees::Broadleaf => broadleaf((x, base), h, wall, &mut rng),
            Trees::Cypresses => vec![cypress((x, base), h, wall)],
            _ => vec![fir((x, base), h, wall, &mut rng)],
        };
        Some(Stand {
            x,
            reach: self.half * h / self.height + 2.0 * wall,
            shapes,
        })
    }
}

/// A group of `n` of `kind` round a middle, about `h0` µm high.
pub(super) fn group(kind: Trees, n: u32, h0: f64, rng: &mut Rng) -> Vec<Tree> {
    let mut out: Vec<Tree> = Vec::new();
    for k in 0..n {
        // How far from the middle of the group, 0 to 1.
        let far = (2.0 * f64::from(k) - f64::from(n - 1)).abs() / f64::from(n.max(2) - 1);
        // The middle of a group tallest, but for a row of cypresses, which
        // someone planted.
        let (high, wide) = match kind {
            Trees::Broadleaf => (0.86 - 0.22 * far * rng.range_f64(0.5, 1.0), WIDE),
            Trees::Cypresses => (rng.range_f64(0.88, 1.08), SLENDER),
            _ => ((1.0 - 0.3 * far) * rng.range_f64(0.84, 1.1), BOUGHS),
        };
        let (height, seed) = (h0 * high, rng.next_u64());
        let half = wide * height;
        // Firs stand close, their boughs in each other's. Crowns keep apart,
        // or the air under them would be closed in.
        let off = out.last().map_or(0.0, |t| {
            t.off
                + match kind {
                    Trees::Broadleaf => t.half + half + APART,
                    Trees::Cypresses => t.half + half + rng.range_f64(0.9, 1.3) * APART,
                    _ => (t.half + half) * rng.range_f64(0.62, 0.86),
                }
        });
        out.push(Tree {
            off,
            height,
            half,
            kind,
            seed,
        });
    }
    let middle = f64::midpoint(
        out.first().map_or(0.0, |t| t.off - t.half),
        out.last().map_or(0.0, |t| t.off + t.half),
    );
    for t in &mut out {
        t.off -= middle;
    }
    out
}

/// Half a fir's width, as a part of its height.
const BOUGHS: f64 = 0.33;
/// Half a crown's.
const WIDE: f64 = 0.37;
/// Half a cypress's.
const SLENDER: f64 = 0.115;
/// How high a crown is over the ground, as a part of the tree.
const CLEAR: f64 = 0.2;
/// Between trees that keep apart, µm: a gap in any wood, with room for a crown
/// that's a little wider than most.
pub(super) const APART: f64 = 5_000.0;

/// An outline from its corners, the way round every outline goes.
fn shape(corners: impl IntoIterator<Item = (f64, f64)>) -> Shape {
    #[expect(clippy::cast_possible_truncation, reason = "µm")]
    let mut ring: Vec<Point> = corners
        .into_iter()
        .map(|(x, y)| Point::new(x.round() as i32, y.round() as i32))
        .collect();
    ring.dedup();
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![ring]
}

/// One pine as they once were ([`Trees::Plain`]), centred on `x`, standing on
/// `base` (y down), `h` high: a tall triangle, sunk a fifth of its height into
/// the ridge.
pub(super) fn pine(x: f64, base: f64, h: f64) -> Shape {
    // 0.3 × its height each side at the ridge: broad enough to read as a
    // pine once the width rule rounds its point.
    let half = 0.3 * h * 1.2;
    shape([
        (x - half, base + 0.2 * h),
        (x, base - h),
        (x + half, base + 0.2 * h),
    ])
}

/// A fir: boughs in tiers, each longer and taller than the one over it, down
/// to the ground.
fn fir((x, base): (f64, f64), h: f64, wall: f64, rng: &mut Rng) -> Shape {
    /// About how tall a tier is, µm: lower ones run into each other when
    /// they're cut.
    const TIER: f64 = 10_500.0;
    /// How much taller each is than the one over it, in the topmost's.
    const MORE: f64 = 0.18;
    /// How far a bough stands out over the next tier, as a part of the tree.
    const OUT: f64 = 0.12;
    let mut tiers = 2_u32;
    while tiers < 5 && h > TIER * (f64::from(tiers) + 0.5) {
        tiers += 1;
    }
    let tall = |i: u32| 1.0 + MORE * f64::from(i);
    let all: f64 = (0..tiers).map(tall).sum();
    let mut sides: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
    let mut down = 0.0;
    for i in 0..tiers {
        let part = tall(i) / all;
        down += part;
        for (side, way) in sides.iter_mut().zip([1.0, -1.0]) {
            let long = BOUGHS * h * libm::pow(down, 0.75) * rng.range_f64(0.92, 1.06);
            let tip = base - h + h * (down + part * rng.range_f64(-0.05, 0.05));
            side.push((x + way * long, tip));
            if i + 1 < tiers {
                side.push((x + way * (long - OUT * h).max(0.62 * wall), tip));
            }
        }
    }
    let [right, left] = sides;
    let foot = 0.55 * BOUGHS * h;
    let sunk = base + 0.25 * h;
    shape(
        std::iter::once((x, base - h))
            .chain(right)
            .chain([(x + foot, sunk), (x - foot, sunk)])
            .chain(left.into_iter().rev()),
    )
}

/// A broadleaf tree: a crown with a bumpy edge on a trunk that can hold it.
fn broadleaf((x, base): (f64, f64), h: f64, wall: f64, rng: &mut Rng) -> Vec<Shape> {
    /// How far apart the notches in a crown's edge are, µm.
    const BUMP: f64 = 10_500.0;
    /// Corners to a bump.
    const FINE: u32 = 8;
    let deep = (0.06 * h).max(1_400.0);
    let crown = (1.0 - CLEAR) * h;
    // An egg, more of it over its widest place than under.
    let across = WIDE * h * rng.range_f64(0.92, 1.05) - 0.4 * deep;
    let (up, low) = (0.62 * crown - 0.4 * deep, 0.38 * crown - 0.4 * deep);
    let middle = base - CLEAR * h - 0.38 * crown;
    let round = std::f64::consts::PI * (across + f64::midpoint(up, low));
    let mut bumps = 5_u32;
    while round > BUMP * (f64::from(bumps) + 0.5) {
        bumps += 1;
    }
    let turn = std::f64::consts::TAU / f64::from(bumps);
    let from = rng.range_f64(0.0, turn);
    let lean = rng.range_f64(-0.08, 0.08);
    let notches: Vec<f64> = (0..bumps)
        .map(|i| from + turn * (f64::from(i) + rng.range_f64(-0.2, 0.2)))
        .collect();
    let mut edge = Vec::new();
    for (i, &a) in notches.iter().enumerate() {
        let b = notches
            .get(i + 1)
            .copied()
            .unwrap_or(notches[0] + std::f64::consts::TAU);
        for k in 0..FINE {
            let t = f64::from(k) / f64::from(FINE);
            let (s, c) = libm::sincos(a + (b - a) * t);
            let tall = if s < 0.0 { up } else { low };
            let r = 1.0 / ((c / across) * (c / across) + (s / tall) * (s / tall)).sqrt();
            // A half circle between two notches, higher the wider it is.
            let bulge = 2.0 * (t * (1.0 - t)).sqrt() - 0.8;
            let r = r + deep * bulge * (b - a) / turn;
            edge.push((x + r * c - lean * r * s, middle + r * s));
        }
    }
    let half = (0.525 * trunk(h, wall)).max(0.04 * h);
    let foot = 1.8 * half;
    let stem = shape([
        (x - half, middle),
        (x + half, middle),
        (x + half, base - 0.06 * h),
        (x + foot, base + 0.02 * h),
        (x + foot, base + 0.2 * h),
        (x - foot, base + 0.2 * h),
        (x - foot, base + 0.02 * h),
        (x - half, base - 0.06 * h),
    ]);
    vec![shape(edge), stem]
}

/// A cypress: a slender flame, widest in its lower half.
fn cypress((x, base): (f64, f64), h: f64, wall: f64) -> Shape {
    /// Corners down a side, closer together near its point.
    const FINE: u32 = 18;
    let half = (SLENDER * h).max(0.75 * wall);
    let side = |way: f64| {
        (0..=FINE).map(move |k| {
            let down = libm::pow(f64::from(k) / f64::from(FINE), 1.4);
            let bent = libm::sin(std::f64::consts::PI * 0.88 * libm::pow(down, 0.78));
            let wide = half * libm::pow(bent.max(0.0), 0.95);
            // Its foot is no thinner than a wall.
            let wide = if down < 0.5 {
                wide
            } else {
                wide.max(0.55 * wall)
            };
            (x + way * wide, base - h + h * down)
        })
    };
    let foot = (0.5 * half).max(0.55 * wall);
    let sunk = base + 0.2 * h;
    shape(
        side(1.0)
            .chain([(x + foot, sunk), (x - foot, sunk)])
            .chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()),
    )
}

/// A few boulders, the largest `wide`: from their middle and how wide each is,
/// µm.
pub(super) fn boulders(wide: f64, rng: &mut Rng) -> Vec<(f64, f64)> {
    let n = [1, 2, 2, 3][usize::try_from(rng.below(4)).unwrap_or(0)];
    let way = if rng.below(2) == 0 { 1.0 } else { -1.0 };
    let mut out: Vec<(f64, f64)> = Vec::new();
    // Each smaller than the last, and leaning against it.
    for part in [1.0, 0.66, 0.44].iter().take(n) {
        let w = wide * part;
        let to = out
            .last()
            .map_or(0.0, |(at, last)| at + way * 0.42 * (last + w));
        out.push((to, w));
    }
    let from = out
        .iter()
        .map(|(at, w)| at - 0.5 * w)
        .fold(f64::MAX, f64::min);
    let to = out
        .iter()
        .map(|(at, w)| at + 0.5 * w)
        .fold(f64::MIN, f64::max);
    for b in &mut out {
        b.0 -= f64::midpoint(from, to);
    }
    out
}

/// These boulders round `x`, on ground that's `at` there.
pub(super) fn rocks(x: f64, group: &[(f64, f64)], at: impl Fn(f64) -> f64, rng: &mut Rng) -> Stand {
    /// A boulder's corners, across and up in its widths.
    const CORNERS: [(f64, f64); 6] = [
        (-0.5, -0.04),
        (-0.4, -0.34),
        (-0.1, -0.56),
        (0.2, -0.5),
        (0.42, -0.22),
        (0.5, 0.02),
    ];
    let mut shapes = Vec::new();
    let mut reach = 0.0_f64;
    for &(off, w) in group {
        let to = x + off;
        let flip = if rng.below(2) == 0 { 1.0 } else { -1.0 };
        let base = at(to);
        let mut jitter = || rng.range_f64(-0.03, 0.03);
        let over: Vec<(f64, f64)> = CORNERS
            .iter()
            .map(|&(a, b)| (to + flip * w * (a + jitter()), base + w * (b + jitter())))
            .collect();
        let sunk = base + 0.3 * w;
        let ends = [(to + flip * 0.5 * w, sunk), (to - flip * 0.5 * w, sunk)];
        shapes.push(shape(over.into_iter().chain(ends)));
        reach = reach.max(off.abs() + 0.5 * w);
    }
    Stand { x, reach, shapes }
}

/// A cabin `cw` µm wide standing on `base` at `x` (y down): a body and a
/// gable roof as one outline, sunk a quarter of its width into the ridge,
/// and a square window at least 1.3 gaps across, if every wall round it is
/// at least `wall` and a little; none if it would reach above `ceiling`.
/// With `eaves` the roof stands out over the walls, and has a chimney.
pub(super) fn cabin(
    (x, base): (f64, f64),
    cw: f64,
    eaves: bool,
    min_gap: i32,
    wall: i32,
    ceiling: Option<f64>,
) -> Option<(Vec<Shape>, Option<Shape>)> {
    let half = cw / 2.0;
    let w = f64::from(wall) + 200.0;
    let (body, roof) = if eaves {
        (0.5 * cw, 0.45 * cw)
    } else {
        (0.55 * cw, 0.45 * cw)
    };
    let top = base - body - roof;
    if ceiling.is_some_and(|c| top < c) {
        return None;
    }
    let sunk = base + 0.25 * cw;
    let outline = if eaves {
        // The roof is as thick at the eaves as it takes to cut it.
        let (out, thick) = (1.36 * half, (0.12 * cw).max(1.15 * f64::from(wall)));
        let eave = top + 0.75 * out;
        let under = eave + 0.75 * thick;
        let (at, wide) = (
            x + 0.56 * half,
            (0.13 * cw).max(1.2 * f64::from(wall)) / 2.0,
        );
        let mouth = (top - 0.05 * cw).max(ceiling.unwrap_or(f64::MIN));
        vec![
            shape([
                (x, top),
                (x + out, eave),
                (x + out, under),
                (x + half, under),
                (x + half, sunk),
                (x - half, sunk),
                (x - half, under),
                (x - out, under),
                (x - out, eave),
            ]),
            shape([
                (at - wide, mouth),
                (at + wide, mouth),
                (at + wide, base - body),
                (at - wide, base - body),
            ]),
        ]
    } else {
        vec![shape([
            (x - half, sunk),
            (x - half, base - body),
            (x - 1.2 * half, base - body),
            (x, top),
            (x + 1.2 * half, base - body),
            (x + half, base - body),
            (x + half, sunk),
        ])]
    };
    let side = (1.3 * f64::from(min_gap)).max(0.22 * cw);
    let (cy, s2) = (base - 0.32 * cw, side / 2.0);
    let fits =
        half - s2 >= w && (base - (cy + s2)) >= w && (cy - s2) - (base - body) >= -0.5 * roof;
    let window = fits.then(|| {
        shape([
            (x - s2, cy + s2),
            (x - s2, cy - s2),
            (x + s2, cy - s2),
            (x + s2, cy + s2),
        ])
    });
    Some((outline, window))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::Grain;
    use crate::landscape::open_land;
    use crate::recipe::Wood;
    use crate::tidy::past;
    use ll_core::hold::{Holding, weak};
    use ll_core::ops::{Bool, boolean, offset, total_area2};
    use ll_core::validate::{connectivity, min_gap, min_width_grain};

    /// Ply, walnut and oak: the walls a landscape has in it, and its rule.
    fn woods() -> [(Wood, Grain); 3] {
        [
            (2_000, 2_500, 1_000),
            (2_200, 2_500, 1_500),
            (2_500, 2_800, 1_800),
        ]
        .map(|(min_width, gap, milli)| {
            let grain = Grain {
                min_width,
                milli,
                along_x: true,
            };
            (Wood::of(min_width, gap, milli), grain)
        })
    }

    /// The kinds that are drawn one tree at a time.
    const KINDS: [Trees; 3] = [Trees::Firs, Trees::Broadleaf, Trees::Cypresses];

    fn tree(kind: Trees, height: f64, seed: u64) -> Tree {
        let half = height
            * match kind {
                Trees::Broadleaf => WIDE,
                Trees::Cypresses => SLENDER,
                _ => BOUGHS,
            };
        Tree {
            off: 0.0,
            height,
            half,
            kind,
            seed,
        }
    }

    /// Ground that rises by `slope` from left to right, `stand` on it.
    fn on_ground(slope: f64, stand: &Stand) -> Vec<Shape> {
        let at = |x: f64| (x, -slope * x);
        let mut all = stand.shapes.clone();
        all.push(shape([
            at(-80_000.0),
            at(80_000.0),
            (80_000.0, 60_000.0),
            (-80_000.0, 60_000.0),
        ]));
        boolean(&all, &[], Bool::Union).unwrap()
    }

    /// `raw` as a landscape's layer is cut: the air opened by half a gap and
    /// the wood by half a wall, by turns.
    fn cut(raw: &[Shape], wood: Wood, grain: &Grain) -> Vec<Shape> {
        let half = wood.min_gap / 2 + past(10);
        let mut land = raw.to_vec();
        for _ in 0..4 {
            let filled = offset(&offset(&land, half, 10).unwrap(), -half, 10).unwrap();
            land = open_land(&filled, wood.wall, grain, 10).unwrap();
        }
        land
    }

    /// What's wrong with `wood` once it's cut.
    fn wrong(cut: &[Shape], wood: Wood, grain: &Grain) -> Vec<String> {
        let mut found = connectivity(cut);
        let least = min_width_grain(cut, grain.min_width, grain.milli, grain.along_x, 10);
        found.extend(least.unwrap());
        found.extend(min_gap(cut, wood.min_gap, 10).unwrap());
        let holding = Holding {
            wall: f64::from(wood.wall),
            least: f64::from(grain.min_width),
            grain_milli: grain.milli,
            along_x: grain.along_x,
        };
        let mut out: Vec<String> = found.iter().map(|f| format!("{f:?}")).collect();
        out.extend(weak(cut, &holding).iter().map(|h| format!("{h:?}")));
        out
    }

    #[test]
    fn every_tree_holds_and_is_cut_clean() {
        for (wood, grain) in woods() {
            for kind in KINDS {
                for step in 0..14_u32 {
                    let height = 18_000.0 + 3_500.0 * f64::from(step);
                    let tree = tree(kind, height, 7 * u64::from(step) + 1);
                    for slope in [0.0, 0.35] {
                        let of = format!("{kind:?} {height} on {slope} in {}", wood.wall);
                        let wall = f64::from(wood.wall);
                        let Some(stand) = tree.stand((0.0, 0.0), f64::MAX, wall) else {
                            assert!(height < 7.0 * wall, "{of}: none");
                            continue;
                        };
                        let raw = on_ground(slope, &stand);
                        let cut = cut(&raw, wood, &grain);
                        assert_eq!(wrong(&cut, wood, &grain), Vec::<String>::new(), "{of}");
                        // It's all still there but for its roundings.
                        let gone = boolean(&raw, &cut, Bool::Difference).unwrap();
                        let own: i64 = stand
                            .shapes
                            .iter()
                            .map(|s| total_area2(std::slice::from_ref(s)))
                            .sum();
                        assert!(total_area2(&gone) * 10 < own, "{of}: some of it is gone");
                    }
                }
            }
        }
    }

    #[test]
    fn a_fir_has_a_tier_for_every_ten_millimetres() {
        for (height, tiers) in [(20.0, 2), (28.0, 3), (38.0, 4), (47.0, 4), (60.0, 5)] {
            let fir = fir((0.0, 0.0), height * 1e3, 2_500.0, &mut Rng::new(3));
            // Its point, two corners to a bough but for the lowest, its foot.
            assert_eq!(fir[0].len(), 1 + 2 * (2 * tiers - 1) + 2, "{height} mm");
        }
    }

    #[test]
    fn firs_stand_close_and_crowns_apart() {
        for seed in 0..200 {
            for kind in KINDS {
                let n = kind.numbers(seed)[0];
                let group = group(kind, n, 45_000.0, &mut Rng::new(seed));
                assert_eq!(group.len(), n as usize);
                assert!((1..=5).contains(&group.len()), "{kind:?}");
                for pair in group.windows(2) {
                    let room = pair[1].off - pair[1].half - (pair[0].off + pair[0].half);
                    if kind == Trees::Firs {
                        assert!(room < 0.0, "{kind:?} {seed}: {room}");
                    } else {
                        assert!(room >= 4_000.0, "{kind:?} {seed}: {room}");
                    }
                }
                // As far out to the left as to the right.
                let left = group[0].off - group[0].half;
                let right = group[group.len() - 1].off + group[group.len() - 1].half;
                assert!((left + right).abs() < 1.0, "{kind:?} {seed}");
            }
        }
    }

    #[test]
    fn rocks_and_cabins_are_cut_clean() {
        for (wood, grain) in woods() {
            for seed in 0..24 {
                let wide = 8_000.0 + 700.0 * seed as f64;
                let slope = 0.3 * (seed % 3) as f64;
                let mut rng = Rng::new(seed);
                let group = boulders(wide, &mut rng);
                let rocks = rocks(0.0, &group, |x| -slope * x, &mut rng);
                let raw = on_ground(slope, &rocks);
                let cut = cut(&raw, wood, &grain);
                let of = format!("rocks {seed} in {}", wood.wall);
                assert_eq!(wrong(&cut, wood, &grain), Vec::<String>::new(), "{of}");
            }
            for wide in [9_000.0, 16_000.0, 22_000.0, 28_000.0] {
                for eaves in [false, true] {
                    let made = cabin((0.0, 0.0), wide, eaves, wood.min_gap, wood.wall, None);
                    let (shapes, window) = made.unwrap();
                    let stand = Stand {
                        x: 0.0,
                        reach: wide,
                        shapes,
                    };
                    let raw = on_ground(0.0, &stand);
                    let mut cut = cut(&raw, wood, &grain);
                    if let Some(w) = window {
                        cut = boolean(&cut, &[w], Bool::Difference).unwrap();
                    }
                    let of = format!("a cabin {wide} wide in {}, {eaves}", wood.wall);
                    assert_eq!(wrong(&cut, wood, &grain), Vec::<String>::new(), "{of}");
                }
            }
        }
    }
}
