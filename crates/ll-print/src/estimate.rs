//! Filament estimates without slicing (PLAN §9.2, "Estimates without
//! slicing"): grams and metres of filament for a printed part.
//!
//! `grams = (shells + infill × interior) × density`. The shells are the
//! part's walls (its vertical faces × the wall loops' width) and its skins
//! (its horizontal faces × the top or bottom layers' depth), capped at the
//! part's volume; the interior is what's left. Labelled an estimate: Bambu
//! Studio's slice is authoritative.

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
pub fn filament(solid: &Solid, count: u32, process: Process, filament: Filament) -> Estimate {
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
            PLA_BASIC_BLACK,
        );
        let solid_g = 0.8 * 1.24; // 800 mm³ at 1.24 g/cm³
        assert!((thin.grams - solid_g).abs() < 1e-9, "{}", thin.grams);
        // 1 m of 1.75 mm filament is 2405 mm³.
        assert!((thin.metres - 800.0 / 2_405.0).abs() < 1e-9);
        // 50 mm cube: shells = walls (4 × 50 × 50 mm² × 0.84 mm) + skins
        // (2 × 2500 mm² × 1 mm) = 8400 + 5000 mm³; the rest at 15%.
        let cube = filament(
            &block(50_000, 50_000, 50_000),
            1,
            STRUCTURAL,
            PLA_BASIC_BLACK,
        );
        let mm3 = 13_400.0 + (125_000.0 - 13_400.0) * 0.15;
        assert!(
            (cube.grams - mm3 / 1_000.0 * 1.24).abs() < 1e-6,
            "{}",
            cube.grams
        );
        // Copies add up.
        let four = filament(
            &block(20_000, 20_000, 2_000),
            4,
            STRUCTURAL,
            PLA_BASIC_BLACK,
        );
        assert!((four.grams - 4.0 * thin.grams).abs() < 1e-9);
    }
}
