//! Thin wrappers over `git` for the PR checks.
use std::process::Command;

fn run(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(crate::util::root())
        .output()
        .map_err(|e| format!("running git {}: {e}", args.join(" ")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// `(status, path)` for every file changed between the merge base and HEAD.
pub(crate) fn changed_files(base: &str) -> Result<Vec<(char, String)>, String> {
    let text = run(&[
        "diff",
        "--name-status",
        "--no-renames",
        &format!("{base}...HEAD"),
    ])?;
    Ok(text
        .lines()
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let status = parts.next()?.chars().next()?;
            Some((status, parts.next()?.to_owned()))
        })
        .collect())
}

/// Added and removed lines (without context) between the merge base and HEAD.
pub(crate) fn diff_lines(base: &str) -> Result<String, String> {
    run(&["diff", "-U0", "--no-renames", &format!("{base}...HEAD")])
}

/// A file's contents at the merge base (empty if it didn't exist).
pub(crate) fn show_at_base(base: &str, path: &str) -> String {
    let mb = run(&["merge-base", base, "HEAD"]).unwrap_or_default();
    run(&["show", &format!("{}:{path}", mb.trim())]).unwrap_or_default()
}

/// Runs a git command that changes state (used by `release` and `tag`).
pub(crate) fn exec(args: &[&str]) -> Result<String, String> {
    run(args)
}
