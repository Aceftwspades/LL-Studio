//! `cargo xtask pr-title-check`: Conventional Commits PR titles (ENGINEERING §11.1).
use crate::util;

/// Allowed types.
pub(crate) const TYPES: &[&str] = &[
    "feat", "fix", "perf", "refactor", "docs", "test", "ci", "build", "chore", "revert",
];

/// A parsed title.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Title {
    pub(crate) kind: String,
    pub(crate) scope: Option<String>,
    pub(crate) breaking: bool,
    pub(crate) description: String,
}

/// Parses `type(scope)!: description`.
pub(crate) fn parse(title: &str) -> Result<Title, String> {
    let (head, description) = title.split_once(": ").ok_or(
        "expected `type(scope)!: description`, e.g. `fix(geometry): round insets at 1 µm`",
    )?;
    let description = description.trim();
    if description.is_empty() {
        return Err("the description after `: ` is empty".into());
    }
    let (head, breaking) = head.strip_suffix('!').map_or((head, false), |h| (h, true));
    let (kind, scope) = match head.split_once('(') {
        Some((k, rest)) => {
            let scope = rest
                .strip_suffix(')')
                .ok_or("scope must be closed: `type(scope):`")?;
            if scope.is_empty()
                || !scope
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                return Err(format!(
                    "scope `{scope}` must be lowercase letters, digits or `-`"
                ));
            }
            (k, Some(scope.to_owned()))
        }
        None => (head, None),
    };
    if !TYPES.contains(&kind) {
        return Err(format!("type `{kind}` is not one of: {}", TYPES.join(", ")));
    }
    Ok(Title {
        kind: kind.to_owned(),
        scope,
        breaking,
        description: description.to_owned(),
    })
}

/// Checks one title.
pub(crate) fn run(title: Option<&str>) -> Result<(), String> {
    let title = title.ok_or("usage: cargo xtask pr-title-check \"<title>\"")?;
    parse(title).map_err(|e| format!("pr-title-check: {e}"))?;
    util::print("pr-title-check: ok");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_titles() {
        let t = parse("fix(geometry)!: round insets at 1 µm").unwrap();
        assert_eq!(
            (t.kind.as_str(), t.scope.as_deref(), t.breaking),
            ("fix", Some("geometry"), true)
        );
        assert!(parse("revert: undo star maps").is_ok());
        assert!(parse("docs: freeze plan").is_ok());
    }

    #[test]
    fn rejects_invalid_titles() {
        for bad in [
            "Fix stuff",
            "feature: x",
            "fix(Geo): x",
            "fix(geometry: x",
            "fix: ",
            "fix():x",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
