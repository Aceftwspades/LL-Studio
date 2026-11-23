//! Atomic file writes (ARCHITECTURE §10): write a temp file in the same
//! folder, `fsync` it, then rename it over the target.
//!
//! On Windows the rename can fail while antivirus, OneDrive or a preview
//! handler holds the target, so it retries 5 times over about 2 s. On final
//! failure the temp file is **kept** and its path returned, so nothing is lost
//! and the UI can say "Saved as … [Show folder] [Retry]".
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "IO boundary: the only filesystem writes in the library crates"
)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Delays between rename attempts (5 attempts ≈ 2 s in total).
pub const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_millis(300),
    Duration::from_millis(600),
    Duration::from_millis(1_000),
];

/// Why a write failed.
#[derive(Debug, thiserror::Error)]
pub enum AtomicError {
    /// The target stayed locked; the new content is safe in `kept`.
    #[error("couldn't replace {target} (file in use); saved as {kept}")]
    InUse {
        /// The file we wanted to replace.
        target: PathBuf,
        /// Where the new content is.
        kept: PathBuf,
    },
    /// Writing the temp file failed (disk full, no permission, …).
    #[error("couldn't write {path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The OS error.
        source: std::io::Error,
    },
}

fn temp_path(target: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!("{name}.tmp-{}-{n}", std::process::id()))
}

/// Writes `bytes` to `target` atomically, retrying a busy rename.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), AtomicError> {
    write_atomic_with(
        target,
        bytes,
        |a, b| std::fs::rename(a, b),
        std::thread::sleep,
    )
}

/// [`write_atomic`] with the rename and sleep injected (for tests).
pub fn write_atomic_with(
    target: &Path,
    bytes: &[u8],
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    mut sleep: impl FnMut(Duration),
) -> Result<(), AtomicError> {
    let tmp = temp_path(target);
    let io = |source| AtomicError::Io {
        path: tmp.clone(),
        source,
    };
    {
        let mut f = std::fs::File::create(&tmp).map_err(io)?;
        f.write_all(bytes).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    for delay in RETRY_DELAYS
        .iter()
        .copied()
        .map(Some)
        .chain(std::iter::once(None))
    {
        match rename(&tmp, target) {
            Ok(()) => return Ok(()),
            Err(_) if delay.is_some() => sleep(delay.unwrap_or_default()),
            Err(_) => {}
        }
    }
    Err(AtomicError::InUse {
        target: target.to_owned(),
        kept: tmp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ll-io-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn writes_and_replaces() {
        let d = dir("replace");
        let p = d.join("a.llproj");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        let leftovers = std::fs::read_dir(&d).unwrap().count();
        assert_eq!(leftovers, 1, "no temp files left behind");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn retries_a_busy_rename_then_succeeds() {
        let d = dir("retry");
        let p = d.join("b.llproj");
        let mut failures = 2;
        let mut slept = Vec::new();
        write_atomic_with(
            &p,
            b"data",
            |a, b| {
                if failures > 0 {
                    failures -= 1;
                    Err(std::io::Error::other("in use"))
                } else {
                    std::fs::rename(a, b)
                }
            },
            |t| slept.push(t),
        )
        .unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"data");
        assert_eq!(slept, RETRY_DELAYS[..2]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn keeps_the_temp_file_when_the_target_stays_locked() {
        let d = dir("locked");
        let p = d.join("c.llproj");
        let mut attempts = 0;
        let err = write_atomic_with(
            &p,
            b"precious",
            |_, _| {
                attempts += 1;
                Err(std::io::Error::other("in use"))
            },
            |_| {},
        )
        .unwrap_err();
        assert_eq!(attempts, 5);
        let AtomicError::InUse { kept, .. } = err else {
            panic!("expected InUse")
        };
        assert_eq!(std::fs::read(&kept).unwrap(), b"precious");
        assert!(!p.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
