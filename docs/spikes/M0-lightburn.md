# M0 T5: LightBurn import results

Test from `fixtures/lightburn-t5/README.md`; decides ADR-0007.

- **Date:** 2026-11-22 (recorded)
- **LightBurn version:** latest release (exact number not yet recorded)
- **Laser:** Atomstack A20 Pro
- **Optimisation off, kerf offset 0 on every layer:** yes (per the checklist)

## Sizes and curves
| File | Circle W × H (mm) | Rectangle W × H (mm) | Circle node count | Smooth curve or segments? | Preview time |
|---|---|---|---|---|---|
| `t5-arcs.svg` | 50 × 50 | 40 × 30 | 4 | smooth curve | 0:58 |
| `t5-cubics.svg` | 50 × 50 | 40 × 30 | 4 | smooth curve | 0:59 |
| `t5-polylines.svg` | **49.971 × 49.986** | 40 × 30 | 64 | many segments | 0:58 |

Pass: every size within ±0.01 mm of 50.000 / 40.000 × 30.000. **Arcs and cubics pass; polylines fail the circle.**

**Why the polyline circle is small:** this is the geometry that was written, not an import error. The fixture's 65-gon has its vertices on the circle, so its flats sit inside it. The x-extent loses 25·(1 − cos(π/65)) = 0.029 mm, giving 49.971, which matches the reading exactly. LightBurn therefore preserves imported coordinates exactly; it merged the closing node, so it shows 64 nodes.

## Layers and order (`t5-layers-order.svg`)
- **Layers:** reported "layers order correct"; colour boxes not ticked [to confirm: all four layers 00–03 appeared with the right colours].
- **Black square imported as a filled shape:** **no.** SVG `fill` doesn't set LightBurn's Fill mode. A layer's mode (Line/Fill) comes from LightBurn's layer settings, so the template must set layer 00 to Fill.
- **Cut order seen in Preview:** correct (file order kept with optimisation off).
- **Each square 20.000 × 20.000:** correct.

## Template
- **Not needed** (owner, 2026-11-22): the owner sets up the LightBurn layers himself. The only requirements: layer 00 in Fill mode, optimisation off, kerf offset 0.

## Conclusions → ADR-0007
1. Write curves as **SVG `A` arcs**.
2. **Cubics** only for curves that aren't arcs.
3. **Polylines** only as a fallback, and then **circumscribed**: the offset is chosen so the true shape stays within tolerance, never inscribed.
4. **Order:** file order is the cut order.
5. **Engrave:** fill comes from the LightBurn layer mode (00 = Fill), not the SVG.
