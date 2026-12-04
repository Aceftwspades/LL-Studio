# LL Studio: workshop guide

How to go from a sheet of wood to a finished layered piece with what LL Studio can do today. This guide covers the app (`ll-studio`) and the command line (`ll-cli`); `ll-cli --help` lists every option.

Everything here is checked against the cut files the tools write. Values marked "estimated" are seeds: the test cut is what makes them yours.

## 1. Before the first cut: the test cut (once per wood)

1. **Write the test file.**
   - App: on Home, Your first cut → 1 → **Save test file**. It lands in your export folder with a "what to measure" list next to it, and shows under Pending test cuts.
   - CLI: `ll-cli test-cut mini`.
2. **Cut it twice in LightBurn:** piece A with the grain left ↔ right, piece B turned 90°. LightBurn settings are in §5.
3. **Measure** (calipers if you have them; there is a no-calipers path for the kerf):
   - the two 10 mm kerf squares (the dropped square, the opening just below the top, and the opening from the back), left ↔ right (X) and front ↔ back (Y);
   - or, without calipers, the kerf comb gaps (bottom and top face) or the tightest peg slot A–D;
   - the serpentine's speed and passes where it cut through everywhere;
   - the thinnest wall that survived along and across the grain, and the smallest hole that dropped out.
4. **Enter the results.**
   - App: **Enter results** (on Home, or under the material picker). It shows each value before → after as you type.
   - CLI: `ll-cli test-cut form`, fill in the sheet (mm), then `ll-cli test-cut results ll-test-cut-results.txt --material ply-3mm-20w`. Add `--dry-run` to look first.

   The material is saved to your profile folder, marked tested, and replaces the built-in from then on. Readings that don't make sense save nothing and say why.

## 2. Make a piece

### In the app

- **Home**: New piece (with the New bar's style, layers, size and assembly), a sample, or one of your projects.
- **Styles**:
  - **Lace mandala**: a Flower of Life back, twisted web laces in front.
  - **Rosette**: banded rosettes; the motifs change from layer to layer.
  - **Guilloché**: the same with crossing curve bands (wave, braid, loops, spiral, lattice).
  - **Apollonian**: circle packings: the classic gasket at the back, rings of circles round windows growing toward the front.
  - **Bokeh**: Poisson-disc dot fields, fine at the back and large at the front, a different field on each layer; striking backlit.
  - **Doyle spirals**: circles each touching six others, growing outward along crossing spirals; a different spiral on each layer, round windows growing toward the front.
  - **Kumiko**: a Japanese lattice pattern on the front layer, its frame alone on the layers behind; pick the pattern in the Design panel.
  - **Op art**: two layers of a checkerboard swollen by a bulge, the front opening the even squares and the back the odd, so from the front it reads as one checkerboard bulging toward you, half its squares recessed. Stain the two layers apart.
  - **Fractal**: a Sierpinski carpet (or triangle, in the Design panel), one level deeper on each layer back: the front's one big hole opens onto finer and finer levels behind.
  - **Chladni figures**: the patterns sand makes on a vibrating plate, a different figure on each layer, coarse at the front and finer behind, each turned 20° on. The nodal lines are the wood and the cells between them are cut; a closed nodal loop that would fall out is tied back with a short bar, behind the wood of the layer in front where one there hides it (a bar up to twice as long as the shortest, if that's what it takes).
  - **Ripples**: waves from six point sources meeting, the same pattern on every layer, each cutting the crests to its own level, so the holes nest and the stack steps down into every crest like contour lines.
  - **Shape (SDF)**: a shape you write as a formula (below), cut on every layer and grown 5 mm more on each layer toward the front, so separate parts at the back merge toward the front. Type your own in a band's **shape** field in the Design panel.
  - **Folk paper-cut**: a shape tunnel drawn after a folk paper-cut tradition, Łowicz to start. Pick another in a band's **folk** drop-down in the Design panel; hover over a name to see the tradition it follows. The presets are below.
  - **Julia tunnel**: a tunnel down onto a Julia set (the Douady rabbit to start). Each window is a level of the set's escape-time potential, smooth near the front and more and more like the set toward the back, and the back layer cuts the set's own pieces (the rabbit's ears). Pick another set by a band's **c** in the Design panel.
  - **Moiré**: 2–4 layers of fine bars, each offset from the one behind, so they beat into broad bands that sweep as you walk past; pick lines, rings, spokes or waves in the Design panel. Best with light behind (Backlit) or a contrasting wall.
  - **Vortex**: polygon windows turning layer by layer.
  - **Aligned**: straight spokes shared by every layer, made for gluing.
  - **Ornament**: one rosette layer, 50–150 mm. Set **copies** by Export sheets to cut a set; 16 × 70 mm fit a 12 in sheet.
- **Shape** (New bar): Round, Rectangle 3:4, or **From an SVG…**: type the path of an .svg, or drop the file on the window. The size is the shape's longer side, and the pattern is clipped to the shape inside a solid frame (18 mm on layered pieces, 6 mm on ornaments).
- **Material first**: pick the wood before making the piece. On solid wood the walls are made thicker (below).
- **Design panel**: each layer's pattern settings. Rosette bands are one drop-down per band, with + and − to add or remove one: petals, zigzag, scallop and spokes, or the guilloché and spiral bands: **wave** (two strands crossing, a chain of eyes), **braid** (three strands), **loops** (a looping strand), **spiral** (arms turning one way), **lattice** (arms both ways, curved diamonds) and **lissajous** (a chain of figure-eights).
- **Make**: layer numbers, micro-tabs and the stain plan; for glued pieces also registration pins, glue zones and map, and the outline fence.
- **Views**: Stack (as seen from the front), Exploded (every layer side by side), Sheets (the sheets exactly as they'll be cut) and **3D**: the assembled piece at its true depth, in your wood and stain, with soft shadows on the wall behind. Drag to turn it, scroll to zoom; **Exploded** spreads the layers apart, **Layer** shows one alone, **Cut away** slices it to show the stack in section, and **Save picture** writes a 2400 × 1800 PNG mock-up to the export folder. **D** switches to 3D and back. Tick **Mock-up** beside **Export sheets** to save the picture with every export.
- **Checks** (right, under the layers): every error and note in plain words; click one to go to its layer. Errors block export. Each note has an **Accept** box ("cut as is"), and there's an Accept all. The export waits until every note is accepted.
- **Changed the wood after making the piece?** "Thicken walls to N mm for this wood" appears under the material when the walls are too thin for it.

### On the command line

| Piece | Command |
|---|---|
| One ornament | `ll-cli ornament --pattern lace\|web\|flower\|rosette\|islamic\|voronoi\|sunflower\|apollonian\|doyle\|dotfield\|kumiko\|hilbert\|gosper\|julia\|chladni\|interference\|shape\|truchet\|penrose` (flow: rows of cells following the outline, best inside your own shape with `--outline-svg`, `--pitch 8` mm between rows, `--stretch 0.6` for slots across the rows like a feather's barbs; shape: a shape you write, see below, `--grow 3` to grow it 3 mm or `-3` to shrink it; chladni: a Chladni figure, `--chladni 2,5` the plate's two modes, `2,5,+` to add them instead of subtracting; interference: waves from `--sources 3` point sources, the crests cut down to `--level 0` (−0.9 to 0.9); julia: a Julia set's escape-time web, `--rings 4` equipotentials crossed by `--spokes 24` external rays, the set's own pieces cut from the solid centre, `--julia rabbit\|basilica\|airplane\|kokopelli\|double-basilica\|siegel\|san-marco\|cauliflower\|dendrite` or `--julia X,Y` for c = X + Yi inside the Mandelbrot set; apollonian: `--circles 3`–`12` round the centre one; doyle: `--doyle 8,13`, the arm counts each way; dotfield: `--seed N` for another field; hilbert, gosper: the curve scored on the face, not cut; kumiko: `--kumiko asanoha|goma|mitsukude|kikko|kagome|mitsuba|triangle|square|yotsude|octagon|shippo`; rosette: `--bands petals,zigzag,scallop`, or guilloché and spiral bands `wave,braid,loops,spiral,lattice,lissajous`; islamic: `--tiling square\|hex\|octagon\|cairo\|triangle\|trihex\|dodeca\|dodeca-tri\|rhombitri\|elongated\|rhombille\|deltoidal\|kisrhombille\|triakis\|snub-square\|snub-hex\|tetrakis\|prismatic\|floret\|hex-triangles\|rhombitri-split\|dodeca-rhombitri\|elongated-squares\|elongated-triangles`, the last five 2-uniform (two kinds of corner)) |
| A set of ornaments | `ll-cli ornament ... --copies 16 --out set.svg` → `set-01.svg`, … (16 × 70 mm fit a 12 in sheet) |
| A jali or kumiko screen | `ll-cli ornament --outline rect --width 180 --height 260 [--corner 6] [--frame 10] --pattern islamic --tiling octagon` (or `--pattern kumiko --kumiko goma`): one panel, the lattice filling it to its frame |
| Layered mandala | `ll-cli mandala --style lace\|rosette\|vortex\|aligned\|islamic\|voronoi\|sunflower\|guilloche\|apollonian\|doyle\|bokeh\|kumiko\|moire\|fractal\|opart\|julia\|chladni\|ripple --layers 7 --diameter 260 --out-dir DIR` (julia: `--julia C` as for the ornament; ripple: `--sources 6`; shape: `--shape EXPR`) |

**Shapes you write (`--shape`, or a shape band's **shape** field).** Nested calls, lengths in mm and angles in degrees; the holes are where the shape is:

- shapes: `circle(r)`, `box(w, h)` or `box(w, h, r)` (rounded corners), `polygon(n, r)`, `star(n, outer, inner)`, `line(x1, y1, x2, y2, width)`;
- combining: `union(a, b, …)`, `intersect(a, b, …)`, `subtract(a, b)` (a less b), `smooth(k, a, b, …)` (blended together over k mm), `ring(w, a)` (just a's outline, w wide);
- placing: `move(x, y, a)`, `turn(degrees, a)`, `scale(s, a)`, `mirror(a)`, `polar(n, a)` (n copies round the centre), `grid(dx, dy, a)` (copies on a grid), `twist(degrees, a)` (turned that much more for every 10 mm out);
- fields: `waves(k, spread, wavelength)`, `chladni(n, m)`.

**Folk paper-cut presets (`--folk NAME`, on `ll-cli ornament` and `ll-cli mandala`).** Ready-made shapes, scaled to the piece, each credited to the tradition it follows (the credit is printed with the cut files):

- `lowicz`: rings of leaves and dots round an eight-pointed star, after Łowicz wycinanki (central Poland), whose layered cuts suit a mandala;
- `kurpie`: a leluja (tree of life) with hearts and dots, cut from one fold, after Kurpie wycinanki (north-east Poland);
- `jianzhi`: a window flower of crescent moons, leaves and sawtooth triangles, after Chinese paper cutting;
- `picado`: flowers and small stars on a square repeat, after Mexican papel picado banners; it fills any outline, so try `--outline rect --width 240 --height 160` for a banner;
- `scherenschnitte`: a heart with tulips and smaller hearts, cut from one fold, after Swiss and German Scherenschnitte.

They're drawn in the expression language below, so a preset can't be combined with `--shape`.

For example `smooth(6, polar(6, move(44, 0, star(5, 20, 9))), circle(24))` (the default) or `twist(20, grid(24, 24, box(12, 12, 3)))`. Wood too thin is cut back to a wall and loose pieces are tied back with bars, so whatever you write cuts as one piece. In a stack, a layer whose shape differs from the one in front (not just a step of a tunnel, whose windows sit inside the front's) puts its bars behind the front's wood where it can.

Round by default (`--diameter`); `--outline rect --width 180 --height 240 [--corner 12]` makes a rectangular shadow box with the pattern in its inscribed circle and solid corners. `--outline superellipse [--exponent 4]` makes a squircle filling `--width` × `--height` (2 is an ellipse, higher squarer), and `--outline superformula [--m 8 --n1 3 --n2 4 --n3 4]` a Gielis shape `--size` across: the default is a wavy eight-lobed flower; try `--m 6 --n1 4 --n2 6 --n3 6` (a six-lobed star; glue it, as a spacer can't hide in a narrow lobe), `--m 12 --n1 15 --n2 20 --n3 3` (a scalloped badge) or `--m 4 --n1 12 --n2 15 --n3 15` (a cushion); `--outline koch [--depth 3]` is a Koch snowflake, its spikes rounded where they're thinner than the wood allows. Both cut as your own shape would, the pattern inside the frame; `ornament` takes them too. Add `--fill` to carry the pattern edge to edge, up to a solid frame (`--frame`, 18–40 mm, default 18) round the rectangle, as a kumiko panel wants: `ll-cli mandala --style kumiko --kumiko asanoha --layers 2 --outline rect --width 200 --height 280 --fill --assembly glued`. `--outline-svg heart.svg [--size 220] [--frame 18]` cuts the piece in your own shape. It uses the largest closed shape in the file (path, polygon, rect, circle or ellipse, with transforms), scaled so its longer side is `--size` mm (mandala default 200, ornament 100). The pattern is clipped to the shape inside a solid frame (`--frame`, mandala 18–40 mm so it hides the spacers, ornament 5–40 mm, default 6). Notches narrower than the minimum gap are filled, and points thinner than the minimum width are rounded, so a heart's cleft or a star's tips cut cleanly. The hang hole goes at the top of the shape, a wall in from the edge. `mandala` writes one SVG per sheet (front layer first) and `00_mandala_assembly.html`, the printable assembly sheet.

### More than one wood

`--layer-material front=walnut-3mm-20w` cuts the front from walnut and the rest from the piece's material, and N=ID works for any layer (1 = back). Each wood gets its own sheets and its own kerf. The walls and checks follow the strictest wood used, so a walnut front makes the ply layers' walls walnut-thick too.

### Regions (mandala animals)

Give shapes in your SVG an `id` (or put them in a group with one): `head`, `wing`, `eye`. Then `--region head=rosette@4` fills the head with rosette lace on layer 4, opens it as a window on the layers in front, and leaves the base pattern under it behind. `--region eye=solid@4` keeps the eyes whole on the head's layer. List smaller regions after the ones they sit in.

### Offcuts

What a sheet leaves after a cut is remembered (`ll-cli offcuts` lists it). When a later piece in the same wood needs a fresh sheet just for spacers or fence arcs, they go into a saved leftover instead, in a file named `NN_mandala_in-offcut.svg`. Put that leftover back on the bed in the corner it was cut in, then run the file. Keep your leftovers flat and labelled with the file they came from. `ll-cli offcuts drop ID` forgets one you no longer have, and `--no-offcuts` turns this off for a run.

### Inlay
In the app, **Inlay…** on Home opens the inlay window: give it the motif SVG (or drop it on the window), pick the two woods and your gap, and Export. On the command line:

`ll-cli inlay --svg motif.svg --size 60 --ground basswood-3mm-20w --insert walnut-3mm-20w --gap 0.05` writes the ground board with its pockets, the inserts (mirrored: flip them face down before pressing in), and with `--backer` a backer to glue behind. `--gap` is your per-side gap from the T8c inlay ladder. Cut pockets and inserts with the same passes, dry-fit every insert, then follow the glue-up guide the command prints.

### Lamp shades
Cut the T8b bend test (`ll-cli test-cut bend`) first. In the app, **Lamp shade…** on Home opens the lamp window: pick the shape, size, mount and bulb, watch the preview, and Export. On the command line: `ll-cli lamp --diameter 200 --height 180 --bulb A19` writes the hinged panels, the top ring with its seam strips, and the bottom ring with the socket spider. Add `--top-diameter 160` for a tapered (frustum) shade: its panels come out as curved sectors. `--sides 6` makes a hexagonal prism instead (`--diameter` across the corners): the panels fold at hinge zones at the corners (`--fold-radius`, default 20 mm), so check that radius on your bend test. Add `--window-svg motif.svg` to cut the motif through the prism's flats (the light shows through it). `--mount` picks how it's held: `uno` (a table lamp's socket shade ring, the default), `harp` (the top ring sits on a harp's finial), `pendant` (hangs from a pendant cord set), or `puck:70` (a low-voltage LED puck on the bottom ring). Open `lamp_wrap-preview.svg` to see the shade assembled before you cut (don't import it into LightBurn). To see it lit, add `--mockup lamp.png`: the shade at night, its bulb throwing the light through it onto a wall 500 mm behind, the ceiling and the table (`--day` for daylight). A frosted bulb's glow blurs fine cuts into a soft glow; `--clear-bulb` shows a clear filament bulb's sharper shadows, the one to use if you want a window's shape on the wall. In the app, **By day** and **At night** in the lamp window show the same, and you can drag to turn it. A shade that would put the bulb closer than 40 mm to the wood at its narrower end is refused. LED bulbs only.

### Sound waves
In the app, **Sound wave…** on Home: drop the recording on the window, set the trim range and the layout, and Export. On the command line:
`ll-cli soundwave --audio memo.m4a --from 0.5 --to 9 --out wave.svg` turns a voice memo (iPhone M4A, WhatsApp Opus, MP3 or WAV) into a 200 × 60 mm sound wave with hang holes at both ends; `--layout radial` makes a 120 mm sunburst round a ring instead. `--bars` sets how many bars (it says if your wood's minimum width and gap allow fewer), and `--gamma` below 1 lifts quiet speech.

### Star maps
In the app, **Star map…** on Home takes the same settings and previews the disc as you change them. Download the Yale Bright Star Catalogue's `catalog` file from VizieR (catalogue V/50, at cdsarc.cds.unistra.fr), then `ll-cli starmap --catalog catalog --date 2024-06-21 --time 22:30 --tz Europe/London --lat 51.5074 --lon -0.1278 --out sky.svg`. Use the IANA zone name for the place (it knows its past clock changes). Bright stars are holes, faint ones engraved dots; lower `--min-hole` to the smallest hole that dropped out on your extras sheet for more holes. `--moon` cuts that night's moon phase into the rim, `--lace-rim` adds a ring of lace holes, and `--label "Alice & Sam · 12 June 2024"` engraves your words along the bottom.

### Name signs
`ll-cli sign --text "The Robinsons" --out sign.svg` makes a plate with the words cut through as stencil letters (a bridge holds the middle of each O, B, e …) and two hang holes; `--height` sets the capitals (40 mm), `--style engrave` engraves them instead.

### Tile panels (Penrose tiles, hats and spectres)
`ll-cli tiles --out-dir panel` makes a wall-art panel of Penrose kites and darts, a pattern that never repeats: a 280 mm disc of 40 mm tiles inside an 8 mm border, plus a back board. `--tiling rhombs` uses rhombs instead, `--shape square` makes it square, and `--size`, `--edge` and `--border` set the sizes. `--tiling hats` uses the hat, a single shape (and its mirror image, about one hat in eight) that never repeats. `--edge` is a hat's longer sides, 20 mm by default, and the hat spans about 3½ of them. `--tiling spectres` uses the spectre, a single shape that never repeats and is never mirrored: its fourteen equal sides are bent into the same S curve, so a spectre turned over fits nowhere, and the bends are cut as true arcs. About one spectre in nine lies at an odd angle to the rest (a turned spectre). `--straight` leaves the sides straight: the same tiling, but a flipped tile then fits too, so lay them all face up. `--edge` is a spectre's side, 12 mm by default (9 mm at least), and a spectre spans about four of them. Every edge between two tiles is cut once, for both, so cut it with your normal cut settings and leave everything on the bed until the frame's outer edge is cut. Lift the pieces out together, tape over them first if they shift, and keep their places. Glue the frame onto the back board's scored outline, then each tile onto its scored place; the hairline gaps are the kerf. With `--two-woods` you get the panel twice, to cut in two woods: swap every dart (thin rhomb, mirrored hat, turned spectre) between the two panels before gluing. `--arcs` (or **Matching arcs**) scores the matching arcs: Conway's on kites and darts, Penrose's on rhombs. They join into circles and winding curves across the whole panel. Hats and spectres need none, since their shape alone keeps the pattern from repeating. In the app, **Tile panel…** on Home does the same, with a preview of the pieces; pick **Spectres** and untick **Curved sides** for straight ones.

**Puzzle** (`ll-cli tiles --puzzle`, or **Puzzle** in the Tile panel window): the same tiling cut apart to lay by hand. Only whole tiles are used (the solution), plus two spares of each kind (`--spares N`) for any that chip. Every tile is cut on its own outline, so it comes out at true size and any tile of a kind fits any place of that kind. The tiles are nested as tightly as they go, every kind packed like a tiling of its own with 2 mm between tiles (`--gap`). Hats can't tile on their own, so they pack with their half-turns, about four fifths of the sheet. The mirrored hats are cut mirrored, so every tile lies face up, as on the card. Spectres are all one shape, so they pack together, about three quarters of the sheet with 12 mm sides; laid face up, every one fits. A tray holds the solved puzzle: a ring whose opening is the solution with 0.5 mm to spare (`--clearance`), glued onto a base with that outline scored; `--no-tray` leaves it out. `--box` (**Box** in the window) adds a finger-jointed box with a lift-off lid to keep the set in: five boards with interlocking fingers about three boards' thickness wide (never under 3 mm), cut to fit snug and glued, sized to hold the tray with the spares on it (or, with no tray, the tiles loose, in layers) with 1 mm to spare round it. The lid is a board the box's outside size with a lip of four strips glued under it, the board's thickness plus the clearance in from its edges, so it drops in with 0.5 mm to spare; it's engraved "Not a toy · 14+". On 12" stock the box takes three sheets: the base, the lid, and the walls with the lip strips. Print the solution card, `00_puzzle_solution_card.svg`, at 100% (actual size): it says which paper (A4 for small puzzles, A3 for 240–280 mm), and every tile fits its place on it. It's not a toy: the tray and the card say "Not a toy · 14+".

### Mock-up pictures
`ll-cli mockup --project piece.llproj --out piece.png` (or the same options as `ll-cli mandala`) renders the assembled piece as a photo-like PNG: every layer at its true depth, the wood toned, soft shadows on the wall behind. `--stain tunnel` previews a stain plan, `--yaw`/`--pitch` turn the view, `--explode 0.6` spreads the layers apart, `--no-wall` drops the wall. The picture shows the tan smoke stain a diode leaves round the cuts on the laser side; if you mask your boards, use `--halo 0` (or untick **Smoke stain** in the app's 3D view). `--transparent` leaves out the wall and the background, for putting the piece into another picture. `--size` goes up to 8192 × 8192 px for print. To look at the piece in 3D instead, give a `.glb` file: `ll-cli mockup --project piece.llproj --out piece.glb` writes a model you can open in your phone's 3D viewer, a web glTF viewer or Blender. It has flat colours (no grain) and charred edges, and needs no GPU.

## 3. Wood: ply and solid hardwood

- `--material ID` (or the app's material picker). `ll-cli profiles` lists them: ply, basswood, mahogany, cherry, walnut, oak, padauk, purpleheart.
- **Solid wood and grain:** a wall that bridges across the grain is short grain and snaps easily, so the check asks for a × the minimum width there: a = 1.5 for walnut, cherry, mahogany and basswood, 1.8 for oak, padauk and purpleheart, 1 for ply.
  - The designs follow the wood: their walls are max(2.5 mm, a·w + 0.2 mm). That's 3.5 mm on walnut, 4.7 mm on oak and 2.5 mm on ply.
  - `--grain x|y` says which way the grain runs on the bed (x = left ↔ right, the default).
- **Boards:** `mandala --sheet 600x140` nests the layers along a board instead of a 12 in sheet.
- **Allergens:** mahogany, oak, padauk, purpleheart and walnut dust and smoke are known sensitisers; the assembly sheet warns for them. Vent outdoors.

## 4. Spaced or glued

### Spaced (default)
- Layers stand apart on spacer stacks (2 × 3 mm by default, `--spacers-high N`). Each layer behind the front has its spacer spots and its number scored on it; the spacers are checked to stay hidden from the front, even tilted 30°.

### Printed edge combs (`--combs`, or Make → Edge combs (3D printed))
Instead of spacer stacks, four flat combs printed on a 3D printer hold the layers by their rims, at the upper right, lower right, lower left and upper left. No spacers are cut or scored. Export writes `combs.3mf` (the four combs on a Bambu Lab X2D plate, in Bambu PLA Basic Black) and `comb.stl` (one comb) beside the sheets.
- **Printing:** print them flat, as laid out. Set Bambu Studio's elephant-foot compensation to 0 for them: the combs' first 0.3 mm is already shrunk for it. The 3MF is generic, so pick the filament in Bambu Studio.
- **Fit:** each slot is its layer's thickness plus 0.15 mm, until you measure your printer: `ll-cli print-coupon` writes a bar with 11 slots, the ply's thickness −0.1 to +0.4 mm, numbered in hundredths of a mm. Print it like the combs, push a ply scrap into each slot, and give the snuggest that goes all the way without forcing to the combs: `+10` is `--comb-fit 0.1`. In the app, enter it once in Preferences → 3D printer → Comb fit; every new comb uses it, and the project records it. `ll-cli print-coupon --hardware` prints a second coupon for the hardware: magnet pockets for 6×3, 8×3 and 10×2 mm magnets (0.05 mm under to 0.15 mm over, numbered in hundredths), 4.0, 4.1 and 4.2 mm holes for M3 heat-set inserts, and 1.75 mm filament pin holes (0.05 to 0.25 mm over). Press, melt and push each in to see which fits; the parts that use them come later in M4. `ll-cli print-coupon --bond` is the bond test, for printing with both nozzles. `bond_test.3mf` has a white PLA tab and a black PETG tab printed overlapping in a 10 mm half-lap (FUSE), and a PLA tab with a dovetail and a PETG tab with its socket, printed apart (CLIP). `bond_interlock.3mf` repeats the overlapping tabs for you to slice with the slicer's beam interlocking turned on. Slide the CLIP tabs together, hook a finger through each tab's hole and pull each pair apart by hand. PLA and PETG printed touching usually part easily, which is why LL Studio never prints them touching by default. If the interlocked pair holds like a single piece, interlocking is worth using. The printed frame, diffuser and jig corners are shaped by your outline, so each is checked for walls under 0.84 mm and gaps under 1 mm (the X2D's 0.4 mm nozzle): if a sharp point or narrow notch fails, the export warns you and says where on the design, and you should look at that place in the slicer's preview before printing. If a sheet measures thicker or thinner than `--thickness`, give that layer its own: `--layer-thickness 3=3.2` (1 = back; `front` for the front layer). If your ply varies and you'd rather not measure each sheet, add `--crush-ribs` (Make → Crush ribs in the comb slots): each slot is 0.3 mm wider, with a small 0.3 mm rib on each wall that squashes as the layer goes in, so a sheet up to 0.3 mm thinner or thicker than the slot was drawn for still holds. Fingers must be 3 mm wide, so the gap must be at least 3.15 mm (two spacers high on 3 mm ply is 6 mm).
- **Rims:** every layer needs solid wood 3.5 mm in from the edge where a comb stands; a warning names any layer without it.
- **Assembly:** stand the combs slots up, push the back layer into the first slot of each, then the rest in order. Glue in the slots is optional.
- Not with the stacked-ring frame or a glued piece.

### Filament for the printed parts

The BOM ends with one line per filament the printed parts use (combs, frame, jig corners, diffuser, keyhole insert): grams and metres, summed over every part in that filament. It's an estimate from the part's shape, without the slicer's purge or any supports, so the slicer's figure will be a little higher. To see the cost too, enter your prices per kg once in Preferences → 3D printer → Filament prices, one line per row, e.g. `Bambu PLA Basic=19.99`. A line's name prices all its colours, and a full name like `Bambu PLA Basic Black` prices just that colour. On the command line: `--filament-price "Bambu PLA Basic=19.99"`, repeated for each line. There's no currency: the cost is in whatever your prices are in.

### Glued (`--assembly glued`, or Glued in the New bar)
- **Pins:** two 3.1 mm holes per layer behind the front for 3 mm dowel or brass rod. They are 150° apart, so the stack only fits one way round.
- **Glue zones:** where two layers share wood, kept 1.75 mm back from every opening. They are lightly engraved (black, layer 00, run first) to bare the wood through any sealer, and drawn on the assembly sheet's glue map.
- **Glue checks:** a note if a layer's glue area is under 8% of it, or if part of it is more than 35 mm from any glue. The **aligned** style is the one that glues well; the lace and rosette styles are made for spacing.
- **Fence** (`--fence`): an 8 mm ring around each layer behind the front. Stack the rings on a board to hold the outline while gluing. A round piece too big for a whole ring on the sheet (290 mm on 12 in) gets each ring as arcs on their own sheets, 0.2 mm clear of the layer. Glue the first course to the board around layer 1, then each next course with its joints over the middle of the arcs below, like brickwork. A piece that isn't round gets 2 L-shaped corner locators per course instead. With a 3D printer, add `--printed-jig` (Make → Printed jig corners) to print 2 corners as tall as all the courses (`jig.3mf`), so you don't cut a pair for every layer. Tape them to the board around layer 1, put tape on their inner faces so squeeze-out doesn't stick, and drop each layer in. If the pair doesn't fit the bed, the locators are cut as before.

### Stacked-ring frame (`--ring-frame`, or Make → Stacked-ring frame)
A frame that stays on the piece. Every layer is cut with an 8 mm ring around it, plain rings make up the depth of the stack (layers and spacer gaps), and a lip overlaps the front layer's rim by 3 mm. Glue the rings in a stack, set the stack in from the front, back layer first, and glue the lip on. It hangs from the back layer's hang hole, or add `--frame-back` (Make → Back panel and hanger) for a back panel with a keyhole hanger plate: glue the panel on scored face out, the two plates on the scored rectangle, and hang it on a nail. With a 3D printer, add `--printed-keyhole` (Make → Printed keyhole insert) to print one PETG insert (`keyhole.3mf`) instead of cutting the two plates. Print it keyhole face down with no supports and glue it in the rectangle with epoxy or CA; wood glue doesn't hold PETG. Up to 274 mm on 12 in sheets; spaced pieces take a sheet per plain ring. With a 3D printer, a piece up to 229 mm across can have its frame printed in one piece instead: `--printed-frame` (Make → Printed frame) writes `frame.3mf`, the same 8 mm walls to the stack's depth with a lip over the front layer's rim. Print it front face down (no supports), lay it face down, drop the finished stack in from the back, front layer first, and fix the back layer's edge with a few dots of CA or epoxy. It isn't offered for a backlit piece. With edge combs (`--combs`) as well, the combs lock into the frame and nothing needs glue: the frame has a notch in its walls for each comb, the combs are open at the front (the lip holds the front layer), and the walls are as deep as the combs are long. Stand the combs on their open ends, push in every layer but the front, starting from the one behind it; lay the front layer face down on the lip, then lower the combs and layers in, each comb down its notch, so the open front slots take the front layer's rim. With `--frame-back` the screwed-on panel holds the combs in; without it, put a dot of CA at each comb's back end. A bigger round or rectangular piece gets its printed frame in pieces that each fit the bed (a 260 mm circle is 4 quarters; a rectangle splits at its corners, its sides lying across the bed's diagonal if they must, so a side up to about 310 mm stays whole; a longer side is also cut at its middle). The pieces are packed onto as few plates as they fit, nested and turned as needed: `frame.3mf` when they share one plate (a 260 or 290 mm circle's quarters do), else `frame_plate_1.3mf`, `frame_plate_2.3mf` and so on, plus an STL of each piece. Print them the same way. Join them into a ring face down on a flat table first. Each piece has the inner half of the wall sticking out at one end and the outer half at the other: drop each inner lap down inside the next piece's outer lap. Push a pin cut from 1.75 mm filament (as long as the frame is deep; the BOM says how long) into the hole in each joint, and wick CA into the joints. Then fit the stack as above. The laps have 0.2 mm of clearance so the last piece goes in. If yours are loose or won't go together, print `ll-cli print-coupon --joints` first: five pairs of frame wall joined by the same half-lap at 0.10, 0.15, 0.20, 0.25 and 0.30 mm, the clearance pressed into each inner piece in hundredths. Push each pair together with a pin and give the snuggest that goes by hand to `--frame-joint 0.15`, or enter it once in Preferences → 3D printer → Frame joint; the project records it. Silhouettes aren't split: use the ring frame for a big one. Add `--frame-back` (Make → Back panel and hanger) to a printed frame and it gets a laser-cut back panel that screws on: the frame has a pocket for an M3 heat-set insert in its back edge, 4 of them (2 per piece when it's in 2 or 3 pieces, 1 per piece otherwise, away from the joints), and the panel has a 3.4 mm hole over each. Press the inserts in with a soldering iron before the stack goes in, drop the stack in, and screw the panel on (the BOM gives the screw length: M3 × 8 mm on 3 mm ply). The panel holds the stack against the lip, so the stack needs no glue and comes out again. The hanger plates, or the printed keyhole insert with `--printed-keyhole`, go on the panel as on the ring frame's. The pockets are 4.0 mm across and 6.5 mm deep, for inserts up to 6 mm long. If the hardware coupon (`print-coupon --hardware`) says 4.1 or 4.2 suits your inserts better, give it to `--insert-hole`, or enter it once in Preferences → 3D printer → M3 insert hole. The stack must be at least 7.5 mm deep, so a 2-layer glued piece gets no panel, and the panel must fit your sheet: on 12 in stock, pieces up to about 277 mm across.

### Backlit (`--backlit`, or Backlit in the New bar)
`--through-dots` adds a ring of small holes through every layer's rim, lined up, for a halo of light dots. For a piece lit from behind: the back layer is left out, and an opal acrylic diffuser (bought; a diode can't cut it) stands 18 mm behind on spacer stacks, with the light behind it. The Stack view glows where light passes straight through every layer, and the status bar gives the share of the window. Under 5% looks dark: use larger openings toward the back, or fewer layers.

With a 3D printer, `--printed-diffuser` (Make → Printed diffuser) prints the diffuser instead: the outline, 0.8 mm of white PLA, written as `diffuser.3mf` beside the sheets. Print it flat on the textured plate with every layer solid, one wall loop and no ironing. It is printed only up to 246 mm, where it fits the X2D's bed; bigger pieces keep the acrylic. To choose the thickness, `ll-cli print-coupon --diffuser` prints four squares from 0.4 to 1.2 mm (1 to 4 holes): hold each 18 mm in front of your light and take the thinnest that hides every LED. Then give it as `--diffuser-thickness 0.6`, or enter it in the app's Preferences → 3D printer → Diffuser. If you have no 3D printer, choose No printer there (or in the first-run questions) and Make stops offering printed parts.

## 5. LightBurn

- Open each SVG. Turn **Optimize cut path off** (the file order is the cut order) and set **kerf offset 0** on every layer (kerf is already in the file).
- **Layers:**
  - 00 (black) engrave, light: glue zones only;
  - 01 (blue) score: spacer spots, layer numbers, hold-down crosses;
  - 02 (red) holes;
  - 03 (green) outlines. Your extra release pass goes on this layer.
- **Hold-down:** the small crosses in the waste beside each layer mark where pins or magnets go. Put one on each before you start.
- **Micro-tabs** (`--tabs`): each layer behind the front stays held by four 0.4 mm tabs. Lift the sheet out whole, cut the tabs from the back with a knife, and sand the nubs.
- **Front layer first:** it's the most detailed, so a failed cut wastes one sheet.
- **Time:** the assembly sheet estimates each sheet's cutting time. The estimate uses default motion settings until a sheet has been timed (see `docs/TESTS_TODO.md`).
- **Other programs** (`--software`, or Laser software in Preferences or the Cut it view; the assembly sheet repeats these steps):
  - **xTool Creative Space** (`xcs`) and **LaserGRBL** (`lasergrbl`): one SVG per operation, `NAME_1-score.svg`, `NAME_2-holes.svg`, `NAME_3-outlines.svg` (plus `_engrave` for glue zones), numbered in run order. Every file is the full sheet size, so they line up. In XCS, import them all at the same position and give each its own processing. In LaserGRBL, run them as separate jobs in number order without moving the sheet. Set speed, power and passes yourself from the layer settings on the assembly sheet, and set kerf offset 0.
  - **Glowforge** (`glowforge`): one file; the colours are the steps. Order them black, blue, red, green, with kerf offset off. The app orders paths within a step itself, so the heat-spreading order is lost. Give LL Studio its cut area as the sheet size (about 279 × 495 mm; measure yours).
  - **K40 Whisperer** (`k40`): the outlines are merged into red, after the holes.
- **Safety on every job:** vent outdoors; wear laser glasses rated OD5+ for 445–455 nm; keep an extinguisher at hand; cut on a honeycomb or metal tray; never leave the laser running.

## 6. Finish

- **Seal or stain before cutting**, not after: you can't sand or brush inside lace. Let lacquer cure 24 h before lasering. Don't mask lace layers.
- **Seal both faces of spaced layers alike** so they don't cup.
- Water-based stain warps 3 mm sheet: weight it flat.
- After cutting, spray finish only.
- **Stain plans** (`--finish tunnel|ombre|alternate`, or Make → Stain plan) print a per-layer strength table on the assembly sheet.

## 7. Where things live

| What | Where |
|---|---|
| Exports and projects | `Documents\LL Studio` (the app's Folder box; remembered) |
| Your profiles (tested materials) | `%APPDATA%\LL Studio\profiles` (or `LL_STUDIO_PROFILES`) |
| Recovery and Home state | `%APPDATA%\LL Studio\recovery` and `shell.ron` beside it |

The changelog (`CHANGELOG.md`) lists every change to the cut files, and when to regenerate a file.
