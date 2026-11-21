//! Developer tasks for LL Studio, run as `cargo xtask <task>`.
//!
//! The whole xtask is an IO tool (files, processes, environment).
#![expect(clippy::disallowed_methods, reason = "xtask is a developer IO tool")]

mod bans;
mod canary;
mod corpus;
mod stubs;
mod util;

use std::process::ExitCode;

const USAGE: &str = "\
cargo xtask <task>

  gen-clippy-toml [--check]   write (or verify) clippy.toml from xtask/src/bans.rs
  lint-canary                 assert every banned path still fires (ENGINEERING §3)
  corpus-hash <out.json>      hash the determinism corpus
  pr-title-check <title>      Conventional Commits PR title
  changelog-check             changelog rules (ENGINEERING §11.1)
  check-stage-versions        golden ↔ STAGE_VERSION rule (ENGINEERING §6.1)
  release <X.Y.Z> [--dry-run] prepare a release PR
  tag <X.Y.Z>                 tag the merged release
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("gen-clippy-toml") => bans::gen_clippy_toml(args.iter().any(|a| a == "--check")),
        Some("lint-canary") => canary::run(),
        Some("corpus-hash") => corpus::run(args.get(1).map(String::as_str)),
        Some("pr-title-check") => stubs::stub("pr-title-check"),
        Some("changelog-check") => stubs::stub("changelog-check"),
        Some("check-stage-versions") => stubs::stub("check-stage-versions"),
        Some("release") => stubs::stub("release"),
        Some("tag") => stubs::stub("tag"),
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
