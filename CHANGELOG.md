# Changelog

All notable changes to LL Studio that a maker could notice are recorded here, in detail: what changed, where, why, and what to do about it. Developer-only changes (refactors, tests, CI, internal docs) live in the git history instead.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and LL Studio follows [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html): versions are `0.y.z` until 1.0, and pre-releases are tagged `-alpha.N` or `-beta.N`. Milestone names (M1, M2a, …) are never versions.

How to read a release:
- The line under each version heading lists the project and profile file formats, the engine fingerprint (also shown in About and on the assembly sheet) and the pipeline stages whose output changed.
- **Cut output** comes first: every change that makes the same project, seed and profile produce different geometry, which pieces are affected, and whether a re-cut or re-check is advised.
- **Files and profiles** comes last: file-format changes, migrations, and how older or newer files open.

Planning history (review rounds 1–17) is in [docs/REVIEW_LOG.md](docs/REVIEW_LOG.md) and is not repeated here.

## [Unreleased]
### Added
- `ll-cli --version` and `ll-cli --help`. The command line tool exists, but has no drawing commands yet; the test sheet and test-cut commands come next (M0).

[Unreleased]: https://github.com/aceftwspades/LL-Studio/commits/main
