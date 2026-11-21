# Contributing to LL Studio

The design documents in `docs/` are frozen (review round 17). Design changes go through an ADR in `docs/adr/` or a GitHub issue. Rules for code are in `docs/ENGINEERING.md`; the runtime design is in `docs/ARCHITECTURE.md`.

## Everyday commands
Everything CI runs is a `just` recipe:

| Recipe | What it does |
|---|---|
| `just lint` | rustfmt check, clippy.toml drift check, lint canary, clippy `-D warnings` |
| `just test` | nextest (`ci` profile) |
| `just deny` | licences, advisories, sources |
| `just corpus-hash` | determinism corpus hashes (CI compares Linux and Windows) |
| `just bench-gate` | gungraun instruction-count gate (needs valgrind) |
| `just ci` | all of the above, in CI order |

## Branches and pull requests
- **Trunk-based:** short-lived `feat/…`, `fix/…`, `docs/…` branches off `main`, squash-merged.
- **PR titles** follow Conventional Commits: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `chore`, `revert`, with an optional scope (`fix(geometry): …`) and `!` for breaking changes. CI checks this (`cargo xtask pr-title-check`).
- **Changelog:** every user-visible change adds a line under `## [Unreleased]` in `CHANGELOG.md`, in the same PR (ENGINEERING §11.1).
  - **Cut output** is required whenever geometry can change: a `STAGE_VERSION` bump, a changed golden, a built-in profile change, a geometry crate update, or a `geometry` scope.
  - **Files and profiles** is required for format changes and migrations.
  - The `no-changelog` label skips only the "missing entry" rule, for changes nobody could notice.

## Releasing
1. `just release X.Y.Z` creates `release/vX.Y.Z`. It moves `[Unreleased]` under the new version with its version line, bumps the workspace version, and commits.
2. Push the branch and open a PR titled `chore(release): vX.Y.Z`, with this checklist pasted in:
   - [ ] budgets measured on the reference machine (ENGINEERING §7.1)
   - [ ] full acceptance tier ≤ 60 min (ENGINEERING §9)
   - [ ] a fresh `docs/acceptance/LOG.md` entry for each family or form under Cut output
   - [ ] LightBurn import re-check (MINOR releases)
   - [ ] version line reviewed
   - [ ] signed, or marked unsigned with SHA-256
3. After the squash-merge: `just tag X.Y.Z`, then push the tag. `release.yml` builds, packages and publishes the notes.

## Licence
By contributing you agree that your work is licensed MIT OR Apache-2.0, like the rest of the project.
