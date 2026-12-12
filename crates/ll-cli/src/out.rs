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

/// A PNG photo's brightness: its width, height and Rec. 709 luma per
/// pixel (0–1, rows top first; transparency over white).
///
/// # Errors
/// If the file can't be read or isn't a PNG it can decode.
pub(crate) fn read_png_luma(path: &str) -> Result<(usize, usize, Vec<f64>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "the picture is too large".to_owned())?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("an indexed PNG wasn't expanded".to_owned()),
    };
    let mut v = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            let p = &row[x * ch..x * ch + ch];
            let f = |c: u8| f64::from(c) / 255.0;
            let (l, a) = match ch {
                1 => (f(p[0]), 1.0),
                2 => (f(p[0]), f(p[1])),
                3 => (0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]), 1.0),
                _ => (
                    0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]),
                    f(p[3]),
                ),
            };
            v.push(l * a + (1.0 - a));
        }
    }
    Ok((w, h, v))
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
