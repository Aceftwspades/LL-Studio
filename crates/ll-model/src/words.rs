//! Counts and sizes put into words for people.

use core::fmt::Display;

/// `n` of something: "1 sheet", "3 sheets", "2 boxes".
#[must_use]
pub fn count<N: Copy + Display + PartialEq + From<u8>>(n: N, one: &str) -> String {
    let s = if n == N::from(1) {
        ""
    } else if ["s", "x", "ch", "sh"].iter().any(|e| one.ends_with(e)) {
        "es"
    } else {
        "s"
    };
    format!("{n} {one}{s}")
}

/// µm as mm to the nearest 0.1 ("120", "84.5"), as finely as a size is
/// measured; what's cut stays exact.
#[must_use]
pub fn tenths(um: i32) -> String {
    let t = (i64::from(um) + 50).div_euclid(100);
    let (sign, t) = (if t < 0 { "−" } else { "" }, t.unsigned_abs());
    if t % 10 == 0 {
        format!("{sign}{}", t / 10)
    } else {
        format!("{sign}{}.{}", t / 10, t % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals_are_words() {
        assert_eq!(count(1, "sheet"), "1 sheet");
        assert_eq!(count(0_usize, "sheet"), "0 sheets");
        assert_eq!(count(2_i32, "patch"), "2 patches");
        assert_eq!(count(3_u32, "box"), "3 boxes");
    }

    #[test]
    fn sizes_are_told_to_a_tenth() {
        let told = [120_000, 300_762, 84_449, 84_450, 50, 49, 0, -1_250].map(tenths);
        assert_eq!(
            told,
            ["120", "300.8", "84.4", "84.5", "0.1", "0", "0", "−1.2"]
        );
    }
}
