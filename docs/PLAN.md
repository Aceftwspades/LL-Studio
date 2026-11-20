# layered-laser — Plan v3

Status: **draft for review round 4.** It restructures v2.1 (signed off after
rounds 1–3, archived as `PLAN_v2.1_archive.md`) around the owner's decisions
of 2026-11-20:
- **3 mm wood on a diode laser** is the primary target
- the app is a **pattern generator** first, with generic workflows (bring-your-own layers, scenes) after
- it is a **Rust** application
- it lives in a **separate repo** under **MIT OR Apache-2.0**

Research: `RESEARCH.md` (Part 2 covers patterns, themes and Rust). History:
`REVIEW_LOG.md`.

## 1. Product
A desktop app (Windows first) that generates **layered geometric pattern
art**, such as mandalas, vortices, Islamic stars, Voronoi lace, Truchet and
waves. Patterns can be clipped into silhouettes ("mandala animals").

The output is **LightBurn-ready SVG**, guaranteed to cut and assemble on a
diode laser in 3 mm wood, with a frame or rim, spacers, nesting, cut-time
estimate and assembly sheet.

The generic workflows from v2.1 (bring-your-own layers, landscape scenes,
topo, photo) stay on the roadmap after the pattern core.

**Differentiator:**
- Existing pattern generators target plotters or engraving.
- Existing layered generators produce output that "needs cleanup".
- This app produces **connected, DFM-validated, layered cut stacks** from parametric patterns, with deterministic seeds and per-layer control.

## 2. Primary user and machine
- **User:** a hobbyist or small seller on Windows using LightBurn.
- **Laser:** a 5–20 W diode (default profile: 10 W), 400×400 bed.
- **Material:** 1/8" (3.0–3.2 mm) birch plywood or MDF.
- **What a diode means for the design:**
  - 1–3 passes per cut
  - char and smoke staining, so masking tape is recommended
  - heat build-up in dense lace
  - tapered kerf
  - long cut times

  So cut-time and density checks are **first-class**, not polish.

## 3. Core concepts
```
Stack = Outline × Pattern(s) × LayeringOperator × Construction × Material
```
- **Outline / silhouette.** The overall shape and rim: circle, square, hexagon, heart, moon, star, arch, or an **imported single-outline SVG** (an animal silhouette, for example). The rim width is ≥ max(w_e, frameLand).
- **Pattern.** Emits a **planar line graph** G (vertices plus edges with straight or arc segments), optionally plus **solid regions** (filled faces or motifs) and **open-band strokes**. Layer material is:

  `M = (buffer(G, wall/2) ∪ solids ∪ rim) ∩ outline`, with holes = the faces of G.

- **Layering operator.** A function `(pattern params, layer index i, N) → per-layer params`. It may also emit a window/mask per layer.
- **Construction.**
  - **Spaced:** spacers between layers; every layer is one connected sheet.
  - **Glued sheet:** layers glued face to face; every layer is one connected sheet, with a glue-contact requirement.
  - **Glued relief** (islands allowed, supported from below) comes later, with topo and relief.
- **Element provenance.** Every polygon keeps `{element id, source, protected}` until export, so the DFM damage report can name which motif changed.

### 3.1 Why the graph representation
| DFM rule | How the graph representation enforces it |
|---|---|
| Wall width | = `wall` by construction; the generator guarantees wall ≥ w_e |
| Connectivity | graph connectivity to the rim, decided before geometry exists |
| Min hole / drop-out | a face is filled solid when its inscribed radius < g_e/2 or its area < holeMinArea |
| Inner corners | round joins of radius ≥ kerf |
| Duplicates | impossible: one union per layer |

## 4. Pattern families (v1 and later)
| Family | v1? | Algorithm | Notes |
|---|---|---|---|
| **Mandala / rosette** | ✅ | n-fold wedge (n = 6…24), ring bands, motif per band from a band-motif library (petal, arc lattice, teardrop, scallop, dot ring, star ring), mirror in wedge | the bestseller |
| **Vortex / tunnel** | ✅ | concentric copies of the outline shape (polygon, circle, rounded square) | rotation and scale progression per layer |
| **Voronoi lace** | ✅ | spade Delaunay → Voronoi; Poisson seeds; Lloyd k iterations; optional density field | "organic" family |
| **Truchet** | ✅ | square or hex grid, quarter-arc / diagonal tiles, seeded orientation | edge-midpoint matching guarantees continuous curves |
| **Islamic star** | ✅ | Hankin polygons-in-contact on regular tilings (4.4.4.4, 6.6.6, 3.6.3.6, 4.8.8) with contact angle θ; Kaplan's construction | strapwork walls; θ is the main parameter |
| **Waves / contours** | ✅ | fBm noise isolines (marching squares) or sine-sum | "ocean" and "topo-lite" |
| Celtic interlace | M5 | grid knot algorithm, crossings tagged over/under | uses the interlace operator |
| Guilloché / spirograph | M5 | hypotrochoid and rose curves as bands ≥ w | |
| Penrose P3 | M5 | deflation | |
| Art deco | M5 | sunburst, fan, stepped band, chevron primitives | |
| Reaction–diffusion | M6 | Gray–Scott raster → marching squares | |
| L-system foliage | M6 | turtle → tapered bands | |

Every family must pass the **generator contract** (§6.6). Its output is
DFM-valid for the active material over the full parameter range, and the
UI clamps parameters to that range.

## 5. Layering operators
| Op | v1? | Per-layer effect | Typical use |
|---|---|---|---|
| **Deepen** | ✅ | wall width grows toward the back (front = w_e, back = w_e + (N−1)·step), or faces shrink | classic carved mandala, bevel look |
| **Window reveal** | ✅ | pattern kept only outside window W_i; W shrinks toward the back (front largest); inside W_i the layer is open; back layer solid or with a centre medallion | stepped well toward the centre |
| **Transform progression** | ✅ | rotate by i·Δθ, scale by sⁱ about the centre | vortex, spiral |
| **Parameter sweep** | ✅ | any numeric parameter interpolated over layers with an easing curve (Lloyd iterations, contact angle, noise z, density, phase) | organic depth |
| **Family stack** | ✅ | different family/params per layer | coarse back, fine front |
| Silhouette mask | ✅ (as Outline) | every layer clipped to the silhouette; optional per-layer silhouette inset | mandala animals |
| Field mask | M6 | pattern ∩ {h ≥ τ_i} | pattern carved into topo |
| Interlace | M5 | over-strands on layer i+1, under-strands on layer i, at crossings | Celtic |

**Reveal rule for patterns.**
- Visible reveal comes from the operator step: wall growth/2, window inset, or rotation displacement at the rim.
- The validator checks the visible set V_i (§6.5).
- The UI shows the minimum step that achieves the material's r.
- Pattern default r = **2.0 mm** and scene default r = 3.0 mm. Both are [V], to be settled by the coupon reveal test.

**Back layer.** A solid backer (optionally engraved with a centre motif) is
art layer 1. N counts art layers only; the back panel for hanging is an
accessory.

## 6. Geometry engine (carried over from v2.1, adapted)
### 6.1 Principles
- **Integer geometry.** Coordinates are **i32 at 1 unit = 1 µm** (±2.1 km range), using **i_overlay** for booleans and offsets ("outline"/buffer), behind a `Geom` trait so the clipper2 crate is a drop-in fallback.
- **Snapping.** All generator output is snapped to the grid before booleans.
- **Curves.** Arcs and Béziers are flattened with **kurbo** to 0.01 mm tolerance. Export writes polylines at 3 decimals; arc/Bézier export comes later, with ε added to the constraints.
- **Coordinates:** SVG convention (y-down, origin top-left).
- **Faces:** the laser scores the **top face = front**.
- **Kerf-aware thresholds** on design geometry:
  - `w_e = w + kerf`
  - `g_e = max(g − kerf, kerf)`

  The validator checks the true post-kerf geometry (offset −kerf/2).
- **Order:** generate → snap → clean → construction processing → simplify (0.01 mm) → snap → **validate** → write.
- **Tolerance:** every emptiness test means empty after erosion by δ = 0.05 mm.

### 6.2 `classify()` and `clean()` (the safety net; generators should already be valid)
```
classify(A, t):
  O = open(A, t/2);  R = open(A \ O, δ)                    // drop µm perimeter slivers first
  for each component c of R:
    contacts = components of c ∩ dilate(O, ε)  (ε = 2 µm); reach = max dist inside c from contacts
    cusp       : |contacts|==1 ∧ reach ≤ t ∧ c inside a vertex's corner wedge
    island     : |contacts|==0     neck : |contacts|≥2     protrusion : |contacts|==1 ∧ ¬cusp

clean(A):
  PASS 1 (may remove): island/neck/protrusion → remove (protected → thicken); cusp → keep;
                       gap analysis on (Outline \ A) with g_e: narrow gap → fill
  PASSES 2..4 (ADD-ONLY): new width violations → thicken; new gap violations → fill; never remove
  thicken(c) = (c ⊕ disk(w_e/2)) ∩ (A ∪ Free), Free keeps neighbour gaps ≥ g_e; impossible → HARD error at c
  holes < holeMinArea filled
```
- Area is monotone after pass 1, so the loop terminates. Hitting the cap ends in a hard error at a highlighted location.
- **Damage report:** for each element, `damage = e ∩ (before △ after)`. Damage to a protected element triggers regeneration or a hard error. Other damage is listed with a highlight.
- User overrides go through the same pipeline, with a diff and accept/revert.

### 6.3 Validators (tiered)
- **HARD** (export blocked):
  - a layer not a single connected sheet (spaced / glued-sheet)
  - unsupported islands (relief)
  - open cut paths
  - sheet/stack fit
  - labels outside hidden zones
  - duplicate assertion
- **ADVISORY** (acknowledge to export; acknowledgements stored): width, gap, reveal, bridge/neck strength, acute corners, **density/heat**, **glue contact**, **cut time over budget**.
- Generated art must pass all checks, including advisory. Imports run report-only.

| Check | Method |
|---|---|
| Width | `erode_δ(P \ open(P, w/2)) = ∅` on post-kerf P, cusps allowed via shared `classify()` |
| Gap | same on the complement within the outline |
| Neck strength | necks from `classify()`; width ≥ w·max(1, k·L/L₀)^p; p = 1 and k fitted from the coupon bridge ladder; L₀ = bridgeSpanFactor |
| Reveal (visible set) | `V_i = M_i \ ∪_{j>i} M_j`; `erode_δ(V_i \ open(V_i, r/2)) = ∅` except zero-reveal-tagged edges |
| Connectivity | PolyTree: exactly one outer ring per layer (sheet modes) |
| Glue contact (glued sheet) | area(M_i ∩ M_{i+1}) ≥ c·area(M_{i+1}) (c default 0.25) **and** contact present in each of 4 quadrants/sectors |
| Drop-outs | waste holes < holeMinArea: filled by the face filter, or flagged on imports |
| Acute corners | spikes < 30° flagged; inner radius ≥ kerf |
| **Density / heat** | cut mm per cm² over a sliding 20 mm window > threshold (diode preset) → warning plus a suggested lower density or larger walls |
| Cut time | trapezoidal acceleration model × passes; per-sheet and total vs a user budget |

### 6.4 Hidden region, spacers and frame (spaced mode)
- `Hidden_i = ∪_{j>i} deflate(S_j, d_ij·tanθ)`, θ = 30°, where d_ij = Σ gaps + Σ sheet thicknesses between i and j.
- **Rim/frame progression:** the front window is largest and windows shrink toward the back (a stepped rim). The front rim border must be ≥ frameLand + d·tanθ.
- **Spacers:**

  | Option | Notes |
  |---|---|
  | **Kit** (default) | strips or pads nested in offcuts, all hidden behind rims |
  | Rings | waste % shown |
  | Foam | documented |
  | Blocks | documented |

  Gap depth is snapped to multiples of measured thickness for wood spacers.
- **Labels:**
  - single-stroke font, scored, only in hidden zones; glue zones reserved first
  - **the front layer is never labelled**
  - user-facing numbering **1..N back→front** everywhere (labels, file names, assembly sheet)

### 6.5 Glued sheet mode
- Layers stack face to face with no spacers.
- Hidden region = `deflate(M_{i+1}, margin)`, which hosts labels and glue.
- **Locator scores:** the outer boundary of layer i+1, inset 0.75 mm, scored on layer i.
- An optional centre pin (a dowel through the centre medallion), whose diameter comes from the coupon peg fit.
- Optional outline jig.

### 6.6 Generator contract tests
For each family × operator:
1. proptest over the full clamped parameter space and seeds: the output passes every HARD and ADVISORY validator for each material preset
2. determinism: same seed and params give a byte-identical SVG
3. performance budget: under 1 s per layer at 400 mm on the reference laptop

## 7. Output (unchanged LightBurn contract)
- **Colours:** 00 `#000000` engrave, 01 `#0000FF` score, 02 `#FF0000` cut, emitted in run order.
- **SVG structure:**
  - mm width/height, viewBox 1 unit = 1 mm
  - `<path>` only, absolute coordinates
  - no transforms, `<use>`, clip, `<text>` or CSS
  - `fill="none"` and an exact stroke colour
  - cut paths closed
  - start nodes in hidden zones where possible
- **Sheet SVGs (primary):**
  - nested per **finish group**
  - skyline packer, 0/180° rotation (grain)
  - gap = kerf + 2 mm, margin 5–10 mm
  - copies count
  - offcut filling with spacer-kit parts
- **Also exported:**
  - per-layer SVGs
  - accessory SVGs (spacer kit, back panel, doubled hanger plate, jig)
  - **overlay PNG only**
  - assembly sheet (HTML)
  - proof export (cardboard)
  - project file
- **File names:** `01_L7of7-FRONT_sheetA_walnut.svg` (cut order first, then layer).
- **Cut order:** front layer first.
- **LightBurn template:** the user saves a template project with the 3 layers in M0. The assembly sheet lists coupon-derived settings.
- **Re-check:** the M0 import spike is re-run against new LightBurn releases.

## 8. Preview
- **Vector canvas:** pan and zoom, egui meshes tessellated from the polygons.
- **Shadow preview:** tiny-skia raster on a worker thread, with per-layer cast shadows offset by d·tan(elevation) along the light azimuth.
  - Modes: species/stain plan, unpainted, **backlit** (sheet-count luminance, for the LED mandalas trend).
- **Per-layer solo/peek:** show one layer, or the stack with the front k layers hidden.
- **Overlays:** hidden region, DFM issue markers (click → zoom → fix button).

## 9. Material presets (diode first; provisional until coupon)
| Preset | kerf | w | g | r (pattern) | passes | default N |
|---|---|---|---|---|---|---|
| **1/8" birch ply, 10 W diode** (default) | 0.15 (tapered) | 2.0 | 1.5 | 2.0 | 2 | 7 |
| 3 mm MDF, 10 W diode | 0.15 | 2.0 | 1.5 | 2.0 | 2–3 | 7 |
| 1/8" birch ply, 20 W diode | 0.18 | 2.0 | 1.5 | 2.0 | 1 | 7 |
| 3 mm ply, CO₂ | 0.30 | 2.5 | 2.0 | 2.0 | 1 | 7 |

Each preset records speed/power per operation (from the coupon) and machine
acceleration/max speed (for the time model).

**Coupon:**
- M0 mini version: kerf comb, width/gap ladder, bridge ladder, reveal test.
- Full version in M2: adds drop-out series, peg fits, acute spikes, a **dense-lace heat patch**, label legibility and measured-thickness entry.

## 10. Rust architecture
**Cargo workspace:**
```
crates/
  ll-geom      integer polygons, i_overlay wrapper (Geom trait), offsets, classify/clean, validators
  ll-pattern   pattern families, layering operators, silhouettes, seeded RNG (rand_chacha)
  ll-stack     construction (frame/rim, spacers, hidden region, labels), nesting, BOM/time model
  ll-export    SVG writer + contract linter, assembly sheet (HTML), overlay PNG (tiny-skia), project file
  ll-import    usvg-based silhouette import (M2) and full BYO-layer import (M3)
  ll-cli       headless: `ll gen project.json -o out/`, `ll coupon`, `ll lint file.svg`
  ll-app       eframe/egui desktop app (Windows first; Linux/macOS builds free; web build later)
```
- **Pure core:** ll-geom, ll-pattern and ll-stack do no IO. Every stage is a pure function of (params, seed), memoised by a stable hash.
- **Concurrency:** compute runs on a worker pool (rayon) with generation-counter cancellation. The UI never blocks, and egui repaints only on new results.
- **Determinism:**
  - integer geometry
  - rand_chacha seeded per element, as `seed ⊕ hash(element path)`, so re-rolling one motif doesn't change the others
  - no HashMap iteration order in outputs
- **Project file:** versioned JSON with params, seed, overrides, acknowledgements, **resolved geometry** (compact encoding) and generator versions. Old projects reopen unchanged.
- **Testing:**
  - proptest invariants (§6.6)
  - golden geometry tests (symmetric-difference area) plus `insta` snapshots of the SVG
  - an SVG linter in CI
  - criterion performance benches with budgets
  - GitHub Actions on Windows and Linux
  - `cargo-deny` for licences and advisories
- **Distribution:** a single portable Windows `.exe` (GitHub Releases); an installer later.
- **Licence:** MIT OR Apache-2.0. All dependencies are permissive (RESEARCH §10).
- **Fonts:** single-stroke Hershey data with its attribution, plus SIL OFL fonts for personalisation text, licence files bundled.

## 11. UX (v1)
- **Left panel:**
  - Outline: shape, size in in/mm, or silhouette import
  - Pattern family plus 3–6 main parameters per family
  - Layering operator plus its parameters
  - Layer count
  - Material preset (measured-thickness field)
  - Construction (spaced/glued)
  - Spacer type
  - Finish plan
- **Shuffle:** seed history shown as thumbnails.
- **Per-layer table:** visible area, reveal, cut time, issues. Per-layer overrides of any parameter are a v1 stretch goal.
- **Advanced (collapsed):** kerf, w/g/r, island/hole limits, θ, bridge factors, density threshold.
- **Export dialog:** shows the BOM, sheets, time, cost and any advisory issues to acknowledge.

## 12. Milestones
| # | Milestone | Done when |
|---|---|---|
| **M0** | Spikes | `ll-cli` (minimal) writes a 3-part test sheet + mini coupon; LightBurn import verified (size, colours→layers, groups, inner-first, layer-list order); palette 05–28 recorded; user saves the LightBurn template; coupon cut on the user's diode → preset numbers recorded; **i_overlay offset/outline API verified** for round joins and integer precision |
| **M1** | ll-geom core | Geom trait + i_overlay impl, classify/clean, validators, SVG writer + linter, proptests green |
| **M2 → v1 "Pattern Studio"** | Patterns | mandala, vortex, Voronoi, Truchet, Islamic star, waves; operators: deepen, window, transform, sweep, family stack; outlines + silhouette import; spaced + glued-sheet; rim progression, spacers, labels; nesting + BOM/time; preview incl. backlit; assembly sheet; full coupon; Windows .exe |
| M3 | Generic: bring-your-own layers | full usvg multi-layer import (v2.1 §6.4 spec), report-only clean, tiered gate |
| M4 | Generic: landscape scenes | v2.1 §8 scene engine (coulisse, skylines, stamps), themes mountains/forest + sea; personalisation text |
| M5 | More patterns | Celtic interlace operator, guilloché, Penrose, art deco; seasonal theme packs |
| M6 | Fields | marching squares, topo, field-mask operator, reaction–diffusion, glued relief mode |
| M7 | Photo (assisted) | v2.1 M7 approach (ONNX via `ort` crate, Depth Anything V2 Small) |
| M8 | Polish | Bézier/arc export, no-fit-polygon nesting, generated `.lbrn2`, web build |

## 13. Acceptance for v1
1. **Automated:** 20 seeds × each family × each operator × each preset pass all validators. Tier-1 aesthetic warnings stay under their thresholds: invisible layer, uniform reveal, parallel-edge runs, density hotspots.
2. **Physical:** the owner cuts three v1 pieces (mandala deepen, vortex transform, Islamic window) on their diode. They must assemble without fixes, and each predicted cut time must be within ±25% of the actual time.
3. **Art:** blind review by the owner. At least 6 of 10 generated pieces are "would put on the table".

## 14. Risks
| Risk | Mitigation |
|---|---|
| Diode cut times make dense lace unprofitable | time model + density checks are first-class; "cut-time budget" control; coarser presets |
| Heat/char ruins thin walls on diode | density warning, coupon heat patch, wall minimum from coupon, masking guidance |
| Patterns look "computer-generic" | curated presets per family, band-motif library, family stacks, silhouette mode, aesthetic warnings, owner art review |
| i_overlay offset API gaps or precision | M0 spike; Geom trait allows the clipper2 fallback |
| egui limits for a polished UI | acceptable for v1 tool; core is UI-agnostic |
| Generator contract too strict, so params feel limited | clamp-with-explanation UI; advisory tier for experts |
| LightBurn version drift | re-run the M0 spike each release |
| Solo-dev scope | v1 = 6 families × 5 operators; everything else post-v1 |

## 15. Open questions for the owner
1. Repo name. Working name `layered-laser`; please create an empty GitHub repo so it can be pushed.
2. Is the 6-family v1 set right, or swap one (e.g. Celtic in, waves out)?
3. Bed size and wattage confirm: 400×400, 10 W?
4. Spaced (spacers) or glued, which do you build more?
