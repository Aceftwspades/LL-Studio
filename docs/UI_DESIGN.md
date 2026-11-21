# LL Studio — UI & UX Design Spec

Status: **v2, 2026-11-21, revised after review round 14** (a creative-tools UX designer with egui experience). **Top-priority reference for all UI work.** Companion to `ENGINEERING.md`.
Tags: **[S]** sourced, **[D]** design decision, **[V]** verify, **[✓]** computed or checked.

**All sizes are in egui points (logical px)**, never physical pixels.

---

## 1. Lessons from other tools
| Tool | Lesson |
|---|---|
| **LightBurn** | Powerful but **dense**: "packed with buttons, menus, and windows", a steep curve, a v2.1 complaint that the UI **eats the viewport**, and font-size complaints; error messages frustrate users [S]. → Keep the canvas sacred, use readable type, write plain-language errors |
| **xTool Creative Space** | Easy to pick up but basic; users dislike removed features and paywalled gimmicks [S]. → Easy start *and* depth |
| **Figma UI3** | Work at the centre; a selection **action header**; grouped controls; **Minimize UI** mode. Floating panels drew complaints [S]. → Docked panels, focus mode |
| **Blender Properties** | A **single-column layout**, reflowing only when wide [S] |
| **Rerun viewer (egui)** | A polished egui app via **RON design tokens** (dark/light, hot reload), Inter, an icon set, list items, notifications and a **command palette** [S]. → Copy the approach |
| **Generative tools** (Firefly, Blueprint) | **Thumbnail presets first**, fine controls on demand; variations, seeds, version history [S] |
| **HistoryPalette / Design Explorer** | **Thumbnail timelines** for skimming and reuse; iteration grids [S] |
| **Parametric VR study** | **A single panel of sliders** was still the preferred control [S]. → Don't over-innovate parameter UI |
| **Vector and laser tools** | **Hold Space to pan** is a universal convention (Figma, Illustrator, LightBurn) [D] |

## 2. Principles
1. **Canvas first.** Panels are docked, single-column and collapsible, with a **Focus mode (F)** that hides them all [S][D].
2. **Never a blank canvas.**
   - First run opens a template directly.
   - "New piece" starts from a **gallery** of working, cuttable templates for your machine and sheet [S][D].
3. **Progressive disclosure:** 3–6 key controls per section, "More" for the rest, and machine knobs under Advanced (Hick's law) [S].
4. **Explore safely:** everything is undoable; Shuffle and Variations never lose work; locks keep chosen values [S][D].
5. **Always-live preview:**
   - immediate interactive LOD, exact validation in the background
   - "checking…" in the status bar, never a blocking modal [D]
6. **Problems are guidance:** on-canvas markers, one sentence of *why*, a **Fix** button, and severity by icon *and* colour [S][D].
7. **Discoverable first, fast later:** labelled menus and buttons show their shortcut; **Ctrl K** command palette [S].
8. **Calm and consistent:** one accent, one icon set, one spacing scale, motion ≤ 150 ms [S][D].
9. **Speak maker, not engineer:**
   - plain words with **glossary tooltips** for unavoidable terms (wall, gap, reveal, kerf, char)
   - "DFM" never appears in the UI [D]

## 3. Information architecture
### 3.1 Screens
| Screen | Contents |
|---|---|
| **Home** | recent projects (thumbnails), "New piece", "Calibration", "Open…", and a "Restore unsaved work from 14:02?" banner after a crash |
| **Project window** | three **workspaces** (top-bar tabs) over the same project. **Design** (form, pattern, layers or pieces, finish), **Build** (spacers, frame, jig, LEDs, printed parts, nesting onto sheets, cost), **Export** (files, adapters, acknowledgements). The 3D preview is a canvas *mode* in every workspace |
| **Calibration hub** | each coupon (cut, inlay fit ladder, bend, print fit, diffuser) with its **status per material** (not done / done on date) and the values it set |
| **Profiles** | machines, materials, sheets, printers, LEDs |
| **Preferences** | units, theme, UI scale, reduced motion, autosave interval |

### 3.2 Project window layout (default at ≥ 1440 pt wide)
```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ◉ LL Studio  Lotus Mandala ▾   [Design] Build  Export    ↶ ↷  Ctrl K  ◐  ⚙  │ top bar 40 pt
├───────────────┬───────────────────────────────────────────┬──────────────────┤
│ DESIGN        │                                           │ LAYERS     7     │
│ ▸ Form        │                                           │ ▣ 7 Front   ⚠1  │
│ ▸ Outline     │                                           │ ▣ 6 Detail      │
│ ▾ Pattern     │              CANVAS                       │ ▣ 5 Band C      │
│   Family  ▾   │   2D stack | 3D | Flat/Wrapped | Assembled│ ▣ …             │
│   Folds  12 ◂▸│                                           ├──────────────────┤
│   Bands   5 ◂▸│                                           │ INSPECTOR        │
│   ▸ More…     │                         ┌──────────────┐  │ Layer 7 · Front  │
│ ▸ Layers      │                         │2D 3D ⇕explode│  │ wall 2.0 mm  ⓘ   │
│ ▸ Finish      │                         └──────────────┘  │ ⚠ thin neck (1)  │
│ [⟳ Shuffle R] │                                           │ [Fix]  [Go to]   │
│ ▫▫▫▫▫ history │                                           │                  │
├───────────────┴───────────────────────────────────────────┴──────────────────┤
│ ✓ 0  ⚠ 1 · 20 W diode · 12″ birch × 3 sheets · ~1 h 48 m · ~$14 · checking…  │ status 28 pt
└──────────────────────────────────────────────────────────────────────────────┘
```
(The glyphs are placeholders; the real UI uses Phosphor icons, §6.)

- **Left panel (300 pt):** the workspace's sections in **form-specific order** (§3.3); single column.
- **Centre:** the canvas, with a floating mini-toolbar (view mode, exploded slider, layer peek, zoom to fit).
- **Right panel (280 pt):**
  - the **form's list** (Layers / Pieces / Pocket & Inserts / Copies)
  - the **Inspector** for the selection, with an **action header** (re-roll, lock, delete) [S]
- **Status bar:** health chips (open the issue drawer) · machine · sheets · time · cost.
  - Uncalibrated estimates show **"~"**.
  - "checking…" shows while background validation runs.
- **Breakpoints (logical width from `ctx.screen_rect()`):**

  | Width | Behaviour |
  |---|---|
  | ≥ 1440 pt | full layout |
  | < 1100 pt | the right panel collapses to an icon rail (click to overlay) |
  | < 900 pt | both panels collapse to rails |

  Must be usable at **1280×720 @150% (≈ 853×480 pt)** and **1920×1080 @175%**: these are test configurations [✓ arithmetic].
- **Docking:** fixed panels in v1 (resizable, collapsible, "Reset layout"). `egui_tiles` only if users ask [S][D].

### 3.3 Form-specific sections (each form contract in PLAN §5.0 declares these)
| Form | Left sections (Design) | Right list | Canvas modes |
|---|---|---|---|
| **Shadow box / layered** | Form & construction · Outline · Pattern · Layers · Finish | Layers | 2D stack · 3D · exploded |
| **Ornament / single layer** | Form · Outline & hang loop · Pattern · Text (M2p) | Copies | 2D · sheet nest |
| **Lamp shade** | Shade (cylinder / cone / prism, dimensions, socket) · Pattern · Flexure zones · Rings · Finish | Panels & rings | **Flat / Wrapped** (default Wrapped) · **Shadow projection** |
| **Inlay** | Outline · Pattern · **Species & fit** (two stock profiles, clearance from the coupon, mirrored-insert note) · Finish | **Pocket board / Inserts** | **Assembled / Cut parts** |
| **Tile set** | Tile source (Penrose / hat / Truchet …) · Count & spares · Markings · Tray | **Pieces** (shape, count, spares) | Set · Sheets (NFP progress) |
| **Personalised** | **Source** first: **audio** (waveform + trim handles), **star map** (date, time, IANA zone picker, lat/long with a format hint), **text**, **CSV** (column mapper, row table with per-row validation, e.g. "Row 7: name too long") · then pattern / rim / finish | Copies (with a "Copy 3/16" stepper) | 2D · 3D |

- **Construction changes the design** (glued vs spaced changes the rules; backlit removes the backer). So it is chosen in the **New-piece flow**, editable in **Design → Form & construction**, and detailed (spacers, frame, LEDs, printed parts) in **Build** [D].

## 4. Key flows
1. **First run (< 60 s, every step skippable):**
   - laser, sender, air assist
   - sheet preset + measured size/thickness (with a "no calipers? use nominal" option)
   - optional printer
   - then it **opens a template on the canvas immediately**
   - **No coupon prompt here** [D]
2. **New piece:** choose a **form** → choose **construction** (where relevant) → **template gallery** (pre-rendered thumbnails, filterable) → "Use" opens Design [S][D].
3. **Explore:**
   - the primary controls
   - **Shuffle (R)**, followed by a **"Shuffled · Undo" toast**
   - **Variations (V)**: a 3×3 grid **filled progressively at low detail**, highlighting which parameters differ; click to adopt
   - **history strip** (thumbnails; star to keep; **cap 100**, starred entries saved with the project, the rest session-only)
   - per-band re-roll in the Inspector [S][D]
4. **Fix:**
   - the status chip opens the **issue drawer** (grouped by layer or piece)
   - clicking an issue zooms to it with a highlight
   - **Fix** applies the suggested change (undoable)
   - **Export blocked by a hard error** says why and links to the drawer [D]
5. **Build:**
   - construction details; sheets nested per finish group with utilisation %
   - printed parts and filament
   - live **cost** (cost of goods + optional sale price → margin) [D]
6. **Export:**
   - one dialog: sheet thumbnails in cut order, file names, adapter
   - advisory issues to **acknowledge** (remembered per issue, so only new ones ask)
   - time, filament and cost
   - **"Your cut settings are estimates. Cut the 5-minute calibration coupon first?"** appears on the **first** export for an uncalibrated machine and material [D]
7. **Long work:**
   - export validation (≈ 20 s), NFP nesting and variations show **progress, an ETA and Cancel**
   - **editing during a run** marks the results stale and restarts the job; old results stay visible, dimmed [D]
8. **Calibration:**
   - the hub lists every coupon
   - each guided page has a printable coupon and a results form, with **no-calipers paths** ("which slot fits snugly?", "which strip bent without cracking?")
   - results write back with a before/after summary [D]
9. **Safety nets:**
   - autosave every ~60 s and on idle (ENGINEERING §6.4)
   - an **unsaved-changes prompt** on close
   - **import errors** explained ("This audio file couldn't be decoded. Try MP3, M4A, WAV or OGG.", "CSV row 12 has 3 columns, expected 2") [D]

## 5. Controls and widgets
- **Numbers:**
  - `DragValue` with units (mm/in): drag to scrub, double-click to type
  - **slider + value** for bounded aesthetic parameters
  - **soft range** = slider span; **hard range** = the fabrication clamp, shown with a tooltip naming the reason ("limited by your 2.0 mm minimum wall") [D]
- **Changed-from-default:**
  - a dot beside the label, with section headers showing a dot if any child changed
  - **reset via right-click → "Reset to default"** or Ctrl+click (not a plain click on a 6 pt dot) [D]
- **Locks:** the padlock **appears on hover** and stays visible only when locked. Shuffle and Variations respect locks [D].
- **Enums:** segmented buttons for 2–4 options; a dropdown with thumbnails for families, recipes and templates.
- **Thumbnails:**
  - built-in templates use **pre-rendered PNGs shipped with the app**; user and history thumbnails render on workers and are cached by key
  - grids use **virtualised `ScrollArea::show_rows`**, so off-screen thumbnails are never built [D]
- **Pickers:** catalogue swatches (Bambu filament colours, wood species) before a free colour picker.
- **List rows:** 32 pt thumbnail, number + name, eye, solo, issue badge, drag to reorder where the recipe allows.
- **Glossary tooltips:** an ⓘ beside jargon, with one-line definitions from `GLOSSARY.md`.
- **Feedback:**
  - toasts for completions and undoable actions ("Shuffled · Undo")
  - inline progress on the triggering button
  - no modal spinners; stale previews dimmed slightly
- **Undo/redo:** the project-level command model (ENGINEERING §6.5); drags coalesce on release.
- **Command palette (Ctrl K):** fuzzy search over every action and setting, showing shortcuts [S].
- **Shortcuts:** single-key shortcuts are **ignored while a text field or DragValue has keyboard focus** (`ctx.wants_keyboard_input()`) [D].

  | Shortcut | Action |
  |---|---|
  | Ctrl Z / Ctrl Shift Z | undo / redo |
  | **R** | shuffle |
  | V | variations |
  | **Space (hold) + drag** | pan |
  | wheel | zoom |
  | 1–9 | solo layer |
  | 0 | show all |
  | **D** | 2D/3D |
  | E | exploded view |
  | F | focus mode |
  | Ctrl E | export |
  | Ctrl K | palette |
  | ? | shortcut sheet |

  **Tab is reserved for keyboard navigation** [D].

## 6. Visual design system (design tokens)
- **Tokens:** `ll-app/assets/theme/{dark,light}.ron`, loaded at start and **hot-reloaded in debug** (the `notify` crate re-applies `egui::Style`) [S].
  - One `apply_theme(ctx, &Tokens)` function.
  - Widgets never hard-code colours or sizes.
- **Dark theme (default)**, with WCAG contrast measured [✓]:

  | Token | Hex | Contrast on panel #1D1F23 | Note |
  |---|---|---|---|
  | bg.app | #16171A | — | not pure black [S] |
  | bg.panel | #1D1F23 | — | |
  | bg.raised | #25282D | — | depth via lighter surfaces, not shadows [S] |
  | bg.canvas | #111214 | — | canvas sits deeper, so the artwork pops |
  | text.primary | #E8EAED | 13.7 | |
  | text.secondary | #A6ABB3 | 7.2 | |
  | **text.hint** (placeholders, hints) | #8A9099 | 5.1 (4.6 on raised) | new |
  | text.disabled | #6B7079 | 3.3 | only for truly disabled controls |
  | **field.border** | #6B7079 | 3.3 | ≥ 3:1 for input outlines (border.subtle #2E3137 is dividers only) |
  | **accent** (selection, focus, primary) | **#3EC1D3 cyan** | 7.7 | cool, so it is distinct from wood tones and from amber |
  | warning | #E8B931 | 9.0 | amber is warnings only; always with an icon |
  | **error** | **#FF6B6F** | 6.0 (5.3 on raised) | was #F2555A, which failed on raised |
  | ok | #3FB97F | 6.7 | |
  | info | text.secondary + ⓘ icon | 7.2 | neutral, so it doesn't compete with the accent |

  - Accent and warning differ by **hue** (cyan vs amber). Their luminance contrast is only 1.17, so warnings *always* carry the ⚠ icon [✓].
- **Light theme** (its own darker semantic set, not inverted) [✓]:

  | Token | Value | Contrast on #FFFFFF / panel #F6F7F9 |
  |---|---|---|
  | bg | #FFFFFF | — |
  | panel | #F6F7F9 | — |
  | canvas | #ECEEF1 | — |
  | text | #1B1D21 | 16.9 |
  | text.secondary | #4E545C | 7.7 / 7.1 |
  | hint | #646A73 | 5.5 / 5.1 |
  | **accent** | **#0E7C8C** | 4.9 / 4.6 |
  | warning | #8A6100 | 5.5 / 5.2 |
  | error | #C62828 | 5.6 / 5.2 |
  | ok | #1E7A4C | 5.3 / 5.0 |
  | field.border | #8C929B | 3.1 / 2.9 |

  - The theme follows the OS setting by default, with a toggle in the top bar.
- **Typography:**
  - **Inter (OFL), base 14 pt**; scale **12** (caption, minimum) / **14** (body) / **16** (section) / **20** (title) / **26** (empty-state headline)
  - line heights on a 4 pt rhythm
  - egui renders without hinting or ClearType, so 13 pt reads soft; hence 14 [S][D]
  - **Tabular figures:** egui does no OpenType feature selection, so we ship an **Inter subset with `tnum` frozen in** (pyftfeatfreeze at build time) [V: confirm Inter's OFL has no Reserved Font Name issue for a modified subset]
- **Font fallback chain:** Inter → Phosphor (icons) → Noto Sans Symbols → Noto Sans CJK subset (for non-Latin customer names in personalised pieces) [D].
- **Icons:** **Phosphor** via `egui-phosphor` (regular weight; 16 pt in rows, 20 pt in toolbars) [S]. **No emoji anywhere**: egui's emoji fallback is partial and monochrome [D]. [V: egui-phosphor release for egui 0.37]
- **Spacing (4/8):**
  - 4 inside components, 8 between, 12 panel padding, 16 section gaps, 24 dialog margins
  - controls 24 pt high (28 primary)
  - radius 6 (controls) / 8 (panels)
  - 1 pt borders [S]
- **Canvas:**
  - `bg.canvas`, a faint sheet outline, an optional 10 mm grid
  - layers drawn with finish colours; where all layers share one wood, a **depth-tint luminance ramp** plus layer numbers (colour-blind safe: it steps luminance, not hue)
  - selection = cyan outline; issues = icon pins
- **Shadows in the 2D preview:** egui's `epaint::Shadow` only blurs rectangles. So the stack shadow uses **2–3 offset copies of each layer at decreasing alpha** (cheap and convincing). In 3D mode, soft shadows come from the wgpu pass. **No background blur or glass effects** (egui can't do them) [S][D].
- **Motion:**
  - `animate_bool`-style transitions of 100–150 ms for collapse, toasts and hover
  - a **Reduced motion** preference (egui doesn't read the OS setting), defaulting from Windows `SPI_GETCLIENTAREAANIMATION` where available [V]

## 7. Accessibility
- **AccessKit is on by default in eframe on native platforms.** Built-in widgets expose roles and names; **custom widgets set `WidgetInfo`** [S].
- **The canvas is exposed semantically, not as geometry:**
  - layers, bands, pieces, issues and the selection are AccessKit nodes with names ("Layer 7 Front, 1 warning")
  - **keyboard model:** Tab into the canvas → arrows cycle bands/pieces/issues → Enter opens the Inspector → Delete removes a motif → Esc returns [D]
- **Focus:** everything reachable by Tab, with a visible **cyan focus ring** [D].
- **Never colour alone:** an icon with every severity; numbers with layer colours [S].
- **UI scale:** Ctrl = / Ctrl − sets `zoom_factor` (persisted) on top of OS DPI; **minimum 12 pt text** [D].
- **Tests:** `egui_kittest` queries by AccessKit role and name on every OS; screenshot tests run on Linux only [S].

## 8. UI performance
- **Reactive repaint:**
  - egui repaints on input
  - the coordinator calls `request_repaint()` when updates arrive, and `request_repaint_after` drives animations only
  - idle CPU ≈ 0
  - event-driven requests for streamed updates (tiny `request_repaint_after` delays can still cap the frame rate)
  - `repaint_causes` in debug to catch accidental continuous repaints [S]
- **Nothing heavy per frame:**
  - canvas meshes as `Shape::Mesh(Arc<Mesh>)`, switching to a wgpu paint callback with persistent buffers above ~100k vertices (ENGINEERING §7.2)
  - thumbnails are cached textures
  - static text layouts are cached
  - the shadow look uses cached geometry copies, not live tessellated shapes [S]
- **Budget:** UI work < 4 ms per frame; puffin scopes around panels; investigate anything over 1–2 ms [S].
- **3D:** rendered offscreen, shown as one native texture (PLAN §9.1).

## 9. Content and copy
- **Voice:** friendly, short and specific. What happened, why, what to do.
  - ✗ "Min-width violation A_k"
  - ✓ "The bridge under the left petal is 1.4 mm after cutting; your material needs 2.0 mm. [Thicken] [Remove petal]"
- **Hobbyist tone:** encourage, don't scold ("Almost there: 1 thing to check before cutting").
- **Units:** the user's unit everywhere; 1 decimal for mm, 2 for inches, 0 for counts; "~" on uncalibrated estimates.
- **Empty states:** one headline + one primary action ("Start from a template"); no illustrations.
- **Names:** trademark-safe ("isohedral tessellation", "region fills"); presets credit their traditions (PLAN §14).

## 10. Implementation notes (egui)
- **Structure:**
  - `ll-app/src/ui/` has one module per panel (`top_bar`, `home`, `design_panel`, `form_sections/{shadow_box,lamp_shade,inlay,tile_set,personalised,ornament}`, `right_list`, `inspector`, `canvas/`, `status_bar`, `issue_drawer`, `export_dialog`, `calibration`, `palette`)
  - plus `ui/widgets/` (`param_row`, `lockable_drag_value`, `thumb_grid`, `issue_chip`, `list_row`, `glossary_tip`)
  - plus `ui/theme.rs`
- **Pattern:**
  - panels read an immutable **`ViewModel`** snapshot and return **`Vec<Command>`**; they never mutate the project
  - the coordinator applies commands (undo, scheduling)
  - this makes the UI testable with `egui_kittest` and keeps the model egui-free [S][D]
- **Form sections come from the form contract:** each form registers its section list and right-list provider, so new forms don't touch the shell [D].
- **Persistence:** eframe persistence stores layout and preferences only; the project file holds the design.
- **Node graph:** only for the M3b SDF graph (`egui-snarl`) [S].

## Sources
- [xTool — XCS vs LightBurn](https://www.xtool.com/blogs/buyer-guide/xtool-creative-space-vs-lightburn)
- [LightBurn forum — 2.1 UI encroachment](https://forum.lightburnsoftware.com/t/2-1-00-ui-encroachment-on-viewport/189891)
- [LightBurn forum — font size and tabs](https://forum.lightburnsoftware.com/t/a-few-minor-complaints-font-size-and-option-tabs/33690)
- [Trustpilot — LightBurn](https://uk.trustpilot.com/review/lightburnsoftware.com?page=2)
- [craftetch — XCS vs LightBurn](https://craftetch.com/?p=3574)
- [MakeUseOf — xTool M1 review](https://www.makeuseof.com/xtool-m1-review/)
- [xTool community thread](https://projects.xtool.com/discussion/1946)
- [Figma — UI3 approach](https://www.figma.com/blog/our-approach-to-designing-ui3/)
- [Figma — navigating UI3](https://help.figma.com/hc/articles/23954856027159)
- [Figma forum — UI3 feedback](https://forum.figma.com/share-your-feedback-26/ui3-feedback-3058/index8.html)
- [Blender — properties editor design](https://projects.blender.org/blender/blender/issues/54951)
- [Blender — HIG layouts](https://developer.blender.org/docs/features/interface/human_interface_guidelines/layouts/)
- [UX Planet — properties panel](https://uxplanet.org/how-to-design-properties-panel-4d562cc47da3)
- [re_ui](https://docs.rs/re_ui)
- [rerun_ui_kit](https://docs.rs/rerun_ui_kit/latest/rerun_ui_kit/)
- [egui_charts tokens](https://docs.rs/egui-charts/latest/egui_charts/)
- [Adobe — generative AI experiences](https://adobe.design/ideas/designing-for-generative-ai-experiences)
- [HistoryPalette](https://arxiv.org/html/2501.04163v2)
- [CMU thesis — parameterized design](https://csd.cmu.edu/sites/default/files/phd-thesis/CMU-CS-20-104.pdf)
- [Blueprint](https://blueprint.page/)
- [Parametric VR interfaces](https://www.researchgate.net/publication/385107006_Hey_Building_Novel_Interfaces_for_Parametric_Design_Manipulations_in_Virtual_Reality)
- [Laws of UX (UK DfE)](https://accessibility.education.gov.uk/profession-guidance/interaction-design/laws-of-ux)
- [LogRocket — Hick's law](https://blog.logrocket.com/ux-design/using-hicks-law-help-users-make-decisions)
- [UX Mag — cognitive load vs discoverability](https://uxmag.com/articles/balancing-cognitive-load-and-discoverability)
- [Jakob Nielsen — cognitive load](https://jakobnielsenphd.substack.com/p/cognitive-load)
- [Apple HIG — dark mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode.md)
- [Toptal — dark UI](https://www.toptal.com/designers/ui/dark-ui-design)
- [LogRocket — dark mode](https://blog.logrocket.com/ux-design/dark-mode-ui-design-best-practices-and-examples/)
- [Zight — dark mode](https://zight.com/blog/dark-mode-best-practices/)
- [designsystems.com — grids](https://www.designsystems.com/space-grids-and-layouts/)
- [spec.fm — 8-pt grid](https://spec.fm/specifics/8-pt-grid)
- [Atlassian — spacing](https://atlassian.design/foundations/spacing)
- [Material — metrics](https://m1.material.io:443/layout/metrics-keylines.html)
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui — request_repaint_after discussion](https://github.com/emilk/egui/discussions/4501)
- [egui performance](https://app.studyraid.com/en/read/105424/4737053/performance-considerations-and-optimization)
- [egui_tiles](https://github.com/rerun-io/egui_tiles)
- [egui Undoer](https://doc.servo.org/egui/util/undoer/struct.Undoer.html)
