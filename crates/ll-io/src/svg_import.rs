//! SVG import for silhouettes (PLAN M2b): an SVG file's shapes as polygons,
//! and the largest closed one fitted to a size as a piece outline.
//!
//! Reads `path` (every command, absolute and relative; curves and arcs are
//! flattened), `polygon`, `rect`, `circle` and `ellipse`, with `transform`
//! (`matrix`, `translate`, `scale`, `rotate`) on any element or group.
//! Pure: callers read the file and pass the text.

use roxmltree::{Document, Node};

/// Why a file couldn't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    /// Not XML.
    #[error("not a readable SVG: {0}")]
    Xml(String),
    /// No closed shape in it.
    #[error("the SVG has no closed shape to use as an outline")]
    NoShape,
}

pub(crate) type P = (f64, f64);
/// An affine transform [a b c d e f]: x' = a·x + c·y + e, y' = b·x + d·y + f.
pub(crate) type Tf = [f64; 6];

pub(crate) const ID: Tf = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Segments per curve.
const STEPS: u32 = 24;

pub(crate) fn mul(m: &Tf, n: &Tf) -> Tf {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

pub(crate) fn apply(m: &Tf, p: P) -> P {
    (
        m[0] * p.0 + m[2] * p.1 + m[4],
        m[1] * p.0 + m[3] * p.1 + m[5],
    )
}

pub(crate) fn numbers(s: &str) -> Vec<f64> {
    // Numbers may run together ("1-2", "1.5.5"), as SVG allows.
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f64>| {
        if let Ok(v) = cur.parse::<f64>() {
            out.push(v);
        }
        cur.clear();
    };
    let mut prev = ' ';
    for ch in s.chars() {
        let starts_new = (ch == '-' || ch == '+') && !matches!(prev, 'e' | 'E')
            || (ch == '.' && cur.contains('.') && !cur.contains(['e', 'E']));
        if ch.is_ascii_digit() || ch == '.' || ch == 'e' || ch == 'E' || ch == '-' || ch == '+' {
            if starts_new && !cur.is_empty() {
                flush(&mut cur, &mut out);
            }
            cur.push(ch);
        } else if !cur.is_empty() {
            flush(&mut cur, &mut out);
        }
        prev = ch;
    }
    if !cur.is_empty() {
        flush(&mut cur, &mut out);
    }
    out
}

pub(crate) fn transform(s: &str) -> Tf {
    let mut m = ID;
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let v = numbers(&rest[open + 1..open + close]);
        let g = |i: usize, d: f64| v.get(i).copied().unwrap_or(d);
        let t: Tf = match name {
            "matrix" if v.len() == 6 => [v[0], v[1], v[2], v[3], v[4], v[5]],
            "translate" => [1.0, 0.0, 0.0, 1.0, g(0, 0.0), g(1, 0.0)],
            "scale" => [g(0, 1.0), 0.0, 0.0, g(1, g(0, 1.0)), 0.0, 0.0],
            "rotate" => {
                let a = g(0, 0.0).to_radians();
                let (s, c) = (libm_sin(a), libm_cos(a));
                let r = [c, s, -s, c, 0.0, 0.0];
                let (cx, cy) = (g(1, 0.0), g(2, 0.0));
                mul(
                    &mul(&[1.0, 0.0, 0.0, 1.0, cx, cy], &r),
                    &[1.0, 0.0, 0.0, 1.0, -cx, -cy],
                )
            }
            _ => ID,
        };
        m = mul(&m, &t);
        rest = &rest[open + close + 1..];
    }
    m
}

pub(crate) fn libm_sin(a: f64) -> f64 {
    libm::sin(a)
}
pub(crate) fn libm_cos(a: f64) -> f64 {
    libm::cos(a)
}

/// The closed subpaths of path data `d`.
fn path(d: &str) -> Vec<Vec<P>> {
    path_ex(d, None)
        .into_iter()
        .filter(|(p, _)| p.len() >= 3)
        .map(|(p, _)| p)
        .collect()
}

/// Segments for a curve whose control polygon's largest second difference
/// is `dd` (user units), within `tol` (Wang's bound), or [`STEPS`].
fn curve_steps(dd: f64, tol: Option<f64>) -> u32 {
    match tol {
        Some(t) if t > 0.0 => {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped"
            )]
            let n = libm::ceil(libm::sqrt(0.75 * dd / t)).clamp(2.0, 4_096.0) as u32;
            n
        }
        _ => STEPS,
    }
}

/// Every subpath of `d` with whether it was closed (`Z`): curves flattened
/// within `tol` user units (Wang's bound), or into [`STEPS`] segments. An
/// open subpath keeps two points or more; a closed one three.
pub(crate) fn path_ex(d: &str, tol: Option<f64>) -> Vec<(Vec<P>, bool)> {
    let mut out: Vec<(Vec<P>, bool)> = Vec::new();
    let mut cur: Vec<P> = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    let mut last_ctrl: Option<P> = None;
    let mut cmd = 'M';
    let mut i = 0;
    let chars: Vec<char> = d.chars().collect();
    let mut args: Vec<f64>;
    let close = |cur: &mut Vec<P>, out: &mut Vec<(Vec<P>, bool)>, closed: bool| {
        if cur.len() >= if closed { 3 } else { 2 } {
            out.push((std::mem::take(cur), closed));
        } else {
            cur.clear();
        }
    };
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() {
            cmd = chars[i];
            i += 1;
        }
        let begin = i;
        while i < chars.len() && !chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        args = numbers(&chars[begin..i].iter().collect::<String>());
        let rel = cmd.is_ascii_lowercase();
        let n = match cmd.to_ascii_uppercase() {
            'Z' => 0,
            'H' | 'V' => 1,
            'M' | 'L' | 'T' => 2,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            _ => break,
        };
        if n == 0 {
            if let Some(&f) = cur.first() {
                (x, y) = f;
            }
            close(&mut cur, &mut out, true);
            last_ctrl = None;
            continue;
        }
        let mut k = 0;
        while k + n <= args.len() {
            let a = &args[k..k + n];
            let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
            match cmd.to_ascii_uppercase() {
                'M' => {
                    if k == 0 {
                        close(&mut cur, &mut out, false);
                        (x, y) = (ox + a[0], oy + a[1]);
                        start = (x, y);
                        cur.push((x, y));
                    } else {
                        (x, y) = (ox + a[0], oy + a[1]);
                        cur.push((x, y));
                    }
                    last_ctrl = None;
                }
                'L' | 'T' => {
                    (x, y) = (ox + a[0], oy + a[1]);
                    cur.push((x, y));
                    last_ctrl = None;
                }
                'H' => {
                    x = if rel { x + a[0] } else { a[0] };
                    cur.push((x, y));
                    last_ctrl = None;
                }
                'V' => {
                    y = if rel { y + a[0] } else { a[0] };
                    cur.push((x, y));
                    last_ctrl = None;
                }
                'C' | 'S' => {
                    let (c1, c2, e) = if cmd.eq_ignore_ascii_case(&'C') {
                        (
                            (ox + a[0], oy + a[1]),
                            (ox + a[2], oy + a[3]),
                            (ox + a[4], oy + a[5]),
                        )
                    } else {
                        let c1 = last_ctrl.map_or((x, y), |c| (2.0 * x - c.0, 2.0 * y - c.1));
                        (c1, (ox + a[0], oy + a[1]), (ox + a[2], oy + a[3]))
                    };
                    let p0 = (x, y);
                    let dd = libm::hypot(p0.0 - 2.0 * c1.0 + c2.0, p0.1 - 2.0 * c1.1 + c2.1).max(
                        libm::hypot(c1.0 - 2.0 * c2.0 + e.0, c1.1 - 2.0 * c2.1 + e.1),
                    );
                    let steps = curve_steps(dd, tol);
                    for s in 1..=steps {
                        let t = f64::from(s) / f64::from(steps);
                        let u = 1.0 - t;
                        cur.push((
                            u * u * u * p0.0
                                + 3.0 * u * u * t * c1.0
                                + 3.0 * u * t * t * c2.0
                                + t * t * t * e.0,
                            u * u * u * p0.1
                                + 3.0 * u * u * t * c1.1
                                + 3.0 * u * t * t * c2.1
                                + t * t * t * e.1,
                        ));
                    }
                    last_ctrl = Some(c2);
                    (x, y) = e;
                }
                'Q' => {
                    let (c, e) = ((ox + a[0], oy + a[1]), (ox + a[2], oy + a[3]));
                    let p0 = (x, y);
                    // A quadratic's second difference is a cubic's 3/2.
                    let dd =
                        libm::hypot(p0.0 - 2.0 * c.0 + e.0, p0.1 - 2.0 * c.1 + e.1) * 2.0 / 3.0;
                    let steps = curve_steps(dd, tol);
                    for s in 1..=steps {
                        let t = f64::from(s) / f64::from(steps);
                        let u = 1.0 - t;
                        cur.push((
                            u * u * p0.0 + 2.0 * u * t * c.0 + t * t * e.0,
                            u * u * p0.1 + 2.0 * u * t * c.1 + t * t * e.1,
                        ));
                    }
                    last_ctrl = None;
                    (x, y) = e;
                }
                'A' => {
                    let e = (ox + a[5], oy + a[6]);
                    arc(
                        (x, y),
                        e,
                        a[0],
                        a[1],
                        a[2],
                        a[3] != 0.0,
                        a[4] != 0.0,
                        &mut cur,
                    );
                    (x, y) = e;
                    last_ctrl = None;
                }
                _ => {}
            }
            k += n;
        }
        let _ = start;
    }
    close(&mut cur, &mut out, false);
    out
}

/// An SVG elliptical arc, flattened (SVG implementation notes F.6).
#[expect(clippy::too_many_arguments, reason = "the SVG arc parameters")]
fn arc(p0: P, p1: P, rx: f64, ry: f64, rot: f64, large: bool, sweep: bool, out: &mut Vec<P>) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        out.push(p1);
        return;
    }
    let phi = rot.to_radians();
    let (s, c) = (libm_sin(phi), libm_cos(phi));
    let dx = (p0.0 - p1.0) / 2.0;
    let dy = (p0.1 - p1.1) / 2.0;
    let x1 = c * dx + s * dy;
    let y1 = -s * dx + c * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= libm::sqrt(lambda);
        ry *= libm::sqrt(lambda);
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = if den == 0.0 {
        0.0
    } else {
        libm::sqrt(num / den)
    };
    if large == sweep {
        k = -k;
    }
    let cx1 = k * rx * y1 / ry;
    let cy1 = -k * ry * x1 / rx;
    let cx = c * cx1 - s * cy1 + (p0.0 + p1.0) / 2.0;
    let cy = s * cx1 + c * cy1 + (p0.1 + p1.1) / 2.0;
    let ang = |ux: f64, uy: f64| libm::atan2(uy, ux);
    let t1 = ang((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang((-x1 - cx1) / rx, (-y1 - cy1) / ry) - t1;
    let tau = core::f64::consts::TAU;
    if sweep && dt < 0.0 {
        dt += tau;
    } else if !sweep && dt > 0.0 {
        dt -= tau;
    }
    for i in 1..=STEPS {
        let t = t1 + dt * f64::from(i) / f64::from(STEPS);
        let (st, ct) = (libm_sin(t), libm_cos(t));
        out.push((
            cx + c * rx * ct - s * ry * st,
            cy + s * rx * ct + c * ry * st,
        ));
    }
}

pub(crate) fn attr(n: &Node<'_, '_>, name: &str) -> f64 {
    n.attribute(name)
        .and_then(|v| numbers(v).first().copied())
        .unwrap_or(0.0)
}

/// A closed shape and the id it was tagged with (its own, or its nearest
/// group's).
type Tagged = (Option<String>, Vec<P>);

fn walk(n: Node<'_, '_>, m: Tf, tag: Option<&str>, out: &mut Vec<Tagged>) {
    let m = n
        .attribute("transform")
        .map_or(m, |t| mul(&m, &transform(t)));
    let tag = n.attribute("id").or(tag);
    let ell = |cx: f64, cy: f64, rx: f64, ry: f64| -> Vec<P> {
        (0..96)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 96.0;
                (cx + rx * libm_cos(a), cy + ry * libm_sin(a))
            })
            .collect()
    };
    let shapes: Vec<Vec<P>> = match n.tag_name().name() {
        "path" => n.attribute("d").map(path).unwrap_or_default(),
        "polygon" => {
            let v = numbers(n.attribute("points").unwrap_or(""));
            vec![v.chunks_exact(2).map(|c| (c[0], c[1])).collect()]
        }
        "rect" => {
            let (x, y, w, h) = (
                attr(&n, "x"),
                attr(&n, "y"),
                attr(&n, "width"),
                attr(&n, "height"),
            );
            vec![vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]]
        }
        "circle" => {
            let r = attr(&n, "r");
            vec![ell(attr(&n, "cx"), attr(&n, "cy"), r, r)]
        }
        "ellipse" => vec![ell(
            attr(&n, "cx"),
            attr(&n, "cy"),
            attr(&n, "rx"),
            attr(&n, "ry"),
        )],
        "defs" | "clipPath" | "mask" | "symbol" | "pattern" => return,
        _ => Vec::new(),
    };
    for s in shapes {
        if s.len() >= 3 {
            out.push((
                tag.map(str::to_owned),
                s.into_iter().map(|p| apply(&m, p)).collect(),
            ));
        }
    }
    for c in n.children().filter(Node::is_element) {
        walk(c, m, tag, out);
    }
}

/// The file's closed shapes, in mm (from width/height and viewBox when the
/// file says; user units are taken as mm otherwise).
pub fn shapes(text: &str) -> Result<Vec<Vec<(f64, f64)>>, ImportError> {
    Ok(tagged(text)?.into_iter().map(|(_, s)| s).collect())
}

/// [`shapes`] with each shape's id (its own `id`, or the nearest enclosing
/// group's; the root `svg` element's id doesn't count).
fn tagged(text: &str) -> Result<Vec<Tagged>, ImportError> {
    let doc = Document::parse(text).map_err(|e| ImportError::Xml(e.to_string()))?;
    let root = doc.root_element();
    let unit = |v: &str| -> Option<f64> {
        let n = numbers(v).first().copied()?;
        Some(if v.ends_with("mm") {
            n
        } else if v.ends_with("cm") {
            n * 10.0
        } else if v.ends_with("in") {
            n * 25.4
        } else if v.ends_with("pt") {
            n * 25.4 / 72.0
        } else {
            n * 25.4 / 96.0 // px
        })
    };
    let vb: Vec<f64> = root.attribute("viewBox").map(numbers).unwrap_or_default();
    let mut m = ID;
    if vb.len() == 4 && vb[2] > 0.0 && vb[3] > 0.0 {
        let w = root.attribute("width").and_then(unit).unwrap_or(vb[2]);
        let h = root.attribute("height").and_then(unit).unwrap_or(vb[3]);
        m = [
            w / vb[2],
            0.0,
            0.0,
            h / vb[3],
            -vb[0] * w / vb[2],
            -vb[1] * h / vb[3],
        ];
    }
    let mut out = Vec::new();
    for c in root.children().filter(Node::is_element) {
        walk(c, m, None, &mut out);
    }
    if out.is_empty() {
        return Err(ImportError::NoShape);
    }
    Ok(out)
}

fn area(p: &[P]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

/// A silhouette: vertices (µm, centred), width and height (µm).
pub type Imported = (Vec<(i32, i32)>, i32, i32);

/// Every closed shape in the file as one motif (an inlay's pockets and
/// inserts), scaled together so the longer side of their combined box is
/// `size_um`, and centred on that box. Points closer than 0.2 mm merge.
pub fn motif(text: &str, size_um: i32) -> Result<Vec<Vec<(i32, i32)>>, ImportError> {
    let all = shapes(text)?;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in all.iter().flatten() {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let span = (x1 - x0).max(y1 - y0);
    if span <= 0.0 {
        return Err(ImportError::NoShape);
    }
    let k = f64::from(size_um) / span;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let out: Vec<Vec<(i32, i32)>> = all
        .iter()
        .map(|shape| {
            let mut pts: Vec<(i32, i32)> = Vec::new();
            #[expect(clippy::cast_possible_truncation, reason = "scaled to the piece size")]
            for &(x, y) in shape {
                let p = (
                    libm::round((x - cx) * k) as i32,
                    libm::round((y - cy) * k) as i32,
                );
                if pts.last().is_none_or(|q: &(i32, i32)| {
                    i64::from(q.0 - p.0).pow(2) + i64::from(q.1 - p.1).pow(2) >= 200 * 200
                }) {
                    pts.push(p);
                }
            }
            pts
        })
        .filter(|p| p.len() >= 3)
        .collect();
    if out.is_empty() {
        return Err(ImportError::NoShape);
    }
    Ok(out)
}

/// A tagged region of a silhouette: its id and vertices (µm, in the
/// silhouette's coordinates).
pub type Region = (String, Vec<(i32, i32)>);

/// [`silhouette`] plus its **regions** (PLAN §8): every other closed shape
/// with an id (its own or its group's), scaled and centred the same way,
/// e.g. a head, wing or eye. Regions outside the outline are dropped later
/// by clipping; shapes without an id are ignored.
pub fn silhouette_regions(
    text: &str,
    size_um: i32,
) -> Result<(Imported, Vec<Region>), ImportError> {
    let all = tagged(text)?;
    let best = all
        .iter()
        .enumerate()
        .max_by(|a, b| area(&a.1.1).abs().total_cmp(&area(&b.1.1).abs()))
        .map(|(i, _)| i)
        .ok_or(ImportError::NoShape)?;
    let outline = &all[best].1;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in outline {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let span = (x1 - x0).max(y1 - y0);
    if span <= 0.0 {
        return Err(ImportError::NoShape);
    }
    let k = f64::from(size_um) / span;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let scale = |shape: &[P]| -> Vec<(i32, i32)> {
        let mut pts: Vec<(i32, i32)> = Vec::new();
        #[expect(clippy::cast_possible_truncation, reason = "scaled to the piece size")]
        for &(x, y) in shape {
            let p = (
                libm::round((x - cx) * k) as i32,
                libm::round((y - cy) * k) as i32,
            );
            if pts.last().is_none_or(|q: &(i32, i32)| {
                i64::from(q.0 - p.0).pow(2) + i64::from(q.1 - p.1).pow(2) >= 200 * 200
            }) {
                pts.push(p);
            }
        }
        pts
    };
    let pts = scale(outline);
    if pts.len() < 3 {
        return Err(ImportError::NoShape);
    }
    #[expect(clippy::cast_possible_truncation, reason = "scaled to the piece size")]
    let (w, h) = (
        libm::round((x1 - x0) * k) as i32,
        libm::round((y1 - y0) * k) as i32,
    );
    let regions = all
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != best)
        .filter_map(|(_, (tag, shape))| {
            let p = scale(shape);
            Some((tag.clone()?, p)).filter(|(_, p)| p.len() >= 3)
        })
        .collect();
    Ok(((pts, w, h), regions))
}

/// The file's largest closed shape, scaled so its longer side is `size_um`
/// and centred on its bounding box: (vertices in µm, width, height).
/// Points closer than 0.2 mm are merged.
pub fn silhouette(text: &str, size_um: i32) -> Result<Imported, ImportError> {
    Ok(silhouette_regions(text, size_um)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_come_from_ids_and_groups_scaled_with_the_outline() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" id="root">
            <rect x="0" y="0" width="100" height="100"/>
            <circle id="eye" cx="30" cy="30" r="5"/>
            <g id="wing"><rect x="50" y="50" width="20" height="10"/><rect x="50" y="70" width="20" height="10"/></g>
            <rect x="10" y="80" width="5" height="5"/>
        </svg>"#;
        let ((pts, w, h), regions) = silhouette_regions(svg, 200_000).unwrap();
        assert_eq!((w, h), (200_000, 200_000));
        assert_eq!(pts.len(), 4);
        let names: Vec<&str> = regions.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["eye", "wing", "wing"]);
        // The eye: 5 mm radius at (30, 30) → 10 mm at (-40, -40) mm.
        let eye = &regions[0].1;
        let cx = eye.iter().map(|p| i64::from(p.0)).sum::<i64>() / eye.len() as i64;
        assert!((cx + 40_000).abs() < 200, "{cx}");
        let r = eye.iter().map(|p| p.0).max().unwrap() - eye.iter().map(|p| p.0).min().unwrap();
        assert!((r - 20_000).abs() < 300, "{r}");
        assert_eq!(silhouette(svg, 200_000).unwrap().0, pts);
    }

    const HEART: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="90mm" viewBox="0 0 100 90">
<g transform="translate(0,0)"><path d="M50 85 C 10 60 0 40 0 25 A 25 25 0 0 1 50 20 A 25 25 0 0 1 100 25 C 100 40 90 60 50 85 Z"/></g>
<circle cx="5" cy="5" r="1"/></svg>"#;

    #[test]
    fn a_heart_is_read_scaled_and_centred() {
        let (pts, w, h) = silhouette(HEART, 200_000).unwrap();
        assert_eq!(w, 200_000, "the longer side is the size");
        assert!((h - 180_000).abs() < 6_000, "{h}");
        let xs: Vec<i32> = pts.iter().map(|p| p.0).collect();
        assert!(
            xs.iter().min().unwrap().abs() - xs.iter().max().unwrap().abs() < 2,
            "centred"
        );
        assert!(pts.len() > 40, "curves are flattened");
    }

    #[test]
    fn transforms_and_units_apply() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="2in" height="2in" viewBox="0 0 200 200">
<rect x="0" y="0" width="100" height="50" transform="rotate(90 50 50) scale(1)"/></svg>"#;
        let s = shapes(svg).unwrap();
        let p = &s[0];
        // 100 × 50 user units, rotated 90° → 50 wide, 100 tall; 1 unit = 0.254 mm.
        let w = p.iter().map(|q| q.0).fold(f64::MIN, f64::max)
            - p.iter().map(|q| q.0).fold(f64::MAX, f64::min);
        assert!((w - 12.7).abs() < 0.01, "{w}");
    }

    #[test]
    fn numbers_run_together_like_svg_allows() {
        assert_eq!(numbers("1-2.5.5e1,3"), vec![1.0, -2.5, 5.0, 3.0]);
        assert!(shapes("<nope").is_err());
        assert_eq!(
            shapes(
                r#"<svg xmlns="http://www.w3.org/2000/svg"><line x1="0" y1="0" x2="1" y2="1"/></svg>"#
            ),
            Err(ImportError::NoShape)
        );
    }
}
