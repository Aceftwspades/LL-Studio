# LL Studio — Plan v3.19

Status: **v3.19, frozen after review round 17** (the last full review). Changes go through ADRs or GitHub issues from here on.

**Round 17:**
- **Fabrication accuracy:**
  - kerf measured with a part + hole pair and a kerf comb, per op class and machine axis;
  - grain-aware neck rule;
  - solid-wood movement, registration pins and glue over sealer;
  - lamp-shade bending limits, development radius and solid-wood flexure tests;
  - inlay offsets per species;
  - per-species kerf seeds and wider safety coverage.
- **Consistency:** M2b labels, tile sources in M3a, BOM in `ll-export`, the format compatibility wording, and ply as the default stock alongside the owner's hardwoods.

**v3.18** (round 16). **Owner decisions:**
- **Layered patterns and the GUI come first**, and **accuracy matters more than speed**. The milestone order is kept: M1 core → M2a layered mandalas + GUI.
- **Tile sets are no longer a priority** (leaning wall art; moved to M3a).
- **Lamp shades: pendant and table, E26, plus LED puck/strip.**
- **One more full review round (17) before the plan freezes.**

**Other round-16 changes:**
- milestones mapped to SemVer app versions, each with a physical exit;
- schemas versioned but not frozen before 1.0;
- lamp-shade safety and process risks added;
- acceptance criteria made measurable by one person;
- open questions marked with what they block.

**v3.17** (round 15): cross-document consistency pass. Architecture, the pipeline runtime, caching, determinism and performance budgets now live in `ARCHITECTURE.md` and `ENGINEERING.md`; this plan points to them instead of repeating them. M1 rewritten against the real crate graph. **v3.16**: owner priorities applied. New milestone **M2f (inlay, lamp shades, tile sets)** right after M2b (then called v1), with NFP nesting, the lamp-shade generator and Penrose/hat tile sources pulled forward. M2p (sound waves, star maps) follows. Built on v3.15.1 (reviewed through round 13).

**Implementation references (top priority):** `ARCHITECTURE.md` (crate graph, stages, threads, cache, project file; decisions in `adr/`), `M0_TASKS.md`, `GLOSSARY.md`, `ENGINEERING.md` (code quality, architecture, performance, testing, CI) and `UI_DESIGN.md` (layout, flows, controls, design tokens, accessibility, UI performance). Where this plan and those documents differ on *how* to build, they win; on *what* to build, this plan wins.

History is in `REVIEW_LOG.md` (rounds 1–3 were on scene-focused v2.1,
archived as `PLAN_v2.1_archive.md`). Research is in `RESEARCH.md`: Parts 1–8.

## 1. Product
A desktop app plus CLI, written in Rust and Windows-first (macOS too, from MP), that generates
**layered geometric pattern art** for laser cutting:
- mandalas, sacred geometry, vortices, Islamic stars, Voronoi lace, Truchet
- fractals, shader-style SDF shapes, sine/Lissajous/moiré bands, kaleidoscopes
- optionally clipped into silhouettes ("mandala animals")
- **edge-lit acrylic and wood+acrylic hybrids** with a WLED segment map
- traditional crafts (kumiko, folk paper cuts, jali), phyllotaxis, packings, op-art warps, field patterns (Chladni, escape-time bands)
- **single-layer ornaments** and **personalised pieces** (batch names/dates, sound waves, star maps), **inlay and lamp shades** (owner priorities after the layered core), later tile sets

Output is laser-software-ready SVG (LightBurn first, with adapters for other laser software, §7.1) that cuts and assembles correctly on a
**laser** (any supported diode or CO₂ profile; the default is a **20 W** diode in 3 mm wood; acrylic for edge-lit), with frame or rim,
spacers, nesting, cut-time estimate and assembly sheet. A **3D preview** shows the finished, assembled piece with basic LED light. **3D-printed parts** are an optional second fabrication route: spacers, frames, jigs, LED tracks, bases, diffusers, and even the layers themselves, as Bambu-ready 3MF (§9.2).

Generic workflows (bring-your-own layers, landscape scenes, topo, photo) come
after the pattern core.

**Differentiator:** connected, DFM-validated layered stacks from parametric
patterns with *designed* layer-to-layer composition, deterministic seeds, and
per-band and per-layer control. Existing pattern tools target plotters, and
existing layered generators "need cleanup".

## 2. Primary user, machines and stock (profile-driven since v3.4)
- **User:** the **owner is the first user**: a hobbyist maker on Windows with no sales yet, for whom accuracy matters more than speed. Small sellers come later. LightBurn is the primary laser software; others are handled by adapters.
- **Owner's own setup (the defaults only; everything is adjustable):** an **Atomstack A20 Pro (20 W optical blue diode) with air assist** (owner, round 16; retailers list a **400 × 400 mm** bed, the A20 Pro V2 400 × 365, and one auto-generated listing says 300 × 200, so the bed is **measured at M0 T7** [V]; controller is Atomstack's **LaserBox ESP32**, reported as a rebranded MKS DLC32 running GRBL-based firmware, so the `$32` laser-mode check applies; **air assist is switched by hand** on most units, because the stock firmware ignores M7/M8 without the AIC1 add-on [S]), running the **latest LightBurn**. The built-in **default stock is 12"×12" nominal 3 mm ply** (commonly 298.5–305 mm actual, so measured; seed 298.5). The owner's own boards are **solid hardwoods** (§10): entered as stock profiles with measured size, thickness and grain axis, and used for species work, inlay and layered pieces. Solid 3 mm boards are often only 75–150 mm wide, so the **"board" stock preset requires a measured width**, and the default piece size follows it.
- **Everything is a profile** (§2.1), so the app works for any common laser, bed, sheet and LED hardware.
- **Diode realities that drive the design** (the default machine class):
  - 1–3 passes
  - a tapered kerf, widest on the top face
  - a char halo
  - heat build-up in dense lace
  - incomplete cuts from ply voids or warp
  - long cut times
  - streaming limits on dense node counts

### 2.1 Profiles
There are seven profile kinds (machine, material, stock, LED hardware, LED controller, printer, print material). Each is a versioned **RON** file (same envelope and migration rules as `project.ron`; `format` per profile kind, ARCHITECTURE §10):
- built-ins are embedded in `ll-export` (`include_str!`) and parsed into `ll-model` types; user copies live in the user profile directory (`ll-io`)
- users can duplicate and edit them
- coupon results write back into the **material × machine-instance** entry (coupon import UI ships in M2a: the user types the measured values into a form generated with the coupon)

**Machine profile** (one per physical machine, **not per laser type**):
```
{ id, family, source: blue_diode | co2_glass | co2_rf | fiber_galvo | ir_module | hybrid,
  optical_W (seed only; "marketing W" helper flags electrical-vs-optical gaps, e.g. old "40 W" diodes ≈ 5.5 W optical),
  bed_w×h, unreachable margins, enclosure: open | enclosed | passthrough,
  controller: grbl | ruida | trocen | xtool | glowforge | m2nano | galvo,
  target_software: lightburn | xcs | lasergrbl | glowforge | k40whisperer,
  air_assist: none | weak | strong, air_assist_control: manual | gcode, lens_focal (CO₂: 1.5/2/2.5/4"), bed_type: honeycomb | pins | blade,
  motion: max_speed, accel, corner model, per-shape overhead, segment-rate floor (GRBL only),
  measured: through-cut speed × passes on 3 mm ply (from the coupon serpentine; the real key, watts are only a seed) }
```

| Family (built-in templates; all editable) | Bed | Controller → software | Cuts |
|---|---|---|---|
| Blue diode 2–5 W ("old 20/40 W") | 400×400 | grbl → LightBurn / LaserGRBL | **engrave-mostly; lace not recommended** |
| **Blue diode 20 W, open frame (owner default)** | 400×400 (also 430×400, 600×600) | grbl → LightBurn | 3 mm ply 1–2 passes (seed: 2 @ ≈ 8 mm/s; coupon decides) + 1 release pass |
| Blue diode 10 W | 400×400 | grbl → LightBurn | 3 mm ply 2–3 passes |
| Blue diode 40 W; 60–70 W stacks [V] | 400×400, 600×600 | grbl | 1–2 passes / ≈ 1 [V] |
| Enclosed diode (S1-class) | 498×319 | xtool → XCS or LightBurn | |
| Galvo diode (F1-class) | ≈ 115 field | galvo | galvo time model; small pieces only |
| Hybrid diode + fiber (F1 Ultra-class, **galvo**) | 220×220 | galvo | galvo time model; **engrave only** |
| **K40-class 40 W glass** | 300×200 (**12" sheet must be trimmed**) | m2nano → K40 Whisperer (or Ruida/GRBL upgrade) | air assist default **none** → **dense lace hard-warned** (flame-up) until air is set |
| Desktop glass CO₂ (xTool P2/P2S/P3, Gweike Cloud, OMTech Polar) | e.g. 600×305 | xtool / ruida | |
| Glass CO₂ 50–60 W (OMTech/Thunder Nova-class) | 500×300, 600×400, 700×500 | ruida → LightBurn | 1 pass |
| Glass CO₂ 80–150 W | 900×600, 1300×900 | ruida → LightBurn | 1 pass |
| **Glowforge** (Basic/Plus/Pro/HD: **glass tube**, cloud software) | **≈ 279×495 cut area** [V]; a 12"×12" sheet fits the tray but **not** the cut area | glowforge | no LightBurn; step order only |
| RF CO₂ (Epilog/Trotec/ULS-class) | e.g. 610×305 | proprietary → driver/LightBurn where supported | |
| Fiber / galvo, IR module | — | galvo | **refused for cut stacks**; engrave-only accessory plates |
| Rotary | — | — | out of scope |

**Material entries** are keyed `material × machine_profile_id`, with class defaults as fallback. Coupon results write back to the **instance**. Fields:
- `kerf_top/bottom` (CO₂: derived from `lens_focal`; ≈ 0.15 at 1.5", 0.20 at 2", 0.25–0.30 at 2.5–4")
- `char_halo` (CO₂: 0.05 with strong air, 0.08–0.10 with weak/none)
- `w`, `g`, `r`, `holeMin`
- passes and speed/power per op
- **`release_extra_passes`**, **`rho_max`** (energy density, §6.3)
- **neck `k`, `p`**, **`finish_default`** (pre-seal / mask / none)
- **`outline_process_default`**, falloff **λ**
- **min power** (Ruida), **GRBL `M4` dynamic power**
- the tube's minimum firing level (CO₂)

Starting values come from RESEARCH §13, all provisional until the coupon replaces them. **Seed values for coupon-fitted fields**, so every check works before any coupon is cut:
- `rho_max` per class: a seed of **30 mm of cut length per cm²** (per 20 mm window) at the class's passes, converted to J/cm² as 30 × passes × P / v using the profile's power P and cut speed v. CO₂ uses the same 30 mm/cm² seed at 1 pass.
- neck `k = 1`, `p = 1`, **`L0 = 10 mm`** (the neck rule's reference span, stored with k and p)
- falloff `λ = 40 mm`
- measured cut speed = the RESEARCH §13 class value

All seeds are flagged "uncalibrated" in the UI and on the assembly sheet.

**Stock profile** `{nominal label, measured w×h (required), measured thickness (default for new sheets), **sheet instances [{sheet_id, measured thickness}]** (each physical sheet; the nest output records the sheet_id of every part, so per-sheet fits such as printed comb slots know each layer's real thickness; part of the M1 schema, versioned), **kind: sheet | board (solid wood; width required)**, **grain axis** (solid wood; parts keep their grain alignment in nesting, rotation 0/180° only), **tangential movement coefficient** (solid wood, %/%MC), price, margin (default 3–5 mm, per stock and machine), shape polygon (offcuts may have holes)}`:

| Preset | Size |
|---|---|
| **12"×12" nominal (default)** | commonly 298.5–305 actual (seed 298.5); **measure** |
| 12"×20" nominal | 298.5×489 |
| 300×300 | |
| 400×400 | |
| 600×400 | |
| 600×300 | |
| 300×200 | |
| custom | |
| **saved offcut** | |

- **Default piece size:** outline ≤ **min(bed cut area, stock) − 2·margin − jig allowance**, with jig allowance = 2 × (clearance + 8 mm fence width) ≈ **16.4 mm** on ply (0.2 mm clearance) and **16.8 mm** on solid wood (0.4 mm clearance) (glued mode only). On 12" stock the default glued outline is **≤ 260 mm**, which leaves room for the jig (§6.5). **In M2a, glued pieces are limited to this size**; larger glued pieces need the jig fallback (M2b). Accessories get a **HARD fit check**.
- **Sheet larger than the bed:**
  - open frame: overhang allowed
  - enclosed / Glowforge: usable area = cut area, and the sheet is trimmed
  - pass-through: tiling only when the user explicitly opts into camera registration
- **Multiple stocks per job:** per-layer stock assignment (e.g. walnut front, birch body), one nest per stock and paint group. Each layer has its own wood's walls, checks, kerf, speed and passes; layers that are one pattern together (moiré, kumiko) are drawn for the strictest wood.
- **Offcut tracking:** after export, the remaining sheet polygon is saved as a reusable stock item and offered first to spacer and jig nests.

**Onboarding (first run).** M2a offers only the M2a built-ins (10/20 W diode, one CO₂) and LightBurn as the only laser software (K40 Whisperer is selectable only by duplicating the CO₂ built-in as a K40 profile; a K40 built-in ships in M2b); the lists grow with M2b. The questions (same order and words as UI_DESIGN §4.1):
1. **Laser** (machine family/model; sets bed, controller and laser software)
2. **Laser software**
3. **Air assist** yes/no
4. **GRBL only: is laser mode on (`$32=1`)?** Without it, GRBL `M4` dynamic power behaves like `M3` and dwells at every vertex, over-burning lace. Also on the coupon pre-cut checklist (§10).
5. **Sheet**: preset + wood + measured W×H (a ruler is fine) × thickness (calipers; otherwise nominal, marked as estimated)
6. From M4: an optional **3D printer** question (X2D built-in, usual colours as defaults).

The calibration coupon is no longer an onboarding question. It is offered as the first step of "Your first cut" and before the first export on an uncalibrated machine and material (UI_DESIGN §4). Estimates show "~" until calibrated.

Everything else is under Advanced. **Owner path:** A20 Pro 20 W diode, LightBurn on GRBL, air assist switched by hand, `$32` checked, 12"×12" 3 mm ply (birch preset) 298.5² × measured thickness; hardwood boards added as extra stock (§10).

**LED hardware profile** (§5.3): strips and panels with electrical and geometric data.

The app UI is a profile picker for each kind, plus "measured thickness" and "my test-cut results" fields.

## 3. Core model
```
Stack = Outline × Composer(Layers ← Pattern/Motif emitters) × Construction × Material
```

### 3.1 Geometry emitters (changed in round 4; composition order fixed in round 5)
Every layer is built from the emitters below, in a **fixed composition order**:

```
S  = Outline region; the rim and per-layer window are arrangement edges (noded in §3.1a, full wall)
H  = ⋃ inset(open faces)                  // disjoint by construction → assembled as hole contours, NO union
C0 = S − H                                 // "face-only" region: wall-by-construction holds here only
C1 = C0 ∪ P        P = positive motifs (filled/outlined), placed in open-face space or as `nested` content
C2 = C1 − I        I = inverted motifs / extra cut-outs
C3 = C2 − F_i      F_i = iso-field windows for layer i
C4 = C3 ∪ B        B = variable-width bands, bridges, spokes  (LAST, so nothing cuts a bridge again)
M  = C4 ∩ Outline
after C1, C2, C3, C4: post-composition hole filter → any NEW hole with area < holeMin
                     or width < g_e is filled and reported (prevents µm gaps and double cut paths)
```

- **Motif overlap rule:** a positive motif must **overlap** the surrounding material (hole boundary, separator ring or neighbour) by ≥ **w_e + m_num**, never merely touch it. Our flattened motifs and i_overlay's round-join holes never share exact edges.
- **Recovery:** if an inverted motif cuts a motif's contact, that motif is **re-rolled** (up to 8 seeded retries) before a hard error, so automated acceptance seeds don't die on one bad placement.
- Areas touched by composition steps C1–C4 (named C to avoid confusion with milestones), and construction features added later (key notch, micro-tabs, labels), are **suspect zones** checked by `classify()` (§6.3).
- Only untouched face-only areas may claim wall-by-construction.

The emitters:

| Emitter | What it produces | Notes |
|---|---|---|
| **Face arrangement** (primary) | a **noded planar arrangement** (half-edge structure: vertices, edges as lines/arcs, faces), with each face given a **fill policy** | policies: `open`, `solid`, `dot` (small hole in a solid face), `nested` (hole containing a solid inner motif joined by a stem ≥ w_e), `engrave` (solid with texture on op 00/01). An `open` face becomes a hole = face inset by wall/2 with corner radius rc (offset −(wall/2+rc), then +rc round). **Per-face, parallel, no global union**. Benchmarked at 0.31 s for a 20k-cell lace vs 5.2 s for stroking |
| **Motif algebra** | positive parametric motifs (petal, lancet, ogee, lotus double-petal, teardrop, paisley, dot, scallop, star), each **filled / outlined / inverted**, placed under symmetry and combined with booleans | the "positive motif in negative space" look of sellable mandalas; contract: every motif **overlaps** its band separator or neighbour by ≥ w_e + m_num (§3.1 overlap rule) |
| **Variable-width bands** | tapered strokes and bands with width w(t) ≥ w_e, emitted directly as polygons | petals, guilloché, Lissajous, L-system branches |
| **Iso-field** | a scalar field (SDF expression, noise, reaction–diffusion) → marching squares → polygons | "shader" mode, contours |
| **Stroke** (fallback) | `buffer(open polylines, w/2)` | only for open bands or graphs without faces |

- **Non-crossing families** (Truchet, contours, concentric rings) declare a **2-colour fill policy**: alternate faces are material.
- **Generator contract:** the output is either a connected crossing arrangement, or it declares a fill policy that guarantees connectivity to the rim.

**Bridge placers (in M2a, deterministic):**
1. **Corner bridges.** Where 2-colour material faces touch only at a vertex, insert a bar of width ≥ w_e across the vertex. Otherwise the neck width is zero.
2. **Spoke placer.** For disconnected components (concentric rings, mandala separators, vortex rings), place radial spokes:
   - on symmetry axes (n-fold, with half-wedge offset)
   - width ≥ w_e
   - preferring positions covered by layer i+1's material (cheap coverage sampling along the spoke)

   The neck rule validates every spoke.
3. Bridging imported layers (M6, built Dec 2026): opt-in (`--bridge`, Bridge loose pieces), the M3b component bridger on the drawn holes (straight bars a wall wide on the spanning tree's spans, preferring spans hidden behind the layer in front; only crossed holes change). The v2.1 §7.3 cost-raster router (curved hidden routes) is not built: straight hidden spans cover the cases tried; it comes back if an owner drawing needs a bar that must bend to hide.
4. **Further bars** (built 25 Dec 2026, `ll_core::hold`): a spanning tree holds every piece by one bar, however big it is. So each finished sheet's wood is thinned to its middle lines, and every place whose cut would let something go is found: bars, and the pattern's own necks. A place a wall wide may hold what reaches 35 mm from it (a touch of 1 N there puts about 9 N/mm² on a 2.5 mm bar in 3 mm ply), a wider one as much more. What reaches farther gets up to three more bars, the set of them for which their length and what's still out of reach come to the least; where none is worth its length, its one bar gets wider, up to 2.4 walls, and so does a wall of the pattern's own, each place of it by what's beyond. A bar may be 60 mm long, or half as long as what it holds reaches (a face in the middle of a 290 mm photo has 65 mm round it), and what it leaves beyond it, still hanging by one place, is judged by itself. What grows like a tree has no such limit: a plant's branch starts as wide as all that grows from it asks for (`hold::trunk`). The 35 mm is a seed: OWNER_CHECKS 35 asks for the owner's thumb.
5. **Where a bar stands** (built 25 Dec 2026, `ll_core::square`): the shortest span is seldom the best bar. It's turned square on what it ties, on both ends where that's possible; between two straight sides it goes halfway along them; one that ends on a point runs into it until the point is as wide as the bar. Further bars are spread by reach, measured in 256 directions, so three round a disc stand 120° apart. A span hidden behind the layer in front costs a quarter of an open one, and long edges are tried every wall's width for one. An imported layer goes to the bridger even in one piece (`imported::BRIDGE`), as it may hang by too little; a street map's road layers don't, since a bar there would be a street that isn't there: `streetmap::layers` widens their long dead ends instead.
6. **What's alike stays alike** (built 25 Dec 2026, `ll_core::bridge`): every rule with a threshold parts equal petals into two kinds when they lie right at it, since a sampled field makes them equal only to some 0.05 mm. So a thin spot counts if it's as big as one that does, to a tenth; it's grown by what it lacks there and not by half a wall; spans that differ by a 25th are as long as each other (which closes a ring of equals); and tips are rounded before anything is tied, so no bar leans to a splinter. A tip is grown to a wall's width only where that joins it to other wood. A crumb under two walls squared, with nothing within four walls of it, is left out of a pattern, but never of a drawing.

**Fill-policy checks:** `nested` stems (cantilevers) and corner bridges are always suspect zones.

### 3.1a Arrangement robustness (round 5 C1)
There is no Rust crate for arc arrangements, and i_overlay is polygon-only.
The pipeline:

1. **Curves stay symbolic until noding.** Each segment keeps provenance: source curve id plus arc parameters, used later for arc refitting.
2. **Symbolic incidence for lattice families** (Seed/Flower of Life, Islamic, rosettes, kumiko, tiling library, and later Gothic tracery and hyperbolic tilings). Intersection vertices come from the construction (known lattice and incidence), not from numeric intersection. Each vertex is created once and rounded once, so a 6- or 12-way point stays a single vertex.
3. **General families:** flatten to polylines (ε_f = 5 µm), then cluster, then snap-round:
   - **Vertex clustering first:** greedy and non-transitive, with cluster **diameter ≤ ε_c = 20 µm**.
   - **Then iterated snap rounding** on a **10 µm snap grid**, where each hot pixel is one grid cell. ISR runs last, so no crossings are introduced after it.
   - Then build the half-edge structure and trace faces.
   - **Mixed arrangements** (e.g. Flower of Life plus its bound circle and band separators): symbolic lattice vertices are inserted as **fixed hot pixels** before ISR, so numerically noded curves snap onto them instead of creating near-duplicates.
   - The §3.1 emitter table's "lines/arcs" means edges carry source-curve provenance; geometry is flattened before noding.
4. **Face filter:**
   - a face is opened only if inradius ≥ wall/2 + max(rc, g_e/2) and area ≥ holeMin
   - if inradius ≥ wall/2 + g_e/2 but < wall/2 + rc, it retries with rc' = 0.8·(inradius − wall/2), **only if rc' ≥ max(kerf_eff, g_e/2)**; otherwise the face becomes solid. The hole opening radius is therefore always ≥ g_e/2, which catches thin lobes (e.g. tessellation legs) that "eroded by g_e/2 is non-empty" would miss
   - **holeMin is tested on the resulting hole** (after inset), not on the face
   - otherwise it becomes `solid` and is **reported**
   - a face that passes the filter therefore always passes the gap rule
   - micro-faces from residual degeneracy are merged
5. **Degenerate-input proptest corpus:**
   - Flower of Life at random radius and rotation
   - tangent circles
   - circles tangent to the bound
   - overlapping collinear edges
   - 12-way vertices
   - near-tangent crossings
6. The M1 performance gates **include noding**, not just insets (gungraun instruction-count gates in CI; criterion wall-clock budgets on the reference machine; ENGINEERING §7.1).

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
| Iteration depth | fractals, Seed→Flower of Life generations | auto-capped where the smallest feature < w_e, node count > cap, or cut time > budget |
| Iso-level | SDF/field: the field shapes are **windows**: M_i = Outline − {f ≤ t_i}, t_i growing toward the front; then an opening (−w/2, +w/2) removes ridge necks, and `classify()` runs on every level | the field-as-material sense makes polar-repeated discs fall out as islands |
| Pitch/rotation offset | **physical moiré** in spaced stacks | |
| Interlace | over-strand forward | M8 |

**Re-roll granularity:** whole piece, per band, per element. Seeds are derived
per scope with `blake3::derive_key` over the project seed and the element path (exact formula: ARCHITECTURE §3), so a re-roll changes only its own scope.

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

**Replicate curves, not faces.** Replicating faces and joining them at mirror
lines leaves slivers. Instead, the curves are replicated and the arrangement is
noded in the full domain. Motifs that cross a mirror line are clipped to the
fundamental domain first.

## 4. Pattern families
| Family | Release | Key algorithm and defaults |
|---|---|---|
| **Mandala / rosette** | M2a | band composer, motif library, proportion rules |
| **Seed / Flower / Fruit of Life, Metatron** | M2a | arrangement of equal circles on a triangular lattice with symbolic incidence; layers = generations (7→19→37) or alternating solid lens petals; **minimum circle radius derived from the smallest-face inradius** (≈ 12 mm at w = 2); bounding circle offset so no circle is tangent to it |
| **Vortex / tunnel** | M2a | **one frame-ring per layer** (polygon, circle or rounded square) with transform progression; optional Star-Illusion style |
| **Islamic star** | M2b | Hankin/Kaplan on 4.4.4.4, 6.6.6, 3.6.3.6, 4.8.8, **4.6.12, 3.12.12** with rosette transform (8/10/12-fold); θ snapped to each tiling's classic value (unlockable); star centred; optional double-line strap with a scored centreline |
| **Voronoi lace** | M2b | 2–4 Lloyd iterations; **rounded cell insets** (rc = 30–50% of inradius); wall scaled with cell size; density gradient to focal point; n-fold mirrored-seed "Voronoi mandala" |
| **Truchet** | M2b | square/hex tiles, 2-colour fill, corner bridges |
| **Guilloché / rose / Lissajous / sine bands** | M3a | crossing curve families as bands (replaces "waves"). Defaults: rational R/r whose symmetry matches the band's n, 12–36 strands, band width 2–2.5 mm. **Face filter mandatory**; warn on crossing angles < 20° |
| **Moiré stacks** | M3a | beat period P = p₁p₂/\|p₁−p₂\| (pitch offset) or p/(2·sin(θ/2)) (rotation). Defaults: pitch 4.5–6 mm, Δp ≈ 5% (P ≈ 100 mm) or θ = 3–5°; **spacer gap 6–10 mm** so parallax ≈ half a pitch; unsupported bar span ≤ 60–80 mm, otherwise ties, or use spiral/radial forms |
| **Fractals** | M3a | iteration per layer, capped by feature size, node count and time. Per family: Sierpinski carpet depth 4 at 300 mm (depth 5 fails), and since 26 Dec 2026 each layer's depth and ledge worked out so that all of them show (`fractal::steps`); (Apollonian lives in the dot-field family); Koch spikes rounded; **Hilbert/Gosper default to engrave** (a cut channel turns the sheet into one long noodle), or slot with bridges |
| **Shader / SDF** | M3b | small node graph: circle, box, polygon, star, line; union, smooth-union, subtract; polar repeat, grid repeat, mirror, twist. Iso-level windows per layer, **since 26 Dec 2026** with steps that fit the window (the front leaves 12 % of it; the shape is shrunk, to half its size at most, before the steps go under 2 mm) and `fit(r, a)`, which scales a figure to the piece's window or, in a shape of one's own, to about the largest circle inside its frame (`ll_gen::room`). **Adaptive quadtree marching squares:** a 1 mm coarse pass, refined where \|f\| < cell diagonal × L, with the Lipschitz bound L tracked per node. Then simplify, **fit biarcs (0.02 mm)**, cap node count per layer |
| **Superformula / superellipse** | M3a | **merged into the motif + outline library** (not a family); integer or closure-checked m (non-integer m self-intersects) |
| **Phyllotaxis** (sunflower lace) | M3a | a **seed source for Voronoi lace**: r = c√n, θ = n·137.508°; skip n < n₀ (centre medallion); continue the spiral past the outline (ghost points) before clipping |
| **Spirals** (Archimedean, logarithmic/golden, Fermat) | M3a | part of the **band family** (with guilloché): n equal-angle spokes, log spiral capped at r_min, a spring/noodle warning for long unsupported turns |
| **Dot fields / circle packings** (Poisson, Doyle, Steiner/Pappus, + Apollonian) | M3a | one "dot field" family: kd-tree pairwise wall check; tangent packings shrink r by w_e/2 + kerf_eff; material rings follow the motif-overlap rule |
| **Domain warp operator** (op-art: Vasarely bulge, Riley waves) | M3a | a **generic operator**, not a family. It warps curves **before noding** and requires det J > 0 and pitch·σ_min(J) ≥ wall + g_e + 2rc, else clamps. Riley parallel-bar stripes follow the moiré span limit (≤ 60–80 mm) + heat warnings; the default is crossing grids (Vega) |
| **Kumiko** (asanoha, kikkō, goma, sakura, kagome, mitsukude …) | M3a | grid + per-cell infill; **front layer = frame ∪ infill (one connected sheet), back layer = frame only**; minimum grid pitch derived from the smallest infill face (≈ 40–60 mm triangles at w = 2; asanoha/goma have 30° slivers) |
| **Folk paper-cut presets** (Łowicz layered wycinanki, Kurpie, jianzhi, papel picado banners, scherenschnitte silhouettes) | M3a | presets on mandala/silhouette + mirror wrapper; each preset credits its tradition |
| **Jali presets** (rectangular p4m) | M3a | needs the p4m wrapper (§3.4, M3a); round/rosette jali can use Islamic in M2b. Strength rule for wood: **max unsupported bar span** (not stone's hole ≤ thickness) |
| **Tiling library** | Islamic set + Cairo in **M2b**; remaining Archimedean/Laves + **2-uniform** tilings in M3a; hyperbolic in M8 | shared base tilings; Hankin rays still need numeric noding on symbolic tilings |
| **Iso-field stack + general component bridger** | **M3b** | for SDF and field families. **Bridger:** MST over components using the shortest boundary-to-boundary segments, bars ≥ w_e, preferring spans hidden by layer i+1 (a light version of the v2.1 cost raster). **Thresholds** are kept ≥ δ from the field's critical values (saddles found on the quadtree). Post-contour **opening on material (w_e/2) and closing on holes (g_e/2)** |
| **Wave interference, Chladni** | M3b (field nodes in the SDF graph) | Chladni ships as **"nodal band = material"** (cutting nodal bands would island every cell). **Since 26 Dec 2026** the layers of a ripple stack go by the share of the window they open (20 % at the back to 65 % in front, evenly; `ll_gen::level`) and not by even levels of the field, so each shows whatever the sources do; the saddle rule holds only for a piece cut at a level |
| **Escape-time fractals** | M3b | **continuous potential G = log\|z_n\|/2ⁿ**: its equipotentials are smooth nested bands (no islands); **external rays as spokes**; Milnor distance estimate for the near-set cap; **Julia only for connected c**. Newton basins are on the **idea list** (fractal boundaries everywhere) |
| Hyperbolic tilings (Poincaré disk {p,q}) | M8 | truncate by **tile-graph depth** (not radius) and fill partial tiles solid; ≈ 3–4 rings at 260 mm with constant walls; diameters are straight lines (the arc/biarc code handles infinite radius); symbolic incidence from the reflection group. **Since 26 Dec 2026** one tiling for all layers, each ring of tiles as far from the middle sunk to its own depth (`ll_gen::relief`), with a tile or a corner in the middle |
| **Tile sources: Penrose (P2 kite/dart, P3 rhombs) and aperiodic hat/spectre** | **M3a** (with tile sets) | substitution/inflation rules; tiles as parts; optional matching-rule engravings (arcs) so the set only assembles aperiodically |
| Isohedral tessellations ("Escher-style"; UI name avoids the trademark), quasicrystal multigrids (generalising the M3a Penrose source) | M8 | needs **wallpaper groups p1, p2, pg, pgg, p3, p31m, p4g, cm** beyond §3.4's five; thin necks (legs) caught by the hole-opening rule (§6.3). **Since 26 Dec 2026** both are one tiling for all layers, its tiles dealt out to the depths so that each layer shows (`ll_gen::deal`, `ll_gen::relief`) |
| Organic growth (space colonization/leaf veins, DLA, differential growth) | M8 | Murray/pipe taper clamped at w_e (blunt tips); kill radius ≥ w_max + g_e; **closed venation (loops) by default** (rim-rooted trees are cantilever piles); differential-growth loops need spokes |
| Mazes and labyrinths (perfect, circular, Cretan/Chartres) | M8 | **max cantilever length** via the neck rule (long dead-end walls broken during generation); no loops unless walls stay connected; alternative "passages = material, walls = slots with bridges every ≤ L"; walls + floor form = glued only. **Built (25 Dec 2026, theta mazes):** two to five walls run from the rim to the centre and hold each other, so the maze is in as many parts, each a perfect maze; the other walls grow from them no farther than a wall holds, or get wider (`ll_gen::maze`) |
| Gothic tracery / rose windows | **M8** (moved from M3) | own Inglis–Kaplan ring grammar; tangent foils are degenerate vertices (symbolic incidence); cusps become nubs of radius wall/2; acute spandrels → acute-corner rule |
| Celtic (interlace + key patterns, merged), kolam and torus knots | M8 | under the interlace operator; key patterns via shape grammar |
| Region fills ("tangle-style"; UI name avoids the Zentangle trademark) | M8 | per-region fill rules for region-tagged silhouettes |
| Engrave textures: stippling/TSP, halftone, flow-field hatching | M8+/M9 | engrave-only (op 00/01) |
| **Idea list (not scheduled)** | — | cellular automata, strange attractors, Maurer roses, Newton fractals |
| Art deco, L-system, reaction–diffusion | M8 | |

### 4a. Personalisation and data-art sources (milestone M2p; street maps in M7)
- **Personalisation text:** outline fonts (OFL), cut as stencil-connected text or engraved, with a **batch variable-data mode**: an order CSV maps columns to text fields, giving N copies nested (e.g. 16 × 70 mm or 25 × 55 mm ornaments per 12" sheet), each labelled.
- **Sound waves (first):**
  - user audio in **M4A/AAC (iPhone), Opus/OGG (WhatsApp), MP3, WAV**, with a trim range
  - amplitude envelope → bars/bands on a connecting **baseline ≥ w_e**, linear or radial
  - optional engraved QR (URL supplied by the user, with a link-rot note on the card; "QR Code is a registered trademark of DENSO WAVE" credit line)
- **Star maps (second):**
  - date/time with an **IANA time zone (historical DST)**, lat/long typed by the user (no online geocoding), precession to epoch, optional moon phase, horizon or full-sky
  - stars = holes sized by magnitude (≥ holeMin), faint stars engraved, constellation lines engraved/scored or as bridges
  - backlit/edge-lit variants; a lace-mandala rim as the differentiator (free star-map SVG generators already exist)
  - **Catalogue:** prefer ESA Hipparcos or VizieR BSC5 with documented terms; HYG is CC-BY-SA, so it is used only after a licence check, or as a user download. Constellation lines must not come from GPL sources without checking.
- **Street maps (M7):** OSM data (ODbL), "© OpenStreetMap contributors" printed on the piece or card; Overpass usage policy respected; road network as connected bands, plus generalisation.
- **Privacy:** customer names, dates, locations and audio live in the project file. "Export project without source data" strips them.

## 5. Construction modes
| Mode | Layers | Key rules |
|---|---|---|
| **Spaced** | wood sheets with spacers | each layer a single connected sheet; rim progression (front window largest); hidden region for spacers and labels |
| **Glued sheet** | wood sheets face to face | each layer a connected sheet; glue rule §6.5; jig + rotational key |
| **Backlit** (M2b) | wood sheets + **diffuser accessory** + any light source behind | **no solid backer**: recipes have a backlit variant where L1 is removed and the **diffuser accessory** (§5.4 distances) takes its place. A mode × recipe compatibility table lives in `ll-gen` (`composer/recipes`). M2b owns the **through-light set** (holes open through every layer), its preview, the "dark piece" warning (< 5% of window) and the "aligned through-hole motif" option |
| **Backlit matrix** (M5) | the backlit stack above + an addressable **LED matrix source** (BTF panels **or a strip-grid**) | §5.4; reuses M2b's through-light set and diffuser accessory |
| **Edge-lit** (M5) | acrylic glow layers on an LED base | §5.1 |
| **Hybrid** (M5) | wood lace layers + acrylic glow layers | wood rims and base hide the LEDs |
| Glued relief | islands supported from below | M8, with topo |
| **Single-layer lace / ornaments** | N = 1 sheet | **M2a** (§5.0) |
| **Inlay / marquetry** | glued, 2-species, fit features | **M2f** (§5.0) |
| **Flexure panels / lamp shades** (living hinges) | own rule set | **M2f** (§5.0) |
| **Tile sets** | parts kept, separate tiles | **M3a** (deprioritised in round 16; the owner leans toward wall art), with NFP nesting (§5.0) |

Moved to the **idea list** (round 12; not scheduled): sliceform/stacked-slice sculptures, string art. **Shadow-lantern projection** comes back as an M2c preview extension for lamp shades (owner priority). Personalised data art is a **pattern/input source**, not a construction mode: §4a, milestone M2p.

### 5.0 Special-purpose forms: contracts (round 12)
- **Single-layer lace (M2a):**
  - Any M2a family with N = 1; HARD connectivity applies.
  - **Hang-hole/loop generator** (min ring width ≥ 2·w_e) and coaster/ornament outline presets.
  - **Dense multi-copy nesting** (common-line cutting off).
  - **Per-copy text** (personalisation, M2p) and optional back-face engrave with **mirrored two-sided alignment**.
  - **Exempt** from the layer-aesthetic gates (visible-area-per-layer, front-density rules).
- **Inlay (M2f) = glued + 2-colour/species + fit features:**
  - **Offsets per species** (the insert is flipped, so its taper mates): **insert offset = +k_ins/2 − c/2**, **pocket offset = −k_pkt/2 + c/2**. Here k = (kerf_top + kerf_bottom)/2 of that species **for the op class it is cut with**, and c = per-side gap from the fit ladder, stored per (wood pair, laser).
  - **Inserts and pockets use the same pass count:** inserts go on a dedicated layer whose passes equal the inner op, with no release extra pass, so both edges see the same kerf.
  - Diode taper: the **insert is cut mirrored and flipped** so the tapers mate. Otherwise the visible seam opens by ≈ (kerf_top − kerf_bottom)/2.
  - Corners need r ≥ kerf_top/2 + c, with a practical floor of 0.3 mm. No common-line cutting.
  - **Thickness:** ADVISORY if an insert board is thinner than the ground board (the whole ground would have to be sanded down).
  - **Glue:** wipe oily species (padauk) with acetone before gluing, or use CA/epoxy. Seal pale woods first and sand padauk last.
  - **The inserts are parts, not waste**: the drop-out fill and op-02 "waste" semantics don't apply to tagged insert parts.
  - Two stock profiles, an optional backer sheet, char edges shown in preview (read as a dark outline), and a glue-up + sanding guide on the assembly sheet.
- **Tile sets (M3a; purpose still open, owner leaning toward wall art):**
  - Tiles are parts.
  - **Wall-art default:** tiles mounted in an arrangement, with an **explicit common-line mode** (shared cut edges). It relaxes the duplicate-segment and closed-path checks only for tagged shared edges. Also a mounting/back-board template.
  - **Puzzle variant (option):** separate tiles with spares, **no-fit-polygon nesting**, an optional laser tray, a printed solution card and a **"not a toy / 14+" label**.
- **Flexure / lamp shades (M2f):**
  - Its own rule set: links below w_e are allowed inside the flexure zone, and density warnings there are replaced by one heat note.
  - **Seed formula** (torsion links): twist per link φ ≈ τ_allow·L_link/(G·k·t), where **t = min(link width, sheet thickness)** (the thinner section dimension) and k comes from the a/b torsion table. Rows N = θ/φ; pitch ≤ R·φ. Seeds: G ≈ 0.7 GPa, τ_allow ≈ 3 MPa [V]. Then fitted with the **bend test** (M0 T8b: link widths 1.0/1.5/2.0 mm, grain parallel and perpendicular, radius formers; 3 mm ply ≈ R 25–50 mm at best).
  - **Stock for flexures:** ply is the default. A solid species is offered for flexures only after its bend test passes. **Oak, padauk and purpleheart flexures get a hard warning** (an Advisory needing explicit acknowledgement) until a test passes. Char halos take ≈ 25% of a 1 mm link, so links < 1.5 mm are warned on a diode.
  - Unbent-length calculation and a seam joint.
  - **Lamp-shade generator:**
    - **reference radius:** r is the **inner radius set by the ring's outer diameter**; developments use the **mid-surface** (the neutral axis), r_mid = r_in + t_meas/2. Ring slots = measured thickness + fit clearance
    - shapes:
      - **cylinder:** flat development = rectangle, length L = 2π·r_mid + seam overlap;
      - **cone/frustum:** development = annular sector with slant s = √(h² + (r₂−r₁)²), R₂ = r₂·s/(r₂−r₁), R₁ = R₂ − s, sector angle = 2π·r₂/R₂, computed with mid-surface radii r + (t/2)/cos α, where α is the cone half-angle;
      - **polygonal prisms:** scored or flexure folds at the edges; **the default for solid hardwood**
    - the pattern is mapped into the developed panel with **conformal-ish correction** on cones, so motifs stay round once bent; flexure bands are placed where the bend needs them. **Bending with the lace alone is allowed only if R ≥ t/(2·ε_allow)**, with ε_allow seeded at 0.5% for ply and for solid wood with the grain running around the curve (R ≥ 300 mm at 3 mm), and **never across the grain**. Otherwise flexure bands are mandatory, or a prism is used
    - **panels:** count chosen automatically as the fewest that fit the sheet (a 200/120 × 200 mm frustum develops to a ≈ 589 mm chord, far wider than a 12" sheet), editable; **seam:** overlap tab or finger joint
    - **mounts (owner, round 16):** **pendant (E26 cord kit)** and **table lamp (E26 with harp/fitter)**, plus **LED puck or LED-strip ring** (low voltage). E27 stays available as a profile option
    - **top/bottom rings** (laser, with tabs or slots) and a fitting plate for the chosen mount (printed in M4, laser before that)
    - **bulb profile** (A19/A60, G25 globe, custom Ø×L) with max wattage, used for clearance
    - **safety (round 16):**
      - **wood shades are LED-only** (E26 LED bulbs ≤ the profile's max W);
      - **HARD:** minimum clearance from the **bulb's glass or diffuser envelope** to any wood: default 40 mm, per bulb profile (A19 → shade inner Ø ≥ 140 mm). The fitting plate is clamped by the socket's shade ring, ≥ 10 mm from the bulb base and not touching it;
      - **ADVISORY:** ventilation: open top Ø ≥ bulb Ø + 20 mm, and ≥ 20% open area in the upper third;
      - the assembly sheet carries "LED bulbs only, ≤ N W; don't leave unattended at first use; a lamp for sale needs certified electrical parts (UL-listed cord kit/socket)";
      - incandescent and halogen are not offered
    - preview: **flat panels by default plus a simple CPU 2D wrap preview in M2f**; wrapped 3D shade plus **shadow projection** onto a wall/ceiling plane in M2c (UI_DESIGN §3.3)
- **Inlay materials (owner, round 16):** mahogany, cherry, walnut, oak, padauk, purpleheart and basswood on hand; the pair changes per piece, so **fit clearance is stored per (wood pair, laser)** and each species carries its own kerf/char from its cut test (§10). Good contrast pairs: walnut or purpleheart in basswood, basswood in walnut, padauk in walnut. **Padauk's red dust and oils are widely reported to bleed into pale woods** during sanding and finishing, so the glue-up guide says to seal pale woods first and sand padauk last [V].
- **Tile-set extras:** finger-joint **tray/box generator** (laser; sized to the nested set + spares), engraved matching-rule marks, a printed solution/instruction card.

### 5.1 Edge-lit / hybrid rules (rewritten in round 5)
**A blue 450 nm diode cannot cut clear acrylic, and cannot reliably engrave it bare**, because the beam passes through. So:
- **`outline_process`:**
  - `supplier_blank` (diode default): glow layers are rectangles or discs sized to bought blanks; the outline goes on a non-output reference layer
  - `score_snap`: straight lines only
  - `co2` (owned CO₂ profile or a cutting service): cut with flame-polished edges and bare engrave, in one SVG
- **`engrave_process`:**
  - `coated` (diode): an absorbing coat (tempera paint, dark masking tape or marker) on the engrave face, engrave, then wash; steps go on the assembly sheet
  - `bare` (CO₂)
- Opaque **black or dark** acrylic can be diode-cut slowly, for **non-glow** parts only. Blue, clear and white grades transmit 450 nm. **Extruded acrylic is warned against for glow layers** (it doesn't frost well; coated diode engraving can still work).
- **Light coupling:** a 5050 LED's 5 mm emitter is wider than 3 mm acrylic, so part of the light is lost. The app prefers 5–6 mm acrylic or 4020 side-emitting strips and flags it otherwise. Channel width = strip **envelope** (incl. IP coating) + 0.5 mm.
- **Material:** **cast** acrylic for glow, since it frosts white (extruded engraves clearer). Thickness varies ±10–15%, so **measure it**. The light-entry edge is a **factory edge, sanded and polished**. Diode edges are rough; with a CO₂ profile the cut edge is flame-polished and can serve as the entry edge.

**Engraving:**
- Engrave on the **back face**: `cutFace = bottom` mirrors the geometry about the sheet's vertical axis, and a **flip fiducial** is scored on waste or the reference layer.
- Minimum line 0.4–0.5 mm, line interval ≈ 0.1 mm.
- **No labels or score marks on glow layers** (they would glow); labels go on the base or the wood.

**Glow-layer constraints** (advisory):
- **Light-entry band:** ≥ the LED pitch (≈ 17 mm at 60/m), or hidden behind the wood rim, since hotspots repeat at the LED pitch.
- **Falloff:** a model exp(−d/λ), with λ from the coated-engrave falloff coupon. Warn beyond d_max. **Alternate light-entry edges per layer** (bottom, top, left, right) fixes pitch, crosstalk and falloff at once; pieces over 120 mm need two lit edges.
- Graduated engrave density; solid areas over fine lines; adjacent glow layers differ in engraving type (line vs area).

**Base generator** (driven by the LED hardware profile, §5.3):
- **Pitch comes from the strip, not the wood.**
  - 10 mm WS2812B flat: ≥ 14 mm pitch (strip + 2 mm opaque walls).
  - 5 mm strips (2020/3535 LEDs, 144–160/m): ≈ 8–9 mm.
  - Side-emitting SK6812 4020: also offered.
  - A hybrid build is therefore a **spaced stack whose pitch comes from the base**.
- **Opaque dividers** between channels (height = LED + air gap) stop crosstalk.
- **LED-to-edge gap:** 2–4 mm, with a ledge in the slot.
- **Slot width:** measured acrylic thickness + 0.25 mm, with a shim/wedge option.
- **Strip length:** snapped to whole LED cut points; dark LEDs or jumper leads between channels are reported.
- **Power:** pixels × `mA_per_pixel` (§5.3), the single formula used everywhere → supply size, fusing, power-injection points, and a vented ESP32 bay.

### 5.2 WLED export (verified against the owner's wled-effects-studio: `native/sequence.py`, `tests/fake_wled.py`)
- **`presets.json` fragment:**

  ```
  {"0":{}, "<id>":{"n":"Layers","on":true,"bri":128,"transition":7,"mainseg":0,"seg":[...]}}
  ```

  Each segment:

  ```
  {"id":k,"n":"L3 glow","start":a,"stop":b,"startY":y0,"stopY":y1,"grp":1,"spc":0,"of":0,"on":true,"rev":bool,"fx":0,"col":[[r,g,b],[0,0,0],[0,0,0]]}
  ```

  - `stop` is **exclusive**.
  - Layers map to segments in daisy-chain order; gap LEDs belong to no segment.
  - `rev` is set so effects run the same way on every layer.
  - `startY`/`stopY` only for 2D (rectangular segments).
  - The segment limit comes from the **LED controller profile** (§5.3: ≈ 32 on ESP32, ≈ 16 on ESP8266).
  - In 2D, segment `start`/`stop` are **X columns** and `startY`/`stopY` are rows, not LED indices.
  - Multiple ledmaps (`ledmap1..9.json`, format `{"n":..,"width":W,"height":H,"map":[...]}`) can be selected per preset with `"ledmap":n`, for alternative depth mappings.
- **cfg hint:** `hw.led.total`; ABL **per output** (`hw.led.ins[i].ledma`, `maxpwr`) and global `hw.led.maxpwr`, using the per-chip mA from the LED profile (§5.3).
- **Studio shape export** (best integration): `{"kind":"shape","parts":[{"kind":"strip","params":{"n":..,"pitch":1},"pos":[x,y,z_layer],"rot":..}]}` in LED-pitch units. The studio's `power_plan.py`, `build_sheet.py` and effect simulator then work unchanged. An optional **ledmap** (layers × LEDs as a 2-D matrix) lets 2-D effects sweep through depth.
- The §9 glow preview stays **static per segment colour**; animation belongs to the studio. **Built (Dec 2026):** `ll_render::glow` bakes a light map per art layer's front face and one for the surface behind (back panel, wall, or a backlit diffuser from behind) from the WLED setup's pixels (`scene::lights`), each LED a cosine lobe with inverse-square falloff, blocked by any layer between that is closed at the ray's crossing (its cut field); strips and a forward ring's band glow. `mockup --night`, the 3D view's Lit switch. Not yet: bounce, frame/comb occlusion, per-segment colours, bloom.
- **2D matrix export** (backlit matrix, §5.4). The owner's studio already implements WLED 2D (`native/matrix2d.py`, `shapes.py` part kind `"panel"`, `device_wiring.py`), so LL Studio **exports into it** and does not re-implement matrix walking:
  - a cfg fragment in exactly WLED's form, `hw.led.matrix = {"mpc":N,"panels":[{"w","h","x","y","b","r","v","s"}]}` (x/y pixel offsets; b/r start corner; v vertical; s serpentine)
  - a studio **shape** with one `panel` part per physical panel `{"w","h","pitch","serpentine","vertical"}`. The studio uses **LED-pitch units** (pitch 1; shapes are fitted to −1..1), so a non-square strip-grid sets pitch to its X/Y ratio. The panel part has no start corner: **the cfg owns the wiring**.
  - the **through-light mask as `2d-gaps.json`**: a **flat int array, row-major over the virtual W×H matrix, length exactly W×H** (WLED and `layout()` silently ignore a shorter file; an acceptance test checks the length). 1 = shown, 0 = counted but dark, −1 = not counted. Hidden pixels stay in the chain and the effect geometry, but draw no power or heat. A ledmap with −1 would distort effects, and segments can only be rectangles.
  - **M5 acceptance:** exported cfg round-trips through the studio's `matrix2d.panels_of()`/`layout()` and runs against `tests/fake_wled.py`.
- **Built (Dec 2026), `ll_engine::wled`:** every export with LED rings or a light board writes `wled/`: `presets.json` (preset 1, a segment per ring, back to front: edge-lit back, gap rings from the back gap, front wash; each ring from the bottom wire channel, clockwise from the front), `cfg_hint.json` (`hw.led` total, outputs by chip and voltage, `ledma`, `maxpwr` from the same supply sizing as the BOM; no pins; not for upload, since WLED replaces its whole config), `leds.json` (every pixel as `{x,y,z,i}` in LED pitches for the studio's points import) and `README.txt`. The light board is a 1-panel serpentine matrix from the top left with `2d-gaps.json` (1 / −1, exactly W×H); its runs now sit on one column grid (the offset of 16 that fits most LEDs) so the matrix is square. A light board with rings goes in `wled/board/` for **its own controller**: WLED maps LEDs after a gapped matrix as if it had none. mA per pixel comes from the strip's listed W/m when it has one (BTF ECO 60/m: 37 mA), else the chip's (§5.3). Grouped-pixel boards (WS2811) and FCOB/custom/non-addressable strips are reported and left to set by hand. **Acceptance run:** the board's cfg and gaps through the studio's `matrix2d.panels_of()`/`layout()` put every LED on its own cell, and the rings' presets through `fake_wled.py` give contiguous segments ending at the total. **Depth map (built):** with 2 or more rings, `wled/depth/ledmap.json` (rows = rings back to front, columns round from the bottom, each pixel once, shorter rings spread) and `depth/presets.json` (rows as segments; the whole piece as one 2D segment). It must be the boot `/ledmap.json` (WLED reads width/height only there; 0.15 needs 2D set and caps at 128). **Studio project (built):** `wled/studio_project.zip` (and the board's) is a project zip whose `project.json` holds a `shape` geometry with a `points` part per ring (named, with inward normals; the board's normals face the viewer), loaded and resolved by the studio's own `Geometry`/`shapes`. A `panel` part was not used: the board's runs are clipped to its shape, so its LEDs are points, and the 2D wiring is in the cfg. **Controller profiles (built):** `led::CONTROLLERS` (ESP32-S3 default, ESP32, S2, C3, ESP8266) with WLED 0.15's digital outputs and segment limits; `make.led_controller`, `--wled-board`, Make → WLED board; outputs and segments are checked, and a light board over 500 LEDs is split over 2 outputs at a run end. GPIO pins and level shifters stay the owner's (the files hold no pins).

### 5.3 LED hardware profiles (BTF-Lighting built-ins; RESEARCH §16, corrected in round 7)
Each profile records:
- chip, voltage, colour order
- **`leds_per_m`, `pixels_per_m`, `leds_per_pixel`** (separate: FCOB/WS2811/WS2814 drive several LEDs per IC). WLED counts, segments and power always use **pixels**.
- PCB width and the **full envelope** (w×h incl. IP coating: IP30 bare; IP65 silicone top ≈ same width, 4–5 mm tall; IP67 sleeve ≈ 12–13 mm wide, 5–6 mm tall)
- emitting direction (top/side) and emitter size
- cut unit
- **mA per pixel at full white, by chip:**

  | Chip | mA per pixel | Notes |
  |---|---|---|
  | WS2812B 5 V | **55** | matches WLED ABL and the studio's `power_plan` default |
  | WS2815 12 V | **12–15** | WLED preset 12 |
  | SK6812 RGBW, all 4 channels | **≈ 80** | WLED ABL scales RGBW by ¾ |
  | FCOB | per pixel segment | |

- rail resistance `ohm_m`, measured or from copper weight
- data notes: WS2815/WS2813 backup line (WS2815 BI to GND on the first pixel)

An **LED controller profile** (ESP32 / ESP32-S3 / ESP8266 board) records GPIO outputs, segment limit and level-shifter presence. It is part of the M1 schema (versioned, ARCHITECTURE §10) as a stub; its data comes in M5. Large matrices (e.g. > 500 px) are split across **2 GPIO outputs** to keep the frame rate up.

**Built-in strips** (every number overridable; [V] where sources conflict):

| Strip | Densities / variants | Notes |
|---|---|---|
| WS2812B 5 V | 30 / **60** / 74 / 96 / **100** / 144 per m | 10 mm, or 12 mm for 74/96/144 [V] |
| WS2812B **ECO** | same | alloy bond wire in the package; **not** thinner rails or more voltage drop |
| WS2813 5 V | | dual data line |
| SK6812 RGBW 5/12 V | 30 / 60 / 144 per m | **WW / NW / CW** white variants (white temperature is the reason to buy) |
| WS2815 12 V | 30 / 60 / 100 / 144 per m | GRB |
| WS2811 12 V | 60 LEDs/m = 20 px/m | 3 LEDs per IC, cut every 50 mm |
| WS2814 RGBW 12/24 V | | grouped pixels |
| FCOB WS2812B 5 V | 180 LEDs/m [V] | |
| FCOB WS2811 12/24 V | 630 / 720 / 864 LEDs/m | pixel = cut segment, 41.5–82.5 mm [V] |
| SK6812 mini-E / 2020 4–5 mm, SK6812 4020 side-emitting 5 mm | | [V] BTF availability |

**Built-in panels** (WS2812B 5 V flexible FPCB):

| Panel | Size | Pitch |
|---|---|---|
| **16×16** | ≈ 160×160 | 10 mm |
| 8×32 | ≈ 80×320 | 10 mm (usually 8-LED serpentine columns) |
| 8×8 | ≈ 80×80 | 10 mm |

Butted panels keep the 10 mm pitch across seams (edge LEDs sit ≈ 5 mm from the board edge), and there is a measured-gap override.

**Rules:**
- **Measure one unit.** Listings vary by ±1 cm, so generators use measured values.
- **Wiring is not assumed.** The serpentine pattern and start corner vary by batch. A **wiring-probe preset** (lights px 0, 1, w, w+1) plus the studio's `device_wiring`/`camera_map` confirm it.
- **Power and heat:** peak = pixels × mA. That is a nameplate figure; FPCB traces sag well below it at full white.
  - **Wiring and fusing follow the supply, never ABL.** ABL is firmware: a config reset, reflash or bad preset removes it. So:
    - every feed wire is sized for the **supply's rated current**, with an **inline fuse per feed** rated at or below the wire's capacity
    - **HARD check:** supply current ≤ what the feed wiring and fuses can carry
    - fuse, supply amps and wire gauge go in the BOM
    - for example, a 20×20 = 400 px strip-grid peaks at ≈ 22 A at 55 mA, so a smaller supply plus fusing is chosen deliberately
  - **ABL is sized for heat:** default ≈ **0.02 W/cm²** (≈ 1 A per 16×16 panel, about 7% of its 14 A nameplate). Indoor backlight behind a diffuser typically needs 5–25%, so this is a conservative start the user can raise.
  - **Advisory warning above 0.03 W/cm²** in a closed box; **HARD requirement above 0.05 W/cm²**: vents and the aluminium plate must be in the build. **Diffuser material is recorded**: PMMA softens near 80 °C, but many "opal" sheets are polystyrene (≈ 70 °C).
  - **Feed panels at both ends** (BTF panels have extra power leads), and mark injection points.
  - Panel power is modelled as a **2-ended feed per panel**. The studio's 1D `power_plan` ladder applies to strips only.
- **Signal integrity:** the BOM includes a **74AHCT125 level shifter** and a 330 Ω series resistor. Warn when a data jumper between channels is longer than about 30 cm.
- **Edge-lit picks:**

  | Strip | Why |
  |---|---|
  | SK6812 RGBW (W temperature chosen) | whites |
  | FCOB | dot-free entry band |
  | 4020 side-emitting | tight pitch, better coupling into 3 mm |
  | WS2812B 60/m | general default; **on 3 mm acrylic the default switches to 4020 side-emitting** (or 5–6 mm acrylic), so the default build doesn't warn against itself |

### 5.4 Backlit matrix (addressable backlight)
- **Stack:**
  - backlit wood lace (no backer)
  - the **diffuser accessory**: route per the §9.2 part table (buy or print on a blue diode; laser-cut opal acrylic only on a CO₂ profile)
  - an **LED matrix source** on an **aluminium back plate** (spreads heat; MDF only with a low ABL) with an **insulating layer** (Kapton or thermal pad; scratched FPCB mask and injection joints short on bare aluminium), a laser-cut wire channel and adhesive-pad zones
  - a box with wire exit, vents and a controller bay
- **Matrix sources:**

  | Source | Notes |
  |---|---|
    | **Strip-grid (default for 12" pieces)** | **WS2812B 100/m** rows (10 mm LED pitch along the strip; PCB width ≈ 10 mm [V], reported 12–14 mm). Rows = floor(window_h / row pitch) with **row pitch = measured PCB width + 0.5 mm** (≥ 10.5 mm); columns = floor(window_w / 10 mm). Computed from the **actual window**: a ≈ 230 mm window gives ≈ **15–21 rows × 23 columns**, a non-square raster with X/Y pitch in the shape export. Serpentine; a WLED matrix with `mpc=1`. Cheaper, with feedable rows and no overhang |
  | **BTF panels** | 16×16 / 8×32 / 8×8, for windows that are multiples of 160/80 mm. **Mixed sizes are exported through `hw.led.matrix` with per-panel w/h** (the studio's `layout()` handles it; [V] on a device), with a ledmap as fallback |
  | The app also offers | an oversized box (rim overhang) or a smaller window, and reports uncovered or overhanging areas |

- **Diffuser** (defaults, then replaced by the **diffuser *distance* coupon**, M5; **built Dec 2026:** `print-coupon --diffuser-distance [--strip]`, 5 cells at 5–25 mm over the owner's strip, read into `make.backlight_distance_um` / `--backlight-distance` and `make.ring_standoff_um` / `--ring-standoff`):
  - one opal sheet at **≈ 15–20 mm (1.5–2× pitch)**; a layer only 2–3 mm off the LEDs does almost nothing at 10 mm pitch
  - an optional second sheet ≈ 8–10 mm further
  - optional laser-cut **egg-crate baffles** for a crisp pixel-art look (**built Dec 2026**, `ll_engine::baffles`, `--baffles`: slats on the board's own grid, half-lap slots, strip notches, clear of the stacks, packed and labelled on sheets; the glow preview doesn't model them yet)
  - box depth is derived from these distances
- **Preview diffusion model:** each pixel is blurred with a kernel sized from the distances. The preview flags visible dots or bleed relative to the lace's smallest through-holes.
- **Through-light mask:** pixels with no through-light path are exported **dark in `2d-gaps.json`**, which saves power and heat. No LED sits under a wood rim doing nothing. (**Built Dec 2026:** `wled::mask_dark` against `backlit::through_light`'s region, an LED lit if open lace lies within the board's distance of it; the supply is sized for the lit ones.)

## 6. Geometry and DFM engine
### 6.1 Numerics and determinism
- **Coordinates:** i_overlay integer API (**pinned with `=`; version confirmed in M0 T9, ADR-0003**; upgrades regenerate goldens), **i32 µm, range ±2³⁰ (±1.07 km)**.
- **Arithmetic:** all own area, cross and distance² maths in **i64** (i128 for products of products).
- **Round joins:** an arc's step is `2·acos(1 − tol/r)`, computed per radius, at most 45° (`ll_core::moved`, which draws the offsets itself since M12; ADR-0003's update). The clipper2 fallback is *not* drop-in, because its outputs differ, so goldens are per engine.
- **Floating point and determinism:** the rules (libm-only transcendental maths via clippy `disallowed-methods`, own arc flattening, our own SplitMix64 + Xoshiro256** RNG (ARCHITECTURE §3), no hash-ordered collections, Windows-vs-Linux SVG hash CI) are in **ENGINEERING §8**; spade's exact predicates are fine.
- **Faces and kerf:** the top face is the laser side. Per preset: `kerf_top`, `kerf_bottom`, `char_halo`, and a "front = laser side / honeycomb side" option.
  - Width and reveal checks on the **front** layer use `kerf_top + 2·char_halo`.
  - Glue contact and fit features use `kerf_bottom`.
  - Thresholds: `w_e = w + kerf_eff`, `g_e = max(g − kerf_eff, kerf_eff)`. **`kerf_eff` = kerf_top + 2·char_halo on the front layer, kerf_top on other visible faces, kerf_bottom for glue and fit features.** If "front = honeycomb side" is chosen, all layers are mirrored and the front uses kerf_bottom plus the bottom-face char.
  - **Kerf is stored per (material, op class: inner | release)**, since extra release passes widen the kerf, **and per machine axis** (kerf_x / kerf_y): a diode's rectangular spot makes X and Y kerf differ [S: LightBurn forum, anecdotal]. If |kerf_x − kerf_y| > 0.03 mm, fit and inlay features are offset per edge direction (Minkowski sum with an axis-aligned rectangle of half-widths kerf_x/2, kerf_y/2); otherwise checks use the larger of the two.
  - **ε_s = 10 µm** (snap grid cell), **ε_c = 20 µm** (cluster diameter). ISR drift is asserted per segment (≤ 2 grid cells) in debug builds and the degenerate corpus.
  - **Clean runs before construction.** Construction features (key notch, micro-tabs, labels, jig) are **validated, not cleaned**: their generators must emit valid geometry, and a violation is a hard error at that feature.
  - **Kerf offset = 0 downstream (every adapter).** The app compensates kerf itself, so the export contract and assembly sheet state that LightBurn/XCS/Glowforge kerf offset must be **0**. The test cut measures kerf with a **10.00 mm square part + 10.00 mm square hole** per op class (M0 T7):
    - **why both:** caliper outside jaws always touch a part's widest section, which is the bottom face. So the part gives kerf_bottom, P_b = 10 − k_b. The hole gives kerf_top from inside-jaw blades ≤ 0.5 mm below the top face, H_t = 10 + k_t, and kerf_bottom again from the back, H_b = 10 + k_b. The two kerf_bottom readings must agree within 0.04 mm
    - **no-calipers path:** a **kerf comb** (10 strips 5 mm wide in a 50 mm window). The end gap at the bottom face is G_b = 11·k_b, and at the top face G_t = 10·k_b + k_t, read with a feeler set
    - the board is cut twice, turned 90° between cuts, to separate machine axis from grain
    - with the seeds 0.22/0.12, the diode taper makes the bottom face ≈ 0.10 mm wider than the top
    - **double compensation** is reported only when the part is **oversize** by ≥ 0.15 mm; undersize means the real kerf is larger than the seed, so the kerf is updated instead
- **Export simplification and arcs:** i_overlay outputs polylines, so arcs are lost after the inset. Export therefore **refits biarcs and arcs** to final contours (0.02 mm tolerance; source-arc provenance used as a hint), writes SVG `A` or cubics (whichever M0 shows LightBurn imports best), and falls back to polylines simplified at 0.03–0.05 mm. The result is fewer nodes and less GRBL stutter.
- **Inset margin:** the inset targets `wall = w_e + m_num`, where `w_e` already uses the layer role's `kerf_eff` (no second front-kerf term), with `m_num = 2·ε_s + ε_c + flattening sagitta + max(fit tolerance 0.02, fallback simplify tolerance)`.
  - The fallback simplify tolerance is capped at **0.03 mm**, so m_num ≈ **0.08 mm**.
  - Snapping, clustering, refitting and simplifying then cannot break the guarantee.
- **Order:** generate → node (§3.1a) → compose (§3.1) → (clean in suspect zones) → construction → refit/simplify → snap → **validate the written geometry** → write. δ = 0.05 mm emptiness tolerance.
- **Provenance:** i_overlay `EdgeOverlay` per-edge data carries the element id.

### 6.2 `classify()` / `clean()` (safety net; unchanged spec from v2.1 §6.2)
- Sliver-filtered thin-part classification (island / neck / protrusion / corner-wedge cusp).
- Pass 1 may remove; passes 2–4 only add (thicken within the gap-safe Free region), else hard error.
- Damage report per element; protected elements regenerate or error.
- Runs **only in suspect zones** (§6.3).

### 6.3 Validators: tiered and performance-shaped
- **HARD** (export blocked):
  - layer not a single connected sheet (spaced, glued, backlit, backlit-matrix and single-layer modes; inlay inserts and tile-set tiles are tagged parts with their own rule)
  - LED supply current exceeds the feed wiring or fuse capacity (§5.3)
  - accessory does not fit its stock (jig, spacers, base, back plate)
  - unsupported operation for the machine profile (e.g. cut on fiber/galvo, clear acrylic cut on a blue diode)
  - open cut paths
  - sheet/stack fit
  - labels outside hidden zones
  - duplicate assertion (except shared edges tagged in the tile-set **common-line mode**, §5.0, which also exempts those edges from the closed-cut-path rule)
- **ADVISORY** (acknowledge to export; a "hard warning" elsewhere in this plan means an Advisory that needs an explicit per-item acknowledgement):
  - width, gap, reveal, neck strength, acute corners
  - density/heat, glue coverage, cut time
  - edge-lit falloff and light-entry band
  - aesthetic warnings
- **INFO** (shown, no acknowledgement): faces turned solid by the filter, re-rolls, cleaned slivers. Severity mapping and `IssueId`: ARCHITECTURE §3.
- **Budget (honest version, round 5):**
  - **Interactive:** cheap checks only (face filter, analytic reveal estimate, graph connectivity, density SAT), **< 300 ms per layer**.
  - **Export:** full validation in the background, **≤ 3 s per layer and ≤ 20 s per 7-layer stack**; **20k-cell Voronoi layer ≤ 0.5 s** to arrange.
  - These are **budgets** (criterion wall-clock on the documented reference machine, checked before releases), not CI gates; the CI **gates** are gungraun instruction counts (base vs head). Definitions and the reference machine: ENGINEERING §7.1. Re-measured on mandala layers in M2a, where motif booleans make most of the layer a suspect zone.
- **Connectivity:** face-only layers use **graph connectivity** of the arrangement to the rim. Layers with boolean steps use the i_overlay shape count; that whole-layer overlay is already paid for by the composition steps.
- **Duplicates:** per op, a segment-hash check on final contours (cheap). This replaces v2.1's "impossible by single union" argument, which no longer holds.
- **Drop-outs:** waste holes < holeMin are filled by the face filter (generated art) or flagged (imports).

| Check | Method (fast path) |
|---|---|
| Width / gap in lace | **face-wise**: wall width is guaranteed by the inset construction; gap = the **hole-opening rule** (§3.1a face filter: opening radius ≥ g_e/2), which also catches thin lobes that a plain "eroded by g_e/2 is non-empty" test misses (also feeds the face filter); parallel per face |
| Width / gap elsewhere | `classify()` only in **suspect zones** (rim/silhouette clip band, motif booleans, iso-field regions, `clean()`-touched areas, construction features, imports), tiled with halo t, run in parallel; validator arc tolerance from δ (≈ 30 µm) |
| Reveal | interactive: **analytic per operator** where one applies. Export: **full tiled boolean check** of V_i = M_i \ ⋃_{j>i} M_j for every layer (the role-based composer has no analytic form, so no sampling) |
| Connectivity | face-only layers: graph connectivity of the arrangement to the rim; layers with boolean steps: exactly one i_overlay shape (outer CCW + holes) |
| Neck strength | necks from `classify()`; **w_req(θ) = w·(1 + (a−1)·sin²θ)·max(1, k·L/L0)^p**, where θ is the angle between the neck axis and the grain. a is the grain factor: ply a = 1; seed 1.5 for light and medium species, 1.8 for oak, padauk and purpleheart; fitted from the along/across bridge ladders. k, p and L0 are per material (seeds k = 1, p = 1, L0 = 10 mm) and fitted on the test cut. The grain angle comes from the stock grain axis and the piece's grain alignment (nesting keeps it). **As built (Dec 2026):** the generators keep `ll_core::hold::neck`, w·max(1, L/35 mm + 0.2) up to 2.4 w, for the bridger's bars, the mazes' walls and the street maps' dead ends (§3.1's bridge placers, 4), and every layer is checked for it with a quarter to spare: `hold::weak` thins the wood to its middle lines, finds each place whose cut would let something go, and reports the ones that hold more than they should (`validate::thin_bridges`, `IssueCode::ThinBridge`, Advisory, in S10b). a goes by the bar's angle to the grain. What it leaves out: the board's thickness |
| **Density / heat** | **energy density** Σ P·L/v (× passes) per 20 mm window on a 1 mm grid → summed-area table, in J/cm². Warn above the material×machine **`rho_max`**, fitted from the coupon two-order heat patch, so it scales across diode and CO₂ automatically. **Wall-at-risk:** walls ≤ w_e + 0.5 mm inside hotspots above `rho_max`, one warning per region. **CO₂ extras:** flame-up risk on slivers and drop-outs, and honeycomb flashback on the back face, both advising pins/blade bed and strong air |
| Glue coverage | §6.5 |
| Cut time | §7.3 model × passes; per sheet and per layer vs budget |

### 6.4 Spaced-mode specifics (from v2.1 §7.1)
- Hidden region `∪_{j>i} deflate(S_j, d_ij·tanθ)`.
- Front rim border ≥ frameLand + d·tanθ.
- Spacer kit default, nested in offcuts.
- Labels: single-stroke font, scored, in hidden zones only, **front layer never labelled**, numbering **1..N back→front**.

### 6.5 Glued-sheet specifics (round 4 rewrite)
- **Glueable zone:** `G_i = erode(M_i ∩ M_{i+1}, squeeze 1.75 mm)`. The erosion keeps glue away from every hole edge of both layers; round 4's visibility mask was a no-op and is dropped.
- **Rule** (advisory): area(G_i) ≥ **8–10%** of area(M_{i+1}), **and every point of M_{i+1} lies within R = 35 mm of G_i** (coverage radius, which prevents lift and rattle).
- The assembly sheet prints a **glue-dot map**. Recommended: CA/PVA dots or film adhesive. Clamp with a flat caul plus weight, never point clamps.
- **Glue needs bare wood:** lace is pre-sealed (§7.4), but PVA bonds only to the sealer film. So every non-front layer gets an **op-00 low-power engrave of its glueable zone G_i** on the top face before its cuts, which removes the sealer under the hidden glue dots. The assembly sheet also says to scuff glue zones with 180 grit if the engrave was skipped [S: woodworking forums].
- **Solid-wood movement:** solid boards move ≈ 0.18–0.33% across the grain per 1% moisture change, so a 260 mm oak layer moves ≈ 3 mm over an indoor season [S].
  - **ADVISORY:** in glued mode on solid stock, all layers must share one grain axis.
  - **Warning:** when the layers' movement coefficients differ by > 0.08 %/%MC.
  - **Glue dots** are concentrated in a band ≤ 60 mm wide across the grain centre line.
  - **Assembly sheet:** "Acclimate boards ≥ 7 days in the room; cut all layers in one session; glue up the same day."
- **Alignment** (identical outer outlines can't locate one another; a single 3 mm ring can't register a 21 mm stack):
  - **registration pins (primary):** 2 holes for 3.0 mm dowel or brass rod in the hidden areas of every layer except the front, sized from the peg-fit test cut
  - **outline fence:** either ceil((N−1)·t/t_sheet) stacked rings glued to a base board, or 2 L-fences of the same height (outline + 0.2 mm on ply, + 0.4 mm on solid wood, 8 mm wide)
  - a **hidden rotational key** (notch or pin) in back layers
- **Jig fallback (M2b):** the jig must pass the accessory fit check. When outline + fence exceeds the stock (e.g. a 290 mm glued piece on 12" sheets), the ring becomes **segmented** (4 arcs with dowel joints, nested anywhere) or **corner locators** (2 L-blocks + the rotational key).

## 7. Output and production
### 7.1 Export contract (LightBurn is the reference adapter; round 4: release cuts split out)
| Colour | Op | Notes |
|---|---|---|
| 00 `#000000` | engrave (fill) | edge-lit art, textures |
| 01 `#0000FF` | score | labels, locators, grain arrows |
| 02 `#FF0000` | **inner cuts** (all holes) | |
| 03 `#00E000` | **release cuts** (part outlines) | extra passes come from the machine's LightBurn layer settings |

- **The SVG cannot carry passes, power or speed.** Profile passes feed only the time model and the assembly sheet. The LightBurn path ships a per-machine `.lbrn2`: since Dec 2026 generated (`ll_export::lbrn2`, `--lbrn2 [TEMPLATE]`, the app's + LightBurn), with the user's saved template's settings when given.
- **Export adapters**, chosen by `target_software` in the machine profile:

  | Target | Adapter |
  |---|---|
  | **LightBurn** (GRBL or Ruida) | the 4-colour contract above; layer-setting guidance per controller: Ruida **min power ≈ 0.85·max for cuts** (lace is mostly decelerating corners; the coupon tunes it), ramp and perforation off; GRBL **`M4` dynamic power** for cuts; CO₂ score floor = tube minimum firing level (≈ 10–12%) |
  | **K40 Whisperer** | release cuts **merged into red** (Whisperer reads only red/blue/black and does inside-first itself); green would be silently ignored. **Warning shown:** the app's heat-spread order and `release_extra_passes` are lost (Whisperer orders paths itself). Verified only by a golden-file test, since the owner has no K40 |
  | **LaserGRBL / xTool XCS** | **one SVG per op**, numbered in run order |
  | **Glowforge** | colours plus a step-order instruction on the assembly sheet; warns that path order within a step isn't controllable, so heat spreading is lost |
  | **Direct G-code for GRBL** | exact order, software-independent (M10) |

- **Sheet outline:** goes on LightBurn tool layer **T1** (shown for alignment, never fired).
- **For the LightBurn adapter**, layers run 00 → 01 → 02 → 03, giving **sheet-wide inner-first** (all holes of all parts, then all outlines), and heat-spread order relies on file order with optimisation off. Other adapters state on the assembly sheet which of these guarantees they keep.
- The template has **all LightBurn cut optimisation off**, including "Cut inner shapes first", which is itself a reordering. Inner-first comes from layer order 02 → 03, and heat spreading comes from file order. The M0 spike verifies that LightBurn keeps file order with optimisation off.
- **Heat-spreading hole order:** spatial stride/interleave with a minimum distance from the last k cuts. Travel at 100+ mm/s against cuts at 5–10 mm/s makes this nearly free.
- **Start points:** at concave vertices or corners, not mid-edge.
- **Hold-down:** marks for pins or magnets in sheet margins and waste (scored crosses), plus optional **micro-tabs** (0.3–0.5 mm) placed only in hidden rim zones of back layers.
- **SVG rules:**
  - width/height in mm with viewBox 1 unit = 1 mm
  - `<path>` only, absolute coordinates
  - no transforms, `<use>`, clip, `<text>` or CSS
  - `fill="none"` and an exact stroke colour
  - cut paths closed
- **Hidden region and labels:** the hidden area H_i (ARCHITECTURE §4 S5; same definition as §6.4). Labels never go on the front layer or on glow layers.

### 7.2 Deliverables
- **Sheet SVGs** (primary):
  - nested by stock and paint group
  - skyline packer with 0/180° rotation
  - **front layer nested centrally**, away from warped sheet edges
  - copies count; offcut filling
- per-layer SVGs
- **accessories:** spacer kit, back panel, doubled hanger plate, registration pins + outline fence, **stacked-ring frame** (M2b), diffuser (backlit; laser only on CO₂ profiles, else buy/print per the §9.2 table), LED base (edge-lit)
- **overlay as PNG only**
- assembly sheet (**HTML**, opens in the browser and prints to PDF; UI says "Assembly sheet (opens in browser)")
- cardboard proof export
- WLED exports (§5.2): `presets.json` fragment, cfg fragment (ABL, `hw.led.matrix`), `2d-gaps.json`, ledmaps, studio shape JSON
- backlit-matrix accessories: box, aluminium back-plate drilling/adhesive template with insulating-layer outline, diffuser frames, baffles; BOM with supply, fuses and wire gauge
- adapter variants: per-op numbered SVG sets (LaserGRBL/XCS), the K40 merged-red file, the per-machine LightBurn template (user-saved until the M10 `.lbrn2` generator)
- 3D outputs: PNG mock-ups (M2c), GLB (M4), Bambu project 3MF / generic 3MF / STL per printed part (M4), grams/metres/cost per filament (line + colour)
- **cut order:** the front layer's **sheet** is cut first (most detailed, most likely to fail, so a failure wastes one sheet). **Within** a sheet, holes are ordered for heat spreading (§7.1)
- project file `.llproj` (ADR-0006): RON model + history + verbatim sources + `exports.ron`; derived geometry and pictures live in the per-user cache, never in the file
- **file names:** default pattern `{nn}_{piece}_{layer}_sheet{X}_{stock}.svg`, e.g. `01_lotus_L7of7-FRONT_sheetA_walnut.svg` (Preferences → filename pattern); numbered in **cut order**

### 7.3 Cut-time model (per controller)
`t = Σ L·passes / v_cut + Σ shapes·t_shape (laser on/off, lead-in) + [segment-rate floor, GRBL only] + trapezoidal travel + corner model + raster engrave model (line interval, overscan) for op 00`

| Controller | Model |
|---|---|
| GRBL / ESP32 diode | segment-rate floor; accel 500–2500 mm/s² |
| Ruida / Trocen | buffered DSP: no streaming floor; accel (cut 2000–5000) and **corner speed** dominate on lace |
| Galvo | jump and mark delays |
| m2nano (K40 stock board) | segment-rate floor like GRBL (slow USB streaming); accel ≈ 1000 [V] |
| xTool (XCS) | GRBL-like model; XCS's own estimate preferred when available |
| Glowforge | no model; "use the app's estimate" |

- Calibrated from one coupon run against a stopwatch.
- Also reports the delta to LightBurn's own preview estimate, as a regression check.

### 7.4 Finishing defaults (lace)
- **Pre-seal or stain before cutting** (shellac or spray lacquer; **lacquer cured ≥ 24 h before cutting**, for fire safety), **no masking** on lace layers, on diode and CO₂ alike (pre-seal is the lace default; masking is for low-density layers); wipe off residue with alcohol or degreaser afterwards.
- **Seal evenly:** in spaced mode, seal both faces equally, since one-sided sealing cups solid 3 mm lace. In glued mode, seal the front faces and finish the exposed back of the backer.
- After cutting: **spray finish only**. Sanding char out of lace is impossible, so the design assumes dark edges.
- Warn that water-based stain warps 3 mm sheet: weight it flat before cutting, since focus depends on flatness.
- **Hold-down:** the board must lie within 0.5 mm of flat under a straightedge over each part. Pins or magnets go within 20 mm of every part outline, and focus is set at the part centre. Solid boards lift as stress is released during the hole cuts, so a **sacrificial release-depth check on the waste** is cut first.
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
- **Region-tagged SVG import (M2b).** SVG groups or ids (head, ear, wing, body, eye) become sub-regions. Each region gets its own family, scale, orientation and **layer offset**: body further back, head forward.
- **Feature strokes** (solid ear edges, leg gaps) and **solid eyes with a highlight hole**.
- **Edge clean-up:** faces cut to under 40% of their area by the silhouette are merged into the rim.
- **Direction-field flow** (pattern following the form, feathers along the wing): built in M3a (`ornament --pattern flow`, best inside your own outline).

## 9. Preview and the second fabrication route
### 9.0 2D preview
- **Vector canvas:** triangulate once per result with **i_triangle** (even-odd, from IntShape) into persistent GPU buffers drawn by a **wgpu paint callback** (`CallbackTrait`); pan/zoom change only a uniform. On the OpenGL (glow) fallback the canvas draws a **coarse `egui::Mesh`** (simplified, cached per zoom step). Design: ARCHITECTURE §9, ADR-0002.
- **Shadow raster:** tiny-skia (even-odd).
- **Modes:**
  - finish plan
  - unpainted
  - **backlit through-light**
  - **edge-lit glow simulation:** exp(−d/λ) falloff (λ from the coupon) plus hotspots at the LED pitch near the entry band; masked by wood layers in hybrids; static per segment colour (animation belongs to the WLED studio)
- **Inspection:** per-layer solo/peek, hidden-region overlay, issue markers with fix buttons.

### 9.1 3D preview (finished piece + basic LED light) — revised in round 10
**One source of truth.** The 3D scene is built from the **exact exported geometry** of every physical part (art layers, frame, spacers or combs, back panel, diffuser, LED source, base). Each part sits at its true stack position from **measured thicknesses + gaps**, so the preview shows the true assembled depth.

**Meshing (`ll-mesh`: triangulation from M1 for the canvas, extrusion in M2c; a wgpu-free crate that outputs plain vertex/index data, shared by `ll-render` and `ll-print`).**
- Plain extrusion: triangulated caps (i_triangle) with **one cap index buffer shared by top and bottom**, plus side walls.
- Per-layer meshes are built on worker threads, keyed by the layer's Merkle stage key (ARCHITECTURE §7), so only a changed layer rebuilds. The old mesh stays on screen until the upload completes.
- The interactive level of detail uses a **coarser arc-flattening tolerance applied to the source curves**, never simplification of integer polygons (which can self-intersect).
- Budget: ≈ 0.5M triangles per 260 mm lace layer, ≈ 4M for 7 layers, plus the shadow pass. The target is 30+ fps on an integrated GPU. Above that, the coarse meshes are used.

**Renderer (`ll-render`, custom wgpu; confirmed as the right choice in round 10):**
- **Offscreen pipeline.** egui's paint pass has no depth buffer and egui's own format, so `prepare()` renders with egui's encoder into the app's own targets (**Rgba16Float + Depth32, 4× MSAA**, which is mandatory for 1 mm bridges). Then it resolves, **tone-maps (AgX)**, and the result is shown as a native texture (`register_native_texture` → `egui::Image`). PNG stills reuse this exact path.
- **Shadows.** One **orthographic 4096² map** fitted to the piece + wall (≈ 0.1 mm per texel), with no cascades.
  - Back faces only in the shadow pass (the slabs are watertight).
  - Slope-scaled + normal-offset bias, capped well below the 3 mm thickness and the gap.
  - **PCF with blocker-distance penumbra** (cheap PCSS): the penumbra growing with the gap *is* the depth cue.
  - Re-rendered only when the light, geometry or exploded offset changes.
- **Glued-stack contact shading:** a **baked 2D AO term**, a distance field from the outline of the layer above onto the top face below. This is exact and cheaper than SSAO.
- **Materials:**
  - **char gradient** across the wall depth (darker on diode)
  - **smoke-stain halo** on top faces near cuts (2D distance field; what reads as "laser-cut")
  - finish colours
  - **procedural grain in sheet coordinates** from the nest placement, so grain direction matches the real cut
  - acrylic: alpha-blended, sorted by layer z (always correct for parallel planes); no transmission
  - printed parts: flat colours per filament
- **Bloom:** a dual-Kawase mip-chain on the HDR target.
- **Fallback (ADR-0002):** if wgpu can't initialise, the app restarts on eframe's OpenGL (glow) backend: the 2D canvas draws coarse-LOD `egui::Mesh` layers (§9.0), and 3D is disabled with a message. There is **no second 3D renderer**.

**Basic LED light simulation (M5).** It reuses the §5.4 diffusion pipeline, so 2D and 3D agree:
- **Backlit / backlit matrix:**
  - The diffuser is an **emissive plane** (LED layout blurred by the §5.4 kernel, coloured per pixel/segment). Opaque wood in front gives the "diffuser through the holes" look for free.
  - **Per-layer irradiance bake** (tiny-skia, CPU): for each layer, light arriving = the diffuser image masked by the openings of all layers behind it, blurred by a kernel that grows with the gap. It drives **hole-wall emission** and a small **front-face bounce** term.
  - Optional **wall plane** with a projected, blurred through-light **halo decal** (the look buyers expect behind floating or framed pieces).
  - This replaces v3.9's "backward cookie light", which gave hard parallel shadows on faces nobody sees.
- **Edge-lit:**
  - per acrylic layer, an emissive texture = engraved mask × exp(−d/λ) × segment colour, additive with no depth write
  - polished entry and exit edges glow
- **Room ↔ night slider**; static colours per segment, plus client-side demo animations (solid, gradient, rainbow, breathe). Real effects belong to the WLED studio (studio shape export).

**Tools:**
- orbit/pan/zoom and view presets
- **exploded-view slider** (assembly guide)
- per-layer solo
- **cut-away** (M2c): the clip plane shades back faces in a flat cut colour, which caps the slabs for free

**Outputs:**
- **PNG mock-up renders** (M2c): 2–4× supersampled then downsampled, tiled above 8192 px (iGPU texture limit), a high-resolution shadow map for stills, and an optional transparent background
- **GLB export** (M4, `gltf-json`):
  - per-layer baked albedo or flat colours (procedural grain can't be exported)
  - walls in a separate char material
  - `KHR_materials_emissive_strength` for glow
  - coarse meshes by default
  - for Android/web viewers; iOS AR needs USDZ (later)

### 9.2 3D-printed parts: second fabrication route (owner's printer: Bambu Lab X2D) — revised in round 10
**Principle:** every physical part has a **fabrication method** `fab ∈ {laser, print, buy}`. The BOM, assembly sheet and 3D preview cover all three. Some parts exist on only one route (e.g. printed combs have no laser equivalent).

**Route rule:** default `fab=print` only where the part needs **true 3D function** (slots, channels, rabbets, clips) **and fits the plate without splitting**. Otherwise the body is lasered and only inserts are printed: LED channels, divider clips, comb inserts. For the owner's 260 mm pieces, a lasered stacked-ring frame or base beats 4–8 split prints, and split edge-lit bases lose acrylic-slot straightness.

**Part × route × milestone × default:**

| Part | Laser (milestone) | Print (milestone) | Buy | Default for owner (20 W diode, 12" ply, X2D) |
|---|---|---|---|---|
| Art layers | ✅ (M2a) | flat plates (M8) | — | laser |
| Spacers | spacer kit (M2a) | **edge combs** (M4) | foam/blocks | laser kit; combs once the coupon proves them |
| Frame / shadow box | stacked-ring frame (M2b) | split frame (M4) | store frame | laser for ≥ 230 mm; print for small pieces |
| Back panel, hanger | ✅ (M2a/M2b) | keyhole insert (M4) | — | laser panel + printed keyhole insert (PETG) |
| Alignment jig | ring / segmented (M2a / M2b) | jig corners (M4) | — | laser ring ≤ 260 mm; printed corners above |
| Diffuser (backlit) | **blue diode: no** (opal and white acrylic transmit 450 nm); **CO₂ profile: opal acrylic** (M2b) | flat diffuser panel (**M4**) | opal sheet | **buy or print**; `fab=buy` exists from **M2b** (BOM line only) |
| Pixel baffles (egg-crate) | ✅ black ply (M5) | ✅ (M5) | — | print |
| LED tracks / channels | — | ✅ (M5; **built Dec 2026 as `--ring-grooves`**, grooves printed into the frame's walls) | aluminium profile | print (PETG) |
| Edge-lit base | ✅ base generator (M5) | body or inserts (M5) | — | laser body + printed channel/divider inserts |
| Monolithic colour relief | — | ✅ (M8) | — | print |

The §5.1/§5.4/§6.4/§6.5 laser accessories remain the laser options; **this table decides route availability and defaults**, and wins where they differ. §7.2 deliverables include the 3MF, STL, GLB and PNG outputs.

**Printer profile** (machine instance, like laser machines): `{family, bed w×d×h (X2D: 256×256×260; 235.5 wide when a plate uses both nozzles [V]), nozzles [main, aux] + diameters, nozzle↔filament rules (X2D: no TPU on aux/AMS; filament-to-nozzle mapping for > 2 filaments [V]), chamber max 65 °C, AMS slot count + usual colours as defaults (not inventory), target slicer, Bambu Studio version + template 3MF}`.

**Print material entries** are keyed `print material × printer instance` (as finding 155 did for laser materials): `{PLA | PETG | ASA | ABS | PC | TPU | PA | other, colour, translucency, max service temperature, density, clearance per side (from the fit coupon), min wall, layer height, elephant-foot compensation owner}`.

**Defaults:**

| Part | Default |
|---|---|
| Structure | PLA (matte for visible frames) |
| Within ~20 mm of LEDs | **PETG** (WS2812B runs ≈ 45–55 °C, near PLA's softening) |
| Hot / outdoor | ASA (needs ventilation) |
| Diffusers | white PLA / natural PETG |
| Opaque parts | black, **≥ 2 perimeters or ≥ 1.2 mm**, since a single black wall leaks light |

**Material pairing and joining (round 12, owner request: keep options open).** PLA and PETG bond poorly to each other, which is why they work as support interfaces for each other (RESEARCH §21). Every part that combines materials has a `join` method:

| `join` | Meaning | Default when |
|---|---|---|
| **`mechanical`** (default for dissimilar printed pairs under load) | separate parts: **snap clips (PETG; PLA clips near LEDs get a hard warning, since they creep and snap)**, **press-fit inserts with crush ribs** (per-sheet thickness for ply slots), **2.5D dovetail slides**, **M3 screws + heat-set inserts**, magnets (**press-fit from the back by default**, with a polarity mark and jig) | PLA ↔ PETG under load, PLA ↔ TPU |
| **`adhesive`** | CA/epoxy (PLA ↔ PETG at low load), wood glue/CA (print ↔ wood) | **anything ↔ wood**; low-load PLA ↔ PETG |
| `same-material colours` | one material in two colours, fused in one print (dual nozzle / AMS) | e.g. black + white PETG for an LED base, black + white PLA for a frame away from heat |
| `fused` | different materials printed touching, no help | compatible pairs only (PLA+PLA, PETG+PETG, ASA+ABS) |
| `interlock` (opt-in) | dissimilar materials fused with Bambu Studio **beam interlocking** (written into the 3MF per-object settings) | user's choice after a **bond-test coupon** passes; marked experimental for PLA ↔ PETG [V] |

- A **compatibility matrix** (profile data, `ll-model` types) drives the defaults and warnings: fusing PLA and PETG without interlock is a hard warning.
- **Rule:** parts whose function *is* a mechanical joint (edge combs, clip-in LED channels, keyhole inserts, slide-in diffusers, removable parts) are always `mechanical`. `adhesive` is the default for **permanent, non-structural** bonds between a print and wood (e.g. a decorative printed inlay glued onto ply). **"Under load"** = the joint carries hanging weight, is removable, or sits within the LED heat zone.
- Typical defaults: the edge-lit base is a **PLA (or laser) body + PETG channel/divider inserts clipped or press-fitted**; LED tracks are **PETG clip-in channels** in a PLA or wood frame; diffusers are separate panels in a groove.
- Mechanical joints are 2.5D features the slab mesher already supports; clips and inserts get their own catalogue entries and fit-coupon rows.

**Filament catalogue and filament estimate** (the app does **not** manage spools; owner decision).
- **Catalogue:** imported at runtime from the user's **Bambu Studio installation** (path differs for the standard, Microsoft Store and portable installs; an **OrcaSlicer filament path** is also read; counts below are [V] and drift with versions) (`resources/profiles/BBL/filament/filaments_color_codes.json`: 48 types, 342 colours, official names and RGBA hex; format checked Dec 2026: `{data: [{fila_id, fila_type, fila_color_name: {en, …}, fila_color: ["#RRGGBBAA", …], fila_color_type, color_code}], total}`) and its filament presets (system preset names for `filament_settings_id`, §9.2 exports, which are **printer- and nozzle-specific, e.g. "Bambu PLA Basic @BBL X2D 0.4 nozzle" (checked Dec 2026; there is no unsuffixed X2D PLA Basic preset), and validated against the installed presets**). Runtime reading of facts isn't linking AGPL code; "Bambu Lab" is used nominatively only. There is also an explicit user-triggered refresh from the BambuStudio GitHub repo.
- **Not bundled:** BambuStudio is AGPL, so the app ships only a small hand-entered seed.
- Other brands are added as user-defined filaments.
- **Choosing filaments:** each printed part gets a line + colour picked from the catalogue. Defaults are PLA Basic Black / Jade White for structure (the owner's colours today) and a PETG line near LEDs. The 3D preview uses the catalogue hex, rendered translucent where alpha < FF. The 3MF filament list and `filament_colour` come from the chosen entries.
- **Filament estimate** (shown in the BOM and export dialog, per piece and per batch of copies), broken down **per filament (line + colour)**:
  - **grams** (formula below) and **metres** (grams ÷ density ÷ 2.405 mm² cross-section for 1.75 mm filament)
  - **cost** (price per kg, editable, default per line)
  - purge/flush grams for colour swaps
  - plus print time per plate
  - labelled "estimate; Bambu Studio's slice is authoritative"
  - rolled into **per-piece cost of goods**: ply + filament + LEDs + machine time (laser and print hours × rate), with an optional sale price and Etsy-fee field showing margin. Metres and purge grams sit in a details row.

**Process presets:** 0.20 mm layers for structure, 0.12 mm for visible parts; seam on a hidden face; ironing only on large flat tops; auto-brim on long rails; visible face down on textured PEI.

**2.5D slab mesher (`ll-mesh`, wgpu-free):**
- **Basic extrusion in M2c** (preview).
- **Full slab stacks in M4:** `(polygon, z0, z1)` slabs, horizontal faces = difference of adjacent cross-sections (i_overlay), giving **watertight manifold meshes by construction**.
- **First-layer relief:** every through-opening touching the bed is widened by 0.25 mm in the first 0.3 mm slab. **The app owns elephant-foot compensation** and tells the user to set Bambu's to 0 for these parts (the same "no double compensation" rule as laser kerf).
- True 3D features via manifold3d come later (M10). **Dec 2026:** the first, a 45° chamfer on the printed frame's front edge, is built as one slab per 0.2 mm print layer (`ll_print::frame::chamfered`), which is what the printer lays down; manifold (the pure-Rust port `manifold-rust` avoids a C++ build on every platform and wasm) waits for a feature no stack of print layers can describe, such as a hole across a wall.

**Bambu project 3MF, as Bambu Studio writes it (checked Dec 2026 against an X2D project saved by Bambu Studio 02.09.01.70; the owner supplied it, and it is not kept in the repo):**
- **Parts:** `[Content_Types].xml`; `_rels/.rels` (the model, plus thumbnail relationships including Bambu's `cover-thumbnail-middle` / `-small` types); `3D/3dmodel.model`; `Metadata/project_settings.config` (JSON, 638 keys); `Metadata/model_settings.config` (XML: per object `name` and `extruder`, per part `matrix` and `source_*`, a `<plate>` with `plater_id`, `filament_map_mode` and thumbnails, and `<assemble>`); `Metadata/slice_info.config` (`X-BBL-Client-Version` 02.09.01.70); `Metadata/cut_information.xml`; `Metadata/filament_sequence.json`; plate PNGs.
- **Model:** namespace core/2015/02 plus `xmlns:BambuStudio="http://schemas.bambulab.com/package/2021"`, `unit="millimeter"`; metadata `Application` = `BambuStudio-02.09.01.70` and `BambuStudio:3mfVersion` = 1. The mesh is object 1; object 2 holds it as a `<component>`; the build item is object 2, placed in bed coordinates (the bed's middle is 128, 128).
- **Settings:** `printer_settings_id` "Bambu Lab X2D 0.4 nozzle", `print_settings_id` (the default print profile is "0.20mm Standard @BBL X2D"; `inherits_group` names it when the print settings are a user preset), `filament_settings_id` one per filament slot (e.g. "Bambu PLA Basic @BBL X2D 0.4 nozzle", "Bambu PETG HF @BBL X2D 0.4 nozzle", "Generic PLA @BBL X2D 0.4 nozzle"), with parallel `filament_colour` ("#RRGGBB"), `filament_type`, `filament_ids` (GFA00 PLA Basic, GFG02 PETG HF, GFL99 Generic PLA, GFG99 Generic PETG), `filament_density`, `filament_cost`, `filament_map` (1-based extruder per filament) and `filament_nozzle_map`. `different_settings_to_system` lists the keys changed from the system presets. Printer facts as the profile: `printable_area` 256 × 256, `extruder_printable_area` second nozzle from x = 20.5, `printable_height` 261, `extruder_type` [Direct Drive, Bowden], `physical_extruder_map` [1, 0], `master_extruder_id` 1.
- **Our exports** keep to the system presets (no `different_settings_to_system` entries), so Bambu Studio opens them as the owner's own presets would. Without `project_settings.config` Bambu Studio loads a project as geometry only ("generated by an old version"; checked by the owner), so it is written in full from the owner's installed presets (`ll_io::bambu`), each resolved through `inherits` and its `include`d templates (the X2D's G-code and per-variant filament settings live in templates). Filament settings repeat per extruder variant for the keys an X2D project lists that way (`ll_print::bambu_settings::VARIANT_KEYS`). Elephant-foot compensation stays the preset's: the combs' and frames' first-layer relief already allows for the squash, so the steps tell the owner to set it to 0 for those parts.

**Catalogue rules (round 10 corrections):**
- **Edge combs (not corner posts).**
  - Comb profiles lie flat in XY and are extruded through their thickness. Slot widths are XY-accurate (±0.05 mm) and the fingers bend along their perimeters (the strong direction).
  - Corners = two flat combs joined with a **half-lap** (still 2.5D).
  - Fingers ≥ 3 mm wide; 0.5 mm slot-mouth chamfer.
  - **Each slot's width comes from the measured thickness of the sheet that layer was nested on** (ply varies 2.7–3.2 mm between sheets). Optional **0.3 mm crush ribs** absorb ±0.15 mm.
  - Upright corner posts are rejected: the slot fingers would load across layer lines.
- **Spacer and clip system (owner clarification, Dec 2026).** Spacers and clips exist for one job: to **hold the ply layers apart by a set gap, without glue or adhesives**, so there is negative space between layers (depth, shadow, parallax) or room for LEDs. Edge combs are the first form; two more follow the same rules (2.5D, slot width per measured sheet, optional crush ribs):
  - **Interlocking rim:** a printed ring around the stack's outline, split into arcs that fit the plate, each with one slot per layer gripping the layer's outer edge. Arcs join each other with a half-lap so the rim locks the whole stack, front and back. Gaps between slots are per layer, so a deeper gap before the back panel makes room for an LED strip, and the rim can carry a strip channel there (PETG within ~20 mm of LEDs).
  - **Inner clip sections:** short combs that grip a layer's inner edge (a hole's side, out of sight behind the layer in front) where the outline alone would leave a large span unsupported.
  - **LED rings (owner, Dec 2026):** often several rings, generally one per gap; sometimes backlit; maybe LEDs on the front layer's edge. Built: each gap its own depth (`Piece::gaps`), LED strip presets (`ll_model::led`) that size a gap to the strip on its edge (width + 1 mm each side), rings recorded per gap (`make.led_rings`), BOM strip lengths and the assembly step. Built since: wire channel in the printed frame, power supply sizing, rings in the 3D view. **Owner's decisions (Dec 2026) for M5:**
    - **Controller:** an ESP32 (the S3 the owner uses for its PSRAM, or a compact model: these pieces don't need matrix-scale shows). Plan wiring and a pocket for a small board and the supply's lead inside the frame or on the back panel; the controller itself is the owner's.
    - **Front-lit, both as options** (combinable with the other edge-lit pieces): **wash** (a strip under the frame's lip, facing inward across the front layer) and **facing with a diffuser** (a ring facing forward behind a diffuser band round the front layer's rim).
    - **Back-lit, both as options, any outline shape:** a **strip matrix** (runs of strip clipped to the piece's shape on a laser-cut light board, behind a diffusion layer at 1.5× the strip's LED pitch) and an **edge-lit back** (an edge-lit light-guide panel behind the stack, with space). The front wash is built (`frame_print::front_wash`: a bay under the printed frame's lip, pads or long comb fingers holding the front layer). The edge-lit back is built as a lit bay (`frame_print::back_wash`: a ring on the walls behind the back layer lighting the whitened back panel); an acrylic light-guide panel stays for CO₂ profiles. **Forward ring behind a diffuser** needs the printed frame's wall wider than its fixed 8 mm (a 10 mm strip facing forward wants ~14 mm for its channel, diffuser rabbet and walls), so it waited for the wall width to become a frame parameter (built Dec 2026: `make.frame_wall_um`, `--frame-wall`, 6–20 mm). **Built (Dec 2026), `ll_engine::front_ring`:** `--front-ring STRIP`, Make → Forward ring; inner wall (2 mm, or past a comb notch / wire channel) + channel (strip + clearance) + 2 mm outer wall; strip 10 mm behind a printed white band in a 1 mm rabbet, 1.5 mm floor with a 4 mm lead hole; frame deepened to the channel (and insert pockets); combs lengthened to match; BOM, steps, 3D view, WLED (last on the line, facing forward). Whole frames only; exclusive with the front wash. The standoff is fixed at 10 mm for now (`frame::WALL` is assumed by the back panel's size, notches, pockets and splitting). The strip matrix is built (`ll_engine::backlight`: runs one LED pitch apart, whole LEDs, serpentine, 1.5× pitch behind the diffuser, `light_board.svg`).
  - Every clip is a `mechanical` join. Placement keeps clips behind the front layer's wood, checks each slot against the sheet it was nested on, and reports the gap stack (layer, gap, total depth) on the assembly sheet. The LED gap feeds the 3D preview's light model.
- **Frames / splitting:**
  - Plate packing allows **45° placement** (bed diagonal ≈ 360 mm, so a 300×20 rail fits whole).
  - When splitting is needed, split **at the corners** (mitre + corner key), where a seam reads as intentional.
  - Visible joints are **half-laps** with a 1.75 mm filament pin and CA (epoxy for PETG).
  - Puzzle dovetails (0.1–0.15 mm per side) are for hidden panels only.
  - Bed-width checks are per plate (235.5 mm if a plate uses both nozzles).
- **Diffusers (flat panels):**
  - solid layers, wall loops 1, textured PEI, no ironing
  - thickness from the **printed-diffuser *thickness* coupon** (M4; 0.4 / 0.6 / 0.8 / 1.2 mm in white PLA and natural PETG). This is separate from the §5.4 distance coupon (M5).
  - optional white-then-black bordered panel
- **Hardware:** **magnet pockets** for back panels (6×3, 8×3, 10×2 mm) and **M3 heat-set insert** holes. Magnets go in either by press-fit from the back or via a layer pause written into the project (`custom_gcode_per_layer.xml`).
- **Printed art layers (M8):**
  - printed at ply thickness (3 mm, so they fit the same combs), or ≥ 2 mm with brim/mouse ears; never 1.2 mm at 250 mm (corners lift); never ASA for thin plates
  - print DFM: min feature ≈ 2 × line width, min hole ≈ 1.0 mm; 0.2 mm nozzle for fine lace; scarf/hidden seams
- **Monolithic colour relief (M8):**
  - slab i = **M_i ∪ M_{i+1} ∪ … ∪ M_N** (hidden material filled), so no overhangs
  - printed face-up with one colour per Z band, so only **N−1 filament swaps** and small purge
  - the real problems are seam blobs and stringing on lace holes (0.2 mm nozzle, hidden/scarf seams, no ironing)

**Print fit coupon** (one result per print-material × printer):
- ply slots −0.1…+0.4 mm in 0.05 steps (printed flat, with first-layer relief)
- **bond test:** PLA↔PETG `fused`, `interlock` (2–3 beam settings) and `mechanical` clip samples, pulled by hand to choose the default
- clip and press-fit insert fits (PETG insert into PLA or ply slot, with crush ribs)
- acrylic slots
- 1.75 mm pin holes
- M3 insert holes (4.0 / 4.1 / 4.2 mm)
- magnet pockets (−0.05…+0.15)
- half-lap and dovetail fits
- **the owner's actual LED strip in a channel**
- keyhole hanger
- raised labels ≥ 2.5 mm

**Exports:**
1. **Bambu project 3MF** (X2D), from a **template per Bambu Studio version**, stored with its version string. If the installed version differs from the verified one, the app refuses to write a "project" and falls back to generic 3MF. The writer must produce and golden-test:
   - `Application` = `BambuStudio-<ver>` and `BambuStudio:3mfVersion`
   - objects as Production Extension files (`3D/Objects/*.model`)
   - `project_settings.config` with **all per-filament arrays the same length**: `filament_colour`, `filament_type`, `filament_settings_id` (matching system presets, or embedded), the flush matrix (filaments², per nozzle), the X2D **`filament_map` / `filament_map_mode`** and two-entry nozzle arrays
   - `model_settings.config` plates and `model_instance` with `identify_id`
   - per-part extruder assignment
   - meaningful object names (`L3_comb_NE`)
   - plate thumbnails (`Metadata/plate_N.png`, also needed for MakerWorld later)
   - optional `custom_gcode_per_layer.xml` (magnet pauses)
   - per-object **beam interlocking** settings when `join = interlock`
   - **Verified by an M4-entry spike**: open and slice in Bambu Studio for the X2D.
2. **Generic 3MF** (`threemf`). It always opens, but Bambu Studio treats it as geometry: **colours ignored or unreliable, and filaments must be remapped by hand** ([V] in the spike). Acceptable for a few parts.
3. **STL** per part as a last resort.
4. Bambu Studio CLI slicing for exact estimates: built Dec 2026 (`--bambu-project --slice`, `ll_io::slicer`; M10).

**Estimates without slicing** (perimeter-dominated parts):

`time ≈ Σ_layers ( perimeter_len × walls / v_wall + skin_area / (line_w × v_infill) ) + islands × travel_cost + swaps × t_swap + ≈ 4 min heat-up per plate`

`grams = (shells + infill × interior_volume) × density (PLA 1.24, PETG 1.27, ASA 1.07, ABS 1.04, PC 1.20, TPU 1.21, PA ≈ 1.14 g/cm³ [V]; the preset's value preferred: Bambu PLA Basic 1.26 and PETG HF 1.28, checked Dec 2026) + purge per swap`

These are reported **per filament (line + colour)** in grams, metres and cost, so the user can check spools before printing. The app tracks no inventory.

The app never talks to the printer directly; the user opens the 3MF in Bambu Studio and sends it as usual.

**Future (no work now):** an H2D owner could use its laser module through a `bambu_studio` laser adapter. The X2D has no laser.

## 10. Material presets (class-default material entries; each machine instance copies and calibrates them; provisional until coupon)

The table below shows the main built-in entries. The profile system (§2.1) generates the rest (5 W/40 W diode, every CO₂ class), scaling speed and passes from RESEARCH §13. The owner's default is the **20 W diode** row with **12"×12" stock**.

| Preset | kerf top / bottom | char halo | w | g | holeMin | r | passes | N |
|---|---|---|---|---|---|---|---|---|
| **1/8" BB ply, 20 W diode** (owner default) | 0.22 / 0.12 | 0.12 | 2.0 | **2.5** | 6 mm² | 2.0 | 1–2 (seed 2 @ ≈ 8 mm/s) (+1 release) | 7 |
| 3 mm MDF, 20 W diode | 0.22 / 0.12 | 0.12 | **2.5** | 2.5 | 6 mm² | 2.0 | 2 (+1) | 7 |
| 1/8" BB ply, 10 W diode | 0.22 / 0.10 | 0.15 | 2.0 | 2.5 | 6 mm² | 2.0 | 2 (+1 release) | 7 |
| 3 mm MDF, 10 W diode | 0.22 / 0.10 | 0.15 | **2.5** | 2.5 | 6 mm² | 2.0 | **3** (+1) | 7 |
| 3 mm cast acrylic, edge-lit, **diode** | — | — | engrave line ≥ 0.4–0.5 | — | — | — | **coated engrave** at ≈ 0.1 mm interval; **no cut** (supplier blank / score-snap) | 2–4 glow |
| 3 mm cast acrylic, edge-lit, CO₂ | V-kerf 0.20 / 0.10 (as the cut row below) | — | engrave line ≥ 0.3 | — | — | — | bare engrave + cut | 2–4 glow |
| **1/8" BB ply, CO₂ 40–60 W** | 0.20 / 0.15 | 0.05 | 1.8 | 1.8 | 4 mm² | 2.0 | 1 (+0 release) | 7 |
| 3 mm MDF, CO₂ 40–60 W | 0.20 / 0.15 | 0.05 | 2.0 | 1.8 | 4 mm² | 2.0 | 1 | 7 |
| 3 mm **cast** acrylic, CO₂ (cut parts / glow) | **V-kerf 0.20 / 0.10** | 0 | **2.0** (thin walls warp/fuse during slow flame-polish cuts) | 1.5 | 4 mm² | 2.0 | 1 | — |

**Owner's hardwoods (the owner's own boards are all solid hardwood; the built-in default stock stays 12"×12" 3 mm ply, §2), A20 Pro 20 W diode, ≈ 3 mm (1/8″), thickness and width measured per board.** All values are **provisional seeds**, flagged uncalibrated until each species' own test cut; published 20 W data is thin [S]. **Per-species kerf, char and speed seeds** keep `rho_max` (= 30·passes·P/v) and the time model from being off by 2–3× on dense woods. Seeds by density class [V]:

| Species (stock profile) | Density class | kerf top / bottom | char | Passes × speed (+1 release) | w / g | grain factor a | Notes |
|---|---|---|---|---|---|---|---|
| Basswood | light | 0.20 / 0.10 | 0.10 | 1–2 × 6 mm/s | 2.0 / 2.5 | 1.5 | pale, chars visibly; inlay ground |
| Mahogany | medium | 0.24 / 0.12 | 0.15 | 2 × 4 mm/s | 2.0 / 2.5 | 1.5 | **sensitiser** |
| Cherry | medium | 0.24 / 0.12 | 0.15 | 2 × 4 mm/s | 2.2 / 2.5 | 1.5 | darkens with age |
| Walnut | medium | 0.24 / 0.12 | 0.15 | 2 × 4 mm/s | 2.2 / 2.5 | 1.5 | **sensitiser**; dark insert or ground |
| Oak (red/white) | dense, open grain | 0.28 / 0.14 | 0.20 | 3–4 × 3 mm/s | 2.5 / 2.8 | 1.8 | **sensitiser**; open pores; moves most |
| Padauk | dense, oily | 0.28 / 0.14 | 0.20 | 3–4 × 3 mm/s | 2.5 / 2.8 | 1.8 | **sensitiser**; colour bleed onto pale woods; oils weaken PVA |
| Purpleheart | very dense | 0.28 / 0.14 | 0.20 | 3–4 × 3 mm/s | 2.5 / 2.8 | 1.8 | **sensitiser**; browns with UV |

- **Solid boards differ from ply:** grain direction changes bridge strength (the grain factor a in the §6.3 neck rule), boards move with humidity (§6.5) and warp more (§7.4 hold-down), and there's no void risk. The test cut measures bridges and walls along and across the grain, cut twice with the board turned 90° (M0 T7).
- **`sensitiser: true`** (walnut, mahogany, oak, padauk, purpleheart [S: wood toxicity tables]) makes Export's "Cut it" step 0, Job setup and the assembly sheet show "{Wood} dust and smoke can cause allergic reactions. Vent the laser outdoors or use an enclosure with an exhaust." This is a note, not a block. **Every job** also shows: vent smoke outdoors (all woods and ply glue); wear laser glasses rated OD5+ for 445–455 nm; keep an extinguisher within reach; cut on a honeycomb or metal tray, never directly on a table.

On CO₂:
- heat checks scale automatically through energy density and `rho_max` (§6.3)
- release extra passes default to 0
- **pre-seal stays the default** (masking for low-density layers only, as §7.4): strong air pushes smoke onto the top face, so CO₂ ply stains too
- CO₂ kerf comes from `lens_focal`
- char 0.08–0.10 with weak or no air

Each entry also stores speeds and powers per op (from the coupon). Machine accel, max speed, per-shape overhead and segment rate live in the **machine profile** (§2.1).

**Coupon:**
- **M0 mini:** kerf top/bottom + char halo, width/gap ladder (0/45/90° to the grain), bridge ladder, reveal test, **10.00 mm check square**, **through-cut serpentine** (measured speed × passes), **two-order heat patch** (seeds `rho_max`).
- **Pre-cut checklist printed with every coupon:** GRBL laser mode `$32=1`; downstream kerf offset 0; focus; air assist; sheet flat or pinned.
- **Full** adds:
  - pass-registration drift ladder (far bed corners)
  - tiny-hole drop/stick test (masked vs pre-sealed, weeding time)
  - glue squeeze-out strip
  - timing calibration shapes
  - peg fits
  - acute spikes
  - label legibility
  - measured thickness
  - **edge-lit falloff strip** (engraved bars at 10–100 mm from the edge)

## 11. Rust architecture

**ARCHITECTURE.md is the source of truth** for the crate graph (`ll-model`, `ll-core`, `ll-gen`, `ll-mesh`, `ll-export`, `ll-print`, `ll-engine`, `ll-io`, `ll-render`, `ll-cli`, `ll-app`), module maps, the stage table, threads, the cache (Merkle stage keys, byte-weighted LRU), undo and the project file; the decisions are in `adr/0001–0007`. Rules (lints, errors vs issues, determinism, performance gates and budgets, testing, CI) are in ENGINEERING. Placement of later-milestone features not already in ARCHITECTURE §1 (data sources, importers) is decided when the milestone starts and recorded as an ADR.

- **Testing (summary; ENGINEERING §9):**
  - proptests per family × operator × preset over **curated preset ranges**, with extreme ranges tested as advisory
  - golden tests compare **hash + geometric metrics** (symmetric difference); `insta` snapshots only for **small fixtures**
  - Windows/Linux hash equality
  - performance: gungraun instruction-count **gates** (Linux CI); criterion wall-clock **budgets** on the reference machine
  - `cargo-deny`, plus `cargo-about` for notices (tiny-skia BSD-3); manual licence check for font data (Hershey attribution, OFL)
  - acceptance tier (§13)
- **Windows build:**
  - `+crt-static` and `windows_subsystem = "windows"`, portable exe
  - unsigned until the first public release (with the documented "More info → Run anyway" step and a published SHA-256), then signed with Azure Trusted Signing or an OV certificate (ENGINEERING §12)
- **macOS build (owner, Dec 2026; MP below):**
  - a **universal** `LL Studio.app` (Apple silicon + Intel, `lipo`) and a universal `ll-cli`, zipped with the licences as the Windows zip is; macOS 11 or later; wgpu on **Metal**
  - user folders under `~/Library/Application Support/LL Studio/` (profiles, recovery), via the one shared rule in `ll_io::dirs`; Bambu Studio's presets found in `~/Library/Application Support/BambuStudio` and the app bundle
  - shortcuts on **Cmd** (egui's `command` modifier; labels say Cmd on a Mac; redo is Shift Cmd Z)
  - **ad-hoc signed** (Apple silicon runs nothing unsigned) and not notarised until there's an Apple Developer ID: the first open is right-click → Open (documented with the published SHA-256); notarisation with a Developer ID at the first public release (ENGINEERING §12)
  - CI: macOS (Apple silicon) in the test matrix, its corpus hashes compared with Linux's and Windows's (ARM against x86: the determinism rules of ENGINEERING §8 must hold); `dist-macos` builds the app on demand and the release job ships it
- **Licence:** MIT OR Apache-2.0.

## 12. Milestones
**Order (owner, round 16):** layered patterns and the GUI first; accuracy over speed. **Every milestone ends with a physical exit**, a piece cut on the owner's 20 W diode and logged in `docs/acceptance/LOG.md`. Milestone codenames are never versions. App versions follow SemVer (ENGINEERING §12):

| Milestone | App version | Physical exit |
|---|---|---|
| M0 | `0.0.x-alpha` builds | T7 coupon, T8b bend coupon, T8c inlay ladder cut and measured |
| M1 | **0.1.0** (CLI) | a CLI-generated single-layer lace test piece **and** a 2-layer spaced test stack, cut with zero knife fixes |
| M2a | **0.2.0** (first GUI) | §13.4 ornaments + one 7-layer spaced mandala |
| M2b | **0.3.0** | §13.2 pieces (mandala, vortex, Islamic, Voronoi front) |
| M2f | **0.4.0** | §13.5 inlay coaster + cylinder and frustum lamp shades |
| — | **1.0.0** | declared when M2b and M2f are physically accepted; **the compatibility promise tightens** (ARCHITECTURE §10) |
| M2p, M2c, M3a, M3b, M4, M5 | 1.1 → 1.6 | per §13 |

| # | Milestone | Contents |
|---|---|---|
| **M0** | Spikes | CLI writes test sheet + mini coupon; LightBurn: size, colours 00–03 → layers, **file order kept with all optimisation off**, **SVG `A` vs cubic import**; palette 05–28 recorded; LightBurn template saved for the owner's diode (a CO₂ template is a documented example, unverified, since the owner has no CO₂); coupon cut on the owner's diode → preset numbers; **bend and inlay-fit coupons** (de-risk M2f); **coated-engrave acrylic coupon (optional, T8)** (frost brightness + falloff strip; decides whether M5 is viable on the diode); **i_overlay version and integer API confirmed** (T9, ADR-0003). Tasks: `M0_TASKS.md`. The WLED format is already verified against the owner's studio (§5.2) |
| **M1** | Core (crate names per ARCHITECTURE §1) | **`ll-model`**: project model, all seven profile schemas (machine incl. `target_software`, material, stock; LED, LED-controller, printer and print-material as stubs with fixed fields), per-part **`fab`, `join` and filament** fields, print-material enum, issues, units, canonical encoding, RNG; **versioned (`format` per file kind) with migrations and fixtures; no compatibility freeze before 1.0** (ARCHITECTURE §10). **`ll-core`**: libm maths, i32 µm geometry, i_overlay wrapper (or the ADR-0003 integer inset fallback), **arrangement** (symbolic incidence + clustering + iterated snap rounding + face trace, degenerate corpus), face-inset with margin, composition pipeline (§3.1), **finalize** (refit per ADR-0007, simplify, snap), classify/clean, interactive and export validators. **`ll-gen`**: a **minimal test motif set** (2 band types + 2 motifs) so M1 doesn't depend on M2a. **`ll-mesh`**: i_triangle triangulation for the canvas (S14); no GPU. **`ll-export`**: SVG writer + linter, LightBurn adapter, built-in profiles. **`ll-engine`**: the full stage graph (ARCHITECTURE §4), keys with LOD, coordinator-owned cache, cancellation, document/undo, autosave trigger, export gate. **`ll-io`**: project file + migrations, recovery sidecar, user profiles. **Tooling** (on top of the M0 skeleton): gungraun gates (noding included: a 20k-cell Voronoi and a curved mandala arrangement with bands and motifs), criterion budgets, **arrangement fuzz target**, key-completeness test, corpus hash fixtures. **Exit:** 0.1.0, physical exit above |
| **M2a** (0.2.0) | Layered mandalas + first GUI | **single-layer lace/ornaments** (§5.0: hang loops, outline presets, multi-copy nesting); **profiles, minimal:** built-ins for **20 W (default)** and 10 W diode; a CO₂ 50–60 W (Ruida) profile ships as a **documented example** (property-tested, not an acceptance gate, until someone can cut with it), editable stock (12"×12" default, measured size, margins, default 260 mm glued outline, accessory fit check), onboarding (scoped to these built-ins), **test-cut results form + write-back**; **K40 Whisperer adapter** (merge-to-red with its warning, golden-file test; LightBurn adapter from M1); glued pieces ≤ default size; band composer + motif library + proportion rules, Seed/Flower of Life, vortex, Dₙ symmetry (replicate curves); **corner-bridge and spoke placers**; spaced + glued sheet **with registration pins, outline fence, rotational key, glue-dot map and glue-zone engrave**; paint groups (Paint & stain); grain-aware nesting for solid stock; **spacer kit; Hershey labels in hidden zones; micro-tabs; §7.3 time model** (default constants until coupon calibration); **minimal assembly sheet** (stack order, glue-dot map, jig, cut order); release-cut export; heat-spread order; basic nesting; preview (triangulated, wgpu canvas); CLI + **basic GUI on the M1 engine** (coordinator, undo, autosave + recovery dialog; UI scope per UI_DESIGN §3.4) |
| **M2b** (0.3.0) | Pattern Studio | **tilings for Islamic + Cairo**; Islamic star (round/rosette jali), Voronoi lace, Truchet (2-colour + corner bridges); region-tagged silhouettes; **stacked-ring frame**; **BOM** (laser + buy; in `ll-export`); backlit mode (recipe variants, **diffuser accessory, through-light set**); **remaining machine templates, XCS/LaserGRBL/Glowforge adapters, per-stock multi-nest, offcut tracking (offcut polygon becomes the stock outline on T1), jig fallback (segmented ring / corner locators)**; full nesting + BOM/cost; full assembly sheet; full coupon; **`fab=buy` as a BOM line** (e.g. bought opal diffuser); a **renderer spike** (offscreen wgpu target shown in egui); exe |
| **M2f** (0.4.0) | **Owner priority: inlay, lamp shades** (**depends on M2b**; **NFP not needed**) | **inlay**: positive/negative kerf-fit pairs, mirrored inserts for diode taper, two-species stock (per-stock multi-nest from M2b), pocket/insert wood choice, optional backer, inlay fit coupon (from the M0 ladder), glue-up guide; **flexure panels + lamp-shade generator** (cylinder, cone/frustum development, prisms; **auto panel count**, seam type; rings; **pendant and table E26 mounts + LED puck/strip ring**; bulb profiles with clearance HARD check; bend coupon from M0; flat + CPU 2D wrap preview) |
| **M2p** (1.1) | Personalised (**depends on M2a-level single-layer output and M2b**; independent of M2c and the print route) | **sound waves** (M4A/AAC, Opus, MP3, WAV decode; envelope bands + baseline; radial/linear; optional QR); **star maps** (catalogue after licence check, IANA tz, precession, moon phase, holes by magnitude, lace rim); personalisation text (OFL outline fonts); privacy strip option; *batch variable-data CSV → N labelled copies (lower priority: owner isn't selling yet)* |
| **M2c** (1.2) | 3D preview (**depends on M2b**: renderer spike, nest placement; adds wrapped lamp-shade view + **shadow projection** once M2f exists) | basic `ll-mesh` extrusion (shared caps, per-layer cached builds); `ll-render` offscreen HDR + 4× MSAA, AgX; PCSS shadow map; baked glued-stack AO; char walls + smoke halo; finish colours; **wood grain in sheet coordinates**; exploded view; per-layer solo; **cut-away**; PNG mock-ups (supersampled, tiled); CI screenshot smoke test on lavapipe (Linux; ENGINEERING §9) |
| **M3a** (1.3) | Algorithmic pack A (cheap reuse) + **tile sets** | **tile sets** (moved from M2f in round 16: Penrose kite & dart / rhombs, hat/spectre, Truchet/Islamic/Voronoi tiles, wall-art common-line mode, NFP nesting for the puzzle variant, tray, solution card, 14+ label); wallpaper groups (p4m, p6m, p4, p6, p3m1) + crop rule; superformula in the motif/outline library; phyllotaxis seeds for Voronoi; spirals + guilloché/Lissajous/sine bands; moiré stacks; dot fields/packings (incl. Apollonian); **domain-warp operator** (op-art); kumiko; folk paper-cut presets; rectangular jali; remaining Archimedean/Laves + 2-uniform tilings; fractals (Sierpinski, Koch rim, Hilbert/Gosper engrave); silhouette direction-field |
| **M3b** (1.4) | Algorithmic pack B (fields) | iso-field stack + **general component bridger** + saddle-avoiding thresholds + hole closing; SDF shader graph (adaptive quadtree) with field nodes: **interference, Chladni (nodal band = material), escape-time (continuous potential, external-ray spokes, connected Julia)**; export budget gate re-measured on a Chladni and an escape-time layer |
| **M4** (1.5) | Print route (accessories) | **depends on M2b (multi-nest with sheet ids, BOM, `fab=buy`, jig fallback) and M2c (ll-mesh, ll-render); can run in parallel with M3a/M3b**. Includes **material pairing/`join` methods + compatibility matrix, clips and press-fit inserts, Bambu filament catalogue import, filament estimate (g / m / cost per filament)**. **Entry spike:** a Bambu project 3MF for the X2D, opened and sliced in Bambu Studio. Printer + print-material built-ins (X2D); `fab` routing + §9.2 part table; full **2.5D slab mesher** with first-layer relief; **edge combs** (per-sheet slot widths, optional crush ribs), spacer clips, split frames (corner mitre + half-lap + pin), jig corners, keyhole inserts, magnet/insert pockets, **flat diffuser panels**; print fit coupon + printed-diffuser thickness coupon; print DFM; plate packing with 45°; Bambu project 3MF + generic 3MF + STL; perimeter-based time + per-filament g/m/cost estimates; GLB export; onboarding question for the printer |
| **M5** (1.6) | Light | **LED hardware profiles** (BTF strips and panels; chip-specific mA, pixels vs LEDs); **backlit matrix** (strip-grid or panels, aluminium plate, box, `2d-gaps.json` mask, `hw.led.matrix` cfg + studio `panel` shape, wiring probe, ABL for heat, round-trip tests against the studio's `matrix2d` and `fake_wled`), which is not gated on acrylic and can ship first in M5; edge-lit + hybrid (gated on the M0 acrylic coupon) with outline/engrave process options, LED base generator (strip-driven pitch, dividers, power), falloff model, glow preview, **WLED presets + studio shape export**; base-fit and diffuser distance coupons; **3D preview LED simulation** (emissive diffuser, per-layer irradiance bake, hole-wall emission + bounce, wall halo decal, edge-lit emissive, bloom); **printed LED tracks, edge-lit base inserts, pixel baffles** (printed parts gated on M4) |
| **MP** | **macOS port** (owner, Dec 2026; placed here, between M5 and the rest of M6: the code is portable Rust on egui/wgpu, so the port is CI, packaging and a few OS paths; doing it before M6's app work means that work and everything after is built and tested on both systems from the start) | `ll_io::dirs` (one user-folder rule for app and CLI: `~/Library/Application Support/LL Studio`), Cmd shortcut labels, Bambu Studio's macOS paths; CI test matrix + cross-OS hash compare on Apple silicon; `packaging/macos/bundle.sh` (universal `lipo`, Info.plist, ad-hoc `codesign`, zip); `dist-macos` CI job and release job. **Exit:** the owner opens the app on their Mac, makes and exports a piece, and the files match a Windows export (OWNER_CHECKS). Not yet: an app icon (.icns), notarisation, a DMG, opening `.llproj` files from Finder (eframe doesn't pass macOS open-document events) |
| M6 | Generic: bring-your-own layers | v2.1 §6.4 import, report-only clean, tiered gate. **Built Dec 2026; exit: the owner imports a drawing of their own (OWNER_CHECKS 17):** `ll_io::svg_layers` (units/DPI, transforms, `use`, Inkscape/Illustrator layers or a file per layer, open cut lines chained within 0.2 mm, Wang-bound curve flattening to 0.01 mm), `ll_model::imported` (rings in an `imported` band), `ll_engine::byo` (largest ring → silhouette outline, shared frame line detected, centred, registered), compose cuts as drawn (report-only); `mandala --import`; the app's **Import layers…** window (the piece live beside the settings, the checks' findings marked on it and told under it, size, layers ticked and dragged into order, a drawing saved again read again, spaced or glued, opens the piece in the editor); px by the program that wrote the file, hidden layers, hidden shapes and shapes with neither a fill nor a line left out, `--size`; keep the drawn frame or replace it with LL Studio's 18 mm border (`byo::Frame`, `--replace-frame`). layers laid out side by side in one file (matching apart outlines, reading order, registered by their boxes); cuts drawn twice kept once (within 0.02 mm); opt-in bridging of loose pieces and of parts that hang by too little (§3 bridge placers, items 3 and 5), for each layer, with a button in Checks; clip paths as booleans where the clip is one convex shape (`svg_layers::clip_of`; masks and concave clips reported). |
| M7 | Generic: landscape scenes + **street maps** | v2.1 §8 engine; OSM import with attribution. **Built Dec 2026; exit: the owner cuts a landscape and maps a real place from an OpenStreetMap export (OWNER_CHECKS 18–19):** `ll_gen::landscape` (seeded fBm skylines, organic or faceted, ridged far mountains to rolling near hills, horizons descending to the front, since 26 Dec 2026 so that each ridge shows about as much as the next, with the sun set a quarter behind them and the birds clear of them (`landscape::plan`), alternating coulisse lean, a shared focal dip, sky opened by g/2 and land by w/2), the `landscape` family and `recipe::landscape_piece` (round, rectangular or in a drawn shape), `--style landscape [--faceted] [--seed N]`, Landscape in the app; in the acceptance matrix; four skies (`recipe::Sky`, `landscape::heavens`; `--sky`, Sky under Pattern; 26 Dec 2026): the sun's concentric apertures across k layers (r₀ + k·s, one ring for every three layers, each showing 5.5 % of the window or more: `Plan::ringed`), the sun alone, a crescent moon with stars, or empty, and lit from behind the sky stays while a ridge makes room for the diffuser; what grows on the nearer half of the ridges (`landscape::stands`; `--trees`, Trees under Pattern; 26 Dec 2026): firs in tiers, a forest of them, broadleaf trees on trunks that hold their crowns, cypresses in rows, or firs and broadleaf by turns, in groups thrown at random clear of each other, of the dip and of the cabin, with fewer trees where there's no room for more, drawn for the width and gap rules and checked as the validator does (left off where they can't cut clean; `--no-trees`), rocks on level ground, and the plain pines of before in a saved piece; a loose flock of up to five gulls with curved wings cut through every layer of the sky (`landscape::birds`), as many as fly clear of the hills with room for the walls of any wood; the plan and the cut share one `Ridge`, so hills and pines stand where they were planned, whatever the wood; a cabin with a window at the focal point of the nearest ridge; the atmospheric (ombre) stain by default. Not yet: clouds; other scenes (the sea with waves and a boat, a desert, a city's skyline). Street maps from an exported `.osm` file (`ll_io::osm`, `ll_engine::streetmap`: road classes as layers, bands never under a wall, ends snapped, blocks closed, grain-aware opening, narrow gaps joined, long dead ends widened by the neck rule, credit on the sheet; `mandala --osm`); water cut through the back plate, bridged behind the roads (lakes, docks and wide rivers with their islands, the sea on the wet side of its coast and water the file has only part of, `ll_engine::shore`; river and canal lines two gaps wide), an island's roads tied on across the water by bars that line up through every layer, a road only where one is (roundabouts, not yards) and no layer for a class that doesn't cross the window (25 Dec 2026); tunnels left out; all the roads on the back layer of them and the wider classes alone in front, dealt out by how much shows of each (`streetmap::deal`: through roads and rail in front, the most of the layer that shows least, none that would hardly show); a town that no road joins to the frame is tied to it; the app's **Street map…** window (file typed or dropped, the map live in wood, dragged and zoomed in place, size, layers, title; it opens in the editor worked out); a title scored round the bottom of the frame (`--osm-title`, `imported::TITLE`); the names along its roads (`streetmap::street_names`, `ll_gen::lettering`; `--osm-names`, Street names in the window; 26 Dec 2026): single-stroke capitals half as high as the road is wide, 1.6 to 3 mm, each name once, on the foremost layer that has its road, where that's straightest and clear of edges, crossings and other names, shortened or by number where it doesn't fit; a street that goes on from the end of a long road comes forward to hold it on the front layers (`streetmap/onward.rs`, `Hold::ways`). Not yet: tier-1/2 aesthetic warnings beyond the first (built: the reveal stage S8 and the hidden-layer note, `IssueCode::LayerHidden`: under 5% of the front window and a tenth of the layer's own wood there, or under 1%; under Checks with a button that deletes it). |
| M8 | More (**started Dec 2026:** theta maze stacks, `ll_gen::maze`, `--style maze`; quasicrystal multigrids, `ll_gen::multigrid`, `--style quasicrystal` (since 26 Dec 2026 one rhomb tiling for all layers, each ring of like tiles sunk to its own depth); Gray–Scott reaction–diffusion, `ll_gen::reaction`, `--style reaction`; L-system wreaths, `ll_gen::lsystem`, `--style lsystem`; Turk's-head Celtic knots with scored over/under, `ll_gen::knot`, `--style knot`; rose windows (lancets, geometric tracery, foiled oculi; since 26 Dec 2026 one for all layers, set back in orders like a Gothic doorway, `ll_gen::orders`), `ll_gen::tracery`, `--style tracery`; art deco sunbursts (since 26 Dec 2026 one for all layers, set back the same way), `ll_gen::deco`, `--style deco`; Poincaré-disc {p, q} tilings (since 26 Dec 2026 one for all layers, each ring of tiles sunk to its own depth), `ll_gen::hyperbolic`, `--style hyperbolic`; closed leaf venation by space colonisation, `ll_gen::growth`, `--style growth`; isohedral tessellations in ten wallpaper groups (adds p1, p2, pg, pgg, p3, p31m, p4g, cm; since 26 Dec 2026 one for all layers, its tiles dealt out to the depths), `ll_gen::isohedral`, `--style isohedral`; region fills (strings dividing the piece into regions, eight patterns; since 26 Dec 2026 the same strings on every layer, each region's pattern on one of them), `ll_gen::regionfill`, `--style regionfill`; engrave textures (stipple, halftone, flow-field hatch) on the back layer, clipped to what shows, `ll_gen::texture`, `--texture`; monolithic colour relief (a band per layer, each the union of the layers in front, one object of parts), `ll_print::relief`, `ll_engine::relief`, `--relief`; printed/wood mixed stacks (any layer printed as a plate in its own filament, off the cut sheets), `make.printed_layers`, `--print-layer`; single-line kolams as mirror curves on diamond dot grids, `ll_gen::kolam`, `--style kolam`; glued topographic reliefs of a seeded island (islands resting on the layer below, scored placement guides; since 26 Dec 2026 with steps some way between the same height and the same width), `ll_gen::topo`, `--style topo`; real ground from ESRI ASCII elevation grids, `topo::Heights`, `--dem`) | printed art layers + monolithic colour relief + **printed/wood mixed stacks**; hyperbolic; isohedral tessellations, quasicrystal multigrids; organic growth; mazes/labyrinths; Gothic tracery; Celtic/kolam/knots (interlace); region fills; art deco, L-system, reaction–diffusion; topo/fields, glued relief; engrave textures |
| M9 | Photo (assisted) | portraits and scenes by **luminance posterisation** (**started Dec 2026:** `ll_gen::photo`, `--photo FILE.png`: the photo's brightness as a field, levels at brightness quantiles so each layer opens an equal share, cut and bridged like the field stacks; Photo in the app, the PNG's path in the New piece window or dropped on the window); subject brought forward by a mask (`--subject`, assisted; `photo::with_subject`); depth planes (**built Dec 2026:** `ll_io::depth`, Depth Anything V2 Small, Apache-2.0, run on the CPU through candle, the authors' file shipped in the install at a pinned revision and SHA-256 by `packaging/models/fetch.sh`; `photo::with_depth` mixes depth and brightness by rank, ¾ depth; `--depth-planes [MODEL]`, Depth planes in the app; estimated once on import and kept in the project); subject segmentation (**built Dec 2026:** `ll_io::segment`, MobileSAM, Apache-2.0, run on the CPU through candle, the authors' file shipped beside the depth model at a pinned commit and SHA-256; click to select in the app's Subject window, right-click to take away; `--subject-at U,V`, `--subject-not U,V`; an automatic first guess at the middle of what's nearest by the depth model, the model's largest near-best mask taken, `--subject-auto`); JPEG input with EXIF orientation built, `ll_io::photo::brightness` |
| M10 | Polish (+ manifold3d true-3D features, Bambu Studio CLI estimates) | generated `.lbrn2` (**started Dec 2026:** `ll_export::lbrn2`, `ll-cli mandala --lbrn2 [TEMPLATE]`, layers 00–03 with the template's or seed settings, the sheet flipped to LightBurn's y-up); direct GRBL G-code (**started Dec 2026:** `ll_export::gcode`, `--gcode [S_MAX]`: M4 dynamic power, laser off on every travel, hatched engraving, seed settings); the app's Export writes both too (+ LightBurn, + G-code); web build (**started Dec 2026:** `crates/ll-web`, an eframe page on the engine's inline evaluator: thirteen styles, every built-in wood, a stack and layer viewer, the cutting time, and SVG, LightBurn and G-code downloads; CI checks the wasm32 build). true-3D features (**started Dec 2026:** `--frame-chamfer MM`, the printed frame's front edge bevelled at 45° in print-layer slabs; manifold deferred until a feature needs it, see §9.2); Bambu Studio CLI estimates (**started Dec 2026:** `ll_io::slicer`, `--bambu-project --slice [BAMBU_STUDIO]` runs the owner's Bambu Studio on each project and reports each plate's time and filament from `slice_info.config`, and how far our own time estimate is from it, warning past §13 9's ±30 %). M9's depth planes and subject segmentation are built (Dec 2026, both models shipped in the install) |
| **M11** | **Editor overhaul** (owner, 15 Dec 2026, after a first hands-on test on the Mac: "lots of redundant areas, the same information in different places, changes only show in real time on some controls, no real layer controls"; brings the editor back to UI_DESIGN §3.2) | **A to E built 15 Dec 2026.** **A. Live piece and New piece:** the New bar leaves the editor for a **New piece window** (Home and Ctrl N): style, shape, backlit, dots, texture, photo, layers and size, with Create. The open piece gets a live **Piece** section: size, layer count, assembly and gap, backlit, dots and texture change the piece as you drag, rebuilt from its recipe as one undo step (`Edit::SetPiece`; your Make options and gap depths kept; the recipe follows undo and redo). **B. Layers panel with an inspector:** each row shows its number, position name, pattern, issue badge, an eye (hide it in the 2D, exploded and 3D views), solo, and lock (Shuffle leaves it alone); buttons to add a copy (`Edit::DuplicateLayer`), delete, and move up or down; the inspector below shows the selected layer's pattern (family drop-down: `Edit::SetFamily` starts the new family's settings from their defaults, found by `ll_gen::family::settings`, which records what a family reads), its settings and Re-roll; the layer under the mouse lights up in the Stack view, and a click in the Exploded view selects a layer; the 3D view's own layer picker is gone (the panel's solo drives it). **C. Workspaces Design · Make · Export:** the left panel follows the workspace; Make's options grouped (Frame & hanging, Lights, Printed parts, Finish) in collapsing sections; Export holds the folder, formats, copies, the cutting guide and the one Export button (out of the status bar). **D. One place for checks:** the issue list in the right panel only; the status bar's counts scroll to it; the Stack view's markers select their layer; the cutting guide and the Export panel point to it. Make's sections fold away, and its option rules (one option needing another, the printer, a spaced or glued stack, room) run whichever are open (`normalise_make`). **E. Canvas:** zoom (at the mouse) and pan on the Stack, Exploded and Sheets views, fit on double-click or Ctrl 0; view tabs in the top bar. Home's folder paths no longer spread letter by letter. Each part lands as its own commit, tested on the owner's Mac (OWNER_CHECKS) |
| **M12** | **A desktop app you can trust and enjoy** (from an audit of the app after the owner's Mac test; brings it to UI_DESIGN §2–§4) | **A. Your work is safe (built 24 Dec 2026):** the open piece is a document with a file of its own (`app/document.rs`): Save, Save as, Open, Rename, recent projects, the system's file dialogs (`rfd`), one way in (`Opening`) and one way out (`leave_for`) that asks about changes, autosave while minimised, work kept at Cmd Q and for 7 days after Don't save, a check that the file hasn't changed on disk, newer files to look at only; the recipe kept in the project (`ll_model::recipe`, made again by `ll_gen::style`) so a reopened piece keeps its live controls; a folder per piece for exports, replacing only what LL Studio wrote (`ll_io::exports`). **B. Design system (built 24 Dec 2026):** one set of colours, type and spacing in two themes, Inter, Phosphor's icons and an interface size (`theme.rs`, `controls.rs`, `icon.rs`); the canvas drawn on the graphics card, each layer in its own wood with soft shadows (`ll_render::flat`, `app/canvas.rs`), and its toolbar; layers you drag, settings and patterns by name (`ll_gen::words`), a check for each kind of finding with its fix, notices with Undo and Show, one window at a time, Home's tools as pages, panels that fold in a small window (`app/{layers, checks, notices, window, tools, rail}.rs`); the laser, its bed, your sheet, thickness and grain as settings (`app/wood.rs`); test prints from the app (`ll_engine::coupons`). Drawing every pattern side by side found four that didn't cut as they should (ragged rims, `flow` on round pieces, mazes and plain layers on a drawn shape), fixed with it. **The patterns themselves (built 24 Dec 2026):** landscapes laid out for a drawn shape, scored and engraved marks on one, its fixings placed evenly round it (`ll_engine::places`), the fractal with its finest level in front, Doyle spirals as stepped bowls, a hang hole in every style, outlines tidied at every offset (`ll_core::ops::tidied`: half the time, a fraction of the points), and all 36 styles tested round, as a rectangle and in a drawn shape. **C. Home and New piece with pictures (built 24 Dec 2026):** Home shows your projects, the samples and everything else there is to make as cards with pictures, a menu on each project, and Your first cut as three steps that tick themselves off (`app/home.rs`); New piece has every style as a picture in five groups with a search box, and beside it the piece itself, live, with its sheets and its time at the laser (`app/{gallery, new_piece, preview, cost}.rs`); the pictures are made from the pieces and kept in the user's cache folder (`app/pictures.rs`, `ll_io::shelf`); a piece takes its style's name until it's given one; a coarse look comes before the whole piece, and looks keep coming during a drag (`Msg::Open`, `ll_engine::coordinator`). **D. Explore (built 25 Dec 2026):** each style's own settings for the whole piece, under Design → Pattern, with locks (`ll_gen::choice`, `app/pattern.rs`); a Shuffle that shows a change on every style or says why it can't, and names what's new; what you change on a layer by hand stays when the piece is made again, is marked, and can be put back part by part (`ll_model::again`, `Edit::{Remake, PutBack}`). Every style worked out about six times as fast (built 25 Dec 2026): offsets that draw their own outline (`ll_core::moved`), one clean-up instead of four (`ll_gen::tidy`), growth that stops, no layer that waits for another (ADR-0008's update), and arcs fitted through the wobble (`ll_core::finalize`). Variations (built 25 Dec 2026, `app/variations.rs`): the piece as it is beside eight other draws, each a step or two away in what isn't locked, worked out in the background with their pictures; under them the earlier designs to go back to, those with a star saved in the project (`ll_model::history`, `Change::{Draw, Star}`, `Edit::Restore`). The keys (`app/keys.rs`): R, V, E, D, F (the piece without the panels), 1–9 and 0 for the layers, and all of them on F1 or ?. **E. App icon (built 25 Dec 2026)** on macOS and Windows: a flower cut through five layers of wood (`packaging/icon`), in the Mac's bundle, in the Windows exe with the app's name and version (`ll-app/build.rs`), and on the window. **What a piece is cut from (built 25 Dec 2026):** its wood, a wood of its own for any layer, and its stain are kept in the project and undone like any other change (`JobSetup::{wood, stock_by_layer, stain}`, `ll_engine::stock`); each layer is made, worked out and checked for its own wood, each sheet has its own wood's kerf, speed and passes, and 3D shows each wood in its own colour (`ll_render::look`). **Layers that hold together in the hand (built 25 Dec 2026):** no big part of a photo, ripple, Chladni, reaction–diffusion, folk or shape layer hangs by one thin bar, nor of a maze by one wall (`ll_core::hold`, `ll_gen::maze`; §3.1's bridge placers, 4), and of two holes too near each other the smaller gives way there and isn't left out whole (`ll_core::arrange::spaced`). **What the laser burns, on the screen (built 25 Dec 2026):** engraved areas and scored lines are drawn in every view, picture and model (S14 makes a layer's face with what's burnt into it, `ll_mesh::face`), and Sheets shows what's scored beside the layers too (`ll_engine::export::part_marks`). **Layers with names (built 25 Dec 2026):** a map's, a drawing's and your own, kept in the project, in the list, on the exploded view, on the sheets and in the guide (`Layer::name`, `Edit::NameLayer`). **Exit:** the owner makes, saves, reopens and exports three pieces without a surprise (OWNER_CHECKS 26, 28 and 30 to 37) |

**Budget miss policy:** missing the export validation budget (3 s per layer /
20 s per stack) in M2a is logged as a performance bug and does not block
0.2.0. Export shows progress and per-layer caching. The budget **must** be met
before 0.3.0 (M2b). **Correctness is never traded for a budget** (owner: accuracy over speed).

## 13. Acceptance (per release)
**Tiers (ENGINEERING §9):** a **reduced** automated set runs nightly; the **full** set runs before every release (≤ 60 min); physical and art results are recorded in `docs/acceptance/LOG.md`.

**Which criteria apply when.** Each item applies from the milestone named in it. **Physical re-cuts at a release are required only for families or forms listed under "Cut output" in the changelog since the last release** (ENGINEERING §11.1); unchanged families keep their earlier log entry. **Measuring:** cut time with LightBurn's job timer; seams with a 0.10 mm feeler gauge; every entry has a photo.

1. **Automated:** 20 seeds × family × recipe × the **fixed acceptance profile set** pass all HARD and ADVISORY checks. The set is the owner's **20 W diode + 12"×12" stock at 260 mm** and the 10 W diode + 400×400 (low-power coverage). **Before 1.0, the CO₂ and K40 profiles run as property tests only** (no one involved can cut with them); after 1.0 they join: CO₂ 60 W + 600×400; K40 + 300×200 at 180 mm **spaced** (no jig) / 170 mm glued, each with its own piece size. Other profiles are covered by property tests, not acceptance. Aesthetic warnings stay within thresholds:
   - visible area per layer 8–40%
   - lace open-area ratio 35–65%
   - detail density rising toward the front unless the recipe says otherwise
   - adjacent-band density contrast ≥ 1.5×
   - cell aspect 0.6–1.6
   - no edge slivers
   - no "mush" (≤ 1 cut edge per 4 mm)
   - symmetry intact at the crop
2. **Physical (M2a: mandala, vortex; M2b: + Islamic and a **dense Voronoi lace front layer**):** cut on the **20 W diode**. Criteria:
   - **zero knife fixes**
   - weeding time recorded
   - acceptable front-face char
   - predicted time within **±25% per layer**
   - within ±15% of LightBurn's estimate
3. **Art (advisory before 1.0):** the owner plus two friends rank generated pieces blind against bought bestselling files (kept outside the repo for licence reasons); generated pieces chosen or rated equal at least 40% of the time; recorded in LOG.md.
4. **Single-layer ornaments (M2a):** 16 unnamed 70 mm ornaments (4×4) nested on one 12" sheet on the 20 W diode, with zero knife fixes and no broken hang loops.
5. **Forms (M2f):** inlay inserts press-fit by hand, and a **0.10 mm feeler gauge does not enter the seam at 4 points**; the flexure test radius is reached on 3 mm ply (and on basswood if T8b passed it) without cracking; **lamp-shade seam gap ≤ 0.5 mm**; a 200 mm cylinder lamp shade and a frustum shade (multi-panel) assemble from flat panels with motifs undistorted after bending, and the bulb-clearance check holds for the chosen E26 LED bulb. (Tile-set criteria move to M3a: wall-art panel assembles with common-line cuts; puzzle variant nests with NFP and every tile fits the solution card.)
6. **Personalised (M2p):**
   - a 10 s M4A voice memo renders a connected sound-wave stack (baseline ≥ min width)
   - star positions within 0.5° of reference positions **exported once from Stellarium into a committed fixture** (3 date/zone cases, one across a DST change), tested automatically
   - (advisory) a 25-row order CSV gives 25 **named** 55 mm ornaments nested on one 12" sheet
7. **3D preview (M2c):**
   - 30+ fps orbiting a 7-layer 260 mm lace piece on an integrated GPU (coarse level of detail allowed)
   - preview stack depth = Σ measured thicknesses + gaps (±0.1 mm)
   - PNG mock-up of the owner's first cut piece that the owner would be happy to display or gift alongside the real piece
8. **Algorithmic packs (M3a/M3b):** the new families join the 20-seed automated set and the blind A/B art test; field families pass with the bridger (no islands)
9. **Print route (M4):**
   - print fit coupon printed on the X2D and its clearances written back
   - a 260 mm spaced piece assembled with printed edge combs
   - a **split part** assembled (e.g. jig-corner set or a frame for a > 256 mm piece printed as a test of the split path, though laser stays the default frame)
   - Bambu project 3MF opens and slices for the X2D with the correct filament slots
   - generic 3MF opens in Bambu Studio and Orca
   - estimated print time within ±30% of Bambu Studio's
   - bond-test coupon printed; default `join` per pair confirmed; filament catalogue imported from the owner's Bambu Studio install

## 14. Risks
| Risk | Mitigation |
|---|---|
| Lace too slow or too hot on a diode | heat-spread order, density SAT, wall-at-risk, time budget, coarser recipes, release-cut split |
| Incomplete cuts in dense lace | release cuts +1 pass, laser-grade ply, hold-down, serpentine coupon |
| "Cheap generator" look | motif algebra, band composer, proportion rules, per-band re-roll, blind A/B acceptance |
| Cross-platform nondeterminism | libm, own flattening, pinned i_overlay, CI hash compare |
| Performance | face-wise construction and validation, suspect-zone tiling, gungraun gates in CI + criterion budgets on the reference machine |
| Edge-lit physics uncertainty | falloff coupon strip, conservative d_max, graduated engraving |
| Scope | M2a layered-mandala slice; algorithmic and light packs as separate releases; tile sets deferred to M3a |
| LightBurn drift / order handling | scripted 10-minute import of the T5 fixture set per MINOR release |
| Unverified numbers for CO₂, 5 W, 40 W, 60–70 W diode, Glowforge area, BTF widths | all marked provisional/[V]; coupon write-back per machine instance; onboarding asks for measured values |
| Profile scope creep | schemas versioned from M1; from 1.0 every older format opens (ARCHITECTURE §10); M2a ships 2 diode built-ins plus a documented CO₂ example; the rest come in M2b |
| Non-LightBurn software silently drops layers or double-kerfs | per-software adapters; kerf-offset-0 rule and 10 mm check square |
| LED heat in closed boxes | heat-sized ABL, aluminium plate, W/cm² warning, `2d-gaps` dark pixels |
| Bambu 3MF project format is undocumented and changes | template-based generation, a Bambu Studio verification spike per release, generic 3MF fallback |
| X2D bed (256 mm) is smaller than 12" pieces | laser-first route rule; 45° packing; corner splits with half-lap + pin (dovetails for hidden panels); warn when splitting would cross visible faces |
| 3D renderer scope creep | fixed feature list (offscreen HDR, PCSS shadow map, baked AO/irradiance, emissive, bloom); no PBR/IBL; one renderer only |
| Printed parts near LEDs soften | PETG default near LEDs, temperature check |
| M2b/M2c schedule pressure | 3D preview split into its own milestone (M2c); renderer spike in M2b |
| wgpu / integrated-GPU variance | CI screenshot smoke test on lavapipe; coarse level of detail; glow restart with coarse 2D (ADR-0002) |
| Mesh rebuild latency | per-layer Merkle-keyed caching, worker builds, keep old mesh until upload |
| `threemf` crate maturity | thin wrapper; Bambu writer owns its own XML; golden files |
| A spool runs short mid-print | filament estimate per filament (g/m) shown before export; the user checks spools (no inventory tracking) |
| Humidity changes ply thickness | measure at assembly time; crush ribs; per-sheet slot widths |
| **Legal / IP** | **Trademarks:** UI names "isohedral tessellations" and "region fills" (not "Escher" / "Zentangle"); QR credit line. **Data:** star catalogue licence checked before shipping (HYG is CC-BY-SA; prefer documented-terms sources or a user download); OSM attribution printed; geocoding user-typed. **Toys:** tile sets, puzzles and mazes carry a "not a toy / 14+" label (CPSIA/EN 71 avoidance). **Privacy:** strip-source-data export. **Cultural:** presets credit traditions; never auto-insert religious text or calligraphy; no indigenous-made claims |
| Bambu Studio catalogue format or path drifts | version-tagged reader, Orca fallback, manual user-defined filaments |
| Algorithmic pack overload | split into M3a (reuse) / M3b (fields); tracery moved to M8; Newton fractals on the idea list; idea list for the rest |
| Lamp-shade generator scope | cylinder + frustum first; prisms after; auto panel count |
| **Lamp-shade fire and electrical safety** (wood near a bulb; a sold lamp needs certified electrical parts) | LED bulbs only for wood shades, max wattage per bulb profile; **HARD bulb-clearance check**; ventilation advisory; assembly-sheet warning; recommend UL-listed pendant/table kits rather than DIY wiring |
| **Fire when cutting dense lace on an open-frame diode** | safety box in the "Cut it" panel and on the assembly sheet ("stay with the laser"); a dense-lace job on an uncalibrated `rho_max` needs an explicit acknowledgement; every job's step 0 lists glasses, ventilation, extinguisher and tray |
| **Physical unknowns behind the priority products** (diode char may embrittle flexures; kerf taper may defeat a hand-press inlay; ply thickness/void variance) | M0 bend coupon and inlay ladder (T8b/T8c) with go/no-go; mirrored inserts; veneer-thickness inserts as a fallback; measured thickness per sheet |
| **Solo capacity / burnout** | milestones each end with a physical result; small PRs; no fixed dates |
| **Planning without building** | **plan freezes after review round 17**; afterwards changes go through ADRs or GitHub issues |
| **Doc drift** | one owner per topic: PLAN = what, ARCHITECTURE = how it runs, ENGINEERING = rules, UI_DESIGN = what it looks like; fix the loser in the same PR |
| **AI-written code verified only by AI-written tests** | independent oracles (hand-computed fixtures, coupons, LightBurn measurements, Stellarium fixture); nightly cargo-mutants on `ll-core` (ENGINEERING §9) |
| **Dependency risk** (single-maintainer i_overlay; egui breaks on every minor) | pinned versions; integer-inset fallback (ADR-0003); egui bumps only at milestone boundaries |
| **Distribution** (SmartScreen / antivirus flags an unsigned exe) | portable zip with SHA-256 and instructions; signing from the first public release |

## 15. Open questions for the owner
Answered: repo name (**LL Studio**, `aceftwspades/LL-Studio`, exists); machine (**Atomstack A20 Pro 20 W diode**; default stock 12"×12" 3 mm ply; own boards solid hardwood, §10); print defaults (PLA structure, PETG near LEDs, joined mechanically); priorities (round 16: **layered patterns + GUI first, accuracy over speed; then inlay and lamp shades; tile sets later**); lamp mounts (**pendant and table E26, LED puck/strip**).

| # | Question | Needed by |
|---|---|---|
| 1 | ~~PC specs~~: **i7-9750H, Intel UHD 630 + RTX 2070** (REFERENCE_MACHINE.md). Still open: RAM, Windows version, display resolution and scale | M0 T10 |
| 2 | ~~LightBurn~~: **latest release**; exact number recorded at T5 | M0 T5 |
| 3 | ~~Laser~~: **Atomstack A20 Pro with air assist**; V1 or V2 and the real bed size measured at T7 | M0 T7 |
| 4 | ~~Inlay woods~~: **mahogany, cherry, walnut, oak, padauk, purpleheart, basswood** (pair varies). All are **solid hardwood** (round 16). Still open: measured board thickness, and full-thickness vs veneer inserts (T8c tests full thickness first) | M0 T8c |
| 5 | Roughly how many hours a week you expect to spend testing and cutting (sizes the workshop sessions; no deadlines) | M0 |
| 6 | ~~Nightly test builds~~: **no** (round 16) | — |
| 7 | Spaced or glued: which do you build more? (Both are supported; this only sets the default.) | M2a |
| 8 | Which bulbs and kits you plan to use for shades (e.g. A19 LED 9 W, G25 globe; pendant cord kit brand) | M2f |
| 9 | Tile sets: wall art, puzzles or coasters, once you've seen examples | M3a |
| 10 | Which BTF strip and panel you already own | M5 |
| 11 | Printed **edge combs** as the default spacer once M4 ships, or wood spacer kits? | M4 |
