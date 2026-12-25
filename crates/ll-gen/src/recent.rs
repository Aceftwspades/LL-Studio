//! What the slowest steps made last, kept so that a piece's layers, and the
//! next look at it, share one: reaction–diffusion's field, a relief's land.
//!
//! Only for steps that make the same from the same key every time, so
//! nobody can tell whether a result was kept or made again. A few are kept,
//! the least lately asked for going first.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The last few things made, each under the key it was made from.
pub(crate) struct Recent<K, V> {
    /// The latest asked for last.
    kept: Mutex<Vec<Kept<K, V>>>,
    most: usize,
}

/// A key, and what's made of it once that's done.
type Kept<K, V> = (K, Arc<OnceLock<V>>);

impl<K: PartialEq, V: Clone> Recent<K, V> {
    /// Keeps at most `most` (at least one).
    pub(crate) const fn new(most: usize) -> Self {
        Self {
            kept: Mutex::new(Vec::new()),
            most,
        }
    }

    /// What `make` makes of `key`: the one kept if there is one. Whoever asks
    /// for the same while it's being made waits for it, and nobody else does.
    pub(crate) fn get(&self, key: K, make: impl FnOnce() -> V) -> V {
        let place = {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let entry = match kept.iter().position(|(k, _)| *k == key) {
                Some(i) => kept.remove(i),
                None => {
                    if kept.len() >= self.most.max(1) {
                        kept.remove(0);
                    }
                    (key, Arc::default())
                }
            };
            let place = Arc::clone(&entry.1);
            kept.push(entry);
            place
        };
        place.get_or_init(make).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn what_was_made_lately_isnt_made_again() {
        let recent: Recent<u32, u32> = Recent::new(2);
        let made = AtomicU32::new(0);
        let square = |k: u32| {
            recent.get(k, || {
                made.fetch_add(1, Ordering::Relaxed);
                k * k
            })
        };
        assert_eq!((square(3), square(3), square(4)), (9, 9, 16));
        assert_eq!(made.load(Ordering::Relaxed), 2);
        // Three was asked for last, so five takes four's place.
        assert_eq!((square(3), square(5), square(3)), (9, 25, 9));
        assert_eq!(made.load(Ordering::Relaxed), 3);
        assert_eq!(square(4), 16);
        assert_eq!(made.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn whoever_asks_at_once_shares_one() {
        let recent: Recent<&str, u32> = Recent::new(4);
        let made = AtomicU32::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let got = recent.get("land", || {
                        std::thread::yield_now();
                        made.fetch_add(1, Ordering::Relaxed) + 7
                    });
                    assert_eq!(got, 7);
                });
            }
        });
        assert_eq!(made.load(Ordering::Relaxed), 1);
    }
}
