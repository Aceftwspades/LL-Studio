//! `ll-cli tiles --puzzle` (PLAN §5.0's tile sets, puzzle variant, M3a):
//! the same tiling (Penrose tiles or hats) as separate tiles to lay by
//! hand, with spares, nested as their own lattices; an optional tray; a
//! solution card; the "not a toy" label.
//!
//! - **The solution:** the whole tiles inside the frame's border (as the
//!   wall-art panel's whole fill). Every tile is cut on its own outline,
//!   grown by half a kerf, so it comes out at true size and any tile of a
//!   kind fits any place of that kind.
//! - **Spares:** `spares` more of each kind, for the ones that chip.
//! - **Nesting, by exact no-fit polygons:** every Penrose tile is a
//!   quadrilateral, and any quadrilateral tiles the plane with its
//!   half-turns about its edges' midpoints: a tile and its half-turn about
//!   the first edge's midpoint repeat on the lattice of its diagonals,
//!   v₂ − v₀ and v₃ − v₁ (two half-turns about points p, q make the
//!   translation 2(q − p)). That tiling is the copies' no-fit arrangement,
//!   with no waste at all. The lattice is laid out for the tile grown by
//!   half the gap (each edge moved out, the angles kept), so placed at true
//!   size the copies keep the gap between them.
//! - **Hats** don't tile alone (only with their mirror images), so each
//!   kind nests on the densest double lattice
//!   [`ll_gen::nest::double_lattice`] finds for its cut outline, the
//!   outlines the gap less a kerf apart. Hats and their half-turns nest
//!   at 8/9 of the sheet touching, and about 4/5 at a 2 mm gap.
//!   The mirrored hats are cut as mirror images, so every tile lies with
//!   its face up.
//! - **Face up:** the tiling's y runs up and the sheet's down, so each
//!   kind's tile is flipped onto the sheet, as the tray's opening and the
//!   card are: every tile is cut as they show it, face up.
//! - Each kind's lattice fills the sheet row by row from the top, the next
//!   kind's starting below it; what doesn't fit starts another sheet.
//! - **Tray:** a ring the frame's size whose inner edge is the solution's
//!   outline grown by the fit clearance (so the tiles drop in), glued on a
//!   base board with that outline scored; "NOT A TOY · 14+" engraved on
//!   both (PLAN §15: tile sets carry the label).
//! - **Solution card:** the solution drawn to fit a Letter or A4 page, at
//!   the scale it states, the two kinds shaded apart, with the counts and
//!   the label: every tile's place.
//!
//! Lengths are µm; the cut files' y points down.

use crate::tiles::{BORDER_MIN, EDGE_MIN, Frame};
use ll_core::geom::{Contour, Point, Seg};
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_export::shapes::{circle, rect};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::tiles::{Tile, TileKind, Tiling, cover};

/// Sheet margin, µm.
const MARGIN: i32 = 5_000;
/// The label.
pub const LABEL: &str = "NOT A TOY · 14+";

/// What to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Puzzle {
    /// Kites and darts, rhombs, or hats.
    pub tiling: Tiling,
    /// The outline.
    pub frame: Frame,
    /// The solution's frame across (the disc's diameter, the square's
    /// side).
    pub size: i32,
    /// The tiles' long edge: about, for Penrose tiles (the tiling steps by
    /// φ); exactly, for hats.
    pub edge: i32,
    /// The tray's border: the solution keeps this far inside the frame.
    pub border: i32,
    /// Extra tiles of each kind.
    pub spares: u32,
    /// The gap between nested tiles, µm.
    pub gap: i32,
    /// The tray's fit clearance round the solution, µm.
    pub clearance: i32,
    /// Make the tray (ring and base).
    pub tray: bool,
    /// Score the matching arcs (Penrose tiles only).
    pub arcs: bool,
    /// The sheet.
    pub sheet: (i32, i32),
    /// The kerf (every outline is grown, or the tray's inner edge shrunk,
    /// by half of it).
    pub kerf: i32,
}

/// The cut files, the solution card and the lines to print.
pub struct Made {
    /// (file name, document).
    pub sheets: Vec<(String, Document)>,
    /// The solution card, an SVG page (mm).
    pub card: String,
    /// (kind, in the solution, cut with spares).
    pub counts: Vec<(TileKind, usize, usize)>,
    /// The summary and the steps.
    pub lines: Vec<String>,
}

type P = [f64; 2];

/// `n` tiles of a kind: "1 mirrored hat", "20 hats".
fn count_of(k: TileKind, n: usize) -> String {
    let name = plural(k);
    if n == 1 {
        format!("1 {}", &name[..name.len() - 1])
    } else {
        format!("{n} {name}")
    }
}

/// A kind's name, plural.
fn plural(k: TileKind) -> &'static str {
    match k {
        TileKind::Kite => "kites",
        TileKind::Dart => "darts",
        TileKind::Thick => "thick rhombs",
        TileKind::Thin => "thin rhombs",
        TileKind::Hat => "hats",
        TileKind::HatMirror => "mirrored hats",
    }
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn rot(p: P, t: f64) -> P {
    let (c, s) = (libm::cos(t), libm::sin(t));
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// The polygon `q` with each edge moved out by `d` (its angles kept: the
/// mitred offset; a straight corner stays on its line). `q` runs
/// anticlockwise.
fn grown(q: &[P], d: f64) -> Vec<P> {
    let n = q.len();
    // Each edge's line, moved out along its outward normal.
    let line = |i: usize| -> (P, P) {
        let (a, b) = (q[i], q[(i + 1) % n]);
        let e = sub(b, a);
        let l = libm::hypot(e[0], e[1]).max(1e-9);
        let n = [e[1] / l, -e[0] / l]; // outward for anticlockwise
        (add(a, [n[0] * d, n[1] * d]), e)
    };
    let meet = |(p, u): (P, P), (r, v): (P, P)| -> P {
        let den = u[0] * v[1] - u[1] * v[0];
        if den.abs() < 1e-12 {
            return r;
        }
        let w = sub(r, p);
        let t = (w[0] * v[1] - w[1] * v[0]) / den;
        add(p, [u[0] * t, u[1] * t])
    };
    (0..n)
        // Corner i is where edge i−1 meets edge i.
        .map(|i| meet(line((i + n - 1) % n), line(i)))
        .collect()
}

fn area2(q: &[P]) -> f64 {
    (0..q.len())
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % q.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// One placed tile: its kind and corners on the sheet (y down), and the
/// sheet it's on.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The sheet's index.
    pub sheet: usize,
    /// What it is.
    pub kind: TileKind,
    /// Its corners, µm on the sheet.
    pub corners: Vec<P>,
    /// Its matching arcs, µm on the sheet.
    pub arcs: Vec<Vec<P>>,
}

/// A tile, its arcs and its half-turn, with the steps they repeat by, rows
/// level (see the module notes).
struct Cell {
    copies: [(Vec<P>, Vec<Vec<P>>); 2],
    t1: P,
    t2: P,
}

/// `proto`'s lattice cell (with its arcs): the quadrilaterals' tiling of
/// half-turns grown by half the gap; any other shape's double lattice, its
/// cut outlines (grown by half the kerf) the gap less a kerf apart.
fn cell(proto: &Tile, arcs: &[Vec<P>], gap: f64, kerf: f64) -> Result<Cell, String> {
    let mut q = proto.corners.clone();
    if area2(&q) < 0.0 {
        q.reverse();
    }
    // The half-turn p ↦ m − p, and the steps.
    let (m, t1, t2) = if q.len() == 4 {
        // About the grown tile's first edge's midpoint; rows along its
        // first diagonal.
        let g = grown(&q, gap / 2.0);
        (add(g[0], g[1]), sub(g[2], g[0]), sub(g[3], g[1]))
    } else {
        let l = ll_gen::nest::double_lattice(&grown(&q, kerf / 2.0), gap - kerf)
            .map_err(|e| e.to_string())?;
        (l.m, l.t1, l.t2)
    };
    // Rows level: turned so t₁ runs along x, from the first corner.
    let turn = -libm::atan2(t1[1], t1[0]);
    let origin = q[0];
    let place = |p: P| rot(sub(p, origin), turn);
    let q: Vec<P> = q.iter().map(|&p| place(p)).collect();
    let arcs: Vec<Vec<P>> = arcs
        .iter()
        .map(|a| a.iter().map(|&p| place(p)).collect())
        .collect();
    // There, the half-turn is p ↦ R(m − 2o) − p.
    let m = rot([m[0] - 2.0 * origin[0], m[1] - 2.0 * origin[1]], turn);
    let half = |p: P| sub(m, p);
    let turned = (
        q.iter().map(|&p| half(p)).collect(),
        arcs.iter()
            .map(|a| a.iter().map(|&p| half(p)).collect())
            .collect(),
    );
    Ok(Cell {
        copies: [(q, arcs), turned],
        t1: rot(t1, turn),
        t2: rot(t2, turn),
    })
}

/// `count` copies of `cell`'s tile nested on its lattice in the region
/// `x0..x1` × `y0..y1`; as many as fit, top rows first.
fn lattice(
    cell: &Cell,
    count: usize,
    (x0, y0, x1, y1): (f64, f64, f64, f64),
) -> Vec<(Vec<P>, Vec<Vec<P>>)> {
    let (t1, t2) = (cell.t1, cell.t2);
    let bounds = |c: &[P]| {
        c.iter()
            .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| {
                (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]))
            })
    };
    // Every lattice tile over a generous area, then shifted so the topmost
    // row's leftmost tile touches the region's corner.
    let span = (x1 - x0).max(y1 - y0);
    let reach = |t: P| libm::hypot(t[0], t[1]).max(1.0);
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
    let n1 = (span / reach(t1)) as i32 + 3;
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred cells")]
    let n2 = (span / reach(t2).min(libm::fabs(t2[1]).max(1.0))) as i32 + 3;
    let mut all: Vec<(Vec<P>, Vec<Vec<P>>)> = Vec::new();
    for j in -n2..=n2 {
        for i in -n1..=n1 {
            let at = add(
                [f64::from(i) * t1[0], f64::from(i) * t1[1]],
                [f64::from(j) * t2[0], f64::from(j) * t2[1]],
            );
            for (c, a) in &cell.copies {
                all.push((
                    c.iter().map(|&p| add(p, at)).collect(),
                    a.iter()
                        .map(|arc| arc.iter().map(|&p| add(p, at)).collect())
                        .collect(),
                ));
            }
        }
    }
    let Some(top) = all
        .iter()
        .map(|(c, _)| bounds(c))
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
    else {
        return Vec::new();
    };
    // Try each of the lattice's own offsets along a row for the best fit:
    // shift so the top row starts at the corner, then keep what's inside.
    let mut best: Vec<(Vec<P>, Vec<Vec<P>>)> = Vec::new();
    for k in 0..8 {
        let dx = x0 - top.0 + f64::from(k) * reach(t1) / 8.0;
        let dy = y0 - top.1;
        let mut kept: Vec<(Vec<P>, Vec<Vec<P>>)> = all
            .iter()
            .filter_map(|(c, a)| {
                let c: Vec<P> = c.iter().map(|p| [p[0] + dx, p[1] + dy]).collect();
                let b = bounds(&c);
                (b.0 >= x0 && b.1 >= y0 && b.2 <= x1 && b.3 <= y1).then(|| {
                    (
                        c,
                        a.iter()
                            .map(|arc| arc.iter().map(|&p| [p[0] + dx, p[1] + dy]).collect())
                            .collect(),
                    )
                })
            })
            .collect();
        kept.sort_by(|a, b| {
            let (ba, bb) = (bounds(&a.0), bounds(&b.0));
            ba.1.total_cmp(&bb.1).then(ba.0.total_cmp(&bb.0))
        });
        kept.truncate(count);
        let low = |v: &[(Vec<P>, Vec<Vec<P>>)]| {
            v.iter().map(|(c, _)| bounds(c).3).fold(f64::MIN, f64::max)
        };
        if kept.len() > best.len() || (kept.len() == best.len() && low(&kept) < low(&best)) {
            best = kept;
        }
    }
    best
}

fn polygon(c: &[P], grow: f64) -> Contour {
    let mut q: Vec<P> = c.to_vec();
    // On the sheet (y down) a tile runs clockwise; grown outward either way.
    let flip = area2(&q) < 0.0;
    if flip {
        q.reverse();
    }
    let g = grown(&q, grow);
    #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
    let pt = |p: P| Point::new(libm::round(p[0]) as i32, libm::round(p[1]) as i32);
    let pts: Vec<Point> = g.iter().map(|&p| pt(p)).collect();
    Contour {
        start: pts[0],
        segs: pts[1..]
            .iter()
            .chain(std::iter::once(&pts[0]))
            .map(|&to| Seg::Line { to })
            .collect(),
        closed: true,
    }
}

fn polyline(pts: &[P]) -> Option<Contour> {
    #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
    let pt = |p: &P| Point::new(libm::round(p[0]) as i32, libm::round(p[1]) as i32);
    let mut v: Vec<Point> = pts.iter().map(pt).collect();
    v.dedup();
    (v.len() >= 2).then(|| Contour {
        start: v[0],
        segs: v[1..].iter().map(|&to| Seg::Line { to }).collect(),
        closed: false,
    })
}

fn inside(t: &Tile, frame: Frame, half: f64, inset: f64) -> bool {
    t.corners.iter().all(|c| match frame {
        Frame::Circle => libm::hypot(c[0], c[1]) <= half - inset,
        Frame::Square => c[0].abs() <= half - inset && c[1].abs() <= half - inset,
    })
}

/// The label as engraving, centred along the bottom of a band of width
/// `band` inside a frame of half-size `half`, centred at `c`.
fn label(frame: Frame, half: i32, band: i32, c: (i32, i32)) -> Result<Vec<Contour>, String> {
    let cap = (band * 45 / 100).clamp(2_000, 5_000);
    let l = ll_gen::text::line(LABEL, cap)?;
    let shapes: Vec<Shape> = match frame {
        Frame::Circle => {
            let baseline = half - (band - cap) / 2;
            ll_gen::text::on_arc(&l, baseline)
        }
        Frame::Square => {
            // Upright, centred on the bottom border's middle (y down).
            let (dx, dy) = (-l.width / 2, half - (band - cap) / 2);
            l.shapes
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|r| r.iter().map(|p| Point::new(p.x + dx, p.y + dy)).collect())
                        .collect()
                })
                .collect()
        }
    };
    Ok(shapes
        .iter()
        .flatten()
        .filter_map(|r| {
            let pts: Vec<Point> = r.iter().map(|q| Point::new(q.x + c.0, q.y + c.1)).collect();
            ll_core::finalize::refit(&pts, true, 10)
        })
        .collect())
}

/// The card: the solution at actual size on the smallest page of A4,
/// Letter, A3 and Tabloid that holds it (scaled down only past Tabloid),
/// the kinds shaded apart: (the SVG, its page's name, the scale).
fn card(
    p: &Puzzle,
    tiles: &[Tile],
    counts: &[(TileKind, usize, usize)],
) -> (String, &'static str, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for c in tiles.iter().flat_map(|t| t.corners.iter().copied()) {
        (x0, y0, x1, y1) = (x0.min(c[0]), y0.min(c[1]), x1.max(c[0]), y1.max(c[1]));
    }
    // mm, with 10 mm sides and 25 mm over (the title) and 15 under.
    let (bw, bh) = ((x1 - x0) / 1_000.0, (y1 - y0) / 1_000.0);
    let pages = [
        ("A4", 210.0, 297.0),
        ("Letter", 215.9, 279.4),
        ("A3", 297.0, 420.0),
        ("Tabloid", 279.4, 431.8),
    ];
    let fits = |w: f64, h: f64| bw + 20.0 <= w && bh + 40.0 <= h;
    let (page, w, h, scale) = pages
        .iter()
        .find(|(_, w, h)| fits(*w, *h))
        .map(|&(n, w, h)| (n, w, h, 1.0))
        .unwrap_or_else(|| {
            let (n, w, h) = pages[3];
            (n, w, h, ((w - 20.0) / bw).min((h - 40.0) / bh))
        });
    let (cx, cy) = (w / 2.0, 25.0 + bh * scale / 2.0);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\">\n"
    );
    s.push_str(&format!(
        "<text x=\"{cx}\" y=\"12\" font-size=\"6\" text-anchor=\"middle\">{} puzzle: the solution</text>\n",
        match p.tiling {
            Tiling::KitesDarts => "Penrose kites and darts",
            Tiling::Rhombs => "Penrose rhombs",
            Tiling::Hats => "Hat (aperiodic monotile)",
        }
    ));
    let parts: Vec<String> = counts
        .iter()
        .map(|(k, n, cut)| format!("{} ({cut} cut, {} spare)", count_of(*k, *n), cut - n))
        .collect();
    let size_note = if scale >= 1.0 {
        format!("actual size on {page}: lay each tile on its place")
    } else {
        format!("drawn at {:.0}% to fit {page}", scale * 100.0)
    };
    s.push_str(&format!(
        "<text x=\"{cx}\" y=\"19\" font-size=\"3.5\" text-anchor=\"middle\">{}; {size_note}</text>\n",
        parts.join(", ")
    ));
    for t in tiles {
        let fill = match t.kind {
            TileKind::Kite | TileKind::Thick | TileKind::Hat => "#f3e2c4",
            TileKind::Dart | TileKind::Thin | TileKind::HatMirror => "#b98a52",
        };
        let pts: Vec<String> = t
            .corners
            .iter()
            .map(|c| {
                format!(
                    "{:.3},{:.3}",
                    cx + (c[0] - mx) * scale / 1_000.0,
                    cy - (c[1] - my) * scale / 1_000.0
                )
            })
            .collect();
        s.push_str(&format!(
            "<polygon points=\"{}\" fill=\"{fill}\" stroke=\"#000\" stroke-width=\"0.25\"/>\n",
            pts.join(" ")
        ));
    }
    s.push_str(&format!(
        "<text x=\"{cx}\" y=\"{:.1}\" font-size=\"4\" text-anchor=\"middle\" font-weight=\"bold\">Not a toy: small parts. For ages 14 and up.</text>\n",
        h - 8.0
    ));
    s.push_str("</svg>\n");
    (s, page, scale)
}

/// The puzzle (see the module notes).
///
/// # Errors
/// Tiles too small, a border too thin, a frame bigger than the sheet, or no
/// whole tile inside the border.
pub fn puzzle(p: &Puzzle) -> Result<Made, String> {
    if p.edge < EDGE_MIN {
        return Err(format!(
            "tiles under {} mm along their long edge are too fiddly to place",
            mm(EDGE_MIN)
        ));
    }
    if p.border < BORDER_MIN {
        return Err(format!(
            "the tray's border must be at least {} mm wide",
            mm(BORDER_MIN)
        ));
    }
    if p.tray && p.size + 2 * MARGIN > p.sheet.0.min(p.sheet.1) {
        return Err(format!(
            "a {} mm tray doesn't fit the sheet ({} × {} mm, {} mm margins)",
            mm(p.size),
            mm(p.sheet.0),
            mm(p.sheet.1),
            mm(MARGIN)
        ));
    }
    let half = f64::from(p.size) / 2.0;
    let reach = match p.frame {
        Frame::Circle => half,
        Frame::Square => half * core::f64::consts::SQRT_2,
    };
    let (all, long) = cover(p.tiling, reach, f64::from(p.edge));
    let solution: Vec<Tile> = all
        .into_iter()
        .filter(|t| inside(t, p.frame, half, f64::from(p.border)))
        .collect();
    if solution.is_empty() {
        return Err(
            "no whole tile fits inside the border: make the frame bigger or the tiles smaller"
                .to_owned(),
        );
    }
    let kinds: Vec<TileKind> = match p.tiling {
        Tiling::KitesDarts => vec![TileKind::Kite, TileKind::Dart],
        Tiling::Rhombs => vec![TileKind::Thick, TileKind::Thin],
        Tiling::Hats => vec![TileKind::Hat, TileKind::HatMirror],
    };
    // Nest each kind's copies on its lattice, the sheets filled in turn,
    // inside the margins less how far half a kerf grows the sharpest tip
    // (mitred: a 36° tip 1/sin 18° ≈ 3.24 times as far, a hat's 90° √2).
    let sharpest = solution.iter().flat_map(Tile::angles).fold(180.0, f64::min);
    let tip = f64::from(p.kerf) / 2.0 / libm::sin((sharpest / 2.0).to_radians());
    let region = |y0: f64| {
        (
            f64::from(MARGIN) + tip,
            y0.max(f64::from(MARGIN) + tip),
            f64::from(p.sheet.0 - MARGIN) - tip,
            f64::from(p.sheet.1 - MARGIN) - tip,
        )
    };
    let mut placed: Vec<Placed> = Vec::new();
    let mut counts = Vec::new();
    let (mut sheet, mut y) = (0usize, f64::from(MARGIN));
    for &kind in &kinds {
        let Some(proto) = solution.iter().find(|t| t.kind == kind) else {
            counts.push((kind, 0, 0));
            continue;
        };
        let n = solution.iter().filter(|t| t.kind == kind).count();
        let want = n + usize::try_from(p.spares).unwrap_or(0);
        let arcs = if p.arcs { proto.arcs(long) } else { Vec::new() };
        // The tiling's y runs up and the sheet's down: flipped onto the
        // sheet as the tray and the card are, so each tile is cut face up
        // as they show it (unflipped, it'd be its own mirror image).
        let flip = |q: &P| [q[0], -q[1]];
        let proto = Tile {
            kind,
            corners: proto.corners.iter().map(flip).collect(),
        };
        let arcs: Vec<Vec<P>> = arcs.iter().map(|a| a.iter().map(flip).collect()).collect();
        let cell = cell(&proto, &arcs, f64::from(p.gap), f64::from(p.kerf))?;
        let mut left = want;
        let mut fresh = 0;
        while left > 0 {
            let got = lattice(&cell, left, region(y));
            if got.is_empty() {
                // Nothing fits below what's there: a new sheet (and if even
                // a fresh sheet holds none, the tile's too big for it).
                if y <= f64::from(MARGIN) || fresh > 1 {
                    return Err(format!(
                        "the {} don't fit the sheet ({} × {} mm)",
                        plural(kind),
                        mm(p.sheet.0),
                        mm(p.sheet.1)
                    ));
                }
                sheet += 1;
                y = f64::from(MARGIN);
                fresh += 1;
                continue;
            }
            fresh = 0;
            left -= got.len();
            let low = got
                .iter()
                .flat_map(|(c, _)| c.iter().map(|q| q[1]))
                .fold(f64::MIN, f64::max);
            for (corners, arcs) in got {
                placed.push(Placed {
                    sheet,
                    kind,
                    corners,
                    arcs,
                });
            }
            y = low + f64::from(p.gap);
            if left > 0 {
                sheet += 1;
                y = f64::from(MARGIN);
            }
        }
        counts.push((kind, n, want));
    }
    // The tile sheets: each tile's outline grown by half a kerf, released;
    // its arcs scored first.
    let n_tile_sheets = placed.iter().map(|t| t.sheet + 1).max().unwrap_or(0);
    let mut sheets = Vec::new();
    for s in 0..n_tile_sheets {
        let here: Vec<&Placed> = placed.iter().filter(|t| t.sheet == s).collect();
        let mut paths = Vec::new();
        let arcs: Vec<Contour> = here
            .iter()
            .flat_map(|t| t.arcs.iter().filter_map(|a| polyline(a)))
            .collect();
        if !arcs.is_empty() {
            paths.push(PathItem {
                op: Op::Score,
                contours: arcs,
            });
        }
        paths.push(PathItem {
            op: Op::Release,
            contours: here
                .iter()
                .map(|t| polygon(&t.corners, f64::from(p.kerf) / 2.0))
                .collect(),
        });
        sheets.push((
            format!("{:02}_puzzle_tiles-{}.svg", s + 1, s + 1),
            Document {
                width_um: p.sheet.0,
                height_um: p.sheet.1,
                paths,
            },
        ));
    }
    // The tray: the ring (its inner edge the solution grown by the
    // clearance, less half a kerf for the cut) and the base board.
    if p.tray {
        let c = (MARGIN + p.size / 2, MARGIN + p.size / 2);
        #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
        let on = |q: P| {
            Point::new(
                c.0 + libm::round(q[0]) as i32,
                c.1 - libm::round(q[1]) as i32,
            )
        };
        let tiles: Vec<Shape> = solution
            .iter()
            .map(|t| {
                let mut ring: Vec<Point> = t.corners.iter().map(|&q| on(q)).collect();
                if ll_core::flatten::area2(&ring) < 0 {
                    ring.reverse();
                }
                vec![ring]
            })
            .collect();
        let union = boolean(&tiles, &[], Bool::Union).map_err(|e| e.to_string())?;
        let inner = offset(&union, p.clearance - p.kerf / 2, 10).map_err(|e| e.to_string())?;
        let guide = offset(&union, p.clearance, 10).map_err(|e| e.to_string())?;
        let as_contours = |shapes: &[Shape]| -> Vec<Contour> {
            shapes
                .iter()
                .flatten()
                .filter_map(|r| ll_core::finalize::refit(r, true, 10))
                .collect()
        };
        let outline = |grow: i32| match p.frame {
            Frame::Circle => circle(c.0, c.1, p.size + 2 * grow),
            Frame::Square => rect(
                c.0 - p.size / 2 - grow,
                c.1 - p.size / 2 - grow,
                p.size + 2 * grow,
                p.size + 2 * grow,
            ),
        };
        let words = label(p.frame, p.size / 2, p.border, c)?;
        let ring = Document {
            width_um: p.sheet.0,
            height_um: p.sheet.1,
            paths: vec![
                PathItem {
                    op: Op::Engrave,
                    contours: words.clone(),
                },
                PathItem {
                    op: Op::Cut,
                    contours: as_contours(&inner),
                },
                PathItem {
                    op: Op::Release,
                    contours: vec![outline(p.kerf / 2)],
                },
            ],
        };
        let base = Document {
            width_um: p.sheet.0,
            height_um: p.sheet.1,
            paths: vec![
                PathItem {
                    op: Op::Engrave,
                    contours: words,
                },
                PathItem {
                    op: Op::Score,
                    contours: as_contours(&guide),
                },
                PathItem {
                    op: Op::Release,
                    contours: vec![outline(p.kerf / 2)],
                },
            ],
        };
        let k = sheets.len();
        sheets.push((format!("{:02}_puzzle_tray-ring.svg", k + 1), ring));
        sheets.push((format!("{:02}_puzzle_tray-base.svg", k + 2), base));
    }
    #[expect(clippy::cast_possible_truncation, reason = "a length in µm")]
    let long_um = libm::round(long) as i32;
    let mut lines = vec![
        format!(
            "{} tiles to place ({}), long edge {} mm, never repeating; {} spare of each kind; nested as their own lattices on {} sheet(s), {} mm apart.",
            solution.len(),
            counts
                .iter()
                .map(|(k, n, _)| count_of(*k, *n))
                .collect::<Vec<_>>()
                .join(", "),
            mm(long_um),
            p.spares,
            n_tile_sheets,
            mm(p.gap)
        ),
        if p.tiling == Tiling::Hats {
            "1. Cut the tile sheets; every tile is released on its own outline. The mirrored hats are cut as mirror images, so every tile lies with its face up.".to_owned()
        } else {
            "1. Cut the tile sheets; every tile is released on its own outline.".to_owned()
        },
    ];
    if p.tray {
        lines.push(format!(
            "2. Cut the tray ring and its base; glue the ring on the base along the scored outline. The tiles drop in with {} mm to spare round them.",
            mm(p.clearance)
        ));
    }
    let (card, page, scale) = card(p, &solution, &counts);
    lines.push(format!(
        "{}. Print the solution card (00_puzzle_solution_card.svg) on {page} at 100% (actual size){}.",
        if p.tray { 3 } else { 2 },
        if scale >= 1.0 {
            ": every tile fits its place on it".to_owned()
        } else {
            format!("; the drawing is {:.0}% of the puzzle, too big for Tabloid", scale * 100.0)
        }
    ));
    lines.push(
        "Not a toy: small parts. For ages 14 and up; the label is engraved on the tray.".to_owned(),
    );
    Ok(Made {
        sheets,
        card,
        counts,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    fn set() -> Puzzle {
        Puzzle {
            tiling: Tiling::KitesDarts,
            frame: Frame::Circle,
            size: 240_000,
            edge: 40_000,
            border: 10_000,
            spares: 2,
            gap: 2_000,
            clearance: 500,
            tray: true,
            arcs: true,
            sheet: (304_800, 304_800),
            kerf: 170,
        }
    }

    fn corners(c: &Contour) -> Vec<P> {
        let mut v = vec![[f64::from(c.start.x), f64::from(c.start.y)]];
        for s in &c.segs {
            let q = s.to();
            v.push([f64::from(q.x), f64::from(q.y)]);
        }
        v.pop();
        v
    }

    fn seg_dist(a: P, b: P, p: P) -> f64 {
        let e = sub(b, a);
        let l2 = e[0] * e[0] + e[1] * e[1];
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        libm::hypot(p[0] - a[0] - t * e[0], p[1] - a[1] - t * e[1])
    }

    fn poly_dist(a: &[P], b: &[P]) -> f64 {
        let mut d = f64::MAX;
        for (x, y) in [(a, b), (b, a)] {
            for &p in x {
                for i in 0..y.len() {
                    d = d.min(seg_dist(y[i], y[(i + 1) % y.len()], p));
                }
            }
        }
        d
    }

    #[test]
    fn the_quadrilateral_lattice_tiles_without_overlap() {
        // Any quadrilateral and its half-turns: a lattice cell's two tiles
        // and their neighbours share edges exactly.
        let (all, _) = cover(Tiling::KitesDarts, 60_000.0, 40_000.0);
        for kind in [TileKind::Kite, TileKind::Dart] {
            let proto = all.iter().find(|t| t.kind == kind).unwrap();
            let c = cell(proto, &[], 0.0, 0.0).unwrap();
            let got = lattice(&c, 12, (0.0, 0.0, 300_000.0, 300_000.0));
            assert_eq!(got.len(), 12, "{kind:?}");
            let shapes: Vec<Shape> = got
                .iter()
                .map(|(c, _)| {
                    #[expect(clippy::cast_possible_truncation, reason = "test geometry")]
                    let mut ring: Vec<Point> = c
                        .iter()
                        .map(|q| Point::new(libm::round(q[0]) as i32, libm::round(q[1]) as i32))
                        .collect();
                    if ll_core::flatten::area2(&ring) < 0 {
                        ring.reverse();
                    }
                    vec![ring]
                })
                .collect();
            let sum: i64 = shapes
                .iter()
                .map(|s| ll_core::ops::total_area2(std::slice::from_ref(s)))
                .sum();
            let union = ll_core::ops::total_area2(&boolean(&shapes, &[], Bool::Union).unwrap());
            // Overlaps would make the union smaller than the sum.
            assert!(
                (sum - union).abs() < sum / 10_000,
                "{kind:?}: {sum} vs {union}"
            );
        }
    }

    #[test]
    fn the_puzzle_nests_every_tile_with_spares_and_a_gap() {
        let p = set();
        let made = puzzle(&p).unwrap();
        for (k, n, cut) in &made.counts {
            assert!(*n > 3, "{k:?}: {n}");
            assert_eq!(*cut, n + 2, "{k:?}");
        }
        let total: usize = made.counts.iter().map(|c| c.2).sum();
        let mut tiles: Vec<(usize, Vec<P>)> = Vec::new();
        for (i, (name, d)) in made.sheets.iter().enumerate() {
            assert!(lint(&write(d)).is_empty(), "{name}: {:?}", lint(&write(d)));
            if !name.contains("tiles") {
                continue;
            }
            let rel = d.paths.iter().find(|x| x.op == Op::Release).unwrap();
            for c in &rel.contours {
                let v = corners(c);
                assert!(
                    v.iter().all(|q| q[0] >= 4_900.0
                        && q[1] >= 4_900.0
                        && q[0] <= f64::from(p.sheet.0 - 4_900)
                        && q[1] <= f64::from(p.sheet.1 - 4_900)),
                    "{name}: a tile off the sheet"
                );
                tiles.push((i, v));
            }
        }
        assert_eq!(tiles.len(), total);
        // A gap (less the kerf grown on each) between every two on a sheet.
        for (a, (sa, ta)) in tiles.iter().enumerate() {
            for (sb, tb) in &tiles[a + 1..] {
                if sa == sb {
                    let d = poly_dist(ta, tb);
                    assert!(
                        d >= f64::from(p.gap - p.kerf) - 2.0,
                        "tiles {d:.0} µm apart"
                    );
                }
            }
        }
    }

    #[test]
    fn hats_nest_on_their_double_lattice_both_ways_round() {
        let p = Puzzle {
            tiling: Tiling::Hats,
            edge: 15_000,
            arcs: false,
            ..set()
        };
        let made = puzzle(&p).unwrap();
        let kinds: Vec<TileKind> = made.counts.iter().map(|c| c.0).collect();
        assert_eq!(kinds, [TileKind::Hat, TileKind::HatMirror]);
        for (k, n, cut) in &made.counts {
            assert!(*n > 0, "{k:?}");
            assert_eq!(*cut, n + 2, "{k:?}");
        }
        let total: usize = made.counts.iter().map(|c| c.2).sum();
        let mut tiles: Vec<(usize, Vec<P>)> = Vec::new();
        for (i, (name, d)) in made.sheets.iter().enumerate() {
            assert!(lint(&write(d)).is_empty(), "{name}: {:?}", lint(&write(d)));
            if !name.contains("tiles") {
                continue;
            }
            let rel = d.paths.iter().find(|x| x.op == Op::Release).unwrap();
            for c in &rel.contours {
                let v = corners(c);
                assert_eq!(v.len(), 14);
                assert!(
                    v.iter().all(|q| q[0] >= 4_900.0
                        && q[1] >= 4_900.0
                        && q[0] <= f64::from(p.sheet.0 - 4_900)
                        && q[1] <= f64::from(p.sheet.1 - 4_900)),
                    "{name}: a hat off the sheet"
                );
                tiles.push((i, v));
            }
        }
        assert_eq!(tiles.len(), total);
        for (a, (sa, ta)) in tiles.iter().enumerate() {
            for (sb, tb) in &tiles[a + 1..] {
                if sa == sb {
                    let d = poly_dist(ta, tb);
                    assert!(d >= f64::from(p.gap - p.kerf) - 2.0, "hats {d:.0} µm apart");
                }
            }
        }
        // Cut true to shape (the mitred growth keeps the angles): a hat's
        // four right angles and two of 270° (90° seen from outside).
        let angles = |v: &[P]| -> Vec<i64> {
            let n = v.len();
            (0..n)
                .map(|i| {
                    let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
                    let t = libm::atan2(a[1] - b[1], a[0] - b[0])
                        - libm::atan2(c[1] - b[1], c[0] - b[0]);
                    #[expect(clippy::cast_possible_truncation, reason = "whole degrees")]
                    let d = libm::round(t.to_degrees().rem_euclid(360.0)) as i64;
                    d
                })
                .collect()
        };
        let first_sheet = &made.sheets[0].1;
        let rel = first_sheet
            .paths
            .iter()
            .find(|x| x.op == Op::Release)
            .unwrap();
        let a0 = angles(&corners(&rel.contours[0]));
        assert!(
            a0.iter().filter(|&&a| a == 270 || a == 90).count() >= 6,
            "{a0:?}"
        );
        assert_eq!(
            made.card.matches("<polygon").count(),
            made.counts.iter().map(|c| c.1).sum::<usize>()
        );
        assert!(made.card.contains("Hat"));
        assert!(made.lines.iter().any(|l| l.contains("mirror images")));
    }

    /// Round outline `v` (µm, y down), one way round: each side, long or
    /// not (over `split`), and the angle at its first corner, whole
    /// degrees. Two outlines are the same shape the same way up (turned,
    /// not flipped) when one's walk is the other's begun elsewhere.
    fn walk(v: &[P], split: f64) -> Vec<(bool, i64)> {
        let mut v = v.to_vec();
        if area2(&v) < 0.0 {
            v.reverse();
        }
        let n = v.len();
        (0..n)
            .map(|i| {
                let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
                let t =
                    libm::atan2(a[1] - b[1], a[0] - b[0]) - libm::atan2(c[1] - b[1], c[0] - b[0]);
                #[expect(clippy::cast_possible_truncation, reason = "whole degrees")]
                let deg = libm::round(t.to_degrees().rem_euclid(360.0)) as i64;
                (libm::hypot(c[0] - b[0], c[1] - b[1]) > split, deg)
            })
            .collect()
    }

    fn same_way_up(a: &[(bool, i64)], b: &[(bool, i64)]) -> bool {
        a.len() == b.len()
            && (0..a.len()).any(|k| (0..a.len()).all(|i| a[i] == b[(i + k) % a.len()]))
    }

    #[test]
    fn every_tile_is_cut_face_up_as_the_card_and_the_tray_show_it() {
        // Hats and mirrored hats as the card and the tray draw them: the
        // tiling (y up) on the page or the sheet (y down).
        let (all, _) = cover(Tiling::Hats, 60_000.0, 15_000.0);
        let shown = |kind: TileKind| {
            let t = all.iter().find(|t| t.kind == kind).unwrap();
            let v: Vec<P> = t.corners.iter().map(|q| [q[0], -q[1]]).collect();
            walk(&v, 12_000.0)
        };
        let (hat, mirrored) = (shown(TileKind::Hat), shown(TileKind::HatMirror));
        assert!(!same_way_up(&hat, &mirrored));
        // Every tile cut, face up (as the cut file shows it), is its own
        // kind's shape: as many hats as were cut for the hats' places.
        let p = Puzzle {
            tiling: Tiling::Hats,
            edge: 15_000,
            arcs: false,
            ..set()
        };
        let made = puzzle(&p).unwrap();
        let mut cut = [0, 0];
        for (name, d) in &made.sheets {
            if !name.contains("tiles") {
                continue;
            }
            let rel = d.paths.iter().find(|x| x.op == Op::Release).unwrap();
            for c in &rel.contours {
                let w = walk(&corners(c), 12_000.0);
                if same_way_up(&w, &hat) {
                    cut[0] += 1;
                } else {
                    assert!(
                        same_way_up(&w, &mirrored),
                        "{name}: a tile of neither shape"
                    );
                    cut[1] += 1;
                }
            }
        }
        assert_eq!(cut, [made.counts[0].2, made.counts[1].2]);
    }

    #[test]
    fn the_tray_holds_the_solution_and_the_card_shows_every_tile() {
        let p = set();
        let made = puzzle(&p).unwrap();
        let ring = &made
            .sheets
            .iter()
            .find(|(n, _)| n.contains("tray-ring"))
            .unwrap()
            .1;
        assert!(
            ring.paths
                .iter()
                .any(|x| x.op == Op::Engrave && !x.contours.is_empty())
        );
        let inner = ring.paths.iter().find(|x| x.op == Op::Cut).unwrap();
        assert_eq!(inner.contours.len(), 1, "one opening");
        let n: usize = made.counts.iter().map(|c| c.1).sum();
        assert_eq!(made.card.matches("<polygon").count(), n);
        assert!(made.card.contains("14 and up"));
        // At actual size: a tile's long edge on the card is its own, mm.
        assert!(
            made.card.contains("actual size on A4"),
            "{}",
            &made.card[..300]
        );
        let first = made.card.split("points=\"").nth(1).unwrap();
        let pts: Vec<[f64; 2]> = first
            .split('"')
            .next()
            .unwrap()
            .split(' ')
            .map(|xy| {
                let (x, y) = xy.split_once(',').unwrap();
                [x.parse().unwrap(), y.parse().unwrap()]
            })
            .collect();
        let longest = (0..4)
            .map(|i| {
                libm::hypot(
                    pts[i][0] - pts[(i + 1) % 4][0],
                    pts[i][1] - pts[(i + 1) % 4][1],
                )
            })
            .fold(0.0, f64::max);
        let (_, long) = cover(Tiling::KitesDarts, 120_000.0, 40_000.0);
        assert!(
            (longest - long / 1_000.0).abs() < 0.01,
            "{longest} vs {}",
            long / 1_000.0
        );
        // A bigger one takes A3, still at actual size.
        let big = Puzzle {
            size: 280_000,
            border: 8_000,
            ..set()
        };
        assert!(puzzle(&big).unwrap().card.contains("actual size on A3"));
        assert!(made.lines.iter().any(|l| l.contains("14")));
        // Rhombs and a square tray too; no tray at all.
        let sq = Puzzle {
            tiling: Tiling::Rhombs,
            frame: Frame::Square,
            arcs: false,
            ..set()
        };
        let made = puzzle(&sq).unwrap();
        assert!(made.counts.iter().all(|c| c.1 > 0));
        let none = Puzzle {
            tray: false,
            ..set()
        };
        assert!(
            puzzle(&none)
                .unwrap()
                .sheets
                .iter()
                .all(|(n, _)| !n.contains("tray"))
        );
    }
}
