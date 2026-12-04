//! Finger-jointed boxes (PLAN §5.0's tile-set extras): an open box of five
//! panels with a lift-off lid, cut flat and glued, its joints interlocking
//! fingers one board thick.
//!
//! - **Who owns what:** the walls and the base are boards `t` thick. Along
//!   each joint the strip where two boards overlap is cut into an odd
//!   number of equal fingers, about 3 `t` wide and never under 3 mm, owned
//!   by the two boards in turn: the even ones (both ends) by the long walls
//!   on the walls' corners and the long walls and the side walls on their
//!   joints with the base; the odd ones by the other board. Each corner
//!   cube (where three boards meet, or two at the open top) belongs to the
//!   long walls, so every cube of the box's shell belongs to exactly one
//!   board and the panels fit without a gap or an overlap.
//! - **Symmetric:** with an odd count, finger k and finger n − 1 − k have
//!   the same owner, so a panel's pattern reads the same from either end
//!   and either face; the two long walls are the same part, as are the two
//!   side walls.
//! - **Sizes:** `inner` is the space inside (width, depth, height above
//!   the base). Outside, the box is `t` larger each way across and `t`
//!   taller (the base).
//! - **Kerf:** every part's outline is grown by half the kerf, so the
//!   fingers and the notches come out at true size and fit snug, to be
//!   glued; the notches' inside corners keep the beam's radius.
//! - **Lid:** a board the box's outside size, with a lip glued under it
//!   that drops inside the walls with `lid_clearance` to spare round it:
//!   a frame of four strips [`LIP`] wide (a whole board would take a sheet
//!   of its own), glued `t` + `lid_clearance` in from the lid's edges.
//!
//! Lengths are µm; each part is drawn with its corner at the origin.

use crate::pipeline::TOL_FULL;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};

/// The narrowest finger, µm (PLAN §5.0: fingers at least 3 mm wide).
pub const FINGER_MIN: i32 = 3_000;
/// The lid's lip strips' width, µm.
pub const LIP: i32 = 8_000;
/// The fewest fingers along a joint.
pub const FINGERS_MIN: i32 = 3;

/// What to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxSpec {
    /// The space inside: width, depth and height above the base, µm.
    pub inner: (i32, i32, i32),
    /// The boards' thickness, µm.
    pub thickness: i32,
    /// Make the lid (its board and its lip).
    pub lid: bool,
    /// The lid's lip keeps this far inside the walls, µm.
    pub lid_clearance: i32,
}

/// One part, true size (not grown by the kerf), its corner at the origin.
#[derive(Clone, Debug)]
pub struct Part {
    /// "long wall", "side wall", "base", "lid", "lid lip strip".
    pub name: &'static str,
    /// Its bounding box, µm.
    pub size: (i32, i32),
    /// Its outline.
    pub shapes: Vec<Shape>,
    /// Lines to engrave on it.
    pub engrave: Vec<Contour>,
}

/// An edge of a panel.
#[derive(Clone, Copy, Debug)]
enum Edge {
    /// Straight (the open top).
    Plain,
    /// `n` fingers between the corners; the panel keeps the even ones
    /// (`even`) or the odd ones.
    Fingers { n: i32, even: bool },
}

/// The fingers along a joint whose length between the corners is `len`:
/// an odd count, each about 3 `t` wide and at least [`FINGER_MIN`].
fn fingers(len: i32, t: i32) -> i32 {
    let target = (3 * t).max(2 * FINGER_MIN);
    let mut n = ((len + target / 2) / target).max(1);
    if n % 2 == 0 {
        n += if len / (n + 1) >= FINGER_MIN { 1 } else { -1 };
    }
    while n > 1 && len / n < FINGER_MIN {
        n -= 2;
    }
    // At least three where three fit.
    while n < FINGERS_MIN && len / (n + 2) >= FINGER_MIN {
        n += 2;
    }
    n.max(1)
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    vec![vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]]
}

/// A panel `a` × `b` with its edges (bottom y = 0, right x = a, top y = b,
/// left x = 0, each a `t` deep strip) and its corners (at (0, 0), (a, 0),
/// (a, b), (0, b)) kept or cut away.
fn panel(
    a: i32,
    b: i32,
    t: i32,
    edges: [Edge; 4],
    corners: [bool; 4],
) -> Result<Vec<Shape>, String> {
    let mut cut: Vec<Shape> = Vec::new();
    for (e, edge) in edges.iter().enumerate() {
        let Edge::Fingers { n, even } = *edge else {
            continue;
        };
        let len = if e % 2 == 0 { a } else { b };
        for k in 0..n {
            if (k % 2 == 0) == even {
                continue;
            }
            let s0 = t + (len - 2 * t) * k / n;
            let s1 = t + (len - 2 * t) * (k + 1) / n;
            cut.push(match e {
                0 => rect(s0, 0, s1, t),
                1 => rect(a - t, s0, a, s1),
                2 => rect(s0, b - t, s1, b),
                _ => rect(0, s0, t, s1),
            });
        }
    }
    for (c, &kept) in corners.iter().enumerate() {
        if !kept {
            let (x, y) = [(0, 0), (a - t, 0), (a - t, b - t), (0, b - t)][c];
            cut.push(rect(x, y, x + t, y + t));
        }
    }
    let whole = [rect(0, 0, a, b)];
    if cut.is_empty() {
        return Ok(whole.to_vec());
    }
    boolean(&whole, &cut, Bool::Difference).map_err(|e| e.to_string())
}

/// The box's parts: two long walls, two side walls, the base and (with
/// `lid`) the lid and its lip.
///
/// # Errors
/// A joint too short for three fingers of at least 3 mm, or a lid lip
/// with no room.
pub fn parts(spec: &BoxSpec) -> Result<Vec<Part>, String> {
    let t = spec.thickness;
    let (w, d, h) = spec.inner;
    if t <= 0 {
        return Err("the boards need a thickness".to_owned());
    }
    let (ow, od, oh) = (w + 2 * t, d + 2 * t, h + t);
    let shortest = FINGERS_MIN * FINGER_MIN;
    for (what, len) in [("width", w), ("depth", d), ("height", h - t)] {
        if len < shortest {
            return Err(format!(
                "the box's inside {what} leaves {} mm along a joint: three fingers need at least {} mm",
                mm(len.max(0)),
                mm(shortest)
            ));
        }
    }
    let (nx, ny, nz) = (fingers(w, t), fingers(d, t), fingers(oh - 2 * t, t));
    let f = |n: i32, even: bool| Edge::Fingers { n, even };
    let part = |name, size: (i32, i32), shapes| Part {
        name,
        size,
        shapes,
        engrave: Vec::new(),
    };
    let long = panel(
        ow,
        oh,
        t,
        [f(nx, true), f(nz, true), Edge::Plain, f(nz, true)],
        [true; 4],
    )?;
    let side = panel(
        od,
        oh,
        t,
        [f(ny, true), f(nz, false), Edge::Plain, f(nz, false)],
        [false; 4],
    )?;
    let base = panel(
        ow,
        od,
        t,
        [f(nx, false), f(ny, false), f(nx, false), f(ny, false)],
        [false; 4],
    )?;
    let mut out = vec![
        part("base", (ow, od), base),
        part("long wall", (ow, oh), long.clone()),
        part("long wall", (ow, oh), long),
        part("side wall", (od, oh), side.clone()),
        part("side wall", (od, oh), side),
    ];
    if spec.lid {
        // A frame of four strips, the long ones across its whole width.
        let (lw, ld) = (w - 2 * spec.lid_clearance, d - 2 * spec.lid_clearance);
        if lw < 4 * LIP || ld < 4 * LIP {
            return Err(
                "the lid's lip has no room inside the walls: use a smaller clearance".to_owned(),
            );
        }
        out.insert(1, part("lid", (ow, od), vec![rect(0, 0, ow, od)]));
        for (len, n) in [(lw, 2), (ld - 2 * LIP, 2)] {
            for _ in 0..n {
                out.push(part(
                    "lid lip strip",
                    (len, LIP),
                    vec![rect(0, 0, len, LIP)],
                ));
            }
        }
    }
    Ok(out)
}

/// The parts laid out on sheets (shelves, largest first as given), each
/// outline grown by half the kerf and released, its engraving first.
///
/// # Errors
/// A part bigger than the sheet, or a failed offset.
pub fn sheets(
    parts: &[Part],
    kerf: i32,
    sheet: (i32, i32),
    margin: i32,
    gap: i32,
) -> Result<Vec<Document>, String> {
    let half = kerf / 2;
    let sizes: Vec<(i32, i32)> = parts
        .iter()
        .map(|p| (p.size.0 + kerf, p.size.1 + kerf))
        .collect();
    let at = ll_gen::nest::shelf(&sizes, sheet, margin, gap).map_err(|e| match e {
        ll_gen::nest::NestError::TooBig { index, w, h, .. } => format!(
            "the box's {} ({} × {} mm) doesn't fit the sheet ({} × {} mm)",
            parts[index].name,
            mm(w - kerf),
            mm(h - kerf),
            mm(sheet.0),
            mm(sheet.1)
        ),
    })?;
    let n = at.iter().map(|a| a.sheet + 1).max().unwrap_or(0);
    let mut docs: Vec<Document> = (0..n)
        .map(|_| Document {
            width_um: sheet.0,
            height_um: sheet.1,
            paths: vec![
                PathItem {
                    op: Op::Engrave,
                    contours: Vec::new(),
                },
                PathItem {
                    op: Op::Release,
                    contours: Vec::new(),
                },
            ],
        })
        .collect();
    for (p, a) in parts.iter().zip(&at) {
        let (dx, dy) = (a.x + half, a.y + half);
        let grown = offset(&p.shapes, half, TOL_FULL).map_err(|e| e.to_string())?;
        let doc = &mut docs[a.sheet];
        doc.paths[1]
            .contours
            .extend(crate::inlay::place(&grown, dx, dy));
        doc.paths[0]
            .contours
            .extend(p.engrave.iter().map(|c| c.translated(dx, dy)));
    }
    for d in &mut docs {
        d.paths.retain(|p| !p.contours.is_empty());
    }
    Ok(docs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> BoxSpec {
        BoxSpec {
            inner: (242_000, 242_000, 14_000),
            thickness: 3_000,
            lid: true,
            lid_clearance: 500,
        }
    }

    /// Even–odd point in the part's outline.
    fn inside(s: &[Shape], x: f64, y: f64) -> bool {
        let mut n = 0;
        for ring in s.iter().flatten() {
            for (i, a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let (ay, by) = (f64::from(a.y), f64::from(b.y));
                if (ay > y) != (by > y) {
                    let cx = f64::from(a.x) + (y - ay) / (by - ay) * f64::from(b.x - a.x);
                    if x < cx {
                        n += 1;
                    }
                }
            }
        }
        n % 2 == 1
    }

    #[test]
    fn finger_counts_are_odd_and_wide_enough() {
        for len in [9_000, 10_000, 14_000, 20_000, 100_000, 242_000, 300_000] {
            let n = fingers(len, 3_000);
            assert_eq!(n % 2, 1, "{len}");
            assert!(n >= 3, "{len}: {n}");
            assert!(len / n >= FINGER_MIN, "{len}: {n}");
            // About 3 t (9 mm), within a finger's worth.
            assert!((len / n - 9_000).abs() <= 9_000, "{len}: {n}");
        }
    }

    #[test]
    fn the_panels_fill_the_shell_once_with_no_gaps() {
        // Every point of the box's shell (sampled off the grid of finger
        // boundaries) lies in exactly one panel, folded up into place.
        for s in [
            spec(),
            BoxSpec {
                inner: (60_000, 37_000, 25_000),
                thickness: 6_000,
                lid: false,
                lid_clearance: 500,
            },
        ] {
            let t = s.thickness;
            let (w, d, h) = s.inner;
            let (ow, od, oh) = (w + 2 * t, d + 2 * t, h + t);
            let p = parts(&s).unwrap();
            let get = |name: &str| p.iter().find(|q| q.name == name).unwrap().shapes.clone();
            let (base, long, side) = (get("base"), get("long wall"), get("side wall"));
            // Which panels hold the point (x, y, z) of the box.
            let owners = |x: f64, y: f64, z: f64| {
                let (tf, owf, odf) = (f64::from(t), f64::from(ow), f64::from(od));
                let mut n = 0;
                if z < tf && inside(&base, x, y) {
                    n += 1;
                }
                if (y < tf || y > odf - tf) && inside(&long, x, z) {
                    n += 1;
                }
                if (x < tf || x > owf - tf) && inside(&side, y, z) {
                    n += 1;
                }
                n
            };
            let step = 250.0;
            let in_shell = |x: f64, y: f64, z: f64| {
                let tf = f64::from(t);
                z < tf || x < tf || y < tf || x > f64::from(ow) - tf || y > f64::from(od) - tf
            };
            let mut checked = 0;
            let mut z = step / 2.0 + 17.0;
            while z < f64::from(oh) {
                let mut y = step / 2.0 + 13.0;
                while y < f64::from(od) {
                    let mut x = step / 2.0 + 11.0;
                    while x < f64::from(ow) {
                        // Only near the edges and corners, where the joints are.
                        let near =
                            |v: f64, m: i32| v < 2.0 * f64::from(t) || v > f64::from(m - 2 * t);
                        if in_shell(x, y, z) && (near(x, ow) || near(y, od) || near(z, oh)) {
                            assert_eq!(owners(x, y, z), 1, "({x}, {y}, {z})");
                            checked += 1;
                        } else if !in_shell(x, y, z) {
                            assert_eq!(owners(x, y, z), 0, "({x}, {y}, {z}) inside");
                        }
                        x += step * 7.0;
                    }
                    y += step;
                }
                z += step;
            }
            assert!(checked > 1_000, "{checked}");
        }
    }

    #[test]
    fn the_sheets_grow_every_outline_by_half_a_kerf() {
        let p = parts(&spec()).unwrap();
        assert_eq!(p.len(), 10);
        let docs = sheets(&p, 170, (304_800, 304_800), 5_000, 3_000).unwrap();
        let outlines: Vec<&Contour> = docs
            .iter()
            .flat_map(|d| d.paths.iter().filter(|x| x.op == Op::Release))
            .flat_map(|x| &x.contours)
            .collect();
        assert_eq!(outlines.len(), 10);
        // Base, lid, then the walls and the lip strips together.
        assert_eq!(docs.len(), 3);
        for d in &docs {
            assert!(ll_export::svg::lint::lint(&ll_export::svg::write::write(d)).is_empty());
        }
        // The base, grown: 248 mm + a kerf each way.
        let (lo, hi) = outlines[0].vertices().fold(
            ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN)),
            |(lo, hi), q| {
                (
                    (lo.0.min(q.x), lo.1.min(q.y)),
                    (hi.0.max(q.x), hi.1.max(q.y)),
                )
            },
        );
        assert_eq!((hi.0 - lo.0, hi.1 - lo.1), (248_170, 248_170));
        // Too small a box, too big a part.
        let low = BoxSpec {
            inner: (242_000, 242_000, 8_000),
            ..spec()
        };
        assert!(parts(&low).unwrap_err().contains("height"));
        assert!(
            sheets(&p, 170, (200_000, 200_000), 5_000, 3_000)
                .unwrap_err()
                .contains("base")
        );
    }
}
