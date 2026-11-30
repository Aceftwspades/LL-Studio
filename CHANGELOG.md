# Changelog

All notable changes to LL Studio that a maker could notice are recorded here, in detail: what changed, where, why, and what to do about it. Developer-only changes (refactors, tests, CI, internal docs) live in the git history instead.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and LL Studio follows [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html): versions are `0.y.z` until 1.0, and pre-releases are tagged `-alpha.N` or `-beta.N`. Milestone names (M1, M2a, …) are never versions.

How to read a release:
- The line under each version heading lists the project and profile file formats, the engine fingerprint (also shown in About and on the assembly sheet) and the pipeline stages whose output changed.
- **Cut output** comes first: every change that makes the same project, seed and profile produce different geometry, which pieces are affected, and whether a re-cut or re-check is advised.
- **Files and profiles** comes last: file-format changes, migrations, and how older or newer files open.

Planning history (review rounds 1–17) is in [docs/REVIEW_LOG.md](docs/REVIEW_LOG.md) and is not repeated here.

## [Unreleased]
### Cut output
- **Finger-jointed lamp seams (`ll-cli lamp --seam fingers`, or "Finger-jointed seams" in the app).** On cylinders and prisms the panels' ends now interlock in a castellated joint instead of meeting over glued seam strips.
  - **Geometry:** an odd count of about 12 mm steps, reaching 4 mm into the next panel, so each panel's right end matches the next one's left end row for row. The outline is grown by the release kerf, so the fit is set by your kerf calibration.
  - **Seam strips and slots:** with fingers no strips are cut. The hinge slots move over to stay 7 mm from the notches.
  - **Frustums:** their ends are radial, so they keep seam strips; `--seam fingers` on one is refused.
- **Flexure stock rules for lamp shades (PLAN §5.0).**
  - **Brittle woods:** oak, padauk and purpleheart panels are refused until you acknowledge the risk after a passing T8b bend test (`--accept-flexure-risk`, or "Bend test passed in this wood" in the app). Once accepted, a warning stays in the steps.
  - **Solid wood:** gets a note to bend-test first and to lay the grain along the panels, so it runs round the shade and never across the bend. Cylinders and frustums also get a suggestion to use a prism instead.
  - **Thin links:** on a diode laser, links under 1.5 mm are warned, since the char takes about a quarter of a 1 mm link.
- **Inlay in the app.** Home has an **Inlay…** button that opens a window with the CLI's settings:
  - **Settings:** the motif SVG (type its path, or drop the file on the window); its size; a round or rectangular board with its corner; the ground and insert woods (the current laser's); the per-side gap from the T8c ladder; and the backer.
  - **Preview:** the ground board and the mirrored inserts are drawn at the same scale, with the errors, notes and glue-up guide. The result is recomputed only when a setting changes.
  - **Export:** writes the files to the export folder in your laser software's layout, and is off while there are errors.
- **Lamp shades in the app.** Home has a **Lamp shade…** button that opens a window with the CLI's settings:
  - **Settings:** cylinder, frustum or prism; sizes; sides and fold radius; height; link; mount (table socket ring, table harp, pendant, LED puck); bulb or puck size.
  - **Preview:** the wrap preview is drawn live beside them, with the summary, steps and errors, recomputed as you change a value. The kerf comes from the current wood.
  - **Export:** writes the panels and rings to the export folder in your laser software's file layout, plus `lamp_wrap-preview.svg`.
  - **Engine:** the generator moved from `ll-cli` to `ll-engine::lamp` so both use the same code. Its messages no longer name command-line options.
- **Lamp mounts (`ll-cli lamp --mount uno|harp|pendant|puck[:MM]`, PLAN §5.0).** `uno` is the default, the table lamp as before: an E26 socket's shade ring through the bottom ring's spider. `pendant` is the same as `--pendant`.
  - **harp:** puts the spider on the top ring with a 7 mm hole for the harp's 1/4-27 finial stud. The steps size the harp as the shade's height − 10 mm, in inches too, so the bottom edge just hides the saddle.
  - **puck:** seats a low-voltage LED puck (default 70 mm) on the bottom ring's hub, with an 8 mm cable hole and a 10 mm wall clearance in place of the bulb's 40 mm. When there's no room for the spider's windows round the puck, that ring is a solid disc, with a note.
  - **Holes:** each mount sets its own default centre hole; `--socket-hole` still overrides it.
  - **Bulb mounts:** a spider with no room for its windows is refused.
- **Lamp wrap preview (PLAN §5.0's CPU 2D wrap preview).** `ll-cli lamp` also writes `lamp_wrap-preview.svg`, a picture and not a cut file: the assembled shade seen from 25° above. Every slot, window and seam is mapped from the flat panels onto the mid-surface: round the circle for a cylinder; round the cone for a frustum, panel k turned by k·φ and θ = φ·R/r; and along the rounded polygon's flats and folds for a prism. The top rim is drawn whole, the bottom rim's back half dashed, and only the cuts on the front half are shown. It works for wide-top and narrow-top frustums and for pendants.
- **Lamp accuracy and ventilation.** Frustum panels now develop from the true mid-surface radii, r_in + t/(2·cos α) at the cone's half-angle α (PLAN §5.0), rather than r_in + t/2: a 260/160 × 180 mm shade's radii move by about 0.06 mm. Every shade also prints its top opening against the ventilation advisory (at least the bulb + 20 mm across; for a pendant, the spider's windows as one disc). It warns when the opening is short; with the hard 40 mm bulb clearance and 10 mm rings, that can't happen today.
- **Pendant lamps (`ll-cli lamp --pendant`).** The shade hangs from a pendant cord set: the socket spider goes on the top ring (the narrow end for a frustum such as `--diameter 240 --top-diameter 160`), and the open bottom ring carries the seam strips. The ring files are named for where they go, and the steps say how it hangs and that the spider's windows vent the heat.
- **Lamp windows (`ll-cli lamp --sides N --window-svg FILE [--window-size MM]`).** A motif from an SVG is cut through each whole flat of a prism shade. By default it is as large as fits, 6 mm clear of the folds and the bands, and each cut is shrunk by half the inner kerf so it ends at the motif's edge. Flats that hold a seam are left solid, and the summary says how many flats carry the window. Islands inside a window would fall out, so they are dropped and counted. A window too big for a flat is refused, with the largest that fits.
- **Prism lamp shades (`ll-cli lamp --sides N`, M2f).** A shade of 3 to 16 flat sides (`--diameter` across its corners) that folds on a hinge zone at each corner, with a fold radius at the ply's mid-plane set by `--fold-radius` (default 20 mm). The flats are solid. Each panel starts and ends mid-flat, over a seam strip, and holds as many corners as fit the sheet, shared out evenly. The unrolled length is exact (flats 2(a − r)·tan(π/N), folds r·2π/N, at the ply's middle). The rings are rounded polygons matching the shade's inside. The bulb clearance is measured to the flats. Too many sides for the size is refused, with what to change.
- **Frustum lamp shades (`ll-cli lamp --top-diameter MM`, M2f).** A shade narrower (or wider) at the top: each panel is an annular sector of the cone unrolled at the ply's mid-plane (slant √(H² + ΔR²), radii from the apex R = s·R_b/ΔR), the fewest panels whose box fits the sheet, nested with the shelf packer. The hinge slots run radially, spaced for the link at the narrow end, so links widen toward the wide end. Each end gets its own ring; the spider stays on the bottom ring; the bulb clearance and the tight-bend note use the narrower end.
- **Cylinder lamp shades (`ll-cli lamp`, M2f).** By default a 200 × 180 mm shade from 3 mm ply (`--diameter`, `--height`, `--material`).
  - **Panels:** the circumference, taken at the ply's mid-plane, is split into the fewest panels that fit the sheet: three of 206.3 mm for the default. Each panel's middle is a living hinge of staggered vertical slots, with the T8b bend test's pattern and link width (`--link`, default 1.5 mm), so it bends round the shade. Solid bands top and bottom glue to the rings, and solid ends glue to a seam strip behind each joint.
  - **Rings:** a top ring and a bottom ring hold it round, their outer edges the shade's inside. The bottom ring has a 3-spoke spider round the socket hole for an E26 lamp holder (`--socket-hole`, default 30 mm: measure yours).
  - **Bulb clearance:** a hard check (PLAN §5.0). `--bulb A19|A21|G25|G30|G40|MM` must have 40 mm of air to the wood all round; a shade too narrow is refused, with the size it needs.
  - **Steps:** the command prints the assembly steps and the electrical notes (LED bulbs only, a certified cord set for a lamp for sale), and warns about a tight bend under a 75 mm radius (check it against the bend test).
  - **Still to come:** frusta and prisms, motif windows in the panels, a pendant mount, and the flat and wrapped preview.
- **Inlay (`ll-cli inlay --svg motif.svg`; the start of M2f).** The SVG's shapes become through-pockets in a ground board and inserts from a second wood. Defaults: a 60 mm motif, basswood ground, walnut inserts, a 100 × 100 mm board (`--board WxH`, `--corner`, `--board-round D`).
  - **Fit:** pockets and inserts get the per-wood offsets from PLAN §5.0. The pocket is drawn −k/2 + c/2 per side with the ground's kerf, the insert +k/2 − c/2 with the insert wood's, so the gap is exactly c. Give c as `--gap` from your T8c ladder; a negative value is a press fit.
  - **Mirrored inserts:** inserts are cut mirrored, to flip face down so the diode's taper mates. They are cut with the same passes as the pockets.
  - **Rounding:** points narrower than the insert wood holds, a star's for example, are rounded. So are notches narrower than the ground holds, like a heart's cleft. Corners are never sharper than the beam: at least kerf_top/2 + c and 0.3 mm. Pocket and insert stay a match.
  - **Errors:** a feature too thin to survive, or a motif too close to the board's edge, is an error.
  - **Islands:** ground islands inside a closed shape, like an O's middle, are noted; glue them back, or add `--backer`, which cuts the board's outline again to glue behind.
  - **Thickness:** a note if the insert wood is thinner than the ground (`--thickness`, `--insert-thickness`).
  - **Glue-up guide:** printed by the command: dry-fit with a 0.10 mm feeler, glue, clamp, sand flush. With padauk or purpleheart it says to wipe with acetone, seal the pale wood first and sand the oily wood last.
- **Corner locators for big glued rectangles and silhouettes (the rest of the jig fallback, PLAN §6.5).** A glued piece that isn't round, with the fence on and too big for its whole ring on the sheet (for example 230 × 290 mm on 12 in sheets), used to get no fence.
  - **The locators:** it now gets 2 L-shaped locators per course: the fence ring, 8 mm wide and 0.2 mm clear of the outline, clipped to two opposite corners of the piece's box, each 35% of its longer side. They hug the outline's own corners, rounded or not.
  - **Assembly:** glue the first pair to the base board around layer 1 and each next pair on top. The assembly sheet, materials list and file list cover them.
  - **Unchanged:** round pieces still get the segmented ring.
- **Assembly sheet: the stack from the side, and solid-wood guidance.**
  - **From the side:** a to-scale drawing shows every layer at its depth, front at the top, the spacer stacks in the gaps, the diffuser of a backlit piece and the total depth.
  - **Solid wood:** a piece cut from solid wood, all of it or a front layer, gets the note to acclimate the boards at least 7 days, cut all layers in one session and glue up the same day.
  - **Glued pieces:** the sheet says to scuff the glue zones with 180 grit if the light engrave was skipped (PLAN §6.5).
- **The full test cut's extras (`ll-cli test-cut extras`).** These are the tests the mini test cut doesn't cover (PLAN §10), on one 300 × 300 mm sheet:
  - **Pin holes:** Ø3.0, 3.1, 3.2 and 3.3 mm, to choose the registration-pin fit.
  - **Tiny holes:** Ø1.0–2.0 mm, on bare and on sealed wood, to see which drop out and how long weeding takes.
  - **Acute spikes:** 10°, 15°, 20°, 30° and 45° tips.
  - **Label digits:** 3, 4, 5 (the size used) and 6 mm tall.
  - **Glue squeeze-out:** two glue strips with the glue zone 1.75 mm short of their holes.
  - **Timing shapes:** cut and timed, for `ll-cli time-calibrate`.
  - **Thickness:** a 20 mm square to measure at the corners.
  - **Edge-lit falloff strip:** bars 10–100 mm from its edge, for acrylic.
  - **Drift squares:** in the sheet's three far corners, to check pass registration across the bed.

  The command prints what to measure; `docs/TESTS_TODO.md` has the list.
- **3D view (an early preview; the M2b renderer spike).** The canvas has a new 3D tab: the stack drawn in 3D, each layer at its true depth (thickness and spacer gaps), with side walls and a simple light. Drag to turn it.
  - **How it renders:** offscreen through wgpu and shown in the window as a texture. It works with the software Vulkan renderer too, so it runs on machines without a GPU.
  - **Limits:** spacers, wood grain, char and lighting are for the 3D preview milestone (M2c), which builds on this. With the OpenGL build (`--features glow`) the view says it needs wgpu.
- **Regions in the app.** A shape opened From an SVG… keeps its tagged regions. The Design panel then lists them under Regions, each with a pattern (or solid) and a layer. "Apply (makes the piece again)" rebuilds the piece from the New bar with them, as `--region` does in the CLI.
- **In the app: a front layer in another wood, and through-dots.**
  - **Front layer:** the Design panel's new Front layer list (under Material) cuts the front from another wood for the same laser. It works as in the CLI: its own sheet and kerf, named for its wood in the files, the Cut it steps and the materials list. Every layer is checked for the stricter wood.
  - **Dots:** the New bar's Dots box adds the through-dots ring to every layer.
- **Fix: "Thicken walls for this wood" no longer breaks a Flower of Life back.** With thicker walls it also lowers the Flower of Life's ring count to the densest one whose petals still open. Before, a 260 mm back went from ply to walnut walls with too many rings and couldn't be made.
- **Through-dots: the aligned through-hole motif (`mandala --through-dots`; best with `--backlit`).** A ring of 4 mm holes is cut on the rim's centre line, at the same places on every layer, so light shines straight through the rim as a halo of dots.
  - **Placement:** the dots are spread evenly in the gaps between the spacers (45°, 135°, 225°, 315°), the pins (0°, 150°), the layer number at the bottom and the hang hole at the top, at least 14° from each.
  - **The family:** this is the new `dots` pattern family (`inset`, `dot`, `count`).
  - **Checked:** 150 combinations (6 styles, 120–290 mm, 3–7 layers, spaced and glued, ply and oak) check the same with dots as without: the spaced ones clean, the glued ones with only the glue-distance notes those styles already had. A 5-layer backlit lace's light-through share goes from 31% to 32%.
- **Region-tagged silhouettes (`mandala --outline-svg owl.svg --region head=rosette@4 --region eye=solid@4 --region wing=islamic@3`).** Shapes in the SVG with an id, their own or their group's, are regions of the silhouette. Each region gets its own pattern at its own depth, like a head forward and the wings further back.
  - **The region's layer:** its lace fills the region on the layer given (1 = back, or `front`).
  - **Layers in front of it:** the region is a window, so you see through to that lace.
  - **Layers behind it:** the base pattern carries on under it.
  - **Solid:** the family `solid` leaves a region whole, like an eye in the head's lace.
  - **Walls:** a full wall always separates a region from the base pattern and from other regions. A region listed later wins where they overlap (an eye over the head). Nested windows open as one, so no loose ring is left between them.
  - **Errors:** an unknown region name is refused with the file's tagged ids.
  - **Saved files:** silhouettes without regions keep their keys and project bytes. The silhouette compose step was restructured; the 72-run silhouette ornament sweep is unchanged.
- **More machine templates, each with a 3 mm ply seed (`--material ID`).** The `ll-cli profiles` list shows them, and all are editable copies to make your own.

  | Machine | Material | Bed | Seed |
  |---|---|---|---|
  | Open-frame blue diode, 10 W | `ply-3mm-10w` | 400 × 400 mm | 3 passes at 6 mm/s |
  | Open-frame blue diode, 40 W | `ply-3mm-40w` | 400 × 400 mm | 1 pass at 6 mm/s |
  | Enclosed 20 W diode, S1 class, run from XCS | `ply-3mm-s1` | 498 × 319 mm | as the A20 Pro |
  | K40 40 W glass CO₂, M2 Nano board and K40 Whisperer, no air assist | `ply-3mm-k40` | 300 × 200 mm | 1 pass at 10 mm/s |
  | 60 W glass CO₂ on Ruida | `ply-3mm-co2-60w` | 600 × 400 mm | 1 pass at 18 mm/s |
  | Glowforge | `ply-3mm-glowforge` | about 279 × 495 mm, not yet checked | 1 pass |

  - **Seeds:** all are uncalibrated until that machine's test cut. The CO₂ kerfs taper less than a diode's.
  - **Sheet vs bed:** `mandala`, and `ornament` sets, now refuse a sheet bigger than the machine's bed, with the `--sheet` size that fits ("turn it" when it fits rotated).
  - **No air assist:** a machine without it, like the stock K40, gets a warning that dense lace can flare up.
  - **Error messages:** CLI errors now say "error:" rather than "internal error:".
- **More than one wood in a piece (`mandala --layer-material N=ID`, N a layer number with 1 = back, or `front`; repeatable).** For example a walnut front on ply layers: `--layer-material front=walnut-3mm-20w`.
  - **Sheets:** each wood is nested on its own sheets, the front layer's wood first, named `NN_mandala_L5of5-FRONT_walnut-3mm-20w.svg`. The file list says "(in Walnut 3 mm)". Spacers, fence and frame parts come from the piece's own wood, which is also the only one offered saved offcuts.
  - **Kerf and time:** each layer is cut with its own wood's kerf, rings around it included. Its sheet's time uses that wood's speed and passes.
  - **Checks:** every layer is checked with the strictest rules of the woods used (the larger minimum width and gap and grain factor), and the design's walls are made for that wood too. A ply layer next to a walnut front gets walnut-thick walls, so no layer is under-checked. Per-layer rules are planned.
  - **Materials list and assembly sheet:** a sheet line per wood, and the material line names the layers in another wood.
  - 72 combinations (6 styles, 160–290 mm, 5 layers, walnut or oak front, oak back) check clean. One wood: files unchanged.
- **Backlit mode (`mandala --backlit`, or Backlit in the app's New bar).** For a piece lit from behind.
  - **No solid back:** the back layer is left out, so a 5-layer piece has 4, and the next layer becomes the back. An opal (white) acrylic diffuser takes its place, standing 18 mm behind the back layer on 4 extra stacks of spacers (24 discs of 3 mm). The light goes behind the diffuser: an LED panel, a strip grid or a light box.
  - **The diffuser is bought:** a blue diode can't cut opal acrylic, since the light passes through it. The materials list gives its size and the light source.
  - **Through-light:** LL Studio works out where light passes straight through every layer. The CLI reports it as a share of the window (the outline inside the 18 mm rim). A piece under 5% gets a warning that it will look dark; the 5-layer styles at 260 mm come out at 10–53%.
  - **In the app:** the Stack view glows warm behind the stack, so every straight-through gap lights up, and the status bar shows "Light through N%" (amber when it's under 5%).
- **Stacked-ring frame (`mandala --ring-frame`, or Make → Stacked-ring frame in the app).** This frame stays on the finished piece, spaced or glued. Every layer is cut with an 8 mm ring around it on its own sheet, sharing the layer's outline cut, so the layer drops into its ring with a kerf of play (about 0.2 mm a side on ply).
  - **Depth:** plain rings make up the stack's full depth: every layer plus the spacer gaps, ceil(depth / thickness) rings in all. A 3-layer 200 mm spaced piece takes 7 rings, 3 with the layers and 4 on their own sheets; a glued piece needs no plain rings.
  - **Front lip:** a ring whose opening is 3 mm inside the outline overlaps the front layer's rim and holds the stack in.
  - **Assembly:** glue the rings in a stack, set the finished stack in from the front, back layer first, and glue the lip on. It hangs from the back layer's hang hole as before. A back panel is planned; a keyhole in it would need clearance the rings don't leave yet.
  - **Limits:** the frame replaces the fence on glued pieces (the rings do both jobs) and needs a layer with its ring to fit the sheet: up to 274 mm on 12 in sheets. Spaced frames take a sheet per plain ring, which the materials list shows.
- **Cairo tiling for the Islamic lace (`--tiling cairo` on `ornament --pattern islamic`; a band's `tiling` setting).** The tiling uses Cairo pentagons with angles 120°, 120°, 90°, 120°, 90°, in pairs that form hexagons crossing at right angles. The Hankin straps turn them into four-point stars and hexagons. Its default edge is half again as long as the other tilings', because the pentagons are smaller than octagons of the same edge. Ornaments at 60–150 mm check clean.
  - **The Islamic mandala's fifth layer and up change.** The layers now cycle octagon, hex, square, then Cairo, instead of repeating octagon after square. Pieces of 5 to 9 layers made after this change get Cairo on layer 5 (and 9); saved projects keep their tilings. 270 combinations (120–290 mm, 5–9 layers, ply, walnut and oak) check clean.
- **Materials and parts list (BOM) on the assembly sheet and in the `mandala` output.** It lists what the laser cuts and what to buy or have at hand, so nothing is missing at the bench.
  - **Laser:** fresh sheets of the stock (plus any saved leftovers used), layers or ornaments, spacer discs, fence rings or arcs.
  - **Buy / have:** hold-down pins or magnets for round pieces, clear sealer for the stock, wood glue, and registration-pin dowel with its length (glued). Also the fence's base board with its minimum size, a board and weights for pressing, and a picture hook, or ribbon for ornaments.
  - Prices aren't tracked yet.
- **The assembly sheet follows the laser program.** For XCS, LaserGRBL, Glowforge and K40 the LightBurn setup box is replaced by a short one for that program (kerf offset 0, run order), and "LightBurn layer settings" becomes "Laser layer settings".
- **Offcuts: leftover sheet is kept and used for spacers and fence arcs (`mandala`, and Export sheets in the app; `--no-offcuts` turns it off).** After an export, the free areas each sheet leaves (the strip under the last row of parts and the space beside it, each at least 20 × 20 mm and 4 mm clear of the cuts) are saved with the material, thickness and file that cut them. They go in `offcuts.ron` in your profile folder.
  - **When they're used:** on a later export in the same material and thickness, the spacers and fence arcs that would need a fresh sheet of their own go into saved offcuts instead. That happens only if they all fit, so an offcut always saves a sheet. Spacers that fit beside a layer stay there, where they cost nothing, and layers always get fresh sheets. Example: a 5-layer 290 mm glued piece's 32 fence arcs go into the leftovers of two 160 mm mandala sheets instead of two new sheets.
  - **Cutting one:** the file is named `NN_mandala_in-offcut.svg` and has the full sheet's size. Put the leftover back on the bed in the corner it was cut in and run the file; the parts sit in the free areas only. The file list says which leftover it needs. What's left of it afterwards replaces it in the list.
  - **`ll-cli offcuts`** lists them (id, material, where from, free area). `ll-cli offcuts drop ID` forgets one, for example a sheet you threw away; `ll-cli offcuts clear` forgets all.
  - The app's Cut it view still shows the plan without offcuts; the export message says when offcuts were used.
- **Segmented fence for big glued pieces (export stage unchanged for pieces that already had a fence).** A round glued piece whose fence ring doesn't fit the sheet with it, such as 290 mm on 12 in sheets, used to get no fence. Its ring is now cut as the fewest equal arcs (4, 6, 8 or 12) that nest two to a row: 8 for 290 mm. Each arc is 8 mm wide with its inner edge 0.2 mm clear of the layer, since it is cut apart from the layer. The arcs nest on their own sheets after the layers (`NN_mandala_fence.svg`), 24 to a sheet; a 5-layer 290 mm piece adds 32 arcs on 2 sheets.
  - **Assembly:** glue the first course to a waxed base board around layer 1, then each next course with its joints over the middle of the arcs below, like brickwork, so the courses lock together. The plan proposed dowel joints; staggered courses need nothing bought and no dowel-hole fit to calibrate. The assembly sheet gives the steps.
  - Pieces whose whole ring fits are unchanged. Rectangles and silhouettes too big for their ring still get no fence.
- **Silhouettes in the app: shape → From an SVG… in the New bar.** Type the path of an .svg, or drop the file on the window, choose the style and size (the shape's longer side), and Create. The frame is 18 mm on layered pieces and 6 mm on ornaments, as in the CLI. A file that can't be read, or has no closed shape, gets a message and nothing changes. The Cut it steps now name the chosen laser program and say how to set it up: one file per operation for XCS and LaserGRBL, steps for Glowforge, the merged red cut for K40.
- **Files for xTool Creative Space, LaserGRBL and Glowforge (`--software xcs|lasergrbl|glowforge` on `ornament`, `stack` and `mandala`; Laser software in the app's Preferences, first-run questions and Cut it view).** The geometry is identical to the LightBurn files, and LightBurn and K40 output is unchanged.
  - **XCS and LaserGRBL:** neither reads LightBurn's colour layers as operations, so each sheet is written as one SVG per operation, numbered in run order: `NAME_1-score.svg`, `NAME_2-holes.svg`, `NAME_3-outlines.svg`, with `_engrave` first when a glued layer has glue zones. Only the operations a sheet has are written, numbered consecutively. Every file keeps the full sheet size and origin, so they line up when imported at the same position. The holes still come before the outlines, so parts stay held until their holes are cut. XCS may reorder paths within a cut, and the notes say so.
  - **Glowforge:** one file, colours unchanged; the notes give the step order (black engrave, blue score, red holes, green outlines last). They warn that the Glowforge app orders paths within a step, so the heat-spreading order is lost, and that its cut area (about 279 × 495 mm, not yet checked on a machine) is smaller than a 12 in sheet in one direction.
  - **Notes on the assembly sheet and in the CLI output** say how to import and run the files in each program, and to set kerf offset 0 (LL Studio already allows for the kerf).
  - The app remembers the choice in `shell.ron` (new `software` field); older files keep their K40 choice.
- **Silhouettes: cut a mandala or ornament in your own shape (`--outline-svg FILE [--size MM] [--frame MM]` on `mandala` and `ornament`).** This is a new outline kind alongside round and rounded-rectangle; round and rectangular pieces are unchanged. Silhouette projects have their own cache keys, so no stage version changed.
  - **Import:** LL Studio reads the SVG's largest closed shape: `path` (every command, arcs included), `polygon`, `rect`, `circle` or `ellipse`, with `transform`s and mm, cm, in, pt or px units. It skips `defs`, `clipPath`, `mask`, `symbol` and `pattern`. The shape is scaled so its longer side is `--size` mm, centred, and points closer than 0.2 mm are merged.
  - **Pattern:** it is drawn in the circle that covers the shape (at most 290 mm across), then clipped to the shape inside a solid frame. The mandala default is 18 mm, the rim every mandala style uses to hide its spacers; the ornament default is 6 mm. A cell the frame cuts is reopened like any cell, so a clipped tip is never narrower than the minimum gap. A cut that would leave a thin wall, a sliver or a piece too small to cut stays solid instead, and is reported as info.
  - **Shape clean-up:** notches narrower than the minimum gap are filled (a heart's cleft) and points thinner than the minimum width are rounded (a star's tips). Where the frame turns a sharp inside corner, the pattern area is rounded by half a wall, so no point of frame pokes into the lace.
  - **Spacers, pins, number and hang hole** follow the shape. Spacers sit at the shape's furthest points toward the four diagonals, 9 mm in. Pins point right and lower left. The layer number goes at the bottom, and the hang hole at the top, at least a wall in from the edge, with the pattern kept a wall clear of it. Micro-tabs are off for silhouettes for now.
  - **Checked:** every mandala style (lace, rosette, vortex, aligned, Islamic, Voronoi) cuts clean in a heart, star, oval and cloud at 160 and 220 mm with 2, 4 and 6 layers (144 combinations). Ornaments cut clean in the same four shapes at 60, 100 and 150 mm in lace, web, rosette, Islamic, Voronoi and Truchet (72). A shape bigger than the sheet is refused, as before. A cell the offsets can't reopen inside its own bounds (rare: twice in the sweep) stays solid and is reported as info.
- **Face filter: walls enforced between all holes, and island walls kept (compose stage 2→3).** Regenerate rosette pieces made before this change.
  - **Close neighbours:** in rare spots two neighbouring cells' holes came closer than a wall, where a scallop arc runs just past a spoke and the two faces overlap slightly. That happened on the rosette at 290 mm with 4 layers and at 260 mm with 6. After opening, any two holes closer than a wall (less 0.04 mm for flattening) keep the larger, and the smaller stays solid and is reported as info. Correctly spaced neighbours are exactly a wall apart and never affected.
  - **Island walls:** the earlier "no specks in a hole" fix now drops only inner rings smaller than wall². The wall around an island cell, which holds its own hole, is kept.
- **Rectangles hang from their top edge.** A rounded-rectangle outline gets its hang hole at the middle of the top edge, 9 mm in, mirroring the layer number at the bottom. The pattern's own hang hole at the top of its circle is turned off.
- **Kerf compensation per axis (profiles stage 2→3, export 4→5).** A diode's spot isn't round, so its kerf differs left ↔ right (X) and front ↔ back (Y), and the test cut measures both. Cut paths now sit half the X kerf out across X and half the Y kerf across Y. Before, they used one kerf averaged over both axes, so parts and holes came out up to half the difference too big or too small. Top and bottom are still averaged per axis. With equal X and Y kerfs, as in every seed profile, the files are byte-for-byte unchanged (the golden test confirms it); it matters once your test-cut results go in.
- **Face filter fixes: regenerate any web, rosette or aligned piece, or Flower of Life back, made before this change (compose stage 1→2).** A sweep of every mandala style at every size from 120 to 290 mm (3, 5 and 7 layers, ply; walnut and oak too) found three faults, all now fixed. All 564 combinations now check clean.
  - **Thin walls from split cells.** When a cell narrowed to a neck, opening it could split it into two holes with a wall well under the minimum between them. The aligned style at 195 mm had eight 2–3 mm² spots on a 6 mm wall. A piece that comes closer than a wall to a larger piece of the same cell now stays solid, and is reported as info.
  - **Loose specks inside a hole.** A degenerate spike in a cell outline could leave two tiny bits of wood inside one hole, which would fall out mid-cut (lace style at 255 mm). Holes are now always simple.
  - **Hole tips on the limit.** The thinnest hole tips are now at least the minimum gap plus 0.02 mm, so curve flattening can't take them a few µm under it (oak rosette at 120 mm).
- **Small hardwood pieces get a web back.** With oak's 4.7 mm walls, no Flower of Life fits below about 160 mm (walnut: about 140 mm), and those pieces failed. Their back layer is now a web of spokes and rings with the same walls.
- **Hold-down marks (export stage 3→4).** Every layer on a `mandala` sheet (and in the app's export) gets four small crosses, scored in the waste corners of its box about 6 mm outside its outline, or outside its fence ring. They mark where pins or magnets go, each within 20 mm of the part, so the sheet can't lift as the outline frees it (PLAN §7.1). They're scored first with the other score lines, and the assembly sheet says what they're for. Hole and outline cuts are unchanged.
- **Grain-aware wall check, and designs that follow the wood (profiles stage 1→2, validate-layer 1→2).** On solid wood, a wall that bridges across the grain is short grain and breaks easily. The minimum-width check now asks a·w for it and w for a wall running along the grain (PLAN §6.3; a = 1.5 for walnut, cherry, mahogany and basswood, 1.8 for oak, padauk and purpleheart, 1 for ply). It opens the material with an ellipse, done exactly by scaling the coordinates along the grain. The grain is taken to run left ↔ right on the bed, as in the test cut. Ply is unchanged.
  - **The designs now adapt:** every mandala style takes its walls from the material, max(2.5 mm, a·w + 0.2 mm): walnut 3.5 mm, oak 4.7 mm, ply 2.5 mm as before. The Flower of Life back picks its ring count to match. Every style now cuts clean on walnut and oak; before, the lace style alone got about 900 notes on walnut. Pick the material before making the piece (`--material` in the CLI, the material picker in the app).
- **Micro-tabs (optional; `ll-cli mandala --tabs`, or Make → Micro-tabs in the app).** Every layer except the front keeps four 0.4 mm uncut bridges in its outline cut, at 45°, 135°, 225° and 315°. That's clear of the hang hole, the layer number and the pins. The layer stays in the sheet, so nothing shifts or drops while the last pass runs: cut the tabs from the back with a craft knife and sand the nubs flush. Each gap in the outline is the tab plus one kerf, because the laser spot burns half a kerf past each end, so the wood left is 0.4 mm. Only the outline is tabbed, never holes or loose islands. Without `--tabs`, files are unchanged.
- **Outline fence for glued stacks (optional; `ll-cli mandala --assembly glued --fence`, or Fence in the app's New bar).** Each layer behind the front is cut with an 8 mm ring around it on the same sheet. Glue the rings in a stack on a base board and they hold the outline while the glue sets. The ring adds only one cut, its outer circle. Its inner edge is the layer's own outline cut, so the fit is one kerf (about 0.17 mm per side on ply, close to the planned 0.2 mm), and the outer circle is cut after the layer, inside out. A 260 mm piece and its ring fit a 12 in sheet. A 290 mm piece doesn't, so it gets no fence (a segmented fence is planned). Without `--fence`, the cut files are unchanged.
- **Glue zones for glued stacks (new S11 Glue stage; export stage 2→3).** For each glued layer, LL Studio now works out where glue can go: the wood it shares with the layer on top, kept 1.75 mm back from every opening edge of both layers, so glue doesn't squeeze out into the lace. Glued cut files engrave that zone lightly (layer 00, black, run first) on every layer except the front. The engrave bares the wood through any sealer, since PVA bonds to bare wood, not to the sealer film. Turn it off with the Make option `glue_map`. Spaced pieces are unchanged.
  - **Two new notes to check.** A layer gets a note when its glue area on the layer behind is under 8% of its own area. It also gets one when part of it is more than 35 mm from any glue, because it can lift or rattle; that note gives the total area and the largest spot. Today's mandala designs are made for spacing, so glued, their middle layers get the 35 mm note: the lace mostly sits over the openings of the layer behind, and only the rims glue. A glue-friendly design is still to come.
  - **Glue map on the assembly sheet.** A small drawing for each layer shows where the glue dots go, with how to apply and clamp.
- **Glued stacks get registration pins (construct stage 2→3, finalize 3→4).** `ll-cli mandala --assembly glued` makes the stack glued flat instead of spaced: no spacers, and every layer except the front gets two 3.1 mm holes in its rim for 3 mm dowel or brass rod (a 0.1 mm clearance to start with; the test cut's peg-fit slots will set it). The holes are 150° apart (right and lower left) rather than opposite, so the layers only stack one way round. They are ordinary inner cuts with the kerf allowance, and they are checked like the spacers and numbers: each must stay hidden behind the layers in front, with 0.5 mm of wood around it, even viewed 30° off-axis. The assembly sheet gives the pin length and glue-up steps. Spaced pieces are unchanged; turn pins off with the Make option `pins`.
- **Layer numbers (construct stage 1→2, finalize 2→3).** In `stack` and `mandala` files, every layer except the front now has its number lightly scored at the bottom of its rim (1 = back), opposite the hang hole and between the spacers. That makes the stacking order obvious at the bench. The numbers are single score lines in the blue layer and are checked like the spacers: they must stay hidden behind the layers in front, even viewed 30° off-axis. The front layer is never numbered. Turn them off with the Make option `labels`. Hole and outline cuts are unchanged; regenerate if you want the numbers.
- **Cut order within a layer (export stage 1→2).** The shapes and sizes are unchanged; regenerating is optional, but the new order is gentler on thin lace. Every `ornament` and `stack` file now:
  - cuts holes in a **heat-spreading order**: each hole is at least 20 mm from the last three cut where possible (nearest such hole next, to keep travel short), so heat leaves an area before the laser returns to it;
  - **starts each cut at a corner**, such as a petal tip, where the small start mark doesn't show, instead of mid-curve.

  LightBurn keeps this order when its optimisation is off, as your T5 test showed.
- **Arc fitting fix (finalize stage 1→2): regenerate any `ll-cli ornament` file made before this change, and don't cut the old one.** The arc fitter checked that each fitted arc passed through the polyline's points, but not what it did *between* them. Where points bunched at the ends of a stretch, it could fit a small arc that bulged outward. On the default ornament this left visible 1–1.5 mm bumps near the petal tips and many arcs 0.02–0.1 mm off. Each arc is now also checked against every edge it replaces: it must stay within 0.02 mm of the edge, or 2 × the 0.01 mm fitting tolerance. The ornament is now 412 segments with 143 arcs, up from 275; the extra segments are short straight lines where an arc wouldn't fit closely enough.

### Added
- **Truchet lace (M2b):** `ll-cli ornament --pattern truchet [--seed N] [--two-colour]`. Quarter-circle tiles, each turned at random by the band's seed. Truchet arcs alone form closed loops that would fall out of wood, so the tile grid stays as thin walls that bridge every piece to its neighbours. `--two-colour` opens one colour of the Truchet two-colouring and leaves the other solid. Twenty seeds, both fills, cut clean.
- **Voronoi lace (M2b).** Organic cells from evenly spaced random seeds (Poisson-disc sampling), with the band's seed driving them, so each re-roll is a new, reproducible pattern. Each Voronoi edge is built once from the Delaunay triangulation, so shared corners are exact, and the cells are noded and opened like every lace.
  - **Single pieces:** `ll-cli ornament --pattern voronoi [--seed N]`.
  - **Layered:** `ll-cli mandala --style voronoi` (and Voronoi in the app). A Flower of Life back, then Voronoi lace around windows that grow toward the front, each layer with its own seed and finer cells toward the front. It checks clean at every size from 120 to 290 mm on ply, walnut and oak, and is in the acceptance suite.
- **Fix (Islamic too): no stray holes outside the rim.** Pattern lines that run past the rim circle could form thin slivers just outside it. Those were opened as small holes in the rim, where the layer behind needs solid wood to hide its spacers. A cell now counts as inside only if every corner is inside the rim.
- **Islamic star patterns (M2b's first family).** Lace built by the Hankin method on a tiling: square (eight-point stars and squares at the classic 67.5°; 45° gives a plain diagonal lattice), hex (six-point stars) or octagon (4.8.8, eight-point stars). Two rays leave every polygon edge's midpoint at the contact angle; they meet in stars, and neighbouring polygons' lines cross at the shared midpoints. The strap lines are walls and the spaces holes, through the same arrangement and face filter as every other lace, so every wall is full width.
  - **Single pieces:** `ll-cli ornament --pattern islamic --tiling square|hex|octagon`. The pattern is centred on a polygon; edge length and angle are band parameters.
  - **Layered:** `ll-cli mandala --style islamic`, or "Islamic stars" in the app and a Home sample. A Flower of Life back, then star lace around windows that grow toward the front (each window has a solid 6 mm hub), the tiling changing layer to layer. It checks clean at every size from 120 to 290 mm on ply, walnut and oak, and is part of the acceptance suite.
- **App: command palette (Ctrl K).** Type to find a command, Enter runs the first match, Esc closes. It covers new piece, Home, undo and redo, export, save, the four views, test-cut results, the test file, Preferences and the setup questions.
- **App: first run** (UI_DESIGN §4.1). On the very first launch, five short screens, each with a "why we ask" line and Skip:
  1. the laser;
  2. the laser software;
  3. how air assist is switched;
  4. the GRBL laser-mode check (`$32=1`);
  5. your board: the wood, its measured thickness and, for solid wood, the grain direction.

  The thickness and grain now feed the checks instead of a fixed 3 mm and left ↔ right, and the air-assist answer shows up in the Cut it safety step.
- **Correct the cutting-time estimates from one timed sheet: `ll-cli time-calibrate --estimated 31 --actual 38`**, or Preferences in the app. Every later estimate for that laser is multiplied by real ÷ estimated. Calibrations build on each other, the factor is kept between ×0.25 and ×4 so one mistyped number can't wreck it, and it's saved in the laser profile in your profile folder. Laser profiles gain `time_factor_milli`; older files load at 1.0.
- **App: Preferences** (Home → Your setup). Export folder, laser software (LightBurn or K40 Whisperer, remembered), and the timing correction.
- **LightBurn layer settings from your material.** The SVG carries no speeds, so the assembly sheet now lists each layer's settings from the material: 02 holes at its through-cut speed × passes, 03 outlines with one more pass, and guidance for 01 score and 00 engrave. They're marked "estimated" until the material has a test cut.
- **App: Cut it** (a fourth view, UI_DESIGN §4.6). It shows what still blocks the export, the laser software (LightBurn or K40 Whisperer, and the app's files follow it), the safety step, the one-time LightBurn setup with each layer's settings, then one step per sheet: load the wood, hold it down, open that file, Start. Each step has the file's name and contents, plus its cutting time once exported.
- **App: ornaments and ornament sets.** The New bar has an **Ornament** style: one rosette layer, 50–150 mm, with more bands as the size allows. A **copies** box by Export sheets nests that many on the 12 in sheets, the same nesting as `ll-cli ornament --copies`. The Sheets view shows the set, files are named `NN_ornaments.svg`, and the assembly sheet gives the simple steps. The stack-only Make options are hidden for single-layer pieces.
- **App: "Thicken walls to N mm for this wood".** It appears under the material picker when the piece's walls are thinner than the chosen wood needs, for example after switching from ply to walnut, and thickens every layer's walls as one undo step. If a thicker-walled Flower of Life back can no longer open its petals, the Checks panel says so and suggests fewer rings. Making a new piece with the wood already chosen avoids this, since the recipe picks the ring count for the wood.
- **App: Checks panel.** Every error and note is listed in plain words, worst first, with its layer and where it is; click one to select its layer. Each note has an Accept box ("cut as is"), and there's an Accept all. Before this, the app had no way to accept a note, so a piece with any note couldn't be exported from the app. Acceptances are undoable edits, saved with the project. A blocked export now points to the panel instead of the CLI's `--accept-notes`.
- **App: Stack, Exploded and Sheets views** above the canvas (UI_DESIGN §3.4). Exploded shows every layer side by side, numbered. Sheets shows the 12 in sheets exactly as they'll be exported and cut, front layer first, spacers and fence rings in place. It uses the same plan as the export (`ll_engine::export::plan_sheets`), so the preview can't disagree with the files.
- **Acceptance suite** (`ll-engine/tests/acceptance.rs`, PLAN §13.1). Every mandala style at every size from 120 to 290 mm (10 mm steps), with 3, 5 and 7 layers, on ply, basswood, walnut and oak, must check with no errors and no notes. A quick set runs with every test run; the full matrix runs on demand. A golden-file test also pins the bytes of the test stack's LightBurn sheet, so a change to the cut files is always deliberate.
- **K40 Whisperer files: `--software k40`** on `ornament`, `stack` and `mandala`. K40 Whisperer reads three colours, so the outlines are merged into the red cut path after the holes; blue stays vector engrave (score) and black raster engrave. The assembly sheet and report say what K40 can't keep: the separate outline pass, and the file order within a colour, which K40 orders itself. LightBurn (the default) is unchanged. A golden-file test pins the bytes.
- App: the New bar's **shape** can be Round or Rectangle 3:4. For a rectangle, the size is its height: 260 mm gives 195 × 260 mm, so it fits wherever the round piece does. The canvas and the assembly sheet show rectangles.
- **Rectangular shadow boxes: `ll-cli mandala --outline rect --width W --height H [--corner R]`.** A rounded-rectangle outline (W, H 120–400 mm, the shorter at most 290). The pattern is drawn in the inscribed circle and the corners stay solid frame. Spacers go in the four corners, the inset clear of the rounded edge, still checked hidden behind the front. Labels go in the bottom margin, pins in the pattern rim. A glued fence is the outline grown by a kerf plus 8 mm. It works with every style and both assemblies. Hold-down marks are left off for rectangles, since a rectangle's box has no waste corners for them. The hang hole sits at the top of the pattern circle, so on a tall rectangle it's below the top edge, lined up on every layer.
- **Ornament sets: `ll-cli ornament --copies N [--sheet WxH]`.** The ornament is checked once, then nested N times onto 12 in (or `--sheet`) sheets, with the holes heat-spread across the whole sheet and hold-down marks beside every copy. One file per sheet: `--out set.svg` writes `set-01.svg`, `set-02.svg`, and so on. Sixteen 70 mm ornaments fit one 12 in sheet.
- Small rosettes keep an 8 mm rim, and the default hang hole leaves 2.5 mm of wood either side. A 70 mm rosette used to get a thin-wall note beside its hang hole.
- **Finishing on the assembly sheet (PLAN §7.4).** A Finish section on every sheet:
  - seal or stain before cutting, with lacquer cured 24 h first, for fire safety;
  - seal both faces of spaced layers alike so they don't cup; for glued, keep the glue zones bare;
  - water stain warps 3 mm sheet, so weight it flat;
  - spray only after cutting.

  `ll-cli mandala --finish tunnel|ombre|alternate` adds a stain plan per layer, mixed as stain : clear base in even steps. Tunnel goes dark at the back to clear at the front, ombre the other way, and alternate goes dark and light by turns with the front light.
- `--grain x|y` on `ornament`, `stack` and `mandala` says which way the grain runs on the bed (x = left ↔ right, the default) for the across-grain wall check. `mandala --sheet WxH` sets the sheet or board size in mm (default 304.8x304.8), e.g. `--sheet 600x140` for a hardwood board; the layers nest along it.
- **Rosette: banded mandala layers (the band composer, PLAN §3.2–3.4).** A new pattern family. It fills concentric bands between the hub and the rim, each with its own motif: `spokes`, `zigzag` (triangles), `petals` (crossing arcs: petals and diamonds) or `scallop` (spokes plus an outward arc).
  - **Proportion rules:** band heights grow outward in a geometric progression (ratio 1.4 by default). Each band's fold count is the base (12) times a power of two, chosen so the cells stay close to square, so outer bands get more folds. Every other band turns half a wedge so cells interleave.
  - **Built as one arrangement:** each motif is a set of curves replicated round the circle, and the whole layer is noded at once, so bands and folds meet without slivers. Every motif crosses its band, so the layer stays one connected sheet.
  - **Single rosettes:** `ll-cli ornament --pattern rosette [--bands petals,zigzag,scallop]`.
  - **Layered:** `ll-cli mandala --style rosette` (and Rosette in the app's New bar and Home samples) gives a Flower of Life back, then rosettes around windows that grow toward the front. The motifs change from layer to layer and each layer turns half a wedge from the one behind. The 7-layer 260 mm piece checks clean in about 2 s.
  - **In the app:** a rosette layer's motifs are one drop-down per band, with + and − to add or remove a band. Phase, twist and rotation now show in degrees.
- **App: a Make section in the Design panel.** Layer numbers and micro-tabs for every piece; registration pins, glue zones and map, and the outline fence for glued pieces. Changes are undoable edits. The Fence box moved here from the New bar.
- **Cutting-time estimates (PLAN §7.3).** `ll-cli mandala` prints an estimate for each sheet and in all. The assembly sheet has a Time column and a total, and the app's export message says the total.
  - **How it's worked out:** from the cut files themselves, in order, using the material's speed and passes (outlines get one extra pass). It models a GRBL-style planner: acceleration, corner slow-downs (junction deviation), true arc lengths and the controller's streaming rate. It adds laser on/off per shape, travel between shapes, and a raster model for the glue-zone engrave.
  - **Accuracy:** the motion settings are defaults until a sheet has been timed: GRBL at 1000 mm/s², 150 mm/s travel and 200 segments/s; Ruida and Trocen have their own. On the seed ply values the 7-layer 260 mm mandala comes to about 25–47 min a sheet, 4 h in all.
- **App: Home screen.** The app now opens on Home (UI_DESIGN §3.5), and Home in the editor's top bar comes back to it. If the piece has unsaved changes, it asks Save, Don't save or Cancel first.
  - **New piece and Open:** New uses the New bar's choices; Open takes a `.llproj` path.
  - **Your projects:** the project files in your export folder, newest first, one click to open.
  - **Samples:** a 7-layer spaced mandala, a 7-layer glued aligned mandala and a 5-layer vortex, each opening as its own copy.
  - **Your first cut:** ① Save test file writes the mini test cut and a "what to measure" list into your export folder; ② a 3-layer 160 mm mandala that fits one sheet; ③ the 7-layer mandala. ① counts as done once the material is tested. The card can be dismissed.
  - **Pending test cuts:** each saved test file is listed with Enter results, until its results are saved.
  - **Your setup:** laser, software, material and its calibration, sheet size and export folder.
  - Home's state (card dismissed, pending tests) is kept next to the recovery folder.
- **Enter test-cut results: `ll-cli test-cut form` and `ll-cli test-cut results FILE --material ID`.** The form is a plain text sheet for the mini test cut, in mm; leave blank anything you didn't measure. `results` turns the readings into the material's values, prints each one before → after, and saves the material, marked tested with today's date (or `--date`), to your profile folder, where it replaces the built-in. Use `--dry-run` to look without saving.
  - **Kerf, per cut type and axis:** from the 10 mm squares: the bottom from the dropped part and from the opening seen from the back (the two must agree within 0.04 mm, or it asks you to measure again), and the top from the opening just below the surface. Without calipers it uses the kerf comb, or the tightest peg slot A–D.
  - **Other values:** outline kerf you didn't measure keeps its offset from the hole kerf. The serpentine sets speed and passes. The thinnest wall along the grain sets the minimum wall. The across-grain walls set the grain factor, but only when one of them broke; if every wall survives, the test shows no weakness and the factor is left alone. The smallest hole that dropped out sets the minimum gap.
  - **Checks:** a kerf outside 0.02–0.6 mm, or any other implausible reading, saves nothing. So does a sheet with no readings at all, so a material is never marked tested without a measurement.
- **App: Enter test-cut results.** Under the material picker, which now also says whether the material is tested and when. The form has the same rows as the CLI sheet, shows before → after as you type, and saves the material to your profile folder. The new values apply to the open piece straight away.
- **App: New now offers the aligned style and spaced or glued.** The New bar has a third style, "Aligned (for gluing)", and an assembly choice. Glued pieces get pin holes, glue zones and the glue-zone engrave as in the CLI, and their assembly sheet carries the glue map and the glued steps. The app and `ll-cli mandala` now write the same assembly steps. The Layers panel says whether the piece is glued or spaced, and by how much.
- **`ll-cli mandala --style aligned`: a mandala made for gluing.** Every layer is a web with straight spokes, and one set of spokes is shared by all layers; odd layers add a spoke between each shared pair. Its walls are 6 mm, so each shared spoke leaves a 2.5 mm glue line through the whole stack, not only at the rim. The windows grow toward the front as in the lace style. Glued (`--assembly glued`), the 7-layer 260 mm piece passes every glue check with no notes; it works spaced too. The `lace` and `vortex` styles are unchanged.
- `ll-cli mandala --assembly spaced|glued` (default spaced). `--out-dir` now creates the folder if it doesn't exist.
- `ll-cli --version` and `ll-cli --help`.
- `ll-cli spike sheet [--out FILE]` writes a 100 × 40 mm LightBurn test sheet: three small parts that use all four layers (00 engrave, 01 score, 02 cut, 03 release cut), to check that LightBurn maps the colours and keeps the file order.
- `ll-cli test-cut mini [--out FILE]` writes the 120 × 95 mm mini calibration test cut and prints what to measure. Cut it twice, once with the grain left ↔ right and once turned 90°. It holds:
  - two 10 mm kerf squares, one per cut type (holes and outlines), to measure with calipers;
  - a kerf comb (ten 5 mm strips in a 50 mm window) for measuring kerf without calipers;
  - a peg with slots A–D;
  - holes Ø1.5–2.5 that must drop out;
  - walls and bridges, both along and across the grain;
  - a heat patch cut in two orders;
  - reveal discs;
  - a serpentine to find the through-cut speed.

  This geometry is temporary and will be replaced in M1–M2.
- `ll-cli test-cut bend [--out FILE]` writes a 175 × 212 mm bend test for lamp shades:
  - six kerf-bend panels (link widths 1.0, 1.5 and 2.0 mm; top row slots vertical, bottom row horizontal, so one board tests both grain directions);
  - six radius formers (R25–R150) to bend them over.

  Record the smallest radius each panel survives after 10 bends and a 24-hour hold. This geometry is temporary and will be replaced in M2f.
- `ll-cli test-cut inlay-pockets --kerf MM` and `ll-cli test-cut inlay-inserts --kerf MM` write the inlay fit ladder as two files, one per wood:
  - 11 gap steps from −0.10 to +0.15 mm per side, each cut twice;
  - marked with engraved bars and dots, on the board and on every insert.

  `MM` is that wood's kerf from the test cut, (top + bottom) / 2. Cut the inserts on the same passes as the pockets and fit them face down. This geometry is temporary and will be replaced in M2f.
- `ll-cli ornament` makes the first real piece: a lace ornament (default 70 mm, 12 petals; options `--diameter`, `--petals`, `--kerf`, `--min-width`, `--min-gap`, `--out`). It has a solid rim, petal holes, a centre hole and a hang hole. Before writing anything it checks the design:
  - **error:** a piece would fall out (the ornament isn't one connected sheet); the file is never written;
  - **note to check:** a wall thinner than the minimum width (default 2 mm) or a gap narrower than the minimum gap (default 2.5 mm), with the location in mm; the file is written only with `--accept-notes` (the command-line "Cut as is").

  Hole tips narrower than the minimum gap are rounded automatically, because a diode burns sharp tips rather than cutting them. Holes too small to cut cleanly stay solid, and an info line says so. Kerf is compensated in the file (default 0.17 mm for 3 mm ply), so the cut piece matches the design; keep LightBurn's kerf offset at 0.
  Curves are written as true arcs, fitted within 0.01 mm of the points and 0.02 mm of every edge. The default ornament has about 410 segments (143 of them arcs) instead of 1,300 straight ones, so LightBurn and GRBL have far less to process.
- `ll-cli stack` makes the first layered piece: a **2-layer spaced test stack** on one 255 × 143 mm sheet (default 120 mm; options `--diameter` 80–140, `--spacers-high` 1–4, `--thickness`, `--kerf`, `--min-width`, `--min-gap`, `--accept-notes`, `--out`). It is one of the two M1 exit pieces.
  - **Back layer (left):** a lace disc with 12 petal holes and a centre hole, a 16 mm solid band at the edge, and blue scored circles marking where the spacers go.
  - **Front layer (right):** a frame with a scalloped window, its 12 notches turned half a step against the back petals so both layers show.
  - **Spacers:** 8 discs of 8 mm (4 stacks of 2: a 6 mm gap on 3 mm stock).
  - **Hang hole:** in the band at the top of both layers, lined up.

  Every part gets the same checks and kerf compensation as `ornament`. The spacers are also checked against the back layer's **hidden area**: they must sit under the front frame even when the piece is viewed 30° off-axis across the gap, and not over a hole. If one would show, you get a note to check with its position on the sheet; for example, 4 stacks of 6 mm spacers (a 24 mm gap) show. After writing the file it prints the assembly steps. 140 mm is the largest size that still fits a 12" sheet.
- Every file the command line writes is checked against the LightBurn SVG contract first: mm units, paths only, exact layer colours, closed cut paths, and true arcs (ADR-0007). A file that fails is never written.
- `ll-cli mandala --style vortex` makes a **spiral-tunnel shadow box**:
  - **Layers:** a Flower of Life back with frames in front. Their hexagon windows grow toward the front and turn 6° per layer, so they spiral into the piece.
  - **Corners:** the windows are rounded, never tighter than the minimum gap.
  - **Same as the lace mandala:** checks, numbering, nesting, front-first files and the assembly sheet.
  - **Pattern family:** the new `vortex` family (`sides` 3–12, `window`, `rotation`, `corner`, `rim`) is also available to any layer.
- **Assembly sheet.** `ll-cli mandala` and the app's **Export sheets** also write `00_mandala_assembly.html`, a printable page to keep with the files. Open it in a browser and print it. It lists:
  - **Before you cut:** the material, with the dust and smoke warning for walnut, mahogany, oak, padauk and purpleheart; the laser-safety reminders (vent outdoors, OD5+ glasses for 445–455 nm, extinguisher, honeycomb or metal tray, never unattended); and the LightBurn settings to check (optimisation off, kerf offset 0, layer order).
  - **Cut order:** every file, front layer first, and what's on each sheet.
  - **Stack and steps:** the layer order from back to front with each layer's pattern, and the assembly steps.
  - **Footer:** the app version and engine fingerprint, so a cut piece can always be traced back to the software that made it.
- **First app window (`ll-studio`, early preview).** It opens on a 5-layer, 260 mm spaced mandala:
  - **Canvas:** a 2D stack of every layer, back to front, with markers on anything the checks found.
  - **Design panel:** every setting of the selected layer's pattern. Dragging a value updates the preview while you drag and runs the full checks when you let go; each drag is one undo step.
  - **Layers list:** each layer with its error and note counts; click one to edit it.
  - **Top bar:** undo and redo (Ctrl Z, Ctrl Y), and "New" with a style (lace mandala or vortex), a layer count and a size.
  - **Status bar:** error, note and info totals, "Checking…" or "Checked", a material choice (built-ins plus your profile folder), **Export sheets** (the same nested, front-first files as `ll-cli mandala`, into the folder shown) and **Save project**.

  The checks run in the background, so the window stays responsive. **Autosave and recovery:**
  - unsaved changes are autosaved every minute to `%APPDATA%\LL Studio\recovery`;
  - after a crash or power cut, the next start offers to restore or discard them;
  - a normal close cleans up, and a second open window is never mistaken for a crash.

  Home, Make and the other workspaces come next. To get a fresh Windows build, start the `ci` workflow with **Run workflow** in GitHub Actions; `ll-studio.exe` and `ll-cli.exe` appear under that run's Artifacts.
- `ll-cli mandala` makes a **layered spaced mandala** (default 7 layers at 260 mm; options `--layers 2–9`, `--diameter`, `--spacers-high`, `--material`, `--thickness`, `--kerf`, `--out-dir`).
  - **Layers:** the back layer is a full Flower of Life, the densest that still cuts cleanly at that size. Each layer in front is a twisted web lace around an open window that grows toward the front, so every layer shows through.
  - **Rim:** all layers share an 18 mm rim that hides the spacers and holds the hang hole.
  - **Checks:** every layer gets the usual checks, plus the hidden-spacer check against every layer in front of it.
  - **Sheets:** layers and spacers are nested onto 12″ × 12″ sheets, one file per sheet, numbered in **cut order with the front layer first**. The front is the most detailed layer and the most likely to fail, so a failure wastes one sheet. Files are named like `01_mandala_L7of7-FRONT.svg`, and the run prints what each sheet holds and the assembly steps.
  - **Time:** the default mandala takes about 3 seconds.
- `ll-cli ornament --pattern flower` makes **Seed of Life and Flower of Life lace**: equal circles on a triangular grid (`--generations 1` = 7 circles, `2` = 19, up to 4), framed by a solid rim.
  - **Fill:** the lens petals and the larger leaves at the edge are cut as holes with rounded corners, and the small curved triangles between petals stay solid (the classic lace look). `--fill all` also tries the triangles.
  - **Exact meeting points:** where six circles meet, they meet at exactly one point, so there are no hairline slivers or double cuts.
  - **Size check:** if the circles would be too small for their petals to cut cleanly with the chosen walls, the command says so and suggests fewer rings, thinner walls or a bigger piece. Guide: 120 mm suits the Seed of Life; the Flower of Life needs about 170 mm or more at 2.5 mm walls.
- `ll-cli ornament --pattern web` makes a **web lace**: rings crossed by spokes, which can be twisted into a spiral, with every cell between the hub and the rim cut as a hole with rounded corners. Options: `--spokes N` (default 16), `--rings N` (1), `--twist DEG` (30) and `--wall MM` (2.5). Walls between cells are exactly the wall width. Cells too small or too thin to cut cleanly stay solid, and an info line says where. This is the first pattern built from crossing curves, using the new arrangement engine the layered mandalas will use.
- `ll-cli ornament --motif drop` cuts **teardrop** petals: pointed toward the centre, round at the rim. The default lens shape stays as before (`--motif lens`), and the same checks apply. Pointed tips are rounded automatically to the minimum gap, as with the lens.
- **Built-in profiles.** `ll-cli profiles` lists them:
  - the Atomstack A20 Pro (20 W diode);
  - 3 mm material seeds for 1/8″ Baltic birch ply and your seven hardwoods: basswood, mahogany, cherry, walnut, oak, padauk and purpleheart;
  - the default 12″ × 12″ 3 mm ply stock.

  `ll-cli ornament` and `ll-cli stack` take `--material ID` (default `ply-3mm-20w`) and `--thickness MM`. Kerf, minimum width and minimum gap now come from the material; `--kerf`, `--min-width` and `--min-gap` override it for one run. Every material is an uncalibrated seed from the planning tables until its own test cut, and each run says so. For walnut, mahogany, oak, padauk and purpleheart it also prints the dust and smoke warning. The default ply output is unchanged.
- **Your own profiles.** `ll-cli profiles copy ID` copies a profile into your profile folder as an editable text file. Measured test-cut values go there, and they replace the built-in with the same id from then on. Set `calibration: Tested("YYYY-MM-DD")` and runs report "calibrated" instead of "seed values".
  - **Folder:** `%APPDATA%\LL Studio\profiles` on Windows, `~/.config/ll-studio/profiles` elsewhere; set `LL_STUDIO_PROFILES` to use another.
  - **Listing:** `ll-cli profiles` marks your profiles with `*`. A file it can't use is listed with the reason and skipped, never fatal: broken text, an id that doesn't match the file name, or one saved by a newer LL Studio.

### Changed
- App: Make → Stain plan (none, tunnel, ombre, alternate) puts the per-layer stain plan on the assembly sheet, as `--finish` does in the CLI.
- The app remembers your export folder and material between sessions.
- CLI reports group repeated notes: more than six of one kind on a layer print as one line ("…, and 41 more like it").
- The SVG check now allows a release outline to be broken by micro-tab gaps of more than 0 and up to 1 mm. Any other open outline, and any open hole cut, is still refused.
- Project files gain the Make option `tabs`. Older files open with it off.
- Project files gain the Make option `fence`. Files saved before it open with the fence off, and older versions of the app ignore it.
- `ll-cli ornament` and `ll-cli stack` now run through the same engine pipeline the app will use: profiles, then composition, cover, construction, finalize, checks, the export gate and the sheet layout, with results cached between steps. The files they write are unchanged, byte for byte, and a test checks that on Linux and Windows. Band problems are now reported in words (for example "the lace pattern: `petals`: 2 is outside 3–72").

[Unreleased]: https://github.com/aceftwspades/LL-Studio/commits/main

### Fixed
- Home's "Your setup" and the test-cut message always said LightBurn; they now name the laser software you chose.
