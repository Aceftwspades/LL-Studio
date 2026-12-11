//! **L-system wreaths** (PLAN M8's L-systems): plants grown by rewriting
//! rules and drawn by a turtle, a ring of them rooted on the rim and
//! growing in toward the centre.
//!
//! - **Grammar:** an axiom rewritten `iterations` times by the preset's
//!   rules; `F` draws a branch forward, `+`/`-` turn, `[`/`]` save and
//!   restore the turtle (a side branch). Presets: `tree`, `fern`, `bush`,
//!   the classic rule sets.
//! - **Wood:** each branch is a band, as wide as its depth allows (the
//!   trunk widest, each fork narrower) but never under a wall; the bands
//!   and the rim are the wood, the rest open.
//! - **Cut clean:** narrow gaps between branches are filled and parts
//!   thinner than the wood's grain-aware width rule cut back, by turns
//!   until neither changes (the land opening last), with a ring of frame;
//!   wood not joined to the rim is left out.

use crate::family::Grain;
use crate::web::HOLE_MIN;
use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// A plant's rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// A branching tree.
    Tree,
    /// A fern frond.
    Fern,
    /// A dense bush.
    Bush,
}

impl Preset {
    /// Every preset.
    pub const ALL: [Self; 3] = [Self::Tree, Self::Fern, Self::Bush];

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tree => "tree",
            Self::Fern => "fern",
            Self::Bush => "bush",
        }
    }

    /// The preset named `s`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == s)
    }

    /// Axiom, rules (symbol → replacement), turn in degrees, iterations.
    const fn grammar(self) -> (&'static str, &'static [(char, &'static str)], f64, u32) {
        match self {
            Self::Tree => ("F", &[('F', "F[+F]F[-F]F")], 25.7, 2),
            Self::Fern => ("X", &[('X', "F+[[X]-X]-F[-FX]+X"), ('F', "FF")], 25.0, 3),
            Self::Bush => ("F", &[('F', "FF-[-F+F+F]+[+F-F-F]")], 22.5, 2),
        }
    }
}

/// A wreath of plants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// The plant.
    pub preset: Preset,
    /// Plants round the rim, 3–16.
    pub copies: u32,
    /// Turn of the whole wreath, degrees.
    pub turn: f64,
    /// A plant's reach in from the rim, ‰ of the window's radius.
    pub reach: i32,
    /// Wall: the thinnest branch, µm.
    pub wall: i32,
}

/// The preset's string after its iterations.
fn expand(preset: Preset) -> String {
    let (axiom, rules, _, n) = preset.grammar();
    let mut s = axiom.to_owned();
    for _ in 0..n {
        s = s
            .chars()
            .map(|c| {
                rules
                    .iter()
                    .find(|(k, _)| *k == c)
                    .map_or_else(|| c.to_string(), |(_, r)| (*r).to_owned())
            })
            .collect();
    }
    s
}

/// A branch: from, to, depth.
type Branch = ((f64, f64), (f64, f64), u32);

/// The branches as (from, to, depth) in unit steps, the root at the origin
/// heading +y.
fn branches(preset: Preset) -> Vec<Branch> {
    let (_, _, turn, _) = preset.grammar();
    let turn = turn.to_radians();
    let mut out = Vec::new();
    let (mut x, mut y, mut a, mut d) = (0.0, 0.0, core::f64::consts::FRAC_PI_2, 0_u32);
    let mut stack = Vec::new();
    for c in expand(preset).chars() {
        match c {
            'F' => {
                let (nx, ny) = (x + libm::cos(a), y + libm::sin(a));
                out.push(((x, y), (nx, ny), d));
                (x, y) = (nx, ny);
            }
            '+' => a += turn,
            '-' => a -= turn,
            '[' => {
                stack.push((x, y, a, d));
                d += 1;
            }
            ']' => {
                if let Some(s) = stack.pop() {
                    (x, y, a, d) = s;
                }
            }
            _ => {}
        }
    }
    out
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt(x: f64, y: f64) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

/// A band `w` wide from `p` to `q` with round ends.
fn band(p: (f64, f64), q: (f64, f64), w: f64) -> Vec<Shape> {
    let h = w / 2.0;
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let l = libm::hypot(dx, dy).max(1e-9);
    let (nx, ny) = (-dy / l * h, dx / l * h);
    let mut r = vec![
        pt(p.0 + nx, p.1 + ny),
        pt(q.0 + nx, q.1 + ny),
        pt(q.0 - nx, q.1 - ny),
        pt(p.0 - nx, p.1 - ny),
    ];
    if ll_core::flatten::area2(&r) < 0 {
        r.reverse();
    }
    let disc = |c: (f64, f64)| -> Shape {
        let mut d: Vec<Point> = (0..12)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 12.0;
                pt(c.0 + h * libm::cos(a), c.1 + h * libm::sin(a))
            })
            .collect();
        if ll_core::flatten::area2(&d) < 0 {
            d.reverse();
        }
        vec![d]
    };
    vec![vec![r], disc(p), disc(q)]
}

fn circle(r: f64) -> Shape {
    vec![
        (0..256)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 256.0;
                pt(r * libm::cos(a), r * libm::sin(a))
            })
            .collect(),
    ]
}

/// The holes the wreath cuts in its window (the open space between the
/// plants).
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let segs = branches(spec.preset);
    let (lo, hi) = segs
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), (p, q, _)| {
            (lo.min(p.1).min(q.1), hi.max(p.1).max(q.1))
        });
    let height = (hi - lo).max(1.0);
    // Scaled so a plant reaches `reach` of the radius in from the rim.
    let k = r * f64::from(spec.reach.clamp(100, 950)) / 1_000.0 / height;
    let wall = f64::from(spec.wall);
    let width = |d: u32| (wall * 2.4 * libm::pow(0.7, f64::from(d))).max(wall + 100.0);
    let mut bands = Vec::new();
    let n = spec.copies.clamp(3, 16);
    for c in 0..n {
        // Rooted on the rim, growing toward the centre.
        let a = spec.turn.to_radians() + core::f64::consts::TAU * f64::from(c) / f64::from(n);
        let (ca, sa) = (libm::cos(a), libm::sin(a));
        // Local (x across, y in toward the centre) to the piece (y down):
        // the root at radius r + a little (into the rim) on angle a.
        let place = |(x, y): (f64, f64)| {
            let inward = (y - lo) * k - 2.0 * wall;
            let across = x * k;
            let rr = r - inward;
            (rr * ca - across * sa, rr * sa + across * ca)
        };
        for (p, q, d) in &segs {
            bands.extend(band(place(*p), place(*q), width(*d)));
        }
    }
    let window: Vec<Shape> = vec![circle(r)];
    let ring = boolean(
        &[circle(r + 4.0 * (wall + f64::from(min_gap)))],
        &window,
        Bool::Difference,
    )?;
    let plants = boolean(
        &boolean(&bands, &[], Bool::Union)?,
        &window,
        Bool::Intersect,
    )?;
    let half_gap = min_gap / 2 + 2 * tol;
    let mut wood = boolean(&plants, &ring, Bool::Union)?;
    for _ in 0..4 {
        let closed = offset(&offset(&wood, half_gap, tol)?, -half_gap, tol)?;
        let next = crate::landscape::open_land(&closed, spec.wall, grain, tol)?;
        let moved = total_area2(&boolean(&next, &wood, Bool::Difference)?)
            + total_area2(&boolean(&wood, &next, Bool::Difference)?);
        wood = next;
        if moved == 0 {
            break;
        }
    }
    // The wood joined to the rim: the largest piece (the rim is in it).
    let mut pieces: Vec<(i64, Shape)> = wood
        .into_iter()
        .map(|p| (total_area2(std::slice::from_ref(&p)), p))
        .collect();
    pieces.sort_by_key(|(a, _)| core::cmp::Reverse(*a));
    let joined: Vec<Shape> = pieces.into_iter().take(1).map(|(_, p)| p).collect();
    let open = boolean(&window, &joined, Bool::Difference)?;
    Ok(open
        .into_iter()
        .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wreath_of_trees_is_one_piece_with_the_rim() {
        let spec = Spec {
            diameter: 200_000,
            rim: 18_000,
            preset: Preset::Tree,
            copies: 6,
            turn: 0.0,
            reach: 550,
            wall: 2_500,
        };
        assert!(branches(Preset::Fern).len() > 40);
        let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(!h.is_empty());
        let wood = boolean(&[circle(100_000.0)], &h, Bool::Difference)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(wood.len(), 1);
        for p in Preset::ALL {
            assert!(holes(&Spec { preset: p, ..spec }, 2_500, &Grain::PLY, 10).is_ok());
        }
    }
}
