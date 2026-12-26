//! `sdf`: shapes as signed distance fields (PLAN §4's shader / SDF graph,
//! M3b), written as a small expression and cut at iso-levels.
//!
//! - **The graph** is written as nested calls, lengths in mm, angles in
//!   degrees, e.g. `polar(6, move(40, 0, star(5, 18, 8)))`:
//!   - primitives: `circle(r)`, `box(w, h)` or `box(w, h, r)` (rounded),
//!     `polygon(n, r)` (regular, circumradius r), `star(n, ro, ri)` (n
//!     points, outer and inner radii), `line(x1, y1, x2, y2, w)` (a
//!     capsule `w` wide);
//!   - combining: `union(a, b, …)`, `intersect(a, b, …)`, `subtract(a,
//!     b)` (a less b), `smooth(k, a, b, …)` (a union blended over k mm),
//!     `ring(w, a)` (a's outline as a band w wide);
//!   - placing: `move(x, y, a)`, `turn(deg, a)`, `scale(s, a)`,
//!     `mirror(a)` (a and its mirror image), `polar(n, a)` (a repeated n
//!     times round the centre), `grid(dx, dy, a)` (repeated on a lattice),
//!     `twist(deg, a)` (turned `deg` more for every 10 mm out), `fit(r, a)`
//!     (a as drawn for a window r mm in radius, scaled to the piece's and,
//!     in a shape of one's own, put where there's most room); a repeat
//!     unions each copy with its neighbours exactly, so copies may reach
//!     into the next sector or cell;
//!   - fields (scaled to read as distances near their level): `waves(k,
//!     spread, λ)` (interference from k sources), `chladni(n, m)` (a
//!     plate's two modes subtracted), `julia(x, y, size)` (the filled
//!     Julia set of c = x + yi, `size` mm a unit of the plane, as its
//!     distance estimate ½·G/|∇G|; connected sets only).
//! - **Iso-level windows:** a window is the region {f ≤ level}; for a true
//!   distance field, level ℓ is the shape grown by ℓ (shrunk if negative),
//!   so windows at rising levels nest.
//! - **Adaptive sampling** ([`crate::nearby`]): f on a 0.25 mm grid, but
//!   only in the 2 mm squares the level could cross, by a bound on how fast
//!   f changes carried up the graph (1 for distances, more under a twist or
//!   a field), and there only of the parts near the square; the other nodes
//!   take their square's side. Each crossing is then found on f itself.
//! - **Cleaning:** the windows are opened by g/2, the wood cut back to a
//!   wall where it's thinner and any loose piece bridged, as the field
//!   families are, and points of wood where two grown parts overlap are
//!   rounded to about half a wall; a layer over [`MAX_NODES`] vertices is
//!   thinned harder.
//!
//! Lengths are µm inside (the expression's mm are scaled on parsing); the
//! piece is centred on (0, 0), the expression's y up the piece.

use crate::field::region;
use crate::lace::{circle, round};
use crate::level::Levels;
use crate::nearby::{Part, Sampled};
use crate::room::Room;
use crate::web::HOLE_MIN;
use ll_core::bridge::{bridge_and_round, cut_back_thin};
use ll_core::flatten::flatten;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};

/// The default shape, drawn for a 200 mm piece: six five-pointed stars
/// round a disc, blended into it.
pub const DEFAULT: &str = "smooth(6, polar(6, move(44, 0, star(5, 20, 9))), circle(24))";

/// The same drawn for that piece's window, 82 mm in radius, and scaled to
/// another's.
pub const OWN: &str = "fit(82, smooth(6, polar(6, move(44, 0, star(5, 20, 9))), circle(24)))";

/// The most vertices a layer's windows may have before they're thinned
/// harder.
pub const MAX_NODES: usize = 40_000;

/// One node of the graph.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A disc of radius r.
    Circle(f64),
    /// A box w × h with corner radius r.
    Box(f64, f64, f64),
    /// A regular n-gon of circumradius r.
    Polygon(u32, f64),
    /// An n-pointed star, outer and inner radii.
    Star(u32, f64, f64),
    /// A capsule from (x1, y1) to (x2, y2), w wide.
    Line((f64, f64), (f64, f64), f64),
    /// Union.
    Union(Vec<Node>),
    /// Intersection.
    Intersect(Vec<Node>),
    /// The first less the second.
    Subtract(Box<Node>, Box<Node>),
    /// A smooth union over k.
    Smooth(f64, Vec<Node>),
    /// The outline as a band w wide.
    Ring(f64, Box<Node>),
    /// Moved by (x, y).
    Move(f64, f64, Box<Node>),
    /// Turned, radians (counter-clockwise as seen).
    Turn(f64, Box<Node>),
    /// Scaled.
    Scale(f64, Box<Node>),
    /// Drawn for a window of this radius, and scaled to the one there is.
    Fit(f64, Box<Node>),
    /// Mirrored left to right.
    Mirror(Box<Node>),
    /// Repeated n times round the centre.
    Polar(u32, Box<Node>),
    /// Repeated on a lattice dx × dy.
    Grid(f64, f64, Box<Node>),
    /// Turned `k` radians more for every µm out.
    Twist(f64, Box<Node>),
    /// Interference: k sources, spread, wavelength.
    Waves(u32, f64, f64),
    /// A plate's modes n, m subtracted, over a plate of half-width h.
    Chladni(u32, u32),
    /// A filled Julia set: c, and µm a unit of the plane.
    Julia((f64, f64), f64),
}

/// Why an expression didn't parse.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ParseError(pub String);

fn err<T>(why: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(why.into()))
}

/// An argument: a number or a node.
enum Arg {
    Num(f64),
    Node(Node),
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.at < self.s.len() && self.s[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.skip();
        if self.s.get(self.at) == Some(&c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn arg(&mut self, depth: u32) -> Result<Arg, ParseError> {
        self.skip();
        let start = self.at;
        let c = self.s.get(self.at).copied().unwrap_or(0);
        if c == b'-' || c == b'+' || c == b'.' || c.is_ascii_digit() {
            self.at += 1;
            while self.at < self.s.len()
                && (self.s[self.at].is_ascii_digit()
                    || self.s[self.at] == b'.'
                    || self.s[self.at] == b'e'
                    || ((self.s[self.at] == b'-' || self.s[self.at] == b'+')
                        && self.s[self.at - 1] == b'e'))
            {
                self.at += 1;
            }
            let t = std::str::from_utf8(&self.s[start..self.at]).unwrap_or("");
            return t
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(Arg::Num)
                .ok_or_else(|| ParseError(format!("`{t}` isn't a number")));
        }
        Ok(Arg::Node(self.node(depth)?))
    }

    fn node(&mut self, depth: u32) -> Result<Node, ParseError> {
        if depth > 32 {
            return err("the expression nests more than 32 deep");
        }
        self.skip();
        let start = self.at;
        while self.at < self.s.len()
            && (self.s[self.at].is_ascii_alphabetic() || self.s[self.at] == b'_')
        {
            self.at += 1;
        }
        let name = std::str::from_utf8(&self.s[start..self.at])
            .unwrap_or("")
            .to_owned();
        if name.is_empty() {
            return err(format!("expected a shape at character {}", self.at + 1));
        }
        if !self.eat(b'(') {
            return err(format!("`{name}` needs its arguments in brackets"));
        }
        let mut args = Vec::new();
        if !self.eat(b')') {
            loop {
                args.push(self.arg(depth + 1)?);
                if self.eat(b')') {
                    break;
                }
                if !self.eat(b',') {
                    return err(format!(
                        "`{name}`: expected , or ) at character {}",
                        self.at + 1
                    ));
                }
            }
        }
        build(&name, args)
    }
}

/// mm to µm.
fn um(v: f64) -> f64 {
    v * 1000.0
}

fn build(name: &str, args: Vec<Arg>) -> Result<Node, ParseError> {
    let mut nums = Vec::new();
    let mut nodes = Vec::new();
    for a in args {
        match a {
            Arg::Num(v) if nodes.is_empty() => nums.push(v),
            Arg::Num(_) => return err(format!("`{name}`: numbers come before shapes")),
            Arg::Node(n) => nodes.push(n),
        }
    }
    let want = |n: usize, m: usize, usage: &str| -> Result<(), ParseError> {
        if nums.len() == n && nodes.len() == m {
            Ok(())
        } else {
            err(format!("`{name}` takes {usage}"))
        }
    };
    let pos = |v: f64, what: &str| -> Result<f64, ParseError> {
        if v > 0.0 {
            Ok(v)
        } else {
            err(format!("`{name}`: {what} must be more than 0"))
        }
    };
    let count = |v: f64, lo: u32, hi: u32| -> Result<u32, ParseError> {
        let k = libm::round(v);
        if k >= f64::from(lo) && k <= f64::from(hi) && (k - v).abs() < 1e-9 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "checked range"
            )]
            let k = k as u32;
            Ok(k)
        } else {
            err(format!(
                "`{name}`: the count must be a whole number from {lo} to {hi}"
            ))
        }
    };
    let one = |nodes: &mut Vec<Node>| Box::new(nodes.remove(0));
    Ok(match name {
        "circle" => {
            want(1, 0, "(r)")?;
            Node::Circle(um(pos(nums[0], "r")?))
        }
        "box" => {
            if !(nums.len() == 2 || nums.len() == 3) || !nodes.is_empty() {
                return err("`box` takes (w, h) or (w, h, r)");
            }
            let (w, h) = (pos(nums[0], "w")?, pos(nums[1], "h")?);
            let r = nums
                .get(2)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, w.min(h) / 2.0);
            Node::Box(um(w), um(h), um(r))
        }
        "polygon" => {
            want(2, 0, "(n, r)")?;
            Node::Polygon(count(nums[0], 3, 64)?, um(pos(nums[1], "r")?))
        }
        "star" => {
            want(3, 0, "(n, outer, inner)")?;
            let (ro, ri) = (pos(nums[1], "outer")?, pos(nums[2], "inner")?);
            if ri >= ro {
                return err("`star`: the inner radius must be under the outer");
            }
            Node::Star(count(nums[0], 3, 64)?, um(ro), um(ri))
        }
        "line" => {
            want(5, 0, "(x1, y1, x2, y2, w)")?;
            Node::Line(
                (um(nums[0]), um(nums[1])),
                (um(nums[2]), um(nums[3])),
                um(pos(nums[4], "w")?),
            )
        }
        "union" | "intersect" => {
            if !nums.is_empty() || nodes.is_empty() {
                return err(format!("`{name}` takes one or more shapes"));
            }
            if name == "union" {
                Node::Union(nodes)
            } else {
                Node::Intersect(nodes)
            }
        }
        "subtract" => {
            want(0, 2, "(a, b): a less b")?;
            let a = one(&mut nodes);
            Node::Subtract(a, one(&mut nodes))
        }
        "smooth" => {
            if nums.len() != 1 || nodes.is_empty() {
                return err("`smooth` takes (k, a, b, …)");
            }
            Node::Smooth(um(pos(nums[0], "k")?), nodes)
        }
        "ring" => {
            want(1, 1, "(w, a)")?;
            Node::Ring(um(pos(nums[0], "w")?), one(&mut nodes))
        }
        "move" => {
            want(2, 1, "(x, y, a)")?;
            Node::Move(um(nums[0]), um(nums[1]), one(&mut nodes))
        }
        "turn" => {
            want(1, 1, "(degrees, a)")?;
            Node::Turn(nums[0].to_radians(), one(&mut nodes))
        }
        "scale" => {
            want(1, 1, "(s, a)")?;
            Node::Scale(pos(nums[0], "s")?, one(&mut nodes))
        }
        "fit" => {
            want(1, 1, "(r, a): a as drawn for a window r mm in radius")?;
            Node::Fit(um(pos(nums[0], "r")?), one(&mut nodes))
        }
        "mirror" => {
            want(0, 1, "(a)")?;
            Node::Mirror(one(&mut nodes))
        }
        "polar" => {
            want(1, 1, "(n, a)")?;
            Node::Polar(count(nums[0], 1, 96)?, one(&mut nodes))
        }
        "grid" => {
            want(2, 1, "(dx, dy, a)")?;
            Node::Grid(
                um(pos(nums[0], "dx")?),
                um(pos(nums[1], "dy")?),
                one(&mut nodes),
            )
        }
        "twist" => {
            want(1, 1, "(degrees per 10 mm, a)")?;
            Node::Twist(nums[0].to_radians() / 10_000.0, one(&mut nodes))
        }
        "waves" => {
            want(3, 0, "(k, spread, wavelength)")?;
            Node::Waves(
                count(nums[0], 1, 12)?,
                um(nums[1].max(0.0)),
                um(pos(nums[2], "wavelength")?),
            )
        }
        "julia" => {
            want(3, 0, "(x, y, size): c = x + yi, size mm a unit")?;
            let c = (nums[0], nums[1]);
            if !crate::julia::connected(c) {
                return err(
                    "`julia`: that c's set is dust (outside the Mandelbrot set); pick c inside it",
                );
            }
            Node::Julia(c, um(pos(nums[2], "size")?))
        }
        "chladni" => {
            want(2, 0, "(n, m)")?;
            let (n, m) = (count(nums[0], 1, 16)?, count(nums[1], 1, 16)?);
            if n == m {
                return err("`chladni`: the two modes must differ");
            }
            Node::Chladni(n, m)
        }
        other => return err(format!("unknown shape `{other}`")),
    })
}

/// Parses an expression (see the module notes).
pub fn parse(text: &str) -> Result<Node, ParseError> {
    let mut p = Parser {
        s: text.as_bytes(),
        at: 0,
    };
    let n = p.node(0)?;
    p.skip();
    if p.at != p.s.len() {
        return err(format!(
            "unexpected text after the shape, at character {}",
            p.at + 1
        ));
    }
    Ok(n)
}

#[cfg(test)]
impl Node {
    /// f at `p` (µm, y up), with `r_max` the reach the fields scale to.
    pub(crate) fn eval(&self, p: (f64, f64), r_max: f64) -> f64 {
        Part::of(self, &Room::round(r_max)).eval(p)
    }
}

/// How `shape`'s levels share the window of a piece.
pub(crate) fn levels(shape: &Node, room: &Room) -> Levels {
    let shape = Part::of(shape, room);
    Levels::of(room.places(), |(x, y)| shape.eval((x, -y)))
}

/// The windows {f ≤ `level`} in a piece's window, cleaned (see the module
/// notes). `level` is µm; `f` evaluates in the expression's frame (y up).
#[expect(
    clippy::too_many_arguments,
    reason = "the field's level and the cutting rules"
)]
pub(crate) fn windows(
    shape: &Node,
    level: f64,
    room: &Room,
    diameter: i32,
    wall: i32,
    gap: i32,
    tol: i32,
    cover: Option<&[Shape]>,
) -> Result<Vec<Shape>, OpError> {
    let fine = (f64::from(wall.min(gap)) / 10.0).clamp(150.0, 400.0);
    let r_win = room.reach;
    let field = Sampled::new(&Part::of(shape, room), level, r_win, fine);
    let loops = field.grid.loops(0.0, Some(&|x, y| field.at(x, y)));
    let mut simplify = f64::from(tol);
    let mut w = region(&loops, simplify)?;
    while w.iter().flatten().map(Vec::len).sum::<usize>() > MAX_NODES && simplify < 100.0 {
        simplify *= 2.0;
        w = region(&loops, simplify)?;
    }
    let disc = vec![flatten(&circle(0, 0, 2 * round(r_win), false), tol)];
    let w = boolean(&w, &[disc], Bool::Intersect)?;
    // Opened by g/2: no part of a hole narrower than g.
    let rg = gap / 2 + crate::tidy::past(tol);
    let w: Vec<Shape> = offset(&offset(&w, -rg, tol)?, rg, tol)?
        .into_iter()
        .filter(|s| total_area2(std::slice::from_ref(s)) / 2 >= HOLE_MIN)
        .collect();
    let sheet: Vec<Shape> = vec![vec![flatten(&circle(0, 0, diameter, false), tol)]];
    let w = cut_back_thin(&sheet, &w, wall, rg, HOLE_MIN, tol)?;
    // Bridged, cut back round the bars and, where two grown parts overlap
    // and the wood between them comes to a point, rounded.
    bridge_and_round(
        &sheet,
        &w,
        wall,
        rg,
        HOLE_MIN,
        f64::from(diameter),
        cover.map(|c| (c, gap)),
        tol,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::validate::{connectivity, min_gap, min_width};

    #[test]
    fn a_figure_is_fitted_to_its_window() {
        let disc = parse("fit(82, circle(41))").unwrap();
        // Half of any round window.
        assert!(disc.eval((20_000.0, 0.0), 40_000.0).abs() < 1e-6);
        assert!(disc.eval((0.0, 60_000.0), 120_000.0).abs() < 1e-6);
        // In a shape of one's own it's in the middle of the largest circle.
        let l = [
            (-100, -100),
            (0, -100),
            (0, 0),
            (100, 0),
            (100, 100),
            (-100, 100),
        ];
        let um = |v: i64| ll_model::units::Um::new_checked(v).unwrap();
        let outline = ll_model::project::Outline::Silhouette {
            w: um(200_000),
            h: um(200_000),
            frame: um(10_000),
            points: std::sync::Arc::new(l.map(|(x, y)| (x * 1_000, y * 1_000)).to_vec()),
            regions: std::sync::Arc::default(),
        };
        let room = Room::of(&outline, 10_000);
        assert!(room.at.0 < -20_000.0 && room.at.1 > 20_000.0, "{room:?}");
        let part = Part::of(&disc, &room);
        assert!((part.eval((room.at.0, -room.at.1)) + room.r / 2.0).abs() < 1.0);
    }

    #[test]
    fn expressions_parse_or_say_why() {
        assert_eq!(parse("circle(10)").unwrap(), Node::Circle(10_000.0));
        let n = parse(" polar( 6, move(40, 0, star(5, 18, 8)) ) ").unwrap();
        assert!(matches!(n, Node::Polar(6, _)));
        for bad in [
            "circle()",
            "circle(-2)",
            "star(5, 8, 18)",
            "polygon(2.5, 10)",
            "blob(3)",
            "union()",
            "circle(10) circle(4)",
            "move(1, circle(3), 2)",
        ] {
            assert!(parse(bad).is_err(), "{bad} parsed");
        }
    }

    #[test]
    fn primitives_are_distances() {
        let probe = |n: &Node, p: (f64, f64), want: f64| {
            let d = n.eval(p, 100_000.0);
            assert!((d - want).abs() < 1e-6, "{n:?} at {p:?}: {d} not {want}");
        };
        probe(
            &parse("circle(10)").unwrap(),
            (13_000.0, 4_000.0),
            libm::hypot(13_000.0, 4_000.0) - 10_000.0,
        );
        let b = parse("box(20, 10)").unwrap();
        probe(&b, (0.0, 0.0), -5_000.0);
        probe(&b, (13_000.0, 0.0), 3_000.0);
        probe(&b, (13_000.0, 9_000.0), libm::hypot(3_000.0, 4_000.0));
        // A hexagon of circumradius 10: the apothem 8.66 straight out from
        // an edge's middle (at 30°), the corner 10 out at 0°.
        let h = parse("polygon(6, 10)").unwrap();
        let a = 10_000.0 * libm::cos(core::f64::consts::PI / 6.0);
        let t = core::f64::consts::PI / 6.0;
        probe(
            &h,
            (12_000.0 * libm::cos(t), 12_000.0 * libm::sin(t)),
            12_000.0 - a,
        );
        probe(&h, (10_000.0, 0.0), 0.0);
        let s = parse("star(5, 20, 8)").unwrap();
        assert!(s.eval((0.0, 0.0), 1.0) < 0.0);
        assert!(s.eval((19_000.0, 0.0), 1.0) < 0.0, "inside a point");
        assert!(s.eval((21_000.0, 0.0), 1.0) > 0.0);
        probe(&s, (20_000.0, 0.0), 0.0);
        // Unions take the nearer, subtraction carves.
        let u = parse("union(circle(5), move(20, 0, circle(5)))").unwrap();
        probe(&u, (10_000.0, 0.0), 5_000.0);
        let d = parse("subtract(circle(10), circle(4))").unwrap();
        probe(&d, (0.0, 0.0), 4_000.0);
        probe(&d, (7_000.0, 0.0), -3_000.0);
        // Polar repeat: six copies, the one at 60° the same as at 0°.
        let p = parse("polar(6, move(30, 0, circle(5)))").unwrap();
        let t = core::f64::consts::PI / 3.0;
        probe(
            &p,
            (30_000.0 * libm::cos(t), 30_000.0 * libm::sin(t)),
            -5_000.0,
        );
    }

    #[test]
    fn grown_parts_that_overlap_stay_strong_across_the_grain() {
        // The default shape at 120 mm grown 5 mm: neighbouring stars
        // overlap, and the wood between them came to a right-angled point
        // that walnut's grain check (1.5 × 2.2 mm along x) flagged.
        let shape =
            parse("scale(0.6, smooth(6, polar(6, move(44, 0, star(5, 20, 9))), circle(24)))")
                .unwrap();
        let outline = circle(0, 0, 120_000, true);
        let w = windows(
            &shape,
            5_000.0,
            &Room::round(42_000.0),
            120_000,
            3_500,
            2_500,
            10,
            None,
        )
        .unwrap();
        let m = cut_holes(std::slice::from_ref(&outline), &[], 10, 2_500)
            .unwrap()
            .material;
        let m = boolean(&m, &w, Bool::Difference).unwrap();
        for along_x in [true, false] {
            let f = ll_core::validate::min_width_grain(&m, 2_200, 1_500, along_x, 10).unwrap();
            assert!(
                f.is_empty(),
                "grain along x {along_x}: {:?}",
                f.iter().map(|x| x.at).collect::<Vec<_>>()
            );
        }
        // A copy reaching into the next sector unions exactly: on the seam
        // between two neighbours, the nearer edge wins.
        let p = parse("polar(4, move(30, 0, circle(25)))").unwrap();
        let on_seam = (30_000.0 / 2.0_f64.sqrt(), 30_000.0 / 2.0_f64.sqrt());
        let want = libm::hypot(on_seam.0 - 30_000.0, on_seam.1) - 25_000.0;
        assert!((p.eval(on_seam, 1.0) - want).abs() < 1e-6);
    }

    #[test]
    fn a_julia_node_reads_as_a_distance_to_the_set() {
        let n = parse("julia(-0.122561, 0.744862, 30)").unwrap();
        assert!(
            n.eval((0.0, 0.0), 1.0).abs() < 1e-9,
            "the critical point is in the set"
        );
        // Far out, ½·G/|∇G| ≈ ½·|z|·log|z|, in µm.
        let far = n.eval((300_000.0, 0.0), 1.0);
        let z = 10.0_f64;
        assert!(
            (far / (0.5 * z * libm::log(z) * 30_000.0) - 1.0).abs() < 0.02,
            "{far}"
        );
        assert!(parse("julia(0.285, 0.01, 30)").is_err(), "dust is refused");
        let w = windows(
            &n,
            3_000.0,
            &Room::round(88_000.0),
            200_000,
            2_500,
            2_500,
            10,
            None,
        )
        .unwrap();
        assert!(!w.is_empty());
    }

    #[test]
    fn windows_at_rising_levels_nest_and_cut_clean() {
        let shape = parse("polar(6, move(40, 0, star(5, 18, 8)))").unwrap();
        let outline = circle(0, 0, 200_000, true);
        let mut ahead: Option<Vec<Shape>> = None;
        for level in [9_000.0, 4_000.0, 0.0] {
            let w = windows(
                &shape,
                level,
                &Room::round(88_000.0),
                200_000,
                2_500,
                2_500,
                10,
                None,
            )
            .unwrap();
            assert!(!w.is_empty());
            let m = cut_holes(std::slice::from_ref(&outline), &[], 10, 2_500)
                .unwrap()
                .material;
            let m = boolean(&m, &w, Bool::Difference).unwrap();
            assert!(connectivity(&m).is_empty(), "level {level} falls apart");
            assert!(
                min_width(&m, 2_400, 10).unwrap().is_empty(),
                "level {level}: thin walls"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "level {level}: narrow gaps"
            );
            if let Some(a) = &ahead {
                let out = boolean(&w, a, Bool::Difference).unwrap();
                assert!(total_area2(&out) / 2 < 1_000_000, "level {level} pokes out");
            }
            ahead = Some(w);
        }
        // A ring makes an island of its middle: bridged back.
        let ring = parse("ring(8, circle(30))").unwrap();
        let w = windows(
            &ring,
            0.0,
            &Room::round(88_000.0),
            200_000,
            2_500,
            2_500,
            10,
            None,
        )
        .unwrap();
        let m = cut_holes(std::slice::from_ref(&outline), &[], 10, 2_500)
            .unwrap()
            .material;
        let m = boolean(&m, &w, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "the ring's middle came loose");
    }
}
