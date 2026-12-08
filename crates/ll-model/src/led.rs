//! LED strip presets, for the rings of LEDs a spaced piece can carry in
//! its gaps (PLAN §9.2's spacer and clip system: "room for LEDs").
//!
//! A ring is a strip stuck on its edge to the inside of the frame wall (or
//! round the comb spines) in one gap, facing in, so the gap must be the
//! strip's width plus [`CLEARANCE`] each side. The widths are the usual
//! nominal ones: makers differ by a few tenths of a millimetre, so measure
//! the strip and give the gap yourself if it's tight. The clearance is the
//! piece's to change (`MakeOptions::led_clearance_um`), and a strip that
//! isn't here goes in by its width ([`Ring::width_um`]).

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

    /// The gap a ring of it needs with `clearance` µm either side.
    #[must_use]
    pub const fn gap_with(&self, clearance: i32) -> i32 {
        self.width + 2 * clearance
    }
}

/// The clearances a piece may take, µm.
pub const CLEARANCE_RANGE: core::ops::RangeInclusive<i32> = 0..=10_000;

/// Widths a custom strip may have, µm.
pub const WIDTH_RANGE: core::ops::RangeInclusive<i32> = 2_000..=40_000;

/// The built-in strip types.
pub const STRIPS: [Strip; 10] = [
    Strip {
        id: "btf-ws2812b-eco-60",
        name: "BTF-LIGHTING WS2812B ECO, 60 LEDs/m, IP30, black PCB, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
    },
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
    /// The strip's id ([`STRIPS`]), or `custom` for one given by width.
    pub strip: String,
    /// A custom strip's width, µm (None for a preset). Not written when
    /// unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_um: Option<i32>,
}

impl Ring {
    /// The ring's strip: its preset, or a custom one of its width.
    #[must_use]
    pub fn strip(&self) -> Option<Strip> {
        match self.width_um {
            Some(w) if WIDTH_RANGE.contains(&w) => Some(Strip {
                id: "custom",
                name: "LED strip",
                width: w,
                height: 3_000,
                volts: 0,
                per_metre: 0,
            }),
            Some(_) => None,
            None => strip(&self.strip),
        }
    }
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
        assert_eq!(s.gap_with(2_500), 15_000);
        // The owner's strip.
        assert_eq!(strip("btf-ws2812b-eco-60").map(|s| s.gap()), Some(12_000));
        // A custom width, and one out of range.
        let custom = Ring {
            gap: 0,
            strip: "custom".to_owned(),
            width_um: Some(12_500),
        };
        assert_eq!(custom.strip().map(|s| s.gap()), Some(14_500));
        assert!(
            Ring {
                width_um: Some(500),
                ..custom
            }
            .strip()
            .is_none()
        );
        // Ids are unique, and every strip fits a comb's 3 mm finger rule.
        for (i, a) in STRIPS.iter().enumerate() {
            assert!(STRIPS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
            assert!(a.gap() >= 3_150);
        }
    }
}
