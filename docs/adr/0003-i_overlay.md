# ADR-0003: i_overlay integer API, pinned
- **Status:** accepted, 2026-11-21; **API verified in M0 T9** (2026-11-21).
- **Context:** determinism across OSes. Round 16 couldn't confirm the version or the integer offset API from web search (it found releases only up to 8.0.0). T9 settled it from the crate itself: **i_overlay 9.2.0 is published on crates.io and has a full integer outline API.**
- **Decision (offsets changed since: see the update at the end):** use only the integer API, pinned with `=9.2.0` plus the committed `Cargo.lock`. The versions enter the engine fingerprint, and an upgrade regenerates goldens and needs a "Cut output" changelog line.

## Verified API (T9: `crates/ll-core/tests/i_overlay_spike.rs`, 8 tests)
| Need | Path / signature | Verified |
|---|---|---|
| Booleans | `i_overlay::core::single::SingleIntOverlay::overlay(&self, source, OverlayRule, FillRule) -> IntShapes<i32>` (`OverlayRule::{Union, Intersect, Difference, …}`, `FillRule::NonZero`) | exact areas for union, intersection and difference |
| Integer offset (grow and shrink) | `i_overlay::mesh::int::outline::offset::IntOutlineOffset::outline(&self, &IntOutlineStyle<i32>) -> Result<IntShapes<i32>, IntOutlineError>`; `validate_outline` for an optional bounds check; `outline_into` reuses a `FlatContoursBuffer` | grow: corner vertices within [r − tol, r]; shrink: a straight-edged square insets exactly; a 1 mm neck disappears under a 0.6 mm inset |
| Style | `i_overlay::mesh::int::style::IntOutlineStyle::new(offset).math(MathMode::Integer).line_join(IntLineJoin::Round(ArcOptions))` | `MathMode::Integer` is the default ("fixed-point directions and integer trigonometry"); `MathMode::Float` is explicitly not bitwise reproducible, so it is **never used** |
| Per-radius arcs | `i_overlay::mesh::int::arc::ArcOptions { max_step: Angle, rotation_precision }`. `max_step` is clamped to 1/1024–1/8 turn | step computed **in integers**: `2·Angle::atan2(√(2·r·tol − tol²), r − tol)` with an integer square root. `Angle` (i_float 5.0.0) is a `u32` fraction of a turn with CORDIC `sin_cos`. `Angle::from_radians` takes floats, so it is not used |
| Provenance | `i_overlay::core::edge_overlay::EdgeOverlay<i32, D>` with `add_edges(InputEdge { a, b, data }, ShapeType)` and `build_vector_shapes(OverlayRule, FillRule) -> Vec<DataVectorShape<i32, D>>`; `D: OverlayEdgeData` (`merge`, optional `split`/`reversed`) | output edges carry the id of the input element they came from; coincident edges merge deterministically (smaller id) |
| Coordinate range | i32 engine: every coordinate in −2³⁰ … 2³⁰ − 1, **not checked at runtime** | matches `ll-model::units::MAX_UM` (±2³⁰ µm), so validated `Um` values are always in range |
| Determinism | outline output hash is a fixed constant in the test | asserted on Linux; CI runs the same test on Windows |

**Lockfile entries** (part of `GEOMETRY_CRATES`): `i_overlay 9.2.0`, `i_float 5.0.0`, `i_shape 5.0.0`, `i_tree 0.20.0`, `i_key_sort 0.12.0`. T9 added `i_key_sort` to `crates/ll-engine/geometry-crates.txt`, because sorting can change output order.

## Consequences
- **No fallback is needed:** the pre-decided integer per-face inset is not scheduled for M1. clipper2 remains a last-resort fallback with its own goldens; the single-maintainer risk is in PLAN §14.
- **Arc steps** are always computed with the integer formula above (ll-core `offset.rs` in M1). The float `Angle` helpers are not used in core crates.
- **Buffer reuse** (ENGINEERING §7.2 [V]) is available through `outline_into` with a reusable `FlatContoursBuffer`.
- **Bounds:** coordinates must be validated before calling i_overlay, which doesn't check them. `Um` construction already enforces the range.

## Update (2026-12-25): offsets draw their own outline
- **Only the integer booleans are used now.** `ll_core::ops::offset` draws each ring's moved outline itself (`crates/ll-core/src/moved.rs`) as one closed line that may cross itself, and i_overlay's boolean keeps what it winds round (`FillRule::Positive`). `IntOutlineOffset` and `ArcOptions` are no longer called.
- **Why:** the library's outline puts two *spokes* at every corner that closes in: a line as long as the offset, in to the corner and out again. On a wall drawn as a few thousand short sides that's a few thousand spokes that all cross each other, and finding those crossings was three quarters of the time a folk paper-cut took, and more than half for most styles. Nearly all of them can be left out: where the moved sides cross, the crossing is the corner. The module's notes say when, and why the result is the same.
- **Checked** against distances measured point by point, on 18,000 random shapes and the front layers of ten styles at ten distances: every edge is where it should be to within the arc tolerance and the tidying. A smaller set of the same runs with the tests (`offsets_are_where_measured_distances_say`).
- **Determinism:** arcs and corners are IEEE `f64` arithmetic, `sqrt` and `libm`, rounded to whole µm, as in every pattern family. The library's float mode is still never used. The arc step is `2·atan2(√(2·r·t − t²), r − t)`, at most an eighth of a turn.
- **Where offsets are slow now** the time is in the boolean itself: its number of sides, and the spokes that stay at corners sharper than a right angle.
