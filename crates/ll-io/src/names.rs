//! File and folder names from what a piece is called.
//!
//! One rule for every system, so a project saved on a Mac opens under the
//! same name on Windows.

/// The longest name made, in bytes (most file systems stop at 255; this
/// leaves room for an extension and a number).
const LONGEST: usize = 180;

/// `title` as a file or folder name that Windows, macOS and Linux all take:
/// no separators or reserved characters, no leading dot (hidden) or trailing
/// dot or space (Windows drops them), never a Windows device name, never
/// empty.
#[must_use]
pub fn safe_name(title: &str) -> String {
    let swapped = title.replace(": ", " - ");
    let mut out = String::new();
    for c in swapped.chars() {
        let c = match c {
            '/' | '\\' | ':' | '|' => '-',
            '"' => '\'',
            '*' | '?' | '<' | '>' => '_',
            c if c.is_control() => ' ',
            c => c,
        };
        if out.len() + c.len_utf8() > LONGEST {
            break;
        }
        out.push(c);
    }
    let name = out
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        return "Untitled".to_owned();
    }
    // `CON`, and also `con.anything`, open a device on Windows.
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_ascii_uppercase();
    let numbered = |p: &str| {
        upper
            .strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && n.chars().all(|c| ('1'..='9').contains(&c)))
    };
    if ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str()) || numbered("COM") || numbered("LPT")
    {
        return format!("_{name}");
    }
    name.to_owned()
}

/// `base`, or `base 2`, `base 3`, …: the first that isn't `taken`. One
/// that's numbered so already is counted on from: after `Lace 2` comes
/// `Lace 3`, not `Lace 2 2`.
#[must_use]
pub fn free_name(base: &str, taken: &dyn Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    // A year at the end of a name isn't such a number.
    let numbered = |(name, n): (_, &str)| {
        let k = n.parse::<u32>().ok()?;
        ((2..100).contains(&k) && k.to_string() == n).then_some((name, k + 1))
    };
    let (name, from) = base
        .rsplit_once(' ')
        .and_then(numbered)
        .unwrap_or((base, 2));
    (from..)
        .map(|n| format!("{name} {n}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| base.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_work_on_every_system() {
        for (title, name) in [
            ("Lotus Mandala", "Lotus Mandala"),
            ("Street map: Gridton", "Street map - Gridton"),
            ("a/b\\c:d|e", "a-b-c-d-e"),
            ("What? \"Really\" <1*2>", "What_ 'Really' _1_2_"),
            ("  ..hidden. . ", "hidden"),
            ("Søren & Zoë 花", "Søren & Zoë 花"),
            ("", "Untitled"),
            ("...", "Untitled"),
            ("con", "_con"),
            ("NUL.txt", "_NUL.txt"),
            ("com7", "_com7"),
            ("Com 7", "Com 7"),
            ("Compass", "Compass"),
            ("tab\there\n", "tab here"),
        ] {
            assert_eq!(safe_name(title), name, "{title:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_between_letters() {
        let name = safe_name(&"花".repeat(200));
        assert!(name.len() <= LONGEST);
        assert!(name.chars().all(|c| c == '花'));
    }

    #[test]
    fn a_safe_name_stays_as_it_is() {
        for title in ["Street map: X", "con", "..a", "x/y"] {
            let once = safe_name(title);
            assert_eq!(safe_name(&once), once);
        }
    }

    #[test]
    fn a_taken_name_gets_the_next_number() {
        let taken = ["Lace", "Lace 2"];
        let free = |b: &str| free_name(b, &|n| taken.contains(&n));
        assert_eq!(free("Rose"), "Rose");
        assert_eq!(free("Lace"), "Lace 3");
        assert_eq!(free("Lace 2"), "Lace 3");
        assert_eq!(free("Lace 7"), "Lace 7", "it's free");
        let all = |b: &str| free_name(b, &|n| n == b);
        assert_eq!(all("Wedding 2024"), "Wedding 2024 2");
        assert_eq!(all("7 layers"), "7 layers 2");
        assert_eq!(all("Lace 02"), "Lace 02 2");
        assert_eq!(all("2"), "2 2");
    }
}
