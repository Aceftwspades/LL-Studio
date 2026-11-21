# LL Studio — UI & UX Design Spec

Status: **v4.1, 2026-11-21, frozen after review round 17**. Round 17 added the control map (§10.1), the guided test cut, results-to-profile mapping, M2a Make and Export layouts, per-sheet LightBurn settings, band/lock/history behaviour, undoable checks, egui focus mechanics, shortcut fixes, the GPU setting, solid-wood grain and safety. v4 (round 16) covered the UX walkthroughs and the cross-document audit. v3 (round 15) added the per-milestone scope, the "Cut it" panel, recovery, the naming pass and the egui 0.37 prototype facts. **Top-priority reference for all UI work.** **Owner priority: the GUI is very important; layered patterns come first; accuracy over speed.**
Companions: `ENGINEERING.md` (rules, performance budgets), `ARCHITECTURE.md` (ViewModel §12, Intents/Edits §6, threads §5), `GLOSSARY.md` (terms and UI words).
All sizes are **egui points**. *Italic text inside wireframes is an annotation, not UI copy.*

Tags: **[S]** sourced, **[D]** decision, **[V]** verify, **[✓]** verified.

---

## 1. Lessons from other tools
| Tool | Lesson |
|---|---|
| **LightBurn** | Dense, "packed with buttons", a v2.1 complaint that the UI eats the viewport, font-size complaints, frustrating errors [S] → Keep the canvas sacred, use readable type, write plain-language errors |
| **xTool Creative Space** | Easy but basic; feature removals resented [S] → Easy *and* deep |
| **Figma UI3** | Work at the centre; selection action header; Minimize UI; floating panels criticised [S] |
| **Blender** | Single-column properties [S] |
| **Rerun (egui)** | RON design tokens, Inter, list items, command palette: proof that egui can be polished [S] |
| **Generative tools** | Thumbnail presets first, variations, seeds, history [S] |
| **Vector and laser tools** | Hold Space to pan; Ctrl +/− zooms the canvas [D] |

## 2. Principles
1. **Canvas first**, with docked single-column panels and **Focus mode (F)**.
2. **Never a blank canvas**: samples on Home; New piece starts from templates.
3. **Progressive disclosure**: 3–6 key controls per section, "More", Advanced.
4. **Explore safely**: undo everything; Shuffle and Variations never lose work; locks.
5. **Always-live preview**: background checking; no blocking modals.
6. **Problems are guidance**: on canvas, one-sentence why, **named fixes** ("Thicken bridge", "Remove petal"), never a generic "Fix". A fix previews its effect on hover **or keyboard focus**.
7. **Discoverable first, fast later**: labelled buttons show their shortcuts; **Ctrl K** palette.
8. **Calm and consistent**: one accent, one icon set, one spacing scale.
9. **Speak maker**: plain words from GLOSSARY's "UI word" column. No "DFM", "adapter", "NFP", "sender" or "coupon" in the UI ("test cut").
10. **Hide what isn't built**: no "coming soon" teasers. **Everything with a milestone declares `since`**: forms, sections, samples, onboarding steps, drop routes, export groups, test cuts and families. The shell reads it (§3.4).
11. **The job doesn't end at the SVG**: the app guides you through LightBurn and the bench (Export → "Cut it", §4.6).
12. **Accuracy first**: the app never hides an estimate. "~" marks anything uncalibrated, and export is blocked until every note is checked.

## 3. Information architecture
### 3.1 Screens and naming
| Screen | Contents |
|---|---|
| **Home** (§3.5) | New piece · Open… · **Recent** · **Samples** (by `since`) · **Your first cut** card until done · **Pending test cuts** ("Fit ladder cut? [Enter results]") · **Your setup** · Calibration status · Help · Preferences |
| **Project window** | workspaces **Design · Make · Export** (top-bar tabs) |
| **Calibration hub** (§3.6) | test cuts per (laser, wood) with status and the values each set |
| **Preferences** · **Help** · **Profiles** | (§9) |

**Naming pass (one name per concept; full list in GLOSSARY):**

| Use | Instead of |
|---|---|
| Make | Build |
| Laser software | sender / adapter |
| Assembly: Glued / Spaced / Backlit (each with a thumbnail and a one-line trade-off) | construction |
| Bend zones | flexure zones |
| Top & bottom rings | rings |
| Paint & stain · **paint group** | finish · finish group |
| thin bridge | neck |
| Penrose kite & dart / Penrose rhombs | P2 / P3 |
| **test cut** | coupon |
| **error ✕ / note to check ⚠ / info ⓘ** | Hard / Advisory / Info |
| **[Cut as is]** (acknowledge a note) | OK / acknowledge |
| **[Go to]** | Go |
| **Shuffle** (whole piece) · **Re-roll band** | re-seed |
| **Bulb & fitting** | Light (lamp-shade section) |
| "Arranging pieces… 62%" | NFP progress |

### 3.2 Project window (≥ 1440 pt)
```
┌ ◉ Lotus Mandala ▾   [Design] Make  Export                   ↶ ↷   ⌕ Ctrl K   ?   ⚙ ─────────────┐
│ DESIGN               │                                             │ LAYERS              7    │
│ ▸ Piece type & assembly│                                             │ ▣ 7 Front        ⚠ 1     │
│ ▸ Outline            │                                             │ ▣ 6 Detail               │
│ ▾ Pattern            │                CANVAS                       │ ▣ …                      │
│   Source  Generated ▾│                                             ├──────────────────────────┤
│   Family  Mandala ▾  │                                             │ INSPECTOR                │
│   Folds  12 ◂▸       │        ┌───────────────────────────────┐    │ Layer 7 · Front          │
│   ▸ More…            │        │ [2D stack|Exploded]  ⊡ fit  ±  │    │ min width 2.0 mm ⓘ       │
│ ▸ Layer count & spacing│      └───────────────────────────────┘    │ ⚠ thin bridge 0.8 mm     │
│ ▸ Paint & stain      │                                             │ [Thicken bridge] [Go to] │
│ [⟳ Shuffle R] [⊞ Variations V]   ▫▫▫▫▫ history                     │                          │
├──────────────────────┴─────────────────────────────────────────────┴──────────────────────────┤
│ ✕ 0 · ⚠ 1 · 20 W diode ▾ · Birch 12″ ▾ · 3 sheets · ~1 h 48 m · Checking… 62% [Cancel]        │
└───────────────────────────────────────────────────────────────────────────────────────────────┘
```
*Glyphs are placeholders for Phosphor icons. Source options other than Generated appear from M2p.*

- **Project menu** ("◉ Lotus Mandala ▾"):
  - New piece… Ctrl N
  - Open… Ctrl O
  - Open recent ▸
  - Save Ctrl S
  - Save as… Ctrl Shift S
  - Export project without personal data… (from M2p)
  - Show in folder
  - Close project Ctrl W (returns to Home)
- **Title and closing:**
  - The window title is "● Lotus Mandala — LL Studio"; ● means unsaved (`rev ≠ saved_rev`).
  - Ctrl S on an Untitled project opens Save as… with "Lotus Mandala.llproj" in the project folder.
  - Closing the window with unsaved work is intercepted (`viewport().close_requested()` + `ViewportCommand::CancelClose`) and shows the §3.9 prompt.
- **Top-bar icons, each with a tooltip:**
  - ↶/↷: undo/redo
  - ⌕: palette
  - **?**: Help menu (§9)
  - **⚙**: Preferences (Ctrl ,)
  - The theme (System/Dark/Light) lives in Preferences and the palette.
- **Canvas toolbar** (floating, bottom-centre; segmented):
  - The **canvas modes the form registers** (§3.3).
  - ⊡ fit (Ctrl 0), zoom ± (Ctrl +/−).
  - When a form has no layers, the left section "Layer count & spacing" is replaced by the form's own sections.
- **Status bar:**
  - `✕ errors · ⚠ notes to check`.
  - "~" values have the tooltip "Estimate: do a test cut to firm it up".
  - Cost/margin is **hidden by default** (Preference "Show cost & margin").
  - The **laser and sheet chips open Job setup** (§3.7).
  - **Long jobs show progress here** with [Cancel].
  - Below 600 pt of window height the bar shows icons only.
- **Variations (V)** replace the canvas with a 3×3 grid until Esc or a pick (§4.3).
- **Breakpoints:** logical width from `ctx.content_rect()` (egui 0.37 [✓]).

  | Width | Behaviour |
  |---|---|
  | ≥ 1440 pt | full three columns (left 280, right 300) |
  | 1100–1440 pt | panels narrow to their minimums (left 240, right 260) |
  | < 1100 pt | right panel becomes a **rail** |
  | < 900 pt | both panels become rails |

  - **Rail:** 36 pt wide, icons with tooltips. Clicking opens the panel as a 320 pt overlay above the canvas; Esc or a click outside closes it.
  - **Minimum window:** 800 × 500 pt. Export content sits in a ScrollArea.
  - **Test configurations:** 1920×1080 @125% (1536 pt, full layout), 1920×1080 @175% (1097 pt, right rail), 1280×720 @150% (853×480 pt, both rails, short height).
- **Docking:** fixed, resizable, collapsible panels with "Reset layout".

### 3.3 Form-specific sections
**Pattern source** (*Generated / Sound wave / Star map / Text*, from M2p) is available in **every form that has a Pattern section**.

| Form (since) | Design sections | Right list | Canvas modes |
|---|---|---|---|
| **Shadow box** (M2a) | Piece type & assembly · Outline · Pattern · Layer count & spacing · Paint & stain | Layers | 2D stack · Exploded · Sheet layout (in Make) · (3D from M2c) |
| **Ornament** (M2a) | Piece type · Outline & hang loop · Pattern · Text (from M2p) | Copies | Piece · Sheet layout |
| **Inlay** (M2f) | Outline · Pattern · **Woods & fit**: "Pocket board: Basswood ▾ ⇄ Inserts: Walnut ▾ · Backer ☐", clearance "0.10 mm (estimated) · [Fit ladder 6 min]" · Paint & stain | Pocket board · Inserts | **Assembled · Cut parts**; inserts carry a **"MIRRORED, flip after cut"** badge |
| **Lamp shade** (M2f) | **Shape** (cylinder / cone / prism; labelled dimension diagram: top Ø, bottom Ø, height; **Panels 3 ◂▸ (auto: fewest that fit your sheet)**; Seam: overlap tab / finger joint) · **Bulb & fitting** (Mount: **Pendant / Table (harp)** / LED puck / LED strip ring; Fitting **E26** (E27 in Advanced); Bulb **A19 LED / G25 globe LED / custom Ø×L**; max W; live line "**Bulb to shade 52 mm ✓ (min 40)**"; fixed note "LED bulbs only for wood shades") · Pattern · **Bend zones** ("uses estimate · [Bend test 8 min]") · Top & bottom rings · Paint & stain | Panels & rings | **Flat** (default) · **Wrap preview** (simple CPU 2D projection) · Wrapped 3D + Shadow (M2c) |
| **Tile set** (M3a) | Tiles: "Penrose kite & dart ▾ · Edge 40 mm · Count 40 (≈ 25 kites + 15 darts; the tiling sets the ratio)" · Use: **Wall art** (shared cut edges ☑, back board) / Puzzle (spares, tray, solution card) · Markings | Pieces (shape, count, spares) | Set · Sheets ("Arranging pieces… 62%") |

- **Assembly** is chosen in New piece for forms that have one (Shadow box), and is editable in Piece type & assembly. Its details (spacers, frame, jig, LEDs, printed parts) live in **Make**.
- **Changing laser or wood mid-project** re-runs the checks and shows a summary toast ("Kerf changed: 3 notes resolved, 1 new"). It never silently alters the geometry.

### 3.4 Per-milestone UI scope
**Rule:** families appear in Family ▾ by their own `since`. Everything listed below declares `since`; nothing from a later row is visible.

| Milestone | Forms | Canvas modes | Workspaces / extras |
|---|---|---|---|
| **M2a** (0.2.0, first GUI) | Shadow box (glued, spaced), Ornament | 2D stack, exploded (2D offset), sheet layout | **Design:** families mandala, Seed/Flower of Life, vortex · **Make:** spacer kit, jig + rotational key, glue-dot map, labels in hidden zones, micro-tabs, sheet layout · **Export:** LightBurn, K40 Whisperer; assembly sheet (HTML); "Cut it" · **Calibration:** test cut (mini, guided §3.6a), results form + write-back · **Make:** registration pins + outline fence, glue-zone engrave, grain-aligned nesting, Paint & stain (paint groups) · **Shell:** Home (samples: mandala, ornament), first run, Your first cut, recovery, palette, preferences (cost, currency and Bambu path hidden until their `since`) |
| M2b (0.3.0) | — | + backlit through-light | + Islamic, Voronoi, Truchet; **silhouettes** (SVG import, `.svg` drop route) · Make: frame, cost (opt-in), offcuts, jig fallback · Export: XCS, LaserGRBL, Glowforge · K40 built-in profile · Preferences: cost & currency · Assembly: Backlit · Calibration: full test cut |
| M2f (0.4.0) | + Inlay, Lamp shade | Assembled/Cut parts; Flat + Wrap preview | Calibration: inlay fit ladder, bend test · samples + inlay coaster, lamp shade |
| M2p (1.1) | — | — | Pattern source: Sound wave, Star map, Text (audio drop routes); Ornament Text; CSV batch (`.csv` drop); export without personal data |
| M2c (1.2) | — | + 3D, Wrapped 3D, Shadow, PNG mock-up | + D shortcut; Export: Mock-up PNG |
| M3a (1.3) | + Tile set | Set / Sheets | + wallpaper groups, spirals/guilloché, moiré, dot fields, kumiko, fractals, domain warp |
| M3b (1.4) | — | — | + Shader node graph (egui-snarl), field families |
| M4 (1.5) | — | — | Make: Printed parts · Export: Bambu 3MF, generic 3MF/STL, GLB · Calibration: print fit, printed-diffuser thickness · first-run printer step |
| M5 (1.6) | — | — | Assemblies: Edge-lit, Hybrid, Backlit matrix · Make: Lights · Export: WLED · Calibration: base fit, diffuser distance |

### 3.5 Home
```
┌ LL Studio ───────────────────────────────────────────────────────────── ?  ⚙ ┐
│  [+ New piece  Ctrl N]   [Open…  Ctrl O]                                       │
│                                                                               │
│  YOUR FIRST CUT                                    (hidden once done or dismissed) │
│  ① Test cut ~8 min ✓   ② Ornament, 1 sheet ~12 min ▸   ③ 7-layer mandala      │
│                                                                               │
│  RECENT                               SAMPLES                                  │
│  [thumb] Lotus Mandala · 2 h ago      [thumb] 7-layer spaced mandala           │
│  [thumb] Snowflake ornament · Mon     [thumb] Ornament set (16 on one sheet)   │
│                                                                               │
│  PENDING TEST CUTS                    YOUR SETUP                               │
│  Walnut 3.1 mm test cut saved 3 Nov   A20 Pro 20 W · LightBurn · Ply 3 mm 12″  │
│  [Enter results]                      + 4 hardwood boards · [Edit]             │
└───────────────────────────────────────────────────────────────────────────────┘
```
- **Your first cut** (state in `ShellState.first_cut`, ARCHITECTURE §12.1):
  - ① is done when `calibration` holds Tested ✓ for the first-run wood.
  - ② opens the "Ornament set" sample as an Untitled copy and is done on its first successful export.
  - ③ opens the 7-layer sample as Untitled.
  - [×] dismisses the card; it can be brought back from Help.
- **Empty states:** no recents → "Start from a sample"; no profiles → first run.
- **Dropping a file on Home** opens New piece with the matching source pre-selected, per its drop route (§4.10).
### 3.6 Calibration hub, test cut, results form
- **Hub:** one row per (laser, wood): status ("Tested ✓ 3 Nov" / "Estimated ~"), the values it set (kerf per cut type and axis, passes × speed, minimum bridge along/across the grain), and [Start test cut] / [Enter results].

**3.6a Test cut (guided; step ① of Your first cut, and from the hub, Job setup or Export):**
```
┌ Test cut · Walnut 3.1 mm · A20 Pro 20 W ──────────── ~8 min · 2 pieces 80×60 mm ┐
│ Wood  Walnut ▾   (one test per wood; your other woods stay "~ estimated")          │
│ Before you start: laser mode $32=1 ✓ · LightBurn kerf offset 0 · focus set ·        │
│   air assist on (you switch it by hand) · board flat or pinned · glasses on ·       │
│   exhaust on · stay with the laser                                                  │
│ 1 Place piece A with the grain running left ↔ right, piece B turned 90°            │
│ 2 [Save test file]  then in LightBurn: open it → Start                              │
│                                  [Later]   [I've cut it → Enter results]            │
└─────────────────────────────────────────────────────────────────────────────────────┘
```
- **[Save test file]** emits `Intent::StartTestCut` and makes the test pending (Home), so the app may be closed in between.
- **Why two pieces:** piece B, turned 90°, separates the laser's X/Y difference from the grain (PLAN §6.1).

**Results form** (one row per measurement; each has a "no calipers?" path):
```
┌ Test cut results · Walnut 3.1 mm · A20 Pro 20 W ───────────────────────────────┐
│ 1 Square part (outside jaws)       A [9.88]  B [9.86] mm                         │
│   Square hole, top edge (inside jaws, just below the surface)   A [10.24] B [10.27] │
│   Square hole, from the back       A [10.12] B [10.14] mm                        │
│   No calipers? Kerf comb gap: bottom [1.32] mm · top [1.44] mm (feeler set)      │
│ 2 Cut through at   [4] mm/s × [2] passes   ☐ some spots didn't cut through       │
│ 3 Thinnest bridge that survived  Along grain ○0.6 ●0.8 ○1.0 · Across ○0.8 ●1.0 ○1.2 mm │
│ 4 Thinnest wall that survived    Along grain ○1.5 ●2.0 ○2.5 · Across ○2.0 ●2.5 ○3.0 mm │
│ 5 Smallest hole that dropped out  ○1.5 ●2.0 ○2.5 mm Ø                            │
│ 6 Heat patch  ● both fine  ○ order A scorched  ○ order B scorched                │
│ ──────────────────────────────────────────────────────────────────────────────  │
│ Before → after:  kerf 0.24 / 0.12 → 0.25 / 0.13 mm (X), 0.27 / 0.14 (Y) ·          │
│                  min bridge across grain 1.2 → 1.0 mm                             │
│                               [Cancel]   [Save to Walnut 3.1 mm · A20 Pro]         │
└───────────────────────────────────────────────────────────────────────────────────┘
```
- **Mapping to the profile** (PLAN §6.1, §6.3), with A and B the two board orientations:

  | Measurement | Formula |
  |---|---|
  | square part | k_b = 10 − P_b |
  | hole from the back | k_b = H_b − 10 (the two k_b readings must agree within 0.04 mm, otherwise "Measure again") |
  | hole top edge | k_t = H_t − 10 |
  | kerf comb | k_b = G_b/11; k_t = G_t − 10·G_b/11 |
  | X/Y kerf | from A vs B |
  | hole Ø | holeMin = π·Ø²/4 |
  | bridge/wall rows | w, g and the grain factor a = across/along |
  | heat patch | rho_max |
  | cut-through | passes × speed for both cut types (inner, release) |

- The write-back emits `Intent::SaveTestResults`.
### 3.7 Job setup popover (from the laser and sheet chips)
- **Laser:** "A20 Pro 20 W ▾", with a "Laser software: LightBurn" line.
- **Wood per layer** (layered forms):
  - "Layers 1–6: Ply 3 mm ▾ · Layer 7: Walnut ▾", each with its calibration state: "Ply ✓ 3 Nov · Walnut ~ [Test cut]";
  - an ⓘ for sensitiser woods;
  - "Warnings off · [Turn on]" if an untested-wood warning was skipped.
- **This board:**
  - "12″ (298.5 × 298.5 mm, measured) · 3.12 mm [Measure]";
  - for solid wood: "Grain runs ○ left ↔ right ○ up ↕ down";
  - for boards: the measured width.
- [Edit profiles…]
### 3.8 Issue drawer
- **Opens from:** the ⚠/✕ chip or the Inspector.
- **Rows:**
  - grouped as errors first, then notes to check, then info;
  - each row: icon · layer · one-sentence why · [named fix] · [Go to] · (notes) [Cut as is];
  - "Cut as is" emits `Intent::Ack` and shows the toast "Marked as checked. [Undo check]".
- **Last group:** "**Checked (cut as is)**", e.g. "thin bridge, layer 6 · [Undo check]" (`Intent::Unack`).
- **Ctrl Z never changes checks:** acks survive undo (ARCHITECTURE §3), and Undo check is the only way back.
- **Footer:** "2 notes to check before export · Checking 12/40".
### 3.9 Prompts
- **Unsaved changes:** "Save changes to Lotus Mandala?" [Save] [Don't save] [Cancel], shown on Close project, on Open while dirty, and on closing the window.
- **Delete layer:** none. The action is undoable and shows a toast with Undo.

## 4. Key flows
### 4.1 First run
One question per screen, each with a **"Why we ask"** line, every step skippable.
1. **Laser** ("Atomstack A20 Pro 20 W").
2. **Laser software** ("LightBurn").
3. **Air assist:** "○ None ○ Yes, I switch it on by hand ○ Yes, the laser switches it" (`air_assist_control`).
4. **GRBL lasers only: "Laser mode `$32=1`?"** ("Without it, lace over-burns at corners. [How to check]").
5. **Board:** "12″×12″ ▾ · Material ○ Plywood ○ Solid wood · Wood Birch ply ▾ / Basswood, mahogany, cherry, walnut, oak, padauk, purpleheart · Grain runs ○ left ↔ right ○ up ↕ down (solid wood) · Width/Height (a ruler is fine) · Thickness 3.0 mm (no calipers? keep 3.0 and we'll mark it as estimated)".
6. **Printer** (optional, from M4).

→ It ends on Home with the **Your first cut** card:
1. **Test cut** (§3.6a).
2. **Ornament sample**.
3. **7-layer mandala**.

A three-sheet, two-hour job is never the first thing an uncalibrated user cuts.
### 4.2 New piece
One dialog with a breadcrumb: *1 Piece type › 2 Assembly › 3 Start from*.
- Only shipped forms are shown.
- **The Assembly step is skipped for forms without one** (Ornament, Inlay, Lamp shade, Tile set).
- Assembly options each have a thumbnail and a trade-off ("Spaced: depth & shadows · needs spacers, cut for you").
- **Template cards** show name · ~time · sheets · "fits 12″ ✓".
- [Blank recipe] / [Use ▸].

### 4.3 Explore
- **Bands live in the Inspector:** selecting a layer lists its bands, e.g. "Band 3 · Petals ◂▸ · [⟳ Re-roll band] · 🔒". Each parameter row also has a 🔒, shown on hover or focus and always visible when locked.
- **Shuffle (R)** (`Edit::Shuffle`) replaces every unlocked seed and shows a "Shuffled · Undo" toast.
- **Variations (V):**
  - a 3×3 grid replaces the canvas;
  - it varies the **unlocked parameters of the open Pattern section** (folds, band motifs) plus their seeds;
  - it fills progressively at coarse detail;
  - each cell's tooltip names the changed values ("Folds 12→10 · Band 2 motif");
  - pick with click/Enter (`Edit::PickVariation`), leave with Esc.
- **History strip:**
  - shuffle and variation results only (cap 100; starred entries are saved in the project);
  - clicking a thumb **restores it** (`Edit::RestoreHistory`, undoable), and the hover/focus star emits `Intent::Star`;
  - **undo covers every edit**.
### 4.4 Fix
- The `⚠` chip opens the issue drawer.
- Clicking an issue zooms to it.
- The named fix shows a **ghost preview** on hover or focus (`Intent::PreviewFix`; a spinner shows after 150 ms), then applies (undoable).
- A blocked export explains why and links to the drawer.

### 4.5 Make
Layout: the left panel holds the Make options, the **canvas shows the sheet layout** with sheet tabs A/B/C and grain arrows on solid stock, and the right panel lists the sheets.

```
┌ MAKE ─────────────────────────────────────────────────────────────────────────┐
│ ASSEMBLY  Spaced · gap 6 mm ▾       SPACERS  Wood kit · 24 pcs · 1 sheet ▾        │
│ ALIGNMENT  Registration pins ☑ (3 mm dowel) · Outline fence: L-fences ▾           │
│ LABELS  in hidden areas ☑   TABS  ☐   GLUE  Dot map + glue-zone engrave ☑ (glued) │
│ GRAIN  Parts aligned ✓ (solid wood)                                               │
│ SHEETS (in cut order)                                                           │
│  A  Walnut 3.1 mm · Layer 7 Front     ~22 m · 71% used                           │
│  B  Ply 3 mm · Layers 5–6              ~31 m · 64% used                           │
│  C  Ply 3 mm · Layers 1–4 + spacers    ~55 m · 78% used                           │
└────────────────────────────────────────────────────────────────────────────────┘
```
Every control emits `Edit::SetMake` (ARCHITECTURE §3).
### 4.6 Export (a workspace tab; Ctrl E switches to it)
- **Layout:** full width inside a ScrollArea; no canvas.
- Output groups are shown only when relevant (`since` + form).

**M2a example (7-layer spaced mandala):**
```
┌ EXPORT · Lotus Mandala ─────────────────────────────────────────────────────────┐
│ ⚠ 1 note to check: thin bridge, layer 6   [Cut as is] [Go to]                     │
│ LASER → LightBurn  (from your laser profile) ▾                                     │
│   A ▢ Walnut 3.1 mm · Layer 7 Front · ~22 m                                        │
│   B ▢ Ply 3 mm · Layers 5–6 · ~31 m                                                │
│   C ▢ Ply 3 mm · Layers 1–4 + spacer kit · ~55 m                                   │
│   Files: 01_lotus_L7of7-FRONT_sheetA_walnut.svg …   Folder: Documents\LL Studio ▾  │
│ ☑ Assembly sheet (opens in browser)                                                │
│ Total ~1 h 48 m · 3 sheets                                                         │
├────────────────────────────────────────────────────────────────────────────────────┤
│ CUT IT                                                                             │
│ 0 Before you start: LightBurn kerf offset 0 · air assist on (by hand) · glasses on │
│   · exhaust on · extinguisher within reach · honeycomb or metal tray · stay with   │
│   the laser · Walnut dust and smoke can cause allergic reactions                   │
│ 1 In LightBurn, load the "LL A20 Pro" template once   [Show file]                   │
│   No template yet? [Make one in 2 minutes]                                          │
│ 2 Load walnut (grain left ↔ right) → open file 01 → in Cuts/Layers set              │
│   02 Cut: 4 mm/s × 2 · 03 Release: 4 mm/s × 3 (from your walnut test, 3 Nov) → Start │
│ 3 Load ply → open file 02 → 02 Cut: 8 mm/s × 2 · 03 Release: 8 mm/s × 3 → Start      │
│ 4 Load ply → open file 03 → same settings → Start                                   │
│                                       [Export]   [Export & open folder]             │
└────────────────────────────────────────────────────────────────────────────────────┘
```
- **Glued pieces** add a row: "Outline fence: cut from sheet C's offcut".
- **K40 Whisperer selected:** "ⓘ K40 Whisperer orders cuts itself: heat spreading and extra release passes are lost."
- **Per-sheet settings:** each sheet step lists the speed × passes per LightBurn layer from that wood's calibration. **Estimated values show "~" with [Test cut {wood}]**. The SVG carries no speeds, so this line is how the right settings reach LightBurn.
- **M2f example (inlay coaster), shown here only as an illustration:**
  - **untested-wood banner:** "⚠ Walnut 3 mm isn't tested on this laser, and the basswood–walnut fit is estimated. [Test cut walnut 8 min] [Fit ladder 6 min] [Use estimates]  ☐ Don't ask again for walnut on this laser";
  - **sheets:** "A Basswood 3 mm · pocket board" and "B Walnut 3 mm · inserts · MIRRORED, flip after cut";
  - **cut steps:** "Load basswood → open file 01".
- **The untested-wood banner:**
  - it doesn't block export; [Use estimates] is not "Cut as is", because nothing is acknowledged;
  - "Don't ask again" is stored per (wood, laser) as `skip_untested_warning` and can be reversed in Job setup.
- **Laser software target:** it defaults to the laser profile's `target_software`. Changing it asks "Use for this project only / Make it my default for A20 Pro" (`Edit::SetLaserSoftware`, plus a profile write for the default).
- **Test-cut detour:** it **returns to Export** with the new values applied and a diff ("kerf 0.22 → 0.17; 2 notes resolved").
- **File names** follow the PLAN §7.2 pattern (Preferences → filename pattern), numbered in cut order.
- **After export:** the assembly sheet opens in the browser, and an optional **"Open in LightBurn"** button uses the path from Preferences.
- **Safety step 0:** always shown; it lists the sensitiser woods actually in the job.
### 4.7 Long work
Export checks, arranging pieces and variations show progress, an ETA and Cancel in the status bar. Editing during a run marks the results stale and restarts the job.

### 4.8 Calibration
Hub (§3.6) → guided test cut → results form with **no-calipers paths** → write-back with a before/after summary.

### 4.9 Recovery and safety
On launch after a crash, the **Recovery dialog** shows:

```
┌ Recover your work ─────────────────────────────────────────────────────────────┐
│ [thumb] Lotus Mandala · autosaved 14:02 · last saved 13:20                       │
│         [Restore]  [Open 13:20 save]  [Discard]                                  │
│ [thumb] Untitled · autosaved 14:05                [Restore]  [Discard]           │
│ Undo history starts fresh after restoring. Discarded copies are kept 7 days.    │
│ [Show folder]                                                                    │
└──────────────────────────────────────────────────────────────────────────────────┘
```
- **After a restore,** the title bar shows **"Restored from autosave 14:02"** until the next save.
- **If the app crashes again within 60 s of a restore,** the next launch offers **"Start without restoring"**.
- **Worker failure:** toast "Checking stopped unexpectedly. [Retry] [Report]".
- **Safe mode** (repeated failures, ARCHITECTURE §5): a banner "Editing is paused after repeated errors. Save your work and restart. [Save] [Report]".
- **Closing:** an unsaved-changes prompt on close (§3.9).

### 4.10 Getting files in
Drag and drop onto the window (`raw.dropped_files`: `Vec<Arc<dyn DroppedFile>>` in 0.37 [✓]). A hover overlay lists **only the routes that have shipped**, routed by extension:

| Extension | Goes to | Since |
|---|---|---|
| `.llproj` | open | M2a |
| `.svg` | silhouette | M2b |
| `.m4a .mp3 .wav .ogg .opus` | Sound wave | M2p |
| `.csv` | batch | M2p |

- **Unsupported or not-yet-shipped files:** toast "LL Studio can't use .m4a files yet".
- **Dropping on Home** opens New piece with the source chosen; dropping on a project sets the current pattern's source (with Undo).
- **Phone hint:** "iPhone: in Voice Memos tap ••• → Share → Save to Files, then open it from iCloud Drive on this PC, or email it to yourself."
- **File dialogs** use `rfd` off the UI thread.

### 4.11 Sound wave section (M2p)
- **Section:** "Audio memo.m4a 0:42 [Replace] · Trim [waveform with 2 handles] ▶ Play selection · Style Linear / Radial · Bars 64 · Baseline 3.0 mm ⓘ · ☐ QR link".
- **Errors:**
  - "This clip is silent or under 1 s. Try a longer recording."
  - "Couldn't read this file. Try MP3, M4A, WAV or OGG."
- Voice Memos' lossless mode (ALAC in .m4a) is supported or gets a clear message [V: decoder support].
- **Playback** uses `rodio` [V: licence, Windows output] or is dropped. This is decided at M2p start.

## 5. Controls and widgets
- **Numbers:**
  - `DragValue` with units; a slider for bounded aesthetic parameters
  - hard clamps show a tooltip with the reason
  - **number locale** (decimal comma) via `DragValue::custom_formatter` + `custom_parser`, both driven by the Preference
  - **units rule:** nominal sizes appear as labels ("12″ plywood"); measured values in the preference unit ("298.5 mm")
- **Changed-from-default dot**: right-click → Reset, or Ctrl+click.
- **Locks**: shown on hover **or focus**, always visible when locked.
- **Thumbnails:**
  - built-in templates are pre-rendered PNGs
  - user and history thumbnails render on workers
  - grids use **`ScrollArea::show_rows`** with a constant row height and a column count computed from available width [✓]
  - `TextureHandle` cache by key, **re-rendered when `pixels_per_point` changes** (moving between monitors)
- **Toasts:**
  - **our own**, on `egui::Area`, about 150 lines
  - egui-notify hard-codes emoji glyphs and colours and has no action button [✓]
  - each toast: icon + text + optional action ("Undo")
  - it stays 4 s, or 8 s with an action, and **pauses while hovered or focused**; at most 3 stacked
  - Ctrl Z always works regardless of the toast
  - toasts are announced through an AccessKit live region: `ctx.accesskit_node_builder(id, |n| n.set_live(accesskit::Live::Polite))` on an `Area` with `accessibility_parent` [✓ source, round 17]
  - while a toast is shown, F6 includes the toast stack, so its action is reachable by keyboard
- **Command palette:** our own, on **`egui::Modal`** (present in 0.37 [✓]) with `nucleo-matcher`. It restores the previous focus on close.
- **Undo/redo:** the model ring of roots (ADR-0005); drags coalesce per gesture; a typed value commits on lost focus as its own step.
- **Widget state table** (every custom widget implements every state):

  | State | Visual |
  |---|---|
  | default | `widgets.inactive` |
  | hover | `widgets.hovered` |
  | pressed | `widgets.active` |
  | **focused** | **custom cyan ring painted when `response.has_focus()`** (egui maps focus to `active` [✓]) |
  | disabled | `text.disabled`, no hover |
  | invalid | error border + message under the field |
  | locked | padlock + accent tint |
  | changed | dot |
  | stale | 60% opacity |

- **Focus rules:**
  - Esc closes, in order: palette → modal → overlay rail panel → drawer → Variations → selection
  - focus returns to the opener after a modal
  - **Regions:** F6 / Shift F6 cycle regions (left panel → canvas → right panel → status bar → toasts).
    - Each frame, a `RegionRegistry` records each region's first and last focusable widget ids.
    - F6 calls `request_focus(first)`.
    - Tab on a region's last id, or Shift Tab on its first, is consumed and wraps within the region.
    - Without this, egui's Tab order follows creation order across panels [✓ constraint].
  - **egui's built-in keys are taken over where they conflict** [✓ source, egui 0.37 `memory`/`context`]:
    - arrows normally move focus spatially and Esc clears focus before the app sees it, so the canvas and its children call `memory.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, tab: false })`;
    - Esc handlers restore focus explicitly with `request_focus(opener)`;
    - **focus never moves on hover**, so a half-typed field isn't committed by moving the mouse.
- **Shortcuts:**
  - **single-key shortcuts are gated on `ctx.text_edit_focused()`** [✓]
  - **Space-pan**: at frame start, if the pointer is over the canvas and no text edit is focused, `consume_key(Modifiers::NONE, Key::Space)` and start the pan. Space and Enter would otherwise click the focused button [✓ source]
  - **egui's built-in keyboard zoom is turned off** (`ctx.options_mut(|o| o.zoom_with_keyboard = false)` [✓]), so Ctrl = / Ctrl + / Ctrl − zoom the **canvas**. **UI scale uses Ctrl Alt**, and is consumed before the zoom shortcuts, because `consume_shortcut` matches logically and ignores extra Shift/Alt [✓ source]
  - modifier shortcuts go through `consume_shortcut` and work everywhere [✓]
  - **each form registers its own shortcut map**: 1–9 solo layers in layered forms and select list items elsewhere

  | Shortcut | Action |
  |---|---|
  | Ctrl N / O / S / Shift S / W | new / open / save / save as / close |
  | Ctrl Z / Ctrl Shift Z | undo / redo |
  | R | shuffle |
  | V | variations |
  | Space+drag · wheel | pan · zoom |
  | Ctrl = or Ctrl + or numpad + / Ctrl − or numpad − / Ctrl 0 | zoom canvas / fit sheet |
  | arrows (canvas focused, nothing selected) | pan |
  | Ctrl Alt = / Ctrl Alt − / Ctrl Alt 0 | UI scale up / down / reset (also in Preferences and the palette) |
  | 1–9 · 0 | solo layer / list item · show all (beyond 9: list or Alt+↑/↓) |
  | D | 2D/3D (from M2c) |
  | E | exploded view |
  | F | focus mode |
  | Ctrl E | Export tab |
  | Ctrl K | palette |
  | Ctrl , | preferences |
  | F1 or ? | shortcut sheet |
  | F6 | next region |

  Tab is reserved for keyboard navigation.

## 6. Visual design system
- **Tokens:**
  - `crates/ll-app/assets/theme/{dark,light}.ron` (created in M2a)
  - **hot reload in debug with `notify` 8, watching the directory** (editors save by rename) [✓]
  - `apply_theme` writes **both** dark and light styles (`all_styles_mut` / `style_mut_of(Theme)`); following the OS uses `ctx.set_theme(ThemePreference::System)` [✓]
  - It compiles against 0.37 field names [✓]:
    - `visuals.selection`
    - `widgets.{noninteractive,inactive,hovered,active,open}.{bg_fill,weak_bg_fill,bg_stroke,fg_stroke,corner_radius,expansion}`
    - `window_corner_radius` (CornerRadius), `menu_corner_radius`
    - `spacing.{item_spacing,interact_size,button_padding,window_margin}`
    - named text styles
- **Dark theme** (WCAG contrast measured on panel #1D1F23 [✓], recomputed in round 16):

  | Token | Hex | Contrast | Maps to |
  |---|---|---|---|
  | bg.app / panel / raised / canvas | #16171A / #1D1F23 / #25282D / #111214 | — | panel_fill, window_fill, faint_bg_color |
  | field.bg | #141518 | — | `extreme_bg_color` |
  | text.primary / secondary | #E8EAED / #A6ABB3 | 13.7 / 7.2 | fg strokes |
  | text.hint | #8A9099 | 5.1 | hint text (painted by our widgets) |
  | text.disabled | #6B7079 | 3.3 | disabled only |
  | field.border | **#767B85** | 3.9 panel / **3.5 raised** / 4.3 field | input outlines (≥ 3:1 everywhere; #6B7079 was 2.97 on raised popovers) |
  | **accent** | #3EC1D3 cyan | 7.7 | focus ring, primary button fill, links |
  | **text.on_accent** | #111214 | **8.7** on accent | primary button text (white on accent would be 2.2) |
  | **selection.bg** | #295861 (accent 35% over panel) | text.primary on it **6.5** | `visuals.selection.bg_fill` |
  | warning | #E8B931 | 9.0 | always with ⚠ (accent vs warning differ by hue; luminance contrast 1.17) |
  | error | #FF6B6F | 6.0 / 5.3 raised | |
  | ok | #3FB97F | 6.7 | |
  | info | text.secondary + ⓘ | 7.2 | |

- **Light theme**, measured on white / panel #F6F7F9 / canvas #ECEEF1 (round 16 fixes the values that failed on panel and canvas):

  | Token | Value | Contrast white / panel / canvas |
  |---|---|---|
  | bg / panel / canvas | #FFFFFF / #F6F7F9 / #ECEEF1 | — |
  | field.bg | #FFFFFF | — |
  | text / secondary | #1B1D21 / #4E545C | 16.9 / 15.7 / 14.5 · 7.6 / 7.1 / 6.6 |
  | text.hint | **#5A6069** | 6.3 / 5.9 / 5.5 |
  | accent (text on accent: #FFFFFF, 6.2) | **#0A6B79** | 6.2 / 5.8 / 5.3 |
  | warning | **#7A6000** | 6.0 / 5.6 / 5.2 |
  | error | **#B71C1C** | 6.6 / 6.1 / 5.7 |
  | ok | **#186A41** | 6.6 / 6.2 / 5.7 |
  | field.border | **#7D838C** | 3.8 / 3.6 / 3.3 |

- **On the canvas** (wood colours vary, so tokens alone can't guarantee contrast):
  - **selection and focus rings** are a 2 pt cyan ring inside a 1 pt #111214 outer ring. **Rule: at least one ring is ≥ 3:1 on every built-in wood colour**, tested on all of them: birch #E3C9A0 dark 11.7; walnut dark 2.0 / cyan 4.4; padauk dark 3.4 / cyan 2.5;
  - a **2 pt panel-coloured gap** separates a focus ring from a cyan primary button (otherwise 1:1);
  - **grain arrows** on solid-wood sheets (Make) use the same dual-ring style;
  - **issue pins** sit on a #111214 disc (warning 10.2:1, error 6.8:1), so they read on any wood.
- **Typography:**
  - **Inter Variable (OFL), base 14 pt**, weights chosen via the `wght` axis (variable fonts are supported in 0.37 [✓])
  - scale 12 / 14 / 16 / 20 / 26; minimum 12
  - egui 0.37 **does hint** (`font_hinting = true`) and shapes text with harfrust; 14 pt is chosen for readability at 100–125% scaling [✓]
  - OpenType features can't be selected, so we ship an **Inter subset with `tnum` frozen** (pyftfeatfreeze) [✓ need] [V: Inter OFL has no Reserved Font Name]
- **Fonts and fallback:**
  - Fonts live in `crates/ll-app/assets/fonts/`, with a README naming the source and licence.
  - `families[Proportional] = [Inter, Phosphor]`. **Phosphor goes after Inter**, otherwise it blanks a–z [✓]. **Phosphor is vendored** (MIT), because egui-phosphor 0.14 pins egui 0.36 [✓].
  - **CJK and other scripts** on screen use eframe's default **`system_fonts`** fallback [✓]. For **cutting** non-Latin text (M2p), the user picks an installed or bundled outline font; the app warns when glyphs are missing.
- **Icons:** Phosphor regular, 16 pt in rows, 20 pt in toolbars. **No emoji anywhere**; kittest enforces this by panicking on missing glyphs [✓].
- **Spacing:** 4 / 8 / 12 / 16 / 24; controls 24 pt high (28 primary); radius 6/8; 1 pt borders.
- **Canvas:**
  - `bg.canvas`, sheet outline, optional grid
  - layers in paint colours, or a **depth-tint luminance ramp** plus numbers when they share one wood
  - a **layer-colour legend** linking to the LightBurn colour meanings (00 engrave · 01 score · 02 cut · 03 release)
  - **2D stack shadows** = 2–3 offset copies at decreasing alpha (`epaint::Shadow` is rectangles only); no blur or glass
- **Motion:** 100–150 ms `animate_bool`; a **Reduced motion** preference, defaulting from Windows `SPI_GETCLIENTAREAANIMATION` (windows crate) [V].

## 7. Accessibility
- AccessKit is on by default in eframe. Custom widgets set `widget_info` (`WidgetType` is now `accesskit::Role` [✓]).
- **Canvas children** attach to the canvas node with `accessibility_parent` [✓ tree ListItem → container → Canvas]:

  ```rust
  ui.scope_builder(UiBuilder::new().accessibility_parent(canvas_resp.id), |ui| {
      let r = ui.interact(item_rect, item_id, Sense::click());
      r.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, "Layer 7 Front, 1 note to check"));
  });
  ```

  - Layers, bands, pieces and issues become focusable.
  - **Keyboard model:** F6 to the canvas → arrows cycle items → Enter opens the Inspector → Delete removes a motif → Esc leaves.
- **Hover-only affordances also appear on focus** (fix previews, locks).
- **Never colour alone** (icons + numbers). Text never goes below 12 pt.
- **IME:** test Microsoft Pinyin/Japanese in the customer-name and CSV fields, including candidate-window placement [V].
- **Tests:** kittest AccessKit queries; kittest also **panics on unnamed widgets**, so every interactive widget needs a name [✓].

## 8. UI performance
- **Reactive repaint:**
  - the coordinator calls `request_repaint()` after sending (ARCHITECTURE §5)
  - animations use `request_repaint_after`
  - `repaint_causes` in debug builds [S][✓]
- **Canvas:** the wgpu paint callback with persistent buffers. Pan and zoom happen via the uniform, with overlays in `egui::Scene`/`set_transform_layer` [✓] (ADR-0002).
- **Caching:** thumbnails as cached textures; static galleys; shadow copies cached.
- Budgets and profiling: ENGINEERING §7.

## 9. Help, preferences, states
- **Learning:**
  - Home samples and the **Your first cut** card
  - dismissible first-run **coach marks** (Shuffle, notes chip, Export)
  - **Help menu (?)**: Docs, Glossary, "Your first cut" guide, Make a LightBurn template, Keyboard shortcuts (F1), Report a problem (`--diag` bundle), About (versions, engine fingerprint, licences)
- **Preferences:**
  - Units, **number locale**, currency (from M2b); theme (System/Dark/Light), UI scale, reduced motion
  - Default laser and sheet; project folder; export folder and **filename pattern**
  - **LightBurn path**; Bambu Studio path (from M4)
  - "Show advanced controls", "Show cost & margin" (from M2b), tips on/off
  - **Autosave every 1 min**, recovery retention (7 days), **memory cache** (1.5 GB; 768 MB–4 GB) and **disk geometry cache** (512 MB) (ARCHITECTURE §8, §10)
  - **Renderer:** wgpu / Compatibility (OpenGL).
  - **Graphics card:** "○ Automatic (Windows decides) ○ Power saving: Intel UHD 630 ○ High performance: NVIDIA RTX 2070 · Takes effect after restart [Restart now]".
    - Names are filled from `enumerate_adapters`.
    - Automatic maps to `PowerPreference::None`; the explicit choices use a `native_adapter_selector` by device type. egui-wgpu's own default is HighPerformance, which would wake the discrete GPU on every launch [✓ source].
    - The default is Automatic.
    - A warning is logged if `WGPU_POWER_PREF` is set.
    - About and `--diag` show the adapter actually chosen.
- **Empty and error states** (each with a headline + one action):

  | State | Copy / action |
  |---|---|
  | no recent projects | "Start from a sample" |
  | no profiles | → first run |
  | audio decode failed | "Couldn't read this file. Try MP3, M4A, WAV or OGG." |
  | audio too short or silent | "This clip is silent or under 1 s. Try a longer recording." |
  | CSV errors | per row, with line numbers |
  | GPU unavailable for 3D | "3D preview needs a newer graphics driver; 2D still works" |
  | sheets don't fit | "Needs 4 sheets, you have 3" → [Add sheet] |
  | piece larger than bed | → [Resize to fit] |
  | lamp bulb too close | "The bulb is 28 mm from the wood (needs 40). Make the shade wider or choose a smaller bulb." → [Widen shade] |
  | long job cancelled | "Stopped. Your design is unchanged." |
  | project from a newer version | opens read-only with a banner |
  | project too old | "This project was made with LL Studio 0.1. Open it with 0.2 first, then here." (before 1.0, ARCHITECTURE §10) |
  | file in use on save | ARCHITECTURE §10 copy |
  | geometry changed after an engine update | (ADR-0006) |

## 10. Implementation notes (egui 0.37)
- **Structure:**
  - `ll-app/src/ui/`: `home`, `recovery`, `first_run`, `new_piece`, `top_bar`, `project_menu`, `design/{form_sections…}`, `make`, `export`, `right_list`, `inspector`, `canvas/{mod,a11y,overlays,toolbar}`, `status_bar`, `job_setup`, `issue_drawer`, `calibration`, `palette`, `toasts`, `dropzone`, `variations`, `prefs`, `help`
  - plus `widgets/` (param_row, lockable_drag_value, thumb_grid, issue_chip, list_row, glossary_tip, focus_ring, rail)
  - plus `theme.rs`, `fonts.rs`, `shortcuts.rs` (per-form maps)
- **Pattern:**
  - panels read the immutable **ViewModel** (ARCHITECTURE §12) and return **`Vec<Edit>` / `Vec<Intent>`**
  - the coordinator applies them; the UI never mutates the model
  - pending widget values live in the UI's `pending` map (ARCHITECTURE §6)
- **Form registry:** each form registers `since`, its section list, its right-list provider, its canvas modes and its shortcut map. New forms don't touch the shell.
- **API notes [✓]:**
  - side panels are `egui::Panel::{left, right}` in 0.37 (`SidePanel` is gone); `Panel::show_switched` fits the rail ↔ panel switch; the rail overlay is an `Area` with `Order::Foreground` constrained to the central rect
  - the eframe entry point is `fn ui(&mut self, ui, frame)`
  - `ctx.content_rect()`/`viewport_rect()` replace `screen_rect`
  - use `style_of(Theme)` / `all_styles_mut`
  - `egui::Modal` exists
  - `load_texture_cached` exists
  - bare `egui` has no default fonts (tests must install fonts)
- **Plots:** `egui_plot` 0.38 [V: egui 0.37 compatibility] for the waveform trim view and the cost breakdown, themed from tokens.
- **Persistence:** eframe persistence for layout and preferences only.
- **Developer acceptance:**
  - every screen in §3.5–§3.9 and §4 has a kittest test that opens it, finds every interactive widget by name, and runs at the three test configurations (§3.2);
  - a test asserts every widget in the control map (§10.1) emits what the map says.

### 10.1 Control map (M2a)
Every interactive control reads a ViewModel or ShellState field and emits an Edit, an Intent or a shell intent (ARCHITECTURE §3, §12, §12.1). A control not in this table needs a row before it's built.

| Screen | Control | Reads | Emits |
|---|---|---|---|
| Home | New piece / Open / recent row / sample | `ShellState.recents`, samples | shell `NewPiece`, `Intent::Open(path)`, shell `OpenSample` (Untitled copy) |
| Home | Your first cut ①②③, × | `ShellState.first_cut` | shell `StartTestCut`, `OpenSample`, `DismissFirstCut` |
| Home | pending test cut [Enter results] | `ShellState.pending_tests` | opens §3.6 results |
| First run | each step | `ShellState.profiles` | shell `SaveProfile` (machine, stock with grain, air-assist control) |
| Test cut | wood ▾, [Save test file], [I've cut it] | `calibration` | `Intent::StartTestCut` (writes the file via IO) |
| Results form | all rows, [Save to …] | `calibration` | `Intent::SaveTestResults` |
| Project menu | New / Open / Save / Save as / Close / Show in folder | `path`, `saved_rev` | shell `NewPiece`, `Intent::{Open, Save, SaveAs, Close}`, shell `ShowInFolder` |
| Top bar | undo / redo / palette / ? / ⚙ | `rev` | `Undo`, `Redo` (coordinator), shell palette/help/prefs |
| Design | every parameter row | `document.project.piece`, `pending` | `Edit::SetParam` (gesture-coalesced) |
| Design | Family ▾ / Source ▾ | piece | `Edit::SetFamily`, `Edit::SetParam(source)` |
| Design | 🔒 on a row or band | `piece.locks` | `Edit::SetLock` |
| Design | Shuffle / Variations / history thumb / ☆ | `variations`, `history_thumbs` | `Edit::Shuffle`, `Intent::RequestVariations`, `Edit::PickVariation`, `Edit::RestoreHistory`, `Intent::Star` |
| Right list | layer row / add / remove / drag | `layers`, `items` | `Selection` (UI-local), `Edit::{AddLayer, RemoveLayer, MoveLayer}` |
| Inspector | band row, [Re-roll band], named fix, [Go to] | `selection`, `issues`, `fix_preview` | `Edit::RerollBand`, `Intent::PreviewFix` (hover/focus), `Edit::ApplyFix`, UI-local zoom |
| Issue drawer | [Cut as is] / [Undo check] | `issues`, `document.acks` | `Intent::Ack`, `Intent::Unack` |
| Canvas toolbar | mode / fit / zoom | UI-local view state | `Intent::ViewChange` (no model change) |
| Status bar | laser / board chips, [Cancel] | `estimates`, `jobs` | opens Job setup, `Intent::Cancel(scope)` |
| Job setup | laser ▾, wood per layer ▾, board thickness, grain, [Turn on] warnings | `document.project.setup`, `calibration` | `Edit::{SetMachine, SetStock, SetGrainAxis}`, shell `SaveProfile` (measured thickness), `Intent::SetWarningSkip` |
| Make | assembly, spacers, pins, fence, labels, tabs, glue | `piece.make`, `sheets` | `Edit::SetAssembly`, `Edit::SetMake` |
| Export | laser software ▾, [Test cut …], [Use estimates], ☐ don't ask, groups, folder, [Export] | `export_plan`, `calibration` | `Edit::SetLaserSoftware`, `Intent::StartTestCut`, `Intent::SetWarningSkip`, `Intent::Export(ExportOptions)` |
| Recovery | Restore / Open save / Discard / Start without restoring | `ShellState.recovery` | shell `Restore`, `OpenSaved`, `Discard`, `SkipRecovery` |
| Toast | action ([Undo], [Undo check], [Retry]) | `toasts` | `Undo`, `Intent::Unack`, `Intent::Cancel`/retry |
| Preferences | each field | `ShellState.prefs`, `gpu` | shell `SetPreference` |

## Sources
- [xTool — XCS vs LightBurn](https://www.xtool.com/blogs/buyer-guide/xtool-creative-space-vs-lightburn)
- [LightBurn forum — 2.1 UI encroachment](https://forum.lightburnsoftware.com/t/2-1-00-ui-encroachment-on-viewport/189891)
- [LightBurn forum — font size and tabs](https://forum.lightburnsoftware.com/t/a-few-minor-complaints-font-size-and-option-tabs/33690)
- [Trustpilot — LightBurn](https://uk.trustpilot.com/review/lightburnsoftware.com?page=2)
- [MakeUseOf — xTool M1 review](https://www.makeuseof.com/xtool-m1-review/)
- [Figma — UI3 approach](https://www.figma.com/blog/our-approach-to-designing-ui3/)
- [Blender — properties editor design](https://projects.blender.org/blender/blender/issues/54951)
- [re_ui](https://docs.rs/re_ui)
- [Adobe — generative AI experiences](https://adobe.design/ideas/designing-for-generative-ai-experiences)
- [HistoryPalette](https://arxiv.org/html/2501.04163v2)
- [Laws of UX (UK DfE)](https://accessibility.education.gov.uk/profession-guidance/interaction-design/laws-of-ux)
- [Jakob Nielsen — cognitive load](https://jakobnielsenphd.substack.com/p/cognitive-load)
- [Apple HIG — dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode.md)
- [Toptal — dark UI](https://www.toptal.com/designers/ui/dark-ui-design)
- [spec.fm — 8-pt grid](https://spec.fm/specifics/8-pt-grid)
- [WCAG 2.2 — 1.4.11 non-text contrast, 2.2.1 timing adjustable](https://www.w3.org/TR/WCAG22/)
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui — request_repaint_after discussion](https://github.com/emilk/egui/discussions/4501)
- [egui_tiles](https://github.com/rerun-io/egui_tiles)
