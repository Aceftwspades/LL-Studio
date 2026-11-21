# LL Studio — UI & UX Design Spec

Status: **v3, 2026-11-21, revised after review round 15**: a UX heuristic evaluation with walkthroughs, and an egui 0.37 prototype where the theme, fonts, shortcuts, accessibility, toasts and thumbnails ran in egui_kittest. **Top-priority reference for all UI work.**
Companions: `ENGINEERING.md` (rules, performance budgets), `ARCHITECTURE.md` (ViewModel, Intents/Edits, threads).
All sizes are **egui points**.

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
| **Vector and laser tools** | Hold Space to pan [D] |

## 2. Principles
1. **Canvas first**, with docked single-column panels and **Focus mode (F)**.
2. **Never a blank canvas**: samples on Home; New piece starts from templates.
3. **Progressive disclosure**: 3–6 key controls per section, "More", Advanced.
4. **Explore safely**: undo everything; Shuffle and Variations never lose work; locks.
5. **Always-live preview**: background checking; no blocking modals.
6. **Problems are guidance**: on canvas, one-sentence why, **named fixes** ("Thicken bridge", "Remove petal"), never a generic "Fix". Hovering a fix previews its effect.
7. **Discoverable first, fast later**: labelled buttons show their shortcuts; **Ctrl K** palette.
8. **Calm and consistent**: one accent, one icon set, one spacing scale.
9. **Speak maker**: plain words; glossary tooltips; no "DFM", "adapter", "NFP" or "sender" in the UI.
10. **Hide what isn't built**: no "coming soon" teasers. Each form or feature declares a `since` milestone, and the shell reads it (§3.4).
11. **The job doesn't end at the SVG**: the app guides you through LightBurn and the bench ("Cut it" panel, §4.6).

## 3. Information architecture
### 3.1 Screens and naming
| Screen | Contents |
|---|---|
| **Home** | New piece · Open… · **Recent** · **Samples** (7-layer mandala, inlay coaster, ornament; hideable) · **Your setup** (machine, laser software, sheet, [Edit]) · **Calibration** status ([Open hub]) · Help · Profiles · Preferences |
| **Project window** | workspaces **Design · Make · Export** (top-bar tabs) |
| **Calibration hub** | coupons (cut, inlay fit ladder, bend, print fit, diffuser) with status per material and the values each set |
| **Profiles** · **Preferences** · **Help** | (§9) |

**Naming pass (round 15, one name per concept):**

| Use | Instead of |
|---|---|
| Make | Build |
| Laser software | sender / adapter |
| Assembly: Glued / Spaced / Backlit (each with a thumbnail and a one-line trade-off) | construction |
| Bend zones | flexure zones |
| Top & bottom rings | rings |
| Paint & stain | finish |
| thin bridge | neck (in copy) |
| Penrose kite & dart / Penrose rhombs | P2 / P3 |
| "Arranging pieces… 62%" | NFP progress |
| Notes to check | acknowledgements |

### 3.2 Project window (≥ 1440 pt)
```
┌ ◉ Lotus Mandala ▾   [Design] Make  Export            ↶ ↷  Ctrl K  ◐  ⚙ ───────────────┐
│ DESIGN          │                                              │ LAYERS            7   │
│ ▸ Form & assembly│                                             │ ▣ 7 Front      ⚠ 1   │
│ ▸ Outline       │                                              │ ▣ 6 Detail           │
│ ▾ Pattern       │                  CANVAS                      │ ▣ …                  │
│   Source  Generated ▾  (Sound wave · Star map · Text from M2p)   ├──────────────────────┤
│   Family  ▾     │                                              │ INSPECTOR             │
│   Folds  12 ◂▸  │                            ┌──────────────┐  │ Layer 7 · Front      │
│   ▸ More…       │                            │2D  ⇕ explode │  │ wall 2.0 mm ⓘ        │
│ ▸ Layers        │                            └──────────────┘  │ ⚠ thin bridge        │
│ ▸ Paint & stain │                                              │ [Thicken bridge][Go] │
│ [⟳ Shuffle  R]  ▫▫▫▫▫ history                                  │                      │
├─────────────────┴──────────────────────────────────────────────┴──────────────────────┤
│ ✕ 0 · ⚠ 1 · 20 W diode ▾ · 12″ birch ▾ · 3 sheets · ~1 h 48 m · checking…              │
└────────────────────────────────────────────────────────────────────────────────────────┘
```
(The glyphs are placeholders for Phosphor icons.)

- **Status bar:** `✕ errors · ⚠ notes`.
  - "~" values have the tooltip "Estimate: calibrate to firm up".
  - Cost/margin is **hidden by default** (Preference: "Show cost & margin").
  - The **machine and sheet chips open a Job setup popover**: machine; stock per layer group with **calibration state** ("Birch ✓ 3 Nov · Walnut ○ [Calibrate]"); laser software.
- **Breakpoints:** logical width from `ctx.content_rect()` (egui 0.37; `screen_rect` is gone [✓]).

  | Width | Behaviour |
  |---|---|
  | < 1100 pt | the right panel becomes an icon rail |
  | < 900 pt | both panels become rails |

  Test configurations: **1280×720 @150%** and **1920×1080 @175%**.
- **Docking:** fixed, resizable, collapsible panels with "Reset layout".

### 3.3 Form-specific sections
**Personalised is a pattern source, not a form** (round 15): *Pattern → Source: Generated / Sound wave / Star map / Text*, available in every form (M2p).

| Form | Design sections | Right list | Canvas modes |
|---|---|---|---|
| **Shadow box** | Form & assembly · Outline · Pattern · Layers · Paint & stain | Layers | 2D stack · exploded · (3D from M2c) |
| **Ornament** | Form · Outline & hang loop · Pattern · Text | Copies | 2D · sheet layout |
| **Lamp shade** | **Shape** (cylinder / cone / prism with a **labelled dimension diagram**: top Ø, bottom Ø, height) · **Light** (LED bulb E26/E27 by locale, puck, strip; "LED only for wood shades") · Pattern · **Bend zones** (inline "uses estimate · [Cut bend test 8 min]") · Top & bottom rings · Paint & stain | Panels & rings | **Flat** (default in M2f) · **simple 2D wrap preview** (CPU projection, M2f) · Wrapped 3D + **Shadow** (M2c) |
| **Inlay** | Outline · Pattern · **Woods & fit** (two stocks with inline **"+ Add wood"**; clearance with inline "estimated 0.10 mm · [Cut fit ladder 6 min]") · Paint & stain | Pocket board / Inserts | **Assembled / Cut parts**; inserts show a **"MIRRORED, flip after cut"** badge on their thumbnails |
| **Tile set** | Tiles (Penrose kite & dart / rhombs / hat / Truchet …) · Count & spares ("spares count toward tray size") · Markings · **Tray** (in Design, next to the count) | Pieces (shape, count, spares) | Set · Sheets ("Arranging pieces… 62%") |

- **Assembly** is chosen in New piece and editable in Form & assembly; its details (spacers, frame, LEDs, printed parts) live in **Make**.
- **Changing machine or stock mid-project** re-runs the checks and shows a summary toast ("Kerf changed: 3 notes resolved, 1 new"); it never silently alters the geometry.

### 3.4 Per-milestone UI scope
| Milestone | Forms | Canvas modes | Workspaces / extras |
|---|---|---|---|
| M2a | Shadow box (glued, spaced), Ornament | 2D stack, exploded (2D offset), sheet layout | Make: spacers, jig, layout · Export: LightBurn, K40 Whisperer · Calibration: cut coupon · Home, recovery, palette |
| M2b | — | + backlit through-light | + Islamic, Voronoi, Truchet · Make: frame, cost, offcuts · Export: XCS, LaserGRBL, Glowforge · Assembly: Backlit |
| M2f | + Inlay, Lamp shade, Tile set | Flat + simple 2D wrap | + inlay fit and bend coupons |
| M2p | — | — | Pattern source: Sound wave, Star map, Text; CSV batch |
| M2c | — | + 3D, Wrapped 3D, Shadow, PNG mock-up | + D shortcut |
| M4 | — | — | Make: Printed parts · Export: Bambu 3MF · Calibration: print fit |
| M5 | — | — | Make: Lights · Export: WLED |

## 4. Key flows
1. **First run** (one question per screen, each with a **"Why we ask"** line, every step skippable):
   - Laser ("20 W diode"), Laser software ("LightBurn")
   - Air assist
   - **Laser mode `$32=1`?** ("Without it, lace over-burns at corners. [How to check]")
   - Sheet (preset + measured size; "no calipers? use nominal")
   - Printer (optional)
   - → opens the **"Sample: 7-layer spaced mandala — edit me"** on the canvas
2. **New piece** (one dialog, breadcrumb *1 Form › 2 Assembly › 3 Start from*):
   - only shipped forms are shown
   - Assembly options each have a thumbnail and a trade-off ("Spaced: depth & shadows · needs spacers, cut for you")
   - **template cards** show name · ~time · sheets · "fits 12″ ✓"
   - [Blank recipe] / [Use ▸]
3. **Explore:**
   - primary controls
   - **Shuffle (R)** with a **"Shuffled · Undo"** toast
   - **Variations (V)**: a 3×3 grid filled progressively at low detail, highlighting which parameters differ
   - history strip (cap 100; starred entries saved)
   - per-band re-roll; locks on hover
4. **Fix:**
   - the `⚠` chip opens the issue drawer
   - clicking an issue zooms to it
   - the named fix shows a **hover preview**, then applies (undoable)
   - a blocked export explains why and links to the drawer
5. **Make:** assembly details, sheets per finish group with utilisation, printed parts (M4), lights (M5), cost (opt-in).
6. **Export** (grouped outputs, each group shown only when relevant):

```
┌ Export · Coaster ──────────────────────────────────────────────────────────┐
│ ⚠ Walnut isn't calibrated: estimates may be off.  [Cut fit test] [Skip ✓ remember] │
│ ⚠ 1 note to check: thin bridge on sheet 2 (ok to cut?)   [OK] [Go to]       │
│ LASER → LightBurn ▾                                                         │
│   1 ▢ Birch 3 mm · pocket board · ~14 m                                     │
│   2 ▢ Walnut 3 mm · inserts · MIRRORED, flip after cut · ~9 m               │
│   Files: coaster_1_birch.svg, coaster_2_walnut.svg   Folder: … [▾]          │
│ ☑ Assembly & glue-up sheet (PDF)   ☐ Mock-up PNG (M2c)                      │
│ ☐ 3D printer: Bambu 3MF (M4, if printed parts)   ☐ Lights: WLED (M5, if LEDs) │
│ Total ~23 m · 2 sheets                                                      │
├─────────────────────────────────────────────────────────────────────────────┤
│ CUT IT                                                                      │
│ 1 In LightBurn, load template "LL 20 W diode" (once)       [Show file]      │
│ 2 Load birch → open file 1 → Start                                          │
│ 3 Load walnut → open file 2 → flip inserts face-down to fit                 │
│                                  [Cancel]  [Export & open folder]           │
└─────────────────────────────────────────────────────────────────────────────┘
```

   - The coupon detour **returns to Export** with the new values applied and a diff ("kerf 0.20 → 0.17; 2 notes resolved"). **"Skip, cut anyway"** is one click and remembered.
   - An optional **"Open in LightBurn"** button uses the path from Preferences; the assembly PDF opens automatically.
7. **Long work** (export checks, arranging pieces, variations): progress, ETA, Cancel. Editing during a run marks the results stale and restarts the job.
8. **Calibration:** hub → guided coupon → results form with **no-calipers paths** → write-back with a before/after summary.
9. **Recovery and safety:**
   - **On launch after a crash, a Recovery dialog** lists each project: **Restore / Open last save / Discard**
   - discarded snapshots move to a Recovery folder (kept 7 days)
   - the title bar shows **"Restored from autosave 14:02"** until the next save
   - an unsaved-changes prompt on close
10. **Getting files in:** drag and drop onto the window (`raw.dropped_files`: `Vec<Arc<dyn DroppedFile>>` in 0.37 [✓]) with a hover overlay ("Drop audio to make a sound wave"), routed by extension:

    | Extension | Goes to |
    |---|---|
    | `.svg` | silhouette |
    | `.m4a .mp3 .wav .ogg .opus` | Sound wave |
    | `.csv` | batch |
    | `.llproj` | open |

    - Phone hint: "iPhone: Share → Save to Files / AirDrop".
    - File dialogs use `rfd` off the UI thread.

## 5. Controls and widgets
- **Numbers:**
  - `DragValue` with units; a slider for bounded aesthetic parameters
  - hard clamps show a tooltip with the reason
  - **number locale** (decimal comma) per Preferences
- **Changed-from-default dot**: right-click → Reset, or Ctrl+click.
- **Locks**: shown on hover, visible when locked.
- **Thumbnails:**
  - built-in templates are pre-rendered PNGs
  - user and history thumbnails render on workers
  - grids use **`ScrollArea::show_rows`** with a constant row height and a column count computed from available width [✓]
  - `TextureHandle` cache by key, **re-rendered when `pixels_per_point` changes** (moving between monitors)
- **Toasts:**
  - **our own**, on `egui::Area`, about 150 lines
  - egui-notify hard-codes emoji glyphs and colours and has no action button [✓]
  - each toast: icon + text + optional action ("Undo"); stays 4 s, 8 s if it has an action; at most 3 stacked
- **Command palette:** our own, on **`egui::Modal`** (present in 0.37 [✓]) with `nucleo-matcher`. Restores the previous focus on close.
- **Undo/redo:** the model ring of roots (ADR-0005); drags coalesce per gesture.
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
  - Esc closes, in order: palette → modal → drawer → selection
  - focus returns to the opener after a modal
  - Tab order follows the visual order; Tab enters the canvas (§7)
- **Shortcuts:**
  - **single-key shortcuts are gated on `ctx.text_edit_focused()`**, not `egui_wants_keyboard_input()`: the latter is true for any focused widget, and Space would click a focused button [✓]
  - **Space-pan**: the canvas takes focus on pointer enter (or calls `surrender_focus` on the previously focused widget), then hold-Space + drag pans
  - modifier shortcuts go through `consume_shortcut` and work everywhere [✓]

  | Shortcut | Action |
  |---|---|
  | Ctrl Z / Ctrl Shift Z | undo / redo |
  | R | shuffle |
  | V | variations |
  | Space+drag | pan |
  | wheel | zoom |
  | 1–9 | solo layer 1–9 (beyond 9 layers, use the list or Alt+↑/↓) |
  | 0 | show all |
  | D | 2D/3D (from M2c) |
  | E | exploded view |
  | F | focus mode |
  | Ctrl E | export |
  | Ctrl K | palette |
  | ? | shortcut sheet |

  Tab is reserved for keyboard navigation.

## 6. Visual design system
- **Tokens:**
  - `assets/theme/{dark,light}.ron`
  - **hot reload in debug with `notify` 8, watching the directory** (editors save by rename) [✓]
  - `apply_theme` writes **both** dark and light styles (`all_styles_mut` / `style_mut_of(Theme)`); following the OS uses `ctx.set_theme(ThemePreference::System)` [✓]
  - It compiles against 0.37 field names [✓]:
    - `visuals.selection`
    - `widgets.{noninteractive,inactive,hovered,active,open}.{bg_fill,weak_bg_fill,bg_stroke,fg_stroke,corner_radius,expansion}`
    - `window_corner_radius` (CornerRadius), `menu_corner_radius`
    - `spacing.{item_spacing,interact_size,button_padding,window_margin}`
    - named text styles
- **Dark theme** (WCAG contrast measured on panel #1D1F23) [✓]:

  | Token | Hex | Contrast | Maps to |
  |---|---|---|---|
  | bg.app / panel / raised / canvas | #16171A / #1D1F23 / #25282D / #111214 | — | panel_fill, window_fill, faint_bg_color |
  | **field.bg** | #141518 | — | **`extreme_bg_color`** (text-field background) |
  | text.primary / secondary | #E8EAED / #A6ABB3 | 13.7 / 7.2 | fg strokes |
  | **text.hint** | #8A9099 | 5.1 | **hint text** (painted by our widgets) |
  | text.disabled | #6B7079 | 3.3 | disabled only |
  | field.border | #6B7079 | 3.3 | input outlines (≥ 3:1) |
  | **accent** | #3EC1D3 cyan | 7.7 | selection, focus ring, primary button |
  | warning | #E8B931 | 9.0 | always with ⚠ (accent vs warning differ by hue; luminance contrast 1.17) |
  | error | #FF6B6F | 6.0 / 5.3 raised | |
  | ok | #3FB97F | 6.7 | |
  | info | text.secondary + ⓘ | 7.2 | |

- **Light theme** (its own darker set) [✓]:

  | Token | Value | Contrast on white |
  |---|---|---|
  | bg / panel / canvas | #FFFFFF / #F6F7F9 / #ECEEF1 | — |
  | field.bg | #FFFFFF | — |
  | text / secondary / hint | #1B1D21 / #4E545C / #646A73 | 16.9 / 7.7 / 5.5 |
  | accent | #0E7C8C | 4.9 |
  | warning | #8A6100 | 5.5 |
  | error | #C62828 | 5.6 |
  | ok | #1E7A4C | 5.3 |
  | field.border | #8C929B | 3.1 |

- **Typography:**
  - **Inter Variable (OFL), base 14 pt**, weights chosen via the `wght` axis (variable fonts are supported in 0.37 [✓])
  - scale 12 / 14 / 16 / 20 / 26; minimum 12
  - egui 0.37 **does hint** (`font_hinting = true`) and shapes text with harfrust; 14 pt is chosen for readability at 100–125% scaling, not because hinting is missing [✓]
  - OpenType features still can't be selected, so we ship an **Inter subset with `tnum` frozen** (pyftfeatfreeze) [✓ need] [V: Inter OFL has no Reserved Font Name]
- **Fonts and fallback:** `families[Proportional] = [Inter, Phosphor]`. **Phosphor goes after Inter**, otherwise it blanks a–z [✓].
  - **Phosphor is vendored** (`Phosphor.ttf` + codepoint constants, MIT), because egui-phosphor 0.14 pins egui 0.36 [✓].
  - **CJK and other scripts** for customer names on screen use eframe's default **`system_fonts`** OS fallback [✓].
  - For **cutting** non-Latin text (M2p), the user picks an installed or bundled outline font; the app warns when glyphs are missing.
- **Icons:** Phosphor regular, 16 pt in rows, 20 pt in toolbars. **No emoji anywhere**; kittest enforces this by panicking on missing glyphs [✓].
- **Spacing:** 4 / 8 / 12 / 16 / 24; controls 24 pt high (28 primary); radius 6/8; 1 pt borders.
- **Canvas:**
  - `bg.canvas`, sheet outline, optional grid
  - layers in finish colours, or a **depth-tint luminance ramp** plus numbers when they share one wood
  - a **layer-colour legend** linking to the LightBurn colour meanings (00 engrave · 01 score · 02 cut · 03 release)
  - selection = cyan outline; issues = icon pins
  - **2D stack shadows** = 2–3 offset copies at decreasing alpha (`epaint::Shadow` is rectangles only); no blur or glass
- **Motion:** 100–150 ms `animate_bool`; a **Reduced motion** preference, defaulting from Windows `SPI_GETCLIENTAREAANIMATION` (windows crate) [V].

## 7. Accessibility
- AccessKit is on by default in eframe. Custom widgets set `widget_info` (`WidgetType` is now `accesskit::Role` [✓]).
- **Canvas children:** a made-up id with `accesskit_node_builder` attaches to the window root. The working pattern [✓ tree ListItem → container → Canvas]:

  ```rust
  ui.scope_builder(UiBuilder::new().accessibility_parent(canvas_resp.id), |ui| {
      let r = ui.interact(item_rect, item_id, Sense::click());
      r.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, "Layer 7 Front, 1 note"));
  });
  ```

  - Layers, bands, pieces and issues become focusable.
  - **Keyboard model:** Tab into the canvas → arrows cycle items → Enter opens the Inspector → Delete removes a motif → Esc leaves.
- **Never colour alone** (icons + numbers); a custom **cyan focus ring**; `zoom_factor` UI scale (Ctrl = / Ctrl −); minimum 12 pt text.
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
  - Home samples
  - dismissible first-run **coach marks** (Shuffle, notes chip, Export)
  - **Help menu**: Docs, Glossary, **"Your first cut" guide**, shortcuts, "Report a problem" (`--diag` bundle)
- **Preferences:**
  - Units, **number locale**, currency; theme, UI scale, reduced motion
  - Default machine and sheet; project folder; export folder and **filename pattern**
  - **LightBurn and Bambu Studio paths**
  - "Show advanced controls", "Show cost & margin", tips on/off
  - Autosave interval, **recovery retention** (7 days)
  - Renderer fallback (auto / OpenGL)
- **Empty and error states** (each with a headline + one action):

  | State | Copy / action |
  |---|---|
  | no recent projects | "Start from a sample" |
  | no profiles | → first-run setup |
  | audio decode failed | "Try MP3, M4A, WAV or OGG" |
  | audio too short or silent | |
  | CSV errors | per row, with line numbers |
  | GPU unavailable for 3D | "3D preview needs a newer graphics driver; 2D still works" |
  | sheets don't fit | "needs 4 sheets, you have 3" → [Add sheet] |
  | piece larger than bed | → [Resize to fit] |
  | long job cancelled | |
  | project from a newer version | opens read-only |
  | geometry changed after an engine update | (ADR-0006) |

## 10. Implementation notes (egui 0.37)
- **Structure:**
  - `ll-app/src/ui/`: `home`, `recovery`, `new_piece`, `top_bar`, `design/{form_sections…}`, `make`, `export`, `right_list`, `inspector`, `canvas/{mod,a11y,overlays}`, `status_bar`, `job_setup`, `issue_drawer`, `calibration`, `palette`, `toasts`, `dropzone`
  - plus `widgets/` (param_row, lockable_drag_value, thumb_grid, issue_chip, list_row, glossary_tip, focus_ring)
  - plus `theme.rs`, `fonts.rs`
- **Pattern:**
  - panels read the immutable **ViewModel** (ARCHITECTURE §12) and return **`Vec<Edit>` / `Vec<Intent>`**
  - the coordinator applies them; the UI never mutates the model
- **Form registry:** each form registers `since`, its section list, its right-list provider and its canvas modes. New forms don't touch the shell.
- **API notes [✓]:**
  - `ctx.content_rect()`/`viewport_rect()` replace `screen_rect`
  - use `style_of(Theme)` / `all_styles_mut`
  - `egui::Modal` exists
  - `load_texture_cached` exists
  - bare `egui` has no default fonts (tests must install fonts)
- **Plots:** `egui_plot` 0.38 for the waveform trim view and the cost breakdown, themed from tokens.
- **Persistence:** eframe persistence for layout and preferences only.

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
- [egui — accessibility](https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md)
- [egui — request_repaint_after discussion](https://github.com/emilk/egui/discussions/4501)
- [egui_tiles](https://github.com/rerun-io/egui_tiles)
