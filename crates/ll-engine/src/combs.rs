//! Printed edge combs for a spaced piece (PLAN §9.2, `make.combs`): four
//! flat combs hold the layers by their edges in place of spacer discs.
//!
//! The comb itself is `ll_print::comb`; this places it on the piece, checks
//! that solid wood lies under its fingers in every layer, and lays the
//! combs out on the printer's plate.

use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean, total_area2};
use ll_model::project::{Assembly, Outline, Piece};
use ll_print::comb::{Comb, CombSpec, SPINE, THICKNESS, comb};
use ll_print::printer::{Filament, PLA_BASIC_BLACK, Printer, X2D};

use crate::pipeline::{Evaluation, extreme, silhouette_inset};

/// Where a comb stands on the piece's edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Compass name (`NE`: upper right, `SE`, `SW`, `NW`).
    pub name: &'static str,
    /// The point on the outline the slot bottoms rest on, design µm (y down).
    pub at: Point,
    /// The outward direction there, a unit vector (y down).
    pub dir: (f64, f64),
}

/// The words for a site, as the assembly steps use them.
#[must_use]
pub fn place_words(name: &str) -> &'static str {
    match name {
        "NE" => "upper right",
        "SE" => "lower right",
        "SW" => "lower left",
        "NW" => "upper left",
        "E" => "right",
        _ => "left",
    }
}

/// The comb sites on `outline`: the four diagonals of a circle (clear of
/// the hang hole at the top and the label at the bottom), the upper and
/// lower quarters of a rectangle's sides, a silhouette's furthest points
/// toward the diagonals.
#[must_use]
pub fn sites(outline: &Outline) -> Vec<Site> {
    const DIAG: [(&str, (i64, i64)); 4] = [
        ("NE", (1, -1)),
        ("SE", (1, 1)),
        ("SW", (-1, 1)),
        ("NW", (-1, -1)),
    ];
    let h = core::f64::consts::FRAC_1_SQRT_2;
    #[expect(clippy::cast_precision_loss, reason = "±1")]
    let unit = |d: (i64, i64)| (d.0 as f64 * h, d.1 as f64 * h);
    match *outline {
        Outline::Circle { diameter } => {
            let r = f64::from(diameter.get() / 2) * h;
            #[expect(clippy::cast_possible_truncation, reason = "within the outline")]
            let r = r.round_ties_even() as i32;
            DIAG.iter()
                .map(|&(name, d)| Site {
                    name,
                    at: Point::new(
                        r * i32::from(d.0 > 0) * 2 - r,
                        r * i32::from(d.1 > 0) * 2 - r,
                    ),
                    dir: unit(d),
                })
                .collect()
        }
        Outline::RoundedRect { w, h: ht, r, .. } => {
            let (x, y) = (w.get() / 2, ht.get() / 2);
            let r = r.get().clamp(0, x.min(y));
            // On the straight part of each side, a comb's width clear of the
            // corner arc.
            let off = (y - r - THICKNESS).min(y / 2);
            if off < THICKNESS / 2 {
                return vec![
                    Site {
                        name: "E",
                        at: Point::new(x, 0),
                        dir: (1.0, 0.0),
                    },
                    Site {
                        name: "W",
                        at: Point::new(-x, 0),
                        dir: (-1.0, 0.0),
                    },
                ];
            }
            DIAG.iter()
                .map(|&(name, d)| Site {
                    name,
                    at: Point::new(
                        if d.0 > 0 { x } else { -x },
                        if d.1 > 0 { off } else { -off },
                    ),
                    dir: (if d.0 > 0 { 1.0 } else { -1.0 }, 0.0),
                })
                .collect()
        }
        Outline::Silhouette { .. } => {
            let Some(ring) = silhouette_inset(outline, 0) else {
                return Vec::new();
            };
            DIAG.iter()
                .filter_map(|&(name, d)| {
                    extreme(&ring, d).map(|at| Site {
                        name,
                        at,
                        dir: unit(d),
                    })
                })
                .collect()
        }
    }
}

/// A rectangle in the layer plane at `site`: from `s0` to `s1` along the
/// outward direction (negative is inside the outline), `width` across.
fn footprint(site: &Site, s0: i32, s1: i32, width: i32) -> Shape {
    let (dx, dy) = site.dir;
    let (px, py) = (-dy, dx);
    let w = f64::from(width) / 2.0;
    let pt = |s: i32, t: f64| {
        let s = f64::from(s);
        #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
        Point::new(
            (f64::from(site.at.x) + dx * s + px * t).round_ties_even() as i32,
            (f64::from(site.at.y) + dy * s + py * t).round_ties_even() as i32,
        )
    };
    let mut ring = vec![pt(s0, -w), pt(s1, -w), pt(s1, w), pt(s0, w)];
    if ll_core::flatten::area2(&ring) < 0 {
        ring.reverse();
    }
    vec![ring]
}

/// A piece's combs.
#[derive(Clone, Debug)]
pub struct Combs {
    /// The comb (every site takes the same one).
    pub comb: Comb,
    /// Where they stand.
    pub sites: Vec<Site>,
    /// The filament they're printed in.
    pub filament: Filament,
    /// The printer.
    pub printer: Printer,
    /// Problems found: a layer without solid wood under a comb's fingers.
    pub notes: Vec<String>,
}

/// The comb slots' clearance for `piece`, µm: its recorded fit (from the
/// print fit coupon), else `ll_print::comb::FIT`.
#[must_use]
pub fn fit(piece: &Piece) -> i32 {
    piece
        .make
        .comb_fit_um
        .filter(|f| (-200..=1_000).contains(f))
        .unwrap_or(ll_print::comb::FIT)
}

/// The combs for spaced `piece`, each slot its layer's measured
/// `thickness` (back to front) plus `fit` µm (`ll_print::comb::FIT` until
/// the print fit coupon is read). With `eval` (Full LOD), every layer is
/// checked for solid wood under every comb's fingers.
///
/// # Errors
/// When the piece isn't spaced, has one layer, has no comb sites, or its
/// gap leaves fingers too thin.
pub fn combs(
    piece: &Piece,
    eval: Option<&Evaluation>,
    thickness: &[i32],
    fit: i32,
) -> Result<Combs, String> {
    let Assembly::Spaced { gap } = piece.assembly else {
        return Err("edge combs hold spaced pieces".to_owned());
    };
    if piece.layers.len() < 2 {
        return Err("edge combs need at least two layers".to_owned());
    }
    if thickness.len() != piece.layers.len() {
        return Err(format!(
            "{} layer thicknesses for {} layers",
            thickness.len(),
            piece.layers.len()
        ));
    }
    let spec = CombSpec {
        fit,
        ribs: piece.make.comb_ribs,
        // In a printed frame the lip holds the front layer and the combs
        // stand on it.
        // A front wash's bay needs a closed front finger as long as the
        // bay, standing on the lip.
        open_front: crate::frame_print::frame_printed(piece)
            && crate::frame_print::front_wash(piece).is_none(),
        front_end: match crate::frame_print::wash_bay(piece) {
            0 => ll_print::comb::END,
            bay => bay,
        },
        // An edge-lit back's bay: the back finger reaches across it to the
        // back panel.
        back_end: ll_print::comb::END + crate::frame_print::back_bay(piece),
        gaps: piece.gap_list(),
        ..CombSpec::new(thickness.to_vec(), gap.get())
    };
    let mut comb = comb(&spec).map_err(|e| e.to_string())?;
    // A forward ring's channel can make the printed frame deeper than the
    // combs: their back fingers reach the rest of the way, so a back panel
    // still holds them.
    if crate::front_ring::strip(piece).is_some() {
        let need = crate::front_ring::depth_needed(piece);
        let have = comb.length + crate::frame_print::COMB_PLAY;
        if need > have {
            let longer = CombSpec {
                back_end: spec.back_end + need - have,
                ..spec.clone()
            };
            comb = ll_print::comb::comb(&longer).map_err(|e| e.to_string())?;
        }
    }
    let sites = sites(&piece.outline);
    if sites.is_empty() {
        return Err("no place on the outline for the combs".to_owned());
    }
    let printer = X2D;
    let depth = comb.height - SPINE;
    let mut notes = Vec::new();
    if comb.length > printer.bed.0 {
        notes.push(format!(
            "The combs are {} mm long, longer than the {}'s {} mm bed.",
            ll_export::svg::write::mm(comb.length),
            printer.name,
            ll_export::svg::write::mm(printer.bed.0)
        ));
    }
    if let Some(eval) = eval {
        for site in &sites {
            // Under the fingers, from a little inside the edge (a curved
            // edge falls away across the comb's width) to past their tips.
            let under = footprint(site, -(depth + 500), -300, THICKNESS);
            for (i, layer) in eval.layers.iter().enumerate() {
                let material = &layer.written.written().material;
                let bare = boolean(std::slice::from_ref(&under), material, Bool::Difference)
                    .map_or(i64::MAX, |d| total_area2(&d));
                // Over 0.05 mm² bare.
                if bare > 100_000 {
                    notes.push(format!(
                        "Layer {} has no solid wood under the {} comb's fingers ({} mm in from the edge): give it a solid rim there.",
                        i + 1,
                        place_words(site.name),
                        ll_export::svg::write::mm(depth)
                    ));
                }
            }
        }
    }
    Ok(Combs {
        comb,
        sites,
        filament: crate::filament::structural(piece),
        printer,
        notes,
    })
}

/// Room between combs on the plate, µm.
const PLATE_GAP: i32 = 5_000;

/// The combs as a generic 3MF, laid side by side in the middle of the
/// printer's plate, flat (slots in the plate's plane).
///
/// # Errors
/// When the 3MF can't be written.
pub fn three_mf(c: &Combs) -> Result<Vec<u8>, String> {
    let n = i32::try_from(c.sites.len()).unwrap_or(0);
    let column = n * c.comb.height + (n - 1).max(0) * PLATE_GAP;
    let x0 = (c.printer.bed.0 - c.comb.length) / 2;
    let y0 = (c.printer.bed.1 - column) / 2;
    let parts: Vec<ll_print::Part<'_>> = c
        .sites
        .iter()
        .zip(0..)
        .map(|(s, k)| ll_print::Part {
            name: format!("comb_{}", s.name),
            solid: &c.comb.solid,
            material: c.filament.name.to_string(),
            colour: c.filament.colour,
            at: [x0, y0 + k * (c.comb.height + PLATE_GAP), 0],
        })
        .collect();
    ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())
}

/// The print fit coupon's ply slots for ply `thickness` µm thick, its
/// clearances numbered in Inter.
///
/// # Errors
/// A thickness out of range, or a geometry failure.
pub fn fit_coupon(thickness: i32) -> Result<ll_print::coupon::Coupon, String> {
    use ll_print::coupon::{CAP, STEPS, label, ply_slots};
    let labels = STEPS
        .iter()
        .map(|&s| ll_gen::text::line(&label(s), CAP).map(|l| (l.shapes, l.width)))
        .collect::<Result<Vec<_>, _>>()?;
    ply_slots(thickness, &labels).map_err(|e| e.to_string())
}

/// The print fit coupon's hardware rows (magnet pockets, M3 insert holes,
/// pin holes), labelled in Inter.
///
/// # Errors
/// When a label or the solid can't be made.
pub fn hardware_coupon() -> Result<ll_print::hardware::Hardware, String> {
    ll_print::hardware::hardware(&|s| {
        ll_gen::text::line(s, ll_print::hardware::CAP).map(|l| (l.shapes, l.width))
    })
}

/// The coupon as a generic 3MF, in the middle of the X2D's plate.
///
/// # Errors
/// When the 3MF can't be written.
pub fn fit_coupon_3mf(c: &ll_print::coupon::Coupon) -> Result<Vec<u8>, String> {
    let bed = X2D.bed;
    ll_print::threemf::three_mf(&[ll_print::Part {
        name: "fit_coupon_ply_slots".to_owned(),
        solid: &c.solid,
        material: PLA_BASIC_BLACK.name.to_string(),
        colour: PLA_BASIC_BLACK.colour,
        at: [(bed.0 - c.size.0) / 2, (bed.1 - c.size.1) / 2, 0],
    }])
    .map_err(|e| e.to_string())
}

/// The seconds to print all the combs on one plate (our estimate).
#[must_use]
pub fn print_seconds(c: &Combs) -> f64 {
    let n = u32::try_from(c.sites.len()).unwrap_or(0);
    ll_print::estimate::plate_time(
        &[(&c.comb.solid, n)],
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    )
}

/// The filament for all the combs, in words: "about 3.2 g (1.1 m) of Bambu
/// PLA Basic Black, an estimate".
#[must_use]
pub fn filament_words(c: &Combs) -> String {
    let n = u32::try_from(c.sites.len()).unwrap_or(0);
    let e = ll_print::estimate::filament(
        &c.comb.solid,
        n,
        ll_print::estimate::STRUCTURAL,
        &c.filament,
    );
    let t = print_seconds(c);
    format!(
        "about {:.1} g ({:.1} m) of {}, {}, an estimate",
        e.grams,
        e.metres,
        c.filament.name,
        ll_print::estimate::time_words(t)
    )
}

/// One comb as binary STL.
#[must_use]
pub fn stl(c: &Combs) -> Vec<u8> {
    ll_print::stl::stl(&c.comb.solid)
}

/// The combs for the 3D scene, as blocks in the layer plane: (footprint,
/// back face, thickness), µm, with layer 0's back face at z = 0 and layers
/// `pitch` apart. Fingers reach in between the layers; beside each layer
/// only the spine shows. (Chamfers and the first-layer relief are left out.)
#[must_use]
pub fn scene_blocks(c: &Combs) -> Vec<(Shape, i32, i32)> {
    let depth = c.comb.height - SPINE;
    let origin = c.comb.layer_x.first().copied().unwrap_or(0);
    let mut out = Vec::new();
    for site in &c.sites {
        let finger = footprint(site, -depth, SPINE, THICKNESS);
        let spine = footprint(site, 0, SPINE, THICKNESS);
        let mut from = 0;
        for &(a, b) in &c.comb.slots {
            out.push((finger.clone(), from - origin, a - from));
            out.push((spine.clone(), a - origin, b - a));
            from = b;
        }
        // The front end finger (none on an open-front comb).
        if c.comb.length > from {
            out.push((finger.clone(), from - origin, c.comb.length - from));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;

    fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap_or_else(|e| unreachable!("{e}"))
    }

    #[test]
    fn combs_stand_on_the_diagonals_of_a_round_piece_and_the_sides_of_a_rectangle() {
        let s = sites(&Outline::Circle {
            diameter: um(200_000),
        });
        let names: Vec<&str> = s.iter().map(|s| s.name).collect();
        assert_eq!(names, ["NE", "SE", "SW", "NW"]);
        // On the circle, pointing outward.
        for site in &s {
            let r = libm::hypot(f64::from(site.at.x), f64::from(site.at.y));
            assert!((r - 100_000.0).abs() < 2.0);
            assert!(
                f64::from(site.at.x) * site.dir.0 > 0.0 && f64::from(site.at.y) * site.dir.1 > 0.0
            );
        }
        assert_eq!(s[0].at, Point::new(70_711, -70_711));
        let s = sites(&Outline::RoundedRect {
            w: um(300_000),
            h: um(200_000),
            r: um(10_000),
            frame: None,
        });
        assert_eq!(s[0].at, Point::new(150_000, -50_000));
        assert_eq!(s[2].at, Point::new(-150_000, 50_000));
        assert_eq!(s[2].dir, (-1.0, 0.0));
    }

    #[test]
    fn scene_blocks_put_the_fingers_in_the_gaps() {
        let c = Combs {
            comb: comb(&CombSpec::new(vec![3_000; 3], 6_000))
                .unwrap_or_else(|e| unreachable!("{e}")),
            sites: sites(&Outline::Circle {
                diameter: um(100_000),
            }),
            filament: PLA_BASIC_BLACK,
            printer: X2D,
            notes: Vec::new(),
        };
        let b = scene_blocks(&c);
        // Per site: 4 fingers and 3 spine pieces.
        assert_eq!(b.len(), 4 * 7);
        // The fingers between layers: from 3.075 mm behind layer 0's back
        // face (end finger) and then in each gap, shy of the fit.
        let z: Vec<(i32, i32)> = b[..7].iter().map(|q| (q.1, q.2)).collect();
        assert_eq!(
            z,
            [
                (-3_075, 3_000),
                (-75, 3_150),
                (3_075, 5_850),
                (8_925, 3_150),
                (12_075, 5_850),
                (17_925, 3_150),
                (21_075, 3_000)
            ]
        );
    }

    #[test]
    fn a_stack_with_combs_has_no_spacers_and_checks_its_rims() {
        use crate::export::{assembly_steps, bom, export, layout};
        use crate::key::Lod;
        use crate::pipeline::Evaluator;
        use crate::pipeline::tests::{profiles, stack_piece};
        use crate::scene::{Role, scene};
        use std::collections::BTreeSet;

        let mut p = stack_piece(6_000);
        p.make.combs = true;
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        // No spacer locators scored (the layer number still is), no spacer
        // discs on the sheet.
        let plain = Evaluator::new(64 << 20)
            .evaluate(&stack_piece(6_000), profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        let scores = |e: &crate::pipeline::Evaluation| e.layers[0].written.written().score.len();
        assert_eq!(scores(&plain), scores(&e) + 4);
        let l = layout(&p, 3_000).unwrap_or_else(|| unreachable!());
        assert!(l.spacer_at.is_empty());
        let acks = e.issues.iter().map(|i| i.id).collect::<BTreeSet<_>>();
        let sheet = export(&p, &e, &acks)
            .unwrap_or_else(|e| unreachable!("{e:?}"))
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        assert!(sheet.layout.spacer_at.is_empty());
        // The rims are solid under all four combs.
        let c = combs(&p, Some(&e), &[3_000, 3_000], ll_print::comb::FIT)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(c.notes.is_empty(), "{:?}", c.notes);
        // A layer whose rim is cut away under a comb is noted: shrink the
        // check's idea of the wood by shifting the comb sites inward past
        // the rim (a 60 mm piece's sites on a 120 mm piece's layers).
        let mut small = p.clone();
        small.outline = Outline::Circle {
            diameter: um(60_000),
        };
        let off = combs(&small, Some(&e), &[3_000, 3_000], ll_print::comb::FIT)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(!off.notes.is_empty());
        // Steps and BOM speak of combs.
        let steps = assembly_steps(&p, 1, (304_800, 304_800), 3_000).join("\n");
        assert!(steps.contains("print 4 edge combs (combs.3mf)"), "{steps}");
        assert!(steps.contains("upper right, lower right, lower left and upper left"));
        assert!(!steps.contains("spacer"), "{steps}");
        let lines = bom(&p, &[], (304_800, 304_800), 3_000, "baltic_birch_3mm");
        let text = ll_export::bom::text(&lines).join("\n");
        assert!(text.contains("edge comb, Bambu PLA Basic Black"), "{text}");
        assert!(!text.contains("spacer disc"), "{text}");
        // Printed comb ↔ ply: CA or epoxy, not wood glue.
        assert!(
            text.contains("CA or epoxy (a drop in each comb slot"),
            "{text}"
        );
        assert!(!text.contains("wood glue"), "{text}");
        // The filament total, and its cost once priced.
        let g = ll_print::estimate::filament(
            &c.comb.solid,
            4,
            ll_print::estimate::STRUCTURAL,
            &ll_print::printer::PLA_BASIC_BLACK,
        )
        .grams;
        let line = lines
            .iter()
            .find(|l| l.item == "1.75 mm filament, Bambu PLA Basic Black")
            .unwrap_or_else(|| unreachable!("{text}"));
        assert_eq!(line.qty, format!("{g:.0} g"));
        assert!(!line.note.contains("about"), "{}", line.note);
        let prices = ll_print::estimate::parse_prices("Bambu PLA Basic=20").unwrap();
        let priced = crate::export::bom_priced(
            &p,
            &[],
            (304_800, 304_800),
            3_000,
            &["baltic_birch_3mm".to_owned()],
            &prices,
        );
        let line = priced
            .iter()
            .find(|l| l.item.starts_with("1.75 mm filament"))
            .unwrap_or_else(|| unreachable!());
        assert!(
            line.note
                .ends_with(&format!("; about {:.2} at 20.00 a kg", g / 1_000.0 * 20.0)),
            "{}",
            line.note
        );
        assert!(
            steps.contains("a drop of CA or epoxy in each slot"),
            "{steps}"
        );
        // The 3MF has the four combs.
        let bytes = three_mf(&c).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(bytes.starts_with(b"PK"));
        assert_eq!(stl(&c).len(), 84 + 50 * c.comb.solid.triangles.len());
        // The scene draws the combs, not spacers, and reaches their ends.
        let s = scene(&p, 3_000, (304_800, 304_800));
        assert!(s.parts.iter().all(|q| q.role != Role::Spacer));
        assert_eq!(
            s.parts.iter().filter(|q| q.role == Role::Comb).count(),
            4 * 5
        );
        assert_eq!(s.depth, c.comb.length);
        // Backlit with combs: the back layer keeps its circles for the
        // diffuser's spacer stacks.
        let mut lit = p.clone();
        lit.make.backlit = true;
        let e = Evaluator::new(64 << 20)
            .evaluate(&lit, profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        assert_eq!(scores(&e), scores(&plain));
    }

    #[test]
    fn the_recorded_fit_is_the_slots_clearance() {
        let mut p = ll_gen::recipe::mandala_piece(3, 150_000, 6_000, ll_gen::recipe::Wood::PLY);
        assert_eq!(fit(&p), ll_print::comb::FIT);
        p.make.comb_fit_um = Some(50);
        assert_eq!(fit(&p), 50);
        p.make.comb_fit_um = Some(-500);
        assert_eq!(fit(&p), ll_print::comb::FIT, "out of range");
    }
}
