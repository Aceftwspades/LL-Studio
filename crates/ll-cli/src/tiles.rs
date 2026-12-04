//! `ll-cli tiles` (PLAN §5.0's tile sets, M3a): a wall-art panel of Penrose
//! tiles, hats or spectres with shared edges, and its back board; or
//! (`--puzzle`) the puzzle variant: separate tiles with spares, a tray and a
//! solution card.

use crate::piece::{Rules, um};
use ll_engine::tiles::{Fill, Frame, TileSet, make};
use ll_export::svg::write::Document;
use ll_gen::tiles::Tiling;

/// The puzzle's own options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PuzzleOpts {
    spares: u32,
    gap: i32,
    clearance: i32,
    tray: bool,
    boxed: bool,
}

/// What to make.
pub(crate) struct Options {
    set: TileSet,
    puzzle: Option<PuzzleOpts>,
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) dir: String,
}

/// What a run made: the cut files, the lines to print and other files to
/// write (the puzzle's solution card).
pub(crate) struct Made {
    pub(crate) sheets: Vec<(String, Document)>,
    pub(crate) lines: Vec<String>,
    pub(crate) files: Vec<(String, String)>,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        set: TileSet {
            tiling: Tiling::KitesDarts,
            frame: Frame::Circle,
            size: 280_000,
            edge: 40_000,
            border: 8_000,
            fill: Fill::Clip,
            two_woods: false,
            arcs: false,
            sheet: (304_800, 304_800),
            kerf: 0,
        },
        puzzle: None,
        rules: Rules::default(),
        thickness: 3_000,
        dir: ".".to_owned(),
    };
    let puzzle = |o: &mut Options| -> PuzzleOpts {
        *o.puzzle.get_or_insert(PuzzleOpts {
            spares: 2,
            gap: 2_000,
            clearance: 500,
            tray: true,
            boxed: false,
        })
    };
    let mut edge_given = false;
    let mut straight = false;
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--tiling" => {
                o.set.tiling = match val.map(String::as_str) {
                    Some("kites") => Tiling::KitesDarts,
                    Some("rhombs") => Tiling::Rhombs,
                    Some("hats" | "hat") => Tiling::Hats,
                    Some("spectres" | "spectre") => Tiling::Spectres { curved: true },
                    _ => {
                        return Err(
                            "--tiling is kites (kites and darts), rhombs, hats or spectres"
                                .to_owned(),
                        );
                    }
                };
            }
            "--straight" => {
                straight = true;
                i += 1;
                continue;
            }
            "--shape" => {
                o.set.frame = match val.map(String::as_str) {
                    Some("circle") => Frame::Circle,
                    Some("square") => Frame::Square,
                    _ => return Err("--shape is circle or square".to_owned()),
                };
            }
            "--size" => o.set.size = um(val, name)?,
            "--edge" => {
                o.set.edge = um(val, name)?;
                edge_given = true;
            }
            "--border" => o.set.border = um(val, name)?,
            "--whole" => {
                o.set.fill = Fill::Whole;
                i += 1;
                continue;
            }
            "--arcs" => {
                o.set.arcs = true;
                i += 1;
                continue;
            }
            "--two-woods" => {
                o.set.two_woods = true;
                i += 1;
                continue;
            }
            "--puzzle" => {
                puzzle(&mut o);
                i += 1;
                continue;
            }
            "--box" => {
                let mut q = puzzle(&mut o);
                q.boxed = true;
                o.puzzle = Some(q);
                i += 1;
                continue;
            }
            "--no-tray" => {
                let mut q = puzzle(&mut o);
                q.tray = false;
                o.puzzle = Some(q);
                i += 1;
                continue;
            }
            "--spares" => {
                let mut q = puzzle(&mut o);
                q.spares = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| *n <= 20)
                    .ok_or("--spares needs a number from 0 to 20")?;
                o.puzzle = Some(q);
            }
            "--gap" | "--clearance" => {
                let v = um(val, name)?;
                let mut q = puzzle(&mut o);
                if name == "--gap" {
                    if !(1_000..=10_000).contains(&v) {
                        return Err("--gap must be 1–10 mm".to_owned());
                    }
                    q.gap = v;
                } else {
                    if !(100..=3_000).contains(&v) {
                        return Err("--clearance must be 0.1–3 mm".to_owned());
                    }
                    q.clearance = v;
                }
                o.puzzle = Some(q);
            }
            "--sheet" => o.set.sheet = crate::mandala::sheet(val)?,
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out-dir" => o.dir = val.ok_or("--out-dir needs a folder")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    match o.set.tiling {
        Tiling::Hats => {
            if o.set.arcs {
                return Err(
                    "hats need no matching arcs: their shape alone keeps the tiling from repeating"
                        .to_owned(),
                );
            }
            // A hat spans about 3½ long edges: smaller by default.
            if !edge_given {
                o.set.edge = 20_000;
            }
        }
        Tiling::Spectres { .. } => {
            if o.set.arcs {
                return Err(
                    "spectres need no matching arcs: their shape alone keeps the tiling from repeating"
                        .to_owned(),
                );
            }
            o.set.tiling = Tiling::Spectres { curved: !straight };
            // A spectre spans about 4 sides: 12 mm sides by default.
            if !edge_given {
                o.set.edge = 12_000;
            }
        }
        _ => {}
    }
    if straight && !matches!(o.set.tiling, Tiling::Spectres { .. }) {
        return Err("--straight is for spectres (their sides left straight)".to_owned());
    }
    Ok(o)
}

/// Builds the panel (or the puzzle) with the wood's release kerf.
pub(crate) fn run(o: &Options) -> Result<Made, String> {
    let p = o.rules.profiles(o.thickness)?;
    let k = p.kerf();
    let kerf = (k.release.0 + k.release.1) / 2;
    if let Some(q) = o.puzzle {
        let made = ll_engine::puzzle::puzzle(&ll_engine::puzzle::Puzzle {
            tiling: o.set.tiling,
            frame: o.set.frame,
            size: o.set.size,
            edge: o.set.edge,
            border: o.set.border,
            spares: q.spares,
            gap: q.gap,
            clearance: q.clearance,
            tray: q.tray,
            boxed: q.boxed,
            thickness: o.thickness,
            arcs: o.set.arcs,
            sheet: o.set.sheet,
            kerf,
        })?;
        return Ok(Made {
            sheets: made.sheets,
            lines: made.lines,
            files: vec![("00_puzzle_solution_card.svg".to_owned(), made.card)],
        });
    }
    let made = make(&TileSet {
        kerf,
        ..o.set.clone()
    })?;
    Ok(Made {
        sheets: made.sheets,
        lines: made.lines,
        files: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_puzzle_builds_with_its_tray_and_card() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let o = parse(&args(&["--puzzle", "--size", "220", "--spares", "3"])).unwrap();
        let m = run(&o).unwrap();
        assert!(m.sheets.iter().any(|(n, _)| n.contains("tiles")));
        assert!(m.sheets.iter().any(|(n, _)| n.contains("tray-ring")));
        assert_eq!(m.files.len(), 1);
        assert!(m.files[0].1.contains("14 and up"));
        assert!(m.lines[0].contains("3 spare"), "{}", m.lines[0]);
        let boxed = run(&parse(&args(&["--puzzle", "--box"])).unwrap()).unwrap();
        assert!(boxed.sheets.iter().any(|(n, _)| n.contains("_box-")));
        assert!(boxed.lines.iter().any(|l| l.contains("box sheets")));
        let o = parse(&args(&["--no-tray", "--tiling", "rhombs"])).unwrap();
        assert!(
            run(&o)
                .unwrap()
                .sheets
                .iter()
                .all(|(n, _)| !n.contains("tray"))
        );
        assert!(parse(&args(&["--gap", "0.2"])).is_err());
    }

    #[test]
    fn every_default_puzzle_fits_one_sheet() {
        // The tiles of each tiling's default puzzle (a 280 mm disc, 2 mm
        // apart, two spares of each kind) on one 12″ sheet.
        for t in [
            &["--tiling", "kites"][..],
            &["--tiling", "rhombs"],
            &["--tiling", "hats"],
            &["--tiling", "spectres"],
            &["--tiling", "spectres", "--straight"],
        ] {
            let mut a: Vec<String> = t.iter().map(|s| (*s).to_owned()).collect();
            a.push("--puzzle".to_owned());
            let m = run(&parse(&a).unwrap()).unwrap();
            let n = m.sheets.iter().filter(|(n, _)| n.contains("tiles")).count();
            assert_eq!(n, 1, "{t:?}: {}", m.lines[0]);
            assert!(m.lines[0].contains("on 1 sheet(s)"), "{}", m.lines[0]);
        }
    }

    #[test]
    fn a_default_panel_builds() {
        let o = parse(&[]).unwrap();
        let m = run(&o).unwrap();
        assert_eq!(m.sheets.len(), 2);
        assert!(m.lines[0].contains("kites"), "{}", m.lines[0]);
        assert!(parse(&["--tiling".to_owned(), "squares".to_owned()]).is_err());
    }

    #[test]
    fn a_hat_panel_builds_without_arcs() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let o = parse(&args(&["--tiling", "hats"])).unwrap();
        assert_eq!(o.set.edge, 20_000, "smaller hats by default");
        let m = run(&o).unwrap();
        assert!(m.lines[0].contains("mirrored hats"), "{}", m.lines[0]);
        let o = parse(&args(&["--tiling", "hats", "--edge", "25", "--puzzle"])).unwrap();
        assert_eq!(o.set.edge, 25_000);
        assert!(run(&o).unwrap().files[0].1.contains("Hat"));
        assert!(parse(&args(&["--arcs", "--tiling", "hats"])).is_err());
    }

    #[test]
    fn a_spectre_panel_and_puzzle_build_curved_or_straight() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let o = parse(&args(&["--tiling", "spectres"])).unwrap();
        assert_eq!(o.set.tiling, Tiling::Spectres { curved: true });
        assert_eq!(o.set.edge, 12_000, "12 mm sides by default");
        let m = run(&o).unwrap();
        assert!(m.lines[0].contains("turned spectres"), "{}", m.lines[0]);
        let o = parse(&args(&[
            "--straight",
            "--tiling",
            "spectre",
            "--edge",
            "10",
            "--puzzle",
        ]))
        .unwrap();
        assert_eq!(o.set.tiling, Tiling::Spectres { curved: false });
        assert_eq!(o.set.edge, 10_000);
        assert!(run(&o).unwrap().files[0].1.contains("Spectre"));
        assert!(parse(&args(&["--tiling", "spectres", "--arcs"])).is_err());
        assert!(parse(&args(&["--straight"])).is_err(), "only spectres");
        assert!(run(&parse(&args(&["--tiling", "spectres", "--edge", "8"])).unwrap()).is_err());
    }
}
