//! Edge combs (PLAN §9.2, catalogue rules): flat printed strips that hold
//! a spaced stack by its edge, in place of spacer discs.
//!
//! A comb lies flat on the plate and is extruded through its thickness, so
//! the slot widths are XY-accurate and the fingers bend along their
//! perimeters, the strong way. Its profile, in comb coordinates (µm):
//!
//! - x runs along the stack, back (x = 0) to front;
//! - y runs outward from the stack's axis: the finger tips at y = 0 reach
//!   [`CombSpec::depth`] into the stack, the slot bottoms at y = depth rest
//!   on the layers' edges, and the spine runs on to depth + [`SPINE`].
//!
//! Each slot is its own layer's measured thickness plus the fit clearance,
//! so a 3.2 mm sheet sits as snugly as a 2.8 mm one. Every finger between
//! two layers holds the stack's gap; the end fingers hold the back and
//! front layers in.
//!
//! With [`CombSpec::ribs`], each slot is [`RIB`] wider and each of its
//! walls carries a triangular crush rib [`RIB`] tall halfway down
//! (PLAN §9.2: "optional 0.3 mm crush ribs absorb ±0.15 mm"): a sheet from
//! [`RIB`] thinner to [`RIB`] thicker than the slot's nominal width holds,
//! the ribs crushing as it goes in.
//!
//! With [`CombSpec::open_front`] the comb has no front end finger: the
//! front slot is open at the comb's front end. A printed frame's lip holds
//! the front layer instead, and the comb, standing in a notch in the
//! frame's wall, rests on the lip (`frame::notched`).

use ll_core::flatten::area2;
use ll_core::geom::Point;
use ll_core::ops::{Shape, offset};
use ll_mesh::solid::{SlabSpec, Solid, SolidError, slab_stack};

/// Thinnest finger, µm (PLAN §9.2: fingers ≥ 3 mm wide).
pub const FINGER_MIN: i32 = 3_000;
/// The end fingers' width, µm.
pub const END: i32 = 3_000;
/// The spine's width beyond the slot bottoms, µm.
pub const SPINE: i32 = 5_000;
/// How far the fingers reach into the stack by default, µm.
pub const DEPTH: i32 = 3_000;
/// The comb's printed thickness, µm.
pub const THICKNESS: i32 = 5_000;
/// The 45° chamfer on each slot mouth, µm (PLAN §9.2: 0.5 mm).
pub const CHAMFER: i32 = 500;
/// Clearance added to each slot by default, µm: a starting value until the
/// print fit coupon (ply slots −0.1…+0.4 mm) measures the owner's printer.
pub const FIT: i32 = 150;
/// First-layer relief (PLAN §9.2): the bottom `.0` µm of the comb is shrunk
/// by `.1` µm all round, so the first layer's squash (elephant foot) doesn't
/// narrow the slots. Bambu Studio's own elephant-foot compensation should
/// be 0 for these parts.
pub const RELIEF: (i32, i32) = (300, 125);
/// A crush rib's height, and how much wider a ribbed slot is, µm.
pub const RIB: i32 = 300;
/// A crush rib's base along the slot wall, µm.
pub const RIB_BASE: i32 = 1_000;
/// Arc tolerance of the relief's rounded corners, µm.
const TOL: i32 = 5;

/// What a comb holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombSpec {
    /// Each layer's measured thickness, back to front, µm.
    pub layers: Vec<i32>,
    /// The gap between neighbouring layers, µm.
    pub gap: i32,
    /// Gaps of their own, back to front (gap `k` between layers `k` and
    /// `k + 1`); a missing entry takes [`CombSpec::gap`] (empty by default).
    pub gaps: Vec<i32>,
    /// Clearance added to each slot, µm ([`FIT`] by default).
    pub fit: i32,
    /// How far the fingers reach into the stack, µm ([`DEPTH`] by default).
    pub depth: i32,
    /// Crush ribs on the slot walls (off by default).
    pub ribs: bool,
    /// No front end finger: the front slot opens at the comb's front end
    /// (off by default).
    pub open_front: bool,
    /// The front end finger's length along the stack, µm ([`END`] by
    /// default; longer to hold the front layer off a frame's lip, with an
    /// LED strip in the space).
    pub front_end: i32,
    /// The back end finger's length along the stack, µm ([`END`] by
    /// default; longer to reach a back panel past an LED bay behind the
    /// back layer).
    pub back_end: i32,
}

impl CombSpec {
    /// A comb for these layers and gap, with the default fit and depth.
    #[must_use]
    pub fn new(layers: Vec<i32>, gap: i32) -> Self {
        Self {
            layers,
            gap,
            gaps: Vec::new(),
            fit: FIT,
            depth: DEPTH,
            ribs: false,
            open_front: false,
            front_end: END,
            back_end: END,
        }
    }
}

/// A comb.
#[derive(Clone, Debug)]
pub struct Comb {
    /// The profile: one ring, positive area, comb coordinates.
    pub profile: Vec<Point>,
    /// Each slot's x range, back to front.
    pub slots: Vec<(i32, i32)>,
    /// Where each layer's back face sits, x (the middle of its slot).
    pub layer_x: Vec<i32>,
    /// Length along the stack, µm.
    pub length: i32,
    /// Profile height (finger tips to spine), µm.
    pub height: i32,
    /// The printed solid, z = 0 on the plate.
    pub solid: Solid,
}

/// Why a comb can't be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CombError {
    /// No layers to hold.
    #[error("a comb needs at least one layer")]
    NoLayers,
    /// A thickness, gap, fit or depth is out of range.
    #[error("{0}")]
    Range(&'static str),
    /// The gap leaves fingers thinner than [`FINGER_MIN`].
    #[error(
        "the gap leaves {finger} µm fingers between the layers; combs need {FINGER_MIN} µm, so a gap of at least {need} µm"
    )]
    Thin {
        /// The finger width the gap leaves.
        finger: i32,
        /// The smallest gap that works.
        need: i32,
    },
    /// Meshing failed (a bug).
    #[error("meshing the comb: {0}")]
    Mesh(String),
}

impl From<SolidError> for CombError {
    fn from(e: SolidError) -> Self {
        Self::Mesh(e.to_string())
    }
}

/// The comb for `spec`.
///
/// # Errors
/// [`CombError::NoLayers`], [`CombError::Range`] for a thickness, gap, fit
/// or depth out of range, [`CombError::Thin`] when the gap leaves fingers
/// under [`FINGER_MIN`].
pub fn comb(spec: &CombSpec) -> Result<Comb, CombError> {
    if spec.layers.is_empty() {
        return Err(CombError::NoLayers);
    }
    if spec.layers.iter().any(|&t| !(500..=20_000).contains(&t)) {
        return Err(CombError::Range("layer thicknesses must be 0.5–20 mm"));
    }
    if !(-200..=1_000).contains(&spec.fit) {
        return Err(CombError::Range("the fit must be −0.2 to +1 mm"));
    }
    let rib_room = if spec.ribs { RIB_BASE } else { 0 };
    if !(2 * CHAMFER + 500 + rib_room..=20_000).contains(&spec.depth) {
        return Err(CombError::Range("the finger depth must be 1.5–20 mm"));
    }
    let gap_of = |k: usize| spec.gaps.get(k).copied().unwrap_or(spec.gap);
    let n_gaps = spec.layers.len().saturating_sub(1);
    if (0..n_gaps).any(|k| !(0..=100_000).contains(&gap_of(k))) {
        return Err(CombError::Range("the gap must be 0–100 mm"));
    }
    // A ribbed slot is `RIB` wider.
    let extra = if spec.ribs { RIB } else { 0 };
    // Each finger between two layers holds their gap.
    let fingers_between: Vec<i32> = (0..n_gaps).map(|k| gap_of(k) - spec.fit - extra).collect();
    if let Some(&finger) = fingers_between.iter().min()
        && finger < FINGER_MIN
    {
        return Err(CombError::Thin {
            finger,
            need: FINGER_MIN + spec.fit + extra,
        });
    }
    let (d, c) = (spec.depth, CHAMFER);
    // Slots along x.
    let mut slots = Vec::with_capacity(spec.layers.len());
    if !(END..=60_000).contains(&spec.back_end) {
        return Err(CombError::Range("the back end must be 3–60 mm"));
    }
    let mut x = spec.back_end;
    for (i, &t) in spec.layers.iter().enumerate() {
        if i > 0 {
            x += fingers_between[i - 1];
        }
        slots.push((x, x + t + spec.fit + extra));
        x += t + spec.fit + extra;
    }
    if !(END..=60_000).contains(&spec.front_end) {
        return Err(CombError::Range("the front end must be 3–60 mm"));
    }
    let length = if spec.open_front {
        x
    } else {
        x + spec.front_end
    };
    let height = d + SPINE;
    // Fingers: from each slot's end to the next slot's start, with the ends.
    let mut fingers = Vec::with_capacity(slots.len() + 1);
    let mut from = 0;
    for &(a, b) in &slots {
        fingers.push((from, a));
        from = b;
    }
    if !spec.open_front {
        fingers.push((from, length));
    }
    // The ring: down the back end, along the finger tips and slot bottoms,
    // up the front end, back along the spine.
    // A rib halfway down each slot wall, pointing into the slot.
    let (rib_lo, rib_hi) = ((c + d - RIB_BASE) / 2, (c + d + RIB_BASE) / 2);
    let rib_mid = (c + d) / 2;
    let mut ring = vec![Point::new(0, height)];
    for &(a, b) in &fingers {
        ring.push(Point::new(a, d));
        if spec.ribs && a > 0 {
            ring.extend([
                Point::new(a, rib_hi),
                Point::new(a - RIB, rib_mid),
                Point::new(a, rib_lo),
            ]);
        }
        ring.extend([
            Point::new(a, c),
            Point::new(a + c, 0),
            Point::new(b - c, 0),
            Point::new(b, c),
        ]);
        if spec.ribs && b < length {
            ring.extend([
                Point::new(b, rib_lo),
                Point::new(b + RIB, rib_mid),
                Point::new(b, rib_hi),
            ]);
        }
        ring.push(Point::new(b, d));
    }
    if spec.open_front {
        // The open front slot's bottom, then up the front end.
        ring.push(Point::new(length, d));
    }
    ring.push(Point::new(length, height));
    // The ends' outer corners at y = depth are spurious vertices on the
    // back and front sides: drop them (an open front's is the slot's
    // corner).
    ring.remove(1);
    if !spec.open_front {
        ring.remove(ring.len() - 2);
    }
    if area2(&ring) < 0 {
        ring.reverse();
    }
    let shape: Shape = vec![ring.clone()];
    let relieved = offset(std::slice::from_ref(&shape), -RELIEF.1, TOL)
        .map_err(|e| CombError::Mesh(e.to_string()))?;
    let solid = slab_stack(&[
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: RELIEF.0,
        },
        SlabSpec {
            shapes: vec![shape],
            z0: RELIEF.0,
            z1: THICKNESS,
        },
    ])?;
    let layer_x = slots
        .iter()
        .map(|&(a, _)| a + (spec.fit + extra) / 2)
        .collect();
    Ok(Comb {
        profile: ring,
        slots,
        layer_x,
        length,
        height,
        solid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slot_fits_its_own_sheet_and_the_fingers_hold_the_gap() {
        let spec = CombSpec::new(vec![3_000, 3_200, 2_800], 6_000);
        let k = comb(&spec).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(
            k.slots,
            [(3_000, 6_150), (12_000, 15_350), (21_200, 24_150)]
        );
        assert_eq!(k.length, 27_150);
        assert_eq!(k.height, DEPTH + SPINE);
        // Back faces: each layer centred in its slot, a gap apart.
        assert_eq!(k.layer_x, [3_075, 12_075, 21_275]);
        for i in 1..3 {
            assert_eq!(
                k.layer_x[i] - (k.layer_x[i - 1] + spec.layers[i - 1]),
                6_000
            );
        }
        // 4 fingers × 6 points + the two spine corners, less the two dropped.
        assert_eq!(k.profile.len(), 24);
        assert!(k.solid.is_closed());
        let (lo, hi) = k.solid.bounds();
        assert_eq!((lo, hi), ([0, 0, 0], [k.length, k.height, THICKNESS]));
        // The volume: the profile's area through the thickness, less the
        // relief's ring (perimeter × 0.125 mm, give or take its corners)
        // in the first 0.3 mm.
        let area = i128::from(area2(&k.profile)) / 2;
        let full = area * i128::from(THICKNESS);
        let per: f64 = k
            .profile
            .iter()
            .zip(k.profile.iter().cycle().skip(1))
            .map(|(a, b)| libm::hypot(f64::from(a.x - b.x), f64::from(a.y - b.y)))
            .sum();
        #[expect(clippy::cast_precision_loss, reason = "a test estimate")]
        let lost = (full - k.solid.volume6() / 6) as f64;
        let ring = per * f64::from(RELIEF.1) * f64::from(RELIEF.0);
        assert!((lost / ring - 1.0).abs() < 0.02, "{lost} vs {ring}");
    }

    #[test]
    fn the_first_layer_is_relieved_so_the_slots_open_wider_at_the_bed() {
        let k =
            comb(&CombSpec::new(vec![3_000, 3_000], 6_000)).unwrap_or_else(|e| unreachable!("{e}"));
        // On the bed, a slot's walls sit 0.125 mm further out each side.
        let (a, b) = k.slots[0];
        let bed: Vec<&[i32; 3]> = k.solid.vertices.iter().filter(|v| v[2] == 0).collect();
        // (The mesher works on a 10 µm grid.)
        let near = |x: i32| {
            bed.iter()
                .any(|v| (v[0] - x).abs() <= 10 && v[1] > CHAMFER && v[1] < DEPTH)
        };
        assert!(near(a - RELIEF.1) && near(b + RELIEF.1));
        assert!(!near(a) && !near(b));
        let top: Vec<&[i32; 3]> = k
            .solid
            .vertices
            .iter()
            .filter(|v| v[2] == THICKNESS)
            .collect();
        assert!(top.iter().any(|v| v[0] == a) && top.iter().any(|v| v[0] == b));
    }

    #[test]
    fn a_gap_too_small_for_three_millimetre_fingers_is_refused() {
        assert_eq!(
            comb(&CombSpec::new(vec![3_000, 3_000], 3_000)).err(),
            Some(CombError::Thin {
                finger: 2_850,
                need: 3_150
            })
        );
        // One layer needs no gap.
        assert!(comb(&CombSpec::new(vec![3_000], 0)).is_ok());
        assert_eq!(
            comb(&CombSpec::new(vec![], 6_000)).err(),
            Some(CombError::NoLayers)
        );
    }

    #[test]
    fn ribbed_slots_are_wider_with_a_rib_on_each_wall() {
        let plain = comb(&CombSpec::new(vec![3_000; 3], 6_000)).unwrap();
        let ribbed = comb(&CombSpec {
            ribs: true,
            ..CombSpec::new(vec![3_000; 3], 6_000)
        })
        .unwrap();
        assert!(ribbed.solid.is_closed());
        for (p, r) in plain.slots.iter().zip(&ribbed.slots) {
            assert_eq!((r.1 - r.0) - (p.1 - p.0), RIB);
        }
        // Rib tips: 2 per slot, each RIB into its slot, so the space
        // between them is the plain slot's less RIB.
        let mid = (CHAMFER + DEPTH) / 2;
        let tips: Vec<i32> = ribbed
            .profile
            .iter()
            .filter(|p| p.y == mid)
            .map(|p| p.x)
            .collect();
        assert_eq!(tips.len(), 6, "{tips:?}");
        for (k, s) in ribbed.slots.iter().enumerate() {
            assert_eq!(tips[2 * k], s.0 + RIB);
            assert_eq!(tips[2 * k + 1], s.1 - RIB);
            assert_eq!(
                tips[2 * k + 1] - tips[2 * k],
                plain.slots[k].1 - plain.slots[k].0 - RIB
            );
        }
        // The fingers between slots give up the width, so the layers keep
        // their pitch (the gap) and the comb is RIB longer only once; the
        // layers still sit mid-slot.
        assert_eq!(ribbed.length - plain.length, RIB);
        let pitch = |c: &Comb| c.layer_x[1] - c.layer_x[0];
        assert_eq!(pitch(&ribbed), pitch(&plain));
        assert_eq!(ribbed.layer_x[0], ribbed.slots[0].0 + (FIT + RIB) / 2);
        // The print check doesn't mind the ribs.
        let found = crate::dfm::check(&[vec![ribbed.profile]], crate::dfm::X2D_04, (0, 1)).unwrap();
        assert_eq!(found, vec![]);
    }

    #[test]
    fn an_open_front_comb_ends_at_its_front_slot() {
        let closed = comb(&CombSpec::new(vec![3_000, 3_200, 2_800], 6_000)).unwrap();
        let open = comb(&CombSpec {
            open_front: true,
            ..CombSpec::new(vec![3_000, 3_200, 2_800], 6_000)
        })
        .unwrap();
        assert!(open.solid.is_closed());
        // The same slots and layers, the front end finger gone.
        assert_eq!(open.slots, closed.slots);
        assert_eq!(open.layer_x, closed.layer_x);
        assert_eq!(open.length, closed.length - END);
        assert_eq!(open.length, open.slots[2].1);
        // The front slot's bottom runs out to the front end, and nothing
        // of the comb stands in front of the slot below the slot bottom.
        assert!(open.profile.contains(&Point::new(open.length, DEPTH)));
        assert!(
            open.profile
                .iter()
                .all(|p| p.x <= open.slots[2].0 || p.y >= DEPTH)
        );
        let (lo, hi) = open.solid.bounds();
        assert_eq!((lo, hi), ([0, 0, 0], [open.length, open.height, THICKNESS]));
        let found = crate::dfm::check(&[vec![open.profile]], crate::dfm::X2D_04, (0, 1)).unwrap();
        assert_eq!(found, vec![]);
    }

    #[test]
    fn each_finger_holds_its_own_gap() {
        let k = comb(&CombSpec {
            gaps: vec![12_000],
            ..CombSpec::new(vec![3_000; 3], 6_000)
        })
        .unwrap();
        assert!(k.solid.is_closed());
        // Layer 1 sits 12 mm behind layer 2, layer 2 6 mm behind layer 3.
        assert_eq!(k.layer_x[1] - (k.layer_x[0] + 3_000), 12_000);
        assert_eq!(k.layer_x[2] - (k.layer_x[1] + 3_000), 6_000);
        let even = comb(&CombSpec::new(vec![3_000; 3], 6_000)).unwrap();
        assert_eq!(k.length - even.length, 6_000);
        // The narrowest finger decides whether it prints.
        assert!(matches!(
            comb(&CombSpec {
                gaps: vec![12_000, 3_000],
                ..CombSpec::new(vec![3_000; 3], 6_000)
            }),
            Err(CombError::Thin { finger: 2_850, .. })
        ));
    }
}
