//! Layer recipes (PLAN §3.1 composer, M2a): band choices for every layer of
//! a layered piece. The first recipe is a spaced mandala:
//!
//! - **back layer:** a full Flower of Life, the densest that still opens at
//!   this size (most generations with petals ≥ their minimum radius);
//! - **every layer in front:** a twisted web lace around an open window that
//!   grows toward the front (rim progression: the front window is largest),
//!   so each layer shows through the ones in front of it;
//! - **all layers** share an 18 mm rim, wide enough to hide the spacers from
//!   a 30° view across a 6 mm gap, with the hang hole in it at the top.

use crate::flower::FlowerSpec;
use crate::lace::round;
use ll_model::ids::{BandId, LayerId};
use ll_model::project::{
    Assembly, Band, Form, Layer, LayerRole, MakeOptions, Outline, ParamKey, ParamValue, Piece,
};
use ll_model::units::Um;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Rim width shared by every mandala layer, µm.
pub const MANDALA_RIM: i32 = 18_000;
/// Wall between cells, µm.
pub const MANDALA_WALL: i32 = 2_500;
/// Solid ring around each layer's window, µm.
const HUB_RING: i32 = 6_000;

fn len(v: i32) -> ParamValue {
    ParamValue::Len(Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO))
}

fn band_seeded(id: u32, family: &str, params: Vec<(&str, ParamValue)>, seed: u64) -> Arc<Band> {
    let mut b = (*band(id, family, params)).clone();
    b.seed = seed;
    Arc::new(b)
}

fn band(id: u32, family: &str, params: Vec<(&str, ParamValue)>) -> Arc<Band> {
    Arc::new(Band {
        id: BandId::new(id),
        family: family.to_owned(),
        params: params
            .into_iter()
            .map(|(k, v)| (ParamKey(k.to_owned()), v))
            .collect::<BTreeMap<_, _>>(),
        seed: 0,
    })
}

/// What the material asks of a design, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wood {
    /// Minimum gap g (the narrowest opening that cuts clean).
    pub min_gap: i32,
    /// Wall between cells.
    pub wall: i32,
}

impl Wood {
    /// 3 mm ply (no grain rule): 2.5 mm walls, 2.5 mm gaps.
    pub const PLY: Self = Self {
        min_gap: 2_500,
        wall: MANDALA_WALL,
    };

    /// For a material with minimum width `min_width`, minimum gap `min_gap`
    /// and grain factor `grain_milli` (thousandths; ply 1000). On solid
    /// wood a wall that bridges across the grain needs a × w, so the walls
    /// are max(2.5 mm, a·w + 0.2 mm), rounded up to 0.1 mm.
    pub fn of(min_width: i32, min_gap: i32, grain_milli: u32) -> Self {
        let across = i64::from(min_width) * i64::from(grain_milli.max(1_000)) / 1_000 + 200;
        let wall = i32::try_from((across + 99) / 100 * 100).unwrap_or(MANDALA_WALL);
        Self {
            min_gap,
            wall: wall.max(MANDALA_WALL),
        }
    }
}

/// One layer of a recipe: its role and bands.
pub type LayerPlan = (LayerRole, Vec<Arc<Band>>);

/// The densest Flower of Life (1–4 rings) whose petals still open on a
/// piece of `diameter` with this rim, wall and minimum gap (µm); `None` if
/// none does.
pub fn flower_generations(diameter: i32, rim: i32, wall: i32, min_gap: i32) -> Option<u32> {
    (1..=4u32).rev().find(|&g| {
        let s = FlowerSpec {
            diameter,
            rim,
            generations: g,
            wall,
            ..FlowerSpec::flower_120()
        };
        s.radius() >= s.min_radius(min_gap)
    })
}

/// A spaced mandala of `layers` (2–9) layers on a round piece of `diameter`
/// µm, back first. Band ids start at `first_id`.
pub fn spaced_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let (min_gap, wall) = (wood.min_gap, wood.wall);
    let n = layers.clamp(2, 9);
    let inner = diameter / 2 - MANDALA_RIM;
    let hang = ("hang_hole", len(4_000));
    let mut out = Vec::new();
    // Back: the densest Flower of Life whose petals still open; if none
    // does (thick hardwood walls on a small piece), a web around a small hub.
    let generations = flower_generations(diameter, MANDALA_RIM, wall, min_gap);
    let back = match generations {
        Some(g) => band(
            first_id,
            "flower",
            vec![
                ("generations", ParamValue::Int(i64::from(g))),
                ("rim", len(MANDALA_RIM)),
                ("wall", len(wall)),
                hang.clone(),
            ],
        ),
        None => {
            let hub = inner / 5;
            let spokes = round(
                2.0 * core::f64::consts::PI * f64::from(hub) / (9_000.0 + 2.0 * f64::from(wall)),
            )
            .clamp(6, 48);
            band(
                first_id,
                "web",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("hub", len(hub)),
                    ("centre_hole", len(0)),
                    ("spokes", ParamValue::Int(i64::from(spokes))),
                    (
                        "rings",
                        ParamValue::Int(i64::from(((inner - hub) / 25_000).clamp(1, 3))),
                    ),
                    ("twist", ParamValue::Int(0)),
                    ("wall", len(wall)),
                    hang.clone(),
                ],
            )
        }
    };
    out.push((LayerRole::Back, vec![back]));
    // Front layers: windows from 25% to 75% of the inner radius.
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.25 + 0.5 * t));
        let hub = window + HUB_RING;
        let annulus = inner - hub;
        // About 9 mm of hub circumference per spoke: cells stay cuttable.
        let spokes = round(2.0 * core::f64::consts::PI * f64::from(hub) / 9_000.0).clamp(8, 72);
        let rings = (annulus / 22_000).clamp(0, 4);
        let sign = if i % 2 == 0 { 1 } else { -1 };
        // Twist skews the cells by atan(r·Δθ/Δr); keep the skew ≤ 40° so they
        // stay wide enough to open: Δθ ≤ tan 40° · annulus / r_mid.
        let r_mid = f64::from(hub + inner) / 2.0;
        let max_deg = (0.839 * f64::from(annulus) / r_mid).to_degrees();
        let want = 20.0 + 6.0 * f64::from(i);
        let twist = sign * round(want.min(max_deg) * 1000.0);
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        out.push((
            role,
            vec![band(
                first_id + i,
                "web",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("hub", len(hub)),
                    ("centre_hole", len(2 * window)),
                    ("spokes", ParamValue::Int(i64::from(spokes))),
                    ("rings", ParamValue::Int(i64::from(rings))),
                    ("twist", ParamValue::Int(i64::from(twist))),
                    ("wall", len(wall)),
                    hang.clone(),
                ],
            )],
        ));
    }
    out
}

/// A spaced **vortex**: a Flower of Life back, then frames whose polygon
/// windows grow toward the front (35% → 90% of the inner radius) and turn a
/// further `step_mdeg` each layer, so the windows spiral into the piece.
pub fn spaced_vortex(
    layers: u32,
    diameter: i32,
    sides: u32,
    step_mdeg: i32,
    wood: Wood,
    first_id: u32,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let mut out = spaced_mandala(2, diameter, wood, first_id);
    out.truncate(1); // keep the Flower of Life back
    let inner = diameter / 2 - MANDALA_RIM;
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.35 + 0.55 * t));
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        // Rotation counts down toward the front, so the back turns furthest.
        let rotation = step_mdeg * i32::try_from(n - 1 - i).unwrap_or(0);
        out.push((
            role,
            vec![band(
                first_id + i,
                "vortex",
                vec![
                    ("sides", ParamValue::Int(i64::from(sides))),
                    ("window", len(window)),
                    ("rotation", ParamValue::Int(i64::from(rotation))),
                    ("rim", len(MANDALA_RIM)),
                    ("hang_hole", len(4_000)),
                ],
            )],
        ));
    }
    out
}

/// Wall of the aligned mandala's webs, µm: a shared spoke leaves a 2.5 mm
/// glue line after the 1.75 mm squeeze on each side.
pub const ALIGNED_WALL: i32 = 6_000;

/// An **aligned** mandala, made for gluing (works spaced too): every layer is
/// a web with straight spokes, and one set of spokes is shared by all layers
/// (odd layers add one between each pair), so each layer has glue lines
/// across its whole face, not only at the rim. Windows grow toward the front
/// as in [`spaced_mandala`]; the back has no window.
pub fn aligned_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let wall = ALIGNED_WALL.max(wood.wall);
    let n = layers.clamp(2, 9);
    let inner = diameter / 2 - MANDALA_RIM;
    // Shared spokes about every 30 mm at the rim circle (reach 35 mm).
    let shared = round(f64::from(inner) / 9_500.0).clamp(8, 24);
    let hang = ("hang_hole", len(4_000));
    let mut out = Vec::new();
    for i in 0..n {
        let window = if i == 0 {
            0
        } else {
            let t = if n > 2 {
                f64::from(i - 1) / f64::from(n - 2)
            } else {
                1.0
            };
            round(f64::from(inner) * (0.25 + 0.5 * t))
        };
        let hub = if i == 0 { inner / 6 } else { window + HUB_RING };
        let annulus = inner - hub;
        let spokes = if i % 2 == 0 { shared * 2 } else { shared };
        let rings = (annulus / 30_000).clamp(0, 3);
        let role = match i {
            0 => LayerRole::Back,
            _ if i + 1 == n => LayerRole::Front,
            _ => LayerRole::Body,
        };
        out.push((
            role,
            vec![band(
                first_id + i,
                "web",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("hub", len(hub)),
                    ("centre_hole", len(2 * window)),
                    ("spokes", ParamValue::Int(i64::from(spokes))),
                    ("rings", ParamValue::Int(i64::from(rings))),
                    ("twist", ParamValue::Int(0)),
                    ("wall", len(wall)),
                    ("corner", len(2_000)),
                    hang.clone(),
                ],
            )],
        ));
    }
    out
}

/// A **rosette** mandala (PLAN §3.2 composer): a Flower of Life back, then
/// banded rosettes around windows that grow toward the front. Each layer's
/// bands follow the proportion rules (geometric heights, folds doubling
/// outward); the motifs rotate through petals, zigzag, scallop and spokes
/// from layer to layer, and each layer turns half a wedge (π/n) from its
/// neighbour so the petals interleave.
pub fn rosette_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    banded_mandala(
        &["petals", "zigzag", "scallop", "spokes"],
        layers,
        diameter,
        wood,
        first_id,
    )
}

/// A **guilloché** mandala (PLAN §4, M3a): the rosette mandala's layers
/// with crossing curve bands, the motifs rotating through wave, lattice,
/// loops, braid and spiral from layer to layer.
pub fn guilloche_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    banded_mandala(
        &["wave", "lattice", "loops", "braid", "spiral"],
        layers,
        diameter,
        wood,
        first_id,
    )
}

/// A Flower of Life back, then banded rosettes around growing windows, the
/// motifs taken in turn from `order`.
fn banded_mandala(
    order: &[&str],
    layers: u32,
    diameter: i32,
    wood: Wood,
    first_id: u32,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let mut out = spaced_mandala(2, diameter, wood, first_id);
    out.truncate(1); // the Flower of Life back
    let inner = diameter / 2 - MANDALA_RIM;
    let folds = 12_u32;
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.2 + 0.5 * t));
        let hub = window + HUB_RING;
        let annulus = inner - hub;
        let bands = usize::try_from((annulus / 24_000).clamp(1, 3)).unwrap_or(1);
        let k = usize::try_from(i).unwrap_or(0);
        let motifs: Vec<&str> = (0..bands).map(|b| order[(k + b) % order.len()]).collect();
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        let half_wedge = i32::try_from(180_000 / folds).unwrap_or(15_000);
        out.push((
            role,
            vec![band(
                first_id + i,
                "rosette",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("hub", len(hub)),
                    ("centre_hole", len(2 * window)),
                    ("motifs", ParamValue::Text(motifs.join(","))),
                    ("folds", ParamValue::Int(i64::from(folds))),
                    (
                        "phase",
                        ParamValue::Int(i64::from(half_wedge * i32::try_from(i % 2).unwrap_or(0))),
                    ),
                    ("wall", len(wood.wall)),
                    ("hang_hole", len(4_000)),
                ],
            )],
        ));
    }
    out
}

/// An **Islamic star** mandala (PLAN §4, M2b): a Flower of Life back, then
/// Hankin star lace around windows that grow toward the front, the tiling
/// changing layer to layer (octagon stars, hexagon stars, square stars,
/// Cairo pentagons).
pub fn islamic_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let mut out = spaced_mandala(2, diameter, wood, first_id);
    out.truncate(1);
    let inner = diameter / 2 - MANDALA_RIM;
    let tilings = ["octagon", "hex", "square", "cairo"];
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.15 + 0.55 * t));
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        // Smaller stars toward the back (finer detail deeper in).
        let edge = round(f64::from(diameter) * (0.07 + 0.03 * t)).max(9_000);
        out.push((
            role,
            vec![band(
                first_id + i,
                "islamic",
                vec![
                    (
                        "tiling",
                        ParamValue::Text(
                            tilings[usize::try_from(i - 1).unwrap_or(0) % tilings.len()].to_owned(),
                        ),
                    ),
                    ("rim", len(MANDALA_RIM)),
                    ("edge", len(edge)),
                    ("centre_hole", len(2 * window)),
                    ("wall", len(wood.wall)),
                    ("hang_hole", len(4_000)),
                ],
            )],
        ));
    }
    out
}

/// A **Voronoi** mandala (PLAN §4, M2b): a Flower of Life back, then
/// organic Voronoi lace around windows that grow toward the front, each layer
/// with its own seed, the cells finer toward the front.
pub fn voronoi_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let mut out = spaced_mandala(2, diameter, wood, first_id);
    out.truncate(1);
    let inner = diameter / 2 - MANDALA_RIM;
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.15 + 0.55 * t));
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        let cell = round(f64::from(diameter) * (0.075 - 0.03 * t)).max(8_000 + wood.wall);
        let mut b = (*band(
            first_id + i,
            "voronoi",
            vec![
                ("rim", len(MANDALA_RIM)),
                ("cell", len(cell)),
                ("centre_hole", len(2 * window)),
                ("wall", len(wood.wall)),
                ("hang_hole", len(4_000)),
            ],
        ))
        .clone();
        b.seed = u64::from(i);
        out.push((role, vec![Arc::new(b)]));
    }
    out
}

/// An **Apollonian** mandala (PLAN §4 circle packings, M3a): a disc
/// gasket at the back, filled down to the smallest hole; then packings
/// round windows that grow toward the front, each a Steiner chain filled a
/// generation less deeply than the layer behind, and each turned a little
/// from it so no two chains line up.
pub fn apollonian_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = diameter / 2 - MANDALA_RIM;
    let hang = ("hang_hole", len(4_000));
    let mut out = vec![(
        LayerRole::Back,
        vec![band(
            first_id,
            "apollonian",
            vec![
                ("rim", len(MANDALA_RIM)),
                ("wall", len(wood.wall)),
                hang.clone(),
            ],
        )],
    )];
    for i in 1..n {
        let t = if n > 2 {
            f64::from(i - 1) / f64::from(n - 2)
        } else {
            1.0
        };
        let window = round(f64::from(inner) * (0.2 + 0.5 * t));
        let role = if i + 1 == n {
            LayerRole::Front
        } else {
            LayerRole::Body
        };
        out.push((
            role,
            vec![band(
                first_id + i,
                "apollonian",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("centre_hole", len(2 * window)),
                    ("hub", len(HUB_RING)),
                    ("depth", ParamValue::Int(i64::from(2 + n - 1 - i))),
                    ("turn", ParamValue::Int(i64::from(i) * 11_000)),
                    ("wall", len(wood.wall)),
                    hang.clone(),
                ],
            )],
        ));
    }
    out
}

/// A **kumiko** piece (PLAN §4, M3a): the front layer the whole pattern,
/// frame and infill in one connected sheet; every layer behind it the frame
/// alone (the triangle, hexagon or square grid), lined up with the front's,
/// so glued the frame stands deeper than the infill as real kumiko's does.
/// The lattice edge grows with the wall past 2.5 mm, so the smallest cells
/// still open.
pub fn kumiko_mandala(
    layers: u32,
    wood: Wood,
    first_id: u32,
    pattern: crate::kumiko::Pattern,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let edge =
        i32::try_from(i64::from(pattern.default_edge()) * i64::from(wood.wall.max(2_500)) / 2_500)
            .unwrap_or(i32::MAX);
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            (
                role,
                vec![band(
                    first_id + i,
                    "kumiko",
                    vec![
                        ("pattern", ParamValue::Text(pattern.name().to_owned())),
                        ("edge", len(edge)),
                        ("frame", ParamValue::Int(i64::from(i + 1 < n))),
                        ("rim", len(MANDALA_RIM)),
                        ("wall", len(wood.wall)),
                        ("hang_hole", len(4_000)),
                    ],
                )],
            )
        })
        .collect()
}

/// A **moiré** stack (PLAN §3.2's pitch/rotation offset, §4's moiré
/// stacks, M3a): 2–4 layers, each the same grating across the whole window,
/// offset from the one behind so each pair beats into broad fringes that
/// sweep as you move: `lines` turned 4° per layer (5.5 mm bars and slots
/// beat at 79 mm), `rings` centred a pitch and a half apart (hyperbolic
/// fringes), `spokes` three more per layer (three lobes). Bars are the
/// wood's wall, slots 3 mm or half a millimetre over the minimum gap.
pub fn moire_mandala(
    layers: u32,
    wood: Wood,
    first_id: u32,
    form: crate::moire::Form,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 4);
    // Waves need wider slots to swing in: 5 mm, or 2.5 mm over the gap.
    let slot = if form == crate::moire::Form::Waves {
        (wood.min_gap + 2_500).max(5_000)
    } else {
        (wood.min_gap + 500).max(3_000)
    };
    let pitch = wood.wall + slot;
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let k = i64::from(i);
            // Ring centres a pitch and a half apart, symmetric about the
            // piece's centre; waves a quarter wavelength (15 mm) on per
            // layer, not turned.
            let shift = if form == crate::moire::Form::Waves {
                k * 15_000
            } else {
                (2 * k - i64::from(n - 1)) * i64::from(pitch) * 3 / 4
            };
            let angle = if form == crate::moire::Form::Waves {
                0
            } else {
                4_000 * k
            };
            (
                role,
                vec![band(
                    first_id + i,
                    "moire",
                    vec![
                        ("form", ParamValue::Text(form.name().to_owned())),
                        ("pitch", len(pitch)),
                        ("wall", len(wood.wall)),
                        ("angle", ParamValue::Int(angle)),
                        ("shift", len(i32::try_from(shift.abs()).unwrap_or(0))),
                        ("shift_left", ParamValue::Int(i64::from(shift < 0))),
                        ("spokes", ParamValue::Int(60 + 3 * k)),
                        ("rim", len(MANDALA_RIM)),
                        ("hang_hole", len(4_000)),
                    ],
                )],
            )
        })
        .collect()
}

/// A plain layer, whole but for its hang hole: what the others are seen
/// against.
fn plain(id: u32) -> Arc<Band> {
    let params = vec![("rim", len(MANDALA_RIM)), ("hang_hole", len(HANG_HOLE))];
    band(id, "solid", params)
}

/// How much smaller a fractal's holes are on each layer back, all round, µm:
/// a ledge to every layer.
const FRACTAL_STEP: i32 = 1_500;

/// A **fractal** piece (PLAN §4, M3a): the same Sierpinski carpet or
/// triangle on every layer over a plain back, the front as fine as the wood
/// allows and each layer behind it coarser. So the front's smallest holes are
/// one layer deep, the next larger ones two, and the one in the middle goes
/// all the way down, every hole a little smaller on each layer back: steps
/// you look down into.
pub fn fractal_mandala(
    layers: u32,
    diameter: i32,
    wood: Wood,
    first_id: u32,
    kind: crate::fractal::Kind,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 6);
    // How many levels there's room for.
    let finest = crate::fractal::FractalSpec {
        diameter,
        rim: MANDALA_RIM,
        kind,
        wall: wood.wall,
        ..crate::fractal::FractalSpec::carpet_260()
    }
    .depth_used(wood.min_gap)
    .max(1);
    (0..n)
        .map(|i| {
            if i == 0 {
                return (LayerRole::Back, vec![plain(first_id)]);
            }
            let role = if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            // One level just over the back, all of them in front.
            let t = if n > 2 {
                f64::from(i - 1) / f64::from(n - 2)
            } else {
                1.0
            };
            let depth = 1 + round(t * f64::from(finest - 1));
            let back = i32::try_from(n - 1 - i).unwrap_or(0);
            (
                role,
                vec![band(
                    first_id + i,
                    "fractal",
                    vec![
                        ("kind", ParamValue::Text(kind.name().to_owned())),
                        ("depth", ParamValue::Int(i64::from(depth))),
                        ("inset", len(back * FRACTAL_STEP)),
                        ("rim", len(MANDALA_RIM)),
                        ("wall", len(wood.wall)),
                        ("hang_hole", len(HANG_HOLE)),
                    ],
                )],
            )
        })
        .collect()
}

/// An **op-art** piece (PLAN §4's domain-warp operator, M3a, after
/// Vasarely's *Vega*): two layers, each the same checkerboard swollen by a
/// bulge, the front opening the even squares and the back the odd. From the
/// front it reads as one checkerboard bulging toward you, half its squares
/// recessed by the spacer gap: stain the layers apart for the full effect.
pub fn opart_mandala(wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    [(LayerRole::Back, 1), (LayerRole::Front, 0)]
        .into_iter()
        .enumerate()
        .map(|(i, (role, parity))| {
            (
                role,
                vec![band(
                    first_id + u32::try_from(i).unwrap_or(0),
                    "checker",
                    vec![
                        ("parity", ParamValue::Int(parity)),
                        ("rim", len(MANDALA_RIM)),
                        ("wall", len(wood.wall)),
                        ("hang_hole", len(4_000)),
                    ],
                )],
            )
        })
        .collect()
}

/// An op-art piece as a whole piece (spacer gap `gap` µm).
pub fn opart_piece(diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(opart_mandala(wood, 100), diameter, gap)
}

/// A fractal piece as a whole piece (spacer gap `gap` µm).
pub fn fractal_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    kind: crate::fractal::Kind,
) -> Piece {
    piece_from(
        fractal_mandala(layers, diameter, wood, 100, kind),
        diameter,
        gap,
    )
}

/// A moiré stack as a whole piece (spacer gap `gap` µm).
pub fn moire_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    form: crate::moire::Form,
) -> Piece {
    piece_from(moire_mandala(layers, wood, 100, form), diameter, gap)
}

/// A kumiko piece as a whole piece (spacer gap `gap` µm).
pub fn kumiko_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    pattern: crate::kumiko::Pattern,
) -> Piece {
    piece_from(kumiko_mandala(layers, wood, 100, pattern), diameter, gap)
}

/// How far a Doyle spiral turns from the front layer to the one over the
/// back, millidegrees: each bowl leans a little, the way the spiral winds.
/// Past 3.5° in all, the smallest bowls' steps would go under the ones above
/// them (a step is 0.6·(r − half a wall) in all, the lean the bowl's
/// distance from the middle times the angle, and r is 0.17 of that).
const DOYLE_LEAN: u32 = 3_000;

/// The bowl in a Doyle spiral's middle, across, µm: it fits inside the
/// smallest circles worth cutting, whatever the piece's size.
const DOYLE_EYE: i32 = 20_000;

/// A **Doyle** mandala (PLAN §4 circle packings, M3a): the same Doyle spiral
/// (8 arms one way, 13 the other) on every layer over a plain back, its
/// circles smaller on each layer back, so every one is a stepped bowl,
/// growing outward from the middle.
pub fn doyle_mandala(layers: u32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    (0..n)
        .map(|i| {
            if i == 0 {
                return (LayerRole::Back, vec![plain(first_id)]);
            }
            let role = if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            // Whole in front, 2/5 of that by the back: even steps.
            let back = n - 1 - i;
            let open = 1_000 - 600 * back / (n - 1);
            let eye = i64::from(DOYLE_EYE) * i64::from(open) / 1_000;
            let params = vec![
                ("p", ParamValue::Int(8)),
                ("q", ParamValue::Int(13)),
                ("open", ParamValue::Int(i64::from(open))),
                (
                    "turn",
                    ParamValue::Int(i64::from(DOYLE_LEAN * back / (n - 1))),
                ),
                ("centre_hole", len(i32::try_from(eye).unwrap_or(0))),
                ("hub", len(3_500)),
                ("rim", len(MANDALA_RIM)),
                ("wall", len(wood.wall)),
                ("hang_hole", len(HANG_HOLE)),
            ];
            (role, vec![band(first_id + i, "doyle", params)])
        })
        .collect()
}

/// A **bokeh** piece (PLAN §4's dot fields, M3a): a Poisson-disc dot field
/// on every layer, fine at the back and large at the front, a different
/// field each, so the front's dots open onto the finer ones behind.
pub fn bokeh_mandala(layers: u32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 6);
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from(n - 1);
            // Centre dots 4 → 14 mm back to front, the rim's 3 → 6 mm.
            let dot = round(4_000.0 + 10_000.0 * t);
            let edge = round(3_000.0 + 3_000.0 * t);
            let mut b = (*band(
                first_id + i,
                "dotfield",
                vec![
                    ("dot", len(dot)),
                    ("dot_edge", len(edge)),
                    ("rim", len(MANDALA_RIM)),
                    ("wall", len(wood.wall)),
                    ("hang_hole", len(4_000)),
                ],
            ))
            .clone();
            b.seed = u64::from(i) + 1;
            (role, vec![Arc::new(b)])
        })
        .collect()
}

/// A **Julia** tunnel (PLAN §4's escape-time fractals on the iso-field
/// stack, M3b): every layer in front of the back is a window {G ≤ tᵢ} of
/// the Julia set's potential, the levels planned so the front window just
/// fills the piece and the deepest keeps a mean 4 mm clear of the set; the
/// back cuts the set's own interior components. Looking in, each step down
/// is one band of the escape-time colouring, down to the set itself (with
/// two layers, the one window is the set's outline). `c` is
/// a preset's name or "x,y"; none if c's set isn't connected (or the piece
/// is too small to keep the deepest window clear of it).
pub fn julia_mandala(
    layers: u32,
    diameter: i32,
    wood: Wood,
    first_id: u32,
    c: &str,
) -> Option<Vec<LayerPlan>> {
    let n = layers.clamp(2, 12);
    let cz = crate::julia::parse_c(c)?;
    let r_win = f64::from(diameter / 2 - MANDALA_RIM);
    let plan = crate::julia::plan(cz, usize::try_from(n - 1).ok()?, r_win, 4_000.0)?;
    let scale = round(plan.unit);
    let layers = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let mut params = vec![
                ("c", ParamValue::Text(c.trim().to_owned())),
                ("scale", len(scale)),
                ("rim", len(MANDALA_RIM)),
                ("wall", len(wood.wall)),
                ("hang_hole", len(4_000)),
            ];
            if i == 0 {
                params.push(("form", ParamValue::Text("set".to_owned())));
            } else {
                // Layer 1 has the deepest window, the front the largest.
                let t = plan.levels[usize::try_from(n - 1 - i).unwrap_or(0)];
                #[expect(clippy::cast_possible_truncation, reason = "G ≤ 2, in billionths")]
                let level = libm::round(t * 1.0e9) as i64;
                params.push(("form", ParamValue::Text("window".to_owned())));
                params.push(("level", ParamValue::Int(level.max(1))));
            }
            (role, vec![band(first_id + i, "julia", params)])
        })
        .collect();
    Some(layers)
}

/// Chladni modes for a stack, front (coarsest) to back (finest).
pub const CHLADNI_SERIES: [(u32, u32, i32); 9] = [
    (1, 4, -1),
    (1, 6, -1),
    (2, 5, -1),
    (2, 7, -1),
    (4, 7, 1),
    (3, 7, 1),
    (5, 8, -1),
    (4, 9, -1),
    (4, 11, 1),
];

/// A **Chladni** stack (PLAN §4's field patterns, M3b): a different
/// Chladni figure on every layer, the nodal lines as wood, the coarsest
/// mode at the front and finer ones behind, so the front's big cells open
/// onto finer and finer figures, as sand settles on a plate bowed harder
/// and harder. Each layer is turned 20° on from the one in front (most of
/// the modes share a diagonal nodal line, which would otherwise stack into
/// one bold stripe). Loose nodal rings are bridged.
pub fn chladni_mandala(layers: u32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let (a, b, sign) = CHLADNI_SERIES[usize::try_from(n - 1 - i).unwrap_or(0)];
            (
                role,
                vec![band(
                    first_id + i,
                    "chladni",
                    vec![
                        ("n", ParamValue::Int(i64::from(a))),
                        ("m", ParamValue::Int(i64::from(b))),
                        ("sign", ParamValue::Int(i64::from(sign))),
                        ("turn", ParamValue::Int(20_000 * i64::from(n - 1 - i))),
                        ("rim", len(MANDALA_RIM)),
                        ("wall", len(wood.wall)),
                        ("hang_hole", len(4_000)),
                    ],
                )],
            )
        })
        .collect()
}

/// A Chladni stack as a whole piece (spacer gap `gap` µm).
pub fn chladni_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(chladni_mandala(layers, wood, 100), diameter, gap)
}

/// A **ripple** stack (PLAN §4's wave interference on the iso-field stack,
/// M3b): the same interference field from `sources` point sources on every
/// layer, each cutting the crests down to its own level, from 0.6 at the
/// back (the crests' peaks) to 0 at the front (half the field), so the
/// holes nest and the stack steps down into every crest like contour
/// lines.
pub fn ripple_mandala(layers: u32, wood: Wood, first_id: u32, sources: u32) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let level = round(600.0 * (1.0 - f64::from(i) / f64::from(n - 1)));
            (
                role,
                vec![band(
                    first_id + i,
                    "interference",
                    vec![
                        ("sources", ParamValue::Int(i64::from(sources.clamp(1, 12)))),
                        ("level", ParamValue::Int(i64::from(level))),
                        ("rim", len(MANDALA_RIM)),
                        ("wall", len(wood.wall)),
                        ("hang_hole", len(4_000)),
                    ],
                )],
            )
        })
        .collect()
}

/// A **shape** tunnel (PLAN §4's SDF graph and its iso-level windows, M3b):
/// one shape (`expr`, see [`crate::sdf`]; none for the default, scaled to
/// the piece) on every layer, each window the shape grown by `step` µm
/// more than the one behind it, from the shape itself on the layer in
/// front of the back; the back cuts the shape shrunk by a step. Separate
/// parts at the back merge toward the front.
pub fn shape_mandala(
    layers: u32,
    wood: Wood,
    first_id: u32,
    expr: Option<&str>,
    step: i32,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let level = step * (i32::try_from(i).unwrap_or(0) - 1);
            let mut params = vec![
                ("level", len(level)),
                ("rim", len(MANDALA_RIM)),
                ("wall", len(wood.wall)),
                ("hang_hole", len(4_000)),
            ];
            if let Some(e) = expr {
                params.push(("shape", ParamValue::Text(e.trim().to_owned())));
            }
            (role, vec![band(first_id + i, "shape", params)])
        })
        .collect()
}

/// A **folk paper-cut** tunnel ([`crate::folk`]): the preset `name`'s
/// shape on every layer, as cut on the back and grown evenly toward the
/// front, `grow` µm more on the front. The motifs are a few mm across, so
/// [`shape_mandala`]'s 5 mm steps would shrink them away at the back and
/// merge them at the front. None for an unknown preset.
pub fn folk_mandala(
    layers: u32,
    wood: Wood,
    first_id: u32,
    name: &str,
    grow: i32,
) -> Option<Vec<LayerPlan>> {
    crate::folk::preset(name)?;
    let mut plans = shape_mandala(layers, wood, first_id, None, 0);
    let last = i32::try_from(plans.len().saturating_sub(1))
        .unwrap_or(1)
        .max(1);
    for (i, (_, bands)) in plans.iter_mut().enumerate() {
        let level = grow * i32::try_from(i).unwrap_or(0) / last;
        for b in bands {
            let b = std::sync::Arc::make_mut(b);
            b.params.insert(
                ParamKey("folk".to_owned()),
                ParamValue::Text(name.to_owned()),
            );
            b.params.insert(ParamKey("level".to_owned()), len(level));
        }
    }
    Some(plans)
}

/// A folk paper-cut tunnel as a whole piece (spacer gap `gap` µm), the
/// front grown 3 mm; none for an unknown preset.
pub fn folk_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, name: &str) -> Option<Piece> {
    Some(piece_from(
        folk_mandala(layers, wood, 100, name, 3_000)?,
        diameter,
        gap,
    ))
}

/// A shape tunnel as a whole piece (spacer gap `gap` µm), 5 mm a step.
pub fn shape_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, expr: Option<&str>) -> Piece {
    piece_from(shape_mandala(layers, wood, 100, expr, 5_000), diameter, gap)
}

/// A ripple stack as a whole piece (spacer gap `gap` µm).
pub fn ripple_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, sources: u32) -> Piece {
    piece_from(ripple_mandala(layers, wood, 100, sources), diameter, gap)
}

/// A Julia tunnel as a whole piece (spacer gap `gap` µm); none as for
/// [`julia_mandala`].
pub fn julia_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, c: &str) -> Option<Piece> {
    Some(piece_from(
        julia_mandala(layers, diameter, wood, 100, c)?,
        diameter,
        gap,
    ))
}

/// A bokeh piece as a whole piece (spacer gap `gap` µm).
pub fn bokeh_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(bokeh_mandala(layers, wood, 100), diameter, gap)
}

/// A Doyle mandala as a whole piece (spacer gap `gap` µm).
pub fn doyle_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(doyle_mandala(layers, wood, 100), diameter, gap)
}

/// An Apollonian mandala as a whole piece (spacer gap `gap` µm).
pub fn apollonian_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(
        apollonian_mandala(layers, diameter, wood, 100),
        diameter,
        gap,
    )
}

/// A Voronoi mandala as a whole piece (spacer gap `gap` µm).
pub fn voronoi_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(voronoi_mandala(layers, diameter, wood, 100), diameter, gap)
}

/// A sunflower mandala (PLAN §4's phyllotaxis, M3a): the Voronoi
/// mandala's windows and cells, on a sunflower's spiral, each layer's
/// spiral turned a golden angle on from the one behind it so they never
/// line up.
pub fn sunflower_mandala(layers: u32, diameter: i32, wood: Wood, first_id: u32) -> Vec<LayerPlan> {
    let mut out = voronoi_mandala(layers, diameter, wood, first_id);
    for (i, (_, bands)) in out.iter_mut().enumerate().skip(1) {
        for b in bands.iter_mut() {
            let mut band = (**b).clone();
            band.family = "sunflower".to_owned();
            // 137.508° per layer, in millidegrees, kept within a turn.
            let k = f64::from(u32::try_from(i).unwrap_or(0));
            #[expect(clippy::cast_possible_truncation, reason = "within a turn")]
            let turn = libm::fmod(k * 137_507.764, 360_000.0) as i64;
            band.params
                .insert(ParamKey("turn".into()), ParamValue::Int(turn));
            band.seed = 0;
            *b = Arc::new(band);
        }
    }
    out
}

/// A sunflower mandala as a whole piece (spacer gap `gap` µm).
pub fn sunflower_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(
        sunflower_mandala(layers, diameter, wood, 100),
        diameter,
        gap,
    )
}

/// An Islamic star mandala as a whole piece (spacer gap `gap` µm).
pub fn islamic_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(islamic_mandala(layers, diameter, wood, 100), diameter, gap)
}

/// A rosette mandala as a whole piece (spacer gap `gap` µm).
pub fn rosette_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(rosette_mandala(layers, diameter, wood, 100), diameter, gap)
}

/// A guilloché mandala as a whole piece (spacer gap `gap` µm).
pub fn guilloche_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(
        guilloche_mandala(layers, diameter, wood, 100),
        diameter,
        gap,
    )
}

/// A rosette **ornament**: one layer, a hang hole at the top, with more
/// bands as the size allows (scallops under 90 mm; petals and scallops up
/// to 130 mm; petals, zigzag and scallops above).
pub fn ornament_piece(diameter: i32, wood: Wood) -> Piece {
    let motifs = if diameter < 90_000 {
        "scallop"
    } else if diameter < 130_000 {
        "petals,scallop"
    } else {
        "petals,zigzag,scallop"
    };
    let mut p = piece_from(
        vec![(
            LayerRole::Front,
            vec![band(
                100,
                "rosette",
                vec![
                    ("motifs", ParamValue::Text(motifs.to_owned())),
                    ("wall", len(wood.wall)),
                ],
            )],
        )],
        diameter,
        0,
    );
    p.form = Form::Ornament;
    p.assembly = Assembly::Glued;
    p
}

/// A hang hole's size, µm.
const HANG_HOLE: i32 = 4_000;

/// Gives every layer whose pattern has no hang hole of its own
/// ([`crate::family::HUNG_HERE`]) one at the top of its rim.
fn with_hang_holes(piece: &mut Piece) {
    for layer in &mut piece.layers {
        if let Some(b) = Arc::make_mut(layer).bands.first_mut()
            && crate::family::HUNG_HERE.contains(&b.family.as_str())
        {
            let key = ParamKey("hang_hole".into());
            Arc::make_mut(b).params.insert(key, len(HANG_HOLE));
        }
    }
}

/// Turns off every band's own hang hole (a rectangular outline gets one at
/// the middle of its top edge instead).
pub fn without_hang_holes(piece: &mut Piece) {
    for layer in &mut piece.layers {
        let mut l = (**layer).clone();
        for b in &mut l.bands {
            let mut band = (**b).clone();
            band.params.insert(ParamKey("hang_hole".into()), len(0));
            *b = Arc::new(band);
        }
        *layer = Arc::new(l);
    }
}

/// Makes a landscape's sun as much smaller as its drawn shape needs, or
/// leaves it out where the shape has no room for one 8 mm across.
pub fn fit_sun(piece: &mut Piece) {
    let key = |k: &str| ParamKey(k.into());
    let outline = piece.outline.clone();
    let of = |b: &Band, k: &str| match b.params.get(&key(k)) {
        Some(ParamValue::Len(v)) => v.get(),
        Some(ParamValue::Int(v)) => i32::try_from(*v).unwrap_or(0),
        _ => 0,
    };
    for layer in &mut piece.layers {
        for b in &mut Arc::make_mut(layer).bands {
            let r = of(b, "sun");
            if b.family != "landscape" || r <= 0 {
                continue;
            }
            let (rim, x, y, wall) = (of(b, "rim"), of(b, "sun_x"), of(b, "sun_y"), of(b, "wall"));
            let fits =
                |r: &i32| crate::landscape::sun(&outline, rim, x, y, *r, wall, FIT_TOL).is_some();
            let r = core::iter::successors(Some(r), |r| Some(r * 9 / 10))
                .take_while(|r| *r >= 4_000)
                .find(fits)
                .unwrap_or(0);
            Arc::make_mut(b).params.insert(key("sun"), len(r));
        }
    }
}

/// How finely a drawn shape is measured for its sun, µm.
const FIT_TOL: i32 = 20;

/// The aligned through-hole motif (PLAN §5.0, backlit): a `dots` band on
/// every layer, a ring of round holes in the rim at the same places, so
/// light shines straight through the rim too.
pub fn with_through_dots(piece: &mut Piece) {
    for layer in &mut piece.layers {
        let mut l = (**layer).clone();
        l.bands.push(band(piece.next_id, "dots", Vec::new()));
        piece.next_id += 1;
        *layer = Arc::new(l);
    }
}

/// Region bands for a silhouette with tagged regions (PLAN §8): each
/// `(region, family, layer)` puts `family`'s lace in that region on
/// `layer` (0 = back), opens it as a window on every layer in front (so
/// the lace shows at its own depth: a head forward, a body further back),
/// and leaves the base pattern under it on the layers behind. The family
/// `solid` leaves the region whole on its layer (an eye).
pub fn with_regions(piece: &mut Piece, regions: &[(String, String, usize)]) {
    let n = piece.layers.len();
    for (j, layer) in piece.layers.iter_mut().enumerate() {
        let mut l = (**layer).clone();
        for (name, family, at) in regions {
            let at = (*at).min(n.saturating_sub(1));
            if j < at {
                continue;
            }
            let fam = if j == at { family.as_str() } else { "window" };
            l.bands.push(band(
                piece.next_id,
                fam,
                vec![("region", ParamValue::Text(name.clone()))],
            ));
            piece.next_id += 1;
        }
        *layer = Arc::new(l);
    }
}

/// The backlit variant (PLAN §5.0): the back layer is left out, since a
/// diffuser takes its place, and the next layer becomes the back. Pieces of
/// fewer than 3 layers keep all of them.
pub fn backlit(piece: &mut Piece) {
    piece.make.backlit = true;
    if piece.layers.len() < 3 {
        return;
    }
    piece.layers.remove(0);
    if let Some(first) = piece.layers.first_mut() {
        let mut l = (**first).clone();
        l.role = LayerRole::Back;
        *first = Arc::new(l);
    }
}

/// An aligned mandala as a whole piece (gap `gap` µm; set the assembly to
/// glued for the glued stack).
pub fn aligned_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(aligned_mandala(layers, diameter, wood, 100), diameter, gap)
}

/// A spaced mandala as a whole piece: `layers` layers on a round outline of
/// `diameter` µm with spacer gap `gap` µm.
pub fn mandala_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(spaced_mandala(layers, diameter, wood, 100), diameter, gap)
}

/// A spaced vortex as a whole piece (hexagon windows, 6° per layer).
pub fn vortex_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(
        spaced_vortex(layers, diameter, 6, 6_000, wood, 100),
        diameter,
        gap,
    )
}

/// An **organic growth stack** ([`crate::growth`]) `diameter` µm across,
/// `layers` deep (2–9): a plain backer, then leaf venations grown in from
/// the rim, fine cells at the back and coarse in front, each from its own
/// seed and its roots turned.
pub fn growth_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from(n - 1);
            #[expect(clippy::cast_possible_truncation, reason = "µm")]
            let spacing = (6_000.0 + 5_000.0 * t).round() as i32;
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("spacing", len(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("spacing", len(spacing)),
                    ("roots", ParamValue::Int(5 + i64::from(i % 3))),
                    ("turn", ParamValue::Int(i64::from(i) * 37_000)),
                    ("wall", len(wood.wall)),
                ]
            };
            let mut b = (*band(100 + i, "growth", params)).clone();
            b.seed = 17 + u64::from(i) * 7_919;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **hyperbolic tiling stack** ([`crate::hyperbolic`]) `diameter` µm
/// across, `layers` deep (2–9): a plain backer, then {p, q} tilings of
/// the Poincaré disc, the biggest tiles in front ({6,4}, then {8,3},
/// {5,4}, {4,5}, {7,3}, {3,7}, {4,6}, {5,5} going back), each turned
/// half a tile's corner.
pub fn hyperbolic_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    const FRONT_TO_BACK: [(i64, i64); 8] = [
        (6, 4),
        (8, 3),
        (5, 4),
        (4, 5),
        (7, 3),
        (3, 7),
        (4, 6),
        (5, 5),
    ];
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("p", ParamValue::Int(0))]
            } else {
                let (p, q) = FRONT_TO_BACK[usize::try_from(n - 1 - i).unwrap_or(0) % 8];
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("p", ParamValue::Int(p)),
                    ("q", ParamValue::Int(q)),
                    ("turn", ParamValue::Int(i64::from(i) * 180_000 / p)),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "hyperbolic", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// `piece` with an **engrave texture** ([`crate::texture`]) on its back
/// layer: `kind` toned by `tone`, as fine as the laser's spot allows
/// (1.5 mm spacing, 0.5 mm stipple dots). The engine keeps it to what the
/// layer in front leaves in view.
#[must_use]
pub fn with_texture(
    mut piece: Piece,
    kind: crate::texture::Kind,
    tone: crate::texture::Tone,
) -> Piece {
    let id = piece.next_id;
    if let Some(back) = piece.layers.first_mut() {
        let mut b = (*band(
            id,
            "texture",
            vec![
                ("kind", ParamValue::Text(kind.name().to_owned())),
                ("tone", ParamValue::Text(tone.name().to_owned())),
            ],
        ))
        .clone();
        b.seed = 61;
        Arc::make_mut(back).bands.push(Arc::new(b));
        piece.next_id += 1;
    }
    piece
}

/// A **photo stack** ([`crate::photo`]) `diameter` µm across, `layers`
/// deep (2–9): a plain backer, then layers cut from `photo`'s brightness
/// (a [`crate::topo::Heights`]), each opening an equal share more of the
/// picture's dark parts than the layer behind it, so bright areas stand
/// at the front and shadows go deep.
pub fn photo_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    photo: &crate::topo::Heights,
) -> Piece {
    let n = layers.clamp(2, 9);
    let levels = crate::photo::levels(photo, n);
    let text = photo.encode();
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("level", ParamValue::Int(0))]
            } else {
                let level = levels
                    .get(usize::try_from(i - 1).unwrap_or(0))
                    .copied()
                    .unwrap_or(500);
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("level", ParamValue::Int(i64::from(level))),
                    ("photo", ParamValue::Text(text.clone())),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "photo", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **topographic relief** ([`crate::topo`]) `diameter` µm across,
/// `layers` deep (2–9), **glued**: a backer scored with the first level's
/// outline, then each layer the land above its contour level of one
/// seeded island terrain, every layer a step inside the one below and
/// scored with the outline of the layer above (so its islands go back in
/// place). A layer may be several pieces, each resting on the one below.
pub fn topo_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    topo_piece_from(layers, diameter, gap, wood, None)
}

/// [`topo_piece`] of real ground: `heights` (a heightmap's text,
/// [`crate::topo::Heights::encode`]) on every layer in place of the seeded
/// island.
pub fn topo_piece_from(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    heights: Option<&str>,
) -> Piece {
    let n = layers.clamp(2, 9);
    let levels = i64::from(n - 1);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let mut params = vec![
                ("rim", len(MANDALA_RIM)),
                ("level", ParamValue::Int(i64::from(i))),
                ("levels", ParamValue::Int(levels)),
                ("wall", len(wood.wall)),
            ];
            if let Some(h) = heights {
                params.push(("heights", ParamValue::Text(h.to_owned())));
            }
            let mut b = (*band(100 + i, "topo", params)).clone();
            // One terrain for every layer.
            b.seed = 97;
            (role, vec![Arc::new(b)])
        })
        .collect();
    let mut p = piece_from(plans, diameter, gap);
    p.assembly = Assembly::Glued;
    p
}

/// A **kolam stack** ([`crate::kolam`]) `diameter` µm across, `layers`
/// deep (2–9): a plain backer, then single-line kolams on diamond grids of
/// dots, 3 a side in front and one more on each layer going back (as many
/// as the piece holds at 22 mm a dot), each woven from its own seed and
/// turned.
pub fn kolam_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let most = u32::try_from(diameter / 22_000).unwrap_or(3).max(3);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("dots", ParamValue::Int(0))]
            } else {
                let dots = (3 + (n - 1 - i)).min(most);
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("dots", ParamValue::Int(i64::from(dots))),
                    ("mirrors", ParamValue::Int(250 + 50 * i64::from(i % 3))),
                    ("turn", ParamValue::Int(i64::from(i) * 15_000)),
                    ("wall", len(wood.wall)),
                ]
            };
            let mut b = (*band(100 + i, "kolam", params)).clone();
            b.seed = 71 + u64::from(i) * 6_421;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **region fill stack** ([`crate::regionfill`]) `diameter` µm across,
/// `layers` deep (2–9): a plain backer, then on each layer a few strings
/// cutting the window into regions, each filled with its own pattern, the
/// patterns coarse in front and fine at the back.
pub fn regionfill_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from(n - 1);
            #[expect(clippy::cast_possible_truncation, reason = "µm")]
            let cell = (6_500.0 + 6_000.0 * t).round() as i32;
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("strings", ParamValue::Int(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("strings", ParamValue::Int(2 + i64::from(i % 3))),
                    ("cell", len(cell)),
                    ("wall", len(wood.wall)),
                ]
            };
            let mut b = (*band(100 + i, "regionfill", params)).clone();
            b.seed = 41 + u64::from(i) * 15_485_863;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// An **isohedral tessellation stack** ([`crate::isohedral`])
/// `diameter` µm across, `layers` deep (2–9): a plain backer, then one
/// tiling per layer, each in its own wallpaper group (p4, p3, pgg, p6,
/// p2, cm, p31m, pg from the front), the tiles largest in front, each
/// layer's edges bent by its own seed and turned.
pub fn isohedral_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    const FRONT_TO_BACK: [&str; 8] = ["p4", "p3", "pgg", "p6", "p2", "cm", "p31m", "pg"];
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from(n - 1);
            #[expect(clippy::cast_possible_truncation, reason = "µm")]
            let size = (f64::from(diameter) * (0.08 + 0.05 * t)).round() as i32;
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("size", len(0))]
            } else {
                let group = FRONT_TO_BACK[usize::try_from(n - 1 - i).unwrap_or(0) % 8];
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("group", ParamValue::Text(group.to_owned())),
                    ("size", len(size.max(14_000))),
                    ("turn", ParamValue::Int(i64::from(i) * 23_000)),
                    ("wall", len(wood.wall)),
                ]
            };
            let mut b = (*band(100 + i, "isohedral", params)).clone();
            b.seed = 29 + u64::from(i) * 104_729;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// An **art deco sunburst stack** ([`crate::deco`]) `diameter` µm
/// across, `layers` deep (2–9): a plain backer, then sunbursts, more rays
/// toward the back and fewer, wider ones in front, the sun growing and the
/// tier ring moving out toward the front, each turned half a ray.
pub fn deco_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from(n - 1);
            let rays = 6 + 2 * i64::from(n - 1 - i);
            #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
            let (sun, tier) = (
                (140.0 + 160.0 * t).round() as i64,
                (520.0 + 160.0 * t).round() as i64,
            );
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("rays", ParamValue::Int(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("rays", ParamValue::Int(rays)),
                    ("sun", ParamValue::Int(sun)),
                    ("tier", ParamValue::Int(tier)),
                    ("turn", ParamValue::Int(i64::from(i) * 90_000 / rays)),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "deco", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **rose window stack** ([`crate::tracery`]) `diameter` µm across,
/// `layers` deep (2–9): a plain backer, then Gothic rose windows, fine at
/// the back (more lancets, a smaller central oculus) and coarse in front,
/// each turned half a lancet.
pub fn tracery_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            // Front 6 lancets, two more for each layer behind it.
            let lancets = 6 + 2 * i64::from(n - 1 - i);
            #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
            let centre = (180.0 + 140.0 * f64::from(i) / f64::from(n - 1)).round() as i64;
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("lancets", ParamValue::Int(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("lancets", ParamValue::Int(lancets)),
                    ("centre", ParamValue::Int(centre)),
                    ("turn", ParamValue::Int(i64::from(i) * 180_000 / lancets)),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "tracery", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **Celtic knot stack** ([`crate::knot`]) `diameter` µm across,
/// `layers` deep (2–9): a plain backer, then Turk's-head knots, their
/// inner edges reaching 25 % of the way to the centre at the back and 65 %
/// in front so each layer's open middle shows the knots behind, the lobes
/// growing by one a layer and each knot turned half a lobe.
pub fn knot_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = if n > 2 {
                f64::from(i.saturating_sub(1)) / f64::from(n - 2)
            } else {
                1.0
            };
            #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
            let inner = (250.0 + 400.0 * t).round() as i64;
            let lobes = 8 + i64::from(i);
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("lobes", ParamValue::Int(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("lobes", ParamValue::Int(lobes)),
                    ("inner", ParamValue::Int(inner)),
                    ("turn", ParamValue::Int(i64::from(i) * 180_000 / lobes)),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "knot", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// An **L-system wreath stack** ([`crate::lsystem`]) `diameter` µm
/// across, `layers` deep (2–9): a plain backer, then wreaths of `preset`
/// plants growing in from the rim, reaching deepest at the back and least
/// in front so each layer shows the one behind, each turned half a plant
/// against the one behind it.
pub fn lsystem_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    preset: crate::lsystem::Preset,
) -> Piece {
    let n = layers.clamp(2, 9);
    let copies = 6_u32;
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = if n > 2 {
                f64::from(i.saturating_sub(1)) / f64::from(n - 2)
            } else {
                1.0
            };
            #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
            let reach = (820.0 - 380.0 * t).round() as i64;
            let params = if i == 0 {
                vec![("rim", len(MANDALA_RIM)), ("copies", ParamValue::Int(0))]
            } else {
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("preset", ParamValue::Text(preset.name().to_owned())),
                    ("copies", ParamValue::Int(i64::from(copies))),
                    (
                        "turn",
                        ParamValue::Int(i64::from(i) * 180_000 / i64::from(copies)),
                    ),
                    ("reach", ParamValue::Int(reach)),
                    ("wall", len(wood.wall)),
                ]
            };
            (role, vec![band(100 + i, "lsystem", params)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **reaction–diffusion stack** ([`crate::reaction`]) `diameter` µm
/// across, `layers` deep (2–9): one grown pattern (`preset`), cut at a
/// level falling from the back (small holes) to the front (wide), so the
/// windows nest.
pub fn reaction_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    preset: crate::reaction::Preset,
) -> Piece {
    let n = layers.clamp(2, 9);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let t = f64::from(i) / f64::from((n - 1).max(1));
            #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
            let level = (320.0 - 200.0 * t).round() as i64;
            let mut b = (*band(
                100 + i,
                "reaction",
                vec![
                    ("rim", len(MANDALA_RIM)),
                    ("preset", ParamValue::Text(preset.name().to_owned())),
                    ("level", ParamValue::Int(level)),
                    ("wall", len(wood.wall)),
                ],
            ))
            .clone();
            b.seed = 11;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **quasicrystal stack** ([`crate::multigrid`]) `diameter` µm across,
/// `layers` deep (2–9): de Bruijn multigrids, fine at the back and coarse
/// in front, the families going 5, 7, 8, 12 as the layers come forward,
/// each symmetric about the centre.
pub fn multigrid_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let families = [5_u32, 7, 8, 12];
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            // 0 at the back, 1 at the front.
            let t = f64::from(i) / f64::from((n - 1).max(1));
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "an index, µm"
            )]
            let (k, spacing) = (
                ((t * 3.0).round() as usize).min(3),
                (f64::from(diameter) * (0.06 + 0.1 * t)).round() as i32,
            );
            (
                role,
                vec![band(
                    100 + i,
                    "multigrid",
                    vec![
                        ("rim", len(MANDALA_RIM)),
                        ("n", ParamValue::Int(i64::from(families[k]))),
                        ("spacing", len(spacing)),
                        ("wall", len(wood.wall)),
                    ],
                )],
            )
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A **maze stack** ([`crate::maze`]) `diameter` µm across, `layers` deep
/// (2–9): a plain backer, then theta mazes coarse in front of fine (the
/// front with the fewest rings), each carved from its own seed.
pub fn maze_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let n = layers.clamp(2, 9);
    let rim = MANDALA_RIM;
    let centre = (diameter * 6 / 100).max(6_000);
    // The most rings that keep a passage and a wall in each, a little over.
    let room = diameter / 2 - rim - centre;
    let ring_min = wood.wall * 3 / 2 + wood.min_gap + 1_000;
    let most = u32::try_from((room / ring_min.max(1)).max(2)).unwrap_or(2);
    let plans: Vec<LayerPlan> = (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            // Back to front: the finest maze first, the coarsest in front.
            let rings = if i == 0 {
                0
            } else {
                let t = f64::from(i - 1) / f64::from((n - 2).max(1));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a few rings"
                )]
                let r = (f64::from(most) - t * f64::from(most) * 0.55)
                    .round()
                    .max(2.0) as u32;
                r
            };
            let mut b = (*band(
                100 + i,
                "maze",
                vec![
                    ("rim", len(rim)),
                    ("rings", ParamValue::Int(i64::from(rings))),
                    ("centre", len(centre)),
                    ("wall", len(wood.wall)),
                ],
            ))
            .clone();
            b.seed = 1 + u64::from(i) * 7_919;
            (role, vec![Arc::new(b)])
        })
        .collect();
    piece_from(plans, diameter, gap)
}

/// A landscape scene's choices ([`landscape_piece`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    /// Straight-sided ridges.
    pub faceted: bool,
    /// A sun (or moon) cut through the sky at the focal point, setting
    /// behind the farthest ridge.
    pub sun: bool,
    /// Pines on the nearest ridges, in odd groups.
    pub trees: bool,
    /// The skylines' and trees' seed.
    pub seed: u64,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            faceted: false,
            sun: true,
            trees: true,
            seed: 1,
        }
    }
}

/// A **landscape scene** ([`crate::landscape`]) `w` × `h` µm (a circle
/// `w` across when `h` is 0), `layers` deep (2–9: a plain sky at the back,
/// ridges in front, the nearest lowest), spaced `gap` µm, seeded `seed`;
/// made as `scene` says.
pub fn landscape_piece(layers: u32, w: i32, h: i32, gap: i32, wood: Wood, scene: Scene) -> Piece {
    let Scene {
        faceted,
        sun,
        trees,
        seed,
    } = scene;
    let n = layers.clamp(2, 9);
    let rim = MANDALA_RIM;
    let height = if h > 0 { h } else { w } - 2 * rim;
    let mut plan = crate::landscape::plan(n, height, rim, wood.wall, faceted, seed);
    if !trees {
        for s in plan.iter_mut().flatten() {
            s.trees = 0;
            s.cabin = 0;
        }
    }
    let plans: Vec<LayerPlan> = plan
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let i = u32::try_from(i).unwrap_or(0);
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let b = match s {
                None => {
                    let mut params = vec![
                        ("backdrop", ParamValue::Int(1)),
                        ("rim", len(rim)),
                        ("wall", len(wood.wall)),
                    ];
                    if trees {
                        // Birds, if the scene has life in it: 3 or 5.
                        params.extend([
                            ("birds", ParamValue::Int(if seed % 2 == 0 { 3 } else { 5 })),
                            ("bird", len(height * 12 / 100)),
                        ]);
                    }
                    if sun {
                        // On the focal point, a third of the way down, so
                        // the farthest ridge's dip half hides it.
                        let focal = plan.iter().flatten().next().map_or(500, |s| s.focal);
                        params.extend([
                            ("sun", len(height * 9 / 100)),
                            ("sun_x", ParamValue::Int(i64::from(focal))),
                            ("sun_y", ParamValue::Int(330)),
                        ]);
                    }
                    band_seeded(100 + i, "landscape", params, seed)
                }
                Some(s) => {
                    let mut b = (*band(
                        100 + i,
                        "landscape",
                        vec![
                            ("rim", len(s.rim)),
                            ("horizon", ParamValue::Int(i64::from(s.horizon))),
                            ("amp", len(s.amp)),
                            ("hills", ParamValue::Int(i64::from(s.hills))),
                            ("octaves", ParamValue::Int(i64::from(s.octaves))),
                            ("lean", ParamValue::Int(i64::from(s.lean))),
                            ("focal", ParamValue::Int(i64::from(s.focal))),
                            ("dip", len(s.dip)),
                            ("faceted", ParamValue::Int(i64::from(s.faceted))),
                            ("ridged", ParamValue::Int(i64::from(s.ridged))),
                            ("trees", ParamValue::Int(i64::from(s.trees))),
                            ("tree", len(s.tree)),
                            ("cabin", len(s.cabin)),
                            ("wall", len(s.wall)),
                        ],
                    ))
                    .clone();
                    b.seed = s.seed;
                    Arc::new(b)
                }
            };
            (role, vec![b])
        })
        .collect();
    let mut p = piece_from(plans, w, gap);
    if h > 0 {
        let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO);
        p.outline = Outline::RoundedRect {
            w: um(w),
            h: um(h),
            r: um(6_000),
        };
        without_hang_holes(&mut p);
    }
    p
}

fn piece_from(plan: Vec<LayerPlan>, diameter: i32, gap: i32) -> Piece {
    let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO);
    let mut piece = Piece {
        form: Form::ShadowBox,
        assembly: Assembly::Spaced { gap: um(gap) },
        gaps: Vec::new(),
        outline: Outline::Circle {
            diameter: um(diameter),
        },
        layers: plan
            .into_iter()
            .enumerate()
            .map(|(i, (role, bands))| {
                Arc::new(Layer {
                    id: LayerId::new(u32::try_from(i + 1).unwrap_or(0)),
                    role,
                    bands,
                })
            })
            .collect(),
        make: MakeOptions::default(),
        locks: std::collections::BTreeSet::new(),
        next_id: 200,
    };
    with_hang_holes(&mut piece);
    piece
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::{Ctx, holes};
    use ll_model::project::Outline;

    #[test]
    fn chladni_layers_go_coarse_to_fine_and_ripples_nest() {
        let int = |b: &Band, k: &str| match b.params.get(&ParamKey(k.into())) {
            Some(ParamValue::Int(v)) => *v,
            _ => -1,
        };
        let plan = chladni_mandala(5, Wood::PLY, 10);
        assert_eq!(plan.len(), 5);
        // The front carries the series' first (coarsest) mode.
        let front = &plan[4].1[0];
        assert_eq!(
            (int(front, "n"), int(front, "m"), int(front, "turn")),
            (1, 4, 0)
        );
        assert_eq!(int(&plan[0].1[0], "turn"), 80_000);
        let ripple = ripple_mandala(4, Wood::PLY, 10, 6);
        let levels: Vec<i64> = ripple.iter().map(|(_, b)| int(&b[0], "level")).collect();
        assert_eq!(levels, vec![600, 400, 200, 0]);
        // The holes nest: each layer's inside the one in front.
        let outline = Outline::Circle {
            diameter: Um::new_checked(200_000).unwrap(),
        };
        let ctx = Ctx {
            min_gap: 2_500,
            tol: 10,
            cover: None,
            grain: crate::family::Grain::PLY,
        };
        let holes: Vec<Vec<ll_core::ops::Shape>> = ripple
            .iter()
            .map(|(_, b)| holes(&b[0], &outline, &ctx).unwrap().shapes)
            .collect();
        for w in holes.windows(2) {
            let out = ll_core::ops::boolean(&w[0], &w[1], ll_core::ops::Bool::Difference).unwrap();
            let a = ll_core::ops::total_area2(&w[0]) / 2;
            assert!(
                ll_core::ops::total_area2(&out) / 2 < a / 50,
                "a deeper layer's holes reach past the ones in front"
            );
        }
    }

    #[test]
    fn a_julia_tunnel_steps_down_to_the_set() {
        let text = |b: &Band, k: &str| match b.params.get(&ParamKey(k.into())) {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let level = |b: &Band| match b.params.get(&ParamKey("level".into())) {
            Some(ParamValue::Int(v)) => *v,
            _ => -1,
        };
        let plan = julia_mandala(6, 200_000, Wood::PLY, 10, "rabbit").unwrap();
        assert_eq!(plan.len(), 6);
        assert_eq!(text(&plan[0].1[0], "form"), "set");
        // Windows grow toward the front.
        let levels: Vec<i64> = plan[1..].iter().map(|(_, b)| level(&b[0])).collect();
        assert!(levels.windows(2).all(|w| w[0] < w[1]), "{levels:?}");
        let outline = Outline::Circle {
            diameter: Um::new_checked(200_000).unwrap(),
        };
        let ctx = Ctx {
            min_gap: 2_500,
            tol: 10,
            cover: None,
            grain: crate::family::Grain::PLY,
        };
        let area =
            |b: &Band| ll_core::ops::total_area2(&holes(b, &outline, &ctx).unwrap().shapes) / 2;
        let areas: Vec<i64> = plan.iter().map(|(_, b)| area(&b[0])).collect();
        assert!(areas[0] > 0, "the rabbit's components open");
        assert!(areas[1..].windows(2).all(|w| w[0] < w[1]), "{areas:?}");
        // Two layers: the set's outline over its components.
        let two = julia_mandala(2, 200_000, Wood::PLY, 10, "rabbit").unwrap();
        assert_eq!(level(&two[1].1[0]), levels[0]);
        assert!(julia_mandala(5, 200_000, Wood::PLY, 10, "0.285,0.01").is_none());
    }

    #[test]
    fn aligned_layers_share_straight_spokes() {
        let plan = aligned_mandala(7, 260_000, Wood::PLY, 10);
        let int = |b: &Band, k: &str| match b.params.get(&ParamKey(k.into())) {
            Some(ParamValue::Int(v)) => *v,
            _ => -1,
        };
        let spokes: Vec<i64> = plan.iter().map(|(_, b)| int(&b[0], "spokes")).collect();
        let shared = *spokes.iter().min().unwrap();
        assert!(shared >= 8);
        assert!(spokes.iter().all(|s| s % shared == 0), "{spokes:?}");
        assert!(plan.iter().all(|(_, b)| int(&b[0], "twist") == 0));
        let outline = Outline::Circle {
            diameter: Um::new_checked(260_000).unwrap(),
        };
        let ctx = Ctx {
            min_gap: 2_500,
            tol: 50,
            cover: None,
            grain: crate::family::Grain::PLY,
        };
        for (_, bands) in &plan {
            assert!(!holes(&bands[0], &outline, &ctx).unwrap().shapes.is_empty());
        }
    }

    #[test]
    fn walls_follow_the_wood() {
        assert_eq!(
            Wood::of(2_000, 2_500, 1_000).wall,
            2_500,
            "ply keeps 2.5 mm"
        );
        assert_eq!(
            Wood::of(2_200, 2_500, 1_500).wall,
            3_500,
            "walnut: 2.2 × 1.5 + 0.2"
        );
        assert_eq!(
            Wood::of(2_500, 2_800, 1_800).wall,
            4_700,
            "oak: 2.5 × 1.8 + 0.2"
        );
    }

    #[test]
    fn a_seven_layer_260mm_mandala_has_a_flower_back_and_growing_windows() {
        let plan = spaced_mandala(7, 260_000, Wood::PLY, 10);
        assert_eq!(plan.len(), 7);
        assert_eq!(plan[0].0, LayerRole::Back);
        assert_eq!(plan[6].0, LayerRole::Front);
        assert_eq!(plan[0].1[0].family, "flower");
        let windows: Vec<i64> = plan[1..]
            .iter()
            .map(
                |(_, b)| match b[0].params.get(&ParamKey("centre_hole".into())) {
                    Some(ParamValue::Len(v)) => i64::from(v.get()),
                    _ => 0,
                },
            )
            .collect();
        assert!(windows.windows(2).all(|w| w[0] < w[1]), "{windows:?}");
        // Every layer's bands generate.
        let outline = Outline::Circle {
            diameter: Um::new_checked(260_000).unwrap(),
        };
        let ctx = Ctx {
            min_gap: 2_500,
            tol: 50,
            cover: None,
            grain: crate::family::Grain::PLY,
        };
        for (_, bands) in &plan {
            for b in bands {
                let h = holes(b, &outline, &ctx).unwrap();
                assert!(!h.shapes.is_empty(), "{} made no holes", b.family);
            }
        }
    }
}
