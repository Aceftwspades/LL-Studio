//! Integer SVG writer: every number is formatted from integer µm, so output is
//! byte-identical on every platform (ENGINEERING §8).

use super::Op;
use ll_core::geom::{Contour, Seg};
use std::fmt::Write as _;

/// One `<path>`: an operation and its contours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathItem {
    /// LightBurn layer.
    pub op: Op,
    /// Contours, written as subpaths of one `d`.
    pub contours: Vec<Contour>,
}

/// A sheet's worth of output, in cut order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Sheet width, µm.
    pub width_um: i32,
    /// Sheet height, µm.
    pub height_um: i32,
    /// Paths in cut order.
    pub paths: Vec<PathItem>,
}

/// µm → mm text with at most 3 decimals and no trailing zeros, from integers.
pub fn mm(um: i32) -> String {
    let v = i64::from(um);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    let (int, frac) = (a / 1000, a % 1000);
    if frac == 0 {
        format!("{sign}{int}")
    } else {
        let f = format!("{frac:03}");
        format!("{sign}{int}.{}", f.trim_end_matches('0'))
    }
}

/// The `d` attribute for `contours` (mm, integer-exact).
pub fn d_attr(contours: &[Contour]) -> String {
    let mut d = String::new();
    for (i, c) in contours.iter().enumerate() {
        if i > 0 {
            d.push(' ');
        }
        let _ = write!(d, "M{},{}", mm(c.start.x), mm(c.start.y));
        let mut cur = c.start;
        for s in &c.segs {
            match *s {
                // Axis-aligned lines use the shorter H/V forms.
                Seg::Line { to } if to.y == cur.y && to.x != cur.x => {
                    let _ = write!(d, " H{}", mm(to.x));
                }
                Seg::Line { to } if to.x == cur.x && to.y != cur.y => {
                    let _ = write!(d, " V{}", mm(to.y));
                }
                Seg::Line { to } => {
                    let _ = write!(d, " L{},{}", mm(to.x), mm(to.y));
                }
                Seg::Arc {
                    to,
                    radius,
                    large,
                    clockwise,
                } => {
                    let r = mm(radius);
                    let _ = write!(
                        d,
                        " A{r},{r} 0 {} {} {},{}",
                        u8::from(large),
                        u8::from(clockwise),
                        mm(to.x),
                        mm(to.y)
                    );
                }
            }
            cur = s.to();
        }
        if c.closed {
            d.push_str(" Z");
        }
    }
    d
}

/// Writes the document as SVG text (LF line endings).
pub fn write(doc: &Document) -> String {
    let (w, h) = (mm(doc.width_um), mm(doc.height_um));
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">"
    );
    for p in &doc.paths {
        let colour = p.op.colour();
        let fill = if p.op == Op::Engrave { colour } else { "none" };
        let tag =
            p.op.tag()
                .map_or_else(String::new, |t| format!(" data-ll=\"{t}\""));
        let _ = writeln!(
            out,
            "  <path d=\"{}\" fill=\"{fill}\" stroke=\"{colour}\" stroke-width=\"0.1\"{tag}/>",
            d_attr(&p.contours)
        );
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mm_formatting_is_integer_exact() {
        assert_eq!(mm(0), "0");
        assert_eq!(mm(50_000), "50");
        assert_eq!(mm(3_175), "3.175");
        assert_eq!(mm(1_500), "1.5");
        assert_eq!(mm(-20), "-0.02");
        assert_eq!(mm(1), "0.001");
    }
}
