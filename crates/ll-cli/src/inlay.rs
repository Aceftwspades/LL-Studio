//! `ll-cli inlay` (PLAN §5.0, M2f): a motif from an SVG cut as pockets in a
//! ground board and as inserts from a second wood.

use ll_engine::inlay::{InlaySpec, guide, inlay};
use ll_engine::pipeline::ProfilesIn;

/// What to make.
pub(crate) struct Options {
    svg: String,
    size: i32,
    board: (i32, i32, i32),
    ground: String,
    insert: String,
    gap: i32,
    backer: bool,
    thickness: i32,
    insert_thickness: Option<i32>,
    insert_stock: (i32, i32),
    pub(crate) dir: String,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        svg: String::new(),
        size: 60_000,
        board: (100_000, 100_000, 6_000),
        ground: "basswood-3mm-20w".to_owned(),
        insert: "walnut-3mm-20w".to_owned(),
        gap: 0,
        backer: false,
        thickness: 3_000,
        insert_thickness: None,
        insert_stock: (304_800, 304_800),
        dir: ".".to_owned(),
    };
    let mut i = 0;
    let um = crate::piece::um;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--svg" => {
                let f = val.ok_or("--svg needs a file")?;
                o.svg = crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
            }
            "--size" => o.size = um(val, name)?,
            "--board" => {
                let (w, h) = crate::mandala::sheet(val)?;
                o.board = (w, h, o.board.2.min(w.min(h) / 2));
            }
            "--board-round" => {
                let d = um(val, name)?;
                o.board = (d, d, d / 2);
            }
            "--corner" => o.board.2 = um(val, name)?,
            "--ground" => o.ground = val.ok_or("--ground needs a material id")?.clone(),
            "--insert" => o.insert = val.ok_or("--insert needs a material id")?.clone(),
            "--gap" => {
                // The per-side gap from the fit ladder, mm; may be negative.
                let v: f64 = val
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f64| (-0.2..=0.3).contains(v))
                    .ok_or("--gap needs a number of mm from -0.2 to 0.3 (from the T8c ladder)")?;
                #[expect(clippy::cast_possible_truncation, reason = "a fraction of a mm")]
                let g = (v * 1_000.0).round() as i32;
                o.gap = g;
            }
            "--backer" => {
                o.backer = true;
                i += 1;
                continue;
            }
            "--thickness" => o.thickness = um(val, name)?,
            "--insert-thickness" => o.insert_thickness = Some(um(val, name)?),
            "--insert-sheet" => o.insert_stock = crate::mandala::sheet(val)?,
            "--out-dir" => o.dir = val.ok_or("--out-dir needs a folder")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if o.svg.is_empty() {
        return Err("inlay needs --svg FILE (the motif)".to_owned());
    }
    Ok(o)
}

/// Files to write: (name, document).
type Files = Vec<(String, ll_export::svg::write::Document)>;

/// Builds the files and the lines to print (errors stop the files).
pub(crate) fn run(o: &Options) -> Result<(Files, Vec<String>), String> {
    let b = &crate::catalog::get()?.profiles;
    let find = |id: &str| {
        b.material(id)
            .cloned()
            .ok_or_else(|| format!("no material `{id}` (`ll-cli profiles` lists them)"))
    };
    let (gm, im) = (find(&o.ground)?, find(&o.insert)?);
    let ground = ProfilesIn::new(&gm, o.thickness);
    let insert = ProfilesIn::new(&im, o.insert_thickness.unwrap_or(o.thickness));
    let motif = ll_io::svg_import::motif(&o.svg, o.size).map_err(|e| e.to_string())?;
    let out = inlay(
        &InlaySpec {
            motif,
            board: o.board,
            gap: o.gap,
            backer: o.backer,
            insert_stock: o.insert_stock,
        },
        &ground,
        &insert,
    )?;
    let mut lines: Vec<String> = out.errors.iter().map(|e| format!("error: {e}")).collect();
    lines.extend(out.notes.iter().cloned());
    if !out.errors.is_empty() {
        lines.push("Not written: fix the errors above.".to_owned());
        return Ok((Vec::new(), lines));
    }
    let mut files = vec![(format!("01_inlay_ground_{}.svg", gm.id), out.ground.clone())];
    for (k, d) in out.inserts.iter().enumerate() {
        files.push((
            format!("{:02}_inlay_inserts_{}.svg", k + 2, im.id),
            d.clone(),
        ));
    }
    if let Some(d) = &out.backer {
        files.push((
            format!("{:02}_inlay_backer_{}.svg", files.len() + 1, gm.id),
            d.clone(),
        ));
    }
    lines.push(format!(
        "{} of {} in {} (per-side gap {} mm{}).",
        ll_model::words::count(out.pieces, "insert"),
        im.name,
        gm.name,
        ll_export::svg::write::mm(o.gap),
        if o.gap == 0 {
            ": the T8c ladder gives yours"
        } else {
            ""
        }
    ));
    lines.extend(guide(&gm.name, &im.name, o.backer));
    Ok((files, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_inlay_with_a_backer() {
        let star = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><polygon points="50,0 66.46,27.35 97.55,34.55 76.63,58.65 79.39,90.45 50,78 20.61,90.45 23.37,58.65 2.45,34.55 33.54,27.35"/></svg>"#;
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/ll-test-inlay-star.svg"
        )
        .to_owned();
        crate::out::write_file(&path, star).unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&[
            "--svg",
            &path,
            "--size",
            "70",
            "--board-round",
            "100",
            "--gap",
            "0.05",
            "--backer",
            "--insert",
            "padauk-3mm-20w",
        ]))
        .unwrap();
        assert_eq!(o.board, (100_000, 100_000, 50_000));
        assert_eq!(o.gap, 50);
        let (files, lines) = run(&o).unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "01_inlay_ground_basswood-3mm-20w.svg",
                "02_inlay_inserts_padauk-3mm-20w.svg",
                "03_inlay_backer_basswood-3mm-20w.svg"
            ]
        );
        assert!(
            lines.iter().any(|l| l.contains("acetone")),
            "padauk's guide"
        );
        for (_, d) in &files {
            let svg = ll_export::svg::write::write(d);
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
        }
        assert!(parse(&args(&["--size", "70"])).is_err(), "needs --svg");
        assert!(parse(&args(&["--svg", &path, "--gap", "0.5"])).is_err());
    }
}
