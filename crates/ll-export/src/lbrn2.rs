//! **LightBurn projects** (`.lbrn2`, PLAN M10's generated `.lbrn2`): a
//! sheet written as a LightBurn project, so speeds, powers and passes
//! travel with the cuts instead of being set by hand on each import.
//!
//! - **Format:** LightBurn's XML project format, as the community has
//!   documented it (there is no official schema): one `CutSetting` per
//!   layer (`index` 0 engrave, 1 score, 2 holes, 3 outlines, matching the
//!   SVG's colours), and each contour a `Shape` of type `Path` on its
//!   layer, its points in `VertList` and its straight segments in
//!   `PrimList`. Arcs are flattened to within 5 µm (far under the beam).
//! - **Axes:** LightBurn's workspace has y up; the sheet is flipped onto
//!   it, so the project lies on the bed as the SVG does.
//! - **Settings:** from a template the user saved in LightBurn (their own
//!   speeds and powers for 00–03 kept exactly as saved), or, without one,
//!   the material profile's speed and passes with seed powers to check
//!   (100 % cut, 15 % score, 20 % engrave), said so in the project's notes.
//! - **Order:** layers run 00, 01, 02, 03 (engrave and score before the
//!   holes, the outlines last), and within a layer the shapes keep the
//!   cut order (holes spread for heat) as written.

use crate::svg::Op;
use crate::svg::write::Document;
use crate::time::CutSettings;
use ll_core::flatten::flatten;
use std::fmt::Write as _;

/// Arc flattening tolerance, µm.
const TOL: i32 = 5;

/// The layer index (LightBurn's C00–C03) of an operation.
const fn index(op: Op) -> u8 {
    match op {
        Op::Engrave => 0,
        Op::Score => 1,
        Op::Cut | Op::Shared => 2,
        Op::Release => 3,
    }
}

/// µm as mm with up to 3 decimals.
fn mm(um: i64) -> String {
    let sign = if um < 0 { "-" } else { "" };
    let a = um.unsigned_abs();
    let (int, frac) = (a / 1000, a % 1000);
    if frac == 0 {
        format!("{sign}{int}")
    } else {
        let f = format!("{frac:03}");
        format!("{sign}{int}.{}", f.trim_end_matches('0'))
    }
}

/// The `CutSetting` blocks of a saved LightBurn template, by layer index.
fn template_settings(template: &str) -> Vec<(u8, String)> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("<CutSetting") {
        let Some(len) = rest[start..].find("</CutSetting>") else {
            break;
        };
        let end = start + len + "</CutSetting>".len();
        let block = &rest[start..end];
        let index = block.find("<index Value=\"").and_then(|i| {
            let v = &block[i + 14..];
            v.find('"').and_then(|j| v[..j].parse::<u8>().ok())
        });
        if let Some(i) = index {
            out.push((i, block.to_owned()));
        }
        rest = &rest[end..];
    }
    out
}

/// A layer's seed `CutSetting` (no template).
fn seed_setting(layer: u8, cut: CutSettings) -> String {
    // mm/s with up to 3 decimals.
    let cut_speed = mm(i64::from(cut.speed_um_s));
    let (kind, power, speed, passes) = match layer {
        0 => ("Scan", 20, "100".to_owned(), 1),
        1 => ("Cut", 15, mm(i64::from(cut.speed_um_s) * 3), 1),
        // The outlines get one pass more than the holes, as the time
        // model and assembly sheet assume.
        3 => ("Cut", 100, cut_speed, u32::from(cut.passes) + 1),
        _ => ("Cut", 100, cut_speed, u32::from(cut.passes)),
    };
    let mut s = String::new();
    let _ = write!(
        s,
        "<CutSetting type=\"{kind}\">\n        <index Value=\"{layer}\"/>\n        <name Value=\"C{layer:02}\"/>\n        <minPower Value=\"{power}\"/>\n        <maxPower Value=\"{power}\"/>\n        <speed Value=\"{speed}\"/>\n        <numPasses Value=\"{passes}\"/>\n        <priority Value=\"{layer}\"/>\n"
    );
    if layer == 0 {
        s.push_str("        <interval Value=\"0.1\"/>\n");
    }
    s.push_str("    </CutSetting>");
    s
}

/// The sheet as a LightBurn project: with the saved `template`'s layer
/// settings if given, else seeds from `cut` (the material's speed and
/// passes). Returns the project's text and whether the settings are seeds.
#[must_use]
pub fn write(doc: &Document, cut: CutSettings, template: Option<&str>) -> (String, bool) {
    let saved = template.map(template_settings).unwrap_or_default();
    let mut used: Vec<u8> = doc.paths.iter().map(|p| index(p.op)).collect();
    used.sort_unstable();
    used.dedup();
    let mut seeded = false;
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str(
        "<LightBurnProject AppVersion=\"1.0.00\" FormatVersion=\"1\" MaterialHeight=\"0\" MirrorX=\"False\" MirrorY=\"False\">\n",
    );
    for &layer in &used {
        s.push_str("    ");
        if let Some((_, block)) = saved.iter().find(|(i, _)| *i == layer) {
            s.push_str(block);
        } else {
            seeded = true;
            s.push_str(&seed_setting(layer, cut));
        }
        s.push('\n');
    }
    let h = i64::from(doc.height_um);
    // Layers in run order, then the shapes as written.
    for &layer in &used {
        for item in doc.paths.iter().filter(|p| index(p.op) == layer) {
            for c in &item.contours {
                let pts = flatten(c, TOL);
                if pts.len() < 2 {
                    continue;
                }
                let mut verts = String::new();
                for p in &pts {
                    // y up on the bed: the sheet's top edge at y = height.
                    let _ = write!(
                        verts,
                        "V{} {}c0x1c1x1",
                        mm(i64::from(p.x)),
                        mm(h - i64::from(p.y))
                    );
                }
                let n = pts.len();
                let mut prims = String::new();
                for k in 0..n - 1 {
                    let _ = write!(prims, "L{} {}", k, k + 1);
                }
                if c.closed {
                    let _ = write!(prims, "L{} 0", n - 1);
                }
                let _ = write!(
                    s,
                    "    <Shape Type=\"Path\" CutIndex=\"{layer}\">\n        <XForm>1 0 0 1 0 0</XForm>\n        <VertList>{verts}</VertList>\n        <PrimList>{prims}</PrimList>\n    </Shape>\n"
                );
            }
        }
    }
    let notes = if seeded {
        "Made by LL Studio. Layer settings are seeds from the material profile (speed, passes) with powers to check: set them from your test cut, or save your own as a template and give it to LL Studio."
    } else {
        "Made by LL Studio with your template's layer settings."
    };
    let _ = writeln!(
        s,
        "    <Notes ShowOnLoad=\"0\" Notes=\"{notes}\"/>\n</LightBurnProject>"
    );
    (s, seeded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::write::PathItem;
    use ll_core::geom::{Contour, Point};

    fn square(x: i32, y: i32, s: i32) -> Contour {
        Contour::polygon(&[
            Point::new(x, y),
            Point::new(x + s, y),
            Point::new(x + s, y + s),
            Point::new(x, y + s),
        ])
        .unwrap_or_else(|| unreachable!())
    }

    fn doc() -> Document {
        Document {
            width_um: 100_000,
            height_um: 80_000,
            paths: vec![
                PathItem {
                    op: Op::Cut,
                    contours: vec![square(10_000, 10_000, 20_000)],
                },
                PathItem {
                    op: Op::Release,
                    contours: vec![square(5_000, 5_000, 60_000)],
                },
            ],
        }
    }

    fn cut() -> CutSettings {
        CutSettings {
            speed_um_s: 4_500,
            passes: 3,
        }
    }

    #[test]
    fn a_sheet_becomes_layers_and_flipped_paths() {
        let (p, seeded) = write(&doc(), cut(), None);
        assert!(seeded);
        // Two layers, the outlines one pass more than the holes.
        assert_eq!(p.matches("<CutSetting").count(), 2);
        assert!(p.contains("<index Value=\"2\"/>") && p.contains("<index Value=\"3\"/>"));
        assert!(p.contains("<speed Value=\"4.5\"/>"));
        assert!(p.contains("<numPasses Value=\"3\"/>") && p.contains("<numPasses Value=\"4\"/>"));
        // The hole first, closed; y flipped (10 mm from the top of an
        // 80 mm sheet is 70 mm up).
        let first = p.find("CutIndex=\"2\"").unwrap_or(usize::MAX);
        let second = p.find("CutIndex=\"3\"").unwrap_or(0);
        assert!(first < second);
        assert!(p.contains("V10 70c0x1c1x1"));
        assert!(p.contains("L3 0"));
    }

    #[test]
    fn a_template_keeps_the_users_settings() {
        let template = "<LightBurnProject><CutSetting type=\"Cut\">\n<index Value=\"2\"/>\n<maxPower Value=\"87\"/>\n</CutSetting><CutSetting type=\"Cut\">\n<index Value=\"3\"/>\n<maxPower Value=\"91\"/>\n</CutSetting></LightBurnProject>";
        let (p, seeded) = write(&doc(), cut(), Some(template));
        assert!(!seeded);
        assert!(p.contains("<maxPower Value=\"87\"/>") && p.contains("<maxPower Value=\"91\"/>"));
        assert!(!p.contains("<maxPower Value=\"100\"/>"));
    }
}
