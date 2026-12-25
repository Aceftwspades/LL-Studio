//! The saved offcuts, `<profile dir>/offcuts.ron` (PLAN §2.3). A missing
//! file is an empty list; an unreadable one is reported, never fatal.
#![expect(
    clippy::disallowed_methods,
    reason = "IO boundary: reads and writes the offcut list"
)]

use crate::atomic::write_atomic;
use ll_model::offcut::Offcut;
use std::path::{Path, PathBuf};

/// The file in `dir`.
pub fn path(dir: &Path) -> PathBuf {
    dir.join("offcuts.ron")
}

/// The saved offcuts (empty when there's no file).
pub fn load(dir: &Path) -> Result<Vec<Offcut>, String> {
    let p = path(dir);
    match std::fs::read_to_string(&p) {
        Ok(text) => ron::from_str(&text).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// Saves `list` (atomically).
pub fn save(dir: &Path, list: &[Offcut]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = ron::ser::to_string_pretty(list, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    write_atomic(&path(dir), text.as_bytes()).map_err(|e| e.to_string())
}

/// A sheet just written, for [`update`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Where it was written (shown to find the leftover again).
    pub path: String,
    /// The material it's cut from, by its profile's id.
    pub material: String,
    /// The sheet's size, µm.
    pub size: (i32, i32),
    /// The saved offcut it was cut into, if any.
    pub offcut: Option<Offcut>,
    /// What it leaves.
    pub free: Vec<ll_model::offcut::Free>,
}

/// Updates the saved list `all` after sheets are written: an offcut that
/// was cut into is replaced by what is left of it, and each sheet that
/// leaves something adds an offcut, of its own material. Returns (offcuts
/// used, offcuts added).
pub fn update(
    all: &mut Vec<Offcut>,
    written: &[Written],
    date: &str,
    thickness: i32,
) -> (usize, usize) {
    let (mut used, mut added) = (0, 0);
    let mut next = all.len() + 1;
    for w in written {
        let from = match &w.offcut {
            Some(off) => {
                all.retain(|o| o.id != off.id);
                used += 1;
                off.from.clone()
            }
            None => format!("{} ({date})", w.path),
        };
        if w.free.is_empty() {
            continue;
        }
        let id = loop {
            let id = format!("{date}-{next}");
            next += 1;
            if !all.iter().any(|o| o.id == id) {
                break id;
            }
        };
        all.push(Offcut {
            id,
            material: w.material.clone(),
            thickness,
            sheet: w.size,
            from,
            free: w.free.clone(),
        });
        added += 1;
    }
    (used, added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::offcut::Free;

    #[test]
    fn saves_and_loads_and_starts_empty() {
        let dir = std::env::temp_dir().join(format!("ll-offcuts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), Ok(Vec::new()));
        let list = vec![Offcut {
            id: "2026-11-29_01_mandala_L3of3-FRONT".to_owned(),
            material: "ply-3mm-20w".to_owned(),
            thickness: 3_000,
            sheet: (304_800, 304_800),
            from: "01_mandala_L3of3-FRONT.svg".to_owned(),
            free: vec![Free {
                x: 5_000,
                y: 170_000,
                w: 294_800,
                h: 129_800,
            }],
        }];
        save(&dir, &list).unwrap();
        // Cutting into it replaces it with its leftover; a new sheet adds one.
        let mut all = list.clone();
        let left = vec![Free {
            x: 5_000,
            y: 200_000,
            w: 294_800,
            h: 99_800,
        }];
        let (used, added) = update(
            &mut all,
            &[
                Written {
                    path: "a/01.svg".to_owned(),
                    material: "ply-3mm-20w".to_owned(),
                    size: (304_800, 304_800),
                    offcut: Some(list[0].clone()),
                    free: left.clone(),
                },
                Written {
                    path: "a/02.svg".to_owned(),
                    material: "ply-3mm-20w".to_owned(),
                    size: (304_800, 304_800),
                    offcut: None,
                    free: Vec::new(),
                },
                // The front's, in another wood: never offered to ply.
                Written {
                    path: "a/03.svg".to_owned(),
                    material: "walnut-3mm-20w".to_owned(),
                    size: (304_800, 304_800),
                    offcut: None,
                    free: left.clone(),
                },
            ],
            "2026-11-30",
            3_000,
        );
        assert_eq!((used, added), (1, 2));
        let of: Vec<&str> = all.iter().map(|o| o.material.as_str()).collect();
        assert_eq!(of, ["ply-3mm-20w", "walnut-3mm-20w"]);
        assert_eq!(all[0].from, list[0].from);
        assert_eq!(all[0].free, left);
        assert_ne!(all[0].id, list[0].id);
        assert_eq!(load(&dir), Ok(list));
        std::fs::write(path(&dir), "not ron").unwrap();
        assert!(load(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
