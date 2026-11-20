# LL Studio — Plan v3.9

Status: **v3.9 draft for review round 10**: adds the 3D preview with basic LED light simulation (§9.1) and 3D printing as a second fabrication route for the Bambu Lab X2D (§9.2, new milestone M4). Earlier milestones keep their v3.7/3.8 sign-off (owner default: 20 W diode, 12" square 3 mm ply).

History is in `REVIEW_LOG.md` (rounds 1–3 were on scene-focused v2.1,
archived as `PLAN_v2.1_archive.md`). Research is in `RESEARCH.md`: Parts 1–4.

## 1. Product
A desktop app plus CLI, written in Rust and Windows-first, that generates
**layered geometric pattern art** for laser cutting:
- mandalas, sacred geometry, vortices, Islamic stars, Voronoi lace, Truchet
- fractals, shader-style SDF shapes, sine/Lissajous/moiré bands, kaleidoscopes
- optionally clipped into silhouettes ("mandala animals")
- **edge-lit acrylic and wood+acrylic hybrids** with a WLED segment map

Output is laser-software-ready SVG (LightBurn first, with adapters for other senders, §7.1) that cuts and assembles correctly on a
**laser** (any supported diode or CO₂ profile; the default is a **20 W** diode in 3 mm wood; acrylic for edge-lit), with frame or rim,
spacers, nesting, cut-time estimate and assembly sheet. A **3D preview** shows the finished, assembled piece with basic LED light. **3D-printed parts** are an optional second fabrication route: spacers, frames, jigs, LED tracks, bases, diffusers, and even the layers themselves, as Bambu-ready 3MF (§9.2).

Generic workflows (bring-your-own layers, landscape scenes, topo, photo) come
after the pattern core.

**Differentiator:** connected, DFM-validated layered stacks from parametric
patterns with *designed* layer-to-layer composition, deterministic seeds, and
per-band and per-layer control. Existing pattern tools target plotters, and
existing layered generators "need cleanup".

## 2. Primary user, machines and stock (profile-driven since v3.4)
- **User:** a hobbyist or small seller on Windows. LightBurn is the primary sender; other senders are handled by adapters.
- **Owner's own setup (the defaults only; everything is adjustable):** a **20 W blue diode** cutting **12"×12" nominal sheets of 3 mm ply** (commonly 298.5–305 mm actual, so measured; seed 298.5).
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
There are seven profile kinds (machine, material, stock, LED hardware, LED controller, printer, print material). Each is a versioned JSON file:
- built-ins ship in `ll-profiles`
- users can duplicate and edit them
- coupon results write back into the **material × machine-instance** entry (coupon import UI ships in M2a: the user types the measured values into a form generated with the coupon)

**Machine profile** (one per physical machine, **not per laser type**):
```
{ id, family, source: blue_diode | co2_glass | co2_rf | fiber_galvo | ir_module | hybrid,
  optical_W (seed only; "marketing W" helper flags electrical-vs-optical gaps, e.g. old "40 W" diodes ≈ 5.5 W optical),
  bed_w×h, unreachable margins, enclosure: open | enclosed | passthrough,
  controller: grbl | ruida | trocen | xtool | glowforge | m2nano | galvo,
  target_software: lightburn | xcs | lasergrbl | glowforge | k40whisperer,
  air_assist: none | weak | strong, lens_focal (CO₂: 1.5/2/2.5/4"), bed_type: honeycomb | pins | blade,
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
- **min power** (Ruida), **M4 dynamic power** (GRBL)
- the tube's minimum firing level (CO₂)

Starting values come from RESEARCH §13, all provisional until the coupon replaces them. **Seed values for coupon-fitted fields**, so every check works before any coupon is cut:
- `rho_max` per class: a seed of **30 mm of cut length per cm²** (per 20 mm window) at the class's passes, converted to J/cm² as 30 × passes × P / v using the profile's power P and cut speed v. CO₂ uses the same 30 mm/cm² seed at 1 pass.
- neck `k = 1`, `p = 1`, **`L0 = 10 mm`** (the neck rule's reference span, stored with k and p)
- falloff `λ = 40 mm`
- measured cut speed = the RESEARCH §13 class value

All seeds are flagged "uncalibrated" in the UI and on the assembly sheet.

**Stock profile** `{nominal label, measured w×h (required), measured thickness, grain axis, price, margin (default 3–5 mm, per stock and machine), shape polygon (offcuts may have holes)}`:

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

- **Default piece size:** outline ≤ **min(bed cut area, stock) − 2·margin − jig allowance**, with jig allowance = 2 × (0.2 mm clearance + 8 mm ring width) ≈ **16.4 mm** (glued mode only). On 12" stock the default glued outline is **≤ 260 mm**, which leaves room for the jig (§6.5). **In M2a, glued pieces are limited to this size**; larger glued pieces need the jig fallback (M2b). Accessories get a **HARD fit check**.
- **Sheet larger than the bed:**
  - open frame: overhang allowed
  - enclosed / Glowforge: usable area = cut area, and the sheet is trimmed
  - pass-through: tiling only when the user explicitly opts into camera registration
- **Multiple stocks per job:** per-layer stock assignment (e.g. walnut front, birch body), one nest per stock and finish group.
- **Offcut tracking:** after export, the remaining sheet polygon is saved as a reusable stock item and offered first to spacer and jig nests.

**Onboarding (first run).** M2a offers only the M2a built-ins (10/20 W diode, one CO₂) and the LightBurn sender (K40 Whisperer is selectable only by duplicating the CO₂ built-in as a K40 profile; a K40 built-in ships in M2b); the lists grow with M2b. The questions:
1. Machine family/model (sets bed, controller, software)
2. Sending software
3. Air assist yes/no
4. Sheet preset + measured W×H×thickness
5. "Have you cut the coupon?" (no → it is generated next; the results form writes back to the machine instance)
6. GRBL only: **is laser mode on (`$32=1`)?** Without it, M4 dynamic power behaves like M3 and dwells at every vertex, over-burning lace. Also on the coupon pre-cut checklist (§10).

Everything else is under Advanced. **Owner path:** 20 W diode, LightBurn on GRBL, air yes, 298.5² × measured 3 mm.

**LED hardware profile** (§5.3): strips and panels with electrical and geometric data.

The app UI is a profile picker for each kind, plus "measured thickness" and "my coupon results" fields.

## 3. Core model
```
Stack = Outline × Composer(Layers ← Pattern/Motif emitters) × Construction × Material
```

### 3.1 Geometry emitters (changed in round 4; composition order fixed in round 5)
Every layer is built from the emitters below, in a **fixed composition order**:

```
S  = Outline region; the rim and per-layer window are arrangement edges (noded in §3.1a, full wall)
H  = ⋃ inset(open faces)                  // disjoint by construction → assembled as hole contours, NO union
M0 = S − H                                 // "face-only" region: wall-by-construction holds here only
M1 = M0 ∪ P        P = positive motifs (filled/outlined), placed in open-face space or as `nested` content
M2 = M1 − I        I = inverted motifs / extra cut-outs
M3 = M2 − F_i      F_i = iso-field windows for layer i
M4 = M3 ∪ B        B = variable-width bands, bridges, spokes  (LAST, so nothing cuts a bridge again)
M  = M4 ∩ Outline
after M1, M2, M3, M4: post-composition hole filter → any NEW hole with area < holeMin
                     or width < g_e is filled and reported (prevents µm gaps and double cut paths)
```

- **Motif overlap rule:** a positive motif must **overlap** the surrounding material (hole boundary, separator ring or neighbour) by ≥ **w_e + m_num**, never merely touch it. Our flattened motifs and i_overlay's round-join holes never share exact edges.
- **Recovery:** if an inverted motif cuts a motif's contact, that motif is **re-rolled** (up to 8 seeded retries) before a hard error, so automated acceptance seeds don't die on one bad placement.
- Areas touched by steps M1–M4, and construction features added later (key notch, micro-tabs, labels), are **suspect zones** checked by `classify()` (§6.3).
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
3. General hidden-route bridging (v2.1 §7.3 cost-raster method) waits for bring-your-own import (M6).

**Fill-policy checks:** `nested` stems (cantilevers) and corner bridges are always suspect zones.

### 3.1a Arrangement robustness (round 5 C1)
There is no Rust crate for arc arrangements, and i_overlay is polygon-only.
The pipeline:

1. **Curves stay symbolic until noding.** Each segment keeps provenance: source curve id plus arc parameters, used later for arc refitting.
2. **Symbolic incidence for lattice families** (Seed/Flower of Life, Islamic, rosettes). Intersection vertices come from the construction (known lattice and incidence), not from numeric intersection. Each vertex is created once and rounded once, so a 6- or 12-way point stays a single vertex.
3. **General families:** flatten to polylines (ε_f = 5 µm), then cluster, then snap-round:
   - **Vertex clustering first:** greedy and non-transitive, with cluster **diameter ≤ ε_c = 20 µm**.
   - **Then iterated snap rounding** on a **10 µm snap grid**, where each hot pixel is one grid cell. ISR runs last, so no crossings are introduced after it.
   - Then build the half-edge structure and trace faces.
   - **Mixed arrangements** (e.g. Flower of Life plus its bound circle and band separators): symbolic lattice vertices are inserted as **fixed hot pixels** before ISR, so numerically noded curves snap onto them instead of creating near-duplicates.
   - The §3.1 emitter table's "lines/arcs" means edges carry source-curve provenance; geometry is flattened before noding.
4. **Face filter:**
   - a face is opened only if inradius ≥ wall/2 + max(rc, g_e/2) and area ≥ holeMin
   - if inradius ≥ wall/2 + g_e/2 but < wall/2 + rc, it retries with rc' = 0.8·(inradius − wall/2), **only if rc' ≥ kerf_eff** (of that layer); otherwise the face becomes solid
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
6. The M1 benchmark gate **includes noding**, not just insets.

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

**Replicate curves, not faces.** Replicating faces and joining them at mirror
lines leaves slivers. Instead, the curves are replicated and the arrangement is
noded in the full domain. Motifs that cross a mirror line are clipped to the
fundamental domain first.

## 4. Pattern families
| Family | Release | Key algorithm and defaults |
|---|---|---|
| **Mandala / rosette** | v1-α | band composer, motif library, proportion rules |
| **Seed / Flower / Fruit of Life, Metatron** | v1-α | arrangement of equal circles on a triangular lattice with symbolic incidence; layers = generations (7→19→37) or alternating solid lens petals; **minimum circle radius derived from the smallest-face inradius** (≈ 12 mm at w = 2); bounding circle offset so no circle is tangent to it |
| **Vortex / tunnel** | v1-α | **one frame-ring per layer** (polygon, circle or rounded square) with transform progression; optional Star-Illusion style |
| **Islamic star** | v1 | Hankin/Kaplan on 4.4.4.4, 6.6.6, 3.6.3.6, 4.8.8, **4.6.12, 3.12.12** with rosette transform (8/10/12-fold); θ snapped to each tiling's classic value (unlockable); star centred; optional double-line strap with a scored centreline |
| **Voronoi lace** | v1 | 2–4 Lloyd iterations; **rounded cell insets** (rc = 30–50% of inradius); wall scaled with cell size; density gradient to focal point; n-fold mirrored-seed "Voronoi mandala" |
| **Truchet** | v1 | square/hex tiles, 2-colour fill, corner bridges |
| **Guilloché / rose / Lissajous / sine bands** | v1-alg | crossing curve families as bands (replaces "waves"). Defaults: rational R/r whose symmetry matches the band's n, 12–36 strands, band width 2–2.5 mm. **Face filter mandatory**; warn on crossing angles < 20° |
| **Moiré stacks** | v1-alg | beat period P = p₁p₂/\|p₁−p₂\| (pitch offset) or p/(2·sin(θ/2)) (rotation). Defaults: pitch 4.5–6 mm, Δp ≈ 5% (P ≈ 100 mm) or θ = 3–5°; **spacer gap 6–10 mm** so parallax ≈ half a pitch; unsupported bar span ≤ 60–80 mm, otherwise ties, or use spiral/radial forms |
| **Fractals** | v1-alg | iteration per layer, capped by feature size, node count and time. Per family: Sierpinski carpet depth 4 at 300 mm (depth 5 fails); Apollonian capped by r ≥ holeMin radius and gap ≥ w; Koch spikes rounded; **Hilbert/Gosper default to engrave** (a cut channel turns the sheet into one long noodle), or slot with bridges |
| **Shader / SDF** | v1-alg | small node graph: circle, box, polygon, star, line; union, smooth-union, subtract; polar repeat, grid repeat, mirror, twist. Iso-level windows per layer. **Adaptive quadtree marching squares:** a 1 mm coarse pass, refined where \|f\| < cell diagonal × L, with the Lipschitz bound L tracked per node. Then simplify, **fit biarcs (0.02 mm)**, cap node count per layer |
| Celtic interlace, Penrose, art deco, L-system, reaction–diffusion | M8 | |

## 5. Construction modes
| Mode | Layers | Key rules |
|---|---|---|
| **Spaced** | wood sheets with spacers | each layer a single connected sheet; rim progression (front window largest); hidden region for spacers and labels |
| **Glued sheet** | wood sheets face to face | each layer a connected sheet; glue rule §6.5; jig + rotational key |
| **Backlit** (M2b) | wood sheets + **diffuser accessory** + any light source behind | **no solid backer**: recipes have a backlit variant where L1 is removed and the **diffuser accessory** (§5.4 distances) takes its place. A mode × recipe compatibility table lives in ll-pattern. M2b owns the **through-light set** (holes open through every layer), its preview, the "dark piece" warning (< 5% of window) and the "aligned through-hole motif" option |
| **Backlit matrix** (v1-glow) | the backlit stack above + an addressable **LED matrix source** (BTF panels **or a strip-grid**) | §5.4; reuses M2b's through-light set and diffuser accessory |
| **Edge-lit** (v1-glow) | acrylic glow layers on an LED base | §5.1 |
| **Hybrid** (v1-glow) | wood lace layers + acrylic glow layers | wood rims and base hide the LEDs |
| Glued relief | islands supported from below | M8, with topo |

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
- The §9 glow preview stays **static per segment colour**; animation belongs to the studio.
- **2D matrix export** (backlit matrix, §5.4). The owner's studio already implements WLED 2D (`native/matrix2d.py`, `shapes.py` part kind `"panel"`, `device_wiring.py`), so LL Studio **exports into it** and does not re-implement matrix walking:
  - a cfg fragment in exactly WLED's form, `hw.led.matrix = {"mpc":N,"panels":[{"w","h","x","y","b","r","v","s"}]}` (x/y pixel offsets; b/r start corner; v vertical; s serpentine)
  - a studio **shape** with one `panel` part per physical panel `{"w","h","pitch","serpentine","vertical"}`. The studio uses **LED-pitch units** (pitch 1; shapes are fitted to −1..1), so a non-square strip-grid sets pitch to its X/Y ratio. The panel part has no start corner: **the cfg owns the wiring**.
  - the **through-light mask as `2d-gaps.json`**: a **flat int array, row-major over the virtual W×H matrix, length exactly W×H** (WLED and `layout()` silently ignore a shorter file; an acceptance test checks the length). 1 = shown, 0 = counted but dark, −1 = not counted. Hidden pixels stay in the chain and the effect geometry, but draw no power or heat. A ledmap with −1 would distort effects, and segments can only be rectangles.
  - **M5 acceptance:** exported cfg round-trips through the studio's `matrix2d.panels_of()`/`layout()` and runs against `tests/fake_wled.py`.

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

An **LED controller profile** (ESP32 / ESP32-S3 / ESP8266 board) records GPIO outputs, segment limit and level-shifter presence. It is part of the M1-frozen schema as a stub; its data comes in M5. Large matrices (e.g. > 500 px) are split across **2 GPIO outputs** to keep the frame rate up.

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
  - the M2b **diffuser accessory**
  - an **LED matrix source** on an **aluminium back plate** (spreads heat; MDF only with a low ABL) with an **insulating layer** (Kapton or thermal pad; scratched FPCB mask and injection joints short on bare aluminium), a laser-cut wire channel and adhesive-pad zones
  - a box with wire exit, vents and a controller bay
- **Matrix sources:**

  | Source | Notes |
  |---|---|
    | **Strip-grid (default for 12" pieces)** | **WS2812B 100/m** rows (10 mm LED pitch along the strip; PCB width ≈ 10 mm [V], reported 12–14 mm). Rows = floor(window_h / row pitch) with **row pitch = measured PCB width + 0.5 mm** (≥ 10.5 mm); columns = floor(window_w / 10 mm). Computed from the **actual window**: a ≈ 230 mm window gives ≈ **15–21 rows × 23 columns**, a non-square raster with X/Y pitch in the shape export. Serpentine; a WLED matrix with `mpc=1`. Cheaper, with feedable rows and no overhang |
  | **BTF panels** | 16×16 / 8×32 / 8×8, for windows that are multiples of 160/80 mm. **Mixed sizes are exported through `hw.led.matrix` with per-panel w/h** (the studio's `layout()` handles it; [V] on a device), with a ledmap as fallback |
  | The app also offers | an oversized box (rim overhang) or a smaller window, and reports uncovered or overhanging areas |

- **Diffuser** (defaults, then replaced by the **diffuser coupon**):
  - one opal sheet at **≈ 15–20 mm (1.5–2× pitch)**; a layer only 2–3 mm off the LEDs does almost nothing at 10 mm pitch
  - an optional second sheet ≈ 8–10 mm further
  - optional laser-cut **egg-crate baffles** for a crisp pixel-art look
  - box depth is derived from these distances
- **Preview diffusion model:** each pixel is blurred with a kernel sized from the distances. The preview flags visible dots or bleed relative to the lace's smallest through-holes.
- **Through-light mask:** pixels with no through-light path are exported **dark in `2d-gaps.json`**, which saves power and heat. No LED sits under a wood rim doing nothing.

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
  - Thresholds: `w_e = w + kerf_eff`, `g_e = max(g − kerf_eff, kerf_eff)`. **`kerf_eff` = kerf_top + 2·char_halo on the front layer, kerf_top on other visible faces, kerf_bottom for glue and fit features.**
  - **ε_s = 10 µm** (snap grid cell), **ε_c = 20 µm** (cluster diameter). ISR drift is asserted per segment (≤ 2 grid cells) in debug builds and the degenerate corpus.
  - **Clean runs before construction.** Construction features (key notch, micro-tabs, labels, jig) are **validated, not cleaned**: their generators must emit valid geometry, and a violation is a hard error at that feature.
  - **Kerf offset = 0 downstream (every adapter).** The app compensates kerf itself, so the export contract and assembly sheet state that LightBurn/XCS/Glowforge kerf offset must be **0**. The coupon includes a **10.00 mm check square**:
    - compensated with `kerf_top`, **measured on the top (laser) face**, at 0° and 90° to the grain
    - tolerance ±0.08 mm; a diode's tapered kerf makes the bottom face about 0.12 mm larger, so calipers on the wrong face mislead
    - **double compensation** shows as an error ≥ 0.15 mm and is reported as such
- **Export simplification and arcs:** i_overlay outputs polylines, so arcs are lost after the inset. Export therefore **refits biarcs and arcs** to final contours (0.02 mm tolerance; source-arc provenance used as a hint), writes SVG `A` or cubics (whichever M0 shows LightBurn imports best), and falls back to polylines simplified at 0.03–0.05 mm. The result is fewer nodes and less GRBL stutter.
- **Inset margin:** the inset targets `wall = w_e (+ kerf_top + 2·char_halo on the front layer) + m_num`, with `m_num = 2·ε_s + ε_c + flattening sagitta + max(fit tolerance 0.02, fallback simplify tolerance)`.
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
  - layer not a single connected sheet (spaced, glued, backlit and backlit-matrix modes)
  - LED supply current exceeds the feed wiring or fuse capacity (§5.3)
  - accessory does not fit its stock (jig, spacers, base, back plate)
  - unsupported operation for the machine profile (e.g. cut on fiber/galvo, clear acrylic cut on a blue diode)
  - open cut paths
  - sheet/stack fit
  - labels outside hidden zones
  - duplicate assertion
- **ADVISORY** (acknowledge to export):
  - width, gap, reveal, neck strength, acute corners
  - density/heat, glue coverage, cut time
  - edge-lit falloff and light-entry band
  - aesthetic warnings
- **Budget (honest version, round 5):**
  - **Interactive:** cheap checks only (face filter, analytic reveal estimate, graph connectivity, density SAT), **< 300 ms per layer**.
  - **Export:** full validation in the background, **≤ 3 s per layer and ≤ 20 s per 7-layer stack** on the reference laptop. This is a criterion gate in M1, re-measured on mandala layers in M2a, where motif booleans make most of the layer a suspect zone.
- **Connectivity:** face-only layers use **graph connectivity** of the arrangement to the rim. Layers with boolean steps use the i_overlay shape count; that whole-layer overlay is already paid for by the composition steps.
- **Duplicates:** per op, a segment-hash check on final contours (cheap). This replaces v2.1's "impossible by single union" argument, which no longer holds.
- **Drop-outs:** waste holes < holeMin are filled by the face filter (generated art) or flagged (imports).

| Check | Method (fast path) |
|---|---|
| Width / gap in lace | **face-wise**: wall width is guaranteed by the inset construction; gap = each hole eroded by g_e/2 is non-empty (also feeds the face filter); parallel per face |
| Width / gap elsewhere | `classify()` only in **suspect zones** (rim/silhouette clip band, motif booleans, iso-field regions, `clean()`-touched areas, construction features, imports), tiled with halo t, run in parallel; validator arc tolerance from δ (≈ 30 µm) |
| Reveal | interactive: **analytic per operator** where one applies. Export: **full tiled boolean check** of V_i = M_i \ ⋃_{j>i} M_j for every layer (the role-based composer has no analytic form, so no sampling) |
| Connectivity | face-only layers: graph connectivity of the arrangement to the rim; layers with boolean steps: exactly one i_overlay shape (outer CCW + holes) |
| Neck strength | necks from `classify()`; width ≥ w·max(1, k·L/L0)^p, with k, p and L0 stored per material entry (seeds k = 1, p = 1, L0 = 10 mm), and k and p fitted on the coupon |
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
- **Alignment** (identical outer outlines can't locate one another):
  - an auto-exported **outline jig ring** (outline + 0.2 mm, 8 mm ring, cut from scrap or reusing the sheet's own drop-out hole) with a key notch
  - a **hidden rotational key** (notch or pin) in back layers
  - optional centre dowel (diameter from the coupon peg fit)
- **Jig fallback (M2b):** the jig must pass the accessory fit check. When outline + jig ring exceeds the stock (e.g. a 290 mm glued piece on 12" sheets), the ring becomes **segmented** (4 arcs with dowel joints, nested anywhere) or **corner locators** (2 L-blocks + the rotational key).

## 7. Output and production
### 7.1 Export contract (LightBurn is the reference adapter; round 4: release cuts split out)
| Colour | Op | Notes |
|---|---|---|
| 00 `#000000` | engrave (fill) | edge-lit art, textures |
| 01 `#0000FF` | score | labels, locators, grain arrows |
| 02 `#FF0000` | **inner cuts** (all holes) | |
| 03 `#00E000` | **release cuts** (part outlines) | extra passes come from the machine's LightBurn layer settings |

- **The SVG cannot carry passes, power or speed.** Profile passes feed only the time model and the assembly sheet. The LightBurn path ships a per-machine `.lbrn2` (M10 generator; until then a user-saved template per machine).
- **Export adapters**, chosen by `target_software` in the machine profile:

  | Target | Adapter |
  |---|---|
  | **LightBurn** (GRBL or Ruida) | the 4-colour contract above; layer-setting guidance per controller: Ruida **min power ≈ 0.85·max for cuts** (lace is mostly decelerating corners; the coupon tunes it), ramp and perforation off; GRBL **M4 dynamic power** for cuts; CO₂ score floor = tube minimum firing level (≈ 10–12%) |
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
- **Hidden region and labels:** `Hidden_i` as in §6.4. Labels never go on the front layer or on glow layers.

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
- WLED exports (§5.2): `presets.json` fragment, cfg fragment (ABL, `hw.led.matrix`), `2d-gaps.json`, ledmaps, studio shape JSON
- backlit-matrix accessories: box, aluminium back-plate drilling/adhesive template with insulating-layer outline, diffuser frames, baffles; BOM with supply, fuses and wire gauge
- adapter variants: per-op numbered SVG sets (LaserGRBL/XCS), the K40 merged-red file, the per-machine LightBurn template (user-saved until the M10 `.lbrn2` generator)
- **cut order:** the front layer's **sheet** is cut first (most detailed, most likely to fail, so a failure wastes one sheet). **Within** a sheet, holes are ordered for heat spreading (§7.1)
- project file with a **binary geometry sidecar** (delta + varint)
- **file names:** `01_L7of7-FRONT_sheetA_walnut.svg`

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
- **Pre-seal or stain before cutting** (shellac or spray lacquer), **no masking** on lace layers, on diode and CO₂ alike (pre-seal is the lace default; masking is for low-density layers); wipe off residue with alcohol or degreaser afterwards.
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

## 9. Preview and the second fabrication route
### 9.0 2D preview
- **Vector canvas:** triangulate once per result with **i_triangle** (even-odd, from IntShape). The mesh lives in world coordinates in an `Arc`. Pan and zoom go through an `egui_wgpu` paint callback with a transform uniform. Plain epaint can't fill concave shapes with holes.
- **Shadow raster:** tiny-skia (even-odd).
- **Modes:**
  - finish plan
  - unpainted
  - **backlit through-light**
  - **edge-lit glow simulation:** exp(−d/λ) falloff (λ from the coupon) plus hotspots at the LED pitch near the entry band; masked by wood layers in hybrids; static per segment colour (animation belongs to the WLED studio)
- **Inspection:** per-layer solo/peek, hidden-region overlay, issue markers with fix buttons.

### 9.1 3D preview (finished piece + basic LED light)
**One source of truth.** The 3D scene is built from the **exact exported geometry** of every physical part (art layers, frame, spacers, back panel, diffuser, LED source, base), each placed at its true stack position. Part z-positions come from **measured thicknesses + gaps**, so the preview also shows the true assembled depth.

- **Meshing:** 2D parts are extruded with the shared **2.5D slab mesher** (§9.2): triangulated caps (i_triangle) plus side walls. Interactive meshes use a 0.1 mm simplified copy; full detail is used for stills.
- **Materials:**
  - wood face colour/finish from the finish plan
  - procedural grain
  - **charred cut edges** (dark side walls; darker on diode)
  - painted/stained tones
  - cast-acrylic translucency
  - opal diffuser
  - printed-plastic look per filament colour
- **Room lighting:** one key directional light (adjustable azimuth/elevation) with a **shadow map**, which is the cue that sells layered depth, plus soft ambient. Presets: gallery wall (30° from above), side-raking, flat.
- **Basic LED light simulation (static, cheap, convincing):**

  | Mode | How it is rendered |
  |---|---|
  | **Backlit / backlit matrix** | the diffuser is an **emissive plane** whose texture is the LED layout blurred by the §5.4 diffusion kernel, coloured per WLED segment/pixel. A **backward directional light with that texture as a cookie** and its own shadow map lights the back faces and cut edges of the lace (rim glow through holes) |
  | **Edge-lit** | each acrylic layer gets an emissive texture = engraved mask × exp(−d/λ) × segment colour, additively blended |
  | **Bloom** | a small post-process glow on emissive pixels |
  | **Room ↔ night slider** | trades room light against LED light |
  | **Colours** | static per segment; a few built-in demo animations (solid, gradient, rainbow, breathe) run client-side. Real effects remain the WLED studio's job (the studio shape export is the bridge) |

- **Camera and tools:**
  - orbit/pan/zoom, view presets (front, 30°, side)
  - **exploded-view slider** (layers separate along z; doubles as an assembly guide)
  - per-layer solo, cut-away section
- **Outputs:**
  - **PNG mock-up renders** (listing photos for selling)
  - **glTF/GLB export** of the assembled model (sharing, AR viewers)
- **Renderer:** a small custom **wgpu** renderer in an `egui_wgpu` paint callback (same backend as the 2D canvas):
  - forward shading, one shadow-mapped key light, one cookie light, emissive + bloom
  - no PBR or IBL
  - budget ≈ 2M triangles at 60 fps on integrated GPUs, falling back to the simplified meshes
  - where wgpu is unavailable (the glow fallback), 3D is disabled with a message, and **three-d** (MIT, OpenGL) is the fallback option if that turns out common
  - GPL renderers (viewport-lib) are excluded

### 9.2 3D-printed parts: second fabrication route (owner's printer: Bambu Lab X2D)
**Principle:** every physical part has a **fabrication method** `fab ∈ {laser, print, buy}` chosen per part (with sensible defaults). The same geometry source feeds either the **laser route** (SVG, kerf DFM) or the **print route** (3MF, nozzle DFM). The BOM, assembly sheet and 3D preview cover both routes.

**Printer profile** (a new profile kind):
```
{ family, bed w×d×h (X2D: 256×256×260; 235.5×256×256 when both nozzles are used), nozzles [main, aux] diameters,
  chamber max (X2D 65 °C), AMS slots, materials allowed per nozzle (X2D: no TPU on aux/AMS),
  target slicer: bambu_studio | orca | prusa | generic, template 3MF (user-saved from Bambu Studio for this printer) }
```

**Print material profile:** `{PLA | PETG | ASA | PC, colour, translucency, max service temp, clearance per side (from the print fit coupon), min wall = 2 × line width, layer height}`. Defaults:

| Part | Material |
|---|---|
| Structural | PLA |
| Within ~20 mm of LEDs | **PETG**; PLA channels deform from LED heat |
| Hot / outdoor | ASA (X2D chamber) |
| Diffusers | white PLA/PETG (white for RGB) |
| Light baffles / dividers | black PLA |

**2.5D slab mesher (`ll-mesh`).** Almost every printed part here is a stack of 2D profiles along Z: spacers, combs, frames, rabbets, bases, channels, diffusers, layer plates. A part is a list of `(polygon, z0, z1)` slabs:
- For each z-interval, the cross-section is extruded as walls.
- Horizontal faces at each boundary = the **difference of the cross-sections above and below**, computed with i_overlay.
- The result is **watertight, manifold triangle meshes by construction**, using the same integer geometry as the laser route.
- True 3D features (chamfers, angled channels, horizontal pins) are optional, via **manifold3d** (Apache/MIT) in a later milestone.

**Part catalogue** (generated from the piece's own geometry and profiles):

| Part | What | Notes |
|---|---|---|
| **Stack combs / corner spacers** | printed corner or edge posts with **N slots at the exact layer pitch** (slot = measured ply + fit clearance) | spacing + registration + removable assembly in one part; replaces glue and wood spacer kits for spaced builds |
| Spacer clips / blocks | small slotted clips | for glued-sheet or mixed builds |
| **Frames / shadow boxes** | profile frame with front rabbet (glass/acrylic), layer slots or a ledge, back-panel slot, **integrated keyhole hanger** (strong in PETG), optional desk-stand feet | **auto-split** into segments when larger than the bed (§9.2 splitting) |
| **Alignment jigs** | printed jig corners or ring segments | fixes the "jig doesn't fit 12" stock" problem without wood |
| **LED tracks** | channels sized to the LED profile **envelope**, clip lips, wire routing, injection-point access | PETG |
| **Edge-lit bases** | acrylic slots (measured thickness + clearance), per-layer LED channels, **opaque black dividers**, LED-to-edge ledge, ESP32 bay, USB-C/barrel cutout, vents | dual nozzle: black dividers + white/grey body in one print |
| **Diffusers** | flat diffuser panels: default 2–3 layers × 0.2 mm white, **1 wall**, no solid perimeter; optional white-then-black (diffuse-then-block) borders | the diffuser coupon decides thickness |
| **Pixel baffles (egg-crate)** | black grid matching the matrix pitch, height from the §5.4 diffuser distance | for the backlit matrix |
| **Printed art layers** | each layer as a flat plate (≥ 1.2 mm) in its own filament colour | **print DFM**: min feature ≈ 2 × line width (0.8 mm at 0.4 nozzle), min hole ≈ 1.0 mm, so finer than laser; size ≤ bed |
| **Monolithic colour relief** (glued-stack equivalent) | the whole stack as **one object with N parts** (layer i = solid from z_i to z_i + t), each part assigned a filament | AMS colour per layer; the dual nozzle saves purges; spaced stacks can't be monolithic |
| **Hybrid stacks** | printed layers mixed into a wood stack (e.g. a thin white printed diffuser layer, a translucent PETG glow layer) | |

**Splitting for the bed.** Parts larger than the printable area (the X2D 256 mm bed is smaller than a 12" sheet) are split along straight cut lines chosen in hidden or low-stress zones. Joints:
- **dovetail/puzzle keys** in the profile (2.5D, no CSG needed)
- plus **pin holes** for 1.75 mm filament dowels

The split pieces are packed onto plates. Splitting is validated: no joint narrower than 2 × min wall, and no joint through a visible face where avoidable.

**Print DFM** (separate from laser DFM): min wall, min hole, slot clearances from the **print fit coupon** (slot widths 0.05 mm steps around the measured ply thickness; pin/hole fits), bed fit, flat-on-bed orientation (2.5D parts print flat, no supports), an overhang check only for manifold3d features, and a temperature check (PLA within the LED heat zone → warn).

**Exports:**
1. **Generic 3MF** (core spec, `threemf` crate, one object per part, colours as base materials). It always opens as geometry in Bambu Studio, Orca and Prusa.
2. **Bambu project 3MF** (X2D): generated from a **template project the owner saves once from Bambu Studio** (the same pattern as the LightBurn template).
   - Writes plates (packed parts, bed-split), per-part filament slot assignment (`model_settings.config`) and a filament list (`project_settings.config`).
   - Reverse-engineered and undocumented, so it is verified by opening and slicing in Bambu Studio in the spike. If verification fails for a Bambu Studio version, it falls back to generic 3MF.
3. **STL per part** as a last resort.
4. Optional, later: run the **Bambu Studio CLI** to slice for exact time/filament. Not a core dependency (CLI quirks).

The app never talks to the printer directly. The user opens the 3MF in Bambu Studio and sends it (LAN or cloud) as usual.

**Estimates without slicing:** print time ≈ volume / practical flow (≈ 15 mm³/s for PLA at 0.2 mm, profile-editable) plus per-plate overhead; filament grams = volume × density × infill factor. Labelled as estimates.

**Future (no work now):** a Bambu H2D owner could use its laser module through a `bambu_studio` laser adapter (SVG into Bambu Studio's laser mode). The X2D has no laser.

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
```
crates/
  ll-geom     i32 polygons, i_overlay wrapper, libm-only math, arc flattening, half-edge arrangement + faces
  ll-dfm      classify/clean, validators, density SAT, suspect-zone tiling
  ll-pattern  emitters (faces, motifs, bands, iso-field), families, composer/recipes, symmetry groups, seeds
  ll-profiles machine / material / stock / LED / LED-controller profile schema, built-ins, loader, coupon write-back (schema frozen in M1)
  ll-stack    constructions (spaced/glued/backlit/backlit-matrix/edge-lit/hybrid), rim, spacers, jig, base, LED source layout, labels, nesting, BOM/time
  ll-export   SVG writer + linter, assembly HTML, overlay PNG, WLED JSON, project file + sidecar
  ll-mesh     2.5D slab mesher (watertight by construction), bed splitting + joints, optional manifold3d features
  ll-print    printed-part catalogue generators, printer + print-material profiles, print DFM, plate packing
  ll-export3d generic 3MF (threemf), Bambu project 3MF template adapter, STL, glTF/GLB
  ll-render   3D preview renderer (wgpu: shadow map, cookie light, emissive + bloom) + PNG mock-up renders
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
  - **criterion benches as gates:** a curved mandala arrangement (bands + motifs) at the default 260 mm, and a 20k-cell Voronoi at 400 mm as a **stress test**; interactive and export budgets per §6.3
  - `cargo-deny`, plus `cargo-about` for notices (tiny-skia BSD-3)
  - manual licence check for font data (Hershey attribution, OFL)
- **Windows build:**
  - `+crt-static` and `windows_subsystem = "windows"`, portable exe
  - unsigned in v1, with the documented "More info → Run anyway" step; budget Azure Trusted Signing or an OV certificate for v1.0
- **Licence:** MIT OR Apache-2.0.

## 12. Milestones
| # | Milestone | Contents |
|---|---|---|
| **M0** | Spikes | CLI writes test sheet + mini coupon; LightBurn: size, colours 00–03 → layers, **file order kept with all optimisation off**, **SVG `A` vs cubic import**; palette 05–28 recorded; LightBurn template saved for the owner's diode (a CO₂ template is shipped as a documented example, unverified, since the owner has no CO₂); coupon cut on the owner's diode → preset numbers; **coated-engrave acrylic coupon** (frost brightness + falloff strip; decides whether M5 (glow) is viable on the diode); i_overlay ArcOptions and EdgeOverlay verified (largely done in round-4 scratch benchmarks). The WLED format is already verified against the owner's studio (§5.2) |
| **M1** | Core | **ll-profiles schema + loader**: frozen = machine, material, stock and adapter/target fields, plus **LED, LED-controller, printer and print-material profiles as stubs** (fields fixed, data in M5); a **minimal test motif set** (2 band types + 2 motifs) for the curved bench gate, so M1 doesn't depend on M2a; ll-geom (libm, **arrangement: symbolic incidence + clustering + iterated snap rounding + face trace, degenerate corpus**, face-inset with margin), **composition pipeline** (§3.1, with the motif-overlap rule and post-composition hole filter), biarc refit, ll-dfm (interactive and export validators, classify/clean), SVG writer + linter; benches as gates (**noding included**: a 20k-cell Voronoi **and** a curved mandala arrangement with bands and motifs); cross-OS hash CI |
| **M2a → v1-α** | Mandala first | **profiles, minimal:** built-ins for **20 W (default)** and 10 W diode + one CO₂ 50–60 W (Ruida), editable stock (12"×12" default, measured size, margins, default 260 mm glued outline, accessory fit check), onboarding (scoped to these built-ins), **coupon results form + write-back**; **LightBurn adapter** (+ K40 Whisperer merge with its warning, golden-file test); glued pieces ≤ default size; band composer + motif library + proportion rules, Seed/Flower of Life, vortex, Dₙ symmetry (replicate curves); **corner-bridge and spoke placers**; spaced + glued sheet **with outline jig, rotational key and glue-dot map**; **spacer kit; Hershey labels in hidden zones; micro-tabs; §7.3 time model** (default constants until coupon calibration); **minimal assembly sheet** (stack order, glue-dot map, jig, cut order); release-cut export; heat-spread order; basic nesting; preview (triangulated); CLI + basic GUI |
| **M2b → v1** | Pattern Studio | Islamic star, Voronoi lace, Truchet (2-colour + corner bridges); region-tagged silhouettes; backlit mode (recipe variants, **diffuser accessory, through-light set**); **remaining machine templates, XCS/LaserGRBL/Glowforge adapters, per-stock multi-nest, offcut tracking (offcut polygon becomes the stock outline on T1), jig fallback (segmented ring / corner locators)**; full nesting + BOM/cost; full assembly sheet; full coupon; **3D preview v1** (assembled piece, true depths, wood/char materials, shadow-mapped key light, exploded view, PNG mock-ups, GLB export); exe |
| **M3 → v1-alg** | Algorithmic pack | fractals, SDF shader mode (adaptive quadtree), guilloché/Lissajous/sine, moiré stacks, wallpaper groups for rectangles, silhouette direction-field |
| **M4 → v1-print** | Print route (accessories) | printer + print-material profiles (X2D built-in); `fab` method per part; **2.5D slab mesher**; **stack combs, spacer clips, frames (auto-split + dovetail/pin joints), jig corners, stand feet**; print fit coupon; print DFM; plate packing; **generic 3MF + Bambu project 3MF (template, verified in Bambu Studio)** + STL; BOM and assembly sheet cover both routes |
| **M5 → v1-glow** | Light | **LED hardware profiles** (BTF strips and panels; chip-specific mA, pixels vs LEDs); **backlit matrix** (strip-grid or panels, aluminium plate, box, `2d-gaps.json` mask, `hw.led.matrix` cfg + studio `panel` shape, wiring probe, ABL for heat, round-trip tests against the studio's `matrix2d` and `fake_wled`), which is not gated on acrylic and can ship first in M5; edge-lit + hybrid (gated on the M0 acrylic coupon) with outline/engrave process options, LED base generator (strip-driven pitch, dividers, power), falloff model, glow preview, **WLED presets + studio shape export**; base-fit and diffuser coupons; **3D preview LED simulation** (emissive diffuser + cookie light + edge-lit emissive + bloom); **printed LED tracks, edge-lit bases, diffusers, pixel baffles** |
| M6 | Generic: bring-your-own layers | v2.1 §6.4 import, report-only clean, tiered gate |
| M7 | Generic: landscape scenes | v2.1 §8 engine; personalisation text |
| M8 | More (incl. **printed art layers + monolithic colour relief + hybrid stacks**) | Celtic interlace, Penrose, art deco, L-systems, reaction–diffusion; topo/fields, glued relief |
| M9 | Photo (assisted) | |
| M10 | Polish (+ manifold3d true-3D features, Bambu Studio CLI estimates) | no-fit-polygon nesting, generated `.lbrn2`, direct GRBL G-code, web build, code signing |

**Budget miss policy:** missing the export validation budget (3 s per layer /
20 s per stack) in M2a is logged as a performance bug and does not block
v1-α. Export shows progress and per-layer caching. The budget **must** be met
before v1 (M2b).

## 13. Acceptance (v1)
1. **Automated:** 20 seeds × family × recipe × the **fixed acceptance profile set** pass all HARD and ADVISORY checks. The set is the owner's **20 W diode + 12"×12" stock at 260 mm**; 10 W diode + 400×400 (low-power coverage); CO₂ 60 W + 600×400; K40 + 300×200 at 180 mm **spaced** (no jig) / 170 mm glued, each with its own piece size. Other profiles are covered by property tests, not acceptance. Aesthetic warnings stay within thresholds:
   - visible area per layer 8–40%
   - lace open-area ratio 35–65%
   - detail density rising toward the front unless the recipe says otherwise
   - adjacent-band density contrast ≥ 1.5×
   - cell aspect 0.6–1.6
   - no edge slivers
   - no "mush" (≤ 1 cut edge per 4 mm)
   - symmetry intact at the crop
2. **Physical:** the owner cuts four pieces on the **20 W diode**: mandala, vortex, Islamic, and a **dense Voronoi lace front layer**. Criteria:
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
| Unverified numbers for CO₂, 5 W, 40 W, 60–70 W diode, Glowforge area, BTF widths | all marked provisional/[V]; coupon write-back per machine instance; onboarding asks for measured values |
| Profile scope creep | M1 freezes the schema; M2a ships only 3 machine built-ins; the rest come in M2b |
| Non-LightBurn software silently drops layers or double-kerfs | per-software adapters; kerf-offset-0 rule and 10 mm check square |
| LED heat in closed boxes | heat-sized ABL, aluminium plate, W/cm² warning, `2d-gaps` dark pixels |
| Bambu 3MF project format is undocumented and changes | template-based generation, a Bambu Studio verification spike per release, generic 3MF fallback |
| X2D bed (256 mm) is smaller than 12" pieces | auto-split with dovetail/pin joints; warn when splitting would cross visible faces |
| 3D renderer scope creep | fixed feature list (shadow map, cookie light, emissive, bloom); no PBR/IBL |
| Printed parts near LEDs soften | PETG default near LEDs, temperature check |

## 15. Open questions for the owner
1. ~~Repo name~~: **LL Studio** (`aceftwspades/LL-Studio`). The owner creates the empty repo; then it gets pushed.
2. ~~Machine~~: answered. A **20 W diode** on 12"×12" 3 mm ply is the default (changed from 10 W at the owner's request); all machines, stock and LEDs are profiles.
3. Spaced or glued: which do you build more? (Both are supported; this only sets the default.)
4. Which BTF strip and panel do you already own, so the default LED profile matches?
5. Print route defaults: PLA for structure and PETG near LEDs (OK?), and which AMS colours you normally keep loaded (to seed filament slots).
6. Stack combs (printed slotted corner posts) as the **default spacer** for spaced builds once M4 ships, or keep wood spacer kits as the default?
