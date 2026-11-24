//! The user profile directory (ARCHITECTURE §1, §10): the owner's own
//! machine, material and stock profiles, which override built-ins with the
//! same id. Measured test-cut values live here.
//!
//! Layout: `<dir>/machines/*.ron`, `<dir>/materials/*.ron`, `<dir>/stocks/*.ron`.
//! A missing folder is simply empty. A file that can't be used is skipped and
//! reported (never fatal): bad RON, an id that differs from the file name, a
//! newer format than this build, or a stock that breaks its own rules.
#![expect(
    clippy::disallowed_methods,
    reason = "IO boundary: reads the user profile directory"
)]

use crate::atomic::{AtomicError, write_atomic};
use ll_model::format::{FileKind, Readability, readability};
use ll_model::profiles::{MachineProfile, MaterialProfile, StockProfile};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// A file that was skipped, and why (shown in the profile list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The file.
    pub path: PathBuf,
    /// Why, in plain words.
    pub why: String,
}

/// Everything loaded from a profile directory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserProfiles {
    /// Machines.
    pub machines: Vec<MachineProfile>,
    /// Materials.
    pub materials: Vec<MaterialProfile>,
    /// Stocks.
    pub stocks: Vec<StockProfile>,
    /// Files skipped.
    pub problems: Vec<Problem>,
}

/// A profile kind this module can read and write.
pub trait Profile: DeserializeOwned + Serialize {
    /// Sub-folder name.
    const FOLDER: &'static str;
    /// File kind (format checks).
    const KIND: FileKind;
    /// The id (must equal the file stem).
    fn id(&self) -> &str;
    /// The format field.
    fn format(&self) -> u32;
    /// Extra invariants.
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
}

impl Profile for MachineProfile {
    const FOLDER: &'static str = "machines";
    const KIND: FileKind = FileKind::Machine;
    fn id(&self) -> &str {
        &self.id
    }
    fn format(&self) -> u32 {
        self.format
    }
}

impl Profile for MaterialProfile {
    const FOLDER: &'static str = "materials";
    const KIND: FileKind = FileKind::Material;
    fn id(&self) -> &str {
        &self.id
    }
    fn format(&self) -> u32 {
        self.format
    }
}

impl Profile for StockProfile {
    const FOLDER: &'static str = "stocks";
    const KIND: FileKind = FileKind::Stock;
    fn id(&self) -> &str {
        &self.id
    }
    fn format(&self) -> u32 {
        self.format
    }
    fn check(&self) -> Result<(), String> {
        self.validate().map_err(|e| e.to_string())
    }
}

fn load_kind<T: Profile>(dir: &Path, problems: &mut Vec<Problem>) -> Vec<T> {
    let folder = dir.join(T::FOLDER);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new(); // no folder: nothing of this kind
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ron"))
        .collect();
    paths.sort(); // deterministic order on every OS
    let mut out = Vec::new();
    for path in paths {
        let skip = |why: String| Problem {
            path: path.clone(),
            why,
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                problems.push(skip(format!("couldn't read it: {e}")));
                continue;
            }
        };
        let p: T = match ron::from_str(&text) {
            Ok(p) => p,
            Err(e) => {
                problems.push(skip(format!("not a valid profile: {e}")));
                continue;
            }
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        if stem.as_deref() != Some(p.id()) {
            problems.push(skip(format!(
                "its id `{}` must match the file name",
                p.id()
            )));
            continue;
        }
        match readability(T::KIND, p.format()) {
            Readability::Current | Readability::Migrate => {}
            Readability::NewerReadOnly => {
                problems.push(skip(
                    "made by a newer LL Studio; update to use it".to_owned(),
                ));
                continue;
            }
            Readability::TooOld => {
                problems.push(skip("too old for this LL Studio".to_owned()));
                continue;
            }
        }
        if let Err(why) = p.check() {
            problems.push(skip(why));
            continue;
        }
        out.push(p);
    }
    out
}

/// Loads every profile under `dir` (missing folders are empty).
pub fn load(dir: &Path) -> UserProfiles {
    let mut problems = Vec::new();
    let machines = load_kind(dir, &mut problems);
    let materials = load_kind(dir, &mut problems);
    let stocks = load_kind(dir, &mut problems);
    UserProfiles {
        machines,
        materials,
        stocks,
        problems,
    }
}

/// Why a profile couldn't be saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Serialising failed.
    #[error("couldn't write the profile: {0}")]
    Ron(String),
    /// The folder couldn't be made.
    #[error("couldn't create {path}: {source}")]
    Folder {
        /// The folder.
        path: PathBuf,
        /// The OS error.
        source: std::io::Error,
    },
    /// The write failed.
    #[error(transparent)]
    Write(#[from] AtomicError),
    /// The id isn't usable as a file name.
    #[error("profile id `{0}` must be lowercase letters, digits and dashes")]
    BadId(String),
}

/// Saves `profile` to `<dir>/<folder>/<id>.ron` atomically; returns the path.
pub fn save<T: Profile>(dir: &Path, profile: &T) -> Result<PathBuf, SaveError> {
    let id = profile.id();
    let ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        return Err(SaveError::BadId(id.to_owned()));
    }
    let folder = dir.join(T::FOLDER);
    std::fs::create_dir_all(&folder).map_err(|source| SaveError::Folder {
        path: folder.clone(),
        source,
    })?;
    let cfg = ron::ser::PrettyConfig::new()
        .new_line("\n".to_owned())
        .indentor("    ".to_owned());
    let text =
        ron::ser::to_string_pretty(profile, cfg).map_err(|e| SaveError::Ron(e.to_string()))?;
    let path = folder.join(format!("{id}.ron"));
    write_atomic(&path, format!("{text}\n").as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::profiles::{AxisKerf, Calibration, FaceKerf, KerfTable};
    use ll_model::units::Um;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ll-io-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn walnut(id: &str) -> MaterialProfile {
        let um = |v| Um::new_checked(v).unwrap();
        let f = FaceKerf {
            top: um(250),
            bottom: um(130),
        };
        let k = AxisKerf { x: f, y: f };
        MaterialProfile {
            format: FileKind::Material.current(),
            id: id.into(),
            name: "Walnut (my board)".into(),
            machine: "atomstack-a20-pro".into(),
            kerf: KerfTable {
                inner: k,
                release: k,
            },
            char_halo: um(150),
            min_width: um(2_200),
            min_gap: um(2_500),
            passes: 2,
            speed_um_s: 4_000,
            grain_factor_milli: 1_500,
            sensitiser: true,
            calibration: Calibration::Tested("2026-11-30".into()),
        }
    }

    #[test]
    fn a_missing_directory_is_empty() {
        let p = load(&dir("missing"));
        assert_eq!(p, UserProfiles::default());
    }

    #[test]
    fn saved_profiles_load_back() {
        let d = dir("roundtrip");
        let path = save(&d, &walnut("walnut-3mm-20w")).unwrap();
        assert!(path.ends_with("materials/walnut-3mm-20w.ron"));
        let p = load(&d);
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert_eq!(p.materials, vec![walnut("walnut-3mm-20w")]);
    }

    #[test]
    fn bad_files_are_skipped_and_reported() {
        let d = dir("bad");
        save(&d, &walnut("walnut-3mm-20w")).unwrap();
        let m = d.join("materials");
        std::fs::write(m.join("broken.ron"), "(format: 1, id: ").unwrap();
        // Renamed file: id no longer matches.
        std::fs::copy(m.join("walnut-3mm-20w.ron"), m.join("other.ron")).unwrap();
        // From the future.
        let mut newer = walnut("newer");
        newer.format = FileKind::Material.current() + 1;
        save(&d, &newer).unwrap();
        std::fs::write(m.join("notes.txt"), "ignored").unwrap();
        let p = load(&d);
        assert_eq!(p.materials.len(), 1);
        let mut whys: Vec<String> = p.problems.iter().map(|x| x.why.clone()).collect();
        whys.sort();
        assert_eq!(whys.len(), 3, "{whys:?}");
        assert!(whys.iter().any(|w| w.contains("newer LL Studio")));
        assert!(whys.iter().any(|w| w.contains("must match the file name")));
        assert!(whys.iter().any(|w| w.starts_with("not a valid profile")));
    }

    #[test]
    fn ids_must_be_file_name_safe() {
        let d = dir("ids");
        assert!(matches!(
            save(&d, &walnut("../escape")),
            Err(SaveError::BadId(_))
        ));
    }
}
