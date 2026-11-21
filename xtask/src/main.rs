//! Developer tasks for LL Studio, run as `cargo xtask <task>`.
//!
//! The whole xtask is an IO tool (files, processes, environment).
#![expect(clippy::disallowed_methods, reason = "xtask is a developer IO tool")]

mod bans;
mod canary;
mod changelog;
mod corpus;
mod git;
mod pr_title;
mod release;
mod stage_versions;
mod util;

use std::process::ExitCode;

const USAGE: &str = "\
cargo xtask <task>

  gen-clippy-toml [--check]                 write (or verify) clippy.toml from xtask/src/bans.rs
  lint-canary                               assert every banned path still fires (ENGINEERING §3)
  corpus-hash <out.json>                    hash the determinism corpus (ENGINEERING §8)
  pr-title-check <title>                    Conventional Commits PR title (ENGINEERING §11.1)
  changelog-check [--base REF] [--title T] [--labels JSON]
                                            changelog rules (ENGINEERING §11.1)
  check-stage-versions [--base REF]         golden ↔ STAGE_VERSION rule (ENGINEERING §6.1)
  release <X.Y.Z> [--dry-run]               prepare a release/vX.Y.Z branch for a PR
  tag <X.Y.Z>                               tag the merged release
  release-notes <X.Y.Z>                     print a version's changelog section
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("gen-clippy-toml") => bans::gen_clippy_toml(args.iter().any(|a| a == "--check")),
        Some("lint-canary") => canary::run(),
        Some("corpus-hash") => corpus::run(args.get(1).map(String::as_str)),
        Some("pr-title-check") => pr_title::run(args.get(1).map(String::as_str)),
        Some("changelog-check") => changelog::run(&args),
        Some("check-stage-versions") => stage_versions::run(&args),
        Some("release") => release::release(&args),
        Some("tag") => release::tag(&args),
        Some("release-notes") => release::release_notes(&args),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            util::eprint(&msg);
            ExitCode::FAILURE
        }
    }
}
