# LL Studio — Architecture (runtime design, module map, data flow)

Status: **v3, 2026-11-21, frozen after review round 17.** Round 17 found:
- **Correctness:** an incomplete export gate; spaced hidden zones with no allowance for viewing angle; a weak key-completeness test; per-scope cancellation.
- **Formats:** newer-format semantics; the canonical encoding.
- **Runtime:** issue aggregation; coordinator responsiveness.
- **UI support:** shell state and the full Edit/Intent lists (UI review).
- **Fabrication:** kerf per operation and machine axis, and grain-aware necks.

v2 (round 16) introduced the current stage order, LOD keys, the coordinator-owned cache, version axes and the Document split.

This is the concrete design that `ENGINEERING.md` (rules) and `PLAN.md` (features) point to. Decisions are recorded as ADRs in `docs/adr/`. **Guiding priority (owner): accuracy over speed.** Where the two conflict, the design recomputes rather than reuses. After the freeze, changes need an ADR.

Tags:
- **[✓]** verified by a prototype or source read (rounds 15–17)
- **[D]** decision
- **[V]** verify

---

## 1. Crate graph (final for M0–M2; ADR-0001)
```
                     ┌──────────┐
                     │ ll-model │  pure data: project model, profiles, issues, edits, units, ids, canonical encoding, RNG, formats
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
| `ll-model` | pure | project/piece/layer/band types, all 7 profile schemas, `Issue*`, `Edit`/`Intent` (+ pure `apply`), units, ids, estimates (structs filled by others), **canonical encoding** (`canon.rs`), **RNG** (`rng.rs`), **format constants** (`format.rs`) |
| `ll-core` | pure | int geometry, arrangement (snap rounding, faces), offsets, composition C0–C4, classify/clean, finalize (refit/simplify/snap), validators, quantisation |
| `ll-mesh` | pure, **wgpu-free** | triangulation (i_triangle, **from M1** for the canvas), a layer's face with what's burnt into it (`face.rs`, M12), extrusion (M2c), slab mesher + bed splitting (M4). Used by render *and* print |
| `ll-gen` | pure | emitters, families, composer, symmetry, construction (rims, spokes, jigs, registration pins, labels), nesting |
| `ll-export` | pure (produces bytes) | SVG writer + linter, laser-software adapters, assembly sheet (HTML), BOM aggregation, **built-in profiles embedded with `include_str!`** |
| `ll-print` | pure (produces bytes) | print catalogue, print DFM, 3MF/STL/GLB bytes (M4) |
| `ll-engine` | threads, **no fs/env/clock** (time arrives as `Tick` messages) | stage graph, keys, cache, executor (pools injected by the shell), coordinator, document/undo, autosave *trigger*, export gate |
| `ll-io` | IO | project file read/write + migrations, recovery sidecars + locks, per-user cache directory, user profile directory, shell state persistence, catalogue reader (Bambu/Orca), coupon write-back, atomic writes |
| `ll-render` | GPU | canvas `PaintCallback` (persistent buffers), offscreen 3D. No fs, env or clock |
| `ll-cli` / `ll-app` | shells | CLI commands / egui UI (ViewModel + ShellState → Intents/Edits); they build the thread pools, own the clock and the `ShellState` |

- **IO rule:** only `ll-io`, `ll-app` and `ll-cli` touch the filesystem, environment, processes, network, stdio or wall clock. Enforced by clippy's enumerated path bans (ENGINEERING §3), with module-level `#[expect]` only in those three crates. `build.rs` files are exempt.
- **No crate cycles:** `ll-engine` calls `ll-export` for bytes; the IO thread (shell side) writes them. BOM lives in `ll-export` and reads the `ll-model` estimate structs that `ll-gen`/`ll-print` fill.

## 2. Module maps (initial)
```
ll-model/src/  units.rs (Um, Mm, exact decimal parse)  ids.rs (ElementPath, LayerId, PartId, SheetId…)  canon.rs  rng.rs  format.rs
               project.rs (Document, Project, Piece, MakeOptions, Form, Layer, Band, Source, Assembly)  edit.rs (Edit, Intent, apply)
               profiles/{machine,material,stock,led,controller,printer,print_material}.rs  issue.rs (Issue, IssueCode, Severity, Subject, FixAction)  estimate.rs
ll-core/src/   int/{point,polygon,rect,i128_math}.rs  arrange/{snap_round,cluster,halfedge,faces,symbolic}.rs
               offset.rs (i_overlay wrapper; own integer inset fallback, ADR-0003; axis-aware kerf offset)  compose.rs (C0–C4, hole filter)  finalize.rs
               bridge.rs (bars for loose pieces)  hold.rs (what hangs by how little)  square.rs (where a bar stands)
               classify.rs  clean.rs  validate/{width_gap,reveal,connectivity,density_sat,glue,corners,fit,neck_grain}.rs  quant.rs
ll-gen/src/    emit/{faces,motifs,bands,iso}.rs  families/{mandala,seed_of_life,vortex,…}.rs  composer/{recipes,operators}.rs
               symmetry.rs  construct/{rim,spokes,bridges,jig,pins,labels,spacers}.rs  nest/{skyline,nfp}.rs
ll-export/     src/{svg/{write,lint}.rs, adapters/{lightburn,k40,per_op,glowforge}.rs, assembly_sheet.rs, bom.rs, builtins.rs}  assets/profiles/*.ron
ll-engine/src/ stages/{mod.rs (StageId, table, Inputs structs), profiles,arrange,compose,clean,cover,construct,finalize,reveal,validate_quick,validate_full,validate_layer,glue,nest,export,mesh2d,thumbs}.rs
               key.rs  lod.rs  cache.rs  exec.rs  cancel.rs (per-key tokens, demand set)  coordinator.rs  document.rs  issue_set.rs  update.rs  invalidate.rs  fingerprint.rs
ll-io/src/     project_file/{envelope,migrate}.rs  recovery.rs (sidecars, locks, heartbeat)  user_cache.rs  user_profiles.rs  shell_state.rs  catalogue/{bambu,orca}.rs  atomic.rs
```

## 3. `ll-model` type sketch (versioned from day one; see §10 for the compatibility promise)
```rust
pub struct Document { pub project: Arc<Project>,               // the undoable root
                      pub acks: BTreeMap<IssueId, Ack>,          // NOT undoable: Ctrl+Z never changes checks (Unack intent instead)
                      pub history: History }                     // NOT undoable: designs to go back to
pub struct History { pub entries: Vec<HistoryEntry> }            // oldest first, no two the same; the last 100, and every starred one
pub struct HistoryEntry { pub id: u32, pub piece: Arc<Piece>, pub recipe: Option<Arc<Recipe>>, pub made: Option<Arc<Piece>>,
                          pub starred: bool }                    // starred: saved with the project
pub struct Project { pub format: FormatVersion, pub name: String, pub piece: Arc<Piece>, pub setup: Arc<JobSetup>,
                     pub recipe: Option<Arc<Recipe>>,           // what the piece was made from, if from a style
                     pub made: Option<Arc<Piece>> }             // the piece as the recipe made it, from your first change to a layer on
pub struct Recipe { pub style: String, pub layers: u32, pub size: Um, /* shape, light, dots, texture, fills, photo */
                    pub choices: BTreeMap<String, ParamValue>,  // what you chose under Pattern; what's not there is the style's own
                    pub kept: BTreeSet<String> }                // the choices Shuffle and Variations leave alone
pub struct JobSetup { pub machine: String, pub laser_software: LaserSoftware,
                      pub wood: Option<String>,                 // the piece's, by its profile's id; None: a file from before it was kept
                      pub stock_by_layer: BTreeMap<LayerId, String>, // the layers with a wood of their own; it's the nest key
                      pub stain: Option<String> }               // the stain plan's name
pub struct Piece { pub form: Form, pub assembly: Assembly, pub outline: Outline, pub grain_axis: GrainAxis /* piece X relative to stock grain */,
                   pub layers: Vec<Arc<Layer>>, pub finish: Arc<FinishPlan>, pub make: Arc<MakeOptions>,
                   pub locks: BTreeSet<LockTarget>, pub seed: Seed }
pub struct MakeOptions { pub gap: Um, pub spacers: SpacerKit, pub jig: JigKind /* Pins | Fence | Ring */, pub labels: bool,
                         pub tabs: Option<TabSpec>, pub glue_map: bool }
pub enum LockTarget { Param(ParamKey), Seed(ElementPath) }
pub enum Form { ShadowBox, Ornament, LampShade(Arc<ShadeSpec>), Inlay(Arc<InlaySpec>), TileSet(Arc<TileSpec>) }
pub enum Source { Generated, SoundWave(Arc<AudioRef>), StarMap(Arc<StarSpec>), Text(Arc<TextSpec>) } // per pattern (M2p)
pub struct Layer { pub id: LayerId /* stable, not index */, pub role: LayerRole,
                   pub name: Option<String>,                    // what you call it; in no key, and no other design for it
                   pub bands: Vec<Arc<Band>>, pub overrides: BTreeMap<ParamKey, ParamValue> }
pub struct ElementPath(SmallVec<[PathSeg; 6]>); // e.g. layer:L7f2/band:B3a1/motif:petal/inst:7
pub struct Issue { pub id: IssueId, pub severity: Severity, pub code: IssueCode,
                   pub subjects: SmallVec<[Subject; 2]>,   // (LayerId, Option<PartId>, ElementPath, Option<IntRect>)
                   pub params: IssueParams, pub fix: Option<FixAction> }
pub enum Severity { Hard /* blocks export */, Advisory /* needs ack */, Info /* shown, no ack */ }
pub struct FixAction { pub id: FixId, pub label: FixLabel, pub edit: Edit, pub base_rev: ModelRev } // rejected if the model moved on
```
- **Edits (undoable, change `project`):** `SetParam` and `RerollBand` (on layers in step, all of them together), `SetFamily`, `Shuffle` (every unlocked seed, for a piece without a recipe), `Remake { piece, recipe, name, stain, keep }` (another size, more layers, other choices, a shuffle), `PutBack { layer, part }`, `Restore { design, name, stain }` (an earlier design), `SetLock(LockTarget, bool)`, `AddLayer`, `RemoveLayer(LayerId)`, `MoveLayer`, `NameLayer { layer, name }`, `SetAssembly`, `SetMake(MakeOptions)`, `SetWood(id)`, `SetStock { layer, stock }` (`None`: the piece's wood again), `SetStain`, `SetMachine`, `SetLaserSoftware`, `SetGrainAxis`, `SetOutline`, `SetFinish`, `ApplyFix(FixAction)`, `Rename`.
- **Intents (not undoable):**
  - **Files:** `Open(path)`, `Save`, `SaveAs(path)`, `Close`, `Export(ExportOptions)`.
  - **Work control:** `Cancel(Scope)`, `ViewChange`.
  - **Checks and history:** `Ack(IssueId)`, `Unack(IssueId)`, `Star { design, on }`, `PreviewFix(IssueId, FixId)`.
  - **Test cuts:** `StartTestCut(TestCutSpec)`, `SaveTestResults(TestResults)`, `SetWarningSkip(MaterialRef, MachineRef, bool)`.
  - **Clock:** `Tick(now)`.
  - Shell-only intents (Home, preferences, recovery) are handled by the shell (§12.1).
- **Paths:** user-addressable things (layers, bands, parts) use **stable ids**. `inst:N` is a **generation ordinal** inside its parent. It is stable because generation is deterministic for a given seed and parameters, and it is never stored as a user reference.
- **Canonical encoding (`ll-model::canon`, `CANON_VERSION = 1`):**
  - **Scalars:**
    - integers: fixed-width little-endian;
    - `bool`: one byte (0/1);
    - `f64`: rejected if NaN, −0 normalised to +0, then the IEEE bits LE.
  - **Enums and options:**
    - **enums** carry an explicit stable `u16` tag (`#[canon(tag = N)]`), **never the declaration ordinal**, so reordering variants changes nothing;
    - `Option`: tag 0, or tag 1 followed by the value.
  - **Compound values:**
    - **sequences**: a `u32` element count, then each element framed;
    - **structs**: fields in declaration order, each framed as `u32 byte length ‖ bytes`;
    - **maps**: BTreeMap order, as a sequence of (key, value);
    - `ElementPath`: the UTF-8 of its string form.
  - **Use:** stage keys, seeds and `IssueId` all use this encoding; this section is the **only** place their formulas are defined. `CANON_VERSION` is in the engine fingerprint and in every `derive_key` context string.
  - **Test vectors** are committed (T2).
- **Seeds:** `scope_seed = blake3::derive_key("ll-studio seed v1 canon1", canon(project_seed_u64, element_path))`. Its first 8 bytes (LE) seed **our own RNG**.
- **RNG (`ll-model::rng`, `RNG_ID = "sm64-x256ss-v1"`):**
  - **Generators:** SplitMix64 expands the seed; Xoshiro256** generates.
  - **Conversion and sampling** (all fixed by this spec):
    - `f64 = (x >> 11) as f64 · 2⁻⁵³`;
    - `below(n)` uses Lemire's multiply-shift with rejection;
    - `range_f64(a, b) = a + (b − a)·f64`;
    - shuffles are Fisher–Yates from the last index down.
  - **Test vectors come from Vigna's reference C code** (`splitmix64.c`, `xoshiro256starstar.c`; seeds 0 and 0x0123456789ABCDEF, first 8 outputs each), never from our own code (ENGINEERING §9 oracle rule).
  - `RNG_ID` is in the engine fingerprint.
  - A re-roll replaces only that scope's stored seed.
- **`IssueId` = `derive_key("ll-studio issue v1 canon1", canon(code tag, sorted subject paths, location quantised to a 1 mm cell, measured value bucket))`.** It stays stable across unrelated edits, so acknowledgements survive. It changes when the problem itself changes.
- **Severity mapping** (UI words in GLOSSARY):
  - PLAN "HARD" = `Hard` (**error ✕**).
  - PLAN "ADVISORY" and every "hard warning" = `Advisory` (**note to check ⚠**, needs **Cut as is**).
  - Reports = `Info` (**ⓘ**).
  - A failed construction feature is an `Issue::Hard` at that feature. `Err` is reserved for "could not run" [D].
- **Every `IssueCode` declares the stage that produces it** (`IssueCode::producer() -> StageId`). A test asserts the export gate's issue set (§4) includes every producer.

## 4. Stage table (`STAGE_VERSION` starts at 1 per stage)
Order follows PLAN §6.1: generate → node → compose → **clean** → **construct (validated, not cleaned)** → **finalize** → **validate the written geometry** → write.
Layer index grows toward the **front**; `i+1` is in front of `i`.

| # | Stage | Unit | Inputs | Output | Pool | Cache | Cancel point |
|---|---|---|---|---|---|---|---|
| S1 | ResolveProfiles | wood | profile content, measured board thickness, grain axis. **Each layer goes by its own wood's** (`Profiles { own, of_layer }`): S3 and S10b of a layer take that wood's S1, and what's for the whole stack takes the piece's | `ResolvedSetup`: per layer role and **op class (inner / release)** kerf_top/kerf_bottom, **per machine axis (x/y)**, char_halo, w_e, g_e, neck k/p/L0 and **grain factor a**, rho_max, halo; profile issues (unsupported op, LED current) | inline | ✓ | — |
| S2 | Arrange | layer × band | S1, band params, scope seed, **LOD** | noded arrangement + faces | interactive | **pin** | per band |
| S3 | Compose | layer | S2 of its bands, layer params, LOD; **S3(i+1)** only for a layer that bridges loose pieces or has a back texture (both keep behind the wood in front) | `LayerGeom` (C0–C4) | interactive | **pin** | per step |
| S4 | Clean | layer | S3, S1, LOD | cleaned geometry (suspect zones only) + Info issues | interactive | **pin** | per suspect tile |
| S5 | Cover | layer | S3(i), S6(i), **S7(j) for every j > i** with its depth d_ij (the gaps and sheets between; 0 when glued) | an issue for each spacer, pin and number of layer i that isn't on its wood, or not out of sight. Hidden is what ⋃_{j>i} erode(M_j, d_ij·tan θ) covers, θ = 30° to the side. Each M_j on its own: eroding a union over-estimates the hidden area. Worked out **round the features only**: grown by d_ij·tan θ, less M_j, and what's open of that grown back, so a layer's lace is never eroded | background | ✓ | per layer |
| S6 | Construct | layer | the outline, and what goes on this layer (`MakeOptions`, assembly) | where spacers, registration pins and the number go, tagged **`exact`**. It follows from the outline alone, so no edit of a pattern moves them; **validated (S5), never cleaned** | interactive | ✓ | per feature |
| S7 | Finalize | layer | S3, S6, LOD | **M_i, the written geometry**: refit/simplify/snap (per ADR-0007) for generated contours; **`exact` construction features are only snapped**; pass-through at coarse LOD | interactive | **pin** | per contour batch |
| S8 | Reveal | layer | S7(i), **S8(i+1)**, S8 of the front, the outline | what the layers from the front to this one leave open: O_i = O_{i+1} \ M_i, and O of the front = the front window. What layer i covers of O_{i+1} is what shows of it: a note if that's under 5 % of the window and under a tenth of the wood it has there, or under 1 % (not told of the frames behind a kumiko lattice) | background | ✓ | per layer |
| S9 | ValidateQuick | layer | S7, S1, analytic reveal per operator | issues (interactive budget) | interactive | ✗ | per check |
| S10 | ValidateFull | layer × tile | **standard key formula** with the clipped S7/S8 **tile content hash** as its upstream input, plus S1 key, layer role, validator params, halo | width/gap, reveal, neck (grain-aware), density issues | background | ✓ (tile) | per tile |
| S10b | ValidateLayer | layer | S7, S1, LOD = Full | whole-layer checks: **connectivity** (single sheet), parts that hang by too little (`ll_core::hold`), duplicates, open paths, fit features, glue-grain alignment | background | ✓ | per check |
| S11 | Glue | layer pair (i, i+1) | S7(i), S7(i+1) (S1 not needed: the squeeze, reach and share are constants in its key) | glue zones + issues | background | ✓ | per pair |
| S12 | Nest | stack | all S7, stock (with grain axis), S1 | sheets (rotation 0/180° only on grain-directional stock, so grain angles are known before nesting) + fit issues | background | ✓ | per iteration |
| S13 | Export | stack | S12, S7, **the complete Full-LOD issue set** (below), acks, adapter | file bytes (via `ll-export`) + **writer/linter issues on the final bytes** | background | ✗ | per file |
| S14 | Mesh2D | layer | S7, and S11(i) when the glue's places are engraved | the layer to draw (`ll_mesh::face::Face`, `Arc`): its wood, and what's burnt into it (engraved areas, scored lines 0.3 mm wide), each triangulated | interactive | **pin** | per layer |
| S15 | Thumbs | item | per kind: layer → S14; sheet → S7 + S12; pictures of whole pieces, the variations' and the earlier designs' too, are the app's: §10 | small RGBA | background | ✓ | per item |

- **Stage inputs and keys come from one struct:**
  - Each stage function takes a single `&Inputs` struct implementing `Canon`.
  - The stage key is computed **from that same struct**, with upstream outputs replaced by their keys. A stage cannot reach the `Document` any other way.
  - The **key-completeness property test** mutates each model field F and asserts that the key changes for **every stage whose `Inputs` (transitively) contain F, and no others**. Fields tagged `#[non_geometric]` (paint colour, project name) change no key.
- **Acyclic by construction.**
  - S2, S4 and S6 of a layer depend only on its own params, the outline, profiles, seed and LOD. S3 may read the S3 of the layer in front.
  - S5 and S8 read only layers in front, and nothing that's cut reads S5 or S8 back: they only make issues.
  - Composer operators are parameterised by layer index only.
  - A unit test asserts the stage DAG has no cycle [D].
- **Export gate (S13):**
  - **Runs only when:** S13 runs only at **Full LOD**, when the **complete Full-LOD issue set for the current rev** is in. That set is S1 ∪ S3 ∪ S4 ∪ S5 ∪ S8 ∪ S9 ∪ S10 (all tiles) ∪ S10b ∪ S11 (all pairs) ∪ S12. It also needs zero Hard issues, every Advisory acked, and a project format that is not newer than the app (§10).
  - **Final-bytes check:** after writing, the linter runs on the final bytes; any Hard result discards the files.
  - **When blocked:** S13 returns `ExportBlocked { reasons }`, which the UI turns into the "why" message.
  - **Inputs:** it never reads results loaded from disk (§10).
  - **Version data** goes only into `exports.ron` and the assembly-sheet footer, **never into SVG bytes**. The `exports.ron` hash covers the SVG bytes only, so a release doesn't trigger false "geometry changed" banners.
- **Tile reuse:** S10's upstream input is a content hash of the clipped tile geometry (≈ 0.2 µs per key plus GB/s throughput [✓]), the sanctioned exception to "never hash geometry" [D]. Hashing runs in a worker (§5).
- **Invalidation is derived, never hand-written** (`invalidate.rs`; `cargo xtask invalidation-report` prints it). For example, a band re-roll on layer i recomputes:
  - S2(band) → S3–S4(i) → S7(i) → S9 and S14(i), and nothing of any other layer. The one exception: S3 of the layer behind, if that bridges loose pieces or has a back texture;
  - at Full LOD, in the background: S10 tiles and S10b of layer i, S5 and S8 of layer i and of every layer behind it, its S11 pairs, and S12.
- **No layer waits for another before it's written** (since M12; ADR-0008's update), so an edit costs its own layer, whichever it is. At Full LOD the S8s are the only chain left, one boolean a layer. The bench `chain` measures an edit to the front of seven (budget in ENGINEERING §7.1): 26 ms Coarse and 0.28 s Full, down from 1.0 and 2.5 s at M1.

## 5. Threads (ADR-0004)
```
UI thread (egui)  ── Msg::Ui (unbounded) ──▶  Coordinator thread  ──spawn──▶  Interactive pool (N−2, min 2)
      ▲                                          │  owns Document, undo ring,   Background pool (1–2 threads; low priority set by the shell's spawn_handler)
      │  Update (unbounded, tagged)              │  cache, in-flight map,       IO thread (shell: save, autosave, recovery, export write)
      └─────────────── + ctx.request_repaint() ◀─┘  issue sets                  Drop thread (frees evicted entries)
                         workers ── Msg::Done ──▶ (same inbound channel)        wgpu work runs in egui's paint callback
```
- **One inbound channel:** `enum Msg { Ui(Edit | Intent), Done(JobId, Result), Tick(now) }`. The UI, the workers and the shell's clock all send to it, so the coordinator never needs `select`.
- **Bounded work per message:** the coordinator does key computation, cache lookups and scheduling only, **≤ 1 ms per message**, measured by a tracing span with a debug assertion. Heavy work runs in workers:
  - S10 runs in two phases: a worker job "clip + hash tiles" returns tile keys, then the coordinator looks them up and schedules the misses.
  - Evicted cache entries are sent to the **drop thread**, so large deallocations never stall the coordinator.
- **Repaint:** the coordinator holds a **`Notify` handle**. In the app, this is a clone of `egui::Context`, and it calls `request_repaint()` **after every send**. In reactive mode an idle UI never polls on its own [✓].
- **Clock:** the shell sends `Msg::Tick(now)` once a second; the CLI sends one per command.
- **Pools:** the shell builds both rayon pools and passes them in. The app's background pool uses a `spawn_handler` that lowers thread priority (`thread-priority`, in `ll-app`) [D].
- **Updates are tagged:** `Update { topic, rev, lod, applied_edit_seq, payload }`.
  - **State topics** keep the newest `(rev, lod)`, with `Full > Coarse` at equal rev, so a coarse straggler never replaces a full result.
  - **Issues** come from the coordinator's **`IssueSet` per (layer, rev)**:
    - it merges quick, construct, full tiles (done/total), layer and glue issues, and dedups by `IssueId` (overlapping tile halos report the same issue once);
    - it publishes one topic ordered by `(rev, lod, completeness)`, and the UI shows "Checking 12/40".
  - **Layers whose keys didn't change** in a new rev are re-tagged "unchanged at rev r", so the UI never dims a layer that isn't stale.
  - **Events** are FIFO and never dropped: `Failed`, `Toast`, `ExportDone`, `ExportBlocked`, `EditAck`, `FixPreview`.
- **Revisions:** `ModelRev` is a **strictly increasing u64 assigned to every committed root**, including undo and redo; numbers are never reused.
- **Changes (`Msg::Change { seq, change }`: an edit, a draw, undo, redo, a check accepted or taken back, a star)** carry the window's number. **Each gets an `EditAck { seq, outcome }`**, where outcome is applied, no-op, rejected (stale `FixAction`, safe mode, newer format) or failed, **and a `Committed { seq, now }`**: the document as it is then with its undo history, also when nothing came of the change (§6, Optimistic UI).
- **Cancellation (per key, demand-driven):**
  - **Each in-flight key** has its own `Arc<AtomicBool>`.
  - **On a new rev,** the coordinator computes the **demand set**: the keys reachable from the new root at the scheduled LOD. It cancels only in-flight keys **outside** it, so work another layer still needs keeps running.
  - **A cancelled result** removes its `in_flight` entry and re-schedules its waiters if the key is still demanded.
  - **User cancels:** `Cancel(Scope)` (export, thumbnails) sets the tokens of that scope's keys.
  - **Latency:** cancellation takes about one unit (measured [✓]).
  - **Level of detail** (`Lod::{Coarse, Full}`):
    - LOD is an input to every stage key from S2 on.
    - While dragging, the coordinator schedules Coarse (Finalize pass-through, no S10/S10b); on gesture end, Full.
    - **A look that's begun during a drag is finished and shown** before the next one starts, on the newest rev by then. Starting again at every change would show nothing until the mouse stood still. Work the newer rev doesn't need is cancelled as soon as the look is out.
    - **With more than one layer to make, a Coarse look comes before the Full one** outside a drag too: it takes about a quarter to a half of the time. The UI never lets it replace a Full result of the same rev.
    - S10, S10b, S12 and S13 accept only Full.
    - Coarse entries are never pinned.
- **Another document in the same engine** (`Msg::Open { document, rev, gesture }`): the New piece window looks at one piece after another this way, sharing the cache; Create hands its engine to the editor with the piece, so nothing is worked out twice. The document starts without undo, at a rev above any used so far.
- **The coordinator owns the cache; workers never touch it.**
  - The coordinator schedules a stage only when all inputs are present (topological order), passes the inputs as `Arc`s, and inserts the outputs.
  - The cache has no locks, so it can't be poisoned [✓ the round-15 deadlock is designed out].
  - **Beside it, `ll_gen::recent` keeps the last few results of the slowest steps inside a pattern** (a reaction–diffusion field, a relief's land), so the layers of a piece share one instead of each making it. Each is a pure function of its key: nobody can tell a result that was kept from one made again. The shelf has a lock of its own, held only to find an entry, and a panic while one is made leaves it to be made again.
- **Panics** [✓ behaviour verified]:
  - **Workers:** `catch_unwind` inside every `pool.spawn` closure; the panic comes back as `Msg::Done(job, Err(Panicked))`. A pool `panic_handler` logs as a backstop.
  - **Coordinator:** each message is handled inside `catch_unwind(AssertUnwindSafe(|| handle(&mut state, msg)))`. On panic:
    - it **clears the cache** (content-addressed, so only time is lost);
    - it rolls back to the **last root that received a rev**;
    - it drops that message's in-flight entries and acks the failed edit's seq as `failed`;
    - it posts "Something went wrong applying that change. [Report]".
  - **Safe mode:** after **3 panics in 60 s** the coordinator enters safe mode. Edits are rejected; save and export of the project file are allowed; a banner asks the user to save and restart.

## 6. Model, edits, undo (ADR-0005)
- **The model is immutable `Arc<Project>` with structural sharing** (`Arc` per piece, layer, band, import). An edit builds a new root, sharing untouched subtrees.
- **Undo = a ring of `Arc<Project>` roots** (cap 200).
  - Roots share structure, so the cost is the changed parameters plus `Arc` bumps.
  - Imported blobs are shared, never copied.
  - **Acks and history live in `Document`, outside the ring.** Ctrl+Z never changes checks; `Unack` reverses a check.
- **History** (`ll_model::history`) has the designs a draw put in place and those it replaced: `Change::Draw(edit)` is an edit that notes both, used for Shuffle, a variation and an earlier design taken back, and for nothing else.
  - A `Design` is the piece, its recipe and `made`. Two are the same if their layers, outline and light are: what's under Make, the assembly, the locks and the layers' names don't count.
  - `Edit::Restore` puts one in place of the piece's own, with the piece's own Make and assembly, and its locks and its layers' names while it's the same style.
  - `Change::Star` keeps one. It doesn't change the piece, so it has no undo step and no new rev, and works nothing out again.
- **A piece is made again from its recipe, around what you changed** (`ll_model::again`, `Edit::Remake`):
  - `Project::made` is the piece as the recipe made it. It's set by the first edit of a layer and dropped when the layers are as made again, so most projects have none. What differs from it is yours.
  - At another size, a length you set grows as the style's own does between the two sizes; one the style doesn't give grows with the piece; `SHARED` settings (rim, wall, hang hole) don't.
  - A drag of the size is one gesture, and each step of it starts from the project the drag began with (`edit::apply_since`), so going there and back leaves no trace.
  - `PutBack` puts a layer, a band, its draw or one setting back to `made`.
- **Layers in step** (`ll_model::drawing`): several layers' bands that are one drawing cut at several depths. They're of one family and one seed and say how many share it (`levels`; a relief's and a reaction–diffusion piece's are in step whenever they share a seed).
  - An edit about the drawing goes to all of them, and so does putting it back; a layer's own (its `level`, the hang hole, mostly the walls) to that one.
  - `levels` at 0 takes a layer out of line. Set to the others' again, it takes on what they share.
  - One that's locked holds them all, and layers that are new when the piece is made again take on what you changed about the drawing.
- **Choices** (`ll_gen::choice`): each style has a list of them (`Style::choices`), with a unit, limits, and what a draw may give. The recipe keeps only what was chosen; the style's code spreads it over the layers. A choice carries what holds the layers together: windows that nest, one ground for a relief.
- **Shuffle and locks:**
  - Shuffle draws the choices that aren't in `Recipe::kept` (`choice::others`), makes the piece, and draws again while it equals the one there is. `LockTarget::Seed` keeps a layer as it is.
  - Variations use the same draw, a step or two for each choice instead of a leap. The window makes them itself: eight take ≤ 2 ms (a Julia tunnel's < 0.1 s), each with the list of what it changed.
  - Their pictures are worked out apart from the open piece, on the threads that make Home's (§10).
- **Fix preview:**
  - **Computing it:** `PreviewFix` runs the fix **at coarse LOD on a scratch root** that is never committed.
  - **Result:** it returns `Update::FixPreview { issue, fix, base_rev, ghost }`. The UI discards it unless `base_rev` is the current rev, and labels the ghost "approximate".
  - **After `ApplyFix`,** the issue counts as resolved only after Full revalidation.
- **Gesture coalescing:**
  - each drag carries a `gesture_id`; the coordinator merges edits with the same id into one undo entry at `GestureEnd`
  - a typed value or an arrow-key step commits on lost focus or key-up as its own gesture
- **Optimistic UI:**
  - the window has a copy of the `Timeline` (document and undo ring; cloning is ≤ 200 `Arc`s) and makes every change in it at once, with the code the coordinator uses. The next frame shows it and the next change builds on it, however busy the engine is: an export holds the coordinator up for a moment
  - the coordinator's is the one that counts. The answer to the last change sent takes the copy's place; one that's behind (a lower `seq`) is passed over. A change that failed there is gone here too
  - within a frame everything is about one document: the one shown moves on between frames
  - an export is written with the document it was asked for
- **Autosave:** every ~60 s (Preference) or on idle, the coordinator hands `(Arc<Document>, rev)` to the IO thread, which writes **only `project.ron`, `history.ron` and new `sources/` entries** to the recovery sidecar (§10).

## 7. Cache (ADR-0004)
- **Keys:**

  ```
  stage_key = blake3::keyed_hash(&STAGE_KEYS[stage], canon(Inputs with upstream outputs replaced by their keys, ENGINE_FINGERPRINT, lod))
  ```

  - `STAGE_KEYS[stage] = blake3::derive_key("ll-studio/<stage>/v<STAGE_VERSION>", b"")` [✓ API].
  - The canon framing (§3) keeps keys unambiguous when the number of upstream keys varies.
- **Store:** **one byte-weighted cache owned by the coordinator thread** (`ll-engine::cache`): `BTreeMap<Key, Entry>` plus a `BTreeMap<tick, Key>` recency order, a running byte total, a pinned set, and an evict-to-budget loop that skips pinned keys. It is deterministic and has no hashing and no dependency. Evicted values are returned for the drop thread. (M1: chosen over wrapping the `lru` crate, which offers neither byte weights nor pinning; ADR-0004.)
  - `quick_cache`'s sharding silently refused large entries [✓], so it is not used.
  - **Weight** = bytes owned by the entry. An evicted entry still shared elsewhere frees nothing until those references drop, hence the 2× headroom (§8).
- **Which stages are cached is defined only by the "Cache" column in §4:**
  - **pin:** pinned for the current rev at Full LOD;
  - **✓:** cached unpinned, evicted first;
  - **✗:** always recomputed.

## 8. Memory budget (targets; measured in M1–M2)
| Item | Estimate |
|---|---|
| Lace layer polygons (20k faces) | ≈ 16 MB per checkpoint output |
| S2 half-edge arrangements | ≈ 5–20 MB per layer [V: measure in M1] |
| 4 polygon checkpoints (S2, S3, S4, S7) × 7 layers | ≈ 450–600 MB |
| Canvas meshes (S14), 7 layers | ≈ 60–130 MB CPU (GPU copies separate) |
| S10 tile cache | ≤ 128 MB |
| Thumbnails | ≤ 64 MB |
| Undo ring (200 roots, shared) | < 20 MB, excluding imports |
| **Default cache budget** | **1.5 GB** (Preference "memory cache"; minimum 768 MB, cap 4 GB, and never more than 25% of installed RAM). That is ≈ 2× the pinned working set, because the current rev's pins and the in-flight rev coexist during a drag |

## 9. Canvas rendering (ADR-0002)
- **Normal path from M2a:**
  - Layer meshes (S14) are uploaded **once** to persistent wgpu buffers (`ll_render::flat::Flat::set_meshes`) and drawn into an off-screen picture that egui shows as a native texture.
  - **What's scored or engraved** is a mesh of its own on its layer (`Skin::Burnt`, in 3D `Finish::Burnt`): the wood's colour browned (`ll_render::burnt`), hidden by whatever hides the layer, and throwing no shadow. In 3D it's a face 0.1 mm above the wood (`ll_mesh::face::laid`).
  - Pan and zoom only change a uniform and a few numbers per item, and the picture is drawn again only when something in it changed.
  - The small pictures in the layer list come from the same meshes and the same renderer.
  - **The window's device is for the window's thread.** Before its surface changes size, wgpu waits for that device to come to rest, and gives up if another thread hands it work meanwhile [✓ source, wgpu-core 30 `surface_configure`]. The makers of small pictures (§10) have one of their own (`ll_render::apart`). In a finished build a refused call is noted and told (`App.undrawn`); while developing it panics.
  - `Shape::Mesh(Arc<Mesh>)` is copied every frame, so it is **only** for small overlays [✓].
- **Overlays** (selection, issue pins, names, grain arrows, fix-preview ghosts) are egui shapes over the picture.
- **GPU choice:** see UI_DESIGN §9 (Automatic → `PowerPreference::None`; explicit choices via the adapter selector; applies after restart).
- **OpenGL (glow) fallback:** on wgpu failure, the app restarts with glow and draws **coarse-LOD** `egui::Mesh` layers. 3D is disabled; there is no second 3D renderer.

## 10. Versions, project file, recovery (ADR-0006)
**Three version axes:**

| Axis | Form | Bumped when | Shown in |
|---|---|---|---|
| **App** | SemVer, from `[workspace.package] version` (`CARGO_PKG_VERSION`) | by `just release` only (ENGINEERING §12) | About, `--version`, changelog |
| **Formats** | `CURRENT_FORMAT` and `MIN_READABLE_FORMAT` per file kind (project; each profile kind), **all in `ll-model/src/format.rs`** | any schema change, **only in MINOR releases**; each bump adds a migration and a fixture file | changelog "Files and profiles" |
| **Engine fingerprint** | computed at runtime (`OnceLock`) as blake3 of: the `build.rs`-generated versions of **`GEOMETRY_CRATES`** (`i_overlay, i_float, i_shape, i_tree, i_key_sort, i_triangle, libm, spade, usvg, kurbo, rstar`; one list in `crates/ll-engine/geometry-crates.txt`, shared with the xtask; `i_key_sort` added by T9, ADR-0003), the sorted table of every `STAGE_VERSION`, `CANON_VERSION` and `RNG_ID`. Shown as **8 hex characters** | automatically | About, `--diag`, `exports.ron`, assembly sheet footer, changelog release header |

- **Build id** = app version + git hash, with `rerun-if-changed` on `Cargo.lock`, `.git/HEAD` and the current ref file. **Dirty-tree and debug builds never read or write persisted geometry.**
- **Own-code geometry changes must bump `STAGE_VERSION`.** CI enforces it (ENGINEERING §6.1, `xtask check-stage-versions`).
- **Persisted results carry the build id** and are discarded on any mismatch. **Export never uses persisted results.**

**`.llproj` = a zip container:**

| Entry | Contents |
|---|---|
| `project.ron` | the project model: human-diffable, migrated |
| `history.ron` | starred history entries + acks (migrated with the same `Piece` migrations) |
| `sources/` | imported SVG, audio, CSV, verbatim |
| `exports.ron` | per exported file: hash of the SVG bytes, app version, project format, engine fingerprint, date |

- **No geometry inside the zip.** Derived geometry goes to the **per-user cache directory** (`<cache dir>/<project id>/<build id>/geometry.postcard`). It is written on explicit save, capped (Preference "disk geometry cache", default 512 MB, LRU across projects), discarded on a build mismatch and never migrated.
- **Small pictures** of projects, samples and styles aren't in the zip either (`ll_io::shelf`, `ll-app/src/app/pictures.rs`):
  - They're PNGs in the user's cache folder: `~/Library/Caches/LL Studio/pictures` on a Mac, `%LOCALAPPDATA%\LL Studio\pictures` on Windows, `~/.cache/ll-studio/pictures` elsewhere. Anybody may clear it; they're made again.
  - A picture's name is a digest of the project file's bytes, the engine's fingerprint (every stage version) and a number for how pictures are drawn. So a stale one can't be shown, and a project sent by somebody else gets a picture too.
  - The folder is kept under 64 MB, about 250 pictures; those looked at longest ago go first.
  - The variations' and the earlier designs' are made the same way, from the design, the wood's limits and the tones, and never put in the folder: the last 32 are in memory.
- After an engine change, a reopened project whose regenerated SVG bytes differ from `exports.ron` shows: "Geometry changed since your last export (engine updated). Review before cutting."
- **Compatibility promise** (project files **and** user profile files):
  - **Before 1.0:** an app opens every format ≥ `MIN_READABLE_FORMAT`, which each MINOR release sets to the first format of the previous minor, and migrates it. Older files get a message naming the release that can open them.
  - **From 1.0:** every format written by 0.4.0 or later opens within the same MAJOR. Dropping one needs a new MAJOR.
  - **A newer format** opens **read-only, if it parses**, with a banner, and **export is blocked** (`ExportBlocked::NewerFormat`), because ignoring unknown fields could change the cut. If it doesn't parse: "Made with LL Studio ≥ X.Y."
- **Atomic writes:**
  - temp file in the same directory, `fsync`, rename;
  - **Windows:** rename retries with backoff (5 tries, ≈ 2 s);
  - on final failure a dialog says why and offers Save as; the piece stays open and unsaved.
- **Never over someone else's work (built in M12 A, `ll-app/src/app/document.rs`):**
  - The window keeps its project file's path and the bytes it last read or wrote (`io::ProjectFile`). Save compares them with the file and asks before replacing one that changed. A path that isn't the piece's own is never replaced without asking.
  - What's unsaved is what differs from the last save: the root `Arc<Project>` isn't the one saved, or the acks aren't. Undo gives back the same `Arc`, so undoing to the saved state leaves nothing to save.
  - Every way in hands an `Opening` to `open_piece`; every way out is a `Leave` through `leave_for`, which asks first and goes only once the save has been written.
- **Exports (`ll_io::exports`):** each piece writes to a folder of its own. A list there (`.ll-studio-export`, RON) holds each file's blake3 hash, so exporting again replaces or clears only what LL Studio wrote and nobody changed; a changed file is kept as `NAME (yours).ext`. An export that fails part-way clears nothing.
- **The recipe (`ll_model::recipe::Recipe`, `Project.recipe`):** the style and settings a piece was made from, in the project. `ll_gen::style::make` turns it into a `Piece` (one function for New piece, the live Piece section and the app's samples), and `Edit::Remake` changes both as one undo step.
- **Recovery and multiple windows:**
  - Sidecars live in `<recovery dir>/<project id>/` with a **`lock` file** (pid + heartbeat refreshed on every `Tick`).
  - Recovery offers **only sidecars whose lock is stale** (heartbeat > 10 s old and pid not running). A second running window never sees the first one's live autosave as a crash.
  - A clean exit removes the sidecar; discarded ones move to `discarded/` and are kept 7 days. Quitting with unsaved work (Cmd Q never asks) autosaves and drops only the lock, so the next start offers it at once.
  - Opening a project that another window holds shows "Lotus Mandala is open in another LL Studio window. [Switch to it] [Open read-only]" (not built yet; until then the check for a changed file stops one window replacing the other's save).
  - Untitled projects get a project id on creation.

## 11. Slider drag: sequence
```
UI: drag starts (gesture g)  → Edit::SetParam{…, gesture: g, seq: s} ×N (every frame the value changes)
Coordinator: coalesce (latest value per param) → new root, rev r → demand set → cancel in-flight keys outside it
           → derive dirty keys from the DAG → schedule Coarse stages in topo order on the interactive pool
Workers:   compute units; check their key's token; send Msg::Done → coordinator inserts → Update{LayerMesh(L), r, Coarse, s}
UI:        shows the newest (rev, lod) per topic; widgets show the window's own copy, which has every change already; canvas dims stale layers only
UI: drag ends → GestureEnd(g) → Coordinator: commit one undo entry; schedule Full stages + ValidateQuick;
           background: Reveal, tile hashing → ValidateFull, ValidateLayer, Glue, Nest, thumbnails (IssueSet shows "Checking n/m")
```

## 12. ViewModel (project window)
```rust
pub struct ViewModel {
    pub rev: ModelRev, pub saved_rev: Option<ModelRev>,      // dirty = Some(rev) != saved_rev
    pub applied_edit_seq: u64,
    pub document: Arc<Document>, pub path: Option<PathBuf>, pub restored_from: Option<AutosaveStamp>,
    pub read_only: Option<ReadOnlyReason>,                   // NewerFormat | OpenElsewhere
    pub layers: Vec<LayerView>,                              // layered forms
    pub items: Vec<ListItemView>,                            // right-list items from the form's provider
    pub selection: Selection,
    pub issues: Arc<IssueSetView>,                           // merged, deduped, with completeness "12/40"
    pub estimates: EstimatesView,                            // sheets, time per sheet, utilisation; cost only if enabled
    pub calibration: CalibrationView,                        // per (machine, stock): tested ✓ date / estimated, pending test cuts, warning skips
    pub sheets: Option<Arc<SheetsView>>,                     // incl. grain arrows and per-sheet op settings (speed × passes per op)
    pub export_plan: Option<Arc<ExportPlan>>,                // file list, groups, Cut-it steps with per-sheet settings, block reasons, progress, result
    pub fix_preview: Option<Arc<FixPreview>>,
    pub jobs: Vec<JobProgress>, pub toasts: VecDeque<Toast>,
    pub mode: CoordinatorMode,                               // Normal | SafeMode
}
```
- It is rebuilt only when updates arrive (cheap `Arc` clones), and panels read it immutably.
- `LayerView` holds a GPU mesh handle, a thumbnail texture id, an issue count, its `(rev, lod)` and a stale flag.
- `ListItemView { id, label, thumb, count, issue_count, badges }`.
- Locks are read from `document.project.piece.locks`.

### 12.1 ShellState (outside any project; owned by the shell, persisted by `ll-io`)
```rust
pub struct ShellState {
    pub screen: Screen,                                   // Home | FirstRun(step) | Project(ProjectId) | Calibration | Preferences
    pub recent: Vec<String>,                              // paths opened or saved, newest first; names, dates and pictures come from the files
    pub first_cut_dismissed: bool,                        // the rest is read off: ① the wood in use is Tested, ② and ③ their pieces' export folders exist
    pub pending_tests: Vec<PendingTestCut>,               // started (file saved) without results
    pub prefs: Preferences, pub profiles: ProfileIndex,
    pub recovery: Vec<RecoveryCandidate>,                 // stale-lock sidecars only (§10)
    pub gpu: GpuChoice,                                   // applied at next start (UI §9)
}
```
- Shell intents (`OpenRecent`, `DismissFirstCut`, `SetPreference`, `Restore`/`Discard` recovery, `SaveProfile`) are handled by the shell. Profile and calibration writes go through `ll-io` on the IO thread.
- An open project then receives `Edit`/`Intent` through its coordinator.
