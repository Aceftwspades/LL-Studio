//! Small helpers shared by the tasks.
use std::io::Write as _;
use std::path::PathBuf;

/// Workspace root (the parent of `xtask/`).
pub(crate) fn root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .map_or(here.clone(), std::path::Path::to_path_buf)
}

/// Prints a line to stdout.
pub(crate) fn print(text: &str) {
    let _ignored = writeln!(std::io::stdout().lock(), "{text}");
}

/// Prints a line to stderr.
pub(crate) fn eprint(text: &str) {
    let _ignored = writeln!(std::io::stderr().lock(), "{text}");
}
