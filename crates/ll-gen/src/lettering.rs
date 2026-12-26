//! **Single-stroke capitals** for lettering too small for outlines: the two
//! sides of an outlined letter 2 mm high are 0.3 mm apart, and burn into one
//! blot. Here the laser draws each stroke once.
//!
//! - **On a grid** 20 units high from the baseline to a capital's top, a
//!   letter is its strokes, and a stroke its corners: `x,y`, or `x,y,r` for
//!   one rounded with that radius, and a `z` where it closes. Rounded corners
//!   on a narrow frame make the O, the C and the S, as on a road sign.
//! - **Accents** stand over a capital made lower for them, so a line of
//!   letters stays as high as its capitals: it's for the middle of a road.
//! - **Spacing** goes by how far apart two letters are at five heights, not
//!   by their widths, so an A tucks in beside a V.
//! - **Letters:** Latin with the accents of Europe's languages, Cyrillic and
//!   Greek, all as capitals.

use crate::sides;

/// How high a capital is on the grid.
const HIGH: f64 = 20.0;

/// How much of that is left of one with an accent over it.
const LOWERED: f64 = 0.78;

/// The space between words, on the grid.
const SPACE: f64 = 15.0;

/// How far apart two letters are on the whole, on the grid.
const EVEN: f64 = 7.5;

/// And at least, where they come nearest: a burnt line is two or three units
/// wide at the smallest size.
const LEAST: f64 = 5.0;

/// Room beside a letter counts up to here (beside the foot of a T).
const OPEN: f64 = 8.0;

/// The heights at which letters are looked at beside each other.
const LEVELS: usize = 5;

/// Each letter: how wide it is, and its strokes.
#[rustfmt::skip]
const LETTERS: &[(char, f64, &str)] = &[
    ('A', 14.0, "0,0 7,20 14,0;2.45,7 11.55,7"),
    ('B', 12.0, "0,10.5 0,20 10.6,20,4.75 10.6,10.5,4.75 0,10.5 0,0 12,0,5.25 12,10.5,5.25 5.85,10.5"),
    ('C', 12.0, "12,14 12,20,6 0,20,6 0,0,6 12,0,6 12,6"),
    ('D', 12.5, "0,0 0,20 12.5,20,6.5 12.5,0,6.5 z"),
    ('E', 10.5, "10.5,20 0,20 0,0 10.5,0;0,10.5 9,10.5"),
    ('F', 10.0, "10,20 0,20 0,0;0,10.5 9,10.5"),
    ('G', 12.0, "12,14 12,20,6 0,20,6 0,0,6 12,0,6 12,9 6.5,9"),
    ('H', 12.0, "0,0 0,20;12,0 12,20;0,10.5 12,10.5"),
    ('I', 0.0, "0,0 0,20"),
    ('J', 8.5, "8.5,20 8.5,0,4.25 0,0,4.25 0,4.5"),
    ('K', 12.5, "0,0 0,20;12,20 0,8;4.3,12.3 12.5,0"),
    ('L', 10.0, "0,20 0,0 10,0"),
    ('M', 15.0, "0,0 0,20 7.5,6 15,20 15,0"),
    ('N', 12.5, "0,0 0,20 12.5,0 12.5,20"),
    ('O', 12.5, "0,0,6.25 0,20,6.25 12.5,20,6.25 12.5,0,6.25 z"),
    ('P', 11.8, "0,0 0,20 11.8,20,5.5 11.8,9,5.5 0,9"),
    ('Q', 12.5, "0,0,6.25 0,20,6.25 12.5,20,6.25 12.5,0,6.25 z;7.5,5 13,-1"),
    ('R', 12.3, "0,0 0,20 11.8,20,5.25 11.8,9.5,5.25 0,9.5;6.4,9.5 12.3,0"),
    ('S', 11.5, "11.5,15.25 11.5,20,4.75 0,20,4.75 0,10.5,4.75 11.5,10.5,5.25 11.5,0,5.25 0,0,5.25 0,5.25"),
    ('T', 13.0, "0,20 13,20;6.5,20 6.5,0"),
    ('U', 12.0, "0,20 0,0,6 12,0,6 12,20"),
    ('V', 13.5, "0,20 6.75,0 13.5,20"),
    ('W', 19.0, "0,20 4.75,0 9.5,18 14.25,0 19,20"),
    ('X', 12.5, "0,0 12.5,20;0,20 12.5,0"),
    ('Y', 13.0, "0,20 6.5,9.5 13,20;6.5,9.5 6.5,0"),
    ('Z', 12.0, "0,20 12,20 0,0 12,0"),
    ('0', 11.5, "0,0,5.75 0,20,5.75 11.5,20,5.75 11.5,0,5.75 z"),
    ('1', 5.0, "0,15.5 5,20 5,0"),
    ('2', 12.0, "0,14.25 0,20,5.75 11.5,20,5.75 11.5,11.5,4 0,0 12,0"),
    ('3', 11.5, "0,15.25 0,20,4.75 11,20,4.75 11,10.5,4.75 4.5,10.5;6.25,10.5 11.5,10.5,5.25 11.5,0,5.25 0,0,5.25 0,5.25"),
    ('4', 12.5, "9,0 9,20 0,6 12.5,6"),
    ('5', 11.5, "10.5,20 0.8,20 0.8,12.2 11.5,12.2,6 11.5,0,6 0,0,5.5 0,5.5"),
    ('6', 11.8, "0,0,5.9 0,11.8,5.9 11.8,11.8,5.9 11.8,0,5.9 z;8.2,20 0.99,9.17"),
    ('7', 12.0, "0,20 12,20 4.5,0"),
    ('8', 11.5, "1,10.6,4.7 1,20,4.7 10.5,20,4.7 10.5,10.6,4.7 z;0,0,5.3 0,10.6,5.3 11.5,10.6,5.3 11.5,0,5.3 z"),
    ('9', 11.8, "0,8.2,5.9 0,20,5.9 11.8,20,5.9 11.8,8.2,5.9 z;3.6,0 10.81,10.83"),
    ('-', 6.5, "0,9 6.5,9"),
    ('–', 10.0, "0,9 10,9"),
    ('.', 0.0, "0,0 0,1.6"),
    (',', 0.8, "0.8,1.5 0,-2.5"),
    ('\'', 0.0, "0,20 0,15.5"),
    ('"', 3.2, "0,20 0,15.5;3.2,20 3.2,15.5"),
    ('/', 8.0, "0,-1 8,21"),
    ('&', 13.0, "13,0 2.6,14.6,2.5 2.6,20,3.4 9.6,20,3.4 9.6,13.6,3 0,8,3.4 0,0,4.9 10.6,0,5 13,8.5"),
    ('(', 3.5, "3.5,22 0,17,7 0,3,7 3.5,-2"),
    (')', 3.5, "0,22 3.5,17,7 3.5,3,7 0,-2"),
    (':', 0.0, "0,2 0,3.6;0,11 0,12.6"),
    ('+', 10.0, "0,9 10,9;5,4 5,14"),
    ('·', 0.0, "0,9 0,10.6"),
    ('#', 14.0, "3,0 5,20;9,0 11,20;0,6.5 13,6.5;1,13.5 14,13.5"),
    ('º', 5.2, "0,14.8,2.6 0,20,2.6 5.2,20,2.6 5.2,14.8,2.6 z"),
    ('!', 0.0, "0,20 0,6;0,1.6 0,0"),
    ('Æ', 19.0, "0,0 8.5,20 19,20;9,20 9,0 19,0;9,10.5 17.5,10.5;3,7 9,7"),
    ('Œ', 20.0, "10,20 0,20,6.25 0,0,6.25 10,0;20,20 10,20 10,0 20,0;10,10.5 18.5,10.5"),
    ('Ø', 12.5, "0,0,6.25 0,20,6.25 12.5,20,6.25 12.5,0,6.25 z;-0.5,-0.8 13,20.8"),
    ('Ł', 10.0, "0,20 0,0 10,0;-2.5,7.5 5,12.5"),
    ('Đ', 12.5, "0,0 0,20 12.5,20,6.5 12.5,0,6.5 z;-2.5,10.3 5.5,10.3"),
    ('Þ', 11.8, "0,0 0,20;0,15.5 11.8,15.5,5.25 11.8,5,5.25 0,5"),
    ('Ħ', 12.0, "0,0 0,20;12,0 12,20;0,9.5 12,9.5;-2,15 14,15"),
    ('Ə', 12.0, "0,14 0,20,6 12,20,6 12,0,6 0,0,6 0,10 12,10"),
    ('Б', 12.0, "11,20 0,20 0,0 12,0,5.75 12,11.5,5.75 0,11.5"),
    ('Г', 10.0, "0,0 0,20 10,20"),
    ('Ґ', 10.0, "0,0 0,17.5 10,17.5 10,21"),
    ('Д', 14.0, "0,-3 0,0 14,0 14,-3;2,0 4.2,20 12,20 12,0"),
    ('Ж', 16.0, "8,0 8,20;0,20 16,0;0,0 16,20"),
    ('И', 12.5, "0,20 0,0 12.5,20 12.5,0"),
    ('Л', 12.5, "0,0 4.6,20 12.5,20 12.5,0"),
    ('П', 12.0, "0,0 0,20 12,20 12,0"),
    ('У', 13.0, "0,20 6.8,7.6;13,20 3,0"),
    ('Ф', 16.0, "8,0 8,20;0,4,6 0,16.5,6 16,16.5,6 16,4,6 z"),
    ('Ц', 14.0, "0,20 0,0 14,0 14,-3;12,0 12,20"),
    ('Ч', 11.5, "0,20 0,8.5,5 11.5,8.5;11.5,20 11.5,0"),
    ('Ш', 16.0, "0,20 0,0 16,0 16,20;8,0 8,20"),
    ('Щ', 18.0, "0,20 0,0 18,0 18,-3;8,0 8,20;16,0 16,20"),
    ('Ъ', 14.5, "0,20 4,20 4,0 14.5,0,5.5 14.5,11,5.5 4,11"),
    ('Ы', 14.5, "0,20 0,0 10,0,5.5 10,11,5.5 0,11;14.5,0 14.5,20"),
    ('Ь', 11.5, "0,20 0,0 11.5,0,5.5 11.5,11,5.5 0,11"),
    ('Э', 12.0, "0,14 0,20,6 12,20,6 12,0,6 0,0,6 0,6;4.5,10.3 12,10.3"),
    ('Є', 12.0, "12,14 12,20,6 0,20,6 0,0,6 12,0,6 12,6;0,10.3 7.5,10.3"),
    ('Ю', 17.5, "0,0 0,20;0,10.3 5.5,10.3;5.5,0,6 5.5,20,6 17.5,20,6 17.5,0,6 z"),
    ('Я', 12.3, "12.3,0 12.3,20 0.5,20,5.25 0.5,9.5,5.25 12.3,9.5;5.9,9.5 0,0"),
    ('Ћ', 12.5, "0,20 11,20;3.5,20 3.5,0;3.5,12 12.5,12,5 12.5,0"),
    ('Ђ', 12.5, "0,20 11,20;3.5,20 3.5,0;3.5,12 12.5,12,5.5 12.5,0,5.5 8,0"),
    ('Џ', 12.0, "0,20 0,0 12,0 12,20;6,0 6,-3"),
    ('Љ', 19.0, "0,0 3.6,20 9.5,20 9.5,0 19,0,5.5 19,11,5.5 9.5,11"),
    ('Њ', 20.0, "0,0 0,20;0,11 20,11,5.5 20,0,5.5 11,0 11,20"),
    ('Δ', 14.0, "0,0 7,20 14,0 z"),
    ('Θ', 12.5, "0,0,6.25 0,20,6.25 12.5,20,6.25 12.5,0,6.25 z;3.5,10 9,10"),
    ('Λ', 14.0, "0,0 7,20 14,0"),
    ('Ξ', 11.0, "0,20 11,20;1.2,10.3 9.8,10.3;0,0 11,0"),
    ('Σ', 12.0, "12,20 0,20 7,10.3 0,0 12,0"),
    ('Ψ', 15.0, "0,20 0,6,6.5 15,6,6.5 15,20;7.5,20 7.5,0"),
    ('Ω', 14.0, "0,0 4.8,0 4.8,2.6 0.4,6.5,5 0.4,20,6.6 13.6,20,6.6 13.6,6.5,5 9.2,2.6 9.2,0 14,0"),
];

/// Letters that look like others, and those.
const ALIKE: &[(&str, &str)] = &[
    ("АВЕКМНОРСТХІЈЅ", "ABEKMHOPCTXIJS"),
    ("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧ", "ABEZHIKMNOPTYX"),
    ("ΓΠΦЗ", "ГПФ3"),
    ("ΆΈΉΊΌΎΏ", "AEHIOYΩ"),
    ("Ð—‐‑’‘`´“”„«»•", "Đ–--''''\"\"\"\"\"·"),
];

/// Letters with a mark, what they are without it, and the mark: strokes from
/// the letter's middle (or its foot, for a tail).
const MARKED: &[(&str, &str, &str)] = &[
    ("ÁÉÍÓÚÝĆĹŃŔŚŹЃЌ", "AEIOUYCLNRSZГК", "-0.6,17.3 2.2,21"),
    ("ÀÈÌÒÙẀ", "AEIOUW", "0.6,17.3 -2.2,21"),
    ("ÂÊÎÔÛĈĜĤĴŜŴŶ", "AEIOUCGHJSWY", "-3,17.6 0,20.8 3,17.6"),
    ("ČĎĚĽŇŘŠŤŽǦ", "CDELNRSTZG", "-3,20.8 0,17.6 3,20.8"),
    (
        "ÄËÏÖÜŸЁЇ",
        "AEIOUYEI",
        "-2.9,17.9 -2.9,19.8;2.9,17.9 2.9,19.8",
    ),
    (
        "ÃÑÕĨŨ",
        "ANOIU",
        "-3.8,17.9 -1.8,20.3,1.4 1.8,17.7,1.4 3.8,20.1",
    ),
    ("ÅŮ", "AU", "-2,17,2 -2,21,2 2,21,2 2,17,2 z"),
    ("ŐŰ", "OU", "-2.8,17.3 -0.6,21;1.2,17.3 3.4,21"),
    ("ĂĞŬŎЙЎ", "AGUOИУ", "-3,20.8 -3,17.6,3 3,17.6,3 3,20.8"),
    ("ĀĒĪŌŪ", "AEIOU", "-3.4,19 3.4,19"),
    ("ĊĖĠİŻ", "CEGIZ", "0,17.9 0,19.8"),
];

/// Letters with a mark under them, as [`MARKED`].
const UNDER: &[(&str, &str, &str)] = &[
    ("ÇŞŢȘȚĢĶĻŅ", "CSTSTGKLN", "0.5,-1.3 -0.7,-3.8"),
    ("ĄĘĮŲ", "AEIU", "0,0 1.6,-1.6,1 -1.2,-3.6"),
];

/// A line the laser draws in one go, µm: closed if it ends where it begins.
pub type Stroke = Vec<(f64, f64)>;

/// A letter in a line of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    /// How far along the line its left edge is, µm.
    pub at: f64,
    /// How wide it is, µm (an I: nothing).
    pub wide: f64,
    /// Its strokes, from its left edge on the baseline, y up.
    pub strokes: Vec<Stroke>,
}

/// Words in a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its letters, from the left.
    pub letters: Vec<Letter>,
    /// From the first one's left edge to the last one's right, µm.
    pub width: f64,
}

/// The letter that stands where `c` does in `from`, of those in `to`.
fn swapped(c: char, from: &str, to: &str) -> Option<char> {
    let k = from.chars().position(|f| f == c)?;
    to.chars().nth(k)
}

/// What `strokes` say, `lower` as high, moved right by `right`, with `unit`
/// µm to a unit.
fn drawn(strokes: &str, (lower, right): (f64, f64), unit: f64) -> Vec<Stroke> {
    let one = |stroke: &str| {
        let (path, closed) = match stroke.strip_suffix(" z") {
            Some(path) => (path, true),
            None => (stroke, false),
        };
        let corners: Vec<(f64, f64, f64)> = path
            .split_whitespace()
            .filter_map(|corner| {
                let mut v = corner.split(',').map(|n| n.parse::<f64>().ok());
                let (x, y) = (v.next()??, v.next()??);
                let r = v.next().flatten().unwrap_or(0.0);
                Some(((x + right) * unit, y * lower * unit, r * unit))
            })
            .collect();
        rounded(&corners, closed)
    };
    strokes.split(';').map(one).collect()
}

/// A stroke by its corners, each rounded with its radius, or with what there's
/// room for beside the next one.
fn rounded(corners: &[(f64, f64, f64)], closed: bool) -> Vec<(f64, f64)> {
    let n = corners.len();
    let way = |i: usize| {
        let (a, b) = (corners[i % n], corners[(i + 1) % n]);
        (b.0 - a.0, b.1 - a.1)
    };
    let long = |i: usize| libm::hypot(way(i).0, way(i).1);
    let end = |i: usize| !closed && (i == 0 || i == n - 1);
    // How far it turns at a corner, and how far from there the rounding
    // starts.
    let turn = |i: usize| {
        let (u, v) = (way((i + n - 1) % n), way(i));
        libm::atan2(u.0 * v.1 - u.1 * v.0, u.0 * v.0 + u.1 * v.1)
    };
    let mut back: Vec<f64> = (0..n)
        .map(|i| {
            if end(i) || corners[i].2 <= 0.0 {
                0.0
            } else {
                corners[i].2 * libm::tan(turn(i).abs() / 2.0)
            }
        })
        .collect();
    let mut room = vec![1.0_f64; n];
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        if back[i] + back[j] > long(i) {
            let k = long(i) / (back[i] + back[j]);
            room[i] = room[i].min(k);
            room[j] = room[j].min(k);
        }
    }
    for (b, k) in back.iter_mut().zip(&room) {
        *b *= k;
    }
    let mut out = Vec::new();
    for i in 0..n {
        let (x, y, _) = corners[i];
        if back[i] <= 0.0 {
            out.push((x, y));
            continue;
        }
        let (u, l, t) = (way((i + n - 1) % n), long((i + n - 1) % n), turn(i));
        let r = back[i] / libm::tan(t.abs() / 2.0);
        let from = (x - u.0 / l * back[i], y - u.1 / l * back[i]);
        // The middle of the rounding is on the side it turns to.
        let side = t.signum() * r / l;
        let c = (from.0 - u.1 * side, from.1 + u.0 * side);
        let start = libm::atan2(from.1 - c.1, from.0 - c.0);
        let sides = sides::of_arc(r, t);
        for k in 0..=sides {
            let a = start + t * f64::from(k) / f64::from(sides);
            out.push((c.0 + r * libm::cos(a), c.1 + r * libm::sin(a)));
        }
    }
    if let (true, Some(&first)) = (closed, out.first()) {
        out.push(first);
    }
    out
}

/// A capital's width and strokes, with `unit` µm to a unit of the grid.
fn letter(c: char, unit: f64) -> Option<(f64, Vec<Stroke>)> {
    let plain = |c: char| {
        let c = ALIKE.iter().find_map(|(of, is)| swapped(c, of, is));
        let known = |c: char| LETTERS.iter().find(|l| l.0 == c);
        (c, known)
    };
    let find = |c: char| {
        let (alike, known) = plain(c);
        known(c).or_else(|| known(alike?))
    };
    if let Some((_, wide, strokes)) = find(c) {
        return Some((wide * unit, drawn(strokes, (1.0, 0.0), unit)));
    }
    let over = MARKED
        .iter()
        .find_map(|(of, is, mark)| Some((swapped(c, of, is)?, mark)));
    if let Some((base, mark)) = over {
        let (_, wide, strokes) = find(base)?;
        // An I has to be as wide as what's over it.
        let (wide, right) = if *wide > 0.0 {
            (*wide, 0.0)
        } else {
            (4.4, 2.2)
        };
        // (An L has its stem at the left.)
        let middle = if base == 'L' { 3.0 } else { wide / 2.0 };
        let mut out = drawn(strokes, (LOWERED, right), unit);
        out.extend(drawn(mark, (1.0, middle), unit));
        return Some((wide * unit, out));
    }
    let under = UNDER
        .iter()
        .enumerate()
        .find_map(|(k, (of, is, mark))| Some((swapped(c, of, is)?, mark, k)));
    let (base, mark, tail) = under?;
    let (_, wide, strokes) = find(base)?;
    let foot = if tail > 0 { wide - 0.5 } else { wide / 2.0 };
    let mut out = drawn(strokes, (1.0, 0.0), unit);
    out.extend(drawn(mark, (1.0, foot), unit));
    Some((wide * unit, out))
}

/// How far a letter's strokes are from its left and its right edge at each of
/// the [`LEVELS`], in units.
fn beside(wide: f64, strokes: &[Vec<(f64, f64)>], unit: f64) -> [(f64, f64); LEVELS] {
    let mut out = [(HIGH, HIGH); LEVELS];
    let step = HIGH * unit / 5.0;
    for s in strokes.iter().flat_map(|s| s.windows(2)) {
        let (a, b) = if s[0].1 <= s[1].1 {
            (s[0], s[1])
        } else {
            (s[1], s[0])
        };
        for (k, out) in (0_u32..).zip(&mut out) {
            let (lo, hi) = (step * f64::from(k), step * f64::from(k + 1));
            // (What's over or under the capitals counts with the ends.)
            let lo = if k == 0 { f64::MIN } else { lo };
            let hi = if k == 4 { f64::MAX } else { hi };
            if b.1 < lo || a.1 > hi {
                continue;
            }
            let x = |y: f64| {
                let t = if b.1 > a.1 {
                    (y - a.1) / (b.1 - a.1)
                } else {
                    0.0
                };
                a.0 + (b.0 - a.0) * t.clamp(0.0, 1.0)
            };
            // Level strokes are as wide as they are long.
            let ends = if b.1 > a.1 {
                [x(lo.max(a.1)), x(hi.min(b.1))]
            } else {
                [a.0, b.0]
            };
            for x in ends {
                out.0 = out.0.min(x / unit);
                out.1 = out.1.min((wide - x) / unit);
            }
        }
    }
    out
}

/// How much room goes between two letters, in units: evenly much on the whole,
/// and nowhere too little.
fn between(a: &[(f64, f64); LEVELS], b: &[(f64, f64); LEVELS]) -> f64 {
    let apart = |i: usize, j: usize| a[i].1 + b[j].0;
    let of_all = (0..LEVELS).map(|i| apart(i, i).min(OPEN)).sum::<f64>() / 5.0;
    let level = (0..LEVELS).map(|i| apart(i, i)).fold(f64::MAX, f64::min);
    let aslant = (1..LEVELS)
        .map(|i| apart(i - 1, i).min(apart(i, i - 1)))
        .fold(f64::MAX, f64::min);
    (EVEN - of_all).max(LEAST - level).max(LEAST - 1.0 - aslant)
}

/// `text` in capitals `cap` µm high.
///
/// # Errors
/// The first letter there's no drawing of.
pub fn line(text: &str, cap: f64) -> Result<Line, char> {
    let unit = cap / HIGH;
    let mut letters: Vec<Letter> = Vec::new();
    let mut x = 0.0;
    let mut last: Option<[(f64, f64); LEVELS]> = None;
    for c in text.to_uppercase().replace('ẞ', "SS").chars() {
        if c.is_whitespace() {
            if last.take().is_some() {
                x += SPACE * unit;
            }
            continue;
        }
        let (wide, strokes) = letter(c, unit).ok_or(c)?;
        let own = beside(wide, &strokes, unit);
        if let Some(last) = &last {
            x += between(last, &own) * unit;
        }
        last = Some(own);
        letters.push(Letter {
            at: x,
            wide,
            strokes,
        });
        x += wide;
    }
    let width = letters.last().map_or(0.0, |l| l.at + l.wide);
    Ok(Line { letters, width })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter there is.
    fn all() -> impl Iterator<Item = char> {
        let of = |t: &'static [(&str, &str, &str)]| t.iter().flat_map(|m| m.0.chars());
        let plain = LETTERS.iter().map(|l| l.0);
        let alike = ALIKE.iter().flat_map(|a| a.0.chars());
        plain.chain(alike).chain(of(MARKED)).chain(of(UNDER))
    }

    #[test]
    fn every_letter_is_drawn_within_its_height_and_width() {
        for (of, is, _) in MARKED.iter().chain(UNDER) {
            assert_eq!(of.chars().count(), is.chars().count(), "{of}");
        }
        for (of, is) in ALIKE {
            assert_eq!(of.chars().count(), is.chars().count(), "{of}");
        }
        for c in all() {
            let l = line(&c.to_string(), 2_000.0);
            let Ok(l) = l else {
                unreachable!("{c} isn't drawn")
            };
            let ink: Vec<(f64, f64)> = l.letters[0].strokes.iter().flatten().copied().collect();
            assert!(l.letters[0].strokes.iter().all(|s| s.len() > 1), "{c}");
            for (x, y) in ink {
                assert!((-300.0..=l.width + 300.0).contains(&x), "{c}: {x} across");
                assert!((-400.0..=2_200.0).contains(&y), "{c}: {y} up");
            }
        }
    }

    #[test]
    fn a_name_is_lettered_in_capitals_or_told_why_not() {
        // A German sharp s is two letters.
        let l = line("Hauptstraße", 2_000.0).unwrap();
        assert_eq!(l.letters.len(), "HAUPTSTRASSE".len());
        assert_eq!(line("東京", 2_000.0), Err('東'));
        // Any space is one between words, and none hangs off the end.
        let (a, b) = (line("High  Street ", 2_000.0), line("HIGH STREET", 2_000.0));
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!((a.width - b.width).abs() < SPACE * 100.0 + 1.0);
        assert_eq!(b.letters.len(), 10);
        // About as wide as a road sign has it.
        assert!((15_000.0..22_000.0).contains(&b.width), "{}", b.width);
    }

    #[test]
    fn letters_stand_evenly_and_never_touch() {
        let gap = |pair: &str| {
            let l = line(pair, 2_000.0).unwrap();
            (l.letters[1].at - l.letters[0].at - l.letters[0].wide) / 100.0
        };
        // Straight sides are farther apart than round ones, and an A tucks in
        // beside a V.
        assert!((gap("HH") - EVEN).abs() < 0.01, "{}", gap("HH"));
        assert!(gap("OO") < gap("HH"), "{}", gap("OO"));
        assert!(gap("AV") < EVEN / 2.0, "{}", gap("AV"));
        for a in all() {
            for b in all() {
                let l = line(&format!("{a}{b}"), 2_000.0).unwrap();
                let points = |k: usize| {
                    let l = &l.letters[k];
                    l.strokes.iter().flatten().map(|p| (p.0 + l.at, p.1))
                };
                for p in points(0) {
                    for q in points(1) {
                        let d = libm::hypot(p.0 - q.0, p.1 - q.1);
                        assert!(d > 250.0, "{a}{b}: {d} µm apart");
                    }
                }
            }
        }
    }

    #[test]
    fn a_rounded_corner_keeps_within_its_room() {
        // An S made lower for its accent has less room for its bowls.
        for c in ["S", "Ś", "8", "Ğ"] {
            let l = line(c, 20_000.0).unwrap();
            for s in &l.letters[0].strokes {
                for p in s.windows(3) {
                    let (u, v) = (
                        (p[1].0 - p[0].0, p[1].1 - p[0].1),
                        (p[2].0 - p[1].0, p[2].1 - p[1].1),
                    );
                    // It never turns back on itself.
                    let dot = u.0 * v.0 + u.1 * v.1;
                    assert!(dot >= -1.0, "{c}: {p:?}");
                }
            }
        }
    }
}
