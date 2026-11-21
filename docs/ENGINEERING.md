# LL Studio — Engineering Guide (code quality, clean implementation, performance)

Status: **v2, 2026-11-21, revised after review round 14** (a Rust engineer verified the configs against Rust 1.97 stable, crates.io and the i_overlay 9.2.0 source). **Top-priority reference for all implementation work.**
`PLAN.md` says *what* to build; this document says *how*. When they disagree, fix one of them; never diverge silently.

Tags:
- **[S]** sourced (links at the end)
- **[D]** our decision
- **[V]** verify in a spike
- **[✓]** verified in round 14 on the real toolchain

---

## 1. Principles
1. **A pure, deterministic core.**
   - Geometry, patterns, DFM and export are pure functions of `(model, profiles, seed)`.
   - No IO, globals, clocks, environment or unseeded randomness. The CLI and UI are thin shells [D].
2. **One representation per concept**: integer µm polygons, one model type per concept, one `Issue` type [D].
3. **Invariants in types and tests**, not in comments (§4, §9) [D].
4. **Boring code**: plain structs and enums, functions before traits, generics only to remove real duplication, macros only for boilerplate [D].
5. **Measure, then optimise the measured hot path** (§7) [S].
6. **The UI thread never computes geometry, and never blocks** (§6) [D].
7. **Automation enforces style**: lints, CI and templates. Reviews focus on design (§12) [D].

## 2. Workspace and crate graph
### 2.1 Rules
- **Split a crate only for:**
  - a compiler-enforced boundary, or
  - isolation of a heavy dependency (wgpu, 3MF/zip, audio)

  Otherwise use a module. A small crate with one dependent is a module [S].
- **No giant common crate** that every edit rebuilds [S].
- **Shared settings:**
  - versions in `[workspace.dependencies]`
  - lints in `[workspace.lints]`, which every member opts into with `[lints] workspace = true`; this is not implicit [S][✓]
  - all crates `publish = false` (an app, not a library ecosystem)
- **One-way dependencies:**

  ```
  ll-model  ←  ll-core  ←  ll-gen  ←  ll-io  ←  ll-app / ll-cli
      ↑            ↑           ↑
      └─────────── ll-render (mesh + preview)    ll-print (M4)
  ```

  Framework crates (egui, wgpu) appear only in `ll-app` and `ll-render`.

### 2.2 Phased crate plan (round 14 fixed the dependency direction)
| Phase | Crate | Contents |
|---|---|---|
| M0–M1 | **`ll-model`** | **serde data types only**: the project/document model, the profile schemas (machine, material, stock, LED, controller, printer, print material), `Issue`/`IssueCode`/`IssueId`, units and ids. No logic beyond validation constructors. Everything else depends on it, so validators can read kerf, w_e and g_e without an upward dependency |
| M0–M1 | `ll-core` | integer geometry, arrangement, offsets, classify/clean, validators, extrusion helpers |
| M1–M2 | `ll-gen` | emitters, families, composer, symmetry, construction, nesting |
| M1–M2 | `ll-io` | loaders, **migrations**, SVG writer and linter, project file, assembly sheet, BOM, adapters, catalogue reader |
| **M2c** | **`ll-render`** | **extrusion mesher (basic slab mesher)** + wgpu preview |
| M4 | `ll-print` | full slab mesher with bed splitting, print catalogue, 3MF writers |
| M0+ | `ll-cli`, `ll-app` | shells; the app owns the coordinator, undo and UI |

Later splits (`ll-geom`/`ll-dfm`, `ll-pattern`/`ll-stack`, `ll-export`/`ll-bom`/`ll-import`/`ll-data`) happen when a crate passes ~10k lines or gains an independent consumer. Each split gets an ADR.

### 2.3 Features
- Optional heavy subsystems sit behind features: `render`, `audio` (M2p), `osm` (M7), `profiling` (puffin).
- Features are **additive only** [D].
- CI runs `cargo hack check --each-feature` [D].

### 2.4 Toolchain
- **`rust-toolchain.toml` pins the exact stable version** (start at 1.97). Bumps are deliberate PRs that fix new clippy lints in one go. MSRV equals the pinned toolchain, since this is an unpublished app; egui 0.37 needs ≥ 1.95 [✓].
- **`Cargo.lock` is committed; CI builds with `--locked`.** This pins transitive crates too (an `=9.2.0` on i_overlay does not pin i_float, i_shape or i_tree) [✓][D].

## 3. Code style and lints
- **Formatting:** `rustfmt` defaults; `cargo fmt --check`.
- **Clippy:** `cargo clippy --all-targets --locked -- -D warnings`. **The `pedantic` group is not enabled wholesale**: it has intentional false positives, so lints are cherry-picked [S]. Every lint name below compiles on 1.97 [✓]:

```toml
[workspace.lints.rust]
unsafe_code = "deny"              # deny (not forbid): a crate that truly needs it uses a local
                                  # #[expect(unsafe_code, reason = "...")]; forbid can't be lifted [✓]
missing_docs = "warn"             # see per-root exemption below
unreachable_pub = "warn"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
unwrap_used = "warn"
expect_used = "warn"
panic = "warn"
todo = "warn"
dbg_macro = "warn"
print_stdout = "warn"
cast_possible_truncation = "warn"
cast_sign_loss = "warn"
float_cmp = "warn"
needless_pass_by_value = "warn"
redundant_closure_for_method_calls = "warn"
semicolon_if_nothing_returned = "warn"
```

- **`missing_docs` on test, bench and bin roots:** it fires on `tests/*.rs`, `benches/*.rs` and `main.rs` crate roots, which would fail `-D warnings` [✓]. Each such root starts with `#![allow(missing_docs)]`, and a lint-check script enforces that only those roots carry it.
- **No per-crate lint overrides** under `workspace = true`: Cargo rejects them [✓]. Exceptions are local `#[expect(lint, reason = "…")]` attributes, which fail when the lint stops firing [✓].
- **One root `clippy.toml`.** A crate-local `clippy.toml` *replaces* the root one [✓], so there is only one file. Its contents:

```toml
allow-unwrap-in-tests = true      # unwrap/expect/panic lints are NOT test-exempt by default [✓]
allow-expect-in-tests = true
allow-panic-in-tests = true
disallowed-methods = [            # workspace-wide: determinism + purity [✓ format verified]
  # f32 and f64 variants of each:
  { path = "f64::sin", reason = "use libm" }, # … cos tan asin acos atan atan2 sin_cos exp exp2 exp_m1
                                              # ln log log2 log10 ln_1p powf powi cbrt hypot sinh cosh tanh
  { path = "std::time::Instant::now", reason = "core is pure; inject time" },
  { path = "std::time::SystemTime::now", reason = "core is pure" },
  { path = "std::env::var", reason = "core is pure" },
]
disallowed-types = [ { path = "std::collections::HashMap", reason = "iteration order; use BTreeMap or IndexMap" } ]
```

  - The full list (both float widths, all listed functions, **including `powi`**, whose precision is unspecified) is generated by a script and checked in.
  - `ll-app` and `ll-io` legitimately read time and files; they use the `#[expect]` escape hatch locally at the IO boundary.
  - Filesystem bans are enforced by architecture (no `std::fs` imports in `ll-model`/`core`/`gen`, checked by a CI grep) rather than lint noise.
- **Size limits (soft):**
  - files ≈ 1000 lines
  - functions ≈ 80 lines
  - beyond that, split or justify in review [D]
- **Naming:** Rust API Guidelines; units in names where no newtype applies; domain terms from `GLOSSARY.md` [S][D].

## 4. Types and invariants
- **Coordinates:**
  - **storage is `i32` µm** (i_overlay's integer API, ±2³⁰ range)
  - **arithmetic is `i64`** (areas, cross products), and `i128` for products of products (PLAN §6.1)
  - one `IntPoint { x: i32, y: i32 }` type
- **Unit newtypes with private fields** (unforgeable):
  - `Um(i32)` with `Um::new_checked(i64) -> Result<Um, RangeError>`
  - `Mm(f64)` is used only at UI and profile edges, with `Mm::to_um() -> Result<Um, _>` (rejects NaN, normalises −0)
  - operations implemented only where meaningful [S][D]
- **Identity newtypes** (private fields): `LayerIndex`, `SheetId`, `PartId`, `MaterialId`, `ElementId`. **Element ids are stable paths** (e.g. `band:3/motif:petal/inst:7`), never vector indices, so seeds and caches survive reordering [D].
- **Parse, don't validate:** constructors return `Result` and the type guarantees the invariant (`Polygon` closed and oriented, `Rgba`, `Seed`, `Clearance`, `Thickness`) [D].
- **Enums over bools** (`Fab`, `Join`, `Severity`). **No `#[non_exhaustive]` inside the workspace**: it forces wildcard arms and kills the exhaustiveness checking we want, e.g. for `IssueCode` [D].
- **Shared immutable data:** `Arc<[T]>`/`Arc<Struct>`, with no deep clones in hot paths [D].

## 5. Errors versus issues
- **Errors** (the operation couldn't run):
  - `thiserror` enums per crate, with context
  - `anyhow` only in `ll-app`/`ll-cli`; libraries never expose `anyhow` [S]
- **Issues** (the operation ran and found a design problem) are data:

  ```rust
  pub struct Issue {
      pub id: IssueId,            // stable: hash(code, part, quantised location, input key) → persisted acks
      pub severity: Severity,     // Hard | Advisory | Info
      pub code: IssueCode,        // exhaustive enum
      pub part: Option<PartId>,
      pub location: Option<IntRect>,
      pub params: IssueParams,    // structured values: measured 1.40 mm, required 2.00 mm, …
      pub fix: Option<FixAction>,
  }
  ```

  - Text is rendered from `(code, params)` through one message table (localisable later).
  - **Advisory acknowledgements** are stored by `IssueId` in the project file. An ack becomes invalid when its `IssueId` changes, i.e. when its inputs change [D].
- **No panics** on paths reachable from user input. Property tests and fuzzing hunt them; workers also catch them (§6.4).

## 6. Pipeline, caching and concurrency
### 6.1 Stage graph with Merkle keys (round 14: cheaper and stricter)
- Each stage is a pure `fn(&Inputs) -> Output`. Its key is:

  ```
  key = blake3::keyed_hash( STAGE_ID ‖ STAGE_VERSION ‖ upstream_keys… ‖ canonical(local_params) )
  ```

- **Upstream geometry is never re-hashed**: only its key is used, so an edit re-hashes a few bytes, not megabytes [D].
- **`STAGE_VERSION` is a manually bumped constant per stage.** A test fails when a stage's golden outputs change without a bump. This prevents stale caches in dev builds, where the crate version doesn't change [D].
- **Canonical encoding:**
  - a hand-written `CanonicalHash::hash_into(&mut blake3::Hasher)` trait (or postcard with a fixed schema)
  - fields in declared order; collections as `BTreeMap`/sorted `Vec`
  - lengths and strings length-prefixed; `usize` written as `u64` (wasm32 differs)
  - **floats hashed as the quantised value the stage actually uses** (e.g. µm i32), so two slider positions that quantise equally hit the cache; NaN rejected and −0 normalised at parse
- **Profiles enter keys by content hash**, not by id [D].
- **Cache:**
  - **byte-weighted** LRU (e.g. `quick_cache` with a weighter; default budget 512 MB, configurable)
  - **single-flight**: concurrent requests for the same key share one computation [D]

### 6.2 Threads and pools
- **Two rayon `ThreadPool`s:**
  - **interactive**: preview, cheap validation; about ¾ of the cores
  - **background**: export validation, NFP nesting, thumbnails; low priority by size

  Rayon has no priorities, so separate pools stop exports starving the UI [D].
- **No async runtime in the core.** Networking (catalogue refresh, OSM) runs on its own thread in `ll-io`. rayon is never called from an async executor thread, and vice versa [S].
- The executor sits behind a small `Executor` trait, so a future WASM build (wasm-bindgen-rayon; no blocking main thread) can swap it [D].

### 6.3 UI ↔ coordinator protocol
- **Flow:**
  - the UI sends `Command`s over an **unbounded** channel
  - the **coordinator thread** coalesces them per generation, applies them to the model (undo, §6.5) and schedules stages
  - results come back as `Update`s on a **latest-wins** channel
- **The UI only uses `try_recv`**, never blocking. It calls `ctx.request_repaint()` when an update arrives (UI_DESIGN §8) [D].
- **Cancellation:**
  - a shared `AtomicU64` generation; workers check it between units
  - `par_iter().try_for_each` short-circuits on cancel
  - i_overlay calls are short units [D]
- **Deadlock rules:**
  - never block on a channel or lock inside a rayon task
  - never hold a lock across a `par_iter`
  - the coordinator owns the model, and workers get immutable `Arc` snapshots [D]

### 6.4 Panics and recovery
- **`panic = "unwind"` in all profiles** (never abort).
- **Panic handling:**
  - every job is wrapped in `catch_unwind`, which turns a panic into an `Update::Failed { stage, message }` shown as an error toast
  - the coordinator stays alive and the app keeps running [D]
- **Autosave:** periodic snapshots (every ~60 s and on idle) to a recovery file, written atomically (temp + rename) [D].
- **The panic hook only flushes the log and sets a recovery flag.** No IO on the model inside the hook, since it could deadlock on locks [D].
- The next start offers "Restore unsaved work from 14:02?".

### 6.5 Undo model
- **Command pattern:** every model edit is a `Command` with `apply`/`revert`, stored in a bounded history (default 200).
- Continuous drags **coalesce** into one entry on pointer release.
- Project-level, not widget-level. egui's snapshot `Undoer` (which now has redo) is only for transient widget state [S][D].

### 6.6 Project file versioning
- The file is a **versioned envelope** `{format_version, app_version, model, sidecar refs}`.
- A **migration chain** `v1→v2→…` lives in `ll-io`, one function per step, each tested against **committed old-file fixtures**.
- Unknown newer versions open read-only with a warning [D].

## 7. Performance engineering
### 7.1 Measure (round 14: gates vs budgets separated)
- **Regression gates (CI, Linux only):**
  - **gungraun** (the renamed iai-callgrind) gives instruction counts, stable on noisy runners
  - it fails on > 10% regression against a stored baseline for hot kernels: offset, noding, classify, nesting, triangulation
  - it needs Valgrind, so **Linux runners only** [✓]
- **Budget checks (wall-clock):**
  - **criterion** benchmarks (divan unmaintained since 2025-04 [✓]) on a **fixed reference machine** (self-hosted runner or the release checklist)
  - budgets: interactive validation < 300 ms per layer; export ≤ 3 s per layer; Voronoi 20k cells < 0.5 s per layer
  - hosted runners are too noisy for millisecond budgets [D]
- **Manual acceptance:** 30+ fps preview on an integrated GPU, which CI can't test [D].
- **Profiling:**
  - puffin scopes behind the `profiling` feature, with the puffin_egui window in debug; investigate spans over 1–2 ms [S]
  - `cargo flamegraph`/`perf`
  - DHAT/heaptrack for allocations [S]
  - `cargo build --timings` for compile-time work [S]

### 7.2 Fast by default
- **Allocation discipline:**
  - reuse buffers (`clear()`, not new)
  - `SmallVec` **1.x** (latest stable 1.16.6; 2.0 is beta [✓])
  - **reuse i_overlay buffers per worker** (`thread_local` overlay/outline instances) [V: confirm the API supports reuse]
  - bumpalo only where *our* temporaries dominate; it doesn't help when the hot code allocates std `Vec`s internally [D]
- **Data layout:** contiguous `Vec<IntPoint>`; flat slice loops; structure-of-arrays where a pass touches one field [S][D].
- **Spatial queries:** rstar R*-tree for nearest-neighbour and range queries (bridges, spokes, glue coverage, nesting candidates); a uniform grid + summed-area table for density [S].
- **Algorithms before micro-optimisation:** per-face inset (17× faster than a stroke union in round 4); suspect-zone tiling; analytic answers first [D].
- **Parallelism:** outermost independent loop only; tasks ≥ ~50 µs; no nested `par_iter` without a benchmark [D].
- **egui canvas:**
  - geometry is triangulated once per result and stored as **`Shape::Mesh(Arc<Mesh>)`**, so it isn't copied each frame
  - above ~100k vertices it switches to a **wgpu `PaintCallback` with persistent GPU buffers** and a transform uniform, so it isn't re-uploaded each frame (PLAN §9.0) [D]

### 7.3 Build profiles [✓ parse and build]

```toml
[profile.dev]
opt-level = 1
panic = "unwind"
[profile.dev.package."*"]
opt-level = 3                    # deps (i_overlay, rstar, egui) fast in dev [✓]
[profile.release]
lto = "thin"
codegen-units = 16
panic = "unwind"
[profile.dist]                   # shipped exe
inherits = "release"             # [✓]
lto = "fat"
codegen-units = 1
strip = true
```

- PGO (≈ 10–20% on CPU-bound work [S]) is an optional later step on `dist`, trained on the benchmark corpus.
- No `target-cpu=native` in shipped builds.

### 7.4 Compile times
- Linux defaults to LLD (Rust ≥ 1.90) [S]; mold optional (no gain in one benchmark [S]).
- **sccache** in CI (≈ 612 s → 149 s warm in one report) with `CARGO_INCREMENTAL=0` [S].
- Few proc-macros; heavy crates behind features; `cargo machete` for unused dependencies [D].

## 8. Determinism rules (complete list)
1. `libm` only for transcendental functions (the disallowed-methods list, §3, includes `powi`) [✓].
2. **No parallel float reductions.** Any `sum`/`reduce` over floats is sequential in index order. Results must not depend on rayon chunking or core count, and a property test runs with 1 and N threads and compares [D].
3. Collect parallel results **in index order**, never completion order.
4. `rand_core` raw u64 only. Seeds = **`blake3::derive_key("ll-studio seed v1", seed_le ‖ len(path) ‖ path)`**, using stable element paths (§4) [D].
5. `BTreeMap`/sorted `Vec` wherever order reaches output (HashMap banned, §3).
6. **SVG coordinates are written from integers** (µm → mm with exact decimal formatting of an integer), never through float formatting [D].
7. **Dependencies can't be linted**: usvg and kurbo use std trig and i_overlay's *float* outline code uses `powi` [✓]. So the core uses only i_overlay's **integer** API (whose arc code uses integer CORDIC [✓]). Imported SVG is quantised to µm and **canonicalised** before it reaches the core, and import determinism across OSes is a documented [V] item.
8. `Cargo.lock` committed, `--locked` builds; i_overlay upgrades regenerate goldens.
9. CI compares output hashes between Windows and Linux (§12).

## 9. Testing strategy
| Layer | Tool | Notes |
|---|---|---|
| Unit | `#[test]` | pure functions, formulas, unit conversions |
| **Property** | **proptest** | generates **(seed, params)**, not raw geometry, so shrinking stays meaningful; invariants: connected sheet, walls/gaps, determinism, 1-vs-N threads, no panics. **Commit `proptest-regressions/`** |
| **Golden** | **insta** for **small fixtures** | large outputs are gated by **hash + metrics** (area, part count, min wall), not full-SVG snapshots, which churn |
| Degenerate corpus | fixtures + proptest | PLAN §3.1a |
| Migrations | fixtures | every old project-file version opens and upgrades |
| Fuzz | cargo-fuzz | **nightly, Linux only**: SVG import, parsers, arrangement |
| UI | **egui_kittest** | AccessKit role/name queries on every OS; **screenshot tests Linux/llvmpipe only, with tolerance** [S] |
| Perf | gungraun (gates) / criterion (budgets) | §7.1 |
| Feature matrix | `cargo hack check --each-feature` | |

- **Runner:** **cargo-nextest** with a **PR profile budget of ≈ 5 min**; heavy property and corpus runs go in a **nightly** profile [S][D].
- **Ownership:** tests live beside code (`mod tests`), integration tests per crate, shared fixtures under `/fixtures` (each with a README naming its source/owner and how to regenerate it).

## 10. Logging and diagnostics
- `tracing` spans per stage (stage, key prefix, duration, layer).
- `tracing-subscriber` writes a rolling file in the app data directory.
- Panic hook = flush the log + set the recovery flag (§6.4).
- `--diag` dumps versions, profiles and the last report for bug reports.

## 11. Documentation and decisions
- rustdoc on public items (what, invariants, units, errors); module docs explain the why.
- **ADRs** in `docs/adr/` (one page each). The first batch:
  - ll-model split
  - renderer choice
  - i_overlay pinning
  - no salsa
  - Merkle keys
  - two pools
- `docs/GLOSSARY.md`; `CHANGELOG.md`; `CONTRIBUTING.md` (setup, `just` recipes, PR checklist).

## 12. CI and review
**CI jobs:**

| OS | Steps |
|---|---|
| **Linux** | fmt · clippy · nextest (PR profile) · `cargo deny check` (licences, advisories, **bans and sources**) · `cargo about` · `cargo hack --each-feature` · gungraun gate · fuzz smoke (nightly job) · kittest screenshots |
| **Windows** | build `--locked` · clippy · nextest · export of the hash corpus |
| **Compare** | downloads both artifacts and diffs the output hashes (determinism) |

**Supply chain:**
- `cargo deny` bans known-problem crates and pins allowed registries and sources
- new dependencies need a PR note (why, licence, unsafe surface)
- `cargo vet` is optional later

sccache throughout.

**PR checklist:**
- [ ] Core stays pure (no IO, time, env, HashMap order)?
- [ ] New invariant → type or property test?
- [ ] New user-visible problem → `IssueCode` + params + message (+ fix)?
- [ ] Stage behaviour changed → `STAGE_VERSION` bumped and goldens updated?
- [ ] Hot path → benchmark numbers in the PR?
- [ ] Project model changed → migration + fixture?
- [ ] Public items documented; ADR if architectural?

## 13. Versions checked (crates.io)
| Crate | Version | Licence | Note |
|---|---|---|---|
| egui / eframe / egui_kittest | 0.37.0 | MIT/Apache | MSRV 1.95 [✓] |
| egui_tiles | 0.18.0 | MIT/Apache | egui 0.37 |
| egui_dock | 0.22.0 | MIT | |
| egui-snarl | 0.12.0 | MIT/Apache | M3b node graph |
| egui-phosphor | 0.14.0 | MIT/Apache | confirm egui 0.37 compatibility [V] |
| puffin / puffin_egui | 0.20 / 0.30 | MIT/Apache | |
| tracing / tracing-subscriber | 0.1.44 / 0.3.23 | MIT | |
| thiserror / anyhow | 2.0.21 / 1.0.104 | MIT/Apache | |
| rstar | 0.14.0 | MIT/Apache | |
| smallvec | **1.16.6** | MIT/Apache | 2.0 still beta [✓] |
| quick_cache | latest [V] | MIT | weighted LRU |
| criterion | 0.8.2 | MIT/Apache | budgets |
| **gungraun** | **0.20.0** | [V] | renamed iai-callgrind (last 0.16.1, 2025-07) [✓]; Linux/Valgrind only |
| insta / proptest | 1.49.0 / 1.12.0 | Apache / MIT-Apache | |
| blake3 | 1.8.7 | CC0/Apache | `keyed_hash`, `derive_key` |
| serde / ron | 1.0.229 / 0.12.3 | MIT/Apache | |
| cargo-nextest / cargo-hack / cargo-deny | current | MIT/Apache | |

## Sources
- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- [Cargo — lints table](https://doc.rust-lang.org/cargo/reference/lints.html)
- [Clippy book](https://doc.rust-lang.org/clippy/)
- [Clippy lint list](https://rust-lang.github.io/rust-clippy/stable/index.html)
- [Corgea — Rust best practices 2026](https://corgea.com/learn/rust-security-best-practices)
- [Reintech — Cargo workspace best practices](https://reintech.io/blog/cargo-workspace-best-practices-large-rust-projects)
- [Leapcell — large project organisation](https://leapcell.medium.com/mastering-large-project-organization-in-rust-a21d62fb1e8e)
- [OneHorizon — modern Rust best practices 2026](https://onehorizon.ai/blog/modern-rust-best-practices-in-2026-beyond-the-borrow-checker)
- [DEV — taming Rust compile times 2026](https://dev.to/eme_gug_0821b41b948be6516/taming-rust-compile-times-in-2026-a-practical-playbook-with-cargo-timings-cranelift-mold-and-3fgl)
- [corrode — faster compile times](https://corrode.dev/blog/tips-for-faster-rust-compile-times/)
- [Kunal Ganglani — sccache + mold](https://www.kunalganglani.com/blog/reduce-rust-compile-time)
- [State of Rust CI 2026](https://latchkey.dev/learn/reports/state-of-rust-ci-2026)
- [1337skills — sccache, mold, nextest](https://1337skills.com/blog/2026-08-20-fast-build-toolchain-2026-sccache-mold-nextest/)
- [OneUptime — profiling Rust](https://oneuptime.com/blog/post/2026-02-03-rust-profiling/view)
- [Reintech — Rust performance guide 2026](https://reintech.io/blog/rust-performance-optimization-complete-guide-2026)
- [rajpoot.dev — Rust performance 2026](https://blog.rajpoot.dev/posts/rust/rust-performance-2026/)
- [Effective Rust — newtype pattern](https://lurklurk.org/effective-rust/newtype.html)
- [Rust by Example — new types](https://doc.rust-lang.org/rust-by-example/generics/new%5Ftypes.html)
- [Salsa](https://docs.rs/crate/salsa/latest)
- [rustc dev guide — Salsa](https://rustc-dev-guide.rust-lang.org/salsa.html)
- [rstar](https://docs.rs/crate/rstar/latest)
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui Undoer](https://doc.servo.org/egui/util/undoer/struct.Undoer.html)
- [egui issue — redo in Undoer](https://github.com/emilk/egui/issues/3447)
- [Command pattern for undo/redo](https://www.resumelens.org/blog/design-patterns/command-pattern-for-implementing-undo-redo-functionality-in-ui-apps)
