# Tests to come back to

A running checklist of tests that are still open. Tick a box when the result is recorded where the line says. Physical results always also get a row in [acceptance/LOG.md](acceptance/LOG.md) with a photo.

Last updated: 2026-11-24.

## 1. Workshop tests (owner, on the A20 Pro)

Generate each file with the command shown, then in LightBurn turn optimisation off and set kerf offset 0 on every layer.

### M0 calibration (do these first: their numbers feed everything else)
- [ ] **T7 mini test cut**: `ll-cli test-cut mini`
  - [ ] on 3 mm ply, grain left ↔ right
  - [ ] on 3 mm ply, turned 90°
  - [ ] on each hardwood you plan to use for T8b/T8c (both orientations)
  - Record: kerf top and bottom per cut type (outer square P_b, hole H_t from the top, hole H_b from the back), kerf comb readings, through-cut speed × passes from the serpentine, smallest wall and bridge along and across the grain, smallest hole that drops out, char halo, laser model (V1/V2), measured bed size, firmware, how air assist is switched.
  - Where: in the app, Design → Enter test-cut results (same rows, live before → after); or run `ll-cli test-cut form`, fill in the sheet it writes (mm; leave blank what you didn't measure), then `ll-cli test-cut results ll-test-cut-results.txt --material ply-3mm-20w` (or `walnut-3mm-20w`, etc.). It shows each value before → after and saves the material, marked tested, to your profile folder; add `--dry-run` to only look. Or send me the numbers and I'll do it. Also add a row to LOG.md.
- [ ] **T7+ full test cut extras** (after T7, once per wood): `ll-cli test-cut extras`, on a 300 × 300 mm sheet square on the bed's corner.
  - Record: the snuggest pin hole (Ø3.0–3.3) for your dowel; the smallest tiny hole that dropped out on bare and on sealed wood, and how long weeding took; the sharpest spike with a clean tip; the smallest readable digits; whether glue squeezed into the glue strips' holes; the stopwatch time for the whole sheet (then `ll-cli time-calibrate`); the thickness at the square's 4 corners; any doubled edge on the drift squares in the far corners.
  - Where: send me the numbers; the pin hole, spike angle and label size become profile values.
- [ ] **T6 LightBurn palette**: write down the colours LightBurn shows for layers 05–28 and the tool layers T1 and T2 (Cuts/Layers panel; the forum says T1 #F36926, T2 #0C96D9). Where: RESEARCH §4. T1 unlocks a never-fired sheet outline in exported files.
- [ ] **T8b bend test**: `ll-cli test-cut bend`
  - [ ] 3 mm ply  - [ ] basswood  - [ ] walnut  - [ ] cherry (if possible)
  - Record per panel: the smallest former radius it survives after 10 bends and a 24 h hold with no cracks; note brittle char. Where: `docs/spikes/M0-bend.md`.
- [ ] **T8c inlay fit ladder** (after T7 on both woods): `ll-cli test-cut inlay-pockets --kerf K` and `ll-cli test-cut inlay-inserts --kerf K`, K = that wood's kerf, (top + bottom) / 2
  - Record: the first column where both copies press in by hand and a 0.10 mm feeler goes in no more than 1 mm at all 4 sides; insert and board thickness. Where: `docs/spikes/M0-inlay.md`.
- [ ] **T8 (optional)**: coated acrylic engrave coupon. Go/no-go for edge-lit on a diode.

### M1 exit pieces (cut with zero knife fixes)
Regenerate both with your T7 kerf first (`--kerf K`), or `--material walnut-3mm-20w` etc. for a hardwood; until then they use the 3 mm ply seed (0.17 mm). `ll-cli profiles` lists the materials.
- [ ] **Lace ornament**: `ll-cli ornament`. Use a file made on or after 2026-11-23 (older ones have the arc bumps).
  - Check: every hole drops out, no burnt-through walls, outer size 70.0 mm ± 0.1, hang hole takes a cord.
- [ ] **2-layer spaced stack**: `ll-cli stack`
  - Check: all parts drop out; spacers sit fully inside the scored circles; with the front glued on, no spacer is visible from the front, even tilted about 30°; hang holes line up; the gap measures 6 mm (2 × stock thickness).

### M2a acceptance piece
- [ ] **7-layer spaced mandala**: `ll-cli mandala --out-dir DIR` (7 sheets of 12″ ply, about 3 s to generate).
  - Check: every hole drops out on every layer; layers stack with hang holes aligned; spacers hidden from the front (also tilted about 30°); each layer shows through the windows in front of it; note any warping and the total cut time per sheet.
- [ ] **Micro-tab strength** (optional): cut one layer with `--tabs` (e.g. `ll-cli mandala --layers 3 --diameter 160 --tabs`, the back sheet). Check: the layer stays put through the outline passes, and the tabs cut cleanly with a knife. Tell me if they're too weak (it dropped) or too strong (hard to cut), and I'll adjust the 0.4 mm.
- [ ] **Time one sheet** (whenever you cut any mandala sheet): note the minutes the assembly sheet estimated for that file, LightBurn's preview time for it, and your stopwatch time from Start to done. Three numbers. Enter the first and last with `ll-cli time-calibrate --estimated MIN --actual MIN` (or the app's Preferences) and every later estimate is corrected; send me LightBurn's number too, to tune the time model (acceleration, corner speed, streaming rate).
- [ ] **Glued stack pin fit** (optional, cheaper): `ll-cli mandala --style aligned --assembly glued --layers 3 --diameter 160 --out-dir DIR` (3 small sheets; the aligned style is the one made for gluing).
  - Check: a 3 mm dowel or brass rod goes through the pin holes of layers 1–2 snugly (not loose, no forcing; note which); the layers only fit one way round; the pins don't show from the front. Tell me the fit and I'll adjust the 3.1 mm hole size.

  - Optional: add `--fence` and check that each layer drops into the stacked rings without forcing and without rattling (one kerf of clearance).
  - Also check: the glue-zone engrave (black, layer 00) is light enough to just bare the wood and not mark it deeply; tell me the power and speed you used.
### M2f acceptance pieces (after T8b and T8c)
- [ ] **Inlay coaster** (PLAN §13.5): `ll-cli inlay --svg motif.svg --size 60 --board-round 100 --ground ply-3mm-20w --insert walnut-3mm-20w --gap G --backer --out-dir DIR`, G your T8c gap (or the app's Inlay… window).
  - Check: every insert presses in by hand after flipping it face down; a 0.10 mm feeler gauge doesn't enter the seam at 4 points; sharp points and narrow notches kept their shape. Tell me the gap and any insert that was loose or wouldn't go in.
- [ ] **200 mm cylinder shade**: `ll-cli lamp --diameter 200 --height 180 --bulb A19 --out-dir DIR` (5 sheets), with your T8b link width (`--link`).
  - Check: each panel bends round without a cracked link; the panels' ends meet with a seam gap ≤ 0.5 mm; the rings sit inside the solid bands; the E26 shade ring passes through the bottom ring's hole snugly (measure it first: the default is 30 mm). Note the bulb you fit and its distance to the wood (the command prints what it should be).
- [ ] **Frustum shade (multi-panel)**: `ll-cli lamp --diameter 260 --top-diameter 160 --height 180 --out-dir DIR` (3 sector panels).
  - Check: the sectors close into the cone with a seam gap ≤ 0.5 mm at the top and the bottom (a gap only at one end means the slant or radii are off: measure both and tell me); both rings fit their ends.
- [ ] **Optional**:
  - A `--sides 6` prism with `--window-svg`: the folds turn without cracking at the 20 mm fold radius, and the windows stay flat and undistorted.
  - `--seam fingers` on a cylinder: the fingers press together without forcing and without a gap.
  - `--mount harp`: the 7 mm hole fits your harp's finial stud.

### M2p pieces
- [ ] **Sound wave**: `ll-cli soundwave --audio YOUR-MEMO.m4a --out wave.svg` (or the app's Sound wave… window) from a real 10 s voice memo. Check: every bar stays attached and none snaps when handled; the hang holes take a cord. Tell me if the bars look too busy or too sparse (`--bars`, `--gamma`).
- [ ] **Star map**: with the BSC5 `catalog` file, `ll-cli starmap --catalog catalog --date … --time … --tz … --lat … --lon … --out sky.svg` for a night you can check against Stellarium or a planisphere. Check: the Plough / Orion etc. sit where the app's sky shows them (north up, east left); the smallest holes drop out; the dots read as stars. Tell me the smallest hole that dropped out.
- [ ] **Name sign** (optional): `ll-cli sign --text "YOUR NAME" --height 25 --out sign.svg` on a 12″ sheet. Check: every stencil bridge survives cutting and handling; the counters (O, B, e) stay put; the letters read clearly from across a room. Tell me the smallest capital height that still cut cleanly.
- [ ] **Named ornaments** (optional): a CSV of a few names, `ll-cli ornament --names names.csv --diameter 70 --out named.svg`. Check: the engraved names are readable at that size and sit inside the rim; tell me the power and speed you engraved them at.

### M2c checks (on your PC)
- [ ] **3D view speed**: open the 7-layer spaced mandala sample, choose **3D**, and turn it by dragging for a few seconds. Hold the mouse over the caption under the picture once you let go and note the "ms a frame" (under 33 ms is the plan's 30 frames a second). Tell me the number and your graphics card (or "Intel/AMD built-in").
- [ ] **Mock-up**: **Save picture** in the 3D view of your first cut piece. Would you show it, or gift it with the piece? Tell me what looks wrong (wood colour, char, shadows, light).
- [ ] **Tile panel (M3a)**: cut `ll-cli tiles --size 150 --edge 30` on scrap ply. Do the shared edges cut through in your normal cut passes, and do the tiles drop back into the frame with even hairline gaps? Tell me the gap you see (a feeler gauge or "hair"/"paper"), and whether any tile shifted during the cut.
- [ ] **Lamp at night**: when your first lamp shade is built, light it in a dark room 50 cm from a wall and compare it with **At night** in the app's Lamp shade (or `ll-cli lamp … --mockup`, with `--clear-bulb` if your bulb is clear). Is the light on the wall about as soft, and as bright, as the preview's? Say "sharper", "softer", "brighter" or "dimmer", and the bulb you used.
- [ ] **Smoke stain**: hold a cut layer next to the 3D view of it (zoomed in on a few holes). Is the tan halo round the cuts about as wide and as dark as on your wood? Say "wider", "narrower", "darker" or "lighter", and whether you sealed or masked first.

## 2. Automated tests still to write (developer)

Planned in ARCHITECTURE/ENGINEERING but not written yet. Each lands with the code it covers.

- [x] **Key completeness** (`ll-engine` `key_completeness`): profile, band parameter, band seed, gap, assembly and outline changes move exactly the expected stage keys; layer role, make options and ids move none; no two stage instances share a key. Extend the table with each new model field or stage.
- [ ] **Stage DAG is acyclic** and the invalidation set is derived (`cargo xtask invalidation-report`).
- [x] **Arrangement fuzz target** (`fuzz/fuzz_targets/arrange.rs`: no crossings, no negative faces) and degenerate corpus as proptests (12-way vertices, collinear overlaps, clustering, near-tangent crossings, tangent and overlapping circles; faces tile their bound).
- [x] **Noding gates and budgets**: gungraun gates `node_lattice_30` and `node_voronoi_2k`; criterion budgets `node_lattice_100` (41 ms) and `node_voronoi_20k` (187 ms) in the cloud container, inside the 0.31 s budget (PLAN §3.1). Curved mandala gate: `ll-gen` `flower_of_life_200` (19 circles + bound, symbolic incidence). Still to do: confirm the budgets on the reference machine.
- [x] **7-layer chain latency budget**: `ll-engine` bench `chain`; budget ≤ 0.5 s Coarse / ≤ 1.0 s Full in ENGINEERING §7.1 (0.36 / 0.71 s here after ADR-0008). Re-measure on the reference machine at M1 exit.
- [x] **Coordinator ≤ 1 ms per message**: `ll-engine` bench `coordinator_message` on the 7-layer stack: an edit (key walk + scheduling + cancelled results) 35 µs; an undo or redo that publishes a full evaluation 62 µs. Measured by bench rather than a clock in the engine (the engine has none by design); re-check on the reference machine.
- [ ] **IssueSet**: dedup by `IssueId` across tile halos; ordering by (rev, lod, completeness).
- [x] **Cancellation**: per-key tokens, demand set; cancelled results re-schedule (checked before each stage starts; finer-grained checks inside long stages come with the arrangement).
- [x] **Recovery sidecar** round trip and crash recovery (ll-io): stale-lock rule, live windows, clean close, discard + 7-day prune.
- [~] **User profiles** load/save done; migration fixtures land with the first profile format bump.
- [x] **LightBurn adapter** golden file (`export::tests::the_stack_sheet_bytes_are_pinned`); Windows confirmation waits for CI.
- [x] **K40 merge-to-red** golden (`ll-export::adapter`).
- [x] **Mesh2D triangulation** (ll-mesh, i_triangle): exact area, holes open, deterministic.
- [x] **Acceptance suite** (PLAN §13.1): `ll-engine/tests/acceptance.rs`. Every mandala style (lace, rosette, vortex, glued aligned) × sizes 120–290 mm × 2–9 layers × ply, basswood, walnut and oak passes every Hard and Advisory check. A quick set runs with every test run; run the full matrix with `cargo nextest run --release -p ll-engine --test acceptance --run-ignored only`. Seeds come in when the families get random choices (all current recipes are seed-free).
