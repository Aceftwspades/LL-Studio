//! The coordinator-owned, byte-weighted cache with pinning (ARCHITECTURE §7).
//!
//! Only the coordinator thread touches it, so it has no locks. Recency is a
//! `BTreeMap<tick, key>` (deterministic, no hashing; a few hundred entries).
//! Evicted values are **returned** so the coordinator can hand them to the drop
//! thread instead of freeing large geometry on its own thread.

use crate::key::StageKey;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

struct Entry<V> {
    value: Arc<V>,
    bytes: u64,
    tick: u64,
}

/// A byte-weighted LRU cache with pinned entries.
pub struct Cache<V> {
    budget: u64,
    used: u64,
    tick: u64,
    entries: BTreeMap<StageKey, Entry<V>>,
    order: BTreeMap<u64, StageKey>,
    pinned: BTreeSet<StageKey>,
}

impl<V> Cache<V> {
    /// An empty cache holding at most `budget` bytes of unpinned entries.
    pub fn new(budget: u64) -> Self {
        Self {
            budget,
            used: 0,
            tick: 0,
            entries: BTreeMap::new(),
            order: BTreeMap::new(),
            pinned: BTreeSet::new(),
        }
    }

    /// Bytes currently held (pinned entries included).
    pub fn used_bytes(&self) -> u64 {
        self.used
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn touch(&mut self, key: StageKey) {
        if let Some(e) = self.entries.get_mut(&key) {
            self.order.remove(&e.tick);
            self.tick += 1;
            e.tick = self.tick;
            self.order.insert(self.tick, key);
        }
    }

    /// Looks a key up and marks it most recently used.
    pub fn get(&mut self, key: &StageKey) -> Option<Arc<V>> {
        let value = self.entries.get(key).map(|e| Arc::clone(&e.value))?;
        self.touch(*key);
        Some(value)
    }

    /// Looks a key up without changing recency.
    pub fn peek(&self, key: &StageKey) -> Option<&Arc<V>> {
        self.entries.get(key).map(|e| &e.value)
    }

    /// Inserts (or replaces) an entry weighing `bytes`, then evicts down to the
    /// budget. Returns the evicted values (including a replaced one).
    #[must_use = "hand evicted values to the drop thread"]
    pub fn insert(&mut self, key: StageKey, value: Arc<V>, bytes: u64) -> Vec<Arc<V>> {
        let mut evicted = Vec::new();
        if let Some(old) = self.remove(&key) {
            evicted.push(old);
        }
        self.tick += 1;
        self.used += bytes;
        self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                tick: self.tick,
            },
        );
        self.order.insert(self.tick, key);
        evicted.extend(self.evict_to_budget());
        evicted
    }

    /// Removes an entry, returning its value.
    pub fn remove(&mut self, key: &StageKey) -> Option<Arc<V>> {
        let e = self.entries.remove(key)?;
        self.order.remove(&e.tick);
        self.used -= e.bytes;
        self.pinned.remove(key);
        Some(e.value)
    }

    /// Replaces the pinned set (the current rev's Full-LOD checkpoints).
    /// Unknown keys are ignored. Returns values evicted by the change.
    #[must_use = "hand evicted values to the drop thread"]
    pub fn set_pinned(&mut self, keys: impl IntoIterator<Item = StageKey>) -> Vec<Arc<V>> {
        self.pinned = keys
            .into_iter()
            .filter(|k| self.entries.contains_key(k))
            .collect();
        self.evict_to_budget()
    }

    /// Is this key pinned?
    pub fn is_pinned(&self, key: &StageKey) -> bool {
        self.pinned.contains(key)
    }

    /// Bytes held by pinned entries.
    pub fn pinned_bytes(&self) -> u64 {
        self.pinned
            .iter()
            .filter_map(|k| self.entries.get(k))
            .map(|e| e.bytes)
            .sum()
    }

    /// Evicts least-recently-used unpinned entries until within budget. Pinned
    /// entries are never evicted, so the cache can exceed the budget when the
    /// pins alone do (ARCHITECTURE §8 sizes the budget at 2× the pinned set).
    #[must_use = "hand evicted values to the drop thread"]
    pub fn evict_to_budget(&mut self) -> Vec<Arc<V>> {
        let mut evicted = Vec::new();
        if self.used <= self.budget {
            return evicted;
        }
        let candidates: Vec<StageKey> = self
            .order
            .values()
            .filter(|k| !self.pinned.contains(*k))
            .copied()
            .collect();
        for key in candidates {
            if self.used <= self.budget {
                break;
            }
            if let Some(v) = self.remove(&key) {
                evicted.push(v);
            }
        }
        evicted
    }

    /// Drops everything (used after a coordinator panic: the cache is
    /// content-addressed, so only time is lost). Returns the values.
    #[must_use = "hand evicted values to the drop thread"]
    pub fn clear(&mut self) -> Vec<Arc<V>> {
        self.order.clear();
        self.pinned.clear();
        self.used = 0;
        std::mem::take(&mut self.entries)
            .into_values()
            .map(|e| e.value)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn k(n: u8) -> StageKey {
        StageKey([n; 32])
    }

    #[test]
    fn evicts_least_recently_used_first() {
        let mut c: Cache<u8> = Cache::new(30);
        assert!(c.insert(k(1), Arc::new(1), 10).is_empty());
        assert!(c.insert(k(2), Arc::new(2), 10).is_empty());
        assert!(c.insert(k(3), Arc::new(3), 10).is_empty());
        assert!(c.get(&k(1)).is_some()); // 1 is now most recent; 2 is oldest
        let out = c.insert(k(4), Arc::new(4), 10);
        assert_eq!(out.iter().map(|v| **v).collect::<Vec<_>>(), vec![2]);
        assert!(c.peek(&k(2)).is_none() && c.peek(&k(1)).is_some());
        assert_eq!(c.used_bytes(), 30);
    }

    #[test]
    fn pinned_entries_survive_and_may_exceed_the_budget() {
        let mut c: Cache<u8> = Cache::new(15);
        let _ = c.insert(k(1), Arc::new(1), 10);
        let _ = c.set_pinned([k(1)]);
        let out = c.insert(k(2), Arc::new(2), 10);
        assert_eq!(
            out.iter().map(|v| **v).collect::<Vec<_>>(),
            vec![2],
            "the newcomer goes, the pin stays"
        );
        let _ = c.insert(k(3), Arc::new(3), 20);
        assert!(c.peek(&k(1)).is_some());
        assert_eq!(c.pinned_bytes(), 10);
    }

    #[test]
    fn replacing_returns_the_old_value() {
        let mut c: Cache<u8> = Cache::new(100);
        let _ = c.insert(k(1), Arc::new(1), 10);
        let out = c.insert(k(1), Arc::new(9), 20);
        assert_eq!(out.iter().map(|v| **v).collect::<Vec<_>>(), vec![1]);
        assert_eq!((c.len(), c.used_bytes()), (1, 20));
    }

    #[test]
    fn clear_returns_everything() {
        let mut c: Cache<u8> = Cache::new(100);
        let _ = c.insert(k(1), Arc::new(1), 10);
        let _ = c.insert(k(2), Arc::new(2), 10);
        let _ = c.set_pinned([k(1)]);
        assert_eq!(c.clear().len(), 2);
        assert!(c.is_empty() && c.used_bytes() == 0 && !c.is_pinned(&k(1)));
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert(u8, u64),
        Get(u8),
        Remove(u8),
        Pin(Vec<u8>),
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0u8..12, 1u64..40).prop_map(|(a, b)| Op::Insert(a, b)),
            (0u8..12).prop_map(Op::Get),
            (0u8..12).prop_map(Op::Remove),
            proptest::collection::vec(0u8..12, 0..4).prop_map(Op::Pin),
        ]
    }

    proptest! {
        /// Invariants under any operation sequence: byte accounting is exact;
        /// unpinned bytes stay within budget after every operation; pins never
        /// get evicted except by explicit removal.
        #[test]
        fn invariants_hold(ops in proptest::collection::vec(op(), 1..80)) {
            let mut c: Cache<u8> = Cache::new(100);
            let mut sizes: BTreeMap<u8, u64> = BTreeMap::new();
            for o in ops {
                match o {
                    Op::Insert(a, b) => { let _ = c.insert(k(a), Arc::new(a), b); sizes.insert(a, b); }
                    Op::Get(a) => { let _ = c.get(&k(a)); }
                    Op::Remove(a) => { let _ = c.remove(&k(a)); }
                    Op::Pin(v) => { let _ = c.set_pinned(v.into_iter().map(k)); }
                }
                let held: u64 = (0u8..12).filter(|a| c.peek(&k(*a)).is_some()).map(|a| sizes[&a]).sum();
                prop_assert_eq!(held, c.used_bytes());
                prop_assert!(c.used_bytes() <= 100 || c.used_bytes() == c.pinned_bytes(), "over budget with unpinned entries left");
            }
        }
    }
}
