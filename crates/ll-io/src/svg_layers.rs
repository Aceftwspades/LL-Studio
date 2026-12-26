//! Bring-your-own layers (PLAN M6, v2.1 §6.4): the layers of a layered
//! piece drawn in another program, read from SVG at their true size.
//!
//! - **Units:** the file's width and height (mm, cm, in, pt, px) over its
//!   viewBox; px and unitless at 96 per inch, or 72 in Illustrator's files
//!   and 90 in an old Inkscape's ([`Dpi`]). Every transform, nested group
//!   and `<use>` applies.
//! - **Shapes:** `path` (every command; curves flattened within 0.01 mm),
//!   `polygon`, `polyline`, `line`, `rect`, `circle`, `ellipse`. Text and
//!   images are reported and left out. A clip path of one convex shape (a
//!   rectangle, circle, ellipse or convex polygon: an artboard crop, a
//!   round window) is applied as a boolean: closed cuts under it are cut
//!   to it, open lines keep their runs inside it. Masks, and clips of
//!   several or concave shapes, are reported and not applied.
//! - **Cut lines:** a laser file's lines are often open pieces. An open
//!   piece whose ends meet within [`SNAP`], or pieces that chain end to end
//!   within it, close into rings; anything left open is reported.
//! - **Layers:** Inkscape layers (`inkscape:groupmode="layer"`) by their
//!   labels; else each top-level group (Illustrator's layers), or each named
//!   one in a group that holds the whole drawing; else the whole file is one
//!   layer, unless its outer cut lines are two or more
//!   matching outlines apart from each other: then they're layers laid out
//!   side by side, a layer each (with what's inside it), in reading order
//!   (the top left one at the back), lined up by their outlines' boxes.
//!   [`read_files`] takes one file per layer.
//! - **Hidden** parts are left out and told of, as are shapes with neither a
//!   fill nor a line; a hidden layer is read and marked as such.
//! - **Solid and hole** come from nesting: within a layer the rings are
//!   read even–odd (the outline solid, a hole in it, an island in the
//!   hole…), whatever the file's fill says, as a laser's cut lines mean.
//!
//! Coordinates stay the drawing's (y down, µm), so layers drawn on one page
//! stay registered.

use crate::svg_doc::{Drawing, Page, Paint, Under, lines, page};
use crate::svg_import::{P, apply, numbers};
use ll_model::words::count;
use roxmltree::{Document, Node};

/// Open ends this close join, mm (PLAN v2.1 §6.4).
pub const SNAP: f64 = 0.2;
/// Curves are flattened within this, mm.
const TOL: f64 = 0.01;
const INKSCAPE: &str = "http://www.inkscape.org/namespaces/inkscape";
/// Affinity Designer's.
const SERIF: &str = "http://www.serif.com/";

/// How large a px is, in a file whose size is in px or that has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dpi {
    /// 96 to the inch: the SVG standard, browsers and Inkscape.
    #[default]
    Css,
    /// 90: Inkscape before 0.92 (2017).
    OldInkscape,
    /// 72: Adobe Illustrator, whose px are points.
    Illustrator,
}

impl Dpi {
    /// All of them, the smallest px first.
    pub const ALL: [Self; 3] = [Self::Css, Self::OldInkscape, Self::Illustrator];

    /// How many px make an inch.
    pub const fn per_inch(self) -> u32 {
        match self {
            Self::Css => 96,
            Self::OldInkscape => 90,
            Self::Illustrator => 72,
        }
    }

    fn mm_per_px(self) -> f64 {
        25.4 / f64::from(self.per_inch())
    }

    /// What a px is in `d`, by the program that wrote it last.
    fn of(d: &Drawing<'_, '_>) -> Self {
        let root = d.doc.root_element();
        if let Some(version) = root.attribute((INKSCAPE, "version")) {
            let old = numbers(version).first().is_some_and(|v| *v < 0.92);
            return if old { Self::OldInkscape } else { Self::Css };
        }
        // Its two ways to write a file: one says so in a comment, the other
        // keeps its layers' names in `data-name`.
        let says = |c: Node<'_, '_>| {
            c.is_comment() && c.text().is_some_and(|t| t.contains("Adobe Illustrator"))
        };
        let names = |n: Node<'_, '_>| n.attribute("data-name").is_some();
        if d.doc.descendants().any(says) || names(root) || root.children().any(names) {
            return Self::Illustrator;
        }
        Self::Css
    }
}

/// How a drawing is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    /// How large a px is; none: what it is in the program that wrote the
    /// file.
    pub dpi: Option<Dpi>,
    /// How many times larger it will be made: its curves are read that much
    /// finer.
    pub larger: f64,
}

impl Default for How {
    fn default() -> Self {
        Self {
            dpi: None,
            larger: 1.0,
        }
    }
}

/// How many times finer to read the curves of a drawing `own` µm wide that's
/// made `across`: doubled as often as it takes, so that a size that's only a
/// little different doesn't have it read anew.
pub fn finer(own: i32, across: i32) -> f64 {
    let mut k = 1;
    while k < 64 && i64::from(own.max(1)) * i64::from(k) < i64::from(across) {
        k *= 2;
    }
    f64::from(k)
}

impl How {
    /// How large the units of `d` are, and a px in it.
    fn page(self, d: &Drawing<'_, '_>) -> (Page, Dpi) {
        let dpi = self.dpi.unwrap_or_else(|| Dpi::of(d));
        (page(&d.doc.root_element(), dpi.mm_per_px()), dpi)
    }
}

/// One layer as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerIn {
    /// Its name: the layer's label, the group's id, or the file's.
    pub name: String,
    /// Its rings, µm, y down, in the drawing's place: read even–odd.
    pub rings: Vec<Vec<(i32, i32)>>,
    /// Open pieces that were closed (ends met, or pieces chained).
    pub closed: usize,
    /// Open pieces left out (their ends meet nothing within [`SNAP`]).
    pub open: usize,
    /// Cuts drawn twice (or more), kept once: read even–odd, a line drawn
    /// twice would cancel itself out.
    pub doubles: usize,
    /// It's hidden in the drawing.
    pub hidden: bool,
}

/// What a file gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layers {
    /// The layers, in the file's order (back first for Inkscape, whose
    /// first layer is the bottom one).
    pub layers: Vec<LayerIn>,
    /// What was left out or assumed, in words.
    pub notes: Vec<String>,
    /// How large a px was taken to be, if the drawing's size goes by that.
    pub px: Option<Dpi>,
}

/// Why a file couldn't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LayersError {
    /// Not XML.
    #[error("not a readable SVG: {0}")]
    Xml(String),
    /// No closed shape anywhere.
    #[error("the SVG has no shape that closes into a ring")]
    Empty,
}

/// A shape as found: its points (mm, y down), whether it's closed.
struct Piece {
    pts: Vec<P>,
    closed: bool,
}

/// What a walk collects: shapes, and how many of each thing left out.
#[derive(Default)]
struct Found {
    pieces: Vec<Piece>,
    text: usize,
    images: usize,
    /// Clip paths or masks not applied.
    clips: usize,
    /// Clip paths applied.
    clipped: usize,
    /// Hidden parts.
    hidden: usize,
    /// Shapes with neither a fill nor a line.
    bare: usize,
}

impl Found {
    /// Adds how many things `other` left out.
    fn count_in(&mut self, other: &Self) {
        self.text += other.text;
        self.images += other.images;
        self.clips += other.clips;
        self.clipped += other.clipped;
        self.hidden += other.hidden;
        self.bare += other.bare;
    }
}

/// Whether ring `r` (closed, 3 points or more) is convex, and if so the
/// sign of its turn (+1 or −1).
fn convex(r: &[P]) -> Option<f64> {
    let n = r.len();
    if n < 3 {
        return None;
    }
    let mut turn: i8 = 0;
    for k in 0..n {
        let (a, b, c) = (r[k], r[(k + 1) % n], r[(k + 2) % n]);
        let x = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
        if x.abs() <= 1e-12 {
            continue;
        }
        let sx = if x > 0.0 { 1 } else { -1 };
        if turn == 0 {
            turn = sx;
        } else if sx != turn {
            return None;
        }
    }
    (turn != 0).then_some(f64::from(turn))
}

/// How far `p` is inside the edge `a`→`b` of a convex ring turning `turn`
/// (positive inside).
fn side(a: P, b: P, p: P, turn: f64) -> f64 {
    turn * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0))
}

/// Closed ring `r` cut to the convex ring `clip` (Sutherland–Hodgman). A
/// ring that leaves and comes back gets zero-width runs along the clip's
/// edge, which the even–odd reading drops.
fn clip_ring(r: &[P], clip: &[P], turn: f64) -> Vec<P> {
    let mut out = r.to_vec();
    let n = clip.len();
    for k in 0..n {
        let (a, b) = (clip[k], clip[(k + 1) % n]);
        let input = std::mem::take(&mut out);
        let m = input.len();
        for i in 0..m {
            let (p, q) = (input[i], input[(i + 1) % m]);
            let (sp, sq) = (side(a, b, p, turn), side(a, b, q, turn));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// Open line `l` cut to the convex ring `clip` (Cyrus–Beck): the runs of
/// it inside.
fn clip_line(l: &[P], clip: &[P], turn: f64) -> Vec<Vec<P>> {
    let n = clip.len();
    let mut runs: Vec<Vec<P>> = Vec::new();
    let mut joined = false;
    for w in l.windows(2) {
        let (p, q) = (w[0], w[1]);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for k in 0..n {
            let (a, b) = (clip[k], clip[(k + 1) % n]);
            let (sp, sq) = (side(a, b, p, turn), side(a, b, q, turn));
            if sp < 0.0 && sq < 0.0 {
                t0 = 1.0;
                t1 = 0.0;
                break;
            }
            if sp < 0.0 {
                t0 = t0.max(sp / (sp - sq));
            } else if sq < 0.0 {
                t1 = t1.min(sp / (sp - sq));
            }
        }
        if t0 >= t1 {
            joined = false;
            continue;
        }
        let at = |t: f64| (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
        if joined && t0 <= 0.0 {
            if let Some(r) = runs.last_mut() {
                r.push(at(t1));
            }
        } else {
            runs.push(vec![at(t0), at(t1)]);
        }
        joined = t1 >= 1.0;
    }
    runs
}

/// The one convex ring of the clip path `url(#id)` on an element that
/// stands `at`, in drawing mm; `None` if it isn't that (a mask, a clip in
/// bounding-box units, several shapes, a concave one).
fn clip_of(d: &Drawing<'_, '_>, url: &str, at: &Under, scale: f64) -> Option<(Vec<P>, f64)> {
    let id = url.trim().strip_prefix("url(")?.strip_suffix(')')?;
    let id = id
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .strip_prefix('#')?;
    let c = d.by_id(id).filter(|c| c.tag_name().name() == "clipPath")?;
    if c.attribute("clipPathUnits") == Some("objectBoundingBox") {
        return None;
    }
    let paint = Paint::ANY;
    let at = d.at(&c, &Under { paint, ..*at });
    let mut f = Found::default();
    for k in c.children().filter(Node::is_element) {
        walk(d, k, &at, scale, &mut f);
    }
    let [one] = f.pieces.as_slice() else {
        return None;
    };
    if !one.closed {
        return None;
    }
    let mut r = one.pts.clone();
    if r.len() > 1 && r.first() == r.last() {
        r.pop();
    }
    convex(&r).map(|turn| (r, turn))
}

/// What's drawn under `n`, which stands under `over`, where it's shown.
fn walk(d: &Drawing<'_, '_>, n: Node<'_, '_>, over: &Under, scale: f64, out: &mut Found) {
    if d.hides(&n) {
        out.hidden += 1;
    } else {
        within(d, n, over, scale, out);
    }
}

/// [`walk`] for an element that may itself be hidden.
fn within(d: &Drawing<'_, '_>, n: Node<'_, '_>, over: &Under, scale: f64, out: &mut Found) {
    if over.depth > 64 {
        return; // a `use` loop
    }
    let at = d.at(&n, over);
    if d.cut_by(&n, "mask").is_some() {
        out.clips += 1;
    }
    if let Some(url) = d.cut_by(&n, "clip-path") {
        if let Some((clip, turn)) = clip_of(d, url, &at, scale) {
            // What's under the clip, cut to it: closed rings stay closed
            // (their part inside), open lines keep their runs inside.
            let mut under = Found::default();
            body(d, n, &at, scale, &mut under);
            for p in &under.pieces {
                if p.closed {
                    let r = clip_ring(&p.pts, &clip, turn);
                    if r.len() >= 3 {
                        out.pieces.push(Piece {
                            pts: r,
                            closed: true,
                        });
                    }
                } else {
                    for run in clip_line(&p.pts, &clip, turn) {
                        out.pieces.push(Piece {
                            pts: run,
                            closed: false,
                        });
                    }
                }
            }
            out.count_in(&under);
            out.clipped += 1;
            return;
        }
        out.clips += 1;
    }
    body(d, n, &at, scale, out);
}

/// The shapes of an element that stands `at`, and those of what's in it.
fn body(d: &Drawing<'_, '_>, n: Node<'_, '_>, at: &Under, scale: f64, out: &mut Found) {
    match n.tag_name().name() {
        "use" => {
            let (all, there) = d.used(&n, at);
            for t in all {
                walk(d, t, &there, scale, out);
            }
            return;
        }
        "text" | "flowRoot" => {
            out.text += 1;
            return;
        }
        "image" => {
            out.images += 1;
            return;
        }
        "defs" | "clipPath" | "mask" | "symbol" | "pattern" | "metadata" | "title" | "desc" => {
            return;
        }
        _ => {}
    }
    let mut own = lines(&n, Some(TOL / scale.max(1e-9)));
    if !own.is_empty() && !at.paint.shows() {
        out.bare += 1;
        own.clear();
    }
    for (pts, closed) in own {
        if pts.len() >= 2 {
            out.pieces.push(Piece {
                pts: pts.into_iter().map(|p| apply(&at.m, p)).collect(),
                closed,
            });
        }
    }
    for c in n.children().filter(Node::is_element) {
        walk(d, c, at, scale, out);
    }
}

/// Elements that draw something, or hold some that do.
const DRAWS: [&str; 15] = [
    "a", "circle", "ellipse", "flowRoot", "g", "image", "line", "path", "polygon", "polyline",
    "rect", "svg", "switch", "text", "use",
];

/// The groups that are the drawing's layers, what's beside them, and what
/// they all stand under.
type Groups<'a, 'i> = (Vec<Node<'a, 'i>>, Vec<Node<'a, 'i>>, Under);

/// More groups than a piece has layers: without names, they're no layers.
const MANY: usize = 12;

/// The drawing's layers, if it has any: Inkscape's; else its groups, if
/// there are two or more, up to [`MANY`]; else, where one group holds the
/// whole drawing (Illustrator and Affinity Designer write such), the groups
/// in that if they have names. (The parts of a motif have none.)
fn groups<'a, 'i>(d: &Drawing<'a, 'i>, over: Under) -> Option<Groups<'a, 'i>> {
    let is_layer = |n: &Node<'_, '_>| {
        n.tag_name().name() == "g" && n.attribute((INKSCAPE, "groupmode")) == Some("layer")
    };
    let (mut top, mut over) = (d.doc.root_element(), over);
    for depth in 0..16 {
        let all = top.children().filter(Node::is_element);
        let all: Vec<Node<'_, '_>> = all
            .filter(|n| DRAWS.contains(&n.tag_name().name()))
            .collect();
        let inkscape = all.iter().any(is_layer);
        let (groups, loose): (Vec<_>, Vec<_>) = all.into_iter().partition(|n| {
            if inkscape {
                is_layer(n)
            } else {
                n.tag_name().name() == "g"
            }
        });
        let named = groups.iter().all(|g| label(g).is_some());
        let are = if depth == 0 {
            named || groups.len() <= MANY
        } else {
            named && loose.is_empty()
        };
        if inkscape || groups.len() >= 2 && are {
            return Some((groups, loose, over));
        }
        let mut both = groups.iter().chain(&loose);
        let (Some(only), None) = (both.next(), both.next()) else {
            return None;
        };
        let holds = matches!(only.tag_name().name(), "g" | "a" | "svg" | "switch");
        let cut = ["clip-path", "mask"]
            .iter()
            .any(|k| d.cut_by(only, k).is_some());
        if !holds || cut || d.hides(only) {
            return None;
        }
        over = d.at(only, &over);
        top = *only;
    }
    None
}

/// What the maker of the drawing called a group: a layer's name, or an id
/// that isn't one the program made up.
fn label(g: &Node<'_, '_>) -> Option<String> {
    let own = g
        .attribute((INKSCAPE, "label"))
        .or_else(|| g.attribute((SERIF, "id")))
        .or_else(|| g.attribute("data-name"));
    if let Some(name) = own.map(str::trim).filter(|n| !n.is_empty()) {
        return Some(name.to_owned());
    }
    let name = as_typed(g.attribute("id")?);
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '-' | ' '));
    let made_up = ["g", "group", "path", "vector", "svgid", "surface"];
    let own = !name.is_empty() && !made_up.contains(&word.to_ascii_lowercase().as_str());
    own.then_some(name)
}

/// An id as the name it was made from: Illustrator writes a space as `_` and
/// other signs by their number, `_x5F_`.
fn as_typed(id: &str) -> String {
    let code = |after: &str| -> Option<(char, usize)> {
        let (hex, _) = after.strip_prefix('x')?.split_once('_')?;
        let upper = |b: u8| b.is_ascii_digit() || (b'A'..=b'F').contains(&b);
        let sign = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?;
        let is = (2..=4).contains(&hex.len()) && hex.bytes().all(upper) && !sign.is_control();
        is.then_some((sign, hex.len() + 2))
    };
    let (mut name, mut rest) = (String::new(), id);
    while let Some((before, after)) = rest.split_once('_') {
        name.push_str(before);
        let (sign, long) = code(after).unwrap_or((' ', 0));
        name.push(sign);
        rest = &after[long..];
    }
    name.push_str(rest);
    name.trim().to_owned()
}

/// Open pieces chained end to end into rings where their ends meet within
/// [`SNAP`]: (rings, how many pieces went into them, pieces left open).
fn chain(mut open: Vec<Vec<P>>) -> (Vec<Vec<P>>, usize, usize) {
    let near = |a: P, b: P| libm::hypot(a.0 - b.0, a.1 - b.1) <= SNAP;
    let mut rings = Vec::new();
    let (mut used, mut left) = (0, 0);
    while let Some(mut cur) = open.pop() {
        let mut n = 1;
        while let (Some(&first), Some(&last)) = (cur.first(), cur.last()) {
            if cur.len() >= 3 && near(first, last) {
                cur.pop();
                rings.push(cur);
                used += n;
                break;
            }
            // The piece whose end meets this one's end, turned to follow.
            let next = open.iter().position(|q| {
                q.first().is_some_and(|&a| near(a, last))
                    || q.last().is_some_and(|&b| near(b, last))
            });
            match next {
                Some(k) => {
                    let mut q = open.swap_remove(k);
                    if q.last().is_some_and(|&b| near(b, last))
                        && !q.first().is_some_and(|&a| near(a, last))
                    {
                        q.reverse();
                    }
                    cur.extend(q.into_iter().skip(1));
                    n += 1;
                }
                None => {
                    left += n;
                    break;
                }
            }
        }
    }
    (rings, used, left)
}

/// What's said about cuts drawn twice.
fn doubles_note(name: &str, n: usize) -> String {
    let n = count(n, "cut");
    format!("{name}: {n} drawn twice, kept once (the laser would cut them twice)")
}

/// What's said about clips and what's hidden.
fn clip_notes(name: &str, f: &Found) -> Vec<String> {
    let mut notes = Vec::new();
    if f.hidden > 0 {
        let n = count(f.hidden, "hidden part");
        notes.push(format!("{name}: {n} left out"));
    }
    if f.bare > 0 {
        let n = count(f.bare, "shape");
        notes.push(format!(
            "{name}: {n} left out: no fill and no line, so nothing to see"
        ));
    }
    if f.clipped > 0 {
        notes.push(format!(
            "{name}: {} applied: what's under is cut to it",
            count(f.clipped, "clip path")
        ));
    }
    if f.clips > 0 {
        notes.push(format!(
            "{name}: {} not applied (a mask, or a clip that isn't one convex shape): what's under is used whole",
            count(f.clips, "clip path or mask")
        ));
    }
    notes
}

/// One layer's pieces as rings in µm.
fn layer(name: String, pieces: Vec<Piece>) -> LayerIn {
    let (mut rings, mut open) = (Vec::new(), Vec::new());
    for p in pieces {
        if p.closed {
            rings.push(p.pts);
        } else {
            open.push(p.pts);
        }
    }
    let (chained, closed, left) = chain(open);
    rings.extend(chained);
    #[expect(clippy::cast_possible_truncation, reason = "µm of a drawing")]
    let um = |p: P| {
        (
            (p.0 * 1_000.0).round() as i32,
            (p.1 * 1_000.0).round() as i32,
        )
    };
    let rings = rings
        .into_iter()
        .map(|r| {
            let mut q: Vec<(i32, i32)> = r.into_iter().map(um).collect();
            q.dedup();
            if q.len() > 1 && q.first() == q.last() {
                q.pop();
            }
            q
        })
        .filter(|q| q.len() >= 3)
        .collect();
    let (rings, doubles) = drop_doubles(rings);
    LayerIn {
        name,
        rings,
        closed,
        open: left,
        doubles,
        hidden: false,
    }
}

/// Two cuts this close (µm) everywhere are one line drawn twice.
const SAME_LINE: i64 = 20;

/// Squared distance from `p` to the segment `a`–`b`, µm².
fn dist2(p: (i32, i32), a: (i32, i32), b: (i32, i32)) -> f64 {
    let (px, py) = (f64::from(p.0), f64::from(p.1));
    let (ax, ay) = (f64::from(a.0), f64::from(a.1));
    let (dx, dy) = (f64::from(b.0) - ax, f64::from(b.1) - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (ax + t * dx - px, ay + t * dy - py);
    ex * ex + ey * ey
}

/// Whether rings `a` and `b` are the same line, drawn twice (either way
/// round, from any start): boxes within [`SAME_LINE`], areas within 0.1%,
/// and every point of each within [`SAME_LINE`] of the other.
fn same_line(a: &[(i32, i32)], b: &[(i32, i32)]) -> bool {
    let (ba, bb) = (bbox(a), bbox(b));
    let near = |x: i32, y: i32| (i64::from(x) - i64::from(y)).abs() <= SAME_LINE;
    if !(near(ba.0, bb.0) && near(ba.1, bb.1) && near(ba.2, bb.2) && near(ba.3, bb.3)) {
        return false;
    }
    let (aa, ab) = (area2(a).abs(), area2(b).abs());
    if (aa - ab).abs() * 1_000 > aa.max(1) {
        return false;
    }
    #[expect(clippy::cast_precision_loss, reason = "µm, small")]
    let tol2 = (SAME_LINE * SAME_LINE) as f64;
    let on = |p: (i32, i32), r: &[(i32, i32)]| {
        let n = r.len();
        (0..n).any(|k| dist2(p, r[k], r[(k + 1) % n]) <= tol2)
    };
    a.iter().all(|&p| on(p, b)) && b.iter().all(|&p| on(p, a))
}

/// `rings` less any that repeat an earlier one; and how many were dropped.
fn drop_doubles(rings: Vec<Vec<(i32, i32)>>) -> (Vec<Vec<(i32, i32)>>, usize) {
    let mut kept: Vec<Vec<(i32, i32)>> = Vec::with_capacity(rings.len());
    let mut dropped = 0;
    for r in rings {
        if kept.iter().any(|k| same_line(k, &r)) {
            dropped += 1;
        } else {
            kept.push(r);
        }
    }
    (kept, dropped)
}

/// Matching outlines laid out side by side may differ by this much in
/// width or height, µm, and in area by this many parts per thousand.
const SIDE_BY_SIDE: (i32, i64) = (1_000, 20);

fn area2(r: &[(i32, i32)]) -> i64 {
    let n = r.len();
    (0..n)
        .map(|k| {
            let (a, b) = (r[k], r[(k + 1) % n]);
            i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1)
        })
        .sum()
}

fn bbox(r: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    r.iter()
        .fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, &(x, y)| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        })
}

/// Whether `p` is inside ring `r` (even–odd crossing).
fn inside(p: (i32, i32), r: &[(i32, i32)]) -> bool {
    let n = r.len();
    let mut c = false;
    for k in 0..n {
        let (a, b) = (r[k], r[(k + n - 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            // x of the edge at p.1, compared without division.
            let (dx, dy) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
            let lhs = i64::from(p.0 - a.0) * dy;
            let rhs = dx * i64::from(p.1 - a.1);
            if (dy > 0 && lhs < rhs) || (dy < 0 && lhs > rhs) {
                c = !c;
            }
        }
    }
    c
}

/// One layer drawn as several matching outlines side by side (PLAN v2.1
/// §6.4: cluster by bounding box, register by matching outer outlines):
/// each outline with the rings inside it, in reading order (rows top to
/// bottom, each left to right; the first is the back), moved onto the
/// first's place by their boxes' centres. `None` when the outer rings
/// aren't two or more matching, apart outlines.
fn side_by_side(l: &LayerIn) -> Option<Vec<LayerIn>> {
    let rings = &l.rings;
    let boxes: Vec<_> = rings.iter().map(|r| bbox(r)).collect();
    let within = |i: usize, j: usize| {
        let (a, b) = (boxes[i], boxes[j]);
        a.0 >= b.0 && a.1 >= b.1 && a.2 <= b.2 && a.3 <= b.3 && inside(rings[i][0], &rings[j])
    };
    let outer: Vec<usize> = (0..rings.len())
        .filter(|&i| (0..rings.len()).all(|j| j == i || !within(i, j)))
        .collect();
    if outer.len() < 2 {
        return None;
    }
    let size = |i: usize| (boxes[i].2 - boxes[i].0, boxes[i].3 - boxes[i].1);
    let (w0, h0) = size(outer[0]);
    let a0 = area2(&rings[outer[0]]).abs();
    let matching = outer.iter().all(|&i| {
        let (w, h) = size(i);
        let a = area2(&rings[i]).abs();
        (w - w0).abs() <= SIDE_BY_SIDE.0
            && (h - h0).abs() <= SIDE_BY_SIDE.0
            && (a - a0).abs() * 1_000 <= a0 * SIDE_BY_SIDE.1
    });
    let apart = outer.iter().enumerate().all(|(k, &i)| {
        outer[k + 1..].iter().all(|&j| {
            let (a, b) = (boxes[i], boxes[j]);
            a.2 < b.0 || b.2 < a.0 || a.3 < b.1 || b.3 < a.1
        })
    });
    if !matching || !apart {
        return None;
    }
    // Reading order: a row is the outlines whose boxes overlap the first
    // one's height; rows top to bottom, each left to right.
    let mut left = outer.clone();
    let mut order = Vec::new();
    while !left.is_empty() {
        let top = left.iter().copied().min_by_key(|&i| boxes[i].1)?;
        let (t, b) = (boxes[top].1, boxes[top].3);
        let mut row: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&i| boxes[i].1 < b && boxes[i].3 > t)
            .collect();
        row.sort_by_key(|&i| boxes[i].0);
        left.retain(|i| !row.contains(i));
        order.extend(row);
    }
    let centre = |i: usize| ((boxes[i].0 + boxes[i].2) / 2, (boxes[i].1 + boxes[i].3) / 2);
    let home = centre(order[0]);
    Some(
        order
            .iter()
            .enumerate()
            .map(|(k, &o)| {
                let c = centre(o);
                let (dx, dy) = (home.0 - c.0, home.1 - c.1);
                let mine = (0..rings.len()).filter(|&i| i == o || within(i, o));
                LayerIn {
                    name: format!("{} {}", l.name, k + 1),
                    rings: mine
                        .map(|i| rings[i].iter().map(|&(x, y)| (x + dx, y + dy)).collect())
                        .collect(),
                    closed: if k == 0 { l.closed } else { 0 },
                    open: if k == 0 { l.open } else { 0 },
                    doubles: if k == 0 { l.doubles } else { 0 },
                    hidden: false,
                }
            })
            .collect(),
    )
}

/// The layers in one SVG file: its Inkscape layers, else its groups (at the
/// top, or named ones in the one group there), else the whole file as one
/// layer named `name`, unless it's matching outlines laid out side by side
/// (a layer each, see `side_by_side`).
///
/// # Errors
/// Not XML, or no ring in any layer.
pub fn read(text: &str, name: &str, how: How) -> Result<Layers, LayersError> {
    let doc = Document::parse(text).map_err(|e| LayersError::Xml(e.to_string()))?;
    let d = Drawing::of(&doc);
    let (page, dpi) = how.page(&d);
    let unit = page.unit * how.larger;
    let mut found_all = Found::default();
    let mut layers = Vec::new();
    let mut notes = Vec::new();
    let top = d.top(page.to_mm);
    let groups = groups(&d, top);
    if let Some((groups, loose, over)) = &groups {
        for (k, g) in groups.iter().enumerate() {
            let mut f = Found::default();
            within(&d, *g, over, unit, &mut f);
            let label = label(g).unwrap_or_else(|| format!("{name} {}", k + 1));
            found_all.count_in(&f);
            layers.push(LayerIn {
                hidden: d.hides(g),
                ..layer(label, f.pieces)
            });
        }
        let mut beside = Found::default();
        for n in loose {
            walk(&d, *n, over, unit, &mut beside);
        }
        if !beside.pieces.is_empty() {
            let n = count(beside.pieces.len(), "shape");
            notes.push(format!("{name}: {n} left out, not in any of the layers"));
        }
        // With all of them hidden, it isn't to say which to leave out.
        if layers.iter().all(|l| l.hidden) {
            layers.iter_mut().for_each(|l| l.hidden = false);
        }
    } else {
        for c in doc.root_element().children().filter(Node::is_element) {
            walk(&d, c, &top, unit, &mut found_all);
        }
        let pieces = std::mem::take(&mut found_all.pieces);
        layers.push(layer(name.to_owned(), pieces));
    }
    if found_all.text > 0 {
        notes.push(format!(
            "{name}: {} left out: turn text into paths to cut it",
            count(found_all.text, "text element")
        ));
    }
    if found_all.images > 0 {
        let n = count(found_all.images, "image");
        notes.push(format!("{name}: {n} left out"));
    }
    notes.extend(clip_notes(name, &found_all));
    for l in &layers {
        if l.doubles > 0 {
            notes.push(doubles_note(&l.name, l.doubles));
        }
        if l.closed > 0 {
            notes.push(format!(
                "{}: {} joined into closed cuts (ends within 0.2 mm)",
                l.name,
                count(l.closed, "open line")
            ));
        }
        if l.open > 0 {
            notes.push(format!(
                "{}: {} left out: the ends don't meet within 0.2 mm, so no shape is closed",
                l.name,
                count(l.open, "open line")
            ));
        }
    }
    if groups.is_none()
        && let [one] = layers.as_slice()
        && let Some(split) = side_by_side(one)
    {
        notes.push(format!(
            "{name}: {} matching outlines side by side, read as a layer each: top left at the back, then left to right and down; lined up by their outlines",
            split.len()
        ));
        layers = split;
    }
    layers.retain(|l| !l.rings.is_empty());
    if layers.is_empty() {
        return Err(LayersError::Empty);
    }
    let px = page.by_px.then_some(dpi);
    Ok(Layers { layers, notes, px })
}

/// One layer per file, in the order given (back first): each file's shapes
/// all, named by `names`.
///
/// # Errors
/// As [`read`], for any file.
pub fn read_files(files: &[(&str, &str)], how: How) -> Result<Layers, LayersError> {
    let mut out = Layers {
        layers: Vec::new(),
        notes: Vec::new(),
        px: None,
    };
    for (name, text) in files {
        let doc = Document::parse(text).map_err(|e| LayersError::Xml(e.to_string()))?;
        let d = Drawing::of(&doc);
        let (page, dpi) = how.page(&d);
        let unit = page.unit * how.larger;
        out.px = out.px.or(page.by_px.then_some(dpi));
        let mut f = Found::default();
        let top = d.top(page.to_mm);
        for c in doc.root_element().children().filter(Node::is_element) {
            walk(&d, c, &top, unit, &mut f);
        }
        if f.text > 0 {
            out.notes.push(format!(
                "{name}: {} left out: turn text into paths to cut it",
                count(f.text, "text element")
            ));
        }
        if f.images > 0 {
            let n = count(f.images, "image");
            out.notes.push(format!("{name}: {n} left out"));
        }
        out.notes.extend(clip_notes(name, &f));
        let l = layer((*name).to_owned(), f.pieces);
        if l.doubles > 0 {
            out.notes.push(doubles_note(name, l.doubles));
        }
        if l.closed > 0 {
            out.notes.push(format!(
                "{name}: {} joined into closed cuts",
                count(l.closed, "open line")
            ));
        }
        if l.open > 0 {
            let n = count(l.open, "open line");
            out.notes.push(format!("{name}: {n} left out"));
        }
        if l.rings.is_empty() {
            return Err(LayersError::Empty);
        }
        out.layers.push(l);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_px(dpi: Dpi) -> How {
        How {
            dpi: Some(dpi),
            ..How::default()
        }
    }

    #[test]
    fn inkscape_layers_in_mm_with_their_labels() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            width="200mm" height="100mm" viewBox="0 0 200 100">
          <g inkscape:groupmode="layer" inkscape:label="Back"><rect x="10" y="10" width="80" height="80"/></g>
          <g inkscape:groupmode="layer" inkscape:label="Front" transform="translate(100,0)">
            <rect x="10" y="10" width="80" height="80"/><circle cx="50" cy="50" r="20"/>
          </g>
          <text x="0" y="0">hi</text>
        </svg>"#;
        let l = read(svg, "piece", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let names: Vec<&str> = l.layers.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Back", "Front"]);
        assert_eq!(
            l.layers[0].rings,
            vec![vec![
                (10_000, 10_000),
                (90_000, 10_000),
                (90_000, 90_000),
                (10_000, 90_000)
            ]]
        );
        // Translated, and the circle within 0.01 mm of its radius.
        let front = &l.layers[1];
        assert_eq!(front.rings.len(), 2);
        assert_eq!(front.rings[0][0], (110_000, 10_000));
        for &(x, y) in &front.rings[1] {
            let r = libm::hypot(f64::from(x - 150_000), f64::from(y - 50_000));
            assert!((r - 20_000.0).abs() <= 10.0, "{r}");
        }
        // Top-level text isn't in a layer: no note needed for it.
        assert!(l.notes.iter().all(|n| !n.contains("image")));
    }

    #[test]
    fn layers_laid_out_side_by_side_are_split_and_lined_up() {
        // Three 50 mm squares: two in the top row, one below; each with a
        // window, the third's with an island. Not in layers or groups.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
          <rect x="120" y="10" width="50" height="50"/><rect x="140" y="30" width="10" height="10"/>
          <rect x="10" y="12" width="50" height="50"/><rect x="20" y="22" width="30" height="30"/>
          <rect x="10" y="100" width="50" height="50"/><rect x="15" y="105" width="40" height="40"/>
          <circle cx="35" cy="125" r="5"/>
        </svg>"#;
        let l = read(svg, "sheet", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let names: Vec<&str> = l.layers.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["sheet 1", "sheet 2", "sheet 3"]);
        assert!(
            l.notes
                .iter()
                .any(|n| n.contains("3 matching outlines side by side"))
        );
        // Top left first, then right, then the row below; each moved onto
        // the first's place, with what's inside it.
        let counts: Vec<usize> = l.layers.iter().map(|x| x.rings.len()).collect();
        assert_eq!(counts, [2, 2, 3]);
        for x in &l.layers {
            assert_eq!(bbox(&x.rings[0]), (10_000, 12_000, 60_000, 62_000));
        }
        assert_eq!(
            bbox(&l.layers[1].rings[1]),
            (30_000, 32_000, 40_000, 42_000)
        );
        // Outlines that differ, or overlap, stay one layer.
        let odd = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
          <rect x="10" y="10" width="50" height="50"/><rect x="100" y="10" width="60" height="50"/>
        </svg>"#;
        let l = read(odd, "two", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(l.layers.len(), 1);
        let one = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
          <rect x="10" y="10" width="50" height="50"/><rect x="20" y="20" width="10" height="10"/>
        </svg>"#;
        assert_eq!(
            read(one, "one", How::default()).map(|l| l.layers.len()),
            Ok(1)
        );
    }

    #[test]
    fn a_cut_drawn_twice_is_kept_once() {
        // A square with a window, the window drawn again from another
        // corner and the other way round, and the square a third time.
        // Even–odd, a doubled line would cancel: the window would close.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
          <rect x="0" y="0" width="100" height="100"/>
          <rect x="20" y="20" width="60" height="60"/>
          <polygon points="80,80 80,20 20,20 20,80"/>
          <path d="M 0 0 H 100 V 100 H 0 Z"/>
          <polygon points="20,20 80,20 20,80"/>
        </svg>"#;
        let l = read(svg, "twice", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let x = &l.layers[0];
        // The triangle shares the window's box and two sides, but not its
        // area: it stays.
        assert_eq!((x.rings.len(), x.doubles), (3, 2));
        assert!(
            l.notes.iter().any(|n| n.contains("2 cuts drawn twice")),
            "{:?}",
            l.notes
        );
    }

    #[test]
    fn a_convex_clip_path_cuts_what_is_under_it() {
        // A 100 mm square cropped to the left half by a clip rectangle in
        // a translated group, with a line across it; a concave (L-shaped)
        // clip and a mask are reported, not applied.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
          <defs>
            <clipPath id="half"><rect x="0" y="0" width="50" height="100"/></clipPath>
            <clipPath id="ell"><polygon points="0,0 20,0 20,10 10,10 10,20 0,20"/></clipPath>
          </defs>
          <g transform="translate(10,10)" clip-path="url(#half)">
            <rect x="0" y="0" width="100" height="100"/>
            <line x1="-20" y1="50" x2="120" y2="50"/>
          </g>
          <rect x="150" y="150" width="20" height="20" clip-path="url(#ell)"/>
          <rect x="150" y="10" width="20" height="20" mask="url(#m)"/>
        </svg>"#;
        let l = read(svg, "crop", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let x = &l.layers[0];
        let boxes: Vec<_> = x.rings.iter().map(|r| bbox(r)).collect();
        assert!(
            boxes.contains(&(10_000, 10_000, 60_000, 110_000)),
            "{boxes:?}"
        );
        // The line keeps its run inside, from the square's edge to the
        // clip's: an open line, left out and reported.
        assert_eq!(x.open, 1);
        assert!(
            l.notes.iter().any(|n| n.contains("1 clip path applied")),
            "{:?}",
            l.notes
        );
        assert!(
            l.notes
                .iter()
                .any(|n| n.contains("2 clip path or masks not applied")),
            "{:?}",
            l.notes
        );
        // The clips' own shapes aren't cut.
        assert_eq!(x.rings.len(), 3);
        // Cyrus–Beck on a line: one run inside a 10 mm square.
        let sq = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let turn = convex(&sq).unwrap_or(1.0);
        let runs = clip_line(&[(-5.0, 5.0), (5.0, 5.0), (15.0, 5.0)], &sq, turn);
        assert_eq!(runs, vec![vec![(0.0, 5.0), (5.0, 5.0), (10.0, 5.0)]]);
        assert!(
            convex(&[
                (0.0, 0.0),
                (2.0, 0.0),
                (2.0, 1.0),
                (1.0, 1.0),
                (1.0, 2.0),
                (0.0, 2.0)
            ])
            .is_none()
        );
    }

    #[test]
    fn open_cut_lines_chain_into_rings_and_strays_are_reported() {
        // A square drawn as four separate lines (one reversed), ends within
        // 0.1 mm; and a stray line.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
          <line x1="0" y1="0" x2="50" y2="0"/>
          <line x1="50.1" y1="0" x2="50" y2="50"/>
          <line x1="0" y1="50" x2="50" y2="50"/>
          <path d="M 0 50 L 0 0.05"/>
          <line x1="70" y1="70" x2="90" y2="90"/>
        </svg>"#;
        let l = read(svg, "cuts", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let x = &l.layers[0];
        assert_eq!(x.rings.len(), 1);
        assert_eq!(x.rings[0].len(), 4);
        assert_eq!((x.closed, x.open), (4, 1));
        assert!(
            l.notes.iter().any(|n| n.contains("1 open line left out")),
            "{:?}",
            l.notes
        );
    }

    #[test]
    fn px_files_at_96_or_72_per_inch_and_use_and_groups() {
        // No width: user units are px. An Illustrator file's top-level
        // groups are its layers; a <use> copies a shape.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 96 96">
          <defs><rect id="sq" width="96" height="96"/></defs>
          <g id="Layer_1"><use xlink:href="#sq"/></g>
          <g id="Layer_2"><use xlink:href="#sq" x="0" y="0" transform="scale(0.5)"/></g>
        </svg>"##;
        let css = read(svg, "f", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(css.layers.len(), 2);
        assert_eq!(css.layers[0].name, "Layer 1");
        assert_eq!(css.px, Some(Dpi::Css));
        // 96 px at 96 per inch: 25.4 mm.
        assert_eq!(css.layers[0].rings[0][2], (25_400, 25_400));
        assert_eq!(css.layers[1].rings[0][2], (12_700, 12_700));
        let ai = read(svg, "f", in_px(Dpi::Illustrator)).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(ai.layers[0].rings[0][2], (33_867, 33_867));
    }

    /// How wide a square of 72 units comes out (µm), and whether that goes by
    /// a px.
    fn wide(before: &str, attrs: &str) -> (i32, Option<Dpi>) {
        let ink = "http://www.inkscape.org/namespaces/inkscape";
        let svg = format!(
            r#"{before}<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="{ink}" viewBox="0 0 72 72" {attrs}><rect width="72" height="72"/></svg>"#
        );
        let l = read(&svg, "f", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let b = bbox(&l.layers[0].rings[0]);
        (b.2 - b.0, l.px)
    }

    #[test]
    fn a_px_is_what_it_is_in_the_program_that_wrote_the_file() {
        let ai = "<!-- Generator: Adobe Illustrator 23.0.3, SVG Export Plug-In . SVG Version: 6.00 Build 0)  -->";
        assert_eq!(wide("", ""), (19_050, Some(Dpi::Css)));
        assert_eq!(wide(ai, ""), (25_400, Some(Dpi::Illustrator)));
        assert_eq!(
            wide(ai, r#"width="72px" height="72px""#),
            (25_400, Some(Dpi::Illustrator))
        );
        // Its other way to write a file.
        assert_eq!(
            wide("", r#"id="Layer_1" data-name="Layer 1""#),
            (25_400, Some(Dpi::Illustrator))
        );
        // Opened and saved in Inkscape since.
        let new = r#"inkscape:version="1.2.1 (9c6d41e410, 2022-07-14)""#;
        assert_eq!(wide(ai, new), (19_050, Some(Dpi::Css)));
        let old = r#"inkscape:version="0.48.4 r9939""#;
        assert_eq!(wide("", old), (20_320, Some(Dpi::OldInkscape)));
        // A size of its own goes before all that.
        assert_eq!(wide(ai, r#"width="100mm" height="100mm""#), (100_000, None));
        // An option goes before what the file says.
        let svg = format!(
            r#"{ai}<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96"/></svg>"#
        );
        let l = read(&svg, "f", in_px(Dpi::Css)).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(l.layers[0].rings[0][2], (25_400, 25_400));
    }

    /// Each layer's name and how many cuts it has, a hidden one's in
    /// brackets; and the notes.
    fn layers_of(inner: &str) -> (String, Vec<String>) {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:serif="http://www.serif.com/" width="100mm" height="100mm" viewBox="0 0 100 100"><style>.st0{{display:none;}}</style><defs><rect id="r" width="90" height="90"/></defs>{inner}</svg>"##
        );
        let l = read(&svg, "file", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let names = l.layers.iter().map(|l| {
            let is = format!("{} {}", l.name, l.rings.len());
            if l.hidden { format!("({is})") } else { is }
        });
        (names.collect::<Vec<_>>().join(", "), l.notes)
    }

    #[test]
    fn the_layers_are_the_groups_their_maker_named() {
        let u = r##"<use href="#r"/>"##;
        let c = r#"<circle cx="50" cy="50" r="20"/>"#;
        // Side by side at the top: layers, named or not.
        let (is, _) = layers_of(&format!(
            r#"<g id="Back_x5F_plate">{u}{c}</g><g id="g1234">{u}</g><g>{u}</g>"#
        ));
        assert_eq!(is, "Back_plate 2, file 2 1, file 3 1");
        // As Illustrator and Affinity Designer write them: one group round
        // them all, with a transform of its own.
        let (is, _) = layers_of(&format!(
            r#"<title>x</title><g transform="translate(5 5)"><g id="Layer_1">{u}</g><g id="Layer_2" data-name="The front">{u}{c}</g></g>"#
        ));
        assert_eq!(is, "Layer 1 1, The front 2");
        let (is, _) = layers_of(&format!(
            r#"<switch><foreignObject width="1" height="1"/><g><g id="Artboard1" serif:id="Artboard 1"><g id="Back1" serif:id="Back">{u}</g><g id="Front">{u}</g></g></g></switch>"#
        ));
        assert_eq!(is, "Back 1, Front 1");
        // The parts of a motif aren't layers.
        let (is, _) = layers_of(&format!(
            r#"<g id="petals"><g id="g12">{u}</g><g id="g14">{c}</g></g>"#
        ));
        assert_eq!(is, "file 2");
        let (is, _) = layers_of(&format!(
            r#"<g id="all">{u}<g id="Eye">{c}</g><g id="Ear">{c}</g></g>"#
        ));
        assert_eq!(is, "file 2");
        // Nor are a great many groups without names.
        let many = |id: &str| -> String {
            let each = |k| {
                let (x, r) = (6 * k, 1.0 + 0.1 * f64::from(k));
                format!(r#"<g {id}{k}"><circle cx="{x}" cy="50" r="{r}"/></g>"#)
            };
            (1..=13).map(each).collect()
        };
        assert_eq!(layers_of(&many("id=\"g1")).0, "file 13");
        let named = layers_of(&many("id=\"Ply ")).0;
        assert_eq!(named.matches(", ").count(), 12);
        // Inkscape's layers go before any other group, and what's in none of
        // them is told of.
        let (is, notes) = layers_of(&format!(
            r#"<g inkscape:groupmode="layer" inkscape:label="Only one">{u}</g><g>{c}</g>"#
        ));
        assert_eq!(is, "Only one 1");
        assert_eq!(notes, ["file: 1 shape left out, not in any of the layers"]);
    }

    #[test]
    fn hidden_layers_are_marked_and_hidden_parts_left_out() {
        let u = r##"<use href="#r"/>"##;
        let c = r#"<circle cx="50" cy="50" r="20" class="st0"/>"#;
        let (is, notes) = layers_of(&format!(
            r#"<g id="Guides" class="st0">{u}</g><g id="Back" style="display:inline">{u}{c}</g>"#
        ));
        assert_eq!(is, "(Guides 1), Back 1");
        assert_eq!(notes, ["file: 1 hidden part left out"]);
        // With nothing shown there's no telling which are wanted.
        let (is, _) = layers_of(&format!(
            r#"<g id="A" display="none">{u}</g><g id="B" visibility="hidden">{u}</g>"#
        ));
        assert_eq!(is, "A 1, B 1");
    }

    #[test]
    fn whats_neither_filled_nor_drawn_is_left_out_and_told() {
        // As Illustrator writes them: an artboard's square with no fill or
        // line, a cut line without a fill, and a clip path's shape, whose
        // paint doesn't count.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
          <defs><style>.cls-1,.cls-3{fill:none;} .cls-2{fill:none;stroke:red;}</style>
            <clipPath id="c"><rect class="cls-1" x="20" y="20" width="60" height="60"/></clipPath></defs>
          <rect class="cls-3" width="100" height="100"/>
          <circle class="cls-2" cx="50" cy="50" r="45"/>
          <g clip-path="url(#c)"><rect class="cls-2" width="50" height="50"/></g>
        </svg>"#;
        let l = read(svg, "art", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let boxes: Vec<_> = l.layers[0].rings.iter().map(|r| bbox(r)).collect();
        assert_eq!(
            boxes,
            [
                (5_000, 5_000, 95_000, 95_000),
                (20_000, 20_000, 50_000, 50_000)
            ]
        );
        assert_eq!(
            l.notes[0],
            "art: 1 shape left out: no fill and no line, so nothing to see"
        );
        // Where nothing in the file is painted, it's all taken as it is.
        let none = svg.replace("stroke:red;", "");
        let l = read(&none, "art", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(l.layers[0].rings.len(), 3);
        assert!(l.notes.iter().all(|n| !n.contains("nothing to see")));
    }

    #[test]
    fn curves_flatten_within_a_hundredth_of_a_millimetre() {
        // A 100 mm cubic arc: every point within 0.01 mm of the true curve
        // (sampled finely), however long.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
          <path d="M 0 100 C 0 0 200 0 200 100 Z"/></svg>"#;
        let l = read(svg, "c", How::default()).unwrap_or_else(|e| unreachable!("{e}"));
        let ring = &l.layers[0].rings[0];
        let bez = |t: f64| {
            let u = 1.0 - t;
            (
                3.0 * u * t * t * 200.0 + t * t * t * 200.0,
                u * u * u * 100.0 + t * t * t * 100.0,
            )
        };
        let truth: Vec<(f64, f64)> = (0..=20_000).map(|k| bez(f64::from(k) / 20_000.0)).collect();
        // Midpoints of each flattened segment against the curve.
        for w in ring.windows(2) {
            let m = (
                f64::from(w[0].0 + w[1].0) / 2_000.0,
                f64::from(w[0].1 + w[1].1) / 2_000.0,
            );
            let d = truth
                .iter()
                .map(|t| libm::hypot(t.0 - m.0, t.1 - m.1))
                .fold(f64::INFINITY, f64::min);
            assert!(d <= 0.0115, "{d} mm at {m:?}");
        }
        assert!(ring.len() > 24, "{}", ring.len());
        let how_fine = |(own, to)| finer(own, to).to_string();
        assert_eq!(
            [(100, 40), (100, 100), (100, 101), (100, 390)].map(how_fine),
            ["1", "1", "2", "4"]
        );
        // One that will be made larger is read finer, in the same place.
        let how = How {
            larger: 4.0,
            ..How::default()
        };
        let fine = read(svg, "c", how).unwrap_or_else(|e| unreachable!("{e}"));
        let fine = &fine.layers[0].rings[0];
        assert!(fine.len() > ring.len() * 3 / 2, "{}", fine.len());
        assert_eq!(bbox(fine).0, bbox(ring).0);
    }

    #[test]
    fn one_file_per_layer() {
        let a = r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm" viewBox="0 0 50 50"><rect width="50" height="50"/></svg>"#;
        let b = r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm" viewBox="0 0 50 50"><circle cx="25" cy="25" r="20"/></svg>"#;
        let l = read_files(&[("back.svg", a), ("front.svg", b)], How::default())
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(l.layers.len(), 2);
        assert_eq!(l.layers[1].name, "front.svg");
        assert!(
            read_files(
                &[("x", "<svg xmlns=\"http://www.w3.org/2000/svg\"/>")],
                How::default()
            )
            .is_err()
        );
    }
}
