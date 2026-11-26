//! `ll-cli test-cut form` and `ll-cli test-cut results`: the results sheet
//! for the mini test cut (a plain text file, values in mm) and its parser.
//! The mapping to profile values is `ll_model::calibration`.

use ll_model::calibration::TestResults;

/// The fill-in sheet.
pub(crate) const FORM: &str = "\
# LL Studio mini test-cut results. Values in mm; leave anything you didn't
# measure blank. Measure on the cut test, as it lay on the bed:
# X = left <-> right, Y = front <-> back. Then run
#   ll-cli test-cut results THIS_FILE --material ID
# (`ll-cli profiles` lists the material ids).

# 1 Kerf squares (10 mm). Left square = hole cut, right square = outline cut.
#   part      = the dropped square, outside jaws
#   hole_top  = the opening, inside jaws, just below the top surface
#   hole_back = the opening, inside jaws, from the back
holes_x_part =
holes_x_hole_top =
holes_x_hole_back =
holes_y_part =
holes_y_hole_top =
holes_y_hole_back =
outlines_x_part =
outlines_x_hole_top =
outlines_x_hole_back =
outlines_y_part =
outlines_y_hole_top =
outlines_y_hole_back =

# No calipers? 9 Kerf comb: push the strips (not flipped) to one end and
# measure the gap with feeler gauges or drill bits, at the bottom face and at
# the top face. Used for holes when the squares above are blank.
comb_gap_bottom =
comb_gap_top =
# Or 2 Peg and slots: the tightest slot the peg slides into (A, B, C or D).
peg_slot =

# 8 Serpentine: the speed (mm/s) and passes at which it cut through everywhere.
speed =
passes =

# 4 Walls: the thinnest that survived in each set (mm).
wall_along_grain =
wall_across_grain =

# 3 Holes: the smallest that dropped out (diameter, mm).
smallest_hole =
";

fn um(key: &str, v: &str) -> Result<i32, String> {
    let ok = !v.is_empty()
        && v.chars().filter(|c| *c == '.').count() <= 1
        && v.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !ok {
        return Err(format!("{key}: `{v}` isn't a number of mm"));
    }
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    if frac.len() > 3 {
        return Err(format!("{key}: use at most 3 decimals (0.001 mm)"));
    }
    let int: i32 = if int.is_empty() {
        0
    } else {
        int.parse()
            .map_err(|_| format!("{key}: `{v}` is too large"))?
    };
    let frac: i32 = format!("{frac:0<3}").parse().unwrap_or(0);
    int.checked_mul(1000)
        .and_then(|i| i.checked_add(frac))
        .ok_or_else(|| format!("{key}: `{v}` is too large"))
}

/// Parses a filled-in sheet. Unknown keys and bad numbers are reported, all at once.
pub(crate) fn parse(text: &str) -> Result<TestResults, Vec<String>> {
    let mut r = TestResults::default();
    let mut problems = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            problems.push(format!("line {}: expected `name = value`", n + 1));
            continue;
        };
        let (key, val) = (key.trim(), val.trim());
        if val.is_empty() {
            continue;
        }
        let len = |p: &mut Vec<String>| um(key, val).map_err(|e| p.push(e)).ok();
        match key {
            "comb_gap_bottom" => {
                if let Some(v) = len(&mut problems) {
                    r.comb = Some((v, r.comb.map_or(0, |c| c.1)));
                }
            }
            "comb_gap_top" => {
                if let Some(v) = len(&mut problems) {
                    r.comb = Some((r.comb.map_or(0, |c| c.0), v));
                }
            }
            "peg_slot" => match val.to_ascii_uppercase().as_str() {
                "A" => r.peg_slot = Some(1),
                "B" => r.peg_slot = Some(2),
                "C" => r.peg_slot = Some(3),
                "D" => r.peg_slot = Some(4),
                _ => problems.push(format!("peg_slot: `{val}` must be A, B, C or D")),
            },
            "speed" => {
                if let Some(v) = len(&mut problems) {
                    r.speed_um_s = u32::try_from(v).ok();
                }
            }
            "passes" => match val.parse::<u8>() {
                Ok(p) => r.passes = Some(p),
                Err(_) => problems.push(format!("passes: `{val}` must be a whole number")),
            },
            "wall_along_grain" => r.wall_along = len(&mut problems),
            "wall_across_grain" => r.wall_across = len(&mut problems),
            "smallest_hole" => r.hole_dropped = len(&mut problems),
            _ => {
                let Some((which, field)) = key
                    .strip_suffix("_part")
                    .map(|w| (w, "part"))
                    .or_else(|| key.strip_suffix("_hole_top").map(|w| (w, "top")))
                    .or_else(|| key.strip_suffix("_hole_back").map(|w| (w, "back")))
                else {
                    problems.push(format!("line {}: unknown name `{key}`", n + 1));
                    continue;
                };
                let sq = match which {
                    "holes_x" => &mut r.inner_x,
                    "holes_y" => &mut r.inner_y,
                    "outlines_x" => &mut r.release_x,
                    "outlines_y" => &mut r.release_y,
                    _ => {
                        problems.push(format!("line {}: unknown name `{key}`", n + 1));
                        continue;
                    }
                };
                let v = len(&mut problems);
                match field {
                    "part" => sq.part = v,
                    "top" => sq.hole_top = v,
                    _ => sq.hole_back = v,
                }
            }
        }
    }
    if let Some((b, t)) = r.comb
        && (b == 0 || t == 0)
    {
        problems.push("kerf comb: enter both the bottom and the top gap".to_owned());
    }
    if problems.is_empty() {
        Ok(r)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blank_form_parses_to_nothing() {
        assert_eq!(parse(FORM).unwrap(), TestResults::default());
    }

    #[test]
    fn a_filled_form_reads_mm_exactly() {
        let filled = FORM
            .replace("holes_x_part =", "holes_x_part = 9.86")
            .replace("holes_x_hole_top =", "holes_x_hole_top = 10.25  # tight")
            .replace("peg_slot =", "peg_slot = c")
            .replace("speed =", "speed = 4.5")
            .replace("passes =", "passes = 2")
            .replace("smallest_hole =", "smallest_hole = 2");
        let r = parse(&filled).unwrap();
        assert_eq!(r.inner_x.part, Some(9_860));
        assert_eq!(r.inner_x.hole_top, Some(10_250));
        assert_eq!(r.peg_slot, Some(3));
        assert_eq!((r.speed_um_s, r.passes), (Some(4_500), Some(2)));
        assert_eq!(r.hole_dropped, Some(2_000));
    }

    #[test]
    fn mistakes_are_all_reported() {
        let e =
            parse("holes_x_part = 9,86\nfoo = 1\npeg_slot = E\ncomb_gap_top = 1.4\n").unwrap_err();
        assert_eq!(e.len(), 4, "{e:?}");
    }
}
