//! The engine fingerprint (ARCHITECTURE §10): blake3 over the geometry crate
//! versions, every stage version, `CANON_VERSION` and `RNG_ID`. Shown as 8 hex
//! characters in About, `--diag`, `exports.ron` and the assembly sheet.

use crate::stages;
use ll_model::canon::{CANON_VERSION, Canon, CanonError, Encoder, encode};
use ll_model::rng::RNG_ID;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/geometry_versions.rs"));

struct Inputs;

impl Canon for Inputs {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        let crates: Vec<(String, String)> = GEOMETRY_VERSIONS
            .iter()
            .map(|&(n, v)| (n.to_owned(), v.to_owned()))
            .collect();
        e.field(&crates)?;
        let table: Vec<(String, u32)> = stages::ALL
            .iter()
            .map(|&s| (stages::name(s).to_owned(), stages::version(s)))
            .collect();
        e.field(&table)?;
        e.field(&CANON_VERSION)?;
        e.field(RNG_ID)
    }
}

/// The full 32-byte fingerprint (computed once per process).
pub fn fingerprint() -> [u8; 32] {
    static FP: OnceLock<[u8; 32]> = OnceLock::new();
    *FP.get_or_init(|| {
        // Inputs are plain strings and integers, so encoding cannot fail.
        let bytes = encode(&Inputs).unwrap_or_default();
        blake3::derive_key("ll-studio engine fingerprint v1", &bytes)
    })
}

/// The first 4 bytes as 8 lowercase hex characters, e.g. `a1b2c3d4`.
pub fn fingerprint_hex8() -> String {
    fingerprint()[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_within_a_process_and_eight_hex() {
        assert_eq!(fingerprint(), fingerprint());
        let h = fingerprint_hex8();
        assert_eq!(h.len(), 8);
        assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn includes_the_pinned_geometry_crates() {
        // i_overlay is in Cargo.lock (ll-core dev-dependency until M1 uses it).
        assert!(
            GEOMETRY_VERSIONS
                .iter()
                .any(|&(n, v)| n == "i_overlay" && v == "9.2.0"),
            "{GEOMETRY_VERSIONS:?}"
        );
        assert!(GEOMETRY_VERSIONS.windows(2).all(|w| w[0] <= w[1]), "sorted");
    }
}
