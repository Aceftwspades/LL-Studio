# Review Log

## Round 1 — three independent reviewers on PLAN v0
Reviewers:
- **A**: art direction (layered paper/wood artist)
- **F**: fabrication/LightBurn (production engineer)
- **T**: architecture (computational geometry / browser engineer)

| # | Sev | From | Finding | Disposition in PLAN v1 |
|---|---|---|---|---|
| 1 | crit | A | One nearness field + thresholds gives "onion-ring" contour art; scenes need layers made of distinct objects | **Adopted.** Core is a per-layer scene graph of motif instances (§3); fields are one layer source |
| 2 | crit | A | "Interior detail belongs in engraving" is wrong; negative space is half the papercut look | **Adopted.** Interior cuts first-class; engrave/score textures as art (§3). RESEARCH corrected |
| 3 | crit | T | Raster cleanup → separate Potrace traces breaks nesting/width invariants (double-traced shared edges, curve-fit thinning) | **Adopted.** Polygon-only engine; vectors generated directly; marching squares for fields; validate exported geometry (§4) |
| 4 | crit | T | Potrace is GPL in all JS/WASM ports | **Adopted.** Potrace dropped; app MIT; VTracer (MIT) is fallback if ever needed |
| 5 | crit | T | Cleanup order undefined; opening/closing/re-nesting undo each other | **Adopted.** Defined front→back algorithm with reveal built in, pass cap (§4.1) |
| 6 | crit | F+T | Kerf "not needed for stacking" half-right: widths lose a full kerf, gaps gain one | **Adopted.** Validate post-kerf geometry; compensate fit features only (§4). RESEARCH corrected |
| 7 | crit | F | Pins through nested glued stack show on top; "identical outline" impossible for relief | **Adopted.** Locator scores, stepped pins, jig (§3.1) |
| 8 | crit | F | Combined overlay SVG is a fire/waste hazard | **Adopted.** Overlay is PNG only (§2) |
| 9 | crit | F | Glued islands are loose parts that fall into the honeycomb or tip up; small drop-outs too | **Adopted.** a_isl, a_hole, part numbering, transfer tape note (§4.1, §7) |
| 10 | maj | A | Floating sky elements: auto-tabs ugly | **Adopted.** Designed bridges first, sun-as-aperture, acrylic carrier, visibility score (§4.3, §5.1) |
| 11 | maj | A | Frame treated as plain rectangle | **Adopted.** Aperture library + per-layer progression (§5.1) |
| 12 | maj | A | Edge quality: traced+opened edges look melted | **Adopted.** Edge styles per motif; edge detail by depth (§3, §5.1) |
| 13 | maj | A | Composition rules incomplete | **Adopted.** Coulisse, skyline variety, scale diminution, overlap, horizon, rhythm (§5.1) |
| 14 | maj | A | Reveal minimum alone gives mechanical look; spacing can be non-uniform; paper layer counts higher | **Adopted.** Reveal-CV target, spacer plans, paper default N=9 (§5.1, §8) |
| 15 | maj | A | Unpainted wood → shadows are the design; backlit = sheet-count luminance; focal contrast jump | **Adopted.** Value models (§5.2); shadow preview moved into v1 (§6) |
| 16 | maj | A | Aesthetic checks needed | **Adopted.** §5.3 warnings |
| 17 | maj | A+T | Photo depth → terraced mush | **Adopted.** Portraits via luminance posterisation + segmentation; depth only for coarse planes; last milestone (M6) |
| 18 | maj | F | Colour/operation convention unspecified; don't conflate sheet with LightBurn layer | **Adopted.** 00 engrave / 01 score / 02 cut, emitted in run order (§7) |
| 19 | maj | F | Closed-path rule conflicts with labels; fill-engraved text chars badly | **Adopted.** Single-stroke font, open score paths; closed rule on cut only |
| 20 | maj | F | Sheet workflow is the real pain point | **Adopted.** Nested sheet files primary, stock presets, 0/180° grain, tiling (§2, §7) |
| 21 | maj | F | Spacers/frame/hanger not designed; nominal thickness drifts | **Adopted.** Accessories + measured thickness + depth check (§7, §4.2) |
| 22 | maj | F | Heat/char in dense detail; bridge strength depends on span | **Adopted.** Density warning, span-dependent bridge rule, corner radius (§4.2) |
| 23 | maj | F | Paper needs its own profile | **Adopted.** Material/laser presets (§8) |
| 24 | maj | T | Clipper precision | **Adopted.** Paths64, 1 µm, snapping, ArcTolerance (§4) |
| 25 | maj | T | Validator methods unspecified | **Adopted.** §4.2 table |
| 26 | maj | T | No bridge routing algorithm | **Adopted.** Cost raster + Prim/Dijkstra, parallax-eroded hidden region (§4.3) |
| 27 | maj | T | Architecture: project file, determinism, workers, tests | **Adopted.** §10 |
| 28 | maj | T | Prefer clipper2-ts over wasm (sync, no manual delete) | **Adopted**, behind an interface |
| 29 | maj | T | "Fully local" vs HF CDN model download | **Adopted.** Self-host model file (M6) |
| 30 | min | T+A | v1 too wide; first generator choice | **Adopted.** v1 = M0–M2 with landscape scene (bands span edge-to-edge, so connect to the frame by construction); three.js, photo, vector import cut from v1. *Partially adopted:* A suggested topo first; topo moved to M4 because it needs glued mode, and landscape exercises the shadow box, which is the bestseller |
| 31 | min | F | Start points, cut-order caveats, precision, face side, warp notes | **Adopted.** §7 |
| 32 | min | T | Labels/holes need constraints + font licence | **Adopted.** Hidden-zone placement, opentype.js/Hershey (§7) |
| 33 | min | T | Separate package/licence from the EUPL Python studio | **Adopted.** Self-contained folder now, own repo recommended (§10) |
| 34 | min | A | Reveal number unsourced; 3–6 mm reads well on ply | **Adopted.** r = 3 mm default for wood; reveal row on coupon |
| 35 | min | F | Coupon contents | **Adopted.** §9 (11 items) |

## Round 2 — two red-team reviewers on PLAN v1
Reviewers:
- **R**: consistency and algorithm red team
- **U**: maker (10 W diode, 400×400 bed, craft-fair seller) + product manager

| # | Sev | From | Finding | Disposition in PLAN v2 |
|---|---|---|---|---|
| 36 | crit | R | `clean()` = plain opening rounds every corner and erases crisp/faceted edges (round-1 #12 hollow) | **Adopted.** Thin-part removal keeping corner cusps (§6.2) |
| 37 | crit | R | `clean()` on the union silently kills designed details (rays, flock lines, birds) | **Adopted.** Generators emit valid geometry; per-element provenance; damage report; protected elements regenerate or error (§5, §6.2) |
| 38 | crit | R | `clean()` ignores kerf, so the validator always rejects its output | **Adopted.** w_e = w+kerf, g_e = g−kerf thresholds (§6.1) |
| 39 | crit | R | No termination guarantee; open/close can oscillate | **Adopted.** After the first removal, add-only operations (area grows, so it converges), pass cap, validator still runs (§6.2) |
| 40 | crit | R | Aperture progression backwards (front tightest hides the rest) | **Adopted.** Front largest, shrinking toward the back (§7.1). Round-1 #11 wording corrected |
| 41 | crit | R | Labels on front face visible; locators show through cuts | **Adopted.** Top face = front; labels only in hidden regions; front layer never labelled; locators on outer boundary only (§5, §7.2, §7.4) |
| 42 | crit | R | M2 motifs need bridges that only arrive in M3 | **Adopted.** v1 motifs connected by construction only; routing moved to M4 (§3, §7.3) |
| 43 | crit | U | v1 too big to ship | **Adopted.** v0.5 "Bring your own layers" release before the generator (§3) |
| 44 | crit | U | No path for the user's own artwork | **Adopted.** Per-layer SVG import is v0.5 (§3) |
| 45 | crit | U | Cross-layer nesting breaks finish-before-cut workflow | **Adopted.** Nest by finish group; "finish before cutting" default (§4, §8.2) |
| 46 | crit | U | No BOM/cut time up front | **Adopted.** BOM/cost panel (§10) |
| 47 | crit | U | No speed/power setup help | **Adopted.** LightBurn template project (M0, generated in M8); coupon-derived settings on the assembly sheet (§11) |
| 48 | crit | U | Spacer rings waste material | **Adopted.** Spacer kit default; rings/foam/blocks options with waste % (§7.1) |
| 49 | maj | R | Spaced-mode reveal undefined (non-nested) | **Adopted.** Reveal on visible set V_i (§6.3) |
| 50 | maj | R | Glued inflate adds up and changes the art; unclipped | **Adopted.** Clip to outline; area-change report and warning (§7.2) |
| 51 | maj | R | Parallax formula wrong | **Adopted.** Per-covering-layer d_ij incl. sheet thickness (§7.1) |
| 52 | maj | R | Corner allowance only valid at 90°; sliver tolerance | **Adopted.** δ-erosion emptiness tests; explicit simplify→snap→validate→write (§6.1, §6.3) |
| 53 | maj | R+U | Overrides undefined; re-roll discards edits | **Adopted.** Overrides through the pipeline with diff and accept/revert; v1 = delete/regenerate with stable IDs; Shuffle warns (§6.2, §13) |
| 54 | maj | R | Data model gaps (spacer plan, land, N, a_isl units, layer 0) | **Adopted.** §5 |
| 55 | maj | R | No concrete landscape algorithm; no art acceptance test | **Adopted.** §8.1, §8.4 |
| 56 | maj | R+U | Milestone order (coupon after M0; modes in M1; warnings late; acrylic carrier unscheduled) | **Adopted.** Mini coupon in M0; M1 core-only; tier-1 warnings in v0.5; carrier in M4 |
| 57 | maj | U | No test-cut workflow | **Adopted.** Front layer first, proof export, pre-cut checklist (§4, §10) |
| 58 | maj | U | Real frame sizes; stock ≠ bed; tiling seams | **Adopted.** Frame presets, stock/bed separate, no tiling in shadow box (§5, §7.1) |
| 59 | maj | U | Batch production; generator drift | **Adopted.** Copies count; resolved geometry + generator version in project (§4, §10) |
| 60 | maj | U | Personalisation text | **Adopted.** v1 text motif, OFL fonts, bridged to frame (§3) |
| 61 | maj | U | One generator too narrow | **Adopted.** Themes on one engine; mountains/forest + sea in v1, seasonal in M4 (§3) |
| 62 | maj | U | Controls: show/hide, plain-language errors | **Adopted.** §13, §6.3 |
| 63 | min | R | Coordinates/y-down, grain axis, art vs label score, pin size, sun/frame order | **Adopted.** §5, §7.1, §7.2, §7.4 |
| 64 | min | U | Assembly additions, licence statement, file naming, diode taper | **Adopted.** §4, §10, §12, §14 |
| 65 | min | U | Missing risks (value prop, perf, drift, version, warp) | **Adopted.** §15 |

## Round 3 — sign-off reviewer on PLAN v2
**Verdict: READY for M0/M1**, on condition that C1 and C2 go into §6.2. Both were applied in v2.1.

| # | Sev | Finding | Disposition in PLAN v2.1 |
|---|---|---|---|
| 66 | crit | Integer-offset perimeter slivers chain corner cusps into one component, which then gets removed; contact/length undefined; short thin nubs pass as cusps | **Adopted.** `classify()` drops slivers with open(R, δ) first; contacts = components of c ∩ dilate(O, ε); reach defined; cusp must lie in a corner wedge; validator reuses classifier at w on post-kerf geometry (§6.2) |
| 67 | crit | Termination contradicted: later passes still remove; fill plugs can be thin; thicken undefined | **Adopted.** Only pass 1 removes; passes 2–4 add-only; thicken bounded by gap-safe Free region, else hard error; cascade property test (§6.2) |
| 68 | maj | Hard gate would reject most purchased designs | **Adopted.** HARD vs ADVISORY tiers; imports report-only; geometric neck detection (§6.3) |
| 69 | maj | SVG import unspecified | **Adopted.** §6.4 |
| 70 | maj | No M2 nesting algorithm | **Adopted.** Skyline packer + offcut fill (§6.5) |
| 71 | maj | Bridge formula unjustified, constant hard-coded | **Adopted.** Linear default, coupon-fitted k/p, uses bridgeSpanFactor, mass rule (§6.3) |
| 72 | maj | Numbering inconsistent; M'_j symbol in spaced mode; binding front-frame width; glass spacers | **Adopted.** 1..N back→front everywhere; S_j; frame constraint (§5, §7.1) |
| 73 | min | Cut-time needs an acceleration model; glue vs labels compete for the hidden band | **Adopted.** Trapezoidal model (§6.5); glue reserved first (§5) |

---

## Plan v3 (2026-11-20): owner pivot
- 3 mm wood on a diode
- pattern generator first, generic workflows later
- Rust
- separate repo, MIT OR Apache-2.0
- inspiration added: seed of life, fractals, shaders, algorithms, sine waves, kaleidoscopes, multi-layer, edge-lit LED

## Round 4 — three reviewers on PLAN v3
Reviewers:
- **P**: pattern artist (layered mandalas, op-art, Islamic)
- **R**: Rust/geometry engineer (verified crates with a scratch benchmark)
- **D**: diode production maker

| # | Sev | From | Finding | Disposition in v3.1 |
|---|---|---|---|---|
| 74 | crit | P | Buffered graph breaks connectivity for Truchet, waves and vortex (non-crossing curves give islands) | **Adopted.** 2-colour fill policy + bridges; vortex = one frame-ring per layer; generator contract (§3.1) |
| 75 | crit | P | Uniform walls look cheap; sellable mandalas are positive motifs in negative space | **Adopted.** Motif algebra, variable-width bands, aesthetic per-face fill policies (§3.1) |
| 76 | crit | P | Deepen closes all faces at N=7 (r=2 ⇒ +4 mm per layer) | **Adopted.** ≤3 layers per band, warning; band composer default (§3.2) |
| 77 | crit | P | Operators don't encode good mandala layering | **Adopted.** Role-based recipe, half-wedge rotation, fold multiplier (§3.2) |
| 78 | crit | R | Stroking 59k edges takes 5.2 s/layer; per-face inset 0.31 s | **Adopted.** Face arrangement + per-face inset is the primary path; stroke is fallback (§3.1) |
| 79 | crit | R | Cross-platform determinism not real (std trig, kurbo, rand) | **Adopted.** libm + clippy ban, own flattening, rand_core, blake3 seeds, pinned i_overlay, CI hash compare (§6.1) |
| 80 | crit | R | Validators about 60–80 s per stack | **Adopted.** Face-wise checks, suspect-zone tiling, analytic reveal, density SAT, < 3 s budget (§6.3) |
| 81 | crit | D | Tapered kerf + char halo: front walls look thinner | **Adopted.** kerf_top/bottom + char_halo, front-face option (§6.1, §10) |
| 82 | crit | D | Incomplete cuts in dense lace not modelled | **Adopted.** Release cuts on 03 with +1 pass, sheet-wide inner-first, hold-down, serpentine coupon (§7.1) |
| 83 | crit | D | Acceptance skips the hardest case | **Adopted.** Dense Voronoi front layer, zero knife fixes, per-layer time (§13) |
| 84 | crit | D | Glue rule wrong for lace (squeeze-out into visible holes) | **Adopted.** Eroded, visibility-masked glue zone + coverage radius; glue-dot map (§6.5) |
| 85 | maj | P | Mandala proportion rules missing | **Adopted.** §3.3 |
| 86 | maj | P | Islamic: 12-fold tilings, classic θ snapping, centring, layering | **Adopted.** §4 |
| 87 | maj | P | Voronoi "cracked mud" | **Adopted.** Lloyd 2–4, rounded insets, scaled walls, gradient, mirrored seeds (§4) |
| 88 | maj | P | Silhouette clip insufficient | **Adopted.** Region-tagged import, feature strokes, eyes, sliver merge; direction field in M3 (§8) |
| 89 | maj | P | Replace waves with guilloché/rose bands | **Adopted.** (§4) |
| 90 | maj | P | Finish defaults; backlit conflicts with solid backer | **Adopted.** Finish presets; backlit mode without backer, through-light preview (§5, §7.4) |
| 91 | maj | R | i_overlay round joins step by angle (45° default) | **Adopted.** Per-radius max_step; clipper2 not drop-in (§6.1) |
| 92 | maj | R | i32 range is ±2³⁰; overflow rules | **Adopted.** (§6.1) |
| 93 | maj | R | epaint fills convex shapes only | **Adopted.** i_triangle + egui_wgpu callback (§9) |
| 94 | maj | R | Uninterruptible i_overlay calls; repaint | **Adopted.** Chunked units, generation checks (§11) |
| 95 | maj | R | Unstable std hash for memoisation | **Adopted.** blake3 canonical (§11) |
| 96 | maj | R | M2 too big | **Adopted.** M2a/M2b split (§12) |
| 97 | maj | R | Windows SmartScreen, CRT, GPU fallback | **Adopted.** (§11) |
| 98 | maj | D | Heat metric incomplete | **Adopted.** Passes × length SAT + wall-at-risk; two-order coupon (§6.3) |
| 99 | maj | D | Cut ordering to spread heat; LightBurn reorder | **Adopted.** Heat-spread order, template with reordering off, M0 check (§7.1) |
| 100 | maj | D | Time model targets the wrong costs | **Adopted.** Shape overhead, streaming floor, raster model (§7.3) |
| 101 | maj | D | 0.01 mm flattening → node explosion | **Adopted.** 0.03–0.05 mm; arc export in M2 (§6.1) |
| 102 | maj | D | g 1.5 too small; MDF needs w 2.5, 3 passes | **Adopted.** (§10) |
| 103 | maj | D | Masking lace is miserable; char can't be sanded | **Adopted.** Pre-seal default, no mask, spray finish, design for dark edges (§7.4) |
| 104 | maj | D | Locators useless with identical outlines; rotation error visible | **Adopted.** Outline jig ring + hidden rotational key (§6.5) |
| 105 | min | P | Aesthetic warnings and stronger art acceptance | **Adopted.** (§13) |
| 106 | min | P | Proptests over full ranges breed blandness | **Adopted.** Curated ranges + advisory extremes (§11) |
| 107 | min | P | Per-band re-roll | **Adopted.** (§3.2) |
| 108 | min | D | Micro-tabs, start points, fire guidance, centred front nesting, LightBurn estimate check | **Adopted.** (§7) |
| 109 | min | R | EdgeOverlay provenance, usvg f32, cargo-about, sidecar, ll-dfm split, bench gates | **Adopted.** (§6.1, §11) |

**Owner inspirations** went into v3.1 as follows:
- Seed/Flower of Life → v1-α
- fractals, SDF "shader" mode, sine/Lissajous/moiré, wallpaper-group kaleidoscopes → v1-alg (M3)
- Dₙ kaleidoscope wrapper → core (§3.4)
- edge-lit + hybrid + WLED segment export → v1-glow (M4)

## Round 5 — two reviewers on PLAN v3.1
Reviewers:
- **S**: consistency sign-off. Verdict: *NOT READY for M2a; M0 can start; M1 after C1*.
- **E**: edge-lit/WLED/generative specialist, who verified the WLED format against the owner's studio repo.

| # | Sev | From | Finding | Disposition in v3.2 |
|---|---|---|---|---|
| 110 | crit | S | Arrangement robustness unspecified (Flower of Life degeneracy, irrational intersections, no arc-arrangement crate) | **Adopted.** §3.1a: symbolic incidence, iterated snap rounding, clustering, face filter retry, degenerate corpus, noding in benchmarks |
| 111 | crit | S | Layer algebra erases positive motifs; order undefined; "wall by construction" false after booleans | **Adopted.** Fixed composition order (§3.1); wall guarantee only for face-only areas; the rest are suspect zones |
| 112 | crit | E | 450 nm diode cannot cut clear acrylic or engrave it bare | **Adopted.** outline/engrave process options, coated engrave, supplier blanks, CO₂ service; M4 gated on M0 acrylic coupon (§5.1, §10, §12); RESEARCH corrected |
| 113 | crit | E | Iso-field-as-material → islands | **Adopted.** Field shapes are windows; opening; classify per level (§3.2) |
| 114 | crit | E | Uniform 0.1 mm marching squares = 16M cells, kinked output | **Adopted.** Adaptive quadtree with Lipschitz tracking, biarc fit, node cap (§4) |
| 115 | maj | S | #78 benchmark excluded noding | **Adopted.** Noding included in gates (§3.1a, §12) |
| 116 | maj | S | #80 budget unsupported for mandala layers | **Adopted.** Interactive vs export budgets; re-measured on mandalas in M2a (§6.3) |
| 117 | maj | S | Wall-at-risk never fires at defaults | **Adopted.** ≤ w_e + 0.5 mm in hotspots (§6.3) |
| 118 | maj | S | Arcs lost after inset; no refit | **Adopted.** Biarc/arc refit at export (§6.1) |
| 119 | maj | S | Bridges had no placer or milestone; rings need spokes in M2a | **Adopted.** Corner-bridge + spoke placers in M2a (§3.1) |
| 120 | maj | S | "Cut inner shapes first" contradicts "reordering off" | **Adopted.** All LightBurn optimisation off; inner-first from layer order (§7.1) |
| 121 | maj | S | Inset guarantees only wall/2; numeric margin; outer faces; silent solidification | **Adopted.** Inset margin, rim as full-wall edge, rc retry + report (§3.1a, §6.1) |
| 122 | maj | S | "No global union" vs one-shape and duplicates checks | **Adopted.** Graph connectivity for face-only layers; segment-hash duplicate check (§6.3) |
| 123 | maj | S | Fill policies unvalidated | **Adopted.** Nested stems and corner bridges always suspect (§3.1) |
| 124 | maj | S | Analytic reveal doesn't cover the composer | **Adopted.** Full tiled boolean reveal at export (§6.3) |
| 125 | maj | S | Glued in M2a without jig, key or glue map; backlit vs L1; cutFace undefined; labels on glow layers | **Adopted.** Jig, key and glue map moved to M2a; backlit recipe variants; cutFace defined with flip fiducial; no labels on glow layers |
| 126 | maj | E | LED physics and base underspecified | **Adopted.** Strip-driven pitch, alternate entry edges, dividers, LED gap, slot tolerance, strip cut points, power (§5.1) |
| 127 | maj | E | WLED export needs a concrete spec | **Adopted.** presets.json + segment fields (stop exclusive), cfg hint, studio shape and ledmap export (§5.2) |
| 128 | maj | E | Symmetry wrapper seams | **Adopted.** Replicate curves, node in full domain (§3.4) |
| 129 | maj | E | Guilloché tiny faces | **Adopted.** Mandatory face filter, crossing-angle warning, defaults (§4) |
| 130 | maj | E | Moiré needs numbers | **Adopted.** Beat formulas, pitch, gap and span defaults (§4) |
| 131 | min | E+S | Fractal caps per family; Seed of Life radius and bound; acrylic engrave params; flip mark; glow preview model; base coupon; holeMin, SVG and Hidden_i dangling refs; G_i mask no-op | **Adopted.** (§4, §5.1, §6.3, §6.5, §7.1, §9, §10, §12) |

## Round 6 — sign-off reviewer on PLAN v3.2
Verdicts:
- **M0: READY**
- **M1: READY once C2 fixed**
- **M2a: NOT READY** until C1 and MAJOR-2 are fixed

All of these were applied in v3.3.

| # | Sev | Finding | Disposition in v3.3 |
|---|---|---|---|
| 132 | crit | Positive motifs "touch" holes: µm gaps / zero necks; no filter for holes created after composition | **Adopted.** Overlap ≥ w_e + m_num; post-composition hole filter after each step; re-roll on severed contact (§3.1) |
| 133 | crit | Clustering after ISR can create crossings; transitive chaining; ε_c missing from margin; hot-pixel/grid contradiction; lattice + numeric join | **Adopted.** Cluster first (bounded diameter), ISR last on 10 µm grid, ε_c in m_num, lattice vertices as fixed hot pixels (§3.1a, §6.1) |
| 134 | maj | Connectivity table contradiction; face filter threshold vs gap rule | **Adopted.** (§6.3, §3.1a) |
| 135 | maj | M2a dependencies (assembly sheet, glue map, time model, spacer kit, labels, micro-tabs) | **Adopted.** Moved into M2a (§12) |
| 136 | maj | Noding benchmark is straight-line only; no budget-miss policy | **Adopted.** Curved mandala gate; budget-miss policy (§12) |
| 137 | maj | Margin and order leaks (simplify tolerance, construction after clean, spokes cut by F_i, no re-roll) | **Adopted.** Simplify tolerance capped and counted, construction features are suspect zones, bands/spokes composed last, re-roll (§3.1, §6.1) |
| 138 | min | Table wording "lines/arcs"; wall-at-risk noise | **Adopted.** |

---

## Plan v3.4 (2026-11-20): owner request
- profiles for all common laser types and sizes
- adjustable stock (owner uses 12"×12" 3 mm ply)
- BTF strip specs
- CO₂ options
- BTF 16×16 panels as a pure backlight
- name: **LL Studio**

## Round 7 — three reviewers on PLAN v3.4
Reviewers:
- **L**: LED/WLED maker; checked the owner's studio: matrix2d.py, device_wiring.py, shapes.py, power_plan.py
- **M**: multi-machine laser shop operator
- **C**: consistency sign-off. Verdicts: M0 READY, M1 READY with fixes, M2a NOT READY

| # | Sev | From | Finding | Disposition in v3.5 |
|---|---|---|---|---|
| 139 | crit | L | Plan re-implements 2D that the studio already has (`panel` shape, `hw.led.matrix` panels, device_wiring) | **Adopted.** Export into the studio's formats; round-trip tests against matrix2d/fake_wled (§5.2, §12) |
| 140 | crit | L | Through-light mask can't be a segment list; ledmap −1 distorts effects | **Adopted.** `2d-gaps.json` (0 = dark); startY/stopY in segment template (§5.2, §5.4) |
| 141 | crit | L | 15 A panel figure unrealistic; heat is the limit | **Adopted.** ABL sized for heat (2–2.5 A per panel), feed both ends, aluminium plate, W/cm² warning (§5.3, §5.4) |
| 142 | crit | L | Pixels vs LEDs conflated (FCOB/WS2811/WS2814) | **Adopted.** leds_per_m / pixels_per_m / leds_per_pixel (§5.3) |
| 143 | crit | M | Export assumes LightBurn; K40 Whisperer, LaserGRBL, XCS and Glowforge differ | **Adopted.** target_software + per-software adapters (§2.1, §7.1) |
| 144 | crit | M | Double kerf compensation via downstream kerf offset | **Adopted.** Kerf-offset-0 rule + 10 mm check square (§6.1) |
| 145 | crit | M | Glowforge is glass not RF; 279 mm cut area < 12" sheet | **Adopted.** Separate Glowforge family; RF = Epilog/Trotec/ULS (§2.1, RESEARCH) |
| 146 | crit | C | Glued jig can't fit 12" stock; no default piece size or margin | **Adopted.** Default 260 mm outline, 3–5 mm margins, accessory HARD fit check, segmented-ring / corner-locator jig fallback (§2.1, §6.3, §6.5) |
| 147 | maj | L | Per-chip mA (55 / 12–15 / 80) and per-output ABL | **Adopted.** (§5.2, §5.3) |
| 148 | maj | L | ECO description wrong | **Adopted.** (§5.3, RESEARCH) |
| 149 | maj | L | Panel wiring varies; don't assume | **Adopted.** Wiring-probe preset + studio device_wiring (§5.3) |
| 150 | maj | L | Better 12" option: 100/m strip-grid at 10 mm pitch (28×28 = 280 mm) | **Adopted.** Default matrix source for 12" pieces (§5.4) |
| 151 | maj | L | Diffuser 2–3 mm useless; 15–20 mm default, coupon, baffles | **Adopted.** (§5.4, RESEARCH) |
| 152 | maj | L | Data signal integrity (level shifter, resistor, jumper length, WS2815 BI) | **Adopted.** (§5.3) |
| 153 | maj | L | Missing strips (WS2813, WS2811 12 V, WS2814, SK6812 white variants, mini-E) and IP envelopes | **Adopted.** (§5.3) |
| 154 | maj | M | Watts aren't the key; measured cut speed; air, lens, bed and controller fields | **Adopted.** Machine profile schema (§2.1) |
| 155 | maj | M | Materials keyed per laser type, not per machine instance | **Adopted.** material × machine_profile_id (§2.1) |
| 156 | maj | M+C | Heat ρ_max in mm/cm² tuned to 10 W; hard-coded | **Adopted.** Energy density J/cm², rho_max per entry from coupon; CO₂ flame-up and flashback advisories (§6.3) |
| 157 | maj | M | Time model GRBL-shaped | **Adopted.** Per-controller model table (§7.3) |
| 158 | maj | M | CO₂ LightBurn layer settings (min power, ramp, M4, firing floor) | **Adopted.** (§7.1) |
| 159 | maj | M | CO₂ numbers: kerf from lens, char by air, acrylic w 2.0 and V-kerf, cast only, keep pre-seal on CO₂ | **Adopted.** (§2.1, §10, §5.1) |
| 160 | maj | M | Stock: measured size, margins, sheet > bed per machine, multi-stock, offcuts, T1 outline | **Adopted.** (§2.1, §7.1) |
| 161 | maj | C | Profile schema missing fields (rho_max, release passes, finish default, k/p, λ, outline default); template vs passes | **Adopted.** Schema fields; "SVG cannot carry passes"; per-machine template / M9 `.lbrn2` (§2.1, §7.1) |
| 162 | maj | C | Profile system in M2a unrealistic; schema needed in M1 | **Adopted.** Schema frozen in M1; M2a minimal built-ins; rest in M2b (§12) |
| 163 | maj | C | `ll-profiles` missing from crates; backlit-matrix missing from ll-stack | **Adopted.** (§11) |
| 164 | maj | C | Backlit (M2b) vs backlit matrix (M4) overlap; L1 vs diffuser conflict; HARD list | **Adopted.** M2b owns diffuser + through-light; M4 reuses them; HARD list updated (§5, §6.3) |
| 165 | maj | C | Acceptance doesn't scale with profiles | **Adopted.** Fixed acceptance profile set with per-profile piece size (§13) |
| 166 | maj | C | Diode assumptions hard-coded (§1, §7.3, bench, risks) | **Adopted.** (§1, §7.3, §11, §14) |
| 167 | min | all | "touches" wording, ε_s/kerf_eff undefined, face-filter retry and holeMin-on-hole, broken §12 table, clean-before-construction, coupling into 3 mm acrylic, extruded acrylic block, dark acrylic only on diode, segment limits per board, ledmap multi-select, panel power_plan modelling, K40 trim/no air, galvo F1, rotary out of scope, offcut T1, README/header staleness | **Adopted.** |

## Round 8 — two reviewers on PLAN v3.5
Reviewers:
- **S8**: fresh sign-off. Verdicts: M0 READY, M1 READY with schema fixes, M2a NOT READY
- **H8**: hardware re-check; WLED formats verified against the studio code

| # | Sev | From | Finding | Disposition in v3.6 |
|---|---|---|---|---|
| 168 | crit | S8 | Heat/neck/time checks had no thresholds before the full coupon (M2b); no write-back milestone | **Adopted.** Seed values for coupon-fitted fields, flagged uncalibrated; heat patch + serpentine + check square moved into the M0 mini coupon; results form + write-back in M2a |
| 169 | crit | S8 | Onboarding promised machines and software M2a lacks | **Adopted.** Scoped to M2a built-ins and senders |
| 170 | crit | H8 | Check square fails on a correct diode (taper) | **Adopted.** kerf_top compensation, top-face measurement, ±0.08 mm, 0/90°, double-compensation signature ≥ 0.15 mm |
| 171 | crit | H8 | Wiring and fusing sized by ABL (firmware) | **Adopted.** Supply-rated wiring, inline fuse per feed, HARD check, BOM |
| 172 | crit | H8+S8 | Power formula inconsistent (§5.1 LEDs × 60 mA) | **Adopted.** One formula: pixels × mA_per_pixel |
| 173 | maj | S8 | K40 adapter orphaned; loses heat order and release passes silently | **Adopted.** Warning, golden-file test, hard warning for lace with no air, m2nano time row |
| 174 | maj | S8 | M1 bench depends on M2a motifs | **Adopted.** Minimal test motif set in M1 |
| 175 | maj | S8+H8 | Studio panel pitch units wrong (mm vs LED pitch) | **Adopted.** LED-pitch units; cfg owns wiring |
| 176 | maj | S8 | Controller profile undefined; schema freeze ambiguous | **Adopted.** LED controller profile stub; explicit M1 freeze list |
| 177 | maj | S8 | Edge-lit default strip contradicts 3 mm acrylic warning | **Adopted.** 4020 side-emitting default on 3 mm |
| 178 | maj | H8+S8 | Strip-grid fixed 28×28 vs default 260 mm piece; strip width unverified | **Adopted.** Rows/cols from the actual window (≈ 23×23); row pitch = measured width + 0.5 mm; non-square raster |
| 179 | maj | H8 | Heat defaults at the limit; PS diffusers | **Adopted.** ABL ≈ 0.02 W/cm², warn at 0.03, diffuser material recorded |
| 180 | maj | H8 | FPCB on bare aluminium shorts | **Adopted.** Insulating layer |
| 181 | maj | H8 | 2d-gaps format unspecified | **Adopted.** Flat row-major W×H int array, length test |
| 182 | maj | H8 | Mixed panels don't need a ledmap | **Adopted.** Per-panel w/h in hw.led.matrix [V], ledmap fallback |
| 183 | maj | H8 | GRBL laser mode $32 unchecked | **Adopted.** Onboarding + coupon checklist |
| 184 | min | S8 | Jig fallback unscheduled; jig allowance unnumbered; §6.5 splice | **Adopted.** Allowance ≈ 16.4 mm; M2a glued ≤ default size; fallback in M2b; §6.5 restructured |
| 185 | min | S8 | LightBurn-first wording, §7.1 universality, write-back target, §10 title and machine fields, CO₂ masking conflict, acrylic kerf conflict, suspect-zone list, rc' kerf, deliverables, cut-order explanation, template per machine | **Adopted.** |
| 186 | min | H8 | 12" actual size range, 2D segment semantics, F1 Ultra galvo, extruded acrylic as a warning, 2 GPIO outputs, 20 W passes wording | **Adopted.** |

## Round 9 — verification of v3.6
Verdicts: **M0 READY. M1 READY** once the profile-kind count is fixed and L0 is defined. **M2a NOT READY** until three one-line fixes are made.

All were applied in **v3.7**.

| # | Sev | Finding | Disposition in v3.7 |
|---|---|---|---|
| 187 | M2a | Neck rule L₀ undefined | **Adopted.** L0 field, seed 10 mm |
| 188 | M2a | K40 sender offered without a K40 built-in | **Adopted.** M2a: LightBurn sender; K40 via a duplicated profile; K40 built-in in M2b |
| 189 | M2a | Duplicated coupon items (heat patch, serpentine) | **Adopted.** Removed from the "Full adds" list |
| 190 | M1 | "Four profile kinds" (now five); ll-profiles list | **Adopted.** |
| 191 | min | rho_max seed wording; supply/fuse HARD check missing from §6.3; ABL 1 A ≠ 10–25%; warn vs required thresholds; `$32` not on the coupon checklist; strip-grid ≈ 23×23 wrong; stale 784 px; K40 glued acceptance piece fails the jig fit; duplicated masking bullet | **Adopted.** |

---

## Plan v3.8–v3.9 (owner requests)
- 20 W diode is the default; 12" square 3 mm ply confirmed
- 3D preview with basic LED light
- 3D printing as an option for the owner's Bambu Lab X2D

## Round 10 — three reviewers on PLAN v3.9
Reviewers:
- **G**: graphics engineer; checked eframe 0.37 / wgpu 30 / egui-wgpu CallbackTrait / three-d 0.19 / gltf-json
- **B**: Bambu/print expert; confirmed X2D specs
- **C10**: consistency. Verdicts: M0, M1 (with fixes), M2a READY; M2b and M4 NOT READY

| # | Sev | From | Finding | Disposition in v3.10 |
|---|---|---|---|---|
| 192 | crit | G+C10 | 3D preview (M2b) depends on the M4 mesher; GLB in an M4 crate | **Adopted.** Basic ll-mesh in the new M2c; full slab mesher in M4; GLB in M4 |
| 193 | crit | G | egui paint pass has no depth buffer or MSAA, so the renderer can't live in the callback | **Adopted.** Offscreen HDR + depth + 4× MSAA in prepare(), native texture shown in egui; stills reuse it |
| 194 | crit | G | Backward cookie light gives the wrong look | **Adopted.** Per-layer irradiance bake (§5.4 pipeline), hole-wall emission, bounce, wall halo decal |
| 195 | crit | B | Upright corner-post combs snap; elephant foot; ply variance | **Adopted.** Flat edge combs + half-lap corners, first-layer relief (app owns EF compensation), per-sheet slot widths, crush ribs; wood kit stays the default until proven |
| 196 | crit | B | Bambu 3MF fields that actually break | **Adopted.** Application/3mfVersion, production-extension objects, equal-length filament arrays, X2D filament_map, identify_id, per-version templates with refusal + fallback, M4-entry spike |
| 197 | crit | B | Monolithic relief overlaps; "dual nozzle saves purges" wrong | **Adopted.** Slab i = ⋃_{j≥i} M_j; N−1 swaps; seams/stringing guidance |
| 198 | maj | C10 | Profile ownership; crate cycle (BOM) | **Adopted.** All profiles in ll-profiles; ll-print consumes; new ll-bom above ll-stack/ll-print |
| 199 | maj | C10 | Acceptance missing for 3D preview and print | **Adopted.** §13 items 4–5 |
| 200 | maj | C10 | Part ownership across routes unresolved (diffuser on a diode, jig, spacers, hanger, base) | **Adopted.** Part × route × milestone × default table; fab=buy in M2b |
| 201 | maj | C10+G | M2b scope too big | **Adopted.** 3D preview moved to M2c; renderer spike in M2b |
| 202 | maj | C10 | Milestone dependencies unstated | **Adopted.** M4 depends on M2c only (parallel to M3); M5 printed parts gated on M4 |
| 203 | maj | G | Shadow spec for thin layers; contact AO | **Adopted.** Ortho 4096², back-face shadow pass, capped bias, PCSS, baked 2D AO |
| 204 | maj | G | No HDR or tone mapping | **Adopted.** Rgba16F, dual-Kawase bloom, AgX |
| 205 | maj | G | Fallback contradiction (2D on egui_wgpu); drop three-d | **Adopted.** 2D as egui::Mesh on both backends; 3D wgpu-only (wgpu GL first); no second renderer |
| 206 | maj | G | Mesh budget ×2; LOD by polygon simplify unsafe | **Adopted.** Shared cap buffer, per-layer cached worker builds, coarser source flattening, MSAA |
| 207 | maj | B | Splitting: 45° packing, corner splits, half-laps, per-plate width | **Adopted.** |
| 208 | maj | B | Laser often better than split prints | **Adopted.** Route rule + defaults table |
| 209 | maj | B | Diffuser guidance wrong for flat panels; opaque walls | **Adopted.** |
| 210 | maj | B | Estimate formula wrong for perimeter-heavy parts; grams per colour | **Adopted.** |
| 211 | maj | B | Thin printed plates warp | **Adopted.** 3 mm (or ≥ 2 mm + brim), face-down on PEI, no ASA |
| 212 | maj | B | Generic 3MF colours unreliable in Bambu Studio | **Adopted.** Stated honestly [V]; meaningful names |
| 213 | min | all | C0–C4 rename, GRBL `M4`, "glow fallback" wording, print materials keyed per printer instance, X2D [V], fit/diffuser coupon contents, magnets/inserts, process presets, materials, MakerWorld thumbnails, wood grain in sheet coordinates, smoke halo, acrylic sorting, cut-away capping, PNG supersample/tile, GLB materials and USDZ note, risks, onboarding printer question, §7.2 3D outputs | **Adopted.** |

## Round 11 — verification of v3.10
Verdicts: **M0 READY; M2a READY; M2c READY** with a dependency label fix; **M1 NOT READY** (per-sheet thickness needed before the schema freeze); **M2b and M4 NOT READY** (stale and contradictory items). All were applied in **v3.11**.

| # | Finding | Disposition in v3.11 |
|---|---|---|
| 214 | No per-sheet thickness in the frozen stock/nest schema (needed by per-sheet comb slots) | **Adopted.** Stock sheet instances `{sheet_id, measured thickness}`; nest records sheet_id per part; frozen in M1 |
| 215 | Stacked-ring frame only in the table | **Adopted.** Added to M2b and §7.2 |
| 216 | Diffuser laser status contradictory; CO₂ can cut opal | **Adopted.** Table, §5.4 and §7.2 aligned; the table wins |
| 217 | "M4 depends on M2c only" wrong; M2c's dependency unstated | **Adopted.** M2c depends on M2b; M4 depends on M2b + M2c |
| 218 | §13 numbering/title; acceptance tested the split frame the plan advises against | **Adopted.** Per-release acceptance, renumbered; a split part tests the split path |
| 219 | Two "diffuser coupons" | **Adopted.** Distance coupon (M5) vs printed-thickness coupon (M4) |
| 220 | ll-bom unscheduled; grain shading and cut-away in the print milestone | **Adopted.** ll-bom M2b (+ print in M4); grain and cut-away in M2c |
| 221 | Stale §14 dovetail risk and §15 corner-post question | **Adopted.** |

## Plan v3.12 (owner request, not yet reviewed)
- PLA ↔ PETG bond poorly, so they're joined mechanically by default, with options kept open (same-material colours, fused for compatible pairs, opt-in interlocking after a bond test)
- Bambu filament catalogue imported from the user's Bambu Studio install (official data: 48 types, 342 colours); not bundled, because BambuStudio is AGPL
- spool inventory seeded black/white
- Owner decision: the app does **not** manage spools; it shows a **filament estimate** per filament (line + colour) in grams, metres and cost, plus purge and print time.

## Plan v3.13 (owner request, not yet reviewed)
- Research part 7: types of laser-cut art and a mathematical pattern catalogue
- New families: v1-alg gets phyllotaxis, spirals, superformula, circle packings, interference/Chladni, escape-time fractals and op-art; M8 gets hyperbolic, Escher, aperiodic and quasicrystal tilings, organic growth, mazes, kolam, knots and engraved textures
- New art forms: single-layer lace (M2a), inlay, flexure panels and tile sets (M8), sliceform, string art and shadow lanterns (M8+)
- Correction to the v3.12 note above: spool inventory was dropped by the owner; only defaults remain.

## Round 12 — three reviewers on PLAN v3.14
Reviewers:
- **GM**: generative maths
- **MP**: maker/product
- **C12**: consistency. Verdicts: M0 READY; M2c READY; M1, M2a, M2b, M3, M4 NOT READY

| # | Sev | From | Finding | Disposition in v3.15 |
|---|---|---|---|---|
| 222 | crit | GM | Iso families island with no repair (Chladni cells, off-axis interference, saddle pinches) | **Adopted.** General component bridger (M3b), saddle-avoiding thresholds, hole closing, Chladni as nodal-band material |
| 223 | crit | GM | Integer escape-time field unworkable | **Adopted.** Continuous potential equipotentials, external-ray spokes, distance estimate, connected Julia only; Newton → M8/idea |
| 224 | crit | GM | Kumiko front layer all islands; slivers | **Adopted.** Front = frame ∪ infill; min pitch per infill |
| 225 | crit | GM | Maze walls are cantilever forests / islands | **Adopted.** Cantilever limit, connected-wall rule, slot+bridge alternative, glued walls + floor |
| 226 | crit | MP | Personalisation too late; no batch workflow | **Adopted.** New M2p (sound waves, then star maps, batch CSV); street maps stay M7 |
| 227 | crit | MP+C12 | Single-layer lace underspecified / contradictory | **Adopted.** §5.0 ornament contract in M2a (hang loops, presets, multi-copy nesting, aesthetic-gate exemption) |
| 228 | crit | MP | No legal/IP risk row | **Adopted.** Trademarks, data licences, toys label, privacy strip, cultural notes |
| 229 | maj | C12 | M1 frozen schema missing join/filament fields; enum gaps | **Adopted.** Fields added; additive minor-version rule |
| 230 | maj | C12 | Jali p4m in M2b depends on M3 | **Adopted.** Round jali in M2b; rectangular jali in M3a with wallpaper groups |
| 231 | maj | C12 | M2b overloaded with 22 tilings | **Adopted.** Islamic set + Cairo in M2b; rest in M3a |
| 232 | maj | C12+GM+MP | M3 overloaded | **Adopted.** M3a/M3b split; merges (superformula into motifs, phyllotaxis as seeds, spirals into bands, packings into dot fields); tracery → M8; idea list |
| 233 | maj | C12+GM | Inlay/tile sets/flexure break DFM/export contracts | **Adopted.** §5.0 contracts: inlay kerf offsets + mirrored inserts, tagged parts, common-line mode, NFP nesting moved to M8, flexure rule set + coupon; sliceform/string art/lanterns to idea list |
| 234 | maj | GM | Op-art warps break min wall | **Adopted.** Domain-warp operator before noding, Jacobian checks, Riley span limit |
| 235 | maj | GM | Hyperbolic truncation and arcs | **Adopted.** |
| 236 | maj | GM | Isohedral needs more wallpaper groups; thin necks | **Adopted.** Groups listed; hole opening ≥ g_e/2 always |
| 237 | maj | GM | Organic growth gotchas | **Adopted.** |
| 238 | maj | MP | Joining: adhesive missing; PLA clips; magnets | **Adopted.** `adhesive` (wood default), PETG clips, press-fit magnets |
| 239 | maj | MP | Workflow gaps for new forms; acceptance missing | **Adopted.** §4a/§5.0 details; §13 items 6–9 |
| 240 | maj | MP | Bambu catalogue import fragile | **Adopted.** Install paths, Orca reader, printer-specific preset validation |
| 241 | min | all | Jali rule backwards for wood; Penrose duplicate; Celtic merge; iso budget gate; 2-uniform tilings; estimate → COGS; cultural notes; stale spool/AMS text; cut-away tag; beam-interlock writer field; header parts; product list; ll-data crate for M2p/M7 deps; §15 product question | **Adopted.** |

## Round 13 — verification of v3.15
Verdicts: **M0, M1, M2b, M2p, M2c, M3a, M3b READY; M2a and M4 NOT READY** (one-line fixes). All were applied in **v3.15.1**.

| # | Finding | Disposition in v3.15.1 |
|---|---|---|
| 242 | M2a acceptance impossible (24 × 75 mm don't fit; names need M2p) | **Adopted.** 16 unnamed 70 mm in M2a; 25 named 55 mm via CSV in M2p |
| 243 | Newton status inconsistent | **Adopted.** Idea list everywhere |
| 244 | Adhesive vs mechanical defaults contradictory; "under load" undefined | **Adopted.** Rule: functional joints are always mechanical; adhesive for permanent non-structural print↔wood; "under load" defined |
| 245 | Material enum/densities mismatch | **Adopted.** |
| 246 | Stale v1-alg/M3 labels; Apollonian duplicate; direction field; M4 "parallel with M3" | **Adopted.** |
| 247 | Common-line mode lacked HARD-check exceptions; gap method vs hole-opening rule | **Adopted.** |
| 248 | M2p on the print critical path; ll-data scope | **Adopted.** M2p independent of M2c/M4; catalogue reader moved to ll-profiles |
| 249 | Acceptance order; no tile-set criterion | **Adopted.** Milestone order; tile-set criterion |

## Plan v3.16 (owner priorities, not yet reviewed)
- No sales yet. Inlay, lamp shades and tile sets are the priority, so they move to a **new M2f** right after v1 (NFP nesting, Penrose/hat tile sources, lamp-shade generator with cylinder/frustum developments, tray box, solution card).
- Sound waves and star maps stay in M2p, after M2f. Batch CSV is lower priority.
- Shadow projection for lamp shades returns as an M2c preview extension.

## Engineering and UI guides (owner request, top priority)
- New `docs/ENGINEERING.md`: principles, phased crate plan, lint policy, types/invariants, errors vs issues, pipeline caching and concurrency, performance measurement and budgets, build profiles, compile times, determinism rules, testing, logging, ADRs, CI and PR checklist, checked crate versions
- New `docs/UI_DESIGN.md`: lessons from LightBurn/XCS/Figma/Blender/Rerun/generative tools, principles, three-workspace layout with wireframe, key flows, controls, design tokens (colour/type/icons/spacing), accessibility, UI performance, copy, egui structure
- PLAN §11 now defers to the phased crate plan

## Round 14 — two reviewers on ENGINEERING.md v1 and UI_DESIGN.md v1
Reviewers:
- **RE**: Rust engineer; verified configs on Rust 1.97, crates.io and the i_overlay source
- **UX**: creative-tools UX designer

| # | Sev | From | Finding | Disposition |
|---|---|---|---|---|
| 250 | crit | RE | Dependency direction broken (validators need profiles in a higher crate; no model crate; M2c mesher homeless) | **Adopted.** `ll-model` data crate; mesher in ll-render (ENG §2.2) |
| 251 | crit | RE | Cache keys re-hash upstream geometry; f64 bits; versioning; unbounded LRU | **Adopted.** Merkle keys, quantised canonical hashing, STAGE_VERSION + test, byte-weighted LRU, single-flight (ENG §6.1) |
| 252 | crit | RE | Worker panics and deadlocks; export starves interactive work | **Adopted.** catch_unwind per job, panic=unwind, periodic autosave, hook flushes only, try_recv, latest-wins, two pools, AtomicU64 cancel (ENG §6.2–6.4) |
| 253 | crit | UX | Sizes in physical px fail under Windows scaling | **Adopted.** Points + logical breakpoints + test configs (UI §3.2) |
| 254 | crit | UX | Accent amber = warning amber, invisible on wood | **Adopted.** Cyan accent #3EC1D3; amber warnings only; neutral info (UI §6) |
| 255 | crit | UX | Shortcut conflicts (3, Tab, Space) | **Adopted.** R shuffle + undo toast, Space-drag pan, D 2D/3D, Tab for navigation, keys ignored in text fields |
| 256 | crit | UX | Layout doesn't scale to lamp/inlay/tile/personalised | **Adopted.** Form-specific sections, right lists and canvas modes; construction in the New-piece flow (UI §3.3) |
| 257 | maj | RE | Lint config fails CI (missing_docs roots, unwrap in tests, no per-crate overrides, clippy.toml replacement, incomplete trig list, powi) | **Adopted.** (ENG §3) |
| 258 | maj | RE | Toolchain not pinned; lockfile | **Adopted.** rust-toolchain.toml, Cargo.lock + --locked (ENG §2.4) |
| 259 | maj | RE | Perf gate: iai-callgrind renamed gungraun, Linux-only; instruction counts ≠ ms budgets; divan stale | **Adopted.** Gates vs budgets split; criterion (ENG §7.1); PLAN §11 aligned |
| 260 | maj | RE | Determinism gaps (parallel float reductions, lockfile, seed derivation, SVG formatting, dependency trig) | **Adopted.** (ENG §8) |
| 261 | maj | RE | Issue ids for acks, structured params, non_exhaustive misuse | **Adopted.** (ENG §4–5) |
| 262 | maj | RE | Um pub field; i32 vs i64 | **Adopted.** Private fields; i32 storage, i64 maths |
| 263 | maj | RE | egui canvas mesh copied per frame | **Adopted.** Arc<Mesh>, wgpu callback above 100k vertices |
| 264 | maj | UX | Missing states (home, recovery, unsaved, import errors, progress/cancel, blocked export) | **Adopted.** (UI §3.1, §4) |
| 265 | maj | UX | Coupon timing; calibration hub; no-calipers paths | **Adopted.** (UI §4); PLAN onboarding aligned |
| 266 | maj | UX | Variations cost; locks clutter; history policy | **Adopted.** |
| 267 | maj | UX | Canvas accessibility vague | **Adopted.** Semantic AccessKit nodes + keyboard model (UI §7) |
| 268 | maj | UX | Light theme contrast fails | **Adopted.** Separate darker set, all measured (UI §6) |
| 269 | maj | UX | Gallery thumbnail performance | **Adopted.** Pre-rendered PNGs, virtualised grids |
| 270 | min | both | text.hint token, field borders ≥ 3:1, error on raised, 14 pt base / 12 min, tnum via frozen Inter subset, no emoji + fallback chain, reset via right-click, glossary tooltips, per-issue acks, depth-tint ramp, egui shadow/blur limits, reduced motion, test strategy (small goldens, proptest seeds, nightly profile, Linux-only fuzz/screenshots), CI split, WASM executor trait, i_overlay buffer reuse, migrations, undo, feature matrix, supply chain, size limits, fixture ownership | **Adopted.** |

## Round 15 — in-depth reviews of the engineering plan and the UI plan
Reviewers:
- **AR**: architecture prototypes (pipeline, cache, threads, model/undo, run as Rust sketches)
- **TL**: tooling skeleton (lints, clippy config, deny, CI and release workflows, built and run)
- **XD**: cross-document consistency (PLAN vs ENGINEERING vs UI_DESIGN)
- **UX**: heuristic evaluation and task walkthroughs (first run, inlay coaster, lamp shade, recovery)
- **EG**: egui 0.37 prototype (theme, fonts, shortcuts, AccessKit, toasts, thumbnails, in egui_kittest)

Outcome: **M1 was not ready to start**. Resolved by the new `ARCHITECTURE.md`, `M0_TASKS.md`, `GLOSSARY.md`, `adr/0001–0006`, ENGINEERING v3, UI_DESIGN v3 and PLAN v3.17.

| # | Sev | From | Finding | Disposition |
|---|---|---|---|---|
| 271 | crit | XD | PLAN M1 row named crates that no longer exist (ll-geom, ll-dfm, ll-profiles) | **Adopted.** M1 rewritten against ARCHITECTURE §1 (PLAN §12) |
| 272 | crit | AR | Nobody owned the pipeline runtime (stage graph, cache, coordinator, undo, autosave) | **Adopted.** New `ll-engine` crate (ADR-0001, ADR-0004) |
| 273 | crit | XD | Caching text contradicted between PLAN §11 and ENGINEERING (hash of whole serialisation vs per-stage keys) | **Adopted.** Merkle stage keys in ARCHITECTURE §7; PLAN points there |
| 274 | maj | AR | Re-hashing upstream geometry on every key is O(geometry) per slider tick | **Adopted.** Key = keyed_hash(stage key, ENGINE_VERSION ‖ upstream *keys* ‖ quantised params) |
| 275 | maj | AR | Single-flight dedup inside rayon tasks can deadlock the pool | **Adopted.** Dedup in the coordinator only; two pools (ADR-0004) |
| 276 | maj | AR | Panics in workers silently lose results | **Adopted.** `catch_unwind` per spawn + supervisor (ARCHITECTURE §5) |
| 277 | maj | AR | Update channel semantics undefined (stale previews overwrite fresh ones) | **Adopted.** Tagged updates: state topics keep the newest rev, events are FIFO |
| 278 | maj | AR | Undo design copied whole projects | **Adopted.** Immutable `Arc<Project>` with structural sharing, ring of 200 roots, gesture coalescing (ADR-0005) |
| 279 | maj | AR | `ll-mesh` depended on wgpu, blocking `ll-print` and headless tests | **Adopted.** `ll-mesh` is wgpu-free (PLAN §9.1/9.2) |
| 280 | maj | AR | BOM placement created a crate cycle | **Adopted.** BOM in `ll-io`, reading estimate structs from `ll-model` |
| 281 | maj | AR | Issue severities: "hard warning" undefined; no Info level; ids unstable across edits | **Adopted.** Hard/Advisory/Info mapping + stable `IssueId` (ARCHITECTURE §3; PLAN §6.3) |
| 282 | maj | AR | Canvas as `Shape::Mesh` is copied every frame | **Adopted.** wgpu `CallbackTrait` with persistent buffers; coarse mesh on glow (ADR-0002; PLAN §9.0) |
| 283 | maj | AR | Project file format unspecified (derived data, migrations, newer versions) | **Adopted.** `.llproj` zip of RON + sources + derived cache; read-only for newer versions (ADR-0006) |
| 284 | maj | TL | Several lint names and clippy config keys in ENGINEERING v2 did not exist | **Adopted.** Verified lints table + generated `clippy.toml` (ENGINEERING §3) |
| 285 | maj | TL | Benches "as gates" on shared CI runners are noise | **Adopted.** Gates = gungraun instruction counts (base vs head, same job); budgets = criterion on the reference machine (ENGINEERING §7.1; PLAN §3.1a/§6.3/§14) |
| 286 | maj | TL | deny.toml failed on private workspace crates and wildcard paths | **Adopted.** `private = { ignore = true }`, `allow-wildcard-paths` |
| 287 | maj | TL | No skeleton spec: M0 could not start without design decisions | **Adopted.** `M0_TASKS.md` (T1–T11, exit criteria, kept vs throwaway) |
| 288 | maj | TL | Windows release lacked signing, PDBs and line-ending policy | **Adopted.** Release pipeline + `.gitattributes` LF (ENGINEERING §12) |
| 289 | min | TL | Fuzz in the main workspace forces nightly | **Adopted.** Separate fuzz workspace with pinned nightly; arrangement fuzz target in M1 |
| 290 | min | XD | Determinism and budget text duplicated in PLAN §6.1/§6.3 and drifting | **Adopted.** PLAN points to ENGINEERING §7/§8 |
| 291 | min | XD | Seed derivation differed between PLAN §3.2 and ENGINEERING | **Adopted.** `derive_key` formula in ARCHITECTURE §3 only |
| 292 | maj | UX | UI showed features of every milestone at once | **Adopted.** Per-milestone scope table + `since` per form (UI §3.4) |
| 293 | maj | UX | The job "ends at the SVG"; no help cutting in LightBurn | **Adopted.** "Cut it" panel in Export (UI §4.6) |
| 294 | maj | UX | No crash recovery flow | **Adopted.** Recovery dialog, 7-day retention, title-bar note (UI §4.9) |
| 295 | maj | UX | Personalised as a form duplicated every form | **Adopted.** Pattern source in every form (UI §3.3) |
| 296 | maj | UX | Lamp shade defaulted to a 3D view that ships later | **Adopted.** Flat + CPU 2D wrap in M2f; Wrapped 3D in M2c (UI §3.3; PLAN §5.0) |
| 297 | maj | UX | Calibration detours lost context | **Adopted.** Inline coupon prompts; return to Export with a diff; remembered skip |
| 298 | maj | UX | Jargon and inconsistent names (Build, adapter, flexure, P2/P3…) | **Adopted.** Naming pass (UI §3.1) + `GLOSSARY.md` |
| 299 | min | UX | Generic "Fix" buttons; no preview | **Adopted.** Named fixes with hover preview |
| 300 | min | UX | Missing preferences, empty/error states and learning layer | **Adopted.** UI §9 |
| 301 | min | UX | Cost shown by default; layer shortcuts stop at 9; LightBurn colour meanings hidden | **Adopted.** Cost opt-in; Alt+↑/↓; canvas legend |
| 302 | maj | EG | `egui_wants_keyboard_input()` is true for any focused widget: Space clicked buttons | **Adopted.** Gate on `text_edit_focused()`; canvas takes focus for Space-pan |
| 303 | maj | EG | `screen_rect`, `style_mut` theme calls are gone/incomplete in 0.37 | **Adopted.** `content_rect`, `style_of`/`set_theme`; theme writes both styles |
| 304 | maj | EG | egui-phosphor 0.14 pins egui 0.36 | **Adopted.** Vendor Phosphor after Inter in the family list |
| 305 | maj | EG | Canvas items invisible to screen readers | **Adopted.** `accessibility_parent` + `interact` pattern, verified in kittest (UI §7) |
| 306 | min | EG | "egui doesn't hint fonts" was wrong | **Adopted.** Corrected; 14 pt kept for readability |
| 307 | min | EG | egui-notify lacks actions and uses emoji | **Adopted.** Own toast on `egui::Area`; palette on `egui::Modal` + nucleo-matcher |
| 308 | min | EG | Focus shown as `active` style only | **Adopted.** Custom focus ring; widget state table |
| 309 | min | EG | Dropped files, DPI changes, IME, missing theme mappings (`extreme_bg_color`, hint) unspecified | **Adopted.** UI §4.10, §5, §6, §7 |
| 310 | min | EG | Perf budget lines duplicated in UI_DESIGN | **Adopted.** Moved to ENGINEERING §7 |

## Round 16 — in-depth review of the full document set (ARCHITECTURE v1, ENGINEERING v3, UI_DESIGN v3, PLAN v3.17, M0_TASKS v1)
Reviewers:
- **AR**: Rust architecture (implementability, determinism, tooling claims checked by web search)
- **UX**: walkthroughs of six tasks (first cut, tile set, cone shade, inlay coaster, sound wave, crash recovery) + contrast recomputation
- **SD**: scope and delivery (milestones, M0, acceptance, risks, process, changelog policy)
- **CD**: cross-document consistency audit (46 findings)

**Owner decisions (after the reviews):**
- **Layered patterns and the GUI first; accuracy matters more than speed.** The milestone order is kept, so SD's "products first" re-slicing was declined.
- **Tile sets deprioritised** (leaning wall art) and moved to M3a.
- **Lamp shades: pendant + table E26, LED puck/strip.**
- **One more full round (17) before the plan freezes.**
- **A detailed changelog** once building starts (ENGINEERING §11.1).

Result: ARCHITECTURE v2, ADR-0001–0006 amended + ADR-0007 (proposed), ENGINEERING v4, UI_DESIGN v4, PLAN v3.18, M0_TASKS v2, GLOSSARY v2.

| # | Sev | From | Finding | Disposition |
|---|---|---|---|---|
| 311 | crit | AR | Clean ran after Construct, so it could erase tabs or thicken jig notches | **Adopted.** S4 Clean → S6 Construct (validated, never cleaned) (ARCH §4) |
| 312 | crit | SD | Owner priorities wait behind four milestones; proposed products-first re-slice | **Declined by owner** (layered + GUI first, accuracy over speed). Kept: physical exit per milestone, SemVer mapping |
| 313 | crit | SD | M1 is large with no usable output | **Partly adopted.** M1 keeps the full engine (accuracy) but gains a physical exit (0.1.0 CLI pieces) |
| 314 | crit | UX | No file commands (Save, Open, Close, Preferences) | **Adopted.** Project menu + shortcuts (UI §3.2, §5) |
| 315 | crit | UX | Most M2a screens had no layout | **Adopted.** Home, calibration results, Job setup, issue drawer, prompts, Make, recovery (UI §3.5–§3.9, §4) |
| 316 | crit | UX | Export both a tab and a dialog | **Adopted.** Export is a tab; Ctrl E switches; target from the laser profile (UI §4.6) |
| 317 | maj | AR | The SVG writer and adapters were in the IO crate the engine can't use | **Adopted.** New pure `ll-export` crate (ADR-0001) |
| 318 | maj | AR | LOD not in cache keys; coarse stragglers could replace full results | **Adopted.** LOD in every key; updates ordered by (rev, lod); export/full validation accept Full only |
| 319 | maj | AR | No refit/snap stage; written geometry never validated; export not gated on checks | **Adopted.** S7 Finalize; S13 Export gate (complete checks, zero errors, all notes acked) |
| 320 | maj | AR | Full-validation key omitted thresholds | **Adopted.** S10 key includes S1 key, layer role, validator params, halo |
| 321 | maj | AR/CD | Cache store contradicted itself (lists, API, per-pool split) | **Adopted.** One byte-weighted cache owned by the coordinator; workers never touch it; cached-stage list in one place |
| 322 | maj | AR/CD | Cross-layer dependencies understated; hand-written invalidation incomplete | **Adopted.** Invalidation derived from the DAG + key-completeness property test; labels read U_i |
| 323 | maj | AR/SD | ENGINE_VERSION blind to our own code; versions unreadable | **Adopted.** Engine fingerprint (crate versions + all STAGE_VERSIONs + RNG), build id on persisted data, CI check golden ↔ STAGE_VERSION; three version axes (ARCH §10) |
| 324 | maj | AR | Autosave rewrote the whole geometry cache inside the zip | **Adopted.** Autosave writes the model only to a recovery sidecar; geometry cache outside the file; export never uses persisted geometry |
| 325 | maj | AR | Acks and starred history were undoable | **Adopted.** `Document { project, acks, history }` (ADR-0005) |
| 326 | maj | AR | Supervisor couldn't recover coordinator state; cache mutex poisoning; no clock | **Adopted.** Per-message `catch_unwind` with rollback, safe mode, no cache lock, `Tick` intents |
| 327 | maj | AR | Rev semantics underspecified (undo, no-op edits) | **Adopted.** Strictly increasing rev on every committed root; `applied_edit_seq` echo |
| 328 | maj | AR | i_overlay 9.x integer API not confirmed by search (8.0.0 seen) | **Adopted.** T9 confirms and records in ADR-0003; pre-decided integer-inset fallback |
| 329 | maj | SD | Schemas frozen before any product used them | **Adopted.** Versioned from M1, frozen at 1.0; pre-1.0 opens current + previous minor |
| 330 | maj | SD | Version labels weren't a version scheme | **Adopted.** SemVer table in PLAN §12; codenames never versions (ENGINEERING §12) |
| 331 | maj | SD | Changelog undefined | **Adopted.** ENGINEERING §11.1: Keep a Changelog, "Cut output" first, release header with formats/engine, CI enforcement, M0 T12 |
| 332 | maj | SD | T3 (SVG writer) ran before T5 (LightBurn import spike) | **Adopted.** T5 first with hand-written fixtures; ADR-0007 decided by it |
| 333 | maj | SD/CD | Profile format JSON vs RON; T7 wrote instance values into built-ins | **Adopted.** RON everywhere; instance fixture + user profile dir; class seed only for general values |
| 334 | maj | SD | Lamp-shade fire/electrical safety missing | **Adopted.** LED-only, bulb profiles, HARD clearance check, ventilation note, assembly-sheet warning (PLAN §5.0, §14) |
| 335 | maj | SD | Physical unknowns (bend, inlay fit) pushed late | **Adopted.** T8b bend + T8c inlay ladder in M0 |
| 336 | maj | SD | Process risks missing (capacity, planning paralysis, AI oracle, deps, signing) | **Adopted.** PLAN §14 rows; cargo-mutants + independent oracles (ENGINEERING §9); freeze after round 17 |
| 337 | maj | SD | Open questions didn't block anything; blocking ones missing | **Adopted.** PLAN §15 table with "needed by" |
| 338 | maj | SD/CD | Branching, cadence and signing unspecified/contradictory | **Adopted.** Trunk-based, squash, Conventional titles, annotated tags; sign only when the secret exists |
| 339 | maj | SD | Acceptance not measurable by one person | **Adopted.** Criterion-by-milestone, A/B advisory pre-1.0, re-cuts driven by "Cut output", feeler gauge, Stellarium fixture, CO₂/K40 property-tested only pre-1.0 |
| 340 | maj | UX | First cut was a 3-sheet uncalibrated job | **Adopted.** "Your first cut": test cut → ornament → mandala; Cut-it step 0 checklist; template guide |
| 341 | maj | UX/CD | Several items ignored `since` (inlay sample, Text, printer step, drop routes, $32 for all) | **Adopted.** `since` on everything; $32 GRBL only |
| 342 | maj | UX/CD | Scope table missing PLAN items and M3a/M3b | **Adopted.** UI §3.4 rewritten |
| 343 | maj | UX/CD | Assembly sheet PDF vs HTML; file names differ | **Adopted.** HTML (opens in browser); one filename pattern |
| 344 | maj | UX | Cone shade can't be cut from one 12″ sheet; no mount/bulb controls | **Adopted.** Auto panel count, seam, mounts, bulb profiles, live clearance |
| 345 | maj | UX | Tile-set spec unusable | **Adopted** (for M3a). Edge, count with ratio, wall-art vs puzzle use |
| 346 | maj | UX | Inlay calibration flow ambiguous | **Adopted.** Per-wood + pair banner, pocket/insert choice, backer, pending tests on Home |
| 347 | maj | UX | Canvas, primary-button and light-theme contrast failures | **Adopted.** Dual-ring canvas outlines, pin discs, `text.on_accent`, selection bg, light tokens re-measured on panel and canvas |
| 348 | maj | UX | Breakpoint test configs never showed the full layout; rails undefined | **Adopted.** Rail spec, 1536 pt config, minimum window |
| 349 | maj | UX | ViewModel couldn't drive the screens | **Adopted.** ViewModel fields + `PreviewFix` + pending map (ARCH §6, §12) |
| 350 | maj | UX | Sound-wave walkthrough failed | **Adopted** (for M2p). iPhone hint, section spec, errors, playback decision at M2p |
| 351 | maj | UX | Recovery edge cases | **Adopted.** Untitled rows, crash-loop escape, worker-failure toast, safe-mode banner |
| 352 | maj | UX | Visual Tab order infeasible in egui; hover-only affordances; toast timing | **Adopted.** F6 regions; focus shows previews/locks; toasts pause; live region [V] |
| 353 | maj | UX | Ctrl +/− scaled the UI | **Adopted.** Built-in keyboard zoom off; canvas zoom/fit/pan keys; UI scale on Ctrl Shift |
| 354 | min | AR | Two seed formulas; no length framing; `inst:N` | **Adopted.** One canonical length-prefixed encoding in ARCH §3; ordinal explained |
| 355 | min | AR | No concrete RNG | **Adopted.** Own SplitMix64 + Xoshiro256** with vectors |
| 356 | min | AR | `mul_add` and other hash types not banned | **Adopted.** ENGINEERING §3 |
| 357 | min | AR | Substring purity grep weak | **Adopted.** clippy path bans on fs/env/process/net; `build.rs` exempt |
| 358 | min | AR/CD | `resolver` under `[workspace.package]` | **Adopted.** |
| 359 | min | AR/CD | MPL-2.0 and 0BSD not handled in deny | **Adopted.** Per-crate MPL exceptions; 0BSD allowed |
| 360 | min | AR | gungraun gate underspecified | **Adopted.** Flags, missing-base rule, nightly vs last release; version pinned in T10 |
| 361 | min | AR | Background priority mechanism | **Adopted.** Shell-injected `spawn_handler` (`thread-priority`) |
| 362 | min | AR | Memory budget had no headroom | **Adopted.** S2 counted; default 1.5 GB ≈ 2× working set |
| 363 | min | AR | Skeleton missing about.toml, .cargo/config.toml, fuzz toolchain | **Adopted.** M0 skeleton |
| 364 | min | AR/SD | M0 exit criterion vacuous | **Adopted.** Named blocking [V]s |
| 365 | min | AR | Windows atomic rename fragile | **Adopted.** Retries + kept temp + toast |
| 366 | min | SD | Built-ins/adapters for untestable machines | **Adopted.** CO₂ as documented example pre-1.0 |
| 367 | min | SD | Stale product framing (§1, §2) | **Adopted.** |
| 368 | min | SD | General fire/unattended notice | **Adopted.** Cut-it step 0, assembly sheet, PLAN §14 |
| 369 | min | UX | Wording vs GLOSSARY ("coupon", "finish group", severity words) | **Adopted.** GLOSSARY "UI word" column |
| 370 | min | UX | Wireframe vs text mismatches | **Adopted.** Canvas mode control, Variations button, section rename, progress in status bar |
| 371 | min | UX | First-run sheet fields | **Adopted.** |
| 372 | min | UX | Two histories unclear | **Adopted.** Strip = shuffles/variations; undo = all edits |
| 373 | min | UX | Shortcuts in non-layer forms; "?" layout-dependent | **Adopted.** Per-form maps; F1 |
| 374 | min | UX | Units and locale formatting | **Adopted.** Units rule; `custom_formatter`/`custom_parser` |
| 375 | min | CD | 46 cross-reference, naming, milestone and version inconsistencies (RESEARCH §16 → §4, ll-pattern, lavapipe, glow fallback text, Merkle wording, ll-mesh scope, crate list in M0, `stock_by_group`, ADR dates, versions table, nextest profile, orphaned files, onboarding order…) | **Adopted.** All fixed in place; orphaned files now created by M0 tasks |

Note: section references in rounds ≤ 15 point to superseded document versions.

### Owner answers after round 16 (recorded in PLAN v3.18, M0_TASKS v2)
- **Laser:** Atomstack 20 W diode with air assist. The exact model and bed size are confirmed at T7. The 20 W models are listed at 400 × 400 mm; the controller is the LaserBox ESP32 (MKS DLC32-based, GRBL-like); air assist is usually switched by hand.
- **LightBurn:** latest release; the exact version is recorded at T5.
- **Woods:** mahogany, cherry, walnut, oak, padauk, purpleheart and basswood. The inlay pair varies, so fit is stored per (wood pair, laser). Species seed table added in PLAN §10. Padauk and purpleheart are flagged as sensitisers, with a ventilation note in Cut it.
- **Nightly builds:** declined; removed from nightly CI.
- **PC specs:** still open. This session has no access to the owner's computer, so PLAN §15 gives a PowerShell command to collect them.
- **Follow-up:** the laser is an **Atomstack A20 Pro** (bed size measured at T7, since listings conflict); **all woods are solid hardwood**. PC specs are still unavailable: no computer is attached to this session.
- **PC specs (partial):** i7-9750H laptop with Intel UHD 630 + RTX 2070 (hybrid graphics), recorded in `REFERENCE_MACHINE.md`. Consequences: laptop budget-measurement protocol, a GPU preference setting, and the UHD 630 as the integrated-GPU preview target. RAM, OS and display are still to record.

## Round 17 — final review before the freeze
Reviewers:
- **AR**: Rust architecture verification (stage table, cache, cancellation, formats, encoding, IO bans; clippy behaviour checked against its docs)
- **UX**: UI buildability for M2a (four walkthroughs; egui 0.37 claims checked against the egui, egui-wgpu and accesskit sources; contrast recomputed)
- **FB**: fabrication accuracy (kerf measurement, solid hardwood, inlay, lamp shades, stacks, test cuts, safety)
- **CD**: cross-document consistency and process readiness (50 findings; drafted the initial CHANGELOG.md)

Owner context: Atomstack A20 Pro, solid hardwood boards (mahogany, cherry, walnut, oak, padauk, purpleheart, basswood), i7-9750H with UHD 630 + RTX 2070. **The default stock stays 12"×12" 3 mm ply** (the owner's earlier statement), with hardwood boards as extra stock. A UX suggestion to make hardwood the default was not adopted.

| # | Sev | From | Finding | Disposition |
|---|---|---|---|---|
| 376 | crit | AR | Export gate read only background issues; construction, connectivity, nest and profile errors could pass | **Adopted.** Complete Full-LOD issue set from all producers + S10b ValidateLayer + linter on final bytes; `IssueCode::producer()` test (ARCH §3, §4) |
| 377 | crit | UX | No control map or shell state; ~40% of M2a widgets unbacked | **Adopted.** Full Edit/Intent lists, `MakeOptions`, locks, `ShellState` (ARCH §3, §12.1); control map (UI §10.1) |
| 378 | crit | UX | The guided test cut had no screen; first-cut steps undefined | **Adopted.** UI §3.6a; card rules in §3.5 |
| 379 | crit | FB | Check square can't give kerf_top with calipers | **Adopted.** Part + hole pair, kerf comb, feeler set (PLAN §6.1; M0 T4/T7; UI §3.6) |
| 380 | maj | AR | Spaced hidden area not eroded for viewing angle; recursion unsafe | **Adopted.** Non-recursive H_i in S5; labels and pins read H_i |
| 381 | maj | AR | Key-completeness test too weak | **Adopted.** Keys derived from each stage's `Inputs`; per-stage property test |
| 382 | maj | AR | Scope-wide cancellation starved other layers | **Adopted.** Per-key tokens + demand set |
| 383 | maj | AR/CD | Newer formats "always open"; 1.0 promise undefined; PATCH format bumps | **Adopted.** Parse-or-message, export blocked; MIN_READABLE_FORMAT; bumps only in MINOR; 0.4.0+ formats open within a MAJOR (ARCH §10, ADR-0006, ENG §12) |
| 384 | maj | AR | Issues topic overwritten between quick and tile results; duplicate IDs | **Adopted.** IssueSet per (layer, rev), dedup, completeness |
| 385 | maj | AR | Canonical encoding underspecified (enum ordinals) | **Adopted.** Stable u16 tags, framing rules, CANON_VERSION |
| 386 | maj | AR | `std::fs::*` can't be globbed in clippy; Path/OpenOptions/env gaps | **Adopted.** Enumerated lists, `allow-invalid`, lint canary, HashMap never exempted |
| 387 | maj | AR | Coordinator responsiveness unspecified | **Adopted.** One inbound channel, ≤ 1 ms per message, tile hashing in workers, drop thread |
| 388 | maj | AR/CD | T1 needed T12's xtasks | **Adopted.** Stubs in T1; T12 runs second |
| 389 | maj | FB | Kerf not separated by op class | **Adopted.** Kerf per (material, inner/release); inlay inserts on the inner pass count |
| 390 | maj | FB | Diode X/Y kerf confused with grain | **Adopted.** Board cut twice turned 90°; kerf_x/kerf_y; per-direction offset above 0.03 mm |
| 391 | maj | FB | Neck rule had no grain term | **Adopted.** w_req(θ) with grain factor a |
| 392 | maj | FB | Solid-wood seasonal movement unmodelled | **Adopted.** Shared grain axis advisory, movement warning, glue band, acclimation text, 0.4 mm solid-wood clearance |
| 393 | maj | FB | One jig ring can't register a 21 mm stack | **Adopted.** Registration pins primary + stacked/L fences |
| 394 | maj | FB | Pre-seal defeats glue | **Adopted.** Glue-zone engrave on non-front layers; scuff fallback |
| 395 | maj | FB | Lace-only bending claim wrong for 3 mm | **Adopted.** R ≥ t/(2·ε_allow); never across grain; prisms default for solid wood |
| 396 | maj | FB | Development radius undefined | **Adopted.** Inner radius from ring, mid-surface development; seam gap ≤ 0.5 mm acceptance |
| 397 | maj | FB | Flexures validated only on ply; formula's t ambiguous | **Adopted.** T8b on ply + basswood + walnut, both grain orientations, formers; t = min(link, sheet); dense species hard-warned |
| 398 | maj | FB | Inlay formula single kerf; ladder range too narrow | **Adopted.** Per-species k; ladder −0.10…+0.15 twice each; feeler ≤ 1 mm; corner floor 0.3 mm |
| 399 | maj | FB | No per-species kerf/char/speed seeds | **Adopted.** Density-class seed table (PLAN §10) |
| 400 | maj | FB | Safety incomplete (more sensitisers, glasses, extinguisher; rho_max gate never fired) | **Adopted.** Sensitiser flags on walnut/mahogany/oak too; step 0 always lists glasses/vent/extinguisher/tray; uncalibrated dense lace needs acknowledgement |
| 401 | maj | UX | Results form couldn't fill the profile; no grain rows | **Adopted.** Six rows + mapping table (UI §3.6) |
| 402 | maj | UX | No M2a Export/Make layout | **Adopted.** UI §4.5, §4.6 |
| 403 | maj | UX | No per-sheet LightBurn settings | **Adopted.** Speed × passes per LightBurn layer in every Cut it step |
| 404 | maj | UX | Shuffle/locks/bands/history undefined | **Adopted.** UI §4.3 |
| 405 | maj | UX | "Cut as is" not reversible | **Adopted.** `Unack`, Checked group, Undo-check toast |
| 406 | maj | UX | Ctrl + vs Ctrl Shift + collide | **Adopted.** UI scale on Ctrl Alt, consumed first |
| 407 | maj | UX | egui arrow/Esc/Space handling breaks the canvas model | **Adopted.** Focus-lock filter, Space consumed over canvas, RegionRegistry, no focus on hover |
| 408 | maj | UX | GPU default wakes the RTX | **Adopted.** Automatic = PowerPreference::None; explicit adapter choice; restart note |
| 409 | maj | UX/CD | Grain direction absent; ply/hardwood descriptions inconsistent | **Adopted.** Grain in first run, Job setup, nesting, Make; ply default + hardwood boards (PLAN §2, §10) |
| 410 | maj | UX | Second window could discard a live autosave | **Adopted.** Heartbeat locks; open-elsewhere prompt |
| 411 | maj | CD | Leftover v1 labels; tile sources in M2f; BOM in ll-io; formats "freeze" | **Adopted.** |
| 412 | maj | CD | Changelog job name, revert/scope rules, geometry-crate and profile triggers | **Adopted.** ENG §11.1 |
| 413 | maj | CD | `just release` committed to protected main; no version source | **Adopted.** Release PR + `just tag`; `[workspace.package] version` |
| 414 | maj | CD | Seeded changelog entry failed its own audience test | **Adopted.** Initial CHANGELOG.md text in ENG §11.1 |
| 415 | min | AR | check-stage-versions false positives | **Adopted.** Existing goldens only; fingerprinted crate bumps excuse |
| 416 | min | AR | Fingerprint inputs and build id staleness | **Adopted.** Runtime fingerprint, GEOMETRY_CRATES list, .git/HEAD, no persisted cache for dirty/debug builds |
| 417 | min | AR | Invalidation example wrong; serial chain cost | **Adopted.** Corrected; chain latency budget after M1 |
| 418 | min | AR | Panic rollback details | **Adopted.** Clear cache, roll back to last rev'd root, EditAck failed |
| 419 | min | AR | PreviewFix untagged | **Adopted.** base_rev, "approximate", resolved only after Full |
| 420 | min | AR | RNG vectors from own code; sampling unspecified | **Adopted.** Vigna reference vectors; below/range/shuffle fixed |
| 421 | min | AR | S10/S15 key rows | **Adopted.** |
| 422 | min | AR | Version data in SVG bytes would break goldens | **Adopted.** Only in exports.ron and the assembly sheet |
| 423 | min | AR | T3 exit circular | **Adopted.** |
| 424 | min | AR | Finalize could move construction features | **Adopted.** `exact` features only snapped |
| 425 | min | FB | One-sided sealing cups lace; hold-down unquantified; lamp clearance scope; front-kerf double count; inlay glue-up | **Adopted.** PLAN §5.0, §6.1, §7.4 |
| 426 | min | FB | Solid boards are narrow | **Adopted.** Board stock kind with required width |
| 427 | min | UX | Save/close details | **Adopted.** Title marker, Untitled save, close interception |
| 428 | min | UX/CD | Wording ("Form", "cut test", "Cut anyway", wall) | **Adopted.** Piece type, test cut, Use estimates, min width |
| 429 | min | UX/CD | `since` mismatches | **Adopted.** UI §3.4, §9 |
| 430 | min | UX | field.border on raised, light-theme gaps, wood ring contrast, focus on cyan | **Adopted.** #767B85; ring rule on all woods; 2 pt gap |
| 431 | min | UX | egui 0.37 facts (Panel, fn ui, live regions) | **Adopted.** UI §5, §10 |
| 432 | min | UX | Sensitiser and air-assist hard-coded | **Adopted.** `{Wood}` copy; `air_assist_control` |
| 433 | min | CD | Remaining reference, number, glossary, CI-trigger, justfile and task-numbering fixes (#1–6, 11–12, 15–16, 18–22, 24–32, 35–36, 38, 41–44, 46–50) | **Adopted.** In place |

### Freeze record
The plan freezes at these document versions. Implementation (M0) starts from them, and later changes go through ADRs or GitHub issues:

| Document | Version |
|---|---|
| PLAN.md | v3.19 |
| ARCHITECTURE.md | v3 |
| ENGINEERING.md | v5 |
| UI_DESIGN.md | v4.1 |
| M0_TASKS.md | v3 |
| GLOSSARY.md | v3 |
| ADRs | 0001–0006 accepted; 0007 proposed (decided by T5) |
| REFERENCE_MACHINE.md | partial; completed in T10 |

Still open (tracked in M0, not blocking the freeze):
- the i_overlay version and integer API (T9)
- the SVG curve policy (T5, ADR-0007)
- measured kerf (T7)
- reference-machine RAM, OS and display (T10)

### Owner decision, 2026-11-22
- **No LightBurn template:** the owner sets up LightBurn layers, cut and engrave settings himself. The template requirement is dropped from M0 T5, ADR-0007 and the "Cut it" panel. The app still shows per-sheet speed and passes from calibration as information, and reminds once that layer 00 needs Fill mode and optimisation must be off.
