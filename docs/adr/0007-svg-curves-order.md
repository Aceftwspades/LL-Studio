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
  4. **Order:** the SVG element order **is** the cut order (front sheet first; holes before outlines; release cuts last). LightBurn optimisation must stay off, which the "Cut it" panel and the template guide state.
  5. **Engrave fill:** colour 00 relies on the LightBurn template setting layer 00 to **Fill**. The SVG still writes `fill` for viewers, but the app never assumes it. The template guide (UI_DESIGN §4.6, "Make one in 2 minutes") lists 00 Fill, 01 Line (score), 02 Line (cut), 03 Line (release, +1 pass).
- **Consequences:** the M1 biarc refit is worth building, because arcs are the primary output. The T3 writer and linter follow points 1–4. The template guide carries point 5. Node counts stay low, which also helps GRBL streaming.
