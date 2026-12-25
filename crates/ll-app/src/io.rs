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
use ll_io::exports::Export;
use ll_io::names::{free_name, safe_name};
use ll_io::user_profiles::{Problem, load};
use ll_model::project::Document;
use ll_model::words::count;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The user profile folder (`ll_io::dirs`, as `ll-cli` has it).
fn profile_dir() -> Option<PathBuf> {
    ll_io::dirs::this_user_dir("profiles")
}

/// The computer's cores, for how much to do at once.
pub(crate) fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get)
}

/// The small pictures' folder: about 250 of them (never in tests).
pub(crate) fn picture_shelf() -> Option<ll_io::shelf::Shelf> {
    const CAP: u64 = 64 << 20;
    if cfg!(test) {
        return None;
    }
    let dir = ll_io::dirs::this_user_dir("pictures")?;
    Some(ll_io::shelf::Shelf::new(dir, CAP))
}

/// Built-in profiles with the user's on top; and the user's that can't be
/// used, with why, a line each.
pub(crate) fn profiles() -> Result<(Builtins, Vec<String>), String> {
    profiles_with(profile_dir().filter(|_| !cfg!(test)).as_deref())
}

/// [`profiles`], the user's being those in `dir`.
fn profiles_with(dir: Option<&Path>) -> Result<(Builtins, Vec<String>), String> {
    let mut b = builtins().map_err(|e| e.to_string())?;
    let mut skipped = Vec::new();
    if let Some(d) = dir {
        let u = load(d);
        b.overlay(&u.machines, &u.materials, &u.stocks);
        let line = |p: &Problem| format!("{}: {}", p.path.display(), p.why);
        skipped = u.problems.iter().map(line).collect();
    }
    Ok((b, skipped))
}

/// The LL Studio folder (projects, and a folder for each piece's files)
/// until another's chosen: `Documents/LL Studio` when there is a home
/// folder, else the working folder.
#[cfg(not(test))]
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

/// In tests, an empty folder of its own for every window, so saving,
/// listing and exporting run for real and never touch the user's files.
#[cfg(test)]
pub(crate) fn default_export_dir() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ll-studio-app-{}-{n}", pid()));
    let _ignored = std::fs::remove_dir_all(&dir);
    dir.display().to_string()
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

/// Lints one sheet and writes it into a piece's export.
pub(crate) fn export_sheet(out: &mut Export, name: &str, doc: &SvgDocument) -> Result<(), String> {
    let svg = write(doc);
    if let Some(p) = lint(&svg).first() {
        return Err(format!("internal error, {name} not written: {p}"));
    }
    out.write(name, svg.as_bytes()).map(drop)
}

/// The export folder of the piece (or sign, lamp, …) called `title`: its
/// own, inside the LL Studio folder `dir`.
pub(crate) fn export_for(dir: &str, title: &str) -> Export {
    Export::into_dir(Path::new(dir).join(safe_name(title)))
}

/// What an export found in its folder, in words to follow what it wrote
/// ("" when there's nothing to say).
pub(crate) fn export_words(r: &ll_io::exports::Report) -> String {
    let mut s = String::new();
    if !r.cleared.is_empty() {
        s.push_str(&format!(
            " {} from the last export cleared away.",
            count(r.cleared.len(), "file")
        ));
    }
    if !r.yours.is_empty() {
        s.push_str(&format!(
            " Files you had changed there are kept as {}.",
            r.yours.join(", ")
        ));
    }
    s
}

/// Writes a text file (the assembly sheet); returns the path written.
pub(crate) fn write_text(dir: &str, name: &str, text: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {dir}: {e}"))?;
    let path = PathBuf::from(dir).join(name);
    write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Writes a file; returns the path written.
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
pub(crate) fn save_offcuts(written: &[ll_io::offcuts::Written], thickness: i32) -> (usize, usize) {
    let Some(dir) = profile_dir().filter(|_| !cfg!(test)) else {
        return (0, 0);
    };
    let Ok(mut all) = ll_io::offcuts::load(&dir) else {
        return (0, 0);
    };
    let r = ll_io::offcuts::update(&mut all, written, &today(), thickness);
    match ll_io::offcuts::save(&dir, &all) {
        Ok(()) => r,
        Err(_) => (0, 0),
    }
}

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

/// Reads a file's bytes (a photo or a recording to import).
pub(crate) fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("couldn't read {path}: {e}"))
}

/// Reads a text file (an SVG to import).
pub(crate) fn read_text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("couldn't read {path}: {e}"))
}

/// The project LL Studio was started with (`ll-studio lotus.llproj`, and
/// how Windows opens one).
pub(crate) fn asked_for() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let p = PathBuf::from(std::env::args_os().nth(1)?);
    // A full path, for the recent projects.
    Some(std::path::absolute(&p).unwrap_or(p))
}

/// The project file extension.
pub(crate) const PROJECT: &str = "llproj";

/// Files imported into a project, carried with it.
pub(crate) type Sources = BTreeMap<String, Vec<u8>>;

/// A project file, and its contents as this window last read or wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectFile {
    /// Where it is.
    pub(crate) path: PathBuf,
    /// What it held.
    pub(crate) bytes: Vec<u8>,
}

/// Why a project wasn't saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SaveError {
    /// Another window or program changed the file since it was read.
    Changed,
    /// Anything else, in words.
    Failed(String),
}

/// The name a project file goes by: the file's, without `.llproj`.
pub(crate) fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "Untitled".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// A file's name, ending and all.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `<dir>/<name>.llproj`, the name made safe for any system.
pub(crate) fn project_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.{PROJECT}", safe_name(name)))
}

/// Makes a folder if it isn't there, so a dialog can start in it.
pub(crate) fn make_folder(dir: &Path) {
    let _ignored = std::fs::create_dir_all(dir);
}

/// Whether anything is at `path`.
pub(crate) fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// When a file was last written, Unix ms (0 if that can't be told).
pub(crate) fn modified_ms(path: &Path) -> u64 {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// `name`, or `name 2`, `name 3`, …: the first with no project and no
/// export folder in `dir`, so a new piece never shares one with another.
pub(crate) fn free_title(dir: &str, name: &str) -> String {
    let dir = Path::new(dir);
    free_name(name, &|n| {
        exists(&project_path(dir, n)) || exists(&dir.join(safe_name(n)))
    })
}

/// Whether a piece called `name` has been exported to the LL Studio folder
/// `dir`: each has a folder of its own there.
pub(crate) fn exported(dir: &str, name: &str) -> bool {
    exists(&Path::new(dir).join(safe_name(name)))
}

/// Saves a project to `path`, under the file's own name; returns what was
/// written. With `last` (what the file held when this window last read or
/// wrote it), a file changed since then isn't replaced.
pub(crate) fn save_project(
    path: &Path,
    last: Option<&[u8]>,
    doc: &Document,
    sources: &Sources,
) -> Result<Vec<u8>, SaveError> {
    let name = stem(path);
    let mut doc = doc.clone();
    if doc.project.name != name {
        Arc::make_mut(&mut doc.project).name = name;
    }
    let failed = |e: &dyn std::fmt::Display| SaveError::Failed(e.to_string());
    let bytes = ll_io::project_file::to_bytes(&doc, sources).map_err(|e| failed(&e))?;
    if let Some(last) = last
        && std::fs::read(path).is_ok_and(|there| there != last)
    {
        return Err(SaveError::Changed);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| failed(&format!("couldn't create {}: {e}", dir.display())))?;
    }
    write_atomic(path, &bytes).map_err(|e| failed(&e))?;
    Ok(bytes)
}

/// Renames a project's file, never over another one.
pub(crate) fn rename_project(from: &Path, to: &Path) -> Result<(), String> {
    // A new spelling of the same name ("lotus" to "Lotus") finds the file
    // itself on most Macs and on Windows.
    let same = matches!(
        (from.canonicalize(), to.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if exists(to) && !same {
        return Err(format!(
            "There's already a project called {} there.",
            stem(to)
        ));
    }
    std::fs::rename(from, to).map_err(|e| format!("Couldn't rename it: {e}"))
}

/// Shows a file (or folder) in Finder, Explorer or the file manager.
pub(crate) fn reveal(path: &Path) -> Result<(), String> {
    use std::process::Command;
    if cfg!(test) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = Command::new("open");
        c.arg("-R").arg(path);
        c
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt as _;
        let mut c = Command::new("explorer");
        // Explorer reads its command line itself: only the path is quoted.
        c.raw_arg(format!("/select,\"{}\"", path.display()));
        c
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut command = {
        let mut c = Command::new("xdg-open");
        c.arg(if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        });
        c
    };
    match command.spawn() {
        Ok(mut child) => {
            // It ends by itself; waiting tidies it up.
            std::thread::spawn(move || child.wait());
            Ok(())
        }
        Err(e) => Err(format!("Couldn't show {}: {e}", path.display())),
    }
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

/// The recovery folder (`ll_io::dirs`): `%APPDATA%\LL Studio\recovery`
/// on Windows, `~/Library/Application Support/LL Studio/recovery` on macOS,
/// `$XDG_DATA_HOME/ll-studio/recovery` (or `~/.local/share/…`) elsewhere.
pub(crate) fn recovery_root() -> Option<PathBuf> {
    if cfg!(test) {
        return None; // tests never touch the user's recovery folder
    }
    ll_io::dirs::this_user_dir("recovery")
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
    /// The LL Studio folder last used (projects and exports).
    #[serde(default)]
    pub(crate) export_dir: Option<String>,
    /// Projects opened or saved, newest first.
    #[serde(default)]
    pub(crate) recent: Vec<String>,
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
    /// The size of the sheets as they lie on the bed, µm (None: 12 × 12 in).
    #[serde(default)]
    pub(crate) sheet_um: Option<(i32, i32)>,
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
    /// Which theme the app is drawn in (`theme::THEMES`; None: the
    /// computer's).
    #[serde(default)]
    pub(crate) theme: Option<String>,
    /// The interface's size, percent (None: 100).
    #[serde(default)]
    pub(crate) scale: Option<u32>,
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
    pub(crate) path: PathBuf,
    /// When it was last saved, Unix ms.
    pub(crate) at: u64,
}

/// Project files in `dir` and the `recent` ones elsewhere, newest first.
pub(crate) fn list_projects(dir: &str, recent: &[String]) -> Vec<Found> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(PROJECT))
        })
        .collect();
    for r in recent {
        let r = PathBuf::from(r);
        if !paths.contains(&r) {
            paths.push(r);
        }
    }
    let mut found: Vec<Found> = paths
        .into_iter()
        .filter(|path| path.is_file())
        .map(|path| Found {
            name: stem(&path),
            at: modified_ms(&path),
            path,
        })
        .collect();
    found.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    found
}

/// Copies a project under the next free name beside it; returns where.
pub(crate) fn duplicate_project(path: &Path) -> Result<PathBuf, String> {
    let failed = |e: &dyn std::fmt::Display| format!("Couldn't copy {}: {e}", stem(path));
    let bytes = std::fs::read(path).map_err(|e| failed(&e))?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let to = project_path(dir, &free_title(&dir.to_string_lossy(), &stem(path)));
    write_atomic(&to, &bytes).map_err(|e| failed(&e))?;
    Ok(to)
}

/// Opens a project file: the project, and the file as it was read.
pub(crate) fn open_project(
    path: &Path,
) -> Result<(ll_io::project_file::Loaded, ProjectFile), String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let loaded = ll_io::project_file::from_bytes(&bytes)
        .map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    let file = ProjectFile {
        path: path.to_path_buf(),
        bytes,
    };
    Ok((loaded, file))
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

    /// Puts `path` first in the recent projects.
    pub(crate) fn remember(&mut self, path: &Path) {
        let path = path.display().to_string();
        self.recent.retain(|r| *r != path);
        self.recent.insert(0, path);
        self.recent.truncate(12);
    }

    /// The project at `from` is at `to` now.
    pub(crate) fn renamed(&mut self, from: &Path, to: &Path) {
        let (from, to) = (from.display().to_string(), to.display().to_string());
        for r in &mut self.recent {
            if *r == from {
                r.clone_from(&to);
            }
        }
    }

    /// Takes `path` out of the recent projects.
    pub(crate) fn forget(&mut self, path: &Path) {
        let path = path.display().to_string();
        self.recent.retain(|r| *r != path);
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

    fn doc(name: &str) -> Document {
        let piece = ll_gen::recipe::ornament_piece(80_000, ll_gen::recipe::Wood::PLY);
        crate::app::document_of(piece, name)
    }

    /// Settings you measured that can't be read are said, not left out
    /// without a word.
    #[test]
    fn a_profile_that_cant_be_read_is_named() {
        let dir = PathBuf::from(default_export_dir());
        let (all, none) = profiles_with(Some(&dir)).unwrap();
        assert!(none.is_empty(), "{none:?}");
        let mut m = all.material("ply-3mm-20w").unwrap().clone();
        m.min_width = ll_model::units::Um::new_checked(2_300).unwrap();
        let good = ll_io::user_profiles::save(&dir, &m).unwrap();
        let bad = good.with_file_name("walnut-3mm-20w.ron");
        std::fs::write(&bad, "(name: \"Walnut").unwrap();
        let (all, skipped) = profiles_with(Some(&dir)).unwrap();
        let mine = all.material("ply-3mm-20w").unwrap();
        assert_eq!(mine.min_width.get(), 2_300);
        assert!(all.material("walnut-3mm-20w").is_some(), "the built-in one");
        assert_eq!(skipped.len(), 1, "{skipped:?}");
        assert!(skipped[0].starts_with(&bad.display().to_string()));
    }

    #[test]
    fn a_project_is_saved_under_its_files_name() {
        let dir = PathBuf::from(default_export_dir());
        let path = project_path(&dir, "Street map: Gridton");
        assert_eq!(stem(&path), "Street map - Gridton");
        let bytes = save_project(&path, None, &doc("Something else"), &Sources::new()).unwrap();
        let (loaded, file) = open_project(&path).unwrap();
        assert_eq!(loaded.document.project.name, "Street map - Gridton");
        assert_eq!(file.bytes, bytes);
    }

    #[test]
    fn a_file_changed_by_something_else_isnt_replaced() {
        let dir = PathBuf::from(default_export_dir());
        let path = project_path(&dir, "A");
        let none = Sources::new();
        let first = save_project(&path, None, &doc("A"), &none).unwrap();
        // Saving again over what was written is fine, and so is a file
        // that's been deleted.
        save_project(&path, Some(&first), &doc("A"), &none).unwrap();
        std::fs::remove_file(&path).unwrap();
        save_project(&path, Some(&first), &doc("A"), &none).unwrap();
        std::fs::write(&path, "someone else's").unwrap();
        assert_eq!(
            save_project(&path, Some(&first), &doc("A"), &none),
            Err(SaveError::Changed)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else's");
    }

    #[test]
    fn renaming_never_replaces_another_project() {
        let dir = PathBuf::from(default_export_dir());
        let at = |n: &str| project_path(&dir, n);
        let none = Sources::new();
        save_project(&at("A"), None, &doc("A"), &none).unwrap();
        save_project(&at("B"), None, &doc("B"), &none).unwrap();
        let b = std::fs::read(at("B")).unwrap();
        assert!(rename_project(&at("A"), &at("B")).is_err());
        assert_eq!(std::fs::read(at("B")).unwrap(), b);
        rename_project(&at("A"), &at("C")).unwrap();
        assert!(!exists(&at("A")) && exists(&at("C")));
        rename_project(&at("C"), &at("C")).unwrap();
        assert!(exists(&at("C")));
    }

    #[test]
    fn a_new_piece_gets_a_name_nothing_uses() {
        let dir = default_export_dir();
        let path = Path::new(&dir);
        assert_eq!(free_title(&dir, "Untitled mandala"), "Untitled mandala");
        save_project(
            &project_path(path, "Untitled mandala"),
            None,
            &doc("A"),
            &Sources::new(),
        )
        .unwrap();
        // Exported and never saved: its folder counts too.
        std::fs::create_dir_all(path.join("Untitled mandala 2")).unwrap();
        assert_eq!(free_title(&dir, "Untitled mandala"), "Untitled mandala 3");
    }

    #[test]
    fn recent_projects_elsewhere_are_listed_with_the_folders() {
        let (dir, other) = (default_export_dir(), default_export_dir());
        let none = Sources::new();
        let here = project_path(Path::new(&dir), "Here");
        let there = project_path(Path::new(&other), "There");
        save_project(&here, None, &doc("A"), &none).unwrap();
        save_project(&there, None, &doc("A"), &none).unwrap();
        let mut shell = ShellState::default();
        shell.remember(&here);
        shell.remember(Path::new("/nowhere/Gone.llproj"));
        shell.remember(&there);
        shell.remember(&there);
        assert_eq!(shell.recent.len(), 3);
        let mut names: Vec<String> = list_projects(&dir, &shell.recent)
            .into_iter()
            .map(|f| f.name)
            .collect();
        names.sort();
        assert_eq!(names, ["Here", "There"], "each once, and none that's gone");
        // A folder that's called like a project isn't one.
        make_folder(&project_path(Path::new(&dir), "Folder"));
        assert_eq!(list_projects(&dir, &shell.recent).len(), 2);
    }

    #[test]
    fn a_copy_takes_the_next_free_name_and_leaves_the_rest_alone() {
        let dir = default_export_dir();
        let at = |n: &str| project_path(Path::new(&dir), n);
        let saved = save_project(&at("Lotus"), None, &doc("A"), &Sources::new()).unwrap();
        assert_eq!(duplicate_project(&at("Lotus")).unwrap(), at("Lotus 2"));
        assert_eq!(duplicate_project(&at("Lotus")).unwrap(), at("Lotus 3"));
        for name in ["Lotus", "Lotus 2", "Lotus 3"] {
            assert_eq!(std::fs::read(at(name)).unwrap(), saved, "{name}");
        }
        assert!(duplicate_project(&at("Gone")).is_err());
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
