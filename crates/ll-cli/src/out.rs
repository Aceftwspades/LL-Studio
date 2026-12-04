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

/// The user profile directory: `LL_STUDIO_PROFILES` if set, otherwise
/// `%APPDATA%\LL Studio\profiles` on Windows and
/// `$XDG_CONFIG_HOME/ll-studio/profiles` (or `~/.config/…`) elsewhere.
pub(crate) fn profile_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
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
