//! `islamic`: Islamic star lace by the **Hankin method** (PLAN §4) on a
//! tiling, clipped to a round piece.
//!
//! From the midpoint of every polygon edge (or where the circle inside the
//! polygon touches it, if its edges are of several lengths) two rays leave at
//! the contact angle θ to the edge, one toward each end; the rays heading for
//! the same corner meet, giving a star in every polygon, and the lines of
//! neighbouring polygons cross where they start. The strap lines become
//! walls and the spaces between them holes, through the same arrangement and
//! face filter as the web and rosette families, so every wall is `wall` wide.
//!
//! Tilings: `square` (4.4.4.4, classic θ 67.5°: eight-point stars; 45° gives a plain diagonal lattice), `hex` (6.6.6, θ 60°) and
//! `octagon` (4.8.8, θ 67.5°: the eight-point stars), then the other
//! Archimedean tilings, every Laves tiling and five 2-uniform tilings (see
//! [`Tiling`]). A polygon is centred on the piece, so the pattern is too.

use crate::lace::{circle, round};
use crate::web::{HOLE_MIN, between};
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Solid ring between a window and the first cells, µm.
const HUB_RING: i32 = 6_000;
/// Flattening tolerance for arrangement input, µm.
const EPS_F: i32 = 5;

/// The base tiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiling {
    /// 4.4.4.4: squares.
    Square,
    /// 6.6.6: hexagons.
    Hex,
    /// 4.8.8: octagons and squares.
    Octagon,
    /// Cairo: pentagons (angles 120°, 120°, 90°, 120°, 90°), in pairs
    /// that form hexagons crossing at right angles.
    Cairo,
    /// 3.3.3.3.3.3: triangles.
    Triangle,
    /// 3.6.3.6: hexagons and triangles meeting at vertices (trihexagonal).
    Trihex,
    /// 4.6.12: dodecagons, hexagons and squares (truncated trihexagonal).
    Dodeca,
    /// 3.12.12: dodecagons and triangles (truncated hexagonal).
    DodecaTri,
    /// 3.4.6.4: hexagons, squares and triangles (rhombitrihexagonal).
    Rhombitri,
    /// 3.3.3.4.4: rows of squares between rows of triangles (elongated
    /// triangular).
    Elongated,
    /// Rhombille (Laves, 3.6.3.6's dual): 60° rhombi, three to a hexagon,
    /// the tumbling blocks.
    Rhombille,
    /// Deltoidal trihexagonal (Laves, 3.4.6.4's dual): kites.
    Deltoidal,
    /// Kisrhombille (Laves, 4.6.12's dual): 30-60-90 triangles.
    Kisrhombille,
    /// Triakis triangular (Laves, 3.12.12's dual): obtuse isosceles
    /// triangles.
    Triakis,
    /// 3.3.4.3.4: squares turned ±15° in a checkerboard, triangles between
    /// (snub square).
    SnubSquare,
    /// 3.3.3.3.6: hexagons, each ringed by triangles (snub hexagonal).
    SnubHex,
    /// Tetrakis square (Laves, 4.8.8's dual): right isosceles triangles,
    /// eight round each octagon's centre.
    Tetrakis,
    /// Prismatic pentagonal (Laves, 3.3.3.4.4's dual): house-shaped
    /// pentagons in rows.
    Prismatic,
    /// Floret pentagonal (Laves, 3.3.3.3.6's dual): pentagons, six to a
    /// flower round each hexagon's centre.
    Floret,
    /// [3⁶; 3⁴.6] (2-uniform): hexagons three edges apart in a field of
    /// triangles.
    HexTriangles,
    /// [3⁶; 3².4.3.4] (2-uniform): 3.4.6.4 with every hexagon split into
    /// six triangles.
    RhombitriSplit,
    /// [3.4.6.4; 4.6.12] (2-uniform): 3.4.6.4 with the hexagon, squares
    /// and triangles round every fourth hexagon merged into a dodecagon.
    DodecaRhombitri,
    /// [3³.4²; 4⁴] (2-uniform): two rows of squares to each row of
    /// triangles.
    ElongatedSquares,
    /// [3⁶; 3³.4²] (2-uniform): two rows of triangles to each row of
    /// squares.
    ElongatedTriangles,
}

impl Tiling {
    /// Parses a tiling name.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "square" => Self::Square,
            "hex" => Self::Hex,
            "octagon" => Self::Octagon,
            "cairo" => Self::Cairo,
            "triangle" | "3.3.3.3.3.3" => Self::Triangle,
            "trihex" | "3.6.3.6" => Self::Trihex,
            "dodeca" | "4.6.12" => Self::Dodeca,
            "dodeca-tri" | "3.12.12" => Self::DodecaTri,
            "rhombitri" | "3.4.6.4" => Self::Rhombitri,
            "elongated" | "3.3.3.4.4" => Self::Elongated,
            "rhombille" => Self::Rhombille,
            "deltoidal" => Self::Deltoidal,
            "kisrhombille" => Self::Kisrhombille,
            "triakis" => Self::Triakis,
            "snub-square" | "3.3.4.3.4" => Self::SnubSquare,
            "snub-hex" | "3.3.3.3.6" => Self::SnubHex,
            "tetrakis" => Self::Tetrakis,
            "prismatic" => Self::Prismatic,
            "floret" => Self::Floret,
            "hex-triangles" | "3^6;3^4.6" => Self::HexTriangles,
            "rhombitri-split" | "3^6;3^2.4.3.4" => Self::RhombitriSplit,
            "dodeca-rhombitri" | "3.4.6.4;4.6.12" => Self::DodecaRhombitri,
            "elongated-squares" | "3^3.4^2;4^4" => Self::ElongatedSquares,
            "elongated-triangles" | "3^6;3^3.4^2" => Self::ElongatedTriangles,
            _ => return None,
        })
    }

    /// Its name, one of [`Tiling::NAMES`].
    pub fn name(self) -> &'static str {
        let own = |n: &&str| Self::parse(n) == Some(self);
        Self::NAMES.into_iter().find(own).unwrap_or("square")
    }

    /// Every tiling's name, as `--tiling` takes it.
    pub const NAMES: [&'static str; 24] = [
        "square",
        "hex",
        "octagon",
        "cairo",
        "triangle",
        "trihex",
        "dodeca",
        "dodeca-tri",
        "rhombitri",
        "elongated",
        "rhombille",
        "deltoidal",
        "kisrhombille",
        "triakis",
        "snub-square",
        "snub-hex",
        "tetrakis",
        "prismatic",
        "floret",
        "hex-triangles",
        "rhombitri-split",
        "dodeca-rhombitri",
        "elongated-squares",
        "elongated-triangles",
    ];

    /// The default polygon edge relative to the octagon tiling's, in
    /// tenths, so the stars come out a similar size.
    pub const fn edge_tenths(self) -> i32 {
        match self {
            Self::Square
            | Self::Hex
            | Self::Octagon
            | Self::Rhombitri
            | Self::Deltoidal
            | Self::SnubSquare => 10,
            Self::SnubHex => 12,
            Self::Elongated => 14,
            Self::Cairo => 15,
            Self::Triangle => 20,
            Self::Trihex => 12,
            Self::Dodeca | Self::DodecaTri | Self::Triakis => 8,
            // Its stars cluster a dodecagon's span apart: a smaller edge
            // keeps clusters right out to the rim.
            Self::Kisrhombille => 6,
            Self::Rhombille => 14,
            Self::Tetrakis => 7,
            Self::Prismatic => 10,
            Self::Floret => 14,
            Self::HexTriangles => 10,
            Self::RhombitriSplit => 14,
            Self::DodecaRhombitri => 6,
            Self::ElongatedSquares => 12,
            Self::ElongatedTriangles => 16,
        }
    }

    /// Whether its tiles have edges of several lengths.
    const fn uneven(self) -> bool {
        matches!(
            self,
            Self::Deltoidal
                | Self::Kisrhombille
                | Self::Triakis
                | Self::Tetrakis
                | Self::Prismatic
                | Self::Floret
        )
    }

    /// The classic contact angle, millidegrees.
    pub const fn classic_mdeg(self) -> i32 {
        match self {
            Self::Square => 67_500,
            Self::Hex => 60_000,
            Self::Octagon => 67_500,
            Self::Cairo => 60_000,
            Self::Triangle | Self::Trihex | Self::Rhombille => 60_000,
            Self::Dodeca | Self::DodecaTri | Self::Rhombitri | Self::Elongated => 60_000,
            Self::SnubSquare | Self::SnubHex => 60_000,
            Self::HexTriangles | Self::RhombitriSplit | Self::DodecaRhombitri => 60_000,
            Self::ElongatedSquares | Self::ElongatedTriangles => 60_000,
            Self::Deltoidal | Self::Kisrhombille | Self::Triakis => 55_000,
            Self::Tetrakis | Self::Prismatic | Self::Floret => 55_000,
        }
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IslamicSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The tiling.
    pub tiling: Tiling,
    /// Polygon edge length.
    pub edge: i32,
    /// Contact angle θ, millidegrees (between 10° and 85°).
    pub angle_mdeg: i32,
    /// Wall (strap) width.
    pub wall: i32,
    /// Hole corner radius.
    pub corner: i32,
    /// Centre hole diameter (0 = none).
    pub centre_hole: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl IslamicSpec {
    /// A 160 mm eight-point star lace.
    pub fn star_160() -> Self {
        Self {
            diameter: 160_000,
            rim: 12_000,
            tiling: Tiling::Octagon,
            edge: 14_000,
            angle_mdeg: Tiling::Octagon.classic_mdeg(),
            wall: 2_500,
            corner: 1_000,
            centre_hole: 0,
            hang_hole: 4_000,
        }
    }
}

/// A convex polygon's vertices, counter-clockwise (angles increase).
type Poly = Vec<(f64, f64)>;

/// A regular polygon: centre, vertex count, circumradius, rotation (rad).
fn regular(c: (f64, f64), n: u32, r: f64, rot: f64) -> Poly {
    let tau = core::f64::consts::TAU;
    (0..n)
        .map(|k| {
            let a = rot + tau * f64::from(k) / f64::from(n);
            (c.0 + r * libm::cos(a), c.1 + r * libm::sin(a))
        })
        .collect()
}

/// The tiling's polygons whose circumcircle reaches inside radius `reach`.
fn polygons(t: Tiling, a: f64, reach: f64) -> Vec<Poly> {
    use core::f64::consts::{FRAC_PI_4, FRAC_PI_6, PI, SQRT_2};
    let mut out = Vec::new();
    let mut add = |p: Poly| {
        let n = f64::from(u32::try_from(p.len()).unwrap_or(1).max(1));
        let c = (
            p.iter().map(|v| v.0).sum::<f64>() / n,
            p.iter().map(|v| v.1).sum::<f64>() / n,
        );
        let r = p
            .iter()
            .map(|v| libm::hypot(v.0 - c.0, v.1 - c.1))
            .fold(0.0, f64::max);
        if libm::hypot(c.0, c.1) - r < reach {
            out.push(p);
        }
    };
    let k = round(reach / a) + 3;
    match t {
        Tiling::Square => {
            // Axis-aligned squares of side a, one centred on the origin.
            for i in -k..=k {
                for j in -k..=k {
                    add(regular(
                        (f64::from(i) * a, f64::from(j) * a),
                        4,
                        a / SQRT_2,
                        FRAC_PI_4,
                    ));
                }
            }
        }
        Tiling::Hex => {
            // Pointy-top hexagons of side a: centres √3·a apart in rows,
            // rows 1.5·a apart, odd rows shifted half a step.
            let w = 3.0_f64.sqrt() * a;
            for j in -k..=k {
                for i in -k..=k {
                    let x = f64::from(i) * w + if j % 2 == 0 { 0.0 } else { w / 2.0 };
                    add(regular((x, f64::from(j) * 1.5 * a), 6, a, FRAC_PI_6));
                }
            }
        }
        Tiling::Octagon => {
            // Octagons of side a with flat edges on the axes, on a square
            // grid of pitch s = a(1 + √2); squares of side a (vertices on the
            // axes) in the gaps.
            let s = a * (1.0 + SQRT_2);
            let r8 = a / (2.0 * libm::sin(PI / 8.0));
            for i in -k..=k {
                for j in -k..=k {
                    let (x, y) = (f64::from(i) * s, f64::from(j) * s);
                    add(regular((x, y), 8, r8, PI / 8.0));
                    add(regular((x + s / 2.0, y + s / 2.0), 4, a / SQRT_2, 0.0));
                }
            }
        }
        Tiling::Cairo => {
            for p in cairo(a, k) {
                add(p);
            }
        }
        Tiling::Triangle
        | Tiling::Trihex
        | Tiling::Dodeca
        | Tiling::DodecaTri
        | Tiling::Rhombitri
        | Tiling::SnubSquare
        | Tiling::SnubHex => {
            for p in archimedean(t, a, reach) {
                add(p);
            }
        }
        Tiling::Elongated => {
            // Rows of squares of side a, a square centred on the origin,
            // then a row of alternating triangles (height h = a√3/2); each
            // square row is shifted half a square from the one before, so
            // its corners land on the triangles' top corners.
            let h = a * 3.0_f64.sqrt() / 2.0;
            let rows = round(reach / (a + h)) + 2;
            let cols = round(reach / a) + 3;
            let ccw = |mut p: Poly| {
                let area: f64 = (0..p.len())
                    .map(|i| {
                        let (u, v) = (p[i], p[(i + 1) % p.len()]);
                        u.0 * v.1 - v.0 * u.1
                    })
                    .sum();
                if area < 0.0 {
                    p.reverse();
                }
                p
            };
            for k in -rows..=rows {
                let y = f64::from(k) * (a + h) - a / 2.0;
                let x0 = if k.rem_euclid(2) == 0 { -a / 2.0 } else { 0.0 };
                for i in -cols..=cols {
                    let x = x0 + f64::from(i) * a;
                    add(ccw(vec![(x, y), (x + a, y), (x + a, y + a), (x, y + a)]));
                    // The triangles between this square row and the next.
                    let (b, top) = (y + a, y + a + h);
                    add(ccw(vec![(x, b), (x + a, b), (x + a / 2.0, top)]));
                    add(ccw(vec![
                        (x + a / 2.0, top),
                        (x + a, b),
                        (x + 1.5 * a, top),
                    ]));
                }
            }
        }
        Tiling::Rhombille | Tiling::Deltoidal | Tiling::Kisrhombille | Tiling::Triakis => {
            let primal = match t {
                Tiling::Rhombille => Tiling::Trihex,
                Tiling::Deltoidal => Tiling::Rhombitri,
                Tiling::Kisrhombille => Tiling::Dodeca,
                _ => Tiling::DodecaTri,
            };
            for p in dual(&archimedean(primal, a, reach + 4.0 * a)) {
                add(p);
            }
        }
        Tiling::Tetrakis | Tiling::Prismatic => {
            let primal = if t == Tiling::Tetrakis {
                Tiling::Octagon
            } else {
                Tiling::Elongated
            };
            for p in dual(&polygons(primal, a, reach + 4.0 * a)) {
                add(p);
            }
        }
        Tiling::Floret => {
            for p in dual(&archimedean(Tiling::SnubHex, a, reach + 4.0 * a)) {
                add(p);
            }
        }
        Tiling::HexTriangles | Tiling::RhombitriSplit | Tiling::DodecaRhombitri => {
            for p in two_uniform(t, a, reach) {
                add(p);
            }
        }
        Tiling::ElongatedSquares | Tiling::ElongatedTriangles => {
            let pattern: &[bool] = if t == Tiling::ElongatedSquares {
                &[true, true, false]
            } else {
                &[true, false, false]
            };
            for p in rows(pattern, a, reach) {
                add(p);
            }
        }
    }
    out
}

/// Rows of squares and of triangles with edge `a`, bottom to top as
/// `pattern` lists them (`true` a row of squares, starting with the one
/// centred on the origin), repeated out past `reach`. Each row of
/// triangles (up and down in turn) sets the row above it half an edge on,
/// so its corners land on the triangles' top corners; a row of squares
/// sets the next one straight on.
fn rows(pattern: &[bool], a: f64, reach: f64) -> Vec<Poly> {
    let h = a * 3.0_f64.sqrt() / 2.0;
    let period: f64 = pattern.iter().map(|&s| if s { a } else { h }).sum();
    let tris = i32::try_from(pattern.iter().filter(|s| !**s).count()).unwrap_or(0);
    let reps = round(reach / period) + 2;
    let cols = round(reach / a) + 3;
    let mut out = Vec::new();
    for k in -reps..=reps {
        let mut y = f64::from(k) * period - a / 2.0;
        // Half an edge on for each row of triangles below.
        let mut x0 = if (k * tris).rem_euclid(2) == 0 {
            -a / 2.0
        } else {
            0.0
        };
        for &square in pattern {
            for i in -cols..=cols {
                let x = x0 + f64::from(i) * a;
                if square {
                    out.push(vec![(x, y), (x + a, y), (x + a, y + a), (x, y + a)]);
                } else {
                    let top = y + h;
                    out.push(vec![(x, y), (x + a, y), (x + a / 2.0, top)]);
                    out.push(vec![(x + a / 2.0, top), (x + a, y), (x + 1.5 * a, top)]);
                }
            }
            if square {
                y += a;
            } else {
                y += h;
                x0 += a / 2.0;
            }
        }
    }
    out
}

/// The 2-uniform tilings made from a triangular-lattice one by merging or
/// splitting polygons:
///
/// - [3⁶; 3⁴.6]: 3⁶, the six triangles round every lattice point whose
///   coordinates are both multiples of three merged into a hexagon, so the
///   hexagons sit three edges apart and never share a corner.
/// - [3⁶; 3².4.3.4]: 3.4.6.4 with every hexagon split into six triangles
///   meeting at its centre.
/// - [3.4.6.4; 4.6.12]: 3.4.6.4 with every fourth hexagon (both lattice
///   coordinates even) merged with its six squares and six triangles into
///   a dodecagon; the triangles that touch no dodecagon keep 3.4.6.4
///   corners.
fn two_uniform(t: Tiling, a: f64, reach: f64) -> Vec<Poly> {
    use core::f64::consts::PI;
    let s3 = libm::sqrt(3.0);
    let centroid = |p: &Poly| {
        #[expect(clippy::cast_precision_loss, reason = "a polygon's vertex count")]
        let n = p.len() as f64;
        (
            p.iter().map(|v| v.0).sum::<f64>() / n,
            p.iter().map(|v| v.1).sum::<f64>() / n,
        )
    };
    let near = |p: &Poly, c: (f64, f64), d: f64| {
        let m = centroid(p);
        libm::hypot(m.0 - c.0, m.1 - c.1) < d
    };
    match t {
        Tiling::HexTriangles => {
            let hexes: Vec<(f64, f64)> = tri_lattice_ij(a, reach + 4.0 * a)
                .into_iter()
                .filter(|&((i, j), _)| i.rem_euclid(3) == 0 && j.rem_euclid(3) == 0)
                .map(|(_, c)| c)
                .collect();
            let mut out: Vec<Poly> = archimedean(Tiling::Triangle, a, reach)
                .into_iter()
                .filter(|p| !hexes.iter().any(|&c| near(p, c, 0.8 * a)))
                .collect();
            out.extend(hexes.into_iter().map(|c| regular(c, 6, a, 0.0)));
            out
        }
        Tiling::RhombitriSplit => {
            let mut out = Vec::new();
            for p in archimedean(Tiling::Rhombitri, a, reach) {
                if p.len() == 6 {
                    let c = centroid(&p);
                    for k in 0..6 {
                        out.push(vec![c, p[k], p[(k + 1) % 6]]);
                    }
                } else {
                    out.push(p);
                }
            }
            out
        }
        _ => {
            // [3.4.6.4; 4.6.12]: the hexagons sit on a lattice of spacing
            // l = a(1 + √3), row j at height j·l√3/2 shifted j·l/2.
            let l = a * (1.0 + s3);
            let ps = archimedean(Tiling::Rhombitri, a, reach + 2.0 * l);
            let mut merged = Vec::new();
            for p in &ps {
                if p.len() != 6 {
                    continue;
                }
                let c = centroid(p);
                let j = round(c.1 / (l * s3 / 2.0));
                let i = round((c.0 - f64::from(j) * l / 2.0) / l);
                if i.rem_euclid(2) == 0 && j.rem_euclid(2) == 0 {
                    merged.push(c);
                }
            }
            // The squares sit l/2 from the hexagon's centre and the
            // triangles l/√3; the next hexagons l.
            let mut out: Vec<Poly> = ps
                .into_iter()
                .filter(|p| !merged.iter().any(|&c| near(p, c, 0.7 * l)))
                .collect();
            // The dodecagon's edges face the squares (0°, 60°, ...) and the
            // triangles between them.
            out.extend(
                merged
                    .into_iter()
                    .map(|c| regular(c, 12, a / (2.0 * libm::sin(PI / 12.0)), PI / 12.0)),
            );
            out
        }
    }
}

/// Points of the triangular lattice of spacing `l` within `reach` (plus a
/// cell) of the origin.
fn tri_lattice(l: f64, reach: f64) -> Vec<(f64, f64)> {
    tri_lattice_ij(l, reach)
        .into_iter()
        .map(|(_, c)| c)
        .collect()
}

/// [`tri_lattice`]'s points with their lattice coordinates (i, j): the
/// point i·e₁ + j·e₂, e₁ = (l, 0), e₂ = (l/2, l√3/2).
fn tri_lattice_ij(l: f64, reach: f64) -> Vec<((i32, i32), (f64, f64))> {
    let s3 = libm::sqrt(3.0);
    let k = round(reach / l) + 3;
    let mut out = Vec::new();
    // A row j is shifted j/2 cells, so i runs twice as far to cover the
    // disc's corners.
    for j in -k..=k {
        for i in -2 * k..=2 * k {
            let c = (
                f64::from(i) * l + f64::from(j) * l / 2.0,
                f64::from(j) * l * s3 / 2.0,
            );
            if libm::hypot(c.0, c.1) <= reach + 2.0 * l {
                out.push(((i, j), c));
            }
        }
    }
    out
}

/// The triangular-lattice Archimedean tilings with edge `a`, out past
/// `reach`. Polygons are regular, placed by their centres:
///
/// - 3⁶: up and down triangles on a lattice of spacing a.
/// - 3.6.3.6: hexagons (a vertex toward each neighbour) 2a apart, and the
///   triangle on each hexagon edge (shared by three hexagons, so deduped).
/// - 4.6.12: dodecagons a(3 + √3) apart (an edge toward each neighbour), a
///   square between each pair, a hexagon at each lattice triangle's centre.
/// - 3.12.12: dodecagons a(2 + √3) apart, edge to edge, a triangle in each
///   gap.
/// - 3.4.6.4: hexagons a(1 + √3) apart (an edge toward each neighbour), a
///   square between each pair, a triangle at each lattice triangle's
///   centre.
/// - 3.3.4.3.4: squares on a square lattice of spacing s = 2a·cos 15°
///   turned +15°, and at the cells' centres turned −15°, so neighbours
///   meet corner to corner (a corner of each at its centre's distance
///   a/√2, at 45° ± 15°: cos 15° = s/2a); a triangle on every square edge,
///   each sitting on two squares (deduped).
/// - 3.3.3.3.6: hexagons on a triangular lattice of spacing a√7 (one
///   hexagon and eight triangles a cell: 3√3/2 + 8·√3/4 = √3/2·7), their
///   edges facing 30° − arctan(√3/5) ≈ 10.89° off the lattice: a triangle
///   on every hexagon edge, and at each lattice triangle's centre a free
///   one whose corners are the three hexagons' nearest corners (cut there,
///   the tilt makes it exactly equilateral).
fn archimedean(t: Tiling, a: f64, reach: f64) -> Vec<Poly> {
    use core::f64::consts::PI;
    let s3 = libm::sqrt(3.0);
    let deg = |d: f64| d * PI / 180.0;
    let mut out = Vec::new();
    let mut centres_seen = Places::default();
    let mut push = |p: Poly, out: &mut Vec<Poly>| {
        #[expect(clippy::cast_precision_loss, reason = "a polygon's vertex count")]
        let n = p.len() as f64;
        let c = (
            p.iter().map(|v| v.0).sum::<f64>() / n,
            p.iter().map(|v| v.1).sum::<f64>() / n,
        );
        if centres_seen.number(c) == out.len() {
            out.push(p);
        }
    };
    // A lattice triangle's centres: up (c, c+e₁, c+e₂) and down (c, c+e₂,
    // c+e₂−e₁).
    let centres =
        |c: (f64, f64), l: f64| ((c.0 + l / 2.0, c.1 + l / (2.0 * s3)), (c.0, c.1 + l / s3));
    match t {
        Tiling::Triangle => {
            for c in tri_lattice(a, reach) {
                let (up, down) = centres(c, a);
                push(regular(up, 3, a / s3, deg(90.0)), &mut out);
                push(regular(down, 3, a / s3, deg(30.0)), &mut out);
            }
        }
        Tiling::Trihex => {
            for c in tri_lattice(2.0 * a, reach) {
                let h = regular(c, 6, a, 0.0);
                for k in 0..6 {
                    let (p, q) = (h[k], h[(k + 1) % 6]);
                    let apex = (p.0 + q.0 - c.0, p.1 + q.1 - c.1);
                    push(vec![p, apex, q], &mut out);
                }
                push(h, &mut out);
            }
        }
        Tiling::Dodeca | Tiling::Rhombitri => {
            let (l, n, r, rot) = if t == Tiling::Dodeca {
                (
                    a * (3.0 + s3),
                    12,
                    a / (2.0 * libm::sin(PI / 12.0)),
                    deg(15.0),
                )
            } else {
                (a * (1.0 + s3), 6, a, deg(30.0))
            };
            for c in tri_lattice(l, reach) {
                push(regular(c, n, r, rot), &mut out);
                for d in [0.0, 60.0, 120.0] {
                    let m = (
                        c.0 + l / 2.0 * libm::cos(deg(d)),
                        c.1 + l / 2.0 * libm::sin(deg(d)),
                    );
                    push(regular(m, 4, a / libm::sqrt(2.0), deg(d + 45.0)), &mut out);
                }
                let (up, down) = centres(c, l);
                if t == Tiling::Dodeca {
                    push(regular(up, 6, a, 0.0), &mut out);
                    push(regular(down, 6, a, 0.0), &mut out);
                } else {
                    push(regular(up, 3, a / s3, deg(90.0)), &mut out);
                    push(regular(down, 3, a / s3, deg(30.0)), &mut out);
                }
            }
        }
        Tiling::SnubSquare => {
            let s = 2.0 * a * libm::cos(deg(15.0));
            let k = round(reach / s) + 3;
            for i in -k..=k {
                for j in -k..=k {
                    let (x, y) = (f64::from(i) * s, f64::from(j) * s);
                    for (c, turn) in [((x, y), 15.0), ((x + s / 2.0, y + s / 2.0), -15.0)] {
                        if libm::hypot(c.0, c.1) > reach + 2.0 * s {
                            continue;
                        }
                        let sq = regular(c, 4, a / libm::sqrt(2.0), deg(45.0 + turn));
                        for e in 0..4 {
                            let (p, q) = (sq[e], sq[(e + 1) % 4]);
                            let m = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
                            let (dx, dy) = (m.0 - c.0, m.1 - c.1);
                            let l = libm::hypot(dx, dy);
                            let h = a * s3 / 2.0;
                            push(vec![p, (m.0 + dx / l * h, m.1 + dy / l * h), q], &mut out);
                        }
                        push(sq, &mut out);
                    }
                }
            }
        }
        Tiling::SnubHex => {
            let l = a * libm::sqrt(7.0);
            // A vertex 30° past the edge facing 30° − arctan(√3/5).
            let rot = deg(60.0) - libm::atan(s3 / 5.0);
            let hex = |c: (f64, f64)| regular(c, 6, a, rot);
            for c in tri_lattice(l, reach) {
                let h = hex(c);
                for e in 0..6 {
                    let (p, q) = (h[e], h[(e + 1) % 6]);
                    let m = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
                    let (dx, dy) = (m.0 - c.0, m.1 - c.1);
                    let d = libm::hypot(dx, dy);
                    let t = a * s3 / 2.0;
                    push(vec![p, (m.0 + dx / d * t, m.1 + dy / d * t), q], &mut out);
                }
                push(h, &mut out);
                // The free triangles: the three surrounding hexagons'
                // nearest corners.
                let (e1, e2) = ((l, 0.0), (l / 2.0, l * s3 / 2.0));
                let add2 = |p: (f64, f64), q: (f64, f64)| (p.0 + q.0, p.1 + q.1);
                let (up, down) = centres(c, l);
                for (cent, around) in [
                    (up, [c, add2(c, e1), add2(c, e2)]),
                    (
                        down,
                        [c, add2(c, e2), (c.0 + e2.0 - e1.0, c.1 + e2.1 - e1.1)],
                    ),
                ] {
                    let tri: Poly = around
                        .iter()
                        .map(|&hc| {
                            hex(hc)
                                .into_iter()
                                .min_by(|u, v| {
                                    libm::hypot(u.0 - cent.0, u.1 - cent.1)
                                        .total_cmp(&libm::hypot(v.0 - cent.0, v.1 - cent.1))
                                })
                                .unwrap_or(hc)
                        })
                        .collect();
                    push(tri, &mut out);
                }
            }
        }
        _ => {
            // 3.12.12.
            let l = a * (2.0 + s3);
            for c in tri_lattice(l, reach) {
                push(
                    regular(c, 12, a / (2.0 * libm::sin(PI / 12.0)), deg(15.0)),
                    &mut out,
                );
                let (up, down) = centres(c, l);
                push(regular(up, 3, a / s3, deg(30.0)), &mut out);
                push(regular(down, 3, a / s3, deg(90.0)), &mut out);
            }
        }
    }
    // Counter-clockwise, as hankin() expects.
    for p in &mut out {
        let area: f64 = (0..p.len())
            .map(|i| {
                let (u, v) = (p[i], p[(i + 1) % p.len()]);
                u.0 * v.1 - v.0 * u.1
            })
            .sum();
        if area < 0.0 {
            p.reverse();
        }
    }
    out
}

/// Places that were worked out in more than one way, each known by a number.
/// (Rounding them to a grid won't do to tell them: two results of one sum
/// can fall either side of the line between two of its points, and a tile
/// whose corners do goes missing.)
#[derive(Default)]
struct Places {
    /// The places in each square, [`Places::NEAR`] and a hundred times that
    /// across.
    squares: std::collections::BTreeMap<(i32, i32), Vec<usize>>,
    at: Vec<(f64, f64)>,
}

impl Places {
    /// How far apart two of one place may be, µm.
    const NEAR: f64 = 5.0;

    /// The number of the place at `p`, a new one if nothing's there yet.
    fn number(&mut self, p: (f64, f64)) -> usize {
        let square = |x: f64, y: f64| {
            let side = 100.0 * Self::NEAR;
            (round(libm::floor(x / side)), round(libm::floor(y / side)))
        };
        let near = |q: &(f64, f64)| libm::hypot(q.0 - p.0, q.1 - p.1) < Self::NEAR;
        let (from, to) = (
            square(p.0 - Self::NEAR, p.1 - Self::NEAR),
            square(p.0 + Self::NEAR, p.1 + Self::NEAR),
        );
        for x in from.0..=to.0 {
            for y in from.1..=to.1 {
                let here = self.squares.get(&(x, y)).into_iter().flatten();
                if let Some(k) = here.copied().find(|k| near(&self.at[*k])) {
                    return k;
                }
            }
        }
        self.at.push(p);
        let k = self.at.len() - 1;
        self.squares.entry(square(p.0, p.1)).or_default().push(k);
        k
    }
}

/// The polygons round a vertex: each one's centre and interior angle.
type Ring = Vec<((f64, f64), f64)>;

/// The dual of a tiling of regular polygons: a face for each vertex the
/// polygons go all the way round, its corners the polygons' centres in
/// turn (the Laves tilings from the Archimedean).
fn dual(polys: &[Poly]) -> Vec<Poly> {
    let mut corners = Places::default();
    let mut at: Vec<Ring> = Vec::new();
    for p in polys {
        #[expect(clippy::cast_precision_loss, reason = "a polygon's vertex count")]
        let n = p.len() as f64;
        let c = (
            p.iter().map(|v| v.0).sum::<f64>() / n,
            p.iter().map(|v| v.1).sum::<f64>() / n,
        );
        // The interior angle at each vertex, to tell a full ring.
        let inner = core::f64::consts::PI * (n - 2.0) / n;
        for v in p {
            let k = corners.number(*v);
            if k == at.len() {
                at.push(Vec::new());
            }
            at[k].push((c, inner));
        }
    }
    let mut out = Vec::new();
    for (v, ring) in corners.at.into_iter().zip(at) {
        let full: f64 = ring.iter().map(|r| r.1).sum();
        if (full - core::f64::consts::TAU).abs() > 1e-6 {
            continue;
        }
        let mut cs: Vec<(f64, f64)> = ring.into_iter().map(|r| r.0).collect();
        cs.sort_by(|p, q| {
            libm::atan2(p.1 - v.1, p.0 - v.0).total_cmp(&libm::atan2(q.1 - v.1, q.0 - v.0))
        });
        out.push(cs);
    }
    out
}

/// The Cairo tiling with long edges `a`, cells `-k..=k` each way.
///
/// The four-way corners sit on a square lattice of pitch q = √3·a. Each
/// lattice cell holds one short edge b = (√3 − 1)·a through its centre,
/// horizontal where i + j is even and vertical where it's odd, whose ends
/// join the cell's two nearer corners. Each short edge borders two
/// pentagons, closed by the end of the neighbouring cell's short edge.
/// With these lengths the angles are 120°, 120°, 90°, 120°, 90°.
fn cairo(a: f64, k: i32) -> Vec<Poly> {
    let q = 3.0_f64.sqrt() * a;
    let hb = (3.0_f64.sqrt() - 1.0) * a / 2.0;
    let mut out = Vec::new();
    for i in -k..=k {
        for j in -k..=k {
            let (x0, y0) = (f64::from(i) * q - q / 2.0, f64::from(j) * q - q / 2.0);
            let (x1, y1) = (x0 + q, y0 + q);
            let (xc, yc) = (x0 + q / 2.0, y0 + q / 2.0);
            if (i + j).rem_euclid(2) == 0 {
                // Horizontal short edge L–R; the cells above and below are
                // vertical, their nearer ends B (above) and T (below).
                let (l, r) = ((xc - hb, yc), (xc + hb, yc));
                out.push(vec![(x0, y1), l, r, (x1, y1), (xc, y1 + q / 2.0 - hb)]);
                out.push(vec![(x1, y0), r, l, (x0, y0), (xc, y0 - q / 2.0 + hb)]);
            } else {
                // Vertical short edge B–T; the cells left and right are
                // horizontal.
                let (b, t) = ((xc, yc - hb), (xc, yc + hb));
                out.push(vec![b, (x1, y0), (x1 + q / 2.0 - hb, yc), (x1, y1), t]);
                out.push(vec![t, (x0, y1), (x0 - q / 2.0 + hb, yc), (x0, y0), b]);
            }
        }
    }
    // Counter-clockwise, as hankin() expects.
    for p in &mut out {
        let area: f64 = (0..p.len())
            .map(|i| {
                let (u, v) = (p[i], p[(i + 1) % p.len()]);
                u.0 * v.1 - v.0 * u.1
            })
            .sum();
        if area < 0.0 {
            p.reverse();
        }
    }
    out
}

/// A strap segment, µm.
type Strap = ((f64, f64), (f64, f64));

/// Where the straps start on each edge of a tile, the edge from corner `k`
/// on: its middle, or in a tile with edges of several lengths where the
/// circle inside it touches it, so that two straps leaving for a corner are
/// as far from it, and always meet. (From the middles they'd run past each
/// other, some of them right out of the tile.) The dual of a tiling of
/// regular polygons has such a circle in every tile, round the corner it's
/// the tile of; and as its edges cross the polygons' in the middle, the
/// tiles either side have it touch at the same place.
fn starts(p: &Poly, inscribed: bool) -> Poly {
    let n = p.len();
    let double: f64 = (0..n)
        .map(|k| p[k].0 * p[(k + 1) % n].1 - p[(k + 1) % n].0 * p[k].1)
        .sum();
    let long = |k: usize| {
        let (a, b) = (p[k % n], p[(k + 1) % n]);
        libm::hypot(b.0 - a.0, b.1 - a.1)
    };
    let radius = double.abs() / (0..n).map(long).sum::<f64>();
    (0..n)
        .map(|k| {
            let (a, b) = (p[k], p[(k + 1) % n]);
            let part = if inscribed {
                let (before, l) = (p[(k + n - 1) % n], long(k));
                let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
                let w = long(k + n - 1);
                let (wx, wy) = ((before.0 - a.0) / w, (before.1 - a.1) / w);
                // tan(α/2) = sin α / (1 + cos α), α the corner's angle.
                let half = (ux * wy - uy * wx).abs() / (1.0 + ux * wx + uy * wy);
                radius / half / l
            } else {
                0.5
            };
            (a.0 + part * (b.0 - a.0), a.1 + part * (b.1 - a.1))
        })
        .collect()
}

/// The Hankin strap segments of one polygon at contact angle `theta`, from
/// their `starts` on its edges.
fn hankin(p: &Poly, starts: &Poly, theta: f64, out: &mut Vec<Strap>) {
    let n = p.len();
    let v = |k: usize| p[k % n];
    let rot = |d: (f64, f64), a: f64| {
        let (s, c) = (libm::sin(a), libm::cos(a));
        (d.0 * c - d.1 * s, d.0 * s + d.1 * c)
    };
    let unit = |d: (f64, f64)| {
        let l = libm::hypot(d.0, d.1);
        (d.0 / l, d.1 / l)
    };
    for k in 0..n {
        // Edges k (v_k → v_k+1) and k+1 (v_k+1 → v_k+2) share corner v_k+1.
        let (a0, a1, a2) = (v(k), v(k + 1), v(k + 2));
        let (m0, m1) = (starts[k], starts[(k + 1) % n]);
        // Vertices run counter-clockwise (angles increase): inward is to the
        // left of each edge's direction.
        let u = rot(unit((a1.0 - a0.0, a1.1 - a0.1)), theta);
        let w = rot(unit((a1.0 - a2.0, a1.1 - a2.1)), -theta);
        // m0 + t·u = m1 + s·w.
        let det = u.0 * (-w.1) - u.1 * (-w.0);
        if det.abs() < 1e-9 {
            // Collinear rays (squares at 45°): the strap runs straight from
            // edge to edge.
            out.push((m0, m1));
            continue;
        }
        let (dx, dy) = (m1.0 - m0.0, m1.1 - m0.1);
        let t = (dx * (-w.1) - dy * (-w.0)) / det;
        let q = (m0.0 + t * u.0, m0.1 + t * u.1);
        out.push((m0, q));
        out.push((q, m1));
    }
}

/// The lace's holes: (round holes, opened cells).
pub fn islamic(
    spec: &IslamicSpec,
    min_gap: i32,
    tol: i32,
) -> Result<(Vec<Contour>, Opened), OpError> {
    let r_out = spec.diameter / 2 - spec.rim;
    let theta =
        f64::from(spec.angle_mdeg.clamp(10_000, 85_000)) / 1000.0 * core::f64::consts::PI / 180.0;
    let mut segs = Vec::new();
    for p in polygons(
        spec.tiling,
        f64::from(spec.edge.max(1_000)),
        f64::from(r_out),
    ) {
        hankin(&p, &starts(&p, spec.tiling.uneven()), theta, &mut segs);
    }
    // Each strap segment once (neighbours share its ends, not segments);
    // straps far outside the rim circle are dropped.
    let lim = f64::from(r_out) + f64::from(spec.edge);
    let mut paths = Vec::new();
    let ring = |source: u32, r: i32, paths: &mut Vec<Path>| {
        let mut pts = flatten(&circle(0, 0, 2 * r, true), EPS_F);
        pts.dedup();
        paths.push(Path {
            source,
            points: pts,
            closed: true,
        });
    };
    ring(0, r_out, &mut paths);
    // With a window, a hub circle 6 mm outside it bounds the cells, so the
    // cells next to the window keep a full wall to it. It has to cross a
    // strap, or it would fall out: within a star that's open wider than
    // that, the star is the window.
    let hub = f64::from(spec.centre_hole / 2 + HUB_RING);
    let crosses = |(a, b): &((f64, f64), (f64, f64))| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = -(a.0 * dx + a.1 * dy) / (dx * dx + dy * dy).max(1.0);
        let t = t.clamp(0.0, 1.0);
        libm::hypot(a.0 + t * dx, a.1 + t * dy) < hub
            && libm::hypot(a.0, a.1).max(libm::hypot(b.0, b.1)) > hub
    };
    let window = spec.centre_hole > 0 && segs.iter().any(crosses);
    let r_in = if window {
        spec.centre_hole / 2 + HUB_RING
    } else {
        0
    };
    if r_in > 0 {
        ring(u32::MAX, r_in, &mut paths);
    }
    let pt = |p: (f64, f64)| Point::new(round(p.0), round(p.1));
    let mut seen = std::collections::BTreeSet::new();
    for (k, (a, b)) in segs.into_iter().enumerate() {
        if libm::hypot(a.0, a.1).min(libm::hypot(b.0, b.1)) > lim {
            continue;
        }
        let (pa, pb) = (pt(a), pt(b));
        if pa == pb
            || !seen.insert(if (pa.x, pa.y) < (pb.x, pb.y) {
                (pa, pb)
            } else {
                (pb, pa)
            })
        {
            continue;
        }
        paths.push(Path {
            source: 1 + u32::try_from(k).unwrap_or(0),
            points: vec![pa, pb],
            closed: false,
        });
    }
    let all = faces(&node(&paths));
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| between(f, r_in, r_out))
        .collect();
    let opened = open_faces(&cells, spec.wall, spec.corner, min_gap, HOLE_MIN, tol)?;
    let mut round_holes = Vec::new();
    if window {
        round_holes.push(circle(0, 0, spec.centre_hole, false));
    }
    if spec.hang_hole > 0 {
        round_holes.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    Ok((round_holes, opened))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn check(spec: &IslamicSpec) -> usize {
        let (round, opened) = islamic(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        let m = boolean(&m, &opened.holes, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty(), "{:?} falls apart", spec.tiling);
        assert!(
            min_width(&m, 2_000, 10).unwrap().is_empty(),
            "{:?} thin",
            spec.tiling
        );
        assert!(
            min_gap(&m, 2_500, 10).unwrap().is_empty(),
            "{:?} narrow",
            spec.tiling
        );
        opened.holes.len()
    }

    #[test]
    fn the_new_tilings_cut_clean_and_reach_the_rim_all_round() {
        for name in [
            "triangle",
            "trihex",
            "dodeca",
            "dodeca-tri",
            "rhombitri",
            "elongated",
            "rhombille",
            "deltoidal",
            "kisrhombille",
            "triakis",
            "snub-square",
            "snub-hex",
            "tetrakis",
            "prismatic",
            "floret",
            "hex-triangles",
            "rhombitri-split",
            "dodeca-rhombitri",
            "elongated-squares",
            "elongated-triangles",
        ] {
            let tiling = Tiling::parse(name).unwrap();
            let spec = IslamicSpec {
                diameter: 200_000,
                rim: 15_000,
                tiling,
                edge: 17_500 * tiling.edge_tenths() / 10,
                angle_mdeg: tiling.classic_mdeg(),
                ..IslamicSpec::star_160()
            };
            assert!(check(&spec) > 15, "{name}: too few cells");
            // Cells right out to the rim in every direction: in each of 12
            // sectors, a hole beyond 70% of the rim's radius (a cell the rim
            // cuts once went missing, leaving solid patches).
            let (_, opened) = islamic(&spec, 2_500, 10).unwrap();
            let mut sectors = [false; 12];
            for h in &opened.holes {
                let r = &h[0];
                #[expect(clippy::cast_precision_loss, reason = "a test's centre")]
                let n = r.len() as f64;
                let x = r.iter().map(|q| f64::from(q.x)).sum::<f64>() / n;
                let y = r.iter().map(|q| f64::from(q.y)).sum::<f64>() / n;
                if libm::hypot(x, y) > 0.7 * 85_000.0 {
                    let a = libm::atan2(y, x).rem_euclid(core::f64::consts::TAU);
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a sector index"
                    )]
                    let k = ((a / core::f64::consts::TAU * 12.0) as usize).min(11);
                    sectors[k] = true;
                }
            }
            assert!(
                sectors.iter().all(|&s| s),
                "{name}: a sector without cells at the rim: {sectors:?}"
            );
        }
    }

    #[test]
    fn the_snub_tilings_cover_the_plane_once_with_regular_polygons() {
        let inside = |p: (f64, f64), poly: &Poly| {
            let mut c = false;
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
                {
                    c = !c;
                }
            }
            c
        };
        for (t, sides) in [(Tiling::SnubSquare, [3, 4]), (Tiling::SnubHex, [3, 6])] {
            let a = 10_000.0;
            let polys = polygons(t, a, 60_000.0);
            for p in &polys {
                assert!(sides.contains(&p.len()), "{t:?}: a {}-gon", p.len());
                for i in 0..p.len() {
                    let (u, v) = (p[i], p[(i + 1) % p.len()]);
                    let e = libm::hypot(v.0 - u.0, v.1 - u.1);
                    assert!((e - a).abs() < 1e-6, "{t:?}: an edge of {e}");
                }
            }
            // Every probe point within 40 mm lies in exactly one polygon.
            for k in 0..997 {
                let r = 40_000.0 * libm::sqrt(f64::from(k) / 997.0);
                let ang = f64::from(k) * 2.399_963;
                let p = (r * libm::cos(ang) + 0.37, r * libm::sin(ang) + 0.71);
                let n = polys.iter().filter(|q| inside(p, q)).count();
                assert_eq!(n, 1, "{t:?}: {p:?} lies in {n} polygons");
            }
            // The vertex figures: three triangles and two squares, or four
            // triangles and a hexagon, round every vertex (vertices grouped
            // within 1 µm: the same corner, reached from two polygons).
            let mut verts: Vec<((f64, f64), Vec<usize>)> = Vec::new();
            for p in &polys {
                for &v in p {
                    if libm::hypot(v.0, v.1) >= 50_000.0 {
                        continue;
                    }
                    match verts
                        .iter_mut()
                        .find(|(u, _)| libm::hypot(u.0 - v.0, u.1 - v.1) < 1.0)
                    {
                        Some((_, f)) => f.push(p.len()),
                        None => verts.push((v, vec![p.len()])),
                    }
                }
            }
            let want: Vec<usize> = if t == Tiling::SnubSquare {
                vec![3, 3, 3, 4, 4]
            } else {
                vec![3, 3, 3, 3, 6]
            };
            // Checked well inside, where every polygon round a vertex was
            // collected.
            for (v, mut figure) in verts
                .into_iter()
                .filter(|(v, _)| libm::hypot(v.0, v.1) < 25_000.0)
            {
                figure.sort_unstable();
                assert_eq!(figure, want, "{t:?}: the vertex at {v:?}");
            }
        }
    }

    /// Whether `p` lies inside the polygon `poly` (even-odd).
    fn inside(p: (f64, f64), poly: &Poly) -> bool {
        let mut c = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                c = !c;
            }
        }
        c
    }

    /// The tiling's polygons within `r` of the centre cover every probe
    /// point once, counter-clockwise, and its vertex figures (the sorted
    /// side counts round each vertex within 25 mm) are exactly `figures`.
    fn covers_once_with(t: Tiling, a: f64, figures: Option<&[&[usize]]>) {
        let polys = polygons(t, a, 60_000.0);
        for p in &polys {
            let area2: f64 = (0..p.len())
                .map(|k| p[k].0 * p[(k + 1) % p.len()].1 - p[(k + 1) % p.len()].0 * p[k].1)
                .sum();
            assert!(area2 > 0.0, "{t:?}: a clockwise polygon");
        }
        for k in 0..997 {
            let r = 40_000.0 * libm::sqrt(f64::from(k) / 997.0);
            let ang = f64::from(k) * 2.399_963;
            let p = (r * libm::cos(ang) + 0.37, r * libm::sin(ang) + 0.71);
            let n = polys.iter().filter(|q| inside(p, q)).count();
            assert_eq!(n, 1, "{t:?}: {p:?} lies in {n} polygons");
        }
        let Some(figures) = figures else { return };
        for p in &polys {
            for i in 0..p.len() {
                let (u, v) = (p[i], p[(i + 1) % p.len()]);
                let e = libm::hypot(v.0 - u.0, v.1 - u.1);
                assert!((e - a).abs() < 1e-6, "{t:?}: an edge of {e}");
            }
        }
        let mut verts: Vec<((f64, f64), Vec<usize>)> = Vec::new();
        for p in &polys {
            for &v in p {
                if libm::hypot(v.0, v.1) >= 50_000.0 {
                    continue;
                }
                match verts
                    .iter_mut()
                    .find(|(u, _)| libm::hypot(u.0 - v.0, u.1 - v.1) < 1.0)
                {
                    Some((_, f)) => f.push(p.len()),
                    None => verts.push((v, vec![p.len()])),
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for (v, mut figure) in verts
            .into_iter()
            .filter(|(v, _)| libm::hypot(v.0, v.1) < 25_000.0)
        {
            figure.sort_unstable();
            assert!(
                figures.contains(&figure.as_slice()),
                "{t:?}: the vertex at {v:?} is {figure:?}"
            );
            seen.insert(figure);
        }
        assert_eq!(seen.len(), figures.len(), "{t:?}: only {seen:?}");
    }

    #[test]
    fn the_two_uniform_tilings_have_their_two_vertex_figures() {
        let a = 7_000.0;
        let cases: [(Tiling, &[&[usize]]); 5] = [
            (
                Tiling::HexTriangles,
                &[&[3, 3, 3, 3, 3, 3], &[3, 3, 3, 3, 6]],
            ),
            (
                Tiling::RhombitriSplit,
                &[&[3, 3, 3, 3, 3, 3], &[3, 3, 3, 4, 4]],
            ),
            (Tiling::DodecaRhombitri, &[&[3, 4, 4, 6], &[4, 6, 12]]),
            (Tiling::ElongatedSquares, &[&[3, 3, 3, 4, 4], &[4, 4, 4, 4]]),
            (
                Tiling::ElongatedTriangles,
                &[&[3, 3, 3, 3, 3, 3], &[3, 3, 3, 4, 4]],
            ),
        ];
        for (t, figures) in cases {
            covers_once_with(t, a, Some(figures));
        }
        // [3⁶; 3².4.3.4]'s corners are 3.3.4.3.4, not 3.3.3.4.4: two
        // squares that share a corner share nothing else.
        let squares: Vec<Poly> = polygons(Tiling::RhombitriSplit, a, 30_000.0)
            .into_iter()
            .filter(|p| p.len() == 4)
            .collect();
        let mut pairs = 0;
        for (i, p) in squares.iter().enumerate() {
            for q in &squares[i + 1..] {
                let shared = p
                    .iter()
                    .filter(|u| q.iter().any(|v| libm::hypot(u.0 - v.0, u.1 - v.1) < 1.0))
                    .count();
                assert!(shared <= 1, "two squares share an edge");
                pairs += shared;
            }
        }
        assert!(pairs > 20, "{pairs} squares meet at corners");
        // The new Laves tilings cover the plane once too.
        for t in [Tiling::Tetrakis, Tiling::Prismatic, Tiling::Floret] {
            covers_once_with(t, a, None);
        }
    }

    #[test]
    fn every_tiling_cuts_one_clean_sheet() {
        for t in [Tiling::Square, Tiling::Hex, Tiling::Octagon, Tiling::Cairo] {
            let s = IslamicSpec {
                tiling: t,
                angle_mdeg: t.classic_mdeg(),
                ..IslamicSpec::star_160()
            };
            let n = check(&s);
            assert!(n > 20, "{t:?}: {n} holes");
        }
    }

    #[test]
    fn cairo_pentagons_have_the_classic_angles_and_tile() {
        let a = 10_000.0;
        let ps = cairo(a, 2);
        let q = 3.0_f64.sqrt() * a;
        assert_eq!(ps.len(), 2 * 5 * 5);
        let mut corners: Vec<(f64, f64)> = Vec::new();
        for p in &ps {
            assert_eq!(p.len(), 5);
            let mut angles: Vec<i64> = (0..5)
                .map(|k| {
                    let (u, v, w) = (p[(k + 4) % 5], p[k], p[(k + 1) % 5]);
                    let (d1, d2) = ((u.0 - v.0, u.1 - v.1), (w.0 - v.0, w.1 - v.1));
                    let c = (d1.0 * d2.0 + d1.1 * d2.1)
                        / (libm::hypot(d1.0, d1.1) * libm::hypot(d2.0, d2.1));
                    round(libm::acos(c).to_degrees()).into()
                })
                .collect();
            angles.sort_unstable();
            assert_eq!(angles, [90, 90, 120, 120, 120], "{p:?}");
            // Counter-clockwise, half a lattice cell each.
            let area2: f64 = (0..5)
                .map(|k| p[k].0 * p[(k + 1) % 5].1 - p[(k + 1) % 5].0 * p[k].1)
                .sum();
            assert!((area2 / 2.0 - q * q / 2.0).abs() < 1.0, "{area2}");
            corners.extend(p.iter().copied());
        }
        // No two pentagons are the same (each short edge has one on each side).
        let key = |p: &Poly| {
            let n = 5.0;
            (
                round(p.iter().map(|v| v.0).sum::<f64>() / n),
                round(p.iter().map(|v| v.1).sum::<f64>() / n),
            )
        };
        let mut keys: Vec<_> = ps.iter().map(key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ps.len());
        assert!(!corners.is_empty());
    }

    #[test]
    fn a_window_keeps_its_hub_wall() {
        let s = IslamicSpec {
            centre_hole: 60_000,
            ..IslamicSpec::star_160()
        };
        let n = check(&s);
        assert!(n > 10, "{n} holes around the window");
    }

    /// How much of a disc `spec` opens, mm².
    fn open(spec: &IslamicSpec) -> i64 {
        let (_, opened) = islamic(spec, 2_500, 10).unwrap();
        ll_core::ops::total_area2(&opened.holes) / 2_000_000
    }

    #[test]
    fn no_tile_goes_missing_at_a_round_size() {
        // Corners found by rounding them to 10 µm were lost where they fell
        // halfway, as on edges of a whole or half hundredth of a millimetre.
        for (name, edges) in [
            ("rhombille", [19_602, 19_605, 19_610]),
            ("deltoidal", [17_303, 17_305, 17_310]),
            ("kisrhombille", [8_403, 8_405, 8_410]),
            ("triakis", [11_203, 11_205, 11_210]),
            ("tetrakis", [9_803, 9_805, 9_810]),
            ("prismatic", [14_003, 14_005, 14_010]),
            ("floret", [19_603, 19_605, 19_610]),
        ] {
            let areas = edges.map(|edge| {
                open(&IslamicSpec {
                    diameter: 220_000,
                    rim: 18_000,
                    tiling: Tiling::parse(name).unwrap(),
                    edge,
                    angle_mdeg: Tiling::parse(name).unwrap().classic_mdeg(),
                    ..IslamicSpec::star_160()
                })
            });
            let most = areas.iter().max().unwrap() - areas.iter().min().unwrap();
            assert!(most < 60, "{name}: {areas:?} mm² open");
        }
    }

    #[test]
    fn straps_stay_in_their_tile_at_every_angle() {
        for name in Tiling::NAMES {
            let tiling = Tiling::parse(name).unwrap();
            let tiles = polygons(tiling, 10_000.0, 30_000.0);
            for mdeg in [40_000, 55_000, tiling.classic_mdeg(), 70_000] {
                let theta = f64::from(mdeg).to_radians() / 1_000.0;
                for p in &tiles {
                    let from = starts(p, tiling.uneven());
                    let mut segs = Vec::new();
                    hankin(p, &from, theta, &mut segs);
                    // Inside, on the left of every edge.
                    let n = p.len();
                    for q in segs.iter().flat_map(|s| [s.0, s.1]) {
                        let out = (0..n).any(|k| {
                            let (a, b) = (p[k], p[(k + 1) % n]);
                            let l = libm::hypot(b.0 - a.0, b.1 - a.1);
                            let cross = (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
                            cross / l < -1.0
                        });
                        assert!(!out, "{name} at {mdeg}: {q:?} outside {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_star_open_wider_than_the_window_is_the_window() {
        let mut swallowed = 0;
        for name in Tiling::NAMES {
            let tiling = Tiling::parse(name).unwrap();
            for hole in [6_000, 14_000, 24_000] {
                let spec = IslamicSpec {
                    diameter: 240_000,
                    rim: 18_000,
                    tiling,
                    edge: 22_000 * tiling.edge_tenths() / 10,
                    centre_hole: hole,
                    hang_hole: 0,
                    ..IslamicSpec::star_160()
                };
                check(&spec);
                let (round, _) = islamic(&spec, 2_500, 10).unwrap();
                swallowed += usize::from(round.is_empty());
            }
        }
        assert!((3..40).contains(&swallowed), "{swallowed} of 72");
    }

    #[test]
    fn deterministic_and_the_angle_matters() {
        let s = IslamicSpec::star_160();
        assert_eq!(
            islamic(&s, 2_500, 10).unwrap(),
            islamic(&s, 2_500, 10).unwrap()
        );
        let other = IslamicSpec {
            angle_mdeg: 55_000,
            ..s
        };
        assert_ne!(
            islamic(&s, 2_500, 10).unwrap(),
            islamic(&other, 2_500, 10).unwrap()
        );
    }
}
