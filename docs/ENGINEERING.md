# LL Studio — Engineering Guide (code quality, clean implementation, performance)

Status: v1, 2026-11-20. **Top-priority reference for all implementation work.**
`PLAN.md` says *what* to build; this document says *how* to write it. When the
two disagree, raise it and fix one of them, never silently.

Confidence tags follow `RESEARCH.md`:
- **[S]** sourced (links at the end)
- **[D]** our own engineering decision
- **[V]** to verify in a spike

---

## 1. Principles (the short version)
1. **A pure, deterministic core.**
   - Geometry, patterns, DFM and export are pure functions: `(params, seed, profiles) → geometry/report`.
   - No IO, no globals, no clocks, no `Math.random`-style RNG.
   - The UI and CLI are thin shells around it [D].
2. **One representation per concept.**
   - Integer µm polygons for geometry.
   - One profile schema for each profile kind.
   - One issue type for DFM findings.
   - No parallel "almost the same" structs [D].
3. **Invariants are encoded in types and checked by tests,** not documented and hoped for (§4, §9) [D].
4. **Boring code wins.**
   - Plain structs and enums, functions over traits, generics only where they remove real duplication.
   - Macros only for boilerplate the compiler can't express [D].
5. **Measure before optimising; optimise the measured hot path.**
   - Every budget in PLAN §6.3 / §9.1 has a benchmark (§7) [S].
6. **The UI thread never computes geometry.** All heavy work runs on workers, with cancellation (§6) [D].
7. **Make the right thing the easy thing:**
   - lints, CI gates and templates enforce this guide automatically
   - reviewers then look at design, not style (§12) [D]

## 2. Workspace and crate graph
### 2.1 Rules
- **Split into a crate only when it buys something:**
  - a compiler-enforced boundary (privacy/dependency direction), or
  - compile-time isolation of a heavy dependency (wgpu, audio, 3MF)

  Otherwise, use a module. A crate under ~500 lines with a single dependent is probably a module [S].
- **No "giant common crate"** that everything depends on. Editing it rebuilds the world [S].
- **Shared versions** live in `[workspace.dependencies]`; members use `dep.workspace = true` [S].
- **Shared lints** live in `[workspace.lints]`. Every member must opt in with `[lints] workspace = true`; this is *not* inherited implicitly [S].
- **Dependency direction is one-way:**

  ```
  core  ←  gen  ←  io  ←  app / cli
         ↖ render (preview only)
  ```

  Framework crates (egui/wgpu) never appear below `app`/`render` [S][D].

### 2.2 Phased crate plan (replaces the up-front 15-crate list in PLAN §11)
Start small and split when a boundary proves itself [D]:

| Phase | Crate | Contents | Splits later into |
|---|---|---|---|
| M0–M1 | `ll-core` | integer geometry, arrangement, offsets, classify/clean, validators, units, issue types | `ll-geom`, `ll-dfm` once each is over ~10k lines or has an independent consumer |
| M1–M2 | `ll-gen` | emitters, families, composer, symmetry, construction (rims, spacers, jigs, labels), nesting | `ll-pattern`, `ll-stack` |
| M1–M2 | `ll-io` | profiles schema and loader, SVG writer and linter, project file, assembly sheet, BOM | `ll-profiles`, `ll-export`, `ll-bom`, `ll-import`, `ll-data` |
| M2c | `ll-render` | wgpu preview renderer (isolates the wgpu compile cost) | — |
| M4 | `ll-print` | slab mesher, print catalogue, 3MF writers (isolates the 3MF/zip dependencies) | `ll-mesh`, `ll-export3d` |
| M0+ | `ll-cli`, `ll-app` | thin shells | — |

Each split is recorded as an ADR (§11).

### 2.3 Feature flags
- Heavy optional subsystems sit behind features: `render`, `audio` (M2p), `osm` (M7), `profiling` (puffin).
- The CLI builds without `render`, which keeps headless CI fast [D].
- Features are **additive only**. Never use a feature to change behaviour, since Cargo unifies features across a build [D].

## 3. Code style and lint policy
- **Formatting:** `rustfmt` with default settings; CI runs `cargo fmt --check`. No style debates [D].
- **Clippy:** `cargo clippy --all-targets -- -D warnings` in CI.
- **The `pedantic` group is *not* enabled wholesale.** Clippy's own docs warn it has intentional false positives, and recommend cherry-picking [S]. The workspace lint table:

```toml
[workspace.lints.rust]
unsafe_code = "forbid"            # no unsafe in our crates (deps may use it)
missing_docs = "warn"             # public API only
unreachable_pub = "warn"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
# restriction picks (targeted, not blanket) [S]
unwrap_used = "warn"              # core crates: errors, not panics; allowed in tests
expect_used = "warn"
panic = "warn"
todo = "warn"
dbg_macro = "warn"
print_stdout = "warn"             # libraries log via tracing
# pedantic cherry-picks
cast_possible_truncation = "warn" # i64→i32 coordinate narrowing must be explicit
cast_sign_loss = "warn"
float_cmp = "warn"
needless_pass_by_value = "warn"
redundant_closure_for_method_calls = "warn"
semicolon_if_nothing_returned = "warn"
```

- **`clippy.toml`** can't set lint levels [S]. It is used only for configuration such as **`disallowed-methods`**, which bans `f64::sin/cos/exp/powf` etc. in `ll-core` and `ll-gen` (determinism via `libm`, PLAN §6.1).
- **Lint exceptions** use `#[expect(lint, reason = "...")]`, which fails if the lint stops firing, not a silent `allow` [D].
- **Naming:**
  - Rust API Guidelines conventions
  - units in names where a newtype isn't used (`width_um`)
  - no abbreviations beyond the domain glossary (§11.3) [D]

## 4. Types and invariants
- **Units are newtypes, not comments:**

  ```rust
  #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
  pub struct Um(pub i64);          // integer micrometres: geometry
  #[derive(Copy, Clone, Debug, PartialEq, PartialOrd, Default)]
  pub struct Mm(pub f64);          // UI / profile values only
  ```

  - Conversions are explicit (`Mm::to_um_round()`).
  - Arithmetic is implemented only where it is meaningful (Um + Um, Um × i64).
  - Wrapping makes the meaning unforgeable; the cost is forwarding operations [S]. A full unit library (uom) is overkill for one dimension [D].
- **Identity newtypes:** `LayerIndex`, `SheetId`, `ElementId`, `PartId`, `MaterialId`. They can never be mixed up [D].
- **Parse, don't validate.** Constructors return `Result` and the type then *guarantees* the invariant: `Polygon` (closed, ≥ 3 vertices, oriented), `Rgba`, `Seed`, `Clearance` [D].
- **Enums over booleans and stringly types:** `Fab::{Laser, Print, Buy}`, `Join::{Mechanical, Adhesive, Fused, Interlock}`. Public enums are `#[non_exhaustive]` where they cross crate boundaries [D].
- **Immutable shared data:** large geometry is `Arc<[...]>`, so stages share it without cloning, and caches hold `Arc`s [D].
- **No hidden global state:**
  - everything a stage needs is in its input struct
  - that struct derives `Serialize` + `Hash`-able canonical form (§6)
  - which makes caching and golden tests trivial [D]

## 5. Errors versus issues
Two different things:
- **Errors** (the operation could not run): `thiserror` enums per crate (`GeomError`, `ProfileError`, `ExportError`), with context fields. **`anyhow` only in `ll-app`/`ll-cli`** at the outer boundary. Libraries never expose `anyhow` in public APIs [S].
- **Issues** (the operation ran and found DFM, aesthetic or fit problems) are **data**:
  - `Issue { severity: Hard | Advisory | Info, code: IssueCode, part, location: Option<Rect>, message_key, fix: Option<FixAction> }`
  - Validators return `Vec<Issue>`; they never error for a design problem [D].
- **No panics in library code paths reachable from user input.** Property tests (§9) hunt for them [D].
- **Plain-language text:**
  - user-facing messages live in one table keyed by `IssueCode` (localisable later)
  - developer context goes to `tracing` [D]

## 6. Pipeline, caching and concurrency
- **A stage graph with explicit keys:**
  - Each stage is `fn(&Input) -> Output`.
  - Its cache key is a **blake3 hash of a canonical serialisation of the input**, with f64 written as bits, plus the generator and crate versions (PLAN §11).
  - Outputs are `Arc` and stored in an LRU keyed by `(stage, key)` [D].
- **Why not salsa (for now):**
  - Salsa gives exactly "recompute only what changed", but it is self-described as experimental with frequent breaking changes [S].
  - Our graph is small and fixed: profiles → pattern → layers → construction → validation → export.
  - Hand-written keys are simpler. Salsa gets reconsidered if the graph grows dynamic [D].
- **Granularity:** per layer, per face batch and per tile, so a slider drag recomputes only the affected layers [D].
- **Cancellation:**
  - every job carries a generation number
  - workers check it between units
  - stale results are dropped
  - i_overlay calls are short units (PLAN §11) [D]
- **Threads:**
  - **rayon** for CPU-parallel work: faces, layers, tiles. It manages the pool and chunking automatically [S].
  - No async runtime in the core. If networking appears (catalogue refresh, OSM), it lives in `ll-io` on its own thread. Never mix rayon work into an async executor thread [S].
- **Determinism under parallelism:** results are collected **in index order**, never in completion order. Float reductions sum in a fixed tree order [D].
- **UI ↔ worker protocol:**
  - The UI sends `Command`s (parameter edits, actions) to a coordinator thread.
  - The coordinator schedules stages and posts `Update`s back over a channel.
  - It calls `ctx.request_repaint()` so egui repaints only when something changed (§UI_DESIGN 8) [D].

## 7. Performance engineering
### 7.1 Measure
- **Benchmarks:**
  - **criterion** or **divan** for wall-clock micro and macro benchmarks
  - **iai-callgrind** (instruction counts, stable in CI) for regression gates on hot kernels: offset, noding, classify, nesting [S][D]
- **Profiling:**
  - **puffin** scopes (`profile_function!`/`profile_scope!`) behind the `profiling` feature, with the puffin_egui window in debug builds; target spans over ~1–2 ms per frame [S]
  - `cargo flamegraph`/`perf` for deep dives
  - **DHAT/heaptrack** for allocation counts [S]
- **Build timing:** `cargo build --timings` before any compile-time work [S].
- **Budgets** (from PLAN): interactive validation < 300 ms per layer, export validation ≤ 3 s per layer, 30+ fps preview on an integrated GPU, Voronoi 20k cells < 0.5 s per layer. Every budget has a named benchmark that fails CI when exceeded by > 10% (instruction-count gates) [D].

### 7.2 Write fast code by default
- **Allocation discipline:**
  - reuse buffers across iterations (`clear()` instead of re-`Vec::new()`)
  - `SmallVec` (stable 1.x, not the 2.0 beta) for tiny per-face lists
  - **bumpalo arenas** for per-stage temporaries that die together (noding, triangulation scratch)
  - no `clone()` of polygon data in hot paths; pass `&[Point]` slices [S][D]
- **Data layout:**
  - contiguous `Vec<[i32; 2]>` point arrays
  - hot loops iterate flat slices
  - structure-of-arrays where a pass touches one field only (e.g. per-vertex flags) [S][D]
- **Spatial queries:**
  - **rstar** R*-tree for nearest-neighbour and range queries (bridge/spoke placement, glue coverage radius, nesting candidates)
  - benchmarked at ≈ 1.6 µs nearest-neighbour and ≈ 180 ns point lookup on 100k items [S]
  - a uniform grid + summed-area table for density (PLAN §6.3)
- **Algorithmic wins before micro-optimisations:**
  - per-face inset beats a global stroke-union by 17× (round-4 benchmark)
  - suspect-zone tiling beats whole-layer opening
  - try analytic answers first [D]
- **Parallelism:**
  - parallelise the outermost independent loop only; no nested `par_iter` inside `par_iter` without measuring
  - keep tasks ≥ ~50 µs so scheduling overhead stays negligible [D]

### 7.3 Build profiles

```toml
[profile.dev]
opt-level = 1                    # our crates: debuggable but not glacial
[profile.dev.package."*"]
opt-level = 3                    # dependencies (i_overlay, rstar, egui) at full speed in dev
[profile.release]
lto = "thin"                     # good speed/compile-time balance [S]
codegen-units = 16
[profile.dist]                   # shipped Windows exe
inherits = "release"
lto = "fat"
codegen-units = 1                # max optimisation for releases [S]
strip = true
```

- PGO (reported ≈ 10–20% for CPU-bound work [S]) is an optional later step on the dist profile, trained on the benchmark corpus.
- No `target-cpu=native` in shipped builds (portability) [D].

### 7.4 Compile times
- Linux already defaults to LLD (Rust ≥ 1.90) [S]; mold is optional and benchmarked per machine (one 2026 benchmark found no gain) [S].
- **sccache in CI** is the bigger win (≈ 612 s → 149 s warm in one report). Set `CARGO_INCREMENTAL=0` in CI [S].
- Keep proc-macro dependencies few (serde derive is fine).
- Feature-gate heavy crates (§2.3).
- Run `cargo machete` to drop unused dependencies [D].

## 8. Determinism (summary of PLAN §6.1, as coding rules)
- `libm` only for transcendental functions in `ll-core` and `ll-gen`; enforced by clippy `disallowed-methods`.
- `rand_core` raw u64 values only, converted to floats by us. Seeds = `blake3(seed ‖ element path)`.
- `BTreeMap`/sorted `Vec` wherever iteration order reaches output. No `HashMap` iteration in outputs.
- i_overlay pinned with `=`; upgrades regenerate goldens.
- CI compares output hashes between Windows and Linux.

## 9. Testing strategy
| Layer | Tool | What it proves |
|---|---|---|
| Unit | `#[test]` | small pure functions: unit conversions, kerf maths, formulas |
| **Property** | **proptest** | invariants over random seeds and parameters: connected sheet, wall ≥ w_e, gap ≥ g_e, nesting fits, determinism (same input gives the same bytes), no panics |
| **Golden / snapshot** | **insta** | SVG and report snapshots (review diffs with `cargo insta review`), plus symmetric-difference area for geometry, so tiny float-formatting changes don't spam |
| Degenerate corpus | proptest + fixtures | Flower-of-Life degeneracies, tangencies, 12-way vertices (PLAN §3.1a) |
| Fuzz | cargo-fuzz | SVG import, 3MF/profile parsers, arrangement builder |
| UI | **egui_kittest** | query widgets by AccessKit role and name (the same tree screen readers use) [S]; screenshot tests per theme |
| Perf | iai-callgrind / criterion | budgets (§7.1) |
| Cross-OS | CI matrix | identical output hashes on Windows and Linux |

**cargo-nextest** is the test runner (faster, per-test isolation) [S]. Tests live next to the code (`mod tests`); integration tests per crate under `tests/`; shared fixtures in `/fixtures`.

## 10. Logging and diagnostics
- `tracing` spans around stages, with fields: stage, key-hash prefix, duration, layer.
- `tracing-subscriber` writes to a rolling log file in the app data directory.
- A **panic hook** writes the log tail plus an **autosave of the project** before exit, and the next start offers recovery.
- A `--diag` CLI flag dumps profiles, versions and the last report for bug reports.

## 11. Documentation and decisions
- **rustdoc** on every public item: what it does, invariants, units, errors. Module docs explain the "why".
- **ADRs** (`docs/adr/NNNN-title.md`, one page each: context, decision, consequences) for every significant decision: crate splits, renderer choice, i_overlay pinning, no-salsa. The REVIEW_LOG findings become the backlog that seeds them.
- **Glossary** (`docs/GLOSSARY.md`): w_e, g_e, kerf_eff, reveal, suspect zone, face filter, C0–C4 and so on, so names in code match the plan.
- `CHANGELOG.md` (Keep a Changelog), `CONTRIBUTING.md` (setup, `just` recipes, PR checklist).

## 12. CI pipeline and review checklist
**CI (GitHub Actions, Windows + Linux):**
1. `cargo fmt --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo nextest run`
4. `cargo deny check` (licences, advisories, bans, sources) + `cargo about` notices
5. MSRV build (Rust 1.95, which egui 0.37 requires)
6. instruction-count bench gate
7. cross-OS output hash compare
8. golden/insta check

sccache throughout.

**PR checklist:**
- [ ] Pure core untouched by IO and UI concerns?
- [ ] New invariant → type or property test?
- [ ] New user-visible problem → `IssueCode` with plain-language text and, where possible, a fix action?
- [ ] Hot path touched → benchmark run and numbers in the PR?
- [ ] Determinism rules (§8) respected?
- [ ] Public API documented; ADR if architectural?

## 13. Versions checked (crates.io, 2026-11-20)
| Crate | Version | Licence | Note |
|---|---|---|---|
| egui / eframe / egui_kittest | 0.37.0 | MIT/Apache | MSRV 1.95 |
| egui_tiles | 0.18.0 | MIT/Apache | egui 0.37 compatible (Rerun) |
| egui_dock | 0.22.0 | MIT | |
| egui-snarl | 0.12.0 | MIT/Apache | node graph (SDF shader graph, M3b) |
| egui-phosphor | 0.14.0 | MIT/Apache | icons |
| re_ui | 0.40 | MIT/Apache + OFL + Bitstream-Vera | design-token reference (not a dependency) |
| puffin / puffin_egui | 0.20 / 0.30 | MIT/Apache | profiling |
| tracing / tracing-subscriber | 0.1.44 / 0.3.23 | MIT | |
| thiserror / anyhow | 2.0.21 / 1.0.104 | MIT/Apache | |
| rstar | 0.14.0 | MIT/Apache | |
| bumpalo | 3.20.4 | MIT/Apache | |
| smallvec | use 1.x | MIT/Apache | 2.0 is beta |
| criterion / divan | 0.8.2 / 0.1.21 | MIT/Apache | |
| insta / proptest | 1.49.0 / 1.12.0 | Apache / MIT-Apache | |
| blake3 | 1.8.7 | CC0/Apache | |
| serde / ron | 1.0.229 / 0.12.3 | MIT/Apache | RON for design tokens and profiles |
| cargo-nextest | 0.9.152 | MIT/Apache | |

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
- [markaicode — runtime tuning](https://markaicode.com/rust-performance-tuning/)
- [Effective Rust — newtype pattern](https://lurklurk.org/effective-rust/newtype.html)
- [Rust by Example — new types](https://doc.rust-lang.org/rust-by-example/generics/new%5Ftypes.html)
- [Salsa (docs.rs)](https://docs.rs/crate/salsa/latest)
- [rustc dev guide — how Salsa works](https://rustc-dev-guide.rust-lang.org/salsa.html)
- [rstar](https://docs.rs/crate/rstar/latest)
- [packed_spatial_index — performance notes](https://docs.rs/crate/packed_spatial_index/0.24.0/source/docs/performance.md)
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui Undoer](https://doc.servo.org/egui/util/undoer/struct.Undoer.html)
- [egui issue — redo in Undoer](https://github.com/emilk/egui/issues/3447)
- [egui-rad-builder — undo/redo PR](https://github.com/timschmidt/egui-rad-builder/pull/19)
- [Command pattern for undo/redo](https://www.resumelens.org/blog/design-patterns/command-pattern-for-implementing-undo-redo-functionality-in-ui-apps)
