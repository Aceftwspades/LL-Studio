//! `cargo xtask release`, `tag` and `release-notes` (ENGINEERING §11.1, §12).
//!
//! `main` is protected, so `release` prepares a `release/vX.Y.Z` branch for a
//! PR; after the squash-merge, `tag` creates the annotated tag that triggers
//! `release.yml`, which prints the notes with `release-notes`.
use crate::{git, util};

const REPO: &str = "https://github.com/aceftwspades/LL-Studio";

/// Checks `X.Y.Z` or `X.Y.Z-alpha.N` / `-beta.N`.
pub(crate) fn valid_version(v: &str) -> bool {
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let core_ok = core.split('.').count() == 3
        && core.split('.').all(|p| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_digit())
                && (p == "0" || !p.starts_with('0'))
        });
    let pre_ok = pre.is_none_or(|p| {
        ["alpha.", "beta."].iter().any(|k| {
            p.strip_prefix(k)
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
    });
    core_ok && pre_ok
}

/// Days since 1970-01-01 → (year, month, day) (H. Hinnant's civil_from_days).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (era * 400 + yoe + i64::from(m <= 2), m, d)
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days(i64::try_from(secs / 86_400).unwrap_or(0));
    format!("{y:04}-{m:02}-{d:02}")
}

/// The version line under a release heading (ARCHITECTURE §10).
fn version_line() -> String {
    "Project format — · Profile formats — · Engine — (no engine yet)".to_owned()
}

/// Moves `[Unreleased]` entries under a new version heading and updates the links.
pub(crate) fn cut_release(
    text: &str,
    version: &str,
    date: &str,
    vline: &str,
) -> Result<String, String> {
    let start = text
        .find("## [Unreleased]")
        .ok_or("CHANGELOG.md has no `## [Unreleased]`")?;
    let body_start = start + "## [Unreleased]".len();
    let rest = &text[body_start..];
    let end_rel = [rest.find("\n## ["), rest.find("\n[Unreleased]:")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
    let entries = rest[..end_rel].trim();
    if !entries.lines().any(|l| l.starts_with("- ")) {
        return Err("nothing to release: `## [Unreleased]` has no entries".into());
    }
    let previous = rest[end_rel..]
        .lines()
        .find_map(|l| l.strip_prefix("## [").and_then(|r| r.split(']').next()))
        .map(str::to_owned);
    let mut out = String::new();
    out.push_str(&text[..start]);
    out.push_str(&format!(
        "## [Unreleased]\n\n## [{version}] - {date}\n{vline}\n\n{entries}\n"
    ));
    let mut tail = rest[end_rel..].to_owned();
    let new_unreleased = format!("[Unreleased]: {REPO}/compare/v{version}...HEAD");
    let new_link = match &previous {
        Some(p) => format!("[{version}]: {REPO}/compare/v{p}...v{version}"),
        None => format!("[{version}]: {REPO}/releases/tag/v{version}"),
    };
    tail = tail
        .lines()
        .map(|l| {
            if l.starts_with("[Unreleased]:") {
                format!("{new_unreleased}\n{new_link}")
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if !tail.contains(&new_link) {
        tail.push_str(&format!("\n{new_unreleased}\n{new_link}"));
    }
    out.push_str(&tail);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Sets `[workspace.package] version`.
pub(crate) fn bump_workspace_version(cargo_toml: &str, version: &str) -> Result<String, String> {
    let mut in_pkg = false;
    let mut done = false;
    let lines: Vec<String> = cargo_toml
        .lines()
        .map(|l| {
            if l.starts_with('[') {
                in_pkg = l.trim() == "[workspace.package]";
            } else if in_pkg && !done && l.starts_with("version = ") {
                done = true;
                let comment = l
                    .find('#')
                    .map(|i| format!(" {}", &l[i..]))
                    .unwrap_or_default();
                return format!("version = \"{version}\"{comment}");
            }
            l.to_owned()
        })
        .collect();
    if done {
        Ok(lines.join("\n") + "\n")
    } else {
        Err("no `version` in [workspace.package]".into())
    }
}

/// The body of one released section, for GitHub release notes.
pub(crate) fn section(text: &str, version: &str) -> Option<String> {
    let head = format!("## [{version}]");
    let start = text.find(&head)?;
    let body = &text[start..];
    let body = body.split_once('\n').map_or("", |(_, b)| b);
    let end = [body.find("\n## ["), body.find("\n[Unreleased]:")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(body.len());
    Some(body[..end].trim().to_owned())
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(util::root().join(path)).map_err(|e| format!("reading {path}: {e}"))
}

/// `release X.Y.Z [--dry-run]`.
pub(crate) fn release(args: &[String]) -> Result<(), String> {
    let version = args
        .get(1)
        .ok_or("usage: cargo xtask release <X.Y.Z> [--dry-run]")?;
    if !valid_version(version) {
        return Err(format!("`{version}` is not X.Y.Z or X.Y.Z-alpha.N/-beta.N"));
    }
    let dry = args.iter().any(|a| a == "--dry-run");
    let changelog = cut_release(&read("CHANGELOG.md")?, version, &today(), &version_line())?;
    let cargo = bump_workspace_version(&read("Cargo.toml")?, version)?;
    if dry {
        util::print(&format!("--- release v{version} (dry run) ---"));
        util::print(&section(&changelog, version).unwrap_or_default());
        return Ok(());
    }
    if !git::exec(&["status", "--porcelain"])?.trim().is_empty() {
        return Err("the working tree has uncommitted changes".into());
    }
    let branch = format!("release/v{version}");
    git::exec(&["checkout", "-b", &branch])?;
    std::fs::write(util::root().join("CHANGELOG.md"), changelog).map_err(|e| e.to_string())?;
    std::fs::write(util::root().join("Cargo.toml"), cargo).map_err(|e| e.to_string())?;
    let status =
        std::process::Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["update", "--workspace"])
            .current_dir(util::root())
            .status()
            .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("cargo update --workspace failed".into());
    }
    git::exec(&["commit", "-am", &format!("chore(release): v{version}")])?;
    util::print(&format!(
        "Prepared {branch}. Next:\n  git push -u origin {branch}\n  open a PR titled `chore(release): v{version}` with the release checklist (CONTRIBUTING.md)\n  after the squash-merge: cargo xtask tag {version}"
    ));
    Ok(())
}

/// `tag X.Y.Z`: checks the merged release, then creates the annotated tag.
pub(crate) fn tag(args: &[String]) -> Result<(), String> {
    let version = args.get(1).ok_or("usage: cargo xtask tag <X.Y.Z>")?;
    let cargo = read("Cargo.toml")?;
    if !cargo.contains(&format!("version = \"{version}\"")) {
        return Err(format!(
            "Cargo.toml's workspace version isn't {version}: merge the release PR first"
        ));
    }
    if section(&read("CHANGELOG.md")?, version).is_none() {
        return Err(format!("CHANGELOG.md has no `## [{version}]` section"));
    }
    git::exec(&[
        "tag",
        "-a",
        &format!("v{version}"),
        "-m",
        &format!("LL Studio v{version}"),
    ])?;
    util::print(&format!(
        "Tagged v{version}. Push it to start release.yml:\n  git push origin v{version}"
    ));
    Ok(())
}

/// `release-notes X.Y.Z`: prints that version's section.
pub(crate) fn release_notes(args: &[String]) -> Result<(), String> {
    let version = args
        .get(1)
        .ok_or("usage: cargo xtask release-notes <X.Y.Z>")?;
    let body =
        section(&read("CHANGELOG.md")?, version).ok_or(format!("no section for {version}"))?;
    util::print(&body);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n### Added\n- Star maps (#9)\n\n[Unreleased]: https://github.com/aceftwspades/LL-Studio/commits/main\n";

    #[test]
    fn versions() {
        for ok in ["0.1.0", "1.20.3", "0.0.1-alpha.1", "1.0.0-beta.12"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in [
            "1.0",
            "01.0.0",
            "1.0.0-rc.1",
            "1.0.0-alpha",
            "v1.0.0",
            "1.0.0-alpha.x",
        ] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_413), (2025, 11, 21));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn first_release_moves_entries_and_links() {
        let out = cut_release(LOG, "0.1.0", "2027-01-02", "Project format 1").unwrap();
        assert!(out.contains("## [Unreleased]\n\n## [0.1.0] - 2027-01-02\nProject format 1\n\n### Added\n- Star maps (#9)\n"));
        assert!(out.contains(
            "[Unreleased]: https://github.com/aceftwspades/LL-Studio/compare/v0.1.0...HEAD"
        ));
        assert!(
            out.contains("[0.1.0]: https://github.com/aceftwspades/LL-Studio/releases/tag/v0.1.0")
        );
        assert!(crate::changelog::parse(&out).is_ok(), "result stays valid");
        assert_eq!(
            section(&out, "0.1.0").unwrap(),
            "Project format 1\n\n### Added\n- Star maps (#9)"
        );
    }

    #[test]
    fn second_release_links_to_previous() {
        let first = cut_release(LOG, "0.1.0", "2027-01-02", "v").unwrap();
        let next = first.replace(
            "## [Unreleased]\n",
            "## [Unreleased]\n### Fixed\n- Kerf rounding (#12)\n",
        );
        let out = cut_release(&next, "0.1.1", "2027-02-01", "v").unwrap();
        assert!(out.contains(
            "[0.1.1]: https://github.com/aceftwspades/LL-Studio/compare/v0.1.0...v0.1.1"
        ));
        assert!(out.find("## [0.1.1]").unwrap() < out.find("## [0.1.0]").unwrap());
    }

    #[test]
    fn empty_unreleased_is_refused() {
        let empty = LOG.replace("### Added\n- Star maps (#9)\n", "");
        assert!(cut_release(&empty, "0.1.0", "2027-01-02", "v").is_err());
    }

    #[test]
    fn bumps_only_workspace_package_version() {
        let toml = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.0.0\" # source\nedition = \"2024\"\n\n[dependencies]\nversion = \"9\"\n";
        let out = bump_workspace_version(toml, "0.1.0").unwrap();
        assert!(out.contains("version = \"0.1.0\" # source"));
        assert!(out.contains("[dependencies]\nversion = \"9\""));
    }
}
