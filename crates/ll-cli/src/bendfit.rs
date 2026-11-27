//! M0 T8b bend test and T8c inlay fit ladder (temporary geometry; `ll-gen`
//! replaces it in M2f). Measuring steps: docs/M0_TASKS.md.

use ll_core::geom::Contour;
use ll_export::shapes::{former, mm, rect, rounded_rect, transpose};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};

/// Kerf-bend link widths tested, µm.
pub(crate) const LINK_WIDTHS: [i32; 3] = [1_000, 1_500, 2_000];
/// Former radii, µm.
pub(crate) const FORMER_RADII: [i32; 6] = [25_000, 35_000, 50_000, 75_000, 100_000, 150_000];
/// Inlay ladder: per-side gap c, µm (−0.10 … +0.15 in 0.025 steps).
pub(crate) fn ladder() -> Vec<i32> {
    (0..11).map(|i| -100 + i * 25).collect()
}

const PANEL_W: i32 = 50_000;
const PANEL_H: i32 = 60_000;
const HINGE_W: i32 = 30_000;
const SLOT_W: i32 = 400;
const SLOT_LEN: i32 = 12_000;
const BRIDGE: i32 = 3_000;

/// Vertical kerf-bend slots for a `w × h` panel at (x, y): staggered columns
/// across a 30 mm hinge zone, 12 mm slots with 3 mm bridges, kept 1.5 mm inside.
fn hinge_slots(x: i32, y: i32, w: i32, h: i32, link: i32) -> Vec<Contour> {
    let pitch = link + SLOT_W;
    let cols = HINGE_W / pitch;
    let x0 = x + (w - cols * pitch) / 2;
    let (top, bottom) = (y + 1_500, y + h - 1_500);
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

fn dots(x: i32, y: i32, n: i32) -> Vec<Contour> {
    (0..n).map(|i| rect(x + i * 1_100, y, 700, 700)).collect()
}

/// The bend test: six panels (link 1.0 / 1.5 / 2.0 mm; top row slots vertical,
/// bottom row horizontal) and six radius formers. 175 × 212 mm.
pub(crate) fn bend_test() -> Document {
    let (mut engrave, mut cut, mut release) = (Vec::new(), Vec::new(), Vec::new());
    for (i, &link) in LINK_WIDTHS.iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        let x = mm(5) + i * mm(56);
        // Top row: vertical slots (bends around a vertical axis).
        let y = mm(6);
        cut.extend(hinge_slots(x, y, PANEL_W, PANEL_H, link));
        release.push(rect(x, y, PANEL_W, PANEL_H));
        engrave.extend(dots(x + 2_000, y + 2_000, i + 1));
        // Bottom row: the same pattern turned 90° (slots horizontal): lay it out
        // on a 60 × 50 panel, then swap x and y to get the 50 × 60 panel.
        let (bx, by) = (x, mm(72));
        for c in &hinge_slots(0, 0, PANEL_H, PANEL_W, link) {
            cut.push(shift(&transpose(c, 0, 0), bx, by));
        }
        release.push(rect(bx, by, PANEL_W, PANEL_H));
        engrave.extend(dots(bx + 2_000, by + 2_000, i + 1));
    }
    // Formers on an 8 mm strip. Row 1: R25 and R35 as semicircles. Row 2: R50–R150
    // as 40 mm-wide caps (they span the 30 mm hinge zone).
    let positions = [
        (mm(35), mm(178), 0),
        (mm(120), mm(178), 0),
        (mm(25), mm(200), mm(40)),
        (mm(68), mm(200), mm(40)),
        (mm(111), mm(200), mm(40)),
        (mm(154), mm(200), mm(40)),
    ];
    for (k, (&r, &(cx, cy, chord))) in FORMER_RADII.iter().zip(positions.iter()).enumerate() {
        let chord = if chord == 0 { 2 * r } else { chord };
        release.push(former(cx, cy, r, chord, mm(8)));
        engrave.extend(dots(
            cx - 3_000,
            cy + 3_000,
            i32::try_from(k).unwrap_or(0) + 1,
        ));
    }
    Document {
        width_um: mm(175),
        height_um: mm(212),
        paths: vec![
            PathItem {
                op: Op::Engrave,
                contours: engrave,
            },
            PathItem {
                op: Op::Cut,
                contours: cut,
            },
            PathItem {
                op: Op::Release,
                contours: release,
            },
        ],
    }
}

fn shift(c: &Contour, dx: i32, dy: i32) -> Contour {
    use ll_core::geom::{Point, Seg};
    let m = |p: Point| Point::new(p.x + dx, p.y + dy);
    Contour {
        start: m(c.start),
        segs: c
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Line { to } => Seg::Line { to: m(to) },
                Seg::Arc {
                    to,
                    radius,
                    large,
                    clockwise,
                } => Seg::Arc {
                    to: m(to),
                    radius,
                    large,
                    clockwise,
                },
            })
            .collect(),
        closed: c.closed,
    }
}

const INLAY: i32 = 12_000; // nominal insert: 12 × 12 mm
const INLAY_R: i32 = 1_500; // corner radius (≥ kerf_top/2 + c and ≥ 0.3 mm)
const PITCH: i32 = 16_000;

/// The pocket board: 11 gap steps × 2 rows of pockets, 190 × 50 mm.
///
/// Offsets per side (PLAN §5.0), with k this wood's kerf and c the per-side gap:
/// pocket drawn at `−k/2 + c/2`, insert at `+k/2 − c/2`. Cutting removes k/2 per
/// side, so the pocket ends at +c/2 and the insert at −c/2: a gap of exactly c.
pub(crate) fn inlay_pockets(kerf_um: i32) -> Document {
    inlay(kerf_um, true)
}

/// The inserts: the same steps, each drawn at +k/2 − c/2 per side. Cut on
/// the **inner** pass count (no release extra pass), then flip face down.
pub(crate) fn inlay_inserts(kerf_um: i32) -> Document {
    inlay(kerf_um, false)
}

fn inlay(kerf_um: i32, pockets: bool) -> Document {
    let (mut engrave, mut cut, mut release) = (Vec::new(), Vec::new(), Vec::new());
    let half = kerf_um / 2;
    for (i, &c) in ladder().iter().enumerate() {
        let col = i32::try_from(i).unwrap_or(0);
        // Per-side offset d (see `inlay_pockets`).
        let d = if pockets { -half + c / 2 } else { half - c / 2 };
        let size = INLAY + 2 * d;
        let r = (INLAY_R + d).max(300);
        for row in 0..2 {
            let x = mm(5) + col * PITCH + (PITCH - size) / 2;
            let y = mm(10) + row * mm(18) + (INLAY - size) / 2;
            cut.push(rounded_rect(x, y, size, size, r));
        }
        // Column marks (1 … 11 as bars of five plus dots): above each pocket column
        // on the board, and engraved on each insert itself so it stays identifiable.
        let n = col + 1;
        let (fives, ones) = (n / 5, n % 5);
        let mut marks = |bx: i32, by: i32| {
            for f in 0..fives {
                engrave.push(rect(bx + f * 2_400, by, 2_000, 700));
            }
            for o in 0..ones {
                engrave.push(rect(bx + fives * 2_400 + o * 1_100, by, 700, 700));
            }
        };
        let col_x = mm(5) + col * PITCH;
        if pockets {
            marks(col_x + 2_000, mm(5));
        } else {
            for row in 0..2 {
                marks(col_x + 3_000, mm(10) + row * mm(18) + 3_000);
            }
        }
    }
    if pockets {
        release.push(rect(mm(1), mm(1), mm(188), mm(48)));
    }
    let mut paths = vec![
        PathItem {
            op: Op::Engrave,
            contours: engrave,
        },
        PathItem {
            op: Op::Cut,
            contours: cut,
        },
    ];
    if !release.is_empty() {
        paths.push(PathItem {
            op: Op::Release,
            contours: release,
        });
    }
    Document {
        width_um: mm(190),
        height_um: mm(50),
        paths,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn all_files_pass_the_linter() {
        for (name, doc) in [
            ("bend", bend_test()),
            ("pockets", inlay_pockets(150)),
            ("inserts", inlay_inserts(180)),
        ] {
            let svg = write(&doc);
            assert!(lint(&svg).is_empty(), "{name}: {:?}", lint(&svg));
        }
    }

    #[test]
    fn ladder_steps() {
        let l = ladder();
        assert_eq!(l.len(), 11);
        assert_eq!((l[0], l[10]), (-100, 150));
    }

    #[test]
    fn insert_and_pocket_sizes_follow_the_formula() {
        // k = 0.18: at c = 0 the insert is drawn 12.18 and the pocket 11.82 mm wide.
        let width = |d: &Document, idx: usize| {
            let c = &d.paths[1].contours[idx];
            let xs: Vec<i32> = c.vertices().map(|p| p.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        let col_c0 = 4 * 2; // ladder index 4 is c = 0; two pockets per column
        assert_eq!(width(&inlay_inserts(180), col_c0), 12_180);
        assert_eq!(width(&inlay_pockets(180), col_c0), 11_820);
        // A larger gap makes inserts smaller and pockets larger.
        assert!(width(&inlay_inserts(180), 10 * 2) < width(&inlay_inserts(180), col_c0));
        assert!(width(&inlay_pockets(180), 10 * 2) > width(&inlay_pockets(180), col_c0));
    }

    #[test]
    fn horizontal_slots_stay_inside_their_panels() {
        let doc = bend_test();
        let panels: Vec<_> = doc.paths[2].contours.iter().take(6).collect();
        for s in &doc.paths[1].contours {
            let inside = panels.iter().any(|p| {
                let (px, py): (Vec<i32>, Vec<i32>) = p.vertices().map(|q| (q.x, q.y)).unzip();
                s.vertices().all(|v| {
                    v.x > *px.iter().min().unwrap()
                        && v.x < *px.iter().max().unwrap()
                        && v.y > *py.iter().min().unwrap()
                        && v.y < *py.iter().max().unwrap()
                })
            });
            assert!(inside, "slot outside every panel: {:?}", s.start);
        }
    }

    #[test]
    fn hinge_slots_stay_inside_the_panel() {
        for link in LINK_WIDTHS {
            for s in hinge_slots(0, 0, PANEL_W, PANEL_H, link) {
                for p in s.vertices() {
                    assert!(p.x > 0 && p.x < PANEL_W && p.y >= 1_500 && p.y <= PANEL_H - 1_500);
                }
            }
        }
    }
}
