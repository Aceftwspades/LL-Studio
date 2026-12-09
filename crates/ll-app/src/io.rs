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

/// Now (UTC) as `YYYY-MM-DDTHH:MMZ`, for acknowledgements.
pub(crate) fn now_iso() -> String {
    let ms = now_ms();
    let min = (ms / 60_000) % 1_440;
    format!("{}T{:02}:{:02}Z", today(), min / 60, min % 60)
}

/// Saves a laser profile (the timing correction) to the user folder.
pub(crate) fn save_machine(m: &ll_model::profiles::MachineProfile) -> Result<String, String> {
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

/// Writes a binary file (a 3MF or STL); returns the path written. `name`
/// may hold folders (`wled/board/presets.json`), made as needed.
pub(crate) fn write_bytes(dir: &str, name: &str, bytes: &[u8]) -> Result<String, String> {
    let path = PathBuf::from(dir).join(name);
    let folder = path
        .parent()
        .map_or_else(|| PathBuf::from(dir), PathBuf::from);
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("couldn't create {}: {e}", folder.display()))?;
    write_atomic(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Writes RGBA pixels as a PNG into `dir`; returns the path written.
pub(crate) fn write_png(
    dir: &str,
    name: &str,
    rgba: &[u8],
    [w, h]: [u32; 2],
) -> Result<String, String> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {dir}: {e}"))?;
    let path = PathBuf::from(dir).join(name);
    write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// The saved offcuts of `material` at `thickness` (none in tests).
pub(crate) fn offcuts_for(material: &str, thickness: i32) -> Vec<ll_model::offcut::Offcut> {
    let Some(dir) = profile_dir().filter(|_| !cfg!(test)) else {
        return Vec::new();
    };
    ll_io::offcuts::load(&dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|o| o.material == material && o.thickness == thickness)
        .collect()
}

/// Records what the sheets just written leave and use (never in tests):
/// (offcuts used, offcuts added).
pub(crate) fn save_offcuts(
    written: &[ll_io::offcuts::Written],
    material: &str,
    thickness: i32,
) -> (usize, usize) {
    let Some(dir) = profile_dir().filter(|_| !cfg!(test)) else {
        return (0, 0);
    };
    let Ok(mut all) = ll_io::offcuts::load(&dir) else {
        return (0, 0);
    };
    let r = ll_io::offcuts::update(&mut all, written, &today(), material, thickness);
    match ll_io::offcuts::save(&dir, &all) {
        Ok(()) => r,
        Err(_) => (0, 0),
    }
}

/// Reads a file's bytes (audio to import).
/// The filament `name` names: a built-in one, or else a colour from the
/// installed Bambu Studio's catalogue (`PLA Basic Jade White`).
pub(crate) fn pick_filament(name: &str) -> Result<ll_print::printer::Filament, String> {
    use ll_print::printer::Filament;
    if let Some(f) = Filament::named(name.trim()) {
        return Ok(f);
    }
    let presets = ll_io::bambu::Presets::find(&ll_io::bambu::default_dirs()).ok_or(
        "Bambu's colours come from Bambu Studio, and its presets weren't found on this computer; the built-in filaments are Bambu PLA Basic Black, Bambu PLA Basic Jade White and Bambu PETG HF Black",
    )?;
    let text = presets
        .read("filament", "filaments_color_codes")?
        .ok_or("Bambu Studio's presets have no filament colour catalogue")?;
    let c = ll_print::catalogue::parse(&text)?;
    ll_print::catalogue::find(&c, name)
        .map(Filament::from_catalogue)
        .ok_or_else(|| format!("Bambu's catalogue has no filament {:?}", name.trim()))
}

pub(crate) fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("couldn't read {path}: {e}"))
}

/// Reads a text file (an SVG to import).
pub(crate) fn read_text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("couldn't read {path}: {e}"))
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

/// A monotonic stopwatch for timing work in the shell (the 3D view's frame
/// time).
pub(crate) struct Stopwatch(std::time::Instant);

impl Stopwatch {
    /// Starts it.
    pub(crate) fn start() -> Self {
        Self(std::time::Instant::now())
    }

    /// Milliseconds since it started.
    pub(crate) fn ms(&self) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "a frame's microseconds")]
        let us = self.0.elapsed().as_micros() as f32;
        us / 1_000.0
    }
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

/// Home-screen state that outlives a session (UI_DESIGN §3.5).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ShellState {
    /// The Your first cut card was dismissed.
    #[serde(default)]
    pub(crate) first_cut_dismissed: bool,
    /// Test files saved but not yet entered: (material id, date saved).
    #[serde(default)]
    pub(crate) pending_tests: Vec<(String, String)>,
    /// The export folder last used.
    #[serde(default)]
    pub(crate) export_dir: Option<String>,
    /// The material last chosen.
    #[serde(default)]
    pub(crate) material: Option<String>,
    /// Files for K40 Whisperer instead of LightBurn (older shell files;
    /// `software` wins when set).
    #[serde(default)]
    pub(crate) k40: bool,
    /// The laser software files are written for.
    #[serde(default)]
    pub(crate) software: Option<ll_model::profiles::LaserSoftware>,
    /// The first-run questions were answered or skipped.
    #[serde(default)]
    pub(crate) first_run_done: bool,
    /// Measured stock thickness, µm (None: 3 mm).
    #[serde(default)]
    pub(crate) thickness_um: Option<i32>,
    /// Solid wood's grain runs front ↔ back on the bed (default left ↔ right).
    #[serde(default)]
    pub(crate) grain_y: bool,
    /// How air assist is switched (for the Cut it steps): "manual", "auto" or "none".
    #[serde(default)]
    pub(crate) air_assist: Option<String>,
    /// The 3D printer: "x2d" or "none" (None: not asked; printed parts are
    /// offered).
    #[serde(default)]
    pub(crate) printer: Option<String>,
    /// Comb slot clearance read off the print fit coupon, µm.
    #[serde(default)]
    pub(crate) comb_fit_um: Option<i32>,
    /// Printed diffuser thickness picked off its coupon, µm.
    #[serde(default)]
    pub(crate) diffuser_um: Option<i32>,
    /// Split printed frame joint clearance read off the joint coupon, µm.
    #[serde(default)]
    pub(crate) frame_joint_um: Option<i32>,
    /// M3 insert pocket diameter read off the hardware coupon, µm.
    #[serde(default)]
    pub(crate) insert_hole_um: Option<i32>,
    /// Filament prices per kg as typed
    /// (`ll_print::estimate::parse_prices`), for the BOM's filament cost.
    #[serde(default)]
    pub(crate) filament_prices: String,
}

fn shell_path() -> Option<PathBuf> {
    recovery_root().and_then(|r| r.parent().map(|p| p.join("shell.ron")))
}

/// The saved Home state (default when missing or unreadable).
pub(crate) fn load_shell() -> ShellState {
    shell_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| ron::from_str(&t).ok())
        .unwrap_or_default()
}

/// Saves the Home state, best effort.
pub(crate) fn save_shell(s: &ShellState) {
    let Some(p) = shell_path() else { return };
    if let (Some(dir), Ok(text)) = (p.parent(), ron::to_string(s)) {
        let _ignored = std::fs::create_dir_all(dir);
        let _ignored = write_atomic(&p, text.as_bytes());
    }
}

/// A project file found in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// File name without `.llproj`.
    pub(crate) name: String,
    /// Full path.
    pub(crate) path: String,
    /// Minutes since it was last saved.
    pub(crate) age_min: u64,
}

/// Project files in `dir`, newest first (at most `max`).
pub(crate) fn list_projects(dir: &str, max: usize) -> Vec<Found> {
    if cfg!(test) {
        return Vec::new(); // tests never read the user's folders
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let now = std::time::SystemTime::now();
    let mut found: Vec<(std::time::SystemTime, Found)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("llproj") {
                return None;
            }
            let modified = e.metadata().ok()?.modified().ok()?;
            let age = now.duration_since(modified).map_or(0, |d| d.as_secs() / 60);
            Some((
                modified,
                Found {
                    name: path.file_stem()?.to_string_lossy().into_owned(),
                    path: path.display().to_string(),
                    age_min: age,
                },
            ))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().take(max).map(|(_, f)| f).collect()
}

/// Opens a project file.
pub(crate) fn open_project(path: &str) -> Result<ll_io::project_file::Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("couldn't read {path}: {e}"))?;
    ll_io::project_file::from_bytes(&bytes).map_err(|e| e.to_string())
}

/// Writes the mini test-cut file (and its key as a text file) into `dir`;
/// returns the SVG's path.
pub(crate) fn write_test_cut(dir: &str) -> Result<String, String> {
    let (doc, key) = ll_export::testcut::test_cut_mini();
    let path = write_sheet(dir, "ll-test-cut-mini.svg", &doc)?;
    let mut text = String::from(
        "LL Studio mini test cut: cut it twice, piece A with the grain left <-> right, piece B turned 90 degrees.\nWhat to measure:\n",
    );
    for k in key {
        text.push_str(&format!("  {} - {}\n", k.what, k.measure));
    }
    write_text(dir, "ll-test-cut-mini.txt", &text)?;
    Ok(path)
}

impl ShellState {
    /// The laser software chosen (LightBurn unless set).
    pub(crate) fn laser_software(&self) -> ll_model::profiles::LaserSoftware {
        use ll_model::profiles::LaserSoftware;
        self.software.unwrap_or(if self.k40 {
            LaserSoftware::K40Whisperer
        } else {
            LaserSoftware::LightBurn
        })
    }

    /// Records the laser software choice.
    pub(crate) fn set_laser_software(&mut self, sw: ll_model::profiles::LaserSoftware) {
        self.software = Some(sw);
        self.k40 = sw == ll_model::profiles::LaserSoftware::K40Whisperer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::profiles::LaserSoftware;

    #[test]
    fn a_built_in_filament_is_picked_without_bambu_studio() {
        assert_eq!(
            pick_filament(" Bambu PETG HF Black ").map(|f| f.name.to_string()),
            Ok("Bambu PETG HF Black".to_owned())
        );
    }

    #[test]
    fn older_shell_files_keep_their_k40_choice() {
        let old: ShellState = ron::from_str("(k40: true)").unwrap_or_default();
        assert_eq!(old.laser_software(), LaserSoftware::K40Whisperer);
        let mut s = ShellState::default();
        assert_eq!(s.laser_software(), LaserSoftware::LightBurn);
        s.set_laser_software(LaserSoftware::Xcs);
        let back: ShellState =
            ron::from_str(&ron::to_string(&s).unwrap_or_default()).unwrap_or_default();
        assert_eq!(back.laser_software(), LaserSoftware::Xcs);
        assert!(!back.k40);
    }
}
