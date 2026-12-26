//! A shape expression ([`crate::sdf`]) made ready to sample: its constants
//! worked out once, and cut down, for a small disc of the piece, to the
//! parts that can matter in it.
//!
//! - **Why:** a folk motif is a hundred leaves and dots, and a point of the
//!   piece is near one or two of them. Working all of them out for every
//!   point took most of the time such a piece took.
//! - **Cut down:** a distance changes by at most 1 µm for every µm moved (a
//!   field or a twist by its own bound), so what a part gives at a disc's
//!   centre bounds it all over the disc. In a union, a part farther off than
//!   another all over the disc never counts there; in an intersection it's
//!   the other way about; a repeat comes down to its copies near the disc.
//! - **The same answer:** inside its disc a cut-down expression gives what
//!   the whole one gives, to the last few bits.
//! - **Level by level:** [`Sampled`] halves the window again and again, each
//!   part of it working from the expression its half was cut down to, and
//!   stops where the bounds say the level can't pass. Only the squares it
//!   may pass through are sampled finely, each with its own few parts.
//!
//! Lengths are µm; an expression's y runs up, the piece's down.

use crate::field::Grid;
use crate::room::Room;
use crate::sdf::Node;

type P = (f64, f64);

/// A repeat's copies are spelled out, for a disc, when there are no more
/// than this many of them near it.
const COPIES: usize = 9;

/// Room for rounding when bounds are compared, µm.
const SLACK: f64 = 1e-6;

/// The most a field's value changes per µm (a distance's changes by 1).
const FIELD: f64 = 2.0;

fn len(p: P) -> f64 {
    (p.0 * p.0 + p.1 * p.1).sqrt()
}

/// The polynomial smooth minimum over k (Quílez).
fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// How a placed part sees a point: turned (or mirrored), then moved.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Motion {
    x: P,
    y: P,
    by: P,
}

impl Motion {
    const STILL: Self = Self {
        x: (1.0, 0.0),
        y: (0.0, 1.0),
        by: (0.0, 0.0),
    };

    /// What sees a part turned by an angle of this cosine and sine.
    fn turned((c, s): P) -> Self {
        Self {
            x: (c, s),
            y: (-s, c),
            by: (0.0, 0.0),
        }
    }

    fn see(&self, p: P) -> P {
        (
            self.x.0 * p.0 + self.x.1 * p.1 + self.by.0,
            self.y.0 * p.0 + self.y.1 * p.1 + self.by.1,
        )
    }

    /// `self`, then `inner`.
    fn then(&self, inner: &Self) -> Self {
        let row = |r: P| {
            (
                r.0 * self.x.0 + r.1 * self.y.0,
                r.0 * self.x.1 + r.1 * self.y.1,
            )
        };
        Self {
            x: row(inner.x),
            y: row(inner.y),
            by: inner.see(self.by),
        }
    }
}

/// A part of an expression, ready to sample.
#[derive(Clone, Debug)]
pub(crate) enum Part {
    /// A disc of this radius.
    Circle(f64),
    /// A box: half its sides less the corner radius, and that radius.
    Box(P, f64),
    /// A regular polygon: the angle a side takes, how far off it is and half
    /// its length.
    Polygon { side: f64, off: f64, half: f64 },
    /// A star: half a point's angle, its tip, the way from there to the
    /// notch and that squared.
    Star {
        half: f64,
        tip: f64,
        edge: P,
        edge2: f64,
    },
    /// A capsule: one end, the way to the other, that squared, and half its
    /// width.
    Line {
        from: P,
        edge: P,
        edge2: f64,
        half: f64,
    },
    /// The least of these.
    Union(Vec<Part>),
    /// The greatest of these.
    Intersect(Vec<Part>),
    /// All but this.
    Not(Box<Part>),
    /// The least of these, blended over k.
    Smooth(f64, Vec<Part>),
    /// The outline as a band, half as wide as this either side.
    Ring(f64, Box<Part>),
    /// A part turned and moved.
    Placed(Motion, Box<Part>),
    /// A part repeated round the centre: the angle between copies, each
    /// copy's cosine and sine, and the part's steepness.
    Polar {
        sector: f64,
        turns: Vec<P>,
        part: Box<Part>,
        steep: f64,
    },
    /// A part repeated on a lattice, and the part's steepness.
    Grid {
        step: P,
        part: Box<Part>,
        steep: f64,
    },
    /// Turned this much more for every µm out, radians.
    Twist(f64, Box<Part>),
    /// Waves from these sources: 2π over the wavelength, and the height
    /// that makes it about a distance.
    Waves {
        from: Vec<P>,
        turn: f64,
        height: f64,
    },
    /// A plate's two modes (times π), its half-width and height likewise.
    Chladni { modes: P, plate: f64, height: f64 },
    /// A filled Julia set: c, and µm a unit of the plane.
    Julia(P, f64),
}

/// `part` as `m` sees it.
fn placed(m: Motion, part: Part) -> Part {
    match part {
        Part::Placed(inner, part) => Part::Placed(m.then(&inner), part),
        part => Part::Placed(m, Box::new(part)),
    }
}

/// Cosine and sine of each of `n` turns that go once round.
fn turns(n: u32) -> Vec<P> {
    (0..n)
        .map(|k| {
            let t = core::f64::consts::TAU * f64::from(k) / f64::from(n);
            (libm::cos(t), libm::sin(t))
        })
        .collect()
}

impl Part {
    /// `node` in a piece's window.
    pub(crate) fn of(node: &Node, room: &Room) -> Self {
        Self::scaled(node, room, 1.0)
    }

    /// The same `s` times its size.
    fn scaled(node: &Node, room: &Room, s: f64) -> Self {
        let r_max = room.reach;
        let of = |n: &Node| Self::scaled(n, room, s);
        let all = |v: &[Node]| v.iter().map(of).collect::<Vec<_>>();
        let pi = core::f64::consts::PI;
        match node {
            Node::Circle(r) => Self::Circle(r * s),
            Node::Box(w, h, r) => Self::Box((s * (w / 2.0 - r), s * (h / 2.0 - r)), s * r),
            Node::Polygon(n, r) => {
                let side = 2.0 * pi / f64::from(*n);
                Self::Polygon {
                    side,
                    off: s * r * libm::cos(side / 2.0),
                    half: s * r * libm::sin(side / 2.0),
                }
            }
            Node::Star(n, ro, ri) => {
                let half = pi / f64::from(*n);
                let tip = s * ro;
                let edge = (s * ri * libm::cos(half) - tip, s * ri * libm::sin(half));
                Self::Star {
                    half,
                    tip,
                    edge,
                    edge2: edge.0 * edge.0 + edge.1 * edge.1,
                }
            }
            Node::Line(a, b, w) => {
                let edge = (s * (b.0 - a.0), s * (b.1 - a.1));
                Self::Line {
                    from: (s * a.0, s * a.1),
                    edge,
                    edge2: edge.0 * edge.0 + edge.1 * edge.1,
                    half: s * w / 2.0,
                }
            }
            Node::Union(v) => Self::Union(all(v)),
            Node::Intersect(v) => Self::Intersect(all(v)),
            Node::Subtract(a, b) => Self::Intersect(vec![of(a), Self::Not(Box::new(of(b)))]),
            Node::Smooth(k, v) => Self::Smooth(s * k, all(v)),
            Node::Ring(w, a) => Self::Ring(s * w / 2.0, Box::new(of(a))),
            Node::Move(x, y, a) => {
                let m = Motion {
                    by: (-s * x, -s * y),
                    ..Motion::STILL
                };
                placed(m, of(a))
            }
            Node::Turn(t, a) => placed(Motion::turned((libm::cos(*t), libm::sin(*t))), of(a)),
            Node::Scale(k, a) => Self::scaled(a, room, s * k),
            Node::Fit(r, a) => {
                let (x, y) = room.at;
                // The expression's y is up the piece.
                let to = Motion {
                    by: (-x, y),
                    ..Motion::STILL
                };
                let a = Self::scaled(a, room, s * room.r / r);
                if room.at == (0.0, 0.0) {
                    a
                } else {
                    placed(to, a)
                }
            }
            Node::Mirror(a) => {
                let flip = Motion {
                    x: (-1.0, 0.0),
                    ..Motion::STILL
                };
                Self::Union(vec![of(a), placed(flip, of(a))])
            }
            // Three copies or fewer are all each other's neighbours.
            Node::Polar(n, a) if *n <= 3 => Self::Union(
                turns(*n)
                    .into_iter()
                    .map(|t| placed(Motion::turned(t), of(a)))
                    .collect(),
            ),
            Node::Polar(n, a) => {
                let part = of(a);
                Self::Polar {
                    sector: 2.0 * pi / f64::from(*n),
                    turns: turns(*n),
                    steep: part.steepness(r_max),
                    part: Box::new(part),
                }
            }
            Node::Grid(dx, dy, a) => {
                let part = of(a);
                let step = (s * dx, s * dy);
                Self::Grid {
                    step,
                    steep: part.steepness(1.5 * len(step)),
                    part: Box::new(part),
                }
            }
            Node::Twist(k, a) => Self::Twist(k / s, Box::new(of(a))),
            Node::Waves(k, spread, lambda) => {
                let r = if *k == 1 { 0.0 } else { s * spread };
                let from = (0..*k)
                    .map(|i| {
                        let a = pi / 2.0 + 2.0 * pi * f64::from(i) / f64::from(*k);
                        (r * libm::cos(a), r * libm::sin(a))
                    })
                    .collect();
                Self::Waves {
                    from,
                    turn: 2.0 * pi / (s * lambda),
                    // Negative on the crests (so they're the inside), about a
                    // distance near the zero level.
                    height: -s * lambda / (2.0 * pi * f64::from(*k)),
                }
            }
            Node::Chladni(n, m) => {
                let plate = s * r_max.max(1.0);
                Self::Chladni {
                    modes: (f64::from(*n) * pi, f64::from(*m) * pi),
                    plate,
                    height: 2.0 * plate / (pi * f64::from((*n).max(*m))),
                }
            }
            Node::Julia(c, size) => Self::Julia(*c, s * size),
        }
    }

    /// The most the value can change per µm, for points at most `reach` µm
    /// from the part's own centre.
    fn steepness(&self, reach: f64) -> f64 {
        let most = |v: &[Self]| v.iter().map(|p| p.steepness(reach)).fold(1.0, f64::max);
        match self {
            Self::Circle(_)
            | Self::Box(..)
            | Self::Polygon { .. }
            | Self::Star { .. }
            | Self::Line { .. } => 1.0,
            Self::Union(v) | Self::Intersect(v) | Self::Smooth(_, v) => most(v),
            Self::Not(a) | Self::Ring(_, a) => a.steepness(reach),
            Self::Placed(m, a) => a.steepness(reach + len(m.by)),
            Self::Polar { steep, .. } | Self::Grid { steep, .. } => *steep,
            Self::Twist(k, a) => a.steepness(reach) * twisted(*k, reach),
            Self::Waves { .. } | Self::Chladni { .. } | Self::Julia(..) => FIELD,
        }
    }

    /// The value at `p` (y up): negative inside.
    pub(crate) fn eval(&self, p: P) -> f64 {
        match self {
            Self::Circle(r) => len(p) - r,
            Self::Box((w, h), r) => {
                let q = (p.0.abs() - w, p.1.abs() - h);
                len((q.0.max(0.0), q.1.max(0.0))) + q.0.max(q.1).min(0.0) - r
            }
            Self::Polygon { side, off, half } => {
                // Folded into one side's sector: the distance to that side.
                let a = libm::atan2(p.1, p.0).rem_euclid(*side) - side / 2.0;
                let d = len(p);
                let (x, y) = (d * libm::cos(a), d * libm::sin(a));
                if x <= *off {
                    x - off
                } else {
                    len((x - off, y - y.clamp(-half, *half)))
                }
            }
            Self::Star {
                half,
                tip,
                edge,
                edge2,
            } => {
                // Folded into half a point's sector: the distance to the edge
                // from the tip to the notch.
                let a = libm::atan2(p.1, p.0).rem_euclid(2.0 * half);
                let a = if a > *half { 2.0 * half - a } else { a };
                let d = len(p);
                let w = (d * libm::cos(a) - tip, d * libm::sin(a));
                let t = ((w.0 * edge.0 + w.1 * edge.1) / edge2).clamp(0.0, 1.0);
                let off = len((w.0 - t * edge.0, w.1 - t * edge.1));
                // Inside when on the centre's side of the edge.
                if edge.0 * w.1 - edge.1 * w.0 > 0.0 {
                    -off
                } else {
                    off
                }
            }
            Self::Line {
                from,
                edge,
                edge2,
                half,
            } => {
                let v = (p.0 - from.0, p.1 - from.1);
                let t = if *edge2 > 0.0 {
                    ((v.0 * edge.0 + v.1 * edge.1) / edge2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                len((v.0 - t * edge.0, v.1 - t * edge.1)) - half
            }
            Self::Union(v) => v.iter().map(|n| n.eval(p)).fold(f64::MAX, f64::min),
            Self::Intersect(v) => v.iter().map(|n| n.eval(p)).fold(f64::MIN, f64::max),
            Self::Not(a) => -a.eval(p),
            Self::Smooth(k, v) => {
                let mut it = v.iter().map(|n| n.eval(p));
                let first = it.next().unwrap_or(f64::MAX);
                it.fold(first, |acc, d| smin(acc, d, *k))
            }
            Self::Ring(half, a) => a.eval(p).abs() - half,
            Self::Placed(m, a) => a.eval(m.see(p)),
            // The repeats take the nearest copy and its neighbours, so a copy
            // reaching past its own sector or cell still unions exactly
            // (folding alone would crease where it crosses).
            Self::Polar {
                sector,
                turns,
                part,
                ..
            } => {
                let k = libm::round(libm::atan2(p.1, p.0) / sector);
                (-1..=1)
                    .map(|j| {
                        let m = Motion::turned(turns[copy(k, j, turns.len())]);
                        part.eval(m.see(p))
                    })
                    .fold(f64::MAX, f64::min)
            }
            Self::Grid { step, part, .. } => {
                let k = (libm::round(p.0 / step.0), libm::round(p.1 / step.1));
                let mut best = f64::MAX;
                for i in [-1.0, 0.0, 1.0] {
                    for j in [-1.0, 0.0, 1.0] {
                        let q = (p.0 - step.0 * (k.0 + i), p.1 - step.1 * (k.1 + j));
                        best = best.min(part.eval(q));
                    }
                }
                best
            }
            Self::Twist(k, a) => a.eval(twist(*k, p)),
            Self::Waves { from, turn, height } => {
                height
                    * from
                        .iter()
                        .map(|s| libm::cos(turn * len((p.0 - s.0, p.1 - s.1))))
                        .sum::<f64>()
            }
            Self::Chladni {
                modes: (n, m),
                plate,
                height,
            } => {
                let at = |v: f64| (v + plate) / (2.0 * plate);
                let (x, y) = (at(p.0), at(p.1));
                height * (libm::cos(n * x) * libm::cos(m * y) - libm::cos(m * x) * libm::cos(n * y))
            }
            Self::Julia(c, size) => {
                // ½·G/|∇G| estimates the distance to the set (to within a
                // factor of 2 near it); 0 in the set.
                let (g, slope) = crate::julia::potential((p.0 / size, p.1 / size), *c);
                if g <= 0.0 || slope <= 0.0 {
                    0.0
                } else {
                    0.5 * g / slope * size
                }
            }
        }
    }

    /// This, cut down to what matters within `r` of `q`, and the least and
    /// greatest it can be there.
    pub(crate) fn near(&self, q: P, r: f64) -> Near {
        let around = |steep: f64| {
            let v = self.eval(q);
            Near {
                part: self.clone(),
                lo: v - steep * r,
                hi: v + steep * r,
            }
        };
        match self {
            Self::Circle(_)
            | Self::Box(..)
            | Self::Polygon { .. }
            | Self::Star { .. }
            | Self::Line { .. } => around(1.0),
            Self::Waves { .. } | Self::Chladni { .. } | Self::Julia(..) => around(FIELD),
            Self::Union(_) => self.least_of(q, r),
            Self::Polar { steep, .. } | Self::Grid { steep, .. } => {
                if self.copies(q, r).is_some() {
                    self.least_of(q, r)
                } else {
                    around(*steep)
                }
            }
            Self::Intersect(v) => {
                let mut all: Vec<Near> = v.iter().map(|n| n.near(q, r)).collect();
                let lo = all.iter().map(|n| n.lo).fold(f64::MIN, f64::max);
                all.retain(|n| n.hi >= lo - SLACK);
                Near {
                    lo,
                    hi: all.iter().map(|n| n.hi).fold(f64::MIN, f64::max),
                    part: one_or(all, Self::Intersect),
                }
            }
            Self::Not(a) => {
                let n = a.near(q, r);
                Near {
                    part: Self::Not(Box::new(n.part)),
                    lo: -n.hi,
                    hi: -n.lo,
                }
            }
            Self::Smooth(k, v) => {
                let mut all: Vec<Near> = v.iter().map(|n| n.near(q, r)).collect();
                let hi = all.iter().map(|n| n.hi).fold(f64::MAX, f64::min);
                // A part blends with what's less than k nearer than it, and
                // that with what's nearer still; each blend takes at most
                // k/4 off. So the parts that count are those a chain of such
                // steps leads to from the least.
                #[expect(clippy::cast_precision_loss, reason = "a few parts")]
                let blends = 0.25 * k * all.len().saturating_sub(1) as f64;
                let mut reach = hi;
                loop {
                    let on = reach + k + blends + SLACK;
                    let next = all.iter().filter(|n| n.lo <= on);
                    let next = next.map(|n| n.hi).fold(hi, f64::max);
                    if next <= reach {
                        all.retain(|n| n.lo <= on);
                        break;
                    }
                    reach = next;
                }
                Near {
                    lo: all.iter().map(|n| n.lo).fold(f64::MAX, f64::min) - blends,
                    hi,
                    part: one_or(all, |v| Self::Smooth(*k, v)),
                }
            }
            Self::Ring(half, a) => {
                let n = a.near(q, r);
                let least = n.lo.max(-n.hi).max(0.0);
                Near {
                    part: Self::Ring(*half, Box::new(n.part)),
                    lo: least - half,
                    hi: n.hi.max(-n.lo) - half,
                }
            }
            Self::Placed(m, a) => {
                let n = a.near(m.see(q), r);
                Near {
                    part: placed(*m, n.part),
                    ..n
                }
            }
            Self::Twist(k, a) => {
                let n = a.near(twist(*k, q), r * twisted(*k, len(q) + r));
                Near {
                    part: Self::Twist(*k, Box::new(n.part)),
                    ..n
                }
            }
        }
    }

    /// [`Part::near`] of a union, or of a repeat with few copies near.
    fn least_of(&self, q: P, r: f64) -> Near {
        let mut all = Vec::new();
        self.gather(None, q, r, &mut all);
        let hi = all.iter().map(|n| n.hi).fold(f64::MAX, f64::min);
        all.retain(|n| n.lo <= hi + SLACK);
        Near {
            lo: all.iter().map(|n| n.lo).fold(f64::MAX, f64::min),
            hi,
            part: one_or(all, Self::Union),
        }
    }

    /// Every part this is the least of, near `q` as `m` (if it's placed)
    /// sees it, each placed by `m` and cut down: a union within a union, or a
    /// repeat with few copies near, is as good as its parts.
    fn gather(&self, m: Option<Motion>, q: P, r: f64, out: &mut Vec<Near>) {
        let seen = m.map_or(q, |m| m.see(q));
        let on = |inner: &Motion| Some(m.map_or(*inner, |m| m.then(inner)));
        match self {
            Self::Union(v) => {
                for n in v {
                    n.gather(m, q, r, out);
                }
                return;
            }
            Self::Placed(inner, a) => return a.gather(on(inner), q, r, out),
            Self::Polar { part, .. } | Self::Grid { part, .. } => {
                if let Some(copies) = self.copies(seen, r) {
                    for c in copies {
                        part.gather(on(&c), q, r, out);
                    }
                    return;
                }
            }
            _ => {}
        }
        let mut n = self.near(seen, r);
        if let Some(m) = m {
            n.part = placed(m, n.part);
        }
        out.push(n);
    }

    /// How a repeat's copies that count anywhere within `r` of `q` are
    /// placed, unless there are too many to spell out.
    fn copies(&self, q: P, r: f64) -> Option<Vec<Motion>> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few copies"
        )]
        let count = |lo: f64, hi: f64| ((hi - lo).max(0.0) as usize).saturating_add(1);
        match self {
            Self::Polar { sector, turns, .. } => {
                let n = turns.len();
                let d = len(q);
                if d <= r || n <= COPIES {
                    // All of them, if that's few.
                    return (n <= COPIES).then(|| {
                        let all = turns.iter().copied();
                        all.map(Motion::turned).collect()
                    });
                }
                let (at, wide) = (libm::atan2(q.1, q.0), libm::asin(r / d));
                let lo = libm::round((at - wide) / sector) - 1.0;
                let hi = libm::round((at + wide) / sector) + 1.0;
                let near = count(lo, hi);
                (near <= COPIES.min(n)).then(|| {
                    (0..near)
                        .filter_map(|j| i32::try_from(j).ok())
                        .map(|j| Motion::turned(turns[copy(lo, j, n)]))
                        .collect()
                })
            }
            Self::Grid { step, .. } => {
                let span = |at: f64, step: f64| {
                    let lo = libm::round((at - r) / step) - 1.0;
                    let hi = libm::round((at + r) / step) + 1.0;
                    (lo, count(lo, hi))
                };
                let ((x, nx), (y, ny)) = (span(q.0, step.0), span(q.1, step.1));
                // Three by three at the least: twice that is few enough.
                (nx.saturating_mul(ny) <= 2 * COPIES).then(|| {
                    let mut out = Vec::with_capacity(nx * ny);
                    let mut at = (x, y);
                    for _ in 0..ny {
                        at.0 = x;
                        for _ in 0..nx {
                            out.push(Motion {
                                by: (-step.0 * at.0, -step.1 * at.1),
                                ..Motion::STILL
                            });
                            at.0 += 1.0;
                        }
                        at.1 += 1.0;
                    }
                    out
                })
            }
            _ => None,
        }
    }
}

/// Where copy `k + j` of `n` round the centre is in their list.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the turns of a point round the centre"
)]
fn copy(k: f64, j: i32, n: usize) -> usize {
    let n = i64::try_from(n).unwrap_or(1).max(1);
    let at = (k as i64 + i64::from(j)).rem_euclid(n);
    usize::try_from(at).unwrap_or(0)
}

fn twist(k: f64, p: P) -> P {
    let t = -k * len(p);
    let (c, s) = (libm::cos(t), libm::sin(t));
    (c * p.0 - s * p.1, s * p.0 + c * p.1)
}

/// The most a twist by `k` stretches a step, at most `reach` from its centre.
fn twisted(k: f64, reach: f64) -> f64 {
    // A turn that grows as it goes out shears as well: 1 + k·r covers both.
    1.0 + k.abs() * reach
}

/// The only one of `all`, or what `many` makes of them.
fn one_or(mut all: Vec<Near>, many: impl FnOnce(Vec<Part>) -> Part) -> Part {
    if all.len() == 1
        && let Some(n) = all.pop()
    {
        return n.part;
    }
    many(all.into_iter().map(|n| n.part).collect())
}

/// An expression cut down to a disc, and the least and greatest it can be
/// there.
pub(crate) struct Near {
    pub(crate) part: Part,
    pub(crate) lo: f64,
    pub(crate) hi: f64,
}

/// Fine steps along a square's side.
const SQUARE: usize = 8;

/// An expression less a level, sampled over a round window, finely only
/// where its zero could pass.
pub(crate) struct Sampled {
    /// The samples: as a full grid's, but where the level can't pass only
    /// the side they're on is right.
    pub(crate) grid: Grid,
    level: f64,
    r_win: f64,
    /// The grid's corner, µm, and a square's side.
    from: f64,
    side: f64,
    /// Squares along each side of the grid.
    across: usize,
    /// Which of `parts` each square goes by.
    of: Vec<u32>,
    parts: Vec<Part>,
}

/// Squares `x` to `x + n`, `y` to `y + n`.
#[derive(Clone, Copy)]
struct Block {
    x: usize,
    y: usize,
    n: usize,
}

impl Sampled {
    /// `shape` ≤ `level` over the window of radius `r_win`, sampled every
    /// `step` µm; outside the window it's `f64::MAX`.
    pub(crate) fn new(shape: &Part, level: f64, r_win: f64, step: f64) -> Self {
        let edge = r_win + 2.0 * step;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a grid's count of squares, at least one"
        )]
        let across = (libm::ceil(2.0 * edge / (step * SQUARE as f64)) as usize).max(1);
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let side = step * SQUARE as f64;
        let mut s = Self {
            grid: Grid::outside((-edge, -edge), step, across * SQUARE),
            level,
            r_win,
            from: -edge,
            side,
            across,
            // The whole of it where nothing asks for a point.
            of: vec![0; across * across],
            parts: vec![shape.clone()],
        };
        let all = Block {
            x: 0,
            y: 0,
            n: across.next_power_of_two(),
        };
        s.fill(shape, all);
        s
    }

    /// The value at (x, y) on the piece, by the parts near it.
    pub(crate) fn at(&self, x: f64, y: f64) -> f64 {
        if x * x + y * y > self.r_win * self.r_win {
            return f64::MAX;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a square of the grid"
        )]
        let square =
            |v: f64| (((v - self.from) / self.side).max(0.0) as usize).min(self.across - 1);
        let of = self.of[square(y) * self.across + square(x)];
        self.parts[of as usize].eval((x, -y)) - self.level
    }

    fn fill(&mut self, shape: &Part, b: Block) {
        if b.x >= self.across || b.y >= self.across {
            return;
        }
        #[expect(clippy::cast_precision_loss, reason = "squares of the grid")]
        let at = |k: usize| self.from + k as f64 * self.side;
        #[expect(clippy::cast_precision_loss, reason = "squares of the grid")]
        let half = b.n as f64 * self.side / 2.0;
        let c = (at(b.x) + half, at(b.y) + half);
        // How near the centre the block comes, and how far from it it goes.
        let nearest = len(((c.0.abs() - half).max(0.0), (c.1.abs() - half).max(0.0)));
        let farthest = len((c.0.abs() + half, c.1.abs() + half));
        if nearest > self.r_win + 1.0 {
            // Outside the window all over, as the grid begins.
            return;
        }
        let near = shape.near((c.0, -c.1), half * core::f64::consts::SQRT_2);
        let out = near.lo > self.level + SLACK;
        let inside = near.hi < self.level - SLACK && farthest < self.r_win - 1.0;
        if out || inside {
            if inside {
                let end = |v: usize| (v + b.n).min(self.across) * SQUARE;
                self.grid
                    .inside((b.x * SQUARE, b.y * SQUARE), (end(b.x), end(b.y)));
            }
            self.goes_by(near.part, b);
        } else if b.n > 1 {
            let n = b.n / 2;
            for (x, y) in [(0, 0), (n, 0), (0, n), (n, n)] {
                let quarter = Block {
                    x: b.x + x,
                    y: b.y + y,
                    n,
                };
                self.fill(&near.part, quarter);
            }
        } else {
            let (level, r2) = (self.level, self.r_win * self.r_win);
            let part = &near.part;
            self.grid.set(
                (b.x * SQUARE, b.y * SQUARE),
                ((b.x + 1) * SQUARE, (b.y + 1) * SQUARE),
                |x, y| {
                    if x * x + y * y > r2 {
                        f64::MAX
                    } else {
                        part.eval((x, -y)) - level
                    }
                },
            );
            self.goes_by(near.part, b);
        }
    }

    /// The block's squares go by `part`.
    fn goes_by(&mut self, part: Part, b: Block) {
        let at = u32::try_from(self.parts.len()).unwrap_or(u32::MAX);
        self.parts.push(part);
        for y in b.y..(b.y + b.n).min(self.across) {
            for x in b.x..(b.x + b.n).min(self.across) {
                self.of[y * self.across + x] = at;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdf::parse;
    use ll_model::rng::Rng;

    /// Expressions with every kind of part, nested every which way.
    const SHAPES: [&str; 12] = [
        "union(circle(9), move(30, 4, box(12, 8, 2)), move(-20, 25, polygon(5, 9)), line(-40, -40, 30, -20, 3))",
        "polar(12, move(45, 0, star(5, 9, 4)))",
        "polar(5, move(30, 0, circle(25)))",
        "polar(2, move(30, 9, polygon(3, 12)))",
        "mirror(union(turn(30, move(20, 10, box(30, 6))), move(35, -20, circle(8))))",
        "subtract(circle(50), union(polar(16, move(38, 0, circle(5))), star(8, 20, 9)))",
        "smooth(6, polar(6, move(44, 0, star(5, 20, 9))), circle(24))",
        "smooth(8, circle(12), move(18, 0, circle(9)), move(40, 0, circle(9)), move(61, 3, circle(8)), move(-50, 0, circle(9)))",
        "ring(4, polar(24, turn(7, move(60, 0, circle(7)))))",
        "grid(17, 23, union(circle(4), polar(4, move(7, 0, circle(2)))))",
        "twist(8, polar(9, move(40, 0, box(30, 6))))",
        "intersect(circle(70), scale(1.4, ring(3, union(circle(20), waves(3, 30, 24)))))",
    ];

    #[test]
    fn cut_down_to_a_disc_it_reads_the_same_there() {
        let mut rng = Rng::new(5);
        let mut spared = (0_usize, 0_usize);
        for text in SHAPES.iter().copied().chain(
            crate::folk::NAMES
                .iter()
                .filter_map(|n| crate::folk::preset(n))
                .map(|p| &*p.expression().leak()),
        ) {
            let whole = Part::of(&parse(text).unwrap(), &Room::round(100_000.0));
            for k in 0..600 {
                let q = (
                    rng.range_f64(-100_000.0, 100_000.0),
                    rng.range_f64(-100_000.0, 100_000.0),
                );
                let r = [1_500.0, 6_000.0, 25_000.0][k % 3];
                let near = whole.near(q, r);
                // Cut down once more, as the sampler does.
                let half = (q.0 + r / 2.0, q.1);
                let twice = near.part.near(half, r / 2.0);
                for _ in 0..12 {
                    let a = rng.range_f64(0.0, core::f64::consts::TAU);
                    let d = r * rng.f64().sqrt();
                    let at = |c: P, d: f64| (c.0 + d * libm::cos(a), c.1 + d * libm::sin(a));
                    for (near, p) in [(&near, at(q, d)), (&twice, at(half, d / 2.0))] {
                        let (want, got) = (whole.eval(p), near.part.eval(p));
                        assert!(
                            (want - got).abs() < 1e-5,
                            "{text} at {p:?}: {got} not {want}"
                        );
                        assert!(
                            near.lo <= want + 1e-5 && want <= near.hi + 1e-5,
                            "{text} at {p:?}: {want} not from {} to {}",
                            near.lo,
                            near.hi
                        );
                    }
                }
                if r < 2_000.0 {
                    spared.0 += near.part.parts();
                    spared.1 += whole.parts();
                }
            }
        }
        // Over a millimetre or two there's little left to work out.
        assert!(spared.0 * 4 < spared.1, "{spared:?}");
    }

    impl Part {
        /// How many simple shapes working it out once takes.
        fn parts(&self) -> usize {
            match self {
                Self::Union(v) | Self::Intersect(v) | Self::Smooth(_, v) => {
                    v.iter().map(Self::parts).sum()
                }
                Self::Not(a) | Self::Ring(_, a) | Self::Placed(_, a) | Self::Twist(_, a) => {
                    a.parts()
                }
                Self::Polar { part, .. } => 3 * part.parts(),
                Self::Grid { part, .. } => 9 * part.parts(),
                _ => 1,
            }
        }
    }

    #[test]
    fn a_window_sampled_where_it_matters_has_the_full_grids_loops() {
        for (text, level) in [
            (SHAPES[0], 0.0),
            (SHAPES[1], 1_500.0),
            (SHAPES[5], -400.0),
            (SHAPES[6], 3_000.0),
            (SHAPES[9], 0.0),
            (SHAPES[10], 800.0),
            (SHAPES[11], 0.0),
            ("circle(200)", 0.0),
            ("move(300, 0, circle(20))", 0.0),
        ] {
            let shape = Part::of(&parse(text).unwrap(), &Room::round(70_000.0));
            // A step no node of which falls just on an outline.
            let (r, step) = (70_000.0, 397.31);
            let some = Sampled::new(&shape, level, r, step);
            let all = |x: f64, y: f64| {
                if x * x + y * y > r * r {
                    f64::MAX
                } else {
                    shape.eval((x, -y)) - level
                }
            };
            let edge = r + 2.0 * step;
            let across = f64::from(u32::try_from(some.across * SQUARE).unwrap());
            let end = across * step - edge - 1.0;
            let full = Grid::sample((-edge, -edge), (end, end), step, all);
            let (a, b) = (
                some.grid.loops(0.0, Some(&|x, y| some.at(x, y))),
                full.loops(0.0, Some(&all)),
            );
            assert_eq!(a.len(), b.len(), "{text}");
            for (a, b) in a.iter().zip(&b) {
                assert_eq!(a.len(), b.len(), "{text}");
                for (p, q) in a.iter().zip(b) {
                    assert!(
                        len((p.0 - q.0, p.1 - q.1)) < 0.01,
                        "{text}: {p:?} not {q:?}"
                    );
                }
            }
        }
    }
}
