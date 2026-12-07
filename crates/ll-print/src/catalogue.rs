//! Bambu's filament colour catalogue (PLAN §9.2, "Filament catalogue"):
//! every Bambu filament line and colour, by name, with its colour code and
//! RGBA, read from Bambu Studio's `filaments_color_codes.json` at runtime
//! (`ll_io::bambu`), never bundled.
//!
//! The file is `{"data": [...], "total": n}`, each entry a colour of a
//! line: `fila_type` (the line, `PLA Basic`), `fila_id` (the line's id,
//! `GFA00`), `fila_color_name` (the colour's name by language), `fila_color`
//! (its colours as `#RRGGBBAA`, more than one for gradients and
//! multi-colour spools) and `fila_color_code` (`10101`). Checked against
//! the file of Dec 2026: 48 lines, 342 colours.

use serde_json::Value;

/// One colour of a Bambu filament line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colour {
    /// The line, as the catalogue names it (`PLA Basic`).
    pub line: String,
    /// The line's id (`GFA00`).
    pub line_id: String,
    /// The colour's English name (`Jade White`).
    pub name: String,
    /// Its colours, RGBA: one, or several for a gradient or multi-colour
    /// spool.
    pub rgba: Vec<[u8; 4]>,
    /// Bambu's colour code (`10100`).
    pub code: String,
}

impl Colour {
    /// The name LL Studio uses for it: `Bambu PLA Basic Jade White`.
    #[must_use]
    pub fn full_name(&self) -> String {
        format!("Bambu {} {}", self.line, self.name)
    }

    /// Its system preset line (`Bambu PLA Basic`), which with a printer's
    /// filament suffix names the preset.
    #[must_use]
    pub fn preset_line(&self) -> String {
        format!("Bambu {}", self.line)
    }
}

/// `#RRGGBBAA` (or `#RRGGBB`, opaque) as RGBA.
fn hex(s: &str) -> Option<[u8; 4]> {
    let h = s.strip_prefix('#')?;
    if !h.is_ascii() || !(h.len() == 6 || h.len() == 8) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([
        byte(0)?,
        byte(2)?,
        byte(4)?,
        if h.len() == 8 { byte(6)? } else { 0xFF },
    ])
}

/// The catalogue in `text`, in the file's order; entries without a line,
/// an English name or a readable colour are skipped.
///
/// # Errors
/// When `text` isn't JSON with a `data` list.
pub fn parse(text: &str) -> Result<Vec<Colour>, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("the filament catalogue: {e}"))?;
    let data = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or("the filament catalogue has no data list")?;
    let s = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(str::to_owned);
    Ok(data
        .iter()
        .filter_map(|e| {
            let rgba: Vec<[u8; 4]> = e
                .get("fila_color")?
                .as_array()?
                .iter()
                .filter_map(|c| c.as_str().and_then(hex))
                .collect();
            (!rgba.is_empty()).then_some(())?;
            Some(Colour {
                line: s(e, "fila_type")?,
                line_id: s(e, "fila_id").unwrap_or_default(),
                name: e.get("fila_color_name")?.get("en")?.as_str()?.to_owned(),
                rgba,
                code: s(e, "fila_color_code").unwrap_or_default(),
            })
        })
        .collect())
}

/// The colour `name` names in `catalogue`: its full name (`Bambu PLA
/// Basic Jade White`) or without `Bambu` (`PLA Basic Jade White`), letter
/// case and spacing aside.
#[must_use]
pub fn find<'a>(catalogue: &'a [Colour], name: &str) -> Option<&'a Colour> {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let want = norm(name);
    let want = want.strip_prefix("bambu ").unwrap_or(&want).to_owned();
    catalogue
        .iter()
        .find(|c| norm(&format!("{} {}", c.line, c.name)) == want)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{"data":[
        {"fila_color_code":"10100","fila_id":"GFA00","fila_type":"PLA Basic","fila_color_name":{"en":"Jade White","de":"Jadeweiß"},"fila_color":["#FFFFFFFF"]},
        {"fila_color_code":"10900","fila_id":"GFA00","fila_type":"PLA Basic","fila_color_name":{"en":"Arctic Whisper"},"fila_color":["#9CDBD9FF","#FFFFFFFF"]},
        {"fila_color_code":"33102","fila_id":"GFG02","fila_type":"PETG HF","fila_color_name":{"en":"Black"},"fila_color":["#000000"]},
        {"fila_color_code":"x","fila_type":"PLA Basic","fila_color_name":{"de":"nur deutsch"},"fila_color":["#123456FF"]},
        {"fila_color_code":"y","fila_type":"PLA Basic","fila_color_name":{"en":"Bad"},"fila_color":["blue"]}
    ],"total":5}"##;

    #[test]
    fn colours_are_read_by_line_and_english_name() {
        let c = parse(SAMPLE).unwrap();
        // Entries without an English name or a readable colour are skipped.
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].full_name(), "Bambu PLA Basic Jade White");
        assert_eq!(c[0].preset_line(), "Bambu PLA Basic");
        assert_eq!(
            (c[0].line_id.as_str(), c[0].code.as_str()),
            ("GFA00", "10100")
        );
        assert_eq!(c[0].rgba, [[0xFF; 4]]);
        assert_eq!(c[1].rgba, [[0x9C, 0xDB, 0xD9, 0xFF], [0xFF; 4]]);
        // #RRGGBB is opaque.
        assert_eq!(c[2].rgba, [[0, 0, 0, 0xFF]]);
        // Found by name, with or without "Bambu", case and spacing aside.
        assert_eq!(
            find(&c, "pla basic  jade white").map(|x| x.code.as_str()),
            Some("10100")
        );
        assert_eq!(
            find(&c, "Bambu PETG HF Black").map(|x| x.code.as_str()),
            Some("33102")
        );
        assert!(find(&c, "PLA Basic Black").is_none());
        assert!(parse("[]").is_err() && parse("not json").is_err());
    }
}
