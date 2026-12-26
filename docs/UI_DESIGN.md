# LL Studio — UI & UX Design Spec

Status: **v4.2, 2026-12-24.** v4.2 brings §3.2, §3.7, §3.8, §4.5, §4.6, §5, §6, §8 and §9 in line with the app as redrawn in M12 B; what's marked *not built* is still the plan. v4.1 (2026-11-21) was frozen after review round 17. Round 17 added the control map (§10.1), the guided test cut, results-to-profile mapping, M2a Make and Export layouts, per-sheet LightBurn settings, band/lock/history behaviour, undoable checks, egui focus mechanics, shortcut fixes, the GPU setting, solid-wood grain and safety. v4 (round 16) covered the UX walkthroughs and the cross-document audit. v3 (round 15) added the per-milestone scope, the "Cut it" panel, recovery, the naming pass and the egui 0.37 prototype facts. **Top-priority reference for all UI work.** **Owner priority: the GUI is very important; layered patterns come first; accuracy over speed.**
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
2. **Never a blank canvas**: samples on Home; New piece shows the real piece from the first moment.
3. **Progressive disclosure**: 3–6 key controls per section, "More", Advanced.
4. **Explore safely**: undo everything; Shuffle and Variations never lose work; locks.
5. **Always-live preview**: background checking; no blocking modals.
6. **Problems are guidance**: on canvas, one-sentence why, **named fixes** ("Thicken bridge", "Remove petal"), never a generic "Fix". A fix previews its effect on hover **or keyboard focus**.
7. **Discoverable first, fast later**: labelled buttons show their shortcuts; **Ctrl K** palette.
8. **Calm and consistent**: one accent, one icon set, one spacing scale.
9. **Speak maker**: plain words from GLOSSARY's "UI word" column. No "DFM", "adapter", "NFP", "sender" or "coupon" in the UI ("test cut"; "test print" for one from the 3D printer).
10. **Hide what isn't built**: no "coming soon" teasers. **Everything with a milestone declares `since`**: forms, sections, samples, onboarding steps, drop routes, export groups, test cuts and families. The shell reads it (§3.4).
11. **The job doesn't end at the SVG**: the app guides you through LightBurn and the bench (Export → "Cut it", §4.6).
12. **Accuracy first**: the app never hides an estimate. "~" marks anything uncalibrated, and export is blocked until every note is checked.

## 3. Information architecture
### 3.1 Screens and naming
| Screen | Contents |
|---|---|
| **Home** (§3.5) | New piece · Open… · your setup in a line, with Preferences · **Your first cut** card until done · test cuts waiting for their results · **Your projects** · **Samples** · **More to make** |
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
| **test cut** (laser) · **test print** (3D printer) | coupon |
| **error ✕ / note to check ⚠ / info ⓘ** | Hard / Advisory / Info |
| **Accept** (cut it as it is: acknowledges a note) | OK / acknowledge |
| **Show the place** | Go |
| **Shuffle** (the whole piece) · **Re-roll** (one layer's pattern) · **Roll** (a drawing's number) | seed, re-seed, randomise |
| **Variations** (other draws to choose from) · **Earlier** (designs to go back to), those with a **star** kept | seed grid, history, favourites |
| **Bulb & fitting** | Light (lamp-shade section) |
| "Arranging pieces… 62%" | NFP progress |

### 3.2 Project window (≥ 1440 pt)
```
┌ ⌂  Project ▾  Lotus Mandala          Design  Make  Export                  ↶  ↷  ⌕  ⚙ ┐
│ ▾ Piece              │                                        │ LAYERS          ↑ ↓ ⧉ 🗑 │
│   Style  Mandala ▾   │                                        │ ▦ 7 Front      ⚠1  🔒 ◎ 👁 │
│   Shape  ○ ▯ ⌂       │                                        │   Petals                 │
│   Size   260 mm      │                CANVAS                  │ ▦ 6 …                    │
│   Layers 7           │                                        ├──────────────────────────┤
│   Assembly Spaced  … │                                        │ LAYER 7 · FRONT          │
│ ▾ Pattern            │                                        │   Name     Petals        │
│   Rings  22 mm    🔓 │                                        │   Pattern  Web ▾      ↺  │
│   Window 25 %     🔒 │                                        │   Centre   84 mm      ↺  │
│   ⚂ Shuffle          │                                        │   …                      │
│   ▦ Variations       │                                        │                          │
│ ▾ Wood and finish    │   ┌──────────────────────────────────┐ │   its settings, by name  │
│   Wood  Ply 3 mm ▾   │   │ Stack Exploded 3D Sheets Cut it  │ ├──────────────────────────┤
│   Sheet 12 in ▾      │   │ − 100% +  Fit  ◧                 │ │ CHECKS   1 note          │
│   Stain None ▾       │   └──────────────────────────────────┘ │   Thin bridge ◎ ☐ Accept │
├──────────────────────┴────────────────────────────────────────┴──────────────────────────┤
│ ⚠ 1 note   Checked                                                                         │
└───────────────────────────────────────────────────────────────────────────────────────────┘
```
*Glyphs are placeholders for Phosphor icons.*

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
  - Ctrl S on a piece without a file opens Save as… with "Lotus Mandala.llproj" in the project folder.
  - Closing the window with unsaved work is intercepted (`viewport().close_requested()` + `ViewportCommand::CancelClose`) and shows the §3.9 prompt.
- **Top-bar icons, each with a tooltip:**
  - ⌂: Home, on every page
  - ↶/↷: undo/redo
  - ⌕: palette
  - **?**: Help menu (§9; *not built*)
  - **⚙**: Preferences (Ctrl ,)
  - The theme (Dark / Light / Like the computer) lives in Preferences and the palette.
- **Canvas toolbar** (floating, bottom-centre; segmented):
  - The views: Stack, Exploded, 3D, Sheets, Cut it.
  - ⊡ fit (Ctrl 0), zoom ± (Ctrl +/−).
  - ◧ hides the panels (F, *focus mode*): the piece has the whole window but for the top bar and this toolbar. The same button, F or Esc brings them back; so does whatever shows something in one (Design, Make or Export, a mark on the piece, a command), and another piece starts with them.
  - When a form has no layers, the left section "Layer count & spacing" is replaced by the form's own sections.
- **Status bar:**
  - what the checks found, the worst first (a click leads to Checks), and "Checking…" or "Checked". While they go through a change, what they found before it stays, here, under Checks and in the layer list; a new piece says only "Checking…" until they've been through it;
  - for a backlit piece, the share of the window that lets light straight through.
  - *Not built:* the laser, wood and sheets with the cutting time ("~" for an estimate), progress with [Cancel] for long jobs, icons only below 600 pt of height.
- **Variations (V)** take the canvas's place until Esc or a pick (§4.3).
- **Breakpoints:** logical width from `ctx.content_rect()` (egui 0.37 [✓]).

  | Width | Behaviour |
  |---|---|
  | ≥ 1100 pt | full three columns (312 each to start with; you can drag them from 272 to 460) |
  | < 1100 pt | right panel becomes a **strip** |
  | < 900 pt | both panels become strips |

  - **Strip:** 50 pt wide. The left one has the workspaces' icons; the right one the layers' own pictures with their numbers. Clicking opens the panel as a 320 pt overlay above the canvas; Esc or a click outside closes it.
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
- **Changing laser or wood mid-project** re-runs the checks. It never silently alters the geometry: where walls are too thin for the new wood, a button offers to thicken them. (*Not built:* a summary of what it did to the notes, "Kerf changed: 3 notes resolved, 1 new".)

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
┌ LL Studio ────────────────────────────────────────────────────────────────────┐
│ LL Studio                                                                      │
│ [+ New piece…]  [Open…]     A20 Pro · LightBurn · Ply 3 mm (estimated) · 12 × 12 in sheets  ⚙ │
│                                                                                │
│ ┌ Your first cut ──────────────────────────────────────────────────────── × ┐ │
│ │ ✓ 1. Test cut            2. A small piece        3. The real thing        │ │
│ │ Done 3 Nov: files are…   3 layers, 130 mm, fr…   7 layers, 260 mm, fro…   │ │
│ │                          [Open]                  [Open]                   │ │
│ └────────────────────────────────────────────────────────────────────────────┘ │
│ Your projects                                              Show all 23 · folder │
│ [picture] [picture] [picture] [picture] [picture] [picture] [picture] [picture] │
│ Lotus ⋯   Snow ⋯                                                                │
│ 7 layers…  1 layer…                                                             │
│ just now   Mon 4 Nov                                                            │
│ Samples                                     Pieces to open, change and cut      │
│ [picture] [picture] …                                                           │
│ More to make                                                                    │
│ [icon Name sign  A line on it] [icon Star map  …] [icon Street map  …] …        │
└────────────────────────────────────────────────────────────────────────────────┘
```
- **One column, no panels** (`app/home.rs`): sections in the order they're wanted, each a grid of cards that uses the width there is (eight across in a wide window, four at 800 × 500).
- **Pictures** (`app/pictures.rs`): each card shows the piece itself, worked out and drawn as the Stack view draws it, its shadow soft on the page. They're made on threads of their own and kept in the user's cache folder (ARCHITECTURE §10), so a project's picture is made once and again only when the project changes. Until there is one, the card has a quiet stand-in; a file that can't be read says so where its line would be.
- **A project card** has its name, what it is ("7 layers, 260 mm, backlit") and when it was saved. A click opens it; **⋯** or a right-click has Open, Duplicate, Rename…, Show in folder and, for one that lives outside the LL Studio folder, Take off this list (the file stays). Two rows are shown, newest first, and "Show all N" the rest.
- **Your first cut** (`ShellState.first_cut_dismissed`, ARCHITECTURE §12.1), as one card of three steps:
  - ① saves the test file, then asks for its results; it's ticked once the wood is tested.
  - ② opens a small rose window of 3 layers that fits one 12 × 12 in sheet with its spacers, ③ the 7-layer sample; each is ticked once its piece has been exported (its export folder is there).
  - It goes when all three are done, or with ×; "Your first cut" in Find a command brings it back either way.
- **A test cut waiting for its results** is said once: in ① for the wood in use while the card shows, else in a notice of its own with [Enter results] and a cross to forget it.
- **Empty states:** no projects → "What you save shows up here. Start with a new piece, or a sample." No profiles → first run.
- **More to make:** the makers that aren't layered patterns (name sign, star map, sound wave, inlay, lamp shade, tile panel, street map, import), each with an icon and a line on what it makes.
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
### 3.7 Job setup
No popover: each setting is where its choice is made.
- **What's the piece's own** is saved with it and undone like any other change: its wood, the layers in another, and the stain plan (`app/stock.rs`, `ll_engine::stock`). **The laser and the board** (thickness, grain, sheet size) are the workshop's: the same for every piece.
- **Design → Wood and finish** (`app/wood.rs`): the piece's wood, with a line for each layer in another; the measured thickness, "Grain runs ↔ / ↕" (solid wood), the sheet you have (12 × 12 in, others that fit your laser's bed, or your own size; "Turn the sheet"), the stain plan, and the test-cut results form.
- **Inspector → Wood**: the piece's, or one of the layer's own; the arrow beside it goes back to the piece's. The layer's row names it, without its thickness. **New piece → Wood**: what it'll be made for and cut from.
- **Preferences → Laser**: the laser, its program and its air assist. Choosing a laser keeps your wood if there's a profile for it on that laser, and takes the nearest one otherwise. The open piece goes by that laser's settings for its own woods. One it has none for is named in Wood and finish, with what the piece is worked out for instead and a button that settles for it; the project isn't changed until that's pressed.
- **A sheet larger than the laser's bed is said at the setting**, with a button for one that fits ("Turn the sheet", "Use 400 × 400 mm sheets"). A piece too large for the sheet is said in the Sheets view and in Cut it.
- *Not built:* "Warnings off · [Turn on]" for untested woods, the calibration state beside each wood.
### 3.8 Checks
- **Where:** a section of the right panel, under the layers; the counts in the status bar lead there; a click on a mark on the piece selects it there.
- **Rows:** one for each kind of finding on a layer, errors first, then notes to check, then what's only good to know:
  - icon · layer · one sentence with the limit in mm · how many places · **Show the place** (each in turn) · the named fix, where there is one (so far: "Thicken its walls to 2.5 mm"; on a drawing or a street map "Tie it back with bars" for a loose piece and "Hold it with more bars" for a part that hangs by too little) · (notes) **Accept**;
  - "Accept all notes" when there's more than one.
  - **To know** (ⓘ): a layer that hardly shows past those in front, with the cm² that do and **Delete layer 3** (not for the back one, which holds the piece together). Nothing to accept, no place to show.
- **Status bar:** errors, notes to accept, and "2 layers hardly show"; how many openings are too small to cut and left solid is in the tooltip.
- **An accepted note stays in its row, ticked**; unticking takes it back (`Msg::Unack`).
- **Ctrl Z never changes checks:** acks survive undo (ARCHITECTURE §3).
- **On the piece:** a badge at each place of an error or a note. More than 40 in view are small marks (an error a diamond, a note a dot) until you zoom in; those near the mouse and the one being looked at are badges.
### 3.9 Prompts
- **Unsaved changes:** "Save changes to Lotus Mandala?" [Save] [Don't save] [Cancel], shown on Close project, on Open while dirty, and on closing the window.
- **Delete layer:** none. The action is undoable and shows a notice with Undo.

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
One window (`app/new_piece.rs`), two halves: the styles as pictures on the left, the piece itself on the right, with what to choose about it below.
- **No steps, no breadcrumb.** An earlier plan had piece type › assembly › template. All 36 styles make a layered piece from the same few settings, so one look at the whole does.
- **The gallery** (`app/gallery.rs`): five groups by what a style is like (Mandalas · Weaves and tilings · Nature · Depth and illusion · Scenes and pictures), each card a picture of that style made by the real recipe (§3.5, *Pictures*).
  - **Find a style** looks through names, descriptions and other words for them ("church" finds the rose window, "leaf" leaf veins first and kumiko's hemp leaf after). Typing goes to the box without a click; the arrows go from picture to picture; Esc brings all the styles back before it closes the window.
- **The live piece** (`app/preview.rs`): made from the settings as they change and drawn as the Stack view draws it. A coarse look follows a drag; ¼ s after the last change the whole is worked out.
  - Under it: the style in a sentence, "5 layers, 260 mm · 5 sheets, about 1 h 10 min to cut" (the files an export would write, nested and timed), and a notice when it doesn't fit your sheets.
  - **What's missing is asked for in the picture's place** ("Choose a photo first, or drop one on the window." with its button), and what can't be made says why there.
- **Settings:** Photo's own rows, Shape (Round · Rectangle · Drawing), Size, Layers, Assembly (Spaced · Glued), Light, Back texture. Only what the style has a use for; size and layers are kept from style to style within what each can have.
- **Create** (Enter) opens the piece that's shown: the engine goes with it, so nothing is worked out twice and the editor has it at once.
- **Its name** is its style's ("Celtic knot", "Celtic knot 2"), never "Untitled". It follows the style while that is changed under Design, until the piece has a file or a name somebody typed.
- **Street map** (`app/map.rs`) is made the same way: the settings on the left, the live piece on the right, its facts under the settings and one button. Anything a window makes a piece from can have that (`preview.rs`, `Settings`): it says how to make the piece, on a thread of its own, and what to keep for the next one (the file it read).
- **Import layers** (`app/import.rs`): what there's to choose is on the left and all there's to say about the piece on the right, so that nothing under the mouse moves when an answer comes in.
  - **Left:** the drawing (a button with its file's name; its paths on hover), Size with a way back to the drawing's own, Px to the inch only where the size goes by it, Edge, Assembly (greyed for a single layer), Bridge loose pieces, then the drawing's layers in rows like the editor's (§3.2), the front on top: tick · picture · name · *Layer 3, middle · 26 cuts* · errors and notes · back and forward; a row is dragged to its place. A layer hidden in the drawing starts without a tick.
  - **Right:** the piece with the checks' marks, and under it a strip 124 px tall: size, sheets and time; what the checks find by layer and kind, the worst first, with what in this window can help; then the reader's notes. Pointing at a row or a line there brings that layer out and leaves only its marks.
  - The files are looked at once a second: a drawing saved again is read again, and size, order and ticks stay (a layer is known by its name). Another drawing starts at its own size, with its layers as drawn.
  - Without a drawing, or with one that can't be read, the right half says how to prepare one.
- **Enter** makes the piece in all three windows, unless a box has the keyboard: then it only ends what's typed there.
  - **The place is chosen on the map:** drag it, scroll or pinch, as on the canvas (what's under the pointer stays there). While it moves, the roads are drawn as plain lines at full speed; the map is asked for once the hand has been at rest for 0.15 s. Area, Centre and Reaches follow, and can be typed.
  - **Without a file** the picture's place says how to get one, with a link that opens the browser.

### 4.3 Explore
- **Pattern** (Design, between Piece and Wood and finish; `app/pattern.rs`): what makes the style what it is, for the whole piece: one to six rows a style (`ll_gen::choice`), each with what it does on hover, its limits, and a lock.
  - What's drawn by chance has a **Roll**: a number and dice. The number is the drawing.
  - A name's list can end in words of your own (a Julia set's two numbers, a shape's formula). They count once they can be drawn; until then the row says what's wrong with them.
  - A choice that means nothing for the others (the number of circles in a back that has none) isn't shown.
- **Shuffle**, a button at the foot of that section with its name on it (and in the palette): draws a new value for every choice that isn't locked, on the wood's own terms.
  - **It always shows a change, or says why it can't.** What it draws is made and compared with the piece; what would look the same is drawn again. When nothing can change the notice says so: everything's locked, a photo, a piece with nothing drawn by chance.
  - The notice names what's new, at most four of them ("Shuffled: Rings 18 mm, Lean 75 %, Window 40 %"), with Undo.
  - One place only: it used to be an icon in the top bar, far from what it changes.
- **The style's own**, beside it, puts every choice back.
- **What you changed by hand** on a layer survives all of this, and shows:
  - a dot after the layer's name in the list, "Changed by you" or "Added by you" on hover;
  - an arrow (↺) at the end of each setting you've changed, of the pattern, and of the layer's name: it puts that much back. No arrow, no change: the rows keep their full width.
  - What can't survive (another style; layers added, moved or taken out when the number of layers changes) goes with a notice that says so and has Undo.
- **Re-roll**, the dice beside a layer's pattern: a new draw of that layer, only on patterns that chance draws. A relief's layers are one drawing and are drawn again together.
- **Layers in step** (`ll_model::drawing`): where several layers are one drawing, the inspector has the layer's own settings first and then, under "On all 4 layers in step" (or "On both layers in step"), those of the drawing, which change on all of them. What the piece's Pattern decides (`choice::decides`, and the draw) isn't repeated in the inspector while it's as the recipe made it.
- **Variations (V)**, a button beside Shuffle (`app/variations.rs`): a page in the canvas's place with the piece as it is and eight other draws, each a step or two away from it in **what isn't locked under Pattern** (`ll_gen::choice::others`).
  - **Another eight** draws eight more. When a setting, a lock or the wood changes, they're drawn again from there; while you drag they're pale and can't be taken, and the piece itself is live in its card.
  - Each card has the whole piece in its own wood and stain, worked out coarsely (the checks run once it's taken), and says what's different in it, all of it on hover ("Cells 14 mm · Window 40 %"). As many across as makes them largest: three in most windows, five where there's much more width than height.
  - A click takes one, or the arrows and Enter: one undo step, back in the view the page was opened from, with a notice that names it and has Undo.
  - A piece without a recipe has other draws of its patterns, if chance draws them. When there's nothing to vary the page says why, in Shuffle's words.
- **Earlier**, a row under them, the last one first: what Shuffle and Variations drew, and what was there before each. Not every change is there: undo covers those.
  - A click brings one back (`Edit::Restore`, undoable) with its settings and what you'd changed on its layers. What you've chosen under Make stays as it is now, and so do your locks while it's the same style.
  - **A star**, on every card of the page, keeps a design: those with one are saved with the project, the last hundred others go when it's closed. A star isn't a change to the piece, so undo doesn't touch it; it does make the project unsaved.
### 4.4 Fix
- The `⚠` chip opens the issue drawer.
- Clicking an issue zooms to it.
- The named fix shows a **ghost preview** on hover or focus (`Intent::PreviewFix`; a spinner shows after 150 ms), then applies (undoable).
- A blocked export explains why and links to the drawer.

### 4.5 Make
The left panel holds what's added to build the piece, in sections that fold away; the canvas keeps its view (Sheets shows each part where it will be cut). A row shows only when it goes with what's chosen: combs aren't offered for a glued piece.

| Section | Rows |
|---|---|
| **Marks and tabs** | Layer numbers · Micro-tabs |
| **Frame and hanging** | Frame (None / Cut from wood / Printed) · its wall, chamfer, back panel and hanger · printed keyhole insert |
| **Holding the layers** | Hold with (Spacers / Combs) · crush ribs; for a glued piece: registration pins · glue zones and map · outline fence · printed jig corners |
| **Lights** | printed diffuser · light board, pixel baffles, board distance · front wash · forward ring · edge-lit back · gaps and LED rings · WLED board |
| **Printed parts** | filament · layers to print · colour relief |

A distance that depends on your LED strip has its **test print** beside it (an arrow: saves the file).
Every control emits `Edit::SetMake` (ARCHITECTURE §3).
### 4.6 Export (a workspace tab; Ctrl E switches to it)
- **Going there** shows the Sheets view; going back to Design or Make shows the view from before.
- **The panel:** what stands in the way first (errors, notes to check, each with its button), then
  - **Files:** laser software (the same setting as in Preferences), folder; for a single layer, copies and names for a set;
  - **Also write:** LightBurn project, G-code, mock-up picture;
  - **Export sheets**, and under it **The steps at the laser** (Cut it).
- **After an export:** a short report, one line each: how many sheets and how long they take, "Cut them in the order of their numbers", the assembly sheet's name, printed parts, the picture; a notice with **Show** opens the folder.
- **Cut it** (a view on the canvas toolbar, `app/cut_it.rs`): before you start; then the laser program's settings, what's alike for every wood once and each wood's own speed × passes after it; then each sheet with its wood, how it lies and its file. **Estimated values show "~".** The SVG carries no speeds, so this is how the right settings reach LightBurn.
- **Safety step 0:** always shown; the glasses are for this laser's own light, and it lists the sensitiser woods actually in the job.
- **K40 Whisperer selected:** "K40 Whisperer orders cuts itself: heat spreading and extra release passes are lost."
- **File names** follow the PLAN §7.2 pattern, numbered in cut order, in a folder per piece (`ll_io::exports`).
- *Not built:* the untested-wood banner with "Don't ask again" (`skip_untested_warning`), the test-cut detour that comes back to Export with a diff, a filename pattern of your own, "Open in LightBurn".
### 4.7 Long work
Export checks and arranging pieces show progress, an ETA and Cancel in the status bar (*not built*: "Checking…" and "Checked"). Editing during a run marks the results stale and restarts the job.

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
- **Every row is made by one trait** (`controls.rs`): a label of one width, then the control: a number, a gauge (a number with a slider for an aesthetic range), a list, a tick, a choice of two or three side by side. A panel never lays out a row itself.
- **Numbers:**
  - `DragValue` with units; hovering says what it does and its limits
  - **the piece follows while you drag**; one undo step per drag
  - **a typed number counts once it's entered** (Enter, Tab, or a click elsewhere): never at each digit, which passes through values nobody asked for. Esc leaves it as it was; Save and Export enter it first
  - **what can be typed** (`controls.rs`, `typed`): the number with or without its unit; a length in inches or centimetres too; a decimal comma. Anything unclear leaves the number as it was
  - **number locale** for what's shown, driven by a Preference (*not built*)
  - **units rule:** nominal sizes appear as labels ("12″ plywood"); measured values in the preference unit ("298.5 mm")
- **Changed-from-default dot**: right-click → Reset, or Ctrl+click.
- **Locks**: shown on hover **or focus**, always visible when locked.
- **Small pictures** (`app/pictures.rs`):
  - all of them, the styles' too, are made from the pieces themselves on worker threads and kept in the user's cache folder; none ship with the app
  - made at 800 px, averaged down to 400 and again to the pixels a card has: the graphics card alone would leave fine lace jagged (there are no mipmaps), so a card is **drawn from a new texture when its size or `pixels_per_point` changes**
  - only cards in view ask for one, and what came into view last is made first
- **Notices** (`app/notices.rs`; this document's older "toasts"):
  - our own, on an `egui::Area` at the bottom of the canvas, over the toolbar
  - each: icon + a sentence + an optional button (**Undo**, **Show**) + a cross
  - it stays 4 s and a little longer per word, at least 8 s with a button, and **pauses while the mouse is over it**; at most 3 stacked; **errors stay until closed**
  - a new one takes the place of one that says the same
  - Ctrl Z always works regardless of the notice
  - they are announced through an AccessKit live region (`set_live(Live::Polite)`) [✓]
- **Windows** (`app/window.rs`): one frame for all (name, cross, body that scrolls, a foot with its buttons), one at a time, moved by its name. Esc or the cross closes it; the one it was opened from shows again, and the focus goes back to what opened it. Questions (save changes?) are the same frame as a modal.
- **Pages:** Home's makers (name sign, star map, sound wave, inlay, lamp shade, tile panel) fill the screen like the editor: settings on the left with Export pinned under them, what they make in its wood in the middle, what you'll cut on the right (under the settings when it's narrow). The house or Ctrl W goes back.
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
  - Esc closes, in order: palette → modal → window → opened strip → Variations → focus mode; while you type, it only ends the typing
  - focus returns to the opener after a modal
  - **Regions** (*not built*): F6 / Shift F6 cycle regions (left panel → canvas → right panel → status bar → notices).
    - Each frame, a `RegionRegistry` records each region's first and last focusable widget ids.
    - F6 calls `request_focus(first)`.
    - Tab on a region's last id, or Shift Tab on its first, is consumed and wraps within the region.
    - Without this, egui's Tab order follows creation order across panels [✓ constraint].
  - **egui's built-in keys are taken over where they conflict** [✓ source, egui 0.37 `memory`/`context`]:
    - arrows normally move focus spatially and Esc clears focus before the app sees it, so the canvas and its children call `memory.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, tab: false })`;
    - Esc handlers restore focus explicitly with `request_focus(opener)`;
    - **focus never moves on hover**, so a half-typed field isn't committed by moving the mouse.
- **Shortcuts:**
  - **all of them are constants in `app/keys.rs`**: the tooltips, the menus, the commands and the sheet (F1) take them from there, written as the system writes them (⌘ on a Mac), and a test checks that the sheet has every command's key
  - **single-key shortcuts are gated on `ctx.text_edit_focused()`** [✓], and wait while a list, a menu, a window, the palette or a question is open; held down, a key counts once
  - **Space-pan** (*not built*: any drag on the canvas pans): at frame start, if the pointer is over the canvas and no text edit is focused, `consume_key(Modifiers::NONE, Key::Space)` and start the pan. Space and Enter would otherwise click the focused button [✓ source]
  - **egui's built-in keyboard zoom is turned off** (`ctx.options_mut(|o| o.zoom_with_keyboard = false)` [✓]), so Ctrl = / Ctrl + / Ctrl − zoom the **canvas**. **UI scale uses Ctrl Alt**, and is consumed before the zoom shortcuts, because `consume_shortcut` matches logically and ignores extra Shift/Alt [✓ source]
  - modifier shortcuts go through `consume_shortcut` and work everywhere [✓]
  - **each form registers its own shortcut map** (when there's more than one): 1–9 show one layer alone in layered forms and select list items elsewhere

  | Shortcut | Action |
  |---|---|
  | Ctrl N / O / S / Shift S / W | new / open / save / save as / close |
  | Ctrl Z / Ctrl Shift Z or Ctrl Y | undo / redo |
  | R | shuffle |
  | V | variations and back; there, arrows and Enter choose one |
  | drag · wheel or pinch | pan (in 3D: turn) · zoom |
  | Ctrl = or Ctrl + or numpad + / Ctrl − or numpad − / Ctrl 0 | zoom canvas / fit sheet |
  | arrows (canvas focused, nothing selected) | pan (*not built*) |
  | Ctrl Alt = / Ctrl Alt − / Ctrl Alt 0 | UI scale up / down / reset (also in Preferences and the palette) |
  | 1–9 · 0 | one layer alone, from the back, and its settings (again: all of them) · every layer |
  | D | 3D and back |
  | E | exploded view and back |
  | F | focus mode and back |
  | Ctrl E | Export tab |
  | Ctrl K | palette |
  | Ctrl , | preferences |
  | F1 or ? | shortcut sheet, on every screen |
  | F6 | next region (*not built*) |

  Tab is reserved for keyboard navigation.

## 6. Visual design system
- **Tokens** are constants in `crates/ll-app/src/theme.rs` (`DARK`, `LIGHT`), checked by its tests: every text and outline colour against every ground it's used on. (Planned as RON files with hot reload; a constant is checked when it's compiled, and there was nothing to gain from a file.)
  - `theme::install` writes **both** styles; following the OS uses `ctx.set_theme(ThemePreference::System)` [✓]
  - code outside `theme.rs` never names a colour: it asks `colors(ui)`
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
  | **selection.bg** | #295861 (accent 35% over panel) | text on it #ECF8FA **7.3** | `visuals.selection.bg_fill` |
  | button / hovered / held | #30343B / #3B4049 / #454B56 | text ≥ 4.5 on each | `widgets.*.weak_bg_fill` |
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
  | selection.bg, text on it | #CBE3E7, #084049 | 8.5 |
  | button / hovered / held | #E3E6EB / #D7DBE2 / #C9CFD8 | text ≥ 4.5 on each |

- **On the canvas** (wood colours vary, so tokens alone can't guarantee contrast):
  - **selection and focus rings** are a 2 pt cyan ring inside a 1 pt #111214 outer ring. **Rule: at least one ring is ≥ 3:1 on every built-in wood colour**, tested on all of them: birch #E3C9A0 dark 11.7; walnut dark 2.0 / cyan 4.4; padauk dark 3.4 / cyan 2.5;
  - a **2 pt panel-coloured gap** separates a focus ring from a cyan primary button (otherwise 1:1);
  - **grain arrows** on solid-wood sheets (Make) use the same dual-ring style;
  - **issue pins** sit on a #111214 disc (warning 10.2:1, error 6.8:1), so they read on any wood.
- **Typography:**
  - **Inter Variable (OFL), base 14 pt**, weights chosen via the `wght` axis (variable fonts are supported in 0.37 [✓])
  - scale 12 / 14 / 16 / 20 / 26; minimum 12
  - egui 0.37 **does hint** (`font_hinting = true`) and shapes text with harfrust; 14 pt is chosen for readability at 100–125% scaling [✓]
  - OpenType features can't be selected, so Inter is shipped whole **with its own fixed-width digits in place of the usual ones** (`packaging/fonts/tabular_digits.py`): a value doesn't wobble as it's dragged. Inter's OFL has no Reserved Font Name [✓]
- **Fonts and fallback:**
  - Fonts live in `crates/ll-app/assets/fonts/`, with a README naming the source and licence.
  - **Phosphor is vendored** (MIT) and has **a font family of its own** (`theme::icons()`, `icon.rs` names the icons in use), so an icon never stands in for a letter. Semi-bold Inter is a family too: headings and what stands out.
  - **CJK and other scripts** on screen use eframe's default **`system_fonts`** fallback [✓]. For **cutting** non-Latin text (M2p), the user picks an installed or bundled outline font; the app warns when glyphs are missing.
- **App icon:** a flower cut through five layers of wood, light in front and dark at the back, with the accent showing through the middle. On a Mac it's on a tile of that same accent; on Windows and Linux it's the round piece alone. The smaller it's shown, the less is in it: leaves and dots round the rim from 128 px, five layers from 48 px, three below that. Our own drawing (`packaging/icon/draw.py`), with nothing in it from anyone else.
- **Icons:** Phosphor regular, 16 pt in rows, 18 pt in toolbars. **No emoji anywhere**; kittest enforces this by panicking on missing glyphs [✓].
- **Spacing:** 4 / 8 / 12 / 16 / 24; controls 26 pt high; radius 6, windows 10; 1 pt borders.
- **Interface size:** 80–200 % in eight steps (Preferences, the palette, Ctrl Alt + / − / 0).
- **Canvas** (`ll_render::flat`, `app/canvas.rs`):
  - every layer in **its own wood**: its colour, grain running as it lies on the sheet, edges browned by the laser, and its stain when there's a plan. 3D has the same colours where the light falls (`ll_render::look` undoes what its light and tone map would do to them)
  - **soft shadows** from each layer on the ones behind, wider the deeper they fall, and each layer a little darker than the one before it, so a stack in one wood still reads as a stack
  - **what's scored or engraved** on it, browned as the laser leaves it, a scored line 0.3 mm wide: textures, a knot's crossings, titles, the marks for putting the layers together. Where a line would be under a third of a pixel wide, the picture is drawn at twice the pixels, so it fades instead of breaking up
  - a backlit piece glows from behind
  - Sheets: each sheet in the wood it's cut from, its number and what's on it underneath, each part in place, the cut lines crisp at any zoom; also what's scored beside the layers (hold-down marks, the hanger's place)
  - without wgpu, egui draws the same shapes flat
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
- **Canvas:** an off-screen picture drawn by `ll_render::flat` from persistent buffers, and drawn again only when something in it changed: a pan, a zoom, a layer, the size (ADR-0002). Marks, highlights and names are egui shapes over it.
- **Caching:** small pictures as cached textures, a few new ones a frame; static galleys.
- Budgets and profiling: ENGINEERING §7.

## 9. Help, preferences, states
- **Learning:**
  - Home's samples and its **Your first cut** card
  - dismissible first-run **coach marks** (Shuffle, notes chip, Export)
  - **Help menu (?)**: Docs, Glossary, "Your first cut" guide, Keyboard shortcuts (F1), Report a problem (`--diag` bundle), About (versions, engine fingerprint, licences)
- **Preferences** (a window; every change is kept as it's made):
  - **Look:** theme, interface size · **Laser:** which, its program, its air assist · **Files:** the LL Studio folder · **3D printer:** whether you have one, its measured fits (each with its test print) and filament prices · **Cutting times:** what makes the estimates fit your machine
  - *Not built:* units, number locale, currency, reduced motion, filename pattern, tips on/off, cache sizes, the paths of LightBurn and Bambu Studio
  - **Renderer:** wgpu / Compatibility (OpenGL) (*not built: the app falls back by itself*).
  - **Graphics card** (*not built*): "○ Automatic (Windows decides) ○ Power saving: Intel UHD 630 ○ High performance: NVIDIA RTX 2070 · Takes effect after restart [Restart now]".
    - Names are filled from `enumerate_adapters`.
    - Automatic maps to `PowerPreference::None`; the explicit choices use a `native_adapter_selector` by device type. egui-wgpu's own default is HighPerformance, which would wake the discrete GPU on every launch [✓ source].
    - The default is Automatic.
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
- **Structure (as built):**
  - `ll-app/src/app.rs`: the app's state and its frame; `app/`: a file per part of the screen: `home`, `first_run`, `new_piece` with `gallery`, `preview` and `cost`, `pictures` (the small ones), `bars` (top and status bar), `piece`, `wood`, `make`, `export`, `layers` (list and inspector), `checks`, `canvas` and `front` (a piece from the front, for it, New piece and the small pictures), `view3d`, `stock` (what the piece is cut from), `cut_it`, `rail` (narrow windows), `window`, `notices`, `palette`, `prefs`, `tools` with a file per tool, `import`, `map`, `subject`, `document` (files, prompts, shortcuts)
  - plus `theme.rs`, `icon.rs`, `controls.rs`; the words for every pattern's settings are in `ll_gen::words`, beside the patterns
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
| Home | New piece / Open / project card / sample | the LL Studio folder, `ShellState.recent`, samples | shell `NewPiece`, `Intent::Open(path)`, shell `OpenSample` (a piece without a file) |
| Home | a project's ⋯: Open, Duplicate, Rename…, Show in folder, Take off this list | the file | the file itself; `ShellState.recent` |
| Home | Your first cut ①②③, × | `calibration`, `ShellState.pending_tests`, export folders | shell `StartTestCut`, `OpenSample`; `ShellState.first_cut_dismissed` |
| Home | a test cut waiting: Enter results, × | `ShellState.pending_tests` | opens §3.6 results; forgets it |
| New piece | style card, Find a style | `Style::ALL` | shell state `New.style` |
| New piece | shape, size, layers, assembly, light, texture, photo rows | `New`, what the style can have | shell state `New` |
| New piece | Create | `New` | shell `Opening` with the engine that worked it out (`Msg::Open`) |
| First run | each step | `ShellState.profiles` | shell `SaveProfile` (machine, stock with grain, air-assist control) |
| Test cut | wood ▾, [Save test file], [I've cut it] | `calibration` | `Intent::StartTestCut` (writes the file via IO) |
| Results form | all rows, [Save to …] | `calibration` | `Intent::SaveTestResults` |
| Project menu | New / Open / Save / Save as / Close / Show in folder | `path`, `saved_rev` | shell `NewPiece`, `Intent::{Open, Save, SaveAs, Close}`, shell `ShowInFolder` |
| Top bar | undo / redo / palette / ? / ⚙ | `rev` | `Undo`, `Redo` (coordinator), shell palette/help/prefs |
| Design | every parameter row | `document.project.piece`, `pending` | `Edit::SetParam` (gesture-coalesced; a drawing's, on all its layers) |
| Design | Family ▾ / Source ▾ | piece | `Edit::SetFamily`, `Edit::SetParam(source)` |
| Design | 🔒 on a row or band | `piece.locks` | `Edit::SetLock` |
| Design · Pattern | each choice / Roll / own words / The style's own | `recipe.choices` | `Edit::Remake` (gesture-coalesced) |
| Design · Pattern | 🔒 on a choice | `recipe.kept` | `Edit::Remake` |
| Design · Pattern | Shuffle | `recipe`, `piece.locks` | `Change::Draw(Edit::Remake)`; without a recipe `Change::Draw(Edit::Shuffle)` |
| Variations | a card | drawn by the window (`choice::others`) | the same two |
| Variations | an earlier design | `document.history` | `Change::Draw(Edit::Restore)` |
| Variations | ☆ on any card | `document.history` | `Change::Star` (not undoable) |
| Right list | layer row / add / remove / drag | `layers`, `items` | `Selection` (UI-local), `Edit::{AddLayer, RemoveLayer, MoveLayer}` |
| Inspector | ↺ on a setting, the pattern, the layer | `project.made` | `Edit::PutBack` |
| Layers; Inspector | a layer's name (double-click the row, or type under **Name**; blank: its pattern's) | `Layer::name` | `Edit::NameLayer` |
| Inspector | band row, [Re-roll], named fix, [Go to] | `selection`, `issues`, `fix_preview` | `Edit::RerollBand`, `Intent::PreviewFix` (hover/focus), `Edit::ApplyFix`, UI-local zoom |
| Issue drawer | [Cut as is] / [Undo check] | `issues`, `document.acks` | `Intent::Ack`, `Intent::Unack` |
| Canvas toolbar | mode / fit / zoom | UI-local view state | `Intent::ViewChange` (no model change) |
| Status bar | laser / board chips, [Cancel] | `estimates`, `jobs` | opens Job setup, `Intent::Cancel(scope)` |
| Design · Wood and finish; Inspector | the piece's wood ▾, a layer's own ▾, stain ▾ | `document.project.setup` | `Edit::{SetWood, SetStock, SetStain}`; the engine is told what each layer's wood asks for (`Msg::SetProfiles`) |
| Job setup | laser ▾, board thickness, grain, sheet, [Turn on] warnings | shell settings, `calibration` | shell (the laser through its wood's profile), `Intent::SetWarningSkip` |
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
