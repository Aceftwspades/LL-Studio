//! Laser-software adapters (PLAN §7.1): the written document is LightBurn's
//! four layers (00 engrave black, 01 score blue, 02 holes red, 03 outlines
//! green); an adapter maps it to what another program understands, and says
//! which guarantees it keeps.

use crate::svg::Op;
use crate::svg::write::{Document, PathItem};
use ll_model::profiles::LaserSoftware;

/// What an adapter changes, for the assembly sheet (empty: nothing).
pub fn notes(software: LaserSoftware) -> Vec<String> {
    match software {
        LaserSoftware::K40Whisperer => vec![
            "K40 Whisperer: it reads three colours, so the outlines are merged into the red cut layer, after the holes. Red = vector cut, blue = vector engrave (score), black = raster engrave.".to_owned(),
            "K40 Whisperer orders the cuts itself (inside shapes first), so the heat-spreading hole order and the separate outline pass are lost: run the red layer once more if the outlines don't cut through, and let a dense sheet cool between passes.".to_owned(),
        ],
        _ => Vec::new(),
    }
}

/// `doc` adapted for `software`. LightBurn (and the others until their
/// adapters land) get the document unchanged.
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
    fn lightburn_is_unchanged() {
        assert_eq!(adapt(&doc(), LaserSoftware::LightBurn), doc());
        assert!(notes(LaserSoftware::LightBurn).is_empty());
    }
}
