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
    /// Most power per metre (full white), W, where the maker lists it (0:
    /// not listed).
    pub watts_per_metre: u32,
    /// Where the width comes from.
    pub note: &'static str,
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

    /// How the strip's LEDs are driven, as WLED counts them, or `None` for
    /// a strip that isn't addressable (5050, 2835, COB), one whose pixel
    /// grouping isn't known (FCOB), or a custom one.
    #[must_use]
    pub fn pixels(&self) -> Option<Pixels> {
        let id = self.id;
        if id.contains("fcob") {
            return None;
        }
        let (chip, leds_per_pixel, ma, wled_type, rgbw) = if id.contains("ws2812b") {
            ("WS2812B", 1, 55, 22, false)
        } else if id.contains("ws2815") {
            ("WS2815", 1, 12, 22, false)
        } else if id.contains("ws2811") {
            ("WS2811", 3, 60, 22, false)
        } else if id.contains("sk6812-rgbw") {
            ("SK6812 RGBW", 1, 80, 30, true)
        } else {
            return None;
        };
        // The maker's watts, where listed, over its pixels per metre (so
        // WLED's limit and the bill of materials' supply agree); else the
        // chip's.
        let ma = if self.watts_per_metre > 0 && self.per_metre > 0 && self.volts > 0 {
            (self.watts_per_metre * 1000 * leds_per_pixel).div_ceil(self.per_metre * self.volts)
        } else {
            ma
        };
        Some(Pixels {
            chip,
            leds_per_pixel,
            ma_per_pixel: ma,
            wled_type,
            rgbw,
        })
    }
}

/// An addressable strip's pixels (PLAN §5.3): what WLED counts, powers and
/// segments by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixels {
    /// The chip, in words.
    pub chip: &'static str,
    /// LEDs one chip drives (WS2811: 3, cut a pixel at a time).
    pub leds_per_pixel: u32,
    /// Most current a pixel draws at full white, mA (WLED's LED current
    /// setting): from the strip's listed watts per metre where it has them,
    /// else by chip: 55 for 5 V WS2812B (WLED's default), 12 for WS2815,
    /// 60 for a 12 V WS2811 pixel, 80 for SK6812 RGBW.
    pub ma_per_pixel: u32,
    /// WLED's LED type number (22: WS281x, 30: SK6812 RGBW).
    pub wled_type: u32,
    /// Has a white channel.
    pub rgbw: bool,
}

/// The clearances a piece may take, µm.
pub const CLEARANCE_RANGE: core::ops::RangeInclusive<i32> = 0..=10_000;

/// Widths a custom strip may have, µm.
pub const WIDTH_RANGE: core::ops::RangeInclusive<i32> = 2_000..=40_000;

/// The built-in strip types: a baseline for each BTF-LIGHTING line (by
/// LEDs per metre and IP rating, widths from BTF's listings, checked Dec
/// 2026), then generic ones by chip.
pub const STRIPS: &[Strip] = &[
    Strip {
        id: "btf-ws2812b-30-ip30",
        name: "BTF-LIGHTING WS2812B addressable RGB, 30 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-30-ip65",
        name: "BTF-LIGHTING WS2812B addressable RGB, 30 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-30-ip67",
        name: "BTF-LIGHTING WS2812B addressable RGB, 30 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-60-ip30",
        name: "BTF-LIGHTING WS2812B addressable RGB, 60 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-60-ip65",
        name: "BTF-LIGHTING WS2812B addressable RGB, 60 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-60-ip67",
        name: "BTF-LIGHTING WS2812B addressable RGB, 60 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-100-ip30",
        name: "BTF-LIGHTING WS2812B addressable RGB, 100 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-100-ip65",
        name: "BTF-LIGHTING WS2812B addressable RGB, 100 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-100-ip67",
        name: "BTF-LIGHTING WS2812B addressable RGB, 100 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-144-ip30",
        name: "BTF-LIGHTING WS2812B addressable RGB, 144 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2812b-144-ip65",
        name: "BTF-LIGHTING WS2812B addressable RGB, 144 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2812b-144-ip67",
        name: "BTF-LIGHTING WS2812B addressable RGB, 144 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2812b-eco-30-ip30",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 30 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-30-ip65",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 30 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-30-ip67",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 30 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 6,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-60-ip30",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 60 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-60-ip65",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 60 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-60-ip67",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 60 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 11,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-100-ip30",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 100 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-100-ip65",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 100 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-100-ip67",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 100 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 5,
        per_metre: 100,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2812b-eco-144-ip30",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 144 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2812b-eco-144-ip65",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 144 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2812b-eco-144-ip67",
        name: "BTF-LIGHTING WS2812B ECO addressable RGB (alloy wire), 144 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 25,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2815-30-ip30",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 30 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 12,
        per_metre: 30,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-30-ip65",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 30 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 30,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-30-ip67",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 30 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 12,
        per_metre: 30,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-60-ip30",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 60 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-60-ip65",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 60 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-60-ip67",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 60 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2815-144-ip30",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 144 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 12,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2815-144-ip65",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 144 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 12,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2815-144-ip67",
        name: "BTF-LIGHTING WS2815 addressable RGB, dual signal, 144 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 12,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-ws2811-60-ip30",
        name: "BTF-LIGHTING WS2811 RGB, 3 LEDs per pixel, 60 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2811-60-ip65",
        name: "BTF-LIGHTING WS2811 RGB, 3 LEDs per pixel, 60 LEDs/m, IP65 silicone-coated, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-ws2811-60-ip67",
        name: "BTF-LIGHTING WS2811 RGB, 3 LEDs per pixel, 60 LEDs/m, IP67 in a silicone tube, 12 mm",
        width: 12_000,
        height: 3_850,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "BTF's listed width",
    },
    Strip {
        id: "btf-sk6812-rgbw-30-ip30",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 30 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-30-ip65",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 30 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-30-ip67",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 30 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-60-ip30",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 60 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-60-ip65",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 60 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-60-ip67",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 60 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-144-ip30",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 144 LEDs/m, IP30 bare, 12 mm",
        width: 12_000,
        height: 2_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-144-ip65",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 144 LEDs/m, IP65 silicone-coated, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-sk6812-rgbw-144-ip67",
        name: "BTF-LIGHTING SK6812 addressable RGBW, 144 LEDs/m, IP67 in a silicone tube, 14 mm",
        width: 14_000,
        height: 3_850,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 0,
        note: "listings give 10 or 12 mm; the wider is used",
    },
    Strip {
        id: "btf-fcob-ws2811-180-ip30",
        name: "BTF-LIGHTING FCOB WS2811 addressable RGB (no dots), 180 LEDs/m, IP30 bare, 10 mm",
        width: 10_000,
        height: 2_000,
        volts: 5,
        per_metre: 180,
        watts_per_metre: 0,
        note: "BTF's listed width; height not listed (2 mm assumed)",
    },
    Strip {
        id: "ws2812b-30",
        name: "WS2812B addressable RGB, 30 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 30,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "ws2812b-60",
        name: "WS2812B addressable RGB, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "ws2812b-144",
        name: "WS2812B addressable RGB, 144 LEDs/m, 12 mm",
        width: 12_000,
        height: 3_000,
        volts: 5,
        per_metre: 144,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "ws2812b-ip67",
        name: "WS2812B, 60 LEDs/m, in an IP67 silicone sleeve, 12.5 mm",
        width: 12_500,
        height: 4_500,
        volts: 5,
        per_metre: 60,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "ws2815-60",
        name: "WS2815 addressable RGB, 12 V, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "5050-rgb",
        name: "5050 RGB (not addressable), 12 V, 60 LEDs/m, 10 mm",
        width: 10_000,
        height: 3_000,
        volts: 12,
        per_metre: 60,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "2835-8mm",
        name: "2835 single colour, 12 V, 120 LEDs/m, 8 mm",
        width: 8_000,
        height: 2_000,
        volts: 12,
        per_metre: 120,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "cob-8mm",
        name: "COB single colour (no dots), 12 V, 8 mm",
        width: 8_000,
        height: 2_000,
        volts: 12,
        per_metre: 320,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
    Strip {
        id: "cob-5mm",
        name: "COB single colour (no dots), 12 V, 5 mm",
        width: 5_000,
        height: 2_000,
        volts: 12,
        per_metre: 480,
        watts_per_metre: 0,
        note: "nominal width, not one maker's",
    },
];

/// An ESP board WLED runs on, with WLED 0.15's limits for it (`const.h`
/// and `FX.h`; later versions raise some).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controller {
    /// Short id, as `--wled-board` takes it.
    pub id: &'static str,
    /// What it is, in words.
    pub name: &'static str,
    /// Digital LED outputs (`WLED_MAX_DIGITAL_CHANNELS`).
    pub outputs: u32,
    /// Segments (`MAX_NUM_SEGMENTS`).
    pub segments: u32,
}

/// The boards, the owner's first.
pub const CONTROLLERS: &[Controller] = &[
    Controller {
        id: "esp32s3",
        name: "ESP32-S3",
        outputs: 4,
        segments: 32,
    },
    Controller {
        id: "esp32",
        name: "ESP32",
        outputs: 17,
        segments: 32,
    },
    Controller {
        id: "esp32s2",
        name: "ESP32-S2",
        outputs: 5,
        segments: 32,
    },
    Controller {
        id: "esp32c3",
        name: "ESP32-C3",
        outputs: 2,
        segments: 32,
    },
    Controller {
        id: "esp8266",
        name: "ESP8266",
        outputs: 3,
        segments: 16,
    },
];

/// The board `id` (letter case and dashes aside: `ESP32-S3` is
/// `esp32s3`).
#[must_use]
pub fn controller(id: &str) -> Option<Controller> {
    let key: String = id
        .trim()
        .chars()
        .filter(|c| *c != '-' && *c != '_')
        .collect();
    CONTROLLERS
        .iter()
        .copied()
        .find(|c| c.id.eq_ignore_ascii_case(&key))
}

/// The built-in strip `id` (letter case aside).
#[must_use]
pub fn strip(id: &str) -> Option<Strip> {
    STRIPS
        .iter()
        .copied()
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
                watts_per_metre: 0,
                note: "given by its width",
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
        // Pixels as WLED counts them.
        let px = |id: &str| strip(id).and_then(|s| s.pixels());
        // BTF's 11 W/m over 60 pixels at 5 V; a generic strip lists none.
        assert_eq!(
            px("btf-ws2812b-eco-60-ip30").map(|p| p.ma_per_pixel),
            Some(37)
        );
        assert_eq!(px("ws2812b-60").map(|p| p.ma_per_pixel), Some(55));
        assert_eq!(px("btf-ws2811-60-ip30").map(|p| p.leds_per_pixel), Some(3));
        assert_eq!(px("btf-sk6812-rgbw-60-ip30").map(|p| p.wled_type), Some(30));
        assert_eq!(px("ws2815-60").map(|p| p.ma_per_pixel), Some(12));
        assert!(px("btf-fcob-ws2811-180-ip30").is_none());
        assert!(px("cob-5mm").is_none());
        assert!(px("5050-rgb").is_none());
        // Boards: the owner's ESP32-S3 by its name too.
        assert_eq!(controller("ESP32-S3").map(|c| c.outputs), Some(4));
        assert_eq!(controller("esp8266").map(|c| c.segments), Some(16));
        assert!(controller("arduino").is_none());
        assert_eq!(s.gap_with(2_500), 15_000);
        // The owner's strip, and a BTF line in a tube, 144/m (the wider
        // of its listed widths).
        let eco = strip("btf-ws2812b-eco-60-ip30").unwrap_or_else(|| unreachable!());
        assert_eq!((eco.gap(), eco.volts, eco.watts_per_metre), (12_000, 5, 11));
        assert_eq!(strip("btf-ws2812b-144-ip67").map(|s| s.width), Some(14_000));
        assert_eq!(
            STRIPS.iter().filter(|s| s.id.starts_with("btf-")).count(),
            46
        );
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
