//! **L-system wreaths** (PLAN M8's L-systems): plants grown by rewriting
//! rules and drawn by a turtle, a ring of them rooted on the rim and
//! growing in toward the centre.
//!
//! - **Grammar:** an axiom rewritten `iterations` times by the preset's
//!   rules; `F` draws a branch forward, `+`/`-` turn, `[`/`]` save and
//!   restore the turtle (a side branch). Presets: `tree`, `fern`, `bush`,
//!   the classic rule sets.
//! - **Wood:** each branch is a band, as wide as its depth allows (the
//!   trunk widest, each fork narrower) but never under a wall, nor under
//!   what all that grows from it asks for (PLAN §6.3's neck rule: twice as
//!   wide where it reaches twice as far); the bands and the rim are the
//!   wood, the rest open.
//! - **Cut clean:** narrow gaps between branches are filled and parts
//!   thinner than the wood's grain-aware width rule cut back, by turns
//!   until neither changes (the land opening last), with a ring of frame;
//!   wood not joined to the rim is left out.

use crate::family::Grain;
use ll_core::hold::trunk;
use ll_core::ops::{OpError, Shape};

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

/// A piece of a branch, in unit steps.
#[derive(Clone, Copy, Debug)]
struct Branch {
    from: (f64, f64),
    to: (f64, f64),
    depth: u32,
    /// How far from its start what grows from it reaches.
    reach: f64,
}

/// The branches in unit steps, the root at the origin heading +y.
fn branches(preset: Preset) -> Vec<Branch> {
    let (_, _, turn, _) = preset.grammar();
    let turn = turn.to_radians();
    let mut out: Vec<Branch> = Vec::new();
    // Where each stops: what's drawn from there on doesn't grow from it.
    let mut upto: Vec<usize> = Vec::new();
    let (mut x, mut y, mut a, mut d) = (0.0, 0.0, core::f64::consts::FRAC_PI_2, 0_u32);
    let mut stack = Vec::new();
    for c in expand(preset).chars() {
        match c {
            'F' => {
                let (nx, ny) = (x + libm::cos(a), y + libm::sin(a));
                out.push(Branch {
                    from: (x, y),
                    to: (nx, ny),
                    depth: d,
                    reach: 0.0,
                });
                upto.push(usize::MAX);
                (x, y) = (nx, ny);
            }
            '+' => a += turn,
            '-' => a -= turn,
            '[' => {
                stack.push((x, y, a, d, out.len()));
                d += 1;
            }
            ']' => {
                if let Some((px, py, pa, pd, first)) = stack.pop() {
                    (x, y, a, d) = (px, py, pa, pd);
                    for end in &mut upto[first..] {
                        *end = (*end).min(out.len());
                    }
                }
            }
            _ => {}
        }
    }
    for k in 0..out.len() {
        let (x, y) = out[k].from;
        let grown = &out[k..upto[k].min(out.len())];
        let far = grown.iter().map(|b| libm::hypot(b.to.0 - x, b.to.1 - y));
        out[k].reach = far.fold(0.0, f64::max);
    }
    out
}

/// The holes the wreath cuts in its window (the open space between the
/// plants).
///
/// # Errors
/// A geometry failure.
pub fn holes(spec: &Spec, min_gap: i32, grain: &Grain, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let segs = branches(spec.preset);
    let (lo, hi) = segs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), b| {
        let (p, q) = (b.from.1, b.to.1);
        (lo.min(p).min(q), hi.max(p).max(q))
    });
    let height = (hi - lo).max(1.0);
    // Scaled so a plant reaches `reach` of the radius in from the rim.
    let k = r * f64::from(spec.reach.clamp(100, 950)) / 1_000.0 / height;
    let wall = f64::from(spec.wall);
    let width = |b: &Branch| {
        let by_depth = wall * 2.4 * libm::pow(0.7, f64::from(b.depth));
        by_depth.max(wall + 100.0).max(trunk(b.reach * k, wall))
    };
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
        for b in &segs {
            bands.extend(crate::tidy::stroke(place(b.from), place(b.to), width(b)));
        }
    }
    crate::tidy::holes(r, &bands, spec.wall, min_gap, grain, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidy::circle;
    use ll_core::ops::{Bool, boolean};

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

    #[test]
    fn a_branch_knows_how_far_what_grows_from_it_reaches() {
        // F[+F]F[-F]F twice over: the trunk is nine long, its first side
        // branch grows three with a fork of its own each.
        let all = branches(Preset::Tree);
        let trunk = all.iter().filter(|b| b.depth == 0);
        let trunk: Vec<f64> = trunk.map(|b| b.reach).collect();
        assert_eq!(trunk.len(), 9);
        assert!(trunk[0] >= 9.0 && trunk.windows(2).all(|w| w[0] > w[1]));
        assert!((trunk[8] - 1.0).abs() < 1e-9, "{trunk:?}");
        // Where the first side branch starts, the trunk's own reach isn't its.
        let side = all.iter().find(|b| b.depth == 1).unwrap();
        assert!((1.0..4.0).contains(&side.reach), "{side:?}");
    }

    #[test]
    fn nothing_on_a_plant_hangs_by_too_little() {
        use ll_core::hold::{Holding, weak};
        let wood = Holding {
            wall: 2_500.0,
            least: 2_000.0,
            grain_milli: 1_000,
            along_x: true,
        };
        for (preset, copies) in [(Preset::Fern, 5), (Preset::Tree, 3), (Preset::Bush, 3)] {
            let spec = Spec {
                diameter: 290_000,
                rim: 18_000,
                preset,
                copies,
                turn: 0.0,
                reach: 950,
                wall: 2_500,
            };
            let h = holes(&spec, 2_500, &Grain::PLY, 10).unwrap();
            let left = boolean(&[circle(145_000.0)], &h, Bool::Difference).unwrap();
            assert_eq!(weak(&left, &wood), [], "{preset:?}");
        }
    }
}
