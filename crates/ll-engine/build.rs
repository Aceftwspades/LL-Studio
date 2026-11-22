//! Generates the versions of the geometry crates for the engine fingerprint
//! (ARCHITECTURE §10): reads `geometry-crates.txt` (shared with the xtask) and
//! the workspace `Cargo.lock`.
#![expect(
    clippy::disallowed_methods,
    reason = "build scripts read files and the environment"
)]

use std::fmt::Write as _;

fn main() -> Result<(), String> {
    let manifest =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let list = manifest.join("geometry-crates.txt");
    let lock = manifest.join("../../Cargo.lock");
    println!("cargo:rerun-if-changed={}", list.display());
    println!("cargo:rerun-if-changed={}", lock.display());
    let crates: Vec<String> = std::fs::read_to_string(&list)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let lock_text = std::fs::read_to_string(&lock).unwrap_or_default();
    let mut found: Vec<(String, String)> = Vec::new();
    let mut name: Option<String> = None;
    for line in lock_text.lines() {
        if let Some(n) = line.strip_prefix("name = ") {
            name = Some(n.trim_matches('"').to_owned());
        } else if let (Some(v), Some(n)) = (line.strip_prefix("version = "), name.take())
            && crates.contains(&n)
        {
            found.push((n, v.trim_matches('"').to_owned()));
        }
    }
    found.sort();
    let mut out = String::from(
        "/// `(crate, version)` for every GEOMETRY_CRATES entry in Cargo.lock, sorted.\npub const GEOMETRY_VERSIONS: &[(&str, &str)] = &[\n",
    );
    for (n, v) in &found {
        let _ = writeln!(out, "    (\"{n}\", \"{v}\"),");
    }
    out.push_str("];\n");
    let dest = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default())
        .join("geometry_versions.rs");
    std::fs::write(&dest, out).map_err(|e| format!("writing {}: {e}", dest.display()))
}
