//! Stage keys (ARCHITECTURE §4, §7).
//!
//! `stage_key = keyed_hash(STAGE_KEYS[stage], canon(inputs, fingerprint, lod))`,
//! where `inputs` is the stage's own [`StageInputs`] struct with upstream outputs
//! replaced by their keys. Because the key is computed from the **same struct**
//! the stage function receives, a stage can't read something its key omits.

use crate::fingerprint::fingerprint;
use crate::stages;
use ll_model::canon::{Canon, CanonError, Encoder, encode};
use ll_model::ids::StageId;

/// Level of detail: coarse while dragging, full for checks and export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lod {
    /// Coarse flattening, finalize as pass-through, no full validation.
    Coarse,
    /// Export quality.
    Full,
}

impl Canon for Lod {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.tag(match self {
            Lod::Coarse => 1,
            Lod::Full => 2,
        });
        Ok(())
    }
}

/// A stage key: 32 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StageKey(pub [u8; 32]);

impl Canon for StageKey {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.bytes(&self.0)
    }
}

impl std::fmt::Display for StageKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for b in &self.0[..6] {
            write!(f, "{b:02x}")?;
        }
        f.write_str("…")
    }
}

/// A stage's complete input. Upstream outputs appear as their [`StageKey`]s.
pub trait StageInputs: Canon {
    /// The stage these inputs belong to.
    const STAGE: StageId;
}

/// Derives the key for `inputs` at `lod`.
pub fn stage_key<I: StageInputs>(inputs: &I, lod: Lod) -> Result<StageKey, CanonError> {
    struct Framed<'a, I>(&'a I, [u8; 32], Lod);
    impl<I: Canon> Canon for Framed<'_, I> {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            e.field(self.0)?;
            e.bytes(&self.1)?;
            e.field(&self.2)
        }
    }
    let bytes = encode(&Framed(inputs, fingerprint(), lod))?;
    Ok(StageKey(
        *blake3::keyed_hash(&stages::key_context(I::STAGE), &bytes).as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct ArrangeIn {
        profiles: StageKey,
        folds: u32,
        seed: u64,
    }
    impl Canon for ArrangeIn {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            e.field(&self.profiles)?;
            e.field(&self.folds)?;
            e.field(&self.seed)
        }
    }
    impl StageInputs for ArrangeIn {
        const STAGE: StageId = StageId::Arrange;
    }

    struct ComposeIn(ArrangeIn);
    impl Canon for ComposeIn {
        fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
            self.0.canon(e)
        }
    }
    impl StageInputs for ComposeIn {
        const STAGE: StageId = StageId::Compose;
    }

    fn base() -> ArrangeIn {
        ArrangeIn {
            profiles: StageKey([7; 32]),
            folds: 12,
            seed: 42,
        }
    }

    #[test]
    fn deterministic() {
        assert_eq!(
            stage_key(&base(), Lod::Full).unwrap(),
            stage_key(&base(), Lod::Full).unwrap()
        );
    }

    #[test]
    fn lod_is_part_of_the_key() {
        assert_ne!(
            stage_key(&base(), Lod::Full).unwrap(),
            stage_key(&base(), Lod::Coarse).unwrap()
        );
    }

    #[test]
    fn the_same_bytes_under_another_stage_give_another_key() {
        assert_ne!(
            stage_key(&base(), Lod::Full).unwrap(),
            stage_key(&ComposeIn(base()), Lod::Full).unwrap()
        );
    }

    /// The key-completeness pattern (ARCHITECTURE §4): mutating any field the
    /// stage receives changes its key.
    #[test]
    fn every_input_field_changes_the_key() {
        let k = stage_key(&base(), Lod::Full).unwrap();
        let mutations: [fn(&mut ArrangeIn); 3] = [
            |i| i.profiles = StageKey([8; 32]),
            |i| i.folds += 1,
            |i| i.seed ^= 1,
        ];
        for m in mutations {
            let mut i = base();
            m(&mut i);
            assert_ne!(stage_key(&i, Lod::Full).unwrap(), k);
        }
    }
}
