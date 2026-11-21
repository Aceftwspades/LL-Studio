# Glossary (names in code match these)

| Term | Meaning |
|---|---|
| **w / w_e** | minimum solid width; effective after kerf (`w + kerf_eff`) |
| **g / g_e** | minimum gap; effective (`max(g − kerf_eff, kerf_eff)`) |
| **kerf_top / kerf_bottom / kerf_eff** | cut width at the top and bottom faces (diode taper); the value used for a given check |
| **char_halo** | darkened band either side of a cut on the front face |
| **reveal** | visible ledge of a layer around the layer in front of it |
| **V_i / U_i** | visible region of layer i / union of all layers in front of i |
| **hidden region** | part of a layer covered by layers in front, adjusted for viewing angle (parallax) |
| **face / face filter** | a cell of the planar arrangement / the rule deciding whether a face becomes a hole or stays solid |
| **suspect zone** | an area changed by booleans or construction, so it gets full `classify()` checks |
| **classify / clean** | thin-part analysis (island, neck, protrusion, cusp) / its repair pass |
| **C0–C4** | composition steps (holes, motifs, cut-outs, iso windows, bands) |
| **stage / checkpoint** | a pipeline step with a key / a stage whose output is cached |
| **rev / ModelRev** | model revision number, used to drop stale results |
| **Edit / Intent** | an undoable model change / a non-undoable request (export, cancel, view) |
| **Issue (Hard/Advisory/Info)** | a design finding: blocks export / needs acknowledgement / informational |
| **sheet / stock / finish group** | a physical board / its profile / layers sharing one paint or stain |
| **release cut** | the final outline cut (colour 03), after all holes |
| **coupon** | a calibration test piece whose measurements update profiles |
| **form** | kind of piece: shadow box, ornament, lamp shade, inlay, tile set |
| **assembly** | spaced, glued or backlit construction |
| **source** | where a pattern comes from: generated, sound wave, star map, text |
