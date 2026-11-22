//! M0 test files: the LightBurn spike sheet and the mini test cut (M0 T4).
//!
//! The test-cut geometry is temporary: `ll-gen` replaces it in M1–M2. What it
//! measures, and how the results map to profile values, is in docs/M0_TASKS.md
//! (T7) and docs/UI_DESIGN.md §3.6.

use crate::shapes::{circle, mm, rect, serpentine};
use ll_core::geom::Contour;
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};

fn item(op: Op, contours: Vec<Contour>) -> PathItem {
    PathItem { op, contours }
}

/// The 3-part spike sheet on layers 00–03 (100 × 40 mm).
pub(crate) fn spike_sheet() -> Document {
    let mut engrave = Vec::new();
    let mut score = Vec::new();
    let mut cut = Vec::new();
    let mut release = Vec::new();
    for i in 0..3 {
        let x = mm(5) + i * mm(32);
        engrave.push(rect(x + mm(3), mm(8), mm(6), mm(6)));
        score.push(rect(x + mm(12), mm(8), mm(10), mm(6)));
        cut.push(circle(x + mm(15), mm(24), mm(6)));
        release.push(rect(x, mm(5), mm(28), mm(30)));
    }
    Document {
        width_um: mm(100),
        height_um: mm(40),
        paths: vec![
            item(Op::Engrave, engrave),
            item(Op::Score, score),
            item(Op::Cut, cut),
            item(Op::Release, release),
        ],
    }
}

/// One element of the mini test cut, for the printed key.
pub(crate) struct KeyEntry {
    /// What to look for.
    pub(crate) what: &'static str,
    /// What to measure or note.
    pub(crate) measure: &'static str,
}

/// The mini test cut (120 × 95 mm). Cut it once with the grain left ↔ right
/// (piece A) and once turned 90° (piece B).
pub(crate) fn test_cut_mini() -> (Document, Vec<KeyEntry>) {
    let mut engrave = Vec::new();
    let mut score = Vec::new();
    let mut cut = Vec::new();
    let mut release = Vec::new();

    // 1. Kerf squares: one per cut type. Measure the dropped piece (outside jaws) and the opening (inside jaws).
    cut.push(rect(mm(5), mm(5), mm(10), mm(10)));
    release.push(rect(mm(20), mm(5), mm(10), mm(10)));

    // 2. Peg and slots A–D (no-calipers kerf): slot = 3.0 − 2k for k = 0.10, 0.15, 0.20, 0.25 mm.
    cut.push(rect(mm(35), mm(5), mm(3), mm(12)));
    for (i, w) in [2_800, 2_700, 2_600, 2_500].into_iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        let x = mm(42) + i * mm(6);
        cut.push(rect(x, mm(5), w, mm(12)));
        // Engraved dots above each slot: A = 1 … D = 4.
        for dot in 0..=i {
            engrave.push(rect(x + dot * 1_100, mm(2), 700, 700));
        }
    }

    // 3. Holes that must drop out: Ø1.5, 2.0, 2.5.
    for (i, d) in [1_500, 2_000, 2_500].into_iter().enumerate() {
        let i = i32::try_from(i).unwrap_or(0);
        cut.push(circle(mm(70) + i * mm(5), mm(10), d));
    }

    // 4. Walls along the grain (horizontal walls between horizontal slots): 1.5, 2.0, 2.5 mm.
    let mut y = mm(22);
    cut.push(rect(mm(5), y, mm(20), mm(2)));
    for w in [1_500, 2_000, 2_500] {
        y += mm(2) + w;
        cut.push(rect(mm(5), y, mm(20), mm(2)));
    }
    // Walls across the grain (vertical walls between vertical slots): 2.0, 2.5, 3.0 mm.
    // (18 mm long, ending 2 mm above the bridge holes below.)
    let mut x = mm(30);
    cut.push(rect(x, mm(22), mm(2), mm(18)));
    for w in [2_000, 2_500, 3_000] {
        x += mm(2) + w;
        cut.push(rect(x, mm(22), mm(2), mm(18)));
    }

    // 5. Bridges: pairs of 3 × 3 mm holes. Along the grain (holes stacked vertically): 0.6, 0.8, 1.0;
    //    across the grain (holes side by side): 0.8, 1.0, 1.2.
    for (i, w) in [600, 800, 1_000].into_iter().enumerate() {
        let x = mm(5) + i32::try_from(i).unwrap_or(0) * mm(6);
        cut.push(rect(x, mm(42), mm(3), mm(3)));
        cut.push(rect(x, mm(45) + w, mm(3), mm(3)));
    }
    for (i, w) in [800, 1_000, 1_200].into_iter().enumerate() {
        let y = mm(42) + i32::try_from(i).unwrap_or(0) * mm(5);
        cut.push(rect(mm(25), y, mm(3), mm(3)));
        cut.push(rect(mm(28) + w, y, mm(3), mm(3)));
    }

    // 6. Heat patch: two 5 × 5 grids of Ø1.2 holes. Order A row by row; order B spread out.
    let grid = |x0: i32| -> Vec<(i32, i32)> {
        (0..25)
            .map(|k| (x0 + (k % 5) * 2_500, mm(24) + (k / 5) * 2_500))
            .collect()
    };
    for p in grid(mm(62)) {
        cut.push(circle(p.0, p.1, 1_200));
    }
    let spread = grid(mm(80));
    for k in 0..25 {
        let p = spread[(k * 7) % 25]; // stride 7 visits every hole once, far apart
        cut.push(circle(p.0, p.1, 1_200));
    }

    // 7. Reveal: Ø14 and Ø16 discs to stack; a 1 mm ledge should show evenly.
    release.push(circle(mm(108), mm(14), mm(14)));
    release.push(circle(mm(108), mm(32), mm(16)));

    // 8. Serpentine (open path on the score layer): set layer 01 to your through-cut test speed.
    score.push(serpentine(mm(62), mm(50), mm(30), 8, mm(3)));

    // 9. Kerf comb: a 50 × 20 window and ten 5 × 8 mm strips (length doesn't affect the reading).
    cut.push(rect(mm(5), mm(70), mm(50), mm(20)));
    for k in 0..10 {
        let (col, row) = (k % 5, k / 5);
        cut.push(rect(
            mm(62) + col * mm(6),
            mm(76) + row * mm(9) - mm(1),
            mm(5),
            mm(8),
        ));
    }

    // Carrier outline, cut last.
    release.push(rect(mm(1), mm(1), mm(118), mm(93)));

    let key = vec![
        KeyEntry {
            what: "1 Kerf squares (10 mm): left = hole cut, right = outline cut",
            measure: "dropped piece with outside jaws; opening with inside jaws just below the top, then from the back",
        },
        KeyEntry {
            what: "2 Peg and slots A-D (dots above: A=1 … D=4)",
            measure: "tightest slot the peg slides into",
        },
        KeyEntry {
            what: "3 Holes Ø1.5 / 2.0 / 2.5",
            measure: "smallest hole that dropped out",
        },
        KeyEntry {
            what: "4 Walls: horizontal set = along grain (1.5/2.0/2.5), vertical set = across (2.0/2.5/3.0)",
            measure: "thinnest wall that survived in each set",
        },
        KeyEntry {
            what: "5 Bridges between 3 mm holes: left = along grain (0.6/0.8/1.0), right = across (0.8/1.0/1.2)",
            measure: "thinnest bridge that survived in each set",
        },
        KeyEntry {
            what: "6 Heat patch: left grid cut in order A (rows), right grid in order B (spread)",
            measure: "which grid, if any, scorched or broke",
        },
        KeyEntry {
            what: "7 Reveal discs Ø14 on Ø16",
            measure: "the 1 mm ledge shows evenly all round",
        },
        KeyEntry {
            what: "8 Serpentine (layer 01)",
            measure: "speed and passes at which it cut through everywhere",
        },
        KeyEntry {
            what: "9 Kerf comb: 10 strips in the 50 mm window",
            measure: "push the strips (not flipped) to one end; gap at the bottom face, then at the top face",
        },
    ];
    let doc = Document {
        width_um: mm(120),
        height_um: mm(95),
        paths: vec![
            item(Op::Engrave, engrave),
            item(Op::Score, score),
            item(Op::Cut, cut),
            item(Op::Release, release),
        ],
    };
    (doc, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn spike_sheet_passes_the_linter() {
        let svg = write(&spike_sheet());
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
    }

    #[test]
    fn test_cut_passes_the_linter_and_fits_the_sheet() {
        let (doc, key) = test_cut_mini();
        let svg = write(&doc);
        assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
        assert_eq!(key.len(), 9);
    }

    #[test]
    fn kerf_comb_is_ten_five_mm_strips_in_a_fifty_mm_window() {
        let (doc, _) = test_cut_mini();
        let cut = &doc.paths[2].contours;
        let widths = |c: &Contour| {
            let xs: Vec<i32> = c.vertices().map(|p| p.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        let strips = cut
            .iter()
            .filter(|c| widths(c) == 5_000 && c.segs.len() == 4)
            .count();
        assert_eq!(strips, 10);
        assert!(cut.iter().any(|c| widths(c) == 50_000));
    }

    #[test]
    fn heat_patch_order_b_visits_every_hole_once() {
        let order: std::collections::BTreeSet<usize> = (0..25).map(|k| (k * 7) % 25).collect();
        assert_eq!(order.len(), 25);
    }

    #[test]
    fn output_bytes_are_fixed_across_platforms() {
        let h = |d: &Document| blake3::hash(write(d).as_bytes()).to_hex().to_string();
        assert_eq!(h(&spike_sheet()), EXPECTED_SPIKE);
        assert_eq!(h(&test_cut_mini().0), EXPECTED_MINI);
    }

    const EXPECTED_SPIKE: &str = "11ed0af971083b05914d709f6c5b01be57731aa1b641a848f5e4f70abfe971fc";
    const EXPECTED_MINI: &str = "6b6af1eef132c5b4a1531d9e442cf3dcf1489a9fcac70e0d4159e74bfd887739";
}
