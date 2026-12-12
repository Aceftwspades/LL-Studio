//! **Engrave textures** (PLAN M8's engrave textures): tone laid on the
//! face of a layer by the laser rather than cut through it, for a backer
//! that shows through the layers in front.
//!
//! - **Tone:** a darkness from 0 (bare wood) to 1 over the window: `sun`
//!   (dark at the centre, fading out), `rim` (dark at the rim, fading in),
//!   `rings` (dark and light rings) or `flat` (an even half tone).
//! - **Stipple:** dots of one size, as many as the tone asks for: a cell
//!   of a jittered grid gets a dot with the tone's chance, so the dots
//!   never clump and the same seed stipples the same way. Engraved (filled).
//! - **Halftone:** a dot on every cell of a grid turned 45°, its area the
//!   tone's share of the cell (so it reads as the tone from a step back).
//!   Engraved (filled); dots too small to burn are left out.
//! - **Hatch:** lines that follow a smooth flow field, spaced closer where
//!   the tone is darker: each line traced from a seed both ways until it
//!   leaves the window or comes too near a line already drawn. Each line
//!   is engraved as a strip as wide as the smallest dot (filled, like the
//!   dots, so every mark is an area the engine can clip).
//!
//! Only the face is marked: nothing here is cut. The engine keeps the
//! marks off the cuts' edges and off wood the layer in front hides.

use ll_core::geom::Point;
use ll_core::ops::Shape;

/// The texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Dots of one size, spaced by the tone.
    Stipple,
    /// A dot per grid cell, sized by the tone.
    Halftone,
    /// Lines along a flow field, spaced by the tone.
    Hatch,
}

impl Kind {
    /// Every texture.
    pub const ALL: [Self; 3] = [Self::Stipple, Self::Halftone, Self::Hatch];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stipple => "stipple",
            Self::Halftone => "halftone",
            Self::Hatch => "hatch",
        }
    }

    /// The texture named `s`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// Where the tone is dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Dark at the centre, fading out.
    Sun,
    /// Dark at the rim, fading in.
    Rim,
    /// Dark and light rings.
    Rings,
    /// An even half tone.
    Flat,
}

impl Tone {
    /// Every tone.
    pub const ALL: [Self; 4] = [Self::Sun, Self::Rim, Self::Rings, Self::Flat];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sun => "sun",
            Self::Rim => "rim",
            Self::Rings => "rings",
            Self::Flat => "flat",
        }
    }

    /// The tone named `s`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }

    /// The darkness at `p` in a window of radius `r`, 0–1.
    fn at(self, p: P, r: f64) -> f64 {
        let t = (libm::hypot(p.0, p.1) / r).min(1.0);
        match self {
            Self::Sun => 1.0 - libm::pow(t, 1.5),
            Self::Rim => libm::pow(t, 1.5),
            Self::Rings => 0.5 + 0.5 * libm::cos(t * 5.0 * core::f64::consts::TAU),
            Self::Flat => 0.5,
        }
        .clamp(0.0, 1.0)
    }
}

/// An engrave texture over a round window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Window radius, µm.
    pub radius: i32,
    /// The texture.
    pub kind: Kind,
    /// The tone.
    pub tone: Tone,
    /// The grid's (stipple, halftone) or the darkest lines' (hatch)
    /// spacing, µm.
    pub spacing: i32,
    /// Stipple dots' diameter, µm.
    pub dot: i32,
    /// The stipple's and the flow field's seed.
    pub seed: u64,
}

type P = (f64, f64);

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

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(p: P) -> Point {
    Point::new(p.0.round() as i32, p.1.round() as i32)
}

/// A dot of diameter `d` at `c` (12 sides: the engraver fills it).
fn dot(c: P, d: f64) -> Shape {
    let r = d / 2.0;
    vec![
        (0..12)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 12.0;
                pt((c.0 + r * libm::cos(a), c.1 + r * libm::sin(a)))
            })
            .collect(),
    ]
}

/// The smallest dot worth burning, µm: under this a diode's spot (about
/// 0.1 mm) leaves only a speck.
const DOT_MIN: f64 = 250.0;

/// A smooth flow direction at `p` (radians): the gradient of a sum of
/// three seeded waves, turned a quarter.
fn flow(p: P, waves: &[(f64, f64, f64)]) -> f64 {
    let (mut gx, mut gy) = (0.0, 0.0);
    for &(kx, ky, ph) in waves {
        let c = libm::cos(kx * p.0 + ky * p.1 + ph);
        gx += kx * c;
        gy += ky * c;
    }
    libm::atan2(gy, gx) + core::f64::consts::FRAC_PI_2
}

/// A strip `w` wide along a smooth polyline (square ends).
fn strip(line: &[P], w: f64) -> Shape {
    let h = w / 2.0;
    let n = line.len();
    let side = |sign: f64| -> Vec<P> {
        (0..n)
            .map(|k| {
                let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(n - 1)]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let l = libm::hypot(dx, dy).max(1e-9);
                let p = line[k];
                (p.0 - sign * dy / l * h, p.1 + sign * dx / l * h)
            })
            .collect()
    };
    let mut pts: Vec<Point> = side(1.0).into_iter().map(pt).collect();
    pts.extend(side(-1.0).into_iter().rev().map(pt));
    pts.dedup();
    if ll_core::flatten::area2(&pts) < 0 {
        pts.reverse();
    }
    vec![pts]
}

/// The texture's marks: areas to engrave (filled).
#[must_use]
pub fn marks(spec: &Spec) -> Vec<Shape> {
    let r = f64::from(spec.radius.max(1_000));
    let s = f64::from(spec.spacing.max(500));
    let mut rng = Rng(spec.seed ^ 0x7E47_0000_5EED);
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
    let n = (r / s).ceil() as i32 + 1;
    let inside = |p: P| libm::hypot(p.0, p.1) <= r;
    let mut out = Vec::new();
    match spec.kind {
        Kind::Stipple => {
            let d = f64::from(spec.dot).max(DOT_MIN);
            for j in -n..=n {
                for i in -n..=n {
                    // A point anywhere in the cell, but a dot clear of the
                    // next cell's.
                    let c = (
                        (f64::from(i) + 0.15 + 0.7 * rng.next()) * s,
                        (f64::from(j) + 0.15 + 0.7 * rng.next()) * s,
                    );
                    if inside(c) && rng.next() < spec.tone.at(c, r) {
                        out.push(dot(c, d));
                    }
                }
            }
        }
        Kind::Halftone => {
            let h = core::f64::consts::FRAC_1_SQRT_2;
            for j in -2 * n..=2 * n {
                for i in -2 * n..=2 * n {
                    let (u, v) = (f64::from(i) * s, f64::from(j) * s);
                    let c = ((u - v) * h, (u + v) * h);
                    if !inside(c) {
                        continue;
                    }
                    // Area share = tone; kept under the cell so dots never
                    // merge.
                    let d = (2.0 * s * libm::sqrt(spec.tone.at(c, r) / core::f64::consts::PI))
                        .min(0.9 * s);
                    if d >= DOT_MIN {
                        out.push(dot(c, d));
                    }
                }
            }
        }
        Kind::Hatch => {
            let waves: Vec<(f64, f64, f64)> = (0..3)
                .map(|_| {
                    let a = core::f64::consts::TAU * rng.next();
                    let k = (0.6 + 0.8 * rng.next()) * core::f64::consts::TAU / r;
                    (
                        k * libm::cos(a),
                        k * libm::sin(a),
                        core::f64::consts::TAU * rng.next(),
                    )
                })
                .collect();
            // Lines as far apart as the tone allows: s where darkest, 4 s
            // where lightest.
            let gap = |p: P| s * (4.0 - 3.0 * spec.tone.at(p, r));
            // Points already drawn, on a grid of cells s wide.
            let mut grid: std::collections::BTreeMap<(i64, i64), Vec<P>> =
                std::collections::BTreeMap::new();
            #[expect(clippy::cast_possible_truncation, reason = "a grid key")]
            let key = |p: P| ((p.0 / s).floor() as i64, (p.1 / s).floor() as i64);
            let near = |grid: &std::collections::BTreeMap<(i64, i64), Vec<P>>, p: P, d: f64| {
                let (kx, ky) = key(p);
                #[expect(clippy::cast_possible_truncation, reason = "a few cells")]
                let reach = (d / s).ceil() as i64;
                (kx - reach..=kx + reach).any(|x| {
                    (ky - reach..=ky + reach).any(|y| {
                        grid.get(&(x, y)).is_some_and(|v| {
                            v.iter().any(|q| libm::hypot(q.0 - p.0, q.1 - p.1) < d)
                        })
                    })
                })
            };
            let step = s / 4.0;
            for j in -n..=n {
                for i in -n..=n {
                    let seed = (
                        (f64::from(i) + rng.next()) * s,
                        (f64::from(j) + rng.next()) * s,
                    );
                    if !inside(seed) || near(&grid, seed, gap(seed)) {
                        continue;
                    }
                    // Trace both ways; a line stops a little nearer to
                    // others than it may start (so lines can run on).
                    let mut halves: Vec<Vec<P>> = Vec::new();
                    for dir in [1.0, -1.0] {
                        let mut line = vec![seed];
                        let mut p = seed;
                        for _ in 0..4_000 {
                            let a = flow(p, &waves);
                            let q = (
                                p.0 + dir * step * libm::cos(a),
                                p.1 + dir * step * libm::sin(a),
                            );
                            if !inside(q) || near(&grid, q, 0.6 * gap(q)) {
                                break;
                            }
                            line.push(q);
                            p = q;
                        }
                        halves.push(line);
                    }
                    let mut line: Vec<P> = halves[1].iter().rev().copied().collect();
                    line.extend(halves[0].iter().skip(1));
                    if line.len() < 5 {
                        continue;
                    }
                    for &p in &line {
                        grid.entry(key(p)).or_default().push(p);
                    }
                    out.push(strip(&line, DOT_MIN));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(kind: Kind, tone: Tone) -> Spec {
        Spec {
            radius: 60_000,
            kind,
            tone,
            spacing: 2_000,
            dot: 600,
            seed: 9,
        }
    }

    #[test]
    fn each_texture_marks_the_window_and_follows_the_tone() {
        for tone in Tone::ALL {
            for kind in Kind::ALL {
                let m = marks(&spec(kind, tone));
                assert!(m.len() > 20, "{} {}", kind.name(), tone.name());
                // Nothing beyond the window.
                for p in m.iter().flatten().flatten() {
                    assert!(libm::hypot(f64::from(p.x), f64::from(p.y)) < 61_000.0);
                }
            }
        }
        // Sun: more stipple dots in the middle half than the outer ring of
        // the same area.
        let m = marks(&spec(Kind::Stipple, Tone::Sun));
        let mid = m
            .iter()
            .filter(|d| {
                let p = d[0][0];
                libm::hypot(f64::from(p.x), f64::from(p.y)) < 42_426.0
            })
            .count();
        assert!(mid > m.len() - mid, "{mid} of {}", m.len());
        // Halftone dots never touch: each under 0.9 of the spacing.
        let h = marks(&spec(Kind::Halftone, Tone::Sun));
        for d in &h {
            let (a, b) = (d[0][0], d[0][6]);
            assert!(libm::hypot(f64::from(a.x - b.x), f64::from(a.y - b.y)) <= 1_801.0);
        }
        // The same seed, the same marks.
        assert_eq!(
            marks(&spec(Kind::Hatch, Tone::Rings)),
            marks(&spec(Kind::Hatch, Tone::Rings))
        );
    }
}
