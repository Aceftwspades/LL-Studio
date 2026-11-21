//! `cargo xtask corpus-hash <out.json>`: `{case: blake3}` for every file in
//! `fixtures/corpus/` except READMEs. CI runs it on Linux and Windows and fails
//! on any difference (ENGINEERING §8).
use crate::util;
use std::collections::BTreeMap;

/// Hashes the corpus into a JSON report.
pub(crate) fn run(out: Option<&str>) -> Result<(), String> {
    let out = out.ok_or("usage: cargo xtask corpus-hash <out.json>")?;
    let dir = util::root().join("fixtures/corpus");
    let mut cases = BTreeMap::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if name.starts_with("README") || !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("reading {name}: {e}"))?;
        cases.insert(name, blake3::hash(&bytes).to_hex().to_string());
    }
    let body: Vec<String> = cases
        .iter()
        .map(|(k, v)| format!("    \"{k}\": \"{v}\""))
        .collect();
    let json = format!("{{\n  \"cases\": {{\n{}\n  }}\n}}\n", body.join(",\n"));
    std::fs::write(out, json).map_err(|e| format!("writing {out}: {e}"))?;
    util::print(&format!("corpus-hash: {} case(s) → {out}", cases.len()));
    Ok(())
}
