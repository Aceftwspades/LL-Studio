# layered-laser — Plan v3.1

Status: revised after **review round 4** (pattern art, Rust architecture with
crate benchmarks, diode fabrication). It also includes the owner's added
inspirations: seed of life, fractals, shaders, algorithms, sine waves,
kaleidoscopes, multi-layer, and edge-lit LED.

History is in `REVIEW_LOG.md` (rounds 1–3 were on scene-focused v2.1,
archived as `PLAN_v2.1_archive.md`). Research is in `RESEARCH.md`: Parts 1–3.

## 1. Product
A desktop app plus CLI, written in Rust and Windows-first, that generates
**layered geometric pattern art** for laser cutting:
- mandalas, sacred geometry, vortices, Islamic stars, Voronoi lace, Truchet
- fractals, shader-style SDF shapes, sine/Lissajous/moiré bands, kaleidoscopes
- optionally clipped into silhouettes ("mandala animals")
- **edge-lit acrylic and wood+acrylic hybrids** with a WLED segment map

Output is LightBurn-ready SVG that cuts and assembles correctly on a
**diode laser in 3 mm wood** (acrylic for edge-lit), with frame or rim,
spacers, nesting, cut-time estimate and assembly sheet.

Generic workflows (bring-your-own layers, landscape scenes, topo, photo) come
after the pattern core.

**Differentiator:** connected, DFM-validated layered stacks from parametric
patterns with *designed* layer-to-layer composition, deterministic seeds, and
per-band and per-layer control. Existing pattern tools target plotters, and
existing layered generators "need cleanup".

## 2. Primary user and machine
- **User:** a hobbyist or small seller using LightBurn on Windows.
- **Laser:** a 5–20 W diode (default 10 W), 400×400 bed.
- **Material:** 1/8" laser-grade birch ply or MDF; 3 mm cast acrylic for edge-lit.
- **Diode realities that drive the design:**
  - 1–3 passes
  - a tapered kerf, widest on the top face
  - a char halo
  - heat build-up in dense lace
  - incomplete cuts from ply voids or warp
  - long cut times
  - streaming limits on dense node counts

## 3. Core model
```
Stack = Outline × Composer(Layers ← Pattern/Motif emitters) × Construction × Material
```

### 3.1 Geometry emitters (round 4 changed this)
Every layer is `M = Outline_rim ∪ Solid − Holes`, built from these emitters:

| Emitter | What it produces | Notes |
|---|---|---|
| **Face arrangement** (primary) | a **noded planar arrangement** (half-edge structure: vertices, edges as lines/arcs, faces), with each face given a **fill policy** | policies: `open`, `solid`, `dot` (small hole in a solid face), `nested` (hole containing a solid inner motif joined by a stem ≥ w_e), `engrave` (solid with texture on op 00/01). An `open` face becomes a hole = face inset by wall/2 with corner radius rc (offset −(wall/2+rc), then +rc round). **Per-face, parallel, no global union**. Benchmarked at 0.31 s for a 20k-cell lace vs 5.2 s for stroking |
| **Motif algebra** | positive parametric motifs (petal, lancet, ogee, lotus double-petal, teardrop, paisley, dot, scallop, star), each **filled / outlined / inverted**, placed under symmetry and combined with booleans | the "positive motif in negative space" look of sellable mandalas; contract: every motif touches its band separator or neighbour with contact width ≥ w_e |
| **Variable-width bands** | tapered strokes and bands with width w(t) ≥ w_e, emitted directly as polygons | petals, guilloché, Lissajous, L-system branches |
| **Iso-field** | a scalar field (SDF expression, noise, reaction–diffusion) → marching squares → polygons | "shader" mode, contours |
| **Stroke** (fallback) | `buffer(open polylines, w/2)` | only for open bands or graphs without faces |

- **Non-crossing families** (Truchet, contours, concentric rings) declare a **2-colour fill policy**: alternate faces are material, plus rim or tile-corner bridges.
- **Generator contract:** the output is either a connected crossing arrangement, or it declares a fill policy that guarantees connectivity to the rim.

### 3.2 Composer (layer-to-layer design)
The **default is a role-based band composer**, not a single operator. The
default mandala recipe for N = 7:

| Layer | Role |
|---|---|
| L1 | solid backer in a contrast finish, optional engraved centre motif |
| L2 | coarse large-scale lattice |
| L3–L5 | each owns one ring band, moving outward; positive and negative motifs alternate; each layer rotated **π/n (half-wedge)** from its neighbour so petals interleave |
| L6 | finest detail plus the **scalloped or petalled outer edge** |
| L7 | front frame ring plus a raised **centre medallion** (spokes to the frame, or its own small layer) |

**Operators** are the building blocks recipes are made of:

| Op | Behaviour | Defaults / limits |
|---|---|---|
| Band assign | which bands and families appear on which layer | recipes |
| Window reveal | front window largest, shrinking toward the back | |
| Transform progression | rotate/scale per layer | Δθ default **π/n** for rosettes |
| Deepen | wall growth per layer | **≤ 3 layers per band**; warns at N > 4 because faces close (reveal 2 mm ⇒ +4 mm wall per layer) |
| Parameter sweep | with easing | Lloyd iterations alone is nearly invisible; prefer cell-size sweep |
| Family stack | a different family per layer | e.g. Islamic: strapwork front, filled alternating stars and kites behind in a contrast tone |
| Iteration depth | fractals, Seed→Flower of Life generations | auto-capped where the smallest feature < w_e |
| Iso-level | SDF/field: layer i = {f ≤ t_i}, perfectly nested | |
| Pitch/rotation offset | **physical moiré** in spaced stacks | |
| Interlace | over-strand forward | M7 |

**Re-roll granularity:** whole piece, per band, per element. Seeds are derived
as `blake3(seed ‖ path)`, so a re-roll changes only its own scope.

### 3.3 Proportion rules (mandala and rosette defaults)
- **Bands:** radii in a geometric progression (ratio 1.25–1.6) widening outward, with a thin plain **separator ring** between bands.
- **Fold count per band:** chosen so cell aspect (2πr/n ÷ band height) stays within **0.6–1.6**, which means n doubles in the outer bands. A fold multiplier per layer and band is available.
- **Rhythm:** dense and quiet bands alternate, with at least one quiet band. The focal centre differs from every band.
- **Curves:** arcs or G1-continuous Béziers only, never kinked polylines.

### 3.4 Symmetry wrapper (kaleidoscope)
Any motif emitter can be designed in a fundamental domain and replicated
under:
- **Dₙ / Cₙ** rosettes, for round pieces
- **p4m, p6m, p4, p6, p3m1** wallpaper groups, for rectangular pieces
- a cropping rule: **always crop on a symmetry centre**, never at random

## 4. Pattern families
| Family | Release | Key algorithm and defaults |
|---|---|---|
| **Mandala / rosette** | v1-α | band composer, motif library, proportion rules |
| **Seed / Flower / Fruit of Life, Metatron** | v1-α | arrangement of equal circles on a triangular lattice; layers = generations (7→19→37) or alternating solid lens petals |
| **Vortex / tunnel** | v1-α | **one frame-ring per layer** (polygon, circle or rounded square) with transform progression; optional Star-Illusion style |
| **Islamic star** | v1 | Hankin/Kaplan on 4.4.4.4, 6.6.6, 3.6.3.6, 4.8.8, **4.6.12, 3.12.12** with rosette transform (8/10/12-fold); θ snapped to each tiling's classic value (unlockable); star centred; optional double-line strap with a scored centreline |
| **Voronoi lace** | v1 | 2–4 Lloyd iterations; **rounded cell insets** (rc = 30–50% of inradius); wall scaled with cell size; density gradient to focal point; n-fold mirrored-seed "Voronoi mandala" |
| **Truchet** | v1 | square/hex tiles, 2-colour fill, corner bridges |
| **Guilloché / rose / Lissajous / sine bands** | v1-alg | crossing curve families as bands ≥ w_e (replaces "waves"); sine and moiré pitch-offset stacks |
| **Fractals** | v1-alg | Sierpinski, Koch rim, Apollonian gasket, Hilbert/Gosper; iteration per layer, auto-capped |
| **Shader / SDF** | v1-alg | small node graph: circle, box, polygon, star, line; union, smooth-union, subtract; polar repeat, grid repeat, mirror, twist; iso-level per layer; marching squares (0.1 mm grid), then simplify; soft-cornered look by nature |
| Celtic interlace, Penrose, art deco, L-system, reaction–diffusion | M7 | |

## 5. Construction modes
| Mode | Layers | Key rules |
|---|---|---|
| **Spaced** | wood sheets with spacers | each layer a single connected sheet; rim progression (front window largest); hidden region for spacers and labels |
| **Glued sheet** | wood sheets face to face | each layer a connected sheet; glue rule §6.5; jig + rotational key |
| **Backlit** | wood sheets + diffuser + LEDs behind | **no solid backer**; diffuser accessory; preview of the through-light set (holes open through every layer); "aligned through-hole motif" option |
| **Edge-lit** (v1-glow) | acrylic glow layers on an LED base | §5.1 |
| **Hybrid** (v1-glow) | wood lace layers + acrylic glow layers | wood rims and base hide the LEDs |
| Glued relief | islands supported from below | M7, with topo |

### 5.1 Edge-lit / hybrid rules
- **Material:** 3 mm cast acrylic (5–6 mm preset glows brighter).
- **Art:** **engrave (fill, op 00), not cut**, on the **back face**. The geometry is **mirrored** and the sheet flipped for viewing; this is the one sanctioned use of the `cutFace` mirror flag.
- **Glow-layer constraints** (advisory):
  - **Light-entry band:** no art within e_band (5 mm) of the LED edge; that edge is a straight cut (laser-cut acrylic edges are flame-polished).
  - **Falloff:** warn when art is more than d_max (60 mm, preset) from the light edge; offer **graduated engrave density** (sparser near the LEDs).
  - Prefer solid areas over fine lines on glow layers.
  - **Contrast:** two glow layers should differ in engraving type (line vs area), per sources.
- **Base:**
  - A generated wood box with **one LED channel slot per glow layer**.
  - Slot pitch ≥ strip width + clearance; the acrylic tab sits in its slot.
  - Wire exit, controller bay (ESP32 board footprint), and foil-tape and leakage guidance.
- **WLED export:** `wled_segments.json`. Each glow layer becomes a WLED segment (start/stop LED index from strip density × layer width, plus name), as a preset JSON for the owner's WLED setup. The exact JSON schema is verified against WLED source in M0 [V].

## 6. Geometry and DFM engine
### 6.1 Numerics and determinism
- **Coordinates:** i_overlay integer API (**pinned `=9.2.0`**; upgrades regenerate goldens), **i32 µm, range ±2³⁰ (±1.07 km)**.
- **Arithmetic:** all own area, cross and distance² maths in **i64** (i128 for products of products).
- **Round joins:** `ArcOptions.max_step = 2·acos(1 − tol/r)`, computed per radius (i_overlay steps by angle; its default of 45° gives octagonal caps). The clipper2 fallback is *not* drop-in, because its outputs differ, so goldens are per engine.
- **Floating point:** all transcendental maths in core crates goes through **`libm`**, enforced by clippy `disallowed-methods`.
  - Arcs are flattened by our own code, not kurbo.
  - Only `rand_core` raw u64 values are used, converted to floats by us.
  - spade's exact predicates are fine.
  - A **CI job compares SVG hashes on Windows vs Linux**.
- **Faces and kerf:** the top face is the laser side. Per preset: `kerf_top`, `kerf_bottom`, `char_halo`, and a "front = laser side / honeycomb side" option.
  - Width and reveal checks on the **front** layer use `kerf_top + 2·char_halo`.
  - Glue contact and fit features use `kerf_bottom`.
  - Thresholds: `w_e = w + kerf_eff`, `g_e = max(g − kerf_eff, kerf_eff)`.
- **Export simplification:** cut-layer polylines are simplified at **0.03–0.05 mm**. **Arc export (SVG `A`) comes in M2**, verified in the M0 LightBurn spike. Both cut node count and GRBL streaming stutter.
- **Order:** generate → snap → (clean) → construction → simplify → snap → validate → write. δ = 0.05 mm emptiness tolerance.
- **Provenance:** i_overlay `EdgeOverlay` per-edge data carries the element id.

### 6.2 `classify()` / `clean()` (safety net; unchanged spec from v2.1 §6.2)
- Sliver-filtered thin-part classification (island / neck / protrusion / corner-wedge cusp).
- Pass 1 may remove; passes 2–4 only add (thicken within the gap-safe Free region), else hard error.
- Damage report per element; protected elements regenerate or error.
- Runs **only in suspect zones** (§6.3).

### 6.3 Validators: tiered and performance-shaped
- **HARD** (export blocked):
  - layer not a single connected sheet (spaced, glued and backlit modes)
  - open cut paths
  - sheet/stack fit
  - labels outside hidden zones
  - duplicate assertion
- **ADVISORY** (acknowledge to export):
  - width, gap, reveal, neck strength, acute corners
  - density/heat, glue coverage, cut time
  - edge-lit falloff and light-entry band
  - aesthetic warnings
- **Budget:** a full 7-layer validation in **under 3 s** on the reference laptop.

| Check | Method (fast path) |
|---|---|
| Width / gap in lace | **face-wise**: wall width is guaranteed by the inset construction; gap = each hole eroded by g_e/2 is non-empty (also feeds the face filter); parallel per face |
| Width / gap elsewhere | `classify()` only in **suspect zones** (rim/silhouette clip band, motif booleans, iso-field regions, `clean()`-touched areas, imports), tiled with halo t, run in parallel; validator arc tolerance from δ (≈ 30 µm) |
| Reveal | **analytic per operator** (wall growth/2, window inset, rotation displacement), plus boolean spot checks on V_i in sampled tiles |
| Connectivity | exactly one i_overlay shape (outer CCW + holes) per layer |
| Neck strength | necks from `classify()`; width ≥ w·max(1, k·L/L₀)^p, with k and p fitted on the coupon |
| **Density / heat** | cut length × passes on a 1 mm grid → **summed-area table**; warn above ρ_max (provisional 30 mm/cm² per 20 mm window, 10 W ply), **plus wall-at-risk**: walls < 2·(char_halo + kerf_top) + 1 mm inside hotspots |
| Glue coverage | §6.5 |
| Cut time | §7.3 model × passes; per sheet and per layer vs budget |

### 6.4 Spaced-mode specifics (from v2.1 §7.1)
- Hidden region `∪_{j>i} deflate(S_j, d_ij·tanθ)`.
- Front rim border ≥ frameLand + d·tanθ.
- Spacer kit default, nested in offcuts.
- Labels: single-stroke font, scored, in hidden zones only, **front layer never labelled**, numbering **1..N back→front**.

### 6.5 Glued-sheet specifics (round 4 rewrite)
- **Glueable zone:** `G_i = erode(M_i ∩ M_{i+1}, squeeze 1.75 mm) − (area visible through holes of layer i+2 and up)`.
- **Rule** (advisory): area(G_i) ≥ **8–10%** of area(M_{i+1}), **and every point of M_{i+1} lies within R = 35 mm of G_i** (coverage radius, which prevents lift and rattle).
- The assembly sheet prints a **glue-dot map**. Recommended: CA/PVA dots or film adhesive. Clamp with a flat caul plus weight, never point clamps.
- **Alignment** (identical outer outlines can't locate one another):
  - an auto-exported **outline jig ring** (outline + 0.2 mm, cut from scrap or reusing the sheet's own drop-out hole) with a key notch
  - a **hidden rotational key** (notch or pin) in back layers
  - optional centre dowel (diameter from the coupon peg fit)

## 7. Output and production
### 7.1 LightBurn contract (round 4: release cuts split out)
| Colour | Op | Notes |
|---|---|---|
| 00 `#000000` | engrave (fill) | edge-lit art, textures |
| 01 `#0000FF` | score | labels, locators, grain arrows |
| 02 `#FF0000` | **inner cuts** (all holes) | |
| 03 `#00E000` | **release cuts** (part outlines) | template sets **+1 pass** |

- Layers run 00 → 01 → 02 → 03, giving **sheet-wide inner-first**: all holes of all parts, then all outlines.
- The template has "Cut inner shapes first" on and travel/nearest-neighbour reordering **off**, so file order holds. The M0 spike verifies that LightBurn preserves file order.
- **Heat-spreading hole order:** spatial stride/interleave with a minimum distance from the last k cuts. Travel at 100+ mm/s against cuts at 5–10 mm/s makes this nearly free.
- **Start points:** at concave vertices or corners, not mid-edge.
- **Hold-down:** marks for pins or magnets in sheet margins and waste (scored crosses), plus optional **micro-tabs** (0.3–0.5 mm) placed only in hidden rim zones of back layers.
- SVG rules as before: mm with matching viewBox, `<path>` only, `fill="none"` + exact stroke colour, closed cut paths.

### 7.2 Deliverables
- **Sheet SVGs** (primary):
  - nested by finish group
  - skyline packer with 0/180° rotation
  - **front layer nested centrally**, away from warped sheet edges
  - copies count; offcut filling
- per-layer SVGs
- **accessories:** spacer kit, back panel, doubled hanger plate, outline jig ring, diffuser (backlit), LED base (edge-lit)
- **overlay as PNG only**
- assembly sheet (HTML)
- cardboard proof export
- `wled_segments.json` (edge-lit)
- project file with a **binary geometry sidecar** (delta + varint)
- **file names:** `01_L7of7-FRONT_sheetA_walnut.svg`
- **cut order:** front layer first

### 7.3 Cut-time model (diode-shaped)
`t = Σ L·passes / v_cut + Σ shapes·t_shape (laser on/off, lead-in) + segment-rate floor (GRBL streaming) + trapezoidal travel + raster engrave model (line interval, overscan) for op 00`

- Calibrated from one coupon run against a stopwatch.
- Also reports the delta to LightBurn's own preview estimate, as a regression check.

### 7.4 Finishing defaults (lace)
- **Pre-seal or stain before cutting** (shellac or spray lacquer), **no masking** on lace layers; wipe off residue with alcohol or degreaser afterwards.
- Masking only for low-density layers.
- After cutting: **spray finish only**. Sanding char out of lace is impossible, so the design assumes dark edges.
- Warn that water-based stain warps 3 mm sheet: weight it flat before cutting, since focus depends on flatness.
- **Fire guidance:**
  - never leave dense-lace jobs unattended
  - clear smouldering drop-outs between sheets
  - full air assist on cuts
- **Finish presets:**
  - tunnel (dark back → light front)
  - alternating light/dark
  - species gradient (maple → cherry → walnut)
  - 4–5 step stain dilution
  - spray rainbow/ombré
  - backlit
  - edge-lit colour plan

## 8. Silhouettes ("mandala animals")
- **Region-tagged SVG import (v1).** SVG groups or ids (head, ear, wing, body, eye) become sub-regions. Each region gets its own family, scale, orientation and **layer offset**: body further back, head forward.
- **Feature strokes** (solid ear edges, leg gaps) and **solid eyes with a highlight hole**.
- **Edge clean-up:** faces cut to under 40% of their area by the silhouette are merged into the rim.
- **Direction-field flow** (pattern following the form, feathers along the wing) comes later (M3).

## 9. Preview
- **Vector canvas:** triangulate once per result with **i_triangle** (even-odd, from IntShape). The mesh lives in world coordinates in an `Arc`. Pan and zoom go through an `egui_wgpu` paint callback with a transform uniform. Plain epaint can't fill concave shapes with holes.
- **Shadow raster:** tiny-skia (even-odd).
- **Modes:**
  - finish plan
  - unpainted
  - **backlit through-light**
  - **edge-lit glow simulation** (falloff from the light edge, per-layer colour, animated by WLED-like effects later)
- **Inspection:** per-layer solo/peek, hidden-region overlay, issue markers with fix buttons.

## 10. Material presets (provisional until coupon)
| Preset | kerf top / bottom | char halo | w | g | holeMin | r | passes | N |
|---|---|---|---|---|---|---|---|---|
| **1/8" BB ply, 10 W diode** (default) | 0.22 / 0.10 | 0.15 | 2.0 | **2.5** | 6 mm² | 2.0 | 2 (+1 release) | 7 |
| 3 mm MDF, 10 W diode | 0.22 / 0.10 | 0.15 | **2.5** | 2.5 | 6 mm² | 2.0 | **3** (+1) | 7 |
| 1/8" BB ply, 20 W diode | 0.22 / 0.12 | 0.12 | 2.0 | 2.5 | 6 mm² | 2.0 | 1 (+1) | 7 |
| 3 mm cast acrylic, edge-lit (engrave) | — | — | 1.5 (engrave line) | 1.0 | — | — | engrave 1, outline cut 2–3 | 2–4 glow |

Each preset also stores speeds and powers per op (from the coupon), machine
accel/max speed, per-shape overhead, and segment rate.

**Coupon:**
- **M0 mini:** kerf top/bottom + char halo, width/gap ladder (0/45/90° to the grain), bridge ladder, reveal test.
- **Full** adds:
  - pass-registration drift ladder (far bed corners)
  - **two-order heat patch** (sequential vs spread)
  - **through-cut serpentine**
  - tiny-hole drop/stick test (masked vs pre-sealed, weeding time)
  - glue squeeze-out strip
  - timing calibration shapes
  - peg fits
  - acute spikes
  - label legibility
  - measured thickness
  - **edge-lit falloff strip** (engraved bars at 10–100 mm from the edge)

## 11. Rust architecture
```
crates/
  ll-geom     i32 polygons, i_overlay wrapper, libm-only math, arc flattening, half-edge arrangement + faces
  ll-dfm      classify/clean, validators, density SAT, suspect-zone tiling
  ll-pattern  emitters (faces, motifs, bands, iso-field), families, composer/recipes, symmetry groups, seeds
  ll-stack    constructions (spaced/glued/backlit/edge-lit/hybrid), rim, spacers, jig, base, labels, nesting, BOM/time
  ll-export   SVG writer + linter, assembly HTML, overlay PNG, WLED JSON, project file + sidecar
  ll-import   usvg 0.50 (Path::data f32 → abs_transform → f64), silhouettes with region tags, later BYO layers
  ll-cli      gen / coupon / lint / bench
  ll-app      eframe 0.37 + egui_wgpu (glow fallback)
```
- **Pure core:** stages are pure functions. They are memoised by **blake3 over a canonical serialisation** (f64 stored as bits) plus generator and crate versions, held in a stage-keyed LRU of `Arc` outputs.
- **Cancellation:** work is split into units (per layer, face batch or tile) with generation-counter checks between them, because i_overlay calls can't be interrupted. The worker holds an `egui::Context` clone and calls `request_repaint()`. Stale results are dropped.
- **Testing:**
  - proptests per family × operator × preset over **curated preset ranges**, with extreme ranges tested as advisory
  - golden tests (symmetric difference) plus `insta` SVG snapshots
  - Windows/Linux hash equality
  - **criterion benches as gates:** 20k-cell Voronoi at 400 mm under 0.5 s per layer; full validation under 3 s
  - `cargo-deny`, plus `cargo-about` for notices (tiny-skia BSD-3)
  - manual licence check for font data (Hershey attribution, OFL)
- **Windows build:**
  - `+crt-static` and `windows_subsystem = "windows"`, portable exe
  - unsigned in v1, with the documented "More info → Run anyway" step; budget Azure Trusted Signing or an OV certificate for v1.0
- **Licence:** MIT OR Apache-2.0.

## 12. Milestones
| # | Milestone | Contents |
|---|---|---|
| **M0** | Spikes | CLI writes test sheet + mini coupon; LightBurn: size, colours 00–03 → layers, **file order kept with reordering off**, inner-first, **SVG arc import**; palette 05–28 recorded; template saved; coupon cut on the owner's diode → preset numbers; WLED segment JSON schema checked against WLED source; i_overlay ArcOptions and EdgeOverlay verified (largely done in round-4 scratch benchmarks) |
| **M1** | Core | ll-geom (libm, arrangement + faces, face-inset), ll-dfm (fast validators, classify/clean), SVG writer + linter, benches as gates, cross-OS hash CI |
| **M2a → v1-α** | Mandala first | band composer + motif library + proportion rules, Seed/Flower of Life, vortex, Dₙ symmetry; spaced + glued sheet; release-cut export; heat-spread order; basic nesting; preview (triangulated); CLI + basic GUI |
| **M2b → v1** | Pattern Studio | Islamic star, Voronoi lace, Truchet; region-tagged silhouettes; backlit mode; full nesting + BOM/time; assembly sheet + glue map + jig; full coupon; exe |
| **M3 → v1-alg** | Algorithmic pack | fractals, SDF shader mode, guilloché/Lissajous/sine/moiré, wallpaper groups for rectangles, silhouette direction-field |
| **M4 → v1-glow** | Light | edge-lit + hybrid modes, LED base generator, falloff-aware engraving, glow preview, **WLED segment export** |
| M5 | Generic: bring-your-own layers | v2.1 §6.4 import, report-only clean, tiered gate |
| M6 | Generic: landscape scenes | v2.1 §8 engine; personalisation text |
| M7 | More | Celtic interlace, Penrose, art deco, L-systems, reaction–diffusion; topo/fields, glued relief |
| M8 | Photo (assisted) | |
| M9 | Polish | no-fit-polygon nesting, generated `.lbrn2`, web build, code signing |

## 13. Acceptance (v1)
1. **Automated:** 20 seeds × family × recipe × preset pass all HARD and ADVISORY checks. Aesthetic warnings stay within thresholds:
   - visible area per layer 8–40%
   - lace open-area ratio 35–65%
   - detail density rising toward the front unless the recipe says otherwise
   - adjacent-band density contrast ≥ 1.5×
   - cell aspect 0.6–1.6
   - no edge slivers
   - no "mush" (≤ 1 cut edge per 4 mm)
   - symmetry intact at the crop
2. **Physical:** the owner cuts four pieces on the 10 W diode: mandala, vortex, Islamic, and a **dense Voronoi lace front layer**. Criteria:
   - **zero knife fixes**
   - weeding time recorded
   - acceptable front-face char
   - predicted time within **±25% per layer**
   - within ±15% of LightBurn's estimate
3. **Art:** a blind A/B against 10 purchased bestselling files with **≥ 3 raters**. Generated pieces are chosen or rated equal at least 40% of the time.

## 14. Risks
| Risk | Mitigation |
|---|---|
| Lace too slow or too hot on a diode | heat-spread order, density SAT, wall-at-risk, time budget, coarser recipes, release-cut split |
| Incomplete cuts in dense lace | release cuts +1 pass, laser-grade ply, hold-down, serpentine coupon |
| "Cheap generator" look | motif algebra, band composer, proportion rules, per-band re-roll, blind A/B acceptance |
| Cross-platform nondeterminism | libm, own flattening, pinned i_overlay, CI hash compare |
| Performance | face-wise construction and validation, suspect-zone tiling, benches as gates |
| Edge-lit physics uncertainty | falloff coupon strip, conservative d_max, graduated engraving |
| Scope | M2a mandala-first slice; algorithmic and light packs as separate releases |
| LightBurn drift / order handling | M0 spike re-run each release |

## 15. Open questions for the owner
1. Repo name, and please create an empty GitHub repo for it.
2. 400×400 bed, 10 W: confirm.
3. Spaced or glued: which do you build more?
4. For edge-lit, do you already have a WLED controller and strip type in mind (density, e.g. 60 LED/m), so the base and segment map default to it?
