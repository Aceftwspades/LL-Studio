//! Pictures kept between runs (the small ones of styles and projects): a
//! folder with a file for each, named after everything the picture is made
//! from. A change makes another file, and those not looked at for longest go
//! once the folder holds more than it may.
//!
//! Nothing here is the user's work: if the folder can't be read or written,
//! or somebody clears it, the pictures are made again.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "IO boundary: the pictures kept between runs"
)]

use crate::atomic::write_atomic;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A picture looked at again within this long isn't marked as used again.
const USED: Duration = Duration::from_secs(20 * 60 * 60);

/// The name of what's made from `parts`: 32 hex characters.
#[must_use]
pub fn name(parts: &[&[u8]]) -> String {
    let mut h = blake3::Hasher::new_derive_key("ll-studio pictures v1");
    for p in parts {
        // With its length, so no two lists of parts run together the same.
        h.update(&(p.len() as u64).to_le_bytes());
        h.update(p);
    }
    h.finalize().to_hex()[..32].to_owned()
}

/// A folder of pictures.
#[derive(Clone, Debug)]
pub struct Shelf {
    dir: PathBuf,
    cap: u64,
}

impl Shelf {
    /// The folder `dir`, to hold `cap` bytes or so.
    #[must_use]
    pub fn new(dir: PathBuf, cap: u64) -> Self {
        Self { dir, cap }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.png"))
    }

    /// The picture called `name`, if it's here.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.path(name);
        let bytes = std::fs::read(&path).ok()?;
        // In use: it stays longest.
        if age(&path).is_some_and(|a| a > USED)
            && let Ok(f) = std::fs::File::options().write(true).open(&path)
        {
            let _ignored = f.set_modified(SystemTime::now());
        }
        Some(bytes)
    }

    /// Keeps `bytes` as the picture called `name`. (If that fails it's made
    /// again next time.)
    pub fn put(&self, name: &str, bytes: &[u8]) {
        if std::fs::create_dir_all(&self.dir).is_ok() {
            let _ignored = write_atomic(&self.path(name), bytes);
        }
    }

    /// Clears away the pictures used longest ago until the rest fit.
    /// Returns how many went.
    pub fn tidy(&self) -> usize {
        let Ok(there) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut all: Vec<(SystemTime, PathBuf, u64)> = there
            .filter_map(Result::ok)
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                m.is_file()
                    .then_some((m.modified().ok()?, e.path(), m.len()))
            })
            .collect();
        // Newest first.
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let (mut held, mut gone) = (0_u64, 0);
        for (_, path, len) in all {
            held = held.saturating_add(len);
            if held > self.cap && std::fs::remove_file(&path).is_ok() {
                gone += 1;
            }
        }
        gone
    }
}

/// How long ago `path` was written.
fn age(path: &Path) -> Option<Duration> {
    let at = path.metadata().ok()?.modified().ok()?;
    SystemTime::now().duration_since(at).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(test: &str, cap: u64) -> Shelf {
        let dir = std::env::temp_dir().join(format!("ll-shelf-{}-{test}", std::process::id()));
        let _ignored = std::fs::remove_dir_all(&dir);
        Shelf::new(dir, cap)
    }

    /// Makes the picture called `name` look `hours` old.
    fn aged(s: &Shelf, name: &str, hours: u64) {
        let f = std::fs::File::options()
            .write(true)
            .open(s.path(name))
            .unwrap();
        let then = SystemTime::now() - Duration::from_secs(hours * 3_600);
        f.set_modified(then).unwrap();
    }

    #[test]
    fn a_name_is_all_its_made_from() {
        let a = name(&[b"lace", b"7"]);
        assert_eq!(a, name(&[b"lace", b"7"]));
        assert_eq!(a.len(), 32);
        for other in [
            name(&[b"lace", b"8"]),
            name(&[b"lace7"]),
            name(&[b"lac", b"e7"]),
            name(&[b"lace", b"7", b""]),
        ] {
            assert_ne!(a, other);
        }
    }

    #[test]
    fn a_picture_is_kept_and_found_again() {
        let s = shelf("kept", 1_000);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.tidy(), 0, "there's no folder yet");
        s.put("a", b"one");
        s.put("a", b"two");
        assert_eq!(s.get("a").as_deref(), Some(&b"two"[..]));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn those_not_looked_at_for_longest_go_first() {
        let s = shelf("tidy", 250);
        for (k, hours) in [("old", 90), ("older", 100), ("oldest", 200), ("new", 1)] {
            s.put(k, &[7; 100]);
            aged(&s, k, hours);
        }
        // The oldest is looked at: now it's the newest.
        assert!(s.get("oldest").is_some());
        assert_eq!(s.tidy(), 2);
        let left = ["old", "older", "oldest", "new"].map(|k| s.get(k).is_some());
        assert_eq!(left, [false, false, true, true]);
        assert_eq!(s.tidy(), 0);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }
}
