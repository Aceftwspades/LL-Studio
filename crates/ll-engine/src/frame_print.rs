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
use ll_print::printer::X2D;

/// Room left round a printed part on the bed, µm.
const BED_MARGIN: i32 = 5_000;
/// Most pieces a split frame is printed in.
pub const MAX_PIECES: usize = 16;

/// The printed frame's wall thickness for `piece`, µm: the one asked for
/// (`make.frame_wall_um`, within `frame::WALL_RANGE`), else 8 mm.
#[must_use]
pub fn wall(piece: &Piece) -> i32 {
    piece
        .make
        .frame_wall_um
        .filter(|w| ll_print::frame::WALL_RANGE.contains(w))
        .unwrap_or(ll_print::frame::WALL)
        .max(crate::front_ring::wall_needed(piece))
        .max(groove_wall(piece))
        .min(ll_print::frame::WALL_MAX)
}

/// The printed frame's front edge chamfer for `piece`, µm: the one asked
/// for (`make.frame_chamfer_um`, within `frame::CHAMFER_RANGE`), else 0
/// (square).
#[must_use]
pub fn chamfer(piece: &Piece) -> i32 {
    piece
        .make
        .frame_chamfer_um
        .filter(|c| ll_print::frame::CHAMFER_RANGE.contains(c))
        .unwrap_or(0)
}

/// The gap rings' strips that get grooves: with `make.ring_grooves`, each
/// ring's strip, its gap.
fn grooved(piece: &Piece) -> Vec<(usize, ll_model::led::Strip)> {
    if !piece.make.ring_grooves {
        return Vec::new();
    }
    piece
        .make
        .led_rings
        .iter()
        .filter_map(|r| Some((usize::try_from(r.gap).ok()?, r.strip()?)))
        .filter(|(g, _)| g + 1 < piece.layers.len())
        .collect()
}

/// The deepest groove, µm (0 without grooves): the tallest grooved strip.
#[must_use]
pub fn groove_depth(piece: &Piece) -> i32 {
    grooved(piece)
        .iter()
        .map(|(_, s)| s.height)
        .max()
        .unwrap_or(0)
}

/// The wall grooves need with a back panel's insert pockets on its middle
/// line: a groove, 1 mm, then the pocket's radius each side of the middle.
fn groove_wall(piece: &Piece) -> i32 {
    let d = groove_depth(piece);
    if d == 0 || !piece.make.frame_back {
        return 0;
    }
    2 * (d + 1_000 + ll_print::frame::INSERT_HOLE_RANGE.end() / 2)
}

/// The grooves in the walls for the gap rings: each a band round the
/// wall's inside face as deep as its strip is tall, as wide as the strip
/// and 0.3 mm, centred on its gap (z from the frame's front face).
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn grooves(
    piece: &Piece,
    thickness: i32,
) -> Result<Vec<(Vec<ll_core::ops::Shape>, i32, i32)>, String> {
    use ll_print::frame::{FIT, LIP};
    let rings = grooved(piece);
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    let t = thickness.max(1);
    let gaps = crate::scene::real_gaps(piece, t);
    let n = piece.layers.len();
    let z_of = |i: usize| i32::try_from(i).unwrap_or(0) * t + gaps.iter().take(i).sum::<i32>();
    let front = z_of(n - 1) + t;
    let outline = [plate_outline(piece)?];
    let e = |e: ll_core::ops::OpError| e.to_string();
    let mut out = Vec::new();
    for (g, s) in rings {
        let Some(&depth) = gaps.get(g) else {
            continue;
        };
        let outer = ll_core::ops::offset(&outline, FIT + s.height, TOL_FULL).map_err(e)?;
        let inner = ll_core::ops::offset(&outline, FIT - 100, TOL_FULL).map_err(e)?;
        let band =
            ll_core::ops::boolean(&outer, &inner, ll_core::ops::Bool::Difference).map_err(e)?;
        // The gap's middle, from the frame's front face.
        let mid = LIP + wash_bay(piece) + (front - (z_of(g) + t + depth / 2));
        let half = (s.width + 300) / 2;
        out.push((band, mid - half, mid + half));
    }
    Ok(out)
}

/// Whether the frame for `piece` fits the X2D's bed.
#[must_use]
pub fn fits(piece: &Piece) -> bool {
    let (w, h) = piece.outline.size();
    let room = X2D.bed.0.min(X2D.bed.1) - 2 * BED_MARGIN;
    let t = wall(piece);
    ll_print::frame::across_walled(w, t) <= room && ll_print::frame::across_walled(h, t) <= room
}

/// Whether `piece` gets the printed frame: asked for, stacked, not with
/// the laser frame or a backlit diffuser behind, and small enough for the
/// bed or split to fit it. With edge combs, the combs stand in notches in
/// its walls ([`notches`]), clear of a split frame's joints.
#[must_use]
pub fn frame_printed(piece: &Piece) -> bool {
    piece.make.printed_frame
        && !piece.make.frame
        && !piece.make.backlit
        && piece.layers.len() > 1
        && (!with_combs(piece) || !crate::combs::sites(&piece.outline).is_empty())
        && (fits(piece) || cuts(piece).is_some())
}

/// Whether `piece` has edge combs that its printed frame (if any) must
/// take: combs asked for on a spaced piece.
#[must_use]
pub fn with_combs(piece: &Piece) -> bool {
    piece.make.combs && matches!(piece.assembly, Assembly::Spaced { .. })
}

/// How far a comb may move along the stack in its notch, µm: the walls
/// stand this much deeper than the combs are long.
pub const COMB_PLAY: i32 = 200;

/// The comb sites on the plate (y up): each site's point and outward
/// direction.
fn plate_sites(piece: &Piece) -> Vec<(ll_core::geom::Point, (f64, f64))> {
    crate::combs::sites(&piece.outline)
        .into_iter()
        .map(|s| {
            (
                ll_core::geom::Point::new(s.at.x, -s.at.y),
                (s.dir.0, -s.dir.1),
            )
        })
        .collect()
}

/// The LED wires' channel in the printed frame's wall, µm: its width, and
/// how far it goes into the wall past the frame's fit.
pub const WIRE_CHANNEL: (i32, i32) = (4_000, 2_500);
/// The hole in the screwed-on back panel over the wire channel, µm.
pub const WIRE_HOLE: i32 = 5_000;

/// A notch in the printed frame's walls, above the lip: where it stands on
/// the outline (plate, y up), its outward direction, half its width and
/// how far out it reaches, µm.
#[derive(Clone, Copy, Debug)]
struct Notch {
    at: ll_core::geom::Point,
    dir: (f64, f64),
    half: i32,
    out: i32,
}

/// Whether `piece`'s printed frame carries a wire channel: it has LED
/// rings in its gaps, or a front wash.
#[must_use]
pub fn has_wire_channel(piece: &Piece) -> bool {
    matches!(piece.assembly, Assembly::Spaced { .. })
        && (!piece.make.led_rings.is_empty()
            || piece.make.front_wash.is_some()
            || piece.make.back_wash.is_some())
}

/// The wire channel's place on the plate (y up): the bottom of the
/// outline, straight down from its middle, and the outward direction.
#[must_use]
pub fn wire_channel_at(piece: &Piece) -> Option<(ll_core::geom::Point, (f64, f64))> {
    if !has_wire_channel(piece) {
        return None;
    }
    let ring = plate_outline(piece).ok()?.into_iter().next()?;
    let r = ll_print::frame::reach(&ring, -core::f64::consts::FRAC_PI_2);
    #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
    let y = -(libm::round(r) as i32);
    Some((ll_core::geom::Point::new(0, y), (0.0, -1.0)))
}

/// Every notch in `piece`'s printed frame's walls: one per edge comb, and
/// the LED wires' channel.
fn wall_notches(piece: &Piece) -> Vec<Notch> {
    use ll_print::comb::{SPINE, THICKNESS};
    use ll_print::frame::{FIT, NOTCH_FIT};
    let mut out = Vec::new();
    if with_combs(piece) {
        out.extend(plate_sites(piece).into_iter().map(|(at, dir)| Notch {
            at,
            dir,
            half: THICKNESS / 2 + NOTCH_FIT,
            out: SPINE + NOTCH_FIT,
        }));
    }
    if let Some((at, dir)) = wire_channel_at(piece) {
        out.push(Notch {
            at,
            dir,
            half: WIRE_CHANNEL.0 / 2,
            out: FIT + WIRE_CHANNEL.1,
        });
    }
    out
}

/// The notches in `piece`'s printed frame's walls (plate coordinates, y
/// up): at each comb site, from inside the outline out past the comb's
/// spine, the comb's thickness wide, each with
/// `ll_print::frame::NOTCH_FIT` all round; and with LED rings, the wires'
/// channel ([`WIRE_CHANNEL`]) at the bottom.
#[must_use]
pub fn notches(piece: &Piece) -> Vec<ll_core::ops::Shape> {
    wall_notches(piece)
        .into_iter()
        .map(|n| {
            let (dx, dy) = n.dir;
            let (px, py) = (-dy, dx);
            let (s0, s1, w) = (-1_000.0, f64::from(n.out), f64::from(n.half));
            #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
            let pt = |s: f64, t: f64| {
                ll_core::geom::Point::new(
                    libm::round(f64::from(n.at.x) + dx * s + px * t) as i32,
                    libm::round(f64::from(n.at.y) + dy * s + py * t) as i32,
                )
            };
            let mut ring = vec![pt(s0, -w), pt(s1, -w), pt(s1, w), pt(s0, w)];
            if area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        })
        .collect()
}

/// The notches' centres on the plate, for keeping insert pockets clear.
fn notch_centres(piece: &Piece) -> Vec<ll_core::geom::Point> {
    #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
    wall_notches(piece)
        .into_iter()
        .map(|n| {
            let mid = f64::from(n.out) / 2.0;
            ll_core::geom::Point::new(
                libm::round(f64::from(n.at.x) + n.dir.0 * mid) as i32,
                libm::round(f64::from(n.at.y) + n.dir.1 * mid) as i32,
            )
        })
        .collect()
}

/// Whether a frame split at `cuts` keeps every comb notch of `piece` off
/// its joints: no notch within half a comb, the notch clearance, a joint
/// clearance and 2 mm of a cut, or on a lap.
fn joints_clear_of_combs(piece: &Piece, middle: &[ll_core::geom::Point], cuts: &[f64]) -> bool {
    use core::f64::consts::TAU;
    let half = f64::from(
        ll_print::comb::THICKNESS / 2
            + ll_print::frame::NOTCH_FIT
            + ll_print::frame::JOINT_RANGE.end()
            + 2_000,
    );
    wall_notches(piece).iter().all(|n| {
        let at = n.at;
        let a = libm::atan2(f64::from(at.y), f64::from(at.x));
        let r = ll_print::frame::reach(middle, a).max(1.0);
        let (w, lap) = (half / r, f64::from(ll_print::frame::LAP) / r);
        cuts.iter().all(|&c| {
            let d = (a - c).rem_euclid(TAU);
            d >= lap + w && d <= TAU - w
        })
    })
}

/// Where a frame too big for the bed is split, radians on the plate (y
/// up, from +x anticlockwise), increasing: `None` when it fits whole, the
/// outline is a silhouette (a cut from the middle can cross its edge more
/// than once), or no split into up to [`MAX_PIECES`] fits.
///
/// A circle is split into the fewest equal arcs that fit, the first cut
/// at 45°; a rectangle at its corners, then each side that's still too
/// long at its middle, until every piece fits. A rectangle's piece may lie
/// across the bed's diagonal, which saves cutting a straight side in the
/// middle; a circle's pieces lie along x, so that they nest (a 300 mm
/// circle's quarters share one plate, where its thirds would take two).
#[must_use]
pub fn cuts(piece: &Piece) -> Option<Vec<f64>> {
    use core::f64::consts::{FRAC_PI_4, PI, TAU};
    if fits(piece) {
        return None;
    }
    let outline = plate_outline(piece).ok()?;
    let outer = ll_core::ops::offset(
        std::slice::from_ref(&outline),
        ll_print::frame::FIT + wall(piece),
        TOL_FULL,
    )
    .ok()?;
    let window = ll_core::ops::offset(
        std::slice::from_ref(&outline),
        -ll_print::frame::OVERLAP,
        TOL_FULL,
    )
    .ok()?;
    let middle = ll_core::ops::offset(
        std::slice::from_ref(&outline),
        ll_print::frame::FIT + wall(piece) / 2,
        TOL_FULL,
    )
    .ok()?;
    let (outer, window, middle) = (
        outer.first()?.first()?.clone(),
        window.first()?.first()?.clone(),
        middle.first()?.first()?.clone(),
    );
    let fit = |cuts: &[f64], diagonal: bool| -> Vec<bool> {
        (0..cuts.len())
            .map(|i| piece_fits(&outer, &window, cuts, i, diagonal))
            .collect()
    };
    let combs = !wall_notches(piece).is_empty();
    let clear = |cuts: &[f64]| !combs || joints_clear_of_combs(piece, &middle, cuts);
    match &piece.outline {
        Outline::Circle { .. } => (2..=MAX_PIECES).find_map(|n| {
            #[expect(clippy::cast_precision_loss, reason = "at most 16")]
            let step = TAU / n as f64;
            // The first cut at 45°; with combs, turned on in 24ths of a
            // piece until the joints clear the combs' notches.
            (0..if combs { 24 } else { 1 }).find_map(|m| {
                let from = FRAC_PI_4 + step * f64::from(m) / 24.0;
                #[expect(clippy::cast_precision_loss, reason = "at most 16")]
                let c: Vec<f64> = (0..n)
                    .map(|k| (from + step * k as f64).rem_euclid(TAU))
                    .collect::<Vec<_>>();
                let mut c = c;
                c.sort_by(f64::total_cmp);
                (clear(&c) && fit(&c, false).iter().all(|&f| f)).then_some(c)
            })
        }),
        Outline::RoundedRect { w, h, .. } => {
            let a = libm::atan2(f64::from(h.get()), f64::from(w.get()));
            let mut c = vec![a, PI - a, PI + a, TAU - a];
            loop {
                let ok = fit(&c, true);
                if ok.iter().all(|&f| f) {
                    return clear(&c).then_some(c);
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
/// to lie along x (or, with `diagonal`, across the bed's diagonal): its
/// outer edge between its cuts, plus the next lap, and the window's edge
/// (the lip's inside) at both ends.
fn piece_fits(
    outer: &[ll_core::geom::Point],
    window: &[ll_core::geom::Point],
    cuts: &[f64],
    i: usize,
    diagonal: bool,
) -> bool {
    use core::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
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
    let room = f64::from(X2D.bed.0.min(X2D.bed.1) - 2 * BED_MARGIN);
    // Along x, or across the bed's diagonal: the packer tries 45° turns
    // too. The points are the outline's, not the meshed footprint's, so a
    // diagonal fit keeps 1 mm in hand.
    [(0.0, 0.0), (FRAC_PI_4, 1_000.0)][..if diagonal { 2 } else { 1 }]
        .iter()
        .any(|&(extra, slack)| {
            let (c, s) = (libm::cos(turn + extra), libm::sin(turn + extra));
            let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
            for &(x, y) in &pts {
                let (u, v) = (x * c - y * s, x * s + y * c);
                lo = (lo.0.min(u), lo.1.min(v));
                hi = (hi.0.max(u), hi.1.max(v));
            }
            hi.0 - lo.0 <= room - slack && hi.1 - lo.1 <= room - slack
        })
}

/// The stack's depth, µm: every layer and every gap.
#[must_use]
pub fn depth(piece: &Piece, thickness: i32) -> i32 {
    let n = i32::try_from(piece.layers.len()).unwrap_or(0);
    n * thickness + piece.gap_list().iter().sum::<i32>()
}

/// The printed frame's walls' depth, µm: the stack's; with edge combs,
/// the combs' length (they rest on the lip and stand past the back layer)
/// and [`COMB_PLAY`].
#[must_use]
pub fn frame_depth(piece: &Piece, thickness: i32) -> i32 {
    let ring = if crate::front_ring::strip(piece).is_some() {
        crate::front_ring::depth_needed(piece)
    } else {
        0
    };
    frame_depth_bare(piece, thickness).max(ring)
}

/// [`frame_depth`] before a forward ring's channel deepens it.
fn frame_depth_bare(piece: &Piece, thickness: i32) -> i32 {
    let d = depth(piece, thickness);
    let bays = wash_bay(piece) + back_bay(piece);
    if !with_combs(piece) {
        return d + bays;
    }
    crate::combs::combs(
        piece,
        None,
        &vec![thickness; piece.layers.len()],
        crate::combs::fit(piece),
    )
    .map_or(d, |c| c.comb.length.max(d) + COMB_PLAY)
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
pub fn print_check(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<Option<String>, String> {
    if !frame_printed(piece) {
        return Ok(None);
    }
    let slabs = frame_slabs(piece, stock, thickness)?;
    crate::print_check::sentence("printed frame", &slabs)
}

/// The printed frame's files and what's in them.
#[derive(Clone, Debug)]
pub struct PrintedFrame {
    /// The files to write, named with their extensions: a 3MF per plate,
    /// then an STL per piece.
    pub files: Vec<(String, Vec<u8>)>,
    /// The 3MF files' names, one per plate.
    pub plates: Vec<String>,
    /// The pieces' solids, as placed on their plates.
    pub solids: Vec<Solid>,
    /// Filament, time and plates in words.
    pub words: String,
    /// Each plate's print time, seconds (our estimate), in `plates`' order.
    pub seconds: Vec<f64>,
}

/// Room round the edge of a plate and between parts on it, µm.
const PLATE_GAP: i32 = 5_000;

/// Whether `piece`'s printed frame takes a back panel, screwed into M3
/// heat-set inserts in its back edge: the frame printed, the back panel
/// asked for, the stack deep enough for the pockets, and the panel within
/// `stock` (the frame's outer edge, as big as a ring frame's).
#[must_use]
pub fn screwed_back(piece: &Piece, stock: (i32, i32), thickness: i32) -> bool {
    frame_printed(piece)
        && piece.make.frame_back
        && frame_depth(piece, thickness) >= ll_print::frame::INSERT_MIN_DEPTH
        && crate::export::back_fits(piece, stock)
}

/// The insert pockets' diameter, µm.
#[must_use]
pub fn insert_hole(piece: &Piece) -> i32 {
    piece
        .make
        .insert_hole_um
        .filter(|d| ll_print::frame::INSERT_HOLE_RANGE.contains(d))
        .unwrap_or(ll_print::frame::INSERT_HOLE)
}

/// The back panel's screws: where they go into the frame (plate
/// coordinates, y up) when it [`screwed_back`].
///
/// # Errors
/// When the outline can't be drawn or an offset fails.
pub fn pockets(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<Option<ll_print::frame::Pockets>, String> {
    if !screwed_back(piece, stock, thickness) {
        return Ok(None);
    }
    let outline = [plate_outline(piece)?];
    Ok(Some(ll_print::frame::Pockets {
        at: ll_print::frame::insert_points_clear(
            &outline,
            cuts(piece).as_deref(),
            &notch_centres(piece),
            wall(piece),
        )?,
        hole: insert_hole(piece),
    }))
}

/// The back panel's screw: M3, the shortest of 6, 8, 10 and 12 mm that
/// goes at least 4 mm into the insert through a panel `thickness` µm
/// thick and stops short of the pocket's floor (`None`: no such length).
#[must_use]
pub fn screw_length(thickness: i32) -> Option<i32> {
    [6_000, 8_000, 10_000, 12_000]
        .into_iter()
        .find(|&l| l >= thickness + 4_000 && l <= thickness + ll_print::frame::INSERT_DEPTH - 500)
}

/// The frame's slabs, every piece's, in the design's place on the plate
/// (y up).
fn frame_slabs(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<Vec<ll_mesh::solid::SlabSpec>, String> {
    let outline = [plate_outline(piece)?];
    let d = frame_depth(piece, thickness);
    let extras = extras(piece, stock, thickness)?;
    Ok(match cuts(piece) {
        Some(c) => ll_print::frame::split_with(&outline, d, &c, joint(piece), &extras)?
            .into_iter()
            .flat_map(|p| p.slabs)
            .collect(),
        None => ll_print::frame::built(&outline, d, &extras)?,
    })
}

/// The frame's insert pockets, comb notches, and for a front wash its
/// wider lip and (without combs) the pads holding the front layer.
fn extras(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<ll_print::frame::Extras, String> {
    let bay = wash_bay(piece);
    Ok(ll_print::frame::Extras {
        pockets: pockets(piece, stock, thickness)?,
        notches: notches(piece),
        pads: if bay > 0 && !with_combs(piece) {
            wash_pads(piece)?
        } else {
            Vec::new()
        },
        pad_height: bay,
        overlap: (bay > 0).then(|| lip_overlap(piece)),
        wall: Some(wall(piece)),
        channel: crate::front_ring::channel(piece)?,
        grooves: grooves(piece, thickness)?,
        chamfer: chamfer(piece),
    })
}

/// The front wash's strip: a ring in a bay in front of the front layer,
/// under the printed frame's lip, when asked for on a printed frame.
#[must_use]
pub fn front_wash(piece: &Piece) -> Option<ll_model::led::Strip> {
    piece
        .make
        .front_wash
        .as_ref()
        .and_then(ll_model::led::Ring::strip)
        .filter(|_| frame_printed(piece))
}

/// The edge-lit back's strip: a ring in a bay behind the back layer, on
/// the printed frame's walls, when asked for on a printed frame.
#[must_use]
pub fn back_wash(piece: &Piece) -> Option<ll_model::led::Strip> {
    piece
        .make
        .back_wash
        .as_ref()
        .and_then(ll_model::led::Ring::strip)
        .filter(|_| frame_printed(piece))
}

/// The edge-lit back's bay, µm: its strip's width and the LED clearance
/// either side (0 without one).
#[must_use]
pub fn back_bay(piece: &Piece) -> i32 {
    back_wash(piece).map_or(0, |s| s.gap_with(piece.make.led_clearance()))
}

/// The front wash's bay, µm: its strip's width and the LED clearance either
/// side (0 without a wash).
#[must_use]
pub fn wash_bay(piece: &Piece) -> i32 {
    front_wash(piece).map_or(0, |s| s.gap_with(piece.make.led_clearance()))
}

/// The lip's overlap over the front layer's rim, µm: enough to hide a
/// front wash's strip (its height and 1 mm, less the frame's fit), never
/// less than `ll_print::frame::OVERLAP`.
#[must_use]
pub fn lip_overlap(piece: &Piece) -> i32 {
    use ll_print::frame::{FIT, OVERLAP};
    front_wash(piece).map_or(OVERLAP, |s| OVERLAP.max(s.height + 1_000 - FIT))
}

/// How many pads hold the front layer off the lip without combs.
pub const WASH_PADS: u32 = 6;
/// A pad's width along the wall, µm.
pub const PAD_WIDTH: i32 = 4_000;

/// [`wash_pads`] for the 3D view (plate coordinates; none on error).
#[must_use]
pub fn wash_pad_shapes(piece: &Piece) -> Vec<ll_core::ops::Shape> {
    wash_pads(piece).unwrap_or_default()
}

/// The pads on the lip that hold the front layer a front wash's bay off it
/// (plate coordinates, y up): [`WASH_PADS`] round the outline from 0°,
/// 60° apart (clear of the wire channel at the bottom), each from the lip's
/// inner edge to the wall, [`PAD_WIDTH`] wide.
///
/// # Errors
/// When the outline can't be drawn.
fn wash_pads(piece: &Piece) -> Result<Vec<ll_core::ops::Shape>, String> {
    let ring = plate_outline(piece)?
        .into_iter()
        .next()
        .ok_or("the outline is empty")?;
    let (s0, s1) = (
        -f64::from(lip_overlap(piece)),
        f64::from(ll_print::frame::FIT + 1_000),
    );
    let w = f64::from(PAD_WIDTH / 2);
    Ok((0..WASH_PADS)
        .map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / f64::from(WASH_PADS);
            let r = ll_print::frame::reach(&ring, a);
            let (dx, dy) = (libm::cos(a), libm::sin(a));
            let (px, py) = (-dy, dx);
            #[expect(clippy::cast_possible_truncation, reason = "within the piece")]
            let pt = |s: f64, t: f64| {
                ll_core::geom::Point::new(
                    libm::round(dx * (r + s) + px * t) as i32,
                    libm::round(dy * (r + s) + py * t) as i32,
                )
            };
            let mut ring = vec![pt(s0, -w), pt(s1, -w), pt(s1, w), pt(s0, w)];
            if area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        })
        .collect())
}

/// The printed frame's files: the whole frame on one plate, or a split
/// frame's pieces packed onto as few plates as they fit (`ll_print::pack`,
/// turned in 45° steps), each plate centred on the X2D's bed, and their
/// filament and time in words.
///
/// # Errors
/// When the piece doesn't get a printed frame, or meshing or packing
/// fails.
pub fn printed_frame(
    piece: &Piece,
    stock: (i32, i32),
    thickness: i32,
) -> Result<PrintedFrame, String> {
    use ll_print::pack::{pack, turn_solid};
    if !frame_printed(piece) {
        return Err("this piece doesn't get a printed frame".to_owned());
    }
    let outline = [plate_outline(piece)?];
    let d = frame_depth(piece, thickness);
    let filament = crate::filament::structural(piece);
    // Each piece: its solid and footprint, both lying as split.
    let extras = extras(piece, stock, thickness)?;
    let pieces: Vec<(Solid, Vec<ll_core::ops::Shape>)> = match cuts(piece) {
        Some(c) => ll_print::frame::split_with(&outline, d, &c, joint(piece), &extras)?
            .into_iter()
            .map(|p| (p.solid, p.footprint))
            .collect(),
        None => {
            let slabs = ll_print::frame::built(&outline, d, &extras)?;
            let solid = ll_mesh::solid::slab_stack(&slabs).map_err(|e| e.to_string())?;
            vec![(solid, slabs[1].shapes.clone())]
        }
    };
    let split = pieces.len() > 1;
    let place = if split {
        let fp: Vec<_> = pieces.iter().map(|p| p.1.clone()).collect();
        pack(&fp, X2D.bed, PLATE_GAP, PLATE_GAP)?
    } else {
        vec![ll_print::pack::Placement {
            plate: 0,
            turn: 0,
            at: (0, 0),
        }]
    };
    let n_plates = place.iter().map(|p| p.plate + 1).max().unwrap_or(1);
    let mut solids: Vec<Solid> = pieces
        .into_iter()
        .zip(&place)
        .map(|((mut s, _), p)| {
            turn_solid(&mut s, p.turn);
            s
        })
        .collect();
    let mut files = Vec::new();
    let mut plates = Vec::new();
    for plate in 0..n_plates {
        let on: Vec<usize> = (0..solids.len())
            .filter(|&k| place[k].plate == plate)
            .collect();
        // The plate's parts as packed, then all moved to the bed's middle.
        let (mut lo, mut hi) = ([i32::MAX; 2], [i32::MIN; 2]);
        for &k in &on {
            let (a, b) = solids[k].bounds();
            let at = place[k].at;
            lo = [lo[0].min(a[0] + at.0), lo[1].min(a[1] + at.1)];
            hi = [hi[0].max(b[0] + at.0), hi[1].max(b[1] + at.1)];
        }
        let shift = [
            (X2D.bed.0 - (hi[0] - lo[0])) / 2 - lo[0],
            (X2D.bed.1 - (hi[1] - lo[1])) / 2 - lo[1],
        ];
        let name = |k: usize| {
            if split {
                format!("frame piece {}", k + 1)
            } else {
                "frame".to_owned()
            }
        };
        let parts: Vec<ll_print::Part<'_>> = on
            .iter()
            .map(|&k| ll_print::Part {
                name: name(k),
                solid: &solids[k],
                material: filament.name.to_string(),
                colour: filament.colour,
                at: [place[k].at.0 + shift[0], place[k].at.1 + shift[1], 0],
            })
            .collect();
        let bytes = ll_print::threemf::three_mf(&parts).map_err(|e| e.to_string())?;
        let file = if n_plates == 1 {
            "frame.3mf".to_owned()
        } else {
            format!("frame_plate_{}.3mf", plate + 1)
        };
        plates.push(file.clone());
        files.push((file, bytes));
        // The solids as they sit on the plate.
        for &k in &on {
            let at = [place[k].at.0 + shift[0], place[k].at.1 + shift[1]];
            for v in &mut solids[k].vertices {
                v[0] += at[0];
                v[1] += at[1];
            }
        }
    }
    for (k, s) in solids.iter().enumerate() {
        let file = if split {
            format!("frame_piece_{}.stl", k + 1)
        } else {
            "frame.stl".to_owned()
        };
        files.push((file, ll_print::stl::stl(s)));
    }
    let (mut grams, mut metres) = (0.0, 0.0);
    let mut seconds = Vec::with_capacity(n_plates);
    for plate in 0..n_plates {
        let on: Vec<(&Solid, u32)> = solids
            .iter()
            .zip(&place)
            .filter(|(_, p)| p.plate == plate)
            .map(|(s, _)| (s, 1))
            .collect();
        for (s, _) in &on {
            let e = ll_print::estimate::filament(s, 1, ll_print::estimate::STRUCTURAL, &filament);
            grams += e.grams;
            metres += e.metres;
        }
        seconds.push(ll_print::estimate::plate_time(
            &on,
            ll_print::estimate::STRUCTURAL,
            ll_print::estimate::X2D_STANDARD,
        ));
    }
    let secs: f64 = seconds.iter().sum();
    let lead = match (split, n_plates) {
        (false, _) => String::new(),
        (true, 1) => format!("{} pieces on one plate: ", solids.len()),
        (true, p) => format!("{} pieces on {p} plates: ", solids.len()),
    };
    let words = format!(
        "{lead}about {grams:.0} g ({metres:.1} m) of {}, {}, an estimate",
        filament.name,
        ll_print::estimate::time_words(secs)
    );
    Ok(PrintedFrame {
        files,
        plates,
        solids,
        words,
        seconds,
    })
}

/// The split frame's joint clearance for `piece`, µm: its recorded
/// reading off the joint coupon, within `ll_print::frame::JOINT_RANGE`,
/// else `ll_print::frame::JOINT`.
#[must_use]
pub fn joint(piece: &Piece) -> i32 {
    piece
        .make
        .frame_joint_um
        .filter(|j| ll_print::frame::JOINT_RANGE.contains(j))
        .unwrap_or(ll_print::frame::JOINT)
}

/// The joint coupon (`ll_print::frame::joint_coupon`), labelled in
/// Inter.
///
/// # Errors
/// When a label or the solids can't be made.
pub fn joint_coupon() -> Result<Vec<ll_print::frame::JointPair>, String> {
    ll_print::frame::joint_coupon(&|s| {
        ll_gen::text::line(s, ll_print::hardware::CAP).map(|l| (l.shapes, l.width))
    })
}

/// How many pieces the printed frame is in (1 when whole).
#[must_use]
pub fn pieces(piece: &Piece) -> usize {
    cuts(piece).map_or(1, |c| c.len())
}

/// The assembly step for the printed frame.
#[must_use]
pub fn step(piece: &Piece, stock: (i32, i32), thickness: i32) -> String {
    let mm = ll_export::svg::write::mm;
    let n = pieces(piece);
    let combs = with_combs(piece);
    let screwed = matches!(pockets(piece, stock, thickness), Ok(Some(_)));
    let join = if n > 1 {
        let files = match printed_frame(piece, stock, thickness).map(|f| f.plates) {
            Ok(p) if p.len() == 1 => format!("{n} pieces on one plate, {}", p[0]),
            Ok(p) => format!(
                "{n} pieces on {} plates, {} to {}",
                p.len(),
                p[0],
                p[p.len() - 1]
            ),
            Err(_) => format!("{n} pieces"),
        };
        let glue = if combs && screwed {
            format!(
                "and, if it is to be permanent, wick {} into the joints (dry, the back panel's screws hold the pieces together)",
                adhesive(Stuff::Pla, Stuff::Pla)
            )
        } else {
            format!(
                "and wick {} into the joints",
                adhesive(Stuff::Pla, Stuff::Pla)
            )
        };
        format!(
            "Frame (printed in {files}: print them front face down, no supports): first join the pieces into a ring, face down on a flat table. Each piece's inner lap drops down inside the next piece's outer lap; push a pin cut from 1.75 mm filament, {} mm long, into the hole in each joint, {glue}. Then lay it face down,",
            mm(frame_depth(piece, thickness) + ll_print::frame::LIP),
        )
    } else if let Some(st) = crate::front_ring::strip(piece) {
        format!(
            "Frame (printed, frame.3mf: print it front face down, no supports; and the forward ring's white band, ring_band.3mf, flat): first, with the frame face up, lay the forward ring, {} (about {} mm), on its back in the channel round the walls, LEDs facing you, its ends at the bottom with its leads pushed out through the hole in the channel's floor; stick it down. Press the band into the shallow rabbet over the channel, flush with the frame's face, with 3 or 4 small dots of {} on the ledges either side. Then lay the frame face down,",
            st.name,
            mm(crate::front_ring::length(piece)),
            adhesive(Stuff::Pla, Stuff::Pla)
        )
    } else {
        "Frame (printed, frame.3mf: print it front face down, no supports): lay it face down,"
            .to_owned()
    };
    let layers = piece.layers.len();
    let bay = wash_bay(piece);
    let wash = front_wash(piece).map_or_else(String::new, |st| {
        format!(
            "before the stack goes in, stick the front wash, {} (a ring about {} mm long), on its edge round the inside of the walls just above the lip, LEDs facing in, its ends at the bottom by the wire channel; it lights across the front layer from the {} mm bay between it and the lip. Then ",
            st.name,
            mm(crate::export::ring_length(piece)),
            mm(bay)
        )
    });
    let back = back_wash(piece).map_or_else(String::new, |st| {
        format!(
            " Edge-lit back: paint or stain the back panel's inner face white (it reflects the light back through the lace). Stick the back ring, {} (about {} mm), on its edge round the inside of the walls in the {} mm bay behind the back layer, LEDs facing in, its ends at the bottom by the wire channel, before the panel goes on.",
            st.name,
            mm(crate::export::ring_length(piece)),
            mm(back_bay(piece))
        )
    });
    let (drop_in, walls) = if combs && bay > 0 {
        (
            format!(
                "{wash}push all {layers} layers into the combs' slots (each comb's long front finger, {} mm, holds the front layer off the lip), and lower the combs and layers in, each comb down its notch until it stands on the lip.",
                mm(bay)
            ),
            format!(
                "The walls are {} mm deep: the combs' length and {} mm to spare.",
                mm(frame_depth(piece, thickness)),
                mm(COMB_PLAY)
            ),
        )
    } else if bay > 0 {
        (
            format!(
                "{wash}drop the finished stack in from the back, front layer first, so the front layer's rim rests on the {WASH_PADS} pads standing {} mm on the lip.",
                mm(bay)
            ),
            format!(
                "The walls are {} mm deep, the stack's depth and the bay.",
                mm(frame_depth(piece, thickness))
            ),
        )
    } else if combs {
        (
            format!(
                "lay the front layer (layer {layers}) face down in it, its rim on the 3 mm lip and its hang hole at the top. Then lift the combs with layers 1 to {} in them by the back layer and lower them in, each comb down its notch in the walls, until its open front slot takes the front layer's rim and the comb stands on the lip.",
                layers - 1
            ),
            format!(
                "The walls are {} mm deep: the combs' length and {} mm to spare.",
                mm(frame_depth(piece, thickness)),
                mm(COMB_PLAY)
            ),
        )
    } else {
        (
            "drop the finished stack in from the back, front layer first, so the front layer's rim rests on the 3 mm lip.".to_owned(),
            if frame_depth(piece, thickness) > depth(piece, thickness) {
                format!(
                    "The walls are {} mm deep, deeper than the stack ({} mm) for the forward ring's channel: the stack sits against the lip with room behind it.",
                    mm(frame_depth(piece, thickness)),
                    mm(depth(piece, thickness))
                )
            } else {
                format!(
                    "The walls are {} mm deep, the stack's depth.",
                    mm(depth(piece, thickness))
                )
            },
        )
    };
    let walls = format!("{walls}{back}");
    if let Ok(Some(p)) = pockets(piece, stock, thickness) {
        let k = p.at.len();
        let screw = screw_length(thickness).map_or_else(
            || "M3 screws".to_owned(),
            |l| format!("M3 × {} mm screws", mm(l)),
        );
        let hanger = if piece.make.printed_keyhole {
            format!(
                "Glue the printed keyhole insert inside the panel's scored rectangle with {} ({}), its flat face to the panel, keyhole out and the slot rising from the round hole.",
                adhesive(Stuff::Petg, Stuff::Wood),
                ll_model::join::adhesive_note(Stuff::Petg, Stuff::Wood).unwrap_or("")
            )
        } else {
            "Glue the pocket plate (the wide slot) inside the panel's scored rectangle, then the keyhole plate on it, slots lined up and rising from the round hole.".to_owned()
        };
        let holds = if combs {
            "it holds the combs down on the lip, and the combs hold every layer, so the stack needs no glue anywhere and comes apart again"
        } else {
            "it holds the stack against the lip, so the stack needs no glue and comes out again"
        };
        return format!(
            "{join} first press an M3 heat-set insert into each of the {k} pockets in the walls' back edge with a soldering iron, straight down until flush, and let them cool. Then {drop_in} {walls} Lay the back panel on, scored face out (it's cut mirrored, so it matches the frame once turned over), its scored rectangle at the top and its holes over the inserts, and fix it with the {k} {screw}: {holds}. {hanger} Hang it on a nail or screw whose head goes through the round hole and slides up the slot."
        );
    }
    if combs {
        return format!(
            "{join} {drop_in} {walls} The notches stop the combs moving sideways or out; to keep them from sliding out of the back, put a dot of {} where each comb's back end meets its notch, or add the back panel (--frame-back), whose screws hold them with no glue. Hang it from the back layer's hang hole.",
            adhesive(Stuff::Pla, Stuff::Pla)
        );
    }
    if bay > 0 {
        return format!(
            "{join} {drop_in} Fix the back layer's edge to the walls with a few dots of {} (wood glue can't grip the print). {walls} Hang it from the back layer's hang hole.",
            adhesive(Stuff::Pla, Stuff::Wood),
        );
    }
    format!(
        "{join} drop the finished stack in from the back, front layer first, so the front layer's rim rests on the 3 mm lip, and fix the back layer's edge to the walls with a few dots of {} (wood glue can't grip the print). {walls} Hang it from the back layer's hang hole.",
        adhesive(Stuff::Pla, Stuff::Wood),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_gen::recipe::{Wood, mandala_piece};

    const STOCK12: (i32, i32) = (304_800, 304_800);

    #[test]
    fn a_small_stack_gets_a_frame_its_depth_and_a_big_one_none() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert!(frame_printed(&p));
        // 3 layers of 3 mm, 2 gaps of 6 mm.
        assert_eq!(depth(&p, 3_000), 21_000);
        let made = printed_frame(&p, STOCK12, 3_000).unwrap();
        let words = made.words;
        let names: Vec<&str> = made.files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["frame.3mf", "frame.stl"]);
        assert_eq!(made.solids.len(), 1);
        assert!(made.solids[0].is_closed());
        assert_eq!(made.solids[0].bounds().1[2], ll_print::frame::LIP + 21_000);
        assert!(made.files[0].1.starts_with(b"PK"));
        assert!(words.contains("min to print"), "{words}");
        assert!(step(&p, STOCK12, 3_000).contains("21 mm deep"));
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
        // With combs, the combs stand in its walls.
        p.make.combs = true;
        assert!(frame_printed(&p));
    }

    #[test]
    fn a_front_wash_raises_the_front_layer_off_the_lip() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.front_wash = Some(ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip67".to_owned(),
            width_um: None,
        });
        // A 12 mm strip in a tube, 3.85 mm tall: a 14 mm bay, and the lip
        // over the rim by 4.65 mm to hide it.
        assert_eq!(wash_bay(&p), 14_000);
        assert_eq!(lip_overlap(&p), 4_650);
        assert_eq!(frame_depth(&p, 3_000), 21_000 + 14_000);
        // The pads stand on the lip; the frame meshes, and there's a wire
        // channel for the strip.
        let slabs = frame_slabs(&p, STOCK12, 3_000).unwrap();
        assert!(
            slabs
                .iter()
                .any(|s| s.z0 == ll_print::frame::LIP && s.z1 == ll_print::frame::LIP + 14_000)
        );
        assert!(ll_mesh::solid::slab_stack(&slabs).unwrap().is_closed());
        assert!(wire_channel_at(&p).is_some());
        assert_eq!(wash_pad_shapes(&p).len(), 6);
        // In the 3D view the lip sits in front of the bay.
        let s = crate::scene::scene(&p, 3_000, STOCK12);
        let front = s.front;
        assert!(
            s.parts
                .iter()
                .any(|q| q.role == crate::scene::Role::PrintedFrame
                    && q.z == front + 14_000
                    && q.thick == ll_print::frame::LIP)
        );
        assert!(
            s.parts
                .iter()
                .any(|q| q.role == crate::scene::Role::LedStrip)
        );
    }

    #[test]
    fn led_rings_get_a_wire_channel_at_the_bottom_of_the_frame() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.combs = true;
        p.make.frame_back = true;
        assert!(wire_channel_at(&p).is_none());
        p.make.led_rings = vec![ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        }];
        // Straight down from the middle, on the 150 mm circle.
        let (at, dir) = wire_channel_at(&p).unwrap();
        assert_eq!((at.x, dir), (0, (0.0, -1.0)));
        assert!((at.y + 75_000).abs() <= 10, "{at:?}");
        // Four comb notches and the channel; the frame still meshes.
        assert_eq!(notches(&p).len(), 5);
        let slabs = frame_slabs(&p, STOCK12, 3_000).unwrap();
        assert!(ll_mesh::solid::slab_stack(&slabs).unwrap().is_closed());
        // The screws keep clear of the channel too.
        let pockets = pockets(&p, STOCK12, 3_000).unwrap().unwrap();
        let mid = 75_000 + ll_print::frame::FIT + WIRE_CHANNEL.1 / 2;
        for q in &pockets.at {
            let d = libm::hypot(f64::from(q.x), f64::from(q.y + mid));
            assert!(d >= f64::from(ll_print::frame::POCKET_CLEAR), "{q:?}");
        }
        // A 260 mm frame in pieces keeps its joints off the channel.
        let mut big = mandala_piece(3, 260_000, 6_000, Wood::PLY);
        big.make.printed_frame = true;
        big.make.led_rings = p.make.led_rings.clone();
        assert!(cuts(&big).is_some());
        assert!(printed_frame(&big, STOCK12, 3_000).is_ok());
        let step = step(&p, STOCK12, 3_000);
        assert!(!step.is_empty());
    }

    #[test]
    fn combs_stand_in_notches_in_the_printed_frame_and_the_screws_miss_them() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.combs = true;
        p.make.frame_back = true;
        assert!(frame_printed(&p) && with_combs(&p));
        // Open-front combs: 3 + 3 × 3.15 + 2 × 5.85 mm = 24.15 mm long; the
        // walls 0.2 mm deeper.
        let c = crate::combs::combs(&p, None, &[3_000; 3], crate::combs::fit(&p)).unwrap();
        assert_eq!(c.comb.length, 24_150);
        assert_eq!(frame_depth(&p, 3_000), 24_150 + COMB_PLAY);
        // A notch per comb, taken out of the walls above the lip only.
        let n = notches(&p);
        assert_eq!(n.len(), 4);
        let made = frame_slabs(&p, STOCK12, 3_000).unwrap();
        let plain =
            ll_print::frame::slabs(&[plate_outline(&p).unwrap()], frame_depth(&p, 3_000)).unwrap();
        assert_eq!(made[1], plain[1]);
        let solid = ll_mesh::solid::slab_stack(&made).unwrap();
        assert!(solid.is_closed());
        // Each notch through the 8 mm wall: 5 mm of spine + 0.2 mm, less
        // the 0.2 mm fit, 5.4 mm wide, the walls' depth; less the pockets.
        let bare = ll_mesh::solid::slab_stack(&plain).unwrap();
        let pockets = pockets(&p, STOCK12, 3_000).unwrap().unwrap();
        #[expect(clippy::cast_precision_loss, reason = "µm³, far within f64's 2^53")]
        let taken = (bare.volume6() - solid.volume6()) as f64 / 6.0;
        let r = f64::from(pockets.hole) / 2.0;
        let hole = core::f64::consts::PI * r * r * f64::from(ll_print::frame::INSERT_DEPTH);
        let notch = 5_000.0 * 5_400.0 * f64::from(frame_depth(&p, 3_000));
        let want = 4.0 * (notch + hole);
        assert!((taken / want - 1.0).abs() < 0.02, "{taken} vs {want}");
        // The screws' pockets keep clear of the notches.
        assert_eq!(pockets.at.len(), 4);
        for a in &pockets.at {
            for b in notch_centres(&p) {
                let d = libm::hypot(f64::from(a.x - b.x), f64::from(a.y - b.y));
                assert!(d >= f64::from(ll_print::frame::POCKET_CLEAR), "{a:?} {b:?}");
            }
        }
        let step = step(&p, STOCK12, 3_000);
        assert!(
            step.contains("lower them in, each comb down its notch"),
            "{step}"
        );
        assert!(step.contains("needs no glue anywhere"), "{step}");
        // 260 mm: split, its joints turned off the combs' diagonals.
        let mut big = mandala_piece(3, 260_000, 6_000, Wood::PLY);
        big.make.printed_frame = true;
        big.make.combs = true;
        let c = cuts(&big).unwrap();
        let outline = plate_outline(&big).unwrap();
        let middle = ll_core::ops::offset(
            std::slice::from_ref(&outline),
            ll_print::frame::FIT + ll_print::frame::WALL / 2,
            TOL_FULL,
        )
        .unwrap();
        assert!(joints_clear_of_combs(&big, &middle[0][0], &c));
        assert!((c[0] - core::f64::consts::FRAC_PI_4).abs() > 1e-9, "{c:?}");
        let made = printed_frame(&big, STOCK12, 3_000).unwrap();
        assert!(made.solids.iter().all(Solid::is_closed));
        // Without the combs, the first cut stays at 45°.
        big.make.combs = false;
        assert!((cuts(&big).unwrap()[0] - core::f64::consts::FRAC_PI_4).abs() < 1e-9);
    }

    #[test]
    fn a_round_frame_passes_the_print_check() {
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        assert_eq!(print_check(&p, STOCK12, 3_000), Ok(None));
        p.make.printed_frame = false;
        assert_eq!(print_check(&p, STOCK12, 3_000), Ok(None));
    }

    #[test]
    fn big_frames_split_into_pieces_that_fit_the_bed() {
        use ll_model::units::Um;
        let room = X2D.bed.0 - 2 * BED_MARGIN;
        let check = |p: &Piece, n: usize, plates: usize| {
            let c = cuts(p).unwrap();
            assert_eq!(c.len(), n, "{c:?}");
            let made = printed_frame(p, STOCK12, 3_000).unwrap();
            assert_eq!(made.solids.len(), n);
            assert_eq!(made.plates.len(), plates, "{:?}", made.plates);
            assert_eq!(made.files.len(), plates + n);
            for (k, s) in made.solids.iter().enumerate() {
                assert_eq!(
                    made.files[plates + k].0,
                    format!("frame_piece_{}.stl", k + 1)
                );
                assert!(s.is_closed());
                // On the bed, 5 mm in from its edges.
                let (lo, hi) = s.bounds();
                assert!(lo[0] >= BED_MARGIN && lo[1] >= BED_MARGIN, "{lo:?}");
                assert!(
                    hi[0] <= room + BED_MARGIN && hi[1] <= room + BED_MARGIN,
                    "{hi:?}"
                );
            }
            let st = step(p, STOCK12, 3_000);
            assert!(
                st.contains(&made.plates[plates - 1]) && st.contains("1.75 mm filament"),
                "{st}"
            );
            made.words
        };
        // A 300 mm circle: 4 quarters (halves and thirds are too long
        // along x), nested on one plate. Thirds would fit across the
        // diagonal, but only on 2 plates.
        let mut p = mandala_piece(3, 300_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        let words = check(&p, 4, 1);
        assert!(words.starts_with("4 pieces on one plate"), "{words}");
        assert_eq!(print_check(&p, STOCK12, 3_000), Ok(None));
        // A 400 × 200 rectangle: its corners, and the long sides' middles.
        p.outline = Outline::RoundedRect {
            w: Um::new_checked(400_000).unwrap(),
            h: Um::new_checked(200_000).unwrap(),
            r: Um::new_checked(10_000).unwrap(),
            frame: None,
        };
        // 6 pieces on 2 plates.
        check(&p, 6, 2);
        assert_eq!(print_check(&p, STOCK12, 3_000), Ok(None));
        // A 250 × 150 rectangle: its 250 mm sides (about 286 mm with the
        // walls and lap, over the 246 mm along x) lie across the bed's
        // diagonal, so only the corners are cut: 4 pieces, not 6, and
        // they share one plate.
        p.outline = Outline::RoundedRect {
            w: Um::new_checked(250_000).unwrap(),
            h: Um::new_checked(150_000).unwrap(),
            r: Um::new_checked(10_000).unwrap(),
            frame: None,
        };
        let words = check(&p, 4, 1);
        assert!(words.starts_with("4 pieces on one plate"), "{words}");
        assert_eq!(print_check(&p, STOCK12, 3_000), Ok(None));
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

    #[test]
    fn a_forward_ring_sits_in_a_channel_behind_a_band_in_wider_walls() {
        use crate::front_ring;
        use ll_core::ops::{Bool, boolean};
        let mut p = mandala_piece(3, 150_000, 6_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.front_ring = Some(ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        });
        let st = front_ring::strip(&p).unwrap();
        // 2 mm inner wall, 12 mm channel (10 mm strip, 1 mm each side),
        // 2 mm outer wall.
        assert_eq!(front_ring::inner(&p), 2_000);
        assert_eq!(wall(&p), 16_000);
        let slabs = frame_slabs(&p, STOCK12, 3_000).unwrap();
        let r = 75_000; // the outline's radius; plate y up
        // Solid at a point (x = 0, up the piece's right side at radius
        // `d` from the centre) at height z from the front face.
        let solid = |d: i32, z: i32| {
            let probe = vec![vec![
                ll_core::geom::Point::new(d - 100, -100),
                ll_core::geom::Point::new(d + 100, -100),
                ll_core::geom::Point::new(d + 100, 100),
                ll_core::geom::Point::new(d - 100, 100),
            ]];
            slabs.iter().filter(|s| s.z0 <= z && z < s.z1).any(|s| {
                boolean(&s.shapes, std::slice::from_ref(&probe), Bool::Intersect)
                    .is_ok_and(|x| !x.is_empty())
            })
        };
        let fit = ll_print::frame::FIT;
        let mid = r + front_ring::centre(&p, &st);
        let band = front_ring::band(&p);
        let floor = front_ring::floor(&p, &st);
        // The rabbet at the front, across the channel and 1 mm past it.
        assert!(!solid(mid, band / 2));
        assert!(!solid(r + fit + 2_000 - 500, band / 2));
        // Behind it, the inner wall and the outer wall stand; the channel
        // is open to the floor, solid behind it.
        assert!(solid(r + fit + 1_000, band + 1_000));
        assert!(solid(r + fit + 15_000, band + 1_000));
        assert!(!solid(mid, floor - 500));
        assert!(solid(mid, floor + 500));
        // The lip still holds the front layer.
        assert!(solid(r - 1_000, 500));
        // The leads' hole at the bottom goes through the floor.
        let lead_open = slabs.iter().filter(|s| s.z0 >= floor).all(|s| {
            let at = vec![vec![
                ll_core::geom::Point::new(-100, -mid - 100),
                ll_core::geom::Point::new(100, -mid - 100),
                ll_core::geom::Point::new(100, -mid + 100),
                ll_core::geom::Point::new(-100, -mid + 100),
            ]];
            boolean(&s.shapes, std::slice::from_ref(&at), Bool::Intersect)
                .is_ok_and(|x| x.is_empty())
        });
        assert!(lead_open);
        // The band fits its rabbet with 0.15 mm each side.
        let (band_solid, _, words) = front_ring::printed_band(&p).unwrap();
        let (lo, hi) = band_solid.bounds();
        assert_eq!(hi[2] - lo[2], band);
        let across = hi[0] - lo[0];
        let want = 2 * (r + fit + 2_000 + 12_000 + 1_000 - 150);
        assert!((across - want).abs() < 300, "{across} {want}");
        assert!(words.contains("Jade White"), "{words}");
        // Not with a front wash, and the wash is kept.
        p.make.front_wash = p.make.front_ring.clone();
        assert!(front_ring::strip(&p).is_none());
    }

    #[test]
    fn a_forward_ring_with_combs_keeps_clear_of_their_notches() {
        use crate::front_ring;
        let mut p = mandala_piece(3, 150_000, 12_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.combs = true;
        p.make.frame_back = true;
        p.make.front_ring = Some(ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        });
        // The comb notch reaches 5.2 mm out from the outline: the channel
        // starts 1 mm past it.
        let inner = front_ring::inner(&p);
        assert_eq!(
            ll_print::frame::FIT + inner,
            ll_print::comb::SPINE + ll_print::frame::NOTCH_FIT + 1_000
        );
        assert_eq!(wall(&p), inner + 12_000 + front_ring::OUTER);
        // Deep enough for the channel, its floor and the back panel's
        // insert pockets; the combs reach the back panel.
        let st = front_ring::strip(&p).unwrap();
        let d = frame_depth(&p, 3_000);
        assert!(
            d + ll_print::frame::LIP
                >= front_ring::floor(&p, &st) + front_ring::FLOOR + ll_print::frame::INSERT_DEPTH
        );
        let c = crate::combs::combs(&p, None, &[3_000; 3], crate::combs::fit(&p)).unwrap();
        assert_eq!(c.comb.length + COMB_PLAY, d);
        assert!(printed_frame(&p, STOCK12, 3_000).is_ok());
    }

    #[test]
    fn ring_grooves_hold_each_gap_rings_strip_flush_with_the_wall() {
        use ll_core::ops::{Bool, boolean};
        let mut p = mandala_piece(3, 150_000, 12_000, Wood::PLY);
        p.make.printed_frame = true;
        p.make.ring_grooves = true;
        p.make.led_rings = vec![ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        }];
        let st = p.make.led_rings[0].strip().unwrap();
        let g = grooves(&p, 3_000).unwrap();
        assert_eq!(g.len(), 1);
        let (_, z0, z1) = &g[0];
        assert_eq!(z1 - z0, st.width + 300);
        // Gap 0's middle: lip 2, front layer 3, gap 1 12, layer 3, half of
        // gap 0 (6) from the front face.
        assert_eq!((z0 + z1) / 2, 2_000 + 3_000 + 12_000 + 3_000 + 6_000);
        let slabs = frame_slabs(&p, STOCK12, 3_000).unwrap();
        let r = 75_000;
        let solid = |d: i32, z: i32| {
            let probe = vec![vec![
                ll_core::geom::Point::new(d - 100, -100),
                ll_core::geom::Point::new(d + 100, -100),
                ll_core::geom::Point::new(d + 100, 100),
                ll_core::geom::Point::new(d - 100, 100),
            ]];
            slabs.iter().filter(|s| s.z0 <= z && z < s.z1).any(|s| {
                boolean(&s.shapes, std::slice::from_ref(&probe), Bool::Intersect)
                    .is_ok_and(|x| !x.is_empty())
            })
        };
        let fit = ll_print::frame::FIT;
        let mid = (z0 + z1) / 2;
        // In the groove: open as deep as the strip is tall; wall behind it.
        assert!(!solid(r + fit + st.height - 300, mid));
        assert!(solid(r + fit + st.height + 500, mid));
        // Above and below it the wall's face is whole.
        assert!(solid(r + fit + 500, z1 + 500));
        assert!(solid(r + fit + 500, z0 - 500));
        // With a back panel the wall thickens so a pocket keeps 1 mm from it.
        p.make.frame_back = true;
        assert_eq!(wall(&p), 2 * (st.height + 1_000 + 2_200));
        // Off: no grooves.
        p.make.ring_grooves = false;
        assert!(grooves(&p, 3_000).unwrap().is_empty());
    }
}
