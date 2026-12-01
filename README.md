# LL Studio

A layered geometric pattern generator for laser cutting. It makes mandalas, sacred geometry, vortices, Islamic stars, Voronoi lace, Truchet, fractals, shader-style shapes and moiré, optionally clipped into silhouettes, plus backlit and edge-lit LED pieces with WLED export. Output is LightBurn-ready SVG (with adapters for other laser software) that cuts and assembles correctly on diode and CO₂ lasers, on any sheet size.

**Status:** M2a, M2b, M2f, M2p and M2c are built; their workshop tests (`docs/TESTS_TODO.md`) are still to do, and M3a (tile sets and the first algorithmic pack) is next.
- **Layered pieces:** mandalas (lace, rosette, vortex, aligned, Islamic stars, Voronoi, Truchet, Penrose), spaced or glued, framed or backlit, cut on 12 in sheets or boards, in one wood or several.
- **Single pieces:** ornaments.
- **Personalised pieces:** sound waves, star maps, text, name signs and batch names from a CSV.
- **Other forms:** inlays and lamp shades.
- **3D preview:** the 3D view and PNG mock-ups: the assembled piece at its true depth, and a lamp shade lit by its bulb in a room.

All of it runs in the desktop app and the CLI. **Start with [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md)** (the workshop guide). `CHANGELOG.md` lists every change, and `docs/TESTS_TODO.md` the workshop tests still to do. Repo: `aceftwspades/LL-Studio` (crates use the `ll-` prefix).

Docs:
- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md): the workshop guide, from test cut to finished piece
- [`docs/PLAN.md`](docs/PLAN.md): what we build and in which milestones
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): crate graph, pipeline stages, threads, cache, project file
- [`docs/adr/`](docs/adr/): architecture decision records
- [`docs/M0_TASKS.md`](docs/M0_TASKS.md): repository skeleton and first tasks
- [`docs/ENGINEERING.md`](docs/ENGINEERING.md): how we write the code (top priority)
- [`docs/GLOSSARY.md`](docs/GLOSSARY.md): terms used in code and UI
- [`docs/REFERENCE_MACHINE.md`](docs/REFERENCE_MACHINE.md): the owner's PC, where performance budgets are measured
- [`docs/UI_DESIGN.md`](docs/UI_DESIGN.md): how the app looks and behaves (top priority)
- [`docs/RESEARCH.md`](docs/RESEARCH.md): sourced research, Parts 1–8
- [`docs/REVIEW_LOG.md`](docs/REVIEW_LOG.md): every review finding and its disposition

Written in Rust: a desktop app (egui, `ll-studio`) and a command line (`ll-cli`).

## License
Licensed under either of
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in this work shall be dual licensed as above, without any additional terms or conditions.

Files you generate with this software are yours. You may sell both the physical pieces and the files.
