# ADR-0007: SVG curve and order policy
- **Status:** accepted, 2026-11-22 (decided by M0 T5; results in `docs/spikes/M0-lightburn.md`).
- **Context:** export refits arcs and biarcs (PLAN §6.1). M0 T5 imported the same shapes into LightBurn as SVG `A` arcs, cubic Béziers and polylines, plus a layer/order sheet, on the owner's setup.
- **Findings:**
  - **Arcs and cubics:** both import at exact size (circle 50 × 50, rounded rectangle 40 × 30) as smooth 4-node curves.
  - **Polylines:** the inscribed polyline circle measured 49.971 × 49.986. That is exactly the written geometry, which shows LightBurn keeps coordinates but an inscribed polygon loses size.
  - **Preview times:** equal (0:58–0:59).
  - **Order:** file order is kept with optimisation off.
  - **Fill:** an SVG `fill` does not make a LightBurn Fill layer.
- **Decision:**
  1. **Arcs first.** The writer emits circular arcs as SVG `A` commands, with radius and endpoints quantised to 1 µm and written from integers (ENGINEERING §8). This is exact. A 4-segment cubic circle would be off by ≈ 2.7×10⁻⁴·r (≈ 7 µm at r = 25 mm).
  2. **Cubics** only for curves that aren't arcs (none are planned before M3).
  3. **Polylines** only as a fallback, **circumscribed**: vertices are placed so the polygon contains the true curve within the tolerance, so parts never come out small. The linter rejects inscribed flattening of a source arc.
  4. **Order:** the SVG element order **is** the cut order (front sheet first; holes before outlines; release cuts last). LightBurn optimisation must stay off, which the "Cut it" panel states.
  5. **Engrave fill:** colour 00 relies on LightBurn layer 00 being set to **Fill**. The owner sets up layers himself (no template, 2026-11-22). The SVG still writes `fill` for viewers, but the app never assumes it, and the "Cut it" panel reminds once.
- **Consequences:** the M1 biarc refit is worth building, because arcs are the primary output. The T3 writer and linter follow points 1–4. The "Cut it" reminder carries point 5. Node counts stay low, which also helps GRBL streaming.

## Update (2026-12-25): arcs are fitted through the wobble
- **Where lines cross, points are rounded to a 10 µm grid,** so a smooth curve's points lie a few µm to either side of it, and now and then it bends the other way. The fitting used to stop there: a guilloche layer came out as 2,678 short pieces.
- **Now an arc is the one that passes nearest to all the points of its run,** through the first and the last, whichever way single sides bend. It's accepted as before: checked as written, within the tolerance + 1 µm of every point and twice the tolerance + 1 µm of every side. The same layer is 733 pieces.
- **Curves are drawn finely enough for it.** Arcs with a fixed number of sides had facets up to 60 µm deep, which no arc within tolerance fits. `ll_gen::sides` gives each curve as many sides as keep it within 5 µm.
