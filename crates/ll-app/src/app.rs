//! The project window (UI_DESIGN §3.2), first cut: top bar, Design panel,
//! Layers list, canvas (2D stack), status bar with export.
//!
//! Panels read the latest committed document and evaluation and **emit
//! messages**; the coordinator applies them. The UI never mutates the model.

use crate::engine::Engine;
use crate::io;
use eframe::egui;
use egui::{Color32, Pos2, Stroke, Vec2};
use ll_engine::coordinator::{Msg, Update};
use ll_engine::document::GestureId;
use ll_engine::export::{NestedSheet, PartKind};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, ProfilesIn};
use ll_export::builtins::Builtins;
use ll_gen::recipe::Wood;
use ll_gen::style::Style;
use ll_io::exports::Export;
use ll_io::recovery::{Held, Recoverable, Recovery};
use ll_model::edit::Edit;
use ll_model::ids::{LayerId, ModelRev};
use ll_model::issue::Severity;
use ll_model::profiles::LaserSoftware;
use ll_model::project::{
    Document, History, JobSetup, LayerRole, Outline, ParamKey, ParamValue, Project,
};
use ll_model::recipe::Recipe;
use ll_model::units::Um;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Wood shades for the 2D stack, back (darkest) to front.
const SHADES: [Color32; 9] = [
    Color32::from_rgb(0x3b, 0x23, 0x14),
    Color32::from_rgb(0x52, 0x33, 0x1d),
    Color32::from_rgb(0x6a, 0x44, 0x27),
    Color32::from_rgb(0x82, 0x56, 0x33),
    Color32::from_rgb(0x99, 0x68, 0x40),
    Color32::from_rgb(0xb0, 0x7c, 0x50),
    Color32::from_rgb(0xc5, 0x92, 0x63),
    Color32::from_rgb(0xd9, 0xaa, 0x79),
    Color32::from_rgb(0xe8, 0xc1, 0x93),
];
/// The selection's accent (the selected layer in the views).
const SELECTED: Color32 = Color32::from_rgb(0x3a, 0x7b, 0xd5);
/// 12″ × 12″ stock, µm.
const STOCK: (i32, i32) = (304_800, 304_800);
/// Stock thickness until Job setup lands, µm.
const THICKNESS: i32 = 3_000;

mod document;
mod first_run;
mod home;
mod import;
mod inlay;
mod lamp;
mod layers;
mod map;
mod new_piece;
mod palette;
mod piece;
mod prefs;
mod sign;
mod soundwave;
mod starmap;
mod subject;
mod tiles;
mod view3d;

/// How the canvas shows the piece (UI_DESIGN §3.4: 2D stack, exploded,
/// sheet layout).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    /// The layers stacked, as seen from the front.
    Stack,
    /// Every layer side by side.
    Exploded,
    /// The sheets as they will be cut.
    Sheets,
    /// The cutting guide: settings and steps (UI_DESIGN §4.6).
    CutIt,
    /// The assembled piece in 3D (ll-render).
    Render3D,
}

/// The editor's workspaces (UI_DESIGN §3.1): what the left panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workspace {
    /// The piece, its wood.
    Design,
    /// What's added to build it: frame, holding, lights, printed parts.
    Make,
    /// The files: where, which, and the export itself.
    Export,
}

/// Which screen the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    /// Home (UI_DESIGN §3.5).
    Home,
    /// The open piece.
    Editor,
}

/// `layers` layers of `style`, `mm` across, spaced or glued.
fn new_document(layers: u32, mm: i32, style: Style, glued: bool, wood: Wood) -> Document {
    let recipe = Recipe::new(style.id(), layers, um(mm * 1_000));
    made_document(recipe, glued, wood).unwrap_or_else(|| {
        // Only a photo's style has nothing to make without its picture.
        let gap = ll_gen::style::GAP;
        let piece = ll_gen::recipe::mandala_piece(layers, mm * 1_000, gap, wood);
        document_of(piece, style.untitled())
    })
}

/// The document `recipe` makes in `wood`, spaced or glued; `None` when the
/// recipe can't be made (a photo without its picture).
fn made_document(recipe: Recipe, glued: bool, wood: Wood) -> Option<Document> {
    let mut piece = ll_gen::style::make(&recipe, wood)?;
    if glued {
        piece.assembly = ll_model::project::Assembly::Glued;
    }
    let name = Style::from_id(&recipe.style).map_or("Untitled", Style::untitled);
    let mut doc = document_of(piece, name);
    Arc::make_mut(&mut doc.project).recipe = Some(Arc::new(recipe));
    Some(doc)
}

/// A length, µm (0 when out of range).
fn um(v: i32) -> Um {
    Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO)
}

/// A new document holding `piece`, named `name`, on the default machine.
pub(super) fn document_of(piece: ll_model::project::Piece, name: &str) -> Document {
    Document {
        project: Arc::new(Project {
            format: ll_model::format::FileKind::Project.current(),
            name: name.to_owned(),
            piece: Arc::new(piece),
            recipe: None,
            setup: Arc::new(JobSetup {
                machine: ll_export::builtins::DEFAULT_MACHINE.to_owned(),
                stock_by_layer: BTreeMap::new(),
                laser_software: LaserSoftware::LightBurn,
            }),
        }),
        acks: BTreeMap::new(),
        history: History::default(),
    }
}

/// The Make options' rules, applied whichever of Make's sections are open
/// (a closed section's controls don't run): options that need another
/// one, the printer, a spaced or glued stack, or room, are cleared without it.
fn normalise_make(
    m: &mut ll_model::project::MakeOptions,
    piece: &ll_model::project::Piece,
    thickness: i32,
    printer: bool,
) {
    let glued = piece.assembly == ll_model::project::Assembly::Glued;
    let stacked = piece.layers.len() > 1;
    if !stacked {
        return;
    }
    if !(printer && !m.backlit) {
        m.printed_frame = false;
    }
    if m.frame {
        m.printed_frame = false;
    }
    if !m.printed_frame {
        m.frame_wall_um = None;
        m.frame_chamfer_um = None;
        m.front_wash = None;
        m.front_ring = None;
        m.back_wash = None;
    }
    if m.front_ring.is_some() {
        m.front_wash = None;
    } else {
        m.ring_standoff_um = None;
    }
    if !(m.frame || m.printed_frame) {
        m.frame_back = false;
    }
    let deep = ll_engine::frame_print::frame_depth(piece, thickness)
        >= ll_print::frame::INSERT_MIN_DEPTH
        && ll_engine::export::back_fits(piece, STOCK);
    if m.printed_frame && !deep {
        m.frame_back = false;
    }
    if !(m.frame_back && printer) {
        m.printed_keyhole = false;
    }
    if glued || !printer || m.frame {
        m.combs = false;
    }
    if !m.combs {
        m.comb_ribs = false;
    }
    if !(m.backlit && printer) {
        m.printed_diffuser = false;
    }
    if !m.backlit {
        m.backlight_strip = None;
    }
    if m.backlight_strip.is_none() {
        m.backlight_distance_um = None;
        m.baffles = false;
    }
    if !(glued && m.fence && printer) {
        m.printed_jig = false;
    }
    if !(m.printed_frame && !m.led_rings.is_empty()) {
        m.ring_grooves = false;
    }
    if !(printer && ll_engine::relief::fits(piece)) {
        m.printed_layers.clear();
        m.relief = false;
    }
}

/// A layer's name by its place in the stack (0 = back).
fn place_word(i: usize, n: usize) -> &'static str {
    if n == 1 || i + 1 == n {
        "Front"
    } else if i == 0 {
        "Back"
    } else {
        "Middle"
    }
}

fn role_word(r: LayerRole) -> &'static str {
    match r {
        LayerRole::Back => "Back",
        LayerRole::Body => "Middle",
        LayerRole::Front => "Front",
    }
}

/// The app.
pub(crate) struct App {
    engine: Engine,
    profiles: Option<Builtins>,
    material: String,
    doc: Arc<Document>,
    rev: ModelRev,
    /// The open piece's file, and what's known about saving it.
    work: document::Work,
    /// The window's egui context.
    ctx: egui::Context,
    /// A system file dialog something asked for this frame.
    want: Option<document::Want>,
    /// The system file dialog that's open, and where its answer comes.
    dialog: Option<(
        document::Want,
        std::sync::mpsc::Receiver<Vec<std::path::PathBuf>>,
    )>,
    /// The window is closing: nothing is left to ask.
    quitting: bool,
    /// The window's title as last set.
    window_title: String,
    eval: Option<(ModelRev, Lod, Arc<Evaluation>)>,
    /// The through-light share of the last full evaluation (backlit
    /// pieces), with the rev it was worked out for.
    through: Option<(ModelRev, f64)>,
    /// New pieces are backlit (no back layer, a diffuser behind).
    new_backlit: bool,
    /// New pieces get the through-dots ring.
    new_dots: bool,
    /// An engrave texture on new pieces' back layer.
    new_texture: Option<ll_gen::texture::Kind>,
    /// The wgpu device and renderer (None with the OpenGL renderer).
    render_state: Option<eframe::egui_wgpu::RenderState>,
    /// The 3D view.
    view3d: view3d::View3D,
    /// The front layer is cut from this material (another wood), if set.
    front_wood: Option<String>,
    selected: usize,
    seq: u64,
    gesture: Option<GestureId>,
    next_gesture: u64,
    new_layers: u32,
    new_diameter: i32,
    new_style: Style,
    new_glued: bool,
    new_rect: bool,
    /// The SVG shape for new pieces (its path, imported at the size it was
    /// read at); `None`: round or rectangle.
    new_svg: Option<(
        String,
        ll_io::svg_import::Imported,
        Vec<ll_model::project::Region>,
    )>,
    /// Region fills for new silhouette pieces ("" family = none).
    region_fills: Vec<ll_model::recipe::Fill>,
    /// The SVG path typed in the New piece window.
    new_svg_path: String,
    /// The New piece window's photo (a PNG) for the Photo style.
    new_photo_path: String,
    /// The New piece window's photo laid out in depth planes (`ll_io::depth`).
    new_photo_depth: bool,
    /// The New piece window's photo's subject, picked in the Subject
    /// window: the photo's path and the mask (1 the subject).
    new_subject: Option<(String, Arc<ll_gen::topo::Heights>)>,
    /// The Subject window, while it's open.
    picker: Option<subject::Picker>,
    /// "From an SVG…" is chosen in the New piece window.
    new_shape_svg: bool,
    /// The offcuts offered to the export in flight.
    export_offcuts: Vec<ll_model::offcut::Offcut>,
    export_dir: String,
    message: String,
    recovery: Option<Recovery>,
    held: Option<Held>,
    last_tick: u64,
    /// When to look again for work a crash left (its lock takes a moment to
    /// go stale); 0 once done.
    rescan_at: u64,
    /// The recovered work offered so far (each is offered once a session).
    offered: Vec<String>,
    /// One was taken: the others wait on Home.
    offers_wait: bool,
    /// Crashed sessions found at startup (the recovery dialog, §4.9).
    offers: Vec<Recoverable>,
    /// The open test-cut results form, if any.
    results: Option<crate::results_form::ResultsForm>,
    screen: Screen,
    shell: io::ShellState,
    /// Stain plan preset for the assembly sheet (`tunnel`, `ombre`, `alternate`).
    finish: Option<&'static str>,
    /// The printed parts' filament as typed (Make), and what came of it.
    print_filament: Option<String>,
    print_filament_result: String,
    /// Canvas mode.
    view: View,
    /// The 2D view the D key goes back to from 3D.
    view_2d: View,
    /// Save a mock-up picture with each export (UI_DESIGN §3.4: Export's
    /// Mock-up PNG).
    mockup_on_export: bool,
    /// Copies of a one-layer piece to export (an ornament set).
    copies: usize,
    /// An order CSV for named copies (one-layer pieces); empty: none.
    names_path: String,
    /// The laser software the files are for.
    software: LaserSoftware,
    /// Also write each sheet as a LightBurn project (`.lbrn2`, seed
    /// settings).
    export_lbrn2: bool,
    /// Also write each sheet as GRBL G-code (seed settings).
    export_gcode: bool,
    /// The last export: (file, contents, time), and the total time.
    last_export: Vec<(String, String, String)>,
    last_total: String,
    /// The Preferences window.
    prefs: Prefs,
    lamp: lamp::LampState,
    tiles: tiles::TilesState,
    inlay: inlay::InlayState,
    wave: soundwave::WaveState,
    stars: starmap::StarState,
    sign: sign::SignState,
    /// The import window (bring-your-own layers).
    import: import::ImportState,
    /// The street map window.
    map: map::MapState,
    /// First-run step (0 = done or skipped).
    first_run_step: u8,
    first_run_thickness: String,
    /// The command palette (Ctrl K) and its filter text.
    palette_open: bool,
    palette: String,
    /// The New piece window is open.
    new_open: bool,
    /// Layers hidden in the views (not in the files).
    hidden: std::collections::BTreeSet<LayerId>,
    /// The one layer shown alone, if any.
    solo: Option<LayerId>,
    /// The layer whose row the mouse is over (tinted in the Stack view).
    hover_layer: Option<usize>,
    /// The left panel's workspace.
    workspace: Workspace,
    /// Scroll the Checks list into view on the next frame.
    checks_focus: bool,
    /// The 2D views' zoom (1 = fit) and pan, px.
    zoom: f32,
    pan: Vec2,
}

/// Preferences window state.
#[derive(Default)]
struct Prefs {
    open: bool,
    estimated: String,
    actual: String,
    result: String,
    /// The comb fit and diffuser thickness as typed, mm.
    comb_fit: String,
    diffuser: String,
    /// The split frame's joint clearance as typed, mm.
    frame_joint: String,
    /// The M3 insert pockets' diameter as typed, mm.
    insert_hole: String,
    printer_result: String,
    /// Filament prices as typed (None until the window first shows them).
    prices: Option<String>,
    prices_result: String,
}

/// A labelled pick of an LED strip (or none) for a wash ring, the strips
/// grouped by line.
/// A distance in mm for `value` (µm; None: `default`, shown until set),
/// within `range`.
fn mm_setting(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<i32>,
    (range, default): (core::ops::RangeInclusive<i32>, i32),
    hover: &str,
) {
    let (lo, hi) = (
        f64::from(*range.start()) / 1_000.0,
        f64::from(*range.end()) / 1_000.0,
    );
    ui.horizontal(|ui| {
        let l = ui.label(label).id;
        let mut set = value.is_some();
        if ui.checkbox(&mut set, "set").labelled_by(l).changed() {
            *value = set.then_some(default);
        }
        if let Some(v) = value.as_mut() {
            let mut mm = f64::from(*v) / 1_000.0;
            if ui
                .add(
                    egui::DragValue::new(&mut mm)
                        .speed(0.5)
                        .range(lo..=hi)
                        .suffix(" mm"),
                )
                .labelled_by(l)
                .on_hover_text(hover)
                .changed()
            {
                #[expect(clippy::cast_possible_truncation, reason = "within the range")]
                let um = (mm * 1_000.0).round() as i32;
                *v = um;
            }
        } else {
            ui.weak(format!("{} mm", ll_export::svg::write::mm(default)))
                .on_hover_text(hover);
        }
    });
}

fn strip_picker(
    ui: &mut egui::Ui,
    label: &str,
    ring: &mut Option<ll_model::led::Ring>,
    hover: &str,
) {
    let l = ui.label(label).id;
    let now = ring.as_ref().map(|r| match r.width_um {
        Some(w) => format!("{} mm strip", ll_export::svg::write::mm(w)),
        None => r.strip.clone(),
    });
    egui::ComboBox::from_id_salt(label)
        .selected_text(now.as_deref().unwrap_or("none"))
        .show_ui(ui, |ui| {
            if ui.selectable_label(now.is_none(), "none").clicked() {
                *ring = None;
            }
            let mut last = "";
            for st in ll_model::led::STRIPS {
                let (line, rest) = st.name.split_once(", ").unwrap_or((st.name, ""));
                if line != last {
                    ui.separator();
                    ui.strong(line);
                    last = line;
                }
                if ui
                    .selectable_label(now.as_deref() == Some(st.id), rest)
                    .on_hover_text(st.id)
                    .clicked()
                {
                    *ring = Some(ll_model::led::Ring {
                        gap: 0,
                        strip: st.id.to_owned(),
                        width_um: None,
                    });
                }
            }
        })
        .response
        .labelled_by(l)
        .on_hover_text(hover);
}

/// A printed part's print check after its line in the export summary.
fn check_words(check: Result<Option<String>, String>) -> String {
    match check {
        Ok(Some(w)) => format!(" {w}"),
        Ok(None) => String::new(),
        Err(e) => format!(" The print check failed: {e}."),
    }
}

impl App {
    /// A new window with a 5-layer, 260 mm mandala.
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        let doc = new_document(5, 260, Style::Lace, false, Wood::PLY);
        let workers = std::thread::available_parallelism()
            .map_or(2, std::num::NonZeroUsize::get)
            .saturating_sub(2);
        let engine = Engine::start(doc.clone(), ctx, workers);
        let engine_rev = engine.first_rev;
        let (profiles, message) = match io::profiles() {
            Ok(p) => (Some(p), String::new()),
            Err(e) => (None, format!("Profiles couldn't load: {e}")),
        };
        let shell = io::load_shell();
        let software = shell.laser_software();
        let mut app = Self {
            engine,
            profiles,
            material: shell
                .material
                .clone()
                .unwrap_or_else(|| "ply-3mm-20w".to_owned()),
            doc: Arc::new(doc),
            rev: engine_rev,
            work: document::Work::default(),
            ctx: ctx.clone(),
            want: None,
            dialog: None,
            quitting: false,
            window_title: String::new(),
            eval: None,
            through: None,
            new_backlit: false,
            new_dots: false,
            new_texture: None,
            render_state: None,
            view3d: view3d::View3D::default(),
            front_wood: None,
            selected: 4,
            seq: 0,
            gesture: None,
            next_gesture: 1,
            new_layers: 5,
            new_style: Style::Lace,
            new_glued: false,
            new_rect: false,
            new_svg: None,
            region_fills: Vec::new(),
            new_svg_path: String::new(),
            new_photo_path: String::new(),
            new_photo_depth: false,
            new_subject: None,
            picker: None,
            new_shape_svg: false,
            export_offcuts: Vec::new(),
            new_diameter: 260,
            export_dir: shell
                .export_dir
                .clone()
                .unwrap_or_else(io::default_export_dir),
            message,
            recovery: io::recovery_root().map(Recovery::new),
            held: None,
            last_tick: 0,
            rescan_at: 0,
            offered: Vec::new(),
            offers_wait: false,
            offers: Vec::new(),
            results: None,
            screen: Screen::Home,
            shell,
            finish: None,
            print_filament: None,
            print_filament_result: String::new(),
            view: View::Stack,
            view_2d: View::Stack,
            mockup_on_export: false,
            export_lbrn2: false,
            export_gcode: false,
            copies: 1,
            names_path: String::new(),
            software,
            last_export: Vec::new(),
            last_total: String::new(),
            prefs: Prefs::default(),
            lamp: lamp::LampState::default(),
            tiles: tiles::TilesState::default(),
            inlay: inlay::InlayState::default(),
            wave: soundwave::WaveState::default(),
            stars: starmap::StarState::default(),
            sign: sign::SignState::default(),
            import: import::ImportState::default(),
            map: map::MapState::default(),
            first_run_step: 0,
            first_run_thickness: String::new(),
            palette_open: false,
            palette: String::new(),
            new_open: false,
            hidden: std::collections::BTreeSet::new(),
            solo: None,
            hover_layer: None,
            workspace: Workspace::Design,
            checks_focus: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
        };
        let now = io::now_ms();
        if let Some(r) = &app.recovery {
            // Discarded work is kept 7 days.
            let _ignored = r.prune(now);
        }
        app.look_for_work(now);
        if let Some(p) = io::asked_for() {
            app.open_file(&p);
        }
        app.send_profiles();
        // First launch: the setup questions (never in tests: no shell file).
        if !app.shell.first_run_done && io::recovery_root().is_some() {
            app.first_run_step = 1;
        }
        app
    }

    /// The wgpu device for the 3D view (from eframe's creation context).
    pub(crate) fn with_render_state(mut self, rs: Option<eframe::egui_wgpu::RenderState>) -> Self {
        self.render_state = rs;
        self
    }

    /// Takes a fresh project id's lock for this window.
    fn claim_new(&mut self, now: u64) {
        let id = format!("p{now:x}{:x}", io::pid());
        self.claim(&id, now);
    }

    fn claim(&mut self, id: &str, now: u64) {
        if let (Some(r), Some(old)) = (&self.recovery, self.held.take()) {
            let _ignored = r.release(&old);
        }
        if let Some(r) = &self.recovery {
            match r.claim(id, io::pid(), now, &|_| false) {
                Ok(h) => self.held = Some(h),
                Err(e) => self.message = format!("Recovery is off for this window: {e}"),
            }
        }
    }

    /// Every second: the engine's clock (it autosaves by it) and the lock's
    /// heartbeat.
    fn tick(&mut self) {
        let now = io::now_ms();
        if now.saturating_sub(self.last_tick) >= 1_000 {
            self.last_tick = now;
            self.engine.send(Msg::Tick { now_ms: now });
            if let (Some(r), Some(h)) = (&self.recovery, &self.held) {
                let _ignored = r.heartbeat(h, now);
            }
            if self.rescan_at != 0 && now >= self.rescan_at {
                self.look_for_work(now);
                self.rescan_at = 0;
            }
        }
        self.ctx
            .request_repaint_after(std::time::Duration::from_secs(1));
    }

    fn results_window(&mut self, ctx: &egui::Context) {
        let Some(form) = self.results.as_mut() else {
            return;
        };
        let Some(m) = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .cloned()
        else {
            self.results = None;
            return;
        };
        match form.show(ctx, &m) {
            crate::results_form::Action::None => {}
            crate::results_form::Action::Close => self.results = None,
            crate::results_form::Action::Save(p) => {
                match io::save_material(&p) {
                    Ok(path) => {
                        self.message = format!("Saved the test-cut results to {path}.");
                        let id = p.id.clone();
                        self.shell.pending_tests.retain(|(m, _)| *m != id);
                        io::save_shell(&self.shell);
                        match io::profiles() {
                            Ok(b) => self.profiles = Some(b),
                            Err(e) => self.message = format!("Profiles couldn't reload: {e}"),
                        }
                        self.send_profiles();
                    }
                    Err(e) => self.message = format!("Couldn't save the results: {e}"),
                }
                self.results = None;
            }
        }
    }

    /// The stock thickness from first run (3 mm until measured), µm.
    fn thickness(&self) -> i32 {
        self.shell.thickness_um.unwrap_or(THICKNESS)
    }

    /// What the current material asks of a new design (walls, gaps).
    /// The wood's width rule (minimum width and grain), as [`Self::wood`].
    fn grain(&self) -> ll_gen::family::Grain {
        self.profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or(ll_gen::family::Grain::PLY, |m| {
                let mut p = ProfilesIn::new(m, self.thickness());
                if let Some(f) = self.front_material() {
                    p = p.strictest(&ProfilesIn::new(&f, self.thickness()));
                }
                ll_gen::family::Grain {
                    min_width: p.min_width,
                    milli: p.grain_milli,
                    along_x: p.grain_along_x,
                }
            })
    }

    fn wood(&self) -> Wood {
        self.profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or(Wood::PLY, |m| {
                let mut p = ProfilesIn::new(m, self.thickness());
                if let Some(f) = self.front_material() {
                    p = p.strictest(&ProfilesIn::new(&f, self.thickness()));
                }
                Wood::of(p.min_width, p.min_gap, p.grain_milli)
            })
    }

    /// The front layer's own material, when it's another wood.
    fn front_material(&self) -> Option<ll_model::profiles::MaterialProfile> {
        let id = self.front_wood.as_ref().filter(|f| **f != self.material)?;
        self.profiles.as_ref()?.material(id).cloned()
    }

    /// The woods for export: the front layer in its own wood, if set.
    fn woods(&self) -> ll_engine::export::Woods {
        let Some(f) = self.front_material() else {
            return ll_engine::export::Woods::default();
        };
        let n = self.doc.project.piece.layers.len();
        let mut of_layer = vec![0; n];
        if let Some(last) = of_layer.last_mut() {
            *last = 1;
        }
        let own = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map(|m| ProfilesIn::new(m, self.thickness()).kerf());
        ll_engine::export::Woods {
            of_layer,
            kerf: vec![
                own.unwrap_or(ll_engine::pipeline::Kerf::uniform(0)),
                ProfilesIn::new(&f, self.thickness()).kerf(),
            ],
        }
    }

    /// The cut-time model for the current material and laser.
    fn time_model(&self) -> (ll_export::time::CutSettings, ll_export::time::Motion) {
        let b = self.profiles.as_ref();
        let m = b.and_then(|b| b.material(&self.material));
        let motion = m
            .and_then(|m| b.and_then(|b| b.machine(&m.machine)))
            .map_or_else(
                || ll_export::time::Motion::for_controller(ll_model::profiles::Controller::Grbl),
                ll_export::time::Motion::for_machine,
            );
        (
            m.map_or(
                ll_export::time::CutSettings {
                    speed_um_s: 8_000,
                    passes: 2,
                },
                ll_export::time::CutSettings::of,
            ),
            motion,
        )
    }

    fn send_profiles(&mut self) {
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .cloned();
        match m {
            Some(m) => self.engine.send(Msg::SetProfiles({
                let mut p = ProfilesIn::new(&m, self.thickness());
                p.grain_along_x = !self.shell.grain_y;
                // A front in another wood: checked with the stricter rules.
                if let Some(f) = self.front_material() {
                    p = p.strictest(&ProfilesIn::new(&f, self.thickness()));
                }
                p
            })),
            None => self.message = format!("No material `{}`.", self.material),
        }
    }

    /// Files dropped on the window: a project opens; an .svg or a photo
    /// becomes what the open tool, or the New piece window, starts from.
    fn take_dropped(&mut self, ctx: &egui::Context) {
        let project = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(io::PROJECT))
                })
        });
        if let Some(p) = project {
            if self.work.asking.is_none() {
                self.open_file(&p);
            }
            return;
        }
        // The inlay window takes a dropped SVG as its motif.
        if self.inlay.open {
            return;
        }
        // The street map window takes a dropped .osm file.
        if self.map.open {
            let dropped: Option<String> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("osm")))
                    .map(|p| p.display().to_string())
            });
            if let Some(d) = dropped {
                self.map.path = d;
            }
            return;
        }
        // The import window takes dropped SVGs as its drawing's files.
        if self.import.open {
            let dropped: Vec<String> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
                    .map(|p| p.display().to_string())
                    .collect()
            });
            for d in dropped {
                self.import.add(&d);
            }
            return;
        }
        let photo = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| {
                    p.extension().is_some_and(|e| {
                        ["png", "jpg", "jpeg"]
                            .iter()
                            .any(|x| e.eq_ignore_ascii_case(x))
                    })
                })
        });
        if let Some(p) = photo {
            self.new_photo_path = p.display().to_string();
            self.new_style = Style::Photo;
            self.new_open = true;
            self.message = format!(
                "Photo {}: choose the size and layers, then Create.",
                self.new_photo_path
            );
            return;
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
        });
        if let Some(p) = dropped {
            self.new_svg_path = p.display().to_string();
            self.new_shape_svg = true;
            self.new_open = true;
            self.message = format!(
                "Shape from {}: choose the style and size, then Create.",
                self.new_svg_path
            );
        }
    }

    /// Reads the New piece window's SVG when "From an SVG…" is chosen (at the
    /// current size); false, with a message, if it can't be used.
    fn load_new_svg(&mut self) -> bool {
        if !self.new_shape_svg {
            self.new_svg = None;
            return true;
        }
        let path = self.new_svg_path.trim().to_owned();
        if path.is_empty() {
            self.message = "Type or drop the path of an .svg file first.".to_owned();
            return false;
        }
        let text = match io::read_text(&path) {
            Ok(t) => t,
            Err(e) => {
                self.message = e;
                return false;
            }
        };
        match ll_io::svg_import::silhouette_regions(&text, self.new_diameter * 1_000) {
            Ok((i, regions)) => {
                let mut names: Vec<String> = regions.iter().map(|(n, _)| n.clone()).collect();
                names.dedup();
                self.message = format!(
                    "Shape from {path}: {} × {} mm{}.",
                    f64::from(i.1) / 1_000.0,
                    f64::from(i.2) / 1_000.0,
                    if names.is_empty() {
                        String::new()
                    } else {
                        format!(
                            ", regions {} (give them their own pattern under Regions)",
                            names.join(", ")
                        )
                    }
                );
                // Keep the fills of regions the new file still has.
                self.region_fills.retain(|f| names.contains(&f.region));
                self.new_svg = Some((path, i, regions));
                true
            }
            Err(e) => {
                self.message = format!("{path}: {e}");
                false
            }
        }
    }

    /// The piece the New piece window describes; `None`, with a message,
    /// when its photo can't be used.
    fn new_piece(&mut self) -> Option<document::Opening> {
        // A landscape is stained atmospherically (light sky, darker toward
        // the front) unless a plan is already chosen.
        if self.new_style == Style::Landscape && self.finish.is_none() {
            self.finish = Some("ombre");
        }
        let photo = if self.new_style == Style::Photo {
            let path = self.new_photo_path.trim().to_owned();
            let photo = io::read_bytes(&path)
                .and_then(|b| ll_io::photo::brightness(&b).map_err(|e| format!("{path}: {e}")))
                .and_then(|(w, h, v)| {
                    ll_gen::topo::Heights::from_samples(w, h, v, ll_gen::photo::PHOTO_MAX)
                        .ok_or_else(|| format!("{path}: the picture is too small"))
                });
            let photo = if self.new_photo_depth {
                photo.and_then(|h| {
                    let depth = photo_depth(&path)?;
                    Ok(ll_gen::photo::with_depth(
                        &h,
                        &depth,
                        ll_gen::photo::DEPTH_DETAIL,
                    ))
                })
            } else {
                photo
            };
            // The subject picked in the Subject window, for this photo.
            let photo = match &self.new_subject {
                Some((p, mask)) if *p == path => {
                    photo.map(|h| ll_gen::photo::with_subject(&h, mask))
                }
                _ => photo,
            };
            match photo {
                Ok(h) => Some(Arc::from(h.encode())),
                Err(e) => {
                    self.message = if path.is_empty() {
                        "Type or drop the path of a .png or .jpg photo first.".to_owned()
                    } else {
                        e
                    };
                    return None;
                }
            }
        } else {
            None
        };
        let mm = self.new_diameter * 1_000;
        let recipe = Recipe {
            rect: self.new_rect,
            backlit: self.new_backlit,
            dots: self.new_dots,
            texture: self.new_texture.map(|t| t.name().to_owned()),
            shape: self.new_svg.as_ref().map(|(_, (points, w, h), regions)| {
                Arc::new(ll_model::recipe::Shape {
                    points: points.clone(),
                    w: um(*w),
                    h: um(*h),
                    regions: regions.clone(),
                    at: um(mm),
                })
            }),
            fills: self
                .region_fills
                .iter()
                .filter(|f| !f.family.is_empty())
                .cloned()
                .collect(),
            photo,
            ..Recipe::new(self.new_style.id(), self.new_layers, um(mm))
        };
        let Some(doc) = made_document(recipe, self.new_glued, self.wood()) else {
            self.message = "That picture couldn't be read.".to_owned();
            return None;
        };
        Some(document::Opening::made(doc))
    }

    fn poll(&mut self) {
        for u in self.engine.poll() {
            match u {
                Update::Committed { rev, document } => {
                    self.rev = rev;
                    self.doc = document;
                }
                Update::Evaluated {
                    rev,
                    lod,
                    evaluation,
                } => {
                    // Keep the newest (rev, lod); Full beats Coarse at equal rev.
                    let newer = self
                        .eval
                        .as_ref()
                        .is_none_or(|(r, l, _)| (rev, lod) >= (*r, *l));
                    if newer {
                        self.eval = Some((rev, lod, evaluation));
                    }
                }
                Update::ExportedSheets {
                    sheets,
                    glue_maps,
                    steps,
                    ..
                } => self.write_sheets(&sheets, glue_maps, steps),
                Update::ExportBlocked(why) => {
                    use ll_engine::export::Blocked;
                    self.message = why
                        .iter()
                        .map(|b| match b {
                            Blocked::Unacked(n) => format!(
                                "Not exported: {n} note(s) to check. Accept them under Checks (right) to cut as is."
                            ),
                            Blocked::Errors(_) => {
                                "Not exported: fix the errors listed under Checks (right).".to_owned()
                            }
                            other => other.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                Update::Save { document, .. } => self.write_project(&document),
                Update::Toast(t) => self.message = t,
                Update::SafeMode => {
                    self.message =
                        "Something keeps going wrong: save your work and restart.".to_owned();
                }
                Update::Autosave { document, .. } => self.autosave(&document),
                Update::EditAck(_) | Update::Exported { .. } => {}
            }
        }
        // Only now: another piece brings another engine, and none of these
        // updates are about it.
        self.after_saving();
    }

    /// The names in the order CSV, if one is given.
    fn names(&self) -> Option<Result<Vec<String>, String>> {
        let path = self.names_path.trim();
        if path.is_empty() {
            return None;
        }
        Some(io::read_text(path).and_then(|t| {
            let n = ll_engine::names::from_csv(&t);
            if n.is_empty() || n.len() > 200 {
                Err(format!(
                    "{path}: 1 to 200 names, one per row (got {})",
                    n.len()
                ))
            } else {
                Ok(n)
            }
        }))
    }

    /// A sheet's file name and its contents in words (shared by the export
    /// and the Cut it steps, so they always agree).
    fn sheet_name(&self, k: usize, parts: &[PartKind]) -> (String, String) {
        let layers = &self.doc.project.piece.layers;
        let n = layers.len();
        if n == 1 {
            return (
                format!("{:02}_ornaments.svg", k + 1),
                format!("{} ornament(s)", parts.len()),
            );
        }
        let what: Vec<String> = parts
            .iter()
            .filter_map(|p| match p {
                PartKind::Layer(i) => Some(format!(
                    "L{}of{n}-{}",
                    i + 1,
                    role_word(layers[*i].role).to_uppercase()
                )),
                PartKind::Spacer
                | PartKind::Fence(_)
                | PartKind::FenceSegment
                | PartKind::FrameRing
                | PartKind::FrameLip
                | PartKind::FrameBack
                | PartKind::Hanger(_)
                | PartKind::Locator(_) => None,
            })
            .collect();
        let arcs = parts
            .iter()
            .filter(|p| matches!(p, PartKind::FenceSegment | PartKind::Locator(_)))
            .count();
        let rings = parts
            .iter()
            .filter(|p| {
                matches!(
                    p,
                    PartKind::FrameRing
                        | PartKind::FrameLip
                        | PartKind::FrameBack
                        | PartKind::Hanger(_)
                )
            })
            .count();
        let what = if !what.is_empty() {
            what.join("+")
        } else if arcs > 0 {
            "fence".to_owned()
        } else if rings > 0 {
            "frame".to_owned()
        } else {
            "spacers".to_owned()
        };
        let spacers = parts.iter().filter(|p| **p == PartKind::Spacer).count();
        let fences = parts
            .iter()
            .filter(|p| matches!(p, PartKind::Fence(_)))
            .count();
        let mut contents = what.replace('+', ", ");
        if fences > 0 {
            contents.push_str(if self.doc.project.piece.make.frame {
                ", with its frame ring"
            } else {
                ", with its fence ring"
            });
        }
        if what == "frame" {
            contents = if parts.contains(&PartKind::FrameBack) {
                "the frame's back panel and hanger plates".to_owned()
            } else if parts.contains(&PartKind::Hanger(0)) {
                "the hanger plates".to_owned()
            } else if parts.contains(&PartKind::FrameLip) {
                "the frame's front lip".to_owned()
            } else {
                "a frame ring".to_owned()
            };
        }
        if arcs > 0 {
            contents = if what == "fence" {
                format!("{arcs} fence arcs")
            } else {
                format!("{contents}, {arcs} fence arcs")
            };
        }
        if spacers > 0 && contents != "spacers" {
            contents.push_str(&format!(", {spacers} spacers"));
        }
        (format!("{:02}_mandala_{what}.svg", k + 1), contents)
    }

    /// Asks the engine for the sheets: copies for a one-layer piece, the
    /// saved offcuts of this material offered to spacers and fence arcs.
    fn export_sheets(&mut self) {
        if self.newer_only("export") {
            return;
        }
        let copies = if self.doc.project.piece.layers.len() == 1 {
            match self.names() {
                Some(Ok(n)) => n.len(),
                Some(Err(e)) => {
                    self.message = e;
                    return;
                }
                None => self.copies,
            }
        } else {
            1
        };
        self.export_offcuts = io::offcuts_for(&self.material, self.thickness());
        self.engine.send(Msg::ExportSheets {
            stock: STOCK,
            copies,
            offcuts: self.export_offcuts.clone(),
            woods: self.woods(),
        });
    }

    /// Writes the sheets and everything that goes with them into the
    /// piece's own folder, clearing away what only its last export had.
    fn write_sheets(
        &mut self,
        sheets: &[NestedSheet],
        glue_maps: Vec<ll_export::assembly::GlueMap>,
        steps: Vec<String>,
    ) {
        let mut out = io::export_for(&self.export_dir, &self.title());
        let done = self.write_files(&mut out, sheets, glue_maps, steps);
        self.message = match done {
            Ok(said) => match out.finish() {
                Ok(r) => said + &io::export_words(&r),
                Err(e) => format!("{said} {e}."),
            },
            // Half an export replaces nothing it didn't get to.
            Err(e) => match out.keep_all() {
                Ok(_) => e,
                Err(also) => format!("{e} {also}."),
            },
        };
    }

    /// The files of an export; what to say about them, or what went wrong.
    fn write_files(
        &mut self,
        out: &mut Export,
        sheets: &[NestedSheet],
        glue_maps: Vec<ll_export::assembly::GlueMap>,
        steps: Vec<String>,
    ) -> Result<String, String> {
        // Named copies: each name engraved along its ornament's rim.
        let named;
        let sheets = match self.names() {
            Some(Ok(names)) if self.doc.project.piece.layers.len() == 1 => {
                let piece = &self.doc.project.piece;
                let rim = piece
                    .layers
                    .first()
                    .and_then(|l| l.bands.first())
                    .and_then(|b| b.params.get(&ParamKey("rim".to_owned())))
                    .and_then(|v| match v {
                        ParamValue::Len(u) => Some(u.get()),
                        _ => None,
                    })
                    .unwrap_or(6_000);
                let mut docs: Vec<_> = sheets.iter().map(|s| s.doc.clone()).collect();
                let r = if names.len() > 1 {
                    ll_engine::names::engrave(piece, STOCK, &names, rim, &mut docs)
                } else {
                    docs.first_mut().map_or(Ok(()), |d| {
                        ll_engine::names::engrave_one(piece, &names[0], rim, d)
                    })
                };
                r.map_err(|e| format!("Not exported: {e}"))?;
                named = sheets
                    .iter()
                    .zip(docs)
                    .map(|(s, doc)| NestedSheet { doc, ..s.clone() })
                    .collect::<Vec<_>>();
                &named[..]
            }
            Some(Err(e)) => return Err(e),
            _ => sheets,
        };
        let mut written = 0;
        let mut files = Vec::new();
        let (cut, motion) = self.time_model();
        let mut estimates = Vec::new();
        let mut kept = Vec::new();
        for (k, s) in sheets.iter().enumerate() {
            let (mut name, mut contents) = self.sheet_name(k, &s.parts);
            if s.wood > 0
                && let Some(f) = self.front_material()
            {
                let stem = name.strip_suffix(".svg").unwrap_or(&name).to_owned();
                name = format!("{stem}_{}.svg", f.id);
                contents.push_str(&format!(" (in {})", f.name));
            }
            let offcut = s.offcut.and_then(|i| self.export_offcuts.get(i)).cloned();
            if let Some(off) = &offcut {
                name = format!("{:02}_mandala_in-offcut.svg", k + 1);
                contents.push_str(&format!(
                    ", cut into the leftover of {} (put it back on the bed in the corner it was cut in)",
                    off.from
                ));
            }
            kept.push(ll_io::offcuts::Written {
                path: out.dir().join(&name).display().to_string(),
                size: (s.doc.width_um, s.doc.height_um),
                offcut,
                free: s.free.clone(),
            });
            let doc = ll_export::adapter::adapt(&s.doc, self.software);
            // LaserGRBL and XCS: one file per operation, NAME_1-score.svg ….
            let stem = name.strip_suffix(".svg").unwrap_or(&name).to_owned();
            for (suffix, d) in ll_export::adapter::files(&s.doc, self.software) {
                let file = if suffix.is_empty() {
                    name.clone()
                } else {
                    format!("{stem}_{suffix}.svg")
                };
                io::export_sheet(out, &file, &d)?;
            }
            // A LightBurn project and G-code beside the SVG, if asked.
            if self.export_lbrn2 {
                let (text, _) = ll_export::lbrn2::write(&s.doc, cut, None);
                out.write(&format!("{stem}.lbrn2"), text.as_bytes())?;
            }
            if self.export_gcode {
                let text = ll_export::gcode::write(&s.doc, cut, 1_000);
                out.write(&format!("{stem}.gcode"), text.as_bytes())?;
            }
            written += 1;
            let e = ll_export::time::estimate(&doc, cut, &motion);
            files.push(ll_export::assembly::CutFile {
                name,
                contents,
                time: e.words(),
            });
            estimates.push(e);
        }
        let total = ll_export::time::sum(&estimates).words();
        let mut steps = steps;
        let mut all = ll_export::adapter::notes(self.software);
        all.append(&mut steps);
        self.last_export = files
            .iter()
            .map(|f| (f.name.clone(), f.contents.clone(), f.time.clone()))
            .collect();
        self.last_total = total.clone();
        let mut wood_names = vec![
            self.profiles
                .as_ref()
                .and_then(|b| b.material(&self.material))
                .map_or_else(|| self.material.clone(), |m| m.name.clone()),
        ];
        if let Some(f) = self.front_material() {
            wood_names.push(f.name);
        }
        let prices =
            ll_print::estimate::parse_prices(&self.shell.filament_prices).unwrap_or_default();
        let bom = ll_engine::export::bom_priced(
            &self.doc.project.piece,
            sheets,
            STOCK,
            self.thickness(),
            &wood_names,
            &prices,
        );
        let html = self.assembly_sheet(files, glue_maps, all, total.clone(), bom);
        let sheet_msg = match out.write("00_mandala_assembly.html", html.as_bytes()) {
            Ok(_) => "; the assembly sheet is 00_mandala_assembly.html",
            Err(_) => "; the assembly sheet couldn't be written",
        };
        let mut combs_msg = self.write_combs(out);
        combs_msg.push_str(&self.write_diffuser(out));
        combs_msg.push_str(&self.write_printed(out));
        combs_msg.push_str(&self.write_ring_band(out));
        combs_msg.push_str(&self.write_keyhole(out));
        combs_msg.push_str(&self.write_jig(out));
        combs_msg.push_str(&self.write_frame(out));
        combs_msg.push_str(&self.write_light_board(out));
        combs_msg.push_str(&self.write_wled(out));
        let (used, added) = io::save_offcuts(&kept, &self.material, self.thickness());
        let offcut_msg = match (used, added) {
            (0, 0) => String::new(),
            (0, a) => format!(
                " What's left of {a} sheet(s) is saved for later spacers and fence arcs: keep the leftovers."
            ),
            (u, _) => format!(
                " {u} saved offcut(s) take the small parts, saving fresh sheets: the in-offcut files say which leftover goes back on the bed."
            ),
        };
        let picture = if self.mockup_on_export {
            format!(" {}", self.save_picture())
        } else {
            String::new()
        };
        Ok(format!(
            "Exported {written} sheet(s) to {}{sheet_msg}. Cut them in file order (front first): {total} of cutting.{combs_msg}{offcut_msg}{picture}",
            out.dir().display()
        ))
    }

    /// With edge combs on, writes `combs.3mf` and `comb.stl` beside the
    /// sheets (every slot fitted to the stock thickness) and says so, with
    /// any rim the combs can't grip.
    fn write_combs(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !piece.make.combs {
            return String::new();
        }
        let eval = self
            .eval
            .as_ref()
            .filter(|(_, lod, _)| *lod == Lod::Full)
            .map(|(_, _, e)| &**e);
        let t = vec![self.thickness(); piece.layers.len()];
        let c = match ll_engine::combs::combs(piece, eval, &t, ll_engine::combs::fit(piece)) {
            Ok(c) => c,
            Err(e) => return format!(" No combs: {e}."),
        };
        let written = ll_engine::combs::three_mf(&c)
            .and_then(|b| out.write("combs.3mf", &b))
            .and_then(|_| out.write("comb.stl", &ll_engine::combs::stl(&c)));
        let notes = c.notes.join(" ");
        match written {
            Ok(_) => format!(
                " Print the {} edge combs from combs.3mf (Bambu Studio; {}).{}{notes}",
                c.sites.len(),
                ll_engine::combs::filament_words(&c),
                if notes.is_empty() { "" } else { " " }
            ),
            Err(e) => format!(" The combs couldn't be written: {e}."),
        }
    }

    /// With a printed frame, writes `frame.3mf` and `frame.stl`.
    fn write_frame(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !piece.make.printed_frame {
            return String::new();
        }
        if !ll_engine::frame_print::frame_printed(piece) {
            return " The printed frame doesn't fit the printer's bed whole, and only round and rectangular frames are split: use the stacked-ring frame."
                .to_owned();
        }
        match ll_engine::frame_print::printed_frame(piece, STOCK, self.thickness()).and_then(
            |made| {
                for (name, bytes) in &made.files {
                    out.write(name, bytes)?;
                }
                let files = match made.plates.as_slice() {
                    [one] => one.clone(),
                    [first, .., last] => format!("{first} to {last}"),
                    [] => String::new(),
                };
                Ok((files, made.words))
            },
        ) {
            Ok((files, words)) => format!(
                " Print the frame from {files} ({words}).{}",
                check_words(ll_engine::frame_print::print_check(
                    piece,
                    STOCK,
                    self.thickness()
                ))
            ),
            Err(e) => format!(" The frame couldn't be written: {e}."),
        }
    }

    /// With printed jig corners, writes `jig.3mf` and `jig.stl`.
    /// With a light board behind a backlit piece, writes `light_board.svg`.
    fn write_light_board(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        let Some(m) = ll_engine::backlight::of(piece) else {
            return String::new();
        };
        let kerf = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or(ll_engine::pipeline::Kerf::uniform(0), |p| {
                ProfilesIn::new(p, self.thickness()).kerf()
            });
        let board = match ll_engine::backlight::board(piece, &m, kerf)
            .and_then(|doc| io::export_sheet(out, "light_board.svg", &doc))
        {
            Ok(_) => format!(
                " Cut the light board from light_board.svg: {} runs of strip, {} LEDs.",
                m.runs.len(),
                m.leds()
            ),
            Err(e) => format!(" The light board couldn't be written: {e}."),
        };
        if !piece.make.baffles {
            return board;
        }
        let (slats, height) = ll_engine::baffles::baffles(piece, &m, self.thickness());
        let baffles = ll_engine::baffles::sheets(
            &slats,
            height,
            self.thickness(),
            (m.strip.width, m.strip.height),
            STOCK,
            kerf,
        )
        .and_then(|docs| {
            for (k, d) in docs.iter().enumerate() {
                io::export_sheet(out, &format!("baffles_{}.svg", k + 1), d)?;
            }
            Ok(docs.len())
        });
        match baffles {
            Ok(n) => format!(
                "{board} Cut the pixel baffles from baffles_1.svg… ({} slats on {n} sheet(s)) and paint them black.",
                slats.len()
            ),
            Err(e) => format!("{board} The pixel baffles couldn't be written: {e}."),
        }
    }

    /// With LED rings or a light board, writes the WLED setup in `wled/`.
    fn write_wled(&self, out: &mut Export) -> String {
        let mut leds = ll_engine::wled::setup(&self.doc.project.piece, self.thickness());
        // A light board's pixels under solid wood stay dark.
        if leds.board.is_some()
            && let Some((_, _, e)) = &self.eval
            && let Some(t) = ll_engine::backlit::through_light(&self.doc.project.piece, e)
        {
            ll_engine::wled::mask_dark(&mut leds, &t.region);
        }
        let (files, notes) = ll_engine::wled::files(&leds);
        if files.is_empty() {
            return String::new();
        }
        for (name, bytes) in &files {
            if let Err(e) = out.write(name, bytes) {
                return format!(" The WLED setup couldn't be written: {e}.");
            }
        }
        let mut msg = " WLED setup in wled/ (README.txt says what to set).".to_owned();
        for n in notes {
            msg.push_str(&format!(" WLED: {n}."));
        }
        msg
    }

    fn write_jig(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !ll_engine::jig::jig_asked(piece, STOCK, self.thickness()) {
            return String::new();
        }
        match ll_engine::jig::jig_corners(piece, STOCK, self.thickness()) {
            Ok(None) => {
                " The jig corners don't fit the printer's bed: cut the corner locators.".to_owned()
            }
            Ok(Some(j)) => match ll_engine::jig::three_mf(&j).and_then(|bytes| {
                out.write("jig.3mf", &bytes)?;
                out.write("jig.stl", &ll_engine::jig::stl(&j))?;
                Ok(())
            }) {
                Ok(()) => format!(
                    " Print the jig corners from jig.3mf ({}).{}",
                    ll_engine::jig::filament_words(&j),
                    check_words(Ok(j.check.clone()))
                ),
                Err(e) => format!(" The jig corners couldn't be written: {e}."),
            },
            Err(e) => format!(" The jig corners couldn't be made: {e}."),
        }
    }

    /// With a printed keyhole insert, writes `keyhole.3mf` and `keyhole.stl`.
    fn write_keyhole(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !ll_engine::hanger::keyhole_printed(piece)
            || !ll_engine::export::back_panel(piece, STOCK, self.thickness())
        {
            return String::new();
        }
        match ll_engine::hanger::keyhole_insert().and_then(|(solid, bytes, words)| {
            out.write("keyhole.3mf", &bytes)?;
            out.write("keyhole.stl", &ll_print::stl::stl(&solid))?;
            Ok(words)
        }) {
            Ok(words) => format!(" Print the keyhole insert from keyhole.3mf ({words})."),
            Err(e) => format!(" The keyhole insert couldn't be written: {e}."),
        }
    }

    /// With a printed diffuser, writes `diffuser.3mf` and `diffuser.stl`.
    /// With a forward ring, writes its band, `ring_band.3mf` and `.stl`.
    fn write_ring_band(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if piece.make.front_ring.is_none() {
            return String::new();
        }
        if ll_engine::front_ring::strip(piece).is_none() {
            return " No forward ring: it needs a printed frame in one piece.".to_owned();
        }
        match ll_engine::front_ring::printed_band(piece).and_then(|(solid, bytes, words)| {
            out.write("ring_band.3mf", &bytes)?;
            io::write_bytes(
                &self.export_dir,
                "ring_band.stl",
                &ll_print::stl::stl(&solid),
            )?;
            Ok(words)
        }) {
            Ok(words) => format!(" Print the forward ring's band from ring_band.3mf ({words})."),
            Err(e) => format!(" The forward ring's band couldn't be written: {e}."),
        }
    }

    /// A mixed stack's printed layers and the colour relief, from the
    /// latest evaluation.
    fn write_printed(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if piece.make.printed_layers.is_empty() && !piece.make.relief {
            return String::new();
        }
        let Some((_, _, e)) = &self.eval else {
            return " The printed layers wait for the piece to finish evaluating: export again."
                .to_owned();
        };
        let mut msg = String::new();
        for pl in &piece.make.printed_layers {
            let i = usize::try_from(pl.layer).unwrap_or(0);
            let name = format!("L{}_plate.3mf", i + 1);
            match ll_engine::relief::layer_plate(piece, e, i, self.thickness()).and_then(
                |(_, bytes, words)| {
                    out.write(&name, &bytes)?;
                    Ok(words)
                },
            ) {
                Ok(words) => {
                    msg.push_str(&format!(" Print layer {} from {name} ({words}).", i + 1));
                }
                Err(e) => msg.push_str(&format!(" Layer {} couldn't be written: {e}.", i + 1)),
            }
        }
        if piece.make.relief {
            match ll_engine::relief::relief(piece, e, self.thickness()).and_then(
                |(_, bytes, words)| {
                    out.write("relief.3mf", &bytes)?;
                    Ok(words)
                },
            ) {
                Ok(words) => msg.push_str(&format!(" The colour relief is relief.3mf ({words}).")),
                Err(e) => msg.push_str(&format!(" The colour relief couldn't be written: {e}.")),
            }
        }
        msg
    }

    fn write_diffuser(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !(piece.make.backlit && piece.make.printed_diffuser) {
            return String::new();
        }
        if !ll_engine::backlit::diffuser_printed(piece) {
            return " The diffuser is too big for the printer's bed: buy it in opal acrylic."
                .to_owned();
        }
        match ll_engine::backlit::printed_diffuser(piece).and_then(|(solid, bytes, words)| {
            out.write("diffuser.3mf", &bytes)?;
            io::write_bytes(
                &self.export_dir,
                "diffuser.stl",
                &ll_print::stl::stl(&solid),
            )?;
            Ok(words)
        }) {
            Ok(words) => format!(
                " Print the diffuser from diffuser.3mf ({words}).{}",
                check_words(ll_engine::backlit::diffuser_check(piece))
            ),
            Err(e) => format!(" The diffuser couldn't be written: {e}."),
        }
    }

    fn assembly_sheet(
        &self,
        files: Vec<ll_export::assembly::CutFile>,
        glue_maps: Vec<ll_export::assembly::GlueMap>,
        steps: Vec<String>,
        total_time: String,
        bom: Vec<ll_export::bom::Line>,
    ) -> String {
        let piece = &self.doc.project.piece;
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material));
        let size = match &piece.outline {
            Outline::Circle { diameter } => format!("{} mm round", diameter.get() / 1_000),
            Outline::RoundedRect { w, h, .. } => {
                format!("{} × {} mm", w.get() / 1_000, h.get() / 1_000)
            }
            Outline::Silhouette { w, h, .. } => {
                format!("{} × {} mm shape", w.get() / 1_000, h.get() / 1_000)
            }
        };
        let gap = match piece.assembly {
            ll_model::project::Assembly::Spaced { gap } => {
                format!("spaced {} mm", gap.get() / 1_000)
            }
            ll_model::project::Assembly::Glued => "glued".to_owned(),
        };
        let n = piece.layers.len();
        ll_export::assembly::html(&ll_export::assembly::Sheet {
            title: self.title(),
            summary: format!("{size}, {n} layers, {gap}"),
            bom,
            side: ll_engine::export::side(piece, self.thickness()),
            solid_wood: m.is_some_and(|m| m.grain_factor_milli > 1_000)
                || self
                    .front_material()
                    .is_some_and(|f| f.grain_factor_milli > 1_000),
            software: ll_export::adapter::name(self.software).to_owned(),
            material: m.map_or(self.material.clone(), |m| m.name.clone()),
            calibrated: m.is_some_and(|m| {
                matches!(m.calibration, ll_model::profiles::Calibration::Tested(_))
            }),
            sensitiser: m.is_some_and(|m| m.sensitiser),
            files,
            total_time,
            layers: piece
                .layers
                .iter()
                .enumerate()
                .map(|(i, l)| ll_export::assembly::StackLayer {
                    number: u32::try_from(i + 1).unwrap_or(0),
                    role: role_word(l.role).to_owned(),
                    pattern: l
                        .bands
                        .iter()
                        .map(|b| b.family.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                })
                .collect(),
            steps,
            glue_maps,
            finish: self
                .finish
                .and_then(|f| ll_export::assembly::finish_plan(f, n))
                .unwrap_or_default(),
            settings: m.map_or_else(Vec::new, |m| {
                ll_export::assembly::layer_settings(
                    m.speed_um_s,
                    m.passes,
                    matches!(m.calibration, ll_model::profiles::Calibration::Tested(_)),
                )
            }),
            spaced: matches!(piece.assembly, ll_model::project::Assembly::Spaced { .. }),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            engine: ll_engine::fingerprint::fingerprint_hex8(),
        })
    }

    /// Switches the left panel, and the canvas with it: Export shows the
    /// sheets, and back from it, the stack.
    fn go_to(&mut self, w: Workspace) {
        let was = std::mem::replace(&mut self.workspace, w);
        if w == was {
            return;
        }
        let files = matches!(self.view, View::Sheets | View::CutIt);
        if w == Workspace::Export && !files {
            self.view = View::Sheets;
        } else if was == Workspace::Export && files {
            self.view = View::Stack;
        }
    }

    /// The piece's name (click to rename it), whether it's saved, and Save.
    fn title_row(&mut self, ui: &mut egui::Ui) {
        let title = self.title();
        let mut short: String = title.chars().take(36).collect();
        if short.len() < title.len() {
            short.push('…');
        }
        let name = egui::Button::new(egui::RichText::new(short).heading()).frame(false);
        if ui
            .add(name)
            .on_hover_text(format!("{title}\nClick to rename it"))
            .clicked()
        {
            self.ask_name();
        }
        if self.work.newer {
            ui.weak("to look at only").on_hover_text(
                "Saved by a newer LL Studio: update LL Studio to change, save or export it",
            );
            return;
        }
        let unsaved = self.unsaved();
        if ui
            .add_enabled(unsaved, egui::Button::new("Save"))
            .on_hover_text(document::save_words(ui.ctx()))
            .on_disabled_hover_text("Everything is saved")
            .clicked()
        {
            self.save();
        }
        // In a space of its own, so the buttons after it never move.
        let (state, more) = match self.work.restored {
            Some(at) => {
                let min = io::now_ms().saturating_sub(at) / 60_000;
                let when = document::age(min);
                (
                    "restored",
                    format!("Autosaved {when}, and brought back. It isn't saved yet"),
                )
            }
            None if unsaved => ("unsaved", "There are changes to save".to_owned()),
            None => ("", String::new()),
        };
        let size = egui::vec2(56.0, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(size);
                if !state.is_empty() {
                    ui.weak(state).on_hover_text(more);
                }
            },
        );
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .button("Home")
                .on_hover_text("Close this piece and go to Home")
                .clicked()
            {
                self.leave_for(document::Leave::Home);
            }
            self.project_menu(ui);
            self.title_row(ui);
            ui.separator();
            let mut w = self.workspace;
            for (to, name, hover) in [
                (Workspace::Design, "Design", "The piece and its wood"),
                (Workspace::Make, "Make", "What's added to build it: frame, holding, lights, printed parts, finish"),
                (Workspace::Export, "Export", "The files for the laser and the printer"),
            ] {
                ui.selectable_value(&mut w, to, egui::RichText::new(name).strong())
                    .on_hover_text(hover);
            }
            self.go_to(w);
            ui.separator();
            let (undo, redo) = document::undo_words(ui.ctx());
            if ui.button("Undo").on_hover_text(undo).clicked() {
                self.engine.send(Msg::Undo);
            }
            if ui.button("Redo").on_hover_text(redo).clicked() {
                self.engine.send(Msg::Redo);
            }
            if ui
                .button("Shuffle")
                .on_hover_text("New seeds for every unlocked layer's pattern: same settings, a different draw (lock a layer in Layers to keep it)")
                .clicked()
            {
                self.send_edit(Edit::Shuffle {
                    salt: io::now_ms(),
                });
            }
            ui.separator();
            ui.selectable_value(&mut self.view, View::Stack, "Stack")
                .on_hover_text("The layers stacked, seen from the front");
            ui.selectable_value(&mut self.view, View::Exploded, "Exploded")
                .on_hover_text("Every layer side by side");
            ui.selectable_value(&mut self.view, View::Render3D, "3D")
                .on_hover_text("The assembled piece in 3D: drag to turn it, scroll to zoom (D)");
            ui.selectable_value(&mut self.view, View::Sheets, "Sheets")
                .on_hover_text("The sheets as they will be cut");
            ui.selectable_value(&mut self.view, View::CutIt, "Cut it")
                .on_hover_text("The cutting guide: settings and steps");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("New piece…")
                    .on_hover_text(document::new_words(ui.ctx()))
                    .clicked()
                {
                    self.new_open = true;
                }
            });
        });
    }

    fn design_panel(&mut self, ui: &mut egui::Ui) {
        match self.workspace {
            Workspace::Design => {}
            Workspace::Make => {
                ui.heading("Make");
                self.make_section(ui);
                return;
            }
            Workspace::Export => {
                self.export_section(ui);
                return;
            }
        }
        egui::CollapsingHeader::new(egui::RichText::new("Piece").heading())
            .id_salt("piece_section")
            .default_open(true)
            .show(ui, |ui| self.piece_section(ui));
        egui::CollapsingHeader::new(egui::RichText::new("Wood").heading())
            .id_salt("wood_section")
            .default_open(true)
            .show(ui, |ui| self.wood_section(ui));
    }

    /// The wood (and a front in another wood), its calibration, and the
    /// test-cut results form.
    fn wood_section(&mut self, ui: &mut egui::Ui) {
        let material_label = ui.label("Material").id;
        let ids: Vec<(String, String)> = self
            .profiles
            .as_ref()
            .map(|b| {
                b.materials
                    .iter()
                    .map(|m| (m.id.clone(), m.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let current = ids
            .iter()
            .find(|(id, _)| *id == self.material)
            .map_or(self.material.clone(), |(_, n)| n.clone());
        let mut chosen = None;
        egui::ComboBox::from_id_salt("material")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (id, name) in &ids {
                    if ui.selectable_label(*id == self.material, name).clicked() {
                        chosen = Some(id.clone());
                    }
                }
            })
            .response
            .labelled_by(material_label);
        if let Some(id) = chosen {
            self.material = id;
            self.shell.material = Some(self.material.clone());
            io::save_shell(&self.shell);
            self.send_profiles();
        }
        if self.doc.project.piece.layers.len() > 1 {
            let front_label = ui.label("Front layer").id;
            let shown = self
                .front_material()
                .map_or_else(|| "Same wood".to_owned(), |m| m.name);
            let mut front = None;
            egui::ComboBox::from_id_salt("front_wood")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.front_material().is_none(), "Same wood")
                        .clicked()
                    {
                        front = Some(None);
                    }
                    // Woods for the same laser (their kerf and speeds).
                    let machine = self
                        .profiles
                        .as_ref()
                        .and_then(|b| b.material(&self.material))
                        .map(|m| m.machine.clone());
                    for (id, name) in &ids {
                        let same_laser = self
                            .profiles
                            .as_ref()
                            .and_then(|b| b.material(id))
                            .is_some_and(|m| Some(&m.machine) == machine.as_ref());
                        if *id != self.material
                            && same_laser
                            && ui
                                .selectable_label(self.front_wood.as_ref() == Some(id), name)
                                .clicked()
                        {
                            front = Some(Some(id.clone()));
                        }
                    }
                })
                .response
                .on_hover_text("Cut the front layer from another wood (a walnut front on ply): it gets its own sheet and kerf, and every layer is checked for the stricter wood")
                .labelled_by(front_label);
            if let Some(f) = front {
                self.front_wood = f;
                self.send_profiles();
            }
        }
        if let Some(m) = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
        {
            let state = match &m.calibration {
                ll_model::profiles::Calibration::Tested(d) => format!("Tested {d}"),
                ll_model::profiles::Calibration::Estimated => {
                    "Estimated (no test cut yet)".to_owned()
                }
            };
            ui.label(state);
        }
        self.wall_hint(ui);
        if ui
            .button("Enter test-cut results")
            .on_hover_text("After `ll-cli test-cut mini`: type in what you measured")
            .clicked()
        {
            self.results = Some(crate::results_form::ResultsForm::new(io::today()));
        }
    }

    /// When the material asks for thicker walls than the piece has (solid
    /// wood across the grain), one button thickens every layer's walls as a
    /// single undo step.
    fn wall_hint(&mut self, ui: &mut egui::Ui) {
        let want = self.wood().wall;
        let thin: Vec<(LayerId, ll_model::ids::BandId)> = self
            .doc
            .project
            .piece
            .layers
            .iter()
            .flat_map(|l| {
                l.bands
                    .iter()
                    .filter_map(move |b| match b.params.get(&ParamKey("wall".into())) {
                        Some(ParamValue::Len(w)) if w.get() < want => Some((l.id, b.id)),
                        _ => None,
                    })
            })
            .collect();
        if thin.is_empty() {
            return;
        }
        if ui
            .button(format!(
                "Thicken walls to {} mm for this wood",
                ll_export::svg::write::mm(want)
            ))
            .on_hover_text("Walls that bridge across the grain need this much on solid wood")
            .clicked()
        {
            let g = GestureId(self.next_gesture);
            self.next_gesture += 1;
            let v = ParamValue::Len(Um::new_checked(i64::from(want)).unwrap_or(Um::ZERO));
            let d = self.doc.project.piece.outline.pattern_diameter();
            let min_gap = self.wood().min_gap;
            for (layer, band) in thin {
                // A Flower of Life with thicker walls may need fewer rings
                // for its petals to open.
                let rings = self
                    .doc
                    .project
                    .piece
                    .layers
                    .iter()
                    .find(|l| l.id == layer)
                    .and_then(|l| l.bands.iter().find(|b| b.id == band))
                    .filter(|b| b.family == "flower")
                    .and_then(|b| {
                        let rim = match b.params.get(&ParamKey("rim".into())) {
                            Some(ParamValue::Len(r)) => r.get(),
                            _ => 18_000,
                        };
                        let have = match b.params.get(&ParamKey("generations".into())) {
                            Some(ParamValue::Int(g)) => *g,
                            _ => 1,
                        };
                        let fits = ll_gen::recipe::flower_generations(d, rim, want, min_gap)?;
                        (i64::from(fits) < have).then_some(fits)
                    });
                self.gesture = Some(g);
                self.send_edit(Edit::SetParam {
                    layer,
                    band,
                    key: ParamKey("wall".into()),
                    value: v.clone(),
                });
                if let Some(fits) = rings {
                    self.send_edit(Edit::SetParam {
                        layer,
                        band,
                        key: ParamKey("generations".into()),
                        value: ParamValue::Int(i64::from(fits)),
                    });
                }
            }
            self.gesture = None;
            self.engine.send(Msg::GestureEnd(g));
        }
    }

    /// Make options (UI_DESIGN §4.5): what gets added for building the piece.
    fn make_section(&mut self, ui: &mut egui::Ui) {
        let piece = &Arc::clone(&self.doc.project.piece);
        let glued = piece.assembly == ll_model::project::Assembly::Glued;
        let mut m = piece.make.clone();
        let stacked = piece.layers.len() > 1;
        // No printer: the printed parts aren't offered.
        let printer = self.shell.printer.as_deref() != Some("none");
        let mut new_gaps: Option<Vec<i32>> = None;
        if stacked {
            egui::CollapsingHeader::new("Marks and tabs")
                .default_open(true)
                .show(ui, |ui| {
                ui.checkbox(&mut m.labels, "Layer numbers")
                    .on_hover_text("Scored at the bottom of each rim, except the front (1 = back)");
                ui.checkbox(&mut m.tabs, "Micro-tabs")
                    .on_hover_text("Each layer behind the front stays in its sheet by 4 small uncut tabs until you cut it free");
                });
        }
        if stacked {
            egui::CollapsingHeader::new("Frame and hanging")
                .default_open(true)
                .show(ui, |ui| {
                ui.checkbox(&mut m.frame, "Stacked-ring frame")
                    .on_hover_text("A frame that stays on the piece: an 8 mm ring cut around every layer, plain rings to the stack's depth and a front lip, glued in a stack. Needs room for the ring on the sheet");
                if printer && !m.backlit {
                    let was = m.printed_frame;
                    ui.checkbox(&mut m.printed_frame, "Printed frame")
                        .on_hover_text("The frame printed (lip and walls) instead of cut as rings: in one piece up to 229 mm (frame.3mf), and for bigger round or rectangular pieces in pieces joined by half-laps and filament pins, packed onto as few plates as they fit. With edge combs, the combs stand in notches in its walls and the lip holds the front layer, so nothing needs glue");
                    if m.printed_frame && !was {
                        m.frame = false;
                    } else if m.frame {
                        m.printed_frame = false;
                    }
                } else {
                    m.printed_frame = false;
                }
                if m.printed_frame {
                    let mut wall = f64::from(ll_engine::frame_print::wall(piece)) / 1_000.0;
                    ui.horizontal(|ui| {
                        let l = ui.label("Frame wall").id;
                        if ui
                            .add(
                                egui::DragValue::new(&mut wall)
                                    .speed(0.5)
                                    .range(6.0..=20.0)
                                    .suffix(" mm"),
                            )
                            .labelled_by(l)
                            .on_hover_text("The printed frame's wall thickness (8 mm unless you change it): thicker is stiffer and wider round the piece")
                            .changed()
                        {
                            #[expect(clippy::cast_possible_truncation, reason = "6–20 mm")]
                            let um = (wall * 1_000.0).round() as i32;
                            m.frame_wall_um = (um != ll_print::frame::WALL).then_some(um);
                        }
                    });
                    let mut on = m.frame_chamfer_um.is_some();
                    let mut c = f64::from(m.frame_chamfer_um.unwrap_or(1_000)) / 1_000.0;
                    ui.horizontal(|ui| {
                        let mut changed = ui
                            .checkbox(&mut on, "Chamfered front edge")
                            .on_hover_text("Bevels the frame's front outer edge at 45°: it prints face down without supports, and stops the first layer's squash showing")
                            .changed();
                        if on {
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut c)
                                        .speed(0.1)
                                        .range(0.4..=3.0)
                                        .suffix(" mm"),
                                )
                                .on_hover_text("How far the bevel goes in, and up, from the edge")
                                .changed();
                        }
                        if changed {
                            #[expect(clippy::cast_possible_truncation, reason = "0.4–3 mm")]
                            let um = (c * 1_000.0).round() as i32;
                            m.frame_chamfer_um = on.then_some(um);
                        }
                    });
                } else {
                    m.frame_wall_um = None;
                    m.frame_chamfer_um = None;
                }
                if m.frame || m.printed_frame {
                    let deep = ll_engine::frame_print::frame_depth(piece, self.thickness())
                        >= ll_print::frame::INSERT_MIN_DEPTH
                        && ll_engine::export::back_fits(piece, STOCK);
                    ui.add_enabled(m.frame || deep, egui::Checkbox::new(&mut m.frame_back, "Back panel and hanger"))
                        .on_hover_text(if m.frame {
                            "A back panel glued to the frame's back ring, with a doubled keyhole hanger plate on it to hang the piece by".to_owned()
                        } else {
                            format!("A laser back panel screwed to the printed frame's back edge with M3 screws into heat-set inserts (pockets in the walls), holding the stack in without glue, with a doubled keyhole hanger plate on it to hang the piece by. Needs a stack at least {} mm deep, and the panel (the frame's outer edge) must fit the sheet", ll_export::svg::write::mm(ll_print::frame::INSERT_MIN_DEPTH))
                        });
                    if m.printed_frame && !deep {
                        m.frame_back = false;
                    }
                    if m.frame_back && printer {
                        ui.checkbox(&mut m.printed_keyhole, "Printed keyhole insert")
                            .on_hover_text("One printed PETG keyhole insert instead of the two laser hanger plates. Export writes keyhole.3mf; glue it on with epoxy or CA");
                    } else {
                        m.printed_keyhole = false;
                    }
                } else {
                    m.frame_back = false;
                    m.printed_keyhole = false;
                }
                        });
        }
        if stacked {
            egui::CollapsingHeader::new("Holding the layers")
                .default_open(true)
                .show(ui, |ui| {
                if !glued && stacked && printer {
                    let was = m.combs;
                    ui.checkbox(&mut m.combs, "Edge combs (3D printed)")
                        .on_hover_text("Four printed combs hold the layers by their rims instead of spacer discs, each slot fitted to its layer. Export writes combs.3mf for Bambu Studio. Not with the stacked-ring frame, which goes where the combs stand; with the printed frame they lock into notches in its walls");
                    if m.combs && !was {
                        m.frame = false;
                        if !m.printed_frame {
                            m.frame_back = false;
                        }
                    } else if m.frame {
                        m.combs = false;
                    }
                    if m.combs {
                        ui.checkbox(&mut m.comb_ribs, "Crush ribs in the comb slots")
                            .on_hover_text("Each slot 0.3 mm wider with a 0.3 mm rib on each wall that crushes as the layer goes in, so a sheet up to 0.3 mm thinner or thicker than its slot still holds. For ply that varies, or when you haven't measured each sheet");
                    } else {
                        m.comb_ribs = false;
                    }
                } else {
                    m.combs = false;
                }
                if glued && stacked {
                    ui.checkbox(&mut m.pins, "Registration pins")
                        .on_hover_text("2 holes for 3 mm dowel in every layer behind the front; they only fit one way round");
                    ui.checkbox(&mut m.glue_map, "Glue zones and map")
                        .on_hover_text(
                            "Engraves where the glue goes and prints a glue map on the assembly sheet",
                        );
                    ui.checkbox(&mut m.fence, "Outline fence")
                        .on_hover_text("An 8 mm ring cut around each layer behind the front: stack the rings on a board to hold the outline while gluing. A round piece too big for a whole ring on the sheet gets it in arcs, glued in courses like brickwork");
                    if m.fence && printer {
                        ui.checkbox(&mut m.printed_jig, "Printed jig corners")
                            .on_hover_text("Where the piece is too big for a whole fence ring and isn't round, print 2 corners as tall as the courses instead of cutting a pair of corner locators per layer. Export writes jig.3mf");
                    } else {
                        m.printed_jig = false;
                    }
                }
                });
        }
        if stacked || m.backlit {
            egui::CollapsingHeader::new("Lights")
                .default_open(m.backlit || !m.led_rings.is_empty())
                .show(ui, |ui| {
                if m.backlit && printer {
                    let t = ll_export::svg::write::mm(
                        self.shell
                            .diffuser_um
                            .unwrap_or(ll_print::diffuser::THICKNESS),
                    );
                    ui.checkbox(&mut m.printed_diffuser, "Printed diffuser")
                        .on_hover_text(format!("Print the diffuser in white PLA ({t} mm, solid; set in Preferences from the thickness coupon) instead of buying opal acrylic, where it fits the printer's bed. Export writes diffuser.3mf"));
                }
                if m.backlit {
                    let l = ui.label("Light board").id;
                    egui::ComboBox::from_id_salt("backlight")
                        .selected_text(m.backlight_strip.as_deref().unwrap_or("none"))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(m.backlight_strip.is_none(), "none").clicked() {
                                m.backlight_strip = None;
                            }
                            let mut last = "";
                            for st in ll_model::led::STRIPS.iter().filter(|s| s.per_metre > 0) {
                                let (line, rest) = st.name.split_once(", ").unwrap_or((st.name, ""));
                                if line != last {
                                    ui.separator();
                                    ui.strong(line);
                                    last = line;
                                }
                                if ui
                                    .selectable_label(m.backlight_strip.as_deref() == Some(st.id), rest)
                                    .on_hover_text(st.id)
                                    .clicked()
                                {
                                    m.backlight_strip = Some(st.id.to_owned());
                                }
                            }
                        })
                        .response
                        .labelled_by(l)
                        .on_hover_text("A laser-cut light board behind the diffuser, with runs of this strip clipped to the piece's shape and scored on it, one LED pitch apart, 1.5× that behind the diffuser. Export writes light_board.svg");
                    if m.backlight_strip.is_some() {
                        ui.checkbox(&mut m.baffles, "Pixel baffles")
                            .on_hover_text("An egg-crate of slats between the light board's LEDs, up to the diffuser, so each LED lights its own square: a crisp pixel look instead of an even glow. Export writes baffles_1.svg…; paint them black");
                        mm_setting(
                            ui,
                            "Board distance",
                            &mut m.backlight_distance_um,
                            (
                                ll_model::project::BACKLIGHT_DISTANCE_RANGE,
                                ll_engine::backlight::of(piece).map_or(25_000, |b| b.distance),
                            ),
                            "The light board's distance behind the diffuser: 1.5 × the LED pitch unless you set it; print-coupon --diffuser-distance shows which looks even with your strip",
                        );
                    } else {
                        m.backlight_distance_um = None;
                        m.baffles = false;
                    }
                } else {
                    m.backlight_strip = None;
                    m.backlight_distance_um = None;
                    m.baffles = false;
                }
                // The washes: a strip under the printed frame's lip, and one in a
                // bay behind the back layer.
                if m.printed_frame {
                    strip_picker(
                        ui,
                        "Front wash",
                        &mut m.front_wash,
                        "A ring of LED strip in a bay in front of the front layer, under the printed frame's lip, facing in, so its light washes across the front face. The bay is the strip's width and the LED clearance either side; the lip widens to hide a tall strip; the front layer stands off the lip on 6 pads, or on the combs' long front fingers",
                    );
                    let had_ring = m.front_ring.is_some();
                    strip_picker(
                        ui,
                        "Forward ring",
                        &mut m.front_ring,
                        "A ring of LED strip lying flat in a channel in the printed frame's walls round the front layer, its LEDs facing forward through a printed white band (ring_band.3mf) set flush in the frame's face: a glowing border round the piece. The walls widen for the channel (16 mm for a 10 mm strip, more with combs) and the frame deepens to at least the channel's floor. A frame printed in one piece only; it takes the front wash's place",
                    );
                    // Both light the front: the one just picked wins.
                    if m.front_ring.is_some() && !had_ring {
                        m.front_wash = None;
                    } else if m.front_wash.is_some() {
                        m.front_ring = None;
                    }
                    if m.front_ring.is_some() {
                        mm_setting(
                            ui,
                            "Ring standoff",
                            &mut m.ring_standoff_um,
                            (
                                ll_model::project::RING_STANDOFF_RANGE,
                                ll_engine::front_ring::standoff(piece),
                            ),
                            "How far the forward ring's LEDs sit behind its band: 10 mm unless you set it; print-coupon --diffuser-distance shows which looks even with your strip. The frame deepens with it",
                        );
                    } else {
                        m.ring_standoff_um = None;
                    }
                    strip_picker(
                        ui,
                        "Edge-lit back",
                        &mut m.back_wash,
                        "A ring of LED strip in a bay behind the back layer, on the printed frame's walls, facing in, lighting the back panel's whitened face so the glow comes back through the lace. The frame gets deeper by the bay; the combs' back fingers reach across it to the panel",
                    );
                } else {
                    m.front_wash = None;
                    m.front_ring = None;
                    m.back_wash = None;
                }
                // Each gap's depth and its LED ring, if any.
                if let ll_model::project::Assembly::Spaced { gap } = piece.assembly
                    && piece.layers.len() > 1
                {
                    ui.label("Gaps and LED rings").on_hover_text("Each gap between two layers, back to front, at its own depth, and a ring of LEDs in it if you like: a strip stuck on its edge round the inside of the frame wall or the comb spines, facing in. Picking a strip makes its gap deep enough for it (its width and 1 mm each side). Widths are nominal: measure yours");
                    if m.printed_frame && !m.led_rings.is_empty() {
                        ui.checkbox(&mut m.ring_grooves, "Ring grooves")
                            .on_hover_text("A groove round the printed frame's wall at each ring, as deep as the strip is tall and 0.3 mm wider: the strip presses in, flush with the wall, and stays put without tape. With a back panel the wall thickens so the insert pockets keep clear of the grooves");
                    } else {
                        m.ring_grooves = false;
                    }
                    let mut clear = f64::from(m.led_clearance()) / 1_000.0;
                    ui.horizontal(|ui| {
                        let l = ui.label("LED clearance").id;
                        if ui
                            .add(
                                egui::DragValue::new(&mut clear)
                                    .speed(0.1)
                                    .range(0.0..=10.0)
                                    .suffix(" mm"),
                            )
                            .labelled_by(l)
                            .on_hover_text(
                                "Room left either side of a strip in its gap (1 mm unless you change it)",
                            )
                            .changed()
                        {
                            #[expect(clippy::cast_possible_truncation, reason = "0–10 mm")]
                            let um = (clear * 1_000.0).round() as i32;
                            m.led_clearance_um = Some(um);
                        }
                    });
                    let clearance = m.led_clearance();
                    let mut gaps = piece.gap_list();
                    let mut changed = false;
                    for (k, depth) in gaps.iter_mut().enumerate() {
                        let k32 = u32::try_from(k).unwrap_or(0);
                        ui.horizontal(|ui| {
                            let row = ui.label(format!("{}–{}", k + 1, k + 2)).id;
                            let mut mm = f64::from(*depth) / 1_000.0;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut mm)
                                        .speed(0.5)
                                        .range(1.0..=100.0)
                                        .suffix(" mm"),
                                )
                                .labelled_by(row)
                                .changed()
                            {
                                #[expect(clippy::cast_possible_truncation, reason = "1–100 mm")]
                                let um = (mm * 1_000.0).round() as i32;
                                *depth = um;
                                changed = true;
                            }
                            let ring = m.led_rings.iter().find(|r| r.gap == k32).cloned();
                            let now = ring.as_ref().map(|r| match r.width_um {
                                Some(w) => format!("{} mm strip", ll_export::svg::write::mm(w)),
                                None => r.strip.clone(),
                            });
                            egui::ComboBox::from_id_salt(("led_ring", k))
                                .selected_text(now.as_deref().unwrap_or("no LEDs"))
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(now.is_none(), "no LEDs").clicked() {
                                        m.led_rings.retain(|r| r.gap != k32);
                                    }
                                    // Grouped by line: the name up to its first comma.
                                    let mut last = "";
                                    for st in ll_model::led::STRIPS {
                                        let (line, rest) =
                                            st.name.split_once(", ").unwrap_or((st.name, ""));
                                        if line != last {
                                            ui.separator();
                                            ui.strong(line);
                                            last = line;
                                        }
                                        if ui
                                            .selectable_label(now.as_deref() == Some(st.id), rest)
                                            .on_hover_text(format!("{} ({}); {}", st.name, st.id, st.note))
                                            .clicked()
                                        {
                                            m.led_rings.retain(|r| r.gap != k32);
                                            m.led_rings.push(ll_model::led::Ring {
                                                gap: k32,
                                                strip: st.id.to_owned(),
                                                width_um: None,
                                            });
                                            m.led_rings.sort_by_key(|r| r.gap);
                                            if *depth < st.gap_with(clearance) {
                                                *depth = st.gap_with(clearance);
                                                changed = true;
                                            }
                                        }
                                    }
                                    ui.separator();
                                    let custom = ring.as_ref().is_some_and(|r| r.width_um.is_some());
                                    if ui
                                        .selectable_label(custom, "Another strip, by its width")
                                        .clicked()
                                        && !custom
                                    {
                                        m.led_rings.retain(|r| r.gap != k32);
                                        m.led_rings.push(ll_model::led::Ring {
                                            gap: k32,
                                            strip: "custom".to_owned(),
                                            width_um: Some(10_000),
                                        });
                                        m.led_rings.sort_by_key(|r| r.gap);
                                        if *depth < 10_000 + 2 * clearance {
                                            *depth = 10_000 + 2 * clearance;
                                            changed = true;
                                        }
                                    }
                                })
                                .response
                                .labelled_by(row)
                                .on_hover_text(format!("LED ring in gap {}", k + 1));
                            // A strip given by its width: the width, 2–40 mm.
                            if let Some(r) = m
                                .led_rings
                                .iter_mut()
                                .find(|r| r.gap == k32 && r.width_um.is_some())
                            {
                                let mut w = f64::from(r.width_um.unwrap_or(10_000)) / 1_000.0;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut w)
                                            .speed(0.1)
                                            .range(2.0..=40.0)
                                            .suffix(" mm wide"),
                                    )
                                    .labelled_by(row)
                                    .changed()
                                {
                                    #[expect(clippy::cast_possible_truncation, reason = "2–40 mm")]
                                    let um = (w * 1_000.0).round() as i32;
                                    r.width_um = Some(um);
                                    let need = um + 2 * clearance;
                                    if *depth < need {
                                        *depth = need;
                                        changed = true;
                                    }
                                }
                            }
                            if let Some(st) = ring.as_ref().and_then(ll_model::led::Ring::strip)
                                && *depth < st.gap_with(clearance)
                            {
                                ui.label(format!(
                                    "too shallow: needs {} mm",
                                    ll_export::svg::write::mm(st.gap_with(clearance))
                                ));
                            }
                        });
                    }
                    if changed {
                        new_gaps = Some(
                            gaps.iter()
                                .map(|&g| if g == gap.get() { 0 } else { g })
                                .collect(),
                        );
                    }
                }
                let lit = !m.led_rings.is_empty()
                    || m.front_wash.is_some()
                    || m.front_ring.is_some()
                    || m.back_wash.is_some()
                    || m.backlight_strip.is_some();
                if lit {
                    let l = ui.label("WLED board").id;
                    let now = m.led_controller();
                    egui::ComboBox::from_id_salt("wled_board")
                        .selected_text(now.name)
                        .show_ui(ui, |ui| {
                            for c in ll_model::led::CONTROLLERS {
                                if ui
                                    .selectable_label(now.id == c.id, c.name)
                                    .on_hover_text(format!(
                                        "WLED 0.15: {} LED outputs, {} segments",
                                        c.outputs, c.segments
                                    ))
                                    .clicked()
                                {
                                    m.led_controller = (c.id != ll_model::led::CONTROLLERS[0].id)
                                        .then(|| c.id.to_owned());
                                }
                            }
                        })
                        .response
                        .labelled_by(l)
                        .on_hover_text("The ESP board WLED runs on: Export writes wled/ with its settings, presets, depth map and a wled-effects-studio project, checked against this board's outputs and segments");
                }
                if !(m.backlit && printer) {
                    m.printed_diffuser = false;
                }
                });
        }
        if let Some(g) = new_gaps {
            let mut list: Vec<Um> = g
                .into_iter()
                .map(|v| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO))
                .collect();
            if list.iter().all(|u| u.get() == 0) {
                list.clear();
            }
            self.send_edit(Edit::SetGaps(list));
        }
        if printer {
            egui::CollapsingHeader::new("Printed parts")
                .default_open(false)
                .show(ui, |ui| {
                if printer && (m.combs || m.printed_frame || m.printed_jig) {
                    let now = ll_engine::filament::structural(piece).name.to_string();
                    let text = self.print_filament.get_or_insert_with(|| now.clone());
                    let l = ui.label("Printed parts filament").id;
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(text)
                                .desired_width(200.0)
                                .hint_text("PLA Basic Jade White"),
                        )
                        .labelled_by(l)
                        .on_hover_text("The filament and colour the combs, printed frame and jig corners print in: Bambu PLA Basic Black, Bambu PLA Basic Jade White or Bambu PETG HF Black, or any colour in your Bambu Studio's catalogue by its name (PLA Matte Ash Gray). The BOM, estimates, steps and 3MF follow it");
                        if ui.button("Use").clicked() {
                            match io::pick_filament(text) {
                                Ok(f) => {
                                    self.print_filament_result = format!("Printing in {}.", f.name);
                                    *text = f.name.to_string();
                                    m.print_filament = (f != ll_print::printer::PLA_BASIC_BLACK)
                                        .then(|| ll_engine::filament::record(&f));
                                }
                                Err(e) => self.print_filament_result = format!("{e}."),
                            }
                        }
                    });
                    if !self.print_filament_result.is_empty() {
                        ui.label(&self.print_filament_result);
                    }
                }
                // A mixed stack: layers printed instead of cut, and the colour
                // relief (both need the printer).
                if printer && stacked && ll_engine::relief::fits(piece) {
                    ui.horizontal(|ui| {
                        ui.label("Print layers").on_hover_text("Layers printed as plates as thick as the wood, instead of cut (1 = back): they drop out of the cut files and Export writes LN_plate.3mf for each, in the structural filament (Preferences) or Jade White");
                        for i in 0..piece.layers.len() {
                            let mut on = m.printed(i).is_some();
                            if ui.toggle_value(&mut on, (i + 1).to_string()).changed() {
                                m.printed_layers
                                    .retain(|l| usize::try_from(l.layer).is_ok_and(|k| k != i));
                                if on {
                                    let f = m.print_filament.clone().unwrap_or_else(|| {
                                        ll_engine::filament::record(
                                            &ll_print::printer::PLA_BASIC_JADE_WHITE,
                                        )
                                    });
                                    m.printed_layers.push(ll_model::project::PrintedLayer {
                                        layer: u32::try_from(i).unwrap_or(0),
                                        filament: f,
                                    });
                                }
                            }
                        }
                    });
                    ui.checkbox(&mut m.relief, "Colour relief").on_hover_text("Export also writes relief.3mf: the whole piece as one print, face up, a band of colour per layer (each filled in under the layers in front, so nothing overhangs; one filament change per layer). Give each band its filament in the slicer");
                } else {
                    m.printed_layers.clear();
                    m.relief = false;
                }
                });
        }
        {
            egui::CollapsingHeader::new("Finish")
                .default_open(true)
                .show(ui, |ui| {
                let stain = ui.label("Stain plan").id;
                egui::ComboBox::from_id_salt("finish")
                    .selected_text(self.finish.unwrap_or("none"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.finish, None, "none");
                        for f in ["tunnel", "ombre", "alternate"] {
                            ui.selectable_value(&mut self.finish, Some(f), f);
                        }
                    })
                    .response
                    .on_hover_text("Printed on the assembly sheet: tunnel = dark back to light front, ombre = the reverse, alternate = dark and light by turns")
                    .labelled_by(stain);
                });
        }
        // The printer's measured fit and diffuser thickness (Preferences)
        // are recorded in the piece, so its exports and 3D view use them.
        if m.combs && self.shell.comb_fit_um.is_some() {
            m.comb_fit_um = self.shell.comb_fit_um;
        }
        if m.printed_diffuser && self.shell.diffuser_um.is_some() {
            m.diffuser_um = self.shell.diffuser_um;
        }
        if m.printed_frame && self.shell.frame_joint_um.is_some() {
            m.frame_joint_um = self.shell.frame_joint_um;
        }
        if m.printed_frame && m.frame_back && self.shell.insert_hole_um.is_some() {
            m.insert_hole_um = self.shell.insert_hole_um;
        }
        normalise_make(&mut m, piece, self.thickness(), printer);
        if m != piece.make {
            self.send_edit(Edit::SetMake(Box::new(m)));
        }
    }

    /// One parameter row; returns a new value when it changed.
    fn param_widget(
        &mut self,
        ui: &mut egui::Ui,
        family: &str,
        key: &ParamKey,
        value: &ParamValue,
        label: egui::Id,
    ) -> Option<ParamValue> {
        let resp_value;
        let resp = match value {
            ParamValue::Int(v) => {
                let mut x = *v;
                let r = if matches!(key.0.as_str(), "twist" | "phase" | "rotation") {
                    // Millidegrees, shown in degrees.
                    let mut deg = x as f64 / 1_000.0;
                    let r = ui.add(egui::DragValue::new(&mut deg).speed(0.5).suffix("°"));
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "a twist of ±180 000 millidegrees fits i64"
                    )]
                    let md = (deg * 1_000.0).round() as i64;
                    x = md;
                    r
                } else {
                    ui.add(egui::DragValue::new(&mut x).speed(0.1))
                };
                resp_value = (x != *v).then_some(ParamValue::Int(x));
                r
            }
            ParamValue::Len(um) => {
                let mut mm = f64::from(um.get()) / 1_000.0;
                let r = ui.add(egui::DragValue::new(&mut mm).speed(0.1).suffix(" mm"));
                resp_value = Um::from_mm_f64(mm)
                    .ok()
                    .filter(|n| n != um)
                    .map(ParamValue::Len);
                r
            }
            ParamValue::Text(t) if key.0 == "motifs" => {
                // One drop-down per band (innermost first), plus add/remove.
                const MOTIFS: [&str; 10] = ll_gen::rosette::Motif::NAMES;
                let mut list: Vec<String> = t.split(',').map(str::to_owned).collect();
                let mut changed = false;
                let r = ui
                    .horizontal_wrapped(|ui| {
                        for (k, m) in list.iter_mut().enumerate() {
                            egui::ComboBox::from_id_salt(("motif", k))
                                .selected_text(m.clone())
                                .width(70.0)
                                .show_ui(ui, |ui| {
                                    for o in MOTIFS {
                                        if ui.selectable_label(m == o, o).clicked() && m != o {
                                            *m = o.to_owned();
                                            changed = true;
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(format!("Band {} from the centre", k + 1));
                        }
                        if list.len() < 6
                            && ui.small_button("+").on_hover_text("Add a band").clicked()
                        {
                            let next = MOTIFS[list.len() % MOTIFS.len()].to_owned();
                            list.push(next);
                            changed = true;
                        }
                        if list.len() > 1
                            && ui
                                .small_button("-")
                                .on_hover_text("Remove the outer band")
                                .clicked()
                        {
                            list.pop();
                            changed = true;
                        }
                    })
                    .response;
                resp_value = changed.then(|| ParamValue::Text(list.join(",")));
                r
            }
            ParamValue::Text(t) => {
                let options: &[&str] = match (family, key.0.as_str()) {
                    (_, "motif") => &["lens", "drop"],
                    ("truchet", "fill") => &["all", "two-colour"],
                    ("truchet", "bridges") => &["grid", "corners"],
                    ("kumiko", "pattern") => &ll_gen::kumiko::Pattern::NAMES,
                    ("islamic", "tiling") => &ll_gen::islamic::Tiling::NAMES,
                    ("shape", "folk") => &ll_gen::folk::NAMES,
                    ("moire", "form") => &["lines", "rings", "spokes", "waves"],
                    ("fractal", "kind") => &["carpet", "triangle"],
                    ("julia", "c") => &ll_gen::julia::NAMES,
                    ("julia", "form") => &["web", "window", "set"],
                    (_, "fill") => &["petals", "all"],
                    _ => &[],
                };
                if let Some((w, h)) = grid_size(t) {
                    // A picture or a heightmap kept in the piece (a
                    // photo's brightness, real ground): not for typing.
                    let r = ui.weak(format!("picture data, {w} × {h} samples"));
                    resp_value = None;
                    r
                } else if options.is_empty() {
                    // Free text (a shape's expression): a draft while you
                    // type, applied on Enter or on leaving the field.
                    let id = ui.make_persistent_id(("text-edit", family, key.0.clone()));
                    let mut draft: String = ui
                        .data_mut(|d| d.get_temp::<String>(id))
                        .unwrap_or_else(|| t.clone());
                    let r = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(280.0));
                    if r.changed() {
                        ui.data_mut(|d| d.insert_temp(id, draft.clone()));
                    }
                    let commit = r.lost_focus();
                    if commit {
                        ui.data_mut(|d| d.remove::<String>(id));
                    }
                    resp_value = (commit && draft != *t).then_some(ParamValue::Text(draft));
                    r
                } else {
                    let mut pick = None;
                    let r = egui::ComboBox::from_id_salt(("text", key.0.clone()))
                        .selected_text(t.clone())
                        .show_ui(ui, |ui| {
                            for o in options {
                                let r = ui.selectable_label(t == o, *o);
                                // A folk preset credits its tradition.
                                let r = match ll_gen::folk::preset(o) {
                                    Some(p) if key.0 == "folk" => r.on_hover_text(p.credit),
                                    _ => r,
                                };
                                if r.clicked() {
                                    pick = Some(ParamValue::Text((*o).to_owned()));
                                }
                            }
                        })
                        .response;
                    let r = match ll_gen::folk::preset(t) {
                        Some(p) if key.0 == "folk" => r.on_hover_text(p.credit),
                        _ => r,
                    };
                    resp_value = pick.filter(|p| p != value);
                    r
                }
            }
            ParamValue::Bool(b) => {
                let mut x = *b;
                let r = ui.checkbox(&mut x, "");
                resp_value = (x != *b).then_some(ParamValue::Bool(x));
                r
            }
        };
        let resp = resp.labelled_by(label);
        // Gestures: a drag is one undo step and evaluates Coarse until it ends.
        if resp.drag_started() {
            self.gesture = Some(GestureId(self.next_gesture));
            self.next_gesture += 1;
        }
        if resp.drag_stopped()
            && let Some(g) = self.gesture.take()
        {
            self.engine.send(Msg::GestureEnd(g));
        }
        resp_value
    }

    /// Errors and notes in plain words, worst first. Clicking one selects its
    /// layer; a note is accepted ("cut as is") with its checkbox, which the
    /// export needs for every note (an undoable edit, saved with the project).
    fn issues_panel(&mut self, ui: &mut egui::Ui) {
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let mut list: Vec<_> = e
            .issues
            .iter()
            .filter(|i| i.finding.code.severity() != Severity::Info)
            .cloned()
            .collect();
        if list.is_empty() {
            self.checks_focus = false;
            return;
        }
        list.sort_by_key(|i| (i.finding.code.severity() != Severity::Hard, i.index));
        ui.separator();
        let heading = ui.heading("Checks");
        if self.checks_focus {
            heading.scroll_to_me(Some(egui::Align::TOP));
            self.checks_focus = false;
        }
        let notes: Vec<_> = list
            .iter()
            .filter(|i| i.finding.code.severity() == Severity::Advisory)
            .map(|i| i.id)
            .collect();
        let unacked = notes
            .iter()
            .filter(|id| !self.doc.acks.contains_key(id))
            .count();
        if unacked > 0 {
            ui.label(format!(
                "{unacked} note(s) to look at. Accept each one you're happy to cut as is."
            ));
            if ui
                .button("Accept all notes")
                .on_hover_text("Cut as is: every note on this piece")
                .clicked()
            {
                for id in notes.iter().filter(|id| !self.doc.acks.contains_key(id)) {
                    self.engine.send(Msg::Ack {
                        issue: *id,
                        at: io::now_iso(),
                    });
                }
            }
        }
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for issue in &list {
                    let hard = issue.finding.code.severity() == Severity::Hard;
                    let (x, y) = (issue.finding.at.x, issue.finding.at.y);
                    let text = format!(
                        "Layer {}: {} (near {}, {} mm)",
                        issue.index + 1,
                        issue.finding.code.words(),
                        ll_export::svg::write::mm(x),
                        ll_export::svg::write::mm(y)
                    );
                    ui.horizontal_wrapped(|ui| {
                        if hard {
                            ui.colored_label(Color32::from_rgb(0xd0, 0x30, 0x30), "Error");
                        } else {
                            let mut ok = self.doc.acks.contains_key(&issue.id);
                            let before = ok;
                            ui.checkbox(&mut ok, "Accept")
                                .on_hover_text("Cut as is: this note won't block the export");
                            if ok != before {
                                if ok {
                                    self.engine.send(Msg::Ack {
                                        issue: issue.id,
                                        at: io::now_iso(),
                                    });
                                } else {
                                    self.engine.send(Msg::Unack(issue.id));
                                }
                            }
                        }
                        if ui.link(text).clicked() {
                            self.selected = issue.index;
                        }
                    });
                }
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (mut errs, mut notes, mut infos) = (0, 0, 0);
            let state = match &self.eval {
                Some((r, lod, e)) => {
                    for issue in &e.issues {
                        match issue.finding.code.severity() {
                            Severity::Hard => errs += 1,
                            Severity::Advisory => notes += 1,
                            Severity::Info => infos += 1,
                        }
                    }
                    infos += e
                        .layers
                        .iter()
                        .map(|l| l.geom.layer().filled.len())
                        .sum::<usize>();
                    if *r != self.rev || *lod != Lod::Full {
                        "Checking…"
                    } else {
                        "Checked"
                    }
                }
                None => "Checking…",
            };
            if ui
                .link(format!("Errors {errs} · Notes {notes} · Info {infos}"))
                .on_hover_text("Show the checks (right, under the layers)")
                .clicked()
            {
                self.checks_focus = true;
            }
            ui.separator();
            ui.label(state);
            if let Some(share) = self.through_share() {
                ui.separator();
                let text = format!("Light through {:.0}%", share * 100.0);
                if share < ll_engine::backlit::DARK_SHARE {
                    ui.colored_label(Color32::from_rgb(0xc0, 0x80, 0x10), text)
                        .on_hover_text("Under 5% of the window lets light straight through every layer: lit from behind, it will look dark. Use larger openings toward the back, or fewer layers");
                } else {
                    ui.label(text).on_hover_text(
                        "The share of the window where light passes straight through every layer",
                    );
                }
            }
            if !self.message.is_empty() {
                ui.separator();
                ui.add(egui::Label::new(&self.message).truncate())
                    .on_hover_text(&self.message);
            }
        });
    }

    /// The Export workspace (UI_DESIGN §4.6): the laser software, where the
    /// files go, what's written, and the one Export button.
    fn export_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Export");
        if let Some((_, _, e)) = &self.eval {
            let errs = e
                .issues
                .iter()
                .filter(|i| i.finding.code.severity() == Severity::Hard)
                .count();
            let open = e
                .issues
                .iter()
                .filter(|i| {
                    i.finding.code.severity() == Severity::Advisory
                        && !self.doc.acks.contains_key(&i.id)
                })
                .count();
            if errs > 0 {
                ui.colored_label(
                    Color32::from_rgb(0xd0, 0x30, 0x30),
                    format!("{errs} error(s) to fix first: see Checks (right)."),
                );
            } else if open > 0 {
                ui.colored_label(
                    Color32::from_rgb(0xc0, 0x80, 0x10),
                    format!(
                        "{open} note(s) to check: accept them under Checks (right) to cut as is."
                    ),
                );
            }
        }
        egui::Grid::new("export_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("Laser software");
                let was = self.software;
                egui::ComboBox::from_id_salt("software")
                    .selected_text(ll_export::adapter::name(self.software))
                    .show_ui(ui, |ui| {
                        for (s, n) in ll_export::adapter::ALL {
                            ui.selectable_value(&mut self.software, s, n);
                        }
                    });
                if self.software != was {
                    self.shell.set_laser_software(self.software);
                    io::save_shell(&self.shell);
                }
                ui.end_row();
                ui.label("Folder");
                let to = io::export_for(&self.export_dir, &self.title());
                let to = to.dir();
                ui.horizontal(|ui| {
                    // The piece's own folder; the one it's in is in
                    // Preferences.
                    let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
                    ui.add(egui::Label::new(name.unwrap_or_default()).truncate())
                        .on_hover_text(format!(
                            "{}\nThis piece's own folder. The LL Studio folder it's in is in Preferences",
                            to.display()
                        ));
                    if io::exists(to)
                        && ui.button("Show").on_hover_text("Open the folder").clicked()
                        && let Err(e) = io::reveal(&to.join("00_mandala_assembly.html"))
                    {
                        self.message = e;
                    }
                });
                ui.end_row();
                if self.doc.project.piece.layers.len() == 1 {
                    ui.label("Copies");
                    ui.add_enabled(
                        self.names_path.trim().is_empty(),
                        egui::DragValue::new(&mut self.copies).range(1..=200),
                    )
                    .on_hover_text("How many to nest on the sheets (an ornament set)");
                    ui.end_row();
                    ui.label("Names");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.names_path)
                                .hint_text("order CSV (optional)")
                                .desired_width(document::path_width(200.0)),
                        )
                        .on_hover_text("A CSV with a name per row (the first column, or the one headed `name`): one copy each, its name engraved along the bottom of its rim");
                        self.browse(ui, document::Want::Names);
                    });
                    ui.end_row();
                }
            });
        ui.add_space(4.0);
        ui.label("Also write:");
        ui.checkbox(&mut self.export_lbrn2, "LightBurn projects (.lbrn2)")
            .on_hover_text("Each sheet as a LightBurn project: layers 00–03 with the material's speed and passes and seed powers (100 % cut, 15 % score, 20 % engrave) to check in LightBurn");
        ui.checkbox(&mut self.export_gcode, "G-code (.gcode)")
            .on_hover_text("Each sheet as GRBL G-code: laser off on every travel, dynamic power, seed settings. Run it once at power 0 (a dry run) before cutting");
        ui.checkbox(&mut self.mockup_on_export, "Mock-up picture")
            .on_hover_text("A 2400 × 1800 PNG of the 3D view with the sheets");
        ui.add_space(6.0);
        if ui
            .add_enabled(
                !self.work.newer,
                egui::Button::new(egui::RichText::new("Export sheets").strong()),
            )
            .on_hover_text("The cut files, one per 12 in sheet, front layer first, the assembly sheet and the printed parts. Exporting again replaces the last export; files of your own in the folder stay")
            .on_disabled_hover_text("Saved by a newer LL Studio: update LL Studio to export it")
            .clicked()
        {
            self.export_sheets();
        }
        if !self.last_total.is_empty() {
            ui.label(format!(
                "Cutting time in all: {} (an estimate until a sheet is timed).",
                self.last_total
            ));
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.add_space(6.0);
        if ui
            .link("The steps at the laser: Cut it")
            .on_hover_text("The cutting guide: the settings for each layer and the sheets in order")
            .clicked()
        {
            self.view = View::CutIt;
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        // D: into 3D and back to the 2D view it came from (not while typing).
        let d = ui.input(|i| i.key_pressed(egui::Key::D) && i.modifiers.is_none());
        if d && !ui.ctx().egui_wants_keyboard_input() {
            if self.view == View::Render3D {
                self.view = self.view_2d;
            } else {
                self.view_2d = self.view;
                self.view = View::Render3D;
            }
        }
        // The 2D views zoom and pan together: scroll or pinch to zoom at the
        // mouse, drag to move, double-click (or Ctrl 0) to fit.
        if matches!(self.view, View::Stack | View::Exploded | View::Sheets) {
            let rect = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            self.zoom_pan(ui, &resp);
            match self.view {
                View::Stack => self.canvas_stack(ui, &resp),
                View::Exploded => self.canvas_exploded(ui, &resp),
                _ => self.canvas_sheets(ui, &resp),
            }
            ui.painter_at(rect).text(
                rect.left_bottom() + Vec2::new(8.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                "Scroll to zoom · drag to move · double-click to fit",
                egui::FontId::proportional(11.0),
                Color32::from_gray(0x80),
            );
            return;
        }
        match self.view {
            View::Stack | View::Exploded | View::Sheets => {}
            View::CutIt => {
                egui::ScrollArea::vertical().show(ui, |ui| self.cut_it(ui));
            }
            View::Render3D => self.canvas_3d(ui),
        }
    }

    /// Zoom (about the mouse) and pan from `resp`'s input.
    fn zoom_pan(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        let fit = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num0));
        if resp.double_clicked() || fit {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            return;
        }
        if resp.dragged() {
            self.pan += resp.drag_delta();
        }
        if let Some(p) = resp.hover_pos() {
            let (dy, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * libm::expf(dy * 0.0015);
            if (factor - 1.0).abs() > 1e-4 {
                let z = (self.zoom * factor).clamp(0.5, 40.0);
                let c = resp.rect.center();
                // The point under the mouse stays put.
                self.pan = (p - c) - (p - c - self.pan) * (z / self.zoom);
                self.zoom = z;
            }
        }
    }

    /// A point laid out for the canvas `rect` at zoom 1, zoomed and panned.
    fn view_pos(&self, rect: egui::Rect, p: Pos2) -> Pos2 {
        rect.center() + (p - rect.center()) * self.zoom + self.pan
    }

    /// One layer's mesh into `painter`, centred at `centre`, `scale` px/µm.
    fn paint_layer(
        painter: &egui::Painter,
        m: &ll_mesh::Mesh2D,
        centre: Pos2,
        scale: f32,
        color: Color32,
    ) {
        let em = egui::Mesh {
            vertices: m
                .vertices
                .iter()
                .map(|v| egui::epaint::Vertex {
                    pos: centre + Vec2::new(v[0] as f32, v[1] as f32) * scale,
                    uv: egui::epaint::WHITE_UV,
                    color,
                })
                .collect(),
            indices: m.indices.clone(),
            ..Default::default()
        };
        painter.add(egui::Shape::mesh(em));
    }

    fn canvas_exploded(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0xf4, 0xef, 0xe6));
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let n = e.layers.len().max(1);
        let cols = (1..=n).find(|c| c * c >= n).unwrap_or(n);
        let rows = n.div_ceil(cols);
        let cell = Vec2::new(rect.width() / cols as f32, rect.height() / rows as f32);
        let (ow, oh) = self.doc.project.piece.outline.size();
        let scale = (cell.x / ow as f32).min((cell.y - 18.0) / oh as f32) * 0.9 * self.zoom;
        let ids: Vec<LayerId> = self.doc.project.piece.layers.iter().map(|l| l.id).collect();
        let click = resp
            .clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten();
        let mut pick = None;
        for (i, layer) in e.layers.iter().enumerate() {
            let (c, r) = (i % cols, i / cols);
            let centre = self.view_pos(
                rect,
                rect.min
                    + Vec2::new(
                        cell.x * (c as f32 + 0.5),
                        cell.y * r as f32 + (cell.y - 18.0) / 2.0,
                    ),
            );
            let min = rect.min + Vec2::new(cell.x * c as f32, cell.y * r as f32);
            let area =
                egui::Rect::from_min_max(self.view_pos(rect, min), self.view_pos(rect, min + cell));
            if click.is_some_and(|p| area.contains(p)) {
                pick = Some(i);
            }
            if i == self.selected {
                painter.rect_stroke(
                    area.shrink(3.0),
                    6.0,
                    Stroke::new(2.0, SELECTED),
                    egui::StrokeKind::Inside,
                );
            }
            let shown = ids.get(i).is_none_or(|id| self.layer_shown(*id));
            if let Some(m) = &layer.mesh
                && shown
            {
                let color = SHADES[(i * (SHADES.len() - 1)) / (n - 1).max(1)];
                Self::paint_layer(&painter, m.mesh(), centre, scale, color);
            }
            let label = format!(
                "{} {}{}",
                i + 1,
                place_word(i, n),
                if shown { "" } else { " (hidden)" }
            );
            let at = Pos2::new(centre.x, area.max.y - 10.0 * self.zoom.min(1.0));
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(14.0),
                Color32::DARK_GRAY,
            );
        }
        if let Some(i) = pick {
            self.selected = i;
        }
    }

    fn canvas_sheets(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0xe8, 0xe4, 0xdc));
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let piece = &self.doc.project.piece;
        let plan = match if piece.layers.len() == 1 {
            ll_engine::export::plan_copies(piece, STOCK, self.copies)
        } else {
            ll_engine::export::plan_sheets_woods(
                piece,
                self.thickness(),
                STOCK,
                &[],
                &self.woods().of_layer,
            )
            .map(|p| p.parts)
        } {
            Ok(p) => p,
            Err(why) => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("Doesn't fit the sheet: {why}"),
                    egui::FontId::proportional(16.0),
                    Color32::DARK_RED,
                );
                return;
            }
        };
        let sheets = plan
            .iter()
            .map(|p| p.sheet)
            .max()
            .map_or(0, |m| m + 1)
            .max(1);
        let cols = (1..=sheets).find(|c| c * c >= sheets).unwrap_or(sheets);
        let rows = sheets.div_ceil(cols);
        let cell = Vec2::new(rect.width() / cols as f32, rect.height() / rows as f32);
        let base = (cell.x / STOCK.0 as f32).min((cell.y - 18.0) / STOCK.1 as f32) * 0.92;
        let scale = base * self.zoom;
        let n = e.layers.len();
        for k in 0..sheets {
            let (c, r) = (k % cols, k / cols);
            let origin = self.view_pos(
                rect,
                rect.min
                    + Vec2::new(
                        cell.x * c as f32 + (cell.x - STOCK.0 as f32 * base) / 2.0,
                        cell.y * r as f32 + 4.0,
                    ),
            );
            let sheet = egui::Rect::from_min_size(
                origin,
                Vec2::new(STOCK.0 as f32, STOCK.1 as f32) * scale,
            );
            painter.rect_filled(sheet, 0.0, Color32::from_rgb(0xfb, 0xf7, 0xf0));
            painter.rect_stroke(
                sheet,
                0.0,
                Stroke::new(1.0, Color32::GRAY),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(sheet.center().x, sheet.max.y + 9.0),
                egui::Align2::CENTER_CENTER,
                format!("Sheet {}", k + 1),
                egui::FontId::proportional(13.0),
                Color32::DARK_GRAY,
            );
            for p in plan.iter().filter(|p| p.sheet == k) {
                let centre =
                    origin + Vec2::new((p.x + p.w / 2) as f32, (p.y + p.h / 2) as f32) * scale;
                match p.kind {
                    ll_engine::export::PartKind::Layer(i) => {
                        if let Some(m) = &e.layers[i].mesh {
                            let color = SHADES[(i * (SHADES.len() - 1)) / (n - 1).max(1)];
                            Self::paint_layer(&painter, m.mesh(), centre, scale, color);
                        }
                    }
                    ll_engine::export::PartKind::FrameBack
                    | ll_engine::export::PartKind::Hanger(_) => {
                        let r = egui::Rect::from_center_size(
                            centre,
                            Vec2::new(p.w as f32, p.h as f32) * scale,
                        );
                        painter.rect_stroke(
                            r,
                            4.0,
                            egui::Stroke::new(1.5, SHADES[0]),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ll_engine::export::PartKind::Locator(_) => {
                        let r = egui::Rect::from_center_size(
                            centre,
                            Vec2::new(p.w as f32, p.h as f32) * scale,
                        );
                        painter.rect_stroke(
                            r,
                            0.0,
                            egui::Stroke::new(1.5, SHADES[0]),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ll_engine::export::PartKind::FrameRing
                    | ll_engine::export::PartKind::FrameLip => {
                        painter.circle_stroke(
                            centre,
                            p.w as f32 * scale / 2.0 - 4.0 * 1_000.0 * scale,
                            egui::Stroke::new((8.0 * 1_000.0 * scale).max(1.0), SHADES[0]),
                        );
                    }
                    ll_engine::export::PartKind::Spacer
                    | ll_engine::export::PartKind::Fence(_)
                    | ll_engine::export::PartKind::FenceSegment => {
                        painter.circle_filled(
                            centre,
                            (p.w as f32 * scale / 2.0).max(1.5),
                            SHADES[0],
                        );
                    }
                }
            }
        }
    }

    /// The cutting guide (UI_DESIGN §4.6): what blocks the export, the laser
    /// software, the sheets, and the steps with each LightBurn layer's
    /// settings from the material (the SVG carries no speeds).
    fn cut_it(&mut self, ui: &mut egui::Ui) {
        ui.heading("Cut it");
        ui.label(format!(
            "For {} (change it under Export).",
            ll_export::adapter::name(self.software)
        ));
        for n in ll_export::adapter::notes(self.software) {
            ui.label(n);
        }
        ui.separator();
        let piece = &self.doc.project.piece;
        let plan = if piece.layers.len() == 1 {
            ll_engine::export::plan_copies(piece, STOCK, self.copies)
        } else {
            ll_engine::export::plan_sheets_woods(
                piece,
                self.thickness(),
                STOCK,
                &[],
                &self.woods().of_layer,
            )
            .map(|p| p.parts)
        };
        let Ok(plan) = plan else {
            ui.label("The parts don't fit a 12 in sheet.");
            return;
        };
        let sheets = plan.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .cloned();
        let wood = m
            .as_ref()
            .map_or_else(|| self.material.clone(), |m| m.name.clone());
        ui.strong("0 Before you start");
        let air = match self.shell.air_assist.as_deref() {
            Some("none") => "no air assist: expect more char, and watch for flare-ups",
            Some("auto") => "air assist (the laser switches it)",
            _ => "switch air assist on by hand",
        };
        let mut safety = format!(
            "{} kerf offset 0 on every layer · {air} · laser glasses OD5+ for 445–455 nm · exhaust on, vented outdoors · extinguisher within reach · honeycomb or metal tray · stay with the laser",
            ll_export::adapter::name(self.software)
        );
        if m.as_ref().is_some_and(|m| m.sensitiser) {
            safety.push_str(&format!(
                " · {wood} dust and smoke can cause allergic reactions"
            ));
        }
        ui.label(safety);
        ui.strong(format!(
            "1 In {}, once",
            ll_export::adapter::name(self.software)
        ));
        ui.label(match self.software {
            LaserSoftware::LightBurn => "Optimize cut path off (the file order is the cut order); layer 00 on Fill. Then set each layer:",
            LaserSoftware::Xcs | LaserSoftware::LaserGrbl => "Give each operation's file these settings (by its colour: 00 engrave, 01 score, 02 holes, 03 outlines):",
            LaserSoftware::Glowforge => "Set the steps in this order, one per colour:",
            LaserSoftware::K40Whisperer => "Red is one vector cut (holes, then outlines), blue a vector engrave, black a raster engrave:",
        });
        if let Some(m) = &m {
            for l in ll_export::assembly::layer_settings(
                m.speed_um_s,
                m.passes,
                matches!(m.calibration, ll_model::profiles::Calibration::Tested(_)),
            ) {
                ui.label(format!("    {l}"));
            }
        }
        for k in 0..sheets {
            let parts: Vec<PartKind> = plan
                .iter()
                .filter(|p| p.sheet == k)
                .map(|p| p.kind)
                .collect();
            let (mut name, mut contents) = self.sheet_name(k, &parts);
            let mut sheet_wood = wood.clone();
            // The front in its own wood: its sheet is named for it.
            if let Some(f) = self.front_material()
                && parts.contains(&PartKind::Layer(piece.layers.len() - 1))
            {
                let stem = name.strip_suffix(".svg").unwrap_or(&name).to_owned();
                name = format!("{stem}_{}.svg", f.id);
                contents.push_str(&format!(" (in {})", f.name));
                sheet_wood = f.name;
            }
            let time = self
                .last_export
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, _, t)| format!(" · {t}"))
                .unwrap_or_default();
            ui.strong(format!("{} Sheet {}", k + 2, k + 1));
            let hold = if matches!(piece.outline, Outline::Circle { .. }) {
                "pins or magnets on the scored crosses"
            } else {
                "pins or magnets near each part"
            };
            let open = if matches!(self.software, LaserSoftware::LaserGrbl | LaserSoftware::Xcs) {
                let stem = name.strip_suffix(".svg").unwrap_or(&name);
                format!(
                    "open {stem}_1-…, _2-… in number order ({contents}{time}), one operation each"
                )
            } else {
                format!("open {name} ({contents}{time})")
            };
            ui.label(format!(
                "Load a 12 in sheet of {sheet_wood} → {hold} → {open} → Start."
            ));
        }
        ui.separator();
        if !self.last_total.is_empty() {
            ui.label(format!(
                "Cutting time in all: {} (an estimate until a sheet is timed).",
                self.last_total
            ));
        }
        ui.label(format!(
            "Export writes these files to {} (Export, left).",
            self.export_dir
        ));
    }

    /// The through-light share of a backlit piece (worked out once per full
    /// evaluation).
    fn through_share(&mut self) -> Option<f64> {
        if !self.doc.project.piece.make.backlit {
            return None;
        }
        let (rev, lod, e) = self.eval.as_ref()?;
        if *lod != Lod::Full {
            return self.through.map(|(_, s)| s);
        }
        if self.through.is_none_or(|(r, _)| r != *rev) {
            let share = ll_engine::backlit::through_light(&self.doc.project.piece, e)
                .map_or(0.0, |t| t.share());
            self.through = Some((*rev, share));
        }
        self.through.map(|(_, s)| s)
    }

    fn canvas_stack(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        let painter = ui.painter_at(rect);
        // Backlit: a warm glow behind the stack, so every gap that goes
        // straight through all the layers lights up (the through-light set).
        let backdrop = if self.doc.project.piece.make.backlit {
            Color32::from_rgb(0xff, 0xe9, 0xa8)
        } else {
            Color32::from_rgb(0xf4, 0xef, 0xe6)
        };
        painter.rect_filled(rect, 0.0, backdrop);
        let Some((_, _, e)) = &self.eval else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Generating…",
                egui::FontId::proportional(18.0),
                Color32::DARK_GRAY,
            );
            return;
        };
        let (ow, oh) = self.doc.project.piece.outline.size();
        let d = ow.max(oh) as f32;
        let scale = rect.size().min_elem() * 0.9 / d * self.zoom;
        let centre = self.view_pos(rect, rect.center());
        let n = e.layers.len();
        let ids: Vec<LayerId> = self.doc.project.piece.layers.iter().map(|l| l.id).collect();
        for (i, layer) in e.layers.iter().enumerate() {
            let Some(m) = &layer.mesh else { continue };
            if ids.get(i).is_some_and(|id| !self.layer_shown(*id)) {
                continue;
            }
            let mesh = m.mesh();
            // Deeper layers sit slightly down-right, like a stack seen at an angle.
            let off = Vec2::splat((n - 1 - i) as f32 * 2.0);
            let mut color = SHADES[(i * (SHADES.len() - 1)) / (n - 1).max(1)];
            // The layer under the mouse in Layers, tinted to find it.
            if self.hover_layer == Some(i) && n > 1 {
                color = color.lerp_to_gamma(SELECTED, 0.55);
            }
            let em = egui::Mesh {
                vertices: mesh
                    .vertices
                    .iter()
                    .map(|v| egui::epaint::Vertex {
                        pos: centre + off + Vec2::new(v[0] as f32, v[1] as f32) * scale,
                        uv: egui::epaint::WHITE_UV,
                        color,
                    })
                    .collect(),
                indices: mesh.indices.clone(),
                ..Default::default()
            };
            painter.add(egui::Shape::mesh(em));
        }
        // Issue markers on top; clicking one selects its layer and shows
        // the checks.
        let click = resp
            .clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten();
        let mut pick = None;
        for issue in &e.issues {
            let at = Pos2::new(
                centre.x + issue.finding.at.x as f32 * scale,
                centre.y + issue.finding.at.y as f32 * scale,
            );
            // Info (a cell left solid): a small grey dot.
            if issue.finding.code.severity() == Severity::Info {
                painter.circle_filled(at, 3.0, Color32::from_gray(0x90));
                continue;
            }
            let color = match issue.finding.code.severity() {
                Severity::Hard => Color32::from_rgb(0xd0, 0x30, 0x30),
                _ => Color32::from_rgb(0xe0, 0xa0, 0x20),
            };
            painter.circle_stroke(at, 8.0, Stroke::new(2.5, color));
            if click.is_some_and(|p| p.distance(at) <= 10.0) {
                pick = Some(issue.index);
            }
        }
        if let Some(i) = pick {
            self.selected = i;
            self.checks_focus = true;
        }
    }
}

impl eframe::App for App {
    // Every frame, and also while the window is minimised or out of sight,
    // when `ui` isn't called: autosaving and saving go on.
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick();
        self.poll();
        self.poll_dialog();
        self.mind_the_close();
        self.show_title();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shortcuts();
        self.recovery_dialog();
        self.results_window(&ctx);
        self.prefs_window(&ctx);
        self.lamp_window(&ctx);
        self.tiles_window(&ctx);
        self.inlay_window(&ctx);
        self.wave_window(&ctx);
        self.star_window(&ctx);
        self.sign_window(&ctx);
        self.import_window(&ctx);
        self.map_window(&ctx);
        self.first_run_window(&ctx);
        self.palette_window(&ctx);
        self.new_piece_window(&ctx);
        self.subject_window(&ctx);
        self.questions();
        self.take_dropped(&ctx);
        match self.screen {
            Screen::Home => {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.home(ui));
                });
            }
            Screen::Editor => self.editor(ui),
        }
        self.open_dialog(frame);
    }

    #[cfg(not(feature = "glow"))]
    fn on_exit(&mut self) {
        self.last_thing();
    }

    #[cfg(feature = "glow")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.last_thing();
    }
}

impl App {
    /// The open piece: the top bar, the panels and the canvas.
    fn editor(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("design")
            .default_size(300.0)
            .min_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.design_panel(ui));
            });
        egui::Panel::right("layers")
            .default_size(300.0)
            .min_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("layers_scroll")
                    .show(ui, |ui| self.layers_panel(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| self.canvas(ui));
    }
}

/// The sides of a grid of samples kept as a band's text (a photo, a
/// heightmap: `w h` then the samples), or `None` for ordinary text.
fn grid_size(t: &str) -> Option<(usize, usize)> {
    if t.len() < 64 {
        return None;
    }
    let mut it = t.split_ascii_whitespace();
    let w: usize = it.next()?.parse().ok()?;
    let h: usize = it.next()?.parse().ok()?;
    (it.take(w * h + 1).count() == w * h).then_some((w, h))
}

/// The depth of the photo at `path` (near 1), estimated by the model that
/// comes with the install (`ll_io::depth`).
fn photo_depth(path: &str) -> Result<ll_gen::topo::Heights, String> {
    use ll_io::depth;
    let places = depth::default_locations();
    let model = depth::find(&places).ok_or_else(|| {
        format!(
            "Depth planes need the depth model ({}), which comes with the install, and it wasn't found beside LL Studio. Reinstall, or put the file in {}.",
            depth::MODEL_FILE,
            places
                .last()
                .and_then(|p| p.parent())
                .map_or_else(|| "the models folder".to_owned(), |p| p.display().to_string())
        )
    })?;
    let net = depth::Model::load(&model)?;
    let bytes = io::read_bytes(path)?;
    let (w, h, px) = ll_io::photo::rgb(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let (n, d) = net.depth(w, h, &px)?;
    ll_gen::topo::Heights::from_levels(n, n, d, ll_gen::photo::PHOTO_MAX)
        .ok_or_else(|| "the depth came back empty".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn picture_data_is_told_from_ordinary_text() {
        let mut grid = "3 2".to_owned();
        for k in 0..6 {
            grid.push_str(&format!(" {}", 1000 + k));
        }
        grid.push_str(&" ".repeat(40));
        assert_eq!(grid_size(&grid), Some((3, 2)));
        assert_eq!(grid_size("3 2 1 2 3"), None);
        assert_eq!(
            grid_size(&format!("sin(x) * cos(y) {}", "+ 0".repeat(30))),
            None
        );
        // Too few samples for its sides: text, not a grid.
        assert_eq!(grid_size(&format!("9 9 {}", "1 ".repeat(40))), None);
    }

    /// UI_DESIGN §10: open the screen, find every main control by name,
    /// and drive it. The engine runs for real (threads, stage jobs).
    #[test]
    fn an_ornament_is_one_rosette_layer() {
        let d = new_document(1, 80, Style::Ornament, false, Wood::PLY);
        let p = &d.project.piece;
        assert_eq!(p.layers.len(), 1);
        assert_eq!(p.layers[0].bands[0].family, "rosette");
        assert_eq!(p.form, ll_model::project::Form::Ornament);
    }

    #[test]
    fn an_svg_shape_makes_a_silhouette_that_checks_clean() {
        let heart = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 90"><path d="M50 88 C20 65 0 45 0 25 A25 25 0 0 1 50 20 A25 25 0 0 1 100 25 C100 45 80 65 50 88 Z"/></svg>"#;
        let shape = ll_io::svg_import::silhouette(heart, 200_000).unwrap();
        for (style, frame) in [(Style::Lace, 18_000), (Style::Ornament, 6_000)] {
            let recipe = Recipe {
                shape: Some(Arc::new(ll_model::recipe::Shape {
                    points: shape.0.clone(),
                    w: um(shape.1),
                    h: um(shape.2),
                    regions: Vec::new(),
                    at: um(200_000),
                })),
                ..Recipe::new(style.id(), 3, um(200_000))
            };
            let d = made_document(recipe, false, Wood::PLY).unwrap();
            let piece = &d.project.piece;
            let Outline::Silhouette { w, frame: f, .. } = &piece.outline else {
                panic!("not a silhouette");
            };
            assert_eq!((w.get(), f.get()), (200_000, frame));
            let b = ll_export::builtins::builtins().unwrap();
            let m = b.material("ply-3mm-20w").unwrap();
            let e = ll_engine::pipeline::Evaluator::new(1 << 30)
                .evaluate(
                    piece,
                    &ll_engine::pipeline::ProfilesIn::new(m, 3_000),
                    ll_engine::key::Lod::Full,
                )
                .unwrap();
            assert!(
                e.issues
                    .iter()
                    .all(|i| i.finding.code.severity() == ll_model::issue::Severity::Info),
                "{style:?}: {:?}",
                e.issues
            );
        }
    }

    #[test]
    fn a_landscape_is_a_sky_and_ridges() {
        for rect in [false, true] {
            let recipe = Recipe {
                rect,
                ..Recipe::new(Style::Landscape.id(), 5, um(240_000))
            };
            let d = made_document(recipe, false, Wood::PLY).unwrap();
            let p = &d.project.piece;
            assert_eq!(d.project.name, "Untitled landscape");
            assert_eq!(p.layers.len(), 5);
            assert!(p.layers.iter().all(|l| l.bands[0].family == "landscape"));
            let b = ll_export::builtins::builtins().unwrap();
            let m = b.material("ply-3mm-20w").unwrap();
            let e = ll_engine::pipeline::Evaluator::new(1 << 30)
                .evaluate(
                    p,
                    &ll_engine::pipeline::ProfilesIn::new(m, 3_000),
                    ll_engine::key::Lod::Full,
                )
                .unwrap();
            assert!(
                e.issues
                    .iter()
                    .all(|i| i.finding.code.severity() == ll_model::issue::Severity::Info),
                "{rect}: {:?}",
                e.issues
            );
        }
    }

    #[test]
    fn a_rectangle_is_three_by_four() {
        let recipe = Recipe {
            rect: true,
            ..Recipe::new(Style::Rosette.id(), 3, um(240_000))
        };
        let d = made_document(recipe, false, Wood::PLY).unwrap();
        assert_eq!(d.project.piece.outline.size(), (180_000, 240_000));
    }

    #[test]
    fn new_pieces_take_the_chosen_style_and_assembly() {
        let d = new_document(4, 200, Style::Aligned, true, Wood::PLY);
        let p = &d.project.piece;
        assert_eq!(p.assembly, ll_model::project::Assembly::Glued);
        assert_eq!(p.layers.len(), 4);
        assert!(p.layers.iter().all(|l| l.bands[0].family == "web"));
        let spaced = new_document(3, 160, Style::Lace, false, Wood::PLY);
        assert!(matches!(
            spaced.project.piece.assembly,
            ll_model::project::Assembly::Spaced { .. }
        ));
        assert_eq!(spaced.project.piece.layers[0].bands[0].family, "flower");
    }

    #[test]
    fn the_results_form_previews_through_the_shared_mapping() {
        let b = io::profiles().unwrap();
        let ply = b.material("ply-3mm-20w").unwrap();
        let mut f = crate::results_form::ResultsForm::new("2026-12-03".into());
        f.set("holes_x_hole_top", "10.25");
        let a = f.preview(ply).unwrap();
        assert_eq!(a.profile.kerf.inner.x.top.get(), 250);
        f.set("peg_slot", "Q");
        assert!(f.preview(ply).is_err(), "bad readings block the save");
    }

    #[test]
    fn switching_to_a_hardwood_offers_thicker_walls() {
        let mut h = Harness::builder()
            .with_size(Vec2::new(1600.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                let doc = new_document(3, 160, Style::Lace, false, Wood::PLY);
                app.enter(document::Opening::made(doc));
                app.material = "walnut-3mm-20w".to_owned();
                app.send_profiles();
                app
            });
        h.run_steps(3);
        h.get_by_label("Thicken walls to 3.5 mm for this wood")
            .click();
        for _ in 0..300 {
            h.step();
            if h.query_by_label_contains("Thicken walls").is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            h.query_by_label_contains("Thicken walls").is_none(),
            "every wall is thick enough now"
        );
    }

    #[test]
    fn notes_can_be_read_and_accepted() {
        // A glued lace mandala: its layers get glue-reach notes.
        let mut h = Harness::builder()
            .with_size(Vec2::new(1600.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                let doc = new_document(4, 200, Style::Lace, true, Wood::PLY);
                app.enter(document::Opening::made(doc));
                app
            });
        for _ in 0..3_000 {
            h.step();
            if h.query_by_label("Checked").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(h.query_by_label("Checks").is_some(), "the notes are listed");
        assert!(h.query_by_label_contains("35 mm from any glue").is_some());
        h.get_by_label("Accept all notes").click();
        for _ in 0..200 {
            h.step();
            if h.query_by_label("Accept all notes").is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            h.query_by_label("Accept all notes").is_none(),
            "every note is accepted"
        );
    }

    #[test]
    fn the_tile_panel_window_opens_from_home_and_sums_up_the_panel() {
        let mut h = Harness::builder()
            .with_size(Vec2::new(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.run_steps(2);
        h.get_by_label("Tile panel…").click();
        h.run_steps(3);
        let _ = h.get_by_label("Kites & darts");
        assert!(
            h.query_by_label_contains("kites, ").is_some(),
            "the summary counts the kites"
        );
        h.get_by_label("Rhombs").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("thick rhombs").is_some());
        // Spectres start at 12 mm sides, curved; straight ones build too.
        h.get_by_label("Spectres").click();
        h.run_steps(3);
        assert!(
            h.query_by_label_contains("turned spectres").is_some()
                && h.query_by_label_contains("side 12 mm").is_some(),
            "the summary counts the spectres"
        );
        h.get_by_label("Curved sides").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("turned spectres").is_some());
    }

    #[test]
    fn the_street_map_window_makes_a_map_from_an_osm_file() {
        // A grid town 100 m apart round (51.5, 0) with a main road across.
        let (lat0, lon0) = (51.5_f64, 0.0_f64);
        let dlat = 100.0 / 110_574.0;
        let dlon = 100.0 / (111_320.0 * libm::cos(lat0.to_radians()));
        let mut xml = String::from("<osm version=\"0.6\">\n");
        let mut ways = String::new();
        let mut id = 0;
        let mut line = |xml: &mut String, a: (f64, f64), b: (f64, f64), h: &str| {
            id += 2;
            xml.push_str(&format!(
                "<node id=\"{}\" lat=\"{:.7}\" lon=\"{:.7}\"/><node id=\"{}\" lat=\"{:.7}\" lon=\"{:.7}\"/>\n",
                id, a.0, a.1, id + 1, b.0, b.1
            ));
            ways.push_str(&format!(
                "<way id=\"{id}\"><nd ref=\"{id}\"/><nd ref=\"{}\"/><tag k=\"highway\" v=\"{h}\"/></way>\n",
                id + 1
            ));
        };
        for i in -6..=6 {
            let f = f64::from(i);
            line(
                &mut xml,
                (lat0 + f * dlat, lon0 - 7.0 * dlon),
                (lat0 + f * dlat, lon0 + 7.0 * dlon),
                "residential",
            );
            line(
                &mut xml,
                (lat0 - 7.0 * dlat, lon0 + f * dlon),
                (lat0 + 7.0 * dlat, lon0 + f * dlon),
                "residential",
            );
        }
        line(
            &mut xml,
            (lat0 + 0.5 * dlat, lon0 - 7.0 * dlon),
            (lat0 + 0.5 * dlat, lon0 + 7.0 * dlon),
            "primary",
        );
        xml.push_str(&ways);
        xml.push_str("</osm>\n");
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-map");
        let path = io::write_bytes(dir, "grid.osm", xml.as_bytes()).unwrap();
        let mut h = Harness::builder()
            .with_size(Vec2::new(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.run_steps(2);
        h.get_by_label("Street map…").click();
        h.run_steps(2);
        h.state_mut().map.path = path;
        h.state_mut().map_radius_for_test(500.0);
        h.state_mut().map.title = "Gridton".to_owned();
        h.run_steps(3);
        let _ = h.get_by_label("1. Back plate");
        h.get_by_label("Make the map").click();
        h.run_steps(3);
        let app = h.state();
        assert_eq!(app.screen, Screen::Editor);
        assert!(!app.map.open);
        // The back plate, the streets, the main road.
        assert_eq!(app.doc.project.piece.layers.len(), 3);
        assert!(app.message.contains("OpenStreetMap"), "{}", app.message);
        assert_eq!(app.doc.project.name, "Street map: Gridton");
    }

    #[test]
    fn the_import_window_makes_a_piece_from_a_drawing() {
        // Two Inkscape layers: a 120 mm disc with a hole, and a ring on it.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="120mm" height="120mm" viewBox="0 0 120 120"><g inkscape:groupmode="layer" inkscape:label="Back"><circle cx="60" cy="60" r="60"/><circle cx="60" cy="60" r="20"/></g><g inkscape:groupmode="layer" inkscape:label="Front"><circle cx="60" cy="60" r="60"/><circle cx="60" cy="60" r="45"/></g></svg>"##;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-import");
        let path = io::write_bytes(dir, "two.svg", svg.as_bytes()).unwrap();
        let mut h = Harness::builder()
            .with_size(Vec2::new(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.run_steps(2);
        h.get_by_label("Import layers…").click();
        h.run_steps(2);
        h.state_mut().import.add(&path);
        h.run_steps(3);
        assert!(
            h.query_by_label_contains("2 layer(s), 120 × 120 mm")
                .is_some()
        );
        let _ = h.get_by_label("1. Back");
        h.get_by_label("Make the piece").click();
        h.run_steps(3);
        let app = h.state();
        assert_eq!(app.screen, Screen::Editor);
        assert!(!app.import.open);
        let piece = &app.doc.project.piece;
        assert_eq!(piece.layers.len(), 2);
        // True size, less the curve flattening (within 0.01 mm).
        let (w, h) = piece.outline.size();
        assert!((119_990..=120_000).contains(&w) && (119_990..=120_000).contains(&h));
    }

    #[test]
    fn the_window_opens_checks_and_lists_layers() {
        let mut h = Harness::builder()
            .with_size(Vec2::new(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        // It opens on Home.
        h.run_steps(2);
        for name in [
            "YOUR FIRST CUT",
            "SAMPLES",
            "YOUR SETUP",
            "7-layer spaced mandala",
        ] {
            let _found = h.get_by_label(name);
        }
        h.get_by_label("New piece…").click();
        h.run_steps(4);
        let _ = h.get_by_label("Rose window");
        h.get_by_label("Create").click();
        h.run_steps(2);
        let checked = |h: &mut Harness<'_, App>| {
            for _ in 0..3_000 {
                h.step();
                if h.query_by_label("Checked").is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(h.query_by_label("Checked").is_some(), "the checks finish");
        };
        checked(&mut h);
        assert!(
            h.query_by_label("Errors 0 · Notes 0 · Info 0").is_some(),
            "a clean mandala"
        );
        // An edit goes to the engine and comes back a few frames later (on
        // a slow machine, many): wait for what it shows, then for the
        // checks.
        let shows = |h: &mut Harness<'_, App>, label: &str, what: &str| {
            for _ in 0..3_000 {
                h.step();
                if h.query_by_label_contains(label).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(h.query_by_label_contains(label).is_some(), "{what}");
            checked(h);
        };
        assert!(h.query_by_label("Create").is_none(), "the window closed");
        for name in [
            "5 Front",
            "4 Middle",
            "1 Back",
            "New piece…",
            "Shuffle",
            "Duplicate",
        ] {
            let _found = h.get_by_label_contains(name);
        }
        let _ = h.get_by_label("Undo");
        assert!(
            h.query_by_label_contains("Layer 5 · Front").is_some(),
            "the front starts selected"
        );
        h.get_by_label_contains("1 Back").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("Layer 1 · Back").is_some());
        assert!(
            h.query_by_label("flower").is_some(),
            "the back is a Flower of Life"
        );
        // A copy of the back goes in just in front of it; Delete takes it out.
        h.get_by_label("Duplicate").click();
        shows(&mut h, "6 Front", "six layers");
        assert!(h.query_by_label_contains("Layer 2 · Middle").is_some());
        h.get_by_label("Delete").click();
        shows(&mut h, "5 Front", "five again");
        // The Piece section makes it again live at another layer count.
        {
            let app = h.state_mut();
            let made = app.doc.project.recipe.as_deref();
            let mut recipe = made.expect("made from its recipe").clone();
            recipe.layers = 7;
            app.rebuild(recipe);
        }
        shows(&mut h, "7 Front", "seven layers");
        h.get_by_label("Undo").click();
        shows(&mut h, "5 Front", "one undo step");
        // D: into the 3D view (its toolbar) and back to the 2D one.
        h.key_press(egui::Key::D);
        h.run_steps(2);
        assert!(
            h.query_by_label("Smoke stain").is_some(),
            "D opens the 3D view"
        );
        h.key_press(egui::Key::D);
        h.run_steps(2);
        assert!(h.query_by_label("Smoke stain").is_none(), "D goes back");
        // Export: the files' settings and the one Export button, the
        // canvas on the sheets.
        h.get_by_label("Export").click();
        h.run_steps(3);
        for name in ["Export sheets", "Save", "Mock-up picture", "Laser software"] {
            let _found = h.get_by_label(name);
        }
        assert!(h.query_by_label_contains("Errors 0").is_some());
        h.get_by_label("Make").click();
        h.run_steps(3);
        for name in [
            "Marks and tabs",
            "Frame and hanging",
            "Holding the layers",
            "Finish",
        ] {
            let _found = h.get_by_label(name);
        }
        h.get_by_label("Export").click();
        h.run_steps(3);
        // Unsaved: Home asks first; Cancel stays.
        assert!(h.query_by_label("unsaved").is_some());
        h.get_by_label("Home").click();
        h.run_steps(5);
        h.get_by_label("Cancel").click();
        h.run_steps(2);
        assert!(h.query_by_label("Export sheets").is_some());
        h.get_by_label("Home").click();
        h.run_steps(5);
        h.get_by_label("Don't save").click();
        h.run_steps(2);
        assert!(h.query_by_label("SAMPLES").is_some(), "back on Home");
        // A sample opens as its own piece.
        h.get_by_label("5-layer vortex").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains("5-layer vortex").is_some());
    }
}
