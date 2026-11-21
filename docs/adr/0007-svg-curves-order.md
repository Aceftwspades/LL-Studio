# ADR-0007: SVG curve and order policy
- **Status:** **proposed; decided by M0 T5** (LightBurn import spike, run before the SVG writer in T3).
- **Context:** export refits arcs and biarcs (PLAN §6.1). Whether LightBurn imports SVG `A` (elliptical arc) commands exactly, or handles cubic Béziers better, decides how the writer emits curves, which constructs the linter bans, and whether biarc refit is worth building in M1. File order and group handling with optimisation off decide how cut order is encoded.
- **Options:** (a) `A` arcs; (b) cubics (4-point approximations within 0.02 mm); (c) polylines simplified at 0.03 mm.
- **Decision:** _to be recorded from T5's measurements_: per option, the imported bounding box (±0.01 mm), node count, and whether arcs survive as arcs in LightBurn's node editor and in its cut-time estimate.
- **Consequences:** the writer, linter and refit scope follow this ADR.
