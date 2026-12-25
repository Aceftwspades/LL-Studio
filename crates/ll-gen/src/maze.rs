//! **Mazes** (PLAN M8, mazes/labyrinths): theta mazes, concentric rings of
//! cells round an open centre.
//!
//! - **Cells:** `rings` rings between the centre hole and the rim, each
//!   split into as many cells as keep them about square (a ring has the
//!   inner ring's count, or twice it once its cells grow twice as wide).
//! - **The frame:** a few walls that wander from the centre's ring out to
//!   the rim, about [`APART`] from each other, and that ring but for one
//!   gate. Each of them is held at both its ends. They part the maze into as
//!   many mazes, and one of those has the gate.
//! - **The other walls** grow from the frame and the rim, corner by corner,
//!   until every corner has one. They never close a loop, so there's one way
//!   between any two cells of a part (a perfect maze), and all the walls are
//!   one piece with the rim.
//! - **Nothing far out on one wall** (PLAN §6.3's neck rule): walls without
//!   a loop hang by the one they start with. So none goes farther from it
//!   than it can hold ([`FREE`], for a wall of the least width), or only by
//!   as much as it takes to reach every corner, and then it's as much wider
//!   ([`neck`]).
//! - **Cut clean:** walls are bands `wall` wide with round ends; the rings
//!   are spaced so a passage (a ring's width less a wall) is at least
//!   `min_gap` and half a wall more, and a cell's arc at least a ring's
//!   width. The inner ring has few enough cells for a gate of `min_gap` from
//!   one of them to the open centre.

use ll_core::geom::Point;
use ll_core::hold::{FREE, neck};
use ll_core::ops::{Bool, OpError, Shape, boolean};
use ll_model::rng::Rng;

/// How far apart the walls are that run from the rim to the centre's ring,
/// half way out: what hangs from one needn't reach much farther than a wall
/// can hold.
const APART: f64 = 2.4 * FREE;

/// A theta maze.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The maze's outer radius (the rim's inner edge), µm.
    pub radius: i32,
    /// The open centre's radius, µm.
    pub centre: i32,
    /// Rings of cells.
    pub rings: u32,
    /// Wall width, µm.
    pub wall: i32,
    /// The narrowest wall the wood takes, µm: what a wall holds goes by it.
    pub least: i32,
    /// The carving's seed.
    pub seed: u64,
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

/// Points round (x, y), `r` from it: half a turn from angle `from` on.
fn end(x: f64, y: f64, r: f64, from: f64) -> impl Iterator<Item = Point> {
    let n = crate::sides::of_arc(r, core::f64::consts::PI);
    (0..=n).map(move |k| {
        let a = from + core::f64::consts::PI * f64::from(k) / f64::from(n);
        pt(x + r * libm::cos(a), y + r * libm::sin(a))
    })
}

/// A band `w` wide along the arc of radius `r` from angle `a0` to `a1`,
/// with round ends.
fn arc_band(r: f64, a0: f64, a1: f64, w: f64) -> Shape {
    let h = w / 2.0;
    let n = crate::sides::of_arc(r + h, a1 - a0);
    let along = |rr: f64| {
        (1..n).map(move |k| {
            let a = a0 + (a1 - a0) * f64::from(k) / f64::from(n);
            pt(rr * libm::cos(a), rr * libm::sin(a))
        })
    };
    let round = |a: f64, from: f64| end(r * libm::cos(a), r * libm::sin(a), h, from);
    let mut ring: Vec<Point> = along(r + h).collect();
    ring.extend(round(a1, a1));
    ring.extend(along(r - h).rev());
    ring.extend(round(a0, a0 + core::f64::consts::PI));
    vec![ring]
}

/// A band `w` wide along the ray at angle `a` from radius `r0` to `r1`,
/// with round ends.
fn ray_band(a: f64, r0: f64, r1: f64, w: f64) -> Shape {
    let h = w / 2.0;
    let (c, s) = (libm::cos(a), libm::sin(a));
    let side = core::f64::consts::FRAC_PI_2;
    let mut ring: Vec<Point> = end(r1 * c, r1 * s, h, a - side).collect();
    ring.extend(end(r0 * c, r0 * s, h, a + side));
    vec![ring]
}

/// The cells per ring, innermost first, for rings `width` apart from
/// radius `centre`: each the inner count, or twice it once its cells would
/// be twice a ring's width along the arc.
fn counts(spec: &Spec, width: f64, min_gap: i32) -> Vec<u32> {
    // The most cells with a gate wide enough between two walls' round ends.
    let across = f64::from(spec.wall + min_gap) / f64::from(2 * spec.centre);
    let gates = (core::f64::consts::PI / libm::asin(across.min(1.0))).floor();
    let mut out = Vec::new();
    let mut n = 0_u32;
    for k in 0..spec.rings {
        let r_mid = f64::from(spec.centre) + width * (f64::from(k) + 0.5);
        let around = core::f64::consts::TAU * r_mid;
        if n == 0 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a handful"
            )]
            let first = (around / width).floor().max(4.0).min(gates).max(3.0) as u32;
            n = first;
        } else if around / f64::from(n) >= 2.0 * width {
            n *= 2;
        }
        out.push(n);
    }
    out
}

/// The places the walls run between: the corners of the cells, ring by ring
/// from the centre's edge out to the rim's.
struct Corners {
    /// Cells per ring. A ring has as many corners on its inner side, and the
    /// rim as many as the last ring.
    n: Vec<u32>,
    /// Where each ring's corners start among them all.
    first: Vec<usize>,
    /// The centre's radius, and how far apart the rings are.
    centre: f64,
    pitch: f64,
}

impl Corners {
    fn new(n: Vec<u32>, centre: f64, pitch: f64) -> Self {
        let mut first = vec![0];
        for c in &n {
            first.push(first.last().copied().unwrap_or(0) + *c as usize);
        }
        Self {
            n,
            first,
            centre,
            pitch,
        }
    }

    /// The rim's place among the rings.
    fn rim(&self) -> usize {
        self.n.len()
    }

    /// How many corners ring `k` has.
    fn on(&self, k: usize) -> u32 {
        self.n[k.min(self.n.len() - 1)]
    }

    fn count(&self) -> usize {
        self.first[self.rim()] + self.on(self.rim()) as usize
    }

    fn id(&self, k: usize, j: u32) -> usize {
        self.first[k] + (j % self.on(k)) as usize
    }

    /// A corner's ring, and its number on it.
    fn of(&self, id: usize) -> (usize, u32) {
        let k = self.first.partition_point(|f| *f <= id) - 1;
        (k, u32::try_from(id - self.first[k]).unwrap_or(0))
    }

    #[expect(clippy::cast_precision_loss, reason = "a few rings")]
    fn radius(&self, k: usize) -> f64 {
        self.centre + self.pitch * k as f64
    }

    fn angle(&self, k: usize, j: u32) -> f64 {
        core::f64::consts::TAU * f64::from(j) / f64::from(self.on(k))
    }

    fn place(&self, id: usize) -> (f64, f64) {
        let (k, j) = self.of(id);
        let (r, a) = (self.radius(k), self.angle(k, j));
        (r * libm::cos(a), r * libm::sin(a))
    }

    /// The corners a wall may run to from this one: round its ring either
    /// way (the rim has walls enough), out, and in.
    fn beside(&self, id: usize) -> Vec<usize> {
        let (k, j) = self.of(id);
        let mut out = Vec::with_capacity(4);
        if k < self.rim() {
            let n = self.on(k);
            out.push(self.id(k, j + 1));
            out.push(self.id(k, j + n - 1));
            out.push(self.id(k + 1, j * (self.on(k + 1) / n)));
        }
        if k > 0 {
            let by = self.on(k) / self.on(k - 1);
            if j.is_multiple_of(by) {
                out.push(self.id(k - 1, j / by));
            }
        }
        out
    }

    /// The widest the wall between two corners may be: two as wide, a ring
    /// or a cell apart, leave a passage of `min_gap`.
    fn room(&self, a: usize, b: usize, min_gap: f64) -> f64 {
        let k = self.of(a).0.min(self.of(b).0);
        let half = core::f64::consts::PI / f64::from(self.on(k));
        let cell = 2.0 * self.radius(k) * libm::sin(half);
        self.pitch.min(cell) - min_gap
    }

    /// The wall `wide` between two corners, each with how far short of it
    /// the wall's round end is centred.
    fn wall(&self, a: (usize, f64), b: (usize, f64), wide: f64) -> Shape {
        let ((k, i), (l, j)) = (self.of(a.0), self.of(b.0));
        // From the inner one out, and from the earlier one on round a ring.
        let first = k < l || k == l && (i + 1) % self.on(k) == j;
        let ((k, i), (l, _), from, to) = if first {
            ((k, i), (l, j), a.1, b.1)
        } else {
            ((l, j), (k, i), b.1, a.1)
        };
        let (r, angle) = (self.radius(k), self.angle(k, i));
        if k == l {
            let step = core::f64::consts::TAU / f64::from(self.on(k));
            arc_band(r, angle + from / r, angle + step - to / r, wide)
        } else {
            ray_band(angle, r + from, self.radius(l) - to, wide)
        }
    }
}

/// The walls of a maze.
struct Walls {
    /// What each corner hangs from: another, or itself where it's part of
    /// the frame.
    up: Vec<usize>,
    /// The corners that hang from another, each after that one.
    order: Vec<usize>,
    /// The frame's own walls.
    frame: Vec<(usize, usize)>,
}

const NONE: usize = usize::MAX;

/// A number below `n`.
fn any(rng: &mut Rng, n: usize) -> usize {
    #[expect(clippy::cast_possible_truncation, reason = "below a small number")]
    let k = rng.below(n as u64) as usize;
    k
}

impl Walls {
    /// The frame: `ways` walls that wander from the centre's ring out to the
    /// rim, each in its own part of the round, and that ring but for its
    /// gate.
    fn frame(at: &Corners, ways: u32, rng: &mut Rng) -> Self {
        let n = at.on(0);
        let mut up = vec![NONE; at.count()];
        let mut frame = Vec::new();
        for j in 0..at.on(at.rim()) {
            let id = at.id(at.rim(), j);
            up[id] = id;
        }
        let turn = u32::try_from(any(rng, n as usize)).unwrap_or(0);
        // Where the walls start, in corners of the innermost ring: each has
        // the round to itself half way to the next.
        let start = |i: u32| i64::from(turn + i * n / ways);
        for i in 0..ways {
            let own = start(i);
            let before = if i == 0 {
                start(ways - 1) - i64::from(n)
            } else {
                start(i - 1)
            };
            let after = start(i + 1);
            let mut j = own;
            let id = |k: usize, j: i64| {
                let j = j.rem_euclid(i64::from(at.on(k)));
                at.id(k, u32::try_from(j).unwrap_or(0))
            };
            up[id(0, j)] = id(0, j);
            for k in 0..at.rim() {
                if k > 0 {
                    // Aside by a corner or two: in halves of a corner, at
                    // least one away from the end of its part.
                    let m = i64::from(at.on(k) / n);
                    let (lo, hi) = ((before + own) * m + 1, (own + after) * m - 1);
                    let to = j + i64::try_from(any(rng, 5)).unwrap_or(2) - 2;
                    let to = to.clamp((lo + 1).div_euclid(2), hi.div_euclid(2));
                    while j != to {
                        let next = j + (to - j).signum();
                        frame.push((id(k, j), id(k, next)));
                        j = next;
                        up[id(k, j)] = id(k, j);
                    }
                }
                let out = j * i64::from(at.on(k + 1) / at.on(k));
                frame.push((id(k, j), id(k + 1, out)));
                j = out;
                if k + 1 < at.rim() {
                    up[id(k + 1, j)] = id(k + 1, j);
                }
            }
        }
        // The centre's ring. What's between its gate and the next of the
        // walls hangs from that one.
        let gate = u32::try_from(any(rng, n as usize)).unwrap_or(0);
        let mut order = Vec::new();
        for (from, step) in [(gate, n - 1), (gate + 1, 1)] {
            let mut tail = Vec::new();
            let mut j = from % n;
            while up[at.id(0, j)] == NONE {
                let next = (j + step) % n;
                tail.push((at.id(0, j), at.id(0, next)));
                j = next;
            }
            for (a, b) in tail.into_iter().rev() {
                up[a] = b;
                order.push(a);
            }
        }
        for j in 0..n {
            let (a, b) = (at.id(0, j), at.id(0, j + 1));
            if up[a] == NONE {
                up[a] = a;
            }
            if j != gate && up[a] != b && up[b] != a {
                frame.push((a, b));
            }
        }
        Self { up, order, frame }
    }

    /// Walls from the frame on, until every corner has one: each new one
    /// runs from a corner that has one to a corner that hasn't, so they
    /// never close a loop. Mostly the newest goes on, and now and then
    /// another, so they wind and they fork (four meet in a corner only where
    /// it can't be helped). None goes farther than it may from anything it
    /// hangs by; that's as far as `free`, or as little more as reaches them
    /// all.
    fn grow(&mut self, at: &Corners, free: f64, rng: &mut Rng) {
        let place: Vec<(f64, f64)> = (0..at.count()).map(|id| at.place(id)).collect();
        let mut meet = vec![0_u32; at.count()];
        for (a, b) in &self.frame {
            meet[*a] += 1;
            meet[*b] += 1;
        }
        for a in &self.order {
            meet[*a] += 1;
            meet[self.up[*a]] += 1;
        }
        // How far and how many to a corner: what's asked first is what's
        // wanted, and the rest is for what that leaves.
        let farther = (0_u32..).map(|k| 1.0 + 0.15 * f64::from(k));
        let steps = [(1.0, 3), (1.15, 3), (1.3, 3)].into_iter();
        for (by, most) in steps.chain(farther.map(|by| (by, 4))) {
            if !self.up.contains(&NONE) {
                break;
            }
            let may = by * free;
            let mut tips: Vec<usize> = (0..at.count())
                .filter(|id| self.up[*id] != NONE && meet[*id] < most)
                .collect();
            rng.shuffle(&mut tips);
            while !tips.is_empty() {
                let t = if any(rng, 8) > 0 {
                    tips.len() - 1
                } else {
                    any(rng, tips.len())
                };
                let from = tips[t];
                if meet[from] >= most {
                    tips.remove(t);
                    continue;
                }
                let fits = |to: &usize| {
                    self.up[*to] == NONE
                        && self
                            .holding(from)
                            .all(|a| apart(place[a], place[*to]) <= may)
                };
                let open: Vec<usize> = at.beside(from).into_iter().filter(fits).collect();
                if open.is_empty() {
                    tips.remove(t);
                    continue;
                }
                let to = open[any(rng, open.len())];
                self.up[to] = from;
                meet[to] += 1;
                meet[from] += 1;
                self.order.push(to);
                tips.push(to);
            }
        }
    }

    /// A corner, what it hangs from, what that does, and so on to the frame.
    fn holding(&self, id: usize) -> impl Iterator<Item = usize> {
        core::iter::successors(Some(id), |a| (self.up[*a] != *a).then(|| self.up[*a]))
    }

    /// How wide the wall is from each corner to what it hangs from: `wall`
    /// where nothing reaches farther than `free` from there, else as wide as
    /// that asks for ([`neck`]); never narrower than one farther out, and
    /// the same from fork to fork.
    fn wide(&self, at: &Corners, (wall, least): (f64, f64), free: f64) -> Vec<f64> {
        let place: Vec<(f64, f64)> = (0..at.count()).map(|id| at.place(id)).collect();
        let mut wide = vec![wall; at.count()];
        for &far in &self.order {
            for a in self.holding(far) {
                let reach = apart(place[self.up[a]], place[far]);
                if reach > free {
                    wide[a] = wide[a].max(neck(reach, least));
                }
            }
        }
        let mut on = vec![0_u32; at.count()];
        for &a in self.order.iter().rev() {
            let up = self.up[a];
            wide[up] = wide[up].max(wide[a]);
            on[up] += 1;
        }
        for &a in &self.order {
            let up = self.up[a];
            if self.up[up] != up && on[up] == 1 {
                wide[a] = wide[up];
            }
        }
        wide
    }
}

fn apart(p: (f64, f64), q: (f64, f64)) -> f64 {
    libm::hypot(p.0 - q.0, p.1 - q.1)
}

/// The holes a theta maze cuts in its window: the passages of each of its
/// parts, one of them with the open centre.
///
/// # Errors
/// Rings too close for a passage and a wall, or a geometry failure.
pub fn holes(spec: &Spec, min_gap: i32) -> Result<Vec<Shape>, String> {
    let geometry = |e: OpError| e.to_string();
    let pitch = f64::from(spec.radius - spec.centre) / f64::from(spec.rings.max(1));
    let (wall, gap) = (f64::from(spec.wall), f64::from(min_gap));
    if spec.rings == 0 || pitch < wall + gap + wall / 2.0 || spec.centre <= 0 {
        return Err("the maze's rings are too close for a passage and a wall: fewer rings or a larger piece".to_owned());
    }
    let n = counts(spec, pitch, min_gap);
    let round = core::f64::consts::PI * f64::from(spec.radius + spec.centre);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a handful"
    )]
    let ways = ((round / APART) as u32).min(n[0] / 2).max(2);
    let at = Corners::new(n, f64::from(spec.centre), pitch);
    let least = f64::from(spec.least.min(spec.wall));
    // What a wall holds.
    let free = FREE * (wall / least);
    let mut rng = Rng::new(spec.seed);
    let mut maze = Walls::frame(&at, ways, &mut rng);
    maze.grow(&at, free, &mut rng);
    let wide = maze.wide(&at, (wall, least), free);
    let mut walls: Vec<Shape> = Vec::new();
    for (a, b) in &maze.frame {
        walls.push(at.wall((*a, 0.0), (*b, 0.0), wall));
    }
    // The widest of the walls at each corner but for the one it hangs by.
    let mut widest: Vec<f64> = (0..at.count())
        .map(|a| if maze.up[a] == a { wall } else { 0.0 })
        .collect();
    for &a in maze.order.iter().rev() {
        let up = maze.up[a];
        let w = wide[a].min(at.room(a, up, gap)).max(wall);
        // Its round ends would stick out behind the narrower walls it runs
        // from and into; a loose end is as round as it's wide.
        let past = |on: f64| (w - on).max(0.0) / 2.0;
        let end = if widest[a] > 0.0 {
            past(widest[a])
        } else {
            0.0
        };
        let start = if maze.up[up] == up { past(wall) } else { 0.0 };
        walls.push(at.wall((a, end), (up, start), w));
        widest[up] = widest[up].max(w);
    }
    // The outer wall: the rim's inner edge.
    let (r, half) = (at.radius(at.rim()), core::f64::consts::PI);
    walls.push(arc_band(r, 0.0, half, wall));
    walls.push(arc_band(r, half, 2.0 * half, wall));
    let walls = boolean(&walls, &[], Bool::Union).map_err(geometry)?;
    // Closed by a hair: where a band's chord meets another band's side the
    // union leaves voids of a few dozen µm², which aren't passages.
    let walls = ll_core::ops::offset(
        &ll_core::ops::offset(&walls, 50, 10).map_err(geometry)?,
        -50,
        10,
    )
    .map_err(geometry)?;
    // To the outer wall's centre line: its outer half is the rim's.
    let window = crate::tidy::circle(f64::from(spec.radius));
    boolean(&[window], &walls, Bool::Difference).map_err(geometry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::hold::Hold;

    /// The wood round a maze's holes, with a rim `rim` wide.
    fn wood(spec: &Spec, holes: &[Shape], rim: i32) -> Vec<Shape> {
        let disc = crate::tidy::circle(f64::from(spec.radius + rim));
        boolean(&[disc], holes, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}"))
    }

    #[test]
    fn a_theta_maze_is_in_parts_and_one_of_them_has_the_centre() {
        let spec = Spec {
            radius: 80_000,
            centre: 12_000,
            rings: 8,
            wall: 2_500,
            least: 2_500,
            seed: 3,
        };
        for seed in 0..20 {
            let spec = Spec { seed, ..spec };
            let h = holes(&spec, 2_500).unwrap_or_else(|e| unreachable!("{e}"));
            // Three walls run from the rim to the centre's ring: three parts,
            // each of them one passage round walls that hang together.
            assert_eq!(h.len(), 3, "{seed}");
            assert!(h.iter().all(|s| s.len() == 1), "{seed}: a loose wall");
            let middle = [crate::tidy::circle(1_000.0)];
            let open = |s: &&Shape| {
                boolean(&middle, &[(*s).clone()], Bool::Intersect).is_ok_and(|m| !m.is_empty())
            };
            assert_eq!(h.iter().filter(open).count(), 1, "{seed}");
            assert_eq!(wood(&spec, &h, 15_000).len(), 1, "{seed}");
        }
        // Too many rings for the room is said.
        assert!(holes(&Spec { rings: 40, ..spec }, 2_500).is_err());
        // The counts double outward.
        let c = counts(&spec, 8_500.0, 2_500);
        assert!(
            c.windows(2).all(|w| w[1] == w[0] || w[1] == 2 * w[0]),
            "{c:?}"
        );
    }

    #[test]
    fn nothing_in_a_maze_hangs_by_one_wall_too_far_out() {
        // The finest and the coarsest maze of the smallest and the biggest
        // pieces, and some between: ply, walnut and oak.
        for (least, gap) in [(2_500, 2_500), (3_500, 2_500), (4_700, 2_800)] {
            for (radius, centre) in [(42_000, 7_200), (92_000, 13_200), (127_000, 17_400)] {
                let room = radius - centre;
                let finest = room / (least * 3 / 2 + gap + 1_000);
                for rings in [2, finest / 2, finest] {
                    for (seed, wall) in [(1, least), (2, least), (3, least * 3 / 2)] {
                        let spec = Spec {
                            radius,
                            centre,
                            rings: u32::try_from(rings.max(2)).unwrap_or(2),
                            wall,
                            least,
                            seed,
                        };
                        // Bolder walls take fewer rings.
                        let Ok(h) = holes(&spec, gap) else {
                            assert!(wall > least, "{spec:?}");
                            continue;
                        };
                        let sheet = [vec![
                            crate::tidy::circle(f64::from(radius + 18_000)).remove(0),
                        ]];
                        let mut hangs = Hold::new(&sheet, &h, &[], least)
                            .unwrap_or_else(|| unreachable!("{spec:?}"))
                            .hanging();
                        // The map may take a wall for a fifth of the least
                        // one narrower than it is.
                        let holds = |w: f64| FREE * (w / f64::from(least) + 0.2);
                        hangs.retain(|h| h.reach > holds(h.width));
                        assert_eq!(hangs, [], "{spec:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_maze_has_a_gate_to_its_centre() {
        // Ply, walnut and oak: the wall and the gap each needs.
        for (wall, gap) in [(2_500, 2_500), (3_500, 2_500), (4_700, 2_800)] {
            for radius in [27_000, 30_750, 42_000] {
                for seed in 0..12 {
                    let spec = Spec {
                        radius,
                        centre: 6_000,
                        rings: 2,
                        wall,
                        least: wall,
                        seed,
                    };
                    let h = holes(&spec, gap).unwrap_or_else(|e| unreachable!("{e}"));
                    let narrow = ll_core::validate::min_gap(&wood(&spec, &h, 18_000), gap, 10)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                    assert_eq!(narrow, [], "{spec:?}");
                }
            }
        }
    }
}
