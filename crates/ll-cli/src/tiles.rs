//! `ll-cli tiles` (PLAN §5.0's tile sets, M3a): a wall-art panel of Penrose
//! tiles with shared edges, and its back board.

use crate::piece::{Rules, um};
use ll_engine::tiles::{Fill, Frame, Made, TileSet, make};
use ll_gen::tiles::Tiling;

/// What to make.
pub(crate) struct Options {
    set: TileSet,
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) dir: String,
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
        rules: Rules::default(),
        thickness: 3_000,
        dir: ".".to_owned(),
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--tiling" => {
                o.set.tiling = match val.map(String::as_str) {
                    Some("kites") => Tiling::KitesDarts,
                    Some("rhombs") => Tiling::Rhombs,
                    _ => return Err("--tiling is kites (kites and darts) or rhombs".to_owned()),
                };
            }
            "--shape" => {
                o.set.frame = match val.map(String::as_str) {
                    Some("circle") => Frame::Circle,
                    Some("square") => Frame::Square,
                    _ => return Err("--shape is circle or square".to_owned()),
                };
            }
            "--size" => o.set.size = um(val, name)?,
            "--edge" => o.set.edge = um(val, name)?,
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
            "--sheet" => o.set.sheet = crate::mandala::sheet(val)?,
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out-dir" => o.dir = val.ok_or("--out-dir needs a folder")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    Ok(o)
}

/// Builds the panel with the wood's release kerf.
pub(crate) fn run(o: &Options) -> Result<Made, String> {
    let p = o.rules.profiles(o.thickness)?;
    let k = p.kerf();
    let set = TileSet {
        kerf: (k.release.0 + k.release.1) / 2,
        ..o.set.clone()
    };
    make(&set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_panel_builds() {
        let o = parse(&[]).unwrap();
        let m = run(&o).unwrap();
        assert_eq!(m.sheets.len(), 2);
        assert!(m.lines[0].contains("kites"), "{}", m.lines[0]);
        assert!(parse(&["--tiling".to_owned(), "hats".to_owned()]).is_err());
    }
}
