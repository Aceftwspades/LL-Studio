//! The project model (ARCHITECTURE §3), M1 v0: the shadow-box and ornament
//! forms. Immutable and structurally shared: every edit builds a new root and
//! shares untouched subtrees through `Arc`.

use crate::format::FormatVersion;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    },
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
    /// Bands, outermost first.
    pub bands: Vec<Arc<Band>>,
}

/// Make-workspace options (UI §4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MakeOptions {
    /// Registration pins in hidden areas.
    pub pins: bool,
    /// Labels in hidden areas.
    pub labels: bool,
    /// Glue-dot map and glue-zone engrave (glued only).
    pub glue_map: bool,
}

impl Default for MakeOptions {
    fn default() -> Self {
        Self {
            pins: true,
            labels: true,
            glue_map: true,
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

/// Machine, stock and laser software for this project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSetup {
    /// Machine profile id.
    pub machine: String,
    /// Stock profile id per layer.
    pub stock_by_layer: BTreeMap<LayerId, String>,
    /// Laser software.
    pub laser_software: LaserSoftware,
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
    /// Machine and stock.
    pub setup: Arc<JobSetup>,
}

/// An acknowledgement ("Cut as is").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ack {
    /// When, as an ISO date-time string supplied by the shell's clock.
    pub at: String,
}

/// Shuffle and variation results (UI history strip).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    /// Entries, oldest first.
    pub entries: Vec<HistoryEntry>,
}

/// One history entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Stable id.
    pub id: u32,
    /// The design at that point.
    pub piece: Arc<Piece>,
    /// Starred entries are saved and never evicted.
    pub starred: bool,
}

/// The project plus what lives outside undo: acknowledgements and history
/// (Ctrl+Z never changes checks; ADR-0005).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    /// The undoable root.
    pub project: Arc<Project>,
    /// "Cut as is" acknowledgements by issue.
    pub acks: BTreeMap<IssueId, Ack>,
    /// History strip.
    pub history: History,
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
