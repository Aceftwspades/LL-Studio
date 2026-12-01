//! `ll-cli sign` (PLAN §4a): words on a plate, cut through as stencil
//! letters or engraved, with two hang holes.

use crate::piece::{Rules, um};
use ll_export::svg::write::Document;

/// What to make.
pub(crate) struct Options {
    text: String,
    cap: i32,
    cut: bool,
    sheet: (i32, i32),
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) out: String,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        text: String::new(),
        cap: 40_000,
        cut: true,
        sheet: (304_800, 304_800),
        rules: Rules::default(),
        thickness: 3_000,
        out: "ll-sign.svg".to_owned(),
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--text" => o.text = val.ok_or("--text needs words")?.clone(),
            "--height" => o.cap = um(val, name)?,
            "--style" => {
                o.cut = match val.map(String::as_str) {
                    Some("cut") => true,
                    Some("engrave") => false,
                    _ => return Err("--style is cut or engrave".to_owned()),
                };
            }
            "--sheet" => o.sheet = crate::mandala::sheet(val)?,
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out" => o.out = val.ok_or("--out needs a file")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if o.text.trim().is_empty() {
        return Err("sign needs --text WORDS".to_owned());
    }
    Ok(o)
}

/// Builds the sign: its document and the lines to print.
pub(crate) fn run(o: &Options) -> Result<(Document, Vec<String>), String> {
    let p = o.rules.profiles(o.thickness)?;
    ll_engine::sign::piece(&o.text, o.cap, o.cut, &p, o.sheet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::Op;

    #[test]
    fn a_stencil_sign_holds_together() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&["--text", "The Robinsons", "--height", "40"])).unwrap();
        let (doc, lines) = run(&o).unwrap();
        // At 40 mm nothing to note; at 15 mm the strokes are too thin.
        assert!(!lines.iter().any(|l| l.starts_with("note")), "{lines:?}");
        let small = parse(&args(&["--text", "The Robinsons", "--height", "15"])).unwrap();
        assert!(run(&small).unwrap().1.iter().any(|l| l.starts_with("note")));
        let svg = ll_export::svg::write::write(&doc);
        assert!(ll_export::svg::lint::lint(&svg).is_empty());
        let release = doc.paths.iter().find(|p| p.op == Op::Release).unwrap();
        assert_eq!(release.contours.len(), 1, "one plate");
        // Engraved instead: no letter holes, only the two hang holes.
        let o = parse(&args(&["--text", "The Robinsons", "--style", "engrave"])).unwrap();
        let (doc, _) = run(&o).unwrap();
        let cut = doc.paths.iter().find(|p| p.op == Op::Cut).unwrap();
        assert_eq!(cut.contours.len(), 2);
        assert!(parse(&args(&["--height", "30"])).is_err());
        // On a 12" sheet it's too wide: 467 mm of words, capitals of 25 mm fit.
        let o = parse(&args(&["--text", "The Robinsons"])).unwrap();
        let (_, lines) = run(&o).unwrap();
        assert!(
            lines
                .iter()
                .any(|l| l.contains("capitals of 25 mm or less")),
            "{lines:?}"
        );
    }
}
