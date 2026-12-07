//! `ll-cli filaments`: Bambu's filament colours, from the owner's Bambu
//! Studio (PLAN §9.2's catalogue), and picking one for printed parts.

use ll_print::catalogue::{Colour, find, parse};
use ll_print::printer::Filament;

/// Bambu Studio's colour catalogue, from its presets in `profiles` (the
/// folder holding `BBL.json`), else where Bambu Studio keeps them.
///
/// # Errors
/// When Bambu Studio's presets or their catalogue aren't found, or the
/// catalogue can't be read.
pub(crate) fn catalogue(profiles: Option<&str>) -> Result<Vec<Colour>, String> {
    let dirs = profiles.map_or_else(ll_io::bambu::default_dirs, |p| vec![p.into()]);
    let presets = ll_io::bambu::Presets::find(&dirs).ok_or_else(|| {
        format!(
            "Bambu's filament colours come from Bambu Studio, and its presets weren't found in {}: install Bambu Studio, or give --bambu-profiles the folder that holds BBL.json",
            dirs.iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    let text = presets
        .read("filament", "filaments_color_codes")?
        .ok_or("Bambu Studio's presets have no filament colour catalogue (filament/filaments_color_codes.json)")?;
    parse(&text)
}

/// The filament `name` names: a built-in one (`Bambu PLA Basic Black`), or
/// else a colour from Bambu Studio's catalogue (`PLA Basic Jade White`).
///
/// # Errors
/// When it's neither, or the catalogue is needed and can't be read.
pub(crate) fn pick(name: &str, profiles: Option<&str>) -> Result<Filament, String> {
    if let Some(f) = Filament::named(name) {
        return Ok(f);
    }
    let c = catalogue(profiles)?;
    find(&c, name).map(Filament::from_catalogue).ok_or_else(|| {
        format!("Bambu's catalogue has no filament {name:?}: `ll-cli filaments` lists them")
    })
}

/// `ll-cli filaments [--bambu-profiles DIR] [WORDS]`: the catalogue's
/// colours whose names hold every word, one a line.
///
/// # Errors
/// A bad option, or the catalogue can't be read.
pub(crate) fn main(args: &[String]) -> Result<Vec<String>, String> {
    let mut profiles = None;
    let mut words = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--bambu-profiles" {
            profiles = Some(
                args.get(i + 1)
                    .ok_or("--bambu-profiles needs a folder")?
                    .clone(),
            );
            i += 2;
        } else if args[i].starts_with("--") {
            return Err(format!("unknown option `{}`", args[i]));
        } else {
            words.push(args[i].to_lowercase());
            i += 1;
        }
    }
    let c = catalogue(profiles.as_deref())?;
    Ok(lines(&c, &words))
}

/// The colours whose full names hold every one of `words` (lower case).
fn lines(c: &[Colour], words: &[String]) -> Vec<String> {
    let mut out: Vec<String> = c
        .iter()
        .filter(|x| {
            let n = x.full_name().to_lowercase();
            words.iter().all(|w| n.contains(w.as_str()))
        })
        .map(|x| {
            let hex: Vec<String> = x
                .rgba
                .iter()
                .map(|c| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
                .collect();
            format!("{}  {}  (code {})", x.full_name(), hex.join(" to "), x.code)
        })
        .collect();
    let n = out.len();
    out.push(format!(
        "{n} colour{}; give one to --print-filament, e.g. --print-filament \"PLA Basic Jade White\".",
        if n == 1 { "" } else { "s" }
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_listed_by_words_and_picked_by_name() {
        let c = parse(
            r##"{"data":[
            {"fila_color_code":"10100","fila_id":"GFA00","fila_type":"PLA Basic","fila_color_name":{"en":"Jade White"},"fila_color":["#FFFFFFFF"]},
            {"fila_color_code":"10900","fila_id":"GFA00","fila_type":"PLA Basic","fila_color_name":{"en":"Arctic Whisper"},"fila_color":["#9CDBD9FF","#FFFFFFFF"]},
            {"fila_color_code":"11101","fila_id":"GFA01","fila_type":"PLA Matte","fila_color_name":{"en":"Charcoal"},"fila_color":["#000000FF"]}
            ]}"##,
        )
        .unwrap();
        let l = lines(&c, &["basic".to_owned()]);
        assert_eq!(
            l,
            [
                "Bambu PLA Basic Jade White  #FFFFFF  (code 10100)",
                "Bambu PLA Basic Arctic Whisper  #9CDBD9 to #FFFFFF  (code 10900)",
                "2 colours; give one to --print-filament, e.g. --print-filament \"PLA Basic Jade White\"."
            ]
        );
        assert_eq!(lines(&c, &["matte".to_owned(), "char".to_owned()]).len(), 2);
        // A built-in needs no catalogue.
        assert_eq!(
            pick("Bambu PETG HF Black", Some("/nonexistent")).unwrap(),
            ll_print::printer::PETG_HF_BLACK
        );
        // A catalogue colour: its line's preset and the type's density.
        let f = Filament::from_catalogue(find(&c, "PLA Matte Charcoal").unwrap());
        assert_eq!(f.name, "Bambu PLA Matte Charcoal");
        assert_eq!(f.line, "Bambu PLA Matte");
        assert_eq!(f.kind, "PLA");
        assert_eq!(f.density, 1_240);
        assert_eq!(
            f.preset(&ll_print::printer::X2D),
            "Bambu PLA Matte @BBL X2D 0.4 nozzle"
        );
        // PLA Basic takes our PLA Basic's density.
        assert_eq!(
            Filament::from_catalogue(find(&c, "PLA Basic Jade White").unwrap()).density,
            1_260
        );
        assert!(
            pick("PLA Basic Jade White", Some("/nonexistent"))
                .unwrap_err()
                .contains("weren't found")
        );
    }
}
