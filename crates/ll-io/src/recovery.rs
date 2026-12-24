//! Recovery sidecars and window locks (ARCHITECTURE §10).
//!
//! Each open project has `<root>/<project id>/` holding:
//! - `lock`: who holds the project (pid, heartbeat), refreshed on every `Tick`;
//! - `recovery.llproj`: the latest autosave (the normal project format);
//! - `meta.ron`: what to show in the recovery dialog.
//!
//! **Only stale sidecars are offered for recovery:** heartbeat older than 10 s
//! **and** the pid not running. A second live window never mistakes the first
//! one's autosave for a crash. Closing a piece with nothing unsaved removes
//! the folder; quitting with unsaved work only lets go of the lock
//! ([`Recovery::leave`]), so the next start offers it. A discarded recovery,
//! or a piece closed with "Don't save", moves to `<root>/discarded/` and can
//! be brought back for 7 days ([`Recovery::discarded`]).
//!
//! The shell supplies the clock (`now_ms`, Unix milliseconds) and the "is this
//! pid running" check, so this module stays testable and never reads a clock.
#![expect(
    clippy::disallowed_methods,
    reason = "IO boundary: the recovery folder"
)]

use crate::atomic::{AtomicError, write_atomic};
use crate::project_file::{Loaded, ProjectFileError, from_bytes, to_bytes};
use ll_model::project::Document;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A heartbeat older than this is stale (if the pid isn't running either).
pub const STALE_MS: u64 = 10_000;
/// Discarded recoveries are kept this long.
pub const KEEP_DISCARDED_MS: u64 = 7 * 24 * 3_600_000;

const LOCK: &str = "lock";
const SIDECAR: &str = "recovery.llproj";
const META: &str = "meta.ron";
const DISCARDED: &str = "discarded";

/// Why a recovery operation failed.
#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    /// Another live window holds the project.
    #[error("the project is open in another LL Studio window (pid {pid})")]
    Held {
        /// That window's process id.
        pid: u32,
    },
    /// A project id that isn't safe as a folder name.
    #[error("bad project id `{0}`")]
    BadId(String),
    /// Reading or writing the folder failed.
    #[error("{path}: {source}")]
    Io {
        /// The path.
        path: PathBuf,
        /// The OS error.
        source: std::io::Error,
    },
    /// A write failed.
    #[error(transparent)]
    Write(#[from] AtomicError),
    /// The sidecar is damaged.
    #[error(transparent)]
    Project(#[from] ProjectFileError),
    /// `lock` or `meta.ron` is damaged.
    #[error("{0}")]
    Ron(String),
}

/// The contents of a `lock` file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    /// The holding process.
    pub pid: u32,
    /// Last heartbeat, Unix ms.
    pub heartbeat_ms: u64,
}

/// What the recovery dialog shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    /// Project name.
    pub name: String,
    /// Where the project was saved, if it ever was.
    pub path: Option<String>,
    /// When the sidecar was written, Unix ms.
    pub saved_ms: u64,
}

/// Work that can be recovered: a crashed session's, or discarded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recoverable {
    /// The project id (its folder's name under `discarded/`, for work from
    /// [`Recovery::discarded`]).
    pub id: String,
    /// Dialog details.
    pub meta: Meta,
}

fn check_id(id: &str) -> Result<(), RecoveryError> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id != DISCARDED
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(RecoveryError::BadId(id.to_owned()))
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> RecoveryError + '_ {
    move |source| RecoveryError::Io {
        path: path.to_owned(),
        source,
    }
}

fn newest_first(found: &mut [Recoverable]) {
    found.sort_by(|a, b| b.meta.saved_ms.cmp(&a.meta.saved_ms).then(a.id.cmp(&b.id)));
}

fn ron_text<T: Serialize>(v: &T) -> Result<String, RecoveryError> {
    ron::ser::to_string(v).map_err(|e| RecoveryError::Ron(e.to_string()))
}

fn read_ron<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    ron::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The recovery root (in the app: the per-user data directory).
#[derive(Clone, Debug)]
pub struct Recovery {
    root: PathBuf,
}

/// A held project. The shell calls [`Recovery::heartbeat`] on every `Tick`
/// and [`Recovery::release`] on a clean close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// The project id.
    pub id: String,
    /// Our pid.
    pub pid: u32,
}

impl Recovery {
    /// Recovery rooted at `root` (created on first use).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn stale(lock: Option<&LockInfo>, now_ms: u64, running: &dyn Fn(u32) -> bool) -> bool {
        match lock {
            None => true,
            Some(l) => now_ms.saturating_sub(l.heartbeat_ms) > STALE_MS && !running(l.pid),
        }
    }

    /// Takes the project for this window. Fails with `Held` while another
    /// live window has it ("open in another window").
    pub fn claim(
        &self,
        id: &str,
        pid: u32,
        now_ms: u64,
        running: &dyn Fn(u32) -> bool,
    ) -> Result<Held, RecoveryError> {
        check_id(id)?;
        let dir = self.dir(id);
        let lock: Option<LockInfo> = read_ron(&dir.join(LOCK));
        if let Some(l) = &lock
            && l.pid != pid
            && !Self::stale(Some(l), now_ms, running)
        {
            return Err(RecoveryError::Held { pid: l.pid });
        }
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let held = Held {
            id: id.to_owned(),
            pid,
        };
        self.heartbeat(&held, now_ms)?;
        Ok(held)
    }

    /// Refreshes the lock (on every `Tick`).
    pub fn heartbeat(&self, held: &Held, now_ms: u64) -> Result<(), RecoveryError> {
        let text = ron_text(&LockInfo {
            pid: held.pid,
            heartbeat_ms: now_ms,
        })?;
        write_atomic(&self.dir(&held.id).join(LOCK), text.as_bytes())?;
        Ok(())
    }

    /// Writes the autosave sidecar (the coordinator's `Update::Autosave`).
    pub fn autosave(
        &self,
        held: &Held,
        doc: &Document,
        sources: &BTreeMap<String, Vec<u8>>,
        path: Option<&str>,
        now_ms: u64,
    ) -> Result<(), RecoveryError> {
        let dir = self.dir(&held.id);
        write_atomic(&dir.join(SIDECAR), &to_bytes(doc, sources)?)?;
        let meta = Meta {
            name: doc.project.name.clone(),
            path: path.map(str::to_owned),
            saved_ms: now_ms,
        };
        write_atomic(&dir.join(META), ron_text(&meta)?.as_bytes())?;
        Ok(())
    }

    /// The project was saved: its autosave is out of date, and goes. The
    /// lock stays.
    pub fn saved(&self, held: &Held) -> Result<(), RecoveryError> {
        let dir = self.dir(&held.id);
        for f in [SIDECAR, META] {
            let path = dir.join(f);
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&path)(e)),
                _ => {}
            }
        }
        Ok(())
    }

    /// Quitting with unsaved work, just autosaved: lets go of the lock and
    /// leaves the sidecar, so the next start offers it at once.
    pub fn leave(&self, held: &Held) -> Result<(), RecoveryError> {
        let path = self.dir(&held.id).join(LOCK);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(&path)(e)),
            _ => Ok(()),
        }
    }

    /// A clean close: removes the sidecar and the lock.
    pub fn release(&self, held: &Held) -> Result<(), RecoveryError> {
        let dir = self.dir(&held.id);
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io(&dir)(e)),
        }
    }

    /// Sidecars left by crashed sessions (stale lock and a sidecar present),
    /// newest first.
    pub fn scan(&self, now_ms: u64, running: &dyn Fn(u32) -> bool) -> Vec<Recoverable> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<Recoverable> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().into_owned();
                check_id(&id).ok()?;
                let dir = e.path();
                let lock: Option<LockInfo> = read_ron(&dir.join(LOCK));
                if !Self::stale(lock.as_ref(), now_ms, running) || !dir.join(SIDECAR).is_file() {
                    return None;
                }
                Some(Recoverable {
                    id,
                    meta: Self::meta(&dir),
                })
            })
            .collect();
        newest_first(&mut out);
        out
    }

    fn meta(dir: &Path) -> Meta {
        read_ron(&dir.join(META)).unwrap_or(Meta {
            name: "Untitled".to_owned(),
            path: None,
            saved_ms: 0,
        })
    }

    /// Loads a recoverable sidecar (then [`Recovery::claim`] it to keep working).
    pub fn restore(&self, id: &str) -> Result<Loaded, RecoveryError> {
        check_id(id)?;
        Self::load(&self.dir(id))
    }

    fn load(dir: &Path) -> Result<Loaded, RecoveryError> {
        let path = dir.join(SIDECAR);
        let bytes = std::fs::read(&path).map_err(io(&path))?;
        Ok(from_bytes(&bytes)?)
    }

    /// The work discarded in the last 7 days, newest first.
    pub fn discarded(&self) -> Vec<Recoverable> {
        let Ok(entries) = std::fs::read_dir(self.root.join(DISCARDED)) else {
            return Vec::new();
        };
        let mut out: Vec<Recoverable> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().join(SIDECAR).is_file())
            .map(|e| Recoverable {
                id: e.file_name().to_string_lossy().into_owned(),
                meta: Self::meta(&e.path()),
            })
            .collect();
        newest_first(&mut out);
        out
    }

    /// Loads discarded work, as [`Recovery::discarded`] lists it. The copy
    /// stays for the rest of its 7 days.
    pub fn restore_discarded(&self, id: &str) -> Result<Loaded, RecoveryError> {
        let safe = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !safe {
            return Err(RecoveryError::BadId(id.to_owned()));
        }
        Self::load(&self.root.join(DISCARDED).join(id))
    }

    /// "Discard": moves the folder to `discarded/` (kept 7 days).
    pub fn discard(&self, id: &str, now_ms: u64) -> Result<(), RecoveryError> {
        check_id(id)?;
        let bin = self.root.join(DISCARDED);
        std::fs::create_dir_all(&bin).map_err(io(&bin))?;
        let from = self.dir(id);
        let to = bin.join(format!("{now_ms}-{id}"));
        std::fs::rename(&from, &to).map_err(io(&from))
    }

    /// Removes discarded recoveries older than 7 days, and the empty
    /// folders (a stale lock and nothing to recover) crashed sessions leave.
    pub fn prune(&self, now_ms: u64) -> Result<usize, RecoveryError> {
        for e in std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = e.path();
            let id = e.file_name().to_string_lossy().into_owned();
            let lock: Option<LockInfo> = read_ron(&dir.join(LOCK));
            let old =
                lock.is_some_and(|l| now_ms.saturating_sub(l.heartbeat_ms) > KEEP_DISCARDED_MS);
            // Only a folder this made: named as one, and holding a lock.
            if check_id(&id).is_ok() && old && !dir.join(SIDECAR).exists() {
                std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
            }
        }
        let bin = self.root.join(DISCARDED);
        let Ok(entries) = std::fs::read_dir(&bin) else {
            return Ok(0);
        };
        let mut removed = 0;
        for e in entries.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(when) = name.split('-').next().and_then(|t| t.parse::<u64>().ok()) else {
                continue;
            };
            if now_ms.saturating_sub(when) > KEEP_DISCARDED_MS {
                let p = e.path();
                std::fs::remove_dir_all(&p).map_err(io(&p))?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::project::History;
    use std::sync::Arc;

    fn root(name: &str) -> Recovery {
        let d = std::env::temp_dir().join(format!("ll-io-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Recovery::new(d)
    }

    fn doc(name: &str) -> Document {
        let mut project: ll_model::project::Project =
            ron::from_str(include_str!("../../ll-engine/tests/sample_project.ron")).unwrap();
        project.name = name.into();
        Document {
            project: Arc::new(project),
            acks: BTreeMap::new(),
            history: History::default(),
        }
    }

    const ALIVE: &dyn Fn(u32) -> bool = &|_| true;
    const DEAD: &dyn Fn(u32) -> bool = &|_| false;

    #[test]
    fn a_crashed_session_is_offered_and_restores() {
        let r = root("crash");
        let held = r.claim("p1", 100, 1_000, DEAD).unwrap();
        r.autosave(
            &held,
            &doc("Lotus"),
            &BTreeMap::new(),
            Some("C:/Lotus.llproj"),
            2_000,
        )
        .unwrap();
        // The window dies: no more heartbeats.
        assert!(r.scan(5_000, DEAD).is_empty(), "heartbeat still fresh");
        let found = r.scan(20_000, DEAD);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].meta.name, "Lotus");
        assert_eq!(found[0].meta.path.as_deref(), Some("C:/Lotus.llproj"));
        let loaded = r.restore("p1").unwrap();
        assert_eq!(loaded.document, doc("Lotus"));
    }

    #[test]
    fn a_live_window_is_never_mistaken_for_a_crash() {
        let r = root("live");
        let held = r.claim("p2", 100, 1_000, ALIVE).unwrap();
        r.autosave(&held, &doc("A"), &BTreeMap::new(), None, 1_000)
            .unwrap();
        // Heartbeat is old, but the pid is still running (e.g. the machine slept).
        assert!(r.scan(60_000, ALIVE).is_empty());
        // A second window can't take it…
        assert!(matches!(
            r.claim("p2", 200, 2_000, ALIVE),
            Err(RecoveryError::Held { pid: 100 })
        ));
        // …until the first is gone and stale.
        assert!(r.claim("p2", 200, 60_000, DEAD).is_ok());
    }

    #[test]
    fn a_clean_close_leaves_nothing() {
        let r = root("clean");
        let held = r.claim("p3", 100, 1_000, DEAD).unwrap();
        r.autosave(&held, &doc("A"), &BTreeMap::new(), None, 1_000)
            .unwrap();
        r.release(&held).unwrap();
        assert!(r.scan(60_000, DEAD).is_empty());
        r.release(&held).unwrap();
    }

    #[test]
    fn saving_makes_the_autosave_out_of_date() {
        let r = root("saved");
        let held = r.claim("p5", 100, 1_000, DEAD).unwrap();
        r.saved(&held).unwrap();
        r.autosave(&held, &doc("A"), &BTreeMap::new(), None, 1_000)
            .unwrap();
        r.saved(&held).unwrap();
        assert!(r.scan(60_000, DEAD).is_empty(), "nothing to recover");
        // Later changes are autosaved again.
        r.autosave(&held, &doc("A"), &BTreeMap::new(), None, 2_000)
            .unwrap();
        assert_eq!(r.scan(60_000, DEAD).len(), 1);
    }

    #[test]
    fn work_left_unsaved_is_offered_at_once() {
        let r = root("leave");
        let held = r.claim("p6", 100, 1_000, ALIVE).unwrap();
        r.autosave(&held, &doc("Lotus"), &BTreeMap::new(), None, 1_000)
            .unwrap();
        r.leave(&held).unwrap();
        let found = r.scan(1_001, ALIVE);
        assert_eq!(found.len(), 1, "no waiting for the lock to go stale");
        assert_eq!(r.restore("p6").unwrap().document, doc("Lotus"));
        r.leave(&held).unwrap();
    }

    #[test]
    fn discarded_work_comes_back() {
        let r = root("back");
        for (id, name, at) in [("p7", "Old", 1_000), ("p8", "New", 2_000)] {
            let held = r.claim(id, 100, at, DEAD).unwrap();
            r.autosave(&held, &doc(name), &BTreeMap::new(), None, at)
                .unwrap();
            r.discard(id, at).unwrap();
        }
        let found = r.discarded();
        let names: Vec<&str> = found.iter().map(|f| f.meta.name.as_str()).collect();
        assert_eq!(names, ["New", "Old"]);
        let back = r.restore_discarded(&found[1].id).unwrap();
        assert_eq!(back.document, doc("Old"));
        assert_eq!(r.discarded().len(), 2, "the copy stays its 7 days");
        assert!(matches!(
            r.restore_discarded("../p7"),
            Err(RecoveryError::BadId(_))
        ));
    }

    #[test]
    fn discarded_recoveries_are_kept_seven_days() {
        let r = root("discard");
        let held = r.claim("p4", 100, 1_000, DEAD).unwrap();
        r.autosave(&held, &doc("A"), &BTreeMap::new(), None, 1_000)
            .unwrap();
        r.discard("p4", 50_000).unwrap();
        assert!(r.scan(60_000, DEAD).is_empty(), "discarded isn't offered");
        assert_eq!(r.prune(50_000 + KEEP_DISCARDED_MS).unwrap(), 0);
        assert_eq!(r.prune(50_001 + KEEP_DISCARDED_MS).unwrap(), 1);
        // A crashed session with nothing autosaved leaves only its lock.
        r.claim("empty", 1, 1_000, DEAD).unwrap();
        r.claim("fresh", 1, 2_000 + KEEP_DISCARDED_MS, DEAD)
            .unwrap();
        r.prune(2_000 + KEEP_DISCARDED_MS).unwrap();
        assert!(!r.dir("empty").exists() && r.dir("fresh").exists());
    }

    #[test]
    fn ids_must_be_folder_safe() {
        let r = root("ids");
        for bad in ["", "../x", "discarded", "A"] {
            assert!(matches!(
                r.claim(bad, 1, 0, DEAD),
                Err(RecoveryError::BadId(_))
            ));
        }
    }
}
