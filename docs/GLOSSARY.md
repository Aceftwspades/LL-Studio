# Glossary (names in code match these)

Status: v3, 2026-11-21, frozen after round 17. Round 16 added the "UI word" column. Code uses the **term**; the interface uses the **UI word** (UI_DESIGN §3.1).

| Term (code) | UI word | Meaning |
|---|---|---|
| **w / w_e** | minimum width | minimum solid width; effective after kerf (`w + kerf_eff`) |
| **g / g_e** | minimum gap | minimum gap; effective (`max(g − kerf_eff, kerf_eff)`) |
| **kerf_top / kerf_bottom / kerf_eff** | kerf | cut width at the top and bottom faces (diode taper); the value used for a given check |
| **op class (inner / release)** | cut type | holes vs final outlines; stored separately because extra release passes widen the kerf |
| **kerf_x / kerf_y** | — | kerf along each machine axis (a diode spot is rectangular) |
| **kerf comb** | kerf comb | test-cut strips in a window whose end gap gives kerf without calipers |
| **grain factor a** | — | how much wider a bridge across the grain must be than one along it (ply: 1) |
| **char_halo** | scorch | darkened band either side of a cut on the front face |
| **reveal** | reveal | visible ledge of a layer around the layer in front of it |
| **V_i / U_i** | — | visible region of layer i / union of all layers in front of i |
| **hidden region** | hidden area | part of a layer covered by layers in front, adjusted for viewing angle (parallax) |
| **neck** | thin bridge | a narrow strip of material joining two larger areas |
| **bar** (`ll_core::bridge`) | bar | a strip of wood added across a hole to hold a piece that would fall out, or that hangs by too little |
| **hang / reach** (`ll_core::hold`) | — | a part held by one narrow place only / how far it goes from there, or from the bars that hold it |
| **face / face filter** | — | a cell of the planar arrangement / the rule deciding whether a face becomes a hole or stays solid |
| **suspect zone** | — | an area changed by booleans or construction, so it gets full `classify()` checks |
| **classify / clean** | — | thin-part analysis (island, neck, protrusion, cusp) / its repair pass, which runs **before** construction |
| **construct** | — | adds rims, spokes, labels, jig and tabs; validated, never cleaned |
| **finalize** | — | refit arcs, simplify and snap: produces the **written geometry** that is validated and exported |
| **C0–C4** | — | composition steps (holes, motifs, cut-outs, iso windows, bands) |
| **stage / pinned stage** | — | a pipeline step with a key / a stage whose current output is pinned in the cache |
| **LOD (Coarse/Full)** | — | level of detail; Coarse while dragging, Full for checks and export |
| **rev / ModelRev** | — | strictly increasing revision number of committed model roots, used to drop stale results |
| **Edit / Intent** | — | an undoable model change / a non-undoable request (export, cancel, view, ack, preview) |
| **Document** | project | the undoable project plus acknowledgements and history (not undoable) |
| **Issue: Hard / Advisory / Info** | **error ✕ / note to check ⚠ / info ⓘ** | a design finding: blocks export / needs acknowledgement / informational |
| **ack** | **Cut as is** | acknowledging a note to check; survives undo |
| **FixAction** | named fix (e.g. "Thicken bridge") | a one-click Edit that resolves an issue; previewed on hover or focus |
| **choice** (`ll_gen::choice`) | a row under **Pattern** | something a style lets you choose for the whole piece (its rings, its window, its motifs); the recipe keeps it |
| **re-roll / shuffle** | **Re-roll / Shuffle** | draw one layer's pattern again (a new seed) / draw every unlocked choice of the piece again |
| **made** (`Project::made`) | "as the recipe made it" | the piece without what you changed by hand on its layers; an arrow puts a part of it back |
| **sheet / stock** | sheet / wood | a physical board / its profile; stock kind is sheet (ply) or board (solid wood, width and grain axis required) |
| **finish plan** (`FinishPlan`) | Paint & stain | per-layer paint or stain choices of a piece |
| **paint group** (`PaintGroup`) | paint group | layers sharing one paint or stain; with the stock it forms the nest key |
| **release cut** | — | the final outline cut (colour 03), after all holes |
| **coupon** | **test cut** | a calibration test piece whose measurements update profiles |
| **fit ladder** | Fit ladder | inlay test cut: insert/pocket pairs at stepped gaps |
| **registration pins** | registration pins | dowel holes in hidden areas that line up layers |
| **H_i** | hidden area | part of layer i covered by the layers in front, eroded for viewing angle in spaced mode |
| **JobSetup** | — | what a project is cut from: the laser, the piece's wood, the layers in another, and the stain plan |
| **Stock** (`ll_engine::stock`) | wood | the same with the laser's settings for each: what the checks, the files, the times and the pictures go by |
| **FirstCutProgress** | Your first cut | the guided first-run sequence: test cut → ornament → mandala |
| **ShellState** | — | app state outside a project: Home, recents, preferences, recovery |
| **form** | **piece type** (used in UI: "Piece type & assembly") | shadow box, ornament, lamp shade, inlay, tile set |
| **assembly** | assembly | spaced, glued or backlit construction |
| **source** | pattern source | where a pattern comes from: generated, sound wave, star map, text |
| **adapter / target_software** | laser software | the per-program export variant (LightBurn, XCS, …) |
| **flexure** | bend zone | kerf-bend pattern that lets ply bend (lamp shades) |
| **engine fingerprint** | engine (About) | 8-hex identifier of the geometry engine (ARCHITECTURE §10) |
| **format** | — | schema version number of a project or profile file |
