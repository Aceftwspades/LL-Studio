//! `cargo xtask check-stage-versions` (ENGINEERING §6.1).
//!
//! Fails when an **existing** golden's expected output changes while its input
//! is unchanged, unless the same diff bumps a STAGE_VERSION or a GEOMETRY_CRATES
//! version. Golden cases live in `fixtures/golden/<case>/` with `input.*` and
//! `expected.*` files.
use crate::{changelog, git, util};

/// Returns the golden cases that changed without a reason.
pub(crate) fn violations(
    changed: &[(char, String)],
    stage_bump: bool,
    lock_bump: bool,
) -> Vec<String> {
    if stage_bump || lock_bump {
        return Vec::new();
    }
    let case_of = |p: &str| p.rsplit_once('/').map(|(dir, _)| dir.to_owned());
    changed
        .iter()
        .filter(|(s, p)| *s == 'M' && p.starts_with("fixtures/golden/") && p.contains("/expected"))
        .filter_map(|(_, p)| {
            let case = case_of(p)?;
            let input_changed = changed
                .iter()
                .any(|(_, q)| q.starts_with(&format!("{case}/input")));
            (!input_changed).then_some(case)
        })
        .collect()
}

/// Runs against the merge base.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let base = args
        .iter()
        .position(|a| a == "--base")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "origin/main".to_owned());
    let crates = changelog::geometry_crates();
    let changed = git::changed_files(&base)?;
    let stage = changelog::stage_version_in_diff(&git::diff_lines(&base)?);
    let lock = changelog::geometry_versions(&git::show_at_base(&base, "Cargo.lock"), &crates)
        != changelog::geometry_versions(
            &std::fs::read_to_string(util::root().join("Cargo.lock")).unwrap_or_default(),
            &crates,
        );
    let bad = violations(&changed, stage, lock);
    if bad.is_empty() {
        util::print("check-stage-versions: ok");
        Ok(())
    } else {
        Err(format!(
            "check-stage-versions: expected output changed with unchanged input, and no STAGE_VERSION bump:\n  {}",
            bad.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(p: &str) -> (char, String) {
        ('M', p.to_owned())
    }

    #[test]
    fn changed_expected_without_bump_fails() {
        let c = vec![m("fixtures/golden/ring/expected.svg")];
        assert_eq!(violations(&c, false, false), vec!["fixtures/golden/ring"]);
        assert!(violations(&c, true, false).is_empty());
        assert!(violations(&c, false, true).is_empty());
    }

    #[test]
    fn changed_input_or_new_golden_passes() {
        let c = vec![
            m("fixtures/golden/ring/expected.svg"),
            m("fixtures/golden/ring/input.ron"),
        ];
        assert!(violations(&c, false, false).is_empty());
        let c = vec![('A', "fixtures/golden/new/expected.svg".to_owned())];
        assert!(violations(&c, false, false).is_empty());
    }
}
