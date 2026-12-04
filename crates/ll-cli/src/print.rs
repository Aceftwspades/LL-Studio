//! `ll-cli print-coupon`: the print fit coupon's ply slots (PLAN §9.2).

use crate::out;

/// Options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    /// The ply's thickness, µm.
    pub(crate) thickness: i32,
    /// Where the files go.
    pub(crate) dir: String,
    /// `--diffuser`: the printed-diffuser thickness coupon instead.
    pub(crate) diffuser: bool,
}

/// Parses `[--thickness MM] [--out-dir DIR]`.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        thickness: 3_000,
        dir: ".".to_owned(),
        diffuser: false,
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--thickness" => o.thickness = crate::piece::um(val, name)?,
            "--out-dir" => o.dir = val.ok_or("--out-dir needs a folder")?.clone(),
            "--diffuser" => {
                o.diffuser = true;
                i += 1;
                continue;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    Ok(o)
}

/// Files to write: (name, bytes).
type Files = Vec<(String, Vec<u8>)>;

/// Builds the coupon: the files to write and what to say.
pub(crate) fn run(o: &Options) -> Result<(Files, Vec<String>), String> {
    if o.diffuser {
        return diffuser();
    }
    let c = ll_engine::combs::fit_coupon(o.thickness)?;
    let mm = ll_export::svg::write::mm;
    let files = vec![
        (
            "print_coupon.3mf".to_owned(),
            ll_engine::combs::fit_coupon_3mf(&c)?,
        ),
        ("print_coupon.stl".to_owned(), ll_print::stl::stl(&c.solid)),
    ];
    let lines = vec![
        format!(
            "Print fit coupon for {} mm ply: {} × {} mm, {} slots from {} to {} mm wide.",
            mm(o.thickness),
            mm(c.size.0),
            mm(c.size.1),
            c.slots.len(),
            mm(c.slots[0].1 - c.slots[0].0),
            mm(c.slots[c.slots.len() - 1].1 - c.slots[c.slots.len() - 1].0),
        ),
        format!(
            "Filament: about {:.1} g, an estimate.",
            ll_print::estimate::filament(
                &c.solid,
                1,
                ll_print::estimate::STRUCTURAL,
                ll_print::printer::PLA_BASIC_BLACK
            )
            .grams
        ),
        "Print it flat in the filament the combs will use, with Bambu Studio's elephant-foot compensation at 0 (the coupon allows for it, as the combs do).".to_owned(),
        "Push a scrap of the ply into each slot. Each slot is numbered in hundredths of a mm over the ply's thickness: pick the snuggest one that takes the scrap all the way without forcing, and give its number to the combs: e.g. +10 is `--comb-fit 0.1`.".to_owned(),
    ];
    Ok((files, lines))
}

/// The printed-diffuser thickness coupon.
fn diffuser() -> Result<(Files, Vec<String>), String> {
    let squares = ll_print::diffuser::thickness_coupon().map_err(|e| e.to_string())?;
    let white = ll_print::printer::PLA_BASIC_JADE_WHITE;
    let names: Vec<String> = squares
        .iter()
        .map(|(t, _)| format!("diffuser_{}mm", ll_export::svg::write::mm(*t)))
        .collect();
    let parts: Vec<ll_print::Part<'_>> = squares
        .iter()
        .zip(&names)
        .zip(0..)
        .map(|(((_, s), name), k)| ll_print::Part {
            name: name.clone(),
            solid: s,
            material: white.name.to_owned(),
            colour: white.colour,
            // Four 30 mm squares 5 mm apart, in the middle of the plate.
            at: [60_500 + k * 35_000, 113_000, 0],
        })
        .collect();
    let bytes = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
    Ok((
        vec![("diffuser_coupon.3mf".to_owned(), bytes)],
        vec![
            "Printed-diffuser thickness coupon: four 30 mm squares, 0.4, 0.6, 0.8 and 1.2 mm thick (1 to 4 holes), in Bambu PLA Basic Jade White.".to_owned(),
            "Print them flat on the textured plate with every layer solid, one wall loop and no ironing, as a diffuser is printed.".to_owned(),
            "Hold each in front of your light at the piece's diffuser distance (18 mm): the thinnest that hides every LED is the one to print. A printed diffuser is 0.8 mm for now.".to_owned(),
        ],
    ))
}

/// Runs the command, writing the files.
pub(crate) fn main(args: &[String]) -> Result<(), String> {
    let o = parse(args)?;
    let (files, lines) = run(&o)?;
    for l in &lines {
        out::line(l);
    }
    for (name, bytes) in &files {
        let path = format!("{}/{name}", o.dir);
        out::write_bytes(&path, bytes).map_err(|e| format!("couldn't write {path}: {e}"))?;
        out::line(&format!("wrote {path}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coupon_for_three_millimetre_ply() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&["--thickness", "3.1"])).unwrap();
        assert_eq!(o.thickness, 3_100);
        let (files, lines) = run(&o).unwrap();
        assert_eq!(files[0].0, "print_coupon.3mf");
        assert!(files[0].1.starts_with(b"PK"));
        assert!(
            lines[0].contains("11 slots from 3 to 3.5 mm wide"),
            "{}",
            lines[0]
        );
        assert!(parse(&args(&["--thickness", "9"])).is_ok());
        assert!(run(&parse(&args(&["--thickness", "9"])).unwrap()).is_err());
        assert!(parse(&args(&["--bogus", "1"])).is_err());
        let (files, lines) = run(&parse(&args(&["--diffuser"])).unwrap()).unwrap();
        assert_eq!(files[0].0, "diffuser_coupon.3mf");
        assert!(lines[0].contains("0.4, 0.6, 0.8 and 1.2 mm"));
    }
}
