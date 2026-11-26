//! Test-cut results → material profile (UI_DESIGN §3.6, PLAN §6.1). Pure:
//! the shells collect the readings (results form, results file) and save the
//! returned profile.
//!
//! Every reading is optional. A value with no reading keeps its current
//! value, so a partial test still improves what it measured. All lengths
//! are µm.
//!
//! | Reading (10 mm kerf squares) | Gives |
//! |---|---|
//! | dropped part P (outside jaws) | bottom kerf k_b = 10 − P |
//! | opening from the back H_b | k_b = H_b − 10 (must agree with the part within 0.04 mm) |
//! | opening just below the top H_t | top kerf k_t = H_t − 10 |
//! | kerf comb gaps G_b, G_t (no calipers) | k_b = G_b/11, k_t = G_t − 10·G_b/11 (inner cuts, both axes) |
//! | tightest peg slot A–D (no calipers) | k = 0.10 / 0.15 / 0.20 / 0.25 mm (inner, top and bottom) |
//! | serpentine | speed and passes |
//! | thinnest wall along / across the grain | min width w; grain factor a = across / along (≥ 1) |
//! | smallest hole that dropped out | min gap g |

pub mod sheet;

use crate::profiles::{AxisKerf, Calibration, FaceKerf, MaterialProfile};
use crate::units::Um;
use serde::{Deserialize, Serialize};

/// Nominal kerf-square size, µm.
pub const SQUARE: i32 = 10_000;
/// Part and back-opening readings must agree this closely, µm.
pub const AGREE: i32 = 40;
/// Thinnest wall in the across-grain set, µm.
pub const WALL_ACROSS_MIN: i32 = 2_000;
/// Plausible kerf range, µm.
const KERF_RANGE: (i32, i32) = (20, 600);

/// One kerf square's readings, µm (each optional).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Square {
    /// The dropped part, outside jaws.
    pub part: Option<i32>,
    /// The opening just below the top face, inside jaws.
    pub hole_top: Option<i32>,
    /// The opening from the back face, inside jaws.
    pub hole_back: Option<i32>,
}

impl Square {
    fn is_empty(&self) -> bool {
        self.part.is_none() && self.hole_top.is_none() && self.hole_back.is_none()
    }
}

/// Everything read off a mini test cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestResults {
    /// Hole-cut square (inner kerf), measured left ↔ right (X) on the bed.
    pub inner_x: Square,
    /// Hole-cut square, measured front ↔ back (Y).
    pub inner_y: Square,
    /// Outline-cut square (release kerf), X.
    pub release_x: Square,
    /// Outline-cut square, Y.
    pub release_y: Square,
    /// Kerf comb gaps (bottom face, top face), µm.
    pub comb: Option<(i32, i32)>,
    /// Tightest peg slot the peg slides into: 1 = A … 4 = D.
    pub peg_slot: Option<u8>,
    /// Through-cut speed, µm/s.
    pub speed_um_s: Option<u32>,
    /// Through-cut passes.
    pub passes: Option<u8>,
    /// Thinnest wall that survived along the grain.
    pub wall_along: Option<i32>,
    /// Thinnest wall that survived across the grain.
    pub wall_across: Option<i32>,
    /// Smallest hole that dropped out (diameter).
    pub hole_dropped: Option<i32>,
}

/// The updated profile and what changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// The profile with the results in, marked `Tested(date)`.
    pub profile: MaterialProfile,
    /// One line per changed value: "kerf, holes, X top: 0.22 → 0.25 mm".
    pub changes: Vec<String>,
    /// Things to know that don't stop the save.
    pub notes: Vec<String>,
}

/// Days since 1970-01-01 → `YYYY-MM-DD` (Hinnant's civil-from-days; the
/// shells read the clock and pass the day number).
pub fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parses a length typed in mm ("9.86", "10", ".5"; at most 3 decimals) to µm.
pub fn parse_mm(v: &str) -> Result<i32, String> {
    let v = v.trim();
    let ok = !v.is_empty()
        && v.chars().filter(|c| *c == '.').count() <= 1
        && v.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !ok {
        return Err(format!("`{v}` isn't a number of mm"));
    }
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    if frac.len() > 3 {
        return Err("use at most 3 decimals (0.001 mm)".to_owned());
    }
    let int: i32 = if int.is_empty() {
        0
    } else {
        int.parse().map_err(|_| format!("`{v}` is too large"))?
    };
    let frac: i32 = format!("{frac:0<3}").parse().unwrap_or(0);
    int.checked_mul(1000)
        .and_then(|i| i.checked_add(frac))
        .ok_or_else(|| format!("`{v}` is too large"))
}

fn mm(um: i32) -> String {
    let s = format!("{:.3}", f64::from(um) / 1000.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_owned()
}

fn um(v: i32) -> Um {
    Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO)
}

/// Bottom and top kerf from one square, with the agreement check.
fn square_kerf(sq: &Square, what: &str, problems: &mut Vec<String>) -> (Option<i32>, Option<i32>) {
    let from_part = sq.part.map(|p| SQUARE - p);
    let from_back = sq.hole_back.map(|h| h - SQUARE);
    let bottom = match (from_part, from_back) {
        (Some(a), Some(b)) if (a - b).abs() > AGREE => {
            problems.push(format!(
                "{what}: the part says the bottom kerf is {} mm but the opening from the back says {} mm; they should agree within {} mm. Measure both again.",
                mm(a),
                mm(b),
                mm(AGREE)
            ));
            None
        }
        (Some(a), Some(b)) => Some((a + b) / 2),
        (a, b) => a.or(b),
    };
    (bottom, sq.hole_top.map(|h| h - SQUARE))
}

/// Applies `r` to `profile`; `date` is the test date (`YYYY-MM-DD`).
/// `Err` lists readings that don't make sense; nothing is changed then.
pub fn apply(
    profile: &MaterialProfile,
    r: &TestResults,
    date: &str,
) -> Result<Applied, Vec<String>> {
    if *r == TestResults::default() {
        return Err(vec![
            "No readings yet: enter at least one measurement from the test cut.".to_owned(),
        ]);
    }
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    let mut changes = Vec::new();
    let mut p = profile.clone();
    let old = profile.kerf;

    // Inner kerf: squares first, then the comb, then the peg.
    let comb = r.comb.map(|(gb, gt)| {
        let kb = gb / 11;
        (kb, gt - 10 * gb / 11)
    });
    let peg = r.peg_slot.and_then(|s| match s {
        1..=4 => Some(50 + 50 * i32::from(s)),
        _ => {
            problems.push("peg slot: use A, B, C or D".to_owned());
            None
        }
    });
    let set = |axis: &mut FaceKerf,
               (b, t): (Option<i32>, Option<i32>),
               label: &str,
               changes: &mut Vec<String>,
               problems: &mut Vec<String>| {
        for (face, v, cur) in [("bottom", b, &mut axis.bottom), ("top", t, &mut axis.top)] {
            let Some(v) = v else { continue };
            if !(KERF_RANGE.0..=KERF_RANGE.1).contains(&v) {
                problems.push(format!(
                    "{label} {face} kerf of {} mm is outside {}–{} mm: check the reading",
                    mm(v),
                    mm(KERF_RANGE.0),
                    mm(KERF_RANGE.1)
                ));
                continue;
            }
            if cur.get() != v {
                changes.push(format!("{label} {face}: {} → {} mm", mm(cur.get()), mm(v)));
                *cur = um(v);
            }
        }
    };
    let fallback = comb
        .map(|(b, t)| (Some(b), Some(t)))
        .or(peg.map(|k| (Some(k), Some(k))));
    for (sq, axis, label) in [
        (&r.inner_x, &mut p.kerf.inner.x, "kerf, holes, X"),
        (&r.inner_y, &mut p.kerf.inner.y, "kerf, holes, Y"),
    ] {
        let read = if sq.is_empty() {
            fallback.unwrap_or((None, None))
        } else {
            square_kerf(sq, label, &mut problems)
        };
        set(axis, read, label, &mut changes, &mut problems);
    }
    // Release kerf: its squares, else it keeps its offset from the inner kerf.
    let shift = |n: &AxisKerf, o_in: &AxisKerf, o_rel: &AxisKerf| -> AxisKerf {
        let f = |n: FaceKerf, oi: FaceKerf, or: FaceKerf| FaceKerf {
            top: um(n.top.get() + or.top.get() - oi.top.get()),
            bottom: um(n.bottom.get() + or.bottom.get() - oi.bottom.get()),
        };
        AxisKerf {
            x: f(n.x, o_in.x, o_rel.x),
            y: f(n.y, o_in.y, o_rel.y),
        }
    };
    let follows = shift(&p.kerf.inner, &old.inner, &old.release);
    for (sq, axis, follow, label) in [
        (
            &r.release_x,
            &mut p.kerf.release.x,
            follows.x,
            "kerf, outlines, X",
        ),
        (
            &r.release_y,
            &mut p.kerf.release.y,
            follows.y,
            "kerf, outlines, Y",
        ),
    ] {
        let read = if sq.is_empty() {
            (Some(follow.bottom.get()), Some(follow.top.get()))
        } else {
            square_kerf(sq, label, &mut problems)
        };
        set(axis, read, label, &mut changes, &mut problems);
    }
    for (label, a) in [("holes", p.kerf.inner), ("outlines", p.kerf.release)] {
        for (ax, f) in [("X", a.x), ("Y", a.y)] {
            if f.top.get() + 20 < f.bottom.get() {
                notes.push(format!(
                    "{label} {ax}: the top kerf ({} mm) is narrower than the bottom ({} mm); a laser cut is usually widest at the top. Check the top was measured just below the surface.",
                    mm(f.top.get()),
                    mm(f.bottom.get())
                ));
            }
        }
    }

    if let Some(v) = r.speed_um_s {
        if v == 0 {
            problems.push("speed must be above 0".to_owned());
        } else if v != p.speed_um_s {
            changes.push(format!(
                "through-cut speed: {} → {} mm/s",
                mm(i32::try_from(p.speed_um_s).unwrap_or(0)),
                mm(i32::try_from(v).unwrap_or(0))
            ));
            p.speed_um_s = v;
        }
    }
    if let Some(n) = r.passes {
        if !(1..=20).contains(&n) {
            problems.push("passes must be 1–20".to_owned());
        } else if n != p.passes {
            changes.push(format!("passes: {} → {n}", p.passes));
            p.passes = n;
        }
    }
    if let Some(w) = r.wall_along {
        if !(500..=6_000).contains(&w) {
            problems.push(format!(
                "wall along the grain of {} mm: expected 0.5–6 mm",
                mm(w)
            ));
        } else if w != p.min_width.get() {
            changes.push(format!(
                "minimum wall: {} → {} mm",
                mm(p.min_width.get()),
                mm(w)
            ));
            p.min_width = um(w);
        }
    }
    // The across set starts at 2.0 mm (along: 1.5 mm). If its thinnest wall
    // survived, the test shows no grain weakness: the factor stays as it is.
    if let (Some(along), Some(across)) = (r.wall_along.or(Some(p.min_width.get())), r.wall_across)
        && along > 0
        && across > WALL_ACROSS_MIN
    {
        let a =
            u32::try_from((i64::from(across) * 1000 / i64::from(along)).max(1000)).unwrap_or(1000);
        if a != p.grain_factor_milli {
            changes.push(format!(
                "grain factor (across ÷ along): {:.2} → {:.2}",
                f64::from(p.grain_factor_milli) / 1000.0,
                f64::from(a) / 1000.0
            ));
            p.grain_factor_milli = a;
        }
    }
    if let Some(g) = r.hole_dropped {
        if !(500..=6_000).contains(&g) {
            problems.push(format!("smallest hole of {} mm: expected 0.5–6 mm", mm(g)));
        } else if g != p.min_gap.get() {
            changes.push(format!(
                "minimum gap: {} → {} mm",
                mm(p.min_gap.get()),
                mm(g)
            ));
            p.min_gap = um(g);
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    if date.len() != 10
        || !date.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return Err(vec![format!("date `{date}` must be YYYY-MM-DD")]);
    }
    if changes.is_empty() {
        notes.push("No values changed: the readings match the profile.".to_owned());
    }
    p.calibration = Calibration::Tested(date.to_owned());
    Ok(Applied {
        profile: p,
        changes,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::FileKind;

    fn ply() -> MaterialProfile {
        let f = |t, b| FaceKerf {
            top: um(t),
            bottom: um(b),
        };
        MaterialProfile {
            format: FileKind::Material.current(),
            id: "ply-3mm-20w".into(),
            name: "Ply".into(),
            machine: "a20".into(),
            kerf: crate::profiles::KerfTable {
                inner: AxisKerf {
                    x: f(220, 120),
                    y: f(220, 120),
                },
                release: AxisKerf {
                    x: f(240, 130),
                    y: f(240, 130),
                },
            },
            char_halo: um(300),
            min_width: um(2_000),
            min_gap: um(2_500),
            passes: 1,
            speed_um_s: 4_000,
            grain_factor_milli: 1_000,
            sensitiser: false,
            calibration: Calibration::Estimated,
        }
    }

    #[test]
    fn squares_set_kerf_and_release_follows_the_inner_shift() {
        let r = TestResults {
            inner_x: Square {
                part: Some(9_860),
                hole_top: Some(10_250),
                hole_back: Some(10_140),
            },
            ..TestResults::default()
        };
        let a = apply(&ply(), &r, "2026-12-03").unwrap();
        let k = a.profile.kerf;
        assert_eq!((k.inner.x.bottom.get(), k.inner.x.top.get()), (140, 250));
        assert_eq!(k.inner.y, ply().kerf.inner.y, "Y not measured: unchanged");
        // Release keeps its +20/+10 offset from the new inner kerf.
        assert_eq!(
            (k.release.x.bottom.get(), k.release.x.top.get()),
            (150, 270)
        );
        assert_eq!(
            a.profile.calibration,
            Calibration::Tested("2026-12-03".into())
        );
        assert!(
            a.changes
                .iter()
                .any(|c| c == "kerf, holes, X top: 0.22 → 0.25 mm")
        );
    }

    #[test]
    fn disagreeing_bottom_readings_ask_to_measure_again() {
        let r = TestResults {
            inner_x: Square {
                part: Some(9_860),
                hole_back: Some(10_250),
                hole_top: None,
            },
            ..TestResults::default()
        };
        let e = apply(&ply(), &r, "2026-12-03").unwrap_err();
        assert!(e[0].contains("Measure both again"), "{e:?}");
    }

    #[test]
    fn the_comb_and_peg_work_without_calipers() {
        let comb = TestResults {
            comb: Some((1_320, 1_440)),
            ..TestResults::default()
        };
        let a = apply(&ply(), &comb, "2026-12-03").unwrap();
        // k_b = 1.32/11 = 0.12; k_t = 1.44 − 1.2 = 0.24.
        assert_eq!(
            (
                a.profile.kerf.inner.y.bottom.get(),
                a.profile.kerf.inner.y.top.get()
            ),
            (120, 240)
        );
        let peg = TestResults {
            peg_slot: Some(3),
            ..TestResults::default()
        };
        let a = apply(&ply(), &peg, "2026-12-03").unwrap();
        assert_eq!(a.profile.kerf.inner.x.top.get(), 200, "slot C = 0.20 mm");
    }

    #[test]
    fn walls_holes_speed_and_grain() {
        let r = TestResults {
            wall_along: Some(1_500),
            wall_across: Some(2_500),
            hole_dropped: Some(2_000),
            speed_um_s: Some(5_000),
            passes: Some(2),
            ..TestResults::default()
        };
        let p = apply(&ply(), &r, "2026-12-03").unwrap().profile;
        assert_eq!(p.min_width.get(), 1_500);
        assert_eq!(p.min_gap.get(), 2_000);
        assert_eq!(p.grain_factor_milli, 1_666);
        // Every across wall survived: no evidence of grain weakness.
        let sound = TestResults {
            wall_along: Some(1_500),
            wall_across: Some(2_000),
            ..TestResults::default()
        };
        assert_eq!(
            apply(&ply(), &sound, "2026-12-03")
                .unwrap()
                .profile
                .grain_factor_milli,
            1_000
        );
        assert_eq!((p.speed_um_s, p.passes), (5_000, 2));
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_788), "2026-12-01");
        assert_eq!(civil_date(11_016), "2000-02-29");
    }

    #[test]
    fn mm_parses_exactly() {
        assert_eq!(parse_mm("9.86"), Ok(9_860));
        assert_eq!(parse_mm(" 10 "), Ok(10_000));
        assert_eq!(parse_mm(".5"), Ok(500));
        assert!(parse_mm("9,86").is_err() && parse_mm("1.2345").is_err() && parse_mm("").is_err());
    }

    #[test]
    fn nonsense_changes_nothing() {
        let r = TestResults {
            inner_x: Square {
                hole_top: Some(11_500),
                ..Square::default()
            },
            ..TestResults::default()
        };
        assert!(apply(&ply(), &r, "2026-12-03").is_err(), "1.5 mm kerf");
        let wall = TestResults {
            wall_along: Some(2_000),
            ..TestResults::default()
        };
        assert!(apply(&ply(), &wall, "3 Dec").is_err());
        assert!(
            apply(&ply(), &TestResults::default(), "2026-12-03").is_err(),
            "no readings: not marked tested"
        );
        let same = apply(&ply(), &wall, "2026-12-03").unwrap();
        assert!(
            same.changes.is_empty() && !same.notes.is_empty(),
            "2 mm = the seed"
        );
    }
}
