//! Test prints ("coupons", PLAN §9.2, M4): small parts that measure what a
//! printer and its filament do, so printed parts fit. Each comes as the
//! files to print and words on printing and reading it. The app's
//! Preferences and `ll-cli print-coupon` both make them here.

use ll_export::svg::write::mm;

/// Files to write: (name, bytes).
pub type Files = Vec<(String, Vec<u8>)>;

/// A test print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coupon {
    /// Slots for ply this thick (µm): the combs' fit.
    Fit(i32),
    /// Squares of diffuser, thin to thick.
    Diffuser,
    /// White chips at set distances over an LED strip (its id; the owner's
    /// if `None`): a light board's and a forward ring's distance.
    Distance(Option<&'static str>),
    /// Magnet pockets, insert holes and pin holes.
    Hardware,
    /// PLA and PETG tabs joined three ways, to pull apart.
    Bond,
    /// A split frame's joint at each clearance.
    Joints,
}

/// The files of `coupon`, and how to print and read it, a line to each step.
///
/// # Errors
/// A thickness no coupon is made for, a strip without LEDs per metre, or a
/// geometry failure.
pub fn build(coupon: Coupon) -> Result<(Files, Vec<String>), String> {
    match coupon {
        Coupon::Fit(thickness) => fit(thickness),
        Coupon::Diffuser => diffuser(),
        Coupon::Distance(strip) => distance(strip.unwrap_or(DEFAULT_STRIP)),
        Coupon::Hardware => hardware(),
        Coupon::Bond => bond(),
        Coupon::Joints => joints(),
    }
}

/// The print fit coupon for ply `thickness` µm thick.
fn fit(thickness: i32) -> Result<(Files, Vec<String>), String> {
    let c = crate::combs::fit_coupon(thickness)?;
    let files = vec![
        (
            "print_coupon.3mf".to_owned(),
            crate::combs::fit_coupon_3mf(&c)?,
        ),
        ("print_coupon.stl".to_owned(), ll_print::stl::stl(&c.solid)),
    ];
    let wide = |k: usize| mm(c.slots[k].1 - c.slots[k].0);
    let lines = vec![
        format!(
            "Test print for {} mm ply: {} × {} mm, {} slots from {} to {} mm wide.",
            mm(thickness),
            mm(c.size.0),
            mm(c.size.1),
            c.slots.len(),
            wide(0),
            wide(c.slots.len() - 1),
        ),
        format!(
            "Filament: about {:.1} g, an estimate.",
            ll_print::estimate::filament(
                &c.solid,
                1,
                ll_print::estimate::STRUCTURAL,
                &ll_print::printer::PLA_BASIC_BLACK
            )
            .grams
        ),
        "Print it flat in the filament the combs will use, with Bambu Studio's elephant-foot compensation at 0 (the test print allows for it, as the combs do).".to_owned(),
        "Push a scrap of the ply into each slot. Each slot is numbered in hundredths of a mm over the ply's thickness: pick the snuggest one that takes the scrap all the way without forcing. That's the comb fit: +10 is 0.1.".to_owned(),
    ];
    Ok((files, lines))
}

/// The owner's strip: the distance coupon's default.
const DEFAULT_STRIP: &str = "btf-ws2812b-eco-60-ip30";

/// The diffuser distance coupon for strip `id`: a black holder over the
/// strip and a white chip for each distance, in one 3MF.
fn distance(id: &str) -> Result<(Files, Vec<String>), String> {
    use ll_print::diffuser::{DISTANCES, THICKNESS, distance_coupon};
    let st = ll_model::led::strip(id).ok_or("no such strip")?;
    let pitch = i32::try_from(1_000_000 / st.per_metre.max(1)).map_err(|e| e.to_string())?;
    let c = distance_coupon(st.width, st.height, pitch, THICKNESS)?;
    let (black, white) = (
        ll_print::printer::PLA_BASIC_BLACK,
        ll_print::printer::PLA_BASIC_JADE_WHITE,
    );
    let names: Vec<String> = DISTANCES
        .iter()
        .map(|d| format!("chip {} mm", mm(*d)))
        .collect();
    // The holder at the plate's front, the chips in a row behind it.
    let mut parts = vec![ll_print::Part {
        name: "distance holder".to_owned(),
        solid: &c.holder,
        material: black.name.to_string(),
        colour: black.colour,
        at: [20_000, 20_000, 0],
    }];
    let chip_x = c.cell + 5_000;
    for (k, (chip, name)) in c.chips.iter().zip(&names).enumerate() {
        let k = i32::try_from(k).map_err(|e| e.to_string())?;
        parts.push(ll_print::Part {
            name: name.clone(),
            solid: chip,
            material: white.name.to_string(),
            colour: white.colour,
            at: [20_000 + k * chip_x, 20_000 + c.size.1 + 10_000, 0],
        });
    }
    let bytes = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
    let grams = |s: &ll_mesh::solid::Solid, f: &ll_print::printer::Filament, p| {
        ll_print::estimate::filament(s, 1, p, f).grams
    };
    let chip_g: f64 = c
        .chips
        .iter()
        .map(|s| grams(s, &white, ll_print::diffuser::SOLID))
        .sum();
    Ok((
        vec![
            ("distance_coupon.3mf".to_owned(), bytes),
            ("distance_holder.stl".to_owned(), ll_print::stl::stl(&c.holder)),
        ],
        vec![
            format!(
                "Distance test print for {}: a holder {} × {} × {} mm with {} cells, each {} mm along the strip (two LEDs), and a {} mm white chip for each.",
                st.name,
                mm(c.size.0),
                mm(c.size.1),
                mm(c.size.2),
                DISTANCES.len(),
                mm(c.cell),
                mm(THICKNESS)
            ),
            format!(
                "Filament: about {:.0} g of {} and {:.0} g of {}, an estimate. Print the holder bottom down; the chips flat on the textured plate with every layer solid, one wall loop and no ironing, as a diffuser is printed.",
                grams(&c.holder, &black, ll_print::estimate::STRUCTURAL),
                black.name,
                chip_g,
                white.name
            ),
            format!(
                "Lay a length of the strip LEDs up on a table, set the holder over it (the slot underneath straddles the strip), drop a chip into each cell (it rests on the ledge) and light the strip warm white at the brightness you'll use. The chips sit {} mm above the LEDs, from the end where the chip sits deepest.",
                DISTANCES.iter().map(|d| mm(*d)).collect::<Vec<_>>().join(", ")
            ),
            "Look straight down: the nearest chip that shows an even glow, no dots, is your diffuser distance. It's for a light board's distance and for a forward ring's standoff. Until you set them, the board's is 1.5 × the LED pitch and the ring's 10 mm.".to_owned(),
        ],
    ))
}

/// The printed-diffuser thickness coupon.
fn diffuser() -> Result<(Files, Vec<String>), String> {
    let squares = ll_print::diffuser::thickness_coupon().map_err(|e| e.to_string())?;
    let white = ll_print::printer::PLA_BASIC_JADE_WHITE;
    let names: Vec<String> = squares
        .iter()
        .map(|(t, _)| format!("diffuser_{}mm", mm(*t)))
        .collect();
    let parts: Vec<ll_print::Part<'_>> = squares
        .iter()
        .zip(&names)
        .zip(0..)
        .map(|(((_, s), name), k)| ll_print::Part {
            name: name.clone(),
            solid: s,
            material: white.name.to_string(),
            colour: white.colour,
            // Four 30 mm squares 5 mm apart, in the middle of the plate.
            at: [60_500 + k * 35_000, 113_000, 0],
        })
        .collect();
    let bytes = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
    Ok((
        vec![("diffuser_coupon.3mf".to_owned(), bytes)],
        vec![
            "Diffuser test print: four 30 mm squares, 0.4, 0.6, 0.8 and 1.2 mm thick (1 to 4 holes), in Bambu PLA Basic Jade White.".to_owned(),
            "Print them flat on the textured plate with every layer solid, one wall loop and no ironing, as a diffuser is printed.".to_owned(),
            "Hold each in front of your light at the piece's diffuser distance (18 mm): the thinnest that hides every LED is the one to print. It's 0.8 mm until you say.".to_owned(),
        ],
    ))
}

/// The magnet, insert and pin coupon.
fn hardware() -> Result<(Files, Vec<String>), String> {
    let c = crate::combs::hardware_coupon()?;
    let (pla, x2d) = (ll_print::printer::PLA_BASIC_BLACK, ll_print::printer::X2D);
    let bytes = ll_print::threemf::three_mf(&[ll_print::Part {
        name: "fit_coupon_hardware".to_owned(),
        solid: &c.solid,
        material: pla.name.to_string(),
        colour: pla.colour,
        at: [(x2d.bed.0 - c.size.0) / 2, (x2d.bed.1 - c.size.1) / 2, 0],
    }])
    .map_err(|e| e.to_string())?;
    let e = ll_print::estimate::filament(&c.solid, 1, ll_print::estimate::STRUCTURAL, &pla);
    let t = ll_print::estimate::plate_time(
        &[(&c.solid, 1)],
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    );
    Ok((
        vec![
            ("hardware_coupon.3mf".to_owned(), bytes),
            ("hardware_coupon.stl".to_owned(), ll_print::stl::stl(&c.solid)),
        ],
        vec![
            format!(
                "Hardware test print: {} × {} × {} mm; about {:.0} g of {}, {}, an estimate.",
                mm(c.size.0),
                mm(c.size.1),
                mm(ll_print::hardware::THICKNESS),
                e.grams,
                pla.name,
                ll_print::estimate::time_words(t)
            ),
            "Print it flat in the filament the parts will use, elephant-foot compensation at 0.".to_owned(),
            "Magnet rows (6x3, 8x3, 10x2): pockets from 0.05 mm under the magnet to 0.15 mm over, numbered in hundredths. Press a magnet into each by thumb: the tightest that goes fully in without cracking the wall is the press fit.".to_owned(),
            "M3 row: 4.0, 4.1 and 4.2 mm holes for heat-set inserts. Melt one into each; use the one that goes in straight and holds when you turn a screw in it.".to_owned(),
            "PIN row: 1.75 mm filament pin holes, 0.05 to 0.25 mm over. The snug one that still slides is the pin fit.".to_owned(),
        ],
    ))
}

/// The PLA–PETG bond-test coupon: the fused and clip pairs on one plate,
/// the interlock pair on its own.
fn bond() -> Result<(Files, Vec<String>), String> {
    use ll_print::printer::{PETG_HF_BLACK, PLA_BASIC_JADE_WHITE, X2D};
    let (lap_pla, lap_petg) = ll_print::bond::lap_pair()?;
    let (clip_pla, clip_petg) = ll_print::bond::clip_pair()?;
    // Rows: the lap pair, then the clip pair 25 mm above with the PETG
    // tab 15 mm along, clear of the dovetail.
    let row = ll_print::bond::CLIP_WIDTH + 9_000;
    let apart = 15_000;
    let placed = [
        ("FUSE PLA", &lap_pla, PLA_BASIC_JADE_WHITE, (0, 0)),
        ("FUSE PETG", &lap_petg, PETG_HF_BLACK, (0, 0)),
        ("CLIP PLA", &clip_pla, PLA_BASIC_JADE_WHITE, (0, row)),
        ("CLIP PETG", &clip_petg, PETG_HF_BLACK, (apart, row)),
    ];
    let (mut lo, mut hi) = ([i32::MAX; 2], [i32::MIN; 2]);
    for (_, s, _, at) in &placed {
        let (a, b) = s.bounds();
        lo = [lo[0].min(a[0] + at.0), lo[1].min(a[1] + at.1)];
        hi = [hi[0].max(b[0] + at.0), hi[1].max(b[1] + at.1)];
    }
    let mid = |l: i32, h: i32, bed: i32| (bed - (h - l)) / 2 - l;
    let shift = (mid(lo[0], hi[0], X2D.bed.0), mid(lo[1], hi[1], X2D.bed.1));
    let parts: Vec<ll_print::Part<'_>> = placed
        .iter()
        .map(|(name, s, f, at)| ll_print::Part {
            name: (*name).to_owned(),
            solid: s,
            material: f.name.to_string(),
            colour: f.colour,
            at: [at.0 + shift.0, at.1 + shift.1, 0],
        })
        .collect();
    let main = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
    let (a, b) = lap_pla.bounds();
    let (c, d) = lap_petg.bounds();
    let at = [
        mid(a[0].min(c[0]), b[0].max(d[0]), X2D.bed.0),
        mid(a[1].min(c[1]), b[1].max(d[1]), X2D.bed.1),
        0,
    ];
    let inter = ll_print::threemf::three_mf(&[
        ll_print::Part {
            name: "INTERLOCK PLA".to_owned(),
            solid: &lap_pla,
            material: PLA_BASIC_JADE_WHITE.name.to_string(),
            colour: PLA_BASIC_JADE_WHITE.colour,
            at,
        },
        ll_print::Part {
            name: "INTERLOCK PETG".to_owned(),
            solid: &lap_petg,
            material: PETG_HF_BLACK.name.to_string(),
            colour: PETG_HF_BLACK.colour,
            at,
        },
    ])
    .map_err(|e| e.to_string())?;
    let grams = |solids: &[&ll_mesh::solid::Solid], f: ll_print::printer::Filament| {
        solids
            .iter()
            .map(|s| ll_print::estimate::filament(s, 1, ll_print::estimate::STRUCTURAL, &f).grams)
            .sum::<f64>()
    };
    let t = ll_print::estimate::plate_time(
        &[
            (&lap_pla, 1),
            (&lap_petg, 1),
            (&clip_pla, 1),
            (&clip_petg, 1),
        ],
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    );
    Ok((
        vec![
            ("bond_test.3mf".to_owned(), main),
            ("bond_interlock.3mf".to_owned(), inter),
        ],
        vec![
            format!(
                "Bond test print (bond_test.3mf, both nozzles: {} and {}): FUSE, a PLA and a PETG tab printed overlapping in a {} mm half-lap, the PETG on the PLA; CLIP, a PLA tab with a dovetail and a PETG tab with its socket ({} mm clear), printed apart. About {:.0} g of PLA and {:.0} g of PETG, {} (without the nozzle changes), an estimate.",
                PLA_BASIC_JADE_WHITE.name,
                PETG_HF_BLACK.name,
                mm(ll_print::bond::LAP),
                mm(ll_print::bond::CLEAR),
                grams(&[&lap_pla, &clip_pla], PLA_BASIC_JADE_WHITE),
                grams(&[&lap_petg, &clip_petg], PETG_HF_BLACK),
                ll_print::estimate::time_words(t)
            ),
            "bond_interlock.3mf: the FUSE tabs again, for the slicer's beam interlocking between the two filaments. Turn it on in the process settings for this plate before slicing (Bambu Studio and Orca call it interlocking beam; check the name in your version). Try 2 or 3 beam widths if you can, one print each, and mark each pair.".to_owned(),
            "Print both flat, elephant-foot compensation at 0. Slide the CLIP tabs together: the dovetail drops into its socket from above.".to_owned(),
            "Hook a finger through each tab's hole and pull each pair apart by hand. FUSE: PLA and PETG release like a support interface, so expect it to part easily; if it does, the join matrix is right to keep them from being printed touching. INTERLOCK: if it holds as well as a single piece, interlocking is worth using for this pair. CLIP: it should hold until the plastic gives; that's the mechanical default.".to_owned(),
        ],
    ))
}

/// The split frame joint coupon: a row per clearance, the two pieces
/// of each pair side by side and apart.
fn joints() -> Result<(Files, Vec<String>), String> {
    use ll_print::frame::{COUPON_HEIGHT, LAP, WALL};
    use ll_print::printer::{PLA_BASIC_BLACK, X2D};
    let pairs = crate::frame_print::joint_coupon()?;
    let apart = 6_000;
    let mut placed = Vec::new();
    let mut y = 0;
    for p in &pairs {
        let (a, b) = p.outer.bounds();
        let (c, d) = p.inner.bounds();
        let label = mm(p.clearance);
        placed.push((format!("joint {label} outer"), &p.outer, [-a[0], y - a[1]]));
        let x = b[0] - a[0] + apart;
        placed.push((
            format!("joint {label} inner"),
            &p.inner,
            [x - c[0], y - c[1]],
        ));
        y += (b[1] - a[1]).max(d[1] - c[1]) + 8_000;
    }
    let (mut lo, mut hi) = ([i32::MAX; 2], [i32::MIN; 2]);
    for (_, s, at) in &placed {
        let (a, b) = s.bounds();
        lo = [lo[0].min(a[0] + at[0]), lo[1].min(a[1] + at[1])];
        hi = [hi[0].max(b[0] + at[0]), hi[1].max(b[1] + at[1])];
    }
    let mid = |l: i32, h: i32, bed: i32| (bed - (h - l)) / 2 - l;
    let shift = [mid(lo[0], hi[0], X2D.bed.0), mid(lo[1], hi[1], X2D.bed.1)];
    if hi[0] - lo[0] > X2D.bed.0 || hi[1] - lo[1] > X2D.bed.1 {
        return Err("the joint coupon doesn't fit the bed".to_owned());
    }
    let parts: Vec<ll_print::Part<'_>> = placed
        .iter()
        .map(|(name, s, at)| ll_print::Part {
            name: name.clone(),
            solid: s,
            material: PLA_BASIC_BLACK.name.to_string(),
            colour: PLA_BASIC_BLACK.colour,
            at: [at[0] + shift[0], at[1] + shift[1], 0],
        })
        .collect();
    let bytes = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
    let solids: Vec<(&ll_mesh::solid::Solid, u32)> =
        placed.iter().map(|(_, s, _)| (*s, 1)).collect();
    let grams: f64 = solids
        .iter()
        .map(|(s, _)| {
            ll_print::estimate::filament(s, 1, ll_print::estimate::STRUCTURAL, &PLA_BASIC_BLACK)
                .grams
        })
        .sum();
    let t = ll_print::estimate::plate_time(
        &solids,
        ll_print::estimate::STRUCTURAL,
        ll_print::estimate::X2D_STANDARD,
    );
    Ok((
        vec![("joint_coupon.3mf".to_owned(), bytes)],
        vec![
            format!(
                "Joint test print (joint_coupon.3mf): {} pairs of split frame wall, {} mm thick and {} mm tall, each pair joined by the frame's {} mm half-lap at {} mm clearance (labelled in hundredths on the inner piece); about {:.0} g of {}, {}, an estimate.",
                pairs.len(),
                mm(WALL),
                mm(COUPON_HEIGHT),
                mm(LAP),
                pairs
                    .iter()
                    .map(|p| mm(p.clearance))
                    .collect::<Vec<_>>()
                    .join(", "),
                grams,
                PLA_BASIC_BLACK.name,
                ll_print::estimate::time_words(t)
            ),
            "Print it flat as it comes, elephant-foot compensation at 0, in the filament you'll print the frame in.".to_owned(),
            "Drop each inner piece's lap onto its outer piece's lap from above and push a 1.75 mm filament pin through the hole they share. The snuggest pair that goes together by hand without forcing, pin and all, is the frame joint: 15 is 0.15.".to_owned(),
        ],
    ))
}
