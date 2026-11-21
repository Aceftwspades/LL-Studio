# ADR-0001: Crate graph with ll-model at the bottom
- **Status:** accepted, 2026-11-21.
- **Context:** the validators need profile values; profiles in a higher IO crate created an upward dependency (round 15).
- **Decision:** `ll-model` (pure data, including Edit + apply) at the bottom; then `ll-core`, `ll-gen`, `ll-mesh` (wgpu-free), `ll-print` (bytes), `ll-engine` (pipeline runtime shared by app and CLI), `ll-io` (the only IO crate besides the shells) and `ll-render` (wgpu). See ARCHITECTURE §1.
- **Consequences:** no cycles; the CLI and app share one pipeline; splits beyond this need a new ADR.
