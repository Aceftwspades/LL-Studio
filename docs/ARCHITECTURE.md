# LL Studio — Architecture (runtime design, module map, data flow)

Status: **v1, 2026-11-21**, written after review round 15 (architecture prototypes, tooling skeleton, egui prototype, cross-doc consistency).
This is the concrete design that `ENGINEERING.md` (rules) and `PLAN.md` (features) point to. Decisions are recorded as ADRs in `docs/adr/`.

Tags:
- **[✓]** verified by a round-15 prototype on Rust 1.97 / egui 0.37
- **[D]** decision
- **[V]** verify

---

## 1. Crate graph (final for M0–M2; ADR-0001)
```
                ┌──────────┐
                │ ll-model │  pure data: project model, profiles, issues, edits, units, ids
                └────┬─────┘
          ┌──────────┼───────────────┐
     ┌────▼────┐ ┌───▼────┐     ┌────▼───┐
     │ ll-core │ │ ll-io  │     │        │  (ll-io depends on ll-model + ll-core for SVG lint)
     └──┬───┬──┘ └───▲────┘     │        │
   ┌────▼┐ ┌▼──────┐ │          │        │
   │ll-gen│ │ll-mesh│ │          │        │
   └──┬───┘ └┬────┬┘ │          │        │
      │      │  ┌─▼──────┐      │        │
      │      │  │ll-print│ (M4, feature "print")
      │      │  └─┬──────┘      │        │
   ┌──▼──────▼────▼──┐          │        │
   │    ll-engine    │ stage graph, Merkle keys, cache, executor, coordinator (UI-agnostic)
   └──┬──────────┬───┘          │        │
 ┌────▼───┐  ┌───▼────┐   ┌─────▼────┐   │
 │ ll-cli │  │ ll-app │──▶│ ll-render│ (wgpu: canvas callback + 3D; depends on ll-mesh)
 └────────┘  └────────┘   └──────────┘
```

| Crate | Purity | Responsibilities |
|---|---|---|
| `ll-model` | pure | project/piece/layer/band types, all 7 profile schemas, `Issue*`, `Edit` (+ pure `apply`), units, ids, estimates (cost, time and grams structs filled by others) |
| `ll-core` | pure | int geometry, arrangement (snap rounding, faces), offsets, composition C0–C4, classify/clean, validators, quantisation |
| `ll-mesh` | pure, **wgpu-free** | triangulation (i_triangle), extrusion (M2c), slab mesher + bed splitting (M4). Used by render *and* print |
| `ll-gen` | pure | emitters, families, composer, symmetry, construction (rims, spokes, jigs, labels), nesting |
| `ll-print` | pure (produces bytes) | print catalogue, print DFM, 3MF/STL/GLB **bytes** (M4) |
| `ll-engine` | threads, **no fs/env/time** (time injected) | stage graph, keys, cache, executor and pools, coordinator, undo ring, autosave *trigger* |
| `ll-io` | IO | project file read/write + migrations, built-in profile assets, catalogue reader (Bambu/Orca), coupon write-back, SVG/assembly/BOM writers, adapters, file layout |
| `ll-render` | GPU | canvas `PaintCallback` (persistent buffers), offscreen 3D |
| `ll-cli` / `ll-app` | shells | CLI commands / egui UI (ViewModel → Intents/Edits) |

- **IO rule:** only `ll-io`, `ll-app` and `ll-cli` touch the filesystem, environment or wall clock. Enforced by the core-crate grep, with module-level `#[expect]` in the IO crates (ENGINEERING §3).
- **No crate cycles:** BOM aggregation lives in `ll-io` and reads `ll-model` estimate structs that `ll-gen`/`ll-print` fill. `ll-engine` orchestrates.

## 2. Module maps (initial)
```
ll-model/src/  units.rs (Um, Mm, exact decimal parse)  ids.rs (ElementPath, LayerId, PartId, SheetId…)
               project.rs (Project, Piece, Form, Layer, Band, Source, Assembly)  profiles/{machine,material,stock,led,controller,printer,print_material}.rs
               issue.rs (Issue, IssueCode, Severity, IssueParams, Subject, FixAction)  edit.rs (Edit, apply)  estimate.rs
ll-core/src/   int/{point,polygon,rect,i128_math}.rs  arrange/{snap_round,cluster,halfedge,faces,symbolic}.rs
               offset.rs (i_overlay wrapper, ArcOptions per radius)  compose.rs (C0–C4, hole filter)
               classify.rs  clean.rs  validate/{width_gap,reveal,connectivity,density_sat,glue,corners,fit}.rs  quant.rs
ll-gen/src/    emit/{faces,motifs,bands,iso}.rs  families/{mandala,seed_of_life,vortex,…}.rs  composer/{recipes,operators}.rs
               symmetry.rs  construct/{rim,spokes,bridges,jig,labels,spacers}.rs  nest/{skyline,nfp}.rs
ll-engine/src/ stages/{mod.rs (StageId, table), profiles,arrange,compose,construct,clean,cover,reveal,validate,glue,nest,export,mesh2d,thumbs}.rs
               key.rs (Merkle keys)  cache.rs  exec.rs (Executor trait, pools)  cancel.rs  coordinator.rs  undo.rs  update.rs
ll-io/src/     project_file/{envelope,migrate,sidecar}.rs  svg/{write,lint}.rs  adapters/{lightburn,k40,per_op,glowforge}.rs
               assembly_sheet.rs  bom.rs  catalogue/{bambu,orca}.rs  assets/ (built-in profiles .ron)
```

## 3. `ll-model` type sketch (frozen at M1; additive changes allowed with migrations)
```rust
pub struct Project { pub format: FormatVersion, pub piece: Arc<Piece>, pub setup: Arc<JobSetup>,
                     pub acks: BTreeSet<IssueId>, pub starred: Vec<HistoryEntry> }
pub struct JobSetup { pub machine: MachineRef, pub stock_by_group: BTreeMap<FinishGroup, StockRef>,
                      pub printer: Option<PrinterRef>, pub laser_software: LaserSoftware }
pub struct Piece { pub form: Form, pub assembly: Assembly, pub outline: Outline,
                   pub layers: Vec<Arc<Layer>>, pub finish: Arc<FinishPlan>, pub seed: Seed }
pub enum Form { ShadowBox, Ornament, LampShade(Arc<ShadeSpec>), Inlay(Arc<InlaySpec>), TileSet(Arc<TileSpec>) }
pub enum Source { Generated, SoundWave(Arc<AudioRef>), StarMap(Arc<StarSpec>), Text(Arc<TextSpec>) } // per pattern (M2p)
pub struct Layer { pub id: LayerId /* stable, not index */, pub role: LayerRole,
                   pub bands: Vec<Arc<Band>>, pub overrides: BTreeMap<ParamKey, ParamValue> }
pub struct ElementPath(SmallVec<[PathSeg; 6]>); // e.g. layer:L7f2/band:B3a1/motif:petal/inst:7 — ids, never indices
pub struct Issue { pub id: IssueId, pub severity: Severity, pub code: IssueCode,
                   pub subjects: SmallVec<[Subject; 2]>,   // (LayerId, Option<PartId>, ElementPath, Option<IntRect>)
                   pub params: IssueParams, pub fix: Option<FixAction> }
pub enum Severity { Hard /* blocks export */, Advisory /* needs ack */, Info /* shown, no ack */ }
pub struct FixAction { pub label: FixLabel, pub edit: Edit, pub base_rev: ModelRev } // rejected if the model moved on
```
- **Seeds:** `scope_seed = blake3::derive_key("ll-studio seed v1", project_seed ‖ canonical element path)` (path = piece / layer / band / element), truncated to a u64 for `rand_core`. A re-roll replaces only that scope's stored seed, so sibling scopes keep theirs.
- **`IssueId` = derive_key("ll-studio issue v1", code ‖ sorted subject paths ‖ location quantised to a 1 mm cell ‖ measured value bucket).**
  - It is stable across unrelated edits, so acknowledgements survive.
  - It changes when the problem itself changes.
- **Severity mapping:**
  - PLAN "HARD" = `Hard`.
  - PLAN "ADVISORY" and every "hard warning" (e.g. PLA clips near LEDs, fused PLA/PETG) = `Advisory`, shown with strong styling and requiring an ack, not blocking.
  - Reports such as faces turned solid by the filter, or re-rolls, = `Info`.
  - A failed construction feature is an `Issue::Hard` at that feature. `Err` is reserved for "could not run" [D].

## 4. Stage table (initial; `STAGE_VERSION` starts at 1)
| # | Stage | Unit | Inputs (keys) | Output | Pool | Cached | Cancel point |
|---|---|---|---|---|---|---|---|
| S1 | ResolveProfiles | stack | profile content hashes | `ResolvedSetup` (w_e, g_e, kerf_eff…) | inline | ✓ | — |
| S2 | Arrange | layer × band | S1, band params, seed path | noded arrangement + faces | interactive | **✓ checkpoint** | per band |
| S3 | Compose | layer | S2 of its bands, layer params | `LayerGeom` (C0–C4) | interactive | **✓ checkpoint** | per step |
| S4 | Construct | layer | S3(i), **S3(i+1) coverage** (spokes), S1 | rims, spokes, labels, jig features | interactive | ✓ | per feature |
| S5 | Clean | layer | S4 | cleaned geometry + Info issues | interactive | **✓ checkpoint** | per suspect tile |
| S6 | Cover | layer, **front→back chain** | S5(i), S6(i+1) | U_i = U_{i+1} ∪ M_{i+1} | interactive | ✓ | per layer |
| S7 | Reveal/Hidden | layer | S5(i), S6(i) | V_i, Hidden_i | interactive | ✓ | per tile |
| S8 | ValidateQuick | layer | S5, S7 | issues (interactive budget) | interactive | ✗ | per check |
| S9 | ValidateFull | layer × tile | **tile content hash** of clipped S5/S7 | issues | background | ✓ | per tile |
| S10 | Glue | layer pair (i, i+1) | S5(i), S5(i+1) | glue zones + issues | background | ✓ | per pair |
| S11 | Nest | stack | all S5, stock | sheets | background | ✓ | per iteration |
| S12 | Export | stack | S11, adapters | file bytes | background | ✗ | per file |
| S13 | Mesh2D | layer | S5 | triangulated canvas mesh (`Arc`) | interactive | **✓ checkpoint** | per layer |
| S14 | Thumbs | item | any | small RGBA | background | ✓ | per item |

- **Acyclic by construction.**
  - A layer's geometry (S2–S5) depends only on its own params, profiles and seed.
  - Cross-layer stages only read *front* layers (S4 spokes, S6 cover, S7) or adjacent pairs (S10).
  - **Composer operators are parameterised by layer index only, and never read another layer's geometry.** A unit test asserts the stage DAG has no cycle [D].
- **Tile reuse:** S9 keys use a **content hash of the clipped tile geometry**. Hashing ~10–100 KB per tile is cheap: blake3 runs at ≈ 0.2 µs per key plus GB/s throughput [✓]. It avoids re-validating every tile when only one region changed. This is the sanctioned exception to "never hash geometry" [D].
- **Edit → invalidation examples:**

  | Edit | Recomputes |
  |---|---|
  | band seed re-roll | S2 for that band → S3–S5 of that layer → S6/S7 of this and **back** layers → S8; S13 for that layer |
  | machine kerf change | S1 → everything (rare) |
  | finish colour | no geometry stage; ViewModel only |

## 5. Threads (ADR-0004)
```
UI thread (egui)  ── Intent/Edit (unbounded) ──▶  Coordinator thread  ──spawn──▶  Interactive pool (N−2, min 2)
      ▲                                              │  owns Arc<Model> roots,      Background pool (1–2 threads, low OS priority)
      │  Update (unbounded, tagged)                  │  undo ring, in-flight map    IO thread (ll-io: save, autosave, export write)
      └───────────────── + ctx.request_repaint() ◀───┘                              Render thread? no: wgpu work runs in egui's paint callback
```
- **Repaint:** the coordinator holds a **`Notify` handle**. In the app, this is a clone of `egui::Context`, and it calls `request_repaint()` **after every send**. In reactive mode an idle UI never polls on its own [✓].
- **The UI drains** the update channel with `try_recv` at frame start.
- **Updates are tagged:** `Update { topic: Topic, rev: ModelRev, payload }`.
  - **State topics** (e.g. `LayerMesh(LayerId)`, `Issues(LayerId)`, `Sheets`, `Progress(JobId)`) keep the newest `rev` per topic and reject older ones.
  - **Events** (`Failed`, `Toast`, `ExportDone`) are FIFO and never dropped.
  - Late stale results (observed arriving out of order: gen 2, 3, 1 [✓]) are discarded by the `rev` check.
- **Cancel tokens per scope** (`Arc<AtomicBool>`), not one global counter:

  | Scope | Token behaviour |
  |---|---|
  | interactive | replaced on each coalesced edit batch |
  | export | per export job; survives slider drags |
  | variations | per batch |
  | thumbnails | per request group |

  - Units poll their token; cancellation latency is about one unit (measured: 8 units still ran after cancel with 4 threads × 2 [✓]).
  - Whole-layer i_overlay steps can't be interrupted, so **while dragging, the coordinator schedules coarse LOD** (coarser flattening), and full LOD on gesture end [D].
- **Dedup at the coordinator, never in workers:**
  - the coordinator keeps `in_flight: BTreeMap<Key, Vec<Waiter>>` and schedules a stage only when its inputs are ready (topological order)
  - workers read the cache **non-blocking** (`get_value_or_guard(k, Some(Duration::ZERO))` → compute on timeout)
  - a worker **never waits on another job's guard**, because a single-flight guard inside rayon deadlocked 3/3 runs [✓]
- **Panics** [✓ behaviour verified]:
  - `catch_unwind` **inside every `pool.spawn` closure**, sending `Update::Failed`. A panic inside `spawn` otherwise aborts the process; inside `install` it propagates.
  - plus a pool `panic_handler` backstop that logs
  - plus a **coordinator supervisor** that restarts the coordinator loop from the last committed model root and posts an error toast
- **Naming:** `gen` is a reserved keyword in edition 2024. Use `rev`/`generation` [✓].

## 6. Model, edits, undo (ADR-0005)
- **The model is immutable `Arc<Project>` with structural sharing** (`Arc` per piece, layer, band, import). An edit builds a new root, sharing untouched subtrees.
- **Undo = a ring of model roots** (cap 200). Roots share structure, so the cost is the changed parameters (kilobytes) plus `Arc` bumps. Imported audio/SVG blobs are shared, never copied.
- **Intent ≠ Edit:**
  - `Edit` is undoable and changes the model: `SetParam`, `RerollBand`, `ApplyFix`, `SetAssembly`…
  - `Intent` is not undoable: `Export`, `Cancel(Scope)`, `RequestVariations`, `ViewChange`, `Save`.
  - Both flow UI → coordinator.
- **Gesture coalescing:**
  - each drag carries a `gesture_id`
  - the coordinator merges edits with the same id into one undo entry when the gesture ends (the UI sends `GestureEnd(gesture_id)`)
- **Optimistic UI:**
  - a widget shows its local value until `view_model.rev ≥ edit_seq`
  - the canvas shows the last computed geometry, dimmed while stale
- **Autosave:** the coordinator hands the current root `(Arc<Project>, rev)` to the IO thread every ~60 s or on idle. Serialising an immutable snapshot is always consistent; no locks.
- **History strip:** starred roots are serialised into the project (`starred`); unstarred ones are session-only (cap 100).

## 7. Cache (ADR-0004)
- **Keys:**

  ```
  stage_key = blake3::keyed_hash(&STAGE_KEYS[stage], &[ENGINE_VERSION, upstream keys…, canonical(local params)])
  ```

  - `STAGE_KEYS[stage] = blake3::derive_key("ll-studio/<stage>/v<STAGE_VERSION>", b"")`, a 32-byte key per stage version [✓ API].
  - **`ENGINE_VERSION`** = a hash of the geometry-relevant crate versions from `Cargo.lock` (i_overlay family, i_triangle, our crates), set at build time.
- **Store:** **one `Mutex<LruCache>` per pool** (a few hundred entries, so no contention), **weighted by `capacity()` bytes**, with **pinning of the current `rev`'s checkpoints**.
  - `quick_cache`'s default sharding split a 512 MB budget into ~32 MB shards and **silently refused 40–100 MB entries** [✓], so it is not used for geometry. It may still serve small caches such as thumbnails, with shards ≤ 4.
- **Only checkpoint stages** (S2, S3, S5, S13, plus the S9 tile cache) are cached; others recompute.

## 8. Memory budget (targets; measured in M1–M2)
| Item | Estimate |
|---|---|
| Lace layer polygons (20k faces) | ≈ 16 MB per checkpoint output |
| 3 polygon checkpoints × 7 layers | ≈ 340 MB |
| Canvas meshes (S13), 7 layers | ≈ 60–130 MB CPU (GPU copies separate) |
| S9 tile cache | ≤ 128 MB |
| Thumbnails | ≤ 64 MB |
| Undo ring (200 roots, shared) | < 20 MB, excluding imports |
| **Default cache budget** | **768 MB** (pref; cap 2 GB); Variations run at coarse LOD and are not cached beyond their thumbnails |

## 9. Canvas rendering (ADR-0002)
- **Normal path from M2a:** layer meshes (S13) uploaded **once** to persistent wgpu buffers through an `egui_wgpu` `CallbackTrait` (`prepare` uploads changed layers; `paint` draws with a transform uniform).
  - Pan and zoom only change the uniform.
  - Plain `Shape::Mesh(Arc<Mesh>)` is copied into the frame output every frame (`append_ref`), and `transform()` clones via `Arc::make_mut`, so it is **only** for small overlays [✓].
- **Overlays** (selection, issue pins, grid) use egui shapes inside `egui::Scene`/`set_transform_layer` [✓ present in 0.37].
- **OpenGL (glow) backend fallback:** eframe picks the backend at start-up. On wgpu failure the app restarts with glow and draws **coarse-LOD** `egui::Mesh` layers (simplified flattening). 3D is disabled with a message.

## 10. Project file (ADR-0006)
- **`.llproj` = a zip container:**

  | Entry | Contents |
  |---|---|
  | `project.ron` | the model: human-diffable; **the only migrated part** |
  | `sources/` | imported SVG, audio, CSV, verbatim |
  | `thumbs/` | |
  | `cache/geometry.postcard` | derived geometry, keyed by Merkle key + `ENGINE_VERSION`, **discarded on mismatch, never migrated** |
  | `exports.ron` | hashes of the last exported sheets |

- After an engine upgrade, a reopened project that regenerates **different** geometry shows: "Geometry changed since your last export (engine updated). Review before cutting."
- Writes are atomic (temp + rename). Unknown newer `format` opens read-only.

## 11. Slider drag: sequence
```
UI: drag starts (gesture g)  → Edit::SetParam{…, gesture: g} ×N (every frame the value changes)
Coordinator: coalesce (latest value per param) → new root rev r → cancel interactive token → mint new token
           → mark dirty keys (S2 band… S13 layer) → schedule coarse-LOD stages in topo order on interactive pool
Workers:   compute units; check token between units; send Update{LayerMesh(L), rev r} → coordinator → UI (+request_repaint)
UI:        shows the newest rev per topic; widget shows its local value; canvas dims stale layers
UI: drag ends → GestureEnd(g) → Coordinator: commit one undo entry; schedule full-LOD stages + ValidateQuick;
           background: ValidateFull tiles (export-quality), thumbnails
```

## 12. ViewModel (UI side)
- `ViewModel { rev, project: Arc<Project>, layers: Vec<LayerView>, issues: Arc<[Issue]>, sheets: Option<Arc<SheetsView>>, jobs: Vec<JobProgress>, toasts: VecDeque<Toast> }`
- It is rebuilt only when updates arrive (cheap `Arc` clones), and panels read it immutably.
- `LayerView` holds a GPU mesh handle, a thumbnail texture id, an issue count and a stale flag.
