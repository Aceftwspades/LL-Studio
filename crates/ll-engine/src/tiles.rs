//! `ll-cli tiles` (PLAN §5.0's tile sets, M3a): a wall-art panel of Penrose
//! tiles, hats or spectres, cut on one sheet with shared edges, and the back
//! board it's glued to.
//!
//! - **Tiles:** the tiling fills the frame to its border, cut off by the
//!   border's inner edge (itself cut once, shared by the border and the
//!   tiles). A cut-off piece too small or thin to handle (under a fifth of
//!   the smallest tile, or under 5 mm across) joins the neighbour it shares
//!   the most edge with: the edge between them isn't cut. Or whole tiles
//!   only ([`Fill::Whole`]), the border's inner edge following them.
//! - **Shared edges (common-line cutting):** every edge is cut once for the
//!   tiles either side, as open runs on the cut layer tagged
//!   `data-ll="shared"`, chained into long runs (fewer pierce marks). The
//!   kerf comes off both sides alike, so the tiles go back with hairline
//!   gaps. The frame's outer edge, grown by half a kerf, is the release
//!   cut, last.
//! - **Spectres' bent sides** are cut as true arcs: the shared runs are
//!   fitted with arcs again (every point of a bent side lies on its arc,
//!   every chord within 10 µm of it), so the laser follows two arcs a side,
//!   not a chain of short lines.
//! - **Back board:** the same outline, with the tile edges scored on it:
//!   the gluing guide.
//! - **Two woods:** the panel cut twice, in two woods; swap every dart (or
//!   thin rhomb, mirrored hat or turned spectre) between them and each panel
//!   has both woods.
//! - **Matching arcs:** Conway's arcs on kites and darts, Penrose's on
//!   rhombs, scored on every tile, joining into continuous curves across
//!   the panel (PLAN §4's matching-rule engravings). Hats and spectres
//!   need none.
//!
//! Lengths are µm; the cut files' y points down.

use ll_core::geom::{Contour, Point, Seg};
use ll_export::shapes::{circle, rect};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::tiles::{Tile, TileKind, Tiling, cover};
use ll_model::words::tenths;
use std::collections::{BTreeMap, BTreeSet};

/// Sheet margin, µm.
const MARGIN: i32 = 5_000;
/// The smallest long edge offered, µm.
pub const EDGE_MIN: i32 = 15_000;
/// The smallest spectre side offered, µm: about a 15 mm hat's short edge.
pub const SPECTRE_EDGE_MIN: i32 = 9_000;
/// The thinnest border, µm.
pub const BORDER_MIN: i32 = 4_000;

/// The panel's outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// A disc.
    Circle,
    /// A square.
    Square,
}

/// How the tiling meets the border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Cut off by the border's inner edge (the frame is full).
    Clip,
    /// Whole tiles only; the border follows them.
    Whole,
}

/// What to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileSet {
    /// Kites and darts, rhombs, hats or spectres.
    pub tiling: Tiling,
    /// The outline.
    pub frame: Frame,
    /// The panel across (the disc's diameter, the square's side).
    pub size: i32,
    /// The tiles' long edge: about, for Penrose tiles (the tiling steps by
    /// φ); exactly, for hats (their √3 sides) and spectres (every side).
    pub edge: i32,
    /// The border's least width.
    pub border: i32,
    /// How the tiling meets the border.
    pub fill: Fill,
    /// Cut twice, in two woods, one kind of tile swapped between them.
    pub two_woods: bool,
    /// Score the matching arcs on the tiles (Penrose tiles only).
    pub arcs: bool,
    /// The sheet.
    pub sheet: (i32, i32),
    /// The release kerf (the frame's outer edge is grown by half of it).
    pub kerf: i32,
}

/// The cut files, the pieces (for a preview) and the lines to print.
pub struct Made {
    /// (file name, document).
    pub sheets: Vec<(String, Document)>,
    /// Each tile's part inside the border, µm on the sheet (y down): its
    /// kind and its outline. Small cut-off pieces are joined to a
    /// neighbour (their shared edge isn't cut).
    pub pieces: Vec<(TileKind, Vec<[f64; 2]>)>,
    /// The summary and the steps.
    pub lines: Vec<String>,
}

/// The smallest edge offered for `tiling`, µm: a spectre's side, or any
/// other tile's long edge.
#[must_use]
pub fn edge_min(tiling: Tiling) -> i32 {
    match tiling {
        Tiling::Spectres { .. } => SPECTRE_EDGE_MIN,
        _ => EDGE_MIN,
    }
}

/// Refuses tiles smaller than [`edge_min`].
///
/// # Errors
/// What's too small, in words.
pub(crate) fn check_edge(tiling: Tiling, edge: i32) -> Result<(), String> {
    if edge >= edge_min(tiling) {
        return Ok(());
    }
    Err(match tiling {
        Tiling::Spectres { .. } => format!(
            "spectres under {} mm along a side are too fiddly to place",
            mm(SPECTRE_EDGE_MIN)
        ),
        _ => format!(
            "tiles under {} mm along their long edge are too fiddly to place",
            mm(EDGE_MIN)
        ),
    })
}

/// A run of short chords, fitted back with the arcs its points lie on.
fn arcs_again(c: &Contour) -> Contour {
    let mut pts = vec![c.start];
    pts.extend(c.segs.iter().map(|s| s.to()));
    ll_core::finalize::refit(&pts, false, 10).unwrap_or_else(|| c.clone())
}

/// `poly` clipped to the region (Sutherland–Hodgman; the region is convex).
fn clip(poly: &[[f64; 2]], frame: Frame, r: f64) -> Vec<[f64; 2]> {
    // The disc as a 256-gon (for areas and widths only).
    let n = match frame {
        Frame::Circle => 256,
        Frame::Square => 4,
    };
    let edge = |k: usize| {
        #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
        let a = |k: usize| match frame {
            Frame::Circle => core::f64::consts::TAU * k as f64 / n as f64,
            Frame::Square => core::f64::consts::FRAC_PI_4 + core::f64::consts::FRAC_PI_2 * k as f64,
        };
        let rr = match frame {
            Frame::Circle => r,
            Frame::Square => r * core::f64::consts::SQRT_2,
        };
        (
            [rr * libm::cos(a(k)), rr * libm::sin(a(k))],
            [rr * libm::cos(a(k + 1)), rr * libm::sin(a(k + 1))],
        )
    };
    let mut out: Vec<[f64; 2]> = poly.to_vec();
    for k in 0..n {
        let (a, b) = edge(k);
        let side = |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = core::mem::take(&mut out);
        for (i, &p) in input.iter().enumerate() {
            let q = input[(i + 1) % input.len()];
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// A polygon's area and perimeter.
fn measure(poly: &[[f64; 2]]) -> (f64, f64) {
    let (mut a, mut per) = (0.0, 0.0);
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        a += p[0] * q[1] - q[0] * p[1];
        per += libm::hypot(q[0] - p[0], q[1] - p[1]);
    }
    ((a / 2.0).abs(), per)
}

/// The part of segment p–q inside the region, if any.
fn clip_segment(p: [f64; 2], q: [f64; 2], frame: Frame, r: f64) -> Option<([f64; 2], [f64; 2])> {
    let d = [q[0] - p[0], q[1] - p[1]];
    let (t0, t1) = match frame {
        Frame::Circle => {
            // |p + t·d|² = r²
            let a = d[0] * d[0] + d[1] * d[1];
            let b = 2.0 * (p[0] * d[0] + p[1] * d[1]);
            let c = p[0] * p[0] + p[1] * p[1] - r * r;
            let disc = b * b - 4.0 * a * c;
            if a <= 0.0 || disc <= 0.0 {
                return None;
            }
            let s = libm::sqrt(disc);
            ((-b - s) / (2.0 * a), (-b + s) / (2.0 * a))
        }
        Frame::Square => {
            // Liang–Barsky.
            let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
            for k in 0..2 {
                if d[k].abs() < 1e-12 {
                    if p[k].abs() > r {
                        return None;
                    }
                } else {
                    let (a, b) = ((-r - p[k]) / d[k], (r - p[k]) / d[k]);
                    lo = lo.max(a.min(b));
                    hi = hi.min(a.max(b));
                }
            }
            (lo, hi)
        }
    };
    let (t0, t1) = (t0.max(0.0), t1.min(1.0));
    if t1 - t0 <= 1e-9 {
        return None;
    }
    let at = |t: f64| [p[0] + d[0] * t, p[1] + d[1] * t];
    Some((at(t0), at(t1)))
}

/// A tile edge by its ends (to the µm).
type EdgeKey = ((i64, i64), (i64, i64));

/// Union-find's root.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Whether every corner of `t` is inside `frame` (of half-size `half`)
/// shrunk by `inset`.
fn inside(t: &Tile, frame: Frame, half: f64, inset: f64) -> bool {
    t.corners.iter().all(|c| match frame {
        Frame::Circle => libm::hypot(c[0], c[1]) <= half - inset,
        Frame::Square => c[0].abs() <= half - inset && c[1].abs() <= half - inset,
    })
}

/// The edges `edges` chained into as few runs as a greedy walk finds,
/// each run starting where the last left off, if it can.
fn runs(edges: &BTreeSet<(Point, Point)>) -> Vec<Contour> {
    let mut adj: BTreeMap<Point, Vec<Point>> = BTreeMap::new();
    for &(a, b) in edges {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
    }
    let mut left: BTreeSet<(Point, Point)> = edges.clone();
    let take = |left: &mut BTreeSet<(Point, Point)>, a: Point, b: Point| {
        left.remove(&(a.min(b), a.max(b)))
    };
    let mut out = Vec::new();
    let mut at = Point::new(0, 0);
    while !left.is_empty() {
        // Start at an end of an unused edge: one with an odd number of
        // them left if there is (a run must end there anyway), the nearest
        // to where the last run ended.
        let degree = |p: Point, left: &BTreeSet<(Point, Point)>| {
            adj[&p]
                .iter()
                .filter(|&&q| left.contains(&(p.min(q), p.max(q))))
                .count()
        };
        let ends: BTreeSet<Point> = left.iter().flat_map(|&(a, b)| [a, b]).collect();
        let odd: Vec<Point> = ends
            .iter()
            .copied()
            .filter(|&p| degree(p, &left) % 2 == 1)
            .collect();
        let pool = if odd.is_empty() {
            ends.iter().copied().collect()
        } else {
            odd
        };
        let Some(start) = pool.iter().copied().min_by_key(|p| p.dist2(at)) else {
            break;
        };
        let mut segs = Vec::new();
        let mut p = start;
        while let Some(&q) = adj[&p]
            .iter()
            .find(|&&q| left.contains(&(p.min(q), p.max(q))))
        {
            take(&mut left, p, q);
            segs.push(Seg::Line { to: q });
            p = q;
        }
        at = p;
        out.push(Contour {
            start,
            segs,
            closed: false,
        });
    }
    out
}

/// The panel's files.
///
/// # Errors
/// Sizes that can't be cut: a panel bigger than the sheet, tiles smaller
/// than [`edge_min`], a border thinner than [`BORDER_MIN`].
pub fn make(t: &TileSet) -> Result<Made, String> {
    check_edge(t.tiling, t.edge)?;
    if t.border < BORDER_MIN {
        return Err(format!(
            "the border must be at least {} mm wide",
            mm(BORDER_MIN)
        ));
    }
    if t.size + 2 * MARGIN > t.sheet.0.min(t.sheet.1) {
        return Err(format!(
            "a {} mm panel doesn't fit the sheet ({} × {} mm, {} mm margins)",
            mm(t.size),
            mm(t.sheet.0),
            mm(t.sheet.1),
            mm(MARGIN)
        ));
    }
    let half = f64::from(t.size) / 2.0;
    let reach = match t.frame {
        Frame::Circle => half,
        Frame::Square => half * core::f64::consts::SQRT_2,
    };
    let (all, long) = cover(t.tiling, reach, f64::from(t.edge));
    // On the sheet: centred in the panel's box, y down.
    let c = (MARGIN + t.size / 2, MARGIN + t.size / 2);
    #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
    let at = |p: [f64; 2]| {
        Point::new(
            c.0 + libm::round(p[0]) as i32,
            c.1 - libm::round(p[1]) as i32,
        )
    };
    let inner = half - f64::from(t.border);
    let mut edges: BTreeSet<(Point, Point)> = BTreeSet::new();
    let mut pieces: Vec<(TileKind, Vec<[f64; 2]>)> = Vec::new();
    let mut merged = 0;
    let kept: Vec<Tile> = match t.fill {
        Fill::Whole => {
            let kept: Vec<Tile> = all
                .into_iter()
                .filter(|tile| inside(tile, t.frame, half, f64::from(t.border)))
                .collect();
            for tile in &kept {
                let n = tile.corners.len();
                for i in 0..n {
                    let (a, b) = (at(tile.corners[i]), at(tile.corners[(i + 1) % n]));
                    edges.insert((a.min(b), a.max(b)));
                }
                pieces.push((tile.kind, tile.corners.clone()));
            }
            kept
        }
        Fill::Clip => {
            // Each tile's part inside the border's inner edge.
            let parts: Vec<(Tile, Vec<[f64; 2]>)> = all
                .into_iter()
                .map(|tile| {
                    let p = clip(&tile.corners, t.frame, inner);
                    (tile, p)
                })
                .filter(|(_, p)| p.len() >= 3 && measure(p).0 > 1.0)
                .collect();
            // Who shares which edge.
            let mut users: BTreeMap<EdgeKey, Vec<usize>> = BTreeMap::new();
            #[expect(clippy::cast_possible_truncation, reason = "within a metre")]
            let k = |p: [f64; 2]| (libm::round(p[0]) as i64, libm::round(p[1]) as i64);
            for (i, (tile, _)) in parts.iter().enumerate() {
                let n = tile.corners.len();
                for e in 0..n {
                    let (a, b) = (k(tile.corners[e]), k(tile.corners[(e + 1) % n]));
                    users.entry((a.min(b), a.max(b))).or_default().push(i);
                }
            }
            // Small cut-off pieces join the neighbour they share the most
            // (inside) edge with.
            let smallest = parts
                .iter()
                .map(|(tile, _)| tile.area())
                .fold(f64::INFINITY, f64::min);
            let mut parent: Vec<usize> = (0..parts.len()).collect();
            let mut order: Vec<usize> = (0..parts.len()).collect();
            order.sort_by(|&a, &b| measure(&parts[a].1).0.total_cmp(&measure(&parts[b].1).0));
            for &i in &order {
                let (area, per) = measure(&parts[i].1);
                let thin = 2.0 * area / per.max(1.0) < 2_500.0;
                if area >= smallest / 5.0 && !thin {
                    continue;
                }
                let tile = &parts[i].0;
                let n = tile.corners.len();
                let mut best: Option<(f64, usize)> = None;
                for e in 0..n {
                    let (p, q) = (tile.corners[e], tile.corners[(e + 1) % n]);
                    let (a, b) = (k(p), k(q));
                    let Some(len) = clip_segment(p, q, t.frame, inner)
                        .map(|(u, v)| libm::hypot(v[0] - u[0], v[1] - u[1]))
                    else {
                        continue;
                    };
                    for &j in users.get(&(a.min(b), a.max(b))).into_iter().flatten() {
                        if j != i && best.is_none_or(|(l, _)| len > l) {
                            best = Some((len, j));
                        }
                    }
                }
                if let Some((_, j)) = best {
                    let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                    if ri != rj {
                        parent[ri] = rj;
                        merged += 1;
                    }
                }
            }
            // Cut every edge inside but those within a joined piece.
            for (&(a, b), us) in &users {
                if let [i, j] = us[..]
                    && root(&mut parent, i) == root(&mut parent, j)
                {
                    continue;
                }
                let tile = &parts[us[0]].0;
                let pts = tile
                    .corners
                    .iter()
                    .copied()
                    .find(|&p| k(p) == a)
                    .zip(tile.corners.iter().copied().find(|&p| k(p) == b));
                if let Some((p, q)) = pts
                    && let Some((u, v)) = clip_segment(p, q, t.frame, inner)
                {
                    let (u, v) = (at(u), at(v));
                    if u != v {
                        edges.insert((u.min(v), u.max(v)));
                    }
                }
            }
            for (tile, p) in &parts {
                pieces.push((tile.kind, p.clone()));
            }
            parts.into_iter().map(|(tile, _)| tile).collect()
        }
    };
    if pieces.is_empty() {
        return Err(
            "no tile fits inside the border: make the panel bigger or the tiles smaller".to_owned(),
        );
    }
    let mut cut_runs = runs(&edges);
    if matches!(t.tiling, Tiling::Spectres { curved: true }) {
        cut_runs = cut_runs.iter().map(arcs_again).collect();
    }
    if t.fill == Fill::Clip {
        // The border's inner edge, shared by the border and the tiles.
        #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
        let r = libm::round(inner) as i32;
        cut_runs.push(match t.frame {
            Frame::Circle => circle(c.0, c.1, 2 * r),
            Frame::Square => rect(c.0 - r, c.1 - r, 2 * r, 2 * r),
        });
    }
    let outline = |grow: i32| match t.frame {
        Frame::Circle => circle(c.0, c.1, t.size + 2 * grow),
        Frame::Square => rect(
            c.0 - t.size / 2 - grow,
            c.1 - t.size / 2 - grow,
            t.size + 2 * grow,
            t.size + 2 * grow,
        ),
    };
    // The matching arcs, scored first, inside the border.
    let mut arcs: Vec<Contour> = Vec::new();
    if t.arcs {
        let limit = match t.fill {
            Fill::Clip => inner,
            Fill::Whole => half,
        };
        for tile in &kept {
            for arc in tile.arcs(long) {
                let mut run: Vec<Point> = Vec::new();
                let mut flush = |run: &mut Vec<Point>| {
                    if run.len() > 1 {
                        arcs.push(Contour {
                            start: run[0],
                            segs: run[1..].iter().map(|&to| Seg::Line { to }).collect(),
                            closed: false,
                        });
                    }
                    run.clear();
                };
                for w in arc.windows(2) {
                    match clip_segment(w[0], w[1], t.frame, limit) {
                        Some((u, v)) => {
                            let (u, v) = (at(u), at(v));
                            if run.last() != Some(&u) {
                                flush(&mut run);
                                run.push(u);
                            }
                            run.push(v);
                        }
                        None => flush(&mut run),
                    }
                }
                flush(&mut run);
            }
        }
    }
    let mut paths = Vec::new();
    if !arcs.is_empty() {
        paths.push(PathItem {
            op: Op::Score,
            contours: arcs,
        });
    }
    paths.push(PathItem {
        op: Op::Shared,
        contours: cut_runs.clone(),
    });
    paths.push(PathItem {
        op: Op::Release,
        contours: vec![outline(t.kerf / 2)],
    });
    let panel = Document {
        width_um: t.sheet.0,
        height_um: t.sheet.1,
        paths,
    };
    let back = Document {
        width_um: t.sheet.0,
        height_um: t.sheet.1,
        paths: vec![
            PathItem {
                op: Op::Score,
                contours: cut_runs.clone(),
            },
            PathItem {
                op: Op::Release,
                contours: vec![outline(t.kerf / 2)],
            },
        ],
    };
    let mut sheets = Vec::new();
    if t.two_woods {
        sheets.push(("01_tiles_panel_wood-A.svg".to_owned(), panel.clone()));
        sheets.push(("02_tiles_panel_wood-B.svg".to_owned(), panel));
        sheets.push(("03_tiles_back-board_cut-2.svg".to_owned(), back));
    } else {
        sheets.push(("01_tiles_panel.svg".to_owned(), panel));
        sheets.push(("02_tiles_back-board.svg".to_owned(), back));
    }
    let count = |k: TileKind| pieces.iter().filter(|x| x.0 == k).count();
    let (big, small, names) = match t.tiling {
        Tiling::KitesDarts => (
            count(TileKind::Kite),
            count(TileKind::Dart),
            ("kites", "darts"),
        ),
        Tiling::Rhombs => (
            count(TileKind::Thick),
            count(TileKind::Thin),
            ("thick rhombs", "thin rhombs"),
        ),
        Tiling::Hats => (
            count(TileKind::Hat),
            count(TileKind::HatMirror),
            ("hats", "mirrored hats"),
        ),
        Tiling::Spectres { .. } => (
            count(TileKind::Spectre),
            count(TileKind::SpectreTurned),
            ("spectres", "turned spectres"),
        ),
    };
    let edge_word = match t.tiling {
        Tiling::Spectres { .. } => "side",
        _ => "long edge",
    };
    let length: f64 = edges
        .iter()
        .map(|(a, b)| f64::from(i32::try_from(a.dist2(*b).isqrt()).unwrap_or(0)))
        .sum();
    #[expect(clippy::cast_possible_truncation, reason = "a length in µm")]
    let long_um = libm::round(long) as i32;
    #[expect(clippy::cast_possible_truncation, reason = "a length in µm")]
    let shared_um = libm::round(length) as i32;
    // "1 mirrored hat", "20 hats".
    let some = |n: usize, name: &str| {
        if n == 1 {
            format!("1 {}", &name[..name.len() - 1])
        } else {
            format!("{n} {name}")
        }
    };
    let mut lines = vec![
        format!(
            "{} tiles ({}, {}{}), {edge_word} {} mm, never repeating; the border {} mm wide{}.",
            pieces.len() - merged,
            some(big, names.0),
            some(small, names.1),
            if merged > 0 {
                let cut_off = ll_model::words::count(merged, "small cut-off piece");
                format!("; {cut_off} joined to a neighbour")
            } else {
                String::new()
            },
            tenths(long_um),
            mm(t.border),
            if t.fill == Fill::Whole { " at least" } else { "" }
        ),
        format!(
            "Shared edges: {} m cut once for the tiles either side, in {} runs; then the frame's outer edge.",
            tenths(shared_um / 1_000),
            cut_runs.len()
        ),
        "1. Cut the panel; leave every piece in place until the frame's outer edge is cut.".to_owned(),
        "2. Lift the pieces out together (tape over them first if they shift), keeping each tile's place."
            .to_owned(),
        "3. Glue the frame onto the back board on its scored outline, then each tile on its scored place; the hairline gaps are the kerf."
            .to_owned(),
    ];
    if t.two_woods {
        lines.push(format!(
            "4. Two woods: swap every {} between the two panels before gluing, so each has {} in one wood and {} in the other.",
            &names.1[..names.1.len() - 1],
            names.0,
            names.1
        ));
    }
    // The preview's pieces, on the sheet.
    let pieces = pieces
        .into_iter()
        .map(|(kind, poly)| {
            (
                kind,
                poly.iter()
                    .map(|&p| {
                        let q = at(p);
                        [f64::from(q.x), f64::from(q.y)]
                    })
                    .collect(),
            )
        })
        .collect();
    let _ = kept;
    Ok(Made {
        sheets,
        pieces,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    fn set() -> TileSet {
        TileSet {
            tiling: Tiling::KitesDarts,
            frame: Frame::Circle,
            size: 280_000,
            edge: 40_000,
            border: 8_000,
            fill: Fill::Clip,
            two_woods: false,
            arcs: false,
            sheet: (304_800, 304_800),
            kerf: 170,
        }
    }

    /// Each straight segment of the shared runs, counted (the border's
    /// inner circle is two arcs with the same ends).
    fn cuts(d: &Document) -> BTreeMap<(Point, Point), u32> {
        let shared = d.paths.iter().find(|p| p.op == Op::Shared).unwrap();
        let mut cut: BTreeMap<(Point, Point), u32> = BTreeMap::new();
        for c in &shared.contours {
            let mut p = c.start;
            for s in &c.segs {
                let q = s.to();
                if matches!(s, Seg::Line { .. }) {
                    *cut.entry((p.min(q), p.max(q))).or_default() += 1;
                }
                p = q;
            }
        }
        cut
    }

    fn contains(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut inside = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if p[0] < x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    #[test]
    fn a_clipped_panel_fills_its_frame_and_cuts_each_edge_once() {
        let m = make(&set()).unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["01_tiles_panel.svg", "02_tiles_back-board.svg"]);
        for (_, d) in &m.sheets {
            assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        }
        let cut = cuts(&m.sheets[0].1);
        assert!(cut.values().all(|&n| n == 1), "an edge cut twice");
        // Every point inside the border in exactly one piece.
        let (cx, cy) = (145_000.0, 145_000.0);
        for k in 0..500 {
            let (rad, th) = (
                131_000.0 * libm::sqrt(f64::from(k) / 500.0),
                f64::from(k) * 2.399_963,
            );
            let p = [
                cx + rad * libm::cos(th) + 0.37,
                cy + rad * libm::sin(th) + 0.71,
            ];
            let n = m
                .pieces
                .iter()
                .filter(|(_, poly)| contains(poly, p))
                .count();
            assert_eq!(n, 1, "{p:?} in {n} pieces");
        }
        // The border's inner edge is cut (a closed circle among the runs).
        let shared = m.sheets[0]
            .1
            .paths
            .iter()
            .find(|p| p.op == Op::Shared)
            .unwrap();
        assert!(
            shared.contours.iter().any(|c| c.closed),
            "the border's inner edge"
        );
        assert!(
            m.lines[0].contains("kites") && m.lines[0].contains("darts"),
            "{}",
            m.lines[0]
        );
    }

    #[test]
    fn whole_tiles_only_stay_inside_the_border() {
        let m = make(&TileSet {
            fill: Fill::Whole,
            ..set()
        })
        .unwrap();
        for (_, d) in &m.sheets {
            assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        }
        let cut = cuts(&m.sheets[0].1);
        assert!(cut.values().all(|&n| n == 1), "an edge cut twice");
        #[expect(clippy::cast_possible_truncation, reason = "a test")]
        let pt = |p: [f64; 2]| Point::new(libm::round(p[0]) as i32, libm::round(p[1]) as i32);
        for (_, poly) in &m.pieces {
            assert_eq!(poly.len(), 4, "whole");
            for i in 0..4 {
                let (a, b) = (pt(poly[i]), pt(poly[(i + 1) % 4]));
                assert!(
                    cut.contains_key(&(a.min(b), a.max(b))),
                    "a tile edge not cut"
                );
            }
        }
        // Chained: fewer runs than edges.
        let runs = m.sheets[0]
            .1
            .paths
            .iter()
            .find(|p| p.op == Op::Shared)
            .unwrap()
            .contours
            .len();
        assert!(runs * 2 < cut.len(), "{runs} runs, {} edges", cut.len());
        let (cx, cy) = (145_000.0, 145_000.0);
        assert!(m.pieces.iter().all(|(_, poly)| {
            poly.iter()
                .all(|c| libm::hypot(c[0] - cx, c[1] - cy) <= 132_001.0)
        }));
        assert!(m.pieces.len() > 30, "{}", m.pieces.len());
    }

    #[test]
    fn two_woods_cut_the_panel_twice_and_say_to_swap() {
        let m = make(&TileSet {
            two_woods: true,
            tiling: Tiling::Rhombs,
            frame: Frame::Square,
            ..set()
        })
        .unwrap();
        assert_eq!(m.sheets.len(), 3);
        assert_eq!(m.sheets[0].1, m.sheets[1].1);
        assert!(
            m.lines.iter().any(|l| l.contains("swap every thin rhomb")),
            "{:?}",
            m.lines
        );
        for (_, d) in &m.sheets {
            assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        }
        // A square: the pieces inside its inset.
        let (lo, hi) = (5_000.0 + 8_000.0 - 1.0, 5_000.0 + 280_000.0 - 8_000.0 + 1.0);
        assert!(m.pieces.iter().all(|(_, poly)| {
            poly.iter()
                .all(|c| (lo..=hi).contains(&c[0]) && (lo..=hi).contains(&c[1]))
        }));
    }

    #[test]
    fn the_matching_arcs_are_scored_inside_the_border() {
        let m = make(&TileSet {
            arcs: true,
            ..set()
        })
        .unwrap();
        let d = &m.sheets[0].1;
        assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        // Scored first, before the cuts.
        assert_eq!(d.paths[0].op, Op::Score);
        let (cx, cy) = (145_000.0, 145_000.0);
        let mut n = 0;
        for c in &d.paths[0].contours {
            for p in std::iter::once(c.start).chain(c.segs.iter().map(|s| s.to())) {
                n += 1;
                assert!(libm::hypot(f64::from(p.x) - cx, f64::from(p.y) - cy) <= 132_001.0);
            }
        }
        assert!(n > 1_000, "{n}");
        // Rhombs have Penrose's, scored first too, inside the border.
        let r = make(&TileSet {
            arcs: true,
            tiling: Tiling::Rhombs,
            ..set()
        })
        .unwrap();
        let d = &r.sheets[0].1;
        assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        assert_eq!(d.paths[0].op, Op::Score);
        assert!(d.paths[0].contours.iter().all(|c| {
            std::iter::once(c.start)
                .chain(c.segs.iter().map(|s| s.to()))
                .all(|p| libm::hypot(f64::from(p.x) - cx, f64::from(p.y) - cy) <= 132_001.0)
        }));
        assert!(d.paths[0].contours.len() > 50);
    }

    #[test]
    fn a_hat_panel_cuts_each_edge_once_and_needs_no_arcs() {
        let hats = TileSet {
            tiling: Tiling::Hats,
            edge: 20_000,
            arcs: true,
            ..set()
        };
        let m = make(&hats).unwrap();
        let d = &m.sheets[0].1;
        assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        // No arcs to score, asked or not.
        assert!(d.paths.iter().all(|p| p.op != Op::Score));
        let cut = cuts(d);
        assert!(cut.values().all(|&n| n == 1), "an edge cut twice");
        let (cx, cy) = (145_000.0, 145_000.0);
        for k in 0..500 {
            let (rad, th) = (
                131_000.0 * libm::sqrt(f64::from(k) / 500.0),
                f64::from(k) * 2.399_963,
            );
            let p = [
                cx + rad * libm::cos(th) + 0.37,
                cy + rad * libm::sin(th) + 0.71,
            ];
            let n = m
                .pieces
                .iter()
                .filter(|(_, poly)| contains(poly, p))
                .count();
            assert_eq!(n, 1, "{p:?} in {n} pieces");
        }
        assert!(
            m.lines[0].contains(" hats") && m.lines[0].contains("mirrored hats"),
            "{}",
            m.lines[0]
        );
        // Whole hats: every side of every one cut, once; two woods swap
        // the mirrored ones.
        let m = make(&TileSet {
            fill: Fill::Whole,
            two_woods: true,
            edge: 15_000,
            ..hats
        })
        .unwrap();
        let cut = cuts(&m.sheets[0].1);
        assert!(cut.values().all(|&n| n == 1), "an edge cut twice");
        #[expect(clippy::cast_possible_truncation, reason = "a test")]
        let pt = |p: [f64; 2]| Point::new(libm::round(p[0]) as i32, libm::round(p[1]) as i32);
        for (kind, poly) in &m.pieces {
            assert!(matches!(kind, TileKind::Hat | TileKind::HatMirror));
            assert_eq!(poly.len(), 14, "whole");
            for i in 0..14 {
                let (a, b) = (pt(poly[i]), pt(poly[(i + 1) % 14]));
                assert!(
                    cut.contains_key(&(a.min(b), a.max(b))),
                    "a hat's side not cut"
                );
            }
        }
        assert!(m.pieces.len() > 20, "{}", m.pieces.len());
        assert!(
            m.lines
                .iter()
                .any(|l| l.contains("swap every mirrored hat")),
            "{:?}",
            m.lines
        );
    }

    #[test]
    fn a_spectre_panel_cuts_its_bent_sides_as_true_arcs() {
        let spectres = TileSet {
            tiling: Tiling::Spectres { curved: true },
            edge: 12_000,
            ..set()
        };
        let m = make(&spectres).unwrap();
        let d = &m.sheets[0].1;
        assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        // Two arcs a side, every one cut once (no two runs share an arc),
        // each whole one the bend's own radius, within the fitting's
        // rounding. (Where the border cuts an arc, its cut end lies on a
        // chord: the short arc left is fitted within the chords' 10 µm, but
        // its radius can be anything near; the border's own two half
        // circles are bigger.)
        let shared = d.paths.iter().find(|p| p.op == Op::Shared).unwrap();
        let radius = 12_000.0 / 4.0 / libm::sin(ll_gen::spectre::BEND.to_radians());
        let well_inside =
            |p: Point| libm::hypot(f64::from(p.x - 145_000), f64::from(p.y - 145_000)) < 130_000.0;
        let mut arcs: BTreeMap<(Point, Point), u32> = BTreeMap::new();
        for c in &shared.contours {
            let mut p = c.start;
            for s in &c.segs {
                let q = s.to();
                if let Seg::Arc { radius: r, .. } = s
                    && *r < 100_000
                {
                    if well_inside(p) && well_inside(q) {
                        assert!((f64::from(*r) - radius).abs() < 5.0, "{r} vs {radius}");
                    }
                    *arcs.entry((p.min(q), p.max(q))).or_default() += 1;
                }
                p = q;
            }
        }
        assert!(arcs.len() > 300, "{}", arcs.len());
        assert!(arcs.values().all(|&n| n == 1), "an arc cut twice");
        let (cx, cy) = (145_000.0, 145_000.0);
        for k in 0..500 {
            let (rad, th) = (
                131_000.0 * libm::sqrt(f64::from(k) / 500.0),
                f64::from(k) * 2.399_963,
            );
            let p = [
                cx + rad * libm::cos(th) + 0.37,
                cy + rad * libm::sin(th) + 0.71,
            ];
            let n = m
                .pieces
                .iter()
                .filter(|(_, poly)| contains(poly, p))
                .count();
            assert_eq!(n, 1, "{p:?} in {n} pieces");
        }
        assert!(
            m.lines[0].contains(" spectres")
                && m.lines[0].contains("turned spectres")
                && m.lines[0].contains("side 12 mm"),
            "{}",
            m.lines[0]
        );
        // Straight sides: lines only (bar the border); smaller spectres are
        // allowed than other tiles, down to 9 mm.
        let m = make(&TileSet {
            tiling: Tiling::Spectres { curved: false },
            edge: 9_000,
            ..set()
        })
        .unwrap();
        let shared = m.sheets[0]
            .1
            .paths
            .iter()
            .find(|p| p.op == Op::Shared)
            .unwrap();
        let bent = shared
            .contours
            .iter()
            .flat_map(|c| &c.segs)
            .filter(|s| matches!(s, Seg::Arc { .. }))
            .count();
        assert_eq!(bent, 2, "the border's two half circles");
        assert!(cuts(&m.sheets[0].1).values().all(|&n| n == 1));
        assert!(
            make(&TileSet {
                tiling: Tiling::Spectres { curved: true },
                edge: 8_000,
                ..set()
            })
            .is_err()
        );
    }

    #[test]
    fn what_cant_be_cut_is_refused() {
        assert!(
            make(&TileSet {
                edge: 10_000,
                ..set()
            })
            .is_err()
        );
        assert!(
            make(&TileSet {
                border: 2_000,
                ..set()
            })
            .is_err()
        );
        assert!(
            make(&TileSet {
                size: 400_000,
                ..set()
            })
            .is_err()
        );
    }
}
