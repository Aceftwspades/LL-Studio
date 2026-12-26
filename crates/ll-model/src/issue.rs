//! Design findings (ARCHITECTURE §3). UI words: error ✕ / note to check ⚠ / info ⓘ.

use crate::canon::{Canon, CanonError, Encoder, derive};
use crate::ids::{ElementPath, LayerId, PartId, StageId};
use crate::words::square_cm;
use serde::{Deserialize, Serialize};

/// How serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    /// Blocks export (UI: error ✕).
    Hard,
    /// Needs "Cut as is" before export (UI: note to check ⚠).
    Advisory,
    /// Shown only (UI: info ⓘ).
    Info,
}

/// What was found. Each code has a **stable tag** (never its declaration
/// order), a default severity and the stage that produces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IssueCode {
    /// A layer isn't one connected sheet.
    NotConnected,
    /// A cut path isn't closed.
    OpenPath,
    /// A wall is thinner than the minimum width.
    ThinWall,
    /// A gap is narrower than the minimum gap.
    NarrowGap,
    /// A part hangs by one place that's too narrow for how far the part
    /// reaches from it (PLAN §6.3's neck rule, grain-aware).
    ThinBridge,
    /// A construction feature (tab, pin, label, jig) couldn't be built validly.
    FeatureFailed,
    /// The parts don't fit the available sheets.
    SheetsDontFit,
    /// The laser can't do an operation the design needs.
    UnsupportedOperation,
    /// The face filter turned a small hole solid.
    FaceFilled,
    /// A hidden construction feature (spacer, label, pin) can be seen from the
    /// front at the viewing angle, or doesn't sit fully on its layer.
    FeatureVisible,
    /// Glued: the glueable area between a layer and the one on it is under 8%
    /// of the upper layer (PLAN §6.5).
    GlueArea,
    /// Glued: part of the upper layer is more than 35 mm from any glue (it can
    /// lift or rattle).
    GlueReach,
    /// Hardly any of a layer shows past the layers in front: under 5% of the
    /// front window (v2.1 §8.3's invisible layer, a tier-1 aesthetic note),
    /// and under a tenth of its own wood there.
    LayerHidden,
}

impl IssueCode {
    /// Every code, for exhaustive tests.
    pub const ALL: [IssueCode; 13] = [
        IssueCode::NotConnected,
        IssueCode::OpenPath,
        IssueCode::ThinWall,
        IssueCode::NarrowGap,
        IssueCode::ThinBridge,
        IssueCode::FeatureFailed,
        IssueCode::SheetsDontFit,
        IssueCode::UnsupportedOperation,
        IssueCode::FaceFilled,
        IssueCode::FeatureVisible,
        IssueCode::GlueArea,
        IssueCode::GlueReach,
        IssueCode::LayerHidden,
    ];

    /// Stable canonical tag. **Never reuse or renumber a tag.**
    pub const fn tag(self) -> u16 {
        match self {
            IssueCode::NotConnected => 1,
            IssueCode::OpenPath => 2,
            IssueCode::ThinWall => 3,
            IssueCode::ThinBridge => 4,
            IssueCode::FeatureFailed => 5,
            IssueCode::SheetsDontFit => 6,
            IssueCode::UnsupportedOperation => 7,
            IssueCode::FaceFilled => 8,
            IssueCode::NarrowGap => 9,
            IssueCode::FeatureVisible => 10,
            IssueCode::GlueArea => 11,
            IssueCode::GlueReach => 12,
            IssueCode::LayerHidden => 13,
        }
    }

    /// Default severity (PLAN §6.3).
    pub const fn severity(self) -> Severity {
        match self {
            IssueCode::NotConnected
            | IssueCode::OpenPath
            | IssueCode::FeatureFailed
            | IssueCode::SheetsDontFit
            | IssueCode::UnsupportedOperation => Severity::Hard,
            IssueCode::ThinWall
            | IssueCode::ThinBridge
            | IssueCode::NarrowGap
            | IssueCode::FeatureVisible
            | IssueCode::GlueArea
            | IssueCode::GlueReach => Severity::Advisory,
            IssueCode::FaceFilled | IssueCode::LayerHidden => Severity::Info,
        }
    }

    /// What it means, in plain words (for lists; reports may add numbers).
    pub const fn words(self) -> &'static str {
        match self {
            IssueCode::NotConnected => "a piece would fall out (it isn't one connected sheet)",
            IssueCode::OpenPath => "a cut path isn't closed",
            IssueCode::ThinWall => {
                "a wall is thinner than the minimum width (on solid wood, more across the grain)"
            }
            IssueCode::NarrowGap => "a gap is narrower than the minimum gap",
            IssueCode::ThinBridge => {
                "a part hangs by a wall too thin for how far it reaches: a touch at its far end can snap it"
            }
            IssueCode::FeatureFailed => "a pattern or feature couldn't be made",
            IssueCode::SheetsDontFit => "the parts don't fit the sheets",
            IssueCode::UnsupportedOperation => "the laser can't do an operation this needs",
            IssueCode::FaceFilled => "a cell too small to cut stays solid",
            IssueCode::FeatureVisible => {
                "a spacer, label or pin would show from the front at 30°, or sits over a hole"
            }
            IssueCode::GlueArea => {
                "little glue area on the layer behind (under 8% of this layer): it may not hold"
            }
            IssueCode::GlueReach => {
                "part of this layer is more than 35 mm from any glue: it may lift or rattle"
            }
            IssueCode::LayerHidden => "hardly any of this layer shows past the layers in front",
        }
    }

    /// The stage that produces this code; the export gate must include it.
    pub const fn producer(self) -> StageId {
        match self {
            IssueCode::NotConnected | IssueCode::OpenPath | IssueCode::ThinBridge => {
                StageId::ValidateLayer
            }
            IssueCode::ThinWall | IssueCode::NarrowGap => StageId::ValidateFull,
            IssueCode::FeatureFailed => StageId::Compose,
            IssueCode::FeatureVisible => StageId::Cover,
            IssueCode::SheetsDontFit => StageId::Nest,
            IssueCode::UnsupportedOperation => StageId::ResolveProfiles,
            IssueCode::FaceFilled => StageId::Clean,
            IssueCode::GlueArea | IssueCode::GlueReach => StageId::Glue,
            IssueCode::LayerHidden => StageId::Reveal,
        }
    }
}

/// What's said of a layer of which only `shows` µm² can be seen past those
/// in front of it ([`IssueCode::LayerHidden`]).
#[must_use]
pub fn hidden(shows: i64) -> String {
    let past = "past the layers in front";
    // (Under a square 2 mm across: nothing anyone would find.)
    if shows < 5_000_000 {
        format!("none of it shows {past}")
    } else {
        let shows = square_cm(shows);
        format!("hardly any of it shows {past}: {shows} in all")
    }
}

impl Canon for IssueCode {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.tag(self.tag());
        Ok(())
    }
}

/// What an issue is about.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Subject {
    /// The layer, if any.
    pub layer: Option<LayerId>,
    /// The part, if any.
    pub part: Option<PartId>,
    /// The element.
    pub path: ElementPath,
}

/// Stable identity of a finding: survives unrelated edits, changes when the
/// problem changes. Acknowledgements are keyed by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IssueId(pub [u8; 32]);

impl IssueId {
    /// `derive_key("ll-studio issue v1 canon1", canon(code tag, sorted subject
    /// paths, location in 1 mm cells, value bucket))`.
    pub fn derive(
        code: IssueCode,
        subjects: &[Subject],
        location_um: Option<(i32, i32)>,
        value_bucket: i64,
    ) -> Result<IssueId, CanonError> {
        let mut paths: Vec<ElementPath> = subjects.iter().map(|s| s.path.clone()).collect();
        paths.sort();
        let cell = location_um
            .map(|(x, y)| (i64::from(x).div_euclid(1000), i64::from(y).div_euclid(1000)));
        struct Key<'a>(IssueCode, &'a [ElementPath], Option<(i64, i64)>, i64);
        impl Canon for Key<'_> {
            fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
                e.field(&self.0)?;
                e.field(self.1)?;
                e.field(&self.2)?;
                e.field(&self.3)
            }
        }
        derive(
            "ll-studio issue v1 canon1",
            &Key(code, &paths, cell, value_bucket),
        )
        .map(IssueId)
    }
}

/// One finding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    /// Stable identity.
    pub id: IssueId,
    /// Severity (normally `code.severity()`).
    pub severity: Severity,
    /// What was found.
    pub code: IssueCode,
    /// What it is about.
    pub subjects: Vec<Subject>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PathSeg;
    use std::collections::BTreeSet;

    fn subj(layer: u32) -> Subject {
        Subject {
            layer: Some(LayerId::new(layer)),
            part: None,
            path: ElementPath::root().child(PathSeg::Layer(LayerId::new(layer))),
        }
    }

    #[test]
    fn tags_are_unique() {
        let tags: BTreeSet<u16> = IssueCode::ALL.iter().map(|c| c.tag()).collect();
        assert_eq!(tags.len(), IssueCode::ALL.len());
    }

    #[test]
    fn id_is_stable_within_a_cell_and_changes_with_the_problem() {
        let a =
            IssueId::derive(IssueCode::ThinBridge, &[subj(7)], Some((10_100, 2_900)), 8).unwrap();
        let same_cell =
            IssueId::derive(IssueCode::ThinBridge, &[subj(7)], Some((10_900, 2_100)), 8).unwrap();
        let moved =
            IssueId::derive(IssueCode::ThinBridge, &[subj(7)], Some((11_100, 2_900)), 8).unwrap();
        let other_value =
            IssueId::derive(IssueCode::ThinBridge, &[subj(7)], Some((10_100, 2_900)), 9).unwrap();
        assert_eq!(a, same_cell);
        assert_ne!(a, moved);
        assert_ne!(a, other_value);
    }

    #[test]
    fn subject_order_does_not_matter() {
        let ab = IssueId::derive(IssueCode::ThinWall, &[subj(1), subj(2)], None, 0).unwrap();
        let ba = IssueId::derive(IssueCode::ThinWall, &[subj(2), subj(1)], None, 0).unwrap();
        assert_eq!(ab, ba);
    }

    #[test]
    fn negative_coordinates_use_floor_cells() {
        let a = IssueId::derive(IssueCode::OpenPath, &[], Some((-1, 0)), 0).unwrap();
        let b = IssueId::derive(IssueCode::OpenPath, &[], Some((-999, 0)), 0).unwrap();
        let c = IssueId::derive(IssueCode::OpenPath, &[], Some((1, 0)), 0).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
