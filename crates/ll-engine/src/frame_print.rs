//! The printed frame (PLAN §9.2, M4): for a stacked piece small enough
//! for the printer's bed, the stacked-ring frame's shape printed in one
//! piece (`ll_print::frame`), lip and walls, instead of a ring cut around
//! every layer. A round or rectangular piece too big for the bed gets a
//! frame split into pieces ([`cuts`]): at the corners of a rectangle (and
//! the middles of sides too long), in equal arcs round a circle, each
//! joint a half-lap with a filament pin.

use crate::pipeline::{TOL_FULL, outline_contour};
use ll_core::flatten::{area2, flatten};
use ll_mesh::solid::Solid;
use ll_model::join::{Stuff, adhesive};
use ll_model::project::{Assembly, Outline, Piece};
use ll_print::printer::{PLA_BASIC_BLACK, X2D};

/// Room left round a printed part on the bed, µm.
const BED_MARGIN: i32 = 5_000;
/// Most pieces a split frame is printed in.
pub const MAX_PIECES: usize = 16;

/// Whether the frame for `piece` fits the X2D's bed.
#[must_use]
pub fn fits(piece: &Piece) -> bool {
    let (w, h) = piece.outline.size();
    let room = X2D.bed.0.min(X2D.bed.1) - 2 * BED_MARGIN;
    ll_print::frame::across(w) <= room && ll_print::frame::across(h) <= room
}

/// Whether `piece` gets the printed frame: asked for, stacked, not with
/// the laser frame, combs (they stand where the frame goes) or a backlit
/// diffuser behind, and small enough for the bed or split to fit it.
#[must_use]
pub fn frame_printed(piece: &Piece) -> bool {
    piece.make.printed_frame
        && !piece.make.frame
        && !piece.make.combs
        && !piece.make.backlit
        && piece.layers.len() > 1
        && (fits(piece) || cuts(piece).is_some())
}

/// Where a frame too big for the bed is split, radians on the plate (y
/// up, from +x anticlockwise), increasing: `None` when it fits whole, the
/// outline is a silhouette (a cut from the middle can cross its edge more
/// than once), or no split into up to [`MAX_PIECES`] fits.
///
/// A circle is split into the fewest equal arcs that fit, the first cut
/// at 45°; a rectangle at its corners, then each side that's still too
/// long at its middle, until every piece fits.
#[must_use]
pub fn cuts(piece: &Piece) -> Option<Vec<f64>> {
    use core::f64::consts::{FRAC_PI_4, PI, TAU};
    if fits(piece) {
        return None;
    }
    let outline = plate_outline(piece).ok()?;
    let outer = ll_core::ops::offset(
        std::slice::from_ref(&outline),
        ll_print::frame::FIT + ll_print::frame::WALL,
        TOL_FULL,
    )
    .ok()?;
    let window = ll_core::ops::offset(
        std::slice::from_ref(&outline),
        -ll_print::frame::OVERLAP,
        TOL_FULL,
    )
    .ok()?;
    let (outer, window) = (
        outer.first()?.first()?.clone(),
        window.first()?.first()?.clone(),
    );
    let fit = |cuts: &[f64]| -> Vec<bool> {
        (0..cuts.len())
            .map(|i| piece_fits(&outer, &window, cuts, i))
            .collect()
    };
    match &piece.outline {
        Outline::Circle { .. } => (2..=MAX_PIECES).find_map(|n| {
            #[expect(clippy::cast_precision_loss, reason = "at most 16")]
            let step = TAU / n as f64;
            #[expect(clippy::cast_precision_loss, reason = "at most 16")]
            let c: Vec<f64> = (0..n).map(|k| FRAC_PI_4 + step * k as f64).collect();
            fit(&c).iter().all(|&f| f).then_some(c)
        }),
        Outline::RoundedRect { w, h, .. } => {
            let a = libm::atan2(f64::from(h.get()), f64::from(w.get()));
            let mut c = vec![a, PI - a, PI + a, TAU - a];
            loop {
                let ok = fit(&c);
                if ok.iter().all(|&f| f) {
                    return Some(c);
                }
                if c.len() >= MAX_PIECES {
                    return None;
                }
                // Split the widest piece that doesn't fit at its middle.
                let span = |i: usize| {
                    let next = c.get(i + 1).copied().unwrap_or(c[0] + TAU);
                    next - c[i]
                };
                let i = (0..c.len())
                    .filter(|&i| !ok[i])
                    .max_by(|&x, &y| span(x).total_cmp(&span(y)))?;
                let mid = (c[i] + span(i) / 2.0).rem_euclid(TAU);
                c.push(mid);
                c.sort_by(f64::total_cmp);
            }
        }
        Outline::Silhouette { .. } => None,
    }
}

/// Whether piece `i` of a frame split at `cuts` fits the bed when turned
/// to lie along x: its outer edge between its cuts, plus the next lap,
/// and the window's edge (the lip's inside) at both ends.
fn piece_fits(
    outer: &[ll_core::geom::Point],
    window: &[ll_core::geom::Point],
    cuts: &[f64],
    i: usize,
) -> bool {
    use core::f64::consts::{FRAC_PI_2, TAU};
    use ll_print::frame::reach;
    let c0 = cuts[i];
    let c1 = cuts.get(i + 1).copied().unwrap_or(cuts[0] + TAU);
    let lap = f64::from(ll_print::frame::LAP) / reach(outer, c1).max(1.0);
    let end = c1 + lap;
    let turn = -FRAC_PI_2 - (c0 + c1) / 2.0;
    let mut pts: Vec<(f64, f64)> = outer
        .iter()
        .chain(window)
        .map(|p| (f64::from(p.x), f64::from(p.y)))
        .filter(|&(x, y)| (libm::atan2(y, x) - c0).rem_euclid(TAU) <= end - c0)
        .collect();
    for a in [c0, end] {
        for ring in [outer, window] {
            let r = reach(ring, a);
            pts.push((r * libm::cos(a), r * libm::sin(a)));
        }
    }
    let (c, s) = (libm::cos(turn), libm::sin(turn));
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for (x, y) in pts {
        let (u, v) = (x * c - y * s, x * s + y * c);
        lo = (lo.0.min(u), lo.1.min(v));
        hi = (hi.0.max(u), hi.1.max(v));
    }
    let room = f64::from(X2D.bed.0.min(X2D.bed.1) - 2 * BED_MARGIN);
    hi.0 - lo.0 <= room && hi.1 - lo.1 <= room
}

/// The stack's depth, µm: every layer and every gap.
#[must_use]
pub fn depth(piece: &Piece, thickness: i32) -> i32 {
    let n = i32::try_from(piece.layers.len()).unwrap_or(0);
    let gap = match piece.assembly {
        Assembly::Spaced { gap } => gap.get(),
        Assembly::Glued => 0,
    };
    n * thickness + (n - 1).max(0) * gap
}

/// The piece's outline on the plate: y up, one positive ring.
///
/// # Errors
/// When the outline can't be drawn.
pub fn plate_outline(piece: &Piece) -> Result<ll_core::ops::Shape, String> {
    let c = outline_contour(&piece.outline).ok_or("the outline can't be drawn")?;
    // Cut-file y runs down; the plate's runs up.
    let mut ring: Vec<_> = flatten(&c, TOL_FULL)
        .into_iter()
        .map(|p| ll_core::geom::Point::new(p.x, -p.y))
        .collect();
    if area2(&ring) < 0 {
        ring.reverse();
    }
    Ok(vec![ring])
}

/// The print check of `piece`'s printed frame, or `None` when it passes
/// (or there's no printed frame).
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn print_check(piece: &Piece, thickness: i32) -> Result<Option<String>, String> {
    if !frame_printed(piece) {
        return Ok(None);
    }
    let slabs: Vec<_> = frame_slabs(piece, thickness)?
        .into_iter()
        .flat_map(|(s, _)| s)
        .collect();
    crate::print_check::sentence("printed frame", &slabs)
}

/// One printed frame file: the whole frame, or a piece of a split one.
#[derive(Clone, Debug)]
pub struct FramePart {
    /// Its file name without the extension: `frame`, or `frame_1` … for
    /// pieces.
    pub file: String,
    /// Its solid.
    pub solid: Solid,
    /// Its 3MF, alone in the middle of the X2D's plate, PLA Basic Black.
    pub three_mf: Vec<u8>,
}

/// One frame file's slabs, and its solid when already meshed.
type FileSlabs = (Vec<ll_mesh::solid::SlabSpec>, Option<Solid>);

/// The frame's slabs, one list per file, in the design's place on the
/// plate (y up).
fn frame_slabs(piece: &Piece, thickness: i32) -> Result<Vec<FileSlabs>, String> {
    let outline = [plate_outline(piece)?];
    let d = depth(piece, thickness);
    Ok(match cuts(piece) {
        Some(c) => ll_print::frame::split(&outline, d, &c)?
            .into_iter()
            .map(|p| (p.slabs, Some(p.solid)))
            .collect(),
        None => vec![(ll_print::frame::slabs(&outline, d)?, None)],
    })
}

/// The printed frame's files (one, or one per piece of a split frame) and
/// their filament and time in words.
///
/// # Errors
/// When the piece doesn't get a printed frame, or meshing fails.
pub fn printed_frame(piece: &Piece, thickness: i32) -> Result<(Vec<FramePart>, String), String> {
    if !frame_printed(piece) {
        return Err("this piece doesn't get a printed frame".to_owned());
    }
    let all = frame_slabs(piece, thickness)?;
    let n = all.len();
    let mut parts = Vec::with_capacity(n);
    for (k, (slabs, solid)) in all.into_iter().enumerate() {
        let solid = match solid {
            Some(s) => s,
            None => ll_mesh::solid::slab_stack(&slabs).map_err(|e| e.to_string())?,
        };
        let file = if n == 1 {
            "frame".to_owned()
        } else {
            format!("frame_{}", k + 1)
        };
        let (lo, hi) = solid.bounds();
        let three_mf = ll_print::threemf::three_mf(&[ll_print::Part {
            name: file.clone(),
            solid: &solid,
            material: PLA_BASIC_BLACK.name.to_owned(),
            colour: PLA_BASIC_BLACK.colour,
            at: [
                (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
                (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
                0,
            ],
        }])
        .map_err(|e| e.to_string())?;
        parts.push(FramePart {
            file,
            solid,
            three_mf,
        });
    }
    let (mut grams, mut metres, mut secs) = (0.0, 0.0, 0.0);
    for p in &parts {
        let e = ll_print::estimate::filament(
            &p.solid,
            1,
            ll_print::estimate::STRUCTURAL,
            PLA_BASIC_BLACK,
        );
        grams += e.grams;
        metres += e.metres;
        secs += ll_print::estimate::plate_time(
            &[(&p.solid, 1)],
            ll_print::estimate::STRUCTURAL,
            ll_print::estimate::X2D_STANDARD,
        );
    }
    let plates = if n == 1 {
        String::new()
    } else {
        format!("{n} pieces, one plate each: ")
    };
    let words = format!(
        "{plates}about {grams:.0} g ({metres:.1} m) of {}, {}, an estimate",
        PLA_BASIC_BLACK.name,
        ll_print::estimate::time_words(secs)
    );
    Ok((parts, words))
}

/// How many pieces the printed frame is in (1 when whole).
#[must_use]
pub fn pieces(piece: &Piece) -> usize {
    cuts(piece).map_or(1, |c| c.len())
}

/// The assembly step for the printed frame.
#[must_use]
pub fn step(piece: &Piece, thickness: i32) -> String {
    let n = pieces(piece);
    let join = if n > 1 {
        format!(
            "Frame (printed in {n} pieces, frame_1.3mf to frame_{n}.3mf: print each front face down, no supports): first join the pieces into a ring, face down on a flat table. Each piece's inner lap drops down inside the next piece's outer lap; push a pin cut from 1.75 mm filament, {} mm long, into the hole in each joint, and wick {} into the joints. Then lay it face down,",
            ll_export::svg::write::mm(depth(piece, thickness) + ll_print::frame::LIP),
            adhesive(Stuff::Pla, Stuff::Pla)
        )
    } else {
        "Frame (printed, frame.3mf: print it front face down, no supports): lay it face down,"
            .to_owned()
    };
    format!(
        "{join} drop the finished stack in from the back, front layer first, so the front layer's rim rests on the 3 mm lip, and fix the back layer's edge to the walls with a few dots of {} (wood glue can't grip the print). The walls are {} mm deep, the stack's depth. Hang it from the back layer's hang hole.",
        adhesive(Stuff::Pla, Stuff::Wood),
        ll_export::svg::write::mm(depth(piece, thickness))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};

    #[test]
    fn a_small_stack_gets_a_frame_its_depth_and_a_big_one_none() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert!(frame_printed(&p));
        // 3 layers of 3 mm, 2 gaps of 6 mm.
        assert_eq!(depth(&p, 3_000), 21_000);
        let (parts, words) = printed_frame(&p, 3_000).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].file, "frame");
        assert!(parts[0].solid.is_closed());
        assert_eq!(parts[0].solid.bounds().1[2], ll_print::frame::LIP + 21_000);
        assert!(parts[0].three_mf.starts_with(b"PK"));
        assert!(words.contains("min to print"), "{words}");
        assert!(step(&p, 3_000).contains("21 mm deep"));
        // The scene shows its walls through the stack and its lip in front.
        let s = crate::scene::scene(&p, 3_000, (304_800, 304_800));
        let f: Vec<_> = s
            .parts
            .iter()
            .filter(|q| q.role == crate::scene::Role::PrintedFrame)
            .collect();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].z, f[0].thick), (0, 21_000));
        assert_eq!((f[1].z, f[1].thick), (21_000, ll_print::frame::LIP));
        assert_eq!(s.depth, 21_000 + ll_print::frame::LIP);
        // 260 mm: 276.4 mm across, too big for the bed whole, so split.
        let mut big = mandala_piece(3, 260_000, 6_000, Wood::PLY);
        big.make.printed_frame = true;
        assert!(frame_printed(&big) && cuts(&big).is_some());
        // Not with the laser frame or combs.
        p.make.frame = true;
        assert!(!frame_printed(&p));
        p.make.frame = false;
        p.make.combs = true;
        assert!(!frame_printed(&p));
    }

    #[test]
    fn a_round_frame_passes_the_print_check() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert_eq!(print_check(&p, 3_000), Ok(None));
        p.make.printed_frame = false;
        assert_eq!(print_check(&p, 3_000), Ok(None));
    }

    #[test]
    fn big_frames_split_into_pieces_that_fit_the_bed() {
        use ll_model::units::Um;
        let room = X2D.bed.0 - 2 * BED_MARGIN;
        let check = |p: &Piece, n: usize| {
            let c = cuts(p).unwrap();
            assert_eq!(c.len(), n, "{c:?}");
            let (parts, words) = printed_frame(p, 3_000).unwrap();
            assert_eq!(parts.len(), n);
            for (k, f) in parts.iter().enumerate() {
                assert_eq!(f.file, format!("frame_{}", k + 1));
                assert!(f.solid.is_closed());
                let (lo, hi) = f.solid.bounds();
                assert!(
                    hi[0] - lo[0] <= room && hi[1] - lo[1] <= room,
                    "{lo:?} {hi:?}"
                );
            }
            assert!(
                words.starts_with(&format!("{n} pieces, one plate each")),
                "{words}"
            );
            let st = step(p, 3_000);
            assert!(
                st.contains(&format!("frame_{n}.3mf")) && st.contains("1.75 mm filament"),
                "{st}"
            );
        };
        // A 300 mm circle: 4 quarters (halves and thirds are too long).
        let mut p = mandala_piece(3, 300_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        check(&p, 4);
        assert_eq!(print_check(&p, 3_000), Ok(None));
        // A 400 × 200 rectangle: its corners, and the long sides' middles.
        p.outline = Outline::RoundedRect {
            w: Um::new_checked(400_000).unwrap(),
            h: Um::new_checked(200_000).unwrap(),
            r: Um::new_checked(10_000).unwrap(),
        };
        check(&p, 6);
        assert_eq!(print_check(&p, 3_000), Ok(None));
        // Silhouettes aren't split.
        p.outline = Outline::Silhouette {
            w: Um::new_checked(300_000).unwrap(),
            h: Um::new_checked(300_000).unwrap(),
            frame: Um::new_checked(4_000).unwrap(),
            points: std::sync::Arc::new(vec![
                (-150_000, -150_000),
                (150_000, -150_000),
                (150_000, 150_000),
                (-150_000, 150_000),
            ]),
            regions: std::sync::Arc::new(Vec::new()),
        };
        assert!(cuts(&p).is_none() && !frame_printed(&p));
    }
}
