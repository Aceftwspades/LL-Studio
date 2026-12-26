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

use crate::choice::{self, Choice, Chosen};
use crate::family::scaled;
use crate::flower::FlowerSpec;
use crate::lace::round;
use crate::landscape::Growth;
use crate::room::Room;
use ll_model::ids::{BandId, LayerId};
use ll_model::project::{
    Assembly, Band, Form, Layer, LayerRole, MakeOptions, Outline, ParamKey, ParamValue, Piece,
};
use ll_model::recipe::Choices;
use ll_model::units::Um;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Rim width shared by every mandala layer, µm.
pub const MANDALA_RIM: i32 = 18_000;
/// Wall between cells, µm.
pub const MANDALA_WALL: i32 = 2_500;
/// Solid ring around each layer's window, µm.
const HUB_RING: i32 = 6_000;

/// The first band's id.
const FIRST_BAND: u32 = 100;

fn len(v: i32) -> ParamValue {
    ParamValue::Len(Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO))
}

fn int(v: impl Into<i64>) -> ParamValue {
    ParamValue::Int(v.into())
}

fn text(v: &str) -> ParamValue {
    ParamValue::Text(v.to_owned())
}

/// `v` thousandths of `of`.
fn part(of: i32, v: i32) -> i32 {
    i32::try_from(i64::from(of) * i64::from(v) / 1_000).unwrap_or(of)
}

fn band(
    id: u32,
    family: &str,
    settings: impl IntoIterator<Item = (&'static str, ParamValue)>,
    seed: u64,
) -> Arc<Band> {
    Arc::new(Band {
        id: BandId::new(id),
        family: family.to_owned(),
        params: settings
            .into_iter()
            .map(|(k, v)| (ParamKey(k.to_owned()), v))
            .collect::<BTreeMap<_, _>>(),
        seed,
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

/// The one band a layer is cut from: its pattern family, its settings and
/// its seed.
type Cut = (&'static str, Vec<(&'static str, ParamValue)>, u64);

/// `n` layers, the back one first, each cut from the band `of` gives it.
fn stack(n: u32, of: impl Fn(u32) -> Cut) -> Vec<LayerPlan> {
    (0..n)
        .map(|i| {
            let role = if i == 0 {
                LayerRole::Back
            } else if i + 1 == n {
                LayerRole::Front
            } else {
                LayerRole::Body
            };
            let (family, settings, seed) = of(i);
            (role, vec![band(FIRST_BAND + i, family, settings, seed)])
        })
        .collect()
}

/// How far forward layer `i` of `n` is: 0 at the back, 1 at the front.
fn up(i: u32, n: u32) -> f64 {
    f64::from(i) / f64::from((n - 1).max(1))
}

/// The same among those in front of the back layer: 0 just over it, 1 at
/// the front (and for the only one).
fn forward(i: u32, n: u32) -> f64 {
    if n > 2 {
        f64::from(i.saturating_sub(1)) / f64::from(n - 2)
    } else {
        1.0
    }
}

/// How wide a layer's window is, as a share of the pattern's radius: as
/// chosen on the deepest layer that has one (`t` 0), and in front (`t` 1)
/// `grow` more than the style's own, whatever was chosen. In steps as wide as
/// one another a deep layer would show less than those in front, its ring
/// being smaller; so they get wider the deeper they are, halfway to where the
/// rings are of a size.
fn opening(pick: Chosen<'_>, window: &Choice, grow: f64, t: f64) -> f64 {
    let (deep, front) = (pick.share(window), Chosen::OWN.share(window) + grow);
    let wide = deep + (front - deep) * t;
    let of_a_size = libm::sqrt(deep * deep + (front * front - deep * deep) * t);
    f64::midpoint(wide, of_a_size)
}

fn rim() -> (&'static str, ParamValue) {
    ("rim", len(MANDALA_RIM))
}

fn wall(wood: Wood) -> (&'static str, ParamValue) {
    ("wall", len(wood.wall))
}

fn hang() -> (&'static str, ParamValue) {
    ("hang_hole", len(HANG_HOLE))
}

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

/// A plain layer, whole but for its hang hole: what the others are seen
/// against.
fn plain() -> Cut {
    ("solid", vec![rim(), hang()], 0)
}

/// What the mandalas have at the very back: the style's own is the densest
/// Flower of Life whose petals still open, or if none does (thick hardwood
/// walls on a small piece), a web round a small hub.
fn back(d: i32, wood: Wood, name: &str) -> Cut {
    let inner = d / 2 - MANDALA_RIM;
    let cells = |family, share: f64, least: i32, more: Vec<(&'static str, ParamValue)>| {
        let size = round(f64::from(d) * share).max(least);
        let key = if family == "islamic" { "edge" } else { "cell" };
        let mut s = vec![rim(), wall(wood), hang(), (key, len(size))];
        s.extend(more);
        (family, s, 0)
    };
    match name {
        "stars" => cells("islamic", 0.075, 9_000, vec![("tiling", text("octagon"))]),
        "sunflower" => cells("sunflower", 0.05, 8_000 + wood.wall, vec![]),
        "rosette" => {
            let motifs = if inner < 60_000 {
                "petals,scallop"
            } else {
                "petals,zigzag,scallop"
            };
            let s = vec![rim(), wall(wood), hang(), ("motifs", text(motifs))];
            ("rosette", s, 0)
        }
        "hemp" => {
            let edge = part(
                crate::kumiko::Pattern::Asanoha.default_edge(),
                wood.wall.max(MANDALA_WALL) * 1_000 / MANDALA_WALL,
            );
            let edge = edge.min(d);
            let s = vec![rim(), wall(wood), hang(), ("edge", len(edge))];
            ("kumiko", s, 0)
        }
        "circles" => ("apollonian", vec![rim(), wall(wood), hang()], 0),
        "plain" => plain(),
        _ => match flower_generations(d, MANDALA_RIM, wood.wall, wood.min_gap) {
            Some(g) => {
                let s = vec![("generations", int(g)), rim(), wall(wood), hang()];
                ("flower", s, 0)
            }
            None => {
                let hub = inner / 5;
                let spokes = round(
                    2.0 * core::f64::consts::PI * f64::from(hub)
                        / (9_000.0 + 2.0 * f64::from(wood.wall)),
                )
                .clamp(6, 48);
                let s = vec![
                    rim(),
                    ("hub", len(hub)),
                    ("centre_hole", len(0)),
                    ("spokes", int(spokes)),
                    ("rings", int(((inner - hub) / 25_000).clamp(1, 3))),
                    ("twist", int(0)),
                    wall(wood),
                    hang(),
                ];
                ("web", s, 0)
            }
        },
    }
}

/// A **spaced mandala** of `layers` (2–9) layers on a round piece of
/// `d` µm: a back, then twisted webs round windows that grow toward the
/// front, 25 % → 75 % of the inner radius.
pub(crate) fn lace(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    let one_way = pick.name(&choice::LACE_WAY) == "one";
    stack(n, |i| {
        if i == 0 {
            return back(d, wood, &pick.name(&choice::BACK));
        }
        let share = opening(pick, &choice::LACE_WINDOW, 0.5, forward(i, n));
        let window = round(f64::from(inner) * share);
        let hub = window + HUB_RING;
        let annulus = inner - hub;
        // About 9 mm of hub circumference per spoke: cells stay cuttable.
        let cell = f64::from(pick.number(&choice::LACE_CELL));
        let spokes = round(2.0 * core::f64::consts::PI * f64::from(hub) / cell).clamp(8, 96);
        let rings = (annulus / pick.number(&choice::LACE_RINGS)).clamp(0, 6);
        let sign = if i % 2 == 0 || one_way { 1 } else { -1 };
        // Twist skews the cells by atan(r·Δθ/Δr); keep the skew ≤ 40° so they
        // stay wide enough to open: Δθ ≤ tan 40° · annulus / r_mid.
        let r_mid = f64::from(hub + inner) / 2.0;
        let max_deg = (0.839 * f64::from(annulus) / r_mid).to_degrees();
        let want = 20.0 + 6.0 * f64::from(i);
        let lean = want.min(max_deg) * 1000.0 * pick.share(&choice::LACE_TWIST);
        let s = vec![
            rim(),
            ("hub", len(hub)),
            ("centre_hole", len(2 * window)),
            ("spokes", int(spokes)),
            ("rings", int(rings)),
            ("twist", int(sign * round(lean))),
            wall(wood),
            hang(),
        ];
        ("web", s, 0)
    })
}

/// A spaced **vortex**: a back, then frames whose polygon windows grow
/// toward the front (35 % → 90 % of the inner radius), each turned a step
/// further than the one in front of it, so the windows spiral into the
/// piece.
pub(crate) fn vortex(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    stack(n, |i| {
        if i == 0 {
            return back(d, wood, &pick.name(&choice::BACK));
        }
        let share = opening(pick, &choice::VORTEX_WINDOW, 0.55, forward(i, n));
        // Rotation counts down toward the front, so the back turns furthest.
        let turns = i32::try_from(n - 1 - i).unwrap_or(0);
        let s = vec![
            ("sides", int(pick.number(&choice::VORTEX_SIDES))),
            // 5 mm is the least a window can be.
            ("window", len(round(f64::from(inner) * share).max(5_000))),
            ("rotation", int(pick.number(&choice::VORTEX_STEP) * turns)),
            rim(),
            hang(),
        ];
        ("vortex", s, 0)
    })
}

/// Wall of the aligned mandala's webs, µm: a shared spoke leaves a 2.5 mm
/// glue line after the 1.75 mm squeeze on each side.
pub const ALIGNED_WALL: i32 = 6_000;

/// An **aligned** mandala, made for gluing (works spaced too): every layer is
/// a web with straight spokes, and one set of spokes is shared by all layers
/// (odd layers add one between each pair), so each layer has glue lines
/// across its whole face, not only at the rim. Windows grow toward the front
/// as in [`lace`]; the back has no window.
pub(crate) fn aligned(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    // Shared spokes about every 30 mm at the rim circle (reach 35 mm).
    let shared =
        round(f64::from(inner) / 9_500.0 * pick.share(&choice::ALIGNED_SPOKES)).clamp(8, 24);
    stack(n, |i| {
        let window = if i == 0 {
            0
        } else {
            let share = opening(pick, &choice::ALIGNED_WINDOW, 0.5, forward(i, n));
            round(f64::from(inner) * share)
        };
        let hub = if i == 0 { inner / 6 } else { window + HUB_RING };
        let rings = ((inner - hub) / pick.number(&choice::ALIGNED_RINGS)).clamp(0, 5);
        let s = vec![
            rim(),
            ("hub", len(hub)),
            ("centre_hole", len(2 * window)),
            ("spokes", int(if i % 2 == 0 { shared * 2 } else { shared })),
            ("rings", int(rings)),
            ("twist", int(0)),
            ("wall", len(ALIGNED_WALL.max(wood.wall))),
            ("corner", len(2_000)),
            hang(),
        ];
        ("web", s, 0)
    })
}

/// A **rosette** mandala (PLAN §3.2 composer): a back, then banded rosettes
/// around windows that grow toward the front. Each layer's bands follow the
/// proportion rules (geometric heights, folds doubling outward); the motifs
/// rotate through petals, zigzag, scallop and spokes from layer to layer,
/// and each layer turns half a wedge (π/n) from its neighbour so the petals
/// interleave.
pub(crate) fn rosette(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    banded(layers, d, wood, pick, &choice::ROSETTE_MOTIFS)
}

/// A **guilloché** mandala (PLAN §4, M3a): the rosette mandala's layers
/// with crossing curve bands, the motifs rotating through wave, lattice,
/// loops, braid and spiral from layer to layer.
pub(crate) fn guilloche(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    banded(layers, d, wood, pick, &choice::GUILLOCHE_MOTIFS)
}

/// A back, then banded rosettes around growing windows, the motifs taken in
/// turn from what `motifs` says.
fn banded(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>, motifs: &Choice) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    let order = pick.name(motifs);
    let order: Vec<&str> = order.split(',').collect();
    let folds = pick.number(&choice::FOLDS);
    let half_wedge = if pick.name(&choice::OFFSET) == "line" {
        0
    } else {
        180_000 / folds
    };
    stack(n, |i| {
        if i == 0 {
            return back(d, wood, &pick.name(&choice::BACK));
        }
        let share = opening(pick, &choice::BANDED_WINDOW, 0.5, forward(i, n));
        let window = round(f64::from(inner) * share);
        let hub = window + HUB_RING;
        let bands = usize::try_from(((inner - hub) / 24_000).clamp(1, 3)).unwrap_or(1);
        let k = usize::try_from(i).unwrap_or(0);
        let motifs: Vec<&str> = (0..bands).map(|b| order[(k + b) % order.len()]).collect();
        let phase = half_wedge * i32::try_from(i % 2).unwrap_or(0);
        let s = vec![
            rim(),
            ("hub", len(hub)),
            ("centre_hole", len(2 * window)),
            ("motifs", text(&motifs.join(","))),
            ("folds", int(folds)),
            ("phase", int(phase)),
            wall(wood),
            hang(),
        ];
        ("rosette", s, 0)
    })
}

/// An **Islamic star** mandala (PLAN §4, M2b): a back, then Hankin star
/// lace around windows that grow toward the front, the tiling changing layer
/// to layer (octagon stars, hexagon stars, square stars, Cairo pentagons).
pub(crate) fn islamic(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    let tilings = pick.name(&choice::STARS);
    let tilings: Vec<&str> = tilings.split(',').collect();
    let sharper = pick.number(&choice::STAR_ANGLE);
    stack(n, |i| {
        if i == 0 {
            return back(d, wood, &pick.name(&choice::BACK));
        }
        let t = forward(i, n);
        let share = opening(pick, &choice::STAR_WINDOW, 0.5, t);
        let window = round(f64::from(inner) * share);
        let name = tilings[usize::try_from(i - 1).unwrap_or(0) % tilings.len()];
        let tiling = crate::islamic::Tiling::parse(name);
        // Smaller stars toward the back (finer detail deeper in). The
        // style's own tilings share one edge; the others have theirs, for
        // stars of a similar size.
        let own = pick.is_own(&choice::STARS);
        let tenths = tiling
            .filter(|_| !own)
            .map_or(10, crate::islamic::Tiling::edge_tenths);
        let edge = f64::from(d) * (0.07 + 0.03 * t) * pick.share(&choice::STAR_SIZE);
        let edge = round(edge * f64::from(tenths) / 10.0).max(9_000 * tenths / 10);
        let mut s = vec![
            ("tiling", text(name)),
            rim(),
            ("edge", len(edge)),
            ("centre_hole", len(2 * window)),
            wall(wood),
            hang(),
        ];
        if let Some(t) = tiling.filter(|_| sharper != 0) {
            s.push((
                "angle",
                int((t.classic_mdeg() + sharper).clamp(10_000, 85_000)),
            ));
        }
        ("islamic", s, 0)
    })
}

/// A **Voronoi** mandala (PLAN §4, M2b): a back, then organic Voronoi lace
/// around windows that grow toward the front, each layer with its own seed,
/// the cells finer toward the front.
pub(crate) fn voronoi(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    cellular(layers, d, wood, pick, |i, s| {
        ("voronoi", s, pick.seed(i, u64::from(i)))
    })
}

/// A **sunflower** mandala (PLAN §4's phyllotaxis, M3a): the Voronoi
/// mandala's windows and cells, on a sunflower's spiral, each layer's
/// spiral turned a golden angle on from the one behind it so they never
/// line up.
pub(crate) fn sunflower(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let step = if pick.is_own(&choice::SUNFLOWER_TURN) {
        137_507.764
    } else {
        f64::from(pick.number(&choice::SUNFLOWER_TURN))
    };
    cellular(layers, d, wood, pick, |i, mut s| {
        // In millidegrees, kept within a turn.
        #[expect(clippy::cast_possible_truncation, reason = "within a turn")]
        let turn = libm::fmod(f64::from(i) * step, 360_000.0) as i64;
        s.push(("turn", int(turn)));
        ("sunflower", s, 0)
    })
}

/// A back, then cells round windows that grow toward the front, finer
/// toward the front, `of` giving each layer its family.
fn cellular(
    layers: u32,
    d: i32,
    wood: Wood,
    pick: Chosen<'_>,
    of: impl Fn(u32, Vec<(&'static str, ParamValue)>) -> Cut,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    stack(n, |i| {
        if i == 0 {
            return back(d, wood, &pick.name(&choice::BACK));
        }
        let t = forward(i, n);
        let window = round(f64::from(inner) * opening(pick, &choice::VORONOI_WINDOW, 0.5, t));
        let cell = f64::from(d) * (0.075 - 0.03 * t) * pick.share(&choice::VORONOI_CELLS);
        let s = vec![
            rim(),
            ("cell", len(round(cell).max(8_000 + wood.wall))),
            ("centre_hole", len(2 * window)),
            wall(wood),
            hang(),
        ];
        of(i, s)
    })
}

/// An **Apollonian** mandala (PLAN §4 circle packings, M3a): a disc
/// gasket at the back, filled down to the smallest hole; then packings
/// round windows that grow toward the front, each a Steiner chain filled a
/// generation less deeply than the layer behind, and each turned a little
/// from it so no two chains line up.
pub(crate) fn apollonian(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let inner = d / 2 - MANDALA_RIM;
    // The front has room for a ring of circles round its window, on the
    // smallest rectangle too.
    let room = f64::from(inner - HUB_RING - wood.wall - 4_000) / f64::from(inner);
    let grow = (room - Chosen::OWN.share(&choice::PACKING_WINDOW)).min(0.5);
    stack(n, |i| {
        let mut s = vec![rim(), wall(wood), hang()];
        if i == 0 {
            if !pick.is_own(&choice::PACKING_BACK) {
                return back(d, wood, &pick.name(&choice::PACKING_BACK));
            }
            if !pick.is_own(&choice::PACKING_CIRCLES) {
                s.push(("circles", int(pick.number(&choice::PACKING_CIRCLES))));
            }
        } else {
            let share = opening(pick, &choice::PACKING_WINDOW, grow, forward(i, n));
            let turn = i64::from(i) * i64::from(pick.number(&choice::PACKING_TURN));
            s.extend([
                ("centre_hole", len(2 * round(f64::from(inner) * share))),
                ("hub", len(HUB_RING)),
                ("depth", int(2 + n - 1 - i)),
                ("turn", int(turn % 360_000)),
            ]);
        }
        ("apollonian", s, 0)
    })
}

/// A **kumiko** piece (PLAN §4, M3a): the front layer the whole pattern,
/// frame and infill in one connected sheet; every layer behind it the frame
/// alone (the triangle, hexagon or square grid), lined up with the front's,
/// so glued the frame stands deeper than the infill as real kumiko's does.
/// The lattice edge grows with the wall past 2.5 mm, so the smallest cells
/// still open; bigger ones by choice are no bigger than the window.
pub(crate) fn kumiko(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let pattern = crate::kumiko::Pattern::parse(&pick.name(&choice::KUMIKO))
        .unwrap_or(crate::kumiko::Pattern::Asanoha);
    let edge =
        i32::try_from(i64::from(pattern.default_edge()) * i64::from(wood.wall.max(2_500)) / 2_500)
            .unwrap_or(i32::MAX);
    let most = edge.max(d - 2 * MANDALA_RIM).min(d);
    let edge = part(edge, pick.number(&choice::KUMIKO_CELLS)).min(most);
    stack(n, |i| {
        let s = vec![
            ("pattern", text(pattern.name())),
            ("edge", len(edge)),
            ("frame", int(i + 1 < n)),
            rim(),
            wall(wood),
            hang(),
        ];
        ("kumiko", s, 0)
    })
}

/// A **moiré** stack (PLAN §3.2's pitch/rotation offset, §4's moiré
/// stacks, M3a): 2–4 layers, each the same grating across the whole window,
/// offset from the one behind so each pair beats into broad fringes that
/// sweep as you move: `lines` turned 4° per layer (5.5 mm bars and slots
/// beat at 79 mm), `rings` centred a pitch and a half apart (hyperbolic
/// fringes), `spokes` three more per layer (three lobes). Bars are the
/// wood's wall, slots 3 mm or half a millimetre over the minimum gap.
pub(crate) fn moire(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    use crate::moire::Form;
    /// The fewest spokes a layer has.
    const FEWEST: i64 = 8;
    let n = layers.clamp(2, 4);
    let form = Form::parse(&pick.name(&choice::MOIRE)).unwrap_or(Form::Lines);
    // Waves need wider slots to swing in: 5 mm, or 2.5 mm over the gap.
    let slot = if form == Form::Waves {
        (wood.min_gap + 2_500).max(5_000)
    } else {
        (wood.min_gap + 500).max(3_000)
    };
    let wider = pick.number(&choice::MOIRE_PITCH);
    let (bar, pitch) = (part(wood.wall, wider), part(wood.wall + slot, wider));
    let turn = match form {
        Form::Lines => i64::from(pick.number(&choice::MOIRE_TURN)),
        Form::Waves => 0,
        Form::Rings | Form::Spokes => 4_000,
    };
    let lobes = if form == Form::Spokes {
        i64::from(pick.number(&choice::MOIRE_LOBES))
    } else {
        3
    };
    // The front has about as many however many more it has than the back.
    // The middle's solid where they'd be too close: half the radius at
    // most, with fewer lobes on a piece too small for all of them.
    let steps = i64::from(n - 1);
    let half = f64::from(d / 2 - MANDALA_RIM) * core::f64::consts::PI;
    let most = i64::from(round(half / f64::from(bar + 3_000)));
    let lobes = lobes.min((most - FEWEST) / steps).max(1);
    let spokes = i64::from(60_000 / wider) - (lobes - 3).max(0) * steps;
    let spokes = spokes.min(most - lobes * steps).max(FEWEST);
    // Never so far apart that a layer's rings leave the piece.
    let apart = (pitch * 3 / 4).min(d / 4 / i32::try_from(steps).unwrap_or(1));
    stack(n, |i| {
        let k = i64::from(i);
        // Ring centres a pitch and a half apart, waves a quarter wavelength
        // (15 mm) on per layer, not turned; both symmetric about the
        // piece's centre.
        let off = 2 * k - i64::from(n - 1);
        let shift = off
            * if form == Form::Waves {
                7_500
            } else {
                i64::from(apart)
            };
        let s = vec![
            ("form", text(form.name())),
            ("pitch", len(pitch)),
            ("wall", len(bar)),
            ("angle", int(turn * k)),
            ("shift", len(i32::try_from(shift.abs()).unwrap_or(0))),
            ("shift_left", int(shift < 0)),
            ("spokes", int(spokes + lobes * k)),
            rim(),
            hang(),
        ];
        ("moire", s, 0)
    })
}

/// A **fractal** piece (PLAN §4, M3a): the same Sierpinski carpet or
/// triangle on every layer over a plain back, the front as fine as the wood
/// allows and each layer behind it coarser. So the front's smallest holes are
/// one layer deep, the next larger ones two, and the one in the middle goes
/// all the way down, every hole a little smaller on each layer back: steps
/// you look down into. How deep each layer goes and how wide its step is
/// leaves each about as much to show as the next ([`crate::fractal::steps`]).
pub(crate) fn fractal(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    use crate::fractal::{FractalSpec, Kind};
    let n = layers.clamp(2, 6);
    let kind = Kind::parse(&pick.name(&choice::FRACTAL)).unwrap_or(Kind::Carpet);
    let spec = FractalSpec {
        diameter: d,
        rim: MANDALA_RIM,
        kind,
        wall: wood.wall,
        ..FractalSpec::carpet_260()
    };
    let first = pick.number(&choice::FRACTAL_STEP);
    let mut steps = crate::fractal::steps(&spec, n - 1, first, wood.min_gap);
    // Back to front.
    steps.reverse();
    stack(n, |i| {
        if i == 0 {
            return plain();
        }
        let at = usize::try_from(i - 1).unwrap_or(0);
        let (depth, inset) = steps.get(at).map_or((1, 0), |s| (s.depth, s.inset));
        let mut s = vec![
            ("kind", text(kind.name())),
            ("depth", int(depth)),
            ("inset", len(inset)),
            rim(),
            wall(wood),
            hang(),
        ];
        if !pick.is_own(&choice::FRACTAL_TURN) {
            s.push(("turn", int(pick.number(&choice::FRACTAL_TURN))));
        }
        ("fractal", s, 0)
    })
}

/// An **op-art** piece (PLAN §4's domain-warp operator, M3a, after
/// Vasarely's *Vega*): two layers, each the same checkerboard swollen by a
/// bulge, the front opening the even squares and the back the odd. From the
/// front it reads as one checkerboard bulging toward you, half its squares
/// recessed by the spacer gap: stain the layers apart for the full effect.
pub(crate) fn opart(d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let base = crate::opart::CheckerSpec::vega_260();
    let (squares, bulge, width) = (
        pick.number(&choice::SQUARES),
        pick.number(&choice::BULGE),
        pick.number(&choice::BULGE_WIDTH),
    );
    stack(2, |i| {
        let mut s = vec![("parity", int(1 - i64::from(i))), rim(), wall(wood), hang()];
        if squares != 1_000 {
            let own = scaled(base.pitch, d, 260_000).max(10_000);
            s.push(("pitch", len(part(own, squares).max(8_000))));
        }
        if bulge != 1_000 {
            s.push(("bulge", int(part(base.bulge_milli, bulge))));
        }
        if width != 1_000 {
            let own = scaled(base.sigma, d, 260_000);
            s.push(("sigma", len(part(own, width).max(5_000))));
        }
        ("checker", s, 0)
    })
}

/// How far a Doyle spiral turns from the front layer to the one over the
/// back, millidegrees, for each hundredth its bowls close by: a bowl leans
/// a little, the way the spiral winds. Past 3.5° in all, the smallest bowls'
/// steps would go under the ones above them (a step is 0.6·(r − half a
/// wall) in all, the lean the bowl's distance from the middle times the
/// angle, and r is 0.17 of that).
const DOYLE_LEAN: f64 = 50.0;

/// The bowl in a Doyle spiral's middle, across, µm: it fits inside the
/// smallest circles worth cutting, whatever the piece's size.
const DOYLE_EYE: i32 = 20_000;

/// A **Doyle** mandala (PLAN §4 circle packings, M3a): the same Doyle spiral
/// (8 arms one way, 13 the other) on every layer over a plain back, its
/// circles smaller on each layer back, so every one is a stepped bowl,
/// growing outward from the middle.
pub(crate) fn doyle(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    use crate::doyle::Spiral;
    let n = layers.clamp(2, 9);
    let arms = pick.name(&choice::ARMS);
    let (p, q) = arms
        .split_once(',')
        .and_then(|(p, q)| Some((p.parse::<u32>().ok()?, q.parse::<u32>().ok()?)))
        .unwrap_or((8, 13));
    let close = u32::try_from(pick.number(&choice::BOWLS)).unwrap_or(600);
    // Fewer arms make bigger circles for their distance, which can lean
    // more.
    let r = |p, q| Spiral::solve(p, q).map_or(0.17, |s| s.r);
    let more = if (p, q) == (8, 13) {
        1.0
    } else {
        r(p, q) / r(8, 13)
    };
    let lean = round(f64::from(close) / 10.0 * DOYLE_LEAN * more.min(1.5));
    let lean = u32::try_from(lean).unwrap_or(0);
    stack(n, |i| {
        if i == 0 {
            return plain();
        }
        // Whole in front, 2/5 of that by the back: even steps.
        let back = n - 1 - i;
        let open = 1_000 - close * back / (n - 1);
        let eye = i64::from(DOYLE_EYE) * i64::from(open) / 1_000;
        let s = vec![
            ("p", int(p)),
            ("q", int(q)),
            ("open", int(open)),
            ("turn", int(lean * back / (n - 1))),
            ("centre_hole", len(i32::try_from(eye).unwrap_or(0))),
            ("hub", len(3_500)),
            rim(),
            wall(wood),
            hang(),
        ];
        ("doyle", s, 0)
    })
}

/// A **bokeh** piece (PLAN §4's dot fields, M3a): a field of discs of mixed
/// sizes on every layer ([`crate::dotfield::mixed`]), larger toward the
/// front, a different field each, so the front's open onto those behind.
pub(crate) fn bokeh(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 6);
    let k = pick.share(&choice::DOTS);
    stack(n, |i| {
        let t = up(i, n);
        // Lights out of focus, the nearer the larger: up to 16 mm across at
        // the back of a 260 mm piece, 38 mm in front, with smaller ones in
        // between. On a small piece, and in a wood that needs thicker walls,
        // they're larger for its size, so that the walls between them leave
        // as much open.
        let d = 260_000.0 * libm::pow(f64::from(d) / 260_000.0, 0.65);
        let d = d * libm::sqrt(f64::from(wood.wall) / 2_500.0);
        let of = |back: f64, more: f64| round(d * (back + more * t) * k).max(3_000);
        let s = vec![
            ("dot", len(of(0.062, 0.084).min(40_000))),
            ("small", len(of(0.018, 0.009))),
            rim(),
            wall(wood),
            hang(),
        ];
        ("dotfield", s, pick.seed(i, u64::from(i) + 1))
    })
}

/// How far a Julia tunnel's steps go for an even width.
const JULIA_EVEN: f64 = 0.8;

/// A **Julia** tunnel (PLAN §4's escape-time fractals on the iso-field
/// stack, M3b): every layer in front of the back is a window {G ≤ tᵢ} of
/// the Julia set's potential, the levels planned so the front window just
/// fills the piece and the deepest keeps a mean 4 mm clear of the set; the
/// back cuts the set's own interior components. Looking in, each step down
/// is one band of the escape-time colouring, down to the set itself (with
/// two layers, the one window is the set's outline). The set is a preset's
/// name or "x,y"; none if it isn't connected (or the piece is too small to
/// keep the deepest window clear of it).
pub(crate) fn julia(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Option<Vec<LayerPlan>> {
    let n = layers.clamp(2, 12);
    let c = pick.name(&choice::JULIA);
    let c = c.trim();
    let r_win = f64::from(d / 2 - MANDALA_RIM);
    let plan = crate::julia::plan(
        crate::julia::parse_c(c)?,
        usize::try_from(n - 1).ok()?,
        r_win,
        4_000.0,
        JULIA_EVEN,
    )?;
    let scale = round(plan.unit);
    Some(stack(n, |i| {
        let mut s = vec![
            ("c", text(c)),
            ("scale", len(scale)),
            rim(),
            wall(wood),
            hang(),
        ];
        if i == 0 {
            s.push(("form", text("set")));
        } else {
            // Layer 1 has the deepest window, the front the largest.
            let t = plan.levels[usize::try_from(n - 1 - i).unwrap_or(0)];
            #[expect(clippy::cast_possible_truncation, reason = "G ≤ 2, in billionths")]
            let level = libm::round(t * 1.0e9) as i64;
            s.extend([("form", text("window")), ("level", int(level.max(1)))]);
        }
        ("julia", s, 0)
    }))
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

/// `n` figures drawn by chance, front (coarsest) to back (finest), no two
/// the same: of the modes about as fine as [`CHLADNI_SERIES`]'s in each
/// place.
fn chladni_modes(n: u32, seed: u64) -> Vec<(u32, u32, i32)> {
    let mut rng = ll_model::rng::Rng::new(seed);
    let mut out: Vec<(u32, u32, i32)> = Vec::new();
    for k in 0..n {
        // A mode's fineness: its waves along both edges, squared.
        let from = 14 + 14 * k;
        let near: Vec<(u32, u32)> = (1..=11)
            .flat_map(|b| (1..b).map(move |a| (a, b)))
            .filter(|(a, b)| (from..from + 22).contains(&(a * a + b * b)))
            .filter(|m| out.iter().all(|(a, b, _)| (*a, *b) != *m))
            .collect();
        let many = u64::try_from(near.len()).unwrap_or(0);
        let at = usize::try_from(rng.below(many.max(1))).unwrap_or(0);
        let (a, b) = near.get(at).copied().unwrap_or((1, 4));
        let sign = if rng.below(2) == 0 { -1 } else { 1 };
        out.push((a, b, sign));
    }
    out
}

/// A **Chladni** stack (PLAN §4's field patterns, M3b): a different
/// Chladni figure on every layer, the nodal lines as wood, the coarsest
/// mode at the front and finer ones behind, so the front's big cells open
/// onto finer and finer figures, as sand settles on a plate bowed harder
/// and harder. Each layer is turned 20° on from the one in front (most of
/// the modes share a diagonal nodal line, which would otherwise stack into
/// one bold stripe). Loose nodal rings are bridged.
pub(crate) fn chladni(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let modes = match pick.seed(0, 0) {
        0 => CHLADNI_SERIES.to_vec(),
        seed => chladni_modes(n, seed),
    };
    let turn = i64::from(pick.number(&choice::CHLADNI_TURN));
    stack(n, |i| {
        let (a, b, sign) = modes[usize::try_from(n - 1 - i).unwrap_or(0)];
        let s = vec![
            ("n", int(a)),
            ("m", int(b)),
            ("sign", int(sign)),
            ("turn", int(turn * i64::from(n - 1 - i) % 360_000)),
            rim(),
            wall(wood),
            hang(),
        ];
        ("chladni", s, 0)
    })
}

/// How much of the window a ripple stack opens on its deepest layer and at the
/// front, thousandths: enough at the back for the holes to go through, and in
/// front enough wood left between them.
const RIPPLED: (f64, f64) = (200.0, 650.0);
/// The shortest waves a ripple stack is made with, crest to crest, µm: shorter
/// ones have no room for the steps between their layers.
const RIPPLE: i32 = 18_000;

/// A **ripple** stack (PLAN §4's wave interference on the iso-field stack,
/// M3b): the same interference field from its point sources on every
/// layer, each cutting the crests further down than the one behind it, so
/// the holes nest and the stack steps down into every crest like contour
/// lines. Every layer opens as much more of the window as the last did
/// ([`RIPPLED`]), so each shows, whatever the drops make of it.
pub(crate) fn ripple(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let base = crate::chladni::WaveSpec::ripple_200();
    let (waves, spread) = (pick.number(&choice::WAVES), pick.number(&choice::SPREAD));
    let wavelength = scaled(base.wavelength, d, 200_000).max(RIPPLE);
    let (back, front) = RIPPLED;
    stack(n, |i| {
        let mut s = vec![
            ("sources", int(pick.number(&choice::DROPS))),
            ("open", int(round(back + (front - back) * up(i, n)))),
            ("wavelength", len(part(wavelength, waves).max(8_000))),
            rim(),
            wall(wood),
            hang(),
        ];
        if spread != 1_000 {
            s.push(("spread", len(part(scaled(base.spread, d, 200_000), spread))));
        }
        ("interference", s, 0)
    })
}

/// The share of its window that the front of a shape's tunnel leaves.
const FRAME: f64 = 0.12;
/// A tunnel's shape is shrunk rather than its steps made narrower than this,
/// µm.
const NARROW: f64 = 2_000.0;

/// The level of the window over the back layer, and the step from each to the
/// next, for a tunnel `n` layers deep: from the shape itself (0), `step` µm a
/// step, while that leaves the front [`FRAME`]. Where it doesn't the steps
/// are as wide as there's room for; under [`NARROW`] the shape is shrunk for
/// them, to half its size at most.
fn steps(of: &crate::level::Levels, n: u32, step: f64) -> (f64, f64) {
    let many = f64::from(n.saturating_sub(2));
    let front = (step * many).min(of.at(1.0 - FRAME));
    let least = of.at(of.below(0.0).min(1.0 - FRAME) / 2.0);
    let deepest = (front - step.min(NARROW) * many).max(least).min(0.0);
    let step = if n > 2 {
        (front - deepest) / many
    } else {
        step
    };
    (deepest, step)
}

/// A **shape** tunnel (PLAN §4's SDF graph and its iso-level windows, M3b):
/// one shape (an expression, see [`crate::sdf`]; none for the default) on
/// every layer, each window the shape grown by a step more than the one
/// behind it, from the shape itself on the layer in front of the back; the
/// back cuts the shape shrunk by a step. Separate parts at the back merge
/// toward the front. [`steps`] says how wide the steps are.
pub(crate) fn shape(
    layers: u32,
    outline: &Outline,
    wood: Wood,
    pick: Chosen<'_>,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let words = pick.name(&choice::SHAPE);
    // The style's own for words that draw nothing.
    let words = Some(words.trim())
        .filter(|e| !e.is_empty() && choice::SHAPE.problem(e).is_none())
        .unwrap_or(crate::sdf::OWN);
    let step = f64::from(pick.number(&choice::SHAPE_STEP));
    let (deepest, step) = crate::sdf::parse(words).map_or((0.0, step), |shape| {
        let levels = crate::sdf::levels(&shape, &Room::of(outline, MANDALA_RIM));
        steps(&levels, n, step)
    });
    stack(n, |i| {
        let s = vec![
            ("shape", text(words)),
            ("level", len(round(deepest + step * (f64::from(i) - 1.0)))),
            rim(),
            wall(wood),
            hang(),
        ];
        ("shape", s, 0)
    })
}

/// A **folk paper-cut** tunnel ([`crate::folk`]): the motif's shape on
/// every layer, as cut on the back and grown evenly toward the front. The
/// motifs are a few mm across, so [`shape`]'s 5 mm steps would shrink them
/// away at the back and merge them at the front.
pub(crate) fn folk(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let name = pick.name(&choice::FOLK);
    let grow = pick.number(&choice::FOLK_GROW);
    let last = i32::try_from(n - 1).unwrap_or(1).max(1);
    stack(n, |i| {
        let level = grow * i32::try_from(i).unwrap_or(0) / last;
        let s = vec![
            ("folk", text(&name)),
            ("level", len(level)),
            rim(),
            wall(wood),
            hang(),
        ];
        ("shape", s, 0)
    })
}

/// A rosette **ornament**: one layer, a hang hole at the top, with more
/// bands as the size allows (scallops under 90 mm; petals and scallops up
/// to 130 mm; petals, zigzag and scallops above).
pub(crate) fn ornament(d: i32, wood: Wood, pick: Chosen<'_>) -> Piece {
    let chosen = pick.name(&choice::ORNAMENT_MOTIFS);
    let motifs = if !chosen.is_empty() {
        chosen.as_str()
    } else if d < 90_000 {
        "scallop"
    } else if d < 130_000 {
        "petals,scallop"
    } else {
        "petals,zigzag,scallop"
    };
    let mut s = vec![("motifs", text(motifs)), wall(wood)];
    if !pick.is_own(&choice::ORNAMENT_FOLDS) {
        s.push(("folds", int(pick.number(&choice::ORNAMENT_FOLDS))));
    }
    let rosette = band(FIRST_BAND, "rosette", s, 0);
    let mut p = piece_from(vec![(LayerRole::Front, vec![rosette])], d, 0);
    p.form = Form::Ornament;
    p.assembly = Assembly::Glued;
    p
}

/// An **organic growth stack** ([`crate::growth`]), 2–9 layers deep: a plain
/// backer, then leaf venations grown in from the rim, fine cells at the back
/// and coarse in front, each from its own seed and its roots turned.
pub(crate) fn growth(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let veins = i64::from(pick.number(&choice::VEINS));
    stack(n, |i| {
        let seed = pick.seed(i, 17 + u64::from(i) * 7_919);
        if i == 0 {
            return ("growth", vec![rim(), ("spacing", len(0))], seed);
        }
        #[expect(clippy::cast_possible_truncation, reason = "µm")]
        let spacing = (6_000.0 + 5_000.0 * up(i, n)).round() as i32;
        let s = vec![
            rim(),
            (
                "spacing",
                len(part(spacing, pick.number(&choice::VEIN_CELLS))),
            ),
            ("roots", int(veins + i64::from(i % 3))),
            ("turn", int(i64::from(i) * 37_000)),
            wall(wood),
        ];
        ("growth", s, seed)
    })
}

/// A **hyperbolic tiling stack** ([`crate::hyperbolic`]), 2–9 layers deep: a
/// plain backer, then one {p, q} tiling of the Poincaré disc on every layer,
/// a net of its edges in front, and each ring of its tiles open down to a
/// layer of its own.
pub(crate) fn hyperbolic(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let tiles = pick.name(&choice::TILES);
    let (p, q): (i64, i64) = tiles
        .split_once(',')
        .and_then(|(p, q)| Some((p.parse().ok()?, q.parse().ok()?)))
        .unwrap_or((5, 4));
    let corner = i64::from(pick.name(&choice::IN_THE_MIDDLE) == "corner");
    stack(n, |i| {
        if i == 0 {
            return ("hyperbolic", vec![rim(), ("p", int(0))], 0);
        }
        let s = vec![
            rim(),
            ("p", int(p)),
            ("q", int(q)),
            ("middle", int(corner)),
            // Pointing up.
            ("turn", int(-90_000)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            wall(wood),
        ];
        ("hyperbolic", s, 0)
    })
}

/// A **photo stack** ([`crate::photo`]), 2–9 layers deep: a plain backer,
/// then layers cut from `photo`'s brightness (a [`crate::topo::Heights`]),
/// each opening an equal share more of the picture's dark parts than the
/// layer behind it, so bright areas stand at the front and shadows go deep.
fn photo(
    layers: u32,
    outline: &Outline,
    wood: Wood,
    photo: &crate::topo::Heights,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let levels = crate::photo::levels(photo, outline, n);
    let picture = photo.encode();
    stack(n, |i| {
        if i == 0 {
            return ("photo", vec![rim(), ("level", int(0))], 0);
        }
        let level = levels
            .get(usize::try_from(i - 1).unwrap_or(0))
            .copied()
            .unwrap_or(500);
        let s = vec![
            rim(),
            ("level", int(level)),
            ("photo", text(&picture)),
            wall(wood),
        ];
        ("photo", s, 0)
    })
}

/// A **topographic relief** ([`crate::topo`]), 2–9 layers deep, made to be
/// glued: a backer scored with the first level's outline, then each layer
/// the land above its contour level of one seeded island terrain, every
/// layer a step inside the one below and scored with the outline of the
/// layer above (so its islands go back in place). A layer may be several
/// pieces, each resting on the one below. The levels are as chosen between
/// steps of the same height and of the same width. `heights` (a heightmap's
/// text, [`crate::topo::Heights::encode`]) is real ground in the island's
/// place, with its levels the same height apart.
pub(crate) fn topo(
    layers: u32,
    wood: Wood,
    heights: Option<&str>,
    pick: Chosen<'_>,
) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    stack(n, |i| {
        let mut s = vec![rim(), ("level", int(i)), ("levels", int(n - 1)), wall(wood)];
        match heights {
            Some(h) => s.push(("heights", text(h))),
            None => s.push(("even", int(pick.number(&choice::EVEN_STEPS)))),
        }
        // One terrain for every layer.
        ("topo", s, pick.seed(0, 97))
    })
}

/// A **kolam stack** ([`crate::kolam`]), 2–9 layers deep: a plain backer,
/// then single-line kolams on diamond grids of dots, 3 a side in front and
/// one more on each layer going back (as many as the piece holds at 22 mm a
/// dot), each woven from its own seed and turned.
pub(crate) fn kolam(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let most = u32::try_from(d / 22_000).unwrap_or(3).max(3);
    stack(n, |i| {
        let seed = pick.seed(i, 71 + u64::from(i) * 6_421);
        if i == 0 {
            return ("kolam", vec![rim(), ("dots", int(0))], seed);
        }
        let dots = (pick.count(&choice::KOLAM_DOTS) + (n - 1 - i)).min(most);
        let mirrors = i64::from(pick.number(&choice::LOOPS)) + 50 * i64::from(i % 3);
        let s = vec![
            rim(),
            ("dots", int(dots)),
            ("mirrors", int(mirrors)),
            (
                "turn",
                int(i64::from(i) * i64::from(pick.number(&choice::KOLAM_TURN)) % 360_000),
            ),
            wall(wood),
        ];
        ("kolam", s, seed)
    })
}

/// A **region fill stack** ([`crate::regionfill`]), 2–9 layers deep: a plain
/// backer, then a few strings cutting the window into regions, the same on
/// every layer. Each region's pattern is on one of them, open in front of it
/// and plain wood behind; they're coarse in front and fine at the back.
pub(crate) fn regionfill(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    // Enough regions for every layer to have some.
    let strings = i64::from(pick.number(&choice::STRINGS)) + i64::from((n + 1) / 3);
    // One set of strings for every layer.
    let seed = pick.seed(0, 41);
    stack(n, |i| {
        if i == 0 {
            return ("regionfill", vec![rim(), ("strings", int(0))], seed);
        }
        // Finer on a small piece, whose regions are small.
        let k = (f64::from(d) / 260_000.0).clamp(0.75, 1.15);
        let cell = round((6_500.0 + 6_000.0 * up(i, n)) * k);
        let s = vec![
            rim(),
            ("strings", int(strings)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            ("cell", len(part(cell, pick.number(&choice::FILL_CELLS)))),
            wall(wood),
        ];
        ("regionfill", s, seed)
    })
}

/// An **isohedral tessellation stack** ([`crate::isohedral`]), 2–9 layers
/// deep: a plain backer, then one bent tile that covers every layer alike, a
/// net of its edges in front, and each copy of it open down to a layer of its
/// own.
pub(crate) fn isohedral(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    use crate::isohedral::Kind;
    let n = layers.clamp(2, 9);
    let group = pick.name(&choice::SYMMETRY);
    let kind = Kind::parse(&group).unwrap_or(Kind::P6);
    // As much to a tile in every kind, and enough on a small piece for its
    // floor to show.
    let side = (f64::from(d) * 0.115).max(24_000.0);
    let edge = round(side / libm::sqrt(kind.area()));
    let edge = part(edge, pick.number(&choice::TILE_SIZE));
    let seed = pick.seed(0, 29);
    stack(n, |i| {
        if i == 0 {
            return ("isohedral", vec![rim(), ("size", len(0))], seed);
        }
        let mut s = vec![
            rim(),
            ("group", text(kind.name())),
            ("size", len(edge)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            wall(wood),
        ];
        if !pick.is_own(&choice::BEND) {
            s.push(("bend", int(pick.number(&choice::BEND))));
        }
        ("isohedral", s, seed)
    })
}

/// An **art deco sunburst stack** ([`crate::deco`]), 2–9 layers deep: a
/// plain backer, then one sunburst for all the layers, each a step inside the
/// one in front, the long rays' zigzags farther back.
pub(crate) fn deco(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    stack(n, |i| {
        if i == 0 {
            return ("deco", vec![rim(), ("rays", int(0))], 0);
        }
        let s = vec![
            rim(),
            ("rays", int(pick.number(&choice::RAYS))),
            ("sun", int(pick.number(&choice::SUN))),
            ("tier", int(pick.number(&choice::TIER))),
            // A long ray straight up.
            ("turn", int(-90_000)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            wall(wood),
        ];
        ("deco", s, 0)
    })
}

/// A **rose window stack** ([`crate::tracery`]), 2–9 layers deep: a plain
/// backer, then one Gothic rose window for all the layers, its bold lights in
/// front and the tracery that divides them set back inside.
pub(crate) fn tracery(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    stack(n, |i| {
        if i == 0 {
            return ("tracery", vec![rim(), ("lancets", int(0))], 0);
        }
        let mut s = vec![
            rim(),
            ("lancets", int(pick.number(&choice::LIGHTS))),
            ("centre", int(pick.number(&choice::OCULUS))),
            // A lancet straight up.
            ("turn", int(-90_000)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            wall(wood),
        ];
        if !pick.is_own(&choice::FOILS) {
            s.push(("foils", int(pick.number(&choice::FOILS))));
        }
        ("tracery", s, 0)
    })
}

/// A **Celtic knot stack** ([`crate::knot`]), 2–9 layers deep: a plain
/// backer, then Turk's-head knots, their inner edges reaching 25 % of the
/// way to the centre at the back and 65 % in front so each layer's open
/// middle shows the knots behind, the lobes growing by one a layer and each
/// knot turned half a lobe.
pub(crate) fn knot(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let strand = pick.number(&choice::STRAND);
    stack(n, |i| {
        if i == 0 {
            return ("knot", vec![rim(), ("lobes", int(0))], 0);
        }
        let window = f64::from(pick.number(&choice::KNOT_WINDOW));
        let own = f64::from(Chosen::OWN.number(&choice::KNOT_WINDOW));
        #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
        let inner = (window + (400.0 + own - window) * forward(i, n)).round() as i64;
        let lobes = i64::from(pick.number(&choice::LOBES)) + i64::from(i);
        let mut s = vec![
            rim(),
            ("lobes", int(lobes)),
            ("inner", int(inner)),
            ("turn", int(i64::from(i) * 180_000 / lobes)),
            wall(wood),
        ];
        if strand != 1_000 {
            let own = (wood.wall * 12 / 5).max(5_000);
            s.push(("strand", len(part(own, strand).max(wood.wall))));
        }
        ("knot", s, 0)
    })
}

/// An **L-system wreath stack** ([`crate::lsystem`]), 2–9 layers deep: a
/// plain backer, then wreaths of plants growing in from the rim, reaching
/// deepest at the back and least in front so each layer shows the one
/// behind, each turned half a plant against the one behind it.
pub(crate) fn lsystem(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let plant = pick.name(&choice::PLANT);
    let copies = i64::from(pick.number(&choice::PLANTS));
    stack(n, |i| {
        if i == 0 {
            return ("lsystem", vec![rim(), ("copies", int(0))], 0);
        }
        let reach = f64::from(pick.number(&choice::REACH)) - 380.0 * forward(i, n);
        #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
        let reach = reach.round() as i64;
        let s = vec![
            rim(),
            ("preset", text(&plant)),
            ("copies", int(copies)),
            ("turn", int(i64::from(i) * 180_000 / copies)),
            ("reach", int(reach)),
            wall(wood),
        ];
        ("lsystem", s, 0)
    })
}

/// A **reaction–diffusion stack** ([`crate::reaction`]), 2–9 layers deep:
/// one grown pattern, cut at a level falling from the back (small holes) to
/// the front (wide), so the windows nest.
pub(crate) fn reaction(layers: u32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let pattern = pick.name(&choice::REACTION);
    stack(n, |i| {
        #[expect(clippy::cast_possible_truncation, reason = "thousandths")]
        let level = (320.0 - 200.0 * up(i, n)).round() as i64;
        let s = vec![
            rim(),
            ("preset", text(&pattern)),
            ("level", int(level)),
            wall(wood),
        ];
        // One pattern for every layer.
        ("reaction", s, pick.seed(0, 11))
    })
}

/// A **quasicrystal stack** ([`crate::multigrid`]), 2–9 layers deep: one
/// star tiling on every layer, a net of its sides in front, and each ring of
/// tiles alike open down to a layer of its own.
pub(crate) fn multigrid(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    // As many directions as half the points.
    let points: f64 = pick.name(&choice::POINTS).parse().unwrap_or(10.0);
    // The more points, the sharper the tiles, and the longer their sides for
    // them to have room.
    let k = pick.share(&choice::RHOMB_SIZE) * libm::pow(points / 10.0, 0.6);
    let side = round((f64::from(d) * 0.1).max(20_000.0) * k);
    let seed = pick.seed(0, 1);
    stack(n, |i| {
        if i == 0 {
            return plain();
        }
        let s = vec![
            rim(),
            ("n", int(round(points / 2.0))),
            ("side", len(side)),
            ("level", int(i)),
            ("levels", int(n - 1)),
            wall(wood),
        ];
        ("multigrid", s, seed)
    })
}

/// A **maze stack** ([`crate::maze`]), 2–9 layers deep: a plain backer, then
/// theta mazes coarse in front of fine (the front with the fewest rings),
/// each carved from its own seed.
pub(crate) fn maze(layers: u32, d: i32, wood: Wood, pick: Chosen<'_>) -> Vec<LayerPlan> {
    let n = layers.clamp(2, 9);
    let centre = (d * 6 / 100).max(6_000);
    // The most rings that keep a passage and a wall in each, a little over.
    let room = d / 2 - MANDALA_RIM - centre;
    let ring_min = wood.wall * 3 / 2 + wood.min_gap + 1_000;
    let most = u32::try_from((room / ring_min.max(1)).max(2)).unwrap_or(2);
    let most = f64::from(most) * pick.share(&choice::MAZE_RINGS);
    stack(n, |i| {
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
            let r = (most - t * most * 0.55).round().max(2.0) as u32;
            r
        };
        // A coarser maze has bolder walls, about a quarter of its rings'
        // pitch: they show over the finer ones behind, and hold more.
        let pitch = room / i32::try_from(rings.max(1)).unwrap_or(1);
        let bold = pitch * 24 / 100 / 100 * 100;
        let s = vec![
            rim(),
            ("rings", int(rings)),
            ("centre", len(centre)),
            (
                "wall",
                len(if rings == 0 {
                    wood.wall
                } else {
                    wood.wall.max(bold)
                }),
            ),
        ];
        ("maze", s, pick.seed(i, 1 + u64::from(i) * 7_919))
    })
}

/// What a landscape's sky has in it, over the focal point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    /// A sun setting behind the farthest ridge, with one to three rings round
    /// it, a third of the layers: each is a layer of its own, opened wider than
    /// the one behind it.
    Rings,
    /// The sun alone.
    Sun,
    /// A crescent moon and stars.
    Moon,
    /// Nothing: plain wood, or all light when lit from behind.
    Empty,
}

impl Sky {
    /// Every one, the style's own first.
    pub const ALL: [Self; 4] = [Self::Rings, Self::Sun, Self::Moon, Self::Empty];

    /// What it's called in a project.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rings => "rings",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::Empty => "empty",
        }
    }

    /// The one with that name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// How many layers of wood a scene of `layers` has when it's lit from
    /// behind and the light comes through this sky: the sun, or the moon and
    /// the stars. A ridge makes room for the diffuser. `None` for an empty one,
    /// whose own place the diffuser takes ([`backlit`]).
    #[must_use]
    pub fn lit(self, layers: u32) -> Option<u32> {
        (self != Self::Empty).then(|| layers - u32::from(layers > 2))
    }

    /// How many layers of a scene `n` deep are rings.
    fn rings(self, n: u32) -> u32 {
        if self == Self::Rings {
            (n / 3).clamp(1, 3).min(n - 2)
        } else {
            0
        }
    }
}

/// A landscape scene's choices ([`landscape_piece`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    /// Straight-sided ridges.
    pub faceted: bool,
    /// What's in the sky.
    pub sky: Sky,
    /// Light comes through that from behind, so it's larger.
    pub lit: bool,
    /// The trees on the nearest ridges, with rocks and a cabin beside them, and
    /// birds by day; `None` for bare hills and nothing in the air.
    pub trees: Option<Growth>,
    /// The skylines' and trees' seed.
    pub seed: u64,
}

impl Default for Scene {
    fn default() -> Self {
        Self::chosen(Chosen::OWN)
    }
}

impl Scene {
    pub(crate) fn chosen(pick: Chosen<'_>) -> Self {
        Self {
            faceted: pick.name(&choice::RIDGES) == "faceted",
            sky: Sky::named(&pick.name(&choice::SKY)).unwrap_or(Sky::Rings),
            lit: false,
            trees: (pick.name(&choice::LIFE) == "trees")
                .then(|| Growth::named(&pick.name(&choice::TREES)))
                .flatten(),
            seed: pick.seed(0, 1),
        }
    }
}

/// A **landscape scene** ([`landscape`]) `w` × `h` µm, or a circle `w` across
/// when `h` is 0.
pub fn landscape_piece(layers: u32, w: i32, h: i32, gap: i32, wood: Wood, scene: Scene) -> Piece {
    let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO);
    let outline = if h > 0 {
        Outline::RoundedRect {
            w: um(w),
            h: um(h),
            r: um(6_000),
            frame: None,
        }
    } else {
        Outline::Circle { diameter: um(w) }
    };
    landscape(layers, outline, gap, wood, scene)
}

/// A **landscape scene** ([`crate::landscape`]) in `outline`, `layers` deep
/// (2–9: a sky at the back, ridges in front, the nearest lowest), spaced `gap`
/// µm; made as `scene` says.
pub fn landscape(layers: u32, outline: Outline, gap: i32, wood: Wood, scene: Scene) -> Piece {
    let Scene {
        faceted,
        sky,
        trees,
        seed,
        ..
    } = scene;
    let n = layers.clamp(2, 9);
    let hills =
        |n: u32| crate::landscape::plan(n, &outline, MANDALA_RIM, wood.wall, faceted, trees, seed);
    // As many rings as show. (The scene is the same in every wood: a layer of
    // another is taken from the one made for that, and has to fit in with the
    // others.)
    let (rings, plan, mut above) = (1..=sky.rings(n))
        .rev()
        .find_map(|rings| {
            let plan = hills(n - rings);
            let above = heavens(&plan, &outline, rings, scene)?;
            Some((rings, plan, above))
        })
        .unwrap_or_else(|| {
            let plan = hills(n);
            let above = heavens(&plan, &outline, 0, scene).unwrap_or_default();
            (0, plan, above)
        });
    above.push(("wall", len(wood.wall)));
    let layers = stack(n, |i| {
        let ridge = i
            .checked_sub(rings)
            .and_then(|i| plan.layers.get(usize::try_from(i).ok()?)?.as_ref());
        let Some(s) = ridge else {
            let mut s = above.clone();
            if rings > 0 {
                s.push(("level", int(i32::try_from(i).unwrap_or(0) + 1)));
            }
            return ("landscape", s, seed);
        };
        let ridge = vec![
            ("rim", len(s.rim)),
            ("horizon", int(s.horizon)),
            ("amp", len(s.amp)),
            ("hills", int(s.hills)),
            ("octaves", int(s.octaves)),
            ("lean", int(s.lean)),
            ("focal", int(s.focal)),
            ("dip", len(s.dip)),
            ("faceted", int(s.faceted)),
            ("ridged", int(s.ridged)),
            ("trees", int(s.trees)),
            ("kind", text(s.kind.name())),
            ("tree", len(s.tree)),
            ("rocks", int(s.rocks)),
            ("rock", len(s.rock)),
            ("cabin", len(s.cabin)),
            ("chimney", int(s.chimney)),
            ("wall", len(s.wall)),
            ("whole", int(s.whole)),
        ];
        ("landscape", ridge, s.seed)
    });
    let mut p = piece_from(layers, outline.pattern_diameter(), gap);
    if !matches!(outline, Outline::Circle { .. }) {
        p.outline = outline;
        without_hang_holes(&mut p);
    }
    p
}

/// The settings of a landscape's sky: what's in it stands over the hills of
/// `plan`, or sets behind them. With `rings` they're the same on each of its
/// layers but for `level`; `None` where there's no room for so many.
fn heavens(
    plan: &crate::landscape::Plan,
    outline: &Outline,
    rings: u32,
    scene: Scene,
) -> Option<Vec<(&'static str, ParamValue)>> {
    let Scene {
        sky,
        lit,
        trees,
        seed,
        ..
    } = scene;
    let birds = trees.is_some();
    // Room for any wood's walls and gaps.
    const WOOD: Wood = Wood {
        min_gap: 2_800,
        wall: 4_700,
    };
    let height = outline.size().1 - 2 * MANDALA_RIM;
    let mut s = vec![("backdrop", int(1)), rim(), ("curved", int(1))];
    // At the focal point. In a drawn shape it's as much smaller as it needs to
    // be, or left out where there's no room for one 8 mm across.
    let focal = plan.layers.iter().flatten().next().map_or(500, |s| s.focal);
    let down_to = |r: i32, least: i32| {
        core::iter::successors(Some(r), |r| Some(r * 9 / 10)).take_while(move |r| *r >= least)
    };
    let deep = i32::try_from(rings).unwrap_or(0);
    let none = (0, (500, 330), 0);
    let (r, (across, down), ring) = match sky {
        Sky::Empty => none,
        // Large enough to be cut as a crescent.
        Sky::Moon => {
            let r = (if lit { 1.9 } else { 1.4 }) * plan.sun_size();
            let mut sizes = down_to(round(r).max(4 * WOOD.min_gap), 5 * WOOD.min_gap / 2);
            sizes
                .find_map(|r| Some((r, plan.moonrise(focal, r, WOOD.wall)?, 0)))
                .unwrap_or(none)
        }
        Sky::Rings if rings > 0 => {
            let (r, down, ring) = plan.ringed(focal, WOOD.wall, deep, lit)?;
            (r, (focal, down), ring)
        }
        // Lit from behind, about a twentieth of the window has to be open.
        Sky::Sun | Sky::Rings => {
            let r = if lit {
                round(3.2 * plan.sun_size())
            } else {
                height * 9 / 100
            };
            plan.setting(focal, WOOD.wall, down_to(r, 4_000))
                .map_or(none, |(r, down)| (r, (focal, down), 0))
        }
    };
    let sun = plan.sun(across, down, r, WOOD.wall);
    if let Some(sun) = sun {
        let (x, y) = plan.told(sun);
        s.extend([
            ("sun", len(r)),
            ("sun_x", int(x)),
            ("sun_y", int(y)),
            ("whole", int(1)),
        ]);
    }
    if ring > 0 {
        s.extend([("levels", int(deep + 1)), ("ring", len(ring))]);
    }
    if sky == Sky::Moon {
        let (stars, low) = plan.starry(f64::from(height) * 0.09);
        s.extend([
            ("moon", int(1)),
            ("stars", int(i32::try_from(stars.max(5)).unwrap_or(5))),
            ("star", len((height / 26).clamp(7_500, 10_000))),
            ("star_y", int(low)),
        ]);
    } else if birds {
        // If the scene has life in it: 3 or 5.
        let flock = crate::landscape::Flock {
            count: if seed % 2 == 0 { 3 } else { 5 },
            size: (height * 12 / 100).max(crate::landscape::BIRD),
            down: 0,
            across: 0,
            curved: true,
            seed,
        };
        // Over the hills and clear of the widest ring, or none.
        let widest = sun.map(|s| crate::landscape::Sun {
            r: r + ring * deep,
            ..s
        });
        if let Some(f) = plan.clear(widest, &flock, WOOD.min_gap, WOOD.wall) {
            s.extend([
                ("birds", int(i32::try_from(f.count).unwrap_or(0))),
                ("bird", len(f.size)),
                ("bird_x", int(f.across)),
                ("bird_y", int(f.down)),
            ]);
        }
    }
    Some(s)
}

/// A round piece of `plan`'s layers, spaced `gap` µm.
pub(crate) fn piece_from(plan: Vec<LayerPlan>, diameter: i32, gap: i32) -> Piece {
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
                    name: None,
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

/// The aligned through-hole motif (PLAN §5.0, backlit): a `dots` band on
/// every layer, a ring of round holes in the rim at the same places, so
/// light shines straight through the rim too.
pub fn with_through_dots(piece: &mut Piece) {
    for layer in &mut piece.layers {
        let mut l = (**layer).clone();
        l.bands.push(band(piece.next_id, "dots", [], 0));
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
            l.bands
                .push(band(piece.next_id, fam, [("region", text(name))], 0));
            piece.next_id += 1;
        }
        *layer = Arc::new(l);
    }
}

/// Opens the floors of the tiles that a piece's layers share, and what's
/// behind the patterns of region fills: plain wood where no light comes from
/// there.
fn let_light_through(piece: &mut Piece) {
    let key = |k: &str| ParamKey(k.into());
    for layer in &mut piece.layers {
        for band in &mut Arc::make_mut(layer).bands {
            let shares = matches!(
                &*band.family,
                "regionfill" | "multigrid" | "isohedral" | "hyperbolic" | "deco" | "tracery"
            );
            if shares && band.params.contains_key(&key("levels")) {
                Arc::make_mut(band).params.insert(key("lit"), int(1));
            }
        }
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
    let_light_through(piece);
    if let Some(first) = piece.layers.first_mut() {
        let mut l = (**first).clone();
        l.role = LayerRole::Back;
        *first = Arc::new(l);
    }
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
        let s = [("kind", text(kind.name())), ("tone", text(tone.name()))];
        Arc::make_mut(back).bands.push(band(id, "texture", s, 61));
        piece.next_id += 1;
    }
    piece
}

// ---- Whole pieces, each style's own (spacer gap `gap` µm) ----

/// `value` for one choice, the style's own for the rest.
fn one(c: &Choice, value: ParamValue) -> Choices {
    Choices::from([(c.key.to_owned(), value)])
}

/// A spaced mandala: `layers` layers on a round outline of `diameter` µm
/// with spacer gap `gap` µm.
pub fn mandala_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(lace(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A spaced vortex (hexagon windows, 6° per layer).
pub fn vortex_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(vortex(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// An aligned mandala (set the assembly to glued for the glued stack).
pub fn aligned_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(aligned(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A rosette mandala.
pub fn rosette_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(rosette(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A guilloché mandala.
pub fn guilloche_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = guilloche(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// An Islamic star mandala.
pub fn islamic_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(islamic(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A Voronoi mandala.
pub fn voronoi_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(voronoi(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A sunflower mandala.
pub fn sunflower_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = sunflower(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// An Apollonian mandala.
pub fn apollonian_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = apollonian(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// A Doyle mandala.
pub fn doyle_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(doyle(layers, wood, Chosen::OWN), diameter, gap)
}

/// A bokeh piece.
pub fn bokeh_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(bokeh(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A kumiko piece of `pattern`.
pub fn kumiko_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    pattern: crate::kumiko::Pattern,
) -> Piece {
    let made = one(&choice::KUMIKO, text(pattern.name()));
    let plan = kumiko(layers, diameter, wood, Chosen(&made));
    piece_from(plan, diameter, gap)
}

/// A moiré stack of `form`.
pub fn moire_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    form: crate::moire::Form,
) -> Piece {
    let made = one(&choice::MOIRE, text(form.name()));
    let plan = moire(layers, diameter, wood, Chosen(&made));
    piece_from(plan, diameter, gap)
}

/// A fractal piece of `kind`.
pub fn fractal_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    kind: crate::fractal::Kind,
) -> Piece {
    let made = one(&choice::FRACTAL, text(kind.name()));
    let plan = fractal(layers, diameter, wood, Chosen(&made));
    piece_from(plan, diameter, gap)
}

/// An op-art piece.
pub fn opart_piece(diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(opart(diameter, wood, Chosen::OWN), diameter, gap)
}

/// A Julia tunnel down to `c`, a preset's name or "x,y"; none as for
/// [`crate::julia::plan`].
pub fn julia_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, c: &str) -> Option<Piece> {
    let made = one(&choice::JULIA, text(c));
    let plan = julia(layers, diameter, wood, Chosen(&made))?;
    Some(piece_from(plan, diameter, gap))
}

/// A Chladni stack.
pub fn chladni_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(chladni(layers, wood, Chosen::OWN), diameter, gap)
}

/// A ripple stack from `sources` drops.
pub fn ripple_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, sources: u32) -> Piece {
    let made = one(&choice::DROPS, int(sources));
    piece_from(ripple(layers, diameter, wood, Chosen(&made)), diameter, gap)
}

/// A tunnel down to the shape `expr` ([`crate::sdf`]; none for the
/// default), 5 mm a step.
pub fn shape_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, expr: Option<&str>) -> Piece {
    let made = one(&choice::SHAPE, text(expr.unwrap_or_default()));
    let round = Outline::Circle {
        diameter: Um::new_checked(i64::from(diameter)).unwrap_or(Um::ZERO),
    };
    piece_from(shape(layers, &round, wood, Chosen(&made)), diameter, gap)
}

/// A folk paper-cut tunnel, the front grown 3 mm; none for an unknown
/// preset.
pub fn folk_piece(layers: u32, diameter: i32, gap: i32, wood: Wood, name: &str) -> Option<Piece> {
    crate::folk::preset(name)?;
    let made = one(&choice::FOLK, text(name));
    Some(piece_from(folk(layers, wood, Chosen(&made)), diameter, gap))
}

/// A rosette ornament: one layer.
pub fn ornament_piece(diameter: i32, wood: Wood) -> Piece {
    ornament(diameter, wood, Chosen::OWN)
}

/// An organic growth stack.
pub fn growth_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(growth(layers, wood, Chosen::OWN), diameter, gap)
}

/// A hyperbolic tiling stack.
pub fn hyperbolic_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(hyperbolic(layers, wood, Chosen::OWN), diameter, gap)
}

/// A photo stack: `photo`'s light and shade in `outline`, all of its window
/// covered.
pub fn photo_piece(
    layers: u32,
    outline: Outline,
    gap: i32,
    wood: Wood,
    photo: &crate::topo::Heights,
) -> Piece {
    let plan = self::photo(layers, &outline, wood, photo);
    let mut p = piece_from(plan, outline.pattern_diameter(), gap);
    p.outline = outline;
    p
}

/// A topographic relief, **glued**.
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
    let plan = topo(layers, wood, heights, Chosen::OWN);
    let mut p = piece_from(plan, diameter, gap);
    p.assembly = Assembly::Glued;
    p
}

/// A kolam stack.
pub fn kolam_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(kolam(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

/// A region fill stack.
pub fn regionfill_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = regionfill(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// An isohedral tessellation stack.
pub fn isohedral_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = isohedral(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// An art deco sunburst stack.
pub fn deco_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(deco(layers, wood, Chosen::OWN), diameter, gap)
}

/// A rose window stack.
pub fn tracery_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(tracery(layers, wood, Chosen::OWN), diameter, gap)
}

/// A Celtic knot stack.
pub fn knot_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(knot(layers, wood, Chosen::OWN), diameter, gap)
}

/// An L-system wreath stack of `preset` plants.
pub fn lsystem_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    preset: crate::lsystem::Preset,
) -> Piece {
    let made = one(&choice::PLANT, text(preset.name()));
    piece_from(lsystem(layers, wood, Chosen(&made)), diameter, gap)
}

/// A reaction–diffusion stack of `preset`.
pub fn reaction_piece(
    layers: u32,
    diameter: i32,
    gap: i32,
    wood: Wood,
    preset: crate::reaction::Preset,
) -> Piece {
    let made = one(&choice::REACTION, text(preset.name()));
    piece_from(reaction(layers, wood, Chosen(&made)), diameter, gap)
}

/// A quasicrystal stack.
pub fn multigrid_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    let plan = multigrid(layers, diameter, wood, Chosen::OWN);
    piece_from(plan, diameter, gap)
}

/// A maze stack.
pub fn maze_piece(layers: u32, diameter: i32, gap: i32, wood: Wood) -> Piece {
    piece_from(maze(layers, diameter, wood, Chosen::OWN), diameter, gap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::{Ctx, holes};
    use ll_model::project::Outline;

    /// The settings of a landscape's sky, a layer each, and how many layers it
    /// has in all.
    fn sky_of(p: &Piece) -> (Vec<BTreeMap<ParamKey, ParamValue>>, usize) {
        let bands = p.layers.iter().map(|l| l.bands[0].params.clone());
        let sky = bands.filter(|b| b.contains_key(&ParamKey("backdrop".into())));
        (sky.collect(), p.layers.len())
    }

    /// A round scene, an upright one and one in a shape with two lobes.
    fn frames(size: i32) -> [Outline; 3] {
        let um = |v: i32| Um::new_checked(i64::from(v)).unwrap();
        let at = |k: u32| {
            let a = core::f64::consts::TAU * f64::from(k) / 200.0;
            let up = (-libm::sin(a)).max(0.0);
            let far = f64::from(size) / 2.0 * (1.0 - 0.45 * libm::pow(up, 12.0));
            (round(far * libm::cos(a)), round(far * libm::sin(a)))
        };
        [
            Outline::Circle { diameter: um(size) },
            Outline::RoundedRect {
                w: um(size * 3 / 4),
                h: um(size),
                r: um(6_000),
                frame: None,
            },
            Outline::Silhouette {
                w: um(size),
                h: um(size),
                frame: um(18_000),
                points: Arc::new((0..200).map(at).collect()),
                regions: Arc::new(Vec::new()),
            },
        ]
    }

    #[test]
    fn a_landscape_is_the_same_in_every_wood() {
        // A layer of another wood is taken from the scene made for that.
        let of = |outline: &Outline, wood: Wood, scene: Scene| {
            let p = landscape(6, outline.clone(), 6_000, wood, scene);
            let all = p.layers.iter().map(|l| {
                let mut s = l.bands[0].params.clone();
                assert_eq!(s.remove(&ParamKey("wall".into())), Some(len(wood.wall)));
                s
            });
            all.collect::<Vec<_>>()
        };
        for (outline, sky) in frames(180_000)
            .iter()
            .flat_map(|o| Sky::ALL.map(|s| (o, s)))
        {
            for (lit, seed) in [(false, 1), (true, 2), (false, 3)] {
                let scene = Scene {
                    faceted: false,
                    sky,
                    lit,
                    trees: Some(Growth::ALL[usize::try_from(seed).unwrap()].1),
                    seed,
                };
                let ply = of(outline, Wood::PLY, scene);
                for wood in [Wood::of(2_200, 2_500, 1_500), Wood::of(2_500, 2_800, 1_800)] {
                    assert_eq!(of(outline, wood, scene), ply, "{scene:?}");
                }
            }
        }
    }

    #[test]
    fn a_sun_has_a_ring_for_every_three_layers() {
        let key = |k: &str| ParamKey(k.into());
        for outline in frames(260_000) {
            for (layers, rings) in [(2, 0), (3, 1), (5, 1), (6, 2), (8, 2), (9, 3)] {
                let p = landscape(layers, outline.clone(), 6_000, Wood::PLY, Scene::default());
                let (sky, all) = sky_of(&p);
                assert_eq!((sky.len(), all), (rings + 1, layers as usize));
                // Together: the same sun, a step apart.
                for (i, s) in sky.iter().enumerate() {
                    let level = i64::try_from(i + 1).unwrap();
                    if rings > 0 {
                        assert_eq!(s[&key("level")], ParamValue::Int(level));
                    }
                    let mut s = s.clone();
                    s.insert(key("level"), ParamValue::Int(1));
                    let mut back = sky[0].clone();
                    back.insert(key("level"), ParamValue::Int(1));
                    assert_eq!(s, back);
                    assert!(s.contains_key(&key("sun")));
                }
                let bands = p.layers.iter().map(|l| &l.bands[0]);
                let deep = bands.filter(|b| ll_model::drawing::in_step(b)).count();
                assert_eq!(deep, if rings > 0 { rings + 1 } else { 0 });
            }
        }
        // One of any other kind takes one layer.
        for sky in [Sky::Sun, Sky::Moon, Sky::Empty] {
            let scene = Scene {
                sky,
                ..Scene::default()
            };
            let p = landscape_piece(9, 260_000, 0, 6_000, Wood::PLY, scene);
            let (above, _) = sky_of(&p);
            assert_eq!(above.len(), 1);
            let has = |k: &str| above[0].contains_key(&key(k));
            assert_eq!(has("sun"), sky != Sky::Empty);
            assert_eq!(has("moon") && has("stars"), sky == Sky::Moon);
            // Birds by day.
            assert_eq!(has("birds"), sky != Sky::Moon);
        }
    }

    #[test]
    fn light_from_behind_comes_through_tiles_and_fills() {
        let lit = |p: &Piece| -> Vec<bool> {
            p.layers
                .iter()
                .map(|l| l.bands[0].params.contains_key(&ParamKey("lit".into())))
                .collect()
        };
        for mut p in [
            multigrid_piece(4, 200_000, 3_000, Wood::PLY),
            regionfill_piece(4, 200_000, 3_000, Wood::PLY),
            isohedral_piece(4, 200_000, 3_000, Wood::PLY),
            hyperbolic_piece(4, 200_000, 3_000, Wood::PLY),
        ] {
            assert_eq!(lit(&p), vec![false; 4]);
            backlit(&mut p);
            assert_eq!(lit(&p), vec![true; 3]);
        }
        // Those that share nothing have nothing to open.
        let mut p = kumiko_piece(
            4,
            200_000,
            3_000,
            Wood::PLY,
            crate::kumiko::Pattern::Asanoha,
        );
        backlit(&mut p);
        assert_eq!(lit(&p), vec![false; 3]);
    }

    #[test]
    fn chladni_layers_go_coarse_to_fine_and_ripples_nest() {
        let int = |b: &Band, k: &str| match b.params.get(&ParamKey(k.into())) {
            Some(ParamValue::Int(v)) => *v,
            _ => -1,
        };
        let plan = chladni(5, Wood::PLY, Chosen::OWN);
        assert_eq!(plan.len(), 5);
        // The front carries the series' first (coarsest) mode.
        let front = &plan[4].1[0];
        assert_eq!(
            (int(front, "n"), int(front, "m"), int(front, "turn")),
            (1, 4, 0)
        );
        assert_eq!(int(&plan[0].1[0], "turn"), 80_000);
        let ripple = ripple(4, 200_000, Wood::PLY, Chosen::OWN);
        let open: Vec<i64> = ripple.iter().map(|(_, b)| int(&b[0], "open")).collect();
        assert_eq!(open, vec![200, 350, 500, 650]);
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
    fn a_shapes_tunnel_has_room_for_all_its_steps() {
        let round = |d: i32| Outline::Circle {
            diameter: Um::new_checked(i64::from(d)).unwrap(),
        };
        let levels = |n: u32, d: i32, words: &str| -> Vec<i64> {
            let made = one(&choice::SHAPE, text(words));
            shape(n, &round(d), Wood::PLY, Chosen(&made))
                .iter()
                .map(|(_, b)| match b[0].params.get(&ParamKey("level".into())) {
                    Some(ParamValue::Len(v)) => v.get().into(),
                    _ => i64::MAX,
                })
                .collect()
        };
        // From the shape itself, 5 mm a step.
        assert_eq!(levels(4, 200_000, ""), [-5_000, 0, 5_000, 10_000]);
        let choice::Of::Words(own, _) = choice::SHAPE.of else {
            unreachable!()
        };
        for (words, name) in own {
            let words = if words.is_empty() {
                crate::sdf::OWN
            } else {
                words
            };
            let shape = crate::sdf::parse(words).unwrap();
            let mut shares = Vec::new();
            for d in [120_000, 200_000, 290_000] {
                let of = crate::sdf::levels(&shape, &Room::of(&round(d), MANDALA_RIM));
                shares.push(of.below(0.0));
                for n in 2..=9 {
                    let l = levels(n, d, words);
                    let step = l[1] - l[0];
                    let what = format!("{name}, {n} layers, {d}: {l:?}");
                    assert!(
                        l.windows(2).all(|w| (w[1] - w[0] - step).abs() <= 1),
                        "{what}"
                    );
                    assert!(step >= 1_400, "{what}");
                    #[expect(clippy::cast_precision_loss, reason = "a length in µm")]
                    let open = of.below(l[l.len() - 1] as f64);
                    assert!(open < 1.0 - FRAME + 0.005, "{what}: {open}");
                }
            }
            // As much of the window at every size.
            assert!(
                shares.iter().all(|s| (s - shares[1]).abs() < 0.005),
                "{name}: {shares:?}"
            );
        }
        // One of your own that's larger than the window is shrunk to where all
        // of its steps are in it.
        let l = levels(5, 120_000, "circle(60)");
        assert!(l[4] < -20_000 && l[4] - l[3] >= 1_900, "{l:?}");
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
        let tunnel = |n: u32, c: &str| {
            let made = one(&choice::JULIA, ParamValue::Text(c.to_owned()));
            julia(n, 200_000, Wood::PLY, Chosen(&made))
        };
        let plan = tunnel(6, "rabbit").unwrap();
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
        let two = tunnel(2, "rabbit").unwrap();
        assert_eq!(level(&two[1].1[0]), levels[0]);
        assert!(tunnel(5, "0.285,0.01").is_none());
    }

    #[test]
    fn aligned_layers_share_straight_spokes() {
        let plan = aligned(7, 260_000, Wood::PLY, Chosen::OWN);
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
        let plan = lace(7, 260_000, Wood::PLY, Chosen::OWN);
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
