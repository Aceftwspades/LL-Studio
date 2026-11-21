# ADR-0001: Crate graph with ll-model at the bottom
- **Status:** accepted, 2026-11-21; amended round 16 (`ll-export` added).
- **Context:** the validators need profile values; profiles in a higher IO crate created an upward dependency (round 15). In round 16, the engine's export stage needed the SVG writer and adapters, which lived in the IO crate.
- **Decision:** `ll-model` (pure data, including Edit + apply and the canonical encoding) at the bottom. Then:
  - `ll-core`, `ll-gen`, `ll-mesh` (wgpu-free);
  - **`ll-export`** (pure byte producers: SVG + lint, adapters, assembly sheet, BOM, embedded built-in profiles);
  - `ll-print` (bytes);
  - `ll-engine` (pipeline runtime shared by app and CLI);
  - `ll-io` (filesystem only: project file, migrations, recovery, user cache and profiles, catalogues);
  - `ll-render` (wgpu).

  See ARCHITECTURE §1.
- **Consequences:** no cycles; the engine stays free of the filesystem; the CLI and app share one pipeline; splits beyond this need a new ADR.
