//! Bambu Studio's system presets, read from the owner's installation
//! (PLAN §9.2: facts read at runtime, never bundled).
//!
//! Bambu Studio keeps its vendor presets in two places, each a folder
//! holding the vendor's index (`BBL.json`) and its presets (`BBL/`):
//!
//! - the presets it has updated itself, in its data folder's `system`
//!   folder (Windows `%APPDATA%\BambuStudio\system`, macOS
//!   `~/Library/Application Support/BambuStudio/system`, Linux
//!   `~/.config/BambuStudio/system`), which win;
//! - the presets it was installed with, in its `resources/profiles`
//!   folder (Windows `C:\Program Files\Bambu Studio\resources\profiles`,
//!   macOS `/Applications/BambuStudio.app/Contents/Resources/profiles`).
//!
//! The index maps each preset's name to its file (`sub_path`); a preset
//! the index doesn't list is looked for as `<kind>/<name>.json`.

#![expect(
    clippy::disallowed_methods,
    reason = "ll-io reads Bambu Studio's preset files and the environment variables that locate them"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The vendor's name, as Bambu Studio's folders spell it.
const VENDOR: &str = "BBL";

/// One folder of presets: where it is, and its index.
#[derive(Clone, Debug)]
struct Root {
    dir: PathBuf,
    /// (kind folder, name) → file, relative to `dir/BBL`.
    index: BTreeMap<(String, String), String>,
    version: String,
}

/// Bambu Studio's presets, found on this computer.
#[derive(Clone, Debug)]
pub struct Presets {
    roots: Vec<Root>,
}

/// The folders Bambu Studio keeps its presets in on this computer, the
/// updated ones first.
#[must_use]
pub fn default_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(windows) {
        out.extend(env("APPDATA").map(|a| a.join("BambuStudio").join("system")));
        for pf in ["ProgramFiles", "ProgramW6432"] {
            out.extend(env(pf).map(|p| p.join("Bambu Studio").join("resources").join("profiles")));
        }
    } else if cfg!(target_os = "macos") {
        out.extend(env("HOME").map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("BambuStudio")
                .join("system")
        }));
        for app in ["BambuStudio.app", "Bambu Studio.app"] {
            out.push(
                PathBuf::from("/Applications")
                    .join(app)
                    .join("Contents/Resources/profiles"),
            );
        }
    } else {
        let config = env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")));
        out.extend(config.map(|c| c.join("BambuStudio").join("system")));
        out.extend(env("HOME").map(|h| {
            h.join(".var")
                .join("app")
                .join("com.bambulab.BambuStudio")
                .join("config")
                .join("BambuStudio")
                .join("system")
        }));
    }
    out
}

impl Presets {
    /// The presets in `dirs` (each a folder holding `BBL.json` and `BBL/`;
    /// those without are skipped), the first winning; `None` when none
    /// has them.
    #[must_use]
    pub fn find(dirs: &[PathBuf]) -> Option<Self> {
        let roots: Vec<Root> = dirs.iter().filter_map(|d| root(d)).collect();
        (!roots.is_empty()).then_some(Self { roots })
    }

    /// The folders found, the first winning.
    #[must_use]
    pub fn dirs(&self) -> Vec<&Path> {
        self.roots.iter().map(|r| r.dir.as_path()).collect()
    }

    /// The presets' version (`BBL.json`'s), of the folder that wins.
    #[must_use]
    pub fn version(&self) -> &str {
        self.roots.first().map_or("", |r| r.version.as_str())
    }

    /// The preset `name` in the kind's folder `kind` (`machine`,
    /// `process` or `filament`), as JSON text: from the first folder that
    /// has it, `Ok(None)` when none does.
    ///
    /// # Errors
    /// When its file can't be read.
    pub fn read(&self, kind: &str, name: &str) -> Result<Option<String>, String> {
        for r in &self.roots {
            let key = (kind.to_owned(), name.to_owned());
            let rel = r
                .index
                .get(&key)
                .cloned()
                .unwrap_or_else(|| format!("{kind}/{name}.json"));
            // Index paths are relative and use `/`; refuse anything that
            // would leave the vendor folder.
            if rel.split('/').any(|c| c == ".." || c.is_empty()) || rel.starts_with('/') {
                continue;
            }
            let path = rel.split('/').fold(r.dir.join(VENDOR), |p, c| p.join(c));
            match std::fs::read_to_string(&path) {
                Ok(t) => return Ok(Some(t)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("reading {}: {e}", path.display())),
            }
        }
        Ok(None)
    }
}

/// The presets folder `dir`, if it has the vendor's index.
fn root(dir: &Path) -> Option<Root> {
    let text = std::fs::read_to_string(dir.join(format!("{VENDOR}.json"))).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let mut index = BTreeMap::new();
    for (list, kind) in [
        ("machine_list", "machine"),
        ("process_list", "process"),
        ("filament_list", "filament"),
    ] {
        for e in v.get(list).and_then(|l| l.as_array()).into_iter().flatten() {
            if let (Some(n), Some(p)) = (
                e.get("name").and_then(|x| x.as_str()),
                e.get("sub_path").and_then(|x| x.as_str()),
            ) {
                index.insert((kind.to_owned(), n.to_owned()), p.to_owned());
            }
        }
    }
    Some(Root {
        dir: dir.to_path_buf(),
        index,
        version: v
            .get("version")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ll-bambu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn put(path: &Path, text: &str) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn updated_presets_win_and_the_index_names_the_files() {
        let (updated, installed) = (temp("updated"), temp("installed"));
        put(
            &updated.join("BBL.json"),
            r#"{"version":"02.09.01.10","filament_list":[{"name":"PLA X","sub_path":"filament/pla/PLA X.json"}]}"#,
        );
        put(
            &updated.join("BBL/filament/pla/PLA X.json"),
            r#"{"name":"PLA X","v":2}"#,
        );
        put(&installed.join("BBL.json"), r#"{"version":"02.09.00.89"}"#);
        put(
            &installed.join("BBL/filament/PLA X.json"),
            r#"{"name":"PLA X","v":1}"#,
        );
        put(
            &installed.join("BBL/machine/Printer.json"),
            r#"{"name":"Printer"}"#,
        );
        let none = temp("none");
        let p = Presets::find(&[none, updated.clone(), installed.clone()]).unwrap();
        assert_eq!(p.dirs(), [updated.as_path(), installed.as_path()]);
        assert_eq!(p.version(), "02.09.01.10");
        // The updated folder's file, through its index.
        assert!(
            p.read("filament", "PLA X")
                .unwrap()
                .unwrap()
                .contains("\"v\":2")
        );
        // Only the installed folder has the printer: by its name.
        assert!(p.read("machine", "Printer").unwrap().is_some());
        assert_eq!(p.read("process", "Nope").unwrap(), None);
        // A name that would leave the folder isn't followed.
        assert_eq!(p.read("machine", "../../BBL").unwrap(), None);
        assert!(Presets::find(&[temp("empty")]).is_none());
        for d in [updated, installed] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
