//! The forward ring behind a diffuser (the owner's second front-lit
//! option, PLAN §9.2): a ring of LED strip lying flat in a channel in the
//! printed frame's walls, round the front layer, its LEDs facing forward
//! through a printed white band set flush in the frame's front face. It
//! reads as a glowing border round the piece.
//!
//! Cross-section, from the stack outwards (plate y up, z from the front
//! face as printed):
//!
//! - **Inner wall** [`inner`]: 2 mm, or deeper than an edge comb's notch
//!   or the wire channel cuts into it, with 1 mm to spare.
//! - **Channel:** the strip's width and the LED clearance either side. The
//!   strip lies on its back at the channel's floor, [`standoff`] behind the
//!   band, so the dots blend; its leads go out through a hole in the floor
//!   at the bottom.
//! - **Outer wall** [`OUTER`].
//! - **Band:** printed white, as thick as a printed diffuser, sitting in a
//!   rabbet [`RABBET`] wider than the channel each side.
//!
//! The wall is as wide as these need (or wider, if asked), and the frame
//! as deep as the channel and its floor (and a back panel's insert
//! pockets behind them). It is offered on a frame printed whole, without a
//! front wash (both light the front).

use crate::frame_print::{WIRE_CHANNEL, fits, frame_printed, front_wash, has_wire_channel};
use crate::pipeline::TOL_FULL;
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_model::led::Strip;
use ll_model::project::Piece;
use ll_print::frame::FIT;

/// How far the LEDs sit behind the band by default, µm: far enough for the
/// dots of a 60/m strip to soften into a line.
pub const STANDOFF: i32 = 10_000;

/// How far `piece`'s forward ring sits behind its band, µm: as read off the
/// diffuser distance coupon, else [`STANDOFF`].
#[must_use]
pub fn standoff(piece: &Piece) -> i32 {
    piece
        .make
        .ring_standoff_um
        .filter(|d| ll_model::project::RING_STANDOFF_RANGE.contains(d))
        .unwrap_or(STANDOFF)
}
/// The outer wall, µm.
pub const OUTER: i32 = 2_000;
/// The thinnest inner wall, µm.
pub const INNER_MIN: i32 = 2_000;
/// How far the band's rabbet reaches past the channel each side, µm.
pub const RABBET: i32 = 1_000;
/// The band's clearance in its rabbet each side, µm.
pub const BAND_FIT: i32 = 150;
/// The channel's floor, behind the strip, µm.
pub const FLOOR: i32 = 1_500;
/// The hole in the floor for the strip's leads, µm.
pub const LEAD_HOLE: i32 = 4_000;

/// The strip asked for, before any check of the frame (the wall's width
/// depends on it, and the frame's other checks on the wall).
fn asked(piece: &Piece) -> Option<Strip> {
    piece
        .make
        .front_ring
        .as_ref()
        .and_then(ll_model::led::Ring::strip)
}

/// The forward ring's strip, when asked for on a frame printed whole
/// without a front wash.
#[must_use]
pub fn strip(piece: &Piece) -> Option<Strip> {
    asked(piece).filter(|_| frame_printed(piece) && fits(piece) && front_wash(piece).is_none())
}

/// The inner wall, µm: [`INNER_MIN`], or 1 mm past an edge comb's notch or
/// the wire channel.
#[must_use]
pub fn inner(piece: &Piece) -> i32 {
    use ll_print::comb::SPINE;
    use ll_print::frame::NOTCH_FIT;
    let combs = if crate::frame_print::with_combs(piece) {
        SPINE + NOTCH_FIT - FIT + 1_000
    } else {
        0
    };
    let wires = if has_wire_channel(piece) {
        WIRE_CHANNEL.1 + 1_000
    } else {
        0
    };
    // A gap ring's groove, and 1 mm behind it.
    let groove = match crate::frame_print::groove_depth(piece) {
        0 => 0,
        d => d + 1_000,
    };
    INNER_MIN.max(combs).max(wires).max(groove)
}

/// The channel's width for `s`, µm: the strip and the LED clearance either
/// side.
#[must_use]
pub fn channel_width(piece: &Piece, s: &Strip) -> i32 {
    s.gap_with(piece.make.led_clearance())
}

/// The wall a forward ring needs, µm (0 without one asked for).
#[must_use]
pub fn wall_needed(piece: &Piece) -> i32 {
    asked(piece).map_or(0, |s| inner(piece) + channel_width(piece, &s) + OUTER)
}

/// The band's thickness, µm: a printed diffuser's.
#[must_use]
pub fn band(piece: &Piece) -> i32 {
    piece
        .make
        .diffuser_um
        .filter(|t| (400..=2_000).contains(t))
        .unwrap_or(ll_print::diffuser::THICKNESS)
}

/// Where the channel ends, from the frame's front face, µm: the band, the
/// standoff and the strip.
#[must_use]
pub fn floor(piece: &Piece, s: &Strip) -> i32 {
    band(piece) + standoff(piece) + s.height
}

/// The frame depth a forward ring needs, µm (0 without one asked for): its
/// channel and floor, and a back panel's insert pockets behind them.
#[must_use]
pub fn depth_needed(piece: &Piece) -> i32 {
    asked(piece).map_or(0, |s| {
        let pockets = if piece.make.frame_back {
            ll_print::frame::INSERT_DEPTH + 500
        } else {
            0
        };
        floor(piece, &s) + FLOOR + pockets - ll_print::frame::LIP
    })
}

/// The ring between `a` and `b` µm outside the outline (plate, y up).
fn band_between(outline: &[Shape], a: i32, b: i32) -> Result<Vec<Shape>, String> {
    let e = |e: ll_core::ops::OpError| e.to_string();
    let outer = offset(outline, b, TOL_FULL).map_err(e)?;
    let inner = offset(outline, a, TOL_FULL).map_err(e)?;
    boolean(&outer, &inner, Bool::Difference).map_err(e)
}

/// The channel's centre line's distance outside the outline, µm.
#[must_use]
pub fn centre(piece: &Piece, s: &Strip) -> i32 {
    FIT + inner(piece) + channel_width(piece, s) / 2
}

/// The frame's light channel for the forward ring, if `piece` has one.
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn channel(piece: &Piece) -> Result<Option<ll_print::frame::Channel>, String> {
    let Some(s) = strip(piece) else {
        return Ok(None);
    };
    let outline = [crate::frame_print::plate_outline(piece)?];
    let (a, w) = (FIT + inner(piece), channel_width(piece, &s));
    let ring = band_between(&outline, a, a + w)?;
    let rabbet = band_between(&outline, a - RABBET, a + w + RABBET)?;
    // The leads' hole, straight down from the middle, on the channel's
    // centre line.
    let mid = offset(&outline, a + w / 2, TOL_FULL).map_err(|e| e.to_string())?;
    let r = mid
        .first()
        .and_then(|sh| sh.first())
        .map(|ring| ll_print::frame::reach(ring, -core::f64::consts::FRAC_PI_2))
        .ok_or("the outline is empty")?;
    #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
    let y = -(libm::round(r) as i32);
    let lead = circle(0, y, LEAD_HOLE / 2);
    Ok(Some(ll_print::frame::Channel {
        ring,
        rabbet,
        band: band(piece),
        floor: floor(piece, &s),
        lead: vec![lead],
    }))
}

/// A 48-sided circle about (x, y), radius `r`, µm.
fn circle(x: i32, y: i32, r: i32) -> Shape {
    let n = 48;
    let ring = (0..n)
        .map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
            #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
            ll_core::geom::Point::new(
                x + libm::round(f64::from(r) * libm::cos(a)) as i32,
                y + libm::round(f64::from(r) * libm::sin(a)) as i32,
            )
        })
        .collect();
    vec![ring]
}

/// The printed band: the rabbet less its clearance each side, a printed
/// diffuser thick (plate, y up), with its 3MF (Jade White, in the middle of
/// the X2D's plate) and filament estimate in words.
///
/// # Errors
/// When the piece has no forward ring, or an offset or meshing fails.
pub fn printed_band(piece: &Piece) -> Result<(ll_mesh::solid::Solid, Vec<u8>, String), String> {
    let s = strip(piece).ok_or("this piece has no forward ring")?;
    let outline = [crate::frame_print::plate_outline(piece)?];
    let (a, w) = (FIT + inner(piece), channel_width(piece, &s));
    let shapes = band_between(&outline, a - RABBET + BAND_FIT, a + w + RABBET - BAND_FIT)?;
    let solid = ll_print::diffuser::panel(shapes, band(piece)).map_err(|e| e.to_string())?;
    let white = ll_print::printer::PLA_BASIC_JADE_WHITE;
    let bed = ll_print::printer::X2D.bed;
    let (lo, hi) = solid.bounds();
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: "ring band".to_owned(),
        solid: &solid,
        material: white.name.to_string(),
        colour: white.colour,
        at: [
            (bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
            0,
        ],
    }])
    .map_err(|e| e.to_string())?;
    let e = ll_print::estimate::filament(&solid, 1, ll_print::diffuser::SOLID, &white);
    let words = format!(
        "about {:.0} g ({:.1} m) of {}, an estimate",
        e.grams, e.metres, white.name
    );
    Ok((solid, bytes, words))
}

/// The ring's length round the channel's centre line, µm.
#[must_use]
pub fn length(piece: &Piece) -> i32 {
    let Some(s) = strip(piece) else {
        return 0;
    };
    let Ok(outline) = crate::frame_print::plate_outline(piece) else {
        return 0;
    };
    let Ok(mid) = offset(&[outline], centre(piece, &s), TOL_FULL) else {
        return 0;
    };
    let Some(ring) = mid.first().and_then(|sh| sh.first()) else {
        return 0;
    };
    let len: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| libm::hypot(f64::from(b.x - a.x), f64::from(b.y - a.y)))
        .sum();
    #[expect(clippy::cast_possible_truncation, reason = "a piece's outline")]
    let len = libm::ceil(len) as i32;
    len
}
