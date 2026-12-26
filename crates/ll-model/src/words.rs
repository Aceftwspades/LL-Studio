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

/// An area in µm² as square centimetres: "0.8 cm²", whole ones from ten up
/// ("112 cm²").
#[must_use]
pub fn square_cm(um2: i64) -> String {
    let tenths = (um2 + 5_000_000) / 10_000_000;
    if tenths < 100 {
        format!("{}.{} cm²", tenths / 10, tenths % 10)
    } else {
        format!("{} cm²", tenths / 10)
    }
}

/// Several things in a row: "Oak", "Oak and Walnut", "Oak, Cherry and
/// Walnut"; nothing for none.
#[must_use]
pub fn all_of(things: &[impl AsRef<str>]) -> String {
    let Some((last, others)) = things.split_last() else {
        return String::new();
    };
    let last = last.as_ref();
    if others.is_empty() {
        return last.to_owned();
    }
    let others: Vec<&str> = others.iter().map(AsRef::as_ref).collect();
    format!("{} and {last}", others.join(", "))
}

/// A wood's name without the thickness it ends with: "Walnut" for "Walnut
/// 3 mm".
#[must_use]
pub fn without_thickness(wood: &str) -> &str {
    wood.strip_suffix(" mm")
        .map(|n| n.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
        .filter(|n| n.ends_with(' ') && !n.trim().is_empty())
        .map_or(wood, str::trim_end)
}

/// `words` with a capital.
#[must_use]
pub fn capital(words: &str) -> String {
    let mut rest = words.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    first.chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_starts_with_a_capital() {
        for (words, are) in [("cells 14 mm", "Cells 14 mm"), ("été", "Été"), ("", "")] {
            assert_eq!(capital(words), are);
        }
    }

    #[test]
    fn a_wood_without_its_thickness() {
        for (name, short) in [
            ("Walnut 3 mm", "Walnut"),
            ("Oak 3.2 mm", "Oak"),
            ("1/8 in Baltic birch ply", "1/8 in Baltic birch ply"),
            ("Walnut 3 mm, my batch", "Walnut 3 mm, my batch"),
            ("3 mm", "3 mm"),
            ("Ply3 mm", "Ply3 mm"),
        ] {
            assert_eq!(without_thickness(name), short);
        }
    }

    #[test]
    fn plurals_are_words() {
        assert_eq!(count(1, "sheet"), "1 sheet");
        assert_eq!(count(0_usize, "sheet"), "0 sheets");
        assert_eq!(count(2_i32, "patch"), "2 patches");
        assert_eq!(count(3_u32, "box"), "3 boxes");
    }

    #[test]
    fn areas_are_told_in_square_centimetres() {
        let told = [0, 4_000_000, 80_000_000, 960_000_000, 11_290_000_000].map(square_cm);
        assert_eq!(
            told,
            ["0.0 cm²", "0.0 cm²", "0.8 cm²", "9.6 cm²", "112 cm²"]
        );
    }

    #[test]
    fn a_row_of_things_ends_with_and() {
        assert_eq!(all_of(&[""; 0]), "");
        assert_eq!(all_of(&["Oak"]), "Oak");
        assert_eq!(all_of(&["Oak", "Walnut"]), "Oak and Walnut");
        assert_eq!(all_of(&["1", "3", "5"]), "1, 3 and 5");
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
