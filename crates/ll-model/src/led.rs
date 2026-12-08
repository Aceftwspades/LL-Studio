//! LED strip presets, for the rings of LEDs a spaced piece can carry in
//! its gaps (PLAN §9.2's spacer and clip system: "room for LEDs").
//!
//! A ring is a strip stuck on its edge to the inside of the frame wall (or
//! round the comb spines) in one gap, facing in, so the gap must be the
//! strip's width plus [`CLEARANCE`] each side. The widths are the usual
//! nominal ones: makers differ by a few tenths of a millimetre, so measure
//! the strip and give the gap yourself if it's tight.

use serde::{Deserialize, Serialize};

/// Room left either side of a strip in its gap, µm.
pub const CLEARANCE: i32 = 1_000;

/// An LED strip type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strip {
    /// Short id, as `--led-ring` takes it.
    pub id: &'static str,
    /// What it is, in words.
    pub name: &'static str,
    /// Width of the strip (its PCB, or its sleeve), µm.
    pub width: i32,
    /// Height over the PCB with the LEDs, µm.
    pub height: i32,
    /// Supply voltage.
    pub volts: u32,
    /// LEDs per metre.
    pub per_metre: u32,
}

impl Strip {
    /// The gap a ring of it needs, µm: its width and the clearance either
    /// side.
    #[must_use]
    pub const fn gap(&self) -> i32 {
        self.width + 2 * CLEARANCE
    }
}

/// The built-in strip types.
pub const STRIPS: [Strip; 9] = [
    Strip {
        id: "ws2812b-30",
        name: "WS2812B addressable RGB, 30 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 30,
    },
    Strip {
        id: "ws2812b-60",
        name: "WS2812B addressable RGB, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
    },
    Strip {
        id: "ws2812b-144",
        name: "WS2812B addressable RGB, 144 LEDs/m, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 144,
    },
    Strip {
        id: "ws2812b-ip67",
        name: "WS2812B, 60 LEDs/m, in an IP67 silicone sleeve, 12.5 mm",
        width: 12_500,
        height: 4_500,
        volts: 5,
        per_metre: 60,
    },
    Strip {
        id: "ws2815-60",
        name: "WS2815 addressable RGB, 12 V, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
    },
    Strip {
        id: "5050-rgb",
        name: "5050 RGB (not addressable), 12 V, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
    },
    Strip {
        id: "2835-8mm",
        name: "2835 single colour, 12 V, 120 LEDs/m, 8 mm",
        width: 8_000,
        height: 2_000,
        volts: 12,
        per_metre: 120,
    },
    Strip {
        id: "cob-8mm",
        name: "COB single colour (no dots), 12 V, 8 mm",
        width: 8_000,
        height: 2_000,
        volts: 12,
        per_metre: 320,
    },
    Strip {
        id: "cob-5mm",
        name: "COB single colour (no dots), 12 V, 5 mm",
        width: 5_000,
        height: 2_000,
        volts: 12,
        per_metre: 480,
    },
];

/// The built-in strip `id` (letter case aside).
#[must_use]
pub fn strip(id: &str) -> Option<Strip> {
    STRIPS
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case(id.trim()))
}

/// A ring of LEDs in one of a piece's gaps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ring {
    /// The gap: 0 between layers 1 and 2 (the back two), and so on.
    pub gap: u32,
    /// The strip's id ([`STRIPS`]).
    pub strip: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_needs_its_strip_and_a_millimetre_each_side() {
        let s = strip("WS2812B-60").unwrap_or_else(|| unreachable!());
        assert_eq!(s.gap(), 12_000);
        assert_eq!(strip("cob-5mm").map(|s| s.gap()), Some(7_000));
        assert!(strip("ws9999").is_none());
        // Ids are unique, and every strip fits a comb's 3 mm finger rule.
        for (i, a) in STRIPS.iter().enumerate() {
            assert!(STRIPS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
            assert!(a.gap() >= 3_150);
        }
    }
}
