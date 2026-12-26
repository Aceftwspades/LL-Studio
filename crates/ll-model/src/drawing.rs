//! Layers in step: one drawing, cut at several depths. A relief's layers are,
//! and a rose window's. What's changed about the drawing is changed on all of
//! them ([`crate::edit`]), or they'd no longer fit each other.
//!
//! They are the bands of one pattern and one draw that say how many share it
//! (their setting `levels`, 0 for one with a pattern of its own). A
//! topographic relief's and a reaction–diffusion piece's are in step whenever
//! they share a draw: neither ever comes any other way.

use crate::ids::{BandId, LayerId};
use crate::project::{Band, ParamKey, ParamValue, Piece};

/// The patterns whose layers are in step whenever they share a draw.
const ALWAYS: [&str; 2] = ["topo", "reaction"];

/// How many layers share the drawing.
pub(crate) const LEVELS: &str = "levels";

fn setting<'a>(b: &'a Band, key: &str) -> Option<&'a ParamValue> {
    b.params.iter().find(|(k, _)| k.0 == key).map(|(_, v)| v)
}

/// How many layers `b` says it's in step with, itself among them.
fn levels(b: &Band) -> i64 {
    match setting(b, LEVELS) {
        Some(ParamValue::Int(n)) => *n,
        _ => 0,
    }
}

/// Whether `b` is a layer of a drawing, and not a pattern of its own.
#[must_use]
pub fn in_step(b: &Band) -> bool {
    ALWAYS.contains(&b.family.as_str()) || levels(b) > 0
}

/// Whether two bands are layers of one drawing.
pub(crate) fn same(a: &Band, b: &Band) -> bool {
    a.seed == b.seed && alike(a, b)
}

/// Whether they would be, if they were drawn alike.
pub(crate) fn alike(a: &Band, b: &Band) -> bool {
    a.family == b.family
        && in_step(a)
        && in_step(b)
        && (ALWAYS.contains(&a.family.as_str()) || levels(a) == levels(b))
        && setting(a, "region") == setting(b, "region")
}

/// Whether a setting of `family`'s is about the whole drawing, and so the
/// same on all its layers. The others are each layer's own: which of its
/// depths it is, the hole it hangs by, and how its holes are cut where the
/// drawing itself doesn't go by that.
#[must_use]
pub fn is_shared(family: &str, key: &ParamKey) -> bool {
    match key.0.as_str() {
        "level" | "hang_hole" | "corner" => false,
        "wall" => matches!(family, "deco" | "tracery" | "landscape"),
        "cell" => family != "regionfill",
        _ => true,
    }
}

impl Piece {
    /// The layers that are one drawing with `band`, itself among them, from
    /// the back. None for a pattern of its own.
    #[must_use]
    pub fn in_step(&self, band: &Band) -> Vec<(LayerId, BandId)> {
        let layers = self.layers.iter();
        layers
            .flat_map(|l| l.bands.iter().map(move |b| (l.id, b)))
            .filter(|(_, b)| same(b, band))
            .map(|(l, b)| (l, b.id))
            .collect()
    }
}
