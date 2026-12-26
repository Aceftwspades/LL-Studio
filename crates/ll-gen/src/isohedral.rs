//! **Isohedral tessellations** (PLAN M8): one tile, its edges bent into
//! curves, covering the plane with copies of itself and no gaps, cut as
//! lace (each tile a hole, the bars between them wood).
//!
//! - **Edge rules (Heesch types):** a tile starts as a polygon. Each edge
//!   is paired with another (or itself) by the isometry that carries the
//!   tile onto its neighbour across that edge: a translation (T), a half
//!   turn about the edge's midpoint (C), a turn about the corner two
//!   edges share (C₃, C₄, C₆), a glide reflection (G), or a mirror in the
//!   edge (which keeps it straight). One edge of each pair is drawn
//!   freely, a wave that dies away at both corners; its partner is its
//!   image, so neighbours fit exactly.
//! - **Groups:** the kinds are named after the wallpaper group the
//!   tiling has: `p1` (hexagon TTTTTT), `p2` (square TCTC), `pg` (TGTG),
//!   `pgg` (CGCG), `cm` (a rhombus symmetric in its long diagonal,
//!   translated), `p3` (hexagon C₃C₃C₃C₃C₃C₃), `p31m` (120° triangle,
//!   C₃C₃ and a mirror), `p4` (square C₄C₄C₄C₄), `p4g` (right triangle,
//!   C₄C₄ and a mirror) and `p6` (equilateral triangle C₆C₆C).
//! - **Tiling:** grown outward from the centre by the neighbour maps,
//!   each new tile kept once (by where its centre lands), until tiles
//!   lie wholly outside the window.
//! - **Cut clean:** each tile is shrunk by half a bar and cut out; the
//!   shared clean-up ([`crate::tidy`]) closes narrow gaps and opens thin
//!   necks (legs and tails cut back to the wood's width rule).
//! - **In a stack** the layers share one tessellation, its tiles sunk to
//!   different depths ([`crate::relief`]): those turned alike, and as many
//!   repeats apart as there have to be, go down together, so the depths
//!   repeat across the piece as a wallpaper's colours do.

use crate::family::Grain;
use crate::recent::Recent;
use crate::relief::{Kin, Place, Sunk, glass, in_window, room, sink};
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The tiling's kind, by its wallpaper group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Hexagon, opposite edges translated.
    P1,
    /// Square: one pair translated, the other two edges half-turned.
    P2,
    /// Square: one pair translated, the other glide-reflected.
    Pg,
    /// Square: two edges half-turned, the other two glide-reflected.
    Pgg,
    /// Rhombus symmetric in its long diagonal, translated.
    Cm,
    /// Hexagon, edge pairs turned a third about alternate corners.
    P3,
    /// 120° triangle: legs turned a third about the apex, base a mirror.
    P31m,
    /// Square, edge pairs turned a quarter about opposite corners.
    P4,
    /// Right triangle: legs turned a quarter about the apex, base a mirror.
    P4g,
    /// Equilateral triangle: two edges turned a sixth about the apex, the
    /// third half-turned.
    P6,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 10] = [
        Self::P1,
        Self::P2,
        Self::Pg,
        Self::Pgg,
        Self::Cm,
        Self::P3,
        Self::P31m,
        Self::P4,
        Self::P4g,
        Self::P6,
    ];

    /// Its wallpaper group's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::P1 => "p1",
            Self::P2 => "p2",
            Self::Pg => "pg",
            Self::Pgg => "pgg",
            Self::Cm => "cm",
            Self::P3 => "p3",
            Self::P31m => "p31m",
            Self::P4 => "p4",
            Self::P4g => "p4g",
            Self::P6 => "p6",
        }
    }

    /// The kind named `s`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }

    /// How much a tile with edges 1 long covers.
    #[must_use]
    pub const fn area(self) -> f64 {
        const SIN_60: f64 = 0.866_025_403_784_438_6;
        match self {
            Self::P1 | Self::P3 => 3.0 * SIN_60,
            Self::P2 | Self::Pg | Self::Pgg | Self::P4 => 1.0,
            Self::Cm => SIN_60,
            Self::P31m | Self::P6 => SIN_60 / 2.0,
            Self::P4g => 0.5,
        }
    }
}

/// A tessellation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// The tiling.
    pub kind: Kind,
    /// The base polygon's edge, µm.
    pub size: i32,
    /// How far the edges bend, ‰ of an edge (0 = straight, up to 300).
    pub bend: i32,
    /// Turn of the whole tiling, millidegrees.
    pub turn: i32,
    /// The edges' waves: the same seed bends them the same way.
    pub seed: u64,
    /// Bar between tiles, µm.
    pub bar: i32,
    /// Wall, µm.
    pub wall: i32,
    /// Its place among the layers that share its tiles; none if they're its
    /// own.
    pub place: Option<Place>,
}

type P = (f64, f64);

/// An isometry x′ = A·x + t, A = [a, b; c, d].
#[derive(Clone, Copy, Debug)]
struct Iso {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    t: P,
}

impl Iso {
    const ID: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        t: (0.0, 0.0),
    };

    fn at(&self, p: P) -> P {
        (
            self.a * p.0 + self.b * p.1 + self.t.0,
            self.c * p.0 + self.d * p.1 + self.t.1,
        )
    }

    /// `self` after `o`.
    fn then(&self, o: &Self) -> Self {
        Self {
            a: self.a * o.a + self.b * o.c,
            b: self.a * o.b + self.b * o.d,
            c: self.c * o.a + self.d * o.c,
            d: self.c * o.b + self.d * o.d,
            t: self.at(o.t),
        }
    }

    fn inverse(&self) -> Self {
        // A is orthogonal: its inverse is its transpose.
        let (a, b, c, d) = (self.a, self.c, self.b, self.d);
        let t = (
            -(a * self.t.0 + b * self.t.1),
            -(c * self.t.0 + d * self.t.1),
        );
        Self { a, b, c, d, t }
    }

    /// The isometry taking p0 to q0 and p1 to q1 (|p0p1| = |q0q1|),
    /// keeping or reversing handedness.
    fn from_pairs(p0: P, p1: P, q0: P, q1: P, reverse: bool) -> Self {
        let fp = libm::atan2(p1.1 - p0.1, p1.0 - p0.0);
        let fq = libm::atan2(q1.1 - q0.1, q1.0 - q0.0);
        let (a, b, c, d) = if reverse {
            // A reflection maps direction φ to 2θ − φ.
            let t2 = fp + fq;
            (libm::cos(t2), libm::sin(t2), libm::sin(t2), -libm::cos(t2))
        } else {
            let r = fq - fp;
            (libm::cos(r), -libm::sin(r), libm::sin(r), libm::cos(r))
        };
        let m = Self {
            a,
            b,
            c,
            d,
            t: (0.0, 0.0),
        };
        let at = m.at(p0);
        Self {
            t: (q0.0 - at.0, q0.1 - at.1),
            ..m
        }
    }
}

/// How an edge's curve is made.
#[derive(Clone, Copy, Debug)]
enum Rule {
    /// A free wave.
    Free,
    /// A wave symmetric under a half turn about its midpoint.
    Centred,
    /// Straight (a mirror).
    Straight,
    /// The image of edge `from`'s curve under the neighbour map of edge
    /// `from` onto this one (`reverse`: handedness reversed).
    Image { from: usize, reverse: bool },
    /// The image of edge `from` in the tile's own mirror `m` (cm only).
    Mirror { from: usize },
}

/// A tile type: base corners, each edge's rule, the neighbour maps.
struct Type {
    corners: Vec<P>,
    rules: Vec<Rule>,
    /// Pairs (i, j, reverse): edge i carried onto edge j.
    pairs: Vec<(usize, usize, bool)>,
    /// The tile's own mirror (cm).
    mirror: Option<Iso>,
}

fn regular(n: u32, r: f64, start: f64) -> Vec<P> {
    (0..n)
        .map(|k| {
            let a = start + core::f64::consts::TAU * f64::from(k) / f64::from(n);
            (r * libm::cos(a), r * libm::sin(a))
        })
        .collect()
}

/// The tile type with edges `a` long, corners counter-clockwise (y up).
fn tile_type(kind: Kind, a: f64) -> Type {
    use Rule::{Centred, Free, Image, Mirror, Straight};
    let sq = vec![(0.0, 0.0), (a, 0.0), (a, a), (0.0, a)];
    let s3 = libm::sqrt(3.0);
    // An isosceles triangle with its apex (corner 1) `apex` degrees.
    let iso = |apex: f64| {
        let h = (apex / 2.0).to_radians();
        let (c, s) = (a * libm::sin(h), a * libm::cos(h));
        vec![(c, 0.0), (0.0, s), (-c, 0.0)]
    };
    let img = |from: usize, reverse: bool| Image { from, reverse };
    match kind {
        Kind::P1 => Type {
            corners: regular(6, a, 0.0),
            rules: vec![
                Free,
                Free,
                Free,
                img(0, false),
                img(1, false),
                img(2, false),
            ],
            pairs: vec![(0, 3, false), (1, 4, false), (2, 5, false)],
            mirror: None,
        },
        Kind::P2 => Type {
            corners: sq,
            rules: vec![Free, Centred, img(0, false), Centred],
            pairs: vec![(0, 2, false), (1, 1, false), (3, 3, false)],
            mirror: None,
        },
        Kind::Pg => Type {
            corners: sq,
            rules: vec![Free, Free, img(0, false), img(1, true)],
            pairs: vec![(0, 2, false), (1, 3, true)],
            mirror: None,
        },
        Kind::Pgg => Type {
            corners: sq,
            rules: vec![Centred, Free, Centred, img(1, true)],
            pairs: vec![(0, 0, false), (2, 2, false), (1, 3, true)],
            mirror: None,
        },
        Kind::Cm => {
            let (w, h) = (a * s3 / 2.0, a / 2.0);
            Type {
                corners: vec![(0.0, -h), (w, 0.0), (0.0, h), (-w, 0.0)],
                rules: vec![Free, img(3, false), img(0, false), Mirror { from: 0 }],
                pairs: vec![(0, 2, false), (3, 1, false)],
                mirror: Some(Iso {
                    a: -1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    t: (0.0, 0.0),
                }),
            }
        }
        Kind::P3 => Type {
            corners: regular(6, a, 0.0),
            rules: vec![
                Free,
                img(0, false),
                Free,
                img(2, false),
                Free,
                img(4, false),
            ],
            pairs: vec![(0, 1, false), (2, 3, false), (4, 5, false)],
            mirror: None,
        },
        Kind::P31m => Type {
            corners: iso(120.0),
            rules: vec![Free, img(0, false), Straight],
            pairs: vec![(0, 1, false), (2, 2, true)],
            mirror: None,
        },
        Kind::P4 => Type {
            corners: sq,
            rules: vec![Free, img(0, false), Free, img(2, false)],
            pairs: vec![(0, 1, false), (2, 3, false)],
            mirror: None,
        },
        Kind::P4g => Type {
            corners: iso(90.0),
            rules: vec![Free, img(0, false), Straight],
            pairs: vec![(0, 1, false), (2, 2, true)],
            mirror: None,
        },
        Kind::P6 => Type {
            corners: iso(60.0),
            rules: vec![Free, img(0, false), Centred],
            pairs: vec![(0, 1, false), (2, 2, false)],
            mirror: None,
        },
    }
}

/// The map carrying the tile onto its neighbour across edge j, from the
/// pair (i, j): handedness kept, v_i → v_{j+1} and v_{i+1} → v_j; reversed,
/// v_i → v_j and v_{i+1} → v_{j+1}.
fn pair_map(c: &[P], i: usize, j: usize, reverse: bool) -> Iso {
    let n = c.len();
    let (p0, p1) = (c[i], c[(i + 1) % n]);
    let (q0, q1) = (c[j], c[(j + 1) % n]);
    if reverse {
        Iso::from_pairs(p0, p1, q0, q1, true)
    } else {
        Iso::from_pairs(p0, p1, q1, q0, false)
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a uniform")]
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u
    }
}

/// A wave from p to q: offset sideways by amp·sin(πt)·Σ cₖ·sin(kπt), so
/// it leaves both corners along the edge (no crossing at a sharp corner).
struct Wave {
    p: P,
    q: P,
    amp: f64,
    cs: Vec<(u32, f64)>,
}

impl Wave {
    /// `centred` keeps even k only, so a half turn about the midpoint maps
    /// the curve onto itself.
    fn new(p: P, q: P, amp: f64, rng: &mut Rng, centred: bool) -> Self {
        let ks: &[u32] = if centred { &[2, 4] } else { &[1, 2, 3] };
        let cs = ks
            .iter()
            .map(|&k| (k, (2.0 * rng.next() - 1.0) / f64::from(k)))
            .collect();
        Self { p, q, amp, cs }
    }

    /// The sides it needs. (sin(πt)·sin(kπt) is half of cos((k − 1)πt) −
    /// cos((k + 1)πt), so it bends by π²(k² + 1) at most.)
    fn sides(&self) -> u32 {
        let pi = core::f64::consts::PI;
        let long = libm::hypot(self.q.0 - self.p.0, self.q.1 - self.p.1);
        let bends = self.cs.iter();
        let bends = bends.map(|&(k, c)| c.abs() * f64::from(k * k + 1));
        crate::sides::of_curve(long * self.amp * pi * pi * bends.sum::<f64>())
    }

    /// `n` sides along it (both corners included).
    fn points(&self, n: u32) -> Vec<P> {
        let (p, q) = (self.p, self.q);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let (nx, ny) = (-dy, dx);
        let pi = core::f64::consts::PI;
        (0..=n)
            .map(|s| {
                let t = f64::from(s) / f64::from(n);
                let waves = self.cs.iter();
                let waves = waves.map(|&(k, c)| c * libm::sin(f64::from(k) * pi * t));
                let w = self.amp * libm::sin(pi * t) * waves.sum::<f64>();
                (p.0 + dx * t + nx * w, p.1 + dy * t + ny * w)
            })
            .collect()
    }
}

/// The tile's outline (corners counter-clockwise, y up) and its neighbour
/// maps.
fn tile(kind: Kind, a: f64, bend: f64, seed: u64) -> (Vec<P>, Vec<Iso>) {
    let ty = tile_type(kind, a);
    let c = &ty.corners;
    let n = c.len();
    let mut rng = Rng(seed ^ 0x1505_4ED2_A1B0_0000);
    // Free edges first, then images (an image's source always comes
    // earlier in this pass or is free).
    let mut waves = Vec::new();
    for (e, rule) in ty.rules.iter().enumerate() {
        let (p, q) = (c[e], c[(e + 1) % n]);
        waves.push(match rule {
            Rule::Free => Some(Wave::new(p, q, bend, &mut rng, false)),
            Rule::Centred => Some(Wave::new(p, q, bend, &mut rng, true)),
            Rule::Straight => Some(Wave::new(p, q, 0.0, &mut rng, false)),
            _ => None,
        });
    }
    // As many sides to each edge, so their points' mean is the tile's middle.
    let sides = waves.iter().flatten().map(Wave::sides).max().unwrap_or(1);
    let sides = sides.max(8);
    let mut curves: Vec<Option<Vec<P>>> = waves
        .into_iter()
        .map(|w| w.map(|w| w.points(sides)))
        .collect();
    for _ in 0..n {
        for (e, rule) in ty.rules.iter().enumerate() {
            if curves[e].is_some() {
                continue;
            }
            curves[e] = match *rule {
                Rule::Image { from, reverse } => curves[from].as_ref().map(|src| {
                    let g = pair_map(c, from, e, reverse);
                    let mut img: Vec<P> = src.iter().map(|&p| g.at(p)).collect();
                    if !reverse {
                        img.reverse();
                    }
                    img
                }),
                Rule::Mirror { from } => curves[from].as_ref().zip(ty.mirror).map(|(src, m)| {
                    // The mirror carries edge `from` onto this edge run
                    // backwards.
                    let mut img: Vec<P> = src.iter().map(|&p| m.at(p)).collect();
                    img.reverse();
                    img
                }),
                _ => None,
            };
        }
    }
    let mut ring = Vec::new();
    for mut curve in curves.into_iter().flatten() {
        curve.pop();
        ring.extend(curve);
    }
    let maps = ty
        .pairs
        .iter()
        .flat_map(|&(i, j, r)| {
            let g = pair_map(c, i, j, r);
            [g, g.inverse()]
        })
        .collect();
    (ring, maps)
}

/// The mean of a tile's corners.
fn middle(ring: &[P]) -> P {
    #[expect(clippy::cast_precision_loss, reason = "a few dozen corners")]
    let m = ring.len().max(1) as f64;
    ring.iter()
        .fold((0.0, 0.0), |s, p| (s.0 + p.0 / m, s.1 + p.1 / m))
}

/// A place to a hundredth of a millimetre, to tell tiles apart by.
fn key(p: P) -> (i64, i64) {
    #[expect(clippy::cast_possible_truncation, reason = "µm/10 on a piece")]
    let k = |v: f64| (v / 10.0).round() as i64;
    (k(p.0), k(p.1))
}

/// Every copy of the tile whose centre lies within `reach` of the origin:
/// grown outward from the first by the neighbour maps.
fn copies(ring: &[P], maps: &[Iso], reach: f64, cap: usize) -> Vec<Iso> {
    let centre = middle(ring);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    // The tiling is centred on the first tile's centre.
    let first = Iso {
        t: (-centre.0, -centre.1),
        ..Iso::ID
    };
    seen.insert(key(first.at(centre)));
    queue.push_back(first);
    while let Some(g) = queue.pop_front() {
        out.push(g);
        if out.len() >= cap {
            break;
        }
        for h in maps {
            let n = g.then(h);
            let at = n.at(centre);
            if libm::hypot(at.0, at.1) > reach || !seen.insert(key(at)) {
                continue;
            }
            queue.push_back(n);
        }
    }
    out
}

/// The outline of the copy `g` of the tile, the whole tiling turned by
/// `turn` millidegrees.
fn placed(ring: &[P], g: &Iso, turn: i32) -> Result<Vec<Shape>, OpError> {
    let turn = (f64::from(turn) / 1_000.0).to_radians();
    let (ct, st) = (libm::cos(turn), libm::sin(turn));
    #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
    let mut pts: Vec<Point> = ring
        .iter()
        .map(|&p| {
            let (x, y) = g.at(p);
            // y up to the piece's y down, turned.
            let (x, y) = (x * ct - y * st, -(x * st + y * ct));
            Point::new(x.round() as i32, y.round() as i32)
        })
        .collect();
    pts.dedup();
    if ll_core::flatten::area2(&pts) < 0 {
        pts.reverse();
    }
    // Self-crossings (a strongly bent edge) settle into one outline.
    boolean(&[vec![pts]], &[], Bool::Union)
}

/// The holes the tessellation cuts in its window.
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let bar = spec.bar.max(spec.wall);
    let glass = if let Some(place) = spec.place {
        glass(&sunk(spec, place.of)?, place, bar, tol)?
    } else {
        let a = f64::from(spec.size.max(4 * bar));
        let bend = f64::from(spec.bend.clamp(0, 300)) / 1_000.0;
        let (ring, maps) = tile(spec.kind, a, bend, spec.seed);
        let mut glass = Vec::new();
        for g in copies(&ring, &maps, r + 2.0 * a, 20_000) {
            glass.extend(offset(&placed(&ring, &g, spec.turn)?, -bar / 2, tol)?);
        }
        glass
    };
    let window: Vec<Shape> = vec![crate::tidy::circle(r)];
    let stone = boolean(
        &window,
        &boolean(&glass, &[], Bool::Union)?,
        Bool::Difference,
    )?;
    crate::tidy::holes(r, &stone, spec.wall, min_gap, grain, tol)
}

/// What a shared tessellation is made from: the diameter and the rim, the
/// kind, the edge, its bend, the turn, the roll and the layers. (Not the
/// bars: they're the wood's, and the layers may be of several.)
type Of = ((i32, i32), Kind, i32, i32, i32, u64, u32);

/// The tessellations asked for last: every layer of a piece needs the same.
static TILINGS: Recent<Of, Result<Arc<Vec<Sunk>>, OpError>> = Recent::new(8);

/// The tiles of the tessellation that `of` layers share, each with its depth.
fn sunk(spec: &Spec, of: u32) -> Result<Arc<Vec<Sunk>>, OpError> {
    let key = (
        (spec.diameter, spec.rim),
        spec.kind,
        spec.size,
        spec.bend,
        spec.turn,
        spec.seed,
        of,
    );
    TILINGS.get(key, || tiles(spec, of).map(Arc::new))
}

/// What [`sunk`] keeps.
fn tiles(spec: &Spec, of: u32) -> Result<Vec<Sunk>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let a = f64::from(spec.size.max(10_000));
    let bend = f64::from(spec.bend.clamp(0, 300)) / 1_000.0;
    let (ring, maps) = tile(spec.kind, a, bend, spec.seed);
    let all = copies(&ring, &maps, r + 2.0 * a, 20_000);
    let (kin, many) = alike(&all, of);
    let Some(first) = all.first() else {
        return Ok(Vec::new());
    };
    let first = placed(&ring, first, spec.turn)?;
    let (whole, room) = (total_area2(&first), room(&first, a)?);
    let mut kinds = vec![
        Kin {
            room,
            ..Kin::default()
        };
        many
    ];
    let mut shown = Vec::new();
    for (g, &k) in all.iter().zip(&kin) {
        let left = in_window(&placed(&ring, g, spec.turn)?, r, whole)?;
        shown.push(!left.is_empty());
        kinds[k].shapes.extend(left);
    }
    // Who's beside whom, as far as they're to be seen.
    let centre = middle(&ring);
    let at: BTreeMap<(i64, i64), usize> = (all.iter().enumerate())
        .filter(|(i, _)| shown[*i])
        .map(|(i, g)| (key(g.at(centre)), kin[i]))
        .collect();
    for (i, g) in all.iter().enumerate().filter(|(i, _)| shown[*i]) {
        for h in &maps {
            if let Some(&k) = at.get(&key(g.then(h).at(centre)))
                && k != kin[i]
            {
                kinds[kin[i]].beside.insert(k);
            }
        }
    }
    Ok(sink(kinds, of, spec.seed))
}

/// Which tiles are to go down together, by number, and how many kinds of
/// them there are: tiles turned alike, a whole number of repeats of the
/// pattern apart. Every repeat, if that's as many kinds as `of` layers can
/// share evenly, or else every second or third.
fn alike(tiles: &[Iso], of: u32) -> (Vec<usize>, usize) {
    let way = |g: &Iso| [g.a, g.b, g.c, g.d].map(|v| crate::lace::round(1_000.0 * v));
    // The first tile of each way.
    let mut ways: Vec<([i32; 4], P)> = Vec::new();
    for g in tiles {
        if !ways.iter().any(|(w, _)| *w == way(g)) {
            ways.push((way(g), g.t));
        }
    }
    let cross = |u: P, v: P| u.0 * v.1 - u.1 * v.0;
    let long = |u: P| libm::hypot(u.0, u.1);
    // The two shortest shifts that carry the tiling onto itself.
    let mut shifts: Vec<P> = tiles
        .iter()
        .filter(|g| ways.first().is_some_and(|(w, _)| *w == way(g)))
        .map(|g| (g.t.0 - ways[0].1.0, g.t.1 - ways[0].1.1))
        .filter(|d| long(*d) > 1.0)
        .collect();
    shifts.sort_by(|p, q| long(*p).total_cmp(&long(*q)));
    let u = shifts.first().copied();
    let v = u.and_then(|u| {
        let apart = |v: &P| cross(u, *v).abs() > 0.1 * long(u) * long(*v);
        shifts.iter().copied().find(apart)
    });
    let (Some(u), Some(v)) = (u, v) else {
        return ((0..tiles.len()).collect(), tiles.len());
    };
    let of = usize::try_from(of.max(1)).unwrap_or(1);
    let enough = |k: usize| {
        let kinds = ways.len() * k * k;
        kinds >= 2 * of || (kinds >= of && kinds.is_multiple_of(of))
    };
    let every = (1..=9).find(|k| enough(*k)).unwrap_or(9);
    let kind = |g: &Iso| {
        let w = ways.iter().position(|(w, _)| *w == way(g)).unwrap_or(0);
        let d = (g.t.0 - ways[w].1.0, g.t.1 - ways[w].1.1);
        let whole = cross(u, v);
        let step = |x: f64| {
            let m = i32::try_from(every).unwrap_or(1);
            usize::try_from(crate::lace::round(x / whole).rem_euclid(m)).unwrap_or(0)
        };
        (w * every + step(cross(d, v))) * every + step(cross(u, d))
    };
    (tiles.iter().map(kind).collect(), ways.len() * every * every)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;
    use ll_core::ops::total_area2;

    fn shape(ring: &[P], g: &Iso) -> Shape {
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let mut pts: Vec<Point> = ring
            .iter()
            .map(|&p| {
                let (x, y) = g.at(p);
                Point::new(x.round() as i32, y.round() as i32)
            })
            .collect();
        if ll_core::flatten::area2(&pts) < 0 {
            pts.reverse();
        }
        vec![pts]
    }

    /// Every kind tiles: copies don't overlap and leave no gaps near the
    /// centre.
    #[test]
    fn every_kind_tiles_the_plane() {
        let a = 20_000.0;
        for kind in Kind::ALL {
            let (ring, maps) = tile(kind, a, 0.2, 7);
            let gs = copies(&ring, &maps, 4.0 * a, 2_000);
            assert!(gs.len() > 12, "{}: {} tiles", kind.name(), gs.len());
            let one = total_area2(
                &boolean(&[shape(&ring, &Iso::ID)], &[], Bool::Union)
                    .unwrap_or_else(|e| unreachable!("{e}")),
            );
            let tiles: Vec<Shape> = gs.iter().map(|g| shape(&ring, g)).collect();
            // Each copy has the tile's area.
            for t in &tiles {
                let at = total_area2(
                    &boolean(std::slice::from_ref(t), &[], Bool::Union)
                        .unwrap_or_else(|e| unreachable!("{e}")),
                );
                assert!((at - one).abs() < one / 1_000, "{}", kind.name());
            }
            let sum: i64 = i64::try_from(tiles.len()).unwrap_or(0) * one;
            let union = boolean(&tiles, &[], Bool::Union).unwrap_or_else(|e| unreachable!("{e}"));
            // No overlaps: the union is as big as the copies together
            // (within rounding along the shared edges).
            let u = total_area2(&union);
            assert!(
                (sum - u).abs() < sum / 2_000,
                "{}: overlap {} of {}",
                kind.name(),
                sum - u,
                sum
            );
            // No gaps: a disc round the centre is covered.
            let disc = vec![circle(1.5 * a)];
            let gap = total_area2(
                &boolean(&disc, &union, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}")),
            );
            assert!(
                gap < total_area2(&disc) / 2_000,
                "{}: gap {gap}",
                kind.name()
            );
        }
    }

    #[test]
    fn a_tessellation_is_one_piece_of_wood() {
        for kind in [Kind::P4, Kind::Pgg, Kind::P31m] {
            let spec = Spec {
                diameter: 200_000,
                rim: 18_000,
                kind,
                size: 30_000,
                bend: 200,
                turn: 0,
                seed: 3,
                bar: 3_500,
                wall: 2_500,
                place: None,
            };
            let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
            assert!(h.len() > 8, "{}: {} holes", kind.name(), h.len());
            let wood = boolean(&[circle(100_000.0)], &h, Bool::Difference)
                .unwrap_or_else(|e| unreachable!("{e}"));
            assert_eq!(wood.len(), 1, "{}", kind.name());
        }
    }
}
