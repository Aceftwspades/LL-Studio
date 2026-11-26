//! The app's IO boundary (ARCHITECTURE §1): profiles from the user folder,
//! exported sheets and project files. Everything that touches the
//! filesystem or the environment lives here.
#![expect(
    clippy::disallowed_methods,
    reason = "IO boundary: environment, profile folder and exports"
)]

use ll_export::builtins::{Builtins, builtins};
use ll_export::svg::lint::lint;
use ll_export::svg::write::{Document as SvgDocument, write};
use ll_io::atomic::write_atomic;
use ll_io::user_profiles::load;
use ll_model::project::Document;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The user profile folder (same rule as `ll-cli`).
fn profile_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("LL_STUDIO_PROFILES") {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .map(|a| PathBuf::from(a).join("LL Studio").join("profiles"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("ll-studio").join("profiles"))
}

/// Built-in profiles with the user's on top.
pub(crate) fn profiles() -> Result<Builtins, String> {
    let mut b = builtins().map_err(|e| e.to_string())?;
    if let Some(d) = profile_dir().filter(|_| !cfg!(test)) {
        let u = load(&d);
        b.overlay(&u.machines, &u.materials, &u.stocks);
    }
    Ok(b)
}

/// The default export folder: `Documents/LL Studio` when there is a home
/// folder, else the working folder.
pub(crate) fn default_export_dir() -> String {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    home.map(|h| {
        PathBuf::from(h)
            .join("Documents")
            .join("LL Studio")
            .display()
            .to_string()
    })
    .unwrap_or_else(|| ".".to_owned())
}

/// Saves a material (test-cut results) to the user profile folder; returns the path.
pub(crate) fn save_material(m: &ll_model::profiles::MaterialProfile) -> Result<String, String> {
    if cfg!(test) {
        return Err("tests never write the profile folder".to_owned());
    }
    let dir = profile_dir().ok_or("no profile folder: set LL_STUDIO_PROFILES")?;
    ll_io::user_profiles::save(&dir, m)
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())
}

/// Today's date (UTC), `YYYY-MM-DD`.
pub(crate) fn today() -> String {
    ll_model::calibration::civil_date(i64::try_from(now_ms() / 86_400_000).unwrap_or(0))
}

/// Lints and writes one sheet; returns the path written.
pub(crate) fn write_sheet(dir: &str, name: &str, doc: &SvgDocument) -> Result<String, String> {
    let svg = write(doc);
    let problems = lint(&svg);
    if let Some(p) = problems.first() {
        return Err(format!("internal error, {name} not written: {p}"));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {dir}: {e}"))?;
    let path = PathBuf::from(dir).join(name);
    write_atomic(&path, svg.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Writes a text file (the assembly sheet); returns the path written.
pub(crate) fn write_text(dir: &str, name: &str, text: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {dir}: {e}"))?;
    let path = PathBuf::from(dir).join(name);
    write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Saves the project file; returns the path written.
pub(crate) fn save_project(dir: &str, doc: &Document) -> Result<String, String> {
    let bytes = ll_io::project_file::to_bytes(doc, &BTreeMap::new()).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {dir}: {e}"))?;
    let safe: String = doc
        .project
        .name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = PathBuf::from(dir).join(format!("{}.llproj", safe.trim()));
    write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Unix time in ms (the shell owns the clock; the engine gets it as `Tick`).
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The recovery folder: `%APPDATA%\LL Studio\recovery` on Windows,
/// `$XDG_DATA_HOME/ll-studio/recovery` (or `~/.local/share/…`) elsewhere.
pub(crate) fn recovery_root() -> Option<PathBuf> {
    if cfg!(test) {
        return None; // tests never touch the user's recovery folder
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA")
            .map(|a| PathBuf::from(a).join("LL Studio").join("recovery"));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })?;
    Some(data.join("ll-studio").join("recovery"))
}

/// This process's id (recovery locks).
pub(crate) fn pid() -> u32 {
    std::process::id()
}
