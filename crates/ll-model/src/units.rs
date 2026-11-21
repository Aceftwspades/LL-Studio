//! Lengths: integer micrometres everywhere, millimetres only at the edges
//! (ENGINEERING §4).
//!
//! - User-typed decimals are parsed **exactly** with integer arithmetic and
//!   rounded half away from zero at 1 µm.
//! - `f64` → µm rounds half to even; NaN and infinities are rejected and −0
//!   becomes 0.
//! - Every length fits in ±2³⁰ µm (±1.07 km), so products fit in i64.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Largest magnitude a length may have, in µm (2³⁰).
pub const MAX_UM: i64 = 1 << 30;

/// A length in integer micrometres.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(try_from = "i64", into = "i64")]
pub struct Um(i32);

/// Why a length was rejected.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UnitError {
    /// Outside ±2³⁰ µm.
    #[error("length {0} µm is outside ±{MAX_UM} µm")]
    OutOfRange(i64),
    /// NaN or infinite.
    #[error("length is not a finite number")]
    NotFinite,
    /// Text that isn't a decimal number.
    #[error("`{0}` is not a decimal number")]
    Syntax(String),
}

impl Um {
    /// Zero.
    pub const ZERO: Um = Um(0);

    /// A length from µm, checked against the range.
    pub fn new_checked(um: i64) -> Result<Um, UnitError> {
        if um.abs() > MAX_UM {
            return Err(UnitError::OutOfRange(um));
        }
        i32::try_from(um)
            .map(Um)
            .map_err(|_| UnitError::OutOfRange(um))
    }

    /// The value in µm.
    pub const fn get(self) -> i32 {
        self.0
    }

    /// Converts from millimetres given as `f64`, rounding half to even at 1 µm.
    pub fn from_mm_f64(mm: f64) -> Result<Um, UnitError> {
        if !mm.is_finite() {
            return Err(UnitError::NotFinite);
        }
        let um = (mm * 1000.0).round_ties_even();
        if um.abs() > MAX_UM as f64 {
            return Err(UnitError::OutOfRange(if um > 0.0 {
                MAX_UM + 1
            } else {
                -MAX_UM - 1
            }));
        }
        #[expect(clippy::cast_possible_truncation, reason = "range checked above")]
        let um = um as i64;
        Um::new_checked(um)
    }

    /// The value in millimetres (for display and UI edges only).
    pub fn to_mm_f64(self) -> f64 {
        f64::from(self.0) / 1000.0
    }

    /// Parses a decimal millimetre value exactly, e.g. `"3.175"`, `"-0.0005"`, `"298.5"`.
    ///
    /// Digits beyond the micrometre are rounded half away from zero. A decimal
    /// comma is accepted as well as a point.
    pub fn parse_mm(text: &str) -> Result<Um, UnitError> {
        let t = text.trim();
        let err = || UnitError::Syntax(text.to_owned());
        let (neg, body) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        let (int_part, frac_part) = match body.find(['.', ',']) {
            Some(i) => (&body[..i], &body[i + 1..]),
            None => (body, ""),
        };
        let digits_ok = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if (int_part.is_empty() && frac_part.is_empty())
            || !digits_ok(int_part)
            || !digits_ok(frac_part)
        {
            return Err(err());
        }
        let int_part = int_part.trim_start_matches('0');
        if int_part.len() > 7 {
            return Err(UnitError::OutOfRange(MAX_UM + 1));
        }
        let mut um: i64 = 0;
        for b in int_part.bytes() {
            um = um * 10 + i64::from(b - b'0');
        }
        um *= 1000;
        let frac = frac_part.as_bytes();
        for (i, scale) in [100, 10, 1].iter().enumerate() {
            if let Some(&b) = frac.get(i) {
                um += i64::from(b - b'0') * scale;
            }
        }
        if frac.get(3).is_some_and(|&b| b >= b'5') {
            um += 1; // half away from zero: magnitude rounds up, sign applied after
        }
        Um::new_checked(if neg { -um } else { um })
    }
}

impl TryFrom<i64> for Um {
    type Error = UnitError;
    fn try_from(v: i64) -> Result<Self, Self::Error> {
        Um::new_checked(v)
    }
}

impl From<Um> for i64 {
    fn from(u: Um) -> i64 {
        i64::from(u.0)
    }
}

impl fmt::Display for Um {
    /// Millimetres with exactly three decimals, from integers (no float formatting).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = i64::from(self.0);
        let sign = if v < 0 { "-" } else { "" };
        let a = v.unsigned_abs();
        write!(f, "{sign}{}.{:03} mm", a / 1000, a % 1000)
    }
}

/// A millimetre value at a UI or profile edge; convert to [`Um`] before geometry.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct Mm(pub f64);

impl Mm {
    /// Converts to micrometres (half to even).
    pub fn to_um(self) -> Result<Um, UnitError> {
        Um::from_mm_f64(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn p(s: &str) -> i32 {
        Um::parse_mm(s).unwrap().get()
    }

    #[test]
    fn parses_exact_decimals() {
        assert_eq!(p("3.175"), 3175);
        assert_eq!(p("298.5"), 298_500);
        assert_eq!(p("0,2"), 200);
        assert_eq!(p(".5"), 500);
        assert_eq!(p("12"), 12_000);
        assert_eq!(p("+0.001"), 1);
    }

    #[test]
    fn rounds_half_away_from_zero_at_one_micrometre() {
        assert_eq!(p("0.0005"), 1);
        assert_eq!(p("0.0004999"), 0);
        assert_eq!(p("-0.0005"), -1);
        assert_eq!(p("1.2345"), 1235);
        assert_eq!(p("-1.2345"), -1235);
    }

    #[test]
    fn rejects_bad_text_and_range() {
        for bad in ["", "-", ".", "1.2.3", "1e3", "abc", "1 2", "--1"] {
            assert!(Um::parse_mm(bad).is_err(), "{bad}");
        }
        assert!(Um::parse_mm("1073742").is_err(), "beyond 2^30 µm");
        assert!(Um::parse_mm("1073741.823").is_ok());
    }

    #[test]
    fn float_edges() {
        assert_eq!(
            Um::from_mm_f64(0.0005).unwrap().get(),
            0,
            "half to even: 0.5 µm → 0"
        );
        assert_eq!(Um::from_mm_f64(0.0015).unwrap().get(), 2);
        assert_eq!(Um::from_mm_f64(-0.0).unwrap(), Um::ZERO);
        assert_eq!(Um::from_mm_f64(f64::NAN), Err(UnitError::NotFinite));
        assert!(Um::from_mm_f64(2e6).is_err());
    }

    #[test]
    fn display_uses_integers() {
        assert_eq!(Um::new_checked(-1234).unwrap().to_string(), "-1.234 mm");
        assert_eq!(Um::new_checked(5).unwrap().to_string(), "0.005 mm");
    }

    proptest! {
        #[test]
        fn display_then_parse_round_trips(um in -MAX_UM..=MAX_UM) {
            let u = Um::new_checked(um).unwrap();
            let text = u.to_string();
            let back = Um::parse_mm(text.trim_end_matches(" mm")).unwrap();
            prop_assert_eq!(back, u);
        }

        #[test]
        fn parse_matches_integer_reference(int in 0i64..1_000_000, frac in 0u32..10_000) {
            // Reference: exact rational arithmetic on the 4-digit fraction.
            let text = format!("{int}.{frac:04}");
            let tenths_um = int * 10_000 + i64::from(frac);
            let expected = (tenths_um + 5) / 10;
            prop_assert_eq!(i64::from(Um::parse_mm(&text).unwrap().get()), expected);
        }

        #[test]
        fn serde_round_trip(um in -MAX_UM..=MAX_UM) {
            let u = Um::new_checked(um).unwrap();
            let s = ron::to_string(&u).unwrap();
            prop_assert_eq!(ron::from_str::<Um>(&s).unwrap(), u);
        }
    }
}
