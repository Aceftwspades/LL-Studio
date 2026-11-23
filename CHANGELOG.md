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
- `ll-cli test-cut bend [--out FILE]` writes a 175 × 212 mm bend test for lamp shades:
  - six kerf-bend panels (link widths 1.0, 1.5 and 2.0 mm; top row slots vertical, bottom row horizontal, so one board tests both grain directions);
  - six radius formers (R25–R150) to bend them over.

  Record the smallest radius each panel survives after 10 bends and a 24-hour hold. This geometry is temporary and will be replaced in M2f.
- `ll-cli test-cut inlay-pockets --kerf MM` and `ll-cli test-cut inlay-inserts --kerf MM` write the inlay fit ladder as two files, one per wood:
  - 11 gap steps from −0.10 to +0.15 mm per side, each cut twice;
  - marked with engraved bars and dots, on the board and on every insert.

  `MM` is that wood's kerf from the test cut, (top + bottom) / 2. Cut the inserts on the same passes as the pockets and fit them face down. This geometry is temporary and will be replaced in M2f.
- `ll-cli ornament` makes the first real piece: a lace ornament (default 70 mm, 12 petals; options `--diameter`, `--petals`, `--kerf`, `--min-width`, `--min-gap`, `--out`). It has a solid rim, petal holes, a centre hole and a hang hole. Before writing anything it checks the design:
  - **error:** a piece would fall out (the ornament isn't one connected sheet); the file is never written;
  - **note to check:** a wall thinner than the minimum width (default 2 mm) or a gap narrower than the minimum gap (default 2.5 mm), with the location in mm; the file is written only with `--accept-notes` (the command-line "Cut as is").

  Hole tips narrower than the minimum gap are rounded automatically, because a diode burns sharp tips rather than cutting them. Holes too small to cut cleanly stay solid, and an info line says so. Kerf is compensated in the file (default 0.17 mm for 3 mm ply), so the cut piece matches the design; keep LightBurn's kerf offset at 0.
  Curves are written as true arcs, fitted within 0.01 mm. The default ornament has about 275 segments instead of 1,300 straight ones, so LightBurn and GRBL have far less to process.
- Every file the command line writes is checked against the LightBurn SVG contract first: mm units, paths only, exact layer colours, closed cut paths, and true arcs (ADR-0007). A file that fails is never written.

[Unreleased]: https://github.com/aceftwspades/LL-Studio/commits/main
