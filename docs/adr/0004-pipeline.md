# ADR-0004: Hand-written stage graph, Merkle keys, coordinator dedup (no salsa)
- **Status:** accepted.
- **Context:** salsa is self-described as experimental; our graph is small and fixed. Round-15 prototypes showed that single-flight inside rayon deadlocks, that a panic in `spawn` aborts the process, and that quick_cache sharding drops large entries.
- **Decision:** a static stage table (ARCHITECTURE §4); keys `keyed_hash(stage key, ENGINE_VERSION ‖ upstream keys ‖ quantised params)`; dedup and topological scheduling in the coordinator; non-blocking cache reads in workers; a Mutex LRU weighted by bytes with pinning; two pools; per-scope cancel tokens; `catch_unwind` in every spawn plus a coordinator supervisor.
- **Consequences:** more explicit code, but deterministic and testable.
