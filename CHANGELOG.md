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
- `ll-cli --version` and `ll-cli --help`.
- `ll-cli spike sheet [--out FILE]` writes a 100 × 40 mm LightBurn test sheet: three small parts that use all four layers (00 engrave, 01 score, 02 cut, 03 release cut), to check that LightBurn maps the colours and keeps the file order.
- `ll-cli test-cut mini [--out FILE]` writes the 120 × 95 mm mini calibration test cut and prints what to measure. Cut it twice, once with the grain left ↔ right and once turned 90°. It holds:
  - two 10 mm kerf squares, one per cut type (holes and outlines), to measure with calipers;
  - a kerf comb (ten 5 mm strips in a 50 mm window) for measuring kerf without calipers;
  - a peg with slots A–D;
  - holes Ø1.5–2.5 that must drop out;
  - walls and bridges, both along and across the grain;
  - a heat patch cut in two orders;
  - reveal discs;
  - a serpentine to find the through-cut speed.

  This geometry is temporary and will be replaced in M1–M2.
- Every file the command line writes is checked against the LightBurn SVG contract first: mm units, paths only, exact layer colours, closed cut paths, and true arcs (ADR-0007). A file that fails is never written.

[Unreleased]: https://github.com/aceftwspades/LL-Studio/commits/main
