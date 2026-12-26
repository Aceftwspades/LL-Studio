//! The stage table's versions and key contexts (ARCHITECTURE §4, §7).
//!
//! **Bump a stage's version whenever its output can change for the same
//! inputs.** CI enforces it (`cargo xtask check-stage-versions`), and the bump
//! needs a "Cut output" changelog line.

use ll_model::ids::StageId;

/// Every stage, in table order.
pub const ALL: [StageId; 16] = [
    StageId::ResolveProfiles,
    StageId::Arrange,
    StageId::Compose,
    StageId::Clean,
    StageId::Cover,
    StageId::Construct,
    StageId::Finalize,
    StageId::Reveal,
    StageId::ValidateQuick,
    StageId::ValidateFull,
    StageId::ValidateLayer,
    StageId::Glue,
    StageId::Nest,
    StageId::Export,
    StageId::Mesh2D,
    StageId::Thumbs,
];

/// A stage's short name, used in key contexts and reports.
pub const fn name(stage: StageId) -> &'static str {
    match stage {
        StageId::ResolveProfiles => "profiles",
        StageId::Arrange => "arrange",
        StageId::Compose => "compose",
        StageId::Clean => "clean",
        StageId::Cover => "cover",
        StageId::Construct => "construct",
        StageId::Finalize => "finalize",
        StageId::Reveal => "reveal",
        StageId::ValidateQuick => "validate_quick",
        StageId::ValidateFull => "validate_full",
        StageId::ValidateLayer => "validate_layer",
        StageId::Glue => "glue",
        StageId::Nest => "nest",
        StageId::Export => "export",
        StageId::Mesh2D => "mesh2d",
        StageId::Thumbs => "thumbs",
    }
}

/// The stage's output version. All start at 1.
pub const fn version(stage: StageId) -> u32 {
    match stage {
        StageId::ResolveProfiles => STAGE_VERSION_PROFILES,
        StageId::Arrange => STAGE_VERSION_ARRANGE,
        StageId::Compose => STAGE_VERSION_COMPOSE,
        StageId::Clean => STAGE_VERSION_CLEAN,
        StageId::Cover => STAGE_VERSION_COVER,
        StageId::Construct => STAGE_VERSION_CONSTRUCT,
        StageId::Finalize => STAGE_VERSION_FINALIZE,
        StageId::Reveal => STAGE_VERSION_REVEAL,
        StageId::ValidateQuick => STAGE_VERSION_VALIDATE_QUICK,
        StageId::ValidateFull => STAGE_VERSION_VALIDATE_FULL,
        StageId::ValidateLayer => STAGE_VERSION_VALIDATE_LAYER,
        StageId::Glue => STAGE_VERSION_GLUE,
        StageId::Nest => STAGE_VERSION_NEST,
        StageId::Export => STAGE_VERSION_EXPORT,
        StageId::Mesh2D => STAGE_VERSION_MESH2D,
        StageId::Thumbs => STAGE_VERSION_THUMBS,
    }
}

/// S1 ResolveProfiles.
pub const STAGE_VERSION_PROFILES: u32 = 3;
/// S2 Arrange.
pub const STAGE_VERSION_ARRANGE: u32 = 1;
/// S3 Compose.
pub const STAGE_VERSION_COMPOSE: u32 = 18;
/// S4 Clean.
pub const STAGE_VERSION_CLEAN: u32 = 1;
/// S5 Cover.
pub const STAGE_VERSION_COVER: u32 = 5;
/// S6 Construct.
pub const STAGE_VERSION_CONSTRUCT: u32 = 7;
/// S7 Finalize.
pub const STAGE_VERSION_FINALIZE: u32 = 7;
/// S8 Reveal.
pub const STAGE_VERSION_REVEAL: u32 = 3;
/// S9 ValidateQuick.
pub const STAGE_VERSION_VALIDATE_QUICK: u32 = 1;
/// S10 ValidateFull.
pub const STAGE_VERSION_VALIDATE_FULL: u32 = 1;
/// S10b ValidateLayer.
pub const STAGE_VERSION_VALIDATE_LAYER: u32 = 10;
/// S11 Glue.
pub const STAGE_VERSION_GLUE: u32 = 5;
/// S12 Nest.
pub const STAGE_VERSION_NEST: u32 = 1;
/// S13 Export.
pub const STAGE_VERSION_EXPORT: u32 = 13;
/// S14 Mesh2D.
pub const STAGE_VERSION_MESH2D: u32 = 2;
/// S15 Thumbs.
pub const STAGE_VERSION_THUMBS: u32 = 1;

/// The 32-byte keyed-hash key for a stage at its current version:
/// `derive_key("ll-studio/<stage>/v<N>", b"")`.
pub fn key_context(stage: StageId) -> [u8; 32] {
    blake3::derive_key(
        &format!("ll-studio/{}/v{}", name(stage), version(stage)),
        b"",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn names_and_contexts_are_unique() {
        let names: BTreeSet<_> = ALL.iter().map(|&s| name(s)).collect();
        assert_eq!(names.len(), ALL.len());
        let ctx: BTreeSet<_> = ALL.iter().map(|&s| key_context(s)).collect();
        assert_eq!(ctx.len(), ALL.len());
    }

    #[test]
    fn every_issue_producer_is_a_stage() {
        for code in ll_model::issue::IssueCode::ALL {
            assert!(ALL.contains(&code.producer()), "{code:?}");
        }
    }
}
