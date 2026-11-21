# Layered Laser-Cut Artwork — Research Dossier

Research for a new application that generates layered artwork as SVG files
for LightBurn. Researched 2026-11-20.

**Confidence tags** used throughout:
- **[S]** sourced: stated by one or more sources listed at the end.
- **[C]** consensus: several independent practitioner sources agree.
- **[D]** derived: my own reasoning or engineering judgment, not taken from a source.
- **[V]** must be verified on a real machine or in LightBurn before we rely on it.

Note on method: this session's network allowed web search but blocked direct
page fetches (DNS failures for LightBurn docs/forum, maker blogs). The facts
below come from search-result excerpts of those pages. Anything thin is
marked [V].

---

## 1. What layered laser-cut art is

A layered piece is a stack of flat sheets (wood, paper, acrylic, card), each
cut to a different outline. Depth comes from the stack: the edges of upper
layers cast shadows on lower layers, and the eye reads each sheet as a
plane in space [C]. Common genres:

| Genre | Typical look | Notes |
|---|---|---|
| **Shadow box / paper-cut scene** | Landscape or scene seen *through* framed cutout layers, back layer is sky | Layers separated by spacers at the frame; every layer needs a border frame [C] |
| **Stacked relief (glued)** | Layers glued face-to-face, upper layers smaller | Topographic maps, mandalas, animal portraits [C] |
| **Layered mandala** | Radially symmetric, each layer more open toward the front | 2–6 mm material common [S] |
| **Topographic / contour map** | Each layer = one elevation band | Many dedicated tools exist (TopoStack, topo-layers, Maperivo) [S] |
| **Backlit lightbox** | Shadow box with LEDs behind / between layers | Diffuser needed; LED hotspots if too close [S] |
| **Painted/stained layered wood** | Layers finished in a value gradient | Stain combines with layers below, paint covers [S] |

---

## 2. Visual design principles (what makes it *good*)

### 2.1 Depth planning
- **Split the scene into foreground, midground and background** [C]. The 3D effect comes from this separation, not from the number of sheets.
- **Give each layer its own job** (e.g. back = hills, middle = trees, front = flowers) and **don't repeat the same shapes on every layer** [S].
- **Per-zone cutting rule** from paper shadow-box practice [S]:
  - *Back layer*: uncut, or a simple background (sky, sun).
  - *Middle layers*: cut away the margins around elements that should come forward.
  - *Front layer*: follows the outlines of the main subjects (the focal point).
- Typical structure: a solid background, 1–3 background cutout layers, and 2–3 front layers including one focal layer [S].

### 2.2 Layer count
- Consensus range is **3–8 layers**. Simple signs use 2–3, shadow boxes 5 or more [C].
- 5 layers is the most common recommendation for a clear depth effect; 5–9 is still easy to assemble; 10+ gives dramatic, atmospheric depth but is hard for beginners [C].
- Layer count is limited by frame depth: 10 layers in a 1-inch frame will press the front layer against the glass [S].
- **App default: 5 layers, range 2–12** [D].

### 2.3 Value and colour progression
- **Value matters most** for readability in layered paper art [S].
- **Atmospheric perspective**: distant layers lighter, cooler, less saturated, lower contrast; front layers crisp, dark and high-contrast; **shift value by a small, even step per layer** [S].
- Conflict in sources: some craft guides say "darkest at the back". Two coherent conventions exist [S]:
  1. **Atmospheric** (light back → dark front): reads as landscape distance. Best for scenes.
  2. **Tunnel / glow** (dark back → light front): reads as depth into a hole, or a glowing focal point. Best for mandalas and backlit work.
  → The app should offer both as palette presets [D].
- Saturation drops and hue cools with distance [S].
- **Back layer colour matters**: it shows through every cutout, and plain white or raw card makes the whole piece look washed out [S].
- For wood, **dyes and stains** keep grain visible and combine across coats; diluting one colour gives a monochrome gradient [S]. Paint covers fully.

### 2.4 Composition and readability
- One clear **focal point** on a front layer [S].
- **Avoid overcrowding.** Clutter destroys impact, and beginners should avoid dense cityscapes and highly detailed characters [S].
- **Check from the front after each layer**: important details must stay visible and must not be hidden by a layer in front [S]. → In the app this becomes an automatic *occlusion check* [D].
- **Silhouette readability** [D]: a layer is seen mostly as a silhouette against the layer behind it, so each layer's outline should be recognisable on its own. *(Corrected in review round 1: interior negative space, such as windows, branch gaps and star holes, is half the papercut look and essential for backlit work. Cut it, within min-feature rules. Engraving and scoring add texture on top.)*
- **Reveal width** [D]: the visible ledge between a layer's edge and the edge of the layer behind it. Under about 1–2 mm it disappears or looks like a cutting error. Generous, varied reveals read as depth. Nothing I found states a number, so this needs a physical test [V].
- **Overlap** is the strongest depth cue: front shapes should partly cover the shapes behind them [D, standard pictorial depth cue].

### 2.5 Spacing and lighting
- **Spacing is what separates professional work from beginner work.** Treat each layer as a separate plane, not a sheet glued on the last [S].
- Spacers: about 3 mm between layers is common, as are 1/4" scrap blocks or foam strips at the border [S]. Spacers must not be visible from the front [S].
- **Uniform spacer heights give even shadow lines** [S].
- Raised layers cast their own shadows, and side or top light makes the depth dramatic [S].
- Backlit builds:
  - LEDs too close to the diffuser show as hotspots [S].
  - In shallow boxes use a denser strip or a second diffuser rather than moving the LEDs closer [S].
  - Diffusers can be paper, frosted acrylic or fabric [S].
  - A translucent or tissue layer can mute regions such as water reflections [S].

---

## 3. Fabrication constraints (what makes it *cuttable and buildable*)

### 3.1 Minimum feature sizes
| Rule | Value | Source |
|---|---|---|
| Smallest detail ≥ material thickness | wood/acrylic general rule | [C] (Handyloom; metal DFM sources say 1–1.5×t for holes) |
| Webs/bridges ≥ material thickness | prevents overheating & breakage | [S] |
| Section widths ≥ 2×t (conservative) | structural | [S] (metal-oriented) |
| Paper: thinnest reliable line | **1.5–2 mm** | [S] Glowforge community |
| Paper: gap between thin cuts | **2–3 mm** | [S] |
| Features below kerf width are lost | — | [S] |
| Feature spacing | ≥1 mm, 2.5 mm preferred | [S] Purdue lab |

→ App rule [D]: `min_feature = max(material_floor, k_t × thickness)`, with
material floors of about 1.5 mm for paper and about 2 mm for 3 mm ply, and
k_t defaulting to 1.0. This applies to both solid widths and gaps. All values
are user-editable and should be calibrated with a test-coupon generator [V].

### 3.2 Kerf
- Diode laser in thin ply: **about 0.08–0.20 mm**. CO₂ in 2–5 mm ply: **about 0.26–0.62 mm** [S].
- For stacked art, kerf shrinks every outline by about kerf/2. Because all layers shrink the same way, alignment is unaffected [D]. *(Corrected in review round 1: feature sizes are affected. Every solid loses a full kerf in width and every gap gains one, so on CO₂ a 2 mm bridge becomes about 1.5 mm. Diode kerf is also tapered. **DFM checks must run on post-kerf geometry**, while the output stays un-offset except for fit features: inlays, slots, peg holes and press-fits.)* Measure your own kerf [S].
- LightBurn's own kerf offset can misbehave on mixed open and closed paths [S]. One more reason to emit only closed paths [D].

### 3.3 Islands, bridges and support
- **Shadow-box (spaced) layers: nothing may float.** Every piece must connect to the frame [S]. Pieces that fall out of a cut layer are lost.
- **Glued stacks:** a piece on an upper layer can be an island as long as it sits fully on material in the layer below, because it gets glued down [D]. It still needs **registration**, since it has no frame to locate it.
- Commercial generators (Atomm) **add bridges to tie islands back** automatically [S].
- No source gave a bridge width, so the minimum-feature rule applies [D/V].
- **Key derived insight [D]:** in a spaced shadow box, material on a deeper layer that is *hidden behind a front layer* is invisible. Bridges and extra hidden material can be **routed behind front-layer material** so they add strength without being seen. This is an optimisation few hand designers bother with, and software can do it automatically.

### 3.4 Glue-up, alignment, warping
- Every layer must be **exactly the same outer size** for alignment [S].
- Alignment options [S]:
  - alignment marks
  - reference corners
  - **pin holes / dowels** through hidden areas
  - a **jig around the outline**, outside edges first
  - precision alignment pegs for many-layer topo builds
- **Glue needs raw wood**: it doesn't bond to ink or paint. Plan unpainted glue zones [S].
- Keep glue at least about 12 mm (1/2") back from visible painted edges to avoid squeeze-out [S].
- **Warping**:
  - Water-based glue on thin sheets is the main cause, so use as little as possible [S].
  - Assemble at the humidity the piece will live in [S].
  - MDF and laser-grade ply are more stable than solid wood [S].
  - Reports on basswood conflict [S].
  - Hold sheets flat while cutting with pins or magnets [S].
- Assemble back to front, removing masking only once everything is aligned [S].

### 3.5 Cut order and LightBurn production
- Cut **inner details first and the outer perimeter last** so the part stays in the sheet [S]. LightBurn's "Cut inner shapes first" does this, but **only when the outer shape is closed**, and grouping or "Reduce travel moves" can defeat it [S].
- **Duplicate overlapping lines double-cut and are a fire hazard** [S]. The exporter must de-duplicate.
- LightBurn tabs are generated per closed shape [S].
- Deepnest and SVGnest (MIT) merge shared lines and nest parts with kerf spacing. Nesting several small layers onto one sheet is a real need [S].

### 3.6 Materials
| Material | Thickness | Notes |
|---|---|---|
| Laser plywood (birch/poplar/basswood) | 3 mm most common | stability varies; "laser grade" preferred [S] |
| MDF | 3 mm | flat, paints well, needs good extraction [S] |
| Cardstock | ~0.3 mm (216–300 gsm) | solid-core tears less [S]; foam/card spacers |
| Acrylic | 3 mm | backlit / edge-lit; mixing with wood common |
| **Never laser**: foam-core/polystyrene, PVC | — | toxic / fire [S] |

---

## 4. LightBurn SVG import — what the generator must emit

| Fact | Status |
|---|---|
| LightBurn maps **colour → layer** by best (nearest) match. Exact palette colours are safest | [C] |
| Import largely ignores fill/stroke *styling* and reads colours. Where both exist, **stroke colour wins**. Line width is ignored | [S] (secondhand staff quote, conflicting threads) |
| Gradients, patterns and embedded rasters are ignored | [S] |
| Layer palette is hard-coded and can't be changed | [S] |
| Palette (verified rows): **00 #000000, 01 #0000FF, 02 #FF0000, 03 #00E000, 04 #D0D000**. T1 #F36926, T2 #0C96D9 (forum) | [S] |
| Layers 05–28: values exist in the official table but I couldn't retrieve them. **Get them from LightBurn's palette export (.ase/.xml) before coding** | [V] |
| Saved project or library settings can override expected layer settings | [S] |
| Size problems come from unitless/px/% width & height, or a viewBox that doesn't match the size. Inkscape assumes 96 DPI, Illustrator 72 DPI | [C] |
| Fill mode needs closed shapes | [S] |
| `.lbrn2` is XML. No official schema, but community docs exist (Kerfview, OpenBurn): `CutSetting` entries indexed by `CutIndex`, `Shape` with `XForm` + `VertList`/`PrimList` | [S] |

**Derived SVG export contract [D]:**
1. `width="…mm" height="…mm"` plus `viewBox="0 0 W H"` with **1 user unit = 1 mm**. No % or px.
2. Only `<path>` elements with absolute coordinates. No `transform`, `<use>`, `<clipPath>`, `<mask>`, `<text>`, CSS classes or `<style>` blocks. Inline attributes only.
3. `fill="none"` and `stroke="<exact LightBurn hex>"` on every path. Operation is encoded by colour: cut, score, engrave-fill and guide each get a dedicated palette slot.
4. Every cut path closed (`Z`). No duplicate or overlapping segments.
5. Group per operation with `<g id="cut">` and so on. Grouping is for humans, since LightBurn keys on colour.
6. Engraved text converted to outlines (paths), never `<text>`.
7. Optional future target: native `.lbrn2`, which carries power and speed per layer. Not before M10 (PLAN §7.1, §12), since the format is unofficial.

---

## 5. Existing tools (competitive landscape)

| Tool | What it does | Gap we can fill |
|---|---|---|
| Atomm Layered Cutting / Papercut / Mandala generators | AI: photo/prompt → layered SVG. Adds island bridges. 1:1 mm SVG | Closed SaaS, little DFM control, no hidden-bridge optimisation |
| MarcAM AI Layered Art Studio | prompt/photo → 3/5/7 layers, "starting point, review before cutting" | Output needs manual cleanup |
| LaserBurn AI | Gemini art → traced SVG, "every trace needs cleanup" | Same |
| Depth2Beam | photo → height map → relief / layered SVG export | Relief-oriented |
| TopoStack, topo-layers (OSS), Maperivo, MyLaserTools | DEM → contour layers, cleanup (smoothing, min feature), one SVG per layer + overlay | Maps only |
| Deepnest / SVGnest | nesting | Not a design tool |

**Takeaway [D]:** the common complaint is that output "needs cleanup before
it will cut". The differentiator is **guaranteed-manufacturable output**: DFM
rules enforced by construction, a checklist report, hidden bridges, nesting
and LightBurn-exact export. Generation quality matters, but trustworthiness
of the files matters more to someone feeding a laser.

---

## 6. Algorithms and libraries

| Need | Option | Notes |
|---|---|---|
| Monocular depth from photo | **Depth Anything V2 Small**, ONNX via Transformers.js, WebGPU + WASM fallback | Small = Apache-2.0. **Base/Large = CC-BY-NC**, so avoid them for commercial use [S] |
| Raster → vector | ~~Potrace~~ (**GPL-2.0 in every JS/WASM port**, so it would make the app GPL) / VTracer (MIT, colour, O(n)) | *Round 1: dropped tracing. Use marching squares on continuous fields, and generate procedural content as vectors directly* |
| Polygon booleans and offsets | **Clipper2** (C++). JS: clipper2-wasm (fastest), clipper2-ts. Python: pyclipr | union, difference, inflate/deflate, simplify [S] |
| Min-feature cleanup | Morphological **opening** (deflate then inflate by r) removes features narrower than 2r. **Closing** (inflate then deflate) fills gaps narrower than 2r | standard [D] |
| Nesting | SVGnest/Deepnest (no-fit polygon + GA, MIT) | [S] |
| Depth layering | Quantise depth into N bands. Plane quantisation handles slopes poorly unless there are many planes [S]. Layered-depth-image research (Shih et al. 2020) handles occlusion and inpainting [S] | |
| 3D preview | three.js extrude of each layer polygon at z = i×(t+gap) | [D] |

### 6.1 Core geometric model [D]
Number the layers from the **back**, i = 0 … N−1, and let `h(x,y)` be a
"nearness" field (depth map, label map or procedural height). Then:

- **Glued stack:** `M_i = { h ≥ τ_i }`. This gives **monotone nesting**, M_{N−1} ⊆ … ⊆ M_0, which guarantees every upper piece sits on material below.
- **Spaced shadow box:** `M_i = Frame ∪ { h ≥ τ_i } ∪ Hidden_i`, where the visible part is the same nested set. `Hidden_i` is any material in the region covered by the union of the layers in front. That region is free for bridges and strength.
- **Visible region of layer i:** `V_i = M_i \ ∪_{j>i} M_j`. The occlusion check flags any intended detail that falls outside V_i.
- **Reveal check:** the width of `M_i \ M_{i+1}` along each edge should be at least `min_reveal`.

The whole pipeline is "make a nearness field → pick thresholds → clean each
mask under DFM rules while keeping the nesting → handle islands per
construction mode → vectorise → export". It is the same for photos, maps,
mandalas and procedural landscapes, which is what makes one app able to
cover all of them.

---

## Sources
- [Opt Lasers — layered wood art guide](https://optlasers.com/layered-laser-cut-wood-art-guide)
- [Handyloom — layering tips](https://handyloom.com/techniques-of-laser-cut-artwork/)
- [Craftgineer — stacked layer art](https://craftgineer.com/blog/stacked-layer-art)
- [Crafteker — layered wood wall art](https://crafteker.com/layered-wood-wall-art-laser/)
- [Instructables — layered cut wood landscape](https://www.instructables.com/Create-a-Layered-Cut-Wood-Landscape/)
- [Adafruit — layered LED art panel (WLED)](https://learn.adafruit.com/laser-cut-layered-led-art-panel-wood-acrylic-with-wled/laser-cutting)
- [Loklik — mastering multi-layer paper projects](https://community.loklik.com/t/article-series-mastering-multi-layer-paper-projects-part-3/75468)
- [Orange_Witch — 24 secrets of shadow box](https://note.com/orange_witch/n/n9a8a7ca40787?hl=en)
- [Creative Fabrica — shadow box template designer notes](https://www.creativefabrica.com/the-artistry/3d-crafting/making-a-shadow-box-template-designer-notes/)
- [MuralMoods — colour theory for layered paper art](https://muralmoodsart.com/articles/color-theory-layered-paper-art-guide/)
- [MuralMoods — shadow box with Cricut/Silhouette](https://muralmoodsart.com/articles/how-to-make-layered-paper-cut-shadow-box-cricut-silhouette/)
- [LibreTexts — atmospheric perspective](https://human.libretexts.org/Courses/Coalinga_College/Drawing_Perspectives/05:_Atmospheric_Perspective/5.04:_Understanding_Atmospheric_Perspective)
- [Maperivo — layered SVG best practices](https://maperivo.com/blog/layered-svg-files-for-laser-cutting-best-practices)
- [Maperivo — glue, alignment, kerf, warping](https://maperivo.com/blog/layered-laser-art-glue-alignment-kerf-warping)
- [Supergraphics — 17-layer topographic map case study](https://supergraphics.com/blog/wooden-topographic-map-case-study/)
- [Canadian Woodworking — contour line wall art](https://canadianwoodworking.com/project/contour-line-wall-art/)
- [Glowforge community — papercut lightbox](https://community.glowforge.com/t/papercut-lightbox-and-frame/39080)
- [Atomm — LED sign designs (diffusion)](https://www.atomm.com/collection/11752-led-sign-designs)
- [DigiKey — LED diffusion ideas](https://www.digikey.com/es/maker/projects/13-ideas-for-led-diffusion/9f884021663b43a2b2df33ca334b2bcf)
- [Rockler — layered stain effects](https://rockler.com/learn/layered-color-special-effects-stain)
- [Rothko & Frost — wood dyeing](https://rothkoandfrost.com/blogs/stuff-you-should-know/how-to-dye-wood-a-professional-guide-to-vibrant-deep-grained-finishes)
- [Xometry — laser cutting design rules](https://www.xometry.com/resources/sheet/laser-cutting-rules/)
- [Sculpteo — laser cutting materials guidelines (PDF)](https://info.sculpteo.com/hubfs/Material%20comparisons/Laser%20cutting%20materials%20design%20guidelines.pdf)
- [LightBurn docs — Layer Colors](https://docs.lightburnsoftware.com/LayerColors.html)
- [LightBurn docs — Color Palette](https://docs.lightburnsoftware.com/latest/Reference/UI/ColorPalette/)
- [LightBurn docs — Optimization Settings](https://docs.lightburnsoftware.com/OptimizationSettings.html)
- [LightBurn forum — programmatically creating recognizable SVG](https://forum.lightburnsoftware.com/t/programmaticaly-creating-recognizable-svg-files/184165)
- [LightBurn forum — fill colour into stroke colour](https://forum.lightburnsoftware.com/t/lightburn-turns-fill-color-into-stroke-color-in-svg/115843)
- [LightBurn forum — Inkscape colours wrong](https://forum.lightburnsoftware.com/t/lightburn-importing-colors-all-wrong-from-inkscape/93560)
- [LightBurn forum — LBRN2 file documentation](https://forum.lightburnsoftware.com/t/lbrn2-file-documentation/52174)
- [LightBurn forum — RGB for T1/T2](https://forum.lightburnsoftware.com/t/rgb-values-for-t1-and-t2-layers/60580)
- [vectosolve — LightBurn SVG import guide](https://vectosolve.com/blog/lightburn-svg-import-guide)
- [Dallas Makerspace — LightBurn scaling](https://talk.dallasmakerspace.org/t/lightburn-scaling/35689)
- [Kerfview — .lbrn2 viewer/format](https://kerfview.com/)
- [OpenBurn (GitHub)](https://github.com/SJLS27/openburn)
- [Atomm — layered papercut generator](https://www.atomm.com/creativetools/community/image-to-layered-papercut-generator)
- [MarcAM — AI layered art](https://www.marcam.uk/layered-art.html)
- [LaserBurn AI](https://www.laserburnai.com/)
- [Depth2Beam](https://www.depth2beam.com/)
- [TopoStack](https://topostack.app/)
- [topo-layers (GitHub)](https://github.com/paperclipmonkey/topo-layers)
- [Deepnest (GitHub)](https://github.com/rdwh/deepnest)
- [Depth Anything V2 Small (ONNX)](https://huggingface.co/onnx-community/depth-anything-v2-small)
- [Potrace manual](https://potrace.sourceforge.net/potrace.1.html)
- [Clipper2-ts](https://cdn.jsdelivr.net/npm/clipper2-ts@2.0.1-17/README.md)
- [clipper2-wasm](https://cdn.jsdelivr.net/npm/clipper2-wasm@0.2.1/README.md)
- [Shih et al. 2020 — 3D Photography using Context-aware Layered Depth Inpainting](https://openaccess.thecvf.com/content_CVPR_2020/html/Shih_3D_Photography_Using_Context-Aware_Layered_Depth_Inpainting_CVPR_2020_paper.html)
- [Bak et al. CVPRW 2023 — Variable LDI](https://openaccess.thecvf.com/content/CVPR2023W/LFNAT/papers/Bak_Light_Field_Synthesis_From_a_Monocular_Image_Using_Variable_LDI_CVPRW_2023_paper.pdf)

---

# Part 2 — Pattern generation, themes, Rust (researched 2026-11-20, round 4 input)

## 7. Market themes (what people buy)
No official Etsy sales data exists. These come from marketplace category pages and trend reports, and are directional only [S].

| Theme | Evidence | Fit for a *pattern* generator |
|---|---|---|
| **Mandalas** (incl. LED-backlit 7–12 layer) | "Top-validated" Etsy 2026; many 7–9-layer listings; 12-layer LED mandala files [S] | **Core**, fully parametric |
| **Mandala animals / pattern-in-silhouette** (owl, elephant, deer filled with lace) | widespread in layered listings [S/D] | **Core**: silhouette mask + pattern lace |
| **Op-art vortex / tunnel / spiral** | commercial 10-layer hardwood vortex; Fraser-spiral pieces; concentric receding frames [S] | **Core**, transform progression |
| **Islamic / geometric star** | a dedicated "islamic shadow box" template category [S] | **Core**, Hankin/Kaplan |
| **Topographic maps** | trending premium category; many tools [S] | Field + contour (existing plan) |
| **City skylines** | "top-validated" [S] | Silhouette library or import (later) |
| **Animals / wildlife scenes, forest/deer, mountains, ocean** | bestseller bundles; "reliably popular non-seasonal" [S] | Generic scene workflow (later) |
| **Tree of Life** | high volume but **saturated** [S] | Low priority |
| **Seasonal** (Christmas village, nativity, Halloween) | largest template categories [S] | Theme packs (later) |
| **Personal** (family names, wedding, baby, memorial, Mother's Day) | evergreen [S] | Text + any pattern |

Style trends: earthy brown palettes; buyers moving from flat silhouettes to layered depth [S].

## 8. Pattern families for layered wood
| Family | Algorithm | Laser notes | Layering behaviour |
|---|---|---|---|
| Mandala / rosette | fold count n (8-fold common), ring bands with motif per band, mirror within wedge | 7–9 layers common; 3–4 mm birch; spacers 3–5 mm or glued; **every piece connected** [S] | layers share outline + origin, each "cut a step deeper" [S] |
| Vortex / tunnel / spiral | concentric shape rings, per-layer rotation Δθ + scale | contrasting species gradient (maple → walnut) [S] | transform progression |
| Voronoi / cellular | Delaunay dual; **Lloyd relaxation** evens cells, avoiding slivers [S] | raise evenness or lower count if slivers [S]; walls 1–2 mm anecdotal [S] | density or relaxation sweep, nested cells |
| Truchet | quarter-arc tiles, random orientation; arcs meet at edge midpoints so curves connect [S] | laser hex-Truchet precedents; must avoid closed-off cutouts [S] | tile-set per layer, offset grids |
| Islamic star | Hankin polygons-in-contact: rays from edge midpoints at contact angle θ over a polygon tiling; Kaplan 2005 algorithm + rosette transform [S] | strapwork = wall graph | contact-angle sweep, or strap on one layer and fill on the next |
| Celtic knot / interlace | grid-based knot algorithm with over/under alternation [S]; tile generators often get crossings wrong [S] | | **over/under crossings expressed by layers**, a natural fit [D] |
| Guilloché / spirograph | rose-engine / hypotrochoid curves [S] | raw lines too thin, so render as bands ≥ w [D] | phase sweep |
| Penrose (P2/P3) | substitution / deflation rules [S] | laser-cut precedent in 4 mm ply [S] | deflation level per layer [D] |
| Reaction–diffusion | Gray–Scott simulation [S] | raster, so marching squares + clean | feed/kill sweep or field threshold |
| L-system | turtle grammar [S] | branches as tapered bands | iteration depth per layer |
| Art deco | sunbursts, fans, stepped bands, chevrons on exact geometry [S] | | stepped bands map naturally to layers |
| Waves / contours | noise isolines (marching squares) | | phase or threshold sweep |

Existing tools with these families (rackcut, flowshape.art, GenerativeArt, guilloché generator, tile-filling) target plotters or engraving, not **layered, connected, DFM-checked cut stacks** [S]. That is the gap.

## 9. Derived: how a pattern becomes a *layered* piece [D]
**Representation.** Most patterns are a **planar line graph** (strapwork, cell walls, rosette lines).
- material = `buffer(graph edges, wall/2) ∪ rim`
- holes = graph faces

This makes the DFM rules structural:
- wall width = w by construction
- connectivity = the graph is connected to the rim
- min hole = face inscribed radius ≥ g/2, otherwise fill the face
- inner corners rounded ≥ kerf by round joins

**Layering operators:**
1. **Deepen (offset progression):** the same graph, wall width grows toward the back (or holes shrink). This gives a bevelled, carved look and is the classic layered mandala.
2. **Radial / window reveal:** layer i keeps pattern only outside a window W_i that shrinks toward the back, giving a stepped well toward the centre (mandala, tunnel).
3. **Transform progression:** rotate Δθ and/or scale s per layer (vortex, spiral).
4. **Parameter sweep:** phase, noise slice, density, contact angle or Lloyd iterations per layer.
5. **Field mask:** pattern ∩ {h ≥ τ_i}, a pattern carved into a topo or relief.
6. **Family stack:** a different pattern per layer, e.g. coarse Voronoi at the back, star lattice at the front.
7. **Interlace:** a knot or weave's over-strands on layer i+1 and under-strands on layer i.
8. **Silhouette mask:** every layer clipped to a silhouette (heart, moon, animal outline), with the silhouette edge as rim. This gives "mandala animals".

**Glued pattern stacks differ from relief stacks.** Each lace layer is a single connected sheet, so it doesn't need full support from below. It does need a minimum **glue contact area**, overlap(M_i, M_{i+1}) ≥ some fraction, spread across the piece [D].

## 10. Rust ecosystem (versions and licences checked on crates.io, 2026-11-20)
| Need | Crate | Version | Licence | Notes |
|---|---|---|---|---|
| Booleans + offsets | **i_overlay** | 9.2.0 | MIT/Apache-2.0 | pure Rust, integer + float APIs, buffering; geo uses it internally (geo 0.33.1 pins i_overlay < 4.6, so don't mix versions); vendor benchmark ≈ Clipper2 speed [S] |
| alt booleans | clipper2 (Rust wrapper) | 0.6.1 | MIT/Apache-2.0 | needs a C++17 toolchain [S]; fallback only |
| Curves, flattening | **kurbo** | 0.13.1 | Apache-2.0/MIT | |
| SVG import | **usvg** | 0.50.0 | Apache-2.0/MIT | older versions were MPL-2.0, so pin a recent one [S] |
| Delaunay / Voronoi | **spade** | 2.15.1 | MIT/Apache-2.0 | |
| Noise | noise / fastnoise-lite | 0.9.0 / 1.1.1 | MIT/Apache / MIT | |
| Seeded RNG | **rand_chacha** | 0.10.0 | MIT/Apache-2.0 | stable across platforms |
| GUI | **eframe/egui** | 0.37.0 | MIT/Apache-2.0 | immediate mode, fastest start for tool/editor UIs; manage repaints [S]; also builds to web |
| Raster preview | tiny-skia | 0.12.0 | BSD-3-Clause | CPU, Skia algorithms [S] |
| File dialogs | rfd | 0.18.0 | MIT | |
| Serialization | serde_json | 1.0.154 | MIT/Apache-2.0 | |
| Property tests | proptest | 1.12.0 | MIT/Apache-2.0 | |

GUI alternatives:
- **iced**: Elm-style; web target experimental.
- **Slint**: triple-licensed, with friction around its licence.
- **Tauri**: web UI in a Rust shell.

egui is the pragmatic pick for a parameter-heavy tool with a canvas [S/D]. The whole dependency set is permissive, so the app can be **MIT OR Apache-2.0** (Rust convention), enforced with `cargo-deny` [D].

### Part 2 sources
- [Etsy — laser cut layered wood art](https://www.etsy.com/market/laser_cut_layered_wood_art)
- [Accio — multi-layer laser cut art trends 2026](https://www.accio.com/business/multi-layer-laser-cut-art)
- [Accio — top-selling laser cut items on Etsy](https://www.accio.com/business/top-selling-laser-cut-items-on-etsy)
- [Gweike — trending laser cut wood products 2026](https://www.gweikecloud.com/blogs/news/laser-cut-wood-products-ideas)
- [Design Bundles — shadow box template categories](https://designbundles.net/lightsandsilhouettes)
- [Atomm — 46 shadow box ideas](https://www.atomm.com/blog/2323-shadow-box-ideas)
- [Atomm — what is mandala art](https://www.atomm.com/blog/2727-what-is-mandala-art)
- [Atomm — multilayer mandala #35](https://www.atomm.com/project/98566-laser-cut-multilayer-mandala-35-wall-art-8-layered-mandala-design-3d-wall-decor-xcs-svg-dxf-dwg-ai-files)
- [Mandala Layers Studio](https://www.mandalalayers.com/)
- [freelaserfile — mandala SVGs](https://freelaserfile.com/blog/free-mandala-svg-laser-cutting)
- [Etsy — 12-layer LED mandala](https://www.etsy.com/listing/1210072255/12-layer-laser-cut-mandala-with-led)
- [Trancentral — 10-layer vortex](https://reach.dog/shop/trancentral-shop/products/10-square-vortex-10-layer-wall-art)
- [Instructables — 3D optical illusion wood art](https://www.instructables.com/3d-Optical-Illusion-Wood-Art/)
- [Kaplan 2005 — Islamic star patterns from polygons in contact](https://cs.uwaterloo.ca/~csk/publications/Papers/kaplan_2005.pdf)
- [Bridges 2008 — Hankin's method](https://archive.bridgesmathart.org/2008/bridges2008-21.html)
- [Bridges 2025 — Girih methods](https://archive.bridgesmathart.org/2025/bridges2025-255.pdf)
- [Bridges 2024 — Truchet edge matching](https://archive.bridgesmathart.org/2024/bridges2024-467.pdf)
- [Instructables — laser cut hexagonal Truchet](https://www.instructables.com/Laser-Cut-Hexagonal-Truchet-Pattern)
- [Lloyd's algorithm](https://en.wikipedia.org/wiki/Lloyd%27s_algorithm)
- [Voronoi generator notes](https://madegooddesigns.com/?p=136537)
- [Lasercut Penrose tiles](https://mathematicians.org.uk/projects/penrose-tiles/)
- [Laser cut Turing patterns](https://jpolka.blogspot.com/2013/01/laser-cut-turing-patterns.html)
- [Celtic knot generator](https://rubydoc.info/github/bezborodow/celtic-knot)
- [V1 Engineering — Celtic knots thread](https://forum.v1engineering.com/t/celtic-knots/33873)
- [Art deco pattern tool](https://madegooddesigns.com/tools/art-deco-pattern/)
- [Guilloché generator](https://guillochegenerator.com/)
- [rackcut](https://github.com/ogabrielluiz/rackcut)
- [GenerativeArt](https://github.com/utrost/GenerativeArt)
- [tile-filling](https://github.com/gddickinson/tile-filling)
- [flowshape.art](https://flowshape.art/)
- [i_overlay (crates.io)](https://crates.io/crates/i_overlay)
- [iShape performance](https://ishape-rust.github.io/iShape-js/overlay/performance/performance.html)
- [clipper2 crate](https://lib.rs/crates/clipper2)
- [geoparquet-io PR on geo/i_overlay pinning](https://github.com/geoparquet-io/tylertoo/pull/590)
- [Rust GUI comparison 2026](https://www.ruststudio.org/rust-gui-frameworks)
- [pistack — egui vs iced vs Slint](https://www.pistack.xyz/posts/2026-08-25-rust-gui-frameworks-egui-iced-slint-comparison/)
- [tiny-skia](https://github.com/linebender/tiny-skia)
- [kurbo](https://github.com/linebender/kurbo)
- [usvg](https://docs.rs/crate/usvg/latest)

---

# Part 3 — Owner's inspiration list (2026-11-20)
The owner asked for these inspirations: seed of life, fractals, shaders, algorithms, sine waves, kaleidoscopes, multi-layer, and edge-lit LED.

## 11. Additional pattern sources
| Source | Construction | Layer mapping [D] |
|---|---|---|
| **Seed / Flower / Fruit of Life, Metatron's cube** | equal-radius circles on a triangular lattice. Seed = 1 + 6 circles, centres on the central circle's rim. Flower = 19 circles, radius = lattice spacing. Metatron = 13 Fruit-of-Life centres, all 78 pair lines [S] | circle arcs → line graph (arrangement of circles); layers = generations (7 → 19 → 37 circles), or lens "petals" solid on alternate layers |
| **Fractals** | Sierpinski carpet/triangle, Koch, Apollonian gasket, Hilbert/Gosper curves (laser puzzle precedent), dragon curves are hard to make cuttable [S]. 5-iteration Sierpinski SVGs get "irresponsibly" complex [S] | **iteration depth per layer** (coarse back → fine front) is the natural fractal layering; depth is capped by min feature (auto-limit iterations so the smallest feature ≥ w_e) |
| **Shader-style (SDF)** | signed distance fields with min/max/smooth-min CSG, domain repetition, polar folds; contours → paths via marching squares (pen-plotter precedent); SDFs struggle with sharp corners [S] | **iso-level per layer**: layer i = {sdf ≤ t_i}, so offsets of the same field give perfectly nested layers. A tiny expression language turns "shader" ideas into cut stacks |
| **Kaleidoscope** | wallpaper groups: p4m (90° rotation + 4 mirror directions, three-mirror kaleidoscope), p6m (60° + mirrors); rosette groups Dₙ for round pieces; sample a motif in a fundamental domain and reflect [S]; Dunham fills the fundamental region with shrinking random motifs, which reads as fractal-like [S] | universal **symmetry wrapper** around any motif generator: design in the fundamental wedge, replicate under Dₙ / p4m / p6m |
| **Sine waves / moiré / Lissajous** | sinusoidal line families; moiré needs two near-identical patterns displaced, rotated or at a different pitch [S]; layered perforated metal makes op-art interference [S] | **spaced stack = physical moiré**: pitch or rotation offset between layers makes bands that shift as the viewer moves; Lissajous/harmonograph curves as bands |
| **"Algorithms"** (general) | Poisson disc, Lloyd, space-filling curves, L-systems, reaction-diffusion, circle packing, flow fields | see §8 table; flow fields need streamline spacing ≥ w_e + g_e |

## 12. Edge-lit LED and hybrid wood + acrylic
- **Principle:** light travels inside clear acrylic by total internal reflection and escapes where the surface is roughened. **Engrave, don't cut**: "barely ablate" [S]. One example engraves about 1.5 mm deep [S]. Reports range from 0.05–0.3 mm up to half the thickness [S].
- **Brightness:**
  - Glow depends on LED count and power more than engraving depth [S].
  - Simple, solid shapes light better than fine detail [S].
  - Graduated depth (shallower near the LEDs) evens out falloff [S].
  - Light fades about 2 in (≈ 50 mm) from the LED edge [S].
  - Engraving the back face diffuses better [S].
  - Foil tape on the edges stops leakage [S].
  - Thicker sheet (6–8 mm) glows better than 3 mm, but 3 mm works [S].
- **Multi-layer:**
  - Each acrylic layer gets **its own LED row** [S].
  - Two layers lose contrast against each other, so choose line vs area engraving per layer [S].
  - An air gap between the LEDs and the first layer helps diffusion [S].
  - Stacked edge-lit seven-segment displays light one etched layer per LED row [S].
- **Hybrid wood + acrylic with WLED.** The Adafruit build uses six layers: four 1/8" plywood and **two etched acrylic**, giving two separately lit edge-glow areas. It runs on an ESP32 (Mini Sparkle Motion) with WLED and a built-in mic for audio-reactive effects [S].
  - In the Star Illusion build, the layers are each slightly rotated and resized (a transform progression!), with NeoPixels racing along the edges [S].
  - An Instructables build drives three stacked acrylic layers, each with its own LED row, as independent WLED animations [S].
- **Diode caveat (round 5):** a 450 nm blue diode **cannot cut clear acrylic** and won't reliably engrave it bare, because the beam passes through. The depth numbers above are from CO₂/Glowforge. On a diode: use supplier blanks or score-and-snap for outlines, and coat before engraving (tempera paint, dark tape or marker), then wash. Cast acrylic frosts white; extruded engraves clearer [review/D, to verify with the M0 coupon].
- **App implications [D]:**
  1. A new construction mode, **Edge-lit stack**: acrylic layers with an engrave-fill op (colour 00), an optional cut outline, a **light-entry edge** kept straight and polished (no pattern within the edge band), a base with an LED channel (slot width = strip width + clearance), and per-layer LED-channel assignment.
  2. **Hybrid stack:** wood lace layers interleaved with acrylic glow layers; the wood rims hide the LED base.
  3. **Falloff-aware engraving:** warn when engraved art is more than about 60 mm from the light edge (configurable), offer a graduated engrave density, and avoid fine detail on glow layers.
  4. **WLED export:** a segment map (layer → LED range) as a WLED preset JSON, so each layer is a WLED segment. This ties into the owner's existing WLED effects studio.

### Part 3 sources
- [Seed of Life — madegooddesigns](https://madegooddesigns.com/tools/seed-of-life/)
- [Flower of Life — MathWorld](https://mathworld.wolfram.com/FlowerofLife.html)
- [Satyori — Seed of Life](https://satyori.com/sacred-geometry/seed-of-life/)
- [Glowforge — starting with fractals](https://community.glowforge.com/t/starting-with-fractals/15404)
- [Glowforge — multilayer fractal beach](https://community.glowforge.com/t/multilayer-fractal-beach/97269)
- [trmm — fractal puzzle](https://trmm.net/Fractal_Puzzle/)
- [Glowforge — laser fractal puzzle](https://community.glowforge.com/t/laser-fractal-puzzle/1152?page=3)
- [Inigo Quilez — raymarching distance fields](https://iquilezles.org/articles/raymarchingdf)
- [incoherency — SDFs for CAD](https://incoherency.co.uk/blog/stories/sdf-thoughts.html)
- [OPENRNDR — pen plotting with marching squares](https://openrndr.discourse.group/t/openrndr-pen-plotting-tricks-axidraw-etc/208/15)
- [GI 2026 — distance fields and sharp corners](https://cs.uwaterloo.ca/~dvogel/gi2026/papers/1009a.pdf)
- [Planar symmetry groups](https://math.hws.edu/eck/js/symmetry/symmetry-info.html)
- [Artlandia — p4m](https://artlandia.com/wonderland/glossary/WallpaperGroupP4M.html)
- [Dunham — Bridges 2016](https://www.d.umn.edu/~ddunham/bridges16.pdf)
- [wallpaper (Haskell) recipes](https://hackage.haskell.org/package/wallpaper/docs/Recipes-Wallpaper.html)
- [Moiré pattern](https://wikipedia.com/wiki/Moire)
- [Boing Boing — moiré sculpture](https://boingboing.net/2017/04/14/cool-sculpture-creates-moire-p.html)
- [Instructables — Yet Another Edge-Lit LED Sign](https://www.instructables.com/Yet-Another-Edge-Lit-LED-Sign/)
- [snijlab — edge-lit acrylic](https://snijlab.nl/en/blogs/news-en/edge-lit-acrylic-panel-laser-cutting)
- [Glowforge — edge-lit quick tips](https://community.glowforge.com/t/some-quick-tips-on-edge-lit-engraved-acrylic-projects/98349)
- [Glowforge — acrylic doesn't glow to top](https://community.glowforge.com/t/led-acrylic-doesnt-lit-glow-all-the-way-to-the-top/50514)
- [Sawmill Creek — edge-lit questions](https://sawmillcreek.org/threads/edge-lit-display-sign-questions.272391/)
- [all3dp — laser-engraved LED acrylic sign](https://all3dp.com/2/laser-engraved-acrylic-sign/)
- [Instructables — multi-layered edge-lit acrylic with colour-changing animations](https://www.instructables.com/Multi-Layered-Edge-Lit-Acrylic-Sign-With-Color-Cha)
- [Adafruit — layered LED art panel (wood + acrylic) with WLED](https://learn.adafruit.com/laser-cut-layered-led-art-panel-wood-acrylic-with-wled/overview)
- [Adafruit — Star Illusion with WLED](https://learn.adafruit.com/star-illusion-laser-cut-audio-reactive-light-with-wled/overview)
- [Hackster — edge-lit seven-segment display](https://www.hackster.io/news/this-transparent-edge-lit-seven-segment-display-is-clearly-a-great-build-738c48154faf)

---

# Part 4 — Machine, stock and LED hardware profiles (2026-11-20, owner request)
The owner usually cuts **12"×12" sheets of 3 mm ply on a diode**, but everything must be adjustable: all common laser types and sizes, all sheet sizes, the common BTF-Lighting strips, and BTF 16×16 panels for pure backlight. They don't own a CO₂ laser, but want CO₂ options.

## 13. Laser types (which can do what)
| Type | Wavelength | Cuts 3 mm ply? | Cuts clear acrylic? | Notes |
|---|---|---|---|---|
| **Blue diode** (5–40 W optical) | 450 nm | yes; passes depend on power | **no** (beam passes through); coated engrave only | the owner's class [S] |
| **CO₂ glass tube** (40–150 W) | 10.6 µm | yes, 1 pass at ≥ 40–50 W | **yes**, flame-polished edge | standard for wood and acrylic [S] |
| **CO₂ RF** (Epilog / Trotec / ULS-class) | 10.6 µm | yes | yes | *Round 7 correction: Glowforge uses glass tubes, not RF, and its cut area is ≈ 279 mm deep* |
| **Fiber / galvo** (1064 nm) | 1064 nm | **no**: plywood doesn't absorb 1.06 µm well; marking only [S] | no | **not supported for cutting** |
| **IR diode module** (≈ 2 W, 1064 nm) | 1064 nm | no | no | metal/plastic marking; not supported |
| **Hybrid** (diode + fiber, e.g. F1 Ultra 20 W + 20 W, 220×220 field) | both | the diode part only, small field [S] | no | |

**Diode power vs 3 mm plywood** (hobby sources; wide spread; starting points only) [S]:

| Power | Passes | Speed |
|---|---|---|
| 5 W | 3–4 (up to 6) | ≈ 3 mm/s |
| 10 W | 2–3 | ≈ 5 mm/s |
| 20 W | 2 (1–2 often) | 5–8 mm/s |
| 40 W | 1–2 | 10–13 mm/s |

Glue type, core quality, air assist and focus change results. A 10 W user couldn't cut 5 mm ply [S].

**CO₂:** 3 mm Baltic birch cuts in 1 pass at around 30–35 mm/s, 30–60% power, on 60–80 W machines (community data) [S]. Real-world maximum thickness is about half the lab claims [S].

## 14. Common machine beds (work area)
| Class | Examples | Work area |
|---|---|---|
| Open-frame diode | Ortur LM3, Atomstack A20 Pro, xTool D1-class | **400×400** [S] (some 430×400, 410×400) |
| Large diode | Sculpfun S30 Pro Max-class | 600×600 [S] |
| Enclosed diode | xTool S1 20/40 W | 498×319 [S] |
| Small diode | Glowforge Aura 6 W | 12"×12" (305×305) [S] |
| Desktop **glass** CO₂, cloud software | Glowforge Pro 45 W | ≈ 495×279 (11"×19.5") [S]; the cut area is smaller than a 12" sheet |
| Desktop CO₂ | xTool P2S 55 W | 600×305 [S] |
| Entry CO₂ | K40-class 40 W | ≈ 300×200 [D, common knowledge, V] |
| Mid CO₂ | OMTech 50 W Turbo-535 | 500×300 [S] |
| | 60 W Turbo-646 | 600×400 [S] |
| | 60 W Turbo-756 | 700×500 [S] |
| Large CO₂ | OMTech 80–150 W | up to 51"×35" (≈ 1300×900) [S] |
| Fiber hybrid | F1 Ultra | 220×220 (conveyor 220×500) [S] |

## 15. Sheet stock
| Sheet | Actual size | Notes |
|---|---|---|
| **12"×12" nominal** (owner default) | **11.75"×11.75" (298.5 mm)**, ±1/8" [S] | |
| 12"×20" nominal ("Glowforge size") | 11.75"×19.25" [S]; sometimes 11"×20" | |
| Metric laser ply | 600×400, 600×300, 400×400, 300×200 [S] | |
| 3 mm Baltic birch (B/BB) | thickness varies | warp and size inconsistency reported, so **measure** [S] |

→ The stock size **must** be editable and separate from the bed. The default stock is 298.5×298.5 mm (12" nominal).

## 16. BTF-Lighting addressable LEDs (manufacturer and retail data; conflicts flagged)
### Strips
| Strip | V | LEDs/m (pitch) | PCB width | Max W/m | Cut unit | Notes |
|---|---|---|---|---|---|---|
| **WS2812B** | 5 | 30 (33.3 mm) | 10 mm | 6 | every LED | BTF page [S] |
| | | **60 (16.7)** | 10 mm (IP30/65), 12 mm (IP67) | 11 | every LED | [S] |
| | | 74 (13.5) | 12 mm | — | every LED | [S] |
| | | 96 (10.4) | 12 mm | 17 | every LED | [S] |
| | | 100 (10.0) | 10 mm | 18 | every LED | [S] |
| | | **144 (6.9)** | 12 mm per BTF (some listings say 10 mm) | 25 | every LED | black PCB only [S], width conflict [V] |
| WS2812B ECO | 5 | same densities | same | same | | alloy bond wire *inside the LED package* (not gold); *round 7 correction: not thinner rails, no extra voltage drop* |
| **SK6812 RGBW** | 5/12 | 30, 60 (10 mm), 144 (12 mm) | | 12 (12 V, 60/m) | every LED | true white channel, good for edge-lit whites [S] |
| **WS2815** | 12 | 30, 60, 100, 144 | 10 mm (IP30/65), 12 mm (IP67) | — | every LED | dual data line (backup), GRB order [S] |
| **FCOB WS2812B** | 5 | 180 | — | 9 | | continuous line light (no dots) [S] |
| **FCOB WS2811** | 12/24 | 630 / 720 / 864 | 10 / 12 mm | 12 V: 9–10 W/m | 41.5–82.5 mm segments (pixel = segment; sources conflict) | dot-free light, coarse addressing [S] |
| 2020 narrow WS2812B (third-party, not confirmed as BTF) | 5 | 60 / 160 | **5 mm** | — | every LED | [S], **[V] BTF availability** |
| SK6812 4020 **side-emitting** (third-party) | 5 | 60 / 90 / 144 | 5 mm | ≈ 9 W/m at 90/m | every LED | made for edge lighting [S], [V] |

Rules of thumb:
- About **60 mA (0.3 W) per RGB pixel at full white** (from 0.3 W/px on panels [S], and 18 W/m ÷ 60 ≈ 0.3 W) [D]. *Round 7 correction: use per-chip figures. WS2812B ≈ 55 mA (WLED ABL and the studio's `power_plan` default), WS2815 12 V ≈ 12–15 mA, SK6812 RGBW ≈ 80 mA with all four channels. Real draw on panels sags below nameplate because of thin FPCB traces.*
- Plan power with WLED ABL (auto brightness limiter).

### Panels (BTF WS2812B flexible matrices)
| Panel | Pixels | Size | Pitch | Max power |
|---|---|---|---|---|
| **16×16** | 256 | **≈ 160×160 mm** (some listings 16–17 cm) [S] | **10 mm** [S] | 0.3 W/px → **≈ 77 W, ≈ 15 A at 5 V** at full white [S/D] |
| 8×32 | 256 | ≈ 80×320 mm | 10 mm | ≈ 77 W |
| 8×8 | 64 | ≈ 80×80 mm | 10 mm | ≈ 19 W |

**Diffusion:**
- For the 16×16 panel (10 mm raster), one diffuser sheet ≈ 10 mm away gives medium results; **two layers (one close, one ≈ 8 mm further) work best** [S]. *Round 7 review: a sheet only 2–3 mm off the LEDs does little at 10 mm pitch. Plan default is opal at ≈ 15–20 mm plus an optional second sheet, calibrated with a diffuser coupon.*
- Rule of thumb: diffuser distance ≥ LED pitch [S].
- A thicker diffuser blurs more and dims [S].
- Target: no visible points, but no colour bleed into neighbouring cells [S].

**WLED 2D:**
- Panels must be identical.
- Set horizontal × vertical panel counts (4 × 16×16 = 2×2 → 32×32), first-LED corner, serpentine, and orientation.
- `ledmap.json` (with width/height) handles irregular wiring.
- Chained panels act as one matrix [S].

**Fit vs the owner's stock:**
- A 2×2 panel tile is **320 mm**, larger than a 298.5 mm sheet. A 12" piece can't be fully backed by a 2×2 grid of art-sized area unless the frame/box is bigger than the art (rim overhang), or 1×1 / 1×2 / 8×32 combinations are used [D].
- The app must compute the panel tile vs art window and flag uncovered or overhanging areas.

### Part 4 sources
- [BTF WS2812B 5V strip](https://www.btf-lighting.com/products/ws2812b-rgb-addressable-led-strip-dc5v)
- [BTF WS2812B 5V collection](https://www.btf-lighting.com/collections/ws2812b-5v)
- [BTF FCOB WS2812B](https://www.btf-lighting.com/products/fcob-ws2812b-rgb-addressable-led-strip-180pixels)
- [BTF FCOB collection](https://www.btf-lighting.com/collections/fcob-led-strip)
- [BTF FCOB WS2811 864](https://www.btf-lighting.com/en-intl/products/ws2811-rgb-fcob-high-density-864led-strip)
- [BTF FCOB WS2811 630/720](https://www.btf-lighting.com/en-intl/products/fcob-ws2811-rgb-addressable-led-strip-630-720leds)
- [BTF 12V SK6812 30/m](https://www.btf-lighting.com/products/12v-sk6812-30leds-individually-addressable-rgbw-strip)
- [BTF 12V SK6812 60/m](https://www.btf-lighting.com/products/12v-sk6812-60leds-individually-addressable-rgbw-strip)
- [BTF WS2815](https://www.btf-lighting.com/en-intl/products/ws2815-rgb-addressable-led-strip-dc12v)
- [BTF SK6812 manual](https://device.report/manual/19632541)
- [BTF WS2812B ECO manual](https://manuals.plus/asin/B088B9QWHT)
- [BTF WS2812B 60/m (Amazon DE)](https://www.amazon.de/BTF-LIGHTING-WS2812B-300LEDs-Streifen-NichtWasserdicht/dp/B01CDTEJBG)
- [BTF 16×16 panel (Amazon)](https://www.amazon.com/BTF-LIGHTING-Individual-Addressable-Flexible-Controllers/dp/B088BTYJH6)
- [16×16 panel specs (sharvi)](https://sharvielectronics.com/product/ws2812b-addressable-flexible-led-matrix-panel-16x16-cm/)
- [16×16 panel (ledlightinghut)](https://www.ledlightinghut.com/16x16-ws2812b-digital-flexible-led-panel.html)
- [BTF panels (Alibaba)](https://www.alibaba.com/product-detail/BTF-Lighting-WS2812B-RGB-Dream-Color_62321393383.html)
- [Diffuser for 16×16 matrix (Printables)](https://prusaprinters.org/prints/86013-diffusor-and-cover-for-16x16-ws2812b-led-matrix)
- [Hackaday — diffusers](https://hackaday.com/2017/04/25/ask-hackaday-what-about-the-diffusers)
- [Adafruit — LED diffusion tips](https://learn.adafruit.com/make-it-glow-neopixel-and-led-diffusion-tips-tricks.md?view=all)
- [Waveform — diffuser distance](https://waveformlighting.com/knowledgebase/led-strip-lights/led-light-panel-for-pbr-material-scanner)
- [LED matrix materials guide](https://marian42.github.io/article/ledmatrix-tutorial/)
- [WLED 2D support](https://mm.kno.wled.ge/WLEDSR/2D-Support/)
- [WLED 2D LED preferences](https://mm.kno.wled.ge/WLEDSR/LED-Preferences/)
- [WLED forum — two chained 16×16](https://wled.discourse.group/t/two-chained-16x16-panels-configuration/5102)
- [WLED docs — 2D and mixed setups](https://deepwiki.com/wled/WLED-Docs/7.2-2d-and-mixed-setups)
- [Superlighting — SK6812 4020 side-emitting](https://www.superlightingled.com/sk6812-4020-side-view-led-strip-c-5_120_711.html)
- [FS-4020 spec sheet](https://cdn.shopify.com/s/files/1/0621/7816/4960/files/FS-4020-RGB-90-5-NS-Spec_Sheet.pdf)
- [Ultra-narrow 2020 strip (third-party)](https://www.ayzeze.co.nl/en/products/667bbcdd13e00a018948c9d4)
- [ZapCraft — 3 mm ply 10 W vs 20 W](https://zapcraft.net/3mm-plywood-laser-cutting-settings-chart-10w-vs-20w-diode/)
- [CNCSourced — laser cutting plywood](https://www.cncsourced.com/guides/laser-cutting-plywood/)
- [Laser Tinkerer — diode settings](https://lasertinkerer.com/settings/)
- [Bonny Creations — 3 mm basswood ply](https://www.bonnycreations.com/settings/materials/3mm-basswood-plywood)
- [Bonny Creations — OMTech 60 W](https://www.bonnycreations.com/settings/machines/omtech-60w-co2)
- [Bonny Creations — OMTech 80 W](https://www.bonnycreations.com/settings/machines/omtech-80w-co2)
- [OMTech CO₂ machines](https://omtech.com/collections/co2-laser-machines)
- [OMTech Turbo series](https://omtech.uk/collections/turbo-series)
- [Atomm — best laser engravers 2026](https://www.atomm.com/blog/2436-best-laser-engraver)
- [Atomm — best engraving machines 2026](https://www.atomm.com/blog/2453-best-engraving-machine)
- [Trotec — fiber laser](https://troteclaser.com/en-gb/resources/laser-wiki/fiber-laser)
- [ULS — plywood](https://www.ulsinc.com/materials/plywood)
- [fslaser — applications](https://fslaser.com/Applications)
- [Baltic birch 12×12 / 12×20 actual sizes (Etsy)](https://www.etsy.com/listing/1800370636)
- [Woodworkers Source 12×20 pack](https://www.woodworkerssource.com/plywood/laser-engraver-18-baltic-birch-12x20-glowforge-pack.html)
- [Kitronik laser plywood](https://kitronik.co.uk/collections/plywood/Birch-Laser-Plywood)
- [Core Electronics 600×300 birch](https://core-electronics.com.au/birch-laserply-600-x-300mm-3mm.html.plain.md)

---

# Part 5 — 3D preview and 3D-printing integration (Bambu Lab X2D) (2026-11-20)

## 17. Owner's printer: Bambu Lab X2D
| Spec | Value |
|---|---|
| Released | April 2026; X-series flagship, 2nd generation [S] |
| Build volume | **256×256×260 mm**; **235.5×256×256 with both nozzles** [S] |
| Nozzles | **dual** with mechanical switching: main direct drive + auxiliary Bowden; 0.2/0.4/0.6/0.8 mm; 300 °C [S] |
| Chamber / bed | **active chamber up to 65 °C**; bed 120 °C, so ASA, PETG and engineering materials are viable [S] |
| Speed | 1000 mm/s, 20 000 mm/s², 40 mm³/s flow; optional Vision Encoder for 50 µm-class accuracy [S] |
| Multi-colour | AMS 2 Pro: 4 per unit, up to 25 with several units; "more than two filaments run through the auxiliary nozzle" [S, **V**: the filament-to-nozzle mapping must be checked in the M4 spike] |
| Limits | **no TPU** on the auxiliary nozzle or through AMS 2 Pro [S]; Bowden auxiliary is a noted drawback [S] |
| Laser | **none**: laser modules (10 W / 40 W, 310×270 / 310×250 area) are H2D/H2C-only [S] |
| Price | $649 base / $899 Combo (US) [S] |

**Key constraint [D]:** the 256 mm bed is **smaller than a 12" sheet (≈ 298.5 mm)** and smaller than a 260 mm piece plus any frame. So printed frames, jigs and full-size printed layers for the owner's default piece **must be split** into segments with joints, or limited to pieces ≤ about 230 mm (spaced frames) / 250 mm (flat parts).

## 18. Bambu Studio file workflow
- A **3MF project** is a zip with geometry, plates, per-object and per-part settings, filament slots and colours [S]:
  - `Metadata/model_settings.config`: plates and per-object/per-part extruder assignment (0 = default)
  - `project_settings.config`: filaments
  - up to 36 plates per project [S]
- **Undocumented.** Generators reverse-engineer it from Bambu Studio's source and verify by slicing with the Bambu Studio CLI [S]. A proven pattern: start from a **template project saved by Bambu Studio** for the target printer, then override per object and per plate [S].
- **"Open as project" vs "import geometry only":** generic 3MF/STL always imports as geometry; project features need a correct Bambu 3MF [S].
- **CLI:** `--slice` with embedded or loaded settings, exporting a G-code 3MF (`Metadata/plate_N.gcode`) [S]. Only Bambu-made 3MFs with embedded presets reliably slice [S]; some printer/CLI combinations have bugs [S]. Good for optional time/filament estimates, not a core dependency [D].

## 19. Printing for layered laser art
- **Spacers and boxes:** laser-cut shadow-box templates already pair with 3D-printed spacer STLs [S].
- **Diffusers:**
  - a few thin white layers (e.g. 3 × 0.2 mm) then black, for diffuse-then-block [S]
  - **1 wall, no solid perimeter**, more diffusion with infill than vase mode [S]
  - thinner diffuses less but transmits more; test 2 layers at 0.2 mm and go thicker if hotspots show [S]
  - printing cooler, faster and with more fan gives a more opaque, more diffusing part [S]
- **Material near LEDs:** **PLA LED channels deform from heat; PETG works** [S]. Translucent PETG shifts colour the least; natural PLA shifts colour temperature; cold-white PLA blocks too much light [S]. White filament suits RGB [S].
- **Fit to plywood:** FDM sliding clearance ≈ 0.15–0.25 mm per side (PLA), 0.2–0.3 (PETG); press-fit advice conflicts [S]. **Print a fit coupon** against the *measured* ply thickness [S].
- **Multi-colour relief (HueForge-style):** colour changes at set layer heights through AMS; 100% infill, 0.08 mm layers typical; Z scale fixed for colour fidelity; purge waste on single-nozzle colour swaps [S]. The dual nozzle reduces purges for 2-material parts [D].

## 20. Rust 3D stack (crates.io, checked 2026-11-20)
| Need | Crate | Version | Licence | Notes |
|---|---|---|---|---|
| 3MF write | **threemf** | 0.8.1 | 0BSD | core 3MF; Bambu metadata added by us [D] |
| | lib3mf (pure Rust) | 0.1.7 | MIT | alternative |
| STL | stl_io | 0.11.0 | MIT | |
| Triangulation | **i_triangle** | 0.51.0 | MIT/Apache | already chosen for the 2D preview |
| 3D booleans (optional) | **manifold3d** | 0.4.2 | Apache/MIT | bindings to the Manifold library (C++), robust mesh CSG |
| | manifold-rs | 0.7.0 | MIT/Apache | |
| | csgrs | 0.20.1 | MIT | |
| Rendering | three-d | 0.19.0 | MIT | OpenGL/glow based |
| | **wgpu** via egui_wgpu | | MIT/Apache | as planned for the 2D canvas |
| | viewport-lib | | **GPL-3.0** (avoid) | has bloom/shadows [S] |
| | scena | | | has bloom/emissive/shadows [S] |
| Maths | glam | 0.34.3 | MIT/Apache | |
| glTF export | gltf / gltf-json | | MIT/Apache [V] | for AR/sharing mock-ups |

### Part 5 sources
- [Tom's Hardware — X2D review](https://www.tomshardware.com/3d-printing/bambu-lab-x2d-review)
- [TechRadar — X2D review](https://www.techradar.com/pro/bambu-lab-x2d-3d-printer-review)
- [How-To Geek — X2D review](https://www.howtogeek.com/bambu-lab-x2d-review/)
- [Bambu store — X2D](https://us.store.bambulab.com/products/x2d)
- [bambuhub — X2D specs](https://bambuhub.net/printers/x2d)
- [Notebookcheck — X2D Combo review](https://www.notebookcheck.net/Bambu-Lab-X2D-Combo-review-Dual-nozzle-3D-printer-tested.1311491.0.html)
- [Bambu blog — X2D launch](https://blog.bambulab.com/xcellence-made-simple-bambu-lab-presents-the-x2d/)
- [Hackster — X2D release](https://www.hackster.io/news/bambu-catches-us-off-guard-with-surprise-x2d-release-8bcf1522d453)
- [3D Printing Industry — X2D](https://3dprintingindustry.com/news/bambu-lab-launches-x2d-dual-nozzle-3d-printer-targeting-reduced-post-processing-and-material-waste-251005/)
- [Bambu buying guide (laser modules)](https://bambulab.com/cs/support/buying-guide)
- [Bambu store — laser module](https://us.store.bambulab.com/products/laser-module)
- [Bambu blog — H2D launch](https://blog.bambulab.com/bambu-lab-launches-h2d-to-rethink-personal-manufacturing)
- [Bambu wiki — project-based workflow](https://wiki.bambulab.com/en/software/bambu-studio/project-based-workflow)
- [Printago — 3MF structure](https://printago.io/blog/3mf-file-format)
- [x3dstudios — multi-colour setup](https://x3dstudios.com/blog/prepare-multi-color-print-bambu-studio)
- [n3dmelbourne — 3MF import errors](https://www.n3dmelbourne.com/guides/3mf-import-errors)
- [m-esm/bambu-3mf-export](https://github.com/m-esm/bambu-3mf-export)
- [Valpatel cad-agent PR #216](https://github.com/Valpatel/cad-agent/pull/216)
- [Bambu Studio CLI wiki](https://github.com/bambulab/BambuStudio/wiki/Command-Line-Usage)
- [Printago — Bambu Studio CLI reference](https://printago.io/blog/bambu-studio-cli-reference)
- [Bambu forum — CLI cannot apply external presets](https://forum.bambulab.com/t/cli-cannot-apply-external-presets/197842)
- [BambuStudio issue 9636](https://github.com/bambulab/BambuStudio/issues/9636)
- [MakerWorld — light diffuser box](https://makerworld.com/en/models/65433-light-stand-diffuser-box)
- [Printables — pixel art matrix diffuser](https://printables.com/model/600039-pixel-art-matrix-display)
- [Etsy — 3D printed light boxes](https://www.etsy.com/market/3d_printing_light_boxes)
- [Bambu forum — LED diffuser in transparent PC](https://forum.bambulab.com/t/led-diffuser-using-transparent-pc/185469)
- [MakerWorld — photography LED diffuser](https://makerworld.com/en/models/1965637)
- [Sovol — FDM tolerances](https://www.sovol3d.com/blogs/news/fdm-3d-printing-tolerances-clearances-how-to-design-parts-that-fit)
- [Snapmaker — tolerances](https://www.snapmaker.com/blog/3d-printing-tolerances)
- [MakerWorld — tolerance and fit test](https://makerworld.com/en/models/2820462-tolerance-fit-test)
- [Snapmaker — HueForge relief](https://www.snapmaker.com/blog/how-to-turn-a-2d-image-into-a-multi-color-3d-printed-relief-with-hueforge/)
- [Tom's Hardware — HueForge](https://www.tomshardware.com/how-to/hugeforge-paint-with-3d-printer)
- [threemf](https://docs.rs/crate/threemf/0.8.0/source/README.md)
- [lib3mf](https://docs.rs/crate/lib3mf/0.1.6/source/src/lib.rs)
- [viewport-lib](https://docs.rs/viewport-lib/0.11.0/src/viewport_lib/renderer/mod.rs.html)
- [scena](https://docs.rs/crate/scena/1.7.2)
- [kiss3d egui renderer](https://docs.rs/crate/kiss3d/0.42.0/source/src/renderer/egui_renderer.rs)

---

# Part 6 — Multi-material bonding and the Bambu filament catalogue (2026-11-20)

## 21. PLA ↔ PETG (and other pairs) don't bond well
- Forum consensus: PETG and PLA give "very little adhesion (if any)" between them [S].
- One explanation: PLA wets PETG, so PLA printed *onto* PETG holds somewhat, but PETG doesn't stick to PLA [S, anecdotal].
- That poor bond is exactly why PETG is used as a **support-interface material for PLA** (and vice versa): it peels off cleanly [S].
- **Bambu Studio "beam interlocking"** adds interleaved beams between materials so dissimilar materials hold mechanically. Settings: beam width, direction, layers, depth, boundary avoidance. Fewer beam layers are stronger but defect-prone, and Bambu advises choosing materials that bond easily in the first place [S]. PrusaSlicer has a similar feature aimed at pairs like PLA/PETG/flex [S]. **Its effectiveness for PLA/PETG is unconfirmed** [V].
- Results vary by formulation [S].
- **Implication [D]:** parts that need both PLA (structure) and PETG (near LEDs) should default to **separate parts joined mechanically** (clips, press-fit inserts, slides, screws/inserts, magnets). Alternatives: one material in two colours, or interlocking as an opt-in to test first.

## 22. Bambu filament catalogue (from Bambu's own data)
- **Source:** Bambu Studio ships Bambu's official colour database, `resources/profiles/BBL/filament/filaments_color_codes.json` (also in the public BambuStudio GitHub repo).
- **Retrieval:** read from the repo on 2026-11-20. Bambu's website and store CDN were blocked from this environment. The file holds **342 colour entries across 48 filament types**:
  - **Fields:** `fila_type` (product line), `fila_id` (e.g. GFA00 = PLA Basic, GFA01 = PLA Matte, GFG00 = PETG Basic, GFG01 = PETG Translucent, GFG02 = PETG HF, GFG03 = PETG Matte, GFB01 = ASA, GFS05 = Support for PLA/PETG), `color_code` (e.g. K0 black, W1 jade white), `fila_color_code`, `fila_color` (RGBA hex; an alpha of 80 means translucent, 00 means clear), `fila_color_type` (single colour / gradient / multi-colour), `fila_color_name` (12 languages).
  - **Lines with most colours:** PLA Basic 38, PLA Matte 25, PLA Silk 18, PETG Basic 17, PETG Matte 17, ABS 16, PETG HF 14, PLA Silk+ 13, PLA Lite 13, PLA Tough 10, PLA Translucent 10, PETG Translucent 9, ASA 6; plus TPU, CF/GF, PA, PC and support grades.
  - **Licence note:** BambuStudio is AGPL-3.0, so LL Studio (MIT/Apache) **does not bundle this file**. It reads it from the user's own Bambu Studio installation (or an explicit user-triggered download) at runtime, and ships only a tiny hand-entered seed.

**Black, white, grey and clear entries relevant to the owner** (hex from the file):

| Line (fila_id) | Colour (code) | Hex |
|---|---|---|
| PLA Basic (GFA00) | **Black (K0)** | #000000 |
| | **Jade White (W1)** | #FFFFFF |
| | Light Gray (D2) | #D1D3D5 |
| | Gray (D0) | #8E9089 |
| | Dark Gray (D3) | #545454 |
| PLA Matte (GFA01) | Ivory White (W2) | #FFFFFF |
| | Bone White (W3) | #CBC6B8 |
| | Ash Gray (D3) | #9B9EA0 |
| | Nardo Gray (D0) | #757575 |
| PETG Basic (GFG00) | Black (K00) | #000000 |
| | White (W00) | #FFFFFF |
| | Gray (D00) | #7F7E83 |
| PETG HF (GFG02) | Black (K0) | #000000 |
| | White (W0) | #FFFFFF |
| | Gray (D0) | #ADB1B2 |
| | Dark Gray (D1) | #515151 |
| PETG Matte (GFG03) | Black / White / Gray | #000000 / #FFFFFF / #7F7E83 |
| PETG Translucent (GFG01) | **Clear (C0)** | #00000000 |
| | Translucent Gray (D0) | #8E8E8E80 |
| | + orange, light blue, olive, teal, brown, purple, pink | |
| ASA (GFB01) | Black / White / Gray | #000000 / #FFFAF2 / #8A949E |
| Support for PLA/PETG (GFS05) | Nature (C0) / Black (K0) | |

One source says PETG HF has been discontinued in favour of PETG Basic [S]. The catalogue still lists both, so the app treats lines as data, not hard-coded choices.

### Part 6 sources
- [Bambu wiki — beam interlocking](https://wiki.bambulab.com/en/software/bambu-studio/beam-interlocking)
- [Bambu forum — layer adhesion with different materials](https://forum.bambulab.com/t/when-big-layer-adhesion-issue-using-different-material/69440)
- [Bambu forum — H2D PETG doesn't adhere to PLA support](https://forum.bambulab.com/t/h2d-petg-does-not-adhere-to-pla-support/231715)
- [Mixing PLA with PETG: PrusaSlicer interlocking](https://groups.google.com/g/3d-printing-tips--tricks/c/0BARVHdQJA8)
- [Core Electronics — PLA/PETG supports](https://core-electronics.com.au/guides/3d-printing/how-to-get-cleaner-3d-print-supports-with-pla-and-petg/)
- [MakerWorld — multi-material interface test](https://makerworld.com/models/464717)
- [BambuStudio — filaments_color_codes.json](https://raw.githubusercontent.com/bambulab/BambuStudio/master/resources/profiles/BBL/filament/filaments_color_codes.json)
- [SimplyPrint — Bambu filament lines](https://simplyprint.io/filaments/bambu-lab)
- [makerparts3d — Bambu filament guide 2026](https://makerparts3d.com/blogs/resources/bambu-lab-filament-guide)
- [Bambu PLA Basic hex table (PDF)](https://store.bblcdn.com/s7/default/1084369ef84345bbaa5d704a492954e0/Bambu_PLA_Basic_Hex_Code.pdf)

---

# Part 7 — Types of laser-cut art and mathematically generated patterns (2026-11-20)

## 23. Kinds of laser-cut art, and how LL Studio could make each
| Art form | What it is | LL Studio fit [D] |
|---|---|---|
| **Layered shadow box / relief** | stacked sheets for depth [S] | **core** (spaced / glued) |
| **Topographic / stacked relief** | contour layers glued | planned (field sources, M8) |
| **Edge-lit / backlit** | engraved acrylic / lit lace | planned (M5) |
| **Single-layer lace / filigree / stencils** | one sheet of connected lace: window hangings, ornaments, coasters, jewellery | **trivial: N = 1** of the existing engine. Expose it as a mode |
| **Inlay / marquetry** | one material fitted into a recess or cut-out of another [S] | **new mode**: emit each pattern as positive + negative parts with **kerf-compensated fit** (two-species tilings: Truchet, Islamic, Penrose, Escher) |
| **Living hinges / kerf bending** | repeated cuts make rigid sheet bend: straight, wave, cross (two-axis) patterns [S] | **new mode "flexure panel"**: lamp shades, cylinders, wrapped boxes; patterns: straight/wave/cross, **auxetic rotating squares** and **re-entrant** cells [S] |
| **Kirigami / pop-up** | cut (+fold) sheets that deform into 3D [S] | later; fold lines = score op |
| **Sliceform / egg-crate** | interlocking slotted ribs; no glue; slot width must match material [S] | **new mode**: from **parametric surfaces** (hyperbolic paraboloid, saddle, torus, sphere) or 3D SDFs; tools like Lamina check assemblability [S] |
| **Stacked-slice sculpture** | 3D model sliced into glued contours [S] | extension of the SDF mode: **3D SDF → slices** |
| **Lamps / lanterns, shadow projection** | patterns cast shadows on surrounding surfaces [S]; Voronoi and leaf/branch lamps; the Hyphae lamp grows veins by space colonization [S] | panels or flexure cylinders with any family; preview could project shadows (later) |
| **Puzzles and tile sets** | Penrose tiles in ply [S], aperiodic "hat" tiles (laser-cut files exist; non-convex tiles waste material) [S], fractal and Gosper-curve puzzles [S] | **new mode "tile set"**: separate tiles nested efficiently, with optional engraved markings |
| **Mazes / labyrinths** | marble mazes, two-level mazes (12 mm walls + 1.5 mm lids in one build) [S]; maze generators exporting SVG exist [S] | **new family** (perfect, circular "theta", Cretan/Chartres labyrinths); the layered form is walls + floor |
| **String art** | holes + thread along a mathematical path | holes cut + **threading sequence** printed on the assembly sheet (modular-multiplication circles, Maurer roses) |
| **Engraved line art** | fractal engravings take hours [S]; attractors, stippling and single-line drawings suit engraving [S] | **engrave textures** (op 00/01) rather than cuts |
| **Kinetic** | moving parts | out of scope |

## 24. Mathematical pattern catalogue (new candidates beyond Parts 2–3)
Legend:
- **Cut** = makes connected, cuttable lace
- **Engr** = engrave-only
- **Emitter** = which §3.1 emitter covers it (face = face arrangement, band, iso = iso-field, motif)

| Family | Construction | Cut? | Emitter | Layering idea | Priority |
|---|---|---|---|---|---|
| **Phyllotaxis / Fermat spiral** | point n at r = c√n, θ = n·137.508° (golden angle gives the densest packing; spiral counts are Fibonacci numbers) [S] | ✓ holes, or **Voronoi of the points = sunflower lace** | face / motif | radial windows, growth per layer, cell inset | **A** |
| **Spirals** (Archimedean, logarithmic / golden, Fermat) | r = a + bθ; r = a·e^{bθ} | ✓ as bands with spokes | band | rotation per layer, nautilus chambers | **A** |
| **Superformula / superellipse** (Gielis) | r(θ) = (\|cos(mθ/4)/a\|^n₂ + \|sin(mθ/4)/b\|^n₃)^(−1/n₁) | ✓ | motif + outline | morph parameters across layers (sweep) | **A**: also feeds the motif library and outline shapes [S] |
| **Circle packings** (Poisson-disc, Doyle spirals, Steiner / Pappus chains) | packing algorithms; inversive geometry | ✓ holes with walls | face / motif | radius sweep, nested packings | **A** |
| **Wave interference / ripples** | f = Σ sin(k\|p − sᵢ\| + φᵢ) from point sources | ✓ via iso windows | iso | threshold per layer | **A** (iso-field is ready) |
| **Chladni figures** | square-plate nodal lines: cos(nπx)cos(mπy) − cos(mπx)cos(nπy) = 0 [S] | ✓ via iso | iso | a different (n, m) mode per layer, or \|f\| thresholds | **A** |
| **Escape-time fractals** (Mandelbrot, Julia, Newton) | iteration-count field; escape images are raster, so vector output needs contouring [S] | ✓ with smoothing + min-feature cap | iso | **iteration bands = naturally nested layers** | **A/B** |
| **Op-art** (Vasarely / Riley) | grid and line families under radial bulge or wave displacement; op art as a rule system [S] | ✓ bands | band / face | displacement grows per layer, "Vega" bulge | **A** (transform/sweep operators) |
| **Hyperbolic tilings** ({p,q} in the Poincaré disk, Escher *Circle Limit*) | regular tilings; edges are circle arcs; generators exist [S]; a laser-cut coaster precedent needed diameter tuning [S] | ✓ to depth where cells ≥ min feature | face (arc arrangement, symbolic incidence) | depth rings per layer | **B** (striking) |
| **Escher isohedral tessellations** | Heesch's 28 asymmetric isohedral types without reflections; Kaplan's isohedral library (93 types) [S] | ✓ lace or tile set | face / tile set | outline progression, figure/ground alternation | **B** |
| **Aperiodic monotiles** (hat / spectre, 2023) | substitution rules [S] | ✓ lace or tile set | face | substitution level per layer | **B** (novelty) |
| **Quasicrystal multigrids** (de Bruijn pentagrid; 7/8/12-fold) | n line families → dual tiling (generalises Penrose) [D] | ✓ | face | n-fold mandalas | **B** |
| **Organic growth**: space colonization / leaf venation, DLA, differential growth | attraction-point growth of veins (Runions et al.), as in the Hyphae lamp [S]; edge-based differential growth (Floraform) [S] | ✓: **trees rooted in the rim are connected by construction** | band (tapered) | generation depth per layer | **B** |
| **Mazes / labyrinths** | DFS / Prim / Wilson spanning trees; theta (circular) mazes; Cretan / Chartres construction | ✓ | face / band | walls layer + floor layer | **B** |
| **Kolam / sona** | loops around dot grids | ✓ with corner bridges | band | dot grid on one layer, loops on the next | **B** |
| **Torus knots, weaves, chain-link** | (p, q) torus knots; over/under grids | ✓ via interlace | band | **over-strands forward** (M8 interlace) | **B** |
| **Cellular automata** (Rule 30/90, Life, cave CA) | 1D/2D rules; Rule 90 gives Sierpinski [D] | ✓ blocky, or engrave | face (grid) | generation rows per layer | **C** |
| **Maurer rose / modular multiplication** (times-table circle) | chords k → m·k mod N give cardioid/nephroid envelopes [D] | thin lines → bands or **string art** | band / string art | multiplier per layer | **C** |
| **Strange attractors** (Clifford, de Jong, Lorenz) | iterated maps; vector generators exist for plotters and lasers [S] | ✗ point clouds → **engrave**, or density → iso → cut | engrave / iso | | **C** |
| **Flow fields / streamlines** | curl-noise streamlines with spacing ≥ w_e + g_e | ✓ bands tied to rim | band | field phase per layer | **C** |
| **Stippling / TSP single-line, halftone** | image → points → one tour | ✗ engrave | engrave (photo milestone) | | **C** |
| **Fourier epicycle outlines, harmonograph** | Fourier series / damped pendulums | bands | band | | **C** |

### Part 7 sources
- [Thunder Laser — laser cutting art guide](https://www.thunderlaser.com/laser-blogs/laser-cutting-art-guide.html)
- [Sculpteo — designing laser-cut hinges](https://learn.sculpteo.com/en/how-can-i-design-a-model-with-a-hinge-for-laser-cutting)
- [youblob — living-hinge box](https://youblob.com/us/blueprints/postmodern-laser-cut-box)
- [Boundary curvature guided kirigami (PMC)](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC8792031/)
- [Continuum theory of planar kirigami (arXiv)](https://arxiv.org/pdf/2108.00336)
- [Mizzi et al. — laser-cut auxetics](https://eng.ox.ac.uk/media/9677/mizzi-ijms-2020.pdf)
- [Planar kirigami metamaterials (arXiv)](https://arxiv.org/pdf/2206.00153)
- [Buckling-induced kirigami](https://ar5iv.labs.arxiv.org/html/1702.06470)
- [Phyllotaxis packing (arXiv)](https://arxiv.org/html/1201.1432)
- [Algorithmic Botany — phyllotaxis chapter](https://algorithmicbotany.org/papers/abop/abop-ch4.pdf)
- [mill_ui — parametric generators for CNC](https://github.com/qprime/mill_ui/issues/205)
- [Aperiodic hat monotile (arXiv)](https://arxiv.org/pdf/2303.10798v1)
- [Kaplan — hat site](https://cs.uwaterloo.ca/~csk/hat/)
- [Bridges 2024 — hat/spectre tiles in materials](https://archive.bridgesmathart.org/2024/bridges2024-389.pdf)
- [Aperiodic monotile files (GitHub)](https://github.com/leathrum/aperiodic-monotile)
- [Escher tessellations by recognizable figures](https://mathstat.slu.edu/escher/index.php/Tessellations_by_Recognizable_Figures)
- [Kaplan dissertation — Escherization](https://cs.uwaterloo.ca/~csk/other/phd/kaplan_diss_escher_print.pdf)
- [Isohedral tiles and notations](https://isohedral.ca/isohedral-tiles-tilings-and-notations/)
- [Instructables — Poincaré disk coasters](https://www.instructables.com/Poincare-disk-tiling-coasters)
- [hypertiling library (arXiv)](https://arxiv.org/html/2309.10844v3)
- [hyperbolic-tiling generator (GitHub)](https://www.github.com/looeee/hyperbolic-tiling)
- [Scientific American — hyperbolic plane](https://www.scientificamerican.com/blog/roots-of-unity/everything-looks-better-in-the-hyperbolic-plane/)
- [Chladni (Wikipedia)](https://Www.wikipedia.org/wiki/Chladni)
- [Harvard — Chladni plates](https://sciencedemonstrations.fas.harvard.edu/presentations/chladni-Plates)
- [Toronto — Chladni patterns](https://www.physics.utoronto.ca/~nonlin/chladni.html)
- [Nervous System — Floraform](https://n-e-r-v-o-u-s.com/blog/?tag=growth)
- [Floraform (STARTS)](https://starts-prize.aec.at/floraform)
- [Cabbage — differential growth (arXiv)](https://arxiv.org/html/2504.18040v1)
- [Bridges 2012 — Nervous System](https://gallery.bridgesmathart.org/exhibitions/2012-joint-mathematics-meetings/nervous)
- [Space colonization trees (academia)](https://www.academia.edu/25999351/Modeling_trees_with_a_space_colonization_algorithm)
- [McNeel — space colonization](https://discourse.mcneel.com/t/space-colonisation-algorithm-trees/216483)
- [Instructables — petal lantern](https://www.instructables.com/Petal-Lantern)
- [Grasshopper — hex field lamp](https://www.grasshopper3d.com/photo/albums/hex-field-lamp)
- [Strange attractor generator](https://madegooddesigns.com/?p=175088)
- [Clifford attractor](https://kevinawge.github.io/Blog/Clifford.html)
- [Fractal generator](https://madegooddesigns.com/?p=136543)
- [Glowforge — fractal engravings](https://community.glowforge.com/t/more-fractal-engravings-including-my-largest-so-far/78282)
- [Paul Bourke — fractals](https://paulbourke.net/fractals/)
- [Julia set coasters (Maple)](https://mapleprimes.com/art/4-Julia-Coaster-By-Elena-Shmoylova)
- [Instructables — two-level laser maze](https://instructables.com/Laser-Cut-Two-Level-Maze)
- [MazeMaker (GitHub)](https://github.com/KaroCodes/MazeMaker)
- [Glowforge — maze designer](https://community.glowforge.com/t/i-made-a-maze-designer-application/25643)
- [LightBurn — maze generator](https://forum.lightburnsoftware.com/t/lazer-maze-generator/12353)
- [trmm — maze puzzle](https://trmm.net/Maze_puzzle)
- [LACMA — METAVASARELY](https://www.lacma.org/lab/project/metavasarely)
- [Op art generator](https://madegooddesigns.com/?p=134399)
- [Wolfram — Op Art](https://demonstrations.wolfram.com/OpArt/)
- [Lamina3d (PyPI)](https://pypi.org/project/lamina3d/)
- [LightBurn — open-source 3D-to-laser tool](https://forum.lightburnsoftware.com/t/free-open-source-tool-to-turn-3d-models-into-laser-cut-parts-slicer-for-fusion-360-replacement/192975)
- [Glowforge — slot-together models](https://community.glowforge.com/t/best-way-to-design-laser-cut-slot-together-models/127190)
- [Sliceform popup tools](https://superhivemarket.com/products/sliceform-popup-tools/docs)
- [Ponoko — laser cut 3D forms](https://www.ponoko.com/blog/how-to-make/creating-laser-cut-3d-forms-super-easily/)
- [Lasercut Penrose tiles](https://mathematicians.org.uk/projects/penrose-tiles/)
- [trmm — fractal puzzle](https://trmm.net/Fractal_Puzzle/)

---

# Part 8 — Traditional cutting crafts, tiling library, personalised data art (2026-11-20)

## 25. Traditional crafts as pattern sources
| Tradition | Structure | Generator mapping [D] |
|---|---|---|
| **Kumiko** (Japan) | wooden lattice: a grid (square or triangular) of half-lapped strips, diagonals, then infill pieces. Patterns include asanoha (hemp leaf, p6m), kikkō (tortoiseshell, hex grid), goma, sakura, mikado, rindō, kagome (p6), mitsukude, tsumiishi, seigaiha [S]. A parametric kumiko grid generator exists (Observable) [S] | face arrangement on a triangular or square grid with per-cell **infill motifs**. Layering mirrors real kumiko: **frame grid (jigumi) on the back layer, infill (tsukeko) on the front** |
| **Wycinanki** (Poland; vytynanka, UNESCO 2024) | Kurpie: single colour, one folded sheet. **Łowicz: multicoloured, built from layered paper** [S] | the mirror/Dₙ wrapper (folding). **Łowicz is literally a layered-cut tradition**, so it becomes a recipe preset |
| **Jianzhi** (China) | folk paper cut from embroidery patterns, ≥ 6th century; red most common; fold symmetry [S] | single-layer lace + mirror wrapper; red/gold finish preset |
| **Papel picado** (Mexico) | perforated tissue banners, cut in stacks [S] | single-layer rectangular lace with a top "string" strip; banner sets |
| **Scherenschnitte** (Germany/Switzerland) | freehand, often asymmetric silhouettes [S] | silhouette + lace fill |
| **Gothic tracery / rose windows** | built only from circular arcs and straight lines, based on the equilateral triangle; foils and cusps; **recursively nested rings of tangent circles** (Inglis & Kaplan) [S] | arc arrangement with symbolic incidence: a rose-window family (rings, foils, cusps, lancets); mullions on the back layer, cusping on the front |
| **Jali / mashrabiya** | star-and-polygon screens, e.g. 8-point stars in octagons, p4m, angles in multiples of 22.5°. Holes are no wider than the stone is thick, for strength [S] | Islamic-family presets plus a jali rule: **hole width ≤ k × sheet thickness** as an optional strength guide |
| **Celtic key patterns and spirals** | shape grammars generate key, step and spiral patterns [S]; over-under errors are common in generators [S] | grammar-based band family; interlace operator (M8) |
| **Zentangle** | 1500+ documented "tangles" (hand-drawn fill rules) [S] | **region-fill library**: each silhouette region gets a fill rule (pairs with region-tagged silhouettes) |

## 26. Tiling library (core infrastructure)
- The **11 Archimedean (uniform) tilings**: 3 regular + 8 semiregular [S].
- Their duals, the **11 Laves (Catalan) tilings**, whose tiles are called planigons. The **Cairo pentagonal tiling** is the dual of the snub square tiling [S].
- These are the base tilings for Hankin/Islamic stars (§8), kumiko, jali, Truchet variants and plain lace, so a shared **tiling library** (uniform + Laves + Cairo + hyperbolic {p,q} later) should feed the face-arrangement emitter [D].

## 27. Personalised "data art" (strong sellers)
| Product | Evidence | Generator [D] | Data / licence |
|---|---|---|---|
| **Star maps** (night sky for a date and place) | many sellers, from engraved jewellery to laser-etched acrylic at ≈ $97; free laser star-map SVG generators exist (Atomm, MyLaserTools) [S] | stars as **holes sized by magnitude** (≥ holeMin; faint stars engraved), constellation lines engraved/scored or as bridges; **backlit or edge-lit** versions; layered: horizon silhouette, moon phase, text ring | **HYG database is CC-BY-SA 4.0** [S] (share-alike: check obligations for distributed data vs physical products [V]); Yale Bright Star Catalogue terms are unclear (Debian files it as non-free) [S]; The Night Sky uses ESA Hipparcos [S]. Plan: compute positions from a catalogue the user downloads, or ship one with clear terms after a licence check [V] |
| **Sound-wave art** (voice memos, songs, vows) | engraved plaques ≈ $37–72; memorial versions add a QR code; rings and jewellery; waveform generators for engraving exist [S] | user audio → amplitude envelope → **bars or bands on a connecting baseline**, linear or radial; layered: envelope bands per layer; optional QR code (engraved) | the user's own audio |
| **Custom street maps** | offered by star-map sellers; layered map tools exist (Part 1) [S] | roads as bands (connected network), water/parks as layers | OpenStreetMap data is **ODbL**; printed "produced works" need "© OpenStreetMap contributors" attribution [D/V] |

### Part 8 sources
- [Instructables — asanoha kumiko](https://www.instructables.com/How-to-Make-Asanoha-Kumiko-Japanese-Woodworking)
- [Japan Objects — kumiko](https://japanobjects.com/features/kumiko)
- [Observable — parametric kumiko grids](https://observablehq.com/@bensimonds/parametric-kumiko-grids)
- [Japanese traditional patterns (U. Tokyo)](https://www.ms.u-tokyo.ac.jp/~tsuboi/urabe/public_html/pattrn/PatternE.html)
- [Tanihata — kumiko specifications](https://www.tanihata.co.jp/english/trader/spec/trader-187/)
- [Fine Woodworking — kumiko](https://finewoodworking.com/?p=226747)
- [Papercutting (Wikipedia)](https://en.wikipedia.org/wiki/Papercutting)
- [Jianzhi (Wikipedia)](https://wikipedia.com/wiki/Jianzhi)
- [KU — wycinanki](https://crees.ku.edu/wycinanki)
- [Vytynanky / wycinanki (Wikipedia)](https://Www.wikipedia.org/wiki/Wycinanki)
- [UMFA — traditional paper cutting (PDF)](https://umfa.utah.edu/wp-content/uploads/2008/10/Traditional-Paper-Cutting.pdf)
- [Tracery (Wikipedia)](https://en.wikipedia.org/wiki/Tracery)
- [Inglis & Kaplan — Bridges 2012](https://cs.uwaterloo.ca/~csk/publications/Papers/inglis_kaplan_2012_b.pdf)
- [Tutsplus — Chartres north rose](https://design.tutsplus.com/tutorials/geometric-design-the-north-rose-window-in-chartres--cms-24470)
- [GeoGebra — Gothic tracery](https://www.geogebra.org/m/Yxb3SgRh)
- [Jali (Wikipedia)](https://Www.Wikipedia.org/wiki/Jali)
- [Met Museum — Red Fort jali](https://www.metmuseum.org/learn/educators/curriculum-resources/art-of-the-islamic-world/unit-three/featured-works-of-art/image-15)
- [MIT tiling search — jali screen](https://tilingsearch.mit.edu/HTML/data193/MET1.html)
- [MIT fab — laser-cut mashrabiya](https://fab.cba.mit.edu/classes/863.24/people/KareemHEl-Sisi/ccc2.html)
- [ArchDaily — jaali, mashrabiya, cobogó](https://www.archdaily.com/1040651/jaali-mashrabiya-cobogo-the-lightest-skins-in-architecture)
- [Aramco World — Mughal jaali](https://www.aramcoworld.com/Articles/May-2022/Art-of-Islamic-Patterns-Mughal-Jaali)
- [List of Euclidean uniform tilings](https://en.wikipedia.org/wiki/List_of_Euclidean_uniform_tilings)
- [Cairo pentagonal tiling](https://en.wikipedia.org/wiki/Cairo_pentagonal_tiling)
- [Georgia Tech — Celtic knot shape grammar](https://shape.design.gatech.edu/Machine/Projects/07_CelticKnot_01/index.html)
- [Celtic key patterns via collage grammars](https://journal.ub.tu-berlin.de/eceasst/article/view/356)
- [Knot generator (GitHub)](https://github.com/MrBenGriffin/Knot)
- [Dunham — Celtic knots in three geometries](https://www.d.umn.edu/~ddunham/dunbrid00.pdf)
- [The Night Sky — custom star maps](https://www.thenightsky.com/)
- [Atomm — star map generator](https://www.atomm.com/creativetools/star-map-generator)
- [MyLaserTools — star map generator](https://www.mylasertools.com/star-map-generator)
- [Schwarz Signature](https://schwarzsignature.com/)
- [Gift The Stars](https://giftthestars.com/products/star-map)
- [Twinkle In Time](https://twinkleintime.com/)
- [HYG database](https://www.astronexus.com/hyg/964)
- [ATHYG (GitHub)](https://github.com/astronexus/ATHYG-Database)
- [Bright Star Catalogue](https://en.wikipedia.org/wiki/Bright_Star_Catalogue)
- [Debian — yale copyright](https://sources.debian.org/src/yale/5.0.95-3/debian/copyright)
- [Atomm — sound wave generator](https://www.atomm.com/creativetools/sound-wave-generator)
- [Atomm — soundwave plaque](https://www.atomm.com/cs/project/99646-laser-engraved-wooden-soundwave-plaque-with-personalized-message-for-mom)
- [Etsy — ArtsyVoiceprint](https://etsy.com/shop/ArtsyVoiceprint)
- [Custommade — soundwave + QR sign](https://www.custommade.com/personalized-soundwave-with-qr-code-framed-wood-si/by/schaferartstudio/)
