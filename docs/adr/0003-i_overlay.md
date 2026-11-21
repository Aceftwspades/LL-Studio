# ADR-0003: i_overlay integer API, pinned (version and API confirmed in M0 T9)
- **Status:** accepted, 2026-11-21; **API verification pending (T9)**.
- **Context:**
  - Determinism across OSes. i_overlay's integer arcs use CORDIC; its float outline code uses `powi`.
  - Round 14 checked version 9.2.0 against the source. A round-16 web search found published versions only up to 8.0.0 and couldn't find the integer offset API. That conflict must be settled from the crate itself, not from search results.
- **Decision:**
  - Use the integer API only, pinned with `=` plus a committed `Cargo.lock` (which also pins i_float, i_shape and i_tree). The versions enter the engine fingerprint; an upgrade regenerates goldens and invalidates caches.
  - **M0 T9 records here** the exact version, the crate paths and signatures used (boolean ops, integer outline/offset, arc options, per-edge provenance) and the lockfile entries.
  - **Pre-decided fallback:** if the pinned version has no integer offset, `ll-core::offset` implements its own **integer per-face inset** (offset on the arrangement faces with exact i64/i128 predicates and our own arc flattening) and uses i_overlay for booleans only. The float outline path is never used.
- **Consequences:** clipper2 remains a last-resort fallback with its own goldens. The single-maintainer risk is noted in PLAN §14.
