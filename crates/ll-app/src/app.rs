//! The project window (UI_DESIGN §3.2), first cut: top bar, Design panel,
//! Layers list, canvas (2D stack), status bar with export.
//!
//! Panels read the latest committed document and evaluation and **emit
//! messages**; the coordinator applies them. The UI never mutates the model.

use crate::controls::Controls;
use crate::engine::Engine;
use crate::{controls, io, theme};
use eframe::egui;
use egui::Vec2;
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
use ll_model::ids::{LayerId, ModelRev};
use ll_model::profiles::LaserSoftware;
use ll_model::project::{
    Document, History, JobSetup, LayerRole, Outline, ParamKey, ParamValue, Project,
};
use ll_model::recipe::Recipe;
use ll_model::units::Um;
use ll_model::words::count;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The sheets everything is cut from unless they're set to another size:
/// 12″ × 12″, µm.
const STOCK: (i32, i32) = (304_800, 304_800);
/// Stock thickness until Job setup lands, µm.
const THICKNESS: i32 = 3_000;

mod bars;
mod canvas;
mod checks;
mod cut_it;
mod document;
mod export;
mod first_run;
mod home;
mod import;
mod inlay;
mod lamp;
mod layers;
mod make;
mod map;
mod new_piece;
mod notices;
mod palette;
mod piece;
mod prefs;
mod rail;
mod sign;
mod soundwave;
mod starmap;
mod subject;
mod tiles;
mod tools;
mod view3d;
mod window;
mod wood;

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
    /// One of Home's tools (tools.rs).
    Tool(tools::Tool),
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
    /// How many times they've been read: what's worked out from them is
    /// worked out again.
    profiles_number: u64,
    material: String,
    doc: Arc<Document>,
    rev: ModelRev,
    /// Steps there are to undo, and to redo.
    steps: (usize, usize),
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
    /// The 2D views' picture.
    canvas: canvas::Canvas,
    /// The front layer is cut from this material (another wood), if set.
    front_wood: Option<String>,
    selected: usize,
    seq: u64,
    gesture: Option<GestureId>,
    next_gesture: u64,
    /// The layers of wood and the size in mm picked for new pieces
    /// ([`App::new_measures`]: what the style makes of them).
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
    /// What's being said (notices.rs).
    notices: notices::Notices,
    /// Why the New piece window couldn't make its piece.
    new_problem: String,
    /// What the last export wrote and what to do with it, a line for each
    /// thing (Export).
    exported: Vec<String>,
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
    prefs: Prefs,
    /// The side panel opened from its strip in a narrow window (rail.rs).
    unfolded: Option<rail::Side>,
    /// The windows over the screen, one showing (window.rs).
    windows: window::Windows,
    /// Something was being typed in as the last frame ended. (Esc takes the
    /// focus away before anything can ask.)
    typing: bool,
    /// The shortcut pressed while something was typed, done once that has
    /// gone in.
    after_typing: Option<egui::KeyboardShortcut>,
    /// What the open tool made, and each tool's settings.
    page: tools::Page,
    lamp: lamp::LampState,
    tiles: tiles::TilesState,
    inlay: inlay::InlayState,
    wave: soundwave::WaveState,
    stars: starmap::StarState,
    sign: sign::SignState,
    /// Bring-your-own layers, and the street map.
    import: import::ImportState,
    map: map::MapState,
    /// First-run step (0 = done or skipped).
    first_run_step: u8,
    /// The command palette (Ctrl K) and its filter text.
    palette_open: bool,
    palette: String,
    /// The one of its rows that Enter runs.
    palette_at: usize,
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
    /// The finding shown last, ringed on the Stack, and where to bring into
    /// view there on the next frame.
    looking: Option<ll_model::issue::IssueId>,
    look_to: Option<ll_core::geom::Point>,
    /// The 2D views' zoom (1 = fit) and pan, px.
    zoom: f32,
    pan: Vec2,
}

/// Preferences window state.
#[derive(Default)]
struct Prefs {
    /// The two times typed to correct the estimates, and what's wrong with
    /// them.
    estimated: String,
    actual: String,
    wrong_times: Option<String>,
    /// Filament prices as typed (None until the window first shows them),
    /// and what's wrong with them.
    prices: Option<String>,
    prices_wrong: Option<String>,
    /// The test print saved last, and how to print and read it.
    test_print: Option<(ll_engine::coupons::Coupon, Vec<String>)>,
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
        let mut notices = notices::Notices::default();
        let profiles = io::profiles()
            .map_err(|e| {
                let words = format!("The machine and wood profiles couldn't load: {e}");
                notices.add(controls::Tone::Error, words, None);
            })
            .ok();
        let shell = io::load_shell();
        theme::install(ctx);
        theme::set_theme(ctx, shell.theme.as_deref().unwrap_or_default());
        theme::set_scale(ctx, shell.scale.unwrap_or(100));
        let software = shell.laser_software();
        let mut app = Self {
            engine,
            profiles,
            profiles_number: 0,
            material: shell
                .material
                .clone()
                .unwrap_or_else(|| "ply-3mm-20w".to_owned()),
            doc: Arc::new(doc),
            rev: engine_rev,
            steps: (0, 0),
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
            canvas: canvas::Canvas::default(),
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
            notices,
            new_problem: String::new(),
            exported: Vec::new(),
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
            unfolded: None,
            windows: window::Windows::default(),
            typing: false,
            after_typing: None,
            page: tools::Page::default(),
            lamp: lamp::LampState::default(),
            tiles: tiles::TilesState::default(),
            inlay: inlay::InlayState::default(),
            wave: soundwave::WaveState::default(),
            stars: starmap::StarState::default(),
            sign: sign::SignState::default(),
            import: import::ImportState::default(),
            map: map::MapState::default(),
            first_run_step: 0,
            palette_open: false,
            palette: String::new(),
            palette_at: 0,
            hidden: std::collections::BTreeSet::new(),
            solo: None,
            hover_layer: None,
            workspace: Workspace::Design,
            checks_focus: false,
            looking: None,
            look_to: None,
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
                Err(e) => self.fail(format!("Autosaving is off for this window: {e}")),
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

    /// Opens the test-cut results form for the current wood.
    fn enter_results(&mut self) {
        self.results = Some(crate::results_form::ResultsForm::new(io::today()));
        self.open_window(window::Window::Results);
    }

    fn results_body(&mut self, ui: &mut egui::Ui) {
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material));
        if let (Some(form), Some(m)) = (&mut self.results, m) {
            form.body(ui, m);
        }
    }

    fn results_foot(&mut self, ui: &mut egui::Ui) {
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material));
        let (Some(form), Some(m)) = (&self.results, m) else {
            return;
        };
        let to = form.preview(m);
        let name = format!("Save to {}", m.name);
        let save = ui.add_enabled(to.is_ok(), controls::Primary(&name));
        if save.clicked()
            && let Ok(a) = to
        {
            self.save_results(&a.profile);
            self.close_window();
        }
        if ui.button("Cancel").clicked() {
            self.close_window();
        }
    }

    fn save_results(&mut self, p: &ll_model::profiles::MaterialProfile) {
        match io::save_material(p) {
            Ok(path) => {
                self.offer(
                    "Saved the test-cut results: the checks and the files use them now",
                    notices::Do::Show(path.into()),
                );
                self.shell.pending_tests.retain(|(m, _)| *m != p.id);
                io::save_shell(&self.shell);
                self.reload_profiles();
                self.send_profiles();
            }
            Err(e) => self.fail(format!("Couldn't save the results: {e}")),
        }
    }

    /// Reads the profiles again, after one of them was saved.
    fn reload_profiles(&mut self) {
        match io::profiles() {
            Ok(b) => self.profiles = Some(b),
            Err(e) => self.fail(format!("The profiles couldn't reload: {e}")),
        }
        self.profiles_number += 1;
    }

    /// How thick the wood is (3 mm until it's measured), µm.
    fn thickness(&self) -> i32 {
        self.shell.thickness_um.unwrap_or(THICKNESS)
    }

    /// The size of the sheets it's cut from as they lie on the bed, µm.
    fn sheet(&self) -> (i32, i32) {
        self.shell.sheet_um.unwrap_or(STOCK)
    }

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

    /// What the current material asks of a new design (walls, gaps).
    fn wood(&self) -> Wood {
        self.limits().map_or(Wood::PLY, |p| {
            Wood::of(p.min_width, p.min_gap, p.grain_milli)
        })
    }

    /// What the layers are checked for: the wood's limits, or the stricter
    /// of two woods'.
    fn limits(&self) -> Option<ProfilesIn> {
        let m = self.profiles.as_ref()?.material(&self.material)?;
        let own = ProfilesIn::new(m, self.thickness());
        Some(match self.front_material() {
            Some(f) => own.strictest(&ProfilesIn::new(&f, self.thickness())),
            None => own,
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
            None => self.fail(format!("There's no wood called {}.", self.material)),
        }
    }

    /// Files dropped on the window: a project opens; anything else goes to
    /// what's showing, or is what a new piece starts from.
    fn take_dropped(&mut self) {
        let dropped: Vec<std::path::PathBuf> = self.ctx.input(|i| {
            let files = &i.raw.dropped_files;
            files.iter().map(|f| f.path().to_path_buf()).collect()
        });
        if dropped.is_empty() || self.work.asking.is_some() {
            return;
        }
        let is = |p: &std::path::Path, ends: &[&str]| {
            let e = p.extension();
            e.is_some_and(|e| ends.iter().any(|x| e.eq_ignore_ascii_case(x)))
        };
        let find = |ends: &[&str]| dropped.iter().find(|p| is(p, ends)).cloned();
        if let Some(p) = find(&[io::PROJECT]) {
            self.open_file(&p);
            return;
        }
        match self.windows.top() {
            Some(window::Window::StreetMap) => {
                if let Some(p) = find(&["osm"]) {
                    self.map.path = p.display().to_string();
                }
                return;
            }
            Some(window::Window::Import) => {
                for p in dropped.iter().filter(|p| is(p, &["svg"])) {
                    self.import.add(&p.display().to_string());
                }
                return;
            }
            _ => {}
        }
        if let Screen::Tool(t) = self.screen
            && self.windows.top().is_none()
        {
            if !dropped.iter().any(|p| self.tool_takes(t, p)) {
                self.fail(t.wants());
            }
            return;
        }
        if let Some(p) = find(&["png", "jpg", "jpeg"]) {
            self.new_photo_path = p.display().to_string();
            self.new_style = Style::Photo;
        } else if let Some(p) = find(&["svg"]) {
            self.new_svg_path = p.display().to_string();
            self.new_shape_svg = true;
        } else {
            self.fail(
                "LL Studio opens projects (.llproj), photos (.png or .jpg) and drawings (.svg).",
            );
            return;
        }
        self.open_window(window::Window::NewPiece);
    }

    /// Reads the New piece window's SVG when "From an SVG" is chosen (at the
    /// current size); or says why it can't be used.
    fn load_new_svg(&mut self) -> Result<(), String> {
        if !self.new_shape_svg {
            self.new_svg = None;
            return Ok(());
        }
        let path = self.new_svg_path.trim().to_owned();
        if path.is_empty() {
            return Err("Choose an .svg file first, or drop one on the window.".to_owned());
        }
        let text = io::read_text(&path)?;
        let (shape, regions) =
            ll_io::svg_import::silhouette_regions(&text, self.new_measures().0 * 1_000)
                .map_err(|e| format!("{path}: {e}"))?;
        // Keep the fills of regions the new file still has.
        self.region_fills
            .retain(|f| regions.iter().any(|(name, _)| *name == f.region));
        self.new_svg = Some((path, shape, regions));
        Ok(())
    }

    /// The piece the New piece window describes; or why its photo can't be
    /// used.
    fn new_piece(&mut self) -> Result<document::Opening, String> {
        // A landscape is stained atmospherically (light sky, darker toward
        // the front) unless a plan is already chosen.
        if self.new_style == Style::Landscape && self.finish.is_none() {
            self.finish = Some("ombre");
        }
        let photo = if self.new_style == Style::Photo {
            let path = self.new_photo_path.trim().to_owned();
            if path.is_empty() {
                return Err("Choose a photo first, or drop one on the window.".to_owned());
            }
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
            Some(Arc::from(photo?.encode()))
        } else {
            None
        };
        let (mm, layers) = self.new_measures();
        let mm = mm * 1_000;
        // A diffuser takes a layer's place.
        let (_, more) = self.new_style.wooden_layers(self.new_backlit);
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
            ..Recipe::new(self.new_style.id(), layers + more, um(mm))
        };
        made_document(recipe, self.new_glued, self.wood())
            .map(document::Opening::made)
            .ok_or_else(|| "That picture couldn't be read.".to_owned())
    }

    fn poll(&mut self) {
        for u in self.engine.poll() {
            match u {
                Update::Committed {
                    rev,
                    document,
                    steps,
                } => {
                    self.rev = rev;
                    self.doc = document;
                    self.steps = steps;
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
                    let words = why
                        .iter()
                        .map(|b| match b {
                            Blocked::Unacked(n) => format!(
                                "Not exported: {} to check. Accept under Checks (right) to cut as it is.",
                                count(*n, "note")
                            ),
                            Blocked::Errors(_) => {
                                "Not exported: fix the errors listed under Checks (right).".to_owned()
                            }
                            other => other.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    self.fail(words);
                }
                Update::Save { document, .. } => self.write_project(&document),
                Update::Toast(t) => self.fail(t),
                Update::SafeMode => {
                    self.fail("Something keeps going wrong: save your work and restart LL Studio.");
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
                count(parts.len(), "ornament"),
            );
        }
        let (files, names): (Vec<String>, Vec<String>) = parts
            .iter()
            .filter_map(|p| match p {
                PartKind::Layer(i) => Some((
                    format!(
                        "L{}of{n}-{}",
                        i + 1,
                        role_word(layers[*i].role).to_uppercase()
                    ),
                    if n > 3 && (1..n - 1).contains(i) {
                        format!("layer {}", i + 1)
                    } else {
                        format!("layer {} ({})", i + 1, place_word(*i, n).to_lowercase())
                    },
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
            .unzip();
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
        let what = if !files.is_empty() {
            files.join("+")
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
        let mut contents = if names.is_empty() {
            what.clone()
        } else {
            names.join(", ")
        };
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
            let arcs = count(arcs, "fence arc");
            contents = if what == "fence" {
                arcs
            } else {
                format!("{contents}, {arcs}")
            };
        }
        if spacers > 0 && contents != "spacers" {
            contents.push_str(&format!(", {}", count(spacers, "spacer")));
        }
        (format!("{:02}_mandala_{what}.svg", k + 1), contents)
    }

    /// Asks the engine for the sheets: copies for a one-layer piece, the
    /// saved offcuts of this material offered to spacers and fence arcs.
    fn export_sheets(&mut self) {
        if self.newer_only("export") {
            return;
        }
        if let Some(off) = self.off_the_bed(self.sheet()) {
            self.fail(format!("Not exported. {}", off.words));
            return;
        }
        self.use_measured_fits();
        let copies = if self.doc.project.piece.layers.len() == 1 {
            match self.names() {
                Some(Ok(n)) => n.len(),
                Some(Err(e)) => {
                    self.fail(e);
                    return;
                }
                None => self.copies,
            }
        } else {
            1
        };
        self.export_offcuts = io::offcuts_for(&self.material, self.thickness());
        self.engine.send(Msg::ExportSheets {
            stock: self.sheet(),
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
        match done {
            Ok(mut said) => {
                let n = count(sheets.len(), "sheet");
                let to = out.dir().join("00_mandala_assembly.html");
                said.push(match out.finish() {
                    Ok(r) => io::export_words(&r),
                    Err(e) => format!("{e}."),
                });
                self.exported = said
                    .iter()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
                self.offer(format!("Exported {n}"), notices::Do::Show(to));
            }
            // Half an export replaces nothing it didn't get to.
            Err(e) => match out.keep_all() {
                Ok(_) => self.fail(e),
                Err(also) => self.fail(format!("{e} {also}.")),
            },
        }
    }

    /// The files of an export; what to say about them, a line for each
    /// thing, or what went wrong.
    fn write_files(
        &mut self,
        out: &mut Export,
        sheets: &[NestedSheet],
        glue_maps: Vec<ll_export::assembly::GlueMap>,
        steps: Vec<String>,
    ) -> Result<Vec<String>, String> {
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
                    ll_engine::names::engrave(piece, self.sheet(), &names, rim, &mut docs)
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
            self.sheet(),
            self.thickness(),
            &wood_names,
            &prices,
        );
        let html = self.assembly_sheet(files, glue_maps, all, total.clone(), bom);
        let mut said = vec![format!(
            "{}, {total} to cut in all (an estimate until a sheet is timed).",
            count(written, "sheet")
        )];
        if self.doc.project.piece.layers.len() > 1 {
            said.push("Cut them in the order of their numbers: the front first.".to_owned());
        }
        said.push(
            match out.write("00_mandala_assembly.html", html.as_bytes()) {
                Ok(_) => "How to put it together is in 00_mandala_assembly.html.".to_owned(),
                Err(e) => format!("The assembly sheet couldn't be written: {e}."),
            },
        );
        said.push(self.write_combs(out));
        said.push(self.write_diffuser(out));
        said.push(self.write_printed(out));
        said.push(self.write_ring_band(out));
        said.push(self.write_keyhole(out));
        said.push(self.write_jig(out));
        said.push(self.write_frame(out));
        said.push(self.write_light_board(out));
        said.push(self.write_wled(out));
        let (used, added) = io::save_offcuts(&kept, &self.material, self.thickness());
        said.push(match (used, added) {
            (0, 0) => String::new(),
            (0, a) => format!(
                "What's left of {} is saved for later spacers and fence arcs: keep the leftovers.",
                count(a, "sheet")
            ),
            (u, _) => format!(
                "The small parts come from {}, saving fresh sheets: the in-offcut files say which leftover goes back on the bed.",
                count(u, "saved offcut")
            ),
        });
        if self.mockup_on_export {
            said.push(match self.save_picture() {
                Ok(path) => {
                    let name = io::file_name(std::path::Path::new(&path));
                    format!("The picture is {name}.")
                }
                Err(e) => e,
            });
        }
        Ok(said)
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
        match ll_engine::frame_print::printed_frame(piece, self.sheet(), self.thickness()).and_then(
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
                    self.sheet(),
                    self.thickness()
                ))
            ),
            Err(e) => format!(" The frame couldn't be written: {e}."),
        }
    }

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
            self.sheet(),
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
                "{board} Cut the pixel baffles from baffles_1.svg… ({} slats on {}) and paint them black.",
                slats.len(),
                count(n, "sheet")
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

    /// With printed jig corners, writes `jig.3mf` and `jig.stl`.
    fn write_jig(&self, out: &mut Export) -> String {
        let piece = &self.doc.project.piece;
        if !ll_engine::jig::jig_asked(piece, self.sheet(), self.thickness()) {
            return String::new();
        }
        match ll_engine::jig::jig_corners(piece, self.sheet(), self.thickness()) {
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
            || !ll_engine::export::back_panel(piece, self.sheet(), self.thickness())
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
            out.write("ring_band.stl", &ll_print::stl::stl(&solid))?;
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

    /// With a printed diffuser, writes `diffuser.3mf` and `diffuser.stl`.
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
            out.write("diffuser.stl", &ll_print::stl::stl(&solid))?;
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
            cutter: self.cutter(),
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
                self.cutter().settings(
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

    /// The left panel.
    fn design_panel(&mut self, ui: &mut egui::Ui) {
        match self.workspace {
            Workspace::Design => {
                ui.section("Piece", true, |ui| self.piece_section(ui));
                ui.section("Wood and finish", true, |ui| self.wood_section(ui));
                self.wall_hint(ui);
            }
            Workspace::Make => self.make_panel(ui),
            Workspace::Export => self.export_panel(ui),
        }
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
        self.shortcuts();
        self.show_window();
        if !self.recovery_dialog() {
            self.first_run();
        }
        self.show_palette();
        self.questions();
        self.take_dropped();
        match self.screen {
            Screen::Home => {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.home(ui));
                });
            }
            Screen::Editor => self.editor(ui),
            Screen::Tool(t) => self.tool_page(ui, t),
        }
        self.show_notices();
        self.open_dialog(frame);
        self.typing = ui.ctx().text_edit_focused();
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

/// How narrow and how wide a side panel goes.
const PANEL: core::ops::RangeInclusive<f32> = 272.0..=460.0;

/// A side panel's contents: they scroll, and the bar has a strip of its own
/// at the edge.
fn scrolled(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, add);
        });
}

/// The ground of a bar or a panel, with room round what's on it.
fn ground(fill: egui::Color32, x: i8, y: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(x, y))
}

/// The panel at the left or the right of a screen, to be [`scrolled`].
fn side_panel(ui: &egui::Ui, id: &'static str, left: bool) -> egui::Panel {
    let p = if left {
        egui::Panel::left(id)
    } else {
        egui::Panel::right(id)
    };
    p.frame(ground(theme::colors(ui).panel, 0, 0))
        .default_size(if id == "tool" { 340.0 } else { 312.0 })
        .size_range(PANEL)
}

impl App {
    /// The open piece: the top bar, the panels and the canvas.
    fn editor(&mut self, ui: &mut egui::Ui) {
        let c = theme::colors(ui);
        egui::Panel::top("top")
            .frame(ground(c.bar, 8, 6))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(ground(c.bar, 8, 3))
            .show(ui, |ui| self.status_bar(ui));
        if self.folded(rail::Side::Left) {
            self.left_strip(ui);
        } else {
            side_panel(ui, "design", true).show(ui, |ui| {
                scrolled(ui, "design_scroll", |ui| self.design_panel(ui));
            });
        }
        if self.folded(rail::Side::Right) {
            self.right_strip(ui);
        } else {
            side_panel(ui, "layers", false).show(ui, |ui| {
                scrolled(ui, "layers_scroll", |ui| self.layers_panel(ui));
            });
        }
        let canvas = egui::CentralPanel::no_frame()
            .frame(ground(c.canvas, 0, 0))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                self.canvas(ui);
                rect
            })
            .inner;
        self.open_strip(canvas);
    }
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

    /// One layer with walls too thin says how thin is too thin, and has the
    /// button that puts it right; the wood isn't blamed for it.
    #[test]
    fn thin_walls_are_thickened_from_their_own_check() {
        let mut h = Harness::builder()
            .with_size(Vec2::new(1600.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                let doc = new_document(3, 160, Style::Lace, false, Wood::PLY);
                app.enter(document::Opening::made(doc));
                app
            });
        let until = |h: &mut Harness<'_, App>, what: &str, there: bool| {
            for _ in 0..3_000 {
                h.step();
                let checked = h.query_by_label("Checked").is_some();
                if checked && h.query_by_label_contains(what).is_some() == there {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("{what:?} is there: {}", !there);
        };
        until(&mut h, "Thicken", false);
        let wall = |h: &Harness<'_, App>| {
            let b = &h.state().doc.project.piece.layers[2].bands[0];
            b.params.get(&ParamKey("wall".to_owned())).cloned()
        };
        let was = wall(&h);
        let (layer, band) = {
            let l = &h.state().doc.project.piece.layers[2];
            (l.id, l.bands[0].id)
        };
        h.state_mut().send_edit(ll_model::edit::Edit::SetParam {
            layer,
            band,
            key: ParamKey("wall".to_owned()),
            value: ParamValue::Len(um(900)),
        });
        until(&mut h, "Walls under 2 mm, too thin for this wood.", true);
        let all = "Thicken walls to 2.5 mm for this wood";
        assert!(h.query_by_label(all).is_none());
        h.get_by_label("Thicken its walls to 2.5 mm").click();
        until(&mut h, "too thin", false);
        assert!(wall(&h) == was && was.is_some());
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
        // A row shows its place on the Stack, and is accepted by itself.
        h.state_mut().view = View::Exploded;
        let (_, notes) = h.state().found();
        h.get_all_by_label("Show the place").next().unwrap().click();
        h.run_steps(3);
        assert!(h.state().view == View::Stack && h.state().looking.is_some());
        // Accepted, and the check taken off again.
        for left in [notes - 1, notes] {
            h.get_all_by_label("Accept").next().unwrap().click();
            for _ in 0..200 {
                h.step();
                if h.state().found().1 == left {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(h.state().found().1, left);
        }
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
        assert!(app.windows.top().is_none());
        // The back plate, the streets, the main road.
        assert_eq!(app.doc.project.piece.layers.len(), 3);
        let said = app.notices.last();
        assert!(said.contains("OpenStreetMap"), "{said}");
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
            h.query_by_label_contains("2 layers, 120 × 120 mm")
                .is_some()
        );
        let _ = h.get_by_label("1. Back");
        h.get_by_label("Make the piece").click();
        h.run_steps(3);
        let app = h.state();
        assert_eq!(app.screen, Screen::Editor);
        assert!(app.windows.top().is_none());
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
            h.query_by_label("No errors or notes").is_some(),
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
        for name in ["5 Front", "4 Middle", "1 Back", "Shuffle", "Duplicate"] {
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
            h.query_by_label("1 Back, Flower of Life").is_some(),
            "a layer's row says what its pattern is"
        );
        // A copy of the back goes in just in front of it; Delete takes it out.
        h.get_by_label("Duplicate").click();
        shows(&mut h, "6 Front", "six layers");
        assert!(h.query_by_label_contains("Layer 2 · Middle").is_some());
        h.get_by_label("Delete").click();
        shows(&mut h, "5 Front", "five again");
        assert!(h.query_by_label("Deleted layer 2").is_some(), "it says so");
        // The notice's own Undo brings it back, and the notice goes.
        h.get_all_by_label("Undo").last().unwrap().click();
        shows(&mut h, "6 Front", "the layer is back");
        assert!(h.query_by_label("Deleted layer 2").is_none());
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
        shows(&mut h, "6 Front", "one undo step");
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
        assert!(h.query_by_label("No errors or notes").is_some());
        h.get_by_label("Make").click();
        h.run_steps(3);
        for name in [
            "Marks and tabs",
            "Frame and hanging",
            "Holding the layers",
            "Printed parts",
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
