# LL Studio — Architecture (runtime design, module map, data flow)

Status: **v2, 2026-11-21**, revised after review round 16:
- architecture review: stage order, written-geometry validation, LOD keys, cache ownership, version axes, document split, supervisor;
- cross-document audit;
- UX review: ViewModel fields.

This is the concrete design that `ENGINEERING.md` (rules) and `PLAN.md` (features) point to. Decisions are recorded as ADRs in `docs/adr/`. **Guiding priority (owner, round 16): accuracy over speed.** Where the two conflict, the design recomputes rather than reuses.

Tags:
- **[✓]** verified by a round-15 prototype on Rust 1.97 / egui 0.37
- **[D]** decision
- **[V]** verify

---

## 1. Crate graph (final for M0–M2; ADR-0001)
```
                     ┌──────────┐
                     │ ll-model │  pure data: project model, profiles, issues, edits, units, ids, canonical encoding
                     └────┬─────┘
          ┌───────────────┼──────────────────┐
     ┌────▼────┐                         ┌───▼──────┐
     │ ll-core │                         │ ll-export│  pure byte producers: SVG write + lint, adapters,
     └──┬───┬──┘                         └───┬──────┘  assembly sheet, BOM, built-in profile assets (include_str!)
   ┌────▼─┐ ┌▼──────┐                        │         (depends on ll-model + ll-core)
   │ll-gen│ │ll-mesh│                        │
   └──┬───┘ └┬────┬┘                         │
      │      │  ┌─▼──────┐                   │
      │      │  │ll-print│ (M4)              │
      │      │  └─┬──────┘                   │
   ┌──▼──────▼────▼──────────────────────────▼──┐
   │                 ll-engine                   │ stage graph, keys, cache, executor, coordinator (UI-agnostic)
   └──┬───────────────────────┬─────────────────┘
 ┌────▼───┐  ┌────────┐  ┌────▼───┐   ┌──────────┐
 │ ll-cli │─▶│ ll-io  │◀─│ ll-app │──▶│ ll-render│ (wgpu: canvas callback + 3D; depends on ll-mesh)
 └────────┘  └────────┘  └────────┘   └──────────┘
```

| Crate | Purity | Responsibilities |
|---|---|---|
| `ll-model` | pure | project/piece/layer/band types, all 7 profile schemas, `Issue*`, `Edit` (+ pure `apply`), units, ids, estimates (structs filled by others), **canonical encoding** (`canon.rs`, with test vectors) |
| `ll-core` | pure | int geometry, arrangement (snap rounding, faces), offsets, composition C0–C4, classify/clean, refit/simplify/snap, validators, quantisation |
| `ll-mesh` | pure, **wgpu-free** | triangulation (i_triangle, **from M1** for the canvas), extrusion (M2c), slab mesher + bed splitting (M4). Used by render *and* print |
| `ll-gen` | pure | emitters, families, composer, symmetry, construction (rims, spokes, jigs, labels), nesting |
| `ll-export` | pure (produces bytes) | SVG writer + linter, laser-software adapters, assembly sheet (HTML), BOM aggregation, **built-in profiles embedded with `include_str!`** |
| `ll-print` | pure (produces bytes) | print catalogue, print DFM, 3MF/STL/GLB bytes (M4) |
| `ll-engine` | threads, **no fs/env/clock** (time arrives as `Tick` intents) | stage graph, keys, cache, executor (pools injected by the shell), coordinator, undo ring, autosave *trigger* |
| `ll-io` | IO | project file read/write + migrations, recovery sidecar, per-user cache directory, user profile directory, catalogue reader (Bambu/Orca), coupon write-back, atomic writes |
| `ll-render` | GPU | canvas `PaintCallback` (persistent buffers), offscreen 3D. No fs, env or clock |
| `ll-cli` / `ll-app` | shells | CLI commands / egui UI (ViewModel → Intents/Edits); they build the thread pools and own the clock |

- **IO rule:** only `ll-io`, `ll-app` and `ll-cli` touch the filesystem, environment, processes, network or wall clock. Enforced by clippy `disallowed-methods`/`disallowed-types` on `std::fs`, `std::env`, `std::process`, `std::net` and `SystemTime`/`Instant::now`, with module-level `#[expect]` only in those three crates (ENGINEERING §3). `build.rs` files are exempt.
- **No crate cycles:** `ll-engine` calls `ll-export` for bytes; the IO thread (shell side) writes them. BOM lives in `ll-export` and reads the `ll-model` estimate structs that `ll-gen`/`ll-print` fill.

## 2. Module maps (initial)
```
ll-model/src/  units.rs (Um, Mm, exact decimal parse)  ids.rs (ElementPath, LayerId, PartId, SheetId…)  canon.rs (length-prefixed LE encoding)
               project.rs (Document, Project, Piece, Form, Layer, Band, Source, Assembly)  profiles/{machine,material,stock,led,controller,printer,print_material}.rs
               issue.rs (Issue, IssueCode, Severity, IssueParams, Subject, FixAction)  edit.rs (Edit, apply)  estimate.rs  rng.rs (SplitMix64 + Xoshiro256**)
ll-core/src/   int/{point,polygon,rect,i128_math}.rs  arrange/{snap_round,cluster,halfedge,faces,symbolic}.rs
               offset.rs (i_overlay wrapper; own integer inset fallback, ADR-0003)  compose.rs (C0–C4, hole filter)  finalize.rs (refit, simplify, snap)
               classify.rs  clean.rs  validate/{width_gap,reveal,connectivity,density_sat,glue,corners,fit}.rs  quant.rs
ll-gen/src/    emit/{faces,motifs,bands,iso}.rs  families/{mandala,seed_of_life,vortex,…}.rs  composer/{recipes,operators}.rs
               symmetry.rs  construct/{rim,spokes,bridges,jig,labels,spacers}.rs  nest/{skyline,nfp}.rs
ll-export/     src/{svg/{write,lint}.rs, adapters/{lightburn,k40,per_op,glowforge}.rs, assembly_sheet.rs, bom.rs, builtins.rs}  assets/profiles/*.ron
ll-engine/src/ stages/{mod.rs (StageId, table), profiles,arrange,compose,clean,cover,construct,finalize,reveal,validate_quick,validate_full,glue,nest,export,mesh2d,thumbs}.rs
               key.rs  lod.rs  cache.rs  exec.rs (Executor trait)  cancel.rs  coordinator.rs  document.rs (undo, acks, history)  update.rs  invalidate.rs (derived from the DAG)
ll-io/src/     project_file/{envelope,migrate}.rs  recovery.rs  user_cache.rs  user_profiles.rs  catalogue/{bambu,orca}.rs  atomic.rs
```

## 3. `ll-model` type sketch (versioned from day one; see §10 for the compatibility promise)
```rust
pub struct Document { pub project: Arc<Project>,               // the undoable root
                      pub acks: BTreeMap<IssueId, Ack>,          // NOT undoable: Ctrl+Z never revokes an acknowledgement
                      pub history: History }                     // NOT undoable: shuffle/variation results, starred entries
pub struct History { pub entries: Vec<HistoryEntry>, pub cap: u16 /* 100, starred never evicted */ }
pub struct HistoryEntry { pub piece: Arc<Piece>, pub starred: bool, pub label: HistoryLabel }
pub struct Project { pub format: FormatVersion, pub piece: Arc<Piece>, pub setup: Arc<JobSetup> }
pub struct JobSetup { pub machine: MachineRef, pub stock_by_layer: BTreeMap<LayerId, StockRef>,   // nest key = (StockRef, PaintGroup)
                      pub printer: Option<PrinterRef>, pub laser_software: LaserSoftware }
pub struct Piece { pub form: Form, pub assembly: Assembly, pub outline: Outline,
                   pub layers: Vec<Arc<Layer>>, pub finish: Arc<FinishPlan>, pub seed: Seed }
pub enum Form { ShadowBox, Ornament, LampShade(Arc<ShadeSpec>), Inlay(Arc<InlaySpec>), TileSet(Arc<TileSpec>) }
pub enum Source { Generated, SoundWave(Arc<AudioRef>), StarMap(Arc<StarSpec>), Text(Arc<TextSpec>) } // per pattern (M2p)
pub struct Layer { pub id: LayerId /* stable, not index */, pub role: LayerRole,
                   pub bands: Vec<Arc<Band>>, pub overrides: BTreeMap<ParamKey, ParamValue> }
pub struct ElementPath(SmallVec<[PathSeg; 6]>); // e.g. layer:L7f2/band:B3a1/motif:petal/inst:7
pub struct Issue { pub id: IssueId, pub severity: Severity, pub code: IssueCode,
                   pub subjects: SmallVec<[Subject; 2]>,   // (LayerId, Option<PartId>, ElementPath, Option<IntRect>)
                   pub params: IssueParams, pub fix: Option<FixAction> }
pub enum Severity { Hard /* blocks export */, Advisory /* needs ack */, Info /* shown, no ack */ }
pub struct FixAction { pub id: FixId, pub label: FixLabel, pub edit: Edit, pub base_rev: ModelRev } // rejected if the model moved on
```
- **Paths:** user-addressable things (layers, bands, parts) use **stable ids**. `inst:N` is a **generation ordinal** inside its parent. It is stable because generation is deterministic for a given seed and parameters, and the ordinal is never stored as a user reference.
- **Canonical encoding (`ll-model::canon`):** every hashed field is written as `u32 LE length ‖ bytes`. Integers are LE, f64 values are bits, and maps are sorted (BTreeMap). Test vectors are committed. Stage keys, seeds and `IssueId` all use it, and this section is the **only** place their formulas are defined.
- **Seeds:** `scope_seed = blake3::derive_key("ll-studio seed v1", canon(project_seed_u64, element_path))`, of which the first 8 bytes LE seed **our own RNG** (`ll-model::rng`: SplitMix64 to expand, Xoshiro256** to generate, our own u64 → f64 as `(x >> 11) as f64 * 2⁻⁵³`), with committed test vectors. A re-roll replaces only that scope's stored seed, so sibling scopes keep theirs. The RNG id is part of the engine fingerprint (§10).
- **`IssueId` = `derive_key("ll-studio issue v1", canon(code, sorted subject paths, location quantised to a 1 mm cell, measured value bucket))`.**
  - It is stable across unrelated edits, so acknowledgements survive.
  - It changes when the problem itself changes.
- **Severity mapping** (UI words in GLOSSARY):
  - PLAN "HARD" = `Hard` (UI: **error ✕**).
  - PLAN "ADVISORY" and every "hard warning" (e.g. PLA clips near LEDs, fused PLA/PETG) = `Advisory` (UI: **note to check ⚠**). It is shown with strong styling and needs an ack, but doesn't block.
  - Reports such as faces turned solid by the filter, or re-rolls, = `Info` (UI: **ⓘ**).
  - A failed construction feature is an `Issue::Hard` at that feature. `Err` is reserved for "could not run" [D].

## 4. Stage table (`STAGE_VERSION` starts at 1 per stage)
Order follows PLAN §6.1: generate → node → compose → **clean** → **construct (validated, not cleaned)** → **finalize (refit/simplify/snap)** → **validate the written geometry** → write.
Layer index grows toward the **front**; `i+1` is in front of `i`.

| # | Stage | Unit | Inputs | Output | Pool | Cache | Cancel point |
|---|---|---|---|---|---|---|---|
| S1 | ResolveProfiles | stack | profile content (canon) | `ResolvedSetup` (w_e, g_e, kerf_eff per layer role, neck k/p/L0, rho_max, halo) | inline | ✓ | — |
| S2 | Arrange | layer × band | S1, band params, scope seed, **LOD** | noded arrangement + faces | interactive | **pin** | per band |
| S3 | Compose | layer | S2 of its bands, layer params, LOD | `LayerGeom` (C0–C4) | interactive | **pin** | per step |
| S4 | Clean | layer | S3, S1, LOD | cleaned geometry (suspect zones only) + Info issues | interactive | **pin** | per suspect tile |
| S5 | Cover | layer, **front→back chain** | S5(i+1), S7(i+1), LOD | U_i = U_{i+1} ∪ M_{i+1} | interactive | ✓ | per layer |
| S6 | Construct | layer | S4(i), **S5(i)** (front coverage for spokes and hidden-zone labels), S1, construction params, LOD | rims, spokes, labels, jig, tabs: **validated, never cleaned**; Hard issues at failed features | interactive | ✓ | per feature |
| S7 | Finalize | layer | S6, S1, LOD | **M_i, the written geometry**: biarc/arc refit, simplify, snap (pass-through at coarse LOD) | interactive | **pin** | per contour batch |
| S8 | Reveal/Hidden | layer | S7(i), S5(i) | V_i = M_i \ U_i, Hidden_i | background | ✓ | per tile |
| S9 | ValidateQuick | layer | S7, S1, **analytic reveal per operator** | issues (interactive budget) | interactive | ✗ | per check |
| S10 | ValidateFull | layer × tile | **S1 key ‖ layer role ‖ validator params ‖ halo ‖ tile content hash** of clipped S7/S8 | issues | background | ✓ (tile) | per tile |
| S11 | Glue | layer pair (i, i+1) | S7(i), S7(i+1), S1 | glue zones + issues | background | ✓ | per pair |
| S12 | Nest | stack | all S7, stock, S1 | sheets | background | ✓ | per iteration |
| S13 | Export | stack | S12, S7, **complete S10/S11 issue set**, acks, adapter, app/format/engine versions | file bytes (via `ll-export`) | background | ✗ | per file |
| S14 | Mesh2D | layer | S7 | triangulated canvas mesh (`Arc`) | interactive | **pin** | per layer |
| S15 | Thumbs | item | any | small RGBA | background | ✓ | per item |

- **Acyclic by construction.**
  - S2–S4 of a layer depend only on its own params, profiles, seed and LOD.
  - S5–S8 read only **front** layers' S7 (the chain U_i), so the dependency always points forward. Label placement uses U_i (front coverage), never Hidden_i of its own layer, which would be a cycle.
  - Composer operators are parameterised by layer index only, and never read another layer's geometry.
  - A unit test asserts the stage DAG has no cycle [D].
- **Export gate (S13):**
  - S13 runs only at **Full LOD**, with every S10 tile and S11 pair complete for the current rev, **zero Hard issues** and **every Advisory acked**.
  - Otherwise it returns `ExportBlocked { reasons }`, which the UI turns into the "why" message.
  - It never reads results loaded from disk (§10).
- **Tile reuse:**
  - S10 keys include a **content hash of the clipped tile geometry**. Hashing ~10–100 KB per tile is cheap: blake3 runs at ≈ 0.2 µs per key plus GB/s throughput [✓]. This is the sanctioned exception to "never hash geometry" [D].
  - The key also carries the S1 key, layer role (front layers use kerf_top + 2·char_halo), validator parameters and halo size. **Changing the minimum gap or recalibrating rho_max/neck constants therefore re-validates**, even though the geometry is unchanged.
- **Invalidation is derived, never hand-written:**
  - `invalidate.rs` computes the downstream closure from the stage table.
  - `cargo xtask invalidation-report` prints it for docs and review.
  - A **key-completeness property test** mutates each model field and asserts that at least one stage key changes, unless the field is tagged `#[non_geometric]` (paint colour, labels on screen).
  - Example output for a band re-roll on layer i:
    - S2(band) → S3–S4(i) → S6–S7(i) → S5–S8 of **every layer behind i**, because their U changes → S6–S7 of the layer behind (spokes and labels read U) → S9 for the affected layers
    - S14 for the affected layers
    - S10 tiles and S11 pairs (i−1, i) and (i, i+1) in the background
    - S12 when geometry bounds change

## 5. Threads (ADR-0004)
```
UI thread (egui)  ── Intent/Edit (unbounded) ──▶  Coordinator thread  ──spawn──▶  Interactive pool (N−2, min 2)
      ▲                                              │  owns Document, undo ring,   Background pool (1–2 threads; low priority set by the shell's spawn_handler)
      │  Update (unbounded, tagged)                  │  cache, in-flight map        IO thread (shell: save, autosave, recovery, export write)
      └───────────────── + ctx.request_repaint() ◀───┘                              wgpu work runs in egui's paint callback
```
- **Repaint:** the coordinator holds a **`Notify` handle**. In the app, this is a clone of `egui::Context`, and it calls `request_repaint()` **after every send**. In reactive mode an idle UI never polls on its own [✓].
- **Clock:** the shell sends `Intent::Tick(now)` once a second (and the CLI sends one per command). The coordinator uses it for autosave and debounce; it never reads a clock itself.
- **Pools:** the shell builds both rayon pools and passes them in. The app's background pool uses a `spawn_handler` that lowers thread priority (the `thread-priority` crate, in `ll-app`) [D]. `ll-engine` never calls platform APIs.
- **The UI drains** the update channel with `try_recv` at frame start.
- **Updates are tagged:** `Update { topic: Topic, rev: ModelRev, lod: Lod, applied_edit_seq: u64, payload }`.
  - **State topics** (`LayerMesh(LayerId)`, `Issues(LayerId)`, `Sheets`, `Progress(JobId)`…) keep the newest **`(rev, lod)`** per topic, with `Full > Coarse` at equal rev.
    - A late coarse straggler never replaces a full result.
    - Late stale results (observed arriving out of order: gen 2, 3, 1 [✓]) are discarded.
  - **Events** (`Failed`, `Toast`, `ExportDone`, `ExportBlocked`) are FIFO and never dropped.
- **Revisions:** `ModelRev` is a **strictly increasing u64 assigned to every committed root**, including undo and redo, which commit a new rev whose content equals an old root. Rev numbers are never reused. Every edit is acknowledged with `applied_edit_seq`, including no-ops and coalesced edits, so widgets always release their local value.
- **Cancel tokens per scope** (`Arc<AtomicBool>`), not one global counter:

  | Scope | Token behaviour |
  |---|---|
  | interactive | replaced on each coalesced edit batch |
  | export | per export job; survives slider drags |
  | variations | per batch |
  | thumbnails | per request group |

  - Units poll their token; cancellation latency is about one unit (measured: 8 units still ran after cancel with 4 threads × 2 [✓]).
  - **Level of detail** (`Lod::{Coarse, Full}`):
    - **LOD is an input to every stage key from S2 on**, so coarse results are never cached under a full key.
    - While dragging, the coordinator schedules Coarse: coarser flattening, Finalize as pass-through, no S10.
    - On gesture end it schedules Full.
    - S10, S12 and S13 accept only Full inputs.
    - Coarse entries are never pinned.
- **The coordinator owns the cache; workers never touch it.**
  - The coordinator keeps `in_flight: BTreeMap<Key, Vec<Waiter>>`.
  - It schedules a stage only when all inputs are present (topological order).
  - It passes the inputs to the worker as `Arc`s.
  - It inserts the returned output.
  - There are no locks on the cache, so poisoning can't happen.
  - A single-flight guard inside rayon deadlocked 3/3 runs in round 15 [✓]; this design has no guard.
- **Panics** [✓ behaviour verified]:
  - **Workers:** `catch_unwind` **inside every `pool.spawn` closure**, sending `Update::Failed`. A panic inside `spawn` otherwise aborts the process; inside `install` it propagates. A pool `panic_handler` logs as a backstop.
  - **Coordinator:** each message is handled as `catch_unwind(AssertUnwindSafe(|| handle(&mut state, msg)))`.
    - On panic, `state` rolls back to the **last committed `Document`**, which is kept outside the handler as an `Arc`, and drops the in-flight entries that message created.
    - It also posts a toast: "Something went wrong applying that change. [Report]".
    - After **3 panics in 60 s** the coordinator enters **safe mode**: edits disabled, save and export-of-project allowed, and a banner asks the user to save and restart.

## 6. Model, edits, undo (ADR-0005)
- **The model is immutable `Arc<Project>` with structural sharing** (`Arc` per piece, layer, band, import). An edit builds a new root, sharing untouched subtrees.
- **Undo = a ring of `Arc<Project>` roots** (cap 200).
  - Roots share structure, so the cost is the changed parameters (kilobytes) plus `Arc` bumps.
  - Imported audio/SVG blobs are shared, never copied.
  - **Acks and history live in `Document`, outside the ring.**
- **Intent ≠ Edit:**
  - `Edit` is undoable and changes the project: `SetParam`, `RerollBand`, `ApplyFix`, `SetAssembly`…
  - `Intent` is not undoable: `Export`, `Cancel(Scope)`, `RequestVariations`, `ViewChange`, `Save`, `Ack(IssueId)`, `Star(HistoryId)`, `Tick(now)`, `PreviewFix(IssueId, FixId)`.
  - Both flow UI → coordinator.
- **Fix preview:** `PreviewFix` computes the fix's geometry **at coarse LOD on a scratch root** that is never committed. It returns a ghost overlay (`Update::FixPreview`). If the preview takes > 150 ms, the UI shows a spinner on the button.
- **Gesture coalescing:**
  - each drag carries a `gesture_id`
  - the coordinator merges edits with the same id into one undo entry when the gesture ends (`GestureEnd(gesture_id)`)
  - **a typed value or an arrow-key step commits on `lost_focus`/key-up as its own gesture**
- **Optimistic UI:**
  - the UI keeps `pending: BTreeMap<ParamId, (Value, edit_seq)>`
  - a widget shows the pending value until an update arrives with `applied_edit_seq ≥ edit_seq`
  - the canvas shows the last computed geometry, dimmed while stale
- **Autosave:** every ~60 s (Preference) or on idle, the coordinator hands `(Arc<Document>, rev)` to the IO thread.
  - The IO thread writes **only `project.ron`, `history.ron` and new `sources/` entries** to the per-user **recovery sidecar** (`<recovery dir>/<project id>/`), never the `.llproj` zip and never geometry.
  - Serialising an immutable snapshot is always consistent; no locks.
- **History strip:** shuffle and variation results only. Undo covers every edit. Starred entries are saved in `history.ron`; unstarred ones are session-only (cap 100).

## 7. Cache (ADR-0004)
- **Keys:**

  ```
  stage_key = blake3::keyed_hash(&STAGE_KEYS[stage], canon(ENGINE_FINGERPRINT, lod, [upstream keys…], local params))
  ```

  - `STAGE_KEYS[stage] = blake3::derive_key("ll-studio/<stage>/v<STAGE_VERSION>", b"")`, a 32-byte key per stage version [✓ API].
  - The **length-prefixed** canon framing (§3) keeps keys unambiguous when the number of upstream keys varies (S3, S12).
  - `ENGINE_FINGERPRINT`: §10.
- **Store:** **one byte-weighted cache owned by the coordinator thread**: an unbounded `lru::LruCache<Key, Entry>`, a running byte total, a `pinned: BTreeSet<Key>`, and a pop-until-under-budget loop that skips pinned keys. Neither `lru` nor any other single crate gives both byte weights and pinning, so the policy is our own wrapper (~150 lines with tests) [D].
  - `quick_cache`'s default sharding split a 512 MB budget into ~32 MB shards and **silently refused 40–100 MB entries** [✓], so it is not used.
  - **Weight** = bytes owned by the entry (polygons, meshes).
  - An evicted entry that is still `Arc`-shared elsewhere frees nothing until those references drop, which is why the budget has 2× headroom (§8).
- **Which stages are cached is defined only by the "Cache" column in §4**:
  - **pin**: pinned for the current rev at Full LOD.
  - **✓**: cached unpinned, and evicted first.
  - **✗**: always recomputed.

## 8. Memory budget (targets; measured in M1–M2)
| Item | Estimate |
|---|---|
| Lace layer polygons (20k faces) | ≈ 16 MB per checkpoint output |
| S2 half-edge arrangements (per band, transient + cached) | ≈ 5–20 MB per layer [V: measure in M1] |
| 4 polygon checkpoints (S3, S4, S7 + S2) × 7 layers | ≈ 450–600 MB |
| Canvas meshes (S14), 7 layers | ≈ 60–130 MB CPU (GPU copies separate) |
| S10 tile cache | ≤ 128 MB |
| Thumbnails | ≤ 64 MB |
| Undo ring (200 roots, shared) | < 20 MB, excluding imports |
| **Default cache budget** | **1.5 GB** (Preference; minimum 768 MB, cap 4 GB). That is ≈ 2× the pinned working set, because the current rev's pins and the in-flight rev coexist during a drag. Variations run at coarse LOD and are not cached beyond their thumbnails |

## 9. Canvas rendering (ADR-0002)
- **Normal path from M2a:** layer meshes (S14) uploaded **once** to persistent wgpu buffers through an `egui_wgpu` `CallbackTrait` (`prepare` uploads changed layers; `paint` draws with a transform uniform).
  - Pan and zoom only change the uniform.
  - Plain `Shape::Mesh(Arc<Mesh>)` is copied into the frame output every frame (`append_ref`), and `transform()` clones via `Arc::make_mut`, so it is **only** for small overlays [✓].
- **Overlays** (selection, issue pins, grid, fix-preview ghosts) use egui shapes inside `egui::Scene`/`set_transform_layer` [✓ present in 0.37].
- **OpenGL (glow) backend fallback:** eframe picks the backend at start-up. On wgpu failure the app restarts with glow and draws **coarse-LOD** `egui::Mesh` layers (simplified flattening). 3D is disabled with a message. There is no second 3D renderer.

## 10. Versions, project file, recovery (ADR-0006)
**Three version axes:**

| Axis | Form | Bumped when | Shown in |
|---|---|---|---|
| **App** | SemVer `0.y.z` until 1.0 (tags `vX.Y.Z`) | per release (ENGINEERING §12) | About, `--version`, changelog |
| **Formats** | `project.format: u32`; `profile.format: u32` **per profile kind** | **any** schema change; each bump adds a migration and a fixture file | changelog "Files and profiles" |
| **Engine fingerprint** | `blake3(geometry crate versions from Cargo.lock ‖ sorted table of every STAGE_VERSION ‖ RNG id)`, shown as **8 hex characters** | automatically, whenever any of its inputs changes | About, `--diag`, `exports.ron`, assembly sheet footer, changelog release header |

- **Build script:** `ll-engine/build.rs` reads `Cargo.lock` with `cargo:rerun-if-changed=../../Cargo.lock`. It is exempt from the IO ban.
- **Own-code geometry changes must bump `STAGE_VERSION`.** Golden tests catch most misses. CI also fails if a golden hash changes without a `STAGE_VERSION` change (ENGINEERING §9).
- **Persisted results carry the build id** (app version + git hash). On any mismatch they are discarded, even if the fingerprint matches, because a forgotten `STAGE_VERSION` bump would otherwise serve old geometry.
- **Export never uses persisted results.** It uses only results computed by the running build (accuracy over speed).

**`.llproj` = a zip container:**

| Entry | Contents |
|---|---|
| `project.ron` | the project model: human-diffable, migrated |
| `history.ron` | starred history entries + acks (migrated with the same `Piece` migrations) |
| `sources/` | imported SVG, audio, CSV, verbatim |
| `thumbs/` | history and recent-file thumbnails (derived, small) |
| `exports.ron` | per exported file: hash, app version, project format, engine fingerprint, date |

- **No geometry inside the zip.** Derived geometry goes to the **per-user cache directory** (`<cache dir>/<project id>/<build id>/geometry.postcard`), written on explicit save and capped (Preference, default 512 MB, LRU across projects). It is discarded on a build mismatch and never migrated, so `.llproj` files stay small and saves stay fast.
- After an engine change, a reopened project whose regenerated geometry differs from `exports.ron` shows: "Geometry changed since your last export (engine updated). Review before cutting."
- **Compatibility promise:**
  - **Before 1.0**, an app opens project files from the **current and previous minor release**, migrating them. Older files get a clear message naming the release that can open them.
  - **From 1.0**, every older format opens.
  - A newer `format` always opens **read-only** with a banner.
- **Atomic writes:**
  - The IO thread writes a temp file in the same directory, `fsync`s it, then renames.
  - **On Windows**, a rename can fail while antivirus, OneDrive or a preview handler holds the file, so the rename is retried with backoff: 5 tries over ≈ 2 s.
  - On final failure the temp file is kept and a toast says "Couldn't replace Lotus.llproj (file in use). Saved as Lotus.llproj.tmp-… [Show folder] [Retry]". It never silently falls back.
- **Recovery:**
  - Sidecars live in `<recovery dir>/<project id>/`.
  - A clean exit removes them; discarded ones move to `discarded/` and are kept 7 days.
  - Untitled projects get a project id on creation.

## 11. Slider drag: sequence
```
UI: drag starts (gesture g)  → Edit::SetParam{…, gesture: g, seq: s} ×N (every frame the value changes)
Coordinator: coalesce (latest value per param) → new root, rev r → cancel interactive token → mint new token
           → derive dirty keys from the DAG → schedule Coarse stages in topo order on the interactive pool
Workers:   compute units; check token between units; return outputs → coordinator inserts → Update{LayerMesh(L), r, Coarse, s}
UI:        shows the newest (rev, lod) per topic; widget shows pending value until applied_edit_seq ≥ s; canvas dims stale layers
UI: drag ends → GestureEnd(g) → Coordinator: commit one undo entry; schedule Full stages + ValidateQuick;
           background: Reveal, ValidateFull tiles, Glue, thumbnails
```

## 12. ViewModel (UI side)
```rust
pub struct ViewModel {
    pub rev: ModelRev, pub applied_edit_seq: u64,
    pub document: Arc<Document>,
    pub layers: Vec<LayerView>,               // layered forms
    pub items: Vec<ListItemView>,             // right-list items from the form's provider (pieces, panels, copies, inserts)
    pub selection: Selection,
    pub issues: Arc<[Issue]>, pub issue_counts: IssueCounts,
    pub estimates: EstimatesView,             // sheets, time per sheet, utilisation; cost only if enabled
    pub calibration: CalibrationView,         // per (machine, stock): tested ✓ date / estimated, pending coupons
    pub sheets: Option<Arc<SheetsView>>,
    pub export_plan: Option<Arc<ExportPlan>>, // file list, groups, Cut-it steps, block reasons
    pub variations: Option<Arc<VariationsView>>,
    pub fix_preview: Option<Arc<FixPreview>>,
    pub jobs: Vec<JobProgress>, pub toasts: VecDeque<Toast>,
    pub mode: CoordinatorMode,                // Normal | SafeMode
}
```
- It is rebuilt only when updates arrive (cheap `Arc` clones), and panels read it immutably.
- `LayerView` holds a GPU mesh handle, a thumbnail texture id, an issue count, its `(rev, lod)` and a stale flag.
- `ListItemView { id, label, thumb, count, issue_count, badges }`, e.g. a "MIRRORED, flip after cut" badge.
