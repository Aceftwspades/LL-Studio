//! `ll-cli lamp` (PLAN §5.0, M2f): a cylinder lamp shade from flat
//! flexure panels.
//!
//! - **Panels:** the shade's circumference (at the ply's mid-plane, where
//!   it neither stretches nor squeezes) split into the fewest panels that
//!   fit the sheet's width. Each panel's middle is a living hinge: columns
//!   of staggered vertical slots (the T8b bend test's pattern and link
//!   width), so it bends round the shade; solid bands top and bottom glue
//!   to the rings, and solid ends glue to the seam strips.
//! - **Rings:** a top ring and a bottom ring, their outer edge the shade's
//!   inside, hold it round. The bottom ring has a 3-spoke spider round the
//!   socket hole for an E26 lamp holder.
//! - **Seam strips:** one behind each joint between panels.
//! - **Bulb clearance (HARD):** at least 40 mm from the bulb to the wood,
//!   all round (PLAN §5.0); a shade too narrow for its bulb is refused.

use ll_core::geom::{Contour, Point, Seg};
use ll_export::shapes::{circle, rect};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};

/// Solid band at the top and bottom of a panel (glued to the rings), µm.
const BAND: i32 = 14_000;
/// Solid strip at each end of a panel (glued to a seam strip), µm.
const END: i32 = 7_000;
/// Slot width, length and the bridge between slots, µm (the bend test's).
const SLOT_W: i32 = 400;
const SLOT_LEN: i32 = 12_000;
const BRIDGE: i32 = 3_000;
/// Ring width, µm.
const RING: i32 = 10_000;
/// Sheet margin and part spacing, µm.
const MARGIN: i32 = 5_000;
const SPACING: i32 = 4_000;
/// Wood-to-bulb clearance, µm (PLAN §5.0 HARD check).
pub(crate) const CLEARANCE: i32 = 40_000;

/// A bulb's diameter, µm, by its code (A19, A21, G25, G40) or in mm.
pub(crate) fn bulb(v: &str) -> Option<i32> {
    Some(match v.to_ascii_uppercase().as_str() {
        "A19" => 60_000,
        "A21" => 67_000,
        "G25" => 80_000,
        "G30" => 95_000,
        "G40" => 125_000,
        other => {
            let mm: f64 = other.parse().ok()?;
            #[expect(clippy::cast_possible_truncation, reason = "a bulb, under 300 mm")]
            let d = (mm * 1_000.0).round() as i32;
            return (20_000..=300_000).contains(&d).then_some(d);
        }
    })
}

/// What to make, µm.
pub(crate) struct Lamp {
    pub(crate) diameter: i32,
    pub(crate) height: i32,
    pub(crate) thickness: i32,
    /// Hinge link width (from the T8b bend test).
    pub(crate) link: i32,
    pub(crate) bulb: i32,
    pub(crate) socket_hole: i32,
    pub(crate) sheet: (i32, i32),
    /// Kerf (release, inner), µm.
    pub(crate) kerf: (i32, i32),
}

/// The files, the panel count and the lines to print; `Err` for a shade
/// that can't be made.
pub(crate) struct Made {
    pub(crate) sheets: Vec<(String, Document)>,
    pub(crate) lines: Vec<String>,
}

fn grown_rect(x: i32, y: i32, w: i32, h: i32, by: i32) -> Contour {
    rect(x - by, y - by, w + 2 * by, h + 2 * by)
}

/// The hinge slots of one panel at (x, y), `w` × `h`.
fn slots(x: i32, y: i32, w: i32, h: i32, link: i32) -> Vec<Contour> {
    let pitch = link + SLOT_W;
    let field = w - 2 * END;
    let cols = field / pitch;
    let x0 = x + END + (field - cols * pitch) / 2;
    let (top, bottom) = (y + BAND, y + h - BAND);
    let period = SLOT_LEN + BRIDGE;
    let mut out = Vec::new();
    for c in 0..cols {
        let offset = if c % 2 == 0 { 0 } else { period / 2 };
        let mut s = top - offset;
        while s < bottom {
            let (a, b) = (s.max(top), (s + SLOT_LEN).min(bottom));
            if b - a >= 2_000 {
                out.push(rect(x0 + c * pitch, a, SLOT_W, b - a));
            }
            s += period;
        }
    }
    out
}

/// A ring (annulus) centred at (cx, cy): outer and inner circles.
fn ring(cx: i32, cy: i32, outer: i32, inner: i32) -> [Contour; 2] {
    [circle(cx, cy, outer), circle(cx, cy, inner)]
}

/// Makes the shade.
pub(crate) fn make(l: &Lamp) -> Result<Made, String> {
    let r_in = l.diameter / 2 - l.thickness;
    // HARD: the bulb's clearance.
    let clear = r_in - l.bulb / 2;
    if clear < CLEARANCE {
        return Err(format!(
            "the bulb ({} mm) would be only {} mm from the wood: it needs {} mm all round, so the shade must be at least {} mm across",
            mm(l.bulb),
            mm(clear),
            mm(CLEARANCE),
            mm(l.bulb + 2 * CLEARANCE + 2 * l.thickness)
        ));
    }
    if l.height < 2 * BAND + SLOT_LEN {
        return Err(format!(
            "the shade must be at least {} mm tall",
            mm(2 * BAND + SLOT_LEN)
        ));
    }
    let usable = (l.sheet.0 - 2 * MARGIN, l.sheet.1 - 2 * MARGIN);
    if l.height > usable.1 {
        return Err(format!(
            "a {} mm tall panel doesn't fit the {} mm sheet",
            mm(l.height),
            mm(l.sheet.1)
        ));
    }
    // Circumference at the ply's mid-plane.
    #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
    let circ = (core::f64::consts::PI * f64::from(l.diameter - l.thickness)).round() as i32;
    let panels = (circ + usable.0 - 1) / usable.0;
    let pw = circ / panels;
    let (kr, ki) = (l.kerf.0 / 2, l.kerf.1 / 2);
    // Panels: shelf-packed by hand (all the same size).
    let per_row = ((usable.0 + SPACING) / (pw + SPACING)).max(1);
    let per_sheet = per_row * ((usable.1 + SPACING) / (l.height + SPACING)).max(1);
    let mut sheets: Vec<(String, Document)> = Vec::new();
    let mut k = 0;
    while k < panels {
        let (mut cut, mut release) = (Vec::new(), Vec::new());
        for j in 0..per_sheet.min(panels - k) {
            let (x, y) = (
                MARGIN + (j % per_row) * (pw + SPACING),
                MARGIN + (j / per_row) * (l.height + SPACING),
            );
            cut.extend(slots(x, y, pw, l.height, l.link));
            release.push(grown_rect(x, y, pw, l.height, kr));
        }
        k += per_sheet.min(panels - k);
        sheets.push((
            format!("{:02}_lamp_panels.svg", sheets.len() + 1),
            doc(l.sheet, cut, release),
        ));
    }
    // Rings and seam strips on one sheet (or more if needed).
    let outer = 2 * r_in + 2 * kr;
    let inner = 2 * (r_in - RING) - 2 * ki;
    let hub = l.socket_hole + 2 * RING;
    if outer + 2 * MARGIN > usable.0.min(usable.1) + 2 * MARGIN {
        return Err(format!("the rings ({} mm) don't fit the sheet", mm(outer)));
    }
    // The top ring on one sheet, with the seam strips beside it; the
    // bottom ring (spider and socket hole) on the next.
    let c = (MARGIN + outer / 2, MARGIN + outer / 2);
    let [o, i] = ring(c.0, c.1, outer, inner);
    let (cut, mut release) = (vec![i], vec![o]);
    let strip_h = l.height - 2 * BAND;
    let (mut x, mut y) = (MARGIN + outer + SPACING, MARGIN);
    let mut placed = 0;
    for _ in 0..panels {
        if y + strip_h > l.sheet.1 - MARGIN {
            break;
        }
        release.push(grown_rect(x, y, 2 * END, strip_h, kr));
        placed += 1;
        x += 2 * END + SPACING;
        if x + 2 * END > l.sheet.0 - MARGIN {
            x = MARGIN + outer + SPACING;
            y += strip_h + SPACING;
            if x + 2 * END > l.sheet.0 - MARGIN {
                break;
            }
        }
    }
    let overflow = placed < panels;
    sheets.push((
        format!("{:02}_lamp_top-ring.svg", sheets.len() + 1),
        doc(l.sheet, cut, release),
    ));
    let mut cut = windows(c, r_in - RING, hub / 2, RING, ki);
    cut.push(circle(c.0, c.1, l.socket_hole - 2 * ki));
    let [o2, _] = ring(c.0, c.1, outer, inner);
    sheets.push((
        format!("{:02}_lamp_bottom-ring.svg", sheets.len() + 1),
        doc(l.sheet, cut, vec![o2]),
    ));
    let mut lines = vec![
        format!(
            "{panels} panel(s) of {} × {} mm (circumference {} mm at the ply's middle), 2 rings, {panels} seam strip(s); link {} mm.",
            mm(pw),
            mm(l.height),
            mm(circ),
            mm(l.link)
        ),
        format!(
            "Bulb: {} mm across, {} mm from the wood all round (at least {} mm).",
            mm(l.bulb),
            mm(clear),
            mm(CLEARANCE)
        ),
        "1. Bend each panel slowly round a former near the shade's size; a link that cracked in your T8b bend test at this radius needs a wider link (--link).".to_owned(),
        "2. Glue the panels to the two rings (outer edges inside the panels' solid bands), joining their ends over the seam strips behind each joint; tape round while the glue sets.".to_owned(),
        format!(
            "3. The bottom ring's centre hole ({} mm) takes an E26 lamp holder's shade ring (measure yours first). LED bulbs only, at most 10 W; don't leave it on unattended the first times; a lamp for sale needs certified electrical parts (a UL-listed cord set and socket).",
            mm(l.socket_hole)
        ),
    ];
    if overflow {
        lines.push("note: not every seam strip fits the rings' sheet: cut the rest from an offcut, 14 mm wide.".to_owned());
    }
    if r_in < 75_000 {
        lines.push(format!(
            "note: a {} mm radius is a tight bend for 3 mm ply: check it against your T8b bend test",
            mm(r_in)
        ));
    }
    Ok(Made { sheets, lines })
}

/// The bottom ring's three windows between the spokes: each the annulus
/// between the hub and the ring's inside, less a spoke's width at each
/// side, as a polygon.
fn windows(c: (i32, i32), r_out: i32, r_hub: i32, spoke: i32, ki: i32) -> Vec<Contour> {
    let mut out = Vec::new();
    let steps = 24;
    for k in 0..3 {
        let base = f64::from(k) * 2.0 * core::f64::consts::PI / 3.0 - core::f64::consts::FRAC_PI_2;
        // Angular half-width the spoke takes at radius r.
        let half = |r: i32| f64::from(spoke / 2 + ki) / f64::from(r.max(1));
        let (a_out0, a_out1) = (
            base + half(r_out),
            base + 2.0 * core::f64::consts::PI / 3.0 - half(r_out),
        );
        let (a_in0, a_in1) = (
            base + half(r_hub),
            base + 2.0 * core::f64::consts::PI / 3.0 - half(r_hub),
        );
        let mut pts = Vec::new();
        let p = |r: i32, a: f64| {
            let (x, y) = polar(r, a);
            Point::new(c.0 + x, c.1 + y)
        };
        for j in 0..=steps {
            let a = a_out0 + (a_out1 - a_out0) * f64::from(j) / f64::from(steps);
            pts.push(p(r_out - ki, a));
        }
        for j in (0..=steps).rev() {
            let a = a_in0 + (a_in1 - a_in0) * f64::from(j) / f64::from(steps);
            pts.push(p(r_hub + ki, a));
        }
        out.push(Contour {
            start: pts[0],
            segs: pts[1..]
                .iter()
                .chain(std::iter::once(&pts[0]))
                .map(|&to| Seg::Line { to })
                .collect(),
            closed: true,
        });
    }
    out
}

fn polar(r: i32, a: f64) -> (i32, i32) {
    #[expect(clippy::cast_possible_truncation, reason = "within the ring")]
    let p = (
        (f64::from(r) * libm::cos(a)).round() as i32,
        (f64::from(r) * libm::sin(a)).round() as i32,
    );
    p
}

fn doc(size: (i32, i32), cut: Vec<Contour>, release: Vec<Contour>) -> Document {
    Document {
        width_um: size.0,
        height_um: size.1,
        paths: [(Op::Cut, cut), (Op::Release, release)]
            .into_iter()
            .filter(|(_, c)| !c.is_empty())
            .map(|(op, contours)| PathItem { op, contours })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    fn lamp() -> Lamp {
        Lamp {
            diameter: 200_000,
            height: 180_000,
            thickness: 3_000,
            link: 1_500,
            bulb: 60_000,
            socket_hole: 30_000,
            sheet: (304_800, 304_800),
            kerf: (170, 170),
        }
    }

    #[test]
    fn panels_wrap_the_circumference_and_every_sheet_lints() {
        let m = make(&lamp()).unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "01_lamp_panels.svg",
                "02_lamp_panels.svg",
                "03_lamp_panels.svg",
                "04_lamp_top-ring.svg",
                "05_lamp_bottom-ring.svg"
            ]
        );
        for (_, d) in &m.sheets {
            assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        }
        // 3 panels round a 197 mm mid-plane: π · 197 ≈ 618.9 mm.
        assert!(
            m.lines[0].starts_with("3 panel(s) of 206.298 × 180 mm"),
            "{}",
            m.lines[0]
        );
        // The panel's outline is its width plus a kerf.
        let w = |d: &Document| {
            let c = &d
                .paths
                .iter()
                .find(|p| p.op == Op::Release)
                .unwrap()
                .contours[0];
            let xs: Vec<i32> = c.vertices().map(|v| v.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        assert_eq!(w(&m.sheets[0].1), 206_298 + 170);
    }

    #[test]
    fn a_shade_too_close_to_its_bulb_is_refused() {
        let e = make(&Lamp {
            diameter: 150_000,
            bulb: 125_000,
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("at least 211 mm across"), "{e}");
        assert_eq!(bulb("A19"), Some(60_000));
        assert_eq!(bulb("72"), Some(72_000));
        assert_eq!(bulb("Z9"), None);
        // A 140 mm shade with a small bulb: allowed, with the tight-bend note.
        let small = make(&Lamp {
            diameter: 140_000,
            bulb: 30_000,
            ..lamp()
        })
        .unwrap();
        assert!(small.lines.iter().any(|l| l.contains("tight bend")));
    }
}
