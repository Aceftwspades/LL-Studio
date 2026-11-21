# ADR-0003: i_overlay 9.2.0 integer API, pinned
- **Status:** accepted.
- **Context:** determinism across OSes. i_overlay's integer arcs use CORDIC; its float outline code uses `powi` (verified).
- **Decision:** use the integer API only; pin with `=9.2.0` plus a committed `Cargo.lock` (which also pins i_float, i_shape and i_tree); `ENGINE_VERSION` includes these versions; an upgrade regenerates goldens and invalidates caches.
- **Consequences:** clipper2 is a fallback with its own goldens.
