//! Filament estimates without slicing (PLAN §9.2, "Estimates without
//! slicing"): grams and metres of filament for a printed part.
//!
//! `grams = (shells + infill × interior) × density`. The shells are the
//! part's walls (its vertical faces × the wall loops' width) and its skins
//! (its horizontal faces × the top or bottom layers' depth), capped at the
//! part's volume; the interior is what's left. Labelled an estimate: Bambu
//! Studio's slice is authoritative.
//!
//! [`plate_time`] estimates the print time the same way (PLAN §9.2's
//! perimeter-based time): every wall segment, every layer, each loop
//! timed with trapezoidal acceleration; skin and infill as lines of the
//! part's typical width; a fixed cost per layer change and per plate.

use ll_mesh::solid::Solid;

use crate::printer::Filament;

/// A print process (PLAN §9.2's structural preset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    /// Wall loops.
    pub walls: u32,
    /// Line width, µm.
    pub line: i32,
    /// Skin depth top and bottom, µm.
    pub skin: i32,
    /// Sparse infill, per mille.
    pub infill: u32,
}

/// 0.20 mm layers, 2 walls of 0.42 mm, 5 top and bottom layers (1 mm),
/// 15% infill: Bambu Studio's standard profile for a 0.4 mm nozzle.
pub const STRUCTURAL: Process = Process {
    walls: 2,
    line: 420,
    skin: 1_000,
    infill: 150,
};

/// Cross-section of 1.75 mm filament, mm² (π × 0.875²).
const FILAMENT_AREA_MM2: f64 = 2.405;

/// A filament estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// Grams.
    pub grams: f64,
    /// Metres of 1.75 mm filament.
    pub metres: f64,
}

/// The filament for `count` copies of `solid` printed with `process` in
/// `filament`.
#[must_use]
pub fn filament(solid: &Solid, count: u32, process: Process, filament: &Filament) -> Estimate {
    let (mut vertical, mut horizontal) = (0.0f64, 0.0f64);
    for t in &solid.triangles {
        let p = t.map(|i| solid.vertices[i as usize].map(f64::from));
        let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
        let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        // Twice the area, split into its horizontal and vertical parts.
        horizontal += n[2].abs() / 2.0;
        vertical += libm::hypot(n[0], n[1]) / 2.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "µm³, far within f64's 2^53")]
    let volume = (solid.volume6() as f64 / 6.0).max(0.0);
    // Each skin is counted from both its faces' areas: the top and bottom
    // each take `skin` deep. Walls: loops × line width.
    let shell = (vertical * f64::from(process.walls) * f64::from(process.line)
        + horizontal * f64::from(process.skin))
    .min(volume);
    let used = shell + (volume - shell) * f64::from(process.infill) / 1_000.0;
    let mm3 = used / 1e9 * f64::from(count);
    let grams = mm3 / 1_000.0 * f64::from(filament.density) / 1_000.0;
    Estimate {
        grams,
        metres: mm3 / FILAMENT_AREA_MM2 / 1_000.0,
    }
}

/// Filament totals per line and colour, in the order each was first
/// used (PLAN §9.2: the estimate is broken down per filament).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally(pub Vec<(Filament, Estimate)>);

impl Tally {
    /// Adds `e` of `f`.
    pub fn add(&mut self, f: Filament, e: Estimate) {
        if let Some((_, t)) = self.0.iter_mut().find(|(g, _)| g.name == f.name) {
            t.grams += e.grams;
            t.metres += e.metres;
        } else {
            self.0.push((f, e));
        }
    }
}

/// The price per kg that applies to `name`: the entry whose key is the
/// longest prefix of it, so "Bambu PLA Basic" prices every colour of the
/// line and "Bambu PLA Basic Black" just that one.
#[must_use]
pub fn price_for(prices: &[(String, f64)], name: &str) -> Option<f64> {
    prices
        .iter()
        .filter(|(k, _)| name.starts_with(k.as_str()))
        .max_by_key(|(k, _)| k.len())
        .map(|&(_, p)| p)
}

/// Parses prices per kg: `line=price` entries separated by `;` or new
/// lines, e.g. `Bambu PLA Basic=19.99; Bambu PETG HF=21.5`. No currency:
/// the cost comes out in whatever the prices are in.
///
/// # Errors
/// An entry without `=`, an empty name, or a price that isn't a number from
/// 0 to 1000.
pub fn parse_prices(text: &str) -> Result<Vec<(String, f64)>, String> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for entry in text
        .split([';', '\n'])
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        let (name, price) = entry
            .rsplit_once('=')
            .ok_or_else(|| format!("\"{entry}\": write it as name=price per kg"))?;
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("\"{entry}\": the filament's name is missing"));
        }
        let price: f64 = price
            .trim()
            .parse()
            .ok()
            .filter(|p: &f64| (0.0..=1_000.0).contains(p))
            .ok_or_else(|| {
                format!("\"{entry}\": the price per kg must be a number from 0 to 1000")
            })?;
        out.retain(|(k, _)| k != name);
        out.push((name.to_owned(), price));
    }
    Ok(out)
}

/// A speed and the acceleration it's reached with, mm/s and mm/s².
pub type Motion = (f64, f64);

/// A printer's motion for a process.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speeds {
    /// Layer height, µm.
    pub layer: i32,
    /// The first layer's speed, mm/s.
    pub first: f64,
    /// The outer wall.
    pub outer: Motion,
    /// The inner walls.
    pub inner: Motion,
    /// Solid skin.
    pub solid: Motion,
    /// Sparse infill.
    pub infill: Motion,
    /// Each layer change, with its travel, retraction and wipe, s.
    pub layer_change: f64,
    /// Heating, levelling and purging before a plate, s (PLAN §9.2: ≈ 4
    /// min).
    pub heat_up: f64,
}

/// Bambu Studio's 0.20 mm Standard process for a 0.4 mm nozzle in PLA on
/// the X1 and X2 series: outer wall 200 mm/s at 5000 mm/s², inner walls
/// 300, solid infill 250 and sparse infill 270 at 10 000 mm/s², the first
/// layer at 50 mm/s. Not yet checked against the X2D's own slice.
pub const X2D_STANDARD: Speeds = Speeds {
    layer: 200,
    first: 50.0,
    outer: (200.0, 5_000.0),
    inner: (300.0, 10_000.0),
    solid: (250.0, 10_000.0),
    infill: (270.0, 10_000.0),
    layer_change: 1.0,
    heat_up: 240.0,
};

/// The time to move `len` mm from rest to rest at `(v, a)`, s.
fn segment(len: f64, (v, a): Motion) -> f64 {
    if len <= 0.0 {
        0.0
    } else if len >= v * v / a {
        len / v + v / a
    } else {
        2.0 * libm::sqrt(len / a)
    }
}

/// The seconds to print `count` copies of `solid`, layer changes and heat
/// up aside: walls, skin and infill.
#[must_use]
pub fn part_time(solid: &Solid, count: u32, process: Process, speeds: Speeds) -> f64 {
    let lh = f64::from(speeds.layer.max(50)) / 1_000.0;
    let line = f64::from(process.line) / 1_000.0;
    let (mut walls, mut horizontal, mut perimeter, mut top_z) = (0.0f64, 0.0f64, 0.0f64, 0i32);
    for t in &solid.triangles {
        let q = t.map(|i| solid.vertices[i as usize]);
        top_z = top_z.max(q[0][2]).max(q[1][2]).max(q[2][2]);
        let p = q.map(|v| v.map(|c| f64::from(c) / 1_000.0));
        let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
        let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let (zmin, zmax) = (
            p[0][2].min(p[1][2]).min(p[2][2]),
            p[0][2].max(p[1][2]).max(p[2][2]),
        );
        if n[2].abs() > 1e-9 {
            horizontal += n[2].abs() / 2.0;
            continue;
        }
        let h = zmax - zmin;
        if h <= 0.0 {
            continue;
        }
        // A wall quad is two triangles, each of area len × h / 2: each
        // claims half its segment's time on every layer it spans.
        let len = libm::hypot(n[0], n[1]) / h;
        perimeter += len / 2.0;
        let layers = h / lh;
        let mut per_layer = segment(len, speeds.outer);
        for _ in 1..process.walls {
            per_layer += segment(len, speeds.inner);
        }
        walls += layers * per_layer / 2.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "µm³, far within f64's 2^53")]
    let volume = (solid.volume6() as f64 / 6.0 / 1e9).max(0.0);
    // Skin and infill run in lines about as long as the part is wide.
    let area = horizontal / 2.0;
    let width = if perimeter > 0.0 {
        (2.0 * area / perimeter * core::f64::consts::SQRT_2).max(line)
    } else {
        line
    };
    let skin_mm3 = (horizontal * f64::from(process.skin) / 1_000.0).min(volume);
    let wall_mm3 = (perimeter * f64::from(top_z) / 1_000.0 * f64::from(process.walls) * line)
        .min(volume - skin_mm3);
    let infill_mm3 = (volume - skin_mm3 - wall_mm3).max(0.0) * f64::from(process.infill) / 1_000.0;
    let lines = |mm3: f64, m: Motion| mm3 / (line * lh) / width * segment(width, m);
    let mut t = walls + lines(skin_mm3, speeds.solid) + lines(infill_mm3, speeds.infill);
    // The first layer: its walls and skin at the first-layer speed, in
    // place of their usual speed.
    let first_len = perimeter * f64::from(process.walls) + area / line;
    t += first_len / speeds.first - first_len / speeds.solid.0;
    t.max(0.0) * f64::from(count)
}

/// The seconds to print a plate of `parts` (each a solid and its count):
/// heat-up, the tallest part's layer changes, and every part.
#[must_use]
pub fn plate_time(parts: &[(&Solid, u32)], process: Process, speeds: Speeds) -> f64 {
    let top = parts
        .iter()
        .map(|(s, _)| s.bounds().1[2])
        .max()
        .unwrap_or(0);
    let layers = f64::from(top) / f64::from(speeds.layer.max(50));
    speeds.heat_up
        + layers * speeds.layer_change
        + parts
            .iter()
            .map(|&(s, n)| part_time(s, n, process, speeds))
            .sum::<f64>()
}

/// A time in words: "about 25 min" or "about 1 h 40 min", to 5 minutes
/// past half an hour.
#[must_use]
pub fn time_words(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "minutes"
    )]
    let min = libm::round(seconds.max(60.0) / 60.0) as u32;
    let min = if min > 30 { min.div_ceil(5) * 5 } else { min };
    if min < 60 {
        format!("about {min} min to print")
    } else {
        format!("about {} h {} min to print", min / 60, min % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printer::PLA_BASIC_BLACK;
    use ll_core::geom::Point;
    use ll_mesh::solid::{SlabSpec, slab_stack};

    fn block(w: i32, d: i32, h: i32) -> Solid {
        let ring = vec![
            Point::new(0, 0),
            Point::new(w, 0),
            Point::new(w, d),
            Point::new(0, d),
        ];
        slab_stack(&[SlabSpec {
            shapes: vec![vec![ring]],
            z0: 0,
            z1: h,
        }])
        .unwrap_or_else(|e| unreachable!("{e}"))
    }

    #[test]
    fn a_thin_part_is_all_shell_and_a_big_block_mostly_infill() {
        // 20 × 20 × 2 mm: skins of 1 mm top and bottom fill it.
        let thin = filament(
            &block(20_000, 20_000, 2_000),
            1,
            STRUCTURAL,
            &PLA_BASIC_BLACK,
        );
        let solid_g = 0.8 * 1.26; // 800 mm³ at 1.26 g/cm³
        assert!((thin.grams - solid_g).abs() < 1e-9, "{}", thin.grams);
        // 1 m of 1.75 mm filament is 2405 mm³.
        assert!((thin.metres - 800.0 / 2_405.0).abs() < 1e-9);
        // 50 mm cube: shells = walls (4 × 50 × 50 mm² × 0.84 mm) + skins
        // (2 × 2500 mm² × 1 mm) = 8400 + 5000 mm³; the rest at 15%.
        let cube = filament(
            &block(50_000, 50_000, 50_000),
            1,
            STRUCTURAL,
            &PLA_BASIC_BLACK,
        );
        let mm3 = 13_400.0 + (125_000.0 - 13_400.0) * 0.15;
        assert!(
            (cube.grams - mm3 / 1_000.0 * 1.26).abs() < 1e-6,
            "{}",
            cube.grams
        );
        // Copies add up.
        let four = filament(
            &block(20_000, 20_000, 2_000),
            4,
            STRUCTURAL,
            &PLA_BASIC_BLACK,
        );
        assert!((four.grams - 4.0 * thin.grams).abs() < 1e-9);
    }

    #[test]
    fn a_cube_takes_minutes_and_a_tall_one_takes_longer() {
        let c = block(20_000, 20_000, 20_000);
        let t = plate_time(&[(&c, 1)], STRUCTURAL, X2D_STANDARD);
        // Heat-up 4 min, 100 layer changes, walls, skin and infill: a few
        // minutes on top. (Not yet compared with Bambu Studio's slice.)
        assert!((420.0..900.0).contains(&t), "{t}");
        let tall = block(20_000, 20_000, 40_000);
        let t2 = plate_time(&[(&tall, 1)], STRUCTURAL, X2D_STANDARD);
        assert!(t2 > t + 120.0, "{t2} vs {t}");
        // Two on a plate share the heat-up and the layer changes.
        let two = plate_time(&[(&c, 2)], STRUCTURAL, X2D_STANDARD);
        assert!(two < 2.0 * t && two > t);
        // Short segments are slower per mm than long ones.
        assert!(segment(2.0, X2D_STANDARD.outer) / 2.0 > segment(50.0, X2D_STANDARD.outer) / 50.0);
        assert_eq!(time_words(25.0 * 60.0), "about 25 min to print");
        assert_eq!(time_words(98.0 * 60.0), "about 1 h 40 min to print");
    }

    #[test]
    fn a_tally_sums_each_filament_and_prices_match_the_longest_prefix() {
        use crate::printer::{PETG_HF_BLACK, PLA_BASIC_JADE_WHITE};
        let e = |g| Estimate {
            grams: g,
            metres: g / 3.0,
        };
        let mut t = Tally::default();
        t.add(PLA_BASIC_BLACK, e(10.0));
        t.add(PETG_HF_BLACK, e(4.0));
        t.add(PLA_BASIC_BLACK, e(5.0));
        t.add(PLA_BASIC_JADE_WHITE, e(2.0));
        let names: Vec<&str> = t.0.iter().map(|(f, _)| &*f.name).collect();
        assert_eq!(
            names,
            [
                &*PLA_BASIC_BLACK.name,
                &*PETG_HF_BLACK.name,
                &*PLA_BASIC_JADE_WHITE.name
            ]
        );
        assert!((t.0[0].1.grams - 15.0).abs() < 1e-12 && (t.0[0].1.metres - 5.0).abs() < 1e-12);

        let p = parse_prices("Bambu PLA Basic=20; Bambu PLA Basic Black = 18.5\nOther=3").unwrap();
        assert_eq!(price_for(&p, &PLA_BASIC_BLACK.name), Some(18.5));
        assert_eq!(price_for(&p, &PLA_BASIC_JADE_WHITE.name), Some(20.0));
        assert_eq!(price_for(&p, &PETG_HF_BLACK.name), None);
        assert_eq!(parse_prices("").unwrap(), []);
        assert_eq!(parse_prices("A=1; A=2").unwrap(), [("A".to_owned(), 2.0)]);
        for bad in ["Bambu PLA", "=3", "A=cheap", "A=-1", "A=2000"] {
            assert!(parse_prices(bad).is_err(), "{bad}");
        }
    }
}
