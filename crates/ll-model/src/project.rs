//! The project model (ARCHITECTURE §3), M1 v0: the shadow-box and ornament
//! forms. Immutable and structurally shared: every edit builds a new root and
//! shares untouched subtrees through `Arc`.

use crate::format::FormatVersion;
use crate::history::History;
use crate::ids::{BandId, ElementPath, LayerId, PathSeg};
use crate::issue::IssueId;
use crate::profiles::LaserSoftware;
use crate::units::Um;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A parameter name, e.g. `folds` (stable: it appears in saved files and keys).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParamKey(pub String);

/// A parameter value. No floats: lengths are `Um`, counts and angles integers.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ParamValue {
    /// An integer (counts, angles in millidegrees, …).
    Int(i64),
    /// A length.
    Len(Um),
    /// A switch.
    Bool(bool),
    /// A choice or name.
    Text(String),
}

impl ParamValue {
    /// Its number: a count, an angle in millidegrees, a length in µm.
    #[must_use]
    pub fn number(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Len(v) => Some(i64::from(v.get())),
            Self::Bool(_) | Self::Text(_) => None,
        }
    }
}

/// What kind of piece (UI word: piece type).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    /// Layered shadow box.
    ShadowBox,
    /// Single-layer ornament.
    Ornament,
}

/// How layers are assembled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Assembly {
    /// Face to face.
    Glued,
    /// With spacers of this gap.
    Spaced {
        /// Gap between layers.
        gap: Um,
    },
}

/// The piece outline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outline {
    /// A circle.
    Circle {
        /// Diameter.
        diameter: Um,
    },
    /// A rounded rectangle.
    RoundedRect {
        /// Width.
        w: Um,
        /// Height.
        h: Um,
        /// Corner radius.
        r: Um,
        /// The pattern runs to a solid frame this wide all round, instead of
        /// staying in a circle in the middle. Missing in older files and not
        /// written when there's none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<Um>,
    },
    /// A silhouette (imported shape): a simple polygon, µm, centred on its
    /// bounding box. The pattern is clipped to it inset by `frame`.
    Silhouette {
        /// Bounding width.
        w: Um,
        /// Bounding height.
        h: Um,
        /// Solid frame inside the edge.
        frame: Um,
        /// Vertices (x, y), µm.
        points: Arc<Vec<(i32, i32)>>,
        /// Tagged regions (PLAN §8): (id, vertices in µm), e.g. a head or
        /// a wing, each with its own pattern and depth. Missing in older
        /// files and not written when empty.
        #[serde(default, skip_serializing_if = "no_regions")]
        regions: Arc<Vec<Region>>,
    },
}

/// A tagged region of a silhouette: its id and vertices, µm.
pub type Region = (String, Vec<(i32, i32)>);

/// Serde helper: an empty region list.
fn no_regions(r: &Arc<Vec<Region>>) -> bool {
    r.is_empty()
}

impl Outline {
    /// The circle the pattern families draw in, µm: the outline's own
    /// diameter; a rounded rectangle's inscribed circle (min(w, h)), whose
    /// corners outside it stay solid; or, where a frame cuts the pattern off
    /// ([`Self::frame`]), one that covers the whole outline.
    pub fn pattern_diameter(&self) -> i32 {
        match self {
            Outline::Circle { diameter } => diameter.get(),
            Outline::RoundedRect {
                w, h, frame: None, ..
            } => w.get().min(h.get()),
            Outline::RoundedRect { w, h, .. } | Outline::Silhouette { w, h, .. } => {
                let (w, h) = (i64::from(w.get()), i64::from(h.get()));
                let d = (w * w + h * h).isqrt() + 2;
                i32::try_from(d).unwrap_or(i32::MAX)
            }
        }
    }

    /// How wide the solid frame is that cuts the pattern off, where it runs
    /// to the edge: in a drawn shape, and in a rectangle it fills.
    pub fn frame(&self) -> Option<Um> {
        match self {
            Outline::Circle { .. } => None,
            Outline::RoundedRect { frame, .. } => *frame,
            Outline::Silhouette { frame, .. } => Some(*frame),
        }
    }

    /// Bounding width and height, µm.
    pub fn size(&self) -> (i32, i32) {
        match self {
            Outline::Circle { diameter } => (diameter.get(), diameter.get()),
            Outline::RoundedRect { w, h, .. } | Outline::Silhouette { w, h, .. } => {
                (w.get(), h.get())
            }
        }
    }
}

/// A layer's role in the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerRole {
    /// The front (most detailed, cut first).
    Front,
    /// A middle layer.
    Body,
    /// The back.
    Back,
}

/// One band of pattern within a layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Band {
    /// Stable id.
    pub id: BandId,
    /// Pattern family, e.g. `mandala`.
    pub family: String,
    /// Parameters.
    pub params: BTreeMap<ParamKey, ParamValue>,
    /// This band's seed (replaced by a re-roll).
    pub seed: u64,
}

/// One physical layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    /// Stable id (not an index).
    pub id: LayerId,
    /// Role.
    pub role: LayerRole,
    /// What you call it ("Main roads"). It changes nothing that's cut.
    /// Missing in older files and not written when there's none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Bands, outermost first.
    pub bands: Vec<Arc<Band>>,
}

/// The most letters in a layer's name; the rest is left off.
pub const LAYER_NAME_MAX: usize = 60;

impl Layer {
    /// `name` as a layer's: on one line, without spaces round it, and none
    /// if that leaves nothing.
    #[must_use]
    pub fn named(name: &str) -> Option<String> {
        let words: Vec<&str> = name.split_whitespace().collect();
        let name: String = words.join(" ").chars().take(LAYER_NAME_MAX).collect();
        let name = name.trim_end();
        (!name.is_empty()).then(|| name.to_owned())
    }

    /// Whether it's the same layer with the same patterns, whatever the two
    /// are called.
    #[must_use]
    pub fn alike(&self, other: &Self) -> bool {
        self.id == other.id && self.role == other.role && self.bands == other.bands
    }
}

/// Make-workspace options (UI §4.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MakeOptions {
    /// Registration pins in hidden areas.
    pub pins: bool,
    /// Labels in hidden areas.
    pub labels: bool,
    /// Glue-dot map and glue-zone engrave (glued only).
    pub glue_map: bool,
    /// Outline fence (glued only): an 8 mm ring cut around every layer behind
    /// the front, stacked on a base board to hold the outline while gluing.
    /// Missing in older project files: off.
    #[serde(default)]
    pub fence: bool,
    /// Micro-tabs: every layer except the front keeps four 0.4 mm uncut
    /// bridges in its outline cut, so it stays in the sheet until cut free.
    /// Missing in older project files: off.
    #[serde(default)]
    pub tabs: bool,
    /// Stacked-ring frame: an 8 mm ring around every layer, plain rings to
    /// the stack's depth and a front lip, glued into a frame that stays on
    /// the finished piece. Missing in older project files: off; not
    /// written when off, so files without a frame keep their bytes.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub frame: bool,
    /// With the frame: a back panel glued to its back ring, and a doubled
    /// keyhole hanger plate on it to hang the piece by. Not written when
    /// off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub frame_back: bool,
    /// With the back panel: one printed PETG keyhole insert in place of
    /// the two laser hanger plates (PLAN §9.2). Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub printed_keyhole: bool,
    /// Where a glued piece gets corner locators, two printed jig corners
    /// in place of the laser pairs (PLAN §9.2). Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub printed_jig: bool,
    /// A one-piece printed frame in place of the laser stacked-ring frame,
    /// for pieces small enough for the printer's bed (PLAN §9.2). Not
    /// written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub printed_frame: bool,
    /// Crush ribs on the comb slots' walls: each slot 0.3 mm wider with a
    /// 0.3 mm rib on each wall (PLAN §9.2). Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub comb_ribs: bool,
    /// The split printed frame's joint clearance, µm, as read off the joint
    /// coupon (None: the built-in 0.2 mm). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_joint_um: Option<i32>,
    /// The M3 heat-set insert pockets' diameter, µm, as read off the
    /// hardware coupon (None: the built-in 4.0 mm). Used where a printed
    /// frame's back panel screws on. Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_hole_um: Option<i32>,
    /// Clearance added to each comb slot, µm, as read off the print fit
    /// coupon (None: the built-in 0.15 mm). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comb_fit_um: Option<i32>,
    /// The printed diffuser's thickness, µm, as picked off the thickness
    /// coupon (None: the built-in 0.8 mm). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffuser_um: Option<i32>,
    /// Backlit: no solid back; a diffuser stands behind the back layer on
    /// spacer stacks and light comes through. Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub backlit: bool,
    /// Printed edge combs hold the spaced layers by their edges, in place
    /// of spacer discs (PLAN §9.2). Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub combs: bool,
    /// Backlit: the diffuser is printed in white instead of bought as opal
    /// acrylic, where it fits the printer's bed (PLAN §9.2). Not written
    /// when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub printed_diffuser: bool,
    /// The filament the printed structural parts (edge combs, printed
    /// frame, jig corners) are printed in, picked from Bambu's catalogue
    /// (None: Bambu PLA Basic Black). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_filament: Option<PrintFilament>,
    /// Layers printed as plates instead of cut from wood (a mixed stack,
    /// PLAN M8), each in its own filament. Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub printed_layers: Vec<PrintedLayer>,
    /// Also write the layers as one printed colour relief (PLAN M8). Not
    /// written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub relief: bool,
    /// Rings of LEDs in the gaps (PLAN §9.2's room for LEDs): which gap
    /// and which strip. The gaps' depths are the piece's own
    /// (`Piece::gaps`); these say what goes in them. Not written when
    /// empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub led_rings: Vec<crate::led::Ring>,
    /// Room either side of an LED strip in its gap, µm (None: 1 mm,
    /// `led::CLEARANCE`). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub led_clearance_um: Option<i32>,
    /// Backlit: the LED strip of the light board's strip matrix behind the
    /// diffuser (a `led::STRIPS` id; None: no light board). Not written
    /// when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backlight_strip: Option<String>,
    /// Front-lit wash: a ring of LED strip in a bay in front of the front
    /// layer, under the printed frame's lip, washing light across the
    /// front face (its `gap` is unused). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_wash: Option<crate::led::Ring>,
    /// Edge-lit back: a ring of LED strip in a bay behind the back layer,
    /// on the printed frame's walls, facing in, lighting the back panel's
    /// whitened face (its `gap` is unused). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_wash: Option<crate::led::Ring>,
    /// The ESP board WLED runs on (a `led::CONTROLLERS` id; None: the
    /// owner's ESP32-S3). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub led_controller: Option<String>,
    /// The printed frame's wall thickness, µm (None: 8 mm,
    /// `ll_print::frame::WALL`). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_wall_um: Option<i32>,
    /// The printed frame's front edge chamfer, µm (None: a square edge;
    /// `ll_print::frame::CHAMFER_RANGE`). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_chamfer_um: Option<i32>,
    /// Forward ring: a ring of LED strip lying flat in a channel in the
    /// printed frame's walls round the front layer, facing forward through
    /// a printed white band (its `gap` is unused). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_ring: Option<crate::led::Ring>,
    /// The light board's distance behind the diffuser, µm, as read off the
    /// diffuser distance coupon (None: 1.5 × the row pitch). Not written
    /// when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backlight_distance_um: Option<i32>,
    /// A forward ring's LEDs' distance behind its band, µm (None: 10 mm).
    /// Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_standoff_um: Option<i32>,
    /// Pixel baffles: laser-cut egg-crate walls between the light board's
    /// LEDs, up to the diffuser, for a crisp pixel look. Not written when
    /// off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub baffles: bool,
    /// Grooves in the printed frame's walls that the gap rings' strips
    /// press into, their LEDs flush with the wall. Not written when off.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub ring_grooves: bool,
}

/// The light board distances a piece may take, µm.
pub const BACKLIGHT_DISTANCE_RANGE: core::ops::RangeInclusive<i32> = 5_000..=60_000;
/// The forward ring standoffs a piece may take, µm.
pub const RING_STANDOFF_RANGE: core::ops::RangeInclusive<i32> = 3_000..=30_000;

impl MakeOptions {
    /// The board WLED runs on: the one picked, else the ESP32-S3.
    #[must_use]
    pub fn led_controller(&self) -> crate::led::Controller {
        self.led_controller
            .as_deref()
            .and_then(crate::led::controller)
            .unwrap_or(crate::led::CONTROLLERS[0])
    }

    /// Room either side of an LED strip in its gap, µm.
    #[must_use]
    pub fn led_clearance(&self) -> i32 {
        self.led_clearance_um
            .filter(|c| crate::led::CLEARANCE_RANGE.contains(c))
            .unwrap_or(crate::led::CLEARANCE)
    }
}

/// A layer printed instead of cut (a mixed stack).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintedLayer {
    /// The layer, 0 the back.
    pub layer: u32,
    /// Its filament.
    pub filament: PrintFilament,
}

impl MakeOptions {
    /// Whether layer `i` (0 the back) is printed rather than cut.
    #[must_use]
    pub fn printed(&self, i: usize) -> Option<&PrintedLayer> {
        self.printed_layers
            .iter()
            .find(|p| usize::try_from(p.layer).is_ok_and(|l| l == i))
    }
}

/// A filament picked for printed parts (PLAN §9.2's catalogue).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintFilament {
    /// Its name: `Bambu PLA Basic Jade White`.
    pub name: String,
    /// Its line, as Bambu Studio's system presets name it: `Bambu PLA
    /// Basic`.
    pub line: String,
    /// Its material type: `PLA`.
    pub kind: String,
    /// Its colour, RGBA.
    pub colour: [u8; 4],
    /// Its density, mg/cm³.
    pub density: u32,
}

impl Default for MakeOptions {
    fn default() -> Self {
        Self {
            pins: true,
            labels: true,
            glue_map: true,
            fence: false,
            tabs: false,
            frame: false,
            frame_back: false,
            backlit: false,
            combs: false,
            printed_diffuser: false,
            printed_keyhole: false,
            printed_jig: false,
            printed_frame: false,
            comb_ribs: false,
            frame_joint_um: None,
            insert_hole_um: None,
            comb_fit_um: None,
            diffuser_um: None,
            print_filament: None,
            printed_layers: Vec::new(),
            relief: false,
            led_rings: Vec::new(),
            led_clearance_um: None,
            backlight_strip: None,
            front_wash: None,
            back_wash: None,
            led_controller: None,
            frame_wall_um: None,
            frame_chamfer_um: None,
            front_ring: None,
            backlight_distance_um: None,
            ring_standoff_um: None,
            baffles: false,
            ring_grooves: false,
        }
    }
}

/// Something the user locked against Shuffle and Variations.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LockTarget {
    /// One parameter of one element.
    Param(ElementPath, ParamKey),
    /// One element's seed.
    Seed(ElementPath),
}

/// The design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    /// Piece type.
    pub form: Form,
    /// Assembly.
    pub assembly: Assembly,
    /// A spaced piece's gaps where they differ from the assembly's, back to
    /// front: gap `k` lies between layers `k` and `k + 1` (layer 0 the
    /// back); a missing or zero entry takes the assembly's gap. Room for an
    /// LED strip, for one. Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<Um>,
    /// Outline.
    pub outline: Outline,
    /// Layers, back (index 0) to front.
    pub layers: Vec<Arc<Layer>>,
    /// Make options.
    pub make: MakeOptions,
    /// Locks.
    pub locks: BTreeSet<LockTarget>,
    /// Next id to allocate for layers and bands (ids are never reused).
    pub next_id: u32,
}

impl Piece {
    /// Whether the two have the same layers in the same order, whatever
    /// those are called ([`Layer::alike`]).
    #[must_use]
    pub fn same_layers(&self, other: &Self) -> bool {
        self.layers.len() == other.layers.len()
            && (self.layers.iter().zip(&other.layers)).all(|(a, b)| Arc::ptr_eq(a, b) || a.alike(b))
    }

    /// The gap between layers `k` and `k + 1` (0: behind the back layer's
    /// front face), µm: its own depth if it has one, else the assembly's;
    /// `None` when glued.
    #[must_use]
    pub fn gap(&self, k: usize) -> Option<i32> {
        match self.assembly {
            Assembly::Glued => None,
            Assembly::Spaced { gap } => Some(
                self.gaps
                    .get(k)
                    .map(|g| g.get())
                    .filter(|&g| g > 0)
                    .unwrap_or_else(|| gap.get()),
            ),
        }
    }

    /// Every gap, back to front (none when glued or single-layer), µm.
    #[must_use]
    pub fn gap_list(&self) -> Vec<i32> {
        (0..self.layers.len().saturating_sub(1))
            .filter_map(|k| self.gap(k))
            .collect()
    }

    /// The gaps between layers `i` and `j` (`i < j`), summed, µm.
    #[must_use]
    pub fn gaps_between(&self, i: usize, j: usize) -> i32 {
        (i..j).filter_map(|k| self.gap(k)).sum()
    }
}

/// What this project is cut from, on which machine and for which software,
/// and how its layers are stained.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSetup {
    /// Machine profile id.
    pub machine: String,
    /// The woods (material profile ids) of the layers that have one of their
    /// own; every other layer is cut from the piece's.
    pub stock_by_layer: BTreeMap<LayerId, String>,
    /// Laser software.
    pub laser_software: LaserSoftware,
    /// The piece's wood, by its material profile's id. Missing in files from
    /// before it was kept, which are for whatever wood is in use, and not
    /// written when there's none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wood: Option<String>,
    /// The stain plan, by its name: one stain, mixed to a strength of its
    /// own for each layer. Not written when the layers aren't stained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stain: Option<String>,
}

/// The undoable root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// File format.
    pub format: FormatVersion,
    /// Project name (non-geometric).
    pub name: String,
    /// The design.
    pub piece: Arc<Piece>,
    /// What the design was made from, if from a style: it can be made again
    /// from this at another size or layer count. Missing in older files and
    /// not written when there's none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<Arc<crate::recipe::Recipe>>,
    /// The design as the recipe made it, where its layers have been changed
    /// by hand since: what differs is yours, and stays when it's made again
    /// ([`crate::again`]). Not written when nothing does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Arc<Piece>>,
    /// Machine, woods and stain.
    pub setup: Arc<JobSetup>,
}

/// An acknowledgement ("Cut as is").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ack {
    /// When, as an ISO date-time string supplied by the shell's clock.
    pub at: String,
}

/// The project plus what lives outside undo: acknowledgements and history
/// (Ctrl+Z never changes checks; ADR-0005).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    /// The undoable root.
    pub project: Arc<Project>,
    /// "Cut as is" acknowledgements by issue.
    pub acks: BTreeMap<IssueId, Ack>,
    /// Earlier designs to go back to.
    pub history: History,
}

impl Document {
    /// A project with nothing accepted and nothing to go back to.
    #[must_use]
    pub fn new(project: Project) -> Self {
        Self {
            project: Arc::new(project),
            acks: BTreeMap::new(),
            history: History::default(),
        }
    }
}

/// Paths to every band, for Shuffle and invariants.
pub fn band_paths(piece: &Piece) -> Vec<(ElementPath, BandId)> {
    piece
        .layers
        .iter()
        .flat_map(|l| {
            l.bands.iter().map(move |b| {
                (
                    ElementPath::root()
                        .child(PathSeg::Layer(l.id))
                        .child(PathSeg::Band(b.id)),
                    b.id,
                )
            })
        })
        .collect()
}

// Canonical encodings for stage keys (ARCHITECTURE §7). Enum tags are stable
// numbers, never declaration order; fields are framed in declaration order.
// **Never renumber a tag.**
mod canon_impls {
    use super::{Assembly, Band, LayerRole, Outline, ParamKey, ParamValue};
    use crate::canon::{Canon, CanonError, Encoder};

    impl Canon for ParamKey {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            e.str(&self.0)
        }
    }

    impl Canon for ParamValue {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            match self {
                ParamValue::Int(v) => {
                    e.tag(1);
                    e.field(v)
                }
                ParamValue::Len(v) => {
                    e.tag(2);
                    e.field(v)
                }
                ParamValue::Bool(v) => {
                    e.tag(3);
                    e.field(v)
                }
                ParamValue::Text(v) => {
                    e.tag(4);
                    e.field(v)
                }
            }
        }
    }

    impl Canon for Band {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            e.field(&self.id)?;
            e.field(&self.family)?;
            e.field(&self.params)?;
            e.field(&self.seed)
        }
    }

    impl Canon for Outline {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            match self {
                Outline::Circle { diameter } => {
                    e.tag(1);
                    e.field(diameter)
                }
                Outline::RoundedRect { w, h, r, frame } => {
                    // Without a frame it keeps the keys it always had.
                    e.tag(if frame.is_some() { 5 } else { 2 });
                    e.field(w)?;
                    e.field(h)?;
                    e.field(r)?;
                    frame.iter().try_for_each(|f| e.field(f))
                }
                Outline::Silhouette {
                    w,
                    h,
                    frame,
                    points,
                    regions,
                } => {
                    e.tag(3);
                    e.field(w)?;
                    e.field(h)?;
                    e.field(frame)?;
                    e.u32(Encoder::len_u32(points.len())?);
                    for &(x, y) in points.iter() {
                        e.i32(x);
                        e.i32(y);
                    }
                    // Regions only when there are any, so a silhouette
                    // without them keeps its keys.
                    if !regions.is_empty() {
                        e.tag(4);
                        e.u32(Encoder::len_u32(regions.len())?);
                        for (id, pts) in regions.iter() {
                            e.field(id)?;
                            e.u32(Encoder::len_u32(pts.len())?);
                            for &(x, y) in pts {
                                e.i32(x);
                                e.i32(y);
                            }
                        }
                    }
                    Ok(())
                }
            }
        }
    }

    impl Canon for Assembly {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            match self {
                Assembly::Glued => {
                    e.tag(1);
                    Ok(())
                }
                Assembly::Spaced { gap } => {
                    e.tag(2);
                    e.field(gap)
                }
            }
        }
    }

    impl Canon for LayerRole {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            e.tag(match self {
                LayerRole::Front => 1,
                LayerRole::Body => 2,
                LayerRole::Back => 3,
            });
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::canon::encode;
        use crate::units::Um;

        #[test]
        fn tags_tell_variants_apart() {
            let a = encode(&ParamValue::Int(5)).unwrap();
            let b = encode(&ParamValue::Len(Um::new_checked(5).unwrap())).unwrap();
            assert_ne!(a, b);
            let glued = encode(&Assembly::Glued).unwrap();
            let spaced = encode(&Assembly::Spaced { gap: Um::ZERO }).unwrap();
            assert_ne!(glued, spaced);
        }
    }
}
