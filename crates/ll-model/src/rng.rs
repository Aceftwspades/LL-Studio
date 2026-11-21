//! The project's own deterministic RNG (ARCHITECTURE §3, `RNG_ID`).
//!
//! SplitMix64 expands a seed into Xoshiro256** state (as Vigna recommends);
//! sampling algorithms are fixed here, because each one affects cut output.
//! Test vectors come from Vigna's reference C (`fixtures/oracles/vigna`).

use crate::canon::{CanonError, derive};
use crate::ids::ElementPath;

/// Identifies the generator and sampling rules; part of the engine fingerprint.
pub const RNG_ID: &str = "sm64-x256ss-v1";

/// SplitMix64.
#[derive(Clone, Debug)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Seeds the generator.
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }
    /// The next output.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Xoshiro256**, seeded through SplitMix64.
#[derive(Clone, Debug)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Seeds from a 64-bit value: the state is four SplitMix64 outputs.
    pub fn new(seed: u64) -> Self {
        let mut sm = SplitMix64::new(seed);
        Self {
            s: [sm.next_u64(), sm.next_u64(), sm.next_u64(), sm.next_u64()],
        }
    }

    /// The next raw output.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Uniform in [0, 1): the top 53 bits scaled by 2⁻⁵³.
    pub fn f64(&mut self) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "53-bit value is exact in f64")]
        let v = (self.next_u64() >> 11) as f64;
        v * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform in [0, n), unbiased (Lemire's multiply-shift with rejection). `n > 0`.
    pub fn below(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0, "below(0)");
        let n = n.max(1);
        let threshold = n.wrapping_neg() % n;
        loop {
            let m = u128::from(self.next_u64()) * u128::from(n);
            #[expect(clippy::cast_possible_truncation, reason = "low 64 bits by design")]
            let low = m as u64;
            if low >= threshold {
                return (m >> 64) as u64;
            }
        }
    }

    /// Uniform in [a, b): `a + (b − a)·f64()`.
    pub fn range_f64(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f64()
    }

    /// Fisher–Yates, from the last index down.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let bound = u64::try_from(i + 1).unwrap_or(u64::MAX);
            let j = usize::try_from(self.below(bound)).unwrap_or(0);
            items.swap(i, j);
        }
    }
}

/// A scope's seed: `derive_key("ll-studio seed v1 canon1", canon(project_seed, path))`,
/// first 8 bytes little-endian (ARCHITECTURE §3).
pub fn scope_seed(project_seed: u64, path: &ElementPath) -> Result<u64, CanonError> {
    let key = derive("ll-studio seed v1 canon1", &(project_seed, path.clone()))?;
    let mut first = [0u8; 8];
    first.copy_from_slice(&key[..8]);
    Ok(u64::from_le_bytes(first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{BandId, LayerId, PathSeg};

    const VIGNA: &str = include_str!("../../../fixtures/oracles/vigna/expected.txt");

    fn expected(prefix: &str, seed: &str) -> Vec<u64> {
        let line = VIGNA
            .lines()
            .find(|l| l.starts_with(&format!("{prefix} seed={seed}:")))
            .unwrap();
        line.split_whitespace()
            .skip(2)
            .map(|h| u64::from_str_radix(h.trim_start_matches("0x"), 16).unwrap())
            .collect()
    }

    #[test]
    fn matches_vigna_reference_c() {
        for (seed, label) in [
            (0u64, "0000000000000000"),
            (0x0123_4567_89ab_cdef, "0123456789abcdef"),
        ] {
            let mut sm = SplitMix64::new(seed);
            let got: Vec<u64> = (0..8).map(|_| sm.next_u64()).collect();
            assert_eq!(got, expected("splitmix64", label), "splitmix64 {label}");
            let mut x = Rng::new(seed);
            let got: Vec<u64> = (0..8).map(|_| x.next_u64()).collect();
            assert_eq!(got, expected("xoshiro256**", label), "xoshiro256** {label}");
        }
    }

    #[test]
    fn sampling_stays_in_range() {
        let mut r = Rng::new(42);
        for _ in 0..10_000 {
            let f = r.f64();
            assert!((0.0..1.0).contains(&f));
            assert!(r.below(7) < 7);
            let v = r.range_f64(-2.0, 3.0);
            assert!((-2.0..3.0).contains(&v));
        }
        assert_eq!(r.below(1), 0);
    }

    #[test]
    fn below_is_roughly_uniform() {
        let mut r = Rng::new(7);
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[usize::try_from(r.below(6)).unwrap()] += 1;
        }
        assert!(
            counts.iter().all(|&c| (9_400..10_600).contains(&c)),
            "{counts:?}"
        );
    }

    #[test]
    fn shuffle_is_a_deterministic_permutation() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        Rng::new(99).shuffle(&mut a);
        Rng::new(99).shuffle(&mut b);
        assert_eq!(a, b);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(a, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn scope_seeds_differ_by_path_and_are_stable() {
        let l = ElementPath::root().child(PathSeg::Layer(LayerId::new(1)));
        let b = l.child(PathSeg::Band(BandId::new(2)));
        let s1 = scope_seed(42, &l).unwrap();
        assert_ne!(s1, scope_seed(42, &b).unwrap());
        assert_ne!(s1, scope_seed(43, &l).unwrap());
        assert_eq!(s1, scope_seed(42, &l).unwrap());
    }
}
