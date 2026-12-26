//! What both readers of drawings (`svg_import`, `svg_layers`) ask of an SVG
//! file: how large its units are, what its styles hide, clip or leave
//! unpainted, what a `<use>` stands for, and the lines an element draws by
//! itself.

use crate::svg_import::{ID, P, Tf, mul, numbers, path_ex, transform};
use roxmltree::{Document, Node};
use std::collections::BTreeMap;

/// How many mm a px is by the SVG standard.
pub(crate) const PX: f64 = 25.4 / 96.0;

/// How large a file's units are.
pub(crate) struct Page {
    /// From its units to mm.
    pub(crate) to_mm: Tf,
    /// How many mm a unit is.
    pub(crate) unit: f64,
    /// That goes by the size of a px: the file's own is in px, or it has
    /// none.
    pub(crate) by_px: bool,
}

/// How many mm the unit at the end of `v` is where a px is `px`, and whether
/// it goes by that. None for one that's no length by itself (`%`, `auto`).
fn unit(v: &str, px: f64) -> Option<(f64, bool)> {
    let number = v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let mm = match v[number.len()..].to_ascii_lowercase().as_str() {
        "mm" => 1.0,
        "cm" => 10.0,
        "q" => 0.25,
        "in" => 25.4,
        "pc" => 25.4 / 6.0,
        "pt" => 25.4 / 72.0,
        "px" | "" => return Some((px, true)),
        _ => return None,
    };
    Some((mm, false))
}

/// `v` in mm where a px is `px`, and whether it goes by that.
fn length(v: &str, px: f64) -> Option<(f64, bool)> {
    let v = v.trim();
    let n = numbers(v).first().copied().filter(|n| *n > 0.0)?;
    unit(v, px).map(|(mm, by_px)| (n * mm, by_px))
}

/// The length `name` of `n` in its own units, 0 if it has none. One with a
/// unit (`20mm`) goes by the standard's px, a share (`50%`) by the page.
fn attr(n: &Node<'_, '_>, name: &str) -> f64 {
    let v = n.attribute(name).unwrap_or_default().trim();
    let number = numbers(v).first().copied().unwrap_or(0.0);
    if v.ends_with('%') {
        return number / 100.0 * whole(n, name).unwrap_or(100.0);
    }
    number * unit(v, PX).map_or(1.0, |(mm, _)| mm / PX)
}

/// What a share in `name` is a share of: the page's width, its height, or
/// for a radius what's between them. None if the file doesn't say.
fn whole(n: &Node<'_, '_>, name: &str) -> Option<f64> {
    let root = n.document().root_element();
    let view = root.attribute("viewBox").map(numbers).unwrap_or_default();
    let side = |k: usize, name: &str| {
        let given = || length(root.attribute(name)?, PX).map(|(mm, _)| mm / PX);
        view.get(k).copied().or_else(given)
    };
    let (w, h) = (side(2, "width")?, side(3, "height")?);
    Some(match name {
        "x" | "x1" | "x2" | "cx" | "rx" | "width" => w,
        "r" => ((w * w + h * h) / 2.0).sqrt(),
        _ => h,
    })
}

/// How large the units of the file under `root` are, where a px is `px` mm.
pub(crate) fn page(root: &Node<'_, '_>, px: f64) -> Page {
    let view = root.attribute("viewBox").map(numbers).unwrap_or_default();
    let &[x, y, w, h] = view.as_slice() else {
        return plain(px);
    };
    if w <= 0.0 || h <= 0.0 {
        return plain(px);
    }
    let size = |name| root.attribute(name).and_then(|v| length(v, px));
    let (sx, sy, by_px) = match (size("width"), size("height")) {
        (Some((a, p)), Some((b, q))) => (a / w, b / h, p || q),
        (Some((a, p)), None) => (a / w, a / w, p),
        (None, Some((b, q))) => (b / h, b / h, q),
        (None, None) => (px, px, true),
    };
    // A drawing whose shape isn't the page's is fitted into it, as every
    // viewer shows it, not stretched. (A hair's difference is rounding.)
    let fit = root.attribute("preserveAspectRatio").unwrap_or_default();
    let alike = (sx / sy - 1.0).abs() <= 0.01;
    let (sx, sy) = if alike || fit.trim().starts_with("none") {
        (sx, sy)
    } else if fit.contains("slice") {
        (sx.max(sy), sx.max(sy))
    } else {
        (sx.min(sy), sx.min(sy))
    };
    Page {
        to_mm: [sx, 0.0, 0.0, sy, -x * sx, -y * sy],
        unit: sx.max(sy),
        by_px,
    }
}

/// A file with nothing to say about its size.
const fn plain(px: f64) -> Page {
    Page {
        to_mm: [px, 0.0, 0.0, px, 0.0, 0.0],
        unit: px,
        by_px: true,
    }
}

/// What an element is painted with, handed down to what's in it.
#[derive(Clone, Copy)]
pub(crate) struct Paint {
    fill: bool,
    line: bool,
    /// It doesn't matter.
    any: bool,
}

impl Paint {
    /// SVG's own: filled, without a line.
    const OWN: Self = Self {
        fill: true,
        line: false,
        any: false,
    };
    /// Where it doesn't matter: in a clip path, or where it can't be told.
    pub(crate) const ANY: Self = Self {
        any: true,
        ..Self::OWN
    };

    /// Whether there's anything to see of a shape painted so.
    pub(crate) const fn shows(self) -> bool {
        self.any || self.fill || self.line
    }
}

/// Where in a drawing an element stands.
#[derive(Clone, Copy)]
pub(crate) struct Under {
    /// From its units to the reader's.
    pub(crate) m: Tf,
    pub(crate) paint: Paint,
    /// How many elements it's in.
    pub(crate) depth: u32,
}

/// A rule of a style sheet: what for, and what it says.
struct Rule {
    of: Selector,
    key: String,
    value: String,
}

/// The elements a rule is for: those with this tag, these classes and this
/// id, or whichever of them it asks for (`path`, `.cut`, `path.cut`, `*`).
#[derive(Default)]
struct Selector {
    tag: Option<String>,
    classes: Vec<String>,
    id: Option<String>,
}

impl Selector {
    /// None for one that goes by what an element is in or beside, or by its
    /// state.
    fn read(text: &str) -> Option<Self> {
        let plain = |c: char| c.is_alphanumeric() || "-_.#*".contains(c);
        if text.is_empty() || !text.chars().all(plain) {
            return None;
        }
        let first = text.find(['.', '#']).unwrap_or(text.len());
        let (tag, mut rest) = text.split_at(first);
        let mut all = Self {
            tag: (!matches!(tag, "" | "*")).then(|| tag.to_owned()),
            ..Self::default()
        };
        while let Some(sign) = rest.chars().next() {
            let name = &rest[1..];
            let end = name.find(['.', '#']).unwrap_or(name.len());
            if sign == '#' {
                all.id = Some(name[..end].to_owned());
            } else {
                all.classes.push(name[..end].to_owned());
            }
            rest = &name[end..];
        }
        Some(all)
    }

    fn fits(&self, n: &Node<'_, '_>) -> bool {
        let classes = n.attribute("class").unwrap_or_default();
        let has = |class: &String| classes.split_ascii_whitespace().any(|c| c == class);
        self.tag.as_deref().is_none_or(|t| t == n.tag_name().name())
            && self
                .id
                .as_deref()
                .is_none_or(|i| n.attribute("id") == Some(i))
            && self.classes.iter().all(has)
    }

    /// Which of two rules counts: the larger, the last of equals.
    fn rank(&self) -> (bool, usize, bool) {
        (self.id.is_some(), self.classes.len(), self.tag.is_some())
    }
}

/// A file, with its ids and what its style sheets say: as much of CSS as it
/// takes to know what's hidden, clipped or not painted.
pub(crate) struct Drawing<'a, 'i> {
    pub(crate) doc: &'a Document<'i>,
    ids: BTreeMap<&'a str, Node<'a, 'i>>,
    /// In the sheets' order.
    rules: Vec<Rule>,
    /// What it paints says nothing: it paints nothing at all, or by rules
    /// that aren't read here.
    unsure: bool,
}

impl<'a, 'i> Drawing<'a, 'i> {
    pub(crate) fn of(doc: &'a Document<'i>) -> Self {
        let mut d = Self {
            doc,
            ids: BTreeMap::new(),
            rules: Vec::new(),
            unsure: false,
        };
        for n in doc.descendants().filter(Node::is_element) {
            if let Some(id) = n.attribute("id") {
                d.ids.entry(id).or_insert(n);
            }
            if n.tag_name().name() == "style" {
                let text: String = n.children().filter_map(|t| t.text()).collect();
                d.unsure |= !rules_of(&text, &mut d.rules);
            }
        }
        d.unsure |= !d.paints();
        d
    }

    /// Whether there's a shape in it that's painted.
    fn paints(&self) -> bool {
        let mut left = vec![(self.doc.root_element(), Paint::OWN)];
        while let Some((n, over)) = left.pop() {
            let paint = self.paint(&n, over);
            let name = n.tag_name().name();
            if paint.shows() && DRAWN.contains(&name) {
                return true;
            }
            if !matches!(name, "clipPath" | "mask" | "pattern") {
                let inside = n.children().filter(Node::is_element);
                left.extend(inside.map(|c| (c, paint)));
            }
        }
        false
    }

    /// What `n` is painted with, in one that's painted with `over`.
    fn paint(&self, n: &Node<'_, 'i>, over: Paint) -> Paint {
        let on = |name: &str, opacity: &str, over: bool| {
            let own = self.styled(n, name).filter(|v| *v != "inherit");
            own.map_or(over, |v| !matches!(v, "none" | "transparent")) && !self.clear(n, opacity)
        };
        Paint {
            fill: on("fill", "fill-opacity", over.fill),
            line: on("stroke", "stroke-opacity", over.line),
            any: over.any,
        }
    }

    /// Whether that opacity of `n` leaves nothing to see. (Some icons have a
    /// square round them that's there by one per cent.)
    fn clear(&self, n: &Node<'_, 'i>, name: &str) -> bool {
        let of = self.styled(n, name).map(numbers).unwrap_or_default();
        of.first().is_some_and(|v| *v < 0.05)
    }

    /// The drawing itself, from its units by `m`.
    pub(crate) fn top(&self, m: Tf) -> Under {
        let paint = if self.unsure {
            Paint::ANY
        } else {
            self.paint(&self.doc.root_element(), Paint::OWN)
        };
        Under { m, paint, depth: 0 }
    }

    /// What's in `n` stands here, where `n` itself is in `over`.
    pub(crate) fn at(&self, n: &Node<'_, 'i>, over: &Under) -> Under {
        let own = n.attribute("transform").map(transform);
        let mut m = own.map_or(over.m, |t| mul(&over.m, &t));
        if n.tag_name().name() == "svg" {
            let there = [1.0, 0.0, 0.0, 1.0, attr(n, "x"), attr(n, "y")];
            m = mul(&mul(&m, &there), &fitted(n, None));
        }
        Under {
            m,
            paint: self.paint(n, over.paint),
            depth: over.depth + 1,
        }
    }

    /// What `n` has for `name`: by its own style, else a style sheet, else
    /// an attribute, which is CSS's order.
    pub(crate) fn styled<'s>(&'s self, n: &Node<'s, 'i>, name: &str) -> Option<&'s str> {
        let own = n.attribute("style").and_then(|s| {
            let mine = |d: &'s str| d.split_once(':').filter(|(k, _)| k.trim() == name);
            s.split(';').filter_map(mine).next_back()
        });
        if let Some((_, v)) = own {
            return Some(v.trim());
        }
        let mine = self.rules.iter().filter(|r| r.key == name && r.of.fits(n));
        mine.max_by_key(|r| r.of.rank())
            .map(|r| r.value.as_str())
            .or_else(|| n.attribute(name))
    }

    /// Whether `n` and all in it is hidden.
    pub(crate) fn hides(&self, n: &Node<'_, 'i>) -> bool {
        self.styled(n, "display") == Some("none")
            || matches!(self.styled(n, "visibility"), Some("hidden" | "collapse"))
            || self.clear(n, "opacity")
    }

    /// The clip path or mask on `n` (`name`), if it has one.
    pub(crate) fn cut_by<'s>(&'s self, n: &Node<'s, 'i>, name: &str) -> Option<&'s str> {
        self.styled(n, name).filter(|v| *v != "none")
    }

    /// The element with that id.
    pub(crate) fn by_id(&self, id: &str) -> Option<Node<'a, 'i>> {
        self.ids.get(id).copied()
    }

    /// What a `<use>` that stands at `at` is there for: the elements, and
    /// where they stand.
    pub(crate) fn used(&self, n: &Node<'_, 'i>, at: &Under) -> (Vec<Node<'a, 'i>>, Under) {
        let href = n
            .attribute(("http://www.w3.org/1999/xlink", "href"))
            .or_else(|| n.attribute("href"))
            .and_then(|h| h.trim().strip_prefix('#'));
        let there = [1.0, 0.0, 0.0, 1.0, attr(n, "x"), attr(n, "y")];
        let there = Under {
            m: mul(&at.m, &there),
            ..*at
        };
        let Some(target) = href.and_then(|id| self.by_id(id)) else {
            return (Vec::new(), there);
        };
        if target.tag_name().name() != "symbol" {
            return (vec![target], there);
        }
        let inside = target.children().filter(Node::is_element).collect();
        let there = Under {
            m: mul(&there.m, &fitted(&target, Some(n))),
            ..self.at(&target, &there)
        };
        (inside, there)
    }
}

/// How what's in `n` (a symbol, or a drawing in the drawing) is fitted into
/// its place, in the middle: that's as large as `by` says, which uses it,
/// else `n` itself, else as the page.
fn fitted(n: &Node<'_, '_>, by: Option<&Node<'_, '_>>) -> Tf {
    let view = n.attribute("viewBox").map(numbers).unwrap_or_default();
    let &[x, y, w, h] = view.as_slice() else {
        return ID;
    };
    let side = |name: &str, own: f64| {
        let mut says = by.into_iter().chain([n]);
        let given = match says.find(|n| n.has_attribute(name)) {
            Some(n) => Some(attr(n, name)),
            None => whole(n, name),
        };
        given.filter(|s| *s > 0.0).unwrap_or(own)
    };
    let (wide, high) = (side("width", w), side("height", h));
    let k = (wide / w.max(1e-9)).min(high / h.max(1e-9));
    let (dx, dy) = ((wide - w * k) / 2.0 - x * k, (high - h * k) / 2.0 - y * k);
    [k, 0.0, 0.0, k, dx, dy]
}

/// Adds what a style sheet says. False where it paints by a rule that isn't
/// read here.
fn rules_of(sheet: &str, rules: &mut Vec<Rule>) -> bool {
    let mut all = true;
    let mut text = String::new();
    for (k, part) in sheet.split("/*").enumerate() {
        let shown = if k == 0 {
            part
        } else {
            part.split_once("*/").map_or("", |(_, after)| after)
        };
        text.push_str(shown);
    }
    for rule in text.split('}') {
        let Some((names, what)) = rule.split_once('{') else {
            continue;
        };
        for name in names.split(',') {
            for (k, v) in what.split(';').filter_map(|d| d.split_once(':')) {
                let (key, value) = (k.trim().to_owned(), v.trim().to_owned());
                match Selector::read(name.trim()) {
                    Some(of) => rules.push(Rule { of, key, value }),
                    None => all &= !matches!(key.as_str(), "fill" | "stroke"),
                }
            }
        }
    }
    all
}

/// The elements that [`lines`] knows.
const DRAWN: [&str; 7] = [
    "circle", "ellipse", "line", "path", "polygon", "polyline", "rect",
];

/// The lines `n` draws by itself, in its own units, and whether each is
/// closed: curves within `tol` of what they are, or for none in as many
/// steps each.
pub(crate) fn lines(n: &Node<'_, '_>, tol: Option<f64>) -> Vec<(Vec<P>, bool)> {
    let sides = |r: f64| -> u32 {
        let Some(tol) = tol else {
            return 96;
        };
        let half = libm::acos((1.0 - tol / r.max(tol)).clamp(-1.0, 1.0));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped"
        )]
        let k = (core::f64::consts::PI / half).ceil().clamp(24.0, 4_096.0) as u32;
        k
    };
    // From `from` to `to` (turns) round an ellipse, both ends.
    let round = |(cx, cy): P, (rx, ry): P, (from, to): P, steps: u32| {
        (0..=steps).map(move |i| {
            let turn = from + (to - from) * f64::from(i) / f64::from(steps);
            let a = core::f64::consts::TAU * turn;
            (cx + rx * libm::cos(a), cy + ry * libm::sin(a))
        })
    };
    let ellipse = |rx: f64, ry: f64| {
        // Quarters alike, so that it's as wide and as high as it says.
        let k = sides(rx.max(ry)).next_multiple_of(4);
        let middle = (attr(n, "cx"), attr(n, "cy"));
        let mut all: Vec<P> = round(middle, (rx, ry), (0.0, 1.0), k).collect();
        all.pop();
        vec![(all, true)]
    };
    match n.tag_name().name() {
        "path" => n
            .attribute("d")
            .map(|d| path_ex(d, tol))
            .unwrap_or_default(),
        name @ ("polygon" | "polyline") => {
            let v = numbers(n.attribute("points").unwrap_or_default());
            let line = v.chunks_exact(2).map(|c| (c[0], c[1])).collect();
            vec![(line, name == "polygon")]
        }
        "line" => {
            let ends = [("x1", "y1"), ("x2", "y2")];
            let line = ends.map(|(x, y)| (attr(n, x), attr(n, y))).to_vec();
            vec![(line, false)]
        }
        "rect" => {
            let (x, y) = (attr(n, "x"), attr(n, "y"));
            let (w, h) = (attr(n, "width"), attr(n, "height"));
            // One radius stands for both, and none is more than half a side.
            let given = |name: &str| n.attribute(name).map(|_| attr(n, name));
            let (rx, ry) = (given("rx").or(given("ry")), given("ry").or(given("rx")));
            let rx = rx.unwrap_or(0.0).min(w / 2.0);
            let ry = ry.unwrap_or(0.0).min(h / 2.0);
            if rx <= 0.0 || ry <= 0.0 {
                let line = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
                return vec![(line, true)];
            }
            let steps = sides(rx.max(ry)).div_ceil(4);
            let corners = [
                ((x + w - rx, y + ry), -0.25),
                ((x + w - rx, y + h - ry), 0.0),
                ((x + rx, y + h - ry), 0.25),
                ((x + rx, y + ry), 0.5),
            ];
            let line = corners
                .into_iter()
                .flat_map(|(at, from)| round(at, (rx, ry), (from, from + 0.25), steps));
            vec![(line.collect(), true)]
        }
        "circle" => ellipse(attr(n, "r"), attr(n, "r")),
        "ellipse" => ellipse(attr(n, "rx"), attr(n, "ry")),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(attrs: &str) -> (f64, f64, bool) {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {attrs}/>"#);
        let doc = Document::parse(&svg).unwrap();
        let p = page(&doc.root_element(), PX);
        let mm = |v: f64| (v * 1_000.0).round() / 1_000.0;
        (mm(200.0 * p.to_mm[0]), mm(100.0 * p.to_mm[3]), p.by_px)
    }

    /// Drawings 200 by 100 units.
    #[test]
    fn a_drawing_keeps_its_shape_whatever_its_page_says() {
        let v = r#"viewBox="0 0 200 100""#;
        for (says, wide, high, by_px) in [
            (r#"width="200mm" height="100mm""#, 200.0, 100.0, false),
            (r#"width="20cm" height="10cm""#, 200.0, 100.0, false),
            (r#"width="144pt" height="1in""#, 50.8, 25.4, false),
            (r#"width="192px" height="96""#, 50.8, 25.4, true),
            // One side only, or none that's a length.
            (r#"width="200mm""#, 200.0, 100.0, false),
            (r#"height="100mm" width="auto""#, 200.0, 100.0, false),
            (r#"width="100%" height="100%""#, 52.917, 26.458, true),
            ("", 52.917, 26.458, true),
            // A page of another shape: fitted into it, unless it's to be
            // stretched. A hair's difference is rounding.
            (r#"width="200mm" height="200mm""#, 200.0, 100.0, false),
            (
                r#"width="200mm" height="200mm" preserveAspectRatio="none""#,
                200.0,
                200.0,
                false,
            ),
            (r#"width="200mm" height="100.4mm""#, 200.0, 100.4, false),
        ] {
            let is = size(&format!("{v} {says}"));
            assert_eq!(
                format!("{is:?}"),
                format!("{:?}", (wide, high, by_px)),
                "{says}"
            );
        }
        assert_eq!(format!("{:?}", size("")), "(52.917, 26.458, true)");
    }

    #[test]
    fn styles_come_from_the_element_its_class_or_an_attribute() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg">
          <style>/* .c{display:none} */ .a, .b { fill:red; display : none; } .c{fill:blue} rect{display:none}</style>
          <g id="1" class="x b"/><g id="2" class="a" style="fill:green; display:inline"/>
          <g id="3" class="c" display="none"/><g id="4" class="c" visibility="hidden"/><g id="5" class="c"/>
          <g id="6" style="clip-path:url(#k)" mask="none"/>
        </svg>"#;
        let doc = Document::parse(svg).unwrap();
        let d = Drawing::of(&doc);
        let hidden = ["1", "2", "3", "4", "5"].map(|id| d.hides(&d.by_id(id).unwrap()));
        assert_eq!(hidden, [true, false, true, true, false]);
        let six = d.by_id("6").unwrap();
        assert_eq!(d.cut_by(&six, "clip-path"), Some("url(#k)"));
        assert_eq!(d.cut_by(&six, "mask"), None);
    }

    #[test]
    fn a_rule_counts_by_what_it_asks_for() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg">
          <style>#e{fill:five} path.x.y{fill:four} .x{fill:three} *{fill:one} path{fill:two; stroke:none} g path{mask:no}</style>
          <g id="a"/><path id="b"/><path id="c" class="x"/><path id="d" class="y x"/><path id="e" class="x y"/>
          <path id="f" class="xy" fill="six"/><rect id="g" class="x y"/>
        </svg>"#;
        let doc = Document::parse(svg).unwrap();
        let d = Drawing::of(&doc);
        let of = |id| d.styled(&d.by_id(id).unwrap(), "fill").unwrap().to_owned();
        let all = ["a", "b", "c", "d", "e", "f", "g"].map(of);
        assert_eq!(all, ["one", "two", "three", "four", "five", "two", "three"]);
        assert_eq!(d.cut_by(&d.by_id("b").unwrap(), "mask"), None);
    }

    /// Which of the shapes in `inner`, by their ids, there's anything to see
    /// of.
    fn seen(root: &str, inner: &str) -> String {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {root}>{inner}</svg>"#);
        let doc = Document::parse(&svg).unwrap();
        let d = Drawing::of(&doc);
        let mut left = vec![(doc.root_element(), d.top(ID))];
        let mut seen = String::new();
        while let Some((n, over)) = left.pop() {
            if DRAWN.contains(&n.tag_name().name()) && over.paint.shows() {
                seen.push_str(n.attribute("id").unwrap());
            }
            let inside = n.children().filter(Node::is_element);
            left.extend(inside.map(|c| (c, d.at(&c, &over))));
        }
        seen.chars().rev().collect()
    }

    #[test]
    fn whats_neither_filled_nor_drawn_isnt_there_to_see() {
        // An icon in the unseen square of its set, in the ways they're
        // written.
        for square in [
            r#"fill="none""#,
            r#"style="fill:none""#,
            r#"fill="none" stroke="none""#,
            r##"fill="#fff" fill-opacity=".01""##,
            r#"fill="transparent""#,
        ] {
            let all = format!(r#"<path id="a" {square}/><path id="b"/>"#);
            assert_eq!(seen("", &all), "b", "{square}");
        }
        // Handed down, and set again further in.
        let lines = r#"<path id="a"/><g stroke="none"><path id="b"/><path id="c" fill="red"/></g>"#;
        assert_eq!(seen(r#"fill="none" stroke="currentColor""#, lines), "ac");
        let classes = r#"<style>.st0{fill:none;} .st1{fill:none;stroke:#f00} line{stroke:#000}</style>
          <rect id="a" class="st0"/><path id="b" class="st1"/><line id="c" fill="none"/>"#;
        assert_eq!(seen("", classes), "bc");
        // Where nothing is painted at all, or by a rule that isn't read
        // here, that says nothing.
        let none = r#"<path id="a" fill="none"/><path id="b" fill="none"/>"#;
        assert_eq!(seen("", none), "ab");
        let other =
            r#"<style>g path{stroke:red}</style><g><path id="a" fill="none"/></g><path id="b"/>"#;
        assert_eq!(seen("", other), "ab");
    }

    /// The box of what `inner` draws, and how many points it has.
    fn drawn(inner: &str) -> (String, usize) {
        drawn_on("", inner)
    }

    /// [`drawn`] on a page that says `root` of itself.
    fn drawn_on(root: &str, inner: &str) -> (String, usize) {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {root}>{inner}</svg>"#);
        let doc = Document::parse(&svg).unwrap();
        let d = Drawing::of(&doc);
        let n = doc.root_element().last_element_child().unwrap();
        let at = d.at(&n, &d.top(ID));
        let (all, Under { m, .. }) = match n.tag_name().name() {
            "use" => d.used(&n, &at),
            "svg" => (n.children().filter(Node::is_element).collect(), at),
            _ => (vec![n], at),
        };
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut many = 0;
        for (line, _) in all.iter().flat_map(|n| lines(n, Some(0.01))) {
            many += line.len();
            for p in line {
                let (x, y) = crate::svg_import::apply(&m, p);
                b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
        (format!("{:.2} {:.2} {:.2} {:.2}", b.0, b.1, b.2, b.3), many)
    }

    #[test]
    fn corners_are_rounded_and_symbols_land_where_theyre_used() {
        let (sharp, points) = drawn(r#"<rect x="1" y="2" width="50" height="30"/>"#);
        assert_eq!((sharp.as_str(), points), ("1.00 2.00 51.00 32.00", 4));
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect x="1" y="2" width="50" height="30" rx="6"/></svg>"#;
        let doc = Document::parse(svg).unwrap();
        let rect = doc.root_element().first_element_child().unwrap();
        let line = lines(&rect, Some(0.01)).remove(0).0;
        assert!(line.len() > 24);
        // Every point is on a side, or 6 from the middle of its corner.
        for &(x, y) in &line {
            let (dx, dy) = ((x - 26.0).abs() - 19.0, (y - 17.0).abs() - 9.0);
            let off = if dx > 0.0 && dy > 0.0 {
                libm::hypot(dx, dy) - 6.0
            } else {
                dx.max(dy) - 6.0
            };
            assert!(off.abs() < 1e-9, "({x}, {y}) is {off} off");
        }
        // No more than half a side.
        let (pill, _) = drawn(r#"<rect width="50" height="30" rx="99"/>"#);
        assert_eq!(pill, "0.00 0.00 50.00 30.00");
        // As Illustrator writes a symbol: its middle at 0, 0.
        let symbol = r##"<symbol id="s" viewBox="-10 -10 20 20"><rect x="-10" y="-10" width="20" height="20"/></symbol>"##;
        let (plain, _) = drawn(&format!(
            r##"{symbol}<use href="#s" width="20" height="20" x="-10" y="-10"/>"##
        ));
        assert_eq!(plain, "-10.00 -10.00 10.00 10.00");
        let (large, _) = drawn(&format!(
            r##"{symbol}<use href="#s" width="40" height="60" x="5" y="5"/>"##
        ));
        assert_eq!(large, "5.00 15.00 45.00 55.00");
        // One that doesn't say how large is as large as the page.
        let page = r#"viewBox="0 0 200 100""#;
        let (fills, _) = drawn_on(page, &format!(r##"{symbol}<use href="#s"/>"##));
        assert_eq!(fills, "50.00 0.00 150.00 100.00");
        // A drawing in the drawing, likewise.
        let inner = r#"<svg x="5" y="5" width="40" height="60" viewBox="-10 -10 20 20"><rect x="-10" y="-10" width="20" height="20"/></svg>"#;
        assert_eq!(drawn(inner).0, large);
    }

    #[test]
    fn lengths_have_units_of_their_own_or_go_by_the_page() {
        // As a script writes them: a px is the unit, and 25.4 mm are 96.
        let (mm, _) = drawn(r#"<rect x="25.4mm" y="1in" width="50.8mm" height="72pt"/>"#);
        assert_eq!(mm, "96.00 96.00 288.00 192.00");
        let page = r#"width="100mm" height="50mm" viewBox="0 0 400 200""#;
        let (share, _) = drawn_on(page, r#"<rect x="25%" width="50%" height="100%"/>"#);
        assert_eq!(share, "100.00 0.00 300.00 200.00");
        let (round, _) = drawn_on(
            r#"viewBox="0 0 200 200""#,
            r#"<circle cx="50%" cy="50%" r="45%"/>"#,
        );
        assert_eq!(round, "10.00 10.00 190.00 190.00");
        // Without a view box the page's own size is it.
        let (own, _) = drawn_on(
            r#"width="300" height="100""#,
            r#"<rect width="100%" height="100%"/>"#,
        );
        assert_eq!(own, "0.00 0.00 300.00 100.00");
    }
}
