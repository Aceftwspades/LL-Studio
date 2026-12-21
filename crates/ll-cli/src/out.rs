//! The CLI's IO boundary: arguments and console output (ENGINEERING §3).
#![expect(
    clippy::disallowed_methods,
    reason = "IO boundary: process arguments and stdio"
)]

use std::io::Write as _;
use std::process::ExitCode;

/// Process arguments as strings (lossy for non-UTF-8 input).
pub(crate) fn args() -> impl Iterator<Item = String> {
    std::env::args_os().map(|a| a.to_string_lossy().into_owned())
}

/// Writes one line to stdout; a closed pipe is reported as failure.
pub(crate) fn line(text: &str) -> ExitCode {
    match writeln!(std::io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Writes one line to stderr, best effort.
pub(crate) fn err_line(text: &str) {
    let _ignored = writeln!(std::io::stderr().lock(), "{text}");
}

/// Writes a binary file.
pub(crate) fn write_bytes(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = std::path::Path::new(path).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}

/// Writes a text file (UTF-8, as given).
pub(crate) fn write_file(path: &str, text: &str) -> std::io::Result<()> {
    // Create the folder (`--out-dir` may name a new one).
    if let Some(dir) = std::path::Path::new(path).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// The user profile directory (`ll_io::dirs`): `LL_STUDIO_PROFILES` if
/// set, otherwise `%APPDATA%\LL Studio\profiles` on Windows,
/// `~/Library/Application Support/LL Studio/profiles` on macOS and
/// `$XDG_CONFIG_HOME/ll-studio/profiles` (or `~/.config/…`) elsewhere.
pub(crate) fn profile_dir() -> Option<std::path::PathBuf> {
    ll_io::dirs::this_user_dir("profiles")
}

/// The depth of the photo at `photo` (`ll_io::depth`), encoded as heights
/// (near 1) for the options: the model file `model`, or the one that
/// comes with the install.
///
/// # Errors
/// If the model isn't found or can't be loaded, or the photo can't be
/// read.
pub(crate) fn depth_map(photo: &str, model: Option<&str>) -> Result<String, String> {
    use ll_io::depth;
    let path = match model {
        Some(m) => {
            let p = std::path::PathBuf::from(m);
            if !p.is_file() {
                return Err(format!("--depth-planes {m}: no such model file"));
            }
            p
        }
        None => {
            let places = depth::default_locations();
            depth::find(&places).ok_or_else(|| {
                format!(
                    "--depth-planes needs the depth model ({}), which comes with the install, and it wasn't found ({}); give its path, --depth-planes FILE",
                    depth::MODEL_FILE,
                    places
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?
        }
    };
    let net = depth::Model::load(&path).map_err(|e| format!("--depth-planes: {e}"))?;
    let bytes = std::fs::read(photo).map_err(|e| format!("--photo {photo}: {e}"))?;
    let (w, h, px) = ll_io::photo::rgb(&bytes).map_err(|e| format!("--photo {photo}: {e}"))?;
    let (n, d) = net
        .depth(w, h, &px)
        .map_err(|e| format!("--depth-planes: {e}"))?;
    ll_gen::topo::Heights::from_levels(n, n, d, ll_gen::photo::PHOTO_MAX)
        .map(|h| h.encode())
        .ok_or_else(|| "--depth-planes: the depth came back empty".to_owned())
}

/// The subject of the photo at `photo` (encoded heights, 1 the subject),
/// picked by the segmentation model that comes with the install
/// (`ll_io::segment`) from `clicks` (ten-thousandths across and down, `true` the
/// subject), or with none, its first guess: the middle of what's nearest,
/// from `depth` (encoded, near 1) or the depth model if it's there, or
/// the picture's centre.
///
/// # Errors
/// If a model or the photo can't be read, or the model fails.
pub(crate) fn subject_map(
    photo: &str,
    clicks: &[(u16, u16, bool)],
    depth: Option<&str>,
) -> Result<String, String> {
    use ll_io::segment;
    let places = segment::default_locations();
    let path = ll_io::depth::find(&places).ok_or_else(|| {
        format!(
            "picking the subject needs the segmentation model ({}), which comes with the install, and it wasn't found ({})",
            segment::MODEL_FILE,
            places
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    let net = segment::Model::load(&path).map_err(|e| format!("--subject-at: {e}"))?;
    let bytes = std::fs::read(photo).map_err(|e| format!("--photo {photo}: {e}"))?;
    let (w, h, px) = ll_io::photo::rgb(&bytes).map_err(|e| format!("--photo {photo}: {e}"))?;
    let mut clicks: Vec<segment::Click> = clicks
        .iter()
        .map(|&(u, v, subject)| segment::Click {
            u: f64::from(u) / 10_000.0,
            v: f64::from(v) / 10_000.0,
            subject,
        })
        .collect();
    if clicks.is_empty() {
        let depth = match depth {
            Some(d) => Some(d.to_owned()),
            None => ll_io::depth::find(&ll_io::depth::default_locations())
                .and_then(|m| depth_map(photo, Some(&m.display().to_string())).ok()),
        };
        let grid = depth
            .as_deref()
            .and_then(ll_gen::topo::Heights::decode)
            .map(|d| d.square_samples(DEPTH_GUESS));
        clicks.push(segment::first_guess(
            grid.as_ref().map(|v| (DEPTH_GUESS, v.as_slice())),
        ));
    }
    let picture = net
        .embed(w, h, &px)
        .map_err(|e| format!("--subject-at: {e}"))?;
    let (cw, ch, m) = net
        .mask(&picture, &clicks)
        .map_err(|e| format!("--subject-at: {e}"))?;
    ll_gen::topo::Heights::from_levels(cw, ch, m, ll_gen::photo::PHOTO_MAX)
        .map(|h| h.encode())
        .ok_or_else(|| "--subject-at: the subject came back empty".to_owned())
}

/// The side of the depth grid the first guess looks at.
const DEPTH_GUESS: usize = 64;

/// A photo's brightness, PNG or JPEG ([`ll_io::photo::brightness`]).
///
/// # Errors
/// If the file can't be read or isn't a picture it can decode.
pub(crate) fn read_photo(path: &str) -> Result<(usize, usize, Vec<f64>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    ll_io::photo::brightness(&bytes)
}

/// Reads a text file.
pub(crate) fn read_file(path: &str) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}

/// Writes RGBA pixels as a PNG (sRGB).
pub(crate) fn write_png(path: &str, rgba: &[u8], [w, h]: [u32; 2]) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = enc.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(rgba)
            .map_err(std::io::Error::other)?;
    }
    if let Some(dir) = std::path::Path::new(path).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}

/// Reads a file's bytes (audio).
pub(crate) fn read_bytes(path: &str) -> std::io::Result<Vec<u8>> {
    std::fs::read(path)
}

/// Today's date (UTC) as `YYYY-MM-DD`.
pub(crate) fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    ll_model::calibration::civil_date(i64::try_from(secs / 86_400).unwrap_or(0))
}
