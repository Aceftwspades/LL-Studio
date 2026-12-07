//! Printer and filament built-ins (PLAN §9.2).
//!
//! Only the owner's printer and the structural filaments for now; the full
//! Bambu filament catalogue import comes later in M4. The built-in colours
//! match the catalogue's (`filaments_color_codes.json`: PLA Basic Black
//! and PETG HF Black #000000FF, PLA Basic Jade White #FFFFFFFF). Their
//! densities are the system presets' as an X2D project saved by Bambu
//! Studio 02.09.01.70 resolves them: PLA Basic 1.26, PETG HF 1.28 g/cm³
//! (Generic PLA is 1.24, Generic PETG 1.27).

use std::borrow::Cow;

/// A printer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printer {
    /// Its name.
    pub name: &'static str,
    /// The bed's usable width and depth, µm.
    pub bed: (i32, i32),
    /// The usable width when a plate uses both nozzles, µm.
    pub both_nozzles_width: i32,
    /// Bambu Studio's system printer preset.
    pub preset: &'static str,
    /// Bambu Studio's system print (process) preset we print with.
    pub process: &'static str,
    /// What Bambu Studio appends to a filament line's name to name its
    /// system filament preset for this printer and nozzle.
    pub filament_suffix: &'static str,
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
    preset: "Bambu Lab X2D 0.4 nozzle",
    process: "0.20mm Standard @BBL X2D",
    filament_suffix: "@BBL X2D 0.4 nozzle",
};

/// A filament: a line and colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filament {
    /// Name, as Bambu Studio shows it.
    pub name: Cow<'static, str>,
    /// Material type (`PLA`, `PETG`, ...).
    pub kind: Cow<'static, str>,
    /// The filament line, as Bambu Studio's system presets name it
    /// (`Bambu PLA Basic`); with a printer's `filament_suffix`, its preset.
    pub line: Cow<'static, str>,
    /// Colour, RGBA.
    pub colour: [u8; 4],
    /// Density, mg/cm³: Bambu Studio's system preset's
    /// `filament_density` where it has one (PLAN §9.2's table otherwise).
    pub density: u32,
}

/// Bambu PLA Basic, Black: the default for structural parts.
pub const PLA_BASIC_BLACK: Filament = Filament {
    name: Cow::Borrowed("Bambu PLA Basic Black"),
    kind: Cow::Borrowed("PLA"),
    line: Cow::Borrowed("Bambu PLA Basic"),
    colour: [0x00, 0x00, 0x00, 0xFF],
    density: 1_260,
};

/// Bambu PLA Basic, Jade White.
pub const PLA_BASIC_JADE_WHITE: Filament = Filament {
    name: Cow::Borrowed("Bambu PLA Basic Jade White"),
    kind: Cow::Borrowed("PLA"),
    line: Cow::Borrowed("Bambu PLA Basic"),
    colour: [0xFF, 0xFF, 0xFF, 0xFF],
    density: 1_260,
};

/// Bambu PETG HF, Black: for parts under load (PLAN §9.2: keyhole
/// inserts are PETG; PLA creeps).
pub const PETG_HF_BLACK: Filament = Filament {
    name: Cow::Borrowed("Bambu PETG HF Black"),
    kind: Cow::Borrowed("PETG"),
    line: Cow::Borrowed("Bambu PETG HF"),
    colour: [0x00, 0x00, 0x00, 0xFF],
    density: 1_280,
};

/// The built-in filaments.
pub const FILAMENTS: [Filament; 3] = [PLA_BASIC_BLACK, PLA_BASIC_JADE_WHITE, PETG_HF_BLACK];

/// A filament's density by material type when no preset gives one,
/// mg/cm³ (PLAN §9.2's table; Bambu's PLA Basic and PETG HF are a touch
/// denser).
#[must_use]
pub fn density_of(kind: &str) -> u32 {
    match kind {
        "PETG" => 1_270,
        "ASA" => 1_070,
        "ABS" => 1_040,
        "PC" => 1_200,
        "TPU" => 1_210,
        "PA" => 1_140,
        _ => 1_240,
    }
}

impl Filament {
    /// The built-in filament named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        FILAMENTS.into_iter().find(|f| f.name == name)
    }

    /// A catalogue colour as a filament: its line's built-in density if
    /// one of ours is that line, else its type's ([`density_of`]); a
    /// gradient or multi-colour spool takes its first colour.
    #[must_use]
    pub fn from_catalogue(c: &crate::catalogue::Colour) -> Self {
        let line = c.preset_line();
        let kind = c
            .line
            .split([' ', '-'])
            .next()
            .unwrap_or_default()
            .to_owned();
        let density = FILAMENTS
            .iter()
            .find(|f| f.line == line)
            .map_or_else(|| density_of(&kind), |f| f.density);
        Self {
            name: Cow::Owned(c.full_name()),
            kind: Cow::Owned(kind),
            line: Cow::Owned(line),
            colour: c.rgba.first().copied().unwrap_or([0, 0, 0, 0xFF]),
            density,
        }
    }

    /// Its Bambu Studio system preset for `printer`
    /// (`Bambu PLA Basic @BBL X2D 0.4 nozzle`).
    #[must_use]
    pub fn preset(&self, printer: &Printer) -> String {
        format!("{} {}", self.line, printer.filament_suffix)
    }
}
