//! `cargo xtask changelog-check`: the CI rules of ENGINEERING §11.1.
//!
//! The rules are pure functions over a [`Facts`] value, so they're unit-tested
//! without git; `run` gathers the facts from git and the PR metadata.
use crate::{git, pr_title, util};
use std::collections::{BTreeMap, BTreeSet};

/// Section names allowed under a version heading, in their required order.
pub(crate) const SECTIONS: &[&str] = &[
    "Cut output",
    "Added",
    "Changed",
    "Deprecated",
    "Removed",
    "Fixed",
    "Security",
    "Files and profiles",
];

/// A parsed changelog: version heading → section → entry lines.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Changelog {
    pub(crate) versions: Vec<(String, BTreeMap<String, Vec<String>>)>,
}

impl Changelog {
    /// The `[Unreleased]` section map (empty if absent).
    pub(crate) fn unreleased(&self) -> BTreeMap<String, Vec<String>> {
        self.versions
            .iter()
            .find(|(v, _)| v == "Unreleased")
            .map(|(_, s)| s.clone())
            .unwrap_or_default()
    }
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Parses and validates the Keep a Changelog structure.
pub(crate) fn parse(text: &str) -> Result<Changelog, Vec<String>> {
    let mut errors = Vec::new();
    let mut log = Changelog::default();
    let mut section: Option<String> = None;
    let mut last_section_idx: Option<usize> = None;
    if !text.starts_with("# Changelog") {
        errors.push("line 1: the file must start with `# Changelog`".to_owned());
    }
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        if let Some(rest) = line.strip_prefix("## ") {
            let Some(close) = rest.find(']') else {
                errors.push(format!(
                    "line {n}: version heading must look like `## [X.Y.Z] - YYYY-MM-DD`"
                ));
                continue;
            };
            let name = rest.get(1..close).unwrap_or_default().to_owned();
            if !rest.starts_with('[') || name.is_empty() {
                errors.push(format!("line {n}: version heading must start with `[`"));
                continue;
            }
            if name != "Unreleased" {
                let date = rest[close + 1..].trim().trim_start_matches('-').trim();
                if !is_iso_date(date) {
                    errors.push(format!(
                        "line {n}: `{name}` needs an ISO date (`- YYYY-MM-DD`)"
                    ));
                }
            }
            log.versions.push((name, BTreeMap::new()));
            section = None;
            last_section_idx = None;
        } else if let Some(name) = line.strip_prefix("### ") {
            let name = name.trim();
            match SECTIONS.iter().position(|s| *s == name) {
                None => errors.push(format!(
                    "line {n}: unknown section `{name}`; allowed: {}",
                    SECTIONS.join(", ")
                )),
                Some(idx) => {
                    if log.versions.is_empty() {
                        errors.push(format!(
                            "line {n}: section `{name}` before any version heading"
                        ));
                    }
                    if last_section_idx.is_some_and(|last| idx <= last) {
                        errors.push(format!(
                            "line {n}: section `{name}` is out of order or repeated"
                        ));
                    }
                    last_section_idx = Some(idx);
                    section = Some(name.to_owned());
                }
            }
        } else if line.starts_with("#### ")
            || (line.starts_with('#') && !line.starts_with("# Changelog"))
        {
            errors.push(format!(
                "line {n}: only `##` versions and `###` sections are allowed"
            ));
        } else if let (Some(sec), Some((_, map))) = (&section, log.versions.last_mut())
            && (line.starts_with("- ") || line.starts_with("  "))
        {
            map.entry(sec.clone()).or_default().push(line.to_owned());
        }
    }
    if !log.versions.iter().any(|(v, _)| v == "Unreleased") {
        errors.push("missing `## [Unreleased]`".to_owned());
    }
    if errors.is_empty() {
        Ok(log)
    } else {
        Err(errors)
    }
}

/// Everything the rules need, gathered from git and the PR.
#[derive(Debug, Default)]
pub(crate) struct Facts {
    pub(crate) title: Option<String>,
    pub(crate) labels: Vec<String>,
    pub(crate) changed: Vec<(char, String)>,
    pub(crate) base_changelog: String,
    pub(crate) head_changelog: String,
    pub(crate) stage_version_changed: bool,
    pub(crate) geometry_lock_changed: bool,
}

fn touches_crate_code(changed: &[(char, String)]) -> bool {
    changed.iter().any(|(_, p)| {
        p.starts_with("crates/")
            && p.ends_with(".rs")
            && !p.contains("/tests/")
            && !p.contains("/benches/")
    })
}

fn existing_golden_changed(changed: &[(char, String)]) -> bool {
    changed
        .iter()
        .any(|(s, p)| *s == 'M' && p.starts_with("fixtures/golden/"))
}

/// Lines added to one `[Unreleased]` section between base and head.
fn added(base: &Changelog, head: &Changelog, section: &str) -> usize {
    let b: BTreeSet<String> = base
        .unreleased()
        .remove(section)
        .unwrap_or_default()
        .into_iter()
        .collect();
    head.unreleased()
        .remove(section)
        .unwrap_or_default()
        .iter()
        .filter(|l| l.starts_with("- ") && !b.contains(*l))
        .count()
}

/// Applies the rules; returns every violation.
pub(crate) fn check(f: &Facts) -> Vec<String> {
    let head = match parse(&f.head_changelog) {
        Ok(h) => h,
        Err(errs) => {
            return errs
                .into_iter()
                .map(|e| format!("CHANGELOG.md is malformed: {e}"))
                .collect();
        }
    };
    let base = parse(&f.base_changelog).unwrap_or_default();
    let unreleased_changed = base.unreleased() != head.unreleased();
    let mut v = Vec::new();

    let title = f.title.as_deref().and_then(|t| pr_title::parse(t).ok());
    let needs_entry_by_title = title
        .as_ref()
        .is_some_and(|t| t.breaking || matches!(t.kind.as_str(), "feat" | "fix" | "revert"));
    let opted_out = f.labels.iter().any(|l| l == "no-changelog");
    if (needs_entry_by_title || touches_crate_code(&f.changed)) && !unreleased_changed && !opted_out
    {
        v.push(
            "Missing entry: this change is user-visible (title type or crate code) but `## [Unreleased]` \
             has no new line. Add one, or label the PR `no-changelog` if nobody could notice it."
                .to_owned(),
        );
    }

    let profile_changed = f
        .changed
        .iter()
        .any(|(_, p)| p.starts_with("crates/ll-export/assets/profiles/"));
    let cut_triggers: Vec<&str> = [
        (f.stage_version_changed, "a STAGE_VERSION changed"),
        (
            existing_golden_changed(&f.changed),
            "an existing golden fixture changed",
        ),
        (profile_changed, "a built-in profile changed"),
        (
            f.geometry_lock_changed,
            "a GEOMETRY_CRATES version changed in Cargo.lock",
        ),
        (
            title
                .as_ref()
                .is_some_and(|t| t.scope.as_deref() == Some("geometry")),
            "the PR title has the `geometry` scope",
        ),
    ]
    .into_iter()
    .filter_map(|(hit, why)| hit.then_some(why))
    .collect();
    if !cut_triggers.is_empty() && added(&base, &head, "Cut output") == 0 {
        v.push(format!(
            "Missing Cut output line: {}. Say which pieces change, how, and whether to re-cut.",
            cut_triggers.join("; ")
        ));
    }

    let format_changed = f.changed.iter().any(|(_, p)| {
        p == "crates/ll-model/src/format.rs" || p == "crates/ll-io/src/project_file/migrate.rs"
    });
    if format_changed && added(&base, &head, "Files and profiles") == 0 {
        v.push(
            "Missing Files and profiles line: a format constant or migration changed.".to_owned(),
        );
    }
    v
}

/// Parses `["a","b"]` (GitHub's toJSON of label names) without a JSON crate.
pub(crate) fn parse_labels(json: &str) -> Vec<String> {
    json.split('"')
        .enumerate()
        .filter(|(i, s)| i % 2 == 1 && !s.is_empty())
        .map(|(_, s)| s.to_owned())
        .collect()
}

/// Did a `STAGE_VERSION` definition change in crate code? Only added or
/// removed lines of `crates/**/*.rs` that assign it count, so docs and tools
/// that merely mention the name don't trigger the rule.
pub(crate) fn stage_version_in_diff(diff: &str) -> bool {
    let mut in_crate_rs = false;
    diff.lines().any(|l| {
        if let Some(path) = l
            .strip_prefix("+++ b/")
            .or_else(|| l.strip_prefix("--- a/"))
        {
            in_crate_rs = path.starts_with("crates/") && path.ends_with(".rs");
            return false;
        }
        in_crate_rs
            && (l.starts_with('+') || l.starts_with('-'))
            && !l.starts_with("+++")
            && !l.starts_with("---")
            && l.contains("STAGE_VERSION")
            && l.contains('=')
    })
}

/// Versions of the geometry crates in a Cargo.lock.
pub(crate) fn geometry_versions(lock: &str, crates: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut name: Option<String> = None;
    for line in lock.lines() {
        if let Some(n) = line.strip_prefix("name = ") {
            name = Some(n.trim_matches('"').to_owned());
        } else if let (Some(v), Some(n)) = (line.strip_prefix("version = "), &name) {
            if crates.contains(n) {
                out.entry(n.clone())
                    .or_default()
                    .push(v.trim_matches('"').to_owned());
            }
            name = None;
        }
    }
    out
}

/// The shared GEOMETRY_CRATES list.
pub(crate) fn geometry_crates() -> Vec<String> {
    let path = util::root().join("crates/ll-engine/geometry-crates.txt");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Gathers facts from git and runs the rules.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let base = arg(args, "--base").unwrap_or_else(|| "origin/main".to_owned());
    let crates = geometry_crates();
    let facts = Facts {
        title: arg(args, "--title"),
        labels: arg(args, "--labels")
            .map(|j| parse_labels(&j))
            .unwrap_or_default(),
        changed: git::changed_files(&base)?,
        base_changelog: git::show_at_base(&base, "CHANGELOG.md"),
        head_changelog: std::fs::read_to_string(util::root().join("CHANGELOG.md"))
            .unwrap_or_default(),
        stage_version_changed: stage_version_in_diff(&git::diff_lines(&base)?),
        geometry_lock_changed: geometry_versions(&git::show_at_base(&base, "Cargo.lock"), &crates)
            != geometry_versions(
                &std::fs::read_to_string(util::root().join("Cargo.lock")).unwrap_or_default(),
                &crates,
            ),
    };
    let violations = check(&facts);
    if violations.is_empty() {
        util::print("changelog-check: ok");
        Ok(())
    } else {
        Err(format!(
            "changelog-check failed:\n- {}",
            violations.join("\n- ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "# Changelog\n\nIntro text.\n\n## [Unreleased]\n\n## [0.1.0] - 2027-01-02\n### Added\n- First (#1)\n";

    fn with(unreleased: &str) -> String {
        BASE.replace(
            "## [Unreleased]\n",
            &format!("## [Unreleased]\n{unreleased}"),
        )
    }

    fn facts(head: &str) -> Facts {
        Facts {
            base_changelog: BASE.to_owned(),
            head_changelog: head.to_owned(),
            ..Facts::default()
        }
    }

    #[test]
    fn parses_valid_file_with_empty_unreleased() {
        let log = parse(BASE).unwrap();
        assert_eq!(log.versions.len(), 2);
        assert!(log.unreleased().is_empty());
    }

    #[test]
    fn rejects_bad_date_unknown_section_and_order() {
        let bad = "# Changelog\n## [Unreleased]\n### Added\n- a\n### Cut output\n- b\n### Misc\n## [0.1.0] - 2027-1-2\n";
        let errs = parse(bad).unwrap_err().join("\n");
        assert!(errs.contains("out of order"), "{errs}");
        assert!(errs.contains("unknown section `Misc`"), "{errs}");
        assert!(errs.contains("ISO date"), "{errs}");
    }

    #[test]
    fn missing_entry_for_feat_title() {
        let mut f = facts(BASE);
        f.title = Some("feat: add star maps".into());
        assert!(check(&f)[0].starts_with("Missing entry"));
        f.head_changelog = with("### Added\n- Star maps (#9)\n");
        assert!(check(&f).is_empty());
    }

    #[test]
    fn missing_entry_for_crate_code_and_label_override() {
        let mut f = facts(BASE);
        f.title = Some("refactor: tidy".into());
        f.changed = vec![('M', "crates/ll-core/src/offset.rs".into())];
        assert_eq!(check(&f).len(), 1);
        f.labels = vec!["no-changelog".into()];
        assert!(check(&f).is_empty());
        f.changed = vec![('M', "crates/ll-core/tests/offset.rs".into())];
        f.labels.clear();
        assert!(check(&f).is_empty(), "test-only changes need no entry");
    }

    #[test]
    fn stage_version_needs_cut_output_even_with_label() {
        let mut f = facts(&with("### Added\n- Something (#3)\n"));
        f.stage_version_changed = true;
        f.labels = vec!["no-changelog".into()];
        assert!(check(&f)[0].starts_with("Missing Cut output"));
        f.head_changelog =
            with("### Cut output\n- Hang loops 0.4 mm thicker; re-cut ornaments (#3)\n");
        assert!(check(&f).is_empty());
    }

    #[test]
    fn golden_profile_lock_and_scope_trigger_cut_output() {
        for (changed, lock, title) in [
            (
                vec![('M', "fixtures/golden/ring/expected.svg".to_owned())],
                false,
                "test: x",
            ),
            (
                vec![(
                    'M',
                    "crates/ll-export/assets/profiles/diode-20w.ron".to_owned(),
                )],
                false,
                "chore: x",
            ),
            (vec![], true, "build: bump"),
            (vec![], false, "fix(geometry): inset rounding"),
        ] {
            let mut f = facts(&with("### Fixed\n- x (#4)\n"));
            f.changed = changed;
            f.geometry_lock_changed = lock;
            f.title = Some(title.into());
            assert!(
                check(&f)
                    .iter()
                    .any(|v| v.starts_with("Missing Cut output")),
                "{title}"
            );
        }
        let mut f = facts(BASE);
        f.changed = vec![('A', "fixtures/golden/new/expected.svg".into())];
        assert!(check(&f).is_empty(), "a new golden needs nothing");
    }

    #[test]
    fn format_change_needs_files_and_profiles() {
        let mut f = facts(&with("### Changed\n- x (#5)\n"));
        f.changed = vec![('M', "crates/ll-model/src/format.rs".into())];
        assert!(
            check(&f)
                .iter()
                .any(|v| v.starts_with("Missing Files and profiles"))
        );
        f.head_changelog = with("### Files and profiles\n- Project format 3 (opens 2–3) (#5)\n");
        assert!(check(&f).is_empty());
    }

    #[test]
    fn malformed_file_fails() {
        let f = facts("no heading\n");
        assert!(check(&f)[0].contains("malformed"));
    }

    #[test]
    fn labels_and_diff_and_lock_helpers() {
        assert_eq!(
            parse_labels(r#"["no-changelog","perf"]"#),
            vec!["no-changelog", "perf"]
        );
        assert!(parse_labels("[]").is_empty());
        let bump = "--- a/crates/ll-engine/src/stages/arrange.rs\n+++ b/crates/ll-engine/src/stages/arrange.rs\n-pub const STAGE_VERSION: u32 = 1;\n+pub const STAGE_VERSION: u32 = 2;\n";
        assert!(stage_version_in_diff(bump));
        let mention = "--- a/xtask/src/changelog.rs\n+++ b/xtask/src/changelog.rs\n+// STAGE_VERSION = rule\n";
        assert!(
            !stage_version_in_diff(mention),
            "tools mentioning the name don't count"
        );
        let doc = "--- a/crates/ll-engine/src/key.rs\n+++ b/crates/ll-engine/src/key.rs\n+/// see STAGE_VERSION\n";
        assert!(
            !stage_version_in_diff(doc),
            "a mention without assignment doesn't count"
        );
        let lock = "[[package]]\nname = \"i_overlay\"\nversion = \"9.2.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n";
        let v = geometry_versions(lock, &["i_overlay".to_owned()]);
        assert_eq!(v.get("i_overlay").unwrap(), &vec!["9.2.0".to_owned()]);
        assert_eq!(v.len(), 1);
    }
}
