//! Laser-software adapters (PLAN §7.1): the written document is LightBurn's
//! four layers (00 engrave black, 01 score blue, 02 holes red, 03 outlines
//! green); an adapter maps it to what another program understands, and says
//! which guarantees it keeps.

use crate::svg::Op;
use crate::svg::write::{Document, PathItem};
use ll_model::profiles::LaserSoftware;

/// Every supported program, with its name as shown in the app.
pub const ALL: [(LaserSoftware, &str); 5] = [
    (LaserSoftware::LightBurn, "LightBurn"),
    (LaserSoftware::Xcs, "xTool Creative Space"),
    (LaserSoftware::LaserGrbl, "LaserGRBL"),
    (LaserSoftware::Glowforge, "Glowforge"),
    (LaserSoftware::K40Whisperer, "K40 Whisperer"),
];

/// The program's name as shown in the app.
pub fn name(software: LaserSoftware) -> &'static str {
    ALL.iter()
        .find(|(s, _)| *s == software)
        .map_or("LightBurn", |(_, n)| n)
}

/// What an adapter changes, for the assembly sheet (empty: nothing).
pub fn notes(software: LaserSoftware) -> Vec<String> {
    match software {
        LaserSoftware::K40Whisperer => vec![
            "K40 Whisperer: it reads three colours, so the outlines are merged into the red cut layer, after the holes. Red = vector cut, blue = vector engrave (score), black = raster engrave.".to_owned(),
            "K40 Whisperer orders the cuts itself (inside shapes first), so the heat-spreading hole order and the separate outline pass are lost: run the red layer once more if the outlines don't cut through, and let a dense sheet cool between passes.".to_owned(),
        ],
        LaserSoftware::LaserGrbl => vec![
            "LaserGRBL: one SVG per operation, numbered in run order (1 engrave, 2 score, 3 holes, 4 outlines; only the ones the layer needs). Load and run them in that order as separate jobs without moving the sheet or re-homing: they share the sheet's size and origin, so they line up.".to_owned(),
            "Set each job's speed, power and passes from the layer settings on the assembly sheet (LaserGRBL reads none from the SVG), and if your version offers path optimisation on import, turn it off so the holes keep the heat-spreading order; the outlines file is last, so parts stay held until their holes are cut.".to_owned(),
        ],
        LaserSoftware::Xcs => vec![
            "xTool Creative Space: one SVG per operation, numbered in run order (1 engrave, 2 score, 3 holes, 4 outlines; only the ones the layer needs). Import them all onto one canvas at the same position (they share the sheet's size and origin), give each its own processing (engrave, score, or cut with the layer settings on the assembly sheet) and keep them in that order.".to_owned(),
            "Set kerf offset 0 in XCS: LL Studio already allowed for the kerf. XCS orders paths within a cut itself, so the heat-spreading hole order may be lost; let a dense sheet cool between passes.".to_owned(),
        ],
        LaserSoftware::Glowforge => vec![
            "Glowforge: the colours are the steps. Set them in this order: black = engrave, blue = score, red = cut (holes), green = cut (outlines, last), with kerf offset off (LL Studio already allowed for the kerf).".to_owned(),
            "The Glowforge app orders paths within a step itself, so the heat-spreading hole order is lost; let a dense sheet cool between passes. Its cut area is about 279 × 495 mm (not yet checked on a machine; measure yours): a 12 in sheet fits the tray but not the cut area, so give LL Studio the cut area as the sheet size (279 × 495 mm: under Design in the app, `--sheet 279x495` in the command line).".to_owned(),
        ],
        LaserSoftware::LightBurn => Vec::new(),
    }
}

/// The files to write for `software`, in run order: (name suffix, document).
/// LaserGRBL and XCS get one document per operation, numbered in run order
/// ("1-engrave", "2-score", "3-holes", "4-outlines"; only the operations
/// present, numbered consecutively), each the sheet's full size so the files
/// line up. Everything else gets one document, suffix "".
pub fn files(doc: &Document, software: LaserSoftware) -> Vec<(String, Document)> {
    if !matches!(software, LaserSoftware::LaserGrbl | LaserSoftware::Xcs) {
        return vec![(String::new(), adapt(doc, software))];
    }
    let mut out = Vec::new();
    for (op, word) in [
        (Op::Engrave, "engrave"),
        (Op::Score, "score"),
        (Op::Cut, "holes"),
        (Op::Release, "outlines"),
    ] {
        let paths: Vec<PathItem> = doc
            .paths
            .iter()
            // Shared edges cut with the holes.
            .filter(|p| {
                (p.op == op || (op == Op::Cut && p.op == Op::Shared)) && !p.contours.is_empty()
            })
            .cloned()
            .collect();
        if !paths.is_empty() {
            out.push((
                format!("{}-{word}", out.len() + 1),
                Document {
                    paths,
                    ..doc.clone()
                },
            ));
        }
    }
    out
}

/// `doc` adapted for `software`, as one document. LightBurn, Glowforge
/// (colours are its steps) and LaserGRBL/XCS (split by [`files`]) get it
/// unchanged; K40 Whisperer gets the outlines merged into red.
pub fn adapt(doc: &Document, software: LaserSoftware) -> Document {
    match software {
        LaserSoftware::K40Whisperer => {
            // Merge-to-red: the release cuts join the cut path, after the holes.
            let mut paths: Vec<PathItem> = Vec::with_capacity(doc.paths.len());
            let mut release = Vec::new();
            for p in &doc.paths {
                if p.op == Op::Release {
                    release.extend(p.contours.iter().cloned());
                } else {
                    paths.push(p.clone());
                }
            }
            if !release.is_empty() {
                match paths.iter_mut().find(|p| p.op == Op::Cut) {
                    Some(cut) => cut.contours.extend(release),
                    None => paths.push(PathItem {
                        op: Op::Cut,
                        contours: release,
                    }),
                }
            }
            Document {
                paths,
                ..doc.clone()
            }
        }
        _ => doc.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{circle, rect};
    use crate::svg::lint::lint;
    use crate::svg::write::write;

    fn doc() -> Document {
        Document {
            width_um: 100_000,
            height_um: 100_000,
            paths: vec![
                PathItem {
                    op: Op::Score,
                    contours: vec![rect(5_000, 5_000, 2_000, 2_000)],
                },
                PathItem {
                    op: Op::Cut,
                    contours: vec![circle(50_000, 50_000, 10_000)],
                },
                PathItem {
                    op: Op::Release,
                    contours: vec![circle(50_000, 50_000, 60_000)],
                },
            ],
        }
    }

    #[test]
    fn k40_merges_outlines_into_red_after_the_holes() {
        let k = adapt(&doc(), LaserSoftware::K40Whisperer);
        assert_eq!(k.paths.len(), 2);
        assert!(k.paths.iter().all(|p| p.op != Op::Release));
        let cut = k.paths.iter().find(|p| p.op == Op::Cut).unwrap();
        assert_eq!(cut.contours.len(), 2);
        assert_eq!(
            cut.contours[1].start,
            doc().paths[2].contours[0].start,
            "outline last"
        );
        let svg = write(&k);
        assert!(lint(&svg).is_empty());
        assert!(!svg.contains("#00E000"));
        // Golden: the bytes never change by accident.
        assert_eq!(
            blake3::hash(svg.as_bytes()).to_hex().to_string()[..16].to_owned(),
            GOLDEN
        );
        assert!(!notes(LaserSoftware::K40Whisperer).is_empty());
    }

    const GOLDEN: &str = "2c39729be8af21d6";

    #[test]
    fn lasergrbl_and_xcs_get_one_file_per_operation_in_run_order() {
        for sw in [LaserSoftware::LaserGrbl, LaserSoftware::Xcs] {
            let f = files(&doc(), sw);
            let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["1-score", "2-holes", "3-outlines"]);
            for (k, (_, d)) in f.iter().enumerate() {
                assert_eq!((d.width_um, d.height_um), (100_000, 100_000));
                assert_eq!(d.paths.len(), 1);
                assert_eq!(d.paths[0], doc().paths[k]);
                assert!(lint(&write(d)).is_empty());
            }
            assert_eq!(notes(sw).len(), 2);
        }
    }

    #[test]
    fn glowforge_keeps_one_file_and_says_the_step_order() {
        let f = files(&doc(), LaserSoftware::Glowforge);
        assert_eq!(f, vec![(String::new(), doc())]);
        assert!(notes(LaserSoftware::Glowforge)[0].contains("green = cut (outlines, last)"));
    }

    #[test]
    fn lightburn_is_unchanged() {
        assert_eq!(adapt(&doc(), LaserSoftware::LightBurn), doc());
        assert_eq!(
            files(&doc(), LaserSoftware::LightBurn),
            vec![(String::new(), doc())]
        );
        assert!(notes(LaserSoftware::LightBurn).is_empty());
    }
}
