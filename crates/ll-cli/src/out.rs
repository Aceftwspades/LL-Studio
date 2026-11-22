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

/// Writes a text file (UTF-8, as given).
pub(crate) fn write_file(path: &str, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}
