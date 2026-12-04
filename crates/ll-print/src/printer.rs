//! Printer and filament built-ins (PLAN §9.2).
//!
//! Only the owner's printer and the structural filaments for now; the full
//! Bambu filament catalogue import comes later in M4. The built-in colours
//! match the catalogue's (`filaments_color_codes.json`: PLA Basic Black
//! and PETG HF Black #000000FF, PLA Basic Jade White #FFFFFFFF). Their
//! densities are the system presets' as an X2D project saved by Bambu
//! Studio 02.09.01.70 resolves them: PLA Basic 1.26, PETG HF 1.28 g/cm³
//! (Generic PLA is 1.24, Generic PETG 1.27).

/// A printer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printer {
    /// Its name.
    pub name: &'static str,
    /// The bed's usable width and depth, µm.
    pub bed: (i32, i32),
    /// The usable width when a plate uses both nozzles, µm.
    pub both_nozzles_width: i32,
}

/// Bambu Lab X2D. The bed sizes are checked against Bambu Studio's own
/// profile, "Bambu Lab X2D 0.4 nozzle" (`resources/profiles/BBL/machine`):
/// `printable_area` 256 × 256 mm, and `extruder_printable_area` starts the
/// second nozzle's area at x = 20.5 mm, which leaves 235.5 mm on a plate
/// using both nozzles. Its filament presets are per nozzle size, e.g.
/// "Bambu PLA Basic @BBL X2D 0.4 nozzle".
pub const X2D: Printer = Printer {
    name: "Bambu Lab X2D",
    bed: (256_000, 256_000),
    both_nozzles_width: 235_500,
};

/// A filament: a line and colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filament {
    /// Name, as Bambu Studio shows it.
    pub name: &'static str,
    /// Material type (`PLA`, `PETG`, ...).
    pub kind: &'static str,
    /// Colour, RGBA.
    pub colour: [u8; 4],
    /// Density, mg/cm³: Bambu Studio's system preset's
    /// `filament_density` where it has one (PLAN §9.2's table otherwise).
    pub density: u32,
}

/// Bambu PLA Basic, Black: the default for structural parts.
pub const PLA_BASIC_BLACK: Filament = Filament {
    name: "Bambu PLA Basic Black",
    kind: "PLA",
    colour: [0x00, 0x00, 0x00, 0xFF],
    density: 1_260,
};

/// Bambu PLA Basic, Jade White.
pub const PLA_BASIC_JADE_WHITE: Filament = Filament {
    name: "Bambu PLA Basic Jade White",
    kind: "PLA",
    colour: [0xFF, 0xFF, 0xFF, 0xFF],
    density: 1_260,
};

/// Bambu PETG HF, Black: for parts under load (PLAN §9.2: keyhole
/// inserts are PETG; PLA creeps).
pub const PETG_HF_BLACK: Filament = Filament {
    name: "Bambu PETG HF Black",
    kind: "PETG",
    colour: [0x00, 0x00, 0x00, 0xFF],
    density: 1_280,
};
