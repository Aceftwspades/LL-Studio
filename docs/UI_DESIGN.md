# LL Studio — UI & UX Design Spec

Status: v1, 2026-11-20. **Top-priority reference for all UI work.** Companion to `ENGINEERING.md`.
Tags: **[S]** sourced, **[D]** design decision, **[V]** to verify.

---

## 1. What we learned from other tools
| Tool | Lesson |
|---|---|
| **LightBurn** | Powerful but **dense**: "packed with buttons, menus, and windows", a steep learning curve, and a v2.1 complaint that the UI **eats the viewport**; error messages frustrate users [S]. → Keep the canvas sacred; write plain-language errors |
| **xTool Creative Space** | "Remarkably easy to pick up", but basic, and long-time users dislike feature removals and paywalled gimmicks [S]. → Easy start *and* depth; never remove working features |
| **Figma UI3** | "Work should be the center of the canvas". The properties panel has an **action header for the selection**, related layout controls are **grouped**, and a **Minimize UI** mode collapses the side panels. Floating panels drew complaints [S]. → Docked panels, grouping, a collapse-all mode |
| **Blender Properties** | **A consistent single-column layout**, reflowing to multiple columns only when wide enough; less obtrusive so content gets room [S] |
| **Rerun viewer (egui)** | A themed egui app via **design tokens** (dark/light RON files, hot-reload), with the **Inter** font, an icon set, list items, modals, notifications and a **command palette** (`re_ui`) [S]. → The proof that egui can look polished: copy the *approach*, not the crate |
| **Adobe Firefly / generative tools** | A panel bundles **presets + parameters**. **Thumbnail presets** come first with **dropdowns for finer control** below (progressive disclosure). Variation buttons, seed controls and version history are standard [S] |
| **HistoryPalette / Design Explorer research** | **Thumbnail timelines** of past versions support skimming and reuse; thumbnail grids of iterations; a parameter-extent strip shows one parameter across its range [S] |
| **Parametric VR study** | Even against novel interfaces, a **single panel of sliders** was the most preferred control [S]. → Don't over-innovate the parameter UI |

## 2. Principles
1. **Canvas first.**
   - The design occupies most of the window.
   - Panels are docked, single-column and collapsible.
   - A **Focus mode** (Tab or F) hides all panels [S][D].
2. **Start from a result, not a blank page.**
   - "New piece" opens a **gallery of templates/presets with thumbnails**.
   - Every template is a working, cuttable design for the current machine and sheet [S][D].
3. **Progressive disclosure:**
   - each section shows **3–6 key controls**
   - "More" expands advanced ones, and an Advanced section holds machine-level knobs
   - this keeps decision time low (Hick's law) and complexity on demand [S]
4. **Explore safely:**
   - every change is undoable
   - **Shuffle / Variations** never lose work (history thumbnails)
   - **locks** keep chosen parameters fixed while randomising others [S][D]
5. **Always-live preview.**
   - Edits show immediately (interactive LOD).
   - Exact validation follows in the background, with a subtle "checking…" state and no blocking dialogs [D].
6. **Problems are guidance, not errors:**
   - DFM issues appear **on the canvas** where they are
   - each comes with one sentence of why and a **Fix** button
   - severity is shown by icon *and* colour [S][D]
7. **Discoverable first, fast later:**
   - menus and buttons are labelled and show their shortcut
   - a **command palette (Ctrl+K)** and shortcuts are accelerators for practised users [S]
8. **Consistent and calm:**
   - one accent colour, one icon set, one spacing scale
   - motion only to explain change (≤ 150 ms)
   - no decorative noise [S][D]

## 3. Information architecture and layout
**Three workspaces** (tabs in the top bar), the same project throughout:

| Workspace | Purpose |
|---|---|
| **Design** | pattern, layers, outline, finish |
| **Build** | construction (spacers, frame, jig, LEDs, printed parts), nesting onto sheets, BOM/cost |
| **Export** | per-sheet SVG, adapters, 3MF, assembly sheet, warnings to acknowledge |

The 3D preview is a canvas *mode*, available in every workspace, not a separate place.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ◉ LL Studio  Lotus Mandala ▾   [Design] Build  Export     ↶ ↷   ⌘K   ◐  ⚙   │  top bar 40 px
├───────────────┬───────────────────────────────────────────┬──────────────────┤
│ DESIGN        │                                           │ LAYERS     7     │
│ ▸ Outline     │                                           │ ▣ 7 Front   ⚠1  │
│ ▾ Pattern     │                                           │ ▣ 6 Detail      │
│   Family  ▾   │              CANVAS                       │ ▣ 5 Band C      │
│   Folds  12 ◂▸│     (2D stack with shadows  |  3D)        │ ▣ 4 Band B      │
│   Bands   5 ◂▸│                                           │ ▣ 3 Band A      │
│   ▸ More…     │                                           │ ▣ 2 Lattice     │
│ ▸ Layers      │                                           │ ▣ 1 Backer      │
│ ▸ Finish      │                         ┌───────────────┐ ├──────────────────┤
│               │                         │2D│3D│ ⇕explode│ │ INSPECTOR        │
│ ┌───────────┐ │                         └───────────────┘ │ Layer 7 · Front  │
│ │🎲 Shuffle │ │                                           │ wall 2.0 mm      │
│ └───────────┘ │                                           │ reveal 2.4 mm ✓  │
│ ◻◻◻◻◻ history │                                           │ ⚠ thin neck (1)  │
├───────────────┴───────────────────────────────────────────┴──────────────────┤
│ ✓ 0 errors  ⚠ 1 warning · 20 W diode · 12″ birch ×3 sheets · ⏱ 1 h 48 m · $14 │  status bar 28 px
└──────────────────────────────────────────────────────────────────────────────┘
```

- **Left panel (≈ 300 px):** the **workspace's controls** as accordion sections in a fixed order that mirrors the pipeline: Outline → Pattern → Layers → Finish (Design); Construction → Sheets & nesting → Parts (Build). Single column [S].
- **Centre:** the canvas, with a floating mini-toolbar (2D/3D, exploded slider, layer peek, zoom-to-fit) that stays clear of content.
- **Right panel (≈ 280 px):**
  - a **Layers list** (thumbnails, visibility, solo, per-layer issue badges)
  - an **Inspector** for the selection (layer, band, motif, part), with an **action header** (re-roll, lock, delete) as in Figma UI3 [S]
- **Status bar:** a **project health summary**:
  - error/warning chips that open the issue drawer
  - machine and sheet
  - sheet count, cut time and cost, each clicking through to its details
- **Docking:** **fixed panels in v1** (egui `SidePanel`/`TopBottomPanel`, resizable, collapsible, with a "Reset layout" command). Movable docking (`egui_tiles`, Rerun-maintained, egui 0.37 compatible [S]) only if users ask: docking adds complexity, and floating panels drew complaints in Figma [S][D].
- **Minimum window:** 1280×720 must work. Below 1440 px wide the right panel auto-collapses to icons.

## 4. Key flows
1. **First run (onboarding, < 60 s):**
   - laser, sender software, air assist (PLAN §2.1)
   - sheet preset + measured size/thickness
   - optional printer
   - "Cut the calibration coupon now?"

   Every step can be skipped, with sensible defaults (20 W diode, LightBurn, 12″ 3 mm birch) [D].
2. **New piece:**
   - choose a **form** (Shadow box · Ornament · Lamp shade · Inlay · Tile set · Edge-lit · Personalised)
   - then a **template gallery** for it (thumbnails, filterable by family)
   - "Use" opens it in Design [S][D]
3. **Explore:**
   - adjust the 3–6 primary controls
   - **Shuffle** (seed) or **Variations** (a 3×3 grid of thumbnails varying unlocked parameters; click one to adopt it)
   - **history strip** of thumbnails (click to restore, star to keep)
   - per-band 🎲 re-roll in the Inspector [S][D]
4. **Fix:**
   - the status chip shows ⚠ 2 and opens the **issue drawer** (list grouped by layer)
   - clicking an issue zooms the canvas to it and highlights the area
   - **Fix** applies the suggested change (thicken, widen gap, re-roll motif), which is undoable [D]
5. **Build:**
   - pick the construction and spacer type
   - see **sheets nested** (per finish group) with utilisation %
   - choose printed parts (`fab`) with their filament
   - **BOM/cost** is live [D]
6. **Export:**
   - one dialog:
     - sheet thumbnails in cut order
     - per-file names
     - the sending-software adapter
     - advisory issues to **acknowledge** (checkboxes)
     - estimated time, filament and cost
   - "Export folder" writes everything
   - "Open in LightBurn" is a convenience [D]
7. **Coupon:**
   - a guided page with a printable coupon and a results form (measured values, pass/fail by eye)
   - writes back to the machine profile with a before/after summary [D]

## 5. Controls and widgets
- **Numeric parameters:**
  - an egui `DragValue` with **units** (mm/in per preference)
  - drag to scrub, double-click to type
  - a **slider + value** pair for bounded aesthetic parameters
  - **soft vs hard ranges:** soft is the slider span, hard is the DFM clamp. Clamping shows a tooltip naming the reason ("limited by your 2.0 mm minimum wall") [D]
- **Changed-from-default indicator:**
  - a dot beside the label; click to reset that parameter
  - section headers show a dot if any child changed [S][D]
- **Locks:** a padlock beside each randomisable parameter; Shuffle and Variations respect locks [S][D].
- **Enums:** segmented buttons for 2–4 options (Spaced | Glued); a dropdown with thumbnails for families and recipes [D].
- **Thumbnails everywhere a choice is visual** (families, outlines, recipes, presets, history), rendered from the real pipeline at low resolution on workers and cached by key [S][D].
- **Colour/finish pickers:** catalogue swatches (Bambu filament colours; wood species presets) before a free picker [D].
- **Layer list rows:** thumbnail 32 px, name, eye, solo, issue badge, drag to reorder where the recipe allows [D].
- **Feedback:**
  - **toasts** for completions ("Exported 4 sheets")
  - inline progress on the button that started the work
  - no modal spinners
  - a **stale preview** is dimmed slightly with "updating…" in the status bar [D]
- **Undo/redo:**
  - an explicit **command model**: every edit is a `Command` with apply/revert (ENGINEERING §6)
  - continuous drags **coalesce into one undo step on pointer release**
  - egui's `Undoer` (snapshot-based, now with redo) is acceptable for small widget-local state only [S][D]
- **Command palette (Ctrl+K):** fuzzy search over every action and setting, showing shortcuts. The same approach appears in Rerun's re_ui [S].
- **Default shortcuts:**

  | Shortcut | Action |
  |---|---|
  | Ctrl+Z / Ctrl+Shift+Z | undo / redo |
  | Space | shuffle |
  | V | variations |
  | 1–9 | solo layer |
  | E | exploded view |
  | 3 | 2D/3D |
  | F | focus mode |
  | Ctrl+E | export |
  | ? | shortcut sheet |

## 6. Visual design system (design tokens)
- Tokens live in **`ll-app/assets/theme/{dark,light}.ron`**, loaded at start and **hot-reloaded in debug** (the Rerun approach [S]). They are applied to `egui::Style`/`Visuals` in one function. Widgets never hard-code colours or sizes.
- **Colour (dark, default):**

  | Token | Value |
  |---|---|
  | `bg.app` | #16171A (not pure black, which strains the eyes and kills depth [S]) |
  | `bg.panel` | #1D1F23 |
  | `bg.raised` | #25282D |
  | `bg.canvas` | #111214 (the canvas sits *deeper* than panels, so the artwork pops) |
  | `border.subtle` | #2E3137 |
  | `text.primary` | #E8EAED |
  | `text.secondary` | #A6ABB3 |
  | `text.disabled` | #6B7079 |

  - **Accent:** one, a **laser-amber `#F5A524`** (warm, wood-friendly, and distinct from the error red). It is used for selection, the primary button and focus rings.
  - **Semantic colours (colour-blind-safe, always with an icon):**

    | Meaning | Colour | Icon |
    |---|---|---|
    | error | #F2555A | ⛔ |
    | warning | #E8B931 | ⚠ |
    | ok | #3FB97F | ✓ |
    | info | #4C9AFF | ℹ |

  - Depth comes from lighter surfaces, not shadows (shadows don't read on dark) [S].
  - Text contrast ≥ 4.5:1 against its surface (WCAG AA); APCA check later [S].
  - **Light theme:** the same tokens inverted (bg #F6F7F9, panel #FFFFFF, canvas #ECEEF1, text #1B1D21). The user toggles in the top bar (◐), defaulting to the OS setting [S].
- **Typography:**
  - **Inter** (OFL) for UI at **13 px base**; scale 11 (caption) / 13 (body) / 15 (section) / 18 (title) / 24 (empty-state headline)
  - line heights on a 4 px rhythm [S]
  - numeric fields use **tabular figures**. egui has no OpenType feature switching, so a **monospace face (e.g. JetBrains Mono, OFL) for numbers** keeps columns aligned [V: confirm egui font-feature support]
- **Icons:** **Phosphor** via `egui-phosphor` (MIT/Apache [S]), regular weight, **16 px in rows, 20 px in toolbars**, aligned to a 4 px grid. One set only [S].
- **Spacing (4/8 grid):**
  - 4 inside small components, 8 between components, 12 panel padding, 16 section gaps, 24 page margins in dialogs
  - controls 24 px high (28 px for primary buttons)
  - corner radius 6 (controls) / 8 (panels and cards)
  - 1 px subtle borders [S]
- **Canvas look:**
  - neutral `bg.canvas` with a faint sheet outline and a 10 mm grid (toggle)
  - layers drawn with finish colours and soft drop shadows by stack depth (the 2D shadow preview, PLAN §9)
  - selection = amber outline; issues = semantic markers with icon pins
- **Motion:** 100–150 ms ease-out for panel collapse, toasts and hover; respects an OS **reduced-motion** setting [D].

## 7. Accessibility
- **AccessKit is on by default in eframe on native platforms**:
  - egui exposes its widget tree to screen readers (UI Automation on Windows)
  - built-in widgets register roles and names
  - custom widgets (canvas items, layer rows, thumbnails) must set a role and label [S]
- **Keyboard:**
  - everything reachable by Tab and arrows
  - visible amber focus ring
  - the canvas supports arrow-key nudging and Enter to open the Inspector [D]
- **Never colour alone:**
  - icons and text with every severity colour
  - layer colours paired with numbers [S]
- **UI scale:**
  - Ctrl+= / Ctrl+− sets egui `zoom_factor` (persisted)
  - respects OS DPI
  - minimum 11 px text [D]
- **Tests:** `egui_kittest` queries by AccessKit role and name, so accessibility is tested continuously [S].

## 8. UI performance
- **Reactive repainting:**
  - egui repaints on input
  - workers call `ctx.request_repaint()` only when new results arrive
  - animations use `request_repaint_after`
  - idle CPU ≈ 0 [S]
  - beware: `request_repaint_after` with tiny delays every frame can still cap the frame rate or cause immediate repaints, so use event-driven requests for streamed updates [S]
  - debug builds show `repaint_causes` to find accidental continuous repaints [S]
- **Never rebuild heavy things per frame:**
  - canvas geometry is triangulated once per result (PLAN §9.0) and cached
  - thumbnails are textures cached by key
  - text layouts (galleys) for static labels are cached
  - tessellation of many rounded rectangles and shadows increases vertex count, so the shadow look comes from cached textures, not live shapes [S]
- **Frame budget:**
  - UI work < 4 ms per frame at 60 Hz
  - puffin scopes around panels, with the profiler window in debug [S]
  - target spans < 1–2 ms [S]
- **3D:** rendered offscreen (PLAN §9.1) and shown as one texture, so the egui pass stays cheap.

## 9. Content and copy
- **Voice:** short, friendly and specific. Say what happened, why, and what to do.
  - ✗ "Min-width violation A_k"
  - ✓ "The bridge under the left petal is 1.4 mm after cutting; your material needs 2.0 mm. [Thicken] [Remove petal]"
- **Units:** show the user's unit (mm/in) everywhere, with consistent decimals (1 for mm sizes, 2 for in, 0 for counts).
- **Empty states:** illustration-free, one headline plus one primary action ("Start from a template").
- **Names:** use trademark-safe names in the UI ("isohedral tessellation", "region fills"), and credit traditions in preset descriptions (PLAN §14).

## 10. Implementation notes (egui)
- **Structure:**
  - `ll-app/src/ui/` has one module per panel (`top_bar.rs`, `design_panel.rs`, `layers_panel.rs`, `inspector.rs`, `canvas/`, `status_bar.rs`, `export_dialog.rs`, `palette.rs`)
  - plus `ui/widgets/` for reusable controls (`param_row`, `thumb_picker`, `issue_chip`, `layer_row`, `lockable_drag_value`)
  - plus `ui/theme.rs` (token loading and application)
- **Pattern:**
  - panels read an immutable `ViewModel` snapshot and return `Vec<Command>`
  - they never mutate the project directly
  - the app loop applies commands, which feed undo and the worker coordinator (ENGINEERING §6)
  - this keeps the UI testable with `egui_kittest`, and the model independent of egui [S][D]
- **Persistence:** egui memory/persistence (eframe `persist`) is used for layout and preferences only; the project file holds design state.
- **Node graph:** for the M3b SDF shader graph, `egui-snarl` (MIT/Apache, egui-compatible) [S]. Elsewhere, no node UI: recipes are presented as ordered sections.

## Sources
- [xTool — XCS vs LightBurn](https://www.xtool.com/blogs/buyer-guide/xtool-creative-space-vs-lightburn)
- [LightBurn forum — UI encroachment on viewport (2.1)](https://forum.lightburnsoftware.com/t/2-1-00-ui-encroachment-on-viewport/189891)
- [LightBurn forum — font size and option tabs](https://forum.lightburnsoftware.com/t/a-few-minor-complaints-font-size-and-option-tabs/33690)
- [Trustpilot — LightBurn reviews](https://uk.trustpilot.com/review/lightburnsoftware.com?page=2)
- [craftetch — XCS vs LightBurn](https://craftetch.com/?p=3574)
- [MakeUseOf — xTool M1 review](https://www.makeuseof.com/xtool-m1-review/)
- [xTool community — future of creation](https://projects.xtool.com/discussion/1946)
- [Figma — designing UI3](https://www.figma.com/blog/our-approach-to-designing-ui3/)
- [Figma — navigating UI3](https://help.figma.com/hc/articles/23954856027159)
- [Figma forum — UI3 feedback](https://forum.figma.com/share-your-feedback-26/ui3-feedback-3058/index8.html)
- [Blender — properties editor design](https://projects.blender.org/blender/blender/issues/54951)
- [Blender — HIG layouts](https://developer.blender.org/docs/features/interface/human_interface_guidelines/layouts/)
- [UX Planet — designing a properties panel](https://uxplanet.org/how-to-design-properties-panel-4d562cc47da3)
- [re_ui (docs.rs)](https://docs.rs/re_ui)
- [rerun_ui_kit](https://docs.rs/rerun_ui_kit/latest/rerun_ui_kit/)
- [egui_charts design tokens](https://docs.rs/egui-charts/latest/egui_charts/)
- [Adobe — designing for generative AI experiences](https://adobe.design/ideas/designing-for-generative-ai-experiences)
- [HistoryPalette (arXiv)](https://arxiv.org/html/2501.04163v2)
- [CMU thesis — parameterized design](https://csd.cmu.edu/sites/default/files/phd-thesis/CMU-CS-20-104.pdf)
- [Blueprint — generative design tool](https://blueprint.page/)
- [Hey Building! — parametric VR interfaces](https://www.researchgate.net/publication/385107006_Hey_Building_Novel_Interfaces_for_Parametric_Design_Manipulations_in_Virtual_Reality)
- [Laws of UX (UK DfE)](https://accessibility.education.gov.uk/profession-guidance/interaction-design/laws-of-ux)
- [LogRocket — Hick's law](https://blog.logrocket.com/ux-design/using-hicks-law-help-users-make-decisions)
- [UX Mag — cognitive load vs discoverability](https://uxmag.com/articles/balancing-cognitive-load-and-discoverability)
- [Jakob Nielsen — cognitive load](https://jakobnielsenphd.substack.com/p/cognitive-load)
- [Apple HIG — dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode.md)
- [Toptal — dark UI design](https://www.toptal.com/designers/ui/dark-ui-design)
- [LogRocket — dark mode best practices](https://blog.logrocket.com/ux-design/dark-mode-ui-design-best-practices-and-examples/)
- [Zight — dark mode best practices](https://zight.com/blog/dark-mode-best-practices/)
- [Inkbot — dark mode](https://inkbotdesign.com/dark-mode/)
- [designsystems.com — space, grids and layouts](https://www.designsystems.com/space-grids-and-layouts/)
- [spec.fm — 8-pt grid](https://spec.fm/specifics/8-pt-grid)
- [Atlassian — spacing](https://atlassian.design/foundations/spacing)
- [Material — metrics and keylines](https://m1.material.io:443/layout/metrics-keylines.html)
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui discussion — request_repaint_after](https://github.com/emilk/egui/discussions/4501)
- [egui performance considerations](https://app.studyraid.com/en/read/105424/4737053/performance-considerations-and-optimization)
- [egui_tiles](https://github.com/rerun-io/egui_tiles)
- [egui_dock](https://github.com/anhosh/egui_dock)
- [egui Undoer](https://doc.servo.org/egui/util/undoer/struct.Undoer.html)
