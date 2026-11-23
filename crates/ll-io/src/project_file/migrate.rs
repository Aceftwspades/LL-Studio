//! Project format migrations (ARCHITECTURE §10). This file is the only home of
//! migrations: `cargo xtask changelog-check` requires a "Files and profiles"
//! changelog line whenever it changes.
//!
//! Each step takes the RON text of format N and returns format N+1, with a
//! committed fixture of the old format (`fixtures/formats/project-vN.ron`).
//! Format 1 is the first format, so there are no steps yet.

/// Reads the `format` field without parsing the whole model.
pub fn peek_format(text: &str) -> Result<u32, String> {
    #[derive(serde::Deserialize)]
    struct Envelope {
        format: u32,
    }
    // Ignore every other field: only the version is needed here.
    let opts = ron::Options::default();
    let value: ron::Value = opts.from_str(text).map_err(|e| e.to_string())?;
    let env: Envelope = value
        .into_rust()
        .map_err(|e| format!("no readable `format` field ({e})"))?;
    Ok(env.format)
}

/// Migrates a project from `from` to the current format.
pub fn project(text: &str, from: u32) -> Result<String, String> {
    let current = ll_model::format::FileKind::Project.current();
    match from {
        f if f == current => Ok(text.to_owned()),
        f => Err(format!("no migration from project format {f} to {current}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peeks_the_format() {
        assert_eq!(
            peek_format("(format: 7, name: \"x\", other: [1, 2])"),
            Ok(7)
        );
        assert!(peek_format("(name: \"x\")").is_err());
        assert!(peek_format("not ron").is_err());
    }
}
