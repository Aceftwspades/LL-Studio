# ADR-0006: .llproj = zip of RON model + sources + derived cache
- **Status:** accepted.
- **Decision:** `project.ron` (the only migrated part, with a versioned envelope and migration chain tested against fixtures); `sources/` holds imports verbatim; `cache/geometry.postcard` is derived, keyed by Merkle key + ENGINE_VERSION, and discarded on mismatch; `exports.ron` holds hashes of the last exported sheets so the app can warn when geometry has changed. Writes are atomic.
- **Consequences:** human-diffable projects; derived data never blocks opening a file.
